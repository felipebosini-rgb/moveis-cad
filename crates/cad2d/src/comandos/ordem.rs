//! Ordem de desenho: trazer para a frente e mandar para trás.
//!
//! A ordem de desenho é a **posição na lista** de entidades (a última desenha por cima). Cada
//! comando faz uma **partição estável** da lista: as entidades escolhidas vão para o fim (frente)
//! ou para o começo (trás) **sem mudar a ordem entre elas** nem a das outras, como o
//! `DRAWORDER` do AutoCAD. O custo é `O(n)` por lista (um `partition`), e a posição de quase todas
//! as entidades pode mudar: o histórico (4A, por diferença com limite em bytes) guarda o passo;
//! as medidas com 100 mil linhas estão em `tests/comandos_tempo.rs` e no rastreio.
//!
//! - [`Ordem::ParaFrente`] e [`Ordem::ParaTras`]: os `ids` dados.
//! - [`Ordem::TextoECotasParaFrente`]: todo texto, MTEXT, cota e chamada do espaço, sem seleção
//!   (o `TEXTTOFRONT` do AutoCAD, que mexe no desenho todo).
//! - [`Ordem::HachurasParaTras`]: toda hachura do espaço (o `HATCHTOBACK`).
//! - Camada travada, desligada ou congelada: não se reordena (nem como seleção nem nos comandos
//!   gerais). Se a ordem já é a pedida, nada muda (`NadaMudou`).
//! - O contexto escolhe o espaço (modelo ou uma folha) dos comandos gerais; com `ids` valem as
//!   listas onde eles estão.

use std::collections::HashSet;

use modelo::{Documento2D, Entidade2D, Forma2D, Id};

use crate::edicao::{Recusa, ResultadoEdicao};
use crate::indice::{IndiceEntidades, ListaRef};

use super::base::{Contexto, Regras, Situacao, resolver_alvos};

/// O que fazer com a ordem de desenho.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ordem {
    /// Os `ids` vão para a frente de tudo.
    ParaFrente,
    /// Os `ids` vão para trás de tudo.
    ParaTras,
    /// Todo texto e cota do espaço vai para a frente.
    TextoECotasParaFrente,
    /// Toda hachura do espaço vai para trás.
    HachurasParaTras,
}

fn e_anotacao(e: &Entidade2D) -> bool {
    matches!(
        e.forma,
        Forma2D::Texto(_) | Forma2D::TextoMultilinha(_) | Forma2D::Cota(_) | Forma2D::Chamada(_)
    )
}

/// Reordena `lista` deixando as entidades de `escolhida` no fim (`frente`) ou no começo. Devolve
/// os `Id` das que mudaram de posição relativa; vazio se a ordem já era a pedida.
fn particionar(
    lista: &mut Vec<Entidade2D>,
    escolhida: impl Fn(&Entidade2D) -> bool,
    frente: bool,
) -> Vec<Id<Entidade2D>> {
    // Já está na ordem pedida? (todas as não escolhidas antes das escolhidas, ou o contrário)
    let mut viu_escolhida = false;
    let mut viu_outra_depois = false;
    let mut algum = false;
    for e in lista.iter() {
        let s = escolhida(e);
        algum |= s;
        if frente {
            if s {
                viu_escolhida = true;
            } else if viu_escolhida {
                viu_outra_depois = true;
                break;
            }
        } else if !s {
            viu_escolhida = true; // aqui: viu uma "outra"
        } else if viu_escolhida {
            viu_outra_depois = true;
            break;
        }
    }
    if !algum || !viu_outra_depois {
        return Vec::new();
    }
    let antigas = std::mem::take(lista);
    let (esc, resto): (Vec<Entidade2D>, Vec<Entidade2D>) =
        antigas.into_iter().partition(|e| escolhida(e));
    let ids: Vec<Id<Entidade2D>> = esc.iter().map(|e| e.id).collect();
    if frente {
        lista.extend(resto);
        lista.extend(esc);
    } else {
        lista.extend(esc);
        lista.extend(resto);
    }
    ids
}

/// Muda a ordem de desenho (ver o módulo).
pub fn ordem_de_desenho(
    documento: &mut Documento2D,
    ids: &[Id<Entidade2D>],
    ordem: Ordem,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    let regras = Regras::novo(documento);
    let mut listas: Vec<ListaRef> = Vec::new();
    let mut escolhidas: HashSet<Id<Entidade2D>> = HashSet::new();
    let mut avisos_do_alvo = None;
    match ordem {
        Ordem::ParaFrente | Ordem::ParaTras => {
            if ids.is_empty() {
                return ResultadoEdicao::recusado(Recusa::NadaSelecionado);
            }
            let indice = IndiceEntidades::novo(documento);
            let alvos = resolver_alvos(documento, &indice, &regras, ids, true);
            if alvos.esta_vazio() {
                return ResultadoEdicao::recusado(alvos.recusa());
            }
            for (id, l) in &alvos.ids {
                escolhidas.insert(*id);
                if !listas.contains(l) {
                    listas.push(*l);
                }
            }
            avisos_do_alvo = Some(alvos);
        }
        Ordem::TextoECotasParaFrente | Ordem::HachurasParaTras => {
            listas.push(ctx.espaco);
        }
    }
    let mut mexidas: Vec<Id<Entidade2D>> = Vec::new();
    for l in listas {
        if matches!(l, ListaRef::Bloco(_)) {
            continue;
        }
        // As regras de camada decidem quem entra; o documento só é lido para isso.
        let livre = |e: &Entidade2D| matches!(regras.situacao(e), Situacao::Livre);
        let Some(v) = l.em_mut(documento) else {
            continue;
        };
        let feitas = match ordem {
            Ordem::ParaFrente => particionar(v, |e| escolhidas.contains(&e.id), true),
            Ordem::ParaTras => particionar(v, |e| escolhidas.contains(&e.id), false),
            Ordem::TextoECotasParaFrente => particionar(v, |e| e_anotacao(e) && livre(e), true),
            Ordem::HachurasParaTras => particionar(
                v,
                |e| matches!(e.forma, Forma2D::Hachura(_)) && livre(e),
                false,
            ),
        };
        mexidas.extend(feitas);
    }
    if mexidas.is_empty() {
        return ResultadoEdicao::recusado(Recusa::NadaMudou);
    }
    let mut r = ResultadoEdicao::feito();
    r.ids_afetados = mexidas;
    if let Some(a) = avisos_do_alvo {
        a.avisar(&mut r);
    }
    r
}
