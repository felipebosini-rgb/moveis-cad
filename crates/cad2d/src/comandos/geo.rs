//! Geometria dos comandos: o **caminho** (linha, arco, círculo e polilinha como uma sequência de
//! trechos retos e em arco), as curvas e as interseções.
//!
//! # Tolerâncias (todas documentadas aqui)
//!
//! - **Coincidência de pontos** ([`tolerancia`]): `1e-9` relativo ao tamanho das coordenadas
//!   (mínimo `1e-9` na unidade do desenho; em mm, um nanômetro). É a mesma de
//!   `edicao::tolerancia_de_coincidencia`.
//! - **Parâmetro** (fração do trecho, de 0 a 1): `1e-9`.
//! - **Ângulo**: `1e-9` rad.
//! - **Comprimento mínimo de um trecho**: abaixo de [`tolerancia`] o trecho é degenerado e é
//!   ignorado nas interseções (nunca divide por ele).
//! - **Bojo extremo**: `|bojo| > BOJO_MAXIMO` (ou não finito) deixa o trecho inválido
//!   ([`Trecho::valido`]); o comando recusa em vez de fazer conta com raio infinito.
//!
//! Nada aqui entra em pânico nem fica em laço sem fim com número não finito: entrada com NaN ou
//! infinito dá trecho inválido e as interseções devolvem vazio.

use std::f64::consts::{PI, TAU};

use modelo::{Arco, Circulo, Forma2D, Polilinha, Ponto2D, VerticePoli, Vetor3D};

/// Maior bojo aceito (`tan(θ/4)`; 1e6 equivale a um arco de 359,9999°).
pub const BOJO_MAXIMO: f64 = 1.0e6;

/// Tolerância de coincidência de pontos perto de `p`.
pub fn tolerancia(p: Ponto2D) -> f64 {
    1e-9 * p.x.abs().max(p.y.abs()).max(1.0)
}

/// Os pontos coincidem (dentro de [`tolerancia`])?
pub fn mesmo_ponto(a: Ponto2D, b: Ponto2D) -> bool {
    dist(a, b) <= tolerancia(a).max(tolerancia(b))
}

pub fn p(x: f64, y: f64) -> Ponto2D {
    Ponto2D::novo(x, y)
}

pub fn dist(a: Ponto2D, b: Ponto2D) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

pub fn p2(v: Vetor3D) -> Ponto2D {
    Ponto2D::novo(v.x, v.y)
}

pub fn finito(a: Ponto2D) -> bool {
    a.x.is_finite() && a.y.is_finite()
}

/// Ângulo (rad) do vetor de `c` a `q`.
pub fn angulo(c: Ponto2D, q: Ponto2D) -> f64 {
    (q.y - c.y).atan2(q.x - c.x)
}

/// Leva um ângulo (rad) a `[0, 2π)`.
pub fn norm_2pi(a: f64) -> f64 {
    let r = a.rem_euclid(TAU);
    if r >= TAU { 0.0 } else { r }
}

/// A distância angular anti-horária de `de` até `ate`, em `[0, 2π)`.
pub fn ccw(de: f64, ate: f64) -> f64 {
    norm_2pi(ate - de)
}

pub fn em_polar(c: Ponto2D, r: f64, a: f64) -> Ponto2D {
    p(c.x + r * a.cos(), c.y + r * a.sin())
}

// ---------------------------------------------------------------------------------------
// Trecho
// ---------------------------------------------------------------------------------------

/// Um trecho de caminho: reto (`bojo == 0`) ou em arco de `a` até `b` com o bojo do DXF
/// (`tan(θ/4)`, positivo = anti-horário).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trecho {
    pub a: Ponto2D,
    pub b: Ponto2D,
    pub bojo: f64,
}

/// O arco anti-horário de um trecho.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArcoCcw {
    pub c: Ponto2D,
    pub r: f64,
    pub ini: f64,
    pub varre: f64,
}

impl ArcoCcw {
    pub fn fim(&self) -> f64 {
        self.ini + self.varre
    }
    /// O ângulo `a` está no arco (com tolerância)?
    pub fn contem_angulo(&self, a: f64) -> bool {
        if self.varre >= TAU - 1e-12 {
            return true;
        }
        let d = ccw(self.ini, a);
        d <= self.varre + 1e-9 || d >= TAU - 1e-9
    }
}

impl Trecho {
    pub fn reto(a: Ponto2D, b: Ponto2D) -> Self {
        Trecho { a, b, bojo: 0.0 }
    }

    pub fn corda(&self) -> f64 {
        dist(self.a, self.b)
    }

    /// Números finitos, bojo dentro do limite.
    pub fn valido(&self) -> bool {
        finito(self.a) && finito(self.b) && self.bojo.is_finite() && self.bojo.abs() <= BOJO_MAXIMO
    }

    pub fn e_arco(&self) -> bool {
        self.bojo != 0.0
    }

    /// O ângulo varrido, com sinal (rad).
    pub fn theta(&self) -> f64 {
        4.0 * self.bojo.atan()
    }

    /// O trecho é um ponto (corda abaixo da tolerância)?
    pub fn degenerado(&self) -> bool {
        self.corda() <= tolerancia(self.a)
    }

    /// Centro, raio e arco anti-horário. `None` se reto, degenerado ou inválido.
    pub fn arco(&self) -> Option<ArcoCcw> {
        if !self.valido() || !self.e_arco() || self.degenerado() {
            return None;
        }
        let th = self.theta();
        let l = self.corda();
        let r = l / (2.0 * (th.abs() / 2.0).sin());
        if !r.is_finite() || r <= 0.0 {
            return None;
        }
        let (mx, my) = ((self.a.x + self.b.x) / 2.0, (self.a.y + self.b.y) / 2.0);
        let (nx, ny) = (-(self.b.y - self.a.y) / l, (self.b.x - self.a.x) / l);
        let d = (l / 2.0) / (th / 2.0).tan();
        let c = p(mx + nx * d, my + ny * d);
        if !finito(c) {
            return None;
        }
        let ini = if th > 0.0 {
            angulo(c, self.a)
        } else {
            angulo(c, self.b)
        };
        Some(ArcoCcw {
            c,
            r,
            ini: norm_2pi(ini),
            varre: th.abs(),
        })
    }

    pub fn comprimento(&self) -> f64 {
        match self.arco() {
            Some(a) => a.r * a.varre,
            None => self.corda(),
        }
    }

    /// O ponto à fração `t` do trecho (0 = `a`, 1 = `b`; nos arcos a fração é do ângulo).
    pub fn ponto_em(&self, t: f64) -> Ponto2D {
        match self.arco() {
            None => p(
                self.a.x + (self.b.x - self.a.x) * t,
                self.a.y + (self.b.y - self.a.y) * t,
            ),
            Some(a) => {
                let ang = if self.bojo > 0.0 {
                    a.ini + a.varre * t
                } else {
                    a.ini + a.varre * (1.0 - t)
                };
                em_polar(a.c, a.r, ang)
            }
        }
    }

    /// A fração do trecho do ponto `q` (a projeção, nos retos; o ângulo, nos arcos). Fora do trecho
    /// dá menos que 0 ou mais que 1 (nos retos); nos arcos, o que cai na "folga" do círculo vai ao
    /// lado mais perto.
    pub fn fracao_de(&self, q: Ponto2D) -> f64 {
        match self.arco() {
            None => {
                let (dx, dy) = (self.b.x - self.a.x, self.b.y - self.a.y);
                let l2 = dx * dx + dy * dy;
                if l2 <= 0.0 {
                    return 0.0;
                }
                ((q.x - self.a.x) * dx + (q.y - self.a.y) * dy) / l2
            }
            Some(a) => {
                let aq = angulo(a.c, q);
                let d = if self.bojo > 0.0 {
                    ccw(a.ini, aq)
                } else {
                    ccw(aq, a.ini + a.varre)
                };
                let t = d / a.varre;
                if t > 1.0 {
                    // Na folga do círculo: o lado mais perto.
                    let folga = TAU - a.varre;
                    if (t - 1.0) * a.varre < folga / 2.0 {
                        1.0 + (t - 1.0)
                    } else {
                        t - TAU / a.varre
                    }
                } else {
                    t
                }
            }
        }
    }

    /// O trecho entre as frações `t0` e `t1` (`t0 < t1`).
    pub fn sub(&self, t0: f64, t1: f64) -> Trecho {
        let a = if t0 <= 0.0 { self.a } else { self.ponto_em(t0) };
        let b = if t1 >= 1.0 { self.b } else { self.ponto_em(t1) };
        let bojo = if self.e_arco() {
            (self.theta() * (t1 - t0) / 4.0).tan()
        } else {
            0.0
        };
        Trecho { a, b, bojo }
    }

    /// O mesmo trecho no sentido contrário.
    pub fn inverso(&self) -> Trecho {
        Trecho {
            a: self.b,
            b: self.a,
            bojo: -self.bojo,
        }
    }

    /// A direção da tangente no começo (`inicio`) ou no fim do trecho, unitária.
    pub fn tangente(&self, no_inicio: bool) -> Option<(f64, f64)> {
        match self.arco() {
            None => {
                let l = self.corda();
                if l <= 0.0 {
                    return None;
                }
                Some(((self.b.x - self.a.x) / l, (self.b.y - self.a.y) / l))
            }
            Some(a) => {
                let q = if no_inicio { self.a } else { self.b };
                let (rx, ry) = (q.x - a.c.x, q.y - a.c.y);
                let l = rx.hypot(ry);
                if l <= 0.0 {
                    return None;
                }
                let s = if self.bojo > 0.0 { 1.0 } else { -1.0 };
                Some((-ry / l * s, rx / l * s))
            }
        }
    }

    /// A caixa do trecho.
    pub fn caixa(&self) -> (Ponto2D, Ponto2D) {
        let mut min = p(self.a.x.min(self.b.x), self.a.y.min(self.b.y));
        let mut max = p(self.a.x.max(self.b.x), self.a.y.max(self.b.y));
        if let Some(a) = self.arco() {
            for k in 0..4 {
                let ang = f64::from(k) * PI / 2.0;
                if a.contem_angulo(ang) {
                    let q = em_polar(a.c, a.r, ang);
                    min = p(min.x.min(q.x), min.y.min(q.y));
                    max = p(max.x.max(q.x), max.y.max(q.y));
                }
            }
        }
        (min, max)
    }

    /// O ponto do trecho mais perto de `q` e a fração dele.
    pub fn mais_proximo(&self, q: Ponto2D) -> (f64, Ponto2D) {
        match self.arco() {
            None => {
                let t = self.fracao_de(q).clamp(0.0, 1.0);
                (t, self.ponto_em(t))
            }
            Some(a) => {
                let mut t = self.fracao_de(q);
                if !(0.0..=1.0).contains(&t) {
                    // Fora do arco: a ponta mais perto.
                    t = if dist(q, self.a) <= dist(q, self.b) {
                        0.0
                    } else {
                        1.0
                    };
                }
                let _ = a;
                (t, self.ponto_em(t))
            }
        }
    }
}

/// O bojo de um arco de varredura `theta` (rad, com sinal).
pub fn bojo_de(theta: f64) -> f64 {
    (theta / 4.0).tan()
}

// ---------------------------------------------------------------------------------------
// Caminho
// ---------------------------------------------------------------------------------------

/// Uma sequência de trechos ligados (o fim de um é o começo do próximo). `fechado`: o último
/// trecho termina no começo do primeiro.
#[derive(Clone, Debug, PartialEq)]
pub struct Caminho {
    pub trechos: Vec<Trecho>,
    pub fechado: bool,
}

/// De que entidade o caminho veio (para a volta).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origem {
    Linha,
    Arco,
    Circulo,
    Polilinha,
}

impl Caminho {
    /// O caminho de uma linha, arco, círculo ou polilinha (no plano XY, números finitos). `None`
    /// para as outras formas, para números que não são finitos e para o trecho com bojo extremo.
    pub fn de_forma(f: &Forma2D) -> Option<(Caminho, Origem)> {
        let (c, o) = match f {
            Forma2D::Linha(l) => (
                Caminho {
                    trechos: vec![Trecho::reto(p2(l.inicio), p2(l.fim))],
                    fechado: false,
                },
                Origem::Linha,
            ),
            Forma2D::Arco(a) => {
                if !(a.raio.is_finite()
                    && a.raio > 0.0
                    && a.centro.x.is_finite()
                    && a.centro.y.is_finite()
                    && a.angulo_inicio.is_finite()
                    && a.angulo_fim.is_finite())
                {
                    return None;
                }
                let c = p2(a.centro);
                let ini = a.angulo_inicio.to_radians();
                let mut varre = norm_2pi((a.angulo_fim - a.angulo_inicio).to_radians());
                if varre <= 1e-12 {
                    varre = TAU;
                }
                if varre >= TAU - 1e-9 {
                    // 360 graus: dois semicírculos, como o círculo.
                    return Some((circulo_como_caminho(c, a.raio, ini), Origem::Arco));
                }
                let (pa, pb) = (em_polar(c, a.raio, ini), em_polar(c, a.raio, ini + varre));
                (
                    Caminho {
                        trechos: vec![Trecho {
                            a: pa,
                            b: pb,
                            bojo: bojo_de(varre),
                        }],
                        fechado: false,
                    },
                    Origem::Arco,
                )
            }
            Forma2D::Circulo(ci) => {
                if !(ci.raio.is_finite()
                    && ci.raio > 0.0
                    && ci.centro.x.is_finite()
                    && ci.centro.y.is_finite())
                {
                    return None;
                }
                (
                    circulo_como_caminho(p2(ci.centro), ci.raio, 0.0),
                    Origem::Circulo,
                )
            }
            Forma2D::Polilinha(pl) => (caminho_da_polilinha(pl)?, Origem::Polilinha),
            _ => return None,
        };
        if c.trechos.iter().all(Trecho::valido) {
            Some((c, o))
        } else {
            None
        }
    }

    pub fn n(&self) -> usize {
        self.trechos.len()
    }

    pub fn inicio(&self) -> Option<Ponto2D> {
        self.trechos.first().map(|t| t.a)
    }

    pub fn fim(&self) -> Option<Ponto2D> {
        self.trechos.last().map(|t| t.b)
    }

    pub fn comprimento(&self) -> f64 {
        self.trechos.iter().map(Trecho::comprimento).sum()
    }

    /// A caixa do caminho.
    pub fn caixa(&self) -> Option<(Ponto2D, Ponto2D)> {
        let mut it = self.trechos.iter().map(Trecho::caixa);
        let (mut min, mut max) = it.next()?;
        for (a, b) in it {
            min = p(min.x.min(a.x), min.y.min(a.y));
            max = p(max.x.max(b.x), max.y.max(b.y));
        }
        Some((min, max))
    }

    /// O parâmetro `s` (trecho + fração) e o ponto do caminho mais perto de `q`, e a distância.
    pub fn mais_proximo(&self, q: Ponto2D) -> Option<(f64, Ponto2D, f64)> {
        let mut melhor: Option<(f64, Ponto2D, f64)> = None;
        for (i, t) in self.trechos.iter().enumerate() {
            let (f, pt) = t.mais_proximo(q);
            let d = dist(pt, q);
            if melhor.is_none_or(|(_, _, m)| d < m) {
                melhor = Some((i as f64 + f, pt, d));
            }
        }
        melhor
    }

    /// O ponto no parâmetro `s`.
    pub fn ponto_em(&self, s: f64) -> Ponto2D {
        let n = self.trechos.len();
        if n == 0 {
            return Ponto2D::novo(0.0, 0.0);
        }
        let i = (s.floor().max(0.0) as usize).min(n - 1);
        self.trechos[i].ponto_em(s - i as f64)
    }

    /// O caminho aberto entre os parâmetros `s0` e `s1`. Num caminho fechado `s1` pode passar de
    /// `n` (dá a volta); em aberto exige `s0 <= s1`. Trechos menores que a tolerância somem.
    pub fn extrair(&self, s0: f64, s1: f64) -> Caminho {
        let n = self.trechos.len();
        let mut saida: Vec<Trecho> = Vec::new();
        if n == 0 || s0.is_nan() || s1.is_nan() || s1 <= s0 {
            return Caminho {
                trechos: saida,
                fechado: false,
            };
        }
        let primeiro = s0.floor() as i64;
        let ultimo = (s1.ceil() as i64 - 1).max(primeiro);
        for k in primeiro..=ultimo {
            let i = (k.rem_euclid(n as i64)) as usize;
            let ini = (s0 - k as f64).max(0.0);
            let fim = (s1 - k as f64).min(1.0);
            if fim - ini <= 1e-12 {
                continue;
            }
            let t = self.trechos[i].sub(ini, fim);
            if !t.degenerado() {
                saida.push(t);
            }
        }
        Caminho {
            trechos: saida,
            fechado: false,
        }
    }

    /// Uma cópia com o sentido contrário.
    pub fn inverso(&self) -> Caminho {
        Caminho {
            trechos: self.trechos.iter().rev().map(Trecho::inverso).collect(),
            fechado: self.fechado,
        }
    }

    /// Os vértices da polilinha equivalente (com o bojo de cada trecho). Num caminho fechado o
    /// último vértice não repete o primeiro.
    pub fn vertices(&self) -> Vec<VerticePoli> {
        let mut v: Vec<VerticePoli> = self
            .trechos
            .iter()
            .map(|t| VerticePoli::novo(t.a.x, t.a.y, t.bojo))
            .collect();
        if !self.fechado
            && let Some(u) = self.trechos.last()
        {
            v.push(VerticePoli::novo(u.b.x, u.b.y, 0.0));
        }
        v
    }

    /// A polilinha equivalente (com a largura da original, quando há, e a elevação de `z` no
    /// começo do caminho).
    pub fn para_polilinha(&self, modelo: Option<&Polilinha>, z: &Elevacao) -> Polilinha {
        Polilinha {
            vertices: self.vertices(),
            fechada: self.fechado,
            largura_constante: modelo.map_or(0.0, |m| m.largura_constante),
            elevacao: self.inicio().map_or(0.0, |q| z.em(q)),
        }
    }

    /// A forma que representa o caminho, no tipo mais simples: um trecho reto vira linha; trechos
    /// em arco de um mesmo círculo viram arco (ou círculo, se fecham). `origem` diz de onde ele
    /// veio: a polilinha continua polilinha. `z` é a elevação da entidade de origem, que a forma
    /// nova mantém (ver [`Elevacao`]).
    pub fn para_forma(
        &self,
        origem: Origem,
        modelo: Option<&Polilinha>,
        z: &Elevacao,
    ) -> Option<Forma2D> {
        if self.trechos.is_empty() {
            return None;
        }
        if origem == Origem::Polilinha {
            return Some(Forma2D::Polilinha(self.para_polilinha(modelo, z)));
        }
        if self.trechos.len() == 1 && !self.fechado && !self.trechos[0].e_arco() {
            let t = &self.trechos[0];
            return Some(Forma2D::Linha(modelo::Linha {
                inicio: Vetor3D::novo(t.a.x, t.a.y, z.em(t.a)),
                fim: Vetor3D::novo(t.b.x, t.b.y, z.em(t.b)),
            }));
        }
        if let Some((c, r, ini, varre)) = self.como_arco_unico() {
            if varre >= TAU - 1e-9 {
                return Some(Forma2D::Circulo(Circulo {
                    centro: Vetor3D::novo(c.x, c.y, z.em(c)),
                    raio: r,
                }));
            }
            return Some(Forma2D::Arco(Arco {
                centro: Vetor3D::novo(c.x, c.y, z.em(c)),
                raio: r,
                angulo_inicio: ini.to_degrees(),
                angulo_fim: (ini + varre).to_degrees(),
            }));
        }
        Some(Forma2D::Polilinha(self.para_polilinha(modelo, z)))
    }

    /// Se todos os trechos são arcos do mesmo círculo, anti-horários e seguidos: (centro, raio,
    /// ângulo inicial, varredura total).
    ///
    /// Um caminho todo **horário** (bojo negativo, como sai do encadeamento do Unir quando a
    /// seleção veio ao contrário) é o mesmo arco anti-horário percorrido de trás para frente:
    /// vale o caminho invertido (revisão do PR 38, I6). Sinais misturados não são um arco só.
    pub fn como_arco_unico(&self) -> Option<(Ponto2D, f64, f64, f64)> {
        if !self.trechos.is_empty() && self.trechos.iter().all(|t| t.bojo < 0.0) {
            return self.inverso().como_arco_unico();
        }
        let primeiro = self.trechos.first()?.arco()?;
        let mut varre = 0.0;
        for t in &self.trechos {
            let a = t.arco()?;
            if t.bojo < 0.0
                || dist(a.c, primeiro.c) > tolerancia(a.c) * 1e3
                || (a.r - primeiro.r).abs() > tolerancia(a.c) * 1e3
            {
                return None;
            }
            varre += a.varre;
        }
        if varre > TAU + 1e-6 {
            return None;
        }
        Some((primeiro.c, primeiro.r, primeiro.ini, varre.min(TAU)))
    }
}

fn circulo_como_caminho(c: Ponto2D, r: f64, ini: f64) -> Caminho {
    let (a, m) = (em_polar(c, r, ini), em_polar(c, r, ini + PI));
    Caminho {
        trechos: vec![
            Trecho { a, b: m, bojo: 1.0 },
            Trecho {
                a: m,
                b: a,
                bojo: 1.0,
            },
        ],
        fechado: true,
    }
}

fn caminho_da_polilinha(pl: &Polilinha) -> Option<Caminho> {
    let v = &pl.vertices;
    if v.len() < 2 {
        return None;
    }
    let n = v.len();
    let fim = if pl.fechada { n } else { n - 1 };
    let mut trechos = Vec::with_capacity(fim);
    for i in 0..fim {
        let (a, b) = (&v[i], &v[(i + 1) % n]);
        trechos.push(Trecho {
            a: p(a.x, a.y),
            b: p(b.x, b.y),
            bojo: a.bojo,
        });
    }
    Some(Caminho {
        trechos,
        fechado: pl.fechada,
    })
}

/// A elevação (Z) de uma entidade de origem, para as formas que um comando reconstrói (aparar,
/// quebrar, alongar, unir, deslocar, concordar e explodir). O 2D trabalha no plano XY, mas o
/// desenho pode vir com Z (DXF): o comando **não zera** a elevação, leva-a até o resultado.
///
/// - Arco e círculo: o Z do centro. Polilinha: a elevação. Constante em toda a entidade.
/// - Linha: o Z de cada extremo; um ponto qualquer recebe o Z interpolado pela projeção dele na
///   linha original (numa linha horizontal em Z, é o mesmo Z em todo ponto).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Elevacao {
    a: Ponto2D,
    za: f64,
    b: Ponto2D,
    zb: f64,
}

impl Elevacao {
    /// O mesmo Z em todo ponto.
    pub fn constante(z: f64) -> Self {
        let o = Ponto2D::novo(0.0, 0.0);
        Elevacao {
            a: o,
            za: z,
            b: o,
            zb: z,
        }
    }

    /// A elevação da forma de origem (zero para as que não têm).
    pub fn da_forma(f: &Forma2D) -> Self {
        match f {
            Forma2D::Linha(l) => Elevacao {
                a: p2(l.inicio),
                za: l.inicio.z,
                b: p2(l.fim),
                zb: l.fim.z,
            },
            Forma2D::Arco(a) => Self::constante(a.centro.z),
            Forma2D::Circulo(c) => Self::constante(c.centro.z),
            Forma2D::Polilinha(pl) => Self::constante(pl.elevacao),
            _ => Self::constante(0.0),
        }
    }

    /// O Z, se é o mesmo em toda a entidade (tudo menos a linha com Z diferente nos extremos).
    pub fn z_unico(&self) -> Option<f64> {
        (self.za == self.zb).then_some(self.za)
    }

    /// O Z no ponto `q` (interpolado pela projeção na linha de origem, preso aos extremos).
    pub fn em(&self, q: Ponto2D) -> f64 {
        if self.za == self.zb {
            return self.za;
        }
        let (dx, dy) = (self.b.x - self.a.x, self.b.y - self.a.y);
        let l2 = dx * dx + dy * dy;
        if !(l2 > 0.0 && l2.is_finite()) {
            return self.za;
        }
        let t = (((q.x - self.a.x) * dx + (q.y - self.a.y) * dy) / l2).clamp(0.0, 1.0);
        let z = self.za + (self.zb - self.za) * t;
        if z.is_finite() { z } else { self.za }
    }
}

/// A caixa de uma forma (linha, arco, círculo, polilinha, texto e as com ponto de inserção).
pub fn caixa_da_forma(f: &Forma2D) -> Option<(Ponto2D, Ponto2D)> {
    if let Some((c, _)) = Caminho::de_forma(f) {
        return c.caixa();
    }
    let ponto = |v: Vetor3D| Some((p2(v), p2(v)));
    match f {
        Forma2D::Texto(t) => ponto(t.posicao),
        Forma2D::TextoMultilinha(t) => ponto(t.posicao),
        Forma2D::Insercao(i) => ponto(i.posicao),
        Forma2D::Ponto(q) => ponto(q.posicao),
        Forma2D::Solido(s) => {
            let mut min = p(f64::INFINITY, f64::INFINITY);
            let mut max = p(f64::NEG_INFINITY, f64::NEG_INFINITY);
            for c in &s.cantos {
                min = p(min.x.min(c.x), min.y.min(c.y));
                max = p(max.x.max(c.x), max.y.max(c.y));
            }
            Some((min, max))
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------
// Curvas e interseções
// ---------------------------------------------------------------------------------------

/// Uma curva simples para as interseções.
#[derive(Clone, Copy, Debug)]
pub enum Curva {
    Seg { a: Ponto2D, b: Ponto2D },
    Arc(ArcoCcw),
}

impl Curva {
    /// A curva de um trecho; `None` se degenerado ou inválido.
    pub fn de_trecho(t: &Trecho) -> Option<Curva> {
        if !t.valido() || t.degenerado() {
            return None;
        }
        if t.e_arco() {
            t.arco().map(Curva::Arc)
        } else {
            Some(Curva::Seg { a: t.a, b: t.b })
        }
    }

    pub fn circulo(c: Ponto2D, r: f64) -> Curva {
        Curva::Arc(ArcoCcw {
            c,
            r,
            ini: 0.0,
            varre: TAU,
        })
    }
}

const EPS_T: f64 = 1e-9;

/// Interseções entre duas curvas. `ext_a` e `ext_b` tratam a curva como a reta infinita (segmento)
/// ou o círculo inteiro (arco). Devolve vazio se alguma não é finita. Retas paralelas ou
/// círculos concêntricos (mesmo coincidentes) não dão interseção.
pub fn interseccoes(a: &Curva, b: &Curva, ext_a: bool, ext_b: bool) -> Vec<Ponto2D> {
    match (a, b) {
        (Curva::Seg { a: a1, b: a2 }, Curva::Seg { a: b1, b: b2 }) => {
            seg_seg(*a1, *a2, *b1, *b2, ext_a, ext_b)
        }
        (Curva::Seg { a: s1, b: s2 }, Curva::Arc(arc)) => seg_arco(*s1, *s2, arc, ext_a, ext_b),
        (Curva::Arc(arc), Curva::Seg { a: s1, b: s2 }) => seg_arco(*s1, *s2, arc, ext_b, ext_a),
        (Curva::Arc(x), Curva::Arc(y)) => arco_arco(x, y, ext_a, ext_b),
    }
}

fn seg_seg(
    a1: Ponto2D,
    a2: Ponto2D,
    b1: Ponto2D,
    b2: Ponto2D,
    ext_a: bool,
    ext_b: bool,
) -> Vec<Ponto2D> {
    let (dx1, dy1) = (a2.x - a1.x, a2.y - a1.y);
    let (dx2, dy2) = (b2.x - b1.x, b2.y - b1.y);
    let (l1, l2) = (dx1.hypot(dy1), dx2.hypot(dy2));
    if !(l1 > 0.0 && l2 > 0.0 && l1.is_finite() && l2.is_finite()) {
        return Vec::new();
    }
    let den = dx1 * dy2 - dy1 * dx2;
    // Paralelas: o seno do ângulo entre elas abaixo de 1e-12.
    if den.abs() <= 1e-12 * l1 * l2 {
        return Vec::new();
    }
    let (ex, ey) = (b1.x - a1.x, b1.y - a1.y);
    let t = (ex * dy2 - ey * dx2) / den;
    let u = (ex * dy1 - ey * dx1) / den;
    let dentro = |v: f64, ext: bool| ext || (-EPS_T..=1.0 + EPS_T).contains(&v);
    if !(t.is_finite() && u.is_finite()) || !dentro(t, ext_a) || !dentro(u, ext_b) {
        return Vec::new();
    }
    vec![p(a1.x + dx1 * t, a1.y + dy1 * t)]
}

fn seg_arco(s1: Ponto2D, s2: Ponto2D, arc: &ArcoCcw, ext_s: bool, ext_arc: bool) -> Vec<Ponto2D> {
    let (dx, dy) = (s2.x - s1.x, s2.y - s1.y);
    let l = dx.hypot(dy);
    if !(l > 0.0 && l.is_finite() && arc.r.is_finite() && arc.r > 0.0) {
        return Vec::new();
    }
    let (ux, uy) = (dx / l, dy / l);
    let (fx, fy) = (s1.x - arc.c.x, s1.y - arc.c.y);
    // |f + s u|² = r², com s em unidades de comprimento.
    let b = fx * ux + fy * uy;
    let c = fx * fx + fy * fy - arc.r * arc.r;
    let disc = b * b - c;
    let tol = 1e-12 * arc.r * arc.r;
    if !disc.is_finite() || disc < -tol.max(1e-18) {
        return Vec::new();
    }
    let raiz = disc.max(0.0).sqrt();
    let mut saida: Vec<Ponto2D> = Vec::new();
    let candidatos: [f64; 2] = [-b - raiz, -b + raiz];
    let n = if raiz == 0.0 { 1 } else { 2 };
    for &s in candidatos.iter().take(n) {
        let t = s / l;
        if !ext_s && !(-EPS_T..=1.0 + EPS_T).contains(&t) {
            continue;
        }
        let q = p(s1.x + ux * s, s1.y + uy * s);
        if !ext_arc && !arc.contem_angulo(angulo(arc.c, q)) {
            continue;
        }
        saida.push(q);
    }
    saida
}

fn arco_arco(x: &ArcoCcw, y: &ArcoCcw, ext_x: bool, ext_y: bool) -> Vec<Ponto2D> {
    let d = dist(x.c, y.c);
    if !(d.is_finite() && d > tolerancia(x.c)) {
        return Vec::new();
    }
    let (r1, r2) = (x.r, y.r);
    if d > r1 + r2 + 1e-9 * (r1 + r2) || d < (r1 - r2).abs() - 1e-9 * (r1 + r2) {
        return Vec::new();
    }
    let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
    let h2 = r1 * r1 - a * a;
    let h = if h2 < 0.0 { 0.0 } else { h2.sqrt() };
    let (ex, ey) = ((y.c.x - x.c.x) / d, (y.c.y - x.c.y) / d);
    let (mx, my) = (x.c.x + ex * a, x.c.y + ey * a);
    let mut saida: Vec<Ponto2D> = Vec::new();
    let pontos = if h <= 1e-9 * r1 {
        vec![p(mx, my)]
    } else {
        vec![p(mx - ey * h, my + ex * h), p(mx + ey * h, my - ex * h)]
    };
    for q in pontos {
        if !finito(q) {
            continue;
        }
        if !ext_x && !x.contem_angulo(angulo(x.c, q)) {
            continue;
        }
        if !ext_y && !y.contem_angulo(angulo(y.c, q)) {
            continue;
        }
        saida.push(q);
    }
    saida
}

/// Interseções do caminho `alvo` com a curva `outra`, como parâmetros `s` do caminho, em ordem e
/// sem repetir (o mesmo ponto em dois trechos vizinhos, no vértice, conta uma vez). No caminho
/// fechado, `s` fica em `[0, n)`.
pub fn cortes_do_caminho(alvo: &Caminho, outra: &Curva, ext_outra: bool) -> Vec<f64> {
    let mut v: Vec<f64> = Vec::new();
    for (i, t) in alvo.trechos.iter().enumerate() {
        let Some(c) = Curva::de_trecho(t) else {
            continue;
        };
        for q in interseccoes(&c, outra, false, ext_outra) {
            let f = t.fracao_de(q).clamp(0.0, 1.0);
            v.push(i as f64 + f);
        }
    }
    normalizar_cortes(v, alvo.n(), alvo.fechado)
}

/// Ordena, junta os parâmetros iguais (diferença abaixo de `1e-9`) e, no fechado, leva o `n` ao 0.
pub fn normalizar_cortes(mut v: Vec<f64>, n: usize, fechado: bool) -> Vec<f64> {
    if fechado {
        for s in &mut v {
            if *s >= n as f64 - 1e-9 {
                *s = 0.0;
            }
        }
    }
    v.retain(|s| s.is_finite());
    v.sort_by(f64::total_cmp);
    v.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    fn perto(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn seg(a: (f64, f64), b: (f64, f64)) -> Curva {
        Curva::Seg {
            a: p(a.0, a.1),
            b: p(b.0, b.1),
        }
    }

    #[test]
    fn segmento_com_segmento_cruza_dentro_e_nao_alem_sem_extensao() {
        let a = seg((0.0, 0.0), (10.0, 0.0));
        let b = seg((5.0, -1.0), (5.0, 1.0));
        let c = seg((20.0, -1.0), (20.0, 1.0));
        let v = interseccoes(&a, &b, false, false);
        assert_eq!(v.len(), 1);
        assert!(perto(v[0].x, 5.0) && perto(v[0].y, 0.0));
        assert!(interseccoes(&a, &c, false, false).is_empty());
        // Com extensão da primeira, a reta infinita alcança o x = 20.
        let v = interseccoes(&a, &c, true, false);
        assert_eq!(v.len(), 1);
        assert!(perto(v[0].x, 20.0));
        // Paralelos e coincidentes não dão interseção.
        assert!(interseccoes(&a, &seg((0.0, 1.0), (10.0, 1.0)), true, true).is_empty());
        assert!(interseccoes(&a, &seg((2.0, 0.0), (8.0, 0.0)), true, true).is_empty());
    }

    #[test]
    fn segmento_com_circulo_dois_um_tangente_e_nenhum() {
        let c = Curva::circulo(p(0.0, 0.0), 5.0);
        assert_eq!(
            interseccoes(&seg((-10.0, 0.0), (10.0, 0.0)), &c, false, false).len(),
            2
        );
        let t = interseccoes(&seg((-10.0, 5.0), (10.0, 5.0)), &c, false, false);
        assert!(t.len() <= 1, "{t:?}");
        assert!(interseccoes(&seg((-10.0, 6.0), (10.0, 6.0)), &c, false, false).is_empty());
    }

    #[test]
    fn arcos_concentricos_nao_se_cruzam_e_circulos_secantes_dao_dois_pontos() {
        let a = Curva::circulo(p(0.0, 0.0), 5.0);
        let b = Curva::circulo(p(0.0, 0.0), 7.0);
        assert!(interseccoes(&a, &b, true, true).is_empty());
        let c = Curva::circulo(p(6.0, 0.0), 5.0);
        let v = interseccoes(&a, &c, true, true);
        assert_eq!(v.len(), 2, "{v:?}");
        assert!(v.iter().all(|q| perto(q.x, 3.0)));
    }

    #[test]
    fn bojo_e_o_arco_do_trecho_se_correspondem() {
        for graus in [10.0f64, 90.0, 180.0, 270.0, 359.0] {
            let th = graus.to_radians();
            let t = Trecho {
                a: p(10.0, 0.0),
                b: em_polar(p(0.0, 0.0), 10.0, th),
                bojo: bojo_de(th),
            };
            let arco = t.arco().expect("arco");
            assert!(perto(arco.r, 10.0), "{graus}: {arco:?}");
            assert!(perto(arco.varre, th), "{graus}: {arco:?}");
            assert!(dist(arco.c, p(0.0, 0.0)) < 1e-9, "{graus}: {arco:?}");
            assert!(perto(t.comprimento(), 10.0 * th), "{graus}");
        }
        // Reto, degenerado e bojo extremo não são arco.
        assert!(Trecho::reto(p(0.0, 0.0), p(1.0, 0.0)).arco().is_none());
        assert!(
            Trecho {
                a: p(0.0, 0.0),
                b: p(0.0, 0.0),
                bojo: 1.0
            }
            .arco()
            .is_none()
        );
        assert!(
            Trecho {
                a: p(0.0, 0.0),
                b: p(1.0, 0.0),
                bojo: f64::NAN
            }
            .arco()
            .is_none()
        );
        assert!(
            Trecho {
                a: p(0.0, 0.0),
                b: p(1.0, 0.0),
                bojo: 1e12
            }
            .arco()
            .is_none()
        );
    }

    #[test]
    fn extrair_da_a_volta_no_caminho_fechado_e_soma_os_comprimentos() {
        let pl = Polilinha {
            vertices: vec![
                VerticePoli::novo(0.0, 0.0, 0.0),
                VerticePoli::novo(10.0, 0.0, 0.0),
                VerticePoli::novo(10.0, 10.0, 0.0),
                VerticePoli::novo(0.0, 10.0, 0.0),
            ],
            fechada: true,
            ..Polilinha::default()
        };
        let (c, origem) = Caminho::de_forma(&Forma2D::Polilinha(pl)).expect("caminho");
        assert_eq!(origem, Origem::Polilinha);
        assert!(c.fechado && c.n() == 4);
        assert!(perto(c.comprimento(), 40.0));
        // De 3,5 até 5,5 (dando a volta): meio lado, um lado inteiro e meio lado.
        let e = c.extrair(3.5, 5.5);
        assert!(perto(e.comprimento(), 20.0), "{}", e.comprimento());
        assert!(dist(e.inicio().unwrap(), p(0.0, 5.0)) < 1e-9);
        assert!(dist(e.fim().unwrap(), p(10.0, 5.0)) < 1e-9);
        // Intervalo vazio, invertido ou NaN não dá trecho.
        assert!(c.extrair(2.0, 2.0).trechos.is_empty());
        assert!(c.extrair(3.0, 1.0).trechos.is_empty());
        assert!(c.extrair(f64::NAN, 1.0).trechos.is_empty());
    }

    #[test]
    fn circulo_e_arco_de_360_viram_o_mesmo_caminho_fechado() {
        let ci = Forma2D::Circulo(Circulo {
            centro: Vetor3D::novo(1.0, 2.0, 0.0),
            raio: 3.0,
        });
        let (c, o) = Caminho::de_forma(&ci).expect("círculo");
        assert!(c.fechado && o == Origem::Circulo);
        assert!(perto(c.comprimento(), TAU * 3.0));
        let ar = Forma2D::Arco(Arco {
            centro: Vetor3D::novo(1.0, 2.0, 0.0),
            raio: 3.0,
            angulo_inicio: 0.0,
            angulo_fim: 360.0,
        });
        let (c2, o2) = Caminho::de_forma(&ar).expect("arco de 360");
        assert!(c2.fechado && o2 == Origem::Arco);
        // Raio zero, negativo, NaN e infinito não dão caminho.
        for r in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let f = Forma2D::Circulo(Circulo {
                centro: Vetor3D::novo(0.0, 0.0, 0.0),
                raio: r,
            });
            assert!(Caminho::de_forma(&f).is_none(), "raio {r}");
        }
    }

    #[test]
    fn cortes_ficam_ordenados_sem_repetir_e_o_fechado_leva_n_ao_zero() {
        assert_eq!(
            normalizar_cortes(vec![2.0, 0.5, 0.5 + 1e-12, 1.0], 4, false),
            vec![0.5, 1.0, 2.0]
        );
        assert_eq!(
            normalizar_cortes(vec![4.0, 1.0, f64::NAN], 4, true),
            vec![0.0, 1.0]
        );
    }

    #[test]
    fn ponto_mais_perto_do_caminho() {
        let c = Caminho {
            trechos: vec![
                Trecho::reto(p(0.0, 0.0), p(10.0, 0.0)),
                Trecho::reto(p(10.0, 0.0), p(10.0, 10.0)),
            ],
            fechado: false,
        };
        let (s, q, d) = c.mais_proximo(p(12.0, 4.0)).expect("há trechos");
        assert!(
            perto(s, 1.4) && perto(q.x, 10.0) && perto(q.y, 4.0) && perto(d, 2.0),
            "{s} {q:?} {d}"
        );
        let (s, _, _) = c.mais_proximo(p(-5.0, 3.0)).expect("há trechos");
        assert!(perto(s, 0.0));
    }
}
