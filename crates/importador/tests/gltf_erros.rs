//! Erros da leitura de `.glb`: um teste por variante de `ErroGltf` (mais os casos
//! de borda de cada uma).

mod gltf_comum;
use gltf_comum::*;

use importador::cena::MedicaoIncompleta;
use importador::gltf::ProblemaHierarquia;
use serde_json::{Value, json};

fn erro(bytes: &[u8]) -> ErroGltf {
    ler_glb(bytes, &Opcoes::default()).expect_err("deveria dar erro")
}

fn erro_de(doc: &mut Doc) -> ErroGltf {
    let bytes = doc.glb();
    erro(&bytes)
}

/// Documento válido com uma caixa e um nó.
fn doc_valido() -> Doc {
    let mut doc = Doc::novo();
    let m = doc.malha_caixa(600.0, 500.0, 18.0);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    doc
}

fn glb_valido() -> Vec<u8> {
    doc_valido().glb()
}

fn indice_fora(o_que: &'static str, indice: usize, total: usize) -> ErroGltf {
    ErroGltf::IndiceForaDoIntervalo {
        o_que,
        indice,
        total,
    }
}

// ---------------------------------------------------------------------------
// Contêiner
// ---------------------------------------------------------------------------

#[test]
fn magic_errado() {
    let mut bytes = glb_valido();
    bytes[..4].copy_from_slice(b"glTX");
    assert!(matches!(erro(&bytes), ErroGltf::CabecalhoInvalido(_)));
}

#[test]
fn arquivo_menor_que_o_cabecalho() {
    assert!(matches!(erro(&[]), ErroGltf::CabecalhoInvalido(_)));
    assert!(matches!(erro(b"glTF\x02"), ErroGltf::CabecalhoInvalido(_)));
    assert!(matches!(
        erro(&glb_valido()[..11]),
        ErroGltf::CabecalhoInvalido(_)
    ));
}

#[test]
fn versao_1_e_outras() {
    for versao in [1u32, 3, 0, u32::MAX] {
        let mut bytes = glb_valido();
        bytes[4..8].copy_from_slice(&versao.to_le_bytes());
        assert_eq!(erro(&bytes), ErroGltf::VersaoNaoSuportada(versao));
    }
}

#[test]
fn comprimento_truncado() {
    let bytes = glb_valido();
    let truncado = &bytes[..bytes.len() - 10];
    assert!(matches!(erro(truncado), ErroGltf::TamanhoInconsistente(_)));
    // Só o cabeçalho de 12 bytes, que ainda declara o comprimento inteiro.
    assert!(matches!(
        erro(&bytes[..12]),
        ErroGltf::TamanhoInconsistente(_)
    ));
}

#[test]
fn comprimento_declarado_menor_que_os_bytes() {
    let mut bytes = glb_valido();
    bytes.extend([0u8; 4]);
    assert!(matches!(erro(&bytes), ErroGltf::TamanhoInconsistente(_)));
}

#[test]
fn bloco_que_passa_do_fim() {
    let mut bytes = glb_valido();
    let grande = (bytes.len() as u32) * 2;
    bytes[12..16].copy_from_slice(&grande.to_le_bytes());
    assert!(matches!(erro(&bytes), ErroGltf::TamanhoInconsistente(_)));
    // Comprimento de bloco enorme (perto de u32::MAX) não pode estourar a aritmética.
    bytes[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(erro(&bytes), ErroGltf::TamanhoInconsistente(_)));
}

#[test]
fn sobra_menor_que_um_cabecalho_de_bloco() {
    let mut bytes = glb_valido();
    bytes.extend([0u8; 3]);
    let total = bytes.len() as u32;
    bytes[8..12].copy_from_slice(&total.to_le_bytes());
    assert!(matches!(erro(&bytes), ErroGltf::TamanhoInconsistente(_)));
}

#[test]
fn primeiro_bloco_precisa_ser_json_e_ele_e_obrigatorio() {
    let mut bytes = glb_valido();
    // Troca o tipo do primeiro bloco para BIN.
    bytes[16..20].copy_from_slice(&0x004E_4942u32.to_le_bytes());
    assert!(matches!(erro(&bytes), ErroGltf::CabecalhoInvalido(_)));
    // Só o cabeçalho, sem nenhum bloco.
    let mut so_cabecalho = b"glTF".to_vec();
    so_cabecalho.extend(2u32.to_le_bytes());
    so_cabecalho.extend(12u32.to_le_bytes());
    assert!(matches!(
        erro(&so_cabecalho),
        ErroGltf::CabecalhoInvalido(_)
    ));
}

// ---------------------------------------------------------------------------
// JSON
// ---------------------------------------------------------------------------

#[test]
fn json_invalido() {
    let bytes = montar_glb_texto(b"{ isto nao e json", None);
    match erro(&bytes) {
        ErroGltf::JsonInvalido(msg) => assert!(!msg.is_empty()),
        outro => panic!("esperava JsonInvalido, veio {outro:?}"),
    }
    // JSON válido, mas de estrutura errada.
    let bytes = montar_glb_texto(br#"{"nodes": "texto"}"#, None);
    assert!(matches!(erro(&bytes), ErroGltf::JsonInvalido(_)));
    let bytes = montar_glb_texto(b"[1, 2]", None);
    assert!(matches!(erro(&bytes), ErroGltf::JsonInvalido(_)));
}

#[test]
fn json_com_numero_alem_de_f64_nao_chega_a_ser_infinito() {
    // O serde_json recusa 1e400: não dá para representar infinito pelo JSON. O
    // `ValorNaoFinito` só aparece por estouro nas contas (ver teste adiante).
    let texto = br#"{"asset":{"version":"2.0"},"nodes":[{"scale":[1e400,1,1]}]}"#;
    let bytes = montar_glb_texto(texto, None);
    assert!(matches!(erro(&bytes), ErroGltf::JsonInvalido(_)));
}

#[test]
fn json_aninhado_demais_nao_estoura_a_pilha() {
    let n = 100_000;
    let texto = format!(
        r#"{{"asset":{{"version":"2.0"}},"nodes":[{{"extras":{}{}}}]}}"#,
        "[".repeat(n),
        "]".repeat(n)
    );
    let bytes = montar_glb_texto(texto.as_bytes(), None);
    assert!(matches!(erro(&bytes), ErroGltf::JsonInvalido(_)));
}

#[test]
fn campos_com_tipo_errado_e_matriz_de_tamanho_errado() {
    let mut doc = doc_valido();
    doc.raiz["nodes"][0]["matrix"] = json!([1.0, 0.0, 0.0]);
    assert!(matches!(erro_de(&mut doc), ErroGltf::JsonInvalido(_)));
    let mut doc = doc_valido();
    doc.raiz["nodes"][0]["translation"] = json!([0.0, 0.0]);
    assert!(matches!(erro_de(&mut doc), ErroGltf::JsonInvalido(_)));
    // Índice negativo.
    let mut doc = doc_valido();
    doc.raiz["nodes"][0]["mesh"] = json!(-1);
    assert!(matches!(erro_de(&mut doc), ErroGltf::JsonInvalido(_)));
}

// ---------------------------------------------------------------------------
// Buffers
// ---------------------------------------------------------------------------

#[test]
fn sem_bloco_bin_mas_com_acessor() {
    let mut doc = doc_valido();
    doc.glb(); // preenche "buffers" no JSON
    let bytes = montar_glb(&doc.raiz, None);
    assert_eq!(erro(&bytes), ErroGltf::BufferSemDados { buffer: 0 });
}

#[test]
fn buffer_maior_que_o_bloco_bin() {
    let mut doc = doc_valido();
    doc.glb();
    let bin = doc.bin.clone();
    doc.raiz["buffers"][0]["byteLength"] = json!(bin.len() + 100);
    let bytes = montar_glb(&doc.raiz, Some(&bin));
    assert!(matches!(erro(&bytes), ErroGltf::TamanhoInconsistente(_)));
}

#[test]
fn buffer_com_uri_e_externo() {
    for uri in ["dados.bin", "data:application/octet-stream;base64,AAAA"] {
        let mut doc = doc_valido();
        doc.glb();
        doc.raiz["buffers"][0]["uri"] = json!(uri);
        let bytes = montar_glb(&doc.raiz, Some(&doc.bin));
        assert_eq!(
            erro(&bytes),
            ErroGltf::BufferExternoNaoSuportado { buffer: 0 }
        );
    }
    // Segundo buffer com uri, ainda que ninguém o use.
    let mut doc = doc_valido();
    doc.glb();
    doc.raiz["buffers"]
        .as_array_mut()
        .unwrap()
        .push(json!({"byteLength": 4, "uri": "outro.bin"}));
    let bytes = montar_glb(&doc.raiz, Some(&doc.bin));
    assert_eq!(
        erro(&bytes),
        ErroGltf::BufferExternoNaoSuportado { buffer: 1 }
    );
}

#[test]
fn buffer_diferente_de_zero_sem_uri_nao_tem_dados() {
    let mut doc = doc_valido();
    doc.glb();
    doc.raiz["bufferViews"][0]["buffer"] = json!(1);
    doc.raiz["buffers"]
        .as_array_mut()
        .unwrap()
        .push(json!({"byteLength": 4}));
    let bytes = montar_glb(&doc.raiz, Some(&doc.bin));
    assert_eq!(erro(&bytes), ErroGltf::BufferSemDados { buffer: 1 });
}

#[test]
fn extensao_obrigatoria() {
    // Draco tem mensagem própria; uma extensão obrigatória desconhecida continua recusada.
    // (EXT_meshopt_compression e KHR_mesh_quantization agora são suportadas: ver
    // gltf_meshopt.rs.)
    let mut doc = doc_valido();
    doc.raiz["extensionsRequired"] = json!(["KHR_draco_mesh_compression"]);
    assert_eq!(erro_de(&mut doc), ErroGltf::DracoNaoSuportado);
    let mut doc = doc_valido();
    doc.raiz["extensionsRequired"] = json!(["EXT_extensao_inexistente"]);
    assert_eq!(
        erro_de(&mut doc),
        ErroGltf::ExtensaoObrigatoriaNaoSuportada("EXT_extensao_inexistente".to_string())
    );
}

// ---------------------------------------------------------------------------
// Acessores
// ---------------------------------------------------------------------------

fn acessor_invalido(erro: ErroGltf) -> usize {
    match erro {
        ErroGltf::AcessorInvalido { acessor, .. } => acessor,
        outro => panic!("esperava AcessorInvalido, veio {outro:?}"),
    }
}

#[test]
fn acessor_passando_do_fim_do_buffer_view() {
    let mut doc = doc_valido();
    doc.raiz["accessors"][0]["count"] = json!(9); // a visão tem 8 vértices
    assert_eq!(acessor_invalido(erro_de(&mut doc)), 0);
    // Passando do fim do buffer inteiro.
    let mut doc = doc_valido();
    doc.raiz["bufferViews"][1]["byteLength"] = json!(1_000_000);
    assert_eq!(acessor_invalido(erro_de(&mut doc)), 1);
}

#[test]
fn byte_offset_gigante_nao_estoura_a_aritmetica() {
    for valor in [u64::MAX, u64::MAX - 3, 1 << 62] {
        let mut doc = doc_valido();
        doc.raiz["accessors"][0]["byteOffset"] = json!(valor);
        assert_eq!(acessor_invalido(erro_de(&mut doc)), 0);
        let mut doc = doc_valido();
        doc.raiz["bufferViews"][0]["byteOffset"] = json!(valor);
        assert_eq!(acessor_invalido(erro_de(&mut doc)), 0);
        let mut doc = doc_valido();
        doc.raiz["bufferViews"][0]["byteLength"] = json!(valor);
        assert_eq!(acessor_invalido(erro_de(&mut doc)), 0);
        let mut doc = doc_valido();
        doc.raiz["bufferViews"][0]["byteStride"] = json!(valor);
        assert_eq!(acessor_invalido(erro_de(&mut doc)), 0);
    }
}

#[test]
fn contagem_gigante_nao_aloca() {
    // 4 bilhões de vértices em um buffer de poucos bytes: erro antes de qualquer alocação.
    for contagem in [4_000_000_000u64, u64::MAX, 1 << 40] {
        let mut doc = doc_valido();
        doc.raiz["accessors"][0]["count"] = json!(contagem);
        assert_eq!(acessor_invalido(erro_de(&mut doc)), 0);
        let mut doc = doc_valido();
        doc.raiz["accessors"][1]["count"] = json!(contagem);
        assert_eq!(acessor_invalido(erro_de(&mut doc)), 1);
    }
}

#[test]
fn contagem_gigante_em_acessor_esparso_sem_buffer_view_bate_no_limite() {
    // Sem bufferView não há bytes que limitem a contagem: quem limita é o orçamento de
    // elementos sem bufferView, igual ao tamanho do arquivo.
    let mut doc = Doc::novo();
    doc.visao(&[0u8; 16], None);
    doc.raiz["accessors"].as_array_mut().unwrap().push(json!({
        "componentType": COMPONENTE_F32, "count": 4_000_000_000u64, "type": "VEC3",
        "sparse": {"count": 1,
            "indices": {"bufferView": 0, "componentType": COMPONENTE_U8},
            "values": {"bufferView": 0}}
    }));
    let prim = Doc::primitiva(0, None, None, 4, None);
    let m = doc.malha(vec![prim]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    match erro_de(&mut doc) {
        ErroGltf::LimiteExcedido { valor, maximo, .. } => {
            // Cobrado do orçamento de elementos sem bufferView (= tamanho do arquivo).
            assert_eq!(valor, 4_000_000_000);
            assert!(
                maximo < 2000,
                "o orçamento é o tamanho do arquivo: {maximo}"
            );
        }
        outro => panic!("esperava LimiteExcedido, veio {outro:?}"),
    }
    // Contagem do próprio esparso gigante: não cabe no buffer.
    let mut doc = Doc::novo();
    doc.visao(&[0u8; 16], None);
    doc.raiz["accessors"].as_array_mut().unwrap().push(json!({
        "componentType": COMPONENTE_F32, "count": 4_000_000_000u64, "type": "VEC3",
        "sparse": {"count": 4_000_000_000u64,
            "indices": {"bufferView": 0, "componentType": COMPONENTE_U8},
            "values": {"bufferView": 0}}
    }));
    let prim = Doc::primitiva(0, None, None, 4, None);
    let m = doc.malha(vec![prim]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    assert_eq!(acessor_invalido(erro_de(&mut doc)), 0);
}

#[test]
fn tipos_de_acessor_nao_suportados() {
    // POSITION precisa ser FLOAT VEC3.
    let mut doc = doc_valido();
    doc.raiz["accessors"][0]["type"] = json!("VEC2");
    assert_eq!(acessor_invalido(erro_de(&mut doc)), 0);
    let mut doc = doc_valido();
    doc.raiz["accessors"][0]["componentType"] = json!(COMPONENTE_U16);
    assert_eq!(acessor_invalido(erro_de(&mut doc)), 0);
    // Índices: escalar inteiro sem sinal.
    let mut doc = doc_valido();
    doc.raiz["accessors"][1]["componentType"] = json!(COMPONENTE_F32);
    assert_eq!(acessor_invalido(erro_de(&mut doc)), 1);
    let mut doc = doc_valido();
    doc.raiz["accessors"][1]["type"] = json!("VEC3");
    assert_eq!(acessor_invalido(erro_de(&mut doc)), 1);
    // Tipos que não existem.
    let mut doc = doc_valido();
    doc.raiz["accessors"][0]["type"] = json!("VEC9");
    assert_eq!(acessor_invalido(erro_de(&mut doc)), 0);
    let mut doc = doc_valido();
    doc.raiz["accessors"][0]["componentType"] = json!(5000);
    assert_eq!(acessor_invalido(erro_de(&mut doc)), 0);
}

#[test]
fn texcoord_invalido() {
    // Inteiro sem `normalized`; FLOAT VEC3; contagem diferente da de POSITION.
    let mut doc = Doc::novo();
    let material = doc.material_texturado(json!({"index": 0}));
    let pos = doc.acessor_posicoes(&[[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
    let visao = doc.visao(&[0u8; 12], None);
    let uv_u16 = doc.acessor_em(visao, COMPONENTE_U16, 3, "VEC2");
    let prim = Doc::primitiva(pos, Some(uv_u16), None, 4, Some(material));
    let m = doc.malha(vec![prim]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    assert_eq!(acessor_invalido(erro_de(&mut doc)), uv_u16);

    doc.raiz["accessors"][uv_u16]["normalized"] = json!(true);
    assert!(doc.ler().is_ok());
    doc.raiz["accessors"][uv_u16]["type"] = json!("VEC3");
    assert_eq!(acessor_invalido(erro_de(&mut doc)), uv_u16);
    doc.raiz["accessors"][uv_u16]["type"] = json!("VEC2");
    doc.raiz["accessors"][uv_u16]["count"] = json!(2);
    assert_eq!(acessor_invalido(erro_de(&mut doc)), uv_u16);
}

#[test]
fn stride_menor_que_o_elemento() {
    let mut doc = doc_valido();
    doc.raiz["bufferViews"][0]["byteStride"] = json!(8); // VEC3 de f32 ocupa 12
    assert_eq!(acessor_invalido(erro_de(&mut doc)), 0);
}

#[test]
fn acessor_esparso_invalido() {
    let monta = |indices: &[u8], contagem_esparso: usize, ctype_indices: u32| {
        let mut doc = Doc::novo();
        let base = doc.acessor_posicoes(&[[0.0; 3]; 4]);
        let vi = doc.visao(indices, None);
        let vv = doc.visao(&[0u8; 24], None);
        doc.raiz["accessors"][base]["sparse"] = json!({
            "count": contagem_esparso,
            "indices": {"bufferView": vi, "componentType": ctype_indices},
            "values": {"bufferView": vv}
        });
        let prim = Doc::primitiva(base, None, None, 4, None);
        let m = doc.malha(vec![prim]);
        let n = doc.no(json!({"mesh": m}));
        doc.raizes(&[n]);
        doc
    };
    // Válido: índices 1 e 3.
    assert!(monta(&[1, 3], 2, COMPONENTE_U8).ler().is_ok());
    // Não crescente; repetido; fora do intervalo do acessor (count = 4).
    assert_eq!(
        acessor_invalido(erro_de(&mut monta(&[3, 1], 2, COMPONENTE_U8))),
        0
    );
    assert_eq!(
        acessor_invalido(erro_de(&mut monta(&[1, 1], 2, COMPONENTE_U8))),
        0
    );
    assert_eq!(
        acessor_invalido(erro_de(&mut monta(&[1, 4], 2, COMPONENTE_U8))),
        0
    );
    // Tipo de índice não permitido (f32), valores que não cabem (3 x 12 bytes > 24).
    assert_eq!(
        acessor_invalido(erro_de(&mut monta(&[1, 3], 2, COMPONENTE_F32))),
        0
    );
    assert_eq!(
        acessor_invalido(erro_de(&mut monta(&[0, 1, 2], 3, COMPONENTE_U8))),
        0
    );
    // Mais elementos esparsos que o acessor.
    assert_eq!(
        acessor_invalido(erro_de(&mut monta(&[0, 1, 2, 3, 4], 5, COMPONENTE_U8))),
        0
    );
}

#[test]
fn indice_de_vertice_fora_do_intervalo() {
    let mut doc = Doc::novo();
    let pos = doc.acessor_posicoes(&[[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
    let ind = doc.acessor_indices_u16(&[0, 1, 3]);
    let prim = Doc::primitiva(pos, None, Some(ind), 4, None);
    let m = doc.malha(vec![prim]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    assert_eq!(erro_de(&mut doc), indice_fora("vértice", 3, 3));

    // u32 enorme.
    let mut doc = Doc::novo();
    let pos = doc.acessor_posicoes(&[[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
    let ind = doc.acessor_indices_u32(&[0, 1, u32::MAX]);
    let prim = Doc::primitiva(pos, None, Some(ind), 4, None);
    let m = doc.malha(vec![prim]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    assert_eq!(
        erro_de(&mut doc),
        indice_fora("vértice", u32::MAX as usize, 3)
    );
}

// ---------------------------------------------------------------------------
// Índices que apontam para o nada
// ---------------------------------------------------------------------------

#[test]
fn indice_de_malha_inexistente() {
    let mut doc = doc_valido();
    doc.raiz["nodes"][0]["mesh"] = json!(5);
    assert_eq!(erro_de(&mut doc), indice_fora("malha", 5, 1));
}

#[test]
fn indice_de_material_inexistente() {
    let mut doc = doc_valido();
    doc.raiz["meshes"][0]["primitives"][0]["material"] = json!(2);
    assert_eq!(erro_de(&mut doc), indice_fora("material", 2, 0));
}

#[test]
fn indice_de_acessor_inexistente() {
    let mut doc = doc_valido();
    doc.raiz["meshes"][0]["primitives"][0]["attributes"]["POSITION"] = json!(99);
    assert_eq!(erro_de(&mut doc), indice_fora("acessor", 99, 2));
    let mut doc = doc_valido();
    doc.raiz["meshes"][0]["primitives"][0]["indices"] = json!(7);
    assert_eq!(erro_de(&mut doc), indice_fora("acessor", 7, 2));
}

#[test]
fn indice_de_buffer_view_e_de_buffer_inexistentes() {
    let mut doc = doc_valido();
    doc.raiz["accessors"][0]["bufferView"] = json!(40);
    assert_eq!(erro_de(&mut doc), indice_fora("bufferView", 40, 2));
    let mut doc = doc_valido();
    doc.raiz["bufferViews"][0]["buffer"] = json!(3);
    assert_eq!(erro_de(&mut doc), indice_fora("buffer", 3, 1));
}

#[test]
fn indice_de_no_cena_e_textura_inexistentes() {
    let mut doc = doc_valido();
    doc.raiz["nodes"][0]["children"] = json!([8]);
    assert_eq!(erro_de(&mut doc), indice_fora("nó", 8, 1));
    let mut doc = doc_valido();
    doc.raizes(&[4]);
    assert_eq!(erro_de(&mut doc), indice_fora("nó", 4, 1));
    let mut doc = doc_valido();
    doc.raiz["scene"] = json!(3);
    assert_eq!(erro_de(&mut doc), indice_fora("cena", 3, 1));
    let mut doc = doc_valido();
    doc.material(json!({"pbrMetallicRoughness": {"baseColorTexture": {"index": 5}}}));
    assert_eq!(erro_de(&mut doc), indice_fora("textura", 5, 0));
}

#[test]
fn indice_inexistente_vale_tambem_fora_da_cena_padrao() {
    let mut doc = doc_valido();
    let _fora = doc.no(json!({"mesh": 77}));
    assert_eq!(erro_de(&mut doc), indice_fora("malha", 77, 1));
}

// ---------------------------------------------------------------------------
// Hierarquia
// ---------------------------------------------------------------------------

fn hierarquia(erro: ErroGltf) -> (usize, ProblemaHierarquia) {
    match erro {
        ErroGltf::HierarquiaInvalida { no, problema } => (no, problema),
        outro => panic!("esperava HierarquiaInvalida, veio {outro:?}"),
    }
}

#[test]
fn ciclo_de_nos() {
    let mut doc = Doc::novo();
    doc.no(json!({"children": [1]}));
    doc.no(json!({"children": [2]}));
    doc.no(json!({"children": [0]}));
    doc.raizes(&[0]);
    assert_eq!(hierarquia(erro_de(&mut doc)).1, ProblemaHierarquia::Ciclo);
}

#[test]
fn no_filho_de_si_mesmo() {
    let mut doc = Doc::novo();
    doc.no(json!({"children": [0]}));
    doc.raizes(&[0]);
    assert_eq!(
        hierarquia(erro_de(&mut doc)),
        (0, ProblemaHierarquia::Ciclo)
    );
}

#[test]
fn ciclo_sem_cenas_nao_passa_em_silencio() {
    // Sem cenas, as raízes seriam os nós sem pai; aqui todos têm pai.
    let mut doc = Doc::novo();
    doc.no(json!({"children": [1]}));
    doc.no(json!({"children": [0]}));
    let obj = doc.raiz.as_object_mut().unwrap();
    obj.remove("scene");
    obj.remove("scenes");
    assert_eq!(hierarquia(erro_de(&mut doc)).1, ProblemaHierarquia::Ciclo);
}

#[test]
fn no_com_dois_pais() {
    let mut doc = Doc::novo();
    doc.no(json!({"children": [2]}));
    doc.no(json!({"children": [2]}));
    doc.no(json!({}));
    doc.raizes(&[0, 1]);
    assert_eq!(
        hierarquia(erro_de(&mut doc)),
        (2, ProblemaHierarquia::DoisPais)
    );
}

#[test]
fn no_repetido_na_lista_de_filhos_ou_nas_raizes() {
    let mut doc = Doc::novo();
    doc.no(json!({"children": [1, 1]}));
    doc.no(json!({}));
    doc.raizes(&[0]);
    assert_eq!(
        hierarquia(erro_de(&mut doc)).1,
        ProblemaHierarquia::DoisPais
    );

    let mut doc = Doc::novo();
    doc.no(json!({}));
    doc.raizes(&[0, 0]);
    assert_eq!(
        hierarquia(erro_de(&mut doc)).1,
        ProblemaHierarquia::DoisPais
    );

    // Raiz da cena que também é filho de outro nó.
    let mut doc = Doc::novo();
    doc.no(json!({"children": [1]}));
    doc.no(json!({}));
    doc.raizes(&[0, 1]);
    assert_eq!(
        hierarquia(erro_de(&mut doc)).1,
        ProblemaHierarquia::DoisPais
    );
}

// ---------------------------------------------------------------------------
// Valores não finitos e dados inválidos
// ---------------------------------------------------------------------------

#[test]
fn escala_acumulada_que_estoura_vira_ocorrencia_matriz_nao_finita() {
    let mut doc = Doc::novo();
    let filho = doc.no(json!({"scale": [1e308, 1e308, 1e308]}));
    let pai = doc.no(json!({"scale": [1e308, 1e308, 1e308], "children": [filho]}));
    doc.raizes(&[pai]);
    let cena = ler_glb(&doc.glb(), &Opcoes::default()).unwrap();
    assert!(
        cena.ocorrencias
            .iter()
            .any(|o| { o.codigo == importador::CodigoDeOcorrencia::MatrizNaoFinita })
    );
    // Com `matrix` em vez de TRS.
    let mut doc = Doc::novo();
    let g = 1e308;
    let filho = doc.no(json!({"matrix": [g, 0.0, 0.0, 0.0, 0.0, g, 0.0, 0.0, 0.0, 0.0, g, 0.0, 0.0, 0.0, 0.0, 1.0]}));
    let pai = doc.no(json!({"matrix": [g, 0.0, 0.0, 0.0, 0.0, g, 0.0, 0.0, 0.0, 0.0, g, 0.0, 0.0, 0.0, 0.0, 1.0], "children": [filho]}));
    doc.raizes(&[pai]);
    let cena = ler_glb(&doc.glb(), &Opcoes::default()).unwrap();
    assert!(
        cena.ocorrencias
            .iter()
            .any(|o| { o.codigo == importador::CodigoDeOcorrencia::MatrizNaoFinita })
    );
}

#[test]
fn rotacao_nula_e_modo_de_primitiva_invalido() {
    let mut doc = doc_valido();
    doc.raiz["nodes"][0]["rotation"] = json!([0.0, 0.0, 0.0, 0.0]);
    assert!(matches!(erro_de(&mut doc), ErroGltf::DadoInvalido { .. }));
    let mut doc = doc_valido();
    doc.raiz["meshes"][0]["primitives"][0]["mode"] = json!(9);
    assert!(matches!(erro_de(&mut doc), ErroGltf::DadoInvalido { .. }));
}

// ---------------------------------------------------------------------------
// Limites
// ---------------------------------------------------------------------------

fn com_limites(bytes: &[u8], limites: Limites) -> Result<Cena, ErroGltf> {
    ler_glb(
        bytes,
        &Opcoes {
            limites,
            ..Opcoes::default()
        },
    )
}

fn limite(erro: ErroGltf) -> (u64, u64) {
    match erro {
        ErroGltf::LimiteExcedido { valor, maximo, .. } => (valor, maximo),
        outro => panic!("esperava LimiteExcedido, veio {outro:?}"),
    }
}

#[test]
fn limite_de_tamanho_do_arquivo() {
    let bytes = glb_valido();
    let tamanho = bytes.len();
    let ok = limites(|l| l.tamanho_max_bytes = tamanho);
    assert!(com_limites(&bytes, ok).is_ok());
    let apertado = limites(|l| l.tamanho_max_bytes = tamanho - 1);
    assert_eq!(
        limite(com_limites(&bytes, apertado).unwrap_err()),
        (tamanho as u64, tamanho as u64 - 1)
    );
}

#[test]
fn limite_de_nos() {
    let mut doc = Doc::novo();
    let a = doc.no(json!({}));
    let b = doc.no(json!({}));
    doc.raizes(&[a, b]);
    let bytes = doc.glb();
    let ok = limites(|l| l.max_nos = 2);
    assert!(com_limites(&bytes, ok).is_ok());
    let apertado = limites(|l| l.max_nos = 1);
    assert_eq!(limite(com_limites(&bytes, apertado).unwrap_err()), (2, 1));
}

#[test]
fn limite_de_triangulos_lidos() {
    let bytes = glb_valido(); // 12 triângulos
    let ok = limites(|l| l.max_triangulos_lidos = 12);
    assert!(com_limites(&bytes, ok).is_ok());
    let apertado = limites(|l| l.max_triangulos_lidos = 11);
    assert_eq!(limite(com_limites(&bytes, apertado).unwrap_err()), (12, 11));
}

#[test]
fn limite_de_triangulos_medidos_e_orcamento_nao_erro() {
    // Uma malha de 12 triângulos usada por 3 nós com a mesma matriz: a medição sai uma vez (as
    // cópias saem do cache e não gastam orçamento). Com 12 cabe tudo; com 11 nada é medido, mas
    // a leitura não dá erro: a cena traz a informação de que a medição ficou incompleta.
    let mut doc = Doc::novo();
    let m = doc.malha_caixa(600.0, 500.0, 18.0);
    let nos: Vec<usize> = (0..3).map(|_| doc.no(json!({"mesh": m}))).collect();
    doc.raizes(&nos);
    let bytes = doc.glb();
    let ok = com_limites(&bytes, limites(|l| l.max_triangulos_medidos = 12)).unwrap();
    assert_eq!(ok.medicao_incompleta, None);
    assert!(ok.nos.iter().all(|n| n.candidata.is_some()));
    let apertado = com_limites(&bytes, limites(|l| l.max_triangulos_medidos = 11)).unwrap();
    assert_eq!(
        apertado.medicao_incompleta,
        Some(MedicaoIncompleta {
            nos_sem_medir: 3,
            limite: 11,
        })
    );
    assert!(apertado.nos.iter().all(|n| n.candidata.is_none()));
}

#[test]
fn limite_de_elementos_esparsos_impede_verificacao_repetida() {
    // Duas primitivas apontam para o mesmo acessor esparso (4 elementos, 3 substituições);
    // cada abertura verifica 3 elementos esparsos.
    let mut doc = Doc::novo();
    let base = doc.acessor_posicoes(&[[0.0; 3]; 4]);
    let vi = doc.visao(&[0u8, 1, 2], None);
    let vv = doc.visao(&[0u8; 36], None);
    doc.raiz["accessors"][base]["sparse"] = json!({
        "count": 3,
        "indices": {"bufferView": vi, "componentType": COMPONENTE_U8},
        "values": {"bufferView": vv}
    });
    let prim = Doc::primitiva(base, None, None, 4, None);
    let m = doc.malha(vec![prim.clone(), prim]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    let bytes = doc.glb();
    let ok = limites(|l| l.max_triangulos_lidos = 6);
    assert!(com_limites(&bytes, ok).is_ok());
    let apertado = limites(|l| l.max_triangulos_lidos = 5);
    assert_eq!(limite(com_limites(&bytes, apertado).unwrap_err()), (6, 5));
}

#[test]
fn limite_so_conta_nos_da_cena_padrao_nas_medicoes() {
    let mut doc = Doc::novo();
    let m = doc.malha_caixa(600.0, 500.0, 18.0);
    let dentro = doc.no(json!({"mesh": m}));
    let _fora = doc.no(json!({"mesh": m}));
    doc.raizes(&[dentro]);
    let bytes = doc.glb();
    let ok = limites(|l| l.max_triangulos_medidos = 12);
    assert!(com_limites(&bytes, ok).is_ok());
}

// ---------------------------------------------------------------------------
// Mensagens
// ---------------------------------------------------------------------------

#[test]
fn mensagens_em_portugues_e_trait_error() {
    let casos: Vec<(ErroGltf, &str)> = vec![
        (ErroGltf::CabecalhoInvalido("motivo"), "inválido"),
        (ErroGltf::VersaoNaoSuportada(1), "Versão 1"),
        (ErroGltf::TamanhoInconsistente("x".into()), "incompleto"),
        (ErroGltf::JsonInvalido("EOF".into()), "EOF"),
        (indice_fora("malha", 5, 2), "malha de número 5"),
        (
            ErroGltf::AcessorInvalido {
                acessor: 3,
                motivo: "passa do fim".into(),
            },
            "acessor 3",
        ),
        (
            ErroGltf::ExtensaoObrigatoriaNaoSuportada("KHR_draco_mesh_compression".into()),
            "KHR_draco_mesh_compression",
        ),
        (ErroGltf::BufferExternoNaoSuportado { buffer: 0 }, "externo"),
        (ErroGltf::BufferSemDados { buffer: 1 }, "bloco binário"),
        (
            ErroGltf::HierarquiaInvalida {
                no: 4,
                problema: ProblemaHierarquia::Ciclo,
            },
            "ciclo",
        ),
        (
            ErroGltf::HierarquiaInvalida {
                no: 4,
                problema: ProblemaHierarquia::DoisPais,
            },
            "mais de um pai",
        ),
        (
            ErroGltf::ValorNaoFinito {
                onde: "nó 2".into(),
            },
            "nó 2",
        ),
        (
            ErroGltf::DadoInvalido {
                onde: "nó 1".into(),
                motivo: "rotação nula".into(),
            },
            "rotação nula",
        ),
        (
            ErroGltf::LimiteExcedido {
                limite: "número de nós",
                valor: 5,
                maximo: 4,
            },
            "máximo",
        ),
    ];
    for (e, trecho) in casos {
        let texto = e.to_string();
        assert!(texto.contains(trecho), "{texto:?} não contém {trecho:?}");
        let caixa: Box<dyn std::error::Error> = Box::new(e);
        assert!(!caixa.to_string().is_empty());
    }
}

#[test]
fn json_invalido_traz_a_mensagem_do_serde_json() {
    let bytes = montar_glb_texto(b"{\"a\": }", None);
    let esperado = serde_json::from_slice::<Value>(b"{\"a\": }")
        .unwrap_err()
        .to_string();
    match erro(&bytes) {
        ErroGltf::JsonInvalido(msg) => assert!(msg.contains(&esperado), "{msg}"),
        outro => panic!("{outro:?}"),
    }
}

// ---------------------------------------------------------------------------
// Revisão: limites padrão, orçamento de zeros, recursos não suportados etc.
// ---------------------------------------------------------------------------

#[test]
fn limites_padrao() {
    let l = Limites::default();
    assert_eq!(l.tamanho_max_bytes, 1 << 30);
    assert_eq!(l.max_nos, 100_000);
    assert_eq!(l.max_triangulos_lidos, 4_000_000);
    assert_eq!(l.max_triangulos_medidos, 20_000_000);
}

#[test]
fn arquivo_minusculo_com_contagem_gigante_falha_rapido_com_os_limites_padrao() {
    // POSITION sem bufferView (zeros) com 30 milhões de vértices, sem índices.
    let mut doc = Doc::novo();
    doc.raiz["accessors"].as_array_mut().unwrap().push(json!({
        "componentType": COMPONENTE_F32, "count": 30_000_000, "type": "VEC3"
    }));
    let prim = Doc::primitiva(0, None, None, 4, None);
    let m = doc.malha(vec![prim]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    let bytes = doc.glb();
    assert!(bytes.len() < 1000, "arquivo de {} bytes", bytes.len());
    let inicio = std::time::Instant::now();
    let e = ler_glb(&bytes, &Opcoes::default()).unwrap_err();
    assert!(inicio.elapsed().as_secs() < 2);
    match e {
        ErroGltf::LimiteExcedido { valor, maximo, .. } => {
            assert_eq!(valor, 30_000_000);
            assert_eq!(maximo, bytes.len() as u64);
        }
        outro => panic!("esperava LimiteExcedido, veio {outro:?}"),
    }
}

#[test]
fn orcamento_de_zeros_e_cumulativo_e_conta_as_reaberturas() {
    // O mesmo acessor sem bufferView (300 vértices) usado por 1 e por 2 primitivas.
    let monta = |primitivas: usize| {
        let mut doc = Doc::novo();
        doc.raiz["accessors"].as_array_mut().unwrap().push(json!({
            "componentType": COMPONENTE_F32, "count": 300, "type": "VEC3"
        }));
        let prims = (0..primitivas)
            .map(|_| Doc::primitiva(0, None, None, 4, None))
            .collect();
        let m = doc.malha(prims);
        let n = doc.no(json!({"mesh": m}));
        doc.raizes(&[n]);
        doc.glb()
    };
    let uma = monta(1);
    let duas = monta(2);
    // Cada abertura custa 300; o orçamento é o tamanho do arquivo.
    assert!(uma.len() >= 300 && uma.len() < 600, "{}", uma.len());
    assert!(duas.len() >= 300 && duas.len() < 600, "{}", duas.len());
    assert!(ler_glb(&uma, &Opcoes::default()).is_ok());
    assert_eq!(
        limite(ler_glb(&duas, &Opcoes::default()).unwrap_err()),
        (600, duas.len() as u64)
    );
}

#[test]
fn muitos_nos_vazios_alem_do_limite_padrao() {
    let mut doc = Doc::novo();
    for _ in 0..100_001 {
        doc.no(json!({}));
    }
    let bytes = doc.glb();
    assert_eq!(
        limite(ler_glb(&bytes, &Opcoes::default()).unwrap_err()),
        (100_001, 100_000)
    );
}

#[test]
fn matriz_com_ultima_linha_diferente_de_0_0_0_1() {
    let matriz = |m3: f64, m7: f64, m11: f64, m15: f64| {
        let mut doc = doc_valido();
        doc.raiz["nodes"][0]["matrix"] = json!([
            1.0, 0.0, 0.0, m3, 0.0, 1.0, 0.0, m7, 0.0, 0.0, 1.0, m11, 0.0, 0.0, 0.0, m15
        ]);
        doc
    };
    for (m3, m7, m11, m15) in [
        (0.5, 0.0, 0.0, 1.0),
        (0.0, -0.5, 0.0, 1.0),
        (0.0, 0.0, 1e-3, 1.0),
        (0.0, 0.0, 0.0, 2.0),
        (0.0, 0.0, 0.0, 0.0),
    ] {
        let e = erro_de(&mut matriz(m3, m7, m11, m15));
        assert!(matches!(e, ErroGltf::DadoInvalido { .. }), "{e:?}");
    }
    // Ruído abaixo de 1e-6 passa.
    assert!(matriz(1e-9, 0.0, 0.0, 1.0 + 1e-9).ler().is_ok());
}

#[test]
fn raiz_da_cena_que_e_filha_de_outro_no_fora_da_cena() {
    // O pai (escala 2) não está na cena; o filho está listado como raiz: o pai seria
    // ignorado em silêncio e a medida sairia com metade do tamanho.
    let mut doc = Doc::novo();
    let m = doc.malha_caixa(600.0, 500.0, 18.0);
    let filho = doc.no(json!({"mesh": m}));
    let _pai = doc.no(json!({"scale": [2.0, 2.0, 2.0], "children": [filho]}));
    doc.raizes(&[filho]);
    assert_eq!(
        hierarquia(erro_de(&mut doc)),
        (filho, ProblemaHierarquia::DoisPais)
    );
}

fn recurso(erro: ErroGltf) -> (String, String) {
    match erro {
        ErroGltf::RecursoNaoSuportado { onde, o_que } => (onde, o_que),
        outro => panic!("esperava RecursoNaoSuportado, veio {outro:?}"),
    }
}

#[test]
fn no_com_skin_e_recusado() {
    let mut doc = doc_valido();
    doc.raiz["nodes"][0]["skin"] = json!(0);
    let (onde, o_que) = recurso(erro_de(&mut doc));
    assert!(onde.contains("nó 0"), "{onde}");
    assert!(o_que.contains("skin"), "{o_que}");
}

#[test]
fn no_com_instanciamento_por_gpu_e_recusado() {
    let mut doc = doc_valido();
    doc.raiz["nodes"][0]["extensions"] = json!({"EXT_mesh_gpu_instancing": {"attributes": {}}});
    let (onde, o_que) = recurso(erro_de(&mut doc));
    assert!(onde.contains("nó 0"), "{onde}");
    assert!(o_que.contains("EXT_mesh_gpu_instancing"), "{o_que}");
}

/// Malha da `doc_valido` com um alvo de morfologia (morph target) na primitiva.
fn com_alvos() -> Doc {
    let mut doc = doc_valido();
    doc.raiz["meshes"][0]["primitives"][0]["targets"] = json!([{"POSITION": 0}]);
    doc
}

#[test]
fn alvos_de_morfologia_com_peso_padrao_diferente_de_zero_sao_recusados() {
    let mut doc = com_alvos();
    doc.raiz["meshes"][0]["weights"] = json!([0.0, 0.5]);
    let (_, o_que) = recurso(erro_de(&mut doc));
    assert!(o_que.contains("morfologia"), "{o_que}");

    let mut doc = com_alvos();
    doc.raiz["nodes"][0]["weights"] = json!([1.0]);
    let (onde, o_que) = recurso(erro_de(&mut doc));
    assert!(onde.contains("nó 0"), "{onde}");
    assert!(o_que.contains("morfologia"), "{o_que}");
}

#[test]
fn alvos_de_morfologia_com_pesos_zero_ou_sem_pesos_sao_aceitos() {
    // Sem `weights`.
    assert!(erro_ou_ok(&mut com_alvos()));
    // Com todos os pesos zero (na malha e no nó): a geometria não muda.
    let mut doc = com_alvos();
    doc.raiz["meshes"][0]["weights"] = json!([0.0, 0.0]);
    doc.raiz["nodes"][0]["weights"] = json!([0.0]);
    assert!(erro_ou_ok(&mut doc));
    // Peso diferente de zero, mas sem alvos: aceito também.
    let mut doc = doc_valido();
    doc.raiz["meshes"][0]["weights"] = json!([1.0]);
    assert!(erro_ou_ok(&mut doc));
}

fn erro_ou_ok(doc: &mut Doc) -> bool {
    doc.ler().is_ok()
}

#[test]
fn recursos_nao_suportados_fora_da_cena_padrao_nao_atrapalham() {
    let mut doc = doc_valido();
    doc.no(json!({"skin": 0}));
    assert!(doc.ler().is_ok());
}

#[test]
fn indices_normalizados_sao_recusados() {
    let mut doc = doc_valido();
    doc.raiz["accessors"][1]["normalized"] = json!(true);
    assert_eq!(acessor_invalido(erro_de(&mut doc)), 1);
}

#[test]
fn mensagem_de_recurso_nao_suportado_em_portugues() {
    let e = ErroGltf::RecursoNaoSuportado {
        onde: "nó 3".into(),
        o_que: "pele (skin)".into(),
    };
    let texto = e.to_string();
    assert!(texto.contains("nó 3") && texto.contains("pele (skin)") && texto.contains("suportado"));
}

#[test]
fn padrao_continua_4_milhoes_e_a_versao_limpa_so_muda_os_triangulos() {
    // O padrão (arquivo recebido de fora) não muda. A versão limpa do programa muda só o número de triângulos.
    let padrao = importador::cena::Limites::default();
    let limpa = importador::cena::Limites::da_versao_limpa();
    assert_eq!(padrao.max_triangulos_lidos, 4_000_000);
    assert_eq!(limpa.max_triangulos_lidos, 10_000_000);
    assert_eq!(
        limpa.max_triangulos_lidos,
        importador::cena::TRIANGULOS_DA_VERSAO_LIMPA
    );
    assert_eq!(limpa.tamanho_max_bytes, padrao.tamanho_max_bytes);
    assert_eq!(limpa.max_nos, padrao.max_nos);
    assert_eq!(limpa.max_triangulos_medidos, padrao.max_triangulos_medidos);
    assert_eq!(importador::cena::Opcoes::da_versao_limpa().limites, limpa);
    assert_eq!(importador::cena::Opcoes::default().limites, padrao);
}
