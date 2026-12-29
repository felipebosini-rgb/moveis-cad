//! A conta nova do Juntar numa thread própria (contrato 4a da entrega 4). Quem pede espera até o prazo: se ele acaba,
//! a recusa volta na hora e a thread recebe um sinal de cancelamento (`CancelToken`); ela é dona da própria cópia do
//! modelo, então termina sozinha e não toca no modelo de quem pediu. Pânico ou thread que não nasce: `Quebrou`, com a
//! causa. Se a thread quebrou porque o prazo do núcleo acabou, é `Prazo`. Só fora do wasm.
//! Um `deadline::scope` de quem chama não passa para a thread: ela não herda o prazo dele.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use manifold_rust::cancel::CancelToken;
use sketchcraft::deadline;

#[cfg(all(panic = "abort", not(target_family = "wasm")))]
compile_error!(
    "Juntar precisa de panic = \"unwind\": a proteção contra panic da conta nova usa catch_unwind"
);

/// Tamanho (bytes) da pilha da thread da conta nova: a união exata de peças com curvas precisa de pilha.
const PILHA_DA_NOVA: usize = 64 * 1024 * 1024;

/// Por que a conta nova não deu resposta: o prazo acabou, ou ela quebrou por dentro (com a causa).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Falha {
    Prazo,
    Quebrou(String),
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

/// O texto do pânico, se ele é `&str` ou `String`; senão "sem texto".
fn texto_do_panico(pano: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = pano.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = pano.downcast_ref::<String>() {
        s.clone()
    } else {
        "sem texto".to_string()
    }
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
    if let Err(erro) = &criada {
        VIVAS.fetch_sub(1, Ordering::SeqCst);
        return Err(Falha::Quebrou(format!("a thread não foi criada: {erro}")));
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
                Err(Falha::Quebrou(texto_do_panico(&*pano)))
            }
        }
        Err(RecvTimeoutError::Timeout) => {
            token.cancel();
            Err(Falha::Prazo)
        }
        Err(RecvTimeoutError::Disconnected) => {
            Err(Falha::Quebrou("a thread terminou sem resposta".to_string()))
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::time::Instant;

    /// Um prazo de 50 ms: a thread vê o sinal de cancelamento e manda `true` por um canal.
    #[test]
    fn o_prazo_da_o_sinal_a_thread_abandonada() {
        let (envio, recebe) = mpsc::channel::<bool>();
        let r = em_separado(Some(Duration::from_millis(50)), move || {
            let inicio = Instant::now();
            while !token_atual().is_some_and(|t| t.is_cancelled())
                && inicio.elapsed() < Duration::from_secs(5)
            {
                std::thread::sleep(Duration::from_millis(5));
            }
            let _ = envio.send(token_atual().is_some_and(|t| t.is_cancelled()));
        });
        assert_eq!(r, Err(Falha::Prazo));
        assert_eq!(recebe.recv_timeout(Duration::from_secs(6)), Ok(true));
    }

    /// Pânico com texto: a causa é o próprio texto.
    #[test]
    fn o_panico_traz_o_texto() {
        let r = em_separado(None, || -> () { panic!("texto de teste") });
        match r {
            Err(Falha::Quebrou(causa)) => {
                assert!(causa.contains("texto de teste"), "causa: {causa}")
            }
            outro => panic!("tinha de quebrar com o texto do pânico: {outro:?}"),
        }
    }
}
