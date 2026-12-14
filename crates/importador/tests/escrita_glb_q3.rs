//! Testes de aceite da etapa Q3: escritor GLB compacto e determinístico (`importador::escrita_glb`).

use importador::candidatas::Triangulo;
use importador::cena::{
    Cena, CenaBruta, Eixo, Formato, Malha, Material, NoBruto, Opcoes, Textura, montar,
};
use importador::escrita_glb::escrever_glb;
use importador::gltf::ler_glb;
use std::sync::Arc;

const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

fn cubo_triangulos(
    largura: f64,
    altura: f64,
    profundidade: f64,
    material: Option<usize>,
    com_uv: bool,
) -> Vec<Triangulo> {
    let p = [
        [0.0, 0.0, 0.0],
        [largura, 0.0, 0.0],
        [largura, altura, 0.0],
        [0.0, altura, 0.0],
        [0.0, 0.0, profundidade],
        [largura, 0.0, profundidade],
        [largura, altura, profundidade],
        [0.0, altura, profundidade],
    ];
    let faces = [
        (0, 2, 1),
        (0, 3, 2), // trás
        (4, 5, 6),
        (4, 6, 7), // frente
        (0, 1, 5),
        (0, 5, 4), // baixo
        (3, 7, 6),
        (3, 6, 2), // cima
        (0, 4, 7),
        (0, 7, 3), // esquerda
        (1, 2, 6),
        (1, 6, 5), // direita
    ];
    faces
        .into_iter()
        .map(|(a, b, c)| Triangulo {
            posicoes: [p[a], p[b], p[c]],
            material,
            uvs: if com_uv {
                Some([[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]])
            } else {
                None
            },
            uv_para_veio: true,
        })
        .collect()
}

fn transformar_ponto_mm(m: &[f64; 16], p: [f64; 3], mm_por_unidade: f64) -> [f64; 3] {
    [
        (m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12]) * mm_por_unidade,
        (m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13]) * mm_por_unidade,
        (m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14]) * mm_por_unidade,
    ]
}

fn vertices_ordenados_mm(cena: &Cena, idx_no: usize) -> Vec<[f64; 3]> {
    let no = &cena.nos[idx_no];
    let Some(m_idx) = no.malha else {
        return Vec::new();
    };
    let mut pts = Vec::new();
    for tri in &cena.malhas[m_idx].triangulos {
        for v in tri.posicoes {
            pts.push(transformar_ponto_mm(
                &no.matriz_global,
                v,
                cena.mm_por_unidade,
            ));
        }
    }
    pts.sort_by(|a, b| {
        a[0].total_cmp(&b[0])
            .then_with(|| a[1].total_cmp(&b[1]))
            .then_with(|| a[2].total_cmp(&b[2]))
    });
    pts
}

#[test]
fn ida_e_volta_fixture_exemplo_glb_preserva_nos_materiais_candidatas_e_vertices() {
    let bytes = std::fs::read("tests/dados/exemplo.glb").expect("fixture exemplo.glb");
    let original = ler_glb(&bytes, &Opcoes::default()).expect("ler exemplo.glb");

    let escrito1 = escrever_glb(&original).expect("escrever_glb 1");
    let escrito2 = escrever_glb(&original).expect("escrever_glb 2");
    assert_eq!(
        escrito1, escrito2,
        "escrita GLB deve ser determinística byte a byte"
    );

    let relida = ler_glb(&escrito1, &Opcoes::default()).expect("reler GLB escrito");

    // Mesmos nós na mesma ordem
    assert_eq!(relida.nos.len(), original.nos.len());
    for (i, (orig_no, novo_no)) in original.nos.iter().zip(relida.nos.iter()).enumerate() {
        assert_eq!(novo_no.nome, orig_no.nome, "nome do nó {i}");
        assert_eq!(novo_no.pai, orig_no.pai, "pai do nó {i}");
        assert_eq!(novo_no.filhos, orig_no.filhos, "filhos do nó {i}");
        assert_eq!(
            novo_no.candidata.is_some(),
            orig_no.candidata.is_some(),
            "candidata do nó {i}"
        );
        assert_eq!(
            novo_no.corpos.len(),
            orig_no.corpos.len(),
            "corpos do nó {i}"
        );

        // Cada vértice dentro de 0,01 mm
        let v_orig = vertices_ordenados_mm(&original, i);
        let v_novo = vertices_ordenados_mm(&relida, i);
        assert_eq!(v_novo.len(), v_orig.len(), "contagem de vértices no nó {i}");
        for (a, b) in v_orig.iter().zip(v_novo.iter()) {
            let dist =
                ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
            assert!(
                dist < 0.01,
                "vértice divergiu {dist} mm no nó {i}: antes={a:?} depois={b:?}"
            );
        }
    }

    // Sem ocorrências novas na releitura
    assert!(
        relida.ocorrencias.is_empty(),
        "releitura não deve gerar ocorrências: {:?}",
        relida.ocorrencias
    );
}

#[test]
fn preserva_instancias_nos_vazios_vidro_textura_e_descarta_ocultos_e_sobras() {
    // PNG 1x1 válido mínimo (cabeçalho + IHDR + IDAT + IEND)
    let png_minimo: Arc<[u8]> = Arc::from(vec![
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, b'I', b'H', b'D',
        b'R', 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, b'I', b'D', b'A', b'T', 0x08, 0xD7, 0x63, 0xF8,
        0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00,
        0x00, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82,
    ]);

    let mut matriz_deslocada = IDENTIDADE;
    matriz_deslocada[12] = 800.0; // 800 mm em X

    let bruta = CenaBruta {
        formato: Formato::Obj, // cena em milímetros (mm_por_unidade = 1.0)
        nos: vec![
            NoBruto {
                nome: Some("GrupoVazioVisivel".into()),
                filhos: vec![1, 2, 3],
                matriz_local: IDENTIDADE,
                malha: None,
                extras: Some(serde_json::json!({"skp": {"visivel": true, "etiqueta": "Moveis"}})),
            },
            NoBruto {
                nome: Some("LateralA".into()),
                filhos: Vec::new(),
                matriz_local: IDENTIDADE,
                malha: Some(0), // instância 1 da malha 0
                extras: None,
            },
            NoBruto {
                nome: Some("LateralB".into()),
                filhos: Vec::new(),
                matriz_local: matriz_deslocada,
                malha: Some(0), // instância 2 da malha 0
                extras: None,
            },
            NoBruto {
                nome: Some("OcultoSkp".into()),
                filhos: Vec::new(),
                matriz_local: IDENTIDADE,
                malha: Some(1), // malha só usada por nó oculto -> deve sumir!
                extras: Some(serde_json::json!({"skp": {"visivel": false}})),
            },
        ],
        raizes: vec![0],
        malhas: vec![
            Malha {
                nome: Some("Chapa18mm".into()),
                triangulos: cubo_triangulos(18.0, 700.0, 500.0, Some(0), true),
                extras: None,
            },
            Malha {
                nome: Some("MalhaDoOculto".into()),
                triangulos: cubo_triangulos(50.0, 50.0, 50.0, Some(1), false),
                extras: None,
            },
            Malha {
                nome: Some("MalhaSemUso".into()),
                triangulos: cubo_triangulos(10.0, 10.0, 10.0, Some(1), false),
                extras: None,
            },
        ],
        materiais: vec![
            Material {
                nome: Some("VidroFume".into()),
                cor_base: [0.35, 0.42, 0.48, 1.0],
                textura_cor_base: Some(0),
                opacidade: 0.35,
                vidro: true,
                extras: Some(serde_json::json!({"fornecedor": "Teste"})),
            },
            Material {
                nome: Some("MaterialSemUso".into()),
                cor_base: [1.0, 0.0, 0.0, 1.0],
                textura_cor_base: Some(1),
                opacidade: 1.0,
                vidro: false,
                extras: None,
            },
        ],
        texturas: vec![
            Textura {
                nome: Some("TexUsada".into()),
                arquivo: None,
                bytes: Some(png_minimo.clone()),
            },
            Textura {
                nome: Some("TexSemUso".into()),
                arquivo: None,
                bytes: Some(png_minimo.clone()),
            },
        ],
        mm_por_unidade: 1.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Y,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        gerador: Some("Teste Q3".into()),
        extras: Some(serde_json::json!({"versao_teste": 3})),
    };

    let cena = montar(bruta, &Opcoes::default()).expect("montar cena");
    let glb = escrever_glb(&cena).expect("escrever_glb");
    let relida = ler_glb(&glb, &Opcoes::default()).expect("reler glb");

    // 3 nós visíveis (GrupoVazioVisivel + LateralA + LateralB); OcultoSkp foi descartado!
    assert_eq!(relida.nos.len(), 3);
    assert_eq!(relida.nos[0].nome.as_deref(), Some("GrupoVazioVisivel"));
    assert!(relida.nos[0].malha.is_none());
    assert_eq!(relida.nos[1].nome.as_deref(), Some("LateralA"));
    assert_eq!(relida.nos[2].nome.as_deref(), Some("LateralB"));

    // Instância mantida: LateralA e LateralB apontam para a MESMA malha única!
    assert_eq!(relida.malhas.len(), 1);
    assert_eq!(relida.nos[1].malha, Some(0));
    assert_eq!(relida.nos[2].malha, Some(0));

    // Apenas 1 material e 1 textura gravados (sobras descartadas)
    assert_eq!(relida.materiais.len(), 1);
    assert_eq!(relida.texturas.len(), 1);
    let mat = &relida.materiais[0];
    assert_eq!(mat.nome.as_deref(), Some("VidroFume"));
    assert_eq!(mat.cor_base, [0.35, 0.42, 0.48, 1.0]);
    assert!((mat.opacidade - 0.35).abs() < 1e-12);
    assert!(mat.vidro);
    assert_eq!(mat.textura_cor_base, Some(0));
    assert_eq!(
        relida.texturas[0].bytes.as_deref(),
        Some(png_minimo.as_ref())
    );

    // Extras do nó (incl. skp) preservados
    assert_eq!(
        relida.nos[0].extras,
        Some(serde_json::json!({"skp": {"visivel": true, "etiqueta": "Moveis"}}))
    );

    // Candidatas e posição global em mm (18 x 700 x 500 mm, deslocada 800 mm em X)
    assert!(relida.nos[1].candidata.is_some());
    assert!(relida.nos[2].candidata.is_some());
    let v_orig = vertices_ordenados_mm(&cena, 2);
    let v_novo = vertices_ordenados_mm(&relida, 2);
    for (a, b) in v_orig.iter().zip(v_novo.iter()) {
        let dist = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        assert!(dist < 0.01, "vértice divergiu {dist} mm");
    }

    // Sem luzes ou emissão no JSON gravado (B14)
    let texto_glb = String::from_utf8_lossy(&glb);
    assert!(!texto_glb.contains("KHR_lights_punctual"));
    assert!(!texto_glb.contains("emissiveFactor"));
}

#[test]
fn cena_vazia_grava_e_rele_sem_erro_e_deterministica() {
    let bruta = CenaBruta {
        formato: Formato::Glb,
        nos: Vec::new(),
        raizes: Vec::new(),
        malhas: Vec::new(),
        materiais: Vec::new(),
        texturas: Vec::new(),
        mm_por_unidade: 1000.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Y,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        gerador: None,
        extras: None,
    };
    let cena = montar(bruta, &Opcoes::default()).expect("montar cena vazia");
    let glb1 = escrever_glb(&cena).expect("escrever cena vazia 1");
    let glb2 = escrever_glb(&cena).expect("escrever cena vazia 2");
    assert_eq!(glb1, glb2);
    let relida = ler_glb(&glb1, &Opcoes::default()).expect("reler cena vazia");
    assert!(relida.nos.is_empty());
    assert!(relida.malhas.is_empty());
}

/// PNG 1x1 válido mínimo, usado como textura de cor base nos testes de `uv_para_veio`.
fn png_1x1_para_veio() -> Arc<[u8]> {
    Arc::from(vec![
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, b'I', b'H', b'D',
        b'R', 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, b'I', b'D', b'A', b'T', 0x08, 0xD7, 0x63, 0xF8,
        0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00,
        0x00, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82,
    ])
}

/// Cena de uma malha só, com um material de textura de cor base e os triângulos dados.
fn cena_com_textura_para_veio(triangulos: Vec<Triangulo>) -> Cena {
    let bruta = CenaBruta {
        formato: Formato::Obj,
        nos: vec![NoBruto {
            nome: Some("Lateral".into()),
            filhos: Vec::new(),
            matriz_local: IDENTIDADE,
            malha: Some(0),
            extras: None,
        }],
        raizes: vec![0],
        malhas: vec![Malha {
            nome: Some("Lateral".into()),
            triangulos,
            extras: None,
        }],
        materiais: vec![Material {
            nome: Some("MDF Carvalho".into()),
            cor_base: [1.0, 1.0, 1.0, 1.0],
            textura_cor_base: Some(0),
            opacidade: 1.0,
            vidro: false,
            extras: None,
        }],
        texturas: vec![Textura {
            nome: Some("carvalho".into()),
            arquivo: None,
            bytes: Some(png_1x1_para_veio()),
        }],
        mm_por_unidade: 1.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Z,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        gerador: None,
        extras: None,
    };
    montar(bruta, &Opcoes::default()).expect("montar cena com textura")
}

/// Projeção padrão herdada do .skp (u = x, v = y), marcada como `uv_para_veio = valor`.
fn projecao_padrao(triangulos: &mut [Triangulo], valor: bool) {
    for t in triangulos {
        t.uvs = Some(t.posicoes.map(|p| [p[0] / 1000.0, p[1] / 1000.0]));
        t.uv_para_veio = valor;
    }
}

#[test]
fn uv_para_veio_falso_sobrevive_a_ida_e_volta_glb_e_veio_nao_muda() {
    // Pintura herdada: UV de projeção padrão marcada como "não serve para veio".
    let mut triangulos = cubo_triangulos(720.0, 560.0, 18.0, Some(0), true);
    projecao_padrao(&mut triangulos, false);
    let cena = cena_com_textura_para_veio(triangulos);
    let veio_antes = cena.nos[0].candidata.as_ref().map(|c| c.veio);
    assert!(
        veio_antes.is_some(),
        "a malha deveria ter candidata antes do GLB"
    );

    let glb = escrever_glb(&cena).expect("escrever GLB");
    let relida = ler_glb(&glb, &Opcoes::default()).expect("reler GLB");
    let malha = relida.nos[0].malha.expect("nó com malha");
    let tris = &relida.malhas[malha].triangulos;
    assert!(
        tris.iter().all(|t| t.uvs.is_some() && !t.uv_para_veio),
        "uv_para_veio = false se perdeu na versão limpa"
    );

    let veio_depois = relida.nos[0].candidata.as_ref().map(|c| c.veio);
    assert_eq!(
        veio_antes, veio_depois,
        "o veio da candidata mudou na ida e volta"
    );
    assert!(
        veio_depois.flatten().is_none(),
        "a chapa com pintura herdada não pode ganhar veio pela projeção"
    );
}

#[test]
fn uv_para_veio_e_preservado_triangulo_a_triangulo_na_mesma_malha() {
    let mut triangulos = cubo_triangulos(720.0, 560.0, 18.0, Some(0), true);
    projecao_padrao(&mut triangulos, false);
    let mut com_veio = cubo_triangulos(300.0, 200.0, 18.0, Some(0), true);
    projecao_padrao(&mut com_veio, true);
    triangulos.extend(com_veio);
    let cena = cena_com_textura_para_veio(triangulos);

    let glb = escrever_glb(&cena).expect("escrever GLB");
    let relida = ler_glb(&glb, &Opcoes::default()).expect("reler GLB");
    let malha = relida.nos[0].malha.expect("nó com malha");
    let tris = &relida.malhas[malha].triangulos;
    let sem_veio = tris.iter().filter(|t| !t.uv_para_veio).count();
    let com_veio_lido = tris.iter().filter(|t| t.uv_para_veio).count();
    assert_eq!((sem_veio, com_veio_lido), (12, 12));
}
