#![cfg(feature = "ifc_leitura")]
//! A importação de IFC na sessão (etapa 2 do leitor de IFC): o IFC do nosso exportador entra
//! numa transação só (um desfazer), a reimportação não duplica nada, e as malhas de referência
//! ganham a cena para a vista 3D.

use std::sync::Mutex;

use editor::{Conversao, Sessao, ler_ifc};

/// Uma leitura de IFC por vez no processo (a vaga da leitura): os testes deste arquivo rodam em
/// paralelo, então a leitura de cada um passa por este trava.
static LEITURA: Mutex<()> = Mutex::new(());

fn converter(bytes: Vec<u8>) -> Conversao {
    let _vaga = LEITURA.lock().unwrap_or_else(|e| e.into_inner());
    ler_ifc(bytes).expect("ler o IFC do exportador")
}

/// O IFC do projeto de exemplo, gerado pelo nosso exportador (perfil de fábrica 0).
fn ifc_do_exemplo() -> Vec<u8> {
    let projeto = editor::exemplo::projeto_de_exemplo();
    let perfil = ifc::perfis_de_fabrica().remove(0);
    let exportacao = ifc::exportar(&projeto, &perfil, 1_796_434_386).expect("exportar o exemplo");
    exportacao.arquivos["modelo.ifc"].clone()
}

#[test]
fn importar_ifc_entra_no_projeto_e_desfaz_de_uma_vez() {
    let conversao = converter(ifc_do_exemplo());
    let mut sessao = Sessao::nova();
    let paredes_antes = sessao.projeto().paredes().len();

    let resumo = sessao
        .aplicar_ifc(&conversao, false, "casa.ifc")
        .expect("aplicar a importação");

    assert_eq!(resumo.paredes, conversao.paredes.len());
    assert_eq!(
        sessao.projeto().paredes().len(),
        paredes_antes + conversao.paredes.len()
    );
    assert!(sessao.pode_desfazer());
    sessao.desfazer();
    assert_eq!(sessao.projeto().paredes().len(), paredes_antes);
}

#[test]
fn reimportar_o_mesmo_ifc_nao_duplica_e_nao_tem_o_que_aplicar() {
    let conversao = converter(ifc_do_exemplo());
    let mut sessao = Sessao::nova();
    sessao
        .aplicar_ifc(&conversao, false, "casa.ifc")
        .expect("primeira importação");
    let paredes = sessao.projeto().paredes().len();
    let malhas = sessao.projeto().malhas().len();

    assert!(conversao.comparar(sessao.projeto()).nada_a_aplicar());
    let resumo = sessao
        .aplicar_ifc(&conversao, true, "casa.ifc")
        .expect("reimportar");

    assert_eq!(resumo.atualizados, 0);
    assert_eq!(sessao.projeto().paredes().len(), paredes);
    assert_eq!(sessao.projeto().malhas().len(), malhas);
}

#[test]
fn malhas_de_referencia_ganham_cena_para_a_vista_3d() {
    let conversao = converter(ifc_do_exemplo());
    let mut sessao = Sessao::nova();
    sessao
        .aplicar_ifc(&conversao, false, "casa.ifc")
        .expect("importar");
    for (_, malha) in sessao.projeto().malhas().iter() {
        assert!(
            sessao
                .cenas_importadas()
                .contains_key(&vista3d::ChaveCena::do_objeto(malha)),
            "a malha {} não tem cena",
            malha.nome
        );
    }
}

#[test]
fn i4_importar_ifc_sai_do_modo_antes_de_agir() {
    // Com o modelo livre em edição e o projeto só para leitura, a importação é recusada, mas o modo sai antes.
    let conversao = converter(ifc_do_exemplo());
    let mut sessao = Sessao::nova();
    sessao.definir_viewport(1000.0, 800.0);
    let id = sessao.inserir_modelo_livre().expect("modelo livre");
    sessao.enquadrar_selecao();
    let cid = sessao
        .cena()
        .id_de(vista3d::ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("o modelo livre está na cena");
    sessao.duplo_clique(cid);
    assert_eq!(sessao.editando_livre(), Some(id));
    sessao.definir_somente_leitura(true);
    let _ = sessao.aplicar_ifc(&conversao, false, "casa.ifc");
    assert_eq!(sessao.editando_livre(), None, "importar IFC sai do modo");
}
