//! Propriedades e testes hostis dos comandos de movimento (etapa 5B): espelhar duas vezes é a
//! identidade, girar a volta inteira volta ao começo, escalar e desescalar, números não finitos
//! e geometria degenerada nunca dão pânico nem deixam o documento pela metade.

mod comum;

use cad2d::comandos::movimento::*;
use cad2d::documento::{
    Documento2D, Entidade2D, Forma2D, Hachura, Insercao, Polilinha, PontoCad, Texto,
    TextoMultilinha, Vetor3D,
};
use comum::comandos::*;
use proptest::prelude::*;

/// Um desenho com um de cada: linha, círculo, arco, polilinha com bojo, texto, MTEXT, ponto,
/// inserção e hachura.
fn desenho_variado(c: &[f64; 12]) -> (Documento2D, Vec<cad2d::documento::Id<Entidade2D>>) {
    let mut d = Documento2D::novo();
    let mut ids = vec![faz_linha(&mut d, c[0], c[1], c[2], c[3])];
    ids.push(faz_circulo(&mut d, c[4], c[5], 1.0 + c[6].abs()));
    ids.push(faz_arco(
        &mut d,
        c[7],
        c[8],
        2.0 + c[9].abs(),
        10.0 + (c[10].abs() % 160.0),
        190.0 + (c[11].abs() % 160.0),
    ));
    ids.push(faz_poli(
        &mut d,
        &[
            (c[0], c[1], c[6] % 3.0),
            (c[2], c[3], 0.0),
            (c[4], c[5], -(c[9] % 2.0)),
        ],
        true,
    ));
    let mut push = |f: Forma2D| {
        let e = Entidade2D::nova(f);
        ids.push(e.id);
        d.modelo.push(e);
    };
    push(Forma2D::Texto(Texto {
        posicao: Vetor3D::new_(c[1], c[2]),
        altura: 2.5,
        rotacao: 10.0 + (c[3].abs() % 340.0),
        valor: "ABC".into(),
        ..Texto::default()
    }));
    push(Forma2D::TextoMultilinha(TextoMultilinha {
        posicao: Vetor3D::new_(c[4], c[5]),
        rotacao: 10.0 + (c[6].abs() % 340.0),
        valor: "x\\Py".into(),
        ..TextoMultilinha::default()
    }));
    push(Forma2D::Ponto(PontoCad {
        posicao: Vetor3D::new_(c[7], c[8]),
    }));
    push(Forma2D::Insercao(Insercao {
        nome_bloco: "B".into(),
        posicao: Vetor3D::new_(c[9], c[10]),
        rotacao: 10.0 + (c[11].abs() % 340.0),
        ..Insercao::default()
    }));
    let mut h = Hachura::default();
    h.definir_usuario(30.0, 4.0, true);
    h.acrescentar_polilinha(
        &Polilinha {
            vertices: vec![
                modelo::VerticePoli::novo(c[0], c[1], 0.3),
                modelo::VerticePoli::novo(c[2], c[3], 0.0),
                modelo::VerticePoli::novo(c[4], c[5], 0.0),
            ],
            fechada: true,
            ..Polilinha::default()
        },
        true,
    );
    push(Forma2D::Hachura(h));
    (d, ids)
}

trait Novo {
    fn new_(x: f64, y: f64) -> Self;
}
impl Novo for Vetor3D {
    fn new_(x: f64, y: f64) -> Self {
        Vetor3D::novo(x, y, 0.0)
    }
}

fn numeros() -> impl Strategy<Value = [f64; 12]> {
    proptest::array::uniform12(-5000.0f64..5000.0)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn espelhar_duas_vezes_e_a_identidade(c in numeros(), ax in -1000.0f64..1000.0, ay in -1000.0f64..1000.0, bx in -1000.0f64..1000.0, by in -1000.0f64..1000.0, legivel in any::<bool>()) {
        prop_assume!((ax - bx).hypot(ay - by) > 1.0);
        let (mut d, ids) = desenho_variado(&c);
        let original = d.clone();
        let ctx = ctx();
        let r1 = espelhar(&mut d, &ids, p(ax, ay), p(bx, by), true, legivel, &ctx);
        prop_assert!(r1.mudou, "{}", r1.mensagem());
        let r2 = espelhar(&mut d, &ids, p(ax, ay), p(bx, by), true, legivel, &ctx);
        prop_assert!(r2.mudou, "{}", r2.mensagem());
        if let Err(e) = proximos(&d, &original, 1e-9) {
            prop_assert!(false, "{e}");
        }
    }

    #[test]
    fn girar_a_volta_inteira_volta_ao_comeco(c in numeros(), cx in -1000.0f64..1000.0, cy in -1000.0f64..1000.0, graus in 1.0f64..359.0) {
        let (mut d, ids) = desenho_variado(&c);
        let original = d.clone();
        let ctx = ctx();
        prop_assert!(girar(&mut d, &ids, p(cx, cy), graus, false, &ctx).mudou);
        prop_assert!(girar(&mut d, &ids, p(cx, cy), 360.0 - graus, false, &ctx).mudou);
        if let Err(e) = proximos(&d, &original, 1e-9) {
            prop_assert!(false, "{e}");
        }
    }

    #[test]
    fn escalar_e_desescalar(c in numeros(), bx in -1000.0f64..1000.0, by in -1000.0f64..1000.0, f in 0.01f64..100.0) {
        let (mut d, ids) = desenho_variado(&c);
        let original = d.clone();
        let ctx = ctx();
        prop_assert!(escalar(&mut d, &ids, p(bx, by), f, false, &ctx).mudou);
        prop_assert!(escalar(&mut d, &ids, p(bx, by), 1.0 / f, false, &ctx).mudou);
        if let Err(e) = proximos(&d, &original, 1e-9) {
            prop_assert!(false, "{e}");
        }
    }

    #[test]
    fn mover_e_voltar(c in numeros(), dx in -1e5f64..1e5, dy in -1e5f64..1e5) {
        prop_assume!(dx.abs() + dy.abs() > 1e-3);
        let (mut d, ids) = desenho_variado(&c);
        let original = d.clone();
        let ctx = ctx();
        prop_assert!(mover(&mut d, &ids, p(0.0, 0.0), p(dx, dy), &ctx).mudou);
        prop_assert!(mover(&mut d, &ids, p(dx, dy), p(0.0, 0.0), &ctx).mudou);
        if let Err(e) = proximos(&d, &original, 1e-9) {
            prop_assert!(false, "{e}");
        }
    }

    #[test]
    fn numeros_hostis_nunca_mudam_pela_metade(c in numeros(), k in 0usize..8) {
        let hostis = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX, -f64::MAX, 1e308, 1e-320, 0.0];
        let h = hostis[k];
        let (mut d, ids) = desenho_variado(&c);
        let original = d.clone();
        let ctx = ctx();
        let rs = [
            mover(&mut d, &ids, p(0.0, 0.0), p(h, 1.0), &ctx),
            girar(&mut d, &ids, p(h, 0.0), 33.0, false, &ctx),
            girar(&mut d, &ids, p(0.0, 0.0), h, true, &ctx),
            escalar(&mut d, &ids, p(0.0, 0.0), h, false, &ctx),
            espelhar(&mut d, &ids, p(0.0, 0.0), p(h, 1.0), true, true, &ctx),
            copiar(&mut d, &ids, p(0.0, 0.0), &[p(h, h)], &ctx),
            arranjo_polar(&mut d, &ids, p(0.0, 0.0), 3, h, true, &ctx),
        ];
        for r in rs {
            if r.mudou {
                prop_assert!(d.primeiro_numero_invalido().is_none(), "mudou com número inválido");
                d = original.clone();
            } else {
                prop_assert!(d == original, "recusou mas mudou: {}", r.mensagem());
            }
        }
    }
}

#[test]
fn geometria_degenerada_e_gigante_nao_da_panico() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 5.0, 5.0, 5.0, 5.0);
    let b = faz_circulo(&mut d, 0.0, 0.0, 1e300);
    let c = faz_circulo(&mut d, 0.0, 0.0, 0.0);
    let e = faz_arco(&mut d, 0.0, 0.0, 10.0, 0.0, 360.0);
    let f = faz_poli(&mut d, &[(0.0, 0.0, 1e300), (1.0, 0.0, 0.0)], false);
    let g = faz_poli(&mut d, &[(0.0, 0.0, 0.0)], true);
    let ids = [a, b, c, e, f, g];
    let ctx = ctx();
    let mut giros_que_mudaram = 0;
    for graus in [0.0, 45.0, 90.0, 180.0, 360.0, 1e18, -1e18] {
        let antes = d.clone();
        let r = girar(&mut d, &ids, p(1.0, 1.0), graus, false, &ctx);
        giros_que_mudaram += usize::from(r.mudou);
        if !r.mudou {
            assert!(d == antes, "girar {graus}: recusou mas mudou");
        } else {
            assert!(
                d.primeiro_numero_invalido().is_none(),
                "girar {graus}: número inválido"
            );
            // Girar é uma isometria: o raio não muda e o centro continua à mesma distância do
            // pivô (1, 1) (revisão do PR 38, M14: antes só se olhava que algo mudou).
            for (id, raio) in [(b, 1e300), (e, 10.0)] {
                let (centro, r_novo) = match &entidade(&d, id).forma {
                    Forma2D::Circulo(c) => (c.centro, c.raio),
                    Forma2D::Arco(x) => (x.centro, x.raio),
                    o => panic!("{o:?}"),
                };
                assert_eq!(r_novo, raio, "girar {graus}: o raio mudou");
                let dist = (centro.x - 1.0).hypot(centro.y - 1.0);
                assert!(
                    (dist - 2f64.sqrt()).abs() < 1e-6,
                    "girar {graus}: o centro andou para {dist} do pivô"
                );
            }
        }
    }
    assert!(
        giros_que_mudaram >= 3,
        "só {giros_que_mudaram} giros mudaram o desenho"
    );
    let antes = d.clone();
    let r = escalar(&mut d, &ids, p(0.0, 0.0), 1e-300, false, &ctx);
    assert!(r.mudou || r.recusa.is_some());
    assert!(d.primeiro_numero_invalido().is_none());
    if r.mudou {
        // O raio do arco (10) vira 10e-300 (ou o objeto não se escala e o documento é o de antes).
        let Forma2D::Arco(x) = &entidade(&d, e).forma else {
            panic!()
        };
        assert!(
            (x.raio - 10.0e-300).abs() <= 1e-9 * 10.0e-300,
            "escalar: o raio ficou {}",
            x.raio
        );
    } else {
        assert!(d == antes, "escalar recusou mas mudou");
    }
}
