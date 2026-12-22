//! Miniatura de objeto na GPU (PR 2b): o desenhador reaproveitado entre objetos sai igual, byte a byte, ao
//! renderizador novo de cada objeto. Mesmo padrão de `realista_gpu.rs`: sem adaptador o teste avisa e passa;
//! com `AXIORDOS_EXIGIR_GPU=1` a falta dele é falha.

use vista3d::miniatura::{DesenhadorDeMiniatura, renderizar_miniatura};
use vista3d::wgpu as w;

fn dispositivo() -> Option<(w::Device, w::Queue)> {
    let instancia = w::Instance::new(w::InstanceDescriptor::new_without_display_handle_from_env());
    let adaptador = pollster::block_on(instancia.request_adapter(&w::RequestAdapterOptions {
        power_preference: w::PowerPreference::LowPower,
        ..Default::default()
    }))
    .ok();
    let Some(adaptador) = adaptador else {
        if std::env::var("AXIORDOS_EXIGIR_GPU").is_ok_and(|v| !v.is_empty() && v != "0") {
            panic!("sem adaptador wgpu e AXIORDOS_EXIGIR_GPU está ligado");
        }
        eprintln!("AVISO: sem adaptador wgpu; teste de miniatura na GPU ignorado");
        return None;
    };
    pollster::block_on(adaptador.request_device(&w::DeviceDescriptor {
        required_limits: w::Limits::downlevel_webgl2_defaults(),
        ..Default::default()
    }))
    .ok()
}

/// Um GLB com uma caixa de `c` x `l` x `e` mm (o mesmo tipo de arquivo que o acervo traz).
fn glb_caixa(c: f64, l: f64, e: f64) -> Vec<u8> {
    let posicoes = [
        [0.0, 0.0, 0.0],
        [c, 0.0, 0.0],
        [c, l, 0.0],
        [0.0, l, 0.0],
        [0.0, 0.0, e],
        [c, 0.0, e],
        [c, l, e],
        [0.0, l, e],
    ];
    let indices: [u16; 36] = [
        0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7, 3,
        1, 2, 6, 1, 6, 5,
    ];
    let mut bin = Vec::new();
    for p in posicoes {
        for v in p {
            bin.extend((v as f32).to_le_bytes());
        }
    }
    for i in indices {
        bin.extend(i.to_le_bytes());
    }
    let texto = format!(
        concat!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],"#,
            r#""meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],"#,
            r#""accessors":[{{"bufferView":0,"componentType":5126,"count":8,"type":"VEC3","#,
            r#""min":[0.0,0.0,0.0],"max":[{c},{l},{e}]}},"#,
            r#"{{"bufferView":1,"componentType":5123,"count":36,"type":"SCALAR"}}],"#,
            r#""bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":96}},"#,
            r#"{{"buffer":0,"byteOffset":96,"byteLength":72}}],"buffers":[{{"byteLength":168}}]}}"#
        ),
        c = c,
        l = l,
        e = e
    );
    let mut json = texto.into_bytes();
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    let mut blocos = Vec::new();
    blocos.extend((json.len() as u32).to_le_bytes());
    blocos.extend(0x4E4F_534Au32.to_le_bytes());
    blocos.extend(&json);
    blocos.extend((bin.len() as u32).to_le_bytes());
    blocos.extend(0x004E_4942u32.to_le_bytes());
    blocos.extend(&bin);
    let mut arquivo = Vec::new();
    arquivo.extend(b"glTF");
    arquivo.extend(2u32.to_le_bytes());
    arquivo.extend(((12 + blocos.len()) as u32).to_le_bytes());
    arquivo.extend(blocos);
    arquivo
}

fn cena(c: f64, l: f64, e: f64) -> importador::Cena {
    importador::gltf::ler_glb(&glb_caixa(c, l, e), &importador::Opcoes::default())
        .expect("o GLB de teste lê")
}

#[test]
fn desenhador_reaproveitado_sai_igual_ao_renderizador_novo() {
    let Some((device, queue)) = dispositivo() else {
        return;
    };
    let a = cena(1000.0, 500.0, 800.0);
    let b = cena(300.0, 300.0, 1200.0);
    let novo_a = renderizar_miniatura(&device, &queue, &a).expect("a caixa A desenha");
    let novo_b = renderizar_miniatura(&device, &queue, &b).expect("a caixa B desenha");
    assert_ne!(novo_a.dados, novo_b.dados, "os dois objetos são diferentes");

    // A, B e A de novo, com um só desenhador: cada um tem de sair como o renderizador novo, byte a byte.
    let mut desenhador = DesenhadorDeMiniatura::novo(&device, &queue);
    let primeiro_a = desenhador.renderizar(&a).expect("A");
    let depois_b = desenhador.renderizar(&b).expect("B");
    let segundo_a = desenhador.renderizar(&a).expect("A de novo");
    assert_eq!(primeiro_a.dados, novo_a.dados, "A, primeiro desenho");
    assert_eq!(depois_b.dados, novo_b.dados, "B depois de A");
    assert_eq!(segundo_a.dados, novo_a.dados, "A depois de B");
    assert_eq!((primeiro_a.largura, primeiro_a.altura), (256, 256));
}
