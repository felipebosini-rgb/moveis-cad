//! Processo filho que lê UM arquivo com UMA biblioteca e imprime uma linha JSON. Roda isolado
//! para que panic, estouro de memória ou travamento não derrubem o orquestrador.

use crate::analise::{opcoes_de_args, processar};
use crate::medida::medir;
use crate::processo::{cpu_ms, pico_memoria_kb, threads_do_cadmpeg};
use serde_json::{Value, json};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::ExitCode;
use std::time::Instant;

pub fn cmd_executar(args: &[String]) -> ExitCode {
    let (Some(biblioteca), Some(arquivo)) = (args.first(), args.get(1)) else {
        eprintln!("uso interno: executar <biblioteca> <arquivo> [--teto-vertices N]");
        return ExitCode::from(2);
    };
    let opcoes = match opcoes_de_args(&args[2..]) {
        Ok(opcoes) => opcoes,
        Err(erro) => {
            eprintln!("{erro}");
            return ExitCode::from(2);
        }
    };
    // O panic é capturado e reportado no JSON; o relato padrão do Rust fica calado.
    std::panic::set_hook(Box::new(|_| {}));
    let inicio = Instant::now();
    let bytes = match std::fs::read(arquivo) {
        Ok(b) => b,
        Err(e) => {
            let saida = json!({"abriu": false, "erro": format!("não consegui ler o arquivo: {e}")});
            println!("{saida}");
            return ExitCode::SUCCESS;
        }
    };
    let resultado = catch_unwind(AssertUnwindSafe(|| {
        let analise = processar(biblioteca, &bytes, &opcoes)?;
        let medida = medir(&analise.objetos);
        Ok::<_, String>((analise, medida))
    }));
    let tempo_ms = inicio.elapsed().as_secs_f64() * 1000.0;
    let pico_kb = pico_memoria_kb();
    let cpu = cpu_ms();
    let threads = threads_do_cadmpeg();
    let saida: Value = match resultado {
        Ok(Ok((analise, medida))) => {
            // A lista completa pode ser enorme (milhares de chapas): vão só as 20 primeiras e a
            // contagem, para o JSON caber no pipe e a linha continuar legível.
            let chapas: Vec<Value> = medida
                .chapas
                .iter()
                .take(20)
                .map(|c| json!([c[0], c[1], c[2]]))
                .collect();
            json!({
                "abriu": true,
                "erro": medida.erro_montagem,
                "panico": false,
                "tempo_ms": tempo_ms,
                "pico_kb": pico_kb,
                "cpu_ms": cpu,
                "threads": threads,
                "teto_vertices": opcoes.teto_vertices,
                "solidos": analise.solidos,
                "convertidos": analise.convertidos,
                "motivos": analise.motivos,
                "observacoes": analise.observacoes,
                "unidade": analise.unidade,
                "up_axis": analise.up_axis,
                "triangulos": medida.triangulos,
                "caixa": medida.caixa,
                "area_mm2": medida.area_mm2,
                "volume_mm3": medida.volume_mm3,
                "chapas": chapas,
                "chapas_total": medida.chapas.len(),
            })
        }
        Ok(Err(erro)) => json!({
            "abriu": false, "erro": erro, "panico": false,
            "tempo_ms": tempo_ms, "pico_kb": pico_kb, "cpu_ms": cpu, "threads": threads,
        }),
        Err(payload) => {
            let texto = payload
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "panic sem mensagem".to_string());
            json!({
                "abriu": false, "erro": format!("panic: {texto}"), "panico": true,
                "tempo_ms": tempo_ms, "pico_kb": pico_kb, "cpu_ms": cpu, "threads": threads,
            })
        }
    };
    println!("{saida}");
    ExitCode::SUCCESS
}
