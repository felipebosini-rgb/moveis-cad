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
//! Tudo é inteiro em micrômetros e determinístico: mesmas entradas, mesmo plano. Não reaproveita a
//! sobra acima das peças mais baixas de uma faixa: é uma heurística simples, não um otimizador.
//! A peça que não cabe na área útil já é o erro `FB002` das travas; aqui só se defende com
//! [`ErroPlano::NaoCabe`].
//!
//! Coordenadas: origem no canto inferior esquerdo da **área útil** (dentro do refilo), `x` ao
//! longo do comprimento da chapa e `y` ao longo da largura.

use std::fmt;

use modelo::{Id, Material, Medida, Projeto, TipoMaterial, Veio};

use crate::peca::PecaFabricacao;
use crate::perfil::Perfil;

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
    pub chapas: Vec<ChapaDoPlano>,
    pub por_material: Vec<ResumoDoMaterial>,
    /// Área de todas as peças dividida pela área útil de todas as chapas, de 0 a 1.
    pub aproveitamento_total: f64,
}

/// Por que o plano não saiu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroPlano {
    /// A peça não cabe na área útil da chapa (o `FB002` das travas pega antes).
    NaoCabe { numero: String },
    /// O material da peça não é uma chapa do cadastro.
    SemChapa { numero: String },
}

impl fmt::Display for ErroPlano {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroPlano::NaoCabe { numero } => write!(
                f,
                "a peça {numero} não cabe na área útil da chapa inteira (ver FB002)"
            ),
            ErroPlano::SemChapa { numero } => {
                write!(f, "o material da peça {numero} não é uma chapa do cadastro")
            }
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

/// Candidatas de um item no quadro das faixas (`transposto` troca x e y), as que cabem na área
/// útil, a preferida primeiro (lado maior ao longo da faixa).
fn candidatas(item: &Item, transposto: bool, larg_q: i64, alt_q: i64) -> Vec<Candidata> {
    let mut v = Vec::with_capacity(2);
    let mut empurra = |w: i64, h: i64, girada: bool| {
        let (w, h) = if transposto { (h, w) } else { (w, h) };
        if w <= larg_q && h <= alt_q {
            v.push(Candidata { w, h, girada });
        }
    };
    match item.orientacao {
        Orientacao::Fixa { girada: false } => empurra(item.comprimento, item.largura, false),
        Orientacao::Fixa { girada: true } => empurra(item.largura, item.comprimento, true),
        Orientacao::Livre => {
            empurra(item.comprimento, item.largura, false);
            empurra(item.largura, item.comprimento, true);
        }
    }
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
        let c = candidatas(item, transposto, larg_q, alt_q);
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
    match (normal, transposta) {
        (Ok(a), Ok(b)) => {
            let melhor = (b.0.len(), b.1) < (a.0.len(), a.1);
            Ok(if melhor { b.0 } else { a.0 })
        }
        (Ok(a), Err(_)) => Ok(a.0),
        (Err(_), Ok(b)) => Ok(b.0),
        (Err(i), Err(_)) => Err(i),
    }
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
    let serra = i64::from(perfil.plano.espessura_serra.um());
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
                let orientacao = match (*tem_veio, p.veio) {
                    (true, Veio::Comprimento) => Orientacao::Fixa { girada: false },
                    (true, Veio::Largura) => Orientacao::Fixa { girada: true },
                    _ => Orientacao::Livre,
                };
                Item {
                    comprimento: i64::from(p.comprimento_corte.um()),
                    largura: i64::from(p.largura_corte.um()),
                    orientacao,
                }
            })
            .collect();
        let distribuicao =
            empacotar(util_c, util_l, serra, &itens).map_err(|k| ErroPlano::NaoCabe {
                numero: pecas[indices[k]].numero.clone(),
            })?;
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
        chapas,
        por_material,
        aproveitamento_total: razao(area_pecas, area_util),
    })
}

fn razao(a: i128, b: i128) -> f64 {
    if b <= 0 { 0.0 } else { a as f64 / b as f64 }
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
        #[test]
        fn plano_respeita_as_regras(
            serra in 0i64..8,
            partes in proptest::collection::vec((50i64..1200, 50i64..1200, orientacao()), 0..40),
        ) {
            let (util_c, util_l) = (2730 * MM, 1830 * MM);
            let itens: Vec<Item> = partes.iter().map(|&(c, l, o)| item(c, l, o)).collect();
            let plano = empacotar(util_c, util_l, serra * MM, &itens).expect("cabe");
            conferir(util_c, util_l, serra * MM, &itens, &plano)?;
            // Determinismo.
            prop_assert_eq!(&plano, &empacotar(util_c, util_l, serra * MM, &itens).expect("cabe"));
            // Aproveitamento = área das peças / área útil, por chapa.
            for chapa in &plano {
                let area: i128 = chapa.iter().map(|c| i128::from(c.w) * i128::from(c.h)).sum();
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

        #[test]
        fn chapa_pequena_com_pecas_grandes_tambem_respeita(
            partes in proptest::collection::vec((100i64..600, 100i64..600, orientacao()), 1..25),
        ) {
            let (util_c, util_l) = (1000 * MM, 700 * MM);
            let itens: Vec<Item> = partes.iter().map(|&(c, l, o)| item(c, l, o)).collect();
            let plano = empacotar(util_c, util_l, 4 * MM, &itens).expect("cabe");
            conferir(util_c, util_l, 4 * MM, &itens, &plano)?;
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
