//! Chave estável das ferragens geradas.
//!
//! A ferragem gerada tem chave própria do modelo, [`ChaveFerragem`]: o [`TipoFerragem`], as
//! chaves das chapas que ela une (na ordem de `FerragemAplicada::chapas`: a que recebe, depois
//! a que chega; o puxador só tem a frente) e o índice da ferragem na junção (0, 1, 2... desde o
//! começo da junção; no suporte, 0 = coluna da frente e 1 = coluna do fundo).
//!
//! Como a chave da ferragem é feita das chaves das duas chapas, ela é tão estável quanto
//! elas: inserir uma divisão não muda as ferragens vizinhas, e se a chapa que recebe mudar
//! (por exemplo, uma divisão horizontal nova vira a base de uma divisória) a junção é outra e
//! os ajustes da antiga ficam órfãos.

use modelo::{Chave, ChaveFerragem};

pub use modelo::TipoFerragem;

/// Chave de uma ferragem gerada (ver o [módulo](self)): `chega` é a chapa que chega (base,
/// porta, prateleira, lateral da gaveta; a frente do puxador) e `recebe` a que recebe o furo
/// de face (a lateral), ausente no puxador.
pub fn chave_ferragem(
    tipo: TipoFerragem,
    chega: &Chave,
    recebe: Option<&Chave>,
    indice: u16,
) -> ChaveFerragem {
    match recebe {
        Some(r) => ChaveFerragem::juncao(tipo, r.clone(), chega.clone(), indice),
        None => ChaveFerragem::de_uma_chapa(tipo, chega.clone(), indice),
    }
}

/// Índice `u16` a partir de uma contagem (satura).
pub(crate) fn indice(i: usize) -> u16 {
    u16::try_from(i).unwrap_or(u16::MAX)
}
