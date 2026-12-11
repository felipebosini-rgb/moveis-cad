//! O erro da entrada única ([`crate::ler_bytes`] e [`crate::ler_arquivo`]).

use crate::cena::ErroCena;
use crate::collada::ErroCollada;
use crate::fbx::ErroFbx;
use crate::gltf::ErroGltf;
use crate::obj::ErroObj;
use crate::tres_ds::Erro3ds;
use std::fmt;

/// Motivo pelo qual um arquivo de modelo 3D não pôde ser lido.
///
/// Todas as mensagens (`Display`) são escritas para o usuário final, em português.
///
/// O enum é `#[non_exhaustive]`: novas variantes podem surgir nas próximas etapas.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ErroImportacao {
    /// Erro na leitura de um arquivo glTF/GLB.
    Gltf(ErroGltf),
    /// Erro na leitura de um arquivo OBJ.
    Obj(ErroObj),
    /// Erro na leitura de um arquivo Collada.
    Collada(ErroCollada),
    /// Erro na leitura de um arquivo 3DS.
    TresDs(Erro3ds),
    /// Erro na leitura de um arquivo FBX (binário ou ASCII).
    Fbx(ErroFbx),
    /// O formato do arquivo não foi reconhecido (nem pelo conteúdo, nem pela extensão).
    FormatoDesconhecido {
        /// A extensão do arquivo, se tiver.
        extensao: Option<String>,
    },
    /// O arquivo principal é maior que o máximo permitido
    /// ([`crate::cena::Limites::tamanho_max_bytes`]).
    ArquivoGrandeDemais {
        /// O tamanho do arquivo, em bytes (se ele cresceu durante a leitura, os bytes
        /// lidos até parar).
        tamanho: u64,
        /// O máximo de bytes permitido.
        maximo: u64,
    },
    /// Falha ao abrir ou ler o arquivo principal (não existe, sem permissão, não é um
    /// arquivo comum...). Traz a mensagem, em português.
    Es(String),
    /// O arquivo é um SketchUp (`.skp`), que este importador não lê. Quem lê é o pacote
    /// `leitor_skp`, que depende do importador (por isso o erro é desta forma, e não uma leitura
    /// aqui dentro). É o que se recebe para `.skp` quando o programa foi compilado sem o leitor
    /// (a feature `skp` do editor desligada).
    SkpPeloLeitorSkp,
    /// O leitor de .skp recusou ou não conseguiu ler o arquivo. A mensagem é a do leitor, em
    /// português, para a tela; o detalhe técnico fica com quem a produziu.
    LeitorSkp(String),
    /// A leitura foi cancelada por quem pediu, com [`crate::Acompanhamento::cancelar`]. Nada foi
    /// devolvido, e nenhuma parte do modelo foi aproveitada.
    Cancelado,
}

impl fmt::Display for ErroImportacao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gltf(erro) => erro.fmt(f),
            Self::Obj(erro) => erro.fmt(f),
            Self::Collada(erro) => erro.fmt(f),
            Self::TresDs(erro) => erro.fmt(f),
            Self::Fbx(erro) => erro.fmt(f),
            Self::FormatoDesconhecido {
                extensao: Some(extensao),
            } => write!(
                f,
                "Formato de arquivo não reconhecido (extensão \"{extensao}\"). Os formatos \
                 suportados são .glb, .gltf, .obj, .dae, .3ds e .fbx."
            ),
            Self::FormatoDesconhecido { extensao: None } => write!(
                f,
                "Formato de arquivo não reconhecido (o arquivo não tem extensão). Os formatos \
                 suportados são .glb, .gltf, .obj, .dae, .3ds e .fbx."
            ),
            Self::ArquivoGrandeDemais { tamanho, maximo } => write!(
                f,
                "O arquivo é grande demais: tem {tamanho} bytes e o máximo permitido é {maximo}."
            ),
            Self::Es(mensagem) => write!(f, "Não foi possível ler o arquivo: {mensagem}."),
            Self::SkpPeloLeitorSkp => {
                write!(f, "Este programa foi compilado sem o leitor de .skp.")
            }
            Self::LeitorSkp(mensagem) => write!(f, "{mensagem}"),
            Self::Cancelado => write!(f, "Importação cancelada."),
        }
    }
}

impl std::error::Error for ErroImportacao {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Gltf(erro) => Some(erro),
            Self::Obj(erro) => Some(erro),
            Self::Collada(erro) => Some(erro),
            Self::TresDs(erro) => Some(erro),
            Self::Fbx(erro) => Some(erro),
            Self::FormatoDesconhecido { .. }
            | Self::ArquivoGrandeDemais { .. }
            | Self::Es(_)
            | Self::SkpPeloLeitorSkp
            | Self::LeitorSkp(_)
            | Self::Cancelado => None,
        }
    }
}

// Um cancelamento vira `ErroImportacao::Cancelado` em qualquer formato, para quem lê não precisar
// conhecer o formato para saber que a leitura foi cancelada.

impl From<ErroGltf> for ErroImportacao {
    fn from(erro: ErroGltf) -> Self {
        match erro {
            ErroGltf::Cancelado => Self::Cancelado,
            outro => Self::Gltf(outro),
        }
    }
}

impl From<ErroObj> for ErroImportacao {
    fn from(erro: ErroObj) -> Self {
        match erro {
            ErroObj::Cena(ErroCena::Cancelado) => Self::Cancelado,
            outro => Self::Obj(outro),
        }
    }
}

impl From<ErroCollada> for ErroImportacao {
    fn from(erro: ErroCollada) -> Self {
        match erro {
            ErroCollada::Cena(ErroCena::Cancelado) => Self::Cancelado,
            outro => Self::Collada(outro),
        }
    }
}

impl From<Erro3ds> for ErroImportacao {
    fn from(erro: Erro3ds) -> Self {
        match erro {
            Erro3ds::Cena(ErroCena::Cancelado) => Self::Cancelado,
            outro => Self::TresDs(outro),
        }
    }
}

impl From<ErroFbx> for ErroImportacao {
    fn from(erro: ErroFbx) -> Self {
        match erro {
            ErroFbx::Cena(ErroCena::Cancelado) => Self::Cancelado,
            outro => Self::Fbx(outro),
        }
    }
}

/// Classificação resumida do motivo pelo qual um arquivo não pôde ser importado (para o laudo B18).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum CodigoDeMotivo {
    /// Arquivo não encontrado, sem permissão ou falha de leitura do sistema operacional.
    ArquivoNaoEncontradoOuLeitura,
    /// Formato desconhecido ou incompatível com a extensão.
    FormatoDesconhecido,
    /// Arquivo corrompido, truncado ou com estrutura inválida.
    ArquivoCorrompidoOuTruncado,
    /// Arquivo acima dos limites de segurança (tamanho, nós ou triângulos).
    LimiteExcedido,
    /// Recurso não suportado pelo importador (por exemplo compressão Draco ou pele/ossos).
    RecursoNaoSuportado,
    /// Hierarquia inválida (ciclo ou nó com dois pais).
    HierarquiaInvalida,
    /// Leitura cancelada pelo usuário.
    Cancelado,
    /// Outro erro de importação.
    Outro,
}

impl ErroImportacao {
    /// Devolve o código e uma explicação em português simples para o laudo quando o arquivo não abre (B18).
    pub fn motivo_para_laudo(&self) -> (CodigoDeMotivo, String) {
        let codigo = match self {
            Self::Es(_) => CodigoDeMotivo::ArquivoNaoEncontradoOuLeitura,
            Self::FormatoDesconhecido { .. } => CodigoDeMotivo::FormatoDesconhecido,
            Self::ArquivoGrandeDemais { .. } => CodigoDeMotivo::LimiteExcedido,
            Self::Cancelado => CodigoDeMotivo::Cancelado,
            Self::SkpPeloLeitorSkp => CodigoDeMotivo::RecursoNaoSuportado,
            Self::LeitorSkp(_) => CodigoDeMotivo::ArquivoCorrompidoOuTruncado,
            Self::Gltf(e) => match e {
                ErroGltf::LimiteExcedido { .. } => CodigoDeMotivo::LimiteExcedido,
                ErroGltf::DracoNaoSuportado
                | ErroGltf::ExtensaoObrigatoriaNaoSuportada(_)
                | ErroGltf::RecursoNaoSuportado { .. }
                | ErroGltf::BufferExternoNaoSuportado { .. } => CodigoDeMotivo::RecursoNaoSuportado,
                ErroGltf::HierarquiaInvalida { .. } => CodigoDeMotivo::HierarquiaInvalida,
                ErroGltf::Cancelado => CodigoDeMotivo::Cancelado,
                _ => CodigoDeMotivo::ArquivoCorrompidoOuTruncado,
            },
            Self::Obj(e) => match e {
                ErroObj::FaceGrandeDemais { .. }
                | ErroObj::Cena(ErroCena::LimiteExcedido { .. }) => CodigoDeMotivo::LimiteExcedido,
                ErroObj::RecursoNaoSuportado { .. } => CodigoDeMotivo::RecursoNaoSuportado,
                ErroObj::Cena(ErroCena::HierarquiaInvalida { .. }) => {
                    CodigoDeMotivo::HierarquiaInvalida
                }
                ErroObj::Cena(ErroCena::Cancelado) => CodigoDeMotivo::Cancelado,
                _ => CodigoDeMotivo::ArquivoCorrompidoOuTruncado,
            },
            Self::Collada(e) => match e {
                ErroCollada::Cena(ErroCena::LimiteExcedido { .. }) => {
                    CodigoDeMotivo::LimiteExcedido
                }
                ErroCollada::RecursoNaoSuportado { .. } => CodigoDeMotivo::RecursoNaoSuportado,
                ErroCollada::Cena(ErroCena::HierarquiaInvalida { .. }) => {
                    CodigoDeMotivo::HierarquiaInvalida
                }
                ErroCollada::Cena(ErroCena::Cancelado) => CodigoDeMotivo::Cancelado,
                _ => CodigoDeMotivo::ArquivoCorrompidoOuTruncado,
            },
            Self::TresDs(e) => match e {
                Erro3ds::Cena(ErroCena::LimiteExcedido { .. }) => CodigoDeMotivo::LimiteExcedido,
                Erro3ds::Cena(ErroCena::HierarquiaInvalida { .. }) => {
                    CodigoDeMotivo::HierarquiaInvalida
                }
                Erro3ds::Cena(ErroCena::Cancelado) => CodigoDeMotivo::Cancelado,
                _ => CodigoDeMotivo::ArquivoCorrompidoOuTruncado,
            },
            Self::Fbx(e) => match e {
                ErroFbx::LimiteExcedido { .. } | ErroFbx::Cena(ErroCena::LimiteExcedido { .. }) => {
                    CodigoDeMotivo::LimiteExcedido
                }
                ErroFbx::RecursoNaoSuportado { .. } => CodigoDeMotivo::RecursoNaoSuportado,
                ErroFbx::Cena(ErroCena::HierarquiaInvalida { .. }) => {
                    CodigoDeMotivo::HierarquiaInvalida
                }
                ErroFbx::Cena(ErroCena::Cancelado) => CodigoDeMotivo::Cancelado,
                _ => CodigoDeMotivo::ArquivoCorrompidoOuTruncado,
            },
        };
        (codigo, self.to_string())
    }
}
