//! Ajudantes dos testes dos comandos (etapa 5B).
#![allow(dead_code, unused_imports)]

use cad2d::GanchosCotas;
use cad2d::comandos::Contexto;
use cad2d::documento::{
    Arco, Circulo, Documento2D, Entidade2D, Forma2D, Id, Linha, Polilinha, Ponto2D, Vetor3D,
};

pub use super::edicao::{Cena, cota_do, entidade, pt};

/// Um contexto com os ganchos reais das cotas (vive até o fim do teste).
pub fn ctx() -> Contexto<'static> {
    let g: &'static GanchosCotas = Box::leak(Box::new(GanchosCotas::default()));
    Contexto::novo(g)
}

/// Um contexto com os ganchos que não redesenham cota.
pub fn ctx_sem_cotas() -> Contexto<'static> {
    let g: &'static cad2d::documento::GanchosPadrao =
        Box::leak(Box::new(cad2d::documento::GanchosPadrao));
    Contexto::novo(g)
}

pub fn faz_linha(d: &mut Documento2D, x0: f64, y0: f64, x1: f64, y1: f64) -> Id<Entidade2D> {
    let e = Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(x0, y0, 0.0),
        fim: Vetor3D::novo(x1, y1, 0.0),
    }));
    let id = e.id;
    d.modelo.push(e);
    id
}

pub fn faz_circulo(d: &mut Documento2D, x: f64, y: f64, r: f64) -> Id<Entidade2D> {
    let e = Entidade2D::nova(Forma2D::Circulo(Circulo {
        centro: Vetor3D::novo(x, y, 0.0),
        raio: r,
    }));
    let id = e.id;
    d.modelo.push(e);
    id
}

pub fn faz_arco(d: &mut Documento2D, x: f64, y: f64, r: f64, a0: f64, a1: f64) -> Id<Entidade2D> {
    let e = Entidade2D::nova(Forma2D::Arco(Arco {
        centro: Vetor3D::novo(x, y, 0.0),
        raio: r,
        angulo_inicio: a0,
        angulo_fim: a1,
    }));
    let id = e.id;
    d.modelo.push(e);
    id
}

pub fn faz_poli(d: &mut Documento2D, v: &[(f64, f64, f64)], fechada: bool) -> Id<Entidade2D> {
    let mut pl = Polilinha {
        fechada,
        ..Polilinha::default()
    };
    for &(x, y, b) in v {
        pl.acrescentar(x, y, b);
    }
    let e = Entidade2D::nova(Forma2D::Polilinha(pl));
    let id = e.id;
    d.modelo.push(e);
    id
}

pub fn camada_da(d: &Documento2D, id: Id<Entidade2D>) -> String {
    entidade(d, id).comuns.camada.clone()
}

/// Os extremos de uma linha.
pub fn pontas(d: &Documento2D, id: Id<Entidade2D>) -> ((f64, f64), (f64, f64)) {
    match &entidade(d, id).forma {
        Forma2D::Linha(l) => ((l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y)),
        o => panic!("não é linha: {o:?}"),
    }
}

pub fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

pub fn ponto_perto(a: (f64, f64), b: (f64, f64)) -> bool {
    perto(a.0, b.0) && perto(a.1, b.1)
}

/// Todas as linhas do modelo, na ordem.
pub fn linhas(d: &Documento2D) -> Vec<((f64, f64), (f64, f64))> {
    d.modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) => Some(((l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y))),
            _ => None,
        })
        .collect()
}

pub fn p(x: f64, y: f64) -> Ponto2D {
    Ponto2D::novo(x, y)
}

/// Os dois documentos são iguais, com os números diferindo no máximo `tol` (compara o JSON).
pub fn proximos(a: &Documento2D, b: &Documento2D, tol: f64) -> Result<(), String> {
    let ja = serde_json::to_value(a).map_err(|e| e.to_string())?;
    let jb = serde_json::to_value(b).map_err(|e| e.to_string())?;
    json_proximo("", &ja, &jb, tol)
}

pub fn json_proximo(
    caminho: &str,
    a: &serde_json::Value,
    b: &serde_json::Value,
    tol: f64,
) -> Result<(), String> {
    use serde_json::Value::*;
    match (a, b) {
        (Number(x), Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            if (x - y).abs() <= tol * x.abs().max(y.abs()).max(1.0) {
                Ok(())
            } else {
                Err(format!("{caminho}: {x} != {y}"))
            }
        }
        (Array(x), Array(y)) => {
            if x.len() != y.len() {
                return Err(format!("{caminho}: tamanhos {} e {}", x.len(), y.len()));
            }
            for (i, (u, v)) in x.iter().zip(y).enumerate() {
                json_proximo(&format!("{caminho}[{i}]"), u, v, tol)?;
            }
            Ok(())
        }
        (Object(x), Object(y)) => {
            if x.len() != y.len() {
                return Err(format!("{caminho}: campos diferentes"));
            }
            for (k, u) in x {
                let Some(v) = y.get(k) else {
                    return Err(format!("{caminho}.{k}: falta"));
                };
                json_proximo(&format!("{caminho}.{k}"), u, v, tol)?;
            }
            Ok(())
        }
        _ if a == b => Ok(()),
        _ => Err(format!("{caminho}: {a} != {b}")),
    }
}
