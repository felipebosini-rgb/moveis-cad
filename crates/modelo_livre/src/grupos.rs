//! Grupos do usuário no modelo livre (etapa 2E, G1): de que grupo do usuário é cada alvo, o que há dentro de um grupo,
//! a escolha que respeita o grupo aberto, o apagar de um grupo inteiro e a limpeza dos grupos que ficaram vazios.
//! Nada de tela aqui: o editor (painel e sessão) é quem usa isto.
//!
//! - **Grupo do usuário**: grupo do núcleo com pelo menos um grupo filho (`Group.parent`). Grupo sem filho é peça
//!   (automático), e não entra aqui.
//! - **P**: um grupo do usuário de cima, o que não está dentro de outro grupo do usuário. Só P entra na tabela.
//! - **Peças de P**: os grupos abaixo de P, em qualquer nível, com geometria própria (face ou aresta), e o próprio P se
//!   tiver geometria direta. Oculto conta.
//!
//! Tudo em metros, no sistema do objeto. Os ids são os do núcleo.

use std::collections::{BTreeMap, BTreeSet};

use glam::DVec3;
use sketchcraft::model::Model;

use crate::alvos::{AlvoRef, AlvosLivres};

/// Um grupo do usuário de cima (P), com o que há dentro dele.
#[derive(Clone, Debug, PartialEq)]
pub struct GrupoDoUsuario {
    /// O id do grupo P no núcleo.
    pub id: u32,
    /// As peças de P (ver a documentação do módulo), em ordem crescente.
    pub pecas: Vec<u32>,
    /// As instâncias de dentro de P (de qualquer nível abaixo dele, e as direto em P), em ordem crescente.
    pub instancias: Vec<u32>,
    /// A caixa (mínimo, máximo) da geometria visível de P, em metros. `None` se tudo o que há nele está oculto.
    pub caixa: Option<(DVec3, DVec3)>,
}

impl GrupoDoUsuario {
    /// Peças e instâncias juntas: o que P tem dentro.
    pub fn numero_de_pecas(&self) -> usize {
        self.pecas.len() + self.instancias.len()
    }

    /// `true` se P não tem peça nem instância (só grupo filho vazio, por exemplo).
    pub fn vazio(&self) -> bool {
        self.numero_de_pecas() == 0
    }
}

/// Os grupos do usuário de cima de um modelo, e de qual deles é cada grupo abaixo.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GruposDoUsuario {
    /// Só os P, por id.
    grupos: BTreeMap<u32, GrupoDoUsuario>,
    /// Para cada grupo que está num P (o próprio P incluído), o id do P.
    de_cima: BTreeMap<u32, u32>,
}

impl GruposDoUsuario {
    /// Os grupos do usuário do modelo, sem caixa (quem monta os alvos põe a caixa, ver `alvos.rs`). Sem nenhum grupo
    /// com pai que exista, devolve vazio sem percorrer faces nem arestas.
    pub fn de_modelo(m: &Model) -> Self {
        let pais = grupos_com_filho(m);
        if pais.is_empty() {
            return Self::default();
        }
        let mut grupos: BTreeMap<u32, GrupoDoUsuario> = BTreeMap::new();
        let mut de_cima: BTreeMap<u32, u32> = BTreeMap::new();
        for &g in m.groups.keys() {
            let Some(topo) = topo_de(m, g) else {
                continue;
            };
            if !pais.contains(&topo) {
                continue;
            }
            de_cima.insert(g, topo);
            grupos.entry(topo).or_insert_with(|| GrupoDoUsuario {
                id: topo,
                pecas: Vec::new(),
                instancias: Vec::new(),
                caixa: None,
            });
        }
        // Uma passagem só por faces, arestas e instâncias: cada grupo com geometria própria vai para a peça do seu P.
        let mut com_geometria: BTreeSet<u32> = BTreeSet::new();
        com_geometria.extend(m.faces.values().filter_map(|f| f.group));
        com_geometria.extend(m.edges.values().filter_map(|e| e.group));
        for g in com_geometria {
            if let Some(p) = de_cima.get(&g).and_then(|p| grupos.get_mut(p)) {
                p.pecas.push(g);
            }
        }
        for (&id, inst) in &m.instances {
            if let Some(p) = inst
                .parent
                .and_then(|g| de_cima.get(&g))
                .and_then(|p| grupos.get_mut(p))
            {
                p.instancias.push(id);
            }
        }
        Self { grupos, de_cima }
    }

    /// O grupo do usuário de cima com este id, se é P.
    pub fn grupo(&self, id: u32) -> Option<&GrupoDoUsuario> {
        self.grupos.get(&id)
    }

    /// Todos os P, por id.
    pub fn iter(&self) -> impl Iterator<Item = &GrupoDoUsuario> {
        self.grupos.values()
    }

    /// `true` se o modelo não tem nenhum grupo do usuário.
    pub fn vazia(&self) -> bool {
        self.grupos.is_empty()
    }

    /// O P do grupo dado. O próprio P devolve P; grupo fora de qualquer P e `None` devolvem `None` (comum).
    pub fn de_cima(&self, grupo: Option<u32>) -> Option<u32> {
        self.de_cima.get(&grupo?).copied()
    }

    /// Põe a caixa de um P (chamado por `alvos.rs`, que a tira da geometria visível).
    pub(crate) fn definir_caixa(&mut self, id: u32, caixa: (DVec3, DVec3)) {
        if let Some(g) = self.grupos.get_mut(&id) {
            g.caixa = Some(caixa);
        }
    }
}

/// Em que grupos um desenho ou uma cópia pode entrar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FiltroDeGrupo {
    /// Qualquer grupo (o de sempre).
    #[default]
    Tudo,
    /// Só o que não é de nenhum P: a geometria solta e os grupos comuns.
    NenhumAberto,
    /// Só o que é de `p`, inclusive a geometria direta do próprio `p`. O solto não entra.
    Aberto(u32),
}

impl FiltroDeGrupo {
    /// Se um alvo que está no grupo `grupo` (`None`: solto) pode ser tocado com este filtro.
    pub fn permite(self, grupos: &GruposDoUsuario, grupo: Option<u32>) -> bool {
        match self {
            FiltroDeGrupo::Tudo => true,
            FiltroDeGrupo::NenhumAberto => grupos.de_cima(grupo).is_none(),
            FiltroDeGrupo::Aberto(p) => grupos.de_cima(grupo) == Some(p),
        }
    }
}

/// Por que um grupo não pode ser apagado: o próprio grupo está bloqueado, ou algo dentro dele está.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bloqueio {
    /// O grupo, ou um grupo acima dele, está bloqueado (ou a etiqueta dele).
    Grupo,
    /// Algo dentro do grupo está bloqueado (um grupo de dentro, ou uma instância numa etiqueta bloqueada).
    PecaDentro,
}

/// `Some` se o grupo `id` não pode ser apagado por estar bloqueado. Id que não é grupo: `None`.
pub fn bloqueio_do_grupo(m: &Model, id: u32) -> Option<Bloqueio> {
    if !m.groups.contains_key(&id) {
        return None;
    }
    if m.locked_by(Some(id)).is_some() {
        return Some(Bloqueio::Grupo);
    }
    let dentro = m.subtree(id);
    let grupo_bloqueado = dentro.iter().any(|g| m.locked_by(Some(*g)).is_some());
    let etiqueta_bloqueada = m
        .instances
        .values()
        .any(|i| i.parent.is_some_and(|p| dentro.contains(&p)) && m.tag_locked(&i.tag));
    (grupo_bloqueado || etiqueta_bloqueada).then_some(Bloqueio::PecaDentro)
}

/// Tudo o que está dentro do grupo `id` (o próprio grupo e os de qualquer nível abaixo): as faces, as arestas (as
/// macias também) e as instâncias, inclusive as ocultas, na ordem de `AlvoRef`. Vértice não entra: as pontas vêm com
/// as arestas. Id que não é grupo: vazio.
pub fn expandir_grupo(m: &Model, id: u32) -> Vec<AlvoRef> {
    if !m.groups.contains_key(&id) {
        return Vec::new();
    }
    let dentro = m.subtree(id);
    let mut out: Vec<AlvoRef> = Vec::new();
    out.extend(
        m.faces
            .iter()
            .filter(|(_, f)| f.group.is_some_and(|g| dentro.contains(&g)))
            .map(|(k, _)| AlvoRef::Face(*k)),
    );
    out.extend(
        m.edges
            .iter()
            .filter(|(_, e)| e.group.is_some_and(|g| dentro.contains(&g)))
            .map(|(k, _)| AlvoRef::Aresta(*k)),
    );
    out.extend(
        m.instances
            .iter()
            .filter(|(_, i)| i.parent.is_some_and(|g| dentro.contains(&g)))
            .map(|(k, _)| AlvoRef::Instancia(*k)),
    );
    out
}

/// A escolha que respeita o grupo aberto. Devolve o grupo aberto (que pode virar `None`) e a escolha:
/// 1. `aberto` só continua se é P na tabela e não está vazio;
/// 2. sai o que `alvos.contem` nega;
/// 3. sem grupo aberto: o alvo que está num P vira `Grupo(P)`; o alvo comum e o `Grupo` ficam;
/// 4. com P aberto: só fica o que é de P, e nenhum `Grupo`.
pub fn normalizar_escolha(
    alvos: &AlvosLivres,
    aberto: Option<u32>,
    escolha: &BTreeSet<AlvoRef>,
) -> (Option<u32>, BTreeSet<AlvoRef>) {
    let aberto = aberto.filter(|p| alvos.grupos.grupo(*p).is_some_and(|g| !g.vazio()));
    let mut sobra: BTreeSet<AlvoRef> = escolha
        .iter()
        .copied()
        .filter(|a| alvos.contem(*a))
        .collect();
    match aberto {
        Some(p) => {
            // Com P aberto, o `Grupo` sai: o que está dentro de P se escolhe peça a peça.
            sobra.retain(|a| !matches!(a, AlvoRef::Grupo(_)) && alvos.grupo_de_cima(*a) == Some(p));
            (aberto, sobra)
        }
        None => {
            let mut fora: BTreeSet<AlvoRef> = BTreeSet::new();
            for a in sobra {
                match alvos.grupo_de_cima(a) {
                    Some(p) => {
                        if alvos.contem(AlvoRef::Grupo(p)) {
                            fora.insert(AlvoRef::Grupo(p));
                        }
                    }
                    None => {
                        fora.insert(a);
                    }
                }
            }
            (None, fora)
        }
    }
}

/// Depois de uma operação, tira de `depois` os grupos do usuário que ficaram vazios por causa dela. Um P só é olhado
/// se algum grupo que tinha geometria ou instância abaixo dele (ou nele) em `antes` deixou de ter, em `depois`: sumiu,
/// ficou sem geometria, ou saiu de baixo de P. Assim um grupo recém-criado, ainda vazio, não some no meio de uma cópia.
/// Então: (a) os descendentes de P sem nada dentro saem; (b) se P ficou sem nada, P sai; (c) se P não tem mais grupo
/// filho, P se desfaz (a geometria dele fica solta, como no núcleo). Grupo que não é de um P não é tocado.
///
/// Custo: um passe por `antes` e um por `depois`; só os P que perderam algo são limpos, e os grupos a tirar saem todos
/// numa passada só pelos vértices.
pub(crate) fn limpar_grupos_vazios(antes: &Model, depois: &mut Model) {
    let candidatos: BTreeSet<u32> = topos_do_usuario(antes)
        .into_iter()
        .filter(|p| depois.groups.contains_key(p))
        .collect();
    if candidatos.is_empty() {
        return;
    }
    let com_antes = com_conteudo(antes);
    let com_depois = com_conteudo(depois);
    // os P que perderam algo: cada grupo com conteúdo em `antes` vai ao seu P de cima, uma vez só
    let perderam: BTreeSet<u32> = com_antes
        .iter()
        .filter_map(|&g| {
            let p = topo_de(antes, g).filter(|p| candidatos.contains(p))?;
            let perdeu = !depois.groups.contains_key(&g)
                || !com_depois.contains(&g)
                || !depois.ancestors(Some(g)).contains(&p);
            perdeu.then_some(p)
        })
        .collect();
    if perderam.is_empty() {
        return;
    }
    let filhos = filhos_de(depois);
    let mut tirar: BTreeSet<u32> = BTreeSet::new();
    let mut desfazer: Vec<u32> = Vec::new();
    for p in perderam {
        let arvore = descendentes(&filhos, p);
        // o que tem conteúdo em si ou abaixo dele, e os grupos de cima desse conteúdo
        let mut vivos: BTreeSet<u32> = BTreeSet::new();
        for g in arvore.iter().filter(|g| com_depois.contains(*g)) {
            vivos.extend(depois.ancestors(Some(*g)));
        }
        // (a) descendentes sem nada dentro, em nenhum nível
        tirar.extend(
            arvore
                .iter()
                .copied()
                .filter(|g| *g != p && !vivos.contains(g)),
        );
        if !vivos.contains(&p) {
            // (b) P ficou sem nada em nenhum nível
            tirar.insert(p);
        } else if !filhos
            .get(&p)
            .into_iter()
            .flatten()
            .any(|k| !tirar.contains(k))
        {
            // (c) P não tem mais grupo filho: desfaz P; a geometria direta e as instâncias ficam soltas
            desfazer.push(p);
        }
    }
    if tirar.is_empty() && desfazer.is_empty() {
        return;
    }
    tirar_grupos(depois, &tirar);
    for p in desfazer {
        // `ungroup` só falha se o grupo não existe; P existe aqui (passou por `vivos` e não foi tirado)
        let _ = depois.ungroup(p);
    }
    tirar_orfaos(depois);
}

/// Os grupos com geometria ou instância direta (faces, arestas e instâncias, uma passagem cada).
fn com_conteudo(m: &Model) -> BTreeSet<u32> {
    let mut s: BTreeSet<u32> = BTreeSet::new();
    s.extend(m.faces.values().filter_map(|f| f.group));
    s.extend(m.edges.values().filter_map(|e| e.group));
    s.extend(m.instances.values().filter_map(|i| i.parent));
    s
}

/// Os P do modelo: grupos do usuário sem pai que exista.
fn topos_do_usuario(m: &Model) -> Vec<u32> {
    grupos_com_filho(m)
        .into_iter()
        .filter(|p| {
            m.groups
                .get(p)
                .and_then(|g| g.parent)
                .is_none_or(|q| !m.groups.contains_key(&q))
        })
        .collect()
}

/// Os grupos que têm pelo menos um grupo filho que existe (são grupos do usuário, de cima ou de dentro).
fn grupos_com_filho(m: &Model) -> BTreeSet<u32> {
    m.groups
        .values()
        .filter_map(|g| g.parent)
        .filter(|p| m.groups.contains_key(p))
        .collect()
}

/// O grupo de cima de `g`: o último ancestral que existe (`None` se `g` não existe).
fn topo_de(m: &Model, g: u32) -> Option<u32> {
    if !m.groups.contains_key(&g) {
        return None;
    }
    m.ancestors(Some(g))
        .into_iter()
        .rfind(|a| m.groups.contains_key(a))
}

/// Os filhos de cada grupo, de uma vez: a limpeza não percorre o modelo de novo a cada P.
fn filhos_de(m: &Model) -> BTreeMap<u32, Vec<u32>> {
    let mut filhos: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (&k, g) in &m.groups {
        if let Some(p) = g.parent {
            filhos.entry(p).or_default().push(k);
        }
    }
    filhos
}

/// `p` e todos os grupos abaixo dele, em qualquer nível. Só anda pelo que está abaixo de `p`.
fn descendentes(filhos: &BTreeMap<u32, Vec<u32>>, p: u32) -> BTreeSet<u32> {
    let mut out = BTreeSet::from([p]);
    let mut pilha = vec![p];
    while let Some(g) = pilha.pop() {
        for &k in filhos.get(&g).into_iter().flatten() {
            if out.insert(k) {
                pilha.push(k);
            }
        }
    }
    out
}

/// Tira estes grupos vazios de uma vez: saem de `groups` e de `cages`, o grupo ativo volta ao solto se era um deles, e
/// os vértices deles viram soltos (o núcleo não guarda vértice de grupo que não existe). Uma passada só nos vértices.
fn tirar_grupos(m: &mut Model, tirar: &BTreeSet<u32>) {
    if tirar.is_empty() {
        return;
    }
    for g in tirar {
        m.groups.remove(g);
        m.cages.remove(g);
    }
    if m.active_group.is_some_and(|g| tirar.contains(&g)) {
        m.active_group = None;
    }
    for v in m.vertices.values_mut() {
        if v.group.is_some_and(|g| tirar.contains(&g)) {
            v.group = None;
        }
    }
}

/// Tira de `classes` e de `cages` o que deixou de ser grupo ou instância: o núcleo recusa classe de id que não existe.
/// Só olha o que ficou órfão agora, porque a porta parte de um modelo sem órfãos.
pub(crate) fn tirar_orfaos(m: &mut Model) {
    m.classes
        .retain(|id, _| m.groups.contains_key(id) || m.instances.contains_key(id));
    m.cages.retain(|id, _| m.groups.contains_key(id));
}
