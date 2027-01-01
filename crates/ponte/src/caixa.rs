//! A caixa externa do móvel, no sistema do móvel, em milímetros.
//!
//! É a união das caixas das chapas que contam na caixa (`conta_na_caixa_do_movel`): porta e
//! tamponamento entram; arremate (`Papel::Fechamento`) não. Se a receita tem algum trecho com base
//! (pé ou rodapé), o mínimo em Z é zero: o piso é a base do móvel.

use modelo::{Chapa, Id, Movel, Projeto, Receita, Transformacao};

/// Caixa do móvel no sistema do móvel: mínimo e máximo por eixo, em mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caixa {
    /// Mínimo em X, Y e Z.
    pub min: [f64; 3],
    /// Máximo em X, Y e Z.
    pub max: [f64; 3],
}

/// Os oito cantos da caixa, no sistema do móvel. Bit 0 escolhe X, bit 1 Y, bit 2 Z (0 = mínimo,
/// 1 = máximo).
pub(crate) fn cantos(caixa: &Caixa) -> [[f64; 3]; 8] {
    let mut saida = [[0.0; 3]; 8];
    for (k, canto) in saida.iter_mut().enumerate() {
        for (eixo, valor) in canto.iter_mut().enumerate() {
            *valor = if k & (1 << eixo) != 0 {
                caixa.max[eixo]
            } else {
                caixa.min[eixo]
            };
        }
    }
    saida
}

/// A caixa externa do móvel, no sistema do móvel. `None` se o móvel não existe, não tem chapa que
/// conte na caixa, ou se algum número não é finito.
pub fn caixa_externa(projeto: &Projeto, movel: Id<Movel>) -> Option<Caixa> {
    let m = projeto.moveis().obter(movel)?;
    caixa_das_chapas(
        projeto.chapas_do_movel(movel).map(|(_, c)| c),
        m.receita.as_ref(),
    )
}

/// A caixa a partir das chapas do móvel (as que contam na caixa) e da receita. É a mesma conta de
/// [`caixa_externa`]; a conferência a usa com as chapas agrupadas por móvel, numa passada só.
pub(crate) fn caixa_das_chapas<'a>(
    chapas: impl Iterator<Item = &'a Chapa>,
    receita: Option<&Receita>,
) -> Option<Caixa> {
    let mut caixa: Option<Caixa> = None;
    for chapa in chapas.filter(|c| c.conta_na_caixa_do_movel()) {
        let posicao: Transformacao = chapa.posicao;
        if !posicao.e_finita() {
            return None;
        }
        let (a, b, e) = (
            chapa.comprimento.mm(),
            chapa.largura.mm(),
            chapa.espessura.mm(),
        );
        for k in 0..8 {
            let local = [
                if k & 1 != 0 { a } else { 0.0 },
                if k & 2 != 0 { b } else { 0.0 },
                if k & 4 != 0 { e } else { 0.0 },
            ];
            let p = posicao.aplicar(local);
            if !p.iter().all(|v| v.is_finite()) {
                return None;
            }
            caixa = Some(match caixa {
                None => Caixa { min: p, max: p },
                Some(mut cx) => {
                    for (i, v) in p.iter().enumerate() {
                        cx.min[i] = cx.min[i].min(*v);
                        cx.max[i] = cx.max[i].max(*v);
                    }
                    cx
                }
            });
        }
    }
    let mut caixa = caixa?;
    let com_base = receita.is_some_and(|r| {
        r.trechos
            .iter()
            .any(|t| t.caixa.base.altura_da_base().mm() > 0.0)
    });
    if com_base {
        caixa.min[2] = 0.0;
    }
    Some(caixa)
}
