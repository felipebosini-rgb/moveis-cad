//! Núcleo de modelagem do SketchCraft (cópia podada), para o Axiordos Arq.
//! Origem: github.com/jasonsutter87/sketchcraft, commit 93a7114, MIT. Ver VENDORED.md.
//!
//! Só o núcleo geométrico: modelo, geometria, formas, CSG, arredondamento, espessura, loft, interseção,
//! topologia e criação de faces; e o que o corte 3D usa do desenho e da BVH (`draft::hidden`, `pt`). Animação,
//! nuvem de pontos, HDRI, pranchas e fotos foram removidas (o resto do desenho e o path tracer não foram trazidos);
//! rede (plugnet, cloud) não foi trazida.

// PATCH Axiordos (ver VENDORED.md): a poda deixa código sem uso e importações sobrando; o clippy do CI
// (-D warnings) não pode barrar a cópia do upstream. Os arquivos de src/ não foram reescritos por isso.
#![allow(dead_code, unused_imports, unused_variables, unused_assignments, unused_mut, clippy::all)]

pub mod builders;
pub mod clock;
pub mod components;
pub mod csg;
pub mod deadline;
pub mod draft;
pub mod dynamic;
pub mod edges;
pub mod fix;
pub mod geom;
pub mod intersect;
pub mod loft;
pub mod nesting;
pub mod makefaces;
pub mod mesh;
pub mod model;
pub mod par;
pub mod pt;
pub mod roundcorner;
pub mod section;
pub mod shapes;
pub mod subd;
pub mod text;
pub mod thicken;
pub mod topology;
pub mod transform;
