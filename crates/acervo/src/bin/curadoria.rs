//! Ferramenta de curadoria do acervo (ver a documentação de `acervo::curadoria`).
//!
//! Uso: `curadoria-acervo <lista.json> <entrada> <saida>` cura os originais; `curadoria-acervo medir
//! <pasta do acervo>` imprime a medida (mm, L x P x A) de cada objeto já instalado. Sai com 0 se tudo deu
//! certo, 2 se o uso estiver errado e 1 se a curadoria recusou alguma entrada.

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    if let [comando, pasta] = argumentos.as_slice()
        && comando == "medir"
    {
        return medir(Path::new(pasta));
    }
    let [lista, entrada, saida] = argumentos.as_slice() else {
        eprintln!("uso: curadoria-acervo <lista.json> <entrada> <saida>");
        eprintln!("     curadoria-acervo medir <pasta do acervo>");
        return ExitCode::from(2);
    };

    match acervo::curadoria::curar(Path::new(lista), Path::new(entrada), Path::new(saida)) {
        Ok(resumo) => {
            println!(
                "acervo {}: {} itens, {} arquivos",
                resumo.manifesto.versao,
                resumo.manifesto.itens.len(),
                resumo
                    .manifesto
                    .itens
                    .iter()
                    .map(|i| i.arquivos.len())
                    .sum::<usize>()
            );
            println!("ZIP: {}", resumo.zip.display());
            println!("sha256 do ZIP: {}", resumo.zip_sha256);
            println!("tamanho do ZIP: {} bytes", resumo.zip_bytes);
            ExitCode::SUCCESS
        }
        Err(erro) => {
            eprintln!("erro: {erro}");
            ExitCode::FAILURE
        }
    }
}

/// `medir`: uma linha por objeto, `id<TAB>L x P x A` em mm (um decimal).
fn medir(pasta: &Path) -> ExitCode {
    match acervo::curadoria::medir_pasta(pasta) {
        Ok(medidas) => {
            for (id, [l, p, a]) in medidas {
                println!("{id}\t{l:.1} x {p:.1} x {a:.1}");
            }
            ExitCode::SUCCESS
        }
        Err(erro) => {
            eprintln!("erro: {erro}");
            ExitCode::FAILURE
        }
    }
}
