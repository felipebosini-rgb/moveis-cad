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

use std::collections::BTreeMap;

use glam::DVec3;
use sketchcraft::components::Only;
use sketchcraft::geom;
use sketchcraft::model::Material;
use sketchcraft::nesting::MAX_EXPANDED;

use crate::seguro::ModeloLivre;
use crate::unidades::ponto_metros_para_mm;

/// Malha de um modelo livre, pronta para a cena.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MalhaLivre {
    /// Vértices em mm, no sistema local do objeto. Sem repetição: cada ponto aparece uma vez.
    pub vertices: Vec<[f64; 3]>,
    /// Triângulos (três vértices e o material), anti-horários visto de fora.
    pub triangulos: Vec<TrianguloLivre>,
    /// Arestas do modelo (dois vértices), sem as `soft` nem as `hidden`.
    pub arestas: Vec<[u32; 2]>,
    /// Materiais usados pelos triângulos, na ordem em que aparecem.
    pub materiais: Vec<MaterialLivre>,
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
    for face in modelo.world_faces() {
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
        }
    }
    let mut incompleta = false;
    let arestas = modelo.world_edges();
    if arestas.len() >= MAX_EXPANDED {
        incompleta = true;
    }
    for aresta in arestas {
        if aresta.soft || aresta.a == aresta.b || !ponto_finito(&[aresta.a, aresta.b]) {
            continue;
        }
        let par = [c.vertice(aresta.a), c.vertice(aresta.b)];
        c.arestas.push(par);
    }
    MalhaLivre {
        vertices: c.vertices,
        triangulos: c.triangulos,
        arestas: c.arestas,
        materiais: c.materiais,
        incompleta,
    }
}

/// Medidas da caixa do modelo em mm (X, Y, Z), pelas faces de mundo. Mede uma colocação por vez (`Only::Inst`,
/// `Only::Faces`), e por isso vale também quando a malha sai incompleta: o teto de cantos do núcleo não se aplica
/// a um pedaço só, e só um pedaço fica na memória. `None` se o modelo não tem face que se meça.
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
    let mut pedacos: Vec<Vec<DVec3>> = Vec::new();
    for id in modelo.instances.keys() {
        pedacos.push(
            modelo
                .world_faces_of(Only::Inst(*id))
                .into_iter()
                .flat_map(|f| f.outer)
                .collect(),
        );
    }
    for id in modelo.faces.keys() {
        pedacos.push(
            modelo
                .world_faces_of(Only::Faces(*id, id + 1))
                .into_iter()
                .flat_map(|f| f.outer)
                .collect(),
        );
    }
    for pedaco in pedacos {
        incluir(&mut pedaco.into_iter());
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
}

impl Construtor {
    /// Índice do vértice (em mm), acrescentado se é novo. A chave é o bit a bit do ponto, com `-0.0`
    /// trocado por `0.0`, para que o mesmo ponto nunca vire dois vértices.
    fn vertice(&mut self, p: DVec3) -> u32 {
        let mm = ponto_metros_para_mm(p).map(|x| x + 0.0);
        let chave = mm.map(f64::to_bits);
        if let Some(&i) = self.indice.get(&chave) {
            return i;
        }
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
