//! Chapas no espaço do móvel: caixas alinhadas aos eixos e direções.
//!
//! # Convenção do espaço do móvel
//!
//! O espaço do móvel tem **X na largura, Y na profundidade e Z na altura**. A **frente** do
//! móvel fica do lado de **−Y** (a porta fica em y negativo, a caixa em y ≥ 0). É a convenção
//! que as verificações de fita, de largura e de altura de porta usam; o motor de geração
//! segue a mesma (ver [`crate::geometria`] e o teste de conjunto `tests/conjunto.rs`).
//!
//! As caixas daqui são em milímetros decimais e servem a chapas giradas em qualquer ângulo
//! (o móvel livre pode ter uma); a geometria inteira do motor ([`crate::geometria`]) só
//! aceita múltiplos de 90°. Por isso as duas convivem; o critério de "a 90°" é um só.

use modelo::{Borda, Chapa, Medida, Transformacao};

use crate::geometria::Orientacao;

/// Direção da frente do móvel no espaço do móvel.
pub(super) const FRENTE: [f64; 3] = [0.0, -1.0, 0.0];

/// Tolerância, em milímetros, para tocar ou atravessar (0,05 mm).
pub(super) const TOLERANCIA_MM: f64 = 0.05;

/// Caixa envolvente de uma chapa no espaço do móvel, em milímetros.
#[derive(Clone, Copy, Debug)]
pub(super) struct CaixaNoMovel {
    pub(super) min: [f64; 3],
    pub(super) max: [f64; 3],
    /// Se a rotação da chapa só troca e inverte eixos (múltiplos de 90°). Só então a caixa
    /// envolvente é exata.
    pub(super) alinhada: bool,
}

impl CaixaNoMovel {
    /// Extensão da caixa no eixo (0 = X, 1 = Y, 2 = Z).
    pub(super) fn extensao(&self, eixo: usize) -> f64 {
        self.max.get(eixo).copied().unwrap_or(0.0) - self.min.get(eixo).copied().unwrap_or(0.0)
    }

    /// O eixo de menor extensão (a espessura de uma chapa em pé ou deitada).
    pub(super) fn eixo_da_espessura(&self) -> usize {
        (0..3)
            .min_by(|a, b| self.extensao(*a).total_cmp(&self.extensao(*b)))
            .unwrap_or(2)
    }
}

/// A caixa envolvente da chapa inteira no espaço do móvel, ou `None` se algum número não é
/// finito. Para as contas de choque, que usam as partes, ver [`caixas_da_chapa`].
pub(super) fn caixa_da_chapa(chapa: &Chapa) -> Option<CaixaNoMovel> {
    caixa_da_parte(
        chapa,
        [Medida::ZERO, chapa.comprimento, Medida::ZERO, chapa.largura],
    )
}

/// Uma caixa no espaço do móvel por parte retangular da chapa ([`Chapa::partes_retangulares`]),
/// cada uma com a espessura inteira. `None` se algum número não é finito. Chapa sem recorte
/// dá a mesma caixa que [`caixa_da_chapa`].
pub(super) fn caixas_da_chapa(chapa: &Chapa) -> Option<Vec<CaixaNoMovel>> {
    chapa
        .partes_retangulares()
        .into_iter()
        .map(|parte| caixa_da_parte(chapa, parte))
        .collect()
}

/// A caixa envolvente de uma parte `[x0, x1, y0, y1]` da chapa (no sistema local dela, com a
/// espessura toda) no espaço do móvel.
fn caixa_da_parte(chapa: &Chapa, [x0, x1, y0, y1]: [Medida; 4]) -> Option<CaixaNoMovel> {
    let lo = [x0.mm(), y0.mm(), 0.0];
    let hi = [x1.mm(), y1.mm(), chapa.espessura.mm()];
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for canto in 0..8_u8 {
        let local = [0, 1, 2].map(|i| if canto & (1 << i) == 0 { lo[i] } else { hi[i] });
        let p = chapa.posicao.aplicar(local);
        for i in 0..3 {
            let v = *p.get(i)?;
            if !v.is_finite() {
                return None;
            }
            min[i] = min[i].min(v);
            max[i] = max[i].max(v);
        }
    }
    Some(CaixaNoMovel {
        min,
        max,
        alinhada: rotacao_alinhada(&chapa.posicao),
    })
}

/// Se a rotação só troca e inverte eixos (múltiplos de 90°, sem espelho). É o mesmo critério
/// do motor e das regras de furação ([`Orientacao::de_rotacao`]), para que motor e verificação
/// concordem sobre quais chapas estão "a 90°".
pub(super) fn rotacao_alinhada(t: &Transformacao) -> bool {
    Orientacao::de_rotacao(&t.rotacao).is_some()
}

/// Uma direção local da chapa no espaço do móvel.
pub(super) fn direcao_no_movel(chapa: &Chapa, local: [f64; 3]) -> [f64; 3] {
    chapa.posicao.aplicar_vetor(local)
}

/// O eixo (0 = X, 1 = Y, 2 = Z) em que o vetor tem a maior componente.
pub(super) fn eixo_dominante(v: [f64; 3]) -> usize {
    (0..3)
        .max_by(|a, b| {
            let (x, y) = (
                v.get(*a).copied().unwrap_or(0.0),
                v.get(*b).copied().unwrap_or(0.0),
            );
            x.abs().total_cmp(&y.abs())
        })
        .unwrap_or(0)
}

/// Produto escalar.
pub(super) fn escalar(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A normal que sai da peça pela borda, no sistema local da chapa.
pub(super) const fn normal_local_da_borda(borda: Borda) -> [f64; 3] {
    match borda {
        Borda::C1 => [0.0, -1.0, 0.0],
        Borda::C2 => [0.0, 1.0, 0.0],
        Borda::L1 => [-1.0, 0.0, 0.0],
        Borda::L2 => [1.0, 0.0, 0.0],
    }
}

/// Milímetros em micrômetros inteiros, arredondado. Valor não finito dá zero.
pub(super) fn um_de_mm(mm: f64) -> i64 {
    // `as` entre f64 e i64 satura nos limites e converte NaN em zero: sem pânico.
    (mm * 1000.0).round() as i64
}
