//! Gerador de receitas aleatórias mais rico (achado 15 da revisão): divisões em até 3 níveis
//! nos dois sentidos, itens combinados no mesmo vão (inclusive os que conflitam), frentes que
//! cobrem qualquer vão (inclusive a raiz sobre gaveteiro de um filho), sobreposição total,
//! meia e embutida, recuo variado, folgas ímpares, fundo em rasgo ou sobreposto, junção só de
//! cavilha ou só de parafuso, tabela de dobradiças variada e ajustes aleatórios válidos.
#![allow(dead_code)]

use modelo::*;
use proptest::prelude::*;

use super::{
    CORREDICA, DOBRADICA, DOBRADICA_EMBUTIDA, DOBRADICA_MEIA, MDF18, PUXADOR, ferragens_partida,
    id, materiais_partida, mm,
};

#[derive(Clone, Debug)]
pub enum ItemRico {
    Fixa(Tamanho),
    Regulaveis { quantidade: u8, recuo_decimos: u16 },
    Gaveteiro { gavetas: u8, puxador: bool },
}

#[derive(Clone, Debug)]
pub enum VaoRico {
    Livre(Vec<ItemRico>),
    Dividido {
        vertical: bool,
        partes: Vec<(Tamanho, VaoRico)>,
    },
}

#[derive(Clone, Debug)]
pub struct FrenteRica {
    /// Índice (módulo a quantidade) na lista de vãos da receita, na ordem da árvore.
    pub alvo: u8,
    /// `true`: o alvo é escolhido entre os vãos livres sem gaveteiro que nenhuma frente
    /// anterior cobre (receita sem conflito); `false`: qualquer vão (pode conflitar).
    pub sensata: bool,
    pub tipo: u8,
    pub sobreposicao: u8,
    pub puxador: bool,
}

#[derive(Clone, Debug)]
pub struct ReceitaRica {
    pub largura: u32,
    pub altura: u32,
    pub profundidade: u32,
    pub caixa18: bool,
    pub tampo: u8,
    pub base: u8,
    pub juncao: u8,
    pub fundo_sobreposto: bool,
    /// Índices nas listas de folgas: entre portas, borda externa, entre gavetas.
    pub folgas: (u8, u8, u8),
    pub interior: VaoRico,
    pub frentes: Vec<FrenteRica>,
    /// Variante da tabela de quantidade das dobradiças (ver [`tabela_de_dobradicas`]).
    pub tabela: u8,
    /// Ajustes: (qual ferragem ou chapa, que mudança), resolvidos depois da primeira geração.
    pub ajustes: Vec<(u16, u8)>,
}

pub fn tamanho_rico() -> impl Strategy<Value = Tamanho> {
    prop_oneof![
        3 => (1u16..4).prop_map(Tamanho::Proporcao),
        1 => (1000u32..4000).prop_map(|d| Tamanho::Fixo(mm(f64::from(d) / 10.0))),
    ]
}

pub fn item_rico() -> impl Strategy<Value = ItemRico> {
    prop_oneof![
        tamanho_rico().prop_map(ItemRico::Fixa),
        (0u8..4, 0u16..600).prop_map(|(quantidade, recuo_decimos)| ItemRico::Regulaveis {
            quantidade,
            recuo_decimos
        }),
        (1u8..4, any::<bool>())
            .prop_map(|(gavetas, puxador)| ItemRico::Gaveteiro { gavetas, puxador }),
    ]
}

pub fn vao_rico() -> impl Strategy<Value = VaoRico> {
    // Folha: nenhum item, um item, duas prateleiras fixas (vale) ou, raramente, dois itens
    // quaisquer (podem conflitar de propósito).
    let folha = prop_oneof![
        3 => Just(Vec::new()),
        12 => proptest::collection::vec(item_rico(), 1..2),
        2 => (tamanho_rico(), tamanho_rico())
            .prop_map(|(a, b)| vec![ItemRico::Fixa(a), ItemRico::Fixa(b)]),
        1 => proptest::collection::vec(item_rico(), 2..3),
    ]
    .prop_map(VaoRico::Livre);
    folha.prop_recursive(2, 12, 3, |interno| {
        (
            any::<bool>(),
            proptest::collection::vec((tamanho_rico(), interno), 2..4),
        )
            .prop_map(|(vertical, partes)| VaoRico::Dividido { vertical, partes })
    })
}

pub fn frente_rica() -> impl Strategy<Value = FrenteRica> {
    (
        any::<u8>(),
        proptest::bool::weighted(0.85),
        1u8..7,
        0u8..3,
        any::<bool>(),
    )
        .prop_map(|(alvo, sensata, tipo, sobreposicao, puxador)| FrenteRica {
            alvo,
            sensata,
            tipo,
            sobreposicao,
            puxador,
        })
}

pub fn receita_rica() -> impl Strategy<Value = ReceitaRica> {
    (
        (
            3000u32..16000,
            3000u32..24000,
            2800u32..6500,
            any::<bool>(),
            0u8..3,
            0u8..4,
            0u8..3,
            any::<bool>(),
        ),
        (0u8..4, 0u8..3, 0u8..3),
        vao_rico(),
        proptest::collection::vec(frente_rica(), 0..4),
        0u8..3,
        proptest::collection::vec((any::<u16>(), 0u8..6), 0..3),
    )
        .prop_map(
            |(
                (largura, altura, profundidade, caixa18, tampo, base, juncao, fundo_sobreposto),
                folgas,
                interior,
                frentes,
                tabela,
                ajustes,
            )| ReceitaRica {
                largura,
                altura,
                profundidade,
                caixa18,
                tampo,
                base,
                juncao,
                fundo_sobreposto,
                folgas,
                interior,
                frentes,
                tabela,
                ajustes,
            },
        )
}

const ENTRE_PORTAS: [f64; 4] = [2.0, 2.5, 3.0, 3.5];
const BORDA_EXTERNA: [f64; 3] = [1.0, 1.5, 2.0];
const ENTRE_GAVETAS: [f64; 3] = [2.0, 2.5, 3.0];

/// Monta o vão; `vaos` recebe todos os nós de vão, `folhas` os vãos livres sem gaveteiro.
fn montar_vao(v: &VaoRico, no: &mut u32, vaos: &mut Vec<u32>, folhas: &mut Vec<u32>) -> Vao {
    let meu = *no;
    *no += 1;
    vaos.push(meu);
    if let VaoRico::Livre(itens) = v
        && !itens
            .iter()
            .any(|i| matches!(i, ItemRico::Gaveteiro { .. }))
    {
        folhas.push(meu);
    }
    let conteudo = match v {
        VaoRico::Livre(itens) => Conteudo::Livre(
            itens
                .iter()
                .map(|i| {
                    let n = *no;
                    *no += 1;
                    match i {
                        ItemRico::Fixa(altura) => Item::PrateleiraFixa {
                            no: n,
                            altura: *altura,
                        },
                        ItemRico::Regulaveis {
                            quantidade,
                            recuo_decimos,
                        } => Item::PrateleirasRegulaveis {
                            no: n,
                            quantidade: *quantidade,
                            recuo: mm(f64::from(*recuo_decimos) / 10.0),
                        },
                        ItemRico::Gaveteiro { gavetas, puxador } => {
                            let mut frentes =
                                vec![Tamanho::Fixo(mm(140.0)); usize::from(*gavetas - 1)];
                            frentes.push(Tamanho::Proporcao(1));
                            Item::Gaveteiro {
                                no: n,
                                frentes,
                                corredica: id(CORREDICA),
                                puxador: puxador.then(|| id(PUXADOR)),
                                construcao: Default::default(),
                            }
                        }
                    }
                })
                .collect(),
        ),
        VaoRico::Dividido { vertical, partes } => Conteudo::Dividido {
            sentido: if *vertical {
                Sentido::Vertical
            } else {
                Sentido::Horizontal
            },
            partes: partes
                .iter()
                .map(|(t, filho)| Parte::nova(*t, montar_vao(filho, no, vaos, folhas)))
                .collect(),
        },
    };
    Vao { no: meu, conteudo }
}

pub fn montar_rica(g: &ReceitaRica) -> Receita {
    let mut r = chapas::pontos_de_partida::balcao(&materiais_partida(), &ferragens_partida());
    let c = &mut r.trechos[0].caixa;
    c.largura = mm(f64::from(g.largura) / 10.0);
    c.altura = mm(f64::from(g.altura) / 10.0);
    c.profundidade = mm(f64::from(g.profundidade) / 10.0);
    if g.caixa18 {
        c.material_caixa = id(MDF18);
    }
    c.tampo = match g.tampo {
        0 => Tampo::Inteiro,
        1 => Tampo::Travessas { largura: mm(80.0) },
        _ => Tampo::Nenhum,
    };
    c.base = match g.base {
        0 => Base::Pes {
            altura: mm(100.0),
            recuo_rodape: mm(50.0),
        },
        1 => Base::Rodape {
            altura: mm(100.0),
            recuo: mm(50.0),
        },
        2 => Base::Chao,
        _ => Base::Suspenso,
    };
    let p = &mut r.padrao;
    p.juncao = [
        JuncaoCaixa::MinifixCavilha,
        JuncaoCaixa::Cavilha,
        JuncaoCaixa::Parafuso,
    ][usize::from(g.juncao % 3)];
    if g.fundo_sobreposto {
        p.fundo = Fundo::Sobreposto;
    }
    p.folgas.entre_portas = mm(ENTRE_PORTAS[usize::from(g.folgas.0 % 4)]);
    p.folgas.borda_externa = mm(BORDA_EXTERNA[usize::from(g.folgas.1 % 3)]);
    p.folgas.entre_gavetas = mm(ENTRE_GAVETAS[usize::from(g.folgas.2 % 3)]);

    let mut no = 0;
    let mut vaos = Vec::new();
    let mut folhas = Vec::new();
    r.trechos[0].interior = montar_vao(&g.interior, &mut no, &mut vaos, &mut folhas);
    r.trechos[0].frentes = g
        .frentes
        .iter()
        .filter_map(|f| {
            let alvo = if f.sensata {
                if folhas.is_empty() {
                    return None;
                }
                folhas.remove(usize::from(f.alvo) % folhas.len())
            } else {
                vaos[usize::from(f.alvo) % vaos.len()]
            };
            let n = no;
            no += 1;
            let tipo = match f.tipo {
                1 => TipoFrente::Porta {
                    lado: LadoPorta::Esquerda,
                },
                2 => TipoFrente::Porta {
                    lado: LadoPorta::Direita,
                },
                3 => TipoFrente::ParDePortas,
                4 => TipoFrente::Basculante,
                5 => TipoFrente::Fixa,
                _ => TipoFrente::Aberto,
            };
            let sobreposicao = [
                Sobreposicao::Total,
                Sobreposicao::Meia,
                Sobreposicao::Embutida,
            ][usize::from(f.sobreposicao % 3)];
            Some(Frente {
                ligacao: None,
                no: n,
                cobre: vec![alvo],
                tipo,
                sobreposicao,
                dobradica: Some(id(match sobreposicao {
                    Sobreposicao::Total => DOBRADICA,
                    Sobreposicao::Meia => DOBRADICA_MEIA,
                    Sobreposicao::Embutida => DOBRADICA_EMBUTIDA,
                })),
                puxador: f.puxador.then(|| id(PUXADOR)),
                pistao: None,
                correr: None,
            })
        })
        .collect();
    r.proximo_no = no;
    r
}

/// A tabela de quantidade de dobradiças da variante (0 = a de fábrica). Todas terminam em
/// faixa aberta, como a validação do modelo exige.
pub fn tabela_de_dobradicas(variante: u8) -> Option<TabelaQuantidade> {
    let faixa = |ate: Option<f64>, quantidade| FaixaQuantidade {
        ate: ate.map(mm),
        quantidade,
    };
    match variante % 3 {
        1 => Some(TabelaQuantidade(vec![
            faixa(Some(700.0), 2),
            faixa(Some(1400.0), 3),
            faixa(None, 4),
        ])),
        2 => Some(TabelaQuantidade(vec![
            faixa(Some(1000.0), 2),
            faixa(None, 3),
        ])),
        _ => None,
    }
}

/// Aplica a variante da tabela às duas dobradiças do catálogo de teste.
pub fn aplicar_tabela(item: &mut ItemFerragem, variante: u8) {
    if let (Some(t), RegraFuracao::DobradicaCaneco(r)) =
        (tabela_de_dobradicas(variante), &mut item.regra)
    {
        r.quantidade = t;
    }
}

/// Os ajustes do gerador sobre uma geração sem ajustes: só mudanças que o motor aceita e que
/// não tiram ferragem necessária (nota numa chapa, troca do material de uma frente pelo de
/// 18, veio da frente, suprimir um puxador). Alguns índices de mudança não geram ajuste, para
/// que parte dos casos fique sem nenhum.
pub fn resolver_ajustes(
    g: &ReceitaRica,
    chapas: &[Chave],
    ferragens: &[(ChaveFerragem, Medida)],
) -> Vec<Ajuste> {
    let mut saida = Vec::new();
    for (i, (qual, mudanca)) in g.ajustes.iter().enumerate() {
        let indice = usize::from(*qual);
        let nova = match mudanca % 6 {
            0 if !chapas.is_empty() => Some(Ajuste {
                alvo: Alvo::Chapa(chapas[indice % chapas.len()].clone()),
                mudanca: Mudanca::Nota(format!("nota {i}")),
            }),
            1 => {
                let frentes: Vec<_> = chapas
                    .iter()
                    .filter(|k| matches!(k.papel, Papel::Porta | Papel::FrenteFixa))
                    .collect();
                (!frentes.is_empty()).then(|| Ajuste {
                    alvo: Alvo::Chapa(frentes[indice % frentes.len()].clone()),
                    mudanca: Mudanca::Material(id(MDF18)),
                })
            }
            2 => {
                let frentes: Vec<_> = chapas
                    .iter()
                    .filter(|k| matches!(k.papel, Papel::Porta | Papel::FrenteGaveta))
                    .collect();
                (!frentes.is_empty()).then(|| Ajuste {
                    alvo: Alvo::Chapa(frentes[indice % frentes.len()].clone()),
                    mudanca: Mudanca::Veio(Veio::Largura),
                })
            }
            3 => {
                let puxadores: Vec<_> = ferragens
                    .iter()
                    .filter(|(k, _)| k.tipo == TipoFerragem::Puxador)
                    .collect();
                (!puxadores.is_empty()).then(|| Ajuste {
                    alvo: Alvo::Ferragem(puxadores[indice % puxadores.len()].0.clone()),
                    mudanca: Mudanca::Suprimir,
                })
            }
            _ => None,
        };
        saida.extend(nova);
    }
    saida
}
