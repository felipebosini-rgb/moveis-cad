//! `Janela::travada` (etapa 6A): o `cad2d` não muda o enquadramento de uma janela travada. As
//! únicas edições do `cad2d` que mexem numa janela são as que mudam o **contorno** de recorte dela
//! (as janelas não se movem, não se apagam e não entram em nenhum comando); o contorno de uma
//! janela travada é tratado como entidade travada em todos os caminhos.

use cad2d::GanchosCotas;
use cad2d::comandos::explodir::explodir;
use cad2d::comandos::movimento::mover;
use cad2d::comandos::{Contexto, apagar};
use cad2d::edicao::{Recusa, alcas_da_selecao, apagar_entidades, mover_alca_de};
use cad2d::selecao::Selecao;
use modelo::{Documento2D, Entidade2D, Folha, Forma2D, Id, Janela, Polilinha, Ponto2D};

fn doc(travada: bool) -> (Documento2D, Id<Entidade2D>, Id<Entidade2D>) {
    let mut d = Documento2D::novo();
    let mut f = Folha::nova("Layout1");
    let mut pl = Polilinha {
        fechada: true,
        ..Polilinha::default()
    };
    for (x, y) in [(0.0, 0.0), (50.0, 0.0), (50.0, 30.0), (0.0, 30.0)] {
        pl.acrescentar(x, y, 0.0);
    }
    let contorno = Entidade2D::nova(Forma2D::Polilinha(pl));
    let id_contorno = contorno.id;
    f.entidades.push(contorno);
    let mut j = Janela {
        largura: 50.0,
        altura: 30.0,
        centro: modelo::Vetor3D::novo(25.0, 15.0, 0.0),
        altura_vista: 600.0,
        travada,
        ..Janela::default()
    };
    j.contorno = Some(id_contorno);
    let janela = Entidade2D::nova(Forma2D::Janela(j));
    let id_janela = janela.id;
    f.entidades.push(janela);
    d.folhas.push(f);
    (d, id_contorno, id_janela)
}

fn janela(d: &Documento2D, id: Id<Entidade2D>) -> Janela {
    d.folhas[0]
        .entidades
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Janela(j) if e.id == id => Some(j.clone()),
            _ => None,
        })
        .unwrap()
}

#[test]
fn contorno_de_janela_livre_leva_a_janela_junto() {
    let g = GanchosCotas::novo();
    let ctx = Contexto::novo(&g);
    let (mut d, contorno, jid) = doc(false);
    let r = mover(
        &mut d,
        &[contorno],
        Ponto2D::novo(0.0, 0.0),
        Ponto2D::novo(100.0, 0.0),
        &ctx,
    );
    assert!(r.mudou, "{:?}", r.recusa);
    assert_eq!(
        janela(&d, jid).centro.x,
        125.0,
        "a janela seguiu o contorno"
    );
}

#[test]
fn contorno_de_janela_travada_nao_anda_nao_some_nao_explode_e_a_janela_fica() {
    let g = GanchosCotas::novo();
    let ctx = Contexto::novo(&g);
    let (d0, contorno, jid) = doc(true);
    let antes = janela(&d0, jid);

    // Mover (comando).
    let mut d = d0.clone();
    let r = mover(
        &mut d,
        &[contorno],
        Ponto2D::novo(0.0, 0.0),
        Ponto2D::novo(100.0, 0.0),
        &ctx,
    );
    assert!(!r.mudou);
    assert_eq!(r.recusa, Some(Recusa::JanelaTravada), "{:?}", r.recusa);
    assert_eq!(d, d0);
    assert!(r.mensagem().contains("travada"), "{}", r.mensagem());

    // Apagar (comando e edição por seleção).
    let mut d = d0.clone();
    let r = apagar(&mut d, &[contorno]);
    assert!(!r.mudou);
    assert_eq!(r.recusa, Some(Recusa::JanelaTravada), "{:?}", r.recusa);
    assert_eq!(d, d0);
    let mut sel = Selecao::nova();
    sel.somar(contorno);
    let r = apagar_entidades(&mut d, &sel);
    assert!(!r.mudou);
    assert_eq!(r.recusa, Some(Recusa::JanelaTravada));
    assert_eq!(d, d0);

    // Explodir.
    let mut d = d0.clone();
    let r = explodir(&mut d, &[contorno], &ctx);
    assert!(!r.mudou);
    assert_eq!(d, d0);

    // Mover por alça.
    let mut d = d0.clone();
    let alcas = alcas_da_selecao(&d, &sel);
    assert!(!alcas.is_empty());
    let r = mover_alca_de(&mut d, &alcas[0], Ponto2D::novo(80.0, 80.0), &g);
    assert!(!r.mudou);
    assert_eq!(r.recusa, Some(Recusa::JanelaTravada));
    assert_eq!(d, d0);

    // A janela nunca mudou.
    assert_eq!(janela(&d, jid), antes);

    // Destravada, tudo isso vale de novo.
    let (mut livre, c2, _) = doc(false);
    assert!(apagar(&mut livre, &[c2]).mudou);
}

#[test]
fn contorno_travado_entre_outras_entidades_so_ele_fica() {
    let g = GanchosCotas::novo();
    let ctx = Contexto::novo(&g);
    let (mut d, contorno, _) = doc(true);
    let outra = Entidade2D::nova(Forma2D::Ponto(modelo::PontoCad::default()));
    let outra_id = outra.id;
    d.folhas[0].entidades.push(outra);
    let r = mover(
        &mut d,
        &[contorno, outra_id],
        Ponto2D::novo(0.0, 0.0),
        Ponto2D::novo(10.0, 0.0),
        &ctx,
    );
    assert!(r.mudou, "{:?}", r.recusa);
    assert!(
        r.avisos.iter().any(|a| a.contains("janela travada")),
        "{:?}",
        r.avisos
    );
    // O contorno não andou; a outra entidade sim.
    let Forma2D::Polilinha(p) = &d.folhas[0].entidades[0].forma else {
        panic!()
    };
    assert_eq!(p.vertices[0].x, 0.0);
    let Forma2D::Ponto(q) = &d.folhas[0].entidades.last().unwrap().forma else {
        panic!()
    };
    assert_eq!(q.posicao.x, 10.0);
}

/// O contorno de uma janela travada que está numa camada desligada continua fora da seleção como
/// qualquer entidade de camada desligada: a camada vem antes da janela travada (O2 da revisão do
/// PR 6A). A recusa é a da camada, não "janela travada".
#[test]
fn contorno_travado_numa_camada_desligada_e_oculto_e_nao_janela_travada() {
    let g = GanchosCotas::novo();
    let ctx = Contexto::novo(&g);
    let (mut d, contorno, _) = doc(true);
    let mut camada = modelo::Camada::nova("CONTORNOS");
    camada.ligada = false;
    d.camadas.push(camada);
    for e in &mut d.folhas[0].entidades {
        if e.id == contorno {
            e.comuns.camada = "CONTORNOS".into();
        }
    }
    let d0 = d.clone();
    let r = mover(
        &mut d,
        &[contorno],
        Ponto2D::novo(0.0, 0.0),
        Ponto2D::novo(100.0, 0.0),
        &ctx,
    );
    assert!(!r.mudou);
    assert_ne!(r.recusa, Some(Recusa::JanelaTravada), "{:?}", r.recusa);
    assert_eq!(d, d0);
    // Ligada a camada, volta a valer a janela travada.
    d.camadas.last_mut().unwrap().ligada = true;
    let r = mover(
        &mut d,
        &[contorno],
        Ponto2D::novo(0.0, 0.0),
        Ponto2D::novo(100.0, 0.0),
        &ctx,
    );
    assert_eq!(r.recusa, Some(Recusa::JanelaTravada));
}
