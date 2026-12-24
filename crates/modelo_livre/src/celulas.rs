//! Refazer as faces de um plano pelas células do grafo de arestas (etapa 2B, parte A, rodada 1).
//!
//! Linha, retângulo, círculo e apagar não decidem caso a caso (furo, corte, corda, cruzamento). Fazem dois passos:
//! 1. `inserir_traco`: insere só as arestas do traço, partindo cada cruzamento e cada vértice que cai sobre ele, e
//!    reaproveita vértices e arestas que já existem. Devolve a lista exata das arestas do traço e quais nasceram.
//! 2. `refazer_plano`: refaz as faces de um plano pelas células do grafo plano de arestas do grupo. Cada célula dentro
//!    de uma face antiga herda dela material, lado, grupo, visibilidade e etiqueta (a maior célula fica com o id da
//!    face); célula vazia só vira face se tiver aresta do traço no contorno; face que não mudou não é tocada.
//!
//! Só se refazem as células que têm vértice mexido (`Traco::tocados`) no contorno ou num furo. Para achar as arestas
//! que um trecho corta, `Grade` guarda, por célula de 10 cm, os vértices e as arestas que passam por ela: o trecho
//! consulta as células em volta dos seus pontos, e não compara cada lado com todas as arestas do grupo.
//!
//! **Folga de plano por face (etapa 2C, parte A2).** Um plano é (ponto, normal, folga). A folga é a da face que o
//! define (`folga_do_plano`): 2 µm numa face plana; numa face torta, mais o maior desvio dos vértices ao plano dela,
//! com teto no `PLANAR` do núcleo (10 µm). Assim, uma face torta de até 10 µm é reconhecida inteira pela linha e pelo
//! retângulo, e uma faceta de cilindro (plana, com a folga de 2 µm) não junta as vizinhas. Três casos usam a folga:
//! - a face que tem o lado do traço no plano dela (`planos`, com a caixa da face pela mesma folga);
//! - o cruzamento de um lado com uma aresta (`inserir_traco`): a tolerância é a maior folga, menos 1 µm, das faces do
//!   grupo em cujo plano o lado está; se a aresta é entre duas faces quase coplanares, a torção do par conta também
//!   (uma face torta que o traço já partiu em triângulos planos guarda assim a folga que tinha). Numa face plana, 1 µm,
//!   como antes; num canto compartilhado, nada muda (só o meio da aresta parte a face);
//! - a refação do plano (`refazer_plano`), que vê os vértices dentro da folga do plano.
//!
//! Solda e ponto sobre aresta seguem em 1 µm. Plano que vem só de linhas usa 2 µm, e planos repetidos ficam com a
//! maior folga.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use anyhow::anyhow;
use glam::{DVec2, DVec3};
use sketchcraft::geom;
use sketchcraft::model::{Edge, Face, Id, Model, PLANAR, Vertex, WELD};

/// Tolerância de ponto sobre aresta, em metros (1 µm, a do núcleo para arestas). Também é a de cruzamento entre dois
/// lados numa face plana; numa face torta, o cruzamento usa a folga da face (ver `tolerancia_do_lado`).
const TOLERANCIA: f64 = 1e-6;

/// Folga mínima de plano, em metros: 2 µm, a de uma face plana. Uma face torta ganha a folga do próprio desvio (ver
/// `folga_do_plano`), até o teto do núcleo.
const FOLGA_PLANO: f64 = 2e-6;

/// Desvios abaixo de 1 nm são ruído de arredondamento da conta do plano, e não contam na folga.
const RUIDO_DE_PLANO: f64 = 1e-9;

/// Um plano onde o traço pode fechar ou partir algo: um ponto, a normal e a folga, em metros (até onde um vértice conta
/// como estando no plano). A folga é a da face que define o plano (`folga_do_plano`); plano sem face, 2 µm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Plano {
    pub(crate) p0: DVec3,
    pub(crate) n: DVec3,
    pub(crate) folga: f64,
}

/// A folga de plano de uma face: o maior desvio dos vértices dela (contorno e furos) ao plano que passa pelo primeiro
/// vértice, com a normal de Newell, somado a 2 µm; o desvio tem teto em `PLANAR` do núcleo. Face plana: 2 µm. Assim,
/// uma face torta de até 10 µm é reconhecida inteira, e uma faceta de cilindro, que é plana, não junta as vizinhas (elas
/// ficam até 9 µm do plano dela, e a folga dela não passa de 2 µm).
pub(crate) fn folga_do_plano(m: &Model, face: Id) -> f64 {
    let Some(f) = m.faces.get(&face) else {
        return FOLGA_PLANO;
    };
    let contorno = m.pts(&f.outer);
    if contorno.len() < 3 {
        return FOLGA_PLANO;
    }
    let n = geom::newell(&contorno).normalize_or_zero();
    if n == DVec3::ZERO {
        return FOLGA_PLANO;
    }
    let p0 = contorno[0];
    let desvio = f
        .loops()
        .flat_map(|l| m.pts(l))
        .map(|q| (q - p0).dot(n).abs())
        .fold(0.0_f64, f64::max);
    let desvio = if desvio < RUIDO_DE_PLANO {
        0.0
    } else {
        desvio.min(PLANAR)
    };
    FOLGA_PLANO + desvio
}

/// Os planos das faces do grupo `grupo`, cada um com a folga da sua face.
fn planos_das_faces(m: &Model, grupo: Option<Id>) -> Vec<Plano> {
    m.faces
        .iter()
        .filter(|(_, f)| f.group == grupo && f.outer.len() >= 3)
        .filter_map(|(&id, f)| {
            let n = m.normal(id).normalize_or_zero();
            (n != DVec3::ZERO).then(|| Plano {
                p0: m.p(f.outer[0]),
                n,
                folga: folga_do_plano(m, id),
            })
        })
        .collect()
}

/// A folga de uma aresta do grupo entre duas faces quase coplanares (cosseno das normais > 1 − 1e-9, o mesmo critério
/// das divisórias): a torção do par, isto é, o maior desvio dos vértices de cada face ao plano da outra, mais 2 µm. Uma
/// face torta que um traço já partiu em triângulos (planos) guarda aqui a folga que tinha. Qualquer outra aresta: 2 µm.
fn folga_da_aresta(m: &Model, grade: &mut Grade, a: Id, b: Id) -> f64 {
    let faces = grade.faces_que_usam(m, a, b);
    let [f1, f2] = faces[..] else {
        return FOLGA_PLANO;
    };
    let (n1, n2) = (
        m.normal(f1).normalize_or_zero(),
        m.normal(f2).normalize_or_zero(),
    );
    if n1 == DVec3::ZERO || n2 == DVec3::ZERO || n1.dot(n2) <= 1.0 - 1e-9 {
        return FOLGA_PLANO;
    }
    let (p1, p2) = (m.p(m.faces[&f1].outer[0]), m.p(m.faces[&f2].outer[0]));
    let desvio_de = |ids: &[Id], p: DVec3, n: DVec3| {
        ids.iter()
            .map(|v| (m.p(*v) - p).dot(n).abs())
            .fold(0.0_f64, f64::max)
    };
    let torcao = desvio_de(&m.faces[&f2].outer, p1, n1).max(desvio_de(&m.faces[&f1].outer, p2, n2));
    let torcao = if torcao < RUIDO_DE_PLANO {
        0.0
    } else {
        torcao.min(PLANAR)
    };
    FOLGA_PLANO + torcao
}

/// A tolerância de cruzamento de um lado do traço (de `p` a `q`): a maior folga, menos 1 µm, entre as faces cujo plano
/// contém os dois pontos (cada um dentro da folga dela). Sem face assim, 1 µm, como numa face plana.
fn tolerancia_do_lado(planos: &[Plano], p: DVec3, q: DVec3) -> f64 {
    planos
        .iter()
        .filter(|pl| {
            (p - pl.p0).dot(pl.n).abs() < pl.folga && (q - pl.p0).dot(pl.n).abs() < pl.folga
        })
        .fold(TOLERANCIA, |tol, pl| tol.max(pl.folga - TOLERANCIA))
}

/// Lado de uma célula da grade de busca do desenho, em metros. O Puxar usa grade com lado próprio (`do_grupo_com_lado`).
pub(crate) const LADO_CELULA: f64 = 0.2;

/// Margem, em metros, da janela de `Grade::do_grupo_com_lado`: além da caixa, a grade também guarda o que está a esta
/// distância (bem acima de qualquer tolerância de ponto ou de plano).
const MARGEM_DA_JANELA: f64 = 0.01;

/// Um item guardado na grade: um vértice ou uma aresta do grupo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Item {
    Vertice(Id),
    Aresta(Id),
}

type Celula3 = (i64, i64, i64);

fn celula_de(p: DVec3, lado: f64) -> Celula3 {
    (
        (p.x / lado).floor() as i64,
        (p.y / lado).floor() as i64,
        (p.z / lado).floor() as i64,
    )
}

/// Número de amostras de um trecho: uma a cada meia célula, com as pontas.
fn passos_do_trecho(p: DVec3, q: DVec3, lado: f64) -> usize {
    ((p.distance(q) / (lado / 2.0)).ceil() as usize).max(1)
}

/// Se o trecho de `a` a `b` toca a caixa de `lo` a `hi`, com a margem.
fn toca_a_janela(a: DVec3, b: DVec3, (lo, hi): (DVec3, DVec3)) -> bool {
    let m = DVec3::splat(MARGEM_DA_JANELA);
    let (lo, hi) = (lo - m, hi + m);
    let (tmin, tmax) = (a.min(b), a.max(b));
    tmin.cmple(hi).all() && tmax.cmpge(lo).all()
}

/// Grade de busca de um grupo: cada célula guarda os vértices e as arestas que passam por ela.
///
/// Um trecho de `p` a `q` encontra toda aresta que corta, ou todo vértice que cai sobre ele, porque a aresta e o trecho
/// são amostrados a cada meia célula e a consulta olha as 27 células em volta de cada amostra. As entradas podem ficar
/// velhas (uma aresta partida some do modelo): quem consulta confere se o item ainda existe.
pub(crate) struct Grade {
    grupo: Option<Id>,
    lado: f64,
    celulas: HashMap<Celula3, Vec<Item>>,
    /// As faces de cada vértice (para `folga_da_aresta`): montadas na primeira consulta, e atualizadas quando uma
    /// partição de aresta põe um vértice nos laços das faces (`vertice_sobre`). Nenhuma face nasce no traço, então
    /// o índice não precisa de mais nada.
    faces_de_vertice: Option<HashMap<Id, Vec<Id>>>,
}

impl Grade {
    /// A grade de todos os vértices e arestas do grupo `grupo`, com o lado do desenho.
    pub(crate) fn do_grupo(m: &Model, grupo: Option<Id>) -> Grade {
        Grade::do_grupo_com_lado(m, grupo, LADO_CELULA, None)
    }

    /// A grade do grupo `grupo` com o lado `lado` de célula. Com `janela` (uma caixa de `lo` a `hi`), guarda só os
    /// vértices e as arestas que tocam essa caixa com a margem: a consulta de um trecho dentro da caixa não perde nada.
    pub(crate) fn do_grupo_com_lado(
        m: &Model,
        grupo: Option<Id>,
        lado: f64,
        janela: Option<(DVec3, DVec3)>,
    ) -> Grade {
        let mut grade = Grade {
            grupo,
            lado,
            celulas: HashMap::new(),
            faces_de_vertice: None,
        };
        for (&id, v) in &m.vertices {
            if v.group == grupo && janela.is_none_or(|j| toca_a_janela(v.p, v.p, j)) {
                grade.inserir_vertice(id, v.p);
            }
        }
        for (&id, e) in &m.edges {
            let (a, b) = (m.p(e.a), m.p(e.b));
            if e.group == grupo && janela.is_none_or(|j| toca_a_janela(a, b, j)) {
                grade.inserir_aresta(id, a, b);
            }
        }
        grade
    }

    fn inserir_vertice(&mut self, id: Id, p: DVec3) {
        self.celulas
            .entry(celula_de(p, self.lado))
            .or_default()
            .push(Item::Vertice(id));
    }

    fn inserir_aresta(&mut self, id: Id, a: DVec3, b: DVec3) {
        let passos = passos_do_trecho(a, b, self.lado);
        for k in 0..=passos {
            let c = celula_de(a.lerp(b, k as f64 / passos as f64), self.lado);
            let lista = self.celulas.entry(c).or_default();
            if lista.last() != Some(&Item::Aresta(id)) {
                lista.push(Item::Aresta(id));
            }
        }
    }

    /// Os itens nas células em volta de um trecho de `p` a `q`, sem repetição e em ordem fixa.
    fn perto(&self, p: DVec3, q: DVec3) -> Vec<Item> {
        let passos = passos_do_trecho(p, q, self.lado);
        let mut saida = Vec::new();
        for k in 0..=passos {
            let (x, y, z) = celula_de(p.lerp(q, k as f64 / passos as f64), self.lado);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let c = (
                            x.saturating_add(dx),
                            y.saturating_add(dy),
                            z.saturating_add(dz),
                        );
                        if let Some(lista) = self.celulas.get(&c) {
                            saida.extend(lista.iter().copied());
                        }
                    }
                }
            }
        }
        saida.sort_unstable();
        saida.dedup();
        saida
    }

    /// As faces do modelo que usam a aresta `a`-`b`, na mesma ordem de `Model::faces_using_edge` (por id). Só olha as
    /// faces que têm `a` num laço, em vez de todas as faces do modelo a cada consulta.
    fn faces_que_usam(&mut self, m: &Model, a: Id, b: Id) -> Vec<Id> {
        let indice = self.faces_de_vertice.get_or_insert_with(|| {
            let mut idx: HashMap<Id, Vec<Id>> = HashMap::new();
            for (&fid, f) in &m.faces {
                for laco in f.loops() {
                    for v in laco {
                        let lista = idx.entry(*v).or_default();
                        if lista.last() != Some(&fid) {
                            lista.push(fid);
                        }
                    }
                }
            }
            idx
        });
        indice.get(&a).map_or_else(Vec::new, |fs| {
            fs.iter()
                .copied()
                .filter(|fid| m.faces[fid].uses_edge(a, b))
                .collect()
        })
    }
}

/// O que o traço deixou: as arestas dele em ordem (existentes ou nascidas), as que nasceram e os vértices que ele toca.
#[derive(Debug, Default, Clone)]
pub(crate) struct Traco {
    /// Os lados do traço, pelos ids dos vértices, sem repetir (cada par em ordem crescente), na ordem do traço.
    pub lados: Vec<(Id, Id)>,
    /// Os mesmos lados, para consulta.
    pub pares: BTreeSet<(Id, Id)>,
    /// As arestas que esta operação criou (as que já existiam não entram).
    pub nascidas: Vec<Id>,
    /// Os vértices do traço: cantos, cruzamentos e pontos que caíram sobre ele.
    pub tocados: BTreeSet<Id>,
}

impl Traco {
    /// Nenhum traço: usado por apagar, que só tira arestas.
    pub(crate) fn vazio() -> Traco {
        Traco::default()
    }
}

fn chave(a: Id, b: Id) -> (Id, Id) {
    (a.min(b), a.max(b))
}

pub(crate) fn proximo_id(m: &mut Model) -> anyhow::Result<Id> {
    let id = m
        .next_id
        .checked_add(1)
        .ok_or_else(|| anyhow!("sem id livre no modelo"))?;
    m.next_id = id;
    Ok(id)
}

/// Onde o trecho `p`-`q` corta a reta `a`-`b`, com a tolerância `tol` (metros; 1 µm numa face plana). Os extremos contam,
/// e a tolerância do paralelismo é relativa ao comprimento das duas: duas formas de cerca de 1 mm se cruzam. Devolve o
/// ponto do trecho (`x`) e o da aresta mais perto dele, dentro do segmento (`y`), se as duas distam menos que `tol`.
pub(crate) fn cruzamento(
    p: DVec3,
    q: DVec3,
    a: DVec3,
    b: DVec3,
    tol: f64,
) -> Option<(DVec3, DVec3)> {
    let (d1, d2, r) = (q - p, b - a, p - a);
    let (aa, ee, f, c, bb) = (d1.dot(d1), d2.dot(d2), d2.dot(r), d1.dot(r), d1.dot(d2));
    let den = aa * ee - bb * bb;
    if den <= 1e-14 * aa * ee {
        return None;
    }
    let t = (bb * f - c * ee) / den;
    let s = (bb * t + f) / ee;
    let (lt, ls) = (tol / aa.sqrt(), tol / ee.sqrt());
    if t < -lt || t > 1.0 + lt || s < -ls || s > 1.0 + ls {
        return None;
    }
    let x = p + d1 * t;
    let y = a + d2 * s.clamp(0.0, 1.0);
    (x.distance(a + d2 * s) < tol).then_some((x, y))
}

/// Põe no modelo, e na grade, o que a operação criou desde o contador `antes`.
fn sincronizar(m: &Model, grade: &mut Grade, antes: Id) {
    for (&id, v) in m.vertices.range(antes + 1..) {
        if v.group == grade.grupo {
            grade.inserir_vertice(id, v.p);
        }
    }
    for (&id, e) in m.edges.range(antes + 1..) {
        if e.group == grade.grupo {
            grade.inserir_aresta(id, m.p(e.a), m.p(e.b));
        }
    }
}

/// Vértice do grupo ativo em `p`: o que já está a menos de `WELD`; senão, um novo que parte a aresta do grupo que
/// tem `p` no meio; senão, um vértice solto novo.
fn vertice_sobre(m: &mut Model, grade: &mut Grade, p: DVec3) -> anyhow::Result<Id> {
    for item in grade.perto(p, p) {
        let Item::Vertice(id) = item else { continue };
        if m.vertices.get(&id).is_some_and(|v| v.p.distance(p) < WELD) {
            return Ok(id);
        }
    }
    let mut no_meio = None;
    for item in grade.perto(p, p) {
        let Item::Aresta(e) = item else { continue };
        let Some(ed) = m.edges.get(&e) else { continue };
        let (a, b) = (m.p(ed.a), m.p(ed.b));
        let ab = b - a;
        let t = (p - a).dot(ab) / ab.length_squared();
        if t > 1e-9 && t < 1.0 - 1e-9 && (a + ab * t).distance(p) < TOLERANCIA {
            no_meio = Some(e);
            break;
        }
    }
    if let Some(e) = no_meio {
        let antes = m.next_id;
        let (ea, eb) = (m.edges[&e].a, m.edges[&e].b);
        // as faces que usam a aresta partida são as que ganham `v` nos laços (`split_edge`): o índice ganha a entrada de
        // `v` com elas, sem reler o modelo; as de `ea` e `eb` continuam as mesmas
        let que_usam = grade.faces_que_usam(m, ea, eb);
        let v = m.split_edge(e, p);
        if let Some(indice) = grade.faces_de_vertice.as_mut() {
            indice.insert(v, que_usam);
        }
        sincronizar(m, grade, antes);
        return Ok(v);
    }
    let id = proximo_id(m)?;
    m.vertices.insert(
        id,
        Vertex {
            p,
            group: grade.grupo,
        },
    );
    grade.inserir_vertice(id, p);
    Ok(id)
}

/// A aresta do grupo que liga `a` a `b`, se existe.
fn aresta_entre(m: &Model, grade: &Grade, a: Id, b: Id) -> Option<Id> {
    grade
        .perto(m.p(a), m.p(a))
        .into_iter()
        .find_map(|item| match item {
            Item::Aresta(e) => m
                .edges
                .get(&e)
                .filter(|ed| (ed.a == a && ed.b == b) || (ed.a == b && ed.b == a))
                .map(|_| e),
            Item::Vertice(_) => None,
        })
}

/// Insere as arestas do traço `pontos` (fechado se `fecha`) no grupo ativo.
///
/// Ordem: cada ponto vira vértice (soldado, ou partindo a aresta em que cai); depois cada cruzamento de um lado com
/// uma aresta do grupo vira vértice; por fim, cada lado é cortado nos vértices que caem sobre ele e vira arestas
/// (as que já existem são reaproveitadas).
pub(crate) fn inserir_traco(
    m: &mut Model,
    pontos: &[DVec3],
    fecha: bool,
) -> anyhow::Result<(Traco, Grade)> {
    let mut grade = Grade::do_grupo(m, m.active_group);
    let traco = inserir_traco_em(m, &mut grade, pontos, fecha)?;
    Ok((traco, grade))
}

/// `inserir_traco` com a grade do grupo já montada, para inserir vários traços seguidos (o contorno de cima e as
/// arestas verticais do prisma da ferramenta Puxar) sem refazer a grade a cada um. A grade é atualizada com o que
/// nasce. O grupo é o da grade.
pub(crate) fn inserir_traco_em(
    m: &mut Model,
    grade: &mut Grade,
    pontos: &[DVec3],
    fecha: bool,
) -> anyhow::Result<Traco> {
    let planos = planos_das_faces(m, grade.grupo);
    inserir_traco_com_planos(m, grade, pontos, fecha, &planos)
}

/// Os planos das faces do grupo (as tolerâncias de `inserir_traco_em`), para calcular uma vez quando se insere muitos
/// traços sem criar face entre eles (o puxar insere o prisma inteiro assim).
pub(crate) fn planos_do_grupo(m: &Model, grupo: Option<Id>) -> Vec<Plano> {
    planos_das_faces(m, grupo)
}

/// `inserir_traco_em` com os planos do grupo já calculados por `planos_do_grupo` (valem enquanto nenhuma face mudar).
pub(crate) fn inserir_traco_com_planos(
    m: &mut Model,
    grade: &mut Grade,
    pontos: &[DVec3],
    fecha: bool,
    planos_do_grupo: &[Plano],
) -> anyhow::Result<Traco> {
    let n = pontos.len();
    let lados = if fecha { n } else { n - 1 };

    let mut cantos = Vec::with_capacity(n);
    for p in pontos {
        cantos.push(vertice_sobre(m, grade, *p)?);
    }

    // a tolerância de cada lado: a das faces do grupo em cujo plano ele está (1 µm, numa face plana)
    let tolerancias: Vec<f64> = (0..lados)
        .map(|i| tolerancia_do_lado(planos_do_grupo, pontos[i], pontos[(i + 1) % n]))
        .collect();
    // a tolerância que cada lado usa para passar pelos vértices: sobe com os cruzamentos dele (abaixo)
    let mut tolerancias_lado = tolerancias.clone();

    // cruzamentos: cada lado do traço contra as arestas do grupo que estão perto dele. Numa face torta, o lado e a
    // aresta podem ficar alguns µm um do outro: o cruzamento vai para o ponto da aresta (ele é que existe no modelo), e
    // o lado passa por esse vértice dentro da tolerância do cruzamento (ver a montagem dos lados, logo abaixo).
    for i in 0..lados {
        let (p, q) = (pontos[i], pontos[(i + 1) % n]);
        let mut xs = Vec::new();
        for item in grade.perto(p, q) {
            let Item::Aresta(e) = item else { continue };
            let Some(ed) = m.edges.get(&e) else { continue };
            let (pa, pb) = (m.p(ed.a), m.p(ed.b));
            // só o cruzamento no meio da aresta parte uma face torta (a tolerância dela vale ali); num canto
            // compartilhado, vale a do lado, como numa face plana
            let tol_base = tolerancias[i];
            // barato primeiro: fora do teto da folga (`PLANAR` + 1 µm) não há cruzamento, e não se procura a folga da
            // aresta. Como o cruzamento só fica mais estreito com a tolerância menor, o resultado é o mesmo; sem isso,
            // um círculo sobre face muito dividida pagava a varredura das faces em cada aresta vizinha.
            let teto = tol_base.max(FOLGA_PLANO + PLANAR - TOLERANCIA);
            if cruzamento(p, q, pa, pb, teto).is_none() {
                continue;
            }
            let tol_max = tol_base.max(folga_da_aresta(m, grade, ed.a, ed.b) - TOLERANCIA);
            let Some((_, y)) = cruzamento(p, q, pa, pb, tol_max) else {
                continue;
            };
            let no_meio = y.distance(pa) > TOLERANCIA && y.distance(pb) > TOLERANCIA;
            let tol = if no_meio { tol_max } else { tol_base };
            if let Some((x, y)) = cruzamento(p, q, pa, pb, tol) {
                xs.push((if tol > TOLERANCIA { y } else { x }, tol));
                if no_meio {
                    tolerancias_lado[i] = tolerancias_lado[i].max(tol);
                }
            }
        }
        for (x, _) in xs {
            vertice_sobre(m, grade, x)?;
        }
    }

    // cada lado: vértices que caem sobre ele (dentro da tolerância do lado), em ordem, e as arestas entre eles
    let mut traco = Traco::default();
    for i in 0..lados {
        let (u, v) = (cantos[i], cantos[(i + 1) % n]);
        if u == v {
            continue;
        }
        let tol = tolerancias_lado[i];
        let (p, q) = (m.p(u), m.p(v));
        let ab = q - p;
        let mut meio: Vec<(f64, Id)> = Vec::new();
        for item in grade.perto(p, q) {
            if let Item::Vertice(w) = item {
                if w == u || w == v {
                    continue;
                }
                let Some(vw) = m.vertices.get(&w) else {
                    continue;
                };
                let t = (vw.p - p).dot(ab) / ab.length_squared();
                if t > 1e-9 && t < 1.0 - 1e-9 && (p + ab * t).distance(vw.p) < tol {
                    meio.push((t, w));
                }
            }
        }
        meio.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut cadeia = vec![u];
        cadeia.extend(meio.into_iter().map(|(_, w)| w));
        cadeia.push(v);
        for w in cadeia.windows(2) {
            let (a, b) = (w[0], w[1]);
            traco.tocados.insert(a);
            traco.tocados.insert(b);
            if aresta_entre(m, grade, a, b).is_none() {
                let id = proximo_id(m)?;
                let grupo_da_aresta = m.vertices.get(&a).and_then(|va| va.group);
                m.edges.insert(
                    id,
                    Edge {
                        a,
                        b,
                        group: grupo_da_aresta,
                        ..Default::default()
                    },
                );
                grade.inserir_aresta(id, m.p(a), m.p(b));
                traco.nascidas.push(id);
            }
            if traco.pares.insert(chave(a, b)) {
                traco.lados.push(chave(a, b));
            }
        }
    }
    Ok(traco)
}

/// Planos onde o traço pode fechar ou partir algo: o do contorno (se é forma fechada); os das faces do grupo que
/// contêm um lado inteiro do traço; e, se `vizinhas`, os definidos pelo lado e por cada aresta do grupo que sai de
/// uma de suas pontas (é assim que uma linha completa uma cadeia de arestas soltas).
pub(crate) fn planos(
    m: &Model,
    grade: &Grade,
    traco: &Traco,
    contorno: Option<(DVec3, DVec3)>,
    vizinhas: bool,
) -> Vec<Plano> {
    let g = grade.grupo;
    let mut saida: Vec<Plano> = contorno
        .into_iter()
        .map(|(p0, n)| Plano {
            p0,
            n,
            folga: FOLGA_PLANO,
        })
        .collect();
    if traco.lados.is_empty() {
        return saida;
    }

    // caixa do traço, para pular as faces longe dele sem olhar cada lado
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for (a, b) in &traco.lados {
        for id in [a, b] {
            let p = m.p(*id);
            lo = lo.min(p);
            hi = hi.max(p);
        }
    }

    for (&id, f) in &m.faces {
        if f.group != g {
            continue;
        }
        let nf = m.normal(id).normalize_or_zero();
        if nf == DVec3::ZERO {
            continue;
        }
        // a folga é a da própria face: a caixa e o plano usam a mesma
        let folga = folga_do_plano(m, id);
        let margem = DVec3::splat(folga);
        let (flo, fhi) = caixa_de(&m.pts(&f.outer));
        if flo.cmpgt(hi + margem).any() || fhi.cmplt(lo - margem).any() {
            continue;
        }
        let p = m.p(f.outer[0]);
        let no_plano = |v: Id| (m.p(v) - p).dot(nf).abs() < folga;
        if traco
            .lados
            .iter()
            .any(|(a, b)| no_plano(*a) && no_plano(*b))
        {
            incluir_plano(&mut saida, p, nf, folga);
        }
    }

    if vizinhas {
        for &(a, b) in &traco.lados {
            let (pa, pb) = (m.p(a), m.p(b));
            let mut candidatas = grade.perto(pa, pa);
            candidatas.extend(grade.perto(pb, pb));
            candidatas.sort_unstable();
            candidatas.dedup();
            for item in candidatas {
                let Item::Aresta(e) = item else {
                    continue;
                };
                let Some(ed) = m.edges.get(&e) else {
                    continue;
                };
                if !(ed.a == a || ed.a == b || ed.b == a || ed.b == b) {
                    continue;
                }
                let outro = if ed.a == a || ed.a == b { ed.b } else { ed.a };
                if outro == a || outro == b {
                    continue;
                }
                let po = m.p(outro);
                let n = (pb - pa)
                    .normalize_or_zero()
                    .cross((po - pa).normalize_or_zero());
                if n.length() > 1e-6 {
                    incluir_plano(&mut saida, pa, n.normalize(), FOLGA_PLANO);
                }
            }
        }
    }
    saida
}

/// Põe o plano na lista; se ele já está lá (mesma normal, mesmo lugar), a folga dele passa a ser a maior das duas.
fn incluir_plano(saida: &mut Vec<Plano>, p: DVec3, n: DVec3, folga: f64) {
    match saida
        .iter_mut()
        .find(|pl| pl.n.dot(n).abs() > 1.0 - 1e-9 && (p - pl.p0).dot(pl.n).abs() < TOLERANCIA)
    {
        Some(igual) => igual.folga = igual.folga.max(folga),
        None => saida.push(Plano { p0: p, n, folga }),
    }
}

fn caixa_de(pontos: &[DVec3]) -> (DVec3, DVec3) {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for p in pontos {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    (lo, hi)
}

/// Uma célula do grafo do plano: um contorno externo positivo (`fora`), os furos que o núcleo do contorno tem dentro
/// (`furos`) e a área com sinal positivo.
pub(crate) struct Celula {
    pub(crate) fora: Vec<Id>,
    pub(crate) furos: Vec<Vec<Id>>,
    pub(crate) area: f64,
    pub(crate) pol: Vec<DVec2>,
    /// Caixa envolvente de `pol`, para pular a célula antes do teste de ponto.
    pub(crate) caixa: (DVec2, DVec2),
}

type Percursos = (Vec<Vec<Id>>, HashMap<(Id, Id), usize>);

/// Ordena os vizinhos de cada vértice pelo ângulo, e percorre os contornos das faces do grafo (cada meia-aresta tem
/// uma sucessora). Devolve os percursos e, para cada meia-aresta, o índice do percurso que a leva.
fn percursos(viz: &BTreeMap<Id, Vec<Id>>, pos: &HashMap<Id, DVec2>) -> Percursos {
    let mut ord = viz.clone();
    for (k, lista) in ord.iter_mut() {
        let c = pos[k];
        lista.sort_by(|a, b| (pos[a] - c).to_angle().total_cmp(&(pos[b] - c).to_angle()));
    }
    let mut dono: HashMap<(Id, Id), usize> = HashMap::new();
    let mut percs: Vec<Vec<Id>> = Vec::new();
    for (&a, lista) in &ord {
        for &b in lista {
            if dono.contains_key(&(a, b)) {
                continue;
            }
            let i = percs.len();
            let mut perc = Vec::new();
            let mut c = (a, b);
            while !dono.contains_key(&c) {
                dono.insert(c, i);
                perc.push(c.0);
                let r = &ord[&c.1];
                let j = r.iter().position(|x| *x == c.0).unwrap_or(0);
                c = (c.1, r[(j + r.len() - 1) % r.len()]);
            }
            percs.push(perc);
        }
    }
    (percs, dono)
}

/// Tira do grafo as pontas soltas (em cadeia) e as pontes (arestas com a mesma face dos dois lados): elas não formam
/// célula. Quem ficou, forma contornos fechados.
fn podar(viz: &mut BTreeMap<Id, Vec<Id>>, pos: &HashMap<Id, DVec2>) {
    loop {
        let pontas: Vec<Id> = viz
            .iter()
            .filter(|(_, l)| l.len() < 2)
            .map(|(k, _)| *k)
            .collect();
        if !pontas.is_empty() {
            for x in pontas {
                if let Some(l) = viz.remove(&x) {
                    for o in l {
                        if let Some(z) = viz.get_mut(&o) {
                            z.retain(|w| *w != x);
                        }
                    }
                }
            }
            continue;
        }
        let (_, dono) = percursos(viz, pos);
        let pontes: Vec<(Id, Id)> = dono
            .iter()
            .filter(|((a, b), i)| a < b && dono.get(&(*b, *a)) == Some(*i))
            .map(|((a, b), _)| (*a, *b))
            .collect();
        if pontes.is_empty() {
            break;
        }
        for (a, b) in pontes {
            if let Some(z) = viz.get_mut(&a) {
                z.retain(|w| *w != b);
            }
            if let Some(z) = viz.get_mut(&b) {
                z.retain(|w| *w != a);
            }
        }
    }
}

/// Um percurso pode passar duas vezes pelo mesmo vértice (dois contornos que se tocam num canto). Parte o percurso
/// nesses laços simples (com pelo menos três vértices).
fn laços_simples(percurso: Vec<Id>) -> Vec<Vec<Id>> {
    let mut saida = Vec::new();
    let mut pilha: Vec<Id> = Vec::new();
    for v in percurso {
        if let Some(i) = pilha.iter().position(|x| *x == v) {
            let laco: Vec<Id> = pilha.drain(i..).collect();
            if laco.len() > 2 {
                saida.push(laco);
            }
        }
        pilha.push(v);
    }
    if pilha.len() > 2 {
        saida.push(pilha);
    }
    saida
}

/// Uma aresta com a posição das duas pontas, para testar muitas arestas contra muitos planos sem procurar os vértices.
pub(crate) type ArestaNoEspaco = (Id, Id, DVec3, DVec3);

/// As arestas do grupo `g`, com as pontas, na ordem do modelo.
pub(crate) fn arestas_do_grupo(m: &Model, g: Option<Id>) -> Vec<ArestaNoEspaco> {
    m.edges
        .values()
        .filter(|e| e.group == g)
        .map(|e| (e.a, e.b, m.p(e.a), m.p(e.b)))
        .collect()
}

/// As células do grafo do plano `plano`: o grafo das `arestas` do grupo (de `arestas_do_grupo`; valem enquanto nenhuma
/// aresta mudar) com as duas pontas no plano, podado, e os contornos achados (a área com sinal positiva é célula; a
/// negativa, furo que vai para a célula mais justa que o contém). Só lê; `refazer_plano` e a ferramenta Puxar usam o
/// mesmo grafo.
pub(crate) fn celulas_do_plano(arestas: &[ArestaNoEspaco], plano: &Plano) -> Vec<Celula> {
    let Plano { p0, n, folga } = *plano;
    let (u, v) = geom::basis(n);
    let no_plano = |p: DVec3| (p - p0).dot(n).abs() < folga;
    let coord = |p: DVec3| DVec2::new((p - p0).dot(u), (p - p0).dot(v));

    // 1. o grafo do plano: as arestas do grupo com as duas pontas no plano
    let mut viz: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
    let mut pos: HashMap<Id, DVec2> = HashMap::new();
    for &(a, b, pa, pb) in arestas {
        if no_plano(pa) && no_plano(pb) {
            viz.entry(a).or_default().push(b);
            viz.entry(b).or_default().push(a);
            pos.insert(a, coord(pa));
            pos.insert(b, coord(pb));
        }
    }

    // 2. podar e achar as células
    podar(&mut viz, &pos);
    let (percs, _) = percursos(&viz, &pos);
    let mut comp: HashMap<Id, usize> = HashMap::new();
    for &s in viz.keys() {
        if comp.contains_key(&s) {
            continue;
        }
        let c = comp.len();
        let mut pilha = vec![s];
        while let Some(x) = pilha.pop() {
            if comp.insert(x, c).is_none() {
                for y in &viz[&x] {
                    if !comp.contains_key(y) {
                        pilha.push(*y);
                    }
                }
            }
        }
    }
    let area_de = |l: &[Id]| geom::signed_area(&l.iter().map(|x| pos[x]).collect::<Vec<_>>());
    let mut celulas: Vec<Celula> = Vec::new();
    let mut buracos: Vec<(usize, Vec<Id>)> = Vec::new();
    for perc in &percs {
        let co = comp[&perc[0]];
        for laco in laços_simples(perc.clone()) {
            let a = area_de(&laco);
            if a > 0.0 {
                let pol: Vec<DVec2> = laco.iter().map(|x| pos[x]).collect();
                let lo = pol
                    .iter()
                    .fold(DVec2::splat(f64::INFINITY), |acc, q| acc.min(*q));
                let hi = pol
                    .iter()
                    .fold(DVec2::splat(f64::NEG_INFINITY), |acc, q| acc.max(*q));
                celulas.push(Celula {
                    fora: laco,
                    furos: Vec::new(),
                    area: a,
                    pol,
                    caixa: (lo, hi),
                });
            } else if a < 0.0 {
                buracos.push((co, laco));
            }
        }
    }

    // cada furo vai para a célula mais justa que o contém. Não é a célula cujo contorno é o próprio furo (o outro lado
    // do mesmo laço), mas pode ser de outra componente ou da mesma: um anel de faces que se fecha em volta de uma ilha
    // deixa a ilha como furo de uma célula da mesma componente.
    for (_co, buraco) in buracos {
        let meio = (pos[&buraco[0]] + pos[&buraco[1]]) * 0.5;
        let mut escolhida: Option<usize> = None;
        for (i, c) in celulas.iter().enumerate() {
            if !(c.caixa.0.cmple(meio).all() && meio.cmple(c.caixa.1).all()) {
                continue;
            }
            let mesmo_laco =
                c.fora.len() == buraco.len() && buraco.iter().all(|v| c.fora.contains(v));
            if mesmo_laco || !geom::inside(meio, &c.pol) {
                continue;
            }
            let dentro_de_furo = c.furos.iter().any(|h| {
                let pol: Vec<DVec2> = h.iter().map(|x| pos[x]).collect();
                geom::inside(meio, &pol)
            });
            if dentro_de_furo {
                continue;
            }
            if escolhida.is_none_or(|j| c.area < celulas[j].area) {
                escolhida = Some(i);
            }
        }
        if let Some(i) = escolhida {
            celulas[i].furos.push(buraco);
        }
    }
    celulas
}

/// Refaz as faces do grupo ativo que estão no plano `plano` (com a folga dele), pelas células do grafo de arestas do
/// plano.
///
/// Só se mexe nas células que têm vértice de `traco.tocados` no contorno ou num furo, e nas faces antigas que têm
/// vértice tocado no contorno. Célula dentro de uma face antiga herda dela (a de maior sobreposição, por triângulos);
/// célula vazia vira face só se tiver aresta do traço no contorno, com a orientação da face do plano (ou para cima, se
/// o plano é horizontal solto). Faces antigas tocadas que ficaram sem célula saem.
pub(crate) fn refazer_plano(m: &mut Model, plano: &Plano, traco: &Traco) -> anyhow::Result<()> {
    let Plano { p0, n, folga } = *plano;
    let g = m.active_group;
    let no_plano = |m: &Model, id: Id| (m.p(id) - p0).dot(n).abs() < folga;
    let celulas = celulas_do_plano(&arestas_do_grupo(m, g), plano);

    // 3. as faces antigas do plano e as tocadas: as que têm vértice mexido no contorno ou num furo, e as que contêm um
    // vértice mexido por dentro (um traço que corta a face por dentro, ou um círculo que sai dela)
    let tocados = &traco.tocados;
    let velhas: Vec<Id> = m
        .faces
        .iter()
        .filter(|(id, f)| {
            f.group == g
                && !f.outer.is_empty()
                && f.outer.iter().all(|x| no_plano(m, *x))
                && m.normal(**id).normalize_or_zero().dot(n).abs() > 0.5
        })
        .map(|(id, _)| *id)
        .collect();
    let caixas: HashMap<Id, (DVec3, DVec3)> = velhas
        .iter()
        .map(|id| (*id, caixa_de(&m.pts(&m.faces[id].outer))))
        .collect();
    let no_plano_tocados: Vec<DVec3> = tocados
        .iter()
        .map(|x| m.p(*x))
        .filter(|q| (*q - p0).dot(n).abs() < folga)
        .collect();
    let mut tocadas: BTreeSet<Id> = BTreeSet::new();
    for id in &velhas {
        let f = &m.faces[id];
        let no_contorno = f
            .outer
            .iter()
            .chain(f.holes.iter().flatten())
            .any(|x| tocados.contains(x));
        let (lo, hi) = caixas[id];
        let por_dentro = no_plano_tocados.iter().any(|q| {
            q.cmpge(lo - DVec3::splat(TOLERANCIA)).all()
                && q.cmple(hi + DVec3::splat(TOLERANCIA)).all()
                && m.contains(*id, *q)
        });
        if no_contorno || por_dentro {
            tocadas.insert(*id);
        }
    }
    let caixas_tocadas: Vec<(DVec3, DVec3)> = tocadas.iter().map(|id| caixas[id]).collect();

    // as células que pedem refazer: as com vértice mexido no contorno e as que caem numa face tocada
    let mut por_pai: BTreeMap<Id, Vec<usize>> = BTreeMap::new();
    let mut soltas: Vec<usize> = Vec::new();
    for (i, c) in celulas.iter().enumerate() {
        let no_contorno = c
            .fora
            .iter()
            .chain(c.furos.iter().flatten())
            .any(|x| tocados.contains(x));
        let (clo, chi) = caixa_de(&m.pts(&c.fora));
        let perto = caixas_tocadas.iter().any(|(lo, hi)| {
            clo.cmple(*hi + DVec3::splat(TOLERANCIA)).all()
                && lo.cmple(chi + DVec3::splat(TOLERANCIA)).all()
        });
        if !no_contorno && !perto {
            continue;
        }
        let hs: Vec<Vec<DVec3>> = c.furos.iter().map(|h| m.pts(h)).collect();
        let triangulos = geom::triangulate(&m.pts(&c.fora), &hs, n);
        let mut pesos: BTreeMap<Id, f64> = BTreeMap::new();
        for t in &triangulos {
            // amostra com pesos desiguais, e não o centro exato do triângulo (P1, etapa 2C, parte A). Numa caixa exata,
            // o centro de um triângulo da face pode cair em cima da diagonal que acabou de ser apagada (o centro de ABD
            // está sobre AC, num retângulo): nenhuma face antiga contém a amostra, a célula perde a dona e as duas
            // faces saem. Os pesos somam 1, então a amostra continua dentro do triângulo.
            let centro = t[0] * 0.3141 + t[1] * 0.3517 + t[2] * 0.3342;
            let area = geom::area(&t[..]);
            for id in &velhas {
                let (lo, hi) = caixas[id];
                if centro.cmplt(lo - DVec3::splat(TOLERANCIA)).any()
                    || centro.cmpgt(hi + DVec3::splat(TOLERANCIA)).any()
                {
                    continue;
                }
                if m.contains(*id, centro) {
                    *pesos.entry(*id).or_insert(0.0) += area;
                    break;
                }
            }
        }
        let pai = pesos
            .iter()
            .max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(a.0)))
            .map(|(id, _)| *id);
        match pai {
            Some(f) if tocadas.contains(&f) => por_pai.entry(f).or_default().push(i),
            // face que não é tocada: a célula não muda nada (a face fica como está)
            Some(_) => {}
            None => {
                if traco_tem_lado(&c.fora, &c.furos, traco) {
                    soltas.push(i);
                }
            }
        }
    }

    // a orientação das faces novas segue a do plano (a primeira face que está nele), ou é para cima, se horizontal
    let lado = velhas
        .first()
        .map(|f| m.normal(*f).normalize_or_zero().dot(n) < 0.0);
    let vira_solta = lado.unwrap_or(n.z < -0.999);

    // 4. as faces antigas: a de maior sobreposição fica com o id; célula sem face antiga vira face nova
    let sair: Vec<Id> = tocadas
        .iter()
        .filter(|id| !por_pai.contains_key(*id))
        .copied()
        .collect();
    for id in sair {
        m.faces.remove(&id);
    }
    for (pai, mut idx) in por_pai {
        idx.sort_by(|a, b| celulas[*b].area.total_cmp(&celulas[*a].area));
        let antiga = m.faces[&pai].clone();
        let vira = m.normal(pai).normalize_or_zero().dot(n) < 0.0;
        let conjunto = |l: &[Id]| l.iter().copied().collect::<BTreeSet<Id>>();
        let furos_antigos: BTreeSet<BTreeSet<Id>> =
            antiga.holes.iter().map(|h| conjunto(h)).collect();
        if idx.len() == 1
            && conjunto(&antiga.outer) == conjunto(&celulas[idx[0]].fora)
            && furos_antigos
                == celulas[idx[0]]
                    .furos
                    .iter()
                    .map(|h| conjunto(h))
                    .collect::<BTreeSet<_>>()
        {
            continue;
        }
        for (j, i) in idx.into_iter().enumerate() {
            let (outer, holes) = orientar(&celulas[i], vira);
            let nova = Face {
                outer,
                holes,
                uv: None,
                uv2: None,
                vcol: None,
                ..antiga.clone()
            };
            if j == 0 {
                m.faces.insert(pai, nova);
            } else {
                let id = proximo_id(m)?;
                m.faces.insert(id, nova);
            }
        }
    }
    for i in soltas {
        let (outer, holes) = orientar(&celulas[i], vira_solta);
        let id = proximo_id(m)?;
        m.faces.insert(
            id,
            Face {
                outer,
                holes,
                group: g,
                ..Default::default()
            },
        );
    }
    Ok(())
}

/// Um contorno de célula tem lado do traço?
fn traco_tem_lado(fora: &[Id], furos: &[Vec<Id>], traco: &Traco) -> bool {
    let ha = |l: &[Id]| {
        l.iter()
            .zip(l.iter().cycle().skip(1))
            .any(|(a, b)| traco.pares.contains(&chave(*a, *b)))
    };
    ha(fora) || furos.iter().any(|h| ha(h))
}

/// Contorno da célula, com a orientação pedida (`vira`: sentido contrário ao da célula).
fn orientar(c: &Celula, vira: bool) -> (Vec<Id>, Vec<Vec<Id>>) {
    let mut outer = c.fora.clone();
    let mut holes = c.furos.clone();
    if vira {
        outer.reverse();
        for h in holes.iter_mut() {
            h.reverse();
        }
    }
    (outer, holes)
}

#[cfg(test)]
mod testes_de_folga {
    //! A folga de plano de cada face: 2 µm na face plana, o desvio dela mais 2 µm, e teto no `PLANAR` do núcleo mais 2 µm.
    use super::*;
    use crate::desenho;
    use crate::seguro::ModeloLivre;

    /// Um quadrado de 0,6 m no piso, com o canto (0,6; 0,6) levantado `dz` metros.
    fn quadrado_torto(dz: f64) -> ModeloLivre {
        let mut m = ModeloLivre::novo();
        let p = |x: f64, y: f64| DVec3::new(x, y, 0.0);
        let cantos = [p(0.0, 0.0), p(0.6, 0.0), p(0.6, 0.6), p(0.0, 0.6)];
        for i in 0..4 {
            desenho::desenhar_linha(&mut m, None, cantos[i], cantos[(i + 1) % 4], None)
                .expect("lado");
        }
        m.operar(None, |modelo| {
            let canto = modelo
                .vertices
                .iter()
                .find(|(_, v)| v.p.distance(p(0.6, 0.6)) < 1e-9)
                .map(|(id, _)| *id)
                .expect("canto");
            modelo.vertices.get_mut(&canto).expect("canto").p.z += dz;
            Ok(())
        })
        .expect("levanta");
        m
    }

    fn folga_da_unica_face(m: &ModeloLivre) -> f64 {
        let id = *m.modelo().faces.keys().next().expect("uma face");
        folga_do_plano(m.modelo(), id)
    }

    #[test]
    fn face_plana_tem_2_micrometros() {
        let folga = folga_da_unica_face(&quadrado_torto(0.0));
        assert!((folga - 2e-6).abs() < 1e-12, "folga {folga}");
    }

    #[test]
    fn face_torta_ganha_o_desvio_do_plano_mais_2_micrometros() {
        // Canto levantado 5 µm: o desvio máximo dos vértices ao plano pelo primeiro (0; 0; 0) é 2,5 µm (a metade).
        let folga = folga_da_unica_face(&quadrado_torto(5e-6));
        assert!((folga - 4.5e-6).abs() < 1e-9, "folga {folga}");
    }

    #[test]
    fn desvio_acima_do_teto_do_nucleo_leva_so_o_teto() {
        // Canto levantado 30 µm: o desvio passa de 10 µm, e a folga para em PLANAR + 2 µm (12 µm).
        let folga = folga_da_unica_face(&quadrado_torto(3e-5));
        assert!((folga - 1.2e-5).abs() < 1e-9, "folga {folga}");
    }
}
