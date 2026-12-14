//! Plano de corte da vista 3D.
//!
//! O que fica do lado retirado do plano não é desenhado e também não entra na imagem de id (não se
//! seleciona o que está escondido). Nada muda no modelo: o corte é um jeito de olhar, como a câmera.
//! Na face de trás que aparece pelo corte, pinta-se a tampa (ver `shader.wgsl`).
//!
//! As coordenadas são as da cena (mm, absolutas). O renderizador converte para relativas à origem
//! da malha na hora de enviar o uniforme.

use crate::cena::MalhaMundo;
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

    /// Distância (mm) do ponto (cena) ao plano, positiva do lado que fica.
    pub fn distancia(&self, p: V3) -> f64 {
        (p[0] - self.ponto[0]) * self.normal[0]
            + (p[1] - self.ponto[1]) * self.normal[1]
            + (p[2] - self.ponto[2]) * self.normal[2]
    }

    /// `true` se o ponto (cena, mm) fica do lado mantido (a distância é `>= 0`; o que está
    /// exatamente no plano fica).
    pub fn fica(&self, p: V3) -> bool {
        self.distancia(p) >= 0.0
    }

    /// O mesmo plano com o lado retirado trocado (inverte a normal, mantém o ponto).
    pub fn invertido(self) -> Self {
        PlanoDeCorte {
            normal: [-self.normal[0], -self.normal[1], -self.normal[2]],
            ponto: self.ponto,
        }
    }

    /// O plano andado `mm` ao longo da normal, isto é, para o lado que fica (na horizontal,
    /// positivo desce o plano).
    pub fn deslocado(self, mm: f64) -> Self {
        PlanoDeCorte {
            normal: self.normal,
            ponto: [
                self.ponto[0] + self.normal[0] * mm,
                self.ponto[1] + self.normal[1] * mm,
                self.ponto[2] + self.normal[2] * mm,
            ],
        }
    }

    /// Plano vertical por dois pontos (só `x` e `y` contam), com a normal perpendicular à reta
    /// `a`-`b`. `lado_esquerdo` escolhe qual lado fica (esquerdo da direção de `a` para `b`).
    /// `None` se os pontos coincidem em planta.
    pub fn vertical_por_dois_pontos(a: V3, b: V3, lado_esquerdo: bool) -> Option<Self> {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let tamanho = (dx * dx + dy * dy).sqrt();
        if !tamanho.is_finite() || tamanho <= 1e-9 {
            return None;
        }
        // Esquerda da direção (dx, dy) é (-dy, dx).
        let s = if lado_esquerdo { 1.0 } else { -1.0 };
        let normal = [-dy * s, dx * s, 0.0];
        PlanoDeCorte::novo(normal, [a[0], a[1], 0.0])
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

/// Segmentos em que o plano corta a malha (cena, mm). Um triângulo que cruza o plano dá um
/// segmento; os que não cruzam não dão nada. Um vértice exatamente no plano conta como do lado
/// que fica, e a aresta que o toca gera o ponto no próprio vértice. É a linha do corte, calculada
/// na CPU.
pub fn segmentos_do_corte(malha: &MalhaMundo, plano: &PlanoDeCorte) -> Vec<(V3, V3)> {
    let mut saida = Vec::new();
    for t in &malha.triangulos {
        let v = t.map(|i| malha.posicoes[i as usize]);
        let d = v.map(|p| plano.distancia(p));
        let mut pontos = [[0.0; 3]; 2];
        let mut n = 0;
        for k in 0..3 {
            let (a, b) = (k, (k + 1) % 3);
            let (da, db) = (d[a], d[b]);
            if (da >= 0.0) != (db >= 0.0) && n < 2 {
                let f = da / (da - db);
                pontos[n] = [
                    v[a][0] + (v[b][0] - v[a][0]) * f,
                    v[a][1] + (v[b][1] - v[a][1]) * f,
                    v[a][2] + (v[b][2] - v[a][2]) * f,
                ];
                n += 1;
            }
        }
        if n == 2 {
            saida.push((pontos[0], pontos[1]));
        }
    }
    saida
}

/// Parte de um triângulo (cena, mm) que fica do lado do corte, como triângulos. Triângulo inteiro
/// do lado retirado vira nada; o que cruza o plano vira o pedaço que fica.
pub fn recortar_triangulo_pelo_corte(tri: [V3; 3], plano: &PlanoDeCorte) -> Vec<[V3; 3]> {
    let d = tri.map(|p| plano.distancia(p));
    if d.iter().all(|&x| x >= 0.0) {
        return vec![tri];
    }
    if d.iter().all(|&x| x < 0.0) {
        return Vec::new();
    }
    let mut poligono: Vec<V3> = Vec::with_capacity(4);
    for k in 0..3 {
        let (a, b) = (k, (k + 1) % 3);
        let (da, db) = (d[a], d[b]);
        if da >= 0.0 {
            poligono.push(tri[a]);
        }
        if (da >= 0.0) != (db >= 0.0) {
            let f = da / (da - db);
            let (pa, pb) = (tri[a], tri[b]);
            poligono.push([
                pa[0] + (pb[0] - pa[0]) * f,
                pa[1] + (pb[1] - pa[1]) * f,
                pa[2] + (pb[2] - pa[2]) * f,
            ]);
        }
    }
    (1..poligono.len().saturating_sub(1))
        .map(|k| [poligono[0], poligono[k], poligono[k + 1]])
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn invertido_troca_o_lado_que_fica() {
        let c = PlanoDeCorte::horizontal(1500.0);
        assert!(c.fica([0.0, 0.0, 1000.0]));
        let i = c.invertido();
        assert!(!i.fica([0.0, 0.0, 1000.0]));
        assert!(i.fica([0.0, 0.0, 2000.0]));
    }

    #[test]
    fn deslocado_anda_ao_longo_da_normal() {
        // Para o lado que fica (abaixo, na horizontal): o plano desce 200 mm.
        let c = PlanoDeCorte::horizontal(1500.0).deslocado(200.0);
        assert_eq!(c.ponto()[2], 1300.0);
        assert!(c.fica([0.0, 0.0, 1300.0]));
        assert!(!c.fica([0.0, 0.0, 1301.0]));
    }

    #[test]
    fn vertical_por_dois_pontos_tem_normal_perpendicular_e_lado_escolhido() {
        // Reta de (0,0) a (1000,0): esquerda da direção é +y.
        let esq =
            PlanoDeCorte::vertical_por_dois_pontos([0.0; 3], [1000.0, 0.0, 0.0], true).unwrap();
        assert_eq!(esq.normal(), [0.0, 1.0, 0.0]);
        assert!(esq.fica([500.0, 200.0, 0.0]));
        let dir =
            PlanoDeCorte::vertical_por_dois_pontos([0.0; 3], [1000.0, 0.0, 0.0], false).unwrap();
        assert!(dir.fica([500.0, -200.0, 0.0]));
        assert!(
            PlanoDeCorte::vertical_por_dois_pontos([5.0, 5.0, 0.0], [5.0, 5.0, 900.0], true)
                .is_none()
        );
    }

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

    #[test]
    fn vertice_no_plano_com_outros_dois_em_lados_opostos_da_um_segmento() {
        let malha = MalhaMundo {
            posicoes: vec![[0.0, 0.0, 0.0], [0.0, 0.0, 500.0], [100.0, 0.0, -500.0]],
            triangulos: vec![[0, 1, 2]],
            cores: vec![[255, 255, 255, 255]],
            aparencias: Vec::new(),
            ..Default::default()
        };
        let segs = segmentos_do_corte(&malha, &PlanoDeCorte::horizontal(0.0));
        assert_eq!(segs.len(), 1);
    }

    #[test]
    fn recorte_do_triangulo_fica_so_com_o_lado_que_fica() {
        let tri = [[0.0, 0.0, 0.0], [0.0, 0.0, 1000.0], [100.0, 0.0, 0.0]];
        // Plano horizontal em z=500 (fica abaixo): sobra um pedaço.
        let partes = recortar_triangulo_pelo_corte(tri, &PlanoDeCorte::horizontal(500.0));
        assert!(!partes.is_empty());
        for t in &partes {
            for p in t {
                assert!(p[2] <= 500.0 + 1e-9);
            }
        }
        // Tudo acima: nada sobra.
        assert!(recortar_triangulo_pelo_corte(tri, &PlanoDeCorte::horizontal(-5.0)).is_empty());
    }

    #[test]
    fn corte_no_meio_de_uma_caixa_da_um_contorno_quadrado() {
        let malha = MalhaMundo::caixa_orientada(
            &modelo::Transformacao::translacao(0.0, 0.0, 0.0),
            500.0,
            500.0,
            500.0,
            [200, 200, 200, 255],
        );
        let segs = segmentos_do_corte(&malha, &PlanoDeCorte::horizontal(250.0));
        // Perímetro de um quadrado de 500 mm: 2000 mm, em qualquer divisão dos triângulos.
        let total: f64 = segs
            .iter()
            .map(|(a, b)| {
                ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
            })
            .sum();
        assert!((total - 2000.0).abs() < 1e-6, "perímetro {total}");
        assert!(
            segs.iter()
                .all(|(a, b)| (a[2] - 250.0).abs() < 1e-9 && (b[2] - 250.0).abs() < 1e-9)
        );
    }
}
