//! Importador de modelos 3D do Axiordos Arq.
//!
//! Modelos importados (glTF do plugin do SketchUp, OBJ, Collada, 3DS, FBX...) chegam como
//! malhas de triângulos. Este pacote sugere ao usuário quais peças são chapas
//! (painéis de MDF), já com as medidas.
//!
//! # Partes
//!
//! - [`candidatas`]: a função pura de medição de chapa e a separação de corpos soltos.
//! - [`cena`]: a [`Cena`] comum a todos os formatos (nós, malhas, materiais,
//!   texturas, unidade e eixo), com a medição por nó e por corpo solto.
//! - [`gltf`], [`obj`], [`collada`], [`tres_ds`], [`fbx`]: um leitor por formato
//!   (todos implementados), cada um com o seu tipo de erro.
//! - [`recursos`]: de onde vêm os arquivos externos (`.bin`, `.mtl`, texturas), sem
//!   nunca sair da pasta do modelo.
//! - A entrada única: [`ler_arquivo`] (por caminho) e [`ler_bytes`] (por bytes), com a
//!   detecção do formato em [`Formato::detectar`].
//!
//! # Uso
//!
//! A entrada única é [`ler_arquivo`]: recebe o caminho, detecta o formato (glTF/GLB,
//! OBJ, Collada ou 3DS) pelo conteúdo e pela extensão, lê com os arquivos externos
//! procurados só na pasta do modelo e devolve a [`Cena`] com as medições. [`ler_bytes`]
//! faz o mesmo a partir de bytes e de um formato já conhecido. Os leitores de cada
//! formato também são públicos, para quem precisa de um deles diretamente.
//!
//! A interface (telas) fica para etapas posteriores.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod acompanhamento;
pub mod candidatas;
pub mod cena;
pub mod collada;
mod erro;
pub mod escrita_glb;
pub mod fbx;
pub mod gltf;
mod imagens;
pub mod obj;
pub mod recursos;
pub mod tres_ds;
mod triangular;

pub use acompanhamento::{Acompanhamento, Progresso};
pub use cena::{Cena, CodigoDeOcorrencia, Formato, Ocorrencia, Opcoes};
pub use erro::{CodigoDeMotivo, ErroImportacao};
/// Tipos JSON dos extras (`Cena::extras`, `No::extras`...), reexportados para quem monta extras
/// sem declarar `serde_json` no próprio `Cargo.toml`.
pub use serde_json::{Map, Value};

use recursos::{Recursos, RecursosDaPasta};
use std::io::Read;
use std::path::Path;

/// Os primeiros 21 bytes de um FBX binário (a assinatura seguida do byte zero).
const ASSINATURA_FBX_BINARIO: &[u8] = b"Kaydara FBX Binary  \x00";

impl Formato {
    /// Descobre o formato de um arquivo pelo conteúdo e, na falta de pista no conteúdo,
    /// pela extensão (sem diferenciar maiúsculas de minúsculas).
    ///
    /// - começa com `FF FE FF 0E` (cabeçalho do SketchUp): [`Formato::Skp`];
    /// - começa com `glTF`: [`Formato::Glb`];
    /// - começa com os bytes `4D 4D` e a extensão é `3ds` ou não há extensão:
    ///   [`Formato::TresDs`];
    /// - começa com `<` (depois de BOM UTF-8 e espaços) e a extensão é `dae` ou não há
    ///   extensão: [`Formato::Collada`];
    /// - começa com `{` (depois de BOM e espaços): [`Formato::Gltf`];
    /// - começa com `Kaydara FBX Binary  \0`: [`Formato::Fbx`] (FBX binário);
    /// - começa com `; FBX` (depois de BOM e espaços): [`Formato::Fbx`] (FBX ASCII);
    /// - senão, pela extensão: `glb`, `gltf`, `obj`, `dae`, `3ds`, `fbx` ou `skp`.
    ///
    /// Devolve `None` se nada bate. Extensão vazia vale como "sem extensão".
    pub fn detectar(extensao: Option<&str>, bytes: &[u8]) -> Option<Formato> {
        let extensao = extensao
            .filter(|e| !e.is_empty())
            .map(str::to_ascii_lowercase);
        let extensao = extensao.as_deref();
        if bytes.starts_with(&[0xFF, 0xFE, 0xFF, 0x0E]) {
            return Some(Formato::Skp);
        }
        if bytes.starts_with(b"glTF") {
            return Some(Formato::Glb);
        }
        if bytes.starts_with(&[0x4D, 0x4D]) && matches!(extensao, None | Some("3ds")) {
            return Some(Formato::TresDs);
        }
        if bytes.starts_with(ASSINATURA_FBX_BINARIO) {
            return Some(Formato::Fbx);
        }
        let sem_bom = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
        let primeiro = sem_bom.iter().find(|b| !b.is_ascii_whitespace());
        match primeiro {
            Some(b'<') if matches!(extensao, None | Some("dae")) => {
                return Some(Formato::Collada);
            }
            Some(b'{') => return Some(Formato::Gltf),
            Some(b';') if sem_bom.trim_ascii_start().starts_with(b"; FBX") => {
                return Some(Formato::Fbx);
            }
            _ => {}
        }
        match extensao? {
            "glb" => Some(Formato::Glb),
            "gltf" => Some(Formato::Gltf),
            "obj" => Some(Formato::Obj),
            "dae" => Some(Formato::Collada),
            "3ds" => Some(Formato::TresDs),
            "fbx" => Some(Formato::Fbx),
            "skp" => Some(Formato::Skp),
            _ => None,
        }
    }
}

/// Lê um modelo 3D de `bytes` no `formato` dado e devolve a [`Cena`] com as medições.
///
/// Os arquivos externos que o formato peça (`.bin`, `.mtl`, texturas) vêm de
/// `recursos`. Veja [`Formato::detectar`] para descobrir o formato.
///
/// Um `.skp` ([`Formato::Skp`]) não é lido aqui: devolve [`ErroImportacao::SkpPeloLeitorSkp`].
/// É [`ler_bytes_acompanhado`] sem cancelamento e sem progresso.
pub fn ler_bytes(
    formato: Formato,
    bytes: &[u8],
    recursos: &dyn Recursos,
    opcoes: &Opcoes,
) -> Result<Cena, ErroImportacao> {
    ler_bytes_acompanhado(formato, bytes, recursos, opcoes, &Acompanhamento::default())
}

/// Como [`ler_bytes`], com cancelamento e progresso: quem pede pode parar a leitura com
/// [`Acompanhamento::cancelar`] (devolve [`ErroImportacao::Cancelado`]) e acompanhar a etapa
/// com [`Acompanhamento::progresso`].
pub fn ler_bytes_acompanhado(
    formato: Formato,
    bytes: &[u8],
    recursos: &dyn Recursos,
    opcoes: &Opcoes,
    acomp: &Acompanhamento,
) -> Result<Cena, ErroImportacao> {
    Ok(match formato {
        Formato::Glb => gltf::ler_glb_com_recursos_acompanhado(bytes, recursos, opcoes, acomp)?,
        Formato::Gltf => gltf::ler_gltf_acompanhado(bytes, recursos, opcoes, acomp)?,
        Formato::Obj => obj::ler_obj_acompanhado(bytes, recursos, opcoes, acomp)?,
        Formato::Collada => collada::ler_collada_acompanhado(bytes, recursos, opcoes, acomp)?,
        Formato::TresDs => tres_ds::ler_3ds_acompanhado(bytes, recursos, opcoes, acomp)?,
        Formato::Fbx => fbx::ler_fbx_acompanhado(bytes, recursos, opcoes, acomp)?,
        Formato::Skp => return Err(ErroImportacao::SkpPeloLeitorSkp),
    })
}

/// Lê um modelo 3D de um arquivo: detecta o formato (conteúdo e extensão) e lê, com os
/// arquivos externos procurados na pasta do próprio arquivo (sem nunca sair dela).
///
/// Só lê arquivo comum: pasta, FIFO e dispositivo são recusados antes de abrir
/// ([`ErroImportacao::Es`]). O tamanho é conferido pelos metadados, contra
/// [`cena::Limites::tamanho_max_bytes`], antes de ler
/// ([`ErroImportacao::ArquivoGrandeDemais`]).
pub fn ler_arquivo(caminho: &Path, opcoes: &Opcoes) -> Result<Cena, ErroImportacao> {
    let es = |e: std::io::Error| ErroImportacao::Es(recursos::mensagem_es(&e).to_string());
    let nao_comum = || ErroImportacao::Es(recursos::MENSAGEM_NAO_E_ARQUIVO_COMUM.to_string());
    // Confere o tipo ANTES de abrir: abrir um FIFO (pipe) para leitura trava até
    // aparecer um escritor.
    if !std::fs::metadata(caminho).map_err(es)?.is_file() {
        return Err(nao_comum());
    }
    let mut arquivo = std::fs::File::open(caminho).map_err(es)?;
    let metadados = arquivo.metadata().map_err(es)?;
    if !metadados.is_file() {
        return Err(nao_comum());
    }
    let maximo = opcoes.limites.tamanho_max_bytes as u64;
    if metadados.len() > maximo {
        return Err(ErroImportacao::ArquivoGrandeDemais {
            tamanho: metadados.len(),
            maximo,
        });
    }
    // O arquivo pode crescer depois dos metadados: lê no máximo um byte além do limite.
    let mut bytes = Vec::with_capacity(metadados.len() as usize);
    arquivo
        .by_ref()
        .take(maximo.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(es)?;
    if bytes.len() as u64 > maximo {
        return Err(ErroImportacao::ArquivoGrandeDemais {
            tamanho: bytes.len() as u64,
            maximo,
        });
    }

    let extensao = caminho.extension().and_then(|e| e.to_str());
    let formato =
        Formato::detectar(extensao, &bytes).ok_or_else(|| ErroImportacao::FormatoDesconhecido {
            extensao: caminho
                .extension()
                .map(|e| e.to_string_lossy().into_owned()),
        })?;
    let pasta = match caminho.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    ler_bytes(formato, &bytes, &RecursosDaPasta::nova(pasta), opcoes)
}
