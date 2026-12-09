//! Erros da leitura de arquivos FBX.

use crate::cena::ErroCena;
use std::fmt;

/// Motivo pelo qual um arquivo FBX (binário ou ASCII) não pôde ser lido.
///
/// Todas as mensagens (`Display`) são escritas para o usuário final, em português. O
/// detalhe técnico que vem da biblioteca (ufbx) entra resumido.
///
/// O enum é `#[non_exhaustive]`: novas variantes podem surgir nas próximas etapas.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ErroFbx {
    /// A cena lida não pôde ser montada (limite, hierarquia, índice ou valor inválido).
    Cena(ErroCena),
    /// O arquivo não é um FBX reconhecível (vazio, cabeçalho que não é de FBX...).
    ArquivoInvalido {
        /// O motivo, em uma frase.
        motivo: String,
    },
    /// O arquivo começa como FBX mas está truncado ou corrompido.
    Corrompido {
        /// O motivo, em uma frase.
        motivo: String,
    },
    /// O arquivo usa um recurso que a importação não suporta (versão do FBX, por
    /// exemplo, ou superfícies NURBS sem nenhuma malha de triângulos).
    RecursoNaoSuportado {
        /// O que não é suportado, em uma frase.
        descricao: String,
    },
    /// Um limite de segurança foi excedido.
    LimiteExcedido {
        /// Nome do limite.
        limite: &'static str,
        /// Valor encontrado (ou o menor valor já acima do limite); `None` quando a
        /// biblioteca só diz que o limite de memória foi atingido.
        valor: Option<u64>,
        /// Valor máximo permitido.
        maximo: u64,
    },
    /// A leitura falhou por dentro (a biblioteca entrou em pânico, o que foi contido) ou
    /// a thread de leitura não pôde ser iniciada.
    FalhaInterna,
}

impl fmt::Display for ErroFbx {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cena(erro) => erro.fmt(f),
            Self::ArquivoInvalido { motivo } => write!(f, "Arquivo .fbx inválido: {motivo}."),
            Self::Corrompido { motivo } => {
                write!(f, "Arquivo .fbx incompleto ou corrompido: {motivo}.")
            }
            Self::RecursoNaoSuportado { descricao } => {
                write!(f, "Arquivo .fbx com recurso não suportado: {descricao}.")
            }
            Self::LimiteExcedido {
                limite,
                valor: Some(valor),
                maximo,
            } => write!(
                f,
                "O arquivo é grande ou complexo demais: {limite} chega a {valor}, e o máximo \
                 permitido é {maximo}."
            ),
            Self::LimiteExcedido {
                limite,
                valor: None,
                maximo,
            } => write!(
                f,
                "O arquivo é grande ou complexo demais: {limite} passa do máximo permitido, \
                 que é {maximo}."
            ),
            Self::FalhaInterna => write!(
                f,
                "Falha interna ao ler o arquivo .fbx. O arquivo pode estar corrompido."
            ),
        }
    }
}

impl std::error::Error for ErroFbx {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Cena(erro) => Some(erro),
            _ => None,
        }
    }
}

impl From<ErroCena> for ErroFbx {
    fn from(erro: ErroCena) -> Self {
        Self::Cena(erro)
    }
}
