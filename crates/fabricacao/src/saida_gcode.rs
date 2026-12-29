//! O G-code do projeto: um programa por chapa, conferido antes de sair.
//!
//! Junta as três partes: a trajetória neutra ([`crate::trajetoria`]), o texto no dialeto da máquina
//! ([`crate::gcode`]) e o conferidor independente ([`crate::conferidor`]), que relê o texto pronto e
//! prova que ele faz a trajetória. Nenhum programa sai sem passar pelos três.
//!
//! Uma chapa com erro segura todas: um lote incompleto pareceria completo a quem está na máquina.
//!
//! Só devolve os arquivos em memória. Quem os põe na pasta, com as outras saídas, é [`crate::exportar`].

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use modelo::{Medida, Projeto};

use crate::conferidor::{Conferido, Divergencia, ParaConferir, conferir};
use crate::exportar::chave_do_aviso;
use crate::gcode::{ErroGcode, Programa, escrever_programa};
use crate::maquina::{ConfigGcode, ConfigMaquina, Ferramenta};
use crate::perfil::Perfil;
use crate::plano_corte::Plano;
use crate::trajetoria::{Operacao, TrajetoriaDaChapa, Trajetorias, trajetorias_do_projeto};
use crate::verificacao::{Verificacao, achado_da_trajetoria, aviso_da_trajetoria};

/// Quantas divergências do conferidor vão na mensagem do `IN003`.
const DIVERGENCIAS_NA_MENSAGEM: usize = 3;

/// Os programas de um projeto e o que foi achado no caminho.
#[derive(Clone, Debug, PartialEq)]
pub struct SaidaGcode {
    /// `cnc/chapa-01-NAO-VALIDADO.nc` -> bytes ASCII. Vazio com qualquer erro.
    pub arquivos: BTreeMap<String, Vec<u8>>,
    /// O que cada arquivo corta e com quê, na ordem das chapas. Vazio com qualquer erro.
    pub programas: Vec<ProgramaDaChapa>,
    /// As da trajetória, na ordem dela, e depois as do G-code, por chapa: `PF005`, `PF003`, `PF004`, `FB023`,
    /// `IN002`, `IN003`, `GC001` e `GC002` (ver o módulo de [`verificacao`](crate::verificacao)). Os
    /// erros do G-code não bloqueiam as outras saídas.
    pub verificacoes: Vec<Verificacao>,
    /// Onde cada `GC001` aparece, pela [`chave_do_aviso`] dele. Fica fora da mensagem porque ela é a
    /// chave do "ciente": a mudança do projeto pediria a mesma ciência de novo.
    pub onde_dos_avisos: BTreeMap<String, Vec<OndeDoAviso>>,
    /// O plano de corte de que saíram os programas. `None` quando nem o plano sai. Vem também com erro no G-code.
    pub plano: Option<Plano>,
}

/// O que o `resumo.txt` diz de um programa.
#[derive(Clone, Debug, PartialEq)]
pub struct ProgramaDaChapa {
    /// O nome em [`SaidaGcode::arquivos`].
    pub arquivo: String,
    pub material: String,
    pub espessura: Medida,
    /// As ferramentas, na ordem em que a máquina as usa.
    pub ferramentas: Vec<Ferramenta>,
}

/// Uma chapa em que um aviso aparece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OndeDoAviso {
    /// Número da chapa, a partir de 1, como no nome do arquivo.
    pub chapa: usize,
    /// A primeira linha do programa em que ele acontece; 0 quando é do programa todo.
    pub linha: usize,
}

/// Monta o programa de cada chapa do projeto, com a trajetória, o cadastro e o dialeto do perfil.
///
/// Com qualquer erro, em qualquer chapa, `arquivos` vem vazio e as verificações dizem por quê. A
/// máquina de exemplo ([`ConfigMaquina::de_exemplo`]) nunca dá arquivo (`PF005`): é aqui que isso se
/// decide, e não na tela.
pub fn gcode_do_projeto(projeto: &Projeto, perfil: &Perfil) -> SaidaGcode {
    gcode_das_trajetorias(
        projeto,
        perfil,
        trajetorias_do_projeto(projeto, perfil),
        &mut Vec::new(),
    )
}

/// O [`gcode_do_projeto`] com a trajetória já montada. `fora_do_curso` recebe a chapa (índice no plano) e o
/// número das peças que o gerador recusa por saírem do curso da mesa: o `FB023` só as diz no texto.
pub(crate) fn gcode_das_trajetorias(
    projeto: &Projeto,
    perfil: &Perfil,
    trajetorias: Trajetorias,
    fora_do_curso: &mut Vec<(usize, String)>,
) -> SaidaGcode {
    let Trajetorias {
        plano,
        chapas,
        verificacoes,
    } = trajetorias;
    let mut saida = montar_programas(
        projeto,
        perfil,
        plano.as_ref(),
        &chapas,
        verificacoes,
        fora_do_curso,
    );
    saida.plano = plano;
    saida
}

/// O corpo de [`gcode_das_trajetorias`]: monta os programas com o plano que já está pronto. Devolve a
/// saída com `plano: None`; quem chama é que põe o plano.
fn montar_programas(
    projeto: &Projeto,
    perfil: &Perfil,
    plano: Option<&Plano>,
    chapas: &[TrajetoriaDaChapa],
    mut verificacoes: Vec<Verificacao>,
    fora_do_curso: &mut Vec<(usize, String)>,
) -> SaidaGcode {
    let sem_arquivos = |verificacoes| SaidaGcode {
        arquivos: BTreeMap::new(),
        programas: Vec::new(),
        verificacoes,
        onde_dos_avisos: BTreeMap::new(),
        plano: None,
    };
    if perfil.maquina.as_ref().is_some_and(|m| m.de_exemplo) {
        verificacoes.push(achado_da_trajetoria(
            "PF005",
            "a máquina deste perfil é de exemplo: as velocidades, rotações e alturas são inventadas, e o G-code não sai. Importe o arquivo da sua máquina, ou salve este num arquivo, preencha com os dados dela e tire dele o \"de_exemplo\"".to_owned(),
        ));
        return sem_arquivos(verificacoes);
    }
    let (Some(plano), Some(maquina)) = (plano, perfil.maquina.as_ref()) else {
        return sem_arquivos(verificacoes);
    };
    if chapas.is_empty() {
        return sem_arquivos(verificacoes);
    }
    let Some(config) = maquina.gcode.as_ref() else {
        verificacoes.push(achado_da_trajetoria(
            "PF003",
            "falta `maquina.gcode` no cadastro da máquina: sem ele não se sabe como a máquina lê o programa".to_owned(),
        ));
        return sem_arquivos(verificacoes);
    };

    let total = plano.chapas.len();
    let mut arquivos = BTreeMap::new();
    let mut programas = Vec::new();
    let mut com_erro = false;
    // Os avisos do conferidor, um por texto, na ordem em que aparecem, e onde cada um aparece.
    let mut avisos: Vec<Verificacao> = Vec::new();
    let mut onde_dos_avisos: BTreeMap<String, Vec<OndeDoAviso>> = BTreeMap::new();
    for trajetoria in chapas {
        let numero = trajetoria.chapa + 1;
        let Some(chapa) = plano.chapas.get(trajetoria.chapa) else {
            com_erro = true;
            verificacoes.push(interno(numero, "a chapa não está no plano de corte"));
            continue;
        };
        let ferramentas = ferramentas_da_chapa(&trajetoria.operacoes);
        if !maquina.troca_automatica && ferramentas.len() > 1 {
            com_erro = true;
            let lista: Vec<String> = ferramentas.iter().map(|t| format!("T{t}")).collect();
            verificacoes.push(achado_da_trajetoria(
                "PF004",
                format!(
                    "chapa {numero}: usa {} ferramentas ({}) e a máquina não tem troca automática; ainda não sai um arquivo por ferramenta",
                    ferramentas.len(),
                    lista.join(", ")
                ),
            ));
            continue;
        }
        let programa = Programa {
            operacoes: &trajetoria.operacoes,
            maquina,
            config,
            comprimento: i64::from(chapa.comprimento.um()),
            largura: i64::from(chapa.largura.um()),
            espessura: i64::from(chapa.espessura.um()),
            obra: &projeto.meta().nome,
            material: &chapa.nome_material,
            numero,
            total,
        };
        match escrever_e_conferir(&programa) {
            Ok((texto, conferido)) => {
                for aviso in conferido.avisos {
                    let onde = OndeDoAviso {
                        chapa: numero,
                        linha: aviso.linha,
                    };
                    let achado = aviso_da_trajetoria("GC001", aviso.mensagem);
                    match onde_dos_avisos.entry(chave_do_aviso(&achado)) {
                        Entry::Occupied(mut ja) => ja.get_mut().push(onde),
                        Entry::Vacant(novo) => {
                            novo.insert(vec![onde]);
                            avisos.push(achado);
                        }
                    }
                }
                let arquivo = nome_do_arquivo(numero, config);
                programas.push(ProgramaDaChapa {
                    arquivo: arquivo.clone(),
                    material: chapa.nome_material.clone(),
                    espessura: chapa.espessura,
                    ferramentas: ferramentas
                        .iter()
                        .filter_map(|t| maquina.ferramentas.iter().find(|f| f.posicao == *t))
                        .cloned()
                        .collect(),
                });
                arquivos.insert(arquivo, texto.into_bytes());
            }
            Err(falha) => {
                com_erro = true;
                if let Falha::Gerador(ErroGcode::ForaDoCurso { peca, .. }) = &falha {
                    fora_do_curso.push((trajetoria.chapa, peca.clone()));
                }
                verificacoes.push(achado_da_falha(numero, &falha));
            }
        }
    }
    verificacoes.append(&mut avisos);
    if com_erro {
        return SaidaGcode {
            onde_dos_avisos,
            ..sem_arquivos(verificacoes)
        };
    }
    verificacoes.push(aviso_da_trajetoria(
        "GC002",
        "o G-code não foi validado em nenhuma máquina: rode primeiro no ar, com o Z erguido, e depois em material de sacrifício, com a mão na parada de emergência".to_owned(),
    ));
    SaidaGcode {
        arquivos,
        programas,
        verificacoes,
        onde_dos_avisos,
        plano: None,
    }
}

/// Por que o programa de uma chapa não sai.
pub(crate) enum Falha {
    /// O gerador não escreveu.
    Gerador(ErroGcode),
    /// O conferidor recusou o texto, que vem junto para se mostrar a linha.
    Conferidor {
        texto: String,
        divergencias: Vec<Divergencia>,
    },
}

/// Escreve o programa e o relê com o conferidor. É o único caminho para um texto sair.
pub(crate) fn escrever_e_conferir(p: &Programa<'_>) -> Result<(String, Conferido), Falha> {
    let texto = escrever_programa(p).map_err(Falha::Gerador)?;
    if !texto.is_ascii() {
        return Err(Falha::Gerador(ErroGcode::Interno(
            "o texto tem caractere que não é ASCII".to_owned(),
        )));
    }
    let resultado = conferir(&ParaConferir {
        texto: &texto,
        operacoes: p.operacoes,
        mesa: &p.maquina.mesa,
        ferramentas: &p.maquina.ferramentas,
        comprimento: p.comprimento,
        largura: p.largura,
        espessura: p.espessura,
        passar: passar_da_chapa(p.maquina),
        altura_de_troca: i64::from(p.config.altura_de_troca.um()),
        casas: p.config.casas_decimais,
        troca_so_com_t: p.config.troca_so_com_t,
    });
    match resultado {
        Ok(conferido) => Ok((texto, conferido)),
        Err(divergencias) => Err(Falha::Conferidor {
            texto,
            divergencias,
        }),
    }
}

/// Quanto o corte pode passar do fundo da chapa, em micrômetros. Sem `corte`, nada.
fn passar_da_chapa(maquina: &ConfigMaquina) -> i64 {
    maquina
        .corte
        .as_ref()
        .map_or(0, |c| i64::from(c.passar_da_chapa.um()))
}

fn achado_da_falha(numero: usize, falha: &Falha) -> Verificacao {
    match falha {
        Falha::Gerador(erro @ ErroGcode::ForaDoCurso { .. }) => {
            achado_da_trajetoria("FB023", format!("chapa {numero}: {erro}"))
        }
        Falha::Gerador(ErroGcode::Interno(motivo)) => interno(numero, motivo),
        Falha::Conferidor { divergencias, .. } => {
            let mut motivos: Vec<&str> = divergencias
                .iter()
                .take(DIVERGENCIAS_NA_MENSAGEM)
                .map(|d| d.mensagem.as_str())
                .collect();
            let resto = divergencias.len().saturating_sub(motivos.len());
            let resto = format!("e mais {resto}");
            if divergencias.len() > motivos.len() {
                motivos.push(&resto);
            }
            achado_da_trajetoria(
                "IN003",
                format!(
                    "chapa {numero}: o programa pronto não faz a trajetória, e nenhum arquivo sai. {}. Confira os modelos de linha em `maquina.gcode`; se estão certos, é defeito do programa",
                    motivos.join("; ")
                ),
            )
        }
    }
}

fn interno(numero: usize, motivo: &str) -> Verificacao {
    achado_da_trajetoria(
        "IN002",
        format!(
            "erro interno no G-code da chapa {numero}: {motivo}. O programa não sai; é defeito do programa, não do cadastro"
        ),
    )
}

/// `cnc/chapa-01-NAO-VALIDADO.nc`: o nome diz que o programa não foi validado, porque o arquivo chega
/// à máquina sem os avisos da tela.
fn nome_do_arquivo(numero: usize, config: &ConfigGcode) -> String {
    format!("cnc/chapa-{numero:02}-NAO-VALIDADO.{}", config.extensao)
}

/// As ferramentas da chapa, na ordem de uso, sem repetir.
fn ferramentas_da_chapa(operacoes: &[Operacao]) -> Vec<u32> {
    let mut usadas = Vec::new();
    for op in operacoes {
        if !usadas.contains(&op.ferramenta) {
            usadas.push(op.ferramenta);
        }
    }
    usadas
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::verificacao::{Nivel, Saidas};

    #[test]
    fn cada_falha_tem_o_seu_codigo_e_nenhuma_bloqueia_outra_saida() {
        let divergencias = |n: usize| Falha::Conferidor {
            texto: String::new(),
            divergencias: (1..=n)
                .map(|linha| Divergencia {
                    linha,
                    mensagem: format!("linha {linha}: errada"),
                })
                .collect(),
        };
        let casos = [
            (
                Falha::Gerador(ErroGcode::ForaDoCurso {
                    peca: "A-01-01".to_owned(),
                    eixo: 'X',
                    valor: -500,
                }),
                "FB023",
                "chapa 7: peça A-01-01: o eixo X vai a -0.5 mm",
            ),
            (
                Falha::Gerador(ErroGcode::Interno("ferramenta sumiu".to_owned())),
                "IN002",
                "chapa 7: ferramenta sumiu",
            ),
            (divergencias(1), "IN003", "linha 1: errada. Confira"),
            (divergencias(3), "IN003", "linha 3: errada. Confira"),
            (
                divergencias(5),
                "IN003",
                "linha 1: errada; linha 2: errada; linha 3: errada; e mais 2. Confira",
            ),
        ];
        for (falha, codigo, trecho) in casos {
            let v = achado_da_falha(7, &falha);
            assert_eq!(v.codigo, codigo);
            assert_eq!(v.nivel, Nivel::Erro);
            assert_eq!(v.bloqueia, Saidas::SO_GCODE);
            assert!(v.mensagem.contains("chapa 7"), "{}", v.mensagem);
            assert!(v.mensagem.contains(trecho), "{}", v.mensagem);
        }
    }
}
