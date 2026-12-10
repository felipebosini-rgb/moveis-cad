//! Ferramenta de curadoria do acervo (ver a documentação de `acervo::curadoria`).
//!
//! Uso: `curadoria-acervo <lista.json> <entrada> <saida>`. Sai com 0 se tudo deu certo, 2 se o uso
//! estiver errado e 1 se a curadoria recusou alguma entrada.

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    let [lista, entrada, saida] = argumentos.as_slice() else {
        eprintln!("uso: curadoria-acervo <lista.json> <entrada> <saida>");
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
