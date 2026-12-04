//! Erros do leitor de Collada: XML, codificação, DTD, raiz e dados do asset.

mod collada_comum;
use collada_comum::*;

use importador::cena::{Eixo, ErroCena};

fn cena_vazia(asset: &str) -> String {
    documento(asset, &cena_com(""))
}

#[test]
fn xml_mal_formado_da_erro_com_posicao() {
    let erro = ler_erro("<COLLADA><asset></COLLADA>");
    match &erro {
        ErroCollada::XmlInvalido(detalhe) => assert!(detalhe.contains("linha 1"), "{detalhe}"),
        outro => panic!("erro inesperado: {outro:?}"),
    }
    assert!(erro.to_string().contains("XML"));
}

#[test]
fn texto_vazio_e_texto_sem_elemento_dao_erro() {
    assert!(matches!(ler_erro(""), ErroCollada::XmlInvalido(_)));
    assert!(matches!(ler_erro("   "), ErroCollada::XmlInvalido(_)));
    assert!(matches!(
        ler_erro("nada de xml"),
        ErroCollada::XmlInvalido(_)
    ));
}

#[test]
fn raiz_diferente_de_collada_da_erro() {
    let erro = ler_erro("<svg xmlns=\"http://www.w3.org/2000/svg\"/>");
    assert_eq!(
        erro,
        ErroCollada::RaizInvalida {
            encontrada: "svg".to_string()
        }
    );
    assert!(erro.to_string().contains("COLLADA"));
}

#[test]
fn raiz_com_prefixo_de_namespace_e_aceita() {
    let xml = "<c:COLLADA xmlns:c=\"http://www.collada.org/2005/11/COLLADASchema\">\
               <c:asset><c:unit meter=\"0.01\"/></c:asset>\
               <c:library_visual_scenes><c:visual_scene id=\"S\"/></c:library_visual_scenes>\
               <c:scene><c:instance_visual_scene url=\"#S\"/></c:scene></c:COLLADA>";
    let cena = ler_ok(xml);
    assert!(quase(cena.mm_por_unidade, 10.0));
}

#[test]
fn dtd_e_recusado() {
    let xml = "<?xml version=\"1.0\"?><!DOCTYPE COLLADA [<!ENTITY a \"x\">]><COLLADA/>";
    let erro = ler_erro(xml);
    assert_eq!(erro, ErroCollada::DtdNaoPermitido);
    assert!(erro.to_string().contains("DTD"));
}

#[test]
fn bomba_de_entidades_e_recusada() {
    let xml = "<?xml version=\"1.0\"?>\n\
        <!DOCTYPE lolz [\n\
        <!ENTITY lol \"lol\">\n\
        <!ENTITY lol2 \"&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;\">\n\
        <!ENTITY lol3 \"&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;\">\n\
        <!ENTITY lol4 \"&lol3;&lol3;&lol3;&lol3;&lol3;&lol3;&lol3;&lol3;&lol3;&lol3;\">\n\
        ]>\n<COLLADA><asset><contributor><authoring_tool>&lol4;</authoring_tool>\
        </contributor></asset></COLLADA>";
    assert_eq!(ler_erro(xml), ErroCollada::DtdNaoPermitido);
}

#[test]
fn utf16_da_erro_de_codificacao() {
    let texto = documento(ASSET_MM, &cena_com(""));
    // UTF-16 little-endian com BOM, e UTF-16 big-endian sem BOM.
    let mut le: Vec<u8> = vec![0xFF, 0xFE];
    le.extend(texto.encode_utf16().flat_map(u16::to_le_bytes));
    let be: Vec<u8> = texto.encode_utf16().flat_map(u16::to_be_bytes).collect();
    for bytes in [le, be] {
        let erro = ler_collada(
            &bytes,
            &importador::recursos::SemRecursos,
            &Opcoes::default(),
        )
        .unwrap_err();
        assert!(
            matches!(erro, ErroCollada::CodificacaoNaoSuportada(_)),
            "{erro:?}"
        );
        assert!(erro.to_string().contains("UTF-8"));
    }
}

#[test]
fn bytes_que_nao_sao_utf8_dao_erro_de_codificacao() {
    let mut bytes = documento(ASSET_MM, &cena_com("")).into_bytes();
    bytes.splice(0..0, [0x20, 0xE9, 0x20]); // `é` em Latin-1, sozinho
    let erro = ler_collada(
        &bytes,
        &importador::recursos::SemRecursos,
        &Opcoes::default(),
    )
    .unwrap_err();
    assert!(
        matches!(erro, ErroCollada::CodificacaoNaoSuportada(_)),
        "{erro:?}"
    );
}

#[test]
fn bom_utf8_e_espacos_antes_do_xml_sao_aceitos() {
    let mut bytes = vec![0xEF, 0xBB, 0xBF, b'\n', b' '];
    bytes.extend(cena_vazia(ASSET_MM).into_bytes());
    let cena = ler_collada(
        &bytes,
        &importador::recursos::SemRecursos,
        &Opcoes::default(),
    )
    .expect("BOM e espaços são aceitos");
    assert_eq!(cena.formato, Formato::Collada);
}

#[test]
fn arquivo_maior_que_o_limite_da_erro() {
    let xml = cena_vazia(ASSET_MM);
    let opcoes = Opcoes {
        limites: limites(|l| l.tamanho_max_bytes = xml.len() - 1),
        ..Opcoes::default()
    };
    let erro = ler_com(&xml, &opcoes).unwrap_err();
    assert!(matches!(
        erro,
        ErroCollada::Cena(ErroCena::LimiteExcedido { .. })
    ));
}

#[test]
fn unidade_em_polegadas_e_eixo_z() {
    let cena = ler_ok(&cena_vazia(
        "<contributor><authoring_tool>SketchUp 2024</authoring_tool></contributor>\
         <unit meter=\"0.0254\" name=\"inch\"/><up_axis>Z_UP</up_axis>",
    ));
    assert!(quase(cena.mm_por_unidade, 25.4));
    assert!(cena.unidade_informada);
    assert_eq!(cena.eixo_para_cima, Eixo::Z);
    assert_eq!(cena.gerador.as_deref(), Some("SketchUp 2024"));
    assert_eq!(cena.formato, Formato::Collada);
}

#[test]
fn eixo_padrao_e_y_e_aceita_x() {
    assert_eq!(ler_ok(&cena_vazia("")).eixo_para_cima, Eixo::Y);
    let cena = ler_ok(&cena_vazia("<up_axis> X_UP </up_axis>"));
    assert_eq!(cena.eixo_para_cima, Eixo::X);
    let erro = ler_erro(&cena_vazia("<up_axis>W_UP</up_axis>"));
    assert!(matches!(erro, ErroCollada::DadoInvalido { .. }), "{erro:?}");
}

#[test]
fn sem_unit_usa_a_unidade_padrao_das_opcoes_e_nao_e_informada() {
    let opcoes = Opcoes {
        mm_por_unidade_padrao: 10.0,
        ..Opcoes::default()
    };
    let cena = ler_com(&cena_vazia(""), &opcoes).unwrap();
    assert!(quase(cena.mm_por_unidade, 10.0));
    assert!(!cena.unidade_informada);
}

#[test]
fn unit_sem_meter_vale_um_metro() {
    let cena = ler_ok(&cena_vazia("<unit name=\"metro\"/>"));
    assert!(quase(cena.mm_por_unidade, 1000.0));
    assert!(cena.unidade_informada);
}

#[test]
fn unidade_invalida_da_erro() {
    for meter in ["0", "-1", "abc", "inf", "NaN", ""] {
        let erro = ler_erro(&cena_vazia(&format!("<unit meter=\"{meter}\"/>")));
        assert!(
            matches!(erro, ErroCollada::DadoInvalido { .. }),
            "meter={meter}: {erro:?}"
        );
    }
}

#[test]
fn sem_cena_visual_da_erro() {
    let erro = ler_erro(&documento(ASSET_MM, ""));
    assert!(matches!(erro, ErroCollada::DadoInvalido { .. }), "{erro:?}");
}

#[test]
fn cena_padrao_e_a_primeira_visual_scene_quando_nao_ha_scene() {
    let xml = documento(
        ASSET_MM,
        "<library_visual_scenes><visual_scene id=\"A\"><node id=\"a\" name=\"A\"/></visual_scene>\
         <visual_scene id=\"B\"/></library_visual_scenes>",
    );
    let cena = ler_ok(&xml);
    assert_eq!(cena.nos.len(), 1);
    assert_eq!(cena.nos[0].nome.as_deref(), Some("A"));
}

#[test]
fn instance_visual_scene_escolhe_a_cena() {
    let xml = documento(
        ASSET_MM,
        "<library_visual_scenes><visual_scene id=\"A\"><node name=\"A\"/></visual_scene>\
         <visual_scene id=\"B\"><node name=\"B\"/></visual_scene></library_visual_scenes>\
         <scene><instance_visual_scene url=\"#B\"/></scene>",
    );
    let cena = ler_ok(&xml);
    assert_eq!(cena.nos.len(), 1);
    assert_eq!(cena.nos[0].nome.as_deref(), Some("B"));
}

#[test]
fn referencia_externa_ou_inexistente_da_cena_da_erro() {
    let externa = documento(
        ASSET_MM,
        "<library_visual_scenes><visual_scene id=\"A\"/></library_visual_scenes>\
         <scene><instance_visual_scene url=\"outro.dae#A\"/></scene>",
    );
    assert!(matches!(
        ler_erro(&externa),
        ErroCollada::ReferenciaExterna { .. }
    ));
    let inexistente = documento(
        ASSET_MM,
        "<library_visual_scenes><visual_scene id=\"A\"/></library_visual_scenes>\
         <scene><instance_visual_scene url=\"#Z\"/></scene>",
    );
    assert!(matches!(
        ler_erro(&inexistente),
        ErroCollada::ReferenciaNaoEncontrada { .. }
    ));
}

#[test]
fn elementos_demasiado_profundos_dao_erro_sem_estourar_a_pilha() {
    let n = 10_000;
    let nos = "<node>".repeat(n) + &"</node>".repeat(n);
    let erro = ler_erro(&documento(ASSET_MM, &cena_com(&nos)));
    assert!(
        matches!(erro, ErroCollada::Cena(ErroCena::LimiteExcedido { .. })),
        "{erro:?}"
    );
}

#[test]
fn profundidade_no_limite_e_aceita() {
    // COLLADA, library_visual_scenes e visual_scene ocupam 3 níveis.
    let n = 200;
    let nos = "<node>".repeat(n) + &"</node>".repeat(n);
    let cena = ler_ok(&documento(ASSET_MM, &cena_com(&nos)));
    assert_eq!(cena.nos.len(), n);
}

#[test]
fn limite_de_nos_do_xml_da_erro() {
    // 4 milhões de nós de XML: um arquivo de elementos vazios.
    let corpo = "<a/>".repeat(4_000_100);
    let erro = ler_erro(&documento(ASSET_MM, &corpo));
    assert!(
        matches!(erro, ErroCollada::Cena(ErroCena::LimiteExcedido { .. })),
        "{erro:?}"
    );
}
