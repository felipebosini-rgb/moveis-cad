//! Leituras soltas contam no contador global: com uma leitura ainda ativa (inclusive a thread que o
//! chamador abandonou por tempo esgotado), a próxima volta `Erro::Ocupado`; quando a thread termina,
//! volta a ler.
//!
//! Fica num arquivo próprio, com um único teste: o contador é do processo, e outro teste do mesmo
//! binário lendo ao mesmo tempo faria este esbarrar nele. Os demais binários de teste usam uma
//! `Opcoes` com mais vagas, para não esbarrar uns nos outros.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use leitor_rvt::interno_para_testes::{leitor_com_panic, leitor_lento, ler_bytes_com_leitor};
use leitor_rvt::{Erro, Opcoes, leituras_em_andamento, ler_arquivo, ler_bytes};

#[test]
fn leitura_solta_ocupa_a_vaga_ate_a_thread_terminar() {
    let bytes = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/dados/architectural-2024.rvt"),
    )
    .expect("ler amostra");
    let padrao = Opcoes::default();
    assert_eq!(padrao.leituras_simultaneas_maximas, 1);
    assert_eq!(leituras_em_andamento(), 0);

    // Leituras seguidas, uma depois da outra, nunca esbarram na thread anterior ainda saindo.
    for i in 0..20 {
        ler_bytes(bytes.clone(), &padrao).unwrap_or_else(|e| panic!("leitura {i}: {e}"));
    }
    assert_eq!(leituras_em_andamento(), 0);

    // Leitor lento que ignora o cancelamento: o chamador desiste, a thread fica.
    let terminou = Arc::new(AtomicBool::new(false));
    let curto = Opcoes {
        tempo_maximo: Duration::from_millis(50),
        ..Opcoes::default()
    };
    let leitor = leitor_lento(Duration::from_millis(1500), false, Arc::clone(&terminou));
    let erro = ler_bytes_com_leitor(bytes.clone(), &curto, leitor).unwrap_err();
    assert!(matches!(erro, Erro::TempoEsgotado { .. }), "{erro:?}");
    assert_eq!(leituras_em_andamento(), 1);
    assert!(!terminou.load(Ordering::SeqCst));

    // Com a vaga ocupada: Ocupado, pela memória e pelo disco.
    let erro = ler_bytes(bytes.clone(), &padrao).unwrap_err();
    assert_eq!(erro, Erro::Ocupado);
    assert!(erro.to_string().contains("ainda está terminando"), "{erro}");
    let pasta = std::env::temp_dir().join(format!("leitor_rvt_ocupado_{}", std::process::id()));
    std::fs::create_dir_all(&pasta).expect("criar pasta de teste");
    let caminho = pasta.join("projeto.rvt");
    std::fs::write(&caminho, &bytes).expect("gravar cópia de teste");
    assert_eq!(ler_arquivo(&caminho, &padrao).unwrap_err(), Erro::Ocupado);

    // O limite é do chamador: com 2 vagas, uma leitura a mais passa.
    let duas = Opcoes {
        leituras_simultaneas_maximas: 2,
        ..Opcoes::default()
    };
    ler_bytes(bytes.clone(), &duas).expect("com duas vagas, a segunda leitura passa");
    ler_arquivo(&caminho, &duas).expect("idem, pelo disco");

    // Quando a thread solta termina, a vaga volta e a leitura funciona.
    let limite = Instant::now() + Duration::from_secs(10);
    while leituras_em_andamento() > 0 && Instant::now() < limite {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(leituras_em_andamento(), 0, "a thread solta não terminou");
    assert!(terminou.load(Ordering::SeqCst));
    ler_bytes(bytes.clone(), &padrao).expect("leitura depois que a thread terminou");
    ler_arquivo(&caminho, &padrao).expect("leitura do disco depois que a thread terminou");
    let _ = std::fs::remove_dir_all(&pasta);

    // Panic na thread de leitura também devolve a vaga.
    let erro =
        ler_bytes_com_leitor(bytes, &padrao, leitor_com_panic("falha de teste")).unwrap_err();
    assert!(matches!(erro, Erro::Danificado { .. }), "{erro:?}");
    assert_eq!(leituras_em_andamento(), 0);
}
