//! Receita que gera peças em conflito (CH024).
//!
//! A mesma conta do motor ([`conflitos`](crate::motor::conflitos)): dois tipos de item no
//! mesmo vão livre, frente sobre vão com gaveteiro (fora a frente que cobre exatamente o vão
//! do gaveteiro), duas frentes sobre o mesmo vão. O motor não gera a peça conflitante e relata
//! a pendência; aqui o mesmo vira erro, porque o móvel não sai como a receita pede. Um achado
//! por móvel, com os conflitos na mensagem e o móvel como objeto (o conflito é da receita, não
//! de uma chapa).

use modelo::RefObjeto;

use super::achado::Codigo;
use super::saida::{Ocorrencias, Saida};
use super::vista::{Conferencia, Vista};
use crate::motor::conflitos::conflitos;

pub(super) fn conferir(_conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let Some(receita) = vista.receita else {
        return;
    };
    let mut ocorrencias = Ocorrencias::default();
    for c in conflitos(receita) {
        let mut texto = c.mensagem;
        if let Some(primeira) = texto.get(..1) {
            texto = primeira.to_uppercase() + texto.get(1..).unwrap_or("");
        }
        ocorrencias.adicionar(vec![RefObjeto::Movel(vista.id)], texto);
    }
    ocorrencias.emitir(
        saida,
        Codigo::ReceitaComConflito,
        vista.id,
        "Corrija a receita; o motor não gerou a peça em conflito.",
    );
}
