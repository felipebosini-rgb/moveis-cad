//! Gera o pacote do programa (ZIP com `manifesto.json`) a partir das pastas do build.
//!
//! ```text
//! cargo run -p instalador --bin empacotar -- --programa <pasta> [--cycles <pasta>] --versao X --saida pacote.zip
//! ```

use std::path::PathBuf;
use std::process::ExitCode;

use instalador::empacotar::{OrigemDeComponente, empacotar};

fn uso() -> ExitCode {
    eprintln!(
        "Uso: empacotar --programa <pasta> [--cycles <pasta>] --versao <X> --saida <pacote.zip>"
    );
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let argumentos: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let (mut programa, mut cycles, mut versao, mut saida) = (None, None, None, None);
    let mut iter = argumentos.iter();
    while let Some(arg) = iter.next() {
        let Some(valor) = iter.next() else {
            return uso();
        };
        match arg.as_str() {
            "--programa" => programa = Some(PathBuf::from(valor)),
            "--cycles" => cycles = Some(PathBuf::from(valor)),
            "--versao" => versao = Some(valor.clone()),
            "--saida" => saida = Some(PathBuf::from(valor)),
            _ => return uso(),
        }
    }
    let (Some(programa), Some(versao), Some(saida)) = (programa, versao, saida) else {
        return uso();
    };
    let mut componentes = vec![OrigemDeComponente {
        id: "programa".into(),
        obrigatorio: true,
        pasta: programa,
    }];
    if let Some(pasta) = cycles {
        componentes.push(OrigemDeComponente {
            id: "cycles".into(),
            obrigatorio: false,
            pasta,
        });
    }
    match empacotar(&versao, &componentes) {
        Ok(bytes) => match std::fs::write(&saida, &bytes) {
            Ok(()) => {
                println!(
                    "Pacote gravado: {} ({} bytes)",
                    saida.display(),
                    bytes.len()
                );
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("Não consegui gravar {}: {e}", saida.display());
                ExitCode::FAILURE
            }
        },
        Err(e) => {
            eprintln!("{}", e.detalhes());
            ExitCode::FAILURE
        }
    }
}
