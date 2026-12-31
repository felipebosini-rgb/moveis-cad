//! Testes do projeto do arquiteto (remessa) no pacote `editor`: importar, desfazer, refazer, salvar e
//! reabrir. O arquivo do exemplo é um cubo em OBJ inventado.

use std::collections::BTreeMap;

use editor::{AvisoAoAbrir, DadosDaRemessa, ErroImportar, Sessao};
use importador::Opcoes;
use importador::candidatas::Triangulo;
use importador::cena::{CenaBruta, Eixo, Formato, Malha, NoBruto, montar};
use importador::escrita_glb::escrever_glb;
use importador::recursos::SemRecursos;
use modelo::{Id, Recurso, Remessa};

/// Um cubo de 300 mm em OBJ, com o objeto chamado `o Cubo`.
const CUBO: &str = "o Cubo\n\
    v 0 0 0\nv 300 0 0\nv 300 300 0\nv 0 300 0\n\
    v 0 0 300\nv 300 0 300\nv 300 300 300\nv 0 300 300\n\
    f 1 2 3 4\nf 5 8 7 6\nf 1 5 6 2\nf 2 6 7 3\nf 3 7 8 4\nf 4 8 5 1\n";

/// O mesmo cubo, 50 km (50.000.000 mm) longe da origem no eixo X.
const CUBO_LONGE: &str = "o Longe\n\
    v 50000000 0 0\nv 50000300 0 0\nv 50000300 300 0\nv 50000000 300 0\n\
    v 50000000 0 300\nv 50000300 0 300\nv 50000300 300 300\nv 50000000 300 300\n\
    f 1 2 3 4\nf 5 8 7 6\nf 1 5 6 2\nf 2 6 7 3\nf 3 7 8 4\nf 4 8 5 1\n";

fn dados() -> DadosDaRemessa {
    DadosDaRemessa {
        data: "2026-12-30".into(),
        de_quem: "Escritório Exemplo".into(),
        observacao: "  revisão 2  ".into(),
    }
}

/// Importa `obj` como remessa e devolve o id dela.
fn importar(s: &mut Sessao, obj: &str, nome: &str) -> Id<Remessa> {
    let imp = s
        .preparar_importacao(obj.as_bytes(), nome, &SemRecursos)
        .expect("preparar");
    let feito = s
        .confirmar_importacao_do_arquiteto(&imp, &dados())
        .expect("importar do arquiteto");
    feito.remessa.expect("remessa criada")
}

/// O que o programa grava: os recursos do pacote, por nome (como em `tests/arquivo.rs`).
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

/// O hash do recurso `json` (o índice) do projeto.
fn hash_do_indice(s: &Sessao) -> String {
    s.projeto()
        .recursos()
        .iter()
        .find(|(_, r)| r.extensao == "json")
        .map(|(_, r)| r.hash.clone())
        .expect("recurso do índice")
}

/// A malha que a remessa mostra.
fn malha_da_remessa(s: &Sessao, id: Id<Remessa>) -> Id<modelo::ObjetoMalha> {
    s.projeto()
        .remessas()
        .obter(id)
        .and_then(|r| r.malha)
        .expect("malha da remessa")
}

#[test]
fn importar_cria_malha_dois_recursos_e_a_remessa_com_os_campos_certos() {
    let mut s = Sessao::nova();
    let id = importar(&mut s, CUBO, "arquiteto.obj");
    let p = s.projeto();
    assert_eq!(p.malhas().iter().count(), 1);
    assert_eq!(p.recursos().iter().count(), 2);
    let extensoes: Vec<&str> = p
        .recursos()
        .iter()
        .map(|(_, r)| r.extensao.as_str())
        .collect();
    assert!(extensoes.contains(&"glb") && extensoes.contains(&"json"));
    let r = p.remessas().obter(id).expect("remessa no projeto");
    let indice = s.indice_da_remessa(id).expect("índice lido e conferido");
    assert_eq!(r.quantidade_de_blocos as usize, indice.blocos.len());
    assert_eq!(r.arquivo.nome, "arquiteto.obj");
    assert_eq!(r.data, "2026-12-30");
    assert_eq!(r.de_quem, "Escritório Exemplo");
    assert_eq!(r.observacao, "revisão 2", "a observação é aparada");
    assert!(r.substitui.is_none());
    assert!(r.encaixe.is_none());
    assert!(!r.travada);
    assert!(r.blocos_da_marcenaria.is_empty());
    let (id_malha, _) = p.malhas().iter().next().expect("malha");
    assert_eq!(r.malha, Some(id_malha));
}

#[test]
fn a_importacao_e_um_passo_so_e_desfazer_e_refazer_voltam_ao_projeto_de_antes_e_de_depois() {
    let mut s = Sessao::nova();
    let antes = s.projeto().clone();
    let id = importar(&mut s, CUBO, "arquiteto.obj");
    let depois = s.projeto().clone();
    assert!(s.pode_desfazer());
    assert!(s.desfazer().is_some());
    assert!(!s.pode_desfazer(), "a importação inteira é um passo só");
    assert!(s.projeto() == &antes, "desfazer devolve o projeto de antes");
    assert!(s.pode_refazer());
    assert!(s.refazer().is_some());
    assert!(
        s.projeto() == &depois,
        "refazer devolve o projeto de depois"
    );
    assert!(
        s.indice_da_remessa(id).is_some(),
        "o índice continua disponível"
    );
}

#[test]
fn cada_no_do_indice_aponta_para_o_no_da_cena_com_o_mesmo_nome() {
    let mut s = Sessao::nova();
    let imp = s
        .preparar_importacao(CUBO.as_bytes(), "arquiteto.obj", &SemRecursos)
        .expect("preparar");
    let feito = s
        .confirmar_importacao_do_arquiteto(&imp, &dados())
        .expect("importar");
    let indice = s
        .indice_da_remessa(feito.remessa.expect("remessa"))
        .expect("índice");
    assert!(!indice.blocos.is_empty());
    for bloco in &indice.blocos {
        let no = &imp.cena().nos[bloco.no as usize];
        assert_eq!(no.nome.as_deref().unwrap_or(""), bloco.nome);
    }
}

#[test]
fn arquivo_de_mesma_geometria_ja_decoracao_com_nomes_diferentes_usa_recurso_proprio() {
    let mut s = Sessao::nova();
    let deco = s
        .importar_decoracao(CUBO.as_bytes(), "cubo-decoracao.obj", &SemRecursos)
        .expect("decoração");
    let outro = CUBO.replace("o Cubo", "o Caixa");
    let id = importar(&mut s, &outro, "arquiteto.obj");
    let p = s.projeto();
    let malha_remessa = p.remessas().obter(id).and_then(|r| r.malha).expect("malha");
    let recurso_decoracao = p.malhas().obter(deco).expect("decoração").recurso;
    let recurso_remessa = p.malhas().obter(malha_remessa).expect("malha").recurso;
    assert_ne!(
        recurso_decoracao, recurso_remessa,
        "a remessa não reaproveita o recurso de outro arquivo com nomes diferentes"
    );
}

#[test]
fn o_mesmo_arquivo_de_novo_como_remessa_reaproveita_os_dois_recursos() {
    let mut s = Sessao::nova();
    importar(&mut s, CUBO, "arquiteto.obj");
    importar(&mut s, CUBO, "arquiteto.obj");
    assert_eq!(s.projeto().remessas().iter().count(), 2);
    assert_eq!(s.projeto().malhas().iter().count(), 2);
    assert_eq!(s.projeto().recursos().iter().count(), 2);
}

#[test]
fn salvar_e_reabrir_nao_da_aviso_e_mantem_o_indice_e_o_projeto() {
    let mut s = Sessao::nova();
    let id = importar(&mut s, CUBO, "arquiteto.obj");
    let indice_antes = s.indice_da_remessa(id).expect("índice").as_ref().clone();
    let projeto = s.projeto().clone();
    let recursos = recursos_do_arquivo(&s);
    let (s2, avisos) = Sessao::de_arquivo(projeto.clone(), &recursos);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(
        s2.indice_da_remessa(id).map(|i| i.as_ref().clone()),
        Some(indice_antes)
    );
    assert!(s2.projeto() == &projeto);
}

#[test]
fn indice_estragado_ao_reabrir_avisa_e_o_projeto_abre() {
    let mut s = Sessao::nova();
    let id = importar(&mut s, CUBO, "arquiteto.obj");
    let projeto = s.projeto().clone();
    let mut recursos = recursos_do_arquivo(&s);
    recursos.insert(
        format!("{}.json", hash_do_indice(&s)),
        b"{ isto nao e um indice".to_vec(),
    );
    let (s2, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert!(matches!(
        &avisos[0],
        AvisoAoAbrir::IndiceDeBlocosIlegivel { nome, .. } if nome == "arquiteto.obj"
    ));
    assert!(s2.indice_da_remessa(id).is_none());
    assert_eq!(s2.projeto().malhas().iter().count(), 1);
}

#[test]
fn quantidade_de_blocos_diferente_do_indice_avisa_ao_reabrir() {
    let mut s = Sessao::nova();
    let id = importar(&mut s, CUBO, "arquiteto.obj");
    let mut projeto = s.projeto().clone();
    projeto
        .transacao("ajuste de teste", |tx| {
            tx.alterar(id, |r: &mut Remessa| r.quantidade_de_blocos += 1)
        })
        .expect("ajuste");
    let recursos = recursos_do_arquivo(&s);
    let (s2, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert!(s2.indice_da_remessa(id).is_none());
}

#[test]
fn importar_desfazer_salvar_refazer_salvar_e_reabrir_mantem_o_indice() {
    let mut s = Sessao::nova();
    let id = importar(&mut s, CUBO, "arquiteto.obj");
    assert!(s.desfazer().is_some());
    let _ao_salvar_desfeito = recursos_do_arquivo(&s);
    assert!(s.refazer().is_some());
    let projeto = s.projeto().clone();
    let recursos = recursos_do_arquivo(&s);
    let (s2, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert!(s2.indice_da_remessa(id).is_some());
}

#[test]
fn faxina_com_uma_remessa_termina_e_o_indice_e_a_malha_continuam() {
    let mut s = Sessao::nova();
    let id = importar(&mut s, CUBO, "arquiteto.obj");
    s.executar_faxina().expect("a faxina termina");
    assert_eq!(s.projeto().malhas().iter().count(), 1);
    assert_eq!(s.projeto().recursos().iter().count(), 2);
    assert!(s.indice_da_remessa(id).is_some());
}

#[test]
fn excluir_a_malha_deixa_a_remessa_sem_malha_e_o_indice_fica() {
    let mut s = Sessao::nova();
    let id = importar(&mut s, CUBO, "arquiteto.obj");
    s.excluir_bloco(malha_da_remessa(&s, id)).expect("excluir");
    assert_eq!(
        s.projeto().remessas().obter(id).expect("remessa").malha,
        None
    );
    assert!(s.indice_da_remessa(id).is_some());
    let projeto = s.projeto().clone();
    let recursos = recursos_do_arquivo(&s);
    let (s2, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert!(s2.indice_da_remessa(id).is_some());
}

#[test]
fn somente_leitura_recusa_e_nada_muda() {
    let mut s = Sessao::nova();
    let antes = s.projeto().clone();
    let selecao_antes = s.selecao().clone();
    let imp = s
        .preparar_importacao(CUBO.as_bytes(), "arquiteto.obj", &SemRecursos)
        .expect("preparar");
    s.definir_somente_leitura(true);
    let erro = s
        .confirmar_importacao_do_arquiteto(&imp, &dados())
        .expect_err("recusado");
    assert!(matches!(erro, ErroImportar::SomenteLeitura), "{erro:?}");
    assert!(s.projeto() == &antes);
    assert!(!s.pode_desfazer());
    assert!(s.selecao() == &selecao_antes);
}

#[test]
fn de_quem_com_201_caracteres_e_recusado_e_o_proximo_passo_funciona() {
    let mut s = Sessao::nova();
    let antes = s.projeto().clone();
    let selecao_antes = s.selecao().clone();
    let versao_antes = s.versao_do_projeto();
    let imp = s
        .preparar_importacao(CUBO.as_bytes(), "arquiteto.obj", &SemRecursos)
        .expect("preparar");
    let ruim = DadosDaRemessa {
        de_quem: "a".repeat(201),
        ..dados()
    };
    let erro = s
        .confirmar_importacao_do_arquiteto(&imp, &ruim)
        .expect_err("recusado");
    assert!(matches!(erro, ErroImportar::Projeto(_)), "{erro:?}");
    assert!(s.projeto() == &antes, "o projeto volta ao de antes");
    assert!(!s.pode_desfazer(), "o histórico não ganha passo");
    assert!(s.selecao() == &selecao_antes);
    assert!(s.versao_do_projeto() >= versao_antes);
    let feito = s
        .confirmar_importacao_do_arquiteto(&imp, &dados())
        .expect("importa depois da recusa");
    assert!(feito.remessa.is_some());
    assert!(s.desfazer().is_some());
    assert!(!s.pode_desfazer());
    assert!(s.projeto() == &antes);
}

#[test]
fn arquivo_a_50_km_da_origem_guarda_o_contorno_nas_coordenadas_do_arquivo() {
    let mut s = Sessao::nova();
    let id = importar(&mut s, CUBO_LONGE, "longe.obj");
    let indice = s.indice_da_remessa(id).expect("índice");
    let x_min = indice
        .blocos
        .iter()
        .flat_map(|b| b.contorno.iter())
        .map(|p| p.x)
        .fold(f64::INFINITY, f64::min);
    assert!((x_min - 50_000_000.0).abs() <= 0.5, "x mínimo: {x_min}");
    let r = s.projeto().remessas().obter(id).expect("remessa");
    // A malha guardada é centrada (x de -150 a 150 mm): malha + deslocamento = arquivo original.
    assert!(
        (x_min - r.deslocamento.x + 150.0).abs() <= 0.5,
        "x mínimo da malha: {}",
        x_min - r.deslocamento.x
    );
}

const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0, //
];

/// Os oito vértices e as doze faces de uma caixa de 300 mm (inventada).
const VERTICES_DA_CAIXA: [[f64; 3]; 8] = [
    [0.0, 0.0, 0.0],
    [300.0, 0.0, 0.0],
    [300.0, 300.0, 0.0],
    [0.0, 300.0, 0.0],
    [0.0, 0.0, 300.0],
    [300.0, 0.0, 300.0],
    [300.0, 300.0, 300.0],
    [0.0, 300.0, 300.0],
];
const FACES_DA_CAIXA: [[usize; 3]; 12] = [
    [0, 3, 2],
    [0, 2, 1],
    [4, 5, 6],
    [4, 6, 7],
    [0, 1, 5],
    [0, 5, 4],
    [2, 3, 7],
    [2, 7, 6],
    [0, 4, 7],
    [0, 7, 3],
    [1, 2, 6],
    [1, 6, 5],
];

/// A caixa como GLB (o arquivo que uma decoração comum traz).
fn glb_da_caixa() -> Vec<u8> {
    let triangulos = FACES_DA_CAIXA
        .iter()
        .map(|f| Triangulo {
            posicoes: [
                VERTICES_DA_CAIXA[f[0]],
                VERTICES_DA_CAIXA[f[1]],
                VERTICES_DA_CAIXA[f[2]],
            ],
            uvs: None,
            material: None,
            uv_para_veio: true,
        })
        .collect();
    let bruta = CenaBruta {
        formato: Formato::Glb,
        nos: vec![NoBruto {
            nome: Some("Caixa".into()),
            filhos: vec![],
            matriz_local: IDENTIDADE,
            malha: Some(0),
            extras: None,
        }],
        raizes: vec![0],
        malhas: vec![Malha {
            nome: Some("MalhaCaixa".into()),
            triangulos,
            extras: None,
        }],
        materiais: vec![],
        texturas: vec![],
        mm_por_unidade: 1.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Y,
        avisos: vec![],
        ocorrencias: vec![],
        gerador: Some("TesteEditor".into()),
        extras: None,
    };
    let cena = montar(bruta, &Opcoes::default()).expect("montar a caixa");
    escrever_glb(&cena).expect("escrever o GLB")
}

/// A mesma caixa em OBJ, com `ruido` mm somado (x e z) e subtraído (y) em cada vértice.
fn obj_da_caixa(ruido: f64) -> String {
    let mut obj = String::from("o Caixa\n");
    for v in VERTICES_DA_CAIXA {
        obj.push_str(&format!(
            "v {} {} {}\n",
            v[0] + ruido,
            v[1] - ruido,
            v[2] + ruido
        ));
    }
    for f in FACES_DA_CAIXA {
        obj.push_str(&format!("f {} {} {}\n", f[0] + 1, f[1] + 1, f[2] + 1));
    }
    obj
}

/// O recurso da malha `m`.
fn recurso_da_malha(s: &Sessao, m: Id<modelo::ObjetoMalha>) -> Id<Recurso> {
    s.projeto().malhas().obter(m).expect("malha").recurso
}

#[test]
fn controle_duas_importacoes_comuns_dao_um_recurso_so() {
    // Controle: se isto falhar, o fixture não serve para provar o reaproveitamento por geometria.
    let mut s = Sessao::nova();
    let a = s
        .importar_decoracao(&glb_da_caixa(), "caixa.glb", &SemRecursos)
        .expect("glb");
    let b = s
        .importar_decoracao(
            obj_da_caixa(0.001).as_bytes(),
            "caixa-ruido.obj",
            &SemRecursos,
        )
        .expect("obj");
    assert_eq!(s.projeto().recursos().iter().count(), 1, "controle");
    assert_eq!(recurso_da_malha(&s, a), recurso_da_malha(&s, b));
}

#[test]
fn remessa_de_geometria_ja_decoracao_comum_usa_recurso_proprio() {
    let mut s = Sessao::nova();
    let deco = s
        .importar_decoracao(&glb_da_caixa(), "caixa.glb", &SemRecursos)
        .expect("decoração comum");
    let id = importar(&mut s, &obj_da_caixa(0.0), "arquiteto.obj");
    assert_ne!(
        recurso_da_malha(&s, deco),
        recurso_da_malha(&s, malha_da_remessa(&s, id)),
        "a remessa não reaproveita por geometria"
    );
}

#[test]
fn importacao_comum_depois_da_remessa_reaproveita_a_decoracao_comum() {
    let mut s = Sessao::nova();
    let a = s
        .importar_decoracao(&glb_da_caixa(), "caixa.glb", &SemRecursos)
        .expect("decoração comum");
    let id = importar(&mut s, &obj_da_caixa(0.0), "arquiteto.obj");
    let b = recurso_da_malha(&s, malha_da_remessa(&s, id));
    let c = s
        .importar_decoracao(
            obj_da_caixa(0.001).as_bytes(),
            "caixa-comum.obj",
            &SemRecursos,
        )
        .expect("importação comum");
    let recurso_c = recurso_da_malha(&s, c);
    assert!(
        [recurso_da_malha(&s, a), b].contains(&recurso_c),
        "a importação comum reaproveita um recurso de geometria igual"
    );
    assert_eq!(
        s.projeto().recursos().iter().count(),
        3,
        "glb da decoração, glb da remessa e índice"
    );
}

#[test]
fn arquivo_sem_peca_3d_e_recusado_sem_mexer_no_projeto() {
    // Um OBJ só com vértices abre, mas não tem peça: o índice sai vazio e a importação é recusada.
    let mut s = Sessao::nova();
    let antes = s.projeto().clone();
    let selecao_antes = s.selecao().clone();
    let vazio = "o Vazio\nv 0 0 0\nv 300 0 0\nv 0 300 0\n";
    let imp = s
        .preparar_importacao(vazio.as_bytes(), "vazio.obj", &SemRecursos)
        .expect("o arquivo abre");
    let erro = s
        .confirmar_importacao_do_arquiteto(&imp, &dados())
        .expect_err("recusado");
    assert!(
        matches!(&erro, ErroImportar::IndiceDeBlocos(m) if m == "o arquivo não tem nenhuma peça 3D"),
        "{erro:?}"
    );
    assert!(s.projeto() == &antes);
    assert!(!s.pode_desfazer());
    assert!(s.selecao() == &selecao_antes);
}
