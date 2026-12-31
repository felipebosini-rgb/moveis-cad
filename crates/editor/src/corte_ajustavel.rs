//! O corte 3D ajustável da vista 3D: a direção (Deitado, DeFrente, DeLado ou Inclinado), a cota ao longo do eixo, o lado
//! que fica e o ângulo do Inclinado. É só conta, em mm e graus, com `V3` e Z para cima: não conhece a `Sessao` nem a
//! câmera. A sessão guarda um `CorteAjustavel` e tira dele o `PlanoDeCorte` (ver `sessao/corte_3d.rs`).
//!
//! A cota é absoluta ao longo do eixo `e`: `cota = e · ponto`. O plano tem ponto `cota · e` e normal `-e`, então fica o
//! que está do lado de baixo do eixo, como o corte horizontal de sempre. Invertido, a normal é `+e`.

use vista3d::PlanoDeCorte;
use vista3d::matematica::{Caixa3, V3, dot};

use crate::sessao::ALTURA_CORTE_3D_PADRAO;

/// Folga (mm) da faixa das cotas em volta dos cantos da caixa.
pub const FOLGA_DA_FAIXA_MM: f64 = 50.0;
/// Inclinação (graus) do Inclinado quando ele é escolhido pela primeira vez.
pub const INCLINACAO_INICIAL: f64 = 45.0;

/// Direção do corte. `Deitado` é o horizontal de sempre.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DirecaoDoCorte {
    #[default]
    Deitado,
    DeFrente,
    DeLado,
    Inclinado,
}

impl DirecaoDoCorte {
    /// A posição desta direção nas cotas guardadas.
    fn indice(self) -> usize {
        match self {
            DirecaoDoCorte::Deitado => 0,
            DirecaoDoCorte::DeFrente => 1,
            DirecaoDoCorte::DeLado => 2,
            DirecaoDoCorte::Inclinado => 3,
        }
    }
}

/// O corte ajustável: ligado ou não, a direção, o ângulo do Inclinado, o lado e a cota de cada direção.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CorteAjustavel {
    ligado: bool,
    direcao: DirecaoDoCorte,
    /// Inclinação (graus, de 0 a 90) do Inclinado: o ângulo entre o eixo e a vertical.
    inclinacao: f64,
    /// Giro (graus, de 0 a 360) do Inclinado em volta da vertical.
    giro: f64,
    /// O Inclinado já foi escolhido: da próxima vez, volta com o ângulo que tinha.
    inclinado_usado: bool,
    invertido: bool,
    /// A cota (mm, absoluta ao longo do eixo) de cada direção; `None` até ela ser escolhida.
    cotas: [Option<f64>; 4],
    /// O ponto (mm, cena) em volta do qual o Inclinado gira. Guardado no primeiro giro e usado nos seguintes, até a
    /// posição ou a direção mudarem; arrastando a seta, ele anda junto com a cota. Recalcular a âncora a cada giro empurraria o plano para o centro da cena.
    ancora_do_giro: Option<V3>,
}

impl Default for CorteAjustavel {
    fn default() -> Self {
        CorteAjustavel {
            ligado: false,
            direcao: DirecaoDoCorte::Deitado,
            inclinacao: INCLINACAO_INICIAL,
            giro: 0.0,
            inclinado_usado: false,
            invertido: false,
            cotas: [None; 4],
            ancora_do_giro: None,
        }
    }
}

/// O eixo unitário de uma direção (a seta do corte). As direções retas são constantes exatas; só o Inclinado usa
/// seno e cosseno.
fn eixo_da_direcao(direcao: DirecaoDoCorte, inclinacao: f64, giro: f64) -> V3 {
    match direcao {
        DirecaoDoCorte::Deitado => [0.0, 0.0, 1.0],
        DirecaoDoCorte::DeFrente => [0.0, -1.0, 0.0],
        DirecaoDoCorte::DeLado => [1.0, 0.0, 0.0],
        DirecaoDoCorte::Inclinado => {
            let (i, g) = (inclinacao.to_radians(), giro.to_radians());
            let (seno_i, hx, hy) = (i.sin(), g.sin(), -g.cos());
            [
                sem_resto(seno_i * hx),
                sem_resto(seno_i * hy),
                sem_resto(i.cos()),
            ]
        }
    }
}

/// O giro em [0, 360): o negativo minúsculo que arredonda para 360 vira zero.
pub(crate) fn normalizar_giro(giro: f64) -> f64 {
    let r = giro.rem_euclid(360.0);
    if r == 360.0 { 0.0 } else { r }
}

/// Zera o ruído de ponto flutuante: componente com módulo menor que 1e-12 vira 0.
fn sem_resto(valor: f64) -> f64 {
    if valor.abs() < 1e-12 { 0.0 } else { valor }
}

/// A cota de uma direção sem caixa para medir: 1500 no Deitado, 0 nas outras.
fn cota_sem_caixa(direcao: DirecaoDoCorte) -> f64 {
    match direcao {
        DirecaoDoCorte::Deitado => ALTURA_CORTE_3D_PADRAO,
        _ => 0.0,
    }
}

/// A cota que a direção ganha na primeira vez. No Deitado, 1500 se a caixa passa por 1500, senão o meio dela. Nas
/// outras, o eixo passa pelo centro da caixa. Caixa vazia: a de `cota_sem_caixa`.
fn cota_inicial(direcao: DirecaoDoCorte, eixo: V3, caixa: &Caixa3) -> f64 {
    if caixa.e_vazia() {
        return cota_sem_caixa(direcao);
    }
    match direcao {
        DirecaoDoCorte::Deitado => {
            let (baixo, cima) = (caixa.min[2], caixa.max[2]);
            if baixo < ALTURA_CORTE_3D_PADRAO && ALTURA_CORTE_3D_PADRAO < cima {
                ALTURA_CORTE_3D_PADRAO
            } else {
                (baixo + cima) * 0.5
            }
        }
        _ => dot(eixo, caixa.centro()),
    }
}

impl CorteAjustavel {
    pub fn ligado(&self) -> bool {
        self.ligado
    }

    pub fn direcao(&self) -> DirecaoDoCorte {
        self.direcao
    }

    pub fn invertido(&self) -> bool {
        self.invertido
    }

    pub fn inclinacao(&self) -> f64 {
        self.inclinacao
    }

    pub fn giro(&self) -> f64 {
        self.giro
    }

    /// O eixo unitário da direção atual (a seta do corte).
    pub fn eixo(&self) -> V3 {
        eixo_da_direcao(self.direcao, self.inclinacao, self.giro)
    }

    /// A cota (mm, absoluta ao longo do eixo) da direção atual.
    pub fn cota(&self) -> f64 {
        self.cotas[self.direcao.indice()].unwrap_or_else(|| cota_sem_caixa(self.direcao))
    }

    /// A cota da direção atual com a caixa dada: a guardada ou, se ainda não há, a que valerá ao ligar (ver
    /// `cota_inicial`). É a que o painel mostra antes de ligar.
    pub fn cota_na(&self, caixa: &Caixa3) -> f64 {
        self.cotas[self.direcao.indice()]
            .unwrap_or_else(|| cota_inicial(self.direcao, self.eixo(), caixa))
    }

    /// A cota do Deitado (a altura do corte horizontal), 1500 enquanto não foi escolhida.
    pub fn altura(&self) -> f64 {
        self.cotas[DirecaoDoCorte::Deitado.indice()].unwrap_or(ALTURA_CORTE_3D_PADRAO)
    }

    /// O plano de corte da direção atual; `None` com o corte desligado.
    pub fn plano(&self) -> Option<PlanoDeCorte> {
        if !self.ligado {
            return None;
        }
        let e = self.eixo();
        let c = self.cota();
        let ponto = [e[0] * c, e[1] * c, e[2] * c];
        let normal = if self.invertido {
            e
        } else {
            [-e[0], -e[1], -e[2]]
        };
        PlanoDeCorte::novo(normal, ponto)
    }

    /// Liga o corte. Se a direção atual não tem cota, põe a inicial da caixa.
    pub fn ligar(&mut self, caixa: &Caixa3) {
        self.ligado = true;
        self.garantir_cota(caixa);
    }

    pub fn desligar(&mut self) {
        self.ligado = false;
    }

    /// Troca o lado que fica. A cota e o eixo não mudam.
    pub fn alternar_lado(&mut self) {
        self.invertido = !self.invertido;
    }

    /// Troca a direção. Não liga nem desliga o corte e não mexe no lado. Na primeira vez que o Inclinado é escolhido,
    /// a inclinação é 45 e o giro é 90 se vinha do DeLado, senão 0; depois, ele volta com o ângulo que tinha.
    pub fn escolher_direcao(&mut self, direcao: DirecaoDoCorte, caixa: &Caixa3) {
        if direcao == self.direcao {
            return;
        }
        self.ancora_do_giro = None;
        if direcao == DirecaoDoCorte::Inclinado && !self.inclinado_usado {
            self.inclinacao = INCLINACAO_INICIAL;
            self.giro = if self.direcao == DirecaoDoCorte::DeLado {
                90.0
            } else {
                0.0
            };
            self.inclinado_usado = true;
        }
        self.direcao = direcao;
        self.garantir_cota(caixa);
    }

    /// Põe a cota inicial na direção atual se ela ainda não tem uma. Com a caixa vazia não grava nada: a cota fica
    /// sem valor (`cota()` devolve a reserva) até a cena ganhar uma caixa de verdade.
    pub(crate) fn garantir_cota(&mut self, caixa: &Caixa3) {
        let i = self.direcao.indice();
        if !caixa.e_vazia() && self.cotas[i].is_none() {
            self.cotas[i] = Some(cota_inicial(self.direcao, self.eixo(), caixa));
        }
    }

    /// Troca a cota da direção atual (mm, absoluta). Recusa valor que não é número finito.
    pub fn definir_cota(&mut self, cota: f64) -> bool {
        if !cota.is_finite() {
            return false;
        }
        self.cotas[self.direcao.indice()] = Some(cota);
        self.ancora_do_giro = None;
        true
    }

    /// Troca a cota do Deitado (mm), mesmo com outra direção ativa. Recusa valor que não é número finito.
    pub fn definir_altura(&mut self, mm: f64) -> bool {
        if !mm.is_finite() {
            return false;
        }
        self.cotas[DirecaoDoCorte::Deitado.indice()] = Some(mm);
        true
    }

    /// Põe o ângulo do Inclinado. Só vale com o Inclinado ativo: senão devolve `false` sem mudar nada. A inclinação
    /// fica entre 0 e 90; o giro, entre 0 e 360. Recusa valor que não é finito.
    ///
    /// Com `ancora` `Some(a)`, o plano gira em volta de `a`: a cota nova é `e_novo · a`. A âncora do primeiro giro fica
    /// guardada e os giros seguintes usam a guardada, não a recebida: recalcular a âncora a cada giro empurraria o plano
    /// para o centro da cena. Com `ancora` `None` (caixa vazia: não há ponto para girar em volta), só o ângulo muda: a
    /// cota e a âncora não são gravadas. Se já há âncora guardada, o plano gira em volta dela, como sempre.
    pub fn definir_angulo(&mut self, inclinacao: f64, giro: f64, ancora: Option<V3>) -> bool {
        if self.direcao != DirecaoDoCorte::Inclinado
            || !inclinacao.is_finite()
            || !giro.is_finite()
            || ancora.is_some_and(|a| !a.iter().all(|v| v.is_finite()))
        {
            return false;
        }
        self.inclinacao = inclinacao.clamp(0.0, 90.0);
        self.giro = normalizar_giro(giro);
        let ancora = match (self.ancora_do_giro, ancora) {
            (Some(guardada), _) => Some(guardada),
            (None, Some(nova)) => {
                self.ancora_do_giro = Some(nova);
                Some(nova)
            }
            (None, None) => None,
        };
        if let Some(a) = ancora {
            self.cotas[DirecaoDoCorte::Inclinado.indice()] = Some(dot(self.eixo(), a));
        }
        true
    }

    /// A âncora do giro guardada (mm), se há: o ponto em volta do qual o Inclinado gira.
    pub fn ancora_do_giro(&self) -> Option<V3> {
        self.ancora_do_giro
    }

    /// Gira em pé: De frente ou De lado passam a Inclinado, com inclinação 90, o giro `giro` (graus) e a âncora
    /// `ancora` (mm). A cota da direção de origem fica como estava. `false` se a direção já é o Inclinado ou se o valor
    /// não é finito.
    pub fn girar_em_pe(&mut self, giro: f64, ancora: V3) -> bool {
        if self.direcao == DirecaoDoCorte::Inclinado
            || !giro.is_finite()
            || !ancora.iter().all(|v| v.is_finite())
        {
            return false;
        }
        self.direcao = DirecaoDoCorte::Inclinado;
        self.inclinado_usado = true;
        self.inclinacao = 90.0;
        self.giro = normalizar_giro(giro);
        self.ancora_do_giro = Some(ancora);
        self.cotas[DirecaoDoCorte::Inclinado.indice()] = Some(dot(self.eixo(), ancora));
        true
    }

    /// Solta a âncora do giro: o próximo giro guarda outra. A sessão faz isso quando a cena é remontada.
    pub(crate) fn soltar_ancora_do_giro(&mut self) {
        self.ancora_do_giro = None;
    }

    /// Guarda a âncora do giro de novo, depois de uma troca de cota que a apagou (a seta arrastada). Só grava se ela for
    /// finita e a direção for o Inclinado; senão não muda nada.
    pub(crate) fn guardar_ancora_do_giro(&mut self, a: V3) {
        if self.direcao == DirecaoDoCorte::Inclinado && a.iter().all(|v| v.is_finite()) {
            self.ancora_do_giro = Some(a);
        }
    }

    /// O menor `e · canto` dos oito cantos da caixa: onde a posição 0 encosta. No Deitado é 0; caixa vazia, 0.
    pub fn inicio(&self, caixa: &Caixa3) -> f64 {
        if self.direcao == DirecaoDoCorte::Deitado || caixa.e_vazia() {
            return 0.0;
        }
        let e = self.eixo();
        caixa
            .cantos()
            .iter()
            .map(|c| dot(e, *c))
            .fold(f64::INFINITY, f64::min)
    }

    /// A posição do corte (mm), contada a partir de `inicio` no sentido da seta. Pode passar da caixa.
    pub fn posicao(&self, caixa: &Caixa3) -> f64 {
        self.cota_na(caixa) - self.inicio(caixa)
    }

    /// Põe o corte na posição `mm` (contada no sentido da seta). Não limita à faixa. Recusa valor que não é finito.
    pub fn definir_posicao(&mut self, mm: f64, caixa: &Caixa3) -> bool {
        if !mm.is_finite() {
            return false;
        }
        let cota = mm + self.inicio(caixa);
        self.cotas[self.direcao.indice()] = Some(cota);
        self.ancora_do_giro = None;
        true
    }

    /// A faixa de cotas em que o corte pode ficar: do menor ao maior `e · canto`, com a folga de 50 mm dos dois lados,
    /// e estendida para incluir a cota atual. `None` com a caixa vazia.
    pub fn faixa_de_cotas(&self, caixa: &Caixa3) -> Option<(f64, f64)> {
        if caixa.e_vazia() {
            return None;
        }
        let e = self.eixo();
        let (menor, maior) = caixa
            .cantos()
            .iter()
            .map(|c| dot(e, *c))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v), hi.max(v))
            });
        let cota = self.cota_na(caixa);
        Some((
            (menor - FOLGA_DA_FAIXA_MM).min(cota),
            (maior + FOLGA_DA_FAIXA_MM).max(cota),
        ))
    }

    /// A faixa de posições: a de cotas menos `inicio`, para ser lida como a posição do corte.
    pub fn faixa_de_posicoes(&self, caixa: &Caixa3) -> Option<(f64, f64)> {
        let inicio = self.inicio(caixa);
        self.faixa_de_cotas(caixa)
            .map(|(lo, hi)| (lo - inicio, hi - inicio))
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::f64::consts::FRAC_1_SQRT_2;

    /// A caixa de exemplo: 4000 × 3000 × 2700 mm, com um canto em (0, 0, 0).
    fn caixa() -> Caixa3 {
        Caixa3 {
            min: [0.0, 0.0, 0.0],
            max: [4000.0, 3000.0, 2700.0],
        }
    }

    fn ligado(direcao: DirecaoDoCorte) -> CorteAjustavel {
        let mut c = CorteAjustavel::default();
        c.escolher_direcao(direcao, &caixa());
        c.ligar(&caixa());
        c
    }

    #[test]
    fn normais_de_cada_direcao_e_dos_lados_opostos() {
        let normal = |c: &CorteAjustavel| c.plano().expect("ligado").normal();
        let deitado = ligado(DirecaoDoCorte::Deitado);
        assert_eq!(normal(&deitado), [0.0, 0.0, -1.0]);
        let frente = ligado(DirecaoDoCorte::DeFrente);
        assert_eq!(normal(&frente), [0.0, 1.0, 0.0]);
        let lado = ligado(DirecaoDoCorte::DeLado);
        assert_eq!(normal(&lado), [-1.0, 0.0, 0.0]);
        let mut invertido = lado;
        invertido.alternar_lado();
        assert_eq!(normal(&invertido), [1.0, 0.0, 0.0]);
        let mut deitado_invertido = deitado;
        deitado_invertido.alternar_lado();
        assert_eq!(normal(&deitado_invertido), [0.0, 0.0, 1.0]);
    }

    #[test]
    fn primeira_cota_de_cada_direcao() {
        assert_eq!(ligado(DirecaoDoCorte::Deitado).cota(), 1500.0);
        let frente = ligado(DirecaoDoCorte::DeFrente);
        assert_eq!(frente.cota(), -1500.0);
        assert_eq!(frente.posicao(&caixa()), 1500.0);
        let lado = ligado(DirecaoDoCorte::DeLado);
        assert_eq!(lado.cota(), 2000.0);
        assert_eq!(lado.posicao(&caixa()), 2000.0);
    }

    #[test]
    fn caixa_baixa_leva_o_meio_no_deitado() {
        let baixa = Caixa3 {
            min: [0.0, 0.0, 0.0],
            max: [4000.0, 3000.0, 900.0],
        };
        let mut c = CorteAjustavel::default();
        c.ligar(&baixa);
        assert_eq!(c.cota(), 450.0);
    }

    #[test]
    fn caixa_vazia_nao_quebra() {
        let vazia = Caixa3::VAZIA;
        let mut c = CorteAjustavel::default();
        c.ligar(&vazia);
        assert_eq!(c.cota(), 1500.0);
        assert_eq!(c.faixa_de_posicoes(&vazia), None);
        assert_eq!(c.inicio(&vazia), 0.0);
        assert_eq!(c.posicao(&vazia), 1500.0);
        let mut frente = CorteAjustavel::default();
        frente.escolher_direcao(DirecaoDoCorte::DeFrente, &vazia);
        assert_eq!(frente.cota(), 0.0);
    }

    #[test]
    fn altura_1500_da_o_mesmo_plano_do_horizontal() {
        let mut c = ligado(DirecaoDoCorte::Deitado);
        assert!(c.definir_altura(1500.0));
        assert_eq!(c.plano(), Some(PlanoDeCorte::horizontal(1500.0)));
    }

    #[test]
    fn eixos_do_inclinado() {
        let mut c = ligado(DirecaoDoCorte::Deitado);
        c.escolher_direcao(DirecaoDoCorte::Inclinado, &caixa());
        assert!(c.definir_angulo(45.0, 0.0, Some([0.0; 3])));
        let perto = |a: V3, b: V3| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6);
        assert!(perto(c.eixo(), [0.0, -FRAC_1_SQRT_2, FRAC_1_SQRT_2]));
        assert!(c.definir_angulo(45.0, 90.0, Some([0.0; 3])));
        assert!(perto(c.eixo(), [FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2]));
        assert!(c.definir_angulo(45.0, 360.0, Some([0.0; 3])));
        assert_eq!(c.giro(), 0.0);
        assert!(c.definir_angulo(45.0, -90.0, Some([0.0; 3])));
        assert_eq!(c.giro(), 270.0);
        assert!(c.definir_angulo(120.0, 0.0, Some([0.0; 3])));
        assert_eq!(c.inclinacao(), 90.0);
        assert!(c.definir_angulo(-5.0, 0.0, Some([0.0; 3])));
        assert_eq!(c.inclinacao(), 0.0);
    }

    #[test]
    fn angulo_nao_finito_e_recusado_sem_mudar_nada() {
        let mut c = ligado(DirecaoDoCorte::Deitado);
        c.escolher_direcao(DirecaoDoCorte::Inclinado, &caixa());
        assert!(c.definir_angulo(30.0, 20.0, Some([0.0; 3])));
        let antes = c;
        assert!(!c.definir_angulo(f64::NAN, 0.0, Some([0.0; 3])));
        assert!(!c.definir_angulo(30.0, f64::NAN, Some([0.0; 3])));
        assert!(!c.definir_angulo(30.0, 0.0, Some([f64::NAN, 0.0, 0.0])));
        assert_eq!(c, antes);
    }

    #[test]
    fn angulo_so_vale_com_o_inclinado_ativo() {
        let mut c = ligado(DirecaoDoCorte::DeLado);
        let antes = c;
        assert!(!c.definir_angulo(30.0, 20.0, Some([0.0; 3])));
        assert_eq!(c, antes);
    }

    #[test]
    fn mesma_normal_com_eixos_diferentes() {
        let mut a = ligado(DirecaoDoCorte::Deitado);
        a.escolher_direcao(DirecaoDoCorte::Inclinado, &caixa());
        assert!(a.definir_angulo(90.0, 0.0, Some([0.0; 3])));
        a.alternar_lado();
        let mut b = a;
        assert!(b.definir_angulo(90.0, 180.0, Some([0.0; 3])));
        b.alternar_lado();
        let (na, nb) = (a.plano().unwrap().normal(), b.plano().unwrap().normal());
        assert!(na.iter().zip(nb).all(|(x, y)| (x - y).abs() < 1e-9));
        assert_ne!(a.eixo(), b.eixo());
    }

    #[test]
    fn inclinado_volta_com_o_mesmo_angulo_e_a_mesma_cota() {
        let mut c = ligado(DirecaoDoCorte::Deitado);
        c.escolher_direcao(DirecaoDoCorte::Inclinado, &caixa());
        assert!(c.definir_angulo(30.0, 200.0, Some([1000.0, 500.0, 800.0])));
        let cota = c.cota();
        c.escolher_direcao(DirecaoDoCorte::Deitado, &caixa());
        c.escolher_direcao(DirecaoDoCorte::Inclinado, &caixa());
        assert_eq!(c.inclinacao(), 30.0);
        assert_eq!(c.giro(), 200.0);
        assert_eq!(c.cota(), cota);
    }

    #[test]
    fn primeira_vez_do_inclinado_vem_do_lado_certo() {
        let mut de_lado = ligado(DirecaoDoCorte::DeLado);
        de_lado.escolher_direcao(DirecaoDoCorte::Inclinado, &caixa());
        assert_eq!(de_lado.inclinacao(), INCLINACAO_INICIAL);
        assert_eq!(de_lado.giro(), 90.0);
        let mut de_frente = ligado(DirecaoDoCorte::DeFrente);
        de_frente.escolher_direcao(DirecaoDoCorte::Inclinado, &caixa());
        assert_eq!(de_frente.giro(), 0.0);
    }

    #[test]
    fn inverter_mantem_cota_posicao_e_eixo() {
        let mut c = ligado(DirecaoDoCorte::DeLado);
        let (cota, posicao, eixo) = (c.cota(), c.posicao(&caixa()), c.eixo());
        c.alternar_lado();
        assert!(c.invertido());
        assert_eq!(c.cota(), cota);
        assert_eq!(c.posicao(&caixa()), posicao);
        assert_eq!(c.eixo(), eixo);
    }

    #[test]
    fn girar_em_volta_da_ancora_deixa_a_ancora_no_plano() {
        let mut c = ligado(DirecaoDoCorte::Deitado);
        c.escolher_direcao(DirecaoDoCorte::Inclinado, &caixa());
        let ancora = [1200.0, 800.0, 900.0];
        assert!(c.definir_angulo(60.0, 30.0, Some(ancora)));
        let plano = c.plano().unwrap();
        assert!(plano.distancia(ancora).abs() < 1e-6);
    }

    #[test]
    fn posicao_zero_de_frente_encosta_no_fundo_da_caixa() {
        let mut c = ligado(DirecaoDoCorte::DeFrente);
        assert!(c.definir_posicao(0.0, &caixa()));
        assert_eq!(c.plano().unwrap().ponto(), [0.0, 3000.0, 0.0]);
        // A posição cresce no sentido da seta, que aponta para y menor.
        assert!(c.definir_posicao(1000.0, &caixa()));
        assert_eq!(c.plano().unwrap().ponto(), [0.0, 2000.0, 0.0]);
    }

    #[test]
    fn faixa_de_lado_e_estendida_pela_posicao_digitada() {
        let mut c = ligado(DirecaoDoCorte::DeLado);
        assert_eq!(c.faixa_de_posicoes(&caixa()), Some((-50.0, 4050.0)));
        assert!(c.definir_posicao(9000.0, &caixa()));
        assert_eq!(c.faixa_de_posicoes(&caixa()), Some((-50.0, 9000.0)));
    }

    #[test]
    fn escolher_a_mesma_direcao_nao_muda_nada() {
        let mut c = ligado(DirecaoDoCorte::DeFrente);
        let antes = c;
        c.escolher_direcao(DirecaoDoCorte::DeFrente, &caixa());
        assert_eq!(c, antes);
    }

    #[test]
    fn altura_com_outra_direcao_nao_move_o_plano() {
        let mut c = ligado(DirecaoDoCorte::DeFrente);
        let plano = c.plano();
        assert!(c.definir_altura(700.0));
        assert_eq!(c.plano(), plano);
        assert_eq!(c.altura(), 700.0);
    }

    #[test]
    fn recusa_valor_que_nao_e_numero_sem_mudar_nada() {
        let mut c = ligado(DirecaoDoCorte::DeLado);
        let antes = c;
        assert!(!c.definir_cota(f64::INFINITY));
        assert!(!c.definir_posicao(f64::NAN, &caixa()));
        assert!(!c.definir_altura(f64::NAN));
        assert_eq!(c, antes);
    }

    #[test]
    fn desligado_guarda_a_escolha_e_nao_da_plano() {
        let mut c = CorteAjustavel::default();
        c.escolher_direcao(DirecaoDoCorte::DeLado, &caixa());
        assert!(!c.ligado());
        assert!(c.plano().is_none());
        assert_eq!(c.direcao(), DirecaoDoCorte::DeLado);
    }

    #[test]
    fn girar_com_a_ancora_guardada_volta_ao_plano_inicial() {
        // Caixa de 4000 x 3000 x 2700; o Inclinado a 90 graus, na posição 500, girado em volta do centro da caixa.
        let centro = [2000.0, 1500.0, 1350.0];
        let mut c = CorteAjustavel::default();
        c.escolher_direcao(DirecaoDoCorte::Inclinado, &caixa());
        c.ligar(&caixa());
        assert!(c.definir_posicao(500.0, &caixa()));
        assert!(c.definir_angulo(90.0, 0.0, Some(centro)));
        let ancora = c
            .ancora_do_giro
            .expect("a âncora do primeiro giro fica guardada");
        let no_plano =
            |c: &CorteAjustavel| c.plano().expect("ligado").distancia(ancora).abs() < 1e-6;
        let cota0 = c.cota();
        // Um giro de +45 e a volta a 0: a cota volta à inicial, e a âncora passada agora é ignorada.
        assert!(c.definir_angulo(90.0, 45.0, Some([9.0, 9.0, 9.0])));
        assert!(no_plano(&c));
        assert!(c.definir_angulo(90.0, 0.0, Some([9.0, 9.0, 9.0])));
        assert!((c.cota() - cota0).abs() < 1e-6, "{} != {cota0}", c.cota());
        // Um giro de -45 (que vira 315) e a volta a 0.
        assert!(c.definir_angulo(90.0, -45.0, Some([9.0, 9.0, 9.0])));
        assert!(no_plano(&c));
        assert!(c.definir_angulo(90.0, 0.0, Some([9.0, 9.0, 9.0])));
        assert!((c.cota() - cota0).abs() < 1e-6);
        // Oito giros de 45 graus dão uma volta inteira.
        for k in 1..=8 {
            assert!(c.definir_angulo(90.0, 45.0 * k as f64, Some([9.0, 9.0, 9.0])));
            assert!(no_plano(&c), "giro {k} saiu do plano da âncora");
        }
        assert!((c.cota() - cota0).abs() < 1e-6);
    }

    #[test]
    fn a_ancora_do_giro_e_nova_depois_de_definir_posicao_e_de_trocar_a_direcao() {
        let mut c = CorteAjustavel::default();
        c.escolher_direcao(DirecaoDoCorte::Inclinado, &caixa());
        c.ligar(&caixa());
        assert!(c.definir_angulo(90.0, 0.0, Some([1.0, 2.0, 3.0])));
        assert_eq!(c.ancora_do_giro, Some([1.0, 2.0, 3.0]));
        assert!(c.definir_angulo(90.0, 10.0, Some([9.0, 9.0, 9.0])));
        assert_eq!(c.ancora_do_giro, Some([1.0, 2.0, 3.0]));
        assert!(c.definir_posicao(500.0, &caixa()));
        assert_eq!(c.ancora_do_giro, None);
        assert!(c.definir_angulo(90.0, 0.0, Some([4.0, 5.0, 6.0])));
        assert_eq!(c.ancora_do_giro, Some([4.0, 5.0, 6.0]));
        c.escolher_direcao(DirecaoDoCorte::DeLado, &caixa());
        assert_eq!(c.ancora_do_giro, None);
    }

    #[test]
    fn cota_na_e_a_mesma_antes_e_depois_de_ligar() {
        // Cena de 900 mm de altura: o Deitado começa no meio da caixa, 450.
        let baixa = Caixa3 {
            min: [0.0, 0.0, 0.0],
            max: [4000.0, 3000.0, 900.0],
        };
        let mut c = CorteAjustavel::default();
        assert_eq!(c.cota_na(&baixa), 450.0);
        let antes = (c.posicao(&baixa), c.faixa_de_posicoes(&baixa));
        assert_eq!(antes.0, 450.0);
        c.ligar(&baixa);
        assert_eq!((c.posicao(&baixa), c.faixa_de_posicoes(&baixa)), antes);
    }

    #[test]
    fn caixa_vazia_nao_grava_a_cota_e_a_caixa_depois_grava() {
        let mut c = CorteAjustavel::default();
        c.escolher_direcao(DirecaoDoCorte::DeFrente, &Caixa3::VAZIA);
        c.garantir_cota(&Caixa3::VAZIA);
        assert_eq!(c.cotas[1], None);
        assert_eq!(c.cota(), 0.0);
        c.garantir_cota(&caixa());
        assert_eq!(c.cotas[1], Some(-1500.0));
    }

    #[test]
    fn inicio_e_faixa_fora_da_origem_no_inclinado() {
        // Caixa fora da origem: min (1000, 2000, 100), max (5000, 5000, 2800). Os oito cantos, à mão.
        let caixa = Caixa3 {
            min: [1000.0, 2000.0, 100.0],
            max: [5000.0, 5000.0, 2800.0],
        };
        let cantos = [
            [1000.0, 2000.0, 100.0],
            [5000.0, 2000.0, 100.0],
            [5000.0, 5000.0, 100.0],
            [1000.0, 5000.0, 100.0],
            [1000.0, 2000.0, 2800.0],
            [5000.0, 2000.0, 2800.0],
            [5000.0, 5000.0, 2800.0],
            [1000.0, 5000.0, 2800.0],
        ];
        let centro = [3000.0, 3500.0, 1450.0];
        let (i, g) = (30.0_f64.to_radians(), 200.0_f64.to_radians());
        let e = [i.sin() * g.sin(), i.sin() * -g.cos(), i.cos()];
        let produto = |p: [f64; 3]| e[0] * p[0] + e[1] * p[1] + e[2] * p[2];
        let menor = cantos
            .iter()
            .map(|p| produto(*p))
            .fold(f64::INFINITY, f64::min);
        let maior = cantos
            .iter()
            .map(|p| produto(*p))
            .fold(f64::NEG_INFINITY, f64::max);

        let mut c = CorteAjustavel::default();
        c.escolher_direcao(DirecaoDoCorte::Inclinado, &caixa);
        // A âncora é o centro da caixa: a cota fica dentro da faixa.
        assert!(c.definir_angulo(30.0, 200.0, Some(centro)));
        assert!((c.inicio(&caixa) - menor).abs() < 1e-6);
        let (lo, hi) = c.faixa_de_posicoes(&caixa).expect("caixa com ponto");
        assert!((lo - -50.0).abs() < 1e-6, "{lo}");
        assert!((hi - (maior - menor + 50.0)).abs() < 1e-6, "{hi}");
        assert!((c.posicao(&caixa) - (produto(centro) - menor)).abs() < 1e-6);
    }

    #[test]
    fn sem_ancora_so_o_angulo_muda_e_a_cota_nao_e_gravada() {
        let mut c = CorteAjustavel::default();
        c.escolher_direcao(DirecaoDoCorte::Inclinado, &caixa());
        c.ligar(&caixa());
        let cota_antes = c.cotas[3];
        assert!(c.definir_angulo(30.0, 200.0, None));
        assert_eq!(c.inclinacao(), 30.0);
        assert_eq!(c.giro(), 200.0);
        assert_eq!(c.cotas[3], cota_antes);
        assert_eq!(c.ancora_do_giro, None);
        // Com a âncora guardada, o plano gira em volta dela mesmo sem âncora nova.
        assert!(c.definir_angulo(30.0, 0.0, Some([1.0, 2.0, 3.0])));
        assert!(c.definir_angulo(30.0, 90.0, None));
        assert_eq!(c.ancora_do_giro, Some([1.0, 2.0, 3.0]));
        let plano = c.plano().expect("ligado");
        assert!(plano.distancia([1.0, 2.0, 3.0]).abs() < 1e-6);
    }

    #[test]
    fn desligar_e_ligar_mantem_a_cota() {
        let mut c = ligado(DirecaoDoCorte::DeLado);
        assert!(c.definir_posicao(500.0, &caixa()));
        let cota = c.cota();
        c.desligar();
        c.ligar(&caixa());
        assert_eq!(c.cota(), cota);
    }
}
