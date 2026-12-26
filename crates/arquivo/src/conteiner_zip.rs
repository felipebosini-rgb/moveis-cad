//! O contêiner ZIP do formato: junta as entradas do pacote num arquivo `.axarq`.
//!
//! # Escrita
//!
//! As entradas vão na ordem dada. JSON é comprimido com deflate; entradas de formato já
//! comprimido (`png`, `jpg`, `jpeg`, `gif`, `webp`, `avif`, `glb`) vão sem compressão
//! ("stored"). Um `.skp` que já traz um ZIP deflated por dentro (cabeçalho VFF) também vai sem
//! compressão: decide o conteúdo, não a extensão (`skp_ja_compactado`). Nada varia de uma
//! gravação para outra: data e hora fixas (1980-01-01, o
//! começo do tempo do ZIP), sistema de origem e permissões fixos (`Unix`, `0644`, mesmo no
//! Windows), nenhum campo extra (sem hora estendida), nenhum comentário, nenhuma
//! criptografia. Nomes em UTF-8. O mesmo conjunto de entradas dá sempre os mesmos bytes
//! (com a mesma versão da biblioteca de compressão).
//!
//! # Leitura
//!
//! Nada é extraído para o disco. Antes de ler qualquer dado, o tamanho do arquivo é conferido
//! ([`Limites::max_arquivo`]: um arquivo enorme nem tem o diretório central carregado), ele
//! precisa começar com a assinatura de ZIP (senão não é um projeto), não pode ter nomes
//! repetidos nem entradas sobrepostas, e a quantidade de entradas respeita
//! [`Limites::max_entradas`]. Cada entrada é conferida (nome em UTF-8, nada de link simbólico
//! ou criptografia, só "stored" e deflate, cabeçalho local igual ao do diretório central) e
//! lida por [`Limites::ler_entrada`]: os tamanhos do cabeçalho não são confiáveis, o que vale
//! é o que de fato sai da descompressão. **Entradas de diretório e tudo sob `__MACOSX/` são
//! ignoradas** (um `.axarq` recompactado pelo Windows ou pelo macOS continua abrindo). O CRC-32
//! de cada entrada é conferido ao ler até o fim; byte trocado vira
//! [`ErroPacote::ConteinerInvalido`], e na leitura tolerante ([`Conteiner::ler_tolerante`])
//! isso, numa entrada `recursos/*`, só anota o recurso como corrompido e segue para a
//! próxima.

use std::io::{self, Read, SeekFrom, Write};

use zip::read::{ArchiveOffset, Config};
use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, System, ZipArchive, ZipReadOptions, ZipWriter};

use crate::erro::{ErroPacote, MotivoEntradaNaoSuportada, MotivoNaoProjeto};
use crate::pacote::{
    Conteiner, Destino, Entrada, EntradasLidas, Limites, NOME_MANIFESTO, Origem, PASTA_RECURSOS,
};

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

/// Cabeçalho VFF do `.skp`: o formato que traz um ZIP deflated por dentro.
const CABECALHO_VFF: [u8; 4] = [0xFF, 0xFE, 0xFF, 0x0E];
/// Assinatura do cabeçalho local de uma entrada ZIP.
const ENTRADA_LOCAL: &[u8; 4] = b"PK\x03\x04";
/// Método de compressão deflate no cabeçalho local.
const DEFLATE: u16 = 8;
/// Até onde, no conteúdo do `.skp`, procurar uma entrada ZIP deflated.
const JANELA_DO_SKP: usize = 4096;

/// Se o conteúdo é um `.skp` que já traz um ZIP deflated por dentro (cabeçalho VFF). Decide
/// pelo conteúdo, nunca pela extensão: o `.skp` antigo, sem ZIP por dentro, continua sendo
/// comprimido, senão o projeto antigo cresceria.
fn skp_ja_compactado(bytes: &[u8]) -> bool {
    if !bytes.starts_with(&CABECALHO_VFF) {
        return false;
    }
    let fim = bytes.len().saturating_sub(3).min(JANELA_DO_SKP);
    (0..fim).any(|i| {
        &bytes[i..i + 4] == ENTRADA_LOCAL
            && bytes
                .get(i + 8..i + 10)
                .is_some_and(|metodo| u16::from_le_bytes([metodo[0], metodo[1]]) == DEFLATE)
    })
}

fn opcoes(nome: &str, bytes: &[u8]) -> SimpleFileOptions {
    let (metodo, nivel) = if ja_comprimida(nome) || skp_ja_compactado(bytes) {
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
            zip.start_file(e.nome.as_str(), opcoes(&e.nome, &e.bytes))
                .map_err(para_io)?;
            zip.write_all(&e.bytes)?;
        }
        zip.finish().map_err(para_io)?;
        Ok(())
    }

    fn ler(&self, origem: &mut dyn Origem, limites: &Limites) -> Result<Vec<Entrada>, ErroPacote> {
        ler_entradas(origem, limites, false).map(|lidas| lidas.entradas)
    }

    fn ler_tolerante(
        &self,
        origem: &mut dyn Origem,
        limites: &Limites,
    ) -> Result<EntradasLidas, ErroPacote> {
        ler_entradas(origem, limites, true)
    }

    fn ler_manifesto(
        &self,
        origem: &mut dyn Origem,
        limites: &Limites,
    ) -> Result<Vec<u8>, ErroPacote> {
        let mut arquivo = abrir_arquivo(origem, limites)?;
        let indice = arquivo
            .index_for_name(NOME_MANIFESTO)
            .ok_or(ErroPacote::NaoEProjeto(MotivoNaoProjeto::ManifestoAusente))?;
        let opcoes = ZipReadOptions::new().enforce_header_consistency(true);
        let mut leitor = arquivo
            .by_index_with_options(indice, opcoes)
            .map_err(do_zip)?;
        let mut total = 0u64;
        limites
            .ler_entrada(NOME_MANIFESTO, &mut leitor, &mut total)
            .map_err(|e| match e {
                ErroPacote::Leitura(e) => do_io(e, Some(NOME_MANIFESTO)),
                outro => outro,
            })
    }
}

/// Confere o arquivo antes de ler qualquer dado: tamanho, assinatura de ZIP no byte zero,
/// quantidade de entradas, nomes repetidos e entradas sobrepostas.
fn abrir_arquivo<'a>(
    origem: &'a mut dyn Origem,
    limites: &Limites,
) -> Result<ZipArchive<&'a mut dyn Origem>, ErroPacote> {
    // O tamanho do arquivo primeiro: o diretório central de um arquivo enorme não vale ser
    // carregado.
    let tamanho = origem.seek(SeekFrom::End(0)).map_err(|e| do_io(e, None))?;
    if tamanho > limites.max_arquivo() {
        return Err(ErroPacote::ArquivoGrande {
            tamanho,
            limite: limites.max_arquivo(),
        });
    }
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
    Ok(arquivo)
}

/// Prefixo das entradas que o macOS acrescenta ao compactar (metadados `._nome`): ignoradas.
const PASTA_MACOS: &str = "__MACOSX/";

/// Lê as entradas do ZIP. Entradas de diretório e tudo sob `__MACOSX/` (um `.axarq`
/// recompactado pelo Windows ou pelo macOS) são ignoradas; link simbólico, entrada cifrada e
/// compressão que o formato não usa continuam recusados. Com `tolerante`, uma entrada
/// `recursos/*` que não se lê até o fim (CRC, deflate) é anotada e a leitura segue na próxima
/// entrada: cada entrada tem a sua posição e o seu leitor, e um erro numa não estraga a
/// seguinte.
fn ler_entradas(
    origem: &mut dyn Origem,
    limites: &Limites,
    tolerante: bool,
) -> Result<EntradasLidas, ErroPacote> {
    let mut arquivo = abrir_arquivo(origem, limites)?;
    let mut total = 0u64;
    let mut total_json = 0u64;
    let mut lidas = EntradasLidas {
        entradas: Vec::with_capacity(arquivo.len()),
        recursos_corrompidos: Vec::new(),
    };
    for i in 0..arquivo.len() {
        let (nome, tamanho_declarado) = {
            let meta = arquivo.by_index_data(i).map_err(do_zip)?;
            let nome = std::str::from_utf8(meta.name_raw())
                .map_err(|_| invalido(format!("nome de entrada que não é UTF-8 (posição {i})")))?
                .to_owned();
            if meta.is_dir() || nome.starts_with(PASTA_MACOS) {
                continue;
            }
            let nao_suportada = |motivo| ErroPacote::EntradaNaoSuportada {
                nome: nome.clone(),
                motivo,
            };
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
        // Atalho: o tamanho declarado já passa do limite. Não é a defesa (o declarado pode
        // mentir para menos); a defesa é `ler_entrada`, que conta o que sai.
        let limite = limites.limite_da_entrada(&nome);
        if tamanho_declarado > limite {
            return Err(ErroPacote::EntradaGrande { nome, limite });
        }
        let opcoes = ZipReadOptions::new().enforce_header_consistency(true);
        let lido = arquivo
            .by_index_with_options(i, opcoes)
            .map_err(do_zip)
            .and_then(|mut leitor| {
                limites
                    .ler_entrada(&nome, &mut leitor, &mut total)
                    .map_err(|e| match e {
                        ErroPacote::Leitura(e) => do_io(e, Some(&nome)),
                        outro => outro,
                    })
            });
        match lido {
            Ok(bytes) => {
                // O teto da soma dos JSON vale já na leitura: não se junta tudo na memória
                // para só então descobrir que passou.
                if Limites::e_json(&nome) {
                    total_json = total_json.saturating_add(bytes.len() as u64);
                    if total_json > limites.max_total_json {
                        return Err(ErroPacote::JsonGrande {
                            limite: limites.max_total_json,
                        });
                    }
                }
                lidas.entradas.push(Entrada { nome, bytes });
            }
            // Só dado estragado (CRC, deflate, fim inesperado) é perdoado, e só em recurso.
            Err(ErroPacote::ConteinerInvalido { .. })
                if tolerante && nome.starts_with(PASTA_RECURSOS) =>
            {
                lidas.recursos_corrompidos.push(nome);
            }
            Err(e) => return Err(e),
        }
    }
    Ok(lidas)
}
