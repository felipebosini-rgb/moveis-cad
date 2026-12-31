//! Projeto de exemplo com pelo menos um objeto em cada tabela, com identificadores fixos.
#![allow(dead_code)]

pub mod completo;
pub mod v5;

use std::collections::BTreeMap;

use modelo::*;

/// Códigos externos de exemplo: um sistema só.
pub fn codigos(sistema: &str, codigo: &str) -> BTreeMap<String, String> {
    [(sistema.to_owned(), codigo.to_owned())].into()
}

/// Leva o JSON de um projeto da versão 3 do formato para a 4, como a conversão do pacote
/// `arquivo` faz: versão 4 em `meta` e as tabelas novas (`vistas` e `pranchas`) vazias. Os
/// arquivos de ouro da versão 3 não são regravados; os testes os leem por aqui.
pub fn projeto_v3_para_v4(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 3, "não é um projeto v3");
    v["meta"]["versao_formato"] = serde_json::json!(4);
    let objeto = v.as_object_mut().expect("projeto");
    objeto.insert("vistas".into(), serde_json::json!({}));
    objeto.insert("pranchas".into(), serde_json::json!({}));
    v
}

/// Leva o JSON de um projeto da versão 4 para a 5, como a conversão do pacote `arquivo` faz:
/// só o número da versão em `meta` muda (o sem fundo, o pistão e a folga de encaixe só
/// acrescentam). Os arquivos de ouro da versão 4 não são regravados; os testes os leem por aqui.
pub fn projeto_v4_para_v5(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 4, "não é um projeto v4");
    v["meta"]["versao_formato"] = serde_json::json!(5);
    v
}

/// Move `caixa`, `interior` e `frentes` de uma receita da versão 5 para `trechos: [..]`, como a
/// conversão 5 → 6 do pacote `arquivo` faz. Receita nula não muda.
fn receita_v5_para_v6(movel: &mut serde_json::Value) {
    let Some(receita) = movel.get_mut("receita").and_then(|r| r.as_object_mut()) else {
        return;
    };
    let mut trecho = serde_json::Map::new();
    for campo in ["caixa", "interior", "frentes"] {
        trecho.insert(campo.into(), receita.remove(campo).expect("receita v5"));
    }
    receita.insert("trechos".into(), serde_json::json!([trecho]));
}

/// Leva o JSON de um projeto da versão 5 para a 6, como a conversão do pacote `arquivo` faz:
/// versão 6 em `meta` e as receitas com `trechos`. Os arquivos de ouro das versões anteriores
/// não são regravados; os testes os leem por aqui.
pub fn projeto_v5_para_v6(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 5, "não é um projeto v5");
    v["meta"]["versao_formato"] = serde_json::json!(6);
    for movel in v["moveis"].as_object_mut().expect("moveis").values_mut() {
        receita_v5_para_v6(movel);
    }
    v
}

/// Leva o JSON de um projeto da versão 6 para a 7, como a conversão do pacote `arquivo` faz: só a
/// versão em `meta` muda (o `construcao` do gaveteiro é aditivo).
pub fn projeto_v6_para_v7(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 6, "não é um projeto v6");
    v["meta"]["versao_formato"] = serde_json::json!(7);
    v
}

/// Leva o JSON de um projeto da versão 7 para a 8, como a conversão do pacote `arquivo` faz: só a
/// versão em `meta` muda (a frente de correr, o trilho e o padrão de correr são aditivos).
pub fn projeto_v7_para_v16(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 7, "não é um projeto v7");
    v["meta"]["versao_formato"] = serde_json::json!(8);
    projeto_v30_para_v31(projeto_v29_para_v30(projeto_v28_para_v29(
        projeto_v27_para_v28(projeto_v26_para_v27(projeto_v25_para_v26(
            projeto_v24_para_v25(projeto_v23_para_v24(projeto_v22_para_v23(
                projeto_v21_para_v22(projeto_v20_para_v21(projeto_v19_para_v20(
                    projeto_v18_para_v19(projeto_v17_para_v18(projeto_v16_para_v17(
                        projeto_v15_para_v16(projeto_v14_para_v15(projeto_v13_para_v14(
                            projeto_v12_para_v13(projeto_v11_para_v12(projeto_v10_para_v11(
                                projeto_v9_para_v10(projeto_v8_para_v9(v)),
                            ))),
                        ))),
                    ))),
                ))),
            ))),
        ))),
    )))
}

/// 8 → 9 (cantos, F2a): só a versão muda; a receita de um trecho não ganha campo novo.
pub fn projeto_v8_para_v9(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 8, "não é um projeto v8");
    if let Some(moveis) = v["moveis"].as_object_mut() {
        for movel in moveis.values_mut() {
            let receita = &mut movel["receita"];
            let trechos = receita["trechos"].as_array().map_or(0, Vec::len);
            if trechos > 1 && receita.get("cantos").is_none() {
                receita["cantos"] = if trechos == 2 {
                    serde_json::json!([{"virada": "direita", "passa": "primeiro", "tipo": "cego", "regua": 0.0}])
                } else {
                    serde_json::json!([
                        {"virada": "esquerda", "passa": "segundo", "tipo": "cego", "regua": 0.0},
                        {"virada": "direita", "passa": "primeiro", "tipo": "cego", "regua": 0.0}
                    ])
                };
            }
        }
    }
    v["meta"]["versao_formato"] = serde_json::json!(9);
    v
}

/// 9 → 10 sobre o JSON de um projeto: só a versão de `meta` muda (a régua do canto de fábrica
/// vem pelo padrão do campo, não pela conversão).
pub fn projeto_v9_para_v10(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 9, "não é um projeto v9");
    v["meta"]["versao_formato"] = serde_json::json!(10);
    v
}

/// 10 → 11 sobre o JSON de um projeto: só a versão de `meta` muda (o reforço de canto de fábrica
/// vem pelo padrão do campo, não pela conversão).
pub fn projeto_v10_para_v11(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 10, "não é um projeto v10");
    v["meta"]["versao_formato"] = serde_json::json!(11);
    v
}

/// 11 → 12 sobre o JSON de um projeto: só a versão de `meta` muda (a porta de canto e a ferragem
/// de canto são campos novos e opcionais).
pub fn projeto_v11_para_v12(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 11, "não é um projeto v11");
    v["meta"]["versao_formato"] = serde_json::json!(12);
    v
}

/// 12 → 13 sobre o JSON de um projeto: só a versão de `meta` muda (o cabideiro é aditivo).
pub fn projeto_v12_para_v13(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 12, "não é um projeto v12");
    v["meta"]["versao_formato"] = serde_json::json!(13);
    v
}

/// 13 → 14 sobre o JSON de um projeto: só a versão de `meta` muda (o tamponamento é aditivo).
pub fn projeto_v13_para_v14(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 13, "não é um projeto v13");
    v["meta"]["versao_formato"] = serde_json::json!(14);
    v
}

/// 14 → 15 sobre o JSON de um projeto: só a versão de `meta` muda (o canto diagonal e a fita do
/// recorte são aditivos).
pub fn projeto_v14_para_v15(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 14, "não é um projeto v14");
    v["meta"]["versao_formato"] = serde_json::json!(15);
    v
}

/// 15 → 16 sobre o JSON de um projeto: só a versão de `meta` muda (o arremate é aditivo).
pub fn projeto_v15_para_v16(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 15, "não é um projeto v15");
    v["meta"]["versao_formato"] = serde_json::json!(16);
    v
}

/// 16 → 17 sobre o JSON de um projeto: tabelas `lajes`, `coberturas`, `escadas` vazias e versão 17.
pub fn projeto_v16_para_v17(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 16, "não é um projeto v16");
    if let Some(obj) = v.as_object_mut() {
        obj.entry("coberturas")
            .or_insert_with(|| serde_json::json!({}));
        obj.entry("escadas")
            .or_insert_with(|| serde_json::json!({}));
    }
    v["meta"]["versao_formato"] = serde_json::json!(17);
    v
}

/// 17 → 18 sobre o JSON de um projeto: tabela `pontos` vazia e versão 18.
pub fn projeto_v17_para_v18(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 17, "não é um projeto v17");
    if let Some(obj) = v.as_object_mut() {
        obj.entry("pontos").or_insert_with(|| serde_json::json!({}));
    }
    v["meta"]["versao_formato"] = serde_json::json!(18);
    v
}

/// 18 → 19 sobre o JSON de um projeto: variantes aditivas de `TipoDaVista` e versão 19.
pub fn projeto_v18_para_v19(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 18, "não é um projeto v18");
    v["meta"]["versao_formato"] = serde_json::json!(19);
    v
}

/// 19 → 20 sobre o JSON de um projeto: campos aditivos de quarentena/laudos e versão 20.
pub fn projeto_v19_para_v20(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 19, "não é um projeto v19");
    v["meta"]["versao_formato"] = serde_json::json!(20);
    v
}

/// 22 → 23 sobre o JSON de um projeto: tabela `modelos_livres` (ausente quando vazia) e versão 23.
/// Nenhum dado existente muda.
pub fn projeto_v22_para_v23(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 22, "não é um projeto v22");
    v["meta"]["versao_formato"] = serde_json::json!(23);
    v
}

/// 23 → 24 sobre o JSON de um projeto: o crédito do objeto do acervo (campo opcional, ausente nos
/// projetos antigos) e a versão 24. Nenhum dado existente muda.
pub fn projeto_v23_para_v24(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 23, "não é um projeto v23");
    v["meta"]["versao_formato"] = serde_json::json!(24);
    v
}

/// 24 → 25 sobre o JSON de um projeto: as medidas travadas do cômodo (campo opcional, ausente nos
/// projetos antigos) e a versão 25. Nenhum dado existente muda.
pub fn projeto_v24_para_v25(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 24, "não é um projeto v24");
    v["meta"]["versao_formato"] = serde_json::json!(25);
    v
}

/// 25 → 26 sobre o JSON de um projeto: a vista de detalhamento de marcenaria e a cota a chapa (nenhum
/// arquivo antigo as tem) e a versão 26. Nenhum dado existente muda.
pub fn projeto_v25_para_v26(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 25, "não é um projeto v25");
    v["meta"]["versao_formato"] = serde_json::json!(26);
    v
}

/// 26 → 27 sobre o JSON de um projeto: a impressão digital do arquivo recebido (campo opcional, ausente
/// nos projetos antigos) e a versão 27. Nenhum dado existente muda.
pub fn projeto_v26_para_v27(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 26, "não é um projeto v26");
    v["meta"]["versao_formato"] = serde_json::json!(27);
    v
}

/// 27 → 28 sobre o JSON de um projeto: a pintura do modelo livre (a face cita o material `mat-projeto:<id>`)
/// e a versão 28. Nenhum arquivo da versão 27 cita, então nenhum dado existente muda.
pub fn projeto_v27_para_v28(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 27, "não é um projeto v27");
    v["meta"]["versao_formato"] = serde_json::json!(28);
    v
}

/// 28 → 29 sobre o JSON de um projeto: o caminho da tubulação do ponto e os tipos de registro. Nenhum
/// arquivo da versão 28 tem o campo, então nenhum dado existente muda.
pub fn projeto_v28_para_v29(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 28, "não é um projeto v28");
    v["meta"]["versao_formato"] = serde_json::json!(29);
    v
}

/// 29 → 30 sobre o JSON de um projeto: a tabela de eletrodutos, a potência e as letras do ponto, o tipo
/// `quadro`, a opção do caderno de dados e TV em folha própria, e a versão 30. Nenhum arquivo da versão 29
/// tem os campos, então nenhum dado existente muda.
pub fn projeto_v29_para_v30(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 29, "não é um projeto v29");
    v["meta"]["versao_formato"] = serde_json::json!(30);
    v
}

/// 30 → 31 sobre o JSON de um projeto: só a versão de `meta` muda (as quatro tabelas da ponte são
/// aditivas e vazias nos projetos antigos).
pub fn projeto_v30_para_v31(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 30, "não é um projeto v30");
    v["meta"]["versao_formato"] = serde_json::json!(31);
    v
}

/// 21 → 22 sobre o JSON de um projeto: variante aditiva `Predio` de `EscopoDaVista` (corte do
/// prédio) e versão 22. Nenhum dado existente muda.
pub fn projeto_v21_para_v22(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 21, "não é um projeto v21");
    v["meta"]["versao_formato"] = serde_json::json!(22);
    v
}

/// 20 → 21 sobre o JSON de um projeto: variantes aditivas de `TipoDaVista` (planta de forro e
/// paginação de piso) e versão 21. Nenhum dado existente muda.
pub fn projeto_v20_para_v21(mut v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["meta"]["versao_formato"], 20, "não é um projeto v20");
    v["meta"]["versao_formato"] = serde_json::json!(21);
    v
}

/// A cadeia 6 → 7 → 8 → 9 → 10 sobre o JSON de um projeto.
pub fn projeto_v6_para_v16(v: serde_json::Value) -> serde_json::Value {
    projeto_v7_para_v16(projeto_v6_para_v7(v))
}

/// A cadeia 5 → 6 → 7 → 8 → 9 → 10 sobre o JSON de um projeto.
pub fn projeto_v5_para_v16(v: serde_json::Value) -> serde_json::Value {
    projeto_v6_para_v16(projeto_v5_para_v6(v))
}

/// A cadeia 4 → 5 → 6 → 7 → 8 → 9 → 10 sobre o JSON de um projeto.
pub fn projeto_v4_para_v16(v: serde_json::Value) -> serde_json::Value {
    projeto_v5_para_v16(projeto_v4_para_v5(v))
}

/// A cadeia 3 → 4 → 5 sobre o JSON de um projeto.
pub fn projeto_v3_para_v5(v: serde_json::Value) -> serde_json::Value {
    projeto_v4_para_v5(projeto_v3_para_v4(v))
}

/// A cadeia 3 → 4 → 5 → 6 → 7 → 8 → 9 → 10 sobre o JSON de um projeto.
pub fn projeto_v3_para_v16(v: serde_json::Value) -> serde_json::Value {
    projeto_v5_para_v16(projeto_v3_para_v5(v))
}

/// O projeto do arquivo de ouro v3 (texto), aberto como v16 (a versão atual).
pub fn projeto_de_json_v3(texto: &str) -> Projeto {
    let v: serde_json::Value = serde_json::from_str(texto).expect("json v3");
    serde_json::from_value(projeto_v3_para_v16(v)).expect("projeto v3 abre como v16")
}

/// O projeto do arquivo de ouro v4 (texto), aberto como v16 (a versão atual).
pub fn projeto_de_json_v4(texto: &str) -> Projeto {
    let v: serde_json::Value = serde_json::from_str(texto).expect("json v4");
    serde_json::from_value(projeto_v4_para_v16(v)).expect("projeto v4 abre como v16")
}

/// O projeto do arquivo de ouro v5 (texto), aberto como v16 (a versão atual).
pub fn projeto_de_json_v5(texto: &str) -> Projeto {
    let v: serde_json::Value = serde_json::from_str(texto).expect("json v5");
    serde_json::from_value(projeto_v5_para_v16(v)).expect("projeto v5 abre como v16")
}

/// O projeto do arquivo de ouro v6 (texto), aberto como v16 (a versão atual).
pub fn projeto_de_json_v6(texto: &str) -> Projeto {
    let v: serde_json::Value = serde_json::from_str(texto).expect("json v6");
    serde_json::from_value(projeto_v6_para_v16(v)).expect("projeto v6 abre como v16")
}

/// Passa de `de` para `de + 1` a versão do formato das alterações dos dados gerais (`meta`) de
/// um registro: elas levam a versão dentro, no antes e no depois.
fn registro_subir_versao(mut v: serde_json::Value, de: u64) -> serde_json::Value {
    for alteracao in v["alteracoes"].as_array_mut().expect("alteracoes") {
        if alteracao["tabela"] == "meta" {
            for lado in ["antes", "depois"] {
                assert_eq!(alteracao[lado]["versao_formato"], de);
                alteracao[lado]["versao_formato"] = serde_json::json!(de + 1);
            }
        }
    }
    v
}

/// Leva o JSON de um registro da versão 3 para a 4: as alterações dos dados gerais (`meta`)
/// levam a versão do formato dentro, e ela passa de 3 para 4.
pub fn registro_v3_para_v4(v: serde_json::Value) -> serde_json::Value {
    registro_subir_versao(v, 3)
}

/// O mesmo da 4 para a 5.
pub fn registro_v4_para_v5(v: serde_json::Value) -> serde_json::Value {
    registro_subir_versao(v, 4)
}

/// Leva o JSON de um registro da versão 5 para a 6: a versão em `meta` e as receitas dos móveis
/// alterados (`antes` e `depois`) passam a ter `trechos`.
pub fn registro_v5_para_v6(mut v: serde_json::Value) -> serde_json::Value {
    for alteracao in v["alteracoes"].as_array_mut().expect("alteracoes") {
        match alteracao["tabela"].as_str() {
            Some("meta") => {
                for lado in ["antes", "depois"] {
                    assert_eq!(alteracao[lado]["versao_formato"], 5);
                    alteracao[lado]["versao_formato"] = serde_json::json!(6);
                }
            }
            Some("moveis") => {
                for lado in ["antes", "depois"] {
                    receita_v5_para_v6(&mut alteracao[lado]);
                }
            }
            _ => {}
        }
    }
    v
}

/// Leva o JSON de um registro da versão 6 para a 7: só a versão das alterações de `meta` muda.
pub fn registro_v6_para_v7(v: serde_json::Value) -> serde_json::Value {
    registro_subir_versao(v, 6)
}

/// O mesmo da 7 para a 8.
pub fn registro_v7_para_v16(v: serde_json::Value) -> serde_json::Value {
    registro_v15_para_v16(registro_v14_para_v15(registro_v13_para_v14(
        registro_v12_para_v13(registro_v11_para_v12(registro_v10_para_v11(
            registro_v9_para_v10(registro_v8_para_v9(registro_subir_versao(v, 7))),
        ))),
    )))
}

/// 8 → 9 sobre o JSON de um registro: só a versão de `meta` muda.
pub fn registro_v8_para_v9(v: serde_json::Value) -> serde_json::Value {
    let mut v = registro_subir_versao(v, 8);
    for alteracao in v["alteracoes"].as_array_mut().expect("alteracoes") {
        if alteracao["tabela"] != "moveis" {
            continue;
        }
        for lado in ["antes", "depois"] {
            let receita = &mut alteracao[lado]["receita"];
            if receita.is_null() {
                continue;
            }
            let trechos = receita["trechos"].as_array().map_or(0, Vec::len);
            if trechos > 1 && receita.get("cantos").is_none() {
                receita["cantos"] = if trechos == 2 {
                    serde_json::json!([{"virada": "direita", "passa": "primeiro", "tipo": "cego", "regua": 0.0}])
                } else {
                    serde_json::json!([
                        {"virada": "esquerda", "passa": "segundo", "tipo": "cego", "regua": 0.0},
                        {"virada": "direita", "passa": "primeiro", "tipo": "cego", "regua": 0.0}
                    ])
                };
            }
        }
    }
    v
}

/// 9 → 10 sobre o JSON de um registro: só a versão de `meta` muda.
pub fn registro_v9_para_v10(v: serde_json::Value) -> serde_json::Value {
    registro_subir_versao(v, 9)
}

/// 10 → 11 sobre o JSON de um registro: só a versão de `meta` muda.
pub fn registro_v10_para_v11(v: serde_json::Value) -> serde_json::Value {
    registro_subir_versao(v, 10)
}

/// 11 → 12 sobre o JSON de um registro: só a versão de `meta` muda.
pub fn registro_v11_para_v12(v: serde_json::Value) -> serde_json::Value {
    registro_subir_versao(v, 11)
}

/// 12 → 13 sobre o JSON de um registro: só a versão de `meta` muda.
pub fn registro_v12_para_v13(v: serde_json::Value) -> serde_json::Value {
    registro_subir_versao(v, 12)
}

/// 13 → 14 sobre o JSON de um registro: só a versão de `meta` muda.
pub fn registro_v13_para_v14(v: serde_json::Value) -> serde_json::Value {
    registro_subir_versao(v, 13)
}

/// 14 → 15 sobre o JSON de um registro: só a versão de `meta` muda.
pub fn registro_v14_para_v15(v: serde_json::Value) -> serde_json::Value {
    registro_subir_versao(v, 14)
}

/// 15 → 16 sobre o JSON de um registro: só a versão de `meta` muda.
pub fn registro_v15_para_v16(v: serde_json::Value) -> serde_json::Value {
    // Da 15 até a atual, uma versão por vez.
    (15..modelo::VERSAO_FORMATO).fold(v, |v, de| registro_subir_versao(v, de.into()))
}

/// A cadeia 6 → 7 → 8 → 9 → 10 sobre o JSON de um registro.
pub fn registro_v6_para_v16(v: serde_json::Value) -> serde_json::Value {
    registro_v7_para_v16(registro_v6_para_v7(v))
}

/// A cadeia 5 → 6 → 7 → 8 → 9 → 10 sobre o JSON de um registro.
pub fn registro_v5_para_v16(v: serde_json::Value) -> serde_json::Value {
    registro_v6_para_v16(registro_v5_para_v6(v))
}

/// A cadeia 4 → 5 → 6 → 7 → 8 → 9 → 10 sobre o JSON de um registro.
pub fn registro_v4_para_v16(v: serde_json::Value) -> serde_json::Value {
    registro_v5_para_v16(registro_v4_para_v5(v))
}

/// A cadeia 3 → 4 → 5 sobre o JSON de um registro.
pub fn registro_v3_para_v5(v: serde_json::Value) -> serde_json::Value {
    registro_v4_para_v5(registro_v3_para_v4(v))
}

/// A cadeia 3 → 4 → 5 → 6 → 7 → 8 → 9 → 10 sobre o JSON de um registro.
pub fn registro_v3_para_v16(v: serde_json::Value) -> serde_json::Value {
    registro_v5_para_v16(registro_v3_para_v5(v))
}

/// O registro do arquivo de ouro v3 (texto), lido como v13 (a versão atual).
pub fn registro_de_json_v3(texto: &str) -> Registro {
    let v: serde_json::Value = serde_json::from_str(texto).expect("json v3");
    serde_json::from_value(registro_v3_para_v16(v)).expect("registro v3 abre como v16")
}

/// O registro do arquivo de ouro v4 (texto), lido como v13 (a versão atual).
pub fn registro_de_json_v4(texto: &str) -> Registro {
    let v: serde_json::Value = serde_json::from_str(texto).expect("json v4");
    serde_json::from_value(registro_v4_para_v16(v)).expect("registro v4 abre como v16")
}

/// O registro do arquivo de ouro v5 (texto), lido como v13 (a versão atual).
pub fn registro_de_json_v5(texto: &str) -> Registro {
    let v: serde_json::Value = serde_json::from_str(texto).expect("json v5");
    serde_json::from_value(registro_v5_para_v16(v)).expect("registro v5 abre como v16")
}

/// O registro do arquivo de ouro v6 (texto), lido como v13 (a versão atual).
pub fn registro_de_json_v6(texto: &str) -> Registro {
    let v: serde_json::Value = serde_json::from_str(texto).expect("json v6");
    serde_json::from_value(registro_v6_para_v16(v)).expect("registro v6 abre como v16")
}

/// Tira de um JSON de hoje (projeto ou registro) o que a versão 5 acrescentou **sem mudar nada
/// do que já estava gravado**, para compará-lo com um arquivo de ouro das versões 3 e 4, que
/// não o têm:
///
/// - `folga_de_encaixe` do padrão construtivo (abre com os 5 mm iniciais quando falta);
/// - `pistao` da frente basculante, o ajuste de ferragem do tipo pistão do aéreo e o item de
///   ferragem do pistão do catálogo ([`PISTAO`]);
/// - o balcão de pia sem fundo ([`completo::PIA`]) e a contagem de móveis numerados que o
///   inclui (`proximo_numero_movel` volta de 5 para 4).
///
/// A variante `Fundo::SemFundo` não precisa de tratamento: só aparece nesse balcão.
pub fn sem_o_que_a_v5_acrescenta(valor: &mut serde_json::Value) {
    use serde_json::Value;
    let pia = id::<Movel>(completo::PIA).to_string();
    let pistao = id::<ItemFerragem>(PISTAO).to_string();
    fn andar(v: &mut Value, pia: &str, pistao: &str) {
        match v {
            Value::Object(mapa) => {
                mapa.remove("folga_de_encaixe");
                mapa.remove("pistao");
                for (chave, filho) in mapa.iter_mut() {
                    // As tabelas são mapas de UUID para objeto: tira só as que a v5 acrescentou.
                    match (chave.as_str(), filho) {
                        ("moveis", Value::Object(t)) => {
                            t.remove(pia);
                        }
                        ("itens_ferragem", Value::Object(t)) => {
                            t.remove(pistao);
                        }
                        ("ajustes", Value::Array(l)) => {
                            l.retain(|a| a["alvo"]["valor"]["tipo"] != "pistao");
                        }
                        ("proximo_numero_movel", f) if *f == 5 => *f = Value::from(4),
                        _ => {}
                    }
                }
                for filho in mapa.values_mut() {
                    andar(filho, pia, pistao);
                }
            }
            Value::Array(itens) => {
                for item in itens {
                    andar(item, pia, pistao);
                }
            }
            _ => {}
        }
    }
    andar(valor, &pia, &pistao);
}

/// O [`Registro`] de hoje sem o que a versão 5 acrescentou ([`sem_o_que_a_v5_acrescenta`]).
pub fn registro_sem_o_que_a_v5_acrescenta(r: &Registro) -> Registro {
    let mut v = serde_json::to_value(r).unwrap();
    sem_o_que_a_v5_acrescenta(&mut v);
    serde_json::from_value(v).expect("o registro sem o que a v5 acrescentou é válido")
}

/// O [`Projeto`] de um JSON de hoje sem o que a versão 5 acrescentou
/// ([`sem_o_que_a_v5_acrescenta`]): o que os arquivos de ouro das versões 3 e 4, abertos pela
/// conversão, devem ser.
pub fn projeto_sem_o_que_a_v5_acrescenta(p: &Projeto) -> Projeto {
    let mut v = serde_json::to_value(p).unwrap();
    sem_o_que_a_v5_acrescenta(&mut v);
    serde_json::from_value(v).expect("o projeto sem o que a v5 acrescentou é válido")
}

/// Identificador determinístico.
pub fn id<T>(n: u128) -> Id<T> {
    Id::de_uuid(Uuid::from_u128(n))
}

/// Medida em mm (aceita decimais).
pub fn mm(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida de teste")
}

pub const ETIQUETA: u128 = 1;
pub const TEXTURA: u128 = 2;
pub const MALHA_GLB: u128 = 3;
pub const MDF15: u128 = 10;
pub const MDF6: u128 = 11;
pub const FITA: u128 = 12;
pub const COLA: u128 = 13;
pub const MDF18: u128 = 14;
pub const MINIFIX: u128 = 20;
pub const CAVILHA: u128 = 21;
pub const PARAFUSO: u128 = 22;
pub const DOBRADICA: u128 = 23;
pub const CORREDICA: u128 = 24;
pub const SUPORTE: u128 = 25;
pub const PUXADOR: u128 = 26;
pub const PISTAO: u128 = 27;
pub const COZINHA: u128 = 30;
pub const NIVEL: u128 = 33;
pub const COMODO: u128 = 34;
pub const PISO: u128 = 35;
pub const FORRO: u128 = 36;
pub const PAREDE: u128 = 31;
pub const JANELA: u128 = 32;
pub const BALCAO: u128 = 40;
pub const LATERAL: u128 = 41;
pub const PORTA: u128 = 42;
pub const NICHO: u128 = 43;
pub const DOBRADICA_APLICADA: u128 = 50;
pub const OBJ_MALHA: u128 = 60;
pub const PLANTA: u128 = 70;
pub const FOLHA: u128 = 71;
pub const CENA: u128 = 80;
pub const AVISO: u128 = 90;

pub fn etiqueta() -> Etiqueta {
    Etiqueta {
        nome: "Marcenaria".into(),
        cor: [200, 120, 40],
        visivel: true,
    }
}

pub fn material_chapa(nome: &str, codigo: &str, espessura: f64) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 3,
        codigos_externos: codigos("marcenaria_app", &format!("MA-{codigo}")),
        tipo: TipoMaterial::Chapa {
            espessura: mm(espessura),
            comprimento: mm(2750.0),
            largura: mm(1850.0),
            tem_veio: false,
            refilo: mm(10.0),
        },
        cor: Some([250, 250, 250]),
        textura: None,
        aparencia: None,
    }
}

pub fn fita() -> Material {
    Material {
        nome: "Fita branca 22 x 1".into(),
        codigo: "FT-BR-22".into(),
        revisao: 1,
        codigos_externos: BTreeMap::new(),
        tipo: TipoMaterial::Fita {
            largura: mm(22.0),
            espessura: mm(1.0),
            combina_com: Some("MDF-BR-15".into()),
        },
        cor: Some([250, 250, 250]),
        textura: None,
        aparencia: None,
    }
}

pub fn item(nome: &str, codigo: &str, regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
        forma: Default::default(),
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 2,
        tipo: nome.to_lowercase(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: [
            ("marcenaria_app".to_owned(), format!("MA-{codigo}")),
            ("erp".to_owned(), format!("ERP-{codigo}")),
        ]
        .into(),
        regra,
        conferido_em: None,
    }
}

pub fn ambiente() -> Ambiente {
    Ambiente {
        codigo: 0,
        nome: "Cozinha".into(),
        pe_direito: 2600.0,
        ordem: 1,
        nivel: Some(id(NIVEL)),
        etiquetas: vec![id(ETIQUETA)],
    }
}

pub fn nivel() -> Nivel {
    Nivel {
        nome: "Térreo".into(),
        elevacao: 0.0,
        pe_direito: 2700.0,
        ordem: 0,
        etiquetas: vec![id(ETIQUETA)],
    }
}

/// Cômodo em L (6 pontos): 3200 × 2000 mais um braço de 1000 × 1500, área 8 900 000 mm².
pub fn comodo() -> Comodo {
    Comodo {
        nome: "Cozinha".into(),
        nivel: id(NIVEL),
        ambiente: Some(id(COZINHA)),
        contorno: vec![
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(3200.5, 0.0),
            PontoPlanta::novo(3200.5, 2000.0),
            PontoPlanta::novo(1000.0, 2000.0),
            PontoPlanta::novo(1000.0, 3500.0),
            PontoPlanta::novo(0.0, 3500.0),
        ],
        pe_direito: None,
        etiquetas: vec![id(ETIQUETA)],
        medidas_travadas: Vec::new(),
    }
}

pub fn piso() -> Piso {
    Piso {
        comodo: id(COMODO),
        acabamento: "Porcelanato 90x90".into(),
        material: None,
        espessura: 12.5,
        contorno: None,
        fase: Fase::Construir,
        etiquetas: vec![id(ETIQUETA)],
    }
}

pub fn forro() -> Forro {
    Forro {
        comodo: id(COMODO),
        acabamento: "Gesso liso".into(),
        material: None,
        altura: 2600.0,
        espessura: 12.5,
        contorno: None,
        fase: Fase::Existente,
        etiquetas: vec![],
    }
}

pub fn parede() -> Parede {
    Parede {
        ambiente: id(COZINHA),
        nivel: None,
        inicio: PontoPlanta::novo(0.0, 0.0),
        fim: PontoPlanta::novo(3200.5, 0.0),
        espessura: 150.0,
        altura: 2600.0,
        lado_referencia: LadoReferencia::Esquerdo,
        fase: Fase::Existente,
        etiquetas: vec![id(ETIQUETA)],
        material_face_esquerda: None,
        material_face_direita: None,
    }
}

pub fn janela() -> Abertura {
    Abertura {
        parede: id(PAREDE),
        tipo: TipoAbertura::Janela,
        posicao: 1200.0,
        largura: 1000.0,
        altura: 1100.0,
        peitoril: 1100.0,
        sentido: Some(SentidoAbertura {
            dobradica: LadoPorta::Direita,
            abre_para_referencia: true,
        }),
        detalhe: None,
        fase: Fase::Existente,
        etiquetas: vec![],
    }
}

pub fn receita() -> Receita {
    let padrao = PadraoConstrutivo {
        itens: ItensPadrao {
            minifix: Some(id(MINIFIX)),
            cavilha: Some(id(CAVILHA)),
            parafuso: Some(id(PARAFUSO)),
            suporte_prateleira: Some(id(SUPORTE)),
            tubo_cabideiro: None,
            suporte_cabideiro: None,
        },
        ..PadraoConstrutivo::default()
    };
    Receita {
        cantos: Vec::new(),
        motor: 1,
        trechos: vec![Trecho {
            acabamentos: Default::default(),
            caixa: Caixa {
                largura: mm(1200.0),
                altura: mm(720.0),
                profundidade: mm(560.0),
                material_caixa: id(MDF15),
                material_fundo: id(MDF6),
                material_frente: id(MDF18),
                material_fita_caixa: Some(id(FITA)),
                material_fita_frente: Some(id(FITA)),
                tampo: Tampo::Travessas { largura: mm(80.0) },
                base: Base::Pes {
                    altura: mm(100.0),
                    recuo_rodape: mm(50.0),
                },
                lateral_a_vista: [false, true],
            },
            interior: Vao {
                no: 0,
                conteudo: Conteudo::Dividido {
                    sentido: Sentido::Vertical,
                    partes: vec![
                        Parte::nova(
                            Tamanho::Fixo(mm(400.0)),
                            Vao {
                                no: 1,
                                conteudo: Conteudo::Livre(vec![Item::Gaveteiro {
                                    no: 3,
                                    frentes: vec![
                                        Tamanho::Fixo(mm(140.0)),
                                        Tamanho::Fixo(mm(140.0)),
                                        Tamanho::Proporcao(1),
                                    ],
                                    corredica: id(CORREDICA),
                                    puxador: Some(id(PUXADOR)),
                                    construcao: Default::default(),
                                }]),
                            },
                        ),
                        Parte::nova(
                            Tamanho::Proporcao(1),
                            Vao {
                                no: 2,
                                conteudo: Conteudo::Livre(vec![
                                    Item::PrateleirasRegulaveis {
                                        no: 4,
                                        quantidade: 1,
                                        recuo: mm(20.0),
                                    },
                                    Item::PrateleiraFixa {
                                        no: 6,
                                        altura: Tamanho::Fixo(mm(300.5)),
                                    },
                                ]),
                            },
                        ),
                    ],
                },
            },
            frentes: vec![Frente {
                ligacao: None,
                no: 5,
                cobre: vec![2],
                tipo: TipoFrente::ParDePortas,
                sobreposicao: Sobreposicao::Total,
                dobradica: Some(id(DOBRADICA)),
                puxador: Some(id(PUXADOR)),
                pistao: None,
                correr: None,
            }],
        }],
        padrao,
        proximo_no: 7,
    }
}

pub fn chave_porta() -> Chave {
    Chave::nova(5, Papel::Porta, 0)
}

/// A primeira dobradiça da porta: une a lateral esquerda (calço) à porta (caneco).
pub fn chave_dobradica() -> ChaveFerragem {
    ChaveFerragem::juncao(
        TipoFerragem::Dobradica,
        Chave::nova(0, Papel::LateralEsquerda, 0),
        chave_porta(),
        0,
    )
}

pub fn ajustes() -> Vec<Ajuste> {
    let porta = || Alvo::Chapa(chave_porta());
    let ferragem = || Alvo::Ferragem(chave_dobradica());
    vec![
        Ajuste {
            alvo: porta(),
            mudanca: Mudanca::Material(id(MDF18)),
        },
        Ajuste {
            alvo: porta(),
            mudanca: Mudanca::Veio(Veio::Comprimento),
        },
        Ajuste {
            alvo: porta(),
            mudanca: Mudanca::Fita {
                borda: Borda::C1,
                fita: Some(id(FITA)),
            },
        },
        Ajuste {
            alvo: porta(),
            mudanca: Mudanca::Medida {
                campo: Campo::Comprimento,
                valor: Valor::Somar(mm(20.0)),
            },
        },
        Ajuste {
            alvo: porta(),
            mudanca: Mudanca::Medida {
                campo: Campo::Largura,
                valor: Valor::Fixar(mm(396.5)),
            },
        },
        Ajuste {
            alvo: porta(),
            mudanca: Mudanca::Deslocar {
                dx: mm(-1.5),
                dy: mm(0.0),
                dz: mm(2.0),
            },
        },
        Ajuste {
            alvo: Alvo::Chapa(Chave::nova(4, Papel::PrateleiraRegulavel, 2)),
            mudanca: Mudanca::Suprimir,
        },
        Ajuste {
            alvo: porta(),
            mudanca: Mudanca::UsinagemExtra(Usinagem::Furo {
                face: Face::Principal,
                x: mm(50.0),
                y: mm(50.0),
                diametro: mm(5.0),
                profundidade: mm(18.0),
                passante: true,
                escareado: false,
                origem: OrigemUsinagem::Manual,
            }),
        },
        Ajuste {
            alvo: ferragem(),
            mudanca: Mudanca::TrocarItem(id(DOBRADICA)),
        },
        Ajuste {
            alvo: ferragem(),
            mudanca: Mudanca::Reposicionar(mm(150.0)),
        },
        Ajuste {
            alvo: porta(),
            mudanca: Mudanca::Nota("cliente pediu porta mais alta".into()),
        },
    ]
}

pub fn movel() -> Movel {
    Movel {
        proximo_numero_peca: 1,
        ambiente: id(COZINHA),
        nome: "Balcão pia".into(),
        posicao: Transformacao::rotacao_z(90.0).com_translacao(500.0, 75.0, 0.0),
        receita: Some(receita()),
        ajustes: ajustes(),
        encostado_em: Some(id(PAREDE)),
        etiquetas: vec![id(ETIQUETA)],
        numero: 0,
        bancada: None,
    }
}

pub fn lateral() -> Chapa {
    Chapa {
        numero: 0,
        movel: id(BALCAO),
        nome: None,
        origem: Origem::Gerada {
            chave: Chave::nova(0, Papel::LateralEsquerda, 0),
        },
        papel: Papel::LateralEsquerda,
        comprimento: mm(720.0),
        largura: mm(560.0),
        espessura: mm(15.0),
        material: id(MDF15),
        veio: Veio::Indiferente,
        fitas: Fitas {
            c1: None,
            c2: Some(id(FITA)),
            l1: None,
            l2: None,
        },
        usinagens: vec![
            Usinagem::Furo {
                face: Face::Principal,
                x: mm(100.0),
                y: mm(523.0),
                diametro: mm(5.0),
                profundidade: mm(12.0),
                passante: false,
                escareado: false,
                origem: OrigemUsinagem::Ferragem(id(DOBRADICA_APLICADA)),
            },
            Usinagem::Rasgo {
                face: Face::Principal,
                de: Ponto2::novo(mm(0.0), mm(18.0)),
                ate: Ponto2::novo(mm(720.0), mm(18.0)),
                largura: mm(6.5),
                profundidade: mm(8.0),
                origem: OrigemUsinagem::Receita,
            },
            Usinagem::Furo {
                face: Face::L1,
                x: mm(50.0),
                y: mm(7.5),
                diametro: mm(8.0),
                profundidade: mm(20.0),
                passante: false,
                escareado: false,
                origem: OrigemUsinagem::Manual,
            },
        ],
        posicao: Transformacao::rotacao_z(0.0),
        etiquetas: vec![],
    }
}

pub fn porta() -> Chapa {
    Chapa {
        numero: 0,
        movel: id(BALCAO),
        nome: Some("Porta esquerda".into()),
        origem: Origem::Gerada {
            chave: chave_porta(),
        },
        papel: Papel::Porta,
        comprimento: mm(716.5),
        largura: mm(396.5),
        espessura: mm(18.0),
        material: id(MDF18),
        veio: Veio::Comprimento,
        fitas: Fitas::todas(Some(id(FITA))),
        usinagens: vec![Usinagem::Rebaixo {
            face: Face::Verso,
            contorno: vec![
                Ponto2::novo(mm(10.0), mm(10.0)),
                Ponto2::novo(mm(60.0), mm(10.0)),
                Ponto2::novo(mm(60.0), mm(40.0)),
            ],
            profundidade: mm(3.0),
            origem: OrigemUsinagem::Manual,
        }],
        posicao: Transformacao::translacao(0.0, -18.0, 101.5),
        etiquetas: vec![id(ETIQUETA)],
    }
}

pub fn nicho() -> Chapa {
    Chapa {
        numero: 0,
        movel: id(BALCAO),
        nome: Some("Nicho".into()),
        origem: Origem::Manual,
        papel: Papel::Outro("Nicho".into()),
        comprimento: mm(300.0),
        largura: mm(300.0),
        espessura: mm(15.0),
        material: id(MDF15),
        veio: Veio::Largura,
        fitas: Fitas::default(),
        usinagens: vec![Usinagem::Recorte {
            contorno: vec![
                Ponto2::novo(mm(100.0), mm(100.0)),
                Ponto2::novo(mm(200.0), mm(100.0)),
                Ponto2::novo(mm(200.0), mm(200.0)),
                Ponto2::novo(mm(100.0), mm(200.0)),
            ],
            origem: OrigemUsinagem::Manual,
            fita: None,
        }],
        posicao: Transformacao::translacao(1300.0, 0.0, 0.0),
        etiquetas: vec![],
    }
}

pub fn dobradica_aplicada() -> FerragemAplicada {
    FerragemAplicada {
        movel: id(BALCAO),
        item: id(DOBRADICA),
        origem: Origem::Gerada {
            chave: chave_dobradica(),
        },
        chapas: vec![id(LATERAL), id(PORTA)],
        posicao: mm(100.0),
        afastamento: Some(mm(22.5)),
        comprimento_nominal: None,
        etiquetas: vec![],
    }
}

pub fn objeto_malha() -> ObjetoMalha {
    ObjetoMalha {
        credito: None,
        parametrico: None,
        ambiente: id(COZINHA),
        recurso: id(MALHA_GLB),
        nome: "Geladeira".into(),
        posicao: Transformacao::translacao(2000.0, 300.0, 0.0),
        dicas: Some(DicasChapa {
            comprimento: 700.0,
            largura: 600.0,
            espessura: 18.0,
            material: Some("MDF Branco".into()),
            eixo_espessura: Eixo::Z,
        }),
        etiquetas: vec![id(ETIQUETA)],
        partes_ocultas: vec![],
        mm_por_unidade: None,
        impressoes_das_partes: vec![],
        quarentena: None,
        partes_em_quarentena: Vec::new(),
        impressoes_das_partes_em_quarentena: Vec::new(),
        liberado_pela_pessoa: false,
        recurso_original: None,
        arquivo_original: None,
        laudo: None,
    }
}

pub fn cena() -> Cena {
    Cena {
        nome: "Vista da pia".into(),
        camera: Camera {
            posicao: [1500.0, -2500.0, 1600.0],
            alvo: [1500.0, 0.0, 900.0],
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Perspectiva {
                campo_de_visao: 50.0,
            },
        },
        ambiente: Some(id(COZINHA)),
        etiquetas_visiveis: vec![id(ETIQUETA)],
    }
}

pub fn aviso() -> AvisoAceito {
    AvisoAceito {
        codigo: "FURO_PERTO_DA_BORDA".into(),
        objetos: vec![
            RefObjeto::Chapa(id(LATERAL)),
            RefObjeto::Ferragem(id(DOBRADICA_APLICADA)),
            RefObjeto::Movel(id(BALCAO)),
        ],
        impressao: u64::MAX - 5,
    }
}

/// O projeto de exemplo, montado por uma transação.
pub fn exemplo() -> Projeto {
    let mut p = Projeto::novo("Apartamento 101");
    p.transacao("montar exemplo", |tx| {
        tx.alterar_meta(|m| {
            m.cliente = Some("Cliente de exemplo".into());
            m.codigos_externos = codigos("marcenaria_app", "PRJ-0001");
        });
        tx.inserir_com_id(id(ETIQUETA), etiqueta())?;
        tx.inserir_com_id(
            id(TEXTURA),
            Recurso {
                hash: "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08".into(),
                extensao: "png".into(),
                nome_original: "carvalho.png".into(),
            },
        )?;
        tx.inserir_com_id(
            id(MALHA_GLB),
            Recurso {
                hash: "60303ae22b998861bce3b28f33eec1be758a213c86c93c076dbe9f558c11c752".into(),
                extensao: "glb".into(),
                nome_original: "geladeira.skp".into(),
            },
        )?;
        tx.inserir_com_id(
            id(MDF15),
            material_chapa("MDF Branco 15", "MDF-BR-15", 15.0),
        )?;
        tx.inserir_com_id(id(MDF6), material_chapa("MDF Branco 6", "MDF-BR-6", 6.0))?;
        tx.inserir_com_id(id(FITA), fita())?;
        tx.inserir_com_id(
            id(COLA),
            Material {
                nome: "Cola PVA".into(),
                codigo: "COLA".into(),
                revisao: 1,
                codigos_externos: BTreeMap::new(),
                tipo: TipoMaterial::Outro,
                cor: None,
                textura: None,
                aparencia: None,
            },
        )?;
        let mut mdf18 = material_chapa("MDF Carvalho 18", "MDF-CV-18", 18.0);
        mdf18.textura = Some(id(TEXTURA));
        if let TipoMaterial::Chapa { tem_veio, .. } = &mut mdf18.tipo {
            *tem_veio = true;
        }
        tx.inserir_com_id(id(MDF18), mdf18)?;
        tx.inserir_com_id(
            id(MINIFIX),
            item("Minifix 15", "MFX15", RegraFuracao::minifix()),
        )?;
        tx.inserir_com_id(
            id(CAVILHA),
            item("Cavilha 8x30", "CAV830", RegraFuracao::cavilha()),
        )?;
        tx.inserir_com_id(
            id(PARAFUSO),
            item(
                "Parafuso de montagem",
                "PM",
                RegraFuracao::parafuso_montagem(),
            ),
        )?;
        tx.inserir_com_id(
            id(DOBRADICA),
            item("Dobradiça 35", "DOB35", RegraFuracao::dobradica_caneco()),
        )?;
        tx.inserir_com_id(
            id(CORREDICA),
            item(
                "Corrediça 450",
                "COR450",
                RegraFuracao::corredica_telescopica(),
            ),
        )?;
        tx.inserir_com_id(
            id(SUPORTE),
            item(
                "Suporte de prateleira",
                "SUP5",
                RegraFuracao::suporte_prateleira(),
            ),
        )?;
        tx.inserir_com_id(
            id(PUXADOR),
            item("Puxador 128", "PX128", RegraFuracao::puxador()),
        )?;
        tx.inserir_com_id(
            id(PISTAO),
            item("Pistão a gás 80 N", "PIS80", RegraFuracao::pistao()),
        )?;
        tx.inserir_com_id(id(NIVEL), nivel())?;
        tx.inserir_com_id(id(COZINHA), ambiente())?;
        tx.inserir_com_id(id(PAREDE), parede())?;
        tx.inserir_com_id(id(JANELA), janela())?;
        tx.inserir_com_id(id(COMODO), comodo())?;
        tx.inserir_com_id(id(PISO), piso())?;
        tx.inserir_com_id(id(FORRO), forro())?;
        tx.inserir_com_id(id(BALCAO), movel())?;
        tx.inserir_com_id(id(LATERAL), lateral())?;
        tx.inserir_com_id(id(PORTA), porta())?;
        tx.inserir_com_id(id(NICHO), nicho())?;
        tx.inserir_com_id(id(DOBRADICA_APLICADA), dobradica_aplicada())?;
        tx.inserir_com_id(id(OBJ_MALHA), objeto_malha())?;
        tx.inserir_com_id(
            id(PLANTA),
            Desenho2D {
                dono: DonoDesenho::Ambiente {
                    ambiente: id(COZINHA),
                },
                nome: "Planta da cozinha".into(),
                documento: Documento2D::novo(),
                origem: modelo::OrigemDesenho::Livre,
            },
        )?;
        tx.inserir_com_id(
            id(FOLHA),
            Desenho2D {
                dono: DonoDesenho::Projeto,
                nome: "Folha A3".into(),
                documento: documento_2d(),
                origem: modelo::OrigemDesenho::Livre,
            },
        )?;
        tx.inserir_com_id(id(CENA), cena())?;
        tx.inserir_com_id(id(AVISO), aviso())?;
        Ok(())
    })
    .expect("o exemplo é válido");
    p
}

/// Identificadores das entidades do documento 2D de exemplo.
pub const E_LINHA: u128 = 1001;
pub const E_POLILINHA: u128 = 1002;
pub const E_CONTORNO: u128 = 1003;

/// Documento 2D de exemplo com pelo menos uma entidade de cada forma, uma borda de hachura
/// de cada tipo, uma cota de cada tipo (uma delas ligada a uma linha), um bloco, uma folha com
/// janelas (uma recortada por um contorno) e identificadores fixos.
pub fn documento_2d() -> Documento2D {
    let v = Vetor3D::novo;
    let ent = |n: u128, forma: Forma2D| Entidade2D {
        id: id(n),
        comuns: Propriedades::default(),
        forma,
    };
    let mut doc = Documento2D::novo();
    doc.versao_lida = "AC1032".into();
    doc.tem_associacao = true;
    doc.folha_ativa = Some(0);
    doc.camadas.push(Camada {
        cor_rgb: Some(0x0A_78C8),
        ..Camada::nova("Paredes")
    });
    doc.tipos_linha.push(TipoLinha {
        nome: "TRACO".into(),
        descricao: "Traço __ __".into(),
        elementos: vec![12.7, -6.35],
    });
    doc.estilos_cota[0].definir(342, "_ArchTick");

    let mut linha = ent(
        E_LINHA,
        Forma2D::Linha(Linha {
            inicio: v(0.0, 0.0, 0.0),
            fim: v(1000.5, 250.25, 0.0),
        }),
    );
    linha.comuns.camada = "Paredes".into();
    linha.comuns.cor = 1;
    linha.comuns.cor_rgb = Some(0x00FF_8000);
    doc.modelo.push(linha);
    doc.modelo.push(ent(
        E_POLILINHA,
        Forma2D::Polilinha(Polilinha {
            vertices: vec![
                VerticePoli::novo(0.0, 0.0, 0.0),
                VerticePoli::novo(100.0, 0.0, 1.0),
                VerticePoli {
                    largura_inicio: 2.0,
                    ..VerticePoli::novo(100.0, 100.0, 0.0)
                },
            ],
            fechada: true,
            largura_constante: 2.0,
            elevacao: 0.0,
        }),
    ));
    doc.modelo.push(ent(
        1004,
        Forma2D::Circulo(Circulo {
            centro: v(50.0, 50.0, 0.0),
            raio: 25.0,
        }),
    ));
    doc.modelo.push(ent(
        1005,
        Forma2D::Arco(Arco {
            centro: v(-100.0, 0.0, 0.0),
            raio: 10.0,
            angulo_inicio: 45.0,
            angulo_fim: 270.0,
        }),
    ));
    doc.modelo.push(ent(
        1006,
        Forma2D::Texto(Texto {
            posicao: v(0.0, -50.0, 0.0),
            altura: 5.0,
            valor: "Válvula Ø50".into(),
            ..Texto::default()
        }),
    ));
    doc.modelo.push(ent(
        1007,
        Forma2D::Insercao(Insercao {
            nome_bloco: "VÁLVULA".into(),
            posicao: v(200.0, 200.0, 0.0),
            rotacao: 90.0,
            atributos: vec![Atributo {
                comuns: Propriedades::default(),
                texto: Texto {
                    valor: "V-12".into(),
                    ..Texto::default()
                },
                etiqueta: "TAG".into(),
                opcoes: 0,
            }],
            ..Insercao::default()
        }),
    ));
    doc.modelo.push(ent(
        1008,
        Forma2D::TextoMultilinha(TextoMultilinha {
            valor: "Memorial\\Psegunda linha".into(),
            largura_caixa: 2000.0,
            ..TextoMultilinha::default()
        }),
    ));
    let mut hachura = Hachura::default();
    hachura.definir_usuario(45.0, 50.0, true);
    hachura.acrescentar_polilinha(
        &Polilinha {
            vertices: vec![
                VerticePoli::novo(0.0, 0.0, 0.0),
                VerticePoli::novo(100.0, 0.0, 0.5),
                VerticePoli::novo(100.0, 100.0, 0.0),
            ],
            ..Polilinha::default()
        },
        true,
    );
    hachura.acrescentar_circulo(Ponto2D::novo(50.0, 50.0), 20.0, false);
    hachura.contornos.push(ContornoHachura {
        flags: 0,
        vertices: Vec::new(),
        fechado: true,
        bordas: vec![
            BordaHachura::Linha {
                inicio: Ponto2D::novo(0.0, 0.0),
                fim: Ponto2D::novo(10.0, 0.0),
            },
            BordaHachura::Elipse {
                centro: Ponto2D::novo(5.0, 5.0),
                eixo_maior: Ponto2D::novo(-3.0, 0.0),
                razao: 2.0 / 3.0,
                angulo_inicio: 0.0,
                angulo_fim: 360.0,
                anti_horario: true,
            },
            BordaHachura::Spline {
                grau: 3,
                racional: true,
                periodica: false,
                nos: vec![0.0, 0.0, 1.0, 1.0],
                controle: vec![Ponto2D::novo(0.0, 0.0), Ponto2D::novo(1.0, 1.0)],
                pesos: vec![1.0, 1.0],
            },
        ],
    });
    hachura.sementes.push(Ponto2D::novo(10.0, 10.0));
    doc.modelo.push(ent(1009, Forma2D::Hachura(hachura)));
    doc.modelo.push(ent(
        1010,
        Forma2D::Ponto(PontoCad {
            posicao: v(1.0, 2.0, 3.0),
        }),
    ));
    doc.modelo.push(ent(
        1011,
        Forma2D::Solido(Solido {
            cantos: [
                v(0.0, 0.0, 0.0),
                v(1.0, 0.0, 0.0),
                v(0.0, 1.0, 0.0),
                v(1.0, 1.0, 0.0),
            ],
        }),
    ));
    doc.modelo.push(ent(
        1012,
        Forma2D::Guardada {
            tipo: "ELLIPSE".into(),
            grupos: vec![
                GrupoDxf::novo(100, "AcDbEllipse"),
                GrupoDxf::novo(10, "0.0"),
            ],
        },
    ));
    for (k, tipo) in [
        TipoCota::Linear,
        TipoCota::Alinhada,
        TipoCota::Angular2Linhas,
        TipoCota::Diametro,
        TipoCota::Raio,
        TipoCota::Angular3Pontos,
        TipoCota::Ordenada,
    ]
    .into_iter()
    .enumerate()
    {
        let mut cota = Cota {
            tipo,
            nome_bloco: format!("*D{}", k + 1),
            medida: 1000.0,
            ..Cota::default()
        };
        if k == 0 {
            cota.ligacoes[0] = LigacaoCota {
                entidade: Some(id(E_LINHA)),
                osnap: 1,
                subentidade: 2,
                ..LigacaoCota::default()
            };
            cota.ajustar(140, "80");
            cota.ligacao_espaco = 1;
        }
        doc.modelo.push(ent(1020 + k as u128, Forma2D::Cota(cota)));
        let mut bloco = Bloco::novo(format!("*D{}", k + 1));
        bloco
            .entidades
            .push(ent(1030 + k as u128, Forma2D::Linha(Linha::default())));
        doc.blocos.push(bloco);
    }
    let mut bloco = Bloco::novo("VÁLVULA");
    bloco.ponto_base = v(5.0, 5.0, 0.0);
    bloco.entidades.push(ent(
        1040,
        Forma2D::DefinicaoAtributo(DefinicaoAtributo {
            texto: Texto {
                valor: "V-01".into(),
                ..Texto::default()
            },
            etiqueta: "TAG".into(),
            opcoes: 0,
            pergunta: "Tag da válvula".into(),
        }),
    ));
    doc.blocos.push(bloco);

    let mut folha = Folha::nova("Layout1");
    folha.ordem = 1;
    folha.grupos.push(GrupoDxf::novo(100, "AcDbLayout"));
    folha.entidades.push(ent(
        1050,
        Forma2D::Janela(Janela {
            numero: 1,
            largura: 420.0,
            altura: 297.0,
            ..Janela::default()
        }),
    ));
    folha
        .entidades
        .push(ent(E_CONTORNO, Forma2D::Polilinha(Polilinha::default())));
    folha.entidades.push(ent(
        1052,
        Forma2D::Janela(Janela {
            largura: 130.0,
            altura: 160.0,
            altura_vista: 3200.0,
            camadas_congeladas: vec!["Paredes".into()],
            contorno: Some(id(E_CONTORNO)),
            grupos: vec![GrupoDxf::novo(100, "AcDbViewport")],
            ..Janela::default()
        }),
    ));
    doc.folhas.push(folha);
    doc
}

/// Serialização compacta (para comparar estados byte a byte).
pub fn json(p: &Projeto) -> String {
    serde_json::to_string(p).expect("serializa")
}

/// Folga relativa dos números em [`assert_igual_com_folga`]: bem acima de 1 ulp (2,2e-16) e bem abaixo
/// de qualquer medida que importe (1e-12 de 10 m é 1e-8 mm).
pub const FOLGA_RELATIVA: f64 = 1e-12;

/// `assert_eq!` entre o que o teste calcula hoje e o que um arquivo de ouro guarda, com folga só nos
/// números. Os arquivos de ouro foram gravados no Linux; no Windows o seno e o cosseno da biblioteca
/// de C podem sair 1 ulp diferentes (o deslocamento de 45° e 135° da hachura, por exemplo), e o
/// `PartialEq` dos `f64` recusa. Primeiro a igualdade exata; se falhar, compara o JSON dos dois (o
/// modelo não tem campo fora do serde) com [`FOLGA_RELATIVA`] só entre dois números com casas (um
/// inteiro contra um número com casas é diferença de formato e falha) e o resto exato.
#[track_caller]
pub fn assert_igual_com_folga<T>(calculado: &T, esperado: &T)
where
    T: serde::Serialize + PartialEq + std::fmt::Debug,
{
    if calculado == esperado {
        return;
    }
    let a = serde_json::to_value(calculado).expect("serializa");
    let b = serde_json::to_value(esperado).expect("serializa");
    assert_json_com_folga(&a, &b);
}

/// [`assert_igual_com_folga`] para dois JSON.
#[track_caller]
pub fn assert_json_com_folga(calculado: &serde_json::Value, esperado: &serde_json::Value) {
    let mut diferencas = Vec::new();
    diferencas_com_folga("", calculado, esperado, &mut diferencas);
    assert!(
        diferencas.is_empty(),
        "diferem além da folga de {FOLGA_RELATIVA:e} nos números: {diferencas:#?}"
    );
}

fn diferencas_com_folga(
    caminho: &str,
    a: &serde_json::Value,
    b: &serde_json::Value,
    saida: &mut Vec<String>,
) {
    use serde_json::Value;
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let iguais = match (x.as_f64(), y.as_f64()) {
                (Some(i), Some(j)) if x.is_f64() && y.is_f64() => {
                    (i - j).abs() <= FOLGA_RELATIVA * i.abs().max(j.abs()).max(1.0)
                }
                _ => x == y,
            };
            if !iguais {
                saida.push(format!("{caminho}: {x} contra {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (x, y)) in x.iter().zip(y).enumerate() {
                diferencas_com_folga(&format!("{caminho}/{i}"), x, y, saida);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let chaves: std::collections::BTreeSet<_> = x.keys().chain(y.keys()).collect();
            for k in chaves {
                let aqui = format!("{caminho}/{k}");
                match (x.get(k), y.get(k)) {
                    (Some(x), Some(y)) => diferencas_com_folga(&aqui, x, y, saida),
                    (x, y) => saida.push(format!("{aqui}: {x:?} contra {y:?}")),
                }
            }
        }
        _ if a == b => {}
        _ => saida.push(format!("{caminho}: {a} contra {b}")),
    }
}
