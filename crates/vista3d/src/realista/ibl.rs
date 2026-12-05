//! Luz de ambiente do céu (IBL): tudo calculado na CPU, só quando o céu ou o sol mudam.
//!
//! - **Fonte**: o céu numa cubemap de `resolucao` por face (radiância em cd/m², RGB linear).
//! - **Irradiância difusa**: harmônicos esféricos de ordem 2 (9 coeficientes), projeção exata da
//!   fonte e convolução com o cosseno (Ramamoorthi e Hanrahan, 2001). Os coeficientes saem já
//!   multiplicados por `A_l / π`, então a radiância difusa de uma superfície de albedo `a` é
//!   `a · Σ c_i · Y_i(n)` ([`avaliar_sh`]).
//! - **Especular pré-filtrado**: a cadeia de níveis da cubemap, um por rugosidade
//!   `r = nível / (níveis − 1)`, com amostragem por importância da GGX (`α = r²`) e escolha do
//!   nível da fonte pela densidade da amostra (Karis, 2013; Křivánek e Colbert, 2008). Amostras
//!   por texel: [`AMOSTRAS_PREFILTRO`].
//! - **Tabela BRDF** (split-sum de Karis): escala e viés de Fresnel em função de `N·V` e da
//!   rugosidade, gerada uma vez por processo ([`tabela_brdf`]).
//!
//! # Convenção das faces
//!
//! A de Vulkan/WebGPU (+X, −X, +Y, −Y, +Z, −Z; ver [`direcao_do_texel`]), nos eixos do projeto.
//! O que sobe para a GPU é a radiância dividida por [`ESCALA_AMBIENTE`] em `f16`.

use std::f32::consts::PI;
use std::sync::OnceLock;

use crate::matematica::V3;

/// Nits por unidade guardada nas texturas `f16` do ambiente (o `f16` chega a 65504: assim vai
/// até cerca de 2,7·10⁸ cd/m²).
pub const ESCALA_AMBIENTE: f32 = 4096.0;
/// Amostras de importância por texel do pré-filtro especular.
pub const AMOSTRAS_PREFILTRO: u32 = 64;
/// Lado da tabela BRDF.
pub const LADO_TABELA_BRDF: usize = 64;
/// Amostras por texel da tabela BRDF.
const AMOSTRAS_TABELA_BRDF: u32 = 128;
/// Brilho máximo, em cd/m², que a fonte do ambiente guarda por texel. Recorta o sol que vem
/// dentro de um HDR (a luz direta do sol é a das opções): sem isso um ponto de milhões de nits
/// estragaria o pré-filtro e os harmônicos esféricos.
pub const BRILHO_MAXIMO_AMBIENTE: f32 = 30_000.0;

type Rgb = [f32; 3];

/// Cubemap de radiância em níveis. `niveis[0]` é a fonte (rugosidade 0).
#[derive(Clone, Debug)]
pub struct CuboPrefiltrado {
    pub resolucao: u32,
    /// `niveis[k]` tem `6 · n_k²` texels, face por face, linha por linha, `n_k = resolucao >> k`.
    pub niveis: Vec<Vec<Rgb>>,
}

impl CuboPrefiltrado {
    pub fn numero_de_niveis(&self) -> u32 {
        self.niveis.len() as u32
    }
}

/// Direção (não normalizada) do centro do texel `(i, j)` da face `face` numa cubemap de lado `n`.
/// Faces na ordem +X, −X, +Y, −Y, +Z, −Z, com `j` crescendo para baixo na imagem da face.
pub fn direcao_do_texel(face: usize, i: usize, j: usize, n: usize) -> V3 {
    let a = 2.0 * (i as f64 + 0.5) / n as f64 - 1.0;
    let b = 2.0 * (j as f64 + 0.5) / n as f64 - 1.0;
    match face {
        0 => [1.0, -b, -a],
        1 => [-1.0, -b, a],
        2 => [a, 1.0, b],
        3 => [a, -1.0, -b],
        4 => [a, -b, 1.0],
        _ => [-a, -b, -1.0],
    }
}

/// Face e coordenadas `(s, t)` em 0..1 de uma direção (o inverso de [`direcao_do_texel`]).
pub fn face_e_coordenadas(d: V3) -> (usize, f64, f64) {
    let (ax, ay, az) = (d[0].abs(), d[1].abs(), d[2].abs());
    let (face, sc, tc, ma) = if ax >= ay && ax >= az {
        if d[0] > 0.0 {
            (0, -d[2], -d[1], ax)
        } else {
            (1, d[2], -d[1], ax)
        }
    } else if ay >= az {
        if d[1] > 0.0 {
            (2, d[0], d[2], ay)
        } else {
            (3, d[0], -d[2], ay)
        }
    } else if d[2] > 0.0 {
        (4, d[0], -d[1], az)
    } else {
        (5, -d[0], -d[1], az)
    };
    let ma = ma.max(1e-30);
    (face, 0.5 * (sc / ma + 1.0), 0.5 * (tc / ma + 1.0))
}

fn normalizar3(d: V3) -> V3 {
    let c = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    [d[0] / c, d[1] / c, d[2] / c]
}

/// Constrói a fonte `n × n × 6`. `radiancia` recebe a direção unitária do mundo; cada texel é a
/// média de `sub × sub` amostras (para o céu não serrilhar) e fica limitado a
/// [`BRILHO_MAXIMO_AMBIENTE`] por canal.
pub fn construir_fonte(n: usize, sub: usize, radiancia: &dyn Fn(V3) -> Rgb) -> Vec<Rgb> {
    let mut fonte = Vec::with_capacity(6 * n * n);
    let sub = sub.max(1);
    for face in 0..6 {
        for j in 0..n {
            for i in 0..n {
                let mut soma = [0.0f32; 3];
                for sj in 0..sub {
                    for si in 0..sub {
                        // Posição dentro do texel (centros de uma grade sub × sub).
                        let a = 2.0 * (i as f64 + (si as f64 + 0.5) / sub as f64) / n as f64 - 1.0;
                        let b = 2.0 * (j as f64 + (sj as f64 + 0.5) / sub as f64) / n as f64 - 1.0;
                        let d = match face {
                            0 => [1.0, -b, -a],
                            1 => [-1.0, -b, a],
                            2 => [a, 1.0, b],
                            3 => [a, -1.0, -b],
                            4 => [a, -b, 1.0],
                            _ => [-a, -b, -1.0],
                        };
                        let r = radiancia(normalizar3(d));
                        for c in 0..3 {
                            soma[c] += r[c].clamp(0.0, BRILHO_MAXIMO_AMBIENTE);
                        }
                    }
                }
                let k = 1.0 / (sub * sub) as f32;
                fonte.push([soma[0] * k, soma[1] * k, soma[2] * k]);
            }
        }
    }
    fonte
}

/// Reduz uma cubemap à metade do lado (média 2 × 2 em cada face).
fn reduzir(origem: &[Rgb], n: usize) -> Vec<Rgb> {
    let m = (n / 2).max(1);
    let mut saida = Vec::with_capacity(6 * m * m);
    for face in 0..6 {
        let base = face * n * n;
        for j in 0..m {
            for i in 0..m {
                let mut s = [0.0f32; 3];
                for (dj, di) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                    let (x, y) = ((2 * i + di).min(n - 1), (2 * j + dj).min(n - 1));
                    let p = origem[base + y * n + x];
                    for c in 0..3 {
                        s[c] += p[c];
                    }
                }
                saida.push([s[0] * 0.25, s[1] * 0.25, s[2] * 0.25]);
            }
        }
    }
    saida
}

/// Cadeia de níveis da fonte até 1 × 1 (para a amostragem com nível de detalhe).
fn cadeia_de_mips(fonte: &[Rgb], n: usize) -> Vec<(usize, Vec<Rgb>)> {
    let mut mips = vec![(n, fonte.to_vec())];
    let mut lado = n;
    while lado > 1 {
        let proximo = reduzir(&mips[mips.len() - 1].1, lado);
        lado = (lado / 2).max(1);
        mips.push((lado, proximo));
    }
    mips
}

fn amostra_bilinear_face(nivel: &(usize, Vec<Rgb>), face: usize, s: f64, t: f64) -> Rgb {
    let n = nivel.0;
    let fx = (s * n as f64 - 0.5).clamp(0.0, (n - 1) as f64);
    let fy = (t * n as f64 - 0.5).clamp(0.0, (n - 1) as f64);
    let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(n - 1), (y0 + 1).min(n - 1));
    let (tx, ty) = ((fx - x0 as f64) as f32, (fy - y0 as f64) as f32);
    let p = |x: usize, y: usize| nivel.1[face * n * n + y * n + x];
    let mut r = [0.0; 3];
    for (c, saida) in r.iter_mut().enumerate() {
        let a = p(x0, y0)[c] * (1.0 - tx) + p(x1, y0)[c] * tx;
        let b = p(x0, y1)[c] * (1.0 - tx) + p(x1, y1)[c] * tx;
        *saida = a * (1.0 - ty) + b * ty;
    }
    r
}

fn amostra_trilinear(mips: &[(usize, Vec<Rgb>)], d: V3, lod: f32) -> Rgb {
    let (face, s, t) = face_e_coordenadas(d);
    let lod = lod.clamp(0.0, (mips.len() - 1) as f32);
    let (a, b) = (
        lod.floor() as usize,
        (lod.floor() as usize + 1).min(mips.len() - 1),
    );
    let f = lod - lod.floor();
    let ra = amostra_bilinear_face(&mips[a], face, s, t);
    if f <= 0.0 || a == b {
        return ra;
    }
    let rb = amostra_bilinear_face(&mips[b], face, s, t);
    [
        ra[0] * (1.0 - f) + rb[0] * f,
        ra[1] * (1.0 - f) + rb[1] * f,
        ra[2] * (1.0 - f) + rb[2] * f,
    ]
}

/// Sequência de Hammersley (determinística, sem semente): o ponto `i` de `n`.
pub fn hammersley(i: u32, n: u32) -> (f32, f32) {
    (
        i as f32 / n as f32,
        i.reverse_bits() as f32 * 2.328_306_4e-10,
    )
}

/// Direção da meia-vetor `H` (no espaço tangente, +Z = normal) amostrada pela GGX.
pub(crate) fn amostra_ggx(u: (f32, f32), alfa: f32) -> [f32; 3] {
    let fi = 2.0 * PI * u.0;
    let cos_t = ((1.0 - u.1) / (1.0 + (alfa * alfa - 1.0) * u.1)).sqrt();
    let sen_t = (1.0 - cos_t * cos_t).max(0.0).sqrt();
    [sen_t * fi.cos(), sen_t * fi.sin(), cos_t]
}

pub(crate) fn d_ggx(n_h: f32, alfa: f32) -> f32 {
    let a2 = alfa * alfa;
    let d = n_h * n_h * (a2 - 1.0) + 1.0;
    a2 / (PI * d * d).max(1e-12)
}

/// Pré-filtra a fonte: `niveis` níveis, o `k`-ésimo para a rugosidade `k / (niveis − 1)`.
pub fn prefiltrar(fonte: &[Rgb], n: usize, niveis: usize) -> CuboPrefiltrado {
    let niveis = niveis.clamp(1, 1 + n.ilog2() as usize);
    let mips = cadeia_de_mips(fonte, n);
    let mut saida = vec![fonte.to_vec()];
    let angulo_solido_texel = 4.0 * PI / (6.0 * (n * n) as f32);
    for nivel in 1..niveis {
        let lado = (n >> nivel).max(1);
        let rugosidade = nivel as f32 / (niveis - 1) as f32;
        let alfa = rugosidade * rugosidade;
        let mut dados = Vec::with_capacity(6 * lado * lado);
        for face in 0..6 {
            for j in 0..lado {
                for i in 0..lado {
                    let normal = normalizar3(direcao_do_texel(face, i, j, lado));
                    let nf = [normal[0] as f32, normal[1] as f32, normal[2] as f32];
                    // Base ortonormal em torno da normal.
                    let ajuda = if nf[2].abs() < 0.999 {
                        [0.0, 0.0, 1.0]
                    } else {
                        [1.0, 0.0, 0.0]
                    };
                    let tx = normalizar_f32(cruz_f32(ajuda, nf));
                    let ty = cruz_f32(nf, tx);
                    let mut soma = [0.0f32; 3];
                    let mut peso = 0.0f32;
                    for k in 0..AMOSTRAS_PREFILTRO {
                        let h = amostra_ggx(hammersley(k, AMOSTRAS_PREFILTRO), alfa);
                        let hw = [
                            tx[0] * h[0] + ty[0] * h[1] + nf[0] * h[2],
                            tx[1] * h[0] + ty[1] * h[1] + nf[1] * h[2],
                            tx[2] * h[0] + ty[2] * h[1] + nf[2] * h[2],
                        ];
                        // V = N, então L = 2 (N·H) H − N.
                        let n_h = h[2];
                        let l = [
                            2.0 * n_h * hw[0] - nf[0],
                            2.0 * n_h * hw[1] - nf[1],
                            2.0 * n_h * hw[2] - nf[2],
                        ];
                        let n_l = dot_f32(nf, l);
                        if n_l <= 0.0 {
                            continue;
                        }
                        // pdf = D · N·H / (4 · V·H) = D / 4 quando V = N.
                        let pdf = (d_ggx(n_h, alfa) * 0.25).max(1e-6);
                        let angulo_amostra = 1.0 / (AMOSTRAS_PREFILTRO as f32 * pdf);
                        let lod =
                            (0.5 * (angulo_amostra / angulo_solido_texel).log2() + 1.0).max(0.0);
                        let c = amostra_trilinear(
                            &mips,
                            [f64::from(l[0]), f64::from(l[1]), f64::from(l[2])],
                            lod,
                        );
                        for q in 0..3 {
                            soma[q] += c[q] * n_l;
                        }
                        peso += n_l;
                    }
                    let inv = if peso > 0.0 { 1.0 / peso } else { 0.0 };
                    dados.push([soma[0] * inv, soma[1] * inv, soma[2] * inv]);
                }
            }
        }
        saida.push(dados);
    }
    CuboPrefiltrado {
        resolucao: n as u32,
        niveis: saida,
    }
}

fn cruz_f32(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot_f32(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn normalizar_f32(a: [f32; 3]) -> [f32; 3] {
    let c = dot_f32(a, a).sqrt().max(1e-20);
    [a[0] / c, a[1] / c, a[2] / c]
}

/// As 9 funções de base dos harmônicos esféricos reais (ordem l = 0, 1, 2) numa direção unitária.
pub fn base_sh(d: [f32; 3]) -> [f32; 9] {
    let (x, y, z) = (d[0], d[1], d[2]);
    [
        0.282_095,
        0.488_603 * y,
        0.488_603 * z,
        0.488_603 * x,
        1.092_548 * x * y,
        1.092_548 * y * z,
        0.315_392 * (3.0 * z * z - 1.0),
        1.092_548 * x * z,
        0.546_274 * (x * x - y * y),
    ]
}

/// Fatores `A_l / π` da convolução com o cosseno, por coeficiente.
const FATOR_COSSENO: [f32; 9] = [
    1.0,
    2.0 / 3.0,
    2.0 / 3.0,
    2.0 / 3.0,
    0.25,
    0.25,
    0.25,
    0.25,
    0.25,
];

/// Projeta a fonte em harmônicos esféricos e já aplica a convolução com o cosseno dividida por π.
pub fn projetar_sh(fonte: &[Rgb], n: usize) -> [Rgb; 9] {
    let mut soma = [[0.0f64; 3]; 9];
    for face in 0..6 {
        for j in 0..n {
            for i in 0..n {
                let d = direcao_do_texel(face, i, j, n);
                let comp2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
                // Ângulo sólido do texel: (2/n)² / (a² + b² + 1)^(3/2); aqui `comp2` já é isso.
                let omega = (2.0 / n as f64).powi(2) / comp2.powf(1.5);
                let dn = normalizar3(d);
                let base = base_sh([dn[0] as f32, dn[1] as f32, dn[2] as f32]);
                let l = fonte[face * n * n + j * n + i];
                for (k, b) in base.iter().enumerate() {
                    for c in 0..3 {
                        soma[k][c] += f64::from(l[c]) * f64::from(*b) * omega;
                    }
                }
            }
        }
    }
    let mut sh = [[0.0f32; 3]; 9];
    for k in 0..9 {
        for c in 0..3 {
            sh[k][c] = soma[k][c] as f32 * FATOR_COSSENO[k];
        }
    }
    sh
}

/// Radiância difusa (por unidade de albedo) numa normal unitária: `Σ c_i · Y_i(n)`.
pub fn avaliar_sh(sh: &[Rgb; 9], n: [f32; 3]) -> Rgb {
    let base = base_sh(n);
    let mut r = [0.0; 3];
    for k in 0..9 {
        for c in 0..3 {
            r[c] += sh[k][c] * base[k];
        }
    }
    [r[0].max(0.0), r[1].max(0.0), r[2].max(0.0)]
}

/// Escala e viés do split-sum (Karis, 2013) para `N·V` e rugosidade perceptual dadas.
pub fn integrar_brdf(n_v: f32, rugosidade: f32) -> [f32; 2] {
    let v = [(1.0 - n_v * n_v).max(0.0).sqrt(), 0.0, n_v];
    let alfa = rugosidade * rugosidade;
    // Termo geométrico de Smith com k = α/2 (o do IBL).
    let k = alfa / 2.0;
    let g1 = |c: f32| c / (c * (1.0 - k) + k);
    let (mut a, mut b) = (0.0f32, 0.0f32);
    for i in 0..AMOSTRAS_TABELA_BRDF {
        let h = amostra_ggx(hammersley(i, AMOSTRAS_TABELA_BRDF), alfa);
        let v_h = dot_f32(v, h);
        let l = [
            2.0 * v_h * h[0] - v[0],
            2.0 * v_h * h[1] - v[1],
            2.0 * v_h * h[2] - v[2],
        ];
        let (n_l, n_h) = (l[2], h[2]);
        if n_l > 0.0 && v_h > 0.0 {
            let g = g1(n_l) * g1(n_v);
            let g_vis = g * v_h / (n_h * n_v).max(1e-6);
            let fc = (1.0 - v_h).powi(5);
            a += (1.0 - fc) * g_vis;
            b += fc * g_vis;
        }
    }
    let inv = 1.0 / AMOSTRAS_TABELA_BRDF as f32;
    [a * inv, b * inv]
}

/// A tabela BRDF `LADO × LADO` (linha = rugosidade, coluna = `N·V`), calculada uma vez.
pub fn tabela_brdf() -> &'static [[f32; 2]] {
    static TABELA: OnceLock<Vec<[f32; 2]>> = OnceLock::new();
    TABELA.get_or_init(|| {
        let mut t = Vec::with_capacity(LADO_TABELA_BRDF * LADO_TABELA_BRDF);
        for j in 0..LADO_TABELA_BRDF {
            // A rugosidade 0 daria `α = 0` (singular): usa o centro do texel, mínimo 0,02.
            let r = ((j as f32 + 0.5) / LADO_TABELA_BRDF as f32).max(0.02);
            for i in 0..LADO_TABELA_BRDF {
                let n_v = ((i as f32 + 0.5) / LADO_TABELA_BRDF as f32).max(0.01);
                t.push(integrar_brdf(n_v, r));
            }
        }
        t
    })
}

/// Converte `f32` em `f16` (IEEE 754, arredondamento para o par mais próximo). Valores acima de
/// 65504 viram o maior finito, NaN vira 0 e negativos viram 0 (a radiância nunca é negativa).
pub fn f32_para_f16(x: f32) -> u16 {
    if x.is_nan() || x <= 0.0 {
        return 0;
    }
    if x >= 65504.0 {
        return 0x7bff;
    }
    let bits = x.to_bits();
    let expoente = ((bits >> 23) & 0xff) as i32 - 127;
    let mantissa = bits & 0x007f_ffff;
    if expoente < -24 {
        return 0;
    }
    if expoente < -14 {
        // Subnormal: mantissa com o bit implícito, deslocada.
        let m = mantissa | 0x0080_0000;
        let desloc = (-14 - expoente) as u32 + 13;
        let base = m >> desloc;
        let resto = m & ((1 << desloc) - 1);
        let meio = 1 << (desloc - 1);
        let arredonda = resto > meio || (resto == meio && base & 1 == 1);
        return (base + u32::from(arredonda)) as u16;
    }
    let e = (expoente + 15) as u32;
    let base = (e << 10) | (mantissa >> 13);
    let resto = mantissa & 0x1fff;
    let arredonda = resto > 0x1000 || (resto == 0x1000 && base & 1 == 1);
    // Um arredondamento que estoura a mantissa sobe o expoente (e pode chegar ao infinito 0x7c00,
    // mas valores >= 65504 já saíram acima).
    (base + u32::from(arredonda)) as u16
}

/// Converte `f16` em `f32` (para testes).
pub fn f16_para_f32(h: u16) -> f32 {
    let s = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let e = i32::from((h >> 10) & 0x1f);
    let m = f32::from(h & 0x3ff);
    match e {
        0 => s * m * 2.0f32.powi(-24),
        31 => s * f32::INFINITY,
        _ => s * (1.0 + m / 1024.0) * 2.0f32.powi(e - 15),
    }
}

/// Texels `Rgba16Float` (8 bytes cada) de uma lista de RGB, com `escala` dividindo o valor e alfa 1.
pub fn bytes_rgba16f(pixels: &[Rgb], escala: f32) -> Vec<u8> {
    let um = f32_para_f16(1.0);
    let mut v = Vec::with_capacity(pixels.len() * 8);
    for p in pixels {
        for canal in p {
            v.extend_from_slice(&f32_para_f16(canal / escala).to_le_bytes());
        }
        v.extend_from_slice(&um.to_le_bytes());
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn direcao_e_face_sao_inversas() {
        let n = 16;
        for face in 0..6 {
            for (i, j) in [(0, 0), (3, 12), (15, 15), (8, 1)] {
                let d = direcao_do_texel(face, i, j, n);
                let (f, s, t) = face_e_coordenadas(d);
                assert_eq!(f, face);
                assert!(
                    (s * n as f64 - (i as f64 + 0.5)).abs() < 1e-9,
                    "{face} {i} {j} {s}"
                );
                assert!((t * n as f64 - (j as f64 + 0.5)).abs() < 1e-9);
            }
        }
        // O eixo +Z cai no centro da face 4.
        let (f, s, t) = face_e_coordenadas([0.0, 0.0, 1.0]);
        assert_eq!((f, s, t), (4, 0.5, 0.5));
    }

    #[test]
    fn f16_confere_com_valores_conhecidos() {
        assert_eq!(f32_para_f16(1.0), 0x3c00);
        assert_eq!(f32_para_f16(0.5), 0x3800);
        assert_eq!(f32_para_f16(2.0), 0x4000);
        assert_eq!(f32_para_f16(65504.0), 0x7bff);
        assert_eq!(f32_para_f16(1e9), 0x7bff);
        assert_eq!(f32_para_f16(0.0), 0);
        assert_eq!(f32_para_f16(f32::NAN), 0);
        assert_eq!(f32_para_f16(-3.0), 0);
        // 1 + 2^-11 fica exatamente no meio: arredonda para o par (1,0).
        assert_eq!(f32_para_f16(1.0 + 2.0f32.powi(-11)), 0x3c00);
        assert_eq!(f32_para_f16(1.0 + 3.0 * 2.0f32.powi(-11)), 0x3c02);
        // Subnormal: 2^-24 é o menor.
        assert_eq!(f32_para_f16(2.0f32.powi(-24)), 1);
        assert_eq!(f32_para_f16(2.0f32.powi(-26)), 0);
        // Ida e volta com erro relativo pequeno.
        for x in [0.001f32, 0.3, 1.7, 100.0, 1234.5, 60000.0] {
            let y = f16_para_f32(f32_para_f16(x));
            assert!(((y - x) / x).abs() < 1.0 / 1024.0, "{x} -> {y}");
        }
    }

    #[test]
    fn ceu_constante_da_sh_constante_e_difusa_igual_a_radiancia() {
        let n = 16;
        let fonte = vec![[2.0f32, 3.0, 4.0]; 6 * n * n];
        let sh = projetar_sh(&fonte, n);
        for d in [
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
            [0.6, 0.0, 0.8],
            [1.0, 0.0, 0.0],
        ] {
            let r = avaliar_sh(&sh, d);
            assert!(
                (r[0] - 2.0).abs() < 0.02 && (r[1] - 3.0).abs() < 0.03 && (r[2] - 4.0).abs() < 0.04,
                "{r:?}"
            );
        }
    }

    #[test]
    fn sh_de_um_ceu_so_em_cima_ilumina_o_teto_e_nao_o_chao() {
        let n = 32;
        let mut fonte = Vec::new();
        for face in 0..6 {
            for j in 0..n {
                for i in 0..n {
                    let d = normalizar3(direcao_do_texel(face, i, j, n));
                    fonte.push(if d[2] > 0.0 { [1.0f32; 3] } else { [0.0; 3] });
                }
            }
        }
        let sh = projetar_sh(&fonte, n);
        let cima = avaliar_sh(&sh, [0.0, 0.0, 1.0])[0];
        let baixo = avaliar_sh(&sh, [0.0, 0.0, -1.0])[0];
        let lado = avaliar_sh(&sh, [1.0, 0.0, 0.0])[0];
        // Normal para cima vê o hemisfério inteiro: ~1 (a ordem 2 tem erro de poucos %).
        assert!(cima > 0.9 && cima < 1.1, "{cima}");
        assert!(baixo < 0.1, "{baixo}");
        assert!(lado > 0.35 && lado < 0.65, "{lado}");
    }

    #[test]
    fn prefiltro_de_ceu_constante_continua_constante_e_o_nivel_rugoso_borra() {
        let n = 16;
        let fonte = vec![[5.0f32; 3]; 6 * n * n];
        let cubo = prefiltrar(&fonte, n, 4);
        assert_eq!(cubo.numero_de_niveis(), 4);
        for nivel in &cubo.niveis {
            for p in nivel {
                assert!((p[0] - 5.0).abs() < 0.01, "{p:?}");
            }
        }
        // Um ponto brilhante: o nível mais rugoso o espalha (pico menor) e conserva a energia
        // média por ordem de grandeza.
        let mut fonte = vec![[0.0f32; 3]; 6 * n * n];
        fonte[4 * n * n + 8 * n + 8] = [1000.0; 3];
        let cubo = prefiltrar(&fonte, n, 4);
        let pico = |nivel: &Vec<Rgb>| nivel.iter().map(|p| p[0]).fold(0.0f32, f32::max);
        assert!(pico(&cubo.niveis[0]) > pico(&cubo.niveis[1]));
        assert!(pico(&cubo.niveis[1]) > pico(&cubo.niveis[3]));
        assert!(pico(&cubo.niveis[3]) > 0.0);
    }

    #[test]
    fn tabela_brdf_e_plausivel() {
        // Rugosidade baixa e olhando de frente: Fresnel quase só na escala (A ~ 1, B ~ 0).
        let [a, b] = integrar_brdf(1.0, 0.1);
        assert!(a > 0.9 && a <= 1.05 && b < 0.05, "{a} {b}");
        // Em ângulo rasante cresce o viés.
        let [_, b_rasante] = integrar_brdf(0.1, 0.1);
        assert!(b_rasante > b);
        // Tudo entre 0 e 1 e A + B nunca passa de 1 (com folga numérica); rugosidade alta perde brilho.
        let t = tabela_brdf();
        assert_eq!(t.len(), LADO_TABELA_BRDF * LADO_TABELA_BRDF);
        for p in t {
            assert!(p[0] >= 0.0 && p[1] >= 0.0 && p[0] + p[1] <= 1.05, "{p:?}");
        }
        let suave = integrar_brdf(0.7, 0.1);
        let rugoso = integrar_brdf(0.7, 1.0);
        assert!(suave[0] + suave[1] > rugoso[0] + rugoso[1]);
        // Determinismo: duas chamadas dão exatamente o mesmo.
        assert_eq!(integrar_brdf(0.3, 0.4), integrar_brdf(0.3, 0.4));
    }

    #[test]
    fn hammersley_cobre_o_quadrado_sem_repetir() {
        let n = 64;
        let mut vistos = std::collections::HashSet::new();
        for i in 0..n {
            let (x, y) = hammersley(i, n);
            assert!((0.0..1.0).contains(&x) && (0.0..1.0).contains(&y));
            vistos.insert((x.to_bits(), y.to_bits()));
        }
        assert_eq!(vistos.len(), n as usize);
    }

    #[test]
    fn construir_fonte_limita_o_brilho_e_media_as_subamostras() {
        let f = construir_fonte(4, 2, &|_| [1e9, 10.0, -5.0]);
        assert_eq!(f.len(), 6 * 16);
        assert!(
            f.iter()
                .all(|p| p[0] == BRILHO_MAXIMO_AMBIENTE && p[1] == 10.0 && p[2] == 0.0)
        );
    }
}
