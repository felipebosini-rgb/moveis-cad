//! Fuzz determinístico. Cada caso `i` é o arquivo-semente mutado por um LCG semeado em `i`:
//! o mesmo `i` dá sempre os mesmos bytes. Os casos rodam em lotes, em processos filhos com
//! memória virtual limitada. Cada caso é anunciado antes de rodar; se o filho cai ou para de
//! responder, o caso anunciado é o culpado e é classificado (aborto, sinal, tempo limite).

use crate::analise::processar;
use crate::medida::medir;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Tamanho do lote de casos por processo filho.
const LOTE_PADRAO: u64 = 2000;
/// Limite de memória virtual do filho do fuzz (2 GiB).
const MEMORIA_KB_PADRAO: u64 = 2 * 1024 * 1024;
/// Tempo sem nenhuma linha do filho para dar um caso por travado.
const TEMPO_LIMITE_CASO_S_PADRAO: u64 = 30;

/// Pasta padrão dos achados do fuzz: relativa ao diretório de trabalho, dentro do `target`
/// (ignorado pelo git). Sem caminho de máquina no código.
const ACHADOS_PADRAO: &str = "target/avaliacao-fuzz-achados";

const INTERESSANTES: &[u8] = &[
    0x00, 0x01, 0x7f, 0x80, 0xff, b'(', b')', b'\'', b';', b'#', b'$', b'*', b'.', b'=', b',',
    b'-', b'0', b'9', b'e', b'\n', b'\\', b'"', b'<', b'>', b'/',
];
const NUMEROS: &[&str] = &[
    "99999999999999999999",
    "-1.E308",
    "1E400",
    "NAN",
    "#0",
    "#99999999",
    "-0.",
    "0.0000000000000000001",
    "(",
    ")",
    "'",
    "*/",
    "\\X2\\",
    "%%%",
];

/// Gerador congruencial linear de 64 bits, semeado por caso.
struct Lcg(u64);

impl Lcg {
    fn novo(semente: u64) -> Self {
        Lcg(semente
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add(0x1234_5678_9ABC_DEF1))
    }
    fn proximo(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
    fn ate(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.proximo() % n as u64) as usize
        }
    }
}

/// Bytes do caso `i`: a semente com 1 a 6 mutações determinísticas. O tamanho é limitado a
/// 4 vezes a semente mais 4 KiB, para o caso não virar uma bomba de memória por si só.
pub fn caso(semente: &[u8], i: u64) -> Vec<u8> {
    let mut r = Lcg::novo(i);
    let mut b = semente.to_vec();
    let teto = 4 * semente.len() + 4096;
    let operacoes = 1 + r.ate(6);
    for _ in 0..operacoes {
        if b.is_empty() {
            b.push(INTERESSANTES[r.ate(INTERESSANTES.len())]);
            continue;
        }
        let n = b.len();
        match r.ate(7) {
            0 => {
                let p = r.ate(n);
                b[p] ^= 1 << r.ate(8);
            }
            1 => {
                let p = r.ate(n);
                b[p] = INTERESSANTES[r.ate(INTERESSANTES.len())];
            }
            2 => {
                let p = r.ate(n);
                let t = (1 + r.ate(64)).min(n - p);
                b.drain(p..p + t);
            }
            3 => {
                let p = r.ate(n);
                let t = (1 + r.ate(256)).min(n - p);
                let trecho = b[p..p + t].to_vec();
                let q = r.ate(n + 1);
                b.splice(q..q, trecho);
            }
            4 => {
                let p = r.ate(n + 1);
                b.insert(p, 0x20 + r.ate(95) as u8);
            }
            5 => {
                let p = r.ate(n + 1);
                let texto = NUMEROS[r.ate(NUMEROS.len())];
                b.splice(p..p, texto.bytes());
            }
            _ => {
                let p = r.ate(n);
                b.truncate(p);
            }
        }
        if b.len() > teto {
            b.truncate(teto);
        }
    }
    b
}

/// Resultado de um caso, do ponto de vista do fuzz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Categoria {
    Ok,
    Erro,
    Panico,
    TempoLimite,
    Aborto,
    Sinal,
    SaidaAnormal,
}

impl Categoria {
    fn de_texto(t: &str) -> Option<Self> {
        Some(match t {
            "ok" => Self::Ok,
            "erro" => Self::Erro,
            "panico" => Self::Panico,
            _ => return None,
        })
    }
    fn nome(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Erro => "erro",
            Self::Panico => "panico",
            Self::TempoLimite => "tempo_limite",
            Self::Aborto => "aborto_memoria",
            Self::Sinal => "sinal_outro",
            Self::SaidaAnormal => "saida_anormal",
        }
    }
}

/// Roda o caso `i` no processo atual (usado pelo filho do fuzz e pelos testes).
fn rodar_caso(biblioteca: &str, bytes: &[u8]) -> Categoria {
    match catch_unwind(AssertUnwindSafe(|| {
        let analise = processar(biblioteca, bytes, &crate::analise::Opcoes::default())?;
        let _ = medir(&analise.objetos);
        Ok::<(), String>(())
    })) {
        Ok(Ok(())) => Categoria::Ok,
        Ok(Err(_)) => Categoria::Erro,
        Err(_) => Categoria::Panico,
    }
}

/// `caso <semente> <i> <saida>`: grava os bytes do caso `i` (para reproduzir um caso isolado).
pub fn cmd_caso(args: &[String]) -> ExitCode {
    let (Some(semente), Some(i), Some(saida)) = (args.first(), args.get(1), args.get(2)) else {
        eprintln!("uso: caso <semente> <i> <saida>");
        return ExitCode::from(2);
    };
    let (Ok(i), Ok(semente)) = (i.parse::<u64>(), std::fs::read(semente)) else {
        return ExitCode::FAILURE;
    };
    match std::fs::write(saida, caso(&semente, i)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// Filho do fuzz: roda os casos `[inicio, fim)` e anuncia cada um (`I i`) e o resultado
/// (`R i categoria microssegundos`).
pub fn cmd_fuzz_lote(args: &[String]) -> ExitCode {
    let (Some(biblioteca), Some(semente), Some(inicio), Some(fim)) =
        (args.first(), args.get(1), args.get(2), args.get(3))
    else {
        eprintln!("uso interno: fuzz-lote <biblioteca> <semente> <inicio> <fim>");
        return ExitCode::from(2);
    };
    let (Ok(inicio), Ok(fim)) = (inicio.parse::<u64>(), fim.parse::<u64>()) else {
        return ExitCode::from(2);
    };
    let Ok(semente) = std::fs::read(semente) else {
        return ExitCode::from(2);
    };
    std::panic::set_hook(Box::new(|_| {}));
    let stdout = std::io::stdout();
    let mut saida = stdout.lock();
    for i in inicio..fim {
        let _ = writeln!(saida, "I {i}");
        let _ = saida.flush();
        let bytes = caso(&semente, i);
        let t = Instant::now();
        let categoria = rodar_caso(biblioteca, &bytes);
        let us = t.elapsed().as_micros();
        let _ = writeln!(saida, "R {i} {} {us}", categoria.nome());
        let _ = saida.flush();
    }
    ExitCode::SUCCESS
}

/// Contagens e tempos do fuzz.
#[derive(Default)]
struct Contagem {
    por_categoria: BTreeMap<Categoria, u64>,
    exemplos: BTreeMap<Categoria, Vec<u64>>,
    max_us: u128,
    max_caso: u64,
    acima_de_1s: u64,
    /// Casos de duração de 1 s ou mais (índice e milissegundos), até 10.
    lentos: Vec<(u64, u128)>,
}

impl Contagem {
    fn registra(&mut self, cat: Categoria, i: u64, us: u128) {
        *self.por_categoria.entry(cat).or_insert(0) += 1;
        if cat != Categoria::Ok && cat != Categoria::Erro {
            let v = self.exemplos.entry(cat).or_default();
            if v.len() < 5 {
                v.push(i);
            }
        }
        if us > self.max_us {
            self.max_us = us;
            self.max_caso = i;
        }
        if us >= 1_000_000 {
            self.acima_de_1s += 1;
            if self.lentos.len() < 10 {
                self.lentos.push((i, us / 1000));
            }
        }
    }
}

pub fn cmd_fuzz(args: &[String]) -> ExitCode {
    let (Some(arquivo), Some(n_txt)) = (args.first(), args.get(1)) else {
        eprintln!(
            "uso: fuzz <arquivo> <n> --biblioteca <nome> [--lote N] [--tempo-limite-caso-s N] [--memoria-mb N] [--achados DIR]"
        );
        return ExitCode::from(2);
    };
    let Ok(n) = n_txt.parse::<u64>() else {
        eprintln!("n inválido: {n_txt}");
        return ExitCode::from(2);
    };
    let mut biblioteca = String::from("cadmpeg-3dm");
    let mut lote = LOTE_PADRAO;
    let mut tempo_caso = TEMPO_LIMITE_CASO_S_PADRAO;
    let mut memoria_kb = MEMORIA_KB_PADRAO;
    let mut achados = PathBuf::from(ACHADOS_PADRAO);
    let mut i = 2;
    while i < args.len() {
        let v = args.get(i + 1).cloned().unwrap_or_default();
        match args[i].as_str() {
            "--biblioteca" => biblioteca = v,
            "--lote" => lote = v.parse().unwrap_or(LOTE_PADRAO),
            "--tempo-limite-caso-s" => tempo_caso = v.parse().unwrap_or(TEMPO_LIMITE_CASO_S_PADRAO),
            "--memoria-mb" => memoria_kb = v.parse::<u64>().unwrap_or(2048) * 1024,
            "--achados" => achados = PathBuf::from(v),
            outro => {
                eprintln!("opção desconhecida: {outro}");
                return ExitCode::from(2);
            }
        }
        i += 2;
    }
    // A pasta de achados é criada na entrada: se não der, falha alto, em vez de descartar os
    // achados em silêncio a cada caso.
    if let Err(e) = std::fs::create_dir_all(&achados) {
        eprintln!(
            "não consegui criar a pasta de achados {}: {e} (use --achados DIR)",
            achados.display()
        );
        return ExitCode::FAILURE;
    }
    let semente = match std::fs::read(arquivo) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("não consegui ler a semente: {e}");
            return ExitCode::FAILURE;
        }
    };
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("sem caminho do executável: {e}");
            return ExitCode::FAILURE;
        }
    };
    let inicio_total = Instant::now();
    let mut contagem = Contagem::default();
    let mut proximo: u64 = 0;
    while proximo < n {
        let fim = (proximo + lote).min(n);
        let args_filho = vec![
            "fuzz-lote".to_string(),
            biblioteca.clone(),
            arquivo.clone(),
            proximo.to_string(),
            fim.to_string(),
        ];
        let mut comando: Command = crate::processo::comando_limitado(&exe, &args_filho, memoria_kb);
        comando
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .stdin(Stdio::null());
        let mut filho = match comando.spawn() {
            Ok(f) => f,
            Err(e) => {
                eprintln!("não consegui iniciar o filho do fuzz: {e}");
                return ExitCode::FAILURE;
            }
        };
        let saida = filho.stdout.take().expect("stdout do filho");
        let (tx, rx) = mpsc::channel::<String>();
        std::thread::spawn(move || {
            for linha in BufReader::new(saida).lines().map_while(Result::ok) {
                if tx.send(linha).is_err() {
                    break;
                }
            }
        });
        // Caso anunciado e ainda sem resultado (o culpado se o filho cair).
        let mut anunciado: Option<u64> = None;
        let mut ultimo_ok: Option<u64> = None;
        let mut ultimo_tempo = Instant::now();
        let limite = Duration::from_secs(tempo_caso);
        let mut terminou_normal = false;
        loop {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(linha) => {
                    ultimo_tempo = Instant::now();
                    if let Some(t) = linha.strip_prefix("I ") {
                        anunciado = t.trim().parse().ok();
                    } else if let Some(t) = linha.strip_prefix("R ") {
                        let partes: Vec<&str> = t.split_whitespace().collect();
                        if let (Some(i), Some(cat), Some(us)) = (
                            partes.first().and_then(|x| x.parse::<u64>().ok()),
                            partes.get(1).and_then(|x| Categoria::de_texto(x)),
                            partes.get(2).and_then(|x| x.parse::<u128>().ok()),
                        ) {
                            contagem.registra(cat, i, us);
                            ultimo_ok = Some(i);
                        }
                        anunciado = None;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if ultimo_tempo.elapsed() > limite {
                        let _ = filho.kill();
                        let _ = filho.wait();
                        if let Some(i) = anunciado.take() {
                            contagem.registra(Categoria::TempoLimite, i, limite.as_micros());
                            proximo = i + 1;
                            guardar_achado(
                                &achados,
                                biblioteca.as_str(),
                                &semente,
                                i,
                                Categoria::TempoLimite,
                            );
                        } else {
                            proximo = ultimo_ok.map_or(proximo, |i| i + 1);
                        }
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    let status = filho.wait();
                    use std::os::unix::process::ExitStatusExt;
                    match status {
                        Ok(s) if s.success() => {
                            terminou_normal = true;
                        }
                        Ok(s) => {
                            let cat = if s.signal() == Some(6) {
                                Categoria::Aborto
                            } else if s.signal().is_some() {
                                Categoria::Sinal
                            } else {
                                Categoria::SaidaAnormal
                            };
                            match anunciado.take() {
                                Some(i) => {
                                    contagem.registra(cat, i, 0);
                                    guardar_achado(&achados, biblioteca.as_str(), &semente, i, cat);
                                    proximo = i + 1;
                                }
                                None => {
                                    // Caiu antes de anunciar um caso: conta o próximo como saída anormal.
                                    contagem.registra(Categoria::SaidaAnormal, proximo, 0);
                                    proximo += 1;
                                }
                            }
                        }
                        Err(_) => {
                            contagem.registra(Categoria::SaidaAnormal, proximo, 0);
                            proximo += 1;
                        }
                    }
                    break;
                }
            }
        }
        if terminou_normal {
            proximo = fim;
        }
        let feitos = proximo.min(n);
        eprintln!(
            "progresso: {feitos}/{n} casos em {:.1} s",
            inicio_total.elapsed().as_secs_f64()
        );
    }
    let total_s = inicio_total.elapsed().as_secs_f64();
    let total: u64 = contagem.por_categoria.values().sum();
    println!(
        "fuzz biblioteca={biblioteca} casos={total} tempo_s={total_s:.1} casos_por_s={:.1}",
        total as f64 / total_s.max(1e-9)
    );
    for (cat, qtd) in &contagem.por_categoria {
        println!("  {}: {qtd}", cat.nome());
    }
    println!(
        "  maior_caso_ms: {:.1} (caso {})",
        contagem.max_us as f64 / 1000.0,
        contagem.max_caso
    );
    println!("  casos_acima_de_1s: {}", contagem.acima_de_1s);
    if !contagem.lentos.is_empty() {
        println!("  lentos (caso, ms): {:?}", contagem.lentos);
    }
    for (cat, ex) in &contagem.exemplos {
        println!("  exemplos_{}: {:?}", cat.nome(), ex);
    }
    let anomalias: u64 = contagem
        .por_categoria
        .iter()
        .filter(|(c, _)| !matches!(c, Categoria::Ok | Categoria::Erro))
        .map(|(_, q)| *q)
        .sum();
    if anomalias == 0 && total == n {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

/// Grava os bytes de um caso anômalo, para reproduzir (fora do repositório).
fn guardar_achado(dir: &Path, biblioteca: &str, semente: &[u8], i: u64, cat: Categoria) {
    let pasta = dir.join(biblioteca);
    if std::fs::create_dir_all(&pasta).is_err() {
        return;
    }
    let caminho = pasta.join(format!("{}-{i}.bin", cat.nome()));
    let _ = std::fs::write(caminho, caso(semente, i));
}

#[cfg(test)]
mod testes {
    use super::*;

    /// D4: o padrão da pasta de achados não é caminho de máquina.
    #[test]
    fn pasta_de_achados_padrao_e_relativa() {
        assert!(Path::new(ACHADOS_PADRAO).is_relative(), "{ACHADOS_PADRAO}");
    }

    #[test]
    fn casos_sao_deterministicos() {
        let semente = b"ISO-10303-21; DATA; #1=CARTESIAN_POINT('',(0.,0.,0.)); ENDSEC;".to_vec();
        assert_eq!(caso(&semente, 17), caso(&semente, 17));
        assert_ne!(caso(&semente, 17), caso(&semente, 18));
    }

    #[test]
    fn casos_respeitam_o_teto() {
        let semente = vec![b'x'; 100];
        for i in 0..2000 {
            assert!(caso(&semente, i).len() <= 4 * semente.len() + 4096);
        }
    }

    #[test]
    fn hash_curto_tem_8_digitos_e_e_estavel() {
        let h = crate::avaliar::hash_curto("chapa.step");
        assert_eq!(h.len(), 8);
        assert_eq!(h, crate::avaliar::hash_curto("chapa.step"));
    }
}
