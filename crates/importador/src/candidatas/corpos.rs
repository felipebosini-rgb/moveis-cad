//! Separação de uma malha em corpos soltos.
//!
//! A separação é pela **topologia das arestas**, não pela proximidade dos vértices:
//! painéis encostados têm vértices e arestas coincidentes e mesmo assim são corpos
//! diferentes.
//!
//! 1. Os vértices a menos de `linear_mm` um do outro são soldados (grade espacial e
//!    união-busca, como em `conexo`). Triângulo com valor não finito (ou coordenada
//!    absurda), de área ~0 ou com dois vértices soldados no mesmo não entra em corpo
//!    nenhum.
//! 2. Cada aresta (par de vértices soldados) guarda os triângulos que a usam e o
//!    sentido em que cada um a percorre.
//! 3. Aresta de exatamente 2 triângulos: os dois são do mesmo corpo.
//! 4. Aresta de mais de 2 triângulos (contato entre painéis): pareamento radial. Os
//!    triângulos são ordenados pelo ângulo em torno da aresta; cada um sabe para que
//!    lado da rotação fica o seu material (pelo sentido em que percorre a aresta e
//!    pelo sinal do volume da malha inteira, que diz se as faces estão viradas para
//!    fora ou para dentro). Quem abre uma cunha de material é unido a quem a fecha.
//!    Direções coincidentes (faces encostadas, a menos da tolerância) são empates: o
//!    que fecha uma cunha vem antes do que abre a seguinte, deixando entre os dois
//!    uma folga vazia de espessura zero.
//! 5. Os componentes da união-busca são os corpos.
//!
//! # Na dúvida, fundir
//!
//! Separar errado um painel em pedaços que parecem chapas válidas é pior que fundir
//! dois painéis num corpo que `medir` recusa. Por isso todos os triângulos de uma
//! aresta de contato são unidos quando:
//!
//! - o volume da malha é ~0 (lado do material desconhecido);
//! - na ordem radial os lados do material não se alternam (abre, fecha, abre,
//!   fecha...): sentido inconsistente, triângulo repetido, faces sobrepostas;
//! - algum triângulo é fino demais em relação à aresta para ter direção confiável,
//!   ou todas as direções estão empatadas;
//! - algum triângulo da aresta caiu num corpo cujo volume não tem o sinal do volume
//!   da malha (corpo virado ao contrário, casca de dupla face, corpo aberto). Esta
//!   checagem é feita uma vez, depois do pareamento.

use std::cmp::Ordering;
use std::f64::consts::{FRAC_PI_2, TAU};

use super::grade::Grade;
use super::preparo::lado_da_grade;
use super::vetor::{
    Vetor3, celula, comparar_total, cruz, distancia2, escala, finito, normalizar, ponto, sub,
    vizinhas_proximas,
};
use super::{Tol, Tolerancias, Triangulo};

/// Dobro da área abaixo do qual o triângulo é degenerado (mm²), como em `preparo`.
const AREA2_MINIMA_ABS: f64 = 1e-9;
/// Razão entre o dobro da área e o quadrado da maior aresta abaixo da qual o
/// triângulo é degenerado, como em `preparo`.
const AREA2_MINIMA_REL: f64 = 1e-9;
/// Coordenada (em mm) acima da qual o triângulo é tratado como não finito: 1000 km
/// já não é móvel, e valores maiores estragariam a grade espacial.
const COORDENADA_MAXIMA: f64 = 1e12;
/// Duas direções em torno de uma aresta empatam se o terceiro vértice do triângulo
/// mais baixo fica a menos de tantas tolerâncias lineares do plano do outro.
const EMPATE_EM_TOLERANCIAS: f64 = 4.0;
/// Volume (relativo a área x diagonal) abaixo do qual o sinal não é confiável.
const VOLUME_RELATIVO_MINIMO: f64 = 1e-9;

/// Separa triângulos (já no espaço de destino, em milímetros) em corpos soltos.
///
/// Devolve, por corpo, os índices dos triângulos em ordem crescente; os corpos vêm
/// ordenados pelo menor índice. Triângulos degenerados não aparecem em corpo nenhum.
/// Com tolerâncias inválidas, todos os triângulos não degenerados formam um corpo só.
pub fn separar_corpos(triangulos: &[Triangulo], tolerancias: &Tolerancias) -> Vec<Vec<usize>> {
    let validos: Vec<usize> = (0..triangulos.len())
        .filter(|&i| tem_area(&triangulos[i]))
        .collect();
    let Some(tol) = Tol::nova(tolerancias) else {
        return if validos.is_empty() {
            Vec::new()
        } else {
            vec![validos]
        };
    };

    let (ids, representantes) = soldar(triangulos, &validos, &tol);
    let faces: Vec<Face> = validos
        .iter()
        .enumerate()
        .filter_map(|(k, &indice)| {
            let v = [ids[3 * k], ids[3 * k + 1], ids[3 * k + 2]];
            (v[0] != v[1] && v[1] != v[2] && v[0] != v[2]).then_some(Face { indice, v })
        })
        .collect();
    if faces.is_empty() {
        return Vec::new();
    }

    let mut uniao = Uniao::nova(faces.len());
    let arestas = arestas(&faces, &representantes);
    let medidas = Medidas::novas(triangulos, &faces);
    let lado_material = medidas.sinal_global();

    // Arestas de contato pareadas (as fundidas não precisam de mais nada).
    let mut pareadas: Vec<&[Uso]> = Vec::new();
    for grupo in arestas.chunk_by(|a, b| (a.de, a.para) == (b.de, b.para)) {
        match grupo.len() {
            0 | 1 => {}
            2 => uniao.unir(grupo[0].face, grupo[1].face),
            _ => {
                let pares =
                    lado_material.and_then(|s| parear(grupo, s, &representantes, &faces, &tol));
                match pares {
                    Some(pares) => {
                        for (a, b) in pares {
                            uniao.unir(a, b);
                        }
                        pareadas.push(grupo);
                    }
                    None => fundir(&mut uniao, grupo),
                }
            }
        }
    }

    // Corpo com volume de sinal errado: o lado do material usado no pareamento não
    // valia para ele. Funde todas as arestas de contato que tocam um corpo assim.
    if let Some(s) = lado_material {
        let raizes: Vec<usize> = (0..faces.len()).map(|f| uniao.achar(f)).collect();
        let suspeito = medidas.corpos_suspeitos(&raizes, s);
        for grupo in pareadas {
            if grupo.iter().any(|u| suspeito[raizes[u.face]]) {
                fundir(&mut uniao, grupo);
            }
        }
    }

    agrupar(&faces, &mut uniao)
}

/// Triângulo com posições finitas, dentro de [`COORDENADA_MAXIMA`] e área não nula.
fn tem_area(t: &Triangulo) -> bool {
    if !t
        .posicoes
        .iter()
        .all(|p| finito(*p) && p.iter().all(|x| x.abs() <= COORDENADA_MAXIMA))
    {
        return false;
    }
    let [p0, p1, p2] = t.posicoes;
    let (e1, e2, e3) = (sub(p1, p0), sub(p2, p0), sub(p2, p1));
    let n = cruz(e1, e2);
    let dobro = ponto(n, n).sqrt();
    let maior2 = ponto(e1, e1).max(ponto(e2, e2)).max(ponto(e3, e3));
    dobro.is_finite()
        && maior2.is_finite()
        && dobro > AREA2_MINIMA_ABS
        && dobro > AREA2_MINIMA_REL * maior2
}

/// Triângulo não degenerado: índice na entrada e vértices soldados.
struct Face {
    indice: usize,
    v: [usize; 3],
}

/// União-busca sem recursão; a raiz é sempre o menor índice do conjunto.
struct Uniao(Vec<usize>);

impl Uniao {
    fn nova(n: usize) -> Self {
        Self((0..n).collect())
    }

    fn achar(&mut self, mut x: usize) -> usize {
        let mut raiz = x;
        while self.0[raiz] != raiz {
            raiz = self.0[raiz];
        }
        while self.0[x] != raiz {
            let proximo = self.0[x];
            self.0[x] = raiz;
            x = proximo;
        }
        raiz
    }

    fn unir(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.achar(a), self.achar(b));
        if ra != rb {
            self.0[ra.max(rb)] = ra.min(rb);
        }
    }
}

/// Solda os vértices dos triângulos `validos` a menos de `tol.linear` (fecho
/// transitivo). Devolve o vértice soldado de cada canto (`3 k + i` para o canto `i`
/// do `k`-ésimo válido) e, por vértice soldado, a posição representante: a menor na
/// ordem lexicográfica, que não depende da ordem da entrada.
fn soldar(triangulos: &[Triangulo], validos: &[usize], tol: &Tol) -> (Vec<usize>, Vec<Vetor3>) {
    let cantos: Vec<Vetor3> = validos
        .iter()
        .flat_map(|&i| triangulos[i].posicoes)
        .collect();
    let mut uniao = Uniao::nova(cantos.len());
    let lado = lado_da_grade(tol);
    let limite2 = tol.linear * tol.linear;
    let mut grade = Grade::nova(cantos.len());
    for (i, &p) in cantos.iter().enumerate() {
        let mut identico = false;
        'busca: for c in vizinhas_proximas(p, lado, tol.linear) {
            for j in grade.valores(c) {
                let d2 = distancia2(p, cantos[j]);
                if d2 <= limite2 {
                    uniao.unir(i, j);
                    if d2 == 0.0 {
                        // Cópia exata de um vértice já na grade: ele já cobre a
                        // vizinhança (ver `conexo`); não inserir evita custo quadrático.
                        identico = true;
                        break 'busca;
                    }
                }
            }
        }
        if !identico {
            grade.inserir(celula(p, lado), i);
        }
    }

    let mut id_da_raiz = vec![usize::MAX; cantos.len()];
    let mut representantes: Vec<Vetor3> = Vec::new();
    let mut ids = Vec::with_capacity(cantos.len());
    for (i, &p) in cantos.iter().enumerate() {
        let raiz = uniao.achar(i);
        if id_da_raiz[raiz] == usize::MAX {
            id_da_raiz[raiz] = representantes.len();
            representantes.push(p);
        }
        let id = id_da_raiz[raiz];
        if comparar_total(p, representantes[id]) == Ordering::Less {
            representantes[id] = p;
        }
        ids.push(id);
    }
    (ids, representantes)
}

/// Um triângulo usando uma aresta. A aresta vai de `de` para `para` (o representante
/// de `de` é o menor na ordem lexicográfica).
struct Uso {
    de: usize,
    para: usize,
    /// Vértice do triângulo fora da aresta.
    terceiro: usize,
    face: usize,
    /// O triângulo percorre a aresta de `de` para `para`.
    no_sentido: bool,
}

/// Todos os usos de aresta, ordenados por aresta (e por face dentro da aresta).
fn arestas(faces: &[Face], representantes: &[Vetor3]) -> Vec<Uso> {
    let mut usos = Vec::with_capacity(3 * faces.len());
    for (f, face) in faces.iter().enumerate() {
        for i in 0..3 {
            let (a, b, c) = (face.v[i], face.v[(i + 1) % 3], face.v[(i + 2) % 3]);
            let no_sentido = comparar_total(representantes[a], representantes[b]) == Ordering::Less;
            let (de, para) = if no_sentido { (a, b) } else { (b, a) };
            usos.push(Uso {
                de,
                para,
                terceiro: c,
                face: f,
                no_sentido,
            });
        }
    }
    usos.sort_unstable_by_key(|u| (u.de, u.para, u.face));
    usos
}

fn fundir(uniao: &mut Uniao, grupo: &[Uso]) {
    for u in &grupo[1..] {
        uniao.unir(grupo[0].face, u.face);
    }
}

/// Um triângulo em torno da aresta.
struct Raio {
    face: usize,
    angulo: f64,
    /// Distância do terceiro vértice à reta da aresta.
    altura: f64,
    /// `+1`: o material fica girando no sentido positivo em torno da aresta (o
    /// triângulo abre uma cunha de material); `-1`: no negativo (fecha uma cunha).
    lado: i8,
}

/// Pareamento radial de uma aresta de mais de 2 triângulos. `s` é o sinal do volume
/// da malha (`+1`: normais para fora). Devolve os pares a unir, ou `None` quando a
/// aresta deve ser fundida inteira (ver a documentação do módulo).
fn parear(
    grupo: &[Uso],
    s: i8,
    representantes: &[Vetor3],
    faces: &[Face],
    tol: &Tol,
) -> Option<Vec<(usize, usize)>> {
    let origem = representantes[grupo[0].de];
    let eixo = normalizar(sub(representantes[grupo[0].para], origem))?;
    // Referência perpendicular à aresta: o eixo coordenado menos alinhado com ela.
    let menor = (0..3)
        .min_by(|&i, &j| eixo[i].abs().total_cmp(&eixo[j].abs()))
        .unwrap_or(0);
    let mut base = [0.0; 3];
    base[menor] = 1.0;
    let u = normalizar(sub(base, escala(eixo, ponto(base, eixo))))?;
    let w = cruz(eixo, u);

    let mut raios = Vec::with_capacity(grupo.len());
    for uso in grupo {
        let relativo = sub(representantes[uso.terceiro], origem);
        let perpendicular = sub(relativo, escala(eixo, ponto(relativo, eixo)));
        let altura = ponto(perpendicular, perpendicular).sqrt();
        if !(altura.is_finite() && altura > tol.linear) {
            return None;
        }
        let mut angulo = ponto(perpendicular, w).atan2(ponto(perpendicular, u));
        if angulo < 0.0 {
            angulo += TAU;
        }
        // Normal pelo sentido: girar a direção do triângulo no sentido positivo leva
        // para o lado da normal quando ele percorre a aresta no sentido do eixo. O
        // material fica do lado de -s * normal.
        let lado = if uso.no_sentido { -s } else { s };
        raios.push(Raio {
            face: uso.face,
            angulo,
            altura,
            lado,
        });
    }
    raios.sort_by(|a, b| {
        a.angulo
            .total_cmp(&b.angulo)
            .then(a.lado.cmp(&b.lado))
            .then_with(|| faces[a.face].indice.cmp(&faces[b.face].indice))
    });

    let n = raios.len();
    let limite = EMPATE_EM_TOLERANCIAS * tol.linear;
    let empata = |i: usize| {
        let (a, b) = (&raios[i], &raios[(i + 1) % n]);
        let mut folga = b.angulo - a.angulo;
        if i + 1 == n {
            folga += TAU;
        }
        folga <= tol.angular_rad || folga.min(FRAC_PI_2).sin() * a.altura.min(b.altura) <= limite
    };
    // Começa logo depois de uma folga que não é empate, para nenhum grupo de empate
    // ficar partido na volta de 2π.
    let inicio = (0..n).find(|&i| !empata(i))? + 1;
    let mut ordem: Vec<usize> = (0..n).map(|k| (inicio + k) % n).collect();
    // Dentro de cada grupo de direções empatadas, quem fecha (-1) vem antes de quem
    // abre (+1); a ordenação estável mantém o resto.
    let mut k = 0;
    while k < n {
        let mut fim = k + 1;
        while fim < n && empata(ordem[fim - 1]) {
            fim += 1;
        }
        ordem[k..fim].sort_by_key(|&i| raios[i].lado);
        k = fim;
    }

    // Os lados precisam se alternar: abre, fecha, abre, fecha...
    if (0..n).any(|k| raios[ordem[k]].lado == raios[ordem[(k + 1) % n]].lado) {
        return None;
    }
    Some(
        (0..n)
            .filter(|&k| raios[ordem[k]].lado > 0)
            .map(|k| (raios[ordem[k]].face, raios[ordem[(k + 1) % n]].face))
            .collect(),
    )
}

/// Volume com sinal e área de cada face, para o sinal da malha e dos corpos.
struct Medidas {
    volumes: Vec<f64>,
    areas: Vec<f64>,
    diagonal: f64,
}

impl Medidas {
    fn novas(triangulos: &[Triangulo], faces: &[Face]) -> Self {
        let mut minimo = [f64::INFINITY; 3];
        let mut maximo = [f64::NEG_INFINITY; 3];
        for f in faces {
            for p in triangulos[f.indice].posicoes {
                for e in 0..3 {
                    minimo[e] = minimo[e].min(p[e]);
                    maximo[e] = maximo[e].max(p[e]);
                }
            }
        }
        // Tetraedros com o centro da caixa envolvente: para malha fechada é o mesmo
        // que com a origem, com menos cancelamento numérico.
        let centro = [0, 1, 2].map(|e| (minimo[e] + maximo[e]) / 2.0);
        let (volumes, areas) = faces
            .iter()
            .map(|f| {
                let [a, b, c] = triangulos[f.indice].posicoes.map(|p| sub(p, centro));
                let n = cruz(sub(b, a), sub(c, a));
                (ponto(a, cruz(b, c)) / 6.0, ponto(n, n).sqrt() / 2.0)
            })
            .unzip();
        Self {
            volumes,
            areas,
            diagonal: distancia2(minimo, maximo).sqrt(),
        }
    }

    /// Sinal do volume com tolerância: `None` se for ~0 (ou não finito).
    fn sinal(&self, volume: f64, area: f64) -> Option<i8> {
        let minimo = VOLUME_RELATIVO_MINIMO * area * self.diagonal;
        if !volume.is_finite() || !minimo.is_finite() || volume.abs() <= minimo {
            None
        } else if volume > 0.0 {
            Some(1)
        } else {
            Some(-1)
        }
    }

    fn sinal_global(&self) -> Option<i8> {
        self.sinal(self.volumes.iter().sum(), self.areas.iter().sum())
    }

    /// Por raiz da união-busca: o corpo não tem volume do sinal `s`.
    fn corpos_suspeitos(&self, raizes: &[usize], s: i8) -> Vec<bool> {
        let mut volume = vec![0.0; raizes.len()];
        let mut area = vec![0.0; raizes.len()];
        for (f, &r) in raizes.iter().enumerate() {
            volume[r] += self.volumes[f];
            area[r] += self.areas[f];
        }
        (0..raizes.len())
            .map(|r| self.sinal(volume[r], area[r]) != Some(s))
            .collect()
    }
}

/// Componentes da união-busca como índices da entrada, na ordem da saída.
fn agrupar(faces: &[Face], uniao: &mut Uniao) -> Vec<Vec<usize>> {
    let mut grupo_da_raiz = vec![usize::MAX; faces.len()];
    let mut grupos: Vec<Vec<usize>> = Vec::new();
    for (f, face) in faces.iter().enumerate() {
        let raiz = uniao.achar(f);
        if grupo_da_raiz[raiz] == usize::MAX {
            grupo_da_raiz[raiz] = grupos.len();
            grupos.push(Vec::new());
        }
        grupos[grupo_da_raiz[raiz]].push(face.indice);
    }
    // `faces` segue a ordem da entrada: cada grupo já é crescente e os grupos já
    // aparecem pelo menor índice.
    grupos
}
