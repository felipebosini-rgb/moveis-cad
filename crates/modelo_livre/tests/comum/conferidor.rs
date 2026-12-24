//! Conferidor independente de cruzamentos (teste da campanha de `transformar`). Não chama nada de `transformar.rs`.
//!
//! Só inteiros `i128` em micrômetros: sinais de determinantes, sem distância nem folga. Um par de faces planas é
//! conferido pelos polígonos (`poligonos_cruzam`), sem triangular; o par com uma face que não é plana, pelos
//! triângulos (`par_ruim`). Cada face plana também é conferida sozinha (`poligono_exato`).

use std::collections::{BTreeMap, BTreeSet};

pub type P3 = [i64; 3];
/// Uma face para o conferidor: contorno, furos, o índice da peça e os ids dos cantos de cada laço (contorno primeiro).
type FacePoligono = (Vec<P3>, Vec<Vec<P3>>, usize, Vec<Vec<u32>>);
type I = i128;

fn sub(a: P3, b: P3) -> [I; 3] {
    [(a[0] - b[0]) as I, (a[1] - b[1]) as I, (a[2] - b[2]) as I]
}

fn cross(a: [I; 3], b: [I; 3]) -> [I; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [I; 3], b: [I; 3]) -> I {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn orient(a: P3, b: P3, c: P3, d: P3) -> I {
    dot(cross(sub(b, a), sub(c, a)), sub(d, a))
}

fn o2(a: [I; 2], b: [I; 2], c: [I; 2]) -> I {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn seg2(a: [I; 2], b: [I; 2], c: [I; 2], d: [I; 2]) -> bool {
    let (d1, d2, d3, d4) = (
        o2(c, d, a).signum(),
        o2(c, d, b).signum(),
        o2(a, b, c).signum(),
        o2(a, b, d).signum(),
    );
    if d1 * d2 < 0 && d3 * d4 < 0 {
        return true;
    }
    let no = |p: [I; 2], q: [I; 2], r: [I; 2]| {
        o2(p, q, r) == 0
            && r[0] >= p[0].min(q[0])
            && r[0] <= p[0].max(q[0])
            && r[1] >= p[1].min(q[1])
            && r[1] <= p[1].max(q[1])
    };
    no(c, d, a) || no(c, d, b) || no(a, b, c) || no(a, b, d)
}

fn pt_tri2(p: [I; 2], t: [[I; 2]; 3]) -> bool {
    let s: Vec<I> = (0..3)
        .map(|i| o2(t[i], t[(i + 1) % 3], p).signum())
        .collect();
    !(s.iter().any(|x| *x > 0) && s.iter().any(|x| *x < 0))
}

/// Segmento fechado contra triângulo fechado: têm ponto comum?
pub fn seg_tri_exato(p: P3, q: P3, t: [P3; 3]) -> bool {
    let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
    let (dp, dq) = (dot(n, sub(p, t[0])).signum(), dot(n, sub(q, t[0])).signum());
    if dp * dq > 0 {
        return false;
    }
    let k = (0..3).max_by_key(|i| n[*i].abs()).unwrap_or(0);
    let pr = |a: P3| -> [I; 2] {
        let v: Vec<I> = (0..3).filter(|i| *i != k).map(|i| a[i] as I).collect();
        [v[0], v[1]]
    };
    let t2 = [pr(t[0]), pr(t[1]), pr(t[2])];
    if dp == 0 && dq == 0 {
        return pt_tri2(pr(p), t2)
            || pt_tri2(pr(q), t2)
            || (0..3).any(|i| seg2(pr(p), pr(q), t2[i], t2[(i + 1) % 3]));
    }
    if dp == 0 {
        return pt_tri2(pr(p), t2);
    }
    if dq == 0 {
        return pt_tri2(pr(q), t2);
    }
    let s: Vec<I> = (0..3)
        .map(|i| orient(p, q, t[i], t[(i + 1) % 3]).signum())
        .collect();
    !(s.iter().any(|x| *x > 0) && s.iter().any(|x| *x < 0))
}

pub fn area_zero(t: [P3; 3]) -> bool {
    cross(sub(t[1], t[0]), sub(t[2], t[0])) == [0, 0, 0]
}

/// Dois triângulos (coordenadas) se conferem: têm ponto comum além do canto ou aresta que partilham.
pub fn par_ruim(x: [P3; 3], y: [P3; 3]) -> bool {
    let comuns: Vec<P3> = x.iter().copied().filter(|v| y.contains(v)).collect();
    match comuns.len() {
        0 => (0..3).any(|i| {
            seg_tri_exato(x[i], x[(i + 1) % 3], y) || seg_tri_exato(y[i], y[(i + 1) % 3], x)
        }),
        1 => {
            let c = comuns[0];
            let oa: Vec<P3> = x.iter().copied().filter(|v| *v != c).collect();
            let ob: Vec<P3> = y.iter().copied().filter(|v| *v != c).collect();
            seg_tri_exato(oa[0], oa[1], y) || seg_tri_exato(ob[0], ob[1], x)
        }
        2 => {
            let (e0, e1) = (comuns[0], comuns[1]);
            let pa = x
                .iter()
                .copied()
                .find(|v| !comuns.contains(v))
                .unwrap_or(e0);
            let pb = y
                .iter()
                .copied()
                .find(|v| !comuns.contains(v))
                .unwrap_or(e0);
            if orient(e0, e1, pa, pb) != 0 {
                return false;
            }
            let e = sub(e1, e0);
            dot(cross(e, sub(pa, e0)), cross(e, sub(pb, e0))) > 0
        }
        _ => true,
    }
}

/// Polígono plano (todos os vértices no plano do primeiro): lados que não partilham canto não se tocam, cada furo tem
/// um canto estritamente dentro do contorno e fora dos outros furos, e gira junto com o contorno. `None`: não é plano.
pub fn poligono_exato(fora: &[P3], furos: &[Vec<P3>]) -> Option<bool> {
    let mut n = [0 as I; 3];
    for i in 1..fora.len() - 1 {
        let c = cross(sub(fora[i], fora[0]), sub(fora[i + 1], fora[0]));
        for k in 0..3 {
            n[k] += c[k];
        }
    }
    if n == [0, 0, 0] {
        return Some(false);
    }
    let todos: Vec<P3> = fora.iter().chain(furos.iter().flatten()).copied().collect();
    if todos.iter().any(|v| dot(n, sub(*v, fora[0])) != 0) {
        return None;
    }
    let k = (0..3).max_by_key(|i| n[*i].abs()).unwrap_or(0);
    let pr = |a: P3| -> [I; 2] {
        let v: Vec<I> = (0..3).filter(|i| *i != k).map(|i| a[i] as I).collect();
        [v[0], v[1]]
    };
    let mut laços: Vec<&[P3]> = vec![fora];
    for h in furos {
        laços.push(h);
    }
    let mut lados: Vec<(P3, P3)> = Vec::new();
    for l in &laços {
        for i in 0..l.len() {
            lados.push((l[i], l[(i + 1) % l.len()]));
        }
    }
    for i in 0..lados.len() {
        for j in i + 1..lados.len() {
            let ((a, b), (c, d)) = (lados[i], lados[j]);
            let comum = if a == c || a == d {
                Some(a)
            } else if b == c || b == d {
                Some(b)
            } else {
                None
            };
            match comum {
                None => {
                    if seg2(pr(a), pr(b), pr(c), pr(d)) {
                        return Some(false);
                    }
                }
                Some(v) => {
                    let x = if a == v { b } else { a };
                    let y = if c == v { d } else { c };
                    let (u, w) = (
                        [pr(x)[0] - pr(v)[0], pr(x)[1] - pr(v)[1]],
                        [pr(y)[0] - pr(v)[0], pr(y)[1] - pr(v)[1]],
                    );
                    if u[0] * w[1] - u[1] * w[0] == 0 && u[0] * w[0] + u[1] * w[1] > 0 {
                        return Some(false);
                    }
                }
            }
        }
    }
    let dentro = |q: [I; 2], l: &[P3]| -> bool {
        let mut w = 0;
        for i in 0..l.len() {
            let (a, b) = (pr(l[i]), pr(l[(i + 1) % l.len()]));
            let o = o2(a, b, q);
            if o == 0
                && q[0] >= a[0].min(b[0])
                && q[0] <= a[0].max(b[0])
                && q[1] >= a[1].min(b[1])
                && q[1] <= a[1].max(b[1])
            {
                return false;
            }
            if a[1] <= q[1] {
                if b[1] > q[1] && o > 0 {
                    w += 1;
                }
            } else if b[1] <= q[1] && o < 0 {
                w -= 1;
            }
        }
        w != 0
    };
    let area2 = |l: &[P3]| -> I {
        (0..l.len())
            .map(|i| {
                let (a, b) = (pr(l[i]), pr(l[(i + 1) % l.len()]));
                a[0] * b[1] - a[1] * b[0]
            })
            .sum()
    };
    // o canto que o furo partilha com o outro laço está na borda dele: vale o primeiro que não é comum
    let proprio = |h: &[P3], outro: &[P3]| *h.iter().find(|v| !outro.contains(v)).unwrap_or(&h[0]);
    for (i, h) in furos.iter().enumerate() {
        if area2(h).signum() * area2(fora).signum() >= 0 {
            return Some(false);
        }
        if !dentro(pr(proprio(h, fora)), fora) {
            return Some(false);
        }
        for (j, g) in furos.iter().enumerate() {
            if i != j && dentro(pr(proprio(h, g)), g) {
                return Some(false);
            }
        }
    }
    Some(true)
}

/// Uma face plana com os ids dos cantos, a normal e a projeção no plano dos dois eixos que menos encolhem.
pub struct Plana {
    lacos: Vec<Vec<(u32, P3)>>,
    n: [I; 3],
    k: usize,
}

impl Plana {
    pub fn nova(lacos: Vec<Vec<(u32, P3)>>) -> Self {
        let fora = &lacos[0];
        let mut n = [0 as I; 3];
        for i in 1..fora.len() - 1 {
            let c = cross(sub(fora[i].1, fora[0].1), sub(fora[i + 1].1, fora[0].1));
            for j in 0..3 {
                n[j] += c[j];
            }
        }
        let k = (0..3).max_by_key(|i| n[*i].abs()).unwrap_or(0);
        Plana { lacos, n, k }
    }

    fn pr(&self, a: P3) -> [I; 2] {
        let v: Vec<I> = (0..3).filter(|i| *i != self.k).map(|i| a[i] as I).collect();
        [v[0], v[1]]
    }

    fn altura(&self, a: P3) -> I {
        dot(self.n, sub(a, self.lacos[0][0].1))
    }

    fn lados(&self) -> Vec<((u32, P3), (u32, P3))> {
        self.lacos
            .iter()
            .flat_map(|l| (0..l.len()).map(move |i| (l[i], l[(i + 1) % l.len()])))
            .collect()
    }

    fn tem_lado(&self, a: u32, b: u32) -> bool {
        self.lados()
            .iter()
            .any(|(x, y)| (x.0, y.0) == (a, b) || (x.0, y.0) == (b, a))
    }

    fn tem_canto(&self, v: u32) -> bool {
        self.lacos.iter().flatten().any(|(i, _)| *i == v)
    }

    /// O ponto `num / den` (den > 0, já projetado): 1 dentro, 0 na borda, -1 fora (nos furos também é fora).
    fn regiao(&self, num: [I; 2], den: I) -> i32 {
        let mut dentro = false;
        for (a, b) in self.lados() {
            let (a, b) = (self.pr(a.1), self.pr(b.1));
            let (ad, bd) = ([a[0] * den, a[1] * den], [b[0] * den, b[1] * den]);
            let o = (b[0] - a[0]) * (num[1] - ad[1]) - (b[1] - a[1]) * (num[0] - ad[0]);
            let na_caixa = (0..2).all(|i| num[i] >= ad[i].min(bd[i]) && num[i] <= ad[i].max(bd[i]));
            if o == 0 && na_caixa {
                return 0;
            }
            if (ad[1] > num[1]) != (bd[1] > num[1]) && (o > 0) == (bd[1] > ad[1]) {
                dentro = !dentro;
            }
        }
        if dentro { 1 } else { -1 }
    }

    /// Ponto na região fechada da face (no plano dela, dentro ou na borda).
    pub fn contem(&self, q: P3) -> bool {
        self.altura(q) == 0 && self.regiao(self.pr(q), 1) >= 0
    }

    /// Segmento contra a região fechada da face, sem contar os cantos que os dois partilham.
    pub fn toca_segmento(&self, a: (u32, P3), b: (u32, P3)) -> bool {
        let (da, db) = (self.altura(a.1), self.altura(b.1));
        if da.signum() * db.signum() > 0 {
            return false;
        }
        let (pa, pb) = (self.pr(a.1), self.pr(b.1));
        if da == 0 && db == 0 {
            let cruza_lado = self.lados().iter().any(|(c, d)| {
                let comum = [a, b].into_iter().find(|x| x.0 == c.0 || x.0 == d.0);
                let (pc, pd) = (self.pr(c.1), self.pr(d.1));
                let Some(v) = comum else {
                    return seg2(pa, pb, pc, pd);
                };
                // com um canto comum, só se um lado deita sobre o outro
                let x = if v.0 == a.0 { b } else { a };
                let y = if v.0 == c.0 { d } else { c };
                let (o, u, w) = (self.pr(v.1), self.pr(x.1), self.pr(y.1));
                x.0 != y.0
                    && o2(o, u, w) == 0
                    && (u[0] - o[0]) * (w[0] - o[0]) + (u[1] - o[1]) * (w[1] - o[1]) > 0
            });
            return cruza_lado || self.regiao([pa[0] + pb[0], pa[1] + pb[1]], 2) == 1;
        }
        if da == 0 || db == 0 {
            let v = if da == 0 { a } else { b };
            return !self.tem_canto(v.0) && self.regiao(self.pr(v.1), 1) >= 0;
        }
        let (den, s) = ((da - db).abs(), (da - db).signum());
        let num = [(pb[0] * da - pa[0] * db) * s, (pb[1] * da - pa[1] * db) * s];
        self.regiao(num, den) >= 0
    }
}

/// Duas faces planas têm ponto comum além dos cantos e das arestas que partilham? Cada lado de uma contra a região
/// fechada da outra; e o segmento entre dois cantos comuns que corre por dentro das duas (elas se cruzam por uma
/// diagonal, e nenhum lado acusa).
pub fn poligonos_cruzam(f: &Plana, g: &Plana) -> bool {
    let lado_toca = |f: &Plana, g: &Plana| {
        f.lados()
            .into_iter()
            .any(|(a, b)| !g.tem_lado(a.0, b.0) && g.toca_segmento(a, b))
    };
    if lado_toca(f, g) || lado_toca(g, f) {
        return true;
    }
    let comuns: Vec<(u32, P3)> = f
        .lacos
        .iter()
        .flatten()
        .copied()
        .filter(|(i, _)| g.tem_canto(*i))
        .collect();
    let por_dentro = |h: &Plana, a: P3, b: P3| {
        let (a, b) = (h.pr(a), h.pr(b));
        h.regiao([a[0] + b[0], a[1] + b[1]], 2) == 1
    };
    let mut pares = comuns
        .iter()
        .enumerate()
        .flat_map(|(i, a)| comuns[i + 1..].iter().map(move |b| (a.1, b.1)));
    if pares.any(|(a, b)| por_dentro(f, a, b) && por_dentro(g, a, b)) {
        return true;
    }
    // a mesma face duas vezes
    comuns.len() == f.lacos.iter().flatten().count()
        && comuns.len() == g.lacos.iter().flatten().count()
        && f.lados().iter().all(|(a, b)| g.tem_lado(a.0, b.0))
}

/// Resultado do conferidor sobre um conjunto de faces (com a peça de cada uma).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Veredito {
    /// Dois pares (de faces diferentes, ou um polígono) se cruzam ou se tocam além do que partilham.
    pub cruza: bool,
    /// Alguma peça fechada tem volume com sinal não positivo.
    pub avesso: bool,
}

/// Confere: `faces` = (contorno, furos, peça, ids), com as coordenadas em micrômetros. Os triângulos de cada face
/// (`triangulos`, na mesma ordem) servem ao volume e aos pares com uma face que não é plana. `fechada`: as peças da lista são fechadas (para o volume).
pub fn conferir(
    faces: &[FacePoligono],
    triangulos: &[Vec<[P3; 3]>],
    fechadas: &BTreeSet<usize>,
) -> Veredito {
    let mut v = Veredito::default();
    let mut todos: Vec<(usize, [P3; 3])> = Vec::new();
    for (fi, ts) in triangulos.iter().enumerate() {
        for t in ts {
            if !area_zero(*t) {
                todos.push((fi, *t));
            }
        }
    }
    let planas: Vec<Option<Plana>> = faces
        .iter()
        .map(|(fora, furos, _, ids)| {
            poligono_exato(fora, furos)?;
            let com_ids = std::iter::once(fora)
                .chain(furos)
                .zip(ids)
                .map(|(l, i)| i.iter().copied().zip(l.iter().copied()).collect())
                .collect();
            Some(Plana::nova(com_ids))
        })
        .collect();
    for (i, a) in planas.iter().enumerate() {
        for b in planas[i + 1..].iter() {
            if let (Some(a), Some(b)) = (a, b) {
                v.cruza |= poligonos_cruzam(a, b);
            }
        }
    }
    for i in 0..todos.len() {
        for j in i + 1..todos.len() {
            let (fi, fj) = (todos[i].0, todos[j].0);
            if fi == fj || (planas[fi].is_some() && planas[fj].is_some()) {
                continue;
            }
            if par_ruim(todos[i].1, todos[j].1) {
                v.cruza = true;
            }
        }
    }
    for (fa, fu, _, _) in faces {
        if poligono_exato(fa, fu) == Some(false) {
            v.cruza = true;
        }
    }
    // volume com sinal por peça fechada
    let mut vol: BTreeMap<usize, I> = BTreeMap::new();
    for (fi, t) in &todos {
        let peca = faces[*fi].2;
        if fechadas.contains(&peca) {
            *vol.entry(peca).or_default() += orient([0, 0, 0], t[0], t[1], t[2]);
        }
    }
    v.avesso = vol.values().any(|x| *x <= 0);
    v
}
