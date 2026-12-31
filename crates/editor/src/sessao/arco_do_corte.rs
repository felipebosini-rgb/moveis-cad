//! O arco de girar o corte: um arco laranja em volta da base da seta, no plano horizontal do centro `C`. Arrastá-lo
//! gira o corte em volta da vertical, de 15 em 15 graus (1 em 1 com Ctrl), como no SolidWorks. O arco aparece em
//! Inclinado, De frente e De lado; no Deitado, e na vista Realista, não há arco. Esta parte não desenha: a tela
//! pinta a polilinha que [`ArcoDoCorte`] devolve.
//!
//! O ângulo do ponteiro é o de `h(g) = (sen g, −cos g, 0)`: o ponto `P` em que o raio do ponteiro cruza o plano do
//! centro, medido em volta de `C`. Assim o meio do arco (`g`) e o giro do corte são o mesmo número.

use vista3d::matematica::{V3, comprimento, escalar, normalizar, somar, subtrair};
use vista3d::{CameraVista, ModoVista};

use super::seta_do_corte::{
    ArrastoDoCorte, comprimento_da_seta, distancia_ao_segmento, e_perspectiva,
};
use super::{Ferramenta, Sessao};
use crate::corte_ajustavel::{CorteAjustavel, DirecaoDoCorte, normalizar_giro};

/// Passo do giro (graus) com o arrasto normal: o giro encaixa em múltiplos de 15.
const PASSO_DO_GIRO: f64 = 15.0;
/// Passo do giro (graus) com Ctrl apertado.
const PASSO_FINO: f64 = 1.0;
/// Raio do arco (px lógicos) na profundidade do centro.
const RAIO_DO_ARCO_PX: f64 = 60.0;
/// Passo (graus) dos pontos do arco: 21 pontos de `g − 50°` a `g + 50°`.
const PASSO_DOS_PONTOS_GRAUS: f64 = 5.0;
/// Quantos passos vão de cada lado do meio do arco (10 × 5° = 50°).
const PASSOS_PARA_CADA_LADO: i32 = 10;
/// Distância (px lógicos) até o arco em que o ponteiro o pega.
const TOLERANCIA_DO_ARCO_PX: f64 = 10.0;
/// Inclinação (graus) abaixo da qual o Inclinado não tem arco.
const INCLINACAO_MINIMA_GRAUS: f64 = 5.0;
/// Módulo mínimo de `d·Z` (raio do centro com a vertical): abaixo disso a vista é de lado e o arco some.
const LIMITE_DO_RAIO_NA_HORIZONTAL: f64 = 0.17;

/// O arco de girar na tela, em pixels físicos: a polilinha de 21 pontos e se ele pega.
#[derive(Clone, Debug, PartialEq)]
pub struct ArcoDoCorte {
    /// Os 21 pontos do arco, de `g − 50°` a `g + 50°`, projetados na tela.
    pub pontos: Vec<(f64, f64)>,
    /// Se o ponteiro pega o arco: só na ferramenta Selecionar. Fora dela o arco aparece cinza e não pega.
    pub pega: bool,
}

/// O arrasto do arco em curso: o corte do começo, o centro `C`, o giro e o ângulo do ponteiro do começo, o último
/// ângulo, o acumulado desde o começo e o giro que está no corte agora.
#[derive(Clone, Copy, Debug)]
pub(super) struct ArrastoArcoCorte {
    /// O corte inteiro do começo: o Esc o restaura.
    pub(super) corte: CorteAjustavel,
    /// O centro `C` (mm), fixo durante o arrasto.
    pub(super) centro: V3,
    /// O giro do começo (graus).
    pub(super) g0: f64,
    /// O ângulo do ponteiro no último movimento que contou (graus).
    pub(super) ultimo: f64,
    /// O quanto o ponteiro andou desde o começo (graus; pode passar de 360).
    pub(super) acumulado: f64,
    /// O giro que está no corte agora (graus).
    pub(super) aplicado: f64,
}

/// A geometria do arco no instante: o centro, o giro do meio e o arco na tela.
struct Geometria {
    centro: V3,
    giro: f64,
    arco: ArcoDoCorte,
}

/// O ângulo (graus, em (−180, 180]) do ponto `p` em volta de `c`, no plano horizontal: `atan2(P.x − C.x, −(P.y − C.y))`.
/// É o `g` de `h(g)`, então `P = C + R·h(g)` devolve `g`.
pub(super) fn angulo_do_ponto(p: V3, c: V3) -> f64 {
    (p[0] - c[0]).atan2(-(p[1] - c[1])).to_degrees()
}

/// A diferença `atual − anterior` (graus) trazida para (−180, 180]: passar de 180 não vira um pulo de 360.
pub(super) fn diferenca_de_angulo(atual: f64, anterior: f64) -> f64 {
    let d = (atual - anterior).rem_euclid(360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

/// O giro (graus, em [0, 360)) do arrasto: `g0 + acumulado` no múltiplo de `passo` mais perto. Enquanto o acumulado não
/// passou de metade do passo, é `g0` sem arredondar. Não é em passos a partir de `g0`: o giro encaixa nos múltiplos.
pub(super) fn giro_do_arrasto(g0: f64, acumulado: f64, passo: f64) -> f64 {
    let bruto = if diferenca_de_angulo(acumulado, 0.0).abs() <= passo / 2.0 {
        g0
    } else {
        ((g0 + acumulado) / passo).round() * passo
    };
    normalizar_giro(bruto)
}

/// Se o ponto cai na tela (`0..largura`, `0..altura`).
pub(super) fn na_tela(cam: &CameraVista, p: V3, largura: f64, altura: f64) -> bool {
    cam.projetar(p, largura, altura)
        .is_some_and(|(x, y, _)| (0.0..=largura).contains(&x) && (0.0..=altura).contains(&y))
}

/// A distância (px) do ponto à polilinha. NaN não pega: `f64::min` ignora NaN e a distância fica infinita.
fn distancia_a_polilinha(p: (f64, f64), pontos: &[(f64, f64)]) -> f64 {
    pontos
        .windows(2)
        .map(|w| distancia_ao_segmento(p, w[0], w[1]))
        .fold(f64::INFINITY, f64::min)
}

impl Sessao {
    /// O arco de girar na tela. `None` se o corte está desligado, no Deitado, na vista Realista, sem seta, com o
    /// Inclinado quase reto (menos de 5°), com a vista quase de lado para o plano, ou se algum ponto não se projeta.
    pub fn arco_do_corte(&mut self) -> Option<ArcoDoCorte> {
        self.geometria_do_arco().map(|g| g.arco)
    }

    /// Se o ponteiro pega o arco: ele pega ali (até `10 × escala` px da polilinha, e o raio do ponteiro cruza o plano
    /// do centro). A seta ganha onde os dois ficam perto: se a seta pega o ponteiro, o arco não pega.
    pub fn sobre_o_arco_do_corte(&mut self, pos: (f64, f64)) -> bool {
        let Some(g) = self.geometria_do_arco() else {
            return false;
        };
        if !g.arco.pega || self.sobre_a_seta_do_corte(pos) {
            return false;
        }
        let perto =
            distancia_a_polilinha(pos, &g.arco.pontos) <= TOLERANCIA_DO_ARCO_PX * self.escala;
        perto && self.ponto_do_ponteiro_no_plano(pos, g.centro).is_some()
    }

    /// Começa o arrasto do arco se o ponteiro pega o arco. Guarda o corte inteiro, o centro, o giro e o ângulo do
    /// ponteiro. `true` se pegou.
    pub fn iniciar_arrasto_arco_corte(&mut self, pos: (f64, f64)) -> bool {
        if !self.sobre_o_arco_do_corte(pos) {
            return false;
        }
        let Some(g) = self.geometria_do_arco() else {
            return false;
        };
        let Some(p) = self.ponto_do_ponteiro_no_plano(pos, g.centro) else {
            return false;
        };
        let a0 = angulo_do_ponto(p, g.centro);
        let arrasto = ArrastoArcoCorte {
            corte: *self.corte_ajustavel(),
            centro: g.centro,
            g0: g.giro,
            ultimo: a0,
            acumulado: 0.0,
            aplicado: g.giro,
        };
        self.arrasto_do_corte = Some(Box::new(ArrastoDoCorte::Arco(arrasto)));
        true
    }

    /// Leva o giro ao ponteiro: o acumulado do ângulo, encaixado em 15° (1° com `fino`). `true` só se o giro mudou no
    /// corte. Sem o ponto no plano (ou sem arrasto), `false` e nada muda.
    pub fn atualizar_arrasto_arco_corte(&mut self, pos: (f64, f64), fino: bool) -> bool {
        let Some(mut arrasto) = self.arrasto_do_arco() else {
            return false;
        };
        let Some(p) = self.ponto_do_ponteiro_no_plano(pos, arrasto.centro) else {
            return false;
        };
        let a = angulo_do_ponto(p, arrasto.centro);
        arrasto.acumulado += diferenca_de_angulo(a, arrasto.ultimo);
        arrasto.ultimo = a;
        let passo = if fino { PASSO_FINO } else { PASSO_DO_GIRO };
        let giro = giro_do_arrasto(arrasto.g0, arrasto.acumulado, passo);
        let mut mudou = false;
        if giro != arrasto.aplicado && self.aplicar_giro(arrasto.centro, giro) {
            arrasto.aplicado = giro;
            mudou = true;
        }
        self.gravar_arrasto_arco(arrasto);
        mudou
    }

    /// Esc com o arrasto do arco: volta o corte inteiro ao do começo e encerra o arrasto. `true` se havia arrasto.
    pub fn cancelar_arrasto_arco_corte(&mut self) -> bool {
        let Some(arrasto) = self.arrasto_do_arco() else {
            return false;
        };
        self.arrasto_do_corte = None;
        self.corte = arrasto.corte;
        self.contorno_do_corte.zerar_leve();
        self.contorno_do_corte.soltar_a_barra();
        true
    }

    /// Solta o arrasto do arco (o corte fica como está).
    pub fn encerrar_arrasto_arco_corte(&mut self) {
        if self.arrasto_do_arco().is_some() {
            self.arrasto_do_corte = None;
            self.contorno_do_corte.zerar_leve();
        }
    }

    /// Se o arrasto do arco está em curso.
    pub fn arrastando_arco_corte(&self) -> bool {
        self.arrasto_do_arco().is_some()
    }

    /// Pega a alça do corte: a seta, se o ponteiro pega a seta; senão o arco. `true` se pegou alguma.
    pub fn pegar_alca_do_corte(&mut self, pos: (f64, f64)) -> bool {
        self.iniciar_arrasto_alca_corte(pos) || self.iniciar_arrasto_arco_corte(pos)
    }

    /// Leva a alça em curso ao ponteiro: o arco, se é ele que arrasta; senão a seta. `fino` (Ctrl) faz o giro do arco
    /// de 1 em 1 grau. `true` se o corte mudou.
    pub fn arrastar_alca_do_corte(&mut self, pos: (f64, f64), fino: bool) -> bool {
        if self.arrastando_arco_corte() {
            self.atualizar_arrasto_arco_corte(pos, fino)
        } else {
            self.atualizar_arrasto_alca_corte(pos)
        }
    }

    /// Solta a alça: o arrasto do arco e o da seta, cada um só se é ele que está em curso.
    pub fn soltar_alca_do_corte(&mut self) {
        self.encerrar_arrasto_arco_corte();
        self.encerrar_arrasto_alca_corte();
    }

    /// O Esc com a alça em curso: o corte volta ao do começo. `true` se havia arrasto (do arco ou da seta).
    pub fn cancelar_alca_do_corte(&mut self) -> bool {
        self.cancelar_arrasto_arco_corte() || self.cancelar_arrasto_alca_corte()
    }

    /// O arrasto do arco, se é ele que está em curso.
    pub(super) fn arrasto_do_arco(&self) -> Option<ArrastoArcoCorte> {
        match self.arrasto_do_corte.as_deref() {
            Some(ArrastoDoCorte::Arco(a)) => Some(*a),
            _ => None,
        }
    }

    /// Guarda o estado do arrasto do arco (se é ele que está em curso).
    fn gravar_arrasto_arco(&mut self, arrasto: ArrastoArcoCorte) {
        if let Some(ArrastoDoCorte::Arco(a)) = self.arrasto_do_corte.as_deref_mut() {
            *a = arrasto;
        }
    }

    /// Põe o giro no corte. No Inclinado, troca o ângulo com a âncora `centro`. De frente e de lado passam a Inclinado
    /// em volta de `centro` (`girar_em_pe`). No Deitado não há arco: `false`.
    fn aplicar_giro(&mut self, centro: V3, giro: f64) -> bool {
        match self.corte.direcao() {
            DirecaoDoCorte::Inclinado => {
                // O giro é em volta do `centro` que aparece. Se a âncora guardada é outra (fora da tela), ela sai: senão
                // o plano giraria em volta de um ponto que a pessoa não vê.
                if self.corte.ancora_do_giro() != Some(centro) {
                    self.corte.soltar_ancora_do_giro();
                }
                let inclinacao = self.corte.inclinacao();
                self.corte.definir_angulo(inclinacao, giro, Some(centro))
            }
            DirecaoDoCorte::DeFrente | DirecaoDoCorte::DeLado => {
                self.corte.girar_em_pe(giro, centro)
            }
            DirecaoDoCorte::Deitado => false,
        }
    }

    /// O ponto `P` em que o raio do pixel `pos` cruza o plano horizontal de `centro`. Em perspectiva, à frente do olho;
    /// na paralela, qualquer lado. `None` se o raio não cruza, se `P` está a menos de 1e-6 mm de `centro` ou não é finito.
    fn ponto_do_ponteiro_no_plano(&mut self, pos: (f64, f64), centro: V3) -> Option<V3> {
        let (largura, altura) = self.viewport;
        let cam = self.camera_vista();
        let raio = cam.raio_do_pixel(pos.0, pos.1, largura, altura)?;
        let d = raio.direcao;
        if d[2].abs() < 1e-12 {
            return None;
        }
        let t = (centro[2] - raio.origem[2]) / d[2];
        if !t.is_finite() || (e_perspectiva(&cam) && t <= 0.0) {
            return None;
        }
        let p = somar(raio.origem, escalar(d, t));
        let longe_do_centro = comprimento(subtrair(p, centro)) >= 1e-6;
        (longe_do_centro && p.iter().all(|v| v.is_finite())).then_some(p)
    }

    /// A geometria do arco: o centro (o do arrasto, se há arrasto; senão a âncora do giro se cai na tela; senão a base
    /// da seta), o giro do meio e os 21 pontos projetados. `None` nos casos de `arco_do_corte`.
    fn geometria_do_arco(&mut self) -> Option<Geometria> {
        if self.modo_vista() == ModoVista::Realista {
            return None;
        }
        let corte = *self.corte_ajustavel();
        let giro = match corte.direcao() {
            DirecaoDoCorte::Deitado => return None,
            DirecaoDoCorte::DeFrente => 0.0,
            DirecaoDoCorte::DeLado => 90.0,
            DirecaoDoCorte::Inclinado => {
                if corte.inclinacao() < INCLINACAO_MINIMA_GRAUS {
                    return None;
                }
                corte.giro()
            }
        };
        let (_, base_a, _) = self.seta_com_a()?;
        let (largura, altura) = self.viewport;
        let escala = self.escala;
        let cam = self.camera_vista();
        // O centro é o `A` da seta (`seta_com_a`): o arco e a seta ficam no mesmo ponto, com ou sem arrasto.
        let centro = base_a;
        let (cx, cy, _) = cam.projetar(centro, largura, altura)?;
        let raio_do_centro = cam.raio_do_pixel(cx, cy, largura, altura)?;
        if normalizar(raio_do_centro.direcao)[2].abs() < LIMITE_DO_RAIO_NA_HORIZONTAL {
            return None;
        }
        let raio = comprimento_da_seta(
            &cam,
            centro,
            (cx, cy),
            RAIO_DO_ARCO_PX,
            escala,
            largura,
            altura,
        )?;
        let mut pontos = Vec::with_capacity((2 * PASSOS_PARA_CADA_LADO + 1) as usize);
        for k in -PASSOS_PARA_CADA_LADO..=PASSOS_PARA_CADA_LADO {
            let a = (giro + PASSO_DOS_PONTOS_GRAUS * f64::from(k)).to_radians();
            let p = somar(centro, [raio * a.sin(), -raio * a.cos(), 0.0]);
            let (x, y, _) = cam.projetar(p, largura, altura)?;
            pontos.push((x, y));
        }
        let pega = self.ferramenta() == Ferramenta::Selecionar;
        Some(Geometria {
            centro,
            giro,
            arco: ArcoDoCorte { pontos, pega },
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn diferenca_passa_de_180_sem_pulo() {
        // De 170° para −170° (ou 190°) o ponteiro andou 20°, não 340°.
        assert!((diferenca_de_angulo(-170.0, 170.0) - 20.0).abs() < 1e-9);
        assert!((diferenca_de_angulo(170.0, -170.0) + 20.0).abs() < 1e-9);
        assert!((diferenca_de_angulo(30.0, 10.0) - 20.0).abs() < 1e-9);
    }

    #[test]
    fn giro_encaixa_em_15_e_fica_parado_ate_metade_do_passo() {
        // Com g0 0: 37° dá 30 e 38° dá 45.
        assert_eq!(giro_do_arrasto(0.0, 37.0, PASSO_DO_GIRO), 30.0);
        assert_eq!(giro_do_arrasto(0.0, 38.0, PASSO_DO_GIRO), 45.0);
        // Fino: 37,4 dá 37.
        assert_eq!(giro_do_arrasto(0.0, 37.4, PASSO_FINO), 37.0);
        // Começando em 22,5: andar 3° não muda nada; andar 10° dá 30.
        assert_eq!(giro_do_arrasto(22.5, 3.0, PASSO_DO_GIRO), 22.5);
        assert_eq!(giro_do_arrasto(22.5, 10.0, PASSO_DO_GIRO), 30.0);
        // Para trás: −15 vira 345 (o giro fica em [0, 360)).
        assert_eq!(giro_do_arrasto(0.0, -15.0, PASSO_DO_GIRO), 345.0);
    }

    #[test]
    fn volta_inteira_parada_nao_pula_de_passo() {
        // Uma volta inteira de 22,5 volta a 22,5 (zona parada), e uma volta mais 10° dá 30.
        assert_eq!(giro_do_arrasto(22.5, 360.0, PASSO_DO_GIRO), 22.5);
        assert_eq!(giro_do_arrasto(22.5, 370.0, PASSO_DO_GIRO), 30.0);
    }

    #[test]
    fn angulo_do_ponto_do_meio_do_arco_e_o_giro() {
        let c = [0.0, 0.0, 0.0];
        for g in [0.0_f64, 30.0, 90.0, -30.0] {
            let g_rad = g.to_radians();
            let p = [100.0 * g_rad.sin(), -100.0 * g_rad.cos(), 0.0];
            let a = angulo_do_ponto(p, c);
            assert!((diferenca_de_angulo(a, g)).abs() < 1e-9, "g {g}: {a}");
        }
    }
}

#[cfg(test)]
mod ancora_do_arrasto {
    use super::*;
    use crate::exemplo::projeto_de_exemplo;

    /// Com a âncora guardada longe da tela, o arrasto gira em volta do centro que aparece (o do arco), e esse centro
    /// vira a âncora. A âncora guardada não pode prender o giro: o plano giraria em volta de um ponto que a pessoa não vê.
    #[test]
    fn aplicar_giro_usa_o_centro_do_arrasto_quando_a_ancora_guardada_esta_longe() {
        let mut s = Sessao::com_projeto(projeto_de_exemplo());
        s.escolher_direcao_do_corte(DirecaoDoCorte::Inclinado);
        s.alternar_corte_3d();
        let longe = [1.0e4, 1.0e4, 0.0];
        assert!(
            s.corte.definir_angulo(45.0, 0.0, Some(longe)),
            "a âncora longe fica guardada"
        );
        let e = s.corte.eixo();
        let centro = [
            e[0] * s.corte.cota(),
            e[1] * s.corte.cota(),
            e[2] * s.corte.cota(),
        ];
        assert!(s.aplicar_giro(centro, 30.0), "o giro aplica");
        assert_eq!(
            s.corte.ancora_do_giro(),
            Some(centro),
            "o centro do arrasto vira a âncora"
        );
        assert!((s.corte.giro() - 30.0).abs() < 1e-9, "giro 30");
    }

    /// Com o arrasto do arco em curso, o arco é desenhado em volta do `centro` do arrasto, mesmo fora da tela. Sem o
    /// arrasto, o arco é o de sempre (`centro` da âncora na tela, ou a base da seta). Se o desenho usasse a base, o
    /// arco mudaria de lugar no meio do arrasto, em volta de um ponto que o giro não usa.
    #[test]
    fn arco_em_arrasto_fica_em_volta_do_centro_do_arrasto_mesmo_fora_da_tela() {
        let mut s = Sessao::com_projeto(projeto_de_exemplo());
        s.definir_vista(crate::camera::VistaPronta::Isometrica);
        s.definir_viewport(1000.0, 700.0);
        s.escolher_direcao_do_corte(DirecaoDoCorte::Inclinado);
        assert!(s.definir_angulo_do_corte(45.0, 0.0), "o ângulo pega");
        s.alternar_corte_3d();
        s.enquadrar_tudo();
        let parado = s.arco_do_corte().expect("há arco parado");
        let longe = [1.0e4, 1.0e4, 0.0];
        let arrasto = ArrastoArcoCorte {
            corte: *s.corte_ajustavel(),
            centro: longe,
            g0: 0.0,
            ultimo: 0.0,
            acumulado: 0.0,
            aplicado: 0.0,
        };
        s.arrasto_do_corte = Some(Box::new(ArrastoDoCorte::Arco(arrasto)));
        let em_arrasto = s.arco_do_corte().expect("há arco no arrasto");
        assert_ne!(
            em_arrasto.pontos, parado.pontos,
            "o arco em arrasto gira em volta de `longe`, não da base da seta"
        );
    }
}
