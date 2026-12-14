//! Plano de corte da vista 3D.
//!
//! O que fica do lado retirado do plano não é desenhado e também não entra na imagem de id (não se
//! seleciona o que está escondido). Nada muda no modelo: o corte é um jeito de olhar, como a câmera.
//! Na face de trás que aparece pelo corte, pinta-se a tampa (ver `shader.wgsl`).
//!
//! As coordenadas são as da cena (mm, absolutas). O renderizador converte para relativas à origem
//! da malha na hora de enviar o uniforme.

use crate::matematica::V3;

/// Plano de corte: a normal aponta para o lado que **fica**; um ponto `p` fica se
/// `(p - ponto) · normal >= 0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanoDeCorte {
    normal: V3,
    ponto: V3,
}

impl PlanoDeCorte {
    /// Plano horizontal na cota `altura` (mm, absoluta). Fica abaixo dele, como na planta:
    /// o que está acima é retirado.
    pub fn horizontal(altura: f64) -> Self {
        PlanoDeCorte {
            normal: [0.0, 0.0, -1.0],
            ponto: [0.0, 0.0, altura],
        }
    }

    /// Plano com normal e ponto dados. `None` se a normal é nula ou não é finita, ou se o ponto
    /// não é finito. A normal é normalizada.
    pub fn novo(normal: V3, ponto: V3) -> Option<Self> {
        let tamanho =
            (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        let finitos = normal.iter().chain(ponto.iter()).all(|v| v.is_finite());
        if !finitos || !tamanho.is_finite() || tamanho <= 1e-12 {
            return None;
        }
        Some(PlanoDeCorte {
            normal: [
                normal[0] / tamanho,
                normal[1] / tamanho,
                normal[2] / tamanho,
            ],
            ponto,
        })
    }

    /// A normal unitária, apontando para o lado que fica.
    pub fn normal(&self) -> V3 {
        self.normal
    }

    /// Um ponto do plano (cena, mm).
    pub fn ponto(&self) -> V3 {
        self.ponto
    }

    /// `true` se o ponto (cena, mm) fica do lado mantido.
    pub fn fica(&self, p: V3) -> bool {
        let d = [
            p[0] - self.ponto[0],
            p[1] - self.ponto[1],
            p[2] - self.ponto[2],
        ];
        d[0] * self.normal[0] + d[1] * self.normal[1] + d[2] * self.normal[2] >= 0.0
    }

    /// A normal e a distância do plano relativas à `origem` da malha: `(normal, d)` com
    /// "fica" = `normal · p_rel >= d`, sendo `p_rel = p - origem`.
    pub fn relativo_a(&self, origem: V3) -> (V3, f64) {
        let ponto_rel = [
            self.ponto[0] - origem[0],
            self.ponto[1] - origem[1],
            self.ponto[2] - origem[2],
        ];
        let d = ponto_rel[0] * self.normal[0]
            + ponto_rel[1] * self.normal[1]
            + ponto_rel[2] * self.normal[2];
        (self.normal, d)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn horizontal_mantem_o_que_fica_abaixo() {
        let c = PlanoDeCorte::horizontal(1500.0);
        assert!(c.fica([0.0, 0.0, 0.0]));
        assert!(c.fica([10.0, -3.0, 1500.0]));
        assert!(!c.fica([0.0, 0.0, 1500.5]));
        assert!(!c.fica([0.0, 0.0, 2800.0]));
    }

    #[test]
    fn novo_normaliza_e_recusa_normal_nula_ou_nao_finita() {
        let c = PlanoDeCorte::novo([0.0, 0.0, -4.0], [0.0; 3]).unwrap();
        assert_eq!(c.normal(), [0.0, 0.0, -1.0]);
        assert!(PlanoDeCorte::novo([0.0; 3], [0.0; 3]).is_none());
        assert!(PlanoDeCorte::novo([f64::NAN, 0.0, 1.0], [0.0; 3]).is_none());
        assert!(PlanoDeCorte::novo([0.0, 0.0, 1.0], [f64::INFINITY, 0.0, 0.0]).is_none());
    }

    #[test]
    fn relativo_a_origem_desloca_a_distancia() {
        let c = PlanoDeCorte::horizontal(1500.0);
        // Origem 1000 mm acima do chão: o plano fica a 500 mm dela, e "fica" é z_rel <= 500,
        // ou seja, -z_rel >= -500.
        let (n, d) = c.relativo_a([0.0, 0.0, 1000.0]);
        assert_eq!(n, [0.0, 0.0, -1.0]);
        assert!((d - (-500.0)).abs() < 1e-9);
        // Um ponto de cena em z=1500 tem z_rel=500: fica (-500 >= -500).
        let z_rel = 1500.0 - 1000.0;
        assert!(z_rel * n[2] >= d);
    }
}
