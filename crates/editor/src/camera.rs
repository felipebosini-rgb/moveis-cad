//! A câmera da sessão: órbita em torno de um alvo, deslocar, aproximar, vistas prontas,
//! perspectiva e paralela, enquadrar. Tudo em `f64`, milímetros, Z para cima.
//!
//! # Parametrização
//!
//! O olho fica em `alvo + distancia · (sen(az)·cos(el), −cos(az)·cos(el), sen(el))`:
//! azimute 0 e elevação 0 é a vista de frente (olho em −Y, olhando para +Y); azimute 90°
//! põe o olho em +X (vista da direita); elevação 90° é a vista de cima. A direita da imagem é
//! sempre `(cos az, sen az, 0)`, o que evita a degeneração do "para cima" nas vistas de cima
//! e de baixo.
//!
//! A altura visível no plano do alvo é `2 · distancia · tan(campo_de_visao / 2)` nas duas
//! projeções, então alternar entre perspectiva e paralela não muda o enquadramento.

use vista3d::matematica::{
    Caixa3, V3, cruz, distancia as dist, escalar, normalizar, somar, subtrair,
};
use vista3d::{CameraVista, Projecao, Raio};

/// Menor distância câmera–alvo, em mm. Com 1 mm, a altura visível no plano do alvo é de cerca de
/// 0,8 mm: é o limite de perto. Abaixo disso a placa de vídeo (f32) treme.
pub const DISTANCIA_MINIMA: f64 = 1.0;
/// Maior distância câmera–alvo.
pub const DISTANCIA_MAXIMA: f64 = 10_000_000.0;
/// Graus de órbita por pixel arrastado.
pub const GRAUS_POR_PIXEL: f64 = 0.4;
/// Fator de distância por passo de roda (0,85 = 15% mais perto a cada passo).
pub const FATOR_POR_PASSO: f64 = 0.85;
/// Abaixo desta distância (mm) o plano próximo da perspectiva é 40% da distância; a partir dela, 1%.
/// As duas dão 1 mm em 2,5 mm, então a passagem é contínua.
const LIMIAR_DA_BASE_DO_PERTO: f64 = 2.5;
/// Teto mínimo do plano próximo quando há cena (mm). Dentro de um cômodo de 4 m, o plano fica como era.
const TETO_MINIMO_DO_PERTO: f64 = 40.0;

/// Perspectiva ou paralela.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoProjecao {
    Perspectiva,
    Paralela,
}

/// As vistas prontas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VistaPronta {
    Topo,
    Frente,
    Tras,
    Esquerda,
    Direita,
    Isometrica,
}

impl VistaPronta {
    pub const TODAS: [VistaPronta; 6] = [
        VistaPronta::Topo,
        VistaPronta::Frente,
        VistaPronta::Tras,
        VistaPronta::Esquerda,
        VistaPronta::Direita,
        VistaPronta::Isometrica,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            VistaPronta::Topo => "Topo",
            VistaPronta::Frente => "Frente",
            VistaPronta::Tras => "Trás",
            VistaPronta::Esquerda => "Esquerda",
            VistaPronta::Direita => "Direita",
            VistaPronta::Isometrica => "Isométrica",
        }
    }

    /// Azimute e elevação (graus) da vista.
    pub fn angulos(self) -> (f64, f64) {
        match self {
            VistaPronta::Topo => (0.0, 90.0),
            VistaPronta::Frente => (0.0, 0.0),
            VistaPronta::Tras => (180.0, 0.0),
            VistaPronta::Esquerda => (270.0, 0.0),
            VistaPronta::Direita => (90.0, 0.0),
            // Isométrica verdadeira: olho em (+X, −Y, +Z), elevação atan(1/√2).
            VistaPronta::Isometrica => (45.0, (1.0f64 / 2.0f64.sqrt()).atan().to_degrees()),
        }
    }
}

/// A câmera de órbita. Os campos são públicos para leitura; mude com os métodos, que mantêm
/// os limites.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub alvo: V3,
    pub distancia: f64,
    /// Graus, em [0, 360).
    pub azimute: f64,
    /// Graus, em [−90, 90].
    pub elevacao: f64,
    pub projecao: TipoProjecao,
    /// Campo de visão vertical em graus.
    pub campo_de_visao: f64,
}

impl Default for Camera {
    fn default() -> Self {
        let (az, el) = VistaPronta::Isometrica.angulos();
        Camera {
            alvo: [0.0, 0.0, 0.0],
            distancia: 4000.0,
            azimute: az,
            elevacao: el,
            projecao: TipoProjecao::Perspectiva,
            campo_de_visao: 45.0,
        }
    }
}

fn normalizar_azimute(a: f64) -> f64 {
    a.rem_euclid(360.0)
}

impl Camera {
    /// Para a frente (do olho ao alvo), para a direita e para cima da imagem, unitários.
    pub fn direcoes(&self) -> (V3, V3, V3) {
        let (az, el) = (self.azimute.to_radians(), self.elevacao.to_radians());
        let para_olho = [az.sin() * el.cos(), -az.cos() * el.cos(), el.sin()];
        let frente = escalar(para_olho, -1.0);
        let direita = [az.cos(), az.sin(), 0.0];
        let cima = normalizar(cruz(direita, frente));
        (frente, direita, cima)
    }

    /// Posição do olho.
    pub fn posicao(&self) -> V3 {
        let (frente, _, _) = self.direcoes();
        subtrair(self.alvo, escalar(frente, self.distancia))
    }

    /// Altura visível (mm) no plano do alvo.
    pub fn altura_visivel(&self) -> f64 {
        2.0 * self.distancia * (self.campo_de_visao.to_radians() / 2.0).tan()
    }

    /// Arrasto de órbita em pixels (`dx` para a direita, `dy` para baixo): a cena gira
    /// junto com o mouse.
    pub fn orbitar(&mut self, dx: f64, dy: f64) {
        self.azimute = normalizar_azimute(self.azimute - dx * GRAUS_POR_PIXEL);
        self.elevacao = (self.elevacao + dy * GRAUS_POR_PIXEL).clamp(-90.0, 90.0);
    }

    /// Arrasto de deslocamento em pixels: a cena anda junto com o mouse. `altura_px` é a
    /// altura da área de vista em pixels.
    pub fn deslocar(&mut self, dx: f64, dy: f64, altura_px: f64) {
        if altura_px <= 0.0 {
            return;
        }
        let (_, direita, cima) = self.direcoes();
        let mm_por_px = self.altura_visivel() / altura_px;
        let delta = somar(
            escalar(direita, -dx * mm_por_px),
            escalar(cima, dy * mm_por_px),
        );
        self.alvo = somar(self.alvo, delta);
    }

    /// Aproxima (`passos` > 0) ou afasta (`passos` < 0). Com `cursor_ndc` (x e y de −1 a 1,
    /// y para cima) o ponto do plano do alvo sob o cursor fica parado na tela.
    ///
    /// **Perspectiva: não trava no alvo.** Quando a distância já está em [`DISTANCIA_MINIMA`]
    /// e a roda pede mais, o alvo anda para a frente ao longo da direção de visão (como
    /// atravessar o plano do alvo). O avanço total do olho é o mesmo de um zoom sem limite,
    /// `antiga · (1 − FATOR_POR_PASSO^passos)`: a parte que a distância absorve até o mínimo
    /// mais a que sobra e anda o alvo. Por isso o passo é proporcional e contínuo (perto do
    /// mínimo, 15% da distância por passo, sem salto).
    ///
    /// **Paralela: só a escala muda.** A imagem não depende da distância, só da altura
    /// visível, então andar o alvo para a frente não mostraria nada e o tiraria da obra sem
    /// a pessoa perceber. No mínimo o zoom para; o alvo só anda no plano, para manter o ponto
    /// sob o cursor parado.
    pub fn aproximar(&mut self, passos: f64, cursor_ndc: Option<(f64, f64)>, aspecto: f64) {
        let antiga = self.distancia;
        let desejada = antiga * FATOR_POR_PASSO.powf(passos);
        let nova = desejada.clamp(DISTANCIA_MINIMA, DISTANCIA_MAXIMA);
        // Quanto do avanço pedido sobrou depois de chegar ao mínimo.
        let passagem = if passos > 0.0
            && desejada < DISTANCIA_MINIMA
            && self.projecao == TipoProjecao::Perspectiva
        {
            (antiga * (1.0 - FATOR_POR_PASSO.powf(passos)) - (antiga - nova)).max(0.0)
        } else {
            0.0
        };
        let fator = nova / antiga;
        if let Some((nx, ny)) = cursor_ndc {
            let (_, direita, cima) = self.direcoes();
            let meia_altura = self.altura_visivel() / 2.0;
            let p = somar(
                self.alvo,
                somar(
                    escalar(direita, nx * meia_altura * aspecto),
                    escalar(cima, ny * meia_altura),
                ),
            );
            self.alvo = somar(self.alvo, escalar(subtrair(p, self.alvo), 1.0 - fator));
        }
        if passagem > 0.0 {
            let (frente, _, _) = self.direcoes();
            self.alvo = somar(self.alvo, escalar(frente, passagem));
        }
        self.distancia = nova;
    }

    /// Põe a referência do alvo a `profundidade` mm na frente do olho (a distância passa a ser
    /// essa, limitada a [`DISTANCIA_MINIMA`] e [`DISTANCIA_MAXIMA`]). Só na perspectiva e com
    /// número finito; senão não faz nada.
    ///
    /// O olho e os ângulos não mudam, e o alvo fica sobre o eixo da visão: a imagem é a mesma. Só
    /// o passo da roda e o do deslocar mudam, porque andam em proporção à distância.
    pub fn ancorar(&mut self, profundidade: f64) {
        if self.projecao != TipoProjecao::Perspectiva || !profundidade.is_finite() {
            return;
        }
        let olho = self.posicao();
        let (frente, _, _) = self.direcoes();
        self.distancia = profundidade.clamp(DISTANCIA_MINIMA, DISTANCIA_MAXIMA);
        self.alvo = somar(olho, escalar(frente, self.distancia));
    }

    /// O raio da perspectiva que passa pelo cursor. `ndc` é (x, y) de −1 a 1, com y para cima, e
    /// `aspecto` é largura / altura.
    ///
    /// A direção é `frente + direita · (nx · t · aspecto) + cima · (ny · t)`, com `t = tan(campo/2)`,
    /// **sem normalizar**: assim o parâmetro `t` do raio é a própria profundidade (a distância ao
    /// longo da direção de visão), e não a distância em linha reta.
    pub fn raio_do_cursor(&self, ndc: (f64, f64), aspecto: f64) -> Raio {
        let (frente, direita, cima) = self.direcoes();
        let t = (self.campo_de_visao.to_radians() / 2.0).tan();
        let (nx, ny) = ndc;
        let direcao = somar(
            frente,
            somar(escalar(direita, nx * t * aspecto), escalar(cima, ny * t)),
        );
        Raio {
            origem: self.posicao(),
            direcao,
        }
    }

    /// Gira para o azimute dado, em graus (passa de 360 volta), sem mexer na elevação.
    pub fn definir_azimute(&mut self, graus: f64) {
        self.azimute = normalizar_azimute(graus);
    }

    /// Põe a elevação dada, em graus (limitada a [−90, 90]), sem mexer no azimute nem no alvo.
    pub fn definir_elevacao(&mut self, graus: f64) {
        self.elevacao = graus.clamp(-90.0, 90.0);
    }

    /// Vai para uma vista pronta (mantém alvo, distância e projeção).
    pub fn definir_vista(&mut self, vista: VistaPronta) {
        let (az, el) = vista.angulos();
        self.azimute = az;
        self.elevacao = el;
    }

    pub fn definir_projecao(&mut self, projecao: TipoProjecao) {
        self.projecao = projecao;
    }

    pub fn alternar_projecao(&mut self) {
        self.projecao = match self.projecao {
            TipoProjecao::Perspectiva => TipoProjecao::Paralela,
            TipoProjecao::Paralela => TipoProjecao::Perspectiva,
        };
    }

    /// Enquadra a caixa inteira (esfera envolvente com 10% de folga), mantendo os ângulos.
    /// Caixa vazia não muda nada.
    pub fn enquadrar(&mut self, caixa: &Caixa3, aspecto: f64) {
        if caixa.e_vazia() {
            return;
        }
        let raio = (caixa.diagonal() / 2.0).max(50.0) * 1.1;
        let meio_v = (self.campo_de_visao.to_radians() / 2.0).sin();
        let meio_h = ((self.campo_de_visao.to_radians() / 2.0).tan() * aspecto.max(0.01))
            .atan()
            .sin();
        self.alvo = caixa.centro();
        self.distancia = (raio / meio_v.min(meio_h)).clamp(DISTANCIA_MINIMA, DISTANCIA_MAXIMA);
    }

    /// Plano próximo da perspectiva, em mm. A base acompanha a distância: 1% da distância, com
    /// piso de 1 mm e teto de 500 mm, a partir de [`LIMIAR_DA_BASE_DO_PERTO`]; abaixo dele, 40% da
    /// distância.
    ///
    /// Com cena, o plano não passa de `max(40 mm, 0,5 · distância do olho à caixa da cena)`. O
    /// alvo pode estar numa parede distante, e o plano não pode cortar a peça perto do olho: a
    /// caixa é que limita. Com o olho dentro da caixa, a distância é 0 e vale o piso de 40 mm.
    /// Sem cena (ou com a caixa vazia), não há teto.
    fn perto_da_perspectiva(&self, cena: Option<&Caixa3>) -> f64 {
        let base = if self.distancia >= LIMIAR_DA_BASE_DO_PERTO {
            (self.distancia * 0.01).clamp(1.0, 500.0)
        } else {
            self.distancia * 0.4
        };
        let teto = match cena.filter(|c| !c.e_vazia()) {
            None => f64::INFINITY,
            Some(caixa) => {
                let olho = self.posicao();
                let mais_perto = [0, 1, 2].map(|i| olho[i].clamp(caixa.min[i], caixa.max[i]));
                (0.5 * dist(olho, mais_perto)).max(TETO_MINIMO_DO_PERTO)
            }
        };
        base.min(teto)
    }

    /// A câmera como a vista 3D a entende. `cena` (caixa de tudo) serve para escolher os
    /// planos próximo e distante.
    pub fn para_vista(&self, cena: Option<&Caixa3>) -> CameraVista {
        let (_, _, cima) = self.direcoes();
        let extensao = cena
            .filter(|c| !c.e_vazia())
            .map_or(0.0, |c| dist(c.centro(), self.alvo) + c.diagonal() / 2.0);
        let longe = ((self.distancia + extensao) * 2.0).max(1000.0);
        let (projecao, perto) = match self.projecao {
            TipoProjecao::Perspectiva => (
                Projecao::Perspectiva {
                    campo_de_visao: self.campo_de_visao,
                },
                self.perto_da_perspectiva(cena),
            ),
            TipoProjecao::Paralela => (
                Projecao::Ortogonal {
                    altura: self.altura_visivel(),
                },
                -(extensao + self.distancia),
            ),
        };
        CameraVista {
            olho: self.posicao(),
            alvo: self.alvo,
            cima,
            projecao,
            perto,
            longe,
        }
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod testes {
    use super::*;

    fn perto(a: V3, b: V3) -> bool {
        dist(a, b) < 1e-6
    }

    #[test]
    fn vista_de_frente_olha_para_mais_y() {
        let mut c = Camera::default();
        c.definir_vista(VistaPronta::Frente);
        let (f, d, u) = c.direcoes();
        assert!(perto(f, [0.0, 1.0, 0.0]));
        assert!(perto(d, [1.0, 0.0, 0.0]));
        assert!(perto(u, [0.0, 0.0, 1.0]));
        assert!(perto(c.posicao(), [0.0, -4000.0, 0.0]));
    }

    #[test]
    fn as_seis_vistas_prontas() {
        let mut c = Camera::default();
        let caso = |v: VistaPronta, olho: V3, cima: V3, c: &mut Camera| {
            c.definir_vista(v);
            let p = c.posicao();
            let esperado = [olho[0] * 4000.0, olho[1] * 4000.0, olho[2] * 4000.0];
            assert!(perto(p, esperado), "{v:?}: {p:?}");
            let (_, _, u) = c.direcoes();
            if cima == [0.0; 3] {
                assert!(u[2] > 0.5, "{v:?} cima {u:?}");
            } else {
                assert!(perto(u, cima), "{v:?} cima {u:?}");
            }
        };
        caso(VistaPronta::Topo, [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], &mut c);
        caso(
            VistaPronta::Frente,
            [0.0, -1.0, 0.0],
            [0.0, 0.0, 1.0],
            &mut c,
        );
        caso(VistaPronta::Tras, [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], &mut c);
        caso(
            VistaPronta::Esquerda,
            [-1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            &mut c,
        );
        caso(
            VistaPronta::Direita,
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            &mut c,
        );
        let k = 1.0 / 3.0f64.sqrt();
        caso(VistaPronta::Isometrica, [k, -k, k], [0.0; 3], &mut c);
    }

    #[test]
    fn vista_de_cima_tem_direita_em_x_e_cima_em_y() {
        let mut c = Camera::default();
        c.definir_vista(VistaPronta::Topo);
        let (f, d, u) = c.direcoes();
        assert!(perto(f, [0.0, 0.0, -1.0]));
        assert!(perto(d, [1.0, 0.0, 0.0]));
        assert!(perto(u, [0.0, 1.0, 0.0]));
    }

    #[test]
    fn vistas_prontas_mantem_alvo_distancia_e_projecao() {
        let mut c = Camera::default();
        c.alvo = [1.0, 2.0, 3.0];
        c.distancia = 777.0;
        c.projecao = TipoProjecao::Paralela;
        c.definir_vista(VistaPronta::Direita);
        assert_eq!(c.alvo, [1.0, 2.0, 3.0]);
        assert_eq!(c.distancia, 777.0);
        assert_eq!(c.projecao, TipoProjecao::Paralela);
    }

    #[test]
    fn orbitar_para_a_direita_diminui_o_azimute() {
        let mut c = Camera::default();
        c.definir_vista(VistaPronta::Frente);
        c.orbitar(100.0, 0.0);
        assert!((c.azimute - (360.0 - 40.0)).abs() < 1e-9);
        // O olho foi para -X: a cena girou para a direita junto com o mouse.
        assert!(c.posicao()[0] < 0.0);
    }

    #[test]
    fn orbitar_limita_a_elevacao() {
        let mut c = Camera::default();
        c.orbitar(0.0, 100_000.0);
        assert_eq!(c.elevacao, 90.0);
        c.orbitar(0.0, -1_000_000.0);
        assert_eq!(c.elevacao, -90.0);
        assert!(c.posicao().iter().all(|v| v.is_finite()));
    }

    #[test]
    fn definir_elevacao_so_muda_a_elevacao_e_limita() {
        let mut c = Camera::default();
        let (azimute, alvo, distancia) = (c.azimute, c.alvo, c.distancia);
        c.definir_elevacao(5.0);
        assert_eq!(c.elevacao, 5.0);
        assert_eq!((c.azimute, c.alvo, c.distancia), (azimute, alvo, distancia));
        c.definir_elevacao(120.0);
        assert_eq!(c.elevacao, 90.0);
        c.definir_elevacao(-120.0);
        assert_eq!(c.elevacao, -90.0);
    }

    #[test]
    fn azimute_fica_em_0_360() {
        let mut c = Camera::default();
        c.azimute = 10.0;
        c.orbitar(100.0, 0.0);
        assert!((0.0..360.0).contains(&c.azimute));
        c.orbitar(-10_000.0, 0.0);
        assert!((0.0..360.0).contains(&c.azimute));
    }

    #[test]
    fn deslocar_move_o_alvo_no_plano_da_imagem() {
        let mut c = Camera::default();
        c.definir_vista(VistaPronta::Frente);
        c.distancia = 1000.0;
        let mm_px = c.altura_visivel() / 500.0;
        c.deslocar(10.0, 0.0, 500.0);
        // Arrastar para a direita leva a câmera para a esquerda (-X).
        assert!(perto(c.alvo, [-10.0 * mm_px, 0.0, 0.0]));
        c.deslocar(0.0, 10.0, 500.0);
        // Arrastar para baixo leva a câmera para cima.
        assert!(perto(c.alvo, [-10.0 * mm_px, 0.0, 10.0 * mm_px]));
        c.deslocar(5.0, 5.0, 0.0); // altura zero: ignora
        assert!(perto(c.alvo, [-10.0 * mm_px, 0.0, 10.0 * mm_px]));
    }

    #[test]
    fn aproximar_reduz_a_distancia_e_respeita_os_limites() {
        let mut c = Camera::default();
        c.aproximar(1.0, None, 1.0);
        assert!((c.distancia - 4000.0 * FATOR_POR_PASSO).abs() < 1e-9);
        c.aproximar(-1.0, None, 1.0);
        assert!((c.distancia - 4000.0).abs() < 1e-6);
        c.aproximar(10_000.0, None, 1.0);
        assert_eq!(c.distancia, DISTANCIA_MINIMA);
        c.aproximar(-10_000.0, None, 1.0);
        assert_eq!(c.distancia, DISTANCIA_MAXIMA);
    }

    #[test]
    fn aproximar_no_minimo_atravessa_o_plano_do_alvo_na_perspectiva() {
        for cursor in [None, Some((0.3, -0.2))] {
            let mut c = Camera::default();
            c.projecao = TipoProjecao::Perspectiva;
            c.distancia = DISTANCIA_MINIMA;
            let (frente, _, _) = c.direcoes();
            let (olho, alvo) = (c.posicao(), c.alvo);
            c.aproximar(3.0, cursor, 1.5);
            assert_eq!(c.distancia, DISTANCIA_MINIMA);
            let andou = subtrair(c.alvo, alvo);
            assert!(
                vista3d::matematica::dot(andou, frente) > 0.3 * DISTANCIA_MINIMA,
                "{cursor:?}: o alvo devia andar para a frente ({andou:?})"
            );
            // O olho foi junto, para a frente.
            assert!(
                vista3d::matematica::dot(subtrair(c.posicao(), olho), frente)
                    > 0.3 * DISTANCIA_MINIMA
            );
        }
        // Afastar não mexe no alvo.
        let mut c = Camera::default();
        c.distancia = DISTANCIA_MINIMA;
        let alvo = c.alvo;
        c.aproximar(-3.0, None, 1.0);
        assert_eq!(c.alvo, alvo);
        assert!(c.distancia > DISTANCIA_MINIMA);
    }

    #[test]
    fn aproximar_na_paralela_so_muda_a_escala_e_nao_move_o_alvo() {
        let mut c = Camera::default();
        c.projecao = TipoProjecao::Paralela;
        c.distancia = DISTANCIA_MINIMA;
        let alvo = c.alvo;
        // Sem cursor: o alvo não anda, nem em muitas voltas de roda.
        for _ in 0..50 {
            c.aproximar(3.0, None, 1.5);
        }
        assert_eq!(c.distancia, DISTANCIA_MINIMA);
        assert_eq!(c.alvo, alvo);
        // Chegando ao mínimo vindo de longe, o alvo também não anda.
        let mut c = Camera::default();
        c.projecao = TipoProjecao::Paralela;
        c.aproximar(10_000.0, None, 1.0);
        assert_eq!(c.distancia, DISTANCIA_MINIMA);
        assert_eq!(c.alvo, Camera::default().alvo);
        // Com cursor no mínimo: o alvo continua no plano do alvo (nada ao longo da visão).
        let (frente, _, _) = c.direcoes();
        c.aproximar(3.0, Some((0.3, -0.2)), 1.5);
        assert!(
            vista3d::matematica::dot(subtrair(c.alvo, Camera::default().alvo), frente).abs() < 1e-9
        );
    }

    #[test]
    fn passo_da_roda_perto_do_minimo_e_continuo_na_perspectiva() {
        // Avanço do olho ao longo da visão num passo de roda, em função da distância inicial,
        // atravessando o mínimo: não pode haver salto.
        let avanco = |d: f64| {
            let mut c = Camera::default();
            c.projecao = TipoProjecao::Perspectiva;
            c.distancia = d;
            let (frente, _, _) = c.direcoes();
            let antes = c.posicao();
            c.aproximar(1.0, None, 1.0);
            vista3d::matematica::dot(subtrair(c.posicao(), antes), frente)
        };
        let mut anterior = avanco(12.0);
        let mut d = 12.0;
        while d > DISTANCIA_MINIMA - 1e-12 {
            d -= 0.05;
            let atual = avanco(d.max(DISTANCIA_MINIMA));
            assert!(
                (atual - anterior).abs() < 0.02,
                "salto em d = {d}: {anterior} -> {atual}"
            );
            anterior = atual;
        }
        // No mínimo o passo é 15% da distância, não centenas de mm.
        let no_minimo = avanco(DISTANCIA_MINIMA);
        assert!((no_minimo - DISTANCIA_MINIMA * (1.0 - FATOR_POR_PASSO)).abs() < 1e-9);
        // Em todo o trecho o avanço é 15% da distância (sem degrau na passagem).
        for d in [10.0, 10.5, 11.0, 11.76, 12.0, 100.0] {
            assert!(
                (avanco(d) - d * (1.0 - FATOR_POR_PASSO)).abs() < 1e-9,
                "d = {d}"
            );
        }
    }

    #[test]
    fn aproximar_no_cursor_mantem_o_ponto_sob_o_cursor() {
        for proj in [TipoProjecao::Perspectiva, TipoProjecao::Paralela] {
            let mut c = Camera::default();
            c.projecao = proj;
            c.alvo = [100.0, 200.0, 300.0];
            let aspecto = 1.6;
            let cursor = (0.5, -0.3);
            let vista_antes = c.para_vista(None);
            let (l, a) = (1600.0, 1000.0);
            // Ponto do plano do alvo sob o cursor, antes.
            let (_, d, u) = c.direcoes();
            let meia = c.altura_visivel() / 2.0;
            let p = somar(
                c.alvo,
                somar(
                    escalar(d, cursor.0 * meia * aspecto),
                    escalar(u, cursor.1 * meia),
                ),
            );
            let antes = vista_antes.projetar(p, l, a).unwrap();
            c.aproximar(3.0, Some(cursor), aspecto);
            let depois = c.para_vista(None).projetar(p, l, a).unwrap();
            assert!((antes.0 - depois.0).abs() < 1e-6, "{proj:?}");
            assert!((antes.1 - depois.1).abs() < 1e-6, "{proj:?}");
        }
    }

    #[test]
    fn alternar_projecao_ida_e_volta_e_mesmo_enquadramento() {
        let mut c = Camera::default();
        let h = c.altura_visivel();
        c.alternar_projecao();
        assert_eq!(c.projecao, TipoProjecao::Paralela);
        let v = c.para_vista(None);
        match v.projecao {
            Projecao::Ortogonal { altura } => assert!((altura - h).abs() < 1e-9),
            _ => panic!("devia ser paralela"),
        }
        c.alternar_projecao();
        assert_eq!(c.projecao, TipoProjecao::Perspectiva);
    }

    #[test]
    fn enquadrar_poe_a_caixa_inteira_na_imagem() {
        for proj in [TipoProjecao::Perspectiva, TipoProjecao::Paralela] {
            for aspecto in [0.5, 1.0, 2.0] {
                let mut c = Camera::default();
                c.projecao = proj;
                let caixa = Caixa3 {
                    min: [-2000.0, 500.0, 0.0],
                    max: [3000.0, 1500.0, 2400.0],
                };
                c.enquadrar(&caixa, aspecto);
                assert!(perto(c.alvo, caixa.centro()));
                let (l, a) = (1000.0 * aspecto, 1000.0);
                let v = c.para_vista(Some(&caixa));
                for canto in caixa.cantos() {
                    let (x, y, _) = v.projetar(canto, l, a).unwrap();
                    assert!(
                        (0.0..=l).contains(&x) && (0.0..=a).contains(&y),
                        "{proj:?} {aspecto}: canto fora ({x}, {y})"
                    );
                }
            }
        }
    }

    #[test]
    fn enquadrar_caixa_vazia_nao_muda() {
        let mut c = Camera::default();
        let antes = c;
        c.enquadrar(&Caixa3::VAZIA, 1.0);
        assert_eq!(c, antes);
    }

    // Plano próximo da perspectiva nos casos da regra (dentro da caixa, fora dela, distância 1 mm).
    #[test]
    fn plano_proximo_da_perspectiva_nos_casos_da_regra() {
        let de_frente = |distancia: f64| {
            let mut c = Camera {
                distancia,
                ..Camera::default()
            };
            c.definir_vista(VistaPronta::Frente);
            c
        };
        let dentro = Caixa3 {
            min: [-20000.0; 3],
            max: [20000.0; 3],
        };
        // Dentro da caixa, alvo a 10.000 mm: o teto de 40 mm.
        assert_eq!(de_frente(10000.0).para_vista(Some(&dentro)).perto, 40.0);
        // Dentro da caixa, alvo a 2.000 mm: 1% da distância, como antes.
        assert!((de_frente(2000.0).para_vista(Some(&dentro)).perto - 20.0).abs() < 1e-9);
        // Olho a 200 mm da caixa, alvo a 10.000 mm: metade da distância à caixa, 100 mm.
        let ao_lado = Caixa3 {
            min: [-1000.0, -9800.0, -1000.0],
            max: [1000.0, -9000.0, 1000.0],
        };
        assert!((de_frente(10000.0).para_vista(Some(&ao_lado)).perto - 100.0).abs() < 1e-9);
        // Distância de 1 mm: 40% da distância.
        assert!((de_frente(1.0).para_vista(None).perto - 0.4).abs() < 1e-12);
    }

    // Teste 3: ancorar não muda a projeção de um ponto qualquer nem o olho; na paralela não faz nada.
    #[test]
    fn ancorar_nao_muda_a_imagem_nem_o_olho() {
        let mut c = Camera::default();
        c.alvo = [100.0, 200.0, 300.0];
        let olho = c.posicao();
        let p = [500.0, -300.0, 900.0];
        let antes = c.para_vista(None).projetar(p, 1600.0, 1000.0).unwrap();
        c.ancorar(2500.0);
        let depois = c.para_vista(None).projetar(p, 1600.0, 1000.0).unwrap();
        assert!((antes.0 - depois.0).abs() < 1e-6, "x: {antes:?} {depois:?}");
        assert!((antes.1 - depois.1).abs() < 1e-6, "y: {antes:?} {depois:?}");
        assert!(dist(c.posicao(), olho) < 1e-6);
        assert!((c.distancia - 2500.0).abs() < 1e-9);
        // Na paralela não faz nada.
        let mut par = Camera::default();
        par.projecao = TipoProjecao::Paralela;
        let antes_par = par;
        par.ancorar(2500.0);
        assert_eq!(par, antes_par);
        // Número não finito não faz nada.
        let mut nan = Camera::default();
        let antes_nan = nan;
        nan.ancorar(f64::NAN);
        assert_eq!(nan, antes_nan);
    }

    #[test]
    fn planos_cobrem_a_cena_nas_duas_projecoes() {
        let caixa = Caixa3 {
            min: [-5000.0, -5000.0, 0.0],
            max: [5000.0, 5000.0, 3000.0],
        };
        for proj in [TipoProjecao::Perspectiva, TipoProjecao::Paralela] {
            let mut c = Camera::default();
            c.projecao = proj;
            c.enquadrar(&caixa, 1.5);
            let v = c.para_vista(Some(&caixa));
            assert!(v.longe > v.perto);
            let m = v.matriz_visao_projecao(1.5);
            for canto in caixa.cantos() {
                let clip = vista3d::matematica::recortar(&m, canto);
                let z = clip[2] / clip[3];
                assert!((0.0..=1.0).contains(&z), "{proj:?}: z = {z}");
            }
        }
    }
}
