//! Robustez da exibição: o que quer que o documento tenha (aninhamento profundo, blocos
//! recursivos, NaN e infinito, hachura degenerada, texto com códigos quebrados, escala enorme)
//! a montagem termina, não entra em pânico, não devolve primitiva com número não finito e o
//! `Desenho` também aguenta. Sem equivalente no Pascal (que não tinha proptest).

mod comum;

use cad2d::documento::{
    Arco, Bloco, Circulo, Documento2D, Entidade2D, Forma2D, Hachura, Insercao, Linha, LinhaPadrao,
    Polilinha, Ponto2D, Texto, TextoMultilinha, VerticePoli, Vetor3D,
};
use cad2d::exibicao::{Desenho, Exibicao, FormaPrimitiva, OpcoesExibicao};
use proptest::prelude::*;

fn opcoes() -> OpcoesExibicao {
    // Tetos baixos: o teste quer ver o corte acontecer, não esperar por ele.
    OpcoesExibicao {
        teto_de_primitivas: 20_000,
        teto_de_tracos: 2_000,
        teto_de_linhas_de_hachura: 2_000,
        ..OpcoesExibicao::default()
    }
}

fn finito(p: Ponto2D) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

/// Todas as primitivas têm só números finitos.
fn confere_finitas(x: &Exibicao) -> Result<(), TestCaseError> {
    for p in &x.primitivas {
        let ok = match &p.forma {
            FormaPrimitiva::Segmento { a, b } => finito(*a) && finito(*b),
            FormaPrimitiva::Arco {
                centro,
                raio,
                angulo_inicio,
                angulo_fim,
                ..
            } => {
                finito(*centro)
                    && raio.is_finite()
                    && angulo_inicio.is_finite()
                    && angulo_fim.is_finite()
            }
            FormaPrimitiva::Poligono { pontos, .. } => pontos.iter().all(|q| finito(*q)),
            FormaPrimitiva::Texto(t) => {
                finito(t.base)
                    && t.altura.is_finite()
                    && t.largura.is_finite()
                    && t.rotacao.is_finite()
            }
        };
        prop_assert!(ok, "primitiva com número ruim: {:?}", p.forma);
    }
    Ok(())
}

/// Monta o modelo, as folhas e o desenho; confere o que vale sempre.
fn aguenta(d: &Documento2D) -> Result<(), TestCaseError> {
    let o = opcoes();
    let x = Exibicao::montar(d, &o);
    prop_assert!(x.quantidade() <= o.teto_de_primitivas);
    confere_finitas(&x)?;
    for f in &d.folhas {
        let xf = Exibicao::montar_folha(d, f, &o);
        confere_finitas(&xf)?;
    }
    let tri = Desenho::montar(&x, 0.01);
    for s in &tri.segmentos {
        prop_assert!(finito(s.a) && finito(s.b));
    }
    for t in &tri.triangulos {
        prop_assert!(t.pontos.iter().all(|q| finito(*q)));
    }
    Ok(())
}

/// Número que quase sempre é razoável mas às vezes é um absurdo.
fn numero() -> BoxedStrategy<f64> {
    prop_oneof![
        8 => -1000.0..1000.0_f64,
        1 => Just(0.0),
        1 => Just(f64::NAN),
        1 => Just(f64::INFINITY),
        1 => Just(f64::NEG_INFINITY),
        1 => Just(1e300),
        1 => Just(1e-300),
        1 => Just(-1e300),
    ]
    .boxed()
}

fn numero_bom() -> impl Strategy<Value = f64> {
    -1000.0..1000.0_f64
}

fn vetor(n: impl Strategy<Value = f64> + Clone) -> impl Strategy<Value = Vetor3D> {
    (n.clone(), n.clone(), n).prop_map(|(x, y, z)| Vetor3D::novo(x, y, z))
}

fn texto_sujo() -> impl Strategy<Value = String> {
    proptest::collection::vec(
        prop_oneof![
            Just("\\".to_owned()),
            Just("{".to_owned()),
            Just("}".to_owned()),
            Just("\\S".to_owned()),
            Just("^".to_owned()),
            Just("/".to_owned()),
            Just("#".to_owned()),
            Just(";".to_owned()),
            Just("\\P".to_owned()),
            Just("\\U+".to_owned()),
            Just("%%".to_owned()),
            Just("%%c".to_owned()),
            Just("\\H".to_owned()),
            Just("\\f".to_owned()),
            "[ -~]{0,4}",
            Just("ÀØ°±".to_owned()),
            Just("\u{F8FC}".to_owned()),
        ],
        0..30,
    )
    .prop_map(|v| v.concat())
}

fn camada() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("0".to_owned()),
        Just("A".to_owned()),
        Just("OFF".to_owned()),
        Just("Defpoints".to_owned())
    ]
}

fn entidade_simples() -> impl Strategy<Value = Entidade2D> {
    let linha = (vetor(numero()), vetor(numero()))
        .prop_map(|(a, b)| Forma2D::Linha(Linha { inicio: a, fim: b }));
    let circulo = (vetor(numero()), numero())
        .prop_map(|(c, r)| Forma2D::Circulo(Circulo { centro: c, raio: r }));
    let arco = (vetor(numero()), numero(), numero(), numero()).prop_map(|(c, r, a, b)| {
        Forma2D::Arco(Arco {
            centro: c,
            raio: r,
            angulo_inicio: a,
            angulo_fim: b,
        })
    });
    let poli = (
        proptest::collection::vec((numero(), numero(), numero(), numero(), numero()), 0..8),
        any::<bool>(),
        numero(),
    )
        .prop_map(|(vs, fechada, larg)| {
            let mut p = Polilinha {
                fechada,
                largura_constante: larg,
                ..Polilinha::default()
            };
            for (x, y, w0, w1, bojo) in vs {
                p.vertices.push(VerticePoli {
                    x,
                    y,
                    largura_inicio: w0,
                    largura_fim: w1,
                    bojo,
                });
            }
            Forma2D::Polilinha(p)
        });
    let texto = (
        vetor(numero()),
        numero(),
        numero(),
        texto_sujo(),
        0..6_i32,
        0..4_i32,
    )
        .prop_map(|(pos, alt, rot, valor, h, v)| {
            Forma2D::Texto(Texto {
                posicao: pos,
                ponto_alinhamento: Vetor3D::novo(pos.x + 10.0, pos.y, 0.0),
                altura: alt,
                rotacao: rot,
                valor,
                alinhamento_h: h,
                alinhamento_v: v,
                ..Texto::default()
            })
        });
    let mtexto = (vetor(numero()), numero(), texto_sujo(), 1..10_i32, numero()).prop_map(
        |(pos, alt, valor, anexo, larg)| {
            Forma2D::TextoMultilinha(TextoMultilinha {
                posicao: pos,
                altura: alt,
                valor,
                anexo,
                largura_caixa: larg,
                ..TextoMultilinha::default()
            })
        },
    );
    let hachura = hachura_ruim().prop_map(Forma2D::Hachura);
    (
        prop_oneof![linha, circulo, arco, poli, texto, mtexto, hachura],
        camada(),
        prop_oneof![Just(256), Just(0), 1..255_i32],
    )
        .prop_map(|(f, cam, cor)| {
            let mut e = Entidade2D::nova(f);
            e.comuns.camada = cam;
            e.comuns.cor = cor;
            e
        })
}

fn hachura_ruim() -> impl Strategy<Value = Hachura> {
    (
        proptest::collection::vec(
            proptest::collection::vec((numero_bom(), numero_bom()), 0..6),
            0..5,
        ),
        proptest::collection::vec(
            (
                numero(),
                numero(),
                numero(),
                numero(),
                proptest::collection::vec(numero(), 0..4),
            ),
            0..3,
        ),
        any::<bool>(),
        0..3_i32,
    )
        .prop_map(|(contornos, linhas, solida, estilo)| {
            let mut h = Hachura {
                solida,
                estilo,
                ..Hachura::default()
            };
            for (k, c) in contornos.iter().enumerate() {
                let mut p = Polilinha::default();
                for (x, y) in c {
                    p.acrescentar(*x, *y, 0.0);
                }
                p.fechada = true;
                h.acrescentar_polilinha(&p, k == 0);
            }
            for (ang, bx, dx, dy, tracos) in linhas {
                h.linhas.push(LinhaPadrao {
                    angulo: ang,
                    base: Ponto2D::novo(bx, 0.0),
                    deslocamento: Ponto2D::novo(dx, dy),
                    tracos,
                });
            }
            h
        })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 96, failure_persistence: None, ..ProptestConfig::default() })]

    // Qualquer mistura de entidades com números ruins: termina, sem pânico, só números finitos.
    #[test]
    fn entidades_com_numeros_ruins(es in proptest::collection::vec(entidade_simples(), 0..12)) {
        let mut d = Documento2D::novo();
        d.garantir_camada("OFF").ligada = false;
        d.modelo = es;
        aguenta(&d)?;
    }

    // Blocos que se inserem uns aos outros, com escalas e giros qualquer: sem laço infinito.
    #[test]
    fn blocos_recursivos_e_aninhados(
        n in 1usize..12,
        liga in proptest::collection::vec((0usize..12, 0usize..12), 0..30),
        escala in prop_oneof![numero_bom(), Just(0.0), Just(1e200), Just(f64::NAN)],
        giro in numero(),
    ) {
        let mut d = Documento2D::novo();
        for k in 0..n {
            let mut b = Bloco::novo(format!("B{k}"));
            b.entidades.push(Entidade2D::nova(Forma2D::Linha(Linha {
                inicio: Vetor3D::default(),
                fim: Vetor3D::novo(1.0, 1.0, 0.0),
            })));
            for (a, c) in &liga {
                if a % n == k {
                    b.entidades.push(Entidade2D::nova(Forma2D::Insercao(Insercao {
                        nome_bloco: format!("B{}", c % n),
                        escala: Vetor3D::novo(escala, escala, 1.0),
                        rotacao: giro,
                        ..Insercao::default()
                    })));
                }
            }
            d.blocos.push(b);
        }
        d.modelo.push(Entidade2D::nova(Forma2D::Insercao(Insercao {
            nome_bloco: "B0".into(),
            ..Insercao::default()
        })));
        aguenta(&d)?;
    }

    // Cadeia funda de blocos (mais fundo que o limite de 16 níveis): corta com aviso, sem estourar
    // a pilha.
    #[test]
    fn aninhamento_profundo(fundo in 1usize..80, largura in 1usize..4) {
        let mut d = Documento2D::novo();
        for k in 0..fundo {
            let mut b = Bloco::novo(format!("N{k}"));
            b.entidades.push(Entidade2D::nova(Forma2D::Linha(Linha {
                inicio: Vetor3D::default(),
                fim: Vetor3D::novo(1.0, 0.0, 0.0),
            })));
            for _ in 0..largura {
                b.entidades.push(Entidade2D::nova(Forma2D::Insercao(Insercao {
                    nome_bloco: format!("N{}", k + 1),
                    posicao: Vetor3D::novo(1.0, 0.0, 0.0),
                    ..Insercao::default()
                })));
            }
            d.blocos.push(b);
        }
        d.blocos.push(Bloco::novo(format!("N{fundo}")));
        d.modelo.push(Entidade2D::nova(Forma2D::Insercao(Insercao {
            nome_bloco: "N0".into(),
            ..Insercao::default()
        })));
        aguenta(&d)?;
        let x = Exibicao::montar(&d, &opcoes());
        if fundo > 17 {
            prop_assert!(x.avisos.iter().any(|a| a.contains("16 níveis") || a.contains("cortada")), "{:?}", x.avisos);
        }
    }

    // Hachura degenerada (contornos de 0 a 5 pontos, linhas com espaçamento ruim) e MTEXT sujo.
    #[test]
    fn hachura_e_texto_degenerados(h in hachura_ruim(), valor in texto_sujo(), alt in numero(), larg in numero()) {
        let mut d = Documento2D::novo();
        d.modelo.push(Entidade2D::nova(Forma2D::Hachura(h)));
        d.modelo.push(Entidade2D::nova(Forma2D::TextoMultilinha(TextoMultilinha {
            valor,
            altura: alt,
            largura_caixa: larg,
            ..TextoMultilinha::default()
        })));
        aguenta(&d)?;
    }
}

// Aninhamento muito profundo com pilha pequena: a montagem não depende da pilha da thread
// principal (o CI roda também com `RUST_MIN_STACK=524288`).
#[test]
fn profundidade_maxima_cabe_na_pilha_pequena() {
    let h = std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(|| {
            let mut d = Documento2D::novo();
            for k in 0..200 {
                let mut b = Bloco::novo(format!("P{k}"));
                b.entidades
                    .push(Entidade2D::nova(Forma2D::Insercao(Insercao {
                        nome_bloco: format!("P{}", k + 1),
                        ..Insercao::default()
                    })));
                d.blocos.push(b);
            }
            d.modelo.push(Entidade2D::nova(Forma2D::Insercao(Insercao {
                nome_bloco: "P0".into(),
                ..Insercao::default()
            })));
            Exibicao::montar(&d, &OpcoesExibicao::default()).avisos
        })
        .expect("thread");
    let avisos = h.join().expect("sem pânico nem estouro de pilha");
    assert!(avisos.iter().any(|a| a.contains("16 níveis")), "{avisos:?}");
}
