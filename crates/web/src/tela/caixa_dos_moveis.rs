//! A caixa dos móveis na vista da parede de frente: uma chapa azul por lateral, base, tampo, travessa e
//! rodapé, por baixo das divisórias e prateleiras (`pecas-dos-moveis`). Sem toque: a opacidade é do grupo.

use croqui_movel::ChapaDaCaixa;
use leptos::prelude::*;
use modelo::PontoPlanta;

use crate::croqui_tela::{Camera, Tela};

/// O grupo `<g class="caixa-dos-moveis">`, com uma `<rect>` por chapa, na mesma conta do grupo
/// `pecas-dos-moveis` (no mínimo 2 px de lado). A chapa vista de frente (rodapé, reforço de canto) leva `class="chapa-de-frente"`.
pub(super) fn caixa_dos_moveis(chapas: &[ChapaDaCaixa], camera: Camera, tela: Tela) -> AnyView {
    let rects = chapas
        .iter()
        .map(|k| {
            let r = k.contorno;
            let a = camera.para_tela(PontoPlanta::novo(r.x0, r.z1), tela);
            let b = camera.para_tela(PontoPlanta::novo(r.x1, r.z0), tela);
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            let (w, h) = ((a.x - b.x).abs().max(2.0), (a.y - b.y).abs().max(2.0));
            if k.de_frente {
                view! { <rect class="chapa-de-frente" x=x y=y width=w height=h /> }.into_any()
            } else {
                view! { <rect x=x y=y width=w height=h /> }.into_any()
            }
        })
        .collect_view();
    view! { <g class="caixa-dos-moveis">{rects}</g> }.into_any()
}
