//! Reserva do STEP: `step-io` 0.4.0 (MIT OU Apache-2.0).
//!
//! Dá triângulos por duas vias: (1) as malhas de exibição que o arquivo já traz
//! (TESSELLATED_SOLID/SHELL, ligadas ao sólido); (2) as faces PLANAS de cada sólido ou folha,
//! pelo contorno externo, com corte de orelhas em 2D. Faces curvas, faces com furo e faces
//! degeneradas NÃO são tesseladas pela reserva: o corpo que as tem fica como não convertido,
//! com o motivo. Isto é uma limitação declarada da reserva, não um erro de leitura.

use crate::analise::{Analise, Objeto};
use std::collections::HashMap;
use step_io::Orientation;
use step_io::scene::{Bound, Face, SurfaceKind};

type Tri = [[f64; 3]; 3];

/// Ponto (x, y) do contorno no plano de projeção.
type P2 = [f64; 2];

fn cruz(a: P2, b: P2, c: P2) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Corte de orelhas de um polígono plano (contorno externo, sem furos). Devolve os índices
/// dos triângulos, ou `None` se o contorno é degenerado.
fn triangula_poligono(pts: &[[f64; 3]]) -> Option<Vec<[usize; 3]>> {
    let n = pts.len();
    if n < 3 {
        return None;
    }
    // Normal de Newell: sentido do contorno no espaço.
    let mut normal = [0.0f64; 3];
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    // Projeta no plano que deixa de fora o maior componente da normal.
    let mut eixo = 0;
    for k in 1..3 {
        if normal[k].abs() > normal[eixo].abs() {
            eixo = k;
        }
    }
    let p2: Vec<P2> = pts
        .iter()
        .map(|p| match eixo {
            0 => [p[1], p[2]],
            1 => [p[2], p[0]],
            _ => [p[0], p[1]],
        })
        .collect();
    let area: f64 = (0..n)
        .map(|i| p2[i][0] * p2[(i + 1) % n][1] - p2[(i + 1) % n][0] * p2[i][1])
        .sum();
    if area.abs() < 1e-18 {
        return None;
    }
    let s = if area > 0.0 { 1.0 } else { -1.0 };

    let mut idx: Vec<usize> = (0..n).collect();
    let mut tris = Vec::with_capacity(n - 2);
    while idx.len() > 3 {
        let m = idx.len();
        let mut achou = false;
        for k in 0..m {
            let (ia, ib, ic) = (idx[(k + m - 1) % m], idx[k], idx[(k + 1) % m]);
            let (a, b, c) = (p2[ia], p2[ib], p2[ic]);
            if cruz(a, b, c) * s <= 1e-12 {
                continue; // vértice côncavo ou colinear: não é orelha
            }
            let dentro = idx.iter().any(|&j| {
                if j == ia || j == ib || j == ic {
                    return false;
                }
                let p = p2[j];
                cruz(a, b, p) * s >= -1e-12
                    && cruz(b, c, p) * s >= -1e-12
                    && cruz(c, a, p) * s >= -1e-12
            });
            if dentro {
                continue;
            }
            tris.push([ia, ib, ic]);
            idx.remove(k);
            achou = true;
            break;
        }
        if !achou {
            return None;
        }
    }
    tris.push([idx[0], idx[1], idx[2]]);
    Some(tris)
}

/// Pontos do laço externo, na ordem em que o laço percorre as arestas (em unidades do arquivo).
fn pontos_do_laco(laco: &Bound<'_>) -> Option<Vec<[f64; 3]>> {
    let mut pts = Vec::new();
    for (aresta, sentido) in laco.oriented_edges() {
        let vertice = if sentido == Orientation::Forward {
            aresta.start()
        } else {
            aresta.end()
        }?;
        pts.push(vertice.point()?.xyz());
    }
    Some(pts)
}

/// Triângulos (em mm) de uma face plana sem furos. `Err` com o motivo se a reserva não a
/// tessela.
fn triangulos_da_face(face: &Face<'_>, mm_por_unidade: f64) -> Result<Vec<Tri>, String> {
    if !matches!(face.surface().kind(), SurfaceKind::Plane(_)) {
        return Err("face curva (a reserva tessela só faces planas)".to_string());
    }
    let mut contorno = None;
    let mut furos = 0usize;
    for laco in face.bounds() {
        if laco.is_outer() {
            contorno = Some(pontos_do_laco(&laco).ok_or("vértice sem ponto")?);
        } else {
            furos += 1;
        }
    }
    if furos > 0 {
        return Err("face com furo (a reserva não tessela)".to_string());
    }
    let pts = contorno.ok_or("face sem contorno externo")?;
    let idx = triangula_poligono(&pts).ok_or("contorno degenerado")?;
    // Normal de Newell do contorno, para conferir o sentido de cada triângulo.
    let mut normal = [0.0f64; 3];
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let inverter_face = face.orientation() == Orientation::Reversed;
    let mm = |p: [f64; 3]| p.map(|v| v * mm_por_unidade);
    let mut saida = Vec::with_capacity(idx.len());
    for [ia, ib, ic] in idx {
        let (a, b, c) = (pts[ia], pts[ib], pts[ic]);
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let dot = n[0] * normal[0] + n[1] * normal[1] + n[2] * normal[2];
        let (b, c) = if (dot < 0.0) != inverter_face {
            (c, b)
        } else {
            (b, c)
        };
        saida.push([mm(a), mm(b), mm(c)]);
    }
    Ok(saida)
}

/// Triângulos de um conjunto de faces; `Err` no primeiro motivo de não conversão.
fn triangulos_das_faces<'m>(
    faces: impl Iterator<Item = Face<'m>>,
    mm_por_unidade: f64,
) -> Result<Vec<Tri>, String> {
    let mut saida = Vec::new();
    for face in faces {
        saida.extend(triangulos_da_face(&face, mm_por_unidade)?);
    }
    Ok(saida)
}

pub fn processar(bytes: &[u8]) -> Result<Analise, String> {
    let (modelo, relatorio) = step_io::read(bytes).map_err(|e| format!("{e}"))?;
    let cena = modelo.scene();
    // to_si: metros por unidade do arquivo. Converte para mm.
    let mm_por_unidade = cena
        .units()
        .length
        .as_ref()
        .map_or(1000.0, |u| u.to_si * 1000.0);
    let mut analise = Analise {
        unidade: format!("mm (convertido pelo step-io: {mm_por_unidade} mm por unidade)"),
        up_axis: "não informado pela reserva".to_string(),
        ..Analise::default()
    };
    if !relatorio.dropped.is_empty() {
        // Descartes agrupados por tipo (o motivo exato fica no leitor; aqui, a contagem).
        let mut por_tipo: std::collections::BTreeMap<String, usize> = Default::default();
        for (_, motivo) in &relatorio.dropped {
            *por_tipo.entry(motivo.kind.to_string()).or_insert(0) += 1;
        }
        let resumo: Vec<String> = por_tipo.iter().map(|(k, n)| format!("{k} x{n}")).collect();
        analise.observacoes.push(format!(
            "{} entidade(s) descartada(s) pelo leitor ({})",
            relatorio.dropped.len(),
            resumo.join("; ")
        ));
    }

    // Malhas de exibição indexadas pelo sólido B-rep a que pertencem.
    let mut grupos_por_solido: HashMap<_, Vec<_>> = HashMap::new();
    let mut grupos_soltos = Vec::new();
    for grupo in cena.all_mesh_groups() {
        match grupo.solid() {
            Some(solido) => grupos_por_solido
                .entry(solido.key())
                .or_default()
                .push(grupo),
            None => grupos_soltos.push(grupo),
        }
    }
    let triangulos_do_grupo = |grupo: &step_io::scene::MeshGroup<'_>| -> Vec<Tri> {
        let mut saida = Vec::new();
        let escala = |p: [f64; 3]| p.map(|v| v * mm_por_unidade);
        for malha in grupo.meshes() {
            let pontos = malha.points();
            for [a, b, c] in malha.triangles() {
                let (Some(pa), Some(pb), Some(pc)) = (pontos.get(a), pontos.get(b), pontos.get(c))
                else {
                    continue;
                };
                saida.push([escala(*pa), escala(*pb), escala(*pc)]);
            }
        }
        saida
    };

    for solido in cena.all_solids() {
        analise.solidos += 1;
        let resultado: Result<Vec<Tri>, String> = match grupos_por_solido.get(&solido.key()) {
            Some(grupos) => Ok(grupos.iter().flat_map(&triangulos_do_grupo).collect()),
            None => {
                let mut cascas = Vec::new();
                if let Some((casca, _)) = solido.outer() {
                    cascas.push(casca);
                }
                cascas.extend(solido.voids().map(|(c, _)| c));
                if cascas.is_empty() {
                    Err("sólido sem casca".to_string())
                } else {
                    cascas.iter().try_fold(Vec::new(), |mut acc, casca| {
                        acc.extend(triangulos_das_faces(casca.faces(), mm_por_unidade)?);
                        Ok(acc)
                    })
                }
            }
        };
        match resultado {
            Ok(triangulos) if !triangulos.is_empty() => {
                analise.convertidos += 1;
                analise.objetos.push(Objeto { triangulos });
            }
            Ok(_) => analise.motivo("sólido sem triângulos"),
            Err(motivo) => analise.motivo(motivo),
        }
    }

    for folha in cena.all_surface_models() {
        analise.solidos += 1;
        let mut cascas = Vec::new();
        for (casca, _) in folha.shells() {
            cascas.push(casca);
        }
        let resultado = cascas.iter().try_fold(Vec::new(), |mut acc, casca| {
            acc.extend(triangulos_das_faces(casca.faces(), mm_por_unidade)?);
            Ok::<Vec<Tri>, String>(acc)
        });
        match resultado {
            Ok(triangulos) if !triangulos.is_empty() => {
                analise.convertidos += 1;
                analise.objetos.push(Objeto { triangulos });
            }
            Ok(_) => analise.motivo("folha sem triângulos"),
            Err(motivo) => analise.motivo(format!("folha: {motivo}")),
        }
    }

    for grupo in grupos_soltos {
        analise.solidos += 1;
        let triangulos = triangulos_do_grupo(&grupo);
        if triangulos.is_empty() {
            analise.motivo("malha de exibição sem triângulos");
        } else {
            analise.convertidos += 1;
            analise.objetos.push(Objeto { triangulos });
        }
    }
    Ok(analise)
}

#[cfg(test)]
mod testes {
    use super::triangula_poligono;

    #[test]
    fn quadrado_vira_dois_triangulos() {
        let q = [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
        ];
        let t = triangula_poligono(&q).expect("quadrado");
        assert_eq!(t.len(), 2);
    }

    #[test]
    fn contorno_em_l_vira_quatro_triangulos() {
        let l = [
            [0.0, 0.0, 0.0],
            [20.0, 0.0, 0.0],
            [20.0, 10.0, 0.0],
            [10.0, 10.0, 0.0],
            [10.0, 20.0, 0.0],
            [0.0, 20.0, 0.0],
        ];
        let t = triangula_poligono(&l).expect("L");
        assert_eq!(t.len(), 4);
    }

    #[test]
    fn contorno_colinear_e_recusado() {
        let r = [[0.0, 0.0, 0.0], [5.0, 0.0, 0.0], [10.0, 0.0, 0.0]];
        assert!(triangula_poligono(&r).is_none());
    }
}
