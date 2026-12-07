//! A geometria das janelas de vista no papel: retângulo, alças dos cantos, mover e redimensionar
//! em mm de papel, tamanho inicial, e a conversão entre o papel e as coordenadas da vista.
//!
//! Tudo em **mm de papel** (origem no canto inferior esquerdo da folha, Y para cima). Funções
//! puras, sem projeto: a [`operacoes`](super::operacoes) as usa e a tela as consulta.
//!
//! # A matriz da janela
//!
//! `papel = centro + S · (R(giro) · (P − alvo) − centro_vista)`, com `S = 1 / denominador` (a
//! escala é da vista, não da janela) e `R` o giro anti-horário. Com giro zero e alvo zero (as
//! janelas que o programa cria), `papel = centro + (P − centro_vista) / denominador`.
//! [`TransformacaoDaVista`] é essa conta sem giro, e é por isso que **entrar numa janela girada é
//! recusado** (o desenho na vista usaria um eixo girado em relação à tela).
//!
//! **O6 da revisão do 6A**: com giro, `centro_vista` é o ponto **já girado**
//! (`R(giro) · (P − alvo)`), como no AutoCAD. [`centro_vista_para_ponto`] faz a conta.

use modelo::{Janela, Ponto2D};

/// A menor largura ou altura que uma janela pode ter, em mm de papel.
pub const TAMANHO_MINIMO_DA_JANELA: f64 = 10.0;
/// O tamanho de uma janela cuja vista não tem extensão (vazia ou indisponível), em mm.
pub const TAMANHO_PADRAO_DA_JANELA: (f64, f64) = (100.0, 80.0);

/// Um retângulo no papel, em mm: `[x mínimo, y mínimo, x máximo, y máximo]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Retangulo {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Retangulo {
    pub fn de_centro(centro: Ponto2D, largura: f64, altura: f64) -> Self {
        Retangulo {
            x0: centro.x - largura / 2.0,
            y0: centro.y - altura / 2.0,
            x1: centro.x + largura / 2.0,
            y1: centro.y + altura / 2.0,
        }
    }

    pub fn da_janela(j: &Janela) -> Self {
        Self::de_centro(Ponto2D::novo(j.centro.x, j.centro.y), j.largura, j.altura)
    }

    pub fn largura(&self) -> f64 {
        self.x1 - self.x0
    }

    pub fn altura(&self) -> f64 {
        self.y1 - self.y0
    }

    pub fn centro(&self) -> Ponto2D {
        Ponto2D::novo((self.x0 + self.x1) / 2.0, (self.y0 + self.y1) / 2.0)
    }

    pub fn contem(&self, p: Ponto2D) -> bool {
        p.x >= self.x0 && p.x <= self.x1 && p.y >= self.y0 && p.y <= self.y1
    }

    /// Os quatro cantos, na ordem de [`Canto::TODOS`].
    pub fn canto(&self, c: Canto) -> Ponto2D {
        match c {
            Canto::InferiorEsquerdo => Ponto2D::novo(self.x0, self.y0),
            Canto::InferiorDireito => Ponto2D::novo(self.x1, self.y0),
            Canto::SuperiorDireito => Ponto2D::novo(self.x1, self.y1),
            Canto::SuperiorEsquerdo => Ponto2D::novo(self.x0, self.y1),
        }
    }
}

/// Um canto da janela (as alças de redimensionar).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Canto {
    InferiorEsquerdo,
    InferiorDireito,
    SuperiorDireito,
    SuperiorEsquerdo,
}

impl Canto {
    pub const TODOS: [Canto; 4] = [
        Canto::InferiorEsquerdo,
        Canto::InferiorDireito,
        Canto::SuperiorDireito,
        Canto::SuperiorEsquerdo,
    ];

    /// O canto oposto: o que fica parado quando este é arrastado.
    pub fn oposto(self) -> Canto {
        match self {
            Canto::InferiorEsquerdo => Canto::SuperiorDireito,
            Canto::InferiorDireito => Canto::SuperiorEsquerdo,
            Canto::SuperiorDireito => Canto::InferiorEsquerdo,
            Canto::SuperiorEsquerdo => Canto::InferiorDireito,
        }
    }
}

/// O canto sob `p` (a alça), com a tolerância `tol` em mm de papel. O mais perto vence.
pub fn alca_em(r: &Retangulo, p: Ponto2D, tol: f64) -> Option<Canto> {
    Canto::TODOS
        .into_iter()
        .map(|c| {
            let q = r.canto(c);
            (c, (q.x - p.x).hypot(q.y - p.y))
        })
        .filter(|(_, d)| *d <= tol)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(c, _)| c)
}

/// O retângulo depois de arrastar o `canto` para `para`: o canto oposto fica parado. Cada lado
/// respeita [`TAMANHO_MINIMO_DA_JANELA`] (o canto arrastado não passa do mínimo) e o retângulo
/// fica dentro de `limite` (a folha).
pub fn redimensionar(r: &Retangulo, canto: Canto, para: Ponto2D, limite: &Retangulo) -> Retangulo {
    let fixo = r.canto(canto.oposto());
    let p = Ponto2D::novo(
        para.x.clamp(limite.x0, limite.x1),
        para.y.clamp(limite.y0, limite.y1),
    );
    // O lado do canto arrastado em relação ao fixo: +1 se está à direita/acima.
    let lado_x = if matches!(canto, Canto::InferiorDireito | Canto::SuperiorDireito) {
        1.0
    } else {
        -1.0
    };
    let lado_y = if matches!(canto, Canto::SuperiorDireito | Canto::SuperiorEsquerdo) {
        1.0
    } else {
        -1.0
    };
    let mut x = p.x;
    let mut y = p.y;
    if (x - fixo.x) * lado_x < TAMANHO_MINIMO_DA_JANELA {
        x = fixo.x + lado_x * TAMANHO_MINIMO_DA_JANELA;
    }
    if (y - fixo.y) * lado_y < TAMANHO_MINIMO_DA_JANELA {
        y = fixo.y + lado_y * TAMANHO_MINIMO_DA_JANELA;
    }
    Retangulo {
        x0: fixo.x.min(x),
        y0: fixo.y.min(y),
        x1: fixo.x.max(x),
        y1: fixo.y.max(y),
    }
}

/// O retângulo `r` movido para o centro `centro`, sem sair de `limite`: o centro anda até onde a
/// janela inteira cabe na folha (se a janela é maior que o limite, fica coberta a folha toda do
/// lado possível).
pub fn mover(r: &Retangulo, centro: Ponto2D, limite: &Retangulo) -> Retangulo {
    let (l, a) = (r.largura(), r.altura());
    let faixa = |c: f64, tam: f64, min: f64, max: f64| {
        let (lo, hi) = (min + tam / 2.0, max - tam / 2.0);
        if lo <= hi {
            c.clamp(lo, hi)
        } else {
            (min + max) / 2.0
        }
    };
    let cx = faixa(centro.x, l, limite.x0, limite.x1);
    let cy = faixa(centro.y, a, limite.y0, limite.y1);
    Retangulo::de_centro(Ponto2D::novo(cx, cy), l, a)
}

/// O tamanho inicial da janela de uma vista: a extensão dela na escala `1:denominador` (mm do
/// modelo divididos pelo denominador), limitada à área útil e com o mínimo de
/// [`TAMANHO_MINIMO_DA_JANELA`]. Sem extensão (vista vazia ou indisponível), o tamanho padrão.
pub fn tamanho_inicial(
    extensao: Option<(Ponto2D, Ponto2D)>,
    denominador: u32,
    area_util: [f64; 4],
) -> (f64, f64) {
    let (maxl, maxa) = (area_util[2] - area_util[0], area_util[3] - area_util[1]);
    let (l, a) = match extensao {
        Some((mn, mx)) => {
            let d = f64::from(denominador.max(1));
            ((mx.x - mn.x) / d, (mx.y - mn.y) / d)
        }
        None => TAMANHO_PADRAO_DA_JANELA,
    };
    let ajusta = |x: f64, max: f64| {
        let x = if x.is_finite() {
            x
        } else {
            TAMANHO_MINIMO_DA_JANELA
        };
        x.max(TAMANHO_MINIMO_DA_JANELA)
            .min(max.max(TAMANHO_MINIMO_DA_JANELA))
    };
    (ajusta(l, maxl), ajusta(a, maxa))
}

/// O `centro_vista` que põe o ponto `p` da vista (em mm do modelo) no meio da janela `j`, levando
/// em conta o giro e o alvo dela (O6 da revisão do 6A: `centro_vista` é o ponto **já girado**).
pub fn centro_vista_para_ponto(j: &Janela, p: Ponto2D) -> Ponto2D {
    let (si, co) = j.giro.to_radians().sin_cos();
    let (dx, dy) = (p.x - j.alvo.x, p.y - j.alvo.y);
    Ponto2D::novo(co * dx - si * dy, si * dx + co * dy)
}

/// O ponto da vista que está no meio da janela `j` (a conta de volta de [`centro_vista_para_ponto`]).
pub fn ponto_no_meio_da_janela(j: &Janela) -> Ponto2D {
    let (si, co) = j.giro.to_radians().sin_cos();
    let (cx, cy) = (j.centro_vista.x, j.centro_vista.y);
    Ponto2D::novo(co * cx + si * cy + j.alvo.x, -si * cx + co * cy + j.alvo.y)
}

/// A conversão entre o papel e as coordenadas de uma vista **sem giro** (e com alvo zero), que é
/// o que a edição dentro da vista usa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransformacaoDaVista {
    /// O centro da janela, em mm de papel.
    pub centro_do_papel: Ponto2D,
    /// O ponto da vista (mm do modelo) que está no centro da janela.
    pub centro_da_vista: Ponto2D,
    /// O denominador da escala da vista (50 para 1:50).
    pub denominador: f64,
}

impl TransformacaoDaVista {
    /// A transformação da janela, se ela não tem giro nem alvo (`None` caso contrário).
    pub fn da_janela(j: &Janela, denominador: u32) -> Option<Self> {
        let sem_giro = j.giro.abs() < 1e-9;
        let sem_alvo = j.alvo.x.abs() < 1e-9 && j.alvo.y.abs() < 1e-9;
        (sem_giro && sem_alvo && denominador >= 1).then_some(TransformacaoDaVista {
            centro_do_papel: Ponto2D::novo(j.centro.x, j.centro.y),
            centro_da_vista: Ponto2D::novo(j.centro_vista.x, j.centro_vista.y),
            denominador: f64::from(denominador),
        })
    }

    /// Do ponto da vista (mm do modelo) ao papel (mm).
    pub fn para_papel(&self, p: Ponto2D) -> Ponto2D {
        Ponto2D::novo(
            self.centro_do_papel.x + (p.x - self.centro_da_vista.x) / self.denominador,
            self.centro_do_papel.y + (p.y - self.centro_da_vista.y) / self.denominador,
        )
    }

    /// Do papel (mm) ao ponto da vista (mm do modelo).
    pub fn para_vista(&self, p: Ponto2D) -> Ponto2D {
        Ponto2D::novo(
            self.centro_da_vista.x + (p.x - self.centro_do_papel.x) * self.denominador,
            self.centro_da_vista.y + (p.y - self.centro_do_papel.y) * self.denominador,
        )
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::Vetor3D;

    fn p(x: f64, y: f64) -> Ponto2D {
        Ponto2D::novo(x, y)
    }

    #[test]
    fn redimensionar_deixa_o_canto_oposto_parado_e_respeita_o_minimo() {
        let folha = Retangulo {
            x0: 0.0,
            y0: 0.0,
            x1: 420.0,
            y1: 297.0,
        };
        let r = Retangulo {
            x0: 50.0,
            y0: 50.0,
            x1: 150.0,
            y1: 130.0,
        };
        let n = redimensionar(&r, Canto::SuperiorDireito, p(200.0, 200.0), &folha);
        assert_eq!((n.x0, n.y0, n.x1, n.y1), (50.0, 50.0, 200.0, 200.0));
        // Arrastar o canto inferior esquerdo para além do canto oposto: fica no mínimo.
        let n = redimensionar(
            &r,
            Canto::InferiorEsquerdo,
            p(500.0 - 400.0 + 100.0, 300.0),
            &folha,
        );
        assert_eq!(n.x1, 150.0);
        assert_eq!(n.x0, 140.0, "o mínimo de {TAMANHO_MINIMO_DA_JANELA} mm");
        assert_eq!(n.y0, 120.0);
        // Para fora da folha: preso à borda.
        let n = redimensionar(&r, Canto::SuperiorDireito, p(9999.0, 9999.0), &folha);
        assert_eq!((n.x1, n.y1), (420.0, 297.0));
    }

    #[test]
    fn mover_nao_sai_da_folha() {
        let folha = Retangulo {
            x0: 0.0,
            y0: 0.0,
            x1: 420.0,
            y1: 297.0,
        };
        let r = Retangulo {
            x0: 50.0,
            y0: 50.0,
            x1: 150.0,
            y1: 130.0,
        };
        let n = mover(&r, p(-1000.0, 1000.0), &folha);
        assert_eq!((n.x0, n.y1), (0.0, 297.0));
        assert_eq!((n.largura(), n.altura()), (100.0, 80.0));
    }

    #[test]
    fn alca_mais_perto_dentro_da_tolerancia() {
        let r = Retangulo {
            x0: 0.0,
            y0: 0.0,
            x1: 100.0,
            y1: 80.0,
        };
        assert_eq!(
            alca_em(&r, p(99.0, 79.0), 3.0),
            Some(Canto::SuperiorDireito)
        );
        assert_eq!(alca_em(&r, p(50.0, 40.0), 3.0), None);
    }

    #[test]
    fn tamanho_inicial_e_a_extensao_na_escala_limitada_a_area_util() {
        let area = [25.0, 7.0, 413.0, 290.0];
        // 5000 x 2800 mm a 1:50 = 100 x 56 mm.
        let t = tamanho_inicial(Some((p(0.0, 0.0), p(5000.0, 2800.0))), 50, area);
        assert_eq!(t, (100.0, 56.0));
        // 40 m a 1:50 = 800 mm: limitado à área útil (388 mm).
        let t = tamanho_inicial(Some((p(0.0, 0.0), p(40_000.0, 100.0))), 50, area);
        assert_eq!(t, (388.0, TAMANHO_MINIMO_DA_JANELA));
        assert_eq!(tamanho_inicial(None, 50, area), TAMANHO_PADRAO_DA_JANELA);
        // Não finito: o mínimo.
        let t = tamanho_inicial(Some((p(0.0, 0.0), p(f64::NAN, 10.0))), 50, area);
        assert_eq!(t.0, TAMANHO_MINIMO_DA_JANELA);
    }

    #[test]
    fn transformacao_ida_e_volta_e_5000_mm_sao_100_mm_a_1_50() {
        let j = Janela {
            centro: Vetor3D::novo(95.0, 160.0, 0.0),
            centro_vista: Vetor3D::novo(2500.0, 1500.0, 0.0),
            ..Janela::default()
        };
        let t = TransformacaoDaVista::da_janela(&j, 50).unwrap();
        let (a, b) = (t.para_papel(p(0.0, 0.0)), t.para_papel(p(5000.0, 0.0)));
        assert!((b.x - a.x - 100.0).abs() < 1e-9);
        let q = p(1234.5, 678.9);
        let v = t.para_vista(t.para_papel(q));
        assert!((v.x - q.x).abs() < 1e-9 && (v.y - q.y).abs() < 1e-9);
        let girada = Janela { giro: 90.0, ..j };
        assert!(TransformacaoDaVista::da_janela(&girada, 50).is_none());
    }

    #[test]
    fn o6_centro_vista_com_giro_e_o_ponto_ja_girado() {
        let j = Janela {
            giro: 90.0,
            alvo: Vetor3D::novo(100.0, 200.0, 0.0),
            ..Janela::default()
        };
        let alvo_ponto = p(1100.0, 200.0); // 1000 mm à direita do alvo
        let cv = centro_vista_para_ponto(&j, alvo_ponto);
        // Girado 90 graus anti-horário, o vetor (1000, 0) vira (0, 1000).
        assert!(cv.x.abs() < 1e-9 && (cv.y - 1000.0).abs() < 1e-9, "{cv:?}");
        let j2 = Janela {
            centro_vista: Vetor3D::novo(cv.x, cv.y, 0.0),
            ..j
        };
        let volta = ponto_no_meio_da_janela(&j2);
        assert!((volta.x - 1100.0).abs() < 1e-9 && (volta.y - 200.0).abs() < 1e-9);
    }
}
