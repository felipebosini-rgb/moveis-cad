//! Plano de corte em milímetros (Z para cima). O mesmo critério de `vista3d::PlanoDeCorte`: a normal aponta
//! para o lado que **fica**, e um ponto `p` fica se `(p - ponto) · normal >= 0`. Este crate não depende de
//! `vista3d` (ele puxa wgpu); a conversão entre os dois fica no app (PR 2).

/// Um ponto ou vetor `[x, y, z]` em milímetros.
pub type V3 = [f64; 3];

/// Plano de corte: o que fica do lado da normal é desenhado, o outro lado é retirado.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plano {
    normal: V3,
    ponto: V3,
    /// Só no corte vertical por dois pontos: de onde a horizontal da vista conta (o `a` quando fica o lado
    /// esquerdo, o `b` quando fica o direito), como em `cad2d::vistas::gerar_corte`. `None` em todo `Plano::novo`
    /// (deitado, em pé ou inclinado).
    origem_h: Option<V3>,
}

impl Plano {
    /// Plano com normal e ponto dados (mm). `None` se a normal é nula ou não é finita, ou se o ponto não é
    /// finito. A normal é normalizada.
    pub fn novo(normal: V3, ponto: V3) -> Option<Plano> {
        let tamanho =
            (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        let finitos = normal.iter().chain(ponto.iter()).all(|v| v.is_finite());
        if !finitos || !tamanho.is_finite() || tamanho <= 1e-12 {
            return None;
        }
        Some(Plano {
            normal: [
                normal[0] / tamanho,
                normal[1] / tamanho,
                normal[2] / tamanho,
            ],
            ponto,
            origem_h: None,
        })
    }

    /// Plano horizontal na cota `altura` (mm). Fica abaixo dele, como na planta: o que está acima é retirado.
    pub fn horizontal(altura: f64) -> Option<Plano> {
        Plano::novo([0.0, 0.0, -1.0], [0.0, 0.0, altura])
    }

    /// Plano vertical por dois pontos (só x e y contam), com a normal perpendicular à reta `a`-`b`.
    /// `lado_esquerdo` escolhe o lado que fica (o esquerdo da direção de `a` para `b`). `None` se os pontos
    /// coincidem em planta.
    pub fn vertical_por_dois_pontos(a: V3, b: V3, lado_esquerdo: bool) -> Option<Plano> {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let tamanho = (dx * dx + dy * dy).sqrt();
        if !tamanho.is_finite() || tamanho <= 1e-9 {
            return None;
        }
        // A esquerda da direção (dx, dy) é (-dy, dx).
        let s = if lado_esquerdo { 1.0 } else { -1.0 };
        // A horizontal do quadro conta do `a` (lado esquerdo, olhando na direção de `a` para `b`) ou do `b`
        // (lado direito, olhando para trás), como `Olhar::ParaEsquerda` e `Olhar::ParaDireita` do cad2d.
        let origem_h = if lado_esquerdo { a } else { b };
        Plano::novo([-dy * s, dx * s, 0.0], [a[0], a[1], 0.0]).map(|p| Plano {
            origem_h: Some([origem_h[0], origem_h[1], 0.0]),
            ..p
        })
    }

    /// A normal unitária, apontando para o lado que fica.
    pub fn normal(&self) -> V3 {
        self.normal
    }

    /// Um ponto do plano (mm).
    pub fn ponto(&self) -> V3 {
        self.ponto
    }

    /// A origem da horizontal no corte vertical por dois pontos (ver o campo). `None` nos demais planos.
    pub fn origem_h(&self) -> Option<V3> {
        self.origem_h
    }

    /// Distância (mm) do ponto ao plano, positiva do lado que fica.
    pub fn distancia(&self, p: V3) -> f64 {
        (p[0] - self.ponto[0]) * self.normal[0]
            + (p[1] - self.ponto[1]) * self.normal[1]
            + (p[2] - self.ponto[2]) * self.normal[2]
    }

    /// `true` se o ponto fica do lado mantido. O que está exatamente no plano fica.
    pub fn fica(&self, p: V3) -> bool {
        self.distancia(p) >= 0.0
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn novo_normaliza_e_recusa_normal_nula_ou_nao_finita() {
        let p = Plano::novo([0.0, 0.0, -4.0], [0.0; 3]).unwrap();
        assert_eq!(p.normal(), [0.0, 0.0, -1.0]);
        assert!(Plano::novo([0.0; 3], [0.0; 3]).is_none());
        assert!(Plano::novo([f64::NAN, 0.0, 1.0], [0.0; 3]).is_none());
        assert!(Plano::novo([0.0, 0.0, 1.0], [f64::INFINITY, 0.0, 0.0]).is_none());
    }

    #[test]
    fn horizontal_mantem_o_que_fica_abaixo() {
        let p = Plano::horizontal(1500.0).unwrap();
        assert!(p.fica([0.0, 0.0, 0.0]));
        assert!(p.fica([10.0, -3.0, 1500.0]));
        assert!(!p.fica([0.0, 0.0, 1500.5]));
    }

    #[test]
    fn vertical_por_dois_pontos_escolhe_o_lado() {
        // Reta de (0,0) a (1000,0): a esquerda da direção é +y.
        let esq = Plano::vertical_por_dois_pontos([0.0; 3], [1000.0, 0.0, 0.0], true).unwrap();
        assert_eq!(esq.normal(), [0.0, 1.0, 0.0]);
        assert!(esq.fica([500.0, 200.0, 0.0]));
        assert!(
            Plano::vertical_por_dois_pontos([5.0, 5.0, 0.0], [5.0, 5.0, 900.0], true).is_none()
        );
    }

    #[test]
    fn origem_da_horizontal_e_o_a_ou_o_b_conforme_o_lado() {
        let (a, b) = ([100.0, 0.0, 0.0], [1100.0, 0.0, 0.0]);
        let esq = Plano::vertical_por_dois_pontos(a, b, true).unwrap();
        assert_eq!(esq.origem_h(), Some([100.0, 0.0, 0.0]));
        let dir = Plano::vertical_por_dois_pontos(a, b, false).unwrap();
        assert_eq!(dir.origem_h(), Some([1100.0, 0.0, 0.0]));
        assert_eq!(Plano::horizontal(1500.0).unwrap().origem_h(), None);
    }
}
