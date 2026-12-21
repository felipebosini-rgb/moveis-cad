//! Água A DEFINIR no corte (decisão do Felipe, 21/12/2026): a geometria da água sem caimento sai com a
//! média dos caimentos definidos, como no 3D. O rótulo "CAIMENTO A DEFINIR" continua no corte, porque
//! ele é do caimento que não está definido, e a cópia de desenho nunca o troca.

use cad2d::vistas::{Escopo, Olhar, ParametrosVista, gerar_corte};
use modelo::{Agua, Cobertura, Documento2D, Fase, Forma2D, Nivel, PontoPlanta, Projeto};

/// Quatro águas num retângulo de 10 x 6 m, com beiral de 600 mm: sul a 20%, leste a 30%, norte a 40% e
/// oeste A DEFINIR. A média dos três definidos é 30%.
fn projeto_com_a_definir() -> Projeto {
    let mut p = Projeto::novo("Água A DEFINIR");
    p.transacao("cobertura", |tx| {
        let nivel = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 3000.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let caimentos = [Some(20.0), Some(30.0), Some(40.0), None];
        tx.inserir(Cobertura {
            nivel,
            contorno: vec![
                PontoPlanta::novo(0.0, 0.0),
                PontoPlanta::novo(10_000.0, 0.0),
                PontoPlanta::novo(10_000.0, 6_000.0),
                PontoPlanta::novo(0.0, 6_000.0),
            ],
            aguas: caimentos
                .iter()
                .enumerate()
                .map(|(i, &caimento)| Agua {
                    aresta_baixa: (i, (i + 1) % 4),
                    caimento,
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

/// Textos do corte de um nível, pelo corte em y = 3000 (de ponta a ponta do beiral).
fn textos_do_corte(p: &Projeto) -> Vec<String> {
    let nivel = p.niveis().iter().next().unwrap().0;
    let v = gerar_corte(
        p,
        Escopo::Nivel(Some(nivel)),
        PontoPlanta::novo(-1_000.0, 3_000.0),
        PontoPlanta::novo(11_000.0, 3_000.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    textos(&v.documento)
}

fn textos(doc: &Documento2D) -> Vec<String> {
    doc.modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect()
}

/// O aviso sai no corte mesmo com a água A DEFINIR desenhada com a média: a cópia de desenho não troca
/// o caimento que falta, e o texto vem do modelo.
#[test]
fn corte_com_agua_a_definir_ainda_mostra_o_caimento_a_definir() {
    let textos = textos_do_corte(&projeto_com_a_definir());
    assert!(
        textos.iter().any(|t| t == "CAIMENTO A DEFINIR"),
        "o corte devia pedir o caimento a definir: {textos:?}"
    );
}
