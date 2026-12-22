//! M10: a seta de caimento de uma água sai perpendicular à aresta baixa, apontando para ela, e passa
//! por dentro da região da água. Antes, ia do centro do contorno até o meio da aresta, o que fica torto
//! quando o contorno não é simétrico.

use cad2d::vistas::{ParametrosVista, camadas, gerar_cobertura};
use modelo::{Agua, Cobertura, Fase, Forma2D, Nivel, PontoPlanta, Projeto};

/// Trapézio de 8000 na base e 6000 no topo, 4000 de altura, com uma água só na aresta de baixo (0, 1).
/// O centro dos vértices fica em x = 3500, e o meio da aresta em x = 4000: a seta antiga sai torta.
const TRAPEZIO: [(f64, f64); 4] = [
    (0.0, 0.0),
    (8_000.0, 0.0),
    (6_000.0, 4_000.0),
    (0.0, 4_000.0),
];

fn projeto() -> Projeto {
    let mut p = Projeto::novo("M10 seta");
    let (nivel, _) = p
        .transacao("nível", |tx| {
            Ok(tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 3000.0,
                ordem: 0,
                etiquetas: vec![],
            }))
        })
        .expect("nível");
    p.transacao("cobertura", |tx| {
        Ok(tx.inserir(Cobertura {
            nivel,
            contorno: TRAPEZIO
                .iter()
                .map(|&(x, y)| PontoPlanta::novo(x, y))
                .collect(),
            aguas: vec![Agua {
                aresta_baixa: (0, 1),
                caimento: Some(30.0),
            }],
            beiral: 0.0,
            platibanda: None,
            material: None,
            acabamento: String::new(),
            fase: Fase::Construir,
            etiquetas: vec![],
        }))
    })
    .expect("cobertura");
    p
}

/// Distância de `p` ao segmento `a`-`b`.
fn dist_ao_segmento(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (ex, ey) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * ex + (p.1 - a.1) * ey) / (ex * ex + ey * ey)).clamp(0.0, 1.0);
    (p.0 - a.0 - ex * t).hypot(p.1 - a.1 - ey * t)
}

/// Dentro do trapézio e a mais de 1 mm das bordas.
fn dentro_da_regiao(p: (f64, f64)) -> bool {
    let n = TRAPEZIO.len();
    let borda_proxima =
        (0..n).any(|i| dist_ao_segmento(p, TRAPEZIO[i], TRAPEZIO[(i + 1) % n]) <= 1.0);
    let contorno: Vec<PontoPlanta> = TRAPEZIO
        .iter()
        .map(|&(x, y)| PontoPlanta::novo(x, y))
        .collect();
    !borda_proxima && modelo::ponto_no_poligono(PontoPlanta::novo(p.0, p.1), &contorno)
}

#[test]
fn seta_de_caimento_e_perpendicular_a_aresta_baixa_e_aponta_para_ela() {
    let vista = gerar_cobertura(&projeto(), &ParametrosVista::default());
    // Linhas da cobertura com as duas pontas dentro da região da água (as bordas ficam de fora).
    let dentro: Vec<((f64, f64), (f64, f64))> = vista
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::COBERTURA)
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) => Some(((l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y))),
            _ => None,
        })
        .filter(|(a, b)| dentro_da_regiao(*a) && dentro_da_regiao(*b))
        .collect();

    // A aresta baixa é horizontal (y = 0), então a seta é vertical. Só uma linha vertical passa por dentro.
    let verticais: Vec<_> = dentro
        .iter()
        .filter(|(a, b)| (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() > 1.0)
        .collect();
    assert_eq!(
        verticais.len(),
        1,
        "a seta devia ser uma linha vertical só: {dentro:?}"
    );
    let (a, b) = *verticais[0];
    // A ponta fica mais perto da aresta baixa (y = 0) do que a cauda, e dentro da região.
    let (ponta, cauda) = if a.1 < b.1 { (a, b) } else { (b, a) };
    assert!(
        ponta.1 < cauda.1,
        "a ponta devia apontar para a aresta baixa"
    );
    assert!(
        ponta.1 > 0.0,
        "a ponta fica dentro da região, não na aresta"
    );
}
