//! Erros da leitura de arquivos Collada.

use crate::cena::ErroCena;
use crate::recursos::ErroRecurso;
use std::fmt;

/// Motivo pelo qual um arquivo Collada (`.dae`) não pôde ser lido.
///
/// Todas as mensagens (`Display`) são escritas para o usuário final, em português.
///
/// O enum é `#[non_exhaustive]`: novas variantes podem surgir nas próximas etapas.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ErroCollada {
    /// A cena lida não pôde ser montada (limite, hierarquia, índice ou valor inválido).
    Cena(ErroCena),
    /// Um arquivo externo (textura, materiais...) não pôde ser lido.
    Recurso {
        /// Nome do arquivo, como está escrito no arquivo do modelo.
        nome: String,
        /// O que deu errado.
        erro: ErroRecurso,
    },
    /// O texto do arquivo não está em UTF-8 (por exemplo, está em UTF-16).
    CodificacaoNaoSuportada(String),
    /// O arquivo não é um XML bem formado. Traz a posição e a mensagem do analisador.
    XmlInvalido(String),
    /// O arquivo traz uma declaração DTD (definição de entidades), recusada por segurança.
    DtdNaoPermitido,
    /// O elemento raiz do XML não é `COLLADA`.
    RaizInvalida {
        /// O nome do elemento raiz encontrado.
        encontrada: String,
    },
    /// Um dado do arquivo é inválido ou falta (por exemplo, número mal escrito ou
    /// elemento obrigatório ausente).
    DadoInvalido {
        /// Onde o dado aparece.
        onde: String,
        /// O que há de errado.
        motivo: String,
    },
    /// Uma referência (`url`, `source`, `target`) aponta para fora do arquivo.
    ReferenciaExterna {
        /// Onde a referência aparece.
        onde: String,
        /// A referência, como está escrita.
        referencia: String,
    },
    /// Uma referência local (`#id`) aponta para algo que não existe.
    ReferenciaNaoEncontrada {
        /// Onde a referência aparece.
        onde: String,
        /// A referência, como está escrita.
        referencia: String,
    },
    /// Um índice aponta para um item que não existe.
    IndiceForaDoIntervalo {
        /// Onde o índice aparece.
        onde: String,
        /// O índice encontrado.
        indice: u64,
        /// Quantos itens existem.
        total: usize,
    },
    /// O arquivo usa um recurso do Collada que ainda não é suportado e que, se
    /// ignorado, faria a medição sair errada (por exemplo `instance_controller`).
    RecursoNaoSuportado {
        /// Onde o recurso aparece.
        onde: String,
        /// Qual é o recurso.
        o_que: String,
    },
}

impl ErroCollada {
    /// Atalho para [`ErroCollada::DadoInvalido`].
    pub(super) fn dado(onde: impl Into<String>, motivo: impl Into<String>) -> Self {
        Self::DadoInvalido {
            onde: onde.into(),
            motivo: motivo.into(),
        }
    }

    /// Atalho para o limite excedido (dentro de [`ErroCollada::Cena`]).
    pub(super) fn limite(limite: &'static str, valor: u64, maximo: u64) -> Self {
        Self::Cena(ErroCena::LimiteExcedido {
            limite,
            valor,
            maximo,
        })
    }
}

impl fmt::Display for ErroCollada {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cena(erro) => erro.fmt(f),
            Self::Recurso { nome, erro } => {
                write!(
                    f,
                    "Não foi possível ler o arquivo externo \"{nome}\". {erro}"
                )
            }
            Self::CodificacaoNaoSuportada(motivo) => write!(
                f,
                "O texto do arquivo Collada precisa estar em UTF-8: {motivo}."
            ),
            Self::XmlInvalido(detalhe) => {
                write!(f, "O arquivo Collada não é um XML válido: {detalhe}.")
            }
            Self::DtdNaoPermitido => write!(
                f,
                "O arquivo Collada traz uma declaração DTD (definição de entidades), que é \
                 recusada por segurança."
            ),
            Self::RaizInvalida { encontrada } => write!(
                f,
                "O arquivo não é um Collada: o elemento raiz é \"{encontrada}\", e deveria ser \
                 \"COLLADA\"."
            ),
            Self::DadoInvalido { onde, motivo } => {
                write!(f, "Dado inválido em {onde}: {motivo}.")
            }
            Self::ReferenciaExterna { onde, referencia } => write!(
                f,
                "A referência \"{referencia}\" em {onde} aponta para fora do arquivo, e só \
                 referências locais (que começam com #) são suportadas."
            ),
            Self::ReferenciaNaoEncontrada { onde, referencia } => write!(
                f,
                "A referência \"{referencia}\" em {onde} aponta para algo que não existe no \
                 arquivo."
            ),
            Self::IndiceForaDoIntervalo {
                onde,
                indice,
                total,
            } => write!(
                f,
                "O índice {indice} em {onde} está fora do intervalo: só existem {total} itens."
            ),
            Self::RecursoNaoSuportado { onde, o_que } => write!(
                f,
                "O arquivo usa um recurso que ainda não é suportado em {onde}: {o_que}."
            ),
        }
    }
}

impl std::error::Error for ErroCollada {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Cena(erro) => Some(erro),
            Self::Recurso { erro, .. } => Some(erro),
            _ => None,
        }
    }
}

impl From<ErroCena> for ErroCollada {
    fn from(erro: ErroCena) -> Self {
        Self::Cena(erro)
    }
}
