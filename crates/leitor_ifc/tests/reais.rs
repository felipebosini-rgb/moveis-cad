//! Arquivos reais de uma pessoa, lidos direto da pasta indicada em `LEITOR_IFC_REAIS` (ignorado
//! por padrão). Nada deles é copiado, e a saída tem só números e códigos, nunca nomes, camadas,
//! textos ou coordenadas.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use leitor_ifc::{Opcoes, ler_arquivo};

const LIMITE: Duration = Duration::from_secs(120);

#[test]
#[ignore = "lê arquivos reais; depende de LEITOR_IFC_REAIS"]
fn modelos_reais_abrem_sem_erro_e_no_prazo() {
    let Ok(pasta) = std::env::var("LEITOR_IFC_REAIS") else {
        println!("LEITOR_IFC_REAIS não definida: nada a fazer.");
        return;
    };
    // Só a pasta indicada, sem descer em subpastas (pode ser um disco de rede).
    let mut lista: Vec<PathBuf> = std::fs::read_dir(&pasta)
        .unwrap_or_else(|e| panic!("não consegui listar a pasta: {:?}", e.kind()))
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| {
            p.extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| matches!(x.to_ascii_lowercase().as_str(), "ifc" | "ifczip"))
        })
        .collect();
    lista.sort();
    println!("{} arquivos na pasta", lista.len());
    assert!(
        !lista.is_empty(),
        "a pasta LEITOR_IFC_REAIS não tem nenhum .ifc ou .ifczip"
    );
    let opcoes = Opcoes {
        gerar_geometria: true,
        ..Opcoes::default()
    };
    let mut problemas = Vec::new();
    for (i, caminho) in lista.iter().enumerate() {
        let n = i + 1;
        let inicio = Instant::now();
        let resultado = ler_arquivo(caminho, &opcoes);
        let tempo = inicio.elapsed();
        match resultado {
            Ok(leitura) => {
                let r = &leitura.relatorio;
                println!(
                    "arquivo {n}: ok, {}, {} entidades, {} elementos, {} falhas, {:.2} s",
                    r.esquema.nome(),
                    r.entidades_total,
                    r.elementos_construcao,
                    r.elementos_com_falha,
                    tempo.as_secs_f64()
                );
                if tempo >= LIMITE {
                    problemas.push(format!("arquivo {n}: demorou {tempo:?}"));
                }
            }
            Err(erro) => {
                println!("arquivo {n}: erro, {erro}, {:.2} s", tempo.as_secs_f64());
                problemas.push(format!("arquivo {n}: erro"));
            }
        }
    }
    assert!(problemas.is_empty(), "problemas: {problemas:?}");
}
