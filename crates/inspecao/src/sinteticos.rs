//! Gerador determinístico de blocos sintéticos defeituosos (GLB e OBJ) e seus gabaritos
//! `.laudo.json` para a régua de testes do Q0 em diante.
//!
//! Todos os arquivos gerados são 100% sintéticos (nenhum arquivo real de cliente).

use std::path::Path;

use crate::gabarito::{GabaritoEsperado, ItemGabarito};
use crate::{Codigo, Gravidade};

/// Um bloco sintético de teste: nome do arquivo, bytes e laudo esperado.
#[derive(Clone, Debug)]
pub struct BlocoSintetico {
    pub nome_arquivo: String,
    pub bytes: Vec<u8>,
    pub esperado: GabaritoEsperado,
}

/// Monta um GLB mínimo válido a partir do JSON e do buffer binário opcional.
pub fn montar_glb(json_str: &str, bin: &[u8]) -> Vec<u8> {
    let mut json_bytes = json_str.as_bytes().to_vec();
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    let mut bin_bytes = bin.to_vec();
    while !bin_bytes.len().is_multiple_of(4) {
        bin_bytes.push(0);
    }
    let total_len = 12
        + 8
        + json_bytes.len()
        + if bin_bytes.is_empty() {
            0
        } else {
            8 + bin_bytes.len()
        };

    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    // Chunk JSON
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes()); // "JSON"
    out.extend_from_slice(&json_bytes);
    // Chunk BIN
    if !bin_bytes.is_empty() {
        out.extend_from_slice(&(bin_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x004E_4942u32.to_le_bytes()); // "BIN\0"
        out.extend_from_slice(&bin_bytes);
    }
    out
}

/// Constrói um GLB de malha simples (posições f32, índices u32) com matriz opcional de nó e
/// JSON extra de material/extensões.
pub fn glb_triangulos(
    posicoes: &[[f32; 3]],
    indices: &[u32],
    matriz_no: Option<[f64; 16]>,
    extras_json: &str,
) -> Vec<u8> {
    let mut bin = Vec::new();
    let mut min_p = [f32::INFINITY; 3];
    let mut max_p = [f32::NEG_INFINITY; 3];
    for p in posicoes {
        for k in 0..3 {
            if p[k].is_finite() {
                min_p[k] = min_p[k].min(p[k]);
                max_p[k] = max_p[k].max(p[k]);
            }
            bin.extend_from_slice(&p[k].to_le_bytes());
        }
    }
    for k in 0..3 {
        if !min_p[k].is_finite() {
            min_p[k] = 0.0;
            max_p[k] = 0.0;
        }
    }
    let pos_len = bin.len();
    for &idx in indices {
        bin.extend_from_slice(&idx.to_le_bytes());
    }
    let idx_len = bin.len() - pos_len;

    let mat_str = match matriz_no {
        Some(m) => {
            let nums: Vec<String> = m
                .iter()
                .map(|v| {
                    if v.is_finite() {
                        format!("{v}")
                    } else {
                        "0.0".to_owned()
                    }
                })
                .collect();
            format!(r#","matrix":[{}]"#, nums.join(","))
        }
        None => String::new(),
    };

    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"name":"Bloco","mesh":0{mat_str}}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1{extras_json}}}]}}],"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{pos_len}}},{{"buffer":0,"byteOffset":{pos_len},"byteLength":{idx_len}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{},"type":"VEC3","min":[{},{},{}],"max":[{},{},{}]}},{{"bufferView":1,"componentType":5125,"count":{},"type":"SCALAR"}}]}}"#,
        bin.len(),
        posicoes.len(),
        min_p[0],
        min_p[1],
        min_p[2],
        max_p[0],
        max_p[1],
        max_p[2],
        indices.len(),
    );
    montar_glb(&json, &bin)
}

/// Vértices e índices de um cubo fechado de lado `l` (em metros) com normais apontando para fora
/// (`inverter = false`) ou todas invertidas para dentro (`inverter = true`).
pub fn cubo_fechado(l: f32, inverter: bool) -> (Vec<[f32; 3]>, Vec<u32>) {
    let pos = vec![
        [0.0, 0.0, 0.0],
        [l, 0.0, 0.0],
        [l, l, 0.0],
        [0.0, l, 0.0],
        [0.0, 0.0, l],
        [l, 0.0, l],
        [l, l, l],
        [0.0, l, l],
    ];
    let mut tris: Vec<[u32; 3]> = vec![
        // z = 0 (-Z)
        [0, 2, 1],
        [0, 3, 2],
        // z = l (+Z)
        [4, 5, 6],
        [4, 6, 7],
        // y = 0 (-Y)
        [0, 1, 5],
        [0, 5, 4],
        // y = l (+Y)
        [3, 6, 2],
        [3, 7, 6],
        // x = 0 (-X)
        [0, 4, 7],
        [0, 7, 3],
        // x = l (+X)
        [1, 2, 6],
        [1, 6, 5],
    ];
    if inverter {
        for t in &mut tris {
            t.swap(1, 2);
        }
    }
    let idx: Vec<u32> = tris.into_iter().flatten().collect();
    (pos, idx)
}

fn item(codigo: Codigo, gravidade: Gravidade, quantidade: u64) -> GabaritoEsperado {
    GabaritoEsperado {
        achados: vec![ItemGabarito {
            codigo,
            gravidade,
            parte: None,
            quantidade,
        }],
    }
}

/// Gera a coleção sintética completa em GLB e OBJ cobrindo B01–B18 (mais blocos sadios).
pub fn gerar_colecao_padrao() -> Vec<BlocoSintetico> {
    let mut lista = Vec::new();

    // Sadio: cubo de 0,6 m (600 mm) com normais para fora.
    {
        let (pos, idx) = cubo_fechado(0.6, false);
        lista.push(BlocoSintetico {
            nome_arquivo: "sadio_cubo_600mm.glb".into(),
            bytes: glb_triangulos(&pos, &idx, None, ""),
            esperado: GabaritoEsperado::default(),
        });
    }

    // B01: vértice NaN em GLB binário e em OBJ.
    {
        let pos = vec![
            [0.0, 0.0, 0.0],
            [0.5, 0.0, 0.0],
            [f32::NAN, 0.5, 0.0],
            [0.0, 0.5, 0.0],
            [0.5, 0.5, 0.0],
        ];
        let idx = vec![0, 1, 2, 0, 1, 4, 0, 4, 3];
        lista.push(BlocoSintetico {
            nome_arquivo: "b01_vertice_nan.glb".into(),
            bytes: glb_triangulos(&pos, &idx, None, ""),
            esperado: item(Codigo::B01, Gravidade::Bloqueante, 1),
        });

        let obj = "v 0 0 0\nv 500 0 0\nv NaN 500 0\nv 0 500 0\nf 1 2 3\nf 1 2 4\n";
        lista.push(BlocoSintetico {
            nome_arquivo: "b01_vertice_nan.obj".into(),
            bytes: obj.as_bytes().to_vec(),
            esperado: item(Codigo::B01, Gravidade::Bloqueante, 1),
        });
    }

    // B02: triângulo degenerado (vértices repetidos / área 0 exata) + B02i micro-triângulo legítimo.
    {
        let pos = vec![[0.0, 0.0, 0.0], [0.5, 0.0, 0.0], [0.0, 0.5, 0.0]];
        let idx = vec![0, 1, 2, 0, 0, 1];
        lista.push(BlocoSintetico {
            nome_arquivo: "b02_degenerado.glb".into(),
            bytes: glb_triangulos(&pos, &idx, None, ""),
            esperado: item(Codigo::B02, Gravidade::Atencao, 1),
        });

        // Micro-triângulo de curva (~0.00001 mm² = 1e-11 m²): lado ~0.00001 m (0.01 mm).
        let pos_micro = vec![
            [0.0, 0.0, 0.0],
            [0.5, 0.0, 0.0],
            [0.0, 0.5, 0.0],
            [0.0, 0.0, 0.1],
            [0.00001, 0.0, 0.1],
            [0.0, 0.00001, 0.1],
        ];
        let idx_micro = vec![0, 1, 2, 3, 4, 5];
        lista.push(BlocoSintetico {
            nome_arquivo: "b02i_micro_curva.glb".into(),
            bytes: glb_triangulos(&pos_micro, &idx_micro, None, ""),
            esperado: item(Codigo::B02i, Gravidade::Informacao, 1),
        });
    }

    // B03: faces duplicadas exatas no mesmo nó.
    {
        let pos = vec![[0.0, 0.0, 0.0], [0.5, 0.0, 0.0], [0.0, 0.5, 0.0]];
        let idx = vec![0, 1, 2, 0, 1, 2];
        lista.push(BlocoSintetico {
            nome_arquivo: "b03_duplicata_exata.glb".into(),
            bytes: glb_triangulos(&pos, &idx, None, ""),
            esperado: item(Codigo::B03, Gravidade::Atencao, 1),
        });
    }

    // B04: cubo fechado com normais invertidas (e folha aberta sadiamente sem B04).
    {
        let (pos, idx) = cubo_fechado(0.6, true);
        lista.push(BlocoSintetico {
            nome_arquivo: "b04_cubo_invertido.glb".into(),
            bytes: glb_triangulos(&pos, &idx, None, ""),
            esperado: item(Codigo::B04, Gravidade::Atencao, 12),
        });
    }

    // B05 (espelho) e B05a (achatada).
    {
        let (pos, idx) = cubo_fechado(0.6, false);
        let espelho = [
            -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        lista.push(BlocoSintetico {
            nome_arquivo: "b05_matriz_espelho.glb".into(),
            bytes: glb_triangulos(&pos, &idx, Some(espelho), ""),
            esperado: item(Codigo::B05, Gravidade::Atencao, 1),
        });

        let achatada = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        lista.push(BlocoSintetico {
            nome_arquivo: "b05a_matriz_achatada.glb".into(),
            bytes: glb_triangulos(&pos, &idx, Some(achatada), ""),
            esperado: item(Codigo::B05a, Gravidade::Grave, 1),
        });
    }

    // B06: escala absurda (abajur de 3 km = 3000 m) e puxador de 3 mm (Atenção, nunca Grave).
    {
        let (pos_km, idx_km) = cubo_fechado(3000.0, false);
        lista.push(BlocoSintetico {
            nome_arquivo: "b06_abajur_3km.glb".into(),
            bytes: glb_triangulos(&pos_km, &idx_km, None, ""),
            esperado: item(Codigo::B06, Gravidade::Atencao, 1),
        });
        let (pos_mm, idx_mm) = cubo_fechado(0.003, false);
        lista.push(BlocoSintetico {
            nome_arquivo: "b06_puxador_3mm.glb".into(),
            bytes: glb_triangulos(&pos_mm, &idx_mm, None, ""),
            esperado: item(Codigo::B06, Gravidade::Atencao, 1),
        });
    }

    // B07: bloco a 50 km da origem (50_000 m).
    {
        let (mut pos, idx) = cubo_fechado(0.6, false);
        for p in &mut pos {
            p[0] += 50_000.0;
        }
        lista.push(BlocoSintetico {
            nome_arquivo: "b07_longe_50km.glb".into(),
            bytes: glb_triangulos(&pos, &idx, None, ""),
            esperado: item(Codigo::B07, Gravidade::Atencao, 1),
        });
    }

    // B08: material transparente (alfa 0.3 -> vidro).
    {
        let (pos, idx) = cubo_fechado(0.6, false);
        let mut bin = Vec::new();
        for p in &pos {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let pos_len = bin.len();
        for &i in &idx {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        let idx_len = bin.len() - pos_len;
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"name":"Vidro","mesh":0}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1,"material":0}}]}}],"materials":[{{"name":"Vidro","alphaMode":"BLEND","pbrMetallicRoughness":{{"baseColorFactor":[0.8,0.9,1.0,0.3]}}}}],"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{pos_len}}},{{"buffer":0,"byteOffset":{pos_len},"byteLength":{idx_len}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{},"type":"VEC3","min":[0,0,0],"max":[0.6,0.6,0.6]}},{{"bufferView":1,"componentType":5125,"count":{},"type":"SCALAR"}}]}}"#,
            bin.len(),
            pos.len(),
            idx.len()
        );
        lista.push(BlocoSintetico {
            nome_arquivo: "b08_vidro_alfa03.glb".into(),
            bytes: montar_glb(&json, &bin),
            esperado: item(Codigo::B08, Gravidade::Atencao, 1),
        });
    }

    // B09: cor fora da faixa (canal > 1.0).
    {
        let (pos, idx) = cubo_fechado(0.6, false);
        let mut bin = Vec::new();
        for p in &pos {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let pos_len = bin.len();
        for &i in &idx {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        let idx_len = bin.len() - pos_len;
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"name":"CorEstourada","mesh":0}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1,"material":0}}]}}],"materials":[{{"name":"Estourado","pbrMetallicRoughness":{{"baseColorFactor":[2.5,-0.2,0.5,1.0]}}}}],"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{pos_len}}},{{"buffer":0,"byteOffset":{pos_len},"byteLength":{idx_len}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{},"type":"VEC3","min":[0,0,0],"max":[0.6,0.6,0.6]}},{{"bufferView":1,"componentType":5125,"count":{},"type":"SCALAR"}}]}}"#,
            bin.len(),
            pos.len(),
            idx.len()
        );
        lista.push(BlocoSintetico {
            nome_arquivo: "b09_cor_fora_faixa.glb".into(),
            bytes: montar_glb(&json, &bin),
            esperado: item(Codigo::B09, Gravidade::Grave, 1),
        });
    }

    // B10: textura faltando / corrompida.
    {
        let (pos, idx) = cubo_fechado(0.6, false);
        let mut bin = Vec::new();
        for p in &pos {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let pos_len = bin.len();
        for &i in &idx {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        let idx_len = bin.len() - pos_len;
        let tex_offset = bin.len();
        bin.extend_from_slice(b"NAO_E_PNG_CORROMPIDO");
        let tex_len = bin.len() - tex_offset;
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"name":"TexRuim","mesh":0}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1,"material":0}}]}}],"materials":[{{"name":"M","pbrMetallicRoughness":{{"baseColorTexture":{{"index":0}}}}}}],"textures":[{{"source":0}}],"images":[{{"bufferView":2,"mimeType":"image/png"}}],"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{pos_len}}},{{"buffer":0,"byteOffset":{pos_len},"byteLength":{idx_len}}},{{"buffer":0,"byteOffset":{tex_offset},"byteLength":{tex_len}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{},"type":"VEC3","min":[0,0,0],"max":[0.6,0.6,0.6]}},{{"bufferView":1,"componentType":5125,"count":{},"type":"SCALAR"}}]}}"#,
            bin.len(),
            pos.len(),
            idx.len()
        );
        lista.push(BlocoSintetico {
            nome_arquivo: "b10_textura_corrompida.glb".into(),
            bytes: montar_glb(&json, &bin),
            esperado: item(Codigo::B10, Gravidade::Atencao, 1),
        });
    }

    // B13: lixo interno (nó vazio + material sem uso).
    {
        let (pos, idx) = cubo_fechado(0.6, false);
        let mut bin = Vec::new();
        for p in &pos {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let pos_len = bin.len();
        for &i in &idx {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        let idx_len = bin.len() - pos_len;
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0,1]}}],"nodes":[{{"name":"Cubo","mesh":0}},{{"name":"NoVazio"}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1,"material":0}}]}}],"materials":[{{"name":"Usado"}},{{"name":"SobraNaoUsada"}}],"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{pos_len}}},{{"buffer":0,"byteOffset":{pos_len},"byteLength":{idx_len}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{},"type":"VEC3","min":[0,0,0],"max":[0.6,0.6,0.6]}},{{"bufferView":1,"componentType":5125,"count":{},"type":"SCALAR"}}]}}"#,
            bin.len(),
            pos.len(),
            idx.len()
        );
        lista.push(BlocoSintetico {
            nome_arquivo: "b13_lixo_interno.glb".into(),
            bytes: montar_glb(&json, &bin),
            esperado: item(Codigo::B13, Gravidade::Informacao, 2),
        });
    }

    // B14: glTF com KHR_lights_punctual e emissiveFactor.
    {
        let (pos, idx) = cubo_fechado(0.6, false);
        let mut bin = Vec::new();
        for p in &pos {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let pos_len = bin.len();
        for &i in &idx {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        let idx_len = bin.len() - pos_len;
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"extensionsUsed":["KHR_lights_punctual"],"extensions":{{"KHR_lights_punctual":{{"lights":[{{"type":"point","color":[1,1,1],"intensity":500.0}}]}}}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"name":"Abajur","mesh":0,"extensions":{{"KHR_lights_punctual":{{"light":0}}}}}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1,"material":0}}]}}],"materials":[{{"name":"Cupula","emissiveFactor":[1.0,0.9,0.7]}}],"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{pos_len}}},{{"buffer":0,"byteOffset":{pos_len},"byteLength":{idx_len}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{},"type":"VEC3","min":[0,0,0],"max":[0.6,0.6,0.6]}},{{"bufferView":1,"componentType":5125,"count":{},"type":"SCALAR"}}]}}"#,
            bin.len(),
            pos.len(),
            idx.len()
        );
        lista.push(BlocoSintetico {
            nome_arquivo: "b14_luz_e_emissao.glb".into(),
            bytes: montar_glb(&json, &bin),
            esperado: item(Codigo::B14, Gravidade::Atencao, 2),
        });
    }

    // B16: bloco vazio (só nós sem malha).
    {
        let json = r#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"name":"Vazio"}]}"#;
        lista.push(BlocoSintetico {
            nome_arquivo: "b16_bloco_vazio.glb".into(),
            bytes: montar_glb(json, &[]),
            esperado: item(Codigo::B16, Gravidade::Bloqueante, 1),
        });
    }

    // B17: cadeira normal com um vértice perdido a 2 km (2000 m).
    {
        let (mut pos, mut idx) = cubo_fechado(0.6, false);
        // Adiciona vários vértices normais para garantir que o P99 fique no cubo de 0.6 m
        // e apenas 1 vértice perdido fique a 2 km.
        for k in 0..120 {
            let t = (k as f32) * 0.004;
            pos.push([t, t, 0.0]);
        }
        let base = pos.len() as u32;
        pos.push([2000.0, 0.0, 0.0]);
        pos.push([0.1, 0.0, 0.0]);
        pos.push([0.0, 0.1, 0.0]);
        idx.extend_from_slice(&[base, base + 1, base + 2]);
        lista.push(BlocoSintetico {
            nome_arquivo: "b17_vertice_perdido_2km.glb".into(),
            bytes: glb_triangulos(&pos, &idx, None, ""),
            esperado: item(Codigo::B17, Gravidade::Atencao, 1),
        });
    }

    // B18: arquivo truncado (não abre).
    {
        lista.push(BlocoSintetico {
            nome_arquivo: "b18_arquivo_truncado.glb".into(),
            bytes: b"glTF\x02\x00\x00\x00\xff\xff\x00\x00truncado".to_vec(),
            esperado: item(Codigo::B18, Gravidade::Bloqueante, 1),
        });
    }

    lista
}

/// Grava a coleção sintética (arquivos + `<nome>.laudo.json`) na pasta indicada.
pub fn gravar_colecao_em(pasta: &Path, blocos: &[BlocoSintetico]) -> Result<(), String> {
    std::fs::create_dir_all(pasta).map_err(|e| format!("criar pasta: {e}"))?;
    for b in blocos {
        let arq = pasta.join(&b.nome_arquivo);
        std::fs::write(&arq, &b.bytes).map_err(|e| format!("gravar bloco: {e}"))?;
        let laudo_path = pasta.join(format!("{}.laudo.json", b.nome_arquivo));
        let json = serde_json::to_string_pretty(&b.esperado)
            .map_err(|e| format!("serializar gabarito: {e}"))?;
        std::fs::write(&laudo_path, json).map_err(|e| format!("gravar gabarito: {e}"))?;
    }
    Ok(())
}
