//! Escritor GLB compacto e determinístico para a versão limpa de blocos importados (etapa Q3).
//!
//! Grava uma [`Cena`] em formato glTF 2.0 binário (`.glb`) sem dependências externas:
//! - preserva a ordem dos nós visíveis (inclusive nós vazios, sem malha, para manter
//!   estáveis os índices de partes dentro da própria versão limpa);
//! - mantém o instanciamento de malhas compartilhadas por vários nós;
//! - descarta nós ocultos (B15), recursos sem uso (B13) e nunca grava luzes ou emissão (B14);
//! - converte coordenadas para metros (unidade do glTF 2.0) em `f32` indexado;
//! - malha longe da origem (mais de 100 m) vai relativa ao centro da caixa, com o deslocamento na
//!   matriz do nó; o filho de um nó assim leva `T(-c)`, para não andar junto com o pai;
//! - grava `cor_base` (sRGB), `opacidade` e `vidro` em `material.extras.axiordos` para que o
//!   leitor [`crate::gltf::ler_glb`] recupere exatamente os valores originais;
//! - produz saída determinística byte a byte (mesma cena => mesmos bytes e mesmo SHA-256).

use crate::candidatas::Triangulo;
use crate::cena::matriz::IDENTIDADE;
use crate::cena::{Cena, Malha, Material, No};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Assinatura mágica do cabeçalho GLB (`"glTF"`).
const MAGICA_GLB: [u8; 4] = *b"glTF";
/// Versão glTF 2.0.
const VERSAO_GLB: u32 = 2;
/// Tipo do bloco JSON no GLB (`0x4E4F534A`).
const TIPO_JSON: u32 = 0x4E4F_534A;
/// Tipo do bloco BIN no GLB (`0x004E4942`).
const TIPO_BIN: u32 = 0x004E_4942;

/// `ARRAY_BUFFER` (34962) da especificação glTF 2.0.
const ALVO_ARRAY_BUFFER: u32 = 34962;
/// `ELEMENT_ARRAY_BUFFER` (34963) da especificação glTF 2.0.
const ALVO_ELEMENT_ARRAY_BUFFER: u32 = 34963;

/// `UNSIGNED_SHORT` (5123).
const TIPO_U16: u32 = 5123;
/// `UNSIGNED_INT` (5125).
const TIPO_U32: u32 = 5125;
/// `FLOAT` (5126).
const TIPO_F32: u32 = 5126;

/// Modo `TRIANGLES` (4).
const MODO_TRIANGULOS: u32 = 4;

/// Erro devolvido ao serializar uma [`Cena`] em `.glb`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroEscritaGlb {
    /// O arquivo resultante excederia o limite de 4 GiB do formato GLB (comprimentos em `u32`).
    ArquivoGrandeDemais,
    /// Falha interna ao serializar o bloco JSON do glTF.
    SerializacaoJson(String),
}

impl std::fmt::Display for ErroEscritaGlb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ArquivoGrandeDemais => {
                write!(
                    f,
                    "O bloco excede o tamanho máximo suportado pelo formato GLB."
                )
            }
            Self::SerializacaoJson(e) => write!(f, "Erro ao serializar o JSON do GLB: {e}"),
        }
    }
}

impl std::error::Error for ErroEscritaGlb {}

/// Grava `cena` como um `.glb` compacto e determinístico (versão limpa).
///
/// Regras aplicadas na escrita:
/// - Nós ocultos (`extras.skp.visivel == false`) e seus descendentes não são gravados (B15).
/// - Malhas, materiais e texturas sem uso não são gravados (B13).
/// - Luzes embutidas e emissão nunca são gravadas (B14).
/// - Nós visíveis mantêm exatamente a ordem de [`Cena::nos`]; nós vazios permanecem sem malha.
/// - Malhas referenciadas por vários nós continuam instanciadas (gravadas uma única vez).
/// - Cada material grava `extras.axiordos` com `cor_base`, `opacidade` e `vidro`.
pub fn escrever_glb(cena: &Cena) -> Result<Vec<u8>, ErroEscritaGlb> {
    let escala = if cena.mm_por_unidade.is_finite() && cena.mm_por_unidade > 0.0 {
        cena.mm_por_unidade / 1000.0
    } else {
        1.0
    };

    // 1. Determinar nós visíveis (B15: exclui nós com extras.skp.visivel == false e seus descendentes).
    let mut oculto = vec![false; cena.nos.len()];
    for (idx, no) in cena.nos.iter().enumerate() {
        let pai_oculto = no.pai.and_then(|p| oculto.get(p).copied()).unwrap_or(false);
        if pai_oculto || no_esta_oculto(no) {
            oculto[idx] = true;
        }
    }

    let mut mapa_no: Vec<Option<usize>> = vec![None; cena.nos.len()];
    let mut nos_visiveis: Vec<usize> = Vec::new();
    for (idx, &eh_oculto) in oculto.iter().enumerate() {
        if !eh_oculto {
            mapa_no[idx] = Some(nos_visiveis.len());
            nos_visiveis.push(idx);
        }
    }

    // 2. Coletar malhas usadas por nós visíveis (apenas malhas com ao menos 1 triângulo).
    let mut malhas_usadas_set: BTreeSet<usize> = BTreeSet::new();
    for &idx_no in &nos_visiveis {
        if let Some(m) = cena.nos[idx_no].malha
            && cena
                .malhas
                .get(m)
                .is_some_and(|malha| !malha.triangulos.is_empty())
        {
            malhas_usadas_set.insert(m);
        }
    }
    let mut mapa_malha: BTreeMap<usize, usize> = BTreeMap::new();
    let malhas_usadas: Vec<usize> = malhas_usadas_set.into_iter().collect();
    for (novo, &antigo) in malhas_usadas.iter().enumerate() {
        mapa_malha.insert(antigo, novo);
    }

    // 3. Coletar materiais usados por triângulos das malhas usadas.
    let mut materiais_usados_set: BTreeSet<usize> = BTreeSet::new();
    for &m in &malhas_usadas {
        for tri in &cena.malhas[m].triangulos {
            if let Some(mat) = tri.material
                && mat < cena.materiais.len()
            {
                materiais_usados_set.insert(mat);
            }
        }
    }
    let mut mapa_material: BTreeMap<usize, usize> = BTreeMap::new();
    let materiais_usados: Vec<usize> = materiais_usados_set.into_iter().collect();
    for (novo, &antigo) in materiais_usados.iter().enumerate() {
        mapa_material.insert(antigo, novo);
    }

    // 4. Coletar texturas usadas pelos materiais usados (com bytes válidos).
    let mut texturas_usadas_set: BTreeSet<usize> = BTreeSet::new();
    for &mat in &materiais_usados {
        if let Some(tex) = cena.materiais[mat].textura_cor_base
            && cena
                .texturas
                .get(tex)
                .and_then(|t| t.bytes.as_deref())
                .is_some_and(|b| !b.is_empty())
        {
            texturas_usadas_set.insert(tex);
        }
    }
    let mut mapa_textura: BTreeMap<usize, usize> = BTreeMap::new();
    let texturas_usadas: Vec<usize> = texturas_usadas_set.into_iter().collect();
    for (novo, &antigo) in texturas_usadas.iter().enumerate() {
        mapa_textura.insert(antigo, novo);
    }

    // 5. Construir buffer BIN, bufferViews, accessors, meshes, images, textures, materials, nodes.
    let mut bin: Vec<u8> = Vec::new();
    let mut buffer_views: Vec<BufferViewGlb> = Vec::new();
    let mut accessors: Vec<AccessorGlb> = Vec::new();

    // 5a. Malhas
    let mut meshes: Vec<MeshGlb> = Vec::with_capacity(malhas_usadas.len());
    // Malhas longe da origem são gravadas relativas ao centro da caixa; o deslocamento vai na
    // matriz do nó (f64). Chave: índice da malha na cena lida.
    let mut deslocamento_por_malha: BTreeMap<usize, [f64; 3]> = BTreeMap::new();
    for &m_idx in &malhas_usadas {
        let malha = &cena.malhas[m_idx];
        let centro = centro_da_malha_longe_da_origem(malha, escala);
        if let Some(c) = centro {
            deslocamento_por_malha.insert(m_idx, c);
        }
        let mesh = construir_malha_glb(
            malha,
            escala,
            centro.unwrap_or([0.0; 3]),
            &mapa_material,
            &mut bin,
            &mut buffer_views,
            &mut accessors,
        );
        meshes.push(mesh);
    }

    // 5b. Imagens (deduplicadas por conteúdo exato dos bytes) e Texturas
    let mut images: Vec<ImageGlb> = Vec::new();
    let mut textures: Vec<TextureGlb> = Vec::with_capacity(texturas_usadas.len());
    let mut mapa_bytes_imagem: BTreeMap<&[u8], usize> = BTreeMap::new();

    for &t_idx in &texturas_usadas {
        let tex = &cena.texturas[t_idx];
        let bytes = tex.bytes.as_deref().unwrap_or(&[]);
        let img_idx = if let Some(&existente) = mapa_bytes_imagem.get(bytes) {
            existente
        } else {
            let bv = gravar_buffer_view(&mut bin, &mut buffer_views, bytes, None);
            let novo_img = images.len();
            images.push(ImageGlb {
                name: tex.nome.clone(),
                buffer_view: bv,
                mime_type: detectar_mime_imagem(bytes),
            });
            mapa_bytes_imagem.insert(bytes, novo_img);
            novo_img
        };
        textures.push(TextureGlb {
            name: tex.nome.clone(),
            source: img_idx,
        });
    }

    // 5c. Materiais
    let mut materials: Vec<MaterialGlb> = Vec::with_capacity(materiais_usados.len());
    for &mat_idx in &materiais_usados {
        let mat = &cena.materiais[mat_idx];
        materials.push(construir_material_glb(mat, &cena.texturas, &mapa_textura));
    }

    // 5d. Nós visíveis na mesma ordem
    // Cada filho visível de um nó deslocado por `c` recebe o compensador `T(-c)` na matriz, porque
    // no glTF a matriz do pai vale para os filhos. Chave: índice do filho em `cena.nos`.
    let mut compensacao: Vec<Option<[f64; 3]>> = vec![None; cena.nos.len()];
    for &no_idx in &nos_visiveis {
        let no = &cena.nos[no_idx];
        if let Some(&c) = no.malha.and_then(|m| deslocamento_por_malha.get(&m)) {
            for &f in &no.filhos {
                if let Some(espaco) = compensacao.get_mut(f) {
                    *espaco = Some(c);
                }
            }
        }
    }
    let mut nodes: Vec<NodeGlb> = Vec::with_capacity(nos_visiveis.len());
    for &no_idx in &nos_visiveis {
        let no = &cena.nos[no_idx];
        let children: Vec<usize> = no
            .filhos
            .iter()
            .filter_map(|&f| mapa_no.get(f).and_then(|o| *o))
            .collect();
        let mesh = no.malha.and_then(|m| mapa_malha.get(&m).copied());
        let base = matriz_local_em_metros(&no.matriz_local, escala);
        let matrix = match no.malha.and_then(|m| deslocamento_por_malha.get(&m)) {
            Some(&c) => Some(com_deslocamento_da_malha(base.unwrap_or(IDENTIDADE), c)),
            None => base,
        };
        let matrix = match compensacao[no_idx] {
            Some(c) => compensar_deslocamento_do_pai(matrix, c),
            None => matrix,
        };
        nodes.push(NodeGlb {
            name: no.nome.clone(),
            children,
            mesh,
            matrix,
            extras: no.extras.as_ref().map(canonizar_valor),
        });
    }

    let raizes_glb: Vec<usize> = cena
        .raizes
        .iter()
        .filter_map(|&r| mapa_no.get(r).and_then(|o| *o))
        .collect();

    let buffers = if bin.is_empty() {
        Vec::new()
    } else {
        vec![BufferGlb {
            byte_length: bin.len(),
        }]
    };

    let gerador = match &cena.gerador {
        Some(g) if !g.is_empty() => g.clone(),
        _ => "Axiordos Arq (versao limpa)".to_string(),
    };

    let raiz = RaizGlb {
        asset: AssetGlb {
            version: "2.0",
            generator: gerador,
            extras: construir_extras_cena(cena),
        },
        scene: 0,
        scenes: vec![SceneGlb { nodes: raizes_glb }],
        nodes,
        meshes,
        materials,
        textures,
        images,
        accessors,
        buffer_views,
        buffers,
    };

    let mut json_bytes =
        serde_json::to_vec(&raiz).map_err(|e| ErroEscritaGlb::SerializacaoJson(e.to_string()))?;
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }

    if !bin.is_empty() {
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
    }

    let total_bin = if bin.is_empty() { 0 } else { 8 + bin.len() };
    let total = 12usize
        .checked_add(8)
        .and_then(|n| n.checked_add(json_bytes.len()))
        .and_then(|n| n.checked_add(total_bin))
        .ok_or(ErroEscritaGlb::ArquivoGrandeDemais)?;
    let total_u32 = u32::try_from(total).map_err(|_| ErroEscritaGlb::ArquivoGrandeDemais)?;
    let json_len_u32 =
        u32::try_from(json_bytes.len()).map_err(|_| ErroEscritaGlb::ArquivoGrandeDemais)?;

    let mut saida = Vec::with_capacity(total);
    saida.extend_from_slice(&MAGICA_GLB);
    saida.extend_from_slice(&VERSAO_GLB.to_le_bytes());
    saida.extend_from_slice(&total_u32.to_le_bytes());

    saida.extend_from_slice(&json_len_u32.to_le_bytes());
    saida.extend_from_slice(&TIPO_JSON.to_le_bytes());
    saida.extend_from_slice(&json_bytes);

    if !bin.is_empty() {
        let bin_len_u32 =
            u32::try_from(bin.len()).map_err(|_| ErroEscritaGlb::ArquivoGrandeDemais)?;
        saida.extend_from_slice(&bin_len_u32.to_le_bytes());
        saida.extend_from_slice(&TIPO_BIN.to_le_bytes());
        saida.extend_from_slice(&bin);
    }

    Ok(saida)
}

fn no_esta_oculto(no: &No) -> bool {
    no.extras
        .as_ref()
        .and_then(|e| e.get("skp"))
        .and_then(|s| s.get("visivel"))
        .and_then(Value::as_bool)
        == Some(false)
}

fn normalizar_f32(v: f64) -> f32 {
    if !v.is_finite() {
        return 0.0;
    }
    let f = v as f32;
    if f == 0.0 || !f.is_finite() { 0.0 } else { f }
}

fn normalizar_f64(v: f64) -> f64 {
    if !v.is_finite() || v == 0.0 { 0.0 } else { v }
}

fn srgb_para_linear(c: f64) -> f64 {
    let c = if c.is_finite() {
        c.clamp(0.0, 1.0)
    } else {
        0.8
    };
    let lin = if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    };
    normalizar_f64(lin)
}

fn matriz_local_em_metros(m: &[f64; 16], escala: f64) -> Option<[f64; 16]> {
    if !m.iter().all(|v| v.is_finite()) {
        return None;
    }
    let afim = m[3].abs() <= 1e-6
        && m[7].abs() <= 1e-6
        && m[11].abs() <= 1e-6
        && (m[15] - 1.0).abs() <= 1e-6;
    if !afim {
        return None;
    }
    let mut out = *m;
    out[12] *= escala;
    out[13] *= escala;
    out[14] *= escala;
    for v in &mut out {
        *v = normalizar_f64(*v);
    }
    let eh_identidade = out
        .iter()
        .zip(IDENTIDADE.iter())
        .all(|(a, b)| (a - b).abs() <= 1e-12);
    if eh_identidade { None } else { Some(out) }
}

fn detectar_mime_imagem(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else {
        "image/png"
    }
}

fn gravar_buffer_view(
    bin: &mut Vec<u8>,
    buffer_views: &mut Vec<BufferViewGlb>,
    dados: &[u8],
    target: Option<u32>,
) -> usize {
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let byte_offset = bin.len();
    bin.extend_from_slice(dados);
    let idx = buffer_views.len();
    buffer_views.push(BufferViewGlb {
        buffer: 0,
        byte_offset,
        byte_length: dados.len(),
        target,
    });
    idx
}

#[derive(Hash, PartialEq, Eq)]
struct ChaveVertice {
    pos: [u32; 3],
    uv: Option<[u32; 2]>,
}

/// Acima deste valor (em metros, em algum eixo) a malha é gravada relativa ao centro da caixa. Até
/// 100 m o f32 já erra menos de 0,01 mm, e as malhas perto da origem ficam com os mesmos bytes.
const LIMITE_SEM_DESLOCAMENTO_M: f64 = 100.0;

/// Centro (em metros, em f64) da caixa de uma malha que está longe da origem, ou `None` quando
/// todos os vértices cabem em `LIMITE_SEM_DESLOCAMENTO_M` (o caso comum).
fn centro_da_malha_longe_da_origem(malha: &Malha, escala: f64) -> Option<[f64; 3]> {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for tri in &malha.triangulos {
        for p in tri.posicoes {
            for c in 0..3 {
                let v = p[c] * escala;
                if v.is_finite() {
                    min[c] = min[c].min(v);
                    max[c] = max[c].max(v);
                }
            }
        }
    }
    let longe = (0..3).any(|c| {
        min[c].is_finite()
            && (min[c].abs() > LIMITE_SEM_DESLOCAMENTO_M
                || max[c].abs() > LIMITE_SEM_DESLOCAMENTO_M)
    });
    if !longe {
        return None;
    }
    Some([
        (min[0] + max[0]) / 2.0,
        (min[1] + max[1]) / 2.0,
        (min[2] + max[2]) / 2.0,
    ])
}

/// `m × T(c)`: a matriz do nó passa a aplicar o deslocamento `c` (metros) à malha relativa ao
/// centro. Só a coluna de translação muda, e é calculada em f64.
fn com_deslocamento_da_malha(m: [f64; 16], c: [f64; 3]) -> [f64; 16] {
    let mut saida = m;
    for lin in 0..3 {
        saida[12 + lin] = m[lin] * c[0] + m[4 + lin] * c[1] + m[8 + lin] * c[2] + m[12 + lin];
    }
    saida
}

/// `T(-c) · m`: o filho de um nó deslocado por `c` (metros) leva `-c` na translação, que desfaz o
/// `T(c)` do pai. Só a translação muda, e a matriz `None` (identidade) passa a ter `T(-c)`. Sem
/// deslocamento (`c` zero), a matriz volta igual.
fn compensar_deslocamento_do_pai(matrix: Option<[f64; 16]>, c: [f64; 3]) -> Option<[f64; 16]> {
    if c == [0.0; 3] {
        return matrix;
    }
    let mut m = matrix.unwrap_or(IDENTIDADE);
    for (lin, valor) in c.iter().enumerate() {
        m[12 + lin] = normalizar_f64(m[12 + lin] - valor);
    }
    Some(m)
}

fn construir_malha_glb(
    malha: &Malha,
    escala: f64,
    centro: [f64; 3],
    mapa_material: &BTreeMap<usize, usize>,
    bin: &mut Vec<u8>,
    buffer_views: &mut Vec<BufferViewGlb>,
    accessors: &mut Vec<AccessorGlb>,
) -> MeshGlb {
    // Agrupa por (material_remapeado, tem_uv, uv_sem_veio) em ordem determinística (BTreeMap).
    // `uv_sem_veio` separa a pintura herdada (UV de projeção padrão com `uv_para_veio = false`),
    // para a marca sobreviver à versão limpa: vai em `extras.axiordos.uv_sem_veio` da primitiva.
    let mut grupos: BTreeMap<(Option<usize>, bool, bool), Vec<&Triangulo>> = BTreeMap::new();
    for tri in &malha.triangulos {
        let mat = tri.material.and_then(|m| mapa_material.get(&m).copied());
        let tem_uv = tri.uvs.is_some();
        let sem_veio = tem_uv && !tri.uv_para_veio;
        grupos.entry((mat, tem_uv, sem_veio)).or_default().push(tri);
    }

    let mut primitives = Vec::with_capacity(grupos.len());
    for ((material, tem_uv, sem_veio), tris) in grupos {
        let mut posicoes: Vec<[f32; 3]> = Vec::new();
        let mut uvs: Vec<[f32; 2]> = Vec::new();
        let mut indices: Vec<u32> = Vec::with_capacity(tris.len() * 3);
        let mut tabela: HashMap<ChaveVertice, u32> = HashMap::new();

        for tri in tris {
            for k in 0..3 {
                let p = [
                    normalizar_f32(tri.posicoes[k][0] * escala - centro[0]),
                    normalizar_f32(tri.posicoes[k][1] * escala - centro[1]),
                    normalizar_f32(tri.posicoes[k][2] * escala - centro[2]),
                ];
                let uv = if tem_uv {
                    let raw = tri.uvs.map_or([0.0, 0.0], |u| u[k]);
                    Some([normalizar_f32(raw[0]), normalizar_f32(raw[1])])
                } else {
                    None
                };
                let chave = ChaveVertice {
                    pos: [p[0].to_bits(), p[1].to_bits(), p[2].to_bits()],
                    uv: uv.map(|u| [u[0].to_bits(), u[1].to_bits()]),
                };
                let idx = if let Some(&existente) = tabela.get(&chave) {
                    existente
                } else {
                    let novo = posicoes.len() as u32;
                    posicoes.push(p);
                    if let Some(u) = uv {
                        uvs.push(u);
                    }
                    tabela.insert(chave, novo);
                    novo
                };
                indices.push(idx);
            }
        }

        // Posições
        let mut min_p = [f32::INFINITY; 3];
        let mut max_p = [f32::NEG_INFINITY; 3];
        let mut bytes_pos = Vec::with_capacity(posicoes.len() * 12);
        for p in &posicoes {
            for c in 0..3 {
                if p[c] < min_p[c] {
                    min_p[c] = p[c];
                }
                if p[c] > max_p[c] {
                    max_p[c] = p[c];
                }
                bytes_pos.extend_from_slice(&p[c].to_le_bytes());
            }
        }
        let bv_pos = gravar_buffer_view(bin, buffer_views, &bytes_pos, Some(ALVO_ARRAY_BUFFER));
        let acc_pos = accessors.len();
        accessors.push(AccessorGlb {
            buffer_view: bv_pos,
            component_type: TIPO_F32,
            count: posicoes.len(),
            tipo: "VEC3",
            min: Some(vec![min_p[0] as f64, min_p[1] as f64, min_p[2] as f64]),
            max: Some(vec![max_p[0] as f64, max_p[1] as f64, max_p[2] as f64]),
        });

        let mut attributes = BTreeMap::new();
        attributes.insert("POSITION", acc_pos);

        // TEXCOORD_0 (quando presente)
        if tem_uv {
            let mut bytes_uv = Vec::with_capacity(uvs.len() * 8);
            for u in &uvs {
                bytes_uv.extend_from_slice(&u[0].to_le_bytes());
                bytes_uv.extend_from_slice(&u[1].to_le_bytes());
            }
            let bv_uv = gravar_buffer_view(bin, buffer_views, &bytes_uv, Some(ALVO_ARRAY_BUFFER));
            let acc_uv = accessors.len();
            accessors.push(AccessorGlb {
                buffer_view: bv_uv,
                component_type: TIPO_F32,
                count: uvs.len(),
                tipo: "VEC2",
                min: None,
                max: None,
            });
            attributes.insert("TEXCOORD_0", acc_uv);
        }

        // Índices (u16 se couber, senão u32)
        let (comp_ind, bytes_ind) = if posicoes.len() <= u16::MAX as usize {
            let mut b = Vec::with_capacity(indices.len() * 2);
            for i in &indices {
                b.extend_from_slice(&(*i as u16).to_le_bytes());
            }
            (TIPO_U16, b)
        } else {
            let mut b = Vec::with_capacity(indices.len() * 4);
            for i in &indices {
                b.extend_from_slice(&i.to_le_bytes());
            }
            (TIPO_U32, b)
        };
        let bv_ind = gravar_buffer_view(
            bin,
            buffer_views,
            &bytes_ind,
            Some(ALVO_ELEMENT_ARRAY_BUFFER),
        );
        let acc_ind = accessors.len();
        accessors.push(AccessorGlb {
            buffer_view: bv_ind,
            component_type: comp_ind,
            count: indices.len(),
            tipo: "SCALAR",
            min: None,
            max: None,
        });

        primitives.push(PrimitiveGlb {
            attributes,
            indices: acc_ind,
            material,
            mode: MODO_TRIANGULOS,
            extras: sem_veio.then(|| serde_json::json!({"axiordos": {"uv_sem_veio": true}})),
        });
    }

    MeshGlb {
        name: malha.nome.clone(),
        primitives,
        extras: malha.extras.as_ref().map(canonizar_valor),
    }
}

fn construir_extras_cena(cena: &Cena) -> Option<Value> {
    let eixo_txt = match cena.eixo_para_cima {
        crate::cena::Eixo::Y => None,
        crate::cena::Eixo::Z => Some("z"),
        crate::cena::Eixo::X => Some("x"),
    };
    let Some(eixo) = eixo_txt else {
        return cena.extras.as_ref().map(canonizar_valor);
    };
    let mut extras_map: BTreeMap<String, Value> = match &cena.extras {
        Some(Value::Object(obj)) => obj
            .iter()
            .map(|(k, v)| (k.clone(), canonizar_valor(v)))
            .collect(),
        _ => BTreeMap::new(),
    };
    let mut axiordos: BTreeMap<String, Value> = match extras_map.get("axiordos") {
        Some(Value::Object(obj)) => obj
            .iter()
            .map(|(k, v)| (k.clone(), canonizar_valor(v)))
            .collect(),
        _ => BTreeMap::new(),
    };
    axiordos.insert(
        "eixo_para_cima".to_string(),
        Value::String(eixo.to_string()),
    );
    let mut ax_obj = Map::new();
    for (k, v) in axiordos {
        ax_obj.insert(k, v);
    }
    extras_map.insert("axiordos".to_string(), Value::Object(ax_obj));
    let mut obj_final = Map::new();
    for (k, v) in extras_map {
        obj_final.insert(k, v);
    }
    Some(Value::Object(obj_final))
}

fn construir_material_glb(
    mat: &Material,
    texturas: &[crate::cena::Textura],
    mapa_textura: &BTreeMap<usize, usize>,
) -> MaterialGlb {
    let opacidade = if mat.opacidade.is_finite() {
        normalizar_f64(mat.opacidade.clamp(0.0, 1.0))
    } else {
        1.0
    };
    let cor_srgb = [
        normalizar_f64(if mat.cor_base[0].is_finite() {
            mat.cor_base[0]
        } else {
            0.8
        }),
        normalizar_f64(if mat.cor_base[1].is_finite() {
            mat.cor_base[1]
        } else {
            0.8
        }),
        normalizar_f64(if mat.cor_base[2].is_finite() {
            mat.cor_base[2]
        } else {
            0.8
        }),
        normalizar_f64(if mat.cor_base[3].is_finite() {
            mat.cor_base[3]
        } else {
            1.0
        }),
    ];

    let base_color_factor = [
        srgb_para_linear(cor_srgb[0]),
        srgb_para_linear(cor_srgb[1]),
        srgb_para_linear(cor_srgb[2]),
        opacidade,
    ];
    let base_color_texture = mat
        .textura_cor_base
        .and_then(|t| mapa_textura.get(&t).copied())
        .map(|index| TextureInfoGlb { index });

    let alpha_mode = if opacidade < 0.99 {
        Some("BLEND")
    } else {
        None
    };

    // Preserva extras existentes (canonizados) e grava `extras.axiordos` com a verdade do material.
    let mut extras_map: BTreeMap<String, Value> = match &mat.extras {
        Some(Value::Object(obj)) => obj
            .iter()
            .map(|(k, v)| (k.clone(), canonizar_valor(v)))
            .collect(),
        _ => BTreeMap::new(),
    };
    let mut axiordos = Map::new();
    axiordos.insert("cor_base".to_string(), serde_json::json!(cor_srgb));
    axiordos.insert("opacidade".to_string(), serde_json::json!(opacidade));
    axiordos.insert("vidro".to_string(), serde_json::json!(mat.vidro));
    if base_color_texture.is_none()
        && let Some(idx_tex) = mat.textura_cor_base
    {
        let nome_tex = texturas
            .get(idx_tex)
            .and_then(|t| t.nome.clone())
            .unwrap_or_default();
        axiordos.insert("textura_ausente".to_string(), Value::String(nome_tex));
    }
    extras_map.insert("axiordos".to_string(), Value::Object(axiordos));

    let mut obj_final = Map::new();
    for (k, v) in extras_map {
        obj_final.insert(k, v);
    }

    MaterialGlb {
        name: mat.nome.clone(),
        pbr_metallic_roughness: PbrGlb {
            base_color_factor,
            base_color_texture,
            metallic_factor: 0.0,
            roughness_factor: 0.8,
        },
        alpha_mode,
        extras: Value::Object(obj_final),
    }
}

/// Ordena chaves de objetos JSON recursivamente para garantir determinismo byte a byte.
fn canonizar_valor(valor: &Value) -> Value {
    match valor {
        Value::Object(mapa) => {
            let ordenado: BTreeMap<&String, Value> =
                mapa.iter().map(|(k, v)| (k, canonizar_valor(v))).collect();
            let mut novo = Map::new();
            for (k, v) in ordenado {
                novo.insert(k.clone(), v);
            }
            Value::Object(novo)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(canonizar_valor).collect()),
        outro => outro.clone(),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RaizGlb {
    asset: AssetGlb,
    scene: usize,
    scenes: Vec<SceneGlb>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    nodes: Vec<NodeGlb>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    meshes: Vec<MeshGlb>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    materials: Vec<MaterialGlb>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    textures: Vec<TextureGlb>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    images: Vec<ImageGlb>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    accessors: Vec<AccessorGlb>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    buffer_views: Vec<BufferViewGlb>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    buffers: Vec<BufferGlb>,
}

#[derive(Serialize)]
struct AssetGlb {
    generator: String,
    version: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    extras: Option<Value>,
}

#[derive(Serialize)]
struct SceneGlb {
    nodes: Vec<usize>,
}

#[derive(Serialize)]
struct NodeGlb {
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    children: Vec<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mesh: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    matrix: Option<[f64; 16]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    extras: Option<Value>,
}

#[derive(Serialize)]
struct MeshGlb {
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    primitives: Vec<PrimitiveGlb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    extras: Option<Value>,
}

#[derive(Serialize)]
struct PrimitiveGlb {
    attributes: BTreeMap<&'static str, usize>,
    indices: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    material: Option<usize>,
    mode: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    extras: Option<Value>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MaterialGlb {
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    pbr_metallic_roughness: PbrGlb,
    #[serde(skip_serializing_if = "Option::is_none")]
    alpha_mode: Option<&'static str>,
    extras: Value,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PbrGlb {
    base_color_factor: [f64; 4],
    #[serde(skip_serializing_if = "Option::is_none")]
    base_color_texture: Option<TextureInfoGlb>,
    metallic_factor: f64,
    roughness_factor: f64,
}

#[derive(Serialize)]
struct TextureInfoGlb {
    index: usize,
}

#[derive(Serialize)]
struct TextureGlb {
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    source: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ImageGlb {
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    buffer_view: usize,
    mime_type: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AccessorGlb {
    buffer_view: usize,
    component_type: u32,
    count: usize,
    #[serde(rename = "type")]
    tipo: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    min: Option<Vec<f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max: Option<Vec<f64>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BufferViewGlb {
    buffer: usize,
    byte_offset: usize,
    byte_length: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    target: Option<u32>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BufferGlb {
    byte_length: usize,
}
