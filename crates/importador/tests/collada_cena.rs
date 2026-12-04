//! A cena do Collada: transformações, instâncias de geometria e de nó, hierarquia.

mod collada_comum;
use collada_comum::*;

use importador::cena::{ErroCena, ProblemaHierarquia};

/// Documento com um painel 600x400x18 (geometria `painel`) e a cena dada.
fn com_painel(cena: &str) -> String {
    documento(
        ASSET_MM,
        &format!(
            "<library_geometries>{}</library_geometries>{}",
            geometria(
                "painel",
                &[([0.0; 3], [600.0, 400.0, 18.0])],
                Primitiva::Triangulos,
                None
            ),
            cena
        ),
    )
}

fn aplicar(m: &[f64; 16], p: [f64; 3]) -> [f64; 3] {
    [
        m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
        m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
        m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
    ]
}

fn ponto_quase(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| quase(a[i], b[i]))
}

#[test]
fn matrix_em_ordem_de_linhas_com_translacao() {
    // Translação (100, 200, 300) na última coluna, como no arquivo (ordem de linhas).
    let xml = com_painel(&cena_com(
        "<node id=\"n\"><matrix>1 0 0 100  0 1 0 200  0 0 1 300  0 0 0 1</matrix>\
         <instance_geometry url=\"#painel\"/></node>",
    ));
    let cena = ler_ok(&xml);
    let no = &cena.nos[0];
    assert!(quase(no.matriz_global[12], 100.0));
    assert!(quase(no.matriz_global[13], 200.0));
    assert!(quase(no.matriz_global[14], 300.0));
    assert!(quase(no.matriz_global[0], 1.0));
    let c = no.candidata.as_ref().unwrap();
    assert!(
        ponto_quase(c.centro, [400.0, 400.0, 309.0]),
        "{:?}",
        c.centro
    );
}

#[test]
fn matrix_com_rotacao_e_escala_nao_e_transposta() {
    // Linhas: x' = 2 y, y' = -3 x (rotação de 90° com escalas diferentes), z' = z.
    let xml = com_painel(&cena_com(
        "<node><matrix>0 2 0 0  -3 0 0 0  0 0 1 0  0 0 0 1</matrix></node>",
    ));
    let cena = ler_ok(&xml);
    let m = &cena.nos[0].matriz_global;
    assert!(ponto_quase(aplicar(m, [1.0, 0.0, 0.0]), [0.0, -3.0, 0.0]));
    assert!(ponto_quase(aplicar(m, [0.0, 1.0, 0.0]), [2.0, 0.0, 0.0]));
}

#[test]
fn matrix_com_ultima_linha_errada_ou_tamanho_errado_da_erro() {
    for matriz in [
        "1 0 0 0  0 1 0 0  0 0 1 0  0 0 1 1",
        "1 0 0 0  0 1 0 0  0 0 1 0  0 0 0 2",
        "1 0 0 0  0 1 0 0  0 0 1 0  0 0 0",
        "1 0 0 0  0 1 0 0  0 0 1 0  0 0 0 1 1",
        "1 0 0 0  0 1 0 0  0 0 1 0  0 0 0 x",
    ] {
        let erro = ler_erro(&documento(
            ASSET_MM,
            &cena_com(&format!("<node><matrix>{matriz}</matrix></node>")),
        ));
        assert!(
            matches!(erro, ErroCollada::DadoInvalido { .. }),
            "{matriz}: {erro:?}"
        );
    }
}

#[test]
fn translate_rotate_scale_sao_compostos_na_ordem_em_que_aparecem() {
    // M = T · R · S: o ponto (1, 0, 0) é escalado por 2 (x), girado 90° em Z e depois
    // transladado: (2, 0, 0) -> (0, 2, 0) -> (100, 202, 0)... com a translação (100, 200, 0).
    let xml = com_painel(&cena_com(
        "<node><translate>100 200 0</translate><rotate>0 0 1 90</rotate>\
         <scale>2 1 1</scale></node>",
    ));
    let cena = ler_ok(&xml);
    let m = &cena.nos[0].matriz_global;
    assert!(ponto_quase(
        aplicar(m, [1.0, 0.0, 0.0]),
        [100.0, 202.0, 0.0]
    ));
    assert!(ponto_quase(aplicar(m, [0.0, 1.0, 0.0]), [99.0, 200.0, 0.0]));
    // Ordem trocada dá outro resultado: S · R · T.
    let xml = com_painel(&cena_com(
        "<node><scale>2 1 1</scale><rotate>0 0 1 90</rotate>\
         <translate>100 200 0</translate></node>",
    ));
    let cena = ler_ok(&xml);
    let m = &cena.nos[0].matriz_global;
    // (1,0,0) -> (101,200,0) -> gira: (-200,101,0) -> escala x: (-400,101,0).
    assert!(ponto_quase(
        aplicar(m, [1.0, 0.0, 0.0]),
        [-400.0, 101.0, 0.0]
    ));
}

#[test]
fn rotate_com_eixo_qualquer_em_graus() {
    // 120° em torno de (1,1,1) leva x em y.
    let xml = com_painel(&cena_com("<node><rotate>5 5 5 120</rotate></node>"));
    let cena = ler_ok(&xml);
    let m = &cena.nos[0].matriz_global;
    assert!(ponto_quase(aplicar(m, [1.0, 0.0, 0.0]), [0.0, 1.0, 0.0]));
}

#[test]
fn rotate_com_eixo_nulo_ou_tamanho_errado_da_erro() {
    for r in ["0 0 0 45", "0 0 1", "0 0 1 45 7", "0 0 1 inf"] {
        let erro = ler_erro(&documento(
            ASSET_MM,
            &cena_com(&format!("<node><rotate>{r}</rotate></node>")),
        ));
        assert!(
            matches!(erro, ErroCollada::DadoInvalido { .. }),
            "{r}: {erro:?}"
        );
    }
}

#[test]
fn lookat_e_skew_dao_recurso_nao_suportado() {
    for (tipo, texto) in [("lookat", "0 0 0 0 0 1 0 1 0"), ("skew", "10 1 0 0 0 1 0")] {
        let erro = ler_erro(&documento(
            ASSET_MM,
            &cena_com(&format!("<node><{tipo}>{texto}</{tipo}></node>")),
        ));
        assert!(
            matches!(erro, ErroCollada::RecursoNaoSuportado { .. }),
            "{tipo}: {erro:?}"
        );
        assert!(erro.to_string().contains(tipo));
    }
}

#[test]
fn instance_controller_da_erro() {
    let erro = ler_erro(&documento(
        ASSET_MM,
        &cena_com("<node><instance_controller url=\"#c\"/></node>"),
    ));
    assert!(
        matches!(erro, ErroCollada::RecursoNaoSuportado { .. }),
        "{erro:?}"
    );
}

#[test]
fn camera_luz_e_extras_sao_ignorados() {
    let xml = com_painel(&cena_com(
        "<node><instance_camera url=\"#cam\"/><instance_light url=\"#luz\"/>\
         <extra><technique profile=\"x\"/></extra><instance_geometry url=\"#painel\"/></node>",
    ));
    let cena = ler_ok(&xml);
    assert_eq!(cena.nos.len(), 1);
    assert!(cena.nos[0].candidata.is_some());
}

#[test]
fn hierarquia_aninhada_compoe_matrizes_e_ordem_de_criacao() {
    let xml = com_painel(&cena_com(
        "<node id=\"a\" name=\"A\"><translate>100 0 0</translate>\
           <node id=\"b\"><translate>0 50 0</translate>\
             <instance_geometry url=\"#painel\"/></node>\
           <node id=\"c\" name=\"C\"/></node>\
         <node name=\"D\"/>",
    ));
    let cena = ler_ok(&xml);
    assert_eq!(cena.nos.len(), 4);
    assert_eq!(cena.raizes, vec![0, 3]);
    let nomes: Vec<_> = cena.nos.iter().map(|n| n.nome.as_deref()).collect();
    assert_eq!(nomes, vec![Some("A"), Some("b"), Some("C"), Some("D")]);
    let indices: Vec<_> = cena.nos.iter().map(|n| n.indice_origem).collect();
    assert_eq!(indices, vec![0, 1, 2, 3]);
    assert_eq!(cena.nos[1].pai, Some(0));
    assert_eq!(cena.nos[0].filhos, vec![1, 2]);
    assert!(quase(cena.nos[1].matriz_global[12], 100.0));
    assert!(quase(cena.nos[1].matriz_global[13], 50.0));
    assert!(quase(cena.nos[1].matriz_local[12], 0.0));
    assert!(cena.nos.iter().all(|n| n.extras.is_none()));
}

#[test]
fn dois_instance_geometry_no_mesmo_no_viram_malha_e_no_filho() {
    let xml = documento(
        ASSET_MM,
        &format!(
            "<library_geometries>{}{}</library_geometries>{}",
            geometria(
                "p1",
                &[([0.0; 3], [600.0, 400.0, 18.0])],
                Primitiva::Triangulos,
                None
            ),
            geometria(
                "p2",
                &[([0.0; 3], [300.0, 200.0, 18.0])],
                Primitiva::Triangulos,
                None
            ),
            cena_com(
                "<node name=\"N\"><translate>10 0 0</translate>\
                 <instance_geometry url=\"#p1\"/><instance_geometry url=\"#p2\"/></node>"
            )
        ),
    );
    let cena = ler_ok(&xml);
    assert_eq!(cena.nos.len(), 2);
    assert_eq!(cena.malhas.len(), 2);
    assert_eq!(cena.nos[0].malha, Some(0));
    assert_eq!(cena.nos[1].malha, Some(1));
    assert_eq!(cena.nos[1].pai, Some(0));
    assert_eq!(cena.nos[1].nome.as_deref(), Some("p2-nome"));
    assert_eq!(cena.nos[1].matriz_local, IDENTIDADE);
    // O nó filho herda a translação do pai.
    assert!(quase(cena.nos[1].matriz_global[12], 10.0));
    let c = cena.nos[1].candidata.as_ref().unwrap();
    assert!(quase(c.comprimento_mm, 300.0));
}

#[test]
fn a_mesma_geometria_instanciada_duas_vezes_usa_a_mesma_malha() {
    let xml = com_painel(&cena_com(
        "<node><translate>0 0 0</translate><instance_geometry url=\"#painel\"/></node>\
         <node><translate>1000 0 0</translate><instance_geometry url=\"#painel\"/></node>",
    ));
    let cena = ler_ok(&xml);
    assert_eq!(cena.malhas.len(), 1);
    assert_eq!(cena.nos[0].malha, cena.nos[1].malha);
    assert!(quase(
        cena.nos[1].candidata.as_ref().unwrap().centro[0],
        1300.0
    ));
}

#[test]
fn instance_geometry_com_referencia_ruim_da_erro() {
    for (url, esperado_externa) in [("#nao-existe", false), ("arq.dae#painel", true), ("", true)] {
        let erro = ler_erro(&com_painel(&cena_com(&format!(
            "<node><instance_geometry url=\"{url}\"/></node>"
        ))));
        if esperado_externa {
            assert!(
                matches!(erro, ErroCollada::ReferenciaExterna { .. }),
                "{url}: {erro:?}"
            );
        } else {
            assert!(
                matches!(erro, ErroCollada::ReferenciaNaoEncontrada { .. }),
                "{url}: {erro:?}"
            );
        }
    }
    let erro = ler_erro(&com_painel(&cena_com("<node><instance_geometry/></node>")));
    assert!(matches!(erro, ErroCollada::DadoInvalido { .. }), "{erro:?}");
}

// ----- instance_node -----

#[test]
fn instance_node_de_library_nodes_copia_o_no_com_a_transformacao() {
    let xml = com_painel(&format!(
        "<library_nodes><node id=\"modulo\" name=\"Modulo\"><translate>0 0 500</translate>\
         <instance_geometry url=\"#painel\"/></node></library_nodes>{}",
        cena_com(
            "<node name=\"A\"><translate>100 0 0</translate><instance_node url=\"#modulo\"/>\
             </node>\
             <node name=\"B\"><translate>0 700 0</translate><instance_node url=\"#modulo\"/>\
             </node>"
        )
    ));
    let cena = ler_ok(&xml);
    assert_eq!(cena.nos.len(), 4);
    let copia_a = &cena.nos[1];
    assert_eq!(copia_a.nome.as_deref(), Some("Modulo"));
    assert_eq!(copia_a.pai, Some(0));
    assert!(quase(copia_a.matriz_global[12], 100.0));
    assert!(quase(copia_a.matriz_global[14], 500.0));
    let copia_b = &cena.nos[3];
    assert!(quase(copia_b.matriz_global[13], 700.0));
    assert!(quase(copia_b.matriz_global[14], 500.0));
    // Os dois usam a mesma malha, e cada um é medido na sua posição.
    assert_eq!(cena.malhas.len(), 1);
    let ca = copia_a.candidata.as_ref().unwrap();
    let cb = copia_b.candidata.as_ref().unwrap();
    assert!(quase(ca.centro[0], 400.0) && quase(ca.centro[2], 509.0));
    assert!(quase(cb.centro[1], 900.0));
}

#[test]
fn instance_node_de_no_da_propria_cena() {
    let xml = com_painel(&cena_com(
        "<node id=\"a\" name=\"A\"><instance_geometry url=\"#painel\"/></node>\
         <node name=\"B\"><translate>0 0 100</translate><instance_node url=\"#a\"/></node>",
    ));
    let cena = ler_ok(&xml);
    assert_eq!(cena.nos.len(), 3);
    assert_eq!(cena.nos[2].nome.as_deref(), Some("A"));
    assert!(quase(cena.nos[2].matriz_global[14], 100.0));
}

#[test]
fn instance_node_em_ciclo_da_erro() {
    // a -> b -> a.
    let xml = documento(
        ASSET_MM,
        &format!(
            "<library_nodes><node id=\"b\"><instance_node url=\"#a\"/></node></library_nodes>{}",
            cena_com("<node id=\"a\"><instance_node url=\"#b\"/></node>")
        ),
    );
    let erro = ler_erro(&xml);
    assert!(
        matches!(
            erro,
            ErroCollada::Cena(ErroCena::HierarquiaInvalida {
                problema: ProblemaHierarquia::Ciclo,
                ..
            })
        ),
        "{erro:?}"
    );
    // Um nó que instancia a si mesmo.
    let xml = documento(
        ASSET_MM,
        &cena_com("<node id=\"a\"><instance_node url=\"#a\"/></node>"),
    );
    assert!(matches!(
        ler_erro(&xml),
        ErroCollada::Cena(ErroCena::HierarquiaInvalida { .. })
    ));
    // Um nó aninhado que instancia o ancestral.
    let xml = documento(
        ASSET_MM,
        &cena_com("<node id=\"a\"><node><instance_node url=\"#a\"/></node></node>"),
    );
    assert!(matches!(
        ler_erro(&xml),
        ErroCollada::Cena(ErroCena::HierarquiaInvalida { .. })
    ));
}

#[test]
fn o_mesmo_no_instanciado_duas_vezes_nao_e_ciclo() {
    let xml = documento(
        ASSET_MM,
        &format!(
            "<library_nodes><node id=\"x\" name=\"X\"/></library_nodes>{}",
            cena_com("<node><instance_node url=\"#x\"/><instance_node url=\"#x\"/></node>")
        ),
    );
    assert_eq!(ler_ok(&xml).nos.len(), 3);
}

#[test]
fn instance_node_com_referencia_ruim_da_erro() {
    let xml = documento(
        ASSET_MM,
        &cena_com("<node><instance_node url=\"#x\"/></node>"),
    );
    assert!(matches!(
        ler_erro(&xml),
        ErroCollada::ReferenciaNaoEncontrada { .. }
    ));
    let xml = documento(
        ASSET_MM,
        &cena_com("<node><instance_node url=\"a.dae#x\"/></node>"),
    );
    assert!(matches!(
        ler_erro(&xml),
        ErroCollada::ReferenciaExterna { .. }
    ));
}

#[test]
fn bomba_de_instance_node_e_cortada_pelo_limite_de_nos() {
    // Cada nível instancia o seguinte 10 vezes: 10^20 cópias se fosse expandido.
    let mut nos = String::from("<library_nodes>");
    for i in 0..20 {
        nos.push_str(&format!("<node id=\"n{i}\">"));
        nos.push_str(&format!("<instance_node url=\"#n{}\"/>", i + 1).repeat(10));
        nos.push_str("</node>");
    }
    nos.push_str("<node id=\"n20\"/></library_nodes>");
    let xml = documento(
        ASSET_MM,
        &format!(
            "{nos}{}",
            cena_com("<node><instance_node url=\"#n0\"/></node>")
        ),
    );
    let opcoes = Opcoes {
        limites: limites(|l| l.max_nos = 1000),
        ..Opcoes::default()
    };
    let erro = ler_com(&xml, &opcoes).unwrap_err();
    assert!(
        matches!(erro, ErroCollada::Cena(ErroCena::LimiteExcedido { .. })),
        "{erro:?}"
    );
}

#[test]
fn cadeia_profunda_de_instance_node_da_erro_de_profundidade() {
    // n0 -> n1 -> ... -> n499: cadeia sem ciclo, mais funda que o limite.
    let mut nos = String::from("<library_nodes>");
    for i in 0..500 {
        nos.push_str(&format!(
            "<node id=\"n{i}\"><instance_node url=\"#n{}\"/></node>",
            i + 1
        ));
    }
    nos.push_str("<node id=\"n500\"/></library_nodes>");
    let xml = documento(
        ASSET_MM,
        &format!(
            "{nos}{}",
            cena_com("<node><instance_node url=\"#n0\"/></node>")
        ),
    );
    let erro = ler_erro(&xml);
    assert!(
        matches!(erro, ErroCollada::Cena(ErroCena::LimiteExcedido { .. })),
        "{erro:?}"
    );
}

#[test]
fn limite_de_nos_vale_para_a_cena_simples() {
    let xml = documento(ASSET_MM, &cena_com(&"<node/>".repeat(11)));
    let opcoes = Opcoes {
        limites: limites(|l| l.max_nos = 10),
        ..Opcoes::default()
    };
    assert!(matches!(
        ler_com(&xml, &opcoes).unwrap_err(),
        ErroCollada::Cena(ErroCena::LimiteExcedido { .. })
    ));
}
