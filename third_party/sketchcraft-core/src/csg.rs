//! Solid tools: union, subtract, intersect, trim, split and outer shell of
//! closed groups or components.
//!
//! The booleans run on a BSP tree of convex polygons (the classic approach
//! of csg.js, written fresh here): each solid's faces become triangles, the
//! trees clip each other, and the surviving pieces are merged back into
//! clean faces, one plane and material at a time, with a 2D polygon union.

use crate::geom;
use crate::mesh::Mesh;
use crate::model::{Id, Material, Model};
use anyhow::{bail, Result};
use glam::DVec3;
use std::collections::{BTreeMap, HashMap};

const EPS: f64 = 1e-7;
/// A boolean that splits more pieces than this stops with an error instead
/// of filling memory.
const MAX_PIECES: usize = 2_000_000;
const TOO_COMPLEX: &str = "these solids are too complex to combine; simplify them first";
/// What a boolean may split into for an agent or a plugin (the person's has `MAX_PIECES`). Measured: two prisms of 1,436
/// triangles each, crossing at right angles, split into 91,000 pieces and hold 1.4 GB at the peak, so one call is held to
/// well under half of that. Solids an agent makes by hand (a few hundred triangles) split into a few thousand.
pub const MAX_PIECES_UNTRUSTED: usize = 40_000;
/// The deepest a BSP tree may grow: degenerate or far-away geometry can chain it without end, and the recursion would overflow the stack (an abort no one can catch).
static MAX_DEPTH: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(20_000);
/// Change the depth cap (for tests of the refusal).
pub fn set_max_depth(n: usize) {
    MAX_DEPTH.store(n, std::sync::atomic::Ordering::Relaxed);
}
const TOO_DEEP: &str = "these solids are too tangled to combine (their planes don't separate); simplify them or move them nearer the origin";
const TOO_SLOW: &str = "that took too long, so it was stopped (use fewer or simpler solids)";
thread_local! {
    static PIECES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static PIECE_LIMIT: std::cell::Cell<usize> = const { std::cell::Cell::new(MAX_PIECES) };
    /// When the boolean running on this thread must stop (an agent's or a plugin's call has a time limit), and the work since the clock was last read.
    static STOP_AT: std::cell::Cell<Option<crate::clock::Instant>> = const { std::cell::Cell::new(None) };
    static WORK: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Called for every polygon a plane sorts: reads the clock now and then and stops the boolean (unwinding to `boolean`) once its time is up.
fn tick() {
    let n = WORK.with(|w| {
        w.set(w.get().wrapping_add(1));
        w.get()
    });
    if n.is_multiple_of(1024) && STOP_AT.with(|s| s.get()).is_some_and(|t| crate::clock::Instant::now() >= t) {
        panic!("{TOO_SLOW}");
    }
}
/// How deep into a tree the work may be split over threads, and the fewest polygons worth a thread (#31).
const SPLIT_DEPTH: usize = 6;
const SPLIT_POLYS: usize = 4000;
/// The fewest polygons one plane sorts across threads.
const SORT_PAR_MIN: usize = 1500;

/// `par::join` for the two halves of a tree: the thread-locals a boolean runs by (its time limit, the budget of pieces) go
/// to the other thread, and the pieces it made are added to this thread's count after, so the limit trips exactly when
/// one thread would have tripped it (the total is the same however the work is shared). Results are the same either way.
fn fork<A: Send, B: Send>(a: impl FnOnce() -> A + Send, b: impl FnOnce() -> B + Send) -> (A, B) {
    let (stop, limit, start) = (STOP_AT.with(|s| s.get()), PIECE_LIMIT.with(|l| l.get()), PIECES.with(|p| p.get()));
    let ((ra, made_a), (rb, made_b)) = crate::par::join(
        || {
            let r = a();
            (r, PIECES.with(|p| p.get()) - start)
        },
        move || {
            STOP_AT.with(|s| s.set(stop));
            PIECE_LIMIT.with(|l| l.set(limit));
            PIECES.with(|p| p.set(start));
            let r = b();
            (r, PIECES.with(|p| p.get()) - start)
        },
    );
    let total = start + made_a + made_b;
    PIECES.with(|p| p.set(total));
    if total > limit {
        panic!("{TOO_COMPLEX}");
    }
    (ra, rb)
}

/// `par::map_owned` for the boolean's work: each chunk runs with the same time limit and piece limit, counts the pieces it
/// makes on its own (so the thread it runs on is left as it was), and the counts are added to this thread's after, which
/// trips the limit exactly when one thread working through everything would have (the total does not depend on the
/// sharing).
fn par_pieces<T: Send, R: Send>(items: Vec<T>, chunk: usize, f: impl Fn(Vec<T>) -> R + Sync) -> Vec<R> {
    let (stop, limit, start) = (STOP_AT.with(|s| s.get()), PIECE_LIMIT.with(|l| l.get()), PIECES.with(|p| p.get()));
    let parts = crate::par::map_owned(items, chunk, |item| {
        let (was_stop, was_limit, was_pieces) = (STOP_AT.with(|s| s.get()), PIECE_LIMIT.with(|l| l.get()), PIECES.with(|p| p.get()));
        STOP_AT.with(|s| s.set(stop));
        PIECE_LIMIT.with(|l| l.set(limit));
        PIECES.with(|p| p.set(start));
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(item)));
        let made = PIECES.with(|p| p.get()) - start;
        STOP_AT.with(|s| s.set(was_stop));
        PIECE_LIMIT.with(|l| l.set(was_limit));
        PIECES.with(|p| p.set(was_pieces));
        match r {
            Ok(v) => (v, made),
            Err(e) => std::panic::resume_unwind(e),
        }
    });
    let total = start + parts.iter().map(|p| p.1).sum::<usize>();
    PIECES.with(|p| p.set(total));
    if total > limit {
        panic!("{TOO_COMPLEX}");
    }
    parts.into_iter().map(|p| p.0).collect()
}

/// Sort every polygon of `polys` by `pl` (see `Plane::split`): into the polygons that lie on the plane (`here`, front
/// facing first then back facing, per polygon, as `build` keeps them; with `clip` they go to the front and back lists
/// instead, as `clip_polys` has them), the front and the back. A long list is sorted in chunks on every core and the chunks
/// are joined in order, so the lists come out as when one thread sorts them one by one; the pieces a chunk made are
/// added to this thread's budget (see `fork`).
fn sort_polys(pl: &Plane, polys: Vec<Poly>, clip: bool) -> (Vec<Poly>, Vec<Poly>, Vec<Poly>) {
    let one = |ps: Vec<Poly>| {
        let (mut here, mut f, mut b) = (Vec::new(), Vec::new(), Vec::new());
        for p in ps {
            let (mut cf, mut cb) = (Vec::new(), Vec::new());
            pl.split(p, &mut cf, &mut cb, &mut f, &mut b);
            if clip {
                f.extend(cf);
                b.extend(cb);
            } else {
                here.extend(cf);
                here.extend(cb);
            }
        }
        (here, f, b)
    };
    if polys.len() < SORT_PAR_MIN || crate::par::threads() <= 1 {
        return one(polys);
    }
    let parts = par_pieces(polys, 512, one);
    let (mut here, mut f, mut b) = (Vec::new(), Vec::new(), Vec::new());
    for (h, ff, bb) in parts {
        here.extend(h);
        f.extend(ff);
        b.extend(bb);
    }
    (here, f, b)
}

/// Points closer than this are the same point in a result.
const WELD_TOL: f64 = 2.5e-5;

#[derive(Clone, Debug)]
pub struct Poly {
    pub pts: Vec<DVec3>,
    n: DVec3,
    w: f64,
    pub material: Option<String>,
}

impl Poly {
    pub fn new(pts: Vec<DVec3>, material: Option<String>) -> Option<Poly> {
        let n = geom::newell(&pts);
        if n == DVec3::ZERO {
            return None;
        }
        let n = n.normalize();
        Some(Poly { w: n.dot(pts[0]), n, pts, material })
    }
    pub fn shift(&mut self, d: DVec3) {
        for p in &mut self.pts {
            *p += d;
        }
        self.w += self.n.dot(d);
    }
    fn flip(&mut self) {
        self.pts.reverse();
        self.n = -self.n;
        self.w = -self.w;
    }
}

#[derive(Clone, Copy)]
struct Plane {
    n: DVec3,
    w: f64,
}

impl Plane {
    /// Sort `p` into the four lists, splitting it if it spans the plane.
    fn split(&self, p: Poly, cof: &mut Vec<Poly>, cob: &mut Vec<Poly>, front: &mut Vec<Poly>, back: &mut Vec<Poly>) {
        tick();
        const CO: u8 = 0;
        const FR: u8 = 1;
        const BK: u8 = 2;
        // (the sides of each corner are only kept for a polygon that is cut: most are wholly on one side, and need no list)
        let side = |v: &DVec3| {
            let t = self.n.dot(*v) - self.w;
            if t < -EPS { BK } else if t > EPS { FR } else { CO }
        };
        let kind = p.pts.iter().fold(0u8, |k, v| k | side(v));
        match kind {
            CO => {
                if self.n.dot(p.n) > 0.0 { cof } else { cob }.push(p);
            }
            FR => front.push(p),
            BK => back.push(p),
            _ => {
                let types: Vec<u8> = p.pts.iter().map(side).collect();
                let (mut f, mut b) = (Vec::new(), Vec::new());
                let k = p.pts.len();
                for i in 0..k {
                    let j = (i + 1) % k;
                    let (ti, tj) = (types[i], types[j]);
                    let (vi, vj) = (p.pts[i], p.pts[j]);
                    if ti != BK {
                        f.push(vi);
                    }
                    if ti != FR {
                        b.push(vi);
                    }
                    if (ti | tj) == 3 {
                        let t = (self.w - self.n.dot(vi)) / self.n.dot(vj - vi);
                        let v = vi.lerp(vj, t);
                        f.push(v);
                        b.push(v);
                    }
                }
                // keep the parent's plane: tiny pieces would compute a noisy one.
                // Slivers under a square micrometer are dropped: splitting them
                // further is how a boolean's work runs away.
                let budget = |n: usize| PIECES.with(|c| {
                    let v = c.get() + n;
                    c.set(v);
                    if v > PIECE_LIMIT.with(|l| l.get()) {
                        panic!("{TOO_COMPLEX}");
                    }
                });
                if f.len() >= 3 && geom::newell_raw(&f).length() > 2e-12 {
                    budget(1);
                    front.push(Poly { pts: f, n: p.n, w: p.w, material: p.material.clone() });
                }
                if b.len() >= 3 && geom::newell_raw(&b).length() > 2e-12 {
                    budget(1);
                    back.push(Poly { pts: b, n: p.n, w: p.w, material: p.material });
                }
            }
        }
    }
}

#[derive(Default)]
struct Node {
    plane: Option<Plane>,
    front: Option<Box<Node>>,
    back: Option<Box<Node>>,
    polys: Vec<Poly>,
}

impl Node {
    fn new(polys: Vec<Poly>) -> Node {
        let mut n = Node::default();
        n.build(polys, 0);
        n
    }

    fn invert(&mut self) {
        for p in &mut self.polys {
            p.flip();
        }
        if let Some(pl) = &mut self.plane {
            pl.n = -pl.n;
            pl.w = -pl.w;
        }
        if let Some(f) = &mut self.front {
            f.invert();
        }
        if let Some(b) = &mut self.back {
            b.invert();
        }
        std::mem::swap(&mut self.front, &mut self.back);
    }

    /// The parts of `polys` outside this solid.
    ///
    /// The polygons go down the tree one by one and never meet, so a long list is cut into chunks that go down on every
    /// core. Each walk down the tree hands its kept pieces over in the same places (`clip_events`: one list per place
    /// where the front of the tree ends, in the order the walk reaches them), so the chunks' lists are joined place by place
    /// and the result is the one a single walk gives (#31). The pieces a chunk makes are added to this thread's budget.
    fn clip_polys(&self, polys: Vec<Poly>, _depth: usize) -> Vec<Poly> {
        if self.plane.is_none() {
            return polys;
        }
        const PAR_MIN: usize = 24;
        let threads = crate::par::threads();
        if polys.len() < PAR_MIN || threads <= 1 {
            let mut events = Vec::new();
            self.clip_events(polys, &mut events);
            return events.into_iter().flatten().collect();
        }
        let chunk = polys.len().div_ceil(threads * 4).max(8);
        let parts: Vec<Vec<Vec<Poly>>> = par_pieces(polys, chunk, |ps| {
            let mut events = Vec::new();
            self.clip_events(ps, &mut events);
            events
        });
        let places = parts[0].len();
        let mut out: Vec<Poly> = Vec::new();
        let mut lists: Vec<std::vec::IntoIter<Vec<Poly>>> = parts.into_iter().map(|p| p.into_iter()).collect();
        for _ in 0..places {
            for l in lists.iter_mut() {
                out.extend(l.next().unwrap());
            }
        }
        out
    }

    /// One walk of `polys` down the tree: what is kept comes out as one list per place where the front of the tree ends
    /// (every walk reaches the same places in the same order, whatever the polygons are).
    fn clip_events(&self, polys: Vec<Poly>, out: &mut Vec<Vec<Poly>>) {
        let Some(pl) = self.plane else {
            out.push(polys);
            return;
        };
        let (_, f, b) = sort_polys(&pl, polys, true);
        match &self.front {
            Some(n) => n.clip_events(f, out),
            None => out.push(f),
        }
        if let Some(n) = &self.back {
            n.clip_events(b, out);
        }
    }

    /// Every node's polygons, taken out in tree order (`put_polys` puts them back in the same order).
    fn take_polys(&mut self, out: &mut Vec<Vec<Poly>>) {
        out.push(std::mem::take(&mut self.polys));
        if let Some(f) = &mut self.front {
            f.take_polys(out);
        }
        if let Some(b) = &mut self.back {
            b.take_polys(out);
        }
    }

    fn put_polys(&mut self, from: &mut std::vec::IntoIter<Vec<Poly>>) {
        self.polys = from.next().unwrap_or_default();
        if let Some(f) = &mut self.front {
            f.put_polys(from);
        }
        if let Some(b) = &mut self.back {
            b.put_polys(from);
        }
    }

    /// Cut away what is inside `other` from every polygon of this tree. The nodes' lists are independent of each other,
    /// so on several cores a long list goes down `other` in chunks (see `clip_polys`) and the short ones are shared out
    /// whole; every list comes back to its own node, so the tree is as one thread would leave it (#31).
    fn clip_to(&mut self, other: &Node, _depth: usize) {
        if crate::par::threads() <= 1 {
            self.clip_to_seq(other);
            return;
        }
        let mut lists = Vec::new();
        self.take_polys(&mut lists);
        let mut done: Vec<Option<Vec<Poly>>> = (0..lists.len()).map(|_| None).collect();
        // long lists first, each on every core; the rest together
        let mut short: Vec<(usize, Vec<Poly>)> = Vec::new();
        for (i, l) in lists.into_iter().enumerate() {
            if l.len() >= 24 {
                done[i] = Some(other.clip_polys(l, 0));
            } else {
                short.push((i, l));
            }
        }
        for (i, r) in par_pieces(short, 16, |c| c.into_iter().map(|(i, l)| (i, other.clip_polys(l, 0))).collect::<Vec<_>>()).into_iter().flatten() {
            done[i] = Some(r);
        }
        let mut it = done.into_iter().map(|d| d.unwrap_or_default()).collect::<Vec<_>>().into_iter();
        self.put_polys(&mut it);
    }

    fn clip_to_seq(&mut self, other: &Node) {
        self.polys = other.clip_polys(std::mem::take(&mut self.polys), 0);
        if let Some(f) = &mut self.front {
            f.clip_to_seq(other);
        }
        if let Some(b) = &mut self.back {
            b.clip_to_seq(other);
        }
    }

    fn all(&self) -> Vec<Poly> {
        let mut out = self.polys.clone();
        if let Some(f) = &self.front {
            out.extend(f.all());
        }
        if let Some(b) = &self.back {
            out.extend(b.all());
        }
        out
    }

    fn build(&mut self, polys: Vec<Poly>, depth: usize) {
        if polys.is_empty() {
            return;
        }
        if depth > MAX_DEPTH.load(std::sync::atomic::Ordering::Relaxed) {
            panic!("{TOO_DEEP}");
        }
        let pl = *self.plane.get_or_insert(Plane { n: polys[0].n, w: polys[0].w });
        let (here, f, b) = sort_polys(&pl, polys, false);
        self.polys.extend(here);
        if depth < SPLIT_DEPTH && f.len().min(b.len()) >= SPLIT_POLYS / 4 {
            let Node { front, back, .. } = self;
            let (fr, bk) = (front.get_or_insert_with(Default::default), back.get_or_insert_with(Default::default));
            fork(|| fr.build(f, depth + 1), || bk.build(b, depth + 1));
            return;
        }
        if !f.is_empty() {
            self.front.get_or_insert_with(Default::default).build(f, depth + 1);
        }
        if !b.is_empty() {
            self.back.get_or_insert_with(Default::default).build(b, depth + 1);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Op {
    Union,
    Subtract,
    Intersect,
}

/// `a op b` on two closed polygon soups.
pub fn boolean(a: Vec<Poly>, b: Vec<Poly>, op: Op) -> Result<Vec<Poly>> {
    boolean_within(a, b, op, None, MAX_PIECES)
}

/// `boolean`, stopped (with an error, nothing kept) when `stop_at` passes or it would split into more than `max_pieces`:
/// one boolean of big solids can take gigabytes and a minute, so a call with a time limit can't wait for it to finish.
pub fn boolean_within(mut a: Vec<Poly>, mut b: Vec<Poly>, op: Op, stop_at: Option<crate::clock::Instant>, max_pieces: usize) -> Result<Vec<Poly>> {
    // work near the origin: far from it the coordinates have no precision left to tell planes apart
    let shift = local_origin(&a, &b);
    if shift != DVec3::ZERO {
        a.iter_mut().chain(b.iter_mut()).for_each(|p| p.shift(-shift));
    }
    let mut out = boolean_local(a, b, op, stop_at, max_pieces)?;
    if shift != DVec3::ZERO {
        out.iter_mut().for_each(|p| p.shift(shift));
    }
    Ok(out)
}

/// The middle of both solids' bounds, when that is far enough out to matter (else zero, and nothing moves).
fn local_origin(a: &[Poly], b: &[Poly]) -> DVec3 {
    let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
    for p in a.iter().chain(b) {
        for v in &p.pts {
            lo = lo.min(*v);
            hi = hi.max(*v);
        }
    }
    let c = ((lo + hi) * 0.5).round();
    if c.is_finite() && c.abs().max_element() > 1000.0 { c } else { DVec3::ZERO }
}

fn boolean_local(a: Vec<Poly>, b: Vec<Poly>, op: Op, stop_at: Option<crate::clock::Instant>, max_pieces: usize) -> Result<Vec<Poly>> {
    // deep trees recurse deeply: give the work a big stack
    // the thread count of the caller goes with the work to its own big-stack thread
    let threads = crate::par::threads();
    crate::par::with_big_stack(256 << 20, move || crate::par::with_threads(threads, || {
            PIECES.with(|c| c.set(0));
            PIECE_LIMIT.with(|c| c.set(max_pieces));
            STOP_AT.with(|c| c.set(stop_at));
            WORK.with(|c| c.set(0));
            let (mut a, mut b) = fork(|| Node::new(a), || Node::new(b));
            match op {
                Op::Union => {
                    a.clip_to(&b, 0);
                    b.clip_to(&a, 0);
                    b.invert();
                    b.clip_to(&a, 0);
                    b.invert();
                    a.build(b.all(), 0);
                }
                Op::Subtract => {
                    a.invert();
                    a.clip_to(&b, 0);
                    b.clip_to(&a, 0);
                    b.invert();
                    b.clip_to(&a, 0);
                    b.invert();
                    a.build(b.all(), 0);
                    a.invert();
                }
                Op::Intersect => {
                    a.invert();
                    b.clip_to(&a, 0);
                    b.invert();
                    a.clip_to(&b, 0);
                    b.clip_to(&a, 0);
                    a.build(b.all(), 0);
                    a.invert();
                }
            }
            a.all()
        }))
        .map_err(|e| anyhow::anyhow!("couldn't start the boolean: {e}"))?
        .map_err(|e| {
            let slow = e.downcast_ref::<&str>().is_some_and(|s| *s == TOO_SLOW) || e.downcast_ref::<String>().is_some_and(|s| s == TOO_SLOW);
            let deep = e.downcast_ref::<&str>().is_some_and(|s| *s == TOO_DEEP) || e.downcast_ref::<String>().is_some_and(|s| s == TOO_DEEP);
            if slow {
                anyhow::anyhow!("{TOO_SLOW}")
            } else if deep {
                anyhow::anyhow!("{TOO_DEEP}")
            } else if max_pieces < MAX_PIECES {
                anyhow::anyhow!("these solids are too complex to combine in one call (over {max_pieces} pieces once they cut each other); simplify them or use fewer facets")
            } else {
                anyhow::anyhow!("{TOO_COMPLEX} (over 2 million pieces)")
            }
        })
}

/// `boolean` as a call on `m` makes it: with the call's time limit, and the smaller piece budget an agent or a plugin has.
pub(crate) fn boolean_for(m: &Model, a: Vec<Poly>, b: Vec<Poly>, op: Op) -> Result<Vec<Poly>> {
    m.check_deadline()?;
    let stop = m.effective_deadline();
    boolean_within(a, b, op, stop, if stop.is_some() { MAX_PIECES_UNTRUSTED } else { MAX_PIECES })
}

// ----- solids in the model ---------------------------------------------------

/// The faces of a top-level group or a component instance, in world
/// coordinates, as triangles. Errors if `id` is neither, or isn't closed.
pub fn solid_polys(m: &mut Model, id: Id) -> Result<Vec<Poly>> {
    solid_polys_with_orientation(m, id, false)
}

fn solid_polys_with_orientation(m: &mut Model, id: Id, require_outward: bool) -> Result<Vec<Poly>> {
    let is_group = m.groups.contains_key(&id);
    if !is_group && !m.instances.contains_key(&id) {
        bail!("{id} is not a group or component");
    }
    let all = m.world_faces();
    let faces: Vec<&crate::components::WFace> = all.iter().filter(|f| if is_group { f.group == Some(id) && f.face.is_some() } else { f.owner == id }).collect();
    solid_polys_of(m, id, &faces, require_outward)
}

/// `solid_info` for a caller that has already picked the faces of `id` out of one `world_faces()` (a report over every
/// group does that once, not once per group).
pub fn solid_info_of(m: &mut Model, id: Id, faces: &[&crate::components::WFace]) -> Option<f64> {
    solid_polys_of(m, id, faces, false).ok().map(|p| volume(&p))
}

pub(crate) fn solid_polys_of(m: &mut Model, id: Id, faces: &[&crate::components::WFace], require_outward: bool) -> Result<Vec<Poly>> {
    if faces.is_empty() {
        bail!("{id} has no faces");
    }
    let mut face_shells: Vec<usize> = if require_outward { (0..faces.len()).collect() } else { Vec::new() };
    let (open, inconsistent) = inspect_edges(faces.iter().map(|f| (&f.outer, &f.holes)), &mut face_shells);
    if !open.is_empty() {
        let at = open[0];
        bail!(
            "{} isn't a solid: {} edge{} not shared by exactly two faces (close the holes first; one is near [{:.3}, {:.3}, {:.3}])",
            name_of(m, id),
            open.len(),
            if open.len() == 1 { " is" } else { "s are" },
            at.x,
            at.y,
            at.z
        );
    }
    if require_outward {
        if let Some(at) = inconsistent {
            bail!(
                "{} has inconsistently oriented faces near [{:.3}, {:.3}, {:.3}]: orient the faces before cutting",
                name_of(m, id), at.x, at.y, at.z
            );
        }
    }
    let mut out = Vec::new();
    let mut shells: BTreeMap<usize, Vec<Poly>> = BTreeMap::new();
    for (face, f) in faces.iter().enumerate() {
        crate::deadline::poll();
        let material = material_key(m, f);
        // straight runs don't matter to the boolean (the result gets its
        // shared corners back), and they'd triangulate into slivers
        let outer = simplify(&f.outer);
        let holes: Vec<Vec<DVec3>> = f.holes.iter().map(|h| simplify(h)).filter(|h| h.len() >= 3).collect();
        if outer.len() < 3 {
            continue;
        }
        let polygons = if require_outward { shells.entry(face_shells[face]).or_default() } else { &mut out };
        for t in geom::triangulate(&outer, &holes, f.normal) {
            if let Some(p) = Poly::new(t.to_vec(), material.clone()) {
                polygons.push(p);
            }
        }
    }
    if require_outward {
        let shells: Vec<_> = shells.into_values().collect();
        if !shells_are_oriented(&shells) {
            bail!("{} has inward-facing faces or no enclosed volume: orient the faces before cutting", name_of(m, id));
        }
        out = shells.into_iter().flatten().collect();
    }
    Ok(out)
}

/// A loop without its corners on straight runs.
fn simplify(l: &[DVec3]) -> Vec<DVec3> {
    let mut c = l.to_vec();
    let mut i = 0;
    while c.len() > 3 && i < c.len() {
        let (a, b, d) = (c[(i + c.len() - 1) % c.len()], c[i], c[(i + 1) % c.len()]);
        let off = (b - a).cross(d - a).length() / (d - a).length().max(1e-12);
        if off < 1e-6 && (b - a).dot(d - b) > 0.0 {
            c.remove(i);
            i = i.saturating_sub(1);
        } else {
            i += 1;
        }
    }
    c
}

/// A face's look as a document material name: its named material if the
/// document has it, else its color (registered as a paint).
pub fn material_key(m: &mut Model, f: &crate::components::WFace) -> Option<String> {
    match (&f.material, f.color) {
        (Some(k), _) if m.materials.contains_key(k) => Some(k.clone()),
        (_, Some(c)) => {
            let key = format!("#{:02x}{:02x}{:02x}", (c[0] * 255.0).round() as u8, (c[1] * 255.0).round() as u8, (c[2] * 255.0).round() as u8);
            m.materials.entry(key.clone()).or_insert(Material { color: c, texture: None, opacity: 1.0, ..Default::default() });
            Some(key)
        }
        _ => None,
    }
}

/// A closed prism: `profile` (a flat loop) swept along `along`.
pub fn prism(profile: &[DVec3], along: DVec3, material: Option<String>) -> Vec<Poly> {
    let mut p = profile.to_vec();
    if geom::newell(&p).dot(along) < 0.0 {
        p.reverse(); // counter-clockwise seen from the far end
    }
    let mut out = Vec::new();
    let start: Vec<DVec3> = p.iter().rev().copied().collect();
    let end: Vec<DVec3> = p.iter().map(|q| *q + along).collect();
    out.extend(Poly::new(start, material.clone()));
    out.extend(Poly::new(end, material.clone()));
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        out.extend(Poly::new(vec![a, b, b + along, a + along], material.clone()));
    }
    out
}

pub fn name_of(m: &Model, id: Id) -> String {
    m.groups.get(&id).map(|g| g.name.clone()).or_else(|| m.instances.get(&id).map(|i| i.name.clone())).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("#{id}"))
}

fn key(p: DVec3) -> (i64, i64, i64) {
    ((p.x * 1e5).round() as i64, (p.y * 1e5).round() as i64, (p.z * 1e5).round() as i64)
}

/// Edges without exactly two uses and the first shared edge with the same
/// boundary direction on both faces. Inner loops count as face boundaries.
fn inspect_edges<'a>(
    faces: impl Iterator<Item = (&'a Vec<DVec3>, &'a Vec<Vec<DVec3>>)>,
    face_shells: &mut [usize],
) -> (Vec<DVec3>, Option<DVec3>) {
    let mut uses = HashMap::new();
    for (face, (outer, holes)) in faces.enumerate() {
        for l in std::iter::once(outer).chain(holes.iter()) {
            for i in 0..l.len() {
                let (a, b) = (key(l[i]), key(l[(i + 1) % l.len()]));
                if a != b {
                    let midpoint = (l[i] + l[(i + 1) % l.len()]) / 2.0;
                    let (count, direction, _, first_face) =
                        uses.entry((a.min(b), a.max(b))).or_insert((0, 0, midpoint, face));
                    if !face_shells.is_empty() && *count == 1 {
                        let a = shell_root(face_shells, *first_face);
                        let b = shell_root(face_shells, face);
                        face_shells[a.max(b)] = a.min(b);
                    }
                    *count += 1;
                    *direction += if a < b { 1 } else { -1 };
                }
            }
        }
    }
    for face in 0..face_shells.len() {
        face_shells[face] = shell_root(face_shells, face);
    }
    let mut out: Vec<DVec3> = uses.values().filter(|(n, _, _, _)| *n != 2).map(|(_, _, mid, _)| *mid).collect();
    out.sort_by(|a, b| key(*a).cmp(&key(*b)));
    if std::env::var("CSG_DEBUG").is_ok() {
        for (k, (n, _, _, _)) in uses.iter().filter(|(_, (n, _, _, _))| *n != 2) {
            eprintln!("open edge {k:?} used {n}");
        }
    }
    let inconsistent = uses.values().filter(|(n, direction, _, _)| *n == 2 && *direction != 0)
        .map(|(_, _, mid, _)| *mid).min_by_key(|mid| key(*mid));
    (out, inconsistent)
}

fn shell_root(parents: &mut [usize], mut face: usize) -> usize {
    while parents[face] != face {
        parents[face] = parents[parents[face]];
        face = parents[face];
    }
    face
}

/// Volume enclosed by a closed surface (m³).
pub fn volume(polys: &[Poly]) -> f64 {
    signed_volume(polys, DVec3::ZERO).abs()
}

fn signed_volume(polys: &[Poly], origin: DVec3) -> f64 {
    polys
        .iter()
        .flat_map(|p| {
            let first = p.pts[0] - origin;
            (1..p.pts.len() - 1).map(move |k| {
                first.dot((p.pts[k] - origin).cross(p.pts[k + 1] - origin)) / 6.0
            })
        })
        .sum::<f64>()
}

/// For a closed triangle shell, the sum of signed solid angles is ±4π
/// inside and 0 outside. This avoids ray hits on shared triangle edges.
fn shell_contains(shell: &[Poly], point: DVec3) -> bool {
    let angle: f64 = shell.iter().map(|p| {
        let (a, b, c) = (p.pts[0] - point, p.pts[1] - point, p.pts[2] - point);
        let (la, lb, lc) = (a.length(), b.length(), c.length());
        let denominator = la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb;
        2.0 * a.dot(b.cross(c)).atan2(denominator)
    }).sum();
    angle.abs() > 2.0 * std::f64::consts::PI
}

fn shells_are_oriented(shells: &[Vec<Poly>]) -> bool {
    if shells.is_empty() || shells.iter().any(Vec::is_empty) {
        return false;
    }
    let volumes: Vec<_> = shells.iter().map(|s| signed_volume(s, s[0].pts[0])).collect();
    if volumes.iter().any(|v| !v.is_finite() || *v == 0.0) || volumes.iter().sum::<f64>() <= 0.0 {
        return false;
    }
    if shells.len() == 1 {
        return true;
    }
    let bounds: Vec<_> = shells.iter().map(|shell| {
        let first = shell[0].pts[0];
        shell.iter().flat_map(|p| &p.pts).fold((first, first), |(lo, hi), &p| (lo.min(p), hi.max(p)))
    }).collect();
    // Inner boundaries must face into the cavity. A disconnected inward
    // shell cannot pass just because a separate outward shell is larger.
    volumes.iter().enumerate().all(|(i, volume)| {
        let (lo, hi) = bounds[i];
        let point = shells[i][0].pts[0];
        let surrounding = bounds.iter().enumerate().filter(|(j, (outer_lo, outer_hi))| {
            outer_lo.cmplt(lo).all() && outer_hi.cmpgt(hi).all() && shell_contains(&shells[*j], point)
        }).count();
        (surrounding % 2 == 1) == (*volume < 0.0)
    })
}

/// Turn a polygon soup into faces of a new top-level group: pieces on the
/// same plane with the same material are merged back into whole faces.
///
/// Done on one shared set of points so neighboring faces always agree:
/// 1. every corner is welded (25 µm, about SketchUp's 1/1000 inch) to a
///    numbered point, in a fixed order;
/// 2. where a point sits on another piece's edge, that edge gets the point
///    too (no T-junctions);
/// 3. on each plane, edges walked once each way are inside seams and drop
///    out; the rest chain into outlines (counter-clockwise) and holes;
/// 4. a corner on a straight run is dropped only if no face on another
///    plane uses it.
pub fn to_group(m: &mut Model, polys: &[Poly], name: &str) -> Result<Id> {
    if polys.is_empty() {
        bail!("nothing left: the solids don't overlap that way");
    }
    // 1. weld
    let mut pts: Vec<DVec3> = Vec::new();
    let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    let cell = |p: DVec3| ((p.x / WELD_TOL).floor() as i64, (p.y / WELD_TOL).floor() as i64, (p.z / WELD_TOL).floor() as i64);
    let mut weld = |p: DVec3| -> usize {
        let c = cell(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    // PATCH Axiordos (ver VENDORED.md): célula de um ponto enorme satura em i64::MAX; somar 1 estourava (pânico em depuração)
                    if let Some(&i) = grid.get(&(c.0.saturating_add(dx), c.1.saturating_add(dy), c.2.saturating_add(dz))).and_then(|v| v.iter().find(|&&i| pts[i].distance(p) <= WELD_TOL)) {
                        return i;
                    }
                }
            }
        }
        pts.push(p);
        grid.entry(c).or_default().push(pts.len() - 1);
        pts.len() - 1
    };
    let mut pieces: Vec<(Vec<usize>, usize)> = Vec::new(); // (loop, plane group)
    let mut planes: Vec<(DVec3, f64, Option<String>)> = Vec::new();
    let mut plane_of: std::collections::BTreeMap<(i64, i64, i64, i64, Option<String>), usize> = Default::default();
    for p in polys {
        let q = |x: f64| (x * 1e4).round() as i64;
        let key = (q(p.n.x), q(p.n.y), q(p.n.z), q(p.w), p.material.clone());
        let g = *plane_of.entry(key).or_insert_with(|| {
            planes.push((p.n, p.w, p.material.clone()));
            planes.len() - 1
        });
        let mut l: Vec<usize> = p.pts.iter().map(|v| weld(*v)).collect();
        l.dedup();
        while l.len() > 1 && l.first() == l.last() {
            l.pop();
        }
        if l.len() >= 3 {
            pieces.push((l, g));
        }
    }
    // 2. T-junctions, against points sorted by x
    let mut by_x: Vec<usize> = (0..pts.len()).collect();
    by_x.sort_by(|a, b| pts[*a].x.total_cmp(&pts[*b].x));
    let xs: Vec<f64> = by_x.iter().map(|i| pts[*i].x).collect();
    for (l, _) in pieces.iter_mut() {
        let mut out = Vec::with_capacity(l.len());
        for i in 0..l.len() {
            let (ia, ib) = (l[i], l[(i + 1) % l.len()]);
            out.push(ia);
            let (a, b) = (pts[ia], pts[ib]);
            let d = b - a;
            let len2 = d.length_squared();
            let (lo, hi) = (a.min(b) - DVec3::splat(1e-5), a.max(b) + DVec3::splat(1e-5));
            let start = xs.partition_point(|x| *x < lo.x);
            let mut on: Vec<(f64, usize)> = Vec::new();
            for &pi in by_x[start..].iter().take_while(|pi| pts[**pi].x <= hi.x) {
                if pi == ia || pi == ib {
                    continue;
                }
                let p = pts[pi];
                if !(p.cmpge(lo).all() && p.cmple(hi).all()) {
                    continue;
                }
                let t = (p - a).dot(d) / len2;
                if t > 0.0 && t < 1.0 && (a + d * t).distance(p) < 1e-5 {
                    on.push((t, pi));
                }
            }
            on.sort_by(|x, y| x.0.total_cmp(&y.0));
            out.extend(on.into_iter().map(|(_, pi)| pi));
        }
        *l = out;
    }
    // which planes use each point (for step 4)
    let mut planes_at: Vec<std::collections::BTreeSet<usize>> = vec![Default::default(); pts.len()];
    for (l, g) in &pieces {
        for &v in l {
            planes_at[v].insert(*g);
        }
    }
    // 3. per plane: cancel seams, chain loops, sort outlines and holes
    let mut faces: Vec<(Vec<DVec3>, Vec<Vec<DVec3>>, Option<String>)> = Vec::new();
    for (g, (n, _, mat)) in planes.iter().enumerate() {
        let (u, v) = geom::basis(*n);
        let p2 = |i: usize| glam::DVec2::new(pts[i].dot(u), pts[i].dot(v));
        let mut count: std::collections::BTreeMap<(usize, usize), i32> = Default::default();
        for (l, _) in pieces.iter().filter(|(_, pg)| *pg == g) {
            for i in 0..l.len() {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                if let Some(c) = count.get_mut(&(b, a)).filter(|c| **c > 0) {
                    *c -= 1;
                } else {
                    *count.entry((a, b)).or_default() += 1;
                }
            }
        }
        let mut next: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
        for ((a, b), c) in &count {
            for _ in 0..*c {
                next.entry(*a).or_default().push(*b);
            }
        }
        let turn = |a: usize, b: usize, c: usize| -> f64 {
            let (d1, d2) = (p2(b) - p2(a), p2(c) - p2(b));
            d1.perp_dot(d2).atan2(d1.dot(d2))
        };
        let mut chains: Vec<Vec<usize>> = Vec::new();
        let starts: Vec<usize> = next.keys().copied().collect();
        for s0 in starts {
            while next.get(&s0).map_or(false, |v| !v.is_empty()) {
                let mut chain = vec![s0];
                let (mut prev, mut cur) = (s0, next.get_mut(&s0).unwrap().pop().unwrap());
                let mut guard = 0;
                while cur != s0 && guard < 10_000_000 {
                    guard += 1;
                    chain.push(cur);
                    let Some(outs) = next.get_mut(&cur).filter(|o| !o.is_empty()) else { break };
                    // at a pinch, turn most to the left: keeps each loop simple
                    let k = (0..outs.len()).max_by(|&i, &j| turn(prev, cur, outs[i]).total_cmp(&turn(prev, cur, outs[j]))).unwrap();
                    prev = cur;
                    cur = outs.swap_remove(k);
                }
                if cur == s0 && chain.len() >= 3 {
                    chains.push(chain);
                }
            }
        }
        // 4. straight runs, where only this plane cares about the corner
        for c in &mut chains {
            let mut i = 0;
            while c.len() > 3 && i < c.len() {
                let (a, b, d) = (c[(i + c.len() - 1) % c.len()], c[i], c[(i + 1) % c.len()]);
                let (pa, pb, pd) = (pts[a], pts[b], pts[d]);
                let off_line = (pb - pa).cross(pd - pa).length() / (pd - pa).length().max(1e-12);
                if planes_at[b].len() == 1 && off_line < 1e-5 && (pb - pa).dot(pd - pb) > 0.0 {
                    c.remove(i);
                    i = i.saturating_sub(1);
                } else {
                    i += 1;
                }
            }
        }
        let area = |c: &[usize]| -> f64 { (0..c.len()).map(|i| p2(c[i]).perp_dot(p2(c[(i + 1) % c.len()]))).sum::<f64>() / 2.0 };
        let (mut outers, mut holes): (Vec<(f64, Vec<usize>)>, Vec<Vec<usize>>) = (Vec::new(), Vec::new());
        for c in chains {
            let a = area(&c);
            if a.abs() < 1e-12 {
                continue;
            }
            if a > 0.0 { outers.push((a, c)) } else { holes.push(c) }
        }
        let first = faces.len();
        for (_, o) in &outers {
            faces.push((o.iter().map(|i| pts[*i]).collect(), Vec::new(), mat.clone()));
        }
        for h in holes {
            // the smallest outline around the hole owns it
            let probe = (p2(h[0]) + p2(h[1])) / 2.0;
            let owner = outers
                .iter()
                .enumerate()
                .filter(|(_, (_, o))| {
                    let poly: Vec<glam::DVec2> = o.iter().map(|i| p2(*i)).collect();
                    geom::inside(probe, &poly) || geom::inside(p2(h[0]), &poly)
                })
                .min_by(|a, b| a.1 .0.total_cmp(&b.1 .0))
                .map(|(i, _)| i);
            if let Some(i) = owner {
                faces[first + i].1.push(h.iter().map(|i| pts[*i]).collect());
            }
        }
    }
    let prev = m.active_group;
    let gid = m.begin_group(name.to_string());
    let mut mesh = Mesh::new(m, Some(gid));
    for (outer, holes, mat) in &faces {
        mesh.face(outer, holes, mat.clone());
    }
    mesh.finish();
    m.active_group = prev;
    Ok(gid)
}

/// How long a solid tool called by an agent or a plugin may take before it is stopped and put back.
pub const SOLID_SECONDS: std::time::Duration = std::time::Duration::from_secs(10);

/// Run a solid tool on groups / component instances (SketchUp's order:
/// for subtract and trim the first one cuts the second). Returns the
/// resulting group(s).
pub fn solid(m: &mut Model, op: &str, ids: &[Id]) -> Result<Vec<Id>> {
    if matches!(op, "trim" | "subtract") {
        return cut(m, ids, op == "subtract").map(|group| vec![group]);
    }
    if ids.len() < 2 {
        bail!("pick at least two different solids");
    }
    let mut polys = Vec::new();
    for id in ids {
        // an agent's or a plugin's call has a time limit (see `Model::with_deadline`); the person's does not
        m.check_deadline()?;
        polys.push(solid_polys(m, *id)?);
        if std::env::var("CSG_DEBUG").is_ok() { eprintln!("operand {id}: {} triangles", polys.last().unwrap().len()); }
    }
    let name = |m: &Model, id: Id| name_of(m, id);
    // results land where the shape being worked on sat in the hierarchy
    let keep = ids[0];
    let parent = m.groups.get(&keep).and_then(|g| g.parent).or_else(|| m.instances.get(&keep).and_then(|i| i.parent));
    let out = match op {
        "union" | "outer_shell" => {
            let nm = name(m, ids[0]);
            let mut acc = polys[0].clone();
            for p in &polys[1..] {
                m.check_deadline()?;
                acc = boolean_for(m, acc, p.clone(), Op::Union)?;
            }
            m.delete(ids)?;
            vec![to_group(m, &acc, &nm)?]
        }
        "intersect" => {
            let nm = name(m, ids[0]);
            let mut acc = polys[0].clone();
            for p in &polys[1..] {
                m.check_deadline()?;
                acc = boolean_for(m, acc, p.clone(), Op::Intersect)?;
            }
            m.delete(ids)?;
            vec![to_group(m, &acc, &nm)?]
        }
        "split" => {
            if ids.len() != 2 || ids[0] == ids[1] {
                bail!("split takes two different solids");
            }
            let (na, nb) = (name(m, ids[0]), name(m, ids[1]));
            let a_only = boolean_for(m, polys[0].clone(), polys[1].clone(), Op::Subtract)?;
            let b_only = boolean_for(m, polys[1].clone(), polys[0].clone(), Op::Subtract)?;
            let both = boolean_for(m, polys[0].clone(), polys[1].clone(), Op::Intersect)?;
            m.delete(ids)?;
            let mut out = Vec::new();
            for (p, n) in [(a_only, na.clone()), (b_only, nb), (both, format!("{na} overlap"))] {
                if !p.is_empty() {
                    out.push(to_group(m, &p, &n)?);
                }
            }
            out
        }
        _ => bail!("unknown solid tool {op:?} (union, subtract, intersect, trim, split, outer_shell)"),
    };
    for g in &out {
        if let Some(x) = m.groups.get_mut(g) {
            x.parent = parent;
        }
    }
    Ok(out)
}

/// Cut only the target shell so the group's attached hardware stays editable.
/// Subtract consumes the cutter after a cut. Trim keeps it.
fn cut(m: &mut Model, ids: &[Id], consume_cutter: bool) -> Result<Id> {
    let op = if consume_cutter { "subtract" } else { "trim" };
    let &[cutter, target] = ids else {
        bail!("{op} takes two different solids: the cutter, then the one to cut");
    };
    if cutter == target {
        bail!("{op} takes two different solids: the cutter, then the one to cut");
    }
    let removed = if consume_cutter { ids } else { &ids[1..] };
    m.check_unlocked(removed)?;
    if m.groups.values().any(|g| g.parent == Some(cutter))
        || m.instances.values().any(|i| i.parent == Some(cutter))
    {
        bail!("{} contains nested objects: select a single solid as the cutter", name_of(m, cutter));
    }
    for id in ids {
        if m.instances.get(id).and_then(|i| m.definitions.get(&i.def))
            .is_some_and(|d| !d.model.groups.is_empty() || !d.model.instances.is_empty())
        {
            bail!("{} contains nested objects in its definition: select an individual solid", name_of(m, *id));
        }
    }
    let cutter_polys = solid_polys_with_orientation(m, cutter, true)?;
    let target_polys = solid_polys_with_orientation(m, target, true)?;
    let origin = target_polys[0].pts[0];
    let before = consume_cutter.then(|| signed_volume(&target_polys, origin));
    let result = boolean_for(m, target_polys, cutter_polys, Op::Subtract)?;
    if let Some(before) = before {
        let after = signed_volume(&result, origin);
        let tolerance = before.abs() * 1e-9;
        if !after.is_finite() || after < -tolerance || after > before + tolerance {
            bail!("subtract could not produce a valid cut");
        }
        // A cutter that misses or only touches the target should stay in place.
        if before - after <= tolerance {
            bail!("the cutter and the target do not overlap in volume");
        }
    }
    let name = name_of(m, target);
    let replacement = to_group(m, &result, &name)?;
    if let Some(group) = m.groups.get(&target).cloned() {
        m.groups.insert(replacement, group);
        for child in m.groups.values_mut().filter(|g| g.parent == Some(target)) {
            child.parent = Some(replacement);
        }
        for child in m.instances.values_mut().filter(|i| i.parent == Some(target)) {
            child.parent = Some(replacement);
        }
    } else if let Some(instance) = m.instances.get(&target) {
        let group = m.groups.get_mut(&replacement).unwrap();
        group.parent = instance.parent;
        group.tag = instance.tag.clone();
    }
    if m.active_group == Some(target) {
        m.active_group = Some(replacement);
    }
    m.delete(removed)?;
    Ok(replacement)
}

/// Is this group / instance a closed solid, and how big is it?
pub fn solid_info(m: &mut Model, id: Id) -> Option<f64> {
    solid_polys(m, id).ok().map(|p| volume(&p))
}

