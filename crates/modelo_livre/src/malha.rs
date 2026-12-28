//! Malha do modelo livre para a cena: triângulos, arestas e materiais **em milímetros**, no sistema
//! local do objeto (o do próprio modelo, sem o `posicao` do objeto no projeto).
//!
//! Quem desenha é a vista 3D. Esta malha sai do que o núcleo já mostra: `world_faces` e `world_edges`
//! aplicam as transformações de grupos, componentes e instâncias (inclusive espelhados, em que o núcleo
//! inverte a ordem dos cantos para a normal continuar para fora), e deixam de fora o que está oculto
//! (entidade, grupo, etiqueta). Os furos das faces passam pelo `triangulate` do núcleo. As arestas são
//! as do modelo: a aresta `soft` e a `hidden` não saem, e a aresta solta (sem face) sai.
//!
//! **Limites deste passo.** Material com textura sai só com a cor média que o núcleo guarda (a
//! imagem fica de fora; ver `MaterialLivre::tem_textura`). Material que não existe no modelo deixa a
//! face sem material. Se o modelo passa do teto de cantos do núcleo (`over_corner_budget`), a malha
//! sai vazia e marcada como `incompleta`: o núcleo não desenha nada nesse caso, e a tela avisa.
//!
//! O resultado é função só da entrada: mesma entrada, mesma malha, na mesma ordem.

use std::collections::{BTreeMap, BTreeSet};

use glam::DVec3;
use sketchcraft::components::{Only, WFace};
use sketchcraft::geom;
use sketchcraft::model::Material;
use sketchcraft::nesting::MAX_EXPANDED;

use crate::seguro::ModeloLivre;
use crate::unidades::ponto_metros_para_mm;
use crate::veio;

/// Malha de um modelo livre, pronta para a cena.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MalhaLivre {
    /// Vértices em mm, no sistema local do objeto. Sem repetição: cada ponto aparece uma vez.
    pub vertices: Vec<[f64; 3]>,
    /// Triângulos (três vértices e o material), anti-horários visto de fora.
    pub triangulos: Vec<TrianguloLivre>,
    /// Arestas do modelo (dois vértices), sem as `soft` nem as `hidden`.
    pub arestas: Vec<[u32; 2]>,
    /// As arestas soltas: as de `arestas` que nenhuma face visível usa (uma linha sem face). Pares de índices em
    /// [`MalhaLivre::vertices`]. O núcleo diz quais são: a malha não as deduz dos triângulos, porque a triangulação
    /// de uma face com furo tem diagonais que são lados de triângulo e não são arestas do modelo.
    pub soltas: Vec<[u32; 2]>,
    /// Materiais usados pelos triângulos, na ordem em que aparecem.
    pub materiais: Vec<MaterialLivre>,
    /// O ponto da textura (mm) de cada canto de cada triângulo, na mesma ordem de `triangulos` e de `vertices` do
    /// triângulo. Vazia se nenhuma face visível tem material do projeto; senão, uma entrada por triângulo, com
    /// `[[0.0; 2]; 3]` nas faces que não são do projeto.
    pub uvs: Vec<[[f32; 2]; 3]>,
    /// `true` quando a malha não traz tudo o que o modelo tem (o modelo passa do teto de cantos ou de
    /// arestas do núcleo). A malha que sai então é vazia ou parcial, e quem usa precisa avisar.
    pub incompleta: bool,
}

/// Um triângulo: os três vértices (índices em [`MalhaLivre::vertices`]) e o material (índice em
/// [`MalhaLivre::materiais`]; `None` = sem material, vale a cor padrão).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrianguloLivre {
    pub vertices: [u32; 3],
    pub material: Option<u32>,
}

/// Aparência de um material do modelo livre. Só o que a cena usa nesta etapa.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialLivre {
    pub nome: String,
    /// Cor sRGB, 0 a 1 por canal. Para material com textura, é a cor média da imagem (o núcleo a guarda).
    pub cor: [f32; 3],
    /// 1 = opaco.
    pub opacidade: f32,
    /// 0 = espelho, 1 = fosco. `None`: o padrão decide pelo nome.
    pub rugosidade: Option<f32>,
    /// 0 = dielétrico, 1 = metal. `None`: o padrão decide pelo nome.
    pub metalico: Option<f32>,
    /// Vidro (passe transparente).
    pub vidro: bool,
    /// Intensidade da emissão (0 a 100), quando o material brilha.
    pub emissao: Option<f32>,
    /// O material tem imagem no modelo. Nesta etapa a imagem não é desenhada: vale a cor média.
    pub tem_textura: bool,
}

/// Malha de um modelo livre (ver a documentação do módulo).
pub fn malha_do_modelo(objeto: &ModeloLivre) -> MalhaLivre {
    let modelo = objeto.modelo();
    if modelo.over_corner_budget() {
        return MalhaLivre {
            incompleta: true,
            ..MalhaLivre::default()
        };
    }
    let mut c = Construtor::default();
    let faces = modelo.world_faces();
    let contornos = arestas_dos_contornos(&faces);
    let nomes = veio::nomes_do_projeto(modelo, &faces);
    let com_projeto = faces.iter().any(|f| veio::e_face_do_projeto(&nomes, f));
    let referenciais = if com_projeto {
        veio::referenciais(modelo, &faces, &nomes)
    } else {
        Vec::new()
    };
    for (indice, face) in faces.into_iter().enumerate() {
        let referencial = referenciais.get(indice).copied().flatten();
        if !ponto_finito(&face.outer) {
            continue;
        }
        let furos: Vec<Vec<DVec3>> = face
            .holes
            .into_iter()
            .filter(|h| h.len() >= 3 && ponto_finito(h))
            .collect();
        if face.outer.len() < 3 {
            continue;
        }
        let material = face
            .material
            .as_deref()
            .and_then(|nome| modelo.find_material(nome).map(|m| (nome, m)))
            .map(|(nome, m)| c.material(nome, m));
        for [a, b, d] in geom::triangulate(&face.outer, &furos, face.normal) {
            // Triângulo de área zero (ponto em linha) não se vê e não entra.
            if (b - a).cross(d - a).length_squared() == 0.0 {
                continue;
            }
            let vertices = [c.vertice(a), c.vertice(b), c.vertice(d)];
            c.triangulos.push(TrianguloLivre { vertices, material });
            if com_projeto {
                c.uvs.push(match referencial {
                    Some(r) => [r.uv_mm(a), r.uv_mm(b), r.uv_mm(d)],
                    None => [[0.0; 2]; 3],
                });
            }
        }
    }
    let mut incompleta = false;
    let arestas = modelo.world_edges();
    if arestas.len() >= MAX_EXPANDED {
        incompleta = true;
    }
    let mut soltas = Vec::new();
    for aresta in arestas {
        if aresta.soft || aresta.a == aresta.b || !ponto_finito(&[aresta.a, aresta.b]) {
            continue;
        }
        let par = [c.vertice(aresta.a), c.vertice(aresta.b)];
        c.arestas.push(par);
        if !contornos.contains(&par_de_chaves(
            chave_do_ponto(aresta.a),
            chave_do_ponto(aresta.b),
        )) {
            soltas.push(par);
        }
    }
    MalhaLivre {
        vertices: c.vertices,
        triangulos: c.triangulos,
        arestas: c.arestas,
        soltas,
        materiais: c.materiais,
        uvs: c.uvs,
        incompleta,
    }
}

/// Chave de um ponto (metros) para comparar vértices: os bits de cada coordenada em mm, com `-0.0` trocado por `0.0`,
/// para que o mesmo ponto nunca vire dois vértices. É a mesma chave que `Construtor::vertice` usa.
fn chave_do_ponto(p: DVec3) -> [u64; 3] {
    ponto_metros_para_mm(p).map(|x| (x + 0.0).to_bits())
}

/// Um par de vértices sem sentido: a aresta (a, b) é a mesma que (b, a).
fn par_de_chaves(a: [u64; 3], b: [u64; 3]) -> ([u64; 3], [u64; 3]) {
    if a <= b { (a, b) } else { (b, a) }
}

/// Os pares de vértices (pela chave de ponto) que são lado de algum contorno de face visível, o de fora e os dos
/// furos. Uma aresta do modelo que não está aqui não tem face: é solta.
fn arestas_dos_contornos(faces: &[WFace]) -> BTreeSet<([u64; 3], [u64; 3])> {
    let mut out = BTreeSet::new();
    for face in faces {
        for ciclo in std::iter::once(&face.outer).chain(face.holes.iter()) {
            if ciclo.len() < 2 {
                continue;
            }
            for (i, p) in ciclo.iter().enumerate() {
                let q = ciclo[(i + 1) % ciclo.len()];
                out.insert(par_de_chaves(chave_do_ponto(*p), chave_do_ponto(q)));
            }
        }
    }
    out
}

/// Medidas da caixa do modelo em mm (X, Y, Z), pelas faces de mundo. Mede uma colocação por vez (`Only::Inst`,
/// `Only::Faces`), e por isso vale também quando a malha sai incompleta: o teto de cantos do núcleo não se aplica
/// a um pedaço só. Cada colocação é medida e solta antes da próxima: o pico de memória é o de uma colocação, e não
/// o de todas juntas (um modelo com 100 cópias guardaria 100 vezes os cantos). `None` se não há face que se meça.
pub fn medidas_do_modelo_mm(objeto: &ModeloLivre) -> Option<[f64; 3]> {
    let modelo = objeto.modelo();
    let mut caixa: Option<(DVec3, DVec3)> = None;
    let mut incluir = |pontos: &mut dyn Iterator<Item = DVec3>| {
        for q in pontos.filter(|q| q.is_finite()) {
            caixa = Some(match caixa {
                None => (q, q),
                Some((lo, hi)) => (lo.min(q), hi.max(q)),
            });
        }
    };
    for id in modelo.instances.keys() {
        let mut cantos = modelo
            .world_faces_of(Only::Inst(*id))
            .into_iter()
            .flat_map(|f| f.outer);
        incluir(&mut cantos);
    }
    for id in modelo.faces.keys() {
        let mut cantos = modelo
            .world_faces_of(Only::Faces(*id, id + 1))
            .into_iter()
            .flat_map(|f| f.outer);
        incluir(&mut cantos);
    }
    let (lo, hi) = caixa?;
    let medida = (hi - lo) * 1000.0;
    Some([medida.x, medida.y, medida.z])
}

fn ponto_finito(pontos: &[DVec3]) -> bool {
    pontos.iter().all(|p| p.is_finite())
}

/// Acumula a malha: os vértices sem repetir e os materiais por nome, na ordem de chegada.
#[derive(Default)]
struct Construtor {
    vertices: Vec<[f64; 3]>,
    indice: BTreeMap<[u64; 3], u32>,
    triangulos: Vec<TrianguloLivre>,
    arestas: Vec<[u32; 2]>,
    materiais: Vec<MaterialLivre>,
    indice_materiais: BTreeMap<String, u32>,
    uvs: Vec<[[f32; 2]; 3]>,
}

impl Construtor {
    /// Índice do vértice (em mm), acrescentado se é novo. A chave é o bit a bit do ponto, com `-0.0`
    /// trocado por `0.0`, para que o mesmo ponto nunca vire dois vértices.
    fn vertice(&mut self, p: DVec3) -> u32 {
        let chave = chave_do_ponto(p);
        if let Some(&i) = self.indice.get(&chave) {
            return i;
        }
        let mm = ponto_metros_para_mm(p).map(|x| x + 0.0);
        let i = self.vertices.len() as u32;
        self.vertices.push(mm);
        self.indice.insert(chave, i);
        i
    }

    /// Índice do material pelo nome, acrescentado na primeira vez que aparece.
    fn material(&mut self, nome: &str, m: &Material) -> u32 {
        if let Some(&i) = self.indice_materiais.get(nome) {
            return i;
        }
        let i = self.materiais.len() as u32;
        self.materiais.push(MaterialLivre {
            nome: nome.to_string(),
            cor: m.color,
            opacidade: m.opacity,
            rugosidade: m.roughness,
            metalico: m.metalness,
            vidro: m.glass.unwrap_or(false),
            emissao: m.emission,
            tem_textura: m.texture.is_some(),
        });
        self.indice_materiais.insert(nome.to_string(), i);
        i
    }
}
