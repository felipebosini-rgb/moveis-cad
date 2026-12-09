//! A caixa de um móvel (união das caixas das chapas) e como ela cai na planta e nas vistas
//! verticais.
//!
//! # Eixos do móvel (os do pacote `chapas`)
//!
//! Origem no canto frontal inferior esquerdo; **X** = largura (esquerda para direita), **Y** =
//! profundidade (da frente para o fundo), **Z** = para cima. Logo, a frente do móvel fica em
//! `y` mínimo. `Movel::posicao` leva esse sistema para o do ambiente. Cada chapa é a caixa
//! `[0, comprimento] x [0, largura] x [0, espessura]` no sistema local dela e
//! `Chapa::posicao` a leva para o do móvel.

use modelo::{Chapa, Id, Movel, Projeto, Transformacao};

/// A caixa do móvel no sistema do móvel: `min` e `max` por eixo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CaixaDoMovel {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

/// Os oito cantos da caixa da chapa no sistema do móvel.
pub(crate) fn cantos_da_chapa(c: &Chapa) -> [[f64; 3]; 8] {
    cantos_da_chapa_na(c, &c.posicao)
}

/// Os oito cantos da caixa da chapa levada pela posição `posicao` (a da chapa ou outra, como a
/// do trecho reto em [`caixa_das_chapas_na`]).
pub(crate) fn cantos_da_chapa_na(c: &Chapa, posicao: &Transformacao) -> [[f64; 3]; 8] {
    let (a, b, e) = (c.comprimento.mm(), c.largura.mm(), c.espessura.mm());
    let mut r = [[0.0; 3]; 8];
    for (k, canto) in r.iter_mut().enumerate() {
        let local = [
            if k & 1 != 0 { a } else { 0.0 },
            if k & 2 != 0 { b } else { 0.0 },
            if k & 4 != 0 { e } else { 0.0 },
        ];
        *canto = posicao.aplicar(local);
    }
    r
}

/// A caixa do móvel (união das caixas das chapas). `None` se o móvel não tem chapa com corpo ou
/// se algum número não é finito.
pub(crate) fn caixa_do_movel(projeto: &Projeto, movel: Id<Movel>) -> Option<CaixaDoMovel> {
    caixa_das_chapas(projeto, movel, |c| c.conta_na_caixa_do_movel())
}

/// A caixa das chapas do móvel que passam no `filtro` (mesmas regras de [`caixa_do_movel`]).
pub(crate) fn caixa_das_chapas(
    projeto: &Projeto,
    movel: Id<Movel>,
    filtro: impl Fn(&modelo::Chapa) -> bool,
) -> Option<CaixaDoMovel> {
    caixa_das_chapas_na(projeto, movel, filtro, |c| c.posicao)
}

/// Como [`caixa_das_chapas`], mas cada chapa é levada pela posição que `posicao` der a ela
/// (a elevação de um trecho usa a posição no trecho reto).
pub(crate) fn caixa_das_chapas_na(
    projeto: &Projeto,
    movel: Id<Movel>,
    filtro: impl Fn(&modelo::Chapa) -> bool,
    posicao: impl Fn(&modelo::Chapa) -> Transformacao,
) -> Option<CaixaDoMovel> {
    let mut caixa: Option<CaixaDoMovel> = None;
    for (_, c) in projeto.chapas_do_movel(movel).filter(|(_, c)| filtro(c)) {
        let pos = posicao(c);
        if !pos.e_finita() {
            return None;
        }
        for canto in cantos_da_chapa_na(c, &pos) {
            if !canto.iter().all(|v| v.is_finite()) {
                return None;
            }
            match &mut caixa {
                None => {
                    caixa = Some(CaixaDoMovel {
                        min: canto,
                        max: canto,
                    })
                }
                Some(cx) => {
                    for (i, v) in canto.iter().enumerate() {
                        cx.min[i] = cx.min[i].min(*v);
                        cx.max[i] = cx.max[i].max(*v);
                    }
                }
            }
        }
    }
    caixa
}

impl CaixaDoMovel {
    /// O canto da caixa: `maximo[i]` escolhe `max` (verdadeiro) ou `min` no eixo `i`.
    pub(crate) fn canto(&self, maximo: [bool; 3]) -> [f64; 3] {
        let mut r = [0.0; 3];
        for i in 0..3 {
            r[i] = if maximo[i] { self.max[i] } else { self.min[i] };
        }
        r
    }
}

/// A rotação do móvel é só em torno de Z (e a translação em z não inclina nada)?
pub(crate) fn gira_so_em_z(t: &Transformacao) -> bool {
    let r = &t.rotacao;
    (r[2][2] - 1.0).abs() <= 1e-6
        && r[0][2].abs() <= 1e-6
        && r[1][2].abs() <= 1e-6
        && r[2][0].abs() <= 1e-6
        && r[2][1].abs() <= 1e-6
}

/// A direção da frente do móvel na planta (unitária): o eixo `-Y` do móvel levado ao ambiente.
pub(crate) fn frente_na_planta(t: &Transformacao) -> (f64, f64) {
    let v = t.aplicar_vetor([0.0, -1.0, 0.0]);
    let n = v[0].hypot(v[1]);
    if n <= 1e-12 {
        (0.0, -1.0)
    } else {
        (v[0] / n, v[1] / n)
    }
}

/// O contorno do móvel na planta (4 pontos anti-horários) e se ele é exato. Móvel girado só em
/// torno de Z dá o retângulo girado (exato); móvel inclinado dá a caixa envolvente alinhada aos
/// eixos do ambiente (não exato; quem chama avisa).
pub(crate) fn contorno_na_planta(t: &Transformacao, c: &CaixaDoMovel) -> ([(f64, f64); 4], bool) {
    let cantos = [
        c.canto([false, false, false]),
        c.canto([true, false, false]),
        c.canto([true, true, false]),
        c.canto([false, true, false]),
    ];
    let pts: Vec<(f64, f64)> = cantos
        .iter()
        .map(|&p| {
            let q = t.aplicar(p);
            (q[0], q[1])
        })
        .collect();
    if gira_so_em_z(t) {
        // A rotação em Z preserva o sentido anti-horário.
        return ([pts[0], pts[1], pts[2], pts[3]], true);
    }
    let mut x = (f64::INFINITY, f64::NEG_INFINITY);
    let mut y = (f64::INFINITY, f64::NEG_INFINITY);
    for k in 0..8 {
        let canto = c.canto([k & 1 != 0, k & 2 != 0, k & 4 != 0]);
        let q = t.aplicar(canto);
        x = (x.0.min(q[0]), x.1.max(q[0]));
        y = (y.0.min(q[1]), y.1.max(q[1]));
    }
    ([(x.0, y.0), (x.1, y.0), (x.1, y.1), (x.0, y.1)], false)
}

/// A faixa de `z` (no ambiente) que o móvel ocupa.
pub(crate) fn faixa_z(t: &Transformacao, c: &CaixaDoMovel) -> (f64, f64) {
    let mut z = (f64::INFINITY, f64::NEG_INFINITY);
    for k in 0..8 {
        let q = t.aplicar(c.canto([k & 1 != 0, k & 2 != 0, k & 4 != 0]));
        z = (z.0.min(q[2]), z.1.max(q[2]));
    }
    z
}
