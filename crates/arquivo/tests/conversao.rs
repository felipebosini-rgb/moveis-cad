//! Conversão entre versões do formato em cadeia (N → N+1), testada com versões de mentira
//! (1000, 1001 e 1002, bem acima das reais, para não colidir com as conversões reais 1 → 2 e
//! 2 → 3, que têm testes próprios no fim deste arquivo e em `formato_v1.rs` e `formato_v2.rs`).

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
fn lista_real_tem_as_conversoes_1_para_2_2_para_3_3_para_4_e_4_para_5() {
    assert_eq!(VERSAO_FORMATO, 5);
    assert_eq!(CONVERSOES.len(), 4);
    assert_eq!(CONVERSOES[0].de, 1);
    assert_eq!(CONVERSOES[1].de, 2);
    assert_eq!(CONVERSOES[2].de, 3);
    assert_eq!(CONVERSOES[3].de, 4);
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
        "chapas": {}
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
        projeto: json!({"meta": {"nome": "x", "versao_formato": 3}, "paredes": {}}),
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

// ---- A conversão real 4 → 5 ---------------------------------------------------------------

use arquivo::conversao::de_4_para_5 as real_4_para_5;

fn receita_v4() -> Value {
    json!({
        "motor": 1,
        "caixa": {"largura": 6000},
        "interior": {"no": 1, "conteudo": {"Livre": []}},
        "frentes": [{"no": 2}],
        "padrao": {},
        "proximo_no": 3
    })
}

fn dados_v4() -> DadosJson {
    DadosJson {
        manifesto: json!({"formato": NOME_FORMATO, "versao_formato": 4}),
        projeto: json!({
            "meta": {"nome": "x", "versao_formato": 4},
            "moveis": {
                "m1": {"nome": "com receita", "receita": receita_v4()},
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
fn conversao_real_4_para_5_poe_caixa_interior_e_frentes_em_um_trecho() {
    let original = dados_v4();
    let mut d = original.clone();
    converter_em_cadeia(&mut d, 4, 5, CONVERSOES).unwrap();
    assert_eq!(d.manifesto["versao_formato"], json!(5));
    assert_eq!(d.projeto["meta"]["versao_formato"], json!(5));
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
    converter_em_cadeia(&mut d, 5, 5, CONVERSOES).unwrap();
    assert_eq!(d, antes);
}

#[test]
fn conversao_real_4_para_5_falha_sem_mexer_em_nada() {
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
        let mut d = dados_v4();
        estraga(&mut d);
        let antes = d.clone();
        let erro = real_4_para_5(&mut d).unwrap_err();
        assert!(erro.contains(trecho), "{nome}: {erro}");
        assert_eq!(d, antes, "{nome}: não pode deixar o JSON pela metade");
    }
}

#[test]
fn conversao_real_4_para_5_que_falha_vira_erro_do_pacote() {
    let mut d = dados_v4();
    d.projeto["moveis"]["m1"]["receita"]
        .as_object_mut()
        .unwrap()
        .remove("interior");
    let antes = d.clone();
    match converter_em_cadeia(&mut d, 4, 5, CONVERSOES) {
        Err(ErroPacote::ConversaoFalhou { de: 4, motivo }) => {
            assert!(
                motivo.contains("m1") && motivo.contains("interior"),
                "{motivo}"
            );
        }
        outro => panic!("{outro:?}"),
    }
    assert_eq!(d.projeto, antes.projeto);
}

/// O registro completo da versão 4 (alterações de todas as tabelas) vira, pela conversão do
/// diário, exatamente o registro completo atual; ele lê como `Registro`, e converter de novo
/// falha sem mexer em nada (o `meta` já está na versão 5).
#[test]
fn registro_completo_v4_converte_para_o_registro_completo_atual() {
    let texto = std::fs::read_to_string(dados("registro-completo-v4.json")).unwrap();
    let mut v: Value = serde_json::from_str(&texto).unwrap();
    arquivo::conversao::de_4_para_5_registro(&mut v).unwrap();
    let atual: Value =
        serde_json::from_str(&std::fs::read_to_string(dados("registro-completo.json")).unwrap())
            .unwrap();
    assert_eq!(v, atual);
    let lido: modelo::Registro = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(lido, registro_completo());

    let antes = v.clone();
    let erro = arquivo::conversao::de_4_para_5_registro(&mut v).unwrap_err();
    assert!(erro.contains("esperava 4"), "{erro}");
    assert_eq!(v, antes);
}
