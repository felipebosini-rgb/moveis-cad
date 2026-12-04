//! Ajuste manual órfão (CH017).
//!
//! # Leituras escolhidas
//!
//! - Só avalia com a [`PrevisaoDeChaves`](super::PrevisaoDeChaves) no contexto e para móvel com
//!   receita; sem previsão, ou se a previsão devolve `None`, não avalia.
//! - A previsão é das chaves geradas **antes dos ajustes**. Uma chapa suprimida por ajuste
//!   continua prevista, então os outros ajustes dela não ficam órfãos.
//! - Um achado por móvel, com todos os ajustes órfãos na mensagem; o objeto envolvido é o
//!   móvel (a impressão dele cobre a receita e os ajustes, não a posição no ambiente).

use modelo::{Alvo, Mudanca, RefObjeto};

use super::achado::Codigo;
use super::saida::{Ocorrencias, Saida};
use super::vista::{Conferencia, Vista};

pub(super) fn conferir(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let (Some(previsao), Some(_)) = (conf.previsao, vista.receita) else {
        return;
    };
    let Some(chaves) = previsao.prever(conf.projeto, vista.movel) else {
        return;
    };
    let mut ocorrencias = Ocorrencias::default();
    for ajuste in &vista.movel.ajustes {
        let (existe, tipo, chave) = match &ajuste.alvo {
            Alvo::Chapa(c) => (chaves.chapas.contains(c), "chapa", c),
            Alvo::Ferragem(c) => (chaves.ferragens.contains(c), "ferragem", c),
        };
        if !existe {
            ocorrencias.adicionar(
                vec![RefObjeto::Movel(vista.id)],
                format!(
                    "O ajuste de {} na {tipo} «{chave}» não encontra a peça: a receita já não a gera",
                    nome_da_mudanca(&ajuste.mudanca)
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
