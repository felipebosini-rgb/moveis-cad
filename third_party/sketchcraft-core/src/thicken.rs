//! Thicken and Joint Push/Pull (#28, 0.3.14).
//!
//! Both move a set of faces along *joined* normals: each point of the set goes along the average of the normals of
//! the selected faces that meet there, stretched by 1/cos of the angle between that direction and the faces, so every
//! face moves by the distance asked (a roof shell comes out one thickness all over, and the seams between faces stay
//! joined instead of opening or overlapping, as moving each face along its own normal does).
//!
//! * `thicken`: the surface becomes a closed solid: a second layer at the distance (or two layers, half each side of
//!   the surface), and a wall along every open border (the outline of the set, and the rim of any hole in it).
//! * `joint_push_pull`: the selected faces themselves move out (or in) along the joined normals; new faces stand only
//!   along the selection's outer border, joining it to the faces that stay.
//!
//! Faces made by moving points that no longer sit on one plane (a curved shell's quads) are split into triangles.
//! A distance the curvature can't take (the far layer would fold over itself) is refused, with the largest that works.

use crate::model::{pairs, Face, Id, Model, Vertex};
use anyhow::{bail, Result};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Most faces one thicken or joint push/pull takes.
pub const MAX_THICKEN_FACES: usize = 20_000;

/// A face's points must be this close to one plane (m) to stay one face.
const FLAT: f64 = 1e-6;
/// The joined direction must stay at least this close to the faces (cos of the angle): steeper folds are refused.
const MIN_COS: f64 = 0.2;

fn key(a: Id, b: Id) -> (Id, Id) {
    (a.min(b), a.max(b))
}

/// What a thicken or joint push/pull did.
#[derive(Debug, Default)]
pub struct Thickened {
    /// the faces of the new solid's far layer (thicken) or the moved faces (joint push/pull)
    pub faces: Vec<Id>,
    /// the faces along the borders
    pub walls: Vec<Id>,
}

/// The picked faces, oriented to agree with each other, with the joined offset direction at each point.
struct Prep {
    faces: Vec<Id>,
    group: Option<Id>,
    /// +1: the face's loops run along its side of the surface; -1: they run against it
    sign: HashMap<Id, f64>,
    /// per point: the unit direction (stretched by 1/cos) moving one unit of distance
    off: BTreeMap<Id, DVec3>,
    /// the faces' directed border edges as (from, to, face), loops taken in the oriented sense
    border: Vec<(Id, Id, Id)>,
    /// points on a border
    border_pts: BTreeSet<Id>,
}

impl Prep {
    fn loops(&self, m: &Model, f: Id) -> Vec<Vec<Id>> {
        let s = self.sign[&f];
        m.faces[&f].loops().map(|l| if s < 0.0 { l.iter().rev().copied().collect() } else { l.clone() }).collect()
    }

    /// where each point lands for the offset `dist` along the surface's side
    fn at(&self, m: &Model, v: Id, dist: f64) -> DVec3 {
        m.p(v) + self.off[&v] * dist
    }
}

impl Model {
    /// The faces to work on: those named, or (`group`) every face directly in a group.
    fn thicken_targets(&self, faces: &[Id], group: Option<Id>) -> Result<Vec<Id>> {
        let mut out: Vec<Id> = faces.to_vec();
        if let Some(g) = group {
            if !self.groups.contains_key(&g) {
                bail!("{g} isn't a group");
            }
            out.extend(self.faces.iter().filter(|(_, f)| f.group == Some(g)).map(|(&id, _)| id));
        }
        out.sort_unstable();
        out.dedup();
        if out.is_empty() {
            bail!("pick the faces to thicken, or name a group");
        }
        if out.len() > MAX_THICKEN_FACES {
            bail!("work on at most {MAX_THICKEN_FACES} faces at once");
        }
        for f in &out {
            if !self.faces.contains_key(f) {
                bail!("{f} isn't a face: pick faces");
            }
        }
        self.check_unlocked(&out)?;
        Ok(out)
    }

    fn thicken_prep(&self, faces: Vec<Id>) -> Result<Prep> {
        let group = self.faces[&faces[0]].group;
        if faces.iter().any(|f| self.faces[f].group != group) {
            bail!("the faces are in different groups: work on one group at a time");
        }
        for &f in &faces {
            let n = self.normal(f);
            if n.length() < 1e-12 || self.faces[&f].outer.len() < 3 {
                bail!("face {f} has no area, so it has no side to thicken");
            }
        }
        // which faces use each edge, and in which direction
        let mut by_edge: HashMap<(Id, Id), Vec<(Id, bool)>> = HashMap::new();
        for (i, &f) in faces.iter().enumerate() {
            if i % 512 == 0 {
                self.check_deadline()?;
            }
            for l in self.faces[&f].loops() {
                for (a, b) in pairs(l) {
                    by_edge.entry(key(a, b)).or_default().push((f, a < b));
                }
            }
        }
        if let Some((k, _)) = by_edge.iter().find(|(_, u)| u.len() > 2) {
            bail!("three or more of the faces meet along one edge (near point {}): thicken a surface with no branching", k.0);
        }
        // orient: neighbours must run their shared edge in opposite directions
        let mut sign: HashMap<Id, f64> = HashMap::new();
        for &start in &faces {
            if sign.contains_key(&start) {
                continue;
            }
            sign.insert(start, 1.0);
            let mut queue = vec![start];
            while let Some(f) = queue.pop() {
                for l in self.faces[&f].loops() {
                    for (a, b) in pairs(l) {
                        let users = &by_edge[&key(a, b)];
                        for &(g, fwd) in users {
                            if g == f {
                                continue;
                            }
                            let mine = a < b;
                            // same direction in the stored loops: one must be flipped
                            let want = if fwd == mine { -sign[&f] } else { sign[&f] };
                            match sign.get(&g) {
                                Some(&s) if s != want => bail!("the faces can't all face one way (a Möbius strip or a folded-over surface): thicken a simpler surface"),
                                Some(_) => {}
                                None => {
                                    sign.insert(g, want);
                                    queue.push(g);
                                }
                            }
                        }
                    }
                }
            }
        }
        let mut p = Prep { faces, group, sign, off: BTreeMap::new(), border: vec![], border_pts: BTreeSet::new() };
        // directed border edges
        for &f in &p.faces {
            for l in p.loops(self, f) {
                for (a, b) in pairs(&l) {
                    if by_edge[&key(a, b)].len() == 1 {
                        p.border.push((a, b, f));
                        p.border_pts.insert(a);
                        p.border_pts.insert(b);
                    }
                }
            }
        }
        // joined direction at each point: the oriented normals, weighted by the corner's angle
        let mut sum: BTreeMap<Id, DVec3> = BTreeMap::new();
        let mut at: BTreeMap<Id, Vec<DVec3>> = BTreeMap::new();
        for (i, &f) in p.faces.iter().enumerate() {
            if i % 512 == 0 {
                self.check_deadline()?;
            }
            let n = self.normal(f) * p.sign[&f];
            for l in self.faces[&f].loops() {
                let k = l.len();
                for i in 0..k {
                    let (a, b, c) = (self.p(l[(i + k - 1) % k]), self.p(l[i]), self.p(l[(i + 1) % k]));
                    let (u, w) = ((a - b).normalize_or_zero(), (c - b).normalize_or_zero());
                    let ang = u.dot(w).clamp(-1.0, 1.0).acos().max(1e-3);
                    *sum.entry(l[i]).or_default() += n * ang;
                    at.entry(l[i]).or_default().push(n);
                }
            }
        }
        for (v, s) in sum {
            if s.length() < 1e-9 {
                bail!("the faces round point {v} fold back on themselves, so they have no joined direction: thicken them in smaller pieces");
            }
            let dir = s.normalize();
            let ns = &at[&v];
            let cos = ns.iter().map(|n| dir.dot(*n)).sum::<f64>() / ns.len() as f64;
            if cos < MIN_COS {
                bail!("the surface folds too sharply at point {v} (about {:.0} degrees between faces): thicken a gentler surface, or the faces on each side of the fold separately", ns.iter().map(|n| dir.dot(*n).clamp(-1.0, 1.0).acos().to_degrees()).fold(0.0, f64::max));
            }
            p.off.insert(v, dir / cos);
        }
        Ok(p)
    }

    /// Does moving the faces by `dist` leave every face facing the way it did, none squashed to nothing, and every
    /// edge running the way it did? (A layer that folds over itself fails this.)
    fn thicken_fits(&self, p: &Prep, dist: f64) -> bool {
        for (i, &f) in p.faces.iter().enumerate() {
            if i % 512 == 0 && self.over_deadline() {
                return false;
            }
            for l in self.faces[&f].loops() {
                let old: Vec<DVec3> = l.iter().map(|&v| self.p(v)).collect();
                let new: Vec<DVec3> = l.iter().map(|&v| p.at(self, v, dist)).collect();
                let (n0, n1) = (crate::geom::newell_raw(&old), crate::geom::newell_raw(&new));
                if n1.dot(n0) <= 0.05 * n0.length_squared() {
                    return false;
                }
                let k = l.len();
                for i in 0..k {
                    let j = (i + 1) % k;
                    let (d0, d1) = (old[j] - old[i], new[j] - new[i]);
                    if d1.dot(d0) <= 0.0 {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// The largest distance (same sign) that still fits, to within a few percent.
    fn thicken_limit(&self, p: &Prep, dist: f64) -> f64 {
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..14 {
            let mid = (lo + hi) / 2.0;
            if self.thicken_fits(p, dist * mid) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        dist * lo
    }

    fn thicken_check_distance(&self, p: &Prep, extent: (f64, f64)) -> Result<()> {
        for d in [extent.0, extent.1] {
            if d != 0.0 && !self.thicken_fits(p, d) {
                let ok = self.thicken_limit(p, d).abs();
                bail!("{:.4} m is too thick for the curve of this surface: the far layer would fold over itself. About {:.4} m is the most it takes here (or thicken a flatter piece)", d.abs(), ok * 0.95);
            }
        }
        Ok(())
    }

    /// Faces for `loops` (an outline and any holes), copying the look of `from`; a face whose points don't sit on one
    /// plane becomes triangles. Edges are found through `ends` (kept up to date).
    fn emit_thick(&mut self, ends: &mut HashMap<(Id, Id), Id>, loops: Vec<Vec<Id>>, from: &Face, group: Option<Id>) -> Result<Vec<Id>> {
        let mut loops: Vec<Vec<Id>> = loops
            .into_iter()
            .map(|mut l| {
                l.dedup();
                while l.len() > 1 && l.first() == l.last() {
                    l.pop();
                }
                l
            })
            .collect();
        if loops[0].len() < 3 {
            return Ok(vec![]);
        }
        loops.retain(|l| l.len() >= 3);
        let flat = {
            let pts = self.pts(&loops[0]);
            let n = crate::geom::newell(&pts);
            n != DVec3::ZERO && loops.iter().all(|l| self.pts(l).iter().all(|p| (*p - pts[0]).dot(n).abs() <= FLAT))
        };
        let pieces: Vec<Vec<Vec<Id>>> = if flat {
            vec![loops]
        } else if loops.len() > 1 {
            bail!("a face with a hole in it would bend out of one plane when moved: thicken it in flat pieces");
        } else {
            let l = &loops[0];
            if l.len() == 3 {
                vec![vec![l.clone()]]
            } else if l.len() == 4 {
                // the shorter diagonal
                let d02 = self.p(l[0]).distance(self.p(l[2]));
                let d13 = self.p(l[1]).distance(self.p(l[3]));
                if d02 <= d13 {
                    vec![vec![vec![l[0], l[1], l[2]]], vec![vec![l[0], l[2], l[3]]]]
                } else {
                    vec![vec![vec![l[0], l[1], l[3]]], vec![vec![l[1], l[2], l[3]]]]
                }
            } else {
                (1..l.len() - 1).map(|i| vec![vec![l[0], l[i], l[i + 1]]]).collect()
            }
        };
        let mut made = vec![];
        for lp in pieces {
            if crate::geom::newell(&self.pts(&lp[0])) == DVec3::ZERO {
                continue;
            }
            for l in &lp {
                for (a, b) in pairs(l) {
                    if !ends.contains_key(&key(a, b)) {
                        let id = self.new_id();
                        let g = self.vertices[&a].group;
                        self.edges.insert(id, crate::model::Edge { a, b, group: g, ..Default::default() });
                        ends.insert(key(a, b), id);
                    }
                }
            }
            let mut it = lp.into_iter();
            let outer = it.next().unwrap();
            let face = Face { outer, holes: it.collect(), material: from.material.clone(), group, tex: from.tex.clone(), ..Default::default() };
            let id = self.new_id();
            self.faces.insert(id, face);
            made.push(id);
        }
        Ok(made)
    }

    fn edge_ends(&self) -> HashMap<(Id, Id), Id> {
        let mut ends = HashMap::new();
        for (&id, e) in &self.edges {
            ends.entry(key(e.a, e.b)).or_insert(id);
        }
        ends
    }

    fn new_point(&mut self, p: DVec3, group: Option<Id>) -> Id {
        let id = self.new_id();
        self.vertices.insert(id, Vertex { p, group });
        id
    }

    /// Thicken the faces (or a group's faces) into a closed solid. `distance` goes along the faces' side (the side the
    /// first face of each connected piece faces; negative: the other way); `both_sides`: `|distance|` in all, half each
    /// side of the surface. The far layer keeps the surface's thickness all over (points move along the joined normal,
    /// stretched by 1/cos), and a wall closes every border.
    pub fn thicken(&mut self, faces: &[Id], group: Option<Id>, distance: f64, both_sides: bool) -> Result<Thickened> {
        if !distance.is_finite() || distance == 0.0 || distance.abs() > 1e4 {
            bail!("thicken by a distance other than 0 and under 10 km (got {distance})");
        }
        let targets = self.thicken_targets(faces, group)?;
        let p = self.thicken_prep(targets)?;
        // the layers' offsets from the surface: (low, high)
        let (lo, hi) = if both_sides {
            (-distance.abs() / 2.0, distance.abs() / 2.0)
        } else if distance > 0.0 {
            (0.0, distance)
        } else {
            (distance, 0.0)
        };
        self.thicken_check_distance(&p, (lo, hi))?;
        self.keep_closed(|m| {
            let mut ends = m.edge_ends();
            let mut low: HashMap<Id, Id> = HashMap::new();
            let mut high: HashMap<Id, Id> = HashMap::new();
            for (i, (&v, _)) in p.off.iter().enumerate() {
                if i % 1024 == 0 {
                    m.check_deadline()?;
                }
                let g = m.vertices[&v].group;
                let l = if lo == 0.0 { v } else { m.new_point(p.at(m, v, lo), g) };
                let h = if hi == 0.0 { v } else { m.new_point(p.at(m, v, hi), g) };
                low.insert(v, l);
                high.insert(v, h);
            }
            let map = |loops: Vec<Vec<Id>>, to: &HashMap<Id, Id>| -> Vec<Vec<Id>> { loops.into_iter().map(|l| l.into_iter().map(|v| to[&v]).collect()).collect() };
            let mut far = vec![];
            let mut walls = vec![];
            let srcs: HashMap<Id, Face> = p.faces.iter().map(|&f| (f, m.faces[&f].clone())).collect();
            for (i, &f) in p.faces.clone().iter().enumerate() {
                if i % 256 == 0 {
                    m.check_deadline()?;
                }
                let src = srcs[&f].clone();
                let up = p.loops(m, f);
                let down: Vec<Vec<Id>> = up.iter().map(|l| l.iter().rev().copied().collect()).collect();
                if both_sides {
                    m.faces.remove(&f);
                    far.extend(m.emit_thick(&mut ends, map(up, &high), &src, p.group)?);
                    m.emit_thick(&mut ends, map(down, &low), &src, p.group)?;
                } else if lo == 0.0 {
                    // the surface itself becomes the near side, facing the other way
                    let face = m.faces.get_mut(&f).unwrap();
                    face.outer = down[0].clone();
                    face.holes = down[1..].to_vec();
                    face.uv = None;
                    face.uv2 = None;
                    face.vcol = None;
                    far.extend(m.emit_thick(&mut ends, map(up, &high), &src, p.group)?);
                } else {
                    // the surface stays as the near side, facing out
                    if p.sign[&f] < 0.0 {
                        let face = m.faces.get_mut(&f).unwrap();
                        face.outer = up[0].clone();
                        face.holes = up[1..].to_vec();
                        face.uv = None;
                        face.uv2 = None;
                        face.vcol = None;
                    }
                    far.extend(m.emit_thick(&mut ends, map(down, &low), &src, p.group)?);
                }
            }
            for (i, &(a, b, f)) in p.border.iter().enumerate() {
                if i % 256 == 0 {
                    m.check_deadline()?;
                }
                let src = srcs[&f].clone();
                walls.extend(m.emit_thick(&mut ends, vec![vec![low[&a], low[&b], high[&b], high[&a]]], &src, p.group)?);
            }
            if both_sides {
                m.drop_unused(&p, &ends);
            }
            Ok(Thickened { faces: far, walls })
        })
    }

    /// Remove the edges and points of faces taken away that nothing uses any more.
    fn drop_unused(&mut self, p: &Prep, _ends: &HashMap<(Id, Id), Id>) {
        let mut used_edges: HashSet<(Id, Id)> = HashSet::new();
        let mut used_pts: HashSet<Id> = HashSet::new();
        for f in self.faces.values() {
            for l in f.loops() {
                for (a, b) in pairs(l) {
                    used_edges.insert(key(a, b));
                    used_pts.insert(a);
                }
            }
        }
        let old: BTreeSet<Id> = p.off.keys().copied().collect();
        let dead: Vec<Id> = self.edges.iter().filter(|(_, e)| old.contains(&e.a) && old.contains(&e.b) && !used_edges.contains(&key(e.a, e.b))).map(|(&id, _)| id).collect();
        for id in dead {
            self.edges.remove(&id);
        }
        let edge_pts: HashSet<Id> = self.edges.values().flat_map(|e| [e.a, e.b]).collect();
        for v in old {
            if !used_pts.contains(&v) && !edge_pts.contains(&v) {
                self.vertices.remove(&v);
            }
        }
    }

    /// Joint Push/Pull: the faces move `distance` (+ along the side they face, - the other way) along joined normals,
    /// so the seams between them stay joined; new faces stand only along the selection's outer border, joining it to
    /// what stays. Returns the moved faces and the new border faces.
    pub fn joint_push_pull(&mut self, faces: &[Id], distance: f64) -> Result<Thickened> {
        if !distance.is_finite() || distance == 0.0 || distance.abs() > 1e4 {
            bail!("push or pull by a distance other than 0 and under 10 km (got {distance})");
        }
        let targets = self.thicken_targets(faces, None)?;
        let p = self.thicken_prep(targets)?;
        self.thicken_check_distance(&p, (distance, 0.0))?;
        // which faces use each point: a point also used by a face that stays can't just move
        let mut stays: HashSet<Id> = HashSet::new();
        let chosen: HashSet<Id> = p.faces.iter().copied().collect();
        for (&id, f) in &self.faces {
            if !chosen.contains(&id) {
                stays.extend(f.loops().flatten().copied().filter(|v| p.off.contains_key(v)));
            }
        }
        self.keep_closed(|m| {
            let mut ends = m.edge_ends();
            // points that duplicate (the border and those shared): the moved faces use the copies
            let mut to: HashMap<Id, Id> = HashMap::new();
            for (i, (&v, _)) in p.off.iter().enumerate() {
                if i % 1024 == 0 {
                    m.check_deadline()?;
                }
                let at = p.at(m, v, distance);
                if p.border_pts.contains(&v) || stays.contains(&v) {
                    let g = m.vertices[&v].group;
                    to.insert(v, m.new_point(at, g));
                } else {
                    m.vertices.get_mut(&v).unwrap().p = at;
                    to.insert(v, v);
                }
            }
            // edges used only by the moved faces follow their points
            let mut used_outside: HashSet<(Id, Id)> = HashSet::new();
            for (&id, f) in &m.faces {
                if !chosen.contains(&id) {
                    for l in f.loops() {
                        used_outside.extend(pairs(l).map(|(a, b)| key(a, b)));
                    }
                }
            }
            let border_keys: HashSet<(Id, Id)> = p.border.iter().map(|&(a, b, _)| key(a, b)).collect();
            let mut moved_edges = vec![];
            for (&id, e) in &m.edges {
                if to.contains_key(&e.a) && to.contains_key(&e.b) && !border_keys.contains(&key(e.a, e.b)) && !used_outside.contains(&key(e.a, e.b)) && (to[&e.a] != e.a || to[&e.b] != e.b) {
                    moved_edges.push(id);
                }
            }
            for id in moved_edges {
                let e = m.edges.get_mut(&id).unwrap();
                ends.remove(&key(e.a, e.b));
                e.a = to[&e.a];
                e.b = to[&e.b];
                ends.insert(key(e.a, e.b), id);
            }
            // the moved faces
            let mut moved = vec![];
            let mut walls = vec![];
            let ids = p.faces.clone();
            let mut done: Vec<(Id, Vec<Vec<Id>>)> = vec![];
            for (i, &f) in ids.iter().enumerate() {
                if i % 256 == 0 {
                    m.check_deadline()?;
                }
                let loops: Vec<Vec<Id>> = p.loops(m, f).into_iter().map(|l| l.into_iter().map(|v| to[&v]).collect()).collect();
                done.push((f, loops));
            }
            let srcs: HashMap<Id, Face> = ids.iter().map(|&f| (f, m.faces[&f].clone())).collect();
            for (f, loops) in done {
                let src = &srcs[&f];
                // flat enough: the face is rewired in place; bent (a curved shell's quad): split
                let pts: Vec<DVec3> = m.pts(&loops[0]);
                let n = crate::geom::newell(&pts);
                let flat = n != DVec3::ZERO && loops.iter().all(|l| m.pts(l).iter().all(|q| (*q - pts[0]).dot(n).abs() <= FLAT));
                if flat {
                    for l in &loops {
                        for (a, b) in pairs(l) {
                            if !ends.contains_key(&key(a, b)) {
                                let id = m.new_id();
                                let g = m.vertices[&a].group;
                                m.edges.insert(id, crate::model::Edge { a, b, group: g, ..Default::default() });
                                ends.insert(key(a, b), id);
                            }
                        }
                    }
                    let face = m.faces.get_mut(&f).unwrap();
                    face.outer = loops[0].clone();
                    face.holes = loops[1..].to_vec();
                    face.uv = None;
                    face.uv2 = None;
                    face.vcol = None;
                    moved.push(f);
                } else {
                    m.faces.remove(&f);
                    moved.extend(m.emit_thick(&mut ends, loops, src, p.group)?);
                }
            }
            for (i, &(a, b, f)) in p.border.iter().enumerate() {
                if i % 256 == 0 {
                    m.check_deadline()?;
                }
                let src = srcs[&f].clone();
                walls.extend(m.emit_thick(&mut ends, vec![vec![a, b, to[&b], to[&a]]], &src, p.group)?);
            }
            // edges between old points that nothing uses now (the seams the moved faces left)
            let mut used: HashSet<(Id, Id)> = HashSet::new();
            for f in m.faces.values() {
                for l in f.loops() {
                    used.extend(pairs(l).map(|(a, b)| key(a, b)));
                }
            }
            let stale: Vec<Id> = m.edges.iter().filter(|(_, e)| p.off.contains_key(&e.a) && p.off.contains_key(&e.b) && !used.contains(&key(e.a, e.b))).map(|(&id, _)| id).collect();
            for id in stale {
                m.edges.remove(&id);
            }
            Ok(Thickened { faces: moved, walls })
        })
    }
}
