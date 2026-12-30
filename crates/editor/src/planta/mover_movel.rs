//! Mover um móvel pela planta: a conta pura do passo que anda o móvel e, quando ele chega perto de
//! uma parede, cola nela (o vínculo `encostado_em`). Não toca no projeto: quem grava é o plano de
//! `objeto_do_modelo.rs`.

use std::collections::BTreeSet;

use modelo::{Fase, Id, Movel, Parede, PontoPlanta, Projeto, Transformacao};

use crate::encaixe::{TOLERANCIA_DE_ANGULO_GRAUS, eixo};
use crate::sessao::caixa_do_movel::faixas_do_movel;

/// Até onde o móvel cola sozinho na parede quando o mouse o leva (mm).
pub(crate) const ALCANCE_DA_COLA_MM: f64 = 20.0;
/// Até onde um móvel digitado (`@x,y`) fica encostado: só o encosto exato, com 1 mm de folga.
pub(crate) const ALCANCE_DO_VINCULO_MM: f64 = 1.0;

/// Folga (mm) para a sobreposição mínima entre as costas e o comprimento da parede.
const SOBREPOSICAO_MINIMA_MM: f64 = 1.0;
/// Diferença (mm) abaixo da qual duas distâncias de parede são empate.
const TOL_EMPATE_MM: f64 = 1e-6;
/// Diferença abaixo da qual a rotação do móvel conta como só em Z.
const TOL_ROTACAO: f64 = 1e-6;

/// De onde veio o ponto que moveu o móvel: o mouse cola na parede perto; o digitado não move o
/// móvel para colar, só fica encostado se já estava a 1 mm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ComoVeioOPonto {
    Mouse,
    Digitado,
}

/// A parede que cola o móvel: (|s|, parede, normal para fora `o`, s com sinal).
type Melhor = (f64, Id<Parede>, (f64, f64), f64);

/// O móvel depois do passo: a posição nova e a parede em que ele encosta (se encosta).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MovelMovido {
    pub posicao: Transformacao,
    pub encostado_em: Option<Id<Parede>>,
}

/// Ponto local (x, y) do móvel no plano (mm), com a posição `t` dele. É a conta das costas do D2,
/// também usada por `moveis_da_parede.rs`.
pub(crate) fn ponto_no_mundo(t: &Transformacao, x: f64, y: f64) -> PontoPlanta {
    let r = t.rotacao;
    let u = t.translacao;
    PontoPlanta {
        x: r[0][0] * x + r[0][1] * y + u[0],
        y: r[1][0] * x + r[1][1] * y + u[1],
    }
}

/// Anda o `movel` por `d` (mm, no plano). `movidas` são as paredes que andam junto na mesma
/// operação; `cantos` diz onde cada parede fica depois do plano. `None` se o móvel não existe.
pub(crate) fn mover_movel(
    projeto: &Projeto,
    movel: Id<Movel>,
    d: (f64, f64),
    como: ComoVeioOPonto,
    movidas: &BTreeSet<Id<Parede>>,
    cantos: &dyn Fn(Id<Parede>) -> Option<(PontoPlanta, PontoPlanta)>,
) -> Option<MovelMovido> {
    let m = projeto.moveis().obter(movel)?;
    let mut posicao = m.posicao;
    posicao.translacao[0] += d.0;
    posicao.translacao[1] += d.1;
    // Parede e móvel selecionados juntos: o vínculo fica e o móvel só anda `d`.
    if let Some(p) = m.encostado_em.filter(|p| movidas.contains(p)) {
        return Some(MovelMovido {
            posicao,
            encostado_em: Some(p),
        });
    }
    let sem_vinculo = || {
        Some(MovelMovido {
            posicao,
            encostado_em: None,
        })
    };
    let Some(faixas) = faixas_do_movel(projeto, movel) else {
        return sem_vinculo();
    };
    if (posicao.rotacao[2][2] - 1.0).abs() > TOL_ROTACAO {
        return sem_vinculo();
    }
    let r = posicao.rotacao;
    // Local (x, y) do móvel para o mundo, no plano.
    let no_mundo = |x: f64, y: f64| ponto_no_mundo(&posicao, x, y);
    // As costas: a reta `y = faixas.y.1` do móvel. Para trás (em +Y do móvel) é `yw`.
    let yw = (r[0][1], r[1][1]);
    let (xa, xb) = faixas.x;
    let yc = faixas.y.1;
    let costas_a = no_mundo(xa, yc);
    let costas_b = no_mundo(xb, yc);
    let meio = no_mundo((xa + xb) / 2.0, yc);
    let cos_limite = TOLERANCIA_DE_ANGULO_GRAUS.to_radians().cos();
    let alcance = match como {
        ComoVeioOPonto::Mouse => ALCANCE_DA_COLA_MM,
        ComoVeioOPonto::Digitado => ALCANCE_DO_VINCULO_MM,
    };
    // A melhor parede: (|s|, Id, normal para fora `o`, s com sinal).
    let mut melhor: Option<Melhor> = None;
    // O pavimento do móvel: a parede só vale se é do mesmo andar (construcao.rs, detectar contornos).
    let vista = projeto.vista();
    let mais_baixo = vista.nivel_mais_baixo();
    let nivel_do_movel = projeto
        .ambientes()
        .obter(m.ambiente)
        .and_then(|a| a.nivel)
        .or(mais_baixo);
    for (id, w) in projeto.paredes().iter() {
        if w.ambiente != m.ambiente || w.fase == Fase::Demolir {
            continue;
        }
        if vista.nivel_da_parede(w).or(mais_baixo) != nivel_do_movel {
            continue;
        }
        let Some((ini, fim)) = cantos(id) else {
            continue;
        };
        let mut copia = w.clone();
        copia.inicio = ini;
        copia.fim = fim;
        let Some(e) = eixo(&copia) else {
            continue;
        };
        // A face 0 fica em -n (para fora pelo lado de menos), a face 1 em +n.
        for (i, sinal) in [(0usize, -1.0_f64), (1, 1.0)] {
            let o = (sinal * e.n[0], sinal * e.n[1]);
            // Paralela: as costas apontam para dentro da parede (para trás = contra `o`).
            if yw.0 * o.0 + yw.1 * o.1 > -cos_limite {
                continue;
            }
            // Plano da face: dot(p, n) = dot(inicio, n) + faces[i].
            let c = e.inicio[0] * e.n[0] + e.inicio[1] * e.n[1] + e.faces[i];
            let s = sinal * ((meio.x * e.n[0] + meio.y * e.n[1]) - c);
            // As costas têm de cair no comprimento da parede (mais de 1 mm em comum).
            let p_a = (costas_a.x - e.inicio[0]) * e.d[0] + (costas_a.y - e.inicio[1]) * e.d[1];
            let p_b = (costas_b.x - e.inicio[0]) * e.d[0] + (costas_b.y - e.inicio[1]) * e.d[1];
            let (lo, hi) = (p_a.min(p_b), p_a.max(p_b));
            if hi.min(e.comprimento) - lo.max(0.0) <= SOBREPOSICAO_MINIMA_MM {
                continue;
            }
            if s.abs() > alcance + 1e-6 {
                continue;
            }
            let troca = match melhor {
                None => true,
                Some((abs, pid, _, _)) => {
                    if (s.abs() - abs).abs() <= TOL_EMPATE_MM {
                        id < pid
                    } else {
                        s.abs() < abs
                    }
                }
            };
            if troca {
                melhor = Some((s.abs(), id, o, s));
            }
        }
    }
    let Some((_, parede, o, s)) = melhor else {
        return sem_vinculo();
    };
    // O mouse cola: anda `-s * o` até a costa tocar a face. O digitado não muda a posição.
    if como == ComoVeioOPonto::Mouse {
        posicao.translacao[0] -= s * o.0;
        posicao.translacao[1] -= s * o.1;
    }
    Some(MovelMovido {
        posicao,
        encostado_em: Some(parede),
    })
}
