//! Drawing with lines, the way a push/pull modeler does it:
//!
//!  - A line ending on the middle of an edge splits that edge there.
//!  - A line drawn across a face, edge to edge, cuts the face in two
//!    (that's how you make a roof ridge or divide a wall into floors).
//!  - A line that closes a flat loop of lines makes a face.

use crate::geom;
use crate::model::{pairs, Face, Id, Model, WELD};
use anyhow::Result;
use glam::DVec3;
use std::collections::{BTreeSet, HashMap};

const ON_EDGE: f64 = 1e-6;

pub struct LineResult {
    pub edges: Vec<Id>,
    pub faces: Vec<Id>,
}

impl Model {
    /// Edge (in the active group) whose interior contains `p`.
    pub fn edge_through(&self, p: DVec3) -> Option<Id> {
        let g = self.active_group;
        self.edges.iter().find_map(|(&id, e)| {
            crate::deadline::poll();
            if e.group != g {
                return None;
            }
            let (a, b) = (self.p(e.a), self.p(e.b));
            let ab = b - a;
            let t = (p - a).dot(ab) / ab.length_squared();
            (t > 1e-9 && t < 1.0 - 1e-9 && (a + ab * t).distance(p) < ON_EDGE).then_some(id)
        })
    }

    /// Insert a vertex at `p` on edge `eid` (and in every face loop using it).
    pub fn split_edge(&mut self, eid: Id, p: DVec3) -> Id {
        let e = self.edges[&eid].clone();
        let v = self.vertex_in(p, e.group);
        if v == e.a || v == e.b {
            return v;
        }
        self.edges.remove(&eid);
        for (x, y) in [(e.a, v), (v, e.b)] {
            let id = self.edge(x, y);
            let ne = self.edges.get_mut(&id).unwrap();
            ne.soft = e.soft;
            ne.hidden = e.hidden;
            // PATCH Axiordos (ver VENDORED.md, patch 21): o pedaço de uma curva continua da mesma curva, e o de uma
            // costura continua costura. Sem isso, partir um arco ou um círculo deixava o pedaço solto da curva.
            ne.curve = e.curve;
            ne.seam = e.seam;
        }
        for f in self.faces.values_mut() {
            for l in std::iter::once(&mut f.outer).chain(f.holes.iter_mut()) {
                let n = l.len();
                if let Some(i) = (0..n).find(|&i| {
                    let (x, y) = (l[i], l[(i + 1) % n]);
                    (x == e.a && y == e.b) || (x == e.b && y == e.a)
                }) {
                    l.insert(i + 1, v);
                }
            }
        }
        v
    }

    /// Make a new loop share whole edges with what it touches: a corner of `lp`
    /// in the middle of an existing edge splits that edge (in every face using
    /// it), and a vertex already lying along one of `lp`'s sides joins the loop.
    /// A rectangle drawn at a face's edge would otherwise leave the faces across
    /// that edge with the long, unsplit edge, and the solid would count as open.
    pub(crate) fn stitch_loop(&mut self, lp: &[Id]) -> Vec<Id> {
        for &v in lp {
            let p = self.p(v);
            if let Some(e) = self.edge_through(p) {
                self.split_edge(e, p);
            }
        }
        let g = self.active_group;
        let mut out = Vec::with_capacity(lp.len());
        for (a, b) in pairs(lp) {
            out.push(a);
            let (pa, pb) = (self.p(a), self.p(b));
            let ab = pb - pa;
            let mut along: Vec<(f64, Id)> = self
                .vertices
                .iter()
                .filter(|(id, v)| v.group == g && !lp.contains(id))
                .filter_map(|(&id, v)| {
                    let t = (v.p - pa).dot(ab) / ab.length_squared();
                    (t > 1e-9 && t < 1.0 - 1e-9 && (pa + ab * t).distance(v.p) < ON_EDGE).then_some((t, id))
                })
                .collect();
            along.sort_by(|x, y| x.0.total_cmp(&y.0));
            out.extend(along.into_iter().map(|(_, id)| id));
        }
        out
    }

    /// A vertex at `p`: an existing one, one splitting an edge, or a new one.
    pub fn vertex_on(&mut self, p: DVec3) -> Id {
        let g = self.active_group;
        if let Some((&id, _)) = self.vertices.iter().find(|(_, v)| {
            crate::deadline::poll();
            v.group == g && v.p.distance(p) < WELD
        }) {
            return id;
        }
        match self.edge_through(p) {
            Some(e) => self.split_edge(e, p),
            None => self.vertex(p),
        }
    }

    /// Draw a straight line. Where it crosses existing edges both are split,
    /// so a transom across a mullion makes four panes. Each piece then splits
    /// edges it lands on, cuts faces it crosses edge-to-edge, and closes loops.
    pub fn draw_line(&mut self, p: DVec3, q: DVec3) -> Result<LineResult> {
        self.check_deadline()?;
        let g = self.active_group;
        let mut cuts: Vec<(f64, DVec3)> = self
            .edges
            .values()
            .filter(|e| e.group == g)
            .filter_map(|e| {
                crate::deadline::poll();
                crossing(p, q, self.p(e.a), self.p(e.b))
            })
            .collect();
        cuts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        cuts.dedup_by(|a, b| a.1.distance(b.1) < WELD);
        if cuts.is_empty() {
            return self.draw_segment(p, q);
        }
        let mut pts = vec![p];
        pts.extend(cuts.into_iter().map(|c| c.1));
        pts.push(q);
        let mut out = LineResult { edges: vec![], faces: vec![] };
        for w in pts.windows(2) {
            let r = self.draw_segment(w[0], w[1])?;
            out.edges.extend(r.edges);
            out.faces.extend(r.faces);
        }
        Ok(out)
    }

    fn draw_segment(&mut self, p: DVec3, q: DVec3) -> Result<LineResult> {
        let a = self.vertex_on(p);
        let b = self.vertex_on(q);
        let mut out = LineResult { edges: vec![], faces: vec![] };
        if a == b {
            return Ok(out);
        }
        out.edges.push(self.edge(a, b));

        // a chord across an existing face?
        let mid = (self.p(a) + self.p(b)) * 0.5;
        let chord = self.faces.iter().find_map(|(&id, f)| {
            crate::deadline::poll();
            let n = f.outer.len();
            let ia = f.outer.iter().position(|&v| v == a)?;
            let ib = f.outer.iter().position(|&v| v == b)?;
            let adjacent = (ia + 1) % n == ib || (ib + 1) % n == ia;
            (!adjacent && self.contains(id, mid)).then_some((id, ia, ib))
        });
        if let Some((fid, ia, ib)) = chord {
            let (f1, f2) = self.split_face(fid, ia, ib);
            out.faces.extend([f1, f2]);
            return Ok(out);
        }

        // a closed flat loop?
        out.faces.extend(self.close_loops(a, b));
        Ok(out)
    }

    /// Cut face `fid` along the chord between outer-loop positions ia and ib.
    fn split_face(&mut self, fid: Id, ia: usize, ib: usize) -> (Id, Id) {
        let f = self.faces[&fid].clone();
        let n = f.outer.len();
        let walk = |from: usize, to: usize| -> Vec<Id> {
            let mut l = vec![];
            let mut i = from;
            loop {
                l.push(f.outer[i]);
                if i == to {
                    break;
                }
                i = (i + 1) % n;
            }
            l
        };
        let (l1, l2) = (walk(ia, ib), walk(ib, ia));
        let normal = self.normal(fid);
        let (u, v) = geom::basis(normal);
        let poly1 = geom::to2d(&self.pts(&l1), u, v);
        let (mut h1, mut h2) = (vec![], vec![]);
        for h in &f.holes {
            let q = geom::to2d(&[self.p(h[0])], u, v)[0];
            if geom::inside(q, &poly1) { h1.push(h.clone()) } else { h2.push(h.clone()) }
        }
        self.faces.insert(fid, Face { outer: l1, holes: h1, uv: None, uv2: None, ..f.clone() });
        let other = self.insert_face(Face { outer: l2, holes: h2, uv: None, uv2: None, ..f });
        (fid, other)
    }

    /// Faces for the smallest flat loops through the new edge a-b: one on each
    /// side when the line divides a region.
    fn close_loops(&mut self, a: Id, b: Id) -> Vec<Id> {
        let g = self.active_group;
        let mut adj: HashMap<Id, Vec<Id>> = HashMap::new();
        for e in self.edges.values().filter(|e| e.group == g) {
            crate::deadline::poll();
            adj.entry(e.a).or_default().push(e.b);
            adj.entry(e.b).or_default().push(e.a);
        }
        // simple paths b -> a, not using a-b directly, up to 14 edges
        let mut cycles: Vec<Vec<Id>> = Vec::new();
        let mut path = vec![b];
        let mut seen: BTreeSet<Id> = [a, b].into_iter().collect();
        fn dfs(
            m: &Model,
            adj: &HashMap<Id, Vec<Id>>,
            a: Id,
            path: &mut Vec<Id>,
            seen: &mut BTreeSet<Id>,
            out: &mut Vec<Vec<Id>>,
            budget: &mut usize,
        ) {
            if *budget == 0 || path.len() > 14 || out.len() > 64 {
                return;
            }
            crate::deadline::poll();
            *budget -= 1;
            let cur = *path.last().unwrap();
            for &nx in adj.get(&cur).map(|v| v.as_slice()).unwrap_or(&[]) {
                if nx == a && path.len() >= 2 {
                    let mut cyc = vec![a];
                    cyc.extend(path.iter().copied());
                    out.push(cyc);
                    continue;
                }
                if seen.contains(&nx) {
                    continue;
                }
                // stay on one plane once three points fix it
                let mut pts = vec![m.p(a)];
                pts.extend(path.iter().map(|v| m.p(*v)));
                pts.push(m.p(nx));
                if !planar(&pts) {
                    continue;
                }
                seen.insert(nx);
                path.push(nx);
                dfs(m, adj, a, path, seen, out, budget);
                path.pop();
                seen.remove(&nx);
            }
        }
        let mut budget = 20_000;
        dfs(self, &adj, a, &mut path, &mut seen, &mut cycles, &mut budget);

        // valid: flat, not already a face, no shortcut edge inside (keeps it minimal)
        let mut cands: Vec<(f64, Vec<Id>)> = cycles
            .into_iter()
            .filter(|c| {
                let pts = self.pts(c);
                geom::area(&pts) > 1e-9 && planar(&pts) && !self.faces.values().any(|f| same(&f.outer, c))
            })
            .map(|c| (geom::area(&self.pts(&c)), c))
            .collect();
        cands.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap());

        let mut made: Vec<Id> = Vec::new();
        let mut used: Vec<Vec<DVec3>> = Vec::new();
        // each face's plane, worked out once per set of faces (add_face can split or replace faces, so it is
        // worked out again after each loop is added, at most twice): the cover test below only looks at faces in the loop's plane
        let plane_cache = |m: &Model| -> Vec<(Id, DVec3, DVec3)> {
            m.faces
                .iter()
                .map(|(&id, f)| {
                    crate::deadline::poll();
                    (id, geom::newell(&m.pts(&f.outer)), m.p(f.outer[0]))
                })
                .collect()
        };
        let mut planes: Vec<(Id, DVec3, DVec3)> = if cands.is_empty() { Vec::new() } else { plane_cache(self) };
        for (_, c) in cands {
            if made.len() == 2 {
                break;
            }
            let pts = self.pts(&c);
            let n = geom::newell(&pts);
            let (u, v) = geom::basis(n);
            let mid = geom::to2d(&[interior_point(&pts, n)], u, v)[0];
            let poly = geom::to2d(&pts, u, v);
            // must not overlap a loop we already used (other side of the line only)
            let overlaps = used.iter().any(|o| {
                let op = geom::to2d(o, u, v);
                geom::inside(mid, &op) || geom::inside(geom::to2d(&[interior_point(o, n)], u, v)[0], &poly)
            });
            // and must not cover an existing coplanar face. (A loop drawn
            // inside a face is fine: add_face makes it a hole in that face
            // plus a new face, like a rectangle drawn on a wall.)
            let covers = planes.iter().any(|(id, fnorm, fp0)| {
                crate::deadline::poll();
                if fnorm.dot(n).abs() < 1.0 - 1e-9 || (*fp0 - pts[0]).dot(n).abs() > 1e-6 {
                    return false;
                }
                let Some(f) = self.faces.get(id) else { return false };
                let fp = self.pts(&f.outer);
                // covered = its whole outline is within the new loop
                geom::to2d(&fp, u, v).iter().all(|q| geom::inside_or_on(*q, &poly)) && geom::inside(geom::to2d(&[interior_point(&fp, n)], u, v)[0], &poly)
            });
            if overlaps || covers {
                continue;
            }
            if let Ok(id) = self.add_face(c.clone()) {
                if made.is_empty() {
                    planes = plane_cache(self);
                }
                made.push(id);
                used.push(pts);
            }
        }
        made
    }
}

/// Where segment p-q crosses segment a-b in its interior (parameter along
/// p-q, and the point), if they actually meet.
pub(crate) fn crossing(p: DVec3, q: DVec3, a: DVec3, b: DVec3) -> Option<(f64, DVec3)> {
    let (d1, d2, r) = (q - p, b - a, p - a);
    let (aa, ee, f) = (d1.dot(d1), d2.dot(d2), d2.dot(r));
    let (c, bb) = (d1.dot(r), d1.dot(d2));
    let den = aa * ee - bb * bb;
    if den.abs() < 1e-12 {
        return None; // parallel
    }
    let t = (bb * f - c * ee) / den;
    let s = (bb * t + f) / ee;
    let tol = 1e-9;
    if t <= tol || t >= 1.0 - tol || s < -tol || s > 1.0 + tol {
        return None;
    }
    let (x, y) = (p + d1 * t, a + d2 * s);
    (x.distance(y) < 1e-6).then_some((t, x))
}

fn same(a: &[Id], b: &[Id]) -> bool {
    a.len() == b.len() && a.iter().collect::<BTreeSet<_>>() == b.iter().collect::<BTreeSet<_>>()
}

fn planar(pts: &[DVec3]) -> bool {
    let n = geom::newell_raw(pts);
    if n.length() < 1e-12 {
        return true; // still collinear: any plane works
    }
    let n = n.normalize();
    pts.iter().all(|p| (*p - pts[0]).dot(n).abs() < 1e-6)
}

/// A point strictly inside a planar loop (centroid if it works, else a nudge
/// in from the middle of the first edge).
pub fn interior_point(pts: &[DVec3], n: DVec3) -> DVec3 {
    let (u, v) = geom::basis(n);
    let poly = geom::to2d(pts, u, v);
    let c = geom::centroid(pts);
    if geom::inside(geom::to2d(&[c], u, v)[0], &poly) {
        return c;
    }
    for (i, j) in pairs_idx(pts.len()) {
        let m = (pts[i] + pts[j]) * 0.5;
        let inward = n.cross(pts[j] - pts[i]).normalize() * 1e-4;
        let q = m + inward;
        if geom::inside(geom::to2d(&[q], u, v)[0], &poly) {
            return q;
        }
    }
    c
}

fn pairs_idx(n: usize) -> impl Iterator<Item = (usize, usize)> {
    (0..n).map(move |i| (i, (i + 1) % n))
}
