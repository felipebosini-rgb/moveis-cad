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

// ---------------------------------------------------------------------------------------
// Tetos de memória e de tempo (revisão do PR 32, achado B1)
//
// Poucos vértices com bojo grande, hachura sólida, polilinha larga e 40 mil vértices não podem
// gerar centenas de MB: os tetos de pontos valem por entidade e por montagem, e o `Desenho` tem o
// seu. Estourando, a exibição simplifica (menos lados por arco, nunca abaixo de 16 por volta) ou
// corta, sempre com aviso. Os valores documentados estão em `exibicao/mod.rs`.
// ---------------------------------------------------------------------------------------

use std::time::{Duration, Instant};

use cad2d::exibicao::janelas::poligono_do_contorno_limitado;
use cad2d::exibicao::{
    LADOS_MINIMOS_POR_VOLTA, TETO_DE_CARACTERES, TETO_DE_PONTOS, TETO_DE_PONTOS_DE_TEXTO,
    TETO_DE_PONTOS_POR_ENTIDADE, TETO_DE_PRIMITIVAS, TETO_DE_SAIDA, TETO_DE_TRABALHO_DA_MONTAGEM,
    TETO_DE_TRABALHO_DE_HACHURA,
};

/// Folga larga para o tempo: o que importa é não ficar em minutos nem em laço sem fim; os casos
/// leves levam milissegundos em release.
fn limite_de_tempo(release_s: u64, debug_s: u64) -> Duration {
    Duration::from_secs(if cfg!(debug_assertions) {
        debug_s
    } else {
        release_s
    })
}

/// Polilinha fechada com `n` vértices num círculo de raio 1000, todos com o mesmo bojo.
fn roda_de_bojos(n: usize, bojo: f64) -> Polilinha {
    let mut p = Polilinha {
        fechada: true,
        ..Polilinha::default()
    };
    for k in 0..n {
        let a = std::f64::consts::TAU * k as f64 / n as f64;
        p.acrescentar(1000.0 * a.cos(), 1000.0 * a.sin(), bojo);
    }
    p
}

fn hachura_solida_de(p: &Polilinha) -> Hachura {
    let mut h = Hachura::default();
    h.definir_solida();
    h.acrescentar_polilinha(p, true);
    h
}

fn pontos_dos_poligonos(x: &Exibicao) -> usize {
    x.primitivas
        .iter()
        .map(|p| match &p.forma {
            FormaPrimitiva::Poligono { pontos, .. } => pontos.len(),
            _ => 0,
        })
        .sum()
}

fn tem_aviso(avisos: &[String], trecho: &str) -> bool {
    avisos.iter().any(|a| a.contains(trecho))
}

fn doc_com(e: Entidade2D) -> Documento2D {
    let mut d = Documento2D::novo();
    d.modelo.push(e);
    d
}

#[test]
fn tetos_padrao_sao_os_documentados() {
    // Os valores escritos na tabela de `exibicao/mod.rs`: mudar um é mudar a garantia.
    assert_eq!(TETO_DE_PRIMITIVAS, 500_000);
    assert_eq!(TETO_DE_PONTOS, 2_000_000);
    assert_eq!(TETO_DE_PONTOS_POR_ENTIDADE, 500_000);
    assert_eq!(TETO_DE_CARACTERES, 4_000_000);
    assert_eq!(TETO_DE_SAIDA, 1_000_000);
    assert_eq!(TETO_DE_PONTOS_DE_TEXTO, 200_000);
    assert_eq!(TETO_DE_TRABALHO_DE_HACHURA, 20_000_000);
    assert_eq!(TETO_DE_TRABALHO_DA_MONTAGEM, 10_000_000);
    assert_eq!(LADOS_MINIMOS_POR_VOLTA, 16);
    let o = OpcoesExibicao::default();
    assert_eq!(o.teto_de_primitivas, TETO_DE_PRIMITIVAS);
    assert_eq!(o.teto_de_pontos, TETO_DE_PONTOS);
    assert_eq!(o.teto_de_pontos_por_entidade, TETO_DE_PONTOS_POR_ENTIDADE);
    assert_eq!(o.teto_de_caracteres, TETO_DE_CARACTERES);
    assert_eq!(o.teto_de_trabalho_de_hachura, TETO_DE_TRABALHO_DE_HACHURA);
    assert_eq!(o.teto_de_trabalho_da_montagem, TETO_DE_TRABALHO_DA_MONTAGEM);
}

// Sondas s10 e s23 da revisão: 4 000 vértices com bojo 1e6 davam 14,4 milhões de pontos (230 MB)
// e 40 000 abortavam o processo (2,6 GB). Agora cada hachura fica nos pontos do teto por entidade.
#[test]
fn hachura_solida_com_bojos_enormes_tem_teto_de_pontos() {
    for (n, simplifica) in [
        (100usize, false),
        (4_000, true),
        (40_000, true),
        (400_000, true),
    ] {
        let d = doc_com(Entidade2D::nova(Forma2D::Hachura(hachura_solida_de(
            &roda_de_bojos(n, 1e6),
        ))));
        let t0 = Instant::now();
        let x = Exibicao::montar(&d, &OpcoesExibicao::default());
        let pontos = pontos_dos_poligonos(&x);
        let desenho = Desenho::montar(&x, 0.01);
        assert!(
            t0.elapsed() < limite_de_tempo(5, 60),
            "{n} vértices: {:?}",
            t0.elapsed()
        );
        assert!(
            pontos <= TETO_DE_PONTOS_POR_ENTIDADE,
            "{n} vértices: {pontos} pontos"
        );
        assert!(desenho.segmentos.len() + desenho.triangulos.len() <= TETO_DE_SAIDA);
        let aviso = tem_aviso(&x.avisos, "menos lados") || tem_aviso(&x.avisos, "cortado");
        assert_eq!(aviso, simplifica, "{n} vértices: avisos {:?}", x.avisos);
        if n == 4_000 {
            // Qualidade mínima: nenhum arco abaixo de 16 lados por volta (o bojo 1e6 é quase uma
            // volta inteira por vértice), e o teto quase todo aproveitado.
            assert!(
                (n * (LADOS_MINIMOS_POR_VOLTA - 1)..=TETO_DE_PONTOS_POR_ENTIDADE).contains(&pontos),
                "{n} vértices: {pontos} pontos"
            );
            assert!(pontos > TETO_DE_PONTOS_POR_ENTIDADE - 10 * n, "{pontos}");
            assert!(!tem_aviso(&x.avisos, "cortado"), "{:?}", x.avisos);
        }
        if n >= 40_000 {
            // O mínimo de 16 lados por volta não cabe em 500 mil pontos: corta, com aviso.
            assert!(tem_aviso(&x.avisos, "cortado"), "{n}: {:?}", x.avisos);
        }
        if !simplifica {
            // Cabe no teto: nada de qualidade perdida (3600 lados por arco).
            assert!(pontos >= n * 3_000, "{n} vértices: {pontos} pontos");
        }
    }
}

// Sonda s11: polilinha larga com bojos enormes virava uma primitiva por vértice, 7 200 pontos cada.
#[test]
fn polilinha_larga_com_bojos_enormes_tem_teto_de_pontos() {
    for n in [4_000usize, 40_000] {
        let mut p = roda_de_bojos(n, 1e6);
        p.largura_constante = 1.0;
        let d = doc_com(Entidade2D::nova(Forma2D::Polilinha(p)));
        let t0 = Instant::now();
        let x = Exibicao::montar(&d, &OpcoesExibicao::default());
        let pontos = pontos_dos_poligonos(&x);
        assert!(
            t0.elapsed() < limite_de_tempo(5, 60),
            "{n}: {:?}",
            t0.elapsed()
        );
        // Dois pontos a mais por arco além do orçamento (o fecho do anel).
        assert!(
            pontos <= TETO_DE_PONTOS_POR_ENTIDADE + 2 * n,
            "{n} vértices: {pontos} pontos"
        );
        assert!(pontos <= TETO_DE_PONTOS);
        assert!(
            tem_aviso(&x.avisos, "teto de pontos"),
            "{n}: avisos {:?}",
            x.avisos
        );
    }
}

// Polilinha fina com bojo dentro de uma inserção de escala não uniforme (o arco vira retas, uma
// peça por lado): as peças também ficam no teto.
#[test]
fn polilinha_fina_com_bojos_sob_escala_nao_uniforme_tem_teto() {
    let n = 40_000;
    let mut d = Documento2D::novo();
    let mut b = Bloco::novo("RODA");
    b.entidades
        .push(Entidade2D::nova(Forma2D::Polilinha(roda_de_bojos(n, 1e6))));
    d.blocos.push(b);
    d.modelo.push(Entidade2D::nova(Forma2D::Insercao(Insercao {
        nome_bloco: "RODA".into(),
        escala: Vetor3D::novo(1.0, 2.0, 1.0),
        ..Insercao::default()
    })));
    let t0 = Instant::now();
    let x = Exibicao::montar(&d, &OpcoesExibicao::default());
    assert!(t0.elapsed() < limite_de_tempo(5, 60), "{:?}", t0.elapsed());
    assert!(
        x.quantidade() <= TETO_DE_PONTOS_POR_ENTIDADE,
        "{} primitivas",
        x.quantidade()
    );
    assert!(x.quantidade() >= n * LADOS_MINIMOS_POR_VOLTA / 2);
    assert!(tem_aviso(&x.avisos, "teto de pontos"), "{:?}", x.avisos);
}

#[test]
fn contorno_de_janela_com_bojos_enormes_tem_teto_de_pontos() {
    let contorno = |n: usize| Entidade2D::nova(Forma2D::Polilinha(roda_de_bojos(n, 1e6)));
    // Cabe: 100 arcos de 3 600 lados.
    let (pol, reduzido, cortado) = poligono_do_contorno_limitado(&contorno(100), 0.01, 500_000);
    assert!(
        pol.len() >= 300_000 && !reduzido && !cortado,
        "{}",
        pol.len()
    );
    // Não cabe: perde lados, mas guarda o mínimo por volta.
    let (pol, reduzido, cortado) = poligono_do_contorno_limitado(&contorno(4_000), 0.01, 500_000);
    assert!(reduzido && !cortado);
    assert!(
        (4_000 * LADOS_MINIMOS_POR_VOLTA / 2..=500_000).contains(&pol.len()),
        "{}",
        pol.len()
    );
    // Nem o mínimo cabe: o contorno é descartado (a janela vira o retângulo) e diz que cortou.
    let t0 = Instant::now();
    let (pol, _, cortado) = poligono_do_contorno_limitado(&contorno(40_000), 0.01, 500_000);
    assert!(pol.is_empty() && cortado);
    assert!(t0.elapsed() < limite_de_tempo(5, 60));
}

#[test]
fn teto_de_pontos_da_montagem_vale_para_o_desenho_todo() {
    // 100 hachuras de 500 000 pontos: 50 milhões no total, mas a montagem fica nos 2 milhões.
    let mut d = Documento2D::novo();
    for _ in 0..100 {
        d.modelo
            .push(Entidade2D::nova(Forma2D::Hachura(hachura_solida_de(
                &roda_de_bojos(1_000, 1e6),
            ))));
    }
    let t0 = Instant::now();
    let x = Exibicao::montar(&d, &OpcoesExibicao::default());
    assert!(
        t0.elapsed() < limite_de_tempo(10, 120),
        "{:?}",
        t0.elapsed()
    );
    let pontos = pontos_dos_poligonos(&x);
    assert!(pontos <= TETO_DE_PONTOS, "{pontos}");
    assert!(
        pontos >= TETO_DE_PONTOS - TETO_DE_PONTOS_POR_ENTIDADE,
        "{pontos}"
    );
    assert!(
        tem_aviso(&x.avisos, "Polígono não desenhado"),
        "{:?}",
        x.avisos
    );
}

#[test]
fn arco_perde_lados_mas_guarda_o_minimo_de_qualidade() {
    // 10 vértices, cada um quase uma volta: sem teto são 36 000 pontos.
    let d = doc_com(Entidade2D::nova(Forma2D::Hachura(hachura_solida_de(
        &roda_de_bojos(10, 1e6),
    ))));
    let com_teto = |pontos: usize| {
        let o = OpcoesExibicao {
            teto_de_pontos_por_entidade: pontos,
            ..OpcoesExibicao::default()
        };
        Exibicao::montar(&d, &o)
    };
    let x = com_teto(400);
    let pontos = pontos_dos_poligonos(&x);
    assert!(
        (10 * LADOS_MINIMOS_POR_VOLTA..=400).contains(&pontos),
        "{pontos}"
    );
    assert!(tem_aviso(&x.avisos, "menos lados"), "{:?}", x.avisos);
    // Nem o mínimo (10 x 16 = 160 pontos) cabe em 100: corta, com aviso, e nunca aborta.
    let x = com_teto(100);
    assert!(pontos_dos_poligonos(&x) <= 100);
    assert!(tem_aviso(&x.avisos, "cortado"), "{:?}", x.avisos);
}

// Texto: as letras são triangularizadas uma a uma (antes, todas juntas: um texto de 29 letras dava
// 209 mil triângulos) e o `Desenho` tem teto de segmentos e triângulos.
#[test]
fn texto_normal_nao_multiplica_triangulos_pelo_numero_de_letras() {
    let d = doc_com(Entidade2D::nova(Forma2D::Texto(Texto {
        valor: "Porta de correr 2100 x 900 mm".into(),
        altura: 2.5,
        ..Texto::default()
    })));
    let x = Exibicao::montar(&d, &OpcoesExibicao::default());
    let desenho = Desenho::montar(&x, 0.01);
    assert!(
        (100..60_000).contains(&desenho.triangulos.len()),
        "{} triângulos",
        desenho.triangulos.len()
    );
}

// Sonda s18: 50 mil linhas de MTEXT davam 20 milhões de triângulos (2,8 GB).
#[test]
fn texto_enorme_tem_teto_de_segmentos_e_triangulos() {
    let d = doc_com(Entidade2D::nova(Forma2D::TextoMultilinha(
        TextoMultilinha {
            valor: "ab\\P".repeat(2_000),
            altura: 2.5,
            ..TextoMultilinha::default()
        },
    )));
    let x = Exibicao::montar(&d, &OpcoesExibicao::default());
    // Teto pequeno para o teste ser rápido em debug; o teto real (1 milhão) tem o teste de memória.
    let teto = 20_000;
    let t0 = Instant::now();
    let desenho = Desenho::montar_com_teto(&x, 0.01, teto);
    assert!(
        t0.elapsed() < limite_de_tempo(10, 120),
        "{:?}",
        t0.elapsed()
    );
    let saida = desenho.segmentos.len() + desenho.triangulos.len();
    assert!(saida <= teto, "{saida}");
    assert!(saida >= teto - 5_000, "chegou perto do teto: {saida}");
    assert!(
        tem_aviso(&desenho.avisos, "Desenho cortado"),
        "{:?}",
        desenho.avisos
    );
}

#[test]
fn texto_de_muitas_letras_tem_teto_de_pontos_por_trecho() {
    let d = doc_com(Entidade2D::nova(Forma2D::Texto(Texto {
        valor: "W".repeat(5_000),
        altura: 2.5,
        ..Texto::default()
    })));
    let x = Exibicao::montar(&d, &OpcoesExibicao::default());
    let pontos: usize = cad2d::exibicao::contornos_do_texto(
        match &x.primitivas[0].forma {
            FormaPrimitiva::Texto(t) => t,
            _ => panic!("não é texto"),
        },
        0.01,
    )
    .iter()
    .map(Vec::len)
    .sum();
    // O teto é conferido depois de cada letra: passa dele, no máximo, a letra que o estourou.
    assert!(
        (TETO_DE_PONTOS_DE_TEXTO..TETO_DE_PONTOS_DE_TEXTO + 1_000).contains(&pontos),
        "{pontos}"
    );
    let desenho = Desenho::montar(&x, 0.01);
    assert!(
        tem_aviso(&desenho.avisos, "Texto longo demais"),
        "{:?}",
        desenho.avisos
    );
}

// Um MTEXT grande num bloco inserido muitas vezes: cada cópia seria lida e guardada de novo (o
// tempo e a memória cresciam com texto x inserções). Só os 10 000 primeiros caracteres de um
// trecho são desenhados (os outros nunca foram) e a montagem tem teto de caracteres lidos.
#[test]
fn texto_grande_inserido_muitas_vezes_tem_teto_de_caracteres() {
    let mut d = Documento2D::novo();
    let mut b = Bloco::novo("T");
    b.entidades.push(Entidade2D::nova(Forma2D::TextoMultilinha(
        TextoMultilinha {
            valor: "W".repeat(50_000),
            altura: 2.5,
            ..TextoMultilinha::default()
        },
    )));
    d.blocos.push(b);
    for _ in 0..30 {
        d.modelo.push(Entidade2D::nova(Forma2D::Insercao(Insercao {
            nome_bloco: "T".into(),
            ..Insercao::default()
        })));
    }
    let o = OpcoesExibicao {
        teto_de_caracteres: 100_000,
        ..OpcoesExibicao::default()
    };
    let t0 = Instant::now();
    let x = Exibicao::montar(&d, &o);
    assert!(
        t0.elapsed() < limite_de_tempo(30, 120),
        "{:?}",
        t0.elapsed()
    );
    // Duas leituras de 50 000 cabem em 100 000; a terceira não. Cada uma desenha 10 000.
    let caracteres: Vec<usize> = x
        .primitivas
        .iter()
        .map(|p| match &p.forma {
            FormaPrimitiva::Texto(t) => t.texto.chars().count(),
            _ => 0,
        })
        .collect();
    assert_eq!(caracteres, vec![10_000, 10_000]);
    assert!(tem_aviso(&x.avisos, "10000 caracteres"), "{:?}", x.avisos);
    assert!(
        tem_aviso(&x.avisos, "Texto não desenhado"),
        "{:?}",
        x.avisos
    );
}
