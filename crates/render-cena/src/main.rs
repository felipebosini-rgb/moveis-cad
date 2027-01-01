//! `axiordos-cena`: grava a cena de teste do render (JSON + .glb) numa pasta.
//!
//! Uso: `axiordos-cena <pasta> [largura altura amostras] [--lateralidade | --ceu | --texturas | --projeto-exemplo | --seis-direcoes]`
//! (padrão 1280 720 64).
//!
//! Sem opção, grava `cozinha.json` e `cozinha.glb`; com `--lateralidade`, a cena de prova de
//! lateralidade (`lateralidade.json` e `lateralidade.glb`); com `--ceu`, as duas cenas de prova do
//! céu (`ceu_para_o_sol.*` e `ceu_oposto.*`). Com `--texturas`, a prova da orientação das texturas
//! (`texturas.json`, `texturas.glb` e os PNG ao lado). Com `--projeto-exemplo`, a foto final da
//! cozinha do editor com obra (`projeto.*` e os PNG ao lado), com o tamanho e as amostras dados.
//! Com `--seis-direcoes`, as duas cenas de 360° das seis direções (`seis_direcoes_y.*` e
//! `seis_direcoes_x.*`). Com `--panorama`, junto de `--projeto-exemplo`, duas fotos 360° da mesma
//! cena, da altura do olho de 1600 mm (o tamanho tem de ser 2:1): `projeto_360.*` com o teto marcado
//! em `so_para_a_camera` (só a câmera e o reflexo o veem, o espelho) e `projeto_360_sem_teto.*`, a de antes.

use std::path::PathBuf;
use std::process::ExitCode;

use render_cena::{
    ErroDaFoto, FotoExportada, LuzDeProva, VarianteDoVidro, cena_de_noite, cena_de_texturas,
    cena_do_projeto_de_exemplo, com_espelho_da_foto_360, com_teto_da_foto_360, exportar_para_pasta,
};

mod provas;

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let lateralidade = args.iter().any(|a| a == "--lateralidade");
    let ceu = args.iter().any(|a| a == "--ceu");
    let texturas = args.iter().any(|a| a == "--texturas");
    let fotometria = args.iter().any(|a| a == "--fotometria");
    let projeto_exemplo = args.iter().any(|a| a == "--projeto-exemplo");
    let seis = args.iter().any(|a| a == "--seis-direcoes");
    let panorama = args.iter().any(|a| a == "--panorama");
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
            && a != "--seis-direcoes"
            && a != "--panorama"
            && a != "--fotometria"
    });
    let Some(pasta) = args.first() else {
        eprintln!(
            "uso: axiordos-cena <pasta> [largura altura amostras] [--lateralidade | --ceu | --texturas | --projeto-exemplo [--panorama] | --seis-direcoes]"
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
    if panorama && !projeto_exemplo {
        eprintln!("--panorama só vale junto com --projeto-exemplo");
        return ExitCode::from(2);
    }
    let pasta = PathBuf::from(pasta);
    if texturas {
        let (cena, opcoes) = cena_de_texturas();
        return resumir(exportar_para_pasta(&cena, &opcoes, &pasta));
    }
    if projeto_exemplo {
        let (cena, mut opcoes) = cena_do_projeto_de_exemplo(largura, altura, amostras);
        if panorama {
            // Foto 360°: o olho na altura de 1600 mm, com o alvo também nessa altura (X e Y de antes).
            opcoes.panorama = true;
            opcoes.nome = "projeto_360_sem_teto".into();
            opcoes.camera.olho[2] = 1600.0;
            opcoes.camera.alvo[2] = 1600.0;
            // As duas fotos usam a mesma cena com o espelho; só a com teto tem o teto, marcado em
            // `so_para_a_camera`.
            let cena_360 = com_espelho_da_foto_360(&cena);
            let (cena_com_teto, mut opcoes_com_teto) = com_teto_da_foto_360(&cena_360, &opcoes);
            opcoes_com_teto.nome = "projeto_360".into();
            let com_teto = resumir(exportar_para_pasta(
                &cena_com_teto,
                &opcoes_com_teto,
                &pasta,
            ));
            let sem_teto = resumir(exportar_para_pasta(&cena_360, &opcoes, &pasta));
            return if com_teto == ExitCode::SUCCESS {
                sem_teto
            } else {
                com_teto
            };
        }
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
        return provas::vidro(&pasta, variante, largura, altura, amostras);
    }
    if let Some(luz) = prova_de_luz {
        return provas::luz(&pasta, luz, largura, altura, amostras);
    }
    if fotometria {
        return provas::fotometria(&pasta, largura, altura, amostras);
    }
    if ceu {
        return provas::ceu(&pasta);
    }
    if seis {
        if altura.checked_mul(2) != Some(largura) {
            eprintln!("--seis-direcoes é foto 360°: a largura tem de ser o dobro da altura");
            return ExitCode::from(2);
        }
        return provas::seis_direcoes(&pasta, largura, altura, amostras);
    }
    provas::cozinha(&pasta, lateralidade, largura, altura, amostras)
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
