//! Cadeia de mipmaps feita na CPU, de forma determinística (média 2x2, sem nenhum aleatório).
//!
//! A cor é calculada **em luz linear** (a média de valores sRGB escurece/clareia errado) e o
//! alfa (a rugosidade) é média simples; o normal é a média dos vetores, renormalizada.

use std::sync::OnceLock;

/// sRGB (0..255) → linear, por tabela.
fn tabela_srgb_para_linear() -> &'static [f32; 256] {
    static T: OnceLock<[f32; 256]> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = [0.0f32; 256];
        for (i, v) in t.iter_mut().enumerate() {
            *v = crate::realista::materiais::srgb_para_linear(i as u8);
        }
        t
    })
}

const PASSOS_LINEAR: usize = 4096;

/// Linear (quantizado em 4096 passos) → sRGB 0..255, por tabela.
fn tabela_linear_para_srgb() -> &'static [u8; PASSOS_LINEAR + 1] {
    static T: OnceLock<[u8; PASSOS_LINEAR + 1]> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = [0u8; PASSOS_LINEAR + 1];
        for (i, v) in t.iter_mut().enumerate() {
            let l = i as f32 / PASSOS_LINEAR as f32;
            let s = if l <= 0.003_130_8 {
                l * 12.92
            } else {
                1.055 * l.powf(1.0 / 2.4) - 0.055
            };
            *v = (s * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
        }
        t
    })
}

/// sRGB 8 bits → linear.
pub fn srgb8_para_linear(v: u8) -> f32 {
    tabela_srgb_para_linear()[usize::from(v)]
}

/// Linear → sRGB 8 bits (arredondado).
pub fn linear_para_srgb8(l: f32) -> u8 {
    let i = (l.clamp(0.0, 1.0) * PASSOS_LINEAR as f32 + 0.5) as usize;
    tabela_linear_para_srgb()[i.min(PASSOS_LINEAR)]
}

/// Um nível de mip de cor (RGBA8: sRGB e rugosidade) a partir do anterior, `lado` × `lado` →
/// `lado/2`. `lado` é potência de dois ≥ 2.
pub fn reduzir_cor(origem: &[u8], lado: u32) -> Vec<u8> {
    let (l, n) = (lado as usize, (lado / 2).max(1) as usize);
    let mut saida = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let mut rgb = [0.0f32; 3];
            let mut a = 0.0f32;
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let i = ((2 * y + dy).min(l - 1) * l + (2 * x + dx).min(l - 1)) * 4;
                for k in 0..3 {
                    rgb[k] += srgb8_para_linear(origem[i + k]);
                }
                a += f32::from(origem[i + 3]);
            }
            let o = (y * n + x) * 4;
            for k in 0..3 {
                saida[o + k] = linear_para_srgb8(rgb[k] * 0.25);
            }
            saida[o + 3] = (a * 0.25 + 0.5) as u8;
        }
    }
    saida
}

/// Abaixo deste comprimento, a **média** de normais é ruído de arredondamento (dois degraus de 8
/// bits): a redução devolve a normal plana (0, 0, 1). É o limiar de `fs_mip_normal` (gerador) e de
/// `reamostrar_com` (normal).
pub const MEDIA_NULA_DE_NORMAL: f32 = 0.02;

/// Um nível de mip de normais (RGB = vetor × 0,5 + 0,5), renormalizando a média. Quando a média é
/// quase nula (normais que se anulam), a saída é a plana (0, 0, 1).
pub fn reduzir_normal(origem: &[u8], lado: u32) -> Vec<u8> {
    let (l, n) = (lado as usize, (lado / 2).max(1) as usize);
    let mut saida = vec![255u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let mut v = [0.0f32; 3];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let i = ((2 * y + dy).min(l - 1) * l + (2 * x + dx).min(l - 1)) * 4;
                for k in 0..3 {
                    v[k] += f32::from(origem[i + k]) / 255.0 * 2.0 - 1.0;
                }
            }
            // A soma de 4 vetores: a média tem comprimento `comp / 4`.
            let comp = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            let d = if comp * 0.25 < MEDIA_NULA_DE_NORMAL {
                [0.0, 0.0, 1.0]
            } else {
                [v[0] / comp, v[1] / comp, v[2] / comp]
            };
            let o = (y * n + x) * 4;
            for k in 0..3 {
                saida[o + k] = ((d[k] * 0.5 + 0.5) * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
            }
        }
    }
    saida
}

/// Quantos níveis tem uma cadeia que vai de `lado` até 1 x 1.
pub fn niveis_da_cadeia(lado: u32) -> u32 {
    lado.max(1).ilog2() + 1
}

/// Bytes de uma cadeia completa RGBA8 de `lado`.
pub fn bytes_da_cadeia(lado: u32) -> u64 {
    (0..niveis_da_cadeia(lado))
        .map(|n| {
            let l = u64::from((lado >> n).max(1));
            l * l * 4
        })
        .sum()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_ida_e_a_volta_srgb_linear_confere() {
        for v in 0..=255u8 {
            assert_eq!(linear_para_srgb8(srgb8_para_linear(v)), v, "{v}");
        }
    }

    #[test]
    fn a_media_de_preto_e_branco_e_feita_em_luz_linear() {
        // Preto e branco em xadrez: a média em luz vale 0,5 linear = 188 em sRGB (e não 128).
        let origem = vec![
            0, 0, 0, 100, 255, 255, 255, 100, 255, 255, 255, 100, 0, 0, 0, 200,
        ];
        let r = reduzir_cor(&origem, 2);
        assert_eq!(r.len(), 4);
        assert_eq!(&r[..3], &[188, 188, 188]);
        // O alfa (rugosidade) é média simples: (100 + 100 + 100 + 200) / 4.
        assert_eq!(r[3], 125);
    }

    #[test]
    fn os_niveis_vao_ate_um_texel_e_os_bytes_somam() {
        assert_eq!(niveis_da_cadeia(1024), 11);
        assert_eq!(niveis_da_cadeia(1), 1);
        assert_eq!(bytes_da_cadeia(4), (16 + 4 + 1) * 4);
        let mut n = vec![0u8; 4 * 4 * 4];
        for p in n.chunks_mut(4) {
            p.copy_from_slice(&[128, 128, 255, 255]);
        }
        let r = reduzir_normal(&n, 4);
        assert_eq!(r.len(), 2 * 2 * 4);
        assert_eq!(&r[..4], &[128, 128, 255, 255]);
    }

    #[test]
    fn normais_que_se_anulam_no_mip_viram_a_plana() {
        // Quatro normais em +x, −x, +y e −y: a média é zero. Em bytes, cada zero é 128 (o resíduo
        // de arredondamento é menor que o limiar), e a saída é a plana (0, 0, 1) = (128, 128, 255).
        let origem = vec![
            255, 128, 128, 255, 0, 128, 128, 255, 128, 255, 128, 255, 128, 0, 128, 255,
        ];
        let r = reduzir_normal(&origem, 2);
        assert_eq!(&r[..4], &[128, 128, 255, 255]);
    }

    #[test]
    fn normais_opostas_se_anulam_ao_reduzir_sem_dividir_por_zero() {
        // Duas inclinadas para lados opostos: a média tem o eixo z e é renormalizada.
        let origem = vec![
            200, 128, 200, 255, 56, 128, 200, 255, 200, 128, 200, 255, 56, 128, 200, 255,
        ];
        let r = reduzir_normal(&origem, 2);
        assert!((i32::from(r[0]) - 128).abs() <= 1, "{r:?}");
        assert!(r[2] > 250);
    }
}
