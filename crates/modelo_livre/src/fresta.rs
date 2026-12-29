//! Conferência de fresta do Juntar: duas faces de peças diferentes quase encostadas de costas (1e-7 a 3e-5 m), com o
//! recorte delas com área. Só a conta, sem tela. Movida de `juntar.rs` (contrato 3a2): nenhuma linha de conta mudou.

use std::time::Duration;

use glam::{DVec2, DVec3};
use sketchcraft::clock::Instant;
use sketchcraft::geom;
use sketchcraft::model::{Id, Model};

use crate::juntar::{ErroJuntar, Escolhida, caixa_de, resta};

/// Faixa (m) de distância entre a face de uma peça e a de outra que conta como fresta.
const FRESTA_MIN_M: f64 = 1e-7;
const FRESTA_MAX_M: f64 = 3e-5;
/// Área (m²) do recorte que confirma a fresta: abaixo disso é ruído da triangulação.
const FRESTA_AREA_M2: f64 = 1e-9;
/// Área (m²) abaixo da qual um pedaço do recorte entre dois triângulos é ruído de ponto flutuante, e sai.
const RECORTE_MINIMO_M2: f64 = 1e-14;
/// Folga (m) das caixas de dois triângulos no recorte: par cuja caixa não cruza com essa folga não tem área em comum.
const FOLGA_TRIANGULO_M: f64 = 1e-9;

/// Alguma face de uma peça está quase encostada de costas na face de outra (1e-7..3e-5 m) e o recorte delas tem área.
/// Olha os dois lados de cada par. A caixa de cada face sai uma vez. De cada par de peças, só entram as faces cuja caixa
/// toca a interseção das caixas das duas peças, com a folga da fresta (toda fresta cai ali). Cada face do laço de fora
/// confere o prazo.
pub(crate) fn ha_fresta(
    m: &Model,
    pecas: &[Escolhida],
    prazo: Option<Duration>,
    inicio: Instant,
) -> Result<bool, ErroJuntar> {
    let caixas_p: Vec<(DVec3, DVec3)> = pecas.iter().map(|p| caixa_de(m, &p.vertices)).collect();
    let caixas_f: Vec<Vec<(Id, (DVec3, DVec3))>> = pecas
        .iter()
        .map(|p| {
            p.faces
                .iter()
                .filter_map(|f| {
                    let face = m.faces.get(f)?;
                    Some((*f, caixa_de_pontos(&m.pts(&face.outer))))
                })
                .collect()
        })
        .collect();
    let folga = DVec3::splat(FRESTA_MAX_M);
    for (i, p) in pecas.iter().enumerate() {
        for (j, q) in pecas.iter().enumerate() {
            if i == j || !cruza(caixas_p[i], caixas_p[j], FRESTA_MAX_M) {
                continue;
            }
            let inter = (
                caixas_p[i].0.max(caixas_p[j].0) - folga,
                caixas_p[i].1.min(caixas_p[j].1) + folga,
            );
            let de_p: Vec<&(Id, (DVec3, DVec3))> = caixas_f[i]
                .iter()
                .filter(|(_, c)| cruza(*c, inter, FRESTA_MAX_M))
                .collect();
            let de_q: Vec<&(Id, (DVec3, DVec3))> = caixas_f[j]
                .iter()
                .filter(|(_, c)| cruza(*c, inter, FRESTA_MAX_M))
                .collect();
            for (f, caixa_f) in de_p {
                resta(prazo, inicio)?;
                for (g, caixa_g) in &de_q {
                    if cruza(*caixa_f, *caixa_g, FRESTA_MAX_M)
                        && fresta_entre_faces(
                            m,
                            *f,
                            p.viradas.contains(f),
                            *g,
                            q.viradas.contains(g),
                            prazo,
                            inicio,
                        )?
                    {
                        return Ok(true);
                    }
                }
            }
        }
    }
    Ok(false)
}

/// Uma face para o recorte: contorno externo, furos e normal para fora, todos contados a partir da mesma origem.
struct FaceDoRecorte<'a> {
    ext: &'a [DVec3],
    furos: &'a [Vec<DVec3>],
    n: DVec3,
}

/// Duas faces de peças diferentes em fresta: normais para fora quase opostas; o recorte delas, projetado, com mais de
/// 1e-9 m²; cada canto do recorte a até 3e-5 m do plano de `f`, medido na frente dele (na normal para fora), e o maior
/// deles acima de 1e-7 m. As contas saem de uma origem `o` (o primeiro ponto de `f`): medir perto da face, e não da
/// origem do modelo, tira o erro de face levemente torta longe da origem.
fn fresta_entre_faces(
    m: &Model,
    f: Id,
    virada_f: bool,
    g: Id,
    virada_g: bool,
    prazo: Option<Duration>,
    inicio: Instant,
) -> Result<bool, ErroJuntar> {
    let (Some(ff), Some(gg)) = (m.faces.get(&f), m.faces.get(&g)) else {
        return Ok(false);
    };
    let ext_f0 = m.pts(&ff.outer);
    let ext_g0 = m.pts(&gg.outer);
    if ext_f0.len() < 3 || ext_g0.len() < 3 {
        return Ok(false);
    }
    let n_f = normal_para_fora(&ext_f0, virada_f);
    let n_g = normal_para_fora(&ext_g0, virada_g);
    if n_f.dot(n_g) >= -1.0 + 1e-6 {
        return Ok(false);
    }
    let o = ext_f0[0];
    let ext_f = desloca(&ext_f0, o);
    let ext_g = desloca(&ext_g0, o);
    let furos_f: Vec<Vec<DVec3>> = ff.holes.iter().map(|h| desloca(&m.pts(h), o)).collect();
    let furos_g: Vec<Vec<DVec3>> = gg.holes.iter().map(|h| desloca(&m.pts(h), o)).collect();
    let (area, cantos) = recorte_do_plano(
        &FaceDoRecorte {
            ext: &ext_f,
            furos: &furos_f,
            n: n_f,
        },
        &FaceDoRecorte {
            ext: &ext_g,
            furos: &furos_g,
            n: n_g,
        },
        prazo,
        inicio,
    )?;
    if area <= FRESTA_AREA_M2 {
        return Ok(false);
    }
    // com `o` na origem, o plano de `f` passa por zero: um canto (u, w) do recorte é `c.x * u + c.y * w`. O de `g` acima
    // dele, pelo plano de `g`, fica a `t` na normal de `f`: `t` é a distância nesse canto
    let Some((u, w)) = base_do_plano(&ext_f, n_f) else {
        return Ok(false);
    };
    let mut maior = f64::NEG_INFINITY;
    for c in cantos {
        let p_f = c.x * u + c.y * w;
        let t = n_g.dot(ext_g[0] - p_f) / n_g.dot(n_f);
        if t.abs() > FRESTA_MAX_M {
            return Ok(false);
        }
        maior = maior.max(t);
    }
    Ok(maior > FRESTA_MIN_M)
}

/// Os pontos de `pontos` contados a partir de `o` (a origem da conta da fresta).
fn desloca(pontos: &[DVec3], o: DVec3) -> Vec<DVec3> {
    pontos.iter().map(|p| *p - o).collect()
}

/// Normal (unitária) do contorno para fora: a da `newell`, invertida se a face estiver virada para dentro.
fn normal_para_fora(contorno: &[DVec3], virada: bool) -> DVec3 {
    let n = geom::newell(contorno).normalize_or_zero();
    if virada { -n } else { n }
}

/// Caixa (mínimo e máximo) de uma lista de pontos.
fn caixa_de_pontos(pontos: &[DVec3]) -> (DVec3, DVec3) {
    pontos.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    )
}

/// As duas caixas se cruzam, com a folga (m) em cada eixo.
fn cruza(a: (DVec3, DVec3), b: (DVec3, DVec3), folga: f64) -> bool {
    let s = DVec3::splat(folga);
    a.0.cmple(b.1 + s).all() && b.0.cmple(a.1 + s).all()
}

/// Área (m²) do recorte, para as provas da lib: a fresta usa `recorte_do_plano`, que também devolve os cantos.
#[cfg(test)]
fn area_do_recorte(
    ext_f: &[DVec3],
    furos_f: &[Vec<DVec3>],
    n_f: DVec3,
    ext_g: &[DVec3],
    furos_g: &[Vec<DVec3>],
    n_g: DVec3,
) -> f64 {
    recorte_do_plano(
        &FaceDoRecorte {
            ext: ext_f,
            furos: furos_f,
            n: n_f,
        },
        &FaceDoRecorte {
            ext: ext_g,
            furos: furos_g,
            n: n_g,
        },
        None,
        Instant::now(),
    )
    .unwrap()
    .0
}

/// Base (u, w) do plano de `ext_f` com normal `n_f`: `u` é a primeira aresta sem a parte na normal, e `w` = `n_f` × `u`.
/// None se a aresta é nula ou toda na normal.
fn base_do_plano(ext_f: &[DVec3], n_f: DVec3) -> Option<(DVec3, DVec3)> {
    let u0 = ext_f[1] - ext_f[0];
    let u = (u0 - n_f * u0.dot(n_f)).normalize_or_zero();
    (u != DVec3::ZERO).then(|| (u, n_f.cross(u)))
}

/// A área (m²) do recorte, como `area_do_recorte`, e os cantos (em (u, w), como `geom::to2d`) dos pedaços dele. Com
/// `prazo`, `PrazoEstourado` quando acabar: o laço dos triângulos de `f` confere a cada volta.
fn recorte_do_plano(
    f: &FaceDoRecorte,
    g: &FaceDoRecorte,
    prazo: Option<Duration>,
    inicio: Instant,
) -> Result<(f64, Vec<DVec2>), ErroJuntar> {
    let (ext_f, furos_f, n_f) = (f.ext, f.furos, f.n);
    let (ext_g, furos_g, n_g) = (g.ext, g.furos, g.n);
    let Some((u, w)) = base_do_plano(ext_f, n_f) else {
        return Ok((0.0, Vec::new()));
    };
    let tri_f = triangulos_2d(ext_f, furos_f, n_f, u, w);
    let tri_g = triangulos_2d(ext_g, furos_g, n_g, u, w);
    // a caixa de cada triângulo sai uma vez; par de triângulos com caixas sem cruzamento não tem área em comum
    let caixas_f: Vec<(DVec2, DVec2)> = tri_f.iter().map(caixa_do_triangulo).collect();
    let caixas_g: Vec<(DVec2, DVec2)> = tri_g.iter().map(caixa_do_triangulo).collect();
    let mut area = 0.0;
    let mut cantos = Vec::new();
    for (a, caixa_a) in tri_f.iter().zip(&caixas_f) {
        resta(prazo, inicio)?;
        for (b, caixa_b) in tri_g.iter().zip(&caixas_g) {
            if !cruza_2d(*caixa_a, *caixa_b, FOLGA_TRIANGULO_M) {
                continue;
            }
            let poli = poligono_entre_triangulos(a, b);
            if !poli.is_empty() {
                area += area_assinada(&poli).abs();
                cantos.extend(poli);
            }
        }
    }
    Ok((area, cantos))
}

/// Caixa (mínimo e máximo) de um triângulo em (u, w).
fn caixa_do_triangulo(t: &[DVec2; 3]) -> (DVec2, DVec2) {
    t.iter().fold(
        (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    )
}

/// As duas caixas 2D se cruzam, com a folga (m) em cada eixo.
fn cruza_2d(a: (DVec2, DVec2), b: (DVec2, DVec2), folga: f64) -> bool {
    let s = DVec2::splat(folga);
    a.0.cmple(b.1 + s).all() && b.0.cmple(a.1 + s).all()
}

/// Triângulos da face (com furos) em (u, w), todos em sentido anti-horário, para o recorte.
fn triangulos_2d(
    ext: &[DVec3],
    furos: &[Vec<DVec3>],
    n: DVec3,
    u: DVec3,
    w: DVec3,
) -> Vec<[DVec2; 3]> {
    geom::triangulate(ext, furos, n)
        .into_iter()
        .map(|t| {
            let p = geom::to2d(&t, u, w);
            let tri = [p[0], p[1], p[2]];
            if area_assinada(&tri) < 0.0 {
                [tri[0], tri[2], tri[1]]
            } else {
                tri
            }
        })
        .collect()
}

/// Área com sinal (m²) de um polígono 2D: positiva se o contorno anda no sentido anti-horário.
fn area_assinada(p: &[DVec2]) -> f64 {
    let n = p.len();
    0.5 * (0..n).map(|k| p[k].perp_dot(p[(k + 1) % n])).sum::<f64>()
}

/// Polígono (no plano) do recorte entre dois triângulos anti-horários: Sutherland–Hodgman, cortando `a` pelas arestas de
/// `b`. Vazio se não sobra área.
fn poligono_entre_triangulos(a: &[DVec2; 3], b: &[DVec2; 3]) -> Vec<DVec2> {
    let mut poli: Vec<DVec2> = a.to_vec();
    for (c0, c1) in b.iter().copied().zip(b.iter().copied().cycle().skip(1)) {
        let lado = |p: DVec2| (c1 - c0).perp_dot(p - c0);
        let entrada = std::mem::take(&mut poli);
        for (p, q) in entrada
            .iter()
            .copied()
            .zip(entrada.iter().copied().cycle().skip(1))
        {
            let (lp, lq) = (lado(p), lado(q));
            if lp >= 0.0 {
                poli.push(p);
            }
            if (lp >= 0.0) != (lq >= 0.0) {
                poli.push(p + (q - p) * (lp / (lp - lq)));
            }
        }
    }
    if poli.len() < 3 || area_assinada(&poli).abs() < RECORTE_MINIMO_M2 {
        return Vec::new();
    }
    poli
}

#[cfg(test)]
mod testes {
    use super::*;

    fn quadrado(x: f64, y: f64, lado: f64) -> Vec<DVec3> {
        vec![
            DVec3::new(x, y, 0.0),
            DVec3::new(x + lado, y, 0.0),
            DVec3::new(x + lado, y + lado, 0.0),
            DVec3::new(x, y + lado, 0.0),
        ]
    }

    fn recorte(f: &[DVec3], furos_f: &[Vec<DVec3>], g: &[DVec3], furos_g: &[Vec<DVec3>]) -> f64 {
        area_do_recorte(f, furos_f, DVec3::Z, g, furos_g, DVec3::Z)
    }

    #[test]
    fn recorte_de_dois_quadrados_deslocados_meio_metro() {
        let a = recorte(&quadrado(0.0, 0.0, 1.0), &[], &quadrado(0.5, 0.5, 1.0), &[]);
        assert!((a - 0.25).abs() < 1e-12, "área {a}");
    }

    #[test]
    fn quadrados_so_encostados_por_um_lado_nao_tem_recorte() {
        let a = recorte(&quadrado(0.0, 0.0, 1.0), &[], &quadrado(1.0, 0.0, 1.0), &[]);
        assert!(a.abs() < 1e-12, "área {a}");
    }

    #[test]
    fn quadrado_dentro_de_um_furo_nao_tem_recorte() {
        let furo = vec![quadrado(0.25, 0.25, 0.5)];
        let a = recorte(
            &quadrado(0.0, 0.0, 1.0),
            &furo,
            &quadrado(0.4, 0.4, 0.2),
            &[],
        );
        assert!(a.abs() < 1e-12, "área {a}");
    }
}
