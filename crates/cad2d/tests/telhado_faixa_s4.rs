//! S4 (revisão 2 do PR 130): o corte do telhado desenha a faixa de verdade, com a linha de baixo (o
//! plano da água) e a espessura de 120 mm, e não um maciço da base até o plano. O beiral desce com o
//! caimento da água da ponta, como no 3D (z - beiral x caimento), e não sai na horizontal.

use cad2d::vistas::{Escopo, Olhar, ParametrosVista, camadas, gerar_corte};
use modelo::{Agua, Cobertura, Documento2D, Fase, Forma2D, Nivel, PontoPlanta, Projeto};

const BASE: f64 = 3000.0;
const ESPESSURA: f64 = 120.0;

/// Quatro águas a 30% num retângulo de 10 x 6 m, com beiral de 600 mm. Cumeeira de 900 mm, a 3 m.
fn projeto_com_beiral() -> Projeto {
    let mut p = Projeto::novo("S4");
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
            aguas: (0..4)
                .map(|i| Agua {
                    aresta_baixa: (i, (i + 1) % 4),
                    caimento: Some(30.0),
                })
                .collect(),
            beiral: 600.0,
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

/// Polilinhas da camada da cobertura no corte pela cumeeira (y = 3000 do modelo).
fn polilinhas_do_corte(p: &Projeto) -> Vec<Vec<(f64, f64)>> {
    let nivel = p.niveis().iter().next().unwrap().0;
    let v = gerar_corte(
        p,
        Escopo::Nivel(Some(nivel)),
        // De ponta a ponta do beiral (-600 e 10600): o corte precisa cruzar a faixa até a ponta (R2).
        PontoPlanta::novo(-600.0, 3_000.0),
        PontoPlanta::novo(10_600.0, 3_000.0),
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

fn tem_cota(polilinhas: &[Vec<(f64, f64)>], cota: f64) -> bool {
    polilinhas
        .iter()
        .flatten()
        .any(|&(_, y)| (y - cota).abs() < 1e-6)
}

/// A faixa: no meio do corte a linha de baixo (plano da cumeeira, 3000 + 900) e a de cima (+120).
#[test]
fn s4_corte_desenha_a_linha_de_baixo_e_a_espessura() {
    let polilinhas = polilinhas_do_corte(&projeto_com_beiral());
    assert!(
        tem_cota(&polilinhas, BASE + 900.0),
        "falta a linha de baixo do telhado na cumeeira: {polilinhas:?}"
    );
    assert!(
        tem_cota(&polilinhas, BASE + 900.0 + ESPESSURA),
        "falta a espessura de 120 mm na cumeeira: {polilinhas:?}"
    );
}

/// O maciço ligava a base (3000) de um beiral ao outro com uma linha reta. Na faixa não há segmento
/// horizontal na base que atravesse o corte.
#[test]
fn s4_corte_nao_desenha_maciço_sobre_a_base() {
    let polilinhas = polilinhas_do_corte(&projeto_com_beiral());
    for pl in &polilinhas {
        let n = pl.len();
        for i in 0..n {
            let (a, b) = (pl[i], pl[(i + 1) % n]);
            let horizontal_na_base = (a.1 - BASE).abs() < 1e-6 && (b.1 - BASE).abs() < 1e-6;
            assert!(
                !(horizontal_na_base && (a.0 - b.0).abs() > 1_000.0),
                "segmento horizontal na base de {a:?} a {b:?}: é o maciço do desvão"
            );
        }
    }
}

/// O beiral desce com o caimento: 600 mm de beiral a 30% dão 180 mm, então a ponta fica em
/// 3000 - 180 = 2820 mm e a espessura dela em 2940 mm. Antes, saía na horizontal, em 3000.
#[test]
fn s4_beiral_desce_com_o_caimento_da_agua() {
    let polilinhas = polilinhas_do_corte(&projeto_com_beiral());
    assert!(
        tem_cota(&polilinhas, BASE - 180.0),
        "a ponta do beiral devia descer a 2820 mm: {polilinhas:?}"
    );
    assert!(
        tem_cota(&polilinhas, BASE - 180.0 + ESPESSURA),
        "a espessura da ponta do beiral devia estar em 2940 mm: {polilinhas:?}"
    );
}
