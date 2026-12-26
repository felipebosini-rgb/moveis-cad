//! Junta as cenas pequenas numa cena inteira. Malhas,
//! texturas, materiais e curvas ganham número global na pós-ordem da árvore, como a OpenSKP registra; a
//! geometria solta da raiz vem por último.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex};

use openskp::face_groups::{find_material, sniff_image_mime};
use openskp::instanced_scene::{
    IDENTITY_GLTF, InstancedCurveResource, InstancedMeshResource, InstancedNode, InstancedScene,
    SceneBounds,
};
use openskp::instanced_scene_build::build_instanced_scene_raw;
use openskp::internal::{GeometryBuilder, RawDefinition, RawFace, RawInstance, RawMaterial};
use openskp::model::CoEdge;
use openskp::observability::{LogLevel, ParseStage, emit_log, emit_progress};
use openskp::scene::{GltfMaterial, SceneTexture};
use openskp::zip::ZipArchive;
use openskp::{EntityId, ParseOptions};

use super::arvore::Arvore;
use super::enxuto::Enxuto;
use super::geometria::{Montagem, Peca, guardar_avisos};
use super::{Leve, Reserva, copia_para_montagem, opcoes_internas};

/// Junta as peças na cena inteira. `arvore.cena` traz a árvore; cada nó recebe a malha, a curva e a camada
/// da sua peça, com números globais.
pub(super) fn juntar(
    dados: &[u8],
    e: &Enxuto,
    leve: &Leve,
    arvore: Arvore,
    montagem: Montagem,
    o: &ParseOptions,
) -> Result<InstancedScene, Reserva> {
    let Arvore {
        mut cena,
        contextos,
        ordem,
    } = arvore;
    let Montagem {
        mut pecas,
        raiz,
        mut avisos,
        com_faces,
    } = montagem;
    pecas.push(Peca {
        cena: raiz,
        nos: Vec::new(),
    });
    let raiz_peca = pecas.len() - 1;

    // Em qual peça e em qual posição da raiz da peça está cada contexto.
    let mut lugar: Vec<Option<(usize, usize)>> = vec![None; contextos.len()];
    for (p, peca) in pecas.iter().enumerate() {
        for (pos, &ci) in peca.nos.iter().enumerate() {
            lugar[ci] = Some((p, pos));
        }
    }

    let caminhos = caminhos_em_pos_ordem(&cena.scene_hierarchy);
    if caminhos.len() != ordem.len() {
        return Err(Reserva("árvore não bate com a ordem"));
    }

    let mut j = Juntar::novo(&pecas);
    for (q, (caminho, entrada)) in caminhos.iter().zip(&ordem).enumerate() {
        // Consulta de cancelamento a cada 1000 nós. Não é `TlvWalk`: a varredura acabou antes da junção.
        if q % 1000 == 0 {
            emit_progress(o, ParseStage::BuildScene, 0, 1);
        }
        let Some(ci) = *entrada else { continue };
        let Some((p, pos)) = lugar[ci] else { continue };
        let ctx = &contextos[ci];
        let (malha_local, curva_local, camada_local) = {
            let no = &pecas[p].cena.scene_hierarchy.children[pos];
            (
                no.mesh_resource_id.clone(),
                no.curve_resource_id.clone(),
                no.layer.clone(),
            )
        };
        let material = find_material(&leve.cru, ctx.material);
        let tex = if com_faces.contains(&ctx.definicao) {
            j.textura_herdada(material)
        } else {
            None
        };
        let no_global = no_em_caminho(&mut cena.scene_hierarchy, caminho);
        if let Some(id) = malha_local {
            let g = j.malha(&mut pecas, p, indice_do_nome(&id, "mesh_")?, tex)?;
            no_global.mesh_resource_id = Some(format!("mesh_{g}"));
        }
        if let Some(id) = curva_local {
            let g = j.curva(&mut pecas, p, indice_do_nome(&id, "curve_")?)?;
            no_global.curve_resource_id = Some(format!("curve_{g}"));
        }
        if no_global.layer == "Layer0" && no_global.children.is_empty() {
            no_global.layer = camada_local;
        }
    }

    // A geometria solta da raiz, por último.
    let (malha_raiz, curva_raiz) = {
        let no = &pecas[raiz_peca].cena.scene_hierarchy;
        (no.mesh_resource_id.clone(), no.curve_resource_id.clone())
    };
    if let Some(id) = malha_raiz {
        let g = j.malha(&mut pecas, raiz_peca, indice_do_nome(&id, "mesh_")?, None)?;
        cena.scene_hierarchy.mesh_resource_id = Some(format!("mesh_{g}"));
    }
    if let Some(id) = curva_raiz {
        let g = j.curva(&mut pecas, raiz_peca, indice_do_nome(&id, "curve_")?)?;
        cena.scene_hierarchy.curve_resource_id = Some(format!("curve_{g}"));
    }

    let mut texturas = std::mem::take(&mut j.texturas);
    cena.bounds = limites(&cena.scene_hierarchy, &j.malhas);
    cena.mesh_resources = std::mem::take(&mut j.malhas);
    cena.curve_resources = std::mem::take(&mut j.curvas);
    cena.gltf_materials = std::mem::take(&mut j.materiais);
    // A decisão de tingir sai desta variável, e `tingir` recebe a mesma. Com tinta, a lista fica com as marcas
    // até `tingir` trocá-las pela cena pintada. Sem tinta, as marcas viram imagens aqui.
    let com_tinta = cena.gltf_materials.iter().any(|m| pede_tinta(&texturas, m));
    if !com_tinta {
        trocar_marcas_por_imagens(dados, e, &mut texturas)?;
    }
    cena.textures = texturas;
    // Sem tingimento, a lista de texturas é a que a junção registrou: toda textura local de peça tem de
    // ter ganhado número global. Com tingimento, a conferência é feita depois da cena pintada.
    if !com_tinta {
        conferir_texturas(&j.textura_de)?;
    }
    // As peças saem da memória antes da cena de tingimento, como o modelo já saiu na leitura.
    drop(pecas);
    tingir(dados, e, leve, &mut cena, o, &mut avisos, com_tinta)?;
    conferir_sem_marcas(&cena.textures, e)?;

    for aviso in &avisos {
        emit_log(o, LogLevel::Warning, aviso);
    }
    Ok(cena)
}

/// O que já foi registrado no global, e a ligação de cada recurso local com o número global.
struct Juntar {
    malhas: Vec<InstancedMeshResource>,
    curvas: Vec<InstancedCurveResource>,
    materiais: Vec<GltfMaterial>,
    texturas: Vec<SceneTexture>,
    textura_por_marca: HashMap<Vec<u8>, usize>,
    /// Texturas herdadas, pelo conteúdo (a marca), na ordem da primeira aparição.
    herdadas: HashMap<Vec<u8>, usize>,
    /// As mesmas texturas herdadas, pelo endereço e pelo tamanho dos bytes, para não comparar o conteúdo a cada nó.
    /// O ponteiro é estável porque os materiais vivem em `leve.cru` durante a junção.
    herdadas_por_endereco: HashMap<(usize, usize), usize>,
    /// Por peça, por malha/curva/textura/material locais: o número global, quando já registrado.
    malha_de: Vec<Vec<Option<usize>>>,
    curva_de: Vec<Vec<Option<usize>>>,
    textura_de: Vec<Vec<Option<usize>>>,
    material_de: Vec<Vec<Option<usize>>>,
}

impl Juntar {
    fn novo(pecas: &[Peca]) -> Self {
        Self {
            malhas: Vec::new(),
            curvas: Vec::new(),
            materiais: Vec::new(),
            texturas: Vec::new(),
            textura_por_marca: HashMap::new(),
            herdadas: HashMap::new(),
            herdadas_por_endereco: HashMap::new(),
            malha_de: pecas
                .iter()
                .map(|p| vec![None; p.cena.mesh_resources.len()])
                .collect(),
            curva_de: pecas
                .iter()
                .map(|p| vec![None; p.cena.curve_resources.len()])
                .collect(),
            textura_de: pecas
                .iter()
                .map(|p| vec![None; p.cena.textures.len()])
                .collect(),
            material_de: pecas
                .iter()
                .map(|p| vec![None; p.cena.gltf_materials.len()])
                .collect(),
        }
    }

    /// Número global da textura herdada (pela ordem da primeira aparição no percurso). `None` sem textura
    /// com dados. Chamado em cada nó cuja definição tem face.
    fn textura_herdada(&mut self, material: Option<&RawMaterial>) -> Option<usize> {
        let dados = material?.texture.as_ref()?.data.as_deref()?;
        if dados.is_empty() {
            return None;
        }
        // Primeiro pelo endereço e pelo tamanho. Só na falta, pelo conteúdo: `to_vec` só ao inserir.
        let chave = (dados.as_ptr() as usize, dados.len());
        if let Some(&n) = self.herdadas_por_endereco.get(&chave) {
            return Some(n);
        }
        let n = match self.herdadas.get(dados) {
            Some(&n) => n,
            None => {
                let novo = self.herdadas.len();
                self.herdadas.insert(dados.to_vec(), novo);
                novo
            }
        };
        self.herdadas_por_endereco.insert(chave, n);
        Some(n)
    }

    /// Textura local para global, pela marca (os bytes). Registra na primeira vez.
    fn textura(&mut self, pecas: &[Peca], p: usize, t: usize) -> Result<usize, Reserva> {
        if let Some(g) = self.textura_de[p][t] {
            return Ok(g);
        }
        let local = pecas[p]
            .cena
            .textures
            .get(t)
            .ok_or(Reserva("textura fora da peça"))?;
        let existente = self.textura_por_marca.get(&local.data).copied();
        let g = match existente {
            Some(g) => g,
            None => {
                let g = self.texturas.len();
                self.textura_por_marca.insert(local.data.clone(), g);
                self.texturas.push(local.clone());
                g
            }
        };
        self.textura_de[p][t] = Some(g);
        Ok(g)
    }

    /// Material local para global: traduz a textura, e o material igual a um já registrado é reaproveitado.
    fn material(&mut self, pecas: &[Peca], p: usize, m: usize) -> Result<usize, Reserva> {
        if let Some(g) = self.material_de[p][m] {
            return Ok(g);
        }
        let mut global = pecas[p]
            .cena
            .gltf_materials
            .get(m)
            .ok_or(Reserva("material fora da peça"))?
            .clone();
        if let Some(t) = global.pbr_metallic_roughness.base_color_texture {
            global.pbr_metallic_roughness.base_color_texture = Some(self.textura(pecas, p, t)?);
        }
        let g = match self.materiais.iter().position(|x| *x == global) {
            Some(g) => g,
            None => {
                self.materiais.push(global);
                self.materiais.len() - 1
            }
        };
        self.material_de[p][m] = Some(g);
        Ok(g)
    }

    /// Malha local para global, na primeira vez. `tex_herdada` é o número global da textura herdada do nó que
    /// pediu a malha; a chave troca o número local pelo global.
    fn malha(
        &mut self,
        pecas: &mut [Peca],
        p: usize,
        m: usize,
        tex_herdada: Option<usize>,
    ) -> Result<usize, Reserva> {
        if let Some(g) = self.malha_de[p][m] {
            return Ok(g);
        }
        let mut recurso = std::mem::take(
            pecas[p]
                .cena
                .mesh_resources
                .get_mut(m)
                .ok_or(Reserva("malha fora da peça"))?,
        );

        let mut usadas = BTreeSet::new();
        for prim in &recurso.primitives {
            let mat = pecas[p]
                .cena
                .gltf_materials
                .get(prim.material_index)
                .ok_or(Reserva("material fora da peça"))?;
            if let Some(t) = mat.pbr_metallic_roughness.base_color_texture {
                usadas.insert(t);
            }
        }
        for t in usadas {
            self.textura(pecas, p, t)?;
        }
        for i in 0..recurso.primitives.len() {
            let local = recurso.primitives[i].material_index;
            recurso.primitives[i].material_index = self.material(pecas, p, local)?;
        }

        let chave = std::mem::take(&mut recurso.variant_key);
        recurso.variant_key = match tex_herdada {
            Some(n) => {
                trocar_indice_de_textura(&chave, n).ok_or(Reserva("chave sem textura herdada"))?
            }
            None => chave,
        };
        let g = self.malhas.len();
        recurso.id = format!("mesh_{g}");
        self.malhas.push(recurso);
        self.malha_de[p][m] = Some(g);
        Ok(g)
    }

    /// Curva local para global, na primeira vez.
    fn curva(&mut self, pecas: &mut [Peca], p: usize, c: usize) -> Result<usize, Reserva> {
        if let Some(g) = self.curva_de[p][c] {
            return Ok(g);
        }
        let mut recurso = std::mem::take(
            pecas[p]
                .cena
                .curve_resources
                .get_mut(c)
                .ok_or(Reserva("curva fora da peça"))?,
        );
        let g = self.curvas.len();
        recurso.id = format!("curve_{g}");
        self.curvas.push(recurso);
        self.curva_de[p][c] = Some(g);
        Ok(g)
    }
}

/// Troca o número de `:tex:N:` (o último da chave) pelo global. `None` se não há esse trecho.
fn trocar_indice_de_textura(chave: &str, novo: usize) -> Option<String> {
    let inicio = chave.rfind(":tex:")? + ":tex:".len();
    let resto = &chave[inicio..];
    let fim = resto.find(':')?;
    resto[..fim].parse::<usize>().ok()?;
    Some(format!("{}{}{}", &chave[..inicio], novo, &resto[fim..]))
}

/// O número depois do prefixo (`mesh_`, `curve_`), que é a posição do recurso na peça.
fn indice_do_nome(nome: &str, prefixo: &str) -> Result<usize, Reserva> {
    nome.strip_prefix(prefixo)
        .and_then(|n| n.parse::<usize>().ok())
        .ok_or(Reserva("nome de recurso fora do padrão"))
}

/// Caminhos (índices de filho desde a raiz) de todos os nós, menos a raiz, em pós-ordem. Sem recursão.
fn caminhos_em_pos_ordem(raiz: &InstancedNode) -> Vec<Vec<usize>> {
    let mut lista = Vec::new();
    let mut pilha: Vec<Vec<usize>> = vec![Vec::new()];
    while let Some(caminho) = pilha.pop() {
        let no = no_em_caminho_ref(raiz, &caminho);
        for i in 0..no.children.len() {
            let mut filho = caminho.clone();
            filho.push(i);
            pilha.push(filho);
        }
        lista.push(caminho);
    }
    // Pré-ordem com os filhos da direita para a esquerda, invertida, dá a pós-ordem com os filhos na ordem.
    lista.reverse();
    lista.pop();
    lista
}

fn no_em_caminho_ref<'a>(raiz: &'a InstancedNode, caminho: &[usize]) -> &'a InstancedNode {
    let mut no = raiz;
    for &i in caminho {
        no = &no.children[i];
    }
    no
}

fn no_em_caminho<'a>(raiz: &'a mut InstancedNode, caminho: &[usize]) -> &'a mut InstancedNode {
    let mut no = raiz;
    for &i in caminho {
        no = &mut no.children[i];
    }
    no
}

/// Troca as marcas pelos bytes da imagem, lidos do ZIP original.
fn trocar_marcas_por_imagens(
    dados: &[u8],
    e: &Enxuto,
    texturas: &mut [SceneTexture],
) -> Result<(), Reserva> {
    if texturas.is_empty() {
        return Ok(());
    }
    let inicio = inicio_do_zip(dados).ok_or(Reserva("sem início de ZIP"))?;
    let zip = ZipArchive::new(&dados[inicio..]).map_err(|_| Reserva("ZIP ilegível"))?;
    for t in texturas.iter_mut() {
        let entrada = e
            .imagens
            .iter()
            .find(|im| im.marca == t.data)
            .ok_or(Reserva("marca sem imagem"))?
            .entrada;
        t.data = zip
            .extract(entrada)
            .map_err(|_| Reserva("imagem ilegível"))?;
    }
    Ok(())
}

/// Início do ZIP no arquivo original, como em `enxuto.rs`.
fn inicio_do_zip(d: &[u8]) -> Option<usize> {
    (0..4096).find(|&i| d.get(i..i + 4) == Some(b"PK\x03\x04".as_slice()))
}

/// Caixa envolvente da cena como fica colocada (metros, Y para cima). A mesma conta de `scene_bounds` da
/// OpenSKP, sem recursão.
fn limites(raiz: &InstancedNode, malhas: &[InstancedMeshResource]) -> Option<SceneBounds> {
    let por_id: HashMap<&str, &InstancedMeshResource> =
        malhas.iter().map(|r| (r.id.as_str(), r)).collect();
    let mut cache: CacheDeCaixas = HashMap::new();
    let mut b_min = [f64::INFINITY; 3];
    let mut b_max = [f64::NEG_INFINITY; 3];
    let mut pilha: Vec<(&InstancedNode, [f64; 16])> = vec![(raiz, IDENTITY_GLTF)];
    while let Some((no, pai)) = pilha.pop() {
        let mundo = mul4(&pai, &no.matrix);
        if let Some((lo, hi)) = no
            .mesh_resource_id
            .as_ref()
            .and_then(|id| caixa_local(id, &por_id, &mut cache))
        {
            {
                for c in 0..8 {
                    let x = if c & 1 != 0 { hi[0] } else { lo[0] };
                    let y = if c & 2 != 0 { hi[1] } else { lo[1] };
                    let z = if c & 4 != 0 { hi[2] } else { lo[2] };
                    let w = [
                        mundo[0] * x + mundo[4] * y + mundo[8] * z + mundo[12],
                        mundo[1] * x + mundo[5] * y + mundo[9] * z + mundo[13],
                        mundo[2] * x + mundo[6] * y + mundo[10] * z + mundo[14],
                    ];
                    for k in 0..3 {
                        if w[k] < b_min[k] {
                            b_min[k] = w[k];
                        }
                    }
                    for k in 0..3 {
                        if w[k] > b_max[k] {
                            b_max[k] = w[k];
                        }
                    }
                }
            }
        }
        for filho in &no.children {
            pilha.push((filho, mundo));
        }
    }
    if b_min[0].is_infinite() {
        return None;
    }
    Some(SceneBounds {
        min: b_min,
        max: b_max,
        size: [
            b_max[0] - b_min[0],
            b_max[1] - b_min[1],
            b_max[2] - b_min[2],
        ],
        center: [
            (b_min[0] + b_max[0]) / 2.0,
            (b_min[1] + b_max[1]) / 2.0,
            (b_min[2] + b_max[2]) / 2.0,
        ],
    })
}

/// Caixa de uma malha no próprio espaço (metros). `None` quando a malha não tem vértice.
type CaixaLocal = Option<([f64; 3], [f64; 3])>;

/// Caixas já calculadas, por id de malha.
type CacheDeCaixas = HashMap<String, CaixaLocal>;

fn caixa_local(
    id: &str,
    por_id: &HashMap<&str, &InstancedMeshResource>,
    cache: &mut CacheDeCaixas,
) -> CaixaLocal {
    if let Some(c) = cache.get(id) {
        return *c;
    }
    let mut achado = None;
    if let Some(res) = por_id.get(id) {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for prim in &res.primitives {
            let mut i = 0;
            while i + 2 < prim.positions.len() {
                for k in 0..3 {
                    let v = f64::from(prim.positions[i + k]);
                    if v < lo[k] {
                        lo[k] = v;
                    }
                    if v > hi[k] {
                        hi[k] = v;
                    }
                }
                i += 3;
            }
        }
        if !lo[0].is_infinite() {
            achado = Some((lo, hi));
        }
    }
    cache.insert(id.to_owned(), achado);
    achado
}

/// Cópia de `mul4` da OpenSKP (privada lá): o mesmo produto e a mesma ordem de somas.
fn mul4(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut out = [0.0; 16];
    for col in 0..4 {
        for row in 0..4 {
            let mut s = 0.0;
            for k in 0..4 {
                s += a[k * 4 + row] * b[col * 4 + k];
            }
            out[col * 4 + row] = s;
        }
    }
    out
}

/// Material que pede tinta: colorido e com textura PNG. `texturas` são as da cena, com a marca ou a imagem real:
/// as duas trazem a mesma assinatura do formato.
fn pede_tinta(texturas: &[SceneTexture], m: &GltfMaterial) -> bool {
    m.colorized
        && m.pbr_metallic_roughness
            .base_color_texture
            .and_then(|t| texturas.get(t))
            .and_then(|t| sniff_image_mime(&t.data))
            == Some("image/png")
}

/// Cena de tingimento, como a OpenSKP faz no fim da leitura: uma definição com um triângulo por nome de
/// material que pede tinta (uma vez por nome), com as imagens reais, e uma instância na raiz. Para cada
/// material global de mesmo nome copia a textura, a cor e o tipo de tinta; as texturas passam a ser as dela.
fn tingir(
    dados: &[u8],
    e: &Enxuto,
    leve: &Leve,
    cena: &mut InstancedScene,
    o: &ParseOptions,
    avisos: &mut Vec<String>,
    com_tinta: bool,
) -> Result<(), Reserva> {
    emit_progress(o, ParseStage::BuildScene, 0, 1);
    // A decisão é a de `juntar`, tomada com as marcas: aqui só se segue.
    if !com_tinta {
        return Ok(());
    }
    // Todo material com textura entra, e não só o colorido: a lista de texturas da cena passa a ser a daqui.
    let mut vistos = BTreeSet::new();
    let mut tintas: Vec<(String, EntityId)> = Vec::new();
    for m in &cena.gltf_materials {
        let com_textura = m.pbr_metallic_roughness.base_color_texture.is_some();
        if !com_textura || !vistos.insert(m.name.clone()) {
            continue;
        }
        let id = leve
            .cru
            .material_id_to_name
            .keys()
            .copied()
            .find(|&id| find_material(&leve.cru, Some(id)).is_some_and(|x| x.name == m.name))
            .ok_or(Reserva("material tingido sem id"))?;
        tintas.push((m.name.clone(), id));
    }
    if tintas.is_empty() {
        return Ok(());
    }

    // Só os materiais de `tintas` ganham a imagem real; os outros ficam sem dados de textura. Cada marca é lida do
    // ZIP uma vez, mesmo que mais de um material a use.
    let nomes_de_tinta: BTreeSet<&str> = tintas.iter().map(|(nome, _)| nome.as_str()).collect();
    let inicio = inicio_do_zip(dados).ok_or(Reserva("sem início de ZIP"))?;
    let zip = ZipArchive::new(&dados[inicio..]).map_err(|_| Reserva("ZIP ilegível"))?;
    let mut lidas: HashMap<Vec<u8>, Option<Vec<u8>>> = HashMap::new();
    let mut imagem = |marca: &[u8]| -> Result<Option<Vec<u8>>, Reserva> {
        if let Some(lida) = lidas.get(marca) {
            return Ok(lida.clone());
        }
        let lida = match e.imagens.iter().find(|im| im.marca == marca) {
            Some(im) => Some(
                zip.extract(im.entrada)
                    .map_err(|_| Reserva("imagem ilegível"))?,
            ),
            None => None,
        };
        lidas.insert(marca.to_vec(), lida.clone());
        Ok(lida)
    };
    let mut feitos: HashMap<*const RawMaterial, Arc<RawMaterial>> = HashMap::new();
    let mut reais = |mapa: &BTreeMap<String, Arc<RawMaterial>>| {
        let mut saida = BTreeMap::new();
        for (nome, m) in mapa {
            let ptr = Arc::as_ptr(m);
            let novo = match feitos.get(&ptr) {
                Some(a) => Arc::clone(a),
                None => {
                    let a = Arc::new(if nomes_de_tinta.contains(m.name.as_str()) {
                        material_com_imagem_real(m, &mut imagem)?
                    } else {
                        material_sem_imagem(m)
                    });
                    feitos.insert(ptr, Arc::clone(&a));
                    a
                }
            };
            saida.insert(nome.clone(), novo);
        }
        Ok::<_, Reserva>(saida)
    };
    let mut cru = copia_para_montagem(&leve.cru, true);
    cru.root = RawDefinition::root();
    cru.materials = reais(&leve.cru.materials)?;
    cru.materials_by_folder = reais(&leve.cru.materials_by_folder)?;

    let mut definicoes = BTreeMap::new();
    let mut instancias = Vec::new();
    for (k, (_, material)) in tintas.iter().enumerate() {
        let id_def = k as EntityId + 1;
        let mut builder = GeometryBuilder {
            vertices: BTreeMap::from([
                (1, [0.0, 0.0, 0.0]),
                (2, [1.0, 0.0, 0.0]),
                (3, [0.0, 1.0, 0.0]),
            ]),
            edges: BTreeMap::from([
                (1, (Some(1), Some(2))),
                (2, (Some(2), Some(3))),
                (3, (Some(3), Some(1))),
            ]),
            ..Default::default()
        };
        let volta = |edge_id| CoEdge {
            edge_id,
            orientation: 1,
        };
        builder.add_face(
            1,
            RawFace {
                loops: vec![vec![volta(1), volta(2), volta(3)]],
                normal: [0.0, 0.0, 1.0],
                material_id: Some(*material),
                back_material_id: Some(*material),
                ..Default::default()
            },
        );
        definicoes.insert(
            id_def,
            RawDefinition {
                name: format!("tinta{k}"),
                builder,
                ..Default::default()
            },
        );
        instancias.push(RawInstance {
            ref_idx: Some(id_def),
            ..Default::default()
        });
    }
    cru.definitions = definicoes;
    cru.root.builder.instances = instancias;

    let avisos_da_tinta = Arc::new(Mutex::new(Vec::<String>::new()));
    let opcoes = opcoes_internas(o, Some(guardar_avisos(&avisos_da_tinta, false)));
    let pintada = build_instanced_scene_raw(cru, &opcoes)
        .map_err(|_| Reserva("a OpenSKP recusou uma parte"))?;

    for m in cena.gltf_materials.iter_mut() {
        if let Some(p) = pintada.gltf_materials.iter().find(|p| p.name == m.name) {
            m.pbr_metallic_roughness.base_color_texture =
                p.pbr_metallic_roughness.base_color_texture;
            m.colorized = p.colorized;
            m.colorize_type = p.colorize_type;
            m.texture_avg_color = p.texture_avg_color;
        }
    }
    cena.textures = pintada.textures;

    let vindos = avisos_da_tinta
        .lock()
        .map(|v| v.clone())
        .unwrap_or_default();
    for aviso in vindos {
        if !avisos.contains(&aviso) {
            avisos.push(aviso);
        }
    }
    Ok(())
}

/// Sem tingimento, toda textura local de peça tem de ter ganhado número global. Se alguma não ganhou, a
/// OpenSKP a registrou antes de saber que a face virou triângulo: a reserva.
fn conferir_texturas(textura_de: &[Vec<Option<usize>>]) -> Result<(), Reserva> {
    if textura_de.iter().flatten().any(Option::is_none) {
        return Err(Reserva("textura sem triângulo"));
    }
    Ok(())
}

/// Na cena final nenhuma textura pode ser marca: uma marca que sobra é imagem que a junção não trocou.
fn conferir_sem_marcas(texturas: &[SceneTexture], e: &Enxuto) -> Result<(), Reserva> {
    let marcas: HashSet<&[u8]> = e.imagens.iter().map(|im| im.marca.as_slice()).collect();
    if texturas.iter().any(|t| marcas.contains(t.data.as_slice())) {
        return Err(Reserva("marca sem imagem"));
    }
    Ok(())
}

/// Troca a marca de uma imagem pelos bytes de verdade.
type LerImagem<'a> = dyn FnMut(&[u8]) -> Result<Option<Vec<u8>>, Reserva> + 'a;

/// Cópia do material com a imagem real no lugar da marca. Quem não é marca fica como está.
fn material_com_imagem_real(
    m: &RawMaterial,
    imagem: &mut LerImagem<'_>,
) -> Result<RawMaterial, Reserva> {
    let mut novo = m.clone();
    let marca = novo.texture.as_ref().and_then(|t| t.data.clone());
    if let Some(marca) = marca
        && let Some(real) = imagem(&marca)?
        && let Some(t) = novo.texture.as_mut()
    {
        t.data = Some(real);
    }
    Ok(novo)
}

/// Cópia do material sem os dados da textura: a tinta não usa esse material, então a imagem não é lida.
fn material_sem_imagem(m: &RawMaterial) -> RawMaterial {
    let mut novo = m.clone();
    if let Some(t) = novo.texture.as_mut() {
        t.data = None;
    }
    novo
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn textura_sem_triangulo_pede_reserva() {
        assert!(conferir_texturas(&[vec![Some(0), Some(1)], vec![]]).is_ok());
        assert!(matches!(
            conferir_texturas(&[vec![Some(0), None]]),
            Err(Reserva("textura sem triângulo"))
        ));
    }

    #[test]
    fn marca_que_sobra_na_cena_pede_reserva() {
        use crate::duas_passadas::enxuto::Imagem;
        let e = Enxuto {
            bytes: Vec::new(),
            modelo: Vec::new(),
            definicoes: Vec::new(),
            imagens: vec![Imagem {
                entrada: 0,
                marca: b"marca-1".to_vec(),
            }],
        };
        let textura = |dados: &[u8]| SceneTexture {
            data: dados.to_vec(),
            mime_type: String::new(),
            filename: String::new(),
        };
        assert!(conferir_sem_marcas(&[textura(b"imagem-real")], &e).is_ok());
        assert!(matches!(
            conferir_sem_marcas(&[textura(b"imagem-real"), textura(b"marca-1")], &e),
            Err(Reserva("marca sem imagem"))
        ));
    }
}
