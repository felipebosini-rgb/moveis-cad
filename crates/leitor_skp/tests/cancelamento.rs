//! Cancelamento e prazo de verdade: a thread para no próximo ponto de consulta, e a vaga volta.
//!
//! Estes testes olham o contador global de leituras ([`leituras_em_andamento`]), que é do processo.
//! Por isso ficam neste binário próprio e cada um pega o mutex `SERIE` antes de começar: nenhum
//! deles conta leituras de outro ao mesmo tempo.
//!
//! - `garantia_*`: a OpenSKP real, numa cadeia gerada pelo escritor (sem fixture), para sob prazo.
//! - `leitor_que_relata_*`: leitor injetado que chama o progresso como a montagem real, para provar
//!   que o progresso sozinho é que interrompe (por tempo, por limite de instâncias, por cancelamento).
//! - `*_entre_etapas_*` e `conversao_*`: os pontos de consulta entre o GLB e o importador.

mod comum;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use comum::gerar_cadeia;
use comum::opcoes_padrao;
use leitor_skp::interno_para_testes::{
    Etapa, Ganchos, leitor_que_relata, leitor_real_que_cancela, ler_bytes_com_leitor,
    ler_como_cena_com_ganchos, ler_como_cena_pelo_glb_com_ganchos,
};
use leitor_skp::{Erro, Grandeza, Opcoes, leituras_em_andamento, ler_bytes};

/// Serializa os testes deste binário (o contador de leituras é global).
static SERIE: Mutex<()> = Mutex::new(());

/// Espera até `condicao` ser verdadeira, ou até `limite` passar. Devolve o resultado da condição.
fn esperar_ate(condicao: impl Fn() -> bool, limite: Duration) -> bool {
    let prazo = Instant::now() + limite;
    while !condicao() && Instant::now() < prazo {
        std::thread::sleep(Duration::from_millis(5));
    }
    condicao()
}

fn sem_leituras_ativas() -> bool {
    leituras_em_andamento() == 0
}

#[test]
fn garantia_o_cancelamento_para_a_thread_real_da_openskp() {
    let _guarda = SERIE.lock().unwrap_or_else(|p| p.into_inner());
    // Cadeia de 2^21 - 1 instâncias: a montagem leva vários segundos. Sem limite de instâncias, só o
    // prazo de 300 ms pode parar a leitura, e ela tem de parar no relatório de progresso seguinte.
    let bytes = gerar_cadeia(20, 2);
    let opcoes = Opcoes {
        tempo_maximo: Duration::from_millis(300),
        instancias_maximas: u64::MAX,
        ..opcoes_padrao()
    };
    let inicio = Instant::now();
    let erro = ler_bytes(bytes, &opcoes).expect_err("deveria estourar o tempo");
    assert!(matches!(erro, Erro::TempoEsgotado { .. }), "{erro:?}");
    assert!(
        inicio.elapsed() < Duration::from_secs(2),
        "o chamador esperou {:?}",
        inicio.elapsed()
    );
    // Se a thread não parasse, a montagem inteira (vários segundos) ainda estaria ativa aqui.
    assert!(
        esperar_ate(sem_leituras_ativas, Duration::from_secs(2)),
        "a thread da OpenSKP continuou montando depois do tempo esgotado"
    );
}

#[test]
fn leitor_que_relata_e_interrompido_pelo_tempo() {
    let _guarda = SERIE.lock().unwrap_or_else(|p| p.into_inner());
    let terminou = Arc::new(AtomicBool::new(false));
    let opcoes = Opcoes {
        tempo_maximo: Duration::from_millis(100),
        ..opcoes_padrao()
    };
    // 10.000 relatos de 5 ms: sem o prazo, o leitor levaria 50 s.
    let leitor = leitor_que_relata(10_000, Duration::from_millis(5), Arc::clone(&terminou));
    let erro =
        ler_bytes_com_leitor(gerar_cadeia(1, 1), &opcoes, leitor).expect_err("deveria estourar");
    assert!(matches!(erro, Erro::TempoEsgotado { .. }), "{erro:?}");
    assert!(
        esperar_ate(|| terminou.load(Ordering::SeqCst), Duration::from_secs(2)),
        "o progresso não interrompeu a thread"
    );
    assert!(esperar_ate(sem_leituras_ativas, Duration::from_secs(2)));
}

#[test]
fn leitor_que_relata_e_interrompido_pelo_limite_de_instancias() {
    let _guarda = SERIE.lock().unwrap_or_else(|p| p.into_inner());
    let terminou = Arc::new(AtomicBool::new(false));
    let opcoes = Opcoes {
        instancias_maximas: 1000,
        ..opcoes_padrao()
    };
    // Relata 500, 1000, 1500... O primeiro relato acima de 1000 é o de 1500, e a thread sai ali.
    let leitor = leitor_que_relata(10_000, Duration::from_millis(1), Arc::clone(&terminou));
    let erro =
        ler_bytes_com_leitor(gerar_cadeia(1, 1), &opcoes, leitor).expect_err("deveria recusar");
    assert_eq!(
        erro,
        Erro::LimiteDuranteLeitura {
            grandeza: Grandeza::Instancias,
            quantidade_minima: 1500,
            limite: 1000,
        }
    );
    assert!(
        esperar_ate(|| terminou.load(Ordering::SeqCst), Duration::from_secs(2)),
        "o limite de instâncias não interrompeu a thread"
    );
    assert!(esperar_ate(sem_leituras_ativas, Duration::from_secs(2)));
}

#[test]
fn leitor_que_relata_e_interrompido_pelo_cancelamento() {
    let _guarda = SERIE.lock().unwrap_or_else(|p| p.into_inner());
    let sinal = Arc::new(AtomicBool::new(false));
    let terminou = Arc::new(AtomicBool::new(false));
    let opcoes = Opcoes {
        cancelamento: Some(Arc::clone(&sinal)),
        ..opcoes_padrao()
    };
    let leitor = leitor_que_relata(10_000, Duration::from_millis(5), Arc::clone(&terminou));
    let para_disparo = Arc::clone(&sinal);
    let disparo = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        para_disparo.store(true, Ordering::SeqCst);
    });
    let inicio = Instant::now();
    let erro =
        ler_bytes_com_leitor(gerar_cadeia(1, 1), &opcoes, leitor).expect_err("deveria cancelar");
    disparo.join().expect("disparo");
    assert_eq!(erro, Erro::Cancelado);
    assert!(
        inicio.elapsed() < Duration::from_secs(1),
        "cancelar demorou {:?}",
        inicio.elapsed()
    );
    assert!(
        esperar_ate(|| terminou.load(Ordering::SeqCst), Duration::from_secs(2)),
        "o cancelamento pelo progresso não interrompeu a thread"
    );
    assert!(esperar_ate(sem_leituras_ativas, Duration::from_secs(2)));
}

/// Gancho de etapas e a lista onde ele anota as etapas que começaram.
type Gancho = Arc<dyn Fn(Etapa) + Send + Sync>;

/// Registra as etapas da conversão que começaram de fato.
fn registro_de_etapas() -> (Arc<Mutex<Vec<Etapa>>>, Gancho) {
    let etapas = Arc::new(Mutex::new(Vec::new()));
    let para_gancho = Arc::clone(&etapas);
    let gancho: Gancho = Arc::new(move |etapa| {
        para_gancho
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(etapa);
    });
    (etapas, gancho)
}

/// Os dois caminhos de conversão: o direto (`ler_como_cena`, o do programa) e o pelo GLB (só para
/// comparação). Cada um tem a sua primeira etapa e passa pelos mesmos pontos de consulta.
struct Caminho {
    nome: &'static str,
    ler: fn(&Opcoes, Ganchos) -> Result<leitor_skp::LeituraCena, Erro>,
    /// A primeira etapa da conversão, depois da qual o cancelamento ainda é conferido.
    primeira: Etapa,
}

const CAMINHOS: [Caminho; 2] = [
    Caminho {
        nome: "direto",
        ler: ler_direto,
        primeira: Etapa::Conversao,
    },
    Caminho {
        nome: "pelo GLB",
        ler: ler_pelo_glb,
        primeira: Etapa::Glb,
    },
];

fn ler_direto(opcoes: &Opcoes, ganchos: Ganchos) -> Result<leitor_skp::LeituraCena, Erro> {
    ler_como_cena_com_ganchos(gerar_cadeia(2, 2), opcoes, ganchos)
}

fn ler_pelo_glb(opcoes: &Opcoes, ganchos: Ganchos) -> Result<leitor_skp::LeituraCena, Erro> {
    ler_como_cena_pelo_glb_com_ganchos(gerar_cadeia(2, 2), opcoes, ganchos)
}

#[test]
fn conversao_completa_sem_cancelamento_passa_pelas_duas_etapas() {
    let _guarda = SERIE.lock().unwrap_or_else(|p| p.into_inner());
    for caminho in CAMINHOS {
        let (etapas, gancho) = registro_de_etapas();
        let ganchos = Ganchos {
            leitor: None,
            depois_da_etapa: Some(gancho),
        };
        let saida = (caminho.ler)(&opcoes_padrao(), ganchos)
            .unwrap_or_else(|e| panic!("{}: a conversão devia terminar: {e:?}", caminho.nome));
        assert!(!saida.cena.malhas.is_empty(), "{}", caminho.nome);
        assert_eq!(
            *etapas.lock().unwrap_or_else(|p| p.into_inner()),
            vec![caminho.primeira, Etapa::Importador],
            "{}",
            caminho.nome
        );
        assert!(esperar_ate(sem_leituras_ativas, Duration::from_secs(2)));
    }
}

#[test]
fn cancelamento_antes_da_conversao_nao_comeca_a_conversao() {
    let _guarda = SERIE.lock().unwrap_or_else(|p| p.into_inner());
    for caminho in CAMINHOS {
        let (etapas, gancho) = registro_de_etapas();
        // O leitor de verdade lê o arquivo, pede o cancelamento pelo sinal de quem chama e espera um
        // pouco. Quem chama larga a espera; o ponto de consulta antes da conversão tem de pegar isso e
        // nem começar (nenhuma etapa chega a ser registrada).
        let sinal = Arc::new(AtomicBool::new(false));
        let opcoes = Opcoes {
            cancelamento: Some(Arc::clone(&sinal)),
            ..opcoes_padrao()
        };
        let ganchos = Ganchos {
            leitor: Some(leitor_real_que_cancela(
                Arc::clone(&sinal),
                Duration::from_millis(150),
            )),
            depois_da_etapa: Some(gancho),
        };
        let erro =
            (caminho.ler)(&opcoes, ganchos).expect_err("deveria cancelar antes da conversão");
        assert_eq!(erro, Erro::Cancelado, "{}", caminho.nome);
        // Espera a thread acabar antes de olhar as etapas: ela só chega ao ponto de consulta depois da
        // espera do leitor, então conferir antes seria uma asserção vazia.
        assert!(
            esperar_ate(sem_leituras_ativas, Duration::from_secs(2)),
            "{}: a thread não terminou depois do cancelamento",
            caminho.nome
        );
        assert!(
            etapas.lock().unwrap_or_else(|p| p.into_inner()).is_empty(),
            "{}: a conversão começou mesmo com a leitura cancelada",
            caminho.nome
        );
    }
}

#[test]
fn cancelamento_entre_a_conversao_e_a_montagem_nao_chama_a_montagem() {
    let _guarda = SERIE.lock().unwrap_or_else(|p| p.into_inner());
    for caminho in CAMINHOS {
        let sinal = Arc::new(AtomicBool::new(false));
        let opcoes = Opcoes {
            cancelamento: Some(Arc::clone(&sinal)),
            ..opcoes_padrao()
        };
        let (etapas, gancho_registro) = registro_de_etapas();
        // Logo depois da primeira etapa, o gancho pede o cancelamento e espera a espera do chamador
        // acontecer. O ponto de consulta seguinte tem de parar a thread ali, sem chegar à montagem.
        let para_gancho = Arc::clone(&sinal);
        let primeira = caminho.primeira;
        let gancho: Gancho = Arc::new(move |etapa| {
            gancho_registro(etapa);
            if etapa == primeira {
                para_gancho.store(true, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(150));
            }
        });
        let ganchos = Ganchos {
            leitor: None,
            depois_da_etapa: Some(gancho),
        };
        let inicio = Instant::now();
        let erro = (caminho.ler)(&opcoes, ganchos).expect_err("deveria cancelar");
        assert_eq!(erro, Erro::Cancelado, "{}", caminho.nome);
        assert!(
            inicio.elapsed() < Duration::from_millis(1000),
            "{}: o chamador esperou {:?}",
            caminho.nome,
            inicio.elapsed()
        );
        assert!(
            esperar_ate(sem_leituras_ativas, Duration::from_secs(2)),
            "{}: a thread não parou depois do cancelamento entre etapas",
            caminho.nome
        );
        assert_eq!(
            *etapas.lock().unwrap_or_else(|p| p.into_inner()),
            vec![caminho.primeira],
            "{}: a montagem não devia ter começado",
            caminho.nome
        );
    }
}
