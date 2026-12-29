//! Mover, copiar, girar, escalar, espelhar e arranjos (etapa 5B), com camadas travadas, cotas
//! ligadas, desfazer em um passo e o caso E14.

mod comum;

use cad2d::comandos::movimento::*;
use cad2d::comandos::{Contexto, MotivoDeComando, desenho};
use cad2d::documento::{Camada, Documento2D, Entidade2D, Forma2D, Id, Texto, Vetor3D};
use cad2d::edicao::Recusa;
use comum::comandos::*;
use comum::edicao::igual;

fn com_cota_ligada() -> (Documento2D, Id<Entidade2D>, Id<Entidade2D>) {
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let ctx = ctx();
    let r = desenho::cota_alinhada(
        &mut d,
        desenho::PontoDaCota {
            ponto: p(0.0, 0.0),
            entidade: Some(l),
            objeto: None,
        },
        desenho::PontoDaCota {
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

/// Aplica `op` à linha e confere que a cota acompanhou: as origens são as pontas novas, a medida
/// é o comprimento novo, o desenho foi refeito, e um desfazer volta tudo.
fn cota_acompanha(
    nome: &str,
    op: impl FnOnce(&mut Documento2D, Id<Entidade2D>, &Contexto<'_>) -> cad2d::edicao::ResultadoEdicao,
) {
    let (d, l, cota) = com_cota_ligada();
    let original = d.clone();
    let ctx = ctx();
    let mut c = Cena::nova(d);
    let r = c.editar(nome, |d| op(d, l, &ctx));
    assert!(r.mudou, "{nome}: {}", r.mensagem());
    let (a, b) = pontas(c.doc(), l);
    let k = cota_do(c.doc(), cota);
    assert!(
        ponto_perto((k.ponto13.x, k.ponto13.y), a) && ponto_perto((k.ponto14.x, k.ponto14.y), b),
        "{nome}: origens {:?} {:?} x linha {a:?} {b:?}",
        (k.ponto13.x, k.ponto13.y),
        (k.ponto14.x, k.ponto14.y)
    );
    let comprimento = (b.0 - a.0).hypot(b.1 - a.1);
    assert!(perto(k.medida, comprimento), "{nome}: medida {}", k.medida);
    assert!(!k.desatualizada, "{nome}: cota desatualizada");
    assert!(
        r.mensagem().contains("1 cota ligada foi refeita"),
        "{nome}: {}",
        r.mensagem()
    );
    assert!(c.desfazer(), "{nome}: desfazer");
    igual(nome, c.doc(), &original);
    assert!(!c.desfazer() || c.doc() == &original, "{nome}: um passo só");
}

#[test]
fn cota_ligada_acompanha_mover() {
    cota_acompanha("mover", |d, l, ctx| {
        mover(d, &[l], p(0.0, 0.0), p(10.0, 5.0), ctx)
    });
}

#[test]
fn cota_ligada_acompanha_girar() {
    cota_acompanha("girar", |d, l, ctx| {
        girar(d, &[l], p(0.0, 0.0), 90.0, false, ctx)
    });
}

#[test]
fn cota_ligada_acompanha_escalar() {
    cota_acompanha("escalar", |d, l, ctx| {
        escalar(d, &[l], p(0.0, 0.0), 2.0, false, ctx)
    });
}

#[test]
fn cota_ligada_acompanha_espelhar() {
    cota_acompanha("espelhar", |d, l, ctx| {
        espelhar(d, &[l], p(0.0, 0.0), p(0.0, 1.0), true, true, ctx)
    });
}

#[test]
fn cota_sem_ligacao_acompanha_pela_posicao() {
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
    let n = cad2d::cotas::nova_cota_alinhada(
        &mut d,
        (0.0, 0.0),
        (100.0, 0.0),
        (50.0, 20.0),
        "Standard",
    )
    .unwrap();
    assert!(cota_do(&d, n.id).ligacoes[0].entidade.is_none());
    let ctx = ctx();
    let r = mover(&mut d, &[l], p(0.0, 0.0), p(7.0, 3.0), &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    let k = cota_do(&d, n.id);
    assert!(perto(k.ponto13.x, 7.0) && perto(k.ponto14.x, 107.0) && perto(k.ponto14.y, 3.0));
}

#[test]
fn cota_selecionada_com_a_linha_anda_junto_e_sozinha_perde_a_ligacao() {
    let (d, l, cota) = com_cota_ligada();
    let ctx = ctx();
    // As duas juntas: a cota anda (translação) e continua ligada.
    let mut a = d.clone();
    let r = mover(&mut a, &[l, cota], p(0.0, 0.0), p(10.0, 10.0), &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    let k = cota_do(&a, cota);
    assert!(perto(k.ponto13.x, 10.0) && perto(k.ponto13.y, 10.0));
    assert_eq!(k.ligacoes[0].entidade, Some(l));
    assert!(!k.desatualizada);
    // Só a cota: anda e solta a ligação (a linha não anda).
    let mut b = d.clone();
    let r = mover(&mut b, &[cota], p(0.0, 0.0), p(0.0, 30.0), &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    let k = cota_do(&b, cota);
    assert!(perto(k.ponto13.y, 30.0));
    assert!(k.ligacoes.iter().all(|l| l.entidade.is_none()));
    assert_eq!(pontas(&b, l), ((0.0, 0.0), (100.0, 0.0)));
}

#[test]
fn sem_ganchos_de_cota_recusa_e_documento_igual() {
    let (d, l, _) = com_cota_ligada();
    let mut a = d.clone();
    let ctx = ctx_sem_cotas();
    let r = mover(&mut a, &[l], p(0.0, 0.0), p(1.0, 1.0), &ctx);
    assert!(!r.mudou);
    assert!(matches!(
        r.recusa,
        Some(Recusa::CotaLigadaNaoRedesenhada { .. })
    ));
    assert!(a == d, "o documento mudou apesar da recusa");
}

#[test]
fn mover_e_um_passo_para_varias_entidades() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 10.0, 0.0);
    let b = faz_circulo(&mut d, 5.0, 5.0, 2.0);
    let t = faz_poli(
        &mut d,
        &[(0.0, 0.0, 0.5), (10.0, 0.0, 0.0), (10.0, 10.0, 0.0)],
        false,
    );
    let original = d.clone();
    let mut c = Cena::nova(d);
    let ctx = ctx();
    let r = c.editar("mover", |d| {
        mover(d, &[a, b, t], p(0.0, 0.0), p(100.0, 50.0), &ctx)
    });
    assert!(r.mudou);
    assert_eq!(r.ids_afetados.len(), 3);
    assert_eq!(pontas(c.doc(), a), ((100.0, 50.0), (110.0, 50.0)));
    assert!(c.desfazer());
    igual("desfeito", c.doc(), &original);
    assert!(!c.desfazer(), "foi um passo só");
    assert!(c.refazer());
    assert_eq!(pontas(c.doc(), a), ((100.0, 50.0), (110.0, 50.0)));
}

#[test]
fn recusas_do_mover() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 10.0, 0.0);
    let original = d.clone();
    let ctx = ctx();
    let r = mover(&mut d, &[], p(0.0, 0.0), p(1.0, 1.0), &ctx);
    assert!(matches!(r.recusa, Some(Recusa::NadaSelecionado)));
    let r = mover(&mut d, &[a], p(0.0, 0.0), p(0.0, 0.0), &ctx);
    assert!(matches!(r.recusa, Some(Recusa::NadaMudou)));
    let r = mover(&mut d, &[a], p(f64::NAN, 0.0), p(1.0, 1.0), &ctx);
    assert!(matches!(r.recusa, Some(Recusa::NumeroNaoFinito)));
    // Estoura o limite do f64: o resultado não seria finito.
    let mut x = d.clone();
    let r = mover(&mut x, &[a], p(0.0, 0.0), p(f64::MAX, 0.0), &ctx);
    assert!(!r.mudou || x.modelo[0].numeros_finitos());
    // Duas vezes o maior número: o resultado não é finito, a recusa deixa tudo como estava.
    let r = mover(&mut x, &[a], p(0.0, 0.0), p(f64::MAX, 0.0), &ctx);
    assert!(
        !r.mudou && matches!(r.recusa, Some(Recusa::NumeroNaoFinito)),
        "{r:?}"
    );
    assert!(x.modelo[0].numeros_finitos());
    let r = mover(&mut d, &[Id::novo()], p(0.0, 0.0), p(1.0, 1.0), &ctx);
    assert!(!r.mudou);
    assert!(d == original);
}

#[test]
fn camada_travada_e_desligada_nao_se_alteram_mas_a_travada_se_copia() {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("TRAVADA"));
    d.camadas.push(Camada::nova("OFF"));
    d.camada_mut("TRAVADA").unwrap().travada = true;
    d.camada_mut("OFF").unwrap().ligada = false;
    let a = faz_linha(&mut d, 0.0, 0.0, 10.0, 0.0);
    let b = faz_linha(&mut d, 0.0, 5.0, 10.0, 5.0);
    let c_ = faz_linha(&mut d, 0.0, 9.0, 10.0, 9.0);
    d.modelo[0].comuns.camada = "TRAVADA".into();
    d.modelo[1].comuns.camada = "OFF".into();
    let original = d.clone();
    let ctx = ctx();
    for (nome, ids) in [
        ("travada", vec![a]),
        ("off", vec![b]),
        ("as duas", vec![a, b]),
    ] {
        let mut x = d.clone();
        for r in [
            mover(&mut x, &ids, p(0.0, 0.0), p(1.0, 1.0), &ctx),
            girar(&mut x, &ids, p(0.0, 0.0), 30.0, false, &ctx),
            escalar(&mut x, &ids, p(0.0, 0.0), 2.0, false, &ctx),
            espelhar(&mut x, &ids, p(0.0, 0.0), p(1.0, 0.0), true, true, &ctx),
        ] {
            assert!(!r.mudou, "{nome}");
            assert!(r.recusa.is_some(), "{nome}");
        }
        assert!(x == original, "{nome}: documento mudou");
    }
    let r = mover(&mut d.clone(), &[a], p(0.0, 0.0), p(1.0, 1.0), &ctx);
    assert!(matches!(r.recusa, Some(Recusa::CamadaTravada { .. })));
    let r = mover(&mut d.clone(), &[b], p(0.0, 0.0), p(1.0, 1.0), &ctx);
    assert!(matches!(
        r.recusa,
        Some(Recusa::Comando(MotivoDeComando::CamadaOculta { .. }))
    ));
    // Misturado: só a livre anda, com aviso.
    let mut x = d.clone();
    let r = mover(&mut x, &[a, b, c_], p(0.0, 0.0), p(0.0, 100.0), &ctx);
    assert!(r.mudou);
    assert!(r.mensagem().contains("camada travada"));
    assert_eq!(pontas(&x, c_), ((0.0, 109.0), (10.0, 109.0)));
    assert_eq!(pontas(&x, a), pontas(&original, a));
    assert_eq!(pontas(&x, b), pontas(&original, b));
    // Copiar a travada pode (não muda a original); a desligada não.
    let mut x = d.clone();
    let r = copiar(&mut x, &[a], p(0.0, 0.0), &[p(0.0, 50.0)], &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(x.modelo.len(), 4);
    assert_eq!(x.modelo[3].comuns.camada, "TRAVADA");
    let r = copiar(&mut x.clone(), &[b], p(0.0, 0.0), &[p(0.0, 50.0)], &ctx);
    assert!(!r.mudou);
}

#[test]
fn copiar_multiplo_cria_ids_novos_em_um_passo() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 10.0, 0.0);
    let original = d.clone();
    let mut c = Cena::nova(d);
    let ctx = ctx();
    let destinos = [p(0.0, 10.0), p(0.0, 20.0), p(0.0, 30.0)];
    let r = c.editar("copiar", |d| copiar(d, &[a], p(0.0, 0.0), &destinos, &ctx));
    assert!(r.mudou);
    assert_eq!(c.doc().modelo.len(), 4);
    let ids: std::collections::HashSet<_> = c.doc().modelo.iter().map(|e| e.id).collect();
    assert_eq!(ids.len(), 4);
    assert_eq!(
        pontas(c.doc(), a),
        ((0.0, 0.0), (10.0, 0.0)),
        "a original fica"
    );
    let ys: Vec<f64> = linhas(c.doc()).iter().map(|l| l.0.1).collect();
    assert_eq!(ys, vec![0.0, 10.0, 20.0, 30.0]);
    assert!(c.desfazer());
    igual("copiar", c.doc(), &original);
    assert!(!c.desfazer());
}

#[test]
fn girar_com_copia_referencia_e_360() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 10.0, 0.0, 20.0, 0.0);
    let ctx = ctx();
    let r = girar(&mut d, &[a], p(0.0, 0.0), 90.0, true, &ctx);
    assert!(r.mudou);
    assert_eq!(d.modelo.len(), 2);
    let ((x0, y0), (x1, y1)) = pontas(&d, r.ids_afetados[0]);
    assert!(perto(x0, 0.0) && perto(y0, 10.0) && perto(x1, 0.0) && perto(y1, 20.0));
    // Referência: de 30 graus para 75 gira 45.
    let mut e = Documento2D::novo();
    let b = faz_linha(&mut e, 10.0, 0.0, 20.0, 0.0);
    let r = girar_por_referencia(&mut e, &[b], p(0.0, 0.0), 30.0, 75.0, false, &ctx);
    assert!(r.mudou);
    let ((x0, y0), _) = pontas(&e, b);
    assert!(
        perto(x0, 10.0 * 45f64.to_radians().cos()) && perto(y0, 10.0 * 45f64.to_radians().sin())
    );
    // 360 graus não muda nada.
    let antes = e.clone();
    let r = girar(&mut e, &[b], p(3.0, 4.0), 360.0, false, &ctx);
    assert!(!r.mudou && matches!(r.recusa, Some(Recusa::NadaMudou)));
    assert!(e == antes);
}

#[test]
fn escalar_fator_referencia_e_recusas() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 10.0, 10.0, 20.0, 10.0);
    let c = faz_circulo(&mut d, 0.0, 0.0, 3.0);
    let ctx = ctx();
    let r = escalar(&mut d, &[a, c], p(10.0, 10.0), 3.0, false, &ctx);
    assert!(r.mudou);
    assert_eq!(pontas(&d, a), ((10.0, 10.0), (40.0, 10.0)));
    let Forma2D::Circulo(ci) = &entidade(&d, c).forma else {
        panic!()
    };
    assert!(perto(ci.raio, 9.0) && perto(ci.centro.x, -20.0));
    // Referência: de 30 para 15 é o fator 0,5.
    let r = escalar_por_referencia(&mut d, &[a], p(10.0, 10.0), 30.0, 15.0, false, &ctx);
    assert!(r.mudou);
    assert_eq!(pontas(&d, a), ((10.0, 10.0), (25.0, 10.0)));
    let antes = d.clone();
    for f in [0.0, -2.0, f64::NAN, f64::INFINITY] {
        assert!(!escalar(&mut d, &[a], p(0.0, 0.0), f, false, &ctx).mudou);
    }
    assert!(!escalar_por_referencia(&mut d, &[a], p(0.0, 0.0), 0.0, 5.0, false, &ctx).mudou);
    // Fator que estoura o f64.
    let r = escalar(&mut d, &[a], p(0.0, 0.0), 1e308, false, &ctx);
    assert!(!r.mudou && matches!(r.recusa, Some(Recusa::NumeroNaoFinito)));
    assert!(d == antes);
}

#[test]
fn espelhar_linha_arco_e_polilinha_com_ou_sem_origem() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 10.0, 0.0, 20.0, 5.0);
    let r = faz_arco(&mut d, 10.0, 0.0, 5.0, 0.0, 90.0);
    let pl = faz_poli(
        &mut d,
        &[(10.0, 0.0, 0.5), (20.0, 0.0, 0.0), (20.0, 10.0, 0.0)],
        false,
    );
    let ctx = ctx();
    // Eixo vertical em x = 0, mantendo as originais.
    let res = espelhar(
        &mut d,
        &[a, r, pl],
        p(0.0, 0.0),
        p(0.0, 1.0),
        false,
        true,
        &ctx,
    );
    assert!(res.mudou, "{}", res.mensagem());
    assert_eq!(d.modelo.len(), 6);
    assert_eq!(pontas(&d, a), ((10.0, 0.0), (20.0, 5.0)));
    let ((x0, y0), (x1, y1)) = pontas(&d, res.ids_afetados[0]);
    assert!(perto(x0, -10.0) && perto(y0, 0.0) && perto(x1, -20.0) && perto(y1, 5.0));
    let Forma2D::Arco(ar) = &d.modelo[4].forma else {
        panic!()
    };
    assert!(perto(ar.centro.x, -10.0));
    assert!(
        perto(ar.angulo_inicio, 90.0) && perto(ar.angulo_fim, 180.0),
        "{ar:?}"
    );
    let Forma2D::Polilinha(po) = &d.modelo[5].forma else {
        panic!()
    };
    assert!(perto(po.vertices[0].bojo, -0.5) && perto(po.vertices[1].x, -20.0));
    // Os dois pontos iguais: sem eixo.
    let antes = d.clone();
    assert!(!espelhar(&mut d, &[a], p(1.0, 1.0), p(1.0, 1.0), false, true, &ctx).mudou);
    assert!(d == antes);
}

fn texto_de(d: &Documento2D, id: Id<Entidade2D>) -> Texto {
    match &entidade(d, id).forma {
        Forma2D::Texto(t) => t.clone(),
        o => panic!("{o:?}"),
    }
}

#[test]
fn caso_e14_espelhar_texto_abc_sem_espelhar_o_texto_continua_legivel() {
    let mut d = Documento2D::novo();
    let t = Entidade2D::nova(Forma2D::Texto(Texto {
        posicao: Vetor3D::novo(10.0, 10.0, 0.0),
        altura: 2.5,
        valor: "ABC".into(),
        ..Texto::default()
    }));
    let id = t.id;
    d.modelo.push(t);
    let ctx = ctx();
    // Eixo vertical em x = 0, MIRRTEXT 0 (texto legível), mantendo a origem.
    let r = espelhar(&mut d, &[id], p(0.0, 0.0), p(0.0, 1.0), false, true, &ctx);
    assert!(r.mudou);
    let nova = texto_de(&d, r.ids_afetados[0]);
    assert!(
        perto(nova.posicao.x, -10.0) && perto(nova.posicao.y, 10.0),
        "posição espelhada"
    );
    assert_eq!(nova.rotacao, 0.0, "continua legível: mesma rotação");
    assert_eq!(nova.espelho, 0, "sem bandeira de texto de trás para frente");
    assert_eq!(nova.valor, "ABC");
    // Eixo horizontal: legível não vira de cabeça para baixo.
    let r = espelhar(&mut d, &[id], p(0.0, 0.0), p(1.0, 0.0), true, true, &ctx);
    assert!(r.mudou);
    let t = texto_de(&d, id);
    assert!(perto(t.posicao.y, -10.0) && t.rotacao == 0.0 && t.espelho == 0);
    // Com o espelhamento do texto ligado (MIRRTEXT 1) o texto é refletido de verdade.
    let r = espelhar(&mut d, &[id], p(0.0, 0.0), p(0.0, 1.0), true, false, &ctx);
    assert!(r.mudou);
    assert_eq!(texto_de(&d, id).espelho & 2, 2, "de trás para frente");
}

#[test]
fn arranjo_retangular_e_polar_sao_copias_comuns() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 10.0, 0.0);
    let original = d.clone();
    let mut c = Cena::nova(d);
    let ctx = ctx();
    let r = c.editar("arranjo", |d| {
        arranjo_retangular(d, &[a], 2, 3, 20.0, 50.0, &ctx)
    });
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(c.doc().modelo.len(), 6);
    let mut xy: Vec<(f64, f64)> = linhas(c.doc()).iter().map(|l| l.0).collect();
    xy.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(
        xy,
        vec![
            (0.0, 0.0),
            (0.0, 20.0),
            (50.0, 0.0),
            (50.0, 20.0),
            (100.0, 0.0),
            (100.0, 20.0)
        ]
    );
    assert!(c.desfazer());
    igual("arranjo", c.doc(), &original);
    assert!(!c.desfazer());
    // Polar: 4 itens em 360 graus em torno de (0,0), girando os itens.
    let r = c.editar("polar", |d| {
        arranjo_polar(d, &[a], p(0.0, 20.0), 4, 360.0, true, &ctx)
    });
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(c.doc().modelo.len(), 4);
    let ((x, y), _) = pontas(c.doc(), r.ids_afetados[0]);
    assert!(perto(x, 20.0) && perto(y, 20.0), "{x},{y}");
    // Sem girar: as cópias andam sem mudar de direção.
    let r = c.editar("polar2", |d| {
        arranjo_polar(d, &[a], p(0.0, 100.0), 3, 180.0, false, &ctx)
    });
    assert!(r.mudou);
    for id in &r.ids_afetados {
        let ((x0, y0), (x1, y1)) = pontas(c.doc(), *id);
        assert!(perto(y1 - y0, 0.0) && perto(x1 - x0, 10.0));
    }
    // Limites e recusas.
    let antes = c.doc().clone();
    let r = c.editar("grande", |d| {
        arranjo_retangular(d, &[a], 2000, 2000, 1.0, 1.0, &ctx)
    });
    assert!(matches!(
        r.recusa,
        Some(Recusa::Comando(MotivoDeComando::MuitasCopias { .. }))
    ));
    assert!(
        !c.editar("zero", |d| arranjo_retangular(
            d,
            &[a],
            0,
            3,
            1.0,
            1.0,
            &ctx
        ))
        .mudou
    );
    assert!(
        !c.editar("um", |d| arranjo_retangular(d, &[a], 1, 1, 1.0, 1.0, &ctx))
            .mudou
    );
    assert!(
        !c.editar("nan", |d| arranjo_polar(
            d,
            &[a],
            p(0.0, 0.0),
            4,
            f64::NAN,
            true,
            &ctx
        ))
        .mudou
    );
    igual("arranjos recusados", c.doc(), &antes);
}

#[test]
fn copia_de_cota_ganha_desenho_proprio_sem_ligacao() {
    let (d, l, cota) = com_cota_ligada();
    let mut c = Cena::nova(d);
    let ctx = ctx();
    let r = c.editar("copiar", |d| {
        copiar(d, &[l, cota], p(0.0, 0.0), &[p(0.0, 100.0)], &ctx)
    });
    assert!(r.mudou, "{}", r.mensagem());
    let copias: Vec<_> = c
        .doc()
        .modelo
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Cota(_)))
        .collect();
    assert_eq!(copias.len(), 2);
    let Forma2D::Cota(k) = &copias[1].forma else {
        panic!()
    };
    assert!(k.ligacoes.iter().all(|l| l.entidade.is_none()));
    let Forma2D::Cota(o) = &copias[0].forma else {
        panic!()
    };
    assert_ne!(k.nome_bloco, o.nome_bloco);
    assert!(!k.nome_bloco.is_empty() && !k.desatualizada);
    assert!(perto(k.ponto13.y, 100.0) && perto(k.medida, 100.0));
    assert!(c.desfazer());
    assert_eq!(c.doc().modelo.len(), 2);
}

#[test]
fn apagar_e_um_passo_e_respeita_as_camadas() {
    use cad2d::comandos::apagar;
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("TRAVADA"));
    d.camadas.push(Camada::nova("OFF"));
    d.camada_mut("TRAVADA").unwrap().travada = true;
    d.camada_mut("OFF").unwrap().ligada = false;
    let a = faz_linha(&mut d, 0.0, 0.0, 10.0, 0.0);
    let b = faz_linha(&mut d, 0.0, 5.0, 10.0, 5.0);
    let c_ = faz_linha(&mut d, 0.0, 9.0, 10.0, 9.0);
    let l = faz_linha(&mut d, 0.0, 12.0, 10.0, 12.0);
    d.modelo[0].comuns.camada = "TRAVADA".into();
    d.modelo[1].comuns.camada = "OFF".into();
    let original = d.clone();
    // Só as travadas e ocultas: recusa e o documento fica igual.
    assert!(!apagar(&mut d, &[a, b]).mudou);
    assert!(d == original);
    assert!(!apagar(&mut d, &[]).mudou);
    let mut c = Cena::nova(d);
    let r = c.editar("apagar", |d| apagar(d, &[a, b, c_, l]));
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(c.doc().modelo.len(), 2, "só ficam a travada e a desligada");
    assert!(r.mensagem().contains("camada"), "{}", r.mensagem());
    assert!(c.desfazer());
    igual("apagar", c.doc(), &original);
    assert!(!c.desfazer());
}

/// Revisão do PR 38, I8: texto ALINHADO (grupo 72 = 3) ou AJUSTADO (5) espelhado com MIRRTEXT 0
/// (`texto_legivel`) mantém a direção de leitura. A exibição recalcula a rotação pelos dois
/// pontos; se só as posições fossem espelhadas, o texto sairia de cabeça para baixo.
#[test]
fn i8_texto_alinhado_e_ajustado_espelhado_legivel_nao_fica_de_cabeca_para_baixo() {
    use cad2d::exibicao::mtexto::trecho_do_texto_simples;
    let ctx = ctx();
    // Eixos de espelho: vertical (inverte a esquerda e a direita), horizontal e a 30 graus.
    let eixos = [
        (p(20.0, 0.0), p(20.0, 10.0)),
        (p(0.0, 7.0), p(10.0, 7.0)),
        (
            p(0.0, 0.0),
            p(30f64.to_radians().cos(), 30f64.to_radians().sin()),
        ),
    ];
    for alinhamento_h in [3, 5] {
        for rotacao_do_texto in [0.0f64, 35.0] {
            for (a, b) in eixos {
                let mut d = Documento2D::novo();
                let (c, s) = (
                    rotacao_do_texto.to_radians().cos(),
                    rotacao_do_texto.to_radians().sin(),
                );
                let t = Texto {
                    posicao: Vetor3D::novo(1.0, 2.0, 0.0),
                    ponto_alinhamento: Vetor3D::novo(1.0 + 10.0 * c, 2.0 + 10.0 * s, 0.0),
                    altura: 2.5,
                    valor: "ABC".into(),
                    alinhamento_h,
                    rotacao: rotacao_do_texto,
                    ..Texto::default()
                };
                let e = Entidade2D::nova(Forma2D::Texto(t));
                let id = e.id;
                d.modelo.push(e);
                let r = espelhar(&mut d, &[id], a, b, true, true, &ctx);
                assert!(r.mudou, "{}", r.mensagem());
                let Forma2D::Texto(n) = &d.modelo[0].forma else {
                    panic!()
                };
                let tr = trecho_do_texto_simples(n);
                let leitura = tr.rotacao.rem_euclid(360.0);
                // A direção de leitura é a de antes (não a espelhada, nem a oposta).
                let dif = (leitura - rotacao_do_texto).rem_euclid(360.0);
                assert!(
                    !(1e-6..=360.0 - 1e-6).contains(&dif),
                    "h={alinhamento_h} rot={rotacao_do_texto} eixo={a:?}-{b:?}: desenhado a {leitura} graus"
                );
                // O comprimento entre os dois pontos não muda.
                let comp = (n.ponto_alinhamento.x - n.posicao.x)
                    .hypot(n.ponto_alinhamento.y - n.posicao.y);
                assert!((comp - 10.0).abs() < 1e-9, "{comp}");
            }
        }
    }
}

/// Com a opção de espelhar o texto (`texto_legivel` falso) o texto é refletido de verdade e
/// continua como estava: este caso não muda.
#[test]
fn i8_texto_alinhado_espelhado_de_verdade_continua_refletido() {
    let ctx = ctx();
    let mut d = Documento2D::novo();
    let t = Texto {
        posicao: Vetor3D::novo(0.0, 0.0, 0.0),
        ponto_alinhamento: Vetor3D::novo(10.0, 0.0, 0.0),
        altura: 2.5,
        valor: "ABC".into(),
        alinhamento_h: 3,
        ..Texto::default()
    };
    let e = Entidade2D::nova(Forma2D::Texto(t));
    let id = e.id;
    d.modelo.push(e);
    let r = espelhar(
        &mut d,
        &[id],
        p(20.0, 0.0),
        p(20.0, 10.0),
        true,
        false,
        &ctx,
    );
    assert!(r.mudou);
    let Forma2D::Texto(n) = &d.modelo[0].forma else {
        panic!()
    };
    assert!((n.posicao.x - 40.0).abs() < 1e-9 && (n.ponto_alinhamento.x - 30.0).abs() < 1e-9);
}

/// Revisão do PR 41 (achado 8): `SC` repetido levava as coordenadas a 1e300. A escala que levaria
/// algum objeto além do limite de 1e9 mm do desenho é recusada, e o documento fica como estava.
#[test]
fn escala_que_passa_do_limite_de_coordenada_e_recusada() {
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 0.0, 0.0, 1000.0, 0.0);
    let ctx = ctx();
    // 1000 x 1e5 = 1e8: cabe.
    let r = escalar(&mut d, &[l], p(0.0, 0.0), 1e5, false, &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    // De 1e8 para 1e13: passa do limite, recusa com mensagem e sem mudar nada.
    let antes = d.clone();
    let r = escalar(&mut d, &[l], p(0.0, 0.0), 1e5, false, &ctx);
    assert!(!r.mudou && r.recusa.is_some());
    assert!(r.mensagem().contains("limite"), "{}", r.mensagem());
    assert!(d == antes, "o documento mudou numa escala recusada");
    // Encolher sempre vale, e o mesmo vale com cópia e pela referência.
    assert!(escalar(&mut d, &[l], p(0.0, 0.0), 1e-3, false, &ctx).mudou);
    let r = escalar_por_referencia(&mut d, &[l], p(0.0, 0.0), 1.0, 1e12, true, &ctx);
    assert!(!r.mudou && r.recusa.is_some());
    // Base longe da origem: o que conta é o resultado, não o fator.
    let mut d2 = Documento2D::novo();
    let m = faz_linha(&mut d2, 9e8, 0.0, 9e8 + 10.0, 0.0);
    assert!(!escalar(&mut d2, &[m], p(0.0, 0.0), 2.0, false, &ctx).mudou);
    assert!(escalar(&mut d2, &[m], p(9e8, 0.0), 2.0, false, &ctx).mudou);
}
