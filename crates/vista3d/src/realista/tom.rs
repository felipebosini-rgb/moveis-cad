//! Exposição e curva de tom do modo Realista.
//!
//! # Exposição
//!
//! A cena é física (cd/m²). A exposição é manual, em EV (de ISO 100, `EV100`): o fator que
//! multiplica a radiância é `1 / (1,2 · 2^EV)`, a convenção de câmera de saturação (a luminância
//! que enche o sensor é `1,2 · 2^EV`). Um dia de sol tem EV 15; um interior com luz de janela,
//! de 10 a 13. É determinística: nenhuma adaptação automática, nada que dependa do quadro.
//!
//! # Curva: AgX
//!
//! AgX, de Troy Sobotka: a imagem passa por uma matriz de "inset" (dessatura os valores muito
//! altos de cada canal, o que evita o amarelamento de luzes saturadas), por um logaritmo com
//! faixa de −12,47 a +4,03 pontos de exposição em torno do cinza médio, por uma sigmoide (aqui
//! o polinômio de grau 6 de Benjamin Wrensch) e pela matriz inversa ("outset"). Escolhido em vez
//! do ACES por manter as cores de madeira e de pele sem os desvios de matiz do ACES. O shader
//! (`shader.wgsl`, função `agx`) é uma cópia desta função: a mesma sequência e as mesmas
//! constantes.

/// Fator que multiplica a radiância (cd/m²) para a exposição `ev`.
pub fn fator_de_exposicao(ev: f32) -> f32 {
    1.0 / (1.2 * 2.0f32.powf(ev))
}

/// Matriz "inset" do AgX (primárias sRGB), linha por linha.
pub const AGX_INSET: [[f32; 3]; 3] = [
    [0.842_479_06, 0.078_433_6, 0.079_223_745],
    [0.042_328_242, 0.878_468_64, 0.079_166_13],
    [0.042_375_654, 0.078_433_6, 0.879_143],
];
/// Matriz "outset" (a inversa da "inset").
pub const AGX_OUTSET: [[f32; 3]; 3] = [
    [1.196_879, -0.098_020_88, -0.099_029_74],
    [-0.052_896_85, 1.151_903_1, -0.098_961_18],
    [-0.052_971_635, -0.098_043_45, 1.151_073_7],
];
const AGX_EV_MINIMO: f32 = -12.473_93;
const AGX_EV_MAXIMO: f32 = 4.026_069;

fn mat_vec(m: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

/// Polinômio de grau 6 que aproxima a sigmoide do AgX (entrada em 0..1).
fn contraste_agx(x: f32) -> f32 {
    let x2 = x * x;
    let x4 = x2 * x2;
    15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x
        - 0.00232
}

/// Radiância (já exposta, linear, 1,0 = branco da cena) → valor de exibição **linear** do sRGB
/// (antes da codificação sRGB), em 0..1.
pub fn agx(rgb: [f32; 3]) -> [f32; 3] {
    let v = mat_vec(&AGX_INSET, rgb);
    let mut c = [0.0f32; 3];
    for k in 0..3 {
        let x = v[k].max(1e-10).log2().clamp(AGX_EV_MINIMO, AGX_EV_MAXIMO);
        let x = (x - AGX_EV_MINIMO) / (AGX_EV_MAXIMO - AGX_EV_MINIMO);
        c[k] = contraste_agx(x);
    }
    let o = mat_vec(&AGX_OUTSET, c);
    // A sigmoide do AgX entrega valores com gama 2,2; volta ao linear.
    [
        o[0].max(0.0).powf(2.2).min(1.0),
        o[1].max(0.0).powf(2.2).min(1.0),
        o[2].max(0.0).powf(2.2).min(1.0),
    ]
}

/// Codificação sRGB (linear → sRGB) de um canal.
pub fn codificar_srgb(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.003_130_8 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn exposicao_segue_a_convencao_de_camera() {
        // EV 0: 1 / 1,2; cada EV a mais divide por dois.
        assert!((fator_de_exposicao(0.0) - 1.0 / 1.2).abs() < 1e-6);
        assert!((fator_de_exposicao(1.0) * 2.0 - fator_de_exposicao(0.0)).abs() < 1e-6);
        // Sol a pino (100 mil lux) em branco difuso (albedo 0,9): ~28 mil nits; a EV 15 fica perto de 0,7.
        let v = 28_648.0 * fator_de_exposicao(15.0);
        assert!(v > 0.6 && v < 0.8, "{v}");
    }

    #[test]
    #[allow(clippy::needless_range_loop)]
    fn outset_e_a_inversa_do_inset() {
        for (i, linha) in AGX_OUTSET.iter().enumerate() {
            for j in 0..3 {
                let s: f32 = (0..3).map(|k| linha[k] * AGX_INSET[k][j]).sum();
                let esperado = if i == j { 1.0 } else { 0.0 };
                assert!((s - esperado).abs() < 2e-4, "{i}{j}: {s}");
            }
        }
    }

    #[test]
    fn agx_e_neutro_monotono_e_limitado() {
        // Cinza continua cinza.
        for x in [0.01f32, 0.18, 0.5, 1.0, 4.0] {
            let c = agx([x; 3]);
            assert!(
                (c[0] - c[1]).abs() < 2e-3 && (c[1] - c[2]).abs() < 2e-3,
                "{x}: {c:?}"
            );
        }
        // Monótono e dentro de 0..1.
        let mut anterior = -1.0;
        for i in 0..200 {
            let x = 0.001 * 1.05f32.powi(i);
            let y = agx([x; 3])[1];
            assert!((0.0..=1.0).contains(&y), "{x} -> {y}");
            assert!(y >= anterior - 1e-6, "{x}: {y} < {anterior}");
            anterior = y;
        }
        // Preto e luz altíssima.
        assert!(agx([0.0; 3])[1] < 0.01);
        assert!(agx([1000.0; 3])[1] > 0.95);
        // O cinza médio (0,18) fica perto de 0,18 em exibição linear (sRGB ~ 0,46).
        let m = agx([0.18; 3])[1];
        assert!(m > 0.10 && m < 0.30, "{m}");
        // Cores saturadas muito claras ficam menos saturadas: o vermelho forte vaza para os outros canais.
        let c = agx([8.0, 0.2, 0.2]);
        assert!(c[1] > 0.05 && c[0] > c[1] && c[0] <= 1.0, "{c:?}");
    }

    #[test]
    fn srgb_codifica_como_a_norma() {
        assert_eq!(codificar_srgb(0.0), 0.0);
        assert!((codificar_srgb(1.0) - 1.0).abs() < 1e-6);
        assert!((codificar_srgb(0.2140) - 0.5).abs() < 0.002);
        assert!((codificar_srgb(0.001) - 0.01292).abs() < 1e-6);
    }
}
