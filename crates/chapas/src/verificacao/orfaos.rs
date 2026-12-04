//! Ajuste manual órfão (CH017).
//!
//! # Leituras escolhidas
//!
//! - Só avalia com a [`PrevisaoDeChaves`](super::PrevisaoDeChaves) no contexto e para móvel com
//!   receita; se a previsão devolve `None` ou o motor não gera o móvel, não avalia (o `CH026`
//!   acusa).
//! - A previsão é a do motor (ver [`ChavesPrevistas`](super::ChavesPrevistas)): as chapas
//!   **antes dos ajustes** (uma chapa suprimida por ajuste continua prevista, então os outros
//!   ajustes dela não ficam órfãos) e as ferragens que as regras colocam **depois dos ajustes
//!   de chapa** (uma base fixada em 380 de profundidade tem 2 minifix; o ajuste no terceiro é
//!   órfão). O ajuste de ferragem que une uma chapa suprimida não é órfão. O motor usa a mesma
//!   previsão para os órfãos que devolve.
//! - Um achado por móvel, com todos os ajustes órfãos na mensagem; o objeto envolvido é o
//!   móvel (a impressão dele cobre a receita e os ajustes, não a posição no ambiente).

use modelo::{Mudanca, RefObjeto};

use super::achado::Codigo;
use super::saida::{Ocorrencias, Saida};
use super::vista::{Conferencia, Vista};

pub(super) fn conferir(_conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let Some(chaves) = vista
        .previstas
        .as_ref()
        .filter(|p| p.erro_geracao.is_none())
    else {
        return;
    };
    let mut ocorrencias = Ocorrencias::default();
    for ajuste in &vista.movel.ajustes {
        if !chaves.contem(&ajuste.alvo) {
            ocorrencias.adicionar(
                vec![RefObjeto::Movel(vista.id)],
                format!(
                    "O ajuste de {} na {} não encontra a peça: a receita já não a gera",
                    nome_da_mudanca(&ajuste.mudanca),
                    ajuste.alvo
                ),
            );
        }
    }
    ocorrencias.emitir(
        saida,
        Codigo::AjusteOrfao,
        vista.id,
        "O ajuste fica guardado e volta a valer se a peça reaparecer. Remova-o se não for mais \
         preciso, ou aceite o aviso.",
    );
}

const fn nome_da_mudanca(m: &Mudanca) -> &'static str {
    match m {
        Mudanca::Material(_) => "material",
        Mudanca::Veio(_) => "veio",
        Mudanca::Fita { .. } => "fita",
        Mudanca::Medida { .. } => "medida",
        Mudanca::Deslocar { .. } => "deslocamento",
        Mudanca::Suprimir => "supressão",
        Mudanca::UsinagemExtra(_) => "usinagem extra",
        Mudanca::TrocarItem(_) => "troca de item",
        Mudanca::Reposicionar(_) => "posição",
        Mudanca::Nota(_) => "nota",
    }
}
