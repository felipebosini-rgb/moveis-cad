//! Shape tools: circle / regular polygon, arc, offset, follow-me.

use crate::geom;
use crate::model::{below_min_size, Face, Id, Model, MIN_SIZE};
use anyhow::{bail, Result};
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;

/// A ring's defaults: pieces around the ring, pieces around the tube, and a whole turn (degrees).
pub const TORUS_SEGMENTS: usize = 32;
pub const TORUS_TUBE_SEGMENTS: usize = 16;
pub const TORUS_FULL_SWEEP: f64 = 360.0;
/// The least sweep (degrees) of a partial ring: a smaller one would put every piece on the same spot.
pub const TORUS_MIN_SWEEP: f64 = 0.01;
/// The most pieces around the ring and around the tube (the faces a ring makes are their product).
pub const TORUS_MAX_SEGMENTS: usize = 256;
pub const TORUS_MAX_TUBE_SEGMENTS: usize = 128;
const TORUS_MIN_SEGMENTS: usize = 3;

impl Model {
    /// A circle (or regular polygon with `segments` sides) as a face.
    pub fn circle(&mut self, center: DVec3, normal: DVec3, radius: f64, segments: usize) -> Result<Id> {
        if radius <= 0.0 {
            bail!("radius must be positive");
        }
        if radius < MIN_SIZE {
            bail!("too small: below 0.01 mm");
        }
        let n = normal.normalize_or_zero();
        if n == DVec3::ZERO {
            bail!("normal is zero");
        }
        let (u, v) = geom::basis(n);
        let k = segments.clamp(3, 360);
        let pts: Vec<DVec3> = (0..k)
            .map(|i| {
                let a = TAU * i as f64 / k as f64;
                center + (u * a.cos() + v * a.sin()) * radius
            })
            .collect();
        self.add_polygon(&pts)
    }

    /// A ring: a tube of radius `minor` bent round a circle of radius `major` about `normal` through `center`, as a
    /// closed solid in a new group (smooth-shaded, and a good cage for SubD). A `sweep` under a whole turn (degrees)
    /// is a partial ring from the circle's first direction, shut with a flat cap at each end. Returns the group and
    /// how many faces it has.
    #[allow(clippy::too_many_arguments)]
    pub fn torus(&mut self, center: DVec3, normal: DVec3, major: f64, minor: f64, around: usize, tube: usize, sweep: f64) -> Result<(Id, usize)> {
        if !(major.is_finite() && minor.is_finite() && sweep.is_finite()) || major <= 0.0 || minor <= 0.0 {
            bail!("the radii must be positive");
        }
        if below_min_size(major) || below_min_size(minor) {
            bail!("too small: below 0.01 mm");
        }
        if minor >= major {
            bail!("the tube radius must be smaller than the ring radius");
        }
        if !(TORUS_MIN_SWEEP..=TORUS_FULL_SWEEP).contains(&sweep) {
            bail!("the sweep is {TORUS_MIN_SWEEP} to {TORUS_FULL_SWEEP} degrees");
        }
        if !(TORUS_MIN_SEGMENTS..=TORUS_MAX_SEGMENTS).contains(&around) || !(TORUS_MIN_SEGMENTS..=TORUS_MAX_TUBE_SEGMENTS).contains(&tube) {
            bail!("segments are {TORUS_MIN_SEGMENTS} to {TORUS_MAX_SEGMENTS} around the ring and {TORUS_MIN_SEGMENTS} to {TORUS_MAX_TUBE_SEGMENTS} around the tube");
        }
        let n = normal.normalize_or_zero();
        if n == DVec3::ZERO || !crate::model::sane3(center) || !crate::model::sane(major + minor + center.abs().max_element()) {
            bail!("the ring would be outside the model's range");
        }
        let full = sweep >= TORUS_FULL_SWEEP;
        let rings = if full { around } else { around + 1 };
        self.check_room(rings * tube + around * tube + 2 * tube)?;
        let (u, v) = geom::basis(n);
        let (gid, count) = self.in_new_group("Torus", |m| {
            let grp = m.active_group;
            let mut look = crate::model::Lookup::default();
            let mut ids: Vec<Vec<Id>> = Vec::with_capacity(rings);
            for i in 0..rings {
                crate::deadline::poll();
                m.check_deadline()?;
                let theta = sweep.to_radians() * i as f64 / around as f64;
                let out = u * theta.cos() + v * theta.sin();
                let row = (0..tube)
                    .map(|j| {
                        let phi = TAU * j as f64 / tube as f64;
                        m.vertex_with(center + out * (major + minor * phi.cos()) + n * (minor * phi.sin()), grp, &mut look)
                    })
                    .collect::<Result<Vec<Id>>>()?;
                ids.push(row);
            }
            let mut loops: Vec<Vec<Id>> = Vec::with_capacity(around * tube + 2);
            for i in 0..around {
                let next = &ids[(i + 1) % rings];
                for j in 0..tube {
                    let k = (j + 1) % tube;
                    loops.extend(crate::loft::flat_loops(m, vec![ids[i][j], next[j], next[k], ids[i][k]]));
                }
            }
            if !full {
                // the first end faces backwards along the sweep, the last forwards
                loops.push(ids[0].clone());
                loops.push(ids[rings - 1].iter().rev().copied().collect());
            }
            let mut faces: Vec<Id> = Vec::with_capacity(loops.len());
            for l in loops {
                crate::deadline::poll();
                m.check_deadline()?;
                faces.push(m.insert_face_with(Face { outer: l, group: grp, ..Default::default() }, &mut look));
            }
            m.soften_smooth(&faces);
            Ok(faces.len())
        })?;
        Ok((gid, count))
    }

    /// Points of an arc from `start` to `end` bowing out by `bulge` (the
    /// sagitta; negative bows the other way) in the plane with `normal`.
    pub fn arc_points(start: DVec3, end: DVec3, bulge: f64, normal: DVec3, segments: usize) -> Result<Vec<DVec3>> {
        let chord = end - start;
        let l = chord.length();
        if l < 1e-9 {
            bail!("arc ends are the same point");
        }
        if below_min_size(l) {
            bail!("too small: below 0.01 mm");
        }
        let n = normal.normalize();
        let side = n.cross(chord / l);
        if side.length() < 1e-9 {
            bail!("arc normal is along the chord");
        }
        if bulge.abs() < 1e-9 {
            return Ok(vec![start, end]);
        }
        let s = bulge.abs();
        let r = (l * l / 4.0 + s * s) / (2.0 * s);
        let dir = side * bulge.signum();
        let mid = (start + end) * 0.5;
        let center = mid + dir * (s - r);
        let (a, b) = ((start - center).normalize(), (end - center).normalize());
        let axis = a.cross(dir).normalize_or_zero();
        let axis = if axis == DVec3::ZERO { n } else { axis };
        // sweep from a to b passing through the apex
        let mut sweep = a.angle_between(b);
        if s > r {
            sweep = TAU - sweep;
        }
        let k = segments.clamp(2, 360);
        let q_of = |t: f64| glam::DQuat::from_axis_angle(axis, sweep * t);
        let mut pts: Vec<DVec3> = (0..=k).map(|i| center + q_of(i as f64 / k as f64) * (start - center)).collect();
        // the chosen axis might sweep the wrong way: check we reach `end`
        if pts.last().unwrap().distance(end) > 1e-6 {
            pts = (0..=k)
                .map(|i| center + glam::DQuat::from_axis_angle(-axis, sweep * i as f64 / k as f64) * (start - center))
                .collect();
        }
        *pts.last_mut().unwrap() = end;
        pts[0] = start;
        Ok(pts)
    }

    /// Offset a face's outline: positive = inward (a new face inside it, like
    /// a window frame), negative = outward (a ring around it, like a curb).
    pub fn offset(&mut self, fid: Id, d: f64) -> Result<Id> {
        if !crate::model::sane(d) {
            bail!("the offset distance must be a normal number, not {d}");
        }
        if d.abs() < MIN_SIZE {
            bail!("too small: below 0.01 mm");
        }
        let f = self.face(fid)?.clone();
        let pts = self.pts(&f.outer);
        let n = geom::newell(&pts);
        let (u, v) = geom::basis(n);
        let depth = pts[0].dot(n);
        let p2 = geom::to2d(&pts, u, v);
        let k = p2.len();
        let left = |e: DVec2| DVec2::new(-e.y, e.x).normalize();
        let moved: Vec<DVec3> = (0..k)
            .map(|i| {
                let (a, b, c) = (p2[(i + k - 1) % k], p2[i], p2[(i + 1) % k]);
                let (n1, n2) = (left(b - a), left(c - b));
                let m = (n1 + n2) * (d / (1.0 + n1.dot(n2)).max(0.2));
                let q = b + m;
                u * q.x + v * q.y + n * depth
            })
            .collect();
        if d > 0.0 {
            // the inner shape is part of the face's own group, wherever the offset was started from
            let was = std::mem::replace(&mut self.active_group, f.group);
            let r = self.add_polygon(&moved);
            self.active_group = was;
            return r;
        }
        let mut look = crate::model::Lookup::default();
        let outer: Vec<Id> = moved.iter().map(|p| self.vertex_with(*p, f.group, &mut look)).collect::<Result<_>>()?;
        let mut hole = f.outer.clone();
        hole.reverse();
        Ok(self.insert_face_with(Face { outer, holes: vec![hole], material: f.material.clone(), group: f.group, ..Default::default() }, &mut look))
    }

    /// Sweep a profile face along a path (cornice along a roof edge, a handrail,
    /// a curb). `closed` paths connect back to the start. Returns the new faces.
    /// Move a profile face to the start of a path (its end nearer the profile; a closed path's corner nearest it),
    /// turned square to the path there, centred on it. Follow Me's "the profile needn't touch the path".
    pub fn align_profile(&mut self, fid: Id, path: &[DVec3], closed: bool) -> Result<()> {
        if path.len() < 2 {
            bail!("the path needs at least two points");
        }
        let prof = self.pts(&self.face(fid)?.outer.clone());
        let (pn, pc) = (geom::newell(&prof), geom::centroid(&prof));
        let (start, next) = if closed {
            let i = (0..path.len()).min_by(|&i, &j| path[i].distance(pc).total_cmp(&path[j].distance(pc))).unwrap();
            (path[i], path[(i + 1) % path.len()])
        } else if path.last().unwrap().distance(pc) < path[0].distance(pc) {
            (path[path.len() - 1], path[path.len() - 2])
        } else {
            (path[0], path[1])
        };
        let dir = (next - start).normalize_or_zero();
        if dir == DVec3::ZERO || pn == DVec3::ZERO {
            bail!("the path or the profile has no direction");
        }
        // turn the profile's normal onto the path's direction (either way round: the side it already faces), then put
        // its centre on the path's start
        let to = if pn.dot(dir) < 0.0 { -dir } else { dir };
        let q = glam::DQuat::from_rotation_arc(pn, to);
        let t = glam::DMat4::from_translation(start) * glam::DMat4::from_quat(q) * glam::DMat4::from_translation(-pc);
        self.transform(&[fid], t)?;
        Ok(())
    }

    pub fn follow_me(&mut self, fid: Id, path: &[DVec3], closed: bool) -> Result<Vec<Id>> {
        // PATCH Axiordos (ver VENDORED.md): caminho com NaN ou infinito não pode chegar à conta
        if !path.iter().all(|p| crate::model::sane3(*p)) {
            bail!("the path has a number that isn't finite");
        }
        let f = self.face(fid)?.clone();
        let mut w: Vec<DVec3> = path.to_vec();
        w.dedup_by(|a, b| a.distance(*b) < 1e-9);
        if closed && w.len() > 2 && w.first().unwrap().distance(*w.last().unwrap()) < 1e-9 {
            w.pop();
        }
        if w.len() < 2 {
            bail!("the path needs at least two points");
        }
        let prof = self.pts(&f.outer);
        // what the sweep will make is known before any of it is built: a ring of profile points at every path corner, the
        // faces between rings and the edges around them (about four new things per profile point per corner). Refused
        // here when that is over the limits, so a long profile along a long path costs nothing.
        self.check_room(w.len().saturating_mul(prof.len()).saturating_mul(4))?;
        let pn = geom::newell(&prof);
        let pc = geom::centroid(&prof);
        if closed {
            // start at the path corner nearest the profile, heading the way it faces
            let i0 = (0..w.len()).min_by(|&i, &j| w[i].distance(pc).total_cmp(&w[j].distance(pc))).unwrap();
            w.rotate_left(i0);
            let fwd = (w[1] - w[0]).normalize();
            let back = (w[w.len() - 1] - w[0]).normalize();
            if back.dot(pn).abs() > fwd.dot(pn).abs() {
                w[1..].reverse();
            }
        } else if w.last().unwrap().distance(pc) < w[0].distance(pc) {
            w.reverse();
        }
        let m = w.len();
        let seg = |i: usize| (w[(i + 1) % m] - w[i]).normalize();
        let nseg = if closed { m } else { m - 1 };
        let miter = |k: usize| -> DVec3 {
            // plane normal at path point k
            if closed {
                (seg((k + m - 1) % m) + seg(k % m)).normalize()
            } else if k == 0 {
                seg(0)
            } else if k == m - 1 {
                seg(m - 2)
            } else {
                (seg(k - 1) + seg(k)).normalize()
            }
        };
        let project = |pts: &[DVec3], dir: DVec3, origin: DVec3, plane_n: DVec3| -> Vec<DVec3> {
            pts.iter()
                .map(|p| {
                    let t = (origin - *p).dot(plane_n) / dir.dot(plane_n);
                    *p + dir * t
                })
                .collect()
        };
        // rings of profile points at every path corner
        let mut rings: Vec<Vec<DVec3>> = Vec::new();
        let first = if closed { project(&prof, seg(0), w[0], miter(0)) } else { prof.clone() };
        rings.push(first);
        for k in 0..nseg {
            crate::deadline::poll();
            self.check_deadline()?;
            let next = (k + 1) % m;
            let ring = project(rings.last().unwrap(), seg(k), w[next], if closed && next == 0 { miter(0) } else { miter(next) });
            rings.push(ring);
        }
        if closed {
            rings.pop(); // the last ring is the first
        }
        let sign = pn.dot(seg(0));
        let g = f.group;
        let mut look = crate::model::Lookup::default();
        let ids: Vec<Vec<Id>> = rings.iter().map(|r| r.iter().map(|p| self.vertex_with(*p, g, &mut look)).collect::<Result<Vec<Id>>>()).collect::<Result<_>>()?;
        let mut out = Vec::new();
        let nr = ids.len();
        let steps = if closed { nr } else { nr - 1 };
        let np = prof.len();
        for k in 0..steps {
            crate::deadline::poll();
            self.check_deadline()?;
            let (r0, r1) = (&ids[k], &ids[(k + 1) % nr]);
            for i in 0..np {
                let j = (i + 1) % np;
                let quad = if sign > 0.0 { vec![r0[i], r0[j], r1[j], r1[i]] } else { vec![r0[i], r1[i], r1[j], r0[j]] };
                out.push(self.insert_face_with(Face { outer: quad, material: f.material.clone(), group: g, ..Default::default() }, &mut look));
            }
        }
        if closed {
            self.faces.remove(&fid);
        } else {
            let mut end = Face { outer: ids[nr - 1].clone(), material: f.material.clone(), group: g, ..Default::default() };
            if sign < 0.0 {
                end.reverse();
            }
            out.push(self.insert_face_with(end, &mut look));
            let start = self.faces.get_mut(&fid).unwrap();
            if sign > 0.0 {
                start.reverse();
            }
        }
        self.soften_smooth(&out);
        Ok(out)
    }

    /// Edges between nearly parallel neighbouring faces (a cylinder's sides)
    /// become soft, so curved shapes read as smooth.
    pub fn soften_smooth(&mut self, faces: &[Id]) {
        use std::collections::{HashMap, HashSet};
        let key = |a: Id, b: Id| (a.min(b), a.max(b));
        // only the edges of the given faces can change: one pass over the model, not one per edge
        let mut wanted: HashSet<(Id, Id)> = HashSet::new();
        for f in faces.iter().filter_map(|f| self.faces.get(f)) {
            for l in f.loops() {
                for i in 0..l.len() {
                    wanted.insert(key(l[i], l[(i + 1) % l.len()]));
                }
            }
        }
        let mut users: HashMap<(Id, Id), Vec<Id>> = HashMap::new();
        for (&id, f) in &self.faces {
            for l in f.loops() {
                for i in 0..l.len() {
                    let k = key(l[i], l[(i + 1) % l.len()]);
                    if wanted.contains(&k) {
                        let v = users.entry(k).or_default();
                        if !v.contains(&id) {
                            v.push(id);
                        }
                    }
                }
            }
        }
        let edges: Vec<(Id, Id, Id)> = self.edges.iter().filter(|(_, e)| wanted.contains(&key(e.a, e.b))).map(|(&k, e)| (k, e.a, e.b)).collect();
        for (k, a, b) in edges {
            let Some(fs) = users.get(&key(a, b)) else { continue };
            if fs.len() == 2 {
                let (n1, n2) = (self.normal(fs[0]), self.normal(fs[1]));
                if n1.dot(n2) > 0.0f64.max((35.0f64).to_radians().cos()) && n1.dot(n2) < 1.0 - 1e-9 {
                    self.edges.get_mut(&k).unwrap().soft = true;
                }
            }
        }
    }

    /// Ordered points along a chain of edges.
    pub fn edge_path(&self, edges: &[Id]) -> Result<(Vec<DVec3>, bool)> {
        let mut segs: Vec<(Id, Id)> = Vec::new();
        for e in edges {
            let Some(ed) = self.edges.get(e) else { bail!("{e} is not an edge") };
            segs.push((ed.a, ed.b));
        }
        if segs.is_empty() {
            bail!("no path edges");
        }
        let mut chain = vec![segs[0].0, segs[0].1];
        segs.remove(0);
        while !segs.is_empty() {
            let last = *chain.last().unwrap();
            let first = chain[0];
            if let Some(i) = segs.iter().position(|(a, b)| *a == last || *b == last) {
                let (a, b) = segs.remove(i);
                chain.push(if a == last { b } else { a });
            } else if let Some(i) = segs.iter().position(|(a, b)| *a == first || *b == first) {
                let (a, b) = segs.remove(i);
                chain.insert(0, if a == first { b } else { a });
            } else {
                bail!("path edges aren't connected");
            }
        }
        let closed = chain.len() > 2 && chain.first() == chain.last();
        if closed {
            chain.pop();
        }
        Ok((self.pts(&chain), closed))
    }
}
