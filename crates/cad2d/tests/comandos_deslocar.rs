//! Deslocar / offset (etapa 5B): caso E3, círculo, arco, polilinha, camadas, múltiplo, passando
//! por ponto, desfazer em um passo e propriedades (ida e volta).

mod comum;

use cad2d::comandos::deslocar::{Distancia, OpcoesDeDeslocar, deslocar};
use cad2d::comandos::{Comando, MemoriaDosComandos, MotivoDeComando, aplicar};
use cad2d::documento::{Camada, Documento2D, Entidade2D, Forma2D, Id};
use cad2d::edicao::Recusa;
use comum::comandos::*;
use comum::edicao::igual;
use proptest::prelude::*;
use std::f64::consts::FRAC_PI_2;

fn padrao() -> OpcoesDeDeslocar {
    OpcoesDeDeslocar::default()
}

#[test]
fn caso_e3_deslocar_linha_18_para_cima() {
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let ctx = ctx();
    let r = deslocar(
        &mut d,
        l,
        Distancia::Fixa(18.0),
        &[p(50.0, 40.0)],
        padrao(),
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), 2);
    let (a, b) = pontas(&d, r.ids_afetados[0]);
    assert!(
        ponto_perto(a, (0.0, 18.0)) && ponto_perto(b, (100.0, 18.0)),
        "{a:?} {b:?}"
    );
    // Para baixo.
    let r = deslocar(
        &mut d,
        l,
        Distancia::Fixa(18.0),
        &[p(50.0, -3.0)],
        padrao(),
        &ctx,
    );
    let (a, b) = pontas(&d, r.ids_afetados[0]);
    assert!(ponto_perto(a, (0.0, -18.0)) && ponto_perto(b, (100.0, -18.0)));
    // A origem não mudou.
    assert!(ponto_perto(pontas(&d, l).0, (0.0, 0.0)));
}

#[test]
fn camada_da_origem_ou_camada_atual() {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("PAREDES"));
    d.camadas.push(Camada::nova("AUX"));
    let l = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    d.modelo[0].comuns.camada = "PAREDES".into();
    d.camada_atual = Some("AUX".into());
    let ctx = ctx();
    let r = deslocar(
        &mut d,
        l,
        Distancia::Fixa(5.0),
        &[p(0.0, 1.0)],
        padrao(),
        &ctx,
    );
    assert_eq!(camada_da(&d, r.ids_afetados[0]), "PAREDES");
    let o = OpcoesDeDeslocar {
        camada_da_origem: false,
        ..padrao()
    };
    let r = deslocar(&mut d, l, Distancia::Fixa(5.0), &[p(0.0, 1.0)], o, &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(camada_da(&d, r.ids_afetados[0]), "AUX");
}

#[test]
fn passando_por_um_ponto_e_multiplo() {
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let ctx = ctx();
    let r = deslocar(
        &mut d,
        l,
        Distancia::Passando(p(30.0, -7.0)),
        &[],
        padrao(),
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    let (a, _) = pontas(&d, r.ids_afetados[0]);
    assert!(perto(a.1, -7.0));
    // Múltiplo: três cliques do mesmo lado dão 5, 10, 15.
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let r = deslocar(
        &mut d,
        l,
        Distancia::Fixa(5.0),
        &[p(0.0, 1.0), p(0.0, 100.0), p(0.0, 100.0)],
        padrao(),
        &ctx,
    );
    assert!(r.mudou);
    let ys: Vec<f64> = linhas(&d).iter().map(|l| l.0.1).collect();
    assert_eq!(ys.len(), 4);
    for (k, y) in ys.iter().enumerate() {
        assert!(perto(*y, 5.0 * k as f64), "{ys:?}");
    }
    // Um passo no desfazer.
    let mut d2 = Documento2D::novo();
    let l2 = faz_linha(&mut d2, 0.0, 0.0, 100.0, 0.0);
    let original = d2.clone();
    let mut cena = Cena::nova(d2);
    cena.editar("Deslocar", |d| {
        deslocar(
            d,
            l2,
            Distancia::Fixa(5.0),
            &[p(0.0, 1.0), p(0.0, 9.0)],
            padrao(),
            &ctx,
        )
    });
    assert_eq!(cena.doc().modelo.len(), 3);
    assert!(cena.desfazer());
    igual("deslocar+desfazer", cena.doc(), &original);
    assert!(!cena.desfazer());
}

#[test]
fn ponto_sobre_o_objeto_e_distancia_invalida_recusam() {
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let original = d.clone();
    let ctx = ctx();
    for (dist, lados) in [
        (Distancia::Fixa(5.0), vec![p(50.0, 0.0)]),
        (Distancia::Fixa(0.0), vec![p(50.0, 1.0)]),
        (Distancia::Fixa(-3.0), vec![p(50.0, 1.0)]),
        (Distancia::Fixa(f64::NAN), vec![p(50.0, 1.0)]),
        (Distancia::Fixa(5.0), vec![]),
        (Distancia::Fixa(5.0), vec![p(f64::INFINITY, 1.0)]),
        (Distancia::Passando(p(50.0, 0.0)), vec![]),
    ] {
        let r = deslocar(&mut d, l, dist, &lados, padrao(), &ctx);
        assert!(!r.mudou && r.recusa.is_some(), "{dist:?} {lados:?}");
        assert!(d == original);
    }
}

#[test]
fn circulo_cresce_encolhe_e_some() {
    let mut d = Documento2D::novo();
    let c = faz_circulo(&mut d, 5.0, 5.0, 10.0);
    let ctx = ctx();
    let r = deslocar(
        &mut d,
        c,
        Distancia::Fixa(4.0),
        &[p(100.0, 5.0)],
        padrao(),
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    match &entidade(&d, r.ids_afetados[0]).forma {
        Forma2D::Circulo(n) => assert!(perto(n.raio, 14.0) && perto(n.centro.x, 5.0)),
        o => panic!("{o:?}"),
    }
    let r = deslocar(
        &mut d,
        c,
        Distancia::Fixa(4.0),
        &[p(5.0, 6.0)],
        padrao(),
        &ctx,
    );
    match &entidade(&d, r.ids_afetados[0]).forma {
        Forma2D::Circulo(n) => assert!(perto(n.raio, 6.0)),
        o => panic!("{o:?}"),
    }
    let antes = d.clone();
    let r = deslocar(
        &mut d,
        c,
        Distancia::Fixa(10.0),
        &[p(5.0, 6.0)],
        padrao(),
        &ctx,
    );
    assert!(!r.mudou);
    assert!(
        matches!(
            r.recusa,
            Some(Recusa::Comando(MotivoDeComando::DeslocamentoSome))
        ),
        "{:?}",
        r.recusa
    );
    assert!(d == antes);
}

#[test]
fn arco_muda_de_raio_e_mantem_os_angulos() {
    let mut d = Documento2D::novo();
    let a = faz_arco(&mut d, 0.0, 0.0, 10.0, 20.0, 110.0);
    let ctx = ctx();
    let r = deslocar(
        &mut d,
        a,
        Distancia::Fixa(3.0),
        &[p(0.0, 0.5)],
        padrao(),
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    match &entidade(&d, r.ids_afetados[0]).forma {
        Forma2D::Arco(n) => {
            assert!(perto(n.raio, 7.0), "{n:?}");
            assert!(
                perto(n.angulo_inicio, 20.0) && perto(n.angulo_fim, 110.0),
                "{n:?}"
            );
        }
        o => panic!("{o:?}"),
    }
}

#[test]
fn polilinha_retangulo_para_dentro_e_para_fora() {
    let mut d = Documento2D::novo();
    let q = faz_poli(
        &mut d,
        &[
            (0.0, 0.0, 0.0),
            (100.0, 0.0, 0.0),
            (100.0, 50.0, 0.0),
            (0.0, 50.0, 0.0),
        ],
        true,
    );
    let ctx = ctx();
    let r = deslocar(
        &mut d,
        q,
        Distancia::Fixa(5.0),
        &[p(50.0, 25.0)],
        padrao(),
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    match &entidade(&d, r.ids_afetados[0]).forma {
        Forma2D::Polilinha(pl) => {
            assert!(pl.fechada);
            assert_eq!(pl.vertices.len(), 4);
            let xs: Vec<f64> = pl.vertices.iter().map(|v| v.x).collect();
            let ys: Vec<f64> = pl.vertices.iter().map(|v| v.y).collect();
            assert!(
                xs.iter().all(|x| perto(*x, 5.0) || perto(*x, 95.0)),
                "{xs:?}"
            );
            assert!(
                ys.iter().all(|y| perto(*y, 5.0) || perto(*y, 45.0)),
                "{ys:?}"
            );
        }
        o => panic!("{o:?}"),
    }
    let r = deslocar(
        &mut d,
        q,
        Distancia::Fixa(5.0),
        &[p(-50.0, 25.0)],
        padrao(),
        &ctx,
    );
    match &entidade(&d, r.ids_afetados[0]).forma {
        Forma2D::Polilinha(pl) => {
            let xs: Vec<f64> = pl.vertices.iter().map(|v| v.x).collect();
            assert!(
                xs.iter().all(|x| perto(*x, -5.0) || perto(*x, 105.0)),
                "{xs:?}"
            );
        }
        o => panic!("{o:?}"),
    }
    // Para dentro além da metade da largura: some.
    let antes = d.clone();
    let r = deslocar(
        &mut d,
        q,
        Distancia::Fixa(30.0),
        &[p(50.0, 25.0)],
        padrao(),
        &ctx,
    );
    assert!(!r.mudou, "{}", r.mensagem());
    assert!(d == antes);
}

#[test]
fn polilinha_aberta_com_cotovelo_e_com_arco() {
    let mut d = Documento2D::novo();
    let a = faz_poli(
        &mut d,
        &[(0.0, 0.0, 0.0), (100.0, 0.0, 0.0), (100.0, 100.0, 0.0)],
        false,
    );
    let ctx = ctx();
    // Para a esquerda do sentido (o lado de cima/esquerda do cotovelo): canto em (90, 10)
    let r = deslocar(
        &mut d,
        a,
        Distancia::Fixa(10.0),
        &[p(50.0, 50.0)],
        padrao(),
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    match &entidade(&d, r.ids_afetados[0]).forma {
        Forma2D::Polilinha(pl) => {
            assert_eq!(pl.vertices.len(), 3);
            assert!(ponto_perto(
                (pl.vertices[0].x, pl.vertices[0].y),
                (0.0, 10.0)
            ));
            assert!(ponto_perto(
                (pl.vertices[1].x, pl.vertices[1].y),
                (90.0, 10.0)
            ));
            assert!(ponto_perto(
                (pl.vertices[2].x, pl.vertices[2].y),
                (90.0, 100.0)
            ));
        }
        o => panic!("{o:?}"),
    }
    // Com um arco de meia-volta no meio: o raio muda e as pontas continuam ligadas.
    let b = faz_poli(
        &mut d,
        &[
            (0.0, 200.0, 0.0),
            (50.0, 200.0, 1.0),
            (50.0, 300.0, 0.0),
            (0.0, 300.0, 0.0),
        ],
        false,
    );
    let r = deslocar(
        &mut d,
        b,
        Distancia::Fixa(5.0),
        &[p(200.0, 250.0)],
        padrao(),
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    match &entidade(&d, r.ids_afetados[0]).forma {
        Forma2D::Polilinha(pl) => assert_eq!(pl.vertices.len(), 4, "{:?}", pl.vertices),
        o => panic!("{o:?}"),
    }
}

#[test]
fn camadas_travada_desligada_e_apagar_origem() {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("TRAVADA"));
    d.camadas.push(Camada::nova("OFF"));
    d.camada_mut("TRAVADA").unwrap().travada = true;
    d.camada_mut("OFF").unwrap().ligada = false;
    let a = faz_linha(&mut d, 0.0, 0.0, 10.0, 0.0);
    let b = faz_linha(&mut d, 0.0, 50.0, 10.0, 50.0);
    d.modelo[0].comuns.camada = "TRAVADA".into();
    d.modelo[1].comuns.camada = "OFF".into();
    let ctx = ctx();
    // Travada serve de origem se não apaga: a cópia fica na camada travada (herdada).
    let r = deslocar(
        &mut d,
        a,
        Distancia::Fixa(2.0),
        &[p(0.0, 1.0)],
        padrao(),
        &ctx,
    );
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(camada_da(&d, r.ids_afetados[0]), "TRAVADA");
    // Apagando a origem, recusa.
    let antes = d.clone();
    let o = OpcoesDeDeslocar {
        apagar_origem: true,
        ..padrao()
    };
    let r = deslocar(&mut d, a, Distancia::Fixa(2.0), &[p(0.0, 1.0)], o, &ctx);
    assert!(
        matches!(r.recusa, Some(Recusa::CamadaTravada { .. })),
        "{:?}",
        r.recusa
    );
    assert!(d == antes);
    // Desligada nunca.
    let r = deslocar(
        &mut d,
        b,
        Distancia::Fixa(2.0),
        &[p(0.0, 51.0)],
        padrao(),
        &ctx,
    );
    assert!(!r.mudou && d == antes);
    // Apagar a origem livre.
    let mut e = Documento2D::novo();
    let l = faz_linha(&mut e, 0.0, 0.0, 10.0, 0.0);
    let r = deslocar(&mut e, l, Distancia::Fixa(2.0), &[p(0.0, 1.0)], o, &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(e.modelo.len(), 1);
    assert!(ponto_perto(pontas(&e, e.modelo[0].id).0, (0.0, 2.0)));
}

#[test]
fn texto_nao_se_desloca() {
    let mut d = Documento2D::novo();
    let ctx = ctx();
    let r = cad2d::comandos::desenho::texto(&mut d, p(0.0, 0.0), 2.5, 0.0, "x", &ctx);
    let id = r.ids_afetados[0];
    let r = deslocar(
        &mut d,
        id,
        Distancia::Fixa(2.0),
        &[p(0.0, 1.0)],
        padrao(),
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

#[test]
fn memoria_lembra_a_distancia() {
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 0.0, 0.0, 10.0, 0.0);
    let ctx = ctx();
    let mut m = MemoriaDosComandos::default();
    let cmd = Comando::Deslocar {
        origem: l,
        distancia: Distancia::Fixa(18.0),
        lados: vec![p(0.0, 1.0)],
        opcoes: padrao(),
    };
    assert!(aplicar(&cmd, &mut d, &ctx, &mut m).mudou);
    assert_eq!(m.distancia_deslocamento, Some(18.0));
    let linha = cad2d::comandos::NomeDoComando::Deslocar.pedidos(&m)[0].formatar();
    assert_eq!(
        linha,
        "Distância de deslocamento ou [Passando/Apagar/Camada] <18>:"
    );
}

#[test]
fn hostis_sem_panico() {
    let ctx = ctx();
    let mut d = Documento2D::novo();
    let z = faz_linha(&mut d, 1.0, 1.0, 1.0, 1.0);
    let g = faz_circulo(&mut d, 0.0, 0.0, 1e300);
    let c0 = faz_circulo(&mut d, 0.0, 0.0, 0.0);
    let b = faz_poli(
        &mut d,
        &[
            (0.0, 0.0, 1e12),
            (10.0, 0.0, 0.0),
            (10.0, 10.0, f64::INFINITY),
        ],
        true,
    );
    let a360 = faz_arco(&mut d, 0.0, 0.0, 5.0, 0.0, 360.0);
    for id in [z, g, c0, b, a360] {
        for dist in [1e-300, 1.0, 1e300, f64::MAX] {
            let _ = deslocar(
                &mut d.clone(),
                id,
                Distancia::Fixa(dist),
                &[p(1.0, 1.0), p(-1.0, 3.0)],
                padrao(),
                &ctx,
            );
        }
        let _ = deslocar(
            &mut d.clone(),
            id,
            Distancia::Passando(p(2.0, 2.0)),
            &[],
            padrao(),
            &ctx,
        );
    }
}

proptest! {
    /// Deslocar para um lado e depois, o resultado, para o lado de volta devolve a origem
    /// (círculo e retângulo convexo; a distância cabe).
    #[test]
    fn ida_e_volta_do_circulo_e_do_retangulo(
        cx in -500.0f64..500.0, cy in -500.0f64..500.0,
        r in 5.0f64..300.0, w in 20.0f64..400.0, h in 20.0f64..400.0,
        frac in 0.01f64..0.4, fora in any::<bool>(),
    ) {
        let ctx = ctx();
        let mut d = Documento2D::novo();
        let c = faz_circulo(&mut d, cx, cy, r);
        let q = faz_poli(&mut d, &[(cx, cy, 0.0), (cx + w, cy, 0.0), (cx + w, cy + h, 0.0), (cx, cy + h, 0.0)], true);
        let dist = frac * r.min(w).min(h);
        for (id, dentro, longe) in [
            (c, p(cx, cy), p(cx + 10.0 * r, cy)),
            (q, p(cx + w / 2.0, cy + h / 2.0), p(cx - 10.0 * w, cy)),
        ] {
            let lado = if fora { longe } else { dentro };
            let r1 = deslocar(&mut d, id, Distancia::Fixa(dist), &[lado], padrao(), &ctx);
            prop_assert!(r1.mudou, "{}", r1.mensagem());
            let novo = r1.ids_afetados[0];
            // Volta: o lado contrário em relação ao novo objeto.
            let volta = if fora { dentro } else { longe };
            let r2 = deslocar(&mut d, novo, Distancia::Fixa(dist), &[volta], padrao(), &ctx);
            prop_assert!(r2.mudou, "{}", r2.mensagem());
            let ultimo = r2.ids_afetados[0];
            match (&entidade(&d, id).forma, &entidade(&d, ultimo).forma) {
                (Forma2D::Circulo(a), Forma2D::Circulo(b)) => {
                    prop_assert!((a.raio - b.raio).abs() < 1e-6 && (a.centro.x - b.centro.x).abs() < 1e-6);
                }
                (Forma2D::Polilinha(a), Forma2D::Polilinha(b)) => {
                    prop_assert_eq!(a.vertices.len(), b.vertices.len());
                    for (u, v) in a.vertices.iter().zip(&b.vertices) {
                        prop_assert!((u.x - v.x).abs() < 1e-6 && (u.y - v.y).abs() < 1e-6, "{u:?} {v:?}");
                    }
                }
                (x, y) => prop_assert!(false, "{x:?} {y:?}"),
            }
        }
    }
}

#[allow(dead_code)]
fn _usa(_: Id<Entidade2D>) {}

/// M16 (revisão do PR 38): canto externo entre dois arcos cujos deslocados não se cruzam. A
/// junta era uma reta entre as pontas, que passa a `d cos(θ/2)` do vértice (0,655 com d = 1,66,
/// giro de 134 graus); agora é o arco de raio `d` centrado no vértice, a `d` exatos do original.
#[test]
fn m16_canto_externo_entre_arcos_que_nao_se_cruzam_fica_a_distancia_d() {
    use cad2d::comandos::deslocar::deslocar_caminho;
    use cad2d::comandos::geo::Caminho;
    use cad2d::documento::Polilinha;
    let r = 16.0f64;
    let d = 1.66;
    let giro = 134f64.to_radians();
    // O vértice na origem; o primeiro arco chega a ele com a tangente em +X e curva à esquerda
    // (centro em (0, r)); o segundo sai dele girado 134 graus para a direita e curva à esquerda.
    let varre = 60f64.to_radians();
    let bojo = (varre / 4.0).tan();
    let c1 = (0.0, r);
    let inicio1 = (
        c1.0 + r * (-FRAC_PI_2 - varre).cos(),
        c1.1 + r * (-FRAC_PI_2 - varre).sin(),
    );
    let t_saida = -giro;
    let c2 = (r * (-t_saida.sin()), r * t_saida.cos());
    let a_ini2 = (0.0 - c2.1).atan2(0.0 - c2.0);
    let fim2 = (
        c2.0 + r * (a_ini2 + varre).cos(),
        c2.1 + r * (a_ini2 + varre).sin(),
    );
    let mut pl = Polilinha::default();
    pl.acrescentar(inicio1.0, inicio1.1, bojo);
    pl.acrescentar(0.0, 0.0, bojo);
    pl.acrescentar(fim2.0, fim2.1, 0.0);
    let original = Caminho::de_forma(&Forma2D::Polilinha(pl))
        .expect("caminho")
        .0;
    // Os deslocados (círculos de raio r - d) não se tocam: é o caso da revisão.
    let centros = ((c1.0 - c2.0).hypot(c1.1 - c2.1), 2.0 * (r - d));
    assert!(
        centros.0 > centros.1,
        "o caso precisa ser o dos círculos que não se cruzam"
    );
    let novo = deslocar_caminho(&original, d).expect("desloca");
    assert_eq!(
        novo.trechos.len(),
        3,
        "arco, junta e arco: {:?}",
        novo.trechos
    );
    // Toda amostra do resultado fica a pelo menos d do original (a menos de erro numérico) e a
    // junta, a exatamente d.
    let n = novo.trechos.len() as f64;
    let mut menor = f64::INFINITY;
    let mut k = 0.0;
    while k < n {
        let q = novo.ponto_em(k);
        let (_, _, dist) = original.mais_proximo(q).expect("distância");
        menor = menor.min(dist);
        k += 0.01;
    }
    assert!(
        menor >= d - 1e-6,
        "ponto do resultado a {menor} do original (d = {d})"
    );
    let junta = novo.trechos[1];
    let a = junta.arco().expect("a junta é um arco");
    assert!((a.r - d).abs() < 1e-6, "raio da junta {}", a.r);
    assert!(
        a.c.x.abs() < 1e-6 && a.c.y.abs() < 1e-6,
        "centro da junta {:?}",
        a.c
    );
}
