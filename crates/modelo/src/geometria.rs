//! Posição e rotação no espaço, em milímetros decimais (`f64`), com o eixo Z para cima.

use serde::{Deserialize, Serialize};

/// Tolerância da conferência de rotação ([`Transformacao::e_rotacao`]): cada termo de
/// `R·Rᵀ` pode diferir da identidade, e o determinante de 1, em até 10⁻⁶. Folga para o
/// arredondamento de senos e cossenos e de matrizes compostas, e para matrizes escritas com
/// 6 casas decimais; pequena demais para esconder escala ou cisalhamento perceptível (10⁻⁶ em
/// 3 m é 3 µm).
pub const TOLERANCIA_ROTACAO: f64 = 1e-6;

/// Ponto na planta (vista de cima), em milímetros.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PontoPlanta {
    pub x: f64,
    pub y: f64,
}

impl PontoPlanta {
    pub const fn novo(x: f64, y: f64) -> Self {
        PontoPlanta { x, y }
    }

    /// Se as duas coordenadas são números finitos.
    pub fn e_finito(&self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

/// Tolerância das conferências de polígono, em milímetros (1 µm, a resolução de
/// [`Medida`](crate::Medida)). Dois pontos a menos que isso um do outro são o mesmo ponto
/// (aresta de comprimento zero), e um ponto a menos que isso de uma aresta está sobre ela
/// (aresta que toca ou cruza outra). Pequena demais para esconder um defeito de desenho,
/// grande o bastante para o arredondamento de coordenadas em `f64` de plantas de dezenas de
/// metros.
pub const TOLERANCIA_POLIGONO: f64 = 1e-3;

/// Maior coordenada (em valor absoluto, em x e em y) aceita num contorno, em milímetros:
/// 10⁹ mm, ou 1.000 km. Cobre com folga qualquer coordenada de obra (inclusive UTM em mm,
/// da ordem de 10⁹ no pior caso), e impede que os quadrados e produtos das conferências
/// estourem (`f64` aguenta até ~10³⁰⁸) e produzam NaN ou infinito.
pub const COORDENADA_MAXIMA: f64 = 1e9;

/// Maior número de pontos de um contorno. A conferência de polígono simples é quadrática no
/// número de pontos (cada aresta contra todas as outras) e roda em toda transação, então o
/// contorno precisa ter um teto. 5.000 pontos cobrem um círculo com folga de sobra.
pub const MAX_PONTOS_CONTORNO: usize = 5000;

/// Por que uma lista de pontos não serve de contorno (polígono fechado simples).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefeitoPoligono {
    /// Menos de 3 pontos.
    PoucosPontos { quantidade: usize },
    /// Mais pontos que [`MAX_PONTOS_CONTORNO`].
    PontosDemais { quantidade: usize },
    /// O ponto de índice `ponto` tem coordenada não finita (NaN ou infinito).
    PontoNaoFinito { ponto: usize },
    /// O ponto de índice `ponto` tem coordenada com valor absoluto acima de
    /// [`COORDENADA_MAXIMA`].
    CoordenadaGrande { ponto: usize },
    /// A aresta que sai do ponto `aresta` (a última volta ao primeiro) tem comprimento zero.
    ArestaZero { aresta: usize },
    /// As arestas `a` e `b` (índices do ponto de partida de cada uma, `a < b`) se cruzam, se
    /// tocam ou, sendo vizinhas, se sobrepõem em linha reta.
    ArestasSeTocam { a: usize, b: usize },
    /// Contorno sem área (todos os pontos alinhados).
    SemArea,
}

pub(crate) fn ponto_a_segmento(p: PontoPlanta, a: PontoPlanta, b: PontoPlanta) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let comprimento2 = dx * dx + dy * dy;
    let t = if comprimento2 == 0.0 {
        0.0
    } else {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / comprimento2).clamp(0.0, 1.0)
    };
    (p.x - (a.x + t * dx)).hypot(p.y - (a.y + t * dy))
}

/// Se uma distância conta como encontro: até [`TOLERANCIA_POLIGONO`]. Distância NaN também
/// conta (na dúvida, recusa).
fn encontra(distancia: f64) -> bool {
    distancia.is_nan() || distancia <= TOLERANCIA_POLIGONO
}

pub(crate) fn orientacao(a: PontoPlanta, b: PontoPlanta, c: PontoPlanta) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// Distância mínima entre dois segmentos (zero se se cruzam).
fn distancia_entre_segmentos(
    a: PontoPlanta,
    b: PontoPlanta,
    c: PontoPlanta,
    d: PontoPlanta,
) -> f64 {
    let (o1, o2) = (orientacao(a, b, c), orientacao(a, b, d));
    let (o3, o4) = (orientacao(c, d, a), orientacao(c, d, b));
    if o1 * o2 < 0.0 && o3 * o4 < 0.0 {
        return 0.0;
    }
    ponto_a_segmento(a, c, d)
        .min(ponto_a_segmento(b, c, d))
        .min(ponto_a_segmento(c, a, b))
        .min(ponto_a_segmento(d, a, b))
}

/// Área com sinal (fórmula do cadarço): positiva no sentido anti-horário visto de cima.
///
/// Subtrai o primeiro ponto de todos antes de calcular: coordenadas grandes (UTM em mm) fariam
/// cada produto perder dígitos e a soma, que se cancela quase toda, sairia com erro enorme.
pub fn area_com_sinal(pontos: &[PontoPlanta]) -> f64 {
    let n = pontos.len();
    let Some(&o) = pontos.first() else {
        return 0.0;
    };
    let soma: f64 = (0..n)
        .map(|i| {
            let (p, q) = (pontos[i], pontos[(i + 1) % n]);
            let (px, py, qx, qy) = (p.x - o.x, p.y - o.y, q.x - o.x, q.y - o.y);
            px * qy - qx * py
        })
        .sum();
    soma / 2.0
}

/// Área do polígono fechado (o último ponto liga ao primeiro), em mm², sempre positiva,
/// qualquer que seja o sentido. Só faz sentido para polígono simples
/// ([`poligono_simples`]); menos de 3 pontos dá zero.
pub fn area_poligono(pontos: &[PontoPlanta]) -> f64 {
    if pontos.len() < 3 {
        return 0.0;
    }
    area_com_sinal(pontos).abs()
}

/// Seno do ângulo de virada tolerado como colinear em [`poligono_convexo`].
const SENO_COLINEAR: f64 = 1e-9;

/// Polígono convexo: em cada vértice a virada tem o mesmo sentido da área com sinal (colineares
/// valem). Com menos de 3 pontos, `false`. Só vale para contorno simples (ver
/// [`poligono_simples`]).
pub fn poligono_convexo(pontos: &[PontoPlanta]) -> bool {
    let n = pontos.len();
    if n < 3 {
        return false;
    }
    let sentido = if area_com_sinal(pontos) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    (0..n).all(|i| {
        let (a, b, c) = (pontos[(i + n - 1) % n], pontos[i], pontos[(i + 1) % n]);
        let (e1x, e1y) = (b.x - a.x, b.y - a.y);
        let (e2x, e2y) = (c.x - b.x, c.y - b.y);
        let comprimentos = e1x.hypot(e1y) * e2x.hypot(e2y);
        if comprimentos <= 0.0 {
            return true;
        }
        let seno = (e1x * e2y - e1y * e2x) / comprimentos;
        seno * sentido >= -SENO_COLINEAR
    })
}

/// Perímetro do polígono fechado (inclui a aresta do último ponto ao primeiro), em mm.
pub fn perimetro_poligono(pontos: &[PontoPlanta]) -> f64 {
    let n = pontos.len();
    if n < 2 {
        return 0.0;
    }
    (0..n)
        .map(|i| {
            let (p, q) = (pontos[i], pontos[(i + 1) % n]);
            (q.x - p.x).hypot(q.y - p.y)
        })
        .sum()
}

/// Confere que os pontos formam um polígono fechado simples (o último liga ao primeiro, sem
/// repetir o primeiro no fim), em qualquer sentido: de 3 a [`MAX_PONTOS_CONTORNO`] pontos
/// finitos com coordenadas até [`COORDENADA_MAXIMA`], nenhuma aresta de comprimento zero,
/// nenhuma aresta que cruze ou toque outra que não é vizinha, vizinhas só se encontrando no
/// vértice comum (sem dobrar de volta sobre si) e área finita maior que zero. Distâncias
/// menores que [`TOLERANCIA_POLIGONO`] contam como encontro (distância não numérica também).
/// Devolve o primeiro defeito achado.
///
/// O custo é quadrático no número de pontos, por isso o teto; um pré-filtro por caixa
/// envolvente descarta quase todos os pares de arestas sem o cálculo caro. Os cálculos são
/// feitos com coordenadas relativas ao primeiro ponto, para não perder precisão longe da
/// origem.
pub fn poligono_simples(pontos: &[PontoPlanta]) -> Result<(), DefeitoPoligono> {
    let n = pontos.len();
    if n < 3 {
        return Err(DefeitoPoligono::PoucosPontos { quantidade: n });
    }
    if n > MAX_PONTOS_CONTORNO {
        return Err(DefeitoPoligono::PontosDemais { quantidade: n });
    }
    if let Some(ponto) = pontos.iter().position(|p| !p.e_finito()) {
        return Err(DefeitoPoligono::PontoNaoFinito { ponto });
    }
    if let Some(ponto) = pontos
        .iter()
        .position(|p| !(p.x.abs() <= COORDENADA_MAXIMA && p.y.abs() <= COORDENADA_MAXIMA))
    {
        return Err(DefeitoPoligono::CoordenadaGrande { ponto });
    }
    let origem = pontos[0];
    let relativos: Vec<PontoPlanta> = pontos
        .iter()
        .map(|p| PontoPlanta::novo(p.x - origem.x, p.y - origem.y))
        .collect();
    let p = |i: usize| relativos[i % n];
    for i in 0..n {
        let (a, b) = (p(i), p(i + 1));
        if encontra((b.x - a.x).hypot(b.y - a.y)) {
            return Err(DefeitoPoligono::ArestaZero { aresta: i });
        }
    }
    // Caixa envolvente de cada aresta, engordada pela tolerância: arestas cujas caixas não se
    // encontram estão a mais que a tolerância uma da outra.
    let caixas: Vec<[f64; 4]> = (0..n)
        .map(|i| {
            let (a, b) = (p(i), p(i + 1));
            [
                a.x.min(b.x) - TOLERANCIA_POLIGONO,
                a.y.min(b.y) - TOLERANCIA_POLIGONO,
                a.x.max(b.x) + TOLERANCIA_POLIGONO,
                a.y.max(b.y) + TOLERANCIA_POLIGONO,
            ]
        })
        .collect();
    for i in 0..n {
        for j in (i + 1)..n {
            let vizinhas = j == i + 1 || (i == 0 && j == n - 1);
            if !vizinhas {
                let (ci, cj) = (&caixas[i], &caixas[j]);
                if ci[2] < cj[0] || cj[2] < ci[0] || ci[3] < cj[1] || cj[3] < ci[1] {
                    continue;
                }
            }
            let (a, b, c, d) = (p(i), p(i + 1), p(j), p(j + 1));
            let se_tocam = if vizinhas {
                // O vértice comum é `b` (j = i + 1) ou `a` (última com a primeira). A aresta
                // dobra de volta se a outra ponta de uma está sobre a outra.
                if j == i + 1 {
                    encontra(ponto_a_segmento(d, a, b)) || encontra(ponto_a_segmento(a, c, d))
                } else {
                    encontra(ponto_a_segmento(c, a, b)) || encontra(ponto_a_segmento(b, c, d))
                }
            } else {
                encontra(distancia_entre_segmentos(a, b, c, d))
            };
            if se_tocam {
                return Err(DefeitoPoligono::ArestasSeTocam { a: i, b: j });
            }
        }
    }
    let area = area_com_sinal(pontos).abs();
    if !(area.is_finite() && area > 0.0) {
        return Err(DefeitoPoligono::SemArea);
    }
    Ok(())
}

/// Se um ponto `p` está dentro ou sobre a borda do polígono `poligono` (com tolerância
/// [`TOLERANCIA_POLIGONO`]). As coordenadas já devem estar relativas à mesma origem.
fn ponto_dentro_ou_na_borda(p: PontoPlanta, poligono: &[PontoPlanta]) -> bool {
    let n = poligono.len();
    if n < 3 {
        return false;
    }
    let mut dentro = false;
    for i in 0..n {
        let a = poligono[i];
        let b = poligono[(i + 1) % n];
        if ponto_a_segmento(p, a, b) <= TOLERANCIA_POLIGONO {
            return true;
        }
        let cruza_y = (a.y > p.y) != (b.y > p.y);
        if cruza_y {
            let x_inter = a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y);
            if p.x < x_inter {
                dentro = !dentro;
            }
        }
    }
    dentro
}

/// Confere se o polígono simples `interno` está contido dentro (ou sobre a borda) do polígono
/// simples `externo`, com tolerância [`TOLERANCIA_POLIGONO`]. Os cálculos usam coordenadas
/// relativas ao primeiro ponto de `externo` para preservar precisão longe da origem.
pub fn poligono_contido_em(interno: &[PontoPlanta], externo: &[PontoPlanta]) -> bool {
    if interno.len() < 3 || externo.len() < 3 {
        return false;
    }
    if !interno.iter().all(|p| p.e_finito()) || !externo.iter().all(|p| p.e_finito()) {
        return false;
    }
    let origem = externo[0];
    let rel = |p: PontoPlanta| PontoPlanta::novo(p.x - origem.x, p.y - origem.y);
    let ext: Vec<PontoPlanta> = externo.iter().copied().map(rel).collect();
    let int: Vec<PontoPlanta> = interno.iter().copied().map(rel).collect();

    for &v in &int {
        if !ponto_dentro_ou_na_borda(v, &ext) {
            return false;
        }
    }

    let n_int = int.len();
    let n_ext = ext.len();
    for i in 0..n_int {
        let a = int[i];
        let b = int[(i + 1) % n_int];
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let comp2 = dx * dx + dy * dy;
        if !comp2.is_finite() || comp2 <= 0.0 {
            return false;
        }
        // Interseção própria no interior de uma aresta de `externo` significa que a aresta cruza
        // a fronteira e sai do polígono externo.
        for j in 0..n_ext {
            let c = ext[j];
            let d = ext[(j + 1) % n_ext];
            let (o1, o2) = (orientacao(a, b, c), orientacao(a, b, d));
            let (o3, o4) = (orientacao(c, d, a), orientacao(c, d, b));
            if o1 * o2 < 0.0 && o3 * o4 < 0.0 {
                // Só conta como cruzamento real se as pontas não estão dentro da tolerância da
                // outra aresta (evita falso positivo por ruído numérico na borda).
                let na_borda = ponto_a_segmento(a, c, d) <= TOLERANCIA_POLIGONO
                    || ponto_a_segmento(b, c, d) <= TOLERANCIA_POLIGONO
                    || ponto_a_segmento(c, a, b) <= TOLERANCIA_POLIGONO
                    || ponto_a_segmento(d, a, b) <= TOLERANCIA_POLIGONO;
                if !na_borda {
                    return false;
                }
            }
        }
        // Divide a aresta nos vértices de `externo` que a tocam e confere o ponto médio de cada
        // subsegmento: pega arestas que cortam uma concavidade passando por fora sem cruzar aresta.
        let mut divisoes = vec![0.0_f64, 1.0_f64];
        for &w in &ext {
            if ponto_a_segmento(w, a, b) <= TOLERANCIA_POLIGONO {
                let t = (((w.x - a.x) * dx + (w.y - a.y) * dy) / comp2).clamp(0.0, 1.0);
                divisoes.push(t);
            }
        }
        divisoes.sort_by(f64::total_cmp);
        for par in divisoes.windows(2) {
            if par[1] - par[0] > 1e-9 {
                let tm = (par[0] + par[1]) * 0.5;
                let medio = PontoPlanta::novo(a.x + tm * dx, a.y + tm * dy);
                if !ponto_dentro_ou_na_borda(medio, &ext) {
                    return false;
                }
            }
        }
    }
    true
}

/// Informa se dois polígonos simples `a` e `b` se sobrepõem ou se tocam (vértice de um dentro ou
/// na borda do outro, ou arestas que se encontram dentro de [`TOLERANCIA_POLIGONO`]).
pub fn poligonos_se_sobrepoem(a: &[PontoPlanta], b: &[PontoPlanta]) -> bool {
    if a.len() < 3 || b.len() < 3 {
        return false;
    }
    if !a.iter().all(|p| p.e_finito()) || !b.iter().all(|p| p.e_finito()) {
        return false;
    }
    let origem = a[0];
    let rel = |p: PontoPlanta| PontoPlanta::novo(p.x - origem.x, p.y - origem.y);
    let pa: Vec<PontoPlanta> = a.iter().copied().map(rel).collect();
    let pb: Vec<PontoPlanta> = b.iter().copied().map(rel).collect();

    // Arestas que se encontram (dentro da tolerância): só as que se alcançam em x e em y, por uma
    // varredura em x. Dois polígonos alongados e paralelos, sem contato, têm caixas que se cruzam e
    // P_a x P_b pares de arestas; com a varredura, cada aresta só é comparada com as ativas do outro.
    if arestas_se_encontram(&pa, &pb) {
        return true;
    }
    // Sem arestas que se encontrem, um polígono está dentro do outro ou os dois são disjuntos: o
    // primeiro vértice de cada um basta para saber (todos os vértices de um estão do mesmo lado).
    ponto_dentro_ou_na_borda(pa[0], &pb) || ponto_dentro_ou_na_borda(pb[0], &pa)
}

/// Uma aresta de `pa` ou `pb` com a sua caixa (x e y) e a origem do polígono de que vem.
#[derive(Clone, Copy)]
struct ArestaVarrida {
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    p: PontoPlanta,
    q: PontoPlanta,
    de_a: bool,
}

/// Se alguma aresta de `pa` se encontra com alguma de `pb` (dentro de `TOLERANCIA_POLIGONO`), por
/// varredura em x: as arestas vão em ordem de x mínimo, e cada uma só é comparada com as do outro
/// polígono que ainda alcançam o seu x e que se cruzam em y.
fn arestas_se_encontram(pa: &[PontoPlanta], pb: &[PontoPlanta]) -> bool {
    let margem = 2.0 * TOLERANCIA_POLIGONO;
    let mut arestas: Vec<ArestaVarrida> = Vec::with_capacity(pa.len() + pb.len());
    for (poligono, de_a) in [(pa, true), (pb, false)] {
        let n = poligono.len();
        for i in 0..n {
            let (p, q) = (poligono[i], poligono[(i + 1) % n]);
            arestas.push(ArestaVarrida {
                x0: p.x.min(q.x),
                x1: p.x.max(q.x),
                y0: p.y.min(q.y),
                y1: p.y.max(q.y),
                p,
                q,
                de_a,
            });
        }
    }
    arestas.sort_by(|u, v| u.x0.total_cmp(&v.x0));
    let mut ativas_a: Vec<usize> = Vec::new();
    let mut ativas_b: Vec<usize> = Vec::new();
    for i in 0..arestas.len() {
        let e = arestas[i];
        // Uma aresta que já acabou em x (com a margem) não alcança as seguintes: sai das ativas.
        ativas_a.retain(|&j| arestas[j].x1 + margem >= e.x0);
        ativas_b.retain(|&j| arestas[j].x1 + margem >= e.x0);
        let outras = if e.de_a { &ativas_b } else { &ativas_a };
        for &j in outras {
            let f = arestas[j];
            if f.y0 > e.y1 + margem || e.y0 > f.y1 + margem {
                continue;
            }
            let distancia = if e.de_a {
                distancia_entre_segmentos(e.p, e.q, f.p, f.q)
            } else {
                distancia_entre_segmentos(f.p, f.q, e.p, e.q)
            };
            if encontra(distancia) {
                return true;
            }
        }
        if e.de_a {
            ativas_a.push(i);
        } else {
            ativas_b.push(i);
        }
    }
    false
}

/// Translação seguida de rotação, em milímetros, com o eixo Z para cima.
///
/// Representação escolhida: matriz de rotação 3×3 (`rotacao[linha][coluna]`, por linhas) e
/// translação `[x, y, z]`. Aplicar a um ponto `p` dá `rotacao · p + translacao`. A matriz é
/// mais simples de ler no JSON que um quatérnio e guarda exatamente as rotações de 90°, que
/// são as mais comuns em móveis. A matriz precisa ser uma rotação (ortonormal, determinante
/// +1, com a tolerância [`TOLERANCIA_ROTACAO`]): a validação do projeto recusa outra coisa, e
/// [`Transformacao::inversa`] depende disso.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transformacao {
    pub translacao: [f64; 3],
    pub rotacao: [[f64; 3]; 3],
}

impl Default for Transformacao {
    fn default() -> Self {
        Self::identidade()
    }
}

impl Transformacao {
    /// Não move nem gira.
    pub const fn identidade() -> Self {
        Transformacao {
            translacao: [0.0; 3],
            rotacao: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        }
    }

    /// Só translação.
    pub const fn translacao(x: f64, y: f64, z: f64) -> Self {
        let mut t = Self::identidade();
        t.translacao = [x, y, z];
        t
    }

    /// Só rotação em torno do eixo Z (para cima), em graus, no sentido anti-horário visto de
    /// cima. Múltiplos de 90° dão matriz exata (zeros e uns).
    pub fn rotacao_z(graus: f64) -> Self {
        let (seno, cosseno) = seno_cosseno(graus);
        // `0.0 - seno`, e não `-seno`: `-0.0` é o mesmo número, mas sai diferente no arquivo.
        Transformacao {
            translacao: [0.0; 3],
            rotacao: [
                [cosseno, 0.0 - seno, 0.0],
                [seno, cosseno, 0.0],
                [0.0, 0.0, 1.0],
            ],
        }
    }

    /// A mesma transformação com outra translação.
    pub const fn com_translacao(mut self, x: f64, y: f64, z: f64) -> Self {
        self.translacao = [x, y, z];
        self
    }

    /// Composição: o resultado aplica primeiro `interna` e depois `self`.
    ///
    /// Uso típico: `movel.posicao.compor(&chapa.posicao)` leva um ponto da chapa para o
    /// ambiente.
    pub fn compor(&self, interna: &Transformacao) -> Transformacao {
        let mut rotacao = [[0.0; 3]; 3];
        for (i, linha) in rotacao.iter_mut().enumerate() {
            for (j, celula) in linha.iter_mut().enumerate() {
                *celula = (0..3)
                    .map(|k| self.rotacao[i][k] * interna.rotacao[k][j])
                    .sum();
            }
        }
        Transformacao {
            translacao: self.aplicar(interna.translacao),
            rotacao,
        }
    }

    /// Aplica a um ponto: `rotacao · p + translacao`.
    pub fn aplicar(&self, p: [f64; 3]) -> [f64; 3] {
        let v = self.aplicar_vetor(p);
        [
            v[0] + self.translacao[0],
            v[1] + self.translacao[1],
            v[2] + self.translacao[2],
        ]
    }

    /// Aplica só a rotação (para direções).
    pub fn aplicar_vetor(&self, v: [f64; 3]) -> [f64; 3] {
        let r = &self.rotacao;
        [
            r[0][0] * v[0] + r[0][1] * v[1] + r[0][2] * v[2],
            r[1][0] * v[0] + r[1][1] * v[1] + r[1][2] * v[2],
            r[2][0] * v[0] + r[2][1] * v[1] + r[2][2] * v[2],
        ]
    }

    /// A transformação inversa, supondo que a matriz é uma rotação (a inversa é a
    /// transposta).
    pub fn inversa(&self) -> Transformacao {
        let mut rotacao = [[0.0; 3]; 3];
        for (i, linha) in rotacao.iter_mut().enumerate() {
            for (j, celula) in linha.iter_mut().enumerate() {
                *celula = self.rotacao[j][i];
            }
        }
        let t = Transformacao {
            translacao: [0.0; 3],
            rotacao,
        };
        let menos_t = t.aplicar_vetor(self.translacao);
        t.com_translacao(-menos_t[0], -menos_t[1], -menos_t[2])
    }

    /// Se a matriz é uma rotação: finita, ortonormal e com determinante +1, dentro de
    /// [`TOLERANCIA_ROTACAO`]. Espelhamento (determinante −1) e escala não são aceitos.
    pub fn e_rotacao(&self) -> bool {
        let r = &self.rotacao;
        if !r.iter().flatten().all(|v| v.is_finite()) {
            return false;
        }
        for i in 0..3 {
            for j in 0..3 {
                let produto: f64 = (0..3).map(|k| r[i][k] * r[j][k]).sum();
                let esperado = if i == j { 1.0 } else { 0.0 };
                if (produto - esperado).abs() > TOLERANCIA_ROTACAO {
                    return false;
                }
            }
        }
        let det = r[0][0] * (r[1][1] * r[2][2] - r[1][2] * r[2][1])
            - r[0][1] * (r[1][0] * r[2][2] - r[1][2] * r[2][0])
            + r[0][2] * (r[1][0] * r[2][1] - r[1][1] * r[2][0]);
        (det - 1.0).abs() <= TOLERANCIA_ROTACAO
    }

    /// Se todos os números são finitos (condição para gravar em JSON).
    pub fn e_finita(&self) -> bool {
        self.translacao.iter().all(|v| v.is_finite())
            && self.rotacao.iter().flatten().all(|v| v.is_finite())
    }
}

/// Seno e cosseno de um ângulo em graus, exatos nos múltiplos de 90°.
fn seno_cosseno(graus: f64) -> (f64, f64) {
    let normalizado = graus.rem_euclid(360.0);
    if normalizado == 0.0 {
        (0.0, 1.0)
    } else if normalizado == 90.0 {
        (1.0, 0.0)
    } else if normalizado == 180.0 {
        (0.0, -1.0)
    } else if normalizado == 270.0 {
        (-1.0, 0.0)
    } else {
        normalizado.to_radians().sin_cos()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn perto(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
    }

    #[test]
    fn rotacao_de_90_graus_e_exata() {
        let t = Transformacao::rotacao_z(90.0);
        assert_eq!(t.aplicar([1.0, 0.0, 0.0]), [0.0, 1.0, 0.0]);
        let t = Transformacao::rotacao_z(-90.0);
        assert_eq!(t.aplicar([1.0, 0.0, 0.0]), [0.0, -1.0, 0.0]);
    }

    #[test]
    fn composicao_aplica_interna_primeiro() {
        let movel = Transformacao::rotacao_z(90.0).com_translacao(1000.0, 0.0, 0.0);
        let chapa = Transformacao::translacao(10.0, 0.0, 0.0);
        let total = movel.compor(&chapa);
        assert_eq!(
            total.aplicar([0.0; 3]),
            movel.aplicar(chapa.aplicar([0.0; 3]))
        );
        assert_eq!(total.aplicar([0.0; 3]), [1000.0, 10.0, 0.0]);
    }

    #[test]
    fn inversa_desfaz() {
        let t = Transformacao::rotacao_z(33.0).com_translacao(5.0, -7.0, 2.0);
        let p = [12.0, 3.0, -4.0];
        assert!(perto(t.inversa().aplicar(t.aplicar(p)), p));
        assert!(perto(t.compor(&t.inversa()).aplicar(p), p));
    }

    #[test]
    fn conferencia_de_rotacao() {
        assert!(Transformacao::identidade().e_rotacao());
        for g in [0.0, 33.0, 90.0, 181.5, -270.0] {
            assert!(Transformacao::rotacao_z(g).e_rotacao(), "{g}");
        }
        let composta = Transformacao::rotacao_z(33.0).compor(&Transformacao::rotacao_z(71.0));
        assert!(composta.e_rotacao());
        let mut espelho = Transformacao::identidade();
        espelho.rotacao[0][0] = -1.0;
        assert!(!espelho.e_rotacao(), "determinante −1");
        let mut escala = Transformacao::identidade();
        escala.rotacao[2][2] = 2.0;
        assert!(!escala.e_rotacao());
        let mut quase = Transformacao::identidade();
        quase.rotacao[0][1] = 1e-7;
        assert!(quase.e_rotacao(), "dentro da tolerância");
        quase.rotacao[0][1] = 1e-5;
        assert!(!quase.e_rotacao(), "fora da tolerância");
        let mut nan = Transformacao::identidade();
        nan.rotacao[1][1] = f64::NAN;
        assert!(!nan.e_rotacao());
    }

    #[test]
    fn rotacao_em_angulo_reto_nao_grava_zero_negativo() {
        for g in [
            0.0, 90.0, 180.0, 270.0, 360.0, -90.0, -180.0, -270.0, -360.0, 720.0,
        ] {
            let t = Transformacao::rotacao_z(g);
            for v in t.rotacao.iter().flatten() {
                assert!(
                    !(*v == 0.0 && v.is_sign_negative()),
                    "{g} graus: célula -0.0"
                );
            }
        }
        let bits = |t: &Transformacao| -> Vec<u64> {
            t.translacao
                .iter()
                .chain(t.rotacao.iter().flatten())
                .map(|v| v.to_bits())
                .collect()
        };
        let identidade = bits(&Transformacao::identidade());
        for g in [0.0, 360.0, -360.0] {
            assert_eq!(bits(&Transformacao::rotacao_z(g)), identidade, "{g} graus");
        }
    }

    #[test]
    fn identidade_e_padrao() {
        assert_eq!(Transformacao::default(), Transformacao::identidade());
        assert!(Transformacao::identidade().e_finita());
        assert!(!Transformacao::translacao(f64::NAN, 0.0, 0.0).e_finita());
    }

    #[test]
    fn poligono_contido_em_cobre_interior_borda_e_concavidade() {
        let quadrado = vec![
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(1000.0, 0.0),
            PontoPlanta::novo(1000.0, 1000.0),
            PontoPlanta::novo(0.0, 1000.0),
        ];
        let menor = vec![
            PontoPlanta::novo(100.0, 100.0),
            PontoPlanta::novo(900.0, 100.0),
            PontoPlanta::novo(900.0, 900.0),
            PontoPlanta::novo(100.0, 900.0),
        ];
        assert!(poligono_contido_em(&menor, &quadrado));
        assert!(poligono_contido_em(&quadrado, &quadrado));

        let encostado_na_borda = vec![
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(500.0, 0.0),
            PontoPlanta::novo(500.0, 1000.0),
            PontoPlanta::novo(0.0, 1000.0),
        ];
        assert!(poligono_contido_em(&encostado_na_borda, &quadrado));

        let sai_um_mm = vec![
            PontoPlanta::novo(100.0, 100.0),
            PontoPlanta::novo(1001.0, 100.0),
            PontoPlanta::novo(1001.0, 900.0),
            PontoPlanta::novo(100.0, 900.0),
        ];
        assert!(!poligono_contido_em(&sai_um_mm, &quadrado));

        // Cômodo em L: triângulo ligando as duas pontas internas corta o vão vazio por fora.
        let em_l = vec![
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(1000.0, 0.0),
            PontoPlanta::novo(1000.0, 500.0),
            PontoPlanta::novo(500.0, 500.0),
            PontoPlanta::novo(500.0, 1000.0),
            PontoPlanta::novo(0.0, 1000.0),
        ];
        let corta_concavidade = vec![
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(1000.0, 500.0),
            PontoPlanta::novo(500.0, 1000.0),
        ];
        assert!(!poligono_contido_em(&corta_concavidade, &em_l));
    }

    /// A comparação completa de antes da varredura (todos os vértices e todos os pares de arestas): a
    /// referência para conferir que `poligonos_se_sobrepoem` não mudou a resposta.
    fn se_sobrepoem_por_forca_bruta(a: &[PontoPlanta], b: &[PontoPlanta]) -> bool {
        if a.len() < 3 || b.len() < 3 {
            return false;
        }
        let origem = a[0];
        let rel = |p: PontoPlanta| PontoPlanta::novo(p.x - origem.x, p.y - origem.y);
        let pa: Vec<PontoPlanta> = a.iter().copied().map(rel).collect();
        let pb: Vec<PontoPlanta> = b.iter().copied().map(rel).collect();
        if pa.iter().any(|&v| ponto_dentro_ou_na_borda(v, &pb))
            || pb.iter().any(|&v| ponto_dentro_ou_na_borda(v, &pa))
        {
            return true;
        }
        let (na, nb) = (pa.len(), pb.len());
        for i in 0..na {
            for j in 0..nb {
                if encontra(distancia_entre_segmentos(
                    pa[i],
                    pa[(i + 1) % na],
                    pb[j],
                    pb[(j + 1) % nb],
                )) {
                    return true;
                }
            }
        }
        false
    }

    /// Estrelas simples (ângulos crescentes em torno do centro), na grade de 0,25 mm: muitos pares se
    /// tocam, se cruzam ou ficam colineares, que é onde a varredura pode errar.
    #[test]
    fn varredura_responde_como_a_comparacao_completa() {
        let mut semente: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut aleatorio = move || {
            semente = semente
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (semente >> 11) as f64 / (1u64 << 53) as f64
        };
        let estrela = |aleatorio: &mut dyn FnMut() -> f64| {
            let n = 3 + (aleatorio() * 9.0) as usize;
            let (cx, cy) = (aleatorio() * 20.0, aleatorio() * 20.0);
            let mut angulos: Vec<f64> = (0..n)
                .map(|_| aleatorio() * std::f64::consts::TAU)
                .collect();
            angulos.sort_by(f64::total_cmp);
            angulos
                .iter()
                .map(|&t| {
                    let r = 1.0 + aleatorio() * 6.0;
                    let x = ((cx + r * t.cos()) * 4.0).round() / 4.0;
                    let y = ((cy + r * t.sin()) * 4.0).round() / 4.0;
                    PontoPlanta::novo(x, y)
                })
                .collect::<Vec<_>>()
        };
        let mut casos = 0usize;
        let mut sobrepostos = 0usize;
        for _ in 0..4000 {
            let a = estrela(&mut aleatorio);
            let b = estrela(&mut aleatorio);
            let esperado = se_sobrepoem_por_forca_bruta(&a, &b);
            assert_eq!(
                poligonos_se_sobrepoem(&a, &b),
                esperado,
                "resposta diferente: a = {a:?}, b = {b:?}"
            );
            casos += 1;
            sobrepostos += usize::from(esperado);
        }
        assert!(casos == 4000 && sobrepostos > 0 && sobrepostos < casos);
    }
}
