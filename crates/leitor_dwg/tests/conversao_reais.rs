//! Conversão de desenhos reais de uma pessoa, lidos direto da pasta de `LEITOR_DWG_REAIS`.
//!
//! `#[ignore]`: só roda quando pedido (`cargo test -p leitor_dwg --release --test
//! conversao_reais -- --ignored --nocapture`). Os arquivos são particulares: nada deles é
//! copiado, e a saída tem só números e nomes fixos de forma ("linha", "cota"...), nunca nomes
//! de arquivo, camada, bloco ou texto, nem as mensagens de aviso (podem citar nomes).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

use leitor_dwg::{Opcoes, ler_desenho_arquivo};
use modelo::Documento2D;

fn arquivos_dwg(pasta: &str) -> Vec<PathBuf> {
    let mut lista: Vec<PathBuf> = std::fs::read_dir(pasta)
        .unwrap_or_else(|e| panic!("não consegui listar a pasta: {:?}", e.kind()))
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("dwg")))
        .collect();
    lista.sort();
    lista
}

/// Entidades do documento por forma (nome fixo da forma), e o total.
fn por_forma(doc: &Documento2D) -> (BTreeMap<String, usize>, usize) {
    let mut mapa = BTreeMap::new();
    let mut total = 0;
    for lista in doc.listas() {
        for e in lista {
            let nome = serde_json::to_value(e)
                .ok()
                .and_then(|v| v.get("forma").and_then(|f| f.as_str().map(str::to_owned)))
                .unwrap_or_else(|| "?".to_owned());
            *mapa.entry(nome).or_default() += 1;
            total += 1;
        }
    }
    (mapa, total)
}

/// Cotas sem bloco: o `cad2d` não as grava no DXF (regra do documento).
fn cotas_sem_bloco(doc: &Documento2D) -> usize {
    doc.listas()
        .flat_map(|l| l.iter())
        .filter(|e| matches!(&e.forma, modelo::Forma2D::Cota(c) if c.nome_bloco.is_empty()))
        .count()
}

#[test]
#[ignore = "lê arquivos reais; depende de LEITOR_DWG_REAIS"]
fn desenhos_reais_convertem_e_voltam_pelo_dxf() {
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
        let desenho = match ler_desenho_arquivo(caminho, &opcoes) {
            Ok(d) => d,
            Err(e) => {
                println!("arquivo {n}: erro, {e}");
                problemas.push(format!("arquivo {n}: erro de leitura"));
                continue;
            }
        };
        let tempo = inicio.elapsed();
        let r = &desenho.relatorio;
        let (formas, total) = por_forma(&desenho.documento);
        println!(
            "arquivo {n}: versão {}, leitura+conversão {:.2} s; {} entidades no relatório da leitura, {} no documento ({} blocos, {} folhas, {} camadas); {} avisos",
            r.versao_codigo,
            tempo.as_secs_f64(),
            r.total_entidades(),
            total,
            desenho.documento.blocos.len(),
            desenho.documento.folhas.len(),
            desenho.documento.camadas.len(),
            desenho.avisos.len(),
        );
        println!("  formas: {formas:?}");
        // Só os avisos de texto fixo (tipos e quantidades); os outros podem citar nomes.
        for aviso in &desenho.avisos {
            if aviso.starts_with("Entidades do DWG não convertidas")
                || aviso.starts_with("A leitura do DWG registrou avisos")
                || aviso.starts_with("Hachura associativa")
                || aviso.starts_with("Inserção em matriz")
            {
                println!("  aviso: {aviso}");
            }
        }
        if let Some(c) = desenho.documento.primeiro_numero_invalido() {
            problemas.push(format!("arquivo {n}: número inválido em {c}"));
        }
        // Ida e volta pelo DXF do cad2d: grava, lê e confere a contagem de entidades.
        match cad2d::gravar_dxf(&desenho.documento) {
            Ok(g) => match cad2d::ler_dxf(&g.bytes) {
                Ok(volta) => {
                    let (_, total_volta) = por_forma(&volta.documento);
                    println!(
                        "  DXF: {:.1} MB gravados, {} entidades na volta, {} avisos na gravação, {} na leitura",
                        g.bytes.len() as f64 / (1024.0 * 1024.0),
                        total_volta,
                        g.avisos.len(),
                        volta.avisos.len()
                    );
                    // Só as cotas sem bloco deixam de ser gravadas; o resto precisa voltar inteiro.
                    let esperado = total - cotas_sem_bloco(&desenho.documento);
                    if total_volta != esperado {
                        problemas.push(format!(
                            "arquivo {n}: voltou com {total_volta} entidades, esperado {esperado} (de {total})"
                        ));
                    }
                }
                Err(e) => problemas.push(format!("arquivo {n}: o DXF gravado não abre: {e}")),
            },
            Err(e) => problemas.push(format!("arquivo {n}: gravar DXF falhou: {e}")),
        }
    }
    assert!(problemas.is_empty(), "problemas: {problemas:?}");
}
