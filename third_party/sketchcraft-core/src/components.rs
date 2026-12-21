//! Components (define once, place many), visibility (hide, tags) and the
//! flattened "what's actually visible" view every renderer and exporter uses.

use crate::geom;
use crate::model::{Definition, Face, Group, Id, Instance, Model};
use anyhow::{anyhow, bail, Result};
use glam::{DMat4, DVec3};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A visible face in world space. `owner` is the face id for loose/grouped
/// geometry, or the top-level component instance it came from.
pub struct WFace {
    pub owner: Id,
    /// Top-level group of the face (None inside components).
    pub group: Option<Id>,
    pub face: Option<Id>,
    pub outer: Vec<DVec3>,
    pub holes: Vec<Vec<DVec3>>,
    pub normal: DVec3,
    pub color: Option<[f32; 3]>,
    /// material name (look it up in the model, or the component that owns it)
    pub material: Option<String>,
    /// where its picture sits when painted through (root faces only)
    pub place: Option<crate::model::TexPlace>,
    /// texture coordinates per corner of `outer` and of each hole, in the same order (None: the material's placement)
    pub uv: Option<(Vec<[f32; 2]>, Vec<Vec<[f32; 2]>>)>,
    /// vertex colours per corner (RGBA), same layout as `uv`
    pub vcol: Option<(Vec<[f32; 4]>, Vec<Vec<[f32; 4]>>)>,
    /// the lightmap channel (second texture-coordinate set), same layout as `uv`; exported, never drawn
    pub uv2: Option<(Vec<[f32; 2]>, Vec<Vec<[f32; 2]>>)>,
    /// what a section groups this face's cut under (design §3.4): the innermost tagged owner around the face (its
    /// group or a parent group, else the nearest tagged placement or a group around it, outward), named by its own
    /// id when it is in the root model and by the top-level placement's id when it is inside a component; with no
    /// tag anywhere around it, the face's own group (root) or the top-level placement, as before tags styled cuts
    pub cut: Id,
    /// that owner's tag (None: nothing around the face is tagged)
    pub tag: Option<std::sync::Arc<str>>,
}

/// One chunk of the world geometry, for a scene delta (#34): a block of the model's own faces or edges (by id), or one
/// placement with everything inside it. What a chunk draws is what it draws in the whole (same code), so a scene made
/// of its chunks is the same as `world_faces` / `world_edges`.
#[derive(Clone, Copy)]
pub enum Only<'a> {
    /// the model's own faces with ids in `lo..hi`
    Faces(Id, Id),
    /// the model's own edges with ids in `lo..hi`; `used` is `edge_use` of the model
    Edges(Id, Id, &'a EdgeUse),
    /// one placement of the model
    Inst(Id),
    /// everything of the model but these top-level placements (#33: the ones drawn as instances)
    Except(&'a std::collections::HashSet<Id>),
}

/// Is this a pass over the whole model (not one chunk of it)? A chunk is one placement, or faces or edges that sit in no
/// component, so there is nothing to spread over the cores, and working out what the whole model expands to (the check
/// that goes with spreading it) would cost more than the chunk (#559: it was the whole of a tag turned off).
fn whole_pass(only: Option<Only>) -> bool {
    matches!(only, None | Some(Only::Except(_)))
}

/// Which edges (by their two vertices) a visible face uses: `world_edges` draws an edge when something visible uses it.
pub type EdgeUse = HashMap<(Id, Id), bool>;

pub struct WEdge {
    pub owner: Id,
    pub a: DVec3,
    pub b: DVec3,
    pub soft: bool,
    /// instance ids from the root down to the model that holds the edge (empty: the root)
    pub path: std::sync::Arc<[Id]>,
    /// the edge's two vertex ids there
    pub v: [Id; 2],
    /// the tag that styles the edge: its group's, else the nearest tagged placement it sits inside
    pub tag: Option<String>,
}

impl Model {
    pub fn tag_visible(&self, tag: &Option<String>) -> bool {
        tag.as_ref().map_or(true, |t| self.tags.get(t).copied().unwrap_or(true))
    }

    pub(crate) fn group_visible(&self, g: Option<Id>) -> bool {
        // hidden or tag-hidden anywhere up the chain hides it
        self.ancestors(g).iter().all(|g| self.groups.get(g).map_or(true, |g| !g.hidden && self.tag_visible(&g.tag)))
    }

    /// Top-level placements of face-me components (flat figures), with the
    /// way each faces now (radians in the ground plane, of its -y axis).
    pub fn face_me_placements(&self) -> Vec<(Id, DVec3, f64)> {
        self.instances
            .iter()
            .filter(|(_, i)| !i.hidden && self.definitions.get(&i.def).is_some_and(|d| d.face_me))
            .map(|(id, i)| {
                let f = i.transform.transform_vector3(DVec3::NEG_Y);
                (*id, i.transform.w_axis.truncate(), f.y.atan2(f.x))
            })
            .collect()
    }

    /// A copy with every face-me figure turned to face `eye` (for renders).
    /// None when there are none.
    pub fn facing(&self, eye: DVec3) -> Option<Model> {
        let figs = self.face_me_placements();
        if figs.is_empty() {
            return None;
        }
        let mut m = self.clone();
        for (id, pivot, now) in figs {
            let to = eye - pivot;
            if to.x.hypot(to.y) < 1e-9 {
                continue;
            }
            let turn = to.y.atan2(to.x) - now;
            let r = DMat4::from_translation(pivot) * DMat4::from_rotation_z(turn) * DMat4::from_translation(-pivot);
            if let Some(i) = m.instances.get_mut(&id) {
                i.transform = r * i.transform;
            }
        }
        Some(m)
    }

    pub fn world_faces(&self) -> Vec<WFace> {
        let mut out = Vec::new();
        if self.over_corner_budget() {
            return out;
        }
        self.collect_faces(self, DMat4::IDENTITY, None, None, None, &Default::default(), &mut out, 0, None);
        out
    }

    /// Part of `world_faces`: one chunk (see `Only`). A chunk of a scene delta is not checked against the corner budget
    /// here (that walks every face, and a delta draws hundreds of chunks): the delta checks the model once.
    pub fn world_faces_of(&self, only: Only) -> Vec<WFace> {
        let mut out = Vec::new();
        if whole_pass(Some(only)) && self.over_corner_budget() {
            return out;
        }
        self.collect_faces(self, DMat4::IDENTITY, None, None, None, &Default::default(), &mut out, 0, Some(only));
        out
    }

    /// What a component definition draws, in its own coordinates (the placement's transform not applied), with every
    /// placement inside it expanded: what each copy of it adds to `world_faces` (#33, instancing). `owner` is `Some(0)`.
    pub(crate) fn definition_faces(root: &Model, def: &Definition) -> Vec<WFace> {
        let mut out = Vec::new();
        def.model.collect_faces(root, DMat4::IDENTITY, Some(0), None, None, &Default::default(), &mut out, 1, None);
        out
    }

    /// The same for edges (see `definition_faces`).
    pub(crate) fn definition_edges(root: &Model, def: &Definition) -> Vec<WEdge> {
        let mut out = Vec::new();
        def.model.collect_edges(root, DMat4::IDENTITY, Some(0), &Default::default(), &std::sync::Arc::from(vec![0]), None, &mut out, 1, None);
        out
    }

    /// Part of `world_edges`: one chunk (see `Only`).
    pub fn world_edges_of(&self, only: Only) -> Vec<WEdge> {
        let mut out = Vec::new();
        if whole_pass(Some(only)) && self.over_corner_budget() {
            return out;
        }
        self.collect_edges(self, DMat4::IDENTITY, None, &Default::default(), &std::sync::Arc::from(Vec::new()), None, &mut out, 0, Some(only));
        out
    }

    /// Which edges a visible face uses (what `world_edges` works out first).
    pub fn edge_use(&self) -> EdgeUse {
        // the faces' edges are listed in chunks on every core (a group's visibility is worked out once per chunk), then
        // folded into the table in face order: an edge is used if any visible face uses it, which order does not change (#31)
        let faces: Vec<&crate::model::Face> = self.faces.values().collect();
        let lists: Vec<Vec<((Id, Id), bool)>> = crate::par::map_chunks(&faces, 4096, |_, fs| {
            let mut seen: HashMap<Option<Id>, bool> = HashMap::new();
            let mut out = Vec::with_capacity(fs.len() * 4);
            for f in fs {
                let vis = !f.hidden && *seen.entry(f.group).or_insert_with(|| self.group_visible(f.group));
                for l in f.loops() {
                    for (a, b) in crate::model::pairs(l) {
                        out.push(((a.min(b), a.max(b)), vis));
                    }
                }
            }
            out
        });
        let mut used: EdgeUse = HashMap::with_capacity(lists.iter().map(|l| l.len()).sum::<usize>() / 2);
        for list in lists {
            for (k, vis) in list {
                *used.entry(k).or_insert(false) |= vis;
            }
        }
        used
    }

    pub(crate) fn placed_loop(&self, vertices: &[Id], t: DMat4, mirrored: bool) -> Vec<DVec3> {
        let mut points: Vec<_> = vertices.iter().map(|id| t.transform_point3(self.p(*id))).collect();
        // A reflection changes handedness, but preserves the front of the face.
        if mirrored {
            points.reverse();
        }
        points
    }

    /// A component's own size (its definition's bounds), for Dynamic
    /// Component lengths.
    fn def_size(root: &Model, def: &crate::model::Definition) -> DVec3 {
        let mut fs = Vec::new();
        def.model.collect_faces(root, DMat4::IDENTITY, Some(0), None, None, &Default::default(), &mut fs, 1, None);
        let mut it = fs.iter().flat_map(|f| f.outer.iter());
        let Some(first) = it.next() else { return DVec3::ZERO };
        let (lo, hi) = it.fold((*first, *first), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        hi - lo
    }

    /// Where a placement's copies sit (none when a Dynamic Component hides it): what bounds work from.
    // PATCH Axiordos (ver VENDORED.md): `pub` para as cópias dinâmicas da checagem de coordenadas do modelo livre
    pub fn placement_transforms(root: &Model, inst: &crate::model::Instance, def: &crate::model::Definition) -> Vec<DMat4> {
        let d = Self::placement(root, inst, def, &Default::default());
        if d.hidden { Vec::new() } else { d.placements }
    }

    /// How a placement draws (copies, stretch, fill, hidden), Dynamic
    /// Component attributes worked out.
    fn placement(root: &Model, inst: &crate::model::Instance, def: &crate::model::Definition, scope: &BTreeMap<String, f64>) -> crate::dynamic::Draw {
        let has = !inst.attrs.is_empty() || !def.attrs.is_empty();
        let size = if has { Self::def_size(root, def) } else { DVec3::ZERO };
        crate::dynamic::draw(root, inst, Some(def), size, scope)
    }

    /// `root` holds the definitions: components inside components are looked
    /// up there, not in the definition's own (empty) table.
    ///
    /// `inh` is the innermost tagged owner around this model (see `WFace::cut`), passed down into components.
    #[allow(clippy::too_many_arguments)]
    fn collect_faces(&self, root: &Model, t: DMat4, owner: Option<Id>, fill: Option<[f32; 3]>, inh: Option<&(Id, std::sync::Arc<str>)>, scope: &BTreeMap<String, f64>, out: &mut Vec<WFace>, depth: usize, only: Option<Only>) {
        // a second line behind the checks at import, open and every command: a model that nests too deep, loops or
        // expands to more than the limit still draws (what fits), it never overflows the stack or the memory
        if depth > crate::nesting::MAX_NEST {
            return;
        }
        let mirrored = t.determinant() < 0.0;
        let faces: Box<dyn Iterator<Item = (&Id, &crate::model::Face)> + '_> = match only {
            None | Some(Only::Except(_)) => Box::new(self.faces.iter()),
            Some(Only::Faces(lo, hi)) => Box::new(self.faces.range(lo..hi)),
            Some(_) => Box::new(std::iter::empty()),
        };
        // One face, in world space. It reads the model and nothing else (the group's tag is looked up once per group by whoever
        // calls, in `by_group`), so the faces are made in chunks on every core and joined in order (#31).
        let one = |by_group: &mut HashMap<Option<Id>, Option<(Id, std::sync::Arc<str>)>>, id: Id, f: &crate::model::Face| -> Option<WFace> {
            if f.hidden || !self.group_visible(f.group) {
                return None;
            }
            let tp = |vertices: &[Id]| self.placed_loop(vertices, t, mirrored);
            let outer = tp(&f.outer);
            let normal = geom::newell(&outer);
            // the innermost tagged owner: the face's group (or one around it) here, else what is around this model
            let tagged = by_group
                .entry(f.group)
                .or_insert_with(|| self.tagged_group(f.group).map(|(g, tag)| (owner.unwrap_or(g), tag)).or_else(|| inh.cloned()))
                .clone();
            let (cut, tag) = match tagged {
                Some((c, tag)) => (c, Some(tag)),
                None => (if owner.is_none() { f.group.unwrap_or(id) } else { owner.unwrap_or(id) }, None),
            };
            // corner coordinates follow the loops, reversed with them when a placement mirrors
            let uv = f.uv.as_ref().filter(|u| u.fits(f)).map(|u| {
                let fix = |v: &Vec<[f32; 2]>| {
                    let mut v = v.clone();
                    if mirrored {
                        v.reverse();
                    }
                    v
                };
                (fix(&u.outer), u.holes.iter().map(fix).collect())
            });
            let uv2 = f.uv2.as_ref().filter(|u| u.fits(f)).map(|u| {
                let fix = |v: &Vec<[f32; 2]>| {
                    let mut v = v.clone();
                    if mirrored {
                        v.reverse();
                    }
                    v
                };
                (fix(&u.outer), u.holes.iter().map(fix).collect())
            });
            let vcol = f.vcol.as_ref().filter(|u| u.fits(f)).map(|u| {
                let fix = |v: &Vec<[f32; 4]>| {
                    let mut v = v.clone();
                    if mirrored {
                        v.reverse();
                    }
                    v
                };
                (fix(&u.outer), u.holes.iter().map(fix).collect())
            });
            Some(WFace {
                uv,
                uv2,
                vcol,
                cut,
                tag,
                owner: owner.unwrap_or(id),
                group: if owner.is_none() { f.group } else { None },
                face: owner.is_none().then_some(id),
                holes: f.holes.iter().map(|h| tp(h)).collect(),
                outer,
                normal,
                color: f.material.as_ref().and_then(|m| self.materials.get(m)).map(|m| m.color).or(fill),
                material: f.material.clone(),
                place: if owner.is_none() { f.tex.clone() } else { None },
            })
        };
        let items: Vec<(&Id, &crate::model::Face)> = faces.collect();
        let made: Vec<Vec<WFace>> = crate::par::map_chunks(&items, 1024, |_, its| {
            let mut by_group: HashMap<Option<Id>, Option<(Id, std::sync::Arc<str>)>> = HashMap::new();
            its.iter().filter_map(|&(&id, f)| one(&mut by_group, id, f)).collect()
        });
        for list in made {
            for wf in list {
                if out.len() >= crate::nesting::MAX_EXPANDED {
                    return;
                }
                out.push(wf);
            }
        }
        let insts: Box<dyn Iterator<Item = (&Id, &Instance)> + '_> = match only {
            None => Box::new(self.instances.iter()),
            Some(Only::Except(skip)) => Box::new(self.instances.iter().filter(move |(id, _)| !skip.contains(*id))),
            Some(Only::Inst(i)) => Box::new(self.instances.get_key_value(&i).into_iter()),
            Some(_) => Box::new(std::iter::empty()),
        };
        // At the top, when everything fits (so nothing is cut off at the limit), each copy of each component is expanded on
        // its own on every core, and the copies are joined in the order the placements are in (#31).
        let fan_out = depth == 0 && whole_pass(only) && crate::par::threads() > 1 && self.instances.len() >= 8 && self.expanded_count().is_ok_and(|n| n <= crate::nesting::MAX_EXPANDED);
        let mut jobs: Vec<(&Definition, crate::dynamic::Draw, Id, Option<[f32; 3]>, Option<(Id, std::sync::Arc<str>)>)> = Vec::new();
        for (&iid, inst) in insts {
            if inst.hidden || !self.tag_visible(&inst.tag) || !self.group_visible(inst.parent) {
                continue;
            }
            if let Some(def) = root.definitions.get(&inst.def).or_else(|| self.definitions.get(&inst.def)) {
                let d = Self::placement(root, inst, def, scope);
                if d.hidden {
                    continue;
                }
                // the placement's own tag, else a tagged group around it here, else what is around this model
                let here = owner.unwrap_or(iid);
                let tagged: Option<(Id, std::sync::Arc<str>)> = match &inst.tag {
                    Some(tag) => Some((here, std::sync::Arc::from(tag.as_str()))),
                    None => self.tagged_group(inst.parent).map(|(g, tag)| (owner.unwrap_or(g), tag)).or_else(|| inh.cloned()),
                };
                if fan_out {
                    jobs.push((def, d, here, fill, tagged));
                    continue;
                }
                for p in &d.placements {
                    def.model.collect_faces(root, t * *p, Some(here), d.color.or(fill), tagged.as_ref(), &d.scope, out, depth + 1, None);
                    if out.len() >= crate::nesting::MAX_EXPANDED {
                        return;
                    }
                }
            }
        }
        if !jobs.is_empty() {
            let flat: Vec<(usize, usize)> = jobs.iter().enumerate().flat_map(|(j, jb)| (0..jb.1.placements.len()).map(move |p| (j, p))).collect();
            let made: Vec<Vec<WFace>> = crate::par::map_chunks(&flat, 16, |_, ps| {
                let mut o = Vec::new();
                for &(j, p) in ps {
                    let (def, d, here, fill, tagged) = &jobs[j];
                    def.model.collect_faces(root, t * d.placements[p], Some(*here), d.color.or(*fill), tagged.as_ref(), &d.scope, &mut o, depth + 1, None);
                }
                o
            });
            for list in made {
                out.extend(list);
            }
        }
    }

    /// The nearest tagged group, from `g` outward, with its tag.
    fn tagged_group(&self, mut g: Option<Id>) -> Option<(Id, std::sync::Arc<str>)> {
        for _ in 0..crate::nesting::MAX_NEST {
            let id = g?;
            let grp = self.groups.get(&id)?;
            if let Some(t) = &grp.tag {
                return Some((id, std::sync::Arc::from(t.as_str())));
            }
            g = grp.parent;
        }
        None
    }

    /// The tag of a group, or of the nearest group around it that has one.
    pub(crate) fn group_tag(&self, mut g: Option<Id>) -> Option<String> {
        for _ in 0..crate::nesting::MAX_NEST {
            let grp = self.groups.get(&g?)?;
            if grp.tag.is_some() {
                return grp.tag.clone();
            }
            g = grp.parent;
        }
        None
    }

    pub fn world_edges(&self) -> Vec<WEdge> {
        let mut out = Vec::new();
        if self.over_corner_budget() {
            return out;
        }
        self.collect_edges(self, DMat4::IDENTITY, None, &Default::default(), &std::sync::Arc::from(Vec::new()), None, &mut out, 0, None);
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_edges(&self, root: &Model, t: DMat4, owner: Option<Id>, scope: &BTreeMap<String, f64>, path: &std::sync::Arc<[Id]>, itag: Option<&str>, out: &mut Vec<WEdge>, depth: usize, only: Option<Only>) {
        if depth > crate::nesting::MAX_NEST {
            return;
        }
        // an edge shows if it isn't hidden and something visible uses it (or it's a free line)
        let own_use;
        let (used, edges): (&EdgeUse, Box<dyn Iterator<Item = (&Id, &crate::model::Edge)> + '_>) = match only {
            None | Some(Only::Except(_)) => {
                own_use = self.edge_use();
                (&own_use, Box::new(self.edges.iter()))
            }
            Some(Only::Edges(lo, hi, u)) => (u, Box::new(self.edges.range(lo..hi))),
            Some(_) => {
                own_use = EdgeUse::new();
                (&own_use, Box::new(std::iter::empty()))
            }
        };
        // the edges are made in chunks on every core and joined in order (#31)
        let items: Vec<(&Id, &crate::model::Edge)> = edges.collect();
        let made: Vec<Vec<WEdge>> = crate::par::map_chunks(&items, 2048, |_, its| {
            its.iter()
                .filter_map(|&(&id, e)| {
                    let k = (e.a.min(e.b), e.a.max(e.b));
                    let visible = used.get(&k).copied().unwrap_or(self.group_visible(e.group));
                    if e.hidden || !visible {
                        return None;
                    }
                    Some(WEdge {
                        owner: owner.unwrap_or(id),
                        a: t.transform_point3(self.p(e.a)),
                        b: t.transform_point3(self.p(e.b)),
                        soft: e.soft,
                        path: path.clone(),
                        v: [e.a, e.b],
                        tag: self.group_tag(e.group).or_else(|| itag.map(str::to_string)),
                    })
                })
                .collect()
        });
        for list in made {
            for we in list {
                if out.len() >= crate::nesting::MAX_EXPANDED {
                    return;
                }
                out.push(we);
            }
        }
        let insts: Box<dyn Iterator<Item = (&Id, &Instance)> + '_> = match only {
            None => Box::new(self.instances.iter()),
            Some(Only::Except(skip)) => Box::new(self.instances.iter().filter(move |(id, _)| !skip.contains(*id))),
            Some(Only::Inst(i)) => Box::new(self.instances.get_key_value(&i).into_iter()),
            Some(_) => Box::new(std::iter::empty()),
        };
        let fan_out = depth == 0 && whole_pass(only) && crate::par::threads() > 1 && self.instances.len() >= 8 && self.expanded_count().is_ok_and(|n| n <= crate::nesting::MAX_EXPANDED);
        let mut jobs: Vec<(&Definition, crate::dynamic::Draw, Id, std::sync::Arc<[Id]>)> = Vec::new();
        for (&iid, inst) in insts {
            if inst.hidden || !self.tag_visible(&inst.tag) || !self.group_visible(inst.parent) {
                continue;
            }
            if let Some(def) = root.definitions.get(&inst.def).or_else(|| self.definitions.get(&inst.def)) {
                let d = Self::placement(root, inst, def, scope);
                if d.hidden {
                    continue;
                }
                let inner: std::sync::Arc<[Id]> = path.iter().copied().chain(std::iter::once(iid)).collect();
                if fan_out {
                    jobs.push((def, d, iid, inner));
                    continue;
                }
                for p in &d.placements {
                    def.model.collect_edges(root, t * *p, Some(owner.unwrap_or(iid)), &d.scope, &inner, inst.tag.as_deref().or(itag), out, depth + 1, None);
                    if out.len() >= crate::nesting::MAX_EXPANDED {
                        return;
                    }
                }
            }
        }
        if !jobs.is_empty() {
            let flat: Vec<(usize, usize)> = jobs.iter().enumerate().flat_map(|(j, jb)| (0..jb.1.placements.len()).map(move |p| (j, p))).collect();
            let made: Vec<Vec<WEdge>> = crate::par::map_chunks(&flat, 16, |_, ps| {
                let mut o = Vec::new();
                for &(j, p) in ps {
                    let (def, d, iid, inner) = &jobs[j];
                    let inst_tag = self.instances.get(iid).and_then(|i| i.tag.as_deref()).or(itag);
                    def.model.collect_edges(root, t * d.placements[p], Some(owner.unwrap_or(*iid)), &d.scope, inner, inst_tag, &mut o, depth + 1, None);
                }
                o
            });
            for list in made {
                out.extend(list);
            }
        }
    }

    /// Bounds of everything, components included.
    /// A material by name, here or in any component definition.
    pub fn find_material(&self, name: &str) -> Option<&crate::model::Material> {
        self.materials.get(name).or_else(|| self.definitions.values().find_map(|d| d.model.find_material(name)))
    }

    pub fn world_bounds(&self) -> Option<(DVec3, DVec3)> {
        let mut it = self.world_faces().into_iter().flat_map(|f| f.outer).chain(self.world_edges().into_iter().flat_map(|e| [e.a, e.b]));
        let first = it.next()?;
        Some(it.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
    }

    // ----- components -------------------------------------------------------

    /// Turn faces (or a group) into a component and put one instance where
    /// they were. The component's origin is its bounding-box min corner.
    pub fn make_component(&mut self, ids: &[Id], name: String) -> Result<Id> {
        let faces = self.faces_of(ids)?;
        if faces.is_empty() {
            bail!("nothing to make a component from");
        }
        let verts: BTreeSet<Id> = faces.iter().flat_map(|f| self.faces[f].loops().flatten().copied().collect::<Vec<_>>()).collect();
        let lo = verts.iter().map(|v| self.p(*v)).fold(DVec3::splat(f64::MAX), |a, p| a.min(p));
        let mut def = Model::default();
        let mut map: HashMap<Id, Id> = HashMap::new();
        let mut look = crate::model::Lookup::default();
        for v in &verts {
            map.insert(*v, def.vertex_with(self.p(*v) - lo, None, &mut look)?);
        }
        for f in &faces {
            let face = &self.faces[f];
            let outer = face.outer.iter().map(|v| map[v]).collect();
            let holes = face.holes.iter().map(|h| h.iter().map(|v| map[v]).collect()).collect();
            if let Some(m) = &face.material {
                if let Some(mat) = self.materials.get(m) {
                    def.materials.insert(m.clone(), mat.clone());
                }
            }
            def.insert_face_with(Face { outer, holes, material: face.material.clone(), ..Default::default() }, &mut look);
        }
        // carry soft edges over
        for e in self.edges.values() {
            if e.soft {
                if let (Some(&a), Some(&b)) = (map.get(&e.a), map.get(&e.b)) {
                    if let Some(id) = def.find_edge_with(a, b, &mut look) {
                        def.edges.get_mut(&id).unwrap().soft = true;
                    }
                }
            }
        }
        // remove the originals (and the group, if a whole group was converted)
        for f in &faces {
            self.faces.remove(f);
        }
        for id in ids {
            if self.groups.contains_key(id) {
                self.delete(&[*id])?;
            }
        }
        // the lines the remaining faces still use stay: found once, not by searching every face for every line
        self.check_deadline()?;
        let mut used: std::collections::HashSet<(Id, Id)> = std::collections::HashSet::new();
        for f in self.faces.values() {
            for l in f.loops() {
                used.extend(crate::model::pairs(l).map(|(a, b)| (a.min(b), a.max(b))));
            }
        }
        self.edges.retain(|_, e| !(verts.contains(&e.a) && verts.contains(&e.b)) || used.contains(&(e.a.min(e.b), e.a.max(e.b))));
        self.check_deadline()?;
        self.gc();
        let did = self.new_id();
        self.definitions.insert(did, Definition { name: name.clone(), model: std::sync::Arc::new(def), attrs: Default::default(), source: None, cuts: false, face_me: false });
        let inst = self.place(did, lo, 0.0, None)?;
        Ok(inst)
    }

    pub fn find_definition(&self, key: &str) -> Option<Id> {
        key.parse::<Id>().ok().filter(|id| self.definitions.contains_key(id)).or_else(|| {
            self.definitions.iter().find(|(_, d)| d.name.eq_ignore_ascii_case(key)).map(|(&k, _)| k)
        })
    }

    pub fn place(&mut self, def: Id, at: DVec3, rotate_deg: f64, name: Option<String>) -> Result<Id> {
        self.place_at(def, at, rotate_deg, name, false, 0.0)
    }

    /// `place`, optionally with the middle of the component's footprint (its box's centre, at its lowest point) on
    /// `at` instead of its origin, and tipped up along its own red axis by `tilt_deg` about that point.
    pub fn place_at(&mut self, def: Id, at: DVec3, rotate_deg: f64, name: Option<String>, center: bool, tilt_deg: f64) -> Result<Id> {
        let d = self.definitions.get(&def).ok_or_else(|| anyhow!("no component {def}"))?;
        let name = name.unwrap_or_else(|| d.name.clone());
        let mut t = DMat4::from_translation(at) * DMat4::from_rotation_z(rotate_deg.to_radians());
        if tilt_deg != 0.0 {
            t *= DMat4::from_rotation_y(-tilt_deg.to_radians());
        }
        if center {
            if let Some((lo, hi)) = d.model.bounds() {
                t *= DMat4::from_translation(-DVec3::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, lo.z));
            }
        }
        let id = self.new_id();
        self.instances.insert(id, Instance { parent: self.active_group, def, name, transform: t, tag: None, hidden: false, attrs: Default::default() });
        Ok(id)
    }

    /// Many placements of one component in one go (the Scatter plugin): each spot has a point, an optional `up`
    /// (the way the component's blue axis points: a surface normal), a turn about that up in degrees, and a scale.
    /// With `center` each sits by the middle of its footprint, as in `place_at`. Returns the new placements.
    pub fn place_many(&mut self, def: Id, spots: &[(DVec3, Option<DVec3>, f64, f64)], center: bool) -> Result<Vec<Id>> {
        let d = self.definitions.get(&def).ok_or_else(|| anyhow!("no component {def}"))?;
        let name = d.name.clone();
        let mid = if center {
            d.model.bounds().map(|(lo, hi)| DVec3::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, lo.z))
        } else {
            None
        };
        let mut out = Vec::with_capacity(spots.len());
        for &(at, up, rotate_deg, scale) in spots {
            let mut t = DMat4::from_translation(at);
            if let Some(u) = up.map(|u| u.normalize_or_zero()).filter(|u| *u != DVec3::ZERO) {
                t *= DMat4::from_quat(glam::DQuat::from_rotation_arc(DVec3::Z, u));
            }
            t *= DMat4::from_rotation_z(rotate_deg.to_radians()) * DMat4::from_scale(DVec3::splat(scale));
            if let Some(m) = mid {
                t *= DMat4::from_translation(-m);
            }
            let id = self.new_id();
            self.instances.insert(id, Instance { parent: self.active_group, def, name: name.clone(), transform: t, tag: None, hidden: false, attrs: Default::default() });
            out.push(id);
        }
        Ok(out)
    }

    /// Replace an instance with plain geometry (in a new group).
    pub fn explode(&mut self, inst: Id) -> Result<Id> {
        let i = self.instances.remove(&inst).ok_or_else(|| anyhow!("{inst} is not a component"))?;
        let def = self.definitions[&i.def].model.clone();
        let gid = self.new_id();
        self.groups.insert(gid, Group { name: i.name.clone(), ..Default::default() });
        let mut map: HashMap<Id, Id> = HashMap::new();
        // one lookup of the edges by their ends (a search of every edge for each of the component's made this quadratic)
        let mut look = crate::model::Lookup::default();
        for (&k, v) in &def.vertices {
            self.check_deadline()?;
            let id = self.new_id();
            self.vertices.insert(id, crate::model::Vertex { p: i.transform.transform_point3(v.p), group: Some(gid) });
            map.insert(k, id);
        }
        for e in def.edges.values() {
            self.check_deadline()?;
            let id = self.edge_with(map[&e.a], map[&e.b], &mut look);
            let ne = self.edges.get_mut(&id).unwrap();
            ne.soft = e.soft;
            ne.seam = e.seam;
        }
        let mirror = i.transform.determinant() < 0.0;
        for f in def.faces.values() {
            self.check_deadline()?;
            let mut nf = Face {
                outer: f.outer.iter().map(|v| map[v]).collect(),
                holes: f.holes.iter().map(|h| h.iter().map(|v| map[v]).collect()).collect(),
                material: f.material.clone(),
                group: Some(gid),
                hidden: false,
                tex: None,
                uv: f.uv.clone(),
                vcol: f.vcol.clone(),
                uv2: f.uv2.clone(),
            };
            if mirror {
                nf.reverse();
            }
            if let Some(m) = &f.material {
                if let Some(dm) = def.materials.get(m) {
                    self.materials.entry(m.clone()).or_insert_with(|| dm.clone());
                }
            }
            self.insert_face_with(nf, &mut look);
        }
        Ok(gid)
    }

    // ----- visibility -------------------------------------------------------

    pub fn set_hidden(&mut self, ids: &[Id], hidden: bool) -> Result<()> {
        for id in ids {
            if let Some(f) = self.faces.get_mut(id) {
                f.hidden = hidden;
            } else if let Some(e) = self.edges.get_mut(id) {
                e.hidden = hidden;
            } else if let Some(g) = self.groups.get_mut(id) {
                g.hidden = hidden;
            } else if let Some(i) = self.instances.get_mut(id) {
                i.hidden = hidden;
            } else {
                bail!("no entity {id}");
            }
        }
        Ok(())
    }

    /// Show a saved scene's tags and what it hides or shows alone (its camera, style and section are the caller's):
    /// `show_view`, and the web page export's one picture per scene.
    pub fn apply_view(&mut self, v: &crate::model::View) {
        if let Some(tags) = &v.tags {
            for (t, on) in tags {
                self.tags.insert(t.clone(), *on);
            }
        }
        // a list from a file that names nothing left (empty, or every id gone) would hide the whole model:
        // such a scene shows as an ordinary one
        let only: Option<Vec<Id>> = v.only.as_ref().map(|o| o.iter().copied().filter(|id| self.faces.contains_key(id) || self.edges.contains_key(id) || self.groups.contains_key(id) || self.instances.contains_key(id)).collect()).filter(|o: &Vec<Id>| !o.is_empty());
        if let Some(only) = &only {
            self.show_only(only);
        } else if let Some(hidden) = &v.hidden {
            let h: std::collections::BTreeSet<Id> = hidden.iter().copied().collect();
            for (id, g) in self.groups.iter_mut() {
                g.hidden = h.contains(id);
            }
            for (id, i) in self.instances.iter_mut() {
                i.hidden = h.contains(id);
            }
            for (id, f) in self.faces.iter_mut() {
                f.hidden = h.contains(id);
            }
            // lines: a scene saved before lines were remembered lists none, so they all show again (a
            // "show only" scene shown before it may have hidden them)
            for (id, e) in self.edges.iter_mut() {
                e.hidden = h.contains(id);
            }
        }
    }

    /// Show what `only` names (with what it sits inside and what sits inside it, and the edges of the faces it
    /// names) and hide everything else: a scene that shows just some things (#229). Ids that are gone are skipped.
    pub fn show_only(&mut self, only: &[Id]) {
        let named: BTreeSet<Id> = only.iter().copied().collect();
        // groups shown because something named is inside them (or they are named)
        let mut up: BTreeSet<Id> = BTreeSet::new();
        let owner = |m: &Model, id: Id| -> Option<Id> {
            m.faces.get(&id).map(|f| f.group).or_else(|| m.edges.get(&id).map(|e| e.group)).or_else(|| m.groups.get(&id).map(|g| g.parent)).or_else(|| m.instances.get(&id).map(|i| i.parent)).flatten()
        };
        for &id in &named {
            up.extend(self.ancestors(owner(self, id)));
        }
        // inside a named group (at any depth): shown with it
        let within = |m: &Model, g: Option<Id>| m.ancestors(g).iter().any(|a| named.contains(a));
        let face_edges: BTreeSet<(Id, Id)> = named
            .iter()
            .filter_map(|id| self.faces.get(id))
            .flat_map(|f| f.loops().flat_map(|l| crate::model::pairs(l).map(|(a, b)| (a.min(b), a.max(b))).collect::<Vec<_>>()).collect::<Vec<_>>())
            .collect();
        let gh: Vec<(Id, bool)> = self.groups.iter().map(|(&id, g)| (id, !(named.contains(&id) || up.contains(&id) || within(self, g.parent)))).collect();
        let ih: Vec<(Id, bool)> = self.instances.iter().map(|(&id, i)| (id, !(named.contains(&id) || within(self, i.parent)))).collect();
        let fh: Vec<(Id, bool)> = self.faces.iter().map(|(&id, f)| (id, !(named.contains(&id) || within(self, f.group)))).collect();
        let eh: Vec<(Id, bool)> = self.edges.iter().map(|(&id, e)| (id, !(named.contains(&id) || within(self, e.group) || face_edges.contains(&(e.a.min(e.b), e.a.max(e.b)))))).collect();
        for (id, h) in gh {
            self.groups.get_mut(&id).unwrap().hidden = h;
        }
        for (id, h) in ih {
            self.instances.get_mut(&id).unwrap().hidden = h;
        }
        for (id, h) in fh {
            self.faces.get_mut(&id).unwrap().hidden = h;
        }
        for (id, h) in eh {
            self.edges.get_mut(&id).unwrap().hidden = h;
        }
    }

    pub fn unhide_all(&mut self) {
        self.faces.values_mut().for_each(|f| f.hidden = false);
        self.edges.values_mut().for_each(|e| e.hidden = false);
        self.groups.values_mut().for_each(|g| g.hidden = false);
        self.instances.values_mut().for_each(|i| i.hidden = false);
    }

    pub fn set_tag(&mut self, ids: &[Id], tag: Option<String>) -> Result<()> {
        if let Some(t) = &tag {
            self.tags.entry(t.clone()).or_insert(true);
        }
        for id in ids {
            if let Some(g) = self.groups.get_mut(id) {
                g.tag = tag.clone();
            } else if let Some(i) = self.instances.get_mut(id) {
                i.tag = tag.clone();
            } else {
                bail!("tags go on groups and components ({id} is neither)");
            }
        }
        Ok(())
    }

    pub fn soften(&mut self, ids: &[Id], soft: bool) -> Result<usize> {
        let mut n = 0;
        let mut look = crate::model::Lookup::default();
        // each id once, in the order given (a repeated id would only repeat the work)
        let mut seen: std::collections::HashSet<Id> = std::collections::HashSet::new();
        let ids: Vec<Id> = ids.iter().copied().filter(|id| seen.insert(*id)).collect();
        let mut groups: std::collections::HashSet<Id> = std::collections::HashSet::new();
        for id in &ids {
            if let Some(e) = self.edges.get_mut(id) {
                e.soft = soft;
                n += 1;
            } else if let Some(f) = self.faces.get(id).cloned() {
                // a face: soften its edges shared with coplanar neighbours
                for l in f.loops() {
                    for (a, b) in crate::model::pairs(l) {
                        if let Some(e) = self.find_edge_with(a, b, &mut look) {
                            self.edges.get_mut(&e).unwrap().soft = soft;
                            n += 1;
                        }
                    }
                }
            } else if self.groups.contains_key(id) {
                groups.insert(*id);
            } else {
                bail!("{id} is not an edge, face or group");
            }
        }
        if !groups.is_empty() {
            // groups: every face inside them, nested groups too ("soften the box" when the box is a group), found in one pass
            let mut inside_of: std::collections::HashMap<Option<Id>, bool> = std::collections::HashMap::new();
            let faces: Vec<Id> = self
                .faces
                .iter()
                .filter(|(_, f)| *inside_of.entry(f.group).or_insert_with(|| self.ancestors(f.group).iter().any(|a| groups.contains(a))))
                .map(|(&k, _)| k)
                .collect();
            n += self.soften(&faces, soft)?;
        }
        Ok(n)
    }

    /// Whether any edge (in a component too) has its own drawing style: the file then needs the newer format, so an
    /// older build can't open it and quietly drop them.
    pub fn has_edge_styles(&self) -> bool {
        self.definitions.values().any(|d| d.model.has_edge_styles())
    }

    /// Soften every edge that lies between two coplanar faces (cleans up
    /// imported streets and split walls).
    pub fn soften_coplanar(&mut self) -> usize {
        // which faces use each edge, worked out once (a scan of every face per edge would grow with the square)
        let mut users: std::collections::HashMap<(Id, Id), Vec<Id>> = std::collections::HashMap::new();
        for (&fid, f) in &self.faces {
            for l in f.loops() {
                for (a, b) in crate::model::pairs(l) {
                    let u = users.entry((a.min(b), a.max(b))).or_default();
                    if u.last() != Some(&fid) {
                        u.push(fid);
                    }
                }
            }
        }
        let keys: Vec<(Id, Id, Id)> = self.edges.iter().map(|(&k, e)| (k, e.a, e.b)).collect();
        // the angle test of each edge on any core (it only reads); the edges are softened here, in edge order (#31)
        let flat: Vec<bool> = {
            let this = &*self;
            crate::par::map(&keys, 2048, |&(_, a, b)| match users.get(&(a.min(b), a.max(b))) {
                Some(fs) => fs.len() == 2 && this.normal(fs[0]).dot(this.normal(fs[1])) > 1.0 - 1e-6,
                None => false,
            })
        };
        let mut n = 0;
        for ((k, _, _), yes) in keys.into_iter().zip(flat) {
            if yes {
                self.edges.get_mut(&k).unwrap().soft = true;
                n += 1;
            }
        }
        n
    }
}
