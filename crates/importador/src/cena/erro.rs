//! Erros comuns à montagem da cena, usados por todos os formatos.

use std::fmt;

/// Qual problema foi achado na hierarquia de nós.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProblemaHierarquia {
    /// O nó é descendente de si mesmo.
    Ciclo,
    /// O nó aparece como filho de mais de um pai (ou como filho e como raiz da cena).
    DoisPais,
}

/// Motivo pelo qual a cena lida de um arquivo não pôde ser montada.
///
/// Todas as mensagens (`Display`) são escritas para o usuário final, em português.
/// Cada erro de formato ([`crate::gltf::ErroGltf`], [`crate::obj::ErroObj`]...) sabe
/// converter este erro nas suas próprias variantes.
///
/// O enum é `#[non_exhaustive]`: novas variantes podem surgir nas próximas etapas.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ErroCena {
    /// O arquivo passa de um dos limites de segurança configurados.
    LimiteExcedido {
        /// Nome do limite.
        limite: &'static str,
        /// Valor encontrado (ou o menor valor já acima do limite).
        valor: u64,
        /// Valor máximo permitido.
        maximo: u64,
    },
    /// Um cálculo resultou em valor não finito (infinito ou NaN).
    ValorNaoFinito {
        /// Onde o valor apareceu.
        onde: String,
    },
    /// A hierarquia de nós tem ciclo ou nó com dois pais.
    HierarquiaInvalida {
        /// Índice do nó (na ordem de entrada) onde o problema foi detectado.
        no: usize,
        /// O problema.
        problema: ProblemaHierarquia,
    },
    /// Um índice aponta para um item que não existe.
    IndiceForaDoIntervalo {
        /// O que o índice referencia (por exemplo "nó", "malha", "material").
        o_que: &'static str,
        /// O índice encontrado.
        indice: usize,
        /// Quantos itens existem.
        total: usize,
    },
    /// A leitura foi cancelada por quem pediu (veja [`crate::Acompanhamento`]).
    Cancelado,
}

impl fmt::Display for ErroCena {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LimiteExcedido {
                limite,
                valor,
                maximo,
            } => write!(
                f,
                "O arquivo é grande ou complexo demais: {limite} chega a {valor}, e o máximo \
                 permitido é {maximo}."
            ),
            Self::ValorNaoFinito { onde } => write!(
                f,
                "Valor numérico inválido (infinito ou indefinido): {onde}."
            ),
            Self::HierarquiaInvalida { no, problema } => match problema {
                ProblemaHierarquia::Ciclo => write!(
                    f,
                    "A hierarquia de nós é inválida: o nó {no} é descendente de si mesmo (ciclo)."
                ),
                ProblemaHierarquia::DoisPais => write!(
                    f,
                    "A hierarquia de nós é inválida: o nó {no} tem mais de um pai."
                ),
            },
            Self::IndiceForaDoIntervalo {
                o_que,
                indice,
                total,
            } => write!(
                f,
                "O arquivo referencia {o_que} de número {indice}, mas só existem {total}."
            ),
            Self::Cancelado => write!(f, "Importação cancelada."),
        }
    }
}

impl std::error::Error for ErroCena {}
