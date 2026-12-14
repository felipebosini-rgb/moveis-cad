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
