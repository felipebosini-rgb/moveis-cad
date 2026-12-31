//! Escritor de `.glb` (glTF 2.0 binário) para o motor de render externo.
//!
//! Triângulos soltos (posições, índices e, quando a peça tem textura, coordenadas de textura) e
//! um material PBR de metal/rugosidade por peça. Cada [`PecaRender`] vira um nó com uma malha de
//! uma primitiva. As imagens (PNG) não entram no `.glb`: ele só cita o nome delas, e os arquivos
//! ficam na mesma pasta.

use serde_json::{Value, json};

/// Os arquivos PNG de um material. Cada campo é só o nome do arquivo (sem pasta), que fica na
/// mesma pasta do `.glb`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TexturasDoMaterial {
    /// Cor base (sRGB). Multiplica o `cor_linear` do material (que é branco quando há cor).
    pub cor: Option<String>,
    /// Rugosidade no canal G (o metal vem do fator, no canal B vai 255).
    pub rugosidade: Option<String>,
    /// Normal em convenção OpenGL (vermelho para a direita, verde para o topo da imagem).
    pub relevo: Option<String>,
}

/// Material PBR simples. A cor é a **cor base linear** (como no glTF), não sRGB.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialRender {
    pub nome: String,
    /// Cor base RGBA linear, 0..1.
    pub cor_linear: [f32; 4],
    pub rugosidade: f32,
    pub metalico: f32,
    pub texturas: TexturasDoMaterial,
}

impl MaterialRender {
    /// Material a partir de uma cor sRGB de 8 bits (a cor que a vista 3D usa), sem textura.
    pub fn de_srgb(nome: impl Into<String>, cor: [u8; 4], rugosidade: f32, metalico: f32) -> Self {
        let linear = |c: u8| {
            let s = f32::from(c) / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        Self {
            nome: nome.into(),
            cor_linear: [
                linear(cor[0]),
                linear(cor[1]),
                linear(cor[2]),
                f32::from(cor[3]) / 255.0,
            ],
            rugosidade,
            metalico,
            texturas: TexturasDoMaterial::default(),
        }
    }
}

/// Uma peça: triângulos no espaço glTF (metros, Y para cima) com um material.
#[derive(Clone, Debug, PartialEq)]
pub struct PecaRender {
    pub nome: String,
    pub material: MaterialRender,
    /// Triângulos (três cantos de três coordenadas cada), no sentido anti-horário visto de fora.
    pub triangulos: Vec<[[f32; 3]; 3]>,
    /// Coordenadas de textura de cada canto de cada triângulo: vazio (sem textura), ou um por
    /// triângulo. Convenção do glTF: `v = 0` é a linha de cima da imagem.
    pub uvs: Vec<[[f32; 2]; 3]>,
}

fn alinhar4(v: &mut Vec<u8>, preenchimento: u8) {
    while !v.len().is_multiple_of(4) {
        v.push(preenchimento);
    }
}

/// Índice da imagem `nome` na lista de imagens do arquivo; entra na lista na primeira vez.
fn indice_da_imagem(imagens: &mut Vec<String>, nome: &str) -> usize {
    match imagens.iter().position(|n| n == nome) {
        Some(i) => i,
        None => {
            imagens.push(nome.to_string());
            imagens.len() - 1
        }
    }
}

/// O JSON de um material. Cada textura usada entra na lista de imagens (uma vez só por nome).
fn material_json(m: &MaterialRender, imagens: &mut Vec<String>) -> Value {
    let mut pbr = json!({
        "baseColorFactor": m.cor_linear,
        "metallicFactor": m.metalico,
        "roughnessFactor": m.rugosidade,
    });
    if let Some(nome) = &m.texturas.cor {
        pbr["baseColorTexture"] = json!({ "index": indice_da_imagem(imagens, nome) });
    }
    if let Some(nome) = &m.texturas.rugosidade {
        pbr["metallicRoughnessTexture"] = json!({ "index": indice_da_imagem(imagens, nome) });
    }
    let mut material = json!({
        "name": m.nome,
        "pbrMetallicRoughness": pbr,
        "doubleSided": true,
    });
    if let Some(nome) = &m.texturas.relevo {
        material["normalTexture"] = json!({ "index": indice_da_imagem(imagens, nome) });
    }
    material
}

/// Monta o `.glb`. Peças sem triângulo são ignoradas. Materiais iguais (mesmo nome e mesmos
/// valores) são aproveitados uma vez só.
///
/// # Panics
///
/// Se uma peça tem `uvs` mas não um por triângulo. Se o arquivo passar de 4 GiB (limite do
/// formato glTF binário, que guarda os tamanhos em 32 bits). Uma cena de obra fica ordens de
/// grandeza abaixo disso.
pub fn escrever_glb(pecas: &[PecaRender]) -> Vec<u8> {
    let mut bin: Vec<u8> = Vec::new();
    let mut vistas: Vec<Value> = Vec::new();
    let mut acessores: Vec<Value> = Vec::new();
    let mut materiais: Vec<Value> = Vec::new();
    let mut malhas: Vec<Value> = Vec::new();
    let mut nos: Vec<Value> = Vec::new();
    let mut usados: Vec<(&MaterialRender, usize)> = Vec::new();
    let mut imagens: Vec<String> = Vec::new();

    for peca in pecas.iter().filter(|p| !p.triangulos.is_empty()) {
        let indice_material = match usados.iter().find(|(m, _)| **m == peca.material) {
            Some((_, i)) => *i,
            None => {
                let i = materiais.len();
                materiais.push(material_json(&peca.material, &mut imagens));
                usados.push((&peca.material, i));
                i
            }
        };

        // Vértices soltos (três por triângulo): o sombreado é por face.
        let n_vertices = peca.triangulos.len() * 3;
        let (mut minimo, mut maximo) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        let inicio_posicoes = bin.len();
        for tri in &peca.triangulos {
            for p in tri {
                for k in 0..3 {
                    minimo[k] = minimo[k].min(p[k]);
                    maximo[k] = maximo[k].max(p[k]);
                    bin.extend_from_slice(&p[k].to_le_bytes());
                }
            }
        }
        let vista_posicoes = vistas.len();
        vistas.push(json!({
            "buffer": 0, "byteOffset": inicio_posicoes,
            "byteLength": bin.len() - inicio_posicoes, "target": 34962,
        }));
        let acessor_posicoes = acessores.len();
        acessores.push(json!({
            "bufferView": vista_posicoes, "componentType": 5126, "count": n_vertices,
            "type": "VEC3", "min": minimo, "max": maximo,
        }));

        let acessor_uvs = if peca.uvs.is_empty() {
            None
        } else {
            assert_eq!(
                peca.uvs.len(),
                peca.triangulos.len(),
                "uma coordenada de textura por triângulo"
            );
            let inicio_uvs = bin.len();
            for tri in &peca.uvs {
                for uv in tri {
                    bin.extend_from_slice(&uv[0].to_le_bytes());
                    bin.extend_from_slice(&uv[1].to_le_bytes());
                }
            }
            let vista_uvs = vistas.len();
            vistas.push(json!({
                "buffer": 0, "byteOffset": inicio_uvs,
                "byteLength": bin.len() - inicio_uvs, "target": 34962,
            }));
            acessores.push(json!({
                "bufferView": vista_uvs, "componentType": 5126, "count": n_vertices,
                "type": "VEC2",
            }));
            Some(acessores.len() - 1)
        };

        alinhar4(&mut bin, 0);
        let inicio_indices = bin.len();
        for i in 0..n_vertices as u32 {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        let vista_indices = vistas.len();
        vistas.push(json!({
            "buffer": 0, "byteOffset": inicio_indices,
            "byteLength": bin.len() - inicio_indices, "target": 34963,
        }));
        let acessor_indices = acessores.len();
        acessores.push(json!({
            "bufferView": vista_indices, "componentType": 5125, "count": n_vertices,
            "type": "SCALAR",
        }));

        let mut atributos = json!({ "POSITION": acessor_posicoes });
        if let Some(uvs) = acessor_uvs {
            atributos["TEXCOORD_0"] = json!(uvs);
        }
        let malha = malhas.len();
        malhas.push(json!({
            "name": peca.nome,
            "primitives": [{
                "attributes": atributos,
                "indices": acessor_indices,
                "material": indice_material,
                "mode": 4,
            }],
        }));
        nos.push(json!({ "name": peca.nome, "mesh": malha }));
    }

    let n_nos = nos.len();
    let mut raiz = json!({
        "asset": { "version": "2.0", "generator": "axiordos-arq render-cena" },
        "scene": 0,
        "scenes": [{ "nodes": (0..n_nos).collect::<Vec<_>>() }],
        "nodes": nos,
        "meshes": malhas,
        "materials": materiais,
        "accessors": acessores,
        "bufferViews": vistas,
        "buffers": [{ "byteLength": bin.len() }],
    });
    // O glTF proíbe lista vazia: sem nenhuma textura, estas três chaves não existem.
    if !imagens.is_empty() {
        raiz["images"] = imagens.iter().map(|n| json!({ "uri": n })).collect();
        raiz["textures"] = (0..imagens.len())
            .map(|i| json!({ "source": i, "sampler": 0 }))
            .collect();
        raiz["samplers"] = json!([{
            "wrapS": 10497, "wrapT": 10497, "magFilter": 9729, "minFilter": 9987,
        }]);
    }
    let mut json_bytes = serde_json::to_vec(&raiz).expect("o JSON do glTF sempre serializa");
    alinhar4(&mut json_bytes, b' ');
    alinhar4(&mut bin, 0);

    let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let u32_do = |n: usize| u32::try_from(n).expect("o .glb passa de 4 GiB, limite do formato");
    let mut glb = Vec::with_capacity(total);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&u32_do(total).to_le_bytes());
    glb.extend_from_slice(&u32_do(json_bytes.len()).to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(&json_bytes);
    glb.extend_from_slice(&u32_do(bin.len()).to_le_bytes());
    glb.extend_from_slice(b"BIN\0");
    glb.extend_from_slice(&bin);
    glb
}
