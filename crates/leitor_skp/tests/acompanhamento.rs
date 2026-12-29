//! Cancelamento e progresso de ponta a ponta (etapa 2, item 4): `ler_como_cena_acompanhado` para a
//! montagem da cena (a medição das chapas) quando quem chama pede, e mostra o progresso pelas etapas.
//!
//! Este binário é próprio porque confere o contador global de leituras (`leituras_em_andamento`).

mod comum;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use std::sync::Mutex;

use comum::opcoes_padrao;
use importador::Acompanhamento;
use leitor_skp::{Erro, Opcoes, leituras_em_andamento, ler_como_cena_acompanhado};
use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions, create};

/// Serializa os testes deste binário (o contador de leituras é global).
static SERIE: Mutex<()> = Mutex::new(());

/// Um .skp com `quantidade` instâncias de uma peça plana, cada uma girada de um ângulo diferente.
/// Partes lineares distintas fazem a medição de cada nó (não há cache entre elas): a montagem é o
/// trabalho todo, e dura o suficiente para cancelar no meio.
fn gerar_pecas_giradas(quantidade: usize) -> Vec<u8> {
    let mut b = create();
    let mut definicao = b
        .add_component_definition("Peca", &DefinitionOptions::default())
        .expect("definição da peça");
    definicao
        .add_face(
            &[
                [0.0, 0.0, 0.0],
                [10.0, 0.0, 0.0],
                [10.0, 10.0, 0.0],
                [0.0, 10.0, 0.0],
            ],
            &FaceOptions::default(),
        )
        .expect("face da peça");
    let peca = definicao.close().expect("fechar a peça");
    for i in 0..quantidade {
        let (seno, cosseno) = (i as f64 * 0.001).sin_cos();
        b.add_instance(
            peca,
            &InstanceOptions {
                translation: [i as f64 * 30.0, 0.0, 0.0],
                matrix3x3: Some([cosseno, seno, 0.0, -seno, cosseno, 0.0, 0.0, 0.0, 1.0]),
                ..Default::default()
            },
        )
        .expect("instância da peça");
    }
    b.to_bytes().expect("bytes do modelo")
}

/// Opções sem prazo e com limite de instâncias folgado: o que se mede aqui é o cancelamento.
fn opcoes_sem_prazo() -> Opcoes {
    Opcoes {
        tempo_maximo: Duration::MAX,
        instancias_maximas: 1_000_000,
        ..opcoes_padrao()
    }
}

/// Um acompanhamento em que, a partir de 10% da montagem, cada consulta espera 1 ms: com 60 mil peças sobram
/// 54 s de trabalho. Assim o cancelamento e o prazo caem no meio também em máquina rápida.
fn acompanhamento_com_montagem_lenta() -> Acompanhamento {
    let acomp = Acompanhamento::default();
    acomp.definir_gancho_de_consultas(|p| {
        if p.etapa == "Analisando peças" && p.fracao.is_some_and(|f| f >= 0.1) {
            std::thread::sleep(Duration::from_millis(1));
        }
    });
    acomp
}

#[test]
fn cancelar_no_meio_da_montagem_para_a_leitura_em_menos_de_1_segundo() {
    let _serie = SERIE.lock().unwrap_or_else(|p| p.into_inner());
    let bytes = gerar_pecas_giradas(60_000);
    let acomp = acompanhamento_com_montagem_lenta();
    let de_dentro = acomp.clone();
    let opcoes = opcoes_sem_prazo();
    let leitura = std::thread::spawn(move || ler_como_cena_acompanhado(bytes, &opcoes, &de_dentro));

    // Espera a montagem andar: a etapa "Analisando peças" com pelo menos 10% dos nós medidos.
    let inicio = Instant::now();
    loop {
        let progresso = acomp.progresso();
        if progresso.etapa == "Analisando peças" && progresso.fracao.is_some_and(|f| f >= 0.1) {
            break;
        }
        assert!(
            inicio.elapsed() < Duration::from_secs(120) && !leitura.is_finished(),
            "a montagem terminou (ou não andou) antes do cancelamento: etapa {:?}",
            progresso.etapa
        );
        std::thread::sleep(Duration::from_millis(1));
    }

    let sinal = Instant::now();
    acomp.cancelar();
    let resultado = leitura
        .join()
        .expect("a thread do chamador não entrou em pânico");
    assert!(
        sinal.elapsed() < Duration::from_secs(1),
        "a espera do chamador demorou {:?} depois do sinal",
        sinal.elapsed()
    );
    assert!(
        matches!(resultado, Err(Erro::Cancelado)),
        "veio {resultado:?}"
    );
    let espera_do_chamador = sinal.elapsed();
    // A thread de leitura também para (não só a espera de quem chamou): a vaga volta.
    let parou = Instant::now();
    while leituras_em_andamento() > 0 {
        assert!(
            parou.elapsed() < Duration::from_secs(1),
            "a thread de leitura continuou depois do cancelamento"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    eprintln!(
        "cancelamento no meio da montagem: a espera do chamador devolveu em {espera_do_chamador:?}; \
         a thread de leitura parou {:?} depois do sinal",
        sinal.elapsed()
    );
}

/// Espera a montagem andar (etapa "Analisando peças" com pelo menos 10% dos nós medidos).
fn esperar_a_montagem_andar(acomp: &Acompanhamento, leitura: &std::thread::JoinHandle<impl Send>) {
    let inicio = Instant::now();
    loop {
        let progresso = acomp.progresso();
        if progresso.etapa == "Analisando peças" && progresso.fracao.is_some_and(|f| f >= 0.1) {
            return;
        }
        assert!(
            inicio.elapsed() < Duration::from_secs(120) && !leitura.is_finished(),
            "a montagem terminou (ou não andou): etapa {:?}",
            progresso.etapa
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// A vaga volta em menos de 1 s depois do `desde`: a thread de leitura parou de verdade.
fn esperar_a_vaga_livre(desde: Instant) {
    while leituras_em_andamento() > 0 {
        assert!(
            desde.elapsed() < Duration::from_secs(1),
            "a thread de leitura ainda segura a vaga {:?} depois",
            desde.elapsed()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn cancelamento_por_opcoes_para_a_montagem_e_libera_a_vaga() {
    // O sinal de `opcoes.cancelamento` (quem chama não cancela pelo `Acompanhamento`) tem de parar a
    // montagem, não só a espera: sem isso a thread segue medindo com a vaga ocupada.
    let _serie = SERIE.lock().unwrap_or_else(|p| p.into_inner());
    let bytes = gerar_pecas_giradas(60_000);
    let sinal = Arc::new(AtomicBool::new(false));
    let opcoes = Opcoes {
        cancelamento: Some(Arc::clone(&sinal)),
        ..opcoes_sem_prazo()
    };
    let acomp = acompanhamento_com_montagem_lenta();
    let de_dentro = acomp.clone();
    let leitura = std::thread::spawn(move || ler_como_cena_acompanhado(bytes, &opcoes, &de_dentro));
    esperar_a_montagem_andar(&acomp, &leitura);

    sinal.store(true, Ordering::SeqCst);
    let resultado = leitura
        .join()
        .expect("a thread do chamador não entrou em pânico");
    assert!(
        matches!(resultado, Err(Erro::Cancelado)),
        "veio {resultado:?}"
    );
    esperar_a_vaga_livre(Instant::now());
}

#[test]
fn prazo_no_meio_da_leitura_libera_a_vaga_e_a_leitura_seguinte_funciona() {
    // Prazo curto: esgota no meio da leitura ou da montagem. A thread para no próximo ponto de
    // consulta, a vaga volta em menos de 1 s, e um .skp pequeno lido logo depois funciona.
    let _serie = SERIE.lock().unwrap_or_else(|p| p.into_inner());
    let bytes = gerar_pecas_giradas(60_000);
    let opcoes = Opcoes {
        tempo_maximo: Duration::from_millis(300),
        ..opcoes_sem_prazo()
    };
    let resultado = ler_como_cena_acompanhado(bytes, &opcoes, &acompanhamento_com_montagem_lenta());
    assert!(
        matches!(resultado, Err(Erro::TempoEsgotado { .. })),
        "veio {resultado:?}"
    );
    esperar_a_vaga_livre(Instant::now());

    let pequeno = gerar_pecas_giradas(10);
    let seguinte =
        ler_como_cena_acompanhado(pequeno, &opcoes_sem_prazo(), &Acompanhamento::default());
    assert!(seguinte.is_ok(), "a leitura seguinte falhou: {seguinte:?}");
}

#[test]
fn sem_cancelar_o_progresso_chega_ao_fim_com_as_etapas() {
    let _serie = SERIE.lock().unwrap_or_else(|p| p.into_inner());
    let bytes = gerar_pecas_giradas(300);
    let acomp = Acompanhamento::default();
    let leitura =
        ler_como_cena_acompanhado(bytes, &opcoes_sem_prazo(), &acomp).expect("lê o modelo");
    assert!(!leitura.cena.nos.is_empty());
    let progresso = acomp.progresso();
    assert_eq!(progresso.etapa, "Analisando peças");
    assert_eq!(progresso.fracao, Some(1.0));
    // Sem medição incompleta: 300 peças cabem no orçamento padrão.
    assert_eq!(leitura.cena.medicao_incompleta, None);
}

#[test]
fn cancelado_antes_de_comecar_nao_le_nada() {
    let _serie = SERIE.lock().unwrap_or_else(|p| p.into_inner());
    let bytes = gerar_pecas_giradas(10);
    let acomp = Acompanhamento::default();
    acomp.cancelar();
    let resultado = ler_como_cena_acompanhado(bytes, &opcoes_sem_prazo(), &acomp);
    assert!(matches!(resultado, Err(Erro::Cancelado)));
    assert_eq!(leituras_em_andamento(), 0);
}
