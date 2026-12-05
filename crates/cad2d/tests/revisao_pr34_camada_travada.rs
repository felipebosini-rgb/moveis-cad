//! Revisão do PR 34 (M1): a camada travada "não seleciona **nem altera**" (especificação de
//! comportamento, seção 4). A `Selecao` já não escolhe a entidade de camada travada, mas uma
//! seleção feita antes de travar a camada (ou montada pela API) ainda movia e apagava a entidade.
//!
//! Decisão: **mover** e **mudar o texto** recusam (`Recusa::CamadaTravada`, com mensagem); **apagar**
//! apaga só as entidades livres e avisa quantas ficaram (recusa se todas são travadas); e
//! `Selecao::filtrar_travadas` tira as de camada travada da seleção. As cotas que acompanham a
//! entidade movida ou apagada **seguem** (e perdem a ligação) mesmo numa camada travada: elas não
//! são o que o usuário editou, e a associatividade é do arquivo (no AutoCAD também).

mod comum;

use cad2d::documento::{Camada, Documento2D, Entidade2D, Forma2D, Id, Linha, Vetor3D};
use cad2d::edicao::{Recusa, TipoAlca, apagar_entidades, mudar_texto_cota};
use cad2d::selecao::Selecao;
use comum::edicao::{ganchos, mover, pt, so};

fn linha_em(d: &mut Documento2D, camada: &str, y: f64) -> Id<Entidade2D> {
    let mut e = Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(0.0, y, 0.0),
        fim: Vetor3D::novo(10.0, y, 0.0),
    }));
    e.comuns.camada = camada.into();
    let id = e.id;
    d.modelo.push(e);
    id
}

fn com_camada_travada() -> Documento2D {
    let mut d = Documento2D::novo();
    let mut c = Camada::nova("TRAVADA");
    c.travada = true;
    d.camadas.push(c);
    d.camadas.push(Camada::nova("LIVRE"));
    d
}

/// A sonda `s5a`: mover a alça de uma linha de camada travada é recusado e nada muda.
#[test]
fn mover_alca_de_entidade_de_camada_travada_e_recusado() {
    let mut d = com_camada_travada();
    let l = linha_em(&mut d, "TRAVADA", 0.0);
    let original = d.clone();
    let r = mover(&mut d, l, TipoAlca::Ponta, 1, pt(20.0, 0.0));
    assert!(!r.mudou, "{}", r.mensagem());
    assert!(
        matches!(&r.recusa, Some(Recusa::CamadaTravada { nome }) if nome == "TRAVADA"),
        "{r:?}"
    );
    assert!(r.mensagem().contains("TRAVADA") && r.mensagem().contains("travada"));
    assert_eq!(d, original);
    // O nome da camada não distingue maiúsculas.
    let mut d = com_camada_travada();
    let l = linha_em(&mut d, "travada", 0.0);
    assert!(!mover(&mut d, l, TipoAlca::Ponta, 1, pt(20.0, 0.0)).mudou);
    // A mesma linha na camada livre se move.
    let mut d = com_camada_travada();
    let l = linha_em(&mut d, "LIVRE", 0.0);
    assert!(mover(&mut d, l, TipoAlca::Ponta, 1, pt(20.0, 0.0)).mudou);
}

/// Apagar a seleção de camada travada: recusado (nada apagado).
#[test]
fn apagar_so_entidade_de_camada_travada_e_recusado() {
    let mut d = com_camada_travada();
    let l = linha_em(&mut d, "TRAVADA", 0.0);
    let original = d.clone();
    let r = apagar_entidades(&mut d, &so(l));
    assert!(!r.mudou, "{}", r.mensagem());
    assert!(
        matches!(&r.recusa, Some(Recusa::CamadaTravada { nome }) if nome == "TRAVADA"),
        "{r:?}"
    );
    assert_eq!(d, original);
}

/// Seleção mista: apaga só as livres e diz quantas ficaram; o desfazer é um passo só.
#[test]
fn apagar_selecao_mista_apaga_so_as_livres_e_avisa() {
    let mut d = com_camada_travada();
    let a = linha_em(&mut d, "LIVRE", 0.0);
    let b = linha_em(&mut d, "TRAVADA", 10.0);
    let c = linha_em(&mut d, "TRAVADA", 20.0);
    let e = linha_em(&mut d, "LIVRE", 30.0);
    let mut sel = Selecao::nova();
    sel.somar_varias(&[a, b, c, e]);
    let original = d.clone();
    let mut cena = comum::edicao::Cena::nova(d);
    let r = cena.editar("Apagar", |d| apagar_entidades(d, &sel));
    assert!(r.mudou, "{}", r.mensagem());
    assert!(
        r.mensagem()
            .contains("2 entidade(s) de camada travada não se apagam"),
        "{}",
        r.mensagem()
    );
    let ids: Vec<_> = cena.doc().modelo.iter().map(|x| x.id).collect();
    assert_eq!(ids, vec![b, c], "ficam as travadas");
    assert!(cena.desfazer());
    assert_eq!(cena.doc(), &original);
}

/// A cota de camada travada também não muda de texto, nem tem a alça movida.
#[test]
fn cota_de_camada_travada_nao_muda_de_texto_nem_de_alca() {
    let mut d = com_camada_travada();
    let n = cad2d::cotas::nova_cota_linear(
        &mut d,
        (0.0, 0.0),
        (100.0, 0.0),
        (50.0, 20.0),
        0.0,
        "Standard",
    )
    .expect("cota");
    for e in &mut d.modelo {
        if e.id == n.id {
            e.comuns.camada = "TRAVADA".into();
        }
    }
    let original = d.clone();
    let r = mudar_texto_cota(&mut d, &so(n.id), "ABC", &ganchos());
    assert!(!r.mudou, "{}", r.mensagem());
    assert!(
        matches!(r.recusa, Some(Recusa::CamadaTravada { .. })),
        "{r:?}"
    );
    let r = mover(&mut d, n.id, TipoAlca::Texto, 0, pt(10.0, 40.0));
    assert!(!r.mudou, "{}", r.mensagem());
    assert!(
        matches!(r.recusa, Some(Recusa::CamadaTravada { .. })),
        "{r:?}"
    );
    assert_eq!(d, original);
}

/// `Selecao::filtrar_travadas` tira da seleção as entidades de camada travada (a camada travada
/// depois da seleção) e devolve as que saíram.
#[test]
fn filtrar_travadas_tira_da_selecao_as_de_camada_travada() {
    let mut d = com_camada_travada();
    let livre = linha_em(&mut d, "LIVRE", 0.0);
    let travada = linha_em(&mut d, "TRAVADA", 10.0);
    let mut sel = Selecao::nova();
    sel.somar_varias(&[livre, travada]);
    let saiu = sel.filtrar_travadas(&d);
    assert_eq!(saiu, vec![travada]);
    assert_eq!(sel.ids(), &[livre]);
    // Sem camada travada não sai nada.
    assert!(sel.filtrar_travadas(&d).is_empty());
    // E trava-se a camada da que sobrou: sai.
    d.camadas
        .iter_mut()
        .find(|c| c.nome == "LIVRE")
        .expect("camada")
        .travada = true;
    assert_eq!(sel.filtrar_travadas(&d), vec![livre]);
    assert!(sel.esta_vazia());
}

/// `Selecao::filtrar_com_cenario` tira as que o cenário da tela diz travadas (e as que não existem
/// mais).
#[test]
fn filtrar_com_cenario_tira_as_travadas_do_cenario() {
    use cad2d::exibicao::{Exibicao, OpcoesExibicao};
    use cad2d::selecao::Cenario;
    let mut d = com_camada_travada();
    let livre = linha_em(&mut d, "LIVRE", 0.0);
    let travada = linha_em(&mut d, "TRAVADA", 10.0);
    let exibicao = Exibicao::montar(&d, &OpcoesExibicao::default());
    let cenario = Cenario::novo(&d, &exibicao);
    let mut sel = Selecao::nova();
    sel.somar_varias(&[livre, travada]);
    assert_eq!(sel.filtrar_com_cenario(&d, &cenario), vec![travada]);
    assert_eq!(sel.ids(), &[livre]);
}
