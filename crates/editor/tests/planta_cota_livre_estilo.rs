//! A cota feita à mão na aba Planta sai com o estilo `AX-COTA-LIVRE`: a mesma letra das cotas
//! automáticas (2,5 mm de papel na escala 1:50 = 125 mm do modelo).

mod planta_comum;

use modelo::{Documento2D, DonoDesenho, Forma2D, OrigemDesenho, Projeto};
use planta_comum::*;

fn desenho_livre(projeto: &Projeto) -> &Documento2D {
    let (_, d) = projeto
        .desenhos()
        .iter()
        .find(|(_, d)| matches!(d.dono, DonoDesenho::Projeto) && d.origem == OrigemDesenho::Livre)
        .expect("o desenho livre");
    &d.documento
}

/// O estilo e a altura do texto da última cota do desenho livre.
fn estilo_e_altura(doc: &Documento2D) -> (String, f64) {
    let c = doc
        .modelo
        .iter()
        .rev()
        .find_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(c),
            _ => None,
        })
        .expect("uma cota");
    let bloco = doc.bloco(&c.nome_bloco).expect("bloco da cota");
    let altura = bloco
        .entidades
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.altura),
            Forma2D::TextoMultilinha(t) => Some(t.altura),
            _ => None,
        })
        .expect("texto da cota");
    (c.estilo.clone(), altura)
}

#[test]
fn dli_na_planta_sai_com_a_letra_das_automaticas() {
    // Exemplo: DLI de (0,0) a (4000,0), linha em (0,-600).
    let mut b = Banca::nova();
    b.digitar("DLI");
    b.clicar(p(0.0, 0.0));
    b.clicar(p(4000.0, 0.0));
    b.clicar(p(0.0, -600.0));
    let (estilo, altura) = estilo_e_altura(desenho_livre(&b.projeto));
    assert_eq!(estilo, "AX-COTA-LIVRE");
    assert!((altura - 125.0).abs() < 1e-9, "altura {altura}");
    let estilo_gravado = desenho_livre(&b.projeto)
        .estilo_cota("AX-COTA-LIVRE")
        .expect("o estilo");
    assert!((estilo_gravado.numero(40, 1.0) - 50.0).abs() < 1e-9);
}

#[test]
fn segunda_cota_na_planta_nao_duplica_o_estilo() {
    let mut b = Banca::nova();
    b.digitar("DLI");
    b.clicar(p(0.0, 0.0));
    b.clicar(p(4000.0, 0.0));
    b.clicar(p(0.0, -600.0));
    b.digitar("DLI");
    b.clicar(p(0.0, 0.0));
    b.clicar(p(0.0, 3000.0));
    b.clicar(p(-600.0, 0.0));
    let doc = desenho_livre(&b.projeto);
    let n = doc
        .estilos_cota
        .iter()
        .filter(|e| e.nome == "AX-COTA-LIVRE")
        .count();
    assert_eq!(n, 1);
}
