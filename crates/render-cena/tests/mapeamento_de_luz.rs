//! Prova do mapeamento de `Aparencia` para o material do `.glb` (projeto.rs): espelho acima de
//! `reflexo` 0,5 (não em 0,5), vidro acima de `transparencia` 0,02 (não em 0,02), e emissão só
//! com intensidade. Passa pela exportação completa, como a foto final.

use modelo::Id;
use render_cena::{OpcoesDaFoto, cena_de_texturas, exportar_para_pasta};
use serde_json::Value;
use vista3d::{Aparencia, CenaVista, MalhaMundo, ReferenciaObjeto};

/// Uma cena com um triângulo e uma só aparência (id 1).
fn cena_com(aparencia: Aparencia) -> CenaVista {
    let malha = MalhaMundo {
        posicoes: vec![[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0], [0.0, 1000.0, 0.0]],
        triangulos: vec![[0, 1, 2]],
        cores: vec![[255, 255, 255, 255]],
        aparencias: vec![1],
        ..Default::default()
    };
    let mut cena = CenaVista::vazia();
    cena.aparencias = vec![aparencia];
    cena.adicionar(
        ReferenciaObjeto::ModeloLivre { objeto: Id::novo() },
        "Teste".into(),
        malha,
    );
    cena
}

/// O material 0 do `.glb` que a exportação grava para esta aparência.
fn material_de(aparencia: Aparencia, nome: &str) -> Value {
    let pasta = std::env::temp_dir().join(format!(
        "render-cena-mapeamento-{nome}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&pasta);
    let (_, mut opcoes): (_, OpcoesDaFoto) = cena_de_texturas();
    opcoes.nome = nome.into();
    exportar_para_pasta(&cena_com(aparencia), &opcoes, &pasta).expect("exporta");
    let glb = std::fs::read(pasta.join(format!("{nome}.glb"))).expect("lê o glb");
    let tam = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let json: Value = serde_json::from_slice(&glb[20..20 + tam]).expect("JSON do glTF");
    let _ = std::fs::remove_dir_all(&pasta);
    json["materials"][0].clone()
}

fn opaca(reflexo: f32, transparencia: f32) -> Aparencia {
    Aparencia {
        reflexo,
        transparencia,
        ..Aparencia::opaca("Teste", [200, 180, 150], 0.5, 0.0)
    }
}

#[test]
fn reflexo_de_meio_nao_e_espelho() {
    let m = material_de(opaca(0.5, 0.0), "meio");
    assert_eq!(m["pbrMetallicRoughness"]["metallicFactor"], 0.0);
    assert_eq!(m["pbrMetallicRoughness"]["roughnessFactor"], 0.5);
}

#[test]
fn reflexo_acima_de_meio_e_espelho_metal_sem_rugosidade() {
    let m = material_de(opaca(0.51, 0.0), "espelho");
    assert_eq!(m["pbrMetallicRoughness"]["metallicFactor"], 1.0);
    assert_eq!(m["pbrMetallicRoughness"]["roughnessFactor"], 0.0);
    assert!(m["pbrMetallicRoughness"].get("baseColorTexture").is_none());
}

#[test]
fn transparencia_de_dois_centesimos_nao_e_vidro() {
    let m = material_de(opaca(0.0, 0.02), "limiar_vidro");
    assert!(m.get("extensions").is_none(), "{m}");
}

#[test]
fn transparencia_acima_de_dois_centesimos_e_vidro_com_transmissao() {
    let m = material_de(opaca(0.0, 0.021), "vidro");
    let fator = m["extensions"]["KHR_materials_transmission"]["transmissionFactor"]
        .as_f64()
        .unwrap();
    assert!((fator - 0.021).abs() < 1e-6, "{fator}");
}

#[test]
fn emissao_so_vai_com_intensidade() {
    let sem = Aparencia {
        emissao: [1.0, 1.0, 1.0],
        ..opaca(0.0, 0.0)
    };
    assert!(
        material_de(sem, "emissao_zero")
            .get("emissiveFactor")
            .is_none()
    );
    let com = Aparencia {
        emissao: [1.0, 0.5, 0.0],
        intensidade_emissao: 3000.0,
        ..opaca(0.0, 0.0)
    };
    let m = material_de(com, "emissao");
    assert_eq!(m["emissiveFactor"], serde_json::json!([1.0, 0.5, 0.0]));
    assert_eq!(
        m["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"],
        3000.0
    );
}

#[test]
fn emissao_e_intensidade_ficam_nos_limites() {
    // Canal 2,0 vira 1; intensidade acima de 1e7 vira 1e7; o que não é finito vira 0.
    let alto = Aparencia {
        emissao: [2.0, 0.5, -1.0],
        intensidade_emissao: 2.0e7,
        ..opaca(0.0, 0.0)
    };
    let m = material_de(alto, "emissao_alta");
    assert_eq!(m["emissiveFactor"], serde_json::json!([1.0, 0.5, 0.0]));
    assert_eq!(
        m["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"],
        1.0e7
    );
    let no_limite = Aparencia {
        emissao: [1.0, 0.0, 0.0],
        intensidade_emissao: 1.0e7,
        ..opaca(0.0, 0.0)
    };
    let m = material_de(no_limite, "emissao_no_limite");
    assert_eq!(
        m["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"],
        1.0e7
    );
    // Canal NaN vira 0; intensidade infinita vira 0, e então não há emissão nenhuma.
    let canal_nan = Aparencia {
        emissao: [f32::NAN, 0.5, 0.0],
        intensidade_emissao: 5.0,
        ..opaca(0.0, 0.0)
    };
    let m = material_de(canal_nan, "emissao_canal_nan");
    assert_eq!(m["emissiveFactor"], serde_json::json!([0.0, 0.5, 0.0]));
    assert_eq!(
        m["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"],
        5.0
    );
    let intensidade_infinita = Aparencia {
        emissao: [1.0, 1.0, 1.0],
        intensidade_emissao: f32::INFINITY,
        ..opaca(0.0, 0.0)
    };
    let m = material_de(intensidade_infinita, "emissao_infinita");
    assert!(m.get("emissiveFactor").is_none());
}

#[test]
fn transmissao_fica_entre_0_e_1() {
    let alta = Aparencia {
        transparencia: 1.5,
        ..opaca(0.0, 0.0)
    };
    let m = material_de(alta, "vidro_alto");
    assert_eq!(
        m["extensions"]["KHR_materials_transmission"]["transmissionFactor"],
        1.0
    );
    let no_limite = Aparencia {
        transparencia: 1.0,
        ..opaca(0.0, 0.0)
    };
    let m = material_de(no_limite, "vidro_no_limite");
    assert_eq!(
        m["extensions"]["KHR_materials_transmission"]["transmissionFactor"],
        1.0
    );
}
