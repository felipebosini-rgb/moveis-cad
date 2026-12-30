//! O "Mais" da Planta e do 3D no tablet e no computador: o painel com o "Exportar", o nome do projeto, o resumo e o
//! "Fechar". O botão que o abre fica no cabeçalho (`tablet::botao_mais_do_cabecalho`), e inverte `mais_aberto` da
//! aba. Com o croqui na frente, o "Mais" é o da folha ou o da parede de frente (`celular::painel_mais`), e este painel não aparece. No
//! celular, o "Mais" é o da barra de baixo, e este painel também não aparece.
//!
//! O Esc fecha o painel, só quando ele está na tela (fora do celular, na Planta ou no 3D, com ele aberto).

use leptos::prelude::*;

use super::Aba;
use super::Ctx;
use super::abas;
use super::celular;

/// O painel "Mais" da aba `id` (Planta ou 3D). `aba` é a aba da tela do projeto. O Esc é ouvido uma vez, aqui.
pub(super) fn painel(ctx: Ctx, id: u64, aba: RwSignal<Aba>) -> impl IntoView {
    fechar_com_esc(ctx, id, aba);
    move || -> Option<AnyView> {
        if ctx.celular.get() || aba.get() == Aba::Croqui {
            return None;
        }
        let s = abas::sinais_do_croqui(ctx, id)?;
        if !s.mais_aberto.get() {
            return None;
        }
        Some(
            view! {
                <section class="mais-do-projeto" aria-label="Mais">
                    <h2>"Mais"</h2>
                    <button type="button" class="botao" on:click=move |_| abas::exportar_id(ctx, id)>
                        "Exportar"
                    </button>
                    {celular::campo_do_nome(ctx, id)}
                    {celular::resumo_do_projeto(ctx, id)}
                    <button
                        type="button"
                        class="botao secundario"
                        on:click=move |_| s.mais_aberto.set(false)
                    >
                        "Fechar"
                    </button>
                </section>
            }
            .into_any(),
        )
    }
}

/// O Esc fecha o "Mais" da Planta ou do 3D, se ele está na tela. Criado uma vez, em `painel`, e tirado ao sair da
/// página (como o toque fora da lista em `cabecalho.rs`).
#[cfg(target_arch = "wasm32")]
fn fechar_com_esc(ctx: Ctx, id: u64, aba: RwSignal<Aba>) {
    let ouvinte = leptos::prelude::window_event_listener(
        leptos::ev::keydown,
        move |ev: web_sys::KeyboardEvent| {
            if ev.key() != "Escape" {
                return;
            }
            let Some(s) = abas::sinais_do_croqui(ctx, id) else {
                return;
            };
            if ctx.celular.get_untracked()
                || aba.get_untracked() == Aba::Croqui
                || !s.mais_aberto.get_untracked()
            {
                return;
            }
            s.mais_aberto.set(false);
        },
    );
    on_cleanup(move || ouvinte.remove());
}

/// Fora do navegador não há teclado para ouvir.
#[cfg(not(target_arch = "wasm32"))]
fn fechar_com_esc(_ctx: Ctx, _id: u64, _aba: RwSignal<Aba>) {}
