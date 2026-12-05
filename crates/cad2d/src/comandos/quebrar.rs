//! Quebrar (`BR`, `BREAK`) e alongar (`LEN`, `LENGTHEN`).
//!
//! # Quebrar (E9, E10)
//!
//! - **Um ponto** ([`quebrar_em_ponto`], o `@` do AutoCAD): divide o objeto em dois, sem tirar nada
//!   (E10). Serve para linha, arco e polilinha aberta; o círculo e a polilinha fechada recusam
//!   (`CirculoPrecisaDeDoisPontos`).
//! - **Dois pontos** ([`quebrar`]): tira o trecho entre eles. Os pontos são levados ao ponto mais
//!   perto do objeto. Linha e polilinha abertas: o que sobra são até duas partes. **Círculo e
//!   objeto fechado**: tira-se o trecho do primeiro ao segundo ponto **no sentido do desenho**
//!   (anti-horário no círculo) e sobra um arco ou uma polilinha aberta (E9: uma parte).
//! - A primeira parte guarda o `Id`; as outras são entidades novas com as mesmas propriedades,
//!   logo depois dela na lista. O resultado diz quantas partes sobraram (aviso).
//! - Camada travada, desligada ou congelada: não se quebra. Texto, hachura, cota e bloco recusam.
//!
//! # Alongar
//!
//! Muda o comprimento de **linha, arco ou polilinha aberta** pela ponta mais perto do clique:
//! [`ModoDeAlongar::Acrescimo`] (positivo estende, negativo encurta), [`ModoDeAlongar::Porcentagem`]
//! (100 não muda) e [`ModoDeAlongar::Total`] (comprimento final). A extensão continua o último
//! trecho (reta na tangente, arco no mesmo círculo) e **não dá a volta** (um arco não passa de uma
//! volta menos a tolerância); o encurtamento pode atravessar vários trechos da polilinha. O modo
//! dinâmico do AutoCAD é interativo e fica para a camada de interface.

use std::f64::consts::TAU;

use modelo::{Documento2D, Entidade2D, Forma2D, Id, Ponto2D};

use crate::edicao::geometria::no_plano;
use crate::edicao::{Recusa, ResultadoEdicao};
use crate::indice::IndiceEntidades;

use super::MotivoDeComando;
use super::base::{Contexto, Plano, Regras, efetivar, resolver_alvos};
use super::geo::{
    Caminho, Elevacao, Origem, Trecho, angulo, bojo_de, dist, em_polar, finito, p, tolerancia,
};
use super::motivo::invalido;

fn recusa(m: MotivoDeComando) -> ResultadoEdicao {
    ResultadoEdicao::recusado(Recusa::Comando(m))
}

const EPS_S: f64 = 1e-9;

/// A entidade, o caminho dela e de onde veio; recusa com o motivo se o tipo não serve.
fn caminho_do_alvo(
    e: &Entidade2D,
    comando: &'static str,
) -> Result<(Caminho, Origem), MotivoDeComando> {
    if !no_plano(e) {
        return Err(MotivoDeComando::ForaDoPlano);
    }
    Caminho::de_forma(&e.forma).ok_or_else(|| match e.forma {
        Forma2D::Linha(_) | Forma2D::Arco(_) | Forma2D::Circulo(_) | Forma2D::Polilinha(_) => {
            MotivoDeComando::GeometriaDegenerada
        }
        _ => MotivoDeComando::TipoNaoSuportado {
            tipo: e.nome_dxf().to_owned(),
            comando,
        },
    })
}

/// Divide `id` em dois no ponto (E10).
pub fn quebrar_em_ponto(
    documento: &mut Documento2D,
    id: Id<Entidade2D>,
    ponto: Ponto2D,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    quebrar_geral(documento, id, ponto, None, ctx)
}

/// Quebra `id` tirando o trecho entre `p1` e `p2` (E9).
pub fn quebrar(
    documento: &mut Documento2D,
    id: Id<Entidade2D>,
    p1: Ponto2D,
    p2: Ponto2D,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    quebrar_geral(documento, id, p1, Some(p2), ctx)
}

fn quebrar_geral(
    documento: &mut Documento2D,
    id: Id<Entidade2D>,
    p1: Ponto2D,
    p2: Option<Ponto2D>,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if !(finito(p1) && p2.is_none_or(finito)) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    let indice = IndiceEntidades::novo(documento);
    let regras = Regras::novo(documento);
    let alvos = resolver_alvos(documento, &indice, &regras, &[id], true);
    if alvos.esta_vazio() {
        return ResultadoEdicao::recusado(alvos.recusa());
    }
    let Some(e) = indice.entidade(documento, id) else {
        return ResultadoEdicao::recusado(Recusa::EntidadeForaDoDocumento);
    };
    let (cam, origem) = match caminho_do_alvo(e, "quebrar") {
        Ok(x) => x,
        Err(m) => return recusa(m),
    };
    let n = cam.n() as f64;
    let Some((s1, _, _)) = cam.mais_proximo(p1) else {
        return recusa(MotivoDeComando::PontoSemTrecho);
    };
    let s2 = match p2 {
        Some(q) => match cam.mais_proximo(q) {
            Some((s, _, _)) => s,
            None => return recusa(MotivoDeComando::PontoSemTrecho),
        },
        None => s1,
    };
    // As faixas do caminho que sobram, em parâmetros.
    let faixas: Vec<(f64, f64)> = if cam.fechado {
        if (s1 - s2).abs() <= EPS_S || (s1 - s2).abs() >= n - EPS_S {
            return recusa(if origem == Origem::Circulo {
                MotivoDeComando::CirculoPrecisaDeDoisPontos
            } else {
                MotivoDeComando::QuebraSemEfeito
            });
        }
        // Tira de s1 até s2 no sentido do desenho; sobra de s2 até s1 (dando a volta).
        vec![(s2, if s2 < s1 { s1 } else { s1 + n })]
    } else {
        let (lo, hi) = if s1 <= s2 { (s1, s2) } else { (s2, s1) };
        let mut v = Vec::new();
        if lo > EPS_S {
            v.push((0.0, lo));
        }
        if hi < n - EPS_S {
            v.push((hi, n));
        }
        v
    };
    // Sem faixa, ou uma só que é o objeto inteiro (os pontos caíram na mesma ponta): nada muda.
    let inteiro =
        !cam.fechado && faixas.len() == 1 && faixas[0].0 <= EPS_S && faixas[0].1 >= n - EPS_S;
    if faixas.is_empty() || inteiro {
        return recusa(MotivoDeComando::QuebraSemEfeito);
    }
    let pedacos: Vec<Caminho> = faixas
        .into_iter()
        .map(|(a, b)| cam.extrair(a, b))
        .filter(|c| !c.trechos.is_empty())
        .collect();
    if pedacos.is_empty() {
        return recusa(MotivoDeComando::QuebraSemEfeito);
    }
    let modelo_poli = match &e.forma {
        Forma2D::Polilinha(pl) => Some(pl),
        _ => None,
    };
    let mut formas: Vec<Forma2D> = Vec::new();
    let z = Elevacao::da_forma(&e.forma);
    for c in &pedacos {
        match c.para_forma(origem, modelo_poli, &z) {
            Some(f) => formas.push(f),
            None => return recusa(MotivoDeComando::GeometriaDegenerada),
        }
    }
    let quantas = formas.len();
    let mut it = formas.into_iter();
    let mut depois = e.clone();
    depois.forma = it.next().expect("há uma parte");
    let extras: Vec<Entidade2D> = it
        .map(|f| Entidade2D::com_propriedades(f, e.comuns.clone()))
        .collect();
    let mut plano = Plano::default();
    plano.trocar_com_extras(e, depois, extras);
    plano.avisar(format!(
        "O objeto ficou em {quantas} {}.",
        if quantas == 1 { "parte" } else { "partes" }
    ));
    drop(indice);
    efetivar(documento, plano, ctx, true)
}

// ---------------------------------------------------------------------------------------
// Alongar
// ---------------------------------------------------------------------------------------

/// Como alongar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ModoDeAlongar {
    /// Soma este comprimento (negativo encurta).
    Acrescimo(f64),
    /// O comprimento final é esta porcentagem do atual (100 não muda).
    Porcentagem(f64),
    /// O comprimento final.
    Total(f64),
}

/// Alonga cada objeto `(id, clique)` pela ponta mais perto do clique.
pub fn alongar(
    documento: &mut Documento2D,
    alvos: &[(Id<Entidade2D>, Ponto2D)],
    modo: ModoDeAlongar,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    let valor = match modo {
        ModoDeAlongar::Acrescimo(v) | ModoDeAlongar::Porcentagem(v) | ModoDeAlongar::Total(v) => v,
    };
    if !valor.is_finite() || alvos.iter().any(|(_, q)| !finito(*q)) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    match modo {
        ModoDeAlongar::Porcentagem(v) if v <= 0.0 => {
            return recusa(invalido("A porcentagem deve ser maior que zero."));
        }
        ModoDeAlongar::Total(v) if v <= 0.0 => {
            return recusa(invalido("O comprimento total deve ser maior que zero."));
        }
        _ => {}
    }
    if alvos.is_empty() {
        return ResultadoEdicao::recusado(Recusa::NadaSelecionado);
    }
    let indice = IndiceEntidades::novo(documento);
    let regras = Regras::novo(documento);
    let ids: Vec<Id<Entidade2D>> = alvos.iter().map(|(id, _)| *id).collect();
    let resolvidos = resolver_alvos(documento, &indice, &regras, &ids, true);
    if resolvidos.esta_vazio() {
        return ResultadoEdicao::recusado(resolvidos.recusa());
    }
    let cliques: std::collections::HashMap<Id<Entidade2D>, Ponto2D> =
        alvos.iter().rev().copied().collect();
    let mut plano = Plano::default();
    let mut falhas: Vec<String> = Vec::new();
    let mut primeiro: Option<MotivoDeComando> = None;
    for (id, _) in &resolvidos.ids {
        let Some(e) = indice.entidade(documento, *id) else {
            continue;
        };
        let resultado = caminho_do_alvo(e, "alongar").and_then(|(cam, origem)| {
            if cam.fechado {
                return Err(MotivoDeComando::TipoNaoSuportado {
                    tipo: format!("{} fechado", e.nome_dxf()),
                    comando: "alongar",
                });
            }
            let total = cam.comprimento();
            let delta = match modo {
                ModoDeAlongar::Acrescimo(v) => v,
                ModoDeAlongar::Porcentagem(v) => total * v / 100.0 - total,
                ModoDeAlongar::Total(v) => v - total,
            };
            if delta.abs() <= tolerancia(cam.inicio().unwrap_or(p(0.0, 0.0))) {
                return Err(MotivoDeComando::SemEfeito);
            }
            let (Some(ini), Some(fim)) = (cam.inicio(), cam.fim()) else {
                return Err(MotivoDeComando::GeometriaDegenerada);
            };
            let q = cliques[id];
            let no_fim = dist(q, fim) <= dist(q, ini);
            let novo = alongar_caminho(&cam, no_fim, delta)?;
            let modelo_poli = match &e.forma {
                Forma2D::Polilinha(pl) => Some(pl),
                _ => None,
            };
            novo.para_forma(origem, modelo_poli, &Elevacao::da_forma(&e.forma))
                .ok_or(MotivoDeComando::GeometriaDegenerada)
        });
        match resultado {
            Ok(forma) => {
                let mut depois = e.clone();
                depois.forma = forma;
                plano.trocar(e, depois);
            }
            Err(m) => {
                falhas.push(format!("{}: {m}", e.nome_dxf()));
                primeiro.get_or_insert(m);
            }
        }
    }
    drop(indice);
    if plano.vazio() {
        let mut r = recusa(primeiro.unwrap_or(MotivoDeComando::SemEfeito));
        for f in falhas {
            r.avisar(f);
        }
        return r;
    }
    for f in falhas {
        plano.avisar(f);
    }
    let mut r = efetivar(documento, plano, ctx, true);
    if r.mudou {
        resolvidos.avisar(&mut r);
    }
    r
}

/// O parâmetro `s` do ponto que está a `comprimento` do começo do caminho.
fn param_a(c: &Caminho, comprimento: f64) -> f64 {
    let mut resta = comprimento;
    for (i, t) in c.trechos.iter().enumerate() {
        let l = t.comprimento();
        if resta <= l || i + 1 == c.trechos.len() {
            let f = if l > 0.0 {
                (resta / l).clamp(0.0, 1.0)
            } else {
                0.0
            };
            return i as f64 + f;
        }
        resta -= l;
    }
    0.0
}

/// O caminho com a ponta (fim ou começo) mudada de `delta` (positivo estende; negativo encurta).
fn alongar_caminho(c: &Caminho, no_fim: bool, delta: f64) -> Result<Caminho, MotivoDeComando> {
    let n = c.n();
    let total = c.comprimento();
    if delta < 0.0 {
        let fica = total + delta;
        if fica.is_nan() || fica <= tolerancia(c.inicio().unwrap_or(p(0.0, 0.0))) {
            return Err(invalido("O comprimento final não seria positivo."));
        }
        let novo = if no_fim {
            c.extrair(0.0, param_a(c, fica))
        } else {
            c.extrair(param_a(c, -delta), n as f64)
        };
        return if novo.trechos.is_empty() {
            Err(MotivoDeComando::GeometriaDegenerada)
        } else {
            Ok(novo)
        };
    }
    let k = if no_fim { n - 1 } else { 0 };
    let t = c.trechos[k];
    let novo_trecho = match t.arco() {
        None => {
            let l = t.corda();
            let (dx, dy) = ((t.b.x - t.a.x) / l, (t.b.y - t.a.y) / l);
            if no_fim {
                Trecho::reto(t.a, p(t.b.x + dx * delta, t.b.y + dy * delta))
            } else {
                Trecho::reto(p(t.a.x - dx * delta, t.a.y - dy * delta), t.b)
            }
        }
        Some(a) => {
            let extra = delta / a.r;
            let nova_varre = a.varre + extra;
            if nova_varre >= TAU - 1e-9 {
                return Err(invalido("O arco passaria de uma volta."));
            }
            let sinal = t.bojo.signum();
            let (a_novo, b_novo) = if no_fim {
                (t.a, em_polar(a.c, a.r, angulo(a.c, t.b) + sinal * extra))
            } else {
                (em_polar(a.c, a.r, angulo(a.c, t.a) - sinal * extra), t.b)
            };
            Trecho {
                a: a_novo,
                b: b_novo,
                bojo: bojo_de(sinal * nova_varre),
            }
        }
    };
    if !novo_trecho.valido() {
        return Err(MotivoDeComando::GeometriaDegenerada);
    }
    let mut novo = c.clone();
    novo.trechos[k] = novo_trecho;
    Ok(novo)
}
