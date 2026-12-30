//! Concordância e chanfro (etapa 5B): casos E1 e E2, sem aparar, camadas, recusas e desfazer.

mod comum;

use cad2d::comandos::concordar::{chanfrar, concordar};
use cad2d::comandos::{Comando, MemoriaDosComandos, MotivoDeComando, aplicar};
use cad2d::documento::{Camada, Documento2D, Forma2D};
use cad2d::edicao::Recusa;
use comum::comandos::*;
use comum::edicao::igual;

#[test]
fn caso_e1_raio_zero_faz_canto_vivo_sem_arco() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 90.0, 0.0);
    let b = faz_linha(&mut d, 100.0, 10.0, 100.0, 100.0);
    let ctx = ctx();
    let r = concordar(
        &mut d,
        (a, p(45.0, 0.0)),
        (b, p(100.0, 50.0)),
        0.0,
        true,
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 2, "não cria arco");
    let (a0, a1) = pontas(&d, a);
    let (b0, b1) = pontas(&d, b);
    assert!(
        ponto_perto(a0, (0.0, 0.0)) && ponto_perto(a1, (100.0, 0.0)),
        "{a0:?} {a1:?}"
    );
    assert!(ponto_perto(b0, (100.0, 0.0)) || ponto_perto(b1, (100.0, 0.0)));
    assert!(ponto_perto(b0, (100.0, 100.0)) || ponto_perto(b1, (100.0, 100.0)));
}

#[test]
fn raio_zero_apara_mesmo_com_a_opcao_de_nao_aparar() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 120.0, 0.0);
    let b = faz_linha(&mut d, 100.0, 10.0, 100.0, 100.0);
    let ctx = ctx();
    let r = concordar(
        &mut d,
        (a, p(20.0, 0.0)),
        (b, p(100.0, 50.0)),
        0.0,
        false,
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    // A linha A passava do canto: ficou só até x=100.
    let (a0, a1) = pontas(&d, a);
    assert!(
        ponto_perto(a0, (0.0, 0.0)) && ponto_perto(a1, (100.0, 0.0)),
        "{a0:?} {a1:?}"
    );
}

#[test]
fn caso_e2_raio_10_cria_arco_com_centro_90_10() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let b = faz_linha(&mut d, 100.0, 0.0, 100.0, 100.0);
    let ctx = ctx();
    let r = concordar(
        &mut d,
        (a, p(50.0, 0.0)),
        (b, p(100.0, 50.0)),
        10.0,
        true,
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 3);
    let (a0, a1) = pontas(&d, a);
    assert!(
        ponto_perto(a0, (0.0, 0.0)) && ponto_perto(a1, (90.0, 0.0)),
        "{a0:?} {a1:?}"
    );
    let (b0, b1) = pontas(&d, b);
    assert!(
        ponto_perto(b0, (100.0, 10.0)) && ponto_perto(b1, (100.0, 100.0)),
        "{b0:?} {b1:?}"
    );
    match &d.modelo[2].forma {
        Forma2D::Arco(ar) => {
            assert!(perto(ar.raio, 10.0));
            assert!(
                perto(ar.centro.x, 90.0) && perto(ar.centro.y, 10.0),
                "{ar:?}"
            );
            // O arco vai de 270 a 360 graus (anti-horário): do ponto (90,0) ao (100,10).
            assert!(perto(ar.angulo_inicio.rem_euclid(360.0), 270.0), "{ar:?}");
            assert!(
                perto(ar.angulo_fim.rem_euclid(360.0), 0.0) || perto(ar.angulo_fim, 360.0),
                "{ar:?}"
            );
        }
        o => panic!("{o:?}"),
    }
}

#[test]
fn sem_aparar_as_linhas_nao_mudam_e_a_travada_serve() {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("TRAVADA"));
    d.camada_mut("TRAVADA").unwrap().travada = true;
    let a = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let b = faz_linha(&mut d, 100.0, 0.0, 100.0, 100.0);
    d.modelo[0].comuns.camada = "TRAVADA".into();
    let ctx = ctx();
    let antes = d.clone();
    let r = concordar(
        &mut d,
        (a, p(50.0, 0.0)),
        (b, p(100.0, 50.0)),
        10.0,
        false,
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 3);
    assert_eq!(pontas(&d, a), pontas(&antes, a));
    assert_eq!(pontas(&d, b), pontas(&antes, b));
    // Aparando, a travada recusa e nada muda.
    let mut e = antes.clone();
    let r = concordar(
        &mut e,
        (a, p(50.0, 0.0)),
        (b, p(100.0, 50.0)),
        10.0,
        true,
        &ctx,
    );
    assert!(
        matches!(r.recusa, Some(Recusa::CamadaTravada { .. })),
        "{:?}",
        r.recusa
    );
    assert!(e == antes);
}

#[test]
fn chanfro_com_duas_distancias() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let b = faz_linha(&mut d, 100.0, 0.0, 100.0, 100.0);
    let ctx = ctx();
    let r = chanfrar(
        &mut d,
        (a, p(50.0, 0.0)),
        (b, p(100.0, 50.0)),
        10.0,
        20.0,
        true,
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    assert!(ponto_perto(pontas(&d, a).1, (90.0, 0.0)));
    assert!(ponto_perto(pontas(&d, b).0, (100.0, 20.0)));
    let (c0, c1) = pontas(&d, d.modelo[2].id);
    assert!(
        ponto_perto(c0, (90.0, 0.0)) && ponto_perto(c1, (100.0, 20.0)),
        "{c0:?} {c1:?}"
    );
    // Ordem trocada: as distâncias seguem as linhas.
    let mut e = Documento2D::novo();
    let a = faz_linha(&mut e, 0.0, 0.0, 100.0, 0.0);
    let b = faz_linha(&mut e, 100.0, 0.0, 100.0, 100.0);
    chanfrar(
        &mut e,
        (b, p(100.0, 50.0)),
        (a, p(50.0, 0.0)),
        10.0,
        20.0,
        true,
        &ctx,
    );
    assert!(ponto_perto(pontas(&e, a).1, (80.0, 0.0)));
    assert!(ponto_perto(pontas(&e, b).0, (100.0, 10.0)));
}

#[test]
fn recusas_paralelas_curta_demais_tipo_e_numeros() {
    let ctx = ctx();
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let b = faz_linha(&mut d, 0.0, 10.0, 100.0, 10.0);
    let c = faz_linha(&mut d, 100.0, 0.0, 100.0, 5.0);
    let circ = faz_circulo(&mut d, 0.0, 0.0, 3.0);
    let original = d.clone();
    let r = concordar(
        &mut d,
        (a, p(50.0, 0.0)),
        (b, p(50.0, 10.0)),
        5.0,
        true,
        &ctx,
    );
    assert!(
        matches!(r.recusa, Some(Recusa::Comando(MotivoDeComando::SemCanto))),
        "{:?}",
        r.recusa
    );
    let r = concordar(
        &mut d,
        (a, p(50.0, 0.0)),
        (a, p(60.0, 0.0)),
        5.0,
        true,
        &ctx,
    );
    assert!(matches!(
        r.recusa,
        Some(Recusa::Comando(MotivoDeComando::SemCanto))
    ));
    // A linha c tem 5 de comprimento e o raio 10 pede 10 de tangente.
    let r = concordar(
        &mut d,
        (a, p(50.0, 0.0)),
        (c, p(100.0, 3.0)),
        10.0,
        true,
        &ctx,
    );
    assert!(
        matches!(r.recusa, Some(Recusa::Comando(MotivoDeComando::NaoCabe))),
        "{:?}",
        r.recusa
    );
    let r = concordar(
        &mut d,
        (a, p(50.0, 0.0)),
        (circ, p(3.0, 0.0)),
        1.0,
        true,
        &ctx,
    );
    assert!(
        matches!(
            r.recusa,
            Some(Recusa::Comando(MotivoDeComando::TipoNaoSuportado { .. }))
        ),
        "{:?}",
        r.recusa
    );
    for raio in [f64::NAN, f64::INFINITY, -1.0] {
        let r = concordar(
            &mut d,
            (a, p(50.0, 0.0)),
            (c, p(100.0, 3.0)),
            raio,
            true,
            &ctx,
        );
        assert!(!r.mudou);
    }
    let r = chanfrar(
        &mut d,
        (a, p(50.0, 0.0)),
        (c, p(100.0, 3.0)),
        f64::NAN,
        1.0,
        true,
        &ctx,
    );
    assert!(!r.mudou);
    assert!(d == original);
}

#[test]
fn concordancia_desfaz_em_um_passo_e_a_memoria_lembra() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let b = faz_linha(&mut d, 100.0, 0.0, 100.0, 100.0);
    let original = d.clone();
    let mut cena = Cena::nova(d);
    let ctx = ctx();
    let mut m = MemoriaDosComandos::default();
    let cmd = Comando::Concordar {
        a: (a, p(50.0, 0.0)),
        b: (b, p(100.0, 50.0)),
        raio: 10.0,
        aparar: true,
    };
    let r = cena.editar("Concordar", |d| aplicar(&cmd, d, &ctx, &mut m));
    assert!(r.mudou);
    assert_eq!(m.raio_concordancia, 10.0);
    assert!(cena.desfazer());
    igual("concordar+desfazer", cena.doc(), &original);
    assert!(!cena.desfazer());
}

#[test]
fn cota_ligada_acompanha_o_canto_vivo() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 80.0, 0.0);
    let b = faz_linha(&mut d, 100.0, 10.0, 100.0, 100.0);
    let ctx = ctx();
    let r = cad2d::comandos::desenho::cota_alinhada(
        &mut d,
        cad2d::comandos::desenho::PontoDaCota {
            ponto: p(0.0, 0.0),
            entidade: Some(a),
            objeto: None,
        },
        cad2d::comandos::desenho::PontoDaCota {
            ponto: p(80.0, 0.0),
            entidade: Some(a),
            objeto: None,
        },
        p(40.0, -20.0),
        "Standard",
        &ctx,
    );
    let cota = r.ids_afetados[0];
    let r = concordar(
        &mut d,
        (a, p(20.0, 0.0)),
        (b, p(100.0, 50.0)),
        0.0,
        true,
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    let k = cota_do(&d, cota);
    assert!(perto(k.ponto14.x, 100.0), "{:?}", k.ponto14);
}

/// Revisão do PR 38, M10: raio 0 (ou chanfro 0 e 0) em linhas que já fazem o canto não muda
/// nada: recusa com o motivo, o documento fica igual e não há passo de desfazer vazio.
#[test]
fn m10_canto_ja_feito_nao_muda_nada_e_nao_gera_passo_de_desfazer() {
    let ctx = ctx();
    for chanfro in [false, true] {
        let mut d = Documento2D::novo();
        let a = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
        let b = faz_linha(&mut d, 100.0, 0.0, 100.0, 100.0);
        let original = d.clone();
        let mut cena = Cena::nova(d);
        let r = cena.editar("Canto", |dd| {
            if chanfro {
                chanfrar(
                    dd,
                    (a, p(50.0, 0.0)),
                    (b, p(100.0, 50.0)),
                    0.0,
                    0.0,
                    true,
                    &ctx,
                )
            } else {
                concordar(dd, (a, p(50.0, 0.0)), (b, p(100.0, 50.0)), 0.0, true, &ctx)
            }
        });
        assert!(!r.mudou, "chanfro={chanfro}: {}", r.mensagem());
        assert!(r.mensagem().contains("nada mudou"), "{}", r.mensagem());
        igual("canto pronto", cena.doc(), &original);
        assert!(!cena.desfazer(), "não pode haver passo de desfazer vazio");
    }
    // Se uma das duas linhas ainda não chega ao canto, só ela muda.
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let b = faz_linha(&mut d, 100.0, 20.0, 100.0, 100.0);
    let r = concordar(
        &mut d,
        (a, p(50.0, 0.0)),
        (b, p(100.0, 50.0)),
        0.0,
        true,
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(r.ids_afetados, vec![b]);
}
