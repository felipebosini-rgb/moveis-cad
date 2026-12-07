//! A janela de visualização 2D: o que a tela mostra do desenho e a conversão entre pixels da tela
//! e unidades do desenho.
//!
//! - **Tela**: pixels lógicos, `x` para a direita e **`y` para baixo** (origem no canto superior
//!   esquerdo da área da planta).
//! - **Desenho**: unidades do documento (mm na planta), `y` **para cima**.
//! - [`Visao::escala`] é "unidades do desenho por pixel" (o inverso do zoom), o mesmo número que
//!   a captura de pontos e a seleção do `cad2d` pedem.
//!
//! Tudo é número: nenhuma função muda nada fora da própria [`Visao`], e entrada que não é finita
//! (NaN, infinito) é ignorada em vez de estragar a vista.

use modelo::Ponto2D;

/// Menor escala (unidades por pixel): 1e-6 mm por pixel, ampliação enorme.
pub const ESCALA_MINIMA: f64 = 1e-6;
/// Maior escala: 1e7 mm por pixel (10 km por pixel).
pub const ESCALA_MAXIMA: f64 = 1e7;
/// Fator de zoom de um passo da roda do mouse (15% por passo, como a câmera 3D).
pub const FATOR_POR_PASSO: f64 = 0.85;
/// Margem, em pixels, deixada em volta do que o "enquadrar tudo" mostra.
pub const MARGEM_DO_ENQUADRAMENTO_PX: f64 = 24.0;
/// Quantas vistas anteriores o `ZOOM Anterior` lembra.
pub const VISTAS_LEMBRADAS: usize = 16;

/// Um ponto da tela, em pixels.
pub type PontoDaTela = (f64, f64);

/// A janela de visualização.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Visao {
    /// O ponto do desenho no centro da área.
    pub centro: Ponto2D,
    /// Unidades do desenho por pixel.
    escala: f64,
    /// Tamanho da área em pixels.
    largura: f64,
    altura: f64,
}

impl Default for Visao {
    fn default() -> Self {
        Visao {
            centro: Ponto2D::novo(0.0, 0.0),
            // 1 pixel = 5 mm: uma sala de 4 m cabe em 800 pixels.
            escala: 5.0,
            largura: 1000.0,
            altura: 700.0,
        }
    }
}

fn finito(p: Ponto2D) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

impl Visao {
    /// Unidades do desenho por pixel (sempre de [`ESCALA_MINIMA`] a [`ESCALA_MAXIMA`]).
    pub fn escala(&self) -> f64 {
        self.escala
    }

    /// Pixels por unidade do desenho (o zoom).
    pub fn zoom(&self) -> f64 {
        1.0 / self.escala
    }

    /// O tamanho da área, em pixels.
    pub fn tamanho(&self) -> (f64, f64) {
        (self.largura, self.altura)
    }

    /// Muda o tamanho da área (a tela chama ao redimensionar). Zero, negativo ou não finito é
    /// ignorado. O centro e a escala ficam.
    pub fn definir_tamanho(&mut self, largura: f64, altura: f64) {
        if largura.is_finite() && altura.is_finite() && largura > 0.0 && altura > 0.0 {
            self.largura = largura;
            self.altura = altura;
        }
    }

    /// Muda a escala (unidades por pixel); valor inválido é ignorado e o resto vai ao intervalo
    /// permitido.
    pub fn definir_escala(&mut self, escala: f64) {
        if escala.is_finite() && escala > 0.0 {
            self.escala = escala.clamp(ESCALA_MINIMA, ESCALA_MAXIMA);
        }
    }

    /// Põe o centro (ignora ponto que não é finito).
    pub fn definir_centro(&mut self, centro: Ponto2D) {
        if finito(centro) {
            self.centro = centro;
        }
    }

    /// Do pixel da tela ao ponto do desenho (`y` para cima).
    pub fn para_desenho(&self, tela: PontoDaTela) -> Ponto2D {
        Ponto2D::novo(
            self.centro.x + (tela.0 - self.largura / 2.0) * self.escala,
            self.centro.y - (tela.1 - self.altura / 2.0) * self.escala,
        )
    }

    /// Do ponto do desenho ao pixel da tela.
    pub fn para_tela(&self, p: Ponto2D) -> PontoDaTela {
        (
            self.largura / 2.0 + (p.x - self.centro.x) / self.escala,
            self.altura / 2.0 - (p.y - self.centro.y) / self.escala,
        )
    }

    /// Quantas unidades do desenho têm `pixels` pixels.
    pub fn em_unidades(&self, pixels: f64) -> f64 {
        pixels * self.escala
    }

    /// Desloca a vista pelo arrasto de `(dx, dy)` pixels: o desenho acompanha o mouse.
    pub fn deslocar_px(&mut self, dx: f64, dy: f64) {
        if dx.is_finite() && dy.is_finite() {
            let novo = Ponto2D::novo(
                self.centro.x - dx * self.escala,
                self.centro.y + dy * self.escala,
            );
            self.definir_centro(novo);
        }
    }

    /// Aproxima (`fator` > 1) ou afasta (`fator` < 1) mantendo **fixo o ponto do desenho sob o
    /// pixel** `cursor` (o zoom no cursor).
    pub fn aproximar_no_cursor(&mut self, fator: f64, cursor: PontoDaTela) {
        if !(fator.is_finite() && fator > 0.0 && cursor.0.is_finite() && cursor.1.is_finite()) {
            return;
        }
        let fixo = self.para_desenho(cursor);
        self.definir_escala(self.escala / fator);
        // O ponto fixo tem de continuar sob o cursor: o centro anda o que a escala mudou.
        let depois = self.para_desenho(cursor);
        let novo = Ponto2D::novo(
            self.centro.x + (fixo.x - depois.x),
            self.centro.y + (fixo.y - depois.y),
        );
        self.definir_centro(novo);
    }

    /// Os passos da roda do mouse (positivo aproxima) no cursor.
    pub fn roda(&mut self, passos: f64, cursor: PontoDaTela) {
        if passos.is_finite() && passos != 0.0 {
            // Passos enormes não passam do intervalo: o `powf` já satura e `definir_escala` corta.
            let fator = FATOR_POR_PASSO.powf(-passos.clamp(-100.0, 100.0));
            self.aproximar_no_cursor(fator, cursor);
        }
    }

    /// Enquadra a caixa `(mínimo, máximo)` do desenho na área, com margem. Caixa vazia ou que
    /// não é finita é ignorada; caixa de um ponto só (largura zero) centraliza sem mexer na
    /// escala.
    pub fn enquadrar(&mut self, caixa: (Ponto2D, Ponto2D)) {
        let (mn, mx) = caixa;
        if !(finito(mn) && finito(mx)) {
            return;
        }
        let centro = Ponto2D::novo((mn.x + mx.x) / 2.0, (mn.y + mx.y) / 2.0);
        let util_l = (self.largura - 2.0 * MARGEM_DO_ENQUADRAMENTO_PX).max(1.0);
        let util_a = (self.altura - 2.0 * MARGEM_DO_ENQUADRAMENTO_PX).max(1.0);
        let (dl, da) = (mx.x - mn.x, mx.y - mn.y);
        if dl > 0.0 || da > 0.0 {
            let escala = (dl / util_l).max(da / util_a);
            if escala.is_finite() && escala > 0.0 {
                self.definir_escala(escala);
            }
        }
        self.definir_centro(centro);
    }

    /// A caixa do desenho que a área mostra agora: `(mínimo, máximo)`.
    pub fn caixa_visivel(&self) -> (Ponto2D, Ponto2D) {
        let a = self.para_desenho((0.0, self.altura));
        let b = self.para_desenho((self.largura, 0.0));
        (a, b)
    }

    /// Multiplica a escala por um fator de zoom relativo ao centro (`ZOOM 2` aproxima duas
    /// vezes; `ZOOM 0,5` afasta).
    pub fn aproximar(&mut self, fator: f64) {
        let c = (self.largura / 2.0, self.altura / 2.0);
        self.aproximar_no_cursor(fator, c);
    }
}

/// As vistas de antes, para o `ZOOM Anterior`.
#[derive(Clone, Debug, Default)]
pub struct VistasAnteriores {
    pilha: Vec<(Ponto2D, f64)>,
}

impl VistasAnteriores {
    /// Guarda a vista de agora (centro e escala) antes de uma mudança de zoom.
    pub fn guardar(&mut self, v: &Visao) {
        if self
            .pilha
            .last()
            .is_some_and(|&(c, e)| c == v.centro && e == v.escala)
        {
            return;
        }
        if self.pilha.len() == VISTAS_LEMBRADAS {
            self.pilha.remove(0);
        }
        self.pilha.push((v.centro, v.escala));
    }

    /// Volta à vista anterior; `false` se não há.
    pub fn voltar(&mut self, v: &mut Visao) -> bool {
        match self.pilha.pop() {
            Some((c, e)) => {
                v.centro = c;
                v.escala = e;
                true
            }
            None => false,
        }
    }

    pub fn quantidade(&self) -> usize {
        self.pilha.len()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn p(x: f64, y: f64) -> Ponto2D {
        Ponto2D::novo(x, y)
    }

    #[test]
    fn y_da_tela_cresce_para_baixo_e_o_do_desenho_para_cima() {
        let v = Visao::default();
        let (l, a) = v.tamanho();
        let centro = v.para_desenho((l / 2.0, a / 2.0));
        assert_eq!(centro, p(0.0, 0.0));
        let acima = v.para_desenho((l / 2.0, a / 2.0 - 10.0));
        assert!(acima.y > 0.0 && acima.x == 0.0, "{acima:?}");
        let direita = v.para_desenho((l / 2.0 + 10.0, a / 2.0));
        assert_eq!(direita, p(50.0, 0.0));
    }

    #[test]
    fn ida_e_volta_tela_desenho() {
        let mut v = Visao::default();
        v.definir_centro(p(1234.5, -987.0));
        v.definir_escala(0.37);
        for t in [(0.0, 0.0), (999.0, 699.0), (500.5, 12.25)] {
            let d = v.para_desenho(t);
            let t2 = v.para_tela(d);
            assert!(
                (t.0 - t2.0).abs() < 1e-9 && (t.1 - t2.1).abs() < 1e-9,
                "{t:?} {t2:?}"
            );
        }
    }

    #[test]
    fn zoom_no_cursor_mantem_o_ponto_sob_o_cursor() {
        let mut v = Visao::default();
        v.definir_centro(p(300.0, 200.0));
        let cursor = (123.0, 456.0);
        let antes = v.para_desenho(cursor);
        v.aproximar_no_cursor(2.0, cursor);
        assert!((v.escala() - 2.5).abs() < 1e-12);
        let depois = v.para_desenho(cursor);
        assert!((antes.x - depois.x).abs() < 1e-9 && (antes.y - depois.y).abs() < 1e-9);
        v.roda(-3.0, cursor);
        let depois = v.para_desenho(cursor);
        assert!((antes.x - depois.x).abs() < 1e-9 && (antes.y - depois.y).abs() < 1e-9);
        assert!(v.escala() > 2.5, "a roda para trás afasta");
    }

    #[test]
    fn deslocar_leva_o_desenho_junto_com_o_mouse() {
        let mut v = Visao::default();
        let sob = v.para_desenho((100.0, 100.0));
        v.deslocar_px(30.0, -20.0);
        // O ponto que estava em (100,100) agora está em (130,80).
        let t = v.para_tela(sob);
        assert!(
            (t.0 - 130.0).abs() < 1e-9 && (t.1 - 80.0).abs() < 1e-9,
            "{t:?}"
        );
    }

    #[test]
    fn enquadrar_cabe_a_caixa_inteira_com_margem() {
        let mut v = Visao::default();
        v.definir_tamanho(800.0, 600.0);
        v.enquadrar((p(0.0, 0.0), p(4000.0, 3000.0)));
        let (a, b) = (v.para_tela(p(0.0, 0.0)), v.para_tela(p(4000.0, 3000.0)));
        assert!(
            a.0 >= MARGEM_DO_ENQUADRAMENTO_PX - 1e-6
                && b.0 <= 800.0 - MARGEM_DO_ENQUADRAMENTO_PX + 1e-6
        );
        assert!(
            b.1 >= MARGEM_DO_ENQUADRAMENTO_PX - 1e-6
                && a.1 <= 600.0 - MARGEM_DO_ENQUADRAMENTO_PX + 1e-6
        );
        // O centro da caixa é o centro da vista.
        assert_eq!(v.centro, p(2000.0, 1500.0));
    }

    #[test]
    fn entradas_hostis_sao_ignoradas() {
        let mut v = Visao::default();
        let antes = v;
        v.definir_escala(f64::NAN);
        v.definir_escala(-1.0);
        v.definir_escala(0.0);
        v.definir_centro(p(f64::NAN, 0.0));
        v.definir_tamanho(0.0, 10.0);
        v.deslocar_px(f64::INFINITY, 0.0);
        v.aproximar_no_cursor(f64::NAN, (0.0, 0.0));
        v.aproximar_no_cursor(-2.0, (0.0, 0.0));
        v.roda(f64::NAN, (0.0, 0.0));
        v.enquadrar((p(f64::NAN, 0.0), p(1.0, 1.0)));
        assert_eq!(v, antes);
        // Escalas absurdas vão ao intervalo.
        v.definir_escala(1e300);
        assert_eq!(v.escala(), ESCALA_MAXIMA);
        v.definir_escala(1e-300);
        assert_eq!(v.escala(), ESCALA_MINIMA);
    }

    #[test]
    fn caixa_de_um_ponto_so_centraliza() {
        let mut v = Visao::default();
        let e = v.escala();
        v.enquadrar((p(10.0, 10.0), p(10.0, 10.0)));
        assert_eq!(v.escala(), e);
        assert_eq!(v.centro, p(10.0, 10.0));
    }

    #[test]
    fn zoom_anterior_volta_e_lembra_poucas() {
        let mut v = Visao::default();
        let mut pilha = VistasAnteriores::default();
        for i in 0..40 {
            pilha.guardar(&v);
            v.definir_escala(1.0 + f64::from(i));
        }
        assert_eq!(pilha.quantidade(), VISTAS_LEMBRADAS);
        assert!(pilha.voltar(&mut v));
        assert_eq!(v.escala(), 39.0);
        let mut vazia = VistasAnteriores::default();
        assert!(!vazia.voltar(&mut v));
    }
}
