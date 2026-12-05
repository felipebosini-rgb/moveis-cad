//! Arquivos estragados a partir de DWG gerados: bytes trocados, arquivo cortado, bytes
//! inseridos e campos de 32 bits trocados por valores absurdos.
//!
//! Propriedade: `ler_bytes` devolve `Ok` ou `Err` e volta até um pouco depois do tempo
//! máximo que recebeu, **sem derrubar o processo**. Na prática ela só reprova se o processo cair
//! (panic fora da leitura, abort) ou se o leitor não devolver nada: devolver depois do limite
//! é garantido por construção (`recv_timeout`), e a conferência existe para pegar um defeito
//! nessa garantia. Panics que o leitor pegou são contados. O resumo de cada versão vai para
//! `eprintln!`: num teste que passa só aparece com `-- --nocapture`.
//!
//! Casos por versão: 3000 por padrão (uma leitura leva poucos milissegundos em debug; o arquivo
//! base tem mais de 2000 entidades). A variável de ambiente `LEITOR_DWG_CASOS` muda a
//! quantidade (ex.: 20000).
//!
//! Semente: **fixa por padrão**, para o CI testar sempre os mesmos casos (um caso que falha
//! uma vez falha sempre, e a falha é reproduzível). `LEITOR_DWG_SEMENTE=aleatoria` sorteia uma
//! semente (impressa no resumo e na mensagem de falha); `LEITOR_DWG_SEMENTE=<número>` repete
//! uma semente. Cada versão usa a semente combinada com o próprio código.
//!
//! Tempo por arquivo: 15 s por padrão (`LEITOR_DWG_TEMPO`, em segundos; use 30 para a regra do
//! produto). O caso mais lento da semente padrão (achado 1) leva 3,3 s aqui, com a `acadrust` em opt-level 2: fica com folga para um
//! executor do CI 3 a 4 vezes mais lento, e uma leitura realmente presa ainda é pega. Leitura
//! que passa disso volta como `TempoEsgotado`: é contada e mostrada, mas não reprova o teste. A
//! causa conhecida de lentidão tem teste próprio em `achados.rs`. Depois de um `TempoEsgotado`, a
//! thread da `acadrust` segue viva (e segurando memória, até ~1,8 GB no achado 1): o caso seguinte
//! só começa quando `leituras_em_andamento()` volta a zero, para as threads soltas não se
//! acumularem. Depois de 10 tempos esgotados numa versão, os casos restantes dela são dispensados
//! (e isso aparece no resumo).

mod comum;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Once, PoisonError, RwLock};
use std::time::{Duration, Instant};

use acadrust::types::DxfVersion;
use comum::{documento_grande, documento_r12, gravar_dwg, opcoes_de_teste};
use leitor_dwg::{Erro, Opcoes, leituras_em_andamento, ler_bytes};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;

const CASOS_PADRAO: u32 = 3000;
const MAX_TEMPOS_ESGOTADOS: u64 = 10;
/// Semente padrão (qualquer número: o importante é ser sempre o mesmo).
const SEMENTE_PADRAO: u64 = 0x1EA7_D0C5_2018;
/// Quanto esperar as threads soltas de leituras abandonadas terminarem.
const PRAZO_THREADS_SOLTAS: Duration = Duration::from_secs(120);

/// Os testes deste binário rodam em paralelo e o contador de leituras é do processo. Cada leitura
/// segura a porta como leitora; quem precisa esperar as threads soltas acabarem a segura como
/// escritora (isso segura as leituras novas dos outros testes e deixa as em andamento acabarem), e
/// só então olha o contador.
static PORTA: RwLock<()> = RwLock::new(());

/// Espera `leituras_em_andamento()` chegar a zero (com prazo). `Err` com o motivo se não chegar.
fn esperar_threads_soltas() -> Result<Duration, String> {
    let _sozinho = PORTA.write().unwrap_or_else(PoisonError::into_inner);
    let inicio = Instant::now();
    while leituras_em_andamento() > 0 {
        if inicio.elapsed() > PRAZO_THREADS_SOLTAS {
            return Err(format!(
                "{} leitura(s) ainda ativa(s) {:?} depois de um tempo esgotado",
                leituras_em_andamento(),
                inicio.elapsed()
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(inicio.elapsed())
}

/// Semente da versão: a do ambiente (ou a padrão) combinada com o código da versão.
fn semente(codigo: &str) -> u64 {
    static BASE: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    let base = *BASE.get_or_init(|| match std::env::var("LEITOR_DWG_SEMENTE") {
        Ok(v) if v.trim().eq_ignore_ascii_case("aleatoria") => std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(SEMENTE_PADRAO, |d| d.as_nanos() as u64),
        Ok(v) => v.trim().parse().unwrap_or(SEMENTE_PADRAO),
        Err(_) => SEMENTE_PADRAO,
    });
    codigo.bytes().fold(base, |acc, b| {
        acc.rotate_left(7) ^ u64::from(b).wrapping_mul(0x9E37_79B9)
    })
}

fn limite_por_arquivo() -> Duration {
    let segundos = std::env::var("LEITOR_DWG_TEMPO")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(15);
    Duration::from_secs(segundos.max(1))
}

fn casos() -> u32 {
    std::env::var("LEITOR_DWG_CASOS")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(CASOS_PADRAO)
}

/// Contadores de uma versão.
#[derive(Default)]
struct Contagem {
    total: AtomicU64,
    ok: AtomicU64,
    ok_com_erros_recuperados: AtomicU64,
    erro: AtomicU64,
    /// Panic pego pelo nosso `catch_unwind` (a thread de leitura).
    panic_pego_aqui: AtomicU64,
    /// Panic pego dentro da `acadrust` (ela devolve como erro "DWG reader failed").
    panic_pego_na_acadrust: AtomicU64,
    tempo_esgotado: AtomicU64,
    dispensados: AtomicU64,
    maior_tempo_us: AtomicU64,
}

impl Contagem {
    fn registrar(&self, resultado: &Result<leitor_dwg::Leitura, Erro>, tempo: Duration) {
        self.total.fetch_add(1, Ordering::Relaxed);
        self.maior_tempo_us
            .fetch_max(tempo.as_micros() as u64, Ordering::Relaxed);
        match resultado {
            Ok(l) => {
                self.ok.fetch_add(1, Ordering::Relaxed);
                if l.relatorio.erros_recuperados > 0 {
                    self.ok_com_erros_recuperados
                        .fetch_add(1, Ordering::Relaxed);
                }
            }
            Err(e) => {
                self.erro.fetch_add(1, Ordering::Relaxed);
                match e {
                    Erro::TempoEsgotado { .. } => {
                        self.tempo_esgotado.fetch_add(1, Ordering::Relaxed);
                    }
                    Erro::Danificado { detalhe } if detalhe.starts_with("panic na leitura") => {
                        self.panic_pego_aqui.fetch_add(1, Ordering::Relaxed);
                    }
                    Erro::Danificado { detalhe } if detalhe.contains("DWG reader failed") => {
                        self.panic_pego_na_acadrust.fetch_add(1, Ordering::Relaxed);
                    }
                    _ => {}
                }
            }
        }
    }

    fn resumo(&self, nome: &str, semente: u64) {
        let g = |c: &AtomicU64| c.load(Ordering::Relaxed);
        eprintln!(
            "estragados {nome} (semente {semente}): casos {} | Ok {} (com erros recuperados {}) | Err {} (panic pego aqui {}, panic pego na acadrust {}, tempo esgotado {}) | dispensados {} | maior tempo {:.2} s",
            g(&self.total),
            g(&self.ok),
            g(&self.ok_com_erros_recuperados),
            g(&self.erro),
            g(&self.panic_pego_aqui),
            g(&self.panic_pego_na_acadrust),
            g(&self.tempo_esgotado),
            g(&self.dispensados),
            g(&self.maior_tempo_us) as f64 / 1e6,
        );
    }
}

/// Os panics das threads de leitura são esperados aqui (e contados): o hook deixa de imprimi-los
/// para a saída ficar legível. Qualquer outra thread continua com o hook de sempre.
fn silenciar_panics_da_leitura() {
    static UMA_VEZ: Once = Once::new();
    UMA_VEZ.call_once(|| {
        let anterior = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if std::thread::current().name() != Some("leitor_dwg") {
                anterior(info);
            }
        }));
    });
}

#[derive(Debug, Clone)]
enum Mutacao {
    Trocar(Vec<(usize, u8)>),
    Cortar(usize),
    Inserir(Vec<(usize, Vec<u8>)>),
    CamposU32(Vec<(usize, u32)>),
}

fn aplicar(base: &[u8], mutacao: &Mutacao) -> Vec<u8> {
    let mut b = base.to_vec();
    match mutacao {
        Mutacao::Trocar(trocas) => {
            for &(pos, valor) in trocas {
                if let Some(x) = b.get_mut(pos) {
                    *x = valor;
                }
            }
        }
        Mutacao::Cortar(tam) => b.truncate(*tam),
        Mutacao::Inserir(insercoes) => {
            for (pos, bytes) in insercoes {
                let pos = (*pos).min(b.len());
                b.splice(pos..pos, bytes.iter().copied());
            }
        }
        Mutacao::CamposU32(campos) => {
            for &(pos, valor) in campos {
                if pos + 4 <= b.len() {
                    b[pos..pos + 4].copy_from_slice(&valor.to_le_bytes());
                }
            }
        }
    }
    b
}

/// Posição: metade das vezes no começo do arquivo (cabeçalho e mapas, onde moram os tamanhos),
/// metade em qualquer lugar.
fn posicao(tam: usize) -> impl Strategy<Value = usize> {
    prop_oneof![0..tam.min(0x600), 0..tam]
}

fn mutacao(tam: usize) -> impl Strategy<Value = Mutacao> {
    prop_oneof![
        prop::collection::vec((posicao(tam), any::<u8>()), 1..=24).prop_map(Mutacao::Trocar),
        (0..=tam).prop_map(Mutacao::Cortar),
        prop::collection::vec(
            (posicao(tam), prop::collection::vec(any::<u8>(), 1..=64)),
            1..=4
        )
        .prop_map(Mutacao::Inserir),
        prop::collection::vec(
            (
                posicao(tam),
                prop_oneof![
                    Just(0xFFFF_FFFFu32),
                    Just(0x7FFF_FFFFu32),
                    Just(0x8000_0000u32),
                    Just(0u32)
                ]
            ),
            1..=6
        )
        .prop_map(Mutacao::CamposU32),
    ]
}

fn opcoes_do_fuzz() -> Opcoes {
    Opcoes {
        tempo_maximo: limite_por_arquivo(),
        // Memória contida no CI: o total descomprimido do `opcoes_de_teste` (256 MB) e o
        // mesmo limite de entidades do produto.
        ..opcoes_de_teste()
    }
}

fn roda(versao: DxfVersion, codigo: &str, nome: &str) {
    silenciar_panics_da_leitura();
    // R12: o gravador só aceita linhas e círculos (ver `documento_r12`).
    let documento = if versao == DxfVersion::AC1009 {
        documento_r12(1200)
    } else {
        documento_grande(versao, 400)
    };
    let base = gravar_dwg(&documento).expect("gravar o DWG base");
    assert_eq!(&base[..6], codigo.as_bytes());
    // Sem estragar nada, o arquivo base abre.
    ler_bytes(base.clone(), &opcoes_do_fuzz()).expect("o DWG base precisa abrir");

    let contagem = Contagem::default();
    let semente = semente(codigo);
    let config = ProptestConfig {
        cases: casos(),
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(semente),
        // Cada caso lê um arquivo inteiro: encolher um caso que falha é caro, mas só acontece
        // quando algo já deu errado.
        max_shrink_iters: 50,
        ..ProptestConfig::default()
    };
    let mut executor = proptest::test_runner::TestRunner::new(config);
    let resultado = executor.run(&mutacao(base.len()), |m| {
        if contagem.tempo_esgotado.load(Ordering::Relaxed) >= MAX_TEMPOS_ESGOTADOS {
            contagem.dispensados.fetch_add(1, Ordering::Relaxed);
            return Ok(());
        }
        let bytes = aplicar(&base, &m);
        let (r, tempo) = {
            let _leitura = PORTA.read().unwrap_or_else(PoisonError::into_inner);
            let inicio = Instant::now();
            let r = ler_bytes(bytes, &opcoes_do_fuzz());
            (r, inicio.elapsed())
        };
        contagem.registrar(&r, tempo);
        if matches!(r, Err(Erro::TempoEsgotado { .. })) {
            // A thread da `acadrust` continua gastando CPU e memória: não começa outro caso
            // (nem deste teste, nem dos outros) antes de ela terminar.
            if let Err(motivo) = esperar_threads_soltas() {
                return Err(TestCaseError::fail(motivo));
            }
        }
        // O leitor tem que devolver logo depois do limite que recebeu (folga de 5 s).
        prop_assert!(
            tempo < limite_por_arquivo() + Duration::from_secs(5),
            "demorou {tempo:?}"
        );
        Ok(())
    });
    contagem.resumo(nome, semente);
    if let Err(e) = resultado {
        panic!(
            "{nome} ({codigo}, semente {semente}; repita com LEITOR_DWG_SEMENTE={semente}): {e}"
        );
    }
}

macro_rules! fuzz {
    ($fn:ident, $v:ident, $codigo:expr, $nome:expr) => {
        #[test]
        fn $fn() {
            roda(DxfVersion::$v, $codigo, $nome);
        }
    };
}

fuzz!(estragado_2018, AC1032, "AC1032", "2018");
fuzz!(estragado_2013, AC1027, "AC1027", "2013");
fuzz!(estragado_2010, AC1024, "AC1024", "2010");
fuzz!(estragado_2007, AC1021, "AC1021", "2007");
fuzz!(estragado_2004, AC1018, "AC1018", "2004");
fuzz!(estragado_2000, AC1015, "AC1015", "2000");
fuzz!(estragado_r14, AC1014, "AC1014", "R14");
fuzz!(estragado_r12, AC1009, "AC1009", "R12");
