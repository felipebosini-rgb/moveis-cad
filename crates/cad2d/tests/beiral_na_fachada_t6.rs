//! T6 (revisão do PR 133): a fachada e o corte dão o mesmo beiral. A silhueta do telhado já traz o
//! beiral na sua própria inclinação (as regiões são do contorno afastado, R2), então a ponta da fachada
//! e a do corte são a mesma, e a silhueta não sai numa cunha que começa na base do beiral.

use cad2d::vistas::{Escopo, Olhar, ParametrosVista, camadas, gerar_corte, gerar_fachada};
use modelo::{
    Agua, Cobertura, DirecaoCardeal, Documento2D, Fase, Forma2D, Nivel, PontoPlanta, Projeto,
};

const BASE: f64 = 3000.0;
const ESPESSURA: f64 = 120.0;
const BEIRAL: f64 = 600.0;

/// Telhado de 2 águas a 30% com a cumeeira em y (x = 5000): as águas são a oeste e a leste, e os
/// beirais ficam nas bordas x = 0 e x = 10000. Beiral de 600 mm, base em 3000 mm.
fn projeto_cumeeira_em_y() -> Projeto {
    let mut p = Projeto::novo("T6");
    p.transacao("cobertura", |tx| {
        let nivel = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: BASE,
            ordem: 0,
            etiquetas: vec![],
        });
        tx.inserir(Cobertura {
            nivel,
            contorno: vec![
                PontoPlanta::novo(0.0, 0.0),
                PontoPlanta::novo(10_000.0, 0.0),
                PontoPlanta::novo(10_000.0, 6_000.0),
                PontoPlanta::novo(0.0, 6_000.0),
            ],
            aguas: vec![
                // Aresta de x = 0 (oeste).
                Agua {
                    aresta_baixa: (3, 0),
                    caimento: Some(30.0),
                },
                // Aresta de x = 10000 (leste).
                Agua {
                    aresta_baixa: (1, 2),
                    caimento: Some(30.0),
                },
            ],
            beiral: BEIRAL,
            platibanda: None,
            material: None,
            acabamento: String::new(),
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        Ok(())
    })
    .unwrap();
    p
}

fn polilinhas_de_cobertura(doc: &Documento2D) -> Vec<Vec<(f64, f64)>> {
    doc.modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::COBERTURA)
        .filter_map(|e| match &e.forma {
            Forma2D::Polilinha(pl) => Some(pl.vertices.iter().map(|v| (v.x, v.y)).collect()),
            _ => None,
        })
        .collect()
}

/// Cotas (y) dos pontos na menor e na maior abscissa do desenho da cobertura.
fn cotas_das_pontas(polilinhas: &[Vec<(f64, f64)>]) -> (Vec<f64>, Vec<f64>) {
    let pontos: Vec<(f64, f64)> = polilinhas.iter().flatten().copied().collect();
    let x_min = pontos.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let x_max = pontos.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    let cotas = |x: f64| -> Vec<f64> {
        pontos
            .iter()
            .filter(|p| (p.0 - x).abs() < 1e-6)
            .map(|p| p.1)
            .collect()
    };
    (cotas(x_min), cotas(x_max))
}

fn tem_cota(cotas: &[f64], cota: f64) -> bool {
    cotas.iter().any(|c| (c - cota).abs() < 1e-6)
}

/// A ponta do beiral na fachada: o telhado desce 180 mm (600 x 30%) e a espessura fica 120 acima.
/// Antes, a silhueta saía da base do beiral (3000) numa linha reta até o telhado: não havia ponto
/// do beiral na cota 2940.
#[test]
fn t6_fachada_do_beiral_desce_como_o_corte() {
    let p = projeto_cumeeira_em_y();
    let fachada = gerar_fachada(&p, DirecaoCardeal::Sul, &ParametrosVista::default());
    let (oeste, leste) = cotas_das_pontas(&polilinhas_de_cobertura(&fachada.documento));
    let topo = BASE - 180.0 + ESPESSURA;
    assert!(
        tem_cota(&oeste, topo),
        "a ponta oeste da fachada não está no beiral ({topo}): {oeste:?}"
    );
    assert!(
        tem_cota(&leste, topo),
        "a ponta leste da fachada não está no beiral ({topo}): {leste:?}"
    );
}

/// O corte perpendicular aos beirais (y = 3000) dá a mesma ponta: fachada e corte concordam. O corte vai
/// de -600 a 10600, o contorno com o beiral: fora desse trecho o telhado não existe.
#[test]
fn t6_corte_e_fachada_dao_o_mesmo_beiral() {
    let p = projeto_cumeeira_em_y();
    let nivel = p.niveis().iter().next().unwrap().0;
    let corte = gerar_corte(
        &p,
        Escopo::Nivel(Some(nivel)),
        PontoPlanta::novo(-600.0, 3_000.0),
        PontoPlanta::novo(10_600.0, 3_000.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    let fachada = gerar_fachada(&p, DirecaoCardeal::Sul, &ParametrosVista::default());
    let (corte_oeste, _) = cotas_das_pontas(&polilinhas_de_cobertura(&corte.documento));
    let (fachada_oeste, _) = cotas_das_pontas(&polilinhas_de_cobertura(&fachada.documento));
    let topo = BASE - 180.0 + ESPESSURA;
    assert!(tem_cota(&corte_oeste, topo), "corte: {corte_oeste:?}");
    assert!(tem_cota(&fachada_oeste, topo), "fachada: {fachada_oeste:?}");
}
