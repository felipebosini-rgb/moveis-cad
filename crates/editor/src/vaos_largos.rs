//! Os vãos largos do móvel: os vãos livres que geram `PrateleiraComVaoGrande` (CH011) ou
//! `PortaLarga` (CH013), e que o botão "Dividir vãos largos" sabe dividir (F2c-3, §1).
//!
//! A detecção olha as **chapas geradas** (as que a verificação lê), com as mesmas medidas e
//! limites da verificação; a largura do vão na receita não entra.

use std::collections::BTreeSet;

use chapas::geometria::caixa_envolvente;
use modelo::{
    Canto, Chapa, Conteudo, Frente, Id, Item, Movel, PROFUNDIDADE_MAXIMA_VAOS, Papel, Passa,
    Projeto, Receita, Sentido, Tamanho, TipoDeCanto, TipoFrente, Trecho, Vao,
};

/// Folga em mm para comparar medidas (igual ao limite não é largo).
const TOLERANCIA: f64 = 1e-6;

/// Um vão livre que gera `PrateleiraComVaoGrande` ou `PortaLarga` e que o botão sabe dividir.
/// `trecho` é a posição do trecho na receita (0 = "A") e `no` o número do vão.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct VaoLargo {
    pub trecho: usize,
    pub no: u32,
}

/// Com as chapas que o projeto tem agora. Vazio se o móvel não existe ou é livre.
pub fn vaos_largos(projeto: &Projeto, movel: Id<Movel>) -> Vec<VaoLargo> {
    let Some(receita) = projeto.obter(movel).and_then(|m| m.receita.as_ref()) else {
        return Vec::new();
    };
    vaos_largos_das_chapas(receita, projeto.chapas_do_movel(movel).map(|(_, c)| c))
}

/// Com as chapas dadas (as do projeto ou as de uma simulação). Sem repetição, ordenado por
/// `(trecho, no)`.
pub(crate) fn vaos_largos_das_chapas<'a>(
    receita: &Receita,
    chapas: impl Iterator<Item = &'a Chapa>,
) -> Vec<VaoLargo> {
    let mut achados = BTreeSet::new();
    for chapa in chapas {
        let achado = match chapa.papel {
            Papel::PrateleiraFixa | Papel::PrateleiraRegulavel => prateleira_larga(receita, chapa),
            Papel::Porta => porta_larga(receita, chapa),
            _ => None,
        };
        achados.extend(achado);
    }
    achados.into_iter().collect()
}

/// A prateleira larga (CH011): a extensão em X do trecho dela passa do vão máximo da espessura.
/// O vão é o livre do trecho que tem o item de nó `k.no`.
fn prateleira_larga(receita: &Receita, chapa: &Chapa) -> Option<VaoLargo> {
    let k = chapa.chave()?;
    let trecho = usize::from(k.trecho);
    let t = receita.trecho(trecho)?;
    let limite = receita.padrao.limites.vao_maximo_para(chapa.espessura)?;
    let do_trecho = receita.transformacao_do_trecho(trecho);
    let reta = crate::peca::chapa_no_sistema_do_trecho(chapa, &do_trecho);
    let caixa = caixa_envolvente(&reta).ok()?;
    let vao = caixa.max[0].mm() - caixa.min[0].mm();
    if vao <= limite.mm() + TOLERANCIA {
        return None;
    }
    let livre = vao_com_item(&t.interior, k.no)?;
    eh_candidato(receita, trecho, livre.no).then_some(VaoLargo {
        trecho,
        no: livre.no,
    })
}

/// A porta larga (CH013): a frente de nó `k.no` é porta (única ou par) e a chapa passa do limite
/// de largura. Só conta se a frente é a **frente própria** do vão que ela cobre (o `cobre[0]`).
fn porta_larga(receita: &Receita, chapa: &Chapa) -> Option<VaoLargo> {
    let k = chapa.chave()?;
    let trecho = usize::from(k.trecho);
    let t = receita.trecho(trecho)?;
    let frente = t.frentes.iter().find(|f| f.no == k.no)?;
    if !e_porta(frente) {
        return None;
    }
    let limite = receita.padrao.limites.largura_maxima_porta.mm();
    if largura_da_porta(chapa)? <= limite + TOLERANCIA {
        return None;
    }
    let no_vao = *frente.cobre.first()?;
    let livre = vao_livre(&t.interior, no_vao)?;
    if frente_propria(t, livre.no)?.no != frente.no {
        return None;
    }
    eh_candidato(receita, trecho, livre.no).then_some(VaoLargo {
        trecho,
        no: livre.no,
    })
}

/// A largura de uma porta (ou de uma folha de par): a maior das extensões em X e Y da caixa
/// envolvente da chapa, em mm. `None` se a geometria da chapa não se lê.
pub(crate) fn largura_da_porta(chapa: &Chapa) -> Option<f64> {
    let caixa = caixa_envolvente(chapa).ok()?;
    let x = caixa.max[0].mm() - caixa.min[0].mm();
    let y = caixa.max[1].mm() - caixa.min[1].mm();
    Some(x.max(y))
}

fn e_porta(frente: &Frente) -> bool {
    matches!(
        frente.tipo,
        TipoFrente::Porta { .. } | TipoFrente::ParDePortas
    )
}

/// A posição, na lista de frentes do trecho, da **frente própria** do vão `no_vao` (1.3): a única
/// frente do trecho que cobre o vão, e cobre só ele, e é porta (única ou par). `None` nos outros
/// casos (nenhuma frente, duas, a que cobre vários vãos, correr, basculante, fixa, aberto).
pub(crate) fn posicao_da_frente_propria(trecho: &Trecho, no_vao: u32) -> Option<usize> {
    let mut cobrem = trecho
        .frentes
        .iter()
        .enumerate()
        .filter(|(_, f)| f.cobre.contains(&no_vao));
    let (posicao, frente) = cobrem.next()?;
    if cobrem.next().is_some() {
        return None;
    }
    (frente.cobre == [no_vao] && e_porta(frente)).then_some(posicao)
}

/// A frente própria do vão `no_vao` do trecho (ver [`posicao_da_frente_propria`]).
pub(crate) fn frente_propria(trecho: &Trecho, no_vao: u32) -> Option<&Frente> {
    posicao_da_frente_propria(trecho, no_vao).map(|i| &trecho.frentes[i])
}

/// O vão livre de nó `no` dentro de `vao` (o próprio ou um de dentro das partes). `None` se não
/// existe ou se está dividido.
fn vao_livre(vao: &Vao, no: u32) -> Option<&Vao> {
    if vao.no == no {
        return matches!(vao.conteudo, Conteudo::Livre(_)).then_some(vao);
    }
    match &vao.conteudo {
        Conteudo::Livre(_) => None,
        Conteudo::Dividido { partes, .. } => partes.iter().find_map(|p| vao_livre(&p.vao, no)),
    }
}

/// O vão livre que tem o item de nó `no_item`.
fn vao_com_item(vao: &Vao, no_item: u32) -> Option<&Vao> {
    match &vao.conteudo {
        Conteudo::Livre(itens) => itens.iter().any(|i| i.no() == no_item).then_some(vao),
        Conteudo::Dividido { partes, .. } => {
            partes.iter().find_map(|p| vao_com_item(&p.vao, no_item))
        }
    }
}

/// O vão `no` está dentro de `vao` (ele mesmo incluído)?
fn contem_vao(vao: &Vao, no: u32) -> bool {
    vao.no == no
        || match &vao.conteudo {
            Conteudo::Livre(_) => false,
            Conteudo::Dividido { partes, .. } => partes.iter().any(|p| contem_vao(&p.vao, no)),
        }
}

/// Quantos níveis há do vão da raiz do interior até o vão `no` (a raiz é 1). `None` se não está.
fn nivel_do_vao(vao: &Vao, no: u32, nivel: usize) -> Option<usize> {
    if vao.no == no {
        return Some(nivel);
    }
    match &vao.conteudo {
        Conteudo::Livre(_) => None,
        Conteudo::Dividido { partes, .. } => partes
            .iter()
            .find_map(|p| nivel_do_vao(&p.vao, no, nivel + 1)),
    }
}

/// Candidato a divisão (1.4): o vão livre `no` do trecho `trecho` pode ser dividido pelo botão.
fn eh_candidato(receita: &Receita, trecho: usize, no: u32) -> bool {
    let Some(t) = receita.trecho(trecho) else {
        return false;
    };
    let Some(vao) = vao_livre(&t.interior, no) else {
        return false;
    };
    let Conteudo::Livre(itens) = &vao.conteudo else {
        return false;
    };
    if itens.iter().any(|i| matches!(i, Item::Gaveteiro { .. })) {
        return false;
    }
    let cabe_mais_um_nivel =
        nivel_do_vao(&t.interior, no, 1).is_some_and(|nivel| nivel < PROFUNDIDADE_MAXIMA_VAOS);
    if !cabe_mais_um_nivel {
        return false;
    }
    if receita.cantos.is_empty() {
        return true;
    }
    // Regra de canto (L e U): só o que fica fora das partes cegas e do vão de canto.
    match &t.interior.conteudo {
        Conteudo::Dividido {
            sentido: Sentido::Vertical,
            partes,
        } => partes
            .iter()
            .any(|p| matches!(p.tamanho, Tamanho::Proporcao(_)) && contem_vao(&p.vao, no)),
        Conteudo::Dividido {
            sentido: Sentido::Horizontal,
            ..
        } => false,
        Conteudo::Livre(_) => trecho_para_em_canto_cego(&receita.cantos, trecho),
    }
}

/// O trecho é o que para num canto cego (o outro lado de um canto que o vizinho passa).
fn trecho_para_em_canto_cego(cantos: &[Canto], trecho: usize) -> bool {
    cantos.iter().enumerate().any(|(k, c)| {
        c.tipo == TipoDeCanto::Cego
            && match c.passa {
                Passa::Primeiro => trecho == k + 1,
                Passa::Segundo => trecho == k,
            }
    })
}
