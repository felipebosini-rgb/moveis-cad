//! Atualizar as ferragens do projeto pelo catálogo da empresa. Cada cópia do projeto com o código de
//! um item do catálogo recebe o item de agora. Quando a regra de furação muda, os móveis que usam a
//! ferragem são recalculados pelo motor, e a conferência da furação fica como o item novo pede.
//!
//! Uma conta só ([`atualizar_no`]): a prévia ([`Sessao::ensaiar_atualizacao_das_ferragens`]) roda
//! num clone do projeto e devolve o [`EnsaioDaAtualizacao`]; o comando
//! ([`Sessao::atualizar_ferragens`]) roda no projeto e recusa se o ensaio dele não for o que a
//! pessoa viu. Um passo só de desfazer. Falhou, o projeto fica como estava.
//!
//! As conferências de gaveteiro, de cabideiro e de pendência nova do correr (`conferir_gaveteiro`,
//! `conferir_cabideiro` e `conferir_pendencia_nova_do_correr`) não são chamadas aqui, de propósito:
//! elas julgam uma edição que a pessoa fez no móvel. Aqui a ferragem mudou no catálogo e o motor
//! refaz o móvel; o que o motor não consegue refazer recusa tudo (ver [`recalcular_e_conferir`]).

use std::collections::{BTreeMap, BTreeSet};

use catalogo::{CatalogoDaEmpresa, MudancaDaFicha, mudancas_do_item};
use chapas::{CodigoPendencia, Geracao, IdsAleatorios, Pendencia, ResumoGeracao};
use modelo::{
    Chapa, Conferencia, FerragemAplicada, Id, ItemFerragem, Movel, Origem, OrigemUsinagem, Projeto,
    Registro, RegraFuracao,
};

use super::Sessao;
use super::movel::{ajuste_manual_que_nao_cabe_mais, simular_no};
use crate::movel::ErroEdicao;

/// Quais ferragens a atualização leva.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AlvoDaAtualizacao {
    /// Todas as ferragens do projeto. Uma revisão menor no catálogo não é levada (fica de fora).
    Todas,
    /// Só as cópias deste código. A pessoa escolheu esta ferragem, então a revisão menor não impede.
    Uma(String),
}

/// Por que uma cópia do projeto não é atualizada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MotivoDeFora {
    /// O código não existe mais no catálogo.
    ForaDoCatalogo,
    /// O catálogo tem uma revisão menor que a do projeto, com mudança de ficha (só com `Todas`).
    RevisaoMaisNovaNoProjeto { projeto: u32, catalogo: u32 },
    /// O catálogo trocou o modelo de regra (ou o tipo da ferragem de canto).
    OutroModelo,
    /// Um móvel que usa a ferragem não tem receita: o motor não refaz os furos dele.
    MovelLivre(String),
    /// Um móvel que usa a ferragem tem receita de uma versão do motor mais nova que a do programa.
    MotorMaisNovo(String),
}

/// Uma cópia do projeto que muda. Vem uma por cópia, na ordem (código, id).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FerragemAtualizada {
    /// Código e nome, do catálogo.
    pub codigo: String,
    pub nome: String,
    pub revisao_antes: u32,
    pub revisao_depois: u32,
    /// O que muda na ficha. Vazia quando só mudam a revisão ou a conferência.
    pub mudancas: Vec<MudancaDaFicha>,
    pub conferida_antes: bool,
    pub conferida_depois: bool,
    /// A ferragem fura peça (ver `catalogo::fura`), pela regra do item do catálogo.
    pub fura: bool,
}

/// Uma cópia do projeto que não é atualizada, e o porquê. O nome é o da cópia.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FerragemDeFora {
    pub codigo: String,
    pub nome: String,
    pub motivo: MotivoDeFora,
    /// A ferragem fura peça, pela regra do item do catálogo; sem item no catálogo, pela da cópia.
    pub fura: bool,
}

/// O que muda num móvel recalculado. Um por móvel, na ordem do id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MovelAtualizado {
    pub nome: String,
    /// A receita de antes tinha uma versão do motor menor que a do programa.
    pub motor_anterior: bool,
    /// Chapas que continuam e cuja medida (comprimento, largura ou espessura) mudou.
    pub chapas_de_outra_medida: usize,
    /// Chapas que continuam e cuja furação mudou. Uma chapa pode contar nas duas.
    pub chapas_de_outra_furacao: usize,
    pub chapas_novas: usize,
    pub chapas_removidas: usize,
    pub ferragens_novas: usize,
    pub ferragens_removidas: usize,
    /// Ferragens que continuam e cujo comprimento nominal mudou.
    pub ferragens_de_outro_comprimento: usize,
    pub manuais_removidos: usize,
    pub avisos_aceitos_removidos: usize,
    /// Ajustes feitos à mão que deixam de valer: a peça ou a ferragem deles não existe mais. Os que
    /// já eram órfãos antes da troca não contam.
    pub ajustes_sem_efeito: usize,
    /// Mensagens das pendências que o recálculo traz e o móvel de antes não tinha. Sem as de
    /// ferragem posta à mão sem furo: a mensagem delas traz o identificador interno.
    pub pendencias_novas: Vec<String>,
}

/// A prévia: o que a atualização faria, sem mudar o projeto.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EnsaioDaAtualizacao {
    pub ferragens: Vec<FerragemAtualizada>,
    pub de_fora: Vec<FerragemDeFora>,
    pub moveis: Vec<MovelAtualizado>,
}

/// Uma cópia que muda: o id dela no projeto e a de depois.
struct Troca {
    id: Id<ItemFerragem>,
    depois: ItemFerragem,
}

/// O que a conta decide antes de mudar qualquer coisa.
#[derive(Default)]
struct Planejado {
    ensaio: EnsaioDaAtualizacao,
    trocas: Vec<Troca>,
    /// Os móveis a recalcular: os que usam a ferragem das cópias cuja regra muda.
    moveis: BTreeSet<Id<Movel>>,
}

/// Um móvel como estava antes da troca: o móvel, o que o motor gerava e as chapas e ferragens dele.
struct MovelAntes {
    movel: Movel,
    geracao: Option<Geracao>,
    chapas: BTreeMap<Id<Chapa>, Chapa>,
    ferragens: BTreeMap<Id<FerragemAplicada>, FerragemAplicada>,
}

/// A conta inteira. Muda `projeto` quando há o que mudar e devolve o registro (um passo só) junto
/// com o ensaio. `None` = nada a mudar, e o projeto fica igual. Se falhar, o projeto fica como estava.
fn atualizar_no(
    projeto: &mut Projeto,
    catalogo: &CatalogoDaEmpresa,
    alvo: &AlvoDaAtualizacao,
) -> Result<(EnsaioDaAtualizacao, Option<Registro>), ErroEdicao> {
    let Planejado {
        mut ensaio,
        trocas,
        moveis,
    } = planejar(projeto, catalogo, alvo);
    if trocas.is_empty() {
        return Ok((ensaio, None));
    }
    // O "antes" dos móveis sai de antes da troca: depois dela, o motor geraria a regra nova.
    let antes = antes_dos_moveis(projeto, &moveis);
    let manuais = manuais_com_furo(projeto, &moveis);
    let nome = nome_do_passo(alvo, &trocas);
    let mut registro = aplicar_ferragens(projeto, &trocas, &nome)?;
    match recalcular_e_conferir(projeto, &mut registro, &antes, &manuais) {
        Ok(resumos) => {
            ensaio.moveis = resumos;
            Ok((ensaio, Some(registro)))
        }
        Err(e) => {
            desfazer_o_feito(projeto, &registro);
            Err(e)
        }
    }
}

/// Desfaz, pelo inverso, o que a atualização já aplicou ao projeto e não vai levar adiante (recusa
/// ou falha depois). O inverso de um passo que o projeto aceitou tem de conferir.
fn desfazer_o_feito(projeto: &mut Projeto, registro: &Registro) {
    let desfeito = projeto.aplicar(&registro.inverso());
    debug_assert!(
        desfeito.is_ok(),
        "o inverso de um passo recusado não confere"
    );
}

/// O que a atualização faria, sem mudar nada.
fn planejar(
    projeto: &Projeto,
    catalogo: &CatalogoDaEmpresa,
    alvo: &AlvoDaAtualizacao,
) -> Planejado {
    let mut p = Planejado::default();
    // Passo 1: as candidatas, na ordem (código, id).
    let mut candidatas: Vec<(Id<ItemFerragem>, &ItemFerragem)> = projeto
        .itens_ferragem()
        .iter()
        .filter(|(_, i)| match alvo {
            AlvoDaAtualizacao::Todas => true,
            AlvoDaAtualizacao::Uma(codigo) => i.codigo == *codigo,
        })
        .collect();
    candidatas.sort_by(|a, b| a.1.codigo.cmp(&b.1.codigo).then(a.0.cmp(&b.0)));
    for (id, copia) in candidatas {
        let Some(do_catalogo) = catalogo.item(&copia.codigo) else {
            p.ensaio.de_fora.push(FerragemDeFora {
                codigo: copia.codigo.clone(),
                nome: copia.nome.clone(),
                motivo: MotivoDeFora::ForaDoCatalogo,
                fura: catalogo::fura(&copia.regra),
            });
            continue;
        };
        // Passo 2: o item novo. Atualizar não tira a marca de uma regra que não mudou.
        let mut novo = do_catalogo.clone();
        if novo.conferido_em.is_none() && novo.regra == copia.regra {
            novo.conferido_em = copia.conferido_em.clone();
        }
        // Com `Todas`, revisão menor do catálogo sem mudança de ficha (regra igual) não desce a
        // revisão do projeto: a cópia recebe o que faltar (a conferência) e fica na revisão dela.
        if matches!(alvo, AlvoDaAtualizacao::Todas)
            && novo.regra == copia.regra
            && novo.revisao < copia.revisao
            && mudancas_do_item(copia, &novo).is_empty()
        {
            novo.revisao = copia.revisao;
        }
        // Em dia: não aparece em lista nenhuma e não muda.
        if novo == *copia {
            continue;
        }
        // Passo 3: o que fica de fora, nesta ordem.
        if let Some(motivo) = motivo_de_fora_da_copia(alvo, copia, &novo) {
            p.ensaio.de_fora.push(FerragemDeFora {
                codigo: copia.codigo.clone(),
                nome: copia.nome.clone(),
                motivo,
                fura: catalogo::fura(&novo.regra),
            });
            continue;
        }
        // Passo 4: quem usa. Só a cópia cuja regra muda recalcula móvel.
        if novo.regra != copia.regra {
            let usam = moveis_que_usam(projeto, id);
            if let Some(motivo) = motivo_de_fora_dos_moveis(projeto, &usam) {
                p.ensaio.de_fora.push(FerragemDeFora {
                    codigo: copia.codigo.clone(),
                    nome: copia.nome.clone(),
                    motivo,
                    fura: catalogo::fura(&novo.regra),
                });
                continue;
            }
            p.moveis.extend(usam);
        }
        p.ensaio.ferragens.push(FerragemAtualizada {
            codigo: novo.codigo.clone(),
            nome: novo.nome.clone(),
            revisao_antes: copia.revisao,
            revisao_depois: novo.revisao,
            mudancas: mudancas_do_item(copia, &novo),
            conferida_antes: copia.conferido_em.is_some(),
            conferida_depois: novo.conferido_em.is_some(),
            fura: catalogo::fura(&novo.regra),
        });
        p.trocas.push(Troca { id, depois: novo });
    }
    p
}

/// O motivo de a cópia ficar de fora pela própria ficha (passo 3), se houver.
fn motivo_de_fora_da_copia(
    alvo: &AlvoDaAtualizacao,
    copia: &ItemFerragem,
    novo: &ItemFerragem,
) -> Option<MotivoDeFora> {
    let outro_modelo = std::mem::discriminant(&copia.regra) != std::mem::discriminant(&novo.regra)
        || matches!(
            (&copia.regra, &novo.regra),
            (RegraFuracao::FerragemDeCanto(a), RegraFuracao::FerragemDeCanto(b)) if a.tipo != b.tipo
        );
    if outro_modelo {
        return Some(MotivoDeFora::OutroModelo);
    }
    // Com `Todas`, revisão menor do catálogo com mudança de ficha fica de fora. Com `Uma`, a pessoa
    // escolheu a ferragem e ela é atualizada. Com `Todas` e regra igual, a revisão menor sem
    // mudança de ficha já volta para a revisão da cópia no passo 2 de `planejar`, e não chega aqui.
    let revisao_mais_nova =
        novo.revisao < copia.revisao && !mudancas_do_item(copia, novo).is_empty();
    (matches!(alvo, AlvoDaAtualizacao::Todas) && revisao_mais_nova).then_some(
        MotivoDeFora::RevisaoMaisNovaNoProjeto {
            projeto: copia.revisao,
            catalogo: novo.revisao,
        },
    )
}

/// Os móveis que usam a ferragem `item`: os que a têm na receita ou nos ajustes (`chapas::itens_usados`),
/// mais o móvel de cada chapa que uma ferragem aplicada desse item une (a união pode ser entre móveis).
fn moveis_que_usam(projeto: &Projeto, item: Id<ItemFerragem>) -> BTreeSet<Id<Movel>> {
    let mut moveis = BTreeSet::new();
    for (id, movel) in projeto.moveis().iter() {
        if chapas::itens_usados(projeto, id, movel).contains(&item) {
            moveis.insert(id);
        }
    }
    for (_, ferragem) in projeto.ferragens().iter() {
        if ferragem.item == item {
            moveis.extend(
                ferragem
                    .chapas
                    .iter()
                    .filter_map(|c| projeto.obter(*c))
                    .map(|c| c.movel),
            );
        }
    }
    moveis
}

/// Por que um dos móveis que usam a ferragem não pode ser recalculado (passo 4), se for o caso. Sem
/// receita vem antes; havendo vários, o de menor id.
fn motivo_de_fora_dos_moveis(
    projeto: &Projeto,
    moveis: &BTreeSet<Id<Movel>>,
) -> Option<MotivoDeFora> {
    let do_projeto = || moveis.iter().filter_map(|id| projeto.obter(*id));
    if let Some(m) = do_projeto().find(|m| m.receita.is_none()) {
        return Some(MotivoDeFora::MovelLivre(m.nome.clone()));
    }
    do_projeto()
        .find(|m| {
            m.receita
                .as_ref()
                .is_some_and(|r| r.motor > chapas::VERSAO_MOTOR)
        })
        .map(|m| MotivoDeFora::MotorMaisNovo(m.nome.clone()))
}

/// As ferragens postas à mão (origem `Manual`) que têm furo hoje em alguma das chapas que unem, e
/// que ligam um dos móveis a recalcular (o móvel da ferragem ou o de uma chapa que ela une). Só
/// estas podem travar a troca: uma que já não tinha furo antes não trava. Com cada uma, se ela já
/// servia antes da troca (`chapas::usinagens_da_ferragem` sem erro): a frase da recusa depende disso.
pub(super) fn manuais_com_furo(
    projeto: &Projeto,
    moveis: &BTreeSet<Id<Movel>>,
) -> Vec<(Id<FerragemAplicada>, bool)> {
    let do_movel = |c: &Id<Chapa>| {
        projeto
            .obter(*c)
            .is_some_and(|ch| moveis.contains(&ch.movel))
    };
    let mut ids = Vec::new();
    for (id, f) in projeto.ferragens().iter() {
        if f.origem != Origem::Manual
            || !(moveis.contains(&f.movel) || f.chapas.iter().any(do_movel))
        {
            continue;
        }
        let tem_furo = f.chapas.iter().any(|c| {
            projeto.obter(*c).is_some_and(|ch| {
                ch.usinagens
                    .iter()
                    .any(|u| matches!(u.origem(), OrigemUsinagem::Ferragem(o) if o == id))
            })
        });
        if tem_furo {
            let servia_antes = chapas::usinagens_da_ferragem(projeto.vista(), id, f).is_ok();
            ids.push((id, servia_antes));
        }
    }
    ids
}

/// O que cada móvel que será recalculado tem antes da troca.
fn antes_dos_moveis(
    projeto: &Projeto,
    moveis: &BTreeSet<Id<Movel>>,
) -> Vec<(Id<Movel>, MovelAntes)> {
    moveis
        .iter()
        .filter_map(|id| {
            let movel = projeto.obter(*id)?.clone();
            let geracao = simular_no(projeto, *id, &movel);
            let chapas = projeto
                .chapas_do_movel(*id)
                .map(|(c, x)| (c, x.clone()))
                .collect();
            let ferragens = projeto
                .ferragens_do_movel(*id)
                .map(|(f, x)| (f, x.clone()))
                .collect();
            Some((
                *id,
                MovelAntes {
                    movel,
                    geracao,
                    chapas,
                    ferragens,
                },
            ))
        })
        .collect()
}

/// O nome do passo de desfazer, pelo alvo e não pela quantidade: com `Uma`, o nome da ferragem (mesmo
/// com duas cópias); com `Todas`, "as ferragens".
fn nome_do_passo(alvo: &AlvoDaAtualizacao, trocas: &[Troca]) -> String {
    match (alvo, trocas.first()) {
        (AlvoDaAtualizacao::Uma(_), Some(primeira)) => {
            format!("Atualizar {} pelo catálogo", primeira.depois.nome)
        }
        _ => "Atualizar as ferragens pelo catálogo".to_string(),
    }
}

/// Troca os itens (transação 1) e, se alguma conferência não ficou como o item novo pede, grava a
/// conferência (transação 2, fundida na primeira). A transação 1 apaga a conferência quando a regra
/// muda e a marca é igual à antiga (mesma pessoa, mesmo dia); na 2 a regra já é igual e a marca fica.
fn aplicar_ferragens(
    projeto: &mut Projeto,
    trocas: &[Troca],
    nome: &str,
) -> Result<Registro, ErroEdicao> {
    let ((), mut registro) = projeto
        .transacao(nome, |tx| {
            for t in trocas {
                tx.substituir(t.id, t.depois.clone())?;
            }
            Ok(())
        })
        .map_err(ErroEdicao::Projeto)?;

    let faltam: Vec<(Id<ItemFerragem>, Option<Conferencia>)> = trocas
        .iter()
        .filter(|t| {
            projeto
                .obter(t.id)
                .is_some_and(|i| i.conferido_em != t.depois.conferido_em)
        })
        .map(|t| (t.id, t.depois.conferido_em.clone()))
        .collect();
    if faltam.is_empty() {
        return Ok(registro);
    }
    let segunda = projeto.transacao(nome, |tx| {
        for (id, conferencia) in &faltam {
            tx.alterar(*id, |i| i.conferido_em = conferencia.clone())?;
        }
        Ok(())
    });
    match segunda {
        Ok(((), seguinte)) => {
            if let Err(e) = registro.fundir(seguinte) {
                desfazer_o_feito(projeto, &registro);
                return Err(ErroEdicao::Projeto(e));
            }
            Ok(registro)
        }
        Err(e) => {
            desfazer_o_feito(projeto, &registro);
            Err(ErroEdicao::Projeto(e))
        }
    }
}

/// Recalcula cada móvel (passo 8), funde o registro de cada um e confere (passo 9). Qualquer recusa
/// devolve erro; quem chamou desfaz o registro inteiro. Com o que deu certo, devolve o resumo de cada
/// móvel (passo 10).
///
/// Não chama `conferir_gaveteiro`, `conferir_cabideiro` nem `conferir_pendencia_nova_do_correr`, de
/// propósito: elas julgam uma edição do usuário no móvel; esta atualização não é uma edição de
/// receita, e o que o motor não consegue refazer já recusa aqui.
fn recalcular_e_conferir(
    projeto: &mut Projeto,
    registro: &mut Registro,
    antes: &[(Id<Movel>, MovelAntes)],
    manuais: &[(Id<FerragemAplicada>, bool)],
) -> Result<Vec<MovelAtualizado>, ErroEdicao> {
    let mut resumos: Vec<ResumoGeracao> = Vec::with_capacity(antes.len());
    for (id, a) in antes {
        let (resumo, seguinte) = chapas::recalcular_movel(projeto, *id, &mut IdsAleatorios)
            .map_err(|e| recusa(&a.movel.nome, &e.to_string()))?;
        registro.fundir(seguinte).map_err(ErroEdicao::Projeto)?;
        resumos.push(resumo);
    }
    // Depois de recalcular todos os móveis: a ferragem posta à mão que tinha furo não pode ficar sem
    // ele. A que foi removida não está mais no projeto e conta em `manuais_removidos`. A frase da
    // recusa é fixa: a mensagem técnica traz o identificador interno da peça. Se ela já não servia
    // antes da troca (a peça dela foi afastada sem recalcular), a frase diz que corrigir é preciso.
    for (id, servia_antes) in manuais {
        let Some(ferragem) = projeto.obter(*id) else {
            continue;
        };
        if chapas::usinagens_da_ferragem(projeto.vista(), *id, ferragem).is_err() {
            let nome = projeto
                .obter(ferragem.movel)
                .map(|m| m.nome.clone())
                .unwrap_or_default();
            let motivo = if *servia_antes {
                "uma ferragem posta à mão ficaria sem furo com a medida nova"
            } else {
                "uma ferragem posta à mão já não serve no lugar em que está e perderia o furo; corrija ou tire essa ferragem antes"
            };
            return Err(recusa(&nome, motivo));
        }
    }
    let mut moveis = Vec::with_capacity(antes.len());
    for ((id, a), resumo) in antes.iter().zip(&resumos) {
        if let Some(frase) = ajuste_manual_que_nao_cabe_mais(
            projeto,
            *id,
            &a.movel,
            &resumo.pendencias,
            a.geracao.as_ref(),
        ) {
            return Err(recusa(&a.movel.nome, &frase));
        }
        moveis.push(movel_atualizado(projeto, *id, a, resumo));
    }
    Ok(moveis)
}

fn recusa(nome: &str, motivo: &str) -> ErroEdicao {
    ErroEdicao::AtualizarFerragens(format!(
        "O móvel {nome} não pôde ser recalculado: {motivo}. Nada foi mudado."
    ))
}

/// O resumo de um móvel: o que mudou nas chapas e ferragens dele, pelo id, e o que o recálculo trouxe.
fn movel_atualizado(
    projeto: &Projeto,
    id: Id<Movel>,
    a: &MovelAntes,
    resumo: &ResumoGeracao,
) -> MovelAtualizado {
    let depois_chapas: BTreeMap<Id<Chapa>, &Chapa> = projeto.chapas_do_movel(id).collect();
    let depois_ferragens: BTreeMap<Id<FerragemAplicada>, &FerragemAplicada> =
        projeto.ferragens_do_movel(id).collect();

    let mut de_outra_medida = 0;
    let mut de_outra_furacao = 0;
    for (cid, antes) in &a.chapas {
        if let Some(depois) = depois_chapas.get(cid) {
            if (antes.comprimento, antes.largura, antes.espessura)
                != (depois.comprimento, depois.largura, depois.espessura)
            {
                de_outra_medida += 1;
            }
            if antes.usinagens != depois.usinagens {
                de_outra_furacao += 1;
            }
        }
    }
    let chapas_novas = depois_chapas
        .keys()
        .filter(|k| !a.chapas.contains_key(*k))
        .count();
    let chapas_removidas = a
        .chapas
        .keys()
        .filter(|k| !depois_chapas.contains_key(*k))
        .count();

    let ferragens_novas = depois_ferragens
        .keys()
        .filter(|k| !a.ferragens.contains_key(*k))
        .count();
    let ferragens_removidas = a
        .ferragens
        .keys()
        .filter(|k| !depois_ferragens.contains_key(*k))
        .count();
    let ferragens_de_outro_comprimento = a
        .ferragens
        .iter()
        .filter(|(k, antes)| {
            depois_ferragens
                .get(*k)
                .is_some_and(|depois| antes.comprimento_nominal != depois.comprimento_nominal)
        })
        .count();

    let pendencias_de_antes: &[Pendencia] = a
        .geracao
        .as_ref()
        .map(|g| g.pendencias.as_slice())
        .unwrap_or(&[]);
    let ajustes_de_antes: &[usize] = a
        .geracao
        .as_ref()
        .map(|g| g.ajustes_orfaos.as_slice())
        .unwrap_or(&[]);
    MovelAtualizado {
        nome: a.movel.nome.clone(),
        motor_anterior: a
            .movel
            .receita
            .as_ref()
            .is_some_and(|r| r.motor < chapas::VERSAO_MOTOR),
        chapas_de_outra_medida: de_outra_medida,
        chapas_de_outra_furacao: de_outra_furacao,
        chapas_novas,
        chapas_removidas,
        ferragens_novas,
        ferragens_removidas,
        ferragens_de_outro_comprimento,
        manuais_removidos: resumo.manuais_removidos.len(),
        avisos_aceitos_removidos: resumo.avisos_aceitos_removidos.len(),
        ajustes_sem_efeito: resumo
            .ajustes_orfaos
            .iter()
            .filter(|i| !ajustes_de_antes.contains(i))
            .count(),
        pendencias_novas: pendencias_novas(&resumo.pendencias, pendencias_de_antes)
            .into_iter()
            .filter(|p| !(p.codigo == CodigoPendencia::RegraNaoServe && p.alvo.is_none()))
            .map(|p| p.mensagem.clone())
            .collect(),
    }
}

/// As pendências de `agora` que `antes` não tinha, contando as repetidas (cada uma de `antes` cobre
/// uma de `agora`). Compara a pendência inteira.
fn pendencias_novas<'a>(agora: &'a [Pendencia], antes: &[Pendencia]) -> Vec<&'a Pendencia> {
    let mut sobram: Vec<&Pendencia> = antes.iter().collect();
    let mut novas = Vec::new();
    for p in agora {
        match sobram.iter().position(|q| *q == p) {
            Some(i) => {
                sobram.swap_remove(i);
            }
            None => novas.push(p),
        }
    }
    novas
}

impl Sessao {
    /// A prévia: o que [`Sessao::atualizar_ferragens`] faria, sem mudar o projeto nem o histórico.
    /// Vale também em somente leitura.
    pub fn ensaiar_atualizacao_das_ferragens(
        &self,
        catalogo: &CatalogoDaEmpresa,
        alvo: &AlvoDaAtualizacao,
    ) -> Result<EnsaioDaAtualizacao, ErroEdicao> {
        let mut copia = self.projeto.clone();
        atualizar_no(&mut copia, catalogo, alvo).map(|(ensaio, _)| ensaio)
    }

    /// Atualiza as ferragens pelo catálogo, num passo só de desfazer. `visto` é a prévia que a
    /// pessoa viu: se o projeto ou o catálogo mudou desde ela, recusa e nada muda. Devolve quantas
    /// cópias mudaram. Nada a mudar: `Ok(0)`, sem passo, mesmo em somente leitura. Com algo a mudar
    /// em somente leitura: [`ErroEdicao::SomenteLeitura`].
    pub fn atualizar_ferragens(
        &mut self,
        catalogo: &CatalogoDaEmpresa,
        alvo: &AlvoDaAtualizacao,
        visto: &EnsaioDaAtualizacao,
    ) -> Result<usize, ErroEdicao> {
        if self.somente_leitura {
            let mut copia = self.projeto.clone();
            let (_, registro) = atualizar_no(&mut copia, catalogo, alvo)?;
            return match registro {
                None => Ok(0),
                Some(_) => Err(ErroEdicao::SomenteLeitura),
            };
        }
        let (ensaio, registro) = atualizar_no(&mut self.projeto, catalogo, alvo)?;
        let Some(registro) = registro else {
            return Ok(0);
        };
        if ensaio != *visto {
            desfazer_o_feito(&mut self.projeto, &registro);
            return Err(ErroEdicao::AtualizarFerragens(
                "O projeto ou o catálogo mudou desde a prévia. Abra a prévia de novo; nada foi mudado."
                    .to_string(),
            ));
        }
        let trocadas = ensaio.ferragens.len();
        self.registrar_passo(registro);
        self.depois_de_mudar_moveis();
        Ok(trocadas)
    }
}
