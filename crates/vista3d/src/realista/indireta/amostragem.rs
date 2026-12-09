//! O sorteio do caminho de luz: um **hash inteiro** de `(pixel, amostra, rebatimento, dimensão)` e
//! as transformações de números em `[0, 1)` para direções.
//!
//! # Por que um hash e não um gerador com estado
//!
//! Cada número depende só de quatro inteiros, nunca de quem o pediu antes. Assim o resultado é o
//! **mesmo** com 1 ou N threads (cada pixel é calculado por uma thread só, mas a ordem entre
//! pixels não importa), continuar uma imagem (`acumular` de novo) dá o mesmo que fazer tudo de
//! uma vez, e o WGSL do B2 repete a conta com os mesmos `u32` (a multiplicação e a soma de `u32`
//! dão a volta nas duas linguagens; o resultado do hash é igual bit a bit).
//!
//! O hash é o **`pcg4d`** de Jarzynski e Olano (2020, "Hash Functions for GPU Rendering"): recebe
//! os quatro inteiros de uma vez (`pixel, amostra, rebatimento, dimensão`) e mistura todos entre si,
//! só com multiplicações e somas de `u32` (com volta) e um deslocamento de 16. Fica o primeiro
//! componente da saída:
//!
//! ```text
//! v = (pixel, amostra, rebatimento, dimensao)
//! v = v · 1664525 + 1013904223                 // por componente
//! v.x += v.y·v.w;  v.y += v.z·v.x;  v.z += v.x·v.y;  v.w += v.y·v.z
//! v ^= v >> 16
//! v.x += v.y·v.w;  v.y += v.z·v.x;  v.z += v.x·v.y;  v.w += v.y·v.z
//! u = (v.x >> 8) · 2⁻²⁴                        // em [0, 1), exato em f32
//! ```
//!
//! (A primeira versão encadeava `pcg(pcg(pixel) + amostra)…`; a revisão do PR 39 mediu que essa
//! cadeia repete a sequência inteira de 63 451 pares de pixels do 1080p com a amostra deslocada. O
//! `pcg4d` não tem essa soma linear entre as entradas.)
//!
//! O `pixel` é `y · largura + x` na imagem **inteira** (não no bloco).
//!
//! # Dimensões
//!
//! Cada decisão de um caminho tem a sua dimensão, para que nenhuma use o mesmo número que outra:
//! ver as constantes `DIM_*`. O `rebatimento` é o índice da superfície de onde a decisão sai:
//! `0` é o ponto visível pela câmera, `1` o primeiro ponto atingido pelo raio de luz, e assim por
//! diante.

use std::f32::consts::{PI, TAU};

use super::vetor::{V, do_espaco_tangente};
use crate::realista::ibl::{amostra_ggx, d_ggx};

/// Escolha do lobo (difuso ou especular) na saída de uma superfície.
pub const DIM_LOBO: u32 = 0;
/// Primeiro número da direção de saída (cosseno ou GGX).
pub const DIM_DIRECAO_U: u32 = 1;
/// Segundo número da direção de saída.
pub const DIM_DIRECAO_V: u32 = 2;
/// Roleta russa.
pub const DIM_ROLETA: u32 = 3;
/// Primeiro número da direção dentro do disco do sol.
pub const DIM_SOL_U: u32 = 4;
/// Segundo número da direção dentro do disco do sol.
pub const DIM_SOL_V: u32 = 5;
/// Escolha de uma luz artificial (B2: um número só, para a escolha em duas passadas; no B3 a escolha
/// é por reservatório e usa [`DIM_LUZ_ESCOLHA`] + índice da luz).
pub const DIM_LUZ: u32 = 6;
/// Primeiro número do ponto sorteado na luz (a fita usa só este).
pub const DIM_LUZ_U: u32 = 7;
/// Segundo número do ponto sorteado na luz.
pub const DIM_LUZ_V: u32 = 8;
/// Deslocamento do raio da câmera dentro do pixel, em x (só com `rebatimento` 0).
pub const DIM_PIXEL_X: u32 = 9;
/// Deslocamento do raio da câmera dentro do pixel, em y (só com `rebatimento` 0).
pub const DIM_PIXEL_Y: u32 = 10;

/// Base das dimensões da escolha de uma luz **por reservatório** (B3): a luz `k` usa a dimensão
/// `DIM_LUZ_ESCOLHA + k` (até 1024 luzes: as dimensões 16 a 1039, longe das `DIM_*` acima). Com um
/// número por luz a escolha cabe numa passada só (um `peso_da_luz` por luz), com a mesma
/// distribuição da escolha em duas passadas.
pub const DIM_LUZ_ESCOLHA: u32 = 16;
/// O número de luzes que a escolha por reservatório aceita (o passo entre as dimensões de dois
/// candidatos em [`dim_da_escolha`]).
pub const LUZES_MAXIMAS_DA_ESCOLHA: u32 = 1024;
/// Primeiro número do ponto sorteado na luz dos candidatos 1 a 3 da escolha com visibilidade (B3b):
/// as dimensões 11 a 13 (o candidato 0 usa [`DIM_LUZ_U`]).
pub const DIM_LUZ_U_DOS_CANDIDATOS: u32 = 11;

/// A dimensão do sorteio da luz `k` na escolha do candidato `c` (B3b): o candidato 0 usa
/// `DIM_LUZ_ESCOLHA + k` (a escolha de um só candidato do B3); o `c`-ésimo, um bloco de
/// [`LUZES_MAXIMAS_DA_ESCOLHA`] dimensões adiante.
#[inline(always)]
pub const fn dim_da_escolha(c: u32, k: u32) -> u32 {
    DIM_LUZ_ESCOLHA + c * LUZES_MAXIMAS_DA_ESCOLHA + k
}

/// A dimensão do primeiro número do ponto sorteado na luz do candidato `c`.
#[inline(always)]
pub const fn dim_do_ponto_da_luz(c: u32) -> u32 {
    if c == 0 {
        DIM_LUZ_U
    } else {
        DIM_LUZ_U_DOS_CANDIDATOS + c - 1
    }
}

/// O `pcg4d` (ver o [módulo](self)): quatro `u32` entram, quatro saem.
#[inline(always)]
pub fn pcg4d(entrada: [u32; 4]) -> [u32; 4] {
    let [mut x, mut y, mut z, mut w] =
        entrada.map(|v| v.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    x = x.wrapping_add(y.wrapping_mul(w));
    y = y.wrapping_add(z.wrapping_mul(x));
    z = z.wrapping_add(x.wrapping_mul(y));
    w = w.wrapping_add(y.wrapping_mul(z));
    x ^= x >> 16;
    y ^= y >> 16;
    z ^= z >> 16;
    w ^= w >> 16;
    x = x.wrapping_add(y.wrapping_mul(w));
    y = y.wrapping_add(z.wrapping_mul(x));
    z = z.wrapping_add(x.wrapping_mul(y));
    w = w.wrapping_add(y.wrapping_mul(z));
    [x, y, z, w]
}

/// O hash de quatro inteiros (ver o [módulo](self)): o primeiro componente do `pcg4d`.
#[inline(always)]
pub fn hash(pixel: u32, amostra: u32, rebatimento: u32, dimensao: u32) -> u32 {
    pcg4d([pixel, amostra, rebatimento, dimensao])[0]
}

/// Número em `[0, 1)` de `(pixel, amostra, rebatimento, dimensão)`.
#[inline(always)]
pub fn aleatorio(pixel: u32, amostra: u32, rebatimento: u32, dimensao: u32) -> f32 {
    (hash(pixel, amostra, rebatimento, dimensao) >> 8) as f32 * (1.0 / 16_777_216.0)
}

/// Os números de um passo do caminho: quem sorteia só pergunta pela dimensão.
#[derive(Clone, Copy)]
pub struct Sorteio {
    pub pixel: u32,
    pub amostra: u32,
}

impl Sorteio {
    #[inline(always)]
    pub fn u(&self, rebatimento: u32, dimensao: u32) -> f32 {
        aleatorio(self.pixel, self.amostra, rebatimento, dimensao)
    }
}

/// Direção do hemisfério `z > 0` com densidade `cos θ / π` (`u1`, `u2` em `[0, 1)`).
#[inline(always)]
pub fn cosseno_no_hemisferio(u1: f32, u2: f32) -> V {
    let r = u1.sqrt();
    let fi = TAU * u2;
    [r * fi.cos(), r * fi.sin(), (1.0 - u1).max(0.0).sqrt()]
}

/// Direção dentro do cone de abertura `acos(cos_raio)` em volta de `centro`, uniforme no ângulo
/// sólido (o disco do sol).
#[inline(always)]
pub fn dentro_do_cone(centro: V, cos_raio: f32, u1: f32, u2: f32) -> V {
    let c = 1.0 - u1 * (1.0 - cos_raio);
    let s = (1.0 - c * c).max(0.0).sqrt();
    let fi = TAU * u2;
    do_espaco_tangente([s * fi.cos(), s * fi.sin(), c], centro)
}

/// Meio-vetor `h` da GGX com densidade `D(n·h) · (n·h)` em torno da normal `n`
/// (`alfa = rugosidade²`, a convenção da fase A). É a mesma função do pré-filtro do céu.
#[inline(always)]
pub fn meio_vetor_ggx(n: V, alfa: f32, u1: f32, u2: f32) -> V {
    do_espaco_tangente(amostra_ggx((u1, u2), alfa), n)
}

/// Densidade (em ângulo sólido, em torno de `n`) da direção `l` refletida de `v` num meio-vetor
/// sorteado por [`meio_vetor_ggx`]: `D(n·h) · (n·h) / (4 · v·h)`.
#[inline(always)]
pub fn densidade_da_ggx(n_h: f32, v_h: f32, alfa: f32) -> f32 {
    d_ggx(n_h, alfa) * n_h / (4.0 * v_h).max(1e-8)
}

/// Densidade do cosseno: `n·l / π`.
#[inline(always)]
pub fn densidade_do_cosseno(n_l: f32) -> f32 {
    n_l.max(0.0) / PI
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::realista::indireta::vetor::{comprimento, dot, normalizar};

    #[test]
    fn o_hash_tem_valores_fixos_para_o_wgsl_repetir() {
        // Se algum destes mudar, o WGSL do B2 tem de mudar junto (e as imagens de referência).
        // Conferidos com uma implementação independente (Python, aritmética de 32 bits).
        assert_eq!(
            pcg4d([0, 0, 0, 0]),
            [0x0f02_f829, 0x2d56_8769, 0x32b0_c43b, 0xd325_48ea]
        );
        assert_eq!(
            pcg4d([1, 2, 3, 4]),
            [0x3622_cd16, 0xf114_71d8, 0xe110_9b3f, 0x02b9_4c2f]
        );
        assert_eq!(hash(0, 0, 0, 0), 0x0f02_f829);
        assert_eq!(hash(1, 0, 0, 0), 0x0b3c_efc3);
        assert_eq!(hash(0, 1, 0, 0), 0x2a9d_71a8);
        assert_eq!(hash(1919 + 1080 * 1920, 63, 3, DIM_PIXEL_Y), 0xeaef_b8e4);
    }

    #[test]
    fn aleatorio_fica_em_0_1_e_e_uniforme() {
        let n = 200_000u32;
        let (mut soma, mut soma2, mut min, mut max) = (0.0f64, 0.0f64, 1.0f32, 0.0f32);
        let mut baldes = [0u32; 10];
        for i in 0..n {
            let u = aleatorio(i % 1920, i / 1920, 1, DIM_DIRECAO_U);
            assert!((0.0..1.0).contains(&u));
            soma += f64::from(u);
            soma2 += f64::from(u) * f64::from(u);
            min = min.min(u);
            max = max.max(u);
            baldes[(u * 10.0) as usize] += 1;
        }
        let media = soma / f64::from(n);
        let var = soma2 / f64::from(n) - media * media;
        assert!((media - 0.5).abs() < 0.005, "{media}");
        assert!((var - 1.0 / 12.0).abs() < 0.002, "{var}");
        assert!(min < 1e-4 && max > 0.9999);
        for b in baldes {
            assert!(
                (f64::from(b) / f64::from(n) - 0.1).abs() < 0.005,
                "{baldes:?}"
            );
        }
    }

    #[test]
    fn nenhum_par_de_pixels_do_1080p_repete_o_comeco_da_sequencia() {
        // A cadeia antiga (`pcg(pcg(pixel) + amostra)`) fazia 63 451 pares de pixels do 1080p
        // repetirem a sequência inteira com a amostra deslocada (medido na revisão do PR 39). Aqui:
        // os pares (amostra 0, amostra 1) de todos os pixels são distintos (chance de coincidência
        // por acaso entre 2 milhões de pares de 64 bits: ~1e-7).
        let n = 1920u32 * 1080;
        let mut chaves: Vec<u64> = (0..n)
            .map(|p| {
                u64::from(hash(p, 0, 1, DIM_DIRECAO_U)) << 32
                    | u64::from(hash(p, 1, 1, DIM_DIRECAO_U))
            })
            .collect();
        chaves.sort_unstable();
        assert!(chaves.windows(2).all(|w| w[0] != w[1]));
    }

    #[test]
    fn cada_dimensao_e_cada_rebatimento_sorteiam_numeros_diferentes() {
        let a = aleatorio(10, 3, 0, DIM_LOBO);
        assert_ne!(a, aleatorio(10, 3, 0, DIM_DIRECAO_U));
        assert_ne!(a, aleatorio(10, 3, 1, DIM_LOBO));
        assert_ne!(a, aleatorio(10, 4, 0, DIM_LOBO));
        assert_ne!(a, aleatorio(11, 3, 0, DIM_LOBO));
        // E o mesmo pedido dá sempre o mesmo número.
        assert_eq!(a, aleatorio(10, 3, 0, DIM_LOBO));
    }

    #[test]
    fn o_cosseno_sorteia_o_hemisferio_com_densidade_cos_sobre_pi() {
        // E[cos θ] = 2/3 e E[cos² θ] = 1/2 para a densidade cos θ / π.
        let n = 100_000u32;
        let (mut c1, mut c2) = (0.0f64, 0.0f64);
        for i in 0..n {
            let d = cosseno_no_hemisferio(
                aleatorio(i, 0, 0, DIM_DIRECAO_U),
                aleatorio(i, 0, 0, DIM_DIRECAO_V),
            );
            assert!((comprimento(d) - 1.0).abs() < 1e-5 && d[2] >= 0.0);
            c1 += f64::from(d[2]);
            c2 += f64::from(d[2]) * f64::from(d[2]);
        }
        assert!((c1 / f64::from(n) - 2.0 / 3.0).abs() < 0.005);
        assert!((c2 / f64::from(n) - 0.5).abs() < 0.005);
    }

    #[test]
    fn o_cone_do_sol_fica_dentro_do_cone() {
        let centro = normalizar([0.3, -0.5, 0.8]);
        let cos_raio = 0.999_989_2;
        let mut pior = 1.0f32;
        for i in 0..10_000u32 {
            let d = dentro_do_cone(
                centro,
                cos_raio,
                aleatorio(i, 0, 0, DIM_SOL_U),
                aleatorio(i, 0, 0, DIM_SOL_V),
            );
            pior = pior.min(dot(d, centro));
        }
        assert!(pior >= cos_raio - 1e-6, "{pior}");
    }

    #[test]
    fn a_densidade_da_ggx_integra_um_e_o_sorteio_obedece_a_ela() {
        // ∫ D(cos θ) cos θ dω = 1 sobre o hemisfério (a normalização da GGX).
        let alfa = 0.3f32 * 0.3;
        let passos = 200_000;
        let mut integral = 0.0f64;
        for k in 0..passos {
            let teta = (k as f64 + 0.5) / passos as f64 * std::f64::consts::FRAC_PI_2;
            let c = teta.cos() as f32;
            integral += f64::from(d_ggx(c, alfa))
                * f64::from(c)
                * std::f64::consts::TAU
                * teta.sin()
                * (std::f64::consts::FRAC_PI_2 / passos as f64);
        }
        assert!((integral - 1.0).abs() < 2e-3, "{integral}");
        // A fração dos meios-vetores com cos² θ_h ≥ x é (1 − x) / (1 + (α² − 1) x): a função de
        // distribuição que o sorteio inverte.
        let n = [0.0, 0.0, 1.0];
        let amostras = 100_000u32;
        let x = 0.9f32;
        let mut dentro = 0u32;
        for i in 0..amostras {
            let h = meio_vetor_ggx(
                n,
                alfa,
                aleatorio(i, 7, 0, DIM_DIRECAO_U),
                aleatorio(i, 7, 0, DIM_DIRECAO_V),
            );
            assert!((comprimento(h) - 1.0).abs() < 1e-4);
            if h[2] * h[2] >= x {
                dentro += 1;
            }
        }
        let esperado = (1.0 - x) / (1.0 + (alfa * alfa - 1.0) * x);
        assert!(
            (f64::from(dentro) / f64::from(amostras) - f64::from(esperado)).abs() < 0.01,
            "{dentro} {esperado}"
        );
    }
}
