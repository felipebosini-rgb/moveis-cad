//! S5 (revisão 2 do PR 130): águas de caimentos diferentes num contorno convexo se encontram. A divisa
//! entre duas águas é onde as duas têm a mesma altura (caimento x distância da própria aresta), não
//! onde as distâncias são iguais.

use modelo::{Agua, Cobertura, Fase, Id, Nivel, PontoPlanta, ponto_no_poligono};

fn retangulo(largura: f64, profundidade: f64) -> Vec<PontoPlanta> {
    vec![
        PontoPlanta::novo(0.0, 0.0),
        PontoPlanta::novo(largura, 0.0),
        PontoPlanta::novo(largura, profundidade),
        PontoPlanta::novo(0.0, profundidade),
    ]
}

/// Cobertura com as águas nas arestas `indices`, cada uma com o seu caimento.
fn cobertura(contorno: Vec<PontoPlanta>, aguas: &[(usize, f64)]) -> Cobertura {
    let n = contorno.len();
    Cobertura {
        nivel: Id::<Nivel>::novo(),
        contorno,
        aguas: aguas
            .iter()
            .map(|&(i, c)| Agua {
                aresta_baixa: (i, (i + 1) % n),
                caimento: Some(c),
            })
            .collect(),
        beiral: 0.0,
        platibanda: None,
        material: None,
        acabamento: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    }
}

/// Duas águas em faces opostas de um retângulo de 10 x 6 m, a 30% e a 60%: a divisa fica em y = 4 m
/// (0,3 x 4000 = 0,6 x 2000 = 1200 mm), e as duas chegam à mesma cumeeira de 1200 mm. Antes, a
/// divisa era em y = 3 m e uma água subia 900 mm enquanto a outra subia 1800 mm.
#[test]
fn s5_aguas_de_30_e_60_se_encontram_na_mesma_cumeeira() {
    let c = cobertura(retangulo(10_000.0, 6_000.0), &[(0, 30.0), (2, 60.0)]);
    let h0 = c.altura_da_agua(0).expect("altura 0");
    let h1 = c.altura_da_agua(1).expect("altura 1");
    assert!((h0 - 1_200.0).abs() < 1e-6, "água a 30%: {h0}");
    assert!((h1 - 1_200.0).abs() < 1e-6, "água a 60%: {h1}");
    // Na divisa (y = 4000) as duas águas dão a mesma altura.
    let divisa = PontoPlanta::novo(5_000.0, 4_000.0);
    let a = c
        .altura_da_agua_em(0, divisa)
        .expect("h da água 0 na divisa");
    let b = c
        .altura_da_agua_em(1, divisa)
        .expect("h da água 1 na divisa");
    assert!((a - b).abs() < 1e-6, "na divisa: {a} x {b}");
    // A região da água a 30% vai até a divisa, e não até a metade.
    let ymax = c
        .regiao_da_agua(0)
        .expect("região")
        .iter()
        .map(|p| p.y)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(
        (ymax - 4_000.0).abs() < 1e-6,
        "região da água a 30% vai até y = {ymax}"
    );
}

/// Quatro águas de caimentos diferentes (30, 60, 45 e 20%) num retângulo: em cada ponto da planta, a
/// altura do telhado é a menor das alturas das águas (o telhado é o envelope de baixo dos planos).
/// Conferido por força bruta, com uma fórmula de distância independente do modelo.
#[test]
fn s5_quatro_aguas_de_caimentos_diferentes_seguem_o_envelope_de_baixo() {
    let contorno = retangulo(12_000.0, 8_000.0);
    let caimentos = [30.0, 60.0, 45.0, 20.0];
    let c = cobertura(
        contorno.clone(),
        &[
            (0, caimentos[0]),
            (1, caimentos[1]),
            (2, caimentos[2]),
            (3, caimentos[3]),
        ],
    );
    let mut conferidos = 0;
    for ix in 1..24 {
        for iy in 1..16 {
            let q = PontoPlanta::novo(f64::from(ix) * 500.0, f64::from(iy) * 500.0);
            // Altura de cada plano em q: caimento vezes a distância à reta da aresta (para dentro).
            let alturas: Vec<f64> = (0..4)
                .map(|k| {
                    let a = contorno[k];
                    let b = contorno[(k + 1) % 4];
                    let (dx, dy) = (b.x - a.x, b.y - a.y);
                    let comp = dx.hypot(dy);
                    let dist = (-dy * (q.x - a.x) + dx * (q.y - a.y)) / comp;
                    dist * caimentos[k] / 100.0
                })
                .collect();
            let menor = alturas.iter().copied().fold(f64::INFINITY, f64::min);
            // Pelo menos uma região que contém q dá essa altura (na divisa, mais de uma contém q).
            let donos: Vec<usize> = (0..4)
                .filter(|&i| ponto_no_poligono(q, &c.regiao_da_agua(i).expect("região")))
                .collect();
            assert!(!donos.is_empty(), "{q:?} não está em nenhuma região");
            let confere = donos.iter().any(|&i| {
                let h = c.altura_da_agua_em(i, q).expect("altura");
                (h - menor).abs() < 1e-6
            });
            assert!(
                confere,
                "{q:?}: alturas dos planos {alturas:?}, donos {donos:?}"
            );
            conferidos += 1;
        }
    }
    assert!(conferidos > 300, "amostra pequena: {conferidos}");
}

/// R2: com caimentos de 30% e 50% no mesmo canto, o canto do beiral tem o mesmo (x, y) nas duas águas e
/// agora também a mesma altura. Cada água daria um valor (sul: -180; oeste: -300), e a altura compartilhada
/// é a média deles, -240. Assim não sobra degrau ao longo do espigão. Fora do canto, cada água segue a
/// própria altura (o teste de cima já confere isso).
#[test]
fn r2_canto_com_caimentos_de_30_e_50_tem_mesmo_xy_e_mesma_altura() {
    // Retângulo 8000 x 6000, beiral 600. Água sul (aresta 0) a 30%, água oeste (aresta 3) a 50%.
    let retangulo = vec![
        PontoPlanta::novo(0.0, 0.0),
        PontoPlanta::novo(8_000.0, 0.0),
        PontoPlanta::novo(8_000.0, 6_000.0),
        PontoPlanta::novo(0.0, 6_000.0),
    ];
    let mut cob = cobertura(retangulo, &[(0, 30.0), (3, 50.0)]);
    cob.beiral = 600.0;
    let canto = PontoPlanta::novo(0.0, 0.0);
    let no_sul = cob.ponto_do_beiral(0, canto).expect("canto da água sul");
    let no_oeste = cob.ponto_do_beiral(1, canto).expect("canto da água oeste");
    // Índices: a água 0 é a da aresta 0 (sul) e a água 1 é a da aresta 3 (oeste).
    assert!(
        (no_sul.x - no_oeste.x).abs() < 1e-6 && (no_sul.y - no_oeste.y).abs() < 1e-6,
        "o canto da planta é o mesmo nas duas águas: ({}, {}) e ({}, {})",
        no_sul.x,
        no_sul.y,
        no_oeste.x,
        no_oeste.y
    );
    // Cada água, sozinha, daria -180 (sul) e -300 (oeste). O modelo dá a mesma altura para as duas.
    let z_sul = cob.altura_do_beiral(0, canto).expect("altura sul");
    let z_oeste = cob.altura_do_beiral(1, canto).expect("altura oeste");
    assert!(
        (z_sul + 240.0).abs() < 1e-6 && (z_oeste + 240.0).abs() < 1e-6,
        "z do canto: sul {z_sul}, oeste {z_oeste} (esperado -240 nas duas)"
    );
}

/// R2: a altura do canto é a mesma se quem pergunta é a água sul ou a oeste (a média não tem lado), e
/// um ponto do beiral fora do canto segue a própria água: -600 x 30% = -180 na sul.
#[test]
fn r2_altura_do_canto_nao_depende_de_qual_agua_pergunta_e_fora_dele_segue_a_agua() {
    let retangulo = vec![
        PontoPlanta::novo(0.0, 0.0),
        PontoPlanta::novo(8_000.0, 0.0),
        PontoPlanta::novo(8_000.0, 6_000.0),
        PontoPlanta::novo(0.0, 6_000.0),
    ];
    let mut cob = cobertura(retangulo, &[(0, 30.0), (3, 50.0)]);
    cob.beiral = 600.0;
    let canto = PontoPlanta::novo(0.0, 0.0);
    let meio_do_beiral_sul = PontoPlanta::novo(4_000.0, 0.0);
    let z_sul_no_canto = cob.altura_do_beiral(0, canto).expect("canto pela sul");
    let z_oeste_no_canto = cob.altura_do_beiral(1, canto).expect("canto pela oeste");
    assert!((z_sul_no_canto - z_oeste_no_canto).abs() < 1e-6);
    let z_meio = cob
        .altura_do_beiral(0, meio_do_beiral_sul)
        .expect("meio do beiral sul");
    assert!(
        (z_meio + 180.0).abs() < 1e-6,
        "meio do beiral sul: {z_meio} (esperado -180)"
    );
}
