//! O que as bandejas da direita mostram, calculado a partir do projeto e da seleção, **sem
//! tela**: o móvel selecionado, as chapas dele, a estrutura do ambiente.
//!
//! São funções puras (leem [`Projeto`] e [`Selecao`]); o programa só desenha o resultado.

use std::collections::BTreeMap;

use modelo::{
    Chapa, Id, Material, Movel, ObjetoLivre, ObjetoMalha, Papel, Projeto, TipoMaterial, Veio,
};

use crate::selecao::{Contexto, Item, Selecao};

/// O que está selecionado, em uma palavra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoSelecao {
    Nada,
    Movel,
    Chapa,
    Decoracao,
    /// Um objeto de modelo livre (o painel é o da decoração: posição, giro e medidas da caixa).
    ModeloLivre,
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
    /// Só numa decoração selecionada com modelo, ou num modelo livre: X, Y e altura da base (mm) e o
    /// giro em Z (graus), como o painel mostra (ver [`crate::Sessao::posicao_da_decoracao`]).
    pub posicao_da_decoracao: Option<(f64, f64, f64, f64)>,
    /// Texto de rodapé/tooltip quando um bloco isolado em quarentena está selecionado.
    pub aviso_quarentena: Option<String>,
}

/// Uma linha da tabela "Chapas geradas".
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaChapa {
    /// Nome-base: "Lateral" reúne a lateral esquerda e a direita.
    pub nome: String,
    pub quantidade: usize,
    /// Corte. Com veio indiferente o comprimento é o maior lado (a peça pode girar no plano de
    /// corte); com veio definido ele segue o da chapa e pode ser menor que a largura.
    pub comprimento_mm: f64,
    pub largura_mm: f64,
    /// Nome do material das chapas da linha.
    pub material: String,
    /// A chapa tem veio definido. **Convenção:** com veio, o comprimento da linha é sempre o
    /// lado do veio (a primeira medida de "C × L"), mesmo quando é o menor; uma chapa de veio
    /// na largura entra com as medidas trocadas e soma com a mesma peça de veio no comprimento.
    /// Sem veio (indiferente), o comprimento é o maior lado. O rótulo só traz "com veio" quando
    /// existe a mesma linha sem veio.
    pub com_veio: bool,
    /// Outra linha tem o mesmo nome e corte em material diferente: o rótulo traz o material.
    pub mostrar_material: bool,
    /// Outra linha tem o mesmo nome, corte e material, mas só uma tem veio: o rótulo traz "com
    /// veio".
    pub mostrar_veio: bool,
    pub espessura_mm: f64,
    /// A espessura é a do corpo do móvel (a mais comum entre as chapas dele).
    pub espessura_do_corpo: bool,
}

impl LinhaChapa {
    /// O nome para a tabela: a espessura vem junto só quando difere da do corpo ("Fundo 6 mm") e
    /// o material, só quando outra linha de mesmo nome e corte é de outro material
    /// ("Porta · MDF Madeirado"); "com veio" só quando outra linha igual não tem veio.
    pub fn rotulo(&self) -> String {
        let mut texto = if self.espessura_do_corpo {
            self.nome.clone()
        } else {
            format!("{} {} mm", self.nome, texto_mm(self.espessura_mm))
        };
        if self.mostrar_material && !self.material.is_empty() {
            texto.push_str(" · ");
            texto.push_str(&self.material);
        }
        if self.mostrar_veio && self.com_veio {
            texto.push_str(" · com veio");
        }
        texto
    }
}

fn texto_mm(mm: f64) -> String {
    if (mm - mm.round()).abs() < 0.05 {
        format!("{}", mm.round())
    } else {
        format!("{mm:.1}").replace('.', ",")
    }
}

/// O que é uma linha da estrutura do ambiente.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoLinha {
    Ambiente,
    /// Cabeçalho de grupo ("Móveis", "Decorações").
    Grupo,
    Movel,
    Decoracao,
    ModeloLivre,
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
            Item::Decoracao(_)
            | Item::ModeloLivre(_)
            | Item::Luminaria(_)
            | Item::Pilar(_)
            | Item::Viga(_)
            | Item::Laje(_)
            | Item::Parede(_)
            | Item::Abertura(_)
            | Item::Escada(_)
            | Item::Ponto(_)
            | Item::Eletroduto(_)
            | Item::Cobertura(_) => return None,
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

/// Resumo da seleção atual, sem a posição das decorações (o painel de decoração fica desligado).
pub fn resumo_da_selecao(projeto: &Projeto, selecao: &Selecao) -> ResumoSelecao {
    resumo_da_selecao_com(projeto, selecao, |_| None, |_| None)
}

/// Resumo da seleção atual. `posicao_da_decoracao` dá a posição de uma decoração para o painel
/// (a sessão sabe, pois a cena importada é dela); o resumo a leva só quando a decoração é a única
/// selecionada. `do_modelo_livre` dá, para um modelo livre, as medidas da caixa em mm e a posição do
/// painel (a sessão sabe, pela malha que tem dele).
pub fn resumo_da_selecao_com(
    projeto: &Projeto,
    selecao: &Selecao,
    posicao_da_decoracao: impl Fn(Id<ObjetoMalha>) -> Option<(f64, f64, f64, f64)>,
    do_modelo_livre: impl Fn(Id<ObjetoLivre>) -> Option<([f64; 3], (f64, f64, f64, f64))>,
) -> ResumoSelecao {
    let vazio = |tipo, titulo: &str| ResumoSelecao {
        tipo,
        titulo: titulo.into(),
        selo: String::new(),
        dimensoes: None,
        materiais: Vec::new(),
        ajustes_manuais: 0,
        quantidade: selecao.len(),
        posicao_da_decoracao: None,
        aviso_quarentena: None,
    };
    if selecao.e_vazia() {
        return vazio(TipoSelecao::Nada, "Nada selecionado");
    }
    let Some(movel_id) = movel_da_selecao(projeto, selecao) else {
        if selecao.len() == 1 {
            match selecao.itens().next() {
                Some(Item::Luminaria(_)) => {
                    return ResumoSelecao {
                        selo: "Luminária".into(),
                        ..vazio(TipoSelecao::Decoracao, "Luminária")
                    };
                }
                Some(Item::Decoracao(d)) if projeto.obter(d).is_some() => {
                    let o = projeto.obter(d).expect("verificado");
                    return ResumoSelecao {
                        selo: if o.tem_quarentena() {
                            "Isolado"
                        } else {
                            "Decoração"
                        }
                        .into(),
                        posicao_da_decoracao: posicao_da_decoracao(d),
                        ..vazio(TipoSelecao::Decoracao, &o.nome)
                    };
                }
                Some(Item::ModeloLivre(m)) if projeto.modelos_livres().obter(m).is_some() => {
                    let o = projeto.modelos_livres().obter(m).expect("verificado");
                    let (medidas, posicao) = do_modelo_livre(m).unzip();
                    return ResumoSelecao {
                        selo: "Modelo livre".into(),
                        dimensoes: medidas,
                        posicao_da_decoracao: posicao,
                        ..vazio(TipoSelecao::ModeloLivre, &o.nome)
                    };
                }
                Some(Item::Pilar(p)) if projeto.obter(p).is_some() => {
                    let o = projeto.obter(p).expect("verificado");
                    return ResumoSelecao {
                        selo: "Pilar".into(),
                        ..vazio(TipoSelecao::Varios, &o.nome)
                    };
                }
                Some(Item::Viga(v)) if projeto.obter(v).is_some() => {
                    let o = projeto.obter(v).expect("verificado");
                    return ResumoSelecao {
                        selo: "Viga".into(),
                        ..vazio(TipoSelecao::Varios, &o.nome)
                    };
                }
                Some(Item::Laje(l)) if projeto.obter(l).is_some() => {
                    let o = projeto.obter(l).expect("verificado");
                    return ResumoSelecao {
                        selo: "Laje".into(),
                        ..vazio(TipoSelecao::Varios, &o.nome)
                    };
                }
                Some(Item::Parede(p)) if projeto.obter(p).is_some() => {
                    return ResumoSelecao {
                        selo: "Parede".into(),
                        ..vazio(TipoSelecao::Varios, "Parede")
                    };
                }
                // Porta ou janela (M4 da revisão do PR 8): clicar na esquadria não diz "1 objetos selecionados".
                Some(Item::Abertura(a)) if projeto.aberturas().obter(a).is_some() => {
                    let ab = projeto.aberturas().obter(a).expect("verificado");
                    let nome = match ab.tipo {
                        modelo::TipoAbertura::Porta => "Porta",
                        modelo::TipoAbertura::Janela => "Janela",
                        _ => "Vão",
                    };
                    let espessura = projeto.obter(ab.parede).map_or(0.0, |p| p.espessura);
                    return ResumoSelecao {
                        selo: nome.into(),
                        dimensoes: Some([ab.largura, espessura, ab.altura]),
                        ..vazio(TipoSelecao::Varios, nome)
                    };
                }
                _ => {}
            }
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

/// As chapas do móvel da seleção, agrupadas por nome-base, material, espessura, veio e corte (a
/// mesma peça com o mesmo corte soma; peças de material ou espessura diferentes ficam em
/// linhas separadas). Só chapas de veio indiferente têm o corte girado para comprimento maior
/// ou igual à largura; com veio definido a medida não é girada para ficar a maior, porque isso
/// trocaria a direção do veio: o comprimento é sempre o lado do veio (a chapa de veio na
/// largura entra com as medidas trocadas, e as duas formas da mesma peça somam). Vazio sem seleção, ou se a seleção não é de um móvel só.
pub fn chapas_do_selecionado(projeto: &Projeto, selecao: &Selecao) -> Vec<LinhaChapa> {
    let Some(movel) = movel_da_selecao(projeto, selecao) else {
        return Vec::new();
    };
    let decimos = |mm: f64| (mm * 10.0).round() as i64;
    // A espessura do corpo: a que mais chapas têm (em empate, a maior).
    let mut por_espessura: BTreeMap<i64, usize> = BTreeMap::new();
    for (_, c) in projeto.chapas_do_movel(movel) {
        *por_espessura.entry(decimos(c.espessura.mm())).or_default() += 1;
    }
    let corpo = por_espessura
        .iter()
        .max_by_key(|(espessura, n)| (**n, **espessura))
        .map(|(espessura, _)| *espessura);
    // Chave: nome-base, material, espessura, veio e corte, em décimos de mm.
    type Chave = (String, Id<Material>, i64, u8, i64, i64);
    let mut grupos: BTreeMap<Chave, LinhaChapa> = BTreeMap::new();
    for (_, c) in projeto.chapas_do_movel(movel) {
        let nome = nome_base(c);
        // Só o veio indiferente deixa girar o corte para o maior lado ser o comprimento. Com veio
        // definido o comprimento é o lado do veio: o veio na largura troca as medidas.
        let (maior, menor) = match c.veio {
            Veio::Comprimento => (c.comprimento.mm(), c.largura.mm()),
            Veio::Largura => (c.largura.mm(), c.comprimento.mm()),
            Veio::Indiferente if c.comprimento.mm() >= c.largura.mm() => {
                (c.comprimento.mm(), c.largura.mm())
            }
            Veio::Indiferente => (c.largura.mm(), c.comprimento.mm()),
        };
        let veio = u8::from(c.veio == Veio::Indiferente);
        let espessura = decimos(c.espessura.mm());
        let chave = (
            nome.clone(),
            c.material,
            espessura,
            veio,
            decimos(maior),
            decimos(menor),
        );
        grupos
            .entry(chave)
            .and_modify(|l| l.quantidade += 1)
            .or_insert_with(|| LinhaChapa {
                nome,
                quantidade: 1,
                comprimento_mm: maior,
                largura_mm: menor,
                material: projeto
                    .obter(c.material)
                    .map(|m| m.nome.clone())
                    .unwrap_or_default(),
                com_veio: c.veio != Veio::Indiferente,
                mostrar_material: false,
                mostrar_veio: false,
                espessura_mm: c.espessura.mm(),
                espessura_do_corpo: corpo == Some(espessura),
            });
    }
    let mut linhas: Vec<LinhaChapa> = grupos.into_values().collect();
    // Mesmo nome e corte em materiais diferentes: o rótulo precisa dizer qual é qual.
    let materiais_por_corte = |l: &LinhaChapa, outras: &[LinhaChapa]| {
        outras.iter().any(|o| {
            o.nome == l.nome
                && decimos(o.comprimento_mm) == decimos(l.comprimento_mm)
                && decimos(o.largura_mm) == decimos(l.largura_mm)
                && o.material != l.material
        })
    };
    // Com veio e sem veio no mesmo nome, corte e material: o rótulo precisa dizer qual é qual.
    let veios_por_corte = |l: &LinhaChapa, outras: &[LinhaChapa]| {
        outras.iter().any(|o| {
            o.nome == l.nome
                && decimos(o.comprimento_mm) == decimos(l.comprimento_mm)
                && decimos(o.largura_mm) == decimos(l.largura_mm)
                && o.material == l.material
                && o.com_veio != l.com_veio
        })
    };
    let marcas: Vec<(bool, bool)> = linhas
        .iter()
        .map(|l| (materiais_por_corte(l, &linhas), veios_por_corte(l, &linhas)))
        .collect();
    for (l, (material, veio)) in linhas.iter_mut().zip(marcas) {
        l.mostrar_material = material;
        l.mostrar_veio = veio;
    }
    linhas
}

/// O nome da chapa na tabela: as duas laterais (sem nome dado pelo usuário) viram "Lateral".
fn nome_base(c: &Chapa) -> String {
    match (&c.nome, &c.papel) {
        (None, Papel::LateralEsquerda | Papel::LateralDireita) => "Lateral".into(),
        _ => c.nome_exibido().to_string(),
    }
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
        let mut livres: Vec<_> = projeto
            .modelos_livres()
            .iter()
            .filter(|(_, o)| o.ambiente == id_amb)
            .collect();
        livres.sort_by(|a, b| a.1.nome.cmp(&b.1.nome));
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
                    detalhe: if o.em_quarentena() {
                        "Isolado".into()
                    } else {
                        String::new()
                    },
                    nivel: 2,
                    selecionado: selecao.contem(Item::Decoracao(id)),
                });
            }
        }
        if !livres.is_empty() {
            linhas.push(grupo("Modelos livres", livres.len()));
            for (id, o) in livres {
                linhas.push(LinhaEstrutura {
                    tipo: TipoLinha::ModeloLivre,
                    texto: o.nome.clone(),
                    detalhe: String::new(),
                    nivel: 2,
                    selecionado: selecao.contem(Item::ModeloLivre(id)),
                });
            }
        }
    }
    linhas
}
