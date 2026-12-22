//! Arquivos estragados a partir do menor `.rvt` da pasta indicada em `LEITOR_RVT_REAIS` (um projeto
//! real de pessoa ou de parceiro: nada dele entra no repositório, e a saída não traz o nome).
//!
//! `#[ignore]`: só roda quando pedido, por exemplo
//! `LEITOR_RVT_REAIS=/caminho/da/pasta cargo test -p leitor_rvt --release --test reais_estragados -- --ignored --nocapture`.
//! Sem a variável, o teste avisa com `println!` que NÃO rodou.
//!
//! É a mesma propriedade de `tests/estragados.rs` (que roda sobre as amostras do pacote), com os mesmos
//! tipos de mutação e a mesma distribuição de posições: `Ok` ou `Err`, sem derrubar o processo, sem
//! passar de 30 s, mensagem sem caminho nem termo interno. Aqui: `LEITOR_RVT_CASOS` tem padrão 40, e o
//! pico de memória do processo é medido do começo ao fim e reprova acima de 2 GB.
//!
//! Só informa, sem reprovar: quantos casos abertos têm menos elementos que o original e nenhum sinal
//! de `incompleto`.
//!
//! As mutações e as medidas de memória vêm de `tests/comum/mod.rs`, o mesmo módulo de `estragados.rs`.

mod comum;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use comum::{aplicar, categoria, mutacao, pico_de_memoria, posicoes_de_metadados, zerar_pico};
use leitor_rvt::{Erro, Opcoes, ler_bytes};
use proptest::prelude::*;
use proptest::test_runner::{TestCaseError, TestRunner};

const CASOS_PADRAO: u32 = 40;
/// Tempo máximo de cada leitura deste teste. Passou disso, é reprovação (propriedade do teste).
const TEMPO_MAXIMO: Duration = Duration::from_secs(30);
const LIMITE_MEMORIA: u64 = 2 * 1024 * 1024 * 1024;
const SEMENTE: u64 = 0x5EED_0040;

fn casos() -> u32 {
    std::env::var("LEITOR_RVT_CASOS")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(CASOS_PADRAO)
}

fn opcoes() -> Opcoes {
    Opcoes {
        tempo_maximo: TEMPO_MAXIMO,
        leituras_simultaneas_maximas: 64,
        ..Opcoes::default()
    }
}

/// O menor `.rvt` direto da pasta (sem subpastas). `None` se não há nenhum.
fn menor_rvt(pasta: &str) -> Option<PathBuf> {
    let entradas = std::fs::read_dir(pasta).unwrap_or_else(|e| {
        panic!(
            "não consegui listar a pasta de LEITOR_RVT_REAIS: {:?}",
            e.kind()
        )
    });
    entradas
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("rvt")))
        .min_by_key(|p| std::fs::metadata(p).map_or(u64::MAX, |m| m.len()))
}

#[test]
#[ignore = "lê o menor arquivo real da pasta de LEITOR_RVT_REAIS"]
fn menor_projeto_real_estragado_nao_cai_nem_passa_do_tempo() {
    let Ok(pasta) = std::env::var("LEITOR_RVT_REAIS") else {
        println!("LEITOR_RVT_REAIS não definida: teste de arquivos estragados reais NÃO rodou.");
        return;
    };
    let Some(caminho) = menor_rvt(&pasta) else {
        panic!("nenhum .rvt direto na pasta de LEITOR_RVT_REAIS");
    };
    let base = std::fs::read(&caminho).expect("ler o arquivo real (menor da pasta)");
    let tamanho_mb = base.len() as f64 / (1024.0 * 1024.0);
    println!("arquivo 1 (o menor da pasta): {tamanho_mb:.1} MB");
    let medido = zerar_pico();

    let metadados = posicoes_de_metadados(&base);
    // Sem estragar nada, o arquivo abre (senão as mutações não provam nada). Dele sai o número de
    // elementos de referência, para comparar os casos que abrirem.
    let elementos_original = ler_bytes(base.clone(), &opcoes())
        .unwrap_or_else(|e| panic!("arquivo 1: o arquivo sem estrago precisa abrir: {e}"))
        .relatorio
        .elementos;

    let contagem: Mutex<BTreeMap<&'static str, u64>> = Mutex::new(BTreeMap::new());
    let maior_tempo: Mutex<Duration> = Mutex::new(Duration::ZERO);
    let sem_sinal_com_menos_elementos = AtomicUsize::new(0);
    let config = ProptestConfig {
        cases: casos(),
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(SEMENTE),
        max_shrink_iters: 10,
        ..ProptestConfig::default()
    };
    let mut executor = TestRunner::new(config);
    let resultado = executor.run(&mutacao(base.len(), &metadados), |m| {
        let bytes = aplicar(&base, &m);
        let inicio = Instant::now();
        let r = ler_bytes(bytes, &opcoes());
        let tempo = inicio.elapsed();
        {
            let mut mt = maior_tempo.lock().unwrap_or_else(PoisonError::into_inner);
            *mt = (*mt).max(tempo);
        }
        {
            let mut c = contagem.lock().unwrap_or_else(PoisonError::into_inner);
            let chave = match &r {
                Ok(_) => "Ok",
                Err(e) => categoria(e),
            };
            *c.entry(chave).or_default() += 1;
        }
        match &r {
            Ok(leitura) => {
                if leitura.relatorio.elementos < elementos_original
                    && leitura.relatorio.incompleto.is_empty()
                {
                    sem_sinal_com_menos_elementos.fetch_add(1, Ordering::SeqCst);
                }
                Ok(())
            }
            Err(Erro::TempoEsgotado { limite }) => Err(TestCaseError::fail(format!(
                "passou do tempo máximo de {limite:?}"
            ))),
            Err(e) => {
                let texto = e.to_string();
                prop_assert!(
                    !texto.contains('/') && !texto.contains("rvt"),
                    "mensagem de erro com caminho ou termo interno: {texto}"
                );
                Ok(())
            }
        }
    });

    let contagem = contagem
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    let maior = maior_tempo
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    let total: u64 = contagem.values().sum();
    println!(
        "estragados do arquivo 1 (semente {SEMENTE:#x}): {total} casos, maior tempo {:.2} s",
        maior.as_secs_f64()
    );
    for (categoria, n) in &contagem {
        println!("  {categoria}: {n}");
    }
    println!(
        "arquivo 1: casos abertos com menos elementos que o original e sem sinal de incompleto: {} (só informa)",
        sem_sinal_com_menos_elementos.load(Ordering::SeqCst)
    );
    if let Err(e) = resultado {
        panic!("arquivo 1 (semente {SEMENTE:#x}; repita com LEITOR_RVT_CASOS): {e}");
    }
    let ok = contagem.get("Ok").copied().unwrap_or(0);
    assert!(
        ok > 0,
        "arquivo 1: nenhum caso abriu; o teste não prova que o leitor aceita o que é válido"
    );
    assert!(
        total > ok,
        "arquivo 1: nenhum caso deu erro; o teste não prova nada"
    );
    match (medido, pico_de_memoria()) {
        (true, Some(pico)) => {
            println!(
                "pico de memória do processo no fim: {:.0} MB",
                pico as f64 / (1024.0 * 1024.0)
            );
            assert!(pico < LIMITE_MEMORIA, "pico de memória acima de 2 GB");
        }
        _ => println!("pico de memória não medido nesta plataforma"),
    }
}
