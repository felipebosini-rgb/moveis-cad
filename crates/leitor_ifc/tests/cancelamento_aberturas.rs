//! O tempo esgotado no recorte de um elemento com o maior número de aberturas que ainda recebe os
//! vazios (256). O recorte não consulta o cancelamento: o chamador recebe `TempoEsgotado` no prazo,
//! e a vaga só volta quando o elemento termina. Aqui medimos esse atraso e exigimos que seja curto.
//!
//! Fica num arquivo próprio: a contagem de leituras ativas é do processo, e o teste depende dela.

mod comum;

use std::time::{Duration, Instant};

use comum::parede_com_aberturas;
use leitor_ifc::interno_para_testes::{leitor_real, ler_bytes_com_leitor};
use leitor_ifc::{Erro, Opcoes, leituras_em_andamento};

#[test]
fn tempo_esgotado_no_recorte_devolve_a_vaga_logo_depois_do_elemento() {
    let opcoes = Opcoes {
        gerar_geometria: true,
        tempo_maximo: Duration::from_millis(200),
        leituras_simultaneas_maximas: usize::MAX,
        ..Opcoes::default()
    };
    let inicio = Instant::now();
    let erro = ler_bytes_com_leitor(parede_com_aberturas(256), &opcoes, leitor_real()).unwrap_err();
    let esperou = inicio.elapsed();
    assert!(matches!(erro, Erro::TempoEsgotado { .. }), "{erro:?}");
    assert!(
        esperou < Duration::from_secs(2),
        "o chamador esperou {esperou:?}"
    );
    let depois = Instant::now();
    while leituras_em_andamento() > 0 && depois.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(5));
    }
    eprintln!(
        "recorte de 256 aberturas: chamador esperou {esperou:?}; vaga devolvida {:?} depois",
        depois.elapsed()
    );
    assert_eq!(
        leituras_em_andamento(),
        0,
        "a thread de leitura continuou viva"
    );
    assert!(
        depois.elapsed() < Duration::from_secs(10),
        "a vaga voltou só depois de {:?}",
        depois.elapsed()
    );
}
