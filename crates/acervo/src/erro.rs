//! Erros e problemas do acervo, com mensagens em português.
//!
//! Nenhum caminho de leitura ou de conferência entra em pânico: o que não bate vira um [`ErroAcervo`]
//! (a operação recusada) ou um [`Problema`] (um item da conferência da pasta).

use std::fmt;
use std::path::PathBuf;

/// Erro de leitura, validação, conferência ou curadoria do acervo.
#[derive(Debug)]
pub enum ErroAcervo {
    /// O manifesto não passa na leitura ou na validação. A mensagem diz qual item e por quê.
    Manifesto(String),
    /// A pasta instalada não confere com o manifesto (arquivo faltando, adulterado, link, etc.).
    Pasta(String),
    /// Falha de disco ao ler ou gravar, com o caminho envolvido.
    Io {
        caminho: PathBuf,
        erro: std::io::Error,
    },
    /// A curadoria recusou uma entrada (imagem ilegível, nome desconhecido, objeto grande demais...).
    Curadoria(String),
}

impl ErroAcervo {
    /// Erro de disco, guardando o caminho que falhou.
    pub(crate) fn io(caminho: impl Into<PathBuf>, erro: std::io::Error) -> Self {
        Self::Io {
            caminho: caminho.into(),
            erro,
        }
    }
}

impl fmt::Display for ErroAcervo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Manifesto(texto) => write!(f, "manifesto do acervo recusado: {texto}"),
            Self::Pasta(texto) => write!(f, "pasta do acervo: {texto}"),
            Self::Io { caminho, erro } => {
                write!(
                    f,
                    "não foi possível ler ou gravar {}: {erro}",
                    caminho.display()
                )
            }
            Self::Curadoria(texto) => write!(f, "curadoria recusou a entrada: {texto}"),
        }
    }
}

impl std::error::Error for ErroAcervo {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { erro, .. } => Some(erro),
            _ => None,
        }
    }
}

/// Um problema achado na conferência da pasta: o caminho (relativo a `acervo/`) e o que está errado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problema {
    pub caminho: String,
    pub descricao: String,
}

impl fmt::Display for Problema {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.caminho, self.descricao)
    }
}
