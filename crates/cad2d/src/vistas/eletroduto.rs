//! Eletrodutos na planta de instalações (E2a): cada eletroduto liga dois pontos por uma linha, ou por
//! um arco que passa pelo meio afastado da flecha. Só sai nas plantas que mostram eletrodutos
//! (`ConteudoDaPlanta::mostra_eletrodutos`). Eletroduto recusado, com um ponto que não sai nesta
//! vista, de tipo que os dois pontos não podem ligar, ou mais perto que 1 mm, sai em silêncio (o aviso
//! é do E4).

use std::collections::HashMap;

use modelo::{
    ApoioDoPonto, ConteudoDaPlanta, Entidade2D, EstadoDoEletroduto, Id, Nivel, Parede,
    PercursoDoEletroduto, Ponto, PontoPlanta, Projeto,
};

use super::construtor::{Construtor, camadas};
use super::parede::ParedeGeo;

/// Distância mínima, em mm, entre os dois pontos para haver eletroduto a desenhar.
const DISTANCIA_MINIMA_MM: f64 = 1.0;
/// Flecha menor que isso, em mm (em módulo), é reta.
const FLECHA_DE_RETA_MM: f64 = 0.5;

/// Desenha os eletrodutos do projeto no nível da vista, em ordem de `Id`.
pub(crate) fn desenhar_eletrodutos_na_planta(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    por_parede: &HashMap<Id<Parede>, &ParedeGeo>,
    conteudo: ConteudoDaPlanta,
) {
    let dados_em_folha = projeto.meta().dados_e_tv_em_folha_propria;
    for (id, eletroduto) in projeto.eletrodutos().iter() {
        if eletroduto.estado == EstadoDoEletroduto::Recusado || !eletroduto.flecha.is_finite() {
            continue;
        }
        let Some((pa, a)) = ponto_na_planta(
            projeto,
            eletroduto.a,
            nivel,
            por_parede,
            conteudo,
            dados_em_folha,
        ) else {
            continue;
        };
        let Some((pb, b)) = ponto_na_planta(
            projeto,
            eletroduto.b,
            nivel,
            por_parede,
            conteudo,
            dados_em_folha,
        ) else {
            continue;
        };
        if !modelo::podem_ser_ligados(pa.tipo, pb.tipo) {
            continue;
        }
        let d = (b.x - a.x).hypot(b.y - a.y);
        if !d.is_finite() || d < DISTANCIA_MINIMA_MM {
            continue;
        }
        let eid = c.id(id.uuid(), "eletroduto", 0);
        let (a, b) = ((a.x, a.y), (b.x, b.y));
        // A flecha passa do meio da reta (d/2) não desenha uma curva mais funda que a metade.
        let flecha = eletroduto.flecha.clamp(-d / 2.0, d / 2.0);
        // O tracejado só vai numa entidade que saiu (a linha ou o arco que a função desenhou).
        let desenhado = if flecha.abs() < FLECHA_DE_RETA_MM {
            c.linha(eid, camadas::ELETRODUTO, a, b)
        } else {
            desenhar_arco(c, eid, a, b, d, flecha)
        };
        if desenhado && eletroduto.percurso == PercursoDoEletroduto::Piso {
            c.tracejar(eid);
        }
    }
}

/// O ponto e a posição dele na planta, se o símbolo dele sai nesta vista (a mesma regra de
/// `pontos.rs`: a parede tem de ser desenhada, ou o comodo do piso ou do forro tem de estar no nível).
fn ponto_na_planta<'p>(
    projeto: &'p Projeto,
    id: Id<Ponto>,
    nivel: Option<Id<Nivel>>,
    por_parede: &HashMap<Id<Parede>, &ParedeGeo>,
    conteudo: ConteudoDaPlanta,
    dados_em_folha: bool,
) -> Option<(&'p Ponto, PontoPlanta)> {
    let ponto = projeto.pontos().obter(id)?;
    if !conteudo.mostra_ponto(ponto.tipo, dados_em_folha) {
        return None;
    }
    match ponto.apoio {
        ApoioDoPonto::Parede { parede, .. } => {
            if !por_parede.contains_key(&parede) {
                return None;
            }
        }
        ApoioDoPonto::Forro { comodo, .. } | ApoioDoPonto::Piso { comodo, .. } => {
            let cmd = projeto.obter(comodo)?;
            if nivel.is_some_and(|n| cmd.nivel != n) {
                return None;
            }
        }
    }
    let posicao = modelo::posicao_do_ponto_em_planta(projeto, ponto)?;
    Some((ponto, posicao))
}

/// Arco que liga `a` a `b` e passa pelo meio afastado `flecha` mm (com sinal: positivo à esquerda de
/// quem vai de `a` para `b`). `d` é a distância entre eles. Ângulos em graus, anti-horário, do início
/// ao fim, como `Construtor::arco`: com `flecha > 0` o início é o de `b` e o fim o de `a`; com
/// `flecha < 0`, ao contrário.
fn desenhar_arco(
    c: &mut Construtor<'_>,
    eid: Id<Entidade2D>,
    a: (f64, f64),
    b: (f64, f64),
    d: f64,
    flecha: f64,
) -> bool {
    let (mx, my) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let (ux, uy) = ((b.0 - a.0) / d, (b.1 - a.1) / d);
    let (nx, ny) = (-uy, ux);
    let raio = (d * d / 4.0 + flecha * flecha) / (2.0 * flecha.abs());
    let deslocamento = flecha - flecha.signum() * raio;
    let centro = (mx + nx * deslocamento, my + ny * deslocamento);
    let angulo = |p: (f64, f64)| {
        (p.1 - centro.1)
            .atan2(p.0 - centro.0)
            .to_degrees()
            .rem_euclid(360.0)
    };
    let (inicio, fim) = if flecha > 0.0 {
        (angulo(b), angulo(a))
    } else {
        (angulo(a), angulo(b))
    };
    c.arco(eid, camadas::ELETRODUTO, centro, raio, inicio, fim)
}
