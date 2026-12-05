//! A **janela** de um bloco dentro de uma imagem maior: a matriz que leva o recorte da imagem
//! inteira para o recorte do bloco, de modo que cada pixel do bloco seja o pixel correspondente da
//! imagem inteira (mesma projeção, mesmo centro de pixel). É o que permite exportar uma imagem maior
//! que o limite de textura do dispositivo em blocos (ver [`crate::exportacao`]).
//!
//! A matriz age no espaço de recorte (`clip' = J · clip`): `x' = sx · x + tx · w`, `y' = sy · y +
//! ty · w`. Vale para a perspectiva e para a paralela, e não mexe em `z` nem em `w`.

use crate::matematica::{IDENTIDADE, Mat4, multiplicar};

/// Onde um alvo de `largura × altura` pixels fica dentro da imagem inteira.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JanelaImagem {
    /// Posição do canto superior esquerdo do alvo na imagem inteira, em pixels.
    pub x: u32,
    pub y: u32,
    /// Tamanho da imagem inteira, em pixels.
    pub largura_total: u32,
    pub altura_total: u32,
}

impl JanelaImagem {
    /// A matriz de recorte da janela para um alvo `largura × altura`.
    pub fn matriz(&self, largura: u32, altura: u32) -> Mat4 {
        let (lt, at) = (
            f64::from(self.largura_total.max(1)),
            f64::from(self.altura_total.max(1)),
        );
        let (l, a) = (f64::from(largura.max(1)), f64::from(altura.max(1)));
        let (x0, y0) = (f64::from(self.x), f64::from(self.y));
        // O alvo cobre, em NDC da imagem inteira, x de 2 x0 / Lt - 1 a 2 (x0 + l) / Lt - 1 e, no
        // y (que cresce para cima), de 1 - 2 (y0 + a) / At a 1 - 2 y0 / At.
        let sx = lt / l;
        let sy = at / a;
        let centro_x = (2.0 * x0 + l) / lt - 1.0;
        let centro_y = 1.0 - (2.0 * y0 + a) / at;
        let mut m = IDENTIDADE;
        m[0] = sx;
        m[12] = -centro_x * sx;
        m[5] = sy;
        m[13] = -centro_y * sy;
        m
    }

    /// `J · m`: leva uma matriz (visão-projeção, projeção) da imagem inteira para a do alvo.
    pub fn aplicar(&self, m: &Mat4, largura: u32, altura: u32) -> Mat4 {
        multiplicar(&self.matriz(largura, altura), m)
    }
}

/// `m` com a janela aplicada, se houver.
pub fn com_janela(m: &Mat4, janela: Option<&JanelaImagem>, largura: u32, altura: u32) -> Mat4 {
    match janela {
        Some(j) => j.aplicar(m, largura, altura),
        None => *m,
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::camera::CameraVista;
    use crate::matematica::recortar;
    use modelo::Projecao;

    fn pixel(m: &Mat4, p: [f64; 3], l: u32, a: u32) -> [f64; 2] {
        let c = recortar(m, p);
        [
            (c[0] / c[3] * 0.5 + 0.5) * f64::from(l),
            (0.5 - c[1] / c[3] * 0.5) * f64::from(a),
        ]
    }

    #[test]
    fn cada_pixel_do_bloco_e_o_da_imagem_inteira() {
        for projecao in [
            Projecao::Perspectiva {
                campo_de_visao: 52.0,
            },
            Projecao::Ortogonal { altura: 3000.0 },
        ] {
            let cam = CameraVista {
                olho: [2550.0, 1000.0, 1500.0],
                alvo: [2150.0, 3400.0, 1080.0],
                cima: [0.0, 0.0, 1.0],
                projecao,
                perto: 100.0,
                longe: 30_000.0,
            };
            let (lt, at) = (3840, 2160);
            let vp = cam.matriz_visao_projecao(f64::from(lt) / f64::from(at));
            for (x, y, l, a) in [
                (0, 0, 3840, 2160),
                (640, 544, 1984, 1500),
                (3000, 1700, 840, 460),
            ] {
                let j = JanelaImagem {
                    x,
                    y,
                    largura_total: lt,
                    altura_total: at,
                };
                let vp_j = j.aplicar(&vp, l, a);
                for p in [
                    [2000.0, 3000.0, 900.0],
                    [3500.0, 2500.0, 1500.0],
                    [1000.0, 3300.0, 100.0],
                ] {
                    let inteira = pixel(&vp, p, lt, at);
                    let do_bloco = pixel(&vp_j, p, l, a);
                    assert!(
                        (inteira[0] - f64::from(x) - do_bloco[0]).abs() < 1e-6,
                        "{projecao:?}"
                    );
                    assert!((inteira[1] - f64::from(y) - do_bloco[1]).abs() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn a_janela_inteira_e_a_identidade() {
        let j = JanelaImagem {
            x: 0,
            y: 0,
            largura_total: 1920,
            altura_total: 1080,
        };
        assert_eq!(j.matriz(1920, 1080), IDENTIDADE);
        assert_eq!(com_janela(&IDENTIDADE, None, 5, 5), IDENTIDADE);
    }
}
