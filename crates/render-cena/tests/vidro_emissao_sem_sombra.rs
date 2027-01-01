//! Provas dos materiais de luz no `.glb`: emissão (só com intensidade), vidro (transmissão), o
//! nó `sem_sombra` e o nó `so_para_a_camera` (o teto da foto 360°). As extensões usadas ficam em
//! `extensionsUsed`; os dois extras são do nó, não de extensão.

use render_cena::{MaterialRender, PecaRender, TexturasDoMaterial, escrever_glb};
use serde_json::Value;

fn u32_le(b: &[u8], pos: usize) -> usize {
    u32::from_le_bytes(b[pos..pos + 4].try_into().unwrap()) as usize
}

/// O JSON do `.glb` (só o trecho JSON; o resto já é provado em `exportacao.rs`).
fn json_do_glb(glb: &[u8]) -> Value {
    let tam_json = u32_le(glb, 12);
    serde_json::from_slice(&glb[20..20 + tam_json]).expect("JSON do glTF")
}

fn material(nome: &str) -> MaterialRender {
    MaterialRender {
        nome: nome.into(),
        cor_linear: [0.8, 0.8, 0.8, 1.0],
        rugosidade: 0.5,
        metalico: 0.0,
        texturas: TexturasDoMaterial::default(),
        emissao: [0.0; 3],
        intensidade_emissao: 0.0,
        transmissao: 0.0,
    }
}

fn peca(nome: &str, material: MaterialRender, sem_sombra: bool) -> PecaRender {
    peca_com(nome, material, sem_sombra, false)
}

fn peca_com(
    nome: &str,
    material: MaterialRender,
    sem_sombra: bool,
    so_para_a_camera: bool,
) -> PecaRender {
    PecaRender {
        nome: nome.into(),
        material,
        triangulos: vec![[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]],
        uvs: Vec::new(),
        sem_sombra,
        so_para_a_camera,
    }
}

fn usadas(json: &Value) -> Vec<String> {
    json.get("extensionsUsed")
        .and_then(Value::as_array)
        .map(|v| {
            v.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn emissao_so_sai_com_intensidade() {
    let mut m = material("lampada");
    m.emissao = [1.0, 0.5, 0.0];
    m.intensidade_emissao = 3000.0;
    let json = json_do_glb(&escrever_glb(&[peca("lampada", m, false)]));
    let mat = &json["materials"][0];
    assert_eq!(mat["emissiveFactor"], serde_json::json!([1.0, 0.5, 0.0]));
    assert_eq!(
        mat["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"],
        serde_json::json!(3000.0)
    );
    assert!(usadas(&json).contains(&"KHR_materials_emissive_strength".to_string()));
}

#[test]
fn sem_intensidade_nao_ha_emissao_nem_extensao() {
    let mut m = material("parede");
    m.emissao = [1.0, 1.0, 1.0];
    let json = json_do_glb(&escrever_glb(&[peca("parede", m, false)]));
    let mat = &json["materials"][0];
    assert!(mat.get("emissiveFactor").is_none(), "{mat}");
    assert!(mat.get("extensions").is_none(), "{mat}");
    assert!(usadas(&json).is_empty());
}

#[test]
fn vidro_leva_a_transmissao_e_a_extensao_listada() {
    let mut m = material("vidro");
    m.transmissao = 0.9;
    let json = json_do_glb(&escrever_glb(&[peca("porta", m, false)]));
    // f32 no arquivo: 0,9 sai como 0,8999999761581421.
    let fator =
        json["materials"][0]["extensions"]["KHR_materials_transmission"]["transmissionFactor"]
            .as_f64()
            .unwrap();
    assert!((fator - 0.9).abs() < 1e-6, "transmissionFactor {fator}");
    assert!(usadas(&json).contains(&"KHR_materials_transmission".to_string()));
}

#[test]
fn sem_vidro_nao_ha_extensao_de_transmissao() {
    let json = json_do_glb(&escrever_glb(&[peca("parede", material("parede"), false)]));
    assert!(!usadas(&json).contains(&"KHR_materials_transmission".to_string()));
}

#[test]
fn peca_sem_sombra_leva_o_extra_no_no() {
    let json = json_do_glb(&escrever_glb(&[
        peca("globo", material("globo"), true),
        peca("teto", material("teto"), false),
    ]));
    let nos = json["nodes"].as_array().unwrap();
    assert_eq!(nos[0]["extras"]["sem_sombra"], serde_json::json!(true));
    assert!(nos[1].get("extras").is_none(), "{}", nos[1]);
}

#[test]
fn peca_so_para_a_camera_leva_o_extra_sozinho() {
    let json = json_do_glb(&escrever_glb(&[peca_com(
        "teto",
        material("teto"),
        false,
        true,
    )]));
    let no = &json["nodes"][0];
    assert_eq!(
        no["extras"],
        serde_json::json!({ "so_para_a_camera": true })
    );
    assert!(usadas(&json).is_empty(), "o extra do nó não é extensão");
}

#[test]
fn peca_com_os_dois_extras_leva_os_dois_no_mesmo_no() {
    let json = json_do_glb(&escrever_glb(&[peca_com(
        "peca",
        material("peca"),
        true,
        true,
    )]));
    assert_eq!(
        json["nodes"][0]["extras"],
        serde_json::json!({ "sem_sombra": true, "so_para_a_camera": true })
    );
}

#[test]
fn peca_sem_os_dois_extras_nao_tem_extras_no_no() {
    let json = json_do_glb(&escrever_glb(&[peca_com(
        "parede",
        material("parede"),
        false,
        false,
    )]));
    assert!(
        json["nodes"][0].get("extras").is_none(),
        "{}",
        json["nodes"][0]
    );
}
