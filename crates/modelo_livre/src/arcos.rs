//! Arcos no contorno da chapa (etapa 5a do virar chapa): o círculo do desenho é um polígono, e a chapa tem de sair
//! redonda. Aqui se reconhecem os arcos (5 ou mais lados no mesmo círculo, com passo de até 15 graus), se divide cada
//! lado do arco em partes iguais até o desvio da corda ser de 0,05 mm, e se põem os pontos extremos do arco. Só a
//! conta, em milímetros (`f64`, no plano da chapa): sem modelo, sem tela e sem arquivo.

use std::f64::consts::{FRAC_PI_2, TAU};

/// Folga (mm) do raio dos vértices em relação ao centro, e da corda e da reta do lado parcial.
pub const FOLGA_DO_RAIO_MM: f64 = 0.01;
/// Passo máximo de um arco (graus): 24 lados ou mais na volta inteira. A conta aceita mais 0,01 grau de folga.
pub const PASSO_MAXIMO_GRAUS: f64 = 15.0;
/// Menor número de lados inteiros de um arco.
pub const LADOS_MINIMOS: usize = 5;
/// Desvio máximo (mm) entre a corda refinada e a curva.
pub const DESVIO_MM: f64 = 0.05;
/// Dois passos são iguais se as cordas diferem em até este valor (mm).
pub const FOLGA_DO_PASSO: f64 = 0.01;
/// Folga angular (graus) do passo e da busca de extremos.
const FOLGA_DO_GRAU: f64 = 0.01;
/// Pontos mais perto que isto (mm) são repetidos e saem do laço.
const PONTO_REPETIDO_MM: f64 = 0.001;
/// Raio acima disto (mm) não é arco: é reta com ruído.
const RAIO_MAXIMO_MM: f64 = 100_000.0;
/// Giro mínimo (graus) entre lados de uma curva que não é arco.
const GIRO_MINIMO_GRAUS: f64 = 0.1;
/// Giro (graus) abaixo do qual um vértice está no meio de uma reta. Num círculo de 360 lados o giro é de 1 grau por
/// vértice, então 0,05 grau não pega vértice de arco.
const GIRO_DE_RETA_GRAUS: f64 = 0.05;
/// Distância (mm) máxima de um vértice tirado à reta que liga os vizinhos que sobram (o mesmo valor dos repetidos).
const DISTANCIA_DE_RETA_MM: f64 = 0.001;

/// Laço fechado no plano da chapa, em mm. Resultado do arredondamento.
#[derive(Debug, Clone, PartialEq)]
pub struct LacoArredondado {
    /// Os pontos do laço, no mesmo sentido, com os arcos refinados.
    pub pontos: Vec<[f64; 2]>,
    /// Quantos arcos foram reconhecidos.
    pub arcos: usize,
    /// Há curva desenhada em lados retos que não é arco de círculo (elipse): fica como está.
    pub curva_em_lados_retos: bool,
    /// Índices (em `pontos`) dos lados que são de arco: `true` se o lado i → i+1 é de arco.
    pub lado_de_arco: Vec<bool>,
}

/// Um arco reconhecido: `lados` lados seguidos a partir do vértice `inicio` (índice no laço sem repetidos).
#[derive(Debug, Clone, Copy)]
struct Arco {
    inicio: usize,
    lados: usize,
    c: [f64; 2],
    r: f64,
    /// +1 se o arco anda no sentido anti-horário em volta do centro; −1 se anda no horário.
    sentido: f64,
    /// O maior passo entre os lados inteiros, em radianos.
    passo: f64,
    /// Partes de cada lado inteiro (o mesmo em todos os lados do arco).
    partes: usize,
    /// O lado antes do primeiro vértice é cortado (lado parcial).
    ini_parcial: bool,
    /// O lado depois do último vértice é cortado (lado parcial).
    fim_parcial: bool,
}

/// Um ponto da saída. `dono` é o arco do lado que sai deste ponto, se o lado é de arco.
#[derive(Debug, Clone, Copy)]
struct Ponto {
    xy: [f64; 2],
    vertice: bool,
    dono: Option<usize>,
}

/// Arredonda o laço: reconhece os arcos e refina cada lado deles. `eixo` é a direção unitária do comprimento da chapa
/// no plano; os pontos extremos do arco nessas quatro direções entram no contorno.
pub fn arredondar(laco: &[[f64; 2]], eixo: [f64; 2]) -> LacoArredondado {
    let pts = preparar(laco).pts;
    let n = pts.len();
    let Reconhecido { arcos, dono_lado } = reconhecer(&pts);
    let mut saida: Vec<Ponto> = Vec::with_capacity(n);
    for (j, (p, dono)) in pts.iter().zip(dono_lado.iter()).enumerate() {
        saida.push(Ponto {
            xy: *p,
            vertice: true,
            dono: *dono,
        });
        if let Some(ai) = dono {
            for xy in meio_do_lado(&pts, &arcos, *ai, j) {
                saida.push(Ponto {
                    xy,
                    vertice: false,
                    dono: Some(*ai),
                });
            }
        }
    }
    for (ai, a) in arcos.iter().enumerate() {
        pontos_extremos(&mut saida, ai, a, eixo, &pts);
    }
    LacoArredondado {
        pontos: saida.iter().map(|p| p.xy).collect(),
        arcos: arcos.len(),
        curva_em_lados_retos: tem_curva_em_lados_retos(&pts, &dono_lado),
        lado_de_arco: saida.iter().map(|p| p.dono.is_some()).collect(),
    }
}

/// O que o reconhecimento acha num laço sem pontos repetidos: os arcos e, para cada lado `i → i+1`, o arco dono (se há).
struct Reconhecido {
    arcos: Vec<Arco>,
    dono_lado: Vec<Option<usize>>,
}

/// Reconhece os arcos do laço (sem pontos repetidos), com os lados parciais e o dono de cada lado. Comum a `arredondar`
/// e a `lados_de_arco`.
fn reconhecer(pts: &[[f64; 2]]) -> Reconhecido {
    let n = pts.len();
    let mut arcos = if n >= LADOS_MINIMOS {
        achar_arcos(pts)
    } else {
        Vec::new()
    };
    for a in arcos.iter_mut() {
        a.partes = partes_do_arco(a);
    }
    let parciais: Vec<(bool, bool)> = (0..arcos.len())
        .map(|i| {
            (
                parcial_do_inicio(pts, &arcos, arcos[i]),
                parcial_do_fim(pts, &arcos, arcos[i]),
            )
        })
        .collect();
    for (a, (ini, fim)) in arcos.iter_mut().zip(parciais) {
        a.ini_parcial = ini;
        a.fim_parcial = fim;
    }
    let mut dono_lado: Vec<Option<usize>> = vec![None; n];
    for (ai, a) in arcos.iter().enumerate() {
        for k in 0..a.lados {
            dono_lado[(a.inicio + k) % n] = Some(ai);
        }
        if a.ini_parcial {
            dono_lado[(a.inicio + n - 1) % n] = Some(ai);
        }
        if a.fim_parcial {
            dono_lado[(a.inicio + a.lados) % n] = Some(ai);
        }
    }
    Reconhecido { arcos, dono_lado }
}

/// Um valor por lado de ENTRADA, no laço como veio (`i → i+1`, com o último voltando ao primeiro): `true` se o lado é de
/// arco, lado parcial incluído. Lado de tamanho zero (ponto repetido) é `false`. É a mesma detecção de `arredondar`.
pub fn lados_de_arco(laco: &[[f64; 2]]) -> Vec<bool> {
    let prep = preparar(laco);
    let rec = reconhecer(&prep.pts);
    let m = laco.len();
    (0..m)
        .map(|i| {
            // Lado i → i+1 de entrada: sem comprimento (ponto repetido), é falso; senão é do lado que começa no vértice
            // que o cobre no laço preparado. Um lado juntado herda o arco dele.
            let (a, b) = (prep.entrada_em[i], prep.entrada_em[(i + 1) % m]);
            a != b && rec.dono_lado[prep.cobre[a]].is_some()
        })
        .collect()
}

/// O laço pronto para reconhecer os arcos: sem pontos repetidos e sem os vértices no meio de uma reta.
struct Preparado {
    /// Os vértices que sobram, na ordem do laço.
    pts: Vec<[f64; 2]>,
    /// Para cada ponto do laço de entrada, a posição (em `sem_repetidos_com_mapa`) do ponto que o cobre.
    entrada_em: Vec<usize>,
    /// Para cada posição em `sem_repetidos_com_mapa`, a posição em `pts` do vértice que sobra logo antes (ou ele mesmo).
    cobre: Vec<usize>,
}

/// Prepara o laço: tira os repetidos (até 0,001 mm) e depois os vértices no meio de uma reta. Assim, a linha desenhada
/// sobre a peça (que parte os lados) não deixa vértice falso no meio de um lado de arco.
fn preparar(laco: &[[f64; 2]]) -> Preparado {
    let (todos, entrada_em) = sem_repetidos_com_mapa(laco);
    let vivos = tirar_no_meio_de_reta(&todos);
    let mut cobre = vec![0; todos.len()];
    let mut atual = vivos.len().saturating_sub(1);
    let mut proximo = 0;
    for (i, c) in cobre.iter_mut().enumerate() {
        if vivos.get(proximo) == Some(&i) {
            atual = proximo;
            proximo += 1;
        }
        *c = atual;
    }
    let pts = vivos.iter().map(|&i| todos[i]).collect();
    Preparado {
        pts,
        entrada_em,
        cobre,
    }
}

/// As posições dos vértices que sobram ao tirar os que estão no meio de uma reta. Um vértice P sai se o giro dele entre
/// os vizinhos que sobram é menor que `GIRO_DE_RETA_GRAUS` e todo vértice do desenho entre esses vizinhos fica a até
/// `DISTANCIA_DE_RETA_MM` da reta que os liga. A distância é medida nos vértices originais, para o erro não acumular.
/// Repete até não sair mais nenhum; não deixa menos de 3 vértices.
fn tirar_no_meio_de_reta(pts: &[[f64; 2]]) -> Vec<usize> {
    let n = pts.len();
    let mut vivo = vec![true; n];
    let mut restam = n;
    let mut mudou = true;
    while mudou && restam > 3 {
        mudou = false;
        for p in 0..n {
            if !vivo[p] || restam <= 3 {
                continue;
            }
            let (a, b) = (anterior_vivo(&vivo, p), proximo_vivo(&vivo, p));
            let giro = angulo_entre(sub(pts[p], pts[a]), sub(pts[b], pts[p]));
            if giro < GIRO_DE_RETA_GRAUS.to_radians() && no_meio_da_reta(pts, a, b) {
                vivo[p] = false;
                restam -= 1;
                mudou = true;
            }
        }
    }
    (0..n).filter(|&i| vivo[i]).collect()
}

/// O vizinho vivo anterior a `p` (no laço, com volta).
fn anterior_vivo(vivo: &[bool], p: usize) -> usize {
    let n = vivo.len();
    (1..n)
        .map(|k| (p + n - k) % n)
        .find(|&i| vivo[i])
        .unwrap_or(p)
}

/// O vizinho vivo seguinte a `p` (no laço, com volta).
fn proximo_vivo(vivo: &[bool], p: usize) -> usize {
    let n = vivo.len();
    (1..n).map(|k| (p + k) % n).find(|&i| vivo[i]).unwrap_or(p)
}

/// Todo vértice do desenho entre `a` e `b` (no sentido do laço, sem as pontas) fica a até `DISTANCIA_DE_RETA_MM` da reta
/// que liga `a` a `b`.
fn no_meio_da_reta(pts: &[[f64; 2]], a: usize, b: usize) -> bool {
    let n = pts.len();
    let mut k = (a + 1) % n;
    while k != b {
        if distancia_a_reta(pts[k], pts[a], pts[b]) > DISTANCIA_DE_RETA_MM {
            return false;
        }
        k = (k + 1) % n;
    }
    true
}

/// A distância (mm) de `p` à reta que passa por `a` e `b`; infinita se `a` e `b` coincidem.
fn distancia_a_reta(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let d = sub(b, a);
    let comp = norma(d);
    if comp == 0.0 {
        return f64::INFINITY;
    }
    cruz(d, sub(p, a)).abs() / comp
}

/// Os pontos sem repetidos e, para cada ponto do laço de entrada, o índice do ponto sem repetidos que o cobre. Os que
/// saíram no fim do laço (perto do primeiro ponto) caem no ponto 0.
fn sem_repetidos_com_mapa(laco: &[[f64; 2]]) -> (Vec<[f64; 2]>, Vec<usize>) {
    let mut kept: Vec<usize> = Vec::with_capacity(laco.len());
    for (i, &p) in laco.iter().enumerate() {
        if kept
            .last()
            .is_none_or(|&j| norma(sub(p, laco[j])) > PONTO_REPETIDO_MM)
        {
            kept.push(i);
        }
    }
    let mut primeiro_cortado: Option<usize> = None;
    while kept.len() > 1
        && norma(sub(laco[kept[0]], laco[kept[kept.len() - 1]])) <= PONTO_REPETIDO_MM
    {
        primeiro_cortado = kept.pop();
    }
    let mapa = (0..laco.len())
        .map(|i| {
            if primeiro_cortado.is_some_and(|c| i >= c) {
                0
            } else {
                match kept.partition_point(|&j| j <= i) {
                    0 => 0,
                    t => t - 1,
                }
            }
        })
        .collect();
    let pts = kept.iter().map(|&i| laco[i]).collect();
    (pts, mapa)
}

/// Os arcos do laço, sem sobrepor lados: o mais longo primeiro; empate, o que começa antes.
fn achar_arcos(pts: &[[f64; 2]]) -> Vec<Arco> {
    let n = pts.len();
    let mut candidatos: Vec<Arco> = Vec::new();
    for s in 0..n {
        // Partida cuja semente cabe dentro de um arco já achado não gera arco novo.
        let coberto = candidatos.iter().any(|a| {
            let o = (s + n - a.inicio) % n;
            o >= 1 && o + 2 * SEMENTE <= a.lados
        });
        if coberto {
            continue;
        }
        if let Some(a) = arco_a_partir_de(pts, s) {
            candidatos.push(a);
        }
    }
    candidatos.sort_by(|a, b| b.lados.cmp(&a.lados).then(a.inicio.cmp(&b.inicio)));
    let mut ocupado = vec![false; n];
    let mut aceitos = Vec::new();
    for a in candidatos {
        let lados: Vec<usize> = (0..a.lados).map(|k| (a.inicio + k) % n).collect();
        if lados.iter().any(|&j| ocupado[j]) {
            continue;
        }
        for j in lados {
            ocupado[j] = true;
        }
        aceitos.push(a);
    }
    aceitos
}

/// Lados que a semente cobre: a circunferência sai de três vértices espaçados de `SEMENTE` lados (com ruído, três
/// vértices seguidos dariam um centro impreciso).
const SEMENTE: usize = 2;

/// O arco que começa no vértice `s`, semeado por três vértices espaçados e estendido enquanto valer. `None` se a
/// semente não vale ou se o arco tem menos de `LADOS_MINIMOS` lados.
fn arco_a_partir_de(pts: &[[f64; 2]], s: usize) -> Option<Arco> {
    let n = pts.len();
    let v = |k: usize| pts[k % n];
    let fim = 2 * SEMENTE;
    let (c, r) = circuncentro(v(s), v(s + SEMENTE), v(s + fim))?;
    let giro0 = cruz(sub(v(s + 1), v(s)), sub(v(s + 2), v(s + 1)));
    if giro0 == 0.0 {
        return None;
    }
    let sentido = giro0.signum();
    let corda = norma(sub(v(s + 1), v(s)));
    let lado_ok = |j: usize| lado_do_circulo(pts, j, c, r, corda);
    let virada_ok = |j: usize| virada_do_sentido(pts, j, sentido);
    if !(0..fim).all(|i| lado_ok(s + i)) || !(1..fim).all(|i| virada_ok(s + i)) {
        return None;
    }
    let mut k = fim;
    while k < n && lado_ok(s + k) && virada_ok(s + k) {
        k += 1;
    }
    if k < LADOS_MINIMOS {
        return None;
    }
    refinar(pts, s, k, sentido)
}

/// Confere o arco com os `k` lados a partir de `s`: centro pelos vértices do meio e dos extremos (ou três espaçados,
/// na volta inteira), raio, passo e sentido de todos os vértices. `None` se algo falha.
fn refinar(pts: &[[f64; 2]], s: usize, k: usize, sentido: f64) -> Option<Arco> {
    let n = pts.len();
    let idx = |i: usize| pts[(s + i) % n];
    let inteiro = k == n;
    let m = if inteiro { n } else { k + 1 };
    let (i1, i2, i3) = if inteiro {
        (0, n / 3, 2 * n / 3)
    } else {
        (0, k / 2, k)
    };
    let (c, _) = circuncentro(idx(i1), idx(i2), idx(i3))?;
    let r = (0..m).map(|i| norma(sub(idx(i), c))).sum::<f64>() / m as f64;
    if r > RAIO_MAXIMO_MM || (0..m).any(|i| (norma(sub(idx(i), c)) - r).abs() > FOLGA_DO_RAIO_MM) {
        return None;
    }
    let limite = (PASSO_MAXIMO_GRAUS + FOLGA_DO_GRAU).to_radians();
    let mut passo = 0.0_f64;
    for i in 0..k {
        let a = angulo_entre(sub(idx(i), c), sub(idx(i + 1), c));
        if a > limite {
            return None;
        }
        passo = passo.max(a);
    }
    let virados = if inteiro { 0..n } else { 1..k };
    for i in virados {
        let (ante, meio, prox) = (idx(i + n - 1), idx(i), idx(i + 1));
        let giro = cruz(sub(meio, ante), sub(prox, meio));
        if giro == 0.0 || giro.signum() != sentido {
            return None;
        }
    }
    Some(Arco {
        inicio: s,
        lados: k,
        c,
        r,
        sentido,
        passo,
        partes: 0,
        ini_parcial: false,
        fim_parcial: false,
    })
}

/// O centro e o raio do círculo que passa pelos três pontos. `None` se são quase alinhados ou o raio passa de
/// `RAIO_MAXIMO_MM`.
fn circuncentro(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> Option<([f64; 2], f64)> {
    let (bx, by) = (b[0] - a[0], b[1] - a[1]);
    let (cx, cy) = (c[0] - a[0], c[1] - a[1]);
    let d = 2.0 * (bx * cy - by * cx);
    if d.abs() < 1e-12 {
        return None;
    }
    let (b2, c2) = (bx * bx + by * by, cx * cx + cy * cy);
    let ux = (cy * b2 - by * c2) / d;
    let uy = (bx * c2 - cx * b2) / d;
    let r = (ux * ux + uy * uy).sqrt();
    if !r.is_finite() || r > RAIO_MAXIMO_MM {
        return None;
    }
    Some(([a[0] + ux, a[1] + uy], r))
}

/// O lado `j → j+1` está no círculo (os dois pontos a `r` do centro), tem a corda da semente e o passo de até 15 graus.
fn lado_do_circulo(pts: &[[f64; 2]], j: usize, c: [f64; 2], r: f64, corda: f64) -> bool {
    let n = pts.len();
    let (p, q) = (pts[j % n], pts[(j + 1) % n]);
    let no_circulo = |x: [f64; 2]| (norma(sub(x, c)) - r).abs() <= FOLGA_DO_RAIO_MM;
    let limite = (PASSO_MAXIMO_GRAUS + FOLGA_DO_GRAU).to_radians();
    no_circulo(p)
        && no_circulo(q)
        && (norma(sub(q, p)) - corda).abs() <= FOLGA_DO_PASSO
        && angulo_entre(sub(p, c), sub(q, c)) <= limite
}

/// O vértice `j` vira para o lado `sentido` (o produto vetorial entre os dois lados tem esse sinal).
fn virada_do_sentido(pts: &[[f64; 2]], j: usize, sentido: f64) -> bool {
    let n = pts.len();
    let (a, b, c) = (pts[(j + n - 1) % n], pts[j % n], pts[(j + 1) % n]);
    let giro = cruz(sub(b, a), sub(c, b));
    giro != 0.0 && giro.signum() == sentido
}

/// Quantas partes tem cada lado inteiro: o menor `n` com `R × (1 − cos(passo / (2n))) ≤ 0,05`.
fn partes_do_arco(a: &Arco) -> usize {
    let mut n = 1;
    while a.r * (1.0 - (a.passo / (2.0 * n as f64)).cos()) > DESVIO_MM {
        n += 1;
    }
    n
}

/// Há um lado parcial antes do primeiro vértice: o vizinho `E` é um vértice fora de arco e está sobre a corda que o
/// arco teria ali, mais curto que ela.
fn parcial_do_inicio(pts: &[[f64; 2]], arcos: &[Arco], a: Arco) -> bool {
    let n = pts.len();
    if a.lados >= n {
        return false;
    }
    let j = (a.inicio + n - 1) % n;
    let v = pts[a.inicio];
    !vertice_de_arco(arcos, n, j) && lado_parcial_valido(pts[j], v, vizinho_regular(&a, v, -1.0))
}

/// Há um lado parcial depois do último vértice (o mesmo teste, do outro lado).
fn parcial_do_fim(pts: &[[f64; 2]], arcos: &[Arco], a: Arco) -> bool {
    let n = pts.len();
    if a.lados >= n {
        return false;
    }
    let v = pts[(a.inicio + a.lados) % n];
    let j = (a.inicio + a.lados + 1) % n;
    !vertice_de_arco(arcos, n, j) && lado_parcial_valido(pts[j], v, vizinho_regular(&a, v, 1.0))
}

fn vertice_de_arco(arcos: &[Arco], n: usize, j: usize) -> bool {
    arcos.iter().any(|b| (j + n - b.inicio) % n <= b.lados)
}

/// `e` está sobre a reta de `v` para `w`, do mesmo lado de `w`, e mais perto de `v` que a corda.
fn lado_parcial_valido(e: [f64; 2], v: [f64; 2], w: [f64; 2]) -> bool {
    let ab = sub(w, v);
    let ae = sub(e, v);
    let comp = norma(ab);
    comp > 0.0
        && produto(ae, ab) > 0.0
        && norma(ae) < comp - FOLGA_DO_RAIO_MM
        && cruz(ab, ae).abs() / comp <= FOLGA_DO_RAIO_MM
}

/// O ponto do arco que vem antes (`dir` −1) ou depois (`dir` +1) de `v`, um passo adiante, no mesmo círculo.
fn vizinho_regular(a: &Arco, v: [f64; 2], dir: f64) -> [f64; 2] {
    ponto_em(a.c, a.r, angulo(sub(v, a.c)) + dir * a.sentido * a.passo)
}

/// Os pontos novos do lado `j → j+1` (sem o ponto `j`), se o lado é de arco do `ai`.
fn meio_do_lado(pts: &[[f64; 2]], arcos: &[Arco], ai: usize, j: usize) -> Vec<[f64; 2]> {
    let n = pts.len();
    let a = &arcos[ai];
    let (p0, p1) = (pts[j], pts[(j + 1) % n]);
    if (j + n - a.inicio) % n < a.lados {
        meio_inteiro(a, p0, p1)
    } else {
        meio_parcial(a, p0, p1)
    }
}

/// Um lado inteiro em `partes` partes iguais de ângulo, no raio do arco.
fn meio_inteiro(a: &Arco, p0: [f64; 2], p1: [f64; 2]) -> Vec<[f64; 2]> {
    let t0 = angulo(sub(p0, a.c));
    let m = angulo_entre(sub(p0, a.c), sub(p1, a.c));
    (1..a.partes)
        .map(|t| ponto_em(a.c, a.r, t0 + a.sentido * m * t as f64 / a.partes as f64))
        .collect()
}

/// Um lado parcial: partes do mesmo passo refinado (a última pode ser menor); o raio vai em linha reta de um ponto
/// ao outro, conforme o ângulo.
fn meio_parcial(a: &Arco, p0: [f64; 2], p1: [f64; 2]) -> Vec<[f64; 2]> {
    let (u, v) = (sub(p0, a.c), sub(p1, a.c));
    let (r0, r1) = (norma(u), norma(v));
    let m = angulo_entre(u, v);
    let sentido = if cruz(u, v) < 0.0 { -1.0 } else { 1.0 };
    let t0 = angulo(u);
    let h = a.passo / a.partes as f64;
    let mut saida = Vec::new();
    let mut t = 1;
    while (t as f64) * h < m - 1e-9 {
        let k = t as f64 * h;
        let r = r0 + (r1 - r0) * k / m;
        saida.push(ponto_em(a.c, r, t0 + sentido * k));
        t += 1;
    }
    saida
}

/// Põe os extremos do arco (nas direções do eixo e da perpendicular) no contorno. Se já há um ponto a menos de 0,01
/// grau, ele vira o extremo, a não ser que seja vértice do desenho.
fn pontos_extremos(saida: &mut Vec<Ponto>, ai: usize, a: &Arco, eixo: [f64; 2], pts: &[[f64; 2]]) {
    let theta_eixo = angulo(eixo);
    let folga = FOLGA_DO_GRAU.to_radians();
    for q in 0..4 {
        let theta_d = theta_eixo + q as f64 * FRAC_PI_2;
        let (ordem, fechado) = pontos_do_arco(saida.as_slice(), ai);
        if ordem.is_empty() {
            return;
        }
        let angs: Vec<f64> = ordem
            .iter()
            .map(|&i| angulo(sub(saida[i].xy, a.c)))
            .collect();
        let off = |th: f64| normaliza_tau(a.sentido * (th - angs[0]));
        // Só os lados inteiros do arco valem para extremo: do vértice inicial ao final. O lado parcial tem o raio em linha
        // reta até E; um extremo ali ficaria fora dessa linha (é o bico do lado parcial).
        let n = pts.len();
        let (lo, hi) = if fechado {
            (0.0, TAU)
        } else {
            (
                off(angulo(sub(pts[a.inicio], a.c))),
                off(angulo(sub(pts[(a.inicio + a.lados) % n], a.c))),
            )
        };
        let od = off(theta_d);
        if od < lo - 1e-9 || od > hi + 1e-9 {
            continue;
        }
        let no_inteiro = |t: usize| (lo - 1e-9..=hi + 1e-9).contains(&off(angs[t]));
        if let Some(t) =
            (0..ordem.len()).find(|&t| no_inteiro(t) && dist_angular(angs[t], theta_d) <= folga)
        {
            let i = ordem[t];
            if !saida[i].vertice {
                saida[i].xy = ponto_em(a.c, a.r, theta_d);
            }
            continue;
        }
        if let Some(t) = (0..ordem.len()).rev().find(|&t| off(angs[t]) < od) {
            saida.insert(
                ordem[t] + 1,
                Ponto {
                    xy: ponto_em(a.c, a.r, theta_d),
                    vertice: false,
                    dono: Some(ai),
                },
            );
        }
    }
}

/// Os índices dos pontos do arco `ai`, na ordem do desenho, e se é volta inteira. Um ponto é do arco se o lado que sai
/// dele é do arco; o último vértice entra porque o lado que chega nele é do arco.
fn pontos_do_arco(saida: &[Ponto], ai: usize) -> (Vec<usize>, bool) {
    let n = saida.len();
    let dono = |i: usize| saida[i % n].dono == Some(ai);
    let inicio = (0..n).find(|&i| dono(i) && !dono((i + n - 1) % n));
    let f = match inicio {
        Some(f) => f,
        None if (0..n).all(dono) => return ((0..n).collect(), true),
        None => return (Vec::new(), false),
    };
    let mut ordem = Vec::new();
    let mut i = f;
    loop {
        ordem.push(i);
        if !dono(i) || ordem.len() == n {
            break;
        }
        i = (i + 1) % n;
    }
    // Volta inteira: deu a volta e o último ponto também tem lado de arco (sem isso, um arco com n pontos seria fechado).
    let fechado = ordem.len() == n && ordem.last().is_some_and(|&i| dono(i));
    (ordem, fechado)
}

/// Sequência de 5 ou mais lados fora de arco, todos virando para o mesmo lado, com giro de 0,1 a 15 graus entre
/// lados. Não muda os pontos; só diz se há curva em lados retos.
fn tem_curva_em_lados_retos(pts: &[[f64; 2]], dono_lado: &[Option<usize>]) -> bool {
    let n = pts.len();
    let giro = |j: usize| {
        let (a, b, c) = (pts[(j + n - 1) % n], pts[j], pts[(j + 1) % n]);
        cruz(sub(b, a), sub(c, b))
            .atan2(produto(sub(b, a), sub(c, b)))
            .to_degrees()
    };
    for (i, dono) in dono_lado.iter().enumerate() {
        if dono.is_some() {
            continue;
        }
        let mut lados = 1;
        let mut sinal = 0.0;
        let mut j = i;
        while lados < n {
            let prox = (j + 1) % n;
            if dono_lado[prox].is_some() {
                break;
            }
            let g = giro(prox);
            // A folga de 0,01 grau: um giro de 15 graus exato (24 lados) sai com ruído de ponto flutuante e não pode cair fora.
            if g.abs() < GIRO_MINIMO_GRAUS || g.abs() > PASSO_MAXIMO_GRAUS + FOLGA_DO_GRAU {
                break;
            }
            let s = g.signum();
            if sinal != 0.0 && s != sinal {
                break;
            }
            sinal = s;
            lados += 1;
            j = prox;
            if lados >= LADOS_MINIMOS {
                return true;
            }
        }
    }
    false
}

/// O ponto de um círculo de raio `r`, no ângulo `th` (radianos), em volta de `c`.
fn ponto_em(c: [f64; 2], r: f64, th: f64) -> [f64; 2] {
    [c[0] + r * th.cos(), c[1] + r * th.sin()]
}

/// Distância angular entre dois ângulos (radianos), em [0, π].
fn dist_angular(a: f64, b: f64) -> f64 {
    ((a - b + std::f64::consts::PI).rem_euclid(TAU) - std::f64::consts::PI).abs()
}

/// Ângulo de `u` (radianos), no intervalo [0, 2π).
fn normaliza_tau(x: f64) -> f64 {
    x.rem_euclid(TAU)
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn norma(u: [f64; 2]) -> f64 {
    produto(u, u).sqrt()
}

fn produto(u: [f64; 2], v: [f64; 2]) -> f64 {
    u[0] * v[0] + u[1] * v[1]
}

fn cruz(u: [f64; 2], v: [f64; 2]) -> f64 {
    u[0] * v[1] - u[1] * v[0]
}

fn angulo(u: [f64; 2]) -> f64 {
    u[1].atan2(u[0])
}

/// Ângulo sem sinal entre `u` e `v`, em [0, π].
fn angulo_entre(u: [f64; 2], v: [f64; 2]) -> f64 {
    cruz(u, v).abs().atan2(produto(u, v))
}
