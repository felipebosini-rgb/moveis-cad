//! Revisão 1 da parte B, item 1: o DXF da prancha não escreve título (`AX-TITULO-VISTA`) embaixo de
//! um quadro de peças (1:1, com o nome na primeira linha). O título sai só na janela do desenho, como
//! já sai na tela e no PDF.

mod comum_prancha;
mod comum_vistas;

use cad2d::saida::dxf::{OpcoesDoDxf, montar_documento_das_pranchas};
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    ConteudoDaMarcenaria, Documento2D, EscopoDaVista, Forma2D, LadoReferencia, Projeto,
    TipoDaVista, Transformacao,
};

/// Os textos da camada de título de todas as folhas do DXF montado.
fn titulos(doc: &Documento2D) -> Vec<String> {
    doc.folhas
        .iter()
        .flat_map(|f| f.entidades.iter())
        .filter(|e| e.comuns.camada == "AX-TITULO-VISTA")
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn quadro_de_pecas_nao_leva_titulo_e_o_desenho_leva() {
    let mut p = Projeto::novo("Teste");
    let amb = ambiente(&mut p, "Sala", None);
    parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (5000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    let planta = vista_nova(
        &mut p,
        "Planta baixa",
        50,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    );
    let m = movel(
        &mut p,
        amb,
        "Armário",
        Transformacao::translacao(0.0, 0.0, 0.0),
        (900.0, 600.0, 800.0),
    );
    let quadro = vista_nova(
        &mut p,
        "Peças do armário",
        1,
        TipoDaVista::DetalheDeMarcenaria {
            movel: m,
            conteudo: ConteudoDaMarcenaria::QuadroDePecas { pagina: 0 },
        },
    );
    let (prancha, desenho) = criar_prancha(&mut p, "Prancha", 1);
    pr_na_folha(
        &mut p,
        desenho,
        janela_de_vista(
            2,
            Some(planta),
            (95.0, 160.0),
            (130.0, 120.0),
            (2500.0, 1500.0),
        ),
    );
    pr_na_folha(
        &mut p,
        desenho,
        janela_de_vista(3, Some(quadro), (290.0, 90.0), (200.0, 90.0), (0.0, 0.0)),
    );

    let opcoes = OpcoesDoDxf {
        hoje: "2026-12-07".into(),
        ..OpcoesDoDxf::default()
    };
    let montado = montar_documento_das_pranchas(&p, &[prancha], &opcoes).expect("montar o DXF");
    let titulos = titulos(&montado.documento);

    assert!(
        titulos.iter().any(|t| t == "Planta baixa"),
        "o desenho tem de levar o título: {titulos:?}"
    );
    assert!(
        !titulos.iter().any(|t| t.contains("Peças do armário")),
        "o quadro não leva título: {titulos:?}"
    );
    assert!(
        !titulos.iter().any(|t| t.contains("ESC. 1:1")),
        "o quadro (1:1) não leva a escala no título: {titulos:?}"
    );
}
