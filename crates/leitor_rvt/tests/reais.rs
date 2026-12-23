//! Projetos reais de Revit, lidos direto da pasta indicada em `LEITOR_RVT_REAIS`. São arquivos de
//! pessoas e de parceiros: nada deles entra no repositório, e a saída traz só números ("arquivo 1",
//! "arquivo 2"), nunca nome de arquivo.
//!
//! `#[ignore]`: só roda quando pedido, por exemplo
//! `LEITOR_RVT_REAIS=/caminho/da/pasta cargo test -p leitor_rvt --release --test reais -- --ignored --nocapture`.
//! Sem a variável, o teste avisa com `println!` que NÃO rodou (passar sem rodar não conta como prova).
//!
//! Para cada `.rvt` direto na pasta (em ordem, sem descer em subpastas):
//! - `ler_arquivo` com os limites do produto. Tem que terminar abaixo de 180 s e ficar abaixo de 2 GB
//!   de pico de memória **da leitura**: o pico é zerado em `/proc/self/clear_refs` antes, e medido antes
//!   de abrir o IFC no `leitor_ifc`. Fora do Linux o pico não é medido e o teste avisa. Imprime os
//!   sinais de `incompleto` (sem nome de arquivo); a leitura continua `Ok`;
//! - o IFC gerado passa por `leitor_ifc::ler_bytes` com `gerar_geometria: true`: imprime malhas, falhas
//!   por elemento, aberturas que o `leitor_ifc` não gerou e se bateu em limite. Se o `leitor_ifc`
//!   recusar um IFC, o motivo é impresso, e o teste só falha no fim, listando todos os problemas.
//!
//! Também aqui, `projeto_maior_com_um_segundo_esgota_e_libera_a_conta`: o maior `.rvt` da pasta com
//! tempo máximo de 1 s tem que dar `TempoEsgotado`, e a conta de leituras tem que voltar a zero em
//! menos de 180 s. Os dois testes do binário dividem a conta global de leituras, então rodam um de
//! cada vez (`EXCLUSIVO`).
//!
//! Nenhum arquivo que falhar é consertado aqui: a falha sai com o número do arquivo e o motivo.

mod comum;

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use comum::{pico_de_memoria, zerar_pico};
use leitor_ifc::Limite;
use leitor_rvt::{Erro, Opcoes, leituras_em_andamento, ler_arquivo};

const LIMITE_TEMPO: Duration = Duration::from_secs(180);
const LIMITE_MEMORIA: u64 = 2 * 1024 * 1024 * 1024;
const MB: f64 = 1024.0 * 1024.0;

/// Os dois testes deste binário não podem correr juntos: a conta de leituras da `rvt` é global.
static EXCLUSIVO: Mutex<()> = Mutex::new(());

/// Os `.rvt` direto da pasta, em ordem. Sem descer em subpastas (pode ser um disco de rede).
fn arquivos_rvt(pasta: &str) -> Vec<PathBuf> {
    let entradas = std::fs::read_dir(pasta).unwrap_or_else(|e| {
        panic!(
            "não consegui listar a pasta de LEITOR_RVT_REAIS: {:?}",
            e.kind()
        )
    });
    let mut lista: Vec<PathBuf> = entradas
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("rvt")))
        .collect();
    lista.sort();
    lista
}

/// Espera as threads soltas de leituras que deram tempo esgotado terminarem (até 5 minutos), para
/// a leitura seguinte não dar `Ocupado` por causa da anterior.
fn esperar_leituras_soltas() {
    let inicio = Instant::now();
    while leituras_em_andamento() > 0 && inicio.elapsed() < Duration::from_secs(300) {
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Texto de um erro do `leitor_ifc` para a saída: o limite estourado, quando é esse o caso.
fn motivo_do_ifc(erro: &leitor_ifc::Erro) -> String {
    match erro {
        leitor_ifc::Erro::LimiteExcedido { qual, .. } => {
            format!("bateu no limite de {}: {erro}", Limite::nome(*qual))
        }
        outro => outro.to_string(),
    }
}

#[test]
#[ignore = "lê arquivos reais; depende de LEITOR_RVT_REAIS"]
fn projetos_reais_abrem_em_menos_de_180_s_e_o_ifc_abre() {
    let _exclusivo = EXCLUSIVO.lock().unwrap_or_else(PoisonError::into_inner);
    let Ok(pasta) = std::env::var("LEITOR_RVT_REAIS") else {
        println!("LEITOR_RVT_REAIS não definida: teste de arquivos reais NÃO rodou.");
        return;
    };
    let arquivos = arquivos_rvt(&pasta);
    println!("{} arquivos .rvt na pasta", arquivos.len());
    let opcoes = Opcoes::default();
    let opcoes_ifc = leitor_ifc::Opcoes {
        gerar_geometria: true,
        ..leitor_ifc::Opcoes::default()
    };
    let mut problemas: Vec<String> = Vec::new();
    let mut ifc_recusados = 0usize;
    let mut com_sinal_incompleto = 0usize;

    for (i, caminho) in arquivos.iter().enumerate() {
        let n = i + 1;
        let medido = zerar_pico();
        let inicio = Instant::now();
        let resultado = ler_arquivo(caminho, &opcoes);
        let tempo = inicio.elapsed();
        let pico = pico_de_memoria();
        let pico_texto = match (medido, pico) {
            (true, Some(p)) => format!("{:.0} MB", p as f64 / MB),
            _ => "não medido".to_string(),
        };

        match resultado {
            Ok(leitura) => {
                let r = &leitura.relatorio;
                println!(
                    "arquivo {n}: ok, ano {}, confiança {:?}, {} elementos, {} com forma, {} níveis, {} aproximados, {} avisos, IFC {:.1} MB, {:.2} s (abrir {:.2}, converter {:.2}, escrever {:.2}), pico da leitura {pico_texto}",
                    r.ano,
                    r.confianca,
                    r.elementos,
                    r.elementos_com_forma,
                    r.niveis,
                    r.aproximados.len(),
                    r.avisos.len(),
                    leitura.ifc.len() as f64 / MB,
                    tempo.as_secs_f64(),
                    r.tempo_abrir.as_secs_f64(),
                    r.tempo_converter.as_secs_f64(),
                    r.tempo_escrever.as_secs_f64(),
                );
                println!(
                    "arquivo {n}: sinais de modelo incompleto: {}",
                    r.incompleto.len()
                );
                for sinal in &r.incompleto {
                    println!("arquivo {n}:   {sinal}");
                }
                if !r.incompleto.is_empty() {
                    com_sinal_incompleto += 1;
                }
                if tempo >= LIMITE_TEMPO {
                    problemas.push(format!("arquivo {n}: demorou {:.1} s", tempo.as_secs_f64()));
                }
                if pico.is_some_and(|p| p >= LIMITE_MEMORIA) {
                    problemas.push(format!(
                        "arquivo {n}: pico de memória da leitura acima de 2 GB"
                    ));
                }
                // O pico já foi medido acima, antes de o IFC ir para o leitor_ifc.
                let inicio_ifc = Instant::now();
                match leitor_ifc::ler_bytes(leitura.ifc, &opcoes_ifc) {
                    Ok(ifc) => {
                        let rifc = &ifc.relatorio;
                        let falhas: usize = rifc.falhas.values().sum();
                        println!(
                            "arquivo {n}: IFC no leitor_ifc ok, {} malhas, {} elementos com malha, {} sem malha, {} falhas por elemento (lista omitida: {}), limite global: não, {:.2} s",
                            ifc.malhas.len(),
                            rifc.elementos_com_malha,
                            rifc.elementos_sem_malha,
                            falhas,
                            rifc.falhas_de_elementos_omitidas,
                            inicio_ifc.elapsed().as_secs_f64(),
                        );
                        println!(
                            "arquivo {n}: aberturas que o leitor_ifc não gerou: {}",
                            rifc.aberturas_nao_geradas
                        );
                    }
                    Err(erro) => {
                        ifc_recusados += 1;
                        let motivo = motivo_do_ifc(&erro);
                        println!("arquivo {n}: o leitor_ifc recusou o IFC: {motivo}");
                        problemas.push(format!(
                            "arquivo {n}: IFC recusado pelo leitor_ifc ({motivo})"
                        ));
                    }
                }
            }
            Err(erro) => {
                // `Display` é o texto para o usuário. O detalhe técnico pode trazer nomes: não sai.
                println!(
                    "arquivo {n}: erro, {erro}, {:.2} s, pico da leitura {pico_texto}",
                    tempo.as_secs_f64()
                );
                if matches!(erro, Erro::TempoEsgotado { .. }) {
                    problemas.push(format!("arquivo {n}: passou do tempo máximo"));
                } else {
                    problemas.push(format!("arquivo {n}: não abriu ({erro})"));
                }
            }
        }
        esperar_leituras_soltas();
    }

    println!(
        "resumo: {} arquivos, {} com problema, {} IFC recusados pelo leitor_ifc, {} com sinal de modelo incompleto",
        arquivos.len(),
        problemas.len(),
        ifc_recusados,
        com_sinal_incompleto
    );
    if arquivos.is_empty() {
        problemas.push("nenhum .rvt na pasta de LEITOR_RVT_REAIS".to_string());
    }
    assert!(problemas.is_empty(), "problemas: {problemas:?}");
}

/// O maior `.rvt` da pasta com tempo máximo de 1 s: tem que dar `TempoEsgotado`, e a conta de
/// leituras (com a thread solta, se houver) tem que voltar a zero em menos de 180 s.
#[test]
#[ignore = "lê arquivos reais; depende de LEITOR_RVT_REAIS"]
fn projeto_maior_com_um_segundo_esgota_e_libera_a_conta() {
    let _exclusivo = EXCLUSIVO.lock().unwrap_or_else(PoisonError::into_inner);
    let Ok(pasta) = std::env::var("LEITOR_RVT_REAIS") else {
        println!("LEITOR_RVT_REAIS não definida: teste de tempo esgotado NÃO rodou.");
        return;
    };
    let arquivos = arquivos_rvt(&pasta);
    let Some(caminho) = arquivos
        .iter()
        .max_by_key(|p| std::fs::metadata(p).map_or(0, |m| m.len()))
    else {
        panic!("nenhum .rvt direto na pasta de LEITOR_RVT_REAIS");
    };
    let opcoes = Opcoes {
        tempo_maximo: Duration::from_secs(1),
        ..Opcoes::default()
    };
    let inicio = Instant::now();
    let resultado = ler_arquivo(caminho, &opcoes);
    let retornou = inicio.elapsed();
    let texto = match &resultado {
        Ok(_) => "a leitura terminou dentro de 1 s".to_string(),
        Err(erro) => erro.to_string(),
    };
    let esgotou = matches!(resultado, Err(Erro::TempoEsgotado { .. }));
    drop(resultado);
    println!(
        "arquivo maior: {texto}, devolveu em {:.2} s",
        retornou.as_secs_f64()
    );

    while leituras_em_andamento() > 0 && inicio.elapsed() < LIMITE_TEMPO {
        std::thread::sleep(Duration::from_millis(50));
    }
    let soltas = leituras_em_andamento();
    println!(
        "conta de leituras: {soltas} ativa(s); voltou a zero em {:.2} s desde o começo",
        inicio.elapsed().as_secs_f64()
    );
    assert!(esgotou, "o maior arquivo tinha que passar de 1 s: {texto}");
    assert_eq!(
        soltas, 0,
        "a conta de leituras não voltou a zero em 180 s depois do tempo esgotado"
    );
}
