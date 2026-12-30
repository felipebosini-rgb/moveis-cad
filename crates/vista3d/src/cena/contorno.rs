//! O contorno da chapa e da parede: a casca, os lados de um conjunto de retângulos ou de polígonos, e os
//! recortes de placas.

use std::collections::HashMap;

use modelo::{Medida, Transformacao};

use crate::matematica::{Caixa3, V3, cruz, dot, subtrair};

use super::malha::{ANGULO_ARESTA_GRAUS, EixoLocal, uv_da_face};

/// Para que lado do trecho fica a frente (a bancada avança por ali). Sem frente, é `MenosY`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LadoDaFrente {
    MenosX,
    MaisX,
    MenosY,
    MaisY,
}

/// O lado da frente de um trecho: a frente (a caixa das frentes) é a parte mais fina do trecho no
/// plano; o lado é o do centro dela em relação ao centro do trecho (com as frentes).
pub(super) fn lado_da_frente(caixa: &Caixa3, frentes: Option<&Caixa3>) -> LadoDaFrente {
    let Some(f) = frentes.filter(|f| !f.e_vazia()) else {
        return LadoDaFrente::MenosY;
    };
    let eixo = if f.max[0] - f.min[0] <= f.max[1] - f.min[1] {
        0
    } else {
        1
    };
    let deslocamento = (f.min[eixo] + f.max[eixo]) - (caixa.min[eixo] + caixa.max[eixo]);
    match (eixo, deslocamento >= 0.0) {
        (0, false) => LadoDaFrente::MenosX,
        (0, true) => LadoDaFrente::MaisX,
        (_, false) => LadoDaFrente::MenosY,
        (_, true) => LadoDaFrente::MaisY,
    }
}

/// O retângulo `r` (`[x0, x1, y0, y1]`) menos as placas `postas`, em retângulos sem sobreposição.
pub(super) fn subtrair_de_placas(r: [f64; 4], postas: &[[f64; 4]]) -> Vec<[f64; 4]> {
    let mut restos = vec![r];
    for p in postas {
        restos = restos
            .iter()
            .flat_map(|q| subtrair_retangulo(*q, *p))
            .collect();
    }
    restos
}

/// `r` menos `p` (retângulos alinhados aos eixos), em até quatro retângulos disjuntos.
fn subtrair_retangulo(r: [f64; 4], p: [f64; 4]) -> Vec<[f64; 4]> {
    let (ix0, ix1) = (r[0].max(p[0]), r[1].min(p[1]));
    let (iy0, iy1) = (r[2].max(p[2]), r[3].min(p[3]));
    if ix0 >= ix1 || iy0 >= iy1 {
        return vec![r];
    }
    let mut sobra = Vec::new();
    if r[0] < ix0 {
        sobra.push([r[0], ix0, r[2], r[3]]);
    }
    if ix1 < r[1] {
        sobra.push([ix1, r[1], r[2], r[3]]);
    }
    if r[2] < iy0 {
        sobra.push([ix0, ix1, r[2], iy0]);
    }
    if iy1 < r[3] {
        sobra.push([ix0, ix1, iy1, r[3]]);
    }
    sobra
}

/// O índice do vértice de posição local `local` (no sistema da chapa) em `posicoes`, criando-o
/// com `t` se ainda não existe. Vértices de mesma posição local são o mesmo vértice.
pub(super) fn vertice(
    indice: &mut HashMap<[u64; 3], u32>,
    posicoes: &mut Vec<V3>,
    t: &Transformacao,
    local: V3,
) -> u32 {
    // `+ 0.0` troca -0.0 por 0.0, para que a chave seja a mesma.
    let chave = local.map(|v| (v + 0.0).to_bits());
    if let Some(i) = indice.get(&chave) {
        return *i;
    }
    posicoes.push(t.aplicar(local));
    let i = (posicoes.len() - 1) as u32;
    indice.insert(chave, i);
    i
}

/// Os trechos de matéria (`[z0, z1]`, em µm, ordenados e disjuntos) de uma faixa de x `[a, b]` da
/// parede de altura `e`: o que não é vão nessa faixa.
pub(super) fn trechos_de_materia(vaos: &[[i64; 4]], a: i64, b: i64, e: i64) -> Vec<[i64; 2]> {
    let mut vazios: Vec<[i64; 2]> = vaos
        .iter()
        .filter(|v| v[0] <= a && b <= v[1])
        .map(|v| [v[2], v[3]])
        .collect();
    vazios.sort_unstable();
    let mut trechos = Vec::new();
    let mut cursor = 0;
    for [z0, z1] in vazios {
        if z0 > cursor {
            trechos.push([cursor, z0]);
        }
        cursor = cursor.max(z1);
    }
    if cursor < e {
        trechos.push([cursor, e]);
    }
    trechos
}

/// Os z de uma borda de trecho `[s0, s1]` numa linha de x: as duas pontas e os z da linha (`zs_da_linha`,
/// em µm, ordenados e sem repetir) que caem dentro do trecho. Ver `Casca::faixa_entre_colunas`.
pub(super) fn z_da_borda(zs_da_linha: &[i64], s0: i64, s1: i64) -> Vec<i64> {
    let mut zs = vec![s0];
    zs.extend(zs_da_linha.iter().copied().filter(|&z| s0 < z && z < s1));
    zs.push(s1);
    zs
}

/// `a` menos `b` (intervalos ordenados e disjuntos): os trechos de `a` que `b` não cobre.
pub(super) fn subtrair_intervalos(a: &[[i64; 2]], b: &[[i64; 2]]) -> Vec<[i64; 2]> {
    let mut sobra = Vec::new();
    for &[a0, a1] in a {
        let mut cursor = a0;
        for &[b0, b1] in b {
            if b1 <= cursor || b0 >= a1 {
                continue;
            }
            if b0 > cursor {
                sobra.push([cursor, b0]);
            }
            cursor = cursor.max(b1);
            if cursor >= a1 {
                break;
            }
        }
        if cursor < a1 {
            sobra.push([cursor, a1]);
        }
    }
    sobra
}

/// Os vértices, os triângulos e os UVs de uma parte da casca (ver [`Casca::em_partes`]).
type PartesDaCasca = (Vec<V3>, Vec<[u32; 3]>, Vec<[[f32; 2]; 3]>);

/// O construtor da casca de uma parede com vãos: os vértices (sem repetir posição) e os triângulos, com
/// o UV da parede inteira.
pub(super) struct Casca<'a> {
    t: &'a Transformacao,
    dims: [f64; 3],
    veio: EixoLocal,
    indice: HashMap<[u64; 3], u32>,
    posicoes: Vec<V3>,
    triangulos: Vec<[u32; 3]>,
    uvs: Vec<[[f32; 2]; 3]>,
}

impl<'a> Casca<'a> {
    pub(super) fn novo(t: &'a Transformacao, dims: [f64; 3], veio: EixoLocal) -> Self {
        Casca {
            t,
            dims,
            veio,
            indice: HashMap::new(),
            posicoes: Vec::new(),
            triangulos: Vec::new(),
            uvs: Vec::new(),
        }
    }

    pub(super) fn vertice(&mut self, local: V3) -> u32 {
        vertice(&mut self.indice, &mut self.posicoes, self.t, local)
    }

    /// Um quad de cantos `q` (em volta da face), com dois triângulos virados para `fora` (a normal da
    /// face no sistema local). `eixo` é o da normal (0 = x, 1 = y, 2 = z), para o UV.
    pub(super) fn quad(&mut self, q: [V3; 4], fora: V3, eixo: usize) {
        self.triangulo([q[0], q[1], q[2]], fora, eixo);
        self.triangulo([q[0], q[2], q[3]], fora, eixo);
    }

    /// Um triângulo de cantos `locais`, virado para `fora` (a normal da face no sistema local).
    pub(super) fn triangulo(&mut self, locais: [V3; 3], fora: V3, eixo: usize) {
        let normal = cruz(
            subtrair(locais[1], locais[0]),
            subtrair(locais[2], locais[0]),
        );
        let locais = if dot(normal, fora) >= 0.0 {
            locais
        } else {
            [locais[0], locais[2], locais[1]]
        };
        let indices = locais.map(|p| self.vertice(p));
        self.triangulos.push(indices);
        self.uvs
            .push(locais.map(|p| uv_da_face(p, eixo, self.dims, self.veio)));
    }

    /// Uma face larga de uma faixa, em zigue-zague entre a coluna da linha de x da esquerda (`esq`) e a
    /// da direita (`dir`), no plano `y` fixo. Cada coluna lista os vértices em z crescente, com os dois
    /// cantos do trecho nas pontas. Os triângulos só usam esses vértices, então a aresta de uma faixa e a
    /// da vizinha têm os mesmos vértices (sem vértice T, S1). `fora` é a normal da face.
    pub(super) fn faixa_entre_colunas(&mut self, esq: &[V3], dir: &[V3], fora: V3, eixo: usize) {
        let (mut i, mut j) = (0, 0);
        while i + 1 < esq.len() || j + 1 < dir.len() {
            let avanca_esq = if i + 1 == esq.len() {
                false
            } else if j + 1 == dir.len() {
                true
            } else {
                esq[i + 1][2] <= dir[j + 1][2]
            };
            if avanca_esq {
                self.triangulo([esq[i], esq[i + 1], dir[j]], fora, eixo);
                i += 1;
            } else {
                self.triangulo([esq[i], dir[j + 1], dir[j]], fora, eixo);
                j += 1;
            }
        }
    }

    pub(super) fn em_partes(self) -> PartesDaCasca {
        (self.posicoes, self.triangulos, self.uvs)
    }
}

/// Junta os lados (`(linha, a, b)`, em µm) que estão na mesma linha e se tocam (`b` de um é `a` do
/// outro), para que um lado inteiro seja uma aresta só.
pub(super) fn juntar_lados(mut lados: Vec<(i64, i64, i64)>) -> Vec<(i64, i64, i64)> {
    lados.sort_unstable();
    let mut juntados: Vec<(i64, i64, i64)> = Vec::new();
    for (linha, a, b) in lados {
        match juntados.last_mut() {
            Some(ultimo) if ultimo.0 == linha && ultimo.2 == a => ultimo.2 = b,
            _ => juntados.push((linha, a, b)),
        }
    }
    juntados
}

/// Micrômetros inteiros de uma medida em mm. As posições das partes e da chapa são comparadas
/// nesta unidade inteira, nunca em `f64`.
pub(super) fn um_de_mm(v: f64) -> i64 {
    (v * f64::from(modelo::UM_POR_MM)).round() as i64
}

/// Volta de micrômetros para mm (a mesma conta de `Medida::mm`).
pub(super) fn mm_de_um(v: i64) -> f64 {
    v as f64 / f64::from(modelo::UM_POR_MM)
}

/// As partes em micrômetros inteiros.
pub(super) fn partes_em_um(partes: &[[f64; 4]]) -> Vec<[i64; 4]> {
    partes.iter().map(|p| p.map(um_de_mm)).collect()
}

/// Um lado inteiro do contorno do conjunto de partes: um segmento reto, em µm no plano da chapa,
/// com a matéria de um só lado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LadoDoContorno {
    /// As pontas: `a` antes de `b` no eixo do lado (x ou y crescente).
    pub(super) a: [i64; 2],
    pub(super) b: [i64; 2],
    /// A normal para fora da matéria, no plano: `[±1, 0]` ou `[0, ±1]`.
    pub(super) fora: [i64; 2],
    /// A borda da chapa em que o lado está (y = 0, y = l, x = 0 ou x = c), se está.
    pub(super) borda: Option<modelo::usinagem::Borda>,
}

/// O índice de `x` em `v` (ordenado e sem repetição; `x` está sempre lá).
fn posicao(v: &[i64], x: i64) -> usize {
    v.binary_search(&x).unwrap_or(0)
}

/// Os trechos `[i0, i1)` de `0..n` em que `de` dá `Some(v)`, com o mesmo `v` seguido: cada sequência
/// é um lado só (dois trechos seguidos com a matéria do mesmo lado, na mesma linha, são um lado).
fn sequencias(n: usize, de: impl Fn(usize) -> Option<bool>) -> Vec<(usize, usize, bool)> {
    let mut r: Vec<(usize, usize, bool)> = Vec::new();
    for i in 0..n {
        let Some(v) = de(i) else {
            continue;
        };
        match r.last_mut() {
            Some(ultimo) if ultimo.1 == i && ultimo.2 == v => ultimo.1 = i + 1,
            _ => r.push((i, i + 1, v)),
        }
    }
    r
}

/// Os lados inteiros do contorno do conjunto de `partes` (em µm; a chapa é `c × l`). A grade tem
/// as bordas da chapa e de cada parte: célula (i, j) = `[xs[i], xs[i+1]] × [ys[j], ys[j+1]]`. Um
/// trecho de grade é contorno se uma das células a seu lado está coberta e a outra não; trechos
/// seguidos da mesma linha, com a matéria do mesmo lado, viram um lado só. A junção entre duas
/// partes não é lado.
pub(super) fn lados_de_partes(partes: &[[i64; 4]], c: i64, l: i64) -> Vec<LadoDoContorno> {
    let mut xs = vec![0, c];
    let mut ys = vec![0, l];
    for [x0, x1, y0, y1] in partes.iter().copied() {
        xs.extend([x0, x1]);
        ys.extend([y0, y1]);
    }
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    if xs.len() < 2 || ys.len() < 2 {
        return Vec::new();
    }
    let (nx, ny) = (xs.len() - 1, ys.len() - 1);
    let mut coberta = vec![vec![false; ny]; nx];
    for [x0, x1, y0, y1] in partes.iter().copied() {
        let (i0, i1) = (posicao(&xs, x0), posicao(&xs, x1));
        let (j0, j1) = (posicao(&ys, y0), posicao(&ys, y1));
        for coluna in &mut coberta[i0..i1] {
            for celula in &mut coluna[j0..j1] {
                *celula = true;
            }
        }
    }
    // Célula fora da grade ou não coberta = false.
    let celula = |i: usize, j: usize| {
        coberta
            .get(i)
            .and_then(|col| col.get(j))
            .copied()
            .unwrap_or(false)
    };
    // Trecho horizontal i da linha j (y = ys[j], de xs[i] a xs[i+1]); vertical i da coluna j.
    let horizontal = |i: usize, j: usize| (j > 0 && celula(i, j - 1)) != celula(i, j);
    let vertical = |i: usize, j: usize| (i > 0 && celula(i - 1, j)) != celula(i, j);

    let mut lados = Vec::new();
    for (j, &y) in ys.iter().enumerate() {
        // `de_cima`: a matéria está acima da linha (a normal aponta para baixo).
        for (i0, i1, de_cima) in sequencias(nx, |i| horizontal(i, j).then(|| celula(i, j))) {
            let borda = if y == 0 {
                Some(modelo::usinagem::Borda::C1)
            } else if y == l {
                Some(modelo::usinagem::Borda::C2)
            } else {
                None
            };
            lados.push(LadoDoContorno {
                a: [xs[i0], y],
                b: [xs[i1], y],
                fora: [0, if de_cima { -1 } else { 1 }],
                borda,
            });
        }
    }
    for (i, &x) in xs.iter().enumerate() {
        // `da_direita`: a matéria está à direita da coluna (a normal aponta para a esquerda).
        for (j0, j1, da_direita) in sequencias(ny, |j| vertical(i, j).then(|| celula(i, j))) {
            let borda = if x == 0 {
                Some(modelo::usinagem::Borda::L1)
            } else if x == c {
                Some(modelo::usinagem::Borda::L2)
            } else {
                None
            };
            lados.push(LadoDoContorno {
                a: [x, ys[j0]],
                b: [x, ys[j1]],
                fora: [if da_direita { -1 } else { 1 }, 0],
                borda,
            });
        }
    }
    lados
}

/// Distância (em µm) em que se testa se um trecho de contorno tem outra parte do outro lado: o
/// ponto de teste fica esse tanto para fora do trecho.
pub(super) const DISTANCIA_DE_TESTE_UM: f64 = 0.01;

/// Um trecho do contorno de uma malha de [`MalhaMundo::caixa_de_poligonos_veio`]: `a`-`b` em µm
/// no plano da chapa, os dois triângulos da face lateral e a borda da chapa em que ele está (se
/// está).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LadoPoligonal {
    pub(super) a: [i64; 2],
    pub(super) b: [i64; 2],
    pub(super) triangulos: [usize; 2],
    pub(super) borda: Option<modelo::usinagem::Borda>,
}

/// O ponto `p` (µm) em `z`, no sistema local da chapa.
pub(super) fn sobre_plano(p: [i64; 2], z: f64) -> V3 {
    [mm_de_um(p[0]), mm_de_um(p[1]), z]
}

/// Produto vetorial de `b - a` por `c - a` em µm² (sem estouro).
fn cruz_um(a: [i64; 2], b: [i64; 2], c: [i64; 2]) -> i128 {
    let (ax, ay) = (i128::from(a[0]), i128::from(a[1]));
    (i128::from(b[0]) - ax) * (i128::from(c[1]) - ay)
        - (i128::from(b[1]) - ay) * (i128::from(c[0]) - ax)
}

/// Se `v` está no trecho fechado de `a` a `b` (em µm, exato). A junção de partes usa esta; a folga
/// de 2 µm é só da montagem ([`sobre_o_trecho_com_folga`]).
pub(super) fn sobre_o_trecho(v: [i64; 2], a: [i64; 2], b: [i64; 2]) -> bool {
    if cruz_um(a, b, v) != 0 {
        return false;
    }
    let (dx, dy) = (
        i128::from(b[0]) - i128::from(a[0]),
        i128::from(b[1]) - i128::from(a[1]),
    );
    let t = (i128::from(v[0]) - i128::from(a[0])) * dx + (i128::from(v[1]) - i128::from(a[1])) * dy;
    0 <= t && t <= dx * dx + dy * dy
}

/// Como [`sobre_o_trecho`], com folga de 2 µm: a ponta de um lado na junção de duas partes é uma
/// interseção arredondada ao µm e quase nunca cai exatamente sobre a aresta do recorte (revisão do
/// PR 74). Distância à reta até 2 µm e projeção dentro do trecho com a mesma folga.
pub(super) fn sobre_o_trecho_com_folga(v: [i64; 2], a: [i64; 2], b: [i64; 2]) -> bool {
    const FOLGA_UM: i128 = 2;
    let (dx, dy) = (
        i128::from(b[0]) - i128::from(a[0]),
        i128::from(b[1]) - i128::from(a[1]),
    );
    let quadrado = dx * dx + dy * dy;
    if quadrado == 0 {
        return false;
    }
    let cruz = cruz_um(a, b, v);
    if cruz * cruz > FOLGA_UM * FOLGA_UM * quadrado {
        return false;
    }
    let t = (i128::from(v[0]) - i128::from(a[0])) * dx + (i128::from(v[1]) - i128::from(a[1])) * dy;
    // t / |ab| é a projeção em µm: aceita até FOLGA_UM antes de `a` e depois de `b`.
    let raiz = (quadrado as f64).sqrt();
    let folga = FOLGA_UM as f64 * raiz;
    (t as f64) >= -folga && (t as f64) <= quadrado as f64 + folga
}

/// As partes do polígono `i` com os vértices das outras partes que caem **sobre** as suas arestas
/// (exatamente, por [`sobre_o_trecho`]), inseridos na ordem da aresta: a junção fica com os mesmos
/// vértices dos dois lados. Entra o próprio ponto da vizinha, não a projeção. Sem folga: as
/// junções de `partes_da_regiao` são horizontais e exatas em y, e uma folga deixava entrar ponto
/// 1 µm fora da ponta, o que abria a malha.
pub(super) fn com_vertices_das_outras(i: usize, poligonos: &[Vec<[i64; 2]>]) -> Vec<[i64; 2]> {
    let p = &poligonos[i];
    let n = p.len();
    let mut saida = Vec::new();
    for k in 0..n {
        let (a, b) = (p[k], p[(k + 1) % n]);
        saida.push(a);
        let mut sobre: Vec<[i64; 2]> = poligonos
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .flat_map(|(_, q)| q.iter().copied())
            .filter(|v| *v != a && *v != b && sobre_o_trecho(*v, a, b))
            .collect();
        // Na ordem de a para b (produto escalar com `b - a`).
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        sobre.sort_by_key(|v| {
            i128::from(v[0] - a[0]) * i128::from(dx) + i128::from(v[1] - a[1]) * i128::from(dy)
        });
        sobre.dedup();
        saida.extend(sobre);
    }
    saida
}

/// Se `p` (µm) está dentro, estritamente, do polígono convexo anti-horário `q`.
pub(super) fn dentro_do_poligono(p: [f64; 2], q: &[[i64; 2]]) -> bool {
    let n = q.len();
    (0..n).all(|k| {
        let (a, b) = (q[k], q[(k + 1) % n]);
        let (ax, ay) = (a[0] as f64, a[1] as f64);
        let (bx, by) = (b[0] as f64, b[1] as f64);
        (bx - ax) * (p[1] - ay) - (by - ay) * (p[0] - ax) > 0.0
    })
}

/// A borda da chapa em que fica o trecho `a`-`b` (µm), se fica: y = 0 (C1), y = l (C2), x = 0
/// (L1) ou x = c (L2).
pub(super) fn borda_do_trecho(
    a: [i64; 2],
    b: [i64; 2],
    c: i64,
    l: i64,
) -> Option<modelo::usinagem::Borda> {
    use modelo::usinagem::Borda;
    if a[1] == b[1] {
        if a[1] == 0 {
            return Some(Borda::C1);
        }
        if a[1] == l {
            return Some(Borda::C2);
        }
    }
    if a[0] == b[0] {
        if a[0] == 0 {
            return Some(Borda::L1);
        }
        if a[0] == c {
            return Some(Borda::L2);
        }
    }
    None
}

/// Giro mínimo, em graus, para um vértice do contorno ser quina (ganhar linha vertical). Abaixo
/// disso o vértice é só um ponto de uma curva: cada vértice de um disco de 216 lados gira 1,67 grau.
const GIRO_MINIMO_DA_QUINA_GRAUS: f64 = 10.0;

/// O giro, em radianos (de 0 a π), do contorno no vértice `p` entre os vizinhos `a` e `b`: o ângulo
/// entre a direção de chegada e a de saída, por `atan2(|cruz|, escalar)`. Não depende da ordem de
/// `a` e `b`.
fn giro_no_vertice(a: [i64; 2], p: [i64; 2], b: [i64; 2]) -> f64 {
    let (ux, uy) = (
        i128::from(p[0]) - i128::from(a[0]),
        i128::from(p[1]) - i128::from(a[1]),
    );
    let (vx, vy) = (
        i128::from(b[0]) - i128::from(p[0]),
        i128::from(b[1]) - i128::from(p[1]),
    );
    let cruz = ux * vy - uy * vx;
    let escalar = ux * vx + uy * vy;
    (cruz.unsigned_abs() as f64).atan2(escalar as f64)
}

/// Se o vértice `p`, entre os vizinhos `v`, é quina. Um vértice com mais de dois vizinhos ou uma
/// ponta sempre é. No contorno livre (`contorno_livre`), é quina o giro de 10 graus ou mais. Nas
/// outras chapas, é quina todo vértice que não está numa reta, como antes da etapa T: um canto
/// diagonal de 9,5 graus ganha a vertical.
fn e_quina(p: [i64; 2], v: &[[i64; 2]], contorno_livre: bool) -> bool {
    if v.len() != 2 {
        return true;
    }
    if contorno_livre {
        giro_no_vertice(v[0], p, v[1]) >= GIRO_MINIMO_DA_QUINA_GRAUS.to_radians()
    } else {
        cruz_um(p, v[0], v[1]) != 0
    }
}

/// As pontas de cada trecho do contorno onde o contorno vira (ver [`e_quina`]). `contorno_livre`
/// é `Chapa::tem_contorno_livre`. Ordenados.
pub(super) fn quinas_do_contorno(
    contorno: &[([i64; 2], [i64; 2], [f64; 2])],
    contorno_livre: bool,
) -> Vec<[i64; 2]> {
    let mut vizinhos: HashMap<[i64; 2], Vec<[i64; 2]>> = HashMap::new();
    for (a, b, _) in contorno {
        vizinhos.entry(*a).or_default().push(*b);
        vizinhos.entry(*b).or_default().push(*a);
    }
    let mut quinas: Vec<[i64; 2]> = vizinhos
        .into_iter()
        .filter(|(p, v)| e_quina(*p, v, contorno_livre))
        .map(|(p, _)| p)
        .collect();
    quinas.sort_unstable();
    quinas
}

/// As partes retangulares como polígonos de quatro cantos, anti-horários (para comparar com
/// [`modelo::Chapa::partes_poligonais`]).
pub(super) fn retangulos_como_poligonos(partes: &[[Medida; 4]]) -> Vec<Vec<modelo::Ponto2>> {
    partes
        .iter()
        .map(|&[x0, x1, y0, y1]| {
            vec![
                modelo::Ponto2::novo(x0, y0),
                modelo::Ponto2::novo(x1, y0),
                modelo::Ponto2::novo(x1, y1),
                modelo::Ponto2::novo(x0, y1),
            ]
        })
        .collect()
}

pub(super) fn arestas_de(triangulos: &[[u32; 3]], normais: &[V3]) -> Vec<[u32; 2]> {
    let limite = ANGULO_ARESTA_GRAUS.to_radians().cos();
    // aresta -> (quantas faces, normal da primeira, é quina?)
    let mut mapa: HashMap<(u32, u32), (u32, V3, bool)> = HashMap::new();
    for (t, n) in triangulos.iter().zip(normais) {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let chave = (a.min(b), a.max(b));
            let e = mapa.entry(chave).or_insert((0, *n, false));
            if e.0 > 0 && dot(e.1, *n).abs() < limite {
                e.2 = true;
            }
            e.0 += 1;
        }
    }
    let mut r: Vec<[u32; 2]> = mapa
        .into_iter()
        .filter(|(_, (n, _, quina))| *n != 2 || *quina)
        .map(|((a, b), _)| [a, b])
        .collect();
    r.sort_unstable();
    r
}
