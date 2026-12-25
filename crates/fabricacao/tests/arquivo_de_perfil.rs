//! O arquivo de perfil (`.axperfil`): ida e volta, a marca de teste, cada recusa e o autoteste da máquina.

mod comum;

use comum::{cadastro_de_maquina, mm};
use fabricacao::arquivo_de_perfil::{TAMANHO_MAXIMO, problema_do_nome};
use fabricacao::maquina::{ConfigGcode, UsoDaFresa};
use fabricacao::perfil::{FichaDaMaquina, SituacaoDoTeste};
use fabricacao::{
    ErroDoArquivoDePerfil, Perfil, PerfilDoArquivo, arquivo_do_perfil, ler_arquivo_de_perfil,
    perfis_de_fabrica,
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

/// O perfil lido de um arquivo que devia passar.
fn le(bytes: &[u8]) -> PerfilDoArquivo {
    ler_arquivo_de_perfil(bytes).unwrap_or_else(|e| panic!("devia passar: {e}"))
}

/// Os caracteres que não se veem e que o arquivo não pode trazer (`e_invisivel`).
fn invisiveis() -> Vec<char> {
    let pontos: Vec<u32> = [
        0x00AD, 0x034F, 0x061C, 0x115F, 0x1160, 0x17B4, 0x17B5, 0x2800,
    ]
    .into_iter()
    .chain(0x180B..=0x180F)
    .chain(0x200B..=0x200F)
    .chain(0x202A..=0x202E)
    .chain(0x2060..=0x2069)
    .chain([0x3164, 0xFEFF, 0xFFA0])
    .chain(0xFE00..=0xFE0F)
    .chain(0xFFF0..=0xFFFB)
    .chain(0x1BCA0..=0x1BCA3)
    .chain(0x1D173..=0x1D17A)
    .chain(0xE0000..=0xE0FFF)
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

    // O texto da máquina diz o que mudou no programa, sem o aviso "não seria aceito de volta" (que é do programa).
    let mut com_exemplo_errado = perfil_com_maquina(true);
    com_exemplo_errado.ficha_da_maquina = Some(ficha_com_exemplo(&["G0 X0"]));
    match arquivo_do_perfil(&com_exemplo_errado) {
        Err(ErroDoArquivoDePerfil::Maquina(texto)) => {
            assert!(texto.starts_with("este programa não gera mais"), "{texto}");
            assert!(!texto.contains("não seria aceito de volta"), "{texto}");
        }
        outro => panic!("devia ser Maquina: {outro:?}"),
    }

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

/// Passa sem sobrar campo ignorado: o caso de um campo conhecido escrito à mão com o valor padrão.
fn passa_sem_campos_ignorados(mudar: impl FnOnce(&mut Value)) {
    let lido = le(&json_do(&perfil_0(), mudar));
    assert!(
        lido.campos_ignorados.is_empty(),
        "{:?}",
        lido.campos_ignorados
    );
}

/// Um limite de tamanho não é a causa da recusa: o arquivo passa ou recusa por outro motivo.
fn sem_erro_de_limite(bytes: &[u8], campo: &str) {
    if let Err(ErroDoArquivoDePerfil::Problemas { primeiros, outros }) =
        ler_arquivo_de_perfil(bytes)
    {
        assert!(
            !primeiros.iter().any(|e| e.campo == campo),
            "{primeiros:?} (e mais {outros})"
        );
    }
}

#[test]
fn nome_que_se_passa_por_outro_e_recusado() {
    // Um de cada faixa: todos recusam por invisível, uma mensagem só.
    for c in ['\u{FE0F}', '\u{034F}', '\u{3164}', '\u{E0020}'] {
        let nome = format!("Cortecloud{c}");
        recusa_com(
            &json_com(move |v| v["perfil"]["identificacao"]["nome"] = json!(nome)),
            "identificacao.nome",
            "tem caractere invisível",
        );
    }
    // Espaço que não é o comum: U+00A0 no lugar de um espaço, e dois espaços seguidos.
    recusa_com(
        &json_com(|v| v["perfil"]["identificacao"]["nome"] = json!("CNC de\u{00A0}exemplo")),
        "identificacao.nome",
        "tem espaço repetido ou que não é o comum",
    );
    recusa_com(
        &json_com(|v| v["perfil"]["identificacao"]["nome"] = json!("CNC  de exemplo")),
        "identificacao.nome",
        "tem espaço repetido ou que não é o comum",
    );
    // Acento solto depois da letra.
    recusa_com(
        &json_com(|v| v["perfil"]["identificacao"]["nome"] = json!("Padra\u{0303}o")),
        "identificacao.nome",
        "tem acento separado da letra: escreva o nome de novo",
    );
    // O que já deu controle não dá também o de espaço (o tab é controle e espaço).
    recusa_com(
        &json_com(|v| v["perfil"]["identificacao"]["nome"] = json!("Central\tNorte")),
        "identificacao.nome",
        "tem caractere de controle",
    );
    // Acentuado já pronto e espaço comum passam.
    passa(&json_com(|v| {
        v["perfil"]["identificacao"]["nome"] = json!("Padrão")
    }));
    passa(&json_com(|v| {
        v["perfil"]["identificacao"]["nome"] = json!("Central Norte 2")
    }));
}

#[test]
fn piso_da_altura_segura_e_2_mm() {
    recusa_com(
        &json_do(&perfil_com_maquina(true), |v| {
            v["perfil"]["maquina"]["mesa"]["altura_segura"] = json!(0.015)
        }),
        "maquina.mesa.altura_segura",
        "tem 0.015 mm, e o mínimo é 2 mm",
    );
    recusa_com(
        &json_do(&perfil_com_maquina(true), |v| {
            v["perfil"]["maquina"]["mesa"]["altura_segura"] = json!(1.999)
        }),
        "maquina.mesa.altura_segura",
        "tem 1.999 mm, e o mínimo é 2 mm",
    );
    passa(&json_do(&perfil_com_maquina(true), |v| {
        v["perfil"]["maquina"]["mesa"]["altura_segura"] = json!(2.0)
    }));
    // `Perfil::validar` continua aceitando 0,015: o piso é só do arquivo de fora.
    let mut perfil = perfil_com_maquina(false);
    perfil.maquina.as_mut().expect("máquina").mesa.altura_segura = mm(0.015);
    assert!(perfil.validar().is_empty(), "{:?}", perfil.validar());
}

#[test]
fn campo_que_o_programa_nao_conhece_entra_na_lista() {
    let lido = le(&json_do(&perfil_0(), |v| {
        v["perfil"]["usinagem"]["momento_da_usinagem"] = json!("antes");
        v["perfil"]["lista"]["colunas"][3]["titlo"] = json!("Extra");
    }));
    let mut caminhos = lido.campos_ignorados.clone();
    caminhos.sort();
    assert_eq!(
        caminhos,
        ["lista.colunas[3].titlo", "usinagem.momento_da_usinagem"]
    );

    // Os perfis de fábrica não têm campo sobrando.
    for perfil in perfis_de_fabrica() {
        let bytes = arquivo_do_perfil(&perfil).expect("o perfil de fábrica se salva");
        let lido = le(bytes.as_bytes());
        assert!(
            lido.campos_ignorados.is_empty(),
            "{:?}",
            lido.campos_ignorados
        );
    }
}

#[test]
fn campo_conhecido_com_valor_padrao_nao_e_campo_ignorado() {
    passa_sem_campos_ignorados(|v| v["perfil"]["lista"]["cabecalho"] = json!(true));
    passa_sem_campos_ignorados(|v| v["perfil"]["lista"]["primeiro_lado"] = json!("comprimento"));
    passa_sem_campos_ignorados(|v| v["perfil"]["lista"]["textos"]["chapa_com_veio"] = json!("S"));
    passa_sem_campos_ignorados(|v| v["perfil"]["lista"]["textos"]["chapa_sem_veio"] = json!("N"));
    passa_sem_campos_ignorados(|v| v["perfil"]["lista"]["textos"]["pode_girar"] = json!("S"));
    passa_sem_campos_ignorados(|v| v["perfil"]["lista"]["textos"]["nao_pode_girar"] = json!("N"));
    passa_sem_campos_ignorados(|v| v["perfil"]["lista"]["colunas"][0]["texto"] = json!(null));
    passa_sem_campos_ignorados(|v| v["perfil"]["usinagem"]["alivio_de_canto"] = json!(null));
    passa_sem_campos_ignorados(|v| v["perfil"]["conferir_no_destino"] = json!([]));
    passa_sem_campos_ignorados(|v| v["perfil"]["maquina"] = json!(null));
    passa_sem_campos_ignorados(|v| v["perfil"]["identificacao"]["saidas"]["chapas"] = json!(false));
    passa_sem_campos_ignorados(|v| v["perfil"]["identificacao"]["saidas"]["gcode"] = json!(false));
    // O arranjo livre sem diâmetro é recusado por `validar`; com a fresa de contorno no cadastro, o
    // diâmetro nulo é válido e não se regrava.
    let lido = le(&json_do(&perfil_com_maquina(false), |v| {
        v["perfil"]["plano"]["nesting"] = json!({"diametro_da_fresa": null, "folga": 0.0})
    }));
    assert!(
        lido.campos_ignorados.is_empty(),
        "{:?}",
        lido.campos_ignorados
    );
    passa_sem_campos_ignorados(|v| {
        v["perfil"]["plano"]["nesting"] = json!({"diametro_da_fresa": 10.0, "folga": 0.0})
    });
    passa_sem_campos_ignorados(|v| {
        v["perfil"]["ficha_da_maquina"] = json!({
            "nome": "Máquina de teste",
            "fabricante": null,
            "modelo": null,
            "comando": null,
            "observacoes": null,
            "exemplo_de_saida": null
        })
    });
}

#[test]
fn caminho_do_campo_sai_limpo_e_cortado() {
    let lido = le(&json_do(&perfil_0(), |v| {
        v["perfil"]["usinagem"]["x\u{202E}y"] = json!(1);
    }));
    assert_eq!(lido.campos_ignorados, ["usinagem.x y"]);

    let longo = "a".repeat(100);
    let lido = le(&json_do(&perfil_0(), move |v| {
        v["perfil"]["usinagem"][longo] = json!(1);
    }));
    let caminho = &lido.campos_ignorados[0];
    assert_eq!(caminho.chars().count(), 80, "{caminho}");
    assert!(caminho.ends_with('…'), "{caminho}");
}

#[test]
fn texto_do_arquivo_sai_limpo_nas_mensagens() {
    // Nenhum caractere de controle, de quebra de linha ou invisível na mensagem inteira.
    let limpo = |erro: &ErroDoArquivoDePerfil| {
        let texto = erro.to_string();
        let perigoso = |c: char| {
            c.is_control() || c == '\u{2028}' || c == '\u{2029}' || invisiveis().contains(&c)
        };
        assert!(!texto.chars().any(perigoso), "{texto:?}");
    };

    // Valor de enumeração que o serde recusa e cita de volta.
    for c in ['\u{202E}', '\u{2028}'] {
        let erro = erro(&json_com(move |v| {
            v["perfil"]["medidas"]["separador_decimal"] = json!(format!("ponto{c}"))
        }));
        assert!(matches!(erro, ErroDoArquivoDePerfil::Json(_)), "{erro:?}");
        limpo(&erro);
    }

    // A linha de G-code com quebra e U+202E: a recusa é `Problemas` (a linha não vale em `validar`, antes do
    // autoteste), e a mensagem sai limpa.
    let mut perfil = perfil_com_maquina(true);
    let gcode = perfil.maquina.as_mut().unwrap().gcode.as_mut().unwrap();
    gcode.inicio.push("G1 {a\nb\u{202E}}".to_owned());
    let recusado = arquivo_do_perfil(&perfil).expect_err("a linha não vale");
    assert!(
        matches!(recusado, ErroDoArquivoDePerfil::Problemas { .. }),
        "{recusado:?}"
    );
    limpo(&recusado);
    assert!(
        !recusado.to_string().contains("não seria aceito de volta"),
        "{recusado}"
    );

    // O exemplo da ficha é recusado antes do autoteste, pelos limites: não chega à máquina.
    let bytes = json_do(&perfil_0(), |v| {
        v["perfil"]["ficha_da_maquina"] = json!({
            "nome": "Máquina de teste",
            "exemplo_de_saida": ["G0 X0\u{202E}"]
        })
    });
    recusa_com(
        &bytes,
        "ficha_da_maquina.exemplo_de_saida[0]",
        "tem caractere invisível",
    );
    limpo(&erro(&bytes));
}

#[test]
fn limites_de_ferramentas_usos_e_exemplo() {
    let base: Value =
        serde_json::from_slice(&json_do(&perfil_com_maquina(true), |_| {})).expect("JSON");
    let ferramenta = base["perfil"]["maquina"]["ferramentas"][0].clone();
    let uso = ferramenta["usos"][0].clone();

    recusa_com(
        &json_do(&perfil_com_maquina(true), {
            let ferramenta = ferramenta.clone();
            move |v| v["perfil"]["maquina"]["ferramentas"] = Value::Array(vec![ferramenta; 101])
        }),
        "maquina.ferramentas",
        "tem 101 itens, e o limite é 100",
    );
    recusa_com(
        &json_do(&perfil_com_maquina(true), {
            let uso = uso.clone();
            move |v| v["perfil"]["maquina"]["ferramentas"][0]["usos"] = Value::Array(vec![uso; 5])
        }),
        "maquina.ferramentas[0].usos",
        "tem 5 itens, e o limite é 4",
    );
    recusa_com(
        &json_do(&perfil_com_maquina(true), |v| {
            v["perfil"]["maquina"]["ferramentas"][0]["nome"] = json!("Broca\u{200B}3")
        }),
        "maquina.ferramentas[0].nome",
        "tem caractere invisível",
    );

    // Limite de 100 ferramentas: o limite não recusa; o resto é de `validar` e do autoteste.
    sem_erro_de_limite(
        &json_do(&perfil_com_maquina(true), {
            let ferramenta = ferramenta.clone();
            move |v| v["perfil"]["maquina"]["ferramentas"] = Value::Array(vec![ferramenta; 100])
        }),
        "maquina.ferramentas",
    );

    // Exemplo da ficha: 2000 linhas passam no limite e 2001 não; 300 caracteres passam e 301 não.
    let ficha =
        |linhas: Vec<String>| json!({"nome": "Máquina de teste", "exemplo_de_saida": linhas});
    sem_erro_de_limite(
        &json_do(&perfil_0(), |v| {
            v["perfil"]["ficha_da_maquina"] = ficha(vec!["G0".to_owned(); 2000])
        }),
        "ficha_da_maquina.exemplo_de_saida",
    );
    recusa_com(
        &json_do(&perfil_0(), |v| {
            v["perfil"]["ficha_da_maquina"] = ficha(vec!["G0".to_owned(); 2001])
        }),
        "ficha_da_maquina.exemplo_de_saida",
        "tem 2001 itens, e o limite é 2000",
    );
    sem_erro_de_limite(
        &json_do(&perfil_0(), |v| {
            v["perfil"]["ficha_da_maquina"] = ficha(vec!["G".repeat(300)])
        }),
        "ficha_da_maquina.exemplo_de_saida[0]",
    );
    recusa_com(
        &json_do(&perfil_0(), |v| {
            v["perfil"]["ficha_da_maquina"] = ficha(vec!["G".repeat(301)])
        }),
        "ficha_da_maquina.exemplo_de_saida[0]",
        "tem 301 caracteres, e o limite é 300",
    );
}

#[test]
fn o_que_sai_volta_igual() {
    // Formato 1, com a lista que junta iguais e sem coluna de quantidade: a leitura põe `agrupar_iguais`
    // em falso, então o arquivo que sairia não seria o mesmo perfil.
    let mut v: Value = serde_json::to_value(perfil_0()).expect("JSON");
    v["lista"]["colunas"]
        .as_array_mut()
        .expect("colunas")
        .retain(|c| c["campo"] != "quantidade");
    v["lista"]["agrupar_iguais"] = json!(true);
    v["identificacao"]["saidas"]["lista"] = json!(true);
    let perfil: Perfil = serde_json::from_value(v).expect("perfil");
    assert_eq!(perfil.versao_necessaria(), 1);
    match arquivo_do_perfil(&perfil) {
        Err(ErroDoArquivoDePerfil::Json(_)) => {}
        outro => panic!("devia recusar: {outro:?}"),
    }
    let mut junto_sem_agrupar = perfil.clone();
    junto_sem_agrupar.lista.agrupar_iguais = false;
    arquivo_do_perfil(&junto_sem_agrupar).expect("sem agrupar, volta igual");
}

#[test]
fn avisos_da_maquina_chegam_a_quem_importa() {
    // Os mesmos códigos que o `.axmaq` já avisa (`M98` e `M8`): são avisos, não recusa.
    let mut perfil = perfil_com_maquina(true);
    let gcode = perfil.maquina.as_mut().unwrap().gcode.as_mut().unwrap();
    gcode.inicio.push("M98 P100".to_owned());
    gcode.troca.push("M8".to_owned());
    let bytes = arquivo_do_perfil(&perfil).expect("aviso não recusa");
    let lido = le(bytes.as_bytes());
    assert_eq!(
        lido.avisos_da_maquina.len(),
        2,
        "{:?}",
        lido.avisos_da_maquina
    );
    assert!(lido.avisos_da_maquina[0].contains("M98"));
    assert!(lido.avisos_da_maquina[1].contains("M8"));
}

#[test]
fn marca_de_teste_mal_feita_nao_recusa_o_arquivo() {
    for marca in [json!("sim"), json!({"quem": 5})] {
        let lido = le(&json_do(&perfil_0(), move |v| {
            v["perfil"]["situacao_do_teste"] = marca
        }));
        assert!(lido.tinha_marca);
        assert!(lido.perfil.situacao_do_teste.is_none());
    }
}

#[test]
fn versao_e_perfil_fora_do_formato_sao_recusados() {
    assert!(matches!(
        erro(&json_do(&perfil_0(), |v| {
            v["perfil"]
                .as_object_mut()
                .expect("perfil")
                .remove("versao_formato");
        })),
        ErroDoArquivoDePerfil::VersaoInvalida
    ));
    assert!(matches!(
        erro(&json_do(&perfil_0(), |v| v["perfil"]["versao_formato"] = json!("3"))),
        ErroDoArquivoDePerfil::VersaoInvalida
    ));
    assert!(matches!(
        erro(&json_do(&perfil_0(), |v| v["perfil"]["versao_formato"] = json!(0))),
        ErroDoArquivoDePerfil::VersaoInvalida
    ));
    assert!(matches!(
        erro(&json_do(&perfil_0(), |v| v["perfil"] = json!([]))),
        ErroDoArquivoDePerfil::Json(_)
    ));
    assert!(matches!(
        erro(&json_do(&perfil_0(), |v| v["perfil"] = json!("x"))),
        ErroDoArquivoDePerfil::Json(_)
    ));
}

/// O arquivo de uma máquina de teste (com G-code) com uma mudança no JSON.
fn json_da_maquina(mudar: impl FnOnce(&mut Value)) -> Vec<u8> {
    json_do(&perfil_com_maquina(true), mudar)
}

#[test]
fn campo_da_maquina_que_nao_se_regrava_nao_e_campo_ignorado() {
    // Cada um é lido e não regravado quando vazio ou falso: a leitura não desce na máquina, e não avisa.
    let sem_aviso = |bytes: Vec<u8>| {
        let lido = le(&bytes);
        assert!(
            lido.campos_ignorados.is_empty(),
            "{:?}",
            lido.campos_ignorados
        );
    };
    // Broca (a ferramenta 1 do cadastro) com `usos` vazio.
    sem_aviso(json_da_maquina(|v| {
        v["perfil"]["maquina"]["ferramentas"][1]["usos"] = json!([])
    }));
    // `de_exemplo` falso na máquina.
    sem_aviso(json_da_maquina(|v| {
        v["perfil"]["maquina"]["de_exemplo"] = json!(false)
    }));
    // `troca_so_com_t` falso no G-code.
    sem_aviso(json_da_maquina(|v| {
        v["perfil"]["maquina"]["gcode"]["troca_so_com_t"] = json!(false)
    }));
    // Sem corte e sem G-code: nada a testar, e nenhum aviso.
    sem_aviso(json_do(&perfil_com_maquina(false), |v| {
        v["perfil"]["maquina"]["corte"] = json!(null);
        v["perfil"]["maquina"]["gcode"] = json!(null);
    }));
}

#[test]
fn separador_de_linha_unicode_em_conferir_e_recusado() {
    for c in ['\u{2028}', '\u{2029}'] {
        recusa_com(
            &json_com(move |v| {
                v["perfil"]["conferir_no_destino"][0] = json!(format!("Confira{c}o corte"))
            }),
            "conferir_no_destino[0]",
            "tem caractere de controle",
        );
    }
}

#[test]
fn nome_digitado_segue_as_regras_do_nome_do_arquivo() {
    assert_eq!(
        problema_do_nome("Cortecloud\u{200B}"),
        Some("tem caractere invisível".to_owned())
    );
    assert_eq!(
        problema_do_nome("CNC\u{00A0}de exemplo"),
        Some("tem espaço repetido ou que não é o comum".to_owned())
    );
    assert_eq!(
        problema_do_nome("CNC  de exemplo"),
        Some("tem espaço repetido ou que não é o comum".to_owned())
    );
    assert_eq!(
        problema_do_nome("Padra\u{0303}o"),
        Some("tem acento separado da letra: escreva o nome de novo".to_owned())
    );
    assert_eq!(
        problema_do_nome("Central\u{2028}Norte"),
        Some("tem caractere de controle".to_owned())
    );
    assert_eq!(problema_do_nome("Padrão"), None);
    assert_eq!(problema_do_nome("Central Norte"), None);
}

#[test]
fn emoji_comum_passa_na_observacao_e_no_ponto_de_conferir() {
    // ⚠️ é U+26A0 seguido do seletor de variação U+FE0F: o seletor passa onde o texto é livre.
    passa(&json_do(&perfis_de_fabrica()[3], |v| {
        v["perfil"]["ficha_da_maquina"]["observacoes"] = json!("Atenção \u{26A0}\u{FE0F}");
    }));
    passa(&json_com(|v| {
        v["perfil"]["conferir_no_destino"][0] = json!("Confira \u{26A0}\u{FE0F}");
    }));
    // Num nome, o mesmo seletor continua recusado.
    recusa_com(
        &json_com(|v| v["perfil"]["identificacao"]["nome"] = json!("Cortecloud\u{26A0}\u{FE0F}")),
        "identificacao.nome",
        "tem caractere invisível",
    );
}

#[test]
fn cem_ferramentas_e_quatro_usos_passam() {
    // Posições de 1 a 100 e as quatro operações numa fresa: no limite, o arquivo passa inteiro.
    let mut perfil = perfil_com_maquina(true);
    let maquina = perfil.maquina.as_mut().expect("máquina de teste");
    let modelo = maquina.ferramentas[0].clone();
    maquina.ferramentas = (1..=100)
        .map(|posicao| {
            let mut ferramenta = modelo.clone();
            ferramenta.posicao = posicao;
            ferramenta.nome = format!("Fresa {posicao}");
            ferramenta
        })
        .collect();
    maquina.ferramentas[0].usos = vec![
        UsoDaFresa::Contorno,
        UsoDaFresa::Rasgo,
        UsoDaFresa::Rebaixo,
        UsoDaFresa::Furo,
    ];
    let bytes = arquivo_do_perfil(&perfil).expect("cem ferramentas e quatro usos passam");
    let lido = le(bytes.as_bytes());
    assert_eq!(lido.perfil.maquina.expect("máquina").ferramentas.len(), 100);
}
