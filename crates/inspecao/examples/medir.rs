//! Ferramenta agregada de medição de laudos contra gabaritos `.laudo.json`.
//!
//! Uso: `cargo run -p inspecao --example medir -- <pasta>`
//!
//! **Privacidade estrita:** nunca imprime nomes de arquivos, nós ou materiais — apenas a tabela
//! numérica agregada por código (`acertos`, `faltas`, `falsos_positivos`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use importador::Opcoes;
use inspecao::gabarito::{GabaritoEsperado, MetricaCodigo, acumular_comparacao};
use inspecao::{Codigo, Laudo, RegrasDeInspecao, inspecionar};

fn main() {
    let Some(pasta) = std::env::args().nth(1).map(PathBuf::from) else {
        eprintln!("Uso: medir <pasta>");
        std::process::exit(2);
    };

    let regras = RegrasDeInspecao::padrao();
    let opcoes = Opcoes::default();
    let mut tabela: BTreeMap<Codigo, MetricaCodigo> = BTreeMap::new();
    let mut total_arquivos = 0u64;

    let mut entradas: Vec<PathBuf> = std::fs::read_dir(&pasta)
        .expect("ler pasta")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(".laudo.json"))
        })
        .collect();
    entradas.sort();

    for caminho_laudo in entradas {
        let Some(nome_laudo) = caminho_laudo.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let nome_bloco = nome_laudo.trim_end_matches(".laudo.json");
        let caminho_bloco = pasta.join(nome_bloco);
        if !caminho_bloco.exists() {
            continue;
        }
        let texto = std::fs::read_to_string(&caminho_laudo).expect("ler gabarito");
        let esperado: GabaritoEsperado = serde_json::from_str(&texto).expect("parsear gabarito");

        let ext = caminho_bloco
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        let laudo = if ext.as_deref() == Some("skp") {
            let op_skp = leitor_skp::Opcoes {
                leituras_simultaneas_maximas: usize::MAX,
                ..leitor_skp::Opcoes::default()
            };
            match leitor_skp::ler_arquivo_como_cena(&caminho_bloco, &op_skp) {
                Ok(leitura) => inspecionar(&leitura.cena, &regras),
                Err(e) => Laudo::arquivo_nao_abre(&regras, format!("{e}"), "skp"),
            }
        } else {
            match importador::ler_arquivo(&caminho_bloco, &opcoes) {
                Ok(cena) => inspecionar(&cena, &regras),
                Err(e) => Laudo::arquivo_nao_abre(&regras, format!("{e}"), "importador"),
            }
        };

        acumular_comparacao(&esperado, &laudo, &mut tabela);
        total_arquivos += 1;
    }

    println!("Arquivos avaliados: {total_arquivos}");
    println!(
        "{:<6} {:>8} {:>8} {:>16}",
        "Codigo", "Acertos", "Faltas", "FalsosPositivos"
    );
    for (cod, m) in &tabela {
        println!(
            "{:<6} {:>8} {:>8} {:>16}",
            cod.rotulo(),
            m.acertos,
            m.faltas,
            m.falsos_positivos
        );
    }
}
