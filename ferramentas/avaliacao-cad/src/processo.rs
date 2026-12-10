//! Apoio a processos: pico de memória (VmHWM de /proc/self/status) e o comando que limita a
//! memória virtual do filho (`ulimit -v`, via `sh`, sem dependência nova).

use std::process::Command;

/// Pico de memória residente do processo atual, em kB (VmHWM). `None` se /proc não der.
pub fn pico_memoria_kb() -> Option<u64> {
    let texto = std::fs::read_to_string("/proc/self/status").ok()?;
    texto.lines().find_map(|linha| {
        let resto = linha.strip_prefix("VmHWM:")?;
        resto.split_whitespace().next()?.parse().ok()
    })
}

/// Tempo de CPU do processo atual (usuário e sistema, todas as threads), em ms. Lê /proc/self/stat;
/// o Linux conta em ticks de 1/100 de segundo (USER_HZ), padrão das distribuições usuais.
pub fn cpu_ms() -> Option<f64> {
    cpu_ms_de_stat(&std::fs::read_to_string("/proc/self/stat").ok()?)
}

/// Os campos de utime e stime de um /proc/<pid>/stat, em ms. O nome do processo (entre
/// parênteses) pode ter espaços e parênteses: os campos contam a partir do último `)`.
pub fn cpu_ms_de_stat(texto: &str) -> Option<f64> {
    let depois = texto.rsplit_once(')')?.1;
    let campos: Vec<&str> = depois.split_whitespace().collect();
    // campos[0] é o campo 3 do stat (estado): utime é o 14 (índice 11) e stime, o 15 (índice 12).
    let utime: f64 = campos.get(11)?.parse().ok()?;
    let stime: f64 = campos.get(12)?.parse().ok()?;
    Some((utime + stime) * 10.0)
}

/// Threads de cálculo: `CADMPEG_THREADS` quando definida, senão as threads disponíveis na máquina
/// (o cadmpeg usa `available_parallelism` por padrão).
pub fn threads_do_cadmpeg() -> usize {
    std::env::var("CADMPEG_THREADS")
        .ok()
        .and_then(|valor| valor.parse().ok())
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()))
}

/// Um comando que roda `exe` com `args` sob o limite de memória virtual `memoria_kb`.
pub fn comando_limitado(exe: &std::path::Path, args: &[String], memoria_kb: u64) -> Command {
    let mut comando = Command::new("/bin/sh");
    comando
        .arg("-c")
        .arg("ulimit -v \"$1\" 2>/dev/null; shift; exec \"$@\"")
        .arg("sh")
        .arg(memoria_kb.to_string())
        .arg(exe)
        .args(args);
    comando
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cpu_ms_soma_utime_e_stime_em_ticks_de_centesimo() {
        // Campos do stat depois do nome: estado, ppid, ... utime (14) = 250, stime (15) = 50.
        let stat = "7 (avaliacao cad) S 1 1 1 1 1 1 1 1 1 1 250 50 0 0";
        assert_eq!(cpu_ms_de_stat(stat), Some(3000.0));
    }

    #[test]
    fn cpu_ms_aceita_nome_com_parenteses() {
        let stat = "7 (a (b) c) S 1 1 1 1 1 1 1 1 1 1 10 5 0 0";
        assert_eq!(cpu_ms_de_stat(stat), Some(150.0));
    }

    #[test]
    fn threads_do_cadmpeg_e_pelo_menos_uma() {
        assert!(threads_do_cadmpeg() >= 1);
    }
}
