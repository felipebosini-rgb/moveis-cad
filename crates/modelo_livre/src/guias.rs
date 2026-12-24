//! Linhas-guia e pontos-guia do modelo livre: o cálculo, a criação e o apagar (2D, PR 1).
//!
//! A guia mora em `Model::guides` do núcleo (`Guide { id, p, dir }`): com `dir` é linha, sem `dir` é ponto. Ela não tem
//! grupo, não é escolhida nem movida, e não entra na malha, na caixa, nas medidas nem na geometria que se grava. É só
//! referência para a captura e para o desenho.
//!
//! O núcleo não confere guia (id repetido, direção zero e ponto a 2000 m passam). Quem confere somos nós: `guias` lê só
//! as válidas, `criar_*` e `apagar_*` passam pela porta `ModeloLivre::operar`, e `reparar_guias` (chamada por
//! `seguro::reparar_nivel`) conserta o que veio de um arquivo, antes da verificação final.

use std::collections::BTreeSet;
use std::fmt;

use glam::DVec3;
use sketchcraft::model::{Guide, Id, Model};

use crate::celulas::proximo_id;
use crate::seguro::{ErroLivre, LIMITE_COORDENADA_M, ModeloLivre, Reparo};

/// Quantas guias válidas o modelo pode ter. Cada movimento do cursor olha todas, e ninguém trabalha com mais.
pub const MAXIMO_DE_GUIAS: usize = 200;

/// Comprimento mínimo de uma direção dada (abaixo disso não há direção).
const MINIMO_DIRECAO: f64 = 1e-9;

/// Quanto a direção guardada pode fugir de comprimento 1 sem ser normalizada ao abrir.
const TOLERANCIA_UNITARIA: f64 = 1e-6;

/// Distância, em metros, abaixo da qual uma guia nova é a que já existe.
const DISTANCIA_IGUAL: f64 = 1e-6;

/// Cosseno em módulo acima do qual duas direções são paralelas.
const PARALELAS: f64 = 1.0 - 1e-12;

/// Uma guia como o resto do programa a lê: só as válidas, por id crescente. `direcao` é unitária; `None` é ponto-guia.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GuiaLivre {
    pub id: Id,
    pub ponto: DVec3,
    pub direcao: Option<DVec3>,
}

/// Motivo pelo qual uma guia não foi criada ou apagada.
#[derive(Clone, Debug, PartialEq)]
pub enum ErroGuia {
    /// Ponto ou direção que não valem (não finitos, fora do limite, ou direção de comprimento menor que 1e-9).
    Invalida,
    /// O modelo já tem `MAXIMO_DE_GUIAS` guias válidas.
    Demais,
    /// A porta do modelo livre recusou a alteração.
    Livre(ErroLivre),
}

impl fmt::Display for ErroGuia {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroGuia::Invalida => write!(
                f,
                "a guia não vale: o ponto ou a direção não são finitos, estão fora de ±{LIMITE_COORDENADA_M} m, ou a direção é zero"
            ),
            ErroGuia::Demais => write!(
                f,
                "o modelo já tem {MAXIMO_DE_GUIAS} guias, o máximo"
            ),
            ErroGuia::Livre(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ErroGuia {}

fn dentro_do_limite(p: DVec3) -> bool {
    p.is_finite() && [p.x, p.y, p.z].iter().all(|c| c.abs() <= LIMITE_COORDENADA_M)
}

fn comprimento_unitario(d: DVec3) -> bool {
    (d.length() - 1.0).abs() <= TOLERANCIA_UNITARIA
}

/// O motivo pelo qual a guia não vale por si só (ponto ou direção ruins), ou `None`. O id repetido não entra aqui:
/// quem decide é a lista (vale a primeira).
pub(crate) fn defeito(g: &Guide) -> Option<&'static str> {
    if !g.p.is_finite() {
        return Some("ponto não finito");
    }
    if !dentro_do_limite(g.p) {
        return Some("ponto fora do limite");
    }
    match g.dir {
        None => None,
        Some(d) if !d.is_finite() => Some("direção não finita"),
        Some(d) if d.length() < MINIMO_DIRECAO => Some("direção de comprimento zero"),
        Some(_) => None,
    }
}

/// As guias válidas do modelo, por id crescente. Uma guia vale se não tem defeito, se a direção (quando há) tem
/// comprimento 1 ± 1e-6, e se o id não aparece antes na lista. A direção sai normalizada.
pub fn guias(m: &Model) -> Vec<GuiaLivre> {
    let mut vistos = BTreeSet::new();
    let mut out: Vec<GuiaLivre> = m
        .guides
        .iter()
        .filter(|g| defeito(g).is_none() && g.dir.is_none_or(comprimento_unitario))
        .filter(|g| vistos.insert(g.id))
        .map(|g| GuiaLivre {
            id: g.id,
            ponto: g.p,
            direcao: g.dir.map(DVec3::normalize),
        })
        .collect();
    out.sort_by_key(|g| g.id);
    out
}

/// Cria uma linha-guia pelo `ponto` (metros, sistema do objeto) na direção `direcao`. Devolve o id e se é nova: `false`
/// quando já existe uma igual (mesma reta), e aí nada muda.
pub fn criar_linha_guia(
    m: &mut ModeloLivre,
    ponto: DVec3,
    direcao: DVec3,
) -> Result<(Id, bool), ErroGuia> {
    let comprimento = direcao.length();
    if !dentro_do_limite(ponto) || !comprimento.is_finite() || comprimento < MINIMO_DIRECAO {
        return Err(ErroGuia::Invalida);
    }
    criar(m, ponto, Some(sentido_canonico(direcao / comprimento)))
}

/// Cria um ponto-guia em `ponto` (metros, sistema do objeto). Devolve o id e se é novo (ver `criar_linha_guia`).
pub fn criar_ponto_guia(m: &mut ModeloLivre, ponto: DVec3) -> Result<(Id, bool), ErroGuia> {
    if !dentro_do_limite(ponto) {
        return Err(ErroGuia::Invalida);
    }
    criar(m, ponto, None)
}

/// Apaga as guias com estes ids. Devolve quantas saíram.
pub fn apagar_guias(m: &mut ModeloLivre, ids: &[Id]) -> Result<usize, ErroGuia> {
    let quais: BTreeSet<Id> = ids.iter().copied().collect();
    let quantas = m
        .modelo()
        .guides
        .iter()
        .filter(|g| quais.contains(&g.id))
        .count();
    if quantas == 0 {
        return Ok(0);
    }
    m.operar(None, |modelo| {
        modelo.guides.retain(|g| !quais.contains(&g.id));
        Ok(())
    })
    .map_err(ErroGuia::Livre)?;
    Ok(quantas)
}

/// Apaga todas as guias do modelo. Devolve quantas saíram.
pub fn apagar_todas_as_guias(m: &mut ModeloLivre) -> Result<usize, ErroGuia> {
    let quantas = m.modelo().guides.len();
    if quantas == 0 {
        return Ok(0);
    }
    m.operar(None, |modelo| {
        modelo.guides.clear();
        Ok(())
    })
    .map_err(ErroGuia::Livre)?;
    Ok(quantas)
}

/// A direção com a primeira componente de módulo maior que 1e-9 positiva: a mesma reta sai sempre com o mesmo sentido.
fn sentido_canonico(d: DVec3) -> DVec3 {
    let primeira = [d.x, d.y, d.z]
        .into_iter()
        .find(|c| c.abs() > MINIMO_DIRECAO)
        .unwrap_or(0.0);
    if primeira < 0.0 { -d } else { d }
}

fn criar(
    m: &mut ModeloLivre,
    ponto: DVec3,
    direcao: Option<DVec3>,
) -> Result<(Id, bool), ErroGuia> {
    let existentes = guias(m.modelo());
    if let Some(id) = existentes
        .iter()
        .find(|g| e_a_mesma(g, ponto, direcao))
        .map(|g| g.id)
    {
        return Ok((id, false));
    }
    if existentes.len() >= MAXIMO_DE_GUIAS {
        return Err(ErroGuia::Demais);
    }
    m.operar(None, |modelo| {
        let id = proximo_id(modelo)?;
        modelo.guides.push(Guide {
            id,
            p: ponto,
            dir: direcao,
        });
        Ok((id, true))
    })
    .map_err(ErroGuia::Livre)
}

/// Se a guia que já existe é a mesma que se quer criar: a mesma reta (direções paralelas e ponto a menos de 1e-6 m da
/// reta), ou o mesmo ponto para dois pontos-guia. Linha e ponto nunca são a mesma.
fn e_a_mesma(g: &GuiaLivre, ponto: DVec3, direcao: Option<DVec3>) -> bool {
    match (g.direcao, direcao) {
        (None, None) => (g.ponto - ponto).length() < DISTANCIA_IGUAL,
        (Some(dg), Some(d)) => {
            dg.dot(d).abs() > PARALELAS && distancia_a_reta(ponto, g.ponto, dg) < DISTANCIA_IGUAL
        }
        _ => false,
    }
}

/// Distância de `p` à reta que passa por `origem` com direção unitária `dir`.
fn distancia_a_reta(p: DVec3, origem: DVec3, dir: DVec3) -> f64 {
    let v = p - origem;
    (v - dir * v.dot(dir)).length()
}

/// Conserta as guias de um nível do modelo ao abrir (chamada por `seguro::reparar_nivel`, antes da verificação final):
/// sai a que tem ponto ou direção que não valem, a de id repetido (fica a primeira da lista), e as de maior id acima de
/// `MAXIMO_DE_GUIAS`. A direção de comprimento fora de 1 ± 1e-6 é normalizada, sem relato.
pub(crate) fn reparar_guias(m: &mut Model, onde: &str, out: &mut Vec<Reparo>) {
    let mut vistos = BTreeSet::new();
    let mut boas: Vec<Guide> = Vec::new();
    for mut g in std::mem::take(&mut m.guides) {
        if let Some(motivo) = defeito(&g) {
            out.push(Reparo::Guia {
                id: g.id,
                motivo,
                onde: onde.to_string(),
            });
            continue;
        }
        if !vistos.insert(g.id) {
            out.push(Reparo::Guia {
                id: g.id,
                motivo: "id repetido",
                onde: onde.to_string(),
            });
            continue;
        }
        if let Some(d) = g.dir
            && !comprimento_unitario(d)
        {
            g.dir = Some(d.normalize());
        }
        boas.push(g);
    }
    if boas.len() > MAXIMO_DE_GUIAS {
        let mut ids: Vec<Id> = boas.iter().map(|g| g.id).collect();
        ids.sort_unstable();
        let teto = ids[MAXIMO_DE_GUIAS - 1];
        boas.retain(|g| {
            if g.id <= teto {
                return true;
            }
            out.push(Reparo::Guia {
                id: g.id,
                motivo: "demais guias",
                onde: onde.to_string(),
            });
            false
        });
    }
    m.guides = boas;
}
