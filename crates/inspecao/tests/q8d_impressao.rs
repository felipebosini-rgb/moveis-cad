//! Testes de aceite do Q8d no pacote `inspecao`: impressão canônica de geometria.

use std::sync::Arc;

use importador::candidatas::Triangulo;
use importador::cena::{Cena, CenaBruta, Eixo, Formato, Malha, Material, NoBruto, Textura, montar};
use importador::escrita_glb::escrever_glb;
use importador::recursos::{RecursosEmMemoria, SemRecursos};
use importador::{Opcoes, ler_bytes};
use inspecao::impressao_de_geometria;
use serde_json::json;

const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0, //
];

/// Gera os 12 triângulos (orientados para fora) de uma caixa alinhada aos eixos `[x0..x1, y0..y1, z0..z1]`.
fn triangulos_caixa(
    x0: f64,
    y0: f64,
    z0: f64,
    x1: f64,
    y1: f64,
    z1: f64,
    material: Option<usize>,
) -> Vec<Triangulo> {
    let v = [
        [x0, y0, z0], // 0
        [x1, y0, z0], // 1
        [x1, y1, z0], // 2
        [x0, y1, z0], // 3
        [x0, y0, z1], // 4
        [x1, y0, z1], // 5
        [x1, y1, z1], // 6
        [x0, y1, z1], // 7
    ];
    let faces = [
        [0, 3, 2],
        [0, 2, 1], // z0
        [4, 5, 6],
        [4, 6, 7], // z1
        [0, 1, 5],
        [0, 5, 4], // y0
        [2, 3, 7],
        [2, 7, 6], // y1
        [0, 4, 7],
        [0, 7, 3], // x0
        [1, 2, 6],
        [1, 6, 5], // x1
    ];
    faces
        .into_iter()
        .map(|[a, b, c]| Triangulo {
            posicoes: [v[a], v[b], v[c]],
            uvs: None,
            material,
            uv_para_veio: true,
        })
        .collect()
}

/// Constrói uma cadeira simples (4 pernas + assento + encosto) em milímetros, com `deslocamento_vertice_mm`
/// aplicado a um único vértice do encosto para testar sensibilidade a 0,1 mm vs ruído < 0,01 mm.
fn cena_cadeira_mm(deslocamento_vertice_mm: f64) -> Cena {
    let mut pernas = Vec::new();
    // 4 pernas (40 x 450 x 40 mm, Y para cima)
    pernas.extend(triangulos_caixa(0.0, 0.0, 0.0, 40.0, 450.0, 40.0, Some(0)));
    pernas.extend(triangulos_caixa(
        410.0,
        0.0,
        0.0,
        450.0,
        450.0,
        40.0,
        Some(0),
    ));
    pernas.extend(triangulos_caixa(
        0.0,
        0.0,
        410.0,
        40.0,
        450.0,
        450.0,
        Some(0),
    ));
    pernas.extend(triangulos_caixa(
        410.0,
        0.0,
        410.0,
        450.0,
        450.0,
        450.0,
        Some(0),
    ));

    // Assento (450 x 30 x 450 mm)
    let assento = triangulos_caixa(0.0, 450.0, 0.0, 450.0, 480.0, 450.0, Some(1));

    // Encosto (450 x 420 x 30 mm)
    let mut encosto = triangulos_caixa(0.0, 480.0, 0.0, 450.0, 900.0, 30.0, Some(1));
    if deslocamento_vertice_mm != 0.0 {
        // Move apenas o vértice (450, 900, 30) no eixo X.
        for tri in &mut encosto {
            for p in &mut tri.posicoes {
                if (p[0] - 450.0).abs() < 1e-6
                    && (p[1] - 900.0).abs() < 1e-6
                    && (p[2] - 30.0).abs() < 1e-6
                {
                    p[0] += deslocamento_vertice_mm;
                }
            }
        }
    }

    let bruta = CenaBruta {
        formato: Formato::Glb,
        nos: vec![
            NoBruto {
                nome: Some("Pernas".into()),
                filhos: vec![],
                matriz_local: IDENTIDADE,
                malha: Some(0),
                extras: Some(json!({ "origem": "glb", "id": 1 })),
            },
            NoBruto {
                nome: Some("Assento".into()),
                filhos: vec![],
                matriz_local: IDENTIDADE,
                malha: Some(1),
                extras: Some(json!({ "origem": "glb", "id": 2 })),
            },
            NoBruto {
                nome: Some("Encosto".into()),
                filhos: vec![],
                matriz_local: IDENTIDADE,
                malha: Some(2),
                extras: Some(json!({ "origem": "glb", "id": 3 })),
            },
        ],
        raizes: vec![0, 1, 2],
        malhas: vec![
            Malha {
                nome: Some("MalhaPernas".into()),
                triangulos: pernas,
                extras: None,
            },
            Malha {
                nome: Some("MalhaAssento".into()),
                triangulos: assento,
                extras: None,
            },
            Malha {
                nome: Some("MalhaEncosto".into()),
                triangulos: encosto,
                extras: None,
            },
        ],
        materiais: vec![
            Material {
                nome: Some("MadeiraEscura".into()),
                cor_base: [0.35, 0.22, 0.12, 1.0],
                textura_cor_base: None,
                opacidade: 1.0,
                vidro: false,
                extras: Some(json!({ "fornecedor": "A" })),
            },
            Material {
                nome: Some("TecidoBege".into()),
                cor_base: [0.82, 0.78, 0.70, 1.0],
                textura_cor_base: None,
                opacidade: 1.0,
                vidro: false,
                extras: Some(json!({ "fornecedor": "B" })),
            },
        ],
        texturas: vec![],
        mm_por_unidade: 1.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Y,
        avisos: vec![],
        ocorrencias: vec![],
        gerador: Some("TesteGLB".into()),
        extras: Some(json!({ "versao": "1.0" })),
    };

    montar(bruta, &Opcoes::default()).expect("montar cadeira")
}

/// Exporta uma `Cena` (em mm, matrizes identidade) para `.obj` + `.mtl` em ordem reversa de nós
/// e triângulos, com nomes e comentários totalmente diferentes.
fn cena_para_obj_e_mtl(cena: &Cena, ruído_mm: f64) -> (Vec<u8>, Vec<u8>) {
    let mut mtl = String::from("# Biblioteca MTL de outro software\n");
    for (i, mat) in cena.materiais.iter().enumerate() {
        mtl.push_str(&format!(
            "newmtl mat_exportado_{i}\nKd {:.6} {:.6} {:.6}\nd {:.6}\n",
            mat.cor_base[0], mat.cor_base[1], mat.cor_base[2], mat.opacidade
        ));
    }

    let mut obj = String::from("# Exportador OBJ diferente\nmtllib cadeira.mtl\n");
    let mut prox_vertice = 1usize;

    // Nós em ordem reversa e triângulos em ordem reversa, com rotação cíclica dos vértices.
    for (ordem, no) in cena.nos.iter().rev().enumerate() {
        let Some(m) = no.malha else { continue };
        obj.push_str(&format!("o parte_obj_{ordem}\n"));
        for (ti, tri) in cena.malhas[m].triangulos.iter().rev().enumerate() {
            if let Some(mat_idx) = tri.material {
                obj.push_str(&format!("usemtl mat_exportado_{mat_idx}\n"));
            }
            // Rotação cíclica que preserva o winding: [1, 2, 0] ou [2, 0, 1].
            let shift = ti % 3;
            for k in 0..3 {
                let p = tri.posicoes[(k + shift) % 3];
                obj.push_str(&format!(
                    "v {:.6} {:.6} {:.6}\n",
                    p[0] + ruído_mm,
                    p[1] - ruído_mm,
                    p[2] + ruído_mm
                ));
            }
            obj.push_str(&format!(
                "f {} {} {}\n",
                prox_vertice,
                prox_vertice + 1,
                prox_vertice + 2
            ));
            prox_vertice += 3;
        }
    }

    (obj.into_bytes(), mtl.into_bytes())
}

#[test]
fn mesma_cadeira_em_glb_e_obj_gera_mesma_impressao_sha256() {
    let cadeira = cena_cadeira_mm(0.0);
    let glb_bytes = escrever_glb(&cadeira).expect("escrever GLB");
    let (obj_bytes, mtl_bytes) = cena_para_obj_e_mtl(&cadeira, 0.0);

    // Bytes completamente diferentes entre GLB e OBJ.
    assert_ne!(glb_bytes, obj_bytes);

    let cena_glb =
        ler_bytes(Formato::Glb, &glb_bytes, &SemRecursos, &Opcoes::default()).expect("ler GLB");
    let recursos_obj = RecursosEmMemoria::novo().com("cadeira.mtl", mtl_bytes);
    let cena_obj =
        ler_bytes(Formato::Obj, &obj_bytes, &recursos_obj, &Opcoes::default()).expect("ler OBJ");

    let imp_glb = impressao_de_geometria(&cena_glb);
    let imp_obj = impressao_de_geometria(&cena_obj);

    assert_eq!(imp_glb.len(), 64);
    assert!(
        imp_glb
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    );
    assert_eq!(imp_glb, imp_obj);
}

#[test]
fn diferenca_de_0_1_mm_em_um_vertice_gera_impressao_diferente() {
    let cadeira_a = cena_cadeira_mm(0.0);
    let cadeira_b = cena_cadeira_mm(0.1);

    let imp_a = impressao_de_geometria(&cadeira_a);
    let imp_b = impressao_de_geometria(&cadeira_b);

    assert_ne!(imp_a, imp_b);
}

#[test]
fn ruido_abaixo_de_0_01_mm_mantem_mesma_impressao() {
    let cadeira = cena_cadeira_mm(0.0);
    let glb_bytes = escrever_glb(&cadeira).expect("escrever GLB");
    let (obj_com_ruido, mtl_bytes) = cena_para_obj_e_mtl(&cadeira, 0.001);

    let cena_glb =
        ler_bytes(Formato::Glb, &glb_bytes, &SemRecursos, &Opcoes::default()).expect("ler GLB");
    let recursos_obj = RecursosEmMemoria::novo().com("cadeira.mtl", mtl_bytes);
    let cena_obj = ler_bytes(
        Formato::Obj,
        &obj_com_ruido,
        &recursos_obj,
        &Opcoes::default(),
    )
    .expect("ler OBJ com ruído");

    assert_eq!(
        impressao_de_geometria(&cena_glb),
        impressao_de_geometria(&cena_obj)
    );
}

#[test]
fn winding_invertido_muda_a_impressao_e_ocultos_sao_ignorados() {
    let mut base = cena_cadeira_mm(0.0);
    let imp_base = impressao_de_geometria(&base);

    // Inverter orientação (winding) de um único triângulo deve mudar a impressão.
    let mut invertida = base.clone();
    invertida.malhas[0].triangulos[0].posicoes.swap(1, 2);
    assert_ne!(imp_base, impressao_de_geometria(&invertida));

    // Adicionar um nó oculto com geometria não deve mudar a impressão.
    let mut com_oculto = base.clone();
    let idx_malha_extra = com_oculto.malhas.len();
    com_oculto.malhas.push(Malha {
        nome: Some("Oculta".into()),
        triangulos: triangulos_caixa(900.0, 0.0, 0.0, 950.0, 50.0, 50.0, Some(0)),
        extras: None,
    });
    let idx_no = com_oculto.nos.len();
    com_oculto.nos.push(importador::cena::No {
        indice_origem: idx_no,
        nome: Some("NoOculto".into()),
        pai: None,
        filhos: vec![],
        matriz_local: IDENTIDADE,
        matriz_global: IDENTIDADE,
        malha: Some(idx_malha_extra),
        extras: Some(json!({ "skp": { "visivel": false } })),
        candidata: None,
        corpos: vec![],
    });
    com_oculto.raizes.push(idx_no);
    assert_eq!(imp_base, impressao_de_geometria(&com_oculto));

    // Trocar -0.0 por +0.0 não muda a impressão.
    base.malhas[0].triangulos[0].posicoes[0] = [-0.0, -0.0001, 0.0];
    assert_eq!(imp_base, impressao_de_geometria(&base));
}

#[test]
fn materiais_por_conteudo_visual_cor_opacidade_vidro_e_bytes_de_textura() {
    let mut cena_a = cena_cadeira_mm(0.0);
    cena_a.texturas.push(Textura {
        nome: Some("tex_a".into()),
        arquivo: Some("a/madeira.png".into()),
        bytes: Some(Arc::from(b"bytes-da-textura-1".as_slice())),
    });
    cena_a.materiais[0].textura_cor_base = Some(0);

    // Mesmo conteúdo visual com nomes de textura/material/nós e extras totalmente diferentes.
    let mut cena_b = cena_a.clone();
    cena_b.texturas[0].nome = Some("outro_nome".into());
    cena_b.texturas[0].arquivo = Some("b/outro_caminho.png".into());
    cena_b.materiais[0].nome = Some("OutroMaterial".into());
    cena_b.materiais[0].extras = Some(json!({ "qualquer": 999 }));
    assert_eq!(
        impressao_de_geometria(&cena_a),
        impressao_de_geometria(&cena_b)
    );

    // Bytes da textura diferentes -> impressão diferente.
    let mut cena_tex_dif = cena_a.clone();
    cena_tex_dif.texturas[0].bytes = Some(Arc::from(b"bytes-da-textura-2".as_slice()));
    assert_ne!(
        impressao_de_geometria(&cena_a),
        impressao_de_geometria(&cena_tex_dif)
    );

    // Flag `vidro` diferente -> impressão diferente.
    let mut cena_vidro = cena_a.clone();
    cena_vidro.materiais[0].vidro = true;
    assert_ne!(
        impressao_de_geometria(&cena_a),
        impressao_de_geometria(&cena_vidro)
    );

    // Opacidade diferente -> impressão diferente.
    let mut cena_opac = cena_a.clone();
    cena_opac.materiais[0].opacidade = 0.5;
    assert_ne!(
        impressao_de_geometria(&cena_a),
        impressao_de_geometria(&cena_opac)
    );
}
