//! Cotas de altura no corte (D7, item 2 do formato 22): peitoril e verga das aberturas cortadas, ligadas
//! à abertura pelo avaliador, e o símbolo de cada nível com a cota absoluta do piso.
//!
//! A casa-teste tem o Térreo (0 mm) e o Superior (3000 mm). No corte do prédio, o símbolo mostra
//! `Térreo (±0,00)` e `Superior (+3,00)`. No corte por nível, só o símbolo do próprio nível.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::vistas::{Escopo, Olhar, ParametrosVista, Vista, gerar_corte};
use modelo::{Forma2D, PontoPlanta, Projeto};

/// Uma linha de corte que atravessa a casa inteira, no meio da caixa das paredes.
fn corte(projeto: &Projeto, escopo: Escopo) -> Vista {
    let xs: Vec<f64> = projeto
        .paredes()
        .iter()
        .flat_map(|(_, p)| [p.inicio.x, p.fim.x])
        .collect();
    let ys: Vec<f64> = projeto
        .paredes()
        .iter()
        .flat_map(|(_, p)| [p.inicio.y, p.fim.y])
        .collect();
    let x0 = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let x1 = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let y0 = ys.iter().copied().fold(f64::INFINITY, f64::min);
    let y1 = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let y = (y0 + y1) / 2.0;
    gerar_corte(
        projeto,
        escopo,
        PontoPlanta::novo(x0 - 1000.0, y),
        PontoPlanta::novo(x1 + 1000.0, y),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    )
}

fn textos(vista: &Vista) -> Vec<String> {
    vista
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect()
}

/// Quantas cotas do corte seguem um objeto (a ligação é do ponto dela, não do texto).
fn cotas_ligadas_a_objeto(vista: &Vista) -> usize {
    vista
        .documento
        .modelo
        .iter()
        .filter(|e| match &e.forma {
            Forma2D::Cota(c) => c.ligacoes.iter().any(|l| l.objeto.is_some()),
            _ => false,
        })
        .count()
}

#[test]
fn corte_do_predio_liga_peitoril_e_verga_das_aberturas_cortadas() {
    let casa = casa_d7::montar_casa_d7();
    let vista = corte(&casa.projeto, Escopo::Predio);
    let ligadas = cotas_ligadas_a_objeto(&vista);
    // Peitoril e verga de cada abertura cortada, ligadas ao canto dela. Peitoril zero (porta) e verga
    // zero (vão até o topo) não viram cota: são de comprimento zero. Por isso não há paridade fixa.
    assert!(
        ligadas >= 2,
        "poucas cotas de peitoril e verga ligadas às aberturas: {ligadas}"
    );
}

#[test]
fn corte_do_predio_escreve_o_simbolo_de_cada_nivel_com_a_cota_absoluta() {
    let casa = casa_d7::montar_casa_d7();
    let vista = corte(&casa.projeto, Escopo::Predio);
    let t = textos(&vista);
    assert!(t.iter().any(|s| s == "Térreo (±0,00)"), "{t:?}");
    assert!(t.iter().any(|s| s == "Superior (+3,00)"), "{t:?}");
}

#[test]
fn corte_por_nivel_escreve_so_o_simbolo_do_proprio_nivel() {
    let casa = casa_d7::montar_casa_d7();
    let vista = corte(&casa.projeto, Escopo::Nivel(Some(casa.nivel_superior)));
    let t = textos(&vista);
    assert!(t.iter().any(|s| s == "Superior (+3,00)"), "{t:?}");
    assert!(!t.iter().any(|s| s.starts_with("Térreo")), "{t:?}");
}
