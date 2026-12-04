//! A câmera como a vista 3D a entende: posição, alvo, "para cima", projeção e planos.
//!
//! É só dado e matemática (em `f64`). Quem move a câmera (órbita, deslocar, aproximar) é o
//! pacote `editor`; aqui só se calculam as matrizes e os raios.

use modelo::Projecao;

use crate::matematica::{
    Mat4, V3, inversa, multiplicar, olhar_para, paralela, perspectiva, recortar, subtrair,
    transformar_ponto,
};

/// Câmera em milímetros, com Z para cima.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraVista {
    pub olho: V3,
    pub alvo: V3,
    pub cima: V3,
    pub projecao: Projecao,
    /// Plano próximo (distância ao longo da direção de visão). Positivo na perspectiva; na
    /// projeção paralela pode ser negativo (o plano fica atrás do olho, para não cortar o que
    /// está perto).
    pub perto: f64,
    /// Plano distante.
    pub longe: f64,
}

/// Raio no mundo: origem e direção unitária.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Raio {
    pub origem: V3,
    pub direcao: V3,
}

impl CameraVista {
    /// Matriz de visão no mundo absoluto.
    pub fn matriz_visao(&self) -> Mat4 {
        olhar_para(self.olho, self.alvo, self.cima)
    }

    /// Matriz de projeção para a proporção `largura / altura`.
    pub fn matriz_projecao(&self, aspecto: f64) -> Mat4 {
        match self.projecao {
            Projecao::Perspectiva { campo_de_visao } => {
                perspectiva(campo_de_visao.to_radians(), aspecto, self.perto, self.longe)
            }
            Projecao::Ortogonal { altura } => paralela(altura, aspecto, self.perto, self.longe),
        }
    }

    /// Projeção · visão, no mundo absoluto (em `f64`).
    pub fn matriz_visao_projecao(&self, aspecto: f64) -> Mat4 {
        multiplicar(&self.matriz_projecao(aspecto), &self.matriz_visao())
    }

    /// Projeção · visão com o mundo **relativo a `origem`**: é a matriz que vai para a GPU,
    /// junto com vértices já subtraídos da mesma origem. A subtração acontece em `f64`.
    pub fn matriz_visao_projecao_relativa(&self, origem: V3, aspecto: f64) -> Mat4 {
        let visao = olhar_para(
            subtrair(self.olho, origem),
            subtrair(self.alvo, origem),
            self.cima,
        );
        multiplicar(&self.matriz_projecao(aspecto), &visao)
    }

    /// Direção de visão (unitária, do olho para o alvo).
    pub fn direcao_de_visao(&self) -> V3 {
        crate::matematica::normalizar(subtrair(self.alvo, self.olho))
    }

    /// Raio que passa pelo pixel `(x, y)` de uma imagem `largura × altura` (origem no canto
    /// superior esquerdo, y para baixo).
    pub fn raio_do_pixel(&self, x: f64, y: f64, largura: f64, altura: f64) -> Option<Raio> {
        let aspecto = largura / altura;
        let ndc_x = 2.0 * x / largura - 1.0;
        let ndc_y = 1.0 - 2.0 * y / altura;
        let inv = inversa(&self.matriz_visao_projecao(aspecto))?;
        let perto = transformar_ponto(&inv, [ndc_x, ndc_y, 0.0]);
        let longe = transformar_ponto(&inv, [ndc_x, ndc_y, 1.0]);
        let d = crate::matematica::normalizar(subtrair(longe, perto));
        if d.iter().all(|c| c.is_finite()) {
            Some(Raio {
                origem: perto,
                direcao: d,
            })
        } else {
            None
        }
    }

    /// Projeta um ponto do mundo para pixels `(x, y)` (origem no canto superior esquerdo) e
    /// profundidade 0..1. `None` se o ponto está atrás da câmera.
    pub fn projetar(&self, p: V3, largura: f64, altura: f64) -> Option<(f64, f64, f64)> {
        projetar_com(
            &self.matriz_visao_projecao(largura / altura),
            p,
            largura,
            altura,
        )
    }
}

/// Como [`CameraVista::projetar`], com a matriz já calculada (para projetar muitos pontos).
pub fn projetar_com(m: &Mat4, p: V3, largura: f64, altura: f64) -> Option<(f64, f64, f64)> {
    let c = recortar(m, p);
    if c[3] <= 1e-12 {
        return None;
    }
    let (nx, ny, nz) = (c[0] / c[3], c[1] / c[3], c[2] / c[3]);
    Some(((nx * 0.5 + 0.5) * largura, (0.5 - ny * 0.5) * altura, nz))
}

/// A câmera isométrica (paralela) que enquadra `caixa` numa imagem de proporção `aspecto`
/// (largura / altura), com 10% de folga. Olha de (+X, −Y, +Z), a mesma vista isométrica do
/// editor. Caixa vazia: um enquadramento de 2 m em volta da origem.
pub fn camera_isometrica(caixa: &crate::Caixa3, aspecto: f64) -> CameraVista {
    camera_isometrica_para(caixa.cantos(), aspecto)
}

/// Como [`camera_isometrica`], mas enquadra um conjunto de pontos (por exemplo, todos os
/// vértices da cena), o que fica mais justo que os cantos da caixa envolvente. Sem pontos:
/// um enquadramento de 2 m em volta da origem.
pub fn camera_isometrica_para(pontos: impl IntoIterator<Item = V3>, aspecto: f64) -> CameraVista {
    use crate::matematica::{cruz, dot, escalar, normalizar, somar};
    let (az, el) = (45.0f64.to_radians(), (1.0f64 / 2.0f64.sqrt()).atan());
    let para_olho = [az.sin() * el.cos(), -az.cos() * el.cos(), el.sin()];
    let frente = escalar(para_olho, -1.0);
    let direita = [az.cos(), az.sin(), 0.0];
    let cima = normalizar(cruz(direita, frente));
    let pontos: Vec<V3> = pontos
        .into_iter()
        .filter(|p| p.iter().all(|c| c.is_finite()))
        .collect();
    let caixa = crate::Caixa3::de_pontos(pontos.iter().copied());
    let (centro, diagonal, meia_largura, meia_altura) = if pontos.is_empty() {
        ([0.0; 3], 2000.0, 1000.0, 1000.0)
    } else {
        // O centro da imagem é o meio da extensão projetada, não o centro da caixa.
        let (mut min_x, mut max_x, mut min_y, mut max_y) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for p in &pontos {
            let (x, y) = (dot(*p, direita), dot(*p, cima));
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
        let c = caixa.centro();
        let (cx, cy) = ((min_x + max_x) / 2.0, (min_y + max_y) / 2.0);
        // Desloca o centro da caixa para o centro da extensão projetada, no plano da imagem.
        let ajuste = somar(
            escalar(direita, cx - dot(c, direita)),
            escalar(cima, cy - dot(c, cima)),
        );
        (
            somar(c, ajuste),
            caixa.diagonal().max(1.0),
            ((max_x - min_x) / 2.0).max(1.0),
            ((max_y - min_y) / 2.0).max(1.0),
        )
    };
    let altura = 2.0 * meia_altura.max(meia_largura / aspecto.max(0.01)) * 1.1;
    let distancia = diagonal * 1.5 + 1000.0;
    CameraVista {
        olho: somar(centro, escalar(para_olho, distancia)),
        alvo: centro,
        cima,
        projecao: Projecao::Ortogonal { altura },
        perto: distancia - diagonal,
        longe: distancia + diagonal,
    }
}

impl Default for CameraVista {
    fn default() -> Self {
        CameraVista {
            olho: [3000.0, -3000.0, 2000.0],
            alvo: [0.0, 0.0, 0.0],
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Perspectiva {
                campo_de_visao: 45.0,
            },
            perto: 10.0,
            longe: 100_000.0,
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::matematica::{distancia, dot};

    fn camera() -> CameraVista {
        CameraVista {
            olho: [0.0, -2000.0, 0.0],
            alvo: [0.0, 0.0, 0.0],
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Perspectiva {
                campo_de_visao: 60.0,
            },
            perto: 10.0,
            longe: 50_000.0,
        }
    }

    #[test]
    fn alvo_projeta_no_centro_da_imagem() {
        let (x, y, z) = camera().projetar([0.0, 0.0, 0.0], 800.0, 600.0).unwrap();
        assert!((x - 400.0).abs() < 1e-6 && (y - 300.0).abs() < 1e-6);
        assert!(z > 0.0 && z < 1.0);
    }

    #[test]
    fn raio_do_centro_aponta_para_o_alvo() {
        let r = camera().raio_do_pixel(400.0, 300.0, 800.0, 600.0).unwrap();
        assert!(dot(r.direcao, [0.0, 1.0, 0.0]) > 0.999_999);
        // O raio passa pelo alvo.
        let t = distancia(r.origem, [0.0, 0.0, 0.0]);
        let p = [
            r.origem[0] + r.direcao[0] * t,
            r.origem[1] + r.direcao[1] * t,
            r.origem[2] + r.direcao[2] * t,
        ];
        assert!(distancia(p, [0.0, 0.0, 0.0]) < 1e-6);
    }

    #[test]
    fn projetar_e_raio_sao_inversos() {
        let c = camera();
        let p = [300.0, 100.0, -200.0];
        let (x, y, _) = c.projetar(p, 800.0, 600.0).unwrap();
        let r = c.raio_do_pixel(x, y, 800.0, 600.0).unwrap();
        // O ponto está sobre o raio.
        let v = subtrair(p, r.origem);
        let t = dot(v, r.direcao);
        let q = [
            r.origem[0] + r.direcao[0] * t,
            r.origem[1] + r.direcao[1] * t,
            r.origem[2] + r.direcao[2] * t,
        ];
        assert!(distancia(p, q) < 1e-5);
    }

    #[test]
    fn atras_da_camera_nao_projeta() {
        assert!(
            camera()
                .projetar([0.0, -5000.0, 0.0], 800.0, 600.0)
                .is_none()
        );
    }

    #[test]
    fn paralela_tem_raios_paralelos() {
        let mut c = camera();
        c.projecao = Projecao::Ortogonal { altura: 1000.0 };
        let a = c.raio_do_pixel(100.0, 100.0, 800.0, 600.0).unwrap();
        let b = c.raio_do_pixel(700.0, 500.0, 800.0, 600.0).unwrap();
        assert!(dot(a.direcao, b.direcao) > 0.999_999_9);
        assert!(distancia(a.origem, b.origem) > 500.0);
    }

    #[test]
    fn relativa_equivale_a_absoluta_depois_de_trazer_o_ponto() {
        let mut c = camera();
        c.olho = [1_000_000.0, 2_000_000.0, 100.0];
        c.alvo = [1_000_000.0, 2_001_000.0, 100.0];
        let origem = c.olho;
        let p = [1_000_100.0, 2_000_500.0, 150.0];
        let abs = recortar(&c.matriz_visao_projecao(1.0), p);
        let rel = recortar(
            &c.matriz_visao_projecao_relativa(origem, 1.0),
            subtrair(p, origem),
        );
        for i in 0..4 {
            assert!((abs[i] - rel[i]).abs() < 1e-6, "{i}: {abs:?} {rel:?}");
        }
    }
}
