//! A conta nova do Juntar numa thread própria (contrato 4a da entrega 4). Quem pede espera até o prazo: se ele acaba,
//! a recusa volta na hora e a thread recebe um sinal de cancelamento (`CancelToken`); ela é dona da própria cópia do
//! modelo, então termina sozinha e não toca no modelo de quem pediu. Pânico ou thread que não nasce: `Quebrou`. Se a
//! thread quebrou porque o prazo do núcleo acabou, é `Prazo`. Só fora do wasm.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use manifold_rust::cancel::CancelToken;
use sketchcraft::deadline;

/// Tamanho (bytes) da pilha da thread da conta nova: a união exata de peças com curvas precisa de pilha.
const PILHA_DA_NOVA: usize = 64 * 1024 * 1024;

/// Por que a conta nova não deu resposta: o prazo acabou, ou ela quebrou por dentro.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Falha {
    Prazo,
    Quebrou,
}

thread_local! {
    /// O sinal de cancelamento desta thread (só na thread da conta nova).
    static TOKEN: RefCell<Option<CancelToken>> = const { RefCell::new(None) };
}

/// Threads da conta nova criadas desde o início do processo (só os testes leem).
static CRIADAS: AtomicUsize = AtomicUsize::new(0);
/// Threads da conta nova que ainda não terminaram (só os testes leem).
static VIVAS: AtomicUsize = AtomicUsize::new(0);

/// O sinal de cancelamento da conta nova desta thread, se ela é a thread da conta nova.
pub(crate) fn token_atual() -> Option<CancelToken> {
    TOKEN.with(|t| t.borrow().clone())
}

/// Desconta uma thread viva quando sai de escopo, mesmo se a conta der pânico.
struct Vivas;

impl Drop for Vivas {
    fn drop(&mut self) {
        VIVAS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Quantas threads da conta nova foram criadas no processo (só os testes).
pub fn threads_criadas_da_nova() -> usize {
    CRIADAS.load(Ordering::SeqCst)
}

/// Quantas threads da conta nova ainda estão vivas (só os testes).
pub fn threads_vivas_da_nova() -> usize {
    VIVAS.load(Ordering::SeqCst)
}

/// Roda `f` numa thread própria, com o prazo `resta` (`None`: sem prazo). Devolve o que `f` der, ou `Falha`.
pub(crate) fn em_separado<T: Send + 'static>(
    resta: Option<Duration>,
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, Falha> {
    let token = CancelToken::new();
    let da_thread = token.clone();
    let (envio, recebe) = mpsc::sync_channel::<std::thread::Result<T>>(1);
    VIVAS.fetch_add(1, Ordering::SeqCst);
    CRIADAS.fetch_add(1, Ordering::SeqCst);
    let criada = std::thread::Builder::new()
        .name("juntar-conta-nova".to_string())
        .stack_size(PILHA_DA_NOVA)
        .spawn(move || {
            let _viva = Vivas;
            TOKEN.with(|t| *t.borrow_mut() = Some(da_thread));
            let resposta = catch_unwind(AssertUnwindSafe(f));
            // se quem pediu já foi embora (prazo), o envio falha e não há o que fazer
            let _ = envio.send(resposta);
        });
    if criada.is_err() {
        VIVAS.fetch_sub(1, Ordering::SeqCst);
        return Err(Falha::Quebrou);
    }
    let espera = match resta {
        Some(d) => recebe.recv_timeout(d),
        None => recebe.recv().map_err(|_| RecvTimeoutError::Disconnected),
    };
    match espera {
        Ok(Ok(valor)) => Ok(valor),
        Ok(Err(pano)) => {
            if deadline::is_exceeded(&*pano) {
                Err(Falha::Prazo)
            } else {
                Err(Falha::Quebrou)
            }
        }
        Err(RecvTimeoutError::Timeout) => {
            token.cancel();
            Err(Falha::Prazo)
        }
        Err(RecvTimeoutError::Disconnected) => Err(Falha::Quebrou),
    }
}
