//! Ajudantes dos testes da exibição (`cad2d::exibicao`): montar, contar e achar primitivas.
#![allow(dead_code)]

use cad2d::documento::Ponto2D;
use cad2d::documento::{Documento2D, Entidade2D, Forma2D, Id};
use cad2d::exibicao::{
    Exibicao, FormaPrimitiva, OpcoesExibicao, Primitiva, TextoDesenhado, TipoPrimitiva,
};

pub const TOL_TELA: f64 = 1e-6;

pub fn opcoes() -> OpcoesExibicao {
    OpcoesExibicao::default()
}

/// Todo o modelo montado.
pub fn montar(d: &Documento2D) -> Exibicao {
    Exibicao::montar(d, &opcoes())
}

/// Uma entidade só do modelo (como `X.Acrescentar` do original).
pub fn montar_uma(d: &Documento2D, e: &Entidade2D) -> Exibicao {
    let mut x = Exibicao::nova();
    x.acrescentar(d, e, &opcoes());
    x
}

pub fn entidade_de(d: &Documento2D, id: Id<Entidade2D>) -> &Entidade2D {
    d.modelo.iter().find(|e| e.id == id).expect("entidade")
}

pub fn quantos(x: &Exibicao, t: TipoPrimitiva) -> usize {
    x.quantos(t)
}

pub fn perto_de(p: Ponto2D, ax: f64, ay: f64) -> bool {
    (p.x - ax).abs() <= TOL_TELA && (p.y - ay).abs() <= TOL_TELA
}

pub fn perto_tol(p: Ponto2D, ax: f64, ay: f64, tol: f64) -> bool {
    (p.x - ax).abs() <= tol && (p.y - ay).abs() <= tol
}

pub fn textos(x: &Exibicao) -> Vec<&TextoDesenhado> {
    x.primitivas
        .iter()
        .filter_map(|p| match &p.forma {
            FormaPrimitiva::Texto(t) => Some(t),
            _ => None,
        })
        .collect()
}

pub fn primeiro_texto(x: &Exibicao) -> &TextoDesenhado {
    textos(x).into_iter().next().expect("sem texto")
}

pub fn segmentos(x: &Exibicao) -> Vec<(Ponto2D, Ponto2D)> {
    x.primitivas
        .iter()
        .filter_map(|p| match &p.forma {
            FormaPrimitiva::Segmento { a, b } => Some((*a, *b)),
            _ => None,
        })
        .collect()
}

pub fn poligonos(x: &Exibicao) -> Vec<(&Primitiva, &Vec<Ponto2D>)> {
    x.primitivas
        .iter()
        .filter_map(|p| match &p.forma {
            FormaPrimitiva::Poligono { pontos, .. } => Some((p, pontos)),
            _ => None,
        })
        .collect()
}

/// Há um segmento vertical em `px` com mais de 1 de altura?
pub fn tem_vertical_em(x: &Exibicao, px: f64) -> bool {
    segmentos(x)
        .iter()
        .any(|(a, b)| (a.x - px).abs() < 1e-6 && (b.x - px).abs() < 1e-6 && (a.y - b.y).abs() > 1.0)
}

/// A primeira entidade do tipo na lista.
pub fn achar_forma<'a>(lista: &'a [Entidade2D], tipo: &str) -> Option<&'a Entidade2D> {
    lista.iter().find(|e| e.nome_dxf() == tipo)
}

pub fn eh_cota(e: &Entidade2D) -> bool {
    matches!(e.forma, Forma2D::Cota(_))
}
