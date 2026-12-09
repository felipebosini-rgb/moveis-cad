//! O tempo esgotado cancela a leitura de verdade, com o leitor real (só no Linux, onde dá para
//! listar as threads pelo nome). Fica num arquivo próprio, com um único teste.

#![cfg(target_os = "linux")]

mod comum;

use std::time::{Duration, Instant};

use comum::{exportar_exemplo, repetir_dados};
use leitor_ifc::interno_para_testes::{leitor_real, ler_bytes_com_leitor};
use leitor_ifc::{Erro, Opcoes};

fn threads_da_leitura() -> usize {
    std::fs::read_dir("/proc/self/task")
        .unwrap()
        .filter_map(Result::ok)
        .filter(|t| {
            std::fs::read_to_string(t.path().join("comm"))
                .is_ok_and(|nome| nome.trim() == "leitor_ifc")
        })
        .count()
}

#[test]
fn tempo_esgotado_para_a_thread_da_biblioteca() {
    let (modelo, _, _, _) = exportar_exemplo(0);
    let bytes = repetir_dados(&modelo, 300);
    let opcoes = Opcoes {
        tempo_maximo: Duration::from_millis(30),
        gerar_geometria: true,
        leituras_simultaneas_maximas: usize::MAX,
        ..Opcoes::default()
    };
    let inicio = Instant::now();
    let erro = ler_bytes_com_leitor(bytes, &opcoes, leitor_real()).unwrap_err();
    let esperou = inicio.elapsed();
    assert!(matches!(erro, Erro::TempoEsgotado { .. }), "{erro:?}");
    assert!(
        esperou < Duration::from_secs(2),
        "o chamador esperou {esperou:?}"
    );
    // A thread precisa sumir logo depois da desistência (o cancelamento é visto entre etapas).
    let depois = Instant::now();
    while threads_da_leitura() > 0 && depois.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(2));
    }
    let restam = threads_da_leitura();
    eprintln!(
        "cancelamento: chamador esperou {esperou:?}; thread terminou {:?} depois da desistência",
        depois.elapsed()
    );
    assert_eq!(restam, 0, "a thread de leitura continuou viva");
}
