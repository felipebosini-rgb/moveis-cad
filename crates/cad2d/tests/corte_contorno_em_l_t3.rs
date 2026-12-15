//! T3 (revisão do PR 133): o corte trata contorno não convexo. Uma laje em L e uma cobertura de 1
//! água em L saem nos dois braços do corte, e não só no primeiro. O teste confere a extensão (de
//! que x a que x o desenho vai), não só a altura.

use cad2d::vistas::{Escopo, Olhar, ParametrosVista, camadas, gerar_corte};
use modelo::{Agua, Cobertura, Documento2D, Fase, Forma2D, Laje, Nivel, PontoPlanta, Projeto};

/// Um L de 10 x 10 m: o braço leste vai de x = 0 a 10000 com y de 0 a 4000; o norte, de x = 0 a
/// 4000 com y de 4000 a 10000.
const L: [(f64, f64); 6] = [
    (0.0, 0.0),
    (10_000.0, 0.0),
    (10_000.0, 4_000.0),
    (4_000.0, 4_000.0),
    (4_000.0, 10_000.0),
    (0.0, 10_000.0),
];

fn pts(v: &[(f64, f64)]) -> Vec<PontoPlanta> {
    v.iter().map(|&(x, y)| PontoPlanta::novo(x, y)).collect()
}

fn projeto_em_l() -> Projeto {
    let mut p = Projeto::novo("T3");
    p.transacao("L", |tx| {
        let nivel = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 3000.0,
            ordem: 0,
            etiquetas: vec![],
        });
        tx.inserir(Laje {
            nome: "Laje em L".into(),
            nivel,
            ambiente: None,
            contorno: pts(&L),
            aberturas: vec![],
            espessura: 120.0,
            elevacao_topo: 3000.0,
            material: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        // Uma água só, no contorno em L (o S1 aceita). O beiral fica em zero para ver o perfil puro.
        tx.inserir(Cobertura {
            nivel,
            contorno: pts(&L),
            aguas: vec![Agua {
                aresta_baixa: (0, 1),
                caimento: Some(10.0),
            }],
            beiral: 0.0,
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

fn corte(p: &Projeto, a: (f64, f64), b: (f64, f64)) -> Documento2D {
    let nivel = p.niveis().iter().next().unwrap().0;
    gerar_corte(
        p,
        Escopo::Nivel(Some(nivel)),
        PontoPlanta::novo(a.0, a.1),
        PontoPlanta::novo(b.0, b.1),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    )
    .documento
}

/// Os (x mínimo, x máximo) dos vértices das polilinhas da camada, ou `None` se não há nenhuma.
fn extensao_na_camada(doc: &Documento2D, camada: &str) -> Option<(f64, f64)> {
    let xs: Vec<f64> = doc
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camada)
        .filter_map(|e| match &e.forma {
            Forma2D::Polilinha(pl) => Some(pl.vertices.iter().map(|v| v.x)),
            _ => None,
        })
        .flatten()
        .collect();
    let lo = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    (!xs.is_empty()).then_some((lo, hi))
}

fn assert_extensao(obtida: Option<(f64, f64)>, esperada: (f64, f64), quem: &str) {
    let (lo, hi) = obtida.unwrap_or_else(|| panic!("{quem}: nada desenhado"));
    assert!(
        (lo - esperada.0).abs() < 1e-6 && (hi - esperada.1).abs() < 1e-6,
        "{quem}: vai de {lo} a {hi}, esperado de {} a {}",
        esperada.0,
        esperada.1
    );
}

/// Corte em y = 2000 cruza o braço leste inteiro (x de 0 a 10000). Em h (x da vista, com o ponto de
/// partida em x = -500) são de 500 a 10500. Antes saía só de 500 a 4500, o braço oeste.
#[test]
fn t3_corte_horizontal_pelo_braco_leste_sai_inteiro() {
    let p = projeto_em_l();
    let doc = corte(&p, (-500.0, 2_000.0), (10_500.0, 2_000.0));
    assert_extensao(
        extensao_na_camada(&doc, camadas::LAJE),
        (500.0, 10_500.0),
        "laje",
    );
    assert_extensao(
        extensao_na_camada(&doc, camadas::COBERTURA),
        (500.0, 10_500.0),
        "cobertura de 1 água",
    );
}

/// Corte em x = 8000 cruza só o braço leste (y de 0 a 4000): de 500 a 4500. Antes não saía nada.
#[test]
fn t3_corte_vertical_pelo_braco_leste_aparece() {
    let p = projeto_em_l();
    let doc = corte(&p, (8_000.0, -500.0), (8_000.0, 10_500.0));
    assert_extensao(
        extensao_na_camada(&doc, camadas::LAJE),
        (500.0, 4_500.0),
        "laje",
    );
    assert_extensao(
        extensao_na_camada(&doc, camadas::COBERTURA),
        (500.0, 4_500.0),
        "cobertura de 1 água",
    );
}
