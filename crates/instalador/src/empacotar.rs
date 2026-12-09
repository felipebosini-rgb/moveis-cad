//! Monta o pacote do programa (o ZIP com `manifesto.json`) a partir das pastas do build.
//!
//! O mesmo `validar_manifesto` do leitor confere o resultado, então o empacotador nunca gera um
//! pacote que o instalador recusaria. Os arquivos do componente `programa` precisam incluir o
//! `axiordos-arq.exe`.

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

use crate::erro::{Codigo, Erro, Resultado};
use crate::pacote::{
    ArquivoDoPacote, Componente, FORMATO, Manifesto, NOME_MANIFESTO, PRODUTO, Pacote, sha256_hex,
    validar_caminho_relativo, validar_manifesto,
};

/// Uma pasta de componente a empacotar.
#[derive(Clone, Debug)]
pub struct OrigemDeComponente {
    pub id: String,
    pub obrigatorio: bool,
    pub pasta: PathBuf,
}

/// Junta os componentes num pacote ZIP e devolve os bytes. Confere o resultado relendo o pacote.
pub fn empacotar(versao: &str, componentes: &[OrigemDeComponente]) -> Resultado<Vec<u8>> {
    let mut conteudos: Vec<(String, Vec<u8>)> = Vec::new();
    let mut manifesto = Manifesto {
        formato: FORMATO,
        produto: PRODUTO.to_string(),
        versao: versao.to_string(),
        componentes: Vec::new(),
    };
    for origem in componentes {
        let mut arquivos = Vec::new();
        let mut encontrados = Vec::new();
        colher(&origem.pasta, &origem.pasta, &mut encontrados)?;
        encontrados.sort();
        for relativo in encontrados {
            let caminho = origem.pasta.join(relativo_no_disco(&relativo));
            let bytes = std::fs::read(&caminho).map_err(|e| Erro::arquivo(&caminho, &e))?;
            let arquivo = ArquivoDoPacote {
                caminho: relativo.clone(),
                tamanho: bytes.len() as u64,
                sha256: sha256_hex(&bytes),
            };
            conteudos.push((relativo, bytes));
            arquivos.push(arquivo);
        }
        manifesto.componentes.push(Componente {
            id: origem.id.clone(),
            obrigatorio: origem.obrigatorio,
            arquivos,
        });
    }
    validar_manifesto(&manifesto)?;
    let manifesto_bytes = serde_json::to_vec_pretty(&manifesto)
        .map_err(|e| Erro::new(Codigo::Arquivo, format!("manifesto não serializa: {e}")))?;

    let opcoes = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    escrever(&mut zip, NOME_MANIFESTO, &manifesto_bytes, opcoes)?;
    for (relativo, bytes) in &conteudos {
        escrever(&mut zip, relativo, bytes, opcoes)?;
    }
    let bytes = zip
        .finish()
        .map_err(|e| {
            Erro::new(
                Codigo::Arquivo,
                format!("não consegui fechar o pacote: {e}"),
            )
        })?
        .into_inner();
    // Confere o que foi gerado, com o mesmo leitor do instalador.
    Pacote::abrir(bytes.clone())?;
    Ok(bytes)
}

fn escrever(
    zip: &mut zip::ZipWriter<Cursor<Vec<u8>>>,
    nome: &str,
    bytes: &[u8],
    opcoes: SimpleFileOptions,
) -> Resultado<()> {
    zip.start_file(nome, opcoes).map_err(|e| {
        Erro::new(
            Codigo::Arquivo,
            format!("não consegui gravar {nome} no pacote: {e}"),
        )
    })?;
    zip.write_all(bytes).map_err(|e| {
        Erro::new(
            Codigo::Arquivo,
            format!("não consegui gravar {nome} no pacote: {e}"),
        )
    })
}

fn relativo_no_disco(relativo: &str) -> PathBuf {
    relativo
        .split('/')
        .fold(PathBuf::new(), |acc, s| acc.join(s))
}

/// Lista os arquivos de uma pasta, recursivamente, com caminho relativo e `/`. Links simbólicos
/// ficam de fora.
fn colher(raiz: &Path, pasta: &Path, saida: &mut Vec<String>) -> Resultado<()> {
    let entradas = std::fs::read_dir(pasta).map_err(|e| Erro::arquivo(pasta, &e))?;
    for entrada in entradas {
        let entrada = entrada.map_err(|e| Erro::arquivo(pasta, &e))?;
        let caminho = entrada.path();
        let meta = std::fs::symlink_metadata(&caminho).map_err(|e| Erro::arquivo(&caminho, &e))?;
        if meta.is_dir() {
            colher(raiz, &caminho, saida)?;
        } else if meta.is_file() {
            let relativo = caminho
                .strip_prefix(raiz)
                .map_err(|_| {
                    Erro::new(Codigo::Arquivo, "caminho fora da pasta do componente").em(&caminho)
                })?
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            validar_caminho_relativo(&relativo).map_err(|motivo| {
                Erro::new(
                    Codigo::CaminhoNaoPermitido,
                    format!("arquivo que não pode ir ao pacote ({motivo})"),
                )
                .em(&caminho)
            })?;
            saida.push(relativo);
        }
    }
    Ok(())
}
