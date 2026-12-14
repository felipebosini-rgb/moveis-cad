//! Estruturas do JSON do glTF 2.0 (só os campos que a leitura usa).
//!
//! Campos desconhecidos são ignorados. Campos obrigatórios que faltam e valores do tipo
//! errado (inclusive índices negativos) viram [`super::ErroGltf::JsonInvalido`].

use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::Value;
use std::collections::BTreeMap;

/// Raiz do documento glTF.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Raiz {
    pub asset: Option<Asset>,
    pub scene: Option<usize>,
    pub scenes: Vec<CenaJson>,
    pub nodes: Vec<NoJson>,
    pub meshes: Vec<MalhaJson>,
    pub materials: Vec<MaterialJson>,
    pub textures: Vec<TexturaJson>,
    pub images: Vec<ImagemJson>,
    pub accessors: Vec<AcessorJson>,
    pub buffer_views: Vec<VisaoJson>,
    pub buffers: Vec<BufferJson>,
    pub extensions_used: Vec<String>,
    pub extensions_required: Vec<String>,
    pub extensions: Option<Value>,
}

impl Raiz {
    /// A extensão está declarada no arquivo, em `extensionsUsed` ou `extensionsRequired`.
    pub fn declara(&self, nome: &str) -> bool {
        self.extensions_used.iter().any(|e| e == nome)
            || self.extensions_required.iter().any(|e| e == nome)
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Asset {
    pub generator: Option<String>,
    pub extras: Option<Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct CenaJson {
    pub nodes: Vec<usize>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct TexturaJson {
    pub name: Option<String>,
    /// Índice da imagem em `images`.
    pub source: Option<usize>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct ImagemJson {
    pub name: Option<String>,
    pub uri: Option<String>,
    /// Índice do bufferView da imagem (imagem embutida no buffer, como no `.glb`).
    #[serde(rename = "bufferView")]
    pub buffer_view: Option<usize>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct NoJson {
    pub name: Option<String>,
    pub children: Vec<usize>,
    pub mesh: Option<usize>,
    pub matrix: Option<[f64; 16]>,
    pub translation: Option<[f64; 3]>,
    pub rotation: Option<[f64; 4]>,
    pub scale: Option<[f64; 3]>,
    pub skin: Option<usize>,
    pub weights: Vec<f64>,
    pub extensions: Option<Value>,
    pub extras: Option<Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct MalhaJson {
    pub name: Option<String>,
    pub primitives: Vec<PrimitivaJson>,
    pub weights: Vec<f64>,
    pub extras: Option<Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct PrimitivaJson {
    /// Nome do atributo (`POSITION`, `TEXCOORD_0`...) -> índice do acessor.
    pub attributes: BTreeMap<String, usize>,
    pub indices: Option<usize>,
    pub material: Option<usize>,
    pub mode: Option<u32>,
    /// Só importa se existe algum alvo de morfologia (morph target).
    pub targets: Vec<IgnoredAny>,
    /// Lido só em `axiordos.uv_sem_veio` (ver `escrita_glb`): UV que não serve para o veio.
    pub extras: Option<Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct MaterialJson {
    pub name: Option<String>,
    pub pbr_metallic_roughness: Option<PbrJson>,
    pub alpha_mode: Option<String>,
    pub emissive_factor: Option<[f64; 3]>,
    pub extras: Option<Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct PbrJson {
    pub base_color_factor: Option<[f64; 4]>,
    pub base_color_texture: Option<TexturaRefJson>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TexturaRefJson {
    pub index: usize,
    /// Qual `TEXCOORD_n` a textura usa.
    #[serde(default)]
    pub tex_coord: usize,
    #[serde(default)]
    pub extensions: Option<Value>,
}

impl TexturaRefJson {
    /// As UVs do atributo `TEXCOORD_n` dão a direção certa do veio.
    ///
    /// Falso quando a textura tem `KHR_texture_transform` que não seja comprovadamente
    /// inofensivo: rotação diferente de zero, escala com componente zero, negativa ou não
    /// finita, `texCoord` sobrescrito ou conteúdo mal formado. Deslocamento (`offset`) e escala
    /// positiva em cada eixo (iguais ou não) mantêm a direção em que U cresce: com
    /// `u' = a·u` e `v' = c·v` (a, c > 0), a direção de U não muda, e o veio é o mesmo. Essa
    /// escala é o caso típico de UVs quantizadas (o gltfpack grava `[faixa_u, faixa_v]`).
    /// Quem usa as UVs não as desquantiza: só a direção vale.
    pub fn uvs_sao_confiaveis(&self) -> bool {
        let Some(transformacao) = self
            .extensions
            .as_ref()
            .and_then(|e| e.get("KHR_texture_transform"))
        else {
            return true;
        };
        let Some(objeto) = transformacao.as_object() else {
            return false;
        };
        if objeto.contains_key("texCoord") {
            return false;
        }
        let rotacao_nula = objeto
            .get("rotation")
            .is_none_or(|r| r.as_f64() == Some(0.0));
        let escala_positiva = objeto.get("scale").is_none_or(|e| {
            matches!(
                e.as_array().map(Vec::as_slice),
                Some([a, b]) if matches!(
                    (a.as_f64(), b.as_f64()),
                    (Some(x), Some(y)) if x.is_finite() && y.is_finite() && x > 0.0 && y > 0.0
                )
            )
        });
        rotacao_nula && escala_positiva
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct AcessorJson {
    #[serde(default)]
    pub buffer_view: Option<usize>,
    #[serde(default)]
    pub byte_offset: usize,
    pub component_type: u32,
    #[serde(default)]
    pub normalized: bool,
    pub count: usize,
    #[serde(rename = "type")]
    pub tipo: String,
    #[serde(default)]
    pub sparse: Option<EsparsoJson>,
}

#[derive(Debug, Deserialize)]
pub(super) struct EsparsoJson {
    pub count: usize,
    pub indices: EsparsoIndicesJson,
    pub values: EsparsoValoresJson,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct EsparsoIndicesJson {
    pub buffer_view: usize,
    #[serde(default)]
    pub byte_offset: usize,
    pub component_type: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct EsparsoValoresJson {
    pub buffer_view: usize,
    #[serde(default)]
    pub byte_offset: usize,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct VisaoJson {
    pub buffer: usize,
    #[serde(default)]
    pub byte_offset: usize,
    pub byte_length: usize,
    #[serde(default)]
    pub byte_stride: Option<usize>,
    /// Extensões do bufferView (`EXT_meshopt_compression` é lida por `meshopt`).
    #[serde(default)]
    pub extensions: Option<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct BufferJson {
    pub byte_length: usize,
    #[serde(default)]
    pub uri: Option<String>,
    /// Extensões do buffer (`EXT_meshopt_compression` traz o `fallback`).
    #[serde(default)]
    pub extensions: Option<Value>,
}

impl BufferJson {
    /// Buffer de reserva para quem não conhece `EXT_meshopt_compression`
    /// (`fallback: true`): o leitor que conhece a extensão pode nem carregá-lo.
    pub fn e_reserva_de_fallback(&self) -> bool {
        self.extensions
            .as_ref()
            .and_then(|e| e.get("EXT_meshopt_compression"))
            .and_then(|x| x.get("fallback"))
            .and_then(Value::as_bool)
            == Some(true)
    }
}
