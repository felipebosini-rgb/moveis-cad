//! Conversão entre versões do formato em cadeia (N → N+1), testada com versões de mentira
//! (1000, 1001 e 1002, bem acima das reais, para não colidir com as conversões reais 1 → 2 e
//! 2 → 3, 3 → 4 e 4 → 5, que têm testes próprios no fim deste arquivo e em `formato_v1.rs`,
//! `formato_v2.rs`, `formato_v3.rs` e `formato_v4.rs`).

mod comum;

use std::collections::BTreeMap;

use arquivo::conversao::{CONVERSOES, Conversao, DadosJson, converter_em_cadeia};
use arquivo::*;
use comum::*;
use modelo::VERSAO_FORMATO;
use serde_json::{Value, json};

/// Versões de mentira, acima das reais.
const V1: u32 = 1000;
const V2: u32 = 1001;
const V3: u32 = 1002;

/// Um "arquivo da versão 1000 de mentira": o nome do projeto ficava em `meta.titulo` e os
/// desenhos moravam dentro de `projeto.json`.
fn entradas_antigas() -> Vec<Entrada> {
    let pacote = Pacote {
        manifesto: manifesto_fixo(),
        projeto: projeto_completo(),
        miniatura: None,
        recursos: BTreeMap::new(),
        recursos_corrompidos: Vec::new(),
        laudos: std::collections::BTreeMap::new(),
    };
    let atuais = pacote.para_entradas().unwrap();
    let mut projeto: Value = serde_json::from_slice(&atuais[1].bytes).unwrap();
    let nome = projeto["meta"]
        .as_object_mut()
        .unwrap()
        .remove("nome")
        .unwrap();
    projeto["meta"]["titulo"] = nome;
    let mut desenhos = serde_json::Map::new();
    for e in &atuais {
        if let Some(resto) = e.nome.strip_prefix("desenhos/") {
            let id = resto.trim_end_matches(".json").to_owned();
            desenhos.insert(id, serde_json::from_slice(&e.bytes).unwrap());
        }
    }
    projeto["desenhos"] = Value::Object(desenhos);
    let mut manifesto: Value = serde_json::from_slice(&atuais[0].bytes).unwrap();
    manifesto["versao_formato"] = json!(V1);
    vec![
        Entrada {
            nome: atuais[0].nome.clone(),
            bytes: serde_json::to_vec_pretty(&manifesto).unwrap(),
        },
        Entrada {
            nome: "projeto.json".into(),
            bytes: serde_json::to_vec_pretty(&projeto).unwrap(),
        },
    ]
}

/// 1000 → 1001: `meta.titulo` vira `meta.nome`.
fn de_1_para_2(d: &mut DadosJson) -> Result<(), String> {
    let meta = d
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("sem meta")?;
    let titulo = meta.remove("titulo").ok_or("sem título")?;
    meta.insert("nome".into(), titulo);
    Ok(())
}

/// 1001 → 1002: os desenhos saem de `projeto.json` para entradas próprias.
fn de_2_para_3(d: &mut DadosJson) -> Result<(), String> {
    let desenhos = d
        .projeto
        .as_object_mut()
        .and_then(|p| p.remove("desenhos"))
        .ok_or("sem desenhos")?;
    let Value::Object(mapa) = desenhos else {
        return Err("desenhos não é objeto".into());
    };
    d.desenhos.extend(mapa);
    Ok(())
}

fn falha(_: &mut DadosJson) -> Result<(), String> {
    Err("conversão de mentira falhou".into())
}

const CADEIA: &[Conversao] = &[
    // Fora de ordem de propósito: a cadeia é montada pelo `de`.
    Conversao {
        de: V2,
        converter: de_2_para_3,
    },
    Conversao {
        de: V1,
        converter: de_1_para_2,
    },
];

#[test]
fn lista_real_tem_as_conversoes_de_1_para_2_ate_15_para_16() {
    assert_eq!(VERSAO_FORMATO, 31);
    assert_eq!(CONVERSOES.len(), 30);
    assert_eq!(CONVERSOES[0].de, 1);
    assert_eq!(CONVERSOES[1].de, 2);
    assert_eq!(CONVERSOES[2].de, 3);
    assert_eq!(CONVERSOES[3].de, 4);
    assert_eq!(CONVERSOES[4].de, 5);
    assert_eq!(CONVERSOES[5].de, 6);
    assert_eq!(CONVERSOES[6].de, 7);
    assert_eq!(CONVERSOES[7].de, 8);
    assert_eq!(CONVERSOES[8].de, 9);
    assert_eq!(CONVERSOES[9].de, 10);
    assert_eq!(CONVERSOES[10].de, 11);
    assert_eq!(CONVERSOES[11].de, 12);
    assert_eq!(CONVERSOES[12].de, 13);
    assert_eq!(CONVERSOES[13].de, 14);
    assert_eq!(CONVERSOES[20].de, 21);
    assert_eq!(CONVERSOES[21].de, 22);
    assert_eq!(CONVERSOES[22].de, 23);
    assert_eq!(CONVERSOES[23].de, 24);
    assert_eq!(CONVERSOES[24].de, 25);
    assert_eq!(CONVERSOES[25].de, 26);
    assert_eq!(CONVERSOES[26].de, 27);
    assert_eq!(CONVERSOES[27].de, 28);
    assert_eq!(CONVERSOES[28].de, 29);
    assert_eq!(CONVERSOES[29].de, 30);
    // Uma conversão para cada versão antiga, sem buraco até a atual.
    for versao in 1..VERSAO_FORMATO {
        assert!(
            CONVERSOES.iter().any(|c| c.de == versao),
            "falta a {versao}"
        );
    }
}

#[test]
fn cadeia_de_mentira_converte_antes_do_modelo() {
    let lido =
        Pacote::de_entradas_com_conversoes(entradas_antigas(), &Limites::default(), V3, CADEIA)
            .unwrap();
    assert_eq!(lido.projeto, projeto_completo());
    // O manifesto lido já fala da versão de destino.
    assert_eq!(lido.manifesto.versao_formato, V3);
    assert_eq!(lido.manifesto.id_projeto, manifesto_fixo().id_projeto);
}

#[test]
fn sem_conversao_o_arquivo_antigo_de_mentira_nao_abre() {
    // Prova de que a conversão é que conserta: sem ela o modelo recusa.
    assert!(matches!(
        Pacote::de_entradas_com_conversoes(entradas_antigas(), &Limites::default(), V1, &[]),
        Err(ErroPacote::ProjetoInvalido { .. } | ErroPacote::DesenhoInvalido { .. })
    ));
}

#[test]
fn elo_faltando_na_cadeia() {
    let so_o_primeiro = &CADEIA[1..];
    assert!(matches!(
        Pacote::de_entradas_com_conversoes(
            entradas_antigas(),
            &Limites::default(),
            V3,
            so_o_primeiro
        ),
        Err(ErroPacote::ConversaoAusente { de: V2 })
    ));
}

#[test]
fn conversao_que_falha() {
    let cadeia = [
        Conversao {
            de: V1,
            converter: de_1_para_2,
        },
        Conversao {
            de: V2,
            converter: falha,
        },
    ];
    match Pacote::de_entradas_com_conversoes(entradas_antigas(), &Limites::default(), V3, &cadeia) {
        Err(ErroPacote::ConversaoFalhou { de, motivo }) => {
            assert_eq!(de, V2);
            assert_eq!(motivo, "conversão de mentira falhou");
        }
        outro => panic!("{outro:?}"),
    }
}

#[test]
fn mais_nova_que_o_destino_e_recusada() {
    let erro =
        Pacote::de_entradas_com_conversoes(entradas_antigas(), &Limites::default(), V1 - 1, CADEIA);
    assert!(
        matches!(
            erro,
            Err(ErroPacote::VersaoMaisNova { arquivo, programa })
                if arquivo == V1 && programa == V1 - 1
        ),
        "{erro:?}"
    );
}

#[test]
fn converter_em_cadeia_atualiza_a_versao_a_cada_passo() {
    fn confere_2(d: &mut DadosJson) -> Result<(), String> {
        // Cada conversão recebe o manifesto já na versão de origem dela.
        if d.manifesto["versao_formato"] != json!(2) {
            return Err(format!("versão {}", d.manifesto["versao_formato"]));
        }
        Ok(())
    }
    fn nada(_: &mut DadosJson) -> Result<(), String> {
        Ok(())
    }
    let mut d = DadosJson {
        manifesto: json!({"formato": NOME_FORMATO, "versao_formato": 1}),
        projeto: json!({}),
        desenhos: serde_json::Map::new(),
    };
    let cadeia = [
        Conversao {
            de: 1,
            converter: nada,
        },
        Conversao {
            de: 2,
            converter: confere_2,
        },
    ];
    converter_em_cadeia(&mut d, 1, 3, &cadeia).unwrap();
    assert_eq!(d.manifesto["versao_formato"], json!(3));
    // Já na versão: nada a fazer.
    converter_em_cadeia(&mut d, 3, 3, &[]).unwrap();
}

// ---- A conversão real 1 → 2 ---------------------------------------------------------------

use arquivo::conversao::de_1_para_2 as real_1_para_2;

fn dados_v1(projeto: Value) -> DadosJson {
    DadosJson {
        manifesto: json!({"formato": NOME_FORMATO, "versao_formato": 1}),
        projeto,
        desenhos: serde_json::Map::new(),
    }
}

fn projeto_v1_minimo() -> Value {
    json!({
        "meta": {"nome": "x", "cliente": null, "codigos_externos": {}, "versao_formato": 1},
        "ambientes": {"a1": {"nome": "Sala", "pe_direito": 2600.0, "ordem": 0, "etiquetas": []}},
        "paredes": {"p1": {"ambiente": "a1", "espessura": 100.0}, "p2": {"ambiente": "a1"}},
        "aberturas": {"b1": {"parede": "p1", "posicao": 10.0}},
        "chapas": {},
        "moveis": {}
    })
}

#[test]
fn conversao_real_acrescenta_tabelas_fase_e_nivel() {
    let mut d = dados_v1(projeto_v1_minimo());
    converter_em_cadeia(&mut d, 1, 2, CONVERSOES).unwrap();
    assert_eq!(d.manifesto["versao_formato"], json!(2));
    let p = &d.projeto;
    for tabela in ["niveis", "comodos", "pisos", "forros"] {
        assert_eq!(p[tabela], json!({}), "{tabela}");
    }
    assert_eq!(p["paredes"]["p1"]["fase"], "existente");
    assert_eq!(p["paredes"]["p2"]["fase"], "existente");
    assert_eq!(p["aberturas"]["b1"]["fase"], "existente");
    assert_eq!(p["ambientes"]["a1"]["nivel"], Value::Null);
    assert!(
        p["ambientes"]["a1"]
            .as_object()
            .unwrap()
            .contains_key("nivel")
    );
    // O resto fica como estava.
    assert_eq!(p["paredes"]["p1"]["espessura"], json!(100.0));
    assert_eq!(p["ambientes"]["a1"]["nome"], "Sala");
    assert_eq!(p["chapas"], json!({}));
    assert_eq!(p["meta"]["versao_formato"], json!(2));
}

#[test]
fn conversao_real_falha_com_texto_claro_se_a_forma_nao_e_a_esperada() {
    let casos: Vec<(Value, &str)> = vec![
        (json!([1, 2]), "o projeto não é um objeto JSON"),
        (
            {
                let mut p = projeto_v1_minimo();
                p.as_object_mut().unwrap().remove("meta");
                p
            },
            "\"meta\"",
        ),
        (
            {
                let mut p = projeto_v1_minimo();
                p.as_object_mut().unwrap().remove("paredes");
                p
            },
            "a tabela \"paredes\" não existe",
        ),
        (
            {
                let mut p = projeto_v1_minimo();
                p["aberturas"] = json!([]);
                p
            },
            "a tabela \"aberturas\" não existe ou não é um objeto",
        ),
        (
            {
                let mut p = projeto_v1_minimo();
                p["ambientes"]["a1"] = json!("texto");
                p
            },
            "o objeto a1 da tabela \"ambientes\" não é um objeto",
        ),
        (
            {
                let mut p = projeto_v1_minimo();
                p["pisos"] = json!({});
                p
            },
            "a tabela \"pisos\" já existe",
        ),
    ];
    for (projeto, trecho) in casos {
        let mut d = dados_v1(projeto);
        let antes = d.clone();
        let erro = real_1_para_2(&mut d).unwrap_err();
        assert!(erro.contains(trecho), "esperava {trecho:?} em {erro:?}");
        assert_eq!(
            d, antes,
            "a conversão que falha não deixa o JSON pela metade"
        );
    }
}

#[test]
fn conversao_real_exige_versao_1_no_projeto() {
    // Divergente (7), de outro tipo, ou ausente: manifesto e projeto discordam, sem mexer em nada.
    let mut sem = projeto_v1_minimo();
    sem["meta"]
        .as_object_mut()
        .unwrap()
        .remove("versao_formato");
    for (projeto, trecho) in [
        (
            {
                let mut p = projeto_v1_minimo();
                p["meta"]["versao_formato"] = json!(7);
                p
            },
            "projeto.json diz versão 7",
        ),
        (
            {
                let mut p = projeto_v1_minimo();
                p["meta"]["versao_formato"] = json!(2);
                p
            },
            "projeto.json diz versão 2",
        ),
        (
            {
                let mut p = projeto_v1_minimo();
                p["meta"]["versao_formato"] = json!("1");
                p
            },
            "não tem meta.versao_formato",
        ),
        (sem, "não tem meta.versao_formato"),
    ] {
        let mut d = dados_v1(projeto);
        let antes = d.clone();
        let erro = real_1_para_2(&mut d).unwrap_err();
        assert!(erro.contains("manifesto e projeto discordam"), "{erro}");
        assert!(erro.contains(trecho), "esperava {trecho:?} em {erro:?}");
        assert_eq!(d, antes, "falhou antes de mexer");
    }
}

#[test]
fn pacote_v1_com_projeto_de_outra_versao_e_recusado() {
    let mut entradas = Pacote {
        manifesto: manifesto_fixo(),
        projeto: projeto_completo(),
        miniatura: None,
        recursos: BTreeMap::new(),
        recursos_corrompidos: Vec::new(),
        laudos: std::collections::BTreeMap::new(),
    }
    .para_entradas()
    .unwrap();
    let mut manifesto: Value = serde_json::from_slice(&entradas[0].bytes).unwrap();
    manifesto["versao_formato"] = json!(1);
    entradas[0].bytes = serde_json::to_vec(&manifesto).unwrap();
    let mut projeto: Value = serde_json::from_slice(&entradas[1].bytes).unwrap();
    for tabela in ["niveis", "comodos", "pisos", "forros"] {
        projeto.as_object_mut().unwrap().remove(tabela);
    }
    projeto["meta"]["versao_formato"] = json!(7);
    entradas[1].bytes = serde_json::to_vec(&projeto).unwrap();
    match Pacote::de_entradas(entradas, &Limites::default()) {
        Err(ErroPacote::ConversaoFalhou { de: 1, motivo }) => {
            assert!(motivo.contains("manifesto e projeto discordam"), "{motivo}");
        }
        outro => panic!("esperava ConversaoFalhou, veio {outro:?}"),
    }
}

#[test]
fn conversao_real_que_falha_vira_erro_do_pacote() {
    let mut entradas = Pacote {
        manifesto: manifesto_fixo(),
        projeto: projeto_completo(),
        miniatura: None,
        recursos: BTreeMap::new(),
        recursos_corrompidos: Vec::new(),
        laudos: std::collections::BTreeMap::new(),
    }
    .para_entradas()
    .unwrap();
    // Um "v1" sem a tabela de paredes.
    let mut manifesto: Value = serde_json::from_slice(&entradas[0].bytes).unwrap();
    manifesto["versao_formato"] = json!(1);
    entradas[0].bytes = serde_json::to_vec(&manifesto).unwrap();
    let mut projeto: Value = serde_json::from_slice(&entradas[1].bytes).unwrap();
    for tabela in ["paredes", "niveis", "comodos", "pisos", "forros"] {
        projeto.as_object_mut().unwrap().remove(tabela);
    }
    projeto["meta"]["versao_formato"] = json!(1);
    entradas[1].bytes = serde_json::to_vec(&projeto).unwrap();
    match Pacote::de_entradas(entradas, &Limites::default()) {
        Err(ErroPacote::ConversaoFalhou { de: 1, motivo }) => {
            assert!(motivo.contains("paredes"), "{motivo}");
        }
        outro => panic!("{outro:?}"),
    }
}

// ---- A conversão real 2 → 3 ---------------------------------------------------------------

use arquivo::conversao::de_2_para_3 as real_2_para_3;

fn dados_v2(desenhos: Value) -> DadosJson {
    DadosJson {
        manifesto: json!({"formato": NOME_FORMATO, "versao_formato": 2}),
        projeto: json!({"meta": {"nome": "x", "versao_formato": 2}}),
        desenhos: desenhos.as_object().unwrap().clone(),
    }
}

fn desenho_v2(conteudo: Value) -> Value {
    json!({"dono": {"tipo": "projeto"}, "nome": "d", "conteudo": conteudo})
}

#[test]
fn conversao_real_2_para_3_troca_conteudo_por_documento() {
    let mut d = dados_v2(json!({
        "a": desenho_v2(json!("")),
        "b": desenho_v2(json!("{\"reservado\":true}")),
        "c": desenho_v2(json!("texto com acentuação: ção")),
    }));
    converter_em_cadeia(&mut d, 2, 3, CONVERSOES).unwrap();
    assert_eq!(d.manifesto["versao_formato"], json!(3));
    assert_eq!(d.projeto["meta"]["versao_formato"], json!(3));
    assert_eq!(d.desenhos["a"]["documento"], json!({}));
    assert_eq!(
        d.desenhos["b"]["documento"],
        json!({"legado_texto": "{\"reservado\":true}"})
    );
    assert_eq!(
        d.desenhos["c"]["documento"],
        json!({"legado_texto": "texto com acentuação: ção"})
    );
    // O `documento` com o texto guardado abre como um documento novo mais o texto.
    let doc: modelo::Documento2D =
        serde_json::from_value(d.desenhos["b"]["documento"].clone()).unwrap();
    assert_eq!(doc.legado_texto.as_deref(), Some("{\"reservado\":true}"));
    assert_eq!(doc.camadas, modelo::Documento2D::novo().camadas);
    for desenho in d.desenhos.values() {
        assert!(desenho.get("conteudo").is_none());
        // O resto do desenho fica como estava.
        assert_eq!(desenho["nome"], "d");
        assert_eq!(desenho["dono"], json!({"tipo": "projeto"}));
    }
}

#[test]
fn conversao_real_2_para_3_sem_desenhos_so_sobe_a_versao() {
    let mut d = dados_v2(json!({}));
    real_2_para_3(&mut d).unwrap();
    assert_eq!(d.projeto["meta"]["versao_formato"], json!(3));
    assert!(d.desenhos.is_empty());
}

#[test]
fn conversao_real_2_para_3_falha_sem_deixar_o_json_pela_metade() {
    let casos: Vec<(DadosJson, &str)> = vec![
        (
            dados_v2(json!({"a": desenho_v2(json!("")), "b": json!([])})),
            "o desenho b não é um objeto",
        ),
        (
            dados_v2(json!({"a": desenho_v2(json!("")), "b": desenho_v2(json!(7))})),
            "o conteudo do desenho b não é texto",
        ),
        (
            dados_v2(json!({"a": desenho_v2(json!("")), "b": json!({"nome": "x"})})),
            "o desenho b não tem conteudo",
        ),
        (
            dados_v2(json!({"a": desenho_v2(json!("")), "b": {"conteudo": "", "documento": {}}})),
            "o desenho b já tem documento",
        ),
        (
            {
                let mut d = dados_v2(json!({}));
                d.projeto = json!({"meta": {"versao_formato": 1}});
                d
            },
            "projeto.json diz versão 1",
        ),
        (
            {
                let mut d = dados_v2(json!({}));
                d.projeto = json!({"meta": {"nome": "x"}});
                d
            },
            "não tem meta.versao_formato",
        ),
        (
            {
                let mut d = dados_v2(json!({}));
                d.projeto = json!({});
                d
            },
            "\"meta\"",
        ),
    ];
    for (mut dados, trecho) in casos {
        let antes = dados.clone();
        let erro = real_2_para_3(&mut dados).unwrap_err();
        assert!(erro.contains(trecho), "esperava {trecho:?} em {erro:?}");
        assert_eq!(dados, antes, "a conversão que falha não mexe em nada");
    }
}

/// Um pacote que o manifesto diz ser da versão 2 mas cujo projeto diz outra é recusado pela
/// conversão 2 → 3 (a cadeia não adivinha qual dos dois está certo).
#[test]
fn pacote_v2_com_projeto_de_outra_versao_e_recusado() {
    let mut entradas = Pacote {
        manifesto: manifesto_fixo(),
        projeto: projeto_completo(),
        miniatura: None,
        recursos: BTreeMap::new(),
        recursos_corrompidos: Vec::new(),
        laudos: std::collections::BTreeMap::new(),
    }
    .para_entradas()
    .unwrap();
    let mut manifesto: Value = serde_json::from_slice(&entradas[0].bytes).unwrap();
    manifesto["versao_formato"] = json!(2);
    entradas[0].bytes = serde_json::to_vec(&manifesto).unwrap();
    // O projeto continua dizendo 3 em `meta.versao_formato`.
    match Pacote::de_entradas(entradas, &Limites::default()) {
        Err(ErroPacote::ConversaoFalhou { de: 2, motivo }) => {
            assert!(motivo.contains("manifesto e projeto discordam"), "{motivo}");
        }
        outro => panic!("esperava ConversaoFalhou, veio {outro:?}"),
    }
}

// ---- A conversão real 3 → 4 ---------------------------------------------------------------

use arquivo::conversao::de_3_para_4 as real_3_para_4;

fn dados_v3() -> DadosJson {
    DadosJson {
        manifesto: json!({"formato": NOME_FORMATO, "versao_formato": 3}),
        projeto: json!({"meta": {"nome": "x", "versao_formato": 3}, "paredes": {}, "moveis": {}}),
        desenhos: json!({"a": {"dono": {"tipo": "projeto"}, "nome": "d", "documento": {}}})
            .as_object()
            .unwrap()
            .clone(),
    }
}

#[test]
fn conversao_real_3_para_4_acrescenta_as_tabelas_e_so_isso() {
    let original = dados_v3();
    let mut d = original.clone();
    converter_em_cadeia(&mut d, 3, 4, CONVERSOES).unwrap();
    assert_eq!(d.manifesto["versao_formato"], json!(4));
    assert_eq!(d.projeto["meta"]["versao_formato"], json!(4));
    assert_eq!(d.projeto["vistas"], json!({}));
    assert_eq!(d.projeto["pranchas"], json!({}));
    // O resto fica como estava: desenhos, tabelas, campos do meta.
    assert_eq!(d.desenhos, original.desenhos);
    assert_eq!(d.projeto["paredes"], original.projeto["paredes"]);
    assert_eq!(d.projeto["meta"]["nome"], json!("x"));
    // Depois da conversão, não há mais o que converter: 4 → 4 não faz nada.
    let antes = d.clone();
    converter_em_cadeia(&mut d, 4, 4, CONVERSOES).unwrap();
    assert_eq!(d, antes);
}

#[test]
fn conversao_real_3_para_4_falha_sem_mexer_em_nada() {
    type Estraga = Box<dyn Fn(&mut DadosJson)>;
    let casos: Vec<(&str, Estraga, &str)> = vec![
        (
            "sem meta",
            Box::new(|d| {
                d.projeto.as_object_mut().unwrap().remove("meta");
            }),
            "meta",
        ),
        (
            "projeto que não é objeto",
            Box::new(|d| d.projeto = json!([1, 2])),
            "não é um objeto",
        ),
        (
            "versão do projeto diferente",
            Box::new(|d| d.projeto["meta"]["versao_formato"] = json!(2)),
            "discordam",
        ),
        (
            "versão do projeto em texto",
            Box::new(|d| d.projeto["meta"]["versao_formato"] = json!("3")),
            "meta.versao_formato",
        ),
        (
            "tabela de vistas que já existe",
            Box::new(|d| d.projeto["vistas"] = json!({})),
            "\"vistas\" já existe",
        ),
        (
            "tabela de pranchas que já existe",
            Box::new(|d| d.projeto["pranchas"] = json!({})),
            "\"pranchas\" já existe",
        ),
    ];
    for (nome, estraga, trecho) in casos {
        let mut d = dados_v3();
        estraga(&mut d);
        let antes = d.clone();
        let erro = real_3_para_4(&mut d).unwrap_err();
        assert!(erro.contains(trecho), "{nome}: {erro}");
        assert_eq!(d, antes, "{nome}: não pode deixar o JSON pela metade");
    }
}

#[test]
fn conversao_real_3_para_4_que_falha_vira_erro_do_pacote() {
    let mut d = dados_v3();
    d.projeto["meta"]["versao_formato"] = json!(9);
    match converter_em_cadeia(&mut d, 3, 4, CONVERSOES) {
        Err(ErroPacote::ConversaoFalhou { de: 3, motivo }) => assert!(motivo.contains("discordam")),
        outro => panic!("{outro:?}"),
    }
}

// ---- Cadeia e conversão real 4 → 5 (só sobe a versão) -----------------------------------

/// A cadeia inteira, de uma versão 1 até a atual, passa pela 15 → 16 por último.
#[test]
fn cadeia_real_1_ate_a_atual_termina_na_versao_16() {
    let mut d = dados_v1(projeto_v1_minimo());
    converter_em_cadeia(&mut d, 1, VERSAO_FORMATO, CONVERSOES).unwrap();
    assert_eq!(d.manifesto["versao_formato"], json!(VERSAO_FORMATO));
    assert_eq!(d.projeto["meta"]["versao_formato"], json!(VERSAO_FORMATO));
    assert_eq!(d.projeto["coberturas"], json!({}));
    assert_eq!(d.projeto["escadas"], json!({}));
    // Do 3 ao 10, passo a passo e de uma vez, dá o mesmo.
    let mut a = dados_v3();
    let mut b = a.clone();
    converter_em_cadeia(&mut a, 3, 10, CONVERSOES).unwrap();
    converter_em_cadeia(&mut b, 3, 4, CONVERSOES).unwrap();
    converter_em_cadeia(&mut b, 4, 5, CONVERSOES).unwrap();
    converter_em_cadeia(&mut b, 5, 6, CONVERSOES).unwrap();
    converter_em_cadeia(&mut b, 6, 7, CONVERSOES).unwrap();
    converter_em_cadeia(&mut b, 7, 8, CONVERSOES).unwrap();
    converter_em_cadeia(&mut b, 8, 9, CONVERSOES).unwrap();
    converter_em_cadeia(&mut b, 9, 10, CONVERSOES).unwrap();
    assert_eq!(a, b);
    assert_eq!(a.projeto["vistas"], json!({}));
    assert_eq!(a.projeto["meta"]["versao_formato"], json!(10));
}

// ---- A conversão real 4 → 5 (a conversão do sem fundo, do pistão e da folga de encaixe) ----

use arquivo::conversao::de_4_para_5 as real_4_para_5;

fn dados_v4(projeto: Value) -> DadosJson {
    DadosJson {
        manifesto: json!({"formato": NOME_FORMATO, "versao_formato": 4}),
        projeto,
        desenhos: serde_json::Map::new(),
    }
}

/// A conversão só sobe a versão: tudo o mais, inclusive um `padrao.fundo` de cada variante da
/// versão 4 e as tabelas de vistas e de pranchas, fica como estava (o sem fundo, o pistão e a
/// folga de encaixe só acrescentam).
#[test]
fn conversao_real_4_para_5_so_sobe_a_versao() {
    let mut projeto = projeto_completo_v4_json();
    assert_eq!(projeto["meta"]["versao_formato"], json!(4));
    // Os dois fundos da versão 4 estão no exemplo, e as tabelas da versão 4 existem.
    let texto = projeto.to_string();
    assert!(texto.contains(r#""tipo":"rasgo""#));
    assert!(texto.contains(r#""tipo":"sobreposto""#));
    assert_eq!(projeto["vistas"], json!({}));
    let mut d = dados_v4(projeto.clone());
    d.desenhos.insert("a".into(), json!({"nome": "d"}));
    converter_em_cadeia(&mut d, 4, 5, CONVERSOES).unwrap();
    assert_eq!(d.manifesto["versao_formato"], json!(5));
    assert_eq!(d.projeto["meta"]["versao_formato"], json!(5));
    projeto["meta"]["versao_formato"] = json!(5);
    assert_eq!(d.projeto, projeto);
    assert_eq!(d.desenhos["a"], json!({"nome": "d"}));
    // Pela 5 → 6 as receitas ganham `trechos` e o projeto convertido abre no modelo de hoje.
    converter_em_cadeia(&mut d, 5, VERSAO_FORMATO, CONVERSOES).unwrap();
    let aberto: modelo::Projeto = serde_json::from_value(d.projeto).unwrap();
    assert_eq!(aberto.meta().versao_formato, VERSAO_FORMATO);
}

#[test]
fn conversao_real_4_para_5_falha_sem_mexer_em_nada() {
    let casos: Vec<(Value, &str)> = vec![
        (
            json!({"meta": {"versao_formato": 1}}),
            "projeto.json diz versão 1",
        ),
        (
            json!({"meta": {"versao_formato": 3}}),
            "projeto.json diz versão 3",
        ),
        (
            json!({"meta": {"versao_formato": 5}}),
            "projeto.json diz versão 5",
        ),
        (
            json!({"meta": {"versao_formato": "4"}}),
            "não tem meta.versao_formato",
        ),
        (
            json!({"meta": {"nome": "x"}}),
            "não tem meta.versao_formato",
        ),
        (json!({}), "\"meta\""),
        (json!({"meta": 7}), "\"meta\""),
    ];
    for (projeto, trecho) in casos {
        let mut d = dados_v4(projeto);
        let antes = d.clone();
        let erro = real_4_para_5(&mut d).unwrap_err();
        assert!(erro.contains(trecho), "esperava {trecho:?} em {erro:?}");
        assert_eq!(d, antes, "a conversão que falha não mexe em nada");
    }
}

/// Um pacote que o manifesto diz ser da versão 4 mas cujo projeto diz outra é recusado pela
/// conversão 4 → 5.
#[test]
fn pacote_v4_com_projeto_de_outra_versao_e_recusado() {
    let mut entradas = Pacote {
        manifesto: manifesto_fixo(),
        projeto: projeto_completo(),
        miniatura: None,
        recursos: BTreeMap::new(),
        recursos_corrompidos: Vec::new(),
        laudos: std::collections::BTreeMap::new(),
    }
    .para_entradas()
    .unwrap();
    let mut manifesto: Value = serde_json::from_slice(&entradas[0].bytes).unwrap();
    manifesto["versao_formato"] = json!(4);
    entradas[0].bytes = serde_json::to_vec(&manifesto).unwrap();
    // O projeto continua dizendo a versão atual em `meta.versao_formato`.
    match Pacote::de_entradas(entradas, &Limites::default()) {
        Err(ErroPacote::ConversaoFalhou { de: 4, motivo }) => {
            assert!(motivo.contains("manifesto e projeto discordam"), "{motivo}");
        }
        outro => panic!("esperava ConversaoFalhou, veio {outro:?}"),
    }
}

/// As conversões de diário 4 → 5 (registro e projeto de partida): só a versão dentro de `meta`
/// muda; um registro que não está na versão 4 falha sem mexer em nada.
#[test]
fn conversao_de_diario_4_para_5_so_sobe_a_versao() {
    use arquivo::conversao::{de_4_para_5_base, de_4_para_5_registro};
    let meta = |v: u32| json!({"nome": "x", "versao_formato": v});
    let registro = |antes: u32, depois: u32| {
        json!({"nome": "r", "alteracoes": [
            {"tabela": "meta", "antes": meta(antes), "depois": meta(depois)},
            {"tabela": "paredes", "id": "a", "antes": null, "depois": {"altura": 1.0}},
        ]})
    };
    let mut r = registro(4, 4);
    de_4_para_5_registro(&mut r).unwrap();
    assert_eq!(r, registro(5, 5));

    for (antes, depois) in [(3, 4), (4, 5), (5, 5)] {
        let mut ruim = registro(antes, depois);
        let intacto = ruim.clone();
        let erro = de_4_para_5_registro(&mut ruim).unwrap_err();
        assert!(erro.contains("esperava 4"), "{erro}");
        assert_eq!(ruim, intacto, "{antes} {depois}: não pode mexer em nada");
    }
    let mut sem_lista = json!({"nome": "r"});
    assert!(de_4_para_5_registro(&mut sem_lista).is_err());

    let mut base = json!({"meta": meta(4), "vistas": {}, "pranchas": {}});
    de_4_para_5_base(&mut base).unwrap();
    assert_eq!(base, json!({"meta": meta(5), "vistas": {}, "pranchas": {}}));
    let mut base_ruim = json!({"meta": meta(3)});
    let intacta = base_ruim.clone();
    assert!(de_4_para_5_base(&mut base_ruim).is_err());
    assert_eq!(base_ruim, intacta);
}

// ---- A conversão real 5 → 6 ---------------------------------------------------------------

use arquivo::conversao::de_5_para_6 as real_5_para_6;

fn receita_v5() -> Value {
    json!({
        "motor": 1,
        "caixa": {"largura": 6000},
        "interior": {"no": 1, "conteudo": {"Livre": []}},
        "frentes": [{"no": 2}],
        "padrao": {},
        "proximo_no": 3
    })
}

fn dados_v5() -> DadosJson {
    DadosJson {
        manifesto: json!({"formato": NOME_FORMATO, "versao_formato": 5}),
        projeto: json!({
            "meta": {"nome": "x", "versao_formato": 5},
            "moveis": {
                "m1": {"nome": "com receita", "receita": receita_v5()},
                "m2": {"nome": "sem receita", "receita": null}
            },
            "paredes": {}
        }),
        desenhos: json!({"a": {"dono": {"tipo": "projeto"}, "nome": "d", "documento": {}}})
            .as_object()
            .unwrap()
            .clone(),
    }
}

#[test]
fn conversao_real_5_para_6_poe_caixa_interior_e_frentes_em_um_trecho() {
    let original = dados_v5();
    let mut d = original.clone();
    converter_em_cadeia(&mut d, 5, 6, CONVERSOES).unwrap();
    assert_eq!(d.manifesto["versao_formato"], json!(6));
    assert_eq!(d.projeto["meta"]["versao_formato"], json!(6));
    let receita = &d.projeto["moveis"]["m1"]["receita"];
    assert_eq!(
        receita["trechos"],
        json!([{
            "caixa": {"largura": 6000},
            "interior": {"no": 1, "conteudo": {"Livre": []}},
            "frentes": [{"no": 2}]
        }])
    );
    for solto in ["caixa", "interior", "frentes"] {
        assert!(receita.get(solto).is_none(), "{solto} ficou solto");
    }
    // O resto da receita, o móvel sem receita, os desenhos e as outras tabelas ficam como estavam.
    assert_eq!(receita["motor"], json!(1));
    assert_eq!(receita["proximo_no"], json!(3));
    assert_eq!(d.projeto["moveis"]["m2"], original.projeto["moveis"]["m2"]);
    assert_eq!(d.projeto["moveis"]["m1"]["nome"], json!("com receita"));
    assert_eq!(d.desenhos, original.desenhos);
    assert_eq!(d.projeto["paredes"], original.projeto["paredes"]);
    // Depois da conversão, não há mais o que converter.
    let antes = d.clone();
    converter_em_cadeia(&mut d, 6, 6, CONVERSOES).unwrap();
    assert_eq!(d, antes);
}

#[test]
fn conversao_real_5_para_6_falha_sem_mexer_em_nada() {
    type Estraga = Box<dyn Fn(&mut DadosJson)>;
    let casos: Vec<(&str, Estraga, &str)> = vec![
        (
            "sem meta",
            Box::new(|d| {
                d.projeto.as_object_mut().unwrap().remove("meta");
            }),
            "meta",
        ),
        (
            "projeto que não é objeto",
            Box::new(|d| d.projeto = json!([1, 2])),
            "não é um objeto",
        ),
        (
            "versão do projeto diferente",
            Box::new(|d| d.projeto["meta"]["versao_formato"] = json!(3)),
            "discordam",
        ),
        (
            "sem a tabela de móveis",
            Box::new(|d| {
                d.projeto.as_object_mut().unwrap().remove("moveis");
            }),
            "moveis",
        ),
        (
            "móvel que não é objeto",
            Box::new(|d| d.projeto["moveis"]["m2"] = json!(7)),
            "m2",
        ),
        (
            "receita que não é objeto (e um móvel bom antes dela)",
            Box::new(|d| d.projeto["moveis"]["m2"]["receita"] = json!([1])),
            "receita não é um objeto",
        ),
        (
            "receita sem caixa",
            Box::new(|d| {
                d.projeto["moveis"]["m1"]["receita"]
                    .as_object_mut()
                    .unwrap()
                    .remove("caixa");
            }),
            "caixa",
        ),
        (
            "receita com interior que não é objeto",
            Box::new(|d| d.projeto["moveis"]["m1"]["receita"]["interior"] = json!("x")),
            "interior",
        ),
        (
            "receita com frentes que não é lista",
            Box::new(|d| d.projeto["moveis"]["m1"]["receita"]["frentes"] = json!({})),
            "frentes",
        ),
        (
            "receita que já tem trechos",
            Box::new(|d| d.projeto["moveis"]["m1"]["receita"]["trechos"] = json!([])),
            "trechos",
        ),
    ];
    for (nome, estraga, trecho) in casos {
        let mut d = dados_v5();
        estraga(&mut d);
        let antes = d.clone();
        let erro = real_5_para_6(&mut d).unwrap_err();
        assert!(erro.contains(trecho), "{nome}: {erro}");
        assert_eq!(d, antes, "{nome}: não pode deixar o JSON pela metade");
    }
}

#[test]
fn conversao_real_5_para_6_que_falha_vira_erro_do_pacote() {
    let mut d = dados_v5();
    d.projeto["moveis"]["m1"]["receita"]
        .as_object_mut()
        .unwrap()
        .remove("interior");
    let antes = d.clone();
    match converter_em_cadeia(&mut d, 5, 6, CONVERSOES) {
        Err(ErroPacote::ConversaoFalhou { de: 5, motivo }) => {
            assert!(
                motivo.contains("m1") && motivo.contains("interior"),
                "{motivo}"
            );
        }
        outro => panic!("{outro:?}"),
    }
    assert_eq!(d.projeto, antes.projeto);
}

/// O registro completo da versão 5 (alterações de todas as tabelas) vira, pela conversão do
/// diário, o registro completo da versão 6 e, pelas 6 → 7 e 7 → 8, exatamente o registro
/// completo atual; ele lê como `Registro`, e converter de novo falha sem mexer em nada (o `meta`
/// já está na versão 6, depois na 7, depois na 8).
#[test]
fn registro_completo_v5_converte_para_o_registro_completo_atual() {
    let texto = std::fs::read_to_string(dados("registro-completo-v5.json")).unwrap();
    let mut v: Value = serde_json::from_str(&texto).unwrap();
    arquivo::conversao::de_5_para_6_registro(&mut v).unwrap();
    let v6: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("registro-completo-v6.json")).unwrap())
            .unwrap();
    assert_eq!(v, v6);
    let antes_da_7 = v.clone();
    let erro = arquivo::conversao::de_5_para_6_registro(&mut v).unwrap_err();
    assert!(erro.contains("esperava 5"), "{erro}");
    assert_eq!(v, antes_da_7);
    arquivo::conversao::de_6_para_7_registro(&mut v).unwrap();
    let v7: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("registro-completo-v7.json")).unwrap())
            .unwrap();
    assert_eq!(v, v7);
    arquivo::conversao::de_7_para_8_registro(&mut v).unwrap();
    let v8: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("registro-completo-v8.json")).unwrap())
            .unwrap();
    assert_eq!(v, v8);
    arquivo::conversao::de_8_para_9_registro(&mut v).unwrap();
    let v9: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("registro-completo-v9.json")).unwrap())
            .unwrap();
    assert_eq!(v, v9);
    arquivo::conversao::de_9_para_10_registro(&mut v).unwrap();
    let v10: Value = serde_json::from_str(
        &std::fs::read_to_string(dados("registro-completo-v10.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(v, v10);
    arquivo::conversao::de_10_para_11_registro(&mut v).unwrap();
    let v11: Value = serde_json::from_str(
        &std::fs::read_to_string(dados("registro-completo-v11.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(v, v11);
    arquivo::conversao::de_11_para_12_registro(&mut v).unwrap();
    let v12: Value = serde_json::from_str(
        &std::fs::read_to_string(dados("registro-completo-v12.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(v, v12);
    arquivo::conversao::de_12_para_13_registro(&mut v).unwrap();
    let v13: Value = serde_json::from_str(
        &std::fs::read_to_string(dados("registro-completo-v13.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(v, v13);
    arquivo::conversao::de_13_para_14_registro(&mut v).unwrap();
    let v14: Value = serde_json::from_str(
        &std::fs::read_to_string(dados("registro-completo-v14.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(v, v14);
    arquivo::conversao::de_14_para_15_registro(&mut v).unwrap();
    let v15: Value = serde_json::from_str(
        &std::fs::read_to_string(dados("registro-completo-v15.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(v, v15);
    arquivo::conversao::de_15_para_16_registro(&mut v).unwrap();
    arquivo::conversao::de_16_para_17_registro(&mut v).unwrap();
    arquivo::conversao::de_17_para_18_registro(&mut v).unwrap();
    arquivo::conversao::de_18_para_19_registro(&mut v).unwrap();
    arquivo::conversao::de_19_para_20_registro(&mut v).unwrap();
    arquivo::conversao::de_20_para_21_registro(&mut v).unwrap();
    arquivo::conversao::de_21_para_22_registro(&mut v).unwrap();
    arquivo::conversao::de_22_para_23_registro(&mut v).unwrap();
    arquivo::conversao::de_23_para_24_registro(&mut v).unwrap();
    arquivo::conversao::de_24_para_25_registro(&mut v).unwrap();
    arquivo::conversao::de_25_para_26_registro(&mut v).unwrap();
    arquivo::conversao::de_26_para_27_registro(&mut v).unwrap();
    arquivo::conversao::de_27_para_28_registro(&mut v).unwrap();
    arquivo::conversao::de_28_para_29_registro(&mut v).unwrap();
    arquivo::conversao::de_29_para_30_registro(&mut v).unwrap();
    arquivo::conversao::de_30_para_31_registro(&mut v).unwrap();
    let atual: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("registro-completo.json")).unwrap())
            .unwrap();
    assert_eq!(v, atual);
    let lido: modelo::Registro = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(lido, registro_completo());

    let antes = v.clone();
    let erro = arquivo::conversao::de_7_para_8_registro(&mut v).unwrap_err();
    assert!(erro.contains("esperava 7"), "{erro}");
    assert_eq!(v, antes);
}

/// O diário completo da versão 4 chega ao registro completo atual pela cadeia 4 → 5 → … → 12 → 13:
/// a 4 → 5 só sobe a versão do `meta` (dá exatamente o `registro-completo-v5.json`), a 5 → 6
/// acrescenta os `trechos` (dá o `registro-completo-v6.json`), a 6 → 7 e a 7 → 8 só sobem a versão
/// de novo (dão o `registro-completo-v7.json` e o `registro-completo-v8.json`) e a 8 → 9 acrescenta
/// os cantos dos móveis com mais de um trecho (dá o `registro-completo-v9.json`), e a 9 → 10 só
/// sobe a versão do `meta` (dá o `registro-completo-v10.json`), a 10 → 11, a 11 → 12 e a 12 → 13
/// de novo (dão o `registro-completo-v11.json`, o `registro-completo-v12.json` e o
/// `registro-completo.json`).
#[test]
fn registro_completo_v4_converte_em_cadeia_para_o_registro_completo_atual() {
    let ler = |nome: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(dados(nome)).unwrap()).unwrap()
    };
    let mut v = ler("registro-completo-v4.json");
    arquivo::conversao::de_4_para_5_registro(&mut v).unwrap();
    assert_eq!(v, ler("registro-completo-v5.json"));
    arquivo::conversao::de_5_para_6_registro(&mut v).unwrap();
    assert_eq!(v, ler("registro-completo-v6.json"));
    arquivo::conversao::de_6_para_7_registro(&mut v).unwrap();
    assert_eq!(v, ler("registro-completo-v7.json"));
    arquivo::conversao::de_7_para_8_registro(&mut v).unwrap();
    assert_eq!(v, ler("registro-completo-v8.json"));
    arquivo::conversao::de_8_para_9_registro(&mut v).unwrap();
    assert_eq!(v, ler("registro-completo-v9.json"));
    arquivo::conversao::de_9_para_10_registro(&mut v).unwrap();
    assert_eq!(v, ler("registro-completo-v10.json"));
    arquivo::conversao::de_10_para_11_registro(&mut v).unwrap();
    assert_eq!(v, ler("registro-completo-v11.json"));
    arquivo::conversao::de_11_para_12_registro(&mut v).unwrap();
    assert_eq!(v, ler("registro-completo-v12.json"));
    arquivo::conversao::de_12_para_13_registro(&mut v).unwrap();
    assert_eq!(v, ler("registro-completo-v13.json"));
    arquivo::conversao::de_13_para_14_registro(&mut v).unwrap();
    assert_eq!(v, ler("registro-completo-v14.json"));
    arquivo::conversao::de_14_para_15_registro(&mut v).unwrap();
    assert_eq!(v, ler("registro-completo-v15.json"));
    arquivo::conversao::de_15_para_16_registro(&mut v).unwrap();
    arquivo::conversao::de_16_para_17_registro(&mut v).unwrap();
    arquivo::conversao::de_17_para_18_registro(&mut v).unwrap();
    arquivo::conversao::de_18_para_19_registro(&mut v).unwrap();
    arquivo::conversao::de_19_para_20_registro(&mut v).unwrap();
    arquivo::conversao::de_20_para_21_registro(&mut v).unwrap();
    arquivo::conversao::de_21_para_22_registro(&mut v).unwrap();
    arquivo::conversao::de_22_para_23_registro(&mut v).unwrap();
    arquivo::conversao::de_23_para_24_registro(&mut v).unwrap();
    arquivo::conversao::de_24_para_25_registro(&mut v).unwrap();
    arquivo::conversao::de_25_para_26_registro(&mut v).unwrap();
    arquivo::conversao::de_26_para_27_registro(&mut v).unwrap();
    arquivo::conversao::de_27_para_28_registro(&mut v).unwrap();
    arquivo::conversao::de_28_para_29_registro(&mut v).unwrap();
    arquivo::conversao::de_29_para_30_registro(&mut v).unwrap();
    arquivo::conversao::de_30_para_31_registro(&mut v).unwrap();
    assert_eq!(v, ler("registro-completo.json"));
    let lido: modelo::Registro = serde_json::from_value(v).unwrap();
    assert_eq!(lido, registro_completo());
}

// ---- 8 → 9 (cantos entre trechos, F2a) ----------------------------------------------------

fn projeto_v8_com_n_trechos(n: usize) -> Value {
    let mut p: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v8.json")).unwrap())
            .unwrap();
    let movel = p["moveis"]
        .as_object_mut()
        .unwrap()
        .values_mut()
        .find(|m| m["receita"].is_object())
        .unwrap();
    let trecho = movel["receita"]["trechos"][0].clone();
    movel["receita"]["trechos"] = Value::Array(vec![trecho; n]);
    p
}

fn cantos_do_movel_com(projeto: &Value, n: usize) -> Value {
    projeto["moveis"]
        .as_object()
        .unwrap()
        .values()
        .find(|m| {
            m["receita"]["trechos"]
                .as_array()
                .is_some_and(|t| t.len() == n)
        })
        .unwrap()["receita"]["cantos"]
        .clone()
}

#[test]
fn de_8_para_9_com_um_trecho_so_sobe_a_versao() {
    let antes: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v8.json")).unwrap())
            .unwrap();
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 8}),
        projeto: antes.clone(),
        desenhos: serde_json::Map::new(),
    };
    arquivo::conversao::de_8_para_9(&mut d).unwrap();
    let mut esperado = antes;
    esperado["meta"]["versao_formato"] = json!(9);
    assert_eq!(d.projeto, esperado);
}

#[test]
fn de_8_para_9_da_o_canto_padrao_do_l_e_do_u() {
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 8}),
        projeto: projeto_v8_com_n_trechos(2),
        desenhos: serde_json::Map::new(),
    };
    arquivo::conversao::de_8_para_9(&mut d).unwrap();
    assert_eq!(
        cantos_do_movel_com(&d.projeto, 2),
        json!([{"virada": "direita", "passa": "primeiro", "tipo": "cego", "regua": 0.0}])
    );

    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 8}),
        projeto: projeto_v8_com_n_trechos(3),
        desenhos: serde_json::Map::new(),
    };
    arquivo::conversao::de_8_para_9(&mut d).unwrap();
    assert_eq!(
        cantos_do_movel_com(&d.projeto, 3),
        json!([
            {"virada": "esquerda", "passa": "segundo", "tipo": "cego", "regua": 0.0},
            {"virada": "direita", "passa": "primeiro", "tipo": "cego", "regua": 0.0}
        ])
    );
}

#[test]
fn de_8_para_9_recusa_mais_de_3_trechos_sem_mexer_em_nada() {
    let antes = projeto_v8_com_n_trechos(4);
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 8}),
        projeto: antes.clone(),
        desenhos: serde_json::Map::new(),
    };
    assert!(arquivo::conversao::de_8_para_9(&mut d).is_err());
    assert_eq!(d.projeto, antes);
}

// ---- 9 → 10 (régua de canto do padrão, F2b) ------------------------------------------------

#[test]
fn de_9_para_10_so_sobe_a_versao_do_projeto() {
    let antes: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v9.json")).unwrap())
            .unwrap();
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 9}),
        projeto: antes.clone(),
        desenhos: serde_json::Map::new(),
    };
    arquivo::conversao::de_9_para_10(&mut d).unwrap();
    let mut esperado = antes;
    esperado["meta"]["versao_formato"] = json!(10);
    assert_eq!(d.projeto, esperado);
    let atual: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v10.json")).unwrap())
            .unwrap();
    assert_eq!(d.projeto, atual);
}

#[test]
fn de_10_para_11_so_sobe_a_versao_do_projeto() {
    let antes: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v10.json")).unwrap())
            .unwrap();
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 10}),
        projeto: antes.clone(),
        desenhos: serde_json::Map::new(),
    };
    arquivo::conversao::de_10_para_11(&mut d).unwrap();
    let mut esperado = antes;
    esperado["meta"]["versao_formato"] = json!(11);
    assert_eq!(d.projeto, esperado);
    let atual: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v11.json")).unwrap())
            .unwrap();
    assert_eq!(d.projeto, atual);
}

#[test]
fn de_11_para_12_so_sobe_a_versao_do_projeto() {
    let antes: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v11.json")).unwrap())
            .unwrap();
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 11}),
        projeto: antes.clone(),
        desenhos: serde_json::Map::new(),
    };
    arquivo::conversao::de_11_para_12(&mut d).unwrap();
    let mut esperado = antes;
    esperado["meta"]["versao_formato"] = json!(12);
    assert_eq!(d.projeto, esperado);
    let atual: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v12.json")).unwrap())
            .unwrap();
    assert_eq!(d.projeto, atual);
}

#[test]
fn de_12_para_13_so_sobe_a_versao_do_projeto() {
    let antes: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v12.json")).unwrap())
            .unwrap();
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 12}),
        projeto: antes.clone(),
        desenhos: serde_json::Map::new(),
    };
    arquivo::conversao::de_12_para_13(&mut d).unwrap();
    let mut esperado = antes;
    esperado["meta"]["versao_formato"] = json!(13);
    assert_eq!(d.projeto, esperado);
    let v13: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v13.json")).unwrap())
            .unwrap();
    assert_eq!(d.projeto, v13);
    arquivo::conversao::de_13_para_14(&mut d).unwrap();
    let v14: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v14.json")).unwrap())
            .unwrap();
    assert_eq!(d.projeto, v14);
    arquivo::conversao::de_14_para_15(&mut d).unwrap();
    let v15: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v15.json")).unwrap())
            .unwrap();
    assert_eq!(d.projeto, v15);
    arquivo::conversao::de_15_para_16(&mut d).unwrap();
    arquivo::conversao::de_16_para_17(&mut d).unwrap();
    arquivo::conversao::de_17_para_18(&mut d).unwrap();
    arquivo::conversao::de_18_para_19(&mut d).unwrap();
    arquivo::conversao::de_19_para_20(&mut d).unwrap();
    arquivo::conversao::de_20_para_21(&mut d).unwrap();
    arquivo::conversao::de_21_para_22(&mut d).unwrap();
    arquivo::conversao::de_22_para_23(&mut d).unwrap();
    arquivo::conversao::de_23_para_24(&mut d).unwrap();
    arquivo::conversao::de_24_para_25(&mut d).unwrap();
    arquivo::conversao::de_25_para_26(&mut d).unwrap();
    arquivo::conversao::de_26_para_27(&mut d).unwrap();
    arquivo::conversao::de_27_para_28(&mut d).unwrap();
    arquivo::conversao::de_28_para_29(&mut d).unwrap();
    arquivo::conversao::de_29_para_30(&mut d).unwrap();
    arquivo::conversao::de_30_para_31(&mut d).unwrap();
    let atual: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo.json")).unwrap())
            .unwrap();
    assert_eq!(d.projeto, atual);
}

#[test]
fn de_13_para_14_so_sobe_a_versao_do_projeto() {
    let antes: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v13.json")).unwrap())
            .unwrap();
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 13}),
        projeto: antes.clone(),
        desenhos: serde_json::Map::new(),
    };
    arquivo::conversao::de_13_para_14(&mut d).unwrap();
    let mut esperado = antes;
    esperado["meta"]["versao_formato"] = json!(14);
    assert_eq!(d.projeto, esperado);
}

#[test]
fn de_13_para_14_recusa_outra_versao_sem_mexer_em_nada() {
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 13}),
        projeto: json!({"meta": {"versao_formato": 12}}),
        desenhos: serde_json::Map::new(),
    };
    let antes = d.projeto.clone();
    let erro = arquivo::conversao::de_13_para_14(&mut d).unwrap_err();
    assert!(erro.contains("versão 12"), "{erro}");
    assert_eq!(d.projeto, antes);
}

#[test]
fn de_12_para_13_recusa_outra_versao_sem_mexer_em_nada() {
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 12}),
        projeto: json!({"meta": {"versao_formato": 11}}),
        desenhos: serde_json::Map::new(),
    };
    let antes = d.projeto.clone();
    let erro = arquivo::conversao::de_12_para_13(&mut d).unwrap_err();
    assert!(erro.contains("versão 11"), "{erro}");
    assert_eq!(d.projeto, antes);
}

#[test]
fn de_11_para_12_recusa_outra_versao_sem_mexer_em_nada() {
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 11}),
        projeto: json!({"meta": {"versao_formato": 10}}),
        desenhos: serde_json::Map::new(),
    };
    let antes = d.projeto.clone();
    let erro = arquivo::conversao::de_11_para_12(&mut d).unwrap_err();
    assert!(erro.contains("versão 10"), "{erro}");
    assert_eq!(d.projeto, antes);
}

#[test]
fn de_10_para_11_recusa_outra_versao_sem_mexer_em_nada() {
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 10}),
        projeto: json!({"meta": {"versao_formato": 9}}),
        desenhos: serde_json::Map::new(),
    };
    let antes = d.projeto.clone();
    let erro = arquivo::conversao::de_10_para_11(&mut d).unwrap_err();
    assert!(erro.contains("versão 9"), "{erro}");
    assert_eq!(d.projeto, antes);
}

#[test]
fn de_10_para_11_base_sobe_a_versao_do_projeto_de_partida_do_diario() {
    // O projeto de partida do cabeçalho do diário passa pela mesma conversão do projeto.
    let antes: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v10.json")).unwrap())
            .unwrap();
    let mut base = antes.clone();
    arquivo::conversao::de_10_para_11_base(&mut base).unwrap();
    let mut esperado = antes;
    esperado["meta"]["versao_formato"] = json!(11);
    assert_eq!(base, esperado);
}

#[test]
fn de_11_para_12_base_sobe_a_versao_do_projeto_de_partida_do_diario() {
    let antes: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v11.json")).unwrap())
            .unwrap();
    let mut base = antes.clone();
    arquivo::conversao::de_11_para_12_base(&mut base).unwrap();
    let mut esperado = antes;
    esperado["meta"]["versao_formato"] = json!(12);
    assert_eq!(base, esperado);
}

#[test]
fn de_13_para_14_base_sobe_a_versao_do_projeto_de_partida_do_diario() {
    let antes: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v13.json")).unwrap())
            .unwrap();
    let mut base = antes.clone();
    arquivo::conversao::de_13_para_14_base(&mut base).unwrap();
    let mut esperado = antes;
    esperado["meta"]["versao_formato"] = json!(14);
    assert_eq!(base, esperado);
}

#[test]
fn de_12_para_13_base_sobe_a_versao_do_projeto_de_partida_do_diario() {
    let antes: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v12.json")).unwrap())
            .unwrap();
    let mut base = antes.clone();
    arquivo::conversao::de_12_para_13_base(&mut base).unwrap();
    let mut esperado = antes;
    esperado["meta"]["versao_formato"] = json!(13);
    assert_eq!(base, esperado);
}

#[test]
fn diario_da_versao_11_tem_as_conversoes_11_e_12_na_cadeia() {
    // A cadeia do diário de 11 até a atual é a 11 → 12, a 12 → 13, a 13 → 14, a 14 → 15 e a 15 →
    // 16; de 10 passa pela 10 → 11 antes; de 12, a 12 → 13, a 13 → 14, a 14 → 15 e a 15 → 16.
    let cadeia = arquivo::conversao::cadeia_de_diario(11, VERSAO_FORMATO).expect("há cadeia");
    assert_eq!(
        cadeia.iter().map(|c| c.de).collect::<Vec<_>>(),
        vec![
            11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30
        ]
    );
    let de_10 = arquivo::conversao::cadeia_de_diario(10, VERSAO_FORMATO).expect("há cadeia");
    assert_eq!(
        de_10.iter().map(|c| c.de).collect::<Vec<_>>(),
        vec![
            10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30
        ]
    );
    let de_12 = arquivo::conversao::cadeia_de_diario(12, VERSAO_FORMATO).expect("há cadeia");
    assert_eq!(
        de_12.iter().map(|c| c.de).collect::<Vec<_>>(),
        vec![
            12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30
        ]
    );
}

#[test]
fn de_9_para_10_recusa_outra_versao_sem_mexer_em_nada() {
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 9}),
        projeto: json!({"meta": {"versao_formato": 8}}),
        desenhos: serde_json::Map::new(),
    };
    let antes = d.projeto.clone();
    let erro = arquivo::conversao::de_9_para_10(&mut d).unwrap_err();
    assert!(erro.contains("versão 8"), "{erro}");
    assert_eq!(d.projeto, antes);
}

#[test]
fn projeto_v9_sem_regua_abre_com_a_regua_de_fabrica() {
    // Um arquivo anterior ao campo não o tem: o padrão lido fica com 50 mm.
    let projeto: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v9.json")).unwrap())
            .unwrap();
    let movel = projeto["moveis"]
        .as_object()
        .unwrap()
        .values()
        .find(|m| m["receita"].is_object())
        .unwrap();
    assert!(movel["receita"]["padrao"].get("regua_de_canto").is_none());
    let padrao: modelo::PadraoConstrutivo =
        serde_json::from_value(movel["receita"]["padrao"].clone()).unwrap();
    assert_eq!(padrao.regua_de_canto, modelo::Medida::de_mm(50.0).unwrap());
}

#[test]
fn de_14_para_15_so_sobe_a_versao_do_projeto() {
    let antes: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v14.json")).unwrap())
            .unwrap();
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 14}),
        projeto: antes.clone(),
        desenhos: serde_json::Map::new(),
    };
    arquivo::conversao::de_14_para_15(&mut d).unwrap();
    let mut esperado = antes;
    esperado["meta"]["versao_formato"] = json!(15);
    assert_eq!(d.projeto, esperado);
    let atual: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v15.json")).unwrap())
            .unwrap();
    assert_eq!(d.projeto, atual);
}

#[test]
fn de_14_para_15_recusa_outra_versao_sem_mexer_em_nada() {
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 14}),
        projeto: json!({"meta": {"versao_formato": 13}}),
        desenhos: serde_json::Map::new(),
    };
    let antes = d.projeto.clone();
    let erro = arquivo::conversao::de_14_para_15(&mut d).unwrap_err();
    assert!(erro.contains("versão 13"), "{erro}");
    assert_eq!(d.projeto, antes);
}

#[test]
fn de_14_para_15_base_sobe_a_versao_do_projeto_de_partida_do_diario() {
    let antes: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v14.json")).unwrap())
            .unwrap();
    let mut base = antes.clone();
    arquivo::conversao::de_14_para_15_base(&mut base).unwrap();
    let mut esperado = antes;
    esperado["meta"]["versao_formato"] = json!(15);
    assert_eq!(base, esperado);
}

#[test]
fn de_15_para_16_so_sobe_a_versao_do_projeto() {
    // O arremate é campo novo e opcional: o projeto v15 vira o v16 mudando só a versão de `meta`.
    let antes: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v15.json")).unwrap())
            .unwrap();
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 15}),
        projeto: antes.clone(),
        desenhos: serde_json::Map::new(),
    };
    arquivo::conversao::de_15_para_16(&mut d).unwrap();
    let mut esperado = antes;
    esperado["meta"]["versao_formato"] = json!(16);
    assert_eq!(d.projeto, esperado);
    assert_eq!(
        d.manifesto["versao_formato"],
        json!(15),
        "o manifesto fica com a conversão"
    );
    let atual: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v16.json")).unwrap())
            .unwrap();
    assert_eq!(d.projeto, atual);
}

#[test]
fn de_15_para_16_recusa_outra_versao_sem_mexer_em_nada() {
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 15}),
        projeto: json!({"meta": {"versao_formato": 14}}),
        desenhos: serde_json::Map::new(),
    };
    let antes = d.projeto.clone();
    let erro = arquivo::conversao::de_15_para_16(&mut d).unwrap_err();
    assert!(erro.contains("versão 14"), "{erro}");
    assert_eq!(d.projeto, antes);
}

#[test]
fn de_15_para_16_base_sobe_a_versao_do_projeto_de_partida_do_diario() {
    let antes: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v15.json")).unwrap())
            .unwrap();
    let mut base = antes.clone();
    arquivo::conversao::de_15_para_16_base(&mut base).unwrap();
    let mut esperado = antes;
    esperado["meta"]["versao_formato"] = json!(16);
    assert_eq!(base, esperado);
}

#[test]
fn de_16_para_17_cria_tabelas_vazias_e_sobe_versao() {
    let original: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(comum::dados("projeto-completo-v16.json")).unwrap(),
    )
    .unwrap();
    let mut d = arquivo::conversao::DadosJson {
        manifesto: serde_json::json!({ "versao_formato": 16 }),
        projeto: original.clone(),
        desenhos: serde_json::Map::new(),
    };
    arquivo::conversao::de_16_para_17(&mut d).unwrap();
    assert_eq!(d.projeto["meta"]["versao_formato"], serde_json::json!(17));
    assert_eq!(d.projeto["coberturas"], serde_json::json!({}));
    assert_eq!(d.projeto["escadas"], serde_json::json!({}));
    arquivo::conversao::de_17_para_18(&mut d).unwrap();
    arquivo::conversao::de_18_para_19(&mut d).unwrap();
    arquivo::conversao::de_19_para_20(&mut d).unwrap();
    arquivo::conversao::de_20_para_21(&mut d).unwrap();
    arquivo::conversao::de_21_para_22(&mut d).unwrap();
    arquivo::conversao::de_22_para_23(&mut d).unwrap();
    arquivo::conversao::de_23_para_24(&mut d).unwrap();
    arquivo::conversao::de_24_para_25(&mut d).unwrap();
    arquivo::conversao::de_25_para_26(&mut d).unwrap();
    arquivo::conversao::de_26_para_27(&mut d).unwrap();
    arquivo::conversao::de_27_para_28(&mut d).unwrap();
    arquivo::conversao::de_28_para_29(&mut d).unwrap();
    arquivo::conversao::de_29_para_30(&mut d).unwrap();
    arquivo::conversao::de_30_para_31(&mut d).unwrap();
    let projeto: modelo::Projeto = serde_json::from_value(d.projeto).unwrap();
    assert!(projeto.lajes().is_empty());
    assert!(projeto.coberturas().is_empty());
    assert!(projeto.escadas().is_empty());
}

#[test]
fn de_16_para_17_sobe_versao_e_cria_tabelas_de_obra() {
    let antes: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("projeto-completo-v16.json")).unwrap())
            .unwrap();
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 16}),
        projeto: antes.clone(),
        desenhos: serde_json::Map::new(),
    };
    arquivo::conversao::de_16_para_17(&mut d).unwrap();
    assert_eq!(d.projeto["meta"]["versao_formato"], json!(17));
    assert_eq!(d.projeto["coberturas"], json!({}));
    assert_eq!(d.projeto["escadas"], json!({}));
    arquivo::conversao::de_17_para_18(&mut d).unwrap();
    arquivo::conversao::de_18_para_19(&mut d).unwrap();
    arquivo::conversao::de_19_para_20(&mut d).unwrap();
    arquivo::conversao::de_20_para_21(&mut d).unwrap();
    arquivo::conversao::de_21_para_22(&mut d).unwrap();
    arquivo::conversao::de_22_para_23(&mut d).unwrap();
    arquivo::conversao::de_23_para_24(&mut d).unwrap();
    arquivo::conversao::de_24_para_25(&mut d).unwrap();
    arquivo::conversao::de_25_para_26(&mut d).unwrap();
    arquivo::conversao::de_26_para_27(&mut d).unwrap();
    arquivo::conversao::de_27_para_28(&mut d).unwrap();
    arquivo::conversao::de_28_para_29(&mut d).unwrap();
    arquivo::conversao::de_29_para_30(&mut d).unwrap();
    arquivo::conversao::de_30_para_31(&mut d).unwrap();
    // Round-trip pelo tipo Projeto do modelo
    let json_texto = serde_json::to_string(&d.projeto).unwrap();
    let proj: modelo::Projeto = serde_json::from_str(&json_texto).unwrap();
    let reserializado = serde_json::to_string(&proj).unwrap();
    let proj2: modelo::Projeto = serde_json::from_str(&reserializado).unwrap();
    assert_eq!(reserializado, serde_json::to_string(&proj2).unwrap());
}

#[test]
fn de_16_para_17_recusa_outra_versao_sem_mexer_em_nada() {
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 16}),
        projeto: json!({"meta": {"versao_formato": 15}}),
        desenhos: serde_json::Map::new(),
    };
    let antes = d.projeto.clone();
    let erro = arquivo::conversao::de_16_para_17(&mut d).unwrap_err();
    assert!(erro.contains("versão 15"), "{erro}");
    assert_eq!(d.projeto, antes);
}

#[test]
fn de_17_para_18_cria_tabela_pontos_e_sobe_versao() {
    let original: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(comum::dados("projeto-completo-v16.json")).unwrap(),
    )
    .unwrap();
    let mut d = arquivo::conversao::DadosJson {
        manifesto: serde_json::json!({ "versao_formato": 16 }),
        projeto: original,
        desenhos: serde_json::Map::new(),
    };
    arquivo::conversao::de_16_para_17(&mut d).unwrap();
    arquivo::conversao::de_17_para_18(&mut d).unwrap();
    assert_eq!(d.projeto["meta"]["versao_formato"], serde_json::json!(18));
    assert_eq!(d.projeto["pontos"], serde_json::json!({}));
    arquivo::conversao::de_18_para_19(&mut d).unwrap();
    arquivo::conversao::de_19_para_20(&mut d).unwrap();
    arquivo::conversao::de_20_para_21(&mut d).unwrap();
    arquivo::conversao::de_21_para_22(&mut d).unwrap();
    arquivo::conversao::de_22_para_23(&mut d).unwrap();
    arquivo::conversao::de_23_para_24(&mut d).unwrap();
    arquivo::conversao::de_24_para_25(&mut d).unwrap();
    arquivo::conversao::de_25_para_26(&mut d).unwrap();
    arquivo::conversao::de_26_para_27(&mut d).unwrap();
    arquivo::conversao::de_27_para_28(&mut d).unwrap();
    arquivo::conversao::de_28_para_29(&mut d).unwrap();
    arquivo::conversao::de_29_para_30(&mut d).unwrap();
    arquivo::conversao::de_30_para_31(&mut d).unwrap();
    let projeto: modelo::Projeto = serde_json::from_value(d.projeto).unwrap();
    assert!(projeto.pontos().is_empty());
}

#[test]
fn de_17_para_18_recusa_outra_versao_sem_mexer_em_nada() {
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 17}),
        projeto: json!({"meta": {"versao_formato": 16}}),
        desenhos: serde_json::Map::new(),
    };
    let antes = d.projeto.clone();
    let erro = arquivo::conversao::de_17_para_18(&mut d).unwrap_err();
    assert!(erro.contains("versão 16"), "{erro}");
    assert_eq!(d.projeto, antes);
}

#[test]
fn de_18_para_19_sobe_versao() {
    let original: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(comum::dados("projeto-completo-v16.json")).unwrap(),
    )
    .unwrap();
    let mut d = arquivo::conversao::DadosJson {
        manifesto: serde_json::json!({ "versao_formato": 16 }),
        projeto: original,
        desenhos: serde_json::Map::new(),
    };
    arquivo::conversao::de_16_para_17(&mut d).unwrap();
    arquivo::conversao::de_17_para_18(&mut d).unwrap();
    arquivo::conversao::de_18_para_19(&mut d).unwrap();
    assert_eq!(d.projeto["meta"]["versao_formato"], serde_json::json!(19));
    arquivo::conversao::de_19_para_20(&mut d).unwrap();
    arquivo::conversao::de_20_para_21(&mut d).unwrap();
    arquivo::conversao::de_21_para_22(&mut d).unwrap();
    arquivo::conversao::de_22_para_23(&mut d).unwrap();
    arquivo::conversao::de_23_para_24(&mut d).unwrap();
    arquivo::conversao::de_24_para_25(&mut d).unwrap();
    arquivo::conversao::de_25_para_26(&mut d).unwrap();
    arquivo::conversao::de_26_para_27(&mut d).unwrap();
    arquivo::conversao::de_27_para_28(&mut d).unwrap();
    arquivo::conversao::de_28_para_29(&mut d).unwrap();
    arquivo::conversao::de_29_para_30(&mut d).unwrap();
    arquivo::conversao::de_30_para_31(&mut d).unwrap();
    let projeto: modelo::Projeto = serde_json::from_value(d.projeto).unwrap();
    assert_eq!(projeto.meta().versao_formato, VERSAO_FORMATO);
}

#[test]
fn de_18_para_19_recusa_outra_versao_sem_mexer_em_nada() {
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 18}),
        projeto: json!({"meta": {"versao_formato": 17}}),
        desenhos: serde_json::Map::new(),
    };
    let antes = d.projeto.clone();
    let erro = arquivo::conversao::de_18_para_19(&mut d).unwrap_err();
    assert!(erro.contains("Some(17)"), "{erro}");
    assert_eq!(d.projeto, antes);
}

#[test]
fn de_19_para_20_so_sobe_a_versao_do_projeto() {
    let original: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(comum::dados("projeto-completo-v16.json")).unwrap(),
    )
    .unwrap();
    let mut d = arquivo::conversao::DadosJson {
        manifesto: serde_json::json!({ "versao_formato": 16 }),
        projeto: original,
        desenhos: serde_json::Map::new(),
    };
    arquivo::conversao::de_16_para_17(&mut d).unwrap();
    arquivo::conversao::de_17_para_18(&mut d).unwrap();
    arquivo::conversao::de_18_para_19(&mut d).unwrap();
    let antes = d.projeto.clone();
    arquivo::conversao::de_19_para_20(&mut d).unwrap();
    let mut esperado = antes;
    esperado["meta"]["versao_formato"] = json!(20);
    assert_eq!(d.projeto, esperado);
}

#[test]
fn de_19_para_20_recusa_outra_versao_sem_mexer_em_nada() {
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({"versao_formato": 19}),
        projeto: json!({"meta": {"versao_formato": 18}}),
        desenhos: serde_json::Map::new(),
    };
    let antes = d.projeto.clone();
    let erro = arquivo::conversao::de_19_para_20(&mut d).unwrap_err();
    assert!(erro.contains("versão 18"), "{erro}");
    assert_eq!(d.projeto, antes);
}

#[test]
fn de_20_para_21_so_sobe_a_versao_do_projeto() {
    // B5: as vistas novas (planta de forro e paginação de piso) são variantes acrescentadas de
    // `TipoDaVista`; nenhum dado existente muda, só a versão sobe.
    let original: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(comum::dados("projeto-completo-v16.json")).unwrap(),
    )
    .unwrap();
    let mut d = arquivo::conversao::DadosJson {
        manifesto: json!({ "versao_formato": 16 }),
        projeto: original,
        desenhos: serde_json::Map::new(),
    };
    arquivo::conversao::de_16_para_17(&mut d).unwrap();
    arquivo::conversao::de_17_para_18(&mut d).unwrap();
    arquivo::conversao::de_18_para_19(&mut d).unwrap();
    arquivo::conversao::de_19_para_20(&mut d).unwrap();
    let antes = d.projeto.clone();
    arquivo::conversao::de_20_para_21(&mut d).unwrap();
    let mut esperado = antes;
    esperado["meta"]["versao_formato"] = json!(21);
    assert_eq!(d.projeto, esperado);
}

#[test]
fn diario_de_23_para_24_sobe_so_a_versao_do_registro_e_do_projeto_de_partida() {
    // A conversão 23 → 24 é só de versão: o registro do diário troca o número nas alterações de `meta`,
    // e o projeto de partida do cabeçalho troca o número em `meta`. O resto não se mexe.
    let mut registro = json!({"alteracoes": [
        {"tabela": "meta", "antes": {"versao_formato": 23}, "depois": {"versao_formato": 23}},
        {"tabela": "ambientes", "antes": null, "depois": {"nome": "Sala"}}
    ]});
    arquivo::conversao::de_23_para_24_registro(&mut registro).unwrap();
    assert_eq!(registro["alteracoes"][0]["antes"]["versao_formato"], 24);
    assert_eq!(registro["alteracoes"][0]["depois"]["versao_formato"], 24);
    assert_eq!(
        registro["alteracoes"][1],
        json!({"tabela": "ambientes", "antes": null, "depois": {"nome": "Sala"}})
    );

    let mut base = json!({"meta": {"versao_formato": 23, "outro": 1}});
    arquivo::conversao::de_23_para_24_base(&mut base).unwrap();
    assert_eq!(base, json!({"meta": {"versao_formato": 24, "outro": 1}}));

    // Um diário que não é de 23 não passa por esta conversão.
    let mut de_22 = json!({"alteracoes": [
        {"tabela": "meta", "antes": {"versao_formato": 22}, "depois": {"versao_formato": 22}}
    ]});
    assert!(arquivo::conversao::de_23_para_24_registro(&mut de_22).is_err());

    // De 23 a 24 o diário tem um passo só.
    let cadeia = arquivo::conversao::cadeia_de_diario(23, 24).expect("há a cadeia de 23 a 24");
    assert_eq!(cadeia.len(), 1);
}

#[test]
fn diario_de_24_para_25_sobe_so_a_versao_do_registro_e_do_projeto_de_partida() {
    // A conversão 24 → 25 é só de versão: o registro do diário troca o número nas alterações de `meta`,
    // e o projeto de partida do cabeçalho troca o número em `meta`. O resto não se mexe.
    let mut registro = json!({"alteracoes": [
        {"tabela": "meta", "antes": {"versao_formato": 24}, "depois": {"versao_formato": 24}},
        {"tabela": "comodos", "antes": null, "depois": {"nome": "Sala", "medidas_travadas": []}}
    ]});
    arquivo::conversao::de_24_para_25_registro(&mut registro).unwrap();
    assert_eq!(registro["alteracoes"][0]["antes"]["versao_formato"], 25);
    assert_eq!(registro["alteracoes"][0]["depois"]["versao_formato"], 25);
    assert_eq!(
        registro["alteracoes"][1],
        json!({"tabela": "comodos", "antes": null, "depois": {"nome": "Sala", "medidas_travadas": []}})
    );

    let mut base = json!({"meta": {"versao_formato": 24, "outro": 1}});
    arquivo::conversao::de_24_para_25_base(&mut base).unwrap();
    assert_eq!(base, json!({"meta": {"versao_formato": 25, "outro": 1}}));

    // Um diário que não é de 24 não passa por esta conversão.
    let mut de_23 = json!({"alteracoes": [
        {"tabela": "meta", "antes": {"versao_formato": 23}, "depois": {"versao_formato": 23}}
    ]});
    assert!(arquivo::conversao::de_24_para_25_registro(&mut de_23).is_err());

    // De 24 a 25 o diário tem um passo só.
    let cadeia = arquivo::conversao::cadeia_de_diario(24, 25).expect("há a cadeia de 24 a 25");
    assert_eq!(cadeia.len(), 1);
}

#[test]
fn diario_de_25_para_26_sobe_so_a_versao_do_registro_e_do_projeto_de_partida() {
    // A conversão 25 → 26 é só de versão (a vista de marcenaria e a cota a chapa são novas, nenhum
    // arquivo antigo as tem): o registro do diário troca o número nas alterações de `meta`, e o projeto
    // de partida do cabeçalho troca o número em `meta`. O resto não se mexe.
    let mut registro = json!({"alteracoes": [
        {"tabela": "meta", "antes": {"versao_formato": 25}, "depois": {"versao_formato": 25}},
        {"tabela": "comodos", "antes": null, "depois": {"nome": "Sala", "medidas_travadas": []}}
    ]});
    arquivo::conversao::de_25_para_26_registro(&mut registro).unwrap();
    assert_eq!(registro["alteracoes"][0]["antes"]["versao_formato"], 26);
    assert_eq!(registro["alteracoes"][0]["depois"]["versao_formato"], 26);
    assert_eq!(
        registro["alteracoes"][1],
        json!({"tabela": "comodos", "antes": null, "depois": {"nome": "Sala", "medidas_travadas": []}})
    );

    let mut base = json!({"meta": {"versao_formato": 25, "outro": 1}});
    arquivo::conversao::de_25_para_26_base(&mut base).unwrap();
    assert_eq!(base, json!({"meta": {"versao_formato": 26, "outro": 1}}));

    // Um diário que não é de 25 não passa por esta conversão.
    let mut de_24 = json!({"alteracoes": [
        {"tabela": "meta", "antes": {"versao_formato": 24}, "depois": {"versao_formato": 24}}
    ]});
    assert!(arquivo::conversao::de_25_para_26_registro(&mut de_24).is_err());

    // De 25 a 26 o diário tem um passo só.
    let cadeia = arquivo::conversao::cadeia_de_diario(25, 26).expect("há a cadeia de 25 a 26");
    assert_eq!(cadeia.len(), 1);
}

#[test]
fn diario_de_26_para_27_sobe_so_a_versao_do_registro_e_do_projeto_de_partida() {
    // A conversão 26 → 27 é só de versão (a impressão digital do arquivo recebido é nova, nenhum arquivo
    // da versão 26 a tem): o registro do diário troca o número nas alterações de `meta`, e o projeto de
    // partida do cabeçalho troca o número em `meta`. O resto não se mexe.
    let mut registro = json!({"alteracoes": [
        {"tabela": "meta", "antes": {"versao_formato": 26}, "depois": {"versao_formato": 26}},
        {"tabela": "malhas", "antes": null, "depois": {"nome": "Cadeira", "arquivo_original": null}}
    ]});
    arquivo::conversao::de_26_para_27_registro(&mut registro).unwrap();
    assert_eq!(registro["alteracoes"][0]["antes"]["versao_formato"], 27);
    assert_eq!(registro["alteracoes"][0]["depois"]["versao_formato"], 27);
    assert_eq!(
        registro["alteracoes"][1],
        json!({"tabela": "malhas", "antes": null, "depois": {"nome": "Cadeira", "arquivo_original": null}})
    );

    let mut base = json!({"meta": {"versao_formato": 26, "outro": 1}});
    arquivo::conversao::de_26_para_27_base(&mut base).unwrap();
    assert_eq!(base, json!({"meta": {"versao_formato": 27, "outro": 1}}));

    // Um diário que não é de 26 não passa por esta conversão.
    let mut de_25 = json!({"alteracoes": [
        {"tabela": "meta", "antes": {"versao_formato": 25}, "depois": {"versao_formato": 25}}
    ]});
    assert!(arquivo::conversao::de_26_para_27_registro(&mut de_25).is_err());

    // De 26 a 27 o diário tem um passo só.
    let cadeia = arquivo::conversao::cadeia_de_diario(26, 27).expect("há a cadeia de 26 a 27");
    assert_eq!(cadeia.len(), 1);
}

#[test]
fn diario_de_27_para_28_sobe_so_a_versao_do_registro_e_do_projeto_de_partida() {
    // A conversão 27 → 28 é só de versão (a pintura do modelo livre cita o material pelo nome, e nenhum
    // arquivo da versão 27 cita): o registro do diário troca o número nas alterações de `meta`, e o projeto
    // de partida do cabeçalho troca o número em `meta`. O resto não se mexe.
    let mut registro = json!({"alteracoes": [
        {"tabela": "meta", "antes": {"versao_formato": 27}, "depois": {"versao_formato": 27}},
        {"tabela": "malhas", "antes": null, "depois": {"nome": "Caixa", "arquivo_original": null}}
    ]});
    arquivo::conversao::de_27_para_28_registro(&mut registro).unwrap();
    assert_eq!(registro["alteracoes"][0]["antes"]["versao_formato"], 28);
    assert_eq!(registro["alteracoes"][0]["depois"]["versao_formato"], 28);
    assert_eq!(
        registro["alteracoes"][1],
        json!({"tabela": "malhas", "antes": null, "depois": {"nome": "Caixa", "arquivo_original": null}})
    );

    let mut base = json!({"meta": {"versao_formato": 27, "outro": 1}});
    arquivo::conversao::de_27_para_28_base(&mut base).unwrap();
    assert_eq!(base, json!({"meta": {"versao_formato": 28, "outro": 1}}));

    // Um diário que não é de 27 não passa por esta conversão.
    let mut de_26 = json!({"alteracoes": [
        {"tabela": "meta", "antes": {"versao_formato": 26}, "depois": {"versao_formato": 26}}
    ]});
    assert!(arquivo::conversao::de_27_para_28_registro(&mut de_26).is_err());

    // De 27 a 28 o diário tem um passo só.
    let cadeia = arquivo::conversao::cadeia_de_diario(27, 28).expect("há a cadeia de 27 a 28");
    assert_eq!(cadeia.len(), 1);
}

#[test]
fn diario_de_28_para_29_sobe_so_a_versao_do_registro_e_do_projeto_de_partida() {
    // A conversão 28 → 29 é só de versão (o caminho da tubulação é opcional e ausente nos arquivos da 28):
    // o registro do diário troca o número nas alterações de `meta`, e o projeto de partida troca o número em
    // `meta`. O resto não se mexe.
    let mut registro = json!({"alteracoes": [
        {"tabela": "meta", "antes": {"versao_formato": 28}, "depois": {"versao_formato": 28}},
        {"tabela": "pontos", "antes": null, "depois": {"tipo": "tomada_baixa", "cano": []}}
    ]});
    arquivo::conversao::de_28_para_29_registro(&mut registro).unwrap();
    assert_eq!(registro["alteracoes"][0]["antes"]["versao_formato"], 29);
    assert_eq!(registro["alteracoes"][0]["depois"]["versao_formato"], 29);
    assert_eq!(
        registro["alteracoes"][1],
        json!({"tabela": "pontos", "antes": null, "depois": {"tipo": "tomada_baixa", "cano": []}})
    );

    let mut base = json!({"meta": {"versao_formato": 28, "outro": 1}});
    arquivo::conversao::de_28_para_29_base(&mut base).unwrap();
    assert_eq!(base, json!({"meta": {"versao_formato": 29, "outro": 1}}));

    // Um diário que não é de 28 não passa por esta conversão.
    let mut de_27 = json!({"alteracoes": [
        {"tabela": "meta", "antes": {"versao_formato": 27}, "depois": {"versao_formato": 27}}
    ]});
    assert!(arquivo::conversao::de_28_para_29_registro(&mut de_27).is_err());

    // De 28 a 29 o diário tem um passo só.
    let cadeia = arquivo::conversao::cadeia_de_diario(28, 29).expect("há a cadeia de 28 a 29");
    assert_eq!(cadeia.len(), 1);
}

#[test]
fn diario_de_29_para_30_sobe_so_a_versao_do_registro_e_do_projeto_de_partida() {
    // A conversão 29 → 30 é só de versão (quadro, potência, letras, eletrodutos e a opção de dados e TV são
    // opcionais e ausentes nos arquivos da 29): o registro do diário troca o número nas alterações de `meta`, e o
    // projeto de partida troca o número em `meta`. O resto não se mexe.
    let mut registro = json!({"alteracoes": [
        {"tabela": "meta", "antes": {"versao_formato": 29}, "depois": {"versao_formato": 29}},
        {"tabela": "pontos", "antes": null, "depois": {"tipo": "interruptor", "comandos": ["a"]}}
    ]});
    arquivo::conversao::de_29_para_30_registro(&mut registro).unwrap();
    assert_eq!(registro["alteracoes"][0]["antes"]["versao_formato"], 30);
    assert_eq!(registro["alteracoes"][0]["depois"]["versao_formato"], 30);
    assert_eq!(
        registro["alteracoes"][1],
        json!({"tabela": "pontos", "antes": null, "depois": {"tipo": "interruptor", "comandos": ["a"]}})
    );

    let mut base = json!({"meta": {"versao_formato": 29, "outro": 1}});
    arquivo::conversao::de_29_para_30_base(&mut base).unwrap();
    assert_eq!(base, json!({"meta": {"versao_formato": 30, "outro": 1}}));

    // Um diário que não é de 29 não passa por esta conversão.
    let mut de_28 = json!({"alteracoes": [
        {"tabela": "meta", "antes": {"versao_formato": 28}, "depois": {"versao_formato": 28}}
    ]});
    assert!(arquivo::conversao::de_29_para_30_registro(&mut de_28).is_err());

    // De 29 a 30 o diário tem um passo só.
    let cadeia = arquivo::conversao::cadeia_de_diario(29, 30).expect("há a cadeia de 29 a 30");
    assert_eq!(cadeia.len(), 1);
}

#[test]
fn diario_de_30_para_31_sobe_so_a_versao_do_registro_e_do_projeto_de_partida() {
    // A conversão 30 → 31 é só de versão (as tabelas da ponte são novas e ausentes nos arquivos da 30): o
    // registro do diário troca o número nas alterações de `meta`, e o projeto de partida troca o número em
    // `meta`. O resto não se mexe.
    let mut registro = json!({"alteracoes": [
        {"tabela": "meta", "antes": {"versao_formato": 30}, "depois": {"versao_formato": 30}},
        {"tabela": "remessas", "antes": null, "depois": {"id": "rem-1", "data": "2026-12-31", "blocos_da_marcenaria": [0, 1]}}
    ]});
    arquivo::conversao::de_30_para_31_registro(&mut registro).unwrap();
    assert_eq!(registro["alteracoes"][0]["antes"]["versao_formato"], 31);
    assert_eq!(registro["alteracoes"][0]["depois"]["versao_formato"], 31);
    assert_eq!(
        registro["alteracoes"][1],
        json!({"tabela": "remessas", "antes": null, "depois": {"id": "rem-1", "data": "2026-12-31", "blocos_da_marcenaria": [0, 1]}})
    );

    let mut base = json!({"meta": {"versao_formato": 30, "outro": 1}});
    arquivo::conversao::de_30_para_31_base(&mut base).unwrap();
    assert_eq!(base, json!({"meta": {"versao_formato": 31, "outro": 1}}));

    // Um diário que não é de 30 não passa por esta conversão.
    let mut de_29 = json!({"alteracoes": [
        {"tabela": "meta", "antes": {"versao_formato": 29}, "depois": {"versao_formato": 29}}
    ]});
    assert!(arquivo::conversao::de_30_para_31_registro(&mut de_29).is_err());

    // De 30 a 31 o diário tem um passo só.
    let cadeia = arquivo::conversao::cadeia_de_diario(30, 31).expect("há a cadeia de 30 a 31");
    assert_eq!(cadeia.len(), 1);
}
