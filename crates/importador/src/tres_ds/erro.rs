//! Erros da leitura de arquivos 3DS.

use crate::cena::ErroCena;
use crate::recursos::ErroRecurso;
use std::fmt;

/// Motivo pelo qual um arquivo 3DS (3D Studio) não pôde ser lido.
///
/// Todas as mensagens (`Display`) são escritas para o usuário final, em português.
///
/// O enum é `#[non_exhaustive]`: novas variantes podem surgir nas próximas etapas.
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
    /// O arquivo não começa como um 3DS (bloco principal `4D 4D`) ou é pequeno demais.
    CabecalhoInvalido(&'static str),
    /// A estrutura de blocos do arquivo está incompleta ou corrompida: tamanho de bloco
    /// que não cabe no bloco pai, contagem maior que o conteúdo, nome sem o byte zero final.
    BlocoInvalido {
        /// Identificador do bloco com problema.
        id: u16,
        /// Posição (em bytes, desde o começo do arquivo) do cabeçalho do bloco.
        posicao: usize,
        /// O que há de errado (frase que continua "o bloco ... ").
        motivo: &'static str,
    },
    /// Um objeto referencia um vértice ou uma face que não existe.
    IndiceInvalido {
        /// Nome do objeto.
        objeto: String,
        /// O que o índice referencia ("vértice" ou "face").
        o_que: &'static str,
        /// O índice encontrado.
        indice: usize,
        /// Quantos itens existem.
        total: usize,
    },
    /// Um objeto usa um material que não está definido no arquivo.
    MaterialInexistente {
        /// Nome do objeto.
        objeto: String,
        /// Nome do material pedido.
        nome: String,
    },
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
            Self::CabecalhoInvalido(motivo) => write!(f, "Arquivo .3ds inválido: {motivo}."),
            Self::BlocoInvalido {
                id,
                posicao,
                motivo,
            } => write!(
                f,
                "Arquivo .3ds incompleto ou corrompido: o bloco {id:#06X} (na posição {posicao}) \
                 {motivo}."
            ),
            Self::IndiceInvalido {
                objeto,
                o_que,
                indice,
                total,
            } => write!(
                f,
                "Arquivo .3ds corrompido: o objeto \"{objeto}\" referencia o {o_que} de número \
                 {indice}, mas só existem {total}."
            ),
            Self::MaterialInexistente { objeto, nome } => write!(
                f,
                "Arquivo .3ds corrompido: o objeto \"{objeto}\" usa o material \"{nome}\", que \
                 não está definido no arquivo."
            ),
        }
    }
}

impl std::error::Error for Erro3ds {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Cena(erro) => Some(erro),
            Self::Recurso { erro, .. } => Some(erro),
            _ => None,
        }
    }
}

impl From<ErroCena> for Erro3ds {
    fn from(erro: ErroCena) -> Self {
        Self::Cena(erro)
    }
}
