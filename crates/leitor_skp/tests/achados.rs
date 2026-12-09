//! Achados da OpenSKP com arquivos reais da biblioteca (ver `docs/leitor-skp-achados.md`).
//!
//! Precisam do fixture `6107d5e68ee7_vff_doubling_chain.skp` em `OPENSKP_FIXTURES`; sem a variável,
//! avisam e passam. A versão sem fixture (uma cadeia gerada pelo escritor da OpenSKP) está em
//! `protecao.rs` e `cancelamento.rs`, e roda na bateria padrão.

mod comum;

use std::path::PathBuf;

use comum::opcoes_padrao;
use leitor_skp::{Erro, Grandeza, ler_arquivo};

/// O arquivo de 7,2 KB que a OpenSKP expande em 8.388.606 instâncias (uma cadeia de componentes que
/// dobra a cada nível).
fn arquivo_que_explode() -> Option<PathBuf> {
    let pasta = std::env::var_os("OPENSKP_FIXTURES")?;
    let caminho = PathBuf::from(pasta).join("6107d5e68ee7_vff_doubling_chain.skp");
    caminho.is_file().then_some(caminho)
}

/// Pico de memória do processo até agora (VmHWM), em kB. `None` fora do Linux.
fn pico_de_memoria_kb() -> Option<u64> {
    std::fs::read_to_string("/proc/self/status")
        .ok()?
        .lines()
        .find_map(|linha| linha.strip_prefix("VmHWM:"))
        .and_then(|valor| valor.trim().trim_end_matches("kB").trim().parse().ok())
}

/// Achado 1 (alta, corrigido): a OpenSKP montava todas as instâncias antes de a conferência de
/// `instancias_maximas` acontecer (7,5 GB de pico, 22 s, para um arquivo de 7 KB). Agora o progresso
/// da montagem confere o limite: a leitura para na primeira conferência que passa dele, com
/// [`Erro::LimiteDuranteLeitura`] e pico de memória pequeno.
#[test]
fn reproducao_explosao_de_instancias_nao_estoura_a_memoria() {
    let Some(caminho) = arquivo_que_explode() else {
        eprintln!("aviso: OPENSKP_FIXTURES não definida; reprodução pulada");
        return;
    };
    let resultado = ler_arquivo(&caminho, &opcoes_padrao());
    assert!(
        matches!(
            resultado,
            Err(Erro::LimiteDuranteLeitura {
                grandeza: Grandeza::Instancias,
                ..
            })
        ),
        "{resultado:?}"
    );
    if let Some(pico) = pico_de_memoria_kb() {
        assert!(
            pico < 1_000_000,
            "pico de memória de {} MB para um arquivo de 7 KB",
            pico / 1024
        );
    }
}
