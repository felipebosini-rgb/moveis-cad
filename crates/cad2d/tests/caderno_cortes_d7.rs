//! Cortes do caderno (D7, PR 9a item 3): um corte em cada direção por nível (T1 da 3ª revisão do
//! PR 142). O corte da escada segue o lance dela; o outro é perpendicular a ele.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{OpcoesDoCaderno, gerar};
use modelo::{DefinicaoDeVista, TipoDaVista};

/// Os cortes do plano (nome, de, ate) na ordem em que o caderno os monta.
fn cortes(plano: &cad2d::caderno::PlanoDoCaderno) -> Vec<(String, f64, f64, f64, f64)> {
    plano
        .vistas
        .iter()
        .filter_map(|v| match &v.definicao {
            DefinicaoDeVista {
                nome,
                tipo: TipoDaVista::Corte { de, ate, .. },
                ..
            } => Some((nome.clone(), de.x, de.y, ate.x, ate.y)),
            _ => None,
        })
        .collect()
}

#[test]
fn cortes_da_casa_um_em_cada_direcao_com_a_escada_e_o_meio_do_lance() {
    let casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let cs = cortes(&plano);
    assert_eq!(cs.len(), 4, "AA e BB em cada um dos 2 níveis: {cs:?}");

    let ache = |nome: &str| {
        cs.iter()
            .find(|c| c.0 == nome)
            .unwrap_or_else(|| panic!("corte {nome} ausente: {cs:?}"))
            .clone()
    };
    // Escada reta em Y, em x = 1200, de y = 1500 a 5000 (1000 mm de largura). A casa não tem janela
    // numa parede paralela a ela (as janelas estão nas fachadas sul e norte, no sentido do X), então
    // o BB cruza o meio do lance: horizontal, em y = 3250. O AA segue a escada, em x = 1200.
    for sufixo in ["Térreo", "Superior"] {
        let aa = ache(&format!("Corte AA - {sufixo}"));
        let bb = ache(&format!("Corte BB - {sufixo}"));
        assert_eq!(
            (aa.1, aa.3),
            (1200.0, 1200.0),
            "AA do {sufixo} segue a escada: {aa:?}"
        );
        assert!(
            aa.2.min(aa.4) <= 1500.0 && aa.2.max(aa.4) >= 5000.0,
            "AA do {sufixo} atravessa a escada inteira: {aa:?}"
        );
        assert_eq!(
            (bb.2, bb.4),
            (3250.0, 3250.0),
            "BB do {sufixo} cruza o meio do lance: {bb:?}"
        );
        assert!(
            bb.1.min(bb.3) < 0.0 && bb.1.max(bb.3) > 6000.0,
            "BB do {sufixo} atravessa o prédio: {bb:?}"
        );
    }
}
