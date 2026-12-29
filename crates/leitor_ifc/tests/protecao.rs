//! Proteção da leitura: panic vira `Danificado` com o texto guardado; demora vira
//! `TempoEsgotado` no prazo; o leitor real cancelado não prende quem chamou.

mod comum;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use comum::{exportar_exemplo, ifc_minimo, opcoes};
use leitor_ifc::interno_para_testes::{
    leitor_com_panic, leitor_com_panic_sem_texto, leitor_de_saida_lenta, leitor_lento, leitor_real,
    ler_bytes_com_leitor,
};
use leitor_ifc::{Erro, Opcoes};

#[test]
fn panic_na_leitura_vira_danificado_com_o_texto_guardado() {
    let erro = ler_bytes_com_leitor(
        ifc_minimo(),
        &opcoes(false),
        leitor_com_panic("falha de teste"),
    )
    .unwrap_err();
    assert!(matches!(erro, Erro::Danificado { .. }), "{erro:?}");
    let detalhe = erro.detalhe_tecnico().expect("detalhe técnico");
    assert!(detalhe.contains("falha de teste"), "{detalhe}");
    assert!(
        !erro.to_string().contains("falha de teste"),
        "a tela não recebe o texto técnico"
    );
}

#[test]
fn panic_com_carga_que_nao_e_texto_vira_danificado() {
    let erro = ler_bytes_com_leitor(ifc_minimo(), &opcoes(false), leitor_com_panic_sem_texto())
        .unwrap_err();
    assert!(matches!(erro, Erro::Danificado { .. }), "{erro:?}");
    assert!(erro.detalhe_tecnico().unwrap().contains("panic sem texto"));
}

#[test]
fn leitor_que_demora_e_cancelado_e_o_chamador_volta_no_prazo() {
    let terminou = Arc::new(AtomicBool::new(false));
    let curto = Opcoes {
        tempo_maximo: Duration::from_millis(50),
        ..opcoes(false)
    };
    let inicio = Instant::now();
    let erro = ler_bytes_com_leitor(
        ifc_minimo(),
        &curto,
        leitor_lento(Duration::from_secs(10), true, Arc::clone(&terminou)),
    )
    .unwrap_err();
    assert!(matches!(erro, Erro::TempoEsgotado { .. }), "{erro:?}");
    assert!(
        inicio.elapsed() < Duration::from_secs(2),
        "{:?}",
        inicio.elapsed()
    );
    // A thread vê o cancelamento e termina logo.
    let limite = Instant::now() + Duration::from_secs(5);
    while !terminou.load(std::sync::atomic::Ordering::SeqCst) && Instant::now() < limite {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        terminou.load(std::sync::atomic::Ordering::SeqCst),
        "a thread não viu o cancelamento"
    );
}

#[test]
fn leitura_real_cancelada_no_meio_nao_prende_o_chamador() {
    // Modelo grande o bastante para a leitura passar do limite; o chamador volta com
    // `TempoEsgotado` bem antes de a leitura inteira terminar.
    let (bytes, _, _, _) = exportar_exemplo(0);
    let mut grande = bytes.clone();
    let fim = comum::encontrar_ultimo(&grande, b"ENDSEC;").unwrap_or(grande.len());
    let mut registros = Vec::new();
    for i in 0..200_000u32 {
        registros.extend_from_slice(
            format!("#{}=IFCCARTESIANPOINT(({}.,{}.,0.));\n", 800_000 + i, i, i).as_bytes(),
        );
    }
    grande.splice(fim..fim, registros);
    let curto = Opcoes {
        tempo_maximo: Duration::from_millis(20),
        ..opcoes(true)
    };
    let inicio = Instant::now();
    let erro = ler_bytes_com_leitor(grande, &curto, leitor_real()).unwrap_err();
    assert!(matches!(erro, Erro::TempoEsgotado { .. }), "{erro:?}");
    assert!(
        inicio.elapsed() < Duration::from_secs(3),
        "{:?}",
        inicio.elapsed()
    );
}

#[test]
fn tempo_maximo_enorme_nao_derruba_a_leitura() {
    // Revisão do PR 85 (M2): `inicio + tempo_maximo` com `Duration::MAX` dava panic de estouro. O
    // prazo agora é `checked_add` (sem prazo quando não cabe), e a espera no canal também aceita.
    let opcoes = Opcoes {
        tempo_maximo: Duration::MAX,
        ..opcoes(false)
    };
    let leitura = leitor_ifc::ler_bytes(ifc_minimo(), &opcoes).expect("ler sem prazo");
    assert_eq!(leitura.relatorio.entidades_total, 2);
}

#[test]
fn a_leitura_espera_a_thread_sair() {
    let saiu = Arc::new(AtomicBool::new(false));
    let deu_erro = ler_bytes_com_leitor(
        ifc_minimo(),
        &opcoes(false),
        leitor_de_saida_lenta(Duration::from_millis(200), Arc::clone(&saiu)),
    )
    .is_err();
    assert!(deu_erro, "a leitura deveria devolver erro");
    assert!(
        saiu.load(Ordering::SeqCst),
        "a leitura devolveu antes de a thread de leitura sair"
    );
}
