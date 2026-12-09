//! O acervo instalado (materiais, céus e objetos CC0-1.0 e Apache-2.0), lido uma vez por processo.
//!
//! Sem acervo, a pasta não existe ou não abre: o programa segue normalmente, só sem as imagens do
//! acervo. A falha de abertura vai para o terminal (log), nunca impede o programa de abrir.

use std::sync::{Arc, OnceLock};

use acervo::Acervo;

static INSTALADO: OnceLock<Option<Arc<Acervo>>> = OnceLock::new();

/// O acervo instalado, se houver. Na primeira chamada lê a pasta (`acervo::procurar_pasta`) e a abre;
/// as seguintes devolvem o mesmo, sem ler de novo.
pub fn instalado() -> Option<Arc<Acervo>> {
    INSTALADO.get_or_init(carregar).clone()
}

fn carregar() -> Option<Arc<Acervo>> {
    let pasta = acervo::procurar_pasta()?;
    match Acervo::abrir(&pasta) {
        Ok(acervo) => Some(Arc::new(acervo)),
        Err(erro) => {
            eprintln!(
                "Aviso: o acervo em {} não abriu, o programa segue sem ele: {erro}",
                pasta.display()
            );
            None
        }
    }
}
