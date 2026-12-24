//! Mover no modo de edição (2D, parte C): pega o que está escolhido (ou o que está sob o cursor), marca a partida e a
//! chegada, e move pela translação. A distância pode ser digitada, e cada movimento vira um passo de desfazer.
//! Só existe dentro do modo. Esqueleto do passo 2: o estado existe, as funções ainda não fazem nada.

use std::collections::BTreeSet;
use std::sync::Arc;

use modelo_livre::transformar::Previa;
use modelo_livre::{AlvoRef, AlvosLivres, DVec3};
use vista3d::matematica::V3;

use super::Sessao;
use crate::inferencia::Captura;

/// O que o Mover guarda entre um clique e outro.
#[derive(Debug, Default)]
pub(crate) struct EstadoDeTransformar {
    /// Sem nada escolhido e antes do primeiro clique: o que o clique pegaria (o círculo vem inteiro).
    pub(crate) sob_o_cursor: BTreeSet<AlvoRef>,
    pub(crate) pegada: Option<Box<PegadaDeTransformar>>,
    /// A geometria em que o estado vale: malha nova larga tudo.
    pub(crate) alvos: Option<Arc<AlvosLivres>>,
}

#[derive(Debug)]
pub(crate) struct PegadaDeTransformar {
    pub(crate) alvos: Vec<AlvoRef>,
    /// Veio do cursor, e não da escolha: some ao gravar ou largar.
    pub(crate) temporaria: bool,
    pub(crate) partida: DVec3,    // metros, no objeto
    pub(crate) partida_mundo: V3, // mm, no mundo
    pub(crate) previa: Previa, // calculada uma vez, no primeiro clique
}

impl Sessao {
    pub(crate) fn clicar_mover(&mut self, _pos: (f64, f64)) {}

    pub(crate) fn clicar_mover_com(&mut self, _pos: (f64, f64), _captura: Option<Captura>) {}

    pub(crate) fn enter_mover(&mut self) {}

    pub(crate) fn atualizar_previa_do_mover(&mut self) {}
}
