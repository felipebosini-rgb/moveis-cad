//! Propriedades: `verificar_com` nunca entra em pânico, é determinística e coerente, com
//! chapas e usinagens aleatórias (inclusive medidas zero e enormes).

mod verificacao;

use chapas::verificacao::{
    Achado, ChavesPrevistas, Contexto, Nivel, aviso_aceito_de, pendentes_de_ciencia, pode_exportar,
    verificar_com, verificar_moveis_com,
};
use modelo::*;
use proptest::prelude::*;
use verificacao::*;

const N_FERRAGENS: u128 = 3;
const FERRAGEM_BASE: u128 = 300;
const CHAPA_BASE: u128 = 500;
const MAT_A: u128 = 10;
const MAT_B: u128 = 11;
const MAT_C: u128 = 12;
const FITA_ID: u128 = 13;

// As estratégias abaixo são `.boxed()` de propósito: sem isso o valor da árvore de `caso()`
// tinha ~71 KB (a de `usinagem()` ~40 KB, a de cada `medida()` ~3 KB) e o proptest, em modo
// debug, o copia várias vezes na pilha ao gerar cada caso, passando de 1,75 MiB. Em
// `BoxedStrategy` a árvore fica no heap e a pilha dos testes cabe em 192 KiB.

/// Medida de chapa: zero, minúscula, de armário, ou enorme.
fn medida() -> BoxedStrategy<Medida> {
    prop_oneof![
        1 => Just(0),
        1 => 1..=5000,
        4 => 0..=1_000_000,
        2 => 0..=3_000_000,
        1 => Just(i32::MAX),
        1 => 0..=i32::MAX,
    ]
    .prop_map(Medida::de_um)
    .boxed()
}

/// Coordenada de usinagem: pode ser negativa e enorme.
fn coordenada() -> BoxedStrategy<Medida> {
    prop_oneof![
        4 => 0..=1_000_000,
        2 => -3_000_000..=3_000_000,
        1 => Just(i32::MIN),
        1 => Just(i32::MAX),
        1 => i32::MIN..=i32::MAX,
    ]
    .prop_map(Medida::de_um)
    .boxed()
}

fn ponto() -> impl Strategy<Value = Ponto2> {
    (coordenada(), coordenada()).prop_map(|(x, y)| Ponto2::novo(x, y))
}

fn face() -> impl Strategy<Value = Face> {
    prop::sample::select(Face::TODAS.to_vec())
}

fn origem() -> impl Strategy<Value = OrigemUsinagem> {
    prop_oneof![
        Just(OrigemUsinagem::Manual),
        Just(OrigemUsinagem::Receita),
        (0..N_FERRAGENS).prop_map(|n| OrigemUsinagem::Ferragem(id(FERRAGEM_BASE + n))),
    ]
}

fn usinagem() -> BoxedStrategy<Usinagem> {
    let furo = (
        face(),
        coordenada(),
        coordenada(),
        medida(),
        medida(),
        any::<bool>(),
        origem(),
    )
        .prop_map(
            |(face, x, y, diametro, profundidade, passante, origem)| Usinagem::Furo {
                face,
                x,
                y,
                diametro,
                profundidade,
                passante,
                escareado: false,
                origem,
            },
        );
    let rasgo = (face(), ponto(), ponto(), medida(), medida(), origem()).prop_map(
        |(face, de, ate, largura, profundidade, origem)| Usinagem::Rasgo {
            face,
            de,
            ate,
            largura,
            profundidade,
            origem,
        },
    );
    let rebaixo = (
        face(),
        prop::collection::vec(ponto(), 0..5),
        medida(),
        origem(),
    )
        .prop_map(|(face, contorno, profundidade, origem)| Usinagem::Rebaixo {
            face,
            contorno,
            profundidade,
            origem,
        });
    let recorte =
        (prop::collection::vec(ponto(), 0..5), origem()).prop_map(|(contorno, origem)| {
            Usinagem::Recorte {
                contorno,
                origem,
                fita: None,
            }
        });
    prop_oneof![4 => furo, 2 => rasgo, 1 => rebaixo, 1 => recorte].boxed()
}

fn papel() -> impl Strategy<Value = Papel> {
    prop::sample::select(vec![
        Papel::LateralEsquerda,
        Papel::LateralDireita,
        Papel::Base,
        Papel::Tampo,
        Papel::TravessaFrontal,
        Papel::Fundo,
        Papel::Divisoria,
        Papel::PrateleiraFixa,
        Papel::PrateleiraRegulavel,
        Papel::Porta,
        Papel::FrenteGaveta,
        Papel::FrenteFixa,
        Papel::LateralGaveta,
        Papel::FundoGaveta,
        Papel::Rodape,
        Papel::Outro("Peça".into()),
    ])
}

fn veio() -> impl Strategy<Value = Veio> {
    prop::sample::select(vec![Veio::Comprimento, Veio::Largura, Veio::Indiferente])
}

fn fitas() -> BoxedStrategy<Fitas> {
    let fita = prop_oneof![Just(None), Just(Some(id::<Material>(FITA_ID)))];
    (fita.clone(), fita.clone(), fita.clone(), fita)
        .prop_map(|(c1, c2, l1, l2)| Fitas { c1, c2, l1, l2 })
        .boxed()
}

/// Rotação: troca e inversão de eixos (sem espelho), ou um giro qualquer em torno de Z; translação finita.
fn posicao() -> BoxedStrategy<Transformacao> {
    let alinhada = (0..6usize, 0..8u8).prop_map(|(perm, sinais)| {
        const PERMS: [[usize; 3]; 6] = [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ];
        let mut rotacao = [[0.0; 3]; 3];
        for (coluna, linha) in PERMS[perm].iter().enumerate() {
            rotacao[*linha][coluna] = if sinais >> coluna & 1 == 0 { 1.0 } else { -1.0 };
        }
        // Espelho não é posição válida (o modelo recusa): vira rotação invertendo um eixo.
        if !(Transformacao {
            translacao: [0.0; 3],
            rotacao,
        })
        .e_rotacao()
        {
            for linha in &mut rotacao {
                linha[2] = -linha[2];
            }
        }
        Transformacao {
            translacao: [0.0; 3],
            rotacao,
        }
    });
    let qualquer = (-720.0..720.0f64).prop_map(Transformacao::rotacao_z);
    let rotacao = prop_oneof![4 => alinhada, 1 => qualquer];
    (
        rotacao,
        prop::array::uniform3(prop_oneof![4 => -1000.0..1000.0f64, 1 => -1e9..1e9f64]),
    )
        .prop_map(|(mut t, translacao)| {
            t.translacao = translacao;
            t
        })
        .boxed()
}

fn material_da_chapa() -> impl Strategy<Value = u128> {
    prop::sample::select(vec![MAT_A, MAT_B, MAT_C])
}

fn chapa_aleatoria(indice: usize) -> BoxedStrategy<Chapa> {
    (
        papel(),
        (medida(), medida(), medida()),
        veio(),
        fitas(),
        prop::collection::vec(usinagem(), 0..8),
        posicao(),
        material_da_chapa(),
        any::<bool>(),
    )
        .prop_map(
            move |(papel, (c, l, e), veio, fitas, usinagens, posicao, material, gerada)| Chapa {
                numero: 0,
                movel: id(MOVEL),
                nome: None,
                origem: if gerada {
                    Origem::Gerada {
                        chave: Chave::nova(
                            if papel == Papel::Porta {
                                1
                            } else {
                                10 + indice as u32
                            },
                            papel.clone(),
                            indice as u16,
                        ),
                    }
                } else {
                    Origem::Manual
                },
                papel,
                comprimento: c,
                largura: l,
                espessura: e,
                material: id(material),
                veio,
                fitas,
                usinagens,
                posicao,
                etiquetas: vec![],
            },
        )
        .boxed()
}

fn material_chapa_aleatorio(nome: &'static str) -> BoxedStrategy<Material> {
    (medida(), medida(), medida(), medida(), any::<bool>())
        .prop_map(
            move |(espessura, comprimento, largura, refilo, tem_veio)| Material {
                nome: nome.into(),
                codigo: nome.into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Chapa {
                    espessura,
                    comprimento,
                    largura,
                    tem_veio,
                    refilo,
                },
                cor: None,
                textura: None,
                aparencia: None,
            },
        )
        .boxed()
}

fn regras() -> BoxedStrategy<Vec<RegraFuracao>> {
    (medida(), medida(), medida(), medida())
        .prop_map(|(a, b, c, d)| {
            // Diâmetros e comprimentos da corrediça precisam ser positivos e coerentes (o
            // modelo recusa o resto); as profundidades podem ser zero.
            let positiva = a.max(Medida::de_um(1));
            let minifix = RegraMinifix {
                diametro_haste: positiva,
                profundidade_pino: b,
                profundidade_tambor: vec![ProfundidadeTambor {
                    espessura_minima: c,
                    profundidade: d,
                }],
                ..RegraMinifix::default()
            };
            let cavilha = RegraCavilha {
                diametro: positiva,
                profundidade_face: b,
                ..RegraCavilha::default()
            };
            let dobradica = RegraDobradicaCaneco {
                profundidade_caneco: a,
                profundidade_furo_calco: b,
                quantidade: TabelaQuantidade(vec![
                    FaixaQuantidade {
                        ate: Some(c),
                        quantidade: 2,
                    },
                    FaixaQuantidade {
                        ate: None,
                        quantidade: 255,
                    },
                ]),
                ..RegraDobradicaCaneco::default()
            };
            let padrao = RegraCorredicaTelescopica::default();
            let comprimento_minimo = d.max(Medida::de_um(1));
            let corredica = RegraCorredicaTelescopica {
                comprimento_minimo,
                comprimento_maximo: padrao.comprimento_maximo.max(comprimento_minimo),
                profundidade_furo: a,
                ..padrao
            };
            // A dobradiça vai primeiro: o item de número `DOBRADICA`.
            vec![
                RegraFuracao::DobradicaCaneco(dobradica),
                RegraFuracao::Minifix(minifix),
                RegraFuracao::Cavilha(cavilha),
                RegraFuracao::CorredicaTelescopica(corredica),
                RegraFuracao::puxador(),
            ]
        })
        .boxed()
}

/// O móvel de teste: com ou sem receita, com limites aleatórios.
fn movel_aleatorio() -> BoxedStrategy<Movel> {
    (
        any::<bool>(),
        medida(),
        prop::option::of(medida()),
        medida(),
        prop::sample::select(vec![
            Sobreposicao::Total,
            Sobreposicao::Meia,
            Sobreposicao::Embutida,
        ]),
        any::<bool>(),
        medida(),
        medida(),
    )
        .prop_map(
            |(
                com_receita,
                distancia,
                minima,
                largura_porta,
                sobreposicao,
                basculante,
                prof,
                vao,
            )| {
                let mut padrao = PadraoConstrutivo::default();
                padrao.limites.distancia_minima_furo_borda = distancia;
                padrao.limites.medida_minima_peca = minima;
                padrao.limites.largura_maxima_porta = largura_porta;
                padrao.limites.vao_maximo_prateleira = vec![VaoMaximoPrateleira {
                    espessura: Medida::ZERO,
                    vao_maximo: vao,
                }];
                let receita = Receita {
                    cantos: Vec::new(),
                    motor: 0,
                    trechos: vec![Trecho {
                        acabamentos: Default::default(),
                        caixa: Caixa {
                            largura: mm(600.0),
                            altura: mm(720.0),
                            profundidade: prof,
                            material_caixa: id(MAT_A),
                            material_fundo: id(MAT_B),
                            material_frente: id(MAT_C),
                            material_fita_caixa: Some(id(FITA_ID)),
                            material_fita_frente: None,
                            tampo: Tampo::Inteiro,
                            base: Base::Chao,
                            lateral_a_vista: [true, false],
                        },
                        interior: Vao {
                            no: 0,
                            conteudo: Conteudo::Livre(vec![]),
                        },
                        frentes: vec![Frente {
                            ligacao: None,
                            no: 1,
                            cobre: vec![0],
                            tipo: if basculante {
                                TipoFrente::Basculante
                            } else {
                                TipoFrente::Porta {
                                    lado: LadoPorta::Esquerda,
                                }
                            },
                            sobreposicao,
                            dobradica: Some(id(DOBRADICA)),
                            puxador: None,
                            pistao: None,
                            correr: None,
                        }],
                    }],
                    padrao,
                    proximo_no: 2,
                };
                Movel {
                    proximo_numero_peca: 1,
                    ambiente: id(AMBIENTE),
                    nome: "Móvel".into(),
                    posicao: Transformacao::identidade(),
                    receita: com_receita.then_some(receita),
                    ajustes: vec![Ajuste {
                        alvo: Alvo::Chapa(Chave::nova(99, Papel::Base, 0)),
                        mudanca: Mudanca::Suprimir,
                    }],
                    encostado_em: None,
                    etiquetas: vec![],
                    numero: 0,
                    bancada: None,
                }
            },
        )
        .boxed()
}

#[derive(Debug)]
struct Caso {
    materiais: Vec<Material>,
    regras: Vec<RegraFuracao>,
    movel: Movel,
    chapas: Vec<Chapa>,
    ferragens: Vec<(usize, Vec<usize>)>,
}

fn caso() -> impl Strategy<Value = Caso> {
    (
        (
            material_chapa_aleatorio("A"),
            material_chapa_aleatorio("B"),
            material_chapa_aleatorio("C"),
        ),
        regras(),
        movel_aleatorio(),
        (0..6usize).prop_flat_map(|n| (0..n).map(chapa_aleatoria).collect::<Vec<_>>()),
        prop::collection::vec(
            (0..5usize, prop::collection::vec(0..6usize, 0..4)),
            N_FERRAGENS as usize..=N_FERRAGENS as usize,
        ),
    )
        .prop_map(|((a, b, c), regras, movel, chapas, ferragens)| Caso {
            materiais: vec![a, b, c],
            regras,
            movel,
            chapas,
            ferragens,
        })
}

/// Troca a origem da usinagem por manual.
fn tornar_manual(u: &mut Usinagem) {
    match u {
        Usinagem::Furo { origem, .. }
        | Usinagem::Rasgo { origem, .. }
        | Usinagem::Rebaixo { origem, .. }
        | Usinagem::Recorte { origem, .. } => *origem = OrigemUsinagem::Manual,
    }
}

fn montar(caso: &Caso) -> Projeto {
    let mut p = Projeto::novo("Aleatório");
    p.transacao("montar", |tx| {
        tx.inserir_com_id(
            id(AMBIENTE),
            Ambiente {
                codigo: 0,
                nome: "Cozinha".into(),
                pe_direito: 2600.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            },
        )?;
        for (n, m) in [MAT_A, MAT_B, MAT_C].into_iter().zip(&caso.materiais) {
            tx.inserir_com_id(id(n), m.clone())?;
        }
        tx.inserir_com_id(
            id(FITA_ID),
            Material {
                nome: "Fita".into(),
                codigo: "FT".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Fita {
                    largura: mm(22.0),
                    espessura: mm(1.0),
                    combina_com: None,
                },
                cor: None,
                textura: None,
                aparencia: None,
            },
        )?;
        // Itens: o da dobradiça no número DOBRADICA e os demais ao lado.
        for (i, regra) in caso.regras.iter().enumerate() {
            let n = DOBRADICA + i as u128;
            tx.inserir_com_id(id(n), item("Item", &format!("I{i}"), regra.clone()))?;
        }
        tx.inserir_com_id(id(MOVEL), caso.movel.clone())?;
        // O modelo não aceita peça gerada em móvel sem receita, nem usinagem de ferragem
        // numa chapa que a ferragem não une: o caso vira manual onde precisa.
        let livre = caso.movel.receita.is_none();
        let chapas_das_ferragens: Vec<Vec<Id<Chapa>>> = caso
            .ferragens
            .iter()
            .map(|(_, chapas)| {
                chapas
                    .iter()
                    .filter(|c| **c < caso.chapas.len())
                    .map(|c| id(CHAPA_BASE + *c as u128))
                    .collect()
            })
            .collect();
        for (i, c) in caso.chapas.iter().enumerate() {
            let esta = id(CHAPA_BASE + i as u128);
            let mut c = c.clone();
            if livre {
                c.origem = Origem::Manual;
            }
            for u in &mut c.usinagens {
                if let OrigemUsinagem::Ferragem(f) = u.origem() {
                    let une = (0..chapas_das_ferragens.len())
                        .find(|n| id::<FerragemAplicada>(FERRAGEM_BASE + *n as u128) == f)
                        .is_some_and(|n| chapas_das_ferragens[n].contains(&esta));
                    if !une {
                        tornar_manual(u);
                    }
                }
            }
            tx.inserir_com_id(esta, c)?;
        }
        for (i, ((item, _), chapas)) in caso.ferragens.iter().zip(chapas_das_ferragens).enumerate()
        {
            tx.inserir_com_id(
                id(FERRAGEM_BASE + i as u128),
                FerragemAplicada {
                    movel: id(MOVEL),
                    item: id(DOBRADICA + (*item % caso.regras.len()) as u128),
                    origem: if livre {
                        Origem::Manual
                    } else {
                        Origem::Gerada {
                            chave: ChaveFerragem::de_uma_chapa(
                                TipoFerragem::Dobradica,
                                Chave::nova(1, Papel::Porta, 0),
                                i as u16,
                            ),
                        }
                    },
                    chapas,
                    posicao: Medida::ZERO,
                    afastamento: None,
                    comprimento_nominal: None,
                    etiquetas: vec![],
                },
            )?;
        }
        Ok(())
    })
    .expect("o caso aleatório é um projeto válido");
    p
}

fn contexto_completo<'a>(previsao: &'a PrevisaoFalsa, catalogo: &'a CatalogoFalso) -> Contexto<'a> {
    Contexto::default()
        .com_previsao(previsao)
        .com_catalogo(catalogo)
}

fn catalogo_novo() -> CatalogoFalso {
    let mut c = CatalogoFalso::default();
    for nome in ["A", "B", "C", "FT"] {
        c.materiais.insert(nome.into(), 9);
    }
    for i in 0..5 {
        c.ferragens.insert(format!("I{i}"), 9);
    }
    c
}

fn objeto_existe(p: &Projeto, o: &RefObjeto) -> bool {
    match o {
        RefObjeto::Chapa(id) => p.chapas().contem(*id),
        RefObjeto::Ferragem(id) => p.ferragens().contem(*id),
        RefObjeto::Movel(id) => p.moveis().contem(*id),
    }
}

fn coerente(p: &Projeto, achados: &[Achado]) -> Result<(), TestCaseError> {
    let mut anterior = None;
    for a in achados {
        prop_assert_eq!(a.nivel, a.codigo.nivel());
        prop_assert!(!a.mensagem.is_empty());
        prop_assert!(a.objetos.iter().all(|o| objeto_existe(p, o)));
        let mut ordenados = a.objetos.clone();
        ordenados.sort();
        ordenados.dedup();
        prop_assert_eq!(&ordenados, &a.objetos);
        if a.nivel != Nivel::Aviso {
            prop_assert!(!a.aceito);
        }
        let chave = (a.movel, a.codigo, a.objetos.clone());
        if let Some(anterior) = anterior {
            prop_assert!(anterior <= chave);
        }
        anterior = Some(chave);
    }
    prop_assert_eq!(
        pode_exportar(achados),
        achados.iter().all(|a| a.nivel != Nivel::Erro)
    );
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn nunca_entra_em_panico_e_e_deterministica(caso in caso()) {
        let projeto = montar(&caso);
        let previsao = PrevisaoFalsa(Some(ChavesPrevistas::default()));
        let catalogo = catalogo_novo();
        for ctx in [Contexto::default(), contexto_completo(&previsao, &catalogo)] {
            let primeira = verificar_com(&projeto, &ctx);
            let segunda = verificar_com(&projeto.clone(), &ctx);
            prop_assert_eq!(&primeira, &segunda);
            coerente(&projeto, &primeira)?;

            // Conferir os móveis um a um dá os achados dos móveis do projeto inteiro.
            let ids: Vec<Id<Movel>> = projeto.moveis().ids().collect();
            let por_movel = verificar_moveis_com(&projeto, &ids, &ctx);
            let so_dos_moveis: Vec<&Achado> = primeira.iter().filter(|a| a.movel.is_some()).collect();
            prop_assert_eq!(por_movel.iter().collect::<Vec<_>>(), so_dos_moveis);
        }
    }

    #[test]
    fn aceitar_todos_os_avisos_zera_os_pendentes_e_nao_aceita_erro(caso in caso()) {
        let mut projeto = montar(&caso);
        let ctx = Contexto::default();
        let achados = verificar_com(&projeto, &ctx);
        let avisos: Vec<AvisoAceito> = achados.iter().filter_map(aviso_aceito_de).collect();
        prop_assert_eq!(
            avisos.len(),
            achados.iter().filter(|a| a.nivel == Nivel::Aviso).count()
        );
        projeto
            .transacao("ciente", |tx| {
                for a in avisos {
                    tx.inserir(a);
                }
                Ok(())
            })
            .expect("grava os avisos");
        let depois = verificar_com(&projeto, &ctx);
        prop_assert!(pendentes_de_ciencia(&depois).is_empty());
        prop_assert_eq!(depois.len(), achados.len());
        prop_assert_eq!(
            pode_exportar(&depois),
            achados.iter().all(|a| a.nivel != Nivel::Erro)
        );
    }
}

/// Garante que o gerador aleatório de fato exercita as verificações: sem isso a propriedade
/// "nunca entra em pânico" passaria vazia.
#[test]
fn o_gerador_exercita_a_maioria_das_verificacoes() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::{Config, TestRunner};
    use std::collections::BTreeSet;

    let mut runner = TestRunner::new(Config::default());
    let estrategia = caso();
    let previsao = PrevisaoFalsa(Some(ChavesPrevistas::default()));
    let catalogo = catalogo_novo();
    let mut vistos = BTreeSet::new();
    for _ in 0..400 {
        let caso = estrategia
            .new_tree(&mut runner)
            .expect("gera um caso")
            .current();
        let projeto = montar(&caso);
        for a in verificar_com(&projeto, &contexto_completo(&previsao, &catalogo)) {
            vistos.insert(a.codigo);
        }
    }
    eprintln!("códigos vistos: {vistos:?}");
    assert!(
        vistos.len() >= 14,
        "só {} códigos: {vistos:?}",
        vistos.len()
    );
}
