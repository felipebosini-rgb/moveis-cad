//! Exportação: do projeto e do perfil para os arquivos de saída, e dos arquivos para a pasta.
//!
//! # O que bloqueia
//!
//! [`exportar`] roda [`pecas_do_projeto`], [`verificar`] e [`verificar_chapas`] e recusa
//! ([`ErroExportacao::Bloqueada`]) quando:
//!
//! 1. há **erro** cujo `bloqueia` atinge alguma saída que o perfil liga **e** nenhuma saída
//!    ligada fica livre. Erro de usinagem (`FB004`, `FB005`, `FB009`, `FB014`) bloqueia só o DXF e a
//!    furação na etiqueta (e o G-code): lista e orçamento saem, e o `resumo.txt` registra os erros e as
//!    saídas bloqueadas. Erro geral (`CH`, `FB001`..`FB003`, `FB008`, `FB010`, `FB012`, `FB026`)
//!    bloqueia tudo. Erro que só bloqueia saídas desligadas não impede nada;
//!    Erro da trajetória ou do G-code (`FB020`, `FB021`, `FB023`, `PF`, `IN`) segura só o G-code;
//! 2. há **aviso não aceito**. A tela dá ciência ao usuário e devolve os avisos aceitos.
//!
//! # Como um aviso é identificado para aceite
//!
//! Pela chave [`chave_do_aviso`]: `<código>|<referência>`, onde a referência é o identificador
//! da **chapa** (estável), senão o da ferragem ou do móvel (nessa ordem) e, sem nenhum, a
//! mensagem. O número da peça (`A-01-03`) **não** entra: ele pode mudar quando se acrescenta
//! ou tira uma peça do móvel, e a ciência passaria a valer para outra peça. Assim o ciente vale
//! para "este aviso nesta peça", não para o código inteiro, e sobrevive a mudar a redação da
//! mensagem e a renumeração. Várias ocorrências do mesmo código na
//! mesma peça (por exemplo `FB006` com duas usinagens) são aceitas juntas. Um aviso que o
//! modelo já marca como `aceito` (os `CH` com "ciente" gravado no projeto) também vale.
//!
//! # Arquivos
//!
//! Os caminhos são relativos e usam `/`: `lista.csv` (se o perfil liga a lista),
//! `orcamento.csv` (se liga o orçamento) e `resumo.txt` (sempre). `dxf/<número>.dxf` e `dxf/<número>_verso.dxf` (se o perfil liga o DXF e nenhum erro de
//! usinagem o bloqueia; ver [`crate::dxf`]). `chapas/chapa-NN.dxf`, um por chapa do plano (se o
//! perfil liga `chapas` e nenhum erro de usinagem o bloqueia): as peças arranjadas na chapa
//! inteira, com a face principal para cima. `cnc/chapa-NN-NAO-VALIDADO.<extensão>`, um programa de
//! máquina por chapa (se o perfil liga `gcode` e nenhum erro o bloqueia; ver [`crate::saida_gcode`]),
//! com os mesmos bytes de [`gcode_do_projeto`]. `etiquetas.pdf` (se o perfil liga as etiquetas e
//! nenhum erro geral as bloqueia; ver [`crate::etiquetas`]): os furos só são marcados se a
//! furação na etiqueta está liberada, senão a etiqueta sai sem furos e com o aviso
//! "furação não liberada". `plano.pdf` (se o perfil liga o plano e nenhum erro geral o bloqueia; ver [`crate::plano_corte`]): não depende da
//! usinagem, então `FB009` e os outros erros de usinagem não o seguram.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use modelo::Projeto;

use crate::dxf::{gerar_dxf, gerar_dxf_chapas, nome_do_arquivo_da_chapa};
use crate::etiquetas::gerar_etiquetas;
use crate::lista::{escrever_lista, escrever_orcamento, linhas_da_lista, linhas_do_orcamento};
use crate::peca::{FerragemAgregada, PecaFabricacao, ferragens_do_projeto, pecas_do_projeto};
use crate::perfil::{ErroPerfil, Perfil};
use crate::plano_corte::{ErroPlano, Plano, planejar};
use crate::plano_pdf::gerar_plano_pdf;
use crate::resumo::{
    DadosDoResumo, FerragemQueFura, FurosNaEtiqueta, ResumoChapas, ResumoDxf, ResumoEtiquetas,
    ResumoGcode, ResumoPlano, escrever_resumo_com_gcode,
};
use crate::saida_gcode::{SaidaGcode, gcode_do_projeto};
use crate::verificacao::{
    Nivel, Saidas, Verificacao, aviso_so_do_gcode, ferragens_que_furam, saidas_bloqueadas,
    verificar, verificar_chapas,
};
use crate::versao_do_desenho::lista_de_versoes;

/// O que foi exportado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exportacao {
    /// Caminho relativo (com `/`) e conteúdo, em ordem de caminho.
    pub arquivos: BTreeMap<String, Vec<u8>>,
    /// Todas as verificações, com `aceito` marcado nos avisos aceitos.
    pub verificacoes: Vec<Verificacao>,
    /// As saídas que de fato saíram: as ligadas no perfil que nenhum erro bloqueia. A tela usa
    /// para dizer "exportação parcial" quando é menor que as ligadas. O `resumo.txt` não conta
    /// como saída (sai sempre).
    pub geradas: Saidas,
    /// Por que o DXF não saiu, se estava livre mas o escritor recusou (por exemplo, nome de
    /// camada inválido para um valor da peça). Só o DXF cai: lista e orçamento saem.
    pub erro_dxf: Option<String>,
    /// Por que as etiquetas não saíram, se estavam livres mas algo não coube (número, medida de
    /// corte, material ou código de barras de uma peça; a mensagem aponta a peça). Só as
    /// etiquetas caem: o resto sai.
    pub erro_etiquetas: Option<String>,
    /// Por que o plano de corte não saiu, se estava livre mas não foi possível montá-lo (por
    /// exemplo, material que não é chapa). Só o plano cai: o resto sai.
    pub erro_plano: Option<String>,
    /// Por que as chapas (`chapas/chapa-NN.dxf`) não saíram, se estavam livres mas algo não
    /// coube (nome de camada inválido, ou o plano não saiu: as chapas saem do mesmo plano). Só as
    /// chapas caem: o resto sai.
    pub erro_chapas: Option<String>,
    /// Informações do plano de corte (ver `Plano::informacoes`); vazias se nenhuma saída do plano saiu.
    pub informacoes: Vec<String>,
}

/// Por que a exportação não saiu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroExportacao {
    /// O perfil não passa na validação.
    PerfilInvalido(Vec<ErroPerfil>),
    /// O escritor de DXF não conseguiu gravar. [`exportar`] não devolve mais este erro: o DXF
    /// cai sozinho e a causa vai em [`Exportacao::erro_dxf`] e no `resumo.txt`.
    Dxf(String),
    /// Erros que bloqueiam e/ou avisos sem ciente.
    Bloqueada {
        erros: Vec<Verificacao>,
        avisos_pendentes: Vec<Verificacao>,
    },
}

impl fmt::Display for ErroExportacao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroExportacao::PerfilInvalido(erros) => {
                write!(f, "perfil inválido ({} problema(s))", erros.len())
            }
            ErroExportacao::Dxf(mensagem) => write!(f, "DXF: {mensagem}"),
            ErroExportacao::Bloqueada {
                erros,
                avisos_pendentes,
            } => write!(
                f,
                "exportação bloqueada: {} erro(s), {} aviso(s) sem ciente",
                erros.len(),
                avisos_pendentes.len()
            ),
        }
    }
}

impl std::error::Error for ErroExportacao {}

/// Chave que identifica um aviso para o aceite (ver o módulo).
pub fn chave_do_aviso(v: &Verificacao) -> String {
    let referencia = if let Some(c) = v.chapa {
        c.to_string()
    } else if let Some(f) = v.ferragem {
        f.to_string()
    } else if let Some(m) = v.movel {
        m.to_string()
    } else {
        v.mensagem.clone()
    };
    format!("{}|{}", v.codigo, referencia)
}

pub(crate) fn saidas_ligadas(perfil: &Perfil) -> Saidas {
    let s = &perfil.identificacao.saidas;
    Saidas {
        lista: s.lista,
        orcamento: s.orcamento,
        etiquetas: s.etiquetas,
        furacao_na_etiqueta: s.etiquetas,
        dxf: s.dxf,
        plano: s.plano,
        chapas: s.chapas,
        gcode: s.gcode,
    }
}

/// As saídas ligadas que nenhum erro bloqueia.
pub(crate) fn livres(ligadas: Saidas, bloqueadas: Saidas) -> Saidas {
    Saidas {
        lista: ligadas.lista && !bloqueadas.lista,
        orcamento: ligadas.orcamento && !bloqueadas.orcamento,
        etiquetas: ligadas.etiquetas && !bloqueadas.etiquetas,
        furacao_na_etiqueta: ligadas.furacao_na_etiqueta && !bloqueadas.furacao_na_etiqueta,
        dxf: ligadas.dxf && !bloqueadas.dxf,
        plano: ligadas.plano && !bloqueadas.plano,
        chapas: ligadas.chapas && !bloqueadas.chapas,
        gcode: ligadas.gcode && !bloqueadas.gcode,
    }
}

pub(crate) fn atinge(bloqueadas: Saidas, ligadas: Saidas) -> bool {
    (bloqueadas.lista && ligadas.lista)
        || (bloqueadas.orcamento && ligadas.orcamento)
        || (bloqueadas.etiquetas && ligadas.etiquetas)
        || (bloqueadas.furacao_na_etiqueta && ligadas.furacao_na_etiqueta)
        || (bloqueadas.dxf && ligadas.dxf)
        || (bloqueadas.plano && ligadas.plano)
        || (bloqueadas.chapas && ligadas.chapas)
        || (bloqueadas.gcode && ligadas.gcode)
}

/// Roda as mesmas travas que [`exportar`] usa (`FB...` do perfil e `CH...` das chapas), sem gerar
/// arquivo nenhum, na ordem determinística da exportação (nível, código, número da peça,
/// mensagem). Nenhum aviso vem aceito por conta própria (só os `CH` que o projeto já marca): a
/// ciência do usuário entra em [`exportar`] por `avisos_aceitos` (ver [`chave_do_aviso`]). Não
/// valida o perfil: confira [`Perfil::validar`] antes.
///
/// Com o G-code ligado, monta também os programas: a lista é a de [`gcode_do_projeto`], que já contém
/// a conferência das outras saídas. Com o perfil inválido não há programa a montar, e sai só a
/// conferência das outras saídas.
pub fn verificar_exportacao(projeto: &Projeto, perfil: &Perfil) -> Vec<Verificacao> {
    if perfil.identificacao.saidas.gcode && perfil.validar().is_empty() {
        return achados_com_gcode(gcode_do_projeto(projeto, perfil).verificacoes);
    }
    verificar_sem_gcode(projeto, perfil)
}

/// A lista da exportação com o G-code ligado: a dele, na ordem de sempre. Se algum erro o segura, os
/// avisos que só interessam a ele saem: não há do que dar ciência.
fn achados_com_gcode(mut verificacoes: Vec<Verificacao>) -> Vec<Verificacao> {
    if saidas_bloqueadas(&verificacoes).gcode {
        verificacoes.retain(|v| v.nivel == Nivel::Erro || !aviso_so_do_gcode(v.codigo));
    }
    ordenar(&mut verificacoes);
    verificacoes
}

/// A conferência das saídas que não são o G-code: as travas `FB001`..`FB019`, `FB025`, `FB026` e as `CH`. É a que a
/// trajetória chama ([`crate::trajetoria`]).
pub(crate) fn verificar_sem_gcode(projeto: &Projeto, perfil: &Perfil) -> Vec<Verificacao> {
    let pecas = pecas_do_projeto(projeto, perfil);
    verificar_com_pecas(projeto, perfil, &pecas)
}

fn verificar_com_pecas(
    projeto: &Projeto,
    perfil: &Perfil,
    pecas: &[PecaFabricacao],
) -> Vec<Verificacao> {
    let mut verificacoes = verificar(projeto, perfil, pecas);
    verificacoes.extend(verificar_chapas(projeto));
    ordenar(&mut verificacoes);
    verificacoes
}

/// A ordem da exportação: nível, código, número da peça e mensagem.
fn ordenar(verificacoes: &mut [Verificacao]) {
    verificacoes.sort_by(|a, b| {
        (a.nivel, a.codigo, &a.numero_peca, &a.mensagem).cmp(&(
            b.nivel,
            b.codigo,
            &b.numero_peca,
            &b.mensagem,
        ))
    });
}

/// Gera os arquivos de saída do perfil (ver o módulo). `data` é escrita no resumo e no nome da
/// pasta como veio (nada de relógio aqui); `avisos_aceitos` são chaves de [`chave_do_aviso`].
pub fn exportar(
    projeto: &Projeto,
    perfil: &Perfil,
    data: &str,
    avisos_aceitos: &BTreeSet<String>,
) -> Result<Exportacao, ErroExportacao> {
    let erros_do_perfil = perfil.validar();
    if !erros_do_perfil.is_empty() {
        return Err(ErroExportacao::PerfilInvalido(erros_do_perfil));
    }
    let pecas = pecas_do_projeto(projeto, perfil);
    let ferragens = ferragens_do_projeto(projeto, perfil);
    // O G-code é montado uma vez só: os achados que travam a exportação são os dos mesmos programas que
    // vão para a pasta.
    let mut saida_gcode = perfil
        .identificacao
        .saidas
        .gcode
        .then(|| gcode_do_projeto(projeto, perfil));
    let mut verificacoes = match &mut saida_gcode {
        Some(saida) => achados_com_gcode(std::mem::take(&mut saida.verificacoes)),
        None => verificar_com_pecas(projeto, perfil, &pecas),
    };
    for v in &mut verificacoes {
        if v.nivel == Nivel::Aviso && avisos_aceitos.contains(&chave_do_aviso(v)) {
            v.aceito = true;
        }
    }

    let ligadas = saidas_ligadas(perfil);
    let erros: Vec<Verificacao> = verificacoes
        .iter()
        .filter(|v| v.nivel == Nivel::Erro && atinge(v.bloqueia, ligadas))
        .cloned()
        .collect();
    let avisos_pendentes: Vec<Verificacao> = verificacoes
        .iter()
        .filter(|v| v.nivel == Nivel::Aviso && !v.aceito)
        .cloned()
        .collect();
    // Erro de usinagem (FB004, FB005, FB009, FB014) bloqueia só as saídas de usinagem: o que sobra
    // ligado e livre ainda sai. Só recusa tudo quando nenhuma saída ligada fica livre.
    let bloqueadas = saidas_bloqueadas(&verificacoes);
    let mut livres = livres(ligadas, bloqueadas);
    if (!erros.is_empty() && livres.e_vazia()) || !avisos_pendentes.is_empty() {
        return Err(ErroExportacao::Bloqueada {
            erros,
            avisos_pendentes,
        });
    }

    let mut arquivos: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut linhas_lista = None;
    let mut linhas_orcamento = None;
    if livres.lista {
        arquivos.insert(
            "lista.csv".to_owned(),
            escrever_lista(projeto, perfil, &pecas, &ferragens),
        );
        linhas_lista = Some(linhas_da_lista(perfil, &pecas, &ferragens));
    }
    if livres.orcamento {
        arquivos.insert(
            "orcamento.csv".to_owned(),
            escrever_orcamento(projeto, &pecas, &ferragens),
        );
        linhas_orcamento = Some(linhas_do_orcamento(&pecas, &ferragens));
    }
    // Cada saída sai SÓ se `livres.<saída>` (por exemplo `livres.dxf`, `livres.furacao_na_etiqueta`),
    // nunca pelo perfil sozinho, senão um erro de usinagem (FB009...) deixaria vazar usinagem
    // sem conferência. Depois de gerar, a
    // saída entra em `geradas` (já é `livres`).
    let mut resumo_dxf = None;
    let mut erro_dxf = None;
    let mut bloqueadas_no_resumo = bloqueadas.e(ligadas);
    if livres.dxf {
        match gerar_dxf(perfil, &pecas) {
            Ok(saida) => {
                resumo_dxf = Some(ResumoDxf {
                    arquivos: saida.arquivos.len(),
                    linhas: saida.linhas,
                });
                arquivos.extend(saida.arquivos);
            }
            // Um nome de camada inválido para algum valor só tira o DXF: a lista e as outras
            // saídas continuam, e o erro fica visível no resumo e em `Exportacao::erro_dxf`.
            Err(mensagem) => {
                resumo_dxf = Some(ResumoDxf {
                    arquivos: 0,
                    linhas: vec![format!("ERRO: o DXF não foi gerado: {mensagem}")],
                });
                livres.dxf = false;
                bloqueadas_no_resumo.dxf = true;
                erro_dxf = Some(mensagem);
            }
        }
    }

    let mut resumo_etiquetas = None;
    let mut erro_etiquetas = None;
    if livres.etiquetas {
        let sistema = perfil.identificacao.sistema_codigo_externo.as_deref();
        let material = |p: &PecaFabricacao| -> String {
            projeto
                .materiais()
                .obter(p.material)
                .map_or_else(String::new, |m| {
                    sistema
                        .and_then(|s| m.codigos_externos.get(s))
                        .filter(|c| !c.trim().is_empty())
                        .unwrap_or(&m.nome)
                        .clone()
                })
        };
        let furos = if !(perfil.etiquetas.campos.furos && perfil.etiquetas.campos.croqui) {
            FurosNaEtiqueta::DesligadosNoPerfil
        } else if !livres.furacao_na_etiqueta {
            FurosNaEtiqueta::NaoLiberada
        } else {
            FurosNaEtiqueta::Marcados
        };
        match gerar_etiquetas(
            &projeto.meta().nome,
            perfil,
            &pecas,
            &material,
            livres.furacao_na_etiqueta,
        ) {
            Ok(pdf) => {
                arquivos.insert("etiquetas.pdf".to_owned(), pdf);
                resumo_etiquetas = Some(ResumoEtiquetas {
                    etiquetas: pecas.len(),
                    paginas: perfil.etiquetas.paginas_para(pecas.len()),
                    furos,
                    erro: None,
                });
            }
            // Algo não coube na etiqueta: só as etiquetas caem, o resto sai.
            Err(mensagem) => {
                resumo_etiquetas = Some(ResumoEtiquetas {
                    etiquetas: 0,
                    paginas: 0,
                    furos,
                    erro: Some(mensagem.clone()),
                });
                livres.etiquetas = false;
                bloqueadas_no_resumo.etiquetas = true;
                erro_etiquetas = Some(mensagem);
            }
        }
    }

    // O plano de corte não depende da usinagem: só os erros gerais (que bloqueiam `plano`) o seguram.
    // As chapas saem do mesmo plano: se ele não sai, elas também não saem. Com o G-code ligado, o plano
    // já veio dele: é o mesmo projeto, perfil e peças, e o PDF tem de mostrar o plano que a fresa corta.
    // Se lá o plano deu erro, a conta é refeita aqui para dizer por quê.
    let planejado = match saida_gcode.as_mut().and_then(|s| s.plano.take()) {
        Some(plano) => Some(Ok(plano)),
        None => (livres.plano || livres.chapas).then(|| planejar(projeto, perfil, &pecas)),
    };

    // Um DXF por chapa do plano. Se o plano não saiu, as chapas também não saem.
    let mut erro_chapas = None;
    if livres.chapas {
        let gerados = match &planejado {
            Some(Ok(plano)) => gerar_dxf_chapas(perfil, &plano.chapas, &pecas),
            Some(Err(e)) => Err(format!("o plano de corte não foi gerado: {e}")),
            None => Err("o plano de corte não foi gerado".to_owned()),
        };
        match gerados {
            Ok(chapas) => arquivos.extend(chapas),
            Err(mensagem) => {
                livres.chapas = false;
                bloqueadas_no_resumo.chapas = true;
                erro_chapas = Some(mensagem);
            }
        }
    }
    // Os arquivos das chapas, na ordem do plano (só se saíram): o PDF do plano aponta cada um.
    let arquivos_das_chapas: Option<Vec<String>> = match &planejado {
        Some(Ok(plano)) if livres.chapas => Some(
            (0..plano.chapas.len())
                .map(nome_do_arquivo_da_chapa)
                .collect(),
        ),
        _ => None,
    };

    let mut resumo_plano = None;
    let mut erro_plano = None;
    if livres.plano
        && let Some(resultado) = planejado.clone()
    {
        match saida_do_plano(
            resultado,
            &projeto.meta().nome,
            &perfil.identificacao.nome,
            arquivos_das_chapas.as_deref(),
        ) {
            Ok((pdf, resumo)) => {
                arquivos.insert("plano.pdf".to_owned(), pdf);
                resumo_plano = Some(resumo);
            }
            Err((resumo, mensagem)) => {
                resumo_plano = Some(resumo);
                livres.plano = false;
                bloqueadas_no_resumo.plano = true;
                erro_plano = Some(mensagem);
            }
        }
    }

    let resumo_chapas = perfil.identificacao.saidas.chapas.then(|| {
        resumo_das_chapas(
            planejado.as_ref().and_then(|r| r.as_ref().ok()),
            &pecas,
            erro_chapas.as_deref(),
            livres.chapas,
        )
    });

    // Os programas da máquina, com os bytes de `gcode_do_projeto`. Sem nenhum (projeto sem chapa), o
    // G-code não conta como gerado.
    if let Some(saida) = &saida_gcode
        && livres.gcode
    {
        if saida.arquivos.is_empty() {
            livres.gcode = false;
            bloqueadas_no_resumo.gcode = true;
        } else {
            arquivos.extend(saida.arquivos.clone());
        }
    }
    let resumo_gcode = saida_gcode
        .as_ref()
        .map(|saida| resumo_do_gcode(saida, &verificacoes, livres.gcode));

    // As ferragens que furam peça, conferidas ou não, para a seção do resumo.
    let furadas: Vec<FerragemQueFura> = ferragens_que_furam(projeto, &pecas)
        .keys()
        .filter_map(|id| {
            let item = projeto.itens_ferragem().obter(*id)?;
            Some(FerragemQueFura {
                id: *id,
                codigo: item.codigo.clone(),
                nome: item.nome.clone(),
                conferido_em: item.conferido_em.clone(),
            })
        })
        .collect();

    // As informações do plano saem se alguma saída feita dele saiu (com `livres` já final).
    let informacoes =
        informacoes_da_exportacao(planejado.as_ref().and_then(|r| r.as_ref().ok()), livres);
    let dados = DadosDoResumo {
        obra: &projeto.meta().nome,
        perfil,
        data,
        versoes_do_desenho: &lista_de_versoes(projeto),
        pecas: pecas.len(),
        linhas_lista,
        linhas_orcamento,
        ferragens_linhas: ferragens.len(),
        ferragens_por_unidade: &ferragens_por_unidade(&ferragens),
        verificacoes: &verificacoes,
        saidas_bloqueadas: bloqueadas_no_resumo,
        dxf: resumo_dxf.as_ref(),
        etiquetas: resumo_etiquetas.as_ref(),
        plano: resumo_plano.as_ref(),
        chapas: resumo_chapas.as_ref(),
        ferragens_que_furam: &furadas,
        informacoes_do_plano: &informacoes,
        arquivos: &arquivos,
    };
    let resumo = escrever_resumo_com_gcode(&dados, resumo_gcode.as_ref());
    arquivos.insert("resumo.txt".to_owned(), resumo);
    Ok(Exportacao {
        arquivos,
        verificacoes,
        geradas: livres,
        erro_dxf,
        erro_etiquetas,
        erro_plano,
        erro_chapas,
        informacoes,
    })
}

/// As informações do plano: saem se alguma saída feita dele (PDF, chapas ou G-code) foi gerada.
fn informacoes_da_exportacao(plano: Option<&Plano>, geradas: Saidas) -> Vec<String> {
    match plano {
        Some(plano) if geradas.plano || geradas.chapas || geradas.gcode => {
            plano.informacoes.clone()
        }
        _ => Vec::new(),
    }
}

fn resumo_do_plano(plano: &crate::plano_corte::Plano) -> ResumoPlano {
    let pct = |v: f64| format!("{:.1} %", v * 100.0).replace('.', ",");
    let mut linhas: Vec<String> = plano
        .por_material
        .iter()
        .map(|m| {
            format!(
                "- {} {}: {} chapa(s) de {} x {}, {} peça(s), aproveitamento {}",
                m.nome_material,
                m.espessura,
                m.chapas,
                m.comprimento,
                m.largura,
                m.pecas,
                pct(m.aproveitamento)
            )
        })
        .collect();
    // Com nesting, o resumo diz a fresa e o espaço (o mesmo texto do PDF): a serra não existe
    // no arranjo, e quem ajusta a máquina por este registro usaria um espaço errado.
    let disposicao = match plano.nesting {
        Some(n) => crate::plano_pdf::fresa_e_espaco(n),
        None => format!("serra de {}", plano.serra),
    };
    linhas.push(format!(
        "- aproveitamento geral {}, {disposicao}",
        pct(plano.aproveitamento_total),
    ));
    ResumoPlano {
        chapas: plano.chapas.len(),
        linhas,
    }
}

/// Total de ferragens por unidade de compra ("un", "par"...): unidades diferentes não se somam.
fn ferragens_por_unidade(ferragens: &[FerragemAgregada]) -> BTreeMap<String, u32> {
    let mut total: BTreeMap<String, u32> = BTreeMap::new();
    for f in ferragens {
        let t = total.entry(f.unidade.clone()).or_insert(0);
        *t = t.saturating_add(f.quantidade);
    }
    total
}

const RESERVADOS: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];

const TAMANHO_MAXIMO_DO_NOME: usize = 60;

/// Tamanho máximo do nome da pasta de exportação (`<obra>-<perfil>-<data>`), sem o sufixo
/// `-2`, `-3`... O Windows limita o caminho inteiro a 260 caracteres; este limite deixa o resto
/// para a pasta pai e para `dxf/<número>_verso.dxf`.
pub const TAMANHO_MAXIMO_DA_PASTA: usize = 120;

/// Nome reservado do Windows (qualquer extensão): `CON`, `PRN`, `AUX`, `NUL`, `COM0`..`COM9`,
/// `LPT0`..`LPT9` (também com `¹ ² ³` no lugar do dígito), sem diferenciar maiúsculas.
fn nome_reservado(base: &str) -> bool {
    if RESERVADOS.iter().any(|r| r.eq_ignore_ascii_case(base)) {
        return true;
    }
    let mut cs = base.chars();
    let (Some(a), Some(b), Some(c), Some(d), None) =
        (cs.next(), cs.next(), cs.next(), cs.next(), cs.next())
    else {
        return false;
    };
    let prefixo: String = [a, b, c].iter().collect();
    (prefixo.eq_ignore_ascii_case("COM") || prefixo.eq_ignore_ascii_case("LPT"))
        && (d.is_ascii_digit() || matches!(d, '¹' | '²' | '³'))
}

/// Nome seguro para arquivo e pasta no Windows (e nos demais sistemas): troca por `_`
/// `\ / : * ? " < >`, `|` e caracteres de controle; tira espaços e pontos das pontas (o
/// Windows não aceita nome terminado neles); prefixa `_` nos nomes reservados (`CON`, `NUL`,
/// `COM0`..`COM9`, `LPT0`..`LPT9`, com ou sem extensão); limita a 60 caracteres; nome vazio vira
/// `sem-nome`.
pub fn sanear_nome(nome: &str) -> String {
    sanear_nome_ate(nome, TAMANHO_MAXIMO_DO_NOME)
}

fn sanear_nome_ate(nome: &str, maximo: usize) -> String {
    let trocado: String = nome
        .chars()
        .map(|c| {
            if c.is_control() || "\\/:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let limitado: String = trocado.chars().take(maximo).collect();
    let mut nome = limitado.trim_matches([' ', '.']).to_owned();
    if nome.is_empty() {
        return "sem-nome".to_owned();
    }
    let base = nome.split('.').next().unwrap_or("").trim_end();
    if nome_reservado(base) {
        nome.insert(0, '_');
        // O prefixo conta no limite.
        if nome.chars().count() > maximo {
            nome = nome.chars().take(maximo).collect::<String>();
            nome = nome.trim_end_matches([' ', '.']).to_owned();
        }
    }
    nome
}

/// Nome da pasta de exportação: `<obra>-<perfil>-<data>`, cada parte saneada, com no máximo
/// [`TAMANHO_MAXIMO_DA_PASTA`] caracteres no total. Quando passa, a data fica inteira (até 20
/// caracteres) e obra e perfil dividem o resto, a obra com a sobra do perfil curto.
fn nome_da_pasta(obra: &str, perfil: &str, data: &str) -> String {
    let data = sanear_nome_ate(data, 20);
    // Dois hífens separam as três partes.
    let resto = TAMANHO_MAXIMO_DA_PASTA.saturating_sub(data.chars().count() + 2);
    let perfil_inteiro = sanear_nome(perfil);
    let obra_inteira = sanear_nome(obra);
    let limite_perfil = perfil_inteiro.chars().count().min(resto / 2);
    let limite_obra = obra_inteira
        .chars()
        .count()
        .min(resto.saturating_sub(limite_perfil));
    let limite_perfil = perfil_inteiro
        .chars()
        .count()
        .min(resto.saturating_sub(limite_obra));
    let obra = sanear_nome_ate(&obra_inteira, limite_obra.max(1));
    let perfil = sanear_nome_ate(&perfil_inteiro, limite_perfil.max(1));
    format!("{obra}-{perfil}-{data}")
}

fn caminho_relativo_valido(relativo: &str) -> bool {
    !relativo.is_empty()
        && Path::new(relativo)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
        && !relativo.contains('\\')
}

/// Grava a exportação em `<destino_pai>/<obra>-<perfil>-<data>` (cada parte passa por
/// [`sanear_nome`] e o nome todo tem no máximo [`TAMANHO_MAXIMO_DA_PASTA`] caracteres). Nunca sobrescreve: se a pasta existe, tenta `-2`, `-3`... A pasta nova é
/// criada de forma exclusiva; se a gravação falhar no meio, a pasta criada é removida.
/// Devolve o caminho da pasta.
pub fn gravar_pasta(
    destino_pai: &Path,
    nome_obra: &str,
    perfil: &Perfil,
    data: &str,
    exportacao: &Exportacao,
) -> io::Result<PathBuf> {
    if let Some(ruim) = exportacao
        .arquivos
        .keys()
        .find(|c| !caminho_relativo_valido(c))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("caminho de arquivo inválido: {ruim}"),
        ));
    }
    fs::create_dir_all(destino_pai)?;
    let base = nome_da_pasta(nome_obra, &perfil.identificacao.nome, data);
    let mut tentativa = 1u32;
    let pasta = loop {
        let nome = if tentativa == 1 {
            base.clone()
        } else {
            format!("{base}-{tentativa}")
        };
        let candidata = destino_pai.join(nome);
        match fs::create_dir(&candidata) {
            Ok(()) => break candidata,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => tentativa += 1,
            Err(e) => return Err(e),
        }
    };
    let gravar = || -> io::Result<()> {
        for (relativo, bytes) in &exportacao.arquivos {
            let destino = pasta.join(relativo);
            if let Some(dir) = destino.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(destino, bytes)?;
        }
        Ok(())
    };
    match gravar() {
        Ok(()) => Ok(pasta),
        Err(e) => {
            // A pasta é nossa: acabou de ser criada por esta chamada.
            let _ = fs::remove_dir_all(&pasta);
            Err(e)
        }
    }
}

/// As linhas das chapas no `resumo.txt` (ver [`ResumoChapas`]): cada chapa com o arquivo, o
/// material, a espessura e os números das peças; ou o erro; ou, se não saíram por uma trava, o
/// aviso de que estão bloqueadas.
fn resumo_das_chapas(
    plano: Option<&Plano>,
    pecas: &[PecaFabricacao],
    erro: Option<&str>,
    geradas: bool,
) -> ResumoChapas {
    let linhas = match (erro, plano) {
        (Some(mensagem), _) => vec![format!(
            "Chapas: ERRO: as chapas não foram geradas: {mensagem}"
        )],
        (None, Some(plano)) if geradas => {
            let mut linhas = vec![format!(
                "Chapas: {} arquivo(s) em chapas/",
                plano.chapas.len()
            )];
            for (i, chapa) in plano.chapas.iter().enumerate() {
                let numeros: Vec<&str> = chapa
                    .pecas
                    .iter()
                    .filter_map(|p| pecas.get(p.indice).map(|peca| peca.numero.as_str()))
                    .collect();
                linhas.push(format!(
                    "- {}: material {}, espessura {}, peças {}",
                    nome_do_arquivo_da_chapa(i),
                    chapa.nome_material,
                    chapa.espessura,
                    numeros.join(", ")
                ));
            }
            linhas
        }
        _ => vec![
            "Chapas: não geradas (saída bloqueada pelas travas, ver Saídas bloqueadas)".to_owned(),
        ],
    };
    ResumoChapas { linhas }
}

/// O que o `resumo.txt` diz do G-code: os arquivos com as ferramentas, onde cada `GC001` acontece e o
/// roteiro de teste; ou, se ele não saiu, por quê.
fn resumo_do_gcode(saida: &SaidaGcode, verificacoes: &[Verificacao], gerado: bool) -> ResumoGcode {
    if !gerado {
        let mut linhas = vec!["G-code: não gerado".to_owned()];
        linhas.extend(
            verificacoes
                .iter()
                .filter(|v| v.nivel == Nivel::Erro && v.bloqueia.gcode)
                .map(|v| match &v.numero_peca {
                    Some(n) => format!("- por causa de {} [{n}] {}", v.codigo, v.mensagem),
                    None => format!("- por causa de {} {}", v.codigo, v.mensagem),
                }),
        );
        if linhas.len() == 1 {
            linhas.push("- o projeto não tem chapa para cortar".to_owned());
        }
        return ResumoGcode { linhas };
    }
    let mut linhas = vec![format!(
        "G-code: {} arquivo(s) em cnc/, NÃO VALIDADO em nenhuma máquina",
        saida.programas.len()
    )];
    for p in &saida.programas {
        let ferramentas: Vec<String> = p
            .ferramentas
            .iter()
            .map(|f| format!("T{} {} ({})", f.posicao, f.nome, f.diametro))
            .collect();
        linhas.push(format!(
            "- {}: material {}, espessura {}, ferramentas {}",
            p.arquivo,
            p.material,
            p.espessura,
            ferramentas.join(", ")
        ));
    }
    let avisos: Vec<&Verificacao> = verificacoes
        .iter()
        .filter(|v| v.codigo == "GC001")
        .collect();
    if !avisos.is_empty() {
        linhas.push("Onde cada aviso GC001 acontece".to_owned());
    }
    for v in avisos {
        let onde: Vec<String> = saida
            .onde_dos_avisos
            .get(&chave_do_aviso(v))
            .into_iter()
            .flatten()
            .map(|o| match o.linha {
                0 => format!("chapa {} (programa todo)", o.chapa),
                linha => format!("chapa {} (linha {linha})", o.chapa),
            })
            .collect();
        linhas.push(format!("- {}: {}", v.mensagem, onde.join(", ")));
    }
    linhas.push("Antes de cortar uma peça de verdade, nesta ordem:".to_owned());
    linhas.extend(ROTEIRO_DE_TESTE.iter().map(|l| (*l).to_owned()));
    ResumoGcode { linhas }
}

/// O roteiro de teste seguro de `docs/especificacoes/saida-gcode.md`, resumido.
const ROTEIRO_DE_TESTE: [&str; 6] = [
    "1. Abra o programa no simulador do comando, se houver, e veja o desenho e os limites.",
    "2. Confira na tabela do comando o comprimento (H) de cada ferramenta acima, se o programa usa G43.",
    "3. Sem chapa e com o zero do Z erguido mais que a espessura e a altura segura somadas, rode bloco a bloco, com o avanço reduzido e a mão na parada de emergência. Confira o T de cada troca, o sentido de X e Y, o canto do zero e a descida do Z.",
    "4. Com o zero no lugar, faça só um furo raso em material de sacrifício. Meça a posição e o fundo.",
    "5. Corte uma peça pequena. Meça os lados, o diâmetro dos furos e o fundo do rasgo.",
    "6. Só então corte uma chapa do projeto.",
];

/// Transforma o resultado do plano de corte no `plano.pdf` e no resumo, ou (erro) no resumo com
/// a mensagem do erro: um erro do plano derruba só o plano. `arquivos_das_chapas` são os nomes
/// dos DXF das chapas, se saíram (a página de cada chapa os cita).
fn saida_do_plano(
    resultado: Result<Plano, ErroPlano>,
    obra: &str,
    perfil: &str,
    arquivos_das_chapas: Option<&[String]>,
) -> Result<(Vec<u8>, ResumoPlano), (ResumoPlano, String)> {
    match resultado {
        Ok(plano) => Ok((
            gerar_plano_pdf(obra, perfil, &plano, arquivos_das_chapas),
            resumo_do_plano(&plano),
        )),
        Err(e) => Err((
            ResumoPlano {
                chapas: 0,
                linhas: vec![format!("ERRO: o plano de corte não foi gerado: {e}")],
            },
            e.to_string(),
        )),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::arquivo_de_maquina::ler_arquivo_de_maquina;
    use crate::maquina_no_perfil::perfil_da_maquina;
    use crate::perfil::perfis_de_fabrica;
    use crate::perfis_da_empresa::CatalogoDePerfis;
    use crate::plano_corte::contagem::zerar_e_contar;
    use crate::testes_comuns::{cena, chapa_mat, mm};

    fn perfil() -> Perfil {
        perfis_de_fabrica().remove(0)
    }

    fn pasta_de_teste(nome: &str) -> PathBuf {
        let p =
            std::env::temp_dir().join(format!("axiordos-fabricacao-{}-{nome}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn sanear_nomes() {
        assert_eq!(sanear_nome("Casa: Silva/Lima?"), "Casa_ Silva_Lima_");
        assert_eq!(sanear_nome("a\\b*c\"d<e>f|g"), "a_b_c_d_e_f_g");
        assert_eq!(sanear_nome("  obra. "), "obra");
        assert_eq!(sanear_nome("..."), "sem-nome");
        assert_eq!(sanear_nome(""), "sem-nome");
        assert_eq!(sanear_nome("CON"), "_CON");
        assert_eq!(sanear_nome("nul"), "_nul");
        assert_eq!(sanear_nome("com1.txt"), "_com1.txt");
        assert_eq!(sanear_nome("Console"), "Console");
        assert_eq!(sanear_nome("Cozinha da Léa"), "Cozinha da Léa");
        assert_eq!(sanear_nome(&"x".repeat(100)).chars().count(), 60);
    }

    #[test]
    fn sanear_nomes_reservados_do_windows() {
        for reservado in [
            "COM0", "com0", "COM9", "LPT0", "lpt0", "LPT9", "COM1", "NUL", "PRN", "AUX", "CON",
            "COM¹", "LPT²", "COM³", "CONIN$", "CONOUT$",
        ] {
            assert_eq!(sanear_nome(reservado), format!("_{reservado}"));
            // Com extensão também (o Windows ignora a extensão).
            assert_eq!(
                sanear_nome(&format!("{reservado}.txt")),
                format!("_{reservado}.txt")
            );
        }
        assert_eq!(sanear_nome("COM0 .dxf"), "_COM0 .dxf");
        for livre in ["COM10", "COM", "LPT", "COMA", "COM00", "Console", "LPT1a"] {
            assert_eq!(sanear_nome(livre), livre);
        }
    }

    #[test]
    fn nome_da_pasta_tem_limite_de_comprimento() {
        let longo = "ç".repeat(200);
        let nome = nome_da_pasta(&longo, &longo, &longo);
        assert!(nome.chars().count() <= TAMANHO_MAXIMO_DA_PASTA, "{nome}");
        assert_eq!(nome.split('-').count(), 3);
        // Só obra longa (já limitada a 60 por `sanear_nome`): perfil e data inteiros.
        let nome = nome_da_pasta(&longo, "Lista", "2026-12-04");
        assert_eq!(
            nome.chars().count(),
            60 + "-Lista-2026-12-04".len(),
            "{nome}"
        );
        assert!(nome.ends_with("-Lista-2026-12-04"), "{nome}");
        // Nome curto não muda.
        assert_eq!(
            nome_da_pasta("Obra: X", "Lista", "2026-12-04"),
            "Obra_ X-Lista-2026-12-04"
        );
        // A pasta gravada respeita o limite (e o sufixo da repetição).
        let raiz = pasta_de_teste("longo");
        let e = Exportacao {
            arquivos: BTreeMap::new(),
            verificacoes: vec![],
            geradas: Saidas::NENHUMA,
            erro_dxf: None,
            erro_etiquetas: None,
            erro_plano: None,
            erro_chapas: None,
            informacoes: Vec::new(),
        };
        let mut p = perfil();
        p.identificacao.nome = longo.clone();
        let a = gravar_pasta(&raiz, &longo, &p, "2026-12-04", &e).expect("1");
        let b = gravar_pasta(&raiz, &longo, &p, "2026-12-04", &e).expect("2");
        let tam = |c: &Path| c.file_name().unwrap().to_str().unwrap().chars().count();
        assert!(tam(&a) <= TAMANHO_MAXIMO_DA_PASTA);
        assert_eq!(tam(&b), tam(&a) + 2);
        let _ = fs::remove_dir_all(&raiz);
    }

    #[test]
    fn prefixo_de_nome_reservado_conta_no_limite_da_pasta() {
        // Obra "CON" + perfil e data longos: o `_` do prefixo não pode estourar o limite.
        let longo = "x".repeat(200);
        let nome = nome_da_pasta("CON", &longo, &longo);
        assert!(nome.chars().count() <= TAMANHO_MAXIMO_DA_PASTA, "{nome}");
        assert!(nome.starts_with("_CON-"), "{nome}");
        // O próprio saneamento limitado também conta o `_`.
        let s = sanear_nome_ate("CON", 3);
        assert!(s.chars().count() <= 3, "{s}");
    }

    #[test]
    fn grava_sem_sobrescrever() {
        let raiz = pasta_de_teste("grava");
        let mut arquivos = BTreeMap::new();
        arquivos.insert("lista.csv".to_owned(), b"a".to_vec());
        arquivos.insert("dxf/A-01-01.dxf".to_owned(), b"b".to_vec());
        let e = Exportacao {
            arquivos,
            verificacoes: vec![],
            geradas: Saidas::NENHUMA,
            erro_dxf: None,
            erro_etiquetas: None,
            erro_plano: None,
            erro_chapas: None,
            informacoes: Vec::new(),
        };
        let p = perfil();
        let a = gravar_pasta(&raiz, "Obra: X", &p, "2026-12-04", &e).expect("1");
        let b = gravar_pasta(&raiz, "Obra: X", &p, "2026-12-04", &e).expect("2");
        let c = gravar_pasta(&raiz, "Obra: X", &p, "2026-12-04", &e).expect("3");
        assert_eq!(
            a.file_name().and_then(|n| n.to_str()),
            Some("Obra_ X-Lista OpenCutList-2026-12-04")
        );
        assert_eq!(
            b.file_name().and_then(|n| n.to_str()),
            Some("Obra_ X-Lista OpenCutList-2026-12-04-2")
        );
        assert_eq!(
            c.file_name().and_then(|n| n.to_str()),
            Some("Obra_ X-Lista OpenCutList-2026-12-04-3")
        );
        assert_eq!(fs::read(a.join("lista.csv")).expect("lista"), b"a");
        assert_eq!(
            fs::read(c.join("dxf").join("A-01-01.dxf")).expect("dxf"),
            b"b"
        );
        let _ = fs::remove_dir_all(&raiz);
    }

    #[test]
    fn recusa_caminho_fora_da_pasta() {
        let raiz = pasta_de_teste("fora");
        for ruim in ["../fuga.txt", "/abs.txt", "a\\b.txt", ""] {
            let mut arquivos = BTreeMap::new();
            arquivos.insert(ruim.to_owned(), vec![]);
            let e = Exportacao {
                arquivos,
                verificacoes: vec![],
                geradas: Saidas::NENHUMA,
                erro_dxf: None,
                erro_etiquetas: None,
                erro_plano: None,
                erro_chapas: None,
                informacoes: Vec::new(),
            };
            let r = gravar_pasta(&raiz, "o", &perfil(), "d", &e);
            assert_eq!(r.expect_err(ruim).kind(), io::ErrorKind::InvalidInput);
        }
        let _ = fs::remove_dir_all(&raiz);
    }

    #[test]
    fn projeto_com_erro_nao_exporta() {
        // Peça maior que a chapa inteira (FB002, erro): bloqueia a lista.
        let mut c = cena();
        let grande = c.chapa(1, 3000.0, 500.0, 18.0, Default::default());
        c.inserir(grande);
        let r = exportar(&c.projeto, &perfil(), "2026-12-04", &BTreeSet::new());
        let Err(ErroExportacao::Bloqueada { erros, .. }) = r else {
            panic!("devia bloquear: {r:?}");
        };
        assert!(erros.iter().any(|v| v.codigo == "FB002"), "{erros:?}");
    }

    #[test]
    fn perfil_invalido_nao_exporta() {
        let c = cena();
        let mut p = perfil();
        p.lista.colunas.clear();
        let r = exportar(&c.projeto, &p, "2026-12-04", &BTreeSet::new());
        assert!(matches!(r, Err(ErroExportacao::PerfilInvalido(_))), "{r:?}");
    }

    #[test]
    fn resumo_do_plano_com_nesting_diz_fresa_e_espaco_e_nao_a_serra() {
        let mut c = cena();
        let ch = c.chapa(1, 600.0, 400.0, 18.0, modelo::Fitas::default());
        c.inserir(ch);
        let mut com = perfil();
        com.plano.nesting = Some(crate::perfil::ConfigNesting {
            diametro_da_fresa: Some(modelo::Medida::de_mm(6.0).expect("medida")),
            folga: modelo::Medida::de_mm(0.5).expect("medida"),
        });
        let pecas = pecas_do_projeto(&c.projeto, &com);
        let plano = crate::plano_corte::planejar(&c.projeto, &com, &pecas).expect("plano");
        let linha = resumo_do_plano(&plano)
            .linhas
            .last()
            .cloned()
            .expect("linha");
        assert!(
            linha.ends_with(", fresa de 6 mm, espaço de 6,5 mm entre peças"),
            "{linha}"
        );
        assert!(!linha.contains("serra"), "{linha}");
        // Sem nesting, a linha é a de hoje: a serra.
        let mut serra = perfil();
        serra.plano.nesting = None;
        let pecas = pecas_do_projeto(&c.projeto, &serra);
        let plano = crate::plano_corte::planejar(&c.projeto, &serra, &pecas).expect("plano");
        let linha = resumo_do_plano(&plano)
            .linhas
            .last()
            .cloned()
            .expect("linha");
        assert!(linha.ends_with(", serra de 4 mm"), "{linha}");
    }

    #[test]
    fn erro_do_plano_vira_resumo_com_a_mensagem_e_sem_pdf() {
        let erro = ErroPlano::NaoCabe {
            numero: "A-01-02".to_owned(),
        };
        let Err((resumo, mensagem)) = saida_do_plano(Err(erro.clone()), "Obra", "Plano", None)
        else {
            panic!("devia ser erro");
        };
        assert_eq!(mensagem, erro.to_string());
        assert!(mensagem.contains("A-01-02"), "{mensagem}");
        assert_eq!(resumo.chapas, 0);
        assert_eq!(resumo.linhas.len(), 1);
        assert!(
            resumo.linhas[0].starts_with("ERRO: o plano de corte não foi gerado: "),
            "{:?}",
            resumo.linhas
        );
        // Plano que saiu: PDF e resumo.
        let mut c = cena();
        let ch = c.chapa(1, 600.0, 400.0, 18.0, modelo::Fitas::default());
        c.inserir(ch);
        let perfil = perfis_de_fabrica().remove(2);
        let pecas = pecas_do_projeto(&c.projeto, &perfil);
        let plano = planejar(&c.projeto, &perfil, &pecas);
        let Ok((pdf, resumo)) = saida_do_plano(plano, "Obra", "Plano", None) else {
            panic!("devia sair o plano");
        };
        assert!(pdf.starts_with(b"%PDF"));
        assert!(resumo.chapas >= 1);
    }

    // O plano de corte sai uma vez só: a máquina genérica, como em `tests/gcode_na_exportacao.rs`.

    const MAQUINA_GENERICA: &[u8] = include_bytes!("../tests/dados/maquina-generica.axmaq");
    const DATA_DE_TESTE: &str = "2026-12-29";

    /// O perfil da máquina genérica importada, com as saídas que o teste ligar.
    fn com_saidas(lista: bool, plano: bool, chapas: bool, gcode: bool) -> Perfil {
        let arquivo =
            ler_arquivo_de_maquina(MAQUINA_GENERICA).expect("a máquina genérica é aceita");
        let mut p = perfil_da_maquina(&arquivo, &CatalogoDePerfis::novo(), "Router da oficina")
            .expect("a máquina genérica vira perfil");
        let s = &mut p.identificacao.saidas;
        s.lista = lista;
        s.etiquetas = false;
        s.dxf = false;
        s.orcamento = false;
        s.plano = plano;
        s.chapas = chapas;
        s.gcode = gcode;
        p
    }

    /// Projeto com duas chapas de 600 x 400 x 18 mm, sem usinagem, num móvel sem receita (como em
    /// `tests/comum`). A `cena()` não serve: o móvel dela tem receita, e as peças postas à mão dão
    /// CH027, que bloqueia a exportação.
    fn duas_chapas() -> Projeto {
        let mut p = Projeto::novo("Obra de teste");
        p.transacao("duas chapas", |tx| {
            let mdf = tx.inserir(chapa_mat("MDF 18", 18.0));
            let ambiente = tx.inserir(modelo::Ambiente {
                codigo: 0,
                nivel: None,
                nome: "Cozinha".into(),
                pe_direito: 2600.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let movel = tx.inserir_movel(modelo::Movel {
                proximo_numero_peca: 1,
                ambiente,
                nome: "Armário".into(),
                posicao: modelo::Transformacao::identidade(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            });
            for i in 0..2u16 {
                tx.inserir(modelo::Chapa {
                    numero: 0,
                    movel,
                    nome: Some(format!("Peça {}", i + 1)),
                    origem: modelo::Origem::Manual,
                    papel: modelo::Papel::Base,
                    comprimento: mm(600.0),
                    largura: mm(400.0),
                    espessura: mm(18.0),
                    material: mdf,
                    veio: modelo::Veio::Indiferente,
                    fitas: modelo::Fitas::default(),
                    usinagens: vec![],
                    posicao: modelo::Transformacao::identidade(),
                    etiquetas: vec![],
                });
            }
            Ok(())
        })
        .expect("montar o projeto de teste");
        p
    }

    /// Roda `exportar` com os avisos de `verificar_exportacao` aceitos e diz quantas vezes o
    /// `planejar` rodou nessa chamada. A conferência de `verificar_exportacao` fica fora da conta.
    fn exportar_contando(projeto: &Projeto, perfil: &Perfil) -> (usize, Exportacao) {
        let ciencias: BTreeSet<String> = verificar_exportacao(projeto, perfil)
            .iter()
            .filter(|v| v.nivel == Nivel::Aviso)
            .map(chave_do_aviso)
            .collect();
        let mut saida = None;
        let vezes = zerar_e_contar(|| {
            saida = Some(exportar(projeto, perfil, DATA_DE_TESTE, &ciencias));
        });
        (vezes, saida.expect("a exportação rodou").expect("exporta"))
    }

    #[test]
    fn com_gcode_plano_e_chapas_o_plano_e_montado_uma_vez() {
        let c = duas_chapas();
        let p = com_saidas(true, true, true, true);
        let (vezes, e) = exportar_contando(&c, &p);
        assert_eq!(vezes, 1);
        assert!(
            e.geradas.gcode && e.geradas.plano && e.geradas.chapas,
            "{:?}",
            e.geradas
        );
    }

    #[test]
    fn so_o_gcode_ligado_sai_com_o_plano_montado_uma_vez() {
        let c = duas_chapas();
        let p = com_saidas(true, false, false, true);
        let (vezes, e) = exportar_contando(&c, &p);
        assert_eq!(vezes, 1);
        assert!(e.geradas.gcode, "{:?}", e.geradas);
        assert!(e.arquivos.keys().any(|k| k.starts_with("cnc/")));
        assert!(!e.arquivos.contains_key("plano.pdf"));
        assert!(!e.arquivos.keys().any(|k| k.starts_with("chapas/")));
    }

    #[test]
    fn sem_gcode_plano_e_chapas_montam_o_plano_uma_vez() {
        let c = duas_chapas();
        let p = com_saidas(true, true, true, false);
        let (vezes, e) = exportar_contando(&c, &p);
        assert_eq!(vezes, 1);
        assert!(
            e.geradas.plano && e.geradas.chapas && !e.geradas.gcode,
            "{:?}",
            e.geradas
        );
    }

    #[test]
    fn maquina_de_exemplo_nao_gera_gcode_e_o_plano_sai_com_uma_conta() {
        let c = duas_chapas();
        let mut p = com_saidas(true, true, true, true);
        p.maquina.as_mut().expect("o perfil tem máquina").de_exemplo = true;
        let (vezes, e) = exportar_contando(&c, &p);
        assert_eq!(vezes, 1);
        assert!(
            !e.geradas.gcode && e.geradas.plano && e.geradas.chapas,
            "{:?}",
            e.geradas
        );
        assert!(e.verificacoes.iter().any(|v| v.codigo == "PF005"));
    }

    #[test]
    fn so_a_lista_nao_monta_o_plano() {
        let c = duas_chapas();
        let p = com_saidas(true, false, false, false);
        let (vezes, e) = exportar_contando(&c, &p);
        assert_eq!(vezes, 0);
        assert!(e.geradas.lista, "{:?}", e.geradas);
    }

    #[test]
    fn o_plano_do_gcode_e_o_mesmo_do_planejar() {
        let c = duas_chapas();
        let p = com_saidas(true, false, false, true);
        let pecas = pecas_do_projeto(&c, &p);
        let esperado = planejar(&c, &p, &pecas).expect("plano");
        assert_eq!(gcode_do_projeto(&c, &p).plano, Some(esperado));
    }

    #[test]
    fn informacoes_saem_so_com_uma_saida_do_plano() {
        let c = duas_chapas();
        let p = com_saidas(true, false, false, false);
        let mut plano = planejar(&c, &p, &pecas_do_projeto(&c, &p)).expect("plano");
        plano.informacoes = vec!["x".to_owned()];
        let um_x = vec!["x".to_owned()];
        let so = |geradas: Saidas| informacoes_da_exportacao(Some(&plano), geradas);
        assert_eq!(
            so(Saidas {
                gcode: true,
                ..Saidas::NENHUMA
            }),
            um_x
        );
        assert_eq!(
            so(Saidas {
                plano: true,
                ..Saidas::NENHUMA
            }),
            um_x
        );
        assert_eq!(
            so(Saidas {
                chapas: true,
                ..Saidas::NENHUMA
            }),
            um_x
        );
        assert!(so(Saidas::NENHUMA).is_empty());
        assert!(
            so(Saidas {
                lista: true,
                ..Saidas::NENHUMA
            })
            .is_empty()
        );
        assert!(informacoes_da_exportacao(None, Saidas::TODAS).is_empty());
    }

    /// Projeto com 130 peças livres de MDF 18: (1400 + i) x 1000 mm, i de 0 a 129. São 130 medidas
    /// diferentes, então o segundo cálculo do plano de corte não roda (ver `segundo_plano`).
    fn cento_e_trinta_pecas() -> Projeto {
        let mut p = Projeto::novo("Obra de teste");
        p.transacao("cento e trinta peças", |tx| {
            let mdf = tx.inserir(chapa_mat("MDF 18", 18.0));
            let ambiente = tx.inserir(modelo::Ambiente {
                codigo: 0,
                nivel: None,
                nome: "Cozinha".into(),
                pe_direito: 2600.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let movel = tx.inserir_movel(modelo::Movel {
                proximo_numero_peca: 1,
                ambiente,
                nome: "Armário".into(),
                posicao: modelo::Transformacao::identidade(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            });
            for i in 0..130u16 {
                tx.inserir(modelo::Chapa {
                    numero: 0,
                    movel,
                    nome: Some(format!("Peça {}", i + 1)),
                    origem: modelo::Origem::Manual,
                    papel: modelo::Papel::Base,
                    comprimento: mm(1400.0 + f64::from(i)),
                    largura: mm(1000.0),
                    espessura: mm(18.0),
                    material: mdf,
                    veio: modelo::Veio::Indiferente,
                    fitas: modelo::Fitas::default(),
                    usinagens: vec![],
                    posicao: modelo::Transformacao::identidade(),
                    etiquetas: vec![],
                });
            }
            Ok(())
        })
        .expect("montar o projeto de teste");
        p
    }

    const FRASE_DO_SEGUNDO_CALCULO: &str = "pedido grande demais para o segundo cálculo";

    #[test]
    fn so_o_gcode_ligado_leva_a_frase_do_segundo_calculo_ao_resumo() {
        let c = cento_e_trinta_pecas();
        let p = com_saidas(true, false, false, true);
        let (_, e) = exportar_contando(&c, &p);
        assert!(
            e.informacoes
                .iter()
                .any(|i| i.contains(FRASE_DO_SEGUNDO_CALCULO)),
            "{:?}",
            e.informacoes
        );
        let resumo = e
            .arquivos
            .get("resumo.txt")
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default();
        assert!(resumo.contains(FRASE_DO_SEGUNDO_CALCULO), "{resumo}");
    }

    #[test]
    fn maquina_de_exemplo_nao_leva_a_frase_do_segundo_calculo() {
        let c = cento_e_trinta_pecas();
        let mut p = com_saidas(true, false, false, true);
        p.maquina.as_mut().expect("o perfil tem máquina").de_exemplo = true;
        let (_, e) = exportar_contando(&c, &p);
        assert!(
            !e.informacoes
                .iter()
                .any(|i| i.contains(FRASE_DO_SEGUNDO_CALCULO)),
            "{:?}",
            e.informacoes
        );
        let resumo = e
            .arquivos
            .get("resumo.txt")
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default();
        assert!(!resumo.contains(FRASE_DO_SEGUNDO_CALCULO), "{resumo}");
    }

    #[test]
    fn plano_ligado_sem_gcode_leva_a_frase_do_segundo_calculo() {
        let c = cento_e_trinta_pecas();
        let p = com_saidas(true, true, false, false);
        let (_, e) = exportar_contando(&c, &p);
        assert!(
            e.informacoes
                .iter()
                .any(|i| i.contains(FRASE_DO_SEGUNDO_CALCULO)),
            "{:?}",
            e.informacoes
        );
    }
}
