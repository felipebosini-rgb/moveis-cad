//! Contorno paralelo (etapa 2C, parte D), a conta 2D: desloca um polígono por uma distância, sem modelo e sem tela.
//!
//! Cada lado é uma reta que anda paralela a si mesma: para dentro com distância positiva, para fora com negativa. Um
//! vértice do contorno deslocado é a interseção das retas dos dois lados que se encontram nele. Um lado pode encolher
//! até zero (um canto menor que a distância, por exemplo): o instante em que isso acontece é linear na distância, então
//! o lado que some primeiro sai, e os vizinhos se encontram ali. Repete-se até a distância pedida. Antes de tudo, dois
//! lados seguidos quase colineares (menos de 1e-6 rad) viram um lado só (um vértice no meio de um lado).
//!
//! Não cabe (`NaoCabe`): menos de três lados sobram, os dois vizinhos de um lado que sumiu são paralelos (não se
//! encontram), o contorno deslocado se cruza ou encosta nele mesmo, ou um lado ficou para trás.

use glam::DVec2;

/// Vértices seguidos mais perto que isto (m) são o mesmo ponto: 1 nm.
const PONTO_REPETIDO_M: f64 = 1e-9;

/// Ângulo (rad) abaixo do qual dois lados seguidos são um lado só. É também o menor seno entre duas retas que se
/// cruzam: abaixo disso, a interseção não existe (ou cai longe demais para ser o canto).
const ANGULO_MINIMO_RAD: f64 = 1e-6;

/// Área (m²) abaixo da qual o contorno é degenerado.
const AREA_MINIMA_M2: f64 = 1e-12;

/// Tolerância (m) para um ponto estar sobre um segmento, no teste de cruzamento.
const TOQUE_M: f64 = 1e-9;

/// O contorno não cabe na distância pedida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NaoCabe;

/// Um lado do contorno: a reta dele, com a distância zero, e o índice do lado de origem.
#[derive(Debug, Clone, Copy)]
struct Lado {
    /// Normal unitária, para dentro do polígono.
    m: DVec2,
    /// Direção unitária, no sentido dos vértices de origem.
    e: DVec2,
    /// `m · p` para os pontos da reta na distância zero.
    c: f64,
    /// Índice, em `pts`, do vértice de onde o lado sai na entrada (o lado de origem).
    origem: usize,
}

/// Um vértice do contorno deslocado (o início do lado de mesmo índice) e o índice do lado de origem que ele tem.
pub(crate) type Vertice = (DVec2, usize);

/// Desloca `pts` (contorno fechado, sem repetir o primeiro ponto) em `distancia` (metros): positiva para dentro,
/// negativa para fora. Devolve os vértices do contorno deslocado, em ordem; o vértice `k` inicia o lado `k`, e o índice
/// devolvido é o do lado de `pts` de onde ele veio.
pub(crate) fn deslocar(pts: &[DVec2], distancia: f64) -> Result<Vec<Vertice>, NaoCabe> {
    if !distancia.is_finite() {
        return Err(NaoCabe);
    }
    let mut v = sem_repetidos(pts)?;
    if v.len() < 3 {
        return Err(NaoCabe);
    }
    let area2 = area_com_sinal(&v.iter().map(|x| x.0).collect::<Vec<_>>());
    if area2.abs() < 2.0 * AREA_MINIMA_M2 {
        return Err(NaoCabe);
    }
    // Para dentro é a esquerda do sentido dos vértices quando a área é positiva (anti-horário), e a direita se não.
    let sinal = area2.signum();
    fundir_colineares(&mut v)?;
    if v.len() < 3 {
        return Err(NaoCabe);
    }
    let mut lados = lados_de(&v, sinal)?;
    let mut t = 0.0;
    while let Some((tau, j)) = proximo_sumico(&lados, t, distancia)? {
        t += tau;
        let n = lados.len();
        let (ant, pos) = (lados[(j + n - 1) % n], lados[(j + 1) % n]);
        // Os vizinhos do lado que sumiu passam a ser vizinhos: têm de se encontrar num ponto.
        if ant.m.perp_dot(pos.m).abs() < ANGULO_MINIMO_RAD {
            return Err(NaoCabe);
        }
        lados.remove(j);
        if lados.len() < 3 {
            return Err(NaoCabe);
        }
    }
    let n = lados.len();
    let mut saida = Vec::with_capacity(n);
    for i in 0..n {
        let (ant, atual) = (lados[(i + n - 1) % n], lados[i]);
        let p = intersecao_em(&ant, &atual, distancia).ok_or(NaoCabe)?;
        saida.push((p, atual.origem));
    }
    conferir(&saida, &lados, sinal)?;
    Ok(saida)
}

/// Os vértices de `pts` sem repetição seguida (o último igual ao primeiro também sai). Guarda o índice de cada um.
fn sem_repetidos(pts: &[DVec2]) -> Result<Vec<Vertice>, NaoCabe> {
    if pts.iter().any(|p| !p.is_finite()) {
        return Err(NaoCabe);
    }
    let mut v: Vec<Vertice> = Vec::with_capacity(pts.len());
    for (i, p) in pts.iter().enumerate() {
        if v.last()
            .is_some_and(|(q, _)| q.distance(*p) < PONTO_REPETIDO_M)
        {
            continue;
        }
        v.push((*p, i));
    }
    while v.len() > 1 && v[0].0.distance(v[v.len() - 1].0) < PONTO_REPETIDO_M {
        v.pop();
    }
    Ok(v)
}

/// O dobro da área com sinal (positivo: anti-horário).
fn area_com_sinal(pts: &[DVec2]) -> f64 {
    let n = pts.len();
    (0..n).map(|i| pts[i].perp_dot(pts[(i + 1) % n])).sum()
}

/// A direção unitária de `x`, se `x` não é um ponto só.
fn unitario(x: DVec2) -> Option<DVec2> {
    let l = x.length();
    (l >= PONTO_REPETIDO_M).then(|| x / l)
}

/// Tira, um de cada vez, o vértice em que os dois lados seguidos são um só (ângulo menor que 1e-6 rad). Dois lados
/// seguidos que voltam sobre si (espinho) não cabem.
fn fundir_colineares(v: &mut Vec<Vertice>) -> Result<(), NaoCabe> {
    loop {
        let n = v.len();
        if n < 4 {
            return Ok(());
        }
        let mut tirar = None;
        for i in 0..n {
            let a = v[(i + n - 1) % n].0;
            let p = v[i].0;
            let b = v[(i + 1) % n].0;
            let (Some(e1), Some(e2)) = (unitario(p - a), unitario(b - p)) else {
                return Err(NaoCabe);
            };
            if e1.perp_dot(e2).abs() < ANGULO_MINIMO_RAD {
                if e1.dot(e2) < 0.0 {
                    return Err(NaoCabe);
                }
                tirar = Some(i);
                break;
            }
        }
        match tirar {
            Some(i) => {
                v.remove(i);
            }
            None => return Ok(()),
        }
    }
}

/// As retas dos lados, com a normal para dentro (`sinal` diz de que lado é o dentro).
fn lados_de(v: &[Vertice], sinal: f64) -> Result<Vec<Lado>, NaoCabe> {
    let n = v.len();
    (0..n)
        .map(|i| {
            let (a, origem) = v[i];
            let b = v[(i + 1) % n].0;
            let e = unitario(b - a).ok_or(NaoCabe)?;
            let m = DVec2::new(-e.y, e.x) * sinal;
            Ok(Lado {
                m,
                e,
                c: a.dot(m),
                origem,
            })
        })
        .collect()
}

/// A interseção das retas `ma·p = ra` e `mb·p = rb`, se elas se cruzam (o seno do ângulo entre elas, `det`, passa de
/// 1e-6). `None` se não se cruzam ou o ponto não é finito.
fn intersecao(ma: DVec2, ra: f64, mb: DVec2, rb: f64) -> Option<DVec2> {
    let det = ma.x * mb.y - ma.y * mb.x;
    if det.abs() < ANGULO_MINIMO_RAD {
        return None;
    }
    let p = DVec2::new((ra * mb.y - rb * ma.y) / det, (ma.x * rb - mb.x * ra) / det);
    p.is_finite().then_some(p)
}

/// O canto entre dois lados (`ant` e `atual`) na distância `t`.
fn intersecao_em(ant: &Lado, atual: &Lado, t: f64) -> Option<DVec2> {
    intersecao(ant.m, ant.c + t, atual.m, atual.c + t)
}

/// Quanto o canto entre `ant` e `atual` anda por unidade de distância (a derivada do canto).
fn velocidade_do_canto(ant: &Lado, atual: &Lado) -> Option<DVec2> {
    intersecao(ant.m, 1.0, atual.m, 1.0)
}

/// O próximo lado a sumir, entre a distância `t` e `alvo`: o tempo que ele leva (com o sinal da viagem) e o índice.
/// `None` se nenhum some antes do alvo. O comprimento de cada lado é linear na distância, então o instante em que ele
/// zera é uma conta só.
fn proximo_sumico(lados: &[Lado], t: f64, alvo: f64) -> Result<Option<(f64, usize)>, NaoCabe> {
    let sentido = alvo.signum();
    if sentido == 0.0 {
        return Ok(None);
    }
    let n = lados.len();
    let mut melhor: Option<(f64, usize)> = None;
    for j in 0..n {
        let (ant, atual, pos) = (&lados[(j + n - 1) % n], &lados[j], &lados[(j + 1) % n]);
        let x = intersecao_em(ant, atual, t).ok_or(NaoCabe)?;
        let y = intersecao_em(atual, pos, t).ok_or(NaoCabe)?;
        let vx = velocidade_do_canto(ant, atual).ok_or(NaoCabe)?;
        let vy = velocidade_do_canto(atual, pos).ok_or(NaoCabe)?;
        let comprimento = (y - x).dot(atual.e);
        let taxa = (vy - vx).dot(atual.e);
        if comprimento < -1e-9 {
            // Um lado já invertido: um sumiço anterior não foi achado. Não se conta com isso.
            return Err(NaoCabe);
        }
        if taxa.abs() < 1e-12 {
            continue;
        }
        let tau = -comprimento.max(0.0) / taxa;
        // Só vale o sumiço no sentido da viagem e até o alvo: se o lado cresce na viagem, não some.
        if tau * sentido < 0.0 {
            continue;
        }
        if (t + tau - alvo) * sentido > 1e-12 {
            continue;
        }
        if melhor.is_none_or(|(b, _)| tau.abs() < b.abs()) {
            melhor = Some((tau, j));
        }
    }
    Ok(melhor)
}

/// Confere o resultado: cada lado anda no sentido do lado original e tem comprimento, a área tem o sinal da entrada, e
/// nenhum par de lados que não são vizinhos se cruza ou se toca.
fn conferir(saida: &[Vertice], lados: &[Lado], sinal: f64) -> Result<(), NaoCabe> {
    let n = saida.len();
    for i in 0..n {
        let (a, b) = (saida[i].0, saida[(i + 1) % n].0);
        if (b - a).dot(lados[i].e) <= PONTO_REPETIDO_M {
            return Err(NaoCabe);
        }
    }
    let pts: Vec<DVec2> = saida.iter().map(|v| v.0).collect();
    if area_com_sinal(&pts) * sinal <= 2.0 * AREA_MINIMA_M2 {
        return Err(NaoCabe);
    }
    for i in 0..n {
        for j in (i + 2)..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (p1, p2) = (pts[i], pts[(i + 1) % n]);
            let (q1, q2) = (pts[j], pts[(j + 1) % n]);
            if se_tocam(p1, p2, q1, q2) {
                return Err(NaoCabe);
            }
        }
    }
    Ok(())
}

/// Distância (m, com sinal) de `c` à reta que passa por `a` e `b`, se `a` e `b` não são o mesmo ponto.
fn lado_da_reta(a: DVec2, b: DVec2, c: DVec2) -> Option<f64> {
    let e = unitario(b - a)?;
    Some(e.perp_dot(c - a))
}

/// Se os segmentos `p1-p2` e `q1-q2` se cruzam ou se tocam (com a folga de `TOQUE_M`).
fn se_tocam(p1: DVec2, p2: DVec2, q1: DVec2, q2: DVec2) -> bool {
    let sobre = |a: DVec2, b: DVec2, c: DVec2| -> bool {
        let Some(d) = lado_da_reta(a, b, c) else {
            return false;
        };
        let dentro_da_caixa = c.x >= a.x.min(b.x) - TOQUE_M
            && c.x <= a.x.max(b.x) + TOQUE_M
            && c.y >= a.y.min(b.y) - TOQUE_M
            && c.y <= a.y.max(b.y) + TOQUE_M;
        d.abs() <= TOQUE_M && dentro_da_caixa
    };
    let d1 = lado_da_reta(q1, q2, p1).unwrap_or(0.0);
    let d2 = lado_da_reta(q1, q2, p2).unwrap_or(0.0);
    let d3 = lado_da_reta(p1, p2, q1).unwrap_or(0.0);
    let d4 = lado_da_reta(p1, p2, q2).unwrap_or(0.0);
    let cruza = ((d1 > TOQUE_M && d2 < -TOQUE_M) || (d1 < -TOQUE_M && d2 > TOQUE_M))
        && ((d3 > TOQUE_M && d4 < -TOQUE_M) || (d3 < -TOQUE_M && d4 > TOQUE_M));
    cruza || sobre(q1, q2, p1) || sobre(q1, q2, p2) || sobre(p1, p2, q1) || sobre(p1, p2, q2)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn quadrado(x: f64, y: f64, w: f64, h: f64) -> Vec<DVec2> {
        vec![
            DVec2::new(x, y),
            DVec2::new(x + w, y),
            DVec2::new(x + w, y + h),
            DVec2::new(x, y + h),
        ]
    }

    #[test]
    fn retangulo_para_dentro_e_para_fora_com_a_conta_de_mao() {
        // 600 x 400 mm, 50 mm para dentro: 500 x 300, canto em (50, 50). 50 mm para fora: 700 x 500, canto em (-50, -50).
        let r = deslocar(&quadrado(0.0, 0.0, 0.6, 0.4), 0.05).expect("cabe");
        let pts: Vec<DVec2> = r.iter().map(|v| v.0).collect();
        assert_eq!(pts.len(), 4);
        assert!(pts[0].distance(DVec2::new(0.05, 0.05)) < 1e-12);
        assert!(pts[2].distance(DVec2::new(0.55, 0.35)) < 1e-12);
        let f = deslocar(&quadrado(0.0, 0.0, 0.6, 0.4), -0.05).expect("cabe");
        assert!(f[0].0.distance(DVec2::new(-0.05, -0.05)) < 1e-12);
        assert!(f[2].0.distance(DVec2::new(0.65, 0.45)) < 1e-12);
    }

    #[test]
    fn distancia_maior_que_a_metade_da_menor_largura_nao_cabe() {
        // 600 x 400: a metade da menor largura é 200 mm. A 250 mm os dois lados paralelos se encontram.
        assert_eq!(deslocar(&quadrado(0.0, 0.0, 0.6, 0.4), 0.25), Err(NaoCabe));
    }

    #[test]
    fn distancia_nao_finita_nao_cabe() {
        assert_eq!(
            deslocar(&quadrado(0.0, 0.0, 1.0, 1.0), f64::NAN),
            Err(NaoCabe)
        );
        assert_eq!(
            deslocar(&quadrado(0.0, 0.0, 1.0, 1.0), f64::INFINITY),
            Err(NaoCabe)
        );
    }
}
