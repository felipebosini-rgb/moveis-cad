//! Arquivo grande sintético (ignorado por padrão, não vai para o repositório): um modelo de
//! ~200 MB feito repetindo a seção DATA do nosso exportador (com os `#n` deslocados). Mede tempo
//! e pico de memória (VmHWM) sem geometria e com geometria. Meta do plano: menos de 60 s e menos
//! de 2 GB; aqui é a referência do contêiner (4 vCPU); a medida oficial é com arquivo real.

mod comum;

use std::time::Instant;

use comum::{exportar_exemplo, repetir_dados};
use leitor_ifc::{Opcoes, ler_arquivo};

/// Tamanho-alvo do arquivo sintético: 200 MB.
const ALVO: usize = 200 * 1024 * 1024;

/// Zera o pico de RSS (Linux): a próxima leitura de `VmHWM` mede só o que vier depois.
fn zerar_pico() {
    let _ = std::fs::write("/proc/self/clear_refs", "5");
}

fn vm_hwm_mb() -> Option<f64> {
    let texto = std::fs::read_to_string("/proc/self/status").ok()?;
    let linha = texto.lines().find(|l| l.starts_with("VmHWM:"))?;
    let kb: f64 = linha.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024.0)
}

#[test]
#[ignore = "arquivo de ~200 MB sintético: rodar com --release --ignored --nocapture"]
fn arquivo_grande_sintetico_tempo_e_memoria() {
    let (modelo, _, _, _) = exportar_exemplo(0);
    let copias = (ALVO / modelo.len()).max(1);
    let grande = repetir_dados(&modelo, copias);
    // Grava numa pasta temporária (fora do repositório) e lê pelo caminho de arquivo, como o programa.
    let caminho =
        std::env::temp_dir().join(format!("leitor_ifc_grande_{}.ifc", std::process::id()));
    std::fs::write(&caminho, &grande).expect("gravar o arquivo sintético");
    println!(
        "arquivo sintético: {:.1} MB ({} cópias do exemplo)",
        grande.len() as f64 / 1048576.0,
        copias
    );
    drop(grande);
    // Três modos: sem geometria; com geometria sem vazios; com geometria e vazios (o padrão).
    for (nome, geometria, vazios) in [
        ("sem geometria", false, true),
        ("geometria sem vazios", true, false),
        ("geometria com vazios", true, true),
    ] {
        let opcoes = Opcoes {
            gerar_geometria: geometria,
            aplicar_vazios: vazios,
            entidades_maximas: 50_000_000,
            tempo_maximo: std::time::Duration::from_secs(600),
            ..Opcoes::default()
        };
        zerar_pico();
        let inicio = Instant::now();
        let leitura = ler_arquivo(&caminho, &opcoes).unwrap_or_else(|e| panic!("{e}"));
        let tempo = inicio.elapsed();
        let r = &leitura.relatorio;
        let pico = vm_hwm_mb();
        println!(
            "{nome}: {:.1} s; entidades {}; elementos {} (com malha {}, falhas {}); triângulos {}; bytes das malhas {:.0} MB; escanear {:.1} s; geometria {:.1} s; pico VmHWM {:.0} MB; memória estimada {:.0} MB",
            tempo.as_secs_f64(),
            r.entidades_total,
            r.elementos_construcao,
            r.elementos_com_malha,
            r.elementos_com_falha,
            r.triangulos_total,
            r.bytes_malhas as f64 / 1048576.0,
            r.tempo_escanear.as_secs_f64(),
            r.tempo_geometria.as_secs_f64(),
            pico.unwrap_or(f64::NAN),
            r.memoria_estimada as f64 / 1048576.0,
        );
        // Conferências mínimas (o modelo é a cópia do exemplo: nada pode sumir nem falhar).
        assert!(
            r.entidades_total > 1_000_000,
            "entidades {}",
            r.entidades_total
        );
        assert!(r.elementos_construcao > 0, "sem elementos");
        assert_eq!(r.elementos_com_falha, 0, "{:?}", r.falhas);
        if geometria {
            assert!(
                r.elementos_com_malha > 0 && r.triangulos_total > 0,
                "sem malhas"
            );
        }
        // As metas do plano (medidas aqui; a medida oficial é no notebook com arquivo real).
        assert!(
            tempo < std::time::Duration::from_secs(60),
            "{nome}: {:.1} s, meta de 60 s",
            tempo.as_secs_f64()
        );
        if let Some(pico) = pico {
            assert!(pico < 2048.0, "{nome}: pico de {pico:.0} MB, meta de 2 GB");
        }
    }
    let _ = std::fs::remove_file(&caminho);
}
