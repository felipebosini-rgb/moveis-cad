//! Conteúdo de marcenaria: corte do móvel (D8, formato 26). No M1a ainda não é desenhado: a vista sai vazia com o aviso.

use modelo::{Id, LigacaoObjeto, Medida, Movel, Projeto};

use super::super::Vista;
use super::super::avaliador::{Avaliador, Ponto3};
use super::super::construtor::Construtor;
use super::ainda_nao_disponivel;
use crate::vistas::geo::P;

/// O desenho deste conteúdo. No M1a: a vista vazia com o aviso.
pub(super) fn gerar(
    c: Construtor<'_>,
    _projeto: &Projeto,
    movel: Id<Movel>,
    _trecho: u8,
    _posicao: Option<Medida>,
) -> Vista {
    ainda_nao_disponivel(
        c,
        movel,
        "O corte do móvel ainda não está disponível nesta versão.",
    )
}

/// A projeção de uma ligação de cota neste conteúdo. No M1a: nenhuma (a ligação é mantida).
pub(super) fn projetar(
    _av: &mut Avaliador<'_>,
    _movel: Id<Movel>,
    _trecho: u8,
    _l: &LigacaoObjeto,
    _p: &Ponto3,
) -> Option<P> {
    None
}
