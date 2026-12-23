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

use std::collections::{BTreeMap, BTreeSet, HashMap};

use anyhow::anyhow;
use glam::{DVec2, DVec3};
use sketchcraft::geom;
use sketchcraft::model::{Edge, Face, Id, Model, Vertex, WELD};

/// Tolerância de ponto sobre aresta ou plano, em metros (1 µm, a do núcleo para arestas).
const TOLERANCIA: f64 = 1e-6;

/// Lado de uma célula da grade de busca, em metros.
const LADO_CELULA: f64 = 0.2;

/// Um item guardado na grade: um vértice ou uma aresta do grupo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Item {
    Vertice(Id),
    Aresta(Id),
}

type Celula3 = (i64, i64, i64);

fn celula_de(p: DVec3) -> Celula3 {
    (
        (p.x / LADO_CELULA).floor() as i64,
        (p.y / LADO_CELULA).floor() as i64,
        (p.z / LADO_CELULA).floor() as i64,
    )
}

/// Número de amostras de um trecho: uma a cada meia célula, com as pontas.
fn passos_do_trecho(p: DVec3, q: DVec3) -> usize {
    ((p.distance(q) / (LADO_CELULA / 2.0)).ceil() as usize).max(1)
}

/// Grade de busca de um grupo: cada célula guarda os vértices e as arestas que passam por ela.
///
/// Um trecho de `p` a `q` encontra toda aresta que corta, ou todo vértice que cai sobre ele, porque a aresta e o trecho
/// são amostrados a cada meia célula e a consulta olha as 27 células em volta de cada amostra. As entradas podem ficar
/// velhas (uma aresta partida some do modelo): quem consulta confere se o item ainda existe.
pub(crate) struct Grade {
    grupo: Option<Id>,
    celulas: HashMap<Celula3, Vec<Item>>,
}

impl Grade {
    /// A grade de todos os vértices e arestas do grupo `grupo`.
    fn do_grupo(m: &Model, grupo: Option<Id>) -> Grade {
        let mut grade = Grade {
            grupo,
            celulas: HashMap::new(),
        };
        for (&id, v) in &m.vertices {
            if v.group == grupo {
                grade.inserir_vertice(id, v.p);
            }
        }
        for (&id, e) in &m.edges {
            if e.group == grupo {
                grade.inserir_aresta(id, m.p(e.a), m.p(e.b));
            }
        }
        grade
    }

    fn inserir_vertice(&mut self, id: Id, p: DVec3) {
        self.celulas
            .entry(celula_de(p))
            .or_default()
            .push(Item::Vertice(id));
    }

    fn inserir_aresta(&mut self, id: Id, a: DVec3, b: DVec3) {
        let passos = passos_do_trecho(a, b);
        for k in 0..=passos {
            let c = celula_de(a.lerp(b, k as f64 / passos as f64));
            let lista = self.celulas.entry(c).or_default();
            if lista.last() != Some(&Item::Aresta(id)) {
                lista.push(Item::Aresta(id));
            }
        }
    }

    /// Os itens nas células em volta de um trecho de `p` a `q`, sem repetição e em ordem fixa.
    fn perto(&self, p: DVec3, q: DVec3) -> Vec<Item> {
        let passos = passos_do_trecho(p, q);
        let mut saida = Vec::new();
        for k in 0..=passos {
            let (x, y, z) = celula_de(p.lerp(q, k as f64 / passos as f64));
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

fn proximo_id(m: &mut Model) -> anyhow::Result<Id> {
    let id = m
        .next_id
        .checked_add(1)
        .ok_or_else(|| anyhow!("sem id livre no modelo"))?;
    m.next_id = id;
    Ok(id)
}

/// Onde o trecho `p`-`q` corta a reta `a`-`b` (as duas retas se cruzam a menos de 1 µm). Os extremos contam, e a
/// tolerância do paralelismo é relativa ao comprimento das duas: duas formas de cerca de 1 mm se cruzam.
pub(crate) fn cruzamento(p: DVec3, q: DVec3, a: DVec3, b: DVec3) -> Option<DVec3> {
    let (d1, d2, r) = (q - p, b - a, p - a);
    let (aa, ee, f, c, bb) = (d1.dot(d1), d2.dot(d2), d2.dot(r), d1.dot(r), d1.dot(d2));
    let den = aa * ee - bb * bb;
    if den <= 1e-14 * aa * ee {
        return None;
    }
    let t = (bb * f - c * ee) / den;
    let s = (bb * t + f) / ee;
    let (lt, ls) = (TOLERANCIA / aa.sqrt(), TOLERANCIA / ee.sqrt());
    if t < -lt || t > 1.0 + lt || s < -ls || s > 1.0 + ls {
        return None;
    }
    let x = p + d1 * t;
    (x.distance(a + d2 * s) < TOLERANCIA).then_some(x)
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
        let v = m.split_edge(e, p);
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
    let grupo = m.active_group;
    let mut grade = Grade::do_grupo(m, grupo);
    let n = pontos.len();
    let lados = if fecha { n } else { n - 1 };

    let mut cantos = Vec::with_capacity(n);
    for p in pontos {
        cantos.push(vertice_sobre(m, &mut grade, *p)?);
    }

    // cruzamentos: cada lado do traço contra as arestas do grupo que estão perto dele
    for i in 0..lados {
        let (p, q) = (pontos[i], pontos[(i + 1) % n]);
        let mut xs = Vec::new();
        for item in grade.perto(p, q) {
            let Item::Aresta(e) = item else { continue };
            let Some(ed) = m.edges.get(&e) else { continue };
            if let Some(x) = cruzamento(p, q, m.p(ed.a), m.p(ed.b)) {
                xs.push(x);
            }
        }
        for x in xs {
            vertice_sobre(m, &mut grade, x)?;
        }
    }

    // cada lado: vértices que caem sobre ele, em ordem, e as arestas entre eles
    let mut traco = Traco::default();
    for i in 0..lados {
        let (u, v) = (cantos[i], cantos[(i + 1) % n]);
        if u == v {
            continue;
        }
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
                if t > 1e-9 && t < 1.0 - 1e-9 && (p + ab * t).distance(vw.p) < TOLERANCIA {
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
            if aresta_entre(m, &grade, a, b).is_none() {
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
    Ok((traco, grade))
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
) -> Vec<(DVec3, DVec3)> {
    let g = grade.grupo;
    let mut saida: Vec<(DVec3, DVec3)> = contorno.into_iter().collect();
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
    let margem = DVec3::splat(TOLERANCIA);

    for (&id, f) in &m.faces {
        if f.group != g {
            continue;
        }
        let (flo, fhi) = caixa_de(&m.pts(&f.outer));
        if flo.cmpgt(hi + margem).any() || fhi.cmplt(lo - margem).any() {
            continue;
        }
        let nf = m.normal(id).normalize_or_zero();
        if nf == DVec3::ZERO {
            continue;
        }
        let p = m.p(f.outer[0]);
        let no_plano = |v: Id| (m.p(v) - p).dot(nf).abs() < TOLERANCIA;
        if traco
            .lados
            .iter()
            .any(|(a, b)| no_plano(*a) && no_plano(*b))
        {
            incluir_plano(&mut saida, p, nf);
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
                    incluir_plano(&mut saida, pa, n.normalize());
                }
            }
        }
    }
    saida
}

fn incluir_plano(saida: &mut Vec<(DVec3, DVec3)>, p: DVec3, n: DVec3) {
    let repetido = saida
        .iter()
        .any(|(p1, n1)| n1.dot(n).abs() > 1.0 - 1e-9 && (p - *p1).dot(*n1).abs() < TOLERANCIA);
    if !repetido {
        saida.push((p, n));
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
struct Celula {
    fora: Vec<Id>,
    furos: Vec<Vec<Id>>,
    area: f64,
    pol: Vec<DVec2>,
    /// Caixa envolvente de `pol`, para pular a célula antes do teste de ponto.
    caixa: (DVec2, DVec2),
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

/// Refaz as faces do grupo ativo que estão no plano (`p0`, `n`), pelas células do grafo de arestas do plano.
///
/// Só se mexe nas células que têm vértice de `traco.tocados` no contorno ou num furo, e nas faces antigas que têm
/// vértice tocado no contorno. Célula dentro de uma face antiga herda dela (a de maior sobreposição, por triângulos);
/// célula vazia vira face só se tiver aresta do traço no contorno, com a orientação da face do plano (ou para cima, se
/// o plano é horizontal solto). Faces antigas tocadas que ficaram sem célula saem.
pub(crate) fn refazer_plano(
    m: &mut Model,
    p0: DVec3,
    n: DVec3,
    traco: &Traco,
) -> anyhow::Result<()> {
    let g = m.active_group;
    let (u, v) = geom::basis(n);
    let no_plano = |m: &Model, id: Id| (m.p(id) - p0).dot(n).abs() < 2.0 * TOLERANCIA;
    let coord = |m: &Model, id: Id| {
        let x = m.p(id) - p0;
        DVec2::new(x.dot(u), x.dot(v))
    };

    // 1. o grafo do plano: as arestas do grupo com as duas pontas no plano
    let mut viz: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
    for e in m.edges.values() {
        if e.group == g && no_plano(m, e.a) && no_plano(m, e.b) {
            viz.entry(e.a).or_default().push(e.b);
            viz.entry(e.b).or_default().push(e.a);
        }
    }
    let mut pos: HashMap<Id, DVec2> = HashMap::new();
    for k in viz.keys() {
        pos.insert(*k, coord(m, *k));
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
        .filter(|q| (*q - p0).dot(n).abs() < 2.0 * TOLERANCIA)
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
            let centro = (t[0] + t[1] + t[2]) / 3.0;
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
