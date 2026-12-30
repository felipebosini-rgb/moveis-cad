//! Plano de corte: em quais chapas inteiras cada peça física vai e onde fica.
//!
//! # Algoritmo (honesto, não ótimo)
//!
//! Guilhotina em **duas etapas por faixas** (strips), com first-fit decreasing:
//!
//! 1. As peças se agrupam por (material, espessura). Cada grupo usa a chapa inteira do cadastro
//!    do material menos o refilo de cada borda (a **área útil**). Uma peça por peça física: peça
//!    de quantidade 3 entra três vezes.
//! 2. Cada peça tem uma ou duas orientações permitidas. Se a chapa tem veio, a peça com veio
//!    **não gira**: `Veio::Comprimento` põe o comprimento de corte ao longo do comprimento da
//!    chapa (`girada = false`), `Veio::Largura` põe a largura de corte nesse sentido (`girada =
//!    true`, é o que alinha o veio, não uma escolha). Peça sem veio, ou chapa sem veio, pode
//!    girar 90 graus. A orientação preferida põe o lado maior ao longo da faixa.
//! 3. As peças vão em ordem de altura decrescente (empate: largura, número, posição). Cada
//!    uma entra na primeira faixa, da primeira chapa, que tem altura e largura sobrando; se
//!    nenhuma serve, abre uma faixa nova na primeira chapa em que ela cabe; se nenhuma serve,
//!    abre uma chapa nova. A altura da faixa é a da primeira peça (a mais alta). Entre faixas e
//!    entre peças da mesma faixa fica a espessura da serra do perfil.
//! 4. Roda duas vezes, com as faixas ao longo do comprimento e ao longo da largura da chapa, e
//!    fica com o resultado de menos chapas (empate: menos área consumida pelas faixas, que deixa
//!    mais sobra reaproveitável na última chapa; novo empate: faixas ao longo do comprimento).
//!
//! Uma segunda heurística, a **guilhotina pelo melhor lado curto** ([`melhor_lado_curto`]), roda
//! também: as peças vão em ordem de área decrescente, cada uma no retângulo livre de sobra
//! mínima no lado curto (depois no lado longo), e o corte que sobra passa de ponta a ponta pelo
//! eixo de menor sobra. Só substitui o plano de faixas se gastar **menos chapas**. As orientações
//! permitidas são as mesmas nas duas, então o veio de cada peça vale nas duas.
//!
//! Tudo é inteiro em micrômetros e determinístico: mesmas entradas, mesmo plano. Não reaproveita a
//! sobra acima das peças mais baixas de uma faixa: é uma heurística simples, não um otimizador.
//! A peça que não cabe na área útil (com o veio) já é o erro `FB002` das travas; as duas usam a
//! mesma regra, [`orientacoes_que_cabem`]; aqui só se defende com [`ErroPlano::NaoCabe`]. Medida
//! de corte zero ou negativa é o `FB001`; aqui, [`ErroPlano::MedidaInvalida`].
//!
//! Depois desse plano, o segundo cálculo ([`crate::segundo_plano`], com a biblioteca `bin-packing`)
//! calcula outro arranjo das mesmas peças, e o plano usa o novo só se gastar **menos chapas** e passar
//! na conferência. No empate fica o de hoje. Se o novo falhar, fica o de hoje e a informação vai no
//! `Plano`. O `por_material` e os aproveitamentos usam o arranjo escolhido.
//!
//! Coordenadas: origem no canto inferior esquerdo da **área útil** (dentro do refilo), `x` ao
//! longo do comprimento da chapa e `y` ao longo da largura.

use std::fmt;

use modelo::{Id, Material, Medida, Projeto, TipoMaterial, Veio};

use crate::conferencia_do_plano::{Regras, Separacao};
use crate::peca::PecaFabricacao;
use crate::perfil::Perfil;
use crate::segundo_plano::{melhorar, texto};

/// Uma peça posicionada numa chapa do plano.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PecaPosicionada {
    /// Posição da peça na lista de peças dada a [`planejar`].
    pub indice: usize,
    pub numero: String,
    /// Canto inferior esquerdo, a partir do canto da área útil.
    pub x: Medida,
    pub y: Medida,
    /// Tamanho ocupado ao longo do comprimento (`x`) e da largura (`y`) da chapa.
    pub comprimento: Medida,
    pub largura: Medida,
    /// `true` = o comprimento de corte da peça ficou ao longo da largura da chapa.
    pub girada: bool,
}

/// Uma chapa inteira do plano.
#[derive(Clone, Debug, PartialEq)]
pub struct ChapaDoPlano {
    pub material: Id<Material>,
    /// Nome (ou código externo do perfil) do material.
    pub nome_material: String,
    pub espessura: Medida,
    /// Chapa inteira do cadastro.
    pub comprimento: Medida,
    pub largura: Medida,
    pub refilo: Medida,
    pub tem_veio: bool,
    /// Área útil (chapa menos refilo nas quatro bordas).
    pub util_comprimento: Medida,
    pub util_largura: Medida,
    pub pecas: Vec<PecaPosicionada>,
    /// Área das peças dividida pela área útil, de 0 a 1.
    pub aproveitamento: f64,
}

/// O arranjo livre usado no plano: a fresa que contorna as peças e a folga entre elas. O espaço
/// entre duas peças é a fresa mais a folga.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NestingUsado {
    pub diametro_da_fresa: Medida,
    pub folga: Medida,
}

/// Totais de um (material, espessura).
#[derive(Clone, Debug, PartialEq)]
pub struct ResumoDoMaterial {
    pub material: Id<Material>,
    pub nome_material: String,
    pub espessura: Medida,
    pub comprimento: Medida,
    pub largura: Medida,
    pub chapas: usize,
    pub pecas: usize,
    pub aproveitamento: f64,
}

/// O plano inteiro: chapas em ordem (material, espessura, número da chapa).
#[derive(Clone, Debug, PartialEq)]
pub struct Plano {
    pub serra: Medida,
    /// `Some` quando o plano é de arranjo livre (nesting); `None` é o plano de serra. Nesse caso
    /// `serra` não é o espaço entre peças: ele é a fresa mais a folga (ver [`NestingUsado`]).
    pub nesting: Option<NestingUsado>,
    pub chapas: Vec<ChapaDoPlano>,
    pub por_material: Vec<ResumoDoMaterial>,
    /// Área de todas as peças dividida pela área útil de todas as chapas, de 0 a 1.
    pub aproveitamento_total: f64,
    /// Informações para quem exporta, sem pedir ciência. Vazio = nada a dizer.
    pub informacoes: Vec<String>,
}

/// Por que o plano não saiu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroPlano {
    /// A peça não cabe na área útil da chapa (o `FB002` das travas pega antes).
    NaoCabe { numero: String },
    /// O material da peça não é uma chapa do cadastro.
    SemChapa { numero: String },
    /// A medida de corte da peça é zero ou negativa (o `FB001` pega antes).
    MedidaInvalida { numero: String },
    /// O perfil tem `plano.nesting` sem diâmetro de fresa e sem fresa de contorno no cadastro
    /// (a validação do perfil pega antes).
    SemFresaDoNesting,
}

impl fmt::Display for ErroPlano {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroPlano::NaoCabe { numero } => write!(
                f,
                "a peça {numero} não cabe na área útil da chapa inteira, com o veio e o refilo do cadastro (ver FB002)"
            ),
            ErroPlano::MedidaInvalida { numero } => write!(
                f,
                "a peça {numero} tem medida de corte zero ou negativa (ver FB001)"
            ),
            ErroPlano::SemChapa { numero } => {
                write!(f, "o material da peça {numero} não é uma chapa do cadastro")
            }
            ErroPlano::SemFresaDoNesting => write!(
                f,
                "o arranjo livre não tem diâmetro de fresa: informe `plano.nesting.diametro_da_fresa` ou cadastre a fresa de contorno"
            ),
        }
    }
}

impl std::error::Error for ErroPlano {}

// ---------------------------------------------------------------------------------------
// Núcleo: faixas em inteiros (micrômetros)
// ---------------------------------------------------------------------------------------

/// Orientação permitida de uma peça.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Orientacao {
    /// Só como está (`girada = false`) ou só girada (`girada = true`).
    Fixa { girada: bool },
    /// Pode girar 90 graus.
    Livre,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Item {
    pub comprimento: i64,
    pub largura: i64,
    pub orientacao: Orientacao,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Colocada {
    pub item: usize,
    pub x: i64,
    pub y: i64,
    /// Tamanho ocupado ao longo de x e de y.
    pub w: i64,
    pub h: i64,
    pub girada: bool,
}

#[derive(Clone, Copy)]
struct Candidata {
    w: i64,
    h: i64,
    girada: bool,
}

struct Faixa {
    y: i64,
    altura: i64,
    x_usado: i64,
}

#[derive(Default)]
struct Aberta {
    faixas: Vec<Faixa>,
    pecas: Vec<(usize, i64, i64, Candidata)>,
}

/// Orientação permitida pela chapa e pelo veio da peça: com veio na chapa, `Comprimento` não gira
/// e `Largura` fica girada (é o que alinha o veio); sem veio na chapa ou `Indiferente`, livre.
pub(crate) fn orientacao_do_veio(tem_veio: bool, veio: Veio) -> Orientacao {
    match (tem_veio, veio) {
        (true, Veio::Comprimento) => Orientacao::Fixa { girada: false },
        (true, Veio::Largura) => Orientacao::Fixa { girada: true },
        _ => Orientacao::Livre,
    }
}

/// Orientações (`girada`) em que a peça cabe na área útil (a não girada primeiro). **Única regra de "cabe"** do `FB002` e
/// do [`planejar`]: veio da chapa e da peça, medida de corte (já com sobra e desconto do
/// perfil) e área útil (chapa menos o refilo nas duas bordas). Vazio = não cabe.
pub(crate) fn orientacoes_que_cabem(
    tem_veio: bool,
    veio: Veio,
    corte_c: i64,
    corte_l: i64,
    util_c: i64,
    util_l: i64,
) -> Vec<bool> {
    girados_que_cabem(
        orientacao_do_veio(tem_veio, veio),
        corte_c,
        corte_l,
        util_c,
        util_l,
    )
}

/// Orientações (`girada`) em que a peça cabe na área útil, a não girada primeiro (ver
/// [`orientacoes_que_cabem`]). É a regra única do veio para o arranjo livre também.
pub(crate) fn girados_que_cabem(
    o: Orientacao,
    c: i64,
    l: i64,
    util_c: i64,
    util_l: i64,
) -> Vec<bool> {
    let cabe = |girada: bool| {
        let (w, h) = if girada { (l, c) } else { (c, l) };
        w <= util_c && h <= util_l
    };
    let mut v: Vec<bool> = match o {
        Orientacao::Fixa { girada } => vec![girada],
        Orientacao::Livre => vec![false, true],
    };
    v.retain(|&g| cabe(g));
    v
}

/// Candidatas de um item no quadro das faixas (`transposto` troca x e y), as que cabem na área
/// útil (ver [`orientacoes_que_cabem`]), a preferida primeiro (lado maior ao longo da faixa).
fn candidatas(item: &Item, transposto: bool, util_c: i64, util_l: i64) -> Vec<Candidata> {
    let mut v: Vec<Candidata> = girados_que_cabem(
        item.orientacao,
        item.comprimento,
        item.largura,
        util_c,
        util_l,
    )
    .into_iter()
    .map(|girada| {
        let (w, h) = if girada {
            (item.largura, item.comprimento)
        } else {
            (item.comprimento, item.largura)
        };
        let (w, h) = if transposto { (h, w) } else { (w, h) };
        Candidata { w, h, girada }
    })
    .collect();
    if v.len() == 2 && v[1].w - v[1].h > v[0].w - v[0].h {
        v.swap(0, 1);
    }
    v
}

/// Uma passada com as faixas ao longo de x (ou de y, se `transposto`). Devolve as chapas e a
/// área consumida pelas faixas, ou o item que não cabe.
fn passada(
    util_c: i64,
    util_l: i64,
    serra: i64,
    itens: &[Item],
    transposto: bool,
) -> Result<(Vec<Vec<Colocada>>, i128), usize> {
    let (larg_q, alt_q) = if transposto {
        (util_l, util_c)
    } else {
        (util_c, util_l)
    };
    let mut todas: Vec<(usize, Vec<Candidata>)> = Vec::with_capacity(itens.len());
    for (i, item) in itens.iter().enumerate() {
        let c = candidatas(item, transposto, util_c, util_l);
        if c.is_empty() {
            return Err(i);
        }
        todas.push((i, c));
    }
    // Alturas decrescentes: ordena por (altura desc, largura desc, posição asc).
    todas.sort_by(|(ia, a), (ib, b)| (b[0].h, b[0].w).cmp(&(a[0].h, a[0].w)).then(ia.cmp(ib)));

    let mut chapas: Vec<Aberta> = Vec::new();
    'peca: for (i, cands) in &todas {
        for ch in &mut chapas {
            for fx in 0..ch.faixas.len() {
                for c in cands {
                    let f = &ch.faixas[fx];
                    let x = if f.x_usado > 0 { f.x_usado + serra } else { 0 };
                    if c.h <= f.altura && x + c.w <= larg_q {
                        let y = f.y;
                        ch.faixas[fx].x_usado = x + c.w;
                        ch.pecas.push((*i, x, y, *c));
                        continue 'peca;
                    }
                }
            }
            let y = ch.faixas.last().map_or(0, |f| f.y + f.altura + serra);
            if let Some(c) = cands.iter().find(|c| y + c.h <= alt_q) {
                ch.faixas.push(Faixa {
                    y,
                    altura: c.h,
                    x_usado: c.w,
                });
                ch.pecas.push((*i, 0, y, *c));
                continue 'peca;
            }
        }
        let c = cands[0];
        chapas.push(Aberta {
            faixas: vec![Faixa {
                y: 0,
                altura: c.h,
                x_usado: c.w,
            }],
            pecas: vec![(*i, 0, 0, c)],
        });
    }

    let consumida: i128 = chapas
        .iter()
        .map(|c| {
            let fim = c.faixas.last().map_or(0, |f| f.y + f.altura);
            i128::from(fim) * i128::from(larg_q)
        })
        .sum();
    let saida = chapas
        .into_iter()
        .map(|c| {
            c.pecas
                .into_iter()
                .map(|(item, x, y, k)| {
                    if transposto {
                        Colocada {
                            item,
                            x: y,
                            y: x,
                            w: k.h,
                            h: k.w,
                            girada: k.girada,
                        }
                    } else {
                        Colocada {
                            item,
                            x,
                            y,
                            w: k.w,
                            h: k.h,
                            girada: k.girada,
                        }
                    }
                })
                .collect()
        })
        .collect();
    Ok((saida, consumida))
}

/// Distribui os itens em chapas de área útil `util_c` x `util_l`, com `serra` entre cortes.
/// `Err(i)` = o item `i` não cabe nem sozinho.
pub(crate) fn empacotar(
    util_c: i64,
    util_l: i64,
    serra: i64,
    itens: &[Item],
) -> Result<Vec<Vec<Colocada>>, usize> {
    let normal = passada(util_c, util_l, serra, itens, false);
    let transposta = passada(util_c, util_l, serra, itens, true);
    let faixas = match (normal, transposta) {
        (Ok(a), Ok(b)) => {
            let melhor = (b.0.len(), b.1) < (a.0.len(), a.1);
            Ok(if melhor { b.0 } else { a.0 })
        }
        (Ok(a), Err(_)) => Ok(a.0),
        (Err(_), Ok(b)) => Ok(b.0),
        (Err(i), Err(_)) => Err(i),
    }?;
    // A guilhotina pelo melhor lado curto só troca o plano de faixas se gasta menos chapas.
    Ok(match melhor_lado_curto(util_c, util_l, serra, itens) {
        Ok(g) if g.len() < faixas.len() => g,
        _ => faixas,
    })
}

// ---------------------------------------------------------------------------------------
// Segunda heurística: guilhotina pelo melhor lado curto
// ---------------------------------------------------------------------------------------

/// Retângulo livre de uma chapa, em coordenadas da área útil (origem no canto inferior esquerdo).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Livre {
    x: i64,
    y: i64,
    w: i64,
    h: i64,
}

/// Onde a peça cai num retângulo livre: a serra gasta de cada lado e a sobra que fica.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Encaixe {
    /// Serra gasta (0 se a sobra desse eixo é zero ou se a sobra cai fora da área útil).
    kx: i64,
    ky: i64,
    /// Sobra que fica ao lado da peça e acima dela, depois da serra.
    dw: i64,
    dh: i64,
}

/// Um eixo: quanto de sobra a peça deixa até a borda do retângulo, e se essa borda é a da área
/// útil. Sobra zero não tem corte. Sobra menor que a serra só cabe se a borda é a da área útil
/// (o corte cai no refilo e a sobra é perdida); senão, a peça não entra.
fn corte_no_eixo(sobra: i64, na_borda_da_chapa: bool, serra: i64) -> Option<(i64, i64)> {
    if sobra == 0 {
        Some((0, 0))
    } else if sobra >= serra {
        Some((serra, sobra - serra))
    } else if na_borda_da_chapa {
        Some((0, 0))
    } else {
        None
    }
}

/// Onde a peça (candidata) cai no retângulo livre `r`, com o canto inferior esquerdo da peça no
/// canto do retângulo. `None` se não cabe com a serra.
fn encaixe(r: &Livre, c: &Candidata, util_c: i64, util_l: i64, serra: i64) -> Option<Encaixe> {
    if c.w > r.w || c.h > r.h {
        return None;
    }
    let (kx, dw) = corte_no_eixo(r.w - c.w, r.x + r.w == util_c, serra)?;
    let (ky, dh) = corte_no_eixo(r.h - c.h, r.y + r.h == util_l, serra)?;
    Some(Encaixe { kx, ky, dw, dh })
}

/// Coloca a peça no melhor retângulo livre da chapa (menor lado curto da sobra, depois menor lado
/// longo, depois a ordem dos retângulos e das orientações) e corta o resto em dois retângulos
/// livres. Guilhotina: o corte passa de ponta a ponta do retângulo, pelo eixo de menor sobra.
/// `false` se a peça não cabe em nenhum retângulo desta chapa.
fn colocar_na_chapa(
    livres: &mut Vec<Livre>,
    pecas: &mut Vec<Colocada>,
    item: usize,
    cands: &[Candidata],
    util_c: i64,
    util_l: i64,
    serra: i64,
) -> bool {
    // (lado curto, lado longo, retângulo, orientação, encaixe)
    let mut melhor: Option<(i64, i64, usize, usize, Encaixe)> = None;
    for (ri, r) in livres.iter().enumerate() {
        for (ci, c) in cands.iter().enumerate() {
            let Some(e) = encaixe(r, c, util_c, util_l, serra) else {
                continue;
            };
            let chave = (e.dw.min(e.dh), e.dw.max(e.dh), ri, ci);
            if melhor.as_ref().is_none_or(|m| chave < (m.0, m.1, m.2, m.3)) {
                melhor = Some((chave.0, chave.1, ri, ci, e));
            }
        }
    }
    let Some((_, _, ri, ci, e)) = melhor else {
        return false;
    };
    let r = livres.remove(ri);
    let c = cands[ci];
    pecas.push(Colocada {
        item,
        x: r.x,
        y: r.y,
        w: c.w,
        h: c.h,
        girada: c.girada,
    });
    // Corte de ponta a ponta pelo eixo de menor sobra: à direita da peça (vertical) ou acima
    // dela (horizontal). Só entra o retângulo que tem área.
    let direita_x = r.x + c.w + e.kx;
    let acima_y = r.y + c.h + e.ky;
    let novos = if e.dw >= e.dh {
        [
            Livre {
                x: direita_x,
                y: r.y,
                w: e.dw,
                h: r.h,
            },
            Livre {
                x: r.x,
                y: acima_y,
                w: c.w,
                h: e.dh,
            },
        ]
    } else {
        [
            Livre {
                x: r.x,
                y: acima_y,
                w: r.w,
                h: e.dh,
            },
            Livre {
                x: direita_x,
                y: r.y,
                w: e.dw,
                h: c.h,
            },
        ]
    };
    livres.extend(novos.into_iter().filter(|l| l.w > 0 && l.h > 0));
    true
}

/// Distribui os itens em chapas com a guilhotina pelo melhor lado curto: peças da maior área
/// para a menor (empate: maior lado, depois posição), cada uma na primeira chapa em que cabe,
/// no melhor retângulo livre dela (ver [`colocar_na_chapa`]). Mesmas orientações permitidas que
/// [`passada`], então o veio de cada peça vale aqui também. `Err(i)` = o item `i` não cabe nem
/// sozinho.
pub(crate) fn melhor_lado_curto(
    util_c: i64,
    util_l: i64,
    serra: i64,
    itens: &[Item],
) -> Result<Vec<Vec<Colocada>>, usize> {
    let mut ordem: Vec<(usize, Vec<Candidata>)> = Vec::with_capacity(itens.len());
    for (i, item) in itens.iter().enumerate() {
        let c = candidatas(item, false, util_c, util_l);
        if c.is_empty() {
            return Err(i);
        }
        ordem.push((i, c));
    }
    ordem.sort_by_key(|(i, _)| {
        let it = &itens[*i];
        let area = i128::from(it.comprimento) * i128::from(it.largura);
        let lado = it.comprimento.max(it.largura);
        (std::cmp::Reverse(area), std::cmp::Reverse(lado), *i)
    });

    let mut chapas: Vec<(Vec<Livre>, Vec<Colocada>)> = Vec::new();
    for (i, cands) in &ordem {
        let mut colocada = false;
        for (livres, pecas) in &mut chapas {
            if colocar_na_chapa(livres, pecas, *i, cands, util_c, util_l, serra) {
                colocada = true;
                break;
            }
        }
        if !colocada {
            let mut livres = vec![Livre {
                x: 0,
                y: 0,
                w: util_c,
                h: util_l,
            }];
            let mut pecas = Vec::new();
            if !colocar_na_chapa(&mut livres, &mut pecas, *i, cands, util_c, util_l, serra) {
                return Err(*i);
            }
            chapas.push((livres, pecas));
        }
    }
    Ok(chapas.into_iter().map(|(_, pecas)| pecas).collect())
}

// ---------------------------------------------------------------------------------------
// Do projeto para o plano
// ---------------------------------------------------------------------------------------

fn medida(v: i64) -> Medida {
    Medida::de_um(i32::try_from(v).unwrap_or(i32::MAX))
}

/// Nome do material como o perfil o escreve: código externo do sistema do perfil, senão o nome.
pub(crate) fn nome_do_material(projeto: &Projeto, perfil: &Perfil, id: Id<Material>) -> String {
    let sistema = perfil.identificacao.sistema_codigo_externo.as_deref();
    projeto.materiais().obter(id).map_or_else(String::new, |m| {
        sistema
            .and_then(|s| m.codigos_externos.get(s))
            .filter(|c| !c.trim().is_empty())
            .unwrap_or(&m.nome)
            .clone()
    })
}

/// Monta o plano de corte das peças (ver o módulo). `pecas` traz uma entrada por peça física.
pub fn planejar(
    projeto: &Projeto,
    perfil: &Perfil,
    pecas: &[PecaFabricacao],
) -> Result<Plano, ErroPlano> {
    #[cfg(test)]
    contagem::somar();
    // Com `plano.nesting` o espaço entre peças é a fresa mais a folga; sem ele, a serra.
    let nesting = match perfil.plano.nesting {
        Some(n) => {
            let diametro = perfil
                .fresa_do_nesting()
                .ok_or(ErroPlano::SemFresaDoNesting)?;
            Some(NestingUsado {
                diametro_da_fresa: diametro,
                folga: n.folga,
            })
        }
        None => None,
    };
    let serra = match nesting {
        Some(n) => i64::from(n.diametro_da_fresa.um()) + i64::from(n.folga.um()),
        None => i64::from(perfil.plano.espessura_serra.um()),
    };
    if let Some(p) = pecas
        .iter()
        .find(|p| p.comprimento_corte.um() <= 0 || p.largura_corte.um() <= 0)
    {
        return Err(ErroPlano::MedidaInvalida {
            numero: p.numero.clone(),
        });
    }
    // Grupos por (material, espessura), na ordem em que aparecem.
    let mut grupos: Vec<(Id<Material>, i32, Vec<usize>)> = Vec::new();
    for (i, p) in pecas.iter().enumerate() {
        let esp = p.espessura.um();
        match grupos
            .iter_mut()
            .find(|(m, e, _)| *m == p.material && *e == esp)
        {
            Some((_, _, v)) => v.push(i),
            None => grupos.push((p.material, esp, vec![i])),
        }
    }
    let nome_de = |id: Id<Material>| nome_do_material(projeto, perfil, id);
    // Ordem estável entre execuções: nome do material, espessura (nunca o identificador).
    grupos.sort_by_cached_key(|(m, e, _)| (nome_de(*m), *e));

    let mut chapas = Vec::new();
    let mut por_material = Vec::new();
    let mut informacoes: Vec<String> = Vec::new();
    for (material, esp, indices) in grupos {
        let primeira = &pecas[indices[0]];
        let Some(TipoMaterial::Chapa {
            comprimento,
            largura,
            tem_veio,
            refilo,
            ..
        }) = projeto.materiais().obter(material).map(|m| &m.tipo)
        else {
            return Err(ErroPlano::SemChapa {
                numero: primeira.numero.clone(),
            });
        };
        let util_c = i64::from(comprimento.um()) - 2 * i64::from(refilo.um());
        let util_l = i64::from(largura.um()) - 2 * i64::from(refilo.um());
        let itens: Vec<Item> = indices
            .iter()
            .map(|&i| {
                let p = &pecas[i];
                let orientacao = orientacao_do_veio(*tem_veio, p.veio);
                Item {
                    comprimento: i64::from(p.comprimento_corte.um()),
                    largura: i64::from(p.largura_corte.um()),
                    orientacao,
                }
            })
            .collect();
        let arranjo = if nesting.is_some() {
            crate::nesting::arranjar(util_c, util_l, serra, &itens)
        } else {
            empacotar(util_c, util_l, serra, &itens)
        };
        let distribuicao = arranjo.map_err(|k| ErroPlano::NaoCabe {
            numero: pecas[indices[k]].numero.clone(),
        })?;
        let regras = Regras {
            util_c,
            util_l,
            espaco: serra,
            separacao: if nesting.is_some() {
                Separacao::Fresa
            } else {
                Separacao::Serra
            },
        };
        let (distribuicao, motivo) = melhorar(&regras, &itens, distribuicao);
        if let Some(motivo) = motivo {
            informacoes.push(texto(&motivo, &nome_de(material), medida(i64::from(esp))));
        }
        let nome_material = nome_de(material);
        let area_util = i128::from(util_c) * i128::from(util_l);
        let mut area_do_material: i128 = 0;
        let mut pecas_do_material = 0usize;
        let n_chapas = distribuicao.len();
        for colocadas in distribuicao {
            let mut area: i128 = 0;
            let posicionadas: Vec<PecaPosicionada> = colocadas
                .iter()
                .map(|c| {
                    area += i128::from(c.w) * i128::from(c.h);
                    let indice = indices[c.item];
                    PecaPosicionada {
                        indice,
                        numero: pecas[indice].numero.clone(),
                        x: medida(c.x),
                        y: medida(c.y),
                        comprimento: medida(c.w),
                        largura: medida(c.h),
                        girada: c.girada,
                    }
                })
                .collect();
            area_do_material += area;
            pecas_do_material += posicionadas.len();
            chapas.push(ChapaDoPlano {
                material,
                nome_material: nome_material.clone(),
                espessura: medida(i64::from(esp)),
                comprimento: *comprimento,
                largura: *largura,
                refilo: *refilo,
                tem_veio: *tem_veio,
                util_comprimento: medida(util_c),
                util_largura: medida(util_l),
                pecas: posicionadas,
                aproveitamento: razao(area, area_util),
            });
        }
        por_material.push(ResumoDoMaterial {
            material,
            nome_material,
            espessura: medida(i64::from(esp)),
            comprimento: *comprimento,
            largura: *largura,
            chapas: n_chapas,
            pecas: pecas_do_material,
            aproveitamento: razao(area_do_material, area_util * n_chapas as i128),
        });
    }
    let (area_pecas, area_util): (i128, i128) = chapas.iter().fold((0, 0), |(a, u), c| {
        let uc = i128::from(c.util_comprimento.um()) * i128::from(c.util_largura.um());
        let ap: i128 = c
            .pecas
            .iter()
            .map(|p| i128::from(p.comprimento.um()) * i128::from(p.largura.um()))
            .sum();
        (a + ap, u + uc)
    });
    Ok(Plano {
        serra: perfil.plano.espessura_serra,
        nesting,
        chapas,
        por_material,
        aproveitamento_total: razao(area_pecas, area_util),
        informacoes,
    })
}

fn razao(a: i128, b: i128) -> f64 {
    if b <= 0 { 0.0 } else { a as f64 / b as f64 }
}

/// Quantas vezes o [`planejar`] roda numa chamada de teste. Só existe em `cfg(test)`: o programa não
/// conta nada. Cada thread de teste tem o seu contador, então testes em paralelo não se misturam.
#[cfg(test)]
pub(crate) mod contagem {
    use std::cell::Cell;

    thread_local! {
        static VEZES: Cell<usize> = const { Cell::new(0) };
    }

    pub(crate) fn somar() {
        VEZES.with(|v| v.set(v.get() + 1));
    }

    /// Zera o contador, roda `f` e devolve quantas vezes o [`planejar`] rodou nela.
    pub(crate) fn zerar_e_contar(f: impl FnOnce()) -> usize {
        VEZES.with(|v| v.set(0));
        f();
        VEZES.with(Cell::get)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use proptest::prelude::*;

    const MM: i64 = 1000;

    fn item(c: i64, l: i64, o: Orientacao) -> Item {
        Item {
            comprimento: c * MM,
            largura: l * MM,
            orientacao: o,
        }
    }

    /// Duas peças não se sobrepõem com a serra entre elas: separadas por pelo menos `serra`
    /// em x ou em y.
    fn separadas(a: &Colocada, b: &Colocada, serra: i64) -> bool {
        a.x + a.w + serra <= b.x
            || b.x + b.w + serra <= a.x
            || a.y + a.h + serra <= b.y
            || b.y + b.h + serra <= a.y
    }

    /// Guilhotina com serra: o conjunto se separa por um corte reto de ponta a ponta (largura da
    /// serra) que não toca peça nenhuma, recursivamente, até uma peça por região.
    /// (Verificador independente trazido da revisão do PR 4.)
    fn guilhotina(r: &[Colocada], serra: i64) -> bool {
        if r.len() <= 1 {
            return true;
        }
        for a in r {
            let c = a.x + a.w;
            let (esq, dir): (Vec<Colocada>, Vec<Colocada>) = r.iter().partition(|p| p.x + p.w <= c);
            if esq.is_empty() || dir.is_empty() {
                continue;
            }
            if dir.iter().all(|p| p.x >= c + serra) {
                return guilhotina(&esq, serra) && guilhotina(&dir, serra);
            }
        }
        for a in r {
            let c = a.y + a.h;
            let (baixo, cima): (Vec<Colocada>, Vec<Colocada>) =
                r.iter().partition(|p| p.y + p.h <= c);
            if baixo.is_empty() || cima.is_empty() {
                continue;
            }
            if cima.iter().all(|p| p.y >= c + serra) {
                return guilhotina(&baixo, serra) && guilhotina(&cima, serra);
            }
        }
        false
    }

    /// Conta independente de "cabe" (sem usar `orientacoes_que_cabem`).
    fn cabe(it: &Item, uc: i64, ul: i64) -> bool {
        let em_pe = it.comprimento <= uc && it.largura <= ul;
        let girada = it.largura <= uc && it.comprimento <= ul;
        match it.orientacao {
            Orientacao::Fixa { girada: false } => em_pe,
            Orientacao::Fixa { girada: true } => girada,
            Orientacao::Livre => em_pe || girada,
        }
    }

    /// Caso achado numa busca aleatória: com faixas (a heurística antiga) sobram 3 chapas; a
    /// guilhotina pelo melhor lado curto cabe em 2, e o plano escolhido é o de 2.
    #[test]
    fn melhor_lado_curto_gasta_menos_chapas_que_as_faixas() {
        let itens = [
            item(59, 34, Orientacao::Livre),
            item(80, 4, Orientacao::Livre),
            item(125, 96, Orientacao::Livre),
            item(42, 73, Orientacao::Livre),
            item(117, 128, Orientacao::Livre),
            item(158, 220, Orientacao::Livre),
            item(138, 325, Orientacao::Livre),
            item(41, 87, Orientacao::Livre),
        ];
        let (uc, ul, serra) = (220 * MM, 340 * MM, 2 * MM);
        let faixas = empacotar_so_faixas(uc, ul, serra, &itens);
        assert_eq!(faixas.len(), 3);
        let g = melhor_lado_curto(uc, ul, serra, &itens).expect("cabe");
        assert_eq!(g.len(), 2);
        conferir(uc, ul, serra, &itens, &g).expect("guilhotina válida");
        let plano = empacotar(uc, ul, serra, &itens).expect("cabe");
        assert_eq!(plano.len(), 2);
    }

    /// Só as duas passadas de faixas, como [`empacotar`] fazia antes da guilhotina.
    fn empacotar_so_faixas(uc: i64, ul: i64, serra: i64, itens: &[Item]) -> Vec<Vec<Colocada>> {
        let a = passada(uc, ul, serra, itens, false).expect("cabe").0;
        let b = passada(uc, ul, serra, itens, true).expect("cabe").0;
        if b.len() < a.len() { b } else { a }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1500))]

        /// A guilhotina pelo melhor lado curto sozinha respeita as mesmas regras (veio, serra,
        /// área útil, guilhotina), e o [`empacotar`] nunca gasta mais chapas que ela.
        #[test]
        fn melhor_lado_curto_respeita_as_regras(
            util_c in 300_000i64..3_100_000,
            util_l in 300_000i64..2_200_000,
            serra in 0i64..=20_000,
            partes in proptest::collection::vec(
                (1i64..3_200_000, 1i64..2_300_000, orientacao()), 0..60),
        ) {
            let itens: Vec<Item> = partes
                .iter()
                .map(|&(c, l, o)| Item { comprimento: c, largura: l, orientacao: o })
                .collect();
            let todos_cabem = itens.iter().all(|it| cabe(it, util_c, util_l));
            let g = melhor_lado_curto(util_c, util_l, serra, &itens);
            match &g {
                Err(i) => {
                    prop_assert!(!todos_cabem);
                    prop_assert!(!cabe(&itens[*i], util_c, util_l));
                }
                Ok(plano) => {
                    prop_assert!(todos_cabem);
                    conferir(util_c, util_l, serra, &itens, plano)?;
                    if let Ok(final_) = empacotar(util_c, util_l, serra, &itens) {
                        prop_assert!(final_.len() <= plano.len());
                    }
                }
            }
            prop_assert_eq!(&g, &melhor_lado_curto(util_c, util_l, serra, &itens));
        }
    }

    #[test]
    fn verificador_de_guilhotina_detecta_catavento() {
        let c = |x, y, w, h| Colocada {
            item: 0,
            x,
            y,
            w,
            h,
            girada: false,
        };
        let catavento = [
            c(0, 0, 2, 1),
            c(2, 0, 1, 2),
            c(1, 2, 2, 1),
            c(0, 1, 1, 2),
            c(1, 1, 1, 1),
        ];
        assert!(!guilhotina(&catavento, 0));
        assert!(guilhotina(&[c(0, 0, 1, 1), c(1, 0, 1, 1)], 0));
        assert!(!guilhotina(&[c(0, 0, 1, 1), c(1, 0, 1, 1)], 1));
    }

    fn conferir(
        util_c: i64,
        util_l: i64,
        serra: i64,
        itens: &[Item],
        plano: &[Vec<Colocada>],
    ) -> Result<(), TestCaseError> {
        let mut vistos = vec![0u32; itens.len()];
        for chapa in plano {
            prop_assert!(!chapa.is_empty());
            for (i, a) in chapa.iter().enumerate() {
                vistos[a.item] += 1;
                prop_assert!(a.x >= 0 && a.y >= 0);
                prop_assert!(a.x + a.w <= util_c && a.y + a.h <= util_l);
                let it = &itens[a.item];
                // O tamanho ocupado é o da peça, girada ou não.
                let (w, h) = if a.girada {
                    (it.largura, it.comprimento)
                } else {
                    (it.comprimento, it.largura)
                };
                prop_assert_eq!((a.w, a.h), (w, h));
                match it.orientacao {
                    Orientacao::Fixa { girada } => prop_assert_eq!(a.girada, girada),
                    Orientacao::Livre => {}
                }
                for b in &chapa[i + 1..] {
                    prop_assert!(separadas(a, b, serra), "{a:?} encosta em {b:?}");
                }
            }
            prop_assert!(guilhotina(chapa, serra), "não é guilhotina: {chapa:?}");
        }
        prop_assert!(vistos.iter().all(|&n| n == 1), "peça faltando ou repetida");
        Ok(())
    }

    fn orientacao() -> impl Strategy<Value = Orientacao> {
        prop_oneof![
            Just(Orientacao::Livre),
            Just(Orientacao::Fixa { girada: false }),
            Just(Orientacao::Fixa { girada: true }),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1500))]

        /// Área útil e serra aleatórias (em µm), peças de 1 µm até maiores que a chapa: `Err(i)`
        /// se e só se alguma peça não cabe nas orientações permitidas; senão o plano é válido.
        #[test]
        fn plano_respeita_as_regras(
            util_c in 300_000i64..3_100_000,
            util_l in 300_000i64..2_200_000,
            serra in 0i64..=20_000,
            partes in proptest::collection::vec(
                (1i64..3_200_000, 1i64..2_300_000, orientacao()), 0..60),
        ) {
            let itens: Vec<Item> = partes
                .iter()
                .map(|&(c, l, o)| Item { comprimento: c, largura: l, orientacao: o })
                .collect();
            let r = empacotar(util_c, util_l, serra, &itens);
            let todos_cabem = itens.iter().all(|it| cabe(it, util_c, util_l));
            match &r {
                Err(i) => {
                    prop_assert!(!todos_cabem);
                    prop_assert!(!cabe(&itens[*i], util_c, util_l));
                }
                Ok(plano) => {
                    prop_assert!(todos_cabem);
                    conferir(util_c, util_l, serra, &itens, plano)?;
                    // Aproveitamento = área das peças / área útil, por chapa.
                    for chapa in plano {
                        let area: i128 =
                            chapa.iter().map(|c| i128::from(c.w) * i128::from(c.h)).sum();
                        let esperado: i128 = chapa
                            .iter()
                            .map(|c| {
                                let it = &itens[c.item];
                                i128::from(it.comprimento) * i128::from(it.largura)
                            })
                            .sum();
                        prop_assert_eq!(area, esperado);
                    }
                }
            }
            // Determinismo.
            prop_assert_eq!(&r, &empacotar(util_c, util_l, serra, &itens));
        }

        /// Muitas peças pequenas (que quase sempre cabem): a guilhotina com muitas faixas.
        #[test]
        fn muitas_pecas_pequenas_respeitam_as_regras(
            util_c in 300_000i64..3_100_000,
            util_l in 300_000i64..2_200_000,
            serra in 0i64..=20_000,
            partes in proptest::collection::vec(
                (1i64..900_000, 1i64..900_000, orientacao()), 0..120),
        ) {
            let itens: Vec<Item> = partes
                .iter()
                .map(|&(c, l, o)| Item { comprimento: c, largura: l, orientacao: o })
                .collect();
            if let Ok(plano) = empacotar(util_c, util_l, serra, &itens) {
                conferir(util_c, util_l, serra, &itens, &plano)?;
            }
        }
    }

    #[test]
    fn peca_que_nao_cabe_e_erro() {
        let itens = [
            item(100, 100, Orientacao::Livre),
            item(2740, 100, Orientacao::Livre),
        ];
        assert_eq!(empacotar(2730 * MM, 1830 * MM, 4 * MM, &itens), Err(1));
        // Com veio na largura a peça de 1900 de comprimento fica em pé (1900 > 1830) e não gira.
        let itens = [item(1900, 100, Orientacao::Fixa { girada: true })];
        assert_eq!(empacotar(2730 * MM, 1830 * MM, 4 * MM, &itens), Err(0));
        let itens = [item(1900, 100, Orientacao::Livre)];
        assert!(empacotar(2730 * MM, 1830 * MM, 4 * MM, &itens).is_ok());
    }

    #[test]
    fn conjunto_pequeno_cabe_numa_chapa_e_o_grande_pede_duas() {
        // 2730 x 1830 úteis: seis peças de 900 x 600 cabem em 3 x 3 faixas (900*3+8 = 2708).
        let seis: Vec<Item> = (0..6).map(|_| item(900, 600, Orientacao::Livre)).collect();
        let p = empacotar(2730 * MM, 1830 * MM, 4 * MM, &seis).unwrap();
        assert_eq!(p.len(), 1);
        // Duas peças de 2000 x 1000 não cabem juntas (2 x 1000 + serra > 1830 e 2000+2000 > 2730).
        let duas = [
            item(2000, 1000, Orientacao::Livre),
            item(2000, 1000, Orientacao::Livre),
        ];
        assert_eq!(
            empacotar(2730 * MM, 1830 * MM, 4 * MM, &duas)
                .unwrap()
                .len(),
            2
        );
        // A serra conta: duas peças de 913 de altura cabem em 1830 só sem serra.
        let altas = [
            item(2000, 915, Orientacao::Fixa { girada: false }),
            item(2000, 915, Orientacao::Fixa { girada: false }),
        ];
        assert_eq!(empacotar(2730 * MM, 1830 * MM, 0, &altas).unwrap().len(), 1);
        assert_eq!(
            empacotar(2730 * MM, 1830 * MM, 4 * MM, &altas)
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn peca_sem_veio_gira_para_caber_na_faixa() {
        // 100 x 600 sem veio entra girada (600 x 100) ao lado da peça de 600 de altura.
        let itens = [
            item(1000, 600, Orientacao::Fixa { girada: false }),
            item(100, 600, Orientacao::Livre),
        ];
        let p = empacotar(1200 * MM, 600 * MM, 0, &itens).unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].len(), 2);
    }

    #[test]
    fn pecas_em_pe_cabem_lado_a_lado_numa_faixa() {
        // Três peças de 400 x 1200 com veio ao longo do comprimento: uma faixa de 1200 de altura.
        let itens: Vec<Item> = (0..3)
            .map(|_| item(400, 1200, Orientacao::Fixa { girada: false }))
            .collect();
        let p = empacotar(1830 * MM, 1230 * MM, 4 * MM, &itens).unwrap();
        let (c, l) = (1830 * MM, 1230 * MM);
        assert!(conferir(c, l, 4 * MM, &itens, &p).is_ok());
        assert_eq!(p.len(), 1);
    }

    mod do_projeto {
        use super::*;
        use crate::peca::pecas_do_projeto;
        use crate::perfil::perfis_de_fabrica;
        use crate::testes_comuns::{cena, chapa_mat, mm as med};
        use modelo::Fitas;

        fn material_com_veio(c: &mut crate::testes_comuns::Cena, nome: &str) -> Id<Material> {
            let mut m = chapa_mat(nome, 18.0);
            if let TipoMaterial::Chapa { tem_veio, .. } = &mut m.tipo {
                *tem_veio = true;
            }
            c.inserir(m)
        }

        #[test]
        fn plano_do_projeto_com_veio_serra_e_totais() {
            let mut c = cena();
            let com_veio = material_com_veio(&mut c, "Carvalho");
            // 6 peças de 900 x 600 com veio no comprimento no Carvalho (cabem numa chapa);
            // 3 peças de 600 x 900 com veio na largura (giradas); 2 de MDF 18 sem veio.
            for i in 0..6u16 {
                let mut ch = c.chapa(i + 1, 900.0, 600.0, 18.0, Fitas::default());
                ch.material = com_veio;
                ch.veio = Veio::Comprimento;
                c.inserir(ch);
            }
            for i in 0..3u16 {
                let mut ch = c.chapa(10 + i, 600.0, 900.0, 18.0, Fitas::default());
                ch.material = com_veio;
                ch.veio = Veio::Largura;
                c.inserir(ch);
            }
            for i in 0..2u16 {
                let ch = c.chapa(20 + i, 2000.0, 1000.0, 18.0, Fitas::default());
                c.inserir(ch);
            }
            let perfil = perfis_de_fabrica().remove(2);
            assert_eq!(perfil.plano.espessura_serra, med(4.0));
            let pecas = pecas_do_projeto(&c.projeto, &perfil);
            assert_eq!(pecas.len(), 11);
            let plano = planejar(&c.projeto, &perfil, &pecas).expect("plano");
            // Carvalho (ordem por nome) antes de MDF 18.
            assert_eq!(plano.por_material.len(), 2);
            assert_eq!(plano.por_material[0].nome_material, "Carvalho");
            assert_eq!(plano.por_material[0].chapas, 1);
            assert_eq!(plano.por_material[0].pecas, 9);
            // 2000 x 1000 duas vezes: uma por chapa (1000 + 4 + 1000 > 1830).
            assert_eq!(plano.por_material[1].chapas, 2);
            assert_eq!(plano.chapas.len(), 3);
            // Toda peça uma vez, veio respeitado, aproveitamento = área / área útil.
            let mut vistos: Vec<usize> = plano
                .chapas
                .iter()
                .flat_map(|ch| ch.pecas.iter().map(|p| p.indice))
                .collect();
            vistos.sort_unstable();
            assert_eq!(vistos, (0..11).collect::<Vec<_>>());
            for ch in plano.chapas.iter().filter(|c| c.tem_veio) {
                for p in &ch.pecas {
                    assert_eq!(p.girada, pecas[p.indice].veio == Veio::Largura);
                }
                let area: f64 = ch
                    .pecas
                    .iter()
                    .map(|p| p.comprimento.mm() * p.largura.mm())
                    .sum();
                let util = ch.util_comprimento.mm() * ch.util_largura.mm();
                assert!((ch.aproveitamento - area / util).abs() < 1e-9);
            }
            assert_eq!(plano.chapas[0].util_comprimento, med(2730.0));
            let esperado = (6.0 * 0.54 + 3.0 * 0.54 + 2.0 * 2.0) / (3.0 * 2.73 * 1.83);
            assert!((plano.aproveitamento_total - esperado).abs() < 1e-9);
            // Determinístico.
            assert_eq!(plano, planejar(&c.projeto, &perfil, &pecas).expect("plano"));
        }

        /// A peça (uma só, material com ou sem veio, refilo e sobra do perfil aleatórios) dispara
        /// o `FB002` se e só se o `planejar` devolve `NaoCabe`: as duas usam a mesma regra.
        fn fb002_e_nao_cabe(
            c_final: f64,
            l_final: f64,
            tem_veio: bool,
            veio: Veio,
            refilo: f64,
            sobra: f64,
        ) -> (bool, bool) {
            let mut c = cena();
            let mut m = chapa_mat("Carvalho", 18.0);
            if let TipoMaterial::Chapa {
                tem_veio: tv,
                refilo: r,
                ..
            } = &mut m.tipo
            {
                *tv = tem_veio;
                *r = med(refilo);
            }
            let mat = c.inserir(m);
            let mut ch = c.chapa(1, c_final, l_final, 18.0, Fitas::default());
            ch.material = mat;
            ch.veio = veio;
            c.inserir(ch);
            let mut perfil = perfis_de_fabrica().remove(2);
            perfil.medidas.sobra_esquadrejar = med(sobra);
            let pecas = pecas_do_projeto(&c.projeto, &perfil);
            let fb002 = crate::verificacao::verificar(&c.projeto, &perfil, &pecas)
                .iter()
                .any(|v| v.codigo == "FB002");
            let nao_cabe = matches!(
                planejar(&c.projeto, &perfil, &pecas),
                Err(ErroPlano::NaoCabe { .. })
            );
            (fb002, nao_cabe)
        }

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(400))]
            #[test]
            fn fb002_presente_se_e_so_se_o_plano_diz_nao_cabe(
                c_final in 1u32..3000,
                l_final in 1u32..2100,
                tem_veio in any::<bool>(),
                veio in prop_oneof![
                    Just(Veio::Comprimento), Just(Veio::Largura), Just(Veio::Indiferente)],
                refilo in 0u32..40,
                sobra in 0u32..6,
            ) {
                let (fb002, nao_cabe) = fb002_e_nao_cabe(
                    f64::from(c_final), f64::from(l_final), tem_veio, veio,
                    f64::from(refilo), f64::from(sobra));
                prop_assert_eq!(fb002, nao_cabe);
            }
        }

        #[test]
        fn fb002_considera_o_veio_e_a_sobra_do_perfil() {
            // Os dois casos da revisão: com veio na largura a peça de 1900 x 300 (sem ou com
            // sobra) não cabe em pé na chapa de 2750 x 1850 e não pode girar.
            assert_eq!(
                fb002_e_nao_cabe(1900.0, 300.0, true, Veio::Largura, 10.0, 0.0),
                (true, true)
            );
            assert_eq!(
                fb002_e_nao_cabe(1829.0, 300.0, true, Veio::Largura, 10.0, 2.0),
                (true, true)
            );
            // Sem veio (ou veio indiferente) a mesma peça gira e cabe.
            assert_eq!(
                fb002_e_nao_cabe(1900.0, 300.0, false, Veio::Largura, 10.0, 0.0),
                (false, false)
            );
            assert_eq!(
                fb002_e_nao_cabe(1900.0, 300.0, true, Veio::Indiferente, 10.0, 0.0),
                (false, false)
            );
        }

        #[test]
        fn orientacoes_que_cabem_respeita_veio_e_area_util() {
            let (uc, ul) = (2730 * MM, 1830 * MM);
            let o = |v, c, l| orientacoes_que_cabem(true, v, c * MM, l * MM, uc, ul);
            assert_eq!(o(Veio::Comprimento, 2000, 300), vec![false]);
            assert_eq!(o(Veio::Largura, 2000, 300), Vec::<bool>::new());
            assert_eq!(o(Veio::Largura, 300, 2000), vec![true]);
            assert_eq!(o(Veio::Indiferente, 2000, 300), vec![false]);
            assert_eq!(o(Veio::Indiferente, 1500, 300), vec![false, true]);
            assert_eq!(
                orientacoes_que_cabem(false, Veio::Largura, 1500 * MM, 300 * MM, uc, ul),
                vec![false, true]
            );
        }

        #[test]
        fn medida_de_corte_negativa_e_erro_no_plano_e_no_fb001() {
            let mut c = cena();
            let fitas = Fitas {
                c1: None,
                c2: None,
                l1: Some(c.fita1),
                l2: Some(c.fita1),
            };
            // Final 1 x 300 com fita de 1 mm que desconta nos dois lados: corte de -1 mm.
            let ch = c.chapa(1, 1.0, 300.0, 18.0, fitas);
            c.inserir(ch);
            let ch = c.chapa(2, 500.0, 300.0, 18.0, Fitas::default());
            c.inserir(ch);
            let perfil = perfis_de_fabrica().remove(2);
            let pecas = pecas_do_projeto(&c.projeto, &perfil);
            assert!(pecas[0].largura_corte.um() <= 0 || pecas[0].comprimento_corte.um() <= 0);
            let v = crate::verificacao::verificar(&c.projeto, &perfil, &pecas);
            let fb001: Vec<_> = v.iter().filter(|x| x.codigo == "FB001").collect();
            assert_eq!(fb001.len(), 1, "{v:?}");
            assert_eq!(fb001[0].nivel, crate::verificacao::Nivel::Erro);
            assert!(fb001[0].bloqueia.plano);
            assert!(matches!(
                planejar(&c.projeto, &perfil, &pecas),
                Err(ErroPlano::MedidaInvalida { numero }) if numero == pecas[0].numero
            ));
        }

        #[test]
        fn plano_com_nesting_usa_fresa_mais_folga_e_guarda_o_uso() {
            let mut c = cena();
            for i in 0..6u16 {
                let ch = c.chapa(i + 1, 900.0, 600.0, 18.0, Fitas::default());
                c.inserir(ch);
            }
            let mut perfil = perfis_de_fabrica().remove(2);
            perfil.maquina = Some(crate::testes_comuns::cadastro_de_maquina());
            perfil.plano.nesting = Some(crate::perfil::ConfigNesting {
                diametro_da_fresa: None,
                folga: med(0.5),
            });
            let pecas = pecas_do_projeto(&c.projeto, &perfil);
            let plano = planejar(&c.projeto, &perfil, &pecas).expect("plano");
            assert_eq!(
                plano.nesting,
                Some(NestingUsado {
                    diametro_da_fresa: med(6.0),
                    folga: med(0.5),
                })
            );
            // Toda peça uma vez, e entre duas peças da mesma chapa fica a fresa mais a folga.
            let mut vistos: Vec<usize> = plano
                .chapas
                .iter()
                .flat_map(|ch| ch.pecas.iter().map(|p| p.indice))
                .collect();
            vistos.sort_unstable();
            assert_eq!(vistos, (0..6).collect::<Vec<_>>());
            let folga = 6_500;
            for ch in &plano.chapas {
                for (i, a) in ch.pecas.iter().enumerate() {
                    for b in &ch.pecas[i + 1..] {
                        let (ax, ay) = (a.x.um(), a.y.um());
                        let (aw, ah) = (a.comprimento.um(), a.largura.um());
                        let (bx, by) = (b.x.um(), b.y.um());
                        let (bw, bh) = (b.comprimento.um(), b.largura.um());
                        assert!(
                            ax + aw + folga <= bx
                                || bx + bw + folga <= ax
                                || ay + ah + folga <= by
                                || by + bh + folga <= ay,
                            "{a:?} perto de {b:?}"
                        );
                    }
                }
            }
        }

        #[test]
        fn nesting_sem_fresa_e_erro_do_plano() {
            let c = cena();
            let mut perfil = perfis_de_fabrica().remove(2);
            perfil.plano.nesting = Some(crate::perfil::ConfigNesting {
                diametro_da_fresa: None,
                folga: med(0.0),
            });
            assert_eq!(
                planejar(&c.projeto, &perfil, &[]),
                Err(ErroPlano::SemFresaDoNesting)
            );
        }

        #[test]
        fn peca_maior_que_a_chapa_util_e_erro() {
            let mut c = cena();
            let ch = c.chapa(1, 2731.0, 500.0, 18.0, Fitas::default());
            c.inserir(ch);
            let perfil = perfis_de_fabrica().remove(2);
            let pecas = pecas_do_projeto(&c.projeto, &perfil);
            assert!(matches!(
                planejar(&c.projeto, &perfil, &pecas),
                Err(ErroPlano::NaoCabe { .. })
            ));
        }
    }
}
