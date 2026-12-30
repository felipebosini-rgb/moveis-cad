//! Casca do PWA do Axiordos Arq no iPad (T0-c1 a T0-c3): abre, guarda e mostra o projeto.
//!
//! - [`abrir`]: os bytes do `.axarq` viram o projeto (pelo `arquivo`, em memória).
//! - [`resumo`]: os números do projeto para a tela.
//! - [`planta`]: a planta do primeiro nível em SVG (pelo `cad2d`).
//! - [`gesto`]: zoom e deslocamento da planta pelo toque (um dedo, dois dedos).
//! - [`orbita`]: giro, zoom e deslocamento da vista 3D pelo toque, e o tamanho do desenho.
//! - [`passagem`]: a conta da passagem da planta até a parede de frente, e o que engolir do toque (sem web_sys).
//! - [`relogio`]: o relógio do navegador para o `arquivo`.
//! - [`vista_3d`]: a vista 3D com WebGPU num canvas (só no alvo do navegador).
//! - [`tela`]: as telas em Leptos (só montam na página do navegador).
//! - [`projetos`]: nomes dos projetos guardados (nome base seguro, nome livre).
//! - [`guarda`]: o espelho em memória e a fila de gravação (sem web_sys).
//! - [`prazo`]: os prazos dos pedidos ao worker do armazenamento: fila, pings, suspensão (sem web_sys).
//! - [`opfs`]: o armazenamento do iPad, ligado ao worker `opfs-worker.js` (só no navegador).
//!
//! Só a lógica roda fora do navegador (`abrir`, `gesto`, `orbita`, `planta`, `projetos`, `guarda`,
//! `prazo`, `resumo`); o `cargo test -p web` cobre essa parte. Os projetos ficam guardados no OPFS do
//! aparelho (T0-c3); o espelho em memória da aba é o que as telas leem.

#![forbid(unsafe_code)]

pub mod abertos;
pub mod abrir;
pub mod croqui_tela;
pub mod elevacao_tela;
pub mod gesto;
pub mod guarda;
pub mod medir_parede;
pub mod modulos_na_parede;
pub mod movel_na_parede;
pub mod movel_tocado;
pub mod opfs;
pub mod orbita;
pub mod passagem;
mod pe_do_desenho;
pub mod peca_tocada;
pub mod planta;
pub mod ponto_da_parede;
pub mod prazo;
pub mod projetos;
pub mod relogio;
pub mod resumo;
pub mod tela;
pub mod tubulacao;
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
