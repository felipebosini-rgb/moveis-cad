//! Concordância (`F`, `FILLET`) e chanfro (`CHA`, `CHAMFER`) entre duas **linhas** (E1, E2).
//!
//! # Regras
//!
//! - As duas linhas se prolongam até o canto (a interseção das retas). O trecho que **fica** de
//!   cada uma é o do lado do clique (o ponto clicado escolhe a semirreta a partir do canto).
//! - **Raio 0** (`FILLETRAD` 0) e chanfro com as duas distâncias 0: canto vivo. As linhas são
//!   prolongadas ou aparadas até o canto **mesmo com a opção de não aparar** (como o AutoCAD), e
//!   nada novo é criado (E1).
//! - **Raio > 0**: cria um arco tangente às duas, de raio dado (E2). Com `aparar` as linhas
//!   terminam nos pontos de tangência (prolongadas ou aparadas); sem `aparar` elas não mudam
//!   (e a camada travada serve).
//! - **Chanfro**: cria uma linha entre os pontos a `d1` do canto na primeira e `d2` na segunda.
//! - O arco (ou a linha do chanfro) nasce na **camada e com as propriedades da primeira linha**
//!   ([CONFERIR] com o AutoCAD: ele usa a camada atual em algumas versões).
//! - Recusa: retas paralelas ou coincidentes (`SemCanto`), linha curta demais para o raio ou as
//!   distâncias (`NaoCabe`), outra coisa que linha (`TipoNaoSuportado`), números não finitos.
//! - **Não portado**: concordância com arco, círculo ou polilinha (ver o rastreio, decisão 9).

use modelo::{Arco, Documento2D, Entidade2D, Forma2D, Id, Linha, Ponto2D, Vetor3D};

use crate::edicao::geometria::no_plano;
use crate::edicao::{Recusa, ResultadoEdicao};
use crate::indice::IndiceEntidades;

use super::MotivoDeComando;
use super::base::{Contexto, Plano, Regras, efetivar, resolver_alvos};
use super::geo::{Curva, Elevacao, angulo, dist, finito, interseccoes, p, tolerancia};
use super::motivo::invalido;

fn recusa(m: MotivoDeComando) -> ResultadoEdicao {
    ResultadoEdicao::recusado(Recusa::Comando(m))
}

/// Concorda as linhas `a` e `b` (cada uma com o ponto clicado). Ver o módulo.
pub fn concordar(
    documento: &mut Documento2D,
    a: (Id<Entidade2D>, Ponto2D),
    b: (Id<Entidade2D>, Ponto2D),
    raio: f64,
    aparar: bool,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if !raio.is_finite() {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    if raio < 0.0 {
        return recusa(invalido("O raio da concordância não pode ser negativo."));
    }
    canto(documento, a, b, Tipo::Concordancia(raio), aparar, ctx)
}

/// Chanfra as linhas `a` e `b`: `d1` do canto na primeira e `d2` do canto na segunda.
pub fn chanfrar(
    documento: &mut Documento2D,
    a: (Id<Entidade2D>, Ponto2D),
    b: (Id<Entidade2D>, Ponto2D),
    d1: f64,
    d2: f64,
    aparar: bool,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if !(d1.is_finite() && d2.is_finite()) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    if d1 < 0.0 || d2 < 0.0 {
        return recusa(invalido(
            "As distâncias do chanfro não podem ser negativas.",
        ));
    }
    canto(documento, a, b, Tipo::Chanfro(d1, d2), aparar, ctx)
}

#[derive(Clone, Copy)]
enum Tipo {
    Concordancia(f64),
    Chanfro(f64, f64),
}

struct Reta {
    inicio: Ponto2D,
    fim: Ponto2D,
}

fn reta_da(e: &Entidade2D) -> Result<Reta, MotivoDeComando> {
    if !no_plano(e) {
        return Err(MotivoDeComando::ForaDoPlano);
    }
    match &e.forma {
        Forma2D::Linha(l) => {
            let (i, f) = (p(l.inicio.x, l.inicio.y), p(l.fim.x, l.fim.y));
            if !(finito(i) && finito(f)) || dist(i, f) <= tolerancia(i) {
                Err(MotivoDeComando::GeometriaDegenerada)
            } else {
                Ok(Reta { inicio: i, fim: f })
            }
        }
        outra => Err(MotivoDeComando::TipoNaoSuportado {
            tipo: format!("{} (só linha)", e.nome_dxf()),
            comando: if matches!(
                outra,
                Forma2D::Arco(_) | Forma2D::Circulo(_) | Forma2D::Polilinha(_)
            ) {
                "concordar/chanfrar (arco, círculo e polilinha não foram portados)"
            } else {
                "concordar/chanfrar"
            },
        }),
    }
}

/// A semirreta do canto `x` em direção ao clique, o extremo da linha que fica e a distância dele.
struct Lado {
    /// Vetor unitário do canto para o lado que fica.
    u: (f64, f64),
    /// O extremo que fica (o mais longe do canto nessa direção).
    extremo: Ponto2D,
    /// O extremo é o `inicio` da linha original.
    e_inicio: bool,
    /// Distância do canto ao extremo, com sinal (negativa: o extremo está do outro lado).
    alcance: f64,
}

fn lado_de(r: &Reta, x: Ponto2D, clique: Ponto2D) -> Option<Lado> {
    let l = dist(r.inicio, r.fim);
    let d = ((r.fim.x - r.inicio.x) / l, (r.fim.y - r.inicio.y) / l);
    let proj = (clique.x - x.x) * d.0 + (clique.y - x.y) * d.1;
    let s = if proj > 0.0 {
        1.0
    } else if proj < 0.0 {
        -1.0
    } else {
        // Clique no próprio canto: vale a ponta mais longe.
        let (pi, pf) = (
            (r.inicio.x - x.x) * d.0 + (r.inicio.y - x.y) * d.1,
            (r.fim.x - x.x) * d.0 + (r.fim.y - x.y) * d.1,
        );
        if pi.abs() >= pf.abs() {
            pi.signum()
        } else {
            pf.signum()
        }
    };
    if s == 0.0 || !s.is_finite() {
        return None;
    }
    let u = (d.0 * s, d.1 * s);
    let (pi, pf) = (
        (r.inicio.x - x.x) * u.0 + (r.inicio.y - x.y) * u.1,
        (r.fim.x - x.x) * u.0 + (r.fim.y - x.y) * u.1,
    );
    let (extremo, e_inicio, alcance) = if pi >= pf {
        (r.inicio, true, pi)
    } else {
        (r.fim, false, pf)
    };
    Some(Lado {
        u,
        extremo,
        e_inicio,
        alcance,
    })
}

/// A linha `e` com a ponta que fica em `extremo` e a outra em `ponto`; o Z de cada ponto é o da
/// linha original (a elevação não se perde).
fn linha_nova(e: &Entidade2D, extremo: Ponto2D, e_inicio: bool, ponto: Ponto2D) -> Entidade2D {
    let (i, f) = if e_inicio {
        (extremo, ponto)
    } else {
        (ponto, extremo)
    };
    let z = Elevacao::da_forma(&e.forma);
    let mut n = e.clone();
    n.forma = Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(i.x, i.y, z.em(i)),
        fim: Vetor3D::novo(f.x, f.y, z.em(f)),
    });
    n
}

/// As duas entidades são linhas com os mesmos extremos (dentro da tolerância de coincidência)?
fn mesma_linha(a: &Entidade2D, b: &Entidade2D) -> bool {
    let (Forma2D::Linha(x), Forma2D::Linha(y)) = (&a.forma, &b.forma) else {
        return false;
    };
    let igual = |u: Vetor3D, v: Vetor3D| {
        let (pu, pv) = (p(u.x, u.y), p(v.x, v.y));
        dist(pu, pv) <= tolerancia(pu).max(tolerancia(pv)) && u.z == v.z
    };
    igual(x.inicio, y.inicio) && igual(x.fim, y.fim)
}

fn canto(
    documento: &mut Documento2D,
    a: (Id<Entidade2D>, Ponto2D),
    b: (Id<Entidade2D>, Ponto2D),
    tipo: Tipo,
    aparar: bool,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if !(finito(a.1) && finito(b.1)) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    if a.0 == b.0 {
        return recusa(MotivoDeComando::SemCanto);
    }
    // Com raio 0 ou distâncias 0 o canto sempre apara; senão só com a opção.
    let vivo = match tipo {
        Tipo::Concordancia(r) => r == 0.0,
        Tipo::Chanfro(d1, d2) => d1 == 0.0 && d2 == 0.0,
    };
    let altera = aparar || vivo;
    let indice = IndiceEntidades::novo(documento);
    let regras = Regras::novo(documento);
    let alvos = resolver_alvos(documento, &indice, &regras, &[a.0, b.0], altera);
    if alvos.ids.len() < 2 {
        return ResultadoEdicao::recusado(alvos.recusa());
    }
    let (Some(ea), Some(eb)) = (
        indice.entidade(documento, a.0),
        indice.entidade(documento, b.0),
    ) else {
        return ResultadoEdicao::recusado(Recusa::EntidadeForaDoDocumento);
    };
    let lista = alvos.ids[0].1;
    if alvos.ids[1].1 != lista {
        return recusa(invalido(
            "As duas linhas precisam estar no mesmo espaço (modelo ou a mesma folha).",
        ));
    }
    let (ra, rb) = match (reta_da(ea), reta_da(eb)) {
        (Ok(x), Ok(y)) => (x, y),
        (Err(m), _) | (_, Err(m)) => return recusa(m),
    };
    let ca = Curva::Seg {
        a: ra.inicio,
        b: ra.fim,
    };
    let cb = Curva::Seg {
        a: rb.inicio,
        b: rb.fim,
    };
    let Some(x) = interseccoes(&ca, &cb, true, true)
        .into_iter()
        .find(|q| finito(*q))
    else {
        return recusa(MotivoDeComando::SemCanto);
    };
    let (Some(la), Some(lb)) = (lado_de(&ra, x, a.1), lado_de(&rb, x, b.1)) else {
        return recusa(MotivoDeComando::SemCanto);
    };
    let cos_fi = (la.u.0 * lb.u.0 + la.u.1 * lb.u.1).clamp(-1.0, 1.0);
    let fi = cos_fi.acos();
    if !(fi > 1e-6 && fi < std::f64::consts::PI - 1e-6) {
        return recusa(MotivoDeComando::SemCanto);
    }
    // Distâncias do canto aos pontos de corte.
    let (ta, tb) = match tipo {
        Tipo::Concordancia(r) => {
            let t = r / (fi / 2.0).tan();
            (t, t)
        }
        Tipo::Chanfro(d1, d2) => (d1, d2),
    };
    if !(ta.is_finite() && tb.is_finite()) {
        return recusa(MotivoDeComando::NaoCabe);
    }
    let tol = tolerancia(x);
    if altera && (la.alcance < ta - tol || lb.alcance < tb - tol) {
        return recusa(MotivoDeComando::NaoCabe);
    }
    let pa = p(x.x + la.u.0 * ta, x.y + la.u.1 * ta);
    let pb = p(x.x + lb.u.0 * tb, x.y + lb.u.1 * tb);
    // A concordância e o chanfro ficam na elevação das linhas de origem (a nova usa as da primeira).
    let (za, zb) = (Elevacao::da_forma(&ea.forma), Elevacao::da_forma(&eb.forma));
    let nova: Option<Forma2D> = match tipo {
        _ if vivo => None,
        Tipo::Concordancia(r) => {
            let bis = (la.u.0 + lb.u.0, la.u.1 + lb.u.1);
            let n = bis.0.hypot(bis.1);
            let dc = r / (fi / 2.0).sin();
            let c = p(x.x + bis.0 / n * dc, x.y + bis.1 / n * dc);
            let cruz = (pa.x - c.x) * (pb.y - c.y) - (pa.y - c.y) * (pb.x - c.x);
            let (i, f) = if cruz > 0.0 { (pa, pb) } else { (pb, pa) };
            Some(Forma2D::Arco(Arco {
                centro: Vetor3D::novo(c.x, c.y, za.em(pa)),
                raio: r,
                angulo_inicio: angulo(c, i).to_degrees(),
                angulo_fim: angulo(c, f).to_degrees(),
            }))
        }
        Tipo::Chanfro(..) => Some(Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(pa.x, pa.y, za.em(pa)),
            fim: Vetor3D::novo(pb.x, pb.y, zb.em(pb)),
        })),
    };
    let mut plano = Plano::default();
    if altera {
        let ponto_a = if vivo { x } else { pa };
        let ponto_b = if vivo { x } else { pb };
        // Só troca a linha que de fato muda: o canto que já está feito (raio 0 em linhas que já
        // se encontram) não vira um passo de desfazer vazio (revisão do PR 38, M10).
        for (e, l, q) in [(ea, &la, ponto_a), (eb, &lb, ponto_b)] {
            let nova = linha_nova(e, l.extremo, l.e_inicio, q);
            if !mesma_linha(e, &nova) {
                plano.trocar(e, nova);
            }
        }
    }
    if let Some(f) = nova {
        plano.acrescentar(lista, Entidade2D::com_propriedades(f, ea.comuns.clone()));
    }
    if plano.vazio() {
        if altera && vivo {
            return recusa(invalido(
                "As duas linhas já se encontram no canto: nada mudou.",
            ));
        }
        return recusa(MotivoDeComando::SemEfeito);
    }
    drop(indice);
    let mut r = efetivar(documento, plano, ctx, true);
    if r.mudou {
        alvos.avisar(&mut r);
    }
    r
}
