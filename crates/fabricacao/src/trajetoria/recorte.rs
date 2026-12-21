//! Recortes da peça: o contorno de borda com a booleana e os recortes internos.
//!
//! Recorte que **toca a borda** do retângulo da peça (entalhe, canto diagonal) não é furo: a peça
//! é o retângulo menos ele. A linha de corte é essa diferença, feita por operação booleana, e o
//! caminho da fresa é a linha deslocada um raio para fora. O miolo do entalhe, por estar
//! encostado na borda, fica com a sucata em volta e sai junto.
//!
//! Recorte **interno** (não toca a borda) é um furo passante de contorno: o caminho é um raio para
//! dentro dele, e o miolo cai quando a volta fecha.
//!
//! A conferência é por área: o resultado tem de dar exatamente o retângulo menos cada recorte. Se
//! a peça se dividir, ou sobrar um furo, a conta não fecha e é `FB019`, não caminho torto.

use cavalier_contours::polyline::{BooleanOp, PlineSource, Polyline};

use super::contorno::{Ponto, poligono};

/// Tolerância de área (mm²) na conferência da booleana.
const TOLERANCIA_DE_AREA: f64 = 1e-3;
/// Folga para decidir se um vértice está na borda do retângulo (mm).
const EPS_BORDA: f64 = 1e-6;

/// Um recorte toca a borda quando algum vértice dele não está estritamente dentro do retângulo
/// (na borda ou fora).
pub(crate) fn toca_a_borda(recorte: &[Ponto], retangulo: &[Ponto]) -> bool {
    let (x0, y0, x1, y1) = caixa(retangulo);
    recorte.iter().any(|&(x, y)| {
        !(x > x0 + EPS_BORDA && x < x1 - EPS_BORDA && y > y0 + EPS_BORDA && y < y1 - EPS_BORDA)
    })
}

fn caixa(pontos: &[Ponto]) -> (f64, f64, f64, f64) {
    pontos.iter().fold(
        (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
        |(x0, y0, x1, y1), &(x, y)| (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
    )
}

/// Área (mm²) de todas as partes positivas de um resultado.
fn area_das_partes(partes: &[Polyline<f64>]) -> f64 {
    partes.iter().map(|p| p.area().abs()).sum()
}

/// Linha de corte da peça: o retângulo menos os recortes que tocam a borda. Erro (texto para o
/// `FB019`) quando a peça se divide, sobra furo, ou a área não bate com a conta por recorte.
pub(crate) fn contorno_menos_recortes(
    retangulo: &[Ponto],
    recortes: &[Vec<Ponto>],
) -> Result<Polyline<f64>, String> {
    let mut atual = poligono(retangulo);
    for recorte in recortes {
        let r = poligono(recorte);
        let dentro = atual.boolean(&r, BooleanOp::And);
        let area_dentro = area_das_partes(
            &dentro
                .pos_plines
                .iter()
                .map(|p| p.pline.clone())
                .collect::<Vec<_>>(),
        );
        let resto = atual.boolean(&r, BooleanOp::Not);
        if !resto.neg_plines.is_empty() || resto.pos_plines.len() > 1 {
            return Err("um recorte de borda divide a peça ou deixa furo no contorno".to_owned());
        }
        let Some(nova) = resto.pos_plines.first().map(|p| p.pline.clone()) else {
            return Err("o recorte de borda come a peça inteira".to_owned());
        };
        let esperada = atual.area().abs() - area_dentro;
        if (nova.area().abs() - esperada).abs() > TOLERANCIA_DE_AREA {
            return Err(format!(
                "a área do contorno ({:.3} mm²) não bate com o retângulo menos os recortes ({:.3} mm²)",
                nova.area().abs(),
                esperada
            ));
        }
        atual = nova;
    }
    Ok(atual)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn retangulo(comp: f64, larg: f64) -> Vec<Ponto> {
        vec![(0.0, 0.0), (comp, 0.0), (comp, larg), (0.0, larg)]
    }

    #[test]
    fn entalhe_na_borda_e_a_diferenca_do_retangulo() {
        let r = retangulo(100.0, 50.0);
        // Canto superior direito de 20 x 20 mm: toca a borda, vira entalhe.
        let entalhe = vec![(80.0, 30.0), (120.0, 30.0), (120.0, 60.0), (80.0, 60.0)];
        assert!(toca_a_borda(&entalhe, &r));
        let c = contorno_menos_recortes(&r, &[entalhe]).expect("sai");
        // 100 x 50 menos a parte do entalhe dentro (20 x 20).
        assert!(
            (c.area().abs() - (5_000.0 - 400.0)).abs() < 1e-6,
            "{}",
            c.area()
        );
    }

    #[test]
    fn recorte_interno_nao_toca_a_borda() {
        let r = retangulo(100.0, 50.0);
        let furo = vec![(30.0, 10.0), (60.0, 10.0), (60.0, 40.0), (30.0, 40.0)];
        assert!(!toca_a_borda(&furo, &r));
    }

    #[test]
    fn recorte_que_divide_a_peca_e_erro() {
        let r = retangulo(100.0, 50.0);
        // Faixa de ponta a ponta: divide a peça em duas.
        let faixa = vec![(-5.0, 20.0), (105.0, 20.0), (105.0, 30.0), (-5.0, 30.0)];
        assert!(contorno_menos_recortes(&r, &[faixa]).is_err());
    }

    #[test]
    fn dois_entalhes_no_mesmo_canto_conferem_por_area() {
        let r = retangulo(100.0, 50.0);
        let a = vec![(90.0, 40.0), (120.0, 40.0), (120.0, 60.0), (90.0, 60.0)];
        let b = vec![(95.0, 45.0), (130.0, 45.0), (130.0, 70.0), (95.0, 70.0)];
        // Sobreposição: a conta por recorte, em sequência, tem de bater com a área da peça.
        let c = contorno_menos_recortes(&r, &[a, b]).expect("sai");
        assert!(c.area().abs() < 5_000.0 && c.area().abs() > 4_000.0);
    }
}
