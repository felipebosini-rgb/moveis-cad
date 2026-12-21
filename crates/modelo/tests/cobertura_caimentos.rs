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

/// R2: caimentos de 30% (sul) e 50% (oeste) no mesmo canto, beiral de 600 mm. Cada água, sozinha, daria
/// no canto -180 (sul) e -300 (oeste). A região é recortada do contorno já com o beiral, e a divisa
/// (espigão) é onde as duas alturas batem. Ela chega à reta de beiral da sul em (-360, -600), onde as
/// duas dão -180. O canto (-600, -600) é da oeste, a mais inclinada, e vale -300. Assim não há degrau:
/// cada água é plana, e as duas se encontram num ponto só da divisa.
#[test]
fn r2_espigao_chega_a_reta_de_beiral_onde_as_alturas_batem() {
    let retangulo = vec![
        PontoPlanta::novo(0.0, 0.0),
        PontoPlanta::novo(8_000.0, 0.0),
        PontoPlanta::novo(8_000.0, 6_000.0),
        PontoPlanta::novo(0.0, 6_000.0),
    ];
    let mut cob = cobertura(retangulo, &[(0, 30.0), (3, 50.0)]);
    cob.beiral = 600.0;
    let regiao_sul = cob.regiao_da_agua(0).expect("região sul");
    let regiao_oeste = cob.regiao_da_agua(1).expect("região oeste");
    let encontro = PontoPlanta::novo(-360.0, -600.0);
    let tem = |r: &[PontoPlanta], p: PontoPlanta| {
        r.iter()
            .any(|q| (q.x - p.x).abs() < 1e-3 && (q.y - p.y).abs() < 1e-3)
    };
    assert!(
        tem(&regiao_sul, encontro),
        "a sul tem o ponto de encontro: {regiao_sul:?}"
    );
    assert!(
        tem(&regiao_oeste, encontro),
        "a oeste tem o ponto de encontro: {regiao_oeste:?}"
    );
    let z_sul = cob.altura_da_agua_em(0, encontro).expect("altura sul");
    let z_oeste = cob.altura_da_agua_em(1, encontro).expect("altura oeste");
    assert!(
        (z_sul + 180.0).abs() < 1e-6 && (z_oeste + 180.0).abs() < 1e-6,
        "no encontro as duas dão -180: sul {z_sul}, oeste {z_oeste}"
    );
    // O canto da esquadria é da oeste (a de 50%, que desce mais), não da sul.
    let canto = cob
        .ponto_do_beiral(0, PontoPlanta::novo(0.0, 0.0))
        .expect("canto");
    assert!(!tem(&regiao_sul, canto), "o canto não é da sul");
    assert!(tem(&regiao_oeste, canto), "o canto é da oeste");
    let z_canto = cob.altura_da_agua_em(1, canto).expect("altura do canto");
    assert!(
        (z_canto + 300.0).abs() < 1e-6,
        "canto da oeste: {z_canto} (esperado -300)"
    );
}

/// R2: em qualquer cobertura, cada ponto de cada região tem a altura do plano mais baixo entre as águas
/// (a superfície é o mínimo dos planos). Se um ponto ficasse fora do próprio plano (como a versão que
/// mexia só no canto), este teste pega. Vale com caimentos diferentes e com quatro águas.
#[test]
fn r2_todo_ponto_da_regiao_esta_no_envelope_dos_planos() {
    type Caso = (Vec<PontoPlanta>, Vec<(usize, f64)>, f64);
    let casos: Vec<Caso> = vec![
        (
            vec![
                PontoPlanta::novo(0.0, 0.0),
                PontoPlanta::novo(8_000.0, 0.0),
                PontoPlanta::novo(8_000.0, 6_000.0),
                PontoPlanta::novo(0.0, 6_000.0),
            ],
            vec![(0, 30.0), (3, 50.0)],
            600.0,
        ),
        (
            retangulo(8_000.0, 6_000.0),
            vec![(0, 20.0), (1, 45.0), (2, 30.0), (3, 60.0)],
            500.0,
        ),
    ];
    for (contorno, aguas, beiral) in casos {
        let mut cob = cobertura(contorno, &aguas);
        cob.beiral = beiral;
        // As regiões cobrem o contorno afastado sem sobrepor (a soma das áreas é a dele).
        let soma: f64 = (0..aguas.len())
            .map(|i| area_do_poligono(&cob.regiao_da_agua(i).expect("região")))
            .sum();
        let total = area_do_poligono(&cob.contorno_afastado());
        assert!(
            (soma - total).abs() < 1.0,
            "soma {soma} mm², contorno afastado {total} mm²"
        );
        for i in 0..aguas.len() {
            let regiao = cob.regiao_da_agua(i).expect("região");
            for q in &regiao {
                let minimo = (0..aguas.len())
                    .map(|j| cob.altura_da_agua_em(j, *q).expect("altura"))
                    .fold(f64::INFINITY, f64::min);
                let mine = cob.altura_da_agua_em(i, *q).expect("altura própria");
                assert!(
                    (mine - minimo).abs() < 1e-6,
                    "água {i} no ponto {q:?}: {mine} (mínimo dos planos {minimo})"
                );
            }
        }
    }
}

/// Área (mm²) de um polígono, pela fórmula de Gauss em valor absoluto.
fn area_do_poligono(p: &[PontoPlanta]) -> f64 {
    let n = p.len();
    let soma: f64 = (0..n)
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum();
    soma.abs() / 2.0
}

/// R1/R2: numa empena oblíqua (trapézio, uma água só no lado y = 0), o canto do beiral com a empena
/// fica na reta da própria empena: a interseção da reta de beiral afastada (y = -600) com a reta da
/// empena, de (10000, 0) para (8000, 6000). Esse ponto é (10200, -600). A parede não sai do telhado.
#[test]
fn r1_empena_oblqua_segue_a_reta_da_empena() {
    let trapezio = vec![
        PontoPlanta::novo(0.0, 0.0),
        PontoPlanta::novo(10_000.0, 0.0),
        PontoPlanta::novo(8_000.0, 6_000.0),
        PontoPlanta::novo(2_000.0, 6_000.0),
    ];
    let mut cob = cobertura(trapezio, &[(0, 30.0)]);
    cob.beiral = 600.0;
    let afastado = cob.contorno_afastado();
    let tem = |p: PontoPlanta| {
        afastado
            .iter()
            .any(|q| (q.x - p.x).abs() < 1e-6 && (q.y - p.y).abs() < 1e-6)
    };
    assert!(
        tem(PontoPlanta::novo(10_200.0, -600.0)),
        "canto da empena direita: {afastado:?}"
    );
    assert!(
        tem(PontoPlanta::novo(-200.0, -600.0)),
        "canto da empena esquerda: {afastado:?}"
    );
    // Os cantos sem água (de cima) ficam onde estavam.
    assert!(tem(PontoPlanta::novo(8_000.0, 6_000.0)));
    assert!(tem(PontoPlanta::novo(2_000.0, 6_000.0)));
}

/// Laje sem águas: o contorno sai `beiral` para fora de todas as arestas, com esquadria em cada canto.
/// Retângulo 8000 x 6000 com beiral 600: (-600,-600) a (8600,6600).
#[test]
fn laje_sem_aguas_tem_beiral_em_todas_as_arestas() {
    let mut cob = cobertura(retangulo(8_000.0, 6_000.0), &[]);
    cob.beiral = 600.0;
    let sem_agua = cob.contorno_sem_aguas();
    let esperado = [
        (-600.0, -600.0),
        (8_600.0, -600.0),
        (8_600.0, 6_600.0),
        (-600.0, 6_600.0),
    ];
    assert_eq!(sem_agua.len(), 4, "{sem_agua:?}");
    for (p, (x, y)) in sem_agua.iter().zip(esperado) {
        assert!(
            (p.x - x).abs() < 1e-6 && (p.y - y).abs() < 1e-6,
            "{p:?} != ({x}, {y})"
        );
    }
    // Sem beiral, é o próprio contorno, e a linha de desenho também.
    cob.beiral = 0.0;
    assert_eq!(cob.contorno_sem_aguas(), cob.contorno);
    assert_eq!(cob.contorno_de_desenho(), cob.contorno);
}

/// Laje sem águas com uma fenda de 1000 mm (mais estreita que 2 x beiral de 600): as duas paredes da fenda
/// se cruzariam depois de afastadas. A laje fica no contorno cru, sem arestas sobrepostas.
#[test]
fn laje_sem_aguas_com_fenda_estreita_fica_no_contorno_cru() {
    let u_fenda = vec![
        PontoPlanta::novo(0.0, 0.0),
        PontoPlanta::novo(2_000.0, 0.0),
        PontoPlanta::novo(2_000.0, 1_500.0),
        PontoPlanta::novo(3_000.0, 1_500.0),
        PontoPlanta::novo(3_000.0, 0.0),
        PontoPlanta::novo(5_000.0, 0.0),
        PontoPlanta::novo(5_000.0, 6_000.0),
        PontoPlanta::novo(0.0, 6_000.0),
    ];
    let mut cob = cobertura(u_fenda.clone(), &[]);
    cob.beiral = 600.0;
    assert_eq!(cob.contorno_sem_aguas(), u_fenda);
}

/// Vértice repetido (aresta de comprimento zero) não tira o beiral do canto vizinho.
#[test]
fn laje_sem_aguas_ignora_vertice_repetido() {
    let mut cob = cobertura(
        vec![
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(8_000.0, 0.0),
            PontoPlanta::novo(8_000.0, 0.0),
            PontoPlanta::novo(8_000.0, 6_000.0),
            PontoPlanta::novo(0.0, 6_000.0),
        ],
        &[],
    );
    cob.beiral = 600.0;
    let sem_agua = cob.contorno_sem_aguas();
    assert_eq!(sem_agua.len(), 4, "{sem_agua:?}");
    assert!(
        sem_agua
            .iter()
            .any(|p| (p.x + 600.0).abs() < 1e-6 && (p.y + 600.0).abs() < 1e-6)
    );
}

/// Decisão do Felipe (21/12/2026): `para_o_desenho` põe a média dos caimentos definidos nas águas A
/// DEFINIR, e o modelo não muda. Com 30, A DEFINIR, 50 e A DEFINIR, as duas que faltam saem a 40%.
#[test]
fn para_o_desenho_da_a_media_as_aguas_a_definir_e_nao_muda_o_modelo() {
    let n = 4;
    let caimentos = [Some(30.0), None, Some(50.0), None];
    let c = Cobertura {
        aguas: caimentos
            .iter()
            .enumerate()
            .map(|(i, &caimento)| Agua {
                aresta_baixa: (i, (i + 1) % n),
                caimento,
            })
            .collect(),
        ..cobertura(retangulo(10_000.0, 6_000.0), &[])
    };
    let desenho: Vec<Option<f64>> = c
        .para_o_desenho()
        .aguas
        .iter()
        .map(|a| a.caimento)
        .collect();
    assert_eq!(
        desenho,
        vec![Some(30.0), Some(40.0), Some(50.0), Some(40.0)]
    );
    let modelo: Vec<Option<f64>> = c.aguas.iter().map(|a| a.caimento).collect();
    assert_eq!(
        modelo,
        caimentos.to_vec(),
        "o modelo continua com A DEFINIR"
    );
}

/// Sem nenhum caimento definido, a cópia de desenho é igual ao modelo: as águas saem planas, como antes.
#[test]
fn para_o_desenho_sem_caimento_definido_e_igual_ao_modelo() {
    let mut c = cobertura(retangulo(10_000.0, 6_000.0), &[(0, 30.0)]);
    c.aguas[0].caimento = None;
    assert_eq!(c.para_o_desenho(), c);
}
