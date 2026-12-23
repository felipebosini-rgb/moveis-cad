//! Os erros da biblioteca da empresa, com mensagens em português para a tela.

use std::fmt;

/// Por que uma operação na biblioteca da empresa não pôde ser feita.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroBiblioteca {
    /// A pasta da biblioteca não existe (ou a rede onde ela fica está fora do ar).
    PastaAusente,
    /// A pasta existe, mas não pode ser lida agora (permissão, rede, disco). O texto é o motivo.
    PastaIndisponivel(String),
    /// Um dado que o usuário deu não serve. O texto diz o que corrigir.
    Invalido(String),
    /// Não há item com esse id na pasta.
    ItemAusente,
    /// O item existe, mas está estragado (ou pela metade): não dá para mudá-lo. O texto é o motivo.
    Estragado(String),
    /// Já há um item com esse nome de pasta (não deve acontecer com id aleatório).
    JaExiste,
    /// A gravação falhou no disco. O texto é o motivo.
    Gravacao(String),
}

impl fmt::Display for ErroBiblioteca {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PastaAusente => write!(
                f,
                "A biblioteca da empresa não está acessível: a pasta não existe ou a rede está fora do ar."
            ),
            Self::PastaIndisponivel(m) => {
                write!(f, "Não foi possível ler a biblioteca da empresa: {m}.")
            }
            Self::Invalido(m) => write!(f, "{m}"),
            Self::ItemAusente => write!(f, "Este item não está mais na biblioteca da empresa."),
            Self::Estragado(m) => write!(f, "Este item não pode ser mudado: {m}."),
            Self::JaExiste => write!(f, "Já existe um item com este nome na biblioteca."),
            Self::Gravacao(m) => write!(f, "Não foi possível gravar na biblioteca: {m}."),
        }
    }
}

impl std::error::Error for ErroBiblioteca {}
