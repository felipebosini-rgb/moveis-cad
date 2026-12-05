//! Escritor de `.glb` (glTF 2.0 binário) para o motor de render externo.
//!
//! Só o que o motor precisa: triângulos soltos (posições e índices, sem normais nem
//! coordenadas de textura) e um material PBR de metal/rugosidade por peça. Cada [`PecaRender`]
//! vira um nó com uma malha de uma primitiva.

use serde_json::{Value, json};

/// Material PBR simples. A cor é a **cor base linear** (como no glTF), não sRGB.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialRender {
    pub nome: String,
    /// Cor base RGBA linear, 0..1.
    pub cor_linear: [f32; 4],
    pub rugosidade: f32,
    pub metalico: f32,
}

impl MaterialRender {
    /// Material a partir de uma cor sRGB de 8 bits (a cor que a vista 3D usa).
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
}

fn alinhar4(v: &mut Vec<u8>, preenchimento: u8) {
    while !v.len().is_multiple_of(4) {
        v.push(preenchimento);
    }
}

/// Monta o `.glb`. Peças sem triângulo são ignoradas. Materiais iguais (mesmo nome e mesmos
/// valores) são aproveitados uma vez só.
///
/// # Panics
///
/// Se o arquivo passar de 4 GiB (limite do formato glTF binário, que guarda os tamanhos em 32
/// bits). Uma cena de obra fica ordens de grandeza abaixo disso.
pub fn escrever_glb(pecas: &[PecaRender]) -> Vec<u8> {
    let mut bin: Vec<u8> = Vec::new();
    let mut vistas: Vec<Value> = Vec::new();
    let mut acessores: Vec<Value> = Vec::new();
    let mut materiais: Vec<Value> = Vec::new();
    let mut malhas: Vec<Value> = Vec::new();
    let mut nos: Vec<Value> = Vec::new();
    let mut usados: Vec<(&MaterialRender, usize)> = Vec::new();

    for peca in pecas.iter().filter(|p| !p.triangulos.is_empty()) {
        let indice_material = match usados.iter().find(|(m, _)| **m == peca.material) {
            Some((_, i)) => *i,
            None => {
                let i = materiais.len();
                materiais.push(json!({
                    "name": peca.material.nome,
                    "pbrMetallicRoughness": {
                        "baseColorFactor": peca.material.cor_linear,
                        "metallicFactor": peca.material.metalico,
                        "roughnessFactor": peca.material.rugosidade,
                    },
                    "doubleSided": true,
                }));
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

        let malha = malhas.len();
        malhas.push(json!({
            "name": peca.nome,
            "primitives": [{
                "attributes": { "POSITION": acessor_posicoes },
                "indices": acessor_indices,
                "material": indice_material,
                "mode": 4,
            }],
        }));
        nos.push(json!({ "name": peca.nome, "mesh": malha }));
    }

    let n_nos = nos.len();
    let raiz = json!({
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
