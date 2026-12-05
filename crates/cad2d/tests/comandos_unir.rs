//! Unir (etapa 5B): casos E4 a E8, cadeias, ramificações, camadas, desfazer.

mod comum;

use cad2d::comandos::MotivoDeComando;
use cad2d::comandos::unir::unir;
use cad2d::documento::{Camada, Documento2D, Forma2D};
use cad2d::edicao::Recusa;
use comum::comandos::*;
use comum::edicao::igual;

#[test]
fn caso_e4_unir_duas_linhas_que_se_tocam() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 50.0, 0.0);
    let b = faz_linha(&mut d, 50.0, 0.0, 100.0, 0.0);
    let ctx = ctx();
    let r = unir(&mut d, &[a, b], &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 1);
    assert_eq!(d.modelo[0].id, a, "o primeiro da seleção guarda o Id");
    let (p0, p1) = pontas(&d, a);
    assert!(
        ponto_perto(p0, (0.0, 0.0)) && ponto_perto(p1, (100.0, 0.0)),
        "{p0:?} {p1:?}"
    );
}

#[test]
fn caso_e5_unir_colineares_com_folga() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 50.0, 0.0);
    let b = faz_linha(&mut d, 60.0, 0.0, 100.0, 0.0);
    let c = faz_linha(&mut d, 150.0, 0.0, 120.0, 0.0);
    let ctx = ctx();
    let r = unir(&mut d, &[a, b, c], &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 1);
    let (p0, p1) = pontas(&d, a);
    assert!(
        ponto_perto(p0, (0.0, 0.0)) && ponto_perto(p1, (150.0, 0.0)),
        "{p0:?} {p1:?}"
    );
}

#[test]
fn caso_e6_unir_linha_e_arco_da_polilinha_com_um_segmento_reto_e_um_em_arco() {
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 0.0, 0.0, 50.0, 0.0);
    // Arco de centro (50, 10), raio 10, de -90 a 0 graus: começa em (50,0) e termina em (60,10).
    let a = faz_arco(&mut d, 50.0, 10.0, 10.0, 270.0, 360.0);
    let ctx = ctx();
    let r = unir(&mut d, &[l, a], &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 1);
    match &d.modelo[0].forma {
        Forma2D::Polilinha(pl) => {
            assert!(!pl.fechada);
            assert_eq!(pl.vertices.len(), 3, "{:?}", pl.vertices);
            assert_eq!(pl.vertices[0].bojo, 0.0);
            // 90 graus: bojo = tan(90/4) = tan(22,5).
            assert!(
                (pl.vertices[1].bojo - (22.5f64).to_radians().tan()).abs() < 1e-9,
                "{:?}",
                pl.vertices
            );
            assert!(perto(pl.vertices[2].x, 60.0) && perto(pl.vertices[2].y, 10.0));
        }
        o => panic!("{o:?}"),
    }
}

#[test]
fn caso_e7_dois_arcos_do_mesmo_circulo_que_fecham_360_viram_circulo() {
    let mut d = Documento2D::novo();
    let a = faz_arco(&mut d, 5.0, 5.0, 10.0, 0.0, 180.0);
    let b = faz_arco(&mut d, 5.0, 5.0, 10.0, 180.0, 360.0);
    let ctx = ctx();
    let r = unir(&mut d, &[a, b], &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 1);
    match &d.modelo[0].forma {
        Forma2D::Circulo(c) => assert!(perto(c.raio, 10.0) && perto(c.centro.x, 5.0)),
        o => panic!("{o:?}"),
    }
    // Dois arcos seguidos que não fecham dão um arco só.
    let mut e = Documento2D::novo();
    let a = faz_arco(&mut e, 0.0, 0.0, 10.0, 0.0, 60.0);
    let b = faz_arco(&mut e, 0.0, 0.0, 10.0, 60.0, 120.0);
    let r = unir(&mut e, &[a, b], &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    match &e.modelo[0].forma {
        Forma2D::Arco(x) => assert!(
            perto(x.angulo_inicio, 0.0) && perto(x.angulo_fim, 120.0),
            "{x:?}"
        ),
        o => panic!("{o:?}"),
    }
}

#[test]
fn caso_e8_linhas_que_nao_se_tocam_e_nao_sao_colineares_nada_muda() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 50.0, 0.0);
    let b = faz_linha(&mut d, 0.0, 10.0, 50.0, 30.0);
    let original = d.clone();
    let ctx = ctx();
    let r = unir(&mut d, &[a, b], &ctx);
    assert!(!r.mudou);
    assert!(d == original);
    match &r.recusa {
        Some(Recusa::Comando(MotivoDeComando::NadaSeUne { motivo })) => {
            assert!(motivo.contains("não se tocam"), "{motivo}");
        }
        o => panic!("{o:?}"),
    }
    assert!(r.mensagem().contains("não se tocam"), "{}", r.mensagem());
}

#[test]
fn quatro_linhas_viram_uma_polilinha_fechada() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let b = faz_linha(&mut d, 100.0, 50.0, 100.0, 0.0);
    let c = faz_linha(&mut d, 100.0, 50.0, 0.0, 50.0);
    let e = faz_linha(&mut d, 0.0, 0.0, 0.0, 50.0);
    let ctx = ctx();
    let r = unir(&mut d, &[c, a, e, b], &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 1, "{}", r.mensagem());
    match &d.modelo[0].forma {
        Forma2D::Polilinha(pl) => {
            assert!(pl.fechada);
            assert_eq!(pl.vertices.len(), 4);
        }
        o => panic!("{o:?}"),
    }
    assert_eq!(d.modelo[0].id, c);
}

#[test]
fn ramificacao_nao_junta_e_o_resto_une() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 10.0, 0.0);
    let b = faz_linha(&mut d, 10.0, 0.0, 20.0, 10.0);
    let c = faz_linha(&mut d, 10.0, 0.0, 20.0, -10.0);
    let original = d.clone();
    let ctx = ctx();
    let r = unir(&mut d, &[a, b, c], &ctx);
    assert!(!r.mudou);
    assert!(d == original);
    assert!(r.mensagem().contains("ramific"), "{}", r.mensagem());
    // Um quarto objeto que se liga a `b` une só esse par; `a` e `c` ficam.
    let dd = faz_linha(&mut d, 20.0, 10.0, 30.0, 25.0);
    let r = unir(&mut d, &[a, b, c, dd], &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 3);
    assert!(d.modelo.iter().any(|e| e.id == a) && d.modelo.iter().any(|e| e.id == c));
}

#[test]
fn camada_travada_e_um_objeto_so_e_tipos_nao_suportados() {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("T"));
    d.camada_mut("T").unwrap().travada = true;
    let a = faz_linha(&mut d, 0.0, 0.0, 10.0, 0.0);
    let b = faz_linha(&mut d, 10.0, 0.0, 20.0, 0.0);
    let c = faz_circulo(&mut d, 0.0, 50.0, 5.0);
    d.modelo[1].comuns.camada = "T".into();
    let original = d.clone();
    let ctx = ctx();
    let r = unir(&mut d, &[a, b], &ctx);
    assert!(!r.mudou, "travada fica de fora e sobra um objeto só");
    assert!(d == original);
    let r = unir(&mut d, &[a, c], &ctx);
    assert!(!r.mudou && d == original);
    assert!(!unir(&mut d, &[], &ctx).mudou);
}

#[test]
fn unir_desfaz_em_um_passo_e_hostil() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 50.0, 0.0);
    let b = faz_linha(&mut d, 50.0, 0.0, 100.0, 0.0);
    let original = d.clone();
    let ctx = ctx();
    let mut cena = Cena::nova(d);
    let r = cena.editar("Unir", |dd| unir(dd, &[a, b], &ctx));
    assert!(r.mudou);
    assert!(cena.desfazer());
    igual("unir+desfazer", cena.doc(), &original);
    assert!(!cena.desfazer());
    // Hostis: degeneradas, NaN, muito grandes.
    let mut h = Documento2D::novo();
    let z = faz_linha(&mut h, 1.0, 1.0, 1.0, 1.0);
    let n = faz_linha(&mut h, f64::NAN, 0.0, 1.0, 1.0);
    let g1 = faz_linha(&mut h, 0.0, 0.0, 1e300, 0.0);
    let g2 = faz_linha(&mut h, 1e300, 0.0, 2e300, 0.0);
    let ar = faz_arco(&mut h, 0.0, 0.0, 1e300, 0.0, 360.0);
    let _ = unir(&mut h, &[z, n, g1, g2, ar], &ctx);
}
