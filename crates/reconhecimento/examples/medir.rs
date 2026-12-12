//! Ferramenta de medição do reconhecimento em uma pasta de arquivos DWG/DXF com gabaritos
//! (`<nome>.gabarito.json`).
//!
//! Uso: `cargo run -p reconhecimento --example medir -- <pasta>`
//!
//! Por política de privacidade dos DWG reais, a saída contém **apenas** números agregados:
//! nenhum nome de arquivo, caminho, texto do desenho, camada ou bloco é impresso.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use reconhecimento::{
    Gabarito, PerfilDeReconhecimento, ResultadoComparacao, comparar_proposta,
    formatar_tabela_agregada, reconhecer,
};

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let Some(pasta) = args.next() else {
        eprintln!("uso: medir <pasta>");
        return ExitCode::from(2);
    };

    let caminho_pasta = Path::new(&pasta);
    let Ok(entradas) = fs::read_dir(caminho_pasta) else {
        eprintln!("erro: não foi possível abrir a pasta informada");
        return ExitCode::from(1);
    };

    let mut arquivos: Vec<PathBuf> = entradas
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && extensao_suportada(p))
        .collect();
    arquivos.sort();

    let perfil = PerfilDeReconhecimento::padrao();
    let mut acumulado = ResultadoComparacao::default();
    let mut avaliados = 0usize;
    let mut erros_leitura = 0usize;

    for arquivo in &arquivos {
        let gabarito_path = caminho_gabarito(arquivo);
        if !gabarito_path.is_file() {
            continue;
        }
        let Ok(texto_gab) = fs::read_to_string(&gabarito_path) else {
            erros_leitura += 1;
            continue;
        };
        let Ok(gabarito) = serde_json::from_str::<Gabarito>(&texto_gab) else {
            erros_leitura += 1;
            continue;
        };

        let doc = match ler_documento(arquivo) {
            Some(d) => d,
            None => {
                erros_leitura += 1;
                continue;
            }
        };

        let proposta = reconhecer(&doc, &perfil);
        let resultado = comparar_proposta(&proposta, &gabarito);
        acumulado.somar(&resultado);
        avaliados += 1;
    }

    if erros_leitura > 0 {
        eprintln!("erros de leitura: {erros_leitura}");
    }
    print!("{}", formatar_tabela_agregada(&acumulado, avaliados));

    ExitCode::SUCCESS
}

fn extensao_suportada(caminho: &Path) -> bool {
    caminho
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            let l = e.to_ascii_lowercase();
            l == "dwg" || l == "dxf"
        })
        .unwrap_or(false)
}

fn caminho_gabarito(arquivo: &Path) -> PathBuf {
    let stem = arquivo
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    arquivo.with_file_name(format!("{stem}.gabarito.json"))
}

fn ler_documento(caminho: &Path) -> Option<modelo::Documento2D> {
    let ext = caminho.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "dwg" => leitor_dwg::ler_desenho_arquivo(caminho, &leitor_dwg::Opcoes::default())
            .ok()
            .map(|d| d.documento),
        "dxf" => cad2d::dxf::ler_dxf_de_arquivo(caminho)
            .ok()
            .map(|l| l.documento),
        _ => None,
    }
}
