//! Adaptador para o `hidden` do SketchCraft (cópia podada em third_party). A cena entra em milímetros, como
//! o upstream pede em metros: aqui se converte (÷ 1000) e o desenho volta em mm do projeto. Quem enxerga o quê
//! é o `hidden`, sem mudança de algoritmo.
//!
//! Escala: `k = 1000 / E` mm de papel por metro (1:E). A amostra (0,5 mm) e a resolução (0,05 mm) são do
//! papel, então valem `E` vezes mais no modelo. O papel tem origem no centro da vista (`c = 0`) e y para
//! baixo; na volta, `x_mm = x_papel · E` e `y_mm = -y_papel · E`.

use std::sync::Arc;

use glam::DVec3;
use sketchcraft::components::WEdge;
use sketchcraft::draft::cache::World;
use sketchcraft::draft::hidden::{Proj, View};
use sketchcraft::draft::ir::{Pens, Prim, Seg};
use sketchcraft::model::Model;

use crate::Malha;
use crate::plano::Plano;

/// Folga (mm de papel) em volta do desenho dentro do retângulo de visão.
const MARGEM_PAPEL: f64 = 1.0;

/// Um trecho de linha da vista, em mm do projeto. `oculta` é `true` para o trecho tapado (tracejado).
pub(crate) struct Trecho {
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub oculta: bool,
}

/// A base da vista: o eixo horizontal e o vertical (unitários, no sistema do modelo) do plano de visão. A
/// vista olha na direção da normal do plano (do lado que fica): corte horizontal = planta cortada; vertical =
/// corte ou elevação.
pub(crate) fn quadro(plano: &Plano) -> (DVec3, DVec3) {
    let n = plano.normal();
    let proj = Proj::new(DVec3::ZERO, DVec3::from_array(n), 1.0, [0.0, 0.0]);
    (proj.right, proj.up)
}

/// Os trechos visíveis (e, com `beyond`, os tapados) da malha vista pelo plano. Malha vazia ou que não tem
/// nada do lado que fica: nenhum trecho.
pub(crate) fn desenhar(
    malha: &Malha,
    plano: &Plano,
    escala: f64,
    beyond: bool,
    cover: bool,
) -> Result<Vec<Trecho>, String> {
    if malha.posicoes.is_empty() {
        return Ok(Vec::new());
    }
    let look = DVec3::from_array(plano.normal());
    // Metros, como o upstream trabalha. A origem do modelo é o ponto âncora (fica no centro do papel).
    let pontos: Vec<DVec3> = malha
        .posicoes
        .iter()
        .map(|p| DVec3::from_array(*p) / 1000.0)
        .collect();
    let proj = Proj::new(DVec3::ZERO, look, 1000.0 / escala, [0.0, 0.0]);

    // O retângulo de visão: tudo o que a malha põe no papel, com uma folga.
    let mut lo = [f64::MAX; 2];
    let mut hi = [f64::MIN; 2];
    for p in &pontos {
        let q = proj.xy(*p);
        for i in 0..2 {
            lo[i] = lo[i].min(q[i]);
            hi[i] = hi[i].max(q[i]);
        }
    }
    let rect = [
        lo[0] - MARGEM_PAPEL,
        lo[1] - MARGEM_PAPEL,
        hi[0] - lo[0] + 2.0 * MARGEM_PAPEL,
        hi[1] - lo[1] + 2.0 * MARGEM_PAPEL,
    ];

    // O mundo entra pronto (`Pens.world`): o upstream não precisa de um `Model` com essa geometria.
    let tris: Vec<[DVec3; 3]> = malha
        .triangulos
        .iter()
        .map(|t| t.map(|k| pontos[k as usize]))
        .collect();
    let arestas: Vec<WEdge> = malha
        .arestas
        .iter()
        .map(|e| WEdge {
            owner: 0,
            a: pontos[e[0] as usize],
            b: pontos[e[1] as usize],
            soft: false,
            path: Arc::from(Vec::new()),
            v: *e,
            tag: None,
        })
        .collect();
    let pens = Pens {
        world: Some(Arc::new(World::pronto(tris, arestas))),
        ..Pens::new(false)
    };
    let modelo = Model::default();
    let vista = View {
        m: &modelo,
        proj: proj.clone(),
        rect,
        clip: Some((DVec3::from_array(plano.ponto()) / 1000.0, look)),
        beyond,
        pens: &pens,
        inject_panic: false,
        cover,
    };
    let prims = vista.lines().map_err(|e| e.to_string())?;

    let mut saida = Vec::with_capacity(prims.len());
    for prim in &prims {
        let Prim::Path(pp) = prim else { continue };
        let [Seg::M(a), Seg::L(b)] = pp.segs.as_slice() else {
            continue;
        };
        // O estilo tracejado é o da caneta com padrão de traço (o trecho tapado).
        let oculta = pp.pen.as_ref().is_some_and(|pen| !pen.dash.is_empty());
        saida.push(Trecho {
            a: papel_para_mm(*a, escala),
            b: papel_para_mm(*b, escala),
            oculta,
        });
    }
    Ok(saida)
}

/// Ponto do papel (centro na origem, y para baixo, mm) para mm do projeto (y para cima).
fn papel_para_mm(p: [f64; 2], escala: f64) -> [f64; 2] {
    [p[0] * escala, -p[1] * escala]
}
