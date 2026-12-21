//! Telhado com uma água sobre contorno em L (vértice reentrante em (4000, 4000)): o contorno
//! afastado pelo beiral, a região da água e as alturas. Beiral 600 mm, caimento 30%, salvo onde
//! o teste diz outra coisa.

use modelo::{Agua, Cobertura, Fase, Id, Nivel, PontoPlanta, area_poligono, poligono_simples};

const BEIRAL: f64 = 600.0;
const CAIMENTO: f64 = 30.0;

/// L no sentido anti-horário. O reentrante é o vértice (4000, 4000).
const L: [(f64, f64); 6] = [
    (0.0, 0.0),
    (10_000.0, 0.0),
    (10_000.0, 4_000.0),
    (4_000.0, 4_000.0),
    (4_000.0, 10_000.0),
    (0.0, 10_000.0),
];

/// Uma aresta do contorno, pelos seus dois vértices.
type Aresta = ((f64, f64), (f64, f64));

/// Um caso do teste de orientação: a aresta com água, a área esperada e os vértices esperados.
type Caso = (Aresta, f64, Vec<(f64, f64)>);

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

/// Cobertura de `contorno` com uma água em cada aresta de `arestas` (pares de vértices).
fn cobertura(contorno: Vec<PontoPlanta>, arestas: &[Aresta]) -> Cobertura {
    let aguas = arestas
        .iter()
        .map(|&(a, b)| Agua {
            aresta_baixa: aresta_entre(&contorno, a, b),
            caimento: Some(CAIMENTO),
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

/// Menor altura da água `indice` nos vértices da sua região.
fn menor_altura(cob: &Cobertura, indice: usize) -> (f64, PontoPlanta) {
    cob.regiao_da_agua(indice)
        .expect("região")
        .into_iter()
        .map(|p| (cob.altura_da_agua_em(indice, p).expect("altura"), p))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .expect("pontos da região")
}

// ---- 1. Água na aresta de baixo, longe do reentrante -----------------------------------------

#[test]
fn agua_na_aresta_de_baixo_afasta_so_a_base_e_as_empenas_vao_ao_beiral() {
    let cob = cobertura(pts(&L), &[((0.0, 0.0), (10_000.0, 0.0))]);
    let afastado = cob.contorno_afastado();
    confere_simples(&afastado);
    // Aresta de baixo: nenhum vértice do L fica do lado de fora da reta de beiral (S6 não vale).
    assert!(!cob.beira_corta_o_contorno());
    // Só a base desce 600 mm. As duas empenas (x = 0 e x = 10000) terminam nos cantos de baixo.
    confere_pontos(
        &afastado,
        &[
            (0.0, -600.0),
            (10_000.0, -600.0),
            (10_000.0, 4_000.0),
            (4_000.0, 4_000.0),
            (4_000.0, 10_000.0),
            (0.0, 10_000.0),
        ],
    );
    assert!(
        afastado
            .iter()
            .any(|p| (p.x - 4_000.0).abs() < 1e-9 && (p.y - 4_000.0).abs() < 1e-9),
        "o reentrante fica igual"
    );

    // Região: a L inteira mais a faixa de 10000 x 600. Conta: 64e6 + 6e6.
    let regiao = cob.regiao_da_agua(0).expect("região");
    let area = area_poligono(&regiao);
    assert!(
        (area - area_poligono(&afastado)).abs() < 1e-6 * 70e6,
        "área da região {area}"
    );
    assert!((area - 70e6).abs() < 1.0, "área da região {area}");

    // Altura: 0 na aresta original, -600 x 0,30 = -180 mm na reta de beiral (o ponto mais baixo).
    for p in &regiao {
        let h = cob.altura_da_agua_em(0, *p).expect("altura");
        assert!(h >= -BEIRAL * CAIMENTO / 100.0 - 1e-6, "{p:?}: {h}");
    }
    let (h_min, _) = menor_altura(&cob, 0);
    assert!((h_min + 180.0).abs() < 1e-6, "menor altura {h_min}");
}

// ---- 2. Água numa aresta vizinha ao reentrante -------------------------------------------------

/// Aresta (10000, 4000) -> (4000, 4000): a beira é o braço de cima. A empena do reentrante é
/// (4000, 4000) -> (4000, 10000), sem água. Regra S6: a beira corta o contorno, a coluna do L
/// (y > 4600) fica além da reta de beiral. A transação recusa essa água; a geometria abaixo é só a
/// do esqueleto, e o desenho sai plano no contorno cru (`contorno_de_desenho`).
#[test]
fn agua_no_braco_de_cima_desce_o_canto_do_reentrante_para_4600() {
    let cob = cobertura(pts(&L), &[((10_000.0, 4_000.0), (4_000.0, 4_000.0))]);
    let afastado = cob.contorno_afastado();
    confere_simples(&afastado);
    assert!(cob.beira_corta_o_contorno());
    assert_eq!(cob.contorno_de_desenho(), cob.contorno);
    confere_pontos(
        &afastado,
        &[
            (0.0, 0.0),
            (10_000.0, 0.0),
            (10_000.0, 4_600.0),
            (4_000.0, 4_600.0),
            (4_000.0, 10_000.0),
            (0.0, 10_000.0),
        ],
    );

    // Conta à mão: barra 10000 x 4600 = 46e6, mais coluna 4000 x 5400 = 21,6e6.
    let regiao = cob.regiao_da_agua(0).expect("região");
    assert!(
        (area_poligono(&regiao) - 67.6e6).abs() < 1.0,
        "área {}",
        area_poligono(&regiao)
    );

    // Regra S6: a parte do L além da reta de beiral (y = 4600) não tem altura válida, e o esqueleto
    // reto não vale aqui. A conta é só da geometria: o ponto mais baixo é (0, 10000) e (4000, 10000),
    // 5400 mm além da reta, com altura -1800 mm. O desenho usa o contorno cru.
    let (h_min, _) = menor_altura(&cob, 0);
    assert!((h_min + 1_800.0).abs() < 1e-6, "menor altura {h_min}");
    for p in [
        PontoPlanta::novo(0.0, 10_000.0),
        PontoPlanta::novo(4_000.0, 10_000.0),
    ] {
        let h = cob.altura_da_agua_em(0, p).expect("altura");
        assert!((h + 1_800.0).abs() < 1e-6, "{p:?}: {h}");
    }
}

/// Aresta (4000, 4000) -> (4000, 10000): a beira é a face da coluna. O reentrante vai para
/// (4600, 4000) e (4600, 10000). O ponto mais baixo é (10000, 0) e (10000, 4000), com -1800 mm,
/// 5400 mm além da reta de beiral (x = 4600). Regra S6: a beira corta o contorno, e a transação
/// recusa essa água (ver `s6_*` em `cobertura_beira_cortando.rs`).
#[test]
fn agua_na_face_da_coluna_desce_o_canto_do_reentrante_para_4600_em_x() {
    let cob = cobertura(pts(&L), &[((4_000.0, 4_000.0), (4_000.0, 10_000.0))]);
    let afastado = cob.contorno_afastado();
    confere_simples(&afastado);
    assert!(cob.beira_corta_o_contorno());
    assert_eq!(cob.contorno_de_desenho(), cob.contorno);
    confere_pontos(
        &afastado,
        &[
            (0.0, 0.0),
            (10_000.0, 0.0),
            (10_000.0, 4_000.0),
            (4_600.0, 4_000.0),
            (4_600.0, 10_000.0),
            (0.0, 10_000.0),
        ],
    );

    // Conta à mão: barra 10000 x 4000 = 40e6, mais coluna 4600 x 6000 = 27,6e6.
    let regiao = cob.regiao_da_agua(0).expect("região");
    assert!(
        (area_poligono(&regiao) - 67.6e6).abs() < 1.0,
        "área {}",
        area_poligono(&regiao)
    );

    // Regra S6: além da reta de beiral (x = 4600) a altura fica negativa. Só a geometria é conferida
    // aqui; o desenho sai plano no contorno cru.
    let (h_min, _) = menor_altura(&cob, 0);
    assert!((h_min + 1_800.0).abs() < 1e-6, "menor altura {h_min}");
    for p in [
        PontoPlanta::novo(10_000.0, 0.0),
        PontoPlanta::novo(10_000.0, 4_000.0),
    ] {
        let h = cob.altura_da_agua_em(0, p).expect("altura");
        assert!((h + 1_800.0).abs() < 1e-6, "{p:?}: {h}");
    }
}

// ---- 3. O mesmo L no sentido horário ----------------------------------------------------------

#[test]
fn l_no_sentido_horario_da_a_mesma_area_e_os_mesmos_pontos() {
    let horario: Vec<PontoPlanta> = pts(&L).into_iter().rev().collect();
    // (água, área esperada da região, pontos esperados do contorno afastado)
    let casos: [Caso; 3] = [
        (
            ((0.0, 0.0), (10_000.0, 0.0)),
            70e6,
            vec![
                (0.0, -600.0),
                (10_000.0, -600.0),
                (10_000.0, 4_000.0),
                (4_000.0, 4_000.0),
                (4_000.0, 10_000.0),
                (0.0, 10_000.0),
            ],
        ),
        (
            ((10_000.0, 4_000.0), (4_000.0, 4_000.0)),
            67.6e6,
            vec![
                (0.0, 0.0),
                (10_000.0, 0.0),
                (10_000.0, 4_600.0),
                (4_000.0, 4_600.0),
                (4_000.0, 10_000.0),
                (0.0, 10_000.0),
            ],
        ),
        (
            ((4_000.0, 4_000.0), (4_000.0, 10_000.0)),
            67.6e6,
            vec![
                (0.0, 0.0),
                (10_000.0, 0.0),
                (10_000.0, 4_000.0),
                (4_600.0, 4_000.0),
                (4_600.0, 10_000.0),
                (0.0, 10_000.0),
            ],
        ),
    ];
    for (aresta, area_esperada, pontos) in casos {
        let anti = cobertura(pts(&L), &[aresta]);
        let hor = cobertura(horario.clone(), &[aresta]);
        let afastado_hor = hor.contorno_afastado();
        confere_simples(&afastado_hor);
        confere_pontos(&afastado_hor, &pontos);
        // Só a aresta de baixo é aceita (S6); as outras duas cortam o contorno, nos dois sentidos.
        let corta = aresta != ((0.0, 0.0), (10_000.0, 0.0));
        assert_eq!(hor.beira_corta_o_contorno(), corta, "{aresta:?}");
        assert_eq!(anti.beira_corta_o_contorno(), corta, "{aresta:?}");
        let area_hor = area_poligono(&hor.regiao_da_agua(0).expect("região"));
        let area_anti = area_poligono(&anti.regiao_da_agua(0).expect("região"));
        assert!(
            (area_hor - area_esperada).abs() < 1.0,
            "{aresta:?}: {area_hor}"
        );
        assert!(
            (area_hor - area_anti).abs() < 1e-6,
            "{aresta:?}: {area_hor} x {area_anti}"
        );
        let (h_hor, _) = menor_altura(&hor, 0);
        let (h_anti, _) = menor_altura(&anti, 0);
        assert!(
            (h_hor - h_anti).abs() < 1e-6,
            "{aresta:?}: {h_hor} x {h_anti}"
        );
    }
}

// ---- 4. Braço curto (500 mm) com beiral 600 mm -------------------------------------------------

/// L com o braço da coluna só 500 mm acima da barra: a empena (4000, 4000) -> (4000, 4500) é mais
/// curta que o beiral. A água está na aresta de cima da barra, vizinha ao reentrante. O canto
/// deslocado cai em (4000, 4600), além do vértice (4000, 4500). O polígono continua simples.
#[test]
fn braco_curto_com_empena_menor_que_o_beiral_continua_simples() {
    let contorno = pts(&[
        (0.0, 0.0),
        (10_000.0, 0.0),
        (10_000.0, 4_000.0),
        (4_000.0, 4_000.0),
        (4_000.0, 4_500.0),
        (0.0, 4_500.0),
    ]);
    let cob = cobertura(contorno, &[((10_000.0, 4_000.0), (4_000.0, 4_000.0))]);
    let afastado = cob.contorno_afastado();
    confere_simples(&afastado);
    // S6: a coluna de 500 mm fica além da reta de beiral (y = 4600). A geometria segue conferida.
    assert!(cob.beira_corta_o_contorno());
    confere_pontos(
        &afastado,
        &[
            (0.0, 0.0),
            (10_000.0, 0.0),
            (10_000.0, 4_600.0),
            (4_000.0, 4_600.0),
            (4_000.0, 4_500.0),
            (0.0, 4_500.0),
        ],
    );
    // Conta: barra 10000 x 4500 - (faixa 6000 x 500 que sai da região) = 45e6, mais 6000 x 100.
    let area = area_poligono(&cob.regiao_da_agua(0).expect("região"));
    assert!((area - 45.6e6).abs() < 1.0, "área {area}");
    // Tudo fica até a reta de beiral (y = 4600): a menor altura é -180 mm.
    let (h_min, _) = menor_altura(&cob, 0);
    assert!((h_min + 180.0).abs() < 1e-6, "menor altura {h_min}");
}

/// Variante: o braço curto é a própria aresta com água (4000, 4000) -> (4000, 4500), e a empena
/// vizinha é a barra, longa. O canto de (4000, 4500) desce até (4600, 4500), além da empena do
/// topo. O polígono também continua simples.
#[test]
fn agua_no_braco_curto_de_500_continua_simples() {
    let contorno = pts(&[
        (0.0, 0.0),
        (10_000.0, 0.0),
        (10_000.0, 4_000.0),
        (4_000.0, 4_000.0),
        (4_000.0, 4_500.0),
        (0.0, 4_500.0),
    ]);
    let cob = cobertura(contorno, &[((4_000.0, 4_000.0), (4_000.0, 4_500.0))]);
    let afastado = cob.contorno_afastado();
    confere_simples(&afastado);
    // S6: a beira do braco curto corta o contorno (a barra fica do lado de fora da reta).
    assert!(cob.beira_corta_o_contorno());
    confere_pontos(
        &afastado,
        &[
            (0.0, 0.0),
            (10_000.0, 0.0),
            (10_000.0, 4_000.0),
            (4_600.0, 4_000.0),
            (4_600.0, 4_500.0),
            (0.0, 4_500.0),
        ],
    );
    // Conta: barra 10000 x 4000 = 40e6, mais 4600 x 500 = 2,3e6.
    let area = area_poligono(&cob.regiao_da_agua(0).expect("região"));
    assert!((area - 42.3e6).abs() < 1.0, "área {area}");
}

/// Defeito achado pela sonda: a empena curta (4000, 4000) -> (4000, 4500) é menor que o beiral, e a
/// aresta seguinte, inclinada, (4000, 4500) -> (5000, 5000) cruza a reta de beiral (y = 4600). Antes
/// da correção, `contorno_afastado` saía com arestas se tocando. Agora volta ao contorno cru.
#[test]
fn empena_menor_que_o_beiral_com_aresta_seguinte_inclinada_volta_ao_contorno_cru() {
    let contorno = pts(&[
        (0.0, 0.0),
        (10_000.0, 0.0),
        (10_000.0, 4_000.0),
        (4_000.0, 4_000.0),
        (4_000.0, 4_500.0),
        (5_000.0, 5_000.0),
        (0.0, 5_000.0),
    ]);
    assert!(poligono_simples(&contorno).is_ok(), "entrada simples");
    let cob = cobertura(
        contorno.clone(),
        &[((10_000.0, 4_000.0), (4_000.0, 4_000.0))],
    );
    let afastado = cob.contorno_afastado();
    confere_simples(&afastado);
    assert_eq!(afastado, contorno);
    // S6: a beira corta o contorno, e o desenho é o contorno cru.
    assert!(cob.beira_corta_o_contorno());
    assert_eq!(cob.contorno_de_desenho(), contorno);
    // A região volta a ser a do contorno cru: a água fica até y = 4000, sem o beiral.
    let area = area_poligono(&cob.regiao_da_agua(0).expect("região"));
    assert!((area - area_poligono(&contorno)).abs() < 1.0, "área {area}");
}

// ---- 5. Confere as alturas da região contra a fórmula da reta, ponto a ponto -----------------

/// Para cada ponto de uma grade dentro da região da água, a altura é caimento x distância à reta
/// de beiral (a da aresta original, sem o beiral). Calculado de novo, sem o modelo. Usa a aresta de
/// baixo, que é um caso aceito (a beira não corta o contorno).
#[test]
fn alturas_da_regiao_batem_com_a_distancia_a_aresta_de_beiral() {
    let cob = cobertura(pts(&L), &[((0.0, 0.0), (10_000.0, 0.0))]);
    assert!(!cob.beira_corta_o_contorno());
    let regiao = cob.regiao_da_agua(0).expect("região");
    let mut conferidos = 0;
    for ix in -5..=25 {
        for iy in -5..=25 {
            let q = PontoPlanta::novo(f64::from(ix) * 500.0, f64::from(iy) * 500.0);
            if !modelo::ponto_no_poligono(q, &regiao) {
                continue;
            }
            // Aresta (0, 0) -> (10000, 0), normal para dentro: (0, 1).
            let esperado = q.y * CAIMENTO / 100.0;
            let h = cob.altura_da_agua_em(0, q).expect("altura");
            assert!((h - esperado).abs() < 1e-6, "{q:?}: {h} x {esperado}");
            conferidos += 1;
        }
    }
    assert!(conferidos > 100, "amostra pequena demais: {conferidos}");
}
