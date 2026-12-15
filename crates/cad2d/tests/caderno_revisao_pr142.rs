//! Testes das correções da revisão Opus do PR 142 (D7, parte 1). Um bloco por achado (R1..R16).

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{OpcoesDoCaderno, aplicar, gerar, pendencias};
use cad2d::prancha::gerar_documentos_da_vista;
use cad2d::vistas::LimitesDaVista;
use modelo::{Forma2D, Id, Projeto, TipoDaVista};

/// Os textos de um documento, na ordem em que foram desenhados.
fn textos_do_documento(doc: &modelo::Documento2D) -> Vec<String> {
    doc.modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            Forma2D::TextoMultilinha(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect()
}

/// A vista do projeto com esse nome (a primeira).
fn vista_com_nome(p: &Projeto, nome: &str) -> Id<modelo::DefinicaoDeVista> {
    p.vistas()
        .iter()
        .find(|(_, d)| d.nome == nome)
        .map(|(id, _)| id)
        .unwrap_or_else(|| panic!("vista {nome:?} não existe"))
}

/// R1: sem módulo de piso no modelo, não há pendência `modulo_piso`: ela trancava o PDF final sem
/// como ser resolvida. A casa-teste fica só com as pendências de verdade (caimento, 3 alturas de
/// ponto, piso e forro do Banheiro Superior).
#[test]
fn r1_nao_ha_pendencia_de_modulo_de_piso() {
    let casa = casa_d7::montar_casa_d7();
    let pends = pendencias(&casa.projeto);
    let mut campos: Vec<&str> = pends.iter().map(|p| p.campo.as_str()).collect();
    campos.sort_unstable();
    assert_eq!(
        campos,
        vec![
            "aguas[3].caimento",
            "altura",
            "altura",
            "altura",
            "forro",
            "piso"
        ],
        "pendências da casa-teste"
    );
}

/// R1: cada nível com cômodos ganha uma "Planta de piso" com o acabamento de piso escrito em cada
/// cômodo; o cômodo sem piso sai como "A DEFINIR". Não tira o módulo do texto do acabamento.
#[test]
fn r1_planta_de_piso_por_nivel_com_o_acabamento_escrito() {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let nomes: Vec<&str> = plano.pranchas.iter().map(|p| p.nome.as_str()).collect();
    let pos_piso = nomes
        .iter()
        .position(|n| *n == "Planta de piso - Térreo")
        .expect("prancha de piso do térreo");
    let pos_forro = nomes
        .iter()
        .position(|n| *n == "Forro - Térreo")
        .expect("prancha de forro do térreo");
    assert!(
        pos_piso < pos_forro,
        "piso vem antes do forro (ordem do D7)"
    );
    assert!(nomes.contains(&"Planta de piso - Superior"));

    aplicar(&mut casa.projeto, &plano).expect("aplicar caderno");

    let id_t = vista_com_nome(&casa.projeto, "Planta de piso - Térreo");
    let doc_t = gerar_documentos_da_vista(&casa.projeto, id_t, LimitesDaVista::default()).gerada;
    let txt_t = textos_do_documento(&doc_t);
    for acab in [
        "Porcelanato 90x90",
        "Porcelanato acetinado",
        "Cerâmica antiderrapante",
    ] {
        assert!(
            txt_t.iter().any(|t| t == acab),
            "acabamento {acab:?} escrito na planta de piso do térreo: {txt_t:?}"
        );
    }

    let id_s = vista_com_nome(&casa.projeto, "Planta de piso - Superior");
    let doc_s = gerar_documentos_da_vista(&casa.projeto, id_s, LimitesDaVista::default()).gerada;
    let txt_s = textos_do_documento(&doc_s);
    assert!(
        txt_s.iter().any(|t| t == "A DEFINIR"),
        "Banheiro Superior sem piso sai como A DEFINIR: {txt_s:?}"
    );
    assert!(txt_s.iter().any(|t| t == "Vinílico amadeirado"));
}

/// R1: a paginação de piso não sai (o módulo é desconhecido), e o motivo fica num aviso do plano.
#[test]
fn r1_paginacao_sem_modulo_vira_aviso() {
    let casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    assert!(
        plano
            .avisos
            .iter()
            .any(|a| a.contains("Paginação de piso") && a.contains("módulo")),
        "aviso da paginação sem módulo: {:?}",
        plano.avisos
    );
    assert!(
        !plano.pranchas.iter().any(|p| p.nome.contains("Paginação")),
        "nenhuma prancha de paginação"
    );
}

/// Confere que o tipo de vista da planta de piso é o de planta (o caderno não cria tipo novo).
#[test]
fn r1_planta_de_piso_e_planta_comum() {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    aplicar(&mut casa.projeto, &plano).expect("aplicar caderno");
    let id = vista_com_nome(&casa.projeto, "Planta de piso - Térreo");
    let def = casa.projeto.obter(id).expect("vista");
    assert!(matches!(def.tipo, TipoDaVista::Planta { .. }));
}
