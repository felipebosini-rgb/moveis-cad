//! A4 (PR 4): cobertura de 4 águas tem uma só cumeeira, e as regiões das águas dividem a planta.

use modelo::{Agua, Cobertura, Fase, Id, Nivel, PontoPlanta, area_poligono};

fn retangulo(largura: f64, profundidade: f64) -> Vec<PontoPlanta> {
    vec![
        PontoPlanta::novo(0.0, 0.0),
        PontoPlanta::novo(largura, 0.0),
        PontoPlanta::novo(largura, profundidade),
        PontoPlanta::novo(0.0, profundidade),
    ]
}

fn cobertura(contorno: Vec<PontoPlanta>, aguas: Vec<Agua>) -> Cobertura {
    Cobertura {
        nivel: Id::<Nivel>::novo(),
        contorno,
        aguas,
        beiral: 0.0,
        platibanda: None,
        material: None,
        acabamento: String::new(),
        fase: Fase::Existente,
        etiquetas: vec![],
    }
}

fn quatro_aguas_a_30(contorno: Vec<PontoPlanta>) -> Cobertura {
    let aguas = (0..4)
        .map(|i| Agua {
            aresta_baixa: (i, (i + 1) % 4),
            caimento: Some(30.0),
        })
        .collect();
    cobertura(contorno, aguas)
}

/// Retângulo 10 x 6 m, 4 águas a 30%: as duas de testa não sobem mais que as laterais. A cumeeira
/// é uma só, a 3 m das beiras longas, e fica a 900 mm.
#[test]
fn a4_quatro_aguas_tem_uma_so_cumeeira_de_900_mm() {
    let cob = quatro_aguas_a_30(retangulo(10_000.0, 6_000.0));
    let alturas: Vec<f64> = (0..4).map(|i| cob.altura_da_agua(i).unwrap()).collect();
    for (i, h) in alturas.iter().enumerate() {
        assert!(
            (h - 900.0).abs() < 1e-6,
            "água {i}: altura {h} (esperado 900)"
        );
    }
    assert!((cob.altura_cumeeira() - 900.0).abs() < 1e-6);
}

/// Hip de 4 águas: a região de cada água é um polígono, e as quatro regiões dividem a planta
/// sem sobrepor nem deixar vão (a soma das áreas é a área do contorno).
#[test]
fn a4_regioes_das_quatro_aguas_dividem_a_planta() {
    let contorno = retangulo(10_000.0, 6_000.0);
    let total = area_poligono(&contorno);
    let cob = quatro_aguas_a_30(contorno);
    let soma: f64 = (0..4)
        .map(|i| area_poligono(&cob.regiao_da_agua(i).expect("região da água")))
        .sum();
    assert!(
        (soma - total).abs() < 1.0,
        "as regiões somam {soma} mm2 e o contorno tem {total} mm2"
    );
}

/// Telhado de 4 águas num quadrado: a cumeeira é um ponto, e vale o mesmo caimento vezes metade do
/// lado.
#[test]
fn a4_quadrado_com_quatro_aguas_tem_cumeeira_no_centro() {
    let cob = quatro_aguas_a_30(retangulo(6_000.0, 6_000.0));
    assert!((cob.altura_cumeeira() - 900.0).abs() < 1e-6);
}

/// Duas águas opostas (empena): a cumeeira fica na metade do vão, como antes.
#[test]
fn a4_duas_aguas_opostas_mantem_a_cumeeira_no_meio_do_vao() {
    let cob = cobertura(
        retangulo(10_000.0, 6_000.0),
        vec![
            Agua {
                aresta_baixa: (0, 1),
                caimento: Some(30.0),
            },
            Agua {
                aresta_baixa: (2, 3),
                caimento: Some(30.0),
            },
        ],
    );
    assert!((cob.altura_cumeeira() - 900.0).abs() < 1e-6);
}

/// R1 (revisão do PR 130): o sentido em que o contorno foi desenhado não muda a cobertura. Um
/// contorno horário (o mesmo retângulo ao contrário) tem de dar as mesmas alturas e as mesmas
/// regiões que o anti-horário, com 2, 3 e 4 águas.
#[test]
fn r1_contorno_horario_da_as_mesmas_alturas_que_o_anti_horario() {
    let anti = retangulo(10_000.0, 6_000.0);
    let mut horario = anti.clone();
    horario.reverse();
    // (águas, altura esperada): 4 águas, 3 águas (a de testa incluída) e 2 águas opostas.
    let casos: [(Vec<usize>, f64); 3] = [
        (vec![0, 1, 2, 3], 900.0),
        (vec![0, 1, 2], 900.0),
        (vec![0, 2], 900.0),
    ];
    for (arestas, esperado) in casos {
        let aguas = || {
            arestas
                .iter()
                .map(|&i| Agua {
                    aresta_baixa: (i, (i + 1) % 4),
                    caimento: Some(30.0),
                })
                .collect::<Vec<_>>()
        };
        let c_anti = cobertura(anti.clone(), aguas());
        let c_hor = cobertura(horario.clone(), aguas());
        for i in 0..arestas.len() {
            let h_anti = c_anti.altura_da_agua(i).unwrap();
            let h_hor = c_hor.altura_da_agua(i).unwrap();
            assert!(
                (h_anti - esperado).abs() < 1e-6 && (h_hor - esperado).abs() < 1e-6,
                "{} águas, água {i}: anti-horário {h_anti}, horário {h_hor} (esperado {esperado})",
                arestas.len()
            );
            let area_hor = area_poligono(&c_hor.regiao_da_agua(i).unwrap());
            let area_anti = area_poligono(&c_anti.regiao_da_agua(i).unwrap());
            assert!(
                (area_hor - area_anti).abs() < 1.0,
                "{} águas, água {i}: região horária {area_hor} mm2 x anti-horária {area_anti} mm2",
                arestas.len()
            );
        }
        assert!((c_hor.altura_cumeeira() - c_anti.altura_cumeeira()).abs() < 1e-6);
    }
}

/// I5: o beiral dos cantos vai para a esquadria. As águas vizinhas recebem o mesmo ponto (600 mm
/// para fora nos dois eixos), e um ponto no meio da aresta só desce pela normal da própria água.
#[test]
fn i5_canto_do_beiral_vai_para_a_esquadria_e_meio_da_aresta_so_pela_normal() {
    let mut cob = quatro_aguas_a_30(retangulo(8_000.0, 6_000.0));
    cob.beiral = 600.0;
    // Águas 0 (aresta sul, y = 0) e 3 (aresta oeste, x = 0) dividem o canto (0, 0).
    let do_sul = cob
        .ponto_do_beiral(0, PontoPlanta::novo(0.0, 0.0))
        .expect("sul");
    let do_oeste = cob
        .ponto_do_beiral(3, PontoPlanta::novo(0.0, 0.0))
        .expect("oeste");
    for p in [do_sul, do_oeste] {
        assert!(
            (p.x + 600.0).abs() < 1e-6 && (p.y + 600.0).abs() < 1e-6,
            "canto em ({}, {})",
            p.x,
            p.y
        );
    }
    // Meio da aresta sul: só desce pela normal, (4000, -600), sem andar em x.
    let meio = cob
        .ponto_do_beiral(0, PontoPlanta::novo(4_000.0, 0.0))
        .expect("meio");
    assert!(
        (meio.x - 4_000.0).abs() < 1e-6 && (meio.y + 600.0).abs() < 1e-6,
        "meio em ({}, {})",
        meio.x,
        meio.y
    );
    // Ponto fora da aresta de beiral: não muda.
    let fora = cob
        .ponto_do_beiral(0, PontoPlanta::novo(4_000.0, 3_000.0))
        .expect("fora");
    assert!((fora.x - 4_000.0).abs() < 1e-9 && (fora.y - 3_000.0).abs() < 1e-9);
}

/// I5: canto agudo, com esquadria mais de 4 x beiral para fora, cai na normal da própria água.
#[test]
fn i5_canto_agudo_com_esquadria_longa_cai_na_normal() {
    // Triângulo de canto agudo em (0, 0): a esquadria fica a mais de 4 x beiral do canto.
    let contorno = vec![
        PontoPlanta::novo(0.0, 0.0),
        PontoPlanta::novo(10_000.0, 0.0),
        PontoPlanta::novo(10_000.0, 300.0),
    ];
    let aguas = vec![
        Agua {
            aresta_baixa: (0, 1),
            caimento: Some(30.0),
        },
        Agua {
            aresta_baixa: (2, 0),
            caimento: Some(30.0),
        },
    ];
    let mut cob = cobertura(contorno, aguas);
    cob.beiral = 600.0;
    let p = cob
        .ponto_do_beiral(0, PontoPlanta::novo(0.0, 0.0))
        .expect("canto");
    assert!(
        p.x.abs() < 1e-6 && (p.y + 600.0).abs() < 1e-6,
        "canto agudo em ({}, {})",
        p.x,
        p.y
    );
}

/// R1 (revisão do PR 144): empena sem água vizinha no canto não vai para a esquadria. Com uma água só,
/// na aresta sul (y = 0), os cantos dela caem na normal: (0, -600) e (8000, -600). A borda lateral
/// (x = 0 e x = 8000) continua reta, e as outras arestas não se movem.
#[test]
fn r1_uma_agua_com_empena_no_canto_cai_na_normal_e_nao_na_esquadria() {
    let mut cob = cobertura(
        retangulo(8_000.0, 6_000.0),
        vec![Agua {
            aresta_baixa: (0, 1),
            caimento: Some(30.0),
        }],
    );
    cob.beiral = 600.0;
    for (x, y, x_esperado, y_esperado) in [(0.0, 0.0, 0.0, -600.0), (8_000.0, 0.0, 8_000.0, -600.0)]
    {
        let p = cob
            .ponto_do_beiral(0, PontoPlanta::novo(x, y))
            .expect("canto da água");
        assert!(
            (p.x - x_esperado).abs() < 1e-6 && (p.y - y_esperado).abs() < 1e-6,
            "canto ({x}, {y}) foi para ({}, {}) (esperado ({x_esperado}, {y_esperado}))",
            p.x,
            p.y
        );
    }
}

/// R1: duas águas (arestas sul e norte, empenas a leste e a oeste): nenhum canto de empena vai para a
/// esquadria. Os pontos da empena seguem em x = 0 e x = 8000, e o beiral fica em (0, -600) e
/// (8000, -600) no sul, e em (0, 6600) e (8000, 6600) no norte.
#[test]
fn r1_duas_aguas_com_empenas_nao_movem_os_cantos_para_a_esquadria() {
    let mut cob = cobertura(
        retangulo(8_000.0, 6_000.0),
        vec![
            Agua {
                aresta_baixa: (0, 1),
                caimento: Some(30.0),
            },
            Agua {
                aresta_baixa: (2, 3),
                caimento: Some(30.0),
            },
        ],
    );
    cob.beiral = 600.0;
    let casos = [
        (0, 0.0, 0.0, 0.0, -600.0),
        (0, 8_000.0, 0.0, 8_000.0, -600.0),
        (1, 8_000.0, 6_000.0, 8_000.0, 6_600.0),
        (1, 0.0, 6_000.0, 0.0, 6_600.0),
    ];
    for (agua, x, y, x_esperado, y_esperado) in casos {
        let p = cob
            .ponto_do_beiral(agua, PontoPlanta::novo(x, y))
            .expect("canto da água");
        assert!(
            (p.x - x_esperado).abs() < 1e-6 && (p.y - y_esperado).abs() < 1e-6,
            "água {agua}, canto ({x}, {y}) foi para ({}, {}) (esperado ({x_esperado}, {y_esperado}))",
            p.x,
            p.y
        );
    }
}
