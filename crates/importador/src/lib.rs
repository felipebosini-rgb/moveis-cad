//! Importador de modelos 3D do Axiordos Arq.
//!
//! Modelos importados (glTF do plugin do SketchUp, OBJ, Collada, 3DS...) chegam como
//! malhas de triângulos. Este pacote sugere ao usuário quais peças são chapas
//! (painéis de MDF), já com as medidas.
//!
//! # Partes
//!
//! - [`candidatas`]: a função pura de medição de chapa e a separação de corpos soltos.
//! - [`cena`]: a [`Cena`] comum a todos os formatos (nós, malhas, materiais,
//!   texturas, unidade e eixo), com a medição por nó e por corpo solto.
//! - [`gltf`], [`obj`], [`collada`], [`tres_ds`]: um leitor por formato, cada um com o
//!   seu tipo de erro.
//! - [`recursos`]: de onde vêm os arquivos externos (`.bin`, `.mtl`, texturas), sem
//!   nunca sair da pasta do modelo.
//! - A entrada única: [`ler_arquivo`] (por caminho) e [`ler_bytes`] (por bytes), com a
//!   detecção do formato em [`Formato::detectar`].
//!
//! Interface ainda fica para etapas posteriores.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod candidatas;
pub mod cena;
pub mod collada;
mod erro;
pub mod gltf;
pub mod obj;
pub mod recursos;
pub mod tres_ds;
#[allow(dead_code)] // usado pelos leitores de OBJ e Collada (tarefas 4 e 6)
mod triangular;

pub use cena::{Cena, Formato, Opcoes};
pub use erro::ErroImportacao;

use recursos::{Recursos, RecursosDaPasta};
use std::io::Read;
use std::path::Path;

impl Formato {
    /// Descobre o formato de um arquivo pelo conteúdo e, na falta de pista no conteúdo,
    /// pela extensão (sem diferenciar maiúsculas de minúsculas).
    ///
    /// - começa com `glTF`: [`Formato::Glb`];
    /// - começa com os bytes `4D 4D` e a extensão é `3ds` ou não há extensão:
    ///   [`Formato::TresDs`];
    /// - começa com `<` (depois de BOM UTF-8 e espaços) e a extensão é `dae` ou não há
    ///   extensão: [`Formato::Collada`];
    /// - começa com `{` (depois de BOM e espaços): [`Formato::Gltf`];
    /// - senão, pela extensão: `glb`, `gltf`, `obj`, `dae` ou `3ds`.
    ///
    /// Devolve `None` se nada bate. Extensão vazia vale como "sem extensão".
    pub fn detectar(extensao: Option<&str>, bytes: &[u8]) -> Option<Formato> {
        let extensao = extensao
            .filter(|e| !e.is_empty())
            .map(str::to_ascii_lowercase);
        let extensao = extensao.as_deref();
        if bytes.starts_with(b"glTF") {
            return Some(Formato::Glb);
        }
        if bytes.starts_with(&[0x4D, 0x4D]) && matches!(extensao, None | Some("3ds")) {
            return Some(Formato::TresDs);
        }
        let sem_bom = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
        let primeiro = sem_bom.iter().find(|b| !b.is_ascii_whitespace());
        match primeiro {
            Some(b'<') if matches!(extensao, None | Some("dae")) => {
                return Some(Formato::Collada);
            }
            Some(b'{') => return Some(Formato::Gltf),
            _ => {}
        }
        match extensao? {
            "glb" => Some(Formato::Glb),
            "gltf" => Some(Formato::Gltf),
            "obj" => Some(Formato::Obj),
            "dae" => Some(Formato::Collada),
            "3ds" => Some(Formato::TresDs),
            _ => None,
        }
    }
}

/// Lê um modelo 3D de `bytes` no `formato` dado e devolve a [`Cena`] com as medições.
///
/// Os arquivos externos que o formato peça (`.bin`, `.mtl`, texturas) vêm de
/// `recursos`. Veja [`Formato::detectar`] para descobrir o formato.
pub fn ler_bytes(
    formato: Formato,
    bytes: &[u8],
    recursos: &dyn Recursos,
    opcoes: &Opcoes,
) -> Result<Cena, ErroImportacao> {
    Ok(match formato {
        Formato::Glb => gltf::ler_glb_com_recursos(bytes, recursos, opcoes)?,
        Formato::Gltf => gltf::ler_gltf(bytes, recursos, opcoes)?,
        Formato::Obj => obj::ler_obj(bytes, recursos, opcoes)?,
        Formato::Collada => collada::ler_collada(bytes, recursos, opcoes)?,
        Formato::TresDs => tres_ds::ler_3ds(bytes, recursos, opcoes)?,
    })
}

/// Lê um modelo 3D de um arquivo: detecta o formato (conteúdo e extensão) e lê, com os
/// arquivos externos procurados na pasta do próprio arquivo (sem nunca sair dela).
///
/// O tamanho do arquivo é conferido pelos metadados, contra
/// [`cena::Limites::tamanho_max_bytes`], antes de ler.
pub fn ler_arquivo(caminho: &Path, opcoes: &Opcoes) -> Result<Cena, ErroImportacao> {
    let es = |e: std::io::Error| ErroImportacao::Es(e.to_string());
    let mut arquivo = std::fs::File::open(caminho).map_err(es)?;
    let metadados = arquivo.metadata().map_err(es)?;
    if !metadados.is_file() {
        return Err(ErroImportacao::Es("não é um arquivo".to_string()));
    }
    let maximo = opcoes.limites.tamanho_max_bytes as u64;
    if metadados.len() > maximo {
        return Err(ErroImportacao::Es(format!(
            "o arquivo tem {} bytes, e o máximo permitido é {maximo}",
            metadados.len()
        )));
    }
    // O arquivo pode crescer depois dos metadados: lê no máximo um byte além do limite.
    let mut bytes = Vec::with_capacity(metadados.len() as usize);
    arquivo
        .by_ref()
        .take(maximo.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(es)?;
    if bytes.len() as u64 > maximo {
        return Err(ErroImportacao::Es(format!(
            "o arquivo passa do máximo permitido de {maximo} bytes"
        )));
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
