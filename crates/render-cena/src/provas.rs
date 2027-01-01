//! As cenas de prova do `axiordos-cena`: a fotometria (sol, céu, luzes e vidro), o céu, a cozinha, a
//! lateralidade e as seis direções (360°). Todas gravam pelo mesmo caminho, [`gravar_cena`]: o `.glb`, o `.json` e os arquivos
//! ao lado (PNG e `.hdr`), com o nome da cena.

use std::io;
use std::path::Path;
use std::process::ExitCode;

use render_cena::{
    CenaRender, LuzDeProva, PecaRender, VarianteDoVidro, cena_das_seis_direcoes, cena_de_ceu,
    cena_de_fotometria, cena_de_fotometria_luzes, cena_de_fotometria_vidro, cena_de_lateralidade,
    cozinha_de_teste, escrever_glb,
};

/// Grava uma cena numa pasta: `<nome>.glb`, `<nome>.json` e os `arquivos` ao lado.
pub fn gravar_cena(
    pasta: &Path,
    nome: &str,
    pecas: &[PecaRender],
    cena: &CenaRender,
    arquivos: &[(String, Vec<u8>)],
) -> io::Result<()> {
    std::fs::create_dir_all(pasta)?;
    std::fs::write(pasta.join(format!("{nome}.glb")), escrever_glb(pecas))?;
    for (arquivo, bytes) in arquivos {
        std::fs::write(pasta.join(arquivo), bytes)?;
    }
    std::fs::write(pasta.join(format!("{nome}.json")), cena.para_json())
}

/// A saída da linha de comando para a gravação: "gravado em" ou "erro ao gravar".
fn resultado(pasta: &Path, r: io::Result<()>) -> ExitCode {
    match r {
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

/// `--fotometria-vidro liso|textura`: a placa de vidro sobre o piso fosco.
pub fn vidro(
    pasta: &Path,
    variante: VarianteDoVidro,
    largura: u32,
    altura: u32,
    amostras: u32,
) -> ExitCode {
    let c = cena_de_fotometria_vidro(variante, largura, altura, amostras);
    let nome = c.cena.modelo.trim_end_matches(".glb").to_string();
    resultado(
        pasta,
        gravar_cena(pasta, &nome, &c.pecas, &c.cena, &c.arquivos),
    )
}

/// `--fotometria-luzes pontual|spot|fita`: uma luz de cada vez sobre o piso fosco.
pub fn luz(pasta: &Path, luz: LuzDeProva, largura: u32, altura: u32, amostras: u32) -> ExitCode {
    let c = cena_de_fotometria_luzes(luz, largura, altura, amostras);
    let nome = c.cena.modelo.trim_end_matches(".glb").to_string();
    resultado(pasta, gravar_cena(pasta, &nome, &c.pecas, &c.cena, &[]))
}

/// `--fotometria`: duas cenas, só sol (`fotometria_sol`) e só céu (`fotometria_ceu`).
pub fn fotometria(pasta: &Path, largura: u32, altura: u32, amostras: u32) -> ExitCode {
    let r = [("fotometria_sol", true), ("fotometria_ceu", false)]
        .into_iter()
        .try_for_each(|(nome, com_sol)| {
            let mut c = cena_de_fotometria(com_sol, largura, altura, amostras);
            c.cena.modelo = format!("{nome}.glb");
            gravar_cena(pasta, nome, &c.pecas, &c.cena, &[])
        });
    resultado(pasta, r)
}

/// `--ceu`: duas cenas, câmera para o sol (`ceu_para_o_sol`) e câmera para o lado oposto (`ceu_oposto`).
pub fn ceu(pasta: &Path) -> ExitCode {
    let r = [("ceu_para_o_sol", true), ("ceu_oposto", false)]
        .into_iter()
        .try_for_each(|(nome, para_o_sol)| {
            let c = cena_de_ceu(para_o_sol);
            let mut cena = c.cena;
            cena.modelo = format!("{nome}.glb");
            gravar_cena(pasta, nome, &c.pecas, &cena, &c.arquivos)
        });
    resultado(pasta, r)
}

/// `--seis-direcoes`: duas cenas de 360°, com o alvo em +Y (`seis_direcoes_y`) e com o alvo em +X
/// (`seis_direcoes_x`), cada uma com o tamanho e as amostras dados.
pub fn seis_direcoes(pasta: &Path, largura: u32, altura: u32, amostras: u32) -> ExitCode {
    let r = [("seis_direcoes_y", false), ("seis_direcoes_x", true)]
        .into_iter()
        .try_for_each(|(nome, para_x)| {
            let c = cena_das_seis_direcoes(para_x, largura, altura, amostras);
            gravar_cena(pasta, nome, &c.pecas, &c.cena, &c.arquivos)
        });
    resultado(pasta, r)
}

/// A cozinha de teste (padrão) ou a cena de lateralidade.
pub fn cozinha(
    pasta: &Path,
    lateralidade: bool,
    largura: u32,
    altura: u32,
    amostras: u32,
) -> ExitCode {
    let (nome, c) = if lateralidade {
        (
            "lateralidade",
            cena_de_lateralidade(largura, altura, amostras),
        )
    } else {
        ("cozinha", cozinha_de_teste(largura, altura, amostras))
    };
    resultado(
        pasta,
        gravar_cena(pasta, nome, &c.pecas, &c.cena, &c.arquivos),
    )
}
