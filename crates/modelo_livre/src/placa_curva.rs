//! Peça com curva no virar chapa (etapa 5b-1): a versão arredondada da peça (os arcos refinados pelo `arcos`, de volta
//! à chapa pelo `contorno_da_placa`) e o eixo da peça que tem curva. Só a conta, em milímetros e micrômetros; sem tela e
//! sem gravação.

use glam::DVec3;
use sketchcraft::model::Id;

use crate::arcos::{arredondar, lados_de_arco};
use crate::contorno_da_placa::{PontoUm, recortes_da_placa};
use crate::placa::PlacaPlana;

/// Distância (mm) abaixo da qual um vértice está sobre a reta de um lado reto: a mesma folga do `sem_retas` (0,02 mm).
const TOLERANCIA_RETA_MM: f64 = 0.02;
/// Fração do maior tamanho da peça que o lado reto precisa ter para decidir o eixo.
const FRACAO_DO_MAIOR: f64 = 0.25;
/// Tamanho mínimo da projeção de X (ou de Y) no plano da peça para servir de eixo.
const PROJECAO_MINIMA: f64 = 0.1;

/// A projeção de `d` no plano da peça (sem a componente da normal).
fn no_plano_da_peca(d: DVec3, normal: DVec3) -> DVec3 {
    d - normal * d.dot(normal)
}

/// Dois eixos unitários do plano da peça, `ec` e `ew` (com `ew = normal × ec`), tirados do primeiro lado não nulo do
/// contorno. Só para medir: arco é igual em qualquer giro do plano.
fn base_do_plano(fora: &[(Id, DVec3)], normal: DVec3) -> (DVec3, DVec3) {
    let ec = fora
        .iter()
        .zip(fora.iter().cycle().skip(1))
        .map(|((_, a), (_, b))| no_plano_da_peca(*b - *a, normal))
        .find(|d| d.length() > 1e-9)
        .map_or_else(
            || no_plano_da_peca(DVec3::X, normal).normalize_or_zero(),
            DVec3::normalize,
        );
    (ec, normal.cross(ec))
}

/// O laço em milímetros, no plano: x ao longo de `ec`, y ao longo de `ew`.
fn em_mm_no_plano(laco: &[(Id, DVec3)], ec: DVec3, ew: DVec3) -> Vec<[f64; 2]> {
    laco.iter()
        .map(|(_, p)| {
            let q = *p * 1000.0;
            [q.dot(ec), q.dot(ew)]
        })
        .collect()
}

/// Há arco de círculo ou curva que não é arco em algum laço da face principal (o de fora ou um furo)?
pub(crate) fn tem_arco_ou_curva(
    fora: &[(Id, DVec3)],
    furos: &[Vec<(Id, DVec3)>],
    normal: DVec3,
) -> bool {
    let (ec, ew) = base_do_plano(fora, normal);
    std::iter::once(fora)
        .chain(furos.iter().map(Vec::as_slice))
        .any(|laco| {
            let r = arredondar(&em_mm_no_plano(laco, ec, ew), [1.0, 0.0]);
            r.arcos > 0 || r.curva_em_lados_retos
        })
}

/// A maior distância (mm) entre dois vértices do laço.
fn maior_distancia(pts: &[[f64; 2]]) -> f64 {
    let mut maior = 0.0_f64;
    for (i, a) in pts.iter().enumerate() {
        for b in &pts[i + 1..] {
            maior = maior.max((a[0] - b[0]).hypot(a[1] - b[1]));
        }
    }
    maior
}

/// O maior lado reto do laço, com as retas seguidas juntas: uma corrida de lados que não são de arco e ficam na mesma
/// reta (até `TOLERANCIA_RETA_MM` do vértice seguinte). Devolve as pontas da corrida (mm, no plano).
fn maior_reta_nao_arco(pts: &[[f64; 2]], flags: &[bool]) -> Option<([f64; 2], [f64; 2])> {
    let n = pts.len();
    let inicio = (0..n)
        .find(|&i| !flags[i] && flags[(i + n - 1) % n])
        .or_else(|| (0..n).find(|&i| !flags[i]))?;
    let mut melhor: Option<([f64; 2], [f64; 2])> = None;
    let mut melhor_len = 0.0_f64;
    let mut s = inicio;
    let mut consumidos = 0;
    while consumidos < n {
        if flags[s] {
            s = (s + 1) % n;
            consumidos += 1;
            continue;
        }
        let mut e = (s + 1) % n;
        let mut lados = 1;
        while lados < n && !flags[e] {
            let prox = (e + 1) % n;
            if distancia_a_reta(pts[prox], pts[s], pts[e]) > TOLERANCIA_RETA_MM {
                break;
            }
            e = prox;
            lados += 1;
        }
        let len = (pts[e][0] - pts[s][0]).hypot(pts[e][1] - pts[s][1]);
        if len > melhor_len {
            melhor_len = len;
            melhor = Some((pts[s], pts[e]));
        }
        consumidos += lados;
        s = e;
    }
    melhor
}

/// A distância (mm) de `p` à reta que passa por `a` e `b`.
fn distancia_a_reta(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let comprimento = d[0].hypot(d[1]);
    if comprimento == 0.0 {
        return f64::INFINITY;
    }
    let ap = [p[0] - a[0], p[1] - a[1]];
    (d[0] * ap[1] - d[1] * ap[0]).abs() / comprimento
}

/// O eixo `u` (unitário, no plano da peça) da peça com curva: o lado reto mais comprido (sem arco, com as retas seguidas
/// juntas), se tem pelo menos 1/4 do maior tamanho da peça; senão a direção do veio da maior face grande pintada
/// (`veio`); senão o X do objeto no plano, e o Y se X é quase a normal.
pub(crate) fn eixo_da_curva(fora: &[(Id, DVec3)], normal: DVec3, veio: Option<DVec3>) -> DVec3 {
    let (ec, ew) = base_do_plano(fora, normal);
    let pts = em_mm_no_plano(fora, ec, ew);
    let flags = lados_de_arco(&pts);
    let maior = maior_distancia(&pts);
    if let Some((a, b)) = maior_reta_nao_arco(&pts, &flags) {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy);
        if len > 0.0 && len >= FRACAO_DO_MAIOR * maior {
            return (ec * dx + ew * dy).normalize();
        }
    }
    veio.map(|d| no_plano_da_peca(d, normal))
        .filter(|d| d.length() > 1e-9)
        .map(DVec3::normalize)
        .unwrap_or_else(|| {
            let x = no_plano_da_peca(DVec3::X, normal);
            if x.length() >= PROJECAO_MINIMA {
                x.normalize()
            } else {
                no_plano_da_peca(DVec3::Y, normal).normalize()
            }
        })
}

/// Preenche a versão arredondada e a marca de curva da peça, com os laços do contorno e dos furos (cru, antes de juntar
/// as retas). Sem arco, a peça fica como está; se a versão arredondada não passa em `recortes_da_placa`, fica sem ela e
/// com a marca de curva.
pub(crate) fn aplicar_curva(
    placa: &mut PlacaPlana,
    fora: &[(Id, DVec3)],
    furos: &[Vec<(Id, DVec3)>],
) {
    let (ec, ew) = (placa.eixo_comprimento, placa.eixo_largura);
    let fora_mm = arredondar(&em_mm_no_plano(fora, ec, ew), [1.0, 0.0]);
    let furos_mm: Vec<_> = furos
        .iter()
        .map(|f| arredondar(&em_mm_no_plano(f, ec, ew), [1.0, 0.0]))
        .collect();
    let arcos = fora_mm.arcos + furos_mm.iter().map(|r| r.arcos).sum::<usize>();
    let curva = fora_mm.curva_em_lados_retos || furos_mm.iter().any(|r| r.curva_em_lados_retos);
    placa.curva_em_lados_retos = curva;
    placa.arredondada = None;
    if arcos == 0 {
        return;
    }
    let furos_pts: Vec<Vec<[f64; 2]>> = furos_mm.into_iter().map(|r| r.pontos).collect();
    match versao_arredondada(placa, &fora_mm.pontos, &furos_pts, curva) {
        Some(p) => placa.arredondada = Some(Box::new(p)),
        None => placa.curva_em_lados_retos = true,
    }
}

/// A peça com o contorno arredondado, medida nos pontos arredondados e com os eixos da `base`. Comprimento e largura saem
/// em micrômetros inteiros (dentro de `recortes_da_placa`). `None` se a conta de recortes não fecha.
fn versao_arredondada(
    base: &PlacaPlana,
    fora: &[[f64; 2]],
    furos: &[Vec<[f64; 2]>],
    curva: bool,
) -> Option<PlacaPlana> {
    let x0 = fora.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
    let x1 = fora.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
    let y0 = fora.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
    let y1 = fora.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
    if !(x0.is_finite() && x1.is_finite() && y0.is_finite() && y1.is_finite()) {
        return None;
    }
    let comprimento_um = ((x1 - x0) * 1000.0).round() as i64;
    let largura_um = ((y1 - y0) * 1000.0).round() as i64;
    let em_um = |p: &[f64; 2]| -> PontoUm {
        [
            ((p[0] - x0) * 1000.0).round() as i64,
            ((p[1] - y0) * 1000.0).round() as i64,
        ]
    };
    let fora_um: Vec<PontoUm> = fora.iter().map(&em_um).collect();
    let furos_um: Vec<Vec<PontoUm>> = furos
        .iter()
        .map(|f| f.iter().map(&em_um).collect())
        .collect();
    let recortes_um = recortes_da_placa(comprimento_um, largura_um, &fora_um, &furos_um)?;
    let altura = base.canto_mm.dot(base.normal);
    let canto_mm = base.eixo_comprimento * x0 + base.eixo_largura * y0 + base.normal * altura;
    Some(PlacaPlana {
        canto_mm,
        comprimento_mm: comprimento_um as f64 / 1000.0,
        largura_mm: largura_um as f64 / 1000.0,
        recortes_um,
        arredondada: None,
        curva_em_lados_retos: curva,
        ..base.clone()
    })
}
