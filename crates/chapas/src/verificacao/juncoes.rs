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
//! - Só avaliam móvel com receita. Na versão atual do motor, só quando a previsão gera a
//!   receita e o móvel não está alterado e por recalcular (senão o `CH026` ou o `CH027`
//!   acusam).
//! - **CH020 em móvel de outra versão do motor** (menor ou maior): o projeto antigo não muda
//!   sozinho, mas o que está gravado continua sendo conferido. As junções saem só da geometria
//!   gravada, sem o motor atual: duas chapas geradas estruturais (laterais, base, tampo,
//!   travessas, divisórias, prateleiras fixas) com contato borda-face. O `CH023` não roda
//!   nesse móvel (outra versão poderia prever outras ferragens).
//! - **CH020**: toda junção estrutural prevista (lateral com base, tampo ou travessa;
//!   divisória; prateleira fixa) entre duas chapas que estão no projeto precisa de ao menos
//!   uma ferragem de junção (regra de minifix, cavilha ou parafuso de montagem), gerada ou
//!   manual, de qualquer móvel, que una exatamente essas duas chapas. Não importa por quê
//!   falta: suprimir à mão todas as ferragens de uma junção também é erro (a peça não se
//!   monta).
//! - **CH023**: toda ferragem que as regras colocam (sobre as chapas já com os ajustes de
//!   chapa) precisa estar no projeto, a não ser que um ajuste do móvel a suprima. Pega a
//!   ferragem cuja regra não se aplicou (o motor não a grava, para não sair ferragem sem furo)
//!   e a apagada por fora do motor. Uma colisão sem solução não entra aqui (a ferragem nem
//!   chega a ser prevista); ela aparece no `CH026` (ou no `CH020`, `CH021`, `CH022` quando um
//!   deles já mostra a mesma peça).

use std::collections::{BTreeMap, BTreeSet};

use modelo::{Alvo, Chapa, Chave, Id, Mudanca, Papel, RefObjeto, RegraFuracao};

use crate::geometria::ChapaNoEspaco;
use crate::regras::juncao_borda_face;

use super::achado::Codigo;
use super::saida::{Ocorrencias, Saida};
use super::texto::rotulo;
use super::vista::{Conferencia, Vista, chapa_com_medidas_validas};

/// Se a regra é de junção da caixa.
pub(super) const fn e_de_juncao(regra: &RegraFuracao) -> bool {
    matches!(
        regra,
        RegraFuracao::Minifix(_) | RegraFuracao::Cavilha(_) | RegraFuracao::ParafusoMontagem(_)
    )
}

/// Se a peça é estrutural da caixa (recebe ou chega numa junção da caixa).
fn e_estrutural(papel: &Papel) -> bool {
    matches!(
        papel,
        Papel::LateralEsquerda
            | Papel::LateralDireita
            | Papel::ReforcoDeCanto
            | Papel::Base
            | Papel::Tampo
            | Papel::TravessaFrontal
            | Papel::TravessaTraseira
            | Papel::Divisoria
            | Papel::PrateleiraFixa
    )
}

/// As junções estruturais entre as chapas gravadas do móvel, só pela geometria gravada: duas
/// chapas geradas estruturais (ver [`e_estrutural`]) com contato borda-face, a que recebe
/// primeiro. É o que o `CH020` confere no móvel de outra versão do motor, sem depender do
/// que o motor atual geraria.
fn juncoes_gravadas(vista: &Vista<'_>) -> BTreeSet<(Chave, Chave)> {
    let pecas: Vec<(&Chave, ChapaNoEspaco)> = vista
        .chapas
        .iter()
        .filter(|(_, c)| e_estrutural(&c.papel) && chapa_com_medidas_validas(c))
        .filter_map(|(_, c)| Some((c.chave()?, ChapaNoEspaco::de_chapa(c).ok()?)))
        .collect();
    let mut pares = BTreeSet::new();
    for (i, (ka, ga)) in pecas.iter().enumerate() {
        for (kb, gb) in pecas.iter().skip(i + 1) {
            if juncao_borda_face(ga, gb).is_ok() {
                pares.insert(((*ka).clone(), (*kb).clone()));
            } else if juncao_borda_face(gb, ga).is_ok() {
                pares.insert(((*kb).clone(), (*ka).clone()));
            }
        }
    }
    pares
}

pub(super) fn conferir(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let Some(receita) = vista.receita else {
        return;
    };
    let atual = receita.motor == conf.versao_motor;
    let previstas = vista.previsao_atual(conf.versao_motor);
    let juncoes = match (atual, previstas) {
        (true, Some(p)) => p.juncoes.clone(),
        // Móvel da versão atual que não foi gerado, ou alterado e não recalculado: o `CH026`
        // ou o `CH027` acusa.
        (true, None) => return,
        (false, _) => juncoes_gravadas(vista),
    };
    let por_chave: BTreeMap<&Chave, (Id<Chapa>, &Chapa)> = vista
        .chapas
        .iter()
        .filter_map(|(id, c)| c.chave().map(|k| (k, (*id, *c))))
        .collect();

    let mut sem_ferragem = Ocorrencias::default();
    for (a, b) in &juncoes {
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

    let Some(previstas) = previstas else {
        return;
    };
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
