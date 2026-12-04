//! O que as bandejas da direita mostram, calculado a partir do projeto e da seleção, **sem
//! tela**: o móvel selecionado, as chapas dele, a estrutura do ambiente.
//!
//! São funções puras (leem [`Projeto`] e [`Selecao`]); o programa só desenha o resultado.

use std::collections::BTreeMap;

use modelo::{Chapa, Id, Material, Movel, Projeto, TipoMaterial};

use crate::selecao::{Contexto, Item, Selecao};

/// O que está selecionado, em uma palavra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoSelecao {
    Nada,
    Movel,
    Chapa,
    Decoracao,
    /// Mais de um objeto.
    Varios,
}

/// Um material usado pelas chapas do móvel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaMaterial {
    pub nome: String,
    pub cor: Option<[u8; 3]>,
    /// Espessura em mm (um decimal só se houver), por exemplo `18 mm`.
    pub espessura: String,
}

/// Resumo da seleção para a bandeja "Móvel selecionado".
#[derive(Clone, Debug, PartialEq)]
pub struct ResumoSelecao {
    pub tipo: TipoSelecao,
    /// Nome do objeto (ou "N objetos selecionados").
    pub titulo: String,
    /// Selo ao lado do título: "Paramétrico", "Livre", "Chapa", "Decoração".
    pub selo: String,
    /// Largura, profundidade e altura do móvel em mm (no sistema do próprio móvel).
    pub dimensoes: Option<[f64; 3]>,
    pub materiais: Vec<LinhaMaterial>,
    /// Ajustes manuais guardados no móvel.
    pub ajustes_manuais: usize,
    /// Quantos objetos estão selecionados.
    pub quantidade: usize,
}

/// Uma linha da tabela "Chapas geradas".
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaChapa {
    pub nome: String,
    pub quantidade: usize,
    pub comprimento_mm: f64,
    pub largura_mm: f64,
}

/// O que é uma linha da estrutura do ambiente.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoLinha {
    Ambiente,
    /// Cabeçalho de grupo ("Móveis", "Decorações").
    Grupo,
    Movel,
    Decoracao,
}

/// Uma linha da árvore "Estrutura do ambiente".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaEstrutura {
    pub tipo: TipoLinha,
    pub texto: String,
    /// Número ou medida pequena ao lado do texto (por exemplo a quantidade do grupo).
    pub detalhe: String,
    /// 0 = ambiente, 1 = grupo, 2 = item.
    pub nivel: u8,
    pub selecionado: bool,
}

/// O móvel a que a seleção se refere: o selecionado, ou o dono da chapa selecionada. Só se a
/// seleção tem um único objeto (ou chapas de um mesmo móvel).
fn movel_da_selecao(projeto: &Projeto, selecao: &Selecao) -> Option<Id<Movel>> {
    let mut dono: Option<Id<Movel>> = None;
    for item in selecao.itens() {
        let este = match item {
            Item::Movel(m) => m,
            Item::Chapa(c) => projeto.obter(c)?.movel,
            Item::Decoracao(_) => return None,
        };
        match dono {
            None => dono = Some(este),
            Some(d) if d == este => {}
            Some(_) => return None,
        }
    }
    dono
}

fn espessura_em_texto(material: &Material) -> String {
    let mm = match material.tipo {
        TipoMaterial::Chapa { espessura, .. } | TipoMaterial::Fita { espessura, .. } => {
            espessura.mm()
        }
        TipoMaterial::Outro => return String::new(),
    };
    if (mm - mm.round()).abs() < 0.05 {
        format!("{} mm", mm.round())
    } else {
        format!("{mm:.1} mm").replace('.', ",")
    }
}

/// Largura × profundidade × altura do móvel, no sistema local dele: a caixa que envolve
/// todas as chapas. `None` se o móvel não tem chapas.
fn dimensoes_do_movel(projeto: &Projeto, movel: Id<Movel>) -> Option<[f64; 3]> {
    let mut min = [f64::MAX; 3];
    let mut max = [f64::MIN; 3];
    let mut algum = false;
    for (_, c) in projeto.chapas_do_movel(movel) {
        let (cc, l, e) = (c.comprimento.mm(), c.largura.mm(), c.espessura.mm());
        for x in [0.0, cc] {
            for y in [0.0, l] {
                for z in [0.0, e] {
                    let p = c.posicao.aplicar([x, y, z]);
                    for k in 0..3 {
                        min[k] = min[k].min(p[k]);
                        max[k] = max[k].max(p[k]);
                    }
                    algum = true;
                }
            }
        }
    }
    algum.then(|| [max[0] - min[0], max[1] - min[1], max[2] - min[2]])
}

/// Resumo da seleção atual.
pub fn resumo_da_selecao(projeto: &Projeto, selecao: &Selecao) -> ResumoSelecao {
    let vazio = |tipo, titulo: &str| ResumoSelecao {
        tipo,
        titulo: titulo.into(),
        selo: String::new(),
        dimensoes: None,
        materiais: Vec::new(),
        ajustes_manuais: 0,
        quantidade: selecao.len(),
    };
    if selecao.e_vazia() {
        return vazio(TipoSelecao::Nada, "Nada selecionado");
    }
    let Some(movel_id) = movel_da_selecao(projeto, selecao) else {
        if selecao.len() == 1
            && let Some(Item::Decoracao(d)) = selecao.itens().next()
            && let Some(o) = projeto.obter(d)
        {
            return ResumoSelecao {
                selo: "Decoração".into(),
                ..vazio(TipoSelecao::Decoracao, &o.nome)
            };
        }
        return vazio(
            TipoSelecao::Varios,
            &format!("{} objetos selecionados", selecao.len()),
        );
    };
    let Some(movel) = projeto.obter(movel_id) else {
        return vazio(TipoSelecao::Nada, "Nada selecionado");
    };
    let so_chapas = selecao.itens().all(|i| matches!(i, Item::Chapa(_)));
    if so_chapas && selecao.len() > 1 {
        return ResumoSelecao {
            selo: "Chapas".into(),
            ..vazio(
                TipoSelecao::Chapa,
                &format!("{} chapas de {}", selecao.len(), movel.nome),
            )
        };
    }
    let chapa_unica = match (so_chapas, selecao.itens().next()) {
        (true, Some(Item::Chapa(c))) => projeto.obter(c),
        _ => None,
    };
    if let Some(c) = chapa_unica {
        return ResumoSelecao {
            selo: "Chapa".into(),
            dimensoes: Some([c.comprimento.mm(), c.largura.mm(), c.espessura.mm()]),
            materiais: material_da_chapa(projeto, c).into_iter().collect(),
            ..vazio(TipoSelecao::Chapa, c.nome_exibido())
        };
    }
    // Um móvel inteiro (o selecionado, ou todas as chapas dele): materiais por uso.
    let mut usos: BTreeMap<Id<Material>, usize> = BTreeMap::new();
    for (_, c) in projeto.chapas_do_movel(movel_id) {
        *usos.entry(c.material).or_default() += 1;
    }
    let mut materiais: Vec<(usize, LinhaMaterial)> = usos
        .into_iter()
        .filter_map(|(id, n)| {
            projeto.obter(id).map(|m| {
                (
                    n,
                    LinhaMaterial {
                        nome: m.nome.clone(),
                        cor: m.cor,
                        espessura: espessura_em_texto(m),
                    },
                )
            })
        })
        .collect();
    materiais.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.nome.cmp(&b.1.nome)));
    ResumoSelecao {
        selo: if movel.receita.is_some() {
            "Paramétrico".into()
        } else {
            "Livre".into()
        },
        dimensoes: dimensoes_do_movel(projeto, movel_id),
        materiais: materiais.into_iter().map(|(_, m)| m).collect(),
        ajustes_manuais: movel.ajustes.len(),
        ..vazio(TipoSelecao::Movel, &movel.nome)
    }
}

fn material_da_chapa(projeto: &Projeto, c: &Chapa) -> Option<LinhaMaterial> {
    projeto.obter(c.material).map(|m| LinhaMaterial {
        nome: m.nome.clone(),
        cor: m.cor,
        espessura: espessura_em_texto(m),
    })
}

/// As chapas do móvel da seleção, agrupadas por nome e medida. Vazio sem seleção, ou se a
/// seleção não é de um móvel só.
pub fn chapas_do_selecionado(projeto: &Projeto, selecao: &Selecao) -> Vec<LinhaChapa> {
    let Some(movel) = movel_da_selecao(projeto, selecao) else {
        return Vec::new();
    };
    // Chave: nome e medidas em décimos de mm (a mesma peça com o mesmo corte soma).
    let mut grupos: BTreeMap<(String, i64, i64), LinhaChapa> = BTreeMap::new();
    for (_, c) in projeto.chapas_do_movel(movel) {
        let chave = (
            c.nome_exibido().to_string(),
            (c.comprimento.mm() * 10.0).round() as i64,
            (c.largura.mm() * 10.0).round() as i64,
        );
        grupos
            .entry(chave)
            .and_modify(|l| l.quantidade += 1)
            .or_insert_with(|| LinhaChapa {
                nome: c.nome_exibido().to_string(),
                quantidade: 1,
                comprimento_mm: c.comprimento.mm(),
                largura_mm: c.largura.mm(),
            });
    }
    grupos.into_values().collect()
}

/// A árvore "Estrutura do ambiente": cada ambiente (por ordem) com os móveis e as
/// decorações dele, em ordem alfabética.
pub fn estrutura(projeto: &Projeto, selecao: &Selecao) -> Vec<LinhaEstrutura> {
    let mut ambientes: Vec<_> = projeto.ambientes().iter().collect();
    ambientes.sort_by(|a, b| {
        a.1.ordem
            .cmp(&b.1.ordem)
            .then_with(|| a.1.nome.cmp(&b.1.nome))
    });
    let mut linhas = Vec::new();
    for (id_amb, amb) in ambientes {
        linhas.push(LinhaEstrutura {
            tipo: TipoLinha::Ambiente,
            texto: amb.nome.clone(),
            detalhe: String::new(),
            nivel: 0,
            selecionado: false,
        });
        let mut moveis: Vec<_> = projeto
            .moveis()
            .iter()
            .filter(|(_, m)| m.ambiente == id_amb)
            .collect();
        moveis.sort_by(|a, b| a.1.nome.cmp(&b.1.nome));
        let mut decoracoes: Vec<_> = projeto
            .malhas()
            .iter()
            .filter(|(_, o)| o.ambiente == id_amb)
            .collect();
        decoracoes.sort_by(|a, b| a.1.nome.cmp(&b.1.nome));
        // O móvel está "selecionado" também quando só uma chapa dele está (dentro do móvel).
        let movel_ativo = match selecao.contexto() {
            Contexto::Movel(m) => Some(m),
            Contexto::Raiz => None,
        };
        let grupo = |texto: &str, n: usize| LinhaEstrutura {
            tipo: TipoLinha::Grupo,
            texto: texto.into(),
            detalhe: n.to_string(),
            nivel: 1,
            selecionado: false,
        };
        if !moveis.is_empty() {
            linhas.push(grupo("Móveis", moveis.len()));
            for (id, m) in moveis {
                linhas.push(LinhaEstrutura {
                    tipo: TipoLinha::Movel,
                    texto: m.nome.clone(),
                    detalhe: String::new(),
                    nivel: 2,
                    selecionado: selecao.contem(Item::Movel(id)) || movel_ativo == Some(id),
                });
            }
        }
        if !decoracoes.is_empty() {
            linhas.push(grupo("Decorações", decoracoes.len()));
            for (id, o) in decoracoes {
                linhas.push(LinhaEstrutura {
                    tipo: TipoLinha::Decoracao,
                    texto: o.nome.clone(),
                    detalhe: String::new(),
                    nivel: 2,
                    selecionado: selecao.contem(Item::Decoracao(id)),
                });
            }
        }
    }
    linhas
}
