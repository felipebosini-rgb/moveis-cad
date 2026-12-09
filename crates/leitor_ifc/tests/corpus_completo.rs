//! Corpus completo (ignorado por padrão): aponta-se a variável `LEITOR_IFC_CORPUS` para uma ou
//! mais pastas (separadas pelo separador de caminhos do sistema) com `.ifc` e `.ifczip`. Cada
//! arquivo é lido com geometria; a saída tem só números e códigos (sem nomes), e os erros saem
//! como categoria. Ex.: `LEITOR_IFC_CORPUS=/mnt/project-files/leitor-ifc/corpus-publico/:/tmp/corpus-ifc/bsi
//! cargo test -p leitor_ifc --release --test corpus_completo -- --ignored --nocapture`.

use std::path::PathBuf;
use std::time::Instant;

use leitor_ifc::{Opcoes, ler_arquivo};

fn arquivos_das_pastas(variavel: &str) -> Vec<PathBuf> {
    let mut lista = Vec::new();
    for pasta in std::env::split_paths(variavel) {
        // Só a pasta indicada, sem descer em subpastas (corpus do buildingSMART tem subpastas: os
        // caminhos das subpastas são passados à parte, ou a variável aponta para cada uma).
        let Ok(entradas) = std::fs::read_dir(&pasta) else {
            continue;
        };
        for entrada in entradas.filter_map(Result::ok) {
            let p = entrada.path();
            if p.is_file()
                && p.extension()
                    .and_then(|x| x.to_str())
                    .is_some_and(|x| matches!(x.to_ascii_lowercase().as_str(), "ifc" | "ifczip"))
            {
                lista.push(p);
            }
        }
    }
    lista.sort();
    lista
}

#[test]
#[ignore = "lê o corpus completo; depende de LEITOR_IFC_CORPUS"]
fn corpus_completo_abre_com_geometria() {
    let Ok(variavel) = std::env::var("LEITOR_IFC_CORPUS") else {
        println!("LEITOR_IFC_CORPUS não definida: nada a fazer.");
        return;
    };
    let arquivos = arquivos_das_pastas(&variavel);
    println!("{} arquivos", arquivos.len());
    // Sem arquivo nenhum o teste passaria à toa (revisão do PR 85, M5): a pasta tem de existir e ter modelos.
    assert!(
        !arquivos.is_empty(),
        "LEITOR_IFC_CORPUS={variavel} não tem nenhum .ifc ou .ifczip nas pastas indicadas"
    );
    let opcoes = Opcoes {
        gerar_geometria: true,
        ..Opcoes::default()
    };
    let mut problemas = Vec::new();
    for (i, caminho) in arquivos.iter().enumerate() {
        let n = i + 1;
        let inicio = Instant::now();
        match ler_arquivo(caminho, &opcoes) {
            Ok(leitura) => {
                let r = &leitura.relatorio;
                println!(
                    "arquivo {n}: ok, {}, {} entidades, {} elementos ({} com malha, {} falhas), {} triângulos, escanear {:.2} s, geometria {:.2} s",
                    r.esquema.nome(),
                    r.entidades_total,
                    r.elementos_construcao,
                    r.elementos_com_malha,
                    r.elementos_com_falha,
                    r.triangulos_total,
                    r.tempo_escanear.as_secs_f64(),
                    r.tempo_geometria.as_secs_f64(),
                );
                if r.elementos_com_falha > 0 {
                    problemas.push(format!("arquivo {n}: {} falhas", r.elementos_com_falha));
                }
            }
            Err(erro) => {
                println!(
                    "arquivo {n}: erro, {erro}, {:.2} s",
                    inicio.elapsed().as_secs_f64()
                );
                problemas.push(format!("arquivo {n}: erro"));
            }
        }
    }
    assert!(problemas.is_empty(), "problemas: {problemas:?}");
}
