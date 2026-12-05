//! Apagar (`E`, `ERASE`): reexporta [`crate::edicao::apagar_entidades`] com as regras de camada
//! dos comandos (a entidade de camada desligada ou congelada também não se apaga; a travada já
//! era recusada, E16).

use modelo::{Documento2D, Entidade2D, Id};

use crate::edicao::{Recusa, ResultadoEdicao, apagar_entidades};
use crate::indice::IndiceEntidades;
use crate::selecao::Selecao;

use super::base::{Regras, resolver_alvos};

/// Apaga as entidades `ids`. Janela da folha e o que não está no modelo nem numa folha ficam (com
/// aviso, como [`apagar_entidades`]); a camada travada, desligada ou congelada não se apaga. Um
/// passo só (uma transação); cota ligada perde a ligação, não é apagada junto.
pub fn apagar(documento: &mut Documento2D, ids: &[Id<Entidade2D>]) -> ResultadoEdicao {
    if ids.is_empty() {
        return ResultadoEdicao::recusado(Recusa::NadaSelecionado);
    }
    let regras = Regras::novo(documento);
    let indice = IndiceEntidades::novo(documento);
    // Travada: `apagar_entidades` já cuida (aviso e recusa); aqui só a oculta fica de fora.
    let alvos = resolver_alvos(documento, &indice, &regras, ids, false);
    let mut selecao = Selecao::nova();
    selecao.somar_varias(
        &alvos
            .ids
            .iter()
            .map(|(id, _)| *id)
            .collect::<Vec<Id<Entidade2D>>>(),
    );
    drop(indice);
    if selecao.esta_vazia() {
        return ResultadoEdicao::recusado(alvos.recusa());
    }
    let mut r = apagar_entidades(documento, &selecao);
    if r.mudou && alvos.ocultas > 0 {
        r.avisar(format!(
            "{} entidade(s) de camada desligada ou congelada não se apagam.",
            alvos.ocultas
        ));
    }
    r
}
