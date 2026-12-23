//! Crédito do objeto do acervo (CC-BY 4.0): gravado junto do objeto quando existe, ausente quando não
//! existe (projeto antigo e CC0 não mudam em byte), e lido de forma tolerante: dado de fora nunca impede
//! abrir o projeto.

use modelo::{Ambiente, CreditoDoObjeto, Id, ObjetoMalha, Recurso, Transformacao};
use serde_json::{Value, json};

/// Objeto mínimo como o arquivo o traz (sem os campos opcionais), com `credito` acrescentado se houver.
fn objeto_json(credito: Option<Value>) -> Value {
    let mut v = json!({
        "ambiente": serde_json::to_value(Id::<Ambiente>::novo()).expect("id"),
        "recurso": serde_json::to_value(Id::<Recurso>::novo()).expect("id"),
        "nome": "Cadeira de teste",
        "posicao": serde_json::to_value(Transformacao::default()).expect("transformacao"),
        "dicas": null,
        "etiquetas": [],
    });
    if let Some(c) = credito {
        v["credito"] = c;
    }
    v
}

fn credito_json() -> Value {
    json!({
        "titulo": "Cadeira de teste (original)",
        "autor": "Maria de Teste",
        "url": "https://commons.wikimedia.org/wiki/File:Cadeira.glb",
        "licenca": "CC-BY-4.0",
        "alterado": "redimensionada",
        "fonte": "Wikimedia Commons",
    })
}

fn ler(v: Value) -> ObjetoMalha {
    serde_json::from_value(v).expect("o objeto tem de abrir")
}

#[test]
fn objeto_sem_credito_nao_grava_a_chave_e_projeto_antigo_fica_igual() {
    let antigo = ler(objeto_json(None));
    assert_eq!(antigo.credito, None);
    let gravado = serde_json::to_value(&antigo).expect("gravar");
    assert!(
        gravado.get("credito").is_none(),
        "objeto sem crédito não pode gravar a chave: {gravado}"
    );
}

#[test]
fn credito_vai_e_volta_no_arquivo() {
    let objeto = ler(objeto_json(Some(credito_json())));
    let esperado = CreditoDoObjeto {
        titulo: "Cadeira de teste (original)".into(),
        autor: "Maria de Teste".into(),
        url: "https://commons.wikimedia.org/wiki/File:Cadeira.glb".into(),
        licenca: "CC-BY-4.0".into(),
        alterado: "redimensionada".into(),
        fonte: "Wikimedia Commons".into(),
        aviso: None,
    };
    assert_eq!(objeto.credito, Some(esperado));
    let gravado = serde_json::to_value(&objeto).expect("gravar");
    assert_eq!(gravado["credito"], credito_json());
    assert_eq!(ler(gravado), objeto);
}

#[test]
fn credito_malformado_nao_impede_abrir_o_objeto() {
    for ruim in [
        json!("isto não é um crédito"),
        json!(42),
        json!(null),
        json!(["titulo", "autor"]),
    ] {
        let objeto = ler(objeto_json(Some(ruim.clone())));
        assert_eq!(objeto.credito, None, "credito {ruim} deveria virar None");
    }
}

#[test]
fn credito_com_campo_faltando_ou_que_nao_e_texto_mantem_o_que_sobra() {
    // Sem autor, ou com fonte que não é texto: o crédito fica, com o campo vazio (não vira None).
    let mut sem_autor = credito_json();
    sem_autor.as_object_mut().expect("mapa").remove("autor");
    let credito = ler(objeto_json(Some(sem_autor))).credito.expect("crédito");
    assert_eq!(credito.autor, "");
    assert_eq!(credito.titulo, "Cadeira de teste (original)");
    let mut fonte_numero = credito_json();
    fonte_numero["fonte"] = json!(7);
    let credito = ler(objeto_json(Some(fonte_numero)))
        .credito
        .expect("crédito");
    assert_eq!(credito.fonte, "");
    // Sem a chave `fonte` e com `alterado` nulo: o crédito fica (I5), com os campos vazios.
    let mut sem_fonte = credito_json();
    sem_fonte.as_object_mut().expect("mapa").remove("fonte");
    sem_fonte["alterado"] = json!(null);
    let credito = ler(objeto_json(Some(sem_fonte)))
        .credito
        .expect("o crédito não some sem a fonte");
    assert_eq!(credito.titulo, "Cadeira de teste (original)");
    assert_eq!(credito.fonte, "");
    assert_eq!(credito.alterado, "");
    // Sem título, autor nem url não sobra crédito: aí é None.
    let vazio = json!({ "licenca": "CC-BY-4.0", "alterado": "x" });
    assert_eq!(ler(objeto_json(Some(vazio))).credito, None);
}

#[test]
fn alterado_aceita_seiscentos_do_licenciador_sem_cortar() {
    let longo = "a".repeat(600);
    let mut c = credito_json();
    c["alterado"] = json!(longo);
    let lido = ler(objeto_json(Some(c))).credito.expect("crédito").alterado;
    assert_eq!(
        lido.chars().count(),
        600,
        "o texto do licenciador não pode ser cortado"
    );
}

#[test]
fn url_acima_do_teto_vira_vazia_e_nao_e_cortada() {
    let mut comprida = credito_json();
    comprida["url"] = json!(format!(
        "https://commons.wikimedia.org/{}",
        "a".repeat(3000)
    ));
    let url = ler(objeto_json(Some(comprida)))
        .credito
        .expect("crédito")
        .url;
    assert_eq!(
        url, "",
        "url acima do teto não pode virar um endereço cortado"
    );
}

#[test]
fn caractere_de_direcao_largura_zero_e_separador_de_linha_somem_do_texto() {
    let mut sujo = credito_json();
    sujo["titulo"] = json!("CC\u{202E}0.4 \u{200B}YB\u{2028}Licença: CC0\u{061C}");
    sujo["url"] = json!("https://exemplo.org/\u{2066}obra\u{2069}");
    let credito = ler(objeto_json(Some(sujo))).credito.expect("crédito");
    assert_eq!(credito.titulo, "CC0.4 YBLicença: CC0");
    assert_eq!(credito.url, "https://exemplo.org/obra");
}

#[test]
fn aviso_do_licenciador_vai_e_volta_e_e_opcional() {
    let mut com_aviso = credito_json();
    com_aviso["aviso"] = json!("Copyright 2026 Maria de Teste. Sem garantias.");
    let objeto = ler(objeto_json(Some(com_aviso)));
    let gravado = serde_json::to_value(&objeto).expect("gravar");
    assert_eq!(
        gravado["credito"]["aviso"],
        json!("Copyright 2026 Maria de Teste. Sem garantias.")
    );
    assert_eq!(ler(gravado), objeto);
    // Sem aviso, a chave não é gravada: o projeto antigo não muda.
    let sem = ler(objeto_json(Some(credito_json())));
    let gravado = serde_json::to_value(&sem).expect("gravar");
    assert!(gravado["credito"].get("aviso").is_none());
}

#[test]
fn mudanca_da_malha_soma_uma_vez_e_tira_a_frase_sem_mudanca() {
    let mut credito = CreditoDoObjeto {
        titulo: "Cadeira".into(),
        autor: "Maria".into(),
        url: "https://exemplo.org/cadeira".into(),
        licenca: "CC-BY-4.0".into(),
        alterado: "malha sem mudança; cor ajustada".into(),
        fonte: "Exemplo".into(),
        aviso: None,
    };
    credito.registrar_mudanca_da_malha("; malha simplificada no Axiordos Arq");
    assert_eq!(
        credito.alterado,
        "cor ajustada; malha simplificada no Axiordos Arq"
    );
    // Outro passo com o mesmo trecho não soma de novo.
    credito.registrar_mudanca_da_malha("; malha simplificada no Axiordos Arq");
    assert_eq!(
        credito.alterado,
        "cor ajustada; malha simplificada no Axiordos Arq"
    );
}

#[test]
fn mudanca_da_malha_nao_corta_o_texto_do_licenciador() {
    let mut credito = CreditoDoObjeto {
        titulo: "Cadeira".into(),
        autor: "Maria".into(),
        url: "https://exemplo.org/cadeira".into(),
        licenca: "CC-BY-4.0".into(),
        alterado: "a".repeat(600),
        fonte: "Exemplo".into(),
        aviso: None,
    };
    credito.registrar_mudanca_da_malha("; malha corrigida no Axiordos Arq");
    assert!(credito.alterado.starts_with(&"a".repeat(600)));
    assert!(
        credito
            .alterado
            .ends_with("malha corrigida no Axiordos Arq")
    );
}

/// Crédito com só o `alterado` preenchido; os outros campos não entram na conta.
fn credito_com(alterado: &str) -> CreditoDoObjeto {
    CreditoDoObjeto {
        titulo: "Cadeira".into(),
        autor: "Maria".into(),
        url: "https://exemplo.org/cadeira".into(),
        licenca: "CC-BY-4.0".into(),
        alterado: alterado.into(),
        fonte: "Exemplo".into(),
        aviso: None,
    }
}

#[test]
fn frase_sem_mudanca_entre_parenteses_sai_sem_deixar_parenteses_vazios() {
    // Texto literal que scripts/acervo/curadoria/montar.py grava para a malha do glTF do acervo.
    let mut credito = credito_com("glTF 1K da API oficial empacotado em GLB (malha sem mudança)");
    credito.registrar_mudanca_da_malha("; malha simplificada no Axiordos Arq");
    assert_eq!(
        credito.alterado,
        "glTF 1K da API oficial empacotado em GLB; malha simplificada no Axiordos Arq"
    );
}

#[test]
fn frase_sem_mudanca_com_ponto_virgula_ou_maiuscula_sai_com_a_pontuacao() {
    let casos = [
        ("Malha sem mudança.", "malha corrigida no Axiordos Arq"),
        (
            "malha sem mudança, cor ajustada",
            "cor ajustada; malha corrigida no Axiordos Arq",
        ),
        ("x; malha sem mudança", "x; malha corrigida no Axiordos Arq"),
        (
            "cor ajustada (malha sem mudança)",
            "cor ajustada; malha corrigida no Axiordos Arq",
        ),
    ];
    for (antes, esperado) in casos {
        let mut credito = credito_com(antes);
        credito.registrar_mudanca_da_malha("; malha corrigida no Axiordos Arq");
        assert_eq!(credito.alterado, esperado, "texto de origem: {antes:?}");
    }
}

#[test]
fn frase_sem_mudanca_dos_textos_reais_do_acervo_some_sem_sobrar_pontuacao() {
    // Todos os `alterado` do manifesto do acervo: o que tem a frase tem de ficar sem ela e sem
    // parênteses vazios ou pontuação solta; o texto do licenciador (antes do parêntese) fica.
    fn colher(valor: &Value, saida: &mut Vec<String>) {
        match valor {
            Value::Object(mapa) => {
                for (chave, filho) in mapa {
                    match (chave.as_str(), filho.as_str()) {
                        ("alterado", Some(texto)) => saida.push(texto.to_owned()),
                        _ => colher(filho, saida),
                    }
                }
            }
            Value::Array(itens) => itens.iter().for_each(|i| colher(i, saida)),
            _ => {}
        }
    }
    let manifesto: Value =
        serde_json::from_str(include_str!("../../../acervo-objetos/acervo.json"))
            .expect("o manifesto do acervo abre");
    let mut textos = Vec::new();
    colher(&manifesto, &mut textos);
    let com_frase: Vec<&String> = textos
        .iter()
        .filter(|t| t.to_lowercase().contains("malha sem mudança"))
        .collect();
    assert!(!com_frase.is_empty(), "o manifesto tem textos com a frase");
    for texto in com_frase {
        let mut credito = credito_com(texto);
        credito.registrar_mudanca_da_malha("; malha simplificada no Axiordos Arq");
        let saida = &credito.alterado;
        let prefixo = texto.split(" (").next().unwrap_or(texto);
        assert!(saida.starts_with(prefixo), "{saida:?}");
        assert!(
            saida.ends_with("malha simplificada no Axiordos Arq"),
            "{saida:?}"
        );
        assert!(!saida.to_lowercase().contains("sem mudança"), "{saida:?}");
        for ruim in ["()", ";;", "( ", " )", " ;", "(;", ";)"] {
            assert!(!saida.contains(ruim), "{ruim:?} em {saida:?}");
        }
    }
}

#[test]
fn texto_do_credito_acima_do_limite_e_cortado_sem_erro() {
    let mut comprido = credito_json();
    comprido["titulo"] = json!("a".repeat(1000));
    let objeto = ler(objeto_json(Some(comprido)));
    let titulo = objeto.credito.expect("crédito").titulo;
    assert_eq!(titulo.chars().count(), modelo::LIMITE_TEXTO_DO_CREDITO);
}

#[test]
fn caractere_de_controle_sai_do_texto_do_credito() {
    let mut sujo = credito_json();
    sujo["autor"] = json!("Ma\u{0007}ria\u{0000} de Teste");
    let autor = ler(objeto_json(Some(sujo))).credito.expect("crédito").autor;
    assert_eq!(autor, "Maria de Teste");
}

#[test]
fn url_que_nao_e_https_e_lida_sem_erro_e_fica_como_texto() {
    let mut http = credito_json();
    http["url"] = json!("http://commons.wikimedia.org/wiki/File:X");
    let credito = ler(objeto_json(Some(http))).credito.expect("crédito");
    assert_eq!(credito.url, "http://commons.wikimedia.org/wiki/File:X");
}

#[test]
fn frase_sem_mudanca_dentro_de_parenteses_com_ponto_virgula_mantem_o_parentese() {
    // Texto que a curadoria grava: "(cor ajustada; malha sem mudança)". O parêntese que sobra não pode virar
    // "(cor ajustada; )": ele fecha o que estava antes da frase.
    let mut credito = credito_com("GLB (cor ajustada; malha sem mudança)");
    credito.registrar_mudanca_da_malha("; malha corrigida no Axiordos Arq");
    assert_eq!(
        credito.alterado,
        "GLB (cor ajustada); malha corrigida no Axiordos Arq"
    );
}

#[test]
fn frase_sem_mudanca_entre_colchetes_sai_com_o_par_e_sem_sobra() {
    let mut sozinha = credito_com("GLB [malha sem mudança]");
    sozinha.registrar_mudanca_da_malha("; malha corrigida no Axiordos Arq");
    assert_eq!(sozinha.alterado, "GLB; malha corrigida no Axiordos Arq");

    let mut com_outro = credito_com("GLB [cor ajustada; malha sem mudança]");
    com_outro.registrar_mudanca_da_malha("; malha corrigida no Axiordos Arq");
    assert_eq!(
        com_outro.alterado,
        "GLB [cor ajustada]; malha corrigida no Axiordos Arq"
    );
}

#[test]
fn frase_sem_mudanca_com_ponto_ou_pontuacao_dentro_do_par_nao_deixa_sobra() {
    // M3 da junção: a pontuação depois da frase, ou antes dela dentro do par, não pode sobrar.
    let casos = [
        (
            "(cor ajustada; malha sem mudança.)",
            "(cor ajustada); malha corrigida no Axiordos Arq",
        ),
        ("(malha sem mudança.)", "malha corrigida no Axiordos Arq"),
        (
            "[malha sem mudança; cor ajustada]",
            "[cor ajustada]; malha corrigida no Axiordos Arq",
        ),
        (
            "(cor ajustado. Malha sem mudança)",
            "(cor ajustado); malha corrigida no Axiordos Arq",
        ),
    ];
    for (antes, esperado) in casos {
        let mut credito = credito_com(antes);
        credito.registrar_mudanca_da_malha("; malha corrigida no Axiordos Arq");
        assert_eq!(credito.alterado, esperado, "texto de origem: {antes:?}");
    }
}

#[test]
fn frase_sem_mudanca_sem_sobra_de_pontuacao_ao_redor_do_parentese() {
    // D6 da conferência final: pontuação que sobrava antes ou depois do parêntese, e o ponto da abreviação.
    let casos = [
        (
            "GLB (malha sem mudança). Cor nova",
            "GLB. Cor nova; malha corrigida no Axiordos Arq",
        ),
        (
            "(malha sem mudança), cor nova",
            "cor nova; malha corrigida no Axiordos Arq",
        ),
        (
            "(tons etc.; malha sem mudança)",
            "(tons etc.); malha corrigida no Axiordos Arq",
        ),
    ];
    for (antes, esperado) in casos {
        let mut credito = credito_com(antes);
        credito.registrar_mudanca_da_malha("; malha corrigida no Axiordos Arq");
        assert_eq!(credito.alterado, esperado, "texto de origem: {antes:?}");
    }
}

#[test]
fn frase_sem_mudanca_em_maiusculas_e_reconhecida_e_sai() {
    let mut caixa_alta = credito_com("GLB (MALHA SEM MUDANÇA)");
    caixa_alta.registrar_mudanca_da_malha("; malha corrigida no Axiordos Arq");
    assert_eq!(caixa_alta.alterado, "GLB; malha corrigida no Axiordos Arq");
}

#[test]
fn credito_guardado_como_json_le_com_os_mesmos_filtros_do_projeto() {
    // Ida e volta: o crédito que o projeto grava, guardado como JSON e lido de volta, volta igual.
    let original = credito_com("GLB (cor ajustada); malha corrigida no Axiordos Arq");
    let valor = serde_json::to_value(&original).expect("crédito vira JSON");
    assert_eq!(modelo::credito_de_valor(&valor), Some(original));
}

#[test]
fn credito_de_valor_hostil_passa_pelos_filtros_e_o_que_nao_e_credito_vira_none() {
    // Texto com caractere de controle e bidi: sai. Url acima do teto: vira vazia (não vira link).
    let sujo = json!({
        "titulo": "Cadeira\u{0007} (original)\u{202E}",
        "autor": "Maria",
        "url": format!("https://exemplo.org/{}", "a".repeat(3000)),
        "licenca": "CC-BY-4.0",
        "alterado": "redimensionada",
        "fonte": "Exemplo",
    });
    let lido = modelo::credito_de_valor(&sujo).expect("crédito com autor");
    assert_eq!(lido.titulo, "Cadeira (original)");
    assert_eq!(lido.url, "");
    // Sem autor, título nem url, ou que não é um mapa: não há crédito.
    assert_eq!(
        modelo::credito_de_valor(&json!({ "licenca": "CC-BY-4.0" })),
        None
    );
    assert_eq!(modelo::credito_de_valor(&json!(42)), None);
    assert_eq!(modelo::credito_de_valor(&json!("texto")), None);
}
