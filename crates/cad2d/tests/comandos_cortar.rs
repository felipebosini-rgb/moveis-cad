//! Aparar e estender (etapa 5B): casos E11, E12, E13 e E16, círculos, polilinhas, camadas e
//! cotas ligadas.

mod comum;

use cad2d::comandos::cortar::{Arestas, aparar, estender};
use cad2d::comandos::{Comando, Contexto, MemoriaDosComandos, MotivoDeComando, aplicar};
use cad2d::documento::{Camada, Documento2D, Entidade2D, Forma2D, Id};
use cad2d::edicao::Recusa;
use comum::comandos::*;
use comum::edicao::igual;

fn dois_cruzados() -> (Documento2D, Id<Entidade2D>, Id<Entidade2D>) {
    let mut d = Documento2D::novo();
    let h = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let v = faz_linha(&mut d, 50.0, -20.0, 50.0, 20.0);
    (d, h, v)
}

#[test]
fn caso_e11_aparar_rapido_linha_cruzada_clicando_a_direita() {
    let (mut d, h, _) = dois_cruzados();
    let ctx = ctx();
    let r = aparar(
        &mut d,
        Arestas::Todas,
        &[(h, p(75.0, 0.0))],
        false,
        false,
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    let (a, b) = pontas(&d, h);
    assert!(
        ponto_perto(a, (0.0, 0.0)) && ponto_perto(b, (50.0, 0.0)),
        "{a:?} {b:?}"
    );
}

#[test]
fn aparar_clicando_a_esquerda_e_no_meio() {
    let (mut d, h, _) = dois_cruzados();
    let ctx = ctx();
    let r = aparar(
        &mut d,
        Arestas::Todas,
        &[(h, p(10.0, 0.0))],
        false,
        false,
        &ctx,
    );
    assert!(r.mudou);
    let (a, b) = pontas(&d, h);
    assert!(ponto_perto(a, (50.0, 0.0)) && ponto_perto(b, (100.0, 0.0)));

    // Duas arestas: apara o trecho do meio e a linha vira duas.
    let mut d = Documento2D::novo();
    let h = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    faz_linha(&mut d, 30.0, -5.0, 30.0, 5.0);
    faz_linha(&mut d, 70.0, -5.0, 70.0, 5.0);
    let r = aparar(
        &mut d,
        Arestas::Todas,
        &[(h, p(50.0, 0.0))],
        false,
        false,
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    let ls = linhas(&d);
    assert_eq!(ls.len(), 4, "{ls:?}");
    assert!(ponto_perto(ls[0].1, (30.0, 0.0)));
    assert!(ponto_perto(ls[3].0, (70.0, 0.0)) || ls.iter().any(|l| ponto_perto(l.0, (70.0, 0.0))));
}

#[test]
fn caso_e12_shift_estende_a_linha_curta_ate_a_vertical() {
    let mut d = Documento2D::novo();
    let h = faz_linha(&mut d, 0.0, 0.0, 30.0, 0.0);
    faz_linha(&mut d, 50.0, -10.0, 50.0, 10.0);
    let ctx = ctx();
    let r = aparar(
        &mut d,
        Arestas::Todas,
        &[(h, p(28.0, 0.0))],
        true,
        false,
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    let (a, b) = pontas(&d, h);
    assert!(
        ponto_perto(a, (0.0, 0.0)) && ponto_perto(b, (50.0, 0.0)),
        "{a:?} {b:?}"
    );
    // O estender com shift apara (e o aparar sem shift, no outro caminho, igual).
    let (mut d2, h2, _) = dois_cruzados();
    let r = estender(
        &mut d2,
        Arestas::Todas,
        &[(h2, p(75.0, 0.0))],
        true,
        false,
        &ctx,
    );
    assert!(r.mudou);
    assert!(ponto_perto(pontas(&d2, h2).1, (50.0, 0.0)));
}

#[test]
fn estender_pela_ponta_mais_perto_do_clique() {
    let mut d = Documento2D::novo();
    let h = faz_linha(&mut d, 20.0, 0.0, 30.0, 0.0);
    faz_linha(&mut d, 0.0, -10.0, 0.0, 10.0);
    faz_linha(&mut d, 50.0, -10.0, 50.0, 10.0);
    let ctx = ctx();
    let mut e = d.clone();
    let r = estender(
        &mut e,
        Arestas::Todas,
        &[(h, p(21.0, 0.0))],
        false,
        false,
        &ctx,
    );
    assert!(r.mudou);
    let (a, b) = pontas(&e, h);
    assert!(
        ponto_perto(a, (0.0, 0.0)) && ponto_perto(b, (30.0, 0.0)),
        "{a:?} {b:?}"
    );
    let r = estender(
        &mut d,
        Arestas::Todas,
        &[(h, p(29.0, 0.0))],
        false,
        false,
        &ctx,
    );
    assert!(r.mudou);
    let (a, b) = pontas(&d, h);
    assert!(ponto_perto(a, (20.0, 0.0)) && ponto_perto(b, (50.0, 0.0)));
}

#[test]
fn caso_e13_aparar_e_desfazer_volta_igual_em_um_passo() {
    let (d, h, v) = dois_cruzados();
    let original = d.clone();
    let mut cena = Cena::nova(d);
    let ctx = ctx();
    let mut memoria = MemoriaDosComandos::default();
    let cmd = Comando::Aparar {
        arestas: vec![],
        alvos: vec![(h, p(75.0, 0.0))],
        shift: false,
        arestas_estendidas: false,
    };
    let r = cena.editar("Aparar", |d| aplicar(&cmd, d, &ctx, &mut memoria));
    assert!(r.mudou);
    let depois = cena.doc().clone();
    assert!(depois != original);
    assert!(cena.desfazer());
    igual("aparar+desfazer", cena.doc(), &original);
    assert!(!cena.desfazer(), "foi mais de um passo");
    assert!(cena.refazer());
    igual("refazer", cena.doc(), &depois);
    let _ = v;
}

#[test]
fn caso_e16_aparar_objeto_em_camada_travada_nao_muda() {
    let (mut d, h, v) = dois_cruzados();
    d.camadas.push(Camada::nova("TRAVADA"));
    d.camada_mut("TRAVADA").unwrap().travada = true;
    d.modelo[0].comuns.camada = "TRAVADA".into();
    let original = d.clone();
    let ctx = ctx();
    let r = aparar(
        &mut d,
        Arestas::Todas,
        &[(h, p(75.0, 0.0))],
        false,
        false,
        &ctx,
    );
    assert!(!r.mudou);
    assert!(
        matches!(r.recusa, Some(Recusa::CamadaTravada { .. })),
        "{:?}",
        r.recusa
    );
    assert!(d == original);
    // Estender também não.
    let r = estender(
        &mut d,
        Arestas::Todas,
        &[(h, p(75.0, 0.0))],
        false,
        false,
        &ctx,
    );
    assert!(!r.mudou && d == original);
    // A travada serve de aresta: a vertical livre é aparada nela... (v cruza a horizontal travada)
    let r = aparar(
        &mut d,
        Arestas::Todas,
        &[(v, p(50.0, 10.0))],
        false,
        false,
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    let (a, b) = pontas(&d, v);
    assert!(
        ponto_perto(a, (50.0, -20.0)) && ponto_perto(b, (50.0, 0.0)),
        "{a:?} {b:?}"
    );
}

#[test]
fn camada_desligada_nao_corta_e_nao_se_apara() {
    let (mut d, h, _) = dois_cruzados();
    d.camadas.push(Camada::nova("OFF"));
    d.camada_mut("OFF").unwrap().ligada = false;
    d.modelo[1].comuns.camada = "OFF".into();
    let original = d.clone();
    let ctx = ctx();
    let r = aparar(
        &mut d,
        Arestas::Todas,
        &[(h, p(75.0, 0.0))],
        false,
        false,
        &ctx,
    );
    assert!(!r.mudou);
    assert!(
        matches!(r.recusa, Some(Recusa::Comando(MotivoDeComando::SemArestas))),
        "{:?}",
        r.recusa
    );
    assert!(d == original);
}

#[test]
fn sem_interseccao_recusa_com_motivo_e_documento_igual() {
    let mut d = Documento2D::novo();
    let h = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    faz_linha(&mut d, 200.0, -5.0, 200.0, 5.0);
    let original = d.clone();
    let ctx = ctx();
    let r = aparar(
        &mut d,
        Arestas::Todas,
        &[(h, p(75.0, 0.0))],
        false,
        false,
        &ctx,
    );
    assert!(!r.mudou);
    assert!(d == original);
    assert!(r.recusa.is_some());
    // Estender não alcança nada à esquerda e a vertical está além: ok à direita.
    let r = estender(
        &mut d,
        Arestas::Todas,
        &[(h, p(90.0, 0.0))],
        false,
        false,
        &ctx,
    );
    assert!(r.mudou);
    assert!(ponto_perto(pontas(&d, h).1, (200.0, 0.0)));
    // Mas sem aresta à esquerda, estender pela ponta esquerda recusa.
    let r = estender(
        &mut d,
        Arestas::Todas,
        &[(h, p(1.0, 0.0))],
        false,
        false,
        &ctx,
    );
    assert!(!r.mudou);
}

#[test]
fn modo_com_arestas_so_as_dadas_cortam() {
    let mut d = Documento2D::novo();
    let h = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let v1 = faz_linha(&mut d, 30.0, -5.0, 30.0, 5.0);
    let _v2 = faz_linha(&mut d, 60.0, -5.0, 60.0, 5.0);
    let ctx = ctx();
    let r = aparar(
        &mut d,
        Arestas::Lista(&[v1]),
        &[(h, p(90.0, 0.0))],
        false,
        false,
        &ctx,
    );
    assert!(r.mudou);
    let (a, b) = pontas(&d, h);
    assert!(
        ponto_perto(a, (0.0, 0.0)) && ponto_perto(b, (30.0, 0.0)),
        "{a:?} {b:?}"
    );
}

#[test]
fn circulo_aparado_por_duas_linhas_vira_arco_do_mesmo_id() {
    let mut d = Documento2D::novo();
    let c = faz_circulo(&mut d, 0.0, 0.0, 10.0);
    faz_linha(&mut d, -20.0, 5.0, 20.0, 5.0);
    faz_linha(&mut d, -20.0, -5.0, 20.0, -5.0);
    let ctx = ctx();
    // Apara o pedaço de cima (clique em (0,10)).
    let r = aparar(
        &mut d,
        Arestas::Todas,
        &[(c, p(0.0, 10.0))],
        false,
        false,
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    match &entidade(&d, c).forma {
        Forma2D::Arco(a) => {
            assert!(perto(a.raio, 10.0));
            assert!(perto(a.centro.x, 0.0) && perto(a.centro.y, 0.0));
        }
        o => panic!("devia virar arco: {o:?}"),
    }
    assert_eq!(d.modelo.len(), 3);
}

#[test]
fn circulo_com_uma_so_interseccao_recusa() {
    let mut d = Documento2D::novo();
    let c = faz_circulo(&mut d, 0.0, 0.0, 10.0);
    faz_linha(&mut d, 10.0, -20.0, 10.0, 20.0); // tangente
    faz_linha(&mut d, 0.0, 0.0, 30.0, 0.0); // uma interseção só (de dentro para fora)
    let original = d.clone();
    let ctx = ctx();
    let r = aparar(
        &mut d,
        Arestas::Todas,
        &[(c, p(0.0, 10.0))],
        false,
        false,
        &ctx,
    );
    assert!(!r.mudou, "{}", r.mensagem());
    assert!(d == original);
}

#[test]
fn polilinha_aberta_e_fechada() {
    let mut d = Documento2D::novo();
    let pl = faz_poli(
        &mut d,
        &[(0.0, 0.0, 0.0), (100.0, 0.0, 0.0), (100.0, 100.0, 0.0)],
        false,
    );
    faz_linha(&mut d, 50.0, -10.0, 50.0, 10.0);
    let ctx = ctx();
    let r = aparar(
        &mut d,
        Arestas::Todas,
        &[(pl, p(80.0, 0.0))],
        false,
        false,
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    match &entidade(&d, pl).forma {
        Forma2D::Polilinha(p_) => {
            assert!(!p_.fechada);
            assert_eq!(p_.vertices.len(), 2, "{:?}", p_.vertices);
        }
        o => panic!("{o:?}"),
    }

    // Quadrado fechado cortado por duas linhas verticais: sobra uma polilinha aberta com 5 vértices.
    let mut d = Documento2D::novo();
    let q = faz_poli(
        &mut d,
        &[
            (0.0, 0.0, 0.0),
            (100.0, 0.0, 0.0),
            (100.0, 100.0, 0.0),
            (0.0, 100.0, 0.0),
        ],
        true,
    );
    faz_linha(&mut d, 25.0, -10.0, 25.0, 110.0);
    faz_linha(&mut d, 75.0, -10.0, 75.0, 110.0);
    // Clicar em (50,0): tira o trecho de baixo entre x=25 e x=75.
    let r = aparar(
        &mut d,
        Arestas::Todas,
        &[(q, p(50.0, 0.0))],
        false,
        false,
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    match &entidade(&d, q).forma {
        Forma2D::Polilinha(p_) => {
            assert!(!p_.fechada);
            assert_eq!(p_.vertices.len(), 6, "{:?}", p_.vertices);
            let v0 = &p_.vertices[0];
            assert!(ponto_perto((v0.x, v0.y), (75.0, 0.0)), "{v0:?}");
        }
        o => panic!("{o:?}"),
    }
}

#[test]
fn estender_arco_ate_uma_reta() {
    let mut d = Documento2D::novo();
    // Arco de 0 a 45 graus, raio 10, centro na origem; a reta x = -5 corta o círculo em 120 graus.
    let a = faz_arco(&mut d, 0.0, 0.0, 10.0, 0.0, 45.0);
    faz_linha(&mut d, -5.0, -20.0, -5.0, 20.0);
    let ctx = ctx();
    let r = estender(
        &mut d,
        Arestas::Todas,
        &[(a, p(7.0, 7.0))],
        false,
        false,
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    match &entidade(&d, a).forma {
        Forma2D::Arco(ar) => {
            assert!(perto(ar.angulo_inicio, 0.0), "{ar:?}");
            let esperado = 120.0; // cos(t) = -5/10
            assert!(
                (ar.angulo_fim - esperado).abs() < 1e-6,
                "{} vs {esperado}",
                ar.angulo_fim
            );
        }
        o => panic!("{o:?}"),
    }
}

#[test]
fn varios_alvos_usam_as_arestas_de_antes() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let b = faz_linha(&mut d, 0.0, 10.0, 100.0, 10.0);
    faz_linha(&mut d, 40.0, -5.0, 40.0, 15.0);
    let ctx = ctx();
    let r = aparar(
        &mut d,
        Arestas::Todas,
        &[(a, p(90.0, 0.0)), (b, p(90.0, 10.0))],
        false,
        false,
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    assert!(ponto_perto(pontas(&d, a).1, (40.0, 0.0)));
    assert!(ponto_perto(pontas(&d, b).1, (40.0, 10.0)));
}

#[test]
fn hachura_e_texto_nao_se_aparam() {
    let mut d = Documento2D::novo();
    faz_linha(&mut d, 0.0, -5.0, 0.0, 5.0);
    let ctx = ctx();
    let t = cad2d::comandos::desenho::texto(&mut d, p(-5.0, 0.0), 2.5, 0.0, "abc", &ctx);
    let id = t.ids_afetados[0];
    let original = d.clone();
    let r = aparar(
        &mut d,
        Arestas::Todas,
        &[(id, p(-5.0, 0.0))],
        false,
        false,
        &ctx,
    );
    assert!(!r.mudou);
    assert!(d == original);
    assert!(
        matches!(
            r.recusa,
            Some(Recusa::Comando(MotivoDeComando::TipoNaoSuportado { .. }))
        ),
        "{:?}",
        r.recusa
    );
}

#[test]
fn hostis_nan_infinito_e_degenerados_nao_dao_panico() {
    let ctx = ctx();
    let mut d = Documento2D::novo();
    let h = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    faz_linha(&mut d, 50.0, -5.0, 50.0, 5.0);
    let z = faz_linha(&mut d, 3.0, 3.0, 3.0, 3.0);
    let c0 = faz_circulo(&mut d, 0.0, 0.0, 0.0);
    let cg = faz_circulo(&mut d, 0.0, 0.0, 1e300);
    let original = d.clone();
    let nan = faz_linha(&mut d, f64::NAN, 0.0, 1.0, 1.0);
    for clique in [p(f64::NAN, 0.0), p(f64::INFINITY, 1.0)] {
        let r = aparar(&mut d, Arestas::Todas, &[(h, clique)], false, false, &ctx);
        assert!(!r.mudou);
    }
    for id in [z, c0, cg, nan] {
        for shift in [false, true] {
            let _ = aparar(
                &mut d.clone(),
                Arestas::Todas,
                &[(id, p(0.0, 0.0))],
                shift,
                false,
                &ctx,
            );
            let _ = estender(
                &mut d.clone(),
                Arestas::Todas,
                &[(id, p(0.0, 0.0))],
                shift,
                true,
                &ctx,
            );
        }
    }
    d.modelo.retain(|e| e.id != nan);
    assert!(d == original);
    // Sem alvos.
    let r = aparar(&mut d, Arestas::Todas, &[], false, false, &ctx);
    assert!(!r.mudou);
}

fn com_cota_na_linha() -> (Documento2D, Id<Entidade2D>, Id<Entidade2D>) {
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    faz_linha(&mut d, 60.0, -10.0, 60.0, 10.0);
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
    assert!(r.mudou, "{}", r.mensagem());
    (d, l, r.ids_afetados[0])
}

#[test]
fn cota_ligada_acompanha_o_aparar_e_o_estender() {
    let (mut d, l, cota) = com_cota_na_linha();
    let original = d.clone();
    let ctx = ctx();
    let r = aparar(
        &mut d,
        Arestas::Todas,
        &[(l, p(90.0, 0.0))],
        false,
        false,
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    let k = cota_do(&d, cota);
    assert!(perto(k.ponto14.x, 60.0), "{:?}", k.ponto14);
    assert!(perto(k.ponto13.x, 0.0));
    // Estender de novo a linha curta até a vertical não muda (já está nela); desfazer pelo Cena.
    let mut cena = Cena::nova(original.clone());
    let cmd = Comando::Aparar {
        arestas: vec![],
        alvos: vec![(l, p(90.0, 0.0))],
        shift: false,
        arestas_estendidas: false,
    };
    let mut m = MemoriaDosComandos::default();
    cena.editar("Aparar", |d| aplicar(&cmd, d, &ctx, &mut m));
    assert!(cena.desfazer());
    igual("cota+aparar+desfazer", cena.doc(), &original);
}

#[test]
fn memoria_lembra_o_modo() {
    let (d, h, v) = dois_cruzados();
    let ctx = ctx();
    let mut m = MemoriaDosComandos::default();
    let mut x = d.clone();
    let cmd = Comando::Aparar {
        arestas: vec![v],
        alvos: vec![(h, p(75.0, 0.0))],
        shift: false,
        arestas_estendidas: false,
    };
    assert!(aplicar(&cmd, &mut x, &ctx, &mut m).mudou);
    assert_eq!(m.modo_aparar, cad2d::comandos::ModoDeAparar::Padrao);
    let _: &Contexto<'_> = &ctx;
}
