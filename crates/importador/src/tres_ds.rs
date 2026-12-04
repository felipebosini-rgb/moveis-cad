//! Leitura de arquivos 3DS (3D Studio).
//!
//! **Esqueleto:** o tipo de erro e a assinatura de [`ler_3ds`] já existem para a entrada
//! única ([`crate::ler_bytes`]) despachar para este formato; a leitura em si ainda não
//! foi implementada e devolve [`Erro3ds::NaoImplementado`].

use crate::cena::{Cena, ErroCena, Opcoes};
use crate::recursos::{ErroRecurso, Recursos};
use std::fmt;

/// Motivo pelo qual um arquivo 3DS (3D Studio) não pôde ser lido.
///
/// Todas as mensagens (`Display`) são escritas para o usuário final, em português.
///
/// O enum é `#[non_exhaustive]`: novas variantes surgem com a implementação da leitura.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Erro3ds {
    /// A cena lida não pôde ser montada (limite, hierarquia, índice ou valor inválido).
    Cena(ErroCena),
    /// Um arquivo externo (textura, materiais...) não pôde ser lido.
    Recurso {
        /// Nome do arquivo, como está escrito no arquivo do modelo.
        nome: String,
        /// O que deu errado.
        erro: ErroRecurso,
    },
    /// A leitura deste formato ainda não foi implementada (provisório).
    NaoImplementado,
}

impl fmt::Display for Erro3ds {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cena(erro) => erro.fmt(f),
            Self::Recurso { nome, erro } => {
                write!(
                    f,
                    "Não foi possível ler o arquivo externo \"{nome}\". {erro}"
                )
            }
            Self::NaoImplementado => write!(
                f,
                "A leitura de arquivos 3DS (3D Studio) ainda não foi implementada."
            ),
        }
    }
}

impl std::error::Error for Erro3ds {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Cena(erro) => Some(erro),
            Self::Recurso { erro, .. } => Some(erro),
            Self::NaoImplementado => None,
        }
    }
}

impl From<ErroCena> for Erro3ds {
    fn from(erro: ErroCena) -> Self {
        Self::Cena(erro)
    }
}

/// Lê um arquivo 3DS (3D Studio) a partir dos seus bytes, pedindo os arquivos externos a
/// `recursos`.
///
/// Esqueleto: ainda devolve [`Erro3ds::NaoImplementado`].
pub fn ler_3ds(_bytes: &[u8], _recursos: &dyn Recursos, _opcoes: &Opcoes) -> Result<Cena, Erro3ds> {
    Err(Erro3ds::NaoImplementado)
}
