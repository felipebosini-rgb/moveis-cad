//! Tampa do corte: o interior cortado de cada peça, como hachura sólida.
//!
//! O `section` do SketchCraft (MIT, `third_party/sketchcraft-core/src/section.rs`) encadeia os cortes de cada dono
//! em laços fechados e separa contorno e furos pela profundidade. Cada região sai como uma `Hachura` sólida própria,
//! então regiões que se sobrepõem (um tampo que entra numa lateral) não se anulam pela regra par-ímpar.
//!
//! O dono de um triângulo é a peça: triângulos ligados por vértice compartilhado (a malha de cada peça na cena). Sem
//! esse recorte, peças encostadas se juntariam num só laço e o encadeamento sairia errado.
//!
//! O cálculo roda em torno de uma âncora (o centro da caixa da cena), como o `hidden`: com coordenadas grandes
//! (UTM, por exemplo) a precisão do `section` some. A âncora volta ao sair.

use std::collections::HashMap;

use glam::DVec3;
use sketchcraft::components::WFace;
use sketchcraft::model::Model;

use crate::Malha;
use crate::plano::{Plano, V3};

/// Uma região cortada: o contorno de fora e os furos, em mm do projeto (Z para cima), no plano do corte.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Regiao {
    pub contorno: Vec<V3>,
    pub furos: Vec<Vec<V3>>,
}

/// As regiões cortadas da malha pelo plano. Sem nada do lado que fica, sai vazio.
pub(crate) fn regioes(malha: &Malha, plano: &Plano) -> Result<Vec<Regiao>, String> {
    if malha.triangulos.is_empty() {
        return Ok(Vec::new());
    }
    let ancora = centro_da_caixa(&malha.posicoes);
    let ancora_v = DVec3::from_array(ancora);
    let dono = donos_dos_triangulos(malha);
    let cruzadas = pecas_que_cruzam(malha, plano, &dono);
    let mut faces = Vec::with_capacity(malha.triangulos.len());
    for (t, &d) in malha.triangulos.iter().zip(&dono) {
        // Peça que só encosta no plano (sem vértice dos dois lados) não tem corte: não pinta nada.
        if !cruzadas.contains(&d) {
            continue;
        }
        let [a, b, c] = t.map(|k| DVec3::from_array(malha.posicoes[k as usize]) - ancora_v);
        let normal = (b - a).cross(c - a);
        // Triângulo sem área não corta nada (e a normal dele não tem direção).
        if normal.length_squared() <= 1e-18 {
            continue;
        }
        faces.push(face(d, vec![a, b, c], normal.normalize()));
    }
    let origem = DVec3::from_array(plano.ponto()) - ancora_v;
    let normal = DVec3::from_array(plano.normal());
    let corte = Model::default()
        .section_of(&faces, origem, normal)
        .map_err(|e| e.to_string())?;
    let de_volta = |p: &DVec3| (*p + ancora_v).to_array();
    Ok(corte
        .regions
        .iter()
        .map(|r| Regiao {
            contorno: r.outer.iter().map(de_volta).collect(),
            furos: r
                .holes
                .iter()
                .map(|h| h.iter().map(de_volta).collect())
                .collect(),
        })
        .collect())
}

/// Uma face (triângulo) do mundo, com o dono dela em `owner` e `cut` (o `section` agrupa por eles).
fn face(dono: u32, outer: Vec<DVec3>, normal: DVec3) -> WFace {
    WFace {
        owner: dono,
        group: None,
        face: None,
        outer,
        holes: Vec::new(),
        normal,
        color: None,
        material: None,
        place: None,
        uv: None,
        vcol: None,
        uv2: None,
        cut: dono,
        tag: None,
    }
}

/// O centro da caixa que envolve os pontos (mm). Sem pontos, a origem.
fn centro_da_caixa(pontos: &[V3]) -> V3 {
    let mut lo = [f64::MAX; 3];
    let mut hi = [f64::MIN; 3];
    for p in pontos {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    if pontos.is_empty() {
        return [0.0; 3];
    }
    [
        (lo[0] + hi[0]) / 2.0,
        (lo[1] + hi[1]) / 2.0,
        (lo[2] + hi[2]) / 2.0,
    ]
}

/// Tolerância (mm) para dizer que um vértice está do lado do plano, como no contorno cortado.
const TOLERANCIA_MM: f64 = 1e-6;

/// Os donos que têm vértice estritamente dos dois lados do plano: só essas peças são cortadas.
fn pecas_que_cruzam(malha: &Malha, plano: &Plano, dono: &[u32]) -> std::collections::HashSet<u32> {
    // (tem vértice acima, tem vértice abaixo) por dono.
    let mut lados: HashMap<u32, (bool, bool)> = HashMap::new();
    for (t, &d) in malha.triangulos.iter().zip(dono) {
        for &k in t {
            let s = plano.distancia(malha.posicoes[k as usize]);
            let e = lados.entry(d).or_default();
            if s > TOLERANCIA_MM {
                e.0 = true;
            } else if s < -TOLERANCIA_MM {
                e.1 = true;
            }
        }
    }
    lados
        .into_iter()
        .filter(|(_, (acima, abaixo))| *acima && *abaixo)
        .map(|(d, _)| d)
        .collect()
}

/// O dono de cada triângulo: o representante (índice de vértice) do grupo de vértices ligados por triângulos.
/// Peças com malhas separadas (sem vértice comum) ficam em donos diferentes.
fn donos_dos_triangulos(malha: &Malha) -> Vec<u32> {
    let n = malha.posicoes.len() as u32;
    let mut pai: Vec<u32> = (0..n).collect();
    fn raiz(pai: &mut [u32], mut i: u32) -> u32 {
        while pai[i as usize] != i {
            let avo = pai[pai[i as usize] as usize];
            pai[i as usize] = avo;
            i = avo;
        }
        i
    }
    for t in &malha.triangulos {
        for &k in &t[1..] {
            let (a, b) = (raiz(&mut pai, t[0]), raiz(&mut pai, k));
            if a != b {
                pai[b as usize] = a;
            }
        }
    }
    malha
        .triangulos
        .iter()
        .map(|t| raiz(&mut pai, t[0]))
        .collect()
}
