//! A barra da parede de frente no tablet e no computador (etapa 5a). À esquerda, a coluna de ferramentas: Ponto, Móvel
//! e Outro lado (`barra_da_parede::botoes_da_vista`), com a planta pequena embaixo dela. No alto do desenho, "Voltar
//! para a planta" e o título da vista, numa linha. Embaixo do desenho, o pé: a ferramenta "Desenhar com o dedo" (quando
//! desenhando) e o zoom (`grupo_do_zoom`). O "Desfazer", o "Refazer", o "Salvar" e o "Mais" ficam no cabeçalho
//! (`cabecalho.rs`). O CSS destas classes está no `index.html`, no bloco da etapa 5a (`body.tablet.com-projeto`).

use leptos::prelude::*;

use super::barra_da_parede::{self, PecasDaVista};
use super::celular;
use super::icones::{Icone, icone};
use crate::croqui_tela::{ESCALA_MAXIMA, ESCALA_MINIMA};
use crate::pe_do_desenho::grupo_do_zoom;

/// A barra da parede de frente no tablet e no computador: a coluna da esquerda, o título com "Voltar para a planta" no
/// alto e o pé com o zoom. Reage a `titulo`, `tem_outro_lado`, `desenhando`, `s.dedo` e à câmera.
pub(super) fn barra(pecas: PecasDaVista) -> impl IntoView {
    let PecasDaVista {
        s,
        titulo,
        tem_outro_lado,
        desenhando,
        voltar,
        ajustar,
        camera,
        zoom,
        ..
    } = pecas;
    view! {
        <div class="croqui-barra barra-do-lado">
            <div class=move || if tem_outro_lado.get() { "ferramentas-do-lado com-outro-lado" } else { "ferramentas-do-lado" }>
                {barra_da_parede::botoes_da_vista(pecas, "Ponto")}
            </div>
        </div>
        <div class="titulo-do-tablet">
            <button type="button" on:click=move |_| voltar.with_value(|acao| acao())>
                {icone(Icone::Voltar)}
                "Voltar para a planta"
            </button>
            <p class="titulo-da-vista" title=move || titulo.get()><span>{move || titulo.get()}</span></p>
        </div>
        <div class="croqui-barra barra-do-pe">
            {move || (desenhando.get() && !s.dedo.get()).then(|| view! {
                <div class="opcoes-da-ferramenta">{celular::botao_ligar_o_dedo(s)}</div>
            })}
            {grupo_do_zoom(
                move || camera.with(|c| c.px_por_mm <= ESCALA_MINIMA),
                move || camera.with(|c| c.px_por_mm >= ESCALA_MAXIMA),
                move |fator| zoom.with_value(|acao| acao(fator)),
                move || ajustar.with_value(|acao| acao()),
            )}
        </div>
    }
}
