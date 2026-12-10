//! avaliacao-cad: ferramenta FORA do programa para avaliar leitores de Rhino 3DM e STEP.
//!
//! Subcomandos:
//! - `avaliar <pasta>`: para cada .3dm/.step/.stp da pasta, roda cada biblioteca em processo
//!   filho e grava uma linha por arquivo (TSV).
//! - `fuzz <arquivo> <n>`: mutações determinísticas do arquivo, em lotes de processos filhos.
//! - `executar` e `fuzz-lote`: uso interno dos processos filhos.

mod analise;
mod avaliar;
#[cfg(any(feature = "cadmpeg-3dm", feature = "cadmpeg-step"))]
mod cadmpeg;
#[cfg(any(feature = "cadmpeg-3dm", feature = "cadmpeg-step"))]
mod estrutura;
mod filho;
mod fuzz;
#[cfg(feature = "cadmpeg-3dm")]
mod gerador;
#[cfg(any(feature = "cadmpeg-3dm", feature = "cadmpeg-step"))]
mod indice;
mod medida;
mod processo;
#[cfg(feature = "cadmpeg-3dm")]
mod rhino;
#[cfg(feature = "cadmpeg-step")]
mod step;
#[cfg(feature = "step-io")]
mod step_io;
#[cfg(any(feature = "cadmpeg-3dm", feature = "cadmpeg-step"))]
mod triangular;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let resto = if args.len() > 1 { &args[1..] } else { &[] };
    match args.first().map(String::as_str) {
        Some("avaliar") => avaliar::cmd_avaliar(resto),
        Some("fuzz") => fuzz::cmd_fuzz(resto),
        Some("executar") => filho::cmd_executar(resto),
        Some("fuzz-lote") => fuzz::cmd_fuzz_lote(resto),
        Some("caso") => fuzz::cmd_caso(resto),
        #[cfg(feature = "cadmpeg-3dm")]
        Some("gerar-3dm") => gerador::cmd_gerar_3dm(resto),
        _ => {
            eprintln!(
                "uso:\n  avaliacao-cad avaliar <pasta> [--tempo-limite-s N] [--memoria-mb N] [--saida arquivo.tsv]\n  avaliacao-cad fuzz <arquivo> <n> --biblioteca <nome> [--lote N] [--tempo-limite-caso-s N] [--memoria-mb N]\n\nbibliotecas: {}",
                analise::BIBLIOTECAS.join(", ")
            );
            ExitCode::from(2)
        }
    }
}
