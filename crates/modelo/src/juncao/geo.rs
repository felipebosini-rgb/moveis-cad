//! Geometria 2D de apoio da junção de paredes: vetores, distância, área com sinal, ponto mais
//! perto de um segmento e a grade de busca por caixa. É apoio da junção e do `cad2d`, não API:
//! o `cad2d` reexporta o que usa.
//!
//! Tudo em `f64`, em milímetros, sem alocar nada que dependa de ordem de tabela hash (a saída é
//! determinística).

use std::collections::HashMap;

/// Tolerância geométrica das vistas, em mm (1 µm, a mesma do `modelo`).
pub const TOL: f64 = crate::TOLERANCIA_POLIGONO;

pub type P = (f64, f64);

pub fn sub(a: P, b: P) -> P {
    (a.0 - b.0, a.1 - b.1)
}

pub fn soma(a: P, b: P) -> P {
    (a.0 + b.0, a.1 + b.1)
}

pub fn mul(a: P, k: f64) -> P {
    (a.0 * k, a.1 * k)
}

pub fn dot(a: P, b: P) -> f64 {
    a.0 * b.0 + a.1 * b.1
}

/// Produto vetorial (componente z).
pub fn cruz(a: P, b: P) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

pub fn norma(a: P) -> f64 {
    a.0.hypot(a.1)
}

pub fn dist(a: P, b: P) -> f64 {
    norma(sub(a, b))
}

pub fn finito(p: P) -> bool {
    p.0.is_finite() && p.1.is_finite()
}

/// Área com sinal (positiva no sentido anti-horário).
pub fn area_com_sinal(pts: &[P]) -> f64 {
    let n = pts.len();
    if n < 3 {
        return 0.0;
    }
    let o = pts[0];
    (0..n)
        .map(|i| {
            let (p, q) = (sub(pts[i], o), sub(pts[(i + 1) % n], o));
            cruz(p, q)
        })
        .sum::<f64>()
        / 2.0
}

/// Distância de `p` ao segmento `a`-`b` e o parâmetro (0 a 1) do pé da perpendicular.
pub fn ponto_a_segmento(p: P, a: P, b: P) -> (f64, f64) {
    let ab = sub(b, a);
    let l2 = dot(ab, ab);
    let t = if l2 <= 0.0 {
        0.0
    } else {
        (dot(sub(p, a), ab) / l2).clamp(0.0, 1.0)
    };
    (dist(p, soma(a, mul(ab, t))), t)
}

// ---------------------------------------------------------------------------------------
// Grade de busca por caixa
// ---------------------------------------------------------------------------------------

/// Máximo de células que uma caixa ocupa na grade; acima disso o item vai para a lista dos
/// "grandes" (comparados com todos), para uma parede de 1 000 km não gerar milhões de células.
const CELULAS_POR_ITEM: i64 = 64;

/// Grade uniforme de caixas: `candidatos` devolve, em ordem crescente e sem repetição, os itens
/// cuja caixa pode tocar a pedida (um item pode vir a mais, nunca a menos).
pub struct Grade {
    celula: f64,
    mapa: HashMap<(i64, i64), Vec<u32>>,
    grandes: Vec<u32>,
    total: u32,
}

impl Grade {
    pub fn nova(caixas: &[[f64; 4]], celula: f64) -> Self {
        let mut g = Grade {
            celula: celula.max(1.0),
            mapa: HashMap::new(),
            grandes: Vec::new(),
            total: u32::try_from(caixas.len()).unwrap_or(u32::MAX),
        };
        for (i, c) in caixas.iter().enumerate() {
            let i = i as u32;
            match g.celulas(c) {
                Some(((x0, y0), (x1, y1))) => {
                    for x in x0..=x1 {
                        for y in y0..=y1 {
                            g.mapa.entry((x, y)).or_default().push(i);
                        }
                    }
                }
                None => g.grandes.push(i),
            }
        }
        g
    }

    /// A faixa de células da caixa, ou `None` se são células demais (ou a caixa não é finita).
    fn celulas(&self, c: &[f64; 4]) -> Option<((i64, i64), (i64, i64))> {
        if !c.iter().all(|v| v.is_finite()) {
            return None;
        }
        let f = |v: f64| (v / self.celula).floor();
        let (x0, y0, x1, y1) = (f(c[0]), f(c[1]), f(c[2]), f(c[3]));
        if (x1 - x0 + 1.0) * (y1 - y0 + 1.0) > CELULAS_POR_ITEM as f64 {
            return None;
        }
        Some(((x0 as i64, y0 as i64), (x1 as i64, y1 as i64)))
    }

    pub fn candidatos(&self, caixa: &[f64; 4], folga: f64, saida: &mut Vec<u32>) {
        saida.clear();
        let c = [
            caixa[0] - folga,
            caixa[1] - folga,
            caixa[2] + folga,
            caixa[3] + folga,
        ];
        match self.celulas(&c) {
            Some(((x0, y0), (x1, y1))) => {
                for x in x0..=x1 {
                    for y in y0..=y1 {
                        if let Some(v) = self.mapa.get(&(x, y)) {
                            saida.extend_from_slice(v);
                        }
                    }
                }
                saida.extend_from_slice(&self.grandes);
            }
            None => saida.extend(0..self.total),
        }
        saida.sort_unstable();
        saida.dedup();
    }
}
