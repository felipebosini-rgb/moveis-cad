//! O pé do desenho no tablet e no computador: a frase de uso e o zoom, embaixo da Planta, do 3D e do croqui.
//! O croqui usa o mesmo zoom na barra de baixo (`tela/tablet.rs`); a Planta e o 3D põem o pé depois do desenho.
//! Os botões são os mesmos do croqui (ícones, `aria-label`, `title` e `disabled`), e o CSS deles está no
//! `index.html` (as classes `pe-do-desenho`, `frase-do-desenho` e `zoom-do-pe`).

use leptos::prelude::*;

use crate::tela::icones::{Icone, icone};

/// O passo de um toque em "Aproximar" ou "Afastar" (o zoom vezes este fator, ou dividido por ele).
pub(crate) const PASSO_DO_ZOOM: f64 = 1.25;

/// Os três botões de zoom: "Afastar" (`aproximar(1 / PASSO_DO_ZOOM)`), "Aproximar" (`aproximar(PASSO_DO_ZOOM)`) e
/// "Ajustar" (`ajustar()`). `no_minimo` e `no_maximo` desligam os botões no limite de cada lado.
pub(crate) fn grupo_do_zoom(
    no_minimo: impl Fn() -> bool + Send + 'static,
    no_maximo: impl Fn() -> bool + Send + 'static,
    aproximar: impl Fn(f64) + Clone + 'static,
    ajustar: impl Fn() + 'static,
) -> impl IntoView {
    let para_afastar = aproximar.clone();
    view! {
        <div class="zoom-do-pe" role="group" aria-label="Zoom">
            <button
                type="button"
                aria-label="Afastar"
                title="Afastar"
                disabled=no_minimo
                on:click=move |_| para_afastar(1.0 / PASSO_DO_ZOOM)
            >
                {icone(Icone::Afastar)}
            </button>
            <button
                type="button"
                aria-label="Aproximar"
                title="Aproximar"
                disabled=no_maximo
                on:click=move |_| aproximar(PASSO_DO_ZOOM)
            >
                {icone(Icone::Aproximar)}
            </button>
            <button
                type="button"
                aria-label="Ajustar"
                title="Ajustar"
                on:click=move |_| ajustar()
            >
                {icone(Icone::Ajustar)}
            </button>
        </div>
    }
}

/// O pé: a frase de uso e, ao lado, o zoom (`grupo_do_zoom`).
pub(crate) fn pe_do_desenho(frase: &'static str, zoom: impl IntoView) -> impl IntoView {
    view! {
        <div class="pe-do-desenho">
            <p class="frase-do-desenho">{frase}</p>
            {zoom}
        </div>
    }
}
