//! Auxiliares dos testes da prancha (etapa 6A, parte 2).
#![allow(dead_code)]

use cad2d::exibicao::{Exibicao, FormaPrimitiva, Primitiva};
use cad2d::prancha::{IdentidadeDoProjeto, VersaoDoModelo};
use cad2d::vistas::ESTILO_DE_COTA;
use modelo::{
    DefinicaoDeVista, Desenho2D, Entidade2D, EscalaDaVista, Forma2D, FormatoDaPrancha, Id, Janela,
    Prancha, Projeto, Propriedades, Vetor3D,
};

/// Uma janela de vista de `largura` x `altura` mm de papel com o centro em `(cx, cy)`, mostrando o
/// ponto `(vx, vy)` da vista no meio.
pub fn janela_de_vista(
    numero: i32,
    vista: Option<Id<DefinicaoDeVista>>,
    centro: (f64, f64),
    tamanho: (f64, f64),
    centro_vista: (f64, f64),
) -> Entidade2D {
    Entidade2D {
        id: Id::novo(),
        comuns: Propriedades::default(),
        forma: Forma2D::Janela(Janela {
            centro: Vetor3D::novo(centro.0, centro.1, 0.0),
            largura: tamanho.0,
            altura: tamanho.1,
            numero,
            centro_vista: Vetor3D::novo(centro_vista.0, centro_vista.1, 0.0),
            vista,
            ..Janela::default()
        }),
    }
}

/// Cria a prancha A3 paisagem (número `numero`) e devolve ela e o desenho dela.
pub fn criar_prancha(p: &mut Projeto, nome: &str, numero: u32) -> (Id<Prancha>, Id<Desenho2D>) {
    p.transacao("prancha", |tx| {
        let id = tx.criar_prancha(Prancha::nova(nome, numero, FormatoDaPrancha::A3_PAISAGEM))?;
        let d = tx.garantir_desenho_da_prancha(id)?;
        Ok((id, d))
    })
    .expect("criar prancha")
    .0
}

/// Põe a entidade na folha aberta do desenho da prancha.
pub fn pr_na_folha(p: &mut Projeto, desenho: Id<Desenho2D>, e: Entidade2D) {
    p.transacao("janela", |tx| {
        tx.alterar(desenho, |d: &mut Desenho2D| {
            d.documento.folhas[0].entidades.push(e);
        })
    })
    .expect("pôr na folha");
}

pub fn vista_nova(
    p: &mut Projeto,
    nome: &str,
    denominador: u32,
    tipo: modelo::TipoDaVista,
) -> Id<DefinicaoDeVista> {
    p.transacao("vista", |tx| {
        Ok(tx.inserir(DefinicaoDeVista::nova(
            nome,
            EscalaDaVista::nova(denominador).unwrap(),
            tipo,
        )))
    })
    .expect("criar vista")
    .0
}

/// Os pontos de uma primitiva (segmento, polígono, arco pelas pontas e quadrantes grosseiros).
pub fn pontos(p: &Primitiva) -> Vec<(f64, f64)> {
    match &p.forma {
        FormaPrimitiva::Segmento { a, b } => vec![(a.x, a.y), (b.x, b.y)],
        FormaPrimitiva::Poligono { pontos, .. } => pontos.iter().map(|q| (q.x, q.y)).collect(),
        FormaPrimitiva::Arco { centro, raio, .. } => vec![
            (centro.x - raio, centro.y - raio),
            (centro.x + raio, centro.y + raio),
        ],
        FormaPrimitiva::Texto(t) => vec![(t.base.x, t.base.y)],
    }
}

/// A caixa `(x mín, y mín, x máx, y máx)` das primitivas da camada, no recorte que começa em
/// `recorte_min` (a janela).
pub fn caixa_da_camada(
    x: &Exibicao,
    camada: &str,
    recorte_min: (f64, f64),
) -> Option<(f64, f64, f64, f64)> {
    let mut caixa: Option<(f64, f64, f64, f64)> = None;
    for p in &x.primitivas {
        if &*p.camada != camada {
            continue;
        }
        let Some(r) = &p.recorte else { continue };
        if (r.min.x - recorte_min.0).abs() > 1e-6 || (r.min.y - recorte_min.1).abs() > 1e-6 {
            continue;
        }
        for (px, py) in pontos(p) {
            caixa = Some(match caixa {
                None => (px, py, px, py),
                Some((a, b, c, d)) => (a.min(px), b.min(py), c.max(px), d.max(py)),
            });
        }
    }
    caixa
}

/// Os textos desenhados (de qualquer origem), na ordem.
pub fn textos(x: &Exibicao) -> Vec<String> {
    x.primitivas
        .iter()
        .filter_map(|p| match &p.forma {
            FormaPrimitiva::Texto(t) => Some(t.texto.clone()),
            _ => None,
        })
        .collect()
}

pub const ESTILO: &str = ESTILO_DE_COTA;

/// A versão `n` do projeto único (identidade 1) dos testes que só têm um projeto.
pub fn versao(n: u64) -> VersaoDoModelo {
    VersaoDoModelo::nova(IdentidadeDoProjeto::de_numero(1), n)
}
