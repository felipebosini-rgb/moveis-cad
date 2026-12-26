//! A memória livre do computador, em bytes, para perguntar antes de ler um .skp grande.
//!
//! No Linux lê a linha `MemAvailable` de `/proc/meminfo`; no Windows, `GlobalMemoryStatusEx` (o campo
//! `ullAvailPhys` e `ullAvailPageFile`, o menor dos dois). Nos outros sistemas não há medida: [`livre`]
//! devolve `None`, e nunca se pergunta.
//! Só o Windows precisa de `unsafe`, com a mesma forma de `leitor_skp::memoria_livre`.

/// A memória livre agora, em bytes, ou `None` quando o sistema não diz.
#[cfg(target_os = "linux")]
pub fn livre() -> Option<u64> {
    livre_do_meminfo(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

/// A linha `MemAvailable:` do `/proc/meminfo`, em kB, convertida para bytes. Sem a linha, com número
/// inválido ou com valor que não cabe em `u64`, devolve `None`.
#[cfg(any(target_os = "linux", test))]
fn livre_do_meminfo(texto: &str) -> Option<u64> {
    let linha = texto.lines().find(|l| l.starts_with("MemAvailable:"))?;
    let kb: u64 = linha.split_whitespace().nth(1)?.parse().ok()?;
    kb.checked_mul(1024)
}

/// A memória livre agora, em bytes, ou `None` quando o Windows não responde.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn livre() -> Option<u64> {
    // Declarada aqui para o programa não ganhar dependência por uma chamada do próprio sistema.
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(buffer: *mut MemoriaEstado) -> i32;
    }

    /// Mesmo layout de `MEMORYSTATUSEX`: dois DWORD e depois sete DWORDLONG, nesta ordem (64 bytes).
    #[repr(C)]
    #[allow(dead_code)] // preenchida pelo sistema, pelo ponteiro
    struct MemoriaEstado {
        dw_length: u32,
        dw_memory_load: u32,
        ull_total_phys: u64,
        ull_avail_phys: u64,
        ull_total_page_file: u64,
        ull_avail_page_file: u64,
        ull_total_virtual: u64,
        ull_avail_virtual: u64,
        ull_avail_extended_virtual: u64,
    }

    let mut estado = MemoriaEstado {
        dw_length: u32::try_from(size_of::<MemoriaEstado>()).unwrap_or(0),
        dw_memory_load: 0,
        ull_total_phys: 0,
        ull_avail_phys: 0,
        ull_total_page_file: 0,
        ull_avail_page_file: 0,
        ull_total_virtual: 0,
        ull_avail_virtual: 0,
        ull_avail_extended_virtual: 0,
    };
    // SAFETY: o ponteiro aponta para `estado`, que vive até o fim da chamada, é `repr(C)` e traz o `dwLength`
    // que a própria chamada exige. A chamada só preenche a estrutura.
    let ok = unsafe { GlobalMemoryStatusEx(&raw mut estado) };
    // A alocação também falha quando acaba o limite de memória confirmada (física + paginação), mesmo com
    // memória física livre. Por isso o menor dos dois.
    (ok != 0).then_some(estado.ull_avail_phys.min(estado.ull_avail_page_file))
}

/// Nos outros sistemas não há medida: nunca se pergunta.
#[cfg(not(any(target_os = "linux", windows)))]
pub fn livre() -> Option<u64> {
    None
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn linha_do_meminfo_vira_bytes() {
        let texto = "MemTotal:       4000000 kB\nMemAvailable:    2048 kB\nBuffers:  1 kB\n";
        assert_eq!(livre_do_meminfo(texto), Some(2_097_152));
    }

    #[test]
    fn sem_a_linha_nao_ha_medida() {
        assert_eq!(livre_do_meminfo("MemTotal:       4000000 kB\n"), None);
    }

    #[test]
    fn numero_invalido_nao_ha_medida() {
        assert_eq!(livre_do_meminfo("MemAvailable:    abc kB\n"), None);
    }

    #[test]
    fn texto_vazio_nao_ha_medida() {
        assert_eq!(livre_do_meminfo(""), None);
    }

    #[cfg(any(target_os = "linux", windows))]
    #[test]
    fn neste_sistema_a_memoria_livre_e_medida() {
        assert!(livre().is_some_and(|bytes| bytes > 0));
    }
}
