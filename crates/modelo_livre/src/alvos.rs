//! Alvos do modelo livre para a edição por dentro (etapa 2A): o que a pessoa pode escolher e capturar.
//!
//! Sai do próprio `ModeloLivre`, pelo que o núcleo já mostra:
//!
//! - **faces** do modelo (`world_faces`, dono = a própria face): o contorno, os triângulos (com furos), a normal e a
//!   área em m² com os furos descontados. Face dentro de grupo é alvo direto.
//! - **arestas** do modelo (`world_edges`, sem caminho de instância): as pontas e a marca `soft`. A aresta `soft`
//!   fica na lista, mas não se escolhe nem atrai: quem escolhe usa [`AlvosLivres::arestas_escolheveis`].
//! - **vértices**: os cantos das arestas e das faces visíveis. O ponto é o do núcleo, em **metros `f64`, sem
//!   arredondar**: a ponta capturada devolve bit a bit a coordenada do vértice (o 2B liga aresta nela). Conversão
//!   para mm só por `unidades`.
//! - **instâncias** de componente: o que está dentro de uma instância vira **um alvo só**, a instância (editar
//!   componente é a etapa 4C). Não há face, aresta nem vértice de dentro de instância na lista.
//!
//! O que está oculto (entidade, grupo ou etiqueta ocultos, aresta `hidden`) não é alvo: vem de `world_faces` e
//! `world_edges`, que já tiram isso. Tudo sai ordenado por id: a mesma entrada dá sempre a mesma lista.
//!
//! A lista é calculada uma vez por mudança de geometria; a sessão a guarda junto da malha.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use glam::DVec3;
use sketchcraft::geom;

use crate::arvore::ArvoreDeTriangulos;
use crate::grupos::GruposDoUsuario;
use crate::guias::{self, GuiaLivre};
use crate::seguro::ModeloLivre;

/// Uma face do modelo (do próprio modelo, não de instância).
#[derive(Clone, Debug, PartialEq)]
pub struct AlvoFace {
    /// Id da face no núcleo.
    pub id: u32,
    /// Grupo da face no núcleo (`None`: solta na raiz).
    pub grupo: Option<u32>,
    /// Normal unitária, para fora.
    pub normal: DVec3,
    /// Área em m², com os furos descontados (`Model::face_area`).
    pub area_m2: f64,
    /// Triângulos da face, em metros, no sistema do objeto (os furos já cortados).
    pub triangulos: Vec<[DVec3; 3]>,
    /// Ids dos vértices do contorno externo, na ordem do núcleo.
    pub contorno: Vec<u32>,
    /// Ids de todos os vértices da face: o contorno e os furos (quem toca a face, para a busca de vizinhas).
    pub vertices: Vec<u32>,
}

/// Uma aresta do modelo. `soft` marca a aresta que não se escolhe nem atrai.
#[derive(Clone, Debug, PartialEq)]
pub struct AlvoAresta {
    pub id: u32,
    /// Ids das duas pontas.
    pub vertices: [u32; 2],
    /// Pontas em metros, exatamente as do núcleo.
    pub a: DVec3,
    pub b: DVec3,
    pub soft: bool,
    pub grupo: Option<u32>,
    /// A curva de que a aresta faz parte (arco ou círculo: o mesmo id em todas as arestas dela), ou `None`.
    /// `desenho::apagar` apaga a curva inteira quando recebe uma de suas arestas.
    pub curva: Option<u32>,
}

/// Um vértice do modelo: o id e o ponto do núcleo (metros, sem arredondar).
#[derive(Clone, Debug, PartialEq)]
pub struct AlvoVertice {
    pub id: u32,
    pub ponto: DVec3,
    /// Grupo do vértice no núcleo (`Vertex.group`), `None` se solto.
    pub grupo: Option<u32>,
}

/// Uma instância de componente como um alvo só: os triângulos de todas as cópias, no sistema do objeto, e a
/// caixa que os envolve (em metros).
#[derive(Clone, Debug, PartialEq)]
pub struct AlvoInstancia {
    pub id: u32,
    pub triangulos: Vec<[DVec3; 3]>,
    pub caixa: (DVec3, DVec3),
    /// Grupo onde a instância está (`Instance.parent`), `None` se solta.
    pub grupo: Option<u32>,
}

/// Um alvo, por tipo e id. `Grupo` é um grupo do usuário inteiro (ver `grupos.rs`); fica por último, para a ordem dos
/// outros não mudar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AlvoRef {
    Face(u32),
    Aresta(u32),
    Vertice(u32),
    Instancia(u32),
    Grupo(u32),
}

/// O que está ligado a um alvo (ver [`AlvosLivres::ligados`]). Não inclui o próprio alvo, e só traz alvos visíveis
/// e escolhíveis (sem as arestas `soft`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ligados {
    pub faces: Vec<u32>,
    pub arestas: Vec<u32>,
}

/// Os alvos de um modelo livre (ver a documentação do módulo).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AlvosLivres {
    pub faces: Vec<AlvoFace>,
    pub arestas: Vec<AlvoAresta>,
    pub vertices: Vec<AlvoVertice>,
    pub instancias: Vec<AlvoInstancia>,
    /// As linhas-guia e pontos-guia válidos do objeto (ver `guias::guias`). Só a captura e o desenho os leem.
    pub guias: Vec<GuiaLivre>,
    /// Os grupos do usuário de cima, com o que há dentro (ver `grupos.rs`). `de_modelo` preenche; `montar` deixa vazio.
    pub grupos: GruposDoUsuario,
    /// As linhas soltas visíveis: arestas que não são lado de nenhuma face do modelo. Só se preenche quando há grupo do
    /// usuário (sem ele, fica vazio e não custa nada). É o que um grupo leva junto das peças. `montar` deixa vazio.
    pub soltas: BTreeSet<u32>,
    /// Os triângulos de faces (por id) e depois de instâncias (por id), com o alvo de cada um. A posição é o índice
    /// da árvore: a ordem é a da varredura, então o desempate é o mesmo.
    triangulos: Vec<(AlvoRef, [DVec3; 3])>,
    /// A árvore de caixas sobre `triangulos` (poda a varredura, não decide). Feita uma vez por geometria.
    arvore: ArvoreDeTriangulos,
    /// Para cada vértice, as faces que o tocam (contorno ou furo), por id. Feito junto com a árvore.
    faces_do_vertice: BTreeMap<u32, Vec<u32>>,
    /// Para cada face, as faces que dividem com ela uma aresta macia do mesmo grupo, por id. Só o contorno de fora
    /// conta: aresta macia em furo não liga a superfície.
    vizinhas_macias: BTreeMap<u32, Vec<u32>>,
}

impl AlvosLivres {
    /// Os alvos do modelo livre. Modelo vazio dá listas vazias.
    pub fn de_modelo(objeto: &ModeloLivre) -> Self {
        let modelo = objeto.modelo();
        let mut faces = Vec::new();
        let mut instancias: BTreeMap<u32, Vec<[DVec3; 3]>> = BTreeMap::new();
        let mut cantos: BTreeSet<u32> = BTreeSet::new();
        for wf in modelo.world_faces() {
            let triangulos = triangulos_de(&wf.outer, &wf.holes, wf.normal);
            match wf.face {
                Some(id) => {
                    let Some(f) = modelo.faces.get(&id) else {
                        continue;
                    };
                    cantos.extend(f.outer.iter().copied());
                    let vertices: Vec<u32> = f
                        .outer
                        .iter()
                        .copied()
                        .chain(f.holes.iter().flatten().copied())
                        .collect();
                    faces.push(AlvoFace {
                        id,
                        grupo: wf.group,
                        normal: wf.normal,
                        area_m2: modelo.face_area(id),
                        triangulos,
                        contorno: f.outer.clone(),
                        vertices,
                    });
                }
                // Dono = a instância de topo (a face não tem id próprio aqui).
                None => instancias.entry(wf.owner).or_default().extend(triangulos),
            }
        }
        faces.sort_by_key(|f| f.id);

        let mut arestas = Vec::new();
        for we in modelo.world_edges() {
            // Aresta de dentro de instância tem caminho: não é alvo, a instância é.
            if !we.path.is_empty() {
                continue;
            }
            let [va, vb] = we.v;
            let (Some(e), Some(pa), Some(pb)) = (
                modelo.edges.get(&we.owner),
                modelo.vertices.get(&va),
                modelo.vertices.get(&vb),
            ) else {
                continue;
            };
            cantos.insert(va);
            cantos.insert(vb);
            arestas.push(AlvoAresta {
                id: we.owner,
                vertices: [va, vb],
                a: pa.p,
                b: pb.p,
                soft: we.soft,
                grupo: e.group,
                curva: e.curve,
            });
        }
        arestas.sort_by_key(|a| a.id);

        let vertices = cantos
            .into_iter()
            .filter_map(|id| {
                modelo.vertices.get(&id).map(|v| AlvoVertice {
                    id,
                    ponto: v.p,
                    grupo: v.group,
                })
            })
            .collect();

        let instancias: Vec<AlvoInstancia> = instancias
            .into_iter()
            .filter(|(_, t)| !t.is_empty())
            .map(|(id, triangulos)| {
                let caixa = caixa_de(&triangulos);
                AlvoInstancia {
                    id,
                    triangulos,
                    caixa,
                    grupo: modelo.instances.get(&id).and_then(|i| i.parent),
                }
            })
            .collect();

        // A caixa de cada grupo do usuário sai da geometria visível desta lista (oculto não conta).
        let mut grupos = GruposDoUsuario::de_modelo(modelo);
        for (p, caixa) in caixas_dos_grupos(&grupos, &faces, &arestas, &instancias) {
            grupos.definir_caixa(p, caixa);
        }

        let mut alvos = AlvosLivres::montar(faces, arestas, vertices, instancias);
        alvos.guias = guias::guias(modelo);
        alvos.grupos = grupos;
        if !alvos.grupos.vazia() {
            alvos.soltas = soltas_do_modelo(modelo, &alvos.arestas);
        }
        alvos
    }

    /// Os alvos a partir das listas (já ordenadas por id): calcula a lista de triângulos e a árvore de caixas.
    pub fn montar(
        faces: Vec<AlvoFace>,
        arestas: Vec<AlvoAresta>,
        vertices: Vec<AlvoVertice>,
        instancias: Vec<AlvoInstancia>,
    ) -> Self {
        let triangulos: Vec<(AlvoRef, [DVec3; 3])> = faces
            .iter()
            .flat_map(|f| f.triangulos.iter().map(|t| (AlvoRef::Face(f.id), *t)))
            .chain(
                instancias
                    .iter()
                    .flat_map(|i| i.triangulos.iter().map(|t| (AlvoRef::Instancia(i.id), *t))),
            )
            .collect();
        let so_os_triangulos: Vec<[DVec3; 3]> = triangulos.iter().map(|(_, t)| *t).collect();
        let arvore = ArvoreDeTriangulos::construir(&so_os_triangulos);
        // As faces vêm ordenadas por id: a lista de cada vértice sai ordenada também.
        let mut faces_do_vertice: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for f in &faces {
            let unicos: BTreeSet<u32> = f.vertices.iter().copied().collect();
            for v in unicos {
                faces_do_vertice.entry(v).or_default().push(f.id);
            }
        }
        let vizinhas_macias = vizinhas_pelas_macias(&faces, &arestas);
        AlvosLivres {
            faces,
            arestas,
            vertices,
            instancias,
            guias: Vec::new(),
            grupos: GruposDoUsuario::default(),
            soltas: BTreeSet::new(),
            triangulos,
            arvore,
            faces_do_vertice,
            vizinhas_macias,
        }
    }

    /// A superfície de `face`: a própria face e tudo o que se alcança por aresta macia do mesmo grupo, de face em
    /// face. Devolve os ids em ordem crescente, com a própria. Face sem vizinha macia devolve só ela; id que não é
    /// face-alvo devolve vazio.
    pub fn superficie(&self, face: u32) -> Vec<u32> {
        if self.face(face).is_none() {
            return Vec::new();
        }
        let mut visitadas: BTreeSet<u32> = BTreeSet::from([face]);
        let mut fila = VecDeque::from([face]);
        while let Some(atual) = fila.pop_front() {
            for vizinha in self.vizinhas_macias.get(&atual).into_iter().flatten() {
                if visitadas.insert(*vizinha) {
                    fila.push_back(*vizinha);
                }
            }
        }
        visitadas.into_iter().collect()
    }

    /// As faces que tocam o vértice `vertice` (no contorno ou num furo), por id. Vazio se o vértice não é alvo.
    pub fn faces_que_tocam(&self, vertice: u32) -> impl Iterator<Item = &AlvoFace> {
        self.faces_do_vertice
            .get(&vertice)
            .into_iter()
            .flatten()
            .filter_map(|id| self.face(*id))
    }

    /// A árvore de caixas dos triângulos (ver `ArvoreDeTriangulos`).
    pub fn arvore(&self) -> &ArvoreDeTriangulos {
        &self.arvore
    }

    /// O triângulo de índice `i` da árvore (metros, sistema do objeto) e o alvo dele. `None` fora da lista.
    pub fn triangulo(&self, i: usize) -> Option<(AlvoRef, [DVec3; 3])> {
        self.triangulos.get(i).copied()
    }

    /// As arestas que se escolhem e atraem: as que não são `soft`.
    pub fn arestas_escolheveis(&self) -> impl Iterator<Item = &AlvoAresta> {
        self.arestas.iter().filter(|a| !a.soft)
    }

    /// `true` se o alvo existe e é escolhível (uma aresta `soft` não é). Um grupo é escolhível se está na tabela e
    /// tem caixa visível (com tudo oculto, não).
    pub fn contem(&self, alvo: AlvoRef) -> bool {
        match alvo {
            AlvoRef::Face(id) => self.face(id).is_some(),
            AlvoRef::Aresta(id) => self.aresta(id).is_some_and(|a| !a.soft),
            AlvoRef::Vertice(id) => self.vertice(id).is_some(),
            AlvoRef::Instancia(id) => self.instancia(id).is_some(),
            AlvoRef::Grupo(id) => self.grupos.grupo(id).is_some_and(|g| g.caixa.is_some()),
        }
    }

    /// O grupo do usuário de cima (P) em que o alvo está. `Grupo(id)` devolve `id` se é P na tabela. Alvo comum, ou
    /// que não é alvo do modelo: `None`.
    pub fn grupo_de_cima(&self, alvo: AlvoRef) -> Option<u32> {
        let grupo = match alvo {
            AlvoRef::Face(id) => self.face(id)?.grupo,
            AlvoRef::Aresta(id) => self.aresta(id)?.grupo,
            AlvoRef::Vertice(id) => self.vertice(id)?.grupo,
            AlvoRef::Instancia(id) => self.instancia(id)?.grupo,
            AlvoRef::Grupo(id) => return self.grupos.grupo(id).map(|g| g.id),
        };
        self.grupos.de_cima(grupo)
    }

    /// Uma face pelo id, se é alvo.
    pub fn face(&self, id: u32) -> Option<&AlvoFace> {
        self.faces
            .binary_search_by_key(&id, |f| f.id)
            .ok()
            .map(|i| &self.faces[i])
    }

    /// Uma aresta pelo id, se é alvo (inclusive `soft`: quem pergunta vê a marca).
    pub fn aresta(&self, id: u32) -> Option<&AlvoAresta> {
        self.arestas
            .binary_search_by_key(&id, |a| a.id)
            .ok()
            .map(|i| &self.arestas[i])
    }

    /// Um vértice pelo id, se é alvo.
    pub fn vertice(&self, id: u32) -> Option<&AlvoVertice> {
        self.vertices
            .binary_search_by_key(&id, |v| v.id)
            .ok()
            .map(|i| &self.vertices[i])
    }

    /// Uma instância pelo id, se é alvo.
    pub fn instancia(&self, id: u32) -> Option<&AlvoInstancia> {
        self.instancias
            .binary_search_by_key(&id, |i| i.id)
            .ok()
            .map(|i| &self.instancias[i])
    }

    /// Tudo o que está ligado a `alvo`, sem o próprio alvo e só com alvos visíveis e escolhíveis:
    /// - face, `tudo` falso: as arestas dela;
    /// - aresta, `tudo` falso: as faces que a usam;
    /// - `tudo` verdadeiro: o que o núcleo liga (`Model::connected`), por pontos compartilhados no mesmo grupo.
    ///
    /// Vértice e instância não têm ligação nesta etapa: vêm vazios. `None` se o alvo não é alvo do modelo.
    pub fn ligados(&self, objeto: &ModeloLivre, alvo: AlvoRef, tudo: bool) -> Option<Ligados> {
        let id = match alvo {
            AlvoRef::Face(id) => {
                self.face(id)?;
                id
            }
            AlvoRef::Aresta(id) => {
                self.aresta(id)?;
                id
            }
            AlvoRef::Vertice(id) => {
                self.vertice(id)?;
                return Some(Ligados::default());
            }
            AlvoRef::Instancia(id) => {
                self.instancia(id)?;
                return Some(Ligados::default());
            }
            // Grupo não tem ligação nesta etapa: vazio se é alvo escolhível, `None` se não.
            AlvoRef::Grupo(_) => return self.contem(alvo).then(Ligados::default),
        };
        let (faces, arestas) = objeto.modelo().connected(id, tudo).ok()?;
        let mut out = Ligados {
            faces: faces
                .into_iter()
                .filter(|f| *f != id && self.face(*f).is_some())
                .collect(),
            arestas: arestas
                .into_iter()
                .filter(|a| *a != id && self.aresta(*a).is_some_and(|e| !e.soft))
                .collect(),
        };
        if !tudo {
            // Face: só as arestas dela. Aresta: só as faces que a usam.
            if matches!(alvo, AlvoRef::Face(_)) {
                out.faces.clear();
            } else {
                out.arestas.clear();
            }
        }
        out.faces.sort_unstable();
        out.arestas.sort_unstable();
        Some(out)
    }
}

/// A caixa (mínimo, máximo) de cada grupo do usuário de cima, com a geometria visível desta lista: os triângulos das
/// faces, as pontas das arestas e as caixas das instâncias. O que está oculto não está na lista, então não conta; peça
/// que não está em nenhum P também não entra. P sem nada visível dentro não aparece no resultado.
fn caixas_dos_grupos(
    grupos: &GruposDoUsuario,
    faces: &[AlvoFace],
    arestas: &[AlvoAresta],
    instancias: &[AlvoInstancia],
) -> BTreeMap<u32, (DVec3, DVec3)> {
    let mut caixas: BTreeMap<u32, (DVec3, DVec3)> = BTreeMap::new();
    for f in faces {
        if let Some(p) = grupos.de_cima(f.grupo) {
            for q in f.triangulos.iter().flatten() {
                acumula(&mut caixas, p, *q);
            }
        }
    }
    for a in arestas {
        if let Some(p) = grupos.de_cima(a.grupo) {
            acumula(&mut caixas, p, a.a);
            acumula(&mut caixas, p, a.b);
        }
    }
    for i in instancias {
        if let Some(p) = grupos.de_cima(i.grupo) {
            acumula(&mut caixas, p, i.caixa.0);
            acumula(&mut caixas, p, i.caixa.1);
        }
    }
    caixas
}

/// Estende a caixa do grupo `p` até cobrir o ponto `q`; a primeira vez, a caixa é o próprio ponto.
fn acumula(caixas: &mut BTreeMap<u32, (DVec3, DVec3)>, p: u32, q: DVec3) {
    caixas
        .entry(p)
        .and_modify(|(lo, hi)| {
            *lo = lo.min(q);
            *hi = hi.max(q);
        })
        .or_insert((q, q));
}

/// As arestas de `arestas` que não são lado de nenhuma face do modelo (linhas soltas), por id. Um lado é o par de
/// vértices vizinhos de um contorno ou de um furo, em qualquer sentido.
fn soltas_do_modelo(modelo: &sketchcraft::model::Model, arestas: &[AlvoAresta]) -> BTreeSet<u32> {
    let mut lados: BTreeSet<(u32, u32)> = BTreeSet::new();
    for f in modelo.faces.values() {
        for laco in f.loops() {
            let n = laco.len();
            for i in 0..n {
                lados.insert(par_ordenado(laco[i], laco[(i + 1) % n]));
            }
        }
    }
    arestas
        .iter()
        .filter(|a| !lados.contains(&par_ordenado(a.vertices[0], a.vertices[1])))
        .map(|a| a.id)
        .collect()
}

/// Um par de vértices em ordem crescente, para a aresta não depender do sentido.
fn par_ordenado(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

/// Chave de uma aresta no grupo: as duas pontas em ordem crescente, para a aresta não depender do sentido.
fn chave_da_aresta(grupo: Option<u32>, [a, b]: [u32; 2]) -> (Option<u32>, u32, u32) {
    (grupo, a.min(b), a.max(b))
}

/// Faces que dividem com outra face uma aresta macia do mesmo grupo, por id. Só o lado do contorno de fora conta:
/// aresta macia em furo não liga. Sem aresta macia no modelo, nem percorre as faces.
fn vizinhas_pelas_macias(faces: &[AlvoFace], arestas: &[AlvoAresta]) -> BTreeMap<u32, Vec<u32>> {
    let macias: BTreeSet<(Option<u32>, u32, u32)> = arestas
        .iter()
        .filter(|a| a.soft)
        .map(|a| chave_da_aresta(a.grupo, a.vertices))
        .collect();
    let mut vizinhas: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    if macias.is_empty() {
        return vizinhas;
    }
    // Cada lado do contorno cai numa chave; as faces que caem na mesma chave são vizinhas entre si.
    let mut por_chave: BTreeMap<(Option<u32>, u32, u32), Vec<u32>> = BTreeMap::new();
    for f in faces {
        let n = f.contorno.len();
        for i in 0..n {
            let chave = chave_da_aresta(f.grupo, [f.contorno[i], f.contorno[(i + 1) % n]]);
            if macias.contains(&chave) {
                por_chave.entry(chave).or_default().push(f.id);
            }
        }
    }
    for ids in por_chave.values() {
        for a in ids {
            for b in ids {
                if a != b {
                    vizinhas.entry(*a).or_default().push(*b);
                }
            }
        }
    }
    for v in vizinhas.values_mut() {
        v.sort_unstable();
        v.dedup();
    }
    vizinhas
}

/// Triângulos (metros) de um polígono com furos: o `triangulate` do núcleo, sem os de área zero.
fn triangulos_de(contorno: &[DVec3], furos: &[Vec<DVec3>], normal: DVec3) -> Vec<[DVec3; 3]> {
    if contorno.len() < 3 || !contorno.iter().all(|p| p.is_finite()) {
        return Vec::new();
    }
    let furos: Vec<Vec<DVec3>> = furos
        .iter()
        .filter(|h| h.len() >= 3 && h.iter().all(|p| p.is_finite()))
        .cloned()
        .collect();
    geom::triangulate(contorno, &furos, normal)
        .into_iter()
        .filter(|[a, b, c]| (*b - *a).cross(*c - *a).length_squared() > 0.0)
        .collect()
}

/// Caixa (mín, máx) de uma lista de triângulos. Chamada só com lista não vazia (instância sem triângulo não é alvo).
fn caixa_de(triangulos: &[[DVec3; 3]]) -> (DVec3, DVec3) {
    triangulos.iter().flatten().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    )
}
