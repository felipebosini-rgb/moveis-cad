//! O exemplo da versão 8 do formato (porta de correr com trilho) abre, é igual ao esperado, faz ida
//! e volta sem perda; um arquivo v7 abre pela conversão 7 → 8 e grava igual, exceto o número da
//! versão; e um programa que só conhece até a versão 7 recusa o arquivo v8 (por isso a versão
//! sobe: ele não conhece a frente de correr nem o trilho e perderia as folhas ao regravar).
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v8/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v8.axarq` (gravado pelo programa de hoje e **nunca mais regravado**). O
//! projeto é o [`projeto_completo_v8`]: o completo da versão 7 com um terceiro trecho no móvel
//! `0x78`, com uma porta de correr de duas folhas e o trilho.
//!
//! Para gravar (só ao criar o exemplo; recusa se já existe):
//! `GRAVAR_EXEMPLO=1 cargo test -p arquivo --test formato_v8 -- --ignored`.

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use arquivo::conversao::CONVERSOES;
use arquivo::*;
use comum::*;
use modelo::VERSAO_FORMATO;

/// SHA-256 de `exemplo-v8.axarq`. Se mudar, alguém regravou o arquivo (proibido). Preenchido
/// depois de gravar o exemplo.
const SHA256_DO_EXEMPLO_V8: &str =
    "1b82f22bb8f06c6b324bd44bb7402cae85f15d4a577af1ceac48a28b3c51eac7";

/// SHA-256 de `exemplo-v8.axarq` (fixo desde a versão 8).
const SHA256_DO_EXEMPLO_V7: &str =
    "5e68ec8b509cfeb3c9779e48e890d1ce23adea52f5ccf9ebb5d0fd0a229fabcb";

const MINIATURA: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

fn esperado() -> Pacote {
    let mut recursos = BTreeMap::new();
    recursos.insert(
        "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08.png".to_owned(),
        b"test".to_vec(),
    );
    recursos.insert(
        "60303ae22b998861bce3b28f33eec1be758a213c86c93c076dbe9f558c11c752.glb".to_owned(),
        b"test2".to_vec(),
    );
    Pacote {
        manifesto: manifesto_fixo(),
        projeto: projeto_completo_v8(),
        miniatura: Some(MINIATURA.to_vec()),
        recursos,
        recursos_corrompidos: Vec::new(),
        laudos: std::collections::BTreeMap::new(),
    }
}

/// Lê as entradas da pasta do exemplo (nomes com `/`), em ordem de nome.
fn ler_pasta(raiz: &Path) -> Vec<Entrada> {
    fn visitar(raiz: &Path, pasta: &Path, saida: &mut Vec<Entrada>) {
        for e in fs::read_dir(pasta).unwrap() {
            let caminho = e.unwrap().path();
            if caminho.is_dir() {
                visitar(raiz, &caminho, saida);
            } else {
                let nome = caminho
                    .strip_prefix(raiz)
                    .unwrap()
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                saida.push(Entrada {
                    nome,
                    bytes: fs::read(&caminho).unwrap(),
                });
            }
        }
    }
    let mut v = Vec::new();
    visitar(raiz, raiz, &mut v);
    v.sort_by(|a, b| a.nome.cmp(&b.nome));
    v
}

#[test]
fn exemplo_v8_abre_pela_conversao_e_e_igual_ao_esperado() {
    let entradas = ler_pasta(&dados("v8"));
    let lido =
        Pacote::de_entradas(entradas.clone(), &Limites::default()).expect("o exemplo v8 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);

    // Gravar hoje dá as mesmas entradas do exemplo, exceto a versão e o canto padrão que a
    // conversão 8 → 9 acrescenta aos móveis de mais de um trecho (o JSON, sem o fim de linha
    // que o git pode trocar no Windows).
    let mut gravado = esperado().para_entradas().unwrap();
    gravado.sort_by(|a, b| a.nome.cmp(&b.nome));
    let antigas = entradas;
    assert_eq!(gravado.len(), antigas.len());
    for (novo, velho) in gravado.iter().zip(&antigas) {
        assert_eq!(novo.nome, velho.nome);
        match novo.nome.as_str() {
            "manifesto.json" => {
                let mut m: serde_json::Value = serde_json::from_slice(&velho.bytes).unwrap();
                m["versao_formato"] = serde_json::json!(VERSAO_FORMATO);
                assert_eq!(
                    serde_json::from_slice::<serde_json::Value>(&novo.bytes).unwrap(),
                    m
                );
            }
            "projeto.json" => {
                let p = projeto_ate_a_atual(8, serde_json::from_slice(&velho.bytes).unwrap());
                let hoje: serde_json::Value = serde_json::from_slice(&novo.bytes).unwrap();
                assert_eq!(hoje, p);
            }
            _ => assert_eq!(novo.bytes, velho.bytes, "{}", novo.nome),
        }
    }
}

#[test]
fn exemplo_v8_abre_como_documento() {
    let pasta = PastaTemp::nova("v8");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v8")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, projeto_completo_v8());
    assert!(
        matches!(
            a.avisos.as_slice(),
            [Aviso::ArquivoDeVersaoAnterior { arquivo: 8, .. }]
        ),
        "{:?}",
        a.avisos
    );
    assert_eq!(a.documento.id_projeto(), manifesto_fixo().id_projeto);
    assert_eq!(a.documento.miniatura(), Some(MINIATURA));
    assert_eq!(a.documento.recursos(), &esperado().recursos);
    // E grava de volta com a porta de correr, os recursos e a miniatura.
    let mut doc = a.documento;
    doc.salvar(&a.projeto).unwrap();
    let bytes = fs::read(&caminho).unwrap();
    let relido = Pacote::de_entradas(
        ConteinerDeTeste
            .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
            .unwrap(),
        &Limites::default(),
    )
    .unwrap();
    assert_eq!(relido.projeto, esperado().projeto);
    assert_eq!(relido.miniatura, esperado().miniatura);
    assert_eq!(relido.recursos, esperado().recursos);
}

#[test]
fn exemplo_v8_axarq_nao_foi_regravado() {
    let bytes = fs::read(dados("exemplo-v8.axarq")).expect("o exemplo da versão 8 existe");
    assert_eq!(hash_sha256(&bytes), SHA256_DO_EXEMPLO_V8);
}

#[test]
fn exemplo_v8_axarq_e_um_zip_real_que_abre_e_e_igual_ao_esperado() {
    let bytes = fs::read(dados("exemplo-v8.axarq")).expect("o exemplo da versão 8 existe");
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v8 abre");
    let nomes: Vec<&str> = entradas.iter().map(|e| e.nome.as_str()).collect();
    let esperadas = esperado().para_entradas().unwrap();
    let nomes_esperados: Vec<&str> = esperadas.iter().map(|e| e.nome.as_str()).collect();
    assert_eq!(nomes, nomes_esperados);
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v8 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.miniatura.as_deref(), Some(MINIATURA));
}

#[test]
fn exemplo_v8_axarq_abre_como_documento_e_regrava() {
    let pasta = PastaTemp::nova("v8-zip");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v8.axarq"), &caminho).unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
    assert_eq!(a.projeto, projeto_completo_v8());
    assert!(
        matches!(
            a.avisos.as_slice(),
            [Aviso::ArquivoDeVersaoAnterior { arquivo: 8, .. }]
        ),
        "{:?}",
        a.avisos
    );
    // Regravado pelo programa de hoje, ainda é o mesmo projeto, com a mesma porta de correr.
    let mut doc = a.documento;
    doc.salvar(&a.projeto).unwrap();
    doc.fechar().unwrap();
    let bytes = fs::read(&caminho).unwrap();
    let relido = Pacote::de_entradas(
        ConteinerZip
            .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
            .unwrap(),
        &Limites::default(),
    )
    .unwrap();
    assert_eq!(relido.projeto, esperado().projeto);
    assert_eq!(relido.recursos, esperado().recursos);
    assert_eq!(relido.miniatura, esperado().miniatura);
}

/// As frentes de um projeto em JSON (de todos os trechos de todas as receitas).
fn frentes(projeto: &serde_json::Value) -> Vec<&serde_json::Value> {
    let mut saida = Vec::new();
    for movel in projeto["moveis"].as_object().unwrap().values() {
        let Some(trechos) = movel["receita"]["trechos"].as_array() else {
            continue;
        };
        for t in trechos {
            saida.extend(t["frentes"].as_array().unwrap());
        }
    }
    saida
}

/// O exemplo v8 traz a frente de correr do trecho C (as folhas, o trilho e as roldanas), os
/// itens de trilho e de roldanas, e as chaves novas; nenhuma outra frente grava `correr`.
#[test]
fn exemplo_v8_tem_o_que_a_versao_traz() {
    let entradas = ler_pasta(&dados("v8"));
    let projeto = entradas.iter().find(|e| e.nome == "projeto.json").unwrap();
    let texto = String::from_utf8(projeto.bytes.clone()).unwrap();
    let json: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(json["meta"]["versao_formato"], 8);
    let todas = frentes(&json);
    let com: Vec<_> = todas.iter().filter(|f| f.get("correr").is_some()).collect();
    assert_eq!(com.len(), 1, "só a frente do trecho C é de correr");
    let f = com[0];
    assert_eq!(f["tipo"]["tipo"], "correr");
    assert_eq!(f["correr"]["montagem"], "interna");
    assert_eq!(f["correr"]["larguras"].as_array().unwrap().len(), 2);
    assert_eq!(f["correr"]["larguras"][1]["tipo"], "fixo");
    assert_eq!(f["correr"]["larguras"][1]["valor"], 600.0);
    assert_eq!(
        f["correr"]["trilho"],
        "00000000-0000-0000-0000-00000000001c"
    );
    assert_eq!(
        f["correr"]["roldanas"],
        "00000000-0000-0000-0000-00000000001d"
    );
    let regras: Vec<&str> = json["itens_ferragem"]
        .as_object()
        .unwrap()
        .values()
        .filter_map(|i| i["regra"]["modelo"].as_str())
        .collect();
    assert!(regras.contains(&"trilho") && regras.contains(&"sem_usinagem"));
    // As chapas e ferragens do trecho C levam as chaves novas.
    assert!(texto.contains("porta_correr"));
    assert!(texto.contains("\"tipo\": \"trilho\""));
    assert!(texto.contains("\"tipo\": \"roldana\""));
    // O padrão de correr não é gravado enquanto tem os valores iniciais.
    assert!(!texto.contains("sobreposicao_folhas"));
    // O que as versões anteriores trouxeram segue no v8.
    let lido = Pacote::de_entradas(entradas, &Limites::default()).unwrap();
    assert_eq!(lido.projeto.vistas().len(), 2);
    assert_eq!(lido.projeto.pranchas().len(), 2);
    assert!(
        lido.projeto
            .moveis()
            .iter()
            .any(|(_, m)| m.receita.as_ref().is_some_and(|r| r.trechos.len() == 3))
    );
}

/// Um projeto v8 **sem** porta de correr grava igual ao v7, exceto o número da versão: o exemplo
/// v7, aberto pela conversão, regrava sem `correr` em frente nenhuma e sem `correr` no padrão.
#[test]
fn projeto_sem_porta_de_correr_grava_igual_ao_v7_exceto_a_versao() {
    let v7 = ler_pasta(&dados("v7"));
    let projeto_v7: serde_json::Value =
        serde_json::from_slice(&v7.iter().find(|e| e.nome == "projeto.json").unwrap().bytes)
            .unwrap();
    let lido = Pacote::de_entradas(v7, &Limites::default()).unwrap();
    let gravado = lido.para_entradas().unwrap();
    let hoje: serde_json::Value = serde_json::from_slice(
        &gravado
            .iter()
            .find(|e| e.nome == "projeto.json")
            .unwrap()
            .bytes,
    )
    .unwrap();
    assert!(frentes(&hoje).iter().all(|f| f.get("correr").is_none()));
    let esperado = projeto_ate_a_atual(7, projeto_v7);
    assert_eq!(hoje, esperado);
}

/// Um programa que só conhece até a versão 7 recusa o arquivo v8 com a versão dele e a do
/// programa, antes de olhar o resto, sem mexer em nada: o arquivo no disco fica como está.
#[test]
fn programa_da_versao_7_recusa_o_arquivo_v8_sem_perda() {
    let bytes = fs::read(dados("exemplo-v8.axarq")).unwrap();
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .unwrap();
    // O programa de antes da versão 8 tinha esta lista de conversões (1 → 2 até 6 → 7) e
    // destino 7.
    let erro =
        Pacote::de_entradas_com_conversoes(entradas, &Limites::default(), 7, &CONVERSOES[..6])
            .unwrap_err();
    match &erro {
        ErroPacote::VersaoMaisNova { arquivo, programa } => {
            assert_eq!((*arquivo, *programa), (8, 7));
        }
        outro => panic!("{outro:?}"),
    }
    let texto = erro.to_string();
    assert!(
        texto.contains("versão 8") && texto.contains("(7)"),
        "{texto}"
    );
    assert!(texto.contains("atualize o programa"), "{texto}");
    assert_eq!(fs::read(dados("exemplo-v8.axarq")).unwrap(), bytes);
    // O v7 de ouro segue como era.
    let v7 = fs::read(dados("exemplo-v7.axarq")).unwrap();
    assert_eq!(hash_sha256(&v7), SHA256_DO_EXEMPLO_V7);
}

/// Um arquivo gravado por uma versão mais nova que a deste programa (aqui a 10) é recusado com o
/// aviso de versão mais nova, antes de tentar ler o resto.
#[test]
fn versao_futura_e_recusada_com_o_aviso_de_versao_mais_nova() {
    let futura = modelo::VERSAO_FORMATO + 1;
    let mut entradas = ler_pasta(&dados("v8"));
    for e in &mut entradas {
        if e.nome == "manifesto.json" {
            let mut m: serde_json::Value = serde_json::from_slice(&e.bytes).unwrap();
            m["versao_formato"] = serde_json::json!(futura);
            e.bytes = serde_json::to_vec_pretty(&m).unwrap();
        }
    }
    let erro = Pacote::de_entradas(entradas, &Limites::default()).unwrap_err();
    assert!(
        matches!(
            erro,
            ErroPacote::VersaoMaisNova {
                arquivo,
                programa
            } if arquivo == futura && programa == modelo::VERSAO_FORMATO
        ),
        "{erro:?}"
    );
    assert!(
        erro.to_string().contains(&format!("versão {futura}"))
            && erro.to_string().contains("mais nova"),
        "{erro}"
    );
}

/// Um arquivo v7 abre pela conversão 7 → 8 pelo `Documento`, recebe o trecho com a porta de
/// correr, e o que se grava depois reabre igual (e como v8).
#[test]
fn arquivo_v7_abre_como_v8_recebe_porta_de_correr_e_regrava_sem_perda() {
    let pasta = PastaTemp::nova("v7-para-v8");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v7.axarq"), &caminho).unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
    assert_eq!(a.projeto, projeto_completo_v7());
    assert_eq!(a.projeto.meta().versao_formato, VERSAO_FORMATO);
    let alvo = projeto_completo_v8();
    let movel: modelo::Id<modelo::Movel> = modelo::Id::de_uuid(modelo::Uuid::from_u128(0x78));
    let receita = alvo.obter(movel).unwrap().receita.clone().unwrap();
    let mut projeto = a.projeto;
    let mut doc = a.documento;
    projeto
        .transacao("porta de correr", |tx| {
            for (id, item) in alvo.itens_ferragem().iter() {
                if projeto_completo_v7().obter(id).is_none() {
                    tx.inserir_com_id(id, item.clone())?;
                }
            }
            tx.alterar(movel, |m| m.receita = Some(receita))?;
            for (id, c) in alvo.chapas().iter() {
                if projeto_completo_v7().obter(id).is_none() {
                    tx.inserir_com_id(id, c.clone())?;
                }
            }
            for (id, f) in alvo.ferragens().iter() {
                if projeto_completo_v7().obter(id).is_none() {
                    tx.inserir_com_id(id, f.clone())?;
                }
            }
            Ok(())
        })
        .unwrap();
    assert_eq!(projeto, alvo);
    doc.salvar(&projeto).unwrap();
    doc.fechar().unwrap();
    let bytes = fs::read(&caminho).unwrap();
    let relido = Pacote::de_entradas(
        ConteinerZip
            .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
            .unwrap(),
        &Limites::default(),
    )
    .unwrap();
    assert_eq!(relido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(relido.projeto, projeto);
    // O v7 original dos dados de teste continua como era.
    let v7 = fs::read(dados("exemplo-v7.axarq")).unwrap();
    assert_eq!(hash_sha256(&v7), SHA256_DO_EXEMPLO_V7);
}

/// Dados de correr inválidos dentro de um arquivo v8 (uma folha só, dobradiça na frente de
/// correr, trilho que não existe, tipo de frente sem folhas): recusados ao abrir, dizendo onde.
#[test]
fn arquivo_v8_com_correr_invalido_e_recusado_ao_abrir() {
    let boas = ler_pasta(&dados("v8"));
    Pacote::de_entradas(boas.clone(), &Limites::default()).expect("a base abre");
    let mutar = |f: &dyn Fn(&mut serde_json::Value)| -> String {
        let mut entradas = boas.clone();
        let e = entradas
            .iter_mut()
            .find(|e| e.nome == "projeto.json")
            .unwrap();
        let mut v: serde_json::Value = serde_json::from_slice(&e.bytes).unwrap();
        // A frente de correr: a que tem o campo `correr`.
        fn achar(v: &mut serde_json::Value) -> Option<&mut serde_json::Value> {
            if v.as_object().is_some_and(|o| o.contains_key("correr")) {
                return Some(v);
            }
            match v {
                serde_json::Value::Object(o) => o.values_mut().find_map(achar),
                serde_json::Value::Array(a) => a.iter_mut().find_map(achar),
                _ => None,
            }
        }
        f(achar(&mut v["moveis"]).expect("o exemplo tem porta de correr"));
        e.bytes = serde_json::to_vec(&v).unwrap();
        match Pacote::de_entradas(entradas, &Limites::default()) {
            Err(ErroPacote::ProjetoInvalido { detalhe }) => detalhe,
            outro => panic!("devia ser ProjetoInvalido: {outro:?}"),
        }
    };
    let uma_folha = mutar(&|f| {
        f["correr"]["larguras"] = serde_json::json!([{"tipo": "proporcao", "valor": 1}]);
    });
    assert!(uma_folha.contains("folhas"), "{uma_folha}");
    let com_dobradica = mutar(&|f| {
        f["dobradica"] = serde_json::json!("00000000-0000-0000-0000-000000000017");
    });
    assert!(com_dobradica.contains("dobradica"), "{com_dobradica}");
    let sem_trilho = mutar(&|f| {
        f["correr"]["trilho"] = serde_json::json!("00000000-0000-0000-0000-0000000fffff");
    });
    assert!(sem_trilho.contains("correr.trilho"), "{sem_trilho}");
    let sem_folhas = mutar(&|f| {
        f.as_object_mut().unwrap().remove("correr");
    });
    assert!(
        sem_folhas.contains("não tem os dados das folhas"),
        "{sem_folhas}"
    );
}

#[test]
#[ignore = "só para gravar o exemplo do ZIP (nunca regrava um existente)"]
fn gravar_exemplo_zip() {
    if std::env::var("GRAVAR_EXEMPLO").as_deref() != Ok("1") {
        return;
    }
    let destino = dados("exemplo-v8.axarq");
    assert!(!destino.exists(), "exemplo-v8.axarq nunca é regravado");
    let mut arquivo = fs::File::create(destino).unwrap();
    ConteinerZip
        .escrever(&esperado().para_entradas().unwrap(), &mut arquivo)
        .unwrap();
}

#[test]
#[ignore = "só para gravar as entradas soltas do exemplo (nunca regrava)"]
fn gravar_exemplo() {
    if std::env::var("GRAVAR_EXEMPLO").as_deref() != Ok("1") {
        return;
    }
    let raiz = dados("v8");
    assert!(
        !raiz.exists(),
        "as entradas da versão 8 nunca são regravadas"
    );
    for e in esperado().para_entradas().unwrap() {
        let caminho = raiz.join(&e.nome);
        fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        fs::write(caminho, &e.bytes).unwrap();
    }
}
