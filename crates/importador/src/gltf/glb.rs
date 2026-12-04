//! Contêiner GLB: cabeçalho de 12 bytes e blocos (JSON, BIN e desconhecidos).

use super::erro::ErroGltf;

const MAGIC: &[u8; 4] = b"glTF";
const TIPO_JSON: u32 = 0x4E4F_534A;
const TIPO_BIN: u32 = 0x004E_4942;
const TAMANHO_CABECALHO: usize = 12;
const TAMANHO_CABECALHO_BLOCO: usize = 8;

/// Os blocos úteis do arquivo.
pub(super) struct Glb<'a> {
    /// Conteúdo do bloco JSON (com o preenchimento de espaços, se houver).
    pub json: &'a [u8],
    /// Conteúdo do primeiro bloco BIN, se existir (com o preenchimento).
    pub bin: Option<&'a [u8]>,
}

fn u32_le(bytes: &[u8], posicao: usize) -> Option<u32> {
    let fim = posicao.checked_add(4)?;
    let quatro: [u8; 4] = bytes.get(posicao..fim)?.try_into().ok()?;
    Some(u32::from_le_bytes(quatro))
}

fn para_usize(valor: u32) -> Result<usize, ErroGltf> {
    usize::try_from(valor).map_err(|_| {
        ErroGltf::TamanhoInconsistente("um bloco é grande demais para esta plataforma".into())
    })
}

/// Confere o cabeçalho e separa os blocos. Blocos desconhecidos são ignorados.
pub(super) fn separar(bytes: &[u8]) -> Result<Glb<'_>, ErroGltf> {
    let cabecalho_curto =
        ErroGltf::CabecalhoInvalido("o arquivo é menor que o cabeçalho de 12 bytes");
    if bytes.len() < TAMANHO_CABECALHO {
        return Err(cabecalho_curto);
    }
    if bytes.get(..4) != Some(MAGIC.as_slice()) {
        return Err(ErroGltf::CabecalhoInvalido(
            "o arquivo não começa com a assinatura \"glTF\" (não é um .glb)",
        ));
    }
    let versao = u32_le(bytes, 4).ok_or_else(|| cabecalho_curto.clone())?;
    if versao != 2 {
        return Err(ErroGltf::VersaoNaoSuportada(versao));
    }
    let declarado = u32_le(bytes, 8).ok_or(cabecalho_curto)?;
    if para_usize(declarado)? != bytes.len() {
        return Err(ErroGltf::TamanhoInconsistente(format!(
            "o cabeçalho declara {declarado} bytes, mas o arquivo tem {}",
            bytes.len()
        )));
    }

    let mut json: Option<&[u8]> = None;
    let mut bin: Option<&[u8]> = None;
    let mut posicao = TAMANHO_CABECALHO;
    let mut numero_do_bloco = 0usize;
    while posicao < bytes.len() {
        let falta_cabecalho = || {
            ErroGltf::TamanhoInconsistente(format!(
                "sobraram {} bytes no fim do arquivo, menos que um cabeçalho de bloco",
                bytes.len() - posicao
            ))
        };
        let tamanho = u32_le(bytes, posicao).ok_or_else(falta_cabecalho)?;
        let tipo = u32_le(bytes, posicao + 4).ok_or_else(falta_cabecalho)?;
        let tamanho = para_usize(tamanho)?;
        let inicio = posicao + TAMANHO_CABECALHO_BLOCO;
        let conteudo = inicio
            .checked_add(tamanho)
            .and_then(|fim| bytes.get(inicio..fim))
            .ok_or_else(|| {
                ErroGltf::TamanhoInconsistente(format!(
                    "o bloco {numero_do_bloco} declara {tamanho} bytes, mas o arquivo termina antes"
                ))
            })?;
        if numero_do_bloco == 0 && tipo != TIPO_JSON {
            return Err(ErroGltf::CabecalhoInvalido(
                "o primeiro bloco do arquivo não é o JSON",
            ));
        }
        match tipo {
            TIPO_JSON if json.is_none() => json = Some(conteudo),
            TIPO_BIN if bin.is_none() => bin = Some(conteudo),
            _ => {} // blocos desconhecidos (ou repetidos) são ignorados
        }
        posicao = inicio + tamanho;
        numero_do_bloco += 1;
    }
    let json = json.ok_or(ErroGltf::CabecalhoInvalido(
        "o arquivo não tem o bloco JSON",
    ))?;
    Ok(Glb { json, bin })
}
