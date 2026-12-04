//! Junção da caixa sem ferragem (CH020) e ferragem prevista que falta (CH023).
//!
//! A especificação diz que "o que não tiver solução vira erro de verificação". O motor relata
//! como pendência o que não consegue colocar (junção curta demais, colisão sem solução,
//! tabela de quantidade sem faixa, regra que não se aplica), mas a pendência não é gravada no
//! projeto; estas verificações olham o projeto gravado contra a previsão do motor
//! ([`ChavesPrevistas`](super::ChavesPrevistas)), para que a falta impeça a exportação.
//!
//! # Leituras escolhidas
//!
//! - Só avaliam móvel com receita e com a previsão no contexto (sem previsão, como em
//!   [`verificar_com`](super::verificar_com) com o contexto vazio, não avaliam).
//! - **CH020**: toda junção estrutural prevista (lateral com base, tampo ou travessa;
//!   divisória; prateleira fixa) entre duas chapas que estão no projeto precisa de ao menos
//!   uma ferragem de junção (regra de minifix, cavilha ou parafuso de montagem), gerada ou
//!   manual, de qualquer móvel, que una exatamente essas duas chapas. Não importa por quê
//!   falta: suprimir à mão todas as ferragens de uma junção também é erro (a peça não se
//!   monta).
//! - **CH023**: toda ferragem que as regras colocam (sobre as chapas já com os ajustes de
//!   chapa) precisa estar no projeto, a não ser que um ajuste do móvel a suprima. Pega a
//!   ferragem cuja regra não se aplicou (o motor não a grava, para não sair ferragem sem furo)
//!   e a apagada por fora do motor. Só avalia móvel gerado pela versão atual do motor (outra
//!   versão poderia prever outras chaves; o `CH019` já avisa que ele é de versão anterior).
//!   Uma colisão sem solução não entra aqui (a ferragem nem chega a ser prevista); ela aparece
//!   no `CH020`, no `CH021` (porta sem dobradiça), no `CH022` (gaveta sem corrediça) ou no
//!   `CH012` (porta com menos dobradiças).

use std::collections::{BTreeMap, BTreeSet};

use modelo::{Alvo, Chapa, Chave, Id, Mudanca, RefObjeto, RegraFuracao};

use super::achado::Codigo;
use super::saida::{Ocorrencias, Saida};
use super::texto::rotulo;
use super::vista::{Conferencia, Vista};

/// Se a regra é de junção da caixa.
pub(super) const fn e_de_juncao(regra: &RegraFuracao) -> bool {
    matches!(
        regra,
        RegraFuracao::Minifix(_) | RegraFuracao::Cavilha(_) | RegraFuracao::ParafusoMontagem(_)
    )
}

pub(super) fn conferir(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let (Some(previstas), Some(receita)) = (&vista.previstas, vista.receita) else {
        return;
    };
    let por_chave: BTreeMap<&Chave, (Id<Chapa>, &Chapa)> = vista
        .chapas
        .iter()
        .filter_map(|(id, c)| c.chave().map(|k| (k, (*id, *c))))
        .collect();

    let mut sem_ferragem = Ocorrencias::default();
    for (a, b) in &previstas.juncoes {
        let (Some((ia, ca)), Some((ib, cb))) = (por_chave.get(a), por_chave.get(b)) else {
            continue;
        };
        let tem = conf
            .ferragens_por_chapa
            .get(ia)
            .into_iter()
            .flatten()
            .filter_map(|f| conf.projeto.ferragens().obter(*f))
            .any(|f| {
                f.chapas.len() == 2
                    && f.chapas.contains(ia)
                    && f.chapas.contains(ib)
                    && conf.item(f).is_some_and(|it| e_de_juncao(&it.regra))
            });
        if !tem {
            sem_ferragem.adicionar(
                vec![RefObjeto::Chapa(*ia), RefObjeto::Chapa(*ib)],
                format!(
                    "A junção de «{}» com «{}» não tem nenhuma ferragem (minifix, cavilha ou \
                     parafuso)",
                    rotulo(cb),
                    rotulo(ca)
                ),
            );
        }
    }
    sem_ferragem.emitir(
        saida,
        Codigo::JuncaoSemFerragem,
        vista.id,
        "Mude as medidas para que a junção comporte uma ferragem (veja as pendências do motor) \
         ou aplique uma ferragem à mão; sem ferragem a peça não se monta.",
    );

    if receita.motor != conf.versao_motor {
        return;
    }
    let presentes: BTreeSet<_> = vista
        .ferragens
        .iter()
        .filter_map(|(_, f)| f.chave())
        .collect();
    let suprimidas: BTreeSet<_> = vista
        .movel
        .ajustes
        .iter()
        .filter_map(|a| match (&a.alvo, &a.mudanca) {
            (Alvo::Ferragem(k), Mudanca::Suprimir) => Some(k),
            _ => None,
        })
        .collect();
    let mut ausentes = Ocorrencias::default();
    for k in &previstas.ferragens {
        if presentes.contains(k) || suprimidas.contains(k) {
            continue;
        }
        let mut objetos: Vec<RefObjeto> = std::iter::once(&k.chapas.primeira)
            .chain(k.chapas.segunda.as_ref())
            .filter_map(|c| por_chave.get(c).map(|(id, _)| RefObjeto::Chapa(*id)))
            .collect();
        if objetos.is_empty() {
            objetos.push(RefObjeto::Movel(vista.id));
        }
        ausentes.adicionar(
            objetos,
            format!("A ferragem {k} que as regras colocam não está no projeto"),
        );
    }
    ausentes.emitir(
        saida,
        Codigo::FerragemPrevistaAusente,
        vista.id,
        "Recalcule o móvel e veja a pendência do motor (a regra do item pode não servir a estas \
         chapas); se a ferragem não deve existir, suprima-a por ajuste.",
    );
}
