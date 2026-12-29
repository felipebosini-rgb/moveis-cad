//! As operações da prancha sobre o projeto (etapa 6C): criar, renomear e apagar pranchas e vistas,
//! pôr, mover, redimensionar, travar e apagar janelas, e preencher o carimbo (inclusive aplicar o
//! carimbo importado de um DXF e voltar ao padrão, etapa 6D).
//!
//! **Uma operação, um passo de desfazer** do `Historico` do projeto (o mesmo desfazer único do
//! resto do programa): cada função abre **uma** transação do [`Mundo`] e, se recusa, não deixa
//! rastro (nada entra no histórico). As recusas voltam como `Err(texto)` em português, prontas
//! para a tela mostrar.
//!
//! # Janela travada
//!
//! Janela [`travada`](modelo::Janela::travada) **não mexe**: não move, não redimensiona, não muda
//! de vista, não é apagada e o enquadramento (`centro_vista`) não muda. As funções recusam antes
//! de tocar no desenho. Destravar é permitido (e vale por si só um passo de desfazer).
//!
//! # Escala
//!
//! A escala pertence à **vista** ([`mudar_escala_da_vista`]). Ao mudar, as janelas que mostram a
//! vista ganham a `altura_vista` coerente (`altura × denominador`), para a montagem não avisar
//! "a escala gravada na janela não é a da vista".

use std::collections::{HashMap, HashSet};

use cad2d::exibicao::OpcoesExibicao;
use cad2d::prancha::{
    DestinoDoCampo, EstadoDaVista, PacoteDoCarimbo, estado_e_documentos_da_vista,
    incorporar_carimbo,
};
use cad2d::vistas::{Escopo, LimitesDaVista, Olhar};
use modelo::{
    CampoAutomatico, ConteudoDaMarcenaria, DefinicaoDeVista, Desenho2D, DirecaoCardeal,
    Documento2D, DonoDesenho, Entidade2D, EscalaDaVista, EscopoDaVista, Forma2D, FormatoDaPrancha,
    Id, Janela, LadoDoOlhar, MAX_CARACTERES_DA_REVISAO, MargensDaPrancha, ModeloDoCarimbo, Movel,
    Ponto2D, PontoPlanta, Prancha, Projeto, TipoDaVista, Vetor3D, data_valida,
};

use super::carimbo_empresa::CarimboDaEmpresa;
use super::janela::{Retangulo, centro_vista_para_ponto, mover, redimensionar, tamanho_inicial};
use crate::planta::{Cardinal, Mundo, QueMostrar};

// ---------------------------------------------------------------------------------------
// Achar a janela
// ---------------------------------------------------------------------------------------

/// A folha aberta do desenho: a mesma que a montagem da prancha desenha.
pub(super) fn folha_aberta(doc: &Documento2D) -> Option<usize> {
    let n = doc.folhas.len();
    doc.folha_ativa
        .filter(|&i| i < n)
        .or_else(|| (n > 0).then_some(0))
}

/// Onde a janela mora: o desenho da prancha, a folha aberta e a posição na lista.
pub(super) struct Lugar {
    pub desenho: Id<Desenho2D>,
    pub folha: usize,
    pub posicao: usize,
}

pub(super) fn lugar_da_janela(
    projeto: &Projeto,
    prancha: Id<Prancha>,
    janela: Id<Entidade2D>,
) -> Result<(Lugar, Janela), String> {
    let (desenho, d) = projeto
        .vista()
        .desenho_da_prancha(prancha)
        .ok_or_else(|| "A prancha não tem desenho.".to_owned())?;
    let folha = folha_aberta(&d.documento).ok_or_else(|| "A prancha não tem folha.".to_owned())?;
    let (posicao, j) = d.documento.folhas[folha]
        .entidades
        .iter()
        .enumerate()
        .find_map(|(i, e)| match &e.forma {
            Forma2D::Janela(j) if e.id == janela => Some((i, j.clone())),
            _ => None,
        })
        .ok_or_else(|| "A janela não existe mais.".to_owned())?;
    Ok((
        Lugar {
            desenho,
            folha,
            posicao,
        },
        j,
    ))
}

/// A folha da prancha, como retângulo `[0, L] x [0, A]`, em mm.
pub fn retangulo_da_folha(p: &Prancha) -> Retangulo {
    let (l, a) = p.formato.dimensoes();
    Retangulo {
        x0: 0.0,
        y0: 0.0,
        x1: l,
        y1: a,
    }
}

/// Uma transação sobre as pranchas `alvos`: a edição e a marca de "editada" do caderno (B4
/// pendência) no mesmo passo de desfazer. Assim a prancha gerada que a pessoa mexeu não é
/// substituída na próxima geração do caderno.
fn transacao_das_pranchas<R>(
    mundo: &mut Mundo<'_>,
    alvos: &[Id<Prancha>],
    nome: &str,
    f: impl FnOnce(&mut modelo::Tx<'_>) -> Result<R, modelo::Erro>,
) -> Result<R, String> {
    mundo.transacao(nome, |tx| {
        let resultado = f(tx)?;
        for &prancha in alvos {
            cad2d::caderno::marcar_editada_na_transacao(tx, prancha)?;
        }
        Ok(resultado)
    })
}

/// Altera a janela `janela` da prancha numa transação (um passo). `f` recebe a janela e o
/// retângulo da folha e devolve o que fazer; recusa (`Err`) antes de qualquer mudança.
fn alterar_janela(
    mundo: &mut Mundo<'_>,
    nome: &str,
    prancha: Id<Prancha>,
    janela: Id<Entidade2D>,
    muda_o_enquadramento_ou_o_lugar: bool,
    f: impl FnOnce(&mut Janela, &Prancha) -> Result<(), String>,
) -> Result<(), String> {
    let (lugar, atual) = lugar_da_janela(mundo.projeto, prancha, janela)?;
    if atual.travada && muda_o_enquadramento_ou_o_lugar {
        return Err(format!(
            "A janela {} está travada: destrave para mexer nela.",
            atual.numero
        ));
    }
    let p = mundo
        .projeto
        .obter(prancha)
        .ok_or_else(|| "A prancha não existe mais.".to_owned())?
        .clone();
    let mut nova = atual;
    f(&mut nova, &p)?;
    transacao_das_pranchas(mundo, &[prancha], nome, |tx| {
        tx.alterar(lugar.desenho, |d: &mut Desenho2D| {
            if let Some(Forma2D::Janela(j)) = d.documento.folhas[lugar.folha]
                .entidades
                .get_mut(lugar.posicao)
                .map(|e| &mut e.forma)
            {
                *j = nova;
            }
        })
    })
}

// ---------------------------------------------------------------------------------------
// Pranchas
// ---------------------------------------------------------------------------------------

/// Cria uma prancha (com o desenho inicial: a folha vazia) de número igual ao próximo livre.
pub fn criar_prancha(
    mundo: &mut Mundo<'_>,
    nome: &str,
    formato: FormatoDaPrancha,
) -> Result<Id<Prancha>, String> {
    criar_prancha_com_carimbo(mundo, nome, formato, None)
}

/// Como [`criar_prancha`], e, se há **carimbo da empresa**, a prancha nova já nasce com ele (o
/// bloco entra na tabela de blocos do desenho dela e `carimbo.modelo` passa a `Bloco`), no **mesmo
/// passo** do desfazer. O que o carimbo traz de aviso (conflito de nome...) não existe aqui: o
/// desenho da prancha nova está vazio.
pub fn criar_prancha_com_carimbo(
    mundo: &mut Mundo<'_>,
    nome: &str,
    formato: FormatoDaPrancha,
    carimbo: Option<&CarimboDaEmpresa>,
) -> Result<Id<Prancha>, String> {
    let nome = nome.trim();
    let numero = mundo.projeto.vista().proximo_numero_de_prancha();
    mundo.transacao("Nova prancha", |tx| {
        let id = tx.criar_prancha(Prancha::nova(nome, numero, formato))?;
        if let Some(c) = carimbo {
            incorporar_na_prancha(tx, id, c.pacote())?;
        }
        Ok(id)
    })
}

/// Põe o carimbo no desenho da prancha e muda o modelo do carimbo para o bloco (dentro de uma
/// transação). Devolve os avisos da incorporação.
fn incorporar_na_prancha(
    tx: &mut modelo::Tx<'_>,
    prancha: Id<Prancha>,
    pacote: &PacoteDoCarimbo,
) -> Result<Vec<String>, modelo::Erro> {
    let desenho = tx.garantir_desenho_da_prancha(prancha)?;
    let incorporado = tx.alterar(desenho, |d: &mut Desenho2D| {
        incorporar_carimbo(&mut d.documento, pacote)
    })?;
    let nome_do_bloco = incorporado.nome_do_bloco;
    tx.alterar(prancha, |p: &mut Prancha| {
        p.carimbo.modelo = ModeloDoCarimbo::Bloco {
            nome: nome_do_bloco,
        }
    })?;
    Ok(incorporado.avisos)
}

/// Renomeia a prancha (e o desenho dela, que leva o mesmo nome).
pub fn renomear_prancha(
    mundo: &mut Mundo<'_>,
    prancha: Id<Prancha>,
    nome: &str,
) -> Result<(), String> {
    let nome = nome.trim().to_owned();
    transacao_das_pranchas(mundo, &[prancha], "Renomear prancha", |tx| {
        tx.alterar(prancha, |p: &mut Prancha| p.nome = nome.clone())?;
        if let Some((id, _)) = tx.projeto().desenho_da_prancha(prancha) {
            tx.alterar(id, |d: &mut Desenho2D| d.nome = nome.clone())?;
        }
        Ok(())
    })
}

/// Muda o número da prancha (único no projeto, maior que zero: a validação recusa o resto).
pub fn numerar_prancha(
    mundo: &mut Mundo<'_>,
    prancha: Id<Prancha>,
    numero: u32,
) -> Result<(), String> {
    transacao_das_pranchas(mundo, &[prancha], "Numerar prancha", |tx| {
        tx.alterar(prancha, |p: &mut Prancha| p.numero = numero)
    })
}

/// Muda o formato do papel; as margens voltam às da NBR 10068 do formato novo.
///
/// **Nenhuma janela se perde**: as janelas destravadas que ficariam fora da folha nova são trazidas
/// para dentro (o centro anda o mínimo, o tamanho não muda; se a janela é maior que a folha nova,
/// fica centrada), no mesmo passo de desfazer. As travadas não se mexem. Devolve o aviso para a
/// tela, se houve o que avisar: quantas janelas foram trazidas e quais travadas ficaram fora (a
/// montagem da prancha também avisa de toda janela que sai da folha).
pub fn mudar_formato(
    mundo: &mut Mundo<'_>,
    prancha: Id<Prancha>,
    formato: FormatoDaPrancha,
) -> Result<Option<String>, String> {
    let desenho = mundo
        .projeto
        .vista()
        .desenho_da_prancha(prancha)
        .map(|(id, _)| id);
    let limite = {
        let (l, a) = formato.dimensoes();
        Retangulo {
            x0: 0.0,
            y0: 0.0,
            x1: l,
            y1: a,
        }
    };
    let mut trazidas = 0usize;
    let mut presas: Vec<i32> = Vec::new();
    transacao_das_pranchas(mundo, &[prancha], "Formato da prancha", |tx| {
        tx.alterar(prancha, |p: &mut Prancha| {
            p.formato = formato;
            p.margens = MargensDaPrancha::nbr_10068(&formato);
        })?;
        if let Some(desenho) = desenho {
            tx.alterar(desenho, |d: &mut Desenho2D| {
                let Some(folha) = folha_aberta(&d.documento) else {
                    return;
                };
                for e in &mut d.documento.folhas[folha].entidades {
                    let Forma2D::Janela(j) = &mut e.forma else {
                        continue;
                    };
                    if j.numero == 1 {
                        continue;
                    }
                    let r = Retangulo::da_janela(j);
                    let dentro = r.x0 >= limite.x0 - 1e-9
                        && r.y0 >= limite.y0 - 1e-9
                        && r.x1 <= limite.x1 + 1e-9
                        && r.y1 <= limite.y1 + 1e-9;
                    if dentro {
                        continue;
                    }
                    if j.travada {
                        presas.push(j.numero);
                        continue;
                    }
                    let c = mover(&r, r.centro(), &limite).centro();
                    j.centro.x = c.x;
                    j.centro.y = c.y;
                    trazidas += 1;
                }
            })?;
        }
        Ok(())
    })?;
    let mut avisos: Vec<String> = Vec::new();
    if trazidas > 0 {
        avisos.push(format!(
            "{trazidas} janela(s) foram trazidas para dentro da folha nova."
        ));
    }
    if !presas.is_empty() {
        let lista: Vec<String> = presas.iter().map(i32::to_string).collect();
        avisos.push(format!(
            "A(s) janela(s) travada(s) {} ficaram fora da folha nova: destrave e mova.",
            lista.join(", ")
        ));
    }
    Ok((!avisos.is_empty()).then(|| avisos.join(" ")))
}

/// Apaga a prancha e o desenho dela (as vistas não mudam).
pub fn apagar_prancha(mundo: &mut Mundo<'_>, prancha: Id<Prancha>) -> Result<(), String> {
    mundo.transacao("Apagar prancha", |tx| {
        tx.remover_prancha_em_cascata(prancha)
    })
}

/// Escolhe a tabela de penas da prancha pelo nome (`None`: a padrão do programa). Não confere se a
/// tabela existe: o nome que não existe vira aviso e a padrão na hora de montar/exportar.
pub fn escolher_tabela_de_penas(
    mundo: &mut Mundo<'_>,
    prancha: Id<Prancha>,
    tabela: Option<&str>,
) -> Result<(), String> {
    let tabela = tabela
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned);
    transacao_das_pranchas(mundo, &[prancha], "Tabela de penas da prancha", |tx| {
        tx.alterar(prancha, |p: &mut Prancha| p.tabela_de_penas = tabela)
    })
}

// ---------------------------------------------------------------------------------------
// Carimbo
// ---------------------------------------------------------------------------------------

/// Preenche um campo **livre** do carimbo (`DESENHISTA`, `FASE`...). Valor vazio apaga o campo.
/// Campo automático (PROJETO, DATA...) é recusado: ele sai do projeto.
pub fn definir_campo_do_carimbo(
    mundo: &mut Mundo<'_>,
    prancha: Id<Prancha>,
    etiqueta: &str,
    valor: &str,
) -> Result<(), String> {
    if CampoAutomatico::da_etiqueta(etiqueta).is_some() {
        return Err(format!(
            "O campo {etiqueta} é automático: o valor sai do projeto e não se edita aqui."
        ));
    }
    // R4: os campos que o caderno usa para si (origem, modo, assinatura, não coube) não se editam à mão.
    if cad2d::caderno::e_campo_interno_do_caderno(etiqueta) {
        return Err(format!(
            "O campo {etiqueta} é do caderno e não se edita à mão: ele diz ao caderno o que a prancha é."
        ));
    }
    let etiqueta = etiqueta.to_owned();
    let valor = valor.trim().to_owned();
    // S2: campo do carimbo não marca a prancha como editada (a regeneração leva o campo à prancha nova).
    mundo.transacao("Campo do carimbo", |tx| {
        tx.alterar(prancha, |p: &mut Prancha| {
            if valor.is_empty() {
                p.carimbo.campos.remove(&etiqueta);
            } else {
                p.carimbo.campos.insert(etiqueta.clone(), valor.clone());
            }
        })
    })
}

/// Muda a revisão (`R00`, `R01`...): de 1 a [`MAX_CARACTERES_DA_REVISAO`] caracteres.
pub fn definir_revisao(
    mundo: &mut Mundo<'_>,
    prancha: Id<Prancha>,
    revisao: &str,
) -> Result<(), String> {
    let revisao = revisao.trim().to_owned();
    if revisao.is_empty() || revisao.chars().count() > MAX_CARACTERES_DA_REVISAO {
        return Err(format!(
            "A revisão precisa ter de 1 a {MAX_CARACTERES_DA_REVISAO} caracteres."
        ));
    }
    // S2: a revisão não marca a prancha como editada (a regeneração a leva à prancha nova).
    mundo.transacao("Revisão do carimbo", |tx| {
        tx.alterar(prancha, |p: &mut Prancha| p.carimbo.revisao = revisao)
    })
}

/// Fixa a data de emissão do carimbo (`AAAA-MM-DD`) ou, com `None`, volta a valer a data de hoje
/// na hora de mostrar, exportar e imprimir.
pub fn definir_data_do_carimbo(
    mundo: &mut Mundo<'_>,
    prancha: Id<Prancha>,
    data: Option<&str>,
) -> Result<(), String> {
    if let Some(d) = data
        && !data_valida(d)
    {
        return Err(format!("«{d}» não é uma data válida (use AAAA-MM-DD)."));
    }
    let data = data.map(str::to_owned);
    // S2: a data não marca a prancha como editada (a regeneração a leva à prancha nova).
    mundo.transacao("Data do carimbo", |tx| {
        tx.alterar(prancha, |p: &mut Prancha| p.carimbo.data = data)
    })
}

/// Em quais pranchas aplicar o carimbo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EscopoDoCarimbo {
    /// Só nesta prancha.
    Prancha(Id<Prancha>),
    /// Em todas as pranchas do projeto, num passo só do desfazer.
    Todas,
}

/// O que [`aplicar_carimbo_importado`] fez.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarimboAplicado {
    /// Quantas pranchas passaram a usar o carimbo.
    pub pranchas: usize,
    /// Avisos da aplicação (bloco renomeado por conflito, camada com outra definição...). Com mais de
    /// uma prancha, cada aviso diz a prancha.
    pub avisos: Vec<String>,
}

fn pranchas_do_escopo(
    projeto: &Projeto,
    escopo: EscopoDoCarimbo,
) -> Result<Vec<Id<Prancha>>, String> {
    match escopo {
        EscopoDoCarimbo::Prancha(id) => {
            if projeto.obter(id).is_some() {
                Ok(vec![id])
            } else {
                Err("A prancha não existe mais.".to_owned())
            }
        }
        EscopoDoCarimbo::Todas => {
            let ids: Vec<Id<Prancha>> = projeto
                .vista()
                .pranchas_em_ordem()
                .into_iter()
                .map(|(id, _)| id)
                .collect();
            if ids.is_empty() {
                Err("O projeto ainda não tem prancha.".to_owned())
            } else {
                Ok(ids)
            }
        }
    }
}

/// Aplica o carimbo importado (**um passo do desfazer**, em quantas pranchas forem): casa as
/// etiquetas conforme `destinos` (um por atributo do bloco, na ordem dele; ver
/// [`PacoteDoCarimbo::com_destinos`]), põe o bloco e o que ele usa na tabela de blocos do desenho
/// de cada prancha (renomeando em conflito, ver [`incorporar_carimbo`]) e muda o modelo do
/// carimbo para `Bloco { nome }`. Os campos livres que o usuário já preencheu ficam.
///
/// # Erros
///
/// Prancha que não existe, projeto sem pranchas (`Todas`), destinos que não conferem, projeto
/// somente leitura. Se recusa, nada muda e nada entra no histórico.
pub fn aplicar_carimbo_importado(
    mundo: &mut Mundo<'_>,
    escopo: EscopoDoCarimbo,
    pacote: &PacoteDoCarimbo,
    destinos: &[DestinoDoCampo],
) -> Result<CarimboAplicado, String> {
    let pacote = pacote.com_destinos(destinos).map_err(|e| e.to_string())?;
    let pranchas = pranchas_do_escopo(mundo.projeto, escopo)?;
    let nomes: Vec<String> = pranchas
        .iter()
        .map(|&id| {
            mundo
                .projeto
                .obter(id)
                .map(|p| p.nome.clone())
                .unwrap_or_default()
        })
        .collect();
    let varias = pranchas.len() > 1;
    transacao_das_pranchas(mundo, &pranchas, "Aplicar carimbo", |tx| {
        let mut avisos: Vec<String> = Vec::new();
        for (&id, nome_da_prancha) in pranchas.iter().zip(&nomes) {
            for a in incorporar_na_prancha(tx, id, &pacote)? {
                avisos.push(if varias {
                    format!("Prancha «{nome_da_prancha}»: {a}")
                } else {
                    a
                });
            }
        }
        Ok(CarimboAplicado {
            pranchas: pranchas.len(),
            avisos,
        })
    })
}

/// Volta ao carimbo padrão Axiordos (**um passo do desfazer**). O bloco da empresa continua na
/// tabela de blocos do desenho (sem uso, até a limpeza de blocos que o CAD 2D ainda não tem); o
/// próximo "aplicar" o reaproveita. Devolve quantas pranchas mudaram.
///
/// # Erros
///
/// Prancha que não existe; nenhuma das pranchas do escopo usa carimbo de bloco (nada a fazer, e
/// nenhum passo vazio entra no histórico).
pub fn voltar_ao_carimbo_padrao(
    mundo: &mut Mundo<'_>,
    escopo: EscopoDoCarimbo,
) -> Result<usize, String> {
    let pranchas: Vec<Id<Prancha>> = pranchas_do_escopo(mundo.projeto, escopo)?
        .into_iter()
        .filter(|&id| {
            mundo
                .projeto
                .obter(id)
                .is_some_and(|p| p.carimbo.modelo != ModeloDoCarimbo::AxiordosPadrao)
        })
        .collect();
    if pranchas.is_empty() {
        return Err("O carimbo já é o padrão Axiordos.".to_owned());
    }
    transacao_das_pranchas(mundo, &pranchas, "Voltar ao carimbo padrão", |tx| {
        for &id in &pranchas {
            tx.alterar(id, |p: &mut Prancha| {
                p.carimbo.modelo = ModeloDoCarimbo::AxiordosPadrao
            })?;
        }
        Ok(pranchas.len())
    })
}

// ---------------------------------------------------------------------------------------
// Vistas
// ---------------------------------------------------------------------------------------

fn escopo_para_modelo(e: Escopo) -> EscopoDaVista {
    match e {
        Escopo::Ambiente(ambiente) => EscopoDaVista::Ambiente { ambiente },
        Escopo::Nivel(nivel) => EscopoDaVista::Nivel { nivel },
        Escopo::Predio => EscopoDaVista::Predio,
    }
}

fn cardinal_para_modelo(c: Cardinal) -> DirecaoCardeal {
    match c {
        Cardinal::Norte => DirecaoCardeal::Norte,
        Cardinal::Sul => DirecaoCardeal::Sul,
        Cardinal::Leste => DirecaoCardeal::Leste,
        Cardinal::Oeste => DirecaoCardeal::Oeste,
    }
}

fn olhar_para_modelo(o: Olhar) -> LadoDoOlhar {
    match o {
        Olhar::ParaEsquerda => LadoDoOlhar::ParaEsquerda,
        Olhar::ParaDireita => LadoDoOlhar::ParaDireita,
    }
}

/// O que o seletor de vista da planta mostra, como definição de vista nomeada (`None` para o
/// "Desenho livre", que não é uma vista). A escala sai da `escala`; nome e escala padrão em
/// [`nome_padrao_da_vista`] e [`escala_padrao_da_vista`].
pub fn tipo_da_vista_do_seletor(que: &QueMostrar) -> Option<TipoDaVista> {
    Some(match *que {
        QueMostrar::Desenho => return None,
        QueMostrar::Planta(escopo) => TipoDaVista::Planta {
            escopo: escopo_para_modelo(escopo),
        },
        QueMostrar::Elevacao {
            parede,
            olhando_para,
        } => TipoDaVista::Elevacao {
            parede,
            olhando_para: cardinal_para_modelo(olhando_para),
        },
        QueMostrar::Corte {
            escopo,
            de,
            ate,
            olhar,
        } => TipoDaVista::Corte {
            escopo: escopo_para_modelo(escopo),
            de: PontoPlanta { x: de.x, y: de.y },
            ate: PontoPlanta { x: ate.x, y: ate.y },
            olhar: olhar_para_modelo(olhar),
        },
        QueMostrar::Detalhe(movel) => TipoDaVista::Detalhe { movel },
        QueMostrar::PlantaDeForro(escopo) => TipoDaVista::PlantaDeForro {
            escopo: escopo_para_modelo(escopo),
        },
        QueMostrar::PaginacaoDePiso {
            escopo,
            largura,
            altura,
        } => TipoDaVista::PaginacaoDePiso {
            escopo: escopo_para_modelo(escopo),
            largura_mm: largura,
            altura_mm: altura,
        },
    })
}

/// A escala sugerida para o tipo de vista: planta 1:50, elevação e corte 1:25, detalhe 1:10.
pub fn escala_padrao_da_vista(tipo: &TipoDaVista) -> EscalaDaVista {
    let d = match tipo {
        TipoDaVista::Planta { .. }
        | TipoDaVista::PlantaDoCaderno { .. }
        | TipoDaVista::PlantaDeForro { .. }
        | TipoDaVista::PaginacaoDePiso { .. } => 50,
        TipoDaVista::Elevacao { .. } | TipoDaVista::Corte { .. } => 25,
        TipoDaVista::Detalhe { .. } => 10,
        TipoDaVista::Fachada { .. } | TipoDaVista::Cobertura => 50,
        TipoDaVista::Situacao => 100,
        // Marcenaria (D8): externa, interna e corte 1:10; ficha 1:5; quadros 1:1.
        TipoDaVista::DetalheDeMarcenaria { conteudo, .. } => match conteudo {
            ConteudoDaMarcenaria::Externa
            | ConteudoDaMarcenaria::Interna { .. }
            | ConteudoDaMarcenaria::Corte { .. } => 10,
            ConteudoDaMarcenaria::FichaDePeca { .. } => 5,
            ConteudoDaMarcenaria::QuadroDePecas { .. }
            | ConteudoDaMarcenaria::QuadroDeFerragens { .. } => 1,
        },
    };
    EscalaDaVista::nova(d).unwrap_or_default()
}

/// O nome sugerido de uma vista de marcenaria (D8): "Externa de <móvel>", "Interna de <móvel>",
/// "Corte de <móvel>" (com ", trecho B" quando a receita tem mais de um trecho), "Peças de <móvel>"
/// e "Ferragens de <móvel>" (com ", folha 2" quando a página é a segunda ou depois), "Ficha de
/// <chapa>". Móvel ou chapa que sumiu: o `rotulo()` do tipo.
fn nome_da_marcenaria(
    projeto: &Projeto,
    tipo: &TipoDaVista,
    movel: Id<Movel>,
    conteudo: ConteudoDaMarcenaria,
) -> String {
    let letra = |trecho: u8| modelo::nome_do_trecho(usize::from(trecho));
    if let ConteudoDaMarcenaria::FichaDePeca { chapa } = conteudo {
        return projeto.obter(chapa).map_or_else(
            || tipo.rotulo().to_owned(),
            |c| format!("Ficha de {}", c.nome_exibido()),
        );
    }
    let Some(m) = projeto.obter(movel) else {
        return tipo.rotulo().to_owned();
    };
    let trechos = m.receita.as_ref().map_or(1, |r| r.trechos.len());
    let do_trecho = |trecho: u8| {
        if trechos > 1 {
            format!(", trecho {}", letra(trecho))
        } else {
            String::new()
        }
    };
    let da_folha = |pagina: u16| {
        if pagina > 0 {
            format!(", folha {}", u32::from(pagina) + 1)
        } else {
            String::new()
        }
    };
    match conteudo {
        ConteudoDaMarcenaria::Externa => format!("Externa de {}", m.nome),
        ConteudoDaMarcenaria::Interna { trecho } => {
            format!("Interna de {}{}", m.nome, do_trecho(trecho))
        }
        ConteudoDaMarcenaria::Corte { trecho, .. } => {
            format!("Corte de {}{}", m.nome, do_trecho(trecho))
        }
        ConteudoDaMarcenaria::QuadroDePecas { pagina } => {
            format!("Peças de {}{}", m.nome, da_folha(pagina))
        }
        ConteudoDaMarcenaria::QuadroDeFerragens { pagina } => {
            format!("Ferragens de {}{}", m.nome, da_folha(pagina))
        }
        ConteudoDaMarcenaria::FichaDePeca { .. } => tipo.rotulo().to_owned(),
    }
}

/// O nome sugerido: "Planta baixa", "Elevação Norte", "Corte A-A", "Detalhe de <móvel>"; com um
/// número no fim se já existe uma vista com esse nome.
pub fn nome_padrao_da_vista(projeto: &Projeto, tipo: &TipoDaVista) -> String {
    let base = match tipo {
        TipoDaVista::Planta { .. } => "Planta baixa".to_owned(),
        TipoDaVista::PlantaDoCaderno { .. } => "Planta do caderno".to_owned(),
        TipoDaVista::PlantaDeForro { .. } => "Planta de forro".to_owned(),
        TipoDaVista::PaginacaoDePiso { .. } => "Paginação de piso".to_owned(),
        TipoDaVista::Elevacao { olhando_para, .. } => format!(
            "Elevação {}",
            match olhando_para {
                DirecaoCardeal::Norte => "Norte",
                DirecaoCardeal::Sul => "Sul",
                DirecaoCardeal::Leste => "Leste",
                DirecaoCardeal::Oeste => "Oeste",
            }
        ),
        TipoDaVista::Corte { .. } => "Corte A-A".to_owned(),
        TipoDaVista::Detalhe { movel } => projeto.obter(*movel).map_or_else(
            || "Detalhe de móvel".to_owned(),
            |m| format!("Detalhe de {}", m.nome),
        ),
        TipoDaVista::Fachada { olhando_para } => {
            format!("Fachada {}", cad2d::vistas::nome_da_fachada(*olhando_para))
        }
        TipoDaVista::Cobertura => "Planta de cobertura".to_owned(),
        TipoDaVista::Situacao => "Planta de situação".to_owned(),
        TipoDaVista::DetalheDeMarcenaria { movel, conteudo } => {
            nome_da_marcenaria(projeto, tipo, *movel, *conteudo)
        }
    };
    let existe = |n: &str| projeto.vistas().iter().any(|(_, v)| v.nome == n);
    if !existe(&base) {
        return base;
    }
    (2..)
        .map(|k| format!("{base} {k}"))
        .find(|n| !existe(n))
        .unwrap_or(base)
}

/// Cria a vista nomeada `nome` de escala `1:escala` e tipo `tipo`.
pub fn criar_vista(
    mundo: &mut Mundo<'_>,
    nome: &str,
    escala: u32,
    tipo: TipoDaVista,
) -> Result<Id<DefinicaoDeVista>, String> {
    let escala = EscalaDaVista::nova(escala).ok_or_else(|| {
        format!("A escala 1:{escala} não existe (use 1:1, 1:2, 1:5, 1:10, 1:20, 1:25, 1:50, 1:75, 1:100, 1:200 ou 1:500).")
    })?;
    let nome = nome.trim().to_owned();
    mundo.transacao("Nova vista", |tx| {
        Ok(tx.inserir(DefinicaoDeVista::nova(nome, escala, tipo)))
    })
}

/// Cria a vista a partir do que o seletor de vista da aba Planta mostra agora. Nome e escala
/// `None`: os padrões.
pub fn criar_vista_do_seletor(
    mundo: &mut Mundo<'_>,
    que: &QueMostrar,
    nome: Option<&str>,
    escala: Option<u32>,
) -> Result<Id<DefinicaoDeVista>, String> {
    let tipo = tipo_da_vista_do_seletor(que).ok_or_else(|| {
        "O seletor está em «Desenho livre», que não é uma vista: escolha Planta, Elevação, Corte \
         ou Detalhe."
            .to_owned()
    })?;
    let nome = match nome.map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => n.to_owned(),
        None => nome_padrao_da_vista(mundo.projeto, &tipo),
    };
    let escala = escala.unwrap_or_else(|| escala_padrao_da_vista(&tipo).denominador());
    criar_vista(mundo, &nome, escala, tipo)
}

pub fn renomear_vista(
    mundo: &mut Mundo<'_>,
    vista: Id<DefinicaoDeVista>,
    nome: &str,
) -> Result<(), String> {
    let nome = nome.trim().to_owned();
    mundo.transacao("Renomear vista", |tx| {
        tx.alterar(vista, |v: &mut DefinicaoDeVista| v.nome = nome.clone())?;
        if let Some((id, _)) = tx.projeto().desenho_da_vista(vista) {
            tx.alterar(id, |d: &mut Desenho2D| d.nome = nome.clone())?;
        }
        Ok(())
    })
}

/// Muda a escala da vista (1:`escala`) e acerta a `altura_vista` das janelas que a mostram.
pub fn mudar_escala_da_vista(
    mundo: &mut Mundo<'_>,
    vista: Id<DefinicaoDeVista>,
    escala: u32,
) -> Result<(), String> {
    let nova =
        EscalaDaVista::nova(escala).ok_or_else(|| format!("A escala 1:{escala} não existe."))?;
    // As janelas que mostram a vista, em todas as pranchas e folhas.
    let mut janelas: Vec<(Id<Desenho2D>, usize, usize)> = Vec::new();
    let mut travadas = 0;
    for (id, d) in mundo.projeto.desenhos().iter() {
        for (f, folha) in d.documento.folhas.iter().enumerate() {
            for (i, e) in folha.entidades.iter().enumerate() {
                if let Forma2D::Janela(j) = &e.forma
                    && j.vista == Some(vista)
                {
                    if j.travada {
                        travadas += 1;
                    }
                    janelas.push((id, f, i));
                }
            }
        }
    }
    if travadas > 0 {
        return Err(format!(
            "A escala não muda: {travadas} janela(s) que mostram a vista estão travadas."
        ));
    }
    let den = f64::from(nova.denominador());
    mundo.transacao("Escala da vista", |tx| {
        tx.alterar(vista, |v: &mut DefinicaoDeVista| v.escala = nova)?;
        for (desenho, f, i) in janelas {
            tx.alterar(desenho, |d: &mut Desenho2D| {
                if let Some(Forma2D::Janela(j)) = d.documento.folhas[f]
                    .entidades
                    .get_mut(i)
                    .map(|e| &mut e.forma)
                {
                    j.altura_vista = j.altura * den;
                }
            })?;
        }
        Ok(())
    })
}

/// Apaga a vista e o desenho livre dela. As janelas que a mostravam **ficam na folha**, só com a
/// borda e um aviso na montagem; desfazer traz tudo de volta.
pub fn apagar_vista(mundo: &mut Mundo<'_>, vista: Id<DefinicaoDeVista>) -> Result<(), String> {
    mundo.transacao("Apagar vista", |tx| tx.remover_vista_em_cascata(vista))
}

/// Religa as cotas do desenho livre da vista ao modelo atual e grava (um passo de desfazer).
/// Devolve se algo mudou. Sem desenho livre, ou com a vista indisponível, nada muda.
///
/// A edição na vista já faz isso junto do comando (ver `executar_lote_em`); esta é a operação
/// explícita ("Atualizar cotas") para quando a tela quiser a religação sem outro comando.
pub fn religar_cotas_da_vista(
    mundo: &mut Mundo<'_>,
    vista: Id<DefinicaoDeVista>,
) -> Result<bool, String> {
    let Some((desenho, guardado)) = mundo
        .projeto
        .vista()
        .desenho_da_vista(vista)
        .map(|(id, d)| (id, d.documento.clone()))
    else {
        return Ok(false);
    };
    let (estado, docs) =
        estado_e_documentos_da_vista(mundo.projeto, vista, LimitesDaVista::default());
    if let EstadoDaVista::Indisponivel(m) = estado {
        return Err(format!("A vista está indisponível ({m})."));
    }
    let Some(religado) = docs.livre else {
        return Ok(false);
    };
    if religado == guardado {
        return Ok(false);
    }
    mundo.transacao("Religar cotas da vista", |tx| {
        tx.alterar(desenho, |d: &mut Desenho2D| d.documento = religado)
    })?;
    Ok(true)
}

// ---------------------------------------------------------------------------------------
// Janelas
// ---------------------------------------------------------------------------------------

/// Põe na folha da prancha uma janela que mostra `vista`.
///
/// - **Tamanho**: a `extensao` da vista (a caixa do que ela desenha, em mm do modelo; quem chama a
///   tira da vista montada) na escala dela, limitada à área útil (ver [`tamanho_inicial`]).
/// - **Lugar**: centrada em `onde` (mm de papel), ou no meio da área útil; empurrada para dentro da
///   área útil.
/// - **Enquadramento**: `centro_vista` no meio da extensão.
///
/// Devolve o id da janela (entidade da folha).
pub fn criar_janela(
    mundo: &mut Mundo<'_>,
    prancha: Id<Prancha>,
    vista: Id<DefinicaoDeVista>,
    onde: Option<Ponto2D>,
    extensao: Option<(Ponto2D, Ponto2D)>,
) -> Result<Id<Entidade2D>, String> {
    let p = mundo
        .projeto
        .obter(prancha)
        .ok_or_else(|| "A prancha não existe mais.".to_owned())?
        .clone();
    let definicao = mundo
        .projeto
        .obter(vista)
        .ok_or_else(|| "A vista não existe mais.".to_owned())?;
    let den = definicao.escala.denominador();
    let area = p.area_util();
    let (l, a) = tamanho_inicial(extensao, den, area);
    let util = Retangulo {
        x0: area[0],
        y0: area[1],
        x1: area[2],
        y1: area[3],
    };
    let centro = onde.unwrap_or_else(|| util.centro());
    let r = mover(&Retangulo::de_centro(centro, l, a), centro, &util);
    let meio = extensao.map_or(Ponto2D::novo(0.0, 0.0), |(mn, mx)| {
        Ponto2D::novo((mn.x + mx.x) / 2.0, (mn.y + mx.y) / 2.0)
    });
    let c = r.centro();
    let janela_id = Id::<Entidade2D>::novo();
    transacao_das_pranchas(mundo, &[prancha], "Pôr vista na prancha", |tx| {
        let desenho = tx.garantir_desenho_da_prancha(prancha)?;
        tx.alterar(desenho, |d: &mut Desenho2D| {
            let folha = folha_aberta(&d.documento).unwrap_or_else(|| {
                d.documento.folhas.push(modelo::Folha::nova(d.nome.clone()));
                d.documento.folha_ativa = Some(d.documento.folhas.len() - 1);
                d.documento.folhas.len() - 1
            });
            let proximo = d.documento.folhas[folha]
                .entidades
                .iter()
                .filter_map(|e| match &e.forma {
                    Forma2D::Janela(j) => Some(j.numero),
                    _ => None,
                })
                .max()
                .map_or(2, |m| m.max(1) + 1);
            let janela = Janela {
                centro: Vetor3D::novo(c.x, c.y, 0.0),
                largura: r.largura(),
                altura: r.altura(),
                numero: proximo,
                centro_vista: Vetor3D::novo(meio.x, meio.y, 0.0),
                altura_vista: r.altura() * f64::from(den),
                vista: Some(vista),
                ..Janela::default()
            };
            let mut e = Entidade2D::nova(Forma2D::Janela(janela));
            e.id = janela_id;
            d.documento.folhas[folha].entidades.push(e);
        })?;
        Ok(())
    })?;
    Ok(janela_id)
}

/// Move a janela para o centro `centro` (mm de papel), sem sair da folha.
pub fn mover_janela(
    mundo: &mut Mundo<'_>,
    prancha: Id<Prancha>,
    janela: Id<Entidade2D>,
    centro: Ponto2D,
) -> Result<(), String> {
    alterar_janela(mundo, "Mover janela", prancha, janela, true, |j, p| {
        let r = mover(&Retangulo::da_janela(j), centro, &retangulo_da_folha(p));
        let c = r.centro();
        if (c.x - j.centro.x).abs() < 1e-9 && (c.y - j.centro.y).abs() < 1e-9 {
            return Err("A janela já está nesse lugar.".to_owned());
        }
        j.centro.x = c.x;
        j.centro.y = c.y;
        Ok(())
    })
}

/// Muda o retângulo da janela para `novo` (mm de papel). O que a janela mostra **fica parado no
/// papel** (o recorte muda, o desenho não anda): o `centro_vista` acompanha o deslocamento do
/// centro da janela e a `altura_vista` a altura nova.
pub fn redimensionar_janela(
    mundo: &mut Mundo<'_>,
    prancha: Id<Prancha>,
    janela: Id<Entidade2D>,
    canto: super::janela::Canto,
    para: Ponto2D,
) -> Result<(), String> {
    alterar_janela(
        mundo,
        "Redimensionar janela",
        prancha,
        janela,
        true,
        |j, p| {
            let antes = Retangulo::da_janela(j);
            let novo = redimensionar(&antes, canto, para, &retangulo_da_folha(p));
            if (novo.x0 - antes.x0).abs() < 1e-9
                && (novo.y0 - antes.y0).abs() < 1e-9
                && (novo.x1 - antes.x1).abs() < 1e-9
                && (novo.y1 - antes.y1).abs() < 1e-9
            {
                return Err("A janela já tem esse tamanho.".to_owned());
            }
            let (c0, c1) = (antes.centro(), novo.centro());
            let s = j.escala();
            if s > 0.0 && j.giro.abs() < 1e-9 {
                // O conteúdo fica parado no papel: papel = centro + s (P - centro_vista).
                j.centro_vista.x += (c1.x - c0.x) / s;
                j.centro_vista.y += (c1.y - c0.y) / s;
            }
            j.centro.x = c1.x;
            j.centro.y = c1.y;
            j.largura = novo.largura();
            j.altura = novo.altura();
            if s > 0.0 {
                j.altura_vista = j.altura / s;
            }
            Ok(())
        },
    )
}

/// Trava ou destrava a janela (travada não move, não redimensiona, não muda de vista nem de
/// enquadramento, e não é apagada).
pub fn travar_janela(
    mundo: &mut Mundo<'_>,
    prancha: Id<Prancha>,
    janela: Id<Entidade2D>,
    travar: bool,
) -> Result<(), String> {
    alterar_janela(
        mundo,
        if travar {
            "Travar janela"
        } else {
            "Destravar janela"
        },
        prancha,
        janela,
        false,
        |j, _| {
            if j.travada == travar {
                return Err(format!(
                    "A janela {} já está {}.",
                    j.numero,
                    if travar { "travada" } else { "destravada" }
                ));
            }
            j.travada = travar;
            Ok(())
        },
    )
}

/// Troca a vista que a janela mostra (a escala passa a ser a da vista nova).
pub fn trocar_vista_da_janela(
    mundo: &mut Mundo<'_>,
    prancha: Id<Prancha>,
    janela: Id<Entidade2D>,
    vista: Id<DefinicaoDeVista>,
) -> Result<(), String> {
    let den = mundo
        .projeto
        .obter(vista)
        .ok_or_else(|| "A vista não existe mais.".to_owned())?
        .escala
        .denominador();
    alterar_janela(
        mundo,
        "Trocar a vista da janela",
        prancha,
        janela,
        true,
        |j, _| {
            if j.vista == Some(vista) {
                return Err("A janela já mostra essa vista.".to_owned());
            }
            j.vista = Some(vista);
            j.altura_vista = j.altura * f64::from(den);
            Ok(())
        },
    )
}

/// Enquadra a janela: põe o ponto `ponto` da vista (mm do modelo) no meio dela, com o giro e o
/// alvo da janela em conta (O6: `centro_vista` é o ponto já girado).
pub fn enquadrar_janela_em(
    mundo: &mut Mundo<'_>,
    prancha: Id<Prancha>,
    janela: Id<Entidade2D>,
    ponto: Ponto2D,
) -> Result<(), String> {
    alterar_janela(
        mundo,
        "Enquadrar a janela",
        prancha,
        janela,
        true,
        |j, _| {
            let cv = centro_vista_para_ponto(j, ponto);
            if (cv.x - j.centro_vista.x).abs() < 1e-9 && (cv.y - j.centro_vista.y).abs() < 1e-9 {
                return Err("A janela já está enquadrada aí.".to_owned());
            }
            j.centro_vista.x = cv.x;
            j.centro_vista.y = cv.y;
            Ok(())
        },
    )
}

/// Refaz o tamanho e o enquadramento da janela como na criação: a extensão da vista na escala
/// dela, limitada à área útil, com o centro da janela parado.
pub fn ajustar_janela_a_vista(
    mundo: &mut Mundo<'_>,
    prancha: Id<Prancha>,
    janela: Id<Entidade2D>,
    extensao: Option<(Ponto2D, Ponto2D)>,
) -> Result<(), String> {
    alterar_janela(
        mundo,
        "Ajustar a janela à vista",
        prancha,
        janela,
        true,
        |j, p| {
            let area = p.area_util();
            let den = if j.escala() > 0.0 {
                (1.0 / j.escala()).round()
            } else {
                1.0
            };
            let (l, a) = tamanho_inicial(extensao, den as u32, area);
            let util = Retangulo {
                x0: area[0],
                y0: area[1],
                x1: area[2],
                y1: area[3],
            };
            let r = mover(
                &Retangulo::de_centro(Ponto2D::novo(j.centro.x, j.centro.y), l, a),
                Ponto2D::novo(j.centro.x, j.centro.y),
                &util,
            );
            let c = r.centro();
            j.centro.x = c.x;
            j.centro.y = c.y;
            j.largura = r.largura();
            j.altura = r.altura();
            j.altura_vista = r.altura() * den;
            if let Some((mn, mx)) = extensao {
                j.centro_vista.x = (mn.x + mx.x) / 2.0;
                j.centro_vista.y = (mn.y + mx.y) / 2.0;
            }
            Ok(())
        },
    )
}

/// Apaga a janela da folha (travada: recusa).
pub fn apagar_janela(
    mundo: &mut Mundo<'_>,
    prancha: Id<Prancha>,
    janela: Id<Entidade2D>,
) -> Result<(), String> {
    let (lugar, atual) = lugar_da_janela(mundo.projeto, prancha, janela)?;
    if atual.travada {
        return Err(format!(
            "A janela {} está travada: destrave para apagar.",
            atual.numero
        ));
    }
    transacao_das_pranchas(mundo, &[prancha], "Apagar janela", |tx| {
        tx.alterar(lugar.desenho, |d: &mut Desenho2D| {
            d.documento.folhas[lugar.folha]
                .entidades
                .remove(lugar.posicao);
        })
    })
}

// ---------------------------------------------------------------------------------------
// Consultas para os painéis
// ---------------------------------------------------------------------------------------

/// Uma linha da lista de pranchas.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaDaPrancha {
    pub id: Id<Prancha>,
    pub numero: u32,
    pub nome: String,
    /// "A3 paisagem · 2 vistas".
    pub info: String,
}

/// As pranchas em ordem de número, para a lista da esquerda.
pub fn linhas_das_pranchas(projeto: &Projeto) -> Vec<LinhaDaPrancha> {
    // O desenho de cada prancha, montado uma vez: o primeiro de cada dono, como `desenho_da_prancha`.
    let mut desenho_de: HashMap<Id<Prancha>, &Desenho2D> = HashMap::new();
    for (_, d) in projeto.desenhos().iter() {
        if let DonoDesenho::Prancha { prancha } = d.dono {
            desenho_de.entry(prancha).or_insert(d);
        }
    }
    projeto
        .vista()
        .pranchas_em_ordem()
        .into_iter()
        .map(|(id, p)| {
            let n = desenho_de
                .get(&id)
                .map_or(0, |d| modelo::vistas_do_desenho(projeto.vista(), d).len());
            LinhaDaPrancha {
                id,
                numero: p.numero,
                nome: p.nome.clone(),
                info: format!(
                    "{} · {} {}",
                    p.formato.rotulo(),
                    n,
                    if n == 1 { "vista" } else { "vistas" }
                ),
            }
        })
        .collect()
}

/// Uma linha da lista de vistas do projeto.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaDaVista {
    pub id: Id<DefinicaoDeVista>,
    pub nome: String,
    pub escala: EscalaDaVista,
    /// "Planta", "Elevação", "Corte" ou "Detalhe de móvel".
    pub tipo: &'static str,
    /// Em quantas janelas (de todas as pranchas) a vista aparece.
    pub janelas: usize,
    /// A vista tem anotações desenhadas (desenho livre).
    pub tem_anotacoes: bool,
}

/// As vistas do projeto, por nome.
pub fn linhas_das_vistas(projeto: &Projeto) -> Vec<LinhaDaVista> {
    // Uma passada por todos os desenhos: as janelas de cada vista e as vistas com desenho próprio.
    let mut janelas: HashMap<Id<DefinicaoDeVista>, usize> = HashMap::new();
    let mut com_anotacao: HashSet<Id<DefinicaoDeVista>> = HashSet::new();
    for (_, d) in projeto.desenhos().iter() {
        if let DonoDesenho::Vista { vista } = d.dono {
            com_anotacao.insert(vista);
        }
        for folha in &d.documento.folhas {
            for e in &folha.entidades {
                if let Forma2D::Janela(Janela {
                    vista: Some(vista), ..
                }) = &e.forma
                {
                    *janelas.entry(*vista).or_insert(0) += 1;
                }
            }
        }
    }
    let mut v: Vec<LinhaDaVista> = projeto
        .vistas()
        .iter()
        .map(|(id, d)| LinhaDaVista {
            id,
            nome: d.nome.clone(),
            escala: d.escala,
            tipo: d.tipo.rotulo(),
            janelas: janelas.get(&id).copied().unwrap_or(0),
            tem_anotacoes: com_anotacao.contains(&id),
        })
        .collect();
    v.sort_by(|a, b| {
        a.nome
            .to_lowercase()
            .cmp(&b.nome.to_lowercase())
            .then(a.id.cmp(&b.id))
    });
    v
}

/// O que uma janela é, para o painel de propriedades.
#[derive(Clone, Debug, PartialEq)]
pub struct InfoDaJanela {
    pub id: Id<Entidade2D>,
    pub numero: i32,
    pub vista: Option<Id<DefinicaoDeVista>>,
    pub nome_da_vista: Option<String>,
    pub escala: Option<EscalaDaVista>,
    pub retangulo: Retangulo,
    pub travada: bool,
    pub ligada: bool,
}

/// As janelas de vista da prancha (a folha aberta; sem a janela 1, a da própria folha), na ordem
/// da lista (a última fica por cima).
pub fn janelas_da_prancha(projeto: &Projeto, prancha: Id<Prancha>) -> Vec<InfoDaJanela> {
    let Some((_, d)) = projeto.vista().desenho_da_prancha(prancha) else {
        return Vec::new();
    };
    let Some(f) = folha_aberta(&d.documento) else {
        return Vec::new();
    };
    d.documento.folhas[f]
        .entidades
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Janela(j) if j.numero != 1 => {
                let definicao = j.vista.and_then(|v| projeto.obter(v));
                Some(InfoDaJanela {
                    id: e.id,
                    numero: j.numero,
                    vista: j.vista,
                    nome_da_vista: definicao.map(|v| v.nome.clone()),
                    escala: definicao.map(|v| v.escala),
                    retangulo: Retangulo::da_janela(j),
                    travada: j.travada,
                    ligada: j.estado != 0,
                })
            }
            _ => None,
        })
        .collect()
}

/// A extensão (a caixa do que a vista desenha) com opções padrão, sem cache: para quem não tem a
/// vista montada (testes e a operação isolada). A sessão da prancha usa o cache.
pub fn extensao_da_vista(
    projeto: &Projeto,
    vista: Id<DefinicaoDeVista>,
) -> Option<(Ponto2D, Ponto2D)> {
    let den_da_vista = projeto.obter(vista).map(|d| d.escala.denominador());
    let v = cad2d::prancha::gerar_vista(
        projeto,
        vista,
        LimitesDaVista::default(),
        &OpcoesExibicao::default(),
    );
    match v.estado {
        EstadoDaVista::Pronta => v
            .exibicao
            .limites()
            .map(|(mn, mx)| alargar_extensao((mn, mx), den_da_vista.unwrap_or(1))),
        EstadoDaVista::Indisponivel(_) => None,
    }
}

/// Alarga a caixa do que a vista desenha com a folga da janela nova. Os limites contam só o ponto
/// de inserção dos textos, e o título que a montagem da prancha escreve embaixo da janela (o nome
/// da vista e, abaixo dele, "ESC. 1:25"; ver `cad2d::prancha`) ocupa a faixa de baixo da janela: a
/// folga de baixo é maior para caber as duas linhas.
pub fn alargar_extensao((mn, mx): (Ponto2D, Ponto2D), denominador: u32) -> (Ponto2D, Ponto2D) {
    let d = f64::from(denominador.max(1));
    let (lado, baixo) = (FOLGA_DA_JANELA_MM * d, FOLGA_INFERIOR_DA_JANELA_MM * d);
    (
        Ponto2D::novo(mn.x - lado, mn.y - baixo),
        Ponto2D::novo(mx.x + lado, mx.y + lado),
    )
}

/// A folga, em mm de papel, que a janela nova deixa em volta do desenho da vista.
pub const FOLGA_DA_JANELA_MM: f64 = 5.0;

/// A folga de baixo, em mm de papel: cabe o título da vista e a linha da escala logo abaixo dele.
pub const FOLGA_INFERIOR_DA_JANELA_MM: f64 = 12.0;
