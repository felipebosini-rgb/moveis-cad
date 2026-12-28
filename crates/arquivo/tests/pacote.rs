//! Conteúdo do pacote em memória: projeto ⇄ entradas, desenhos separados, determinismo,
//! versões e entradas hostis.

mod comum;

use std::collections::BTreeMap;

use arquivo::*;
use comum::*;
use modelo::{Camera, Cena, Desenho2D, Projecao, Projeto, VERSAO_FORMATO};

fn pacote(projeto: Projeto) -> Pacote {
    Pacote {
        manifesto: manifesto_fixo(),
        projeto,
        miniatura: None,
        recursos: BTreeMap::new(),
        recursos_corrompidos: Vec::new(),
        laudos: std::collections::BTreeMap::new(),
    }
}

fn nomes(entradas: &[Entrada]) -> Vec<&str> {
    entradas.iter().map(|e| e.nome.as_str()).collect()
}

fn texto<'a>(entradas: &'a [Entrada], nome: &str) -> &'a str {
    let e = entradas.iter().find(|e| e.nome == nome).unwrap();
    std::str::from_utf8(&e.bytes).unwrap()
}

fn abrir(entradas: Vec<Entrada>) -> Result<Pacote, ErroPacote> {
    Pacote::de_entradas(entradas, &Limites::default())
}

fn trocar(entradas: &mut [Entrada], nome: &str, bytes: impl Into<Vec<u8>>) {
    entradas.iter_mut().find(|e| e.nome == nome).unwrap().bytes = bytes.into();
}

#[test]
fn projeto_vazio_ida_e_volta() {
    let p = pacote(Projeto::novo("Vazio"));
    let entradas = p.para_entradas().unwrap();
    assert_eq!(nomes(&entradas), ["manifesto.json", "projeto.json"]);
    assert_eq!(abrir(entradas).unwrap(), p);
}

#[test]
fn projeto_completo_ida_e_volta_com_desenhos_separados() {
    let mut p = pacote(projeto_completo());
    p.miniatura = Some(vec![0x89, b'P', b'N', b'G', 0, 1, 2]);
    // O projeto de exemplo cita dois recursos (conteúdo `test` e `test2`).
    p.recursos.insert(
        "60303ae22b998861bce3b28f33eec1be758a213c86c93c076dbe9f558c11c752.glb".into(),
        b"test2".to_vec(),
    );
    // Um recurso que nenhuma linha da tabela cita não é gravado.
    let mut com_orfao = p.clone();
    com_orfao
        .recursos
        .insert("abc123.glb".into(), b"glTF falso".to_vec());
    let entradas = com_orfao.para_entradas().unwrap();
    assert_eq!(
        nomes(&entradas),
        [
            "manifesto.json",
            "projeto.json",
            "desenhos/00000000-0000-0000-0000-000000000046.json",
            "desenhos/00000000-0000-0000-0000-000000000047.json",
            "miniatura.png",
            "recursos/60303ae22b998861bce3b28f33eec1be758a213c86c93c076dbe9f558c11c752.glb",
        ]
    );
    // projeto.json não leva os desenhos; cada desenho é o JSON do objeto.
    let projeto: serde_json::Value =
        serde_json::from_str(texto(&entradas, "projeto.json")).unwrap();
    assert!(projeto.get("desenhos").is_none());
    assert!(projeto.get("chapas").is_some());
    let desenho: Desenho2D = serde_json::from_str(texto(
        &entradas,
        "desenhos/00000000-0000-0000-0000-000000000047.json",
    ))
    .unwrap();
    assert_eq!(desenho.nome, "Folha A3");
    // JSON legível (indentado).
    assert!(texto(&entradas, "projeto.json").contains("\n  \""));
    assert!(texto(&entradas, "manifesto.json").contains("\n  \"formato\""));

    assert_eq!(abrir(entradas).unwrap(), p);
}

#[test]
fn manifesto_tem_os_campos_combinados() {
    let entradas = pacote(Projeto::novo("x")).para_entradas().unwrap();
    let m: serde_json::Value = serde_json::from_str(texto(&entradas, "manifesto.json")).unwrap();
    assert_eq!(
        m,
        serde_json::json!({
            "formato": "axiordos-arq-projeto",
            "versao_formato": VERSAO_FORMATO,
            "versao_programa": "0.1.0",
            "criado_em": "2026-11-30T00:53:20Z",
            "gravado_em": "2026-12-04T13:45:10Z",
            "id_projeto": "00000000-0000-0000-0000-0000000000a1",
            "id_gravacao": "00000000-0000-0000-0000-0000000000b2",
        })
    );
}

#[test]
fn saida_deterministica() {
    let a = pacote(projeto_completo()).para_entradas().unwrap();
    let b = pacote(projeto_completo()).para_entradas().unwrap();
    assert_eq!(a, b);
    // Abrir e gravar de novo dá os mesmos bytes.
    let c = abrir(a.clone()).unwrap().para_entradas().unwrap();
    assert_eq!(a, c);
}

#[test]
fn ordem_das_entradas_nao_importa_ao_abrir() {
    let p = pacote(projeto_completo());
    let mut entradas = p.para_entradas().unwrap();
    entradas.reverse();
    assert_eq!(abrir(entradas).unwrap(), p);
}

#[test]
fn manifesto_ausente_nao_e_projeto() {
    let mut entradas = pacote(Projeto::novo("x")).para_entradas().unwrap();
    entradas.retain(|e| e.nome != "manifesto.json");
    assert!(matches!(
        abrir(entradas),
        Err(ErroPacote::NaoEProjeto(MotivoNaoProjeto::ManifestoAusente))
    ));
}

#[test]
fn outro_formato_nao_e_projeto() {
    let mut entradas = pacote(Projeto::novo("x")).para_entradas().unwrap();
    trocar(
        &mut entradas,
        "manifesto.json",
        r#"{"formato": "outro-programa", "versao_formato": 1}"#,
    );
    match abrir(entradas) {
        Err(ErroPacote::NaoEProjeto(MotivoNaoProjeto::FormatoDiferente { formato })) => {
            assert_eq!(formato, "outro-programa")
        }
        outro => panic!("{outro:?}"),
    }
}

#[test]
fn manifesto_que_nao_e_json_nao_e_projeto() {
    for conteudo in ["isto não é json", "[1, 2]", r#"{"versao_formato": 1}"#] {
        let mut entradas = pacote(Projeto::novo("x")).para_entradas().unwrap();
        trocar(&mut entradas, "manifesto.json", conteudo);
        assert!(
            matches!(
                abrir(entradas),
                Err(ErroPacote::NaoEProjeto(
                    MotivoNaoProjeto::ManifestoInvalido { .. }
                ))
            ),
            "{conteudo}"
        );
    }
}

#[test]
fn versao_mais_nova_e_recusada_com_as_duas_versoes() {
    let mut entradas = pacote(Projeto::novo("x")).para_entradas().unwrap();
    let mut m: serde_json::Value =
        serde_json::from_str(texto(&entradas, "manifesto.json")).unwrap();
    m["versao_formato"] = serde_json::json!(VERSAO_FORMATO + 1);
    // O resto do manifesto pode nem ser legível por este programa: não importa.
    m["campo_do_futuro"] = serde_json::json!({"x": 1});
    m["gravado_em"] = serde_json::json!(12345);
    trocar(&mut entradas, "manifesto.json", m.to_string());
    trocar(&mut entradas, "projeto.json", "formato binário do futuro");
    let erro = abrir(entradas).unwrap_err();
    match &erro {
        ErroPacote::VersaoMaisNova { arquivo, programa } => {
            assert_eq!((*arquivo, *programa), (VERSAO_FORMATO + 1, VERSAO_FORMATO));
        }
        outro => panic!("{outro:?}"),
    }
    let texto = erro.to_string();
    assert!(
        texto.contains(&format!("versão {}", VERSAO_FORMATO + 1)),
        "{erro}"
    );
    assert!(texto.contains(&format!("({VERSAO_FORMATO})")), "{erro}");
    assert!(texto.contains("atualize o programa"), "{erro}");
}

#[test]
fn versao_sem_conversao_e_recusada() {
    // A lista real só converte da versão 1: a versão 0 não tem caminho até a atual.
    let mut entradas = pacote(Projeto::novo("x")).para_entradas().unwrap();
    let mut m: serde_json::Value =
        serde_json::from_str(texto(&entradas, "manifesto.json")).unwrap();
    m["versao_formato"] = serde_json::json!(0);
    trocar(&mut entradas, "manifesto.json", m.to_string());
    assert!(matches!(
        abrir(entradas),
        Err(ErroPacote::ConversaoAusente { de: 0 })
    ));
}

#[test]
fn projeto_ausente_ou_json_invalido() {
    let mut entradas = pacote(Projeto::novo("x")).para_entradas().unwrap();
    entradas.retain(|e| e.nome != "projeto.json");
    assert!(matches!(
        abrir(entradas),
        Err(ErroPacote::EntradaAusente { nome }) if nome == "projeto.json"
    ));

    let mut entradas = pacote(Projeto::novo("x")).para_entradas().unwrap();
    trocar(&mut entradas, "projeto.json", "{ não é json");
    assert!(matches!(
        abrir(entradas),
        Err(ErroPacote::JsonInvalido { entrada, .. }) if entradas_e(&entrada, "projeto.json")
    ));

    let mut entradas = pacote(projeto_completo()).para_entradas().unwrap();
    trocar(
        &mut entradas,
        "desenhos/00000000-0000-0000-0000-000000000046.json",
        vec![0xFF, 0xFE],
    );
    assert!(matches!(
        abrir(entradas),
        Err(ErroPacote::JsonInvalido { .. })
    ));
}

fn entradas_e(a: &str, b: &str) -> bool {
    a == b
}

#[test]
fn projeto_que_o_modelo_recusa() {
    let mut entradas = pacote(projeto_completo()).para_entradas().unwrap();
    let mut v: serde_json::Value = serde_json::from_str(texto(&entradas, "projeto.json")).unwrap();
    v["aberturas"]["00000000-0000-0000-0000-000000000020"]["parede"] =
        serde_json::json!("00000000-0000-0000-0000-0000000000ff");
    trocar(&mut entradas, "projeto.json", v.to_string());
    assert!(matches!(
        abrir(entradas),
        Err(ErroPacote::ProjetoInvalido { .. })
    ));
}

#[test]
fn desenho_com_nome_ou_lugar_errado() {
    let base = pacote(projeto_completo()).para_entradas().unwrap();
    let nome = "desenhos/00000000-0000-0000-0000-000000000046.json";

    // Nome que não é UUID, UUID em maiúsculas (não canônico), subpasta, sem extensão.
    for errado in [
        "desenhos/planta.json",
        "desenhos/00000000-0000-0000-0000-00000000004A.json",
        "desenhos/x/00000000-0000-0000-0000-000000000046.json",
        "desenhos/00000000-0000-0000-0000-000000000046",
    ] {
        let mut entradas = base.clone();
        entradas.iter_mut().find(|e| e.nome == nome).unwrap().nome = errado.into();
        assert!(
            matches!(abrir(entradas), Err(ErroPacote::DesenhoInvalido { .. })),
            "{errado}"
        );
    }

    // projeto.json que ainda traz a tabela de desenhos.
    let mut entradas = base.clone();
    let mut v: serde_json::Value = serde_json::from_str(texto(&entradas, "projeto.json")).unwrap();
    v["desenhos"] = serde_json::json!({});
    trocar(&mut entradas, "projeto.json", v.to_string());
    assert!(matches!(
        abrir(entradas),
        Err(ErroPacote::DesenhoInvalido { .. })
    ));
}

#[test]
fn nomes_hostis_sao_recusados() {
    for nome in [
        "../fora.json",
        "desenhos/../../fora.json",
        "recursos/..",
        "/etc/passwd",
        "C:/Windows/x",
        "c:x",
        "recursos\\x.png",
        "",
        "recursos//x.png",
        "recursos/./x.png",
        "nulo\0.json",
        "pasta/",
    ] {
        let mut entradas = pacote(Projeto::novo("x")).para_entradas().unwrap();
        entradas.push(Entrada {
            nome: nome.into(),
            bytes: b"{}".to_vec(),
        });
        assert!(
            matches!(abrir(entradas), Err(ErroPacote::NomeInvalido { .. })),
            "{nome:?}"
        );
        assert!(validar_nome(nome).is_err(), "{nome:?}");
    }
    for nome in [
        "manifesto.json",
        "recursos/ab12.glb",
        "desenhos/x.json",
        "a..b.png",
    ] {
        assert!(validar_nome(nome).is_ok(), "{nome:?}");
    }
}

#[test]
fn entrada_repetida_e_recusada() {
    let mut entradas = pacote(Projeto::novo("x")).para_entradas().unwrap();
    let copia = entradas[1].clone();
    entradas.push(copia);
    assert!(matches!(
        abrir(entradas),
        Err(ErroPacote::EntradaRepetida { .. })
    ));
}

#[test]
fn entradas_desconhecidas_sao_ignoradas() {
    let p = pacote(Projeto::novo("x"));
    let mut entradas = p.para_entradas().unwrap();
    entradas.push(Entrada {
        nome: "extras/coisa.txt".into(),
        bytes: b"ignorado".to_vec(),
    });
    assert_eq!(abrir(entradas).unwrap(), p);
}

#[test]
fn limites_de_tamanho() {
    let p = pacote(projeto_completo());
    let entradas = p.para_entradas().unwrap();
    let maior = entradas.iter().map(|e| e.bytes.len() as u64).max().unwrap();
    let total: u64 = entradas.iter().map(|e| e.bytes.len() as u64).sum();

    let limites = Limites {
        max_entrada: maior - 1,
        ..Limites::default()
    };
    assert!(matches!(
        Pacote::de_entradas(entradas.clone(), &limites),
        Err(ErroPacote::EntradaGrande { nome, limite }) if nome == "projeto.json" && limite == maior - 1
    ));

    let limites = Limites {
        max_total: total - 1,
        ..Limites::default()
    };
    assert!(matches!(
        Pacote::de_entradas(entradas.clone(), &limites),
        Err(ErroPacote::PacoteGrande { .. })
    ));

    let limites = Limites {
        max_entradas: entradas.len() - 1,
        ..Limites::default()
    };
    assert!(matches!(
        Pacote::de_entradas(entradas.clone(), &limites),
        Err(ErroPacote::EntradasDemais { .. })
    ));

    // Achado 19: teto próprio para a soma dos JSON (os recursos não contam).
    let soma_json: u64 = entradas
        .iter()
        .filter(|e| Limites::e_json(&e.nome))
        .map(|e| e.bytes.len() as u64)
        .sum();
    assert!(soma_json > 0);
    let limites = Limites {
        max_total_json: soma_json - 1,
        ..Limites::default()
    };
    assert!(matches!(
        Pacote::de_entradas(entradas.clone(), &limites),
        Err(ErroPacote::JsonGrande { limite }) if limite == soma_json - 1
    ));
    let limites = Limites {
        max_total_json: soma_json,
        ..Limites::default()
    };
    assert_eq!(Pacote::de_entradas(entradas.clone(), &limites).unwrap(), p);
    assert_eq!(Limites::default().max_total_json, 256 << 20);

    let exatos = Limites {
        max_entrada: maior,
        max_entrada_json: maior,
        max_total_json: total,
        max_total: total,
        max_entradas: entradas.len(),
    };
    assert_eq!(Pacote::de_entradas(entradas, &exatos).unwrap(), p);
}

#[test]
fn entrada_json_tem_limite_proprio_menor_que_o_dos_recursos() {
    // Padrão: 64 MiB para JSON, 512 MiB para o resto.
    let padrao = Limites::default();
    assert_eq!(padrao.max_entrada_json, 64 << 20);
    assert!(padrao.max_entrada_json < padrao.max_entrada);
    assert_eq!(padrao.limite_da_entrada("projeto.json"), 64 << 20);
    assert_eq!(padrao.limite_da_entrada("desenhos/x.json"), 64 << 20);
    assert_eq!(padrao.limite_da_entrada("miniatura.png"), 512 << 20);
    // Um recurso de nome `.json` é recurso: vale o limite dos recursos.
    assert_eq!(padrao.limite_da_entrada("recursos/abc.json"), 512 << 20);
    // O total não muda com o item: continua 1 GiB.
    assert_eq!(Limites::default().max_total, 1 << 30);

    let limites = Limites {
        max_entrada: 1000,
        max_entrada_json: 100,
        ..Limites::default()
    };
    let mut total = 0;
    let grande = vec![b' '; 500];
    let erro = limites
        .ler_entrada("projeto.json", &mut &grande[..], &mut total)
        .unwrap_err();
    assert!(
        matches!(&erro, ErroPacote::EntradaGrande { nome, limite } if nome == "projeto.json" && *limite == 100),
        "{erro:?}"
    );
    // O mesmo tamanho cabe numa entrada que não é JSON.
    let bytes = limites
        .ler_entrada("miniatura.png", &mut &grande[..], &mut total)
        .unwrap();
    assert_eq!(bytes.len(), 500);
    // E o `Pacote` também confere.
    let entradas = vec![Entrada {
        nome: "manifesto.json".into(),
        bytes: grande,
    }];
    assert!(matches!(
        Pacote::de_entradas(entradas, &limites),
        Err(ErroPacote::EntradaGrande { limite: 100, .. })
    ));
}

#[test]
fn entrada_gigante_para_na_leitura_sem_ler_tudo() {
    // O contêiner de teste declara 10 GB numa entrada; a leitura para no limite.
    let mut bytes = b"CONTEINER-DE-TESTE\n".to_vec();
    bytes.extend(1u32.to_le_bytes());
    bytes.extend(14u32.to_le_bytes());
    bytes.extend(b"miniatura.png!");
    bytes.extend((10u64 << 30).to_le_bytes());
    // Uma fonte "infinita" de zeros depois do cabeçalho.
    let mut origem = SoLeitura(std::io::Read::chain(&bytes[..], std::io::repeat(0)));
    let limites = Limites {
        max_entrada: 1 << 20,
        ..Limites::default()
    };
    let erro = ConteinerDeTeste.ler(&mut origem, &limites).unwrap_err();
    assert!(
        matches!(&erro, ErroPacote::EntradaGrande { nome, limite } if nome == "miniatura.png!" && *limite == 1 << 20),
        "{erro:?}"
    );

    // E o total também é conferido durante a leitura.
    let p = pacote(projeto_completo());
    let gravado = em_bytes(&p.para_entradas().unwrap());
    let limites = Limites {
        max_total: 1000,
        ..Limites::default()
    };
    assert!(matches!(
        ConteinerDeTeste.ler(&mut std::io::Cursor::new(&gravado[..]), &limites),
        Err(ErroPacote::PacoteGrande { limite: 1000 })
    ));
}

#[test]
fn ler_entrada_recusa_nome_hostil_antes_de_ler() {
    let mut total = 0;
    let erro = Limites::default()
        .ler_entrada("../x", &mut &b"abc"[..], &mut total)
        .unwrap_err();
    assert!(matches!(erro, ErroPacote::NomeInvalido { .. }));
    assert_eq!(total, 0);
}

#[test]
fn f64_volta_exato() {
    // `float_roundtrip`: valores decimais "difíceis" voltam bit a bit.
    let mut p = Projeto::novo("x");
    p.transacao("cena", |tx| {
        tx.inserir(Cena {
            nome: "c".into(),
            camera: Camera {
                posicao: [0.1 + 0.2, 1e-300, 123_456_789.123_456_78],
                alvo: [f64::MIN_POSITIVE, -0.0, 2.0f64.sqrt()],
                cima: [0.0, 0.0, 1.0],
                projecao: Projecao::Perspectiva {
                    campo_de_visao: std::f64::consts::PI,
                },
            },
            ambiente: None,
            etiquetas_visiveis: vec![],
        });
        Ok(())
    })
    .unwrap();
    let pc = pacote(p);
    let lido = abrir(pc.para_entradas().unwrap()).unwrap();
    let (_, a) = pc.projeto.cenas().iter().next().unwrap();
    let (_, b) = lido.projeto.cenas().iter().next().unwrap();
    for (x, y) in a.camera.posicao.iter().zip(&b.camera.posicao) {
        assert_eq!(x.to_bits(), y.to_bits());
    }
    for (x, y) in a.camera.alvo.iter().zip(&b.camera.alvo) {
        assert_eq!(x.to_bits(), y.to_bits());
    }
}

/// Achado 9: recurso cujo conteúdo não tem o hash do nome não é erro; vai para a lista de
/// corrompidos, não entra em `recursos` e não conta como ausente. JSON ruim continua erro.
#[test]
fn recurso_com_hash_errado_vira_corrompido_e_nao_ausente() {
    let p = pacote(projeto_completo());
    let mut base = p.clone();
    let nome_a = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08.png";
    // O hash do conteúdo `test` é 9f86d0...; já o `test2` fica com o nome do outro.
    base.recursos.insert(
        "60303ae22b998861bce3b28f33eec1be758a213c86c93c076dbe9f558c11c752.glb".into(),
        b"test2".to_vec(),
    );
    base.recursos.insert(nome_a.into(), b"test".to_vec());
    let entradas = base.para_entradas().unwrap();
    let ok = abrir(entradas.clone()).unwrap();
    assert!(ok.recursos_corrompidos.is_empty());
    assert!(ok.recursos_ausentes().is_empty());

    let mut ruins = entradas.clone();
    trocar(&mut ruins, &format!("recursos/{nome_a}"), b"tesx".to_vec());
    let aberto = abrir(ruins).unwrap();
    assert_eq!(aberto.recursos_corrompidos, [nome_a]);
    assert!(!aberto.recursos.contains_key(nome_a));
    assert!(
        !aberto.recursos_ausentes().iter().any(|n| n == nome_a),
        "corrompido não é ausente"
    );
    assert_eq!(aberto.projeto, p.projeto);

    // Desenho e manifesto estragados continuam fatais.
    let mut ruins = entradas.clone();
    let desenho = ruins
        .iter()
        .find(|e| e.nome.starts_with("desenhos/"))
        .unwrap()
        .nome
        .clone();
    trocar(&mut ruins, &desenho, b"{ nao e json".to_vec());
    assert!(abrir(ruins).is_err());
    let mut ruins = entradas;
    trocar(&mut ruins, "manifesto.json", b"{ nao e json".to_vec());
    assert!(abrir(ruins).is_err());
}
