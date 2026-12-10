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
