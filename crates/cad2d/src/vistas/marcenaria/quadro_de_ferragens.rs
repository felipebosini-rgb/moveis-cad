//! Conteúdo de marcenaria: quadro de ferragens (D8, formato 26). No M1a ainda não é desenhado: a vista sai vazia com o aviso.

use modelo::{Id, Movel, Projeto};

use super::super::Vista;
use super::super::construtor::Construtor;
use super::ainda_nao_disponivel;

/// O desenho deste conteúdo. No M1a: a vista vazia com o aviso. (Quadro não tem projeção de cota:
/// quem despacha devolve `None` direto.)
pub(super) fn gerar(
    c: Construtor<'_>,
    _projeto: &Projeto,
    movel: Id<Movel>,
    _pagina: u16,
) -> Vista {
    ainda_nao_disponivel(
        c,
        movel,
        "O quadro de ferragens do móvel ainda não está disponível nesta versão.",
    )
}
