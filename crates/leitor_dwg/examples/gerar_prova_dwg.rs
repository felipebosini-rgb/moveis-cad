//! Gera os arquivos da prova de gravação em DWG, para abrir no AutoCAD e conferir à mão.
//!
//! Uso: `cargo run -p leitor_dwg --release --example gerar_prova_dwg -- <pasta>`
//!
//! Grava, dentro da pasta: `desenhos/<amostra>.dxf` (o DXF do próprio desenho 2D) e
//! `desenhos/<amostra>-<2000|2010|2013|2018>.dwg` (a ponte DXF -> DWG, sem proteção), mais
//! `manifesto.csv` (ponto e vírgula, ASCII). Recusa pasta que já exista e não esteja vazia.
//!
//! É uma ferramenta de prova: nada do programa a chama.

#![forbid(unsafe_code)]

// As amostras são as mesmas dos testes (`tests/comum/amostras.rs`).
#[path = "../tests/comum/mod.rs"]
mod comum;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use leitor_dwg::gravacao::{VersaoDwg, gravar_dwg_sem_protecao};

fn main() -> ExitCode {
    let Some(pasta) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("uso: gerar_prova_dwg <pasta>");
        return ExitCode::from(2);
    };
    match gerar(&pasta) {
        Ok(total) => {
            println!("{total} arquivos gravados em {}", pasta.display());
            ExitCode::SUCCESS
        }
        Err(erro) => {
            eprintln!("erro: {erro}");
            ExitCode::FAILURE
        }
    }
}

/// Grava as amostras na pasta e devolve quantos arquivos saíram (sem contar o manifesto).
fn gerar(pasta: &Path) -> Result<usize, String> {
    if pasta.exists() {
        let mut entradas = fs::read_dir(pasta)
            .map_err(|e| format!("não consegui ler a pasta {}: {e}", pasta.display()))?;
        if entradas.next().is_some() {
            return Err(format!(
                "a pasta {} já existe e não está vazia: escolha outra",
                pasta.display()
            ));
        }
    }
    let desenhos = pasta.join("desenhos");
    fs::create_dir_all(&desenhos)
        .map_err(|e| format!("não consegui criar {}: {e}", desenhos.display()))?;

    let mut manifesto = String::from("arquivo;amostra;versao;tipo\n");
    let mut total = 0;
    for (nome, documento) in comum::amostras::todas() {
        if !nome_valido(nome) {
            return Err(format!("nome de amostra fora de a-z0-9-: {nome}"));
        }

        let dxf = cad2d::gravar_dxf_com_cotas(&documento)
            .map_err(|e| format!("{nome}: o DXF do desenho não saiu: {e}"))?;
        for aviso in &dxf.avisos {
            println!("{nome} (DXF): {aviso}");
        }
        let arquivo = format!("{nome}.dxf");
        escrever(&desenhos.join(&arquivo), &dxf.bytes)?;
        manifesto.push_str(&format!("{arquivo};{nome};;dxf\n"));
        total += 1;

        for versao in VersaoDwg::TODAS {
            let dwg = gravar_dwg_sem_protecao(&documento, versao)
                .map_err(|e| format!("{nome} ({}): {e}", versao.nome()))?;
            for aviso in &dwg.avisos {
                println!("{nome} ({}): {aviso}", versao.nome());
            }
            let arquivo = format!("{nome}-{}.dwg", versao.nome());
            escrever(&desenhos.join(&arquivo), &dwg.bytes)?;
            manifesto.push_str(&format!("{arquivo};{nome};{};dwg\n", versao.nome()));
            total += 1;
        }
    }

    escrever(&pasta.join("manifesto.csv"), manifesto.as_bytes())?;
    Ok(total)
}

/// Só `a-z`, `0-9` e `-`, como o contrato pede para os nomes dos arquivos.
fn nome_valido(nome: &str) -> bool {
    !nome.is_empty()
        && nome
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn escrever(caminho: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::write(caminho, bytes).map_err(|e| format!("não consegui gravar {}: {e}", caminho.display()))
}
