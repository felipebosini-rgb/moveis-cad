//! Loft (#27): a surface through two or more profiles, optionally guided by rails. The replacement for Curviloft.
//!
//! The profiles are lines or loops of points (a circle, a hull section, a duct end). They are made to match (the same
//! number of points, the same start and the same direction), and rings of points are made between them: straight
//! lines for two profiles, a smooth curve through all of them for three or more (`smooth`). A rail is a curve the
//! shape has to follow between the profiles: the profile point nearest to it runs along it, and the
//! rings are pulled with it, most at the profile points nearest to it. Closed profiles make a tube (`caps` close it
//! into a solid); open ones make a sheet.
//!
//! The result is a group that remembers its inputs (a `recipe::Part::Loft`), so `loft` with a `group` changes any of
//! them and rebuilds it in place (the same group, tag and place in the Outliner), the way stairs and roofs do.
//!
//! Limits (an agent, a plugin or a file may ask for anything): at most `MAX_PROFILES` profiles of at most
//! `MAX_PROFILE_POINTS` points, `MAX_RAILS` rails of at most `MAX_RAIL_POINTS`, `MAX_SEGMENTS` steps between two
//! profiles and `MAX_FACES` faces in all. Every loop looks at the clock.

use crate::model::{Id, Model};
use anyhow::{anyhow, bail, Result};
use glam::{DMat4, DVec3};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

pub const MAX_PROFILES: usize = 32;
pub const MAX_PROFILE_POINTS: usize = 500;
pub const MAX_RAILS: usize = 8;
pub const MAX_RAIL_POINTS: usize = 2000;
pub const MAX_SEGMENTS: usize = 64;
/// Most quads one loft makes (a quad may become two triangles).
pub const MAX_FACES: usize = 60_000;
/// The longest a remembered source (what a profile was picked as) may be written.
const MAX_SOURCE_BYTES: usize = 100_000;

fn d_segments() -> usize {
    8
}
fn yes() -> bool {
    true
}

/// One profile as remembered: its points where it was when the loft was made, whether it is a closed loop, and where
/// a closed one should start (an index into `points`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub points: Vec<[f64; 3]>,
    #[serde(default)]
    pub closed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<usize>,
}

/// Everything a loft was made from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoftSpec {
    pub profiles: Vec<Profile>,
    #[serde(default)]
    pub rails: Vec<Vec<[f64; 3]>>,
    /// steps between two neighbouring profiles
    #[serde(default = "d_segments")]
    pub segments: usize,
    #[serde(default = "yes")]
    pub smooth: bool,
    #[serde(default = "yes")]
    pub caps: bool,
    /// Some(true): every profile is a closed loop; Some(false): none is; None: each as it was picked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed: Option<bool>,
    /// What each profile was picked as (a group, face, curve or edges), to read again with `refresh`; null for points.
    #[serde(default)]
    pub sources: Vec<Value>,
    #[serde(default)]
    pub rail_sources: Vec<Value>,
}

impl LoftSpec {
    /// Sizes and numbers in range: all `Part::check` asks (a recipe can come from a file). The reasons a loft can't be
    /// built from them are given by `grid`.
    pub fn check(&self) -> Result<()> {
        let ok = |p: &[f64; 3]| p.iter().all(|&x| crate::model::sane(x));
        if self.profiles.len() > MAX_PROFILES || self.rails.len() > MAX_RAILS || self.segments > MAX_SEGMENTS {
            bail!("too many profiles, rails or segments");
        }
        if !self.profiles.iter().all(|p| p.points.len() <= MAX_PROFILE_POINTS && p.points.iter().all(ok)) {
            bail!("a profile is too long or out of range");
        }
        if !self.rails.iter().all(|r| r.len() <= MAX_RAIL_POINTS && r.iter().all(ok)) {
            bail!("a rail is too long or out of range");
        }
        let small = |v: &Vec<Value>| v.len() <= MAX_PROFILES && v.iter().all(|s| s.to_string().len() <= MAX_SOURCE_BYTES);
        if !small(&self.sources) || !small(&self.rail_sources) {
            bail!("the remembered sources are too long");
        }
        Ok(())
    }
}

// ----- the shape, as numbers only -------------------------------------------------------------------------------

/// The rings of the surface: `rows[r][i]`.
pub struct Grid {
    pub rows: Vec<Vec<DVec3>>,
    pub closed: bool,
    pub notes: Vec<String>,
}

/// Points of a profile with repeats taken out; a closing last point (equal to the first) dropped.
fn clean(p: &Profile, force: Option<bool>) -> Result<(Vec<DVec3>, bool)> {
    let mut v: Vec<DVec3> = Vec::with_capacity(p.points.len());
    for q in &p.points {
        let q = DVec3::from(*q);
        if v.last().is_none_or(|l| l.distance(q) > 1e-9) {
            v.push(q);
        }
    }
    if v.len() > 2 && v[0].distance(*v.last().unwrap()) <= 1e-9 {
        v.pop();
    }
    let closed = force.unwrap_or(p.closed);
    if v.len() < 2 {
        bail!("a profile needs at least two different points");
    }
    if closed && v.len() < 3 {
        bail!("a closed profile needs at least three points");
    }
    Ok((v, closed))
}

/// `n` points along `p` (n >= p.len()): the profile's own points stay, and the longest runs get the extra ones, so a
/// square lofted to a circle keeps its corners.
fn resample(p: &[DVec3], closed: bool, n: usize) -> Vec<DVec3> {
    let m = p.len();
    let segs = if closed { m } else { m - 1 };
    let len: Vec<f64> = (0..segs).map(|i| p[i].distance(p[(i + 1) % m])).collect();
    let mut c = vec![1usize; segs];
    for _ in 0..n.saturating_sub(m) {
        let best = (0..segs).max_by(|&a, &b| (len[a] / c[a] as f64).total_cmp(&(len[b] / c[b] as f64))).unwrap();
        c[best] += 1;
    }
    let mut out = Vec::with_capacity(n);
    for i in 0..segs {
        for j in 0..c[i] {
            out.push(p[i].lerp(p[(i + 1) % m], j as f64 / c[i] as f64));
        }
    }
    if !closed {
        out.push(p[m - 1]);
    }
    out
}

fn mean(p: &[DVec3]) -> DVec3 {
    p.iter().copied().sum::<DVec3>() / p.len().max(1) as f64
}

/// How far ring `b` (turned by `shift`) is from ring `a`, once both are brought to the same centre.
fn mismatch(a: &[DVec3], b: &[DVec3], shift: usize) -> f64 {
    let (ca, cb) = (mean(a), mean(b));
    let n = a.len();
    (0..n).map(|i| ((a[i] - ca) - (b[(i + shift) % n] - cb)).length_squared()).sum()
}

fn reversed(r: &[DVec3], closed: bool) -> Vec<DVec3> {
    let mut v = r.to_vec();
    if closed {
        v[1..].reverse(); // the start point stays first
    } else {
        v.reverse();
    }
    v
}

/// Turn `b` to match `a`: the direction (and, for a closed one, the start) that puts its points nearest to `a`'s.
/// With `fixed_start` the start stays where it was asked to be and only the direction is chosen.
fn align(a: &[DVec3], b: Vec<DVec3>, closed: bool, fixed_start: bool) -> Vec<DVec3> {
    let n = b.len();
    let back = reversed(&b, closed);
    let mut best: (f64, bool, usize) = (f64::INFINITY, false, 0);
    for (flip, ring) in [(false, &b), (true, &back)] {
        let shifts = if closed && !fixed_start { n } else { 1 };
        for s in 0..shifts {
            crate::deadline::poll();
            let c = mismatch(a, ring, s);
            if c < best.0 - 1e-12 {
                best = (c, flip, s);
            }
        }
    }
    let ring = if best.1 { back } else { b };
    if best.2 == 0 {
        ring
    } else {
        let mut r = ring;
        r.rotate_left(best.2);
        r
    }
}

struct Rail {
    pts: Vec<DVec3>,
    /// distance along the rail at each point
    cum: Vec<f64>,
}

impl Rail {
    fn new(pts: Vec<DVec3>) -> Rail {
        let mut cum = vec![0.0];
        for w in pts.windows(2) {
            cum.push(cum.last().unwrap() + w[0].distance(w[1]));
        }
        Rail { pts, cum }
    }
    fn total(&self) -> f64 {
        *self.cum.last().unwrap()
    }
    /// (distance from `p`, distance along the rail) of the nearest point of the rail.
    fn nearest(&self, p: DVec3) -> (f64, f64) {
        let mut best = (f64::INFINITY, 0.0);
        for i in 0..self.pts.len() - 1 {
            let (a, b) = (self.pts[i], self.pts[i + 1]);
            let ab = b - a;
            let l2 = ab.length_squared();
            let t = if l2 > 0.0 { ((p - a).dot(ab) / l2).clamp(0.0, 1.0) } else { 0.0 };
            let d = (a + ab * t).distance(p);
            if d < best.0 {
                best = (d, self.cum[i] + t * (self.cum[i + 1] - self.cum[i]));
            }
        }
        best
    }
    fn at(&self, s: f64) -> DVec3 {
        let s = s.clamp(0.0, self.total());
        let i = self.cum.partition_point(|&c| c <= s).clamp(1, self.pts.len() - 1);
        let (c0, c1) = (self.cum[i - 1], self.cum[i]);
        let t = if c1 > c0 { (s - c0) / (c1 - c0) } else { 0.0 };
        self.pts[i - 1].lerp(self.pts[i], t)
    }
}

/// Where a rail is pulling a ring: which of its points it is anchored to, and its distance along the rail at each profile.
struct Guide {
    rail: Rail,
    anchor: usize,
    s: Vec<f64>,
}

fn catmull(p0: DVec3, p1: DVec3, p2: DVec3, p3: DVec3, u: f64) -> DVec3 {
    let (u2, u3) = (u * u, u * u * u);
    0.5 * (2.0 * p1 + (p2 - p0) * u + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * u2 + (3.0 * p1 - p0 - 3.0 * p2 + p3) * u3)
}

/// The rings of a loft, from its settings. Everything in range is checked here, with what to change.
pub fn grid(spec: &LoftSpec) -> Result<Grid> {
    spec.check()?;
    if spec.profiles.len() < 2 {
        bail!("a loft needs at least two profiles (pick them in order)");
    }
    if spec.segments < 1 || spec.segments > MAX_SEGMENTS {
        bail!("segments is between 1 and {MAX_SEGMENTS}");
    }
    let mut notes = Vec::new();
    // clean, and all of one kind
    let mut cleaned: Vec<(Vec<DVec3>, bool)> = Vec::new();
    for (i, p) in spec.profiles.iter().enumerate() {
        let (mut pts, closed) = clean(p, spec.closed).map_err(|e| anyhow!("profile {}: {e}", i + 1))?;
        if closed {
            if let Some(s) = p.start {
                let s = s % pts.len();
                pts.rotate_left(s);
            }
        }
        cleaned.push((pts, closed));
    }
    let closed = cleaned[0].1;
    if let Some(i) = cleaned.iter().position(|c| c.1 != closed) {
        bail!("profile {} is {} but the first is {}: loft closed profiles with closed ones, open with open (or set closed)", i + 1, if closed { "open" } else { "closed" }, if closed { "closed" } else { "open" });
    }
    let n = cleaned.iter().map(|c| c.0.len()).max().unwrap();
    if n > MAX_PROFILE_POINTS {
        bail!("a profile has {n} points; the most is {MAX_PROFILE_POINTS}");
    }
    let k = cleaned.len();
    let rows_total = (k - 1) * spec.segments + 1;
    let cols = if closed { n } else { n - 1 };
    // a quad that isn't flat becomes two triangles, so the cap counts the worst case
    if rows_total.saturating_sub(1).saturating_mul(cols).saturating_mul(2) > MAX_FACES {
        bail!("that would make up to {} faces; the most a loft makes is {MAX_FACES} (use fewer segments or profile points)", (rows_total - 1) * cols * 2);
    }
    // the same number of points, the same direction and start
    let mut rings: Vec<Vec<DVec3>> = Vec::with_capacity(k);
    for (i, (pts, _)) in cleaned.iter().enumerate() {
        crate::deadline::poll();
        let ring = resample(pts, closed, n);
        let ring = if i == 0 { ring } else { align(&rings[i - 1], ring, closed, closed && spec.profiles[i].start.is_some()) };
        rings.push(ring);
    }
    if cleaned.iter().any(|c| c.0.len() != n) {
        notes.push(format!("profiles with fewer points were given more, to match ({n} points around)"));
    }

    // rails
    let mut guides: Vec<Guide> = Vec::new();
    for (ri, pts) in spec.rails.iter().enumerate() {
        let mut v: Vec<DVec3> = Vec::new();
        for q in pts {
            let q = DVec3::from(*q);
            if v.last().is_none_or(|l| l.distance(q) > 1e-9) {
                v.push(q);
            }
        }
        if v.len() < 2 {
            bail!("rail {} needs at least two different points", ri + 1);
        }
        let mut rail = Rail::new(v);
        let near = |rail: &Rail| -> Vec<(f64, usize, f64)> {
            rings
                .iter()
                .map(|ring| {
                    let mut b = (f64::INFINITY, 0usize, 0.0);
                    for (i, p) in ring.iter().enumerate() {
                        crate::deadline::poll();
                        let (d, s) = rail.nearest(*p);
                        if d < b.0 {
                            b = (d, i, s);
                        }
                    }
                    b
                })
                .collect()
        };
        let mut hits = near(&rail);
        let forward = |h: &[(f64, usize, f64)]| h.windows(2).all(|w| w[1].2 > w[0].2 + 1e-9);
        if !forward(&hits) {
            let r2 = Rail::new(rail.pts.iter().rev().copied().collect());
            let h2 = near(&r2);
            if forward(&h2) {
                rail = r2;
                hits = h2;
                notes.push(format!("rail {} ran the other way, so it was turned round", ri + 1));
            } else {
                bail!("rail {} doesn't pass the profiles in order (each profile should be nearer the rail's end than the one before it)", ri + 1);
            }
        }
        let best = hits.iter().enumerate().min_by(|a, b| a.1 .0.total_cmp(&b.1 .0)).unwrap().0;
        guides.push(Guide { anchor: hits[best].1, s: hits.iter().map(|h| h.2).collect(), rail });
    }
    // how much each rail pulls each point of the ring (all of it at the point it is anchored to)
    let weights: Vec<Vec<f64>> = (0..n)
        .map(|i| {
            let w: Vec<f64> = guides
                .iter()
                .map(|g| {
                    let d = if closed { let x = i.abs_diff(g.anchor); x.min(n - x) } else { i.abs_diff(g.anchor) };
                    if d == 0 { 1e12 } else { 1.0 / (d * d) as f64 }
                })
                .collect();
            let t: f64 = w.iter().sum();
            w.into_iter().map(|x| x / t).collect()
        })
        .collect();

    // the rings between the profiles
    let smooth = spec.smooth && k >= 3;
    let mut rows: Vec<Vec<DVec3>> = Vec::with_capacity(rows_total);
    for span in 0..k - 1 {
        let steps = if span == k - 2 { spec.segments + 1 } else { spec.segments };
        for j in 0..steps {
            crate::deadline::poll();
            let u = j as f64 / spec.segments as f64;
            // the rings without the rails: straight lines between the profiles, or a curve through three or more
            let base: Vec<DVec3> = (0..n)
                .map(|i| {
                    let (a, b) = (rings[span][i], rings[span + 1][i]);
                    if smooth {
                        let (p0, p3) = (rings[span.saturating_sub(1)][i], rings[(span + 2).min(k - 1)][i]);
                        catmull(p0, a, b, p3, u)
                    } else {
                        a.lerp(b, u)
                    }
                })
                .collect();
            // each rail carries the point it is anchored to along itself (less how far it misses the profiles, so the
            // profiles stay exactly where they were drawn), and the points near that one are pulled with it
            let pull: Vec<DVec3> = guides
                .iter()
                .map(|g| {
                    let (s0, s1) = (g.s[span], g.s[span + 1]);
                    let miss0 = g.rail.at(s0) - rings[span][g.anchor];
                    let miss1 = g.rail.at(s1) - rings[span + 1][g.anchor];
                    g.rail.at(s0 + (s1 - s0) * u) - base[g.anchor] - miss0.lerp(miss1, u)
                })
                .collect();
            let row: Vec<DVec3> = (0..n).map(|i| base[i] + pull.iter().zip(&weights[i]).map(|(p, w)| *p * *w).sum::<DVec3>()).collect();
            rows.push(row);
        }
    }
    if rows.iter().flatten().any(|p| !crate::model::sane3(*p)) {
        bail!("the loft would reach outside the model's range");
    }
    Ok(Grid { rows, closed, notes })
}

/// One quad as the faces it makes: itself when it is flat, else two triangles along the shorter diagonal.
pub(crate) fn flat_loops(m: &Model, q: Vec<Id>) -> Vec<Vec<Id>> {
    if q.len() == 4 && !flat(&m.pts(&q)) {
        let p = m.pts(&q);
        if p[0].distance(p[2]) <= p[1].distance(p[3]) {
            vec![vec![q[0], q[1], q[2]], vec![q[0], q[2], q[3]]]
        } else {
            vec![vec![q[0], q[1], q[3]], vec![q[1], q[2], q[3]]]
        }
    } else {
        vec![q]
    }
}

fn flat(p: &[DVec3]) -> bool {
    let n = crate::geom::newell(p);
    if n == DVec3::ZERO {
        return true;
    }
    let c = crate::geom::centroid(p);
    let size = p.iter().map(|q| q.distance(c)).fold(0.0, f64::max);
    p.iter().all(|q| (*q - c).dot(n).abs() <= 1e-6 * size.max(1e-9))
}

/// Signed volume (positive: faces counter-clockwise from outside) of the tube with its ends closed.
fn volume(g: &Grid) -> f64 {
    let t = |a: DVec3, b: DVec3, c: DVec3| a.dot(b.cross(c)) / 6.0;
    let n = g.rows[0].len();
    let mut v = 0.0;
    for w in g.rows.windows(2) {
        for i in 0..n {
            let j = (i + 1) % n;
            v += t(w[0][i], w[0][j], w[1][j]) + t(w[0][i], w[1][j], w[1][i]);
        }
    }
    for (ring, first) in [(&g.rows[0], true), (g.rows.last().unwrap(), false)] {
        let c = mean(ring);
        for i in 0..n {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            v += if first { t(c, b, a) } else { t(c, a, b) };
        }
    }
    v
}

fn dedupe(l: Vec<Id>) -> Vec<Id> {
    let mut o: Vec<Id> = Vec::with_capacity(l.len());
    for v in l {
        if o.last() != Some(&v) {
            o.push(v);
        }
    }
    while o.len() > 1 && o[0] == *o.last().unwrap() {
        o.pop();
    }
    o
}

impl Model {
    /// Make the loft in a new group. Returns the group and what to report.
    pub fn loft_make(&mut self, spec: &LoftSpec) -> Result<(Id, Value)> {
        let g = grid(spec)?;
        self.check_deadline()?;
        let (r, n) = (g.rows.len(), g.rows[0].len());
        let cols = if g.closed { n } else { n - 1 };
        self.check_room((r * n + (r - 1) * cols * 3).saturating_add(n * 2))?;
        let solid = g.closed && spec.caps;
        // outward: a tube is turned inside out when its faces would look in
        let flip = g.closed && volume(&g) < 0.0;
        let (gid, faces) = self.in_new_group("Loft", |m| {
            let grp = m.active_group;
            let mut look = crate::model::Lookup::default();
            let mut ids: Vec<Vec<Id>> = Vec::with_capacity(r);
            for row in &g.rows {
                crate::deadline::poll();
                m.check_deadline()?;
                ids.push(row.iter().map(|p| m.vertex_with(*p, grp, &mut look)).collect::<Result<Vec<Id>>>()?);
            }
            let mut loops: Vec<Vec<Id>> = Vec::new();
            for k in 0..r - 1 {
                crate::deadline::poll();
                m.check_deadline()?;
                for i in 0..cols {
                    let j = (i + 1) % n;
                    let q = dedupe(vec![ids[k][i], ids[k][j], ids[k + 1][j], ids[k + 1][i]]);
                    if q.len() < 3 {
                        continue;
                    }
                    loops.extend(flat_loops(m, q));
                }
            }
            if solid {
                for (ring, first) in [(&ids[0], true), (&ids[r - 1], false)] {
                    let ring = dedupe(ring.clone());
                    if ring.len() < 3 {
                        continue;
                    }
                    let outer: Vec<Id> = if first { ring.iter().rev().copied().collect() } else { ring };
                    if flat(&m.pts(&outer)) {
                        loops.push(outer);
                    } else {
                        let c = m.vertex_with(mean(&m.pts(&outer)), grp, &mut look)?;
                        for i in 0..outer.len() {
                            loops.push(vec![c, outer[i], outer[(i + 1) % outer.len()]]);
                        }
                    }
                }
            }
            let mut faces: Vec<Id> = Vec::with_capacity(loops.len());
            for mut l in loops {
                crate::deadline::poll();
                m.check_deadline()?;
                if flip {
                    l.reverse();
                }
                faces.push(m.insert_face_with(crate::model::Face { outer: l, group: grp, ..Default::default() }, &mut look));
            }
            if spec.smooth {
                m.soften_smooth(&faces);
            }
            Ok(faces)
        })?;
        let mut out = json!({"faces": faces.len(), "rings": r, "points_around": n, "closed": g.closed, "solid": solid});
        if !g.notes.is_empty() {
            out["notes"] = json!(g.notes);
        }
        if spec.caps && !g.closed {
            out["caps"] = json!("ignored: open profiles make a sheet, which has no ends to close");
        }
        let _ = gid;
        Ok((gid, out))
    }

    /// A profile or a rail picked in the model (or given as points): its points, whether it is a closed loop, and a
    /// start point if the pick named one.
    fn loft_pick(&self, v: &Value) -> Result<(Profile, Value)> {
        let by_id = |n: Id| -> Result<(Vec<DVec3>, bool)> {
            if self.groups.contains_key(&n) {
                let es: Vec<Id> = self.edges.iter().filter(|(_, e)| e.group == Some(n)).map(|(&k, _)| k).collect();
                if es.is_empty() {
                    bail!("group {n} has no edges");
                }
                return self.edge_path(&es).map_err(|e| anyhow!("group {n}: its edges are not one line or loop ({e})"));
            }
            if let Some(f) = self.faces.get(&n) {
                return Ok((self.pts(&f.outer), true));
            }
            let es: Vec<Id> = self.edges.iter().filter(|(&k, e)| e.curve == Some(n) || k == n).map(|(&k, _)| k).collect();
            if es.is_empty() {
                bail!("{n} is not a group, a face, a curve or an edge");
            }
            self.edge_path(&es).map_err(|e| anyhow!("{n}: {e}"))
        };
        let id_of = |x: &Value| x.as_u64().and_then(|n| Id::try_from(n).ok());
        let edges = |a: &[Value]| -> Result<(Vec<DVec3>, bool)> {
            let es: Vec<Id> = a.iter().map(|x| id_of(x).ok_or_else(|| anyhow!("edge ids are whole numbers"))).collect::<Result<_>>()?;
            self.edge_path(&es)
        };
        let points = |a: &[Value]| -> Result<(Vec<DVec3>, bool)> {
            let mut p: Vec<DVec3> = Vec::with_capacity(a.len());
            for x in a {
                let c = x.as_array().filter(|c| c.len() == 3).and_then(|c| Some([c[0].as_f64()?, c[1].as_f64()?, c[2].as_f64()?]));
                p.push(DVec3::from(c.ok_or_else(|| anyhow!("a point is [x, y, z]"))?));
            }
            let closed = p.len() > 2 && p[0].distance(*p.last().unwrap()) < 1e-9;
            Ok((p, closed))
        };
        let (pts, closed, start, source) = match v {
            Value::Number(_) => {
                let n = id_of(v).ok_or_else(|| anyhow!("ids are whole numbers"))?;
                let (p, c) = by_id(n)?;
                (p, c, None, v.clone())
            }
            Value::Array(a) if a.first().is_some_and(Value::is_number) => {
                let (p, c) = edges(a)?;
                (p, c, None, v.clone())
            }
            Value::Array(a) if !a.is_empty() => {
                let (p, c) = points(a)?;
                (p, c, None, Value::Null)
            }
            Value::Object(o) => {
                let (p, c, source) = if let Some(a) = o.get("points").and_then(Value::as_array) {
                    let (p, c) = points(a)?;
                    (p, c, Value::Null)
                } else if let Some(a) = o.get("edges").and_then(Value::as_array) {
                    let (p, c) = edges(a)?;
                    (p, c, json!({"edges": a}))
                } else if let Some(n) = ["group", "face", "curve", "edge", "id"].iter().find_map(|k| o.get(*k)).and_then(id_of) {
                    let (p, c) = by_id(n)?;
                    (p, c, json!(n))
                } else {
                    bail!("a profile is points, edge ids, or a group, face or curve (e.g. {{\"face\": 7}} or [[0,0,0],[1,0,0],..])");
                };
                let c = o.get("closed").and_then(Value::as_bool).unwrap_or(c);
                let start = match (o.get("start").and_then(Value::as_u64), o.get("start_at").and_then(Value::as_array)) {
                    (Some(s), _) => Some(s as usize),
                    (None, Some(a)) => {
                        let q = points(&[Value::Array(a.clone())]).map(|x| x.0[0])?;
                        p.iter().enumerate().min_by(|x, y| x.1.distance(q).total_cmp(&y.1.distance(q))).map(|x| x.0)
                    }
                    _ => None,
                };
                (p, c, start, source)
            }
            _ => bail!("a profile is points, edge ids, or a group, face or curve"),
        };
        if pts.len() > MAX_PROFILE_POINTS.max(MAX_RAIL_POINTS) {
            bail!("that has {} points; the most is {MAX_PROFILE_POINTS} for a profile and {MAX_RAIL_POINTS} for a rail", pts.len());
        }
        let points: Vec<[f64; 3]> = pts.iter().map(|p| p.to_array()).collect();
        if !points.iter().flatten().all(|&x| crate::model::sane(x)) {
            bail!("a point is out of range");
        }
        Ok((Profile { points, closed, start }, source))
    }

    /// Pick `list` (profiles, or rails when `rail`), putting each in the frame the loft was first made in (`frame`).
    /// A profile is returned with what it was picked as (null for plain points).
    fn loft_pick_list(&self, list: &[Value], frame: DMat4, rail: bool) -> Result<Vec<(Profile, Value)>> {
        let most = if rail { MAX_RAILS } else { MAX_PROFILES };
        if list.len() > most {
            bail!("a loft takes at most {most} {}", if rail { "rails" } else { "profiles" });
        }
        list.iter().enumerate().map(|(i, v)| self.loft_pick_one(v, i, frame, rail)).collect()
    }

    /// The `i`th (from 0) profile or rail of a list, picked.
    fn loft_pick_one(&self, v: &Value, i: usize, frame: DMat4, rail: bool) -> Result<(Profile, Value)> {
        let name = if rail { "rail" } else { "profile" };
        self.check_deadline()?;
        let (mut p, s) = self.loft_pick(v).map_err(|e| anyhow!("{name} {}: {e}", i + 1))?;
        let cap = if rail { MAX_RAIL_POINTS } else { MAX_PROFILE_POINTS };
        if p.points.len() > cap {
            bail!("{name} {} has {} points; the most is {cap}", i + 1, p.points.len());
        }
        let back = frame.inverse();
        p.points = p.points.into_iter().map(|q| back.transform_point3(DVec3::from(q)).to_array()).collect();
        if rail && p.closed {
            p.points.push(p.points[0]);
        }
        Ok((p, s))
    }
}

/// The `loft` command: make one, or (with `group`) change the settings or inputs of one and rebuild it in place.
#[derive(Debug, Default, Deserialize)]
pub struct LoftReq {
    /// an existing loft to change; absent: make a new one
    #[serde(default)]
    pub group: Option<Id>,
    /// in order: each a face, group or curve id, a list of edge ids, a list of points, or {points|edges|group|face|curve, closed?, start?, start_at?}
    #[serde(default)]
    pub profiles: Option<Vec<Value>>,
    /// curves the shape follows between the profiles, same forms as a profile
    #[serde(default)]
    pub rails: Option<Vec<Value>>,
    #[serde(default)]
    pub segments: Option<usize>,
    #[serde(default)]
    pub smooth: Option<bool>,
    #[serde(default)]
    pub caps: Option<bool>,
    #[serde(default)]
    pub closed: Option<bool>,
    /// where each closed profile starts (an index into its points; null: leave it), in profile order
    #[serde(default)]
    pub starts: Option<Vec<Option<usize>>>,
    /// read the profiles and rails again from the model (the ids they were picked as)
    #[serde(default)]
    pub refresh: bool,
    /// change it though it was edited by hand since
    #[serde(default)]
    pub force: bool,
    #[serde(default)]
    pub name: Option<String>,
}

impl Model {
    pub fn loft_command(&mut self, req: LoftReq) -> Result<Value> {
        let LoftReq { group, profiles, rails, segments, smooth, caps, closed, starts, refresh, force, name } = req;
        if group.is_some() {
            bail!("changing a loft after it is made is not in this build yet");
        }
        let profiles = profiles.ok_or_else(|| anyhow!("loft needs profiles: two or more, in order (faces, groups, curves, edge ids or point lists)"))?;
        let picked = self.loft_pick_list(&profiles, DMat4::IDENTITY, false)?;
        let rail_picked = self.loft_pick_list(rails.as_deref().unwrap_or(&[]), DMat4::IDENTITY, true)?;
        let (mut ps, ss): (Vec<Profile>, Vec<Value>) = picked.into_iter().unzip();
        let rs: Vec<Vec<[f64; 3]>> = rail_picked.iter().map(|x| x.0.points.clone()).collect();
        let rss: Vec<Value> = rail_picked.into_iter().map(|x| x.1).collect();
        if let Some(st) = starts {
            for (p, s) in ps.iter_mut().zip(st) {
                p.start = s;
            }
        }
        let spec = LoftSpec { profiles: ps, rails: rs, segments: segments.unwrap_or_else(d_segments), smooth: smooth.unwrap_or(true), caps: caps.unwrap_or(true), closed, sources: ss, rail_sources: rss };
        let (g, mut out) = self.loft_make(&spec)?;
        if let Some(n) = name {
            if let Some(grp) = self.groups.get_mut(&g) {
                grp.name = n;
            }
        }
        out["group"] = json!(g);
        Ok(out)
    }
}

impl Model {
    /// A new list of profiles (or rails) for a loft that is being edited: each is picked as in a new loft, or is
    /// `{"keep": n}`, the old one number n (counting from 0) as it was.
    fn loft_pick_edit(&self, list: &[Value], old: &[Profile], sources: &[Value], frame: DMat4, rail: bool) -> Result<Vec<(Profile, Value)>> {
        let most = if rail { MAX_RAILS } else { MAX_PROFILES };
        if list.len() > most {
            bail!("a loft takes at most {most} {}", if rail { "rails" } else { "profiles" });
        }
        let mut out = Vec::with_capacity(list.len());
        for (i, v) in list.iter().enumerate() {
            if let Some(k) = v.get("keep").and_then(Value::as_u64) {
                let k = k as usize;
                let p = old.get(k).ok_or_else(|| anyhow!("{} {}: there is no {} number {k} to keep", if rail { "rail" } else { "profile" }, i + 1, if rail { "rail" } else { "profile" }))?;
                out.push((p.clone(), sources.get(k).cloned().unwrap_or(Value::Null)));
            } else {
                out.push(self.loft_pick_one(v, i, frame, rail)?);
            }
        }
        Ok(out)
    }

    /// The old profiles (or rails) read again: one picked from the model is read from there, the rest stay as they were.
    fn loft_reread(&self, old: &[Profile], sources: &[Value], frame: DMat4, rail: bool) -> Result<Vec<(Profile, Value)>> {
        let mut out = Vec::with_capacity(old.len());
        for (i, p) in old.iter().enumerate() {
            match sources.get(i).filter(|s| !s.is_null()) {
                Some(src) => {
                    let mut got = self.loft_pick_one(src, i, frame, rail)?;
                    got.0.start = p.start;
                    out.push(got);
                }
                None => out.push((p.clone(), Value::Null)),
            }
        }
        Ok(out)
    }
}
