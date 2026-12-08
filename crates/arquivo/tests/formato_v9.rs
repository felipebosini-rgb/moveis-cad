//! O exemplo da versão 9 do formato (cantos entre trechos: o U do móvel `0x78`, com o canto de
//! cada trecho) abre, é igual ao esperado, faz ida e volta sem perda; e um programa que só conhece
//! até a versão 9 recusa o arquivo v10 (por isso a versão sobe: ele não conhece o canto e perderia
//! os cantos ao regravar). Os arquivos v8 abrem pela conversão 8 → 9 (ver `formato_v9`).
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v9/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v9.axarq` (gravado pelo programa de hoje e **nunca mais regravado**). O
//! projeto é o [`projeto_completo_v8`]: o completo da versão 7 com um terceiro trecho no móvel
//! `0x78`, com uma porta de correr de duas folhas e o trilho.
//!
//! Para gravar (só ao criar o exemplo; recusa se já existe):
//! `GRAVAR_EXEMPLO=1 cargo test -p arquivo --test formato_v9 -- --ignored`.

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use arquivo::*;
use comum::*;
use modelo::VERSAO_FORMATO;

/// SHA-256 de `exemplo-v9.axarq`. Se mudar, alguém regravou o arquivo (proibido). Preenchido
/// depois de gravar o exemplo.
const SHA256_DO_EXEMPLO_V9: &str =
    "36fb1188deef2a6347e093bf17c86a7ef940073ae091e3aafe007f0f3ce8167f";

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
fn exemplo_v9_abre_e_e_igual_ao_esperado() {
    let entradas = ler_pasta(&dados("v9"));
    let lido =
        Pacote::de_entradas(entradas.clone(), &Limites::default()).expect("o exemplo v9 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);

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
fn exemplo_v9_abre_como_documento() {
    let pasta = PastaTemp::nova("v9");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v9")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, projeto_completo_v8());
    assert!(a.avisos.is_empty(), "{:?}", a.avisos);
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
fn exemplo_v9_axarq_nao_foi_regravado() {
    let bytes = fs::read(dados("exemplo-v9.axarq")).expect("o exemplo da versão 8 existe");
    assert_eq!(hash_sha256(&bytes), SHA256_DO_EXEMPLO_V9);
}

#[test]
fn exemplo_v9_axarq_e_um_zip_real_que_abre_e_e_igual_ao_esperado() {
    let bytes = fs::read(dados("exemplo-v9.axarq")).expect("o exemplo da versão 8 existe");
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v9 abre");
    let nomes: Vec<&str> = entradas.iter().map(|e| e.nome.as_str()).collect();
    let esperadas = esperado().para_entradas().unwrap();
    let nomes_esperados: Vec<&str> = esperadas.iter().map(|e| e.nome.as_str()).collect();
    assert_eq!(nomes, nomes_esperados);
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v9 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.miniatura.as_deref(), Some(MINIATURA));
}

#[test]
fn exemplo_v9_axarq_abre_como_documento_e_regrava() {
    let pasta = PastaTemp::nova("v9-zip");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v9.axarq"), &caminho).unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
    assert_eq!(a.projeto, projeto_completo_v8());
    assert!(a.avisos.is_empty(), "{:?}", a.avisos);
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

#[test]
fn exemplo_v9_tem_o_que_a_versao_traz() {
    let entradas = ler_pasta(&dados("v9"));
    let projeto = entradas.iter().find(|e| e.nome == "projeto.json").unwrap();
    let texto = String::from_utf8(projeto.bytes.clone()).unwrap();
    let json: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(json["meta"]["versao_formato"], VERSAO_FORMATO);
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

#[test]
fn versao_10_e_recusada_com_o_aviso_de_versao_mais_nova() {
    let mut entradas = ler_pasta(&dados("v9"));
    for e in &mut entradas {
        if e.nome == "manifesto.json" {
            let mut m: serde_json::Value = serde_json::from_slice(&e.bytes).unwrap();
            m["versao_formato"] = serde_json::json!(10);
            e.bytes = serde_json::to_vec_pretty(&m).unwrap();
        }
    }
    let erro = Pacote::de_entradas(entradas, &Limites::default()).unwrap_err();
    assert!(
        matches!(
            erro,
            ErroPacote::VersaoMaisNova {
                arquivo: 10,
                programa: 9
            }
        ),
        "{erro:?}"
    );
    assert!(
        erro.to_string().contains("versão 10") && erro.to_string().contains("mais nova"),
        "{erro}"
    );
}

#[test]
#[ignore = "só para gravar o exemplo do ZIP (nunca regrava um existente)"]
fn gravar_exemplo_zip() {
    if std::env::var("GRAVAR_EXEMPLO").as_deref() != Ok("1") {
        return;
    }
    let destino = dados("exemplo-v9.axarq");
    assert!(!destino.exists(), "exemplo-v9.axarq nunca é regravado");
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
    let raiz = dados("v9");
    assert!(
        !raiz.exists(),
        "as entradas da versão 9 nunca são regravadas"
    );
    for e in esperado().para_entradas().unwrap() {
        let caminho = raiz.join(&e.nome);
        fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        fs::write(caminho, &e.bytes).unwrap();
    }
}
