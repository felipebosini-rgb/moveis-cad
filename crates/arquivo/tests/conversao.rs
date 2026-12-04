//! Conversão entre versões do formato em cadeia (N → N+1), testada com versões de mentira
//! (1000, 1001 e 1002, bem acima das reais, para não colidir com a conversão real 1 → 2, que
//! tem testes próprios nos fim deste arquivo e em `formato_v1.rs`).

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
fn lista_real_tem_so_a_conversao_1_para_2() {
    assert_eq!(VERSAO_FORMATO, 2);
    assert_eq!(CONVERSOES.len(), 1);
    assert_eq!(CONVERSOES[0].de, 1);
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
