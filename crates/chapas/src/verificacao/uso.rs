//! Que materiais e itens de ferragem cada móvel usa (para a informação de revisão antiga e
//! para saber quais móveis um material ou item alterado afeta).

use std::collections::BTreeSet;

use modelo::{Conteudo, Id, Item, ItemFerragem, Material, Movel, Mudanca, Projeto, Vao};

/// Materiais (chapas e fitas) usados pelas chapas do móvel, pela receita e pelos ajustes.
pub(super) fn materiais_usados(
    projeto: &Projeto,
    id: Id<Movel>,
    movel: &Movel,
) -> BTreeSet<Id<Material>> {
    let mut usados = BTreeSet::new();
    for (_, chapa) in projeto.chapas_do_movel(id) {
        usados.insert(chapa.material);
        usados.extend(chapa.fitas.iter().filter_map(|(_, fita)| fita));
    }
    if let Some(receita) = &movel.receita {
        for trecho in &receita.trechos {
            let c = &trecho.caixa;
            usados.extend([c.material_caixa, c.material_fundo, c.material_frente]);
            usados.extend(c.material_fita_caixa);
            usados.extend(c.material_fita_frente);
            materiais_do_vao(&trecho.interior, &mut usados);
        }
    }
    for ajuste in &movel.ajustes {
        match &ajuste.mudanca {
            Mudanca::Material(m) => {
                usados.insert(*m);
            }
            Mudanca::Fita { fita: Some(f), .. } => {
                usados.insert(*f);
            }
            _ => {}
        }
    }
    usados
}

/// Materiais que os gaveteiros do vão sobrescrevem (caixa e fundo das gavetas).
fn materiais_do_vao(vao: &Vao, usados: &mut BTreeSet<Id<Material>>) {
    match &vao.conteudo {
        Conteudo::Livre(itens) => {
            for item in itens {
                if let Item::Gaveteiro { construcao, .. } = item {
                    usados.extend(construcao.material_caixa);
                    usados.extend(construcao.material_fundo);
                }
            }
        }
        Conteudo::Dividido { partes, .. } => {
            for parte in partes {
                materiais_do_vao(&parte.vao, usados);
            }
        }
    }
}

/// Itens de ferragem que um móvel usa: os das ferragens aplicadas, inclusive as ferragens manuais
/// do móvel (aplicadas à mão, fora da receita), e os da receita (frentes, vãos e padrão) e dos
/// ajustes.
pub fn itens_usados(projeto: &Projeto, id: Id<Movel>, movel: &Movel) -> BTreeSet<Id<ItemFerragem>> {
    let mut usados: BTreeSet<Id<ItemFerragem>> = projeto
        .ferragens_do_movel(id)
        .map(|(_, f)| f.item)
        .collect();
    if let Some(receita) = &movel.receita {
        for trecho in &receita.trechos {
            for frente in &trecho.frentes {
                usados.extend(frente.dobradica);
                usados.extend(frente.puxador);
                usados.extend(frente.pistao);
                usados.extend(frente.ligacao);
                if let Some(correr) = &frente.correr {
                    usados.extend(correr.trilho);
                    usados.extend(correr.roldanas);
                }
            }
            itens_do_vao(&trecho.interior, &mut usados);
        }
        let p = &receita.padrao.itens;
        usados.extend(p.minifix);
        usados.extend(p.cavilha);
        usados.extend(p.parafuso);
        usados.extend(p.suporte_prateleira);
        usados.extend(p.tubo_cabideiro);
        usados.extend(p.suporte_cabideiro);
    }
    for ajuste in &movel.ajustes {
        if let Mudanca::TrocarItem(item) = &ajuste.mudanca {
            usados.insert(*item);
        }
    }
    usados
}

fn itens_do_vao(vao: &Vao, usados: &mut BTreeSet<Id<ItemFerragem>>) {
    match &vao.conteudo {
        Conteudo::Livre(itens) => {
            for item in itens {
                match item {
                    Item::Gaveteiro {
                        corredica, puxador, ..
                    } => {
                        usados.insert(*corredica);
                        usados.extend(*puxador);
                    }
                    Item::Cabideiro { tubo, suporte, .. } => {
                        usados.insert(*tubo);
                        usados.extend(*suporte);
                    }
                    Item::FerragemDeCanto { item, .. } => {
                        usados.insert(*item);
                    }
                    Item::PrateleiraFixa { .. } | Item::PrateleirasRegulaveis { .. } => {}
                }
            }
        }
        Conteudo::Dividido { partes, .. } => {
            for parte in partes {
                itens_do_vao(&parte.vao, usados);
            }
        }
    }
}
