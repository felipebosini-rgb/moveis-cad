//! Round Corner (#26): fillet or chamfer convex AND concave edges of a solid, and the corners where three of them
//! meet, with a radius and a segment count.
//!
//! It works the way Bevel does, with Solid Tools. Along every picked edge a long wedge is built whose end is a
//! profile (the corner and an arc tangent to both faces, or the corner and two points for a chamfer).
//!   * A convex edge: the wedge is SUBTRACTED from the solid.
//!   * A concave edge: the same wedge is ADDED (union), filling the inside corner with a fillet.
//!   * Where three edges of one kind meet at a vertex of exactly three faces, a rolling-ball patch is cut or added:
//!     the ball of the radius touching all three faces has a spherical triangle facing the vertex, and the cone from
//!     the vertex to that triangle is cut or filled, so the corner is a smooth patch and not three pinched tubes.
//!     (Two edges meeting at a vertex, or three of mixed kinds, are joined by the plain mitre of their wedges.)
//!   * `corner_only` rounds just those corner patches and leaves the edges sharp.
//!
//! The radius is one number for the whole call, clamped to what the faces next to the edges allow (the message says
//! so), because a patch needs the same radius on all three edges.

use crate::csg::{self, Op, Poly};
use crate::geom;
use crate::model::{Id, Model};
use anyhow::{bail, Result};
use glam::{DMat3, DVec3};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Most edges one call takes (each is a boolean piece: more is a model to split up first).
pub const MAX_EDGES: usize = 4000;
/// Most segments around one rounded edge.
pub const MAX_SEGMENTS: usize = 32;
/// Most triangles all the cutters of one call may have (estimated before they are built): the person's, and an agent's or a
/// plugin's. A call at the edge and segment caps would need over half a million and gigabytes.
const MAX_CUTTER_TRIS: usize = 50_000;
const MAX_CUTTER_TRIS_UNTRUSTED: usize = 40_000;
/// What the solid being cut adds to that estimate: each cutter is combined with it, and the cost of combining grows
/// faster than its size, so a big solid counts as `triangles^2 / SOLID_WEIGHT` cutter triangles.
const SOLID_WEIGHT: usize = 1500;
/// A cutter's push past the ends of an edge, so it is not flush with what it cuts.
const EXT: f64 = 1e-4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Round,
    Chamfer,
    CornerOnly,
}

impl Mode {
    pub fn parse(s: &str) -> Result<Mode> {
        Ok(match s {
            "round" => Mode::Round,
            "chamfer" => Mode::Chamfer,
            "corner_only" => Mode::CornerOnly,
            other => bail!("unknown mode \"{other}\": use round, chamfer or corner_only"),
        })
    }
}

/// What a call did.
pub struct RoundReport {
    pub groups: Vec<Id>,
    pub radius: f64,
    pub clamped: bool,
    pub message: Option<String>,
    pub convex: usize,
    pub concave: usize,
    pub corners: usize,
    pub flat_skipped: usize,
}

impl RoundReport {
    pub fn to_json(&self) -> Value {
        json!({
            "groups": self.groups, "group": self.groups.first(), "radius": self.radius, "clamped": self.clamped,
            "message": self.message, "convex_edges": self.convex, "concave_edges": self.concave,
            "corners": self.corners, "flat_skipped": self.flat_skipped,
        })
    }
}

struct EdgeInfo {
    g: Id,
    v: [Id; 2],
    p: [DVec3; 2],
    dir: DVec3,
    len: f64,
    d: [DVec3; 2],
    n: [DVec3; 2],
    faces: [Id; 2],
    theta: f64,
    convex: bool,
}

impl EdgeInfo {
    /// The cross-section at `at` (a point on the edge). For a concave edge (`outer` false) it is the filler: the
    /// corner pushed a hair into the solid, then the arc. For a convex edge (`outer`) it is the cut: the arc, closed
    /// on the air side by a box well past the edge, so what stands in the air there (the fillet of an inside edge
    /// that meets this rim) is trimmed cleanly, with no razor-thin slivers.
    fn profile(&self, at: DVec3, size: f64, segments: usize, outer: bool) -> Vec<DVec3> {
        let (d1, d2) = (self.d[0], self.d[1]);
        let half = self.theta / 2.0;
        let (t1, t2, arc): (DVec3, DVec3, Vec<DVec3>) = if segments == 1 {
            (at + d1 * size, at + d2 * size, Vec::new())
        } else {
            let s = size / half.tan();
            let (t1, t2) = (at + d1 * s, at + d2 * s);
            let o = at + (d1 + d2).normalize() * (size / half.sin());
            let (u1, u2) = ((t1 - o) / size, (t2 - o) / size);
            let ang = u1.dot(u2).clamp(-1.0, 1.0).acos();
            let mid = (1..segments)
                .map(|k| {
                    let t = k as f64 / segments as f64;
                    o + (u1 * ((1.0 - t) * ang).sin() + u2 * (t * ang).sin()) / ang.sin() * size
                })
                .collect();
            (t1, t2, mid)
        };
        if outer {
            let tangent = (t1 - at).length().max(size);
            let k = 1.25 * tangent.max(size);
            let qc = at - (d1 + d2).normalize() * (k / half.sin());
            let mut p = vec![t1];
            p.extend(arc);
            p.extend([t2, t2 + self.n[1] * k, qc, t1 + self.n[0] * k]);
            return p;
        }
        let corner = at - (d1 + d2).normalize() * EXT;
        let mut p = vec![corner, t1];
        p.extend(arc);
        p.push(t2);
        p
    }
}

/// Is `p` inside the closed polygon soup? (A ray in an unlikely direction, counting what it crosses.)
fn inside(polys: &[Poly], p: DVec3) -> bool {
    let dir = DVec3::new(0.577_350_3, 0.314_159_3, 0.752_3).normalize();
    let mut hits = 0;
    for poly in polys {
        let q = &poly.pts;
        for i in 1..q.len().saturating_sub(1) {
            let (a, b, c) = (q[0], q[i], q[i + 1]);
            let (e1, e2) = (b - a, c - a);
            let h = dir.cross(e2);
            let det = e1.dot(h);
            if det.abs() < 1e-14 {
                continue;
            }
            let f = 1.0 / det;
            let s = p - a;
            let u = f * s.dot(h);
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let qv = s.cross(e1);
            let v = f * dir.dot(qv);
            if v < 0.0 || u + v > 1.0 {
                continue;
            }
            if f * e2.dot(qv) > 1e-9 {
                hits += 1;
            }
        }
    }
    hits % 2 == 1
}

/// A corner where three edges of one kind meet.
struct Patch {
    g: Id,
    convex: bool,
    v: DVec3,
    c: DVec3,
    u: [DVec3; 3],
    /// (edge index, direction away from the vertex)
    edges: [(usize, DVec3); 3],
}

fn slerp(a: DVec3, b: DVec3, t: f64) -> DVec3 {
    let ang = a.dot(b).clamp(-1.0, 1.0).acos();
    if ang < 1e-9 {
        return a;
    }
    (a * ((1.0 - t) * ang).sin() + b * (t * ang).sin()) / ang.sin()
}

/// The cone from the vertex to the spherical triangle of the rolling ball.
fn cone(pa: &Patch, r: f64, n: usize, material: &Option<String>) -> Vec<Poly> {
    let apex = pa.v + (pa.v - pa.c).normalize() * EXT;
    let at = |i: usize, j: usize| -> DVec3 {
        let k = n - i - j;
        let dirv = if k == 0 {
            slerp(pa.u[0], pa.u[1], j as f64 / n as f64)
        } else if i == 0 {
            slerp(pa.u[1], pa.u[2], k as f64 / n as f64)
        } else if j == 0 {
            slerp(pa.u[0], pa.u[2], k as f64 / n as f64)
        } else {
            (pa.u[0] * i as f64 + pa.u[1] * j as f64 + pa.u[2] * k as f64).normalize()
        };
        pa.c + dirv * r
    };
    let inner = pa.v + (pa.c - pa.v) * 0.3;
    let mut out = Vec::new();
    let mut push = |mut t: Vec<DVec3>, from: DVec3| {
        let nrm = (t[1] - t[0]).cross(t[2] - t[0]);
        let mid = (t[0] + t[1] + t[2]) / 3.0;
        if nrm.dot(mid - from) < 0.0 {
            t.reverse();
        }
        out.extend(Poly::new(t, material.clone()));
    };
    for i in 0..n {
        for j in 0..(n - i) {
            push(vec![at(i, j), at(i + 1, j), at(i, j + 1)], apex);
            if i + j + 1 < n {
                push(vec![at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)], apex);
            }
        }
    }
    for s in 0..n {
        push(vec![apex, at(s, 0), at(s + 1, 0)], inner);
        push(vec![apex, at(0, s), at(0, s + 1)], inner);
        push(vec![apex, at(s, n - s), at(s + 1, n - s - 1)], inner);
    }
    out
}

impl Model {
    /// Is `p` (on the plane of face `f`) inside the face: in its outline and not in a hole?
    fn in_face(&self, f: Id, p: DVec3) -> bool {
        let face = &self.faces[&f];
        let n = self.normal(f).abs();
        let axis = if n.x >= n.y && n.x >= n.z { 0 } else if n.y >= n.z { 1 } else { 2 };
        let flat = |q: DVec3| match axis {
            0 => (q.y, q.z),
            1 => (q.x, q.z),
            _ => (q.x, q.y),
        };
        let (px, py) = flat(p);
        let mut inside = false;
        for l in face.loops() {
            let pts = self.pts(l);
            for i in 0..pts.len() {
                let (a, b) = (flat(pts[i]), flat(pts[(i + 1) % pts.len()]));
                if (a.1 > py) != (b.1 > py) && px < (b.0 - a.0) * (py - a.1) / (b.1 - a.1) + a.0 {
                    inside = !inside;
                }
            }
        }
        inside
    }

    /// Round or chamfer edges (given, or the edges of the given faces) of solid groups. See the module notes.
    pub fn round_corner(&mut self, edge_ids: &[Id], face_ids: &[Id], radius: f64, segments: usize, mode: Mode) -> Result<RoundReport> {
        if !radius.is_finite() || radius <= 0.0 {
            bail!("the radius must be a positive length");
        }
        let segments = if mode == Mode::Chamfer { 1 } else { segments.clamp(1, MAX_SEGMENTS) };
        let mut picked: BTreeSet<Id> = edge_ids.iter().copied().collect();
        let explicit = picked.clone();
        for f in face_ids {
            let Some(face) = self.faces.get(f) else { bail!("{f} is not a face") };
            for l in face.loops() {
                for (a, b) in crate::model::pairs(l) {
                    if let Some(e) = self.find_edge(a, b) {
                        picked.insert(e);
                    }
                }
            }
        }
        if picked.is_empty() {
            bail!("pick the edges (or faces) to round");
        }
        if picked.len() > MAX_EDGES {
            bail!("that is {} edges: round at most {MAX_EDGES} at a time", picked.len());
        }
        // too many cutters for the caller: said before anything is looked at (the cost grows with edges x segments)
        let budget = if self.effective_deadline().is_some() { MAX_CUTTER_TRIS_UNTRUSTED } else { MAX_CUTTER_TRIS };
        let solid_cost = {
            let groups: BTreeSet<Option<Id>> = picked.iter().filter_map(|e| self.edges.get(e)).map(|e| e.group).collect();
            let mut tris: HashMap<Option<Id>, usize> = HashMap::new();
            for f in self.faces.values() {
                if groups.contains(&f.group) {
                    let t = (f.outer.len().saturating_sub(2)) + f.holes.iter().map(|h| h.len() + 2).sum::<usize>();
                    *tris.entry(f.group).or_default() += t;
                }
            }
            tris.values().map(|t| t.saturating_mul(*t) / SOLID_WEIGHT).max().unwrap_or(0)
        };
        if mode != Mode::CornerOnly && picked.len().saturating_mul(4 * (segments + 2)).saturating_add(solid_cost) > budget {
            let room = budget.saturating_sub(solid_cost) / (4 * (segments + 2));
            if room == 0 {
                bail!("that is {} edges on a solid with a great many faces; the most for one call is what a simpler solid allows: round a simpler solid, or fewer edges at fewer segments", picked.len());
            }
            bail!("that is {} edges at {segments} segments; the most for one call is about {room} (round fewer edges at a time, or use fewer segments)", picked.len());
        }
        // the working origin: the rounding is built near it, so far from the world's origin it keeps its precision
        let origin = picked
            .iter()
            .next()
            .and_then(|e| self.edges.get(e))
            .map(|e| self.p(e.a).round())
            .filter(|o| o.abs().max_element() > 1000.0)
            .unwrap_or(DVec3::ZERO);
        // which faces use each edge
        let mut by_edge: HashMap<(Id, Id), Vec<Id>> = HashMap::new();
        for (&fid, f) in &self.faces {
            for l in f.loops() {
                for (x, y) in crate::model::pairs(l) {
                    let v = by_edge.entry((x.min(y), x.max(y))).or_default();
                    if !v.contains(&fid) {
                        v.push(fid);
                    }
                }
            }
        }
        let mut infos: Vec<EdgeInfo> = Vec::new();
        let mut flat = 0usize;
        for (i, &eid) in picked.iter().enumerate() {
            if i % 64 == 0 {
                self.check_deadline()?;
            }
            let strict = explicit.contains(&eid);
            let Some(e) = self.edges.get(&eid).cloned() else { bail!("{eid} is not an edge") };
            let Some(g) = e.group.filter(|g| self.groups.contains_key(g)) else {
                if strict {
                    bail!("round works on solids: make the shape a group first (select it, right-click, Make group)")
                }
                continue;
            };
            let (a, b) = (self.p(e.a) - origin, self.p(e.b) - origin);
            let along = b - a;
            if along.length() < 1e-6 {
                continue;
            }
            let dir = along.normalize();
            let faces = by_edge.get(&(e.a.min(e.b), e.a.max(e.b))).cloned().unwrap_or_default();
            if faces.len() != 2 {
                if strict {
                    bail!("an edge to round must be shared by two faces");
                }
                continue;
            }
            let mid = (a + b) / 2.0;
            let mut ds = [DVec3::ZERO; 2];
            let mut ns = [DVec3::ZERO; 2];
            for (k, f) in faces.iter().enumerate() {
                let n = self.normal(*f);
                let mut d = n.cross(dir).normalize();
                // which way is into the face: a point just inside it (not the centroid: an L-shaped face, or one with
                // a hole, has a centroid on the wrong side of some edges)
                let step = 1e-4;
                if !self.in_face(*f, mid + origin + d * step) {
                    if self.in_face(*f, mid + origin - d * step) {
                        d = -d;
                    } else if (geom::centroid(&self.pts(&self.faces[f].outer)) - origin - mid).dot(d) < 0.0 {
                        d = -d;
                    }
                }
                ds[k] = d;
                ns[k] = n;
            }
            let theta = ds[0].dot(ds[1]).clamp(-1.0, 1.0).acos();
            if !(1e-3..=std::f64::consts::PI - 1e-3).contains(&theta) {
                flat += 1;
                continue;
            }
            let convex = ns[0].dot(ds[1]) <= 1e-6;
            infos.push(EdgeInfo { g, v: [e.a, e.b], p: [a, b], dir, len: along.length(), d: ds, n: ns, faces: [faces[0], faces[1]], theta, convex });
        }
        if infos.is_empty() {
            bail!("nothing to round: the picked edges are flat, or not edges of a solid group");
        }

        // ---- the radius: what every picked edge allows
        let pick_faces: BTreeMap<Id, usize> = {
            let mut m = BTreeMap::new();
            for e in &infos {
                for f in e.faces {
                    *m.entry(f).or_insert(0) += 1;
                }
            }
            m
        };
        let mut at_vertex: HashMap<Id, usize> = HashMap::new();
        for e in &infos {
            for v in e.v {
                *at_vertex.entry(v).or_insert(0) += 1;
            }
        }
        let mut allowed = f64::INFINITY;
        for e in &infos {
            let mut s_max = f64::INFINITY;
            for k in 0..2 {
                // how far the face runs away from the edge
                let w = self.faces[&e.faces[k]].outer.iter().map(|&v| (self.p(v) - origin - e.p[0]).dot(e.d[k])).fold(0.0_f64, f64::max);
                let share = if pick_faces[&e.faces[k]] > 1 { 0.5 } else { 0.98 };
                s_max = s_max.min(w * share);
            }
            if e.v.iter().any(|v| at_vertex[v] > 1) {
                s_max = s_max.min(e.len * 0.5);
            }
            // tangent length s = radius / tan(theta / 2) for a round; a chamfer's distance is s itself
            let r_max = if mode == Mode::Chamfer || segments == 1 { s_max } else { s_max * (e.theta / 2.0).tan() };
            allowed = allowed.min(r_max);
        }
        let used = radius.min(allowed);
        if used < 1e-5 {
            bail!("the faces next to those edges are too narrow to round at all");
        }
        let clamped = used < radius * (1.0 - 1e-9);
        let unit = |x: f64| format!("{:.4}", x).trim_end_matches('0').trim_end_matches('.').to_string();
        let message = clamped.then(|| format!("The radius was reduced from {} to {} m: that is the most the faces next to the edges allow.", unit(radius), unit(used)));
        let (size, segments) = (used, segments);
        let chamfer = mode == Mode::Chamfer || segments == 1;

        // ---- corners: a vertex of exactly three faces where three picked edges of one kind meet
        let mut patches: Vec<Patch> = Vec::new();
        if !chamfer || mode == Mode::CornerOnly {
            let mut degree: HashMap<Id, usize> = HashMap::new();
            for e in self.edges.values() {
                *degree.entry(e.a).or_insert(0) += 1;
                *degree.entry(e.b).or_insert(0) += 1;
            }
            let mut incident: BTreeMap<Id, Vec<usize>> = BTreeMap::new();
            for (i, e) in infos.iter().enumerate() {
                for v in e.v {
                    incident.entry(v).or_default().push(i);
                }
            }
            for (v, es) in &incident {
                if es.len() != 3 || degree.get(v) != Some(&3) {
                    continue;
                }
                let g = infos[es[0]].g;
                let convex = infos[es[0]].convex;
                if es.iter().any(|&i| infos[i].g != g || infos[i].convex != convex) {
                    continue;
                }
                let mut fs: BTreeSet<Id> = BTreeSet::new();
                for &i in es {
                    fs.extend(infos[i].faces);
                }
                if fs.len() != 3 {
                    continue;
                }
                let vp = self.p(*v) - origin;
                let ns: Vec<DVec3> = fs.iter().map(|&f| self.normal(f)).collect();
                let m = DMat3::from_cols(ns[0], ns[1], ns[2]).transpose();
                if m.determinant().abs() < 1e-6 {
                    continue;
                }
                let sgn = if convex { -size } else { size };
                let rhs = DVec3::new(ns[0].dot(vp) + sgn, ns[1].dot(vp) + sgn, ns[2].dot(vp) + sgn);
                let c = m.inverse() * rhs;
                let u = [-ns[0] * sgn.signum(), -ns[1] * sgn.signum(), -ns[2] * sgn.signum()];
                let away = |i: usize| {
                    let e = &infos[i];
                    if e.v[0] == *v { e.dir } else { -e.dir }
                };
                patches.push(Patch { g, convex, v: vp, c, u, edges: [(es[0], away(es[0])), (es[1], away(es[1])), (es[2], away(es[2]))] });
            }
        }

        // ---- cutters per group: (subtract, add)
        let world = self.world_faces();
        let mut face_at: HashMap<Id, usize> = HashMap::new();
        for (i, w) in world.iter().enumerate() {
            if let Some(f) = w.face {
                face_at.entry(f).or_insert(i);
            }
        }
        let material_of = |m: &mut Model, f: Id| face_at.get(&f).and_then(|&i| csg::material_key(m, &world[i]));
        struct Work {
            sub: Vec<Vec<Poly>>,
            /// concave wedges: edge index (built once the solid is known, to see what is past each end)
            add_edges: Vec<usize>,
            add: Vec<Vec<Poly>>,
        }
        let mut work: BTreeMap<Id, Work> = BTreeMap::new();
        fn wk(w: &mut BTreeMap<Id, Work>, g: Id) -> &mut Work {
            w.entry(g).or_insert_with(|| Work { sub: Vec::new(), add_edges: Vec::new(), add: Vec::new() })
        }
        let (mut convex_n, mut concave_n) = (0, 0);
        for (i, e) in infos.iter().enumerate() {
            if e.convex { convex_n += 1 } else { concave_n += 1 }
            if mode == Mode::CornerOnly {
                continue;
            }
            if e.convex {
                let mat = material_of(self, e.faces[0]);
                let start: Vec<DVec3> = e.profile(e.p[0], size, segments, true).iter().map(|q| *q - e.dir * EXT).collect();
                wk(&mut work, e.g).sub.push(csg::prism(&start, e.dir * (e.len + 2.0 * EXT), mat));
            } else {
                wk(&mut work, e.g).add_edges.push(i);
            }
        }
        for pa in &patches {
            let mat = material_of(self, infos[pa.edges[0].0].faces[0]);
            let w = wk(&mut work, pa.g);
            let list = if pa.convex { &mut w.sub } else { &mut w.add };
            list.push(cone(pa, size, segments, &mat));
            if mode == Mode::CornerOnly {
                // the edge runs up to the ball's end plane, so the corner is the whole corner cube minus the ball
                for &(i, away) in &pa.edges {
                    let e = &infos[i];
                    let reach = (pa.c - pa.v).dot(away).max(0.0);
                    let start: Vec<DVec3> = e.profile(pa.v, size, segments, pa.convex).iter().map(|q| *q - away * EXT).collect();
                    list.push(csg::prism(&start, away * (reach + EXT), mat.clone()));
                }
            }
        }
        let corners = patches.len();

        // ---- what the cutters will cost, before any is built: a call too big for its caller is refused now, not after
        // gigabytes were spent finding out
        let prisms = if mode == Mode::CornerOnly { patches.len() * 3 } else { infos.len() };
        let tris = prisms.saturating_mul(4 * (segments + 2)).saturating_add(patches.len().saturating_mul(segments * segments + 3 * segments));
        let tris = tris.saturating_add(solid_cost);
        if tris > budget {
            bail!("that would take about {tris} cutting triangles ({} edges, {segments} segments); the most for one call is {budget}: round fewer edges at a time, or use fewer segments", infos.len());
        }

        // ---- cut and fill, group by group
        let mut faces_of_group: HashMap<Id, Vec<&crate::components::WFace>> = HashMap::new();
        for w in &world {
            if let (Some(g), Some(_)) = (w.group, w.face) {
                faces_of_group.entry(g).or_default().push(w);
            }
        }
        let mut out = Vec::new();
        for (g, job) in work {
            self.check_deadline()?;
            let mut result = match faces_of_group.get(&g) {
                Some(fs) if self.groups.contains_key(&g) => csg::solid_polys_of(self, g, fs, false)?,
                _ => csg::solid_polys(self, g)?,
            };
            result.iter_mut().for_each(|p| p.shift(-origin));
            // fillers go in first, so a rounded rim is cut after them (and through them), and the probe for what
            // is past each end of a concave wedge sees the solid as it was
            let mut add = job.add;
            for &i in &job.add_edges {
                self.check_deadline()?;
                let e = &infos[i];
                let bis = (e.d[0] + e.d[1]).normalize();
                let probe = |end: usize, out: DVec3| inside(&result, e.p[end] + out * 2e-3 + bis * 1e-3);
                let (e0, e1) = (if probe(0, -e.dir) { EXT } else { 0.0 }, if probe(1, e.dir) { EXT } else { 0.0 });
                let start: Vec<DVec3> = e.profile(e.p[0], size, segments, false).iter().map(|q| *q - e.dir * e0).collect();
                let mat = material_of(self, e.faces[0]);
                add.push(csg::prism(&start, e.dir * (e.len + e0 + e1), mat));
            }
            for batch in crate::edges::apart_batches(self, add)? {
                result = csg::boolean_for(self, result, batch, Op::Union)?;
            }
            for batch in crate::edges::apart_batches(self, job.sub)? {
                result = csg::boolean_for(self, result, batch, Op::Subtract)?;
            }
            result.iter_mut().for_each(|p| p.shift(origin));
            let name = csg::name_of(self, g);
            let parent = self.groups.get(&g).and_then(|x| x.parent);
            self.delete(&[g])?;
            let ng = csg::to_group(self, &result, &name)?;
            self.groups.get_mut(&ng).unwrap().parent = parent;
            out.push(ng);
        }
        Ok(RoundReport { groups: out, radius: used, clamped, message, convex: convex_n, concave: concave_n, corners, flat_skipped: flat })
    }
}
