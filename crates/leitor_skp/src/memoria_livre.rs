//! Devolve ao sistema a memória livre que o alocador guardou depois de ler um .skp.
//!
//! Depois de uma leitura grande, o programa já soltou o que usou, mas o alocador (a parte que dá e
//! recebe blocos de memória) guarda os blocos livres para reaproveitar. O gerenciador de tarefas
//! continua mostrando muita memória para o programa, mesmo quando ele usa bem menos. Aqui pedimos ao
//! alocador que devolva esses blocos. É só economia: se o pedido não der certo, o resultado da
//! leitura não muda.
//!
//! No Linux com a biblioteca GNU chamamos `malloc_trim`; no Windows, `HeapSetInformation`, que alcança
//! todos os heaps do processo, e `HeapCompact` do heap do processo. Nos outros sistemas não faz nada.
//! Em geral, arquivo pequeno não junta memória que valha o pedido, então abaixo de [`MINIMO`] nem chamamos.

/// Em geral, arquivo menor que isto não junta memória que valha o pedido.
const MINIMO: u64 = 1024 * 1024;

/// Pede ao sistema a memória livre do alocador. Não faz nada se o arquivo for menor que [`MINIMO`].
/// Nunca falha nem dá panic: o retorno das chamadas é ignorado, porque é só economia.
pub(crate) fn devolver(tamanho_do_arquivo: u64) {
    if tamanho_do_arquivo < MINIMO {
        return;
    }
    sistema::devolver();
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[allow(unsafe_code)]
mod sistema {
    // SAFETY: declara a função `malloc_trim` da biblioteca C do sistema, que o programa já liga.
    unsafe extern "C" {
        fn malloc_trim(folga: usize) -> i32;
    }

    pub(super) fn devolver() {
        // SAFETY: `malloc_trim(0)` só devolve ao sistema os blocos livres do alocador. Não recebe nem
        // devolve ponteiro e não depende de nenhum estado nosso. O retorno (1 se soltou algo) é ignorado.
        let _ = unsafe { malloc_trim(0) };
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod sistema {
    use std::ffi::c_void;
    use std::ptr::null_mut;

    // Declaradas aqui para o leitor não ganhar dependência por três chamadas do próprio sistema.
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetProcessHeap() -> *mut c_void;
        fn HeapSetInformation(
            heap: *mut c_void,
            classe: i32,
            dados: *const c_void,
            tamanho: usize,
        ) -> i32;
        fn HeapCompact(heap: *mut c_void, opcoes: u32) -> usize;
    }

    /// `HeapOptimizeResources`, em `HEAP_INFORMATION_CLASS`.
    const HEAP_OPTIMIZE_RESOURCES: i32 = 3;

    /// Mesmo layout de `HEAP_OPTIMIZE_RESOURCES_INFORMATION` (dois DWORD: versão e opções). Fica aqui
    /// para não ligar a feature `Win32_System_SystemServices` só por causa de duas palavras.
    #[repr(C)]
    #[allow(dead_code)] // lida pelo sistema, pelo ponteiro
    struct InformacaoDeRecursos {
        versao: u32,
        opcoes: u32,
    }

    pub(super) fn devolver() {
        // SAFETY: `GetProcessHeap` não recebe argumento e devolve o heap padrão do processo, ou nulo.
        let heap = unsafe { GetProcessHeap() };
        if heap.is_null() {
            return;
        }
        // Versão 1 é `HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION`; opções 0.
        let info = InformacaoDeRecursos {
            versao: 1,
            opcoes: 0,
        };
        // SAFETY: o ponteiro aponta para `info`, que vive até o fim desta chamada, é `repr(C)` e o tamanho
        // passado é o dele. O heap nulo é o que a documentação da Microsoft manda para esta classe de
        // informação. O retorno é ignorado.
        let _ = unsafe {
            HeapSetInformation(
                null_mut(),
                HEAP_OPTIMIZE_RESOURCES,
                (&info as *const InformacaoDeRecursos).cast(),
                size_of::<InformacaoDeRecursos>(),
            )
        };
        // SAFETY: `heap` é o heap do processo e não é nulo (conferido acima). `HeapCompact` só reorganiza
        // os blocos livres. O retorno (tamanho do maior bloco livre) é ignorado.
        let _ = unsafe { HeapCompact(heap, 0) };
    }
}

#[cfg(not(any(all(target_os = "linux", target_env = "gnu"), windows)))]
mod sistema {
    pub(super) fn devolver() {}
}

#[cfg(test)]
mod testes {
    use super::*;

    const UM_MEGA: usize = 1024 * 1024;

    #[test]
    fn zero_e_o_minimo_voltam_sem_panic_e_em_seguida() {
        devolver(0);
        devolver(MINIMO);
        devolver(MINIMO);
    }

    #[test]
    fn dado_vivo_continua_igual_depois_de_devolver() {
        let esperado: Vec<u8> = (0..UM_MEGA).map(|i| (i % 251) as u8).collect();
        let vivo: Vec<u8> = (0..UM_MEGA).map(|i| (i % 251) as u8).collect();
        devolver(MINIMO);
        assert_eq!(vivo, esperado);
    }
}
