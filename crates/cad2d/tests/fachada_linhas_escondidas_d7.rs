//! Fachadas só com paredes externas, com linhas escondidas (D7, item 7 do formato 22).
//!
//! Casa em L, num só nível: o bloco da frente (y 0 a 4000, 3000 mm de altura) e a ala de trás (x 0 a
//! 3000, y 4000 a 10000, 6000 mm de altura). Vista do sul (`Norte`: o observador fica ao sul e olha
//! para o norte), a ala de trás aparece só acima do bloco da frente. As divisórias internas (uma de
//! 3000 mm e outra de 6000 mm, esta na ala de trás) não entram no desenho nem tapam a ala.

use cad2d::vistas::{ParametrosVista, Vista, gerar_fachada};
use modelo::{
    Ambiente, Comodo, DirecaoCardeal, Fase, Forma2D, LadoReferencia, Nivel, Parede, PontoPlanta,
    Projeto,
};

fn casa_em_l() -> Projeto {
    let mut projeto = Projeto::novo("Casa em L");
    projeto
        .transacao("casa em L", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 3000.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let amb = tx.inserir(Ambiente {
                nome: "Térreo".into(),
                pe_direito: 3000.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 1,
            });
            let parede = |a: (f64, f64), b: (f64, f64), alt: f64| Parede {
                ambiente: amb,
                nivel: None,
                inicio: PontoPlanta::novo(a.0, a.1),
                fim: PontoPlanta::novo(b.0, b.1),
                espessura: 150.0,
                altura: alt,
                lado_referencia: LadoReferencia::Centro,
                material_face_esquerda: None,
                material_face_direita: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            };
            // Perímetro externo: bloco da frente (3000 mm) e ala de trás (6000 mm).
            tx.inserir(parede((0.0, 0.0), (8000.0, 0.0), 3000.0));
            tx.inserir(parede((8000.0, 0.0), (8000.0, 4000.0), 3000.0));
            tx.inserir(parede((8000.0, 4000.0), (3000.0, 4000.0), 3000.0));
            tx.inserir(parede((3000.0, 4000.0), (3000.0, 10000.0), 6000.0));
            tx.inserir(parede((3000.0, 10000.0), (0.0, 10000.0), 6000.0));
            tx.inserir(parede((0.0, 10000.0), (0.0, 0.0), 6000.0));
            // Divisórias internas: uma de 3000 mm e outra de 6000 mm (esta na ala de trás).
            tx.inserir(parede((0.0, 4000.0), (3000.0, 4000.0), 3000.0));
            tx.inserir(parede((0.0, 8000.0), (1000.0, 8000.0), 4500.0));

            let ret = |x0: f64, y0: f64, x1: f64, y1: f64| {
                vec![
                    PontoPlanta::novo(x0, y0),
                    PontoPlanta::novo(x1, y0),
                    PontoPlanta::novo(x1, y1),
                    PontoPlanta::novo(x0, y1),
                ]
            };
            for (nome, contorno) in [
                ("Sala", ret(0.0, 0.0, 8000.0, 4000.0)),
                ("Quarto", ret(0.0, 4000.0, 3000.0, 8000.0)),
                ("Banheiro", ret(0.0, 8000.0, 3000.0, 10000.0)),
            ] {
                tx.inserir(Comodo {
                    nome: nome.into(),
                    nivel,
                    ambiente: Some(amb),
                    contorno,
                    pe_direito: None,
                    etiquetas: vec![],
                    medidas_travadas: Vec::new(),
                });
            }
            Ok(())
        })
        .expect("casa em L válida");
    projeto
}

fn fachada_do_sul(projeto: &Projeto) -> Vista {
    gerar_fachada(projeto, DirecaoCardeal::Norte, &ParametrosVista::default())
}

/// Área (mm²) de um polígono pela fórmula de Gauss.
fn area(pts: &[(f64, f64)]) -> f64 {
    let n = pts.len();
    let soma: f64 = (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum();
    (soma / 2.0).abs()
}

#[test]
fn fachada_mostra_so_as_paredes_externas_e_esconde_o_que_esta_atras() {
    let projeto = casa_em_l();
    let vista = fachada_do_sul(&projeto);
    let mut total = 0.0;
    let mut retangulos: Vec<Vec<(f64, f64)>> = Vec::new();
    for e in vista.documento.modelo.iter() {
        if let Forma2D::Polilinha(pl) = &e.forma {
            let pts: Vec<(f64, f64)> = pl.vertices.iter().map(|v| (v.x, v.y)).collect();
            total += area(&pts);
            retangulos.push(pts);
        }
    }
    // Bloco da frente visto de frente: 8000 x 3000. A ala de trás, acima do bloco: 3000 x (6000 - 3000).
    // A divisória de 3000 mm e a de 6000 mm não aparecem; a parede de trás da ala, abaixo de 3000 mm,
    // está atrás do bloco da frente.
    let esperado = 8000.0 * 3000.0 + 3000.0 * 3000.0;
    // Duas polilinhas: o bloco da frente e a ala acima dele (uma peça só). Uma divisória tratada como
    // externa cortaria a ala em mais peças, mesmo com a mesma área.
    assert_eq!(retangulos.len(), 2, "pedaços de parede: {retangulos:?}");
    assert!(
        (total - esperado).abs() < 1.0,
        "área das paredes na fachada: {total} em vez de {esperado} ({} pedaços)",
        retangulos.len()
    );
    // A ala de trás aparece acima do bloco da frente (z de 3000 a 6000).
    assert!(
        retangulos.iter().any(|pts| {
            let zmin = pts.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
            let zmax = pts.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
            (zmin - 3000.0).abs() < 1e-6 && (zmax - 6000.0).abs() < 1e-6
        }),
        "a ala de trás deveria aparecer acima de 3000 mm"
    );
}
