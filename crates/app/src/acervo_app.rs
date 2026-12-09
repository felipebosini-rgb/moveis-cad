//! O acervo instalado (materiais, céus e objetos CC0-1.0 e Apache-2.0), lido uma vez por processo.
//!
//! Sem acervo, a pasta não existe ou não abre: o programa segue normalmente, só sem as imagens do
//! acervo. A falha de abertura vai para o terminal (log), nunca impede o programa de abrir.

use std::sync::{Arc, OnceLock};

use acervo::Acervo;

static INSTALADO: OnceLock<Option<Arc<Acervo>>> = OnceLock::new();

/// Por que a pasta do acervo existe e não abriu. Só é preenchido na falha de abertura (não há
/// pasta, o caso normal, não é motivo).
static MOTIVO_SEM_ACERVO: OnceLock<String> = OnceLock::new();

/// O acervo instalado, se houver. Na primeira chamada lê a pasta (`acervo::procurar_pasta`) e a abre;
/// as seguintes devolvem o mesmo, sem ler de novo.
pub fn instalado() -> Option<Arc<Acervo>> {
    INSTALADO.get_or_init(carregar).clone()
}

/// Por que o acervo não abriu, para a tela mostrar. `None` quando ele abriu ou quando não há pasta
/// de acervo. Lê o acervo (uma vez) se ainda não foi lido. O aviso no terminal continua saindo.
// Sem uso até a tela de aviso (PR 3); o `allow` evita o aviso de código morto no `clippy -D warnings`.
#[allow(dead_code)]
pub fn motivo_sem_acervo() -> Option<String> {
    instalado();
    MOTIVO_SEM_ACERVO.get().cloned()
}

fn carregar() -> Option<Arc<Acervo>> {
    let pasta = acervo::procurar_pasta()?;
    match Acervo::abrir(&pasta) {
        Ok(acervo) => Some(Arc::new(acervo)),
        Err(erro) => {
            let motivo = format!("o acervo em {} não abriu: {erro}", pasta.display());
            eprintln!("Aviso: {motivo}; o programa segue sem ele");
            let _ = MOTIVO_SEM_ACERVO.set(motivo);
            None
        }
    }
}
