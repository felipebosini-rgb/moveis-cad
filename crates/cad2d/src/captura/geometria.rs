//! Geometria pequena da captura: arcos, distâncias, interseções, tangentes e pés de
//! perpendicular. Tudo em `f64`, sem alocar (exceto as listas pequenas devolvidas por
//! [`interseccoes`]), e **nunca dá pânico com número ruim**: quem chama só entrega números
//! finitos, e cada função devolve "nenhum ponto" nos casos degenerados.

use std::f64::consts::{FRAC_PI_2, TAU};

use modelo::Ponto2D;

/// Tolerância relativa (à maior grandeza em jogo) das comparações de posição.
pub(super) const EPS: f64 = 1e-9;

pub(super) fn pt(x: f64, y: f64) -> Ponto2D {
    Ponto2D::novo(x, y)
}

pub(super) fn dist(a: Ponto2D, b: Ponto2D) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

pub(super) fn meio(a: Ponto2D, b: Ponto2D) -> Ponto2D {
    pt((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
}

pub(super) fn finito(p: Ponto2D) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

/// O ângulo em radianos levado para `[0, 2π)`.
pub(super) fn normalizar(a: f64) -> f64 {
    let r = a.rem_euclid(TAU);
    if r >= TAU { 0.0 } else { r }
}

/// Caixa envolvente.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Caixa {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Caixa {
    pub fn de_pontos(a: Ponto2D, b: Ponto2D) -> Self {
        Caixa {
            x0: a.x.min(b.x),
            y0: a.y.min(b.y),
            x1: a.x.max(b.x),
            y1: a.y.max(b.y),
        }
    }

    /// Quadrado de meio lado `r` em volta de `c`.
    pub fn em_volta(c: Ponto2D, r: f64) -> Self {
        Caixa {
            x0: c.x - r,
            y0: c.y - r,
            x1: c.x + r,
            y1: c.y + r,
        }
    }

    pub fn encosta(&self, o: &Caixa) -> bool {
        self.x0 <= o.x1 && o.x0 <= self.x1 && self.y0 <= o.y1 && o.y0 <= self.y1
    }

    pub fn uniao(&self, o: &Caixa) -> Caixa {
        Caixa {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }

    pub fn centro(&self) -> (f64, f64) {
        ((self.x0 + self.x1) / 2.0, (self.y0 + self.y1) / 2.0)
    }
}

// ---------------------------------------------------------------------------------------
// Segmento
// ---------------------------------------------------------------------------------------

/// O parâmetro `t` do pé de `q` na reta `a`-`b` (0 em `a`, 1 em `b`); `None` se `a == b`.
pub(super) fn parametro_na_reta(q: Ponto2D, a: Ponto2D, b: Ponto2D) -> Option<f64> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l2 = dx * dx + dy * dy;
    (l2 > 0.0 && l2.is_finite()).then(|| ((q.x - a.x) * dx + (q.y - a.y) * dy) / l2)
}

/// O ponto do segmento mais perto de `q`.
pub(super) fn mais_proximo_no_segmento(q: Ponto2D, a: Ponto2D, b: Ponto2D) -> Ponto2D {
    match parametro_na_reta(q, a, b) {
        None => a,
        Some(t) => {
            let t = t.clamp(0.0, 1.0);
            pt(a.x + t * (b.x - a.x), a.y + t * (b.y - a.y))
        }
    }
}

pub(super) fn distancia_ao_segmento(q: Ponto2D, a: Ponto2D, b: Ponto2D) -> f64 {
    dist(q, mais_proximo_no_segmento(q, a, b))
}

// ---------------------------------------------------------------------------------------
// Arco
// ---------------------------------------------------------------------------------------

/// Arco (ou círculo) no sentido anti-horário: do ângulo `inicio` varrendo `varre` radianos.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Arco {
    pub centro: Ponto2D,
    pub raio: f64,
    /// Em `[0, 2π)`.
    pub inicio: f64,
    /// Em `(0, 2π]`; `2π` é o círculo.
    pub varre: f64,
    /// A ponta inicial é livre (não encosta noutro trecho da mesma polilinha).
    pub livre_inicio: bool,
    pub livre_fim: bool,
}

impl Arco {
    /// Arco do ângulo `inicio` ao `fim` (radianos, anti-horário). Varredura nula ou negativa
    /// ganha uma volta (como o desenho faz com `fim <= inicio`).
    pub fn de_angulos(centro: Ponto2D, raio: f64, inicio: f64, fim: f64) -> Self {
        let mut varre = fim - inicio;
        if varre.is_nan() {
            varre = 0.0;
        }
        varre = varre.rem_euclid(TAU);
        if varre <= 0.0 {
            varre = TAU;
        }
        Arco {
            centro,
            raio,
            inicio: normalizar(inicio),
            varre,
            livre_inicio: true,
            livre_fim: true,
        }
    }

    pub fn circulo(centro: Ponto2D, raio: f64) -> Self {
        Arco {
            centro,
            raio,
            inicio: 0.0,
            varre: TAU,
            livre_inicio: false,
            livre_fim: false,
        }
    }

    pub fn e_circulo(&self) -> bool {
        self.varre >= TAU - 1e-12
    }

    pub fn ponto_em(&self, ang: f64) -> Ponto2D {
        let (s, c) = ang.sin_cos();
        pt(self.centro.x + self.raio * c, self.centro.y + self.raio * s)
    }

    pub fn ponto_inicial(&self) -> Ponto2D {
        self.ponto_em(self.inicio)
    }

    pub fn ponto_final(&self) -> Ponto2D {
        self.ponto_em(self.inicio + self.varre)
    }

    pub fn ponto_do_meio(&self) -> Ponto2D {
        self.ponto_em(self.inicio + self.varre / 2.0)
    }

    /// Ponto do quadrante `k` (a cada 90°, a partir de 0°): centro mais ou menos o raio nos
    /// eixos. Sem seno nem cosseno, para sair exato (`k % 4`).
    pub fn quadrante(&self, k: u32) -> Ponto2D {
        let (cx, cy, r) = (self.centro.x, self.centro.y, self.raio);
        match k % 4 {
            0 => pt(cx + r, cy),
            1 => pt(cx, cy + r),
            2 => pt(cx - r, cy),
            _ => pt(cx, cy - r),
        }
    }

    /// O ângulo está na varredura (com uma folga angular `eps` nas pontas)?
    pub fn contem_angulo(&self, ang: f64, eps: f64) -> bool {
        if self.e_circulo() {
            return true;
        }
        let rel = normalizar(ang - self.inicio);
        rel <= self.varre + eps || rel >= TAU - eps
    }

    /// O ponto (que está no círculo do arco) está na varredura?
    pub fn contem_ponto(&self, p: Ponto2D) -> bool {
        let ang = (p.y - self.centro.y).atan2(p.x - self.centro.x);
        self.contem_angulo(ang, EPS)
    }

    pub fn caixa(&self) -> Caixa {
        if self.e_circulo() {
            return Caixa::em_volta(self.centro, self.raio);
        }
        let mut c = Caixa::de_pontos(self.ponto_inicial(), self.ponto_final());
        for k in 0..4 {
            let ang = FRAC_PI_2 * f64::from(k);
            if self.contem_angulo(ang, 0.0) {
                let q = self.ponto_em(ang);
                c = c.uniao(&Caixa::de_pontos(q, q));
            }
        }
        c
    }

    /// Distância de `q` ao arco.
    pub fn distancia(&self, q: Ponto2D) -> f64 {
        let ang = (q.y - self.centro.y).atan2(q.x - self.centro.x);
        if self.contem_angulo(ang, 0.0) {
            (dist(q, self.centro) - self.raio).abs()
        } else {
            dist(q, self.ponto_inicial()).min(dist(q, self.ponto_final()))
        }
    }

    /// O ponto do arco mais perto de `q` (o do centro, qualquer um: o inicial).
    pub fn mais_proximo(&self, q: Ponto2D) -> Ponto2D {
        let d = dist(q, self.centro);
        let ang = (q.y - self.centro.y).atan2(q.x - self.centro.x);
        if d > 0.0 && self.contem_angulo(ang, 0.0) {
            self.ponto_em(ang)
        } else if self.e_circulo() || dist(q, self.ponto_inicial()) <= dist(q, self.ponto_final()) {
            self.ponto_inicial()
        } else {
            self.ponto_final()
        }
    }
}

// ---------------------------------------------------------------------------------------
// Interseções
// ---------------------------------------------------------------------------------------

/// Um dos dois trechos de uma interseção: segmento `a`-`b` ou arco.
#[derive(Clone, Copy, Debug)]
pub(super) enum Trecho {
    Segmento(Ponto2D, Ponto2D),
    Arco(Arco),
}

impl Trecho {
    /// O ponto (que está na reta ou no círculo do trecho) está no trecho de verdade?
    fn contem(&self, p: Ponto2D) -> bool {
        match self {
            Trecho::Segmento(a, b) => {
                let Some(t) = parametro_na_reta(p, *a, *b) else {
                    return false;
                };
                (-EPS..=1.0 + EPS).contains(&t)
            }
            Trecho::Arco(g) => g.contem_ponto(p),
        }
    }
}

/// As interseções das **portadoras** (reta inteira, círculo inteiro) dos dois trechos, cada uma
/// com `true` se cai nos dois trechos de verdade (interseção) ou `false` se só na extensão de
/// um deles ou dos dois (interseção aparente). Retas paralelas, círculos concêntricos e trechos
/// degenerados não dão ponto. No máximo dois pontos.
pub(super) fn interseccoes(a: &Trecho, b: &Trecho) -> Vec<(Ponto2D, bool)> {
    let mut brutos: Vec<Ponto2D> = Vec::with_capacity(2);
    match (a, b) {
        (Trecho::Segmento(a1, a2), Trecho::Segmento(b1, b2)) => {
            if let Some(p) = reta_reta(*a1, *a2, *b1, *b2) {
                brutos.push(p);
            }
        }
        (Trecho::Segmento(p1, p2), Trecho::Arco(g))
        | (Trecho::Arco(g), Trecho::Segmento(p1, p2)) => {
            brutos.extend(reta_circulo(*p1, *p2, g.centro, g.raio));
        }
        (Trecho::Arco(g), Trecho::Arco(h)) => {
            brutos.extend(circulo_circulo(g.centro, g.raio, h.centro, h.raio));
        }
    }
    brutos
        .into_iter()
        .filter(|p| finito(*p))
        .map(|p| (p, a.contem(p) && b.contem(p)))
        .collect()
}

fn reta_reta(a1: Ponto2D, a2: Ponto2D, b1: Ponto2D, b2: Ponto2D) -> Option<Ponto2D> {
    let (d1x, d1y) = (a2.x - a1.x, a2.y - a1.y);
    let (d2x, d2y) = (b2.x - b1.x, b2.y - b1.y);
    let den = d1x * d2y - d1y * d2x;
    let escala = (d1x.hypot(d1y) * d2x.hypot(d2y)).max(f64::MIN_POSITIVE);
    // Paralelas (ou quase): o seno entre as retas é desprezível.
    if !(den.abs() > 1e-12 * escala) {
        return None;
    }
    let t = ((b1.x - a1.x) * d2y - (b1.y - a1.y) * d2x) / den;
    Some(pt(a1.x + t * d1x, a1.y + t * d1y))
}

fn reta_circulo(p1: Ponto2D, p2: Ponto2D, c: Ponto2D, r: f64) -> Vec<Ponto2D> {
    let (dx, dy) = (p2.x - p1.x, p2.y - p1.y);
    let a = dx * dx + dy * dy;
    if !(a > 0.0 && a.is_finite() && r > 0.0) {
        return Vec::new();
    }
    let (fx, fy) = (p1.x - c.x, p1.y - c.y);
    let b = 2.0 * (fx * dx + fy * dy);
    let cc = fx * fx + fy * fy - r * r;
    let mut disc = b * b - 4.0 * a * cc;
    // Tangente (ou quase): o discriminante some no erro de arredondamento.
    let folga = 1e-12 * (b * b).max((4.0 * a * cc).abs());
    if disc < 0.0 {
        if disc < -folga {
            return Vec::new();
        }
        disc = 0.0;
    }
    let raiz = disc.sqrt();
    let ts = [(-b - raiz) / (2.0 * a), (-b + raiz) / (2.0 * a)];
    let mut saida = Vec::with_capacity(2);
    for (i, t) in ts.iter().enumerate() {
        if i == 1 && raiz == 0.0 {
            break;
        }
        saida.push(pt(p1.x + t * dx, p1.y + t * dy));
    }
    saida
}

fn circulo_circulo(c1: Ponto2D, r1: f64, c2: Ponto2D, r2: f64) -> Vec<Ponto2D> {
    let d = dist(c1, c2);
    if !(d > 0.0 && d.is_finite() && r1 > 0.0 && r2 > 0.0) {
        return Vec::new();
    }
    let folga = EPS * (r1 + r2 + d);
    if d > r1 + r2 + folga || d < (r1 - r2).abs() - folga {
        return Vec::new();
    }
    let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
    let h = (r1 * r1 - a * a).max(0.0).sqrt();
    let (ux, uy) = ((c2.x - c1.x) / d, (c2.y - c1.y) / d);
    let (mx, my) = (c1.x + a * ux, c1.y + a * uy);
    if h <= folga {
        return vec![pt(mx, my)];
    }
    vec![pt(mx - h * uy, my + h * ux), pt(mx + h * uy, my - h * ux)]
}

// ---------------------------------------------------------------------------------------
// Perpendicular, tangente
// ---------------------------------------------------------------------------------------

/// Os pontos do trecho onde a perpendicular desde `base` chega: o pé no segmento (se cai nele)
/// ou os dois pontos do círculo em linha com o centro (os que estão na varredura do arco).
pub(super) fn pes_da_perpendicular(trecho: &Trecho, base: Ponto2D) -> Vec<Ponto2D> {
    match trecho {
        Trecho::Segmento(a, b) => match parametro_na_reta(base, *a, *b) {
            Some(t) if (-EPS..=1.0 + EPS).contains(&t) => {
                let t = t.clamp(0.0, 1.0);
                vec![pt(a.x + t * (b.x - a.x), a.y + t * (b.y - a.y))]
            }
            _ => Vec::new(),
        },
        Trecho::Arco(g) => {
            let d = dist(base, g.centro);
            if !(d > 0.0 && d.is_finite()) {
                return Vec::new();
            }
            let ang = (base.y - g.centro.y).atan2(base.x - g.centro.x);
            [ang, ang + std::f64::consts::PI]
                .into_iter()
                .filter(|a| g.contem_angulo(*a, EPS))
                .map(|a| g.ponto_em(a))
                .collect()
        }
    }
}

/// Os pontos de tangência das tangentes ao círculo do arco traçadas desde `base` (os que estão
/// na varredura). `base` dentro do círculo não tem tangente.
pub(super) fn pontos_de_tangencia(g: &Arco, base: Ponto2D) -> Vec<Ponto2D> {
    let d = dist(base, g.centro);
    if !(d.is_finite() && d > 0.0 && g.raio > 0.0) || d < g.raio * (1.0 - EPS) {
        return Vec::new();
    }
    let ang = (base.y - g.centro.y).atan2(base.x - g.centro.x);
    let alfa = (g.raio / d).min(1.0).acos();
    let mut v: Vec<Ponto2D> = [ang + alfa, ang - alfa]
        .into_iter()
        .filter(|a| g.contem_angulo(*a, EPS))
        .map(|a| g.ponto_em(a))
        .collect();
    if alfa == 0.0 {
        v.truncate(1);
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn arco_de_angulos_e_varredura() {
        let g = Arco::de_angulos(pt(0.0, 0.0), 1.0, 0.0, FRAC_PI_2);
        assert!((g.varre - FRAC_PI_2).abs() < 1e-12);
        // Fim igual ao início: uma volta, como o desenho.
        assert!(Arco::de_angulos(pt(0.0, 0.0), 1.0, 1.0, 1.0).e_circulo());
        // Passando de 0: de 350 a 10 graus são 20 graus.
        let g = Arco::de_angulos(pt(0.0, 0.0), 1.0, 350f64.to_radians(), 10f64.to_radians());
        assert!((g.varre - 20f64.to_radians()).abs() < 1e-12);
        assert!(g.contem_angulo(0.0, 0.0));
        assert!(!g.contem_angulo(std::f64::consts::PI, 0.0));
    }

    #[test]
    fn caixa_do_arco_inclui_os_quadrantes_da_varredura() {
        // De 45 a 135 graus passa pelo quadrante de 90.
        let g = Arco::de_angulos(pt(0.0, 0.0), 10.0, 45f64.to_radians(), 135f64.to_radians());
        let c = g.caixa();
        assert!((c.y1 - 10.0).abs() < 1e-9);
        assert!(c.x0 < 0.0 && c.x1 > 0.0);
    }

    #[test]
    fn interseccao_de_segmentos_e_extensao() {
        let a = Trecho::Segmento(pt(0.0, 0.0), pt(10.0, 0.0));
        let b = Trecho::Segmento(pt(5.0, -5.0), pt(5.0, 5.0));
        let r = interseccoes(&a, &b);
        assert_eq!(r.len(), 1);
        assert!(r[0].1 && (r[0].0.x - 5.0).abs() < 1e-9);
        // O segundo não chega: só na extensão.
        let c = Trecho::Segmento(pt(20.0, -5.0), pt(20.0, 5.0));
        let r = interseccoes(&a, &c);
        assert_eq!(r.len(), 1);
        assert!(!r[0].1 && (r[0].0.x - 20.0).abs() < 1e-9);
        // Paralelas e degenerado: nada.
        let p = Trecho::Segmento(pt(0.0, 1.0), pt(10.0, 1.0));
        assert!(interseccoes(&a, &p).is_empty());
        let z = Trecho::Segmento(pt(1.0, 1.0), pt(1.0, 1.0));
        assert!(interseccoes(&a, &z).is_empty());
    }

    #[test]
    fn interseccao_reta_circulo_e_circulo_circulo() {
        let c = Trecho::Arco(Arco::circulo(pt(0.0, 0.0), 10.0));
        let r = Trecho::Segmento(pt(-20.0, 0.0), pt(20.0, 0.0));
        let v = interseccoes(&r, &c);
        assert_eq!(v.len(), 2);
        assert!(v.iter().all(|(_, real)| *real));
        // Tangente: um ponto só.
        let t = Trecho::Segmento(pt(-20.0, 10.0), pt(20.0, 10.0));
        assert_eq!(interseccoes(&t, &c).len(), 1);
        // Dois círculos.
        let d = Trecho::Arco(Arco::circulo(pt(10.0, 0.0), 10.0));
        let v = interseccoes(&c, &d);
        assert_eq!(v.len(), 2);
        assert!(v.iter().all(|(p, _)| (p.x - 5.0).abs() < 1e-9));
        // Concêntricos e afastados: nada.
        let e = Trecho::Arco(Arco::circulo(pt(0.0, 0.0), 5.0));
        assert!(interseccoes(&c, &e).is_empty());
        let f = Trecho::Arco(Arco::circulo(pt(100.0, 0.0), 5.0));
        assert!(interseccoes(&c, &f).is_empty());
    }

    #[test]
    fn arco_so_vale_na_varredura() {
        // Meio círculo de cima; a reta horizontal pelo centro cruza o círculo em (±10, 0), que
        // são as pontas do arco: ainda reais (folga). A vertical só cruza em cima (real) e embaixo
        // (extensão).
        let arco = Trecho::Arco(Arco::de_angulos(
            pt(0.0, 0.0),
            10.0,
            0.0,
            std::f64::consts::PI,
        ));
        let v = Trecho::Segmento(pt(0.0, -20.0), pt(0.0, 20.0));
        let r = interseccoes(&v, &arco);
        assert_eq!(r.len(), 2);
        assert_eq!(r.iter().filter(|(_, real)| *real).count(), 1);
    }

    #[test]
    fn perpendicular_e_tangente() {
        let s = Trecho::Segmento(pt(0.0, 0.0), pt(10.0, 0.0));
        let pes = pes_da_perpendicular(&s, pt(4.0, 7.0));
        assert_eq!(pes.len(), 1);
        assert!((pes[0].x - 4.0).abs() < 1e-12 && pes[0].y.abs() < 1e-12);
        // O pé cai fora do segmento: nada.
        assert!(pes_da_perpendicular(&s, pt(20.0, 7.0)).is_empty());
        // Círculo: dois pontos em linha com o centro.
        let c = Trecho::Arco(Arco::circulo(pt(0.0, 0.0), 10.0));
        assert_eq!(pes_da_perpendicular(&c, pt(30.0, 0.0)).len(), 2);
        assert!(pes_da_perpendicular(&c, pt(0.0, 0.0)).is_empty());
        // Tangentes desde (20, 0) ao círculo de raio 10: ponto em x = 5.
        let g = Arco::circulo(pt(0.0, 0.0), 10.0);
        let t = pontos_de_tangencia(&g, pt(20.0, 0.0));
        assert_eq!(t.len(), 2);
        assert!(t.iter().all(|p| (p.x - 5.0).abs() < 1e-9));
        // Dentro do círculo: nenhuma. Em cima do círculo: uma só.
        assert!(pontos_de_tangencia(&g, pt(1.0, 1.0)).is_empty());
        assert_eq!(pontos_de_tangencia(&g, pt(10.0, 0.0)).len(), 1);
    }

    #[test]
    fn distancia_e_mais_proximo_do_arco() {
        let g = Arco::de_angulos(pt(0.0, 0.0), 10.0, 0.0, FRAC_PI_2);
        assert!((g.distancia(pt(20.0, 0.0)) - 10.0).abs() < 1e-9);
        // Fora da varredura: a ponta mais perto.
        let q = pt(-5.0, -5.0);
        assert!((g.distancia(q) - dist(q, pt(10.0, 0.0)).min(dist(q, pt(0.0, 10.0)))).abs() < 1e-9);
        let p = g.mais_proximo(pt(7.0, 7.0));
        assert!((p.x - 10.0 / 2f64.sqrt()).abs() < 1e-9);
        // No centro: sem direção, devolve uma ponta (sem pânico).
        assert!(finito(g.mais_proximo(pt(0.0, 0.0))));
    }
}
