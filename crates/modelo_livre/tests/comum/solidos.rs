//! Geradores dos sólidos das provas do Juntar com curvas (entrega 3b), traduzidos das sondas `sonda_e1_geometria.rs` e
//! `sonda_modos.rs` em código legível. Medidas inventadas, em metros, radianos e graus conforme cada função diz.
//!
//! A ORDEM das chamadas de sorteio não pode mudar: trocar a ordem muda os casos, e a tabela do plano deixa de valer.
#![allow(dead_code)]

use std::collections::BTreeSet;
use std::f64::consts::{PI, TAU};

use glam::{DQuat, DVec3};
use modelo_livre::{AlvoRef, ModeloLivre};
use sketchcraft::csg::{self, Poly};
use sketchcraft::model::{Edge, Face, Group, Id, Model, Vertex};

/// Lados das curvas, sorteados por caso.
pub const LADOS: [usize; 6] = [24, 48, 96, 120, 180, 360];
/// Lados de cada furo das chapas de furos.
pub const LADOS_FURO: usize = 24;

/// Sorteio xorshift64, o mesmo da sonda antiga: a mesma semente dá os mesmos casos.
pub struct Sorteio(u64);

impl Sorteio {
    /// Sorteio que começa na semente `semente`.
    pub fn com_semente(semente: u64) -> Sorteio {
        Sorteio(semente)
    }

    /// Número uniforme em [0, 1).
    pub fn f(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Inteiro uniforme em [a, b].
    pub fn i(&mut self, a: i64, b: i64) -> i64 {
        a + (self.f() * (b - a + 1) as f64) as i64
    }
}

/// Prisma de base elíptica no centro `c`, com eixos `u` e `w` (raios `r1` e `r2`), `n` lados e altura `h` (m).
pub fn prisma(c: DVec3, u: DVec3, w: DVec3, r1: f64, r2: f64, n: usize, h: DVec3) -> Vec<Poly> {
    let base: Vec<DVec3> = (0..n)
        .map(|k| {
            let a = TAU * k as f64 / n as f64;
            c + u * (r1 * a.cos()) + w * (r2 * a.sin())
        })
        .collect();
    csg::prism(&base, h, None)
}

/// Caixa de canto `o` e lados `l` (x, y, z, em metros), girada por `q` em torno da origem.
pub fn caixa(o: DVec3, l: DVec3, q: DQuat) -> Vec<Poly> {
    let base: Vec<DVec3> = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
        .iter()
        .map(|(x, y)| q * (o + DVec3::new(x * l.x, y * l.y, 0.0)))
        .collect();
    csg::prism(&base, q * DVec3::new(0.0, 0.0, l.z), None)
}

/// Prisma de uma base já dada (pontos sem giro), girado por `q`.
pub fn prisma_de(q: DQuat, base: &[DVec3], h: DVec3) -> Vec<Poly> {
    let girada: Vec<DVec3> = base.iter().map(|p| q * *p).collect();
    csg::prism(&girada, q * h, None)
}

/// Giro ao acaso: ângulos de Euler em radianos, cada um em [0, 6).
pub fn giro(s: &mut Sorteio) -> DQuat {
    DQuat::from_euler(glam::EulerRot::XYZ, s.f() * 6.0, s.f() * 6.0, s.f() * 6.0)
}

/// Um modelo com uma peça por grupo, e uma face de cada grupo como alvo.
pub fn monta(pecas: &[Vec<Poly>]) -> (ModeloLivre, Vec<AlvoRef>) {
    let mut m = ModeloLivre::novo();
    let mut grupos: Vec<Id> = vec![];
    m.operar(None, |x| {
        for p in pecas {
            grupos.push(csg::to_group(x, p, "p")?);
        }
        Ok(())
    })
    .expect("montar as peças");
    let alvos = grupos
        .iter()
        .map(|g| {
            let faces: BTreeSet<Id> = m
                .modelo()
                .faces
                .iter()
                .filter(|(_, f)| f.group == Some(*g))
                .map(|(i, _)| *i)
                .collect();
            AlvoRef::Face(*faces.first().expect("alguma face do grupo"))
        })
        .collect();
    (m, alvos)
}

/// Volume (m³) de um prisma de `n` lados, de raio `r` nos vértices (m) e altura `h` (m).
pub fn volume_prisma(n: usize, r: f64, h: f64) -> f64 {
    0.5 * n as f64 * r * r * (TAU / n as f64).sin() * h
}

/// As faces (listas de pontos) de um sólido.
pub fn faces_de(p: &[Poly]) -> Vec<Vec<DVec3>> {
    p.iter().map(|x| x.pts.clone()).collect()
}

/// Corta as faces `fs` pelos planos dos polígonos de `b`, mantendo o lado de dentro de cada um: as faces do pedaço comum.
pub fn cortar(fs: &[Vec<DVec3>], b: &[Poly]) -> Vec<Vec<DVec3>> {
    let mut fs: Vec<Vec<DVec3>> = fs.to_vec();
    for p in b {
        let n = (0..p.pts.len())
            .fold(DVec3::ZERO, |s, k| {
                s + (p.pts[k] - p.pts[0]).cross(p.pts[(k + 1) % p.pts.len()] - p.pts[0])
            })
            .normalize();
        let o = p.pts[0];
        let d = |x: DVec3| n.dot(x - o);
        let mut corte: Vec<DVec3> = vec![];
        let mut novas: Vec<Vec<DVec3>> = vec![];
        for f in &fs {
            let mut g: Vec<DVec3> = vec![];
            for k in 0..f.len() {
                let (u, v) = (f[k], f[(k + 1) % f.len()]);
                let (du, dv) = (d(u), d(v));
                if du <= 0.0 {
                    g.push(u);
                }
                if (du < 0.0 && dv > 0.0) || (du > 0.0 && dv < 0.0) {
                    let x = u + (v - u) * (du / (du - dv));
                    g.push(x);
                    corte.push(x);
                } else if du == 0.0 {
                    corte.push(u);
                }
            }
            if g.len() >= 3 {
                novas.push(g);
            }
        }
        if corte.len() >= 3 {
            let c = corte.iter().sum::<DVec3>() / corte.len() as f64;
            let x = n.any_orthonormal_vector();
            let y = n.cross(x);
            corte.sort_by(|r1, r2| {
                let angulo = |r: &DVec3| ((*r - c).dot(y)).atan2((*r - c).dot(x));
                angulo(r1).total_cmp(&angulo(r2))
            });
            if !novas.is_empty() {
                novas.push(corte);
            }
        }
        fs = novas;
    }
    fs
}

/// Volume (m³) das faces de um sólido: soma de tetraedros a partir do primeiro vértice.
pub fn volume_de(fs: &[Vec<DVec3>]) -> f64 {
    let Some(c) = fs.first().map(|f| f[0]) else {
        return 0.0;
    };
    fs.iter()
        .map(|f| {
            (1..f.len() - 1)
                .map(|k| (f[0] - c).dot((f[k] - c).cross(f[k + 1] - c)))
                .sum::<f64>()
        })
        .sum::<f64>()
        / 6.0
}

/// Volume (m³) do pedaço comum de `a` e `b`, pelo corte de `a` pelos planos de `b`. Conta à parte, sem a biblioteca.
pub fn vol_cort(a: &[Poly], b: &[Poly]) -> f64 {
    volume_de(&cortar(&faces_de(a), b))
}

/// Volume (m³) de um sólido: o corte por nada é o próprio sólido.
pub fn v1(a: &[Poly]) -> f64 {
    vol_cort(a, &[])
}

/// Um caso: as peças e o volume esperado da união (m³).
pub struct Caso {
    pub pecas: Vec<Vec<Poly>>,
    pub esperado: f64,
}

/// Caso de duas peças, com o volume esperado pela referência de corte: `v1(a) + v1(b) − vol_cort(a, b)`.
pub fn caso_de_dois(pecas: Vec<Vec<Poly>>) -> Caso {
    let esperado = v1(&pecas[0]) + v1(&pecas[1]) - vol_cort(&pecas[0], &pecas[1]);
    Caso { pecas, esperado }
}

/// Peças do tipo `k` (0 a 6), sorteadas em `s`:
/// 0 caixas encostadas; 1 as mesmas, giradas; 2 cilindro apoiado numa chapa; 3 o mesmo, girado; 4 cilindros que se
/// cruzam; 5 o mesmo, girado; 6 prisma ao acaso (duas peças).
pub fn gera_tipo(k: u8, s: &mut Sorteio) -> Vec<Vec<Poly>> {
    match k {
        0..=5 => {
            let q = if k % 2 == 1 { giro(s) } else { DQuat::IDENTITY };
            match k / 2 {
                0 => caixas(q, s),
                1 => cilindro_na_chapa(q, s),
                _ => cilindros_cruzados(q, s),
            }
        }
        6 => vec![prisma_ao_acaso(s), prisma_ao_acaso(s)],
        _ => panic!("tipo {k} não existe"),
    }
}

/// Duas caixas de canto sorteado, a segunda em cima da primeira, girada por `q`.
fn caixas(q: DQuat, s: &mut Sorteio) -> Vec<Vec<Poly>> {
    let l = [s.i(1, 8), s.i(1, 8), s.i(1, 8)];
    let o = [s.i(0, 9), s.i(0, 9), s.i(0, 9)];
    let l2 = [s.i(1, 8), s.i(1, 8), s.i(1, 8)];
    let z = o[2] + l[2];
    let o2 = [
        s.i(o[0] - l2[0] + 1, o[0] + l[0] - 1),
        s.i(o[1] - l2[1] + 1, o[1] + l[1] - 1),
        z,
    ];
    // Lados e cantos na grade de 5 cm.
    let v = |a: [i64; 3]| DVec3::new(a[0] as f64 * 0.05, a[1] as f64 * 0.05, a[2] as f64 * 0.05);
    vec![caixa(v(o), v(l), q), caixa(v(o2), v(l2), q)]
}

/// Chapa de 0,6 × 0,5 × 0,018 m e um cilindro apoiado nela, de raio 0,03 a 0,18 m, altura 0,05 a 0,45 m.
fn cilindro_na_chapa(q: DQuat, s: &mut Sorteio) -> Vec<Vec<Poly>> {
    let n = LADOS[s.i(0, 5) as usize];
    let r = 0.03 + s.f() * 0.15;
    let h = 0.05 + s.f() * 0.4;
    let c = DVec3::new(0.2 + s.f() * 0.2, 0.2 + s.f() * 0.1, 0.018);
    vec![
        caixa(DVec3::ZERO, DVec3::new(0.6, 0.5, 0.018), q),
        prisma(q * c, q * DVec3::X, q * DVec3::Y, r, r, n, q * DVec3::Z * h),
    ]
}

/// Dois cilindros que se cruzam perto da origem: raios de 0,05 a 0,10 m e de 0,03 a 0,10 m.
fn cilindros_cruzados(q: DQuat, s: &mut Sorteio) -> Vec<Vec<Poly>> {
    let n = LADOS[s.i(0, 5) as usize];
    let r = 0.05 + s.f() * 0.05;
    let r2 = 0.03 + s.f() * 0.07;
    let a = prisma(
        q * DVec3::new(0.3, 0.25, 0.0),
        q * DVec3::X,
        q * DVec3::Y,
        r,
        r,
        n,
        q * DVec3::Z * 0.4,
    );
    let deslocamento = 0.25 + s.f() * 0.02;
    let b = prisma(
        q * DVec3::new(0.1, deslocamento, 0.2),
        q * DVec3::Y,
        q * DVec3::Z,
        r2,
        r2,
        n,
        q * DVec3::X * 0.4,
    );
    vec![a, b]
}

/// Um prisma ao acaso, como o tipo 6: giro em 60% dos casos, centro na grade de 5 cm, 4 lados ou de 12 a 51 lados.
fn prisma_ao_acaso(s: &mut Sorteio) -> Vec<Poly> {
    let q = if s.f() < 0.4 {
        DQuat::IDENTITY
    } else {
        giro(s)
    };
    let d = DVec3::new(
        (s.f() * 10.0).round() / 20.0,
        (s.f() * 10.0).round() / 20.0,
        (s.f() * 10.0).round() / 20.0,
    );
    let n = if s.f() < 0.5 {
        4
    } else {
        12 + (s.f() * 40.0) as usize
    };
    let r1 = 0.1 + s.f() * 0.8;
    let r2 = 0.1 + s.f() * 0.8;
    let h = 0.1 + s.f() * 0.8;
    prisma(d, q * DVec3::X, q * DVec3::Y, r1, r2, n, q * DVec3::Z * h)
}

/// Tipo 10: um miolo prismático com cilindros apoiados em `m` faces laterais diferentes. Só se encostam.
pub fn caso_10(s: &mut Sorteio) -> Caso {
    let q = giro(s);
    let f = [3usize, 5, 6, 8][s.i(0, 3) as usize];
    let mut pecas = vec![prisma(
        DVec3::ZERO,
        q * DVec3::X,
        q * DVec3::Y,
        0.3,
        0.3,
        f,
        q * DVec3::Z * 0.3,
    )];
    let mut esperado = volume_prisma(f, 0.3, 0.3);
    let m = s.i(2, f.min(4) as i64) as usize;
    let mut faces: Vec<usize> = vec![];
    while faces.len() < m {
        let k = s.i(0, f as i64 - 1) as usize;
        if !faces.contains(&k) {
            faces.push(k);
        }
    }
    for k in faces {
        let n = LADOS[s.i(0, 5) as usize];
        let r = 0.03 + s.f() * 0.04;
        let comprimento = 0.1 + s.f() * 0.2;
        let t = TAU * (k as f64 + 0.5) / f as f64;
        let d = DVec3::new(t.cos(), t.sin(), 0.0);
        let a = 0.3 * (PI / f as f64).cos();
        let centro = d * a + DVec3::new(0.0, 0.0, 0.15);
        let u = DVec3::new(-t.sin(), t.cos(), 0.0);
        pecas.push(prisma(
            q * centro,
            q * u,
            q * DVec3::Z,
            r,
            r,
            n,
            q * d * comprimento,
        ));
        esperado += volume_prisma(n, r, comprimento);
    }
    Caso { pecas, esperado }
}

/// Um cilindro de 0,5 m de eixo, com a base em `base` (antes do deslocamento), deslocado ao acaso no plano perpendicular
/// ao eixo (`p1` e `p2`) por até 0,02 m. Raio ao acaso entre 0,05 e 0,10 m.
fn cilindro_do_eixo(
    s: &mut Sorteio,
    q: DQuat,
    n: usize,
    base: DVec3,
    (u, w, h): (DVec3, DVec3, DVec3),
    (p1, p2): (DVec3, DVec3),
) -> Vec<Poly> {
    let r = 0.05 + s.f() * 0.05;
    let delta = s.f() * 0.02;
    let phi = TAU * s.f();
    let desloc = (p1 * phi.cos() + p2 * phi.sin()) * delta;
    prisma(q * (base + desloc), q * u, q * w, r, r, n, q * h)
}

/// Tipo 12: três cilindros que se cruzam perto da origem. Esperado por inclusão e exclusão, pelo corte.
pub fn caso_12(s: &mut Sorteio) -> Caso {
    let q = giro(s);
    let n = LADOS[s.i(0, 5) as usize];
    let a1 = cilindro_do_eixo(
        s,
        q,
        n,
        DVec3::new(-0.25, 0.0, 0.0),
        (DVec3::Y, DVec3::Z, DVec3::X * 0.5),
        (DVec3::Y, DVec3::Z),
    );
    let a2 = cilindro_do_eixo(
        s,
        q,
        n,
        DVec3::new(0.0, -0.25, 0.0),
        (DVec3::Z, DVec3::X, DVec3::Y * 0.5),
        (DVec3::Z, DVec3::X),
    );
    let a3 = cilindro_do_eixo(
        s,
        q,
        n,
        DVec3::new(0.0, 0.0, -0.25),
        (DVec3::X, DVec3::Y, DVec3::Z * 0.5),
        (DVec3::X, DVec3::Y),
    );
    let f1 = faces_de(&a1);
    let v12 = vol_cort(&a1, &a2);
    let v13 = vol_cort(&a1, &a3);
    let v23 = vol_cort(&a2, &a3);
    let v123 = volume_de(&cortar(&cortar(&f1, &a2), &a3));
    let esperado = v1(&a1) + v1(&a2) + v1(&a3) - v12 - v13 - v23 + v123;
    Caso {
        pecas: vec![a1, a2, a3],
        esperado,
    }
}

/// Tipo 13: um caso dos tipos 2 a 5, sorteado entre eles, com o esperado calculado antes de levar para longe.
pub fn caso_13(s: &mut Sorteio) -> Caso {
    let k = [2u8, 3, 4, 5][s.i(0, 3) as usize];
    caso_de_dois(gera_tipo(k, s))
}

/// Tipo 14: fila de `n` caixas de 0,1 × 0,3 × 0,2 m encostadas em x, com um cilindro de 120 lados, raio 0,03 m e altura
/// 0,1 m no topo de cada uma das 10 primeiras.
pub fn caso_14(n: usize, s: &mut Sorteio) -> Caso {
    let q = giro(s);
    let mut pecas = vec![];
    let mut esperado = 0.0;
    let volume_caixa = 0.1 * 0.3 * 0.2;
    let volume_cilindro = volume_prisma(120, 0.03, 0.1);
    for i in 0..n {
        let x = 0.1 * i as f64;
        pecas.push(caixa(DVec3::new(x, 0.0, 0.0), DVec3::new(0.1, 0.3, 0.2), q));
        esperado += volume_caixa;
        if i < 10 {
            pecas.push(prisma(
                q * DVec3::new(x + 0.05, 0.15, 0.2),
                q * DVec3::X,
                q * DVec3::Y,
                0.03,
                0.03,
                120,
                q * DVec3::Z * 0.1,
            ));
            esperado += volume_cilindro;
        }
    }
    Caso { pecas, esperado }
}

/// Leva o caso inteiro por `d` (m). O esperado é o mesmo: a união não muda de volume ao ser levada.
pub fn levar(c: &Caso, d: DVec3) -> Caso {
    let pecas = c
        .pecas
        .iter()
        .map(|p| {
            p.iter()
                .map(|x| {
                    let mut y = x.clone();
                    y.shift(d);
                    y
                })
                .collect()
        })
        .collect();
    Caso {
        pecas,
        esperado: c.esperado,
    }
}

/// Chapas de furos: a primeira aparece com o nome `P`. As faces de um grupo e dos seus filhos.
pub fn faces_do(m: &ModeloLivre, gid: Id) -> BTreeSet<Id> {
    let mut grupos = m.modelo().subtree(gid);
    grupos.insert(gid);
    m.modelo()
        .faces
        .iter()
        .filter(|(_, f)| f.group.is_some_and(|g| grupos.contains(&g)))
        .map(|(id, _)| *id)
        .collect()
}

/// Uma face de cada grupo, como alvo da união.
pub fn alvos_dos_grupos(m: &ModeloLivre, gids: &[Id]) -> Vec<AlvoRef> {
    gids.iter()
        .map(|g| AlvoRef::Face(*faces_do(m, *g).iter().next().expect("alguma face")))
        .collect()
}

fn novo_id(n: &mut u64) -> Id {
    *n += 1;
    *n as Id
}

fn ponto(x: &mut Model, n: &mut u64, g: Id, q: DVec3) -> Id {
    let id = novo_id(n);
    x.vertices.insert(
        id,
        Vertex {
            p: q,
            group: Some(g),
        },
    );
    id
}

fn aresta(x: &mut Model, n: &mut u64, g: Id, feitas: &mut BTreeSet<(Id, Id)>, a: Id, b: Id) {
    if feitas.insert((a.min(b), a.max(b))) {
        let id = novo_id(n);
        x.edges.insert(
            id,
            Edge {
                a,
                b,
                group: Some(g),
                soft: false,
                curve: None,
                hidden: false,
                seam: false,
            },
        );
    }
}

fn face_com_arestas(
    x: &mut Model,
    n: &mut u64,
    g: Id,
    feitas: &mut BTreeSet<(Id, Id)>,
    outer: Vec<Id>,
    holes: Vec<Vec<Id>>,
) {
    for laco in std::iter::once(&outer).chain(holes.iter()) {
        for k in 0..laco.len() {
            aresta(x, n, g, feitas, laco[k], laco[(k + 1) % laco.len()]);
        }
    }
    let id = novo_id(n);
    x.faces.insert(
        id,
        Face {
            outer,
            holes,
            group: Some(g),
            ..Default::default()
        },
    );
}

/// Área (m²) dos furos de uma chapa de 1 × 1 m com `por_lado` × `por_lado` furos. Cada furo é um polígono de
/// `LADOS_FURO` lados inscrito num círculo de raio `0,2 / por_lado` m. A soma não muda com `por_lado`.
pub fn area_dos_furos(por_lado: usize) -> f64 {
    let raio = 0.2 / por_lado as f64;
    let area_de_um = 0.5 * LADOS_FURO as f64 * raio * raio * (TAU / LADOS_FURO as f64).sin();
    (por_lado * por_lado) as f64 * area_de_um
}

/// Chapa de 1 × 1 m e espessura `t` (m), de canto `o`, no grupo `g`, com `por_lado` × `por_lado` furos passantes.
/// Montada à mão, como em `tests/juntar.rs`.
fn chapa_com_furos(x: &mut Model, n: &mut u64, o: DVec3, t: f64, g: Id, por_lado: usize) {
    x.groups.insert(
        g,
        Group {
            name: "P".into(),
            ..Default::default()
        },
    );
    let mut feitas = BTreeSet::new();
    let cantos = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    let topo_c: Vec<Id> = cantos
        .iter()
        .map(|(a, b)| ponto(x, n, g, DVec3::new(o.x + a, o.y + b, o.z + t)))
        .collect();
    let base_c: Vec<Id> = cantos
        .iter()
        .map(|(a, b)| ponto(x, n, g, DVec3::new(o.x + a, o.y + b, o.z)))
        .collect();
    let mut furos_topo: Vec<Vec<Id>> = Vec::new();
    let mut furos_base: Vec<Vec<Id>> = Vec::new();
    let mut paredes: Vec<Vec<Id>> = Vec::new();
    let passo = 1.0 / por_lado as f64;
    let raio = 0.2 / por_lado as f64;
    for i in 0..por_lado {
        for j in 0..por_lado {
            let cx = o.x + passo / 2.0 + passo * i as f64;
            let cy = o.y + passo / 2.0 + passo * j as f64;
            let mut cima = Vec::new();
            let mut baixo = Vec::new();
            for k in 0..LADOS_FURO {
                let a = TAU * k as f64 / LADOS_FURO as f64;
                let (x0, y0) = (cx + raio * a.cos(), cy + raio * a.sin());
                cima.push(ponto(x, n, g, DVec3::new(x0, y0, o.z + t)));
                baixo.push(ponto(x, n, g, DVec3::new(x0, y0, o.z)));
            }
            // Contorno de cima em sentido horário (k decrescente); o de baixo, antihorário.
            furos_topo.push(
                (0..LADOS_FURO)
                    .map(|k| cima[(LADOS_FURO - k) % LADOS_FURO])
                    .collect(),
            );
            furos_base.push(baixo.clone());
            for k in 0..LADOS_FURO {
                let jp = (LADOS_FURO - k) % LADOS_FURO;
                let jq = (LADOS_FURO - (k + 1) % LADOS_FURO) % LADOS_FURO;
                paredes.push(vec![baixo[jp], baixo[jq], cima[jq], cima[jp]]);
            }
        }
    }
    face_com_arestas(x, n, g, &mut feitas, topo_c.clone(), furos_topo);
    let base_ext = vec![base_c[0], base_c[3], base_c[2], base_c[1]];
    face_com_arestas(x, n, g, &mut feitas, base_ext, furos_base);
    for k in 0..4 {
        let (p1, q1) = (k, (k + 1) % 4);
        let parede = vec![base_c[p1], base_c[q1], topo_c[q1], topo_c[p1]];
        face_com_arestas(x, n, g, &mut feitas, parede, Vec::new());
    }
    for parede in paredes {
        face_com_arestas(x, n, g, &mut feitas, parede, Vec::new());
    }
}

/// As duas chapas (a de baixo, z de 0 a 0,02 m, e a de cima, encostada na face grande), com os mesmos furos.
/// Devolve o modelo e os grupos (1 e 2).
pub fn duas_chapas_com_furos(por_lado: usize) -> (ModeloLivre, Vec<Id>) {
    let mut m = ModeloLivre::novo();
    m.operar(None, |x| {
        let mut n = 1000u64;
        chapa_com_furos(x, &mut n, DVec3::new(0.0, 0.0, 0.0), 0.02, 1, por_lado);
        chapa_com_furos(x, &mut n, DVec3::new(0.0, 0.0, 0.02), 0.02, 2, por_lado);
        x.next_id = (n + 1) as _;
        Ok(())
    })
    .expect("duas chapas com furos");
    (m, vec![1, 2])
}

/// Pontos novos no grupo `g`, na ordem da lista (`[x, y, z]` em metros).
pub fn pontos(x: &mut Model, n: &mut u64, g: Id, lista: &[[f64; 3]]) -> Vec<Id> {
    lista
        .iter()
        .map(|c| ponto(x, n, g, DVec3::new(c[0], c[1], c[2])))
        .collect()
}

/// Peça de `peca_com_bolso` (defeitos da entrega 3): um cubo de 1 m com um bolso de 0,5 m no topo que fura o fundo,
/// que vai até z = −0,2 m. O topo é uma face com furo. Montada à mão, como nos testes de `juntar.rs`.
pub fn peca_com_bolso(x: &mut Model, n: &mut u64, g: Id) {
    x.groups.insert(
        g,
        Group {
            name: "P".into(),
            ..Default::default()
        },
    );
    let mut feitas = BTreeSet::new();
    let base = pontos(
        x,
        n,
        g,
        &[
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
            [1.0, 0.0, 0.0],
        ],
    );
    let topo = pontos(
        x,
        n,
        g,
        &[
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ],
    );
    let furo = pontos(
        x,
        n,
        g,
        &[
            [0.25, 0.25, 1.0],
            [0.75, 0.25, 1.0],
            [0.75, 0.75, 1.0],
            [0.25, 0.75, 1.0],
        ],
    );
    let fundo = pontos(
        x,
        n,
        g,
        &[
            [0.25, 0.25, -0.2],
            [0.75, 0.25, -0.2],
            [0.75, 0.75, -0.2],
            [0.25, 0.75, -0.2],
        ],
    );
    // base (normal para baixo) e quatro laterais (normal para fora)
    face_com_arestas(x, n, g, &mut feitas, base.clone(), vec![]);
    face_com_arestas(
        x,
        n,
        g,
        &mut feitas,
        vec![base[0], topo[0], topo[3], base[1]],
        vec![],
    );
    face_com_arestas(
        x,
        n,
        g,
        &mut feitas,
        vec![base[0], base[3], topo[1], topo[0]],
        vec![],
    );
    face_com_arestas(
        x,
        n,
        g,
        &mut feitas,
        vec![base[3], base[2], topo[2], topo[1]],
        vec![],
    );
    face_com_arestas(
        x,
        n,
        g,
        &mut feitas,
        vec![base[1], topo[3], topo[2], base[2]],
        vec![],
    );
    // topo: contorno por fora, furo no sentido contrário
    let furo_contrario = vec![furo[0], furo[3], furo[2], furo[1]];
    face_com_arestas(x, n, g, &mut feitas, topo.clone(), vec![furo_contrario]);
    // quatro paredes do bolso (normal para dentro do bolso) e o fundo
    face_com_arestas(
        x,
        n,
        g,
        &mut feitas,
        vec![furo[0], fundo[0], fundo[3], furo[3]],
        vec![],
    );
    face_com_arestas(
        x,
        n,
        g,
        &mut feitas,
        vec![furo[1], furo[2], fundo[2], fundo[1]],
        vec![],
    );
    face_com_arestas(
        x,
        n,
        g,
        &mut feitas,
        vec![furo[0], furo[1], fundo[1], fundo[0]],
        vec![],
    );
    face_com_arestas(
        x,
        n,
        g,
        &mut feitas,
        vec![furo[2], furo[3], fundo[3], fundo[2]],
        vec![],
    );
    face_com_arestas(x, n, g, &mut feitas, fundo.clone(), vec![]);
}

/// A peça com bolso (primeiro grupo) e, depois dela, as outras peças por polígonos. Devolve os grupos na ordem.
pub fn monta_com_bolso(outras: &[Vec<Poly>]) -> (ModeloLivre, Vec<Id>) {
    let mut m = ModeloLivre::novo();
    let mut grupos: Vec<Id> = vec![];
    m.operar(None, |x| {
        let mut n = 1000u64;
        let g = novo_id(&mut n);
        peca_com_bolso(x, &mut n, g);
        grupos.push(g);
        x.next_id = (n + 1) as _;
        for p in outras {
            grupos.push(csg::to_group(x, p, "p")?);
        }
        Ok(())
    })
    .expect("montar a peça com bolso");
    (m, grupos)
}

/// Peça de perfil (prisma de base não convexa) montada à mão no grupo `g`: `base` são os pontos da base, já girados, e
/// `h` é o vetor de varredura. Tampas e um quadrilátero por lado, com as normais para fora: a tampa de partida vai na
/// ordem da base (normal contra `h`), a de chegada na inversa, e cada lado sai de `[P_k, P_k + h, P_k+1 + h, P_k+1]`.
pub fn peca_de_perfil(x: &mut Model, n: &mut u64, g: Id, base: &[DVec3], h: DVec3) {
    x.groups.insert(
        g,
        Group {
            name: "P".into(),
            ..Default::default()
        },
    );
    let mut feitas = BTreeSet::new();
    let ini: Vec<Id> = base.iter().map(|p| ponto(x, n, g, *p)).collect();
    let fim: Vec<Id> = base.iter().map(|p| ponto(x, n, g, *p + h)).collect();
    face_com_arestas(x, n, g, &mut feitas, ini.clone(), vec![]);
    let mut tampa_final = fim.clone();
    tampa_final.reverse();
    face_com_arestas(x, n, g, &mut feitas, tampa_final, vec![]);
    for k in 0..base.len() {
        let j = (k + 1) % base.len();
        face_com_arestas(
            x,
            n,
            g,
            &mut feitas,
            vec![ini[k], fim[k], fim[j], ini[j]],
            vec![],
        );
    }
}

/// Peças de D4 (como `pecas_de_d4` da sonda), com `lados` lados no cilindro (180 na rodada completa, 48 em debug).
pub fn pecas_de_d4(
    q: DQuat,
    ly: f64,
    lz: f64,
    h: f64,
    afastamento: f64,
    lados: usize,
) -> Vec<Vec<Poly>> {
    let raio = 0.05;
    let a = caixa(DVec3::ZERO, DVec3::new(1.0, 1.0, 0.02), q);
    let b = caixa(DVec3::new(0.0, 0.2, 0.02), DVec3::new(0.02, ly, lz), q);
    let centro = DVec3::new(0.02 + raio + afastamento, 0.35, 0.02);
    let c = prisma(
        q * centro,
        q * -DVec3::X,
        q * DVec3::Y,
        raio,
        raio,
        lados,
        q * DVec3::new(0.0, 0.0, h),
    );
    vec![a, b, c]
}

/// Chapa de 0,6 × 0,4 × 0,018 m, de canto na origem, no grupo `g`, com um furo de `LADOS_FURO` lados e raio `raio`
/// (m) centrado em `centro` (x, y). Sem `profundidade`, o furo é passante; com ela (m, contada do topo), é cego e
/// aberto em cima. Montada à mão, como `chapa_com_furos`.
pub fn chapa_com_furo(
    x: &mut Model,
    n: &mut u64,
    g: Id,
    centro: (f64, f64),
    raio: f64,
    profundidade: Option<f64>,
) {
    let (lx, ly, t) = (0.6, 0.4, 0.018);
    x.groups.insert(
        g,
        Group {
            name: "P".into(),
            ..Default::default()
        },
    );
    let mut feitas = BTreeSet::new();
    let cantos = [(0.0, 0.0), (lx, 0.0), (lx, ly), (0.0, ly)];
    let topo_c: Vec<Id> = cantos
        .iter()
        .map(|(a, b)| ponto(x, n, g, DVec3::new(*a, *b, t)))
        .collect();
    let base_c: Vec<Id> = cantos
        .iter()
        .map(|(a, b)| ponto(x, n, g, DVec3::new(*a, *b, 0.0)))
        .collect();
    let z_fundo = profundidade.map_or(0.0, |p| t - p);
    let mut cima = Vec::new();
    let mut fundo = Vec::new();
    for k in 0..LADOS_FURO {
        let a = TAU * k as f64 / LADOS_FURO as f64;
        let (x0, y0) = (centro.0 + raio * a.cos(), centro.1 + raio * a.sin());
        cima.push(ponto(x, n, g, DVec3::new(x0, y0, t)));
        fundo.push(ponto(x, n, g, DVec3::new(x0, y0, z_fundo)));
    }
    // Contorno de cima em sentido horário (índices decrescentes); o de baixo, antihorário.
    let furo_topo: Vec<Id> = (0..LADOS_FURO)
        .map(|k| cima[(LADOS_FURO - k) % LADOS_FURO])
        .collect();
    let furo_fundo: Vec<Id> = fundo.clone();
    face_com_arestas(x, n, g, &mut feitas, topo_c.clone(), vec![furo_topo]);
    let base_ext = vec![base_c[0], base_c[3], base_c[2], base_c[1]];
    match profundidade {
        // passante: a base tem o furo; cego: a base é inteira e o fundo do furo é um disco
        None => face_com_arestas(x, n, g, &mut feitas, base_ext, vec![furo_fundo]),
        Some(_) => {
            face_com_arestas(x, n, g, &mut feitas, base_ext, vec![]);
            face_com_arestas(x, n, g, &mut feitas, furo_fundo.clone(), vec![]);
        }
    }
    for k in 0..LADOS_FURO {
        let jp = (LADOS_FURO - k) % LADOS_FURO;
        let jq = (LADOS_FURO - (k + 1) % LADOS_FURO) % LADOS_FURO;
        let parede = vec![fundo[jp], fundo[jq], cima[jq], cima[jp]];
        face_com_arestas(x, n, g, &mut feitas, parede, vec![]);
    }
    for k in 0..4 {
        let (p1, q1) = (k, (k + 1) % 4);
        let parede = vec![base_c[p1], base_c[q1], topo_c[q1], topo_c[p1]];
        face_com_arestas(x, n, g, &mut feitas, parede, vec![]);
    }
}
