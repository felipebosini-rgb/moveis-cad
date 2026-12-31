//! "A conferência roda só sobre o que mudou": quais móveis um registro de transação afeta.

use std::collections::BTreeSet;

use modelo::{Alteracao, Chapa, FerragemAplicada, Id, Movel, Projeto, RefObjeto, Registro};

use super::uso::{itens_usados, materiais_usados};

/// Os móveis que existem em `projeto_depois` e cujas verificações podem ter mudado por causa
/// do `registro` (a transação que levou o projeto ao estado atual). A interface chama
/// [`verificar_moveis_com`](super::verificar_moveis_com) só com eles.
///
/// Regras:
///
/// - **Móvel** alterado: ele mesmo.
/// - **Chapa** alterada, inserida ou removida: o móvel dela (antes e depois), e os móveis das
///   ferragens que unem essa chapa (a ferragem pode ser de outro móvel).
/// - **Ferragem aplicada** alterada, inserida ou removida: o móvel dela (antes e depois) e os
///   móveis das chapas que ela uniu (antes e depois).
/// - **Material** alterado: os móveis que o usam (chapas, fitas, receita, ajustes).
/// - **Item de ferragem** alterado: os móveis que o usam (ferragens aplicadas, receita,
///   ajustes) e os móveis das chapas que as ferragens desse item unem (uma dobradiça de outro
///   móvel presa à porta muda o `CH012` da porta).
/// - **Aviso aceito** inserido, alterado ou removido: os móveis das peças que ele cita.
/// - Nível, ambiente, parede, abertura, cômodo, piso, forro, malha, desenho, cena, etiqueta,
///   recurso, vista, prancha, dados gerais e tabelas da ponte com o arquiteto não entram nas verificações e não afetam móvel nenhum.
///
/// Móvel que o registro removeu não aparece (não existe mais); o móvel que perdeu uma chapa
/// aparece pela chapa removida.
pub fn moveis_afetados(projeto_depois: &Projeto, registro: &Registro) -> BTreeSet<Id<Movel>> {
    let mut afetados: BTreeSet<Id<Movel>> = BTreeSet::new();
    for alteracao in &registro.alteracoes {
        match alteracao {
            Alteracao::Moveis(e) => {
                afetados.insert(e.id);
            }
            Alteracao::Chapas(e) => {
                afetados.extend(e.antes.iter().chain(e.depois.iter()).map(|c| c.movel));
                afetados.extend(moveis_das_ferragens_da_chapa(projeto_depois, e.id));
            }
            Alteracao::Ferragens(e) => {
                for f in e.antes.iter().chain(e.depois.iter()) {
                    afetados.insert(f.movel);
                    for chapa in &f.chapas {
                        afetados.extend(movel_da_chapa(projeto_depois, *chapa));
                    }
                }
            }
            Alteracao::Materiais(e) => {
                for (id, movel) in projeto_depois.moveis().iter() {
                    if materiais_usados(projeto_depois, id, movel).contains(&e.id) {
                        afetados.insert(id);
                    }
                }
            }
            Alteracao::ItensFerragem(e) => {
                for (id, movel) in projeto_depois.moveis().iter() {
                    if itens_usados(projeto_depois, id, movel).contains(&e.id) {
                        afetados.insert(id);
                    }
                }
                // A ferragem de um móvel pode unir chapas de outro (a dobradiça de um móvel
                // presa à porta de outro): o móvel das chapas também muda de verificação.
                for (_, f) in projeto_depois.ferragens().iter() {
                    if f.item == e.id {
                        for chapa in &f.chapas {
                            afetados.extend(movel_da_chapa(projeto_depois, *chapa));
                        }
                    }
                }
            }
            Alteracao::AvisosAceitos(e) => {
                for aviso in e.antes.iter().chain(e.depois.iter()) {
                    for objeto in &aviso.objetos {
                        afetados.extend(movel_do_objeto(projeto_depois, *objeto));
                    }
                }
            }
            Alteracao::Meta { .. }
            | Alteracao::Niveis(_)
            | Alteracao::Ambientes(_)
            | Alteracao::Paredes(_)
            | Alteracao::Aberturas(_)
            | Alteracao::Comodos(_)
            | Alteracao::Pisos(_)
            | Alteracao::Forros(_)
            | Alteracao::Pilares(_)
            | Alteracao::Vigas(_)
            | Alteracao::Lajes(_)
            | Alteracao::Malhas(_)
            | Alteracao::Desenhos(_)
            | Alteracao::DiferencaDesenho(_)
            | Alteracao::ModelosLivres(_)
            | Alteracao::DiferencaModeloLivre(_)
            | Alteracao::Cenas(_)
            | Alteracao::Etiquetas(_)
            | Alteracao::Recursos(_)
            | Alteracao::Vistas(_)
            | Alteracao::Coberturas(_)
            | Alteracao::Escadas(_)
            | Alteracao::Pontos(_)
            | Alteracao::Eletrodutos(_)
            | Alteracao::Pranchas(_)
            | Alteracao::Remessas(_)
            | Alteracao::ItensDaPonte(_)
            | Alteracao::JustificativasDaPonte(_)
            | Alteracao::AprovacoesDaPonte(_) => {}
        }
    }
    afetados.retain(|id| projeto_depois.moveis().contem(*id));
    afetados
}

fn movel_da_chapa(projeto: &Projeto, chapa: Id<Chapa>) -> Option<Id<Movel>> {
    projeto.chapas().obter(chapa).map(|c| c.movel)
}

fn moveis_das_ferragens_da_chapa(
    projeto: &Projeto,
    chapa: Id<Chapa>,
) -> impl Iterator<Item = Id<Movel>> + '_ {
    projeto
        .ferragens()
        .iter()
        .filter(move |(_, f): &(Id<FerragemAplicada>, &FerragemAplicada)| f.chapas.contains(&chapa))
        .map(|(_, f)| f.movel)
}

fn movel_do_objeto(projeto: &Projeto, objeto: RefObjeto) -> Option<Id<Movel>> {
    match objeto {
        RefObjeto::Movel(id) => Some(id),
        RefObjeto::Chapa(id) => movel_da_chapa(projeto, id),
        RefObjeto::Ferragem(id) => projeto.ferragens().obter(id).map(|f| f.movel),
    }
}
