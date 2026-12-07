//! O exemplo da versão 5 do formato (receita do móvel com trechos) abre, é igual ao esperado, faz
//! ida e volta sem perda, e a versão 4 abre como versão 5.
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v5/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v5.axarq` (gravado pelo programa de hoje e **nunca mais regravado**). O
//! projeto é o [`projeto_completo_v5`]: o completo da versão 4 (vistas, pranchas, carimbo, desenho
//! livre de uma vista) com um segundo trecho ("B") no móvel que tinha um só.
//!
//! Para gravar (só ao criar o exemplo; recusa se já existe):
//! `GRAVAR_EXEMPLO=1 cargo test -p arquivo --test formato_v5 -- --ignored`.

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use arquivo::conversao::CONVERSOES;
use arquivo::*;
use comum::*;
use modelo::VERSAO_FORMATO;

/// SHA-256 de `exemplo-v5.axarq`. Se mudar, alguém regravou o arquivo (proibido).
const SHA256_DO_EXEMPLO_V5: &str =
    "a617dbde636fefb06e31f0171d75f2dc33831e1d70b186bbaf2378e3949378d1";

/// SHA-256 de `exemplo-v4.axarq` (fixo desde a versão 5).
const SHA256_DO_EXEMPLO_V4: &str =
    "9406e3a62835f5c220ef8e23314fa08acece2c40cf704f31370c254f2693aff5";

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
        projeto: projeto_completo_v5(),
        miniatura: Some(MINIATURA.to_vec()),
        recursos,
        recursos_corrompidos: Vec::new(),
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
fn exemplo_v5_abre_e_e_igual_ao_esperado() {
    let entradas = ler_pasta(&dados("v5"));
    let lido =
        Pacote::de_entradas(entradas.clone(), &Limites::default()).expect("o exemplo v5 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, 5);

    // Gravar hoje dá os mesmos bytes do exemplo (no JSON, fora a troca de fim de linha que o git
    // pode fazer ao baixar no Windows): ida e volta sem perda.
    let mut gravado = esperado().para_entradas().unwrap();
    gravado.sort_by(|a, b| a.nome.cmp(&b.nome));
    let sem_cr = |v: Vec<Entrada>| -> Vec<Entrada> {
        v.into_iter()
            .map(|mut e| {
                if e.nome.ends_with(".json") {
                    e.bytes.retain(|&b| b != b'\r');
                }
                e
            })
            .collect()
    };
    assert_eq!(gravado, sem_cr(entradas));
}

#[test]
fn exemplo_v5_abre_como_documento() {
    let pasta = PastaTemp::nova("v5");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v5")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, projeto_completo_v5());
    assert_eq!(a.documento.id_projeto(), manifesto_fixo().id_projeto);
    assert_eq!(
        a.documento.id_gravacao(),
        Some(manifesto_fixo().id_gravacao)
    );
    assert_eq!(a.documento.miniatura(), Some(MINIATURA));
    assert_eq!(a.documento.recursos(), &esperado().recursos);
    // E grava de volta com os mesmos recursos e miniatura.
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
fn exemplo_v5_axarq_nao_foi_regravado() {
    let bytes = fs::read(dados("exemplo-v5.axarq")).expect("o exemplo da versão 5 existe");
    assert_eq!(hash_sha256(&bytes), SHA256_DO_EXEMPLO_V5);
}

#[test]
fn exemplo_v5_axarq_e_um_zip_real_que_abre_e_e_igual_ao_esperado() {
    let bytes = fs::read(dados("exemplo-v5.axarq")).expect("o exemplo da versão 5 existe");
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v5 abre");
    let nomes: Vec<&str> = entradas.iter().map(|e| e.nome.as_str()).collect();
    let esperadas = esperado().para_entradas().unwrap();
    let nomes_esperados: Vec<&str> = esperadas.iter().map(|e| e.nome.as_str()).collect();
    assert_eq!(nomes, nomes_esperados);
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v5 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, 5);
    assert_eq!(lido.miniatura.as_deref(), Some(MINIATURA));
}

#[test]
fn exemplo_v5_axarq_abre_como_documento_e_regrava() {
    let pasta = PastaTemp::nova("v5-zip");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v5.axarq"), &caminho).unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
    assert_eq!(a.projeto, projeto_completo_v5());
    assert!(a.avisos.is_empty());
    assert_eq!(a.documento.id_projeto(), manifesto_fixo().id_projeto);
    assert_eq!(a.documento.recursos(), &esperado().recursos);
    // Regravado pelo programa de hoje, ainda é o mesmo projeto, com os mesmos recursos.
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

/// O exemplo v5 tem tudo o que a versão traz: receita com `trechos` (um móvel com dois), as vistas
/// e pranchas da versão 4 e o desenho da prancha numa entrada própria. Receita sem `caixa`,
/// `interior` e `frentes` soltos: eles vivem dentro de cada trecho.
#[test]
fn exemplo_v5_tem_o_que_a_versao_traz() {
    let lido = Pacote::de_entradas(ler_pasta(&dados("v5")), &Limites::default()).unwrap();
    assert_eq!(lido.projeto.vistas().len(), 2);
    assert_eq!(lido.projeto.pranchas().len(), 2);
    assert_eq!(lido.projeto.desenhos().len(), 4);
    assert_eq!(lido.manifesto.versao_formato, 5);
    let entradas = ler_pasta(&dados("v5"));
    let projeto = entradas.iter().find(|e| e.nome == "projeto.json").unwrap();
    let texto = String::from_utf8(projeto.bytes.clone()).unwrap();
    assert!(texto.contains("\"vistas\""));
    assert!(texto.contains("\"pranchas\""));
    assert!(texto.contains("\"trechos\""));
    let json: serde_json::Value = serde_json::from_str(&texto).unwrap();
    let receita = &json["moveis"]["00000000-0000-0000-0000-000000000078"]["receita"];
    assert_eq!(receita["trechos"].as_array().unwrap().len(), 2);
    assert!(receita.get("caixa").is_none() && receita.get("interior").is_none());
    assert!(
        !texto.contains("\"desenhos\""),
        "os desenhos ficam em entradas próprias"
    );
    let janelas: String = entradas
        .iter()
        .filter(|e| e.nome.starts_with("desenhos/"))
        .map(|e| String::from_utf8(e.bytes.clone()).unwrap())
        .collect();
    assert!(janelas.contains("\"travada\": true"));
    assert!(janelas.contains("\"tipo\": \"prancha\""));
    assert!(janelas.contains("\"tipo\": \"vista\""));
}

/// Um programa que só conhece até a versão 4 recusa o arquivo v5 com a versão dele e a do
/// programa, antes de olhar o resto, sem mexer em nada: o arquivo no disco fica como está.
#[test]
fn programa_da_versao_4_recusa_o_arquivo_v5_sem_perda() {
    let bytes = fs::read(dados("exemplo-v5.axarq")).unwrap();
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .unwrap();
    // O programa de antes da versão 5 tinha esta lista de conversões (1 → 2, 2 → 3 e 3 → 4) e destino 4.
    let erro =
        Pacote::de_entradas_com_conversoes(entradas, &Limites::default(), 4, &CONVERSOES[..3])
            .unwrap_err();
    match &erro {
        ErroPacote::VersaoMaisNova { arquivo, programa } => {
            assert_eq!((*arquivo, *programa), (5, 4));
        }
        outro => panic!("{outro:?}"),
    }
    let texto = erro.to_string();
    assert!(
        texto.contains("versão 5") && texto.contains("(4)"),
        "{texto}"
    );
    assert!(texto.contains("atualize o programa"), "{texto}");
    assert_eq!(fs::read(dados("exemplo-v5.axarq")).unwrap(), bytes);
}

/// Um arquivo da versão 4 abre como versão 5 pelo `Documento`, aceita um trecho novo na receita, e
/// o que se grava depois reabre igual.
#[test]
fn arquivo_v4_abre_como_v5_recebe_trecho_e_regrava_sem_perda() {
    let pasta = PastaTemp::nova("v4-para-v5");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v4.axarq"), &caminho).unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
    assert_eq!(a.projeto, projeto_completo_v4());
    assert_eq!(a.projeto.meta().versao_formato, 5);
    let movel: modelo::Id<modelo::Movel> = modelo::Id::de_uuid(modelo::Uuid::from_u128(0x78));
    let mut projeto = a.projeto;
    let mut doc = a.documento;
    projeto
        .transacao("segundo trecho", |tx| {
            tx.alterar(movel, |m| {
                let r = m.receita.as_mut().expect("o móvel 0x78 tem receita");
                assert_eq!(r.trechos.len(), 1);
                let mut trecho = r.trechos[0].clone();
                trecho.interior = modelo::Vao {
                    no: r.proximo_no,
                    conteudo: modelo::Conteudo::Livre(Vec::new()),
                };
                trecho.frentes.clear();
                r.proximo_no += 1;
                r.trechos.push(trecho);
            })
        })
        .unwrap();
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
    assert_eq!(relido.recursos, esperado().recursos);
    // O v4 original dos dados de teste continua como era.
    let v4 = fs::read(dados("exemplo-v4.axarq")).unwrap();
    assert_eq!(hash_sha256(&v4), SHA256_DO_EXEMPLO_V4);
}

/// Receita malformada no arquivo v4 (sem `caixa`): a conversão 4 → 5 falha dizendo qual móvel, e o
/// arquivo no disco não é mexido.
#[test]
fn arquivo_v4_com_receita_malformada_falha_ao_converter_sem_mexer() {
    let pasta = PastaTemp::nova("v4-malformado");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("estragado.axarq");
    let mut entradas = ler_pasta(&dados("v4"));
    let e = entradas
        .iter_mut()
        .find(|e| e.nome == "projeto.json")
        .unwrap();
    let mut v: serde_json::Value = serde_json::from_slice(&e.bytes).unwrap();
    v["moveis"]["00000000-0000-0000-0000-000000000078"]["receita"]
        .as_object_mut()
        .unwrap()
        .remove("caixa")
        .expect("a receita v4 tinha caixa");
    e.bytes = serde_json::to_vec(&v).unwrap();
    // Pelo pacote: erro de conversão 4 → 5 com o móvel no texto.
    match Pacote::de_entradas(entradas.clone(), &Limites::default()) {
        Err(ErroPacote::ConversaoFalhou { de: 4, motivo }) => {
            assert!(
                motivo.contains("00000000-0000-0000-0000-000000000078"),
                "{motivo}"
            );
            assert!(motivo.contains("caixa"), "{motivo}");
        }
        outro => panic!("{outro:?}"),
    }
    // Pelo documento: não abre, e o arquivo fica byte a byte como estava.
    let bytes = em_bytes(&entradas);
    fs::write(&caminho, &bytes).unwrap();
    assert!(Documento::abrir(&caminho, configuracao(&relogio)).is_err());
    assert_eq!(fs::read(&caminho).unwrap(), bytes);
}

/// Receita sem trecho, ou com trechos demais, dentro de um arquivo v5: recusada ao abrir.
#[test]
fn arquivo_v5_com_receita_sem_trecho_e_recusado_ao_abrir() {
    let mut entradas = ler_pasta(&dados("v5"));
    let e = entradas
        .iter_mut()
        .find(|e| e.nome == "projeto.json")
        .unwrap();
    let mut v: serde_json::Value = serde_json::from_slice(&e.bytes).unwrap();
    v["moveis"]["00000000-0000-0000-0000-000000000078"]["receita"]["trechos"] =
        serde_json::json!([]);
    e.bytes = serde_json::to_vec(&v).unwrap();
    match Pacote::de_entradas(entradas, &Limites::default()) {
        Err(ErroPacote::ProjetoInvalido { detalhe }) => {
            assert!(detalhe.contains("trecho"), "{detalhe}");
        }
        outro => panic!("devia ser ProjetoInvalido: {outro:?}"),
    }
}

/// Escala absurda, folha gigante e nome vazio dentro do arquivo: recusados ao abrir, com o que
/// está errado, sem pânico.
#[test]
fn arquivo_v5_hostil_e_recusado_ao_abrir() {
    let boas = ler_pasta(&dados("v5"));
    Pacote::de_entradas(boas.clone(), &Limites::default()).expect("a base abre");
    let mutar = |f: &dyn Fn(&mut serde_json::Value)| -> String {
        let mut entradas = boas.clone();
        let e = entradas
            .iter_mut()
            .find(|e| e.nome == "projeto.json")
            .unwrap();
        let mut v: serde_json::Value = serde_json::from_slice(&e.bytes).unwrap();
        f(&mut v);
        e.bytes = serde_json::to_vec(&v).unwrap();
        match Pacote::de_entradas(entradas, &Limites::default()) {
            Err(ErroPacote::ProjetoInvalido { detalhe }) => detalhe,
            outro => panic!("devia ser ProjetoInvalido: {outro:?}"),
        }
    };
    let vista = "00000000-0000-0000-0000-000000000400";
    let prancha = "00000000-0000-0000-0000-000000000411";
    assert!(mutar(&|v| v["vistas"][vista]["escala"] = serde_json::json!(0)).contains("escala"));
    assert!(
        mutar(&|v| v["vistas"][vista]["escala"] = serde_json::json!(4_000_000_000_u64))
            .contains("escala")
    );
    assert!(mutar(&|v| v["vistas"][vista]["nome"] = serde_json::json!("  ")).contains("vazio"));
    assert!(
        mutar(&|v| v["pranchas"][prancha]["formato"]["largura"] = serde_json::json!(1e9))
            .contains("formato.largura")
    );
    assert!(mutar(&|v| v["pranchas"][prancha]["numero"] = serde_json::json!(1)).contains("numero"));
}

#[test]
#[ignore = "só para gravar o exemplo do ZIP (nunca regrava um existente)"]
fn gravar_exemplo_zip() {
    if std::env::var("GRAVAR_EXEMPLO").as_deref() != Ok("1") {
        return;
    }
    let destino = dados("exemplo-v5.axarq");
    assert!(!destino.exists(), "exemplo-v5.axarq nunca é regravado");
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
    let raiz = dados("v5");
    assert!(
        !raiz.exists(),
        "as entradas da versão 5 nunca são regravadas"
    );
    for e in esperado().para_entradas().unwrap() {
        let caminho = raiz.join(&e.nome);
        fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        fs::write(caminho, &e.bytes).unwrap();
    }
}
