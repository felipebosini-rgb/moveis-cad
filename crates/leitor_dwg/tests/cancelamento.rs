//! O tempo esgotado cancela a leitura de verdade, com a `acadrust` real (só no Linux, onde
//! dá para listar as threads do processo pelo nome).
//!
//! Fica num arquivo próprio, com um único teste, para nenhuma outra leitura do mesmo processo
//! contar threads de leitura vivas.

#![cfg(target_os = "linux")]

mod comum;

use std::time::{Duration, Instant};

use acadrust::entities::{EntityType, Line};
use acadrust::types::DxfVersion;
use comum::{gravar_dwg, opcoes_de_teste};
use leitor_dwg::{Erro, Opcoes, ler_bytes};

fn threads_de_leitura() -> usize {
    std::fs::read_dir("/proc/self/task")
        .unwrap()
        .filter_map(Result::ok)
        .filter(|t| {
            std::fs::read_to_string(t.path().join("comm"))
                .is_ok_and(|nome| nome.trim() == "leitor_dwg")
        })
        .count()
}

/// Espera (com prazo) as threads de leitura acabarem; devolve quanto levou e quantas sobraram.
/// Consulta a cada 1 ms: o intervalo da consulta entra no tempo medido.
fn esperar_threads(prazo: Duration) -> (Duration, usize) {
    let inicio = Instant::now();
    while threads_de_leitura() > 0 && inicio.elapsed() < prazo {
        std::thread::sleep(Duration::from_millis(1));
    }
    (inicio.elapsed(), threads_de_leitura())
}

#[test]
fn tempo_esgotado_para_a_thread_da_acadrust() {
    // Desenho grande o bastante para a leitura levar centenas de milissegundos: assim a
    // diferença entre "a thread parou cedo" (cancelamento) e "a thread foi até o fim" (sem
    // cancelamento) é muito maior que o ruído da máquina.
    let mut doc = acadrust::CadDocument::with_version(DxfVersion::AC1032);
    for i in 0..150_000 {
        let x = f64::from(i);
        doc.add_entity(EntityType::Line(Line::from_coords(
            x, 0.0, 0.0, x, 10.0, 0.0,
        )))
        .unwrap();
    }
    let bytes = gravar_dwg(&doc).unwrap();
    println!("arquivo de teste: {} bytes, 150000 linhas", bytes.len());

    // Referência: quanto a leitura leva sem limite.
    let inicio = Instant::now();
    ler_bytes(bytes.clone(), &opcoes_de_teste()).expect("leitura sem limite");
    let normal = inicio.elapsed();
    println!("leitura sem limite: {normal:?}");
    let (_, sobraram) = esperar_threads(Duration::from_secs(5));
    assert_eq!(
        sobraram, 0,
        "a thread da leitura normal deveria ter acabado"
    );

    // Com um limite bem menor que a leitura normal.
    let limite = normal / 5;
    let opcoes = Opcoes {
        tempo_maximo: limite,
        ..opcoes_de_teste()
    };
    let inicio = Instant::now();
    let erro = ler_bytes(bytes, &opcoes).unwrap_err();
    let esperou = inicio.elapsed();
    assert!(matches!(erro, Erro::TempoEsgotado { .. }), "{erro:?}");
    println!("chamador esperou {esperou:?} (limite {limite:?})");
    assert!(
        esperou < normal,
        "o chamador não pode esperar a leitura inteira"
    );

    // A thread precisa sumir logo depois da desistência. Sem cancelamento, ela ainda teria
    // `normal - limite` (80% da leitura) pela frente; com cancelamento, só o tempo até o
    // próximo lote (alguns milissegundos). A metade desse resto separa bem os dois casos.
    let (depois, sobraram) = esperar_threads(Duration::from_secs(20));
    println!(
        "thread terminou {depois:?} depois da desistência (sem cancelamento seriam ~{:?})",
        normal - limite
    );
    assert_eq!(sobraram, 0, "a thread de leitura continuou viva");
    assert!(
        depois < (normal - limite) / 2,
        "terminou só {depois:?} depois da desistência, perto do que levaria sem cancelamento ({:?}): cancelamento ineficaz",
        normal - limite
    );
}
