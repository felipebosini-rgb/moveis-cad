//! M10: o desenho de referência da planta importada sai em milímetros (`referencia_em_mm`).

use editor::referencia_planta::referencia_em_mm;
use modelo::{Camada, Documento2D, Entidade2D, Forma2D, Linha, Propriedades, Vetor3D};

fn doc_em_cm() -> Documento2D {
    let mut d = Documento2D {
        unidade: 5,
        ..Documento2D::default()
    };
    d.camadas.push(Camada::nova("ALVENARIA"));
    d.modelo.push(Entidade2D::com_propriedades(
        Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(0.0, 0.0, 0.0),
            fim: Vetor3D::novo(500.0, 40.0, 0.0),
            ..Linha::default()
        }),
        Propriedades {
            camada: "ALVENARIA".to_string(),
            ..Propriedades::default()
        },
    ));
    d
}

#[test]
fn referencia_em_cm_vai_para_mm_com_unidade_4() {
    let saida = referencia_em_mm(&doc_em_cm(), 10.0);
    assert_eq!(saida.unidade, 4);
    let Forma2D::Linha(l) = &saida.modelo[0].forma else {
        panic!("linha esperada");
    };
    assert!((l.fim.x - 5000.0).abs() < 1e-6, "{}", l.fim.x);
    assert!((l.fim.y - 400.0).abs() < 1e-6, "{}", l.fim.y);
}

#[test]
fn fator_um_so_troca_a_unidade() {
    let original = doc_em_cm();
    let saida = referencia_em_mm(&original, 1.0);
    assert_eq!(saida.unidade, 4);
    assert_eq!(saida.modelo, original.modelo);
}
