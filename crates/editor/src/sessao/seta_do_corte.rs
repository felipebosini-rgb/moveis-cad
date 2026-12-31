//! A seta do corte 3D: a alça que o ponteiro pega na vista 3D para deslocar o plano de corte ao longo do eixo `e`.
//!
//! A seta sai do ponto `A` do plano: a âncora do giro, se ela cai na tela; senão o mais perto do centro da cena, ou
//! onde o raio do centro da vista fura o plano quando esse também sai da tela. O arco de girar usa o mesmo `A`. Ela tem `90` px lógicos para cada lado, na profundidade de `A`, e pega-se a até `10` px
//! dela. O arrasto leva a cota ao ponto do eixo que passa por `A` mais perto do raio do ponteiro ([`t_no_eixo`]): a
//! cota segue o ponteiro com exatidão, em perspectiva e na vista paralela. Esta parte não desenha a seta (o desenho
//! grosso e o cursor vêm depois, na tela).

use vista3d::matematica::{Caixa3, V3, comprimento, dot, escalar, normalizar, somar, subtrair};
use vista3d::{CameraVista, ModoVista, PlanoDeCorte, Projecao};

use super::arco_do_corte::na_tela;
use super::{Ferramenta, Sessao};
use crate::corte_ajustavel::CorteAjustavel;

/// Situação da seta do corte na vista: se ela pega, e por que não pega.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SituacaoDaSeta {
    /// Pega, e o ponteiro leva o corte.
    Livre,
    /// O eixo aponta para o olho (ou a seta ficou curta na tela): não pega; gire a vista.
    EixoParaOOlho,
    /// Outra ferramenta está ativa (fita, desenho, inserir): não pega.
    OutraFerramenta,
}

/// A seta do corte na tela, em pixels físicos.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SetaDoCorte {
    /// O ponto `A` do plano, na tela.
    pub base: (f64, f64),
    /// A ponta no sentido `+e` (`A + e·L`), na tela.
    pub ponta_mais: (f64, f64),
    /// A ponta no sentido `−e` (`A − e·L`), na tela.
    pub ponta_menos: (f64, f64),
    /// Se a seta pega, e por que não pega.
    pub situacao: SituacaoDaSeta,
}

/// O arrasto da seta em curso: o ponto `A` e o eixo do começo, a cota do começo, o `t` do começo e a faixa de
/// cotas congelada no começo.
#[derive(Clone, Copy, Debug)]
pub struct ArrastoAlcaCorte {
    /// O corte inteiro do começo: o Esc o restaura (ângulo, giro, âncora e cotas de todas as direções).
    corte: CorteAjustavel,
    /// O ponto `A` do começo (mm). Fica fixo no arrasto; a seta o acompanha pela cota.
    ponto: V3,
    /// O eixo `e` do começo (unitário).
    e: V3,
    /// A cota do começo (mm).
    cota_inicial: f64,
    /// O `t` do começo: onde, ao longo de `e` a partir de `A`, ficava o ponto mais perto do raio do ponteiro.
    t_inicial: f64,
    /// A faixa de cotas do começo: a cota nova fica presa nela.
    faixa: (f64, f64),
}

/// O arrasto em curso no corte: o da seta ou o do arco de girar. Um campo só na `Sessao` (ver `tamanho_da_sessao`):
/// os dois nunca convivem.
#[derive(Clone, Copy, Debug)]
pub(super) enum ArrastoDoCorte {
    Seta(ArrastoAlcaCorte),
    Arco(super::arco_do_corte::ArrastoArcoCorte),
}

/// Comprimento (px lógicos) de cada lado da seta, na profundidade de `A`.
const COMPRIMENTO_DA_SETA_PX: f64 = 90.0;
/// Distância (px lógicos) até a seta em que o ponteiro a pega.
const TOLERANCIA_DA_SETA_PX: f64 = 10.0;
/// Menor metade da seta (px lógicos) para ela pegar: vista quase de cima a deixa curta na tela.
const METADE_MINIMA_PX: f64 = 20.0;
/// Limite de `1 − b²` (b = e·d) abaixo do qual o eixo aponta para o olho: uns 10°.
const LIMITE_DO_EIXO_PARA_O_OLHO: f64 = 0.03;

/// O ponto do plano mais perto do centro da caixa: a base da seta, parada.
pub(super) fn base_da_alca(caixa: &Caixa3, plano: &PlanoDeCorte) -> V3 {
    let centro = caixa.centro();
    let n = plano.normal();
    let d = dot(subtrair(centro, plano.ponto()), n);
    somar(centro, escalar(n, -d))
}

/// Onde, ao longo do eixo `e` que passa por `a`, fica o ponto mais perto do raio (mm a partir de `a`). `d` é o
/// unitário do raio, que sai de `origem`. Com o eixo quase apontando para o olho (`1 − b² < 0,03`), `None`. Em
/// perspectiva, `None` se o ponto fica atrás do olho. `None` também se o resultado não é finito.
fn t_no_eixo(a: V3, e: V3, origem: V3, d: V3, perspectiva: bool) -> Option<f64> {
    let w = subtrair(a, origem);
    let b = dot(e, d);
    let den = 1.0 - b * b;
    if den < LIMITE_DO_EIXO_PARA_O_OLHO {
        return None;
    }
    let t = (b * dot(d, w) - dot(e, w)) / den;
    if perspectiva && dot(d, w) + t * b <= 0.0 {
        return None;
    }
    t.is_finite().then_some(t)
}

/// Se a câmera é em perspectiva (senão, paralela).
pub(super) fn e_perspectiva(cam: &CameraVista) -> bool {
    matches!(cam.projecao, Projecao::Perspectiva { .. })
}

/// A direção unitária do raio do centro da vista.
fn direcao_do_centro(cam: &CameraVista, largura: f64, altura: f64) -> Option<V3> {
    cam.raio_do_pixel(largura / 2.0, altura / 2.0, largura, altura)
        .map(|r| normalizar(r.direcao))
}

/// Onde o raio do centro da vista fura o plano, à frente do olho. `None` se não fura (ou quase paralelo ao plano).
fn furo_do_centro(
    cam: &CameraVista,
    plano: &PlanoDeCorte,
    largura: f64,
    altura: f64,
) -> Option<V3> {
    let raio = cam.raio_do_pixel(largura / 2.0, altura / 2.0, largura, altura)?;
    let f = normalizar(raio.direcao);
    let n = plano.normal();
    let nd = dot(n, f);
    if nd.abs() <= 1e-6 {
        return None;
    }
    let k = dot(n, subtrair(plano.ponto(), raio.origem)) / nd;
    (k.is_finite() && k > 0.0).then(|| somar(raio.origem, escalar(f, k)))
}

/// O `A` com a seta parada: a base, se ela cai na tela; senão, onde o raio do centro da vista fura o plano, desde que
/// o furo caia dentro da caixa da cena com `FOLGA_DO_FURO_MM` de folga em cada eixo. Fora disso, `None`: a ajuda manda
/// usar a barra.
fn ponto_parado(
    cam: &CameraVista,
    caixa: &Caixa3,
    plano: &PlanoDeCorte,
    largura: f64,
    altura: f64,
) -> Option<V3> {
    let base = base_da_alca(caixa, plano);
    let na_tela = cam
        .projetar(base, largura, altura)
        .is_some_and(|(x, y, _)| (0.0..=largura).contains(&x) && (0.0..=altura).contains(&y));
    if na_tela {
        return Some(base);
    }
    furo_do_centro(cam, plano, largura, altura).filter(|p| dentro_da_caixa_com_folga(caixa, *p))
}

/// Se o ponto está dentro da caixa, com `FOLGA_DO_FURO_MM` de folga em cada eixo.
fn dentro_da_caixa_com_folga(caixa: &Caixa3, p: V3) -> bool {
    (0..3)
        .all(|i| p[i] >= caixa.min[i] - FOLGA_DO_FURO_MM && p[i] <= caixa.max[i] + FOLGA_DO_FURO_MM)
}

/// O comprimento L (mm) de cada lado da seta: o que dá `COMPRIMENTO_DA_SETA_PX` na profundidade de `A`. Vale igual
/// em perspectiva e na paralela: o raio do pixel ao lado da base é tomado na profundidade de `A` pela direção do centro.
pub(super) fn comprimento_da_seta(
    cam: &CameraVista,
    ponto: V3,
    base_px: (f64, f64),
    px: f64,
    escala: f64,
    largura: f64,
    altura: f64,
) -> Option<f64> {
    let f = direcao_do_centro(cam, largura, altura)?;
    let ao_lado = cam.raio_do_pixel(base_px.0 + px * escala, base_px.1, largura, altura)?;
    let d = normalizar(ao_lado.direcao);
    let fd = dot(f, d);
    if fd.abs() < 1e-9 {
        return None;
    }
    let s = dot(f, subtrair(ponto, ao_lado.origem)) / fd;
    let no_fundo = somar(ao_lado.origem, escalar(d, s));
    let len = comprimento(subtrair(no_fundo, ponto));
    (len.is_finite() && len > 0.0).then_some(len)
}

/// Distância (px) entre dois pontos da tela.
fn distancia_px(p: (f64, f64), q: (f64, f64)) -> f64 {
    ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt()
}

/// Distância (px) do ponto `p` ao segmento `a`–`b`. Segmento degenerado: a distância até `a`. NaN devolve NaN.
pub(super) fn distancia_ao_segmento(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let v = (b.0 - a.0, b.1 - a.1);
    let w = (p.0 - a.0, p.1 - a.1);
    let quadrado = v.0 * v.0 + v.1 * v.1;
    let t = if quadrado <= 1e-12 {
        0.0
    } else {
        ((w.0 * v.0 + w.1 * v.1) / quadrado).clamp(0.0, 1.0)
    };
    distancia_px(p, (a.0 + t * v.0, a.1 + t * v.1))
}

/// Folga (mm) em cada eixo que o furo do centro da vista pode passar da caixa da cena.
const FOLGA_DO_FURO_MM: f64 = 1000.0;

/// O `t` do ponteiro sobre a seta: onde, ao longo de `e` a partir de `ponto`, fica o ponto mais perto do raio do pixel
/// `pos`. `None` quando essa conta não vale (eixo para o olho, ponto atrás do olho, não finito).
fn t_do_ponteiro(
    cam: &CameraVista,
    ponto: V3,
    e: V3,
    pos: (f64, f64),
    largura: f64,
    altura: f64,
) -> Option<f64> {
    let raio = cam.raio_do_pixel(pos.0, pos.1, largura, altura)?;
    t_no_eixo(
        ponto,
        e,
        raio.origem,
        normalizar(raio.direcao),
        e_perspectiva(cam),
    )
}

impl Sessao {
    /// A seta do corte na tela, em pixels físicos. `None` se o corte está desligado, a vista é a Realista, a cena é
    /// vazia, ou não há ponto `A` à frente do olho.
    pub fn seta_do_corte(&mut self) -> Option<SetaDoCorte> {
        self.seta_com_a().map(|(_, _, seta)| seta)
    }

    /// Onde a seta aparece na tela (pixels físicos): a base dela, o ponto `A`. `None` quando não há seta.
    pub fn alca_do_corte_px(&mut self) -> Option<(f64, f64)> {
        self.seta_do_corte().map(|seta| seta.base)
    }

    /// Se o ponteiro pega a seta: situação `Livre`, a até `10 × escala` px do segmento `ponta_menos`–`ponta_mais`, e a
    /// conta do `t` vale no raio do ponteiro (com o `A` e o `e` da seta). NaN não pega.
    pub fn sobre_a_seta_do_corte(&mut self, pos: (f64, f64)) -> bool {
        let Some((e, ponto, seta)) = self.seta_com_a() else {
            return false;
        };
        let perto = distancia_ao_segmento(pos, seta.ponta_menos, seta.ponta_mais)
            <= TOLERANCIA_DA_SETA_PX * self.escala;
        let (largura, altura) = self.viewport;
        let cam = self.camera_vista();
        seta.situacao == SituacaoDaSeta::Livre
            && perto
            && t_do_ponteiro(&cam, ponto, e, pos, largura, altura).is_some()
    }

    /// Começa o arrasto se o ponteiro pega a seta (ver `sobre_a_seta_do_corte`). Guarda o corte inteiro, o `A`, o eixo,
    /// a cota, o `t` do começo e a faixa de cotas. `true` se pegou.
    pub fn iniciar_arrasto_alca_corte(&mut self, pos: (f64, f64)) -> bool {
        if !self.sobre_a_seta_do_corte(pos) {
            return false;
        }
        let Some((e, ponto, _)) = self.seta_com_a() else {
            return false;
        };
        let (largura, altura) = self.viewport;
        let cam = self.camera_vista();
        let Some(t_inicial) = t_do_ponteiro(&cam, ponto, e, pos, largura, altura) else {
            return false;
        };
        let caixa = self.cena().caixa();
        let Some(faixa) = self.corte.faixa_de_cotas(&caixa) else {
            return false;
        };
        self.arrasto_do_corte = Some(Box::new(ArrastoDoCorte::Seta(ArrastoAlcaCorte {
            corte: self.corte,
            ponto,
            e,
            cota_inicial: self.corte.cota(),
            t_inicial,
            faixa,
        })));
        true
    }

    /// Leva a cota ao ponto do eixo mais perto do ponteiro, presa à faixa do começo. `true` só se a cota mudou.
    /// Quando a conta não vale (ponto atrás do olho, eixo para o olho, não finito), ou a cota nova é a atual, a cota
    /// fica e a função devolve `false` sem tocar no corte (`definir_cota` apaga a âncora do giro).
    pub fn atualizar_arrasto_alca_corte(&mut self, pos: (f64, f64)) -> bool {
        let Some(arrasto) = self.arrasto_da_seta() else {
            return false;
        };
        let (largura, altura) = self.viewport;
        let cam = self.camera_vista();
        let Some(t) = t_do_ponteiro(&cam, arrasto.ponto, arrasto.e, pos, largura, altura) else {
            return false;
        };
        let bruta = arrasto.cota_inicial + (t - arrasto.t_inicial);
        if !bruta.is_finite() {
            return false;
        }
        let (menor, maior) = arrasto.faixa;
        let nova = bruta.max(menor).min(maior);
        if nova == self.corte.cota() {
            return false;
        }
        // `definir_cota` apaga a âncora do giro. Se havia uma, ela segue a seta: a nova âncora está na nova cota.
        let tinha_ancora = arrasto.corte.ancora_do_giro().is_some();
        if !self.corte.definir_cota(nova) {
            return false;
        }
        if tinha_ancora {
            let ancora = somar(
                arrasto.ponto,
                escalar(arrasto.e, nova - arrasto.cota_inicial),
            );
            self.corte.guardar_ancora_do_giro(ancora);
        }
        true
    }

    /// O Esc: com arrasto em curso, volta o corte inteiro ao do começo (cota, giro, âncora) e encerra o arrasto: `true`. Sem
    /// arrasto, `false`.
    pub fn cancelar_arrasto_alca_corte(&mut self) -> bool {
        let Some(arrasto) = self.arrasto_da_seta() else {
            return false;
        };
        self.arrasto_do_corte = None;
        self.corte = arrasto.corte;
        self.contorno_do_corte.zerar_leve();
        self.contorno_do_corte.soltar_a_barra();
        true
    }

    /// Se há arrasto do corte em curso, o da seta ou o do arco (conta como movendo para a vista).
    pub fn arrastando_alca_corte(&self) -> bool {
        self.arrasto_do_corte.is_some()
    }

    /// Solta o arrasto da seta (se é ele que está em curso).
    pub fn encerrar_arrasto_alca_corte(&mut self) {
        if self.arrasto_da_seta().is_some() {
            self.arrasto_do_corte = None;
        }
        if self.arrasto_do_corte.is_none() {
            self.contorno_do_corte.zerar_leve();
            self.contorno_do_corte.soltar_a_barra();
        }
    }

    /// O arrasto da seta, se é ele que está em curso.
    pub(super) fn arrasto_da_seta(&self) -> Option<ArrastoAlcaCorte> {
        match self.arrasto_do_corte.as_deref() {
            Some(ArrastoDoCorte::Seta(a)) => Some(*a),
            _ => None,
        }
    }

    /// A seta com o eixo e o ponto `A` dela (mm), que o arrasto precisa. Durante o arrasto, `A` anda com a cota.
    pub(super) fn seta_com_a(&mut self) -> Option<(V3, V3, SetaDoCorte)> {
        if self.modo_vista() == ModoVista::Realista {
            return None;
        }
        let plano = self.corte_3d()?;
        let caixa = self.cena().caixa();
        if caixa.e_vazia() {
            return None;
        }
        let (largura, altura) = self.viewport;
        let escala = self.escala;
        let cam = self.camera_vista();
        let arrastando = self.arrasto_do_corte.is_some();
        let arrasto = self.arrasto_da_seta();
        let (e, ponto) = match arrasto {
            Some(arr) => {
                let deslocamento = self.corte.cota() - arr.cota_inicial;
                (arr.e, somar(arr.ponto, escalar(arr.e, deslocamento)))
            }
            None => {
                // Com arrasto do arco, o centro dele. Parado, a âncora do giro se ela cai na tela; senão, o ponto parado.
                let centro = match self.arrasto_do_arco() {
                    Some(arco) => Some(arco.centro),
                    None => self
                        .corte
                        .ancora_do_giro()
                        .filter(|c| na_tela(&cam, *c, largura, altura)),
                };
                let ponto = match centro {
                    Some(c) => c,
                    None => ponto_parado(&cam, &caixa, &plano, largura, altura)?,
                };
                (self.corte.eixo(), ponto)
            }
        };
        let (bx, by, _) = cam.projetar(ponto, largura, altura)?;
        let base = (bx, by);
        let len = comprimento_da_seta(
            &cam,
            ponto,
            base,
            COMPRIMENTO_DA_SETA_PX,
            escala,
            largura,
            altura,
        )?;
        let (mx, my, _) = cam.projetar(somar(ponto, escalar(e, len)), largura, altura)?;
        let (qx, qy, _) = cam.projetar(subtrair(ponto, escalar(e, len)), largura, altura)?;
        let (mais, menos) = ((mx, my), (qx, qy));
        let situacao = if arrastando {
            SituacaoDaSeta::Livre
        } else if self.ferramenta() != Ferramenta::Selecionar {
            SituacaoDaSeta::OutraFerramenta
        } else {
            let d = normalizar(cam.raio_do_pixel(bx, by, largura, altura)?.direcao);
            let b = dot(e, d);
            let curta = distancia_px(base, mais) < METADE_MINIMA_PX * escala
                && distancia_px(base, menos) < METADE_MINIMA_PX * escala;
            if 1.0 - b * b < LIMITE_DO_EIXO_PARA_O_OLHO || curta {
                SituacaoDaSeta::EixoParaOOlho
            } else {
                SituacaoDaSeta::Livre
            }
        };
        Some((
            e,
            ponto,
            SetaDoCorte {
                base,
                ponta_mais: mais,
                ponta_menos: menos,
                situacao,
            },
        ))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// O eixo `z` passa por `a = (0, 0, 0)`; o raio sai de `(0, -1000, 300)` para `+y`: o ponto do eixo mais perto é `z = 300`.
    #[test]
    fn t_no_eixo_acha_o_ponto_do_raio_no_eixo() {
        let t = t_no_eixo(
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, -1000.0, 300.0],
            [0.0, 1.0, 0.0],
            true,
        );
        assert!((t.expect("há ponto") - 300.0).abs() < 1e-9);
    }

    #[test]
    fn t_no_eixo_com_eixo_paralelo_ao_raio_nao_da_ponto() {
        let t = t_no_eixo(
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, -1000.0, 300.0],
            [0.0, 0.0, 1.0],
            true,
        );
        assert!(t.is_none());
    }

    #[test]
    fn t_no_eixo_com_ponto_atras_do_olho_e_none_so_em_perspectiva() {
        let (a, e, origem, d) = (
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, -1000.0, 300.0],
            [0.0, -1.0, 0.0],
        );
        assert!(t_no_eixo(a, e, origem, d, true).is_none());
        let t = t_no_eixo(a, e, origem, d, false).expect("na paralela vale");
        assert!((t - 300.0).abs() < 1e-9);
    }

    #[test]
    fn distancia_ao_segmento_degenerado_e_a_distancia_ao_ponto() {
        let d = distancia_ao_segmento((3.0, 4.0), (0.0, 0.0), (0.0, 0.0));
        assert!((d - 5.0).abs() < 1e-9);
        assert!(distancia_ao_segmento((f64::NAN, 0.0), (0.0, 0.0), (1.0, 0.0)).is_nan());
    }
}
