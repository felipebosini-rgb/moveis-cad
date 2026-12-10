//! Caminho paralelo da geometria (revisão do PR 85, I7): as faces de `IfcFacetedBrep` são
//! trianguladas em paralelo (rayon) a partir de 64 faces. Não há como provocar um panic real nesse
//! caminho com as entradas que encontramos (ver `docs/leitor-ifc-etapa0.md`), e a biblioteca não
//! tem gancho para isso; então o que o teste prova é que o caminho paralelo é de fato exercitado:
//! o pool do rayon nasce na primeira triangulação paralela, e só nela. Não há dependência nova
//! para rayon nos testes, por isso a prova é pela contagem de threads do processo.
//!
//! Fica num binário próprio, com um só teste: o pool é global ao processo.

#![cfg(target_os = "linux")]

mod comum;

use std::time::{Duration, Instant};

use comum::{brep_prisma, opcoes};
use leitor_ifc::{leituras_em_andamento, ler_bytes};

/// Threads do processo, pelo `/proc/self/status`.
fn threads() -> usize {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|t| {
            t.lines()
                .find_map(|l| l.strip_prefix("Threads:")?.trim().parse().ok())
        })
        .unwrap_or(0)
}

/// Espera a thread da leitura terminar e a contagem de threads estabilizar (a thread `leitor_ifc`
/// sai logo depois de devolver a vaga).
fn assentar() -> usize {
    let limite = Instant::now() + Duration::from_secs(10);
    let mut anterior = threads();
    while Instant::now() < limite {
        std::thread::sleep(Duration::from_millis(50));
        let agora = threads();
        if agora == anterior && leituras_em_andamento() == 0 {
            return agora;
        }
        anterior = agora;
    }
    anterior
}

#[test]
fn caminho_paralelo_so_entra_a_partir_de_64_faces() {
    let antes = assentar();
    // Prisma de 61 lados: 63 faces, abaixo do limite de 64: triangulação serial.
    let serial = ler_bytes(brep_prisma(61), &opcoes(true)).expect("63 faces");
    let depois_serial = assentar();
    assert_eq!(serial.malhas.len(), 1, "{:?}", serial.relatorio.falhas);
    assert_eq!(
        depois_serial, antes,
        "com 63 faces não deveria nascer thread do pool do rayon"
    );
    // Prisma de 62 lados: 64 faces, no limite: triangulação paralela.
    let paralelo = ler_bytes(brep_prisma(62), &opcoes(true)).expect("64 faces");
    let depois_paralelo = assentar();
    assert_eq!(paralelo.malhas.len(), 1, "{:?}", paralelo.relatorio.falhas);
    assert!(
        depois_paralelo > depois_serial,
        "com 64 faces o pool do rayon deveria ter nascido ({depois_serial} -> {depois_paralelo} threads)"
    );
    eprintln!(
        "caminho paralelo: threads {antes} -> {depois_serial} (63 faces) -> {depois_paralelo} (64 faces)"
    );
}
