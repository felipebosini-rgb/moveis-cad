//! Testes de ocorrências estruturadas (Q1a) nos leitores do importador.

use importador::cena::Opcoes;
use importador::collada::ler_collada;
use importador::gltf::ler_glb;
use importador::obj::ler_obj;
use importador::recursos::{RecursosEmMemoria, SemRecursos};
use importador::{CodigoDeMotivo, CodigoDeOcorrencia, ErroImportacao, Formato, ler_bytes};
use serde_json::json;

fn montar_glb(raiz: &serde_json::Value, bin: Option<&[u8]>) -> Vec<u8> {
    let mut json_bytes = serde_json::to_vec(raiz).unwrap();
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    let mut bin_padded = bin.map(|b| b.to_vec()).unwrap_or_default();
    while !bin_padded.len().is_multiple_of(4) {
        bin_padded.push(0);
    }
    let tem_bin = !bin_padded.is_empty();
    let total = 12 + 8 + json_bytes.len() + if tem_bin { 8 + bin_padded.len() } else { 0 };
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    if tem_bin {
        out.extend_from_slice(&(bin_padded.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        out.extend_from_slice(&bin_padded);
    }
    out
}

#[test]
fn gltf_registra_luz_emissao_transparencia_e_vertice_nan() {
    let mut bin = Vec::new();
    for v in [f32::NAN, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    let doc = json!({
        "asset": { "version": "2.0" },
        "extensionsUsed": ["KHR_lights_punctual"],
        "extensions": {
            "KHR_lights_punctual": {
                "lights": [{
                    "type": "point",
                    "color": [1.0, 0.9, 0.8],
                    "intensity": 50.0
                }]
            }
        },
        "scene": 0,
        "scenes": [{ "nodes": [0, 1] }],
        "nodes": [
            { "mesh": 0 },
            {
                "translation": [1.0, 2.0, 3.0],
                "extensions": { "KHR_lights_punctual": { "light": 0 } }
            }
        ],
        "materials": [{
            "name": "VidroEmissivo",
            "alphaMode": "BLEND",
            "emissiveFactor": [0.5, 0.5, 0.5],
            "pbrMetallicRoughness": {
                "baseColorFactor": [0.8, 0.9, 1.0, 0.3]
            }
        }],
        "meshes": [{
            "primitives": [{
                "attributes": { "POSITION": 0 },
                "material": 0
            }]
        }],
        "accessors": [{
            "bufferView": 0,
            "componentType": 5126,
            "count": 3,
            "type": "VEC3"
        }],
        "bufferViews": [{
            "buffer": 0,
            "byteOffset": 0,
            "byteLength": bin.len()
        }],
        "buffers": [{ "byteLength": bin.len() }]
    });

    let glb = montar_glb(&doc, Some(&bin));
    let cena = ler_glb(&glb, &Opcoes::default()).unwrap();
    assert!((cena.materiais[0].opacidade - 0.3).abs() < 1e-6);
    assert!(!cena.materiais[0].vidro);

    let tem = |cod| cena.ocorrencias.iter().any(|o| o.codigo == cod);
    assert!(tem(CodigoDeOcorrencia::VerticeNaoFinito));
    assert!(tem(CodigoDeOcorrencia::LuzEmbutida));
    assert!(tem(CodigoDeOcorrencia::EmissaoNoMaterial));
    assert!(tem(CodigoDeOcorrencia::TransparenciaNoMaterial));

    let luz = cena
        .ocorrencias
        .iter()
        .find(|o| o.codigo == CodigoDeOcorrencia::LuzEmbutida)
        .unwrap();
    assert_eq!(luz.no, Some(1));
    let dados = luz.dados.as_ref().unwrap();
    // glTF é Y para cima: (1, 2, 3) m vira (1000, -3000, 2000) mm com Z para cima.
    assert_eq!(dados["posicao_mm"], json!([1000.0, -3000.0, 2000.0]));
    assert_eq!(dados["intensidade"], json!(50.0));
    // Dado novo: a posição já sai em Z para cima, e o laudo diz isso (a marca "eixos").
    assert_eq!(dados["eixos"], json!("z_para_cima"));
}

/// Luz de glTF sem `intensity`: o dado não traz intensidade (quem usa põe o padrão, nunca 1), e com
/// `axiordos.eixo_para_cima = "z"` a posição sai como está.
fn gltf_com_luz_sem_intensidade(eixo: Option<&str>) -> serde_json::Value {
    let mut asset = json!({ "version": "2.0" });
    if let Some(e) = eixo {
        asset["extras"] = json!({ "axiordos": { "eixo_para_cima": e } });
    }
    json!({
        "asset": asset,
        "extensionsUsed": ["KHR_lights_punctual"],
        "extensions": { "KHR_lights_punctual": { "lights": [{ "type": "spot", "spot": {} }] } },
        "scene": 0,
        "scenes": [{ "nodes": [0, 1] }],
        "nodes": [
            { "mesh": 0 },
            {
                "translation": [1.0, 2.0, 3.0],
                "extensions": { "KHR_lights_punctual": { "light": 0 } }
            }
        ],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 } }] }],
        "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" }],
        "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": 36 }],
        "buffers": [{ "byteLength": 36 }]
    })
}

#[test]
fn gltf_luz_sem_intensidade_nao_grava_valor_e_eixo_z_nao_gira() {
    let mut bin = Vec::new();
    for v in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    let dados_de = |eixo: Option<&str>| {
        let glb = montar_glb(&gltf_com_luz_sem_intensidade(eixo), Some(&bin));
        let cena = ler_glb(&glb, &Opcoes::default()).unwrap();
        cena.ocorrencias
            .iter()
            .find(|o| o.codigo == CodigoDeOcorrencia::LuzEmbutida)
            .and_then(|o| o.dados.clone())
            .expect("luz registrada")
    };
    // Y para cima (padrão do glTF): (1, 2, 3) m vira (1000, -3000, 2000) mm.
    let y = dados_de(None);
    assert_eq!(y["posicao_mm"], json!([1000.0, -3000.0, 2000.0]));
    assert!(y.get("intensidade").is_none(), "{y}");
    assert_eq!(y["angulo_externo_rad"], json!(std::f64::consts::FRAC_PI_4));
    // Z para cima (exportado pelo Axiordos): a posição não gira.
    let z = dados_de(Some("z"));
    assert_eq!(z["posicao_mm"], json!([1000.0, 2000.0, 3000.0]));
}

#[test]
fn obj_registra_transparencia_textura_nao_achada_e_uv_nan() {
    let mtl = b"newmtl Vidro\nKd 0.9 0.95 1.0\nd 0.4\nmap_Kd sumiu.png\n";
    let obj = b"mtllib mat.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 NaN\nvt 1 0\nvt 0 1\nusemtl Vidro\nf 1/1 2/2 3/3\n";
    let recursos = RecursosEmMemoria::novo().com("mat.mtl", mtl);
    let cena = ler_obj(obj, &recursos, &Opcoes::default()).unwrap();
    assert!((cena.materiais[0].opacidade - 0.4).abs() < 1e-6);
    assert!(
        cena.ocorrencias
            .iter()
            .any(|o| o.codigo == CodigoDeOcorrencia::TransparenciaNoMaterial)
    );
    assert!(
        cena.ocorrencias
            .iter()
            .any(|o| o.codigo == CodigoDeOcorrencia::TexturaNaoAchada)
    );
    assert!(
        cena.ocorrencias
            .iter()
            .any(|o| o.codigo == CodigoDeOcorrencia::UvNaoFinita)
    );
}

#[test]
fn collada_registra_transparencia() {
    let dae = r##"<?xml version="1.0" encoding="utf-8"?>
<COLLADA xmlns="http://www.collada.org/2005/11/COLLADASchema" version="1.4.1">
  <asset><unit meter="1" name="m"/><up_axis>Y_UP</up_axis></asset>
  <library_effects>
    <effect id="eff">
      <profile_COMMON><technique sid="common"><lambert>
        <diffuse><color>0.8 0.9 1.0 1.0</color></diffuse>
        <transparency><float>0.25</float></transparency>
      </lambert></technique></profile_COMMON>
    </effect>
  </library_effects>
  <library_materials>
    <material id="mat" name="Vidro"><instance_effect url="#eff"/></material>
  </library_materials>
  <library_geometries>
    <geometry id="geo"><mesh>
      <source id="pos">
        <float_array id="pa" count="9">0 0 0 1 0 0 0 1 0</float_array>
        <technique_common><accessor source="#pa" count="3" stride="3">
          <param name="X" type="float"/><param name="Y" type="float"/><param name="Z" type="float"/>
        </accessor></technique_common>
      </source>
      <vertices id="verts"><input semantic="POSITION" source="#pos"/></vertices>
      <triangles material="sym" count="1">
        <input semantic="VERTEX" source="#verts" offset="0"/>
        <p>0 1 2</p>
      </triangles>
    </mesh></geometry>
  </library_geometries>
  <library_visual_scenes>
    <visual_scene id="vs">
      <node id="n0">
        <instance_geometry url="#geo">
          <bind_material><technique_common>
            <instance_material symbol="sym" target="#mat"/>
          </technique_common></bind_material>
        </instance_geometry>
      </node>
    </visual_scene>
  </library_visual_scenes>
  <scene><instance_visual_scene url="#vs"/></scene>
</COLLADA>"##;
    let cena = ler_collada(dae.as_bytes(), &SemRecursos, &Opcoes::default()).unwrap();
    assert!((cena.materiais[0].opacidade - 0.25).abs() < 1e-6);
    assert!(
        cena.ocorrencias
            .iter()
            .any(|o| o.codigo == CodigoDeOcorrencia::TransparenciaNoMaterial)
    );
}

#[test]
fn motivo_para_laudo_classifica_erros() {
    let err = ler_bytes(
        Formato::Glb,
        b"glTF\x02\x00\x00\x00",
        &SemRecursos,
        &Opcoes::default(),
    )
    .unwrap_err();
    let (codigo, texto) = err.motivo_para_laudo();
    assert_eq!(codigo, CodigoDeMotivo::ArquivoCorrompidoOuTruncado);
    assert!(!texto.is_empty());

    let (cod_desc, _) = (ErroImportacao::FormatoDesconhecido {
        extensao: Some("xyz".into()),
    })
    .motivo_para_laudo();
    assert_eq!(cod_desc, CodigoDeMotivo::FormatoDesconhecido);
}

fn glb_so_com_material(material: serde_json::Value) -> Vec<u8> {
    let doc = json!({
        "asset": { "version": "2.0" },
        "materials": [material]
    });
    montar_glb(&doc, None)
}

#[test]
fn gltf_sem_alpha_mode_e_opaco_mesmo_com_alfa_no_fator() {
    let glb = glb_so_com_material(json!({
        "name": "SemAlphaMode",
        "pbrMetallicRoughness": {
            "baseColorFactor": [0.8, 0.9, 1.0, 0.5]
        }
    }));
    let cena = ler_glb(&glb, &Opcoes::default()).unwrap();
    assert!((cena.materiais[0].opacidade - 1.0).abs() < 1e-6);
    assert!(!cena.materiais[0].vidro);
    assert!(
        !cena
            .ocorrencias
            .iter()
            .any(|o| o.codigo == CodigoDeOcorrencia::TransparenciaNoMaterial)
    );
}

#[test]
fn gltf_alpha_mode_opaque_ignora_alfa_no_fator() {
    let glb = glb_so_com_material(json!({
        "name": "OpacoExplicito",
        "alphaMode": "OPAQUE",
        "pbrMetallicRoughness": {
            "baseColorFactor": [0.8, 0.9, 1.0, 0.5]
        }
    }));
    let cena = ler_glb(&glb, &Opcoes::default()).unwrap();
    assert!((cena.materiais[0].opacidade - 1.0).abs() < 1e-6);
    assert!(
        !cena
            .ocorrencias
            .iter()
            .any(|o| o.codigo == CodigoDeOcorrencia::TransparenciaNoMaterial)
    );
}

#[test]
fn gltf_alpha_mode_blend_com_alfa_meio_e_transparente() {
    let glb = glb_so_com_material(json!({
        "name": "Vidro",
        "alphaMode": "BLEND",
        "pbrMetallicRoughness": {
            "baseColorFactor": [0.8, 0.9, 1.0, 0.5]
        }
    }));
    let cena = ler_glb(&glb, &Opcoes::default()).unwrap();
    assert!((cena.materiais[0].opacidade - 0.5).abs() < 1e-6);
    assert!(
        cena.ocorrencias
            .iter()
            .any(|o| o.codigo == CodigoDeOcorrencia::TransparenciaNoMaterial)
    );
}
