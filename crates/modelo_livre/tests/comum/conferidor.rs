//! Conferidor independente de cruzamentos (teste da campanha de `transformar`). Não chama nada de `transformar.rs`.
//!
//! Só inteiros `i128` em micrômetros: sinais de determinantes, sem distância nem folga. Dois triângulos se conferem se
//! têm um ponto comum que não é canto ou aresta partilhados; faces planas são conferidas pelo polígono (lados que não
//! partilham canto não se cruzam, furo com um canto estritamente dentro do contorno e fora dos outros furos).

use std::collections::{BTreeMap, BTreeSet};

pub type P3 = [i64; 3];
/// Uma face para o conferidor: contorno, furos e o índice da peça.
type FacePoligono = (Vec<P3>, Vec<Vec<P3>>, usize);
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
    for (i, h) in furos.iter().enumerate() {
        if area2(h).signum() * area2(fora).signum() >= 0 {
            return Some(false);
        }
        if !dentro(pr(h[0]), fora) {
            return Some(false);
        }
        for (j, g) in furos.iter().enumerate() {
            if i != j && dentro(pr(h[0]), g) {
                return Some(false);
            }
        }
    }
    Some(true)
}

/// Resultado do conferidor sobre um conjunto de faces (com a peça de cada uma).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Veredito {
    /// Dois pares (de faces diferentes, ou um polígono) se cruzam ou se tocam além do que partilham.
    pub cruza: bool,
    /// Alguma peça fechada tem volume com sinal não positivo.
    pub avesso: bool,
}

/// Confere: `faces` = (contorno, furos, peça), com as coordenadas em micrômetros. Triângulos vêm de cada contorno
/// (`triangulos`, na mesma ordem). `fechada`: as peças da lista são fechadas (para o volume).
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
    for i in 0..todos.len() {
        for j in i + 1..todos.len() {
            if todos[i].0 == todos[j].0 {
                continue;
            }
            if par_ruim(todos[i].1, todos[j].1) {
                v.cruza = true;
            }
        }
    }
    for (fa, fu, _) in faces {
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
