//! O contêiner ZIP do formato: junta as entradas do pacote num arquivo `.axarq`.
//!
//! # Escrita
//!
//! As entradas vão na ordem dada. JSON é comprimido com deflate; entradas de formato já
//! comprimido (`png`, `jpg`, `jpeg`, `gif`, `webp`, `avif`, `glb`) vão sem compressão
//! ("stored"). Nada varia de uma gravação para outra: data e hora fixas (1980-01-01, o
//! começo do tempo do ZIP), sistema de origem e permissões fixos (`Unix`, `0644`, mesmo no
//! Windows), nenhum campo extra (sem hora estendida), nenhum comentário, nenhuma
//! criptografia. Nomes em UTF-8. O mesmo conjunto de entradas dá sempre os mesmos bytes
//! (com a mesma versão da biblioteca de compressão).
//!
//! # Leitura
//!
//! Nada é extraído para o disco. Antes de ler qualquer dado, o arquivo precisa começar com a
//! assinatura de ZIP (senão não é um projeto), não pode ter nomes repetidos nem entradas
//! sobrepostas, e a quantidade de entradas respeita [`Limites::max_entradas`]. Cada entrada
//! é conferida (nome em UTF-8, nada de diretório, link simbólico ou criptografia, só
//! "stored" e deflate, cabeçalho local igual ao do diretório central) e lida por
//! [`Limites::ler_entrada`]: os tamanhos do cabeçalho não são confiáveis, o que vale é o
//! que de fato sai da descompressão. O CRC-32 de cada entrada é conferido ao ler até o fim;
//! byte trocado vira [`ErroPacote::ConteinerInvalido`].

use std::io::{self, Read, SeekFrom, Write};

use zip::read::{ArchiveOffset, Config};
use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, System, ZipArchive, ZipReadOptions, ZipWriter};

use crate::erro::{ErroPacote, MotivoEntradaNaoSuportada, MotivoNaoProjeto};
use crate::pacote::{Conteiner, Destino, Entrada, Limites, Origem};

/// Extensões que já são comprimidas: gravadas sem compressão.
const JA_COMPRIMIDAS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "avif", "glb"];

/// Assinaturas que abrem um arquivo ZIP: entrada local e fim de diretório (ZIP vazio).
const ASSINATURAS: [&[u8; 4]; 2] = [b"PK\x03\x04", b"PK\x05\x06"];

/// O contêiner ZIP. Ver o módulo.
#[derive(Clone, Copy, Debug, Default)]
pub struct ConteinerZip;

/// Se o nome (pela extensão) é de um formato já comprimido.
fn ja_comprimida(nome: &str) -> bool {
    nome.rsplit_once('.')
        .is_some_and(|(_, ext)| JA_COMPRIMIDAS.iter().any(|j| j.eq_ignore_ascii_case(ext)))
}

fn opcoes(nome: &str) -> SimpleFileOptions {
    let (metodo, nivel) = if ja_comprimida(nome) {
        (CompressionMethod::Stored, None)
    } else {
        (CompressionMethod::Deflated, Some(6))
    };
    SimpleFileOptions::default()
        .compression_method(metodo)
        .compression_level(nivel)
        .last_modified_time(DateTime::DEFAULT)
        .system(System::Unix)
        .unix_permissions(0o644)
        .large_file(false)
}

fn para_io(e: ZipError) -> io::Error {
    match e {
        ZipError::Io(e) => e,
        outro => io::Error::other(outro),
    }
}

/// Erro da biblioteca do ZIP → erro do pacote.
fn do_zip(e: ZipError) -> ErroPacote {
    match e {
        ZipError::Io(e) => do_io(e, None),
        outro => ErroPacote::ConteinerInvalido {
            detalhe: outro.to_string(),
        },
    }
}

/// Erro de leitura → erro do pacote: dado estragado (CRC, deflate, fim inesperado) é
/// contêiner inválido; o resto (disco) fica como erro de leitura.
fn do_io(e: io::Error, entrada: Option<&str>) -> ErroPacote {
    use io::ErrorKind::{InvalidData, InvalidInput, UnexpectedEof};
    if matches!(e.kind(), InvalidData | InvalidInput | UnexpectedEof) {
        let detalhe = match entrada {
            Some(nome) => format!("entrada {nome:?}: {e}"),
            None => e.to_string(),
        };
        ErroPacote::ConteinerInvalido { detalhe }
    } else {
        ErroPacote::Leitura(e)
    }
}

fn invalido(detalhe: impl Into<String>) -> ErroPacote {
    ErroPacote::ConteinerInvalido {
        detalhe: detalhe.into(),
    }
}

impl Conteiner for ConteinerZip {
    fn escrever(&self, entradas: &[Entrada], destino: &mut dyn Destino) -> io::Result<()> {
        let mut zip = ZipWriter::new(destino);
        for e in entradas {
            zip.start_file(e.nome.as_str(), opcoes(&e.nome))
                .map_err(para_io)?;
            zip.write_all(&e.bytes)?;
        }
        zip.finish().map_err(para_io)?;
        Ok(())
    }

    fn ler(&self, origem: &mut dyn Origem, limites: &Limites) -> Result<Vec<Entrada>, ErroPacote> {
        // Só um ZIP que começa no byte zero: sem prefixo (executável, polígloto).
        let mut inicio = Vec::with_capacity(4);
        origem
            .seek(SeekFrom::Start(0))
            .and_then(|_| origem.take(4).read_to_end(&mut inicio))
            .map_err(|e| do_io(e, None))?;
        if !ASSINATURAS.iter().any(|a| inicio == a[..]) {
            return Err(ErroPacote::NaoEProjeto(MotivoNaoProjeto::NaoEZip));
        }

        let config = Config {
            archive_offset: ArchiveOffset::Known(0),
        };
        let mut arquivo = ZipArchive::with_config(config, origem).map_err(do_zip)?;
        if arquivo.len() > limites.max_entradas {
            return Err(ErroPacote::EntradasDemais {
                limite: limites.max_entradas,
            });
        }
        if arquivo.has_duplicate_names() {
            return Err(invalido("o arquivo tem entradas com o mesmo nome"));
        }
        if arquivo.has_overlapping_entries().map_err(do_zip)? {
            return Err(invalido("o arquivo tem entradas que se sobrepõem"));
        }

        let mut total = 0u64;
        let mut entradas = Vec::with_capacity(arquivo.len());
        for i in 0..arquivo.len() {
            let (nome, tamanho_declarado) = {
                let meta = arquivo.by_index_data(i).map_err(do_zip)?;
                let nome = std::str::from_utf8(meta.name_raw())
                    .map_err(|_| {
                        invalido(format!("nome de entrada que não é UTF-8 (posição {i})"))
                    })?
                    .to_owned();
                let nao_suportada = |motivo| ErroPacote::EntradaNaoSuportada {
                    nome: nome.clone(),
                    motivo,
                };
                if meta.is_dir() {
                    return Err(nao_suportada(MotivoEntradaNaoSuportada::Diretorio));
                }
                if meta.is_symlink() {
                    return Err(nao_suportada(MotivoEntradaNaoSuportada::LinkSimbolico));
                }
                if meta.encrypted() {
                    return Err(nao_suportada(MotivoEntradaNaoSuportada::Cifrada));
                }
                let metodo = meta.compression();
                if !matches!(
                    metodo,
                    CompressionMethod::Stored | CompressionMethod::Deflated
                ) {
                    return Err(nao_suportada(MotivoEntradaNaoSuportada::Compressao {
                        metodo: format!("{metodo:?}"),
                    }));
                }
                (nome, meta.size())
            };
            // Atalho: o tamanho declarado já passa do limite. Não é a defesa (o declarado
            // pode mentir para menos); a defesa é `ler_entrada`, que conta o que sai.
            if tamanho_declarado > limites.max_entrada {
                return Err(ErroPacote::EntradaGrande {
                    nome,
                    limite: limites.max_entrada,
                });
            }
            let opcoes = ZipReadOptions::new().enforce_header_consistency(true);
            let mut leitor = arquivo.by_index_with_options(i, opcoes).map_err(do_zip)?;
            let bytes = limites
                .ler_entrada(&nome, &mut leitor, &mut total)
                .map_err(|e| match e {
                    ErroPacote::Leitura(e) => do_io(e, Some(&nome)),
                    outro => outro,
                })?;
            entradas.push(Entrada { nome, bytes });
        }
        Ok(entradas)
    }
}
