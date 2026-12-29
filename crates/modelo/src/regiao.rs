//! Partes convexas de uma região do plano, em micrômetros inteiros (`i64`).
//!
//! A região vem de contornos simples e de uma regra `dentro`, que diz para cada contorno se o
//! ponto está dentro dele. A conta corta o plano em faixas horizontais, nas alturas de cada vértice
//! e de cada cruzamento entre arestas (arredondado ao µm). Dentro de uma faixa, as arestas que a
//! atravessam dão trapézios. Trapézios empilhados, com a mesma base e o mesmo topo, viram uma parte
//! só enquanto ela continua convexa. Os pontos de corte saem sempre da mesma função de
//! arredondamento, para as faixas vizinhas usarem o mesmo ponto.

use std::collections::BTreeSet;

/// Parte convexa anti-horária, em µm.
type Parte = Vec<[i64; 2]>;

/// Um trecho de reta do contorno, pelas duas pontas.
type Trecho = ([i64; 2], [i64; 2]);

/// Aresta que não é horizontal: `a` é o ponto de baixo, `b` o de cima. `contorno` é o índice do
/// contorno dono; `id` é único entre todas as arestas e desempata a ordem.
#[derive(Clone, Copy)]
struct Aresta {
    a: [i64; 2],
    b: [i64; 2],
    contorno: usize,
    id: usize,
}

/// Trapézio de uma faixa `[y0, y1]`, entre a aresta esquerda `el` e a direita `er` (ids).
#[derive(Clone, Copy)]
struct Trapezio {
    y0: i64,
    y1: i64,
    el: usize,
    er: usize,
    xl0: i64,
    xr0: i64,
    xl1: i64,
    xr1: i64,
}

type Ponto128 = (i128, i128);

fn ponto128(p: [i64; 2]) -> Ponto128 {
    (i128::from(p[0]), i128::from(p[1]))
}

fn cruz2(u: Ponto128, v: Ponto128) -> i128 {
    u.0 * v.1 - u.1 * v.0
}

/// Produto vetorial de `(b - a)` por `(c - a)`: positivo se `c` está à esquerda de `a` para `b`.
fn cruz(a: [i64; 2], b: [i64; 2], c: [i64; 2]) -> i128 {
    let (a, b, c) = (ponto128(a), ponto128(b), ponto128(c));
    cruz2((b.0 - a.0, b.1 - a.1), (c.0 - a.0, c.1 - a.1))
}

/// Dobro da área (fórmula de Gauss), positivo se anti-horário.
fn area_dobrada(p: &[[i64; 2]]) -> i128 {
    let n = p.len();
    (0..n)
        .map(|i| {
            let (p0, p1) = (ponto128(p[i]), ponto128(p[(i + 1) % n]));
            p0.0 * p1.1 - p1.0 * p0.1
        })
        .sum()
}

/// `n / d` arredondado ao inteiro mais próximo, com o meio indo para longe do zero (`d > 0`).
fn arredonda(n: i128, d: i128) -> i128 {
    if n >= 0 {
        (2 * n + d).div_euclid(2 * d)
    } else {
        -((-2 * n + d).div_euclid(2 * d))
    }
}

/// Os pontos sem repetição em sequência (contando o fechamento do contorno).
fn sem_repetidos_seguidos(p: &[[i64; 2]]) -> Vec<[i64; 2]> {
    let mut v: Vec<[i64; 2]> = Vec::with_capacity(p.len());
    for &q in p {
        if v.last() != Some(&q) {
            v.push(q);
        }
    }
    while v.len() > 1 && v.first() == v.last() {
        v.pop();
    }
    v
}

/// Tira pontos repetidos e pontos exatamente colineares com os vizinhos, até não sobrar nenhum.
fn limpa(p: Vec<[i64; 2]>) -> Parte {
    let mut v = sem_repetidos_seguidos(&p);
    while v.len() >= 3 {
        let n = v.len();
        let Some(i) = (0..n).find(|&i| cruz(v[(i + n - 1) % n], v[i], v[(i + 1) % n]) == 0) else {
            break;
        };
        v.remove(i);
    }
    v
}

/// Todas as arestas não horizontais dos contornos, já com pontos repetidos em sequência fora.
fn arestas_dos_contornos(contornos: &[Vec<[i64; 2]>]) -> Vec<Aresta> {
    let mut arestas = Vec::new();
    for (k, contorno) in contornos.iter().enumerate() {
        let v = sem_repetidos_seguidos(contorno);
        let n = v.len();
        for i in 0..n {
            let (p, q) = (v[i], v[(i + 1) % n]);
            if p[1] == q[1] {
                continue;
            }
            let (a, b) = if p[1] < q[1] { (p, q) } else { (q, p) };
            let id = arestas.len();
            arestas.push(Aresta {
                a,
                b,
                contorno: k,
                id,
            });
        }
    }
    arestas
}

/// Altura (y) em que `a` e `b` se cruzam por dentro das duas, arredondada ao µm; `None` se não se
/// cruzam ou se são paralelas (encostar no vértice já conta pela altura do vértice).
fn cruzamento_y(a: &Aresta, b: &Aresta) -> Option<i64> {
    let (pa, pb) = (ponto128(a.a), ponto128(a.b));
    let (qa, qb) = (ponto128(b.a), ponto128(b.b));
    let r = (pb.0 - pa.0, pb.1 - pa.1);
    let s = (qb.0 - qa.0, qb.1 - qa.1);
    let qp = (qa.0 - pa.0, qa.1 - pa.1);
    let mut d = cruz2(r, s);
    if d == 0 {
        return None;
    }
    let (mut tn, mut un) = (cruz2(qp, s), cruz2(qp, r));
    if d < 0 {
        d = -d;
        tn = -tn;
        un = -un;
    }
    let por_dentro = 0 < tn && tn < d && 0 < un && un < d;
    por_dentro.then(|| arredonda(pa.1 * d + tn * r.1, d) as i64)
}

/// As alturas de corte: o y de cada vértice e o de cada cruzamento, sem repetir, em ordem.
fn alturas_de_corte(contornos: &[Vec<[i64; 2]>], arestas: &[Aresta]) -> Vec<i64> {
    let mut ys: Vec<i64> = contornos.iter().flatten().map(|p| p[1]).collect();
    for (i, a) in arestas.iter().enumerate() {
        for b in &arestas[i + 1..] {
            ys.extend(cruzamento_y(a, b));
        }
    }
    ys.sort_unstable();
    ys.dedup();
    ys
}

/// `x` da aresta na altura `y2 / 2`, como fração `(numerador, denominador)` com denominador
/// positivo. Serve para ordenar as arestas de uma faixa sem arredondar.
fn x_no_meio(e: &Aresta, y2: i128) -> (i128, i128) {
    let bh = i128::from(e.b[1] - e.a[1]);
    let dx = i128::from(e.b[0] - e.a[0]);
    let num = i128::from(e.a[0]) * 2 * bh + (y2 - 2 * i128::from(e.a[1])) * dx;
    (num, 2 * bh)
}

/// `x` da aresta na altura `y`: exato no vértice, senão arredondado ao µm mais próximo.
fn x_em(e: &Aresta, y: i64) -> i64 {
    if y == e.a[1] {
        return e.a[0];
    }
    if y == e.b[1] {
        return e.b[0];
    }
    let bh = i128::from(e.b[1] - e.a[1]);
    let num = i128::from(e.a[0]) * bh + i128::from(y - e.a[1]) * i128::from(e.b[0] - e.a[0]);
    arredonda(num, bh) as i64
}

/// O trapézio entre as arestas `el` e `er` na faixa `[y0, y1]`; `None` se não tem área. Se o
/// arredondamento inverter as duas bordas num ponto de encontro, a direita é levada até a esquerda.
fn trapezio(el: &Aresta, er: &Aresta, y0: i64, y1: i64) -> Option<Trapezio> {
    let xl0 = x_em(el, y0);
    let xl1 = x_em(el, y1);
    let xr0 = x_em(er, y0).max(xl0);
    let xr1 = x_em(er, y1).max(xl1);
    if xl0 == xr0 && xl1 == xr1 {
        return None;
    }
    Some(Trapezio {
        y0,
        y1,
        el: el.id,
        er: er.id,
        xl0,
        xr0,
        xl1,
        xr1,
    })
}

/// Os trapézios da faixa `[y0, y1]`, da esquerda para a direita. A região `dentro` começa a valer
/// quando `dentro` passa de falso para verdadeiro numa aresta, e acaba quando volta a falso.
fn trapezios_da_faixa<F: Fn(&[bool]) -> bool>(
    arestas: &[Aresta],
    contornos: usize,
    y0: i64,
    y1: i64,
    dentro: &F,
) -> Vec<Trapezio> {
    let mut ativas: Vec<Aresta> = arestas
        .iter()
        .copied()
        .filter(|e| e.a[1] <= y0 && y1 <= e.b[1])
        .collect();
    let y2 = i128::from(y0) + i128::from(y1);
    ativas.sort_by(|p, q| {
        let (np, dp) = x_no_meio(p, y2);
        let (nq, dq) = x_no_meio(q, y2);
        (np * dq).cmp(&(nq * dp)).then(p.id.cmp(&q.id))
    });
    let mut estado = vec![false; contornos];
    let mut dentro_antes = false;
    let mut esquerda: Option<Aresta> = None;
    let mut saida = Vec::new();
    for e in ativas {
        estado[e.contorno] = !estado[e.contorno];
        let agora = dentro(&estado);
        if agora && !dentro_antes {
            esquerda = Some(e);
        } else if !agora && dentro_antes {
            let el = esquerda.take();
            saida.extend(el.and_then(|el| trapezio(&el, &e, y0, y1)));
        }
        dentro_antes = agora;
    }
    saida.sort_by_key(|t| (t.xl0, t.xr0));
    saida
}

/// O contorno da pilha de trapézios empilhados (do mais baixo ao mais alto), anti-horário. Cada
/// junção entra só do lado em que a aresta muda: do lado em que é a mesma, a reta segue.
fn poligono_da_pilha(pilha: &[Trapezio]) -> Vec<[i64; 2]> {
    let n = pilha.len();
    let mut p = vec![[pilha[0].xl0, pilha[0].y0], [pilha[0].xr0, pilha[0].y0]];
    for j in 0..n {
        let t = pilha[j];
        if j + 1 == n || t.er != pilha[j + 1].er {
            p.push([t.xr1, t.y1]);
        }
    }
    for j in (0..n).rev() {
        let t = pilha[j];
        if j + 1 == n || t.el != pilha[j + 1].el {
            p.push([t.xl1, t.y1]);
        }
    }
    p
}

/// Se o polígono (já limpo) é convexo e anti-horário: toda curva vira à esquerda ou segue reta.
fn convexa(p: &[[i64; 2]]) -> bool {
    let n = p.len();
    n >= 3 && (0..n).all(|i| cruz(p[(i + n - 1) % n], p[i], p[(i + 1) % n]) >= 0)
}

/// As partes convexas da região em que `dentro` vale. `contornos[k]` é um polígono simples
/// (qualquer sentido, côncavo ou não); `dentro` recebe, para cada contorno, se o ponto está dentro
/// dele. Com todos os contornos de fora, `dentro` tem de dar falso.
///
/// As partes saem anti-horárias, sem pontos repetidos nem colineares, com área, ordenadas pela
/// altura em que começam e depois pelo x em que começam.
pub fn partes_da_regiao(
    contornos: &[Vec<[i64; 2]>],
    dentro: impl Fn(&[bool]) -> bool,
) -> Vec<Parte> {
    let arestas = arestas_dos_contornos(contornos);
    let alturas = alturas_de_corte(contornos, &arestas);
    let mut abertas: Vec<Vec<Trapezio>> = Vec::new();
    let mut fechadas: Vec<Vec<Trapezio>> = Vec::new();
    for faixa in alturas.windows(2) {
        let (y0, y1) = (faixa[0], faixa[1]);
        let mut usada = vec![false; abertas.len()];
        let mut nova: Vec<Vec<Trapezio>> = Vec::new();
        for t in trapezios_da_faixa(&arestas, contornos.len(), y0, y1, &dentro) {
            let encaixe = abertas.iter().enumerate().position(|(i, p)| {
                !usada[i]
                    && p.last()
                        .is_some_and(|u| (u.y1, u.xl1, u.xr1) == (t.y0, t.xl0, t.xr0))
            });
            let ligada = encaixe.and_then(|i| {
                let mut candidata = abertas[i].clone();
                candidata.push(t);
                let limpo = limpa(poligono_da_pilha(&candidata));
                convexa(&limpo).then_some((i, candidata))
            });
            match ligada {
                Some((i, candidata)) => {
                    usada[i] = true;
                    nova.push(candidata);
                }
                None => nova.push(vec![t]),
            }
        }
        for (i, p) in abertas.into_iter().enumerate() {
            if !usada[i] {
                fechadas.push(p);
            }
        }
        abertas = nova;
    }
    fechadas.extend(abertas);

    let mut com_ordem: Vec<(i64, i64, Parte)> = fechadas
        .iter()
        .map(|pilha| (pilha[0].y0, pilha[0].xl0, limpa(poligono_da_pilha(pilha))))
        .collect();
    com_ordem.sort_by_key(|(y, x, _)| (*y, *x));
    com_ordem.into_iter().map(|(_, _, p)| p).collect()
}

/// Todas as arestas dos polígonos (horizontais também), pelas pontas na ordem do contorno.
fn arestas_de(poligonos: &[Vec<[i64; 2]>]) -> Vec<Trecho> {
    let mut v = Vec::new();
    for p in poligonos {
        let n = p.len();
        for i in 0..n {
            if p[i] != p[(i + 1) % n] {
                v.push((p[i], p[(i + 1) % n]));
            }
        }
    }
    v
}

/// Se `p` está dentro do polígono `c` (regra par-ímpar em f64). O ponto nunca cai sobre uma aresta
/// aqui, porque a chamada o desloca 1 µm do trecho.
fn dentro_do_poligono(c: &[[i64; 2]], p: (f64, f64)) -> bool {
    let n = c.len();
    let mut dentro = false;
    for i in 0..n {
        let (a, b) = (c[i], c[(i + 1) % n]);
        let (ax, ay) = (a[0] as f64, a[1] as f64);
        let (bx, by) = (b[0] as f64, b[1] as f64);
        if (ay > p.1) != (by > p.1) && p.0 < ax + (p.1 - ay) * (bx - ax) / (by - ay) {
            dentro = !dentro;
        }
    }
    dentro
}

/// Se `dentro` vale do lado `lado` (1.0 ou -1.0) do meio do trecho `p`-`q`, a 1 µm na perpendicular.
fn dentro_do_lado<F: Fn(&[bool]) -> bool>(
    poligonos: &[Vec<[i64; 2]>],
    dentro: &F,
    p: [i64; 2],
    q: [i64; 2],
    lado: f64,
) -> bool {
    let (dx, dy) = ((q[0] - p[0]) as f64, (q[1] - p[1]) as f64);
    let comprimento = (dx * dx + dy * dy).sqrt();
    let meio = ((p[0] + q[0]) as f64 / 2.0, (p[1] + q[1]) as f64 / 2.0);
    let ponto = (
        meio.0 - lado * dy / comprimento,
        meio.1 + lado * dx / comprimento,
    );
    let flags: Vec<bool> = poligonos
        .iter()
        .map(|c| dentro_do_poligono(c, ponto))
        .collect();
    dentro(&flags)
}

/// O cruzamento de `a`-`b` com `c`-`d` por dentro das duas, arredondado ao µm; `None` se não se
/// cruzam por dentro ou se são paralelas.
fn cruzamento_proprio(a: [i64; 2], b: [i64; 2], c: [i64; 2], d: [i64; 2]) -> Option<[i64; 2]> {
    let (pa, pb) = (ponto128(a), ponto128(b));
    let (pc, pd) = (ponto128(c), ponto128(d));
    let r = (pb.0 - pa.0, pb.1 - pa.1);
    let s = (pd.0 - pc.0, pd.1 - pc.1);
    let qp = (pc.0 - pa.0, pc.1 - pa.1);
    let mut den = cruz2(r, s);
    if den == 0 {
        return None;
    }
    let (mut tn, mut un) = (cruz2(qp, s), cruz2(qp, r));
    if den < 0 {
        den = -den;
        tn = -tn;
        un = -un;
    }
    if 0 < tn && tn < den && 0 < un && un < den {
        let x = arredonda(pa.0 * den + tn * r.0, den) as i64;
        let y = arredonda(pa.1 * den + tn * r.1, den) as i64;
        Some([x, y])
    } else {
        None
    }
}

/// Os pontos em que `a`-`b` é cortada: os vértices de qualquer contorno que caem sobre ela e os
/// cruzamentos por dentro com as outras arestas.
fn cortes_da_aresta(
    a: [i64; 2],
    b: [i64; 2],
    vertices: &[[i64; 2]],
    arestas: &[Trecho],
) -> Vec<[i64; 2]> {
    let sobre = vertices
        .iter()
        .copied()
        .filter(|&v| v != a && v != b && cruz(a, b, v) == 0 && na_caixa(a, b, v));
    let cruzando = arestas
        .iter()
        .filter_map(|&(c, d)| cruzamento_proprio(a, b, c, d));
    sobre.chain(cruzando).collect()
}

/// A posição de `p` ao longo de `a`-`b`: cresce de `a` até `b`.
fn progressao(a: [i64; 2], b: [i64; 2], p: [i64; 2]) -> i128 {
    let (a, b, p) = (ponto128(a), ponto128(b), ponto128(p));
    (p.0 - a.0) * (b.0 - a.0) + (p.1 - a.1) * (b.1 - a.1)
}

/// Os trechos da borda da região: as partes das arestas dos contornos em que `dentro` muda de um
/// lado para o outro. `contornos[k]` é um polígono simples, e `dentro` recebe, para cada contorno,
/// se o ponto está dentro dele (como em [`partes_da_regiao`]).
///
/// Cada aresta, inclusive a horizontal, é cortada nos vértices de qualquer contorno que caem sobre
/// ela e nos cruzamentos com as outras arestas (arredondados ao µm). Um trecho sai se `dentro` dá
/// valor diferente dos dois lados dele, testados a 1 µm do meio, na perpendicular. Trecho repetido
/// (duas arestas iguais) sai uma vez. Cada trecho sai com as pontas em ordem crescente, e a lista
/// sai ordenada.
pub fn linhas_da_regiao(
    contornos: &[Vec<[i64; 2]>],
    dentro: impl Fn(&[bool]) -> bool,
) -> Vec<([i64; 2], [i64; 2])> {
    let poligonos: Vec<Vec<[i64; 2]>> = contornos
        .iter()
        .map(|c| sem_repetidos_seguidos(c))
        .collect();
    let vertices: Vec<[i64; 2]> = poligonos.iter().flatten().copied().collect();
    let arestas = arestas_de(&poligonos);
    let mut linhas = BTreeSet::new();
    for &(a, b) in &arestas {
        let mut pontos = cortes_da_aresta(a, b, &vertices, &arestas);
        pontos.push(a);
        pontos.push(b);
        pontos.sort_by_key(|&p| progressao(a, b, p));
        pontos.dedup();
        for par in pontos.windows(2) {
            let (p, q) = (par[0], par[1]);
            if dentro_do_lado(&poligonos, &dentro, p, q, 1.0)
                != dentro_do_lado(&poligonos, &dentro, p, q, -1.0)
            {
                linhas.insert(if p <= q { (p, q) } else { (q, p) });
            }
        }
    }
    linhas.into_iter().collect()
}

/// `[x mínimo, x máximo, y mínimo, y máximo]` de um conjunto de pontos.
fn caixa(p: &[[i64; 2]]) -> [i64; 4] {
    let minimo = |k: usize| p.iter().map(|q| q[k]).min().unwrap_or(0);
    let maximo = |k: usize| p.iter().map(|q| q[k]).max().unwrap_or(0);
    [minimo(0), maximo(0), minimo(1), maximo(1)]
}

/// Se dois polígonos simples têm área em comum (encostar por ponto ou aresta não conta).
pub fn tem_area_comum(a: &[[i64; 2]], b: &[[i64; 2]]) -> bool {
    let (ca, cb) = (caixa(a), caixa(b));
    let largura = ca[1].min(cb[1]) - ca[0].max(cb[0]);
    let altura = ca[3].min(cb[3]) - ca[2].max(cb[2]);
    if largura <= 2 || altura <= 2 {
        return false;
    }
    let contornos = [a.to_vec(), b.to_vec()];
    partes_da_regiao(&contornos, |d| d[0] && d[1])
        .iter()
        .any(|p| {
            let c = caixa(p);
            c[1] - c[0] > 2 && c[3] - c[2] > 2 && area_dobrada(p) > 0
        })
}

/// Se os sinais são opostos (um positivo e o outro negativo).
fn sinal_oposto(a: i128, b: i128) -> bool {
    (a > 0 && b < 0) || (a < 0 && b > 0)
}

/// Se `p` está na caixa do segmento `a`-`b` (usado quando `p` já está na reta dele).
fn na_caixa(a: [i64; 2], b: [i64; 2], p: [i64; 2]) -> bool {
    a[0].min(b[0]) <= p[0]
        && p[0] <= a[0].max(b[0])
        && a[1].min(b[1]) <= p[1]
        && p[1] <= a[1].max(b[1])
}

/// Se os segmentos fechados `p1`-`p2` e `p3`-`p4` têm algum ponto em comum.
fn segmentos_se_tocam(p1: [i64; 2], p2: [i64; 2], p3: [i64; 2], p4: [i64; 2]) -> bool {
    let (d1, d2) = (cruz(p3, p4, p1), cruz(p3, p4, p2));
    let (d3, d4) = (cruz(p1, p2, p3), cruz(p1, p2, p4));
    if sinal_oposto(d1, d2) && sinal_oposto(d3, d4) {
        return true;
    }
    (d1 == 0 && na_caixa(p3, p4, p1))
        || (d2 == 0 && na_caixa(p3, p4, p2))
        || (d3 == 0 && na_caixa(p1, p2, p3))
        || (d4 == 0 && na_caixa(p1, p2, p4))
}

/// Se o polígono serve: pelo menos 3 pontos distintos, área não zero, e nenhuma aresta encosta em
/// outra que não seja a vizinha. Vizinhas se tocam só no vértice comum (sem voltar sobre si).
pub fn contorno_simples(p: &[[i64; 2]]) -> bool {
    let v = sem_repetidos_seguidos(p);
    let n = v.len();
    if n < 3 || area_dobrada(&v) == 0 {
        return false;
    }
    let mut distintos = v.clone();
    distintos.sort_unstable();
    distintos.dedup();
    if distintos.len() < 3 {
        return false;
    }
    // Pico: as duas arestas do vértice seguem na mesma reta, no mesmo sentido (sobreposição).
    for i in 0..n {
        let (a, b, c) = (v[(i + n - 1) % n], v[i], v[(i + 1) % n]);
        let (pa, pb, pc) = (ponto128(a), ponto128(b), ponto128(c));
        let ua = (pa.0 - pb.0, pa.1 - pb.1);
        let uc = (pc.0 - pb.0, pc.1 - pb.1);
        let escalar = ua.0 * uc.0 + ua.1 * uc.1;
        if cruz(a, b, c) == 0 && escalar > 0 {
            return false;
        }
    }
    for i in 0..n {
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if segmentos_se_tocam(v[i], v[(i + 1) % n], v[j], v[(j + 1) % n]) {
                return false;
            }
        }
    }
    true
}
