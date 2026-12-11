//! A leitura de modelo na sessão: o pedido de importação roda fora da sessão (numa thread de
//! trabalho), o cancelamento chega à leitura, e um .skp importado como decoração sobrevive a
//! salvar e abrir. O .skp de teste é gerado em memória pelo escritor da OpenSKP (dev-dependency).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use editor::{ErroImportar, Sessao};
use importador::recursos::SemRecursos;
use importador::{Acompanhamento, ErroImportacao};
#[cfg(feature = "skp")]
use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions, create};
use vista3d::ReferenciaObjeto;

const OBJ: &str = "o tri\nv 0 0 0\nv 100 0 0\nv 0 100 0\nf 1 2 3\n";

#[cfg(feature = "skp")]
/// Um .skp pequeno e sintético: uma face de 100 x 100 na raiz e a definição "Caixa" (uma face de
/// 50 x 50) colocada uma vez.
fn skp_pequeno() -> Vec<u8> {
    let mut b = create();
    let mut definicao = b
        .add_component_definition("Caixa", &DefinitionOptions::default())
        .expect("definição");
    definicao
        .add_face(
            &[
                [0.0, 0.0, 0.0],
                [50.0, 0.0, 0.0],
                [50.0, 50.0, 0.0],
                [0.0, 50.0, 0.0],
            ],
            &FaceOptions::default(),
        )
        .expect("face da definição");
    let handle = definicao.close().expect("fechar a definição");
    b.add_face(
        &[
            [0.0, 0.0, 0.0],
            [100.0, 0.0, 0.0],
            [100.0, 100.0, 0.0],
            [0.0, 100.0, 0.0],
        ],
        &FaceOptions::default(),
    )
    .expect("face da raiz");
    b.add_instance(
        handle,
        &InstanceOptions {
            translation: [200.0, 0.0, 0.0],
            ..Default::default()
        },
    )
    .expect("instância");
    b.to_bytes().expect("bytes do .skp")
}

/// Os arquivos externos de cada recurso, do jeito que o pacote `arquivo` os guarda.
fn recursos_do_arquivo(s: &Sessao) -> BTreeMap<String, Vec<u8>> {
    s.arquivos_dos_recursos()
        .iter()
        .map(|(hash, a)| {
            (
                format!("{hash}.{}", a.extensao_no_arquivo()),
                a.conteudo_no_arquivo().into_owned(),
            )
        })
        .collect()
}

#[test]
fn pedido_roda_numa_thread_e_prepara_a_importacao() {
    let pedido = Sessao::nova().pedido_de_importacao().expect("pedido");
    let trabalho = std::thread::Builder::new()
        .name("teste-importacao".into())
        .spawn(move || {
            pedido.preparar(
                OBJ.as_bytes(),
                "tri.obj",
                &SemRecursos,
                &Acompanhamento::default(),
            )
        })
        .expect("thread de trabalho");
    let importacao = trabalho
        .join()
        .expect("a thread não entrou em pânico")
        .expect("preparar");
    assert_eq!(importacao.nome(), "tri");
}

#[test]
fn pedido_cancelado_da_cancelado_e_nao_monta_a_importacao() {
    let pedido = Sessao::nova().pedido_de_importacao().expect("pedido");
    let acomp = Acompanhamento::default();
    acomp.cancelar();
    match pedido.preparar(OBJ.as_bytes(), "tri.obj", &SemRecursos, &acomp) {
        Err(ErroImportar::Arquivo(ErroImportacao::Cancelado)) => {}
        Err(outro) => panic!("esperava Cancelado, veio {outro}"),
        Ok(_) => panic!("cancelado não devia montar a importação"),
    }
}

#[test]
fn sessao_somente_leitura_nao_da_pedido_de_importacao() {
    let mut s = Sessao::nova();
    s.definir_somente_leitura(true);
    assert!(matches!(
        s.pedido_de_importacao(),
        Err(ErroImportar::SomenteLeitura)
    ));
}

/// A vaga do leitor de .skp é do processo: os testes que leem um .skp se revezam, para que um não
/// ocupe a vaga do outro.
#[cfg(feature = "skp")]
static VAGA_DO_SKP: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(feature = "skp")]
fn na_vez_do_skp() -> std::sync::MutexGuard<'static, ()> {
    VAGA_DO_SKP.lock().unwrap_or_else(|p| p.into_inner())
}

#[cfg(feature = "skp")]
#[test]
fn skp_como_decoracao_sobrevive_a_salvar_e_abrir() {
    let _vez = na_vez_do_skp();
    let mut s = Sessao::nova();
    let skp = skp_pequeno();
    let decoracao = s
        .importar_decoracao(&skp, "caixa.skp", &SemRecursos)
        .expect("importar o .skp como decoração");
    assert!(
        s.projeto()
            .recursos()
            .iter()
            .any(|(_, r)| r.extensao == "glb" && r.nome_original == "caixa.skp"),
        "o recurso gravado tem a extensão skp"
    );

    let projeto = s.projeto().clone();
    let recursos = recursos_do_arquivo(&s);
    let (mut s2, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(s2.cenas_importadas().len(), 1);
    assert!(
        s2.cena()
            .objetos
            .iter()
            .any(|o| o.referencia == ReferenciaObjeto::Decoracao { malha: decoracao }),
        "a decoração .skp volta ao reabrir"
    );
}

#[cfg(not(feature = "skp"))]
#[test]
fn sem_a_feature_skp_o_skp_da_o_erro_claro() {
    let pedido = Sessao::nova().pedido_de_importacao().expect("pedido");
    match pedido.preparar(
        b"nao importa",
        "caixa.skp",
        &SemRecursos,
        &Acompanhamento::default(),
    ) {
        Err(ErroImportar::Arquivo(ErroImportacao::SkpPeloLeitorSkp)) => {}
        Err(outro) => panic!("esperava SkpPeloLeitorSkp, veio {outro}"),
        Ok(_) => panic!("sem a feature, o .skp não devia ser lido"),
    }
}

/// Segura a vaga do leitor de .skp por `duracao`, com um leitor que não para de esperar (como
/// uma leitura cancelada que ainda não terminou). Devolve quando a vaga já está tomada.
#[cfg(feature = "skp")]
fn ocupar_a_vaga(duracao: Duration) -> std::thread::JoinHandle<()> {
    let terminou = Arc::new(AtomicBool::new(false));
    let handle = std::thread::spawn(move || {
        let leitor = leitor_skp::interno_para_testes::leitor_lento(duracao, false, terminou);
        let _ = leitor_skp::interno_para_testes::ler_bytes_com_leitor(
            skp_pequeno(),
            &leitor_skp::Opcoes::default(),
            leitor,
        );
    });
    let limite = Instant::now() + Duration::from_secs(5);
    while leitor_skp::leituras_em_andamento() == 0 {
        assert!(Instant::now() < limite, "a vaga do leitor não foi tomada");
        std::thread::sleep(Duration::from_millis(1));
    }
    handle
}

/// Reabre o projeto numa thread (como a abertura em segundo plano) e olha a etapa e o rótulo
/// enquanto a leitura corre. Devolve o que viu na espera pela vaga, e a leitura terminada.
#[cfg(feature = "skp")]
fn reabrir_olhando(
    projeto: modelo::Projeto,
    recursos: BTreeMap<String, Vec<u8>>,
    acomp: &Acompanhamento,
) -> (Option<String>, Option<Sessao>) {
    let para_a_thread = acomp.clone();
    let leitura = std::thread::spawn(move || {
        Sessao::de_arquivo_acompanhado(projeto, &recursos, &para_a_thread)
    });
    let mut rotulo_na_espera = None;
    let limite = Instant::now() + Duration::from_secs(10);
    while !leitura.is_finished() && Instant::now() < limite {
        let progresso = acomp.progresso();
        if progresso.etapa == "Esperando a leitura anterior terminar" {
            rotulo_na_espera = Some(progresso.rotulo);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let s = leitura
        .join()
        .expect("a thread da reabertura")
        .map(|(s, avisos)| {
            assert!(avisos.is_empty(), "{avisos:?}");
            s
        });
    (rotulo_na_espera, s)
}

#[cfg(feature = "skp")]
#[test]
fn reabrir_espera_a_vaga_do_leitor_e_traz_a_decoracao() {
    let _vez = na_vez_do_skp();
    let skp = skp_pequeno();
    let mut s = Sessao::nova();
    s.importar_decoracao(&skp, "caixa.skp", &SemRecursos)
        .expect("importar o .skp como decoração");
    // Simula projeto legado com recurso bruto `.skp` (antes da versão limpa GLB).
    let (_, rec) = s.projeto().recursos().iter().next().unwrap();
    let hash_glb = rec.hash.clone();
    let mut json = serde_json::to_string(s.projeto()).unwrap();
    json = json.replace(r#""extensao":"glb""#, r#""extensao":"skp""#);
    let projeto: modelo::Projeto = serde_json::from_str(&json).unwrap();
    let mut recursos = BTreeMap::new();
    recursos.insert(format!("{hash_glb}.skp"), skp);
    // A leitura anterior ainda segura a vaga (um cancelamento que não terminou).
    let ocupado = ocupar_a_vaga(Duration::from_millis(300));

    let acomp = Acompanhamento::default();
    let (rotulo_na_espera, reaberta) = reabrir_olhando(projeto, recursos, &acomp);
    ocupado.join().expect("a leitura anterior");

    // A etapa "Esperando" apareceu (a reabertura não falhou por ocupado), com o rótulo do modelo.
    assert_eq!(
        rotulo_na_espera.as_deref(),
        Some("Lendo modelo 1 de 1: caixa.skp"),
        "a espera mostra qual modelo"
    );
    let reaberta = reaberta.expect("a reabertura não foi cancelada");
    assert_eq!(
        reaberta.cenas_importadas().len(),
        1,
        "a decoração .skp volta, sem aviso de leitor ocupado"
    );
    // Lido: o rótulo sai junto com o trabalho do modelo.
    assert_eq!(acomp.progresso().rotulo, "");
}

#[cfg(feature = "skp")]
#[test]
fn cancelar_na_espera_da_vaga_sai_sem_ler_nem_montar() {
    let _vez = na_vez_do_skp();
    let skp = skp_pequeno();
    let mut s = Sessao::nova();
    s.importar_decoracao(&skp, "caixa.skp", &SemRecursos)
        .expect("importar o .skp como decoração");
    // Simula projeto legado com recurso bruto `.skp` (antes da versão limpa GLB).
    let (_, rec) = s.projeto().recursos().iter().next().unwrap();
    let hash_glb = rec.hash.clone();
    let mut json = serde_json::to_string(s.projeto()).unwrap();
    json = json.replace(r#""extensao":"glb""#, r#""extensao":"skp""#);
    let projeto: modelo::Projeto = serde_json::from_str(&json).unwrap();
    let mut recursos = BTreeMap::new();
    recursos.insert(format!("{hash_glb}.skp"), skp);
    let ocupado = ocupar_a_vaga(Duration::from_millis(1500));

    let acomp = Acompanhamento::default();
    let para_a_thread = acomp.clone();
    let inicio = Instant::now();
    let leitura = std::thread::spawn(move || {
        Sessao::de_arquivo_acompanhado(projeto, &recursos, &para_a_thread).is_none()
    });
    // Espera a etapa de espera aparecer, e cancela ali.
    let limite = Instant::now() + Duration::from_secs(5);
    while acomp.progresso().etapa != "Esperando a leitura anterior terminar" {
        assert!(Instant::now() < limite, "a espera não começou");
        std::thread::sleep(Duration::from_millis(1));
    }
    acomp.cancelar();
    let cancelada = leitura.join().expect("a thread da reabertura");
    let depois_de_cancelar = inicio.elapsed();
    assert!(cancelada, "cancelada na espera: nada se monta");
    // Confere a vaga em fatias de 25 ms: o cancelamento não espera a leitura anterior acabar.
    assert!(
        depois_de_cancelar < Duration::from_millis(1000),
        "saiu em {depois_de_cancelar:?}, antes de a leitura anterior (1,5 s) terminar"
    );
    ocupado.join().expect("a leitura anterior");
}

#[cfg(feature = "skp")]
#[test]
fn importar_um_skp_espera_a_vaga_em_vez_de_sair_ilegivel() {
    let _vez = na_vez_do_skp();
    let ocupado = ocupar_a_vaga(Duration::from_millis(300));
    let pedido = Sessao::nova().pedido_de_importacao().expect("pedido");
    let acomp = Acompanhamento::default();
    let resultado = pedido.preparar(&skp_pequeno(), "caixa.skp", &SemRecursos, &acomp);
    ocupado.join().expect("a leitura anterior");
    match resultado {
        Ok(_) => {}
        Err(erro) => panic!("a importação devia esperar a vaga, veio: {erro}"),
    }
}

#[cfg(feature = "skp")]
#[test]
fn de_arquivo_acompanhado_ja_cancelado_nao_le_nem_monta() {
    let _vez = na_vez_do_skp();
    let mut s = Sessao::nova();
    s.importar_decoracao(&skp_pequeno(), "caixa.skp", &SemRecursos)
        .expect("importar o .skp como decoração");
    let projeto = s.projeto().clone();
    let recursos = recursos_do_arquivo(&s);
    let cancelado = Acompanhamento::default();
    cancelado.cancelar();
    assert!(Sessao::de_arquivo_acompanhado(projeto, &recursos, &cancelado).is_none());
}
