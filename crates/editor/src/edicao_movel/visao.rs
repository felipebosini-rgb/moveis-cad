//! A **visão** da elevação: onde o desenho está na área da tela (centro em mm, mm por pixel e
//! tamanho da área em pixels). Lógica pura, sem GPU e sem janela: o pacote `app` traduz o mouse
//! (pixels) em chamadas daqui e o ponto do clique (mm) vai para
//! [`Sessao::clicar_na_elevacao`](crate::Sessao::clicar_na_elevacao).
//!
//! # Sistemas de coordenadas
//!
//! - **Desenho (mm):** `(h, v)` como na frontal de edição, com `v` para **cima**.
//! - **Tela (px):** origem no canto superior esquerdo da área, `x` para a direita e `y` para
//!   **baixo**. [`px_para_mm`](VisaoDaElevacao::px_para_mm) e
//!   [`mm_para_px`](VisaoDaElevacao::mm_para_px) fazem a ida e a volta (a inversão do eixo vertical
//!   está só aqui).
//!
//! Número que não é finito (ou escala que não é positiva) é **ignorado**: a visão nunca fica
//! inválida.

use cad2d::vistas::FrontalDeEdicao;

/// Margem em volta do móvel ao enquadrar, em pixels **lógicos** de cada lado (a tela, em pixels
/// físicos, multiplica pela escala).
pub const MARGEM_PX: f64 = 24.0;
/// Quantos pixels **lógicos** vale a tolerância do clique na elevação (a chapa fina é difícil de
/// acertar); em pixels físicos, multiplica pela escala da tela.
pub const TOLERANCIA_DO_CLIQUE_PX: f64 = 4.0;
/// O fator de zoom de um passo da roda (1,15 = 15% por passo).
pub const FATOR_DO_PASSO_DE_ZOOM: f64 = 1.15;
/// Menor e maior mm por pixel aceitos (0,01 mm/px é um zoom enorme; 1000 mm/px, um móvel de
/// 1 px).
pub const MM_POR_PIXEL_MINIMO: f64 = 0.01;
pub const MM_POR_PIXEL_MAXIMO: f64 = 1000.0;

/// O enquadramento da elevação na área da tela.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisaoDaElevacao {
    centro: (f64, f64),
    mm_por_px: f64,
    area_px: (f64, f64),
}

impl Default for VisaoDaElevacao {
    fn default() -> Self {
        VisaoDaElevacao {
            centro: (0.0, 0.0),
            mm_por_px: 1.0,
            area_px: (1.0, 1.0),
        }
    }
}

fn finito_positivo(x: f64) -> bool {
    x.is_finite() && x > 0.0
}

impl VisaoDaElevacao {
    pub fn nova() -> Self {
        Self::default()
    }

    /// O centro do desenho na área, em mm.
    pub fn centro(&self) -> (f64, f64) {
        self.centro
    }

    pub fn mm_por_pixel(&self) -> f64 {
        self.mm_por_px
    }

    /// O tamanho da área em pixels.
    pub fn area_px(&self) -> (f64, f64) {
        self.area_px
    }

    /// Define o tamanho da área (o centro e a escala não mudam). Tamanho que não é finito e
    /// positivo é ignorado.
    pub fn definir_area(&mut self, largura_px: f64, altura_px: f64) {
        if finito_positivo(largura_px) && finito_positivo(altura_px) {
            self.area_px = (largura_px, altura_px);
        }
    }

    /// Define o centro (mm). Não finito é ignorado.
    pub fn definir_centro(&mut self, h: f64, v: f64) {
        if h.is_finite() && v.is_finite() {
            self.centro = (h, v);
        }
    }

    /// Define os mm por pixel, limitados a [`MM_POR_PIXEL_MINIMO`]..[`MM_POR_PIXEL_MAXIMO`]. Não
    /// finito ou não positivo é ignorado.
    pub fn definir_mm_por_pixel(&mut self, mm_por_px: f64) {
        if finito_positivo(mm_por_px) {
            self.mm_por_px = mm_por_px.clamp(MM_POR_PIXEL_MINIMO, MM_POR_PIXEL_MAXIMO);
        }
    }

    /// A caixa `(min, max)` em mm que as peças da frontal ocupam; `None` sem peças.
    pub fn caixa_da_frontal(frontal: &FrontalDeEdicao) -> Option<((f64, f64), (f64, f64))> {
        let mut caixa: Option<((f64, f64), (f64, f64))> = None;
        for p in &frontal.pecas {
            let cantos = [p.min.0, p.min.1, p.max.0, p.max.1];
            if !cantos.iter().all(|x| x.is_finite()) {
                continue;
            }
            let (x0, x1) = (p.min.0.min(p.max.0), p.min.0.max(p.max.0));
            let (y0, y1) = (p.min.1.min(p.max.1), p.min.1.max(p.max.1));
            caixa = Some(match caixa {
                None => ((x0, y0), (x1, y1)),
                Some((a, b)) => ((a.0.min(x0), a.1.min(y0)), (b.0.max(x1), b.1.max(y1))),
            });
        }
        caixa
    }

    /// Enquadra a frontal inteira na área, com [`MARGEM_PX`] de cada lado (sem a margem se a
    /// área é pequena demais para ela). Frontal sem peças: nada muda. Escala 1 (ver
    /// [`enquadrar_na_escala`](Self::enquadrar_na_escala)).
    pub fn enquadrar(&mut self, frontal: &FrontalDeEdicao) {
        self.enquadrar_na_escala(frontal, 1.0);
    }

    /// Como [`enquadrar`](Self::enquadrar), com a margem em pixels lógicos: a área está em pixels
    /// **físicos**, então a margem vale `MARGEM_PX * escala`. Escala que não é finita e positiva
    /// vale 1.
    pub fn enquadrar_na_escala(&mut self, frontal: &FrontalDeEdicao, escala: f64) {
        let Some((min, max)) = Self::caixa_da_frontal(frontal) else {
            return;
        };
        let margem_cheia = MARGEM_PX * if finito_positivo(escala) { escala } else { 1.0 };
        let margem = if self.area_px.0 > 4.0 * margem_cheia && self.area_px.1 > 4.0 * margem_cheia {
            margem_cheia
        } else {
            0.0
        };
        let util = (
            (self.area_px.0 - 2.0 * margem).max(1.0),
            (self.area_px.1 - 2.0 * margem).max(1.0),
        );
        // Um móvel sem largura ou altura (degenerado) não divide por zero: vale 1 mm.
        let tamanho = ((max.0 - min.0).max(1.0), (max.1 - min.1).max(1.0));
        self.definir_mm_por_pixel((tamanho.0 / util.0).max(tamanho.1 / util.1));
        self.definir_centro((min.0 + max.0) / 2.0, (min.1 + max.1) / 2.0);
    }

    /// O ponto `(h, v)` em mm sob o pixel `(x, y)` da área (`y` para baixo).
    pub fn px_para_mm(&self, px: (f64, f64)) -> (f64, f64) {
        (
            self.centro.0 + (px.0 - self.area_px.0 / 2.0) * self.mm_por_px,
            self.centro.1 - (px.1 - self.area_px.1 / 2.0) * self.mm_por_px,
        )
    }

    /// O pixel da área onde fica o ponto `(h, v)` em mm.
    pub fn mm_para_px(&self, mm: (f64, f64)) -> (f64, f64) {
        (
            (mm.0 - self.centro.0) / self.mm_por_px + self.area_px.0 / 2.0,
            -(mm.1 - self.centro.1) / self.mm_por_px + self.area_px.1 / 2.0,
        )
    }

    /// Zoom da roda do mouse: `passos > 0` aproxima, `< 0` afasta (cada passo vale
    /// [`FATOR_DO_PASSO_DE_ZOOM`]). O ponto do desenho sob `cursor_px` **fica sob o cursor**.
    /// Não finito é ignorado; se a escala bate no limite, nada anda.
    pub fn zoom_na_roda(&mut self, passos: f64, cursor_px: (f64, f64)) {
        if !(passos.is_finite() && cursor_px.0.is_finite() && cursor_px.1.is_finite()) {
            return;
        }
        let antes = self.px_para_mm(cursor_px);
        let nova = (self.mm_por_px / FATOR_DO_PASSO_DE_ZOOM.powf(passos))
            .clamp(MM_POR_PIXEL_MINIMO, MM_POR_PIXEL_MAXIMO);
        if !nova.is_finite() {
            return;
        }
        self.mm_por_px = nova;
        let depois = self.px_para_mm(cursor_px);
        self.centro = (
            self.centro.0 + antes.0 - depois.0,
            self.centro.1 + antes.1 - depois.1,
        );
    }

    /// Arrasto (pan): o desenho acompanha o mouse, que andou `dx_px` para a direita e `dy_px`
    /// para baixo. Não finito é ignorado.
    pub fn deslocar(&mut self, dx_px: f64, dy_px: f64) {
        if dx_px.is_finite() && dy_px.is_finite() {
            self.centro.0 -= dx_px * self.mm_por_px;
            self.centro.1 += dy_px * self.mm_por_px;
        }
    }

    /// `px` pixels em mm na escala de agora (para a tolerância do clique). Negativo ou não
    /// finito vale 0.
    pub fn tolerancia_mm(&self, px: f64) -> f64 {
        if px.is_finite() && px > 0.0 {
            px * self.mm_por_px
        } else {
            0.0
        }
    }

    /// A tolerância do clique ([`TOLERANCIA_DO_CLIQUE_PX`] pixels lógicos) em mm, na escala 1.
    pub fn tolerancia_do_clique_mm(&self) -> f64 {
        self.tolerancia_do_clique_mm_na_escala(1.0)
    }

    /// A tolerância do clique em mm para uma tela de `escala` pixels físicos por pixel lógico
    /// (o ponteiro e a área chegam em pixels físicos). Escala inválida vale 1.
    pub fn tolerancia_do_clique_mm_na_escala(&self, escala: f64) -> f64 {
        let k = if finito_positivo(escala) { escala } else { 1.0 };
        self.tolerancia_mm(TOLERANCIA_DO_CLIQUE_PX * k)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use cad2d::vistas::{ParametrosVista, PecaNaFrontal, gerar_frontal_de_edicao};
    use modelo::{Id, Projeto};

    fn frontal(pecas: Vec<PecaNaFrontal>) -> FrontalDeEdicao {
        let mut f = gerar_frontal_de_edicao(
            &Projeto::novo("t"),
            Id::novo(),
            &ParametrosVista::default(),
            false,
        );
        f.pecas = pecas;
        f
    }

    fn peca(min: (f64, f64), max: (f64, f64)) -> PecaNaFrontal {
        PecaNaFrontal {
            chapa: Id::novo(),
            entidade: Id::novo(),
            min,
            max,
            profundidade: 0.0,
            frente: false,
        }
    }

    fn perto(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
    }

    fn visao() -> VisaoDaElevacao {
        let mut v = VisaoDaElevacao::nova();
        v.definir_area(800.0, 600.0);
        v.definir_centro(500.0, 400.0);
        v.definir_mm_por_pixel(2.0);
        v
    }

    #[test]
    fn ida_e_volta_e_o_eixo_vertical_inverte() {
        let v = visao();
        // O centro da área é o centro do desenho.
        assert!(perto(v.px_para_mm((400.0, 300.0)), (500.0, 400.0)));
        // Para cima na tela (y menor) é v maior.
        assert!(v.px_para_mm((400.0, 200.0)).1 > 400.0);
        assert!(perto(v.px_para_mm((400.0, 200.0)), (500.0, 600.0)));
        for px in [(0.0, 0.0), (800.0, 600.0), (123.4, 567.8)] {
            assert!(perto(v.mm_para_px(v.px_para_mm(px)), px));
        }
        for mm in [(0.0, 0.0), (1000.0, 800.0), (-50.0, 1e4)] {
            assert!(perto(v.px_para_mm(v.mm_para_px(mm)), mm));
        }
    }

    #[test]
    fn enquadrar_cabe_com_margem_e_centraliza() {
        let mut v = VisaoDaElevacao::nova();
        v.definir_area(800.0, 600.0);
        v.enquadrar(&frontal(vec![
            peca((0.0, 0.0), (1000.0, 800.0)),
            peca((0.0, 0.0), (18.0, 800.0)),
        ]));
        assert!(perto(v.centro(), (500.0, 400.0)));
        // 1000 mm em 752 px e 800 mm em 552 px: manda a altura.
        assert!((v.mm_por_pixel() - 800.0 / 552.0).abs() < 1e-9);
        // Os cantos ficam dentro da área, a MARGEM_PX da borda no lado que manda.
        let sup = v.mm_para_px((0.0, 800.0));
        let inf = v.mm_para_px((1000.0, 0.0));
        assert!((sup.1 - MARGEM_PX).abs() < 1e-9);
        assert!((inf.1 - (600.0 - MARGEM_PX)).abs() < 1e-9);
        assert!(sup.0 >= MARGEM_PX && inf.0 <= 800.0 - MARGEM_PX);
    }

    #[test]
    fn enquadrar_sem_pecas_ou_area_minuscula_nao_quebra() {
        let mut v = visao();
        let antes = v;
        v.enquadrar(&frontal(vec![]));
        assert_eq!(v, antes);
        v.definir_area(10.0, 10.0);
        v.enquadrar(&frontal(vec![peca((0.0, 0.0), (100.0, 100.0))]));
        assert!((v.mm_por_pixel() - 10.0).abs() < 1e-9);
        // Peça sem largura nem altura e peça com número ruim.
        v.enquadrar(&frontal(vec![
            peca((5.0, 5.0), (5.0, 5.0)),
            peca((f64::NAN, 0.0), (1.0, 1.0)),
        ]));
        assert!(v.mm_por_pixel().is_finite() && v.mm_por_pixel() > 0.0);
        assert!(perto(v.centro(), (5.0, 5.0)));
    }

    #[test]
    fn zoom_na_roda_mantem_o_ponto_sob_o_cursor() {
        let mut v = visao();
        for (passos, cursor) in [
            (3.0, (100.0, 50.0)),
            (-2.0, (700.0, 500.0)),
            (0.5, (0.0, 0.0)),
        ] {
            let sob = v.px_para_mm(cursor);
            v.zoom_na_roda(passos, cursor);
            assert!(perto(v.px_para_mm(cursor), sob), "{passos} {cursor:?}");
        }
        let antes = v.mm_por_pixel();
        v.zoom_na_roda(2.0, (400.0, 300.0));
        assert!(v.mm_por_pixel() < antes, "passo positivo aproxima");
        v.zoom_na_roda(-2.0, (400.0, 300.0));
        assert!((v.mm_por_pixel() - antes).abs() < 1e-9);
    }

    #[test]
    fn zoom_respeita_os_limites() {
        let mut v = visao();
        v.zoom_na_roda(10_000.0, (10.0, 10.0));
        assert_eq!(v.mm_por_pixel(), MM_POR_PIXEL_MINIMO);
        v.zoom_na_roda(-100_000.0, (10.0, 10.0));
        assert_eq!(v.mm_por_pixel(), MM_POR_PIXEL_MAXIMO);
        assert!(v.centro().0.is_finite() && v.centro().1.is_finite());
    }

    #[test]
    fn deslocar_acompanha_o_mouse() {
        let mut v = visao();
        let sob = v.px_para_mm((100.0, 100.0));
        v.deslocar(30.0, -20.0);
        // O que estava sob (100, 100) agora está sob (130, 80).
        assert!(perto(v.mm_para_px(sob), (130.0, 80.0)));
    }

    #[test]
    fn tolerancia_em_mm_acompanha_o_zoom() {
        let mut v = visao();
        assert_eq!(v.tolerancia_mm(4.0), 8.0);
        assert_eq!(v.tolerancia_do_clique_mm(), 8.0);
        v.definir_mm_por_pixel(0.5);
        assert_eq!(v.tolerancia_do_clique_mm(), 2.0);
        assert_eq!(v.tolerancia_mm(-1.0), 0.0);
        assert_eq!(v.tolerancia_mm(f64::NAN), 0.0);
    }

    #[test]
    fn tolerancia_e_margem_em_pixels_logicos_multiplicam_pela_escala() {
        let mut v = visao();
        // Escala 2: 4 px lógicos são 8 px físicos (mm_por_px = 2 na visão de teste).
        assert_eq!(v.tolerancia_do_clique_mm_na_escala(2.0), 16.0);
        assert_eq!(v.tolerancia_do_clique_mm_na_escala(f64::NAN), 8.0);
        assert_eq!(v.tolerancia_do_clique_mm_na_escala(-1.0), 8.0);
        v.definir_area(1600.0, 1200.0);
        v.enquadrar_na_escala(&frontal(vec![peca((0.0, 0.0), (1000.0, 500.0))]), 2.0);
        let (sup, inf) = (v.mm_para_px((0.0, 500.0)), v.mm_para_px((1000.0, 0.0)));
        assert!((sup.0 - 2.0 * MARGEM_PX).abs() < 1e-9, "{sup:?}");
        assert!((inf.0 - (1600.0 - 2.0 * MARGEM_PX)).abs() < 1e-9, "{inf:?}");
    }

    #[test]
    fn nao_finito_e_ignorado_em_tudo() {
        let mut v = visao();
        let antes = v;
        v.zoom_na_roda(f64::NAN, (1.0, 1.0));
        v.zoom_na_roda(1.0, (f64::INFINITY, 1.0));
        v.deslocar(f64::NAN, 1.0);
        v.deslocar(1.0, f64::NEG_INFINITY);
        v.definir_centro(f64::NAN, 0.0);
        v.definir_mm_por_pixel(f64::INFINITY);
        v.definir_mm_por_pixel(0.0);
        v.definir_mm_por_pixel(-3.0);
        v.definir_area(0.0, 100.0);
        v.definir_area(f64::NAN, f64::NAN);
        assert_eq!(v, antes);
    }
}
