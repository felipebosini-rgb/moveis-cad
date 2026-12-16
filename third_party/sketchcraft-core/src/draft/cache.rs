//! Mundo do modelo compartilhado entre desenhos (cópia podada, ver VENDORED.md).
//!
//! Cópia de `core/src/draft/cache.rs` (commit 93a7114, MIT, Jason Sutter). Ficou só o `World`: faces, arestas e
//! triângulos do mundo, calculados uma vez. O cache de desenhos (`Drawings`), o de hachuras (`HatchCache`) e o
//! `hatch_on_sheet` saíram (dependem de `hatch`, `drafting`, `layout`). Os comentários do upstream são mantidos.

use crate::model::Model;
use glam::DVec3;

/// A model's faces, edges and triangles in world space, worked out once (on first use) and shared by every drawing
/// that has it in its pens: all viewports of a set or a page, and the kept drawings until the next change to the
/// model (`Drawings::world`). Each drawing used to expand every component placement again.
#[derive(Default)]
pub struct World {
    faces: std::sync::OnceLock<Vec<crate::components::WFace>>,
    edges: std::sync::OnceLock<Vec<crate::components::WEdge>>,
    tris: std::sync::OnceLock<Vec<[DVec3; 3]>>,
}

impl std::fmt::Debug for World {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "World")
    }
}

impl World {
    pub fn faces(&self, m: &Model) -> &[crate::components::WFace] {
        self.faces.get_or_init(|| m.world_faces())
    }
    pub fn edges(&self, m: &Model) -> &[crate::components::WEdge] {
        self.edges.get_or_init(|| m.world_edges())
    }
    pub fn tris(&self, m: &Model) -> &[[DVec3; 3]] {
        self.tris.get_or_init(|| World::triangles(self.faces(m)))
    }
    /// Faces as triangles (faces with no normal left out).
    pub fn triangles(faces: &[crate::components::WFace]) -> Vec<[DVec3; 3]> {
        faces.iter().filter(|f| f.normal.length_squared() >= 1e-18).flat_map(|f| crate::geom::triangulate(&f.outer, &f.holes, f.normal)).collect()
    }
}

// ---- hatches ----------------------------------------------------------------------------------------------

/// Generated hatches, by region and `HatchUse` (design §3.3: "cached per (region hash, HatchUse)"). The region is
/// its rings on the page (paper mm), so the same wall drawn again in the same place reuses its lines.

// PATCH Axiordos (ver VENDORED.md, patch 10): um mundo já pronto, com os triângulos e as arestas dados. Entra pelo
// `Pens.world` sem um `Model` do SketchCraft: a cena do Axiordos não vira `Model`, porque a geometria "grudenta"
// juntaria faces de chapas encostadas. As faces (`faces`) ficam por calcular; o `hidden` não as usa.
impl World {
    pub fn pronto(tris: Vec<[DVec3; 3]>, edges: Vec<crate::components::WEdge>) -> World {
        let mundo = World::default();
        let _ = mundo.tris.set(tris);
        let _ = mundo.edges.set(edges);
        mundo
    }
}
