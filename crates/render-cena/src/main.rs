//! `axiordos-cena`: grava a cena de teste do render (JSON + .glb) numa pasta.
//!
//! Uso: `axiordos-cena <pasta> [largura altura amostras] [--lateralidade | --ceu | --texturas | --projeto-exemplo]`
//! (padrão 1280 720 64).
//!
//! Sem opção, grava `cozinha.json` e `cozinha.glb`; com `--lateralidade`, a cena de prova de
//! lateralidade (`lateralidade.json` e `lateralidade.glb`); com `--ceu`, as duas cenas de prova do
//! céu (`ceu_para_o_sol.*` e `ceu_oposto.*`). Com `--texturas`, a prova da orientação das texturas
//! (`texturas.json`, `texturas.glb` e os PNG ao lado). Com `--projeto-exemplo`, a foto final da
//! cozinha do editor com obra (`projeto.*` e os PNG ao lado), com o tamanho e as amostras dados.

use std::path::PathBuf;
use std::process::ExitCode;

use render_cena::{
    ErroDaFoto, FotoExportada, LuzDeProva, VarianteDoVidro, cena_de_ceu, cena_de_fotometria,
    cena_de_fotometria_luzes, cena_de_fotometria_vidro, cena_de_lateralidade, cena_de_noite,
    cena_de_texturas, cena_do_projeto_de_exemplo, cozinha_de_teste, escrever_glb,
    exportar_para_pasta,
};

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let lateralidade = args.iter().any(|a| a == "--lateralidade");
    let ceu = args.iter().any(|a| a == "--ceu");
    let texturas = args.iter().any(|a| a == "--texturas");
    let fotometria = args.iter().any(|a| a == "--fotometria");
    let projeto_exemplo = args.iter().any(|a| a == "--projeto-exemplo");
    // `--fotometria-luzes pontual|spot|fita`: uma luz de cada vez, para medir a fotometria.
    // `--fotometria-vidro liso|textura`: a placa de vidro da prova (sol e piso fosco).
    let mut prova_do_vidro = None;
    if let Some(i) = args.iter().position(|a| a == "--fotometria-vidro") {
        let nome = args.get(i + 1).cloned().unwrap_or_default();
        let fim = (i + 2).min(args.len());
        args.drain(i..fim);
        match VarianteDoVidro::de_nome(&nome) {
            Some(variante) => prova_do_vidro = Some(variante),
            None => {
                eprintln!("--fotometria-vidro aceita liso ou textura");
                return ExitCode::from(2);
            }
        }
    }
    let mut prova_de_luz = None;
    if let Some(i) = args.iter().position(|a| a == "--fotometria-luzes") {
        let nome = args.get(i + 1).cloned().unwrap_or_default();
        let fim = (i + 2).min(args.len());
        args.drain(i..fim);
        match LuzDeProva::de_nome(&nome) {
            Some(luz) => prova_de_luz = Some(luz),
            None => {
                eprintln!("--fotometria-luzes aceita pontual, spot ou fita");
                return ExitCode::from(2);
            }
        }
    }
    args.retain(|a| {
        a != "--lateralidade"
            && a != "--ceu"
            && a != "--texturas"
            && a != "--projeto-exemplo"
            && a != "--fotometria"
    });
    let Some(pasta) = args.first() else {
        eprintln!(
            "uso: axiordos-cena <pasta> [largura altura amostras] [--lateralidade | --ceu | --texturas | --projeto-exemplo]"
        );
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
    if texturas {
        let (cena, opcoes) = cena_de_texturas();
        return resumir(exportar_para_pasta(&cena, &opcoes, &pasta));
    }
    if projeto_exemplo {
        let (cena, opcoes) = cena_do_projeto_de_exemplo(largura, altura, amostras);
        return resumir(exportar_para_pasta(&cena, &opcoes, &pasta));
    }
    // `--noite`: a cena de noite (`--sem-vidro` tira a porta; `--globo-com-sombra` põe sombra no globo).
    let noite = args.iter().any(|a| a == "--noite");
    let noite_sem_vidro = args.iter().any(|a| a == "--sem-vidro");
    let noite_globo_sombra = args.iter().any(|a| a == "--globo-com-sombra");
    args.retain(|a| a != "--noite" && a != "--sem-vidro" && a != "--globo-com-sombra");
    if noite {
        let mut nome = "noite".to_string();
        if noite_sem_vidro {
            nome.push_str("_sem_vidro");
        }
        if noite_globo_sombra {
            nome.push_str("_globo_sombra");
        }
        let (cena, mut opcoes) = cena_de_noite(
            largura,
            altura,
            amostras,
            !noite_sem_vidro,
            !noite_globo_sombra,
        );
        opcoes.nome = nome;
        return resumir(exportar_para_pasta(&cena, &opcoes, &pasta));
    }
    if let Some(variante) = prova_do_vidro {
        let c = cena_de_fotometria_vidro(variante, largura, altura, amostras);
        let nome_json = c.cena.modelo.replace(".glb", ".json");
        let r = std::fs::create_dir_all(&pasta)
            .and_then(|()| std::fs::write(pasta.join(&c.cena.modelo), escrever_glb(&c.pecas)))
            .and_then(|()| std::fs::write(pasta.join(nome_json), c.cena.para_json()))
            .and_then(|()| {
                c.arquivos
                    .iter()
                    .try_for_each(|(nome, bytes)| std::fs::write(pasta.join(nome), bytes))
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
    if let Some(luz) = prova_de_luz {
        let c = cena_de_fotometria_luzes(luz, largura, altura, amostras);
        let nome_json = c.cena.modelo.replace(".glb", ".json");
        let r = std::fs::create_dir_all(&pasta)
            .and_then(|()| std::fs::write(pasta.join(&c.cena.modelo), escrever_glb(&c.pecas)))
            .and_then(|()| std::fs::write(pasta.join(nome_json), c.cena.para_json()));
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
    if fotometria {
        // Duas cenas: só sol (fotometria_sol) e só céu (fotometria_ceu), com o piso fosco.
        let r = std::fs::create_dir_all(&pasta).and_then(|()| {
            for (nome, com_sol) in [("fotometria_sol", true), ("fotometria_ceu", false)] {
                let mut c = cena_de_fotometria(com_sol, largura, altura, amostras);
                c.cena.modelo = format!("{nome}.glb");
                std::fs::write(pasta.join(format!("{nome}.glb")), escrever_glb(&c.pecas))?;
                std::fs::write(pasta.join(format!("{nome}.json")), c.cena.para_json())?;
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
    if ceu {
        // Duas cenas: câmera para o sol e câmera para o lado oposto.
        let r = std::fs::create_dir_all(&pasta).and_then(|()| {
            for (nome, para_o_sol) in [("ceu_para_o_sol", true), ("ceu_oposto", false)] {
                let c = cena_de_ceu(para_o_sol);
                let mut cena = c.cena;
                cena.modelo = format!("{nome}.glb");
                std::fs::write(pasta.join(format!("{nome}.glb")), escrever_glb(&c.pecas))?;
                for (arquivo, bytes) in &c.arquivos {
                    std::fs::write(pasta.join(arquivo), bytes)?;
                }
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
            cozinha
                .arquivos
                .iter()
                .try_for_each(|(arquivo, bytes)| std::fs::write(pasta.join(arquivo), bytes))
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

/// Imprime o resumo da foto (triângulos, peças, texturas e avisos) e devolve o código de saída.
fn resumir(r: Result<FotoExportada, ErroDaFoto>) -> ExitCode {
    match r {
        Ok(f) => {
            println!(
                "gravado em {}: {} triângulos, {} peças, {} texturas",
                f.cena_json.display(),
                f.triangulos,
                f.pecas,
                f.texturas
            );
            for aviso in &f.avisos {
                println!("aviso: {aviso}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("erro: {e}");
            ExitCode::FAILURE
        }
    }
}
