//! O erro da entrada única ([`crate::ler_bytes`] e [`crate::ler_arquivo`]).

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
    /// aqui dentro).
    SkpPeloLeitorSkp,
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
            Self::SkpPeloLeitorSkp => write!(
                f,
                "Arquivos .skp são lidos pelo leitor de .skp, e não pelo importador de modelos \
                 3D."
            ),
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
            | Self::SkpPeloLeitorSkp => None,
        }
    }
}

impl From<ErroGltf> for ErroImportacao {
    fn from(erro: ErroGltf) -> Self {
        Self::Gltf(erro)
    }
}

impl From<ErroObj> for ErroImportacao {
    fn from(erro: ErroObj) -> Self {
        Self::Obj(erro)
    }
}

impl From<ErroCollada> for ErroImportacao {
    fn from(erro: ErroCollada) -> Self {
        Self::Collada(erro)
    }
}

impl From<Erro3ds> for ErroImportacao {
    fn from(erro: Erro3ds) -> Self {
        Self::TresDs(erro)
    }
}

impl From<ErroFbx> for ErroImportacao {
    fn from(erro: ErroFbx) -> Self {
        Self::Fbx(erro)
    }
}
