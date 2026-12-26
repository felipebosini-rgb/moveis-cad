//! Agrupar e desagrupar (etapa 2E, contrato 2E-6a): a conta de juntar peças num grupo do usuário e de desfazer um. A
//! tela fica no editor (sessão e painel); aqui só o modelo.
//!
//! Uma **unidade** é o que vira uma peça do grupo novo: as faces ligadas por vértice comum dentro do mesmo grupo de
//! origem, as arestas soltas ligadas a elas por vértice (em cadeia), e as soltas apoiadas numa face da unidade (ver
//! `transformar::apoiadas`). Uma linha solta sem face nenhuma também é uma unidade (de linhas).

use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::time::Duration;

use anyhow::anyhow;
use glam::DVec3;
use sketchcraft::clock::Instant;
use sketchcraft::deadline;
use sketchcraft::model::{Group, Id, Model};

use crate::alvos::AlvoRef;
use crate::celulas;
use crate::desenho::MENSAGEM_GRUPO_BLOQUEADO;
use crate::grupos::{Bloqueio, GruposDoUsuario, bloqueio_do_grupo, tirar_orfaos};
use crate::seguro::{ErroLivre, ModeloLivre};
use crate::transformar::{
    Separacao, apoiadas, arestas_soltas, caixa_inflada, caixas_cruzam, por_em_grupo_novo, raiz,
};

/// Por que não dá para agrupar. O `Display` são as frases do contrato.
#[derive(Debug, Clone, PartialEq)]
pub enum ErroAgrupar {
    /// Nada escolhido que vire peça (só linhas, só instâncias, ou nada).
    NadaEscolhido,
    /// O que foi escolhido já é um grupo do usuário inteiro.
    JaEGrupo,
    /// O grupo de origem, ou o de cima, está bloqueado.
    Bloqueado,
    /// Há uma peça bloqueada dentro do grupo pedido.
    PecaBloqueadaNoGrupo,
    /// Erro da porta (prazo, etc.), com a frase do `ErroLivre`.
    Livre(ErroLivre),
}

impl fmt::Display for ErroAgrupar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroAgrupar::NadaEscolhido => write!(f, "Escolha uma peça para agrupar."),
            ErroAgrupar::JaEGrupo => write!(f, "Já é um grupo."),
            ErroAgrupar::Bloqueado => write!(f, "{MENSAGEM_GRUPO_BLOQUEADO}"),
            ErroAgrupar::PecaBloqueadaNoGrupo => write!(f, "Há uma peça bloqueada no grupo."),
            ErroAgrupar::Livre(erro) => write!(f, "{erro}"),
        }
    }
}

impl std::error::Error for ErroAgrupar {}

/// O que `agrupar` fez: o id do grupo novo, as peças dele e as linhas soltas que foram junto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agrupado {
    pub grupo: u32,
    pub pecas: usize,
    pub linhas: usize,
}

/// Uma unidade (ver a documentação do módulo).
struct Unidade {
    /// Grupo de origem: o das faces e o das arestas soltas da unidade.
    grupo: Option<Id>,
    faces: Vec<Id>,
    /// Arestas soltas da unidade.
    soltas: Vec<Id>,
    /// Arestas que alguma face da unidade usa.
    de_face: Vec<Id>,
    vertices: BTreeSet<Id>,
}

/// As unidades do modelo, calculadas de uma vez só.
struct Mapa {
    unidades: Vec<Unidade>,
    da_face: HashMap<Id, usize>,
    da_aresta: HashMap<Id, usize>,
    do_vertice: HashMap<Id, Vec<usize>>,
}

fn junta(pai: &mut [usize], a: usize, b: usize) {
    let (ra, rb) = (raiz(pai, a), raiz(pai, b));
    pai[ra] = rb;
}

/// Junta o item `i` ao primeiro item que já tem esta chave (grupo, vértice).
fn une(
    pai: &mut [usize],
    dono: &mut HashMap<(Option<Id>, Id), usize>,
    chave: (Option<Id>, Id),
    i: usize,
) {
    match dono.get(&chave).copied() {
        Some(j) => junta(pai, i, j),
        None => {
            dono.insert(chave, i);
        }
    }
}

/// As unidades do modelo. Faces primeiro, depois as arestas soltas; a união é por (grupo, vértice) e por apoio.
fn unidades(m: &Model) -> Mapa {
    let faces: Vec<Id> = m.faces.keys().copied().collect();
    let soltas = arestas_soltas(m);
    let nf = faces.len();
    let total = nf + soltas.len();
    let mut pai: Vec<usize> = (0..total).collect();
    let mut dono: HashMap<(Option<Id>, Id), usize> = HashMap::new();
    let mut pares_de_face: HashMap<(Id, Id), usize> = HashMap::new();
    for (i, f) in faces.iter().enumerate() {
        deadline::poll();
        let face = &m.faces[f];
        for v in face.loops().flatten() {
            une(&mut pai, &mut dono, (face.group, *v), i);
        }
        for laco in face.loops() {
            for k in 0..laco.len() {
                let (a, b) = (laco[k], laco[(k + 1) % laco.len()]);
                pares_de_face.entry((a.min(b), a.max(b))).or_insert(i);
            }
        }
    }
    let mut pos_solta: HashMap<Id, usize> = HashMap::new();
    for (j, e) in soltas.iter().enumerate() {
        let i = nf + j;
        pos_solta.insert(*e, i);
        let Some(ed) = m.edges.get(e) else { continue };
        une(&mut pai, &mut dono, (ed.group, ed.a), i);
        une(&mut pai, &mut dono, (ed.group, ed.b), i);
    }
    let pos_face: HashMap<Id, usize> = faces.iter().enumerate().map(|(i, f)| (*f, i)).collect();
    for (e, f) in apoiadas(m, &soltas, &faces) {
        if let (Some(&i), Some(&j)) = (pos_solta.get(&e), pos_face.get(&f)) {
            junta(&mut pai, i, j);
        }
    }
    let mut da_raiz = vec![usize::MAX; total];
    let mut unidades: Vec<Unidade> = Vec::new();
    let mut da_item = vec![0usize; total];
    for (i, item) in da_item.iter_mut().enumerate() {
        let r = raiz(&mut pai, i);
        if da_raiz[r] == usize::MAX {
            da_raiz[r] = unidades.len();
            unidades.push(Unidade {
                grupo: None,
                faces: Vec::new(),
                soltas: Vec::new(),
                de_face: Vec::new(),
                vertices: BTreeSet::new(),
            });
        }
        *item = da_raiz[r];
    }
    for (i, f) in faces.iter().enumerate() {
        let face = &m.faces[f];
        let u = &mut unidades[da_item[i]];
        u.grupo = face.group;
        u.faces.push(*f);
        u.vertices.extend(face.loops().flatten().copied());
    }
    for (j, e) in soltas.iter().enumerate() {
        let Some(ed) = m.edges.get(e) else { continue };
        let u = &mut unidades[da_item[nf + j]];
        u.grupo = ed.group;
        u.soltas.push(*e);
        u.vertices.extend([ed.a, ed.b]);
    }
    let mut da_aresta: HashMap<Id, usize> = HashMap::new();
    for (id, ed) in &m.edges {
        if let Some(&i) = pares_de_face.get(&(ed.a.min(ed.b), ed.a.max(ed.b))) {
            let u = da_item[i];
            unidades[u].de_face.push(*id);
            da_aresta.insert(*id, u);
        }
    }
    for (j, e) in soltas.iter().enumerate() {
        da_aresta.insert(*e, da_item[nf + j]);
    }
    let da_face: HashMap<Id, usize> = faces
        .iter()
        .enumerate()
        .map(|(i, f)| (*f, da_item[i]))
        .collect();
    let mut do_vertice: HashMap<Id, Vec<usize>> = HashMap::new();
    for (k, u) in unidades.iter().enumerate() {
        for v in &u.vertices {
            do_vertice.entry(*v).or_default().push(k);
        }
    }
    Mapa {
        unidades,
        da_face,
        da_aresta,
        do_vertice,
    }
}

/// O que foi escolhido, já como unidades e como grupos filhos de cada `Grupo(a)`.
#[derive(Default)]
struct Escolhido {
    unidades: BTreeSet<usize>,
    /// Os grupos filhos diretos dos `Grupo(a)` pedidos: entram como estão.
    filhos: BTreeSet<Id>,
    /// Os `Grupo(a)` pedidos que existem (para conferir o bloqueio).
    grupos: BTreeSet<Id>,
    instancias: BTreeSet<Id>,
}

fn escolher(m: &Model, mapa: &Mapa, alvos: &[AlvoRef]) -> Escolhido {
    let mut e = Escolhido::default();
    for alvo in alvos {
        match *alvo {
            AlvoRef::Face(f) => {
                if let Some(&u) = mapa.da_face.get(&f) {
                    e.unidades.insert(u);
                }
            }
            AlvoRef::Aresta(a) => {
                if let Some(&u) = mapa.da_aresta.get(&a) {
                    e.unidades.insert(u);
                }
            }
            AlvoRef::Vertice(v) => {
                if let Some(us) = mapa.do_vertice.get(&v) {
                    e.unidades.extend(us.iter().copied());
                }
            }
            AlvoRef::Instancia(i) => {
                if m.instances.contains_key(&i) {
                    e.instancias.insert(i);
                }
            }
            AlvoRef::Grupo(a) => {
                if !m.groups.contains_key(&a) {
                    continue;
                }
                e.grupos.insert(a);
                e.filhos.extend(
                    m.groups
                        .iter()
                        .filter(|(_, g)| g.parent == Some(a))
                        .map(|(k, _)| *k),
                );
                e.instancias.extend(
                    m.instances
                        .iter()
                        .filter(|(_, i)| i.parent == Some(a))
                        .map(|(k, _)| *k),
                );
                // a geometria direta de `a`, dividida em unidades
                e.unidades.extend(
                    m.faces
                        .iter()
                        .filter(|(_, f)| f.group == Some(a))
                        .filter_map(|(k, _)| mapa.da_face.get(k).copied()),
                );
                e.unidades.extend(
                    m.edges
                        .iter()
                        .filter(|(_, ed)| ed.group == Some(a))
                        .filter_map(|(k, _)| mapa.da_aresta.get(k).copied()),
                );
            }
        }
    }
    e
}

/// Os grupos que têm geometria ou instância direta.
fn com_conteudo(m: &Model) -> BTreeSet<Id> {
    let mut s: BTreeSet<Id> = BTreeSet::new();
    s.extend(m.faces.values().filter_map(|f| f.group));
    s.extend(m.edges.values().filter_map(|e| e.group));
    s.extend(m.instances.values().filter_map(|i| i.parent));
    s
}

/// O que o agrupar precisa saber de cada grupo, contado uma vez só (sem percorrer o modelo por unidade).
struct Contagens {
    com_filho: BTreeSet<Id>,
    com_instancia: BTreeSet<Id>,
    faces: HashMap<Id, usize>,
    arestas: HashMap<Id, usize>,
}

impl Contagens {
    fn de(m: &Model) -> Self {
        let mut faces: HashMap<Id, usize> = HashMap::new();
        for f in m.faces.values() {
            if let Some(g) = f.group {
                *faces.entry(g).or_insert(0) += 1;
            }
        }
        let mut arestas: HashMap<Id, usize> = HashMap::new();
        for ed in m.edges.values() {
            if let Some(g) = ed.group {
                *arestas.entry(g).or_insert(0) += 1;
            }
        }
        Self {
            com_filho: m.groups.values().filter_map(|g| g.parent).collect(),
            com_instancia: m.instances.values().filter_map(|i| i.parent).collect(),
            faces,
            arestas,
        }
    }

    /// `Some(g)` se a unidade é o grupo `g` inteiro: sem grupo filho, sem instância, e toda a geometria dele. Então o
    /// próprio grupo vira a peça (mantém id e nome).
    fn e_inteiro(&self, m: &Model, u: &Unidade) -> Option<Id> {
        let g = u.grupo?;
        if !m.groups.contains_key(&g)
            || self.com_filho.contains(&g)
            || self.com_instancia.contains(&g)
        {
            return None;
        }
        let n_arestas = u.soltas.len() + u.de_face.len();
        let inteiro = self.faces.get(&g).copied().unwrap_or(0) == u.faces.len()
            && self.arestas.get(&g).copied().unwrap_or(0) == n_arestas
            && u.soltas
                .iter()
                .chain(u.de_face.iter())
                .all(|a| m.edges.get(a).is_some_and(|ed| ed.group == Some(g)));
        inteiro.then_some(g)
    }
}

fn pendurar_em(r: &mut Model, g: Id, pai: Id) -> anyhow::Result<()> {
    let grupo = r
        .groups
        .get_mut(&g)
        .ok_or_else(|| anyhow!("grupo {g} sumiu do modelo"))?;
    grupo.parent = Some(pai);
    Ok(())
}

/// O que `agrupar` vai fazer, já conferido (nada gravado ainda).
struct Plano {
    mapa: Mapa,
    e: Escolhido,
    /// Grupos de unidade que já são um grupo inteiro: só ganham um pai.
    pendurar: Vec<Id>,
    /// Unidades que viram grupo novo.
    novos: Vec<usize>,
    /// Grupos de onde saíram peças: se ficarem vazios, saem junto.
    origens: BTreeSet<Id>,
    pecas: usize,
    linhas: usize,
}

/// Os grupos cuja subárvore tem geometria ou instância direta. Sobe de cada grupo com conteúdo até a raiz, uma vez.
fn com_conteudo_na_subarvore(m: &Model) -> BTreeSet<Id> {
    let mut s: BTreeSet<Id> = BTreeSet::new();
    for g in com_conteudo(m) {
        let mut atual = Some(g);
        while let Some(x) = atual {
            // já marcado: os grupos de cima também estão
            if !s.insert(x) {
                break;
            }
            atual = m.groups.get(&x).and_then(|grupo| grupo.parent);
        }
    }
    s
}

/// A conta do `agrupar`: o que entra, o que é recusado e as contagens. Não muda o modelo.
fn planejar(modelo: &Model, alvos: &[AlvoRef]) -> Result<Plano, ErroAgrupar> {
    let mapa = unidades(modelo);
    let mut e = escolher(modelo, &mapa, alvos);
    // o que já veio por um `Grupo` não conta de novo: sai o que está dentro de um filho pedido, e um filho que está
    // dentro de outro filho pedido. Uma passada só (`subtrees`), não uma por filho.
    let raizes: Vec<Id> = e.filhos.iter().copied().collect();
    let dentro = modelo.subtrees(&raizes);
    let dos_filhos: Vec<Id> = modelo
        .groups
        .iter()
        .filter(|(_, g)| g.parent.is_some_and(|p| e.filhos.contains(&p)))
        .map(|(k, _)| *k)
        .collect();
    let abaixo_de_outro = modelo.subtrees(&dos_filhos);
    e.unidades
        .retain(|u| !mapa.unidades[*u].grupo.is_some_and(|g| dentro.contains(&g)));
    e.instancias.retain(|i| {
        !modelo
            .instances
            .get(i)
            .and_then(|x| x.parent)
            .is_some_and(|p| dentro.contains(&p))
    });
    e.filhos.retain(|c| !abaixo_de_outro.contains(c));

    // 1. nada que vire peça (só linhas, só instâncias, ou vazio)
    let com_face = e
        .unidades
        .iter()
        .any(|u| !mapa.unidades[*u].faces.is_empty());
    if !com_face && e.filhos.is_empty() {
        return Err(ErroAgrupar::NadaEscolhido);
    }

    // 2. bloqueio
    for a in &e.grupos {
        match bloqueio_do_grupo(modelo, *a) {
            Some(Bloqueio::Grupo) => return Err(ErroAgrupar::Bloqueado),
            Some(Bloqueio::PecaDentro) => return Err(ErroAgrupar::PecaBloqueadaNoGrupo),
            None => {}
        }
    }
    for u in &e.unidades {
        if modelo.locked_by(mapa.unidades[*u].grupo).is_some() {
            return Err(ErroAgrupar::Bloqueado);
        }
    }
    for i in &e.instancias {
        let bloqueada = modelo.instances.get(i).is_some_and(|inst| {
            modelo.locked_by(inst.parent).is_some() || modelo.tag_locked(&inst.tag)
        });
        if bloqueada {
            return Err(ErroAgrupar::Bloqueado);
        }
    }

    // 3. o que entra é tudo o que há num só grupo do usuário de cima, e nada de fora
    let mut faces_in: BTreeSet<Id> = BTreeSet::new();
    let mut arestas_in: BTreeSet<Id> = BTreeSet::new();
    let mut inst_in: BTreeSet<Id> = e.instancias.clone();
    for u in &e.unidades {
        let un = &mapa.unidades[*u];
        faces_in.extend(un.faces.iter().copied());
        arestas_in.extend(un.soltas.iter().chain(un.de_face.iter()).copied());
    }
    for (k, f) in &modelo.faces {
        if f.group.is_some_and(|g| dentro.contains(&g)) {
            faces_in.insert(*k);
        }
    }
    for (k, ed) in &modelo.edges {
        if ed.group.is_some_and(|g| dentro.contains(&g)) {
            arestas_in.insert(*k);
        }
    }
    for (k, i) in &modelo.instances {
        if i.parent.is_some_and(|p| dentro.contains(&p)) {
            inst_in.insert(*k);
        }
    }
    let grupos_do_usuario = GruposDoUsuario::de_modelo(modelo);
    // o grupo de cima se acha por face, por aresta ou por instância: um P só com linhas, ou só com instâncias, também conta
    let de_p = faces_in
        .iter()
        .filter_map(|f| modelo.faces.get(f).and_then(|face| face.group))
        .chain(
            arestas_in
                .iter()
                .filter_map(|a| modelo.edges.get(a).and_then(|ed| ed.group)),
        )
        .chain(
            inst_in
                .iter()
                .filter_map(|i| modelo.instances.get(i).and_then(|x| x.parent)),
        )
        .find_map(|g| grupos_do_usuario.de_cima(Some(g)));
    if let Some(p) = de_p {
        let dentro_p = modelo.subtree(p);
        let faces_p: BTreeSet<Id> = modelo
            .faces
            .iter()
            .filter(|(_, f)| f.group.is_some_and(|g| dentro_p.contains(&g)))
            .map(|(k, _)| *k)
            .collect();
        let arestas_p: BTreeSet<Id> = modelo
            .edges
            .iter()
            .filter(|(_, ed)| ed.group.is_some_and(|g| dentro_p.contains(&g)))
            .map(|(k, _)| *k)
            .collect();
        let inst_p: BTreeSet<Id> = modelo
            .instances
            .iter()
            .filter(|(_, i)| i.parent.is_some_and(|x| dentro_p.contains(&x)))
            .map(|(k, _)| *k)
            .collect();
        if faces_p == faces_in && arestas_p == arestas_in && inst_p == inst_in {
            return Err(ErroAgrupar::JaEGrupo);
        }
    }

    // contagens para a gravação (a partir do que foi escolhido, antes de mexer)
    let com = com_conteudo_na_subarvore(modelo);
    let filhos_com_algo = e.filhos.iter().filter(|c| com.contains(*c)).count();
    let pecas = e.unidades.len() + filhos_com_algo + e.instancias.len();
    let linhas: usize = e
        .unidades
        .iter()
        .map(|u| &mapa.unidades[*u])
        .filter(|un| !un.faces.is_empty())
        .map(|un| un.soltas.len())
        .sum();
    let contagens = Contagens::de(modelo);
    let mut pendurar: Vec<Id> = Vec::new();
    let mut novos: Vec<usize> = Vec::new();
    for u in &e.unidades {
        match contagens.e_inteiro(modelo, &mapa.unidades[*u]) {
            Some(g) => pendurar.push(g),
            None => novos.push(*u),
        }
    }
    let mut origens: BTreeSet<Id> = BTreeSet::new();
    origens.extend(novos.iter().filter_map(|u| mapa.unidades[*u].grupo));
    origens.extend(
        e.instancias
            .iter()
            .filter_map(|i| modelo.instances.get(i).and_then(|x| x.parent)),
    );
    Ok(Plano {
        mapa,
        e,
        pendurar,
        novos,
        origens,
        pecas,
        linhas,
    })
}

/// Junta as peças escolhidas num grupo do usuário novo (ver a documentação do módulo). Recusa, sem mudar nada, o que não
/// é peça, o que está bloqueado e o que já é um grupo inteiro. A conta roda dentro da porta (`operar`), com o prazo; a
/// gravação é o mesmo passo.
pub fn agrupar(
    m: &mut ModeloLivre,
    alvos: &[AlvoRef],
    prazo: Option<Duration>,
) -> Result<Agrupado, ErroAgrupar> {
    let mut recusa: Option<ErroAgrupar> = None;
    let feito = m.operar(prazo, |r| {
        let plano = match planejar(r, alvos) {
            Ok(p) => p,
            Err(erro) => {
                recusa = Some(erro);
                return Err(anyhow!("agrupar recusado antes de mudar nada"));
            }
        };
        let Plano {
            mapa,
            e,
            pendurar,
            novos,
            origens,
            pecas,
            linhas,
        } = plano;
        let pai = celulas::proximo_id(r)?;
        r.groups.insert(
            pai,
            Group {
                name: "Grupo".to_string(),
                ..Default::default()
            },
        );
        for g in &pendurar {
            deadline::poll();
            pendurar_em(r, *g, pai)?;
        }
        for u in &novos {
            deadline::poll();
            let un = &mapa.unidades[*u];
            let sep = Separacao {
                faces: un.faces.clone(),
                vertices: un.vertices.clone(),
                arestas: un.soltas.clone(),
                origem: un.grupo,
            };
            let novo = por_em_grupo_novo(r, &sep)?;
            pendurar_em(r, novo, pai)?;
        }
        for c in &e.filhos {
            pendurar_em(r, *c, pai)?;
        }
        for i in &e.instancias {
            let inst = r
                .instances
                .get_mut(i)
                .ok_or_else(|| anyhow!("instância {i} sumiu do modelo"))?;
            inst.parent = Some(pai);
        }
        // grupo de origem que ficou sem geometria, sem instância e sem filho sai junto; antes do `tirar_orfaos`, que
        // pode tirar o grupo de cima dele
        let ocupados: BTreeSet<Id> = r
            .faces
            .values()
            .filter_map(|f| f.group)
            .chain(r.edges.values().filter_map(|x| x.group))
            .chain(r.instances.values().filter_map(|i| i.parent))
            .chain(r.groups.values().filter_map(|g| g.parent))
            .collect();
        for g in &origens {
            if !ocupados.contains(g) {
                r.groups.remove(g);
                if r.active_group == Some(*g) {
                    r.active_group = None;
                }
            }
        }
        tirar_orfaos(r);
        Ok((pai, pecas, linhas))
    });
    if let Some(erro) = recusa {
        return Err(erro);
    }
    let (grupo, pecas, linhas) = feito.map_err(ErroAgrupar::Livre)?;
    Ok(Agrupado {
        grupo,
        pecas,
        linhas,
    })
}

/// Por que não dá para desagrupar. O `Display` são as frases do contrato.
#[derive(Debug, Clone, PartialEq)]
pub enum ErroDesagrupar {
    /// Nenhum id escolhido é um grupo do usuário.
    NadaEscolhido,
    /// Um dos grupos, ou um grupo acima dele, está bloqueado.
    Bloqueado,
    /// Há uma peça bloqueada dentro de um dos grupos.
    PecaBloqueadaNoGrupo,
    /// Erro da porta (prazo, etc.), com a frase do `ErroLivre`.
    Livre(ErroLivre),
}

impl fmt::Display for ErroDesagrupar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDesagrupar::NadaEscolhido => write!(f, "Escolha um grupo para desagrupar."),
            ErroDesagrupar::Bloqueado => write!(f, "{MENSAGEM_GRUPO_BLOQUEADO}"),
            ErroDesagrupar::PecaBloqueadaNoGrupo => write!(f, "Há uma peça bloqueada no grupo."),
            ErroDesagrupar::Livre(erro) => write!(f, "{erro}"),
        }
    }
}

impl std::error::Error for ErroDesagrupar {}

/// O que `desagrupar` fez: quantos grupos do usuário saíram, e quantas peças ficaram como grupo porque encostam em outra
/// peça ou em geometria de fora (as que não encostam voltam a solto).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Desagrupado {
    pub grupos: usize,
    pub separadas: usize,
}

/// Os pontos (posições) de cada grupo, pelas faces e arestas que lhe pertencem. Uma passada só.
fn pontos_por_grupo(m: &Model) -> HashMap<Id, Vec<DVec3>> {
    let mut pontos: HashMap<Id, Vec<DVec3>> = HashMap::new();
    for f in m.faces.values() {
        let Some(g) = f.group else { continue };
        let entrada = pontos.entry(g).or_default();
        entrada.extend(
            f.loops()
                .flatten()
                .filter_map(|v| m.vertices.get(v))
                .map(|x| x.p),
        );
    }
    for ed in m.edges.values() {
        let Some(g) = ed.group else { continue };
        let entrada = pontos.entry(g).or_default();
        entrada.extend(
            [ed.a, ed.b]
                .iter()
                .filter_map(|v| m.vertices.get(v))
                .map(|x| x.p),
        );
    }
    pontos
}

/// As caixas (infladas) das peças soltas: fora de `candidatos` (os grupos que podem ser soltos). Cada grupo de faces ligado
/// por vértice é uma peça; cada aresta solta, outra. Inclui grupos automáticos e outros grupos do usuário: se a peça
/// encosta neles, ela continua grupo.
fn obstaculos(m: &Model, candidatos: &BTreeSet<Id>) -> Vec<(DVec3, DVec3)> {
    let fora = |g: Option<Id>| !g.is_some_and(|x| candidatos.contains(&x));
    let faces: Vec<Id> = m
        .faces
        .iter()
        .filter(|(_, f)| fora(f.group))
        .map(|(k, _)| *k)
        .collect();
    let mut pai: Vec<usize> = (0..faces.len()).collect();
    let mut dono: HashMap<(Option<Id>, Id), usize> = HashMap::new();
    for (i, f) in faces.iter().enumerate() {
        deadline::poll();
        let face = &m.faces[f];
        for v in face.loops().flatten() {
            une(&mut pai, &mut dono, (face.group, *v), i);
        }
    }
    let mut pontos: Vec<Vec<DVec3>> = vec![Vec::new(); faces.len()];
    for (i, f) in faces.iter().enumerate() {
        let r = raiz(&mut pai, i);
        let face = &m.faces[f];
        pontos[r].extend(
            face.loops()
                .flatten()
                .filter_map(|v| m.vertices.get(v))
                .map(|x| x.p),
        );
    }
    let mut caixas: Vec<(DVec3, DVec3)> = pontos
        .iter()
        .filter(|p| !p.is_empty())
        .map(|p| caixa_inflada(p))
        .collect();
    for e in arestas_soltas(m) {
        let Some(ed) = m.edges.get(&e) else { continue };
        if !fora(ed.group) {
            continue;
        }
        let (Some(a), Some(b)) = (m.vertices.get(&ed.a), m.vertices.get(&ed.b)) else {
            continue;
        };
        caixas.push(caixa_inflada(&[a.p, b.p]));
    }
    caixas
}

/// Tira estes grupos de uma vez: a geometria e as instâncias deles passam a solto (ou ao nível de cima, se o pai não
/// sai), e os grupos filhos deles sobem para o solto. Uma passada por coleção, sem o `ungroup` do núcleo (que percorre
/// o modelo a cada grupo).
fn tirar_para_fora(r: &mut Model, sai: &BTreeSet<Id>) {
    for f in r.faces.values_mut() {
        if f.group.is_some_and(|g| sai.contains(&g)) {
            f.group = None;
        }
    }
    for e in r.edges.values_mut() {
        if e.group.is_some_and(|g| sai.contains(&g)) {
            e.group = None;
        }
    }
    for v in r.vertices.values_mut() {
        if v.group.is_some_and(|g| sai.contains(&g)) {
            v.group = None;
        }
    }
    for i in r.instances.values_mut() {
        if i.parent.is_some_and(|p| sai.contains(&p)) {
            i.parent = None;
        }
    }
    for g in r.groups.values_mut() {
        if g.parent.is_some_and(|p| sai.contains(&p)) {
            g.parent = None;
        }
    }
    for g in sai {
        r.groups.remove(g);
    }
    if r.active_group.is_some_and(|g| sai.contains(&g)) {
        r.active_group = None;
    }
}

/// Desfaz grupos do usuário (ver a documentação do módulo). Só valem os ids de grupo do usuário de cima; recusa, sem
/// mudar nada, o que está bloqueado. Tudo num só passo da porta (`operar`).
/// Uma peça só volta a solta se não encosta em nada que fique de fora dos grupos desfeitos: nem em outra peça
/// candidata, nem em peça solta, nem em geometria de outro grupo (automático ou do usuário), agrupada ou não. Quem
/// encosta fica como grupo próprio e conta em `separadas`.
pub fn desagrupar(
    m: &mut ModeloLivre,
    grupos: &[u32],
    prazo: Option<Duration>,
) -> Result<Desagrupado, ErroDesagrupar> {
    let modelo = m.modelo();
    let de_usuario = GruposDoUsuario::de_modelo(modelo);
    let ps: BTreeSet<Id> = grupos
        .iter()
        .copied()
        .filter(|g| de_usuario.grupo(*g).is_some())
        .collect();
    if ps.is_empty() {
        return Err(ErroDesagrupar::NadaEscolhido);
    }
    for p in &ps {
        match bloqueio_do_grupo(modelo, *p) {
            Some(Bloqueio::Grupo) => return Err(ErroDesagrupar::Bloqueado),
            Some(Bloqueio::PecaDentro) => return Err(ErroDesagrupar::PecaBloqueadaNoGrupo),
            None => {}
        }
    }
    let feito = m.operar(prazo, |r| {
        // 1. a geometria direta de cada P vai para um grupo filho dele: daí em diante é um filho como os outros
        for p in &ps {
            let faces: Vec<Id> = r
                .faces
                .iter()
                .filter(|(_, f)| f.group == Some(*p))
                .map(|(k, _)| *k)
                .collect();
            let arestas: Vec<Id> = r
                .edges
                .iter()
                .filter(|(_, e)| e.group == Some(*p))
                .map(|(k, _)| *k)
                .collect();
            if faces.is_empty() && arestas.is_empty() {
                continue;
            }
            let vertices: BTreeSet<Id> = r
                .vertices
                .iter()
                .filter(|(_, v)| v.group == Some(*p))
                .map(|(k, _)| *k)
                .collect();
            let sep = Separacao {
                faces,
                vertices,
                arestas,
                origem: Some(*p),
            };
            por_em_grupo_novo(r, &sep)?;
        }

        // 1b. herança: um filho direto sem etiqueta pega a de P, e um filho de P oculto fica oculto
        let herdam: Vec<(Id, Option<String>, bool)> = r
            .groups
            .iter()
            .filter_map(|(k, g)| g.parent.filter(|p| ps.contains(p)).map(|p| (*k, p)))
            .filter_map(|(k, p)| r.groups.get(&p).map(|pai| (k, pai.tag.clone(), pai.hidden)))
            .collect();
        for (k, etiqueta, oculto) in herdam {
            if let Some(g) = r.groups.get_mut(&k) {
                if g.tag.is_none() {
                    g.tag = etiqueta;
                }
                g.hidden |= oculto;
            }
        }

        // 2. candidatos a soltar: filho direto de P, sem filho, sem instância, sem ocultar, sem etiqueta, com geometria,
        // e cujo P também não está oculto nem tem etiqueta
        let com_filho: BTreeSet<Id> = r.groups.values().filter_map(|g| g.parent).collect();
        let com_instancia: BTreeSet<Id> = r.instances.values().filter_map(|i| i.parent).collect();
        let com_geo: BTreeSet<Id> = r
            .faces
            .values()
            .filter_map(|f| f.group)
            .chain(r.edges.values().filter_map(|e| e.group))
            .collect();
        let mut candidatos: Vec<Id> = Vec::new();
        for p in &ps {
            let Some(pai) = r.groups.get(p) else { continue };
            if pai.hidden || pai.tag.is_some() {
                continue;
            }
            for (k, g) in &r.groups {
                let pode = g.parent == Some(*p)
                    && !g.hidden
                    && g.tag.is_none()
                    && !com_filho.contains(k)
                    && !com_instancia.contains(k)
                    && com_geo.contains(k);
                if pode {
                    candidatos.push(*k);
                }
            }
        }

        // 3. encosta: a caixa inflada de cada candidato cruza a de outro candidato ou a de uma geometria que fica fora dos
        // grupos desfeitos (`obstaculos`: solta, de grupo automático ou de outro grupo do usuário). Os dois lados de um
        // encosto ficam como grupo, então a comparação é simétrica. Ordenado por x, para não testar todos os pares.
        let pontos = pontos_por_grupo(r);
        let mut caixas: Vec<(Id, (DVec3, DVec3))> = candidatos
            .iter()
            .filter_map(|k| pontos.get(k).map(|v| (*k, caixa_inflada(v))))
            .collect();
        caixas.sort_by(|a, b| a.1.0.x.total_cmp(&b.1.0.x));
        let mut encosta: BTreeSet<Id> = BTreeSet::new();
        for i in 0..caixas.len() {
            deadline::poll();
            for j in i + 1..caixas.len() {
                if caixas[j].1.0.x > caixas[i].1.1.x {
                    break;
                }
                if caixas_cruzam(caixas[i].1, caixas[j].1) {
                    encosta.insert(caixas[i].0);
                    encosta.insert(caixas[j].0);
                }
            }
        }
        let cands: BTreeSet<Id> = candidatos.iter().copied().collect();
        let mut solta = obstaculos(r, &cands);
        solta.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
        for (k, (lo, hi)) in &caixas {
            for o in &solta {
                if o.0.x > hi.x {
                    break;
                }
                if caixas_cruzam((*lo, *hi), *o) {
                    encosta.insert(*k);
                    break;
                }
            }
        }
        let separadas = caixas.iter().filter(|(k, _)| encosta.contains(k)).count();

        // 4. sai o P, e o candidato que não encosta em nada; 5. a classe dos ids que saíram
        let mut sai: BTreeSet<Id> = ps.clone();
        sai.extend(
            caixas
                .iter()
                .map(|(k, _)| *k)
                .filter(|k| !encosta.contains(k)),
        );
        tirar_para_fora(r, &sai);
        tirar_orfaos(r);
        Ok(separadas)
    });
    let separadas = feito.map_err(ErroDesagrupar::Livre)?;
    Ok(Desagrupado {
        grupos: ps.len(),
        separadas,
    })
}

/// O que `tirar_do_grupo` fez: quantas peças saíram do grupo P e quantas ficaram como grupo porque encostam em outra peça
/// ou em geometria de fora (como em `Desagrupado`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tirado {
    pub pecas: usize,
    pub separadas: usize,
}

/// O prazo conta do começo da operação, um só para tudo: cada conta recebe o que resta. Acabou: `PrazoEstourado`, como a
/// porta dá (a mesma regra do `resta` do `juntar.rs`, que é privado de lá).
fn resta_do_prazo(prazo: Option<Duration>, inicio: Instant) -> Result<Option<Duration>, ErroLivre> {
    let Some(total) = prazo else {
        return Ok(None);
    };
    let gasto = inicio.elapsed();
    if gasto >= total {
        return Err(ErroLivre::PrazoEstourado);
    }
    Ok(Some(total - gasto))
}

/// Se o alvo é de `p` (grupo do usuário de cima). Vértice só é de `p` se todas as unidades que o usam são de `p`: um
/// vértice que também toca geometria de fora não entra.
fn alvo_e_de(m: &Model, mapa: &Mapa, de_usuario: &GruposDoUsuario, p: Id, alvo: &AlvoRef) -> bool {
    let de = |g: Option<Id>| de_usuario.de_cima(g) == Some(p);
    match *alvo {
        AlvoRef::Face(f) => de(m.faces.get(&f).and_then(|x| x.group)),
        AlvoRef::Aresta(a) => mapa
            .da_aresta
            .get(&a)
            .is_some_and(|u| de(mapa.unidades[*u].grupo)),
        AlvoRef::Vertice(v) => mapa
            .do_vertice
            .get(&v)
            .is_some_and(|us| !us.is_empty() && us.iter().all(|u| de(mapa.unidades[*u].grupo))),
        AlvoRef::Instancia(i) => de(m.instances.get(&i).and_then(|x| x.parent)),
        AlvoRef::Grupo(a) => de(m.groups.contains_key(&a).then_some(a)),
    }
}

/// A etiqueta e o oculto que uma peça tirada de `p` leva: os do grupo `g` de origem e, sem etiqueta própria, os do
/// ancestral mais próximo que tem, subindo até `p` (que entra). Oculto se algum deles, até `p`, é oculto.
fn de_cima_ate(m: &Model, g: Id, p: Id) -> (Option<String>, bool) {
    let mut tag: Option<String> = None;
    let mut oculto = false;
    let mut atual = Some(g);
    while let Some(x) = atual {
        let Some(grupo) = m.groups.get(&x) else {
            break;
        };
        if tag.is_none() {
            tag = grupo.tag.clone();
        }
        oculto |= grupo.hidden;
        if x == p {
            break;
        }
        atual = grupo.parent;
    }
    (tag, oculto)
}

/// Depois de `agrupar`, cada peça que ficou filha do grupo provisório `pai` leva a etiqueta e o oculto de `de_cima_ate`,
/// pela origem: o próprio grupo, se já existia (grupo inteiro), ou o grupo de origem da face ou da aresta que hoje está
/// nela. `antes` é o modelo de antes de `agrupar`, com os mesmos ids.
fn levar_do_ancestral(r: &mut Model, antes: &Model, pai: Id, p: Id) {
    let filhos: BTreeSet<Id> = r
        .groups
        .iter()
        .filter(|(_, g)| g.parent == Some(pai))
        .map(|(k, _)| *k)
        .collect();
    let mut origem: HashMap<Id, Id> = HashMap::new();
    for (k, f) in &r.faces {
        let Some(c) = f.group.filter(|c| filhos.contains(c)) else {
            continue;
        };
        if let Some(o) = antes.faces.get(k).and_then(|x| x.group) {
            origem.entry(c).or_insert(o);
        }
    }
    for (k, ed) in &r.edges {
        let Some(c) = ed.group.filter(|c| filhos.contains(c)) else {
            continue;
        };
        if let Some(o) = antes.edges.get(k).and_then(|x| x.group) {
            origem.entry(c).or_insert(o);
        }
    }
    let ajustes: Vec<(Id, Option<String>, bool)> = filhos
        .iter()
        .filter_map(|c| {
            let o = if antes.groups.contains_key(c) {
                Some(*c)
            } else {
                origem.get(c).copied()
            }?;
            let (tag, oculto) = de_cima_ate(antes, o, p);
            Some((*c, tag, oculto))
        })
        .collect();
    for (c, tag, oculto) in ajustes {
        if let Some(g) = r.groups.get_mut(&c) {
            if g.tag.is_none() {
                g.tag = tag;
            }
            g.hidden |= oculto;
        }
    }
}

/// Tira do grupo do usuário `p` só as peças escolhidas (os `alvos` que são de `p`); o resto de `p` fica como estava. Cada
/// peça tirada vira solta, ou grupo próprio se encosta em outra peça ou em geometria de fora (regra de `desagrupar`). Se
/// as escolhidas são o grupo inteiro, desfaz `p`. Recusa, sem mudar nada, o que `agrupar` e `desagrupar` recusam. Tudo
/// sai numa cópia, e só no fim o modelo recebe a cópia.
pub fn tirar_do_grupo(
    m: &mut ModeloLivre,
    p: u32,
    alvos: &[AlvoRef],
    prazo: Option<Duration>,
) -> Result<Tirado, ErroDesagrupar> {
    let inicio = Instant::now();
    let resta = || resta_do_prazo(prazo, inicio).map_err(ErroDesagrupar::Livre);
    let modelo = m.modelo();
    let de_usuario = GruposDoUsuario::de_modelo(modelo);
    let Some(grupo_p) = de_usuario.grupo(p) else {
        return Err(ErroDesagrupar::NadaEscolhido);
    };
    let pecas_de_p = grupo_p.numero_de_pecas();
    let Some(g_p) = modelo.groups.get(&p) else {
        return Err(ErroDesagrupar::NadaEscolhido);
    };
    let (etiqueta, oculto) = (g_p.tag.clone(), g_p.hidden);
    // o mapa de unidades só é montado quando há vértice ou aresta entre os alvos: só eles o leem
    let mapa = if alvos
        .iter()
        .any(|a| matches!(a, AlvoRef::Vertice(_) | AlvoRef::Aresta(_)))
    {
        unidades(modelo)
    } else {
        Mapa {
            unidades: Vec::new(),
            da_face: HashMap::new(),
            da_aresta: HashMap::new(),
            do_vertice: HashMap::new(),
        }
    };
    let dentro: Vec<AlvoRef> = alvos
        .iter()
        .filter(|a| alvo_e_de(modelo, &mapa, &de_usuario, p, a))
        .copied()
        .collect();
    if dentro.is_empty() {
        return Err(ErroDesagrupar::NadaEscolhido);
    }
    let mut copia = m.clone();
    let (pecas, separadas) = match agrupar(&mut copia, &dentro, resta()?) {
        Ok(a) => {
            // o grupo provisório herda a etiqueta e o oculto de P, para a peça tirada seguir as regras de P
            if etiqueta.is_some() || oculto {
                copia
                    .operar(resta()?, |r| {
                        let g = r
                            .groups
                            .get_mut(&a.grupo)
                            .ok_or_else(|| anyhow!("grupo {} sumiu do modelo", a.grupo))?;
                        g.tag = etiqueta;
                        g.hidden = oculto;
                        Ok(())
                    })
                    .map_err(ErroDesagrupar::Livre)?;
            }
            // cada peça tirada leva a etiqueta e o oculto do ancestral mais próximo, até P
            copia
                .operar(resta()?, |r| {
                    levar_do_ancestral(r, modelo, a.grupo, p);
                    Ok(())
                })
                .map_err(ErroDesagrupar::Livre)?;
            let des = desagrupar(&mut copia, &[a.grupo], resta()?)?;
            (a.pecas, des.separadas)
        }
        Err(ErroAgrupar::JaEGrupo) => {
            // as escolhidas são o grupo inteiro: desfaz P de uma vez
            let des = desagrupar(&mut copia, &[p], resta()?)?;
            (pecas_de_p, des.separadas)
        }
        Err(ErroAgrupar::NadaEscolhido) => return Err(ErroDesagrupar::NadaEscolhido),
        // o bloqueio de uma peça dentro de P é a frase da peça, a menos que o próprio P esteja bloqueado
        Err(ErroAgrupar::Bloqueado) => {
            return Err(
                if matches!(bloqueio_do_grupo(modelo, p), Some(Bloqueio::Grupo)) {
                    ErroDesagrupar::Bloqueado
                } else {
                    ErroDesagrupar::PecaBloqueadaNoGrupo
                },
            );
        }
        Err(ErroAgrupar::PecaBloqueadaNoGrupo) => {
            return Err(ErroDesagrupar::PecaBloqueadaNoGrupo);
        }
        Err(ErroAgrupar::Livre(e)) => return Err(ErroDesagrupar::Livre(e)),
    };
    *m = copia;
    Ok(Tirado { pecas, separadas })
}
