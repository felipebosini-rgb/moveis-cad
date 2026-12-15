//! Cortes do caderno (D7, PR 9a item 3): no mínimo um corte em cada direção por nível, cada um
//! passando pela escada do nível e pela maior janela dele (não pelo meio da caixa).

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
fn cortes_da_casa_passam_pela_escada_e_pela_maior_janela() {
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
    // Escada reta em x = 1200, de y = 1500 a 5000 (1000 mm de largura, eixo em x = 1200). A maior
    // janela do térreo tem 1500 mm, na fachada sul (x = 5950) ou na norte (x = 5750): empate, vale a
    // de menor Id. R13: o corte que passa pela escada corre ao longo dela, pelo eixo (x = 1200), e
    // atravessa a escada inteira. Ele não é mais o horizontal no centro dos vértices (y = 3250).
    let aa_t = ache("Corte AA - Térreo");
    let x_bb = ache("Corte BB - Térreo").1;
    assert_eq!(
        (aa_t.1, aa_t.3),
        (1200.0, 1200.0),
        "AA do térreo corre pelo eixo da escada"
    );
    assert!(
        aa_t.2.min(aa_t.4) <= 1500.0 && aa_t.2.max(aa_t.4) >= 5000.0,
        "AA do térreo atravessa a escada inteira: {aa_t:?}"
    );
    assert!(
        x_bb == 5950.0 || x_bb == 5750.0,
        "BB do térreo passa pelo centro de uma das janelas de 1500 mm: {x_bb}"
    );

    // Superior: a maior janela é a de 1500 mm da fachada sul, centro em x = 1950. O AA segue a escada.
    let aa_s = ache("Corte AA - Superior");
    let x_bb_s = ache("Corte BB - Superior").1;
    assert_eq!(
        (aa_s.1, aa_s.3),
        (1200.0, 1200.0),
        "AA do superior corre pelo eixo da escada"
    );
    assert_eq!(x_bb_s, 1950.0, "BB do superior passa pela maior janela");

    // Escada reta em Y: os dois cortes da casa são verticais (x constante), e cada um atravessa o prédio.
    for (nome, de_x, de_y, ate_x, ate_y) in &cs {
        assert_eq!(de_x, ate_x, "{nome} é vertical");
        assert_ne!(de_y, ate_y, "{nome} atravessa o prédio");
    }
}
