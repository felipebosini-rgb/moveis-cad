//! Provas do próprio simulador de remoção (`comum::simulador`), antes de ele julgar a trajetória:
//! passada reta, ar, rampa, arco nos dois sentidos e círculo inteiro.

mod comum;

use comum::simulador::Grade;
use fabricacao::trajetoria::Movimento;

fn mm(v: f64) -> i64 {
    (v * 1000.0).round() as i64
}

/// Chapa de 200 x 200 mm, célula de 0,5 mm.
fn grade() -> Grade {
    Grade::nova(mm(200.0), mm(200.0), mm(0.5))
}

/// Distância de um ponto ao segmento `a`..`b`, em micrômetros (contas em f64, só para a prova).
fn distancia_ao_segmento(p: (i64, i64), a: (i64, i64), b: (i64, i64)) -> f64 {
    let (px, py) = (p.0 as f64, p.1 as f64);
    let (ax, ay) = (a.0 as f64, a.1 as f64);
    let (bx, by) = (b.0 as f64, b.1 as f64);
    let (dx, dy) = (bx - ax, by - ay);
    let t = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (px - (ax + t * dx)).hypot(py - (ay + t * dy))
}

#[test]
fn passada_reta_remove_so_a_faixa_da_fresa() {
    let mut g = grade();
    let (a, b) = ((mm(50.0), mm(20.0)), (mm(50.0), mm(180.0)));
    let raio = mm(3.0) as f64;
    g.executar(
        &[
            Movimento::Rapido {
                x: a.0,
                y: a.1,
                z: mm(10.0),
            },
            Movimento::Corte {
                x: a.0,
                y: a.1,
                z: mm(-18.0),
                avanco: 3_000,
            },
            Movimento::Corte {
                x: b.0,
                y: b.1,
                z: mm(-18.0),
                avanco: 6_000,
            },
        ],
        mm(6.0),
    );
    // Tudo cortado fica a menos de um raio do caminho; tudo a menos de 2,5 mm dele sai a -18.
    let fora =
        g.cortes_fora_do_permitido(|x, y| distancia_ao_segmento((x, y), a, b) <= raio + 250.0);
    assert!(fora.is_empty(), "cortou fora da fresa: {fora:?}");
    let falta = g.faltou(
        |x, y| distancia_ao_segmento((x, y), a, b) <= 2_500.0,
        mm(-18.0),
        mm(0.5),
    );
    assert!(falta.is_empty(), "faltou material: {falta:?}");
    assert!(g.abaixo_de(mm(-18.0) - 1).is_empty(), "passou do fundo");
    // Lado de fora da faixa intacto.
    assert_eq!(g.fundo_em(mm(40.0), mm(100.0)), 0);
    assert_eq!(g.fundo_em(mm(60.0), mm(100.0)), 0);
}

#[test]
fn movimento_rapido_no_ar_nao_corta_nada() {
    let mut g = grade();
    g.executar(
        &[
            Movimento::Rapido {
                x: mm(10.0),
                y: mm(10.0),
                z: mm(10.0),
            },
            Movimento::Rapido {
                x: mm(190.0),
                y: mm(190.0),
                z: mm(10.0),
            },
        ],
        mm(6.0),
    );
    assert_eq!(g.area_cortada_mm2(), 0.0);
}

#[test]
fn rampa_aprofunda_ao_longo_do_caminho() {
    let mut g = grade();
    g.executar(
        &[
            Movimento::Rapido {
                x: mm(20.0),
                y: mm(100.0),
                z: mm(0.0),
            },
            Movimento::Corte {
                x: mm(180.0),
                y: mm(100.0),
                z: mm(-18.0),
                avanco: 3_000,
            },
        ],
        mm(6.0),
    );
    // A fresa (raio 3) corta à frente do centro: a célula em x recebe o z do centro em x + 3.
    // Com a rampa de 20 a 180 mm, de 0 a -18 mm, isso dá -18 * (x + 3 - 20) / 160.
    for x in [60.0, 100.0, 140.0] {
        let esperado = -18.0 * (x + 3.0 - 20.0) / 160.0;
        let obtido = g.fundo_em(mm(x), mm(100.0)) as f64 / 1_000.0;
        assert!(
            (obtido - esperado).abs() < 0.6,
            "x = {x}: esperado {esperado:.2}, obtido {obtido:.2}"
        );
    }
    assert!(g.fundo_em(mm(170.0), mm(100.0)) < g.fundo_em(mm(70.0), mm(100.0)));
    assert_eq!(g.fundo_em(mm(10.0), mm(100.0)), 0);
}

#[test]
fn arco_horario_passa_pelo_lado_de_baixo() {
    // De (10, 0) a (-10, 0) em volta da origem. Horário visto de cima: passa por (0, -10).
    let mut g = grade();
    let c = (mm(100.0), mm(100.0));
    g.executar(
        &[
            Movimento::Rapido {
                x: c.0 + mm(10.0),
                y: c.1,
                z: mm(10.0),
            },
            Movimento::Corte {
                x: c.0 + mm(10.0),
                y: c.1,
                z: mm(-18.0),
                avanco: 3_000,
            },
            Movimento::Arco {
                x: c.0 - mm(10.0),
                y: c.1,
                z: mm(-18.0),
                cx: c.0,
                cy: c.1,
                horario: true,
                avanco: 6_000,
            },
        ],
        mm(6.0),
    );
    assert!(
        g.fundo_em(c.0, c.1 - mm(10.0)) <= mm(-18.0),
        "lado de baixo"
    );
    assert_eq!(g.fundo_em(c.0, c.1 + mm(10.0)), 0, "lado de cima intacto");
}

#[test]
fn arco_anti_horario_passa_pelo_lado_de_cima() {
    let mut g = grade();
    let c = (mm(100.0), mm(100.0));
    g.executar(
        &[
            Movimento::Rapido {
                x: c.0 + mm(10.0),
                y: c.1,
                z: mm(10.0),
            },
            Movimento::Corte {
                x: c.0 + mm(10.0),
                y: c.1,
                z: mm(-18.0),
                avanco: 3_000,
            },
            Movimento::Arco {
                x: c.0 - mm(10.0),
                y: c.1,
                z: mm(-18.0),
                cx: c.0,
                cy: c.1,
                horario: false,
                avanco: 6_000,
            },
        ],
        mm(6.0),
    );
    assert!(g.fundo_em(c.0, c.1 + mm(10.0)) <= mm(-18.0), "lado de cima");
    assert_eq!(g.fundo_em(c.0, c.1 - mm(10.0)), 0, "lado de baixo intacto");
}

#[test]
fn circulo_inteiro_corta_so_o_anel() {
    let mut g = grade();
    let c = (mm(100.0), mm(100.0));
    let r = 20.0;
    g.executar(
        &[
            Movimento::Rapido {
                x: c.0 + mm(r),
                y: c.1,
                z: mm(10.0),
            },
            Movimento::Corte {
                x: c.0 + mm(r),
                y: c.1,
                z: mm(-18.0),
                avanco: 3_000,
            },
            Movimento::Arco {
                x: c.0 + mm(r),
                y: c.1,
                z: mm(-18.0),
                cx: c.0,
                cy: c.1,
                horario: false,
                avanco: 6_000,
            },
        ],
        mm(6.0),
    );
    // Anel entre 17 e 23 mm: cortado. Miolo (raio menor que 17 mm) intacto.
    assert!(g.fundo_em(c.0 + mm(r), c.1) <= mm(-18.0));
    assert!(g.fundo_em(c.0 - mm(19.0), c.1) <= mm(-18.0));
    assert_eq!(g.fundo_em(c.0, c.1), 0, "miolo");
    assert_eq!(g.fundo_em(c.0 + mm(10.0), c.1), 0, "meio do raio");
    assert_eq!(g.fundo_em(c.0 + mm(30.0), c.1), 0, "fora do anel");
}

#[test]
fn rapido_dentro_de_material_e_acusado_pelo_simulador() {
    // Chapa intacta: um rápido a 1 mm abaixo do topo (dentro do material) passa por ela e é acusado.
    let mut g = grade();
    g.executar(
        &[
            Movimento::Rapido {
                x: mm(10.0),
                y: mm(10.0),
                z: mm(-1.0),
            },
            Movimento::Rapido {
                x: mm(190.0),
                y: mm(10.0),
                z: mm(-1.0),
            },
        ],
        mm(6.0),
    );
    assert!(!g.rapidos_em_material().is_empty());
}

#[test]
fn rapido_acima_da_chapa_ou_sobre_o_corte_nao_e_acusado() {
    // Acima da chapa inteira (10 mm), o rápido não acusa nada.
    let mut g = grade();
    g.executar(
        &[
            Movimento::Rapido {
                x: mm(10.0),
                y: mm(10.0),
                z: mm(10.0),
            },
            Movimento::Rapido {
                x: mm(190.0),
                y: mm(10.0),
                z: mm(10.0),
            },
        ],
        mm(6.0),
    );
    assert!(g.rapidos_em_material().is_empty());
    // Depois de uma ranhura de 6 mm cortada a -5 mm, o rápido a -2 mm corre sobre o fundo dela,
    // pelo meio, sem tocar o material ao lado: também não acusa.
    let mut g = grade();
    g.executar(
        &[
            Movimento::Rapido {
                x: mm(10.0),
                y: mm(100.0),
                z: mm(10.0),
            },
            Movimento::Corte {
                x: mm(10.0),
                y: mm(100.0),
                z: mm(-5.0),
                avanco: 3_000,
            },
            Movimento::Corte {
                x: mm(150.0),
                y: mm(100.0),
                z: mm(-5.0),
                avanco: 3_000,
            },
            Movimento::Rapido {
                x: mm(150.0),
                y: mm(100.0),
                z: mm(-2.0),
            },
            Movimento::Rapido {
                x: mm(50.0),
                y: mm(100.0),
                z: mm(-2.0),
            },
        ],
        mm(6.0),
    );
    assert!(
        g.rapidos_em_material().is_empty(),
        "{:?}",
        g.rapidos_em_material()
    );
}
