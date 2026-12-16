//! D7 item 3: a planta de layout sai por nível e só nos níveis que têm móvel; a planta baixa do
//! caderno sai sem os móveis.

#[path = "comum/casa_d7.rs"]
mod casa_d7;
#[allow(dead_code)]
mod comum_vistas;

use std::collections::BTreeMap;

use cad2d::caderno::{OpcoesDoCaderno, aplicar, gerar};
use cad2d::exibicao::OpcoesExibicao;
use cad2d::prancha::gerar_vista;
use cad2d::vistas::LimitesDaVista;
use modelo::{Ambiente, Id, Projeto};

fn ambiente_do_nome(p: &Projeto, nome: &str) -> Id<Ambiente> {
    p.ambientes()
        .iter()
        .find(|(_, a)| a.nome == nome)
        .map(|(id, _)| id)
        .expect("ambiente da casa-teste")
}

/// Um móvel de 600 x 600 x 900 mm no Térreo (a Sala), e nenhum no Superior.
fn casa_com_movel_no_terreo() -> casa_d7::CasaD7 {
    let mut casa = casa_d7::montar_casa_d7();
    let amb = ambiente_do_nome(&casa.projeto, "Pavimento Térreo");
    comum_vistas::movel_em(
        &mut casa.projeto,
        amb,
        "Balcão",
        1000.0,
        1000.0,
        (600.0, 600.0, 900.0),
    );
    casa
}

#[test]
fn layout_so_sai_nos_niveis_que_tem_movel() {
    let casa = casa_com_movel_no_terreo();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let nomes: Vec<&str> = plano.pranchas.iter().map(|p| p.nome.as_str()).collect();
    assert!(
        nomes.contains(&"Layout - Térreo"),
        "layout do Térreo: {nomes:?}"
    );
    assert!(
        !nomes.contains(&"Layout - Superior"),
        "o Superior não tem móvel: {nomes:?}"
    );

    // Sem nenhum móvel, nenhuma planta de layout.
    let sem = casa_d7::montar_casa_d7();
    let plano_sem = gerar(&sem.projeto, &OpcoesDoCaderno::default());
    assert!(
        plano_sem
            .pranchas
            .iter()
            .all(|p| !p.nome.starts_with("Layout")),
        "sem móvel não há layout"
    );
}

#[test]
fn planta_baixa_sai_sem_moveis_e_o_layout_com_eles() {
    let mut casa = casa_com_movel_no_terreo();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let res = aplicar(&mut casa.projeto, &plano).expect("aplicar caderno");
    let mut moveis: BTreeMap<String, usize> = BTreeMap::new();
    for id in &res.vistas_criadas {
        let nome = casa.projeto.obter(*id).expect("vista criada").nome.clone();
        let vista = gerar_vista(
            &casa.projeto,
            *id,
            LimitesDaVista::default(),
            &OpcoesExibicao::default(),
        );
        moveis.insert(nome, vista.moveis);
    }
    assert_eq!(
        moveis.get("Planta - Térreo"),
        Some(&0),
        "planta baixa sem móveis"
    );
    assert_eq!(
        moveis.get("Layout - Térreo"),
        Some(&1),
        "layout com o balcão"
    );
}

/// Cotas da planta baixa de um nível (`Planta - Térreo`) numa casa aplicada.
fn cotas_da_planta_terreo(casa: &mut casa_d7::CasaD7) -> usize {
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let res = aplicar(&mut casa.projeto, &plano).expect("aplicar caderno");
    let id = res
        .vistas_criadas
        .iter()
        .copied()
        .find(|id| {
            casa.projeto
                .obter(*id)
                .is_some_and(|d| d.nome == "Planta - Térreo")
        })
        .expect("planta baixa do Térreo");
    gerar_vista(
        &casa.projeto,
        id,
        LimitesDaVista::default(),
        &OpcoesExibicao::default(),
    )
    .cotas
}

#[test]
fn planta_baixa_sem_moveis_nao_cota_os_moveis() {
    // A planta baixa é a mesma, com ou sem o balcão: as cotas dela não mudam.
    let mut sem = casa_d7::montar_casa_d7();
    let mut com = casa_com_movel_no_terreo();
    assert_eq!(
        cotas_da_planta_terreo(&mut com),
        cotas_da_planta_terreo(&mut sem)
    );
}
