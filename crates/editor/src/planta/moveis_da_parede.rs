//! Os móveis quando as paredes da planta mudam: a parede movida leva junto o móvel encostado nela
//! (ele anda a mesma `d`); uma parede que só esticou, encurtou ou girou solta o móvel (ele fica
//! onde está e perde o encosto, com aviso); e um móvel que encostava numa parede movida, sem
//! vínculo, fica onde está e avisa para conferir. Quem grava é o plano de `objeto_do_modelo.rs`.

use std::collections::BTreeSet;

use modelo::{Id, Movel, Parede, PontoPlanta, Projeto};

use super::mover_movel::{ponto_no_mundo, MovelMovido};
use super::objeto_do_modelo::Plano;
use crate::encaixe::{eixo, TOLERANCIA_DE_ANGULO_GRAUS};
use crate::selecao::Item;
use crate::sessao::caixa_do_movel::{faixas_do_movel, FaixasDoMovel};

/// Folga (mm) usada em três contas: a costa pode passar até 1 mm do comprimento da parede; a face
/// fica a até 1 mm do lado do móvel; e a sobreposição ao longo da parede tem de passar de 1 mm.
const FOLGA_MM: f64 = 1.0;
/// Quantos avisos de móvel saem; os demais viram uma linha só.
const AVISOS_DE_MOVEL: usize = 5;

/// O que acontece com um móvel que não foi escolhido na operação.
enum Destino {
    /// Anda com a parede movida (passo 1); a translação já está somada.
    Anda(MovelMovido),
    /// Fica onde está e perde o encosto (passo 2), com o aviso.
    Solta(String),
    /// Fica onde está; o aviso, se houver, diz que ele encostava na parede movida (passo 3).
    Fica(Option<String>),
}

/// Para cada móvel do projeto que não está em `escolhidos`, na ordem do `Id`, decide o que as
/// paredes de `movidas` (andando `d` mm) fazem com ele, e grava o que muda em `plano.moveis`.
/// Móvel sem vínculo longe da parede não muda. Até 5 avisos de móvel; o resto vira uma linha.
pub(crate) fn acompanhar_moveis(
    projeto: &Projeto,
    plano: &mut Plano,
    movidas: &BTreeSet<Id<Parede>>,
    d: (f64, f64),
    escolhidos: &BTreeSet<Id<Movel>>,
) {
    // Movimento zero com parede movida não mexe nos móveis. Sem parede movida (esticar, ou mover só
    // móveis), a conta segue: as paredes do plano são as que mudaram.
    if d == (0.0, 0.0) && !movidas.is_empty() {
        return;
    }
    let mut avisos: Vec<String> = Vec::new();
    for (id, m) in projeto.moveis().iter() {
        if escolhidos.contains(&id) {
            continue;
        }
        match decidir(projeto, plano, movidas, d, id, m) {
            Destino::Anda(movido) => {
                plano.moveis.insert(id, movido);
            }
            Destino::Solta(aviso) => {
                plano.moveis.insert(
                    id,
                    MovelMovido {
                        posicao: m.posicao,
                        encostado_em: None,
                    },
                );
                avisos.push(aviso);
            }
            Destino::Fica(Some(aviso)) => avisos.push(aviso),
            Destino::Fica(None) => {}
        }
    }
    let total = avisos.len();
    plano
        .avisos
        .extend(avisos.into_iter().take(AVISOS_DE_MOVEL));
    if total > AVISOS_DE_MOVEL {
        let resto = total - AVISOS_DE_MOVEL;
        let palavra = if resto == 1 { "móvel" } else { "móveis" };
        plano
            .avisos
            .push(format!("E mais {resto} {palavra} para conferir."));
    }
}

/// Os móveis que o pedido seleciona. Eles têm a própria conta (`mover_movel`) e ficam de fora
/// de `acompanhar_moveis`.
pub(crate) fn movels_do_pedido(itens: &[Item]) -> BTreeSet<Id<Movel>> {
    itens
        .iter()
        .filter_map(|i| match i {
            Item::Movel(m) => Some(*m),
            _ => None,
        })
        .collect()
}

/// A regra, na ordem: passo 1 (encostado numa parede movida), passo 2 (encostado numa parede que
/// mudou sem andar) e passo 3 (de frente para uma parede movida na posição antiga).
fn decidir(
    projeto: &Projeto,
    plano: &Plano,
    movidas: &BTreeSet<Id<Parede>>,
    d: (f64, f64),
    id: Id<Movel>,
    m: &Movel,
) -> Destino {
    if m.encostado_em.is_some_and(|p| movidas.contains(&p)) {
        let mut posicao = m.posicao;
        posicao.translacao[0] += d.0;
        posicao.translacao[1] += d.1;
        return Destino::Anda(MovelMovido {
            posicao,
            encostado_em: m.encostado_em,
        });
    }
    if let Some(destino) = passo_2(projeto, plano, id, m) {
        return destino;
    }
    let aviso = encostava_na_parede_movida(projeto, movidas, id, m).then(|| {
        format!(
            "O móvel «{}» encostava na parede movida e ficou onde estava: confira.",
            m.nome
        )
    });
    Destino::Fica(aviso)
}

/// Passo 2: a parede em que o móvel encosta está no plano e não andou. `None` quando ela não
/// girou nem ficou sem espaço para as costas: segue para o passo 3.
fn passo_2(projeto: &Projeto, plano: &Plano, id: Id<Movel>, m: &Movel) -> Option<Destino> {
    let pid = m.encostado_em?;
    let &(ini, fim) = plano.paredes.get(&pid)?;
    let antiga = projeto.paredes().obter(pid)?;
    let du = direcao(antiga.inicio, antiga.fim)?;
    let dn = direcao(ini, fim)?;
    let cos_limite = TOLERANCIA_DE_ANGULO_GRAUS.to_radians().cos();
    // Parede invertida: a direção nova aponta para o lado oposto e o produto dá -1.
    if du.0 * dn.0 + du.1 * dn.1 < cos_limite {
        return Some(Destino::Solta(format!(
            "O móvel «{}» ficou onde estava e não está mais encostado: a parede dele mudou de direção.",
            m.nome
        )));
    }
    let faixas = faixas_do_movel(projeto, id)?;
    let costas = costas_do_movel(m, &faixas);
    let fora_nova = fora_da_parede(costas, ini, dn, comprimento(ini, fim));
    let fora_antiga = fora_da_parede(
        costas,
        antiga.inicio,
        du,
        comprimento(antiga.inicio, antiga.fim),
    );
    if fora_nova && !fora_antiga {
        return Some(Destino::Solta(format!(
            "O móvel «{}» ficou onde estava e não está mais encostado: ele não cabe mais na parede.",
            m.nome
        )));
    }
    None
}

/// Passo 3: algum lado da caixa do móvel fica de frente para uma face de uma parede movida (na
/// posição antiga), a até 1 mm dela, com mais de 1 mm em comum ao longo da parede. Vale só no
/// mesmo ambiente e no mesmo pavimento.
fn encostava_na_parede_movida(
    projeto: &Projeto,
    movidas: &BTreeSet<Id<Parede>>,
    id: Id<Movel>,
    m: &Movel,
) -> bool {
    let Some(faixas) = faixas_do_movel(projeto, id) else {
        return false;
    };
    let lados = lados_da_caixa(m, &faixas);
    let cos_limite = TOLERANCIA_DE_ANGULO_GRAUS.to_radians().cos();
    let vista = projeto.vista();
    let mais_baixo = vista.nivel_mais_baixo();
    let nivel_do_movel = projeto
        .ambientes()
        .obter(m.ambiente)
        .and_then(|a| a.nivel)
        .or(mais_baixo);
    for pid in movidas {
        let Some(w) = projeto.paredes().obter(*pid) else {
            continue;
        };
        if w.ambiente != m.ambiente || vista.nivel_da_parede(w).or(mais_baixo) != nivel_do_movel {
            continue;
        }
        let Some(e) = eixo(w) else {
            continue;
        };
        for (i, sinal) in [(0usize, -1.0_f64), (1, 1.0)] {
            let o = (sinal * e.n[0], sinal * e.n[1]);
            let c = e.inicio[0] * e.n[0] + e.inicio[1] * e.n[1] + e.faces[i];
            for (a, b, q) in lados {
                // De frente: a normal do lado aponta contra a normal de fora da face.
                if q.0 * o.0 + q.1 * o.1 > -cos_limite {
                    continue;
                }
                let meio = PontoPlanta {
                    x: (a.x + b.x) / 2.0,
                    y: (a.y + b.y) / 2.0,
                };
                let s = sinal * ((meio.x * e.n[0] + meio.y * e.n[1]) - c);
                if s.abs() > FOLGA_MM + 1e-6 {
                    continue;
                }
                let no_eixo =
                    |p: PontoPlanta| (p.x - e.inicio[0]) * e.d[0] + (p.y - e.inicio[1]) * e.d[1];
                let (pa, pb) = (no_eixo(a), no_eixo(b));
                if pa.max(pb).min(e.comprimento) - pa.min(pb).max(0.0) > FOLGA_MM {
                    return true;
                }
            }
        }
    }
    false
}

/// As costas do móvel no plano: os dois cantos de trás (y = `faixas.y.1`), como em `mover_movel`.
fn costas_do_movel(m: &Movel, f: &FaixasDoMovel) -> (PontoPlanta, PontoPlanta) {
    (
        ponto_no_mundo(&m.posicao, f.x.0, f.y.1),
        ponto_no_mundo(&m.posicao, f.x.1, f.y.1),
    )
}

/// Os quatro lados da caixa do móvel no plano: (ponta, ponta, normal para fora do móvel).
fn lados_da_caixa(m: &Movel, f: &FaixasDoMovel) -> [(PontoPlanta, PontoPlanta, (f64, f64)); 4] {
    let r = m.posicao.rotacao;
    let normal = |nx: f64, ny: f64| (r[0][0] * nx + r[0][1] * ny, r[1][0] * nx + r[1][1] * ny);
    let (x0, x1) = f.x;
    let (y0, y1) = f.y;
    let p = |x: f64, y: f64| ponto_no_mundo(&m.posicao, x, y);
    [
        (p(x0, y1), p(x1, y1), normal(0.0, 1.0)),
        (p(x0, y0), p(x1, y0), normal(0.0, -1.0)),
        (p(x1, y0), p(x1, y1), normal(1.0, 0.0)),
        (p(x0, y0), p(x0, y1), normal(-1.0, 0.0)),
    ]
}

/// A projeção de `costas` sobre a parede (a partir de `ini`, na direção `u`, de `comp` mm) sai do
/// intervalo `-FOLGA_MM .. comp + FOLGA_MM`.
fn fora_da_parede(
    costas: (PontoPlanta, PontoPlanta),
    ini: PontoPlanta,
    u: (f64, f64),
    comp: f64,
) -> bool {
    let no_eixo = |p: PontoPlanta| (p.x - ini.x) * u.0 + (p.y - ini.y) * u.1;
    let (a, b) = (no_eixo(costas.0), no_eixo(costas.1));
    a.min(b) < -FOLGA_MM || a.max(b) > comp + FOLGA_MM
}

/// Direção unitária de `a` até `b`; `None` quando os dois pontos coincidem.
fn direcao(a: PontoPlanta, b: PontoPlanta) -> Option<(f64, f64)> {
    let c = comprimento(a, b);
    (c > 1e-9).then(|| ((b.x - a.x) / c, (b.y - a.y) / c))
}

fn comprimento(a: PontoPlanta, b: PontoPlanta) -> f64 {
    ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt()
}
