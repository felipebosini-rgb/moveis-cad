//! Propriedades do motor com receitas aleatórias (proptest).

mod comum;

use std::collections::BTreeSet;

use chapas::geometria::{Aabb, caixa_envolvente};
use chapas::medidas::dividir;
use chapas::regras::colisao::dentro_da_peca;
use chapas::{IdsSequenciais, chaves_previstas, recalcular_movel};
use comum::*;
use modelo::*;
use proptest::prelude::*;

const DECIMO: i32 = 100;

fn tamanho() -> impl Strategy<Value = Tamanho> {
    prop_oneof![
        (1u16..4).prop_map(Tamanho::Proporcao),
        (1500u32..4000).prop_map(|d| Tamanho::Fixo(mm(f64::from(d) / 10.0))),
    ]
}

/// Conteúdo de um vão livre (os nós são numerados depois).
#[derive(Clone, Debug)]
enum ItemGen {
    Nada,
    Regulaveis(u8),
    Fixa,
    Gaveteiro(u8),
}

fn item_gen() -> impl Strategy<Value = ItemGen> {
    prop_oneof![
        Just(ItemGen::Nada),
        (0u8..4).prop_map(ItemGen::Regulaveis),
        Just(ItemGen::Fixa),
        (1u8..4).prop_map(ItemGen::Gaveteiro),
    ]
}

#[derive(Clone, Debug)]
struct ReceitaGen {
    largura: u32,
    altura: u32,
    profundidade: u32,
    caixa18: bool,
    tampo: u8,
    base: u8,
    divisao: Option<(bool, Vec<Tamanho>)>,
    itens: Vec<ItemGen>,
    frente: u8,
    sobreposicao: u8,
    /// Dividido: uma frente para cada parte, com estes tipos e sobreposições.
    por_parte: Option<Vec<(u8, u8)>>,
}

fn receita_gen() -> impl Strategy<Value = ReceitaGen> {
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

fn conteudo(i: &ItemGen, no: &mut u32) -> Conteudo {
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
            }]
        }
    })
}

fn montar(g: &ReceitaGen) -> Receita {
    let mut r = chapas::pontos_de_partida::balcao(&materiais_partida(), &ferragens_partida());
    let c = &mut r.caixa;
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
        0 => Base::Pes { altura: mm(100.0) },
        1 => Base::Rodape {
            altura: mm(100.0),
            recuo: mm(50.0),
        },
        2 => Base::Chao,
        _ => Base::Suspenso,
    };
    let mut no = 1;
    let mut cobertos = vec![0];
    r.interior = match &g.divisao {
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
                partes.push((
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
            no,
            cobre,
            tipo,
            sobreposicao,
            dobradica: Some(dobradica),
            puxador: Some(id(PUXADOR)),
        })
    };
    r.frentes = match (&g.divisao, &g.por_parte) {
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

/// A caixa do móvel inteiro: largura × profundidade (mais a frente de 18 adiante) × altura
/// (mais os pés ou o rodapé).
fn envolvente(r: &Receita) -> Aabb {
    let extra = match r.caixa.base {
        Base::Pes { altura } | Base::Rodape { altura, .. } => altura,
        Base::Chao | Base::Suspenso => Medida::ZERO,
    };
    Aabb::de_faixas(
        (Medida::ZERO, r.caixa.largura),
        (mm(-18.0), r.caixa.profundidade),
        (Medida::ZERO, r.caixa.altura + extra),
    )
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, ..ProptestConfig::default() })]

    #[test]
    fn partes_somam_o_vao(total in 1000i32..3_000_000, ts in proptest::collection::vec(tamanho(), 1..6)) {
        let total = Medida::de_um(total / DECIMO * DECIMO);
        let partes = dividir(total, &ts);
        prop_assert_eq!(partes.len(), ts.len());
        prop_assert_eq!(partes.iter().fold(Medida::ZERO, |a, b| a + *b), total);
        for p in &partes {
            prop_assert_eq!(p.um() % DECIMO, 0);
        }
    }

    #[test]
    fn geracao_valida(g in receita_gen()) {
        let r = montar(&g);
        let ger = gerar_simples(&r, &[]);
        // Determinismo.
        prop_assert_eq!(&gerar_simples(&r, &[]), &ger);
        // Chaves únicas e todas previstas.
        let prev = chaves_previstas(&r, &catalogo()).unwrap();
        let mut vistas = BTreeSet::new();
        for c in &ger.chapas {
            let k = c.chapa.chave().cloned();
            prop_assert!(k.is_some());
            let k = k.unwrap();
            prop_assert!(prev.chapas.contains(&k), "chave não prevista {}", k);
            prop_assert!(vistas.insert(k.clone()), "chave repetida {}", k);
        }
        let mut vistas = BTreeSet::new();
        for f in &ger.ferragens {
            let k = f.ferragem.chave().cloned().unwrap();
            prop_assert!(prev.ferragens.contains(&k), "ferragem não prevista {}", k);
            prop_assert!(vistas.insert(k.clone()), "ferragem repetida {}", k);
        }
        let ids: BTreeSet<_> = ger.chapas.iter().map(|c| c.id.uuid())
            .chain(ger.ferragens.iter().map(|f| f.id.uuid())).collect();
        prop_assert_eq!(ids.len(), ger.chapas.len() + ger.ferragens.len());

        let env = envolvente(&r);
        let caixas: Vec<(Papel, Aabb)> = ger.chapas.iter()
            .map(|c| (c.chapa.papel.clone(), caixa_envolvente(&c.chapa).unwrap()))
            .collect();
        for c in &ger.chapas {
            let ch = &c.chapa;
            // Medidas positivas, múltiplas de 0,1 mm.
            for m in [ch.comprimento, ch.largura, ch.espessura] {
                prop_assert!(m > Medida::ZERO, "{:?} {}", ch.papel, m);
                prop_assert_eq!(m.um() % DECIMO, 0, "{:?} {}", ch.papel, m);
            }
            // Usinagens dentro da peça.
            for u in &ch.usinagens {
                prop_assert!(dentro_da_peca(u, ch.dimensoes()), "{:?} fora: {:?}", ch.papel, u);
            }
        }
        for (p, a) in &caixas {
            prop_assert!(env.contem(a), "{:?} fora do móvel: {:?} em {:?}", p, a, env);
        }
        // Nenhum par de chapas se atravessa, exceto o fundo dentro do rasgo.
        for (i, (pa, a)) in caixas.iter().enumerate() {
            for (pb, b) in &caixas[i + 1..] {
                if *pa == Papel::Fundo || *pb == Papel::Fundo {
                    continue;
                }
                prop_assert!(!a.se_atravessam(b), "{:?} atravessa {:?}: {:?} {:?}", pa, pb, a, b);
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 128, ..ProptestConfig::default() })]

    /// Recalcular duas vezes não muda nada; mudar a largura mantém os ids das chaves que
    /// continuam.
    #[test]
    fn idempotencia_e_ids_mantidos(g in receita_gen(), nova_largura in 3000u32..16000) {
        let r = montar(&g);
        let mut p = projeto_com(Some(r));
        let mut ids = IdsSequenciais::novo(INICIO_IDS);
        recalcular_movel(&mut p, id(MOVEL), &mut ids).unwrap();
        let antes = p.clone();
        let (resumo, _) = recalcular_movel(&mut p, id(MOVEL), &mut ids).unwrap();
        prop_assert!(resumo.e_vazio(), "{:?}", resumo);
        prop_assert_eq!(&p, &antes);

        let ids_de = |p: &Projeto| -> std::collections::BTreeMap<Chave, Uuid> {
            p.chapas_do_movel(id(MOVEL)).filter_map(|(i, c)| c.chave().map(|k| (k.clone(), i.uuid())))
                .chain(p.ferragens_do_movel(id(MOVEL)).filter_map(|(i, f)| f.chave().map(|k| (k.clone(), i.uuid()))))
                .collect()
        };
        let ids_antes = ids_de(&p);
        p.transacao("largura", |tx| tx.alterar(id::<Movel>(MOVEL), |m| {
            if let Some(r) = m.receita.as_mut() {
                r.caixa.largura = mm(f64::from(nova_largura) / 10.0);
            }
        })).unwrap();
        recalcular_movel(&mut p, id(MOVEL), &mut ids).unwrap();
        for (k, u) in ids_de(&p) {
            if let Some(v) = ids_antes.get(&k) {
                prop_assert_eq!(*v, u, "id trocado em {}", k);
            }
        }
    }
}
