//! Beira curta entre duas empenas que convergem para fora. As duas empenas se cruzam antes da reta
//! de beiral e trocam de ordem na saída do contorno afastado; a conta por semiplanos (contorno cru
//! convexo) é a que vale. Também: a tolerância da beira que corta (S6) e os casos que não mudam.
//! Beiral 600 mm.

use modelo::{
    Agua, Cobertura, Fase, Id, Nivel, PontoPlanta, area_com_sinal, area_poligono, poligono_simples,
};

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
    let indices: Vec<(usize, usize)> = arestas
        .iter()
        .map(|&(a, b)| aresta_entre(&contorno, a, b))
        .collect();
    cobertura_por_indices(contorno, &indices, BEIRAL)
}

/// Cobertura com uma água (caimento 30%) em cada `aresta_baixa` dada pelos índices do contorno.
fn cobertura_por_indices(
    contorno: Vec<PontoPlanta>,
    arestas: &[(usize, usize)],
    beiral: f64,
) -> Cobertura {
    let aguas = arestas
        .iter()
        .map(|&aresta_baixa| Agua {
            aresta_baixa,
            caimento: Some(30.0),
        })
        .collect();
    Cobertura {
        nivel: Id::<Nivel>::novo(),
        contorno,
        aguas,
        beiral,
        platibanda: None,
        material: None,
        acabamento: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    }
}

/// Distância de `p` ao segmento `a`-`b`, em mm.
fn distancia_ao_segmento(p: PontoPlanta, a: PontoPlanta, b: PontoPlanta) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let c2 = dx * dx + dy * dy;
    let t = if c2 <= 0.0 {
        0.0
    } else {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / c2).clamp(0.0, 1.0)
    };
    (p.x - (a.x + t * dx)).hypot(p.y - (a.y + t * dy))
}

/// Distância de `p` ao contorno (polígono fechado) inteiro, em mm.
fn distancia_ao_contorno(p: PontoPlanta, contorno: &[PontoPlanta]) -> f64 {
    let n = contorno.len();
    (0..n)
        .map(|i| distancia_ao_segmento(p, contorno[i], contorno[(i + 1) % n]))
        .fold(f64::INFINITY, f64::min)
}

/// `p` dentro do polígono, ou a menos de 1e-6 mm da borda (regra par-ímpar).
fn dentro_ou_na_borda(p: PontoPlanta, poligono: &[PontoPlanta]) -> bool {
    if distancia_ao_contorno(p, poligono) < 1e-6 {
        return true;
    }
    let n = poligono.len();
    let mut dentro = false;
    for i in 0..n {
        let (a, b) = (poligono[i], poligono[(i + 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y) {
            dentro = !dentro;
        }
    }
    dentro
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

/// Contorno de canto muito agudo entre uma beira (aresta 0, 8 mm) e uma empena. Sem o corte no canto,
/// a conta por semiplanos deixava um espinho que ia até a caixa do recorte. Beiral 1189 mm.
const ESPINHO: [(f64, f64); 5] = [
    (4_534.0, 5_174.0),
    (4_527.0, 5_178.0),
    (4_414.0, 5_226.0),
    (3_451.0, 5_195.0),
    (-5_225.0, -911.0),
];

#[test]
fn espinho_em_canto_de_empena_agudo_sai_cortado_e_contem_o_contorno_cru() {
    let contorno = pts(&ESPINHO);
    let cob = cobertura_por_indices(contorno.clone(), &[(1, 0), (4, 3)], 1_189.0);
    let afastado = cob.contorno_afastado();
    confere_simples(&afastado);
    // Não é o contorno cru de volta: a beira afastada aparece, e o corte termina na normal do canto
    // agudo (o vértice de índice 4, a 1189 mm dele).
    let normal_do_canto = afastado
        .iter()
        .any(|q| (distancia_planta_teste(*q, contorno[4]) - 1_189.0).abs() < 1e-3);
    assert!(
        normal_do_canto,
        "sem o ponto da normal do canto: {afastado:?}"
    );
    for &p in &contorno {
        assert!(
            dentro_ou_na_borda(p, &afastado),
            "vértice cru {p:?} fora do afastado {afastado:?}"
        );
    }
    for &q in &afastado {
        let d = distancia_ao_contorno(q, &contorno);
        assert!(
            d <= 5.0 * 1_189.0,
            "vértice {q:?} a {d} mm do contorno cru: espinho {afastado:?}"
        );
    }
    assert!(area_poligono(&afastado) >= area_poligono(&contorno) - 1.0);
}

#[test]
fn hexagono_horario_sai_com_area_negativa_e_a_ordem_do_anti_horario_invertido() {
    let anti = hexagono_com_duas_aguas(false).contorno_afastado();
    let horario = hexagono_com_duas_aguas(true).contorno_afastado();
    assert!(area_com_sinal(&anti) > 0.0, "anti-horário: {anti:?}");
    assert!(area_com_sinal(&horario) < 0.0, "horário: {horario:?}");
    // Mesmo sentido do contorno cru, que é horário.
    assert!(area_com_sinal(&hexagono_com_duas_aguas(true).contorno) < 0.0);
    // Os mesmos vértices, em ordem cíclica: o anti-horário invertido, girado até o primeiro ponto.
    let mut invertido = anti.clone();
    invertido.reverse();
    let m = invertido.len();
    assert_eq!(horario.len(), m, "{horario:?} x {invertido:?}");
    let inicio = invertido
        .iter()
        .position(|p| distancia_planta_teste(*p, horario[0]) < 1e-6)
        .expect("primeiro ponto do horário no anti-horário");
    for (j, p) in horario.iter().enumerate() {
        let q = invertido[(inicio + j) % m];
        assert!(
            distancia_planta_teste(*p, q) < 1e-6,
            "posição {j}: {p:?} x {q:?}"
        );
    }
}

fn distancia_planta_teste(a: PontoPlanta, b: PontoPlanta) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}
