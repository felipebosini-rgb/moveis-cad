//! Descompactação do `.ifczip` com limites nossos. Tudo em memória: nada é gravado em disco.
//!
//! Regras (ver `docs/leitor-ifc-etapa0.md`):
//! - só a última parte do nome de cada entrada importa: `pasta/x.ifc`, `..\..\x.ifc` e
//!   `/abs/x.ifc` viram `x.ifc`, e pastas são ignoradas;
//! - exatamente um `.ifc` (com outras entradas dentro, desde que haja só um);
//! - o tamanho **declarado** é conferido antes de descompactar, e o **real** a cada bloco de
//!   64 KiB (o cabeçalho pode mentir);
//! - a razão descompactado/compactado não passa de `Opcoes::razao_compressao_maxima`, conferida
//!   a cada bloco (com o tamanho compactado declarado pela entrada);
//! - o tempo máximo e o cancelamento são conferidos a cada bloco.

use std::io::{Cursor, Read};

use zip::ZipArchive;

use crate::Controle;
use crate::erro::{Erro, Limite};
use crate::opcoes::Opcoes;

/// Entradas de um zip além disto são recusadas (protege a lista de entradas).
const ENTRADAS_MAXIMAS: usize = 4096;
/// Tamanho do bloco de leitura.
const BLOCO: usize = 64 * 1024;

/// Resultado da descompactação.
pub(crate) struct Descompactado {
    /// O conteúdo do `.ifc`.
    pub texto: Vec<u8>,
    /// Quantas entradas o zip tem.
    pub entradas: usize,
}

/// Parte final do nome de uma entrada, sem pastas (`/` ou `\`).
pub(crate) fn nome_final(nome: &str) -> &str {
    nome.rsplit(['/', '\\']).next().unwrap_or("")
}

/// Descompacta o único `.ifc` do zip. O tempo e o cancelamento são os da leitura inteira.
pub(crate) fn descompactar(
    bytes: &[u8],
    opcoes: &Opcoes,
    controle: &Controle<'_>,
) -> Result<Descompactado, Erro> {
    let invalido = |e: zip::result::ZipError| Erro::ZipInvalido {
        detalhe: format!("zip: {e}"),
    };
    let mut arquivo = ZipArchive::new(Cursor::new(bytes)).map_err(invalido)?;
    let entradas = arquivo.len();
    if entradas > ENTRADAS_MAXIMAS {
        return Err(Erro::ZipInvalido {
            detalhe: format!("zip com {entradas} entradas"),
        });
    }
    let mut candidatas = Vec::new();
    for i in 0..entradas {
        let entrada = arquivo.by_index_raw(i).map_err(invalido)?;
        if entrada.is_dir() {
            continue;
        }
        let nome_bruto = entrada.name().map_err(invalido)?;
        let nome = nome_final(&nome_bruto);
        if nome.to_ascii_lowercase().ends_with(".ifc") {
            candidatas.push(i);
        }
    }
    match candidatas.len() {
        0 => return Err(Erro::ZipSemIfc),
        1 => {}
        n => return Err(Erro::ZipVariosIfc { quantidade: n }),
    }
    let indice = candidatas[0];
    let mut entrada = arquivo.by_index(indice).map_err(invalido)?;
    let declarado = entrada.size();
    let compactado = entrada.compressed_size().max(1);
    let limite = opcoes.tamanho_maximo_descompactado;
    if declarado > limite {
        return Err(Erro::LimiteExcedido {
            qual: Limite::TamanhoDescompactado,
            valor: declarado,
            limite,
        });
    }
    let razao_maxima = opcoes.razao_compressao_maxima;
    if declarado / compactado > razao_maxima {
        return Err(Erro::ZipBomba {
            razao: declarado / compactado,
            limite: razao_maxima,
        });
    }
    let mut texto: Vec<u8> = Vec::new();
    let mut bloco = vec![0u8; BLOCO];
    loop {
        controle.conferir()?;
        let lidos = entrada.read(&mut bloco).map_err(|e| Erro::ZipInvalido {
            detalhe: format!("leitura da entrada: {e}"),
        })?;
        if lidos == 0 {
            break;
        }
        if texto.len() as u64 + lidos as u64 > limite {
            return Err(Erro::LimiteExcedido {
                qual: Limite::TamanhoDescompactado,
                valor: texto.len() as u64 + lidos as u64,
                limite,
            });
        }
        texto.extend_from_slice(&bloco[..lidos]);
        let razao = texto.len() as u64 / compactado;
        if razao > razao_maxima {
            return Err(Erro::ZipBomba {
                razao,
                limite: razao_maxima,
            });
        }
    }
    Ok(Descompactado { texto, entradas })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nome_final_ignora_pastas_nos_dois_sentidos() {
        assert_eq!(nome_final("a/b/x.ifc"), "x.ifc");
        assert_eq!(nome_final("..\\..\\x.ifc"), "x.ifc");
        assert_eq!(nome_final("/abs/x.ifc"), "x.ifc");
        assert_eq!(nome_final("x.ifc"), "x.ifc");
    }
}
