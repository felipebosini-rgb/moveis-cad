//! Testes do projeto do arquiteto (remessa) no pacote `editor`: importar, desfazer, refazer, salvar e
//! reabrir. O arquivo do exemplo é um cubo em OBJ inventado.

use std::collections::BTreeMap;
use std::sync::Arc;

use editor::{AvisoAoAbrir, DadosDaRemessa, ErroImportar, Sessao};
use importador::candidatas::Triangulo;
use importador::cena::{CenaBruta, Eixo, Formato, Malha, NoBruto, montar};
use importador::escrita_glb::escrever_glb;
use importador::recursos::SemRecursos;
use importador::{Cena, Opcoes};
use serde_json::json;

#[path = "../../importador/tests/collada_comum/mod.rs"]
mod collada_comum;

use modelo::{Id, Recurso, Remessa};

type Mat = [f64; 16];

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
    s.tirar_do_arquiteto(id, editor::sessao::TirarDoArquiteto::SoODesenho)
        .expect("tirar o desenho");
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

/// Um modelo livre vazio em edição: a caixa de 600 mm entra, o modo abre, e uma seleção que cobre a vista
/// inteira apaga tudo o que tem dentro (o objeto fica no projeto, sem peça).
fn sessao_com_modelo_livre_vazio_em_edicao() -> (Sessao, Id<modelo::ObjetoLivre>) {
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 800.0);
    let id = s.inserir_modelo_livre().expect("inserir o modelo livre");
    s.enquadrar_selecao();
    s.entrar_na_edicao_livre(id)
        .expect("entrar no modo de edição");
    s.selecionar_caixa_na_edicao(
        (0.0, 0.0),
        (1000.0, 800.0),
        editor::Modificadores::default(),
    );
    s.apagar_escolhidos_livres();
    assert_eq!(s.editando_livre(), Some(id), "o modo continua aberto");
    let g = &s
        .projeto()
        .modelos_livres()
        .obter(id)
        .expect("modelo")
        .geometria;
    assert!(
        ["faces", "edges", "vertices", "instances"]
            .iter()
            .all(|k| g.secoes.get(*k).is_none_or(|sec| sec.elementos() == 0)),
        "o modelo ficou vazio"
    );
    (s, id)
}

#[test]
fn importar_do_arquiteto_com_modelo_livre_vazio_em_edicao_desfazer_uma_vez_nao_deixa_modelo_livre()
{
    let (mut s, _id) = sessao_com_modelo_livre_vazio_em_edicao();
    importar(&mut s, CUBO, "arquiteto.obj");
    assert!(s.desfazer().is_some(), "a importação desfaz");
    assert!(
        s.projeto().modelos_livres().is_empty(),
        "não há modelo livre no projeto depois de um desfazer"
    );
}

#[test]
fn importar_recusado_com_modelo_livre_vazio_em_edicao_nao_deixa_modelo_livre_vazio() {
    let (mut s, _id) = sessao_com_modelo_livre_vazio_em_edicao();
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
    assert!(
        s.projeto().modelos_livres().is_empty(),
        "depois do erro não há modelo livre vazio no projeto"
    );
}

/// A caixa de `CUBO` (OBJ, Y para cima) deslocada `dx`, `dy`, `dz` mm nos eixos do arquivo.
fn obj_da_caixa_em(dx: f64, dy: f64, dz: f64) -> String {
    let mut obj = String::from("o Canto\n");
    for v in VERTICES_DA_CAIXA {
        obj.push_str(&format!("v {} {} {}\n", v[0] + dx, v[1] + dy, v[2] + dz));
    }
    for f in FACES_DA_CAIXA {
        obj.push_str(&format!("f {} {} {}\n", f[0] + 1, f[1] + 1, f[2] + 1));
    }
    obj
}

/// Conta à mão. Arquivo OBJ (Y para cima): ponto do projeto = (x, −z, y). A caixa vai de x 50 000 000 a
/// 50 000 300, de y 20 000 000 a 20 000 300 e de z 70 000 000 a 70 000 300 (mm). No projeto:
/// X de 50 000 000 a 50 000 300; Y de −70 000 300 a −70 000 000; Z de 20 000 000 a 20 000 300.
/// O centro da caixa (o deslocamento do B07): X 50 000 150, Y −70 000 150, Z 20 000 150. A malha guarda a
/// caixa centrada (−150 a 150 nos três eixos), e malha + deslocamento dá o contorno do índice.
#[test]
fn arquivo_a_50_km_em_tres_eixos_guarda_planta_altura_e_deslocamento_no_projeto() {
    let mut s = Sessao::nova();
    let obj = obj_da_caixa_em(50_000_000.0, 20_000_000.0, 70_000_000.0);
    let id = importar(&mut s, &obj, "longe3.obj");
    let indice = s.indice_da_remessa(id).expect("índice");
    assert_eq!(indice.blocos.len(), 1, "uma peça");
    let bloco = &indice.blocos[0];
    let min_x = bloco
        .contorno
        .iter()
        .map(|p| p.x)
        .fold(f64::INFINITY, f64::min);
    let max_x = bloco
        .contorno
        .iter()
        .map(|p| p.x)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_y = bloco
        .contorno
        .iter()
        .map(|p| p.y)
        .fold(f64::INFINITY, f64::min);
    let max_y = bloco
        .contorno
        .iter()
        .map(|p| p.y)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!((min_x - 50_000_000.0).abs() <= 0.5, "x mínimo: {min_x}");
    assert!((max_x - 50_000_300.0).abs() <= 0.5, "x máximo: {max_x}");
    assert!((min_y + 70_000_300.0).abs() <= 0.5, "y mínimo: {min_y}");
    assert!((max_y + 70_000_000.0).abs() <= 0.5, "y máximo: {max_y}");
    assert!(
        (bloco.z_min - 20_000_000.0).abs() <= 0.5,
        "z mínimo: {}",
        bloco.z_min
    );
    assert!(
        (bloco.z_max - 20_000_300.0).abs() <= 0.5,
        "z máximo: {}",
        bloco.z_max
    );
    let r = s.projeto().remessas().obter(id).expect("remessa");
    assert!(
        (r.deslocamento.x - 50_000_150.0).abs() <= 0.5,
        "dx: {}",
        r.deslocamento.x
    );
    assert!(
        (r.deslocamento.y + 70_000_150.0).abs() <= 0.5,
        "dy: {}",
        r.deslocamento.y
    );
    assert!(
        (r.deslocamento.z - 20_000_150.0).abs() <= 0.5,
        "dz: {}",
        r.deslocamento.z
    );
    // Malha centrada (−150 a 150) + deslocamento = contorno, nos três eixos.
    assert!((min_x - r.deslocamento.x + 150.0).abs() <= 0.5);
    assert!((max_y - r.deslocamento.y - 150.0).abs() <= 0.5);
    assert!((bloco.z_min - r.deslocamento.z + 150.0).abs() <= 0.5);
}

#[test]
fn indice_do_arquiteto_e_calculado_uma_vez_e_refeito_ao_trocar_a_unidade() {
    let mut s = Sessao::nova();
    let mut imp = s
        .preparar_importacao(CUBO.as_bytes(), "arquiteto.obj", &SemRecursos)
        .expect("preparar");
    let primeiro = imp.indice_do_arquiteto().expect("índice");
    let segundo = imp.indice_do_arquiteto().expect("índice");
    assert!(
        Arc::ptr_eq(&primeiro, &segundo),
        "a segunda chamada devolve o guardado"
    );
    imp.definir_unidade(1000.0).expect("trocar a unidade");
    let depois = imp.indice_do_arquiteto().expect("índice");
    assert!(
        !Arc::ptr_eq(&primeiro, &depois),
        "trocar a unidade refaz o índice"
    );
    // Cubo de 300 unidades a 1000 mm por unidade: o contorno vai de 0 a 300.000 mm em X.
    let x_max = depois.indice.blocos[0]
        .contorno
        .iter()
        .map(|p| p.x)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!((x_max - 300_000.0).abs() <= 0.5, "x máximo: {x_max}");
}

/// Importa `bytes` (um arquivo binário ou de texto) como remessa e devolve o id dela.
fn importar_bytes(s: &mut Sessao, bytes: &[u8], nome: &str) -> Id<Remessa> {
    let imp = s
        .preparar_importacao(bytes, nome, &SemRecursos)
        .expect("preparar");
    s.confirmar_importacao_do_arquiteto(&imp, &dados())
        .expect("importar do arquiteto")
        .remessa
        .expect("remessa criada")
}

/// Aplica uma matriz (coluna-maior, 4x4) a um ponto.
fn aplica(m: &Mat, p: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|r| m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r])
}

/// O ponto da cena (mm, no eixo do arquivo) no projeto (Z para cima): Y para cima vira (x, −z, y).
fn para_projeto(p: [f64; 3], eixo: Eixo) -> [f64; 3] {
    match eixo {
        Eixo::Y => [p[0], -p[2], p[1]],
        _ => p,
    }
}

/// Caixa, no projeto (mm, com o deslocamento), dos triângulos do nó `raiz` e dos descendentes dele.
fn caixa_da_subarvore(cena: &Cena, raiz: usize, d: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut pilha = vec![raiz];
    while let Some(i) = pilha.pop() {
        let no = &cena.nos[i];
        // O nó oculto e os descendentes dele não entram na caixa (nem no índice).
        let oculto = no
            .extras
            .as_ref()
            .and_then(|e| e.get("skp"))
            .and_then(|s| s.get("visivel"))
            .and_then(serde_json::Value::as_bool)
            == Some(false);
        if oculto {
            continue;
        }
        if let Some(malha) = no.malha.and_then(|m| cena.malhas.get(m)) {
            for tri in &malha.triangulos {
                for p in tri.posicoes {
                    let w = aplica(&no.matriz_global, p);
                    let mm = w.map(|c| c * cena.mm_por_unidade);
                    let q = para_projeto(mm, cena.eixo_para_cima);
                    for k in 0..3 {
                        let v = q[k] + d[k];
                        min[k] = min[k].min(v);
                        max[k] = max[k].max(v);
                    }
                }
            }
        }
        pilha.extend(no.filhos.iter().copied());
    }
    (min, max)
}

/// Confere cada bloco do índice com a cena guardada: o nó `bloco.no` tem o mesmo nome, e o contorno (X e Y) e
/// `z_min`/`z_max` batem com a caixa dos triângulos do nó e dos descendentes, a 0,5 mm, contando o deslocamento
/// da remessa. Devolve os nomes dos blocos conferidos.
fn conferir_blocos(s: &Sessao, id: Id<Remessa>, cena: &Cena) -> Vec<String> {
    let indice = s.indice_da_remessa(id).expect("índice");
    let d = s
        .projeto()
        .remessas()
        .obter(id)
        .expect("remessa")
        .deslocamento;
    let d = [d.x, d.y, d.z];
    let mut nomes = Vec::new();
    for bloco in &indice.blocos {
        let no = &cena.nos[bloco.no as usize];
        assert_eq!(no.nome.as_deref().unwrap_or(""), bloco.nome);
        let (min, max) = caixa_da_subarvore(cena, bloco.no as usize, d);
        let xs = || bloco.contorno.iter().map(|p| p.x);
        let ys = || bloco.contorno.iter().map(|p| p.y);
        let antes = |v: f64, esperado: f64, nome: &str| {
            assert!(
                (v - esperado).abs() <= 0.5,
                "{}: {nome} é {v} e a caixa dá {esperado}",
                bloco.nome
            );
        };
        antes(xs().fold(f64::INFINITY, f64::min), min[0], "x mínimo");
        antes(xs().fold(f64::NEG_INFINITY, f64::max), max[0], "x máximo");
        antes(ys().fold(f64::INFINITY, f64::min), min[1], "y mínimo");
        antes(ys().fold(f64::NEG_INFINITY, f64::max), max[1], "y máximo");
        antes(bloco.z_min, min[2], "z mínimo");
        antes(bloco.z_max, max[2], "z máximo");
        nomes.push(bloco.nome.clone());
    }
    nomes
}

/// Uma caixa de `lado` mm (a de `VERTICES_DA_CAIXA`, escalada) como triângulos.
fn caixa_de_lado(lado: f64) -> Vec<Triangulo> {
    FACES_DA_CAIXA
        .iter()
        .map(|f| Triangulo {
            posicoes: [0, 1, 2].map(|k| VERTICES_DA_CAIXA[f[k]].map(|c| c * lado / 300.0)),
            uvs: None,
            material: None,
            uv_para_veio: true,
        })
        .collect()
}

fn no_bruto(nome: &str, filhos: Vec<usize>, matriz: Mat, malha: Option<usize>) -> NoBruto {
    NoBruto {
        nome: Some(nome.into()),
        filhos,
        matriz_local: matriz,
        malha,
        extras: None,
    }
}

fn translacao(x: f64, y: f64, z: f64) -> Mat {
    let mut m = IDENTIDADE;
    m[12] = x;
    m[13] = y;
    m[14] = z;
    m
}

/// GLB com grupo raiz "Grupo", filhos "Gaveta" (malha), "Vazio" (sem malha, entre os dois) e "Porta" (malha),
/// e o neto "Puxador" (malha) dentro da "Porta". Medidas em mm: Gaveta 300 mm, Porta 600 mm, Puxador 100 mm.
fn glb_com_grupo_vazio_e_neto() -> Vec<u8> {
    let nos = vec![
        no_bruto("Grupo", vec![1, 2, 3], IDENTIDADE, None),
        no_bruto("Gaveta", vec![], translacao(1000.0, 0.0, 0.0), Some(0)),
        no_bruto("Vazio", vec![], translacao(1500.0, 0.0, 0.0), None),
        no_bruto("Porta", vec![4], translacao(0.0, 2000.0, 0.0), Some(1)),
        no_bruto("Puxador", vec![], translacao(100.0, 100.0, 100.0), Some(2)),
    ];
    let malha = |lado: f64| Malha {
        nome: None,
        triangulos: caixa_de_lado(lado),
        extras: None,
    };
    let bruta = CenaBruta {
        formato: Formato::Glb,
        nos,
        raizes: vec![0],
        malhas: vec![malha(300.0), malha(600.0), malha(100.0)],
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
    let cena = montar(bruta, &Opcoes::default()).expect("montar a cena");
    escrever_glb(&cena).expect("escrever o GLB")
}

#[test]
fn bloco_com_filhos_vazio_e_neto_confere_nome_e_caixa_antes_e_depois_de_reabrir() {
    let mut s = Sessao::nova();
    let glb = glb_com_grupo_vazio_e_neto();
    let id = importar_bytes(&mut s, &glb, "bloco.glb");
    let cena = s
        .cenas_importadas()
        .values()
        .next()
        .expect("cena guardada")
        .clone();
    let nomes = conferir_blocos(&s, id, &cena);
    assert_eq!(
        nomes,
        vec!["Grupo", "Gaveta", "Porta", "Puxador"],
        "o nó vazio não é bloco"
    );
    // Depois de salvar e reabrir: o mesmo índice, conferido com a mesma cena.
    let projeto = s.projeto().clone();
    let recursos = recursos_do_arquivo(&s);
    let (s2, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "{avisos:?}");
    let cena2 = s2
        .cenas_importadas()
        .values()
        .next()
        .expect("a cena guardada volta ao reabrir")
        .as_ref()
        .clone();
    assert_eq!(conferir_blocos(&s2, id, &cena2), nomes);
}

/// Collada Z para cima com uma caixa de 0,3 m a partir de (1, 2, 3) m (copiado de `tests/importacao.rs`).
fn collada_com_asset(asset: &str) -> String {
    use collada_comum::{Primitiva, cena_com, documento, geometria};
    documento(
        asset,
        &format!(
            "<library_geometries>{}</library_geometries>{}",
            geometria(
                "p",
                &[([1.0, 2.0, 3.0], [0.3, 0.3, 0.3])],
                Primitiva::Triangulos,
                None
            ),
            cena_com("<node id=\"n\" name=\"Caixa\"><instance_geometry url=\"#p\"/></node>")
        ),
    )
}

#[test]
fn collada_z_para_cima_o_ponto_do_projeto_e_x_y_z() {
    // Conta à mão: 1 m = 1000 mm e Z para cima, então a caixa vai de X 1000 a 1300, Y 2000 a 2300 e Z 3000 a 3300.
    let mut s = Sessao::nova();
    let xml = collada_com_asset("<up_axis>Z_UP</up_axis>");
    let id = importar_bytes(&mut s, xml.as_bytes(), "caixa.dae");
    let indice = s.indice_da_remessa(id).expect("índice");
    let bloco = &indice.blocos[0];
    let x_min = bloco
        .contorno
        .iter()
        .map(|p| p.x)
        .fold(f64::INFINITY, f64::min);
    let y_min = bloco
        .contorno
        .iter()
        .map(|p| p.y)
        .fold(f64::INFINITY, f64::min);
    assert!((x_min - 1000.0).abs() <= 0.5, "x mínimo: {x_min}");
    assert!((y_min - 2000.0).abs() <= 0.5, "y mínimo: {y_min}");
    assert!(
        (bloco.z_min - 3000.0).abs() <= 0.5,
        "z mínimo: {}",
        bloco.z_min
    );
    assert!(
        (bloco.z_max - 3300.0).abs() <= 0.5,
        "z máximo: {}",
        bloco.z_max
    );
    let cena = s
        .cenas_importadas()
        .values()
        .next()
        .expect("cena guardada")
        .clone();
    assert_eq!(conferir_blocos(&s, id, &cena), vec!["Caixa"]);
}

/// Um GLB montado à mão (sem `escrever_glb`, que descarta os ocultos). Grupo "Grupo" com os filhos "Oculto"
/// (`extras.skp.visivel = false`, com malha e o filho "Filho do oculto"), "Gaveta", "Vazio" (sem malha) e
/// "Porta", que tem o neto "Puxador". Medidas em metros (glTF): Gaveta 0,3, Porta 0,6, Puxador 0,1 e oculto 0,15.
fn glb_com_oculto_montado_a_mao() -> Vec<u8> {
    let mut bin: Vec<u8> = Vec::new();
    let mut views = Vec::new();
    let mut accessors = Vec::new();
    let mut meshes = Vec::new();
    for (i, lado) in [0.3_f64, 0.6, 0.1, 0.15].into_iter().enumerate() {
        let pos = bin.len();
        for v in VERTICES_DA_CAIXA {
            for c in v {
                bin.extend_from_slice(&((c * lado / 300.0) as f32).to_le_bytes());
            }
        }
        let idx = bin.len();
        for f in FACES_DA_CAIXA {
            for k in f {
                bin.extend_from_slice(&(k as u16).to_le_bytes());
            }
        }
        let (v, a) = (2 * i, 2 * i + 1);
        views.push(json!({"buffer": 0, "byteOffset": pos, "byteLength": 96, "target": 34962}));
        views.push(json!({"buffer": 0, "byteOffset": idx, "byteLength": 72, "target": 34963}));
        accessors.push(json!({
            "bufferView": v, "componentType": 5126, "count": 8, "type": "VEC3",
            "min": [0.0, 0.0, 0.0], "max": [lado, lado, lado]
        }));
        accessors
            .push(json!({"bufferView": a, "componentType": 5123, "count": 36, "type": "SCALAR"}));
        meshes.push(json!({"primitives": [{"attributes": {"POSITION": v}, "indices": a}]}));
    }
    let nodes = json!([
        {"name": "Grupo", "children": [1, 2, 3, 4]},
        {"name": "Oculto", "mesh": 3, "children": [5], "translation": [5.0, 0.0, 0.0],
         "extras": {"skp": {"visivel": false}}},
        {"name": "Gaveta", "mesh": 0, "translation": [1.0, 0.0, 0.0]},
        {"name": "Vazio", "translation": [1.5, 0.0, 0.0]},
        {"name": "Porta", "mesh": 1, "children": [6], "translation": [0.0, 2.0, 0.0]},
        // `extras.skp.visivel` é a visibilidade efetiva, já herdada do pai: o filho de um oculto também
        // vem com `visivel: false` (ver `crates/leitor_skp/src/conversao.rs`, seção "Visibilidade").
        {"name": "Filho do oculto", "mesh": 3, "translation": [0.0, 0.0, 0.5],
         "extras": {"skp": {"visivel": false}}},
        {"name": "Puxador", "mesh": 2, "translation": [0.1, 0.1, 0.1]}
    ]);
    let doc = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": nodes,
        "meshes": meshes,
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": bin.len()}]
    });
    let mut js = serde_json::to_vec(&doc).expect("json");
    while !js.len().is_multiple_of(4) {
        js.push(b' ');
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let total = 12 + 8 + js.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total as u32).to_le_bytes());
    glb.extend_from_slice(&(js.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(&js);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"BIN\0");
    glb.extend_from_slice(&bin);
    glb
}

#[test]
fn no_oculto_montado_a_mao_fica_fora_do_indice_e_o_resto_confere_antes_e_depois_de_reabrir() {
    let mut s = Sessao::nova();
    let glb = glb_com_oculto_montado_a_mao();
    let id = importar_bytes(&mut s, &glb, "oculto.glb");
    let cena = s
        .cenas_importadas()
        .values()
        .next()
        .expect("cena guardada")
        .as_ref()
        .clone();
    let nomes = conferir_blocos(&s, id, &cena);
    assert_eq!(
        nomes,
        vec!["Grupo", "Gaveta", "Porta", "Puxador"],
        "o oculto e o filho dele ficam de fora do índice"
    );
    let projeto = s.projeto().clone();
    let recursos = recursos_do_arquivo(&s);
    let (s2, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "{avisos:?}");
    let cena2 = s2
        .cenas_importadas()
        .values()
        .next()
        .expect("a cena guardada volta ao reabrir")
        .as_ref()
        .clone();
    assert_eq!(conferir_blocos(&s2, id, &cena2), nomes);
}

#[test]
fn limpar_textos_troca_tabulacao_e_retorno_por_espaco_e_corta_por_caracteres() {
    let de_quem = format!("Ação\tMarcenaria\u{7}{}", "á".repeat(300));
    let observacao = format!("linha 1\r\n\tlinha 2\u{7}{}", "ç".repeat(2000));
    let (q, o, cortou) = DadosDaRemessa::limpar_textos(&de_quem, &observacao);
    assert_eq!(q.chars().count(), modelo::MAX_CARACTERES_DA_PESSOA);
    assert!(q.starts_with("Ação Marcenaria"), "{q}");
    assert!(!q.chars().any(char::is_control));
    assert_eq!(o.chars().count(), modelo::MAX_CARACTERES_DO_TEXTO_DA_PONTE);
    assert!(o.starts_with("linha 1\n linha 2"), "{o}");
    assert!(cortou, "passou do limite");
}

#[test]
fn limpar_textos_tabulacao_e_retorno_nao_contam_como_corte() {
    let (q, o, cortou) = DadosDaRemessa::limpar_textos("Ana\tSilva\r\nJr", "a\r\nb\tc");
    assert_eq!(q, "Ana Silva Jr");
    assert_eq!(o, "a\nb c");
    assert!(!cortou);
}
