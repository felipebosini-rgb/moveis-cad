//! `avaliar <pasta>`: para cada .3dm/.step/.stp da pasta (sem recursão), roda cada biblioteca
//! num processo filho com tempo limite e memória limitada, e grava uma linha TSV por par
//! arquivo/biblioteca. O nome do arquivo sai anonimizado (hash curto do nome).

use crate::analise::{Opcoes, bibliotecas_para, opcoes_de_args};
use crate::processo::comando_limitado;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

const CABECALHO: &str = "arquivo\tformato\tbiblioteca\tabriu\ttempo_ms\tpico_mb\tthreads\tcpu_ms\tsolidos\tconvertidos\tpct_convertido\tmotivos\tcaixa_mm\ttriangulos\tarea_mm2\tvolume_mm3\tchapas\tunidade\tup_axis\tobservacao";

/// Colunas de medição entre `abriu` e a observação (tempo ... up_axis), todas "-" nas linhas sem
/// JSON (tempo limite ou falha do filho).
const COLUNAS_DE_MEDIDA: usize = 15;

/// FNV-1a de 64 bits, em 8 dígitos hexadecimais: identificador curto e estável do nome.
pub fn hash_curto(nome: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in nome.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{:08x}", h >> 32)
}

/// Saída de um filho: JSON, tempo limite ou falha (sinal/saída sem JSON).
pub enum Desfecho {
    Json(serde_json::Value),
    TempoLimite,
    Falhou(String),
}

/// Roda `executar <biblioteca> <arquivo>` num filho limitado, com tempo limite de parede.
pub fn executar_filho(
    biblioteca: &str,
    arquivo: &Path,
    tempo_limite: Duration,
    memoria_kb: u64,
    opcoes: &Opcoes,
) -> Desfecho {
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => return Desfecho::Falhou(format!("sem caminho do executável: {e}")),
    };
    let args = vec![
        "executar".to_string(),
        biblioteca.to_string(),
        arquivo.to_string_lossy().into_owned(),
        "--teto-vertices".to_string(),
        opcoes.teto_vertices.to_string(),
    ];
    let mut comando: Command = comando_limitado(&exe, &args, memoria_kb);
    comando
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .stdin(Stdio::null());
    let mut filho = match comando.spawn() {
        Ok(f) => f,
        Err(e) => return Desfecho::Falhou(format!("não consegui iniciar o filho: {e}")),
    };
    // O stdout é lido em outra thread: se o filho escreve mais que o buffer do pipe (64 KB) antes
    // de sair, ele espera o leitor. Ler só depois de sair trava os dois até o tempo limite.
    let leitor = filho.stdout.take().map(|mut out| {
        std::thread::spawn(move || {
            use std::io::Read;
            let mut texto = String::new();
            let _ = out.read_to_string(&mut texto);
            texto
        })
    });
    let inicio = Instant::now();
    loop {
        match filho.try_wait() {
            Ok(Some(status)) => {
                let saida = leitor
                    .map(|h| h.join().unwrap_or_default())
                    .unwrap_or_default();
                let ultima = saida
                    .lines()
                    .rev()
                    .find(|l| l.trim_start().starts_with('{'));
                if let Some(v) =
                    ultima.and_then(|linha| serde_json::from_str::<serde_json::Value>(linha).ok())
                {
                    return Desfecho::Json(v);
                }
                return Desfecho::Falhou(descrever_saida(status));
            }
            Ok(None) => {
                if inicio.elapsed() > tempo_limite {
                    let _ = filho.kill();
                    let _ = filho.wait();
                    return Desfecho::TempoLimite;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Desfecho::Falhou(format!("erro ao esperar o filho: {e}")),
        }
    }
}

fn descrever_saida(status: std::process::ExitStatus) -> String {
    use std::os::unix::process::ExitStatusExt;
    if let Some(sinal) = status.signal() {
        let nome = match sinal {
            6 => " (SIGABRT: provável estouro de memória)",
            11 => " (SIGSEGV)",
            9 => " (SIGKILL)",
            _ => "",
        };
        return format!("sinal {sinal}{nome}");
    }
    format!("saída sem JSON (código {:?})", status.code())
}

fn arquivos_da_pasta(pasta: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut arquivos = Vec::new();
    for entrada in std::fs::read_dir(pasta)? {
        let caminho = entrada?.path();
        if !caminho.is_file() {
            continue;
        }
        let ext = caminho
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if !bibliotecas_para(&ext).is_empty() {
            arquivos.push(caminho);
        }
    }
    arquivos.sort();
    Ok(arquivos)
}

fn limpa(texto: &str) -> String {
    texto.replace(['\t', '\n', '\r'], " ")
}

fn linha_tsv(arquivo: &Path, biblioteca: &str, desfecho: &Desfecho, tempo_limite_s: u64) -> String {
    let nome = arquivo
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let formato = arquivo
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let anon = hash_curto(&nome);
    let base = |abriu: &str, obs: &str| {
        let vazias = vec!["-"; COLUNAS_DE_MEDIDA].join("\t");
        format!(
            "{anon}\t{formato}\t{biblioteca}\t{abriu}\t{vazias}\t{}",
            limpa(obs)
        )
    };
    match desfecho {
        Desfecho::TempoLimite => base("nao", &format!("tempo limite de {tempo_limite_s} s")),
        Desfecho::Falhou(m) => base("nao", &format!("falhou: {m}")),
        Desfecho::Json(v) => {
            let abriu = v["abriu"].as_bool().unwrap_or(false);
            let erro = v["erro"].as_str().unwrap_or("");
            let tempo = v["tempo_ms"]
                .as_f64()
                .map_or("-".into(), |t| format!("{t:.1}"));
            let pico = v["pico_kb"]
                .as_f64()
                .map_or("-".into(), |k| format!("{:.1}", k / 1024.0));
            let threads = v["threads"].as_u64().map_or("-".into(), |t| t.to_string());
            let cpu = v["cpu_ms"]
                .as_f64()
                .map_or("-".into(), |c| format!("{c:.1}"));
            let solidos = v["solidos"].as_u64();
            let conv = v["convertidos"].as_u64();
            let pct = match (solidos, conv) {
                (Some(s), Some(c)) if s > 0 => format!("{:.1}", 100.0 * c as f64 / s as f64),
                (Some(0), _) => "sem sólidos".into(),
                _ => "-".into(),
            };
            let motivos = v["motivos"]
                .as_object()
                .map(|m| {
                    m.iter()
                        .map(|(k, n)| format!("{k} x{}", n.as_u64().unwrap_or(0)))
                        .collect::<Vec<_>>()
                        .join("; ")
                })
                .unwrap_or_default();
            let caixa = v["caixa"]
                .as_array()
                .map(|c| {
                    c.iter()
                        .map(|x| format!("{:.2}", x.as_f64().unwrap_or(f64::NAN)))
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_else(|| "-".into());
            let tris = v["triangulos"]
                .as_u64()
                .map_or("-".into(), |t| t.to_string());
            let area = v["area_mm2"]
                .as_f64()
                .map_or("-".into(), |a| format!("{a:.1}"));
            let volume = v["volume_mm3"]
                .as_f64()
                .map_or("-".into(), |a| format!("{a:.1}"));
            let chapas = v["chapas"]
                .as_array()
                .map(|c| {
                    let total = v["chapas_total"].as_u64().unwrap_or(c.len() as u64);
                    let lista: Vec<String> = c
                        .iter()
                        .take(8)
                        .map(|d| {
                            let a = d.as_array().cloned().unwrap_or_default();
                            let f = |i: usize| {
                                format!(
                                    "{:.1}",
                                    a.get(i).and_then(|x| x.as_f64()).unwrap_or(f64::NAN)
                                )
                            };
                            format!("{}x{}x{}", f(0), f(1), f(2))
                        })
                        .collect();
                    format!("{} [{}]", total, lista.join(" "))
                })
                .unwrap_or_else(|| "-".into());
            let unidade = v["unidade"].as_str().unwrap_or("-");
            let up = v["up_axis"].as_str().unwrap_or("-");
            let mut obs = Vec::new();
            if !erro.is_empty() {
                obs.push(erro.to_string());
            }
            if let Some(o) = v["observacoes"].as_array() {
                obs.extend(o.iter().filter_map(|x| x.as_str().map(str::to_string)));
            }
            format!(
                "{anon}\t{formato}\t{biblioteca}\t{}\t{tempo}\t{pico}\t{threads}\t{cpu}\t{}\t{}\t{pct}\t{}\t{caixa}\t{tris}\t{area}\t{volume}\t{chapas}\t{}\t{}\t{}",
                if abriu { "sim" } else { "nao" },
                solidos.map_or("-".into(), |s| s.to_string()),
                conv.map_or("-".into(), |c| c.to_string()),
                limpa(&motivos),
                limpa(unidade),
                limpa(up),
                limpa(&obs.join(" | ")),
            )
        }
    }
}

pub fn cmd_avaliar(args: &[String]) -> ExitCode {
    let Some(pasta) = args.first() else {
        eprintln!(
            "uso: avaliar <pasta> [--tempo-limite-s N] [--memoria-mb N] [--teto-vertices N] [--saida arquivo.tsv]"
        );
        return ExitCode::from(2);
    };
    let mut tempo_limite_s: u64 = 600;
    let mut memoria_mb: u64 = 6144;
    let mut saida: Option<PathBuf> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--tempo-limite-s" => {
                tempo_limite_s = args.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(600);
                i += 2;
            }
            "--memoria-mb" => {
                memoria_mb = args.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(6144);
                i += 2;
            }
            "--teto-vertices" => i += 2,
            "--saida" => {
                saida = args.get(i + 1).map(PathBuf::from);
                i += 2;
            }
            outro => {
                eprintln!("opção desconhecida: {outro}");
                return ExitCode::from(2);
            }
        }
    }
    let opcoes = match opcoes_de_args(args) {
        Ok(opcoes) => opcoes,
        Err(erro) => {
            eprintln!("{erro}");
            return ExitCode::from(2);
        }
    };
    let arquivos = match arquivos_da_pasta(Path::new(pasta)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("não consegui listar a pasta: {e}");
            return ExitCode::FAILURE;
        }
    };
    let mut linhas = vec![CABECALHO.to_string()];
    for arquivo in &arquivos {
        let ext = arquivo
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        for biblioteca in bibliotecas_para(&ext) {
            let desfecho = executar_filho(
                biblioteca,
                arquivo,
                Duration::from_secs(tempo_limite_s),
                memoria_mb * 1024,
                &opcoes,
            );
            linhas.push(linha_tsv(arquivo, biblioteca, &desfecho, tempo_limite_s));
        }
    }
    let texto = linhas.join("\n") + "\n";
    print!("{texto}");
    if let Some(caminho) = saida {
        match std::fs::File::create(&caminho).and_then(|mut f| f.write_all(texto.as_bytes())) {
            Ok(()) => eprintln!("gravado: {}", caminho.display()),
            Err(e) => {
                eprintln!("não consegui gravar a saída: {e}");
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod testes {
    use super::*;

    fn colunas(linha: &str) -> usize {
        linha.split('\t').count()
    }

    #[test]
    fn cabecalho_e_linhas_tem_o_mesmo_numero_de_colunas() {
        let cabecalho = colunas(CABECALHO);
        let falha = linha_tsv(
            Path::new("/x/peca.step"),
            "cadmpeg-step",
            &Desfecho::Falhou("sinal 6".into()),
            600,
        );
        let limite = linha_tsv(
            Path::new("/x/peca.step"),
            "cadmpeg-step",
            &Desfecho::TempoLimite,
            600,
        );
        let json = linha_tsv(
            Path::new("/x/peca.3dm"),
            "cadmpeg-3dm",
            &Desfecho::Json(serde_json::json!({
                "abriu": true, "tempo_ms": 1.5, "pico_kb": 2048.0, "threads": 4, "cpu_ms": 9.0,
                "solidos": 3, "convertidos": 3, "motivos": {}, "observacoes": ["x"],
                "unidade": "mm", "up_axis": "Z", "triangulos": 36,
                "caixa": [0.0, 0.0, 0.0, 1.0, 1.0, 1.0], "area_mm2": 6.0, "volume_mm3": 1.0,
                "chapas": [], "chapas_total": 0,
            })),
            600,
        );
        assert_eq!(colunas(&falha), cabecalho);
        assert_eq!(colunas(&limite), cabecalho);
        assert_eq!(colunas(&json), cabecalho);
    }

    #[test]
    fn json_grava_threads_e_cpu_nas_colunas_certas() {
        let linha = linha_tsv(
            Path::new("/x/peca.3dm"),
            "cadmpeg-3dm",
            &Desfecho::Json(serde_json::json!({
                "abriu": true, "tempo_ms": 1.0, "pico_kb": 1024.0, "threads": 4, "cpu_ms": 250.0,
                "solidos": 1, "convertidos": 1, "motivos": {}, "observacoes": [],
            })),
            600,
        );
        let campos: Vec<&str> = linha.split('\t').collect();
        let cabecalho: Vec<&str> = CABECALHO.split('\t').collect();
        let posicao = |nome: &str| cabecalho.iter().position(|c| *c == nome).unwrap();
        assert_eq!(campos[posicao("threads")], "4");
        assert_eq!(campos[posicao("cpu_ms")], "250.0");
        assert_eq!(campos[posicao("solidos")], "1");
    }

    #[test]
    fn hash_curto_tem_oito_digitos_hexadecimais() {
        let h = hash_curto("peca.step");
        assert_eq!(h.len(), 8);
        assert!(h.chars().all(|c| c.is_ascii_hexdigit()));
    }
}
