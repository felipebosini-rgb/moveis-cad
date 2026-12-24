//! Gabarito da prova B0: a verdade tirada da prancha, lida de `gabarito.json` na PASTA.
//!
//! As mensagens de erro desta parte dizem só a posição ("projeto 2, móvel 5"). Nada de nome de
//! arquivo, de móvel, de bloco nem de medida: o erro do serde também fica de fora (ele pode
//! citar o valor lido), e só a linha do JSON é dita.

use std::collections::BTreeMap;

use serde::Deserialize;

/// O gabarito inteiro. Projetos na ordem em que aparecem; o número do projeto é a posição + 1.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gabarito {
    pub projetos: Vec<Projeto>,
}

/// Um arquivo `.skp` da PASTA. Com `revisao_de`, é uma revisão do arquivo citado (uma revisão
/// pode ser revisão de outra: a cadeia é aceita).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Projeto {
    pub arquivo: String,
    #[serde(default)]
    pub revisao_de: Option<String>,
    pub moveis: Vec<Movel>,
}

/// Um móvel da prancha. `null` quando a prancha não cota a dimensão; `blocos` são os índices do
/// inventário (vazio = o móvel não é bloco nenhum).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Movel {
    pub id: String,
    pub largura: Option<f64>,
    pub profundidade: Option<f64>,
    pub altura: Option<f64>,
    #[serde(default)]
    pub em_l: bool,
    pub blocos: Vec<usize>,
}

/// Lê o gabarito. O erro diz só a linha do JSON, nunca o texto que estava nela.
pub fn ler(texto: &str) -> Result<Gabarito, String> {
    serde_json::from_str(texto).map_err(|e| {
        format!(
            "gabarito.json não é um gabarito válido (linha {})",
            e.line()
        )
    })
}

/// Confere o que não precisa do modelo: arquivos existem na PASTA, cada arquivo entra em um só
/// projeto, `revisao_de` aponta para um arquivo do gabarito e não para o próprio arquivo, id não
/// se repete no projeto, medida é finita e maior que zero.
pub fn validar_estrutura(gabarito: &Gabarito, skps_da_pasta: &[String]) -> Result<(), String> {
    let arquivos: Vec<&str> = gabarito
        .projetos
        .iter()
        .map(|p| p.arquivo.as_str())
        .collect();
    for (n, projeto) in gabarito.projetos.iter().enumerate() {
        let n = n + 1;
        if !skps_da_pasta.iter().any(|s| s == &projeto.arquivo) {
            return Err(format!("projeto {n}: o arquivo não está na pasta"));
        }
        if arquivos[..n - 1].contains(&projeto.arquivo.as_str()) {
            return Err(format!("projeto {n}: arquivo já usado em outro projeto"));
        }
        if let Some(original) = projeto.revisao_de.as_ref() {
            if original == &projeto.arquivo {
                return Err(format!("projeto {n}: revisão de si mesmo"));
            }
            if !arquivos.contains(&original.as_str()) {
                return Err(format!(
                    "projeto {n}: revisão de um arquivo que não está no gabarito"
                ));
            }
            if em_ciclo(gabarito, n - 1) {
                return Err(format!(
                    "projeto {n}: revisão em ciclo (a cadeia volta a si mesma)"
                ));
            }
        }
        for (k, movel) in projeto.moveis.iter().enumerate() {
            let k = k + 1;
            let repetido = projeto.moveis[..k - 1].iter().any(|m| m.id == movel.id);
            if repetido {
                return Err(format!("projeto {n}, móvel {k}: id repetido no projeto"));
            }
            for medida in [movel.largura, movel.profundidade, movel.altura]
                .into_iter()
                .flatten()
            {
                if !(medida.is_finite() && medida > 0.0) {
                    return Err(format!("projeto {n}, móvel {k}: medida inválida"));
                }
            }
        }
    }
    Ok(())
}

/// Se a cadeia de `revisao_de` a partir do projeto de índice `inicio` volta a um arquivo que já
/// apareceu nela. Cada passo acha o projeto pelo nome; quem não está no gabarito encerra a cadeia
/// (a outra regra já recusa). Termina: cada passo ou para, ou acrescenta um arquivo novo.
fn em_ciclo(gabarito: &Gabarito, inicio: usize) -> bool {
    let mut visto: Vec<&str> = vec![gabarito.projetos[inicio].arquivo.as_str()];
    let mut atual = gabarito.projetos[inicio].revisao_de.as_deref();
    while let Some(nome) = atual {
        if visto.contains(&nome) {
            return true;
        }
        visto.push(nome);
        atual = gabarito
            .projetos
            .iter()
            .find(|p| p.arquivo == nome)
            .and_then(|p| p.revisao_de.as_deref());
    }
    false
}

/// Confere os blocos de um projeto contra a medida dele. `ancestrais` mapeia cada bloco
/// (índice do inventário) aos índices de todos os nós acima dele.
pub fn validar_blocos(
    numero_do_projeto: usize,
    projeto: &Projeto,
    ancestrais: &BTreeMap<usize, Vec<usize>>,
) -> Result<(), String> {
    let n = numero_do_projeto;
    for (k, movel) in projeto.moveis.iter().enumerate() {
        let k = k + 1;
        for (p, indice) in movel.blocos.iter().enumerate() {
            if movel.blocos[..p].contains(indice) {
                return Err(format!("projeto {n}, móvel {k}: índice repetido no móvel"));
            }
        }
        for indice in &movel.blocos {
            if !ancestrais.contains_key(indice) {
                return Err(format!("projeto {n}, móvel {k}: índice que não é um bloco"));
            }
        }
        for indice in &movel.blocos {
            let acima = &ancestrais[indice];
            if movel.blocos.iter().any(|outro| acima.contains(outro)) {
                return Err(format!(
                    "projeto {n}, móvel {k}: um bloco e um bloco de dentro dele no mesmo móvel"
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    const SEGREDO_JSON: &str = r#"{"projetos":[
        {"arquivo":"a.skp","moveis":[
          {"id":"m1","largura":3600.0,"profundidade":600.0,"altura":850.0,"em_l":false,"blocos":[12]}
        ]},
        {"arquivo":"a-rev2.skp","revisao_de":"a.skp","moveis":[
          {"id":"m1","largura":3560.0,"profundidade":600.0,"altura":null,"blocos":[14]}
        ]}
    ]}"#;

    fn pasta() -> Vec<String> {
        vec!["a.skp".to_string(), "a-rev2.skp".to_string()]
    }

    fn com(texto: &str) -> Gabarito {
        ler(texto).expect("gabarito de teste")
    }

    fn ancestrais_de(blocos: &[(usize, &[usize])]) -> BTreeMap<usize, Vec<usize>> {
        blocos.iter().map(|(b, a)| (*b, a.to_vec())).collect()
    }

    #[test]
    fn o_exemplo_do_formato_le_e_passa_na_estrutura() {
        let g = com(SEGREDO_JSON);
        assert_eq!(g.projetos.len(), 2);
        assert_eq!(g.projetos[1].revisao_de.as_deref(), Some("a.skp"));
        assert_eq!(g.projetos[1].moveis[0].altura, None);
        assert!(!g.projetos[0].moveis[0].em_l);
        validar_estrutura(&g, &pasta()).expect("o exemplo é válido");
    }

    #[test]
    fn campo_desconhecido_e_recusado_sem_ecoar_o_nome() {
        let texto = r#"{"projetos":[],"SEGREDO":1}"#;
        let erro = ler(texto).expect_err("campo a mais");
        assert!(!erro.contains("SEGREDO"), "{erro}");
    }

    #[test]
    fn arquivo_inexistente_e_recusado() {
        let g = com(r#"{"projetos":[{"arquivo":"sumiu.skp","moveis":[]}]}"#);
        let erro = validar_estrutura(&g, &pasta()).expect_err("arquivo fora da pasta");
        assert!(erro.contains("projeto 1"), "{erro}");
        assert!(!erro.contains("sumiu"), "{erro}");
    }

    #[test]
    fn revisao_de_que_nao_existe_e_recusada() {
        let g =
            com(r#"{"projetos":[{"arquivo":"a-rev2.skp","revisao_de":"nao.skp","moveis":[]}]}"#);
        let erro = validar_estrutura(&g, &pasta()).expect_err("revisão sem original");
        assert!(erro.contains("projeto 1"), "{erro}");
        assert!(!erro.contains("nao.skp"), "{erro}");
    }

    #[test]
    fn revisao_de_si_mesmo_e_recusada() {
        let g = com(r#"{"projetos":[{"arquivo":"a.skp","revisao_de":"a.skp","moveis":[]}]}"#);
        let erro = validar_estrutura(&g, &pasta()).expect_err("revisão de si mesmo");
        assert!(erro.contains("projeto 1"), "{erro}");
        assert!(!erro.contains("a.skp"), "{erro}");
    }

    #[test]
    fn mesmo_arquivo_em_dois_projetos_e_recusado() {
        let g = com(r#"{"projetos":[
            {"arquivo":"a.skp","moveis":[]},
            {"arquivo":"a.skp","moveis":[]}
        ]}"#);
        let erro = validar_estrutura(&g, &pasta()).expect_err("arquivo repetido");
        assert!(erro.contains("projeto 2"), "{erro}");
        assert!(!erro.contains("a.skp"), "{erro}");
    }

    #[test]
    fn cadeia_de_revisoes_e_aceita() {
        let g = com(r#"{"projetos":[
            {"arquivo":"a.skp","moveis":[]},
            {"arquivo":"a-rev2.skp","revisao_de":"a.skp","moveis":[]},
            {"arquivo":"a-rev3.skp","revisao_de":"a-rev2.skp","moveis":[]}
        ]}"#);
        let skps = vec![
            "a.skp".to_string(),
            "a-rev2.skp".to_string(),
            "a-rev3.skp".to_string(),
        ];
        validar_estrutura(&g, &skps).expect("revisão de revisão é cadeia válida");
    }

    #[test]
    fn ciclo_de_revisoes_e_recusado_sem_nome() {
        let dois = com(r#"{"projetos":[
            {"arquivo":"a.skp","revisao_de":"a-rev2.skp","moveis":[]},
            {"arquivo":"a-rev2.skp","revisao_de":"a.skp","moveis":[]}
        ]}"#);
        let erro = validar_estrutura(&dois, &pasta()).expect_err("ciclo de dois");
        assert!(erro.contains("projeto 1"), "{erro}");
        assert!(
            !erro.contains("a.skp") && !erro.contains("a-rev2"),
            "{erro}"
        );

        // Um projeto que só chega num ciclo (a-rev3 -> a-rev2 -> a-rev3) também é recusado.
        let tres = com(r#"{"projetos":[
            {"arquivo":"a.skp","moveis":[]},
            {"arquivo":"a-rev2.skp","revisao_de":"a-rev3.skp","moveis":[]},
            {"arquivo":"a-rev3.skp","revisao_de":"a-rev2.skp","moveis":[]}
        ]}"#);
        let skps = vec![
            "a.skp".to_string(),
            "a-rev2.skp".to_string(),
            "a-rev3.skp".to_string(),
        ];
        let erro = validar_estrutura(&tres, &skps).expect_err("ciclo de dois depois de uma raiz");
        assert!(erro.contains("projeto 2"), "{erro}");
        assert!(!erro.contains("a-rev"), "{erro}");
    }

    #[test]
    fn id_repetido_no_projeto_e_recusado() {
        let g = com(r#"{"projetos":[{"arquivo":"a.skp","moveis":[
                {"id":"SEGREDO-m1","largura":10.0,"profundidade":null,"altura":null,"blocos":[]},
                {"id":"SEGREDO-m1","largura":10.0,"profundidade":null,"altura":null,"blocos":[]}
            ]}]}"#);
        let erro = validar_estrutura(&g, &pasta()).expect_err("id repetido");
        assert!(erro.contains("projeto 1, móvel 2"), "{erro}");
        assert!(!erro.contains("SEGREDO"), "{erro}");
    }

    #[test]
    fn medida_zero_negativa_ou_infinita_e_recusada() {
        for medida in ["0.0", "-5.0", "1e999"] {
            let texto = format!(
                r#"{{"projetos":[{{"arquivo":"a.skp","moveis":[
                    {{"id":"m1","largura":{medida},"profundidade":null,"altura":null,"blocos":[]}}
                ]}}]}}"#
            );
            let g = ler(&texto);
            match g {
                // 1e999 pode nem virar número no serde: aí a leitura já recusa.
                Err(erro) => assert!(!erro.contains("1234.5"), "{erro}"),
                Ok(g) => {
                    let erro = validar_estrutura(&g, &pasta()).expect_err("medida inválida");
                    assert!(erro.contains("projeto 1, móvel 1"), "{erro}");
                    assert!(!erro.contains(medida), "{erro}");
                }
            }
        }
    }

    #[test]
    fn indice_que_nao_e_bloco_e_recusado() {
        let g = com(r#"{"projetos":[{"arquivo":"a.skp","moveis":[
            {"id":"m1","largura":10.0,"profundidade":null,"altura":null,"blocos":[99]}
        ]}]}"#);
        let anc = ancestrais_de(&[(12, &[0, 5])]);
        let erro = validar_blocos(1, &g.projetos[0], &anc).expect_err("índice fora");
        assert!(erro.contains("projeto 1, móvel 1"), "{erro}");
    }

    #[test]
    fn indice_repetido_no_movel_e_recusado() {
        let g = com(r#"{"projetos":[{"arquivo":"a.skp","moveis":[
            {"id":"SEGREDO-m1","largura":10.0,"profundidade":null,"altura":null,"blocos":[12,12]}
        ]}]}"#);
        let anc = ancestrais_de(&[(12, &[0])]);
        let erro = validar_blocos(2, &g.projetos[0], &anc).expect_err("índice repetido");
        assert!(erro.contains("projeto 2, móvel 1"), "{erro}");
        assert!(!erro.contains("SEGREDO"), "{erro}");
    }

    #[test]
    fn bloco_e_descendente_no_mesmo_movel_sao_recusados() {
        let g = com(r#"{"projetos":[{"arquivo":"a.skp","moveis":[
            {"id":"m1","largura":10.0,"profundidade":null,"altura":null,"blocos":[12,13]}
        ]}]}"#);
        // 13 está dentro de 12: a lista de acima de 13 traz o 12.
        let anc = ancestrais_de(&[(12, &[0]), (13, &[0, 12])]);
        let erro = validar_blocos(3, &g.projetos[0], &anc).expect_err("pai e filho juntos");
        assert!(erro.contains("projeto 3, móvel 1"), "{erro}");
    }

    #[test]
    fn blocos_validos_passam() {
        let g = com(r#"{"projetos":[{"arquivo":"a.skp","moveis":[
            {"id":"m1","largura":10.0,"profundidade":null,"altura":null,"blocos":[12]},
            {"id":"m2","largura":null,"profundidade":null,"altura":null,"blocos":[13]}
        ]}]}"#);
        let anc = ancestrais_de(&[(12, &[0]), (13, &[0])]);
        validar_blocos(1, &g.projetos[0], &anc).expect("blocos irmãos são válidos");
    }

    #[test]
    fn nenhuma_mensagem_de_validacao_traz_marca_nem_medida_do_cliente() {
        let g = com(r#"{"projetos":[
            {"arquivo":"a.skp","moveis":[
                {"id":"SEGREDO-m1","largura":1234.5,"profundidade":null,"altura":null,"blocos":[]},
                {"id":"SEGREDO-m1","largura":1234.5,"profundidade":null,"altura":null,"blocos":[]}
            ]}
        ]}"#);
        let erro = validar_estrutura(&g, &pasta()).expect_err("id repetido");
        assert!(
            !erro.contains("SEGREDO") && !erro.contains("1234.5"),
            "{erro}"
        );
    }

    #[test]
    fn validar_blocos_nao_ecoa_marca_nem_indice_do_cliente() {
        let g = com(r#"{"projetos":[{"arquivo":"a.skp","moveis":[
            {"id":"SEGREDO-m1","largura":1234.5,"profundidade":null,"altura":null,"blocos":[1235]},
            {"id":"SEGREDO-m2","largura":null,"profundidade":null,"altura":null,"blocos":[1234,1234]}
        ]}]}"#);
        let anc = ancestrais_de(&[(12, &[0])]);
        let erro = validar_blocos(4, &g.projetos[0], &anc).expect_err("índice fora");
        assert!(erro.contains("projeto 4, móvel 1"), "{erro}");
        assert!(
            !erro.contains("SEGREDO") && !erro.contains("1235"),
            "{erro}"
        );
        let anc_ok = ancestrais_de(&[(1234, &[0]), (1235, &[0])]);
        let erro = validar_blocos(4, &g.projetos[0], &anc_ok).expect_err("índice repetido");
        assert!(erro.contains("projeto 4, móvel 2"), "{erro}");
        assert!(
            !erro.contains("SEGREDO") && !erro.contains("1234"),
            "{erro}"
        );
    }
}
