//! O tempo esgotado chega até dentro da montagem de um objeto da geometria: a conta do objeto
//! recebe `cancel()` e a biblioteca para no próximo ponto de consulta (revisão do PR 85, I6).
//! Um objeto com 200 itens mapeados levaria dezenas de segundos; a leitura tem de voltar no prazo
//! e a thread tem de terminar logo depois, liberando a vaga.
//!
//! Fica num arquivo próprio: a contagem de leituras ativas é do processo, e o teste depende dela.

mod comum;

use std::time::{Duration, Instant};

use comum::mapeado;
use leitor_ifc::interno_para_testes::{leitor_real, ler_bytes_com_leitor};
use leitor_ifc::{Erro, Opcoes, leituras_em_andamento};

#[test]
fn tempo_esgotado_para_a_montagem_de_um_objeto_grande() {
    // Tetos altos: nenhum limite de memória, trabalho ou triângulos pode parar a leitura antes do tempo.
    let bytes = mapeado(200, 100);
    let opcoes = Opcoes {
        gerar_geometria: true,
        tempo_maximo: Duration::from_millis(300),
        triangulos_maximos_por_objeto: 1_000_000_000,
        bytes_maximos_malhas: u64::MAX,
        trabalho_maximo_por_objeto: u64::MAX,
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
    // A thread tem de sumir logo depois da desistência: a vaga só volta quando ela termina.
    let depois = Instant::now();
    while leituras_em_andamento() > 0 && depois.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let restam = leituras_em_andamento();
    eprintln!(
        "cancelamento na montagem: chamador esperou {esperou:?}; thread terminou {:?} depois da desistência",
        depois.elapsed()
    );
    assert_eq!(restam, 0, "a thread de leitura continuou viva");
    assert!(
        depois.elapsed() < Duration::from_secs(3),
        "a thread levou {:?} para parar depois da desistência",
        depois.elapsed()
    );
}
