//! Árvore de volumes envolventes (BVH) dos triângulos, usada pelo corte 3D (`draft::hidden`) para perguntar
//! "há algo entre este ponto e o observador?".
//!
//! Cópia podada de `core/src/pt.rs` do SketchCraft (commit 93a7114, MIT, Jason Sutter; ver VENDORED.md).
//! Ficou só a BVH: `Tri`, `Aabb`, `Node`, `Bvh` (`build` e `blocked`) e o que eles usam. O path tracer, a
//! cena, os materiais, o sol e o denoise saíram. O código e os comentários abaixo são do upstream, sem mudança.
//! Há um único ajuste: a função `hit` (vizinho mais próximo, só do path tracer) foi retirada.

use glam::Vec3;

// ----- geometry ---------------------------------------------------------------------

#[derive(Clone, Copy)]
pub(crate) struct Tri {
    pub(crate) a: Vec3,
    pub(crate) e1: Vec3,
    pub(crate) e2: Vec3,
    pub(crate) n: Vec3,
    pub(crate) mat: u32,
}

#[derive(Clone, Copy)]
struct Aabb {
    lo: Vec3,
    hi: Vec3,
}

impl Aabb {
    fn empty() -> Self {
        Aabb { lo: Vec3::splat(f32::MAX), hi: Vec3::splat(f32::MIN) }
    }
    fn grow(&mut self, p: Vec3) {
        self.lo = self.lo.min(p);
        self.hi = self.hi.max(p);
    }
    fn join(&mut self, b: &Aabb) {
        self.lo = self.lo.min(b.lo);
        self.hi = self.hi.max(b.hi);
    }
    fn area(&self) -> f32 {
        let d = (self.hi - self.lo).max(Vec3::ZERO);
        2.0 * (d.x * d.y + d.y * d.z + d.z * d.x)
    }
    /// Entry distance of a ray, if it hits before `tmax`.
    #[inline]
    fn hit(&self, o: Vec3, inv: Vec3, tmax: f32, pad: f32) -> Option<f32> {
        let t0 = (self.lo - pad - o) * inv;
        let t1 = (self.hi + pad - o) * inv;
        let tn = t0.min(t1).max_element();
        let tf = t0.max(t1).min_element();
        (tf >= tn.max(0.0) && tn < tmax).then_some(tn)
    }
}

struct Node {
    b: Aabb,
    /// leaf: first triangle and count; inner: left child index (right = left + 1), count 0
    start: u32,
    count: u32,
}

#[inline]
fn nonzero(v: f32) -> f32 {
    if v.abs() < 1e-6 {
        if v.is_sign_negative() { -1e-6 } else { 1e-6 }
    } else {
        v
    }
}

pub(crate) struct Bvh {
    nodes: Vec<Node>,
    tris: Vec<Tri>,
}

impl Bvh {
    pub(crate) fn build(mut tris: Vec<Tri>) -> Bvh {
        let n = tris.len();
        let bounds = |t: &Tri| {
            let mut b = Aabb::empty();
            b.grow(t.a);
            b.grow(t.a + t.e1);
            b.grow(t.a + t.e2);
            b
        };
        let mut boxes: Vec<Aabb> = tris.iter().map(bounds).collect();
        let mut cent: Vec<Vec3> = boxes.iter().map(|b| (b.lo + b.hi) * 0.5).collect();
        let mut nodes = vec![Node { b: Aabb::empty(), start: 0, count: n as u32 }];
        let mut stack = vec![0usize];
        while let Some(ni) = stack.pop() {
            let (s, c) = (nodes[ni].start as usize, nodes[ni].count as usize);
            let mut b = Aabb::empty();
            let mut cb = Aabb::empty();
            for i in s..s + c {
                b.join(&boxes[i]);
                cb.grow(cent[i]);
            }
            nodes[ni].b = b;
            if c <= 4 {
                continue;
            }
            // binned SAH on the widest centroid axis
            let ext = cb.hi - cb.lo;
            let axis = if ext.x >= ext.y && ext.x >= ext.z { 0 } else if ext.y >= ext.z { 1 } else { 2 };
            if ext[axis] < 1e-7 {
                continue;
            }
            const BINS: usize = 12;
            let mut bb = [Aabb::empty(); BINS];
            let mut bc = [0usize; BINS];
            let bin = |p: Vec3| (((p[axis] - cb.lo[axis]) / ext[axis] * BINS as f32) as usize).min(BINS - 1);
            for i in s..s + c {
                let k = bin(cent[i]);
                bb[k].join(&boxes[i]);
                bc[k] += 1;
            }
            let (mut best, mut best_cost) = (0, f32::MAX);
            for split in 1..BINS {
                let (mut l, mut r) = (Aabb::empty(), Aabb::empty());
                let (mut lc, mut rc) = (0, 0);
                for k in 0..split {
                    if bc[k] > 0 {
                        l.join(&bb[k]);
                        lc += bc[k];
                    }
                }
                for k in split..BINS {
                    if bc[k] > 0 {
                        r.join(&bb[k]);
                        rc += bc[k];
                    }
                }
                if lc == 0 || rc == 0 {
                    continue;
                }
                let cost = l.area() * lc as f32 + r.area() * rc as f32;
                if cost < best_cost {
                    best_cost = cost;
                    best = split;
                }
            }
            if best == 0 || best_cost >= b.area() * c as f32 {
                continue; // splitting doesn't pay: leaf
            }
            // partition in place
            let (mut i, mut j) = (s, s + c);
            while i < j {
                if bin(cent[i]) < best {
                    i += 1;
                } else {
                    j -= 1;
                    tris.swap(i, j);
                    boxes.swap(i, j);
                    cent.swap(i, j);
                }
            }
            let left = nodes.len();
            nodes.push(Node { b: Aabb::empty(), start: s as u32, count: (i - s) as u32 });
            nodes.push(Node { b: Aabb::empty(), start: i as u32, count: (s + c - i) as u32 });
            nodes[ni].start = left as u32;
            nodes[ni].count = 0;
            stack.push(left);
            stack.push(left + 1);
        }
        Bvh { nodes, tris }
    }

    /// Is anything between `tmin` and `tmax` along the ray? (Stops at the first thing found.)
    pub(crate) fn blocked(&self, o: Vec3, d: Vec3, tmin: f32, tmax: f32) -> bool {
        self.hit_from(o, d, tmin, tmax, true).is_some()
    }

    fn hit_from(&self, o: Vec3, d: Vec3, tmin: f32, tmax: f32, any: bool) -> Option<(f32, usize)> {
        // a ray that only grazes a triangle's edge counts as a hit when asked "is anything in the
        // way" (a drawing's edge that runs along another thing's silhouette is behind it)
        let tol = if any { 1e-5 } else { 0.0 };
        let pad = if any { 1e-4 } else { 0.0 };
        if self.tris.is_empty() {
            return None;
        }
        // an axis-aligned ray that starts exactly on a box face would divide 0 by 0 in the slab test
        // and miss; tilting it by a millionth keeps the maths finite
        let d = if any { Vec3::new(nonzero(d.x), nonzero(d.y), nonzero(d.z)) } else { d };
        let inv = Vec3::ONE / d;
        let mut best: Option<(f32, usize)> = None;
        let mut tbest = tmax;
        let mut stack = [0u32; 64];
        let mut sp = 1usize;
        while sp > 0 {
            sp -= 1;
            let node = &self.nodes[stack[sp] as usize];
            if node.b.hit(o, inv, tbest, pad).is_none() {
                continue;
            }
            if node.count > 0 {
                for i in node.start..node.start + node.count {
                    let t = &self.tris[i as usize];
                    // Moller-Trumbore
                    let p = d.cross(t.e2);
                    let det = t.e1.dot(p);
                    if det.abs() < 1e-12 {
                        continue;
                    }
                    let inv_det = 1.0 / det;
                    let s = o - t.a;
                    let u = s.dot(p) * inv_det;
                    if !(-tol..=1.0 + tol).contains(&u) {
                        continue;
                    }
                    let q = s.cross(t.e1);
                    let v = d.dot(q) * inv_det;
                    if v < -tol || u + v > 1.0 + tol {
                        continue;
                    }
                    let tt = t.e2.dot(q) * inv_det;
                    if tt > tmin && tt < tbest {
                        tbest = tt;
                        best = Some((tt, i as usize));
                        if any {
                            return best;
                        }
                    }
                }
            } else {
                let (l, r) = (node.start, node.start + 1);
                // nearer child last, so it's popped first
                let dl = self.nodes[l as usize].b.hit(o, inv, tbest, pad);
                let dr = self.nodes[r as usize].b.hit(o, inv, tbest, pad);
                match (dl, dr) {
                    (Some(a), Some(b)) => {
                        if sp + 2 > stack.len() {
                            continue;
                        }
                        if a < b {
                            stack[sp] = r;
                            stack[sp + 1] = l;
                        } else {
                            stack[sp] = l;
                            stack[sp + 1] = r;
                        }
                        sp += 2;
                    }
                    (Some(_), None) => {
                        stack[sp] = l;
                        sp += 1;
                    }
                    (None, Some(_)) => {
                        stack[sp] = r;
                        sp += 1;
                    }
                    _ => {}
                }
            }
        }
        best
    }
}
