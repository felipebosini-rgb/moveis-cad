//! IMP-2 (revisão do PR 4): o nome e a área de um cômodo em L saem dentro dele, na planta comum e
//! no caderno. Antes, o rótulo ia para o centro de área, que num L cai no vazio (M13, na planta).

use cad2d::vistas::{Escopo, EtiquetasDeComodo, ParametrosVista, gerar_planta};
use modelo::{Ambiente, Comodo, Documento2D, Forma2D, Id, Nivel, PontoPlanta, Projeto};

/// L de 10 m com braços de 2 m: o braço leste vai até y = 2000, o norte até x = 2000.
const L_10_M: [(f64, f64); 6] = [
    (0.0, 0.0),
    (10_000.0, 0.0),
    (10_000.0, 2_000.0),
    (2_000.0, 2_000.0),
    (2_000.0, 10_000.0),
    (0.0, 10_000.0),
];

/// L de 8 m com braços de 1,5 m.
const L_8_M: [(f64, f64); 6] = [
    (0.0, 0.0),
    (8_000.0, 0.0),
    (8_000.0, 1_500.0),
    (1_500.0, 1_500.0),
    (1_500.0, 8_000.0),
    (0.0, 8_000.0),
];

/// Um nível com um ambiente "Corredor" cujo cômodo tem o contorno dado.
fn projeto_com_l(contorno: &[(f64, f64)]) -> (Projeto, Id<Nivel>) {
    let pontos: Vec<PontoPlanta> = contorno
        .iter()
        .map(|&(x, y)| PontoPlanta::novo(x, y))
        .collect();
    let mut p = Projeto::novo("IMP-2 planta em L");
    p.transacao("L", |tx| {
        let nivel = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2800.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let amb = tx.inserir(Ambiente {
            nome: "Corredor".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: Some(nivel),
            etiquetas: vec![],
            codigo: 1,
        });
        tx.inserir(Comodo {
            nome: "Corredor".into(),
            nivel,
            ambiente: Some(amb),
            contorno: pontos,
            pe_direito: None,
            etiquetas: vec![],
            medidas_travadas: Vec::new(),
        });
        Ok(())
    })
    .expect("montar o L");
    let nivel = p.niveis().iter().next().map(|(id, _)| id).expect("nível");
    (p, nivel)
}

/// Os textos (valor, ponto de inserção) do documento.
fn textos(doc: &Documento2D) -> Vec<(String, (f64, f64))> {
    doc.modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some((t.valor.clone(), (t.posicao.x, t.posicao.y))),
            _ => None,
        })
        .collect()
}

/// Confere que o nome e a linha de área do cômodo ficam dentro do contorno, no modo de etiqueta
/// dado.
fn nome_e_area_dentro(contorno: &[(f64, f64)], modo: EtiquetasDeComodo) {
    let (p, nivel) = projeto_com_l(contorno);
    let doc = gerar_planta(
        &p,
        Escopo::Nivel(Some(nivel)),
        &ParametrosVista {
            etiquetas: modo,
            ..ParametrosVista::default()
        },
    )
    .documento;
    let pontos: Vec<PontoPlanta> = contorno
        .iter()
        .map(|&(x, y)| PontoPlanta::novo(x, y))
        .collect();
    let todos = textos(&doc);
    let nome: Vec<_> = todos.iter().filter(|(v, _)| v == "Corredor").collect();
    let area: Vec<_> = todos.iter().filter(|(v, _)| v.contains("m²")).collect();
    assert_eq!(nome.len(), 1, "nome do cômodo: {todos:?}");
    assert_eq!(area.len(), 1, "área do cômodo: {todos:?}");
    for (valor, (x, y)) in nome.iter().chain(area.iter()) {
        assert!(
            modelo::ponto_no_poligono(PontoPlanta::novo(*x, *y), &pontos),
            "{valor:?} em ({x:.0}, {y:.0}) fica fora do cômodo em L"
        );
    }
}

#[test]
fn im2_l_de_10_m_nome_e_area_dentro_na_planta_comum() {
    nome_e_area_dentro(&L_10_M, EtiquetasDeComodo::Ambiente);
}

#[test]
fn im2_l_de_10_m_nome_e_area_dentro_no_caderno() {
    nome_e_area_dentro(&L_10_M, EtiquetasDeComodo::Caderno);
}

#[test]
fn im2_l_de_8_m_nome_e_area_dentro_na_planta_comum() {
    nome_e_area_dentro(&L_8_M, EtiquetasDeComodo::Ambiente);
}

#[test]
fn im2_l_de_8_m_nome_e_area_dentro_no_caderno() {
    nome_e_area_dentro(&L_8_M, EtiquetasDeComodo::Caderno);
}
