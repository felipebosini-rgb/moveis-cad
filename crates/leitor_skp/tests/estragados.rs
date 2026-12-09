//! Arquivos .skp estragados a partir de gerados pelo escritor da OpenSKP: bytes trocados, zerados,
//! inseridos e cortes no meio.
//!
//! Propriedade: `ler_bytes` devolve `Ok` ou `Err`, dentro do tempo máximo (mais uma folga), **sem
//! derrubar o processo**. Cada caso que lê `Ok` também passa por `ler_como_cena` (conversão direta e
//! montagem da cena do importador).
//!
//! Reprova o caso se a leitura der `FalhaInterna` (panic, pego pela proteção mas que é defeito) ou
//! `TempoEsgotado` (a leitura travou). Os demais erros (arquivo inválido, limite) são o comportamento
//! esperado e só entram na contagem do resumo.
//!
//! Semente **fixa** (os mesmos casos em todo CI): `LEITOR_SKP_CASOS` muda a quantidade. O cabeçalho
//! (4 primeiros bytes) não é mexido aqui: o caso de cabeçalho ruim tem teste próprio em `invalidos.rs`.
//! Sem arquivo de regressão do proptest no repositório (`failure_persistence: None`).

mod comum;

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use comum::{gerar_chapa_texturizada, gerar_skp, listar_skp, opcoes_padrao};
use leitor_skp::{Erro, Opcoes, leituras_em_andamento, ler_bytes, ler_como_cena};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed, TestRunner};

const CASOS_PADRAO: u32 = 3000;
/// Fixtures pequenos da OpenSKP usados como bases (com `OPENSKP_FIXTURES`): no máximo estes.
const FIXTURES_COMO_BASE: usize = 30;
/// Tamanho máximo de um fixture para virar base (para a bateria seguir rápida em debug).
const TAMANHO_MAXIMO_BASE: u64 = 64 * 1024;
/// Semente da bateria. Qualquer número serve; o importante é ser sempre o mesmo.
const SEMENTE: u64 = 0x5C1F_0A7E_2026;
/// Tempo máximo de cada leitura nesta bateria (o produto usa 30 s; aqui um caso que demora é o defeito).
const TEMPO: Duration = Duration::from_secs(3);
/// Até quanto esperar as threads soltas de leituras abandonadas terminarem antes do caso seguinte.
const PRAZO_THREADS_SOLTAS: Duration = Duration::from_secs(60);

/// Um estrago no arquivo. As posições são módulo o tamanho real (o cabeçalho fica de fora).
#[derive(Debug, Clone)]
enum Estrago {
    Trocar { posicao: usize, valor: u8 },
    Zerar { posicao: usize, comprimento: usize },
    Inserir { posicao: usize, bytes: Vec<u8> },
    Cortar { posicao: usize },
}

fn estrago() -> impl Strategy<Value = Estrago> {
    prop_oneof![
        (any::<usize>(), any::<u8>())
            .prop_map(|(posicao, valor)| Estrago::Trocar { posicao, valor }),
        (any::<usize>(), 1usize..64).prop_map(|(posicao, comprimento)| Estrago::Zerar {
            posicao,
            comprimento
        }),
        (
            any::<usize>(),
            proptest::collection::vec(any::<u8>(), 1..32)
        )
            .prop_map(|(posicao, bytes)| Estrago::Inserir { posicao, bytes }),
        any::<usize>().prop_map(|posicao| Estrago::Cortar { posicao }),
    ]
}

/// Aplica os estragos a partir do byte 4 (depois do cabeçalho).
fn aplicar(base: &[u8], estragos: &[Estrago]) -> Vec<u8> {
    let mut bytes = base.to_vec();
    for estrago in estragos {
        if bytes.len() <= 4 {
            break;
        }
        let corpo = bytes.len() - 4;
        match estrago {
            Estrago::Trocar { posicao, valor } => {
                bytes[4 + posicao % corpo] = *valor;
            }
            Estrago::Zerar {
                posicao,
                comprimento,
            } => {
                let inicio = 4 + posicao % corpo;
                let fim = (inicio + comprimento).min(bytes.len());
                bytes[inicio..fim].fill(0);
            }
            Estrago::Inserir {
                posicao,
                bytes: novos,
            } => {
                let at = 4 + posicao % corpo;
                bytes.splice(at..at, novos.iter().copied());
            }
            Estrago::Cortar { posicao } => {
                let at = 4 + posicao % corpo;
                bytes.truncate(at);
            }
        }
    }
    bytes
}

/// As bases: os dois gerados pelo escritor da OpenSKP e, com `OPENSKP_FIXTURES`, até
/// `FIXTURES_COMO_BASE` fixtures pequenos que leem bem dentro do tempo (um fixture que já estoura o
/// tempo sem estrago não serve de base: cada mutação dele custaria o tempo inteiro).
fn bases_da_bateria(opcoes: &Opcoes) -> Vec<Vec<u8>> {
    let mut bases = vec![gerar_skp(), gerar_chapa_texturizada()];
    let Some(pasta) = std::env::var_os("OPENSKP_FIXTURES") else {
        return bases;
    };
    for caminho in listar_skp(std::path::Path::new(&pasta)) {
        if bases.len() >= 2 + FIXTURES_COMO_BASE {
            break;
        }
        let pequeno = std::fs::metadata(&caminho).is_ok_and(|m| m.len() <= TAMANHO_MAXIMO_BASE);
        if !pequeno {
            continue;
        }
        if let Ok(bytes) = std::fs::read(&caminho)
            && ler_bytes(bytes.clone(), opcoes).is_ok()
        {
            bases.push(bytes);
        }
    }
    bases
}

#[test]
fn arquivos_estragados_nunca_derrubam_a_leitura() {
    let casos = std::env::var("LEITOR_SKP_CASOS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(CASOS_PADRAO);
    let opcoes = Opcoes {
        tempo_maximo: TEMPO,
        ..opcoes_padrao()
    };
    let bases = bases_da_bateria(&opcoes);
    let ok = AtomicU64::new(0);
    let erros = AtomicU64::new(0);
    let cenas_ok = AtomicU64::new(0);
    let erros_cena = AtomicU64::new(0);
    let panicos = AtomicU64::new(0);
    let tempos = AtomicU64::new(0);
    let detalhes: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

    let config = Config {
        cases: casos,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(SEMENTE),
        ..Config::default()
    };
    let mut runner = TestRunner::new(config);
    let estrategia = (
        0usize..bases.len(),
        proptest::collection::vec(estrago(), 1..4),
    );
    let resultado = runner.run(&estrategia, |(indice, estragos)| {
        let bytes = aplicar(&bases[indice], &estragos);
        let inicio = Instant::now();
        let resultado = ler_bytes(bytes.clone(), &opcoes);
        let gasto = inicio.elapsed();
        prop_assert!(
            gasto < TEMPO + Duration::from_secs(2),
            "a leitura voltou depois de {gasto:?}, com tempo máximo de {TEMPO:?}"
        );
        // Espera as threads soltas de leituras que estouraram o tempo terminarem: assim os casos
        // seguintes não se acumulam.
        if matches!(resultado, Err(Erro::TempoEsgotado { .. })) {
            let prazo = Instant::now() + PRAZO_THREADS_SOLTAS;
            while leituras_em_andamento() > 0 && Instant::now() < prazo {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        // O que lê bem também vai ao importador: o GLB e a cena do importador entram na fuzz.
        let cena = match &resultado {
            Ok(_) => Some(ler_como_cena(bytes, &opcoes)),
            Err(_) => None,
        };
        match &resultado {
            Ok(_) => {
                ok.fetch_add(1, Ordering::Relaxed);
            }
            Err(Erro::FalhaInterna { detalhe }) => {
                panicos.fetch_add(1, Ordering::Relaxed);
                if let Ok(mut lista) = detalhes.lock()
                    && lista.len() < 10
                {
                    lista.push(detalhe.clone());
                }
            }
            Err(Erro::TempoEsgotado { .. }) => {
                tempos.fetch_add(1, Ordering::Relaxed);
            }
            Err(_) => {
                erros.fetch_add(1, Ordering::Relaxed);
            }
        }
        if let Some(cena) = &cena {
            match cena {
                Ok(_) => {
                    cenas_ok.fetch_add(1, Ordering::Relaxed);
                }
                Err(Erro::FalhaInterna { detalhe }) => {
                    panicos.fetch_add(1, Ordering::Relaxed);
                    if let Ok(mut lista) = detalhes.lock()
                        && lista.len() < 10
                    {
                        lista.push(format!("(cena) {detalhe}"));
                    }
                }
                Err(Erro::TempoEsgotado { .. }) => {
                    tempos.fetch_add(1, Ordering::Relaxed);
                }
                Err(_) => {
                    erros_cena.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        // A reprovação é por caso: a propriedade falha no primeiro panic ou travamento, e o proptest
        // reduz o caso antes de mostrar.
        prop_assert!(
            !matches!(resultado, Err(Erro::FalhaInterna { .. })),
            "a OpenSKP deu panic num arquivo estragado: {}",
            match &resultado {
                Err(Erro::FalhaInterna { detalhe }) => detalhe.as_str(),
                _ => "",
            }
        );
        prop_assert!(
            !matches!(resultado, Err(Erro::TempoEsgotado { .. })),
            "a leitura de um arquivo estragado travou (tempo esgotado)"
        );
        if let Some(cena) = &cena {
            prop_assert!(
                !matches!(cena, Err(Erro::FalhaInterna { .. })),
                "a conversão para o importador deu panic num arquivo estragado: {}",
                match cena {
                    Err(Erro::FalhaInterna { detalhe }) => detalhe.as_str(),
                    _ => "",
                }
            );
            prop_assert!(
                !matches!(cena, Err(Erro::TempoEsgotado { .. })),
                "a conversão de um arquivo estragado travou (tempo esgotado)"
            );
        }
        Ok(())
    });

    eprintln!(
        "estragados: {casos} casos (semente {SEMENTE:#x}): {} Ok ({} com cena do importador; {} com erro na conversão), {} erro comum, {} tempo esgotado, {} panic",
        ok.load(Ordering::Relaxed),
        cenas_ok.load(Ordering::Relaxed),
        erros_cena.load(Ordering::Relaxed),
        erros.load(Ordering::Relaxed),
        tempos.load(Ordering::Relaxed),
        panicos.load(Ordering::Relaxed),
    );
    let detalhes_panico = detalhes.into_inner().unwrap_or_default();
    for detalhe in &detalhes_panico {
        eprintln!("  panic pego: {detalhe}");
    }
    if let Err(falha) = resultado {
        panic!("propriedade falhou: {falha}");
    }
}
