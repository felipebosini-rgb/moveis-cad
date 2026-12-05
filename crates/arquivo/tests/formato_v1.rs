//! O exemplo da versão 1 do formato continua abrindo, agora **pela conversão 1 → 2**.
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v1/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v1.axarq` (gravado pela etapa 2 e **nunca mais regravado**: é a prova
//! de que o que o programa gravou na versão 1 continua abrindo). Os recursos de exemplo têm o
//! conteúdo `test` e `test2`, cujo SHA-256 é o `hash` gravado na tabela `recursos`.
//!
//! Nada aqui grava os arquivos da versão 1: eles são históricos. O exemplo da versão atual é
//! o de `formato_v2.rs`.

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use arquivo::*;
use comum::*;
use modelo::{Fase, Projeto};

/// PNG de 1×1 pixel.
const MINIATURA: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// O projeto completo de hoje como ele sai da conversão 1 → 2 do exemplo: sem nenhum objeto
/// de construção, com as paredes e aberturas na fase existente e os ambientes sem nível.
/// (O exemplo da versão 1 tem os mesmos objetos antigos do `projeto_completo()` de hoje.)
fn projeto_convertido() -> Projeto {
    let mut v = serde_json::to_value(projeto_completo()).unwrap();
    for tabela in ["niveis", "comodos", "pisos", "forros"] {
        v[tabela] = serde_json::json!({});
    }
    for tabela in ["paredes", "aberturas"] {
        for o in v[tabela].as_object_mut().unwrap().values_mut() {
            o["fase"] = serde_json::json!("existente");
        }
    }
    for o in v["ambientes"].as_object_mut().unwrap().values_mut() {
        o["nivel"] = serde_json::Value::Null;
    }
    serde_json::from_value(v).unwrap()
}

/// O pacote que o exemplo da versão 1 vira ao abrir (já na versão atual).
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
        projeto: projeto_convertido(),
        miniatura: Some(MINIATURA.to_vec()),
        recursos,
        recursos_corrompidos: Vec::new(),
    }
}

/// O que o exemplo tem de novo depois de convertido, conferido objeto a objeto (sem usar o
/// `projeto_convertido`, que vem do exemplo de hoje).
fn conferir_convertido(p: &Projeto) {
    assert!(p.niveis().is_empty());
    assert!(p.comodos().is_empty());
    assert!(p.pisos().is_empty());
    assert!(p.forros().is_empty());
    assert_eq!(p.paredes().len(), 3);
    assert_eq!(p.aberturas().len(), 3);
    assert_eq!(p.ambientes().len(), 1);
    assert!(p.paredes().iter().all(|(_, x)| x.fase == Fase::Existente));
    assert!(p.aberturas().iter().all(|(_, x)| x.fase == Fase::Existente));
    assert!(p.ambientes().iter().all(|(_, x)| x.nivel.is_none()));
    p.validar().unwrap();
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
fn exemplo_v1_abre_pela_conversao_e_e_igual_ao_esperado() {
    let entradas = ler_pasta(&dados("v1"));
    // O arquivo é mesmo da versão 1: o manifesto grava 1 e o projeto não tem as tabelas
    // novas (a conversão é que as acrescenta).
    let manifesto: serde_json::Value = serde_json::from_slice(
        &entradas
            .iter()
            .find(|e| e.nome == "manifesto.json")
            .unwrap()
            .bytes,
    )
    .unwrap();
    assert_eq!(manifesto["versao_formato"], 1);
    let projeto: serde_json::Value = serde_json::from_slice(
        &entradas
            .iter()
            .find(|e| e.nome == "projeto.json")
            .unwrap()
            .bytes,
    )
    .unwrap();
    assert!(projeto.get("niveis").is_none());
    assert!(
        projeto["paredes"]
            .as_object()
            .unwrap()
            .values()
            .all(|p| p.get("fase").is_none())
    );

    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v1 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, 2);
    conferir_convertido(&lido.projeto);

    // Gravar de novo produz a versão 2, que abre sem conversão e dá o mesmo projeto.
    let regravado = lido.para_entradas().unwrap();
    let manifesto: serde_json::Value = serde_json::from_slice(
        &regravado
            .iter()
            .find(|e| e.nome == "manifesto.json")
            .unwrap()
            .bytes,
    )
    .unwrap();
    assert_eq!(manifesto["versao_formato"], 2);
    let relido = Pacote::de_entradas_com_conversoes(regravado, &Limites::default(), 2, &[])
        .expect("a versão 2 não precisa de conversão");
    assert_eq!(relido, lido);
}

#[test]
fn exemplo_v1_abre_como_documento() {
    let pasta = PastaTemp::nova("v1");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v1")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, projeto_convertido());
    conferir_convertido(&a.projeto);
    assert_eq!(a.documento.id_projeto(), manifesto_fixo().id_projeto);
    assert_eq!(
        a.documento.id_gravacao(),
        Some(manifesto_fixo().id_gravacao)
    );
    assert_eq!(a.documento.miniatura(), Some(MINIATURA));
    assert_eq!(a.documento.recursos(), &esperado().recursos);
    // E grava de volta (agora na versão 2) com os mesmos recursos e miniatura.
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
    assert_eq!(relido.manifesto.versao_formato, 2);
    assert_eq!(relido.projeto, esperado().projeto);
    assert_eq!(relido.miniatura, esperado().miniatura);
    assert_eq!(relido.recursos, esperado().recursos);
}

#[test]
fn exemplo_v1_axarq_e_um_zip_real_que_abre_pela_conversao() {
    let bytes = fs::read(dados("exemplo-v1.axarq")).expect("o exemplo da versão 1 existe");
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v1 abre");
    let nomes: Vec<&str> = entradas.iter().map(|e| e.nome.as_str()).collect();
    let esperadas = esperado().para_entradas().unwrap();
    let nomes_esperados: Vec<&str> = esperadas.iter().map(|e| e.nome.as_str()).collect();
    assert_eq!(nomes, nomes_esperados);
    let manifesto: serde_json::Value = serde_json::from_slice(
        &entradas
            .iter()
            .find(|e| e.nome == "manifesto.json")
            .unwrap()
            .bytes,
    )
    .unwrap();
    assert_eq!(manifesto["versao_formato"], 1, "o arquivo é da versão 1");
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v1 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, 2, "já convertido");
    conferir_convertido(&lido.projeto);
    assert_eq!(lido.miniatura.as_deref(), Some(MINIATURA));
}

#[test]
fn exemplo_v1_axarq_abre_como_documento_e_regrava_na_versao_2() {
    let pasta = PastaTemp::nova("v1-zip");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v1.axarq"), &caminho).unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
    assert_eq!(a.projeto, projeto_convertido());
    conferir_convertido(&a.projeto);
    assert!(a.avisos.is_empty());
    assert_eq!(a.documento.id_projeto(), manifesto_fixo().id_projeto);
    assert_eq!(a.documento.recursos(), &esperado().recursos);
    // Regravado pelo programa de hoje, é o mesmo projeto, com os mesmos recursos, na
    // versão 2.
    let mut doc = a.documento;
    doc.salvar(&a.projeto).unwrap();
    doc.fechar().unwrap();
    let bytes = fs::read(&caminho).unwrap();
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .unwrap();
    let manifesto: serde_json::Value = serde_json::from_slice(
        &entradas
            .iter()
            .find(|e| e.nome == "manifesto.json")
            .unwrap()
            .bytes,
    )
    .unwrap();
    assert_eq!(manifesto["versao_formato"], 2);
    let relido = Pacote::de_entradas(entradas, &Limites::default()).unwrap();
    assert_eq!(relido.projeto, esperado().projeto);
    assert_eq!(relido.recursos, esperado().recursos);
    assert_eq!(relido.miniatura, esperado().miniatura);
}
