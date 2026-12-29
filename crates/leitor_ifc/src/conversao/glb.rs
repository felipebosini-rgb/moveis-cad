//! Escritor do .glb das malhas de referência (PR 3). O programa não guarda malha por elemento: cada
//! objeto de referência aponta para um .glb, e o `importador` é quem o lê. O escritor é deste
//! crate (o `render-cena` é outro propósito, e não entra como dependência).
//!
//! # Convenção de eixos e posição
//!
//! O glTF é em metros, com Y para cima. O programa é em mm, com Z para cima, e a passagem dele
//! para o glTF é `(x, y, z) mm -> (x, z, -y) / 1000` (`render-cena`, `para_gltf`). O `importador`
//! faz a volta com a matriz de `vista3d` (`matriz_de_unidade_e_eixo`), e a posição do objeto
//! (`ObjetoMalha::posicao`) entra depois, em mm do programa.
//!
//! Por isso o .glb guarda só a **forma**: as posições locais (relativas ao centro da caixa do
//! elemento, em mm do IFC, Z para cima), convertidas para o glTF. A translação do objeto vai em
//! `ObjetoMalha::posicao`. Assim, cópias iguais (a mesma cadeira 40 vezes, em lugares diferentes)
//! dão o mesmo .glb, e o recurso é guardado uma vez só. O nó leva o tipo IFC e não o nome do
//! elemento: o nome é do objeto (`ObjetoMalha::nome`), e com ele no .glb cópias com nomes
//! diferentes não se deduplicariam (medido no Duplex: 167 recursos para 167 referências).
//!
//! # Precisão e deduplicação
//!
//! As posições locais saem arredondadas para uma grade de 0,01 mm antes do f32 do glTF. O erro é de
//! no máximo 0,005 mm (a tolerância do teste de ida e volta é 0,5 mm). A grade existe por causa da
//! deduplicação: duas cópias da mesma peça podem diferir em 1 ulp do f32 (em objetos georreferenciados,
//! pelo ruído do f64 nas coordenadas grandes); a grade absorve isso, e o mesmo conteúdo sai com os
//! mesmos bytes.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Value, json};

/// Grade das posições locais, em mm (ver a documentação do módulo).
pub(super) const GRADE_MM: f64 = 0.01;

/// Cinza neutro: a etapa 0 não lê o estilo (cor) da ifc-lite, então o material é este.
const COR_NEUTRA: [f64; 4] = [0.7, 0.7, 0.7, 1.0];

/// "glTF", em little-endian.
const MAGICA: u32 = 0x4654_6C67;
/// Tipo de bloco JSON ("JSON").
const BLOCO_JSON: u32 = 0x4E4F_534A;
/// Tipo de bloco binário ("BIN\0").
const BLOCO_BIN: u32 = 0x004E_4942;

/// `componentType` do glTF: float de 32 bits.
const F32: u32 = 5126;
/// `componentType` do glTF: inteiro sem sinal de 32 bits.
const U32: u32 = 5125;
/// `target` do glTF: vértices.
const ARRAY_BUFFER: u32 = 34962;
/// `target` do glTF: índices.
const ELEMENT_ARRAY_BUFFER: u32 = 34963;

/// Converte uma posição local (mm, IFC, Z para cima) para o glTF (m, Y para cima), na grade.
/// `+ 0.0` tira o zero negativo (o `-0.0` e o `0.0` são bits diferentes, e isso mudaria o hash).
fn para_gltf(x: f32, y: f32, z: f32) -> [f32; 3] {
    let grade = |v: f32| (f64::from(v) / GRADE_MM).round() * GRADE_MM;
    let (x, y, z) = (grade(x), grade(y), grade(z));
    [
        (x / 1000.0 + 0.0) as f32,
        (z / 1000.0 + 0.0) as f32,
        (-y / 1000.0 + 0.0) as f32,
    ]
}

/// Escreve o .glb de uma malha: posições locais em mm (IFC, Z para cima), normais (mesma base,
/// sem escala) e índices de triângulos. O nó leva o `nome` (o tipo IFC, ver o módulo). `posicoes` e `indices` não podem estar
/// vazios, e `normais` é vazio ou do mesmo tamanho de `posicoes`.
pub(super) fn escrever(nome: &str, posicoes: &[f32], normais: &[f32], indices: &[u32]) -> Vec<u8> {
    let mut bin: Vec<u8> = Vec::new();
    let mut vistas: Vec<Value> = Vec::new();
    let mut acessores: Vec<Value> = Vec::new();

    // Vértices: posições no glTF, com o mínimo e o máximo que o glTF exige.
    let n = posicoes.len() / 3;
    let mut minimo = [f32::INFINITY; 3];
    let mut maximo = [f32::NEG_INFINITY; 3];
    let inicio = bin.len();
    for v in posicoes.as_chunks::<3>().0 {
        let p = para_gltf(v[0], v[1], v[2]);
        for (k, c) in p.iter().enumerate() {
            minimo[k] = minimo[k].min(*c);
            maximo[k] = maximo[k].max(*c);
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    vistas.push(vista(inicio, bin.len() - inicio, ARRAY_BUFFER));
    acessores.push(json!({
        "bufferView": 0,
        "componentType": F32,
        "count": n,
        "type": "VEC3",
        "min": minimo,
        "max": maximo,
    }));
    let mut atributos = json!({ "POSITION": 0 });

    // Normais, quando a malha tem (a biblioteca dá uma por vértice, ou zeros).
    if normais.len() == posicoes.len() && !normais.is_empty() {
        let inicio = bin.len();
        for v in normais.as_chunks::<3>().0 {
            let [x, y, z] = [v[0] + 0.0, v[2] + 0.0, (-v[1]) + 0.0];
            for c in [x, y, z] {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        vistas.push(vista(inicio, bin.len() - inicio, ARRAY_BUFFER));
        acessores.push(json!({
            "bufferView": vistas.len() - 1,
            "componentType": F32,
            "count": n,
            "type": "VEC3",
        }));
        atributos["NORMAL"] = json!(acessores.len() - 1);
    }

    // Índices u32.
    let inicio = bin.len();
    for i in indices {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    vistas.push(vista(inicio, bin.len() - inicio, ELEMENT_ARRAY_BUFFER));
    acessores.push(json!({
        "bufferView": vistas.len() - 1,
        "componentType": U32,
        "count": indices.len(),
        "type": "SCALAR",
    }));
    let acessor_indices = acessores.len() - 1;

    let json_raiz = json!({
        "asset": { "version": "2.0", "generator": "leitor_ifc" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "name": nome, "mesh": 0 }],
        "meshes": [{
            "primitives": [{
                "attributes": atributos,
                "indices": acessor_indices,
                "material": 0,
            }]
        }],
        "materials": [{
            "name": "Cinza neutro",
            "pbrMetallicRoughness": {
                "baseColorFactor": COR_NEUTRA,
                "metallicFactor": 0.0,
                "roughnessFactor": 1.0,
            }
        }],
        "accessors": acessores,
        "bufferViews": vistas,
        "buffers": [{ "byteLength": bin.len() }],
    });
    let mut json_bytes =
        serde_json::to_vec(&json_raiz).expect("JSON de um objeto montado com json!");
    // O bloco JSON é completado com espaços até múltiplo de 4 (exigência do formato).
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    // O BIN já está alinhado (f32 e u32 têm 4 bytes); completa com zeros por segurança.
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }

    let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut saida = Vec::with_capacity(total);
    saida.extend_from_slice(&MAGICA.to_le_bytes());
    saida.extend_from_slice(&2u32.to_le_bytes());
    saida.extend_from_slice(&(total as u32).to_le_bytes());
    saida.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    saida.extend_from_slice(&BLOCO_JSON.to_le_bytes());
    saida.extend_from_slice(&json_bytes);
    saida.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    saida.extend_from_slice(&BLOCO_BIN.to_le_bytes());
    saida.extend_from_slice(&bin);
    saida
}

fn vista(offset: usize, tamanho: usize, alvo: u32) -> Value {
    json!({
        "buffer": 0,
        "byteOffset": offset,
        "byteLength": tamanho,
        "target": alvo,
    })
}

/// Guarda cada .glb distinto uma vez só. O mesmo conteúdo (conferido byte a byte depois do hash)
/// devolve o mesmo `Arc`, e a conversão e o `aplicar` usam o endereço dele para contar os recursos.
#[derive(Default)]
pub(super) struct Biblioteca {
    por_hash: HashMap<u64, Vec<Arc<[u8]>>>,
}

impl Biblioteca {
    pub(super) fn guardar(&mut self, bytes: Vec<u8>) -> Arc<[u8]> {
        let lista = self.por_hash.entry(fnv1a(&bytes)).or_default();
        if let Some(existente) = lista.iter().find(|a| a.as_ref() == bytes.as_slice()) {
            return Arc::clone(existente);
        }
        let novo: Arc<[u8]> = Arc::from(bytes);
        lista.push(Arc::clone(&novo));
        novo
    }
}

/// FNV-1a de 64 bits: só para indexar o conteúdo (a igualdade é conferida depois, byte a byte).
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}
