//! O arquivo de perfil (`.axperfil`): ida e volta, a marca de teste, cada recusa e o autoteste da máquina.

mod comum;

use comum::{cadastro_de_maquina, mm};
use fabricacao::arquivo_de_perfil::TAMANHO_MAXIMO;
use fabricacao::maquina::ConfigGcode;
use fabricacao::perfil::{FichaDaMaquina, SituacaoDoTeste};
use fabricacao::{
    ErroDoArquivoDePerfil, Perfil, arquivo_do_perfil, ler_arquivo_de_perfil, perfis_de_fabrica,
};
use serde_json::{Value, json};

fn cortecloud() -> Perfil {
    perfis_de_fabrica()[4].clone()
}

fn perfil_0() -> Perfil {
    perfis_de_fabrica()[0].clone()
}

/// O arquivo da Cortecloud com uma mudança no JSON.
fn json_com(mudar: impl FnOnce(&mut Value)) -> Vec<u8> {
    let texto = arquivo_do_perfil(&cortecloud()).expect("a Cortecloud se salva");
    let mut v: Value = serde_json::from_str(&texto).expect("o arquivo é JSON");
    mudar(&mut v);
    serde_json::to_vec(&v).expect("JSON")
}

/// O erro de uma leitura que devia recusar.
fn erro(bytes: &[u8]) -> ErroDoArquivoDePerfil {
    ler_arquivo_de_perfil(bytes).expect_err("devia recusar o arquivo")
}

fn marca_a_mao() -> Value {
    json!({"texto": "Importou e conferiu o corte", "data": "2026-12-24", "quem": "Ana Souza"})
}

#[test]
fn ida_e_volta_de_todos_os_perfis_de_fabrica() {
    for original in perfis_de_fabrica() {
        let texto = arquivo_do_perfil(&original).expect("o perfil de fábrica se salva");
        let lido = ler_arquivo_de_perfil(texto.as_bytes()).expect("e volta");
        assert_eq!(lido.perfil, original, "{}", original.identificacao.nome);
        assert!(!lido.tinha_marca);
        let com_bom = [b"\xEF\xBB\xBF".as_slice(), texto.as_bytes()].concat();
        let com_bom = ler_arquivo_de_perfil(&com_bom).expect("com a marca de ordem de bytes");
        assert_eq!(com_bom.perfil, original);
    }
}

#[test]
fn o_envelope_e_o_do_contrato() {
    let v: Value = serde_json::from_str(&arquivo_do_perfil(&cortecloud()).unwrap()).unwrap();
    assert_eq!(v["tipo"], "axiordos_perfil");
    assert_eq!(v["versao"], 1);
    assert_eq!(v.as_object().unwrap().len(), 3);
    assert_eq!(v["perfil"]["versao_formato"], 3);
    let v0: Value = serde_json::from_str(&arquivo_do_perfil(&perfil_0()).unwrap()).unwrap();
    assert_eq!(v0["perfil"]["versao_formato"], 1);
}

#[test]
fn a_marca_de_teste_nao_sai_nem_entra() {
    let mut com_marca = cortecloud();
    com_marca.situacao_do_teste = Some(SituacaoDoTeste {
        texto: "Importou e conferiu o corte".to_owned(),
        data: "2026-12-24".to_owned(),
        quem: "Ana Souza".to_owned(),
    });
    let texto = arquivo_do_perfil(&com_marca).expect("sai sem a marca");
    assert!(!texto.contains("Ana Souza"));
    assert!(!texto.contains("situacao_do_teste"));

    // Marca escrita à mão no JSON: não entra, e os pontos de conferir continuam.
    let bytes = json_com(|v| v["perfil"]["situacao_do_teste"] = marca_a_mao());
    let lido = ler_arquivo_de_perfil(&bytes).expect("entra sem a marca");
    assert_eq!(lido.perfil.situacao_do_teste, None);
    assert!(lido.tinha_marca);
    assert_eq!(lido.perfil.conferir_no_destino.len(), 7);

    // Marca estragada: mesmo assim o arquivo entra.
    let bytes = json_com(|v| {
        v["perfil"]["situacao_do_teste"] =
            json!({"texto": "sim", "data": "ontem", "quem": 5, "extra": true})
    });
    let lido = ler_arquivo_de_perfil(&bytes).expect("a marca estragada não recusa o arquivo");
    assert!(lido.tinha_marca);
    assert_eq!(lido.perfil.situacao_do_teste, None);

    // Marca `null` é o mesmo que não ter marca.
    let bytes = json_com(|v| v["perfil"]["situacao_do_teste"] = Value::Null);
    assert!(!ler_arquivo_de_perfil(&bytes).unwrap().tinha_marca);

    // Perfil 0 com marca à mão e versão de formato 3: volta com a versão 1, que é a que ele precisa.
    let mut v0: Value = serde_json::from_str(&arquivo_do_perfil(&perfil_0()).unwrap()).unwrap();
    v0["perfil"]["versao_formato"] = json!(3);
    v0["perfil"]["situacao_do_teste"] = marca_a_mao();
    let lido = ler_arquivo_de_perfil(&serde_json::to_vec(&v0).unwrap()).unwrap();
    assert_eq!(lido.perfil.versao_formato, 1);
    assert!(lido.tinha_marca);
}

#[test]
fn cada_recusa_tem_o_seu_erro() {
    assert!(matches!(erro(b""), ErroDoArquivoDePerfil::Json(_)));
    assert!(matches!(erro(b"{"), ErroDoArquivoDePerfil::Json(_)));
    assert!(matches!(
        erro(&[0xff, 0xfe, 0x7b]),
        ErroDoArquivoDePerfil::Json(_)
    ));

    let sem_tipo = json_com(|v| {
        v.as_object_mut().unwrap().remove("tipo");
    });
    assert_eq!(erro(&sem_tipo), ErroDoArquivoDePerfil::OutroTipo);
    assert_eq!(
        erro(&json_com(|v| v["tipo"] = json!("outro"))),
        ErroDoArquivoDePerfil::OutroTipo
    );
    assert_eq!(
        erro(include_bytes!("dados/maquina-generica.axmaq")),
        ErroDoArquivoDePerfil::DeMaquina
    );

    let sem_versao = json_com(|v| {
        v.as_object_mut().unwrap().remove("versao");
    });
    assert_eq!(erro(&sem_versao), ErroDoArquivoDePerfil::VersaoInvalida);
    for ruim in [json!("1"), json!(0), json!(-1)] {
        assert_eq!(
            erro(&json_com(|v| v["versao"] = ruim.clone())),
            ErroDoArquivoDePerfil::VersaoInvalida,
            "versao {ruim}"
        );
    }
    assert_eq!(
        erro(&json_com(|v| {
            v["versao"] = json!(2);
            v["extra"] = json!(1);
        })),
        ErroDoArquivoDePerfil::VersaoMaisNova
    );
    assert_eq!(
        erro(&json_com(|v| {
            v["perfil"]["versao_formato"] = json!(4);
            v["perfil"]["campo_do_futuro"] = json!(true);
        })),
        ErroDoArquivoDePerfil::VersaoMaisNova
    );
    assert!(matches!(
        erro(&json_com(|v| v["extra"] = json!(1))),
        ErroDoArquivoDePerfil::Json(_)
    ));

    match erro(&json_com(|v| {
        v["perfil"].as_object_mut().unwrap().remove("lista");
    })) {
        ErroDoArquivoDePerfil::Json(motivo) => {
            assert!(motivo.contains("lista"), "{motivo}");
            assert!(!motivo.contains("at line"), "{motivo}");
        }
        outro => panic!("devia ser Json: {outro:?}"),
    }

    assert_eq!(
        erro(&vec![b' '; TAMANHO_MAXIMO + 1]),
        ErroDoArquivoDePerfil::MuitoGrande
    );

    // Aninhamento além do que o leitor aceita: recusa, sem derrubar o programa.
    let no_perfil = format!(
        r#"{{"tipo":"axiordos_perfil","versao":1,"perfil":{}{}}}"#,
        "[".repeat(100_000),
        "]".repeat(100_000)
    );
    assert!(matches!(
        erro(no_perfil.as_bytes()),
        ErroDoArquivoDePerfil::Json(_)
    ));
    let no_tipo = format!(
        r#"{{"tipo":{}{},"versao":1,"perfil":{{}}}}"#,
        "[".repeat(100_000),
        "]".repeat(100_000)
    );
    assert!(matches!(
        erro(no_tipo.as_bytes()),
        ErroDoArquivoDePerfil::Json(_)
    ));

    // Texto do arquivo com quebra de linha: sai sem controle e sem a posição do JSON.
    match erro(&json_com(|v| {
        v["perfil"]["medidas"]["separador_decimal"] = json!("a\nb at line 9");
    })) {
        ErroDoArquivoDePerfil::Json(motivo) => {
            assert!(motivo.contains("a b at line 9"), "{motivo}");
            assert!(!motivo.chars().any(char::is_control), "{motivo}");
            assert!(!motivo.contains(" at line 1"), "{motivo}");
        }
        outro => panic!("devia ser Json: {outro:?}"),
    }
}

#[test]
fn perfil_que_nao_vale_e_recusado_com_os_problemas_de_validar() {
    let bytes = json_com(|v| {
        v["perfil"]["medidas"]["casas_decimais"] = json!(9);
        v["perfil"]["identificacao"]["nome"] = json!("  ");
    });
    match erro(&bytes) {
        ErroDoArquivoDePerfil::Problemas { primeiros, outros } => {
            assert_eq!(outros, 0);
            let campos: Vec<&str> = primeiros.iter().map(|e| e.campo.as_str()).collect();
            assert_eq!(campos.len(), 2, "{campos:?}");
            assert!(campos.contains(&"medidas.casas_decimais"), "{campos:?}");
            assert!(campos.contains(&"identificacao.nome"), "{campos:?}");
        }
        outro => panic!("devia ser Problemas: {outro:?}"),
    }

    let bytes = json_com(|v| {
        let coluna = json!({"campo": "quantidade", "titulo": ""});
        v["perfil"]["lista"]["colunas"] = Value::Array(vec![coluna; 30]);
    });
    match erro(&bytes) {
        ErroDoArquivoDePerfil::Problemas { primeiros, outros } => {
            assert_eq!(primeiros.len(), 20);
            assert_eq!(outros, 10);
        }
        outro => panic!("devia ser Problemas: {outro:?}"),
    }
}

/// O perfil 0 com a máquina de teste, com ou sem o G-code.
fn perfil_com_maquina(com_gcode: bool) -> Perfil {
    let mut perfil = perfil_0();
    let mut maquina = cadastro_de_maquina();
    maquina.gcode = com_gcode.then(ConfigGcode::generico);
    perfil.maquina = Some(maquina);
    perfil
}

fn ficha_com_exemplo(linhas: &[&str]) -> FichaDaMaquina {
    FichaDaMaquina {
        nome: "Máquina de teste".to_owned(),
        fabricante: None,
        modelo: None,
        comando: None,
        observacoes: None,
        exemplo_de_saida: Some(linhas.iter().map(|l| (*l).to_owned()).collect()),
    }
}

#[test]
fn a_maquina_embutida_passa_pelo_autoteste() {
    let base = perfil_com_maquina(true);
    let bytes = arquivo_do_perfil(&base).expect("a máquina de teste passa");
    ler_arquivo_de_perfil(bytes.as_bytes()).expect("e volta");

    let mut com_exemplo_errado = perfil_com_maquina(true);
    com_exemplo_errado.ficha_da_maquina = Some(ficha_com_exemplo(&["G0 X0"]));
    assert!(matches!(
        arquivo_do_perfil(&com_exemplo_errado),
        Err(ErroDoArquivoDePerfil::Maquina(_))
    ));

    let mut diametro_zero = perfil_com_maquina(true);
    diametro_zero.maquina.as_mut().unwrap().ferramentas[0].diametro = mm(0.0);
    match arquivo_do_perfil(&diametro_zero) {
        Err(ErroDoArquivoDePerfil::Problemas { primeiros, .. }) => {
            assert!(
                primeiros
                    .iter()
                    .any(|e| e.campo == "maquina.ferramentas[0].diametro"),
                "{primeiros:?}"
            );
        }
        outro => panic!("devia ser Problemas: {outro:?}"),
    }

    // Sem G-code não há o que testar: aceito pela validação.
    let mut sem_gcode = perfil_com_maquina(false);
    sem_gcode.ficha_da_maquina = Some(ficha_com_exemplo(&["G0 X0"]));
    arquivo_do_perfil(&sem_gcode).expect("sem G-code, vale só a validação");
}

#[test]
fn nao_escreve_o_que_nao_leria() {
    let mut perfil = cortecloud();
    perfil.medidas.casas_decimais = 9;
    match arquivo_do_perfil(&perfil) {
        Err(ErroDoArquivoDePerfil::Problemas { primeiros, .. }) => {
            assert!(
                primeiros
                    .iter()
                    .any(|e| e.campo == "medidas.casas_decimais"),
                "{primeiros:?}"
            );
        }
        outro => panic!("devia ser Problemas: {outro:?}"),
    }
}
