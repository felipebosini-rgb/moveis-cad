//! Geometria do Collada: fontes, acessores e primitivas (triangles, polylist, polygons,
//! tristrips, trifans), medição e erros.

mod collada_comum;
use collada_comum::*;

use importador::cena::ErroCena;

fn conferir_painel(cena: &Cena) {
    assert_eq!(cena.nos.len(), 1);
    assert_eq!(cena.malhas.len(), 1);
    assert_eq!(cena.malhas[0].triangulos.len(), 12);
    let c = cena.nos[0].candidata.as_ref().expect("candidata a chapa");
    assert!(quase(c.comprimento_mm, 600.0), "{c:?}");
    assert!(quase(c.largura_mm, 400.0), "{c:?}");
    assert!(quase(c.espessura_mm, 18.0), "{c:?}");
    assert!(cena.nos[0].corpos.is_empty());
}

#[test]
fn painel_em_triangles() {
    conferir_painel(&ler_ok(&documento_painel(
        600.0,
        400.0,
        18.0,
        Primitiva::Triangulos,
    )));
}

#[test]
fn painel_em_polylist_de_quadrilateros() {
    conferir_painel(&ler_ok(&documento_painel(
        600.0,
        400.0,
        18.0,
        Primitiva::Polylist,
    )));
}

#[test]
fn painel_em_polygons() {
    conferir_painel(&ler_ok(&documento_painel(
        600.0,
        400.0,
        18.0,
        Primitiva::Poligonos,
    )));
}

#[test]
fn nome_da_malha_e_o_da_geometria() {
    let cena = ler_ok(&documento_painel(600.0, 400.0, 18.0, Primitiva::Triangulos));
    assert_eq!(cena.malhas[0].nome.as_deref(), Some("painel-nome"));
    assert_eq!(cena.nos[0].malha, Some(0));
    assert_eq!(cena.nos[0].nome.as_deref(), Some("Painel"));
}

#[test]
fn unidade_em_polegadas_da_a_medidas_em_milimetros() {
    let geom = geometria(
        "g",
        &[(
            [0.0; 3],
            [
                23.622_047_244_094_49,
                15.748_031_496_062_99,
                0.708_661_417_322_834_6,
            ],
        )],
        Primitiva::Triangulos,
        None,
    );
    let xml = documento(
        "<unit meter=\"0.0254\" name=\"inch\"/><up_axis>Z_UP</up_axis>",
        &format!(
            "<library_geometries>{geom}</library_geometries>{}",
            cena_com("<node><instance_geometry url=\"#g\"/></node>")
        ),
    );
    let cena = ler_ok(&xml);
    let c = cena.nos[0].candidata.as_ref().expect("candidata");
    assert!(quase(c.comprimento_mm, 600.0), "{c:?}");
    assert!(quase(c.largura_mm, 400.0), "{c:?}");
    assert!(quase(c.espessura_mm, 18.0), "{c:?}");
}

#[test]
fn offsets_e_inputs_extras_no_p() {
    // Duas entradas (VERTEX no offset 1 e NORMAL no offset 0): o passo do `p` é 2.
    let pos = [
        0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 10.0, 10.0, 0.0, 0.0, 10.0, 0.0,
    ];
    let normais = fonte("g-nor", &[0.0, 0.0, 1.0], 3, &["X", "Y", "Z"]);
    let geom = geometria_livre(
        &pos,
        "<triangles count=\"2\"><input semantic=\"NORMAL\" source=\"#g-nor\" offset=\"0\"/>\
         <input semantic=\"VERTEX\" source=\"#g-vert\" offset=\"1\"/>\
         <p>0 0 0 1 0 2  0 0 0 2 0 3</p></triangles>",
    )
    .replace("<mesh>", &format!("<mesh>{normais}"));
    let cena = ler_ok(&documento_geometria(&geom));
    let t = &cena.malhas[0].triangulos;
    assert_eq!(t.len(), 2);
    assert_eq!(
        t[0].posicoes,
        [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]]
    );
    assert_eq!(
        t[1].posicoes,
        [[0.0, 0.0, 0.0], [10.0, 10.0, 0.0], [0.0, 10.0, 0.0]]
    );
    assert!(quase(area_total(&cena, 0), 100.0));
}

#[test]
fn acessor_com_stride_maior_e_offset() {
    // Cada elemento tem 4 números (x y z e um extra) e o acessor começa no segundo.
    let valores = [
        9.0, // lixo antes do offset
        0.0, 0.0, 0.0, 7.0, //
        10.0, 0.0, 0.0, 7.0, //
        0.0, 10.0, 0.0, 7.0,
    ];
    let fonte_xml = "<source id=\"g-pos\"><float_array id=\"g-arr\" count=\"13\">\
        9 0 0 0 7 10 0 0 7 0 10 0 7</float_array><technique_common>\
        <accessor source=\"#g-arr\" count=\"3\" stride=\"4\" offset=\"1\"/>\
        </technique_common></source>";
    assert_eq!(valores.len(), 13);
    let geom = format!(
        "<geometry id=\"g\"><mesh>{fonte_xml}<vertices id=\"g-vert\">\
         <input semantic=\"POSITION\" source=\"#g-pos\"/></vertices>\
         <triangles count=\"1\">{}<p>0 1 2</p></triangles></mesh></geometry>",
        entrada_vertex()
    );
    let cena = ler_ok(&documento_geometria(&geom));
    assert_eq!(
        cena.malhas[0].triangulos[0].posicoes,
        [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]]
    );
}

#[test]
fn polylist_mistura_triangulos_e_quadrilateros() {
    let pos = [
        0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 10.0, 10.0, 0.0, 0.0, 10.0, 0.0, 20.0, 0.0, 0.0,
    ];
    let geom = geometria_livre(
        &pos,
        &format!(
            "<polylist count=\"2\">{}<vcount>4 3</vcount><p>0 1 2 3 1 4 2</p></polylist>",
            entrada_vertex()
        ),
    );
    let cena = ler_ok(&documento_geometria(&geom));
    assert_eq!(cena.malhas[0].triangulos.len(), 3);
    assert!(quase(area_total(&cena, 0), 100.0 + 50.0));
}

#[test]
fn poligono_concavo_em_l_tem_a_area_certa() {
    // L de 3 quadrados de 10x10.
    let pos = [
        0.0, 0.0, 0.0, 20.0, 0.0, 0.0, 20.0, 10.0, 0.0, 10.0, 10.0, 0.0, 10.0, 20.0, 0.0, 0.0,
        20.0, 0.0,
    ];
    let geom = geometria_livre(
        &pos,
        &format!(
            "<polygons count=\"1\">{}<p>0 1 2 3 4 5</p></polygons>",
            entrada_vertex()
        ),
    );
    let cena = ler_ok(&documento_geometria(&geom));
    assert_eq!(cena.malhas[0].triangulos.len(), 4);
    assert!(quase(area_total(&cena, 0), 300.0));
    assert!(cena.avisos.is_empty());
}

#[test]
fn face_invalida_e_ignorada_com_aviso_agregado() {
    // Quadrilátero com todos os pontos na mesma reta (área nula) e dois triângulos bons.
    let pos = [
        0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 20.0, 0.0, 0.0, 30.0, 0.0, 0.0, 0.0, 10.0, 0.0,
    ];
    let geom = geometria_livre(
        &pos,
        &format!(
            "<polygons count=\"3\">{}<p>0 1 2 3</p><p>0 1 4</p><p>0 1 2 3</p></polygons>",
            entrada_vertex()
        ),
    );
    let cena = ler_ok(&documento_geometria(&geom));
    assert_eq!(cena.malhas[0].triangulos.len(), 1);
    assert_eq!(cena.avisos.len(), 1, "{:?}", cena.avisos);
    assert!(
        cena.avisos[0].contains("2 faces inválidas"),
        "{:?}",
        cena.avisos
    );
}

#[test]
fn tristrips_alternam_o_sentido_dos_triangulos() {
    // Faixa de 4 vértices formando um quadrado 10x10 no plano XY.
    let pos = [
        0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 0.0, 10.0, 0.0, 10.0, 10.0, 0.0,
    ];
    let geom = geometria_livre(
        &pos,
        &format!(
            "<tristrips count=\"1\">{}<p>0 1 2 3</p></tristrips>",
            entrada_vertex()
        ),
    );
    let cena = ler_ok(&documento_geometria(&geom));
    let t = &cena.malhas[0].triangulos;
    assert_eq!(t.len(), 2);
    for tri in t {
        let [a, b, c] = tri.posicoes;
        let z = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        assert!(z > 0.0, "normal para baixo: {tri:?}");
    }
    assert!(quase(area_total(&cena, 0), 100.0));
}

#[test]
fn trifans_e_varias_faixas() {
    let pos = [
        5.0, 5.0, 0.0, 0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 10.0, 10.0, 0.0, 0.0, 10.0, 0.0,
    ];
    let geom = geometria_livre(
        &pos,
        &format!(
            "<trifans count=\"2\">{}<p>0 1 2 3 4 1</p><p>1 2 3</p></trifans>",
            entrada_vertex()
        ),
    );
    let cena = ler_ok(&documento_geometria(&geom));
    // Leque de 6 vértices (4 triângulos) e leque de 3 (1 triângulo).
    assert_eq!(cena.malhas[0].triangulos.len(), 5);
    assert!(quase(area_total(&cena, 0), 100.0 + 50.0));
}

#[test]
fn linhas_sao_ignoradas() {
    let pos = [0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 10.0, 10.0, 0.0];
    let geom = geometria_livre(
        &pos,
        &format!(
            "<lines count=\"1\">{v}<p>0 1</p></lines>\
             <linestrips count=\"1\">{v}<p>0 1 2</p></linestrips>\
             <triangles count=\"1\">{v}<p>0 1 2</p></triangles>",
            v = entrada_vertex()
        ),
    );
    let cena = ler_ok(&documento_geometria(&geom));
    assert_eq!(cena.malhas[0].triangulos.len(), 1);
}

#[test]
fn geometria_so_de_linhas_nao_cria_malha() {
    let pos = [0.0, 0.0, 0.0, 10.0, 0.0, 0.0];
    let geom = geometria_livre(
        &pos,
        &format!("<lines count=\"1\">{}<p>0 1</p></lines>", entrada_vertex()),
    );
    let cena = ler_ok(&documento_geometria(&geom));
    assert!(cena.malhas.is_empty());
    assert_eq!(cena.nos[0].malha, None);
}

#[test]
fn geometrias_de_tipo_nao_lido_sao_ignoradas_com_aviso_agregado() {
    let geoms = "<geometry id=\"a\"><convex_mesh/></geometry>\
                 <geometry id=\"b\"><convex_mesh/></geometry>\
                 <geometry id=\"c\"><brep/></geometry>";
    let xml = documento(
        ASSET_MM,
        &format!(
            "<library_geometries>{geoms}</library_geometries>{}",
            cena_com(
                "<node><instance_geometry url=\"#a\"/><instance_geometry url=\"#b\"/>\
                 <instance_geometry url=\"#c\"/></node>"
            )
        ),
    );
    let cena = ler_ok(&xml);
    assert!(cena.malhas.is_empty());
    assert_eq!(cena.avisos.len(), 2, "{:?}", cena.avisos);
    assert!(
        cena.avisos
            .iter()
            .any(|a| a.contains("2 geometrias") && a.contains("convex_mesh"))
    );
    assert!(
        cena.avisos
            .iter()
            .any(|a| a.contains("1 geometria ") && a.contains("brep"))
    );
}

#[test]
fn um_mesh_com_dois_paineis_vira_dois_corpos_medidos() {
    let geom = geometria(
        "g",
        &[
            ([0.0, 0.0, 0.0], [600.0, 400.0, 18.0]),
            ([0.0, 0.0, 100.0], [600.0, 400.0, 18.0]),
        ],
        Primitiva::Triangulos,
        None,
    );
    let cena = ler_ok(&documento_geometria(&geom));
    let no = &cena.nos[0];
    assert_eq!(no.corpos.len(), 2);
    for corpo in &no.corpos {
        assert_eq!(corpo.triangulos.len(), 12);
        let c = corpo.candidata.as_ref().expect("cada corpo é uma chapa");
        assert!(quase(c.espessura_mm, 18.0));
    }
    assert_eq!(no.corpos[1].triangulos[0], 12);
}

// ----- erros -----

fn erro_de(primitivas: &str) -> ErroCollada {
    let pos = [
        0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 10.0, 10.0, 0.0, 0.0, 10.0, 0.0,
    ];
    ler_erro(&documento_geometria(&geometria_livre(&pos, primitivas)))
}

#[test]
fn indice_fora_do_intervalo_da_erro() {
    let v = entrada_vertex();
    let erro = erro_de(&format!(
        "<triangles count=\"1\">{v}<p>0 1 4</p></triangles>"
    ));
    assert!(
        matches!(
            erro,
            ErroCollada::IndiceForaDoIntervalo {
                indice: 4,
                total: 4,
                ..
            }
        ),
        "{erro:?}"
    );
    let erro = erro_de(&format!(
        "<triangles count=\"1\">{v}<p>0 1 4294967295</p></triangles>"
    ));
    assert!(
        matches!(erro, ErroCollada::IndiceForaDoIntervalo { .. }),
        "{erro:?}"
    );
}

#[test]
fn indice_invalido_no_p_da_erro() {
    let v = entrada_vertex();
    for p in ["0 1 -1", "0 1 x", "0 1 1.5", "0 1 99999999999"] {
        let erro = erro_de(&format!("<triangles count=\"1\">{v}<p>{p}</p></triangles>"));
        assert!(
            matches!(erro, ErroCollada::DadoInvalido { .. }),
            "{p}: {erro:?}"
        );
    }
}

#[test]
fn p_com_tamanho_errado_da_erro() {
    let v = entrada_vertex();
    for p in ["0 1", "0 1 2 3"] {
        let erro = erro_de(&format!("<triangles count=\"1\">{v}<p>{p}</p></triangles>"));
        assert!(
            matches!(erro, ErroCollada::DadoInvalido { .. }),
            "{p}: {erro:?}"
        );
    }
}

#[test]
fn polygons_com_buracos_da_erro() {
    let v = entrada_vertex();
    let erro = erro_de(&format!(
        "<polygons count=\"1\">{v}<ph><p>0 1 2 3</p><h>0 1 2</h></ph></polygons>"
    ));
    assert!(
        matches!(erro, ErroCollada::RecursoNaoSuportado { .. }),
        "{erro:?}"
    );
    assert!(erro.to_string().contains("buracos"));
}

#[test]
fn vcount_invalido_da_erro() {
    let v = entrada_vertex();
    // Soma dos vcount diferente do tamanho do p.
    let erro = erro_de(&format!(
        "<polylist count=\"1\">{v}<vcount>4</vcount><p>0 1 2</p></polylist>"
    ));
    assert!(matches!(erro, ErroCollada::DadoInvalido { .. }), "{erro:?}");
    // Sem vcount.
    let erro = erro_de(&format!("<polylist count=\"1\">{v}<p>0 1 2</p></polylist>"));
    assert!(matches!(erro, ErroCollada::DadoInvalido { .. }), "{erro:?}");
    // vcount gigante: não pode estourar a aritmética nem alocar.
    let erro = erro_de(&format!(
        "<polylist count=\"1\">{v}<vcount>4294967295 4294967295</vcount><p>0 1 2</p></polylist>"
    ));
    assert!(matches!(erro, ErroCollada::DadoInvalido { .. }), "{erro:?}");
}

#[test]
fn tira_leque_e_poligono_com_menos_de_tres_vertices_sao_pulados() {
    let v = entrada_vertex();
    let pos = [
        0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 10.0, 10.0, 0.0, 0.0, 10.0, 0.0,
    ];
    for tipo in ["tristrips", "trifans", "polygons"] {
        let xml = documento_geometria(&geometria_livre(
            &pos,
            &format!("<{tipo} count=\"1\">{v}<p>0 1</p></{tipo}>"),
        ));
        let cena = ler_ok(&xml);
        assert!(cena.malhas.is_empty(), "{tipo}");
        assert!(
            cena.avisos
                .iter()
                .any(|a| a.contains("menos de 3 vértices")),
            "{tipo}: {:?}",
            cena.avisos
        );
    }
}

#[test]
fn primitiva_sem_inputs_ou_sem_vertex_da_erro() {
    let erro = erro_de("<triangles count=\"1\"><p>0 1 2</p></triangles>");
    assert!(matches!(erro, ErroCollada::DadoInvalido { .. }), "{erro:?}");
    let erro = erro_de(
        "<triangles count=\"1\"><input semantic=\"NORMAL\" source=\"#g-pos\" offset=\"0\"/>\
         <p>0 1 2</p></triangles>",
    );
    assert!(matches!(erro, ErroCollada::DadoInvalido { .. }), "{erro:?}");
}

#[test]
fn offset_absurdo_da_erro() {
    let erro = erro_de(
        "<triangles count=\"1\"><input semantic=\"VERTEX\" source=\"#g-vert\" offset=\"4000000000\"/>\
         <p>0 1 2</p></triangles>",
    );
    assert!(matches!(erro, ErroCollada::DadoInvalido { .. }), "{erro:?}");
}

#[test]
fn fonte_ou_vertices_inexistente_ou_externa_da_erro() {
    let erro = erro_de(
        "<triangles count=\"1\"><input semantic=\"VERTEX\" source=\"#nao-existe\" offset=\"0\"/>\
         <p>0 1 2</p></triangles>",
    );
    assert!(
        matches!(erro, ErroCollada::ReferenciaNaoEncontrada { .. }),
        "{erro:?}"
    );
    let erro = erro_de(
        "<triangles count=\"1\"><input semantic=\"VERTEX\" source=\"outro.dae#g-vert\" offset=\"0\"/>\
         <p>0 1 2</p></triangles>",
    );
    assert!(
        matches!(erro, ErroCollada::ReferenciaExterna { .. }),
        "{erro:?}"
    );
}

fn doc_com_fonte(fonte_xml: &str) -> String {
    let geom = format!(
        "<geometry id=\"g\"><mesh>{fonte_xml}<vertices id=\"g-vert\">\
         <input semantic=\"POSITION\" source=\"#g-pos\"/></vertices>\
         <triangles count=\"1\">{}<p>0 1 2</p></triangles></mesh></geometry>",
        entrada_vertex()
    );
    documento_geometria(&geom)
}

fn fonte_com_array(count: &str, numeros: &str, acessor: &str) -> String {
    format!(
        "<source id=\"g-pos\"><float_array id=\"a\" count=\"{count}\">{numeros}</float_array>\
         <technique_common><accessor source=\"#a\" {acessor}/></technique_common></source>"
    )
}

#[test]
fn float_array_curto_ou_com_contagem_errada_da_erro() {
    // Declara 9 e traz 6.
    let erro = ler_erro(&doc_com_fonte(&fonte_com_array(
        "9",
        "0 0 0 1 0 0",
        "count=\"3\" stride=\"3\"",
    )));
    assert!(matches!(erro, ErroCollada::DadoInvalido { .. }), "{erro:?}");
    // Declara 6 e traz 9.
    let erro = ler_erro(&doc_com_fonte(&fonte_com_array(
        "6",
        "0 0 0 1 0 0 0 1 0",
        "count=\"3\" stride=\"3\"",
    )));
    assert!(matches!(erro, ErroCollada::DadoInvalido { .. }), "{erro:?}");
    // Sem count.
    let erro = ler_erro(&doc_com_fonte(
        "<source id=\"g-pos\"><float_array id=\"a\">0 0 0 1 0 0 0 1 0</float_array>\
         <technique_common><accessor source=\"#a\" count=\"3\" stride=\"3\"/>\
         </technique_common></source>",
    ));
    assert!(matches!(erro, ErroCollada::DadoInvalido { .. }), "{erro:?}");
}

#[test]
fn acessor_que_passa_do_fim_ou_com_stride_pequeno_da_erro() {
    let numeros = "0 0 0 1 0 0 0 1 0";
    for acessor in [
        "count=\"4\" stride=\"3\"",
        "count=\"3\" stride=\"3\" offset=\"1\"",
        "count=\"3\" stride=\"2\"",
        "count=\"18446744073709551615\" stride=\"3\"",
        "count=\"3\" stride=\"18446744073709551615\"",
        "count=\"3\" stride=\"0\"",
        "stride=\"3\"",
    ] {
        let erro = ler_erro(&doc_com_fonte(&fonte_com_array("9", numeros, acessor)));
        assert!(
            matches!(erro, ErroCollada::DadoInvalido { .. }),
            "{acessor}: {erro:?}"
        );
    }
}

#[test]
fn numero_invalido_ou_nao_finito_no_float_array_da_erro() {
    for numeros in [
        "0 0 0 1 0 0 0 1 abc",
        "0 0 0 1 0 0 0 1 NaN",
        "0 0 0 1 0 0 0 1 inf",
    ] {
        let erro = ler_erro(&doc_com_fonte(&fonte_com_array(
            "9",
            numeros,
            "count=\"3\" stride=\"3\"",
        )));
        assert!(
            matches!(erro, ErroCollada::DadoInvalido { .. }),
            "{numeros}: {erro:?}"
        );
    }
}

#[test]
fn numeros_com_expoente_e_quebras_de_linha_sao_aceitos() {
    let cena = ler_ok(&doc_com_fonte(&fonte_com_array(
        "9",
        "0 0\n0\t1E1 0 0\r\n 0 1.0e+1 0",
        "count=\"3\" stride=\"3\"",
    )));
    assert_eq!(
        cena.malhas[0].triangulos[0].posicoes,
        [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]]
    );
}

#[test]
fn geometria_sem_mesh_da_erro() {
    let xml = documento(
        ASSET_MM,
        &format!(
            "<library_geometries><geometry id=\"g\"/></library_geometries>{}",
            cena_com("<node><instance_geometry url=\"#g\"/></node>")
        ),
    );
    assert!(matches!(ler_erro(&xml), ErroCollada::DadoInvalido { .. }));
}

#[test]
fn mesh_sem_vertices_ou_sem_position_da_erro() {
    let sem_vertices = "<geometry id=\"g\"><mesh><source id=\"g-pos\"/>\
        <triangles count=\"1\"><input semantic=\"VERTEX\" source=\"#g-vert\" offset=\"0\"/>\
        <p>0 1 2</p></triangles></mesh></geometry>";
    assert!(matches!(
        ler_erro(&documento_geometria(sem_vertices)),
        ErroCollada::ReferenciaNaoEncontrada { .. }
    ));
    let sem_position = "<geometry id=\"g\"><mesh><vertices id=\"g-vert\">\
        <input semantic=\"NORMAL\" source=\"#g-pos\"/></vertices>\
        <triangles count=\"1\"><input semantic=\"VERTEX\" source=\"#g-vert\" offset=\"0\"/>\
        <p>0 1 2</p></triangles></mesh></geometry>";
    assert!(matches!(
        ler_erro(&documento_geometria(sem_position)),
        ErroCollada::DadoInvalido { .. }
    ));
}

#[test]
fn limite_de_triangulos_lidos_da_erro() {
    let xml = documento_painel(600.0, 400.0, 18.0, Primitiva::Triangulos);
    let opcoes = Opcoes {
        limites: limites(|l| l.max_triangulos_lidos = 11),
        ..Opcoes::default()
    };
    let erro = ler_com(&xml, &opcoes).unwrap_err();
    assert!(
        matches!(erro, ErroCollada::Cena(ErroCena::LimiteExcedido { .. })),
        "{erro:?}"
    );
    let opcoes = Opcoes {
        limites: limites(|l| l.max_triangulos_lidos = 12),
        ..Opcoes::default()
    };
    assert!(ler_com(&xml, &opcoes).is_ok());
}

#[test]
fn poligono_gigante_nao_estoura_o_tempo() {
    // Um polígono de 5 mil vértices em círculo: tem de ser triangulado normalmente.
    let n = 5000;
    let mut pos = Vec::new();
    for i in 0..n {
        let a = i as f64 / n as f64 * std::f64::consts::TAU;
        pos.extend([100.0 * a.cos(), 100.0 * a.sin(), 0.0]);
    }
    let p: Vec<String> = (0..n).map(|i| i.to_string()).collect();
    let geom = geometria_livre(
        &pos,
        &format!(
            "<polygons count=\"1\">{}<p>{}</p></polygons>",
            entrada_vertex(),
            p.join(" ")
        ),
    );
    let cena = ler_ok(&documento_geometria(&geom));
    assert_eq!(cena.malhas[0].triangulos.len(), n - 2);
}
