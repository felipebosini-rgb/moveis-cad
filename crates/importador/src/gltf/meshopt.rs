//! `EXT_meshopt_compression`: descompressão dos bufferViews comprimidos, em Rust puro.
//!
//! Os decodificadores estão em `meshopt/codec.rs` (atributos com o codec de vértices versão 0,
//! triângulos e sequência de índices) e `meshopt/filtros.rs` (octaédrico, quatérnio e
//! exponencial), segundo o Apêndice A e o Apêndice B da especificação. Só os cabeçalhos da
//! especificação são aceitos (`0xa0`, `0xe1`, `0xd1`).
//!
//! Só são descomprimidos os bufferViews que os acessores lidos pelo leitor usam (ver
//! [`super::malha::visoes_lidas`]). Antes de alocar qualquer coisa, confere-se que os dados
//! comprimidos podem produzir o tamanho pedido (a proporção de cada modo) e que o tamanho
//! cabe no orçamento; o vetor é reservado uma vez e preenchido sem cópia. Um bufferView
//! comprimido não lido não é descomprimido, então um dado ruim nele não derruba a leitura.
//!
//! Um bufferView comprimido é lido do seu próprio buffer (o "reserva", com os dados já
//! descomprimidos) quando a extensão não é obrigatória e esse buffer tem os dados; caso
//! contrário é descomprimido a partir do buffer da extensão, que precisa ter dados (`uri` ou
//! bloco BIN). Um buffer marcado com `fallback: true` não é lido (é só o reserva para quem
//! não conhece a extensão). O nome antigo `MESHOPT_compression` não é suportado.

mod codec;
mod filtros;
#[cfg(test)]
mod testes;

use super::Limites;
use super::acessor::Visao;
use super::erro::ErroGltf;
use super::json::{Raiz, VisaoJson};
use serde::Deserialize;
use serde_json::Value;

const EXTENSAO: &str = "EXT_meshopt_compression";
const NOME_ANTIGO: &str = "MESHOPT_compression";

/// Os campos da extensão, dentro do `extensions` do bufferView.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExtensaoJson {
    buffer: usize,
    #[serde(default)]
    byte_offset: usize,
    byte_length: usize,
    byte_stride: usize,
    count: usize,
    mode: String,
    filter: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Modo {
    Atributos,
    Triangulos,
    Indices,
}

impl Modo {
    fn nome(self) -> &'static str {
        match self {
            Self::Atributos => "ATTRIBUTES",
            Self::Triangulos => "TRIANGLES",
            Self::Indices => "INDICES",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Filtro {
    Nenhum,
    Octaedrico,
    Quaternion,
    Exponencial,
}

/// Quantos bytes descomprimidos um byte comprimido pode render no máximo: o pior caso do codec
/// de atributos (ver [`conferir_proporcao`]), que é também o teto do total por arquivo.
const FATOR_MAXIMO_DESCOMPRESSAO: usize = 64;

/// Orçamento dos dados descomprimidos de um arquivo, em bytes: o que sobra de
/// `tamanho_max_bytes` depois do arquivo (o principal e os externos lidos) e, no máximo,
/// `FATOR_MAXIMO_DESCOMPRESSAO` vezes o tamanho do arquivo.
///
/// O teto vale para o **total** de todos os bufferViews, porque vários deles podem apontar
/// para a mesma região comprimida: cada um passa sozinho na proporção do seu modo, mas juntos
/// renderiam `N` vezes o que o arquivo tem. Um arquivo legítimo nunca passa do teto, já que
/// cada região comprimida está no arquivo e rende no máximo o fator por byte.
pub(super) fn orcamento(tamanho_max_bytes: usize, bytes_do_arquivo: usize) -> usize {
    tamanho_max_bytes
        .saturating_sub(bytes_do_arquivo)
        .min(FATOR_MAXIMO_DESCOMPRESSAO.saturating_mul(bytes_do_arquivo))
}

/// Descomprime os bufferViews com a extensão que os acessores lidos usam. Devolve, por
/// bufferView, [`Visao::Direta`] (lido do próprio buffer, sem compressão ou pelo reserva),
/// [`Visao::Descomprimida`] (bytes já descomprimidos) ou [`Visao::NaoLida`] (comprimido, mas
/// nenhum acessor lido o usa, então não é descomprimido).
///
/// `buffers` tem os bytes de cada buffer do arquivo (`None` para os sem dados) e
/// `orcamento` é o teto do total descomprimido do arquivo (ver [`orcamento`]).
/// `lidas` tem, por bufferView, se algum acessor lido o usa.
pub(super) fn descomprimir(
    raiz: &Raiz,
    buffers: &[Option<&[u8]>],
    orcamento: usize,
    limites: &Limites,
    lidas: &[bool],
) -> Result<Vec<Visao>, ErroGltf> {
    let obrigatoria = raiz.extensions_required.iter().any(|e| e == EXTENSAO);
    let mut descompressor = Descompressor {
        raiz,
        buffers,
        limites,
        teto: orcamento,
        orcamento,
        triangulos: 0,
    };
    let mut saida = Vec::with_capacity(raiz.buffer_views.len());
    for (indice, visao) in raiz.buffer_views.iter().enumerate() {
        let extensoes = visao.extensions.as_ref();
        if extensoes.and_then(|e| e.get(NOME_ANTIGO)).is_some() {
            return Err(ErroGltf::RecursoNaoSuportado {
                onde: format!("bufferView {indice}"),
                o_que: format!(
                    "a extensão {NOME_ANTIGO} (nome antigo de {EXTENSAO}) ainda não é suportada; \
                     exporte com {EXTENSAO}"
                ),
            });
        }
        let Some(bruto) = extensoes.and_then(|e| e.get(EXTENSAO)) else {
            saida.push(Visao::Direta);
            continue;
        };
        if !lidas.get(indice).copied().unwrap_or(false) {
            saida.push(Visao::NaoLida);
            continue;
        }
        if !obrigatoria && reserva_disponivel(raiz, visao, buffers) {
            saida.push(Visao::Direta);
            continue;
        }
        saida.push(Visao::Descomprimida(
            descompressor.visao(indice, visao, bruto)?,
        ));
    }
    Ok(saida)
}

/// O bufferView core aponta para o reserva descomprimido, e esse buffer tem os dados.
fn reserva_disponivel(raiz: &Raiz, visao: &VisaoJson, buffers: &[Option<&[u8]>]) -> bool {
    let Some(Some(bytes)) = buffers.get(visao.buffer) else {
        return false;
    };
    let Some(declarado) = raiz.buffers.get(visao.buffer) else {
        return false;
    };
    let disponivel = bytes.len().min(declarado.byte_length);
    visao
        .byte_offset
        .checked_add(visao.byte_length)
        .is_some_and(|fim| fim <= disponivel)
}

/// Estado da descompressão de um arquivo: o teto do total descomprimido, o que sobra dele e os
/// triângulos já decodificados (somados em todos os bufferViews, para o limite de
/// `max_triangulos_lidos`).
struct Descompressor<'a> {
    raiz: &'a Raiz,
    buffers: &'a [Option<&'a [u8]>],
    limites: &'a Limites,
    teto: usize,
    orcamento: usize,
    triangulos: usize,
}

impl Descompressor<'_> {
    fn visao(
        &mut self,
        indice: usize,
        visao: &VisaoJson,
        bruto: &Value,
    ) -> Result<Vec<u8>, ErroGltf> {
        let invalido = |motivo: String| ErroGltf::DadoInvalido {
            onde: format!("bufferView {indice} ({EXTENSAO})"),
            motivo,
        };
        let ext = ExtensaoJson::deserialize(bruto)
            .map_err(|e| invalido(format!("a extensão está mal formada: {e}")))?;

        // Layout: o bufferView descomprimido tem `count` elementos de `byteStride` bytes.
        let passo = ext.byte_stride;
        let contagem = ext.count;
        let tamanho = contagem.checked_mul(passo).ok_or_else(|| {
            invalido(format!(
                "count × byteStride ({contagem} × {passo}) não cabe na memória"
            ))
        })?;
        if visao.byte_length != tamanho {
            return Err(invalido(format!(
                "o byteLength do bufferView ({}) não é count × byteStride ({contagem} × {passo} = {tamanho})",
                visao.byte_length
            )));
        }
        if let Some(stride) = visao.byte_stride
            && stride != passo
        {
            return Err(invalido(format!(
                "o byteStride do bufferView ({stride}) é diferente do da extensão ({passo})"
            )));
        }

        let modo = match ext.mode.as_str() {
            "ATTRIBUTES" => Modo::Atributos,
            "TRIANGLES" => Modo::Triangulos,
            "INDICES" => Modo::Indices,
            outro => {
                return Err(invalido(format!(
                    "o modo \"{outro}\" não existe; use ATTRIBUTES, TRIANGLES ou INDICES"
                )));
            }
        };
        let filtro = match ext.filter.as_deref() {
            None | Some("NONE") => Filtro::Nenhum,
            Some("OCTAHEDRAL") => Filtro::Octaedrico,
            Some("QUATERNION") => Filtro::Quaternion,
            Some("EXPONENTIAL") => Filtro::Exponencial,
            Some(outro) => {
                return Err(invalido(format!(
                    "o filtro \"{outro}\" não existe; use NONE, OCTAHEDRAL, QUATERNION ou EXPONENTIAL"
                )));
            }
        };
        conferir_modo(modo, filtro, contagem, passo).map_err(invalido)?;

        // Dados comprimidos: no buffer da extensão, que precisa ter os bytes.
        let declarado = self
            .raiz
            .buffers
            .get(ext.buffer)
            .ok_or(ErroGltf::IndiceForaDoIntervalo {
                o_que: "buffer",
                indice: ext.buffer,
                total: self.raiz.buffers.len(),
            })?
            .byte_length;
        let fonte = match self.buffers.get(ext.buffer) {
            Some(Some(bytes)) => *bytes,
            Some(None) => return Err(ErroGltf::BufferSemDados { buffer: ext.buffer }),
            None => {
                return Err(ErroGltf::IndiceForaDoIntervalo {
                    o_que: "buffer",
                    indice: ext.buffer,
                    total: self.buffers.len(),
                });
            }
        };
        let comprimidos = ext
            .byte_offset
            .checked_add(ext.byte_length)
            .filter(|fim| *fim <= declarado.min(fonte.len()))
            .and_then(|fim| fonte.get(ext.byte_offset..fim))
            .ok_or_else(|| {
                invalido(format!(
                    "os dados comprimidos passam do fim do buffer {}",
                    ext.buffer
                ))
            })?;

        // Antes de qualquer alocação: a proporção do modo, o limite de triângulos e o orçamento.
        conferir_proporcao(modo, passo, contagem, comprimidos.len(), tamanho).map_err(invalido)?;
        if modo != Modo::Atributos {
            let total = self.triangulos.saturating_add(contagem / 3);
            if total > self.limites.max_triangulos_lidos {
                return Err(ErroGltf::LimiteExcedido {
                    limite: "o número de triângulos lidos",
                    valor: total as u64,
                    maximo: self.limites.max_triangulos_lidos as u64,
                });
            }
            self.triangulos = total;
        }
        if tamanho > self.orcamento {
            let usado = self.teto - self.orcamento;
            return Err(ErroGltf::LimiteExcedido {
                limite: "o total dos dados descomprimidos dos bufferViews, em bytes,",
                valor: usado.saturating_add(tamanho) as u64,
                maximo: self.teto as u64,
            });
        }
        self.orcamento -= tamanho;

        // Uma só alocação, sem cópia: o decodificador escreve direto no vetor.
        // `count` zero sem nenhum byte comprimido não tem o que decodificar. Qualquer fluxo não
        // vazio é decodificado, inclusive com zero elementos: o decodificador confere cabeçalho,
        // cauda e o fim exato do fluxo, como o meshoptimizer (um byte sobrando é erro).
        let mut bytes = Vec::with_capacity(tamanho);
        if contagem > 0 || !comprimidos.is_empty() {
            let resultado = match modo {
                Modo::Atributos => {
                    codec::decodificar_atributos(comprimidos, contagem, passo, &mut bytes)
                }
                Modo::Triangulos => {
                    codec::decodificar_triangulos(comprimidos, contagem, passo, &mut bytes)
                }
                Modo::Indices => {
                    codec::decodificar_sequencia(comprimidos, contagem, passo, &mut bytes)
                }
            };
            resultado.map_err(invalido)?;
        }
        if bytes.len() != tamanho {
            return Err(invalido(format!(
                "a descompressão produziu {} bytes, e deveriam ser {tamanho}",
                bytes.len()
            )));
        }
        if modo == Modo::Atributos {
            aplicar_filtro(filtro, &mut bytes, passo);
        }
        Ok(bytes)
    }
}

/// As combinações de modo, filtro, `byteStride` e `count` que a extensão exige. Roda antes
/// de qualquer decodificação.
fn conferir_modo(modo: Modo, filtro: Filtro, contagem: usize, passo: usize) -> Result<(), String> {
    match modo {
        Modo::Atributos => {
            if passo == 0 || !passo.is_multiple_of(4) || passo > 256 {
                return Err(format!(
                    "no modo ATTRIBUTES o byteStride ({passo}) deve ser múltiplo de 4 e no máximo 256"
                ));
            }
        }
        Modo::Triangulos | Modo::Indices => {
            if passo != 2 && passo != 4 {
                return Err(format!(
                    "nos modos TRIANGLES e INDICES o byteStride ({passo}) deve ser 2 ou 4"
                ));
            }
            if filtro != Filtro::Nenhum {
                return Err("o filtro só vale no modo ATTRIBUTES".to_string());
            }
        }
    }
    if modo == Modo::Triangulos && !contagem.is_multiple_of(3) {
        return Err(format!(
            "no modo TRIANGLES a contagem ({contagem}) deve ser múltipla de 3"
        ));
    }
    match filtro {
        Filtro::Octaedrico if passo != 4 && passo != 8 => Err(format!(
            "o filtro OCTAHEDRAL exige byteStride 4 ou 8, e o declarado é {passo}"
        )),
        Filtro::Quaternion if passo != 8 => Err(format!(
            "o filtro QUATERNION exige byteStride 8, e o declarado é {passo}"
        )),
        _ => Ok(()),
    }
}

/// Proporção entre os dados comprimidos e o tamanho descomprimido, pelo que cada modo permite
/// (a partir dos tamanhos mínimos do Apêndice A). Um arquivo pequeno não pede memória maior
/// do que o que ele pode produzir:
///
/// - ATTRIBUTES: cada bloco gasta `byteStride` bytes de cabeçalho por 16 valores de 1 byte, e
///   o bloco ocupa até 16 bytes por canal, então no máximo 64 bytes descomprimidos por byte
///   comprimido.
/// - TRIANGLES: um código por triângulo, com 3 índices de `passo` bytes.
/// - INDICES: pelo menos 1 byte por índice, com `passo` bytes cada.
fn conferir_proporcao(
    modo: Modo,
    passo: usize,
    contagem: usize,
    comprimidos: usize,
    tamanho: usize,
) -> Result<(), String> {
    if contagem == 0 {
        return Ok(());
    }
    let (minimo, maximo) = match modo {
        Modo::Atributos => (
            1 + passo.max(32) + passo,
            comprimidos.saturating_mul(FATOR_MAXIMO_DESCOMPRESSAO),
        ),
        Modo::Triangulos => (1 + contagem / 3 + 16, comprimidos.saturating_mul(3 * passo)),
        Modo::Indices => (1 + contagem + 4, comprimidos.saturating_mul(passo)),
    };
    if comprimidos < minimo {
        return Err(format!(
            "os dados comprimidos têm {comprimidos} bytes, pequenos demais para {contagem} elementos \
             no modo {} (o mínimo é {minimo})",
            modo.nome()
        ));
    }
    if tamanho > maximo {
        return Err(format!(
            "os {tamanho} bytes descomprimidos passam do que {comprimidos} bytes comprimidos podem \
             produzir no modo {} ({maximo} bytes no máximo)",
            modo.nome()
        ));
    }
    Ok(())
}

fn aplicar_filtro(filtro: Filtro, bytes: &mut [u8], passo: usize) {
    match (filtro, passo) {
        (Filtro::Octaedrico, 4) => filtros::octaedrico_8(bytes),
        (Filtro::Octaedrico, 8) => filtros::octaedrico_16(bytes),
        (Filtro::Quaternion, 8) => filtros::quaternio(bytes),
        (Filtro::Exponencial, _) => filtros::exponencial(bytes),
        _ => {}
    }
}
