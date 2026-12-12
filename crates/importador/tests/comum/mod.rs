//! Auxiliares compartilhados pelos testes de integração: construção de malhas
//! (caixa, prisma com furos, esfera), rotação, embaralhamento e comparações.

#![allow(dead_code)]

pub use importador::candidatas::{Candidata, Tolerancias, Triangulo, medir, transformar};

pub type V3 = [f64; 3];
pub type P2 = [f64; 2];

// ---------------------------------------------------------------------------
// Auxiliares de construção de malhas
// ---------------------------------------------------------------------------

pub fn tri(a: V3, b: V3, c: V3) -> Triangulo {
    Triangulo {
        posicoes: [a, b, c],
        uvs: None,
        uv_para_veio: true,
        material: None,
    }
}

/// Quadrilátero (convexo, plano) como dois triângulos.
pub fn quad(a: V3, b: V3, c: V3, d: V3) -> Vec<Triangulo> {
    vec![tri(a, b, c), tri(a, c, d)]
}

/// Polígono convexo ou em leque a partir do primeiro vértice.
pub fn leque(pontos: &[V3]) -> Vec<Triangulo> {
    (1..pontos.len() - 1)
        .map(|i| tri(pontos[0], pontos[i], pontos[i + 1]))
        .collect()
}

/// Caixa [0,c] x [0,l] x [0,e], normais para fora. Ordem das faces (2 triângulos cada):
/// 0 base (z=0), 1 topo (z=e), 2 frente (y=0), 3 fundo (y=l), 4 esquerda (x=0),
/// 5 direita (x=c).
pub fn caixa(c: f64, l: f64, e: f64) -> Vec<Triangulo> {
    let v = [
        [0.0, 0.0, 0.0],
        [c, 0.0, 0.0],
        [c, l, 0.0],
        [0.0, l, 0.0],
        [0.0, 0.0, e],
        [c, 0.0, e],
        [c, l, e],
        [0.0, l, e],
    ];
    let faces = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [3, 7, 6, 2],
        [0, 4, 7, 3],
        [1, 2, 6, 5],
    ];
    faces
        .iter()
        .flat_map(|f| quad(v[f[0]], v[f[1]], v[f[2]], v[f[3]]))
        .collect()
}

pub fn area2_assinada(p: &[P2]) -> f64 {
    let n = p.len();
    (0..n)
        .map(|i| p[i][0] * p[(i + 1) % n][1] - p[(i + 1) % n][0] * p[i][1])
        .sum::<f64>()
        / 2.0
}

pub fn orientar(p: &[P2], antihorario: bool) -> Vec<P2> {
    let mut v = p.to_vec();
    if (area2_assinada(&v) > 0.0) != antihorario {
        v.reverse();
    }
    v
}

/// (b-a) x (c-a)
pub fn cruz2(a: P2, b: P2, c: P2) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

pub fn em_triangulo(p: P2, a: P2, b: P2, c: P2) -> bool {
    let e = -1e-9;
    cruz2(a, b, p) >= e && cruz2(b, c, p) >= e && cruz2(c, a, p) >= e
}

pub fn cruzam(a: P2, b: P2, c: P2, d: P2) -> bool {
    cruz2(a, b, c) * cruz2(a, b, d) < 0.0 && cruz2(c, d, a) * cruz2(c, d, b) < 0.0
}

pub fn dentro(p: P2, poligono: &[P2]) -> bool {
    let n = poligono.len();
    let mut dentro = false;
    for i in 0..n {
        let (a, b) = (poligono[i], poligono[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            dentro = !dentro;
        }
    }
    dentro
}

/// Liga um furo (horário) ao anel externo por uma ponte entre dois vértices visíveis.
pub fn costurar(anel: &[P2], furo: &[P2], outros: &[Vec<P2>]) -> Vec<P2> {
    let mut melhor: Option<(f64, usize, usize)> = None;
    for (io, &o) in anel.iter().enumerate() {
        for (ih, &h) in furo.iter().enumerate() {
            let meio = [(o[0] + h[0]) / 2.0, (o[1] + h[1]) / 2.0];
            if !dentro(meio, anel) || dentro(meio, furo) || outros.iter().any(|f| dentro(meio, f)) {
                continue;
            }
            let todas = [anel, furo];
            let bloqueada = todas
                .iter()
                .copied()
                .chain(outros.iter().map(Vec::as_slice))
                .any(|r| (0..r.len()).any(|k| cruzam(o, h, r[k], r[(k + 1) % r.len()])));
            if bloqueada {
                continue;
            }
            let d = (o[0] - h[0]).hypot(o[1] - h[1]);
            if melhor.is_none_or(|(m, _, _)| d < m) {
                melhor = Some((d, io, ih));
            }
        }
    }
    let (_, io, ih) = melhor.expect("sem ponte visível entre o furo e o contorno");
    let mut novo: Vec<P2> = anel[..=io].to_vec();
    for k in 0..=furo.len() {
        novo.push(furo[(ih + k) % furo.len()]);
    }
    novo.push(anel[io]);
    novo.extend_from_slice(&anel[io + 1..]);
    novo
}

/// Triangula um polígono com furos (ear clipping). Triângulos saem anti-horários.
pub fn triangular(contorno: &[P2], furos: &[Vec<P2>]) -> Vec<[P2; 3]> {
    let mut anel = orientar(contorno, true);
    let mut restantes: Vec<Vec<P2>> = furos.iter().map(|f| orientar(f, false)).collect();
    while let Some(furo) = restantes.pop() {
        anel = costurar(&anel, &furo, &restantes);
    }

    let mut indices: Vec<usize> = (0..anel.len()).collect();
    let mut saida = Vec::new();
    while indices.len() > 3 {
        let n = indices.len();
        let trio = |i: usize| {
            (
                anel[indices[(i + n - 1) % n]],
                anel[indices[i]],
                anel[indices[(i + 1) % n]],
            )
        };
        let orelha = (0..n).find(|&i| {
            let (a, b, c) = trio(i);
            cruz2(a, b, c) > 1e-9
                && indices.iter().all(|&j| {
                    anel[j] == a || anel[j] == b || anel[j] == c || !em_triangulo(anel[j], a, b, c)
                })
        });
        match orelha {
            Some(i) => {
                let (a, b, c) = trio(i);
                saida.push([a, b, c]);
                indices.remove(i);
            }
            None => {
                let i = (0..n)
                    .find(|&i| {
                        let (a, b, c) = trio(i);
                        cruz2(a, b, c).abs() <= 1e-9
                    })
                    .expect("triangulação travada");
                indices.remove(i);
            }
        }
    }
    if let [i, j, k] = indices[..]
        && cruz2(anel[i], anel[j], anel[k]) > 1e-9
    {
        saida.push([anel[i], anel[j], anel[k]]);
    }
    saida
}

pub fn no_plano(p: P2, z: f64) -> V3 {
    [p[0], p[1], z]
}

pub fn tampa(contorno: &[P2], furos: &[Vec<P2>], z: f64, para_cima: bool) -> Vec<Triangulo> {
    triangular(contorno, furos)
        .into_iter()
        .map(|[a, b, c]| {
            let (a, b, c) = (no_plano(a, z), no_plano(b, z), no_plano(c, z));
            if para_cima {
                tri(a, b, c)
            } else {
                tri(a, c, b)
            }
        })
        .collect()
}

/// Parede vertical; a normal aponta para a direita de cada aresta no sentido do anel.
pub fn parede(anel: &[P2], z0: f64, z1: f64) -> Vec<Triangulo> {
    let n = anel.len();
    (0..n)
        .flat_map(|i| {
            let (a, b) = (anel[i], anel[(i + 1) % n]);
            quad(
                no_plano(a, z0),
                no_plano(b, z0),
                no_plano(b, z1),
                no_plano(a, z1),
            )
        })
        .collect()
}

/// Prisma de z=0 a z=espessura, de um polígono com furos opcionais.
pub fn prisma(contorno: &[P2], furos: &[Vec<P2>], espessura: f64) -> Vec<Triangulo> {
    let c = orientar(contorno, true);
    let f: Vec<Vec<P2>> = furos.iter().map(|h| orientar(h, false)).collect();
    let mut malha = tampa(&c, &f, 0.0, false);
    malha.extend(tampa(&c, &f, espessura, true));
    malha.extend(parede(&c, 0.0, espessura));
    for h in &f {
        malha.extend(parede(h, 0.0, espessura));
    }
    malha
}

pub fn retangulo(c: f64, l: f64) -> Vec<P2> {
    vec![[0.0, 0.0], [c, 0.0], [c, l], [0.0, l]]
}

pub fn retangulo_em(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P2> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// Caixa c x l x e com um rebaixo cego (retângulo na face de cima, de profundidade `p`).
pub fn caixa_com_rebaixo(c: f64, l: f64, e: f64, rebaixo: &[P2], p: f64) -> Vec<Triangulo> {
    let externo = retangulo(c, l);
    let furo_cw = orientar(rebaixo, false);
    let mut malha = tampa(&externo, &[], 0.0, false);
    malha.extend(tampa(&externo, std::slice::from_ref(&furo_cw), e, true));
    malha.extend(tampa(rebaixo, &[], e - p, true));
    malha.extend(parede(&orientar(&externo, true), 0.0, e));
    malha.extend(parede(&furo_cw, e - p, e));
    malha
}

pub fn area_total(malha: &[Triangulo]) -> f64 {
    malha
        .iter()
        .map(|t| {
            let [a, b, c] = t.posicoes;
            let (u, v) = (sub(b, a), sub(c, a));
            norma(cruz(u, v)) / 2.0
        })
        .sum()
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cruz(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn norma(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// Rotação Rz * Ry * Rx de um ponto.
pub fn girar_ponto(p: V3, rx: f64, ry: f64, rz: f64) -> V3 {
    let (sx, cx) = rx.sin_cos();
    let (y, z) = (p[1] * cx - p[2] * sx, p[1] * sx + p[2] * cx);
    let p = [p[0], y, z];
    let (sy, cy) = ry.sin_cos();
    let (x, z) = (p[0] * cy + p[2] * sy, -p[0] * sy + p[2] * cy);
    let p = [x, p[1], z];
    let (sz, cz) = rz.sin_cos();
    [p[0] * cz - p[1] * sz, p[0] * sz + p[1] * cz, p[2]]
}

pub fn rotacionar(
    malha: &[Triangulo],
    rx: f64,
    ry: f64,
    rz: f64,
    deslocamento: V3,
) -> Vec<Triangulo> {
    malha
        .iter()
        .map(|t| Triangulo {
            posicoes: t.posicoes.map(|p| {
                let g = girar_ponto(p, rx, ry, rz);
                [
                    g[0] + deslocamento[0],
                    g[1] + deslocamento[1],
                    g[2] + deslocamento[2],
                ]
            }),
            ..*t
        })
        .collect()
}

/// Inverte o sentido de cada triângulo (como numa malha espelhada).
pub fn inverter_sentido(malha: &[Triangulo]) -> Vec<Triangulo> {
    malha
        .iter()
        .map(|t| Triangulo {
            posicoes: [t.posicoes[0], t.posicoes[2], t.posicoes[1]],
            uvs: t.uvs.map(|u| [u[0], u[2], u[1]]),
            uv_para_veio: true,
            material: t.material,
        })
        .collect()
}

/// Embaralhamento determinístico (Fisher-Yates com gerador congruencial).
pub fn embaralhar(malha: &[Triangulo], semente: u64) -> Vec<Triangulo> {
    let mut v = malha.to_vec();
    let mut estado = semente;
    for i in (1..v.len()).rev() {
        estado = estado
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let j = ((estado >> 33) as usize) % (i + 1);
        v.swap(i, j);
    }
    v
}

/// Mapeamento planar de textura: u = p.eu * k, v = p.ev * k.
pub fn com_uv(malha: &[Triangulo], eu: V3, ev: V3, k: f64) -> Vec<Triangulo> {
    malha
        .iter()
        .map(|t| Triangulo {
            uvs: Some(t.posicoes.map(|p| [dot(p, eu) * k, dot(p, ev) * k])),
            ..*t
        })
        .collect()
}

pub fn com_material(malha: &[Triangulo], f: impl Fn(usize) -> Option<usize>) -> Vec<Triangulo> {
    malha
        .iter()
        .enumerate()
        .map(|(i, t)| Triangulo {
            uv_para_veio: true,
            material: f(i),
            ..*t
        })
        .collect()
}

pub fn esfera_uv(raio: f64, aneis: usize, segmentos: usize) -> Vec<Triangulo> {
    let ponto = |a: usize, s: usize| {
        let fi = std::f64::consts::PI * a as f64 / aneis as f64;
        let te = std::f64::consts::TAU * (s % segmentos) as f64 / segmentos as f64;
        [
            raio * fi.sin() * te.cos(),
            raio * fi.sin() * te.sin(),
            raio * fi.cos(),
        ]
    };
    let mut malha = Vec::new();
    for a in 0..aneis {
        for s in 0..segmentos {
            let (p00, p01, p10, p11) = (
                ponto(a, s),
                ponto(a, s + 1),
                ponto(a + 1, s),
                ponto(a + 1, s + 1),
            );
            if a != 0 {
                malha.push(tri(p00, p10, p01));
            }
            if a != aneis - 1 {
                malha.push(tri(p01, p10, p11));
            }
        }
    }
    malha
}

pub fn tol() -> Tolerancias {
    Tolerancias::default()
}

pub fn medir_ok(malha: &[Triangulo]) -> Candidata {
    medir(malha, &tol()).expect("deveria ser candidata")
}

// ---------------------------------------------------------------------------
// Auxiliares de verificação
// ---------------------------------------------------------------------------

pub fn perto(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps
}

pub fn afirmar_medidas(c: &Candidata, comprimento: f64, largura: f64, espessura: f64, eps: f64) {
    assert!(
        perto(c.comprimento_mm, comprimento, eps),
        "comprimento {c:?}"
    );
    assert!(perto(c.largura_mm, largura, eps), "largura {c:?}");
    assert!(perto(c.espessura_mm, espessura, eps), "espessura {c:?}");
}

/// Mesma direção, a menos de sinal.
pub fn paralelo(a: V3, b: V3) -> bool {
    perto(dot(a, b).abs(), 1.0, 1e-9)
}

pub fn afirmar_base_ortonormal(c: &Candidata) {
    for e in [c.eixo_comprimento, c.eixo_largura, c.eixo_espessura] {
        assert!(perto(norma(e), 1.0, 1e-9), "eixo não unitário: {e:?}");
    }
    assert!(dot(c.eixo_comprimento, c.eixo_largura).abs() < 1e-9);
    assert!(dot(c.eixo_comprimento, c.eixo_espessura).abs() < 1e-9);
    assert!(dot(c.eixo_largura, c.eixo_espessura).abs() < 1e-9);
}

pub fn quase_igual(a: &Candidata, b: &Candidata, eps: f64) -> bool {
    let vetores = |x: V3, y: V3| x.iter().zip(y).all(|(p, q)| perto(*p, q, eps));
    perto(a.comprimento_mm, b.comprimento_mm, eps)
        && perto(a.largura_mm, b.largura_mm, eps)
        && perto(a.espessura_mm, b.espessura_mm, eps)
        && vetores(a.eixo_comprimento, b.eixo_comprimento)
        && vetores(a.eixo_largura, b.eixo_largura)
        && vetores(a.eixo_espessura, b.eixo_espessura)
        && vetores(a.centro, b.centro)
        && a.retangular == b.retangular
        && a.espessura_constante == b.espessura_constante
        && a.material == b.material
        && a.veio.is_some() == b.veio.is_some()
}

// ---------------------------------------------------------------------------
// Auxiliares da revisão: ruído de f32, T-junção, lasca, caixa em coordenadas
// ---------------------------------------------------------------------------

pub fn matriz_identidade() -> [f64; 16] {
    let mut m = [0.0; 16];
    m[0] = 1.0;
    m[5] = 1.0;
    m[10] = 1.0;
    m[15] = 1.0;
    m
}

/// Caixa entre dois cantos.
pub fn caixa_em(x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64) -> Vec<Triangulo> {
    rotacionar(
        &caixa(x1 - x0, y1 - y0, z1 - z0),
        0.0,
        0.0,
        0.0,
        [x0, y0, z0],
    )
}

/// Posições (em mm) arredondadas para f32, como num arquivo com float de 32 bits em mm.
pub fn f32_mm(malha: &[Triangulo]) -> Vec<Triangulo> {
    malha
        .iter()
        .map(|t| Triangulo {
            posicoes: t.posicoes.map(|p| p.map(|x| f64::from(x as f32))),
            ..*t
        })
        .collect()
}

/// Posições convertidas para metros e arredondadas para f32, ainda em metros
/// (como vêm de um glTF). Use `transformar(.., 1000.0)` para voltar a mm.
pub fn em_metros_f32(malha: &[Triangulo]) -> Vec<Triangulo> {
    malha
        .iter()
        .map(|t| Triangulo {
            posicoes: t
                .posicoes
                .map(|p| p.map(|x| f64::from((x / 1000.0) as f32))),
            ..*t
        })
        .collect()
}

/// Topo triangulado em leque com um vértice extra no meio da aresta y=0 (T-junção):
/// o triângulo de área zero vira lasca de normal aleatória depois do arredondamento.
pub fn caixa_com_tjuncao(c: f64, l: f64, e: f64) -> Vec<Triangulo> {
    let mut m = caixa(c, l, e);
    m.drain(2..4);
    m.extend(leque(&[
        [0.0, 0.0, e],
        [c / 2.0, 0.0, e],
        [c, 0.0, e],
        [c, l, e],
        [0.0, l, e],
    ]));
    m
}

/// Topo triangulado com um ponto interno a `h` mm da aresta y=0 (lasca de altura `h`).
pub fn caixa_com_lasca(c: f64, l: f64, e: f64, h: f64) -> Vec<Triangulo> {
    let mut m = caixa(c, l, e);
    m.drain(2..4);
    let p = [c / 2.0, h, e];
    let (a, b, cc, d) = ([0.0, 0.0, e], [c, 0.0, e], [c, l, e], [0.0, l, e]);
    m.push(tri(a, b, p));
    m.push(tri(b, cc, p));
    m.push(tri(cc, d, p));
    m.push(tri(d, a, p));
    m
}

/// Troca os eixos (x, y, z) -> (z, x, y): útil para extrudar um perfil ao longo de x.
pub fn eixos_zxy(malha: &[Triangulo]) -> Vec<Triangulo> {
    malha
        .iter()
        .map(|t| Triangulo {
            posicoes: t.posicoes.map(|p| [p[2], p[0], p[1]]),
            ..*t
        })
        .collect()
}

/// Determinante da matriz de colunas [comprimento, largura, espessura].
pub fn determinante_dos_eixos(c: &Candidata) -> f64 {
    dot(c.eixo_comprimento, cruz(c.eixo_largura, c.eixo_espessura))
}
