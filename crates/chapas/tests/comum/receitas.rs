//! Gerador de receitas aleatórias válidas (proptest), compartilhado pelos testes de
//! propriedade do motor e do conjunto motor + verificações.
#![allow(dead_code)]

use modelo::*;
use proptest::prelude::*;

use super::{
    CORREDICA, DOBRADICA, DOBRADICA_EMBUTIDA, MDF18, PUXADOR, ferragens_partida, id,
    materiais_partida, mm,
};

pub fn tamanho() -> impl Strategy<Value = Tamanho> {
    prop_oneof![
        (1u16..4).prop_map(Tamanho::Proporcao),
        (1500u32..4000).prop_map(|d| Tamanho::Fixo(mm(f64::from(d) / 10.0))),
    ]
}

/// Conteúdo de um vão livre (os nós são numerados depois).
#[derive(Clone, Debug)]
pub enum ItemGen {
    Nada,
    Regulaveis(u8),
    Fixa,
    Gaveteiro(u8),
}

pub fn item_gen() -> impl Strategy<Value = ItemGen> {
    prop_oneof![
        Just(ItemGen::Nada),
        (0u8..4).prop_map(ItemGen::Regulaveis),
        Just(ItemGen::Fixa),
        (1u8..4).prop_map(ItemGen::Gaveteiro),
    ]
}

#[derive(Clone, Debug)]
pub struct ReceitaGen {
    pub largura: u32,
    pub altura: u32,
    pub profundidade: u32,
    pub caixa18: bool,
    pub tampo: u8,
    pub base: u8,
    pub divisao: Option<(bool, Vec<Tamanho>)>,
    pub itens: Vec<ItemGen>,
    pub frente: u8,
    pub sobreposicao: u8,
    /// Dividido: uma frente para cada parte, com estes tipos e sobreposições.
    pub por_parte: Option<Vec<(u8, u8)>>,
}

pub fn receita_gen() -> impl Strategy<Value = ReceitaGen> {
    (
        3000u32..16000,
        3000u32..24000,
        2800u32..6500,
        any::<bool>(),
        0u8..3,
        0u8..4,
        proptest::option::of((any::<bool>(), proptest::collection::vec(tamanho(), 2..4))),
        proptest::collection::vec(item_gen(), 3),
        0u8..7,
        0u8..3,
        proptest::option::of(proptest::collection::vec((0u8..7, 0u8..3), 3)),
    )
        .prop_map(
            |(
                largura,
                altura,
                profundidade,
                caixa18,
                tampo,
                base,
                divisao,
                itens,
                frente,
                sobreposicao,
                por_parte,
            )| ReceitaGen {
                largura,
                altura,
                profundidade,
                caixa18,
                tampo,
                base,
                divisao,
                itens,
                frente,
                sobreposicao,
                por_parte,
            },
        )
}

pub fn conteudo(i: &ItemGen, no: &mut u32) -> Conteudo {
    let mut proximo = || {
        let n = *no;
        *no += 1;
        n
    };
    Conteudo::Livre(match i {
        ItemGen::Nada => vec![],
        ItemGen::Regulaveis(q) => vec![Item::PrateleirasRegulaveis {
            no: proximo(),
            quantidade: *q,
            recuo: mm(20.0),
        }],
        ItemGen::Fixa => vec![Item::PrateleiraFixa {
            no: proximo(),
            altura: Tamanho::Proporcao(1),
        }],
        ItemGen::Gaveteiro(n) => {
            let mut frentes = vec![Tamanho::Fixo(mm(140.0)); usize::from(*n - 1)];
            frentes.push(Tamanho::Proporcao(1));
            vec![Item::Gaveteiro {
                no: proximo(),
                frentes,
                corredica: id(CORREDICA),
                puxador: Some(id(PUXADOR)),
                construcao: Default::default(),
            }]
        }
    })
}

pub fn montar(g: &ReceitaGen) -> Receita {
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
    let mut no = 1;
    let mut cobertos = vec![0];
    r.trechos[0].interior = match &g.divisao {
        None => Vao {
            no: 0,
            conteudo: conteudo(&g.itens[0], &mut no),
        },
        Some((vertical, tamanhos)) => {
            let mut partes = Vec::new();
            cobertos.clear();
            for (i, t) in tamanhos.iter().enumerate() {
                let n = no;
                no += 1;
                cobertos.push(n);
                partes.push(Parte::nova(
                    *t,
                    Vao {
                        no: n,
                        conteudo: conteudo(&g.itens[i], &mut no),
                    },
                ));
            }
            Vao {
                no: 0,
                conteudo: Conteudo::Dividido {
                    sentido: if *vertical {
                        Sentido::Vertical
                    } else {
                        Sentido::Horizontal
                    },
                    partes,
                },
            }
        }
    };
    let frente = |no: u32, cobre: Vec<u32>, tipo: u8, sob: u8| -> Option<Frente> {
        let tipo = match tipo {
            0 => return None,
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
        ][usize::from(sob)];
        let dobradica = if sobreposicao == Sobreposicao::Embutida {
            id(DOBRADICA_EMBUTIDA)
        } else {
            id(DOBRADICA)
        };
        Some(Frente {
            ligacao: None,
            no,
            cobre,
            tipo,
            sobreposicao,
            dobradica: Some(dobradica),
            puxador: Some(id(PUXADOR)),
            pistao: None,
            correr: None,
        })
    };
    r.trechos[0].frentes = match (&g.divisao, &g.por_parte) {
        (Some(_), Some(tipos)) => cobertos
            .iter()
            .zip(tipos)
            .filter_map(|(c, (t, s))| {
                let f = frente(no, vec![*c], *t, *s);
                no += 1;
                f
            })
            .collect(),
        _ => frente(no, cobertos, g.frente, g.sobreposicao)
            .into_iter()
            .collect(),
    };
    r.proximo_no = no + 1;
    r
}
