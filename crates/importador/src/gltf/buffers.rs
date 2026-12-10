//! Resolução dos buffers do arquivo: bloco BIN do `.glb`, `data:` e arquivos externos.

use super::erro::ErroGltf;
use super::json::BufferJson;
use super::uri::{Endereco, interpretar};
use crate::recursos::{ErroRecurso, Recursos};

/// Os bytes de cada buffer com `uri` (`None` para os demais).
pub(super) type Externos = Vec<Option<Vec<u8>>>;

/// Lê os buffers que têm `uri` (embutidos por `data:` ou externos, pedidos a
/// `recursos`). Devolve um item por buffer do arquivo: `None` para os que não têm `uri`
/// (o bloco BIN do `.glb` ou buffer sem dados, que o chamador resolve), e o total de bytes
/// dos arquivos externos lidos.
///
/// Buffers com `EXT_meshopt_compression.fallback: true` não são lidos (devolvem `None`). Os
/// bufferViews que apontam para eles são descomprimidos do buffer da extensão.
///
/// Cada buffer lido tem de ter pelo menos `byteLength` bytes (se tiver mais, só o
/// começo é usado). Os bytes dos arquivos externos são cobrados de um orçamento:
/// `tamanho_max_bytes` menos o tamanho do arquivo principal. Os `data:` não entram na
/// conta, pois já fazem parte do arquivo principal (o base64 decodificado é menor que
/// o texto) e portanto a memória deles é proporcional ao arquivo. Quem chama usa esse total
/// como "bytes do arquivo" para o teto dos dados descomprimidos (ver `meshopt::orcamento`).
pub(super) fn carregar(
    buffers: &[BufferJson],
    recursos: &dyn Recursos,
    tamanho_principal: usize,
    tamanho_max_bytes: usize,
) -> Result<(Externos, usize), ErroGltf> {
    let orcamento_inicial = tamanho_max_bytes.saturating_sub(tamanho_principal);
    let mut orcamento = orcamento_inicial;
    let mut lidos = Vec::with_capacity(buffers.len());
    for (indice, buffer) in buffers.iter().enumerate() {
        // Um reserva `fallback` não é lido: o leitor que conhece a extensão descomprime do
        // buffer comprimido (e não cobra o orçamento dele).
        let Some(uri) = buffer
            .uri
            .as_ref()
            .filter(|_| !buffer.e_reserva_de_fallback())
        else {
            lidos.push(None);
            continue;
        };
        let bytes = match interpretar(uri) {
            Ok(Endereco::Embutido(bytes)) => bytes,
            Ok(Endereco::Caminho(nome)) => {
                let bytes = recursos
                    .ler(&nome, orcamento)
                    .map_err(|erro| ErroGltf::Recurso {
                        nome: nome.clone(),
                        erro,
                    })?;
                // `Recursos` já respeita o máximo, mas não se confia nisso para o orçamento.
                let Some(resto) = orcamento.checked_sub(bytes.len()) else {
                    return Err(ErroGltf::Recurso {
                        nome,
                        erro: ErroRecurso::GrandeDemais { maximo: orcamento },
                    });
                };
                orcamento = resto;
                bytes
            }
            Err(motivo) => {
                return Err(ErroGltf::UriInvalida {
                    buffer: indice,
                    motivo,
                });
            }
        };
        if bytes.len() < buffer.byte_length {
            return Err(ErroGltf::TamanhoInconsistente(format!(
                "o buffer {indice} declara {} bytes, mas o endereço dele só tem {}",
                buffer.byte_length,
                bytes.len()
            )));
        }
        lidos.push(Some(bytes));
    }
    Ok((lidos, orcamento_inicial - orcamento))
}
