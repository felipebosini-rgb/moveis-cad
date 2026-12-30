//! A caixa das chapas de um móvel, no sistema dele (em mm): a união em X, Y e Z e a faixa em X e em
//! Y de cada trecho. O encaixe no canto (`Sessao::caixa_do_encaixe`) e o movimento do móvel pela
//! planta (`planta::mover_movel`) leem a mesma conta, daqui.

use std::collections::BTreeMap;

use chapas::geometria::caixa_envolvente;
use modelo::{Id, Movel, Projeto};

/// A faixa de um trecho: `((x0, x1), (y0, y1))`, em mm.
pub(crate) type FaixaXY = ((f64, f64), (f64, f64));

/// A caixa das chapas de um móvel, no sistema dele. `por_trecho` tem, por número do trecho, a faixa
/// em X e em Y das chapas dele (as prateleiras ficam fora dela).
pub(crate) struct FaixasDoMovel {
    /// `(xmin, xmax)` da união das chapas, em mm.
    pub(crate) x: (f64, f64),
    /// `(ymin, ymax)` da união das chapas, em mm.
    pub(crate) y: (f64, f64),
    /// `(zmin, zmax)` da união das chapas, em mm.
    pub(crate) z: (f64, f64),
    /// Por número do trecho: `((x0, x1), (y0, y1))`.
    pub(crate) por_trecho: BTreeMap<u8, FaixaXY>,
}

/// As faixas do móvel, ou `None` quando nenhuma chapa dele conta como trecho (móvel sem chapa, ou
/// só com prateleira).
pub(crate) fn faixas_do_movel(projeto: &Projeto, movel: Id<Movel>) -> Option<FaixasDoMovel> {
    type Faixa = (f64, f64);
    let mut x = (f64::INFINITY, f64::NEG_INFINITY);
    let mut y = (f64::INFINITY, f64::NEG_INFINITY);
    let mut z = (f64::INFINITY, f64::NEG_INFINITY);
    let mut por_trecho: BTreeMap<u8, (Faixa, Faixa)> = BTreeMap::new();
    for (_, chapa) in projeto.chapas_do_movel(movel) {
        // O arremate não entra na caixa do encaixe (a sobra mudaria a medida do móvel).
        if !chapa.conta_na_caixa_do_movel() {
            continue;
        }
        let Ok(c) = caixa_envolvente(chapa) else {
            continue;
        };
        let (x0, x1) = (c.min[0].mm(), c.max[0].mm());
        let (y0, y1) = (c.min[1].mm(), c.max[1].mm());
        x = (x.0.min(x0), x.1.max(x1));
        y = (y.0.min(y0), y.1.max(y1));
        z = (z.0.min(c.min[2].mm()), z.1.max(c.max[2].mm()));
        // As prateleiras (a de canto, com a aba, fica dentro do vão do trecho que para) não dão a
        // faixa de trecho; a união do móvel, acima, conta todas.
        if chapa.e_prateleira() {
            continue;
        }
        let trecho = chapa.chave().map_or(0, |k| k.trecho);
        por_trecho
            .entry(trecho)
            .and_modify(|((ax, bx), (ay, by))| {
                *ax = ax.min(x0);
                *bx = bx.max(x1);
                *ay = ay.min(y0);
                *by = by.max(y1);
            })
            .or_insert(((x0, x1), (y0, y1)));
    }
    if por_trecho.is_empty() {
        return None;
    }
    Some(FaixasDoMovel {
        x,
        y,
        z,
        por_trecho,
    })
}
