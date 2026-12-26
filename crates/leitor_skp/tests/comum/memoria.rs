//! Medição de memória para os binários de medida (`tests/memoria.rs` do `leitor_skp` e
//! `tests/memoria_da_importacao.rs` do `editor`).
//!
//! Não é declarado em `comum/mod.rs`: define um `#[global_allocator]` que conta os bytes vivos e o pico
//! do processo inteiro. Só os binários de medida o incluem, com `#[path]`. O desenho é o de
//! `crates/cad2d/tests/historico_capacidade.rs`.
//!
//! Só mede: não muda nada do programa. Os números são do processo todo, por isso cada medida de arquivo
//! real roda em processo filho. `realloc` conta só a diferença: quando o sistema copia o bloco, o velho e o novo existem juntos por um instante, e o pico verdadeiro é maior.
#![allow(dead_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// Alocador que soma os bytes vivos (e guarda o pico desde o último `zerar_pico`).
struct ContaBytes;

static VIVOS: AtomicUsize = AtomicUsize::new(0);
static PICO: AtomicUsize = AtomicUsize::new(0);

fn somar(bytes: usize) {
    let vivos = VIVOS.fetch_add(bytes, Ordering::Relaxed) + bytes;
    PICO.fetch_max(vivos, Ordering::Relaxed);
}

// SAFETY: só repassa ao alocador do sistema e conta; não muda o contrato do `GlobalAlloc`.
unsafe impl GlobalAlloc for ContaBytes {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        // SAFETY: mesmo contrato do `System`.
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            somar(l.size());
        }
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        // SAFETY: mesmo contrato do `System`.
        let p = unsafe { System.alloc_zeroed(l) };
        if !p.is_null() {
            somar(l.size());
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        VIVOS.fetch_sub(l.size(), Ordering::Relaxed);
        // SAFETY: `p` veio de `alloc` com este `l`.
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, novo: usize) -> *mut u8 {
        // SAFETY: mesmo contrato do `System`.
        let q = unsafe { System.realloc(p, l, novo) };
        if !q.is_null() {
            if novo >= l.size() {
                somar(novo - l.size());
            } else {
                VIVOS.fetch_sub(l.size() - novo, Ordering::Relaxed);
            }
        }
        q
    }
}

#[global_allocator]
static ALOCADOR: ContaBytes = ContaBytes;

/// Bytes vivos agora.
pub fn vivos() -> usize {
    VIVOS.load(Ordering::Relaxed)
}

/// Maior valor de bytes vivos desde o último `zerar_pico`.
pub fn pico() -> usize {
    PICO.load(Ordering::Relaxed)
}

/// Faz o pico voltar para os bytes vivos agora.
pub fn zerar_pico() {
    PICO.store(vivos(), Ordering::Relaxed);
}

/// Memória residente do processo, em bytes: agora e o pico. `reservada` e `pico_reservada` só existem
/// no Windows: são `PrivateMemorySize64` e `PeakPagedMemorySize64` do `Get-Process`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Residente {
    pub agora: u64,
    pub pico: u64,
    pub reservada: Option<u64>,
    pub pico_reservada: Option<u64>,
}

/// Memória residente do processo, ou `None` se o sistema não der o número.
pub fn residente() -> Option<Residente> {
    if cfg!(target_os = "linux") {
        residente_linux()
    } else if cfg!(windows) {
        residente_windows()
    } else {
        None
    }
}

fn residente_linux() -> Option<Residente> {
    let texto = std::fs::read_to_string("/proc/self/status").ok()?;
    Some(Residente {
        agora: campo_kb(&texto, "VmRSS:")?,
        pico: campo_kb(&texto, "VmHWM:")?,
        reservada: None,
        pico_reservada: None,
    })
}

/// Valor de um campo `Nome: <kB> kB` do `/proc/self/status`, em bytes.
fn campo_kb(texto: &str, nome: &str) -> Option<u64> {
    let linha = texto.lines().find(|l| l.starts_with(nome))?;
    let kb: u64 = linha[nome.len()..]
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    Some(kb * 1024)
}

fn residente_windows() -> Option<Residente> {
    let pid = std::process::id();
    let comando = format!(
        "$p = Get-Process -Id {pid}; \"$($p.WorkingSet64) $($p.PeakWorkingSet64) $($p.PrivateMemorySize64) $($p.PeakPagedMemorySize64)\""
    );
    let saida = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &comando])
        .output()
        .ok()?;
    if !saida.status.success() {
        return None;
    }
    let texto = String::from_utf8(saida.stdout).ok()?;
    let mut numeros = texto.split_whitespace().map(|n| n.parse::<u64>());
    let agora = numeros.next()?.ok()?;
    let pico = numeros.next()?.ok()?;
    let reservada = numeros.next().and_then(Result::ok);
    let pico_reservada = numeros.next().and_then(Result::ok);
    Some(Residente {
        agora,
        pico,
        reservada,
        pico_reservada,
    })
}

/// Uma linha da medida: o que estava vivo e o pico no fim de uma etapa.
#[derive(Debug, Clone)]
pub struct Medida {
    pub etapa: &'static str,
    /// Bytes vivos no fim da etapa.
    pub vivos: usize,
    /// Maior valor de bytes vivos dentro da etapa.
    pub pico_da_etapa: usize,
    pub residente: Option<Residente>,
    /// Segundos desde o começo da medida, sem o tempo de ler a memória residente.
    pub segundos: f64,
}

/// O que o medidor guarda atrás de um `Mutex`: as linhas e o tempo gasto em ler a residente.
struct Dentro {
    linhas: Vec<Medida>,
    /// Tempo de ler a memória residente (no Windows, abrir o PowerShell): sai do `segundos`.
    descontado: Duration,
}

/// Guarda uma linha por etapa. Os ganchos da leitura chamam `marcar` na thread de leitura.
pub struct Medidor {
    inicio: Instant,
    dentro: Mutex<Dentro>,
}

impl Medidor {
    /// Começa a medida: zera o pico.
    pub fn novo() -> Self {
        zerar_pico();
        Self {
            inicio: Instant::now(),
            dentro: Mutex::new(Dentro {
                linhas: Vec::new(),
                descontado: Duration::ZERO,
            }),
        }
    }

    /// Anota a etapa. Lê vivos, pico e tempo desde o começo antes de qualquer outra coisa; depois lê a
    /// residente (o tempo dessa leitura não entra em `segundos`), guarda a linha e zera o pico para a
    /// etapa seguinte. O pico da etapa nunca é menor que os bytes vivos no fim dela.
    pub fn marcar(&self, etapa: &'static str) {
        let vivos_agora = vivos();
        let pico_agora = pico();
        let decorrido = self.inicio.elapsed();
        let antes_da_residente = Instant::now();
        let res = residente();
        let gasto = antes_da_residente.elapsed();
        let mut dentro = self.dentro.lock().unwrap_or_else(|p| p.into_inner());
        let segundos = decorrido.saturating_sub(dentro.descontado).as_secs_f64();
        dentro.descontado += gasto;
        dentro.linhas.push(Medida {
            etapa,
            vivos: vivos_agora,
            pico_da_etapa: pico_agora.max(vivos_agora),
            residente: res,
            segundos,
        });
        drop(dentro);
        zerar_pico();
    }

    /// As linhas, na ordem em que foram marcadas.
    pub fn linhas(self) -> Vec<Medida> {
        self.dentro
            .into_inner()
            .unwrap_or_else(|p| p.into_inner())
            .linhas
    }
}

/// Tabela em Markdown, uma linha por medida. MB = 1024², sem casas; segundos com 1 casa; o que não
/// existe (residente, reservada no Linux) sai como `-`.
pub fn tabela(rotulo: &str, linhas: &[Medida]) -> String {
    let mut s = String::from(
        "| arquivo | etapa | vivos no fim (MB) | pico na etapa (MB) | residente (MB) | pico residente (MB) | reservada (MB) | pico reservada (MB) | segundos |\n|---|---|---:|---:|---:|---:|---:|---:|---:|\n",
    );
    for l in linhas {
        let (agora, pico, reservada, pico_reservada) = match &l.residente {
            Some(r) => (Some(r.agora), Some(r.pico), r.reservada, r.pico_reservada),
            None => (None, None, None, None),
        };
        s.push_str(&format!(
            "| {rotulo} | {} | {} | {} | {} | {} | {} | {} | {:.1} |\n",
            l.etapa,
            mb(Some(l.vivos as u64)),
            mb(Some(l.pico_da_etapa as u64)),
            mb(agora),
            mb(pico),
            mb(reservada),
            mb(pico_reservada),
            l.segundos,
        ));
    }
    s
}

fn mb(bytes: Option<u64>) -> String {
    match bytes {
        Some(b) => format!("{:.0}", b as f64 / (1024.0 * 1024.0)),
        None => "-".to_string(),
    }
}
