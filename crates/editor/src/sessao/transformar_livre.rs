//! Mover no modo de edição (2D, parte C): pega o que está escolhido (ou o que está sob o cursor), marca a partida e a
//! chegada, e move pela translação. A distância pode ser digitada, e cada movimento vira um passo de desfazer.
//! Só existe dentro do modo. Esqueleto do passo 1: as funções ainda não fazem nada.

use super::Sessao;
use crate::inferencia::Captura;

impl Sessao {
    pub(crate) fn clicar_mover(&mut self, _pos: (f64, f64)) {}

    pub(crate) fn clicar_mover_com(&mut self, _pos: (f64, f64), _captura: Option<Captura>) {}

    pub(crate) fn enter_mover(&mut self) {}

    pub(crate) fn atualizar_previa_do_mover(&mut self) {}
}
