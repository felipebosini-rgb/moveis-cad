//! Desenhos reais de uma pessoa, lidos direto da pasta indicada em `LEITOR_DWG_REAIS`.
//!
//! `#[ignore]`: só roda quando pedido (`cargo test -p leitor_dwg --release --test reais --
//! --ignored --nocapture`). Sem a variável de ambiente, passa sem fazer nada. Os arquivos são
//! particulares: nada deles é copiado, e a saída tem só números ("arquivo N: ok/erro, versão,
//! entidades, tempo"), nunca nomes de arquivo, camada, bloco ou texto.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use leitor_dwg::{Opcoes, ler_arquivo};

const LIMITE: Duration = Duration::from_secs(30);

fn arquivos_dwg(pasta: &str) -> Vec<PathBuf> {
    // Só a pasta indicada, sem descer em subpastas (pode ser um disco de rede).
    let mut lista: Vec<PathBuf> = std::fs::read_dir(pasta)
        .unwrap_or_else(|e| {
            panic!(
                "não consegui listar a pasta de LEITOR_DWG_REAIS: {:?}",
                e.kind()
            )
        })
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("dwg")))
        .collect();
    lista.sort();
    lista
}

#[test]
#[ignore = "lê arquivos reais; depende de LEITOR_DWG_REAIS"]
fn desenhos_reais_abrem_sem_erro_e_em_menos_de_30_s() {
    let Ok(pasta) = std::env::var("LEITOR_DWG_REAIS") else {
        println!("LEITOR_DWG_REAIS não definida: nada a fazer.");
        return;
    };
    let arquivos = arquivos_dwg(&pasta);
    println!("{} arquivos .dwg na pasta", arquivos.len());
    let opcoes = Opcoes::default();
    let mut problemas = Vec::new();
    for (i, caminho) in arquivos.iter().enumerate() {
        let n = i + 1;
        let inicio = Instant::now();
        let resultado = ler_arquivo(caminho, &opcoes);
        let tempo = inicio.elapsed();
        match resultado {
            Ok(leitura) => {
                let r = &leitura.relatorio;
                println!(
                    "arquivo {n}: ok, versão {} ({}), {} entidades, {:.2} s ({:.1} MB, {} avisos, {} erros recuperados, {} registros pulados)",
                    r.versao_nome,
                    r.versao_codigo,
                    r.total_entidades(),
                    tempo.as_secs_f64(),
                    r.tamanho_arquivo as f64 / (1024.0 * 1024.0),
                    r.avisos.len(),
                    r.erros_recuperados,
                    r.registros_pulados,
                );
                if tempo >= LIMITE {
                    problemas.push(format!("arquivo {n}: demorou {tempo:?}"));
                }
            }
            Err(erro) => {
                // `Display` é o texto genérico para o usuário; o detalhe técnico pode ter nomes.
                println!("arquivo {n}: erro, {erro}, {:.2} s", tempo.as_secs_f64());
                problemas.push(format!("arquivo {n}: erro"));
            }
        }
    }
    assert!(problemas.is_empty(), "problemas: {problemas:?}");
}
