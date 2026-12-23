//! Arquivos estragados a partir das duas amostras sintéticas do pacote (ver `tests/dados/ORIGEM.md`):
//! bytes trocados, arquivo cortado, bytes inseridos e campos de 32 bits trocados por valores absurdos
//! (0, 0xFFFFFFFF e 0x7FFFFFFF, em posição alinhada a 4).
//!
//! Onde cai cada mutação: um quarto das posições no cabeçalho OLE (os primeiros 512 bytes), um quarto
//! nos metadados do contêiner (a FAT e a cadeia do diretório, lidas do próprio arquivo base) e a metade
//! em qualquer lugar do arquivo.
//!
//! Propriedade: `ler_bytes` devolve `Ok` ou `Err`, **sem derrubar o processo** e **sem passar de 30 s**
//! (`TempoEsgotado` reprova). A mensagem de erro não traz `/` nem `rvt`. Panic que a leitura pegou
//! conta como erro (`Danificado`, categoria "Danificado (panic pego)") e aparece no resumo. No Linux,
//! o pico de memória do processo (`VmHWM`) no fim tem que ficar abaixo de 2 GB.
//!
//! Casos: 1500 por amostra. `LEITOR_RVT_CASOS` troca o número. Semente fixa, para o CI rodar sempre os
//! mesmos casos: um caso que falha, falha sempre. O resumo (quantos Ok e quantos de cada erro) sai
//! com `-- --nocapture`.
//!
//! Não usa nenhum arquivo de pessoa: só as amostras do pacote. As mutações e as medidas de memória
//! estão em `tests/comum/mod.rs`, junto com `reais.rs` e `reais_estragados.rs`.

mod comum;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use comum::{aplicar, categoria, mutacao, pico_de_memoria, posicoes_de_metadados};
use leitor_rvt::{Erro, Opcoes, ler_bytes};
use proptest::prelude::*;
use proptest::test_runner::TestRunner;

const CASOS_PADRAO: u32 = 1500;
/// Tempo máximo de cada leitura deste teste. Passou disso, é reprovação (propriedade do teste).
const TEMPO_MAXIMO: Duration = Duration::from_secs(30);
const LIMITE_MEMORIA: u64 = 2 * 1024 * 1024 * 1024;
const SEMENTE_2024: u64 = 0x5EED_2024;
const SEMENTE_2023: u64 = 0x5EED_2023;

fn casos() -> u32 {
    std::env::var("LEITOR_RVT_CASOS")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(CASOS_PADRAO)
}

fn amostra(nome: &str) -> Vec<u8> {
    let caminho = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/dados")
        .join(nome);
    std::fs::read(&caminho).unwrap_or_else(|e| panic!("amostra {nome} ilegível: {e}"))
}

/// Opções do teste: sem a trava de uma leitura por vez (os dois testes deste binário rodam em
/// paralelo) e com o tempo de 30 s.
fn opcoes() -> Opcoes {
    Opcoes {
        tempo_maximo: TEMPO_MAXIMO,
        leituras_simultaneas_maximas: 64,
        ..Opcoes::default()
    }
}

/// Resumo de uma amostra: quantos casos deram cada resultado, e o tempo do caso mais lento.
#[derive(Default)]
struct Resumo {
    contagem: BTreeMap<&'static str, u64>,
    maior_tempo: Duration,
}

/// Roda os casos de uma amostra e confere a propriedade.
fn roda(nome: &str, base: Vec<u8>, semente: u64) {
    let metadados = posicoes_de_metadados(&base);
    // Sem estragar nada, o arquivo abre (senão as mutações não provam nada).
    ler_bytes(base.clone(), &opcoes())
        .unwrap_or_else(|e| panic!("{nome}: o arquivo base precisa abrir: {e}"));

    let resumo = Mutex::new(Resumo::default());
    let config = ProptestConfig {
        cases: casos(),
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(semente),
        max_shrink_iters: 50,
        ..ProptestConfig::default()
    };
    let mut executor = TestRunner::new(config);
    let resultado = executor.run(&mutacao(base.len(), &metadados), |m| {
        let bytes = aplicar(&base, &m);
        let inicio = Instant::now();
        let r = ler_bytes(bytes, &opcoes());
        let tempo = inicio.elapsed();
        {
            let mut s = resumo.lock().unwrap_or_else(PoisonError::into_inner);
            s.maior_tempo = s.maior_tempo.max(tempo);
            let chave = match &r {
                Ok(_) => "Ok",
                Err(e) => categoria(e),
            };
            *s.contagem.entry(chave).or_default() += 1;
        }
        match &r {
            Ok(_) => Ok(()),
            Err(Erro::TempoEsgotado { limite }) => Err(proptest::test_runner::TestCaseError::fail(
                format!("passou do tempo máximo de {limite:?}"),
            )),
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

    let resumo = resumo.into_inner().unwrap_or_else(PoisonError::into_inner);
    let total: u64 = resumo.contagem.values().sum();
    println!(
        "estragados {nome} (semente {semente:#x}): {total} casos, maior tempo {:.2} s",
        resumo.maior_tempo.as_secs_f64()
    );
    for (categoria, n) in &resumo.contagem {
        println!("  {categoria}: {n}");
    }
    if let Err(e) = resultado {
        panic!("{nome} (semente {semente:#x}; repita com LEITOR_RVT_CASOS): {e}");
    }
    let ok = resumo.contagem.get("Ok").copied().unwrap_or(0);
    assert!(
        ok > 0,
        "{nome}: nenhum caso abriu; o teste não prova que o leitor aceita o que é válido"
    );
    assert!(
        total > ok,
        "{nome}: nenhum caso deu erro; o teste não prova nada"
    );
    if let Some(pico) = pico_de_memoria() {
        println!(
            "  pico de memória do processo (VmHWM) no fim: {:.0} MB",
            pico as f64 / (1024.0 * 1024.0)
        );
        assert!(
            pico < LIMITE_MEMORIA,
            "{nome}: pico de memória acima de 2 GB"
        );
    }
}

#[test]
fn estragados_amostra_2024() {
    roda(
        "amostra 2024",
        amostra("architectural-2024.rvt"),
        SEMENTE_2024,
    );
}

#[test]
fn estragados_amostra_2023() {
    roda("amostra 2023", amostra("structural-2023.rvt"), SEMENTE_2023);
}
