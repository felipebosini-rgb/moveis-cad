//! As imagens das texturas (`Textura::bytes`) por formato: a imagem embutida (glTF por
//! `bufferView` e `data:`), a externa lida pelo `Recursos` (glTF com nome codificado, FBX), e os
//! limites contra arquivo hostil (imagem grande demais, formato que não é PNG nem JPEG).

mod fbx_comum;
mod gltf_comum;

use std::sync::Arc;

use fbx_comum::{Arquivo, geometria, ligar, ligar_textura, material, modelo_identidade, textura};
use gltf_comum::montar_glb;
use importador::cena::{CenaBruta, Eixo, Formato, MAX_BYTES_POR_IMAGEM, Opcoes, Textura, montar};
use importador::fbx::ler_fbx;
use importador::gltf::{ler_glb, ler_gltf};
use importador::recursos::RecursosEmMemoria;
use serde_json::json;

/// Uma imagem de teste: a assinatura de PNG seguida de lixo (o importador só confere o formato).
const PNG: &[u8] = b"\x89PNG\r\n\x1a\nimagem de teste";
/// Uma imagem de teste com a assinatura de JPEG.
const JPEG: &[u8] = b"\xFF\xD8\xFF\xE0teste";

/// Um `.glb` com a imagem PNG dentro do bloco BIN, usada por duas texturas (uma imagem só).
fn glb_com_imagem_embutida() -> Vec<u8> {
    let json = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": []}],
        "buffers": [{"byteLength": PNG.len()}],
        "bufferViews": [{"buffer": 0, "byteOffset": 0, "byteLength": PNG.len()}],
        "images": [{"bufferView": 0, "mimeType": "image/png", "name": "carvalho"}],
        "textures": [{"source": 0}, {"source": 0}],
        "materials": [{"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}}]
    });
    montar_glb(&json, Some(PNG))
}

#[test]
fn glb_imagem_embutida_no_bufferview_vira_bytes_e_e_compartilhada() {
    let cena = ler_glb(&glb_com_imagem_embutida(), &Opcoes::default()).expect("glb");
    assert_eq!(cena.texturas.len(), 2);
    let a = cena.texturas[0].bytes.as_ref().expect("bytes da imagem");
    assert_eq!(&a[..], PNG);
    // Duas texturas da mesma imagem dividem um só `Arc`.
    let b = cena.texturas[1].bytes.as_ref().expect("bytes da segunda");
    assert!(Arc::ptr_eq(a, b));
    assert_eq!(cena.materiais[0].textura_cor_base, Some(0));
    assert!(cena.avisos.is_empty(), "{:?}", cena.avisos);
}

#[test]
fn gltf_imagem_data_uri_vira_bytes_sem_arquivo() {
    let doc = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": []}],
        "images": [{"uri": "data:image/jpeg;base64,/9j/4HRlc3Rl"}],
        "textures": [{"source": 0}],
    });
    let bytes = serde_json::to_vec(&doc).unwrap();
    let cena = ler_gltf(&bytes, &RecursosEmMemoria::novo(), &Opcoes::default()).expect("gltf");
    assert_eq!(cena.texturas[0].arquivo, None);
    assert_eq!(cena.texturas[0].bytes.as_deref(), Some(JPEG));
}

#[test]
fn gltf_imagem_externa_com_nome_codificado_e_lida_pelo_recursos() {
    let doc = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": []}],
        "images": [{"uri": "pasta%20tex/carvalho%20claro.png"}],
        "textures": [{"source": 0}],
    });
    let bytes = serde_json::to_vec(&doc).unwrap();
    let recursos = RecursosEmMemoria::novo().com("pasta tex/carvalho claro.png", PNG);
    let cena = ler_gltf(&bytes, &recursos, &Opcoes::default()).expect("gltf");
    // O nome fica como está no arquivo; a imagem vem do nome decodificado.
    assert_eq!(
        cena.texturas[0].arquivo.as_deref(),
        Some("pasta%20tex/carvalho%20claro.png")
    );
    assert_eq!(cena.texturas[0].bytes.as_deref(), Some(PNG));
    assert!(cena.avisos.is_empty(), "{:?}", cena.avisos);
}

#[test]
fn gltf_imagem_que_falta_fica_sem_bytes_com_aviso_e_nao_e_erro() {
    let doc = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": []}],
        "images": [{"uri": "nao-existe.png"}],
        "textures": [{"source": 0}],
    });
    let bytes = serde_json::to_vec(&doc).unwrap();
    let cena = ler_gltf(&bytes, &RecursosEmMemoria::novo(), &Opcoes::default()).expect("gltf");
    assert!(cena.texturas[0].bytes.is_none());
    assert_eq!(cena.avisos.len(), 1);
    assert!(cena.avisos[0].contains("nao-existe.png"));
}

#[test]
fn glb_bufferview_fora_do_buffer_e_hostil_sem_erro() {
    // O trecho aponta para fora do buffer: a imagem fica sem bytes e há um aviso; a leitura segue.
    let json = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": []}],
        "buffers": [{"byteLength": PNG.len()}],
        "bufferViews": [{"buffer": 0, "byteOffset": 1000, "byteLength": 50}],
        "images": [{"bufferView": 0, "mimeType": "image/png"}],
        "textures": [{"source": 0}],
    });
    let bytes = montar_glb(&json, Some(PNG));
    let cena = ler_glb(&bytes, &Opcoes::default()).expect("glb");
    assert!(cena.texturas[0].bytes.is_none());
    assert_eq!(cena.avisos.len(), 1);
}

#[test]
fn glb_imagem_externa_sem_recursos_nao_e_lida_com_aviso() {
    let json = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": []}],
        "images": [{"uri": "a.png"}],
        "textures": [{"source": 0}],
    });
    let bytes = montar_glb(&json, None);
    let cena = ler_glb(&bytes, &Opcoes::default()).expect("glb");
    assert!(cena.texturas[0].bytes.is_none());
    assert_eq!(cena.avisos.len(), 1);
}

#[test]
fn fbx_textura_externa_vira_bytes_e_uv_vem_com_v_invertido() {
    let vertices = [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [0.0, 100.0, 0.0]];
    let uvs = [[0.10, 0.20], [0.70, 0.30], [0.40, 0.90]];
    let mut arquivo = Arquivo::novo();
    arquivo.objetos.push(geometria(
        100,
        "T",
        &vertices,
        &[vec![0, 1, 2]],
        None,
        Some(&uvs),
    ));
    arquivo.objetos.push(modelo_identidade(200, "T"));
    arquivo
        .objetos
        .push(material(300, "Madeira", [0.5, 0.5, 0.5]));
    arquivo.objetos.push(textura(400, "Madeira", "madeira.png"));
    arquivo.conexoes.push(ligar(100, 200));
    arquivo.conexoes.push(ligar(300, 200));
    arquivo.conexoes.push(ligar(200, 0));
    arquivo
        .conexoes
        .push(ligar_textura(400, 300, "DiffuseColor"));
    let recursos = RecursosEmMemoria::novo().com("madeira.png", PNG);
    let cena = ler_fbx(&arquivo.bytes(), &recursos, &Opcoes::default()).expect("fbx");
    assert_eq!(cena.texturas.len(), 1);
    assert_eq!(cena.texturas[0].bytes.as_deref(), Some(PNG));
    // O canto do vértice 0 (uv 0,10; 0,20) sai com `v` invertido: (0,10; 0,80).
    let t = &cena.malhas[0].triangulos[0];
    let uv0 = t
        .uvs
        .expect("triângulo com UV")
        .iter()
        .any(|uv| (uv[0] - 0.10).abs() < 1e-9 && (uv[1] - 0.80).abs() < 1e-9);
    assert!(uv0, "o UV do vértice 0 devia ser (0,10; 0,80)");
}

#[test]
fn imagem_grande_demais_ou_que_nao_e_png_jpeg_sai_na_montagem_com_aviso() {
    let grande: Arc<[u8]> = {
        let mut v = PNG.to_vec();
        v.resize(MAX_BYTES_POR_IMAGEM + 1, 0);
        Arc::from(v)
    };
    let bruta = CenaBruta {
        formato: Formato::Obj,
        nos: Vec::new(),
        raizes: Vec::new(),
        malhas: Vec::new(),
        materiais: Vec::new(),
        texturas: vec![
            Textura {
                nome: None,
                arquivo: Some("grande.png".to_string()),
                bytes: Some(grande),
            },
            Textura {
                nome: None,
                arquivo: Some("texto.bmp".to_string()),
                bytes: Some(Arc::from(&b"BM\x00\x00"[..])),
            },
            Textura {
                nome: None,
                arquivo: Some("ok.png".to_string()),
                bytes: Some(Arc::from(PNG)),
            },
        ],
        mm_por_unidade: 1.0,
        unidade_informada: false,
        eixo_para_cima: Eixo::Y,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        gerador: None,
        extras: None,
    };
    let cena = montar(bruta, &Opcoes::default()).expect("montar");
    assert!(cena.texturas[0].bytes.is_none());
    assert!(cena.texturas[1].bytes.is_none());
    assert!(cena.texturas[2].bytes.is_some());
    assert_eq!(cena.avisos.len(), 2, "{:?}", cena.avisos);
    assert!(cena.avisos[0].contains("grande.png"));
    assert!(cena.avisos[1].contains("texto.bmp"));
}
