//! `axiordos-cena`: grava a cena de teste do render (JSON + .glb) numa pasta.
//!
//! Uso: `axiordos-cena <pasta> [largura altura amostras] [--lateralidade | --ceu]` (padrão 1280 720 64).
//!
//! Sem `--lateralidade` grava `cozinha.json` e `cozinha.glb`; com ela, a cena de prova de
//! lateralidade (`lateralidade.json` e `lateralidade.glb`); com `--ceu`, as duas cenas de prova do
//! céu (`ceu_para_o_sol.*` e `ceu_oposto.*`).

use std::path::PathBuf;
use std::process::ExitCode;

use render_cena::{cena_de_ceu, cena_de_lateralidade, cozinha_de_teste, escrever_glb};

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let lateralidade = args.iter().any(|a| a == "--lateralidade");
    let ceu = args.iter().any(|a| a == "--ceu");
    args.retain(|a| a != "--lateralidade" && a != "--ceu");
    let Some(pasta) = args.first() else {
        eprintln!("uso: axiordos-cena <pasta> [largura altura amostras]");
        return ExitCode::from(2);
    };
    let numero = |i: usize, padrao: u32| -> Result<u32, String> {
        match args.get(i) {
            None => Ok(padrao),
            Some(t) => t
                .parse::<u32>()
                .map_err(|e| format!("argumento {}: {e}", i + 1)),
        }
    };
    let (largura, altura, amostras) = match (numero(1, 1280), numero(2, 720), numero(3, 64)) {
        (Ok(l), Ok(a), Ok(s)) if l > 0 && a > 0 && s > 0 => (l, a, s),
        (l, a, s) => {
            let erro = [l.err(), a.err(), s.err()].into_iter().flatten().next();
            eprintln!(
                "{}",
                erro.unwrap_or_else(
                    || "largura, altura e amostras precisam ser maiores que zero".into()
                )
            );
            return ExitCode::from(2);
        }
    };
    let pasta = PathBuf::from(pasta);
    if ceu {
        // Duas cenas: câmera para o sol e câmera para o lado oposto.
        let r = std::fs::create_dir_all(&pasta).and_then(|()| {
            for (nome, para_o_sol) in [("ceu_para_o_sol", true), ("ceu_oposto", false)] {
                let c = cena_de_ceu(para_o_sol);
                let mut cena = c.cena;
                cena.modelo = format!("{nome}.glb");
                std::fs::write(pasta.join(format!("{nome}.glb")), escrever_glb(&c.pecas))?;
                std::fs::write(pasta.join(format!("{nome}.json")), cena.para_json())?;
            }
            Ok(())
        });
        return match r {
            Ok(()) => {
                println!("gravado em {}", pasta.display());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("erro ao gravar: {e}");
                ExitCode::FAILURE
            }
        };
    }
    let (nome, cozinha) = if lateralidade {
        (
            "lateralidade",
            cena_de_lateralidade(largura, altura, amostras),
        )
    } else {
        ("cozinha", cozinha_de_teste(largura, altura, amostras))
    };
    let resultado = std::fs::create_dir_all(&pasta)
        .and_then(|()| {
            std::fs::write(
                pasta.join(format!("{nome}.glb")),
                escrever_glb(&cozinha.pecas),
            )
        })
        .and_then(|()| {
            std::fs::write(pasta.join(format!("{nome}.json")), cozinha.cena.para_json())
        });
    match resultado {
        Ok(()) => {
            println!("gravado em {}", pasta.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("erro ao gravar: {e}");
            ExitCode::FAILURE
        }
    }
}
