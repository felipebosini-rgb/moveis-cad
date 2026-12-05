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
//! O hash é o PCG de saída `RXS-M-XS` de 32 bits (O'Neill, 2014), na forma de uma passada só (a
//! que Jarzynski e Olano, 2020, recomendam como hash de GPU). `aleatorio` encadeia quatro
//! passadas, uma por inteiro:
//!
//! ```text
//! h = pcg(pixel)
//! h = pcg(h + amostra)
//! h = pcg(h + rebatimento)
//! h = pcg(h + dimensao)
//! u = (h >> 8) · 2⁻²⁴            // em [0, 1), exato em f32
//! ```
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
/// Escolha de uma luz artificial.
pub const DIM_LUZ: u32 = 6;
/// Primeiro número do ponto sorteado na luz (a fita usa só este).
pub const DIM_LUZ_U: u32 = 7;
/// Segundo número do ponto sorteado na luz.
pub const DIM_LUZ_V: u32 = 8;
/// Deslocamento do raio da câmera dentro do pixel, em x (só com `rebatimento` 0).
pub const DIM_PIXEL_X: u32 = 9;
/// Deslocamento do raio da câmera dentro do pixel, em y (só com `rebatimento` 0).
pub const DIM_PIXEL_Y: u32 = 10;

/// O hash PCG de uma passada (ver o [módulo](self)).
#[inline(always)]
pub fn pcg(v: u32) -> u32 {
    let s = v.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let w = ((s >> ((s >> 28) + 4)) ^ s).wrapping_mul(277_803_737);
    (w >> 22) ^ w
}

/// O hash de quatro inteiros (ver o [módulo](self)).
#[inline(always)]
pub fn hash(pixel: u32, amostra: u32, rebatimento: u32, dimensao: u32) -> u32 {
    let mut h = pcg(pixel);
    h = pcg(h.wrapping_add(amostra));
    h = pcg(h.wrapping_add(rebatimento));
    pcg(h.wrapping_add(dimensao))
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
        assert_eq!(pcg(0), 0x07bb_2fe2);
        assert_eq!(pcg(1), 0xa8be_ea3c);
        assert_eq!(hash(0, 0, 0, 0), 0x8d32_4821);
        assert_eq!(hash(1919 + 1080 * 1920, 63, 3, DIM_PIXEL_Y), 0x5865_e8ce);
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
