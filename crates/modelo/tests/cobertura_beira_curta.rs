//! Beira curta entre duas empenas que convergem para fora. As duas empenas se cruzam antes da reta
//! de beiral e trocam de ordem na saída do contorno afastado; a conta por semiplanos (contorno cru
//! convexo) é a que vale. Também: a tolerância da beira que corta (S6) e os casos que não mudam.
//! Beiral 600 mm.

use modelo::{Agua, Cobertura, Fase, Id, Nivel, PontoPlanta, area_poligono, poligono_simples};

const BEIRAL: f64 = 600.0;

/// Hexágono convexo, no sentido anti-horário. Vértices: v0 (0,0), v1 (10000,0), v2 (10000,1500),
/// v3 (5500,6000), v4 (4500,6000), v5 (0,1500). Águas: a de baixo (aresta v0-v1) e a de cima (aresta
/// v3-v4, de 1000 mm, entre as empenas v2-v3 e v4-v5).
const HEXAGONO: [(f64, f64); 6] = [
    (0.0, 0.0),
    (10_000.0, 0.0),
    (10_000.0, 1_500.0),
    (5_500.0, 6_000.0),
    (4_500.0, 6_000.0),
    (0.0, 1_500.0),
];

/// Uma aresta do contorno, pelos seus dois vértices.
type Aresta = ((f64, f64), (f64, f64));

fn pts(v: &[(f64, f64)]) -> Vec<PontoPlanta> {
    v.iter().map(|&(x, y)| PontoPlanta::novo(x, y)).collect()
}

/// Índices `(i, i + 1)` da aresta entre os vértices `a` e `b`, nos dois sentidos da lista.
fn aresta_entre(contorno: &[PontoPlanta], a: (f64, f64), b: (f64, f64)) -> (usize, usize) {
    let n = contorno.len();
    let no = |p: PontoPlanta, q: (f64, f64)| p.x == q.0 && p.y == q.1;
    (0..n)
        .find(|&i| {
            let (p, q) = (contorno[i], contorno[(i + 1) % n]);
            (no(p, a) && no(q, b)) || (no(p, b) && no(q, a))
        })
        .map(|i| (i, (i + 1) % n))
        .expect("aresta do contorno")
}

/// Cobertura de `contorno` com uma água (caimento 30%) em cada aresta de `arestas`.
fn cobertura(contorno: Vec<PontoPlanta>, arestas: &[Aresta]) -> Cobertura {
    let aguas = arestas
        .iter()
        .map(|&(a, b)| Agua {
            aresta_baixa: aresta_entre(&contorno, a, b),
            caimento: Some(30.0),
        })
        .collect();
    Cobertura {
        nivel: Id::<Nivel>::novo(),
        contorno,
        aguas,
        beiral: BEIRAL,
        platibanda: None,
        material: None,
        acabamento: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    }
}

/// Confere os pontos sem ordem: mesmo número de vértices, e cada esperado aparece no obtido.
fn confere_pontos(obtido: &[PontoPlanta], esperado: &[(f64, f64)]) {
    assert_eq!(obtido.len(), esperado.len(), "vértices: {obtido:?}");
    for &(x, y) in esperado {
        assert!(
            obtido.iter().any(|p| (p.x - x).hypot(p.y - y) < 1e-6),
            "ponto ({x}, {y}) faltando em {obtido:?}"
        );
    }
}

fn confere_simples(contorno: &[PontoPlanta]) {
    if let Err(defeito) = poligono_simples(contorno) {
        panic!("contorno afastado não é simples ({defeito:?}): {contorno:?}");
    }
}

/// Hexágono com as águas da beira de baixo e da beira curta de cima.
fn hexagono_com_duas_aguas(sentido_horario: bool) -> Cobertura {
    let mut vertices = pts(&HEXAGONO);
    if sentido_horario {
        vertices.reverse();
    }
    cobertura(
        vertices,
        &[
            ((0.0, 0.0), (10_000.0, 0.0)),
            ((5_500.0, 6_000.0), (4_500.0, 6_000.0)),
        ],
    )
}

// Conta à mão do hexágono afastado (anti-horário):
// - beira de baixo: y = -600, de x = 0 a x = 10000.
// - empena da direita: x + y = 11500 (a reta crua), que sobe de (10000, 1500) até a ponta.
// - empena da esquerda: y - x = 1500 (a reta crua), de (0, 1500) até a ponta.
// - ponta de cima: a interseção das duas empenas, (5000, 6500). Está abaixo da reta de beiral da
//   água de cima (y = 6600), então essa beira não aparece no contorno: a água de cima fica só com a
//   faixa entre y = 3000 e a ponta.
// - área: retângulo 10000 x 2100 (21e6) mais o triângulo de base 10000 em y = 1500 e altura 5000
//   (25e6): 46e6 mm².
const PONTOS_AFASTADOS: [(f64, f64); 5] = [
    (0.0, -600.0),
    (10_000.0, -600.0),
    (10_000.0, 1_500.0),
    (5_000.0, 6_500.0),
    (0.0, 1_500.0),
];

#[test]
fn beira_curta_entre_empenas_convergentes_sai_simples_com_a_ponta_na_interseccao() {
    let cob = hexagono_com_duas_aguas(false);
    // Não é S6: nenhum vértice fica do lado de fora da reta de beiral. Então a conta é a de sempre.
    assert!(!cob.beira_corta_o_contorno());
    assert!(!cob.telhado_sem_esqueleto());
    let afastado = cob.contorno_afastado();
    confere_simples(&afastado);
    confere_pontos(&afastado, &PONTOS_AFASTADOS);
    assert!((area_poligono(&afastado) - 46e6).abs() < 1.0);
}

#[test]
fn beira_curta_no_sentido_horario_sai_com_os_mesmos_pontos() {
    let cob = hexagono_com_duas_aguas(true);
    assert!(!cob.telhado_sem_esqueleto());
    let afastado = cob.contorno_afastado();
    confere_simples(&afastado);
    confere_pontos(&afastado, &PONTOS_AFASTADOS);
    assert!((area_poligono(&afastado) - 46e6).abs() < 1.0);
}

#[test]
fn beira_curta_a_soma_das_regioes_das_aguas_da_a_area_do_contorno_afastado() {
    for sentido_horario in [false, true] {
        let cob = hexagono_com_duas_aguas(sentido_horario);
        let total = area_poligono(&cob.contorno_afastado());
        let soma: f64 = (0..cob.aguas.len())
            .map(|i| area_poligono(&cob.regiao_da_agua(i).expect("região")))
            .sum();
        assert!(
            (soma - total).abs() < 1.0,
            "horário {sentido_horario}: soma {soma} x contorno {total}"
        );
        // A água de baixo fica até y = 3000 (a divisa é onde as alturas batem): 21e6 + 12,75e6.
        let baixo = area_poligono(&cob.regiao_da_agua(0).expect("região"));
        assert!((baixo - 33.75e6).abs() < 1.0, "água de baixo {baixo}");
    }
}

#[test]
fn beira_com_vertice_1e_4_mm_para_fora_nao_e_s6() {
    // Retângulo com a beira de baixo. O vértice (0, 4000) desce 1e-4 mm abaixo da reta de beiral
    // (y = 0): é arredondamento, não corte. Com a tolerância do polígono (1e-3 mm), não conta.
    let contorno = pts(&[(0.0, 0.0), (4_000.0, 0.0), (4_000.0, 4_000.0), (0.0, -1e-4)]);
    let cob = cobertura(contorno, &[((0.0, 0.0), (4_000.0, 0.0))]);
    assert!(!cob.beira_corta_o_contorno());
    assert!(!cob.telhado_sem_esqueleto());
}

#[test]
fn beira_com_vertice_1e_2_mm_para_fora_e_s6() {
    // Acima da tolerância (1e-3 mm): o mesmo vértice a 1e-2 mm para fora já corta.
    let contorno = pts(&[(0.0, 0.0), (4_000.0, 0.0), (4_000.0, 4_000.0), (0.0, -1e-2)]);
    let cob = cobertura(contorno, &[((0.0, 0.0), (4_000.0, 0.0))]);
    assert!(cob.beira_corta_o_contorno());
    assert!(cob.telhado_sem_esqueleto());
}

#[test]
fn retangulo_com_quatro_aguas_mantem_os_pontos_exatos() {
    // Retângulo 10 x 6 m com uma água em cada lado. Cada canto é a esquadria das duas beiras
    // (distância 848 mm <= 4 x beiral): (-600, -600), (10600, -600), (10600, 6600), (-600, 6600).
    let contorno = pts(&[
        (0.0, 0.0),
        (10_000.0, 0.0),
        (10_000.0, 6_000.0),
        (0.0, 6_000.0),
    ]);
    let cob = cobertura(
        contorno,
        &[
            ((0.0, 0.0), (10_000.0, 0.0)),
            ((10_000.0, 0.0), (10_000.0, 6_000.0)),
            ((10_000.0, 6_000.0), (0.0, 6_000.0)),
            ((0.0, 6_000.0), (0.0, 0.0)),
        ],
    );
    assert!(!cob.telhado_sem_esqueleto());
    let afastado = cob.contorno_afastado();
    assert_eq!(
        afastado,
        pts(&[
            (-600.0, -600.0),
            (10_600.0, -600.0),
            (10_600.0, 6_600.0),
            (-600.0, 6_600.0),
        ])
    );
}

#[test]
fn triangulo_agudo_com_chanfro_mantem_os_pontos_exatos() {
    // Triângulo (0,0), (10000,0), (0,1000), com águas nas arestas de baixo e da hipotenusa. O canto
    // agudo (10000, 0) tem esquadria a ~12 m (mais de 4 x beiral): sai um chanfro com as duas normais,
    // (10000, -600) e (10059,70; 597,02). A empena de x = 0 vai até y = 1602,99 (a reta de beiral
    // da hipotenusa cruza x = 0 ali). Contorno simples, sem fallback.
    let cob = cobertura(
        pts(&[(0.0, 0.0), (10_000.0, 0.0), (0.0, 1_000.0)]),
        &[
            ((0.0, 0.0), (10_000.0, 0.0)),
            ((10_000.0, 0.0), (0.0, 1_000.0)),
        ],
    );
    assert!(!cob.telhado_sem_esqueleto());
    let afastado = cob.contorno_afastado();
    confere_simples(&afastado);
    let esperado = [
        (0.0, -600.0),
        (10_000.0, -600.0),
        (10_059.70, 597.02),
        (0.0, 1_602.99),
    ];
    assert_eq!(afastado.len(), esperado.len(), "{afastado:?}");
    for (p, (x, y)) in afastado.iter().zip(esperado) {
        assert!(
            (p.x - x).abs() < 0.01 && (p.y - y).abs() < 0.01,
            "{p:?} x ({x}, {y})"
        );
    }
}
