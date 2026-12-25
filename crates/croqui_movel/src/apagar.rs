//! Apagar o móvel da parede (`apagar_movel`): tira o móvel com as chapas e as ferragens dele, e o
//! que depende delas, numa transação só com um passo de desfazer. Sem tela.
//!
//! Confere pela face refeita do projeto (`movel_na_face`): móvel que não está nesta parede recusa
//! com a frase de lá. Em erro o projeto fica como estava.

use croqui::elevacao::Face;
use modelo::{Id, Movel, Projeto, Registro};

use crate::pecas::{movel_na_face, nome_do_movel};

/// Apaga o `movel` da `face`. Uma transação `Apagar {nome}` com o registro para desfazer.
pub fn apagar_movel(
    projeto: &mut Projeto,
    face: &Face,
    movel: Id<Movel>,
) -> Result<((), Registro), String> {
    movel_na_face(projeto, face, movel)?;
    let nome = nome_do_movel(projeto, movel);
    let ((), registro) = projeto
        .transacao(&format!("Apagar {nome}"), |tx| {
            tx.remover_movel_em_cascata(movel)
        })
        .map_err(|e| format!("Não foi possível apagar o móvel: {e}"))?;
    Ok(((), registro))
}
