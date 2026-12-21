//! Casca do PWA do Axiordos Arq no iPad (T0-c1): abre um `.axarq` e mostra o resumo e a planta.
//!
//! - [`abrir`]: os bytes do `.axarq` viram o projeto (pelo `arquivo`, em memória).
//! - [`resumo`]: os números do projeto para a tela.
//! - [`planta`]: a planta do primeiro nível em SVG (pelo `cad2d`).
//! - [`gesto`]: zoom e deslocamento da planta pelo toque (um dedo, dois dedos).
//! - [`orbita`]: giro, zoom e deslocamento da vista 3D pelo toque, e o tamanho do desenho.
//! - [`relogio`]: o relógio do navegador para o `arquivo`.
//! - [`vista_3d`]: a vista 3D com WebGPU num canvas (só no alvo do navegador).
//! - [`tela`]: as telas em Leptos (só montam na página do navegador).
//!
//! Só a lógica das cinco primeiras roda fora do navegador; o `cargo test -p web` cobre essa parte.
//! Nada é gravado no aparelho nesta etapa: o projeto fica na memória da aba.

#![forbid(unsafe_code)]

pub mod abrir;
pub mod gesto;
pub mod orbita;
pub mod planta;
pub mod relogio;
pub mod resumo;
pub mod tela;
#[cfg(target_arch = "wasm32")]
pub mod vista_3d;

use wasm_bindgen::prelude::*;

/// Ponto de entrada no navegador: liga o gancho de pânico (o erro vai ao console e a página
/// mostra uma mensagem, em vez de ficar parada) e monta a tela na página.
#[wasm_bindgen(start)]
pub fn iniciar() {
    std::panic::set_hook(Box::new(|informacao| {
        web_sys::console::error_1(&JsValue::from_str(&informacao.to_string()));
        mostrar_erro_interno();
    }));
    leptos::mount::mount_to_body(tela::App);
}

/// Troca a tela pela mensagem de erro interno. Sem isto, depois de um pânico a página ficaria em
/// "Abrindo o projeto…" para sempre, e a pessoa não saberia o que fazer.
fn mostrar_erro_interno() {
    let corpo = web_sys::window()
        .and_then(|janela| janela.document())
        .and_then(|documento| documento.body());
    if let Some(corpo) = corpo {
        corpo.set_inner_text("Ocorreu um erro interno. Recarregue a página.");
    }
}
