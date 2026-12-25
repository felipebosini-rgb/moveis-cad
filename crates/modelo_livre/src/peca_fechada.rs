//! Conferência de peça fechada (etapa 2E, PR 3): diz se um conjunto de faces é uma peça fechada, qual o volume e quais
//! faces estão viradas para dentro. Só a conta, sem tela: o Juntar (PR 4) a usa antes e depois de unir.
//!
//! Metros e m³. A ordem é a do contrato 2E-3: arestas, furos, cantos, superfícies, lado, volume pelo contorno, fora e
//! vazios. O primeiro defeito achado é o devolvido. O volume usa `geom::newell_raw` e não `geom::triangulate`, que errou
//! na medição.
//!
//! A conferência é pelos ids: não vê peça que cruza a si mesma. Fora e vazios se decidem pelos vértices, então
//! superfícies que se cruzam sem nenhum canto dentro uma da outra não são vistas.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use glam::DVec3;
use sketchcraft::deadline;
use sketchcraft::geom;
use sketchcraft::model::{Face, Id, Model, pairs};

/// Fração da soma das áreas das faces abaixo da qual o volume de uma superfície é zero. Peça girada e longe da origem
/// tem erro de arredondamento bem menor que isto.
const FRACAO_DA_AREA_NULA: f64 = 1e-9;
/// Volume (m³) mínimo para a superfície não ser tida como sem volume, mesmo se a área for quase nula.
const VOLUME_NULO_M3: f64 = 1e-15;
/// Distância (m) dos planos das faces abaixo da qual um ponto está sobre a face: essa face fica de fora da conta dele.
const FOLGA_DO_PLANO_M: f64 = 1e-6;
/// Voltas (em módulo) acima das quais o ponto está dentro da superfície. Fração do espaço em volta do ponto que é
/// material: 1 dentro; 1/2 no meio de uma face; 1/4 numa aresta para fora; 3/4 numa aresta reentrante; 7/8 no canto do
/// fundo de um bolso; 0 fora. Os casos de encosto ficam entre os dois limites.
const VOLTAS_DENTRO: f64 = 0.99;
/// Voltas (em módulo) abaixo das quais o ponto está fora da superfície (ou fora da caixa envolvente). Entre os dois
/// limites o ponto encosta na superfície (`Lugar::Encosta`), e NaN também cai aí.
const VOLTAS_FORA: f64 = 0.01;

/// O que impede um conjunto de faces de ser uma peça fechada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefeitoDaPeca {
    /// Lista vazia, ou nenhuma face existe.
    SemFace,
    /// Uma aresta com um uso só.
    Aberta,
    /// Uma aresta com três usos ou mais (peças que só se tocam por uma aresta).
    ArestaComMais,
    /// Em volta de um canto há mais de um anel de faces (ampulheta).
    CantoPartido,
    /// Não dá para virar todas as faces para fora (sentidos que se contradizem), ou um furo no sentido errado.
    SemLado,
    /// O volume de uma superfície é zero: não passa de 1e-9 da soma das áreas das faces (com piso de 1e-15 m³).
    SemVolume,
    /// Duas superfícies de fora, ou um vazio que não está inteiro dentro da de fora e longe dela (encosta, ou cruza
    /// outro vazio).
    MaisDeUmaPeca,
}

/// Peça fechada conferida: o volume e as faces que estão com a frente para dentro.
#[derive(Debug, Clone, PartialEq)]
pub struct PecaFechada {
    /// Volume (m³): o da superfície de fora menos os vazios de dentro. Sempre positivo.
    pub volume_m3: f64,
    /// Faces que estão com a frente para dentro, a virar com `Face::reverse`.
    pub viradas: BTreeSet<Id>,
}

/// Superfícies (listas de faces, por id) e a marca de virada de cada face (true: virada).
type SuperficiesELados = (Vec<Vec<Id>>, BTreeMap<Id, bool>);

/// Um uso de aresta: a face que a percorre, e se o laço vai do menor id para o maior.
#[derive(Clone, Copy)]
struct Uso {
    face: Id,
    avante: bool,
}

/// Uma superfície: faces ligadas por aresta, com o volume (m³, positivo) depois de virar as faces.
struct Superficie {
    faces: Vec<Id>,
    volume_m3: f64,
}

/// Confere se `faces` forma uma peça fechada. Faces que não existem no modelo são ignoradas; uma face que usa vértice
/// que não existe é tratada como ausente, e a peça fica aberta.
///
/// Limite: superfícies que se cruzam sem nenhum canto dentro uma da outra não são vistas.
pub fn conferir(m: &Model, faces: &BTreeSet<Id>) -> Result<PecaFechada, DefeitoDaPeca> {
    let existentes: BTreeMap<Id, &Face> = faces
        .iter()
        .filter_map(|f| m.faces.get(f).map(|face| (*f, face)))
        .collect();
    if existentes
        .values()
        .any(|face| face.loops().flatten().any(|v| !m.vertices.contains_key(v)))
    {
        return Err(DefeitoDaPeca::Aberta);
    }
    if existentes.is_empty() {
        return Err(DefeitoDaPeca::SemFace);
    }

    // 1. Arestas: aberta tem prioridade sobre aresta com mais de duas faces.
    let arestas = usos_das_arestas(&existentes);
    if arestas.values().any(|usos| usos.len() == 1) {
        return Err(DefeitoDaPeca::Aberta);
    }
    if arestas.values().any(|usos| usos.len() >= 3) {
        return Err(DefeitoDaPeca::ArestaComMais);
    }

    // 1b. Furo no sentido certo: o laço de cada furo vai no sentido contrário ao do contorno da face.
    for face in existentes.values() {
        let contorno = geom::newell_raw(&m.pts(&face.outer));
        for furo in &face.holes {
            if geom::newell_raw(&m.pts(furo)).dot(contorno) >= 0.0 {
                return Err(DefeitoDaPeca::SemLado);
            }
        }
    }

    // 2. Cantos: em volta de cada vértice tem de sobrar um único anel de faces.
    if cantos_partidos(&existentes) {
        return Err(DefeitoDaPeca::CantoPartido);
    }

    // 3 e 4. Superfícies (faces ligadas por aresta) e o lado de cada face dentro da sua superfície.
    let (superficies_faces, mut virada) = superficies_e_lados(&existentes, &arestas)?;

    // 5. Volume de cada superfície. Se der negativo, a superfície está do avesso: troca as marcas dela.
    let mut superficies: Vec<Superficie> = Vec::new();
    for faces_da_superficie in superficies_faces {
        let volume = volume_da_superficie(m, &existentes, &faces_da_superficie, &virada);
        // NaN também cai aqui.
        let limite = limite_de_volume(m, &existentes, &faces_da_superficie);
        if volume.is_nan() || volume.abs() <= limite {
            return Err(DefeitoDaPeca::SemVolume);
        }
        if volume < 0.0 {
            for f in &faces_da_superficie {
                let marca = virada.entry(*f).or_insert(false);
                *marca = !*marca;
            }
        }
        superficies.push(Superficie {
            faces: faces_da_superficie,
            volume_m3: volume.abs(),
        });
    }

    if let [unica] = superficies.as_slice() {
        return Ok(PecaFechada {
            volume_m3: unica.volume_m3,
            viradas: marcadas(&virada, &unica.faces),
        });
    }

    // 6. Fora e vazios: a de maior volume é a de fora. Cada outra tem de ser um vazio dela: todos os seus cantos dentro
    // da de fora, todos os cantos da de fora fora dela, e entre vazios, todos fora um do outro.
    // Preparadas depois das viradas, uma vez por superfície.
    let consultas: Vec<Consulta> = superficies
        .iter()
        .map(|s| Consulta::preparar(m, &s.faces, &virada))
        .collect();
    let mut fora = 0;
    for (i, s) in superficies.iter().enumerate() {
        if s.volume_m3 > superficies[fora].volume_m3 {
            fora = i;
        }
    }
    let mut vazios: Vec<usize> = Vec::new();
    for i in (0..superficies.len()).filter(|&i| i != fora) {
        let dentro_da_de_fora = consultas[i]
            .vertices
            .iter()
            .all(|q| consultas[fora].lugar(*q) == Lugar::Dentro);
        let fora_dele = consultas[fora]
            .vertices
            .iter()
            .all(|q| consultas[i].lugar(*q) == Lugar::Fora);
        if !dentro_da_de_fora || !fora_dele {
            return Err(DefeitoDaPeca::MaisDeUmaPeca);
        }
        vazios.push(i);
    }
    for (k, &i) in vazios.iter().enumerate() {
        for &j in &vazios[k + 1..] {
            let separados = consultas[i]
                .vertices
                .iter()
                .all(|q| consultas[j].lugar(*q) == Lugar::Fora)
                && consultas[j]
                    .vertices
                    .iter()
                    .all(|q| consultas[i].lugar(*q) == Lugar::Fora);
            if !separados {
                return Err(DefeitoDaPeca::MaisDeUmaPeca);
            }
        }
    }

    let mut volume = superficies[fora].volume_m3;
    for &i in &vazios {
        volume -= superficies[i].volume_m3;
    }
    // Volume que sobra abaixo do limite (ou NaN): o vazio tomou quase tudo, não há peça.
    // NaN também cai aqui.
    if volume.is_nan() || volume <= limite_de_volume(m, &existentes, &superficies[fora].faces) {
        return Err(DefeitoDaPeca::MaisDeUmaPeca);
    }

    let mut viradas = marcadas(&virada, &superficies[fora].faces);
    for &i in &vazios {
        // Num vazio a frente certa é para o lado do vazio: as marcas dele se invertem.
        for f in &superficies[i].faces {
            if !marcada(&virada, f) {
                viradas.insert(*f);
            }
        }
    }
    Ok(PecaFechada {
        volume_m3: volume,
        viradas,
    })
}

/// Área de uma face pelo contorno, com os furos descontados (m²). Vértice que não existe não entra na conta.
pub fn area_pelo_contorno(m: &Model, face: &Face) -> f64 {
    let area_vetorial: DVec3 = face
        .loops()
        .map(|laco| {
            let pontos: Vec<DVec3> = laco
                .iter()
                .filter_map(|v| m.vertices.get(v).map(|vertice| vertice.p))
                .collect();
            geom::newell_raw(&pontos)
        })
        .sum();
    area_vetorial.length() * 0.5
}

/// Usos de cada aresta (par menor, maior) nos laços de todas as faces.
fn usos_das_arestas(faces: &BTreeMap<Id, &Face>) -> BTreeMap<(Id, Id), Vec<Uso>> {
    let mut usos: BTreeMap<(Id, Id), Vec<Uso>> = BTreeMap::new();
    for (&f, face) in faces {
        for laco in face.loops() {
            for (a, b) in pairs(laco) {
                usos.entry((a.min(b), a.max(b))).or_default().push(Uso {
                    face: f,
                    avante: a < b,
                });
            }
        }
    }
    usos
}

/// Cada ocorrência de um vértice num laço é um canto. Dois cantos do mesmo vértice se ligam quando dividem uma aresta.
/// Devolve `true` se algum vértice tiver mais de um conjunto de cantos ligados.
fn cantos_partidos(faces: &BTreeMap<Id, &Face>) -> bool {
    let mut vertices_dos_cantos: Vec<Id> = Vec::new();
    // Chave (vértice, vizinho), com os cantos que a têm: cada aresta do vértice aparece em dois cantos.
    let mut por_vizinho: BTreeMap<(Id, Id), Vec<usize>> = BTreeMap::new();
    for face in faces.values() {
        for laco in face.loops() {
            let n = laco.len();
            for (i, &v) in laco.iter().enumerate() {
                let (anterior, seguinte) = (laco[(i + n - 1) % n], laco[(i + 1) % n]);
                let canto = vertices_dos_cantos.len();
                vertices_dos_cantos.push(v);
                por_vizinho.entry((v, anterior)).or_default().push(canto);
                por_vizinho.entry((v, seguinte)).or_default().push(canto);
            }
        }
    }
    let mut pai: Vec<usize> = (0..vertices_dos_cantos.len()).collect();
    for cantos in por_vizinho.values() {
        for par in cantos.windows(2) {
            unir(&mut pai, par[0], par[1]);
        }
    }
    let mut conjuntos_por_vertice: BTreeMap<Id, BTreeSet<usize>> = BTreeMap::new();
    for (canto, &v) in vertices_dos_cantos.iter().enumerate() {
        let conjunto = raiz(&mut pai, canto);
        conjuntos_por_vertice.entry(v).or_default().insert(conjunto);
    }
    conjuntos_por_vertice
        .values()
        .any(|conjuntos| conjuntos.len() > 1)
}

/// Separa as faces em superfícies (ligadas por aresta) e marca as faces que estão viradas em relação à primeira de
/// cada superfície (a de menor id). Duas faces de uma aresta comum têm de percorrê-la em sentidos opostos.
fn superficies_e_lados(
    faces: &BTreeMap<Id, &Face>,
    arestas: &BTreeMap<(Id, Id), Vec<Uso>>,
) -> Result<SuperficiesELados, DefeitoDaPeca> {
    // Vizinhas por aresta: (outra face, sentido desta, sentido da outra).
    let mut vizinhas: BTreeMap<Id, Vec<(Id, bool, bool)>> = BTreeMap::new();
    for usos in arestas.values() {
        if let [a, b] = usos.as_slice() {
            vizinhas
                .entry(a.face)
                .or_default()
                .push((b.face, a.avante, b.avante));
            vizinhas
                .entry(b.face)
                .or_default()
                .push((a.face, b.avante, a.avante));
        }
    }
    let mut virada: BTreeMap<Id, bool> = BTreeMap::new();
    let mut superficies: Vec<Vec<Id>> = Vec::new();
    for &raiz_da_superficie in faces.keys() {
        if virada.contains_key(&raiz_da_superficie) {
            continue;
        }
        virada.insert(raiz_da_superficie, false);
        let mut fila = vec![raiz_da_superficie];
        let mut superficie = Vec::new();
        while let Some(f) = fila.pop() {
            superficie.push(f);
            let virada_de_f = marcada(&virada, &f);
            if let Some(lista) = vizinhas.get(&f) {
                for &(g, sentido_f, sentido_g) in lista {
                    if let Entry::Vacant(vaga) = virada.entry(g) {
                        // Sentidos opostos na aresta comum: as marcas diferem do sentido que cada uma percorre.
                        vaga.insert(virada_de_f ^ sentido_f ^ sentido_g ^ true);
                        fila.push(g);
                    }
                }
            }
        }
        superficie.sort_unstable();
        superficies.push(superficie);
    }
    for usos in arestas.values() {
        if let [a, b] = usos.as_slice() {
            // Consistente quando as marcas e os sentidos somam verdadeiro: sentidos opostos depois de virar.
            if !(marcada(&virada, &a.face) ^ marcada(&virada, &b.face) ^ a.avante ^ b.avante) {
                return Err(DefeitoDaPeca::SemLado);
            }
        }
    }
    Ok((superficies, virada))
}

/// Volume com sinal de uma superfície: soma, por face, da parcela `(p - o) · A / 6`, com sinal trocado nas faces viradas.
/// `o` é o primeiro ponto da superfície, só para diminuir o erro de arredondamento.
fn volume_da_superficie(
    m: &Model,
    faces: &BTreeMap<Id, &Face>,
    da_superficie: &[Id],
    virada: &BTreeMap<Id, bool>,
) -> f64 {
    let origem = da_superficie
        .iter()
        .filter_map(|f| faces.get(f))
        .find_map(|face| face.outer.first())
        .map_or(DVec3::ZERO, |v| m.p(*v));
    let mut total = 0.0;
    for f in da_superficie {
        let Some(face) = faces.get(f) else {
            continue;
        };
        let area_vetorial: DVec3 = face
            .loops()
            .map(|laco| geom::newell_raw(&pontos_menos(m, laco, origem)))
            .sum();
        let ponto = face.outer.first().map_or(DVec3::ZERO, |v| m.p(*v) - origem);
        let parcela = ponto.dot(area_vetorial) / 6.0;
        total += if marcada(virada, f) {
            -parcela
        } else {
            parcela
        };
    }
    total
}

/// Volume (m³) abaixo do qual a superfície é tida como sem volume: `FRACAO_DA_AREA_NULA` da soma das áreas das faces,
/// com piso de `VOLUME_NULO_M3`.
fn limite_de_volume(m: &Model, faces: &BTreeMap<Id, &Face>, da_superficie: &[Id]) -> f64 {
    let area: f64 = da_superficie
        .iter()
        .filter_map(|f| faces.get(f))
        .map(|face| area_pelo_contorno(m, face))
        .sum();
    (FRACAO_DA_AREA_NULA * area).max(VOLUME_NULO_M3)
}

/// Onde um ponto está em relação a uma superfície. Só `Dentro` e `Fora` valem como vazio: `Encosta` é o ponto em cima de
/// uma face, de uma aresta ou de um canto, onde as voltas não dão 0 nem 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lugar {
    Dentro,
    Fora,
    Encosta,
}

/// Uma face pronta para a consulta: um ponto e a normal do plano, a marca de virada e os laços em pontos.
struct FaceConsulta {
    p0: DVec3,
    normal: DVec3,
    virada: bool,
    lacos: Vec<Vec<DVec3>>,
}

/// Uma superfície pronta para perguntar onde está um ponto. Preparada uma vez, com as viradas já corrigidas: os vértices
/// sem repetição, a caixa envolvente e as faces.
struct Consulta {
    vertices: Vec<DVec3>,
    caixa: (DVec3, DVec3),
    faces: Vec<FaceConsulta>,
}

impl Consulta {
    fn preparar(m: &Model, da_superficie: &[Id], virada: &BTreeMap<Id, bool>) -> Self {
        let ids: BTreeSet<Id> = da_superficie
            .iter()
            .filter_map(|f| m.faces.get(f))
            .flat_map(|face| face.loops().flatten())
            .copied()
            .collect();
        let vertices: Vec<DVec3> = ids.iter().map(|v| m.p(*v)).collect();
        let caixa = vertices.iter().fold(
            (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
            |(lo, hi), v| (lo.min(*v), hi.max(*v)),
        );
        let faces = da_superficie
            .iter()
            .filter_map(|f| m.faces.get(f).map(|face| (*f, face)))
            .filter_map(|(f, face)| {
                let contorno = m.pts(&face.outer);
                let p0 = *contorno.first()?;
                Some(FaceConsulta {
                    p0,
                    normal: geom::newell(&contorno),
                    virada: marcada(virada, &f),
                    lacos: face
                        .loops()
                        .map(|laco| laco.iter().map(|v| m.p(*v)).collect::<Vec<DVec3>>())
                        .collect(),
                })
            })
            .collect();
        Consulta {
            vertices,
            caixa,
            faces,
        }
    }

    /// Onde `q` está: `Dentro` acima de `VOLTAS_DENTRO`; `Fora` abaixo de `VOLTAS_FORA` ou fora da caixa envolvente;
    /// `Encosta` no resto (NaN também). Passa pelo prazo do núcleo a cada ponto testado.
    fn lugar(&self, q: DVec3) -> Lugar {
        deadline::poll();
        let folga = DVec3::splat(FOLGA_DO_PLANO_M);
        let (minimo, maximo) = self.caixa;
        if q.cmplt(minimo - folga).any() || q.cmpgt(maximo + folga).any() {
            return Lugar::Fora;
        }
        let voltas = self.voltas(q).abs();
        if voltas > VOLTAS_DENTRO {
            Lugar::Dentro
        } else if voltas < VOLTAS_FORA {
            Lugar::Fora
        } else {
            Lugar::Encosta
        }
    }

    /// Voltas do ângulo sólido das faces vistas de `q`, com sinal. Face virada conta com o sinal trocado, e o laço de
    /// furo, que vai no sentido contrário, desconta. Face cujo plano passa a menos de `FOLGA_DO_PLANO_M` de `q` fica de
    /// fora da conta: a parcela dela seria zero ou meia volta, sem sinal certo.
    fn voltas(&self, q: DVec3) -> f64 {
        let mut total = 0.0;
        for face in &self.faces {
            if (q - face.p0).dot(face.normal).abs() < FOLGA_DO_PLANO_M {
                continue;
            }
            let mut angulo = 0.0;
            for laco in &face.lacos {
                let pontos: Vec<DVec3> = laco.iter().map(|v| *v - q).collect();
                if let Some((primeiro, resto)) = pontos.split_first() {
                    for par in resto.windows(2) {
                        angulo += angulo_do_triangulo(*primeiro, par[0], par[1]);
                    }
                }
            }
            total += if face.virada { -angulo } else { angulo };
        }
        total / (4.0 * std::f64::consts::PI)
    }
}

/// Ângulo sólido (esterradianos, com sinal) do triângulo `a, b, c` visto da origem.
fn angulo_do_triangulo(a: DVec3, b: DVec3, c: DVec3) -> f64 {
    let (na, nb, nc) = (a.length(), b.length(), c.length());
    let numerador = a.dot(b.cross(c));
    let denominador = na * nb * nc + a.dot(b) * nc + b.dot(c) * na + c.dot(a) * nb;
    2.0 * numerador.atan2(denominador)
}

/// Pontos de um laço, cada um menos `origem`.
fn pontos_menos(m: &Model, laco: &[Id], origem: DVec3) -> Vec<DVec3> {
    laco.iter().map(|v| m.p(*v) - origem).collect()
}

fn marcada(virada: &BTreeMap<Id, bool>, f: &Id) -> bool {
    virada.get(f).copied().unwrap_or(false)
}

fn marcadas(virada: &BTreeMap<Id, bool>, faces: &[Id]) -> BTreeSet<Id> {
    faces
        .iter()
        .copied()
        .filter(|f| marcada(virada, f))
        .collect()
}

fn raiz(pai: &mut [usize], mut x: usize) -> usize {
    while pai[x] != x {
        pai[x] = pai[pai[x]];
        x = pai[x];
    }
    x
}

fn unir(pai: &mut [usize], a: usize, b: usize) {
    let (ra, rb) = (raiz(pai, a), raiz(pai, b));
    if ra != rb {
        pai[ra] = rb;
    }
}
