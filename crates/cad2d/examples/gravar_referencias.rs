//! Lê cada DXF de uma pasta e grava o resultado (R2000) em outra, para a auditoria com o
//! ezdxf no CI (`tests/auditar_ezdxf.py`).
//!
//! Uso: `cargo run -p cad2d --example gravar_referencias -- <saida> [<pasta dos dxf>]`.
//! A pasta padrão é `crates/cad2d/tests/dxf`. Para cada `x.dxf` grava `<saida>/x.dxf` e
//! `<saida>/x.dxf.avisos.txt`; sai com erro se algum arquivo não puder ser lido ou gravado.

use std::path::PathBuf;
use std::process::ExitCode;

use cad2d::dxf::dxf_ida_e_volta;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(saida) = args.next().map(PathBuf::from) else {
        eprintln!("uso: gravar_referencias <saida> [<pasta dos dxf>]");
        return ExitCode::from(2);
    };
    let entrada = args.next().map_or_else(
        || PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/dxf")),
        PathBuf::from,
    );
    if let Err(e) = std::fs::create_dir_all(&saida) {
        eprintln!("{}: {e}", saida.display());
        return ExitCode::FAILURE;
    }
    let mut arquivos: Vec<PathBuf> = match std::fs::read_dir(&entrada) {
        Ok(lista) => lista
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("dxf")))
            .collect(),
        Err(e) => {
            eprintln!("{}: {e}", entrada.display());
            return ExitCode::FAILURE;
        }
    };
    arquivos.sort();
    let mut falhas = 0;
    for caminho in &arquivos {
        let Some(nome) = caminho.file_name() else {
            continue;
        };
        match dxf_ida_e_volta(caminho, &saida.join(nome)) {
            Ok(()) => println!("ok    {}", nome.to_string_lossy()),
            Err(e) => {
                println!("ERRO  {}: {e}", nome.to_string_lossy());
                falhas += 1;
            }
        }
    }
    println!("{} arquivo(s), {falhas} com erro", arquivos.len());
    if falhas > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
