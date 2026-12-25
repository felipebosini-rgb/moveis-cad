//! Arquivos estragados a partir do menor `.rvt` da pasta indicada em `LEITOR_RVT_REAIS` **em que a
//! segunda passada rodou** e pôs parede em malha (um projeto real de pessoa ou de parceiro: nada dele
//! entra no repositório, e a saída não traz o nome). Num arquivo de ano sem malha, a passada não seria
//! posta à prova. Cada arquivo estragado é lido nos dois modos que usam a malha: o padrão, que só
//! confere, e `Paredes::PelaMalha`, que também escolhe a base.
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
//! de `incompleto`, e em quantos a passada pôs parede em malha ou falhou.
//!
//! As mutações e as medidas de memória vêm de `tests/comum/mod.rs`, o mesmo módulo de `estragados.rs`.

mod comum;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use comum::filhos::arquivos_rvt;
use comum::{aplicar, categoria, mutacao, pico_de_memoria, posicoes_de_metadados, zerar_pico};
use leitor_rvt::{Erro, MotivoDeConferir, Opcoes, Paredes, Relatorio, ler_bytes};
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

fn opcoes(paredes: Paredes) -> Opcoes {
    Opcoes {
        paredes,
        tempo_maximo: TEMPO_MAXIMO,
        leituras_simultaneas_maximas: 64,
        ..Opcoes::default()
    }
}

/// O arquivo que serve de base: os bytes e o relatório da leitura dele sem estrago.
struct Base {
    bytes: Vec<u8>,
    relatorio: Relatorio,
}

/// O menor `.rvt` direto da pasta (sem subpastas) em que a segunda passada rodou e pôs parede em
/// malha. Lê do menor para o maior até achar.
fn menor_com_malha(pasta: &str) -> Option<Base> {
    let mut arquivos = arquivos_rvt(pasta);
    arquivos.sort_by_key(|p| std::fs::metadata(p).map_or(u64::MAX, |m| m.len()));
    arquivos.iter().enumerate().find_map(|(i, caminho)| {
        let n = i + 1;
        let bytes = std::fs::read(caminho).expect("ler o arquivo real");
        match ler_bytes(bytes.clone(), &opcoes(Paredes::PelaMalha)) {
            Ok(leitura) => {
                let relatorio = leitura.relatorio;
                println!(
                    "{n}º menor da pasta: ano {}, passada de {:.1} s, {} paredes da malha",
                    relatorio.ano,
                    relatorio.tempo_malha.as_secs_f64(),
                    relatorio.paredes_da_malha.len()
                );
                let serve = relatorio.tempo_malha > Duration::ZERO
                    && !relatorio.paredes_da_malha.is_empty()
                    && !relatorio
                        .incompleto
                        .iter()
                        .any(|s| s.contains("malha salva"));
                serve.then_some(Base { bytes, relatorio })
            }
            Err(e) => {
                println!("{n}º menor da pasta: não serve de base ({e})");
                None
            }
        }
    })
}

#[test]
#[ignore = "lê arquivos reais; depende de LEITOR_RVT_REAIS"]
fn menor_projeto_real_estragado_nao_cai_nem_passa_do_tempo() {
    let Ok(pasta) = std::env::var("LEITOR_RVT_REAIS") else {
        println!("LEITOR_RVT_REAIS não definida: teste de arquivos estragados reais NÃO rodou.");
        return;
    };
    let medido = zerar_pico();
    // Sem estragar nada, o arquivo abre (senão as mutações não provam nada). Dele sai o número de
    // elementos de referência, para comparar os casos que abrirem.
    let Some(Base {
        bytes: base,
        relatorio: original,
    }) = menor_com_malha(&pasta)
    else {
        panic!("nenhum .rvt direto na pasta de LEITOR_RVT_REAIS em que a passada da malha rodou");
    };
    let elementos_original = original.elementos;
    println!(
        "arquivo 1 (o menor em que a passada rodou): {:.1} MB, ano {}, {} paredes da malha, {elementos_original} elementos",
        base.len() as f64 / (1024.0 * 1024.0),
        original.ano,
        original.paredes_da_malha.len()
    );
    let metadados = posicoes_de_metadados(&base);

    let contagem: Mutex<BTreeMap<&'static str, u64>> = Mutex::new(BTreeMap::new());
    let maior_tempo: Mutex<Duration> = Mutex::new(Duration::ZERO);
    let sem_sinal_com_menos_elementos = AtomicUsize::new(0);
    let com_parede_em_malha = AtomicUsize::new(0);
    let com_falha_na_malha = AtomicUsize::new(0);
    let conferidas = AtomicUsize::new(0);
    let config = ProptestConfig {
        cases: casos(),
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(SEMENTE),
        max_shrink_iters: 10,
        ..ProptestConfig::default()
    };
    let mut executor = TestRunner::new(config);
    let resultado = executor.run(&mutacao(base.len(), &metadados), |m| {
        let estragado = aplicar(&base, &m);
        for paredes in [Paredes::CalculadaConferida, Paredes::PelaMalha] {
            let inicio = Instant::now();
            let r = ler_bytes(estragado.clone(), &opcoes(paredes));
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
                    let calculadas = leitura.relatorio.paredes_calculadas.len();
                    let a_conferir = &leitura.relatorio.paredes_a_conferir;
                    if paredes == Paredes::PelaMalha {
                        prop_assert!(a_conferir.is_empty());
                    } else {
                        // Em malha: as da exportação, com esse motivo, e as contraditas que passaram.
                        let da_malha: BTreeSet<&str> = leitura
                            .relatorio
                            .paredes_da_malha
                            .iter()
                            .map(String::as_str)
                            .collect();
                        let em_malha = a_conferir
                            .iter()
                            .filter(|p| {
                                p.motivo == MotivoDeConferir::JaEmMalha
                                    || p.motivo == MotivoDeConferir::AlturaOuEspessura
                                        && da_malha.contains(p.global_id.as_str())
                            })
                            .count();
                        prop_assert_eq!(em_malha, leitura.relatorio.paredes_da_malha.len());
                        let das_calculadas = a_conferir.len() - em_malha;
                        prop_assert!(das_calculadas <= calculadas);
                        if das_calculadas < calculadas {
                            conferidas.fetch_add(1, Ordering::SeqCst);
                        }
                    }
                    if paredes == Paredes::PelaMalha
                        && !leitura.relatorio.paredes_da_malha.is_empty()
                    {
                        com_parede_em_malha.fetch_add(1, Ordering::SeqCst);
                    }
                    if leitura
                        .relatorio
                        .avisos
                        .iter()
                        .any(|aviso| aviso.starts_with("A malha salva das paredes"))
                    {
                        com_falha_na_malha.fetch_add(1, Ordering::SeqCst);
                    }
                }
                Err(Erro::TempoEsgotado { limite }) => {
                    return Err(TestCaseError::fail(format!(
                        "passou do tempo máximo de {limite:?}"
                    )));
                }
                Err(e) => {
                    let texto = e.to_string();
                    prop_assert!(
                        !texto.contains('/') && !texto.contains("rvt"),
                        "mensagem de erro com caminho ou termo interno: {texto}"
                    );
                }
            }
        }
        Ok(())
    });

    let contagem = contagem
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    let maior = maior_tempo
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    let total: u64 = contagem.values().sum();
    println!(
        "estragados do arquivo 1 (semente {SEMENTE:#x}): {total} leituras ({} estragos, dois modos), maior tempo {:.2} s",
        total / 2,
        maior.as_secs_f64()
    );
    for (categoria, n) in &contagem {
        println!("  {categoria}: {n}");
    }
    println!(
        "arquivo 1: leituras abertas com menos elementos que o original e sem sinal de incompleto: {} (só informa)",
        sem_sinal_com_menos_elementos.load(Ordering::SeqCst)
    );
    println!(
        "arquivo 1: leituras abertas com parede desenhada pela malha: {}, com parede conferida por ela: {}, com falha na passada da malha: {} (só informa)",
        com_parede_em_malha.load(Ordering::SeqCst),
        conferidas.load(Ordering::SeqCst),
        com_falha_na_malha.load(Ordering::SeqCst)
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
