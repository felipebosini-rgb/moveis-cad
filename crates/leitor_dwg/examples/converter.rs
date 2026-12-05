//! Converte desenhos .dwg para o documento do CAD 2D e imprime um resumo ANÔNIMO (só números e
//! nomes fixos de forma; nunca nomes de arquivo, camada, bloco ou texto).
//!
//! Uso: `cargo run -p leitor_dwg --release --example converter -- <pasta-ou-arquivo> [--dxf <pasta-de-saída>]`
//!
//! Com `--dxf`, grava também o DXF de cada desenho (R2000) na pasta de saída, com nome
//! numerado (`desenho-1.dxf`...).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use leitor_dwg::{Opcoes, ler_desenho_arquivo};

fn arquivos(entrada: &Path) -> Vec<PathBuf> {
    if entrada.is_file() {
        return vec![entrada.to_path_buf()];
    }
    let mut lista: Vec<PathBuf> = std::fs::read_dir(entrada)
        .map(|d| d.filter_map(Result::ok).map(|e| e.path()).collect())
        .unwrap_or_default();
    lista.retain(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("dwg")));
    lista.sort();
    lista
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(entrada) = args.first() else {
        eprintln!("uso: converter <pasta-ou-arquivo> [--dxf <pasta-de-saída>]");
        std::process::exit(2);
    };
    let saida = args
        .iter()
        .position(|a| a == "--dxf")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);
    let opcoes = Opcoes::default();
    for (i, caminho) in arquivos(Path::new(entrada)).iter().enumerate() {
        let n = i + 1;
        let inicio = Instant::now();
        match ler_desenho_arquivo(caminho, &opcoes) {
            Ok(d) => {
                let mut formas: BTreeMap<String, usize> = BTreeMap::new();
                for lista in d.documento.listas() {
                    for e in lista {
                        let nome = serde_json::to_value(e)
                            .ok()
                            .and_then(|v| {
                                v.get("forma").and_then(|f| f.as_str().map(str::to_owned))
                            })
                            .unwrap_or_default();
                        *formas.entry(nome).or_default() += 1;
                    }
                }
                println!(
                    "desenho {n}: versão {}, {:.2} s, {} blocos, {} folhas, {} avisos; formas: {formas:?}",
                    d.relatorio.versao_codigo,
                    inicio.elapsed().as_secs_f64(),
                    d.documento.blocos.len(),
                    d.documento.folhas.len(),
                    d.avisos.len()
                );
                if let Some(pasta) = &saida {
                    match cad2d::gravar_dxf(&d.documento) {
                        Ok(g) => {
                            let destino = pasta.join(format!("desenho-{n}.dxf"));
                            if let Err(e) = std::fs::write(&destino, g.bytes) {
                                eprintln!("desenho {n}: não gravou o DXF: {:?}", e.kind());
                            }
                        }
                        Err(e) => eprintln!("desenho {n}: {e}"),
                    }
                }
            }
            Err(e) => println!("desenho {n}: erro, {e}"),
        }
    }
}
