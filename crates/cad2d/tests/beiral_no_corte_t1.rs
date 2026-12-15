//! T1 (revisão do PR 133): o beiral do corte prolonga o perfil cortado na inclinação dele (a do
//! próprio trecho), e não usa o caimento da água da ponta. Assim o beiral desce só quando o corte
//! é perpendicular à aresta de beiral. Na empena de um telhado de 2 águas (corte paralelo à
//! cumeeira) o perfil é plano, e o beiral sai na horizontal.

use cad2d::vistas::{Escopo, Olhar, ParametrosVista, camadas, gerar_corte};
use modelo::{Agua, Cobertura, Documento2D, Fase, Forma2D, Nivel, PontoPlanta, Projeto};

const BASE: f64 = 3000.0;
const ESPESSURA: f64 = 120.0;
const BEIRAL: f64 = 600.0;

/// Telhado de 2 águas (sul e norte) a 30%, num retângulo de 10 x 6 m, com cumeeira em x (y = 3000).
fn duas_aguas() -> Projeto {
    let mut p = Projeto::novo("T1");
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
                Agua {
                    aresta_baixa: (0, 1),
                    caimento: Some(30.0),
                },
                Agua {
                    aresta_baixa: (2, 3),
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

fn corte_em(p: &Projeto, y: f64) -> Vec<Vec<(f64, f64)>> {
    let nivel = p.niveis().iter().next().unwrap().0;
    let v = gerar_corte(
        p,
        Escopo::Nivel(Some(nivel)),
        PontoPlanta::novo(-500.0, y),
        PontoPlanta::novo(10_500.0, y),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    cobertura_do_documento(&v.documento)
}

fn cobertura_do_documento(doc: &Documento2D) -> Vec<Vec<(f64, f64)>> {
    doc.modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::COBERTURA)
        .filter_map(|e| match &e.forma {
            Forma2D::Polilinha(pl) => Some(pl.vertices.iter().map(|v| (v.x, v.y)).collect()),
            _ => None,
        })
        .collect()
}

/// As cotas (y) dos pontos que ficam na menor e na maior abscissa do desenho: as pontas do beiral.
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

fn so_cotas(cotas: &[f64], esperadas: &[f64]) -> bool {
    !cotas.is_empty()
        && cotas
            .iter()
            .all(|c| esperadas.iter().any(|e| (c - e).abs() < 1e-6))
}

/// Corte paralelo à cumeeira (y = 1500 no modelo, altura 450 em toda a largura): o beiral da
/// empena fica na horizontal, em 3450 (e 3570 na espessura). O caimento de 30% não entra.
#[test]
fn t1_beiral_da_empena_de_duas_aguas_fica_na_horizontal() {
    let p = duas_aguas();
    let (ponta_oeste, ponta_leste) = cotas_das_pontas(&corte_em(&p, 1_500.0));
    let esperadas = [BASE + 450.0, BASE + 450.0 + ESPESSURA];
    assert!(
        so_cotas(&ponta_oeste, &esperadas),
        "beiral oeste fora da horizontal: {ponta_oeste:?} (esperado {esperadas:?})"
    );
    assert!(
        so_cotas(&ponta_leste, &esperadas),
        "beiral leste fora da horizontal: {ponta_leste:?} (esperado {esperadas:?})"
    );
}

/// Corte na cumeeira (y = 3000, altura 900): o beiral também sai na horizontal, em 3900.
#[test]
fn t1_beiral_no_corte_da_cumeeira_fica_na_horizontal() {
    let p = duas_aguas();
    let (ponta_oeste, ponta_leste) = cotas_das_pontas(&corte_em(&p, BASE));
    let esperadas = [BASE + 900.0, BASE + 900.0 + ESPESSURA];
    assert!(
        so_cotas(&ponta_oeste, &esperadas),
        "beiral oeste na cumeeira: {ponta_oeste:?} (esperado {esperadas:?})"
    );
    assert!(
        so_cotas(&ponta_leste, &esperadas),
        "beiral leste na cumeeira: {ponta_leste:?} (esperado {esperadas:?})"
    );
}
