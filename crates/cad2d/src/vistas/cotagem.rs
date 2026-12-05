//! Cotas automáticas (parte B2).

use std::collections::{HashMap, HashSet};

use modelo::{Ambiente, Id, Parede, Projeto};

use super::construtor::Construtor;
use super::parede::{ParedeGeo, Vao};

pub(crate) fn cotas_da_planta(
    _c: &mut Construtor<'_>,
    _projeto: &Projeto,
    _paredes: &[&ParedeGeo],
    _vaos: &HashMap<Id<Parede>, Vec<Vao<'_>>>,
    _ambientes: &HashSet<Id<Ambiente>>,
) -> usize {
    0
}

pub(crate) fn cotas_da_elevacao(
    _c: &mut Construtor<'_>,
    _projeto: &Projeto,
    _g: &ParedeGeo,
    _vaos: &[Vao<'_>],
    _olhar: super::Olhar,
) -> usize {
    0
}

pub(crate) fn cotas_do_corte(
    _c: &mut Construtor<'_>,
    _comprimento: f64,
    _pe_direito: f64,
) -> usize {
    0
}

pub(crate) fn cotas_do_detalhe(
    _c: &mut Construtor<'_>,
    _movel: Id<modelo::Movel>,
    _caixa: &super::movel::CaixaDoMovel,
    _folga: f64,
) -> usize {
    0
}
