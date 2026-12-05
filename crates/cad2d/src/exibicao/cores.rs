//! Cores: a paleta ACI do AutoCAD em RGB.

/// Cor resolvida de uma primitiva: o índice ACI (1 a 255; 0 quando a cor é RGB) e o `0xRRGGBB`
/// para pintar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CorExibicao {
    pub aci: i32,
    pub rgb: u32,
}

impl CorExibicao {
    /// Cor da paleta ACI (de 1 a 255; fora disso vale branco).
    pub fn de_aci(aci: i32) -> Self {
        CorExibicao {
            aci,
            rgb: rgb_do_aci(aci),
        }
    }

    /// Cor verdadeira.
    pub fn de_rgb(rgb: u32) -> Self {
        CorExibicao {
            aci: 0,
            rgb: rgb & 0xFF_FFFF,
        }
    }
}

/// O RGB (`0xRRGGBB`) do índice ACI de 1 a 255, pela paleta padrão do AutoCAD: 1 a 9 fixas,
/// 10 a 249 por matiz (de 15 em 15 graus), brilho e saturação, 250 a 255 cinzas. Fora de 1 a 255
/// vale branco.
pub fn rgb_do_aci(aci: i32) -> u32 {
    const FIXAS: [u32; 9] = [
        0xFF0000, 0xFFFF00, 0x00FF00, 0x00FFFF, 0x0000FF, 0xFF00FF, 0xFFFFFF, 0x414141, 0x808080,
    ];
    const CINZAS: [u32; 6] = [0x333333, 0x505050, 0x696969, 0x828282, 0xBEBEBE, 0xFFFFFF];
    const BRILHO: [i64; 5] = [255, 189, 129, 104, 79];
    if (1..=9).contains(&aci) {
        return FIXAS[(aci - 1) as usize];
    }
    if (250..=255).contains(&aci) {
        return CINZAS[(aci - 250) as usize];
    }
    if !(10..=249).contains(&aci) {
        return 0xFFFFFF;
    }
    let matiz = i64::from(aci / 10 - 1); // 0..23, de 15 em 15 graus
    let v = BRILHO[((aci % 10) / 2) as usize];
    let mn = if aci % 2 == 1 { v * 2 / 3 } else { 0 };
    let h = matiz as f64 * 15.0 / 60.0;
    let setor = h.trunc() as i64;
    let fr = h - setor as f64;
    let sobe = (mn as f64 + (v - mn) as f64 * fr).trunc() as i64;
    let desce = (v as f64 - (v - mn) as f64 * fr).trunc() as i64;
    let (r, g, b) = match setor {
        0 => (v, sobe, mn),
        1 => (desce, v, mn),
        2 => (mn, v, sobe),
        3 => (mn, desce, v),
        4 => (sobe, mn, v),
        _ => (v, mn, desce),
    };
    ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn paleta_conhecida() {
        assert_eq!(rgb_do_aci(1), 0xFF0000);
        assert_eq!(rgb_do_aci(7), 0xFFFFFF);
        assert_eq!(rgb_do_aci(8), 0x414141);
        assert_eq!(rgb_do_aci(10), 0xFF0000);
        assert_eq!(rgb_do_aci(11), 0xFFAAAA);
        assert_eq!(rgb_do_aci(30), 0xFF7F00);
        assert_eq!(rgb_do_aci(130), 0x00FFFF);
        assert_eq!(rgb_do_aci(250), 0x333333);
        assert_eq!(rgb_do_aci(0), 0xFFFFFF);
        assert_eq!(rgb_do_aci(300), 0xFFFFFF);
    }
}
