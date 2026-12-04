//! Conversão entre versões do formato em cadeia (N → N+1), testada com versões de mentira:
//! a lista real (1 → 2) é testada em `formato_v1.rs`.

mod comum;

use std::collections::BTreeMap;

use arquivo::conversao::{CONVERSOES, Conversao, DadosJson, converter_em_cadeia};
use arquivo::*;
use comum::*;
use modelo::VERSAO_FORMATO;
use serde_json::{Value, json};

/// Um "arquivo da versão 1 de mentira": o nome do projeto ficava em `meta.titulo` e os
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
    // O manifesto de mentira diz versão 1 (a cadeia de mentira vai de 1 a 3; o `meta` do
    // projeto fica na versão atual, que é a que o modelo exige no fim).
    let mut manifesto: Value = serde_json::from_slice(&atuais[0].bytes).unwrap();
    manifesto["versao_formato"] = json!(1);
    vec![
        Entrada {
            nome: "manifesto.json".into(),
            bytes: serde_json::to_vec_pretty(&manifesto).unwrap(),
        },
        Entrada {
            nome: "projeto.json".into(),
            bytes: serde_json::to_vec_pretty(&projeto).unwrap(),
        },
    ]
}

/// 1 → 2: `meta.titulo` vira `meta.nome`.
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

/// 2 → 3: os desenhos saem de `projeto.json` para entradas próprias.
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
        de: 2,
        converter: de_2_para_3,
    },
    Conversao {
        de: 1,
        converter: de_1_para_2,
    },
];

#[test]
fn lista_real_so_tem_a_conversao_de_1_para_2() {
    assert_eq!(CONVERSOES.len(), 1);
    assert_eq!(CONVERSOES[0].de, 1);
    assert_eq!(VERSAO_FORMATO, 2);
}

#[test]
fn cadeia_de_mentira_converte_antes_do_modelo() {
    let lido =
        Pacote::de_entradas_com_conversoes(entradas_antigas(), &Limites::default(), 3, CADEIA)
            .unwrap();
    assert_eq!(lido.projeto, projeto_completo());
    // O manifesto lido já fala da versão de destino.
    assert_eq!(lido.manifesto.versao_formato, 3);
    assert_eq!(lido.manifesto.id_projeto, manifesto_fixo().id_projeto);
}

#[test]
fn sem_conversao_o_arquivo_antigo_de_mentira_nao_abre() {
    // Prova de que a conversão é que conserta: sem ela o modelo recusa.
    assert!(matches!(
        Pacote::de_entradas_com_conversoes(entradas_antigas(), &Limites::default(), 1, &[]),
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
            3,
            so_o_primeiro
        ),
        Err(ErroPacote::ConversaoAusente { de: 2 })
    ));
}

#[test]
fn conversao_que_falha() {
    let cadeia = [
        Conversao {
            de: 1,
            converter: de_1_para_2,
        },
        Conversao {
            de: 2,
            converter: falha,
        },
    ];
    match Pacote::de_entradas_com_conversoes(entradas_antigas(), &Limites::default(), 3, &cadeia) {
        Err(ErroPacote::ConversaoFalhou { de, motivo }) => {
            assert_eq!(de, 2);
            assert_eq!(motivo, "conversão de mentira falhou");
        }
        outro => panic!("{outro:?}"),
    }
}

#[test]
fn mais_nova_que_o_destino_e_recusada() {
    assert!(matches!(
        Pacote::de_entradas_com_conversoes(entradas_antigas(), &Limites::default(), 0, CADEIA),
        Err(ErroPacote::VersaoMaisNova {
            arquivo: 1,
            programa: 0
        })
    ));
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
