//! Projetos reais, cada arquivo num processo filho: o próprio binário de teste, chamado de novo com o
//! número do arquivo em [`VAR_FILHO`].
//!
//! Lidos em sequência no mesmo processo, o pico de um arquivo carrega a memória que o alocador reteve
//! do anterior, e o limite de 2 GB passa a depender da ordem. No filho só entra a leitura dele.
//!
//! O filho escreve o que achou em linhas `arquivo N: ...`, cada medida numa linha de [`MARCA_MEDIDA`]
//! e, por último, [`MARCA_FIM`]. O pai repassa só as linhas do arquivo e reprova o filho que falhou,
//! que não rodou até o fim, que não mediu ou que passou de um limite. O que o filho escreve no erro
//! padrão pode ter nome de arquivo: não é repassado.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use leitor_rvt::{Erro, Leitura, Opcoes, ler_arquivo};

use super::{pico_de_memoria, zerar_pico};

/// Tempo máximo de cada leitura.
pub const LIMITE_TEMPO: Duration = Duration::from_secs(180);
/// Pico máximo de memória do processo em cada leitura.
pub const LIMITE_MEMORIA: u64 = 2 * 1024 * 1024 * 1024;
pub const MB: f64 = 1024.0 * 1024.0;

/// Número (a partir de 1) do arquivo que este processo filho tem que ler.
pub const VAR_FILHO: &str = "LEITOR_RVT_FILHO";
const MARCA_MEDIDA: &str = "#medida ";
const MARCA_FIM: &str = "#fim";

/// Os `.rvt` direto da pasta, em ordem. Sem descer em subpastas (pode ser um disco de rede).
pub fn arquivos_rvt(pasta: &str) -> Vec<PathBuf> {
    let entradas = std::fs::read_dir(pasta).unwrap_or_else(|e| {
        panic!(
            "não consegui listar a pasta de LEITOR_RVT_REAIS: {:?}",
            e.kind()
        )
    });
    let mut lista: Vec<PathBuf> = entradas
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("rvt")))
        .collect();
    lista.sort();
    lista
}

/// O número do arquivo, quando este processo é um filho.
pub fn numero_do_filho() -> Option<usize> {
    let texto = std::env::var(VAR_FILHO).ok()?;
    Some(texto.parse().expect("LEITOR_RVT_FILHO é um número"))
}

/// O trabalho do filho: lê o arquivo `n` com `ler` (que devolve os problemas) e falha se houver algum.
pub fn ser_filho(pasta: &str, n: usize, ler: impl FnOnce(usize, &Path) -> Vec<String>) {
    // O libtest pode deixar "test nome ... " aberto na linha.
    println!();
    let arquivos = arquivos_rvt(pasta);
    let caminho = arquivos.get(n - 1).expect("o arquivo do filho existe");
    let problemas = ler(n, caminho);
    for problema in &problemas {
        println!("arquivo {n}: PROBLEMA: {problema}");
    }
    println!("{MARCA_FIM}");
    assert!(problemas.is_empty(), "arquivo {n}: {problemas:?}");
}

/// Lê o arquivo medindo o tempo e o pico de memória, e avisa o pai das duas medidas. O texto é o das
/// medidas, para a saída.
pub fn ler_medindo(caminho: &Path, opcoes: &Opcoes) -> (Result<Leitura, Erro>, String) {
    let zerado = zerar_pico();
    let inicio = Instant::now();
    let resultado = ler_arquivo(caminho, opcoes);
    let tempo = inicio.elapsed();
    let texto = match pico_de_memoria().filter(|_| zerado) {
        Some(pico) => {
            println!("{MARCA_MEDIDA}{} {pico}", tempo.as_millis());
            format!(
                "{:.2} s, pico da leitura {:.0} MB",
                tempo.as_secs_f64(),
                pico as f64 / MB
            )
        }
        None => format!("{:.2} s, pico da leitura não medido", tempo.as_secs_f64()),
    };
    (resultado, texto)
}

/// Roda o teste `teste` num filho para cada um dos `quantos` arquivos, um de cada vez, e devolve os
/// problemas. Cada filho tem que medir `leituras` leituras.
pub fn rodar_filhos(teste: &str, quantos: usize, leituras: usize) -> Vec<String> {
    let mut problemas = Vec::new();
    for n in 1..=quantos {
        let saida = Command::new(std::env::current_exe().expect("o binário de teste"))
            .args([teste, "--exact", "--include-ignored", "--nocapture"])
            .env(VAR_FILHO, n.to_string())
            .output()
            .expect("o processo filho começa");
        let texto = String::from_utf8_lossy(&saida.stdout);
        let do_arquivo = format!("arquivo {n}: ");
        for linha in texto.lines().filter(|l| l.starts_with(&do_arquivo)) {
            println!("{linha}");
        }
        problemas.extend(
            conferir_filho(
                saida.status.success(),
                &saida.status.to_string(),
                &texto,
                leituras,
            )
            .into_iter()
            .map(|p| format!("arquivo {n}: {p}")),
        );
    }
    problemas
}

/// O que reprova um filho, pela situação de saída e pelo que ele escreveu.
pub fn conferir_filho(saiu_bem: bool, situacao: &str, saida: &str, leituras: usize) -> Vec<String> {
    let mut problemas: Vec<String> = saida
        .lines()
        .filter_map(|l| Some(l.split_once(": PROBLEMA: ")?.1.to_string()))
        .collect();
    let terminou = saida.lines().any(|l| l == MARCA_FIM);
    if !terminou {
        problemas.push(format!(
            "o processo filho não rodou até o fim ({situacao}); para ver o motivo, rode o teste com {VAR_FILHO} no número do arquivo"
        ));
    } else if !saiu_bem && problemas.is_empty() {
        problemas.push(format!("o processo filho falhou ({situacao})"));
    }
    let medidas: Vec<(u64, u64)> = saida
        .lines()
        .filter_map(|l| {
            let (tempo, pico) = l.strip_prefix(MARCA_MEDIDA)?.split_once(' ')?;
            Some((tempo.parse().ok()?, pico.parse().ok()?))
        })
        .collect();
    if medidas.len() != leituras {
        problemas.push(format!(
            "o processo filho mediu {} de {leituras} leitura(s): sem o tempo e o pico de memória os limites não estão provados",
            medidas.len()
        ));
    }
    for (tempo, pico) in medidas {
        if u128::from(tempo) >= LIMITE_TEMPO.as_millis() {
            problemas.push(format!("a leitura demorou {:.1} s", tempo as f64 / 1000.0));
        }
        if pico >= LIMITE_MEMORIA {
            problemas.push(format!(
                "pico de memória da leitura de {:.0} MB, acima de 2 GB",
                pico as f64 / MB
            ));
        }
    }
    problemas
}
