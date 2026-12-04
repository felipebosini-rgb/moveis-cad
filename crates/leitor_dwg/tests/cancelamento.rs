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

#[test]
fn tempo_esgotado_para_a_thread_da_acadrust() {
    let mut doc = acadrust::CadDocument::with_version(DxfVersion::AC1032);
    for i in 0..60_000 {
        let x = f64::from(i);
        doc.add_entity(EntityType::Line(Line::from_coords(
            x, 0.0, 0.0, x, 10.0, 0.0,
        )))
        .unwrap();
    }
    let bytes = gravar_dwg(&doc).unwrap();
    println!("arquivo de teste: {} bytes, 60000 linhas", bytes.len());

    // Referência: quanto a leitura leva sem limite.
    let inicio = Instant::now();
    ler_bytes(bytes.clone(), &opcoes_de_teste()).expect("leitura sem limite");
    let normal = inicio.elapsed();
    println!("leitura sem limite: {normal:?}");
    assert_eq!(
        threads_de_leitura(),
        0,
        "a thread da leitura normal deveria ter acabado"
    );

    // Com um limite bem menor que a leitura normal.
    let opcoes = Opcoes {
        tempo_maximo: normal / 5,
        ..opcoes_de_teste()
    };
    let inicio = Instant::now();
    let erro = ler_bytes(bytes, &opcoes).unwrap_err();
    let esperou = inicio.elapsed();
    assert!(matches!(erro, Erro::TempoEsgotado { .. }), "{erro:?}");
    println!(
        "chamador esperou {esperou:?} (limite {:?})",
        opcoes.tempo_maximo
    );
    assert!(
        esperou < normal,
        "o chamador não pode esperar a leitura inteira"
    );

    // A thread precisa sumir logo depois (o cancelamento é visto no próximo lote).
    let inicio = Instant::now();
    while threads_de_leitura() > 0 && inicio.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(10));
    }
    println!(
        "thread terminou {:?} depois da desistência",
        inicio.elapsed()
    );
    assert_eq!(
        threads_de_leitura(),
        0,
        "a thread de leitura continuou viva"
    );
    assert!(
        inicio.elapsed() < normal + Duration::from_secs(1),
        "terminou, mas só depois da leitura inteira: cancelamento ineficaz"
    );
}
