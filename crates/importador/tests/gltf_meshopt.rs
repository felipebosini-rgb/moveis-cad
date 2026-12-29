//! Testes de `EXT_meshopt_compression` e `KHR_mesh_quantization` no leitor glTF: os
//! arquivos de teste são montados aqui, por código, com os encoders do próprio `meshopt`.
//! Casos hostis e o fuzz determinístico estão em `gltf_meshopt_hostis.rs`.

mod gltf_comum;
mod gltf_meshopt_comum;
use gltf_comum::*;
use gltf_meshopt_comum::*;

use importador::gltf::{ler_glb, ler_glb_com_recursos};
use importador::recursos::RecursosEmMemoria;
use meshopt::{
    EncodeExpMode, encode_filter_exp, encode_filter_oct, encode_filter_quat, encode_index_buffer,
    encode_index_sequence,
};
use serde_json::json;

#[test]
fn chapa_comprimida_igual_a_sem_compressao() {
    let (pontos, indices) = caixa(600.0, 400.0, 18.0);
    let referencia = chapa_sem_compressao(600.0, 400.0, 18.0);

    let mut m = Modelo::novo();
    m.usar(&["EXT_meshopt_compression"]);
    let comp_pos = codificar_vertices(&pontos[..]);
    let visao_pos = m.visao_comprimida(
        &comp_pos,
        ext(12, 8, "ATTRIBUTES", None),
        &bytes_f32(&pontos),
    );
    let comp_ind = encode_index_buffer(&indices, 8).unwrap();
    let visao_ind = m.visao_comprimida(
        &comp_ind,
        ext(4, 36, "TRIANGLES", None),
        &bytes_u32_lista(&indices),
    );
    let pos = m.doc.acessor_em(visao_pos, COMPONENTE_F32, 8, "VEC3");
    let ind = m.doc.acessor_em(visao_ind, COMPONENTE_U32, 36, "SCALAR");
    let mesh = m
        .doc
        .malha(vec![Doc::primitiva(pos, None, Some(ind), 4, None)]);
    let no = m.doc.no(json!({"mesh": mesh}));
    m.doc.raizes(&[no]);

    let cena = m.ler_ok();
    assert_mesma_geometria(&cena, &referencia);
    assert_medidas(
        cena.nos[0].candidata.as_ref().unwrap(),
        [600.0, 400.0, 18.0],
        1e-3,
    );
}

/// Índices de triângulos com o `stride` dado (2 ou 4 bytes).
#[test]
fn indices_triangles_com_stride_2_e_4() {
    let (_, indices) = caixa(600.0, 400.0, 18.0);
    let referencia = chapa_sem_compressao(600.0, 400.0, 18.0);
    for stride in [2usize, 4] {
        let mut m = Modelo::novo();
        m.usar(&["EXT_meshopt_compression"]);
        let comp = encode_index_buffer(&indices, 8).unwrap();
        let descomprimido: Vec<u8> = if stride == 2 {
            indices
                .iter()
                .flat_map(|i| (*i as u16).to_le_bytes())
                .collect()
        } else {
            bytes_u32_lista(&indices)
        };
        let visao = m.visao_comprimida(&comp, ext(stride, 36, "TRIANGLES", None), &descomprimido);
        let ind = m.doc.acessor_em(
            visao,
            if stride == 2 {
                COMPONENTE_U16
            } else {
                COMPONENTE_U32
            },
            36,
            "SCALAR",
        );
        let (pontos, _) = caixa(600.0, 400.0, 18.0);
        let pos = m.doc.acessor_posicoes(&pontos);
        let mesh = m
            .doc
            .malha(vec![Doc::primitiva(pos, None, Some(ind), 4, None)]);
        let no = m.doc.no(json!({"mesh": mesh}));
        m.doc.raizes(&[no]);
        let cena = m.ler_ok();
        assert_mesma_geometria(&cena, &referencia);
    }
}

/// Modo INDICES (sequência de índices, que não é lista de triângulos).
#[test]
fn modo_indices_sequencia() {
    let (pontos, indices) = caixa(600.0, 400.0, 18.0);
    let referencia = chapa_sem_compressao(600.0, 400.0, 18.0);
    for stride in [2usize, 4] {
        let mut m = Modelo::novo();
        m.usar(&["EXT_meshopt_compression"]);
        let comp = encode_index_sequence(&indices, 8).unwrap();
        let descomprimido: Vec<u8> = if stride == 2 {
            indices
                .iter()
                .flat_map(|i| (*i as u16).to_le_bytes())
                .collect()
        } else {
            bytes_u32_lista(&indices)
        };
        let visao = m.visao_comprimida(&comp, ext(stride, 36, "INDICES", None), &descomprimido);
        let ind = m.doc.acessor_em(
            visao,
            if stride == 2 {
                COMPONENTE_U16
            } else {
                COMPONENTE_U32
            },
            36,
            "SCALAR",
        );
        let pos = m.doc.acessor_posicoes(&pontos);
        let mesh = m
            .doc
            .malha(vec![Doc::primitiva(pos, None, Some(ind), 4, None)]);
        let no = m.doc.no(json!({"mesh": mesh}));
        m.doc.raizes(&[no]);
        let cena = m.ler_ok();
        assert_mesma_geometria(&cena, &referencia);
    }
}

/// POSITION u16 sem normalização, com a escala do nó em metros (mm no arquivo).
#[test]
fn posicao_u16_quantizada_com_escala_no_no() {
    let corners: [[u16; 4]; 8] = [
        [0, 0, 0, 0],
        [600, 0, 0, 0],
        [600, 400, 0, 0],
        [0, 400, 0, 0],
        [0, 0, 18, 0],
        [600, 0, 18, 0],
        [600, 400, 18, 0],
        [0, 400, 18, 0],
    ];
    let (_, indices) = caixa(600.0, 400.0, 18.0);
    let mut m = Modelo::novo();
    m.usar(&["EXT_meshopt_compression", "KHR_mesh_quantization"]);
    let comp = codificar_vertices(&corners[..]);
    let visao = m.visao_comprimida(&comp, ext(8, 8, "ATTRIBUTES", None), &bytes_u16(&corners));
    let pos = m.doc.acessor_em(visao, COMPONENTE_U16, 8, "VEC3");
    let comp_ind = encode_index_buffer(&indices, 8).unwrap();
    let visao_ind = m.visao_comprimida(
        &comp_ind,
        ext(4, 36, "TRIANGLES", None),
        &bytes_u32_lista(&indices),
    );
    let ind = m.doc.acessor_em(visao_ind, COMPONENTE_U32, 36, "SCALAR");
    let mesh = m
        .doc
        .malha(vec![Doc::primitiva(pos, None, Some(ind), 4, None)]);
    let no = m
        .doc
        .no(json!({"mesh": mesh, "scale": [0.001, 0.001, 0.001]}));
    m.doc.raizes(&[no]);
    let cena = m.ler_ok();
    assert_medidas(
        cena.nos[0].candidata.as_ref().unwrap(),
        [600.0, 400.0, 18.0],
        1e-6,
    );
}

/// POSITION normalizada: u16 (`c/65535`) e i16 (`max(c/32767, -1)`), com a escala do nó.
#[test]
fn posicao_normalizada_u16_e_i16() {
    let (_, indices) = caixa(600.0, 400.0, 18.0);
    // u16 normalizado: cantos em 0 ou 65535, escala do nó = dimensões em metros.
    let u16_cantos: [[u16; 4]; 8] = [
        [0, 0, 0, 0],
        [65535, 0, 0, 0],
        [65535, 65535, 0, 0],
        [0, 65535, 0, 0],
        [0, 0, 65535, 0],
        [65535, 0, 65535, 0],
        [65535, 65535, 65535, 0],
        [0, 65535, 65535, 0],
    ];
    let mut m = Modelo::novo();
    m.usar(&["EXT_meshopt_compression", "KHR_mesh_quantization"]);
    let comp = codificar_vertices(&u16_cantos[..]);
    let visao = m.visao_comprimida(
        &comp,
        ext(8, 8, "ATTRIBUTES", None),
        &bytes_u16(&u16_cantos),
    );
    let pos = m.doc.acessor_em(visao, COMPONENTE_U16, 8, "VEC3");
    m.doc.raiz["accessors"][pos]["normalized"] = json!(true);
    let comp_ind = encode_index_buffer(&indices, 8).unwrap();
    let visao_ind = m.visao_comprimida(
        &comp_ind,
        ext(4, 36, "TRIANGLES", None),
        &bytes_u32_lista(&indices),
    );
    let ind = m.doc.acessor_em(visao_ind, COMPONENTE_U32, 36, "SCALAR");
    let mesh = m
        .doc
        .malha(vec![Doc::primitiva(pos, None, Some(ind), 4, None)]);
    let no = m.doc.no(json!({"mesh": mesh, "scale": [0.6, 0.4, 0.018]}));
    m.doc.raizes(&[no]);
    let cena = m.ler_ok();
    assert_medidas(
        cena.nos[0].candidata.as_ref().unwrap(),
        [600.0, 400.0, 18.0],
        1e-6,
    );

    // i16 normalizado: cantos em -32767 ou +32767 (valem -1 e 1); a escala e a translação
    // do nó levam para [0, 0.6] x [0, 0.4] x [0, 0.018].
    let i16_cantos: [[i16; 4]; 8] = [
        [-32767, -32767, -32767, 0],
        [32767, -32767, -32767, 0],
        [32767, 32767, -32767, 0],
        [-32767, 32767, -32767, 0],
        [-32767, -32767, 32767, 0],
        [32767, -32767, 32767, 0],
        [32767, 32767, 32767, 0],
        [-32767, 32767, 32767, 0],
    ];
    let mut m = Modelo::novo();
    m.usar(&["EXT_meshopt_compression", "KHR_mesh_quantization"]);
    let comp = codificar_vertices(&i16_cantos[..]);
    let visao = m.visao_comprimida(
        &comp,
        ext(8, 8, "ATTRIBUTES", None),
        &bytes_i16(&i16_cantos),
    );
    let pos = m.doc.acessor_em(visao, COMPONENTE_I16, 8, "VEC3");
    m.doc.raiz["accessors"][pos]["normalized"] = json!(true);
    let comp_ind = encode_index_buffer(&indices, 8).unwrap();
    let visao_ind = m.visao_comprimida(
        &comp_ind,
        ext(4, 36, "TRIANGLES", None),
        &bytes_u32_lista(&indices),
    );
    let ind = m.doc.acessor_em(visao_ind, COMPONENTE_U32, 36, "SCALAR");
    let mesh = m
        .doc
        .malha(vec![Doc::primitiva(pos, None, Some(ind), 4, None)]);
    let no = m.doc.no(json!({
        "mesh": mesh,
        "scale": [0.3, 0.2, 0.009],
        "translation": [0.3, 0.2, 0.009]
    }));
    m.doc.raizes(&[no]);
    let cena = m.ler_ok();
    assert_medidas(
        cena.nos[0].candidata.as_ref().unwrap(),
        [600.0, 400.0, 18.0],
        1e-6,
    );
}

/// NORMAL com filtro OCTAHEDRAL (i8 de 4 bytes) e TEXCOORD_0 i8 normalizado com o mesmo
/// filtro: a UV tem que sair igual à componente (x, y) do vetor de normal original.
#[test]
fn normal_com_filtro_octaedrico() {
    let (pontos, indices) = caixa(600.0, 400.0, 18.0);
    let normais: [[f32; 4]; 8] = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [-1.0, 0.0, 0.0, 0.0],
        [0.0, -1.0, 0.0, 0.0],
        [0.0, 0.0, -1.0, 0.0],
        [0.6, 0.8, 0.0, 0.0],
        [0.577_350_3, 0.577_350_3, 0.577_350_3, 0.0],
    ];
    let codificadas = encode_filter_oct::<i8>(&normais, 8);
    let mut m = Modelo::novo();
    m.usar(&["EXT_meshopt_compression", "KHR_mesh_quantization"]);
    let bytes_codificados = bytes_i8(&codificadas);
    let comp_normal = codificar_vertices(&codificadas[..]);
    // NORMAL: nenhum acessor lido o usa, então o leitor não o descomprime (o que não é lido
    // não é conferido, ver `bufferview_comprimido_que_nenhum_acessor_le_nao_derruba_a_leitura`).
    let descomp = bytes_i8(&codificadas);
    m.visao_comprimida(
        &comp_normal,
        ext(4, 8, "ATTRIBUTES", Some("OCTAHEDRAL")),
        &descomp,
    );
    // TEXCOORD_0: a mesma codificação; a UV é (x, y) do vetor descodificado.
    let visao_uv = m.visao_comprimida(
        &comp_normal,
        ext(4, 8, "ATTRIBUTES", Some("OCTAHEDRAL")),
        &bytes_codificados,
    );
    let uv = m.doc.acessor_em(visao_uv, COMPONENTE_I8, 8, "VEC2");
    m.doc.raiz["accessors"][uv]["normalized"] = json!(true);
    let comp_pos = codificar_vertices(&pontos[..]);
    let visao_pos = m.visao_comprimida(
        &comp_pos,
        ext(12, 8, "ATTRIBUTES", None),
        &bytes_f32(&pontos),
    );
    let pos = m.doc.acessor_em(visao_pos, COMPONENTE_F32, 8, "VEC3");
    let comp_ind = encode_index_buffer(&indices, 8).unwrap();
    let visao_ind = m.visao_comprimida(
        &comp_ind,
        ext(4, 36, "TRIANGLES", None),
        &bytes_u32_lista(&indices),
    );
    let ind = m.doc.acessor_em(visao_ind, COMPONENTE_U32, 36, "SCALAR");
    let material = m.doc.material_texturado(json!({"index": 0}));
    let mesh = m.doc.malha(vec![Doc::primitiva(
        pos,
        Some(uv),
        Some(ind),
        4,
        Some(material),
    )]);
    let no = m.doc.no(json!({"mesh": mesh}));
    m.doc.raizes(&[no]);

    let cena = m.ler_ok();
    // Referência: o decodificador do próprio crate sobre os mesmos quadros. O Apêndice B admite
    // diferença de uma unidade na última casa entre implementações, e a unidade do i8
    // normalizado é 1/127. Essa é a tolerância (antes era 0,03, que deixava passar o vértice
    // vizinho).
    let mut referencia = codificadas.clone();
    meshopt::decode_filter_oct(&mut referencia);
    let tolerancia = 1.0 / 127.0 + 1e-6;
    let mut conferidos = 0;
    for tri in &cena.malhas[0].triangulos {
        let uvs = tri.uvs.expect("o triângulo deveria ter UV");
        for (canto, uv) in uvs.iter().enumerate() {
            // O vértice do canto é o que tem essa posição (os 8 cantos da caixa são distintos).
            let i = pontos
                .iter()
                .position(|p| p.map(f64::from) == tri.posicoes[canto])
                .expect("o canto deveria ser um dos vértices da caixa");
            let esperado = [
                f64::from(referencia[i][0]) / 127.0,
                f64::from(referencia[i][1]) / 127.0,
            ];
            assert!(
                (uv[0] - esperado[0]).abs() <= tolerancia
                    && (uv[1] - esperado[1]).abs() <= tolerancia,
                "vértice {i}: UV {uv:?} e a referência {esperado:?} diferem além de 1/127"
            );
            conferidos += 1;
        }
    }
    assert_eq!(conferidos, 36);
}

/// TEXCOORD_0 u16 normalizado comprimido (ATTRIBUTES, sem filtro): a UV chega igual.
#[test]
fn texcoord_u16_normalizado_chega_igual() {
    let (pontos, indices) = caixa(600.0, 400.0, 18.0);
    let uvs: [[u16; 2]; 8] = [
        [0, 0],
        [65535, 0],
        [65535, 65535],
        [0, 65535],
        [0, 0],
        [65535, 0],
        [65535, 65535],
        [0, 65535],
    ];
    let mut m = Modelo::novo();
    m.usar(&["EXT_meshopt_compression"]);
    let comp_uv = codificar_vertices(&uvs[..]);
    let visao_uv = m.visao_comprimida(&comp_uv, ext(4, 8, "ATTRIBUTES", None), &bytes_u16(&uvs));
    let uv = m.doc.acessor_em(visao_uv, COMPONENTE_U16, 8, "VEC2");
    m.doc.raiz["accessors"][uv]["normalized"] = json!(true);
    let comp_pos = codificar_vertices(&pontos[..]);
    let visao_pos = m.visao_comprimida(
        &comp_pos,
        ext(12, 8, "ATTRIBUTES", None),
        &bytes_f32(&pontos),
    );
    let pos = m.doc.acessor_em(visao_pos, COMPONENTE_F32, 8, "VEC3");
    let comp_ind = encode_index_buffer(&indices, 8).unwrap();
    let visao_ind = m.visao_comprimida(
        &comp_ind,
        ext(4, 36, "TRIANGLES", None),
        &bytes_u32_lista(&indices),
    );
    let ind = m.doc.acessor_em(visao_ind, COMPONENTE_U32, 36, "SCALAR");
    let material = m.doc.material_texturado(json!({"index": 0}));
    let mesh = m.doc.malha(vec![Doc::primitiva(
        pos,
        Some(uv),
        Some(ind),
        4,
        Some(material),
    )]);
    let no = m.doc.no(json!({"mesh": mesh}));
    m.doc.raizes(&[no]);
    let cena = m.ler_ok();
    let esperado = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    for tri in &cena.malhas[0].triangulos {
        for uv in tri.uvs.expect("UV") {
            assert!(
                esperado
                    .iter()
                    .any(|e| (uv[0] - e[0]).abs() < 1e-9 && (uv[1] - e[1]).abs() < 1e-9),
                "UV {uv:?} fora dos cantos"
            );
        }
    }
}

/// Filtro QUATERNION (i16 de 8 bytes): a UV (x, y) sai do quaternion descodificado.
#[test]
fn filtro_quaternion() {
    let (pontos, indices) = caixa(600.0, 400.0, 18.0);
    let quats: [[f32; 4]; 8] = {
        let mut q = [[0.0f32; 4]; 8];
        for (i, v) in q.iter_mut().enumerate() {
            let t = i as f32 * 0.7;
            let (a, b, c, d) = (
                t.sin(),
                t.cos() * 0.5,
                (t * 1.3).sin() * 0.3,
                0.8 + 0.1 * (t * 0.5).cos(),
            );
            let n = (a * a + b * b + c * c + d * d).sqrt();
            *v = [a / n, b / n, c / n, d / n];
        }
        q
    };
    // A especificação do filtro supõe que o componente de maior magnitude é positivo (o
    // quaternion tem dupla cobertura): a referência é o quaternion com esse sinal.
    let quats: [[f32; 4]; 8] = quats.map(|q| {
        let maior = (0..4)
            .max_by(|&a, &b| q[a].abs().total_cmp(&q[b].abs()))
            .unwrap_or(0);
        if q[maior] < 0.0 { q.map(|x| -x) } else { q }
    });
    let codificadas = encode_filter_quat(&quats, 16);
    let mut m = Modelo::novo();
    m.usar(&["EXT_meshopt_compression", "KHR_mesh_quantization"]);
    let comp = codificar_vertices(&codificadas[..]);
    let visao = m.visao_comprimida(
        &comp,
        ext(8, 8, "ATTRIBUTES", Some("QUATERNION")),
        &bytes_i16(&codificadas),
    );
    let uv = m.doc.acessor_em(visao, COMPONENTE_I16, 8, "VEC2");
    m.doc.raiz["accessors"][uv]["normalized"] = json!(true);
    let comp_pos = codificar_vertices(&pontos[..]);
    let visao_pos = m.visao_comprimida(
        &comp_pos,
        ext(12, 8, "ATTRIBUTES", None),
        &bytes_f32(&pontos),
    );
    let pos = m.doc.acessor_em(visao_pos, COMPONENTE_F32, 8, "VEC3");
    let comp_ind = encode_index_buffer(&indices, 8).unwrap();
    let visao_ind = m.visao_comprimida(
        &comp_ind,
        ext(4, 36, "TRIANGLES", None),
        &bytes_u32_lista(&indices),
    );
    let ind = m.doc.acessor_em(visao_ind, COMPONENTE_U32, 36, "SCALAR");
    let material = m.doc.material_texturado(json!({"index": 0}));
    let mesh = m.doc.malha(vec![Doc::primitiva(
        pos,
        Some(uv),
        Some(ind),
        4,
        Some(material),
    )]);
    let no = m.doc.no(json!({"mesh": mesh}));
    m.doc.raizes(&[no]);
    let cena = m.ler_ok();
    let esperado: Vec<[f64; 2]> = quats
        .iter()
        .map(|q| [f64::from(q[0]), f64::from(q[1])])
        .collect();
    for tri in &cena.malhas[0].triangulos {
        for uv in tri.uvs.expect("UV") {
            assert!(
                esperado
                    .iter()
                    .any(|e| (uv[0] - e[0]).abs() < 1e-3 && (uv[1] - e[1]).abs() < 1e-3),
                "UV {uv:?} não bate com nenhum quaternion esperado"
            );
        }
    }
}

/// Filtro EXPONENTIAL sobre POSITION F32: a chapa sai com a mesma medida (com tolerância
/// de ponto flutuante).
#[test]
fn filtro_exponencial_posicao() {
    let (pontos, indices) = caixa(600.0, 400.0, 18.0);
    let codificadas = encode_filter_exp::<3>(&pontos, 24, EncodeExpMode::Separate);
    let mut m = Modelo::novo();
    m.usar(&["EXT_meshopt_compression"]);
    let comp = codificar_vertices(&codificadas[..]);
    let visao = m.visao_comprimida(
        &comp,
        ext(12, 8, "ATTRIBUTES", Some("EXPONENTIAL")),
        &bytes_u32(&codificadas),
    );
    let pos = m.doc.acessor_em(visao, COMPONENTE_F32, 8, "VEC3");
    let comp_ind = encode_index_buffer(&indices, 8).unwrap();
    let visao_ind = m.visao_comprimida(
        &comp_ind,
        ext(4, 36, "TRIANGLES", None),
        &bytes_u32_lista(&indices),
    );
    let ind = m.doc.acessor_em(visao_ind, COMPONENTE_U32, 36, "SCALAR");
    let mesh = m
        .doc
        .malha(vec![Doc::primitiva(pos, None, Some(ind), 4, None)]);
    let no = m.doc.no(json!({"mesh": mesh}));
    m.doc.raizes(&[no]);
    let cena = m.ler_ok();
    assert_medidas(
        cena.nos[0].candidata.as_ref().unwrap(),
        [600.0, 400.0, 18.0],
        1e-3,
    );
}

/// Com a extensão só em `extensionsUsed`, o reserva (o buffer do próprio bufferView) é lido
/// quando tem os dados; se o reserva é inválido de propósito, a descompressão é usada.
#[test]
fn reserva_com_dados_e_usado_sem_descomprimir() {
    let (pontos, indices) = caixa(600.0, 400.0, 18.0);
    let referencia = chapa_sem_compressao(600.0, 400.0, 18.0);
    // Dados comprimidos inválidos de propósito: se fossem usados, o leitor daria erro.
    let lixo = vec![0xFFu8; 96];
    let mut m = Modelo::novo();
    m.usar(&["EXT_meshopt_compression"]);
    m.com_reserva = true;
    let visao_pos = m.visao_comprimida(&lixo, ext(12, 8, "ATTRIBUTES", None), &bytes_f32(&pontos));
    let pos = m.doc.acessor_em(visao_pos, COMPONENTE_F32, 8, "VEC3");
    let comp_ind = encode_index_buffer(&indices, 8).unwrap();
    let visao_ind = m.visao_comprimida(
        &comp_ind,
        ext(4, 36, "TRIANGLES", None),
        &bytes_u32_lista(&indices),
    );
    let ind = m.doc.acessor_em(visao_ind, COMPONENTE_U32, 36, "SCALAR");
    let mesh = m
        .doc
        .malha(vec![Doc::primitiva(pos, None, Some(ind), 4, None)]);
    let no = m.doc.no(json!({"mesh": mesh}));
    m.doc.raizes(&[no]);
    let cena = m.ler_ok();
    assert_eq!(cena, referencia);

    // Com a extensão obrigatória, o reserva não vale: é preciso descomprimir, e o lixo dá erro.
    let mut m = Modelo::novo();
    m.usar(&["EXT_meshopt_compression"]);
    m.doc.raiz["extensionsRequired"] = json!(["EXT_meshopt_compression"]);
    m.com_reserva = true;
    let visao_pos = m.visao_comprimida(&lixo, ext(12, 8, "ATTRIBUTES", None), &bytes_f32(&pontos));
    let pos = m.doc.acessor_em(visao_pos, COMPONENTE_F32, 8, "VEC3");
    let mesh = m.doc.malha(vec![Doc::primitiva(pos, None, None, 4, None)]);
    let no = m.doc.no(json!({"mesh": mesh}));
    m.doc.raizes(&[no]);
    assert!(matches!(m.ler(), Err(ErroGltf::DadoInvalido { .. })));
}

/// Buffer de origem da extensão sem dados (placeholder): é preciso decodificar, e a chapa
/// sai igual. Também com a extensão obrigatória.
#[test]
fn placeholder_sem_dados_decodifica() {
    let (pontos, indices) = caixa(600.0, 400.0, 18.0);
    let referencia = chapa_sem_compressao(600.0, 400.0, 18.0);
    for obrigatoria in [false, true] {
        let mut m = Modelo::novo();
        m.usar(&["EXT_meshopt_compression"]);
        if obrigatoria {
            m.doc.raiz["extensionsRequired"] = json!(["EXT_meshopt_compression"]);
        }
        let comp_pos = codificar_vertices(&pontos[..]);
        let visao_pos = m.visao_comprimida(
            &comp_pos,
            ext(12, 8, "ATTRIBUTES", None),
            &bytes_f32(&pontos),
        );
        let pos = m.doc.acessor_em(visao_pos, COMPONENTE_F32, 8, "VEC3");
        let comp_ind = encode_index_buffer(&indices, 8).unwrap();
        let visao_ind = m.visao_comprimida(
            &comp_ind,
            ext(4, 36, "TRIANGLES", None),
            &bytes_u32_lista(&indices),
        );
        let ind = m.doc.acessor_em(visao_ind, COMPONENTE_U32, 36, "SCALAR");
        let mesh = m
            .doc
            .malha(vec![Doc::primitiva(pos, None, Some(ind), 4, None)]);
        let no = m.doc.no(json!({"mesh": mesh}));
        m.doc.raizes(&[no]);
        let cena = m.ler_ok();
        assert_mesma_geometria(&cena, &referencia);
    }
}

#[test]
fn draco_recusado_com_mensagem_propria() {
    let mut doc = Doc::novo();
    let m = doc.malha_caixa(600.0, 400.0, 18.0);
    let no = doc.no(json!({"mesh": m}));
    doc.raizes(&[no]);
    doc.raiz["extensionsRequired"] = json!(["KHR_draco_mesh_compression"]);
    let erro = doc.ler().expect_err("Draco deve ser recusado");
    assert_eq!(erro, ErroGltf::DracoNaoSuportado);
    let texto = erro.to_string();
    assert!(
        texto.contains(
            "comprimido com Draco, ainda não suportado; exporte sem Draco (ou com meshopt)"
        ),
        "mensagem: {texto}"
    );
}

/// Quantização sem `KHR_mesh_quantization` declarada continua recusada (o glTF base não
/// aceita POSITION inteiro).
#[test]
fn quantizacao_sem_a_extensao_continua_recusada() {
    let corners: [[u16; 4]; 8] = [
        [0, 0, 0, 0],
        [600, 0, 0, 0],
        [600, 400, 0, 0],
        [0, 400, 0, 0],
        [0, 0, 18, 0],
        [600, 0, 18, 0],
        [600, 400, 18, 0],
        [0, 400, 18, 0],
    ];
    let mut doc = Doc::novo();
    let visao = doc.visao(&bytes_u16(&corners), Some(8));
    let pos = doc.acessor_em(visao, COMPONENTE_U16, 8, "VEC3");
    let mesh = doc.malha(vec![Doc::primitiva(pos, None, None, 4, None)]);
    let no = doc.no(json!({"mesh": mesh}));
    doc.raizes(&[no]);
    let erro = doc
        .ler()
        .expect_err("POSITION inteiro sem a extensão deve ser recusado");
    assert!(matches!(erro, ErroGltf::AcessorInvalido { acessor, .. } if acessor == pos));
}

/// O nome antigo `MESHOPT_compression` dá erro claro (não é suportado).
#[test]
fn nome_antigo_meshopt_recusado_com_erro_claro() {
    let mut m = Modelo::novo();
    m.usar(&["MESHOPT_compression"]);
    let visao = m.visao_comprimida(&[0u8; 16], ext(4, 4, "INDICES", None), &[0u8; 16]);
    m.doc.raiz["bufferViews"][visao]["extensions"] = json!({"MESHOPT_compression": {}});
    let erro = m.ler().expect_err("MESHOPT_compression deve ser recusado");
    assert!(matches!(erro, ErroGltf::RecursoNaoSuportado { .. }));
    assert!(erro.to_string().contains("MESHOPT_compression"));
}

/// Quantização do TEXCOORD com inteiros i8 normalizados (regra `max(c/127, -1)`), sem
/// compressão: a UV sai do acessor direto, e a regra do glTF vale.
#[test]
fn texcoord_i8_normalizado_sem_compressao() {
    let (pontos, indices) = caixa(600.0, 400.0, 18.0);
    let uvs: [[i8; 2]; 8] = [
        [-127, -127],
        [127, -127],
        [127, 127],
        [-127, 127],
        [-128, 0],
        [0, 64],
        [64, 0],
        [0, 0],
    ];
    let mut doc = Doc::novo();
    doc.raiz["extensionsUsed"] = json!(["KHR_mesh_quantization"]);
    let pos = doc.acessor_posicoes(&pontos);
    let ind = doc.acessor_indices_u32(&indices);
    let visao_uv = doc.visao(&bytes_i8(&uvs), None);
    let uv = doc.acessor_em(visao_uv, COMPONENTE_I8, 8, "VEC2");
    doc.raiz["accessors"][uv]["normalized"] = json!(true);
    let material = doc.material_texturado(json!({"index": 0}));
    let mesh = doc.malha(vec![Doc::primitiva(
        pos,
        Some(uv),
        Some(ind),
        4,
        Some(material),
    )]);
    let no = doc.no(json!({"mesh": mesh}));
    doc.raizes(&[no]);
    let cena = doc.ler_ok();
    let esperado = [
        [-1.0, -1.0],
        [1.0, -1.0],
        [1.0, 1.0],
        [-1.0, 1.0],
        [-1.0, 0.0],
        [0.0, 64.0 / 127.0],
        [64.0 / 127.0, 0.0],
        [0.0, 0.0],
    ];
    for tri in &cena.malhas[0].triangulos {
        for uv in tri.uvs.expect("UV") {
            assert!(
                esperado
                    .iter()
                    .any(|e| (uv[0] - e[0]).abs() < 1e-9 && (uv[1] - e[1]).abs() < 1e-9),
                "UV {uv:?} não bate com a regra de normalização"
            );
        }
    }
}

/// Chapa comprimida (POSITION em ATTRIBUTES, índices em TRIANGLES) para os testes de
/// bufferView, montada no modelo `m`.
fn chapa_comprimida_basica(m: &mut Modelo) {
    let (pontos, indices) = caixa(600.0, 400.0, 18.0);
    m.usar(&["EXT_meshopt_compression"]);
    let comp_pos = codificar_vertices(&pontos[..]);
    let visao_pos = m.visao_comprimida(
        &comp_pos,
        ext(12, 8, "ATTRIBUTES", None),
        &bytes_f32(&pontos),
    );
    let pos = m.doc.acessor_em(visao_pos, COMPONENTE_F32, 8, "VEC3");
    let comp_ind = encode_index_buffer(&indices, 8).unwrap();
    let visao_ind = m.visao_comprimida(
        &comp_ind,
        ext(4, 36, "TRIANGLES", None),
        &bytes_u32_lista(&indices),
    );
    let ind = m.doc.acessor_em(visao_ind, COMPONENTE_U32, 36, "SCALAR");
    let malha = m
        .doc
        .malha(vec![Doc::primitiva(pos, None, Some(ind), 4, None)]);
    let no = m.doc.no(json!({"mesh": malha}));
    m.doc.raizes(&[no]);
}

/// Um bufferView comprimido que nenhum acessor lido usa não é descomprimido: um dado inválido
/// nele (cabeçalho errado) não derruba a leitura da chapa.
#[test]
fn bufferview_comprimido_que_nenhum_acessor_le_nao_derruba_a_leitura() {
    let mut m = Modelo::novo();
    chapa_comprimida_basica(&mut m);
    m.visao_comprimida(&[0x00; 40], ext(4, 8, "ATTRIBUTES", None), &[0u8; 32]);
    let cena = m.ler_ok();
    assert_medidas(
        cena.nos[0].candidata.as_ref().unwrap(),
        [600.0, 400.0, 18.0],
        1e-3,
    );
}

/// Um buffer `fallback: true` (reserva para quem não conhece a extensão) não é lido: o
/// bufferView é descomprimido do buffer da extensão, mesmo sem o arquivo do reserva.
#[test]
fn reserva_fallback_sem_arquivo_nao_falha() {
    let mut m = Modelo::novo();
    chapa_comprimida_basica(&mut m);
    m.visao_comprimida(&[0xa0; 40], ext(4, 8, "ATTRIBUTES", None), &[0u8; 32]);
    m.com_reserva = true;
    m.reserva_fallback = true;
    let bytes = m.glb();
    // Recursos vazios: sem o `fallback`, o reserva "reserva.bin" faltaria e daria erro.
    let cena = ler_glb_com_recursos(&bytes, &RecursosEmMemoria::novo(), &Opcoes::default())
        .expect("o fallback não deve ser lido");
    assert_medidas(
        cena.nos[0].candidata.as_ref().unwrap(),
        [600.0, 400.0, 18.0],
        1e-3,
    );
}

/// M1 da segunda revisão: sem recursos (`ler_glb`), um buffer de reserva `fallback: true` que
/// tem `uri` (o `.glb` do gltfpack com `-cf`) não pode recusar o arquivo. O leitor nunca lê esse
/// buffer, então ele não é "externo não suportado".
#[test]
fn reserva_fallback_com_uri_no_glb_sem_recursos_nao_falha() {
    let mut m = Modelo::novo();
    chapa_comprimida_basica(&mut m);
    m.com_reserva = true;
    m.reserva_fallback = true;
    let bytes = m.glb();
    let cena = ler_glb(&bytes, &Opcoes::default())
        .expect("o buffer fallback não é lido, então não é externo não suportado");
    assert_medidas(
        cena.nos[0].candidata.as_ref().unwrap(),
        [600.0, 400.0, 18.0],
        1e-3,
    );
}

/// Chapa com POSITION comprimido (`comprimido`) e o reserva com `descomprimido`. Os
/// `requeridas` vão para `extensionsRequired`. Os índices são comprimidos e corretos.
fn chapa_com_reserva(comprimido: &[u8], descomprimido: &[u8], requeridas: &[&str]) -> Modelo {
    let (_, indices) = caixa(600.0, 400.0, 18.0);
    let mut m = Modelo::novo();
    m.usar(&["EXT_meshopt_compression", "KHR_mesh_quantization"]);
    m.doc.raiz["extensionsRequired"] = json!(requeridas);
    let visao_pos = m.visao_comprimida(comprimido, ext(12, 8, "ATTRIBUTES", None), descomprimido);
    let pos = m.doc.acessor_em(visao_pos, COMPONENTE_F32, 8, "VEC3");
    let comp_ind = encode_index_buffer(&indices, 8).unwrap();
    let visao_ind = m.visao_comprimida(
        &comp_ind,
        ext(4, 36, "TRIANGLES", None),
        &bytes_u32_lista(&indices),
    );
    let ind = m.doc.acessor_em(visao_ind, COMPONENTE_U32, 36, "SCALAR");
    let malha = m
        .doc
        .malha(vec![Doc::primitiva(pos, None, Some(ind), 4, None)]);
    let no = m.doc.no(json!({"mesh": malha}));
    m.doc.raizes(&[no]);
    m.com_reserva = true;
    m
}

/// M3 da segunda revisão: quem decide entre o reserva (bufferView core) e o comprimido é o
/// `extensionsRequired`. Sem `EXT_meshopt_compression` nele, o reserva com dados é lido (o
/// comprimido aqui é lixo, e nem é decodificado). Com a extensão obrigatória, o comprimido vale
/// e o reserva (errado de propósito) é ignorado.
#[test]
fn extensao_so_opcional_usa_o_reserva_e_obrigatoria_usa_o_comprimido() {
    let (pontos, _) = caixa(600.0, 400.0, 18.0);
    let referencia = chapa_sem_compressao(600.0, 400.0, 18.0);

    let mut so_quantizacao =
        chapa_com_reserva(&[0x00; 40], &bytes_f32(&pontos), &["KHR_mesh_quantization"]);
    let cena = so_quantizacao.ler_ok();
    assert_mesma_geometria(&cena, &referencia);

    let mut obrigatoria = chapa_com_reserva(
        &codificar_vertices(&pontos[..]),
        &[0u8; 96],
        &["EXT_meshopt_compression", "KHR_mesh_quantization"],
    );
    let cena = obrigatoria.ler_ok();
    assert_mesma_geometria(&cena, &referencia);
}

/// Índices u16 num bufferView de ATTRIBUTES com byteStride 4 e SEM byteStride no bufferView
/// core: a especificação diz que os elementos ficam juntos (o stride 4 só serve para decodificar).
#[test]
fn indices_u16_em_atributos_sem_bytestride_no_core_ficam_juntos() {
    let (pontos, indices) = caixa(600.0, 400.0, 18.0);
    let indices16: Vec<u16> = indices.iter().map(|&v| v as u16).collect();
    let bytes: Vec<u8> = indices16.iter().flat_map(|v| v.to_le_bytes()).collect();
    let quadros: Vec<[u8; 4]> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| [c[0], c[1], c[2], c[3]])
        .collect();
    let mut m = Modelo::novo();
    m.usar(&["EXT_meshopt_compression"]);
    let comp_ind = codificar_vertices(&quadros[..]);
    let visao_ind = m.visao_comprimida(&comp_ind, ext(4, 18, "ATTRIBUTES", None), &bytes);
    m.doc.raiz["bufferViews"][visao_ind]
        .as_object_mut()
        .expect("bufferView")
        .remove("byteStride");
    let ind = m.doc.acessor_em(visao_ind, COMPONENTE_U16, 36, "SCALAR");
    let comp_pos = codificar_vertices(&pontos[..]);
    let visao_pos = m.visao_comprimida(
        &comp_pos,
        ext(12, 8, "ATTRIBUTES", None),
        &bytes_f32(&pontos),
    );
    let pos = m.doc.acessor_em(visao_pos, COMPONENTE_F32, 8, "VEC3");
    let malha = m
        .doc
        .malha(vec![Doc::primitiva(pos, None, Some(ind), 4, None)]);
    let no = m.doc.no(json!({"mesh": malha}));
    m.doc.raizes(&[no]);
    let cena = m.ler_ok();
    assert_medidas(
        cena.nos[0].candidata.as_ref().unwrap(),
        [600.0, 400.0, 18.0],
        1e-3,
    );
}

/// UV u16 quantizada (sem normalized) com `KHR_texture_transform` de escala não uniforme
/// positiva, como o gltfpack grava: a direção de U não muda, então o veio vale. Com rotação
/// (que muda a direção), o veio não vale: é o controle.
#[test]
fn uv_quantizada_com_escala_nao_uniforme_mantem_o_veio() {
    let (pontos, indices) = caixa(600.0, 400.0, 18.0);
    let uvs: Vec<[u16; 2]> = pontos
        .iter()
        .map(|p| {
            [
                (p[0] / 600.0 * 4095.0) as u16,
                (p[1] / 400.0 * 4095.0) as u16,
            ]
        })
        .collect();
    for (transformacao, esperado) in [
        (json!({"scale": [2.0 / 4095.0, 1.0 / 4095.0]}), true),
        (json!({"rotation": 0.5}), false),
    ] {
        let mut m = Modelo::novo();
        m.usar(&["EXT_meshopt_compression", "KHR_mesh_quantization"]);
        let comp_uv = codificar_vertices(&uvs[..]);
        let visao_uv =
            m.visao_comprimida(&comp_uv, ext(4, 8, "ATTRIBUTES", None), &bytes_u16(&uvs));
        let uv = m.doc.acessor_em(visao_uv, COMPONENTE_U16, 8, "VEC2");
        let comp_pos = codificar_vertices(&pontos[..]);
        let visao_pos = m.visao_comprimida(
            &comp_pos,
            ext(12, 8, "ATTRIBUTES", None),
            &bytes_f32(&pontos),
        );
        let pos = m.doc.acessor_em(visao_pos, COMPONENTE_F32, 8, "VEC3");
        let comp_ind = encode_index_buffer(&indices, 8).unwrap();
        let visao_ind = m.visao_comprimida(
            &comp_ind,
            ext(4, 36, "TRIANGLES", None),
            &bytes_u32_lista(&indices),
        );
        let ind = m.doc.acessor_em(visao_ind, COMPONENTE_U32, 36, "SCALAR");
        let material = m.doc.material_texturado(json!({
            "index": 0,
            "extensions": {"KHR_texture_transform": transformacao}
        }));
        let malha = m.doc.malha(vec![Doc::primitiva(
            pos,
            Some(uv),
            Some(ind),
            4,
            Some(material),
        )]);
        let no = m.doc.no(json!({"mesh": malha}));
        m.doc.raizes(&[no]);
        let cena = m.ler_ok();
        let veio = cena.nos[0].candidata.as_ref().unwrap().veio.is_some();
        assert_eq!(veio, esperado, "transformação {transformacao}");
    }
}
