//! A leitura de modelo na sessão: o pedido de importação roda fora da sessão (numa thread de
//! trabalho), o cancelamento chega à leitura, e um .skp importado como decoração sobrevive a
//! salvar e abrir. O .skp de teste é gerado em memória pelo escritor da OpenSKP (dev-dependency).

use std::collections::BTreeMap;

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

#[cfg(feature = "skp")]
#[test]
fn skp_como_decoracao_sobrevive_a_salvar_e_abrir() {
    let mut s = Sessao::nova();
    let skp = skp_pequeno();
    let decoracao = s
        .importar_decoracao(&skp, "caixa.skp", &SemRecursos)
        .expect("importar o .skp como decoração");
    assert!(
        s.projeto()
            .recursos()
            .iter()
            .any(|(_, r)| r.extensao == "skp" && r.nome_original == "caixa.skp"),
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
