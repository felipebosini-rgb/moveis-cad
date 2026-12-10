//! Índices do IR para a análise: por identificador, o corpo de cada face, a chave de origem de
//! cada corpo (para casar com a malha de render dele), a malha de cada definição e a posição dos
//! vértices. O IR é uma lista de arenas; estas tabelas evitam varrer as listas a cada consulta.

use cadmpeg_ir::CadIr;
use cadmpeg_ir::geometry::Curve;
use cadmpeg_ir::geometry::Surface;
use cadmpeg_ir::geometry::pcurve::Pcurve;
use cadmpeg_ir::ids::{
    BodyId, CoedgeId, CurveId, EdgeId, LoopId, OccurrenceId, PcurveId, PointId,
    ProductDefinitionId, RegionId, ShellId, SurfaceId, VertexId,
};
use cadmpeg_ir::products::{Occurrence, ProductDefinition};
use cadmpeg_ir::tessellation::{Meshed, Tessellation};
use cadmpeg_ir::topology::{Body, Coedge, Edge, Face, FaceLoops, Loop, LoopBoundary};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Chave de origem de um objeto do arquivo: identificador nativo e caminho de instâncias
/// (do mais externo ao mais interno). A malha de render e a superfície de um Brep compartilham.
pub type ChaveOrigem = (String, Vec<String>);

/// Papel de uma malha do IR na montagem.
enum Papel<'a> {
    /// Malha ligada a um corpo pelo próprio IR (`Meshed::Body`).
    Corpo(&'a BodyId),
    /// Malha de render de um Brep, pela chave de origem do Brep.
    Render(ChaveOrigem),
    /// Malha solta: é geometria de uma definição (objeto de malha do arquivo).
    Definicao(&'a ProductDefinitionId),
    /// Malha sem dono no IR (`Meshed::Unresolved`, p. ex. STEP AP242 sem corpo que a declare):
    /// é geometria solta, montada na raiz.
    NaoEstabelecida,
    /// Malha que não é geometria de exibição de nenhum corpo: fica de fora, com o motivo.
    Ignorada(&'static str),
}

pub struct Indice<'a> {
    /// Corpos por identificador.
    pub corpos: HashMap<&'a BodyId, &'a Body>,
    /// Faces de cada corpo, na ordem do IR.
    pub faces_do_corpo: HashMap<&'a BodyId, Vec<&'a Face>>,
    /// Chaves de origem das superfícies de cada corpo.
    pub chaves_do_corpo: HashMap<&'a BodyId, Vec<ChaveOrigem>>,
    /// Malhas que o IR liga diretamente a um corpo.
    pub malhas_do_corpo: HashMap<&'a BodyId, Vec<&'a Tessellation>>,
    /// Malhas de render de Brep, por chave de origem.
    pub malhas_de_render: HashMap<ChaveOrigem, Vec<&'a Tessellation>>,
    /// Malhas soltas, por definição a que pertencem.
    pub malhas_de_definicao: HashMap<&'a ProductDefinitionId, Vec<&'a Tessellation>>,
    /// Todas as malhas soltas, com a definição (na ordem do IR).
    pub soltas: Vec<(&'a Tessellation, &'a ProductDefinitionId)>,
    /// Malhas sem dono no IR (papel não estabelecido), na ordem do IR: montadas na raiz.
    pub nao_estabelecidas: Vec<&'a Tessellation>,
    /// Malhas de render cujo corpo (ou Brep) não está no IR, na ordem do IR (R1): montadas na raiz.
    pub renders_sem_corpo: Vec<&'a Tessellation>,
    /// Definições de produto por identificador.
    pub definicoes: HashMap<&'a ProductDefinitionId, &'a ProductDefinition>,
    /// Ocorrências (instâncias) por identificador.
    pub ocorrencias: HashMap<&'a OccurrenceId, &'a Occurrence>,
    pub superficies: HashMap<&'a SurfaceId, &'a Surface>,
    pub curvas: HashMap<&'a CurveId, &'a Curve>,
    pub pcurvas: HashMap<&'a PcurveId, &'a Pcurve>,
    pub loops: HashMap<&'a LoopId, &'a Loop>,
    pub coedges: HashMap<&'a CoedgeId, &'a Coedge>,
    pub arestas: HashMap<&'a EdgeId, &'a Edge>,
    /// Posição de cada vértice, em mm (como o IR a guarda).
    pub posicoes_de_vertice: HashMap<&'a VertexId, [f64; 3]>,
    /// Malhas que a análise deixou de fora, com o motivo (não entram na contagem de sólidos).
    pub ignoradas: BTreeMap<String, usize>,
}

impl<'a> Indice<'a> {
    pub fn new(ir: &'a CadIr) -> Self {
        let geometria = &ir.geometry;
        let corpos: HashMap<&BodyId, &Body> = geometria.bodies.iter().map(|c| (&c.id, c)).collect();
        let corpo_da_regiao: HashMap<&RegionId, &BodyId> =
            geometria.regions.iter().map(|r| (&r.id, &r.body)).collect();
        let regiao_da_casca: HashMap<&ShellId, &RegionId> = geometria
            .shells
            .iter()
            .map(|s| (&s.id, &s.region))
            .collect();
        let superficies: HashMap<&SurfaceId, &Surface> =
            geometria.surfaces.iter().map(|s| (&s.id, s)).collect();

        let mut faces_do_corpo: HashMap<&BodyId, Vec<&Face>> = HashMap::new();
        for face in &geometria.faces {
            let corpo = regiao_da_casca
                .get(&face.shell)
                .and_then(|regiao| corpo_da_regiao.get(regiao));
            if let Some(corpo) = corpo {
                faces_do_corpo.entry(corpo).or_default().push(face);
            }
        }

        let mut chaves_do_corpo: HashMap<&BodyId, Vec<ChaveOrigem>> = HashMap::new();
        for corpo in corpos.keys() {
            let mut chaves: Vec<ChaveOrigem> = Vec::new();
            for face in faces_do_corpo.get(corpo).into_iter().flatten() {
                let origem = superficies
                    .get(&face.surface)
                    .and_then(|superficie| superficie.source_object.as_ref());
                if let Some(origem) = origem {
                    let chave = (
                        origem.object_id.as_str().to_string(),
                        origem.instance_path.clone(),
                    );
                    if !chaves.contains(&chave) {
                        chaves.push(chave);
                    }
                }
            }
            chaves_do_corpo.insert(corpo, chaves);
        }

        let mut ignoradas: BTreeMap<String, usize> = BTreeMap::new();
        let mut malhas_do_corpo: HashMap<&BodyId, Vec<&Tessellation>> = HashMap::new();
        let mut malhas_de_render: HashMap<ChaveOrigem, Vec<&Tessellation>> = HashMap::new();
        let mut malhas_de_definicao: HashMap<&ProductDefinitionId, Vec<&Tessellation>> =
            HashMap::new();
        let mut soltas = Vec::new();
        let mut nao_estabelecidas = Vec::new();
        for malha in &ir.model.tessellations {
            match papel_da_malha(malha) {
                Papel::Corpo(corpo) => malhas_do_corpo.entry(corpo).or_default().push(malha),
                Papel::Render(chave) => malhas_de_render.entry(chave).or_default().push(malha),
                Papel::Definicao(definicao) => {
                    malhas_de_definicao
                        .entry(definicao)
                        .or_default()
                        .push(malha);
                    soltas.push((malha, definicao));
                }
                Papel::NaoEstabelecida => nao_estabelecidas.push(malha),
                Papel::Ignorada(motivo) => *ignoradas.entry(motivo.to_string()).or_insert(0) += 1,
            }
        }

        // R1: malha de render cujo corpo não está no IR (Brep em fallback do codec, ou extrusão
        // com só a malha de cache). A malha é a geometria que o arquivo mostra: entra como objeto,
        // na ordem do IR, e não some da conta.
        let usadas: HashSet<&ChaveOrigem> = chaves_do_corpo.values().flatten().collect();
        let mut renders_sem_corpo = Vec::new();
        for malha in &ir.model.tessellations {
            if let Papel::Render(chave) = papel_da_malha(malha) {
                if !usadas.contains(&chave) {
                    renders_sem_corpo.push(malha);
                }
            }
        }

        let mut posicoes_do_ponto: HashMap<&PointId, [f64; 3]> = HashMap::new();
        for ponto in &geometria.points {
            let p = ponto.position();
            posicoes_do_ponto.insert(&ponto.id, [p.x, p.y, p.z]);
        }
        let posicoes_de_vertice: HashMap<&VertexId, [f64; 3]> = geometria
            .vertices
            .iter()
            .filter_map(|v| posicoes_do_ponto.get(&v.point).map(|p| (&v.id, *p)))
            .collect();

        Self {
            corpos,
            faces_do_corpo,
            chaves_do_corpo,
            malhas_do_corpo,
            malhas_de_render,
            malhas_de_definicao,
            soltas,
            nao_estabelecidas,
            renders_sem_corpo,
            definicoes: ir
                .model
                .product_definitions
                .iter()
                .map(|d| (&d.id, d))
                .collect(),
            ocorrencias: ir.model.occurrences.iter().map(|o| (&o.id, o)).collect(),
            superficies: superficies.clone(),
            curvas: geometria.curves.iter().map(|c| (&c.id, c)).collect(),
            pcurvas: geometria.pcurves.iter().map(|p| (&p.id, p)).collect(),
            loops: geometria.loops.iter().map(|l| (&l.id, l)).collect(),
            coedges: geometria.coedges.iter().map(|c| (&c.id, c)).collect(),
            arestas: geometria.edges.iter().map(|e| (&e.id, e)).collect(),
            posicoes_de_vertice,
            ignoradas,
        }
    }

    /// Todas as coedges dos laços das faces, na ordem dos laços.
    pub fn coedges_das_faces(&self, faces: &[&Face]) -> Vec<&'a Coedge> {
        let mut saida = Vec::new();
        for face in faces {
            for laco in loops_da_face(&face.loops) {
                if let Some(laco) = self.loops.get(laco) {
                    for coedge in laco.coedges() {
                        saida.extend(self.coedges.get(coedge).copied());
                    }
                }
            }
        }
        saida
    }

    /// Os pontos de todas as faces (vértices dos laços), em mm, na frame da definição.
    pub fn pontos_das_faces(&self, faces: &[&Face]) -> Vec<[f64; 3]> {
        let mut pontos = Vec::new();
        for face in faces {
            for laco in loops_da_face(&face.loops) {
                let Some(laco) = self.loops.get(laco) else {
                    continue;
                };
                match &laco.boundary {
                    LoopBoundary::Vertex { vertex, .. } => {
                        pontos.extend(self.posicoes_de_vertice.get(vertex).copied());
                    }
                    LoopBoundary::Ring(_) => {
                        for coedge in laco.coedges() {
                            let Some(coedge) = self.coedges.get(coedge) else {
                                continue;
                            };
                            let Some(aresta) = self.arestas.get(&coedge.edge) else {
                                continue;
                            };
                            if let Some(ends) = &aresta.ends {
                                pontos.extend(self.posicoes_de_vertice.get(&ends.start).copied());
                                pontos.extend(self.posicoes_de_vertice.get(&ends.end).copied());
                            }
                        }
                    }
                }
            }
        }
        pontos
    }
}

/// Os laços de uma face, na ordem em que o IR os guarda.
fn loops_da_face(lacos: &FaceLoops) -> Vec<&LoopId> {
    match lacos {
        FaceLoops::Unspecified { loops } | FaceLoops::PartialUnspecified { loops } => {
            loops.iter().collect()
        }
        FaceLoops::Classified { outer, inner } => std::iter::once(outer).chain(inner).collect(),
        FaceLoops::PartialClassified { outer, inner } => outer.iter().chain(inner.iter()).collect(),
    }
}

/// Qual papel uma malha do IR tem na montagem.
fn papel_da_malha(malha: &Tessellation) -> Papel<'_> {
    match &malha.of {
        Meshed::Body { body, .. } => Papel::Corpo(body),
        Meshed::Definition { definition, .. } => Papel::Definicao(definition),
        Meshed::Display { definition } => match papel_de_brep(malha) {
            Some("render") => match &malha.source_object {
                Some(origem) => Papel::Render((
                    origem.object_id.as_str().to_string(),
                    origem.instance_path.clone(),
                )),
                None => Papel::Ignorada("malha de render sem origem no arquivo (ignorada)"),
            },
            Some("analysis") => {
                Papel::Ignorada("malha de análise do Brep (ignorada, não é exibição)")
            }
            _ => Papel::Definicao(definition),
        },
        Meshed::Presentation { .. } => {
            Papel::Ignorada("malha de apresentação (PMI), não é geometria")
        }
        Meshed::Unresolved => Papel::NaoEstabelecida,
    }
}

/// O papel que o codec do 3DM põe no nome da malha (`...tessellation#chave.render-0` do Brep,
/// `...tessellation#chave.cache-0` da extrusão). A malha de cache da extrusão tem a mesma chave
/// de origem do corpo `….caps` e é a malha guardada dele, então conta como render.
/// Malhas de outros formatos não têm esse sufixo e devolvem `None`.
fn papel_de_brep(malha: &Tessellation) -> Option<&'static str> {
    let ultimo = malha.id.as_str().rsplit('.').next()?;
    if ultimo.starts_with("render-") || ultimo.starts_with("cache-") {
        Some("render")
    } else if ultimo.starts_with("analysis-") {
        Some("analysis")
    } else {
        None
    }
}
