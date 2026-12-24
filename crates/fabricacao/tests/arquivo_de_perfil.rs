//! O arquivo de perfil (`.axperfil`): ida e volta, a marca de teste, cada recusa e o autoteste da máquina.

mod comum;

use comum::{cadastro_de_maquina, mm};
use fabricacao::arquivo_de_perfil::TAMANHO_MAXIMO;
use fabricacao::maquina::ConfigGcode;
use fabricacao::perfil::{FichaDaMaquina, SituacaoDoTeste};
use fabricacao::{
    ErroDoArquivoDePerfil, Perfil, arquivo_do_perfil, ler_arquivo_de_perfil, perfis_de_fabrica,
};
use modelo::Face;
use serde_json::{Value, json};

/// O arquivo de um perfil com uma mudança no JSON (o perfil escrito por `arquivo_do_perfil`).
fn json_do(perfil: &Perfil, mudar: impl FnOnce(&mut Value)) -> Vec<u8> {
    let texto = arquivo_do_perfil(perfil).expect("o perfil se salva");
    let mut v: Value = serde_json::from_str(&texto).expect("o arquivo é JSON");
    mudar(&mut v);
    serde_json::to_vec(&v).expect("JSON")
}

/// Passa em tudo, limites inclusive.
fn passa(bytes: &[u8]) {
    ler_arquivo_de_perfil(bytes).unwrap_or_else(|e| panic!("devia passar: {e}"));
}

/// Recusa com um problema só, no campo e com a mensagem dados.
fn recusa_com(bytes: &[u8], campo: &str, mensagem: &str) {
    match erro(bytes) {
        ErroDoArquivoDePerfil::Problemas { primeiros, outros } => {
            assert_eq!(outros, 0, "{primeiros:?}");
            assert_eq!(primeiros.len(), 1, "{primeiros:?}");
            assert_eq!(primeiros[0].campo, campo);
            assert_eq!(primeiros[0].mensagem, mensagem);
        }
        outro => panic!("devia ser Problemas: {outro:?}"),
    }
}

/// Os caracteres que não se veem e que o arquivo não pode trazer (`e_invisivel`).
fn invisiveis() -> Vec<char> {
    let pontos: Vec<u32> = [0x00AD, 0x061C, 0x180E, 0xFEFF]
        .into_iter()
        .chain(0x200B..=0x200F)
        .chain(0x202A..=0x202E)
        .chain(0x2060..=0x2069)
        .collect();
    pontos
        .into_iter()
        .map(|c| char::from_u32(c).expect("ponto de código"))
        .collect()
}

const CAMADAS: [&str; 7] = [
    "furo_face",
    "furo_escareado",
    "furo_borda",
    "rasgo",
    "rebaixo",
    "recorte",
    "contorno",
];

const TEXTOS_DA_LISTA: [&str; 12] = [
    "veio_comprimento",
    "veio_largura",
    "veio_indiferente",
    "tipo_chapa",
    "tipo_fita",
    "tipo_outro",
    "tipo_ferragem",
    "simbolo_fita",
    "chapa_com_veio",
    "chapa_sem_veio",
    "pode_girar",
    "nao_pode_girar",
];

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
    let mut titulo_longo = cortecloud();
    titulo_longo.lista.colunas[0].titulo = "T".repeat(81);
    match arquivo_do_perfil(&titulo_longo) {
        Err(ErroDoArquivoDePerfil::Problemas { primeiros, .. }) => {
            assert!(
                primeiros
                    .iter()
                    .any(|e| e.campo == "lista.colunas[0].titulo"),
                "{primeiros:?}"
            );
        }
        outro => panic!("devia ser Problemas: {outro:?}"),
    }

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

#[test]
fn limites_dos_textos_e_das_listas() {
    // Nome: 80 letras com acento passam (160 bytes, 80 caracteres); 81 não.
    passa(&json_com(|v| {
        v["perfil"]["identificacao"]["nome"] = json!("ç".repeat(80));
    }));
    recusa_com(
        &json_com(|v| v["perfil"]["identificacao"]["nome"] = json!("A".repeat(81))),
        "identificacao.nome",
        "tem 81 caracteres, e o limite é 80",
    );

    passa(&json_com(|v| {
        v["perfil"]["identificacao"]["sistema_codigo_externo"] = json!("S".repeat(80));
    }));
    recusa_com(
        &json_com(|v| {
            v["perfil"]["identificacao"]["sistema_codigo_externo"] = json!("S".repeat(81));
        }),
        "identificacao.sistema_codigo_externo",
        "tem 81 caracteres, e o limite é 80",
    );

    // Lista: 100 colunas passam, com títulos diferentes; a primeira é quantidade, as outras nome.
    let colunas = |n: usize| -> Value {
        Value::Array(
            (0..n)
                .map(|i| {
                    let campo = if i == 0 { "quantidade" } else { "nome" };
                    json!({"campo": campo, "titulo": format!("C{i}")})
                })
                .collect(),
        )
    };
    passa(&json_com(|v| {
        v["perfil"]["lista"]["colunas"] = colunas(100)
    }));
    recusa_com(
        &json_com(|v| v["perfil"]["lista"]["colunas"] = colunas(101)),
        "lista.colunas",
        "tem 101 itens, e o limite é 100",
    );

    passa(&json_com(|v| {
        v["perfil"]["lista"]["colunas"][0]["titulo"] = json!("T".repeat(80));
    }));
    recusa_com(
        &json_com(|v| {
            v["perfil"]["lista"]["colunas"][0]["titulo"] = json!("T".repeat(81));
        }),
        "lista.colunas[0].titulo",
        "tem 81 caracteres, e o limite é 80",
    );

    // Texto de coluna: só a de texto fixo o usa. O índice é o da coluna nova, no fim da lista.
    let i = cortecloud().lista.colunas.len();
    let com_texto = |texto: String| {
        json_com(move |v| {
            v["perfil"]["lista"]["colunas"]
                .as_array_mut()
                .expect("a lista é um array")
                .push(json!({"campo": "texto_fixo", "titulo": "Obs", "texto": texto}));
        })
    };
    passa(&com_texto("x".repeat(300)));
    recusa_com(
        &com_texto("x".repeat(301)),
        &format!("lista.colunas[{i}].texto"),
        "tem 301 caracteres, e o limite é 300",
    );

    // Os doze textos da lista: 80 passam, 81 não, um de cada vez. Os 80 são diferentes entre si, porque
    // `validar` não aceita o mesmo texto para sim e para não (pode girar e não pode girar).
    passa(&json_com(|v| {
        for (i, nome) in TEXTOS_DA_LISTA.iter().enumerate() {
            v["perfil"]["lista"]["textos"][nome] = json!(format!("{i:A<80}"));
        }
    }));
    for nome in TEXTOS_DA_LISTA {
        recusa_com(
            &json_com(|v| v["perfil"]["lista"]["textos"][nome] = json!("T".repeat(81))),
            &format!("lista.textos.{nome}"),
            "tem 81 caracteres, e o limite é 80",
        );
    }

    // Camadas do DXF e código da etiqueta: 100 passam, 101 não. Com DXF R2000, que o `validar` aceita sem
    // o limite de 31 do R12.
    for campo in CAMADAS {
        passa(&json_com(|v| {
            v["perfil"]["usinagem"]["versao_dxf"] = json!("R2000");
            v["perfil"]["usinagem"]["camadas"][campo] = json!("A".repeat(100));
        }));
        recusa_com(
            &json_com(|v| {
                v["perfil"]["usinagem"]["versao_dxf"] = json!("R2000");
                v["perfil"]["usinagem"]["camadas"][campo] = json!("A".repeat(101));
            }),
            &format!("usinagem.camadas.{campo}"),
            "tem 101 caracteres, e o limite é 100",
        );
    }
    passa(&json_com(|v| {
        v["perfil"]["etiquetas"]["conteudo_do_codigo"] = json!("A".repeat(100));
    }));
    recusa_com(
        &json_com(|v| {
            v["perfil"]["etiquetas"]["conteudo_do_codigo"] = json!("A".repeat(101));
        }),
        "etiquetas.conteudo_do_codigo",
        "tem 101 caracteres, e o limite é 100",
    );

    // Brocas e espessuras: 100 itens passam, 101 não.
    let medidas = |n: usize| -> Value {
        Value::Array(
            (1..=n)
                .map(|i| serde_json::to_value(mm(i as f64)).expect("medida"))
                .collect(),
        )
    };
    passa(&json_com(|v| {
        v["perfil"]["usinagem"]["brocas"] = medidas(100)
    }));
    recusa_com(
        &json_com(|v| v["perfil"]["usinagem"]["brocas"] = medidas(101)),
        "usinagem.brocas",
        "tem 101 itens, e o limite é 100",
    );
    passa(&json_com(|v| {
        v["perfil"]["medidas"]["espessuras_aceitas"] = medidas(100);
    }));
    recusa_com(
        &json_com(|v| v["perfil"]["medidas"]["espessuras_aceitas"] = medidas(101)),
        "medidas.espessuras_aceitas",
        "tem 101 itens, e o limite é 100",
    );

    // Faces: as seis passam; a sétima (repetida) não.
    let faces = |extra: bool| -> Value {
        let mut todas = vec![
            Face::Principal,
            Face::Verso,
            Face::C1,
            Face::C2,
            Face::L1,
            Face::L2,
        ];
        if extra {
            todas.push(Face::Principal);
        }
        serde_json::to_value(todas).expect("faces")
    };
    passa(&json_com(|v| {
        v["perfil"]["usinagem"]["faces_usinadas"] = faces(false)
    }));
    recusa_com(
        &json_com(|v| v["perfil"]["usinagem"]["faces_usinadas"] = faces(true)),
        "usinagem.faces_usinadas",
        "tem 7 itens, e o limite é 6",
    );

    // Sobra e alívio, em milímetro: 100 e 25 passam; 100,1 e 25,1 não.
    passa(&json_com(|v| {
        v["perfil"]["medidas"]["sobra_esquadrejar"] = serde_json::to_value(mm(100.0)).expect("mm");
    }));
    recusa_com(
        &json_com(|v| {
            v["perfil"]["medidas"]["sobra_esquadrejar"] =
                serde_json::to_value(mm(100.1)).expect("mm");
        }),
        "medidas.sobra_esquadrejar",
        "tem 100.1 mm, e o limite é 100 mm",
    );
    passa(&json_com(|v| {
        v["perfil"]["usinagem"]["alivio_de_canto"] = serde_json::to_value(mm(25.0)).expect("mm");
    }));
    recusa_com(
        &json_com(|v| {
            v["perfil"]["usinagem"]["alivio_de_canto"] =
                serde_json::to_value(mm(25.1)).expect("mm");
        }),
        "usinagem.alivio_de_canto",
        "tem 25.1 mm, e o limite é 25 mm",
    );

    // Ficha da máquina: o CNC de exemplo, com nome, fabricante, modelo, comando e observações.
    let cnc = || perfis_de_fabrica()[3].clone();
    passa(&json_do(&cnc(), |v| {
        v["perfil"]["ficha_da_maquina"]["observacoes"] = json!("O".repeat(1000));
    }));
    recusa_com(
        &json_do(&cnc(), |v| {
            v["perfil"]["ficha_da_maquina"]["observacoes"] = json!("O".repeat(1001));
        }),
        "ficha_da_maquina.observacoes",
        "tem 1001 caracteres, e o limite é 1000",
    );
    for campo in ["nome", "fabricante", "modelo", "comando"] {
        passa(&json_do(&cnc(), |v| {
            v["perfil"]["ficha_da_maquina"][campo] = json!("F".repeat(80));
        }));
        recusa_com(
            &json_do(&cnc(), |v| {
                v["perfil"]["ficha_da_maquina"][campo] = json!("F".repeat(81));
            }),
            &format!("ficha_da_maquina.{campo}"),
            "tem 81 caracteres, e o limite é 80",
        );
    }
}

#[test]
fn caractere_que_nao_se_ve_e_recusado() {
    recusa_com(
        &json_com(|v| v["perfil"]["lista"]["colunas"][0]["titulo"] = json!("A\tB")),
        "lista.colunas[0].titulo",
        "tem caractere de controle",
    );
    recusa_com(
        &json_com(|v| v["perfil"]["identificacao"]["nome"] = json!("Central\u{2028}Norte")),
        "identificacao.nome",
        "tem caractere de controle",
    );

    // Um de cada caractere invisível, no meio do nome: cada um recusa o arquivo.
    for c in invisiveis() {
        let nome = format!("Cortecloud{c}");
        recusa_com(
            &json_com(move |v| v["perfil"]["identificacao"]["nome"] = json!(nome)),
            "identificacao.nome",
            "tem caractere invisível",
        );
    }
    recusa_com(
        &json_com(|v| v["perfil"]["lista"]["colunas"][0]["titulo"] = json!("A\u{202E}B")),
        "lista.colunas[0].titulo",
        "tem caractere invisível",
    );
    recusa_com(
        &json_com(|v| v["perfil"]["conferir_no_destino"][0] = json!("Confira\u{200B}o corte")),
        "conferir_no_destino[0]",
        "tem caractere invisível",
    );

    // A observação da ficha tem várias linhas: a quebra passa, o controle não.
    passa(&json_do(&perfis_de_fabrica()[3], |v| {
        v["perfil"]["ficha_da_maquina"]["observacoes"] = json!("linha um\nlinha dois");
    }));
    recusa_com(
        &json_do(&perfis_de_fabrica()[3], |v| {
            v["perfil"]["ficha_da_maquina"]["observacoes"] = json!("linha\u{2028}dois");
        }),
        "ficha_da_maquina.observacoes",
        "tem caractere de controle",
    );
}

#[test]
fn lista_enorme_da_um_problema_so() {
    // Títulos iguais: se os limites viessem depois de `validar`, haveria um problema por coluna repetida.
    recusa_com(
        &json_com(|v| {
            v["perfil"]["lista"]["colunas"] =
                Value::Array(vec![json!({"campo": "quantidade", "titulo": "X"}); 5000]);
        }),
        "lista.colunas",
        "tem 5000 itens, e o limite é 100",
    );
}

#[test]
fn os_tetos_nao_valem_para_o_perfil_da_pasta() {
    // Sobra de 150 mm e alívio de 30 mm: o perfil da pasta continua valendo, e só o arquivo o recusa.
    let mut perfil = perfis_de_fabrica()[0].clone();
    perfil.medidas.sobra_esquadrejar = mm(150.0);
    perfil.usinagem.alivio_de_canto = Some(mm(30.0));
    assert!(perfil.validar().is_empty(), "{:?}", perfil.validar());
    match arquivo_do_perfil(&perfil) {
        Err(ErroDoArquivoDePerfil::Problemas { primeiros, outros }) => {
            assert_eq!(outros, 0, "{primeiros:?}");
            let campos: Vec<&str> = primeiros.iter().map(|e| e.campo.as_str()).collect();
            assert_eq!(campos.len(), 2, "{campos:?}");
            assert!(campos.contains(&"medidas.sobra_esquadrejar"), "{campos:?}");
            assert!(campos.contains(&"usinagem.alivio_de_canto"), "{campos:?}");
        }
        outro => panic!("devia ser Problemas: {outro:?}"),
    }
}
