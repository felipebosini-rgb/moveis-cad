//! A lista de desenho do corte 3D: canetas e linhas do SketchCraft (cópia podada, ver VENDORED.md).
//!
//! Cópia de `core/src/draft/ir.rs` (commit 93a7114, MIT, Jason Sutter). Ficou o que `draft::hidden` usa: as
//! canetas (`Pen`, `Pens`), os segmentos e a procedência das linhas (`Seg`, `Fill`, `EdgeRef`, `Prov`, `PathPrim`),
//! o texto e os grupos (`Role`, `TextPrim`, `Group`), as linhas empacotadas (`Lines`), `Prim` (sem `Image` e
//! `Hatch`, que puxam a crate `image` e o módulo `hatch`) e `clip_line`. Saíram a folha de papel (`Page`, `Doc`,
//! `Cv`), o estilo por tag e por aresta (`for_tag`, `for_cut`, `parse_hex`, do `drafting`), as hachuras, `section`,
//! `pack`, `expanded` e `cull` (não usados pelo `hidden`). Os comentários são do upstream, sem mudança.

use crate::model::Id;
use std::sync::Arc;

pub type Rgb = [u8; 3];

pub const BLACK: Rgb = [26, 26, 31];
pub const WHITE: Rgb = [255, 255, 255];
/// blueprint paper and ink
pub const BP_PAPER: Rgb = [28, 79, 140];
pub const BP_INK: Rgb = [237, 245, 255];
pub const BP_CUT: Rgb = [158, 189, 224];

/// A pen: width in paper millimeters (it never scales with a drawing), color, and
/// a dash pattern in paper millimeters (on, off, on, off...; empty is solid).
#[derive(Clone, Debug, PartialEq)]
pub struct Pen {
    pub w: f64,
    pub rgb: Rgb,
    pub dash: Vec<f64>,
}

impl Pen {
    pub fn new(w: f64, rgb: Rgb) -> Self {
        Pen { w, rgb, dash: Vec::new() }
    }
    pub fn dashed(mut self, dash: &[f64]) -> Self {
        self.dash = dash.to_vec();
        self
    }
}

/// A tabela de canetas padrão (larguras da ISO 128). Sem o estilo por tag e por aresta (saiu com o `drafting`):
/// a caneta de cada linha é a caneta base.
#[derive(Clone, Debug)]
pub struct Pens {
    pub ink: Rgb,
    pub paper: Rgb,
    /// the fill of cut walls
    pub cut_fill: Rgb,
    /// faint stuff: things below the cut, extension lines, hatching
    pub hair: f64,
    /// dimensions, leaders, hidden ("beyond") lines
    pub thin: f64,
    /// visible edges, callout outlines
    pub medium: f64,
    /// cut outlines, title block rules
    pub heavy: f64,
    /// the sheet border
    pub border: f64,
    pub blueprint: bool,
    /// the model's world faces, edges and triangles, worked out once for every drawing that shares these pens (a
    /// sheet set, a page, the kept drawings between changes); None: each drawing works them out
    pub world: Option<std::sync::Arc<super::cache::World>>,
}

impl Pens {
    pub fn new(blueprint: bool) -> Self {
        if blueprint {
            Pens { ink: BP_INK, paper: BP_PAPER, cut_fill: BP_CUT, hair: 0.13, thin: 0.18, medium: 0.25, heavy: 0.35, border: 0.5, blueprint, world: None }
        } else {
            Pens { ink: BLACK, paper: WHITE, cut_fill: [41, 43, 51], hair: 0.13, thin: 0.18, medium: 0.25, heavy: 0.35, border: 0.5, blueprint, world: None }
        }
    }
    /// `m.world_edges()`, shared the same way
    pub fn with_edges<R>(&self, m: &crate::model::Model, f: impl FnOnce(&[crate::components::WEdge]) -> R) -> R {
        match &self.world {
            Some(w) => f(w.edges(m)),
            None => f(&m.world_edges()),
        }
    }
    /// the faces of `m.world_faces()` triangulated (faces with no normal left out), shared the same way
    pub fn with_tris<R>(&self, m: &crate::model::Model, f: impl FnOnce(&[[glam::DVec3; 3]]) -> R) -> R {
        match &self.world {
            Some(w) => f(w.tris(m)),
            None => f(&super::cache::World::triangles(&m.world_faces())),
        }
    }
    /// a lighter ink for what lies below the cut
    pub fn faint(&self) -> Rgb {
        if self.blueprint {
            [191, 214, 242]
        } else {
            [115, 117, 128]
        }
    }
    pub fn ink(&self, w: f64) -> Pen {
        Pen::new(w, self.ink)
    }
}

/// One path segment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    M([f64; 2]),
    L([f64; 2]),
    C([f64; 2], [f64; 2], [f64; 2]),
    Z,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fill {
    pub rgb: Rgb,
    pub even_odd: bool,
}

/// The model edge a span of line work came from.
#[derive(Debug, PartialEq)]
pub struct EdgeRef {
    /// instance ids from the root down (empty: the root model)
    pub path: Vec<Id>,
    /// the edge's two vertex ids
    pub v: [Id; 2],
}

/// A span of a model edge: `t` runs 0 to 1 from the first vertex to the second.
#[derive(Clone, Debug, PartialEq)]
pub struct Prov {
    pub edge: Arc<EdgeRef>,
    pub t: [f32; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub struct PathPrim {
    pub segs: Vec<Seg>,
    pub pen: Option<Pen>,
    pub fill: Option<Fill>,
    pub prov: Option<Prov>,
}

/// What a piece of text is, for the PDF's structure tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Role {
    #[default]
    Paragraph,
    /// the project name
    Heading1,
    /// a page's title
    Heading2,
    /// a viewport's caption, or a table's title
    Caption,
    /// a heading inside the notes
    Heading3,
    /// a table cell: which table on the page, its row and column, and whether it heads them (a cell's text may be
    /// several runs, one per line: they are one cell)
    Cell { table: u16, row: u16, col: u16, header: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextPrim {
    /// the start of the baseline
    pub at: [f64; 2],
    /// the em size in mm
    pub size: f64,
    pub bold: bool,
    pub rgb: Rgb,
    /// counter-clockwise on the paper, radians
    pub angle: f64,
    pub text: String,
    pub role: Role,
}

#[derive(Clone, Debug)]
pub struct Group {
    /// clip to x, y, w, h in mm
    pub clip: Option<[f64; 4]>,
    /// a drawing or picture (a viewport) with its description, as a figure in a tagged PDF; None: decoration
    pub alt: Option<String>,
    /// 0 to 1, how much of the group shows (1: all of it). Drawn as one transparency group, so lines
    /// overlapping inside it don't darken each other.
    pub opacity: f64,
    /// shared: a kept drawing placed on a page is not copied
    pub children: Arc<Vec<Prim>>,
}

/// Plain lines kept compactly: a run of `PathPrim`s that are each one straight segment (`M` then `L`), stroked and
/// not filled, stored as flat arrays (their ends, a pen index, provenance apart) in a fraction of the memory.
/// Purely a storage form: `path(i)` gives back each line exactly as it was made, and every writer reads them
/// through `expanded`, so a drawing writes the same bytes either way. Viewport drawings are packed this way
/// (`Cv::clipped`), and that is what the kept drawings hold (design §4, memory).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lines {
    /// each line's two ends, paper mm, y down
    pub ends: Vec<[[f64; 2]; 2]>,
    /// each line's pen: an index into `pens`
    pub pen: Vec<u16>,
    pub pens: Vec<Pen>,
    /// each line's provenance (an index into `edges` and its span; `NO_EDGE`: none), or empty when no line has one
    pub prov: Vec<(u32, [f32; 2])>,
    pub edges: Vec<Arc<EdgeRef>>,
}

/// Uma primitiva da lista. Só as variantes que o corte 3D precisa e que não puxam módulo podado (`Image` e
/// `Hatch` saíram com a imagem e a hachura).
#[derive(Clone, Debug)]
pub enum Prim {
    Path(PathPrim),
    Text(TextPrim),
    Group(Group),
    /// plain lines, packed (see `Lines`)
    Lines(Lines),
}

/// The part of the segment a->b inside the rectangle (x, y, w, h), as parameters 0..1.
pub fn clip_line(a: [f64; 2], b: [f64; 2], r: &[f64; 4]) -> Option<(f64, f64)> {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [(-(b[0] - a[0]), a[0] - r[0]), (b[0] - a[0], r[0] + r[2] - a[0]), (-(b[1] - a[1]), a[1] - r[1]), (b[1] - a[1], r[1] + r[3] - a[1])] {
        if p.abs() < 1e-12 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    (t0 < t1).then_some((t0, t1))
}
