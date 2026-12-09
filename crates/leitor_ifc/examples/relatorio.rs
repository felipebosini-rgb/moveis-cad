//! Relatório de modelos IFC: lê cada arquivo (`.ifc` ou `.ifczip`) pela leitura protegida e
//! imprime o relatório. Sem nomes de arquivo na saída por padrão (os arquivos podem ser de
//! clientes); `--com-nomes` mostra os nomes (só para o corpus público).
//!
//! ```text
//! cargo run -p leitor_ifc --release --example relatorio -- [--geometria] [--formato texto|json|markdown]
//!     [--com-nomes] <arquivo ou pasta>...
//! ```
//!
//! Pasta: só os arquivos dela (sem descer em subpastas, pode ser disco de rede). Pico de memória:
//! no Linux, zera o pico de `VmHWM` antes de cada leitura (`/proc/self/clear_refs`) e lê o valor
//! depois; a biblioteca não mede memória.

use std::path::PathBuf;
use std::process::ExitCode;

use leitor_ifc::{Leitura, Opcoes, ler_arquivo};

#[derive(Clone, Copy, PartialEq)]
enum Formato {
    Texto,
    Json,
    Markdown,
}

/// Pico de RSS do processo (`VmHWM`), em bytes. `None` fora do Linux.
fn pico_do_processo() -> Option<u64> {
    let texto = std::fs::read_to_string("/proc/self/status").ok()?;
    let linha = texto.lines().find(|l| l.starts_with("VmHWM:"))?;
    let kb: u64 = linha.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb * 1024)
}

/// Zera o pico de RSS (Linux 4.0 ou mais novo). Falha em silêncio fora do Linux.
fn zerar_pico() {
    let _ = std::fs::write("/proc/self/clear_refs", "5");
}

fn arquivos_de(caminho: &PathBuf) -> Vec<PathBuf> {
    if caminho.is_dir() {
        // Só a pasta indicada, sem descer em subpastas.
        let mut lista: Vec<PathBuf> = std::fs::read_dir(caminho)
            .map(|rd| {
                rd.filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|p| p.is_file())
                    .filter(|p| {
                        p.extension().and_then(|x| x.to_str()).is_some_and(|x| {
                            matches!(x.to_ascii_lowercase().as_str(), "ifc" | "ifczip" | "zip")
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        lista.sort();
        lista
    } else {
        vec![caminho.clone()]
    }
}

fn linha_markdown(n: usize, nome: &str, leitura: &Leitura, com_nomes: bool) -> String {
    let r = &leitura.relatorio;
    let identificacao = if com_nomes {
        nome.to_string()
    } else {
        format!("arquivo {n}")
    };
    let pico = r.pico_memoria.map_or("-".to_string(), |b| {
        format!("{:.0} MB", b as f64 / 1048576.0)
    });
    format!(
        "| {identificacao} | {} | {} | {} | {} | {} | {} | {} | {:.2} | {:.2} | {pico} |",
        r.esquema.nome(),
        r.entidades_total,
        r.elementos_construcao,
        r.elementos_com_malha,
        r.elementos_com_falha,
        r.triangulos_total,
        r.escala_metros,
        r.tempo_escanear.as_secs_f64(),
        r.tempo_geometria.as_secs_f64(),
    )
}

fn main() -> ExitCode {
    let mut geometria = false;
    let mut formato = Formato::Texto;
    let mut com_nomes = false;
    let mut vazios = true;
    let mut caminhos: Vec<PathBuf> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--geometria" => geometria = true,
            "--com-nomes" => com_nomes = true,
            "--sem-vazios" => vazios = false,
            "--formato" => {
                formato = match args.next().as_deref() {
                    Some("texto") => Formato::Texto,
                    Some("json") => Formato::Json,
                    Some("markdown") => Formato::Markdown,
                    outro => {
                        eprintln!("formato desconhecido: {outro:?}");
                        return ExitCode::from(2);
                    }
                }
            }
            _ => caminhos.push(PathBuf::from(arg)),
        }
    }
    if caminhos.is_empty() {
        eprintln!(
            "uso: relatorio [--geometria] [--sem-vazios] [--formato texto|json|markdown] [--com-nomes] <arquivo ou pasta>..."
        );
        return ExitCode::from(2);
    }
    let lista: Vec<PathBuf> = caminhos.iter().flat_map(arquivos_de).collect();
    let opcoes = Opcoes {
        gerar_geometria: geometria,
        aplicar_vazios: vazios,
        ..Opcoes::default()
    };
    let mut saidas_json = Vec::new();
    if formato == Formato::Markdown {
        println!(
            "| arquivo | esquema | entidades | elementos | com malha | falhas | triângulos | escala (m) | escanear (s) | geometria (s) | pico |"
        );
        println!("|---|---|---|---|---|---|---|---|---|---|---|");
    }
    let mut falhas_de_leitura = 0usize;
    for (i, caminho) in lista.iter().enumerate() {
        let n = i + 1;
        let nome = caminho
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        zerar_pico();
        let resultado = ler_arquivo(caminho, &opcoes);
        let pico = pico_do_processo();
        match resultado {
            Ok(mut leitura) => {
                leitura.relatorio.pico_memoria = pico;
                match formato {
                    Formato::Texto => {
                        let rotulo = if com_nomes {
                            nome.clone()
                        } else {
                            format!("arquivo {n}")
                        };
                        println!("== {rotulo}: ok");
                        print!("{}", leitura.relatorio.texto());
                    }
                    Formato::Markdown => {
                        println!("{}", linha_markdown(n, &nome, &leitura, com_nomes))
                    }
                    Formato::Json => {
                        let r = &leitura.relatorio;
                        saidas_json.push(serde_json::json!({
                            "arquivo": if com_nomes { nome.clone() } else { format!("arquivo {n}") },
                            "esquema": r.esquema.nome(),
                            "unidade": r.unidade_comprimento,
                            "escala_metros": r.escala_metros,
                            "tamanho_arquivo": r.tamanho_arquivo,
                            "entidades": r.entidades_total,
                            "entidades_por_tipo": r.entidades_por_tipo,
                            "elementos_construcao": r.elementos_construcao,
                            "elementos_com_malha": r.elementos_com_malha,
                            "elementos_sem_malha": r.elementos_sem_malha,
                            "elementos_com_falha": r.elementos_com_falha,
                            "falhas": r.falhas,
                            "triangulos": r.triangulos_total,
                            "profundidade_referencias": r.profundidade_referencias,
                            "ciclos": r.ciclos_referencias,
                            "tempo_escanear_s": r.tempo_escanear.as_secs_f64(),
                            "tempo_geometria_s": r.tempo_geometria.as_secs_f64(),
                            "pico_memoria_bytes": r.pico_memoria,
                            "avisos": r.avisos,
                        }));
                    }
                }
            }
            Err(erro) => {
                falhas_de_leitura += 1;
                let rotulo = if com_nomes {
                    nome.clone()
                } else {
                    format!("arquivo {n}")
                };
                match formato {
                    Formato::Texto => println!("== {rotulo}: erro, {erro}"),
                    Formato::Markdown => println!("| {rotulo} | erro: {erro} |"),
                    Formato::Json => saidas_json.push(serde_json::json!({
                        "arquivo": rotulo,
                        "erro": erro.to_string(),
                    })),
                }
            }
        }
    }
    if formato == Formato::Json {
        println!(
            "{}",
            serde_json::to_string_pretty(&saidas_json).unwrap_or_default()
        );
    }
    eprintln!(
        "{} arquivo(s), {falhas_de_leitura} com erro de leitura",
        lista.len()
    );
    ExitCode::SUCCESS
}
