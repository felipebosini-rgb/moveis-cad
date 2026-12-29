//! Esticar (etapa 5B): janela de cruzamento, objeto inteiro só se move, cotas ligadas, camadas e
//! desfazer em um passo.

mod comum;

use cad2d::comandos::esticar::esticar;
use cad2d::comandos::{Comando, MemoriaDosComandos, MotivoDeComando, aplicar};
use cad2d::documento::{Camada, Documento2D, Forma2D};
use cad2d::edicao::Recusa;
use comum::comandos::*;
use comum::edicao::igual;

#[test]
fn linha_cruzada_estica_so_a_ponta_dentro() {
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let ctx = ctx();
    // Janela pega só o extremo (100,0).
    let r = esticar(
        &mut d,
        &[l],
        (p(80.0, -10.0), p(120.0, 10.0)),
        p(0.0, 0.0),
        p(30.0, 0.0),
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    let (a, b) = pontas(&d, l);
    assert!(
        ponto_perto(a, (0.0, 0.0)) && ponto_perto(b, (130.0, 0.0)),
        "{a:?} {b:?}"
    );
}

#[test]
fn objeto_inteiro_dentro_so_se_move() {
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 10.0, 10.0, 20.0, 10.0);
    let c = faz_circulo(&mut d, 15.0, 15.0, 3.0);
    let ctx = ctx();
    let r = esticar(
        &mut d,
        &[l, c],
        (p(0.0, 0.0), p(50.0, 50.0)),
        p(0.0, 0.0),
        p(5.0, 7.0),
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    let (a, b) = pontas(&d, l);
    assert!(ponto_perto(a, (15.0, 17.0)) && ponto_perto(b, (25.0, 17.0)));
    match &entidade(&d, c).forma {
        Forma2D::Circulo(n) => {
            assert!(perto(n.centro.x, 20.0) && perto(n.centro.y, 22.0) && perto(n.raio, 3.0))
        }
        o => panic!("{o:?}"),
    }
}

#[test]
fn polilinha_mexe_so_nos_vertices_dentro_e_mantem_o_bojo() {
    let mut d = Documento2D::novo();
    let pl = faz_poli(
        &mut d,
        &[
            (0.0, 0.0, 0.0),
            (100.0, 0.0, 0.5),
            (100.0, 100.0, 0.0),
            (0.0, 100.0, 0.0),
        ],
        true,
    );
    let ctx = ctx();
    // Janela pega os dois vértices de cima (y = 100).
    let r = esticar(
        &mut d,
        &[pl],
        (p(-10.0, 90.0), p(110.0, 110.0)),
        p(0.0, 0.0),
        p(0.0, 25.0),
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    match &entidade(&d, pl).forma {
        Forma2D::Polilinha(n) => {
            let ys: Vec<f64> = n.vertices.iter().map(|v| v.y).collect();
            assert_eq!(ys, vec![0.0, 0.0, 125.0, 125.0]);
            assert_eq!(n.vertices[1].bojo, 0.5);
            assert!(n.fechada);
        }
        o => panic!("{o:?}"),
    }
}

#[test]
fn fora_da_janela_nada_muda_e_arco_parcial_avisa() {
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 0.0, 0.0, 10.0, 0.0);
    let a = faz_arco(&mut d, 0.0, 100.0, 10.0, 0.0, 90.0);
    let original = d.clone();
    let ctx = ctx();
    let r = esticar(
        &mut d,
        &[l],
        (p(50.0, 50.0), p(60.0, 60.0)),
        p(0.0, 0.0),
        p(1.0, 1.0),
        &ctx,
    );
    assert!(!r.mudou);
    assert!(
        matches!(
            r.recusa,
            Some(Recusa::Comando(MotivoDeComando::NadaTransformavel))
        ),
        "{:?}",
        r.recusa
    );
    assert!(d == original);
    // Arco com só o extremo (10,100) dentro: não estica e diz.
    let r = esticar(
        &mut d,
        &[a],
        (p(5.0, 90.0), p(15.0, 110.0)),
        p(0.0, 0.0),
        p(1.0, 1.0),
        &ctx,
    );
    assert!(!r.mudou);
    assert!(d == original);
}

#[test]
fn cota_ligada_acompanha_a_ponta_esticada_e_desfaz_em_um_passo() {
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let ctx = ctx();
    let r = cad2d::comandos::desenho::cota_alinhada(
        &mut d,
        cad2d::comandos::desenho::PontoDaCota {
            ponto: p(0.0, 0.0),
            entidade: Some(l),
            objeto: None,
        },
        cad2d::comandos::desenho::PontoDaCota {
            ponto: p(100.0, 0.0),
            entidade: Some(l),
            objeto: None,
        },
        p(50.0, 20.0),
        "Standard",
        &ctx,
    );
    let cota = r.ids_afetados[0];
    let original = d.clone();
    let mut cena = Cena::nova(d);
    let mut m = MemoriaDosComandos::default();
    let cmd = Comando::Esticar {
        ids: vec![l, cota],
        janela: (p(90.0, -5.0), p(110.0, 25.0)),
        base: p(0.0, 0.0),
        destino: p(40.0, 0.0),
    };
    let r = cena.editar("Esticar", |d| aplicar(&cmd, d, &ctx, &mut m));
    assert!(r.mudou, "{}", r.mensagem());
    let k = cota_do(cena.doc(), cota);
    assert!(
        perto(k.ponto14.x, 140.0) && perto(k.ponto13.x, 0.0),
        "{:?} {:?}",
        k.ponto13,
        k.ponto14
    );
    assert!(cena.desfazer());
    igual("esticar+desfazer", cena.doc(), &original);
    assert!(!cena.desfazer());
}

#[test]
fn camada_travada_recusa_e_hostis() {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("T"));
    d.camada_mut("T").unwrap().travada = true;
    let l = faz_linha(&mut d, 0.0, 0.0, 10.0, 0.0);
    d.modelo[0].comuns.camada = "T".into();
    let original = d.clone();
    let ctx = ctx();
    let r = esticar(
        &mut d,
        &[l],
        (p(-1.0, -1.0), p(11.0, 1.0)),
        p(0.0, 0.0),
        p(1.0, 1.0),
        &ctx,
    );
    assert!(matches!(r.recusa, Some(Recusa::CamadaTravada { .. })));
    assert!(d == original);
    for (j, b, dst) in [
        ((p(f64::NAN, 0.0), p(1.0, 1.0)), p(0.0, 0.0), p(1.0, 1.0)),
        (
            (p(0.0, 0.0), p(1.0, 1.0)),
            p(0.0, 0.0),
            p(f64::INFINITY, 1.0),
        ),
        ((p(0.0, 0.0), p(1.0, 1.0)), p(2.0, 2.0), p(2.0, 2.0)),
    ] {
        let r = esticar(&mut d, &[l], j, b, dst, &ctx);
        assert!(!r.mudou);
    }
    assert!(
        !esticar(
            &mut d,
            &[],
            (p(0.0, 0.0), p(1.0, 1.0)),
            p(0.0, 0.0),
            p(1.0, 1.0),
            &ctx
        )
        .mudou
    );
}
