//! Leitura de arquivos `.glb` pequenos montados no próprio teste.

mod gltf_comum;
use gltf_comum::*;

use importador::candidatas::Triangulo;
use serde_json::json;

fn triangulos(cena: &Cena, malha: usize) -> &[Triangulo] {
    &cena.malhas[malha].triangulos
}

/// Documento com uma caixa 600 x 500 x 18 mm e um nó (JSON dado) usando a malha.
fn doc_com_um_no(no: serde_json::Value) -> Doc {
    let mut doc = Doc::novo();
    let m = doc.malha_caixa(600.0, 500.0, 18.0);
    let mut no = no;
    no["mesh"] = json!(m);
    let n = doc.no(no);
    doc.raizes(&[n]);
    doc
}

fn iguais(a: &[f64; 16], b: &[f64; 16]) -> bool {
    a.iter().zip(b).all(|(x, y)| perto(*x, *y, 1e-12))
}

const P0: [f32; 3] = [0.0, 0.0, 0.0];
const P1: [f32; 3] = [1.0, 0.0, 0.0];
const P2: [f32; 3] = [0.0, 1.0, 0.0];
const P3: [f32; 3] = [1.0, 1.0, 0.0];

fn d(p: [f32; 3]) -> [f64; 3] {
    p.map(f64::from)
}

// ---------------------------------------------------------------------------
// Transformações
// ---------------------------------------------------------------------------

#[test]
fn trs_e_matrix_dao_o_mesmo_resultado() {
    let s = 0.5f64.sqrt();
    // T = (1, 2, 3) m, R = 90 graus em Z, S = (2, 3, 1): T·R·S.
    let mut com_trs = doc_com_um_no(json!({
        "translation": [1.0, 2.0, 3.0],
        "rotation": [0.0, 0.0, s, s],
        "scale": [2.0, 3.0, 1.0]
    }));
    let mut com_matrix = doc_com_um_no(json!({
        "matrix": [0.0, 2.0, 0.0, 0.0,  -3.0, 0.0, 0.0, 0.0,  0.0, 0.0, 1.0, 0.0,  1.0, 2.0, 3.0, 1.0]
    }));
    let a = com_trs.ler_ok();
    let b = com_matrix.ler_ok();
    assert!(
        iguais(&a.nos[0].matriz_global, &b.nos[0].matriz_global),
        "{:?} x {:?}",
        a.nos[0].matriz_global,
        b.nos[0].matriz_global
    );
    assert!(iguais(&a.nos[0].matriz_local, &a.nos[0].matriz_global));
    let ca = a.nos[0].candidata.unwrap();
    let cb = b.nos[0].candidata.unwrap();
    // 600 x 500 x 18 com escala (2, 3, 1): 1200 x 1500 x 18.
    assert_medidas(&ca, [1500.0, 1200.0, 18.0], 1e-4);
    assert_medidas(&cb, [1500.0, 1200.0, 18.0], 1e-4);
    for i in 0..3 {
        assert_perto(ca.centro[i], cb.centro[i], 1e-6, "centro");
    }
    // Centro local (0,3; 0,25; 0,009) · S = (0,6; 0,75; 0,009); gira 90 graus em Z:
    // (-0,75; 0,6; 0,009); soma T: (0,25; 2,6; 3,009) m.
    assert_perto(ca.centro[0], 250.0, 1e-4, "centro x");
    assert_perto(ca.centro[1], 2600.0, 1e-4, "centro y");
    assert_perto(ca.centro[2], 3009.0, 1e-4, "centro z");
}

#[test]
fn rotacao_nao_unitaria_e_normalizada() {
    let mut doc = doc_com_um_no(json!({"rotation": [0.0, 0.0, 2.0, 2.0]}));
    let cena = doc.ler_ok();
    let m = cena.nos[0].matriz_local;
    // 90 graus em Z: coluna 0 = (0, 1, 0).
    assert_perto(m[0], 0.0, 1e-12, "m[0]");
    assert_perto(m[1], 1.0, 1e-12, "m[1]");
}

#[test]
fn no_sem_transformacao_tem_matriz_identidade() {
    let mut doc = doc_com_um_no(json!({}));
    let cena = doc.ler_ok();
    #[rustfmt::skip]
    let identidade = [
        1.0, 0.0, 0.0, 0.0,
        0.0, 1.0, 0.0, 0.0,
        0.0, 0.0, 1.0, 0.0,
        0.0, 0.0, 0.0, 1.0,
    ];
    assert_eq!(cena.nos[0].matriz_local, identidade);
    assert_eq!(cena.nos[0].matriz_global, identidade);
    assert_medidas(&cena.nos[0].candidata.unwrap(), [600.0, 500.0, 18.0], 1e-4);
}

#[test]
fn pai_com_escala_2_dobra_as_medidas() {
    let mut doc = Doc::novo();
    let m = doc.malha_caixa(600.0, 500.0, 18.0);
    let filho = doc.no(json!({"mesh": m}));
    let pai = doc.no(json!({"scale": [2.0, 2.0, 2.0], "children": [filho]}));
    doc.raizes(&[pai]);
    let cena = doc.ler_ok();
    assert_eq!(cena.raizes, vec![0]);
    assert_eq!(cena.nos[0].indice_origem, pai);
    assert_eq!(cena.nos[1].indice_origem, filho);
    assert_eq!(cena.nos[1].pai, Some(0));
    assert!(cena.nos[0].candidata.is_none());
    assert_medidas(
        &cena.nos[1].candidata.unwrap(),
        [1200.0, 1000.0, 36.0],
        1e-4,
    );
}

#[test]
fn escala_acumulada_de_pai_e_filho() {
    let mut doc = Doc::novo();
    let m = doc.malha_caixa(600.0, 500.0, 18.0);
    let filho = doc.no(json!({"mesh": m, "scale": [1.5, 1.5, 1.5]}));
    let pai = doc.no(json!({"scale": [2.0, 2.0, 2.0], "children": [filho]}));
    doc.raizes(&[pai]);
    let cena = doc.ler_ok();
    assert_medidas(
        &cena.nos[1].candidata.unwrap(),
        [1800.0, 1500.0, 54.0],
        1e-4,
    );
    assert_eq!(cena.nos[1].matriz_local[0], 1.5);
    assert_eq!(cena.nos[1].matriz_global[0], 3.0);
}

#[test]
fn matriz_global_e_pai_vezes_filho_nesta_ordem() {
    // Pai translada 1 em X, filho escala 2: o ponto (1,0,0) do filho vai a x = 3.
    let mut doc = Doc::novo();
    let filho = doc.no(json!({"scale": [2.0, 2.0, 2.0]}));
    let pai = doc.no(json!({"translation": [1.0, 0.0, 0.0], "children": [filho]}));
    doc.raizes(&[pai]);
    let g = doc.ler_ok().nos[1].matriz_global;
    assert_eq!((g[0], g[12]), (2.0, 1.0));

    // Pai escala 2, filho translada 1 em X: a translação global é 2.
    let mut doc = Doc::novo();
    let filho = doc.no(json!({"translation": [1.0, 0.0, 0.0]}));
    let pai = doc.no(json!({"scale": [2.0, 2.0, 2.0], "children": [filho]}));
    doc.raizes(&[pai]);
    let g = doc.ler_ok().nos[1].matriz_global;
    assert_eq!((g[0], g[12]), (2.0, 2.0));
}

// ---------------------------------------------------------------------------
// Índices, stride, modos de primitiva
// ---------------------------------------------------------------------------

fn caixa_com_indices(tipo: &str) -> Vec<Triangulo> {
    let (pontos, indices) = caixa_metros(600.0, 500.0, 18.0);
    let mut doc = Doc::novo();
    let (pos, ind) = match tipo {
        "u8" => {
            let i: Vec<u8> = indices.iter().map(|v| *v as u8).collect();
            (
                doc.acessor_posicoes(&pontos),
                Some(doc.acessor_indices_u8(&i)),
            )
        }
        "u16" => {
            let i: Vec<u16> = indices.iter().map(|v| *v as u16).collect();
            (
                doc.acessor_posicoes(&pontos),
                Some(doc.acessor_indices_u16(&i)),
            )
        }
        "u32" => (
            doc.acessor_posicoes(&pontos),
            Some(doc.acessor_indices_u32(&indices)),
        ),
        _ => {
            // Sem índices: 36 vértices repetidos.
            let abertos: Vec<[f32; 3]> = indices.iter().map(|i| pontos[*i as usize]).collect();
            (doc.acessor_posicoes(&abertos), None)
        }
    };
    let prim = Doc::primitiva(pos, None, ind, 4, None);
    let m = doc.malha(vec![prim]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    let cena = doc.ler_ok();
    assert_medidas(&cena.nos[0].candidata.unwrap(), [600.0, 500.0, 18.0], 1e-4);
    cena.malhas[0].triangulos.clone()
}

#[test]
fn indices_u8_u16_u32_e_sem_indices_dao_as_mesmas_malhas() {
    let u32s = caixa_com_indices("u32");
    assert_eq!(u32s.len(), 12);
    assert_eq!(caixa_com_indices("u16"), u32s);
    assert_eq!(caixa_com_indices("u8"), u32s);
    assert_eq!(caixa_com_indices("nenhum"), u32s);
}

#[test]
fn byte_stride_e_deslocamento_do_acessor() {
    let (pontos, indices) = caixa_metros(600.0, 500.0, 18.0);
    // Cada vértice ocupa 20 bytes: 4 de lixo, 12 de posição, 4 de lixo.
    let mut bytes = Vec::new();
    for p in &pontos {
        bytes.extend([0xFFu8; 4]);
        bytes.extend(p.iter().flat_map(|v| v.to_le_bytes()));
        bytes.extend([0xFFu8; 4]);
    }
    let mut doc = Doc::novo();
    let visao = doc.visao(&bytes, Some(20));
    let pos = doc.acessor_em(visao, COMPONENTE_F32, 8, "VEC3");
    doc.raiz["accessors"][pos]["byteOffset"] = json!(4);
    let ind = doc.acessor_indices_u32(&indices);
    let prim = Doc::primitiva(pos, None, Some(ind), 4, None);
    let m = doc.malha(vec![prim]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    let cena = doc.ler_ok();
    assert_eq!(cena.malhas[0].triangulos, caixa_com_indices("u32"));
    assert_medidas(&cena.nos[0].candidata.unwrap(), [600.0, 500.0, 18.0], 1e-4);
}

#[test]
fn faixa_vira_triangulos_alternando_o_sentido() {
    let mut doc = Doc::novo();
    let pos = doc.acessor_posicoes(&[P0, P1, P2, P3]);
    let prim = Doc::primitiva(pos, None, None, 5, None);
    let m = doc.malha(vec![prim]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    let cena = doc.ler_ok();
    let t = triangulos(&cena, 0);
    assert_eq!(t.len(), 2);
    assert_eq!(t[0].posicoes, [d(P0), d(P1), d(P2)]);
    assert_eq!(t[1].posicoes, [d(P1), d(P3), d(P2)]);
    assert!(t.iter().all(|t| t.uvs.is_none() && t.material.is_none()));
}

#[test]
fn faixa_com_cinco_vertices_e_com_menos_de_tres() {
    let mut doc = Doc::novo();
    let pos = doc.acessor_posicoes(&[P0, P1, P2, P3, P0]);
    let curta = doc.acessor_posicoes(&[P0, P1]);
    let p1 = Doc::primitiva(pos, None, None, 5, None);
    let p2 = Doc::primitiva(curta, None, None, 5, None);
    let m = doc.malha(vec![p1, p2]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    let cena = doc.ler_ok();
    let t = triangulos(&cena, 0);
    assert_eq!(t.len(), 3);
    // Terceiro triângulo (i = 2, par): (2, 3, 4).
    assert_eq!(t[2].posicoes, [d(P2), d(P3), d(P0)]);
}

#[test]
fn leque_parte_do_primeiro_vertice() {
    let mut doc = Doc::novo();
    let pos = doc.acessor_posicoes(&[P0, P1, P3, P2]);
    let prim = Doc::primitiva(pos, None, None, 6, None);
    let m = doc.malha(vec![prim]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    let cena = doc.ler_ok();
    let t = triangulos(&cena, 0);
    assert_eq!(t.len(), 2);
    assert_eq!(t[0].posicoes, [d(P0), d(P1), d(P3)]);
    assert_eq!(t[1].posicoes, [d(P0), d(P3), d(P2)]);
}

#[test]
fn leque_e_faixa_usam_os_indices() {
    let mut doc = Doc::novo();
    let pos = doc.acessor_posicoes(&[P0, P1, P2, P3]);
    let ind = doc.acessor_indices_u16(&[3, 2, 1, 0]);
    let leque = Doc::primitiva(pos, None, Some(ind), 6, None);
    let faixa = Doc::primitiva(pos, None, Some(ind), 5, None);
    let m = doc.malha(vec![leque, faixa]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    let cena = doc.ler_ok();
    let t = triangulos(&cena, 0);
    assert_eq!(t.len(), 4);
    // Leque: (3,2,1) e (3,1,0). Faixa: (3,2,1) e (2,0,1).
    assert_eq!(t[0].posicoes, [d(P3), d(P2), d(P1)]);
    assert_eq!(t[1].posicoes, [d(P3), d(P1), d(P0)]);
    assert_eq!(t[2].posicoes, [d(P3), d(P2), d(P1)]);
    assert_eq!(t[3].posicoes, [d(P2), d(P0), d(P1)]);
}

#[test]
fn triangulos_com_sobra_de_indices_ignoram_a_sobra() {
    let mut doc = Doc::novo();
    let pos = doc.acessor_posicoes(&[P0, P1, P2, P3]);
    let ind = doc.acessor_indices_u8(&[0, 1, 2, 1, 3, 2, 0]);
    let prim = Doc::primitiva(pos, None, Some(ind), 4, None);
    let m = doc.malha(vec![prim]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    assert_eq!(triangulos(&doc.ler_ok(), 0).len(), 2);
}

#[test]
fn pontos_e_linhas_e_primitiva_sem_posicao_sao_ignorados() {
    let mut doc = Doc::novo();
    let pos = doc.acessor_posicoes(&[P0, P1, P2, P3]);
    let mut prims: Vec<_> = (0..4)
        .map(|modo| Doc::primitiva(pos, None, None, modo, None))
        .collect();
    prims.push(json!({"attributes": {"NORMAL": 9999}, "mode": 4}));
    // Sem "mode": vale 4 (triângulos).
    prims.push(json!({"attributes": {"POSITION": pos}}));
    let m = doc.malha(prims);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    let cena = doc.ler_ok();
    // Só a última primitiva conta: 4 vértices sem índices = 1 triângulo.
    assert_eq!(triangulos(&cena, 0).len(), 1);
}

// ---------------------------------------------------------------------------
// Materiais e UVs
// ---------------------------------------------------------------------------

#[test]
fn primitivas_com_dois_materiais_na_mesma_malha() {
    let mut doc = Doc::novo();
    let a = doc.material(json!({"name": "A"}));
    let b = doc.material(json!({"name": "B"}));
    let pos = doc.acessor_posicoes(&[P0, P1, P2, P3]);
    let ind1 = doc.acessor_indices_u8(&[0, 1, 2]);
    let ind2 = doc.acessor_indices_u8(&[1, 3, 2]);
    let ind3 = doc.acessor_indices_u8(&[0, 1, 3]);
    let p1 = Doc::primitiva(pos, None, Some(ind1), 4, Some(a));
    let p2 = Doc::primitiva(pos, None, Some(ind2), 4, Some(b));
    let p3 = Doc::primitiva(pos, None, Some(ind3), 4, None);
    let m = doc.malha(vec![p1, p2, p3]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    let cena = doc.ler_ok();
    let materiais: Vec<_> = triangulos(&cena, 0).iter().map(|t| t.material).collect();
    assert_eq!(materiais, [Some(0), Some(1), None]);
    assert_eq!(cena.materiais.len(), 2);
    assert_eq!(cena.materiais[1].nome.as_deref(), Some("B"));
}

#[test]
fn material_completo_e_padroes() {
    let mut doc = Doc::novo();
    doc.lista_textura();
    doc.material(json!({
        "name": "Verde",
        "pbrMetallicRoughness": {
            "baseColorFactor": [0.1, 0.2, 0.3, 0.5],
            "baseColorTexture": {"index": 0}
        },
        "extras": {"codigo": 7}
    }));
    doc.material(json!({}));
    let cena = doc.ler_ok();
    let verde = &cena.materiais[0];
    assert_eq!(verde.nome.as_deref(), Some("Verde"));
    // O fator do arquivo é linear (0,1; 0,2; 0,3): a cena guarda sRGB, e o alfa não muda.
    for (k, esperado) in [
        0.349_190_212_628_293_8,
        0.484_529_204_481_706_9,
        0.583_831_490_060_257_5,
    ]
    .into_iter()
    .enumerate()
    {
        assert!((verde.cor_base[k] - esperado).abs() < 1e-12, "canal {k}");
    }
    assert_eq!(verde.cor_base[3], 0.5);
    assert_eq!(verde.textura_cor_base, Some(0));
    assert_eq!(verde.extras, Some(json!({"codigo": 7})));
    let vazio = &cena.materiais[1];
    assert_eq!(vazio.nome, None);
    assert_eq!(vazio.cor_base, [1.0, 1.0, 1.0, 1.0]);
    assert_eq!(vazio.textura_cor_base, None);
    assert_eq!(vazio.extras, None);
}

trait ListaTextura {
    fn lista_textura(&mut self);
}

impl ListaTextura for Doc {
    fn lista_textura(&mut self) {
        self.raiz["textures"] = json!([{"source": 0}]);
    }
}

#[test]
fn uv_float_e_uv_normalizado_u16_e_u8() {
    let mut doc = Doc::novo();
    let pos = doc.acessor_posicoes(&[P0, P1, P2]);
    let uv_f = doc.acessor_uvs(&[[0.0, 0.25], [1.0, 0.5], [0.5, 1.0]]);

    let u16s: [u16; 6] = [0, 0, 65535, 0, 32768, 65535];
    let bytes: Vec<u8> = u16s.iter().flat_map(|v| v.to_le_bytes()).collect();
    let visao = doc.visao(&bytes, None);
    let uv_16 = doc.acessor_em(visao, COMPONENTE_U16, 3, "VEC2");
    doc.raiz["accessors"][uv_16]["normalized"] = json!(true);

    // VEC2 de u8 ocupa 2 bytes por elemento; o stride de 4 mantém o alinhamento.
    let bytes8 = [0u8, 0, 0, 0, 255, 0, 0, 0, 51, 255, 0, 0];
    let visao8 = doc.visao(&bytes8, Some(4));
    let uv_8 = doc.acessor_em(visao8, COMPONENTE_U8, 3, "VEC2");
    doc.raiz["accessors"][uv_8]["normalized"] = json!(true);

    let material = doc.material_texturado(json!({"index": 0}));
    let prims = [uv_f, uv_16, uv_8]
        .iter()
        .map(|uv| Doc::primitiva(pos, Some(*uv), None, 4, Some(material)))
        .collect();
    let m = doc.malha(prims);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    let cena = doc.ler_ok();
    let t = triangulos(&cena, 0);
    assert_eq!(t.len(), 3);
    assert_eq!(t[0].uvs, Some([[0.0, 0.25], [1.0, 0.5], [0.5, 1.0]]));
    let uvs16 = t[1].uvs.unwrap();
    assert_eq!(uvs16[0], [0.0, 0.0]);
    assert_eq!(uvs16[1], [1.0, 0.0]);
    assert_perto(uvs16[2][0], 32768.0 / 65535.0, 1e-12, "u16 normalizado");
    assert_eq!(uvs16[2][1], 1.0);
    let uvs8 = t[2].uvs.unwrap();
    assert_eq!(uvs8[0], [0.0, 0.0]);
    assert_eq!(uvs8[1], [1.0, 0.0]);
    assert_perto(uvs8[2][0], 51.0 / 255.0, 1e-12, "u8 normalizado");
    assert_eq!(uvs8[2][1], 1.0);
}

#[test]
fn texcoord_0_so_vale_o_zero() {
    let mut doc = Doc::novo();
    let pos = doc.acessor_posicoes(&[P0, P1, P2]);
    let uv = doc.acessor_uvs(&[[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]);
    let material = doc.material_texturado(json!({"index": 0}));
    let mut prim = Doc::primitiva(pos, None, None, 4, Some(material));
    prim["attributes"]["TEXCOORD_1"] = json!(uv);
    let m = doc.malha(vec![prim]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    assert_eq!(triangulos(&doc.ler_ok(), 0)[0].uvs, None);
}

// ---------------------------------------------------------------------------
// Acessores esparsos
// ---------------------------------------------------------------------------

#[test]
fn acessor_esparso_sobre_base_do_buffer() {
    let (mut pontos, indices) = caixa_metros(600.0, 500.0, 18.0);
    let correto = pontos[6];
    pontos[6] = [9.0, 9.0, 9.0]; // vértice errado, corrigido pelo esparso
    pontos[2] = [8.0, 8.0, 8.0]; // idem
    let mut doc = Doc::novo();
    let pos = doc.acessor_posicoes(&pontos);
    let indices_esparsos = doc.visao(&[2u8, 0, 6, 0], None); // u16: 2 e 6
    let corretos = caixa_metros(600.0, 500.0, 18.0).0;
    let valores: Vec<u8> = [corretos[2], correto]
        .iter()
        .flatten()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let valores = doc.visao(&valores, None);
    doc.raiz["accessors"][pos]["sparse"] = json!({
        "count": 2,
        "indices": {"bufferView": indices_esparsos, "componentType": COMPONENTE_U16},
        "values": {"bufferView": valores}
    });
    let ind = doc.acessor_indices_u32(&indices);
    let prim = Doc::primitiva(pos, None, Some(ind), 4, None);
    let m = doc.malha(vec![prim]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    let cena = doc.ler_ok();
    assert_eq!(cena.malhas[0].triangulos, caixa_com_indices("u32"));
    assert_medidas(&cena.nos[0].candidata.unwrap(), [600.0, 500.0, 18.0], 1e-4);
}

#[test]
fn acessor_esparso_sem_buffer_view_parte_de_zeros() {
    let (pontos, indices) = caixa_metros(600.0, 500.0, 18.0);
    let mut doc = Doc::novo();
    // Posições: base zero, todos os 8 vértices vêm do esparso (índices u8).
    let idx: Vec<u8> = (0..8).collect();
    let vi = doc.visao(&idx, None);
    let vals: Vec<u8> = pontos
        .iter()
        .flatten()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let vv = doc.visao(&vals, None);
    doc.lista_acessores().push(json!({
        "componentType": COMPONENTE_F32, "count": 8, "type": "VEC3",
        "sparse": {"count": 8,
            "indices": {"bufferView": vi, "componentType": COMPONENTE_U8},
            "values": {"bufferView": vv}}
    }));
    let pos = doc.lista_acessores().len() - 1;
    // Índices dos triângulos: base zero (u16), só alguns elementos vêm do esparso
    // (u32), com deslocamentos (`byteOffset`) nas duas visões do esparso.
    let diferentes: Vec<(u32, u16)> = indices
        .iter()
        .enumerate()
        .filter(|(_, v)| **v != 0)
        .map(|(i, v)| (i as u32, *v as u16))
        .collect();
    let mut bytes_i: Vec<u8> = vec![0xAA; 4]; // lixo antes, para testar byteOffset
    bytes_i.extend(diferentes.iter().flat_map(|(i, _)| i.to_le_bytes()));
    let mut bytes_v: Vec<u8> = vec![0xBB; 2];
    bytes_v.extend(diferentes.iter().flat_map(|(_, v)| v.to_le_bytes()));
    let vi2 = doc.visao(&bytes_i, None);
    let vv2 = doc.visao(&bytes_v, None);
    doc.lista_acessores().push(json!({
        "componentType": COMPONENTE_U16, "count": 36, "type": "SCALAR",
        "sparse": {"count": diferentes.len(),
            "indices": {"bufferView": vi2, "byteOffset": 4, "componentType": COMPONENTE_U32},
            "values": {"bufferView": vv2, "byteOffset": 2}}
    }));
    let ind = doc.lista_acessores().len() - 1;
    let prim = Doc::primitiva(pos, None, Some(ind), 4, None);
    let m = doc.malha(vec![prim]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    let cena = doc.ler_ok();
    assert_eq!(cena.malhas[0].triangulos, caixa_com_indices("u32"));
}

trait ListaAcessores {
    fn lista_acessores(&mut self) -> &mut Vec<serde_json::Value>;
}

impl ListaAcessores for Doc {
    fn lista_acessores(&mut self) -> &mut Vec<serde_json::Value> {
        self.raiz["accessors"].as_array_mut().unwrap()
    }
}

// ---------------------------------------------------------------------------
// Cena padrão, raízes e metadados
// ---------------------------------------------------------------------------

#[test]
fn no_fora_da_cena_padrao_nao_aparece() {
    let mut doc = Doc::novo();
    let m = doc.malha_caixa(600.0, 500.0, 18.0);
    let dentro = doc.no(json!({"name": "dentro", "mesh": m}));
    let fora = doc.no(json!({"name": "fora", "mesh": m}));
    let outro = doc.no(json!({"name": "outra cena", "mesh": m}));
    doc.raizes(&[dentro]);
    doc.raiz["scenes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"nodes": [outro]}));
    let _ = fora;
    let cena = doc.ler_ok();
    assert_eq!(cena.nos.len(), 1);
    assert_eq!(cena.nos[0].nome.as_deref(), Some("dentro"));

    // `scene: 1` escolhe a segunda cena.
    doc.raiz["scene"] = json!(1);
    let cena = doc.ler_ok();
    assert_eq!(cena.nos.len(), 1);
    assert_eq!(cena.nos[0].nome.as_deref(), Some("outra cena"));
    assert_eq!(cena.nos[0].indice_origem, outro);
    // As malhas vêm todas, independentemente da cena.
    assert_eq!(cena.malhas.len(), 1);
}

#[test]
fn sem_campo_scene_vale_a_cena_zero() {
    let mut doc = Doc::novo();
    let m = doc.malha_caixa(600.0, 500.0, 18.0);
    let a = doc.no(json!({"name": "a", "mesh": m}));
    let b = doc.no(json!({"name": "b", "mesh": m}));
    doc.raizes(&[b]);
    doc.raiz.as_object_mut().unwrap().remove("scene");
    let _ = a;
    let cena = doc.ler_ok();
    assert_eq!(cena.nos.len(), 1);
    assert_eq!(cena.nos[0].nome.as_deref(), Some("b"));
}

#[test]
fn sem_cenas_as_raizes_sao_os_nos_sem_pai() {
    let mut doc = Doc::novo();
    let m = doc.malha_caixa(600.0, 500.0, 18.0);
    let filho = doc.no(json!({"name": "filho", "mesh": m}));
    let pai = doc.no(json!({"name": "pai", "children": [filho]}));
    let solto = doc.no(json!({"name": "solto", "mesh": m}));
    let obj = doc.raiz.as_object_mut().unwrap();
    obj.remove("scene");
    obj.remove("scenes");
    let cena = doc.ler_ok();
    assert_eq!(cena.nos.len(), 3);
    // Raízes na ordem do arquivo: pai (nó 1) e solto (nó 2); o filho vem depois do pai.
    assert_eq!(cena.raizes.len(), 2);
    let nomes: Vec<_> = cena.nos.iter().map(|n| n.nome.clone().unwrap()).collect();
    assert_eq!(nomes, ["pai", "filho", "solto"]);
    assert_eq!(cena.raizes, vec![0, 2]);
    assert_eq!(cena.nos[1].pai, Some(0));
    assert_eq!(cena.nos[0].filhos, vec![1]);
    let _ = (pai, solto);
}

#[test]
fn cena_vazia_e_arquivo_sem_nos() {
    let mut doc = Doc::novo();
    let cena = doc.ler_ok();
    assert!(cena.nos.is_empty() && cena.raizes.is_empty() && cena.malhas.is_empty());

    let mut doc = Doc::novo();
    let obj = doc.raiz.as_object_mut().unwrap();
    for chave in [
        "scene",
        "scenes",
        "nodes",
        "meshes",
        "materials",
        "accessors",
    ] {
        obj.remove(chave);
    }
    let cena = doc.ler_ok();
    assert!(cena.nos.is_empty());
}

#[test]
fn metadados_nome_extras_e_gerador() {
    let mut doc = Doc::novo();
    doc.raiz["asset"]["extras"] = json!({"a": 1});
    let m = doc.malha_caixa(600.0, 500.0, 18.0);
    doc.raiz["meshes"][m]["extras"] = json!({"malha": true});
    let n = doc.no(json!({"name": "peça", "mesh": m, "extras": {"x": [1, 2]}}));
    doc.raizes(&[n]);
    let cena = doc.ler_ok();
    assert_eq!(cena.gerador.as_deref(), Some("teste"));
    assert_eq!(cena.extras, Some(json!({"a": 1})));
    assert_eq!(cena.nos[0].extras, Some(json!({"x": [1, 2]})));
    assert_eq!(cena.nos[0].malha, Some(0));
    assert_eq!(cena.malhas[0].extras, Some(json!({"malha": true})));
    assert_eq!(cena.malhas[0].nome.as_deref(), Some("malha"));
}

#[test]
fn nos_com_a_mesma_malha_sao_medidos_cada_um_com_a_sua_matriz() {
    let mut doc = Doc::novo();
    let m = doc.malha_caixa(600.0, 500.0, 18.0);
    let a = doc.no(json!({"mesh": m}));
    let b = doc.no(json!({"mesh": m, "scale": [2.0, 1.0, 1.0]}));
    doc.raizes(&[a, b]);
    let cena = doc.ler_ok();
    assert_eq!(cena.malhas.len(), 1);
    assert_medidas(&cena.nos[0].candidata.unwrap(), [600.0, 500.0, 18.0], 1e-4);
    assert_medidas(&cena.nos[1].candidata.unwrap(), [1200.0, 500.0, 18.0], 1e-4);
}

#[test]
fn malha_que_nao_e_chapa_da_candidata_none() {
    // Tetraedro: faces inclinadas, não é peça plana.
    let mut doc = Doc::novo();
    let pos = doc.acessor_posicoes(&[P0, P1, P2, [0.0, 0.0, 1.0]]);
    let ind = doc.acessor_indices_u8(&[0, 2, 1, 0, 1, 3, 1, 2, 3, 2, 0, 3]);
    let prim = Doc::primitiva(pos, None, Some(ind), 4, None);
    let m = doc.malha(vec![prim]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    let cena = doc.ler_ok();
    assert_eq!(triangulos(&cena, 0).len(), 4);
    assert!(cena.nos[0].candidata.is_none());
}

#[test]
fn tolerancias_das_opcoes_chegam_na_medicao() {
    let mut doc = Doc::novo();
    let m = doc.malha_caixa(600.0, 500.0, 18.0);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    let bytes = doc.glb();
    let mut opcoes = Opcoes::default();
    opcoes.tolerancias.linear_mm = -1.0; // inválida: `medir` devolve None
    let cena = ler_glb(&bytes, &opcoes).unwrap();
    assert!(cena.nos[0].candidata.is_none());
}

#[test]
fn posicao_nao_finita_passa_e_a_medicao_da_none() {
    let (mut pontos, indices) = caixa_metros(600.0, 500.0, 18.0);
    pontos[3][1] = f32::NAN;
    let mut doc = Doc::novo();
    let pos = doc.acessor_posicoes(&pontos);
    let ind = doc.acessor_indices_u32(&indices);
    let prim = Doc::primitiva(pos, None, Some(ind), 4, None);
    let m = doc.malha(vec![prim]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    let cena = doc.ler_ok();
    assert_eq!(cena.malhas[0].triangulos.len(), 12);
    assert!(cena.nos[0].candidata.is_none());
}

// ---------------------------------------------------------------------------
// Contêiner
// ---------------------------------------------------------------------------

#[test]
fn byte_length_do_buffer_pode_ser_ate_3_bytes_menor_que_o_bloco_bin() {
    let mut doc = Doc::novo();
    let m = doc.malha_caixa(600.0, 500.0, 18.0);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    let mut bin = doc.bin.clone();
    let tamanho_real = bin.len();
    bin.extend([0u8; 3]); // bloco BIN maior que o buffer
    doc.raiz["buffers"] = json!([{"byteLength": tamanho_real}]);
    let bytes = montar_glb(&doc.raiz, Some(&bin));
    let cena = ler_glb(&bytes, &Opcoes::default()).unwrap();
    assert_eq!(cena.malhas[0].triangulos.len(), 12);
}

#[test]
fn bloco_desconhecido_e_ignorado() {
    let mut doc = Doc::novo();
    let m = doc.malha_caixa(600.0, 500.0, 18.0);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    let normal = doc.glb();
    let tamanho_json = u32::from_le_bytes(normal[12..16].try_into().unwrap()) as usize;
    let fim_json = 20 + tamanho_json;
    let mut com_extra = normal[..fim_json].to_vec();
    com_extra.extend(8u32.to_le_bytes());
    com_extra.extend(0x1234_5678u32.to_le_bytes());
    com_extra.extend([7u8; 8]);
    com_extra.extend(&normal[fim_json..]);
    let total = com_extra.len() as u32;
    com_extra[8..12].copy_from_slice(&total.to_le_bytes());
    let a = ler_glb(&normal, &Opcoes::default()).unwrap();
    let b = ler_glb(&com_extra, &Opcoes::default()).unwrap();
    assert_eq!(a, b);
}

#[test]
fn extensions_used_e_ignorado() {
    let mut doc = doc_com_um_no(json!({}));
    doc.raiz["extensionsUsed"] = json!(["KHR_materials_unlit", "KHR_draco_mesh_compression"]);
    doc.raiz["extensionsRequired"] = json!([]);
    assert!(doc.ler().is_ok());
}

#[test]
fn json_com_espacos_e_bloco_sem_alinhamento_de_4_bytes() {
    // O comprimento de bloco não precisa ser múltiplo de 4 para a leitura funcionar.
    let mut doc = doc_com_um_no(json!({}));
    let mut bytes = doc.glb();
    let tamanho_json = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    assert_eq!(tamanho_json % 4, 0);
    // Tira os espaços de preenchimento do JSON, se houver.
    let json_texto = &bytes[20..20 + tamanho_json];
    let util = json_texto.iter().rposition(|b| *b != b' ').unwrap() + 1;
    let resto = bytes[20 + tamanho_json..].to_vec();
    let mut novo = bytes[..20 + util].to_vec();
    novo.extend(resto);
    novo[12..16].copy_from_slice(&(util as u32).to_le_bytes());
    let total = novo.len() as u32;
    novo[8..12].copy_from_slice(&total.to_le_bytes());
    bytes = novo;
    assert!(ler_glb(&bytes, &Opcoes::default()).is_ok());
}

// ---------------------------------------------------------------------------
// UVs: só com textura de cor base, TEXCOORD_n do material, KHR_texture_transform
// ---------------------------------------------------------------------------

/// Caixa 600 x 500 x 18 mm com UV = (x / 0,6; y / 0,5) em cada vértice, ou um
/// segundo conjunto (`uv_b`) em que U cresce ao longo de Y. O material é dado.
fn caixa_com_uvs(material: Option<usize>, doc: &mut Doc, so_tex1: bool) -> usize {
    let (pontos, indices) = caixa_metros(600.0, 500.0, 18.0);
    let uv_x: Vec<[f32; 2]> = pontos.iter().map(|p| [p[0] / 0.6, p[1] / 0.5]).collect();
    // Segundo conjunto: U cresce ao longo de Y.
    let uv_y: Vec<[f32; 2]> = pontos.iter().map(|p| [p[1] / 0.5, p[0] / 0.6]).collect();
    let pos = doc.acessor_posicoes(&pontos);
    let ind = doc.acessor_indices_u32(&indices);
    let a = doc.acessor_uvs(&uv_x);
    let b = doc.acessor_uvs(&uv_y);
    let mut prim = Doc::primitiva(
        pos,
        if so_tex1 { None } else { Some(a) },
        Some(ind),
        4,
        material,
    );
    prim["attributes"]["TEXCOORD_1"] = json!(b);
    let m = doc.malha(vec![prim]);
    let n = doc.no(json!({"mesh": m}));
    doc.raizes(&[n]);
    n
}

fn veio_x(cena: &Cena) -> Option<[f64; 3]> {
    cena.nos[0].candidata.unwrap().veio.map(|v| v.direcao)
}

#[test]
fn uv_so_vale_com_textura_de_cor_base_no_material() {
    // Material com textura: UVs e veio.
    let mut doc = Doc::novo();
    let mat = doc.material_texturado(json!({"index": 0}));
    caixa_com_uvs(Some(mat), &mut doc, false);
    let cena = doc.ler_ok();
    assert!(cena.malhas[0].triangulos.iter().all(|t| t.uvs.is_some()));
    let d = veio_x(&cena).expect("com textura há veio");
    assert_perto(d[0].abs(), 1.0, 1e-6, "veio ao longo de X");

    // Material liso (sem textura), primitiva sem material: nada de UV, nada de veio.
    let mut doc = Doc::novo();
    let liso = doc.material(json!({"pbrMetallicRoughness": {"baseColorFactor": [1, 0, 0, 1]}}));
    caixa_com_uvs(Some(liso), &mut doc, false);
    let cena = doc.ler_ok();
    assert!(cena.malhas[0].triangulos.iter().all(|t| t.uvs.is_none()));
    assert!(veio_x(&cena).is_none());

    let mut doc = Doc::novo();
    caixa_com_uvs(None, &mut doc, false);
    let cena = doc.ler_ok();
    assert!(cena.malhas[0].triangulos.iter().all(|t| t.uvs.is_none()));
    assert!(veio_x(&cena).is_none());
}

#[test]
fn tex_coord_da_textura_escolhe_o_texcoord_n() {
    let mut doc = Doc::novo();
    let mat = doc.material_texturado(json!({"index": 0, "texCoord": 1}));
    caixa_com_uvs(Some(mat), &mut doc, false);
    let cena = doc.ler_ok();
    // TEXCOORD_1: U cresce ao longo de Y (e não ao longo de X, como em TEXCOORD_0).
    let d = veio_x(&cena).expect("veio pelo TEXCOORD_1");
    assert_perto(d[1].abs(), 1.0, 1e-6, "veio ao longo de Y");
    assert_perto(d[0].abs(), 0.0, 1e-6, "sem componente X");
}

#[test]
fn tex_coord_sem_o_atributo_na_primitiva_fica_sem_uv() {
    // O material pede TEXCOORD_1, mas a primitiva só tem TEXCOORD_0.
    let mut doc = Doc::novo();
    let mat = doc.material_texturado(json!({"index": 0, "texCoord": 1}));
    caixa_com_uvs(Some(mat), &mut doc, false);
    doc.raiz["meshes"][0]["primitives"][0]["attributes"]
        .as_object_mut()
        .unwrap()
        .remove("TEXCOORD_1");
    let cena = doc.ler_ok();
    assert!(cena.malhas[0].triangulos.iter().all(|t| t.uvs.is_none()));
    assert!(veio_x(&cena).is_none());

    // E o inverso: pede TEXCOORD_0 (padrão), a primitiva só tem TEXCOORD_1.
    let mut doc = Doc::novo();
    let mat = doc.material_texturado(json!({"index": 0}));
    caixa_com_uvs(Some(mat), &mut doc, true);
    assert!(veio_x(&doc.ler_ok()).is_none());
}

#[test]
fn khr_texture_transform_que_muda_a_direcao_tira_os_uvs() {
    let casos = [
        ("rotação", json!({"rotation": 0.5})),
        ("escala negativa", json!({"scale": [-1.0, 1.0]})),
        ("escala negativa em V", json!({"scale": [1.0, -1.0]})),
        ("escala zero", json!({"scale": [0.0, 1.0]})),
        ("texCoord sobrescrito", json!({"texCoord": 1})),
        ("conteúdo que não é objeto", json!(5)),
        ("tipos errados", json!({"rotation": "x"})),
    ];
    for (nome, transformacao) in casos {
        let mut doc = Doc::novo();
        let mat = doc.material_texturado(json!({
            "index": 0,
            "extensions": {"KHR_texture_transform": transformacao}
        }));
        caixa_com_uvs(Some(mat), &mut doc, false);
        let cena = doc.ler_ok();
        assert!(
            cena.malhas[0].triangulos.iter().all(|t| t.uvs.is_none()),
            "{nome}: não deveria passar UVs"
        );
        assert!(veio_x(&cena).is_none(), "{nome}");
    }
}

#[test]
fn khr_texture_transform_identidade_ou_so_deslocamento_mantem_os_uvs() {
    let casos = [
        json!({}),
        json!({"offset": [0.25, 0.5]}),
        json!({"offset": [0.25, 0.5], "scale": [2.0, 2.0], "rotation": 0.0}),
        // Escala positiva não uniforme não muda a direção em que U cresce: o veio vale.
        json!({"scale": [2.0, 1.0]}),
        // O caso típico do gltfpack para UVs quantizadas: [faixa_u, faixa_v].
        json!({"scale": [2.0 / 4095.0, 1.0 / 4095.0]}),
    ];
    for transformacao in casos {
        let mut doc = Doc::novo();
        let mat = doc.material_texturado(json!({
            "index": 0,
            "extensions": {"KHR_texture_transform": transformacao}
        }));
        caixa_com_uvs(Some(mat), &mut doc, false);
        let cena = doc.ler_ok();
        assert!(cena.malhas[0].triangulos.iter().all(|t| t.uvs.is_some()));
        assert!(veio_x(&cena).is_some());
    }
    // Outra extensão qualquer na textura não atrapalha.
    let mut doc = Doc::novo();
    let mat = doc.material_texturado(json!({"index": 0, "extensions": {"OUTRA": {"a": 1}}}));
    caixa_com_uvs(Some(mat), &mut doc, false);
    assert!(veio_x(&doc.ler_ok()).is_some());
}

// ---------------------------------------------------------------------------
// Bloco JSON com preenchimento NUL
// ---------------------------------------------------------------------------

#[test]
fn json_com_preenchimento_de_bytes_nul_no_fim_e_tolerado() {
    let mut doc = doc_com_um_no(json!({}));
    let normal = doc.glb();
    let esperado = ler_glb(&normal, &Opcoes::default()).unwrap();
    let tamanho_json = u32::from_le_bytes(normal[12..16].try_into().unwrap()) as usize;
    let fim_json = 20 + tamanho_json;
    // Troca os espaços de preenchimento por NUL e acrescenta mais NULs até alinhar.
    let mut json_bytes = normal[20..fim_json].to_vec();
    while json_bytes.last() == Some(&b' ') {
        json_bytes.pop();
    }
    json_bytes.extend([0u8; 4]);
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(0);
    }
    let mut novo = normal[..12].to_vec();
    novo.extend((json_bytes.len() as u32).to_le_bytes());
    novo.extend(0x4E4F_534Au32.to_le_bytes());
    novo.extend(&json_bytes);
    novo.extend(&normal[fim_json..]);
    let total = novo.len() as u32;
    novo[8..12].copy_from_slice(&total.to_le_bytes());
    assert_eq!(ler_glb(&novo, &Opcoes::default()).unwrap(), esperado);
}

// ---------------------------------------------------------------------------
// Campos comuns a todos os formatos (formato, unidade, eixo, texturas, corpos)
// ---------------------------------------------------------------------------

#[test]
fn glb_preenche_os_campos_comuns() {
    use importador::cena::{Eixo, Formato};
    let cena = doc_com_um_no(json!({})).ler_ok();
    assert_eq!(cena.formato, Formato::Glb);
    assert_eq!(cena.mm_por_unidade, 1000.0);
    assert!(cena.unidade_informada);
    assert_eq!(cena.eixo_para_cima, Eixo::Y);
    assert!(cena.avisos.is_empty());
    assert!(cena.texturas.is_empty());
    // Malha de um corpo só: `corpos` fica vazio.
    assert!(cena.nos[0].corpos.is_empty());
    assert!(cena.nos[0].candidata.is_some());
}

#[test]
fn texturas_vem_do_nome_da_textura_ou_da_imagem() {
    let mut doc = doc_com_um_no(json!({}));
    doc.raiz["images"] = json!([
        {"name": "imagem zero", "uri": "madeira/carvalho.png"},
        {"uri": "data:image/png;base64,AAAA"},
        {"name": "embutida", "bufferView": 0, "mimeType": "image/png"},
    ]);
    doc.raiz["textures"] = json!([
        {"name": "textura zero", "source": 0},
        {"source": 0},
        {"source": 1},
        {"source": 2},
        {},
        {"source": 99},
    ]);
    let cena = doc.ler_ok();
    let t = &cena.texturas;
    assert_eq!(t.len(), 6);
    assert_eq!(t[0].nome.as_deref(), Some("textura zero"));
    assert_eq!(t[0].arquivo.as_deref(), Some("madeira/carvalho.png"));
    assert_eq!(t[1].nome.as_deref(), Some("imagem zero"));
    assert_eq!(t[1].arquivo.as_deref(), Some("madeira/carvalho.png"));
    // `data:` não é um arquivo.
    assert_eq!(t[2].nome, None);
    assert_eq!(t[2].arquivo, None);
    // Imagem embutida em bufferView.
    assert_eq!(t[3].nome.as_deref(), Some("embutida"));
    assert_eq!(t[3].arquivo, None);
    // Sem `source` ou com `source` inexistente: sem arquivo.
    assert_eq!(
        (t[4].nome.as_deref(), t[4].arquivo.as_deref()),
        (None, None)
    );
    assert_eq!(
        (t[5].nome.as_deref(), t[5].arquivo.as_deref()),
        (None, None)
    );
}

#[test]
fn material_cinza_de_srgb_meio_aparece_como_128() {
    // O glTF guarda o fator linear: 0,5 em sRGB é 0,214041 em linear. A cena tem de voltar a 0,5
    // (que é 128 na tela).
    let linear_de_meio_srgb = 0.214_041_140_482_232_55;
    let mut doc = Doc::novo();
    doc.material(json!({
        "name": "Cinza",
        "pbrMetallicRoughness": {
            "baseColorFactor": [linear_de_meio_srgb, linear_de_meio_srgb, linear_de_meio_srgb, 1.0]
        }
    }));
    let cena = doc.ler_ok();
    for canal in &cena.materiais[0].cor_base[..3] {
        assert!(
            ((canal * 255.0).round() - 128.0).abs() <= 1.0,
            "canal {canal}"
        );
    }
    assert_eq!(cena.materiais[0].cor_base[3], 1.0);
}
