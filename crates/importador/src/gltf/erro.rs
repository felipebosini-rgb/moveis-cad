//! Erros da leitura de arquivos glTF/GLB.

use crate::cena::{ErroCena, ProblemaHierarquia};
use crate::recursos::ErroRecurso;
use std::fmt;

/// Motivo pelo qual um arquivo glTF/GLB não pôde ser lido.
///
/// Todas as mensagens (`Display`) são escritas para o usuário final, em português.
///
/// O enum é `#[non_exhaustive]`: novas variantes podem surgir nas próximas etapas.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ErroGltf {
    /// O cabeçalho ou a estrutura de blocos do contêiner GLB está errada.
    CabecalhoInvalido(&'static str),
    /// O contêiner GLB declara uma versão diferente da 2.
    VersaoNaoSuportada(u32),
    /// O tamanho declarado não bate com o tamanho real (arquivo truncado ou
    /// com blocos que passam do fim).
    TamanhoInconsistente(String),
    /// O bloco JSON não é um JSON válido de glTF. Traz a mensagem do `serde_json`.
    JsonInvalido(String),
    /// Um índice aponta para um item que não existe.
    IndiceForaDoIntervalo {
        /// O que o índice referencia (por exemplo "malha", "material", "acessor").
        o_que: &'static str,
        /// O índice encontrado.
        indice: usize,
        /// Quantos itens existem.
        total: usize,
    },
    /// Um acessor está mal formado ou passa do fim dos dados.
    AcessorInvalido {
        /// Índice do acessor no arquivo.
        acessor: usize,
        /// O que há de errado.
        motivo: String,
    },
    /// O arquivo exige uma extensão que ainda não é suportada.
    ExtensaoObrigatoriaNaoSuportada(String),
    /// A geometria está comprimida com `KHR_draco_mesh_compression`, ainda não suportado.
    DracoNaoSuportado,
    /// O buffer é um arquivo ou dado externo (`uri`), ainda não suportado.
    BufferExternoNaoSuportado {
        /// Índice do buffer.
        buffer: usize,
    },
    /// O buffer usa o bloco BIN do GLB, mas ele não existe (ou o buffer não pode usá-lo,
    /// como no `.gltf`, que não tem bloco BIN).
    BufferSemDados {
        /// Índice do buffer.
        buffer: usize,
    },
    /// Um arquivo externo (o `.bin` de um buffer) não pôde ser lido.
    Recurso {
        /// Nome do arquivo, como está escrito (já decodificado) no arquivo do modelo.
        nome: String,
        /// O que deu errado.
        erro: ErroRecurso,
    },
    /// A `uri` de um buffer é inválida ou usa algo que não é suportado (esquema de rede,
    /// `file:`, `data:` sem base64, base64 ou `%XX` inválidos...).
    UriInvalida {
        /// Índice do buffer.
        buffer: usize,
        /// O que há de errado.
        motivo: String,
    },
    /// A hierarquia de nós tem ciclo ou nó com dois pais.
    HierarquiaInvalida {
        /// Índice (no arquivo) do nó onde o problema foi detectado.
        no: usize,
        /// O problema.
        problema: ProblemaHierarquia,
    },
    /// Um cálculo de transformação resultou em valor não finito (infinito ou NaN).
    ValorNaoFinito {
        /// Onde o valor apareceu.
        onde: String,
    },
    /// Um dado do arquivo é inválido (por exemplo, rotação nula ou modo de
    /// primitiva inexistente).
    DadoInvalido {
        /// Onde o dado aparece.
        onde: String,
        /// O que há de errado.
        motivo: String,
    },
    /// O arquivo usa um recurso do glTF que ainda não é suportado e que, se
    /// ignorado, faria a medição sair errada (por exemplo `skin` ou instanciamento por GPU).
    RecursoNaoSuportado {
        /// Onde o recurso aparece (por exemplo "nó 3").
        onde: String,
        /// Qual é o recurso.
        o_que: String,
    },
    /// O arquivo passa de um dos limites de segurança configurados.
    LimiteExcedido {
        /// Nome do limite.
        limite: &'static str,
        /// Valor encontrado (ou o menor valor já acima do limite).
        valor: u64,
        /// Valor máximo permitido.
        maximo: u64,
    },
    /// A leitura foi cancelada por quem pediu (veja [`crate::Acompanhamento`]).
    Cancelado,
}

impl fmt::Display for ErroGltf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CabecalhoInvalido(motivo) => {
                write!(f, "Arquivo .glb inválido: {motivo}.")
            }
            Self::VersaoNaoSuportada(versao) => write!(
                f,
                "Versão {versao} do formato glTF não é suportada; só a versão 2 pode ser lida."
            ),
            Self::TamanhoInconsistente(detalhe) => {
                write!(f, "Arquivo incompleto ou corrompido: {detalhe}.")
            }
            Self::JsonInvalido(mensagem) => write!(
                f,
                "A descrição da cena (JSON) do arquivo é inválida: {mensagem}."
            ),
            Self::IndiceForaDoIntervalo {
                o_que,
                indice,
                total,
            } => write!(
                f,
                "O arquivo referencia {o_que} de número {indice}, mas só existem {total}."
            ),
            Self::AcessorInvalido { acessor, motivo } => {
                write!(f, "O acessor {acessor} do arquivo é inválido: {motivo}.")
            }
            Self::ExtensaoObrigatoriaNaoSuportada(nome) => write!(
                f,
                "O arquivo exige a extensão \"{nome}\", que ainda não é suportada."
            ),
            Self::DracoNaoSuportado => write!(
                f,
                "Arquivo comprimido com Draco, ainda não suportado; exporte sem Draco (ou com meshopt)."
            ),
            Self::BufferExternoNaoSuportado { buffer } => write!(
                f,
                "O buffer {buffer} está em arquivo externo (ou embutido por endereço), o que \
                 ainda não é suportado. Exporte o modelo como .glb com os dados embutidos."
            ),
            Self::BufferSemDados { buffer } => write!(
                f,
                "O buffer {buffer} não tem endereço (uri) e deveria estar no bloco binário de um \
                 .glb, mas esse bloco não existe."
            ),
            Self::Recurso { nome, erro } => write!(
                f,
                "Não foi possível ler o arquivo externo \"{nome}\". {erro}"
            ),
            Self::UriInvalida { buffer, motivo } => {
                write!(
                    f,
                    "O endereço (uri) do buffer {buffer} é inválido: {motivo}."
                )
            }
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
            Self::ValorNaoFinito { onde } => write!(
                f,
                "Valor numérico inválido (infinito ou indefinido): {onde}."
            ),
            Self::DadoInvalido { onde, motivo } => {
                write!(f, "Dado inválido em {onde}: {motivo}.")
            }
            Self::RecursoNaoSuportado { onde, o_que } => write!(
                f,
                "O arquivo usa um recurso que ainda não é suportado em {onde}: {o_que}."
            ),
            Self::LimiteExcedido {
                limite,
                valor,
                maximo,
            } => write!(
                f,
                "O arquivo é grande ou complexo demais: {limite} chega a {valor}, e o máximo \
                 permitido é {maximo}."
            ),
            Self::Cancelado => write!(f, "Importação cancelada."),
        }
    }
}

impl std::error::Error for ErroGltf {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Recurso { erro, .. } => Some(erro),
            _ => None,
        }
    }
}

impl From<ErroCena> for ErroGltf {
    fn from(erro: ErroCena) -> Self {
        match erro {
            ErroCena::LimiteExcedido {
                limite,
                valor,
                maximo,
            } => Self::LimiteExcedido {
                limite,
                valor,
                maximo,
            },
            ErroCena::ValorNaoFinito { onde } => Self::ValorNaoFinito { onde },
            ErroCena::HierarquiaInvalida { no, problema } => {
                Self::HierarquiaInvalida { no, problema }
            }
            ErroCena::IndiceForaDoIntervalo {
                o_que,
                indice,
                total,
            } => Self::IndiceForaDoIntervalo {
                o_que,
                indice,
                total,
            },
            ErroCena::Cancelado => Self::Cancelado,
        }
    }
}
