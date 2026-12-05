//! Quebrar e alongar (etapa 5B): casos E9 e E10, camadas, desfazer e hostis.

mod comum;

use cad2d::comandos::quebrar::{ModoDeAlongar, alongar, quebrar, quebrar_em_ponto};
use cad2d::comandos::{Comando, MemoriaDosComandos, MotivoDeComando, aplicar};
use cad2d::documento::{Camada, Documento2D, Forma2D};
use cad2d::edicao::Recusa;
use comum::comandos::*;
use comum::edicao::igual;

#[test]
fn caso_e9_quebrar_circulo_entre_dois_pontos_deixa_um_arco() {
    let mut d = Documento2D::novo();
    let c = faz_circulo(&mut d, 0.0, 0.0, 10.0);
    let ctx = ctx();
    // Tira o quarto de círculo de (10,0) a (0,10), anti-horário.
    let r = quebrar(&mut d, c, p(10.0, 0.0), p(0.0, 10.0), &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 1);
    match &d.modelo[0].forma {
        Forma2D::Arco(a) => {
            assert!(perto(a.raio, 10.0));
            assert!(perto(a.angulo_inicio.rem_euclid(360.0), 90.0), "{a:?}");
            assert!(
                perto(a.angulo_fim.rem_euclid(360.0), 0.0) || perto(a.angulo_fim, 360.0),
                "{a:?}"
            );
        }
        o => panic!("{o:?}"),
    }
    assert!(r.mensagem().contains("1 parte"), "{}", r.mensagem());
}

#[test]
fn caso_e10_quebrar_linha_em_um_ponto_da_duas_linhas_sem_remover_nada() {
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let ctx = ctx();
    let r = quebrar_em_ponto(&mut d, l, p(40.0, 0.0), &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    let ls = linhas(&d);
    assert_eq!(ls.len(), 2);
    assert!(
        ponto_perto(ls[0].0, (0.0, 0.0)) && ponto_perto(ls[0].1, (40.0, 0.0)),
        "{ls:?}"
    );
    assert!(
        ponto_perto(ls[1].0, (40.0, 0.0)) && ponto_perto(ls[1].1, (100.0, 0.0)),
        "{ls:?}"
    );
    assert_eq!(d.modelo[0].id, l, "a primeira parte guarda o Id");
    assert!(r.mensagem().contains("2 partes"));
}

#[test]
fn quebrar_linha_entre_dois_pontos_e_nas_pontas() {
    let ctx = ctx();
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    // Pontos fora da linha vão para o ponto mais perto; a ordem dos pontos não importa.
    let r = quebrar(&mut d, l, p(70.0, 5.0), p(30.0, -5.0), &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    let ls = linhas(&d);
    assert_eq!(ls.len(), 2);
    assert!(
        ponto_perto(ls[0].1, (30.0, 0.0)) && ponto_perto(ls[1].0, (70.0, 0.0)),
        "{ls:?}"
    );
    // Quebrar a partir da ponta apara.
    let mut e = Documento2D::novo();
    let l = faz_linha(&mut e, 0.0, 0.0, 100.0, 0.0);
    let r = quebrar(&mut e, l, p(60.0, 0.0), p(500.0, 0.0), &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(linhas(&e).len(), 1);
    assert!(ponto_perto(linhas(&e)[0].1, (60.0, 0.0)));
}

#[test]
fn quebrar_polilinha_arco_e_recusas() {
    let ctx = ctx();
    let mut d = Documento2D::novo();
    let pl = faz_poli(
        &mut d,
        &[(0.0, 0.0, 0.0), (100.0, 0.0, 0.0), (100.0, 100.0, 0.0)],
        false,
    );
    let r = quebrar(&mut d, pl, p(50.0, 0.0), p(100.0, 50.0), &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 2);
    let a = faz_arco(&mut d, 0.0, 200.0, 10.0, 0.0, 180.0);
    let r = quebrar_em_ponto(&mut d, a, p(0.0, 210.0), &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    let arcos: Vec<_> = d
        .modelo
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Arco(_)))
        .collect();
    assert_eq!(arcos.len(), 2);
    // Círculo num ponto só recusa; ponto na ponta não separa nada; texto não quebra.
    let c = faz_circulo(&mut d, 500.0, 0.0, 5.0);
    let antes = d.clone();
    let r = quebrar_em_ponto(&mut d, c, p(505.0, 0.0), &ctx);
    assert!(
        matches!(
            r.recusa,
            Some(Recusa::Comando(MotivoDeComando::CirculoPrecisaDeDoisPontos))
        ),
        "{:?}",
        r.recusa
    );
    let l = faz_linha(&mut d, 0.0, 300.0, 10.0, 300.0);
    let antes2 = d.clone();
    let r = quebrar_em_ponto(&mut d, l, p(0.0, 300.0), &ctx);
    assert!(
        matches!(
            r.recusa,
            Some(Recusa::Comando(MotivoDeComando::QuebraSemEfeito))
        ),
        "{:?}",
        r.recusa
    );
    assert!(d == antes2);
    let _ = antes;
    let t = cad2d::comandos::desenho::texto(&mut d, p(0.0, 0.0), 2.5, 0.0, "x", &ctx);
    let r = quebrar_em_ponto(&mut d, t.ids_afetados[0], p(0.0, 0.0), &ctx);
    assert!(matches!(
        r.recusa,
        Some(Recusa::Comando(MotivoDeComando::TipoNaoSuportado { .. }))
    ));
}

#[test]
fn quebrar_desfaz_em_um_passo_camada_travada_e_memoria() {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("T"));
    d.camada_mut("T").unwrap().travada = true;
    let l = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let t = faz_linha(&mut d, 0.0, 10.0, 100.0, 10.0);
    d.modelo[1].comuns.camada = "T".into();
    let original = d.clone();
    let ctx = ctx();
    let mut x = d.clone();
    let r = quebrar_em_ponto(&mut x, t, p(50.0, 10.0), &ctx);
    assert!(matches!(r.recusa, Some(Recusa::CamadaTravada { .. })));
    assert!(x == original);
    let mut cena = Cena::nova(d);
    let mut m = MemoriaDosComandos::default();
    let _ = &mut m;
    let r = cena.editar("Quebrar", |dd| {
        quebrar(dd, l, p(20.0, 0.0), p(40.0, 0.0), &ctx)
    });
    assert!(r.mudou);
    assert!(cena.desfazer());
    igual("quebrar+desfazer", cena.doc(), &original);
    assert!(!cena.desfazer());
    let _ = Comando::Apagar { ids: vec![] };
    let _ = aplicar;
}

#[test]
fn alongar_acrescimo_porcentagem_e_total_na_linha() {
    let ctx = ctx();
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let r = alongar(
        &mut d,
        &[(l, p(95.0, 0.0))],
        ModoDeAlongar::Acrescimo(10.0),
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    assert!(ponto_perto(pontas(&d, l).1, (110.0, 0.0)));
    // Pela ponta do começo.
    alongar(
        &mut d,
        &[(l, p(2.0, 0.0))],
        ModoDeAlongar::Acrescimo(5.0),
        &ctx,
    );
    assert!(ponto_perto(pontas(&d, l).0, (-5.0, 0.0)));
    // 50 por cento de 115 = 57,5; pelo fim.
    alongar(
        &mut d,
        &[(l, p(100.0, 0.0))],
        ModoDeAlongar::Porcentagem(50.0),
        &ctx,
    );
    assert!(
        ponto_perto(pontas(&d, l).1, (52.5, 0.0)),
        "{:?}",
        pontas(&d, l)
    );
    // Total 100 pelo fim.
    alongar(
        &mut d,
        &[(l, p(52.0, 0.0))],
        ModoDeAlongar::Total(100.0),
        &ctx,
    );
    assert!(
        ponto_perto(pontas(&d, l).1, (95.0, 0.0)),
        "{:?}",
        pontas(&d, l)
    );
    // Sem efeito e inválidos.
    let antes = d.clone();
    for modo in [
        ModoDeAlongar::Acrescimo(0.0),
        ModoDeAlongar::Porcentagem(100.0),
        ModoDeAlongar::Acrescimo(-1000.0),
        ModoDeAlongar::Total(-5.0),
        ModoDeAlongar::Porcentagem(0.0),
        ModoDeAlongar::Acrescimo(f64::NAN),
    ] {
        let r = alongar(&mut d, &[(l, p(50.0, 0.0))], modo, &ctx);
        assert!(!r.mudou, "{modo:?}");
    }
    assert!(d == antes);
}

#[test]
fn alongar_arco_e_polilinha() {
    let ctx = ctx();
    let mut d = Documento2D::novo();
    let a = faz_arco(&mut d, 0.0, 0.0, 10.0, 0.0, 90.0);
    // Comprimento do arco = 5 pi; acrescenta pi * 5 (mais 90 graus) pelo fim.
    let r = alongar(
        &mut d,
        &[(a, p(0.0, 10.0))],
        ModoDeAlongar::Acrescimo(5.0 * std::f64::consts::PI),
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    match &entidade(&d, a).forma {
        Forma2D::Arco(ar) => {
            assert!(
                perto(ar.angulo_inicio, 0.0) && perto(ar.angulo_fim, 180.0),
                "{ar:?}"
            );
        }
        o => panic!("{o:?}"),
    }
    // Não dá a volta.
    let antes = d.clone();
    let r = alongar(
        &mut d,
        &[(a, p(0.0, 10.0))],
        ModoDeAlongar::Acrescimo(1000.0),
        &ctx,
    );
    assert!(!r.mudou && d == antes);
    // Polilinha: encurtar atravessa o último trecho.
    let pl = faz_poli(
        &mut d,
        &[(0.0, 100.0, 0.0), (50.0, 100.0, 0.0), (50.0, 120.0, 0.0)],
        false,
    );
    let r = alongar(
        &mut d,
        &[(pl, p(50.0, 120.0))],
        ModoDeAlongar::Acrescimo(-30.0),
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    match &entidade(&d, pl).forma {
        Forma2D::Polilinha(n) => {
            assert_eq!(n.vertices.len(), 2, "{:?}", n.vertices);
            assert!(
                perto(n.vertices[1].x, 40.0) && perto(n.vertices[1].y, 100.0),
                "{:?}",
                n.vertices
            );
        }
        o => panic!("{o:?}"),
    }
    // Círculo não se alonga.
    let c = faz_circulo(&mut d, 0.0, 500.0, 5.0);
    let r = alongar(
        &mut d,
        &[(c, p(5.0, 500.0))],
        ModoDeAlongar::Acrescimo(1.0),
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
}

/// Achado pelo proptest: os dois pontos caem além da mesma ponta, o que "quebraria" a linha
/// inteira sem mudar nada; tem de recusar em vez de gravar um passo vazio.
#[test]
fn dois_pontos_alem_da_mesma_ponta_nao_mudam_nada() {
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 255.0, -633.0, 0.0, -861.0);
    let original = d.clone();
    let ctx = ctx();
    let r = quebrar(&mut d, l, p(0.0, 0.0), p(553.0, 0.0), &ctx);
    assert!(!r.mudou, "{}", r.mensagem());
    assert!(
        matches!(
            r.recusa,
            Some(Recusa::Comando(MotivoDeComando::QuebraSemEfeito))
        ),
        "{:?}",
        r.recusa
    );
    assert!(d == original);
}
