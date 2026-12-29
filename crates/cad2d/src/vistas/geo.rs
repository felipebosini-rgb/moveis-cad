//! Geometria 2D de apoio das vistas: vetores, grade de busca e contorno da união de polígonos
//! convexos. Tudo em `f64`, em milímetros, sem alocar nada que dependa de ordem de tabela
//! hash (a saída é determinística).

use std::collections::HashMap;

/// Tolerância geométrica das vistas, em mm (1 µm, a mesma do `modelo`).
pub(crate) const TOL: f64 = modelo::TOLERANCIA_POLIGONO;

pub(crate) type P = (f64, f64);

pub(crate) fn sub(a: P, b: P) -> P {
    (a.0 - b.0, a.1 - b.1)
}

pub(crate) fn soma(a: P, b: P) -> P {
    (a.0 + b.0, a.1 + b.1)
}

pub(crate) fn mul(a: P, k: f64) -> P {
    (a.0 * k, a.1 * k)
}

pub(crate) fn dot(a: P, b: P) -> f64 {
    a.0 * b.0 + a.1 * b.1
}

/// Produto vetorial (componente z).
pub(crate) fn cruz(a: P, b: P) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

pub(crate) fn norma(a: P) -> f64 {
    a.0.hypot(a.1)
}

pub(crate) fn dist(a: P, b: P) -> f64 {
    norma(sub(a, b))
}

pub(crate) fn finito(p: P) -> bool {
    p.0.is_finite() && p.1.is_finite()
}

/// Área com sinal (positiva no sentido anti-horário).
pub(crate) fn area_com_sinal(pts: &[P]) -> f64 {
    let n = pts.len();
    if n < 3 {
        return 0.0;
    }
    let o = pts[0];
    (0..n)
        .map(|i| {
            let (p, q) = (sub(pts[i], o), sub(pts[(i + 1) % n], o));
            cruz(p, q)
        })
        .sum::<f64>()
        / 2.0
}

pub(crate) fn caixa_dos_pontos(pts: &[P]) -> [f64; 4] {
    let mut c = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for p in pts {
        c[0] = c[0].min(p.0);
        c[1] = c[1].min(p.1);
        c[2] = c[2].max(p.0);
        c[3] = c[3].max(p.1);
    }
    c
}

pub(crate) fn caixas_se_tocam(a: &[f64; 4], b: &[f64; 4], folga: f64) -> bool {
    a[0] <= b[2] + folga && b[0] <= a[2] + folga && a[1] <= b[3] + folga && b[1] <= a[3] + folga
}

/// Distância de `p` ao segmento `a`-`b` e o parâmetro (0 a 1) do pé da perpendicular.
pub(crate) fn ponto_a_segmento(p: P, a: P, b: P) -> (f64, f64) {
    let ab = sub(b, a);
    let l2 = dot(ab, ab);
    let t = if l2 <= 0.0 {
        0.0
    } else {
        (dot(sub(p, a), ab) / l2).clamp(0.0, 1.0)
    };
    (dist(p, soma(a, mul(ab, t))), t)
}

// ---------------------------------------------------------------------------------------
// Grade de busca por caixa
// ---------------------------------------------------------------------------------------

/// Máximo de células que uma caixa ocupa na grade; acima disso o item vai para a lista dos
/// "grandes" (comparados com todos), para uma parede de 1 000 km não gerar milhões de células.
const CELULAS_POR_ITEM: i64 = 64;

/// Grade uniforme de caixas: `candidatos` devolve, em ordem crescente e sem repetição, os itens
/// cuja caixa pode tocar a pedida (um item pode vir a mais, nunca a menos).
pub(crate) struct Grade {
    celula: f64,
    mapa: HashMap<(i64, i64), Vec<u32>>,
    grandes: Vec<u32>,
    total: u32,
}

impl Grade {
    pub(crate) fn nova(caixas: &[[f64; 4]], celula: f64) -> Self {
        let mut g = Grade {
            celula: celula.max(1.0),
            mapa: HashMap::new(),
            grandes: Vec::new(),
            total: u32::try_from(caixas.len()).unwrap_or(u32::MAX),
        };
        for (i, c) in caixas.iter().enumerate() {
            let i = i as u32;
            match g.celulas(c) {
                Some(((x0, y0), (x1, y1))) => {
                    for x in x0..=x1 {
                        for y in y0..=y1 {
                            g.mapa.entry((x, y)).or_default().push(i);
                        }
                    }
                }
                None => g.grandes.push(i),
            }
        }
        g
    }

    /// A faixa de células da caixa, ou `None` se são células demais (ou a caixa não é finita).
    fn celulas(&self, c: &[f64; 4]) -> Option<((i64, i64), (i64, i64))> {
        if !c.iter().all(|v| v.is_finite()) {
            return None;
        }
        let f = |v: f64| (v / self.celula).floor();
        let (x0, y0, x1, y1) = (f(c[0]), f(c[1]), f(c[2]), f(c[3]));
        if (x1 - x0 + 1.0) * (y1 - y0 + 1.0) > CELULAS_POR_ITEM as f64 {
            return None;
        }
        Some(((x0 as i64, y0 as i64), (x1 as i64, y1 as i64)))
    }

    pub(crate) fn candidatos(&self, caixa: &[f64; 4], folga: f64, saida: &mut Vec<u32>) {
        saida.clear();
        let c = [
            caixa[0] - folga,
            caixa[1] - folga,
            caixa[2] + folga,
            caixa[3] + folga,
        ];
        match self.celulas(&c) {
            Some(((x0, y0), (x1, y1))) => {
                for x in x0..=x1 {
                    for y in y0..=y1 {
                        if let Some(v) = self.mapa.get(&(x, y)) {
                            saida.extend_from_slice(v);
                        }
                    }
                }
                saida.extend_from_slice(&self.grandes);
            }
            None => saida.extend(0..self.total),
        }
        saida.sort_unstable();
        saida.dedup();
    }
}

// ---------------------------------------------------------------------------------------
// Contorno da união de polígonos convexos
// ---------------------------------------------------------------------------------------

/// Polígono convexo no sentido anti-horário.
#[derive(Clone, Debug)]
pub(crate) struct Poligono {
    pub pts: Vec<P>,
    pub caixa: [f64; 4],
}

impl Poligono {
    /// Põe no sentido anti-horário; `None` se tem menos de 3 vértices distintos ou área nula.
    pub(crate) fn novo(mut pts: Vec<P>) -> Option<Self> {
        let mut limpo: Vec<P> = Vec::with_capacity(pts.len());
        for p in pts.drain(..) {
            if !finito(p) {
                return None;
            }
            if limpo.last().is_none_or(|&q| dist(p, q) > TOL) {
                limpo.push(p);
            }
        }
        while limpo.len() > 1 && dist(limpo[0], limpo[limpo.len() - 1]) <= TOL {
            limpo.pop();
        }
        if limpo.len() < 3 {
            return None;
        }
        let a = area_com_sinal(&limpo);
        if a.is_nan() || a.abs() <= TOL * TOL {
            return None;
        }
        if a < 0.0 {
            limpo.reverse();
        }
        let caixa = caixa_dos_pontos(&limpo);
        Some(Poligono { pts: limpo, caixa })
    }

    fn aresta(&self, k: usize) -> (P, P) {
        (self.pts[k], self.pts[(k + 1) % self.pts.len()])
    }

    /// Normal para fora da aresta `k` (unitária).
    fn normal_de(&self, k: usize) -> P {
        let (a, b) = self.aresta(k);
        let d = sub(b, a);
        let l = norma(d);
        (d.1 / l, -d.0 / l)
    }

    /// Distância com sinal ao polígono convexo: negativa dentro, positiva fora; junto com a
    /// aresta mais próxima da fronteira.
    fn distancia_com_sinal(&self, p: P) -> (f64, usize) {
        let mut melhor = (f64::NEG_INFINITY, 0usize);
        for k in 0..self.pts.len() {
            let (a, _) = self.aresta(k);
            let d = dot(sub(p, a), self.normal_de(k));
            if d > melhor.0 {
                melhor = (d, k);
            }
        }
        melhor
    }
}

/// Um pedaço do contorno: parte de uma aresta de um polígono que não fica dentro de outro.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pedaco {
    pub a: P,
    pub b: P,
    /// Índice do polígono dono.
    pub poligono: usize,
    /// Índice da aresta no polígono.
    pub aresta: usize,
    /// Índice do pedaço dentro da aresta.
    pub parte: usize,
}

/// Interseção própria de dois segmentos: o parâmetro `t` em `a`-`b` (estritamente dentro).
fn cruzamento(a: P, b: P, c: P, d: P) -> Option<f64> {
    let (r, s) = (sub(b, a), sub(d, c));
    let den = cruz(r, s);
    let (lr, ls) = (norma(r), norma(s));
    if den.abs() <= 1e-9 * lr * ls {
        return None;
    }
    let ac = sub(c, a);
    let t = cruz(ac, s) / den;
    let u = cruz(ac, r) / den;
    let (et, eu) = (TOL / lr, TOL / ls);
    (t > et && t < 1.0 - et && u > -eu && u < 1.0 + eu).then_some(t)
}

/// Contorno da união de retângulos alinhados aos eixos (as caixas dos trechos de um móvel L ou U,
/// no sistema do móvel), em laços de vértices anti-horários, um por componente conexo. Os
/// vértices colineares saem (um L tem 6, um U tem 8). Cada retângulo é `[x0, y0, x1, y1]`.
///
/// É exato para retângulos alinhados: divide o plano pelas coordenadas dos cantos e marca as
/// células cobertas; o contorno são as arestas entre célula coberta e não coberta. Os retângulos
/// que só se encostam (como o trecho que passa e o que para) formam uma só figura.
///
/// Limite: duas células que se tocam só por um canto têm duas arestas saindo do mesmo vértice, e
/// o mapa de arestas guarda só uma delas. Os L e os U não têm esse caso (o recorte deles é por
/// lado), mas quem usar com outras formas tem de cuidar disso antes.
pub(crate) fn contorno_da_uniao_retangular(retangulos: &[[f64; 4]]) -> Vec<Vec<P>> {
    let mut xs: Vec<f64> = retangulos.iter().flat_map(|r| [r[0], r[2]]).collect();
    let mut ys: Vec<f64> = retangulos.iter().flat_map(|r| [r[1], r[3]]).collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup();
    ys.sort_by(f64::total_cmp);
    ys.dedup();
    if xs.len() < 2 || ys.len() < 2 {
        return Vec::new();
    }
    let (nx, ny) = (xs.len() - 1, ys.len() - 1);
    // Célula (i, j) coberta se algum retângulo a cobre por inteiro (as células são as da grade).
    let coberta = |i: usize, j: usize| {
        retangulos
            .iter()
            .any(|r| r[0] <= xs[i] && xs[i + 1] <= r[2] && r[1] <= ys[j] && ys[j + 1] <= r[3])
    };
    let mut grade = vec![vec![false; ny]; nx];
    for (i, linha) in grade.iter_mut().enumerate() {
        for (j, c) in linha.iter_mut().enumerate() {
            *c = coberta(i, j);
        }
    }
    let dentro = |i: isize, j: isize| {
        i >= 0 && j >= 0 && (i as usize) < nx && (j as usize) < ny && grade[i as usize][j as usize]
    };
    // Arestas dirigidas no sentido anti-horário (a região fica à esquerda), por vértice de origem.
    // Vértice = índice (i, j) nas coordenadas `xs`, `ys`.
    let mut saida: HashMap<(usize, usize), (usize, usize)> = HashMap::new();
    for (i, linha) in grade.iter().enumerate() {
        for (j, &coberta) in linha.iter().enumerate() {
            if !coberta {
                continue;
            }
            let (ii, jj) = (i as isize, j as isize);
            if !dentro(ii, jj - 1) {
                saida.insert((i, j), (i + 1, j));
            }
            if !dentro(ii + 1, jj) {
                saida.insert((i + 1, j), (i + 1, j + 1));
            }
            if !dentro(ii, jj + 1) {
                saida.insert((i + 1, j + 1), (i, j + 1));
            }
            if !dentro(ii - 1, jj) {
                saida.insert((i, j + 1), (i, j));
            }
        }
    }
    let mut laços = Vec::new();
    while let Some(&inicio) = saida.keys().min() {
        let mut vertices = Vec::new();
        let mut atual = inicio;
        while let Some(proximo) = saida.remove(&atual) {
            vertices.push(atual);
            atual = proximo;
            if atual == inicio {
                break;
            }
        }
        // Sai o que é colinear com os vizinhos (o vértice do meio de três no mesmo eixo).
        let n = vertices.len();
        let pontos: Vec<P> = vertices.iter().map(|&(i, j)| (xs[i], ys[j])).collect();
        let mut contorno = Vec::new();
        for k in 0..n {
            let (a, b, c) = (pontos[(k + n - 1) % n], pontos[k], pontos[(k + 1) % n]);
            let reta = (a.0 - b.0).abs() < TOL && (b.0 - c.0).abs() < TOL
                || (a.1 - b.1).abs() < TOL && (b.1 - c.1).abs() < TOL;
            if !reta {
                contorno.push(b);
            }
        }
        laços.push(contorno);
    }
    laços
}

/// O contorno da união dos polígonos: cada aresta é cortada nos pontos onde outro polígono a
/// toca ou cruza, e ficam os pedaços que não estão dentro de outro polígono. Pedaço sobre uma
/// aresta de outro polígono: com sentidos opostos (as duas paredes se encostam de frente) é
/// interno e some; com o mesmo sentido (sobreposição) fica o do polígono de menor índice.
///
/// `trabalho` é o orçamento de comparações aresta x aresta: ao acabar, o resto das arestas sai
/// inteiro (sem cortar) e o retorno diz `false`. Determinístico.
pub(crate) fn contorno_da_uniao(
    polis: &[Poligono],
    trabalho: &mut u64,
    celula: f64,
) -> (Vec<Pedaco>, bool) {
    let caixas: Vec<[f64; 4]> = polis.iter().map(|p| p.caixa).collect();
    let grade = Grade::nova(&caixas, celula);
    let mut saida = Vec::new();
    let mut completo = true;
    let mut vizinhos: Vec<u32> = Vec::new();
    let mut cortes: Vec<f64> = Vec::new();
    for (i, pol) in polis.iter().enumerate() {
        grade.candidatos(&pol.caixa, TOL, &mut vizinhos);
        // Vizinho cuja caixa não toca a deste polígono não corta nenhuma aresta e não cobre nenhum
        // meio de pedaço: os dois laços abaixo já o pulam com este mesmo teste. Tirá-lo aqui antes da
        // conta do custo deixa o resultado igual e o gasto só cai.
        vizinhos.retain(|&j| {
            j as usize != i && caixas_se_tocam(&pol.caixa, &polis[j as usize].caixa, TOL)
        });
        let custo = (vizinhos
            .iter()
            .map(|&j| polis[j as usize].pts.len() as u64)
            .sum::<u64>()
            + 1)
            * pol.pts.len() as u64;
        let sem_orcamento = *trabalho < custo;
        if sem_orcamento {
            completo = false;
        } else {
            *trabalho -= custo;
        }
        for k in 0..pol.pts.len() {
            let (a, b) = pol.aresta(k);
            let comp = dist(a, b);
            if sem_orcamento {
                saida.push(Pedaco {
                    a,
                    b,
                    poligono: i,
                    aresta: k,
                    parte: 0,
                });
                continue;
            }
            let dir = mul(sub(b, a), 1.0 / comp);
            cortes.clear();
            cortes.extend([0.0, 1.0]);
            for &j in &vizinhos {
                let outro = &polis[j as usize];
                if !caixas_se_tocam(&pol.caixa, &outro.caixa, TOL) {
                    continue;
                }
                for m in 0..outro.pts.len() {
                    let (c, d) = outro.aresta(m);
                    if let Some(t) = cruzamento(a, b, c, d) {
                        cortes.push(t);
                    }
                    // Vértice do outro sobre esta aresta.
                    let (dc, tc) = ponto_a_segmento(c, a, b);
                    if dc <= TOL && tc * comp > TOL && (1.0 - tc) * comp > TOL {
                        cortes.push(tc);
                    }
                }
            }
            cortes.sort_by(f64::total_cmp);
            let mut anterior = cortes[0];
            let mut parte = 0usize;
            let mut pedacos: Vec<(f64, f64)> = Vec::new();
            for &t in &cortes[1..] {
                if (t - anterior) * comp > TOL {
                    pedacos.push((anterior, t));
                    anterior = t;
                } else if t >= 1.0 {
                    // Fecha o último pedaço no fim da aresta.
                    if let Some(u) = pedacos.last_mut() {
                        u.1 = 1.0;
                    }
                }
            }
            for (t0, t1) in pedacos {
                let (pa, pb) = (soma(a, mul(dir, t0 * comp)), soma(a, mul(dir, t1 * comp)));
                let meio = mul(soma(pa, pb), 0.5);
                let mut fica = true;
                for &j in &vizinhos {
                    let outro = &polis[j as usize];
                    if !caixas_se_tocam(&pol.caixa, &outro.caixa, TOL) {
                        continue;
                    }
                    let (d, m) = outro.distancia_com_sinal(meio);
                    if d < -TOL {
                        fica = false;
                        break;
                    }
                    if d <= TOL {
                        // Na fronteira do outro: só conta se for a mesma reta (aresta paralela).
                        let (c, e) = outro.aresta(m);
                        let paralela = cruz(dir, sub(e, c)).abs() <= 1e-6 * dist(c, e);
                        if paralela {
                            let oposta = dot(dir, sub(e, c)) < 0.0;
                            if oposta || (j as usize) < i {
                                fica = false;
                                break;
                            }
                        }
                    }
                }
                if fica {
                    saida.push(Pedaco {
                        a: pa,
                        b: pb,
                        poligono: i,
                        aresta: k,
                        parte,
                    });
                    parte += 1;
                }
            }
        }
    }
    (saida, completo)
}

/// Os trechos do segmento `a`-`b` que ficam dentro do polígono `pol`, como intervalos `(t0, t1)` do
/// parâmetro 0 a 1, em ordem. O polígono pode ser côncavo (uma laje em L, por exemplo): o segmento
/// pode entrar e sair mais de uma vez, e cada trecho dentro dá um intervalo. Trecho sobre uma aresta
/// conta como dentro (a fronteira é do polígono). Vazio se o segmento não entra, ou se toca só num
/// ponto. Os intervalos vizinhos que se encostam saem fundidos.
pub(crate) fn intervalos_no_poligono(a: P, b: P, pol: &Poligono) -> Vec<(f64, f64)> {
    let d = sub(b, a);
    let comp = norma(d);
    if comp <= TOL {
        return Vec::new();
    }
    // Quebras: os parâmetros em que o segmento cruza uma aresta, ou em que uma aresta colinear
    // começa ou termina. Entre duas quebras consecutivas o segmento está todo dentro ou todo fora.
    let mut quebras = vec![0.0, 1.0];
    let n = pol.pts.len();
    for k in 0..n {
        let (p, q) = pol.aresta(k);
        let e = sub(q, p);
        let w = sub(p, a);
        let den = cruz(d, e);
        if den.abs() <= 1e-12 * comp * norma(e) {
            // Paralelas: só importam se estão na mesma reta; as pontas da aresta viram quebras.
            if cruz(w, d).abs() <= TOL * comp {
                for ponto in [p, q] {
                    let t = dot(sub(ponto, a), d) / (comp * comp);
                    if (0.0..=1.0).contains(&t) {
                        quebras.push(t);
                    }
                }
            }
            continue;
        }
        let t = cruz(w, e) / den;
        let s = cruz(w, d) / den;
        if (-1e-9..=1.0 + 1e-9).contains(&s) && (0.0..=1.0).contains(&t) {
            quebras.push(t);
        }
    }
    quebras.sort_by(f64::total_cmp);

    let mut intervalos: Vec<(f64, f64)> = Vec::new();
    for par in quebras.windows(2) {
        let (u, v) = (par[0], par[1]);
        if (v - u) * comp <= TOL {
            continue;
        }
        let meio = soma(a, mul(d, (u + v) * 0.5));
        if !dentro_ou_na_fronteira(pol, meio) {
            continue;
        }
        match intervalos.last_mut() {
            // Encostado no anterior (um cruzamento que passa de dentro para dentro): funde.
            Some(ultimo) if (u - ultimo.1) * comp <= TOL => ultimo.1 = v,
            _ => intervalos.push((u, v)),
        }
    }
    intervalos
}

/// Ponto dentro do polígono (regra par-ímpar), ou sobre a fronteira dele, a até `TOL`.
pub(crate) fn dentro_ou_na_fronteira(pol: &Poligono, p: P) -> bool {
    for k in 0..pol.pts.len() {
        let (c, e) = pol.aresta(k);
        if ponto_a_segmento(p, c, e).0 <= TOL {
            return true;
        }
    }
    let mut dentro = false;
    let mut j = pol.pts.len() - 1;
    for i in 0..pol.pts.len() {
        let ((xi, yi), (xj, yj)) = (pol.pts[i], pol.pts[j]);
        if (yi > p.1) != (yj > p.1) && p.0 < (xj - xi) * (p.1 - yi) / (yj - yi) + xi {
            dentro = !dentro;
        }
        j = i;
    }
    dentro
}

/// A área, em mm², dos laços de fora da união (o prédio no piso, sem os furos), e quantos laços não fecharam.
/// Encadeia as peças da borda em laços pelos pontos de encontro (com a tolerância da planta); cada peça tem a
/// parede à esquerda, então o laço de fora dá área positiva e o furo (um cômodo cercado), negativa: só os
/// positivos entram. Um laço que não fecha (ponto de encontro sem par, uma folga entre paredes) não entra na
/// área e conta em `abertos`: quem usa a área decide o que fazer com ele (S5 da 2ª revisão do PR 144).
pub(crate) fn area_dos_lacos_de_fora(pedacos: &[Pedaco]) -> (f64, usize) {
    let mut usado = vec![false; pedacos.len()];
    let mut total = 0.0;
    let mut abertos = 0;
    for inicio in 0..pedacos.len() {
        if usado[inicio] {
            continue;
        }
        usado[inicio] = true;
        let mut laco = vec![pedacos[inicio].a];
        let mut atual = inicio;
        let fechou = loop {
            let p = pedacos[atual].b;
            if dist(p, laco[0]) <= TOL {
                break true;
            }
            laco.push(p);
            match (0..pedacos.len()).find(|&j| !usado[j] && dist(pedacos[j].a, p) <= TOL) {
                Some(j) => {
                    usado[j] = true;
                    atual = j;
                }
                None => break false,
            }
        };
        if fechou {
            let area = area_com_sinal(&laco);
            if area > 0.0 {
                total += area;
            }
        } else {
            abertos += 1;
        }
    }
    (total, abertos)
}

/// Folga, em mm, para juntar segmentos da mesma reta: os quatro pontos ficam a até essa distância
/// da reta do resultado, e o vão entre eles, ao longo da reta, é de até essa distância.
const FOLGA_DA_EMENDA: f64 = 0.002;

/// Abaixo disso (mm), o segmento some depois de juntar.
const MENOR_SEGMENTO: f64 = 0.003;

fn caixa_do_segmento((a, b): (P, P)) -> [f64; 4] {
    caixa_dos_pontos(&[a, b])
}

/// Tamanho da célula da grade: a mediana da maior dimensão das caixas, para uma peça de muitos
/// lados curtos não cair toda numa célula só.
fn celula_da_emenda(caixas: &[[f64; 4]]) -> f64 {
    let mut dimensoes: Vec<f64> = caixas
        .iter()
        .map(|c| (c[2] - c[0]).max(c[3] - c[1]))
        .collect();
    dimensoes.sort_by(f64::total_cmp);
    dimensoes.get(dimensoes.len() / 2).copied().unwrap_or(1.0)
}

/// Junta os segmentos de uma mesma peça que estão na mesma reta e se tocam ou se sobrepõem, em
/// qualquer sentido. O arredondamento do µm parte uma reta em pedaços nas junções; aqui eles viram
/// um. Dois lados vizinhos de um polígono (giro de poucos graus) nunca juntam: o ponto do vizinho
/// fica longe da reta do outro. O resultado fica na posição do primeiro segmento do grupo, no
/// sentido dele. Repete até não mudar; depois some o que tem menos de [`MENOR_SEGMENTO`].
pub(crate) fn juntar_na_mesma_reta(segmentos: Vec<(P, P)>) -> Vec<(P, P)> {
    let mut vivos: Vec<Option<(P, P)>> = segmentos.into_iter().map(Some).collect();
    loop {
        let idx: Vec<usize> = (0..vivos.len()).filter(|&i| vivos[i].is_some()).collect();
        let caixas: Vec<[f64; 4]> = idx
            .iter()
            .filter_map(|&i| vivos[i].map(caixa_do_segmento))
            .collect();
        let grade = Grade::nova(&caixas, celula_da_emenda(&caixas));
        let mut cand = Vec::new();
        let mut mudou = false;
        for &i in &idx {
            let Some(a) = vivos[i] else { continue };
            grade.candidatos(&caixa_do_segmento(a), FOLGA_DA_EMENDA, &mut cand);
            for &k in &cand {
                let j = idx[k as usize];
                if j == i {
                    continue;
                }
                // O primeiro do grupo (menor posição) fica; o outro sai da lista.
                let (r, o) = if j < i { (j, i) } else { (i, j) };
                let (Some(rep), Some(outro)) = (vivos[r], vivos[o]) else {
                    continue;
                };
                if let Some(junto) = fundir(rep, outro) {
                    vivos[r] = Some(junto);
                    vivos[o] = None;
                    mudou = true;
                    if o == i {
                        break;
                    }
                }
            }
        }
        if !mudou {
            break;
        }
    }
    vivos
        .into_iter()
        .flatten()
        .filter(|&s| dist(s.0, s.1) >= MENOR_SEGMENTO)
        .collect()
}

/// O segmento que junta `rep` e `outro`, se os dois estão na mesma reta dentro da folga (ver
/// [`juntar_na_mesma_reta`]). O sentido vem do `rep` (do `outro`, se o `rep` tem comprimento zero).
fn fundir(rep: (P, P), outro: (P, P)) -> Option<(P, P)> {
    let d = sub(rep.1, rep.0);
    let d = if norma(d) > 0.0 {
        d
    } else {
        sub(outro.1, outro.0)
    };
    let l = norma(d);
    if !l.is_finite() || l <= 0.0 {
        return None;
    }
    let u = mul(d, 1.0 / l);
    let ao_longo = |p: P| dot(sub(p, rep.0), u);
    let pontos = [rep.0, rep.1, outro.0, outro.1];
    let ini = *pontos
        .iter()
        .min_by(|p, q| ao_longo(**p).total_cmp(&ao_longo(**q)))?;
    let fim = *pontos
        .iter()
        .max_by(|p, q| ao_longo(**p).total_cmp(&ao_longo(**q)))?;
    let v = sub(fim, ini);
    let lf = norma(v);
    if !lf.is_finite() || lf <= 0.0 {
        return None;
    }
    let normal = (-v.1 / lf, v.0 / lf);
    if pontos
        .iter()
        .any(|&p| dot(sub(p, ini), normal).abs() > FOLGA_DA_EMENDA)
    {
        return None;
    }
    let faixa = |s: (P, P)| {
        (
            ao_longo(s.0).min(ao_longo(s.1)),
            ao_longo(s.0).max(ao_longo(s.1)),
        )
    };
    let ((a0, a1), (b0, b1)) = (faixa(rep), faixa(outro));
    let vao = (b0 - a1).max(a0 - b1).max(0.0);
    (vao <= FOLGA_DA_EMENDA).then_some((ini, fim))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn quadrado(x: f64, y: f64, l: f64) -> Poligono {
        Poligono::novo(vec![(x, y), (x + l, y), (x + l, y + l), (x, y + l)]).unwrap()
    }

    #[test]
    fn contorno_de_um_retangulo_sao_seus_quatro_cantos_anti_horarios() {
        assert_eq!(
            contorno_da_uniao_retangular(&[[0.0, 0.0, 2.0, 1.0]]),
            vec![vec![(0.0, 0.0), (2.0, 0.0), (2.0, 1.0), (0.0, 1.0)]]
        );
        assert!(contorno_da_uniao_retangular(&[]).is_empty());
    }

    #[test]
    fn contorno_junta_retangulos_que_se_encostam_e_tira_os_colineares() {
        // Lado a lado: a aresta comum some e o retângulo sai com 4 vértices.
        assert_eq!(
            contorno_da_uniao_retangular(&[[0.0, 0.0, 1.0, 1.0], [1.0, 0.0, 2.0, 1.0]]),
            vec![vec![(0.0, 0.0), (2.0, 0.0), (2.0, 1.0), (0.0, 1.0)]]
        );
        // Um em cima do outro, com o mesmo X: também um retângulo só.
        assert_eq!(
            contorno_da_uniao_retangular(&[[0.0, 0.0, 1.0, 1.0], [0.0, 1.0, 1.0, 2.0]]),
            vec![vec![(0.0, 0.0), (1.0, 0.0), (1.0, 2.0), (0.0, 2.0)]]
        );
    }

    #[test]
    fn contorno_de_um_l_tem_seis_vertices_em_ordem() {
        assert_eq!(
            contorno_da_uniao_retangular(&[[0.0, 0.0, 2.0, 1.0], [0.0, 1.0, 1.0, 3.0]]),
            vec![vec![
                (0.0, 0.0),
                (2.0, 0.0),
                (2.0, 1.0),
                (1.0, 1.0),
                (1.0, 3.0),
                (0.0, 3.0),
            ]]
        );
    }

    #[test]
    fn contorno_de_retangulos_sobrepostos_corta_o_que_fica_dentro() {
        assert_eq!(
            contorno_da_uniao_retangular(&[[0.0, 0.0, 2.0, 2.0], [1.0, 1.0, 3.0, 3.0]]),
            vec![vec![
                (0.0, 0.0),
                (2.0, 0.0),
                (2.0, 1.0),
                (3.0, 1.0),
                (3.0, 3.0),
                (1.0, 3.0),
                (1.0, 2.0),
                (0.0, 2.0),
            ]]
        );
    }

    #[test]
    fn contorno_de_retangulos_separados_sao_dois_laços() {
        assert_eq!(
            contorno_da_uniao_retangular(&[[2.0, 2.0, 3.0, 3.0], [0.0, 0.0, 1.0, 1.0]]),
            vec![
                vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
                vec![(2.0, 2.0), (3.0, 2.0), (3.0, 3.0), (2.0, 3.0)],
            ]
        );
    }

    #[test]
    fn poligono_horario_vira_anti_horario_e_degenerado_some() {
        let p = Poligono::novo(vec![(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)]).unwrap();
        assert!(area_com_sinal(&p.pts) > 0.0);
        assert!(Poligono::novo(vec![(0.0, 0.0), (1.0, 0.0), (2.0, 0.0)]).is_none());
        assert!(Poligono::novo(vec![(0.0, 0.0), (f64::NAN, 0.0), (2.0, 1.0)]).is_none());
    }

    #[test]
    fn uniao_de_dois_quadrados_lado_a_lado_some_com_a_aresta_comum() {
        let polis = [quadrado(0.0, 0.0, 10.0), quadrado(10.0, 0.0, 10.0)];
        let (ped, ok) = contorno_da_uniao(&polis, &mut { u64::MAX }, 100.0);
        assert!(ok);
        let total: f64 = ped.iter().map(|p| dist(p.a, p.b)).sum();
        // Perímetro do retângulo 20 x 10 = 60 (a aresta comum de 10 sai dos dois).
        assert!((total - 60.0).abs() < 1e-9, "{total}");
    }

    #[test]
    fn uniao_com_sobreposicao_corta_o_que_fica_dentro() {
        let polis = [quadrado(0.0, 0.0, 10.0), quadrado(5.0, 5.0, 10.0)];
        let (ped, _) = contorno_da_uniao(&polis, &mut { u64::MAX }, 100.0);
        let total: f64 = ped.iter().map(|p| dist(p.a, p.b)).sum();
        // Dois quadrados de 10 se sobrepõem em 5x5: perímetro da união = 40 + 40 - 20 = 60.
        assert!((total - 60.0).abs() < 1e-9, "{total}");
    }

    #[test]
    fn aresta_igual_de_mesmo_sentido_sai_uma_vez() {
        let polis = [quadrado(0.0, 0.0, 10.0), quadrado(0.0, 0.0, 10.0)];
        let (ped, _) = contorno_da_uniao(&polis, &mut { u64::MAX }, 100.0);
        let total: f64 = ped.iter().map(|p| dist(p.a, p.b)).sum();
        assert!((total - 40.0).abs() < 1e-9, "{total}");
    }

    #[test]
    fn sem_orcamento_as_arestas_saem_inteiras() {
        let polis = [quadrado(0.0, 0.0, 10.0), quadrado(10.0, 0.0, 10.0)];
        let (ped, ok) = contorno_da_uniao(&polis, &mut 0, 100.0);
        assert!(!ok);
        assert_eq!(ped.len(), 8);
    }

    #[test]
    fn intervalo_do_segmento_no_poligono() {
        let q = quadrado(0.0, 0.0, 10.0);
        let v = intervalos_no_poligono((-5.0, 5.0), (15.0, 5.0), &q);
        assert_eq!(v.len(), 1);
        let (t0, t1) = v[0];
        assert!((t0 - 0.25).abs() < 1e-12 && (t1 - 0.75).abs() < 1e-12);
        assert!(intervalos_no_poligono((-5.0, 20.0), (15.0, 20.0), &q).is_empty());
        // Segmento que só encosta num canto.
        assert!(intervalos_no_poligono((10.0, 10.0), (20.0, 20.0), &q).is_empty());
    }

    /// T3: contorno em L (um braço a leste, y de 0 a 4000, e outro a norte, x de 0 a 4000). Um corte
    /// que atravessa os dois braços sai nos dois: o intervalo do de cima não some.
    #[test]
    fn intervalos_do_corte_em_contorno_nao_convexo() {
        let l = Poligono::novo(vec![
            (0.0, 0.0),
            (10_000.0, 0.0),
            (10_000.0, 4_000.0),
            (4_000.0, 4_000.0),
            (4_000.0, 10_000.0),
            (0.0, 10_000.0),
        ])
        .unwrap();
        // Horizontal em y = 2000: o braço leste inteiro, de x = 0 a 10000.
        let v = intervalos_no_poligono((-500.0, 2000.0), (10_500.0, 2000.0), &l);
        assert_eq!(v.len(), 1, "{v:?}");
        assert!(
            (v[0].0 * 11_000.0 - 500.0).abs() < 1e-6 && (v[0].1 * 11_000.0 - 10_500.0).abs() < 1e-6,
            "{v:?}"
        );
        // Vertical em x = 8000: só o braço leste, de y = 0 a 4000.
        let v = intervalos_no_poligono((8_000.0, -500.0), (8_000.0, 10_500.0), &l);
        assert_eq!(v.len(), 1, "{v:?}");
        assert!(
            (v[0].0 * 11_000.0 - 500.0).abs() < 1e-6 && (v[0].1 * 11_000.0 - 4_500.0).abs() < 1e-6,
            "{v:?}"
        );
        // Vertical em x = 2000: os dois braços, o de baixo (y de 0 a 4000) e o de cima (y de 4000 a 10000)
        // são um só trecho contínuo de y = 0 a 10000, porque a fronteira do L é a mesma reta.
        let v = intervalos_no_poligono((2_000.0, -500.0), (2_000.0, 10_500.0), &l);
        assert_eq!(v.len(), 1, "{v:?}");
        assert!(
            (v[0].0 * 11_000.0 - 500.0).abs() < 1e-6 && (v[0].1 * 11_000.0 - 10_500.0).abs() < 1e-6,
            "{v:?}"
        );
    }

    /// T3: um corte que entra e sai duas vezes (um U) dá dois intervalos separados.
    #[test]
    fn corte_que_entra_e_sai_de_um_u_da_dois_intervalos() {
        let u = Poligono::novo(vec![
            (0.0, 0.0),
            (10_000.0, 0.0),
            (10_000.0, 10_000.0),
            (7_000.0, 10_000.0),
            (7_000.0, 3_000.0),
            (3_000.0, 3_000.0),
            (3_000.0, 10_000.0),
            (0.0, 10_000.0),
        ])
        .unwrap();
        let v = intervalos_no_poligono((-1_000.0, 6_000.0), (11_000.0, 6_000.0), &u);
        assert_eq!(v.len(), 2, "{v:?}");
    }

    #[test]
    fn grade_acha_vizinhos_e_nao_perde_item_grande() {
        let caixas = [
            [0.0, 0.0, 10.0, 10.0],
            [5000.0, 5000.0, 5010.0, 5010.0],
            [-1e9, -1e9, 1e9, 1e9],
        ];
        let g = Grade::nova(&caixas, 1000.0);
        let mut v = Vec::new();
        g.candidatos(&[1.0, 1.0, 2.0, 2.0], 0.0, &mut v);
        assert_eq!(v, vec![0, 2]);
        g.candidatos(&[5005.0, 5005.0, 5006.0, 5006.0], 0.0, &mut v);
        assert_eq!(v, vec![1, 2]);
    }
}

#[cfg(test)]
mod testes_do_contorno_externo {
    use super::*;

    fn peca(a: P, b: P) -> Pedaco {
        Pedaco {
            a,
            b,
            poligono: 0,
            aresta: 0,
            parte: 0,
        }
    }

    /// Um quadrado de `lado` com a borda em sentido anti-horário (a parede à esquerda).
    fn quadrado_ccw(x0: f64, y0: f64, lado: f64) -> Vec<Pedaco> {
        let (x1, y1) = (x0 + lado, y0 + lado);
        vec![
            peca((x0, y0), (x1, y0)),
            peca((x1, y0), (x1, y1)),
            peca((x1, y1), (x0, y1)),
            peca((x0, y1), (x0, y0)),
        ]
    }

    #[test]
    fn um_laco_de_fora_da_a_area_do_quadrado() {
        assert_eq!(
            area_dos_lacos_de_fora(&quadrado_ccw(0.0, 0.0, 10.0)),
            (100.0, 0)
        );
    }

    /// Anel: o quadrado de fora (positivo) com um furo de 4 x 4 (sentido horário, negativo). Só o de
    /// fora conta: 100, e não 100 - 16.
    #[test]
    fn furo_nao_entra_na_area_de_fora() {
        let mut pecas = quadrado_ccw(0.0, 0.0, 10.0);
        // O furo com a parede à esquerda: no sentido horário.
        pecas.extend([
            peca((3.0, 3.0), (3.0, 7.0)),
            peca((3.0, 7.0), (7.0, 7.0)),
            peca((7.0, 7.0), (7.0, 3.0)),
            peca((7.0, 3.0), (3.0, 3.0)),
        ]);
        assert_eq!(area_dos_lacos_de_fora(&pecas), (100.0, 0));
    }

    /// Um laço que não fecha (uma peça sem par) não entra na área e conta como aberto (S5).
    #[test]
    fn laco_aberto_nao_entra() {
        let pecas = vec![peca((0.0, 0.0), (5.0, 0.0)), peca((5.0, 0.0), (5.0, 5.0))];
        assert_eq!(area_dos_lacos_de_fora(&pecas), (0.0, 1));
    }
}

#[cfg(test)]
mod emenda_testes {
    use super::*;

    /// Ponto `k` de um círculo de raio `r` com `n` lados (ângulo k * 360 / n).
    fn ponto_do_circulo(r: f64, k: usize, n: usize) -> P {
        let t = (k as f64) * std::f64::consts::TAU / (n as f64);
        (r * t.cos(), r * t.sin())
    }

    /// Os segmentos com as pontas em ordem (menor primeiro) e ordenados: compara conjuntos.
    fn ordenados(mut v: Vec<(P, P)>) -> Vec<(P, P)> {
        for s in &mut v {
            if (s.0.0, s.0.1) > (s.1.0, s.1.1) {
                *s = (s.1, s.0);
            }
        }
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v
    }

    #[test]
    fn desvio_de_um_micrometro_vira_um_segmento() {
        let juntados = juntar_na_mesma_reta(vec![
            ((0.0, 0.0), (5.0, 0.0)),
            ((5.0, 0.001), (10.0, 0.001)),
        ]);
        assert_eq!(ordenados(juntados), vec![((0.0, 0.0), (10.0, 0.001))]);
    }

    #[test]
    fn vao_de_centesimo_de_mm_nao_junta() {
        let juntados =
            juntar_na_mesma_reta(vec![((0.0, 0.0), (5.0, 0.0)), ((5.01, 0.0), (10.0, 0.0))]);
        assert_eq!(juntados.len(), 2, "{juntados:?}");
    }

    #[test]
    fn lados_vizinhos_do_disco_nao_juntam() {
        // Dois lados de um círculo de 216 lados (raio 400 mm): giram 1,67 grau entre si.
        let (p0, p1, p2) = (
            ponto_do_circulo(400.0, 0, 216),
            ponto_do_circulo(400.0, 1, 216),
            ponto_do_circulo(400.0, 2, 216),
        );
        let juntados = juntar_na_mesma_reta(vec![(p0, p1), (p1, p2)]);
        assert_eq!(juntados.len(), 2, "{juntados:?}");
    }

    #[test]
    fn anel_de_216_lados_fica_com_216() {
        let lados: Vec<(P, P)> = (0..216)
            .map(|k| {
                (
                    ponto_do_circulo(400.0, k, 216),
                    ponto_do_circulo(400.0, (k + 1) % 216, 216),
                )
            })
            .collect();
        assert_eq!(juntar_na_mesma_reta(lados).len(), 216);
    }

    #[test]
    fn ordem_trocada_da_o_mesmo_conjunto() {
        let a = ((0.0, 0.0), (3.0, 0.0));
        let b = ((3.0, 0.0), (6.0, 0.0));
        let c = ((7.0, 0.0), (9.0, 0.0));
        let ida = ordenados(juntar_na_mesma_reta(vec![a, b, c]));
        let volta = ordenados(juntar_na_mesma_reta(vec![c, b, a]));
        assert_eq!(ida, volta);
        assert_eq!(
            ida,
            vec![((0.0, 0.0), (6.0, 0.0)), ((7.0, 0.0), (9.0, 0.0))]
        );
    }

    #[test]
    fn sobreposicao_junta_no_tamanho_do_todo() {
        let juntados =
            juntar_na_mesma_reta(vec![((0.0, 0.0), (6.0, 0.0)), ((4.0, 0.0), (10.0, 0.0))]);
        assert_eq!(juntados, vec![((0.0, 0.0), (10.0, 0.0))]);
    }

    #[test]
    fn sentido_oposto_junta_e_segue_o_primeiro() {
        let a = juntar_na_mesma_reta(vec![((0.0, 0.0), (5.0, 0.0)), ((10.0, 0.0), (5.0, 0.0))]);
        assert_eq!(a, vec![((0.0, 0.0), (10.0, 0.0))]);
        let b = juntar_na_mesma_reta(vec![((5.0, 0.0), (0.0, 0.0)), ((5.0, 0.0), (10.0, 0.0))]);
        assert_eq!(b, vec![((10.0, 0.0), (0.0, 0.0))]);
    }

    #[test]
    fn pedaco_de_menos_de_3_micrometros_some() {
        assert!(juntar_na_mesma_reta(vec![((0.0, 0.0), (0.002, 0.0))]).is_empty());
        assert_eq!(
            juntar_na_mesma_reta(vec![((0.0, 0.0), (0.004, 0.0))]).len(),
            1
        );
    }

    #[test]
    fn cinco_mil_segmentos_em_menos_de_um_segundo() {
        // 5.000 pedaços encostados numa reta viram um; 5.000 com vão de 0,1 mm não juntam.
        let encostados: Vec<(P, P)> = (0..5000_u32)
            .map(|k| ((f64::from(k), 0.0), (f64::from(k + 1), 0.0)))
            .collect();
        let inicio = std::time::Instant::now();
        let juntados = juntar_na_mesma_reta(encostados);
        assert!(inicio.elapsed().as_secs_f64() < 1.0);
        assert_eq!(juntados, vec![((0.0, 0.0), (5000.0, 0.0))]);

        let com_vao: Vec<(P, P)> = (0..5000_u32)
            .map(|k| ((f64::from(k), 0.0), (f64::from(k) + 0.9, 0.0)))
            .collect();
        let inicio = std::time::Instant::now();
        let separados = juntar_na_mesma_reta(com_vao);
        assert!(inicio.elapsed().as_secs_f64() < 1.0);
        assert_eq!(separados.len(), 5000);
    }
}
