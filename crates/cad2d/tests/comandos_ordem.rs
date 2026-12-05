//! Ordem de desenho, igualar propriedades e mudar camada, cor e tipo de linha (etapa 5B).

mod comum;

use cad2d::comandos::MotivoDeComando;
use cad2d::comandos::ordem::{Ordem, ordem_de_desenho};
use cad2d::comandos::propriedades::*;
use cad2d::documento::{Camada, Documento2D, Entidade2D, Forma2D, Hachura, Id};
use cad2d::edicao::Recusa;
use comum::comandos::*;
use comum::edicao::igual;

fn ids_na_ordem(d: &Documento2D) -> Vec<Id<Entidade2D>> {
    d.modelo.iter().map(|e| e.id).collect()
}

#[test]
fn para_frente_e_para_tras_mantem_a_ordem_relativa() {
    let mut d = Documento2D::novo();
    let a = faz_linha(&mut d, 0.0, 0.0, 1.0, 0.0);
    let b = faz_linha(&mut d, 0.0, 1.0, 1.0, 1.0);
    let c = faz_linha(&mut d, 0.0, 2.0, 1.0, 2.0);
    let e = faz_linha(&mut d, 0.0, 3.0, 1.0, 3.0);
    let ctx = ctx();
    // A seleção vem na ordem inversa: vale a ordem de desenho, não a da seleção.
    let r = ordem_de_desenho(&mut d, &[c, a], Ordem::ParaFrente, &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(ids_na_ordem(&d), vec![b, e, a, c]);
    let r = ordem_de_desenho(&mut d, &[c, e], Ordem::ParaTras, &ctx);
    assert!(r.mudou);
    assert_eq!(ids_na_ordem(&d), vec![e, c, b, a]);
    // Já na ordem pedida: nada muda.
    let antes = d.clone();
    let r = ordem_de_desenho(&mut d, &[e, c], Ordem::ParaTras, &ctx);
    assert!(!r.mudou);
    assert!(
        matches!(r.recusa, Some(Recusa::NadaMudou)),
        "{:?}",
        r.recusa
    );
    assert!(d == antes);
    let r = ordem_de_desenho(&mut d, &[a], Ordem::ParaFrente, &ctx);
    assert!(!r.mudou);
}

#[test]
fn texto_e_cotas_para_frente_e_hachuras_para_tras() {
    let mut d = Documento2D::novo();
    let ctx = ctx();
    let t =
        cad2d::comandos::desenho::texto(&mut d, p(0.0, 0.0), 2.5, 0.0, "a", &ctx).ids_afetados[0];
    let l = faz_linha(&mut d, 0.0, 0.0, 1.0, 0.0);
    let h = Entidade2D::nova(Forma2D::Hachura(Hachura::default()));
    let hid = h.id;
    d.modelo.push(h);
    let m = faz_linha(&mut d, 0.0, 5.0, 1.0, 5.0);
    let r = ordem_de_desenho(&mut d, &[], Ordem::TextoECotasParaFrente, &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(ids_na_ordem(&d), vec![l, hid, m, t]);
    let r = ordem_de_desenho(&mut d, &[], Ordem::HachurasParaTras, &ctx);
    assert!(r.mudou);
    assert_eq!(ids_na_ordem(&d), vec![hid, l, m, t]);
    assert!(!ordem_de_desenho(&mut d, &[], Ordem::HachurasParaTras, &ctx).mudou);
}

#[test]
fn ordem_desfaz_em_um_passo_e_respeita_camada_travada() {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("T"));
    d.camada_mut("T").unwrap().travada = true;
    let a = faz_linha(&mut d, 0.0, 0.0, 1.0, 0.0);
    let b = faz_linha(&mut d, 0.0, 1.0, 1.0, 1.0);
    let c = faz_linha(&mut d, 0.0, 2.0, 1.0, 2.0);
    d.modelo[0].comuns.camada = "T".into();
    let original = d.clone();
    let ctx = ctx();
    let mut x = d.clone();
    let r = ordem_de_desenho(&mut x, &[a], Ordem::ParaFrente, &ctx);
    assert!(matches!(r.recusa, Some(Recusa::CamadaTravada { .. })));
    assert!(x == original);
    let mut cena = Cena::nova(d);
    let r = cena.editar("Ordem", |dd| {
        ordem_de_desenho(dd, &[a, b], Ordem::ParaFrente, &ctx)
    });
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(ids_na_ordem(cena.doc()), vec![a, c, b]);
    assert!(cena.desfazer());
    igual("ordem+desfazer", cena.doc(), &original);
    assert!(!cena.desfazer());
    assert!(cena.refazer());
    assert_eq!(ids_na_ordem(cena.doc()), vec![a, c, b]);
}

#[test]
fn mudar_camada_cor_e_tipo_de_linha() {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("PAREDES"));
    d.camadas.push(Camada::nova("GELO"));
    d.camadas.push(Camada::nova("OFF"));
    d.camada_mut("GELO").unwrap().congelada = true;
    d.camada_mut("OFF").unwrap().ligada = false;
    let a = faz_linha(&mut d, 0.0, 0.0, 1.0, 0.0);
    let b = faz_linha(&mut d, 0.0, 1.0, 1.0, 1.0);
    let ctx = ctx();
    let r = mudar_camada(&mut d, &[a, b], "PAREDES", &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(camada_da(&d, a), "PAREDES");
    assert!(
        !mudar_camada(&mut d, &[a], "PAREDES", &ctx).mudou,
        "já está lá"
    );
    let antes = d.clone();
    for nome in ["NAOEXISTE", "GELO"] {
        let r = mudar_camada(&mut d, &[a], nome, &ctx);
        assert!(!r.mudou && r.recusa.is_some(), "{nome}");
    }
    assert!(d == antes);
    let r = mudar_camada(&mut d, &[a], "OFF", &ctx);
    assert!(
        r.mudou && r.mensagem().contains("desligada"),
        "{}",
        r.mensagem()
    );
    // Cor.
    let r = mudar_cor(&mut d, &[b], CorDeEntidade::Aci(1), &ctx);
    assert!(r.mudou);
    assert_eq!(entidade(&d, b).comuns.cor, 1);
    mudar_cor(&mut d, &[b], CorDeEntidade::Rgb(0x00FF00), &ctx);
    assert_eq!(entidade(&d, b).comuns.cor_rgb, Some(0x00FF00));
    mudar_cor(&mut d, &[b], CorDeEntidade::PorBloco, &ctx);
    assert_eq!(entidade(&d, b).comuns.cor, 0);
    assert_eq!(entidade(&d, b).comuns.cor_rgb, None);
    for c in [
        CorDeEntidade::Aci(0),
        CorDeEntidade::Aci(256),
        CorDeEntidade::Rgb(0x1000000),
    ] {
        assert!(!mudar_cor(&mut d, &[b], c, &ctx).mudou, "{c:?}");
    }
    // Tipo de linha.
    let r = mudar_tipo_de_linha(&mut d, &[b], "TRACEJADA_INEXISTENTE", &ctx);
    assert!(
        matches!(
            r.recusa,
            Some(Recusa::Comando(
                MotivoDeComando::TipoLinhaInexistente { .. }
            ))
        ),
        "{:?}",
        r.recusa
    );
    let r = mudar_tipo_de_linha(&mut d, &[b], "continuous", &ctx);
    assert!(
        r.mudou
            || entidade(&d, b)
                .comuns
                .tipo_linha
                .eq_ignore_ascii_case("continuous"),
        "{}",
        r.mensagem()
    );
    mudar_tipo_de_linha(&mut d, &[b], "PorBloco", &ctx);
    assert_eq!(entidade(&d, b).comuns.tipo_linha, "ByBlock");
    mudar_tipo_de_linha(&mut d, &[b], "PorCamada", &ctx);
    assert_eq!(entidade(&d, b).comuns.tipo_linha, "");
}

#[test]
fn igualar_propriedades_copia_so_o_pedido_e_nao_mexe_na_geometria() {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("ORIGEM"));
    d.camada_mut("ORIGEM").unwrap().travada = true;
    let o = faz_linha(&mut d, 0.0, 0.0, 1.0, 0.0);
    let x = faz_circulo(&mut d, 5.0, 5.0, 2.0);
    let y = faz_linha(&mut d, 0.0, 9.0, 1.0, 9.0);
    d.modelo[0].comuns.camada = "ORIGEM".into();
    d.modelo[0].comuns.cor = 3;
    d.modelo[0].comuns.escala_tipo = 2.5;
    let geometria: Vec<Forma2D> = d.modelo.iter().map(|e| e.forma.clone()).collect();
    let ctx = ctx();
    let quais = QuaisPropriedades {
        escala_tipo_linha: false,
        ..QuaisPropriedades::default()
    };
    // A origem está em camada travada (só lê); os destinos mudam.
    let r = igualar_propriedades(&mut d, o, &[x, y, o], quais, &ctx);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(camada_da(&d, x), "ORIGEM");
    assert_eq!(entidade(&d, y).comuns.cor, 3);
    assert_eq!(
        entidade(&d, x).comuns.escala_tipo,
        1.0,
        "a escala não foi pedida"
    );
    let depois: Vec<Forma2D> = d.modelo.iter().map(|e| e.forma.clone()).collect();
    assert!(geometria == depois);
    // Agora x e y estão em camada travada: igualar de novo não os altera (e diz).
    let r = igualar_propriedades(&mut d, o, &[x], QuaisPropriedades::default(), &ctx);
    assert!(!r.mudou);
    assert!(
        matches!(r.recusa, Some(Recusa::CamadaTravada { .. })),
        "{:?}",
        r.recusa
    );
}

/// M15 (revisão do PR 38): mudar de camada grava o nome como o documento o guarda (a caixa da
/// camada que existe e sem espaços nas pontas), e não como foi digitado.
#[test]
fn m15_mudar_camada_grava_o_nome_canonico_da_camada() {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("Paredes"));
    let a = faz_linha(&mut d, 0.0, 0.0, 1.0, 0.0);
    let b = faz_linha(&mut d, 0.0, 1.0, 1.0, 1.0);
    let ctx = ctx();
    for digitado in ["paredes", "PAREDES", "  Paredes  "] {
        let mut x = d.clone();
        let r = mudar_camada(&mut x, &[a], digitado, &ctx);
        assert!(r.mudou, "{digitado:?}: {}", r.mensagem());
        assert_eq!(camada_da(&x, a), "Paredes", "{digitado:?}");
    }
    // Já está nela (só a caixa diferia): não muda nada.
    let r = mudar_camada(&mut d, &[a], "PAREDES", &ctx);
    assert!(r.mudou);
    let r = mudar_camada(&mut d, &[a], "paredes", &ctx);
    assert!(!r.mudou, "já está na camada: {}", r.mensagem());
    assert_eq!(camada_da(&d, b), "0");
}
