//! Geometria de apoio das alças: ponto do arco, ângulo varrido e o arco por três pontos.

use modelo::{Arco, Entidade2D, Ponto2D, Vetor3D};

/// O ponto (x, y) de um vetor 3D.
pub(crate) fn p2(v: Vetor3D) -> Ponto2D {
    Ponto2D::novo(v.x, v.y)
}

/// Distância entre dois pontos.
pub(crate) fn distancia(a: Ponto2D, b: Ponto2D) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// A entidade está no plano XY comum: as coordenadas do objeto (OCS) são as do desenho (extrusão
/// (0, 0, 1)). Só então ela tem alça (a conta da alça em outro plano seria outra).
pub fn no_plano(e: &Entidade2D) -> bool {
    let x = e.comuns.extrusao;
    x.x.abs() < 1e-12 && x.y.abs() < 1e-12 && x.z > 0.0
}

/// O ponto do círculo (ou do arco) no ângulo `graus`.
pub fn ponto_no_circulo(centro: Vetor3D, raio: f64, graus: f64) -> Ponto2D {
    let r = graus.to_radians();
    Ponto2D::novo(centro.x + raio * r.cos(), centro.y + raio * r.sin())
}

/// O ponto do arco no ângulo `graus`.
pub fn ponto_do_arco(a: &Arco, graus: f64) -> Ponto2D {
    ponto_no_circulo(a.centro, a.raio, graus)
}

/// O ângulo que o arco varre (anti-horário), em (0, 360]. Início e fim iguais varrem 360.
pub fn varredura_do_arco(a: &Arco) -> f64 {
    let v = a.angulo_fim - a.angulo_inicio;
    let v = v - 360.0 * (v / 360.0).floor();
    if v <= 0.0 { v + 360.0 } else { v }
}

/// O ponto do meio do arco.
pub fn meio_do_arco(a: &Arco) -> Ponto2D {
    ponto_do_arco(a, a.angulo_inicio + varredura_do_arco(a) / 2.0)
}

/// Graus em [0, 360). Um ângulo um nada abaixo de 0 vira 359,99999999999994, que se grava como 360:
/// vira 0.
pub fn normalizar_360(graus: f64) -> f64 {
    let r = graus - 360.0 * (graus / 360.0).floor();
    if r >= 360.0 - 1e-9 { 0.0 } else { r }
}

/// Tolerância de coincidência de um ponto com outro perto dele: 1e-9 relativo ao tamanho da
/// coordenada (mínimo 1e-9).
pub fn tolerancia_de_coincidencia(p: Ponto2D) -> f64 {
    1e-9 * p.x.abs().max(p.y.abs()).max(1.0)
}

/// O arco que passa por três pontos.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ArcoPorTresPontos {
    pub centro: Ponto2D,
    pub raio: f64,
    pub angulo_inicio: f64,
    pub angulo_fim: f64,
}

/// O arco pelos 3 pontos (início, um ponto do meio, fim), anti-horário de `a` a `b` passando por
/// `m`; se o sentido anti-horário passa pelo outro lado, o arco vai de `b` a `a`. `None` se os
/// pontos estão alinhados (ou dois deles coincidem).
pub(crate) fn arco_por_3_pontos(a: Ponto2D, m: Ponto2D, b: Ponto2D) -> Option<ArcoPorTresPontos> {
    // Relativo ao ponto `a`, para não perder algarismos longe da origem.
    let (bx, by) = (m.x - a.x, m.y - a.y);
    let (cx, cy) = (b.x - a.x, b.y - a.y);
    let d = 2.0 * (bx * cy - by * cx);
    let escala = bx.hypot(by).max(cx.hypot(cy));
    let valido = escala > 0.0
        && d.abs() > 1e-9 * escala * escala
        && (b.x - m.x).hypot(b.y - m.y) > 1e-9 * escala;
    if !valido {
        return None;
    }
    let b2 = bx * bx + by * by;
    let c2 = cx * cx + cy * cy;
    let ux = (cy * b2 - by * c2) / d;
    let uy = (bx * c2 - cx * b2) / d;
    let angulo = |dx: f64, dy: f64| normalizar_360(dy.atan2(dx).to_degrees());
    let ga = angulo(-ux, -uy);
    let gm = angulo(m.x - a.x - ux, m.y - a.y - uy);
    let gb = angulo(b.x - a.x - ux, b.y - a.y - uy);
    let (inicio, fim) = if normalizar_360(gm - ga) < normalizar_360(gb - ga) {
        (ga, gb)
    } else {
        (gb, ga)
    };
    Some(ArcoPorTresPontos {
        centro: Ponto2D::novo(a.x + ux, a.y + uy),
        raio: ux.hypot(uy),
        angulo_inicio: inicio,
        angulo_fim: fim,
    })
}
