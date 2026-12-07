//! O exemplo da versão 3 do formato continua abrindo, agora **pela conversão 3 → 4** (a
//! "conversão do sem fundo": só sobe a versão), sem perder nenhum dado.
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v3/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v3.axarq` (gravado pela etapa 1 do CAD 2D, com o `documento` no
//! desenho, e **nunca mais regravado**: é a prova de que o que o programa gravou na versão 3
//! continua abrindo). Os recursos de exemplo têm o conteúdo `test` e `test2`, cujo SHA-256 é o
//! `hash` gravado na tabela `recursos`.
//!
//! Nada aqui grava os arquivos da versão 3: eles são históricos (o teste do SHA-256 acusa
//! qualquer mudança no `.axarq`). O exemplo da versão atual é o de `formato_v4.rs`.

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use arquivo::*;
use comum::*;
use modelo::VERSAO_FORMATO;

/// SHA-256 de `exemplo-v3.axarq`. Se mudar, alguém regravou o arquivo (proibido).
const SHA256_DO_EXEMPLO_V3: &str =
    "74e5689b573ec89fea397d99212a582042ac9fece2caddd980f0a8f2f15cab91";

/// PNG de 1×1 pixel.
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
        projeto: projeto_completo(),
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

fn entrada<'a>(entradas: &'a [Entrada], nome: &str) -> &'a Entrada {
    entradas.iter().find(|e| e.nome == nome).unwrap()
}

#[test]
fn exemplo_v3_abre_pela_conversao_e_e_igual_ao_esperado() {
    let entradas = ler_pasta(&dados("v3"));
    // O arquivo é mesmo da versão 3: o manifesto e o projeto gravam 3.
    let manifesto: serde_json::Value =
        serde_json::from_slice(&entrada(&entradas, "manifesto.json").bytes).unwrap();
    assert_eq!(manifesto["versao_formato"], 3);
    let projeto: serde_json::Value =
        serde_json::from_slice(&entrada(&entradas, "projeto.json").bytes).unwrap();
    assert_eq!(projeto["meta"]["versao_formato"], 3);

    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v3 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.projeto.meta().versao_formato, VERSAO_FORMATO);
}

/// A conversão 3 → 4 não perde nada: o projeto convertido é idêntico ao JSON gravado na época,
/// fora o número da versão em `meta`.
#[test]
fn exemplo_v3_converte_sem_perder_dado() {
    let lido = Pacote::de_entradas(ler_pasta(&dados("v3")), &Limites::default())
        .expect("o exemplo v3 abre");
    let mut novo = serde_json::to_value(&lido.projeto).unwrap();
    // A folga de encaixe (F9) foi acrescentada ao padrão sem mudar a versão: o projeto de hoje a
    // traz (com os 5 mm iniciais) e o JSON da época não.
    assert!(sem_folga_de_encaixe(&mut novo) > 0);
    let antigo = projeto_completo_v3_json();
    let tabelas = antigo.as_object().unwrap();
    assert!(tabelas.len() > 10);
    for (tabela, conteudo_antigo) in tabelas {
        if tabela == "meta" {
            let mut meta = conteudo_antigo.clone();
            meta["versao_formato"] = serde_json::json!(VERSAO_FORMATO);
            assert_eq!(novo["meta"], meta);
        } else {
            assert_eq!(&novo[tabela], conteudo_antigo, "tabela {tabela}");
        }
    }
    assert_eq!(lido.miniatura.as_deref(), Some(MINIATURA));
    assert_eq!(lido.recursos.len(), 2);
}

/// Tira o campo `folga_de_encaixe` do padrão, em qualquer profundidade; devolve quantos tirou.
fn sem_folga_de_encaixe(valor: &mut serde_json::Value) -> usize {
    match valor {
        serde_json::Value::Object(mapa) => {
            usize::from(mapa.remove("folga_de_encaixe").is_some())
                + mapa.values_mut().map(sem_folga_de_encaixe).sum::<usize>()
        }
        serde_json::Value::Array(itens) => itens.iter_mut().map(sem_folga_de_encaixe).sum(),
        _ => 0,
    }
}

#[test]
fn exemplo_v3_abre_como_documento() {
    let pasta = PastaTemp::nova("v3");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v3")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, projeto_completo());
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
    assert_eq!(relido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(relido.projeto, esperado().projeto);
    assert_eq!(relido.miniatura, esperado().miniatura);
    assert_eq!(relido.recursos, esperado().recursos);
}

#[test]
fn exemplo_v3_axarq_nao_foi_regravado() {
    let bytes = fs::read(dados("exemplo-v3.axarq")).expect("o exemplo da versão 3 existe");
    assert_eq!(hash_sha256(&bytes), SHA256_DO_EXEMPLO_V3);
}

#[test]
fn exemplo_v3_axarq_e_um_zip_real_que_abre_e_e_igual_ao_esperado() {
    let bytes = fs::read(dados("exemplo-v3.axarq")).expect("o exemplo da versão 3 existe");
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v3 abre");
    let nomes: Vec<&str> = entradas.iter().map(|e| e.nome.as_str()).collect();
    let esperadas = esperado().para_entradas().unwrap();
    let nomes_esperados: Vec<&str> = esperadas.iter().map(|e| e.nome.as_str()).collect();
    assert_eq!(nomes, nomes_esperados);
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v3 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.miniatura.as_deref(), Some(MINIATURA));
}

#[test]
fn exemplo_v3_axarq_abre_como_documento_e_regrava() {
    let pasta = PastaTemp::nova("v3-zip");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v3.axarq"), &caminho).unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
    assert_eq!(a.projeto, projeto_completo());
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
    assert_eq!(relido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(relido.projeto, esperado().projeto);
    assert_eq!(relido.recursos, esperado().recursos);
    assert_eq!(relido.miniatura, esperado().miniatura);
}
