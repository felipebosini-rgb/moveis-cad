//! O exemplo da versão 3 do formato continua abrindo (convertido para a versão atual, pela
//! cadeia 3 → 4 → 5 → 6) e é igual ao esperado.
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v3/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v3.axarq` (gravado pela etapa 1 do CAD 2D, com o `documento` no desenho, e **nunca mais regravado**: é a prova
//! de que o que o programa gravou na versão 3 continua abrindo). Os recursos de exemplo têm o
//! conteúdo `test` e `test2`, cujo SHA-256 é o `hash` gravado na tabela `recursos`.
//!
//! Nada daqui é regravado: as entradas soltas e o `.axarq` da versão 3 são fixos desde a versão 4
//! (o programa de hoje grava a versão 6: ver `formato_v6.rs`, com `exemplo-v6.axarq`). Os testes
//! de gravar recusam se o destino já existe.

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use arquivo::*;
use comum::*;
use modelo::VERSAO_FORMATO;

/// SHA-256 de `exemplo-v3.axarq`. Se mudar, alguém regravou o arquivo (proibido). A versão 3 é a
/// deste PR (CAD 2D etapa 1); o exemplo ficou fixo quando o PR passou a ser revisado.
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
fn exemplo_v3_abre_como_v5_e_e_igual_ao_esperado() {
    let entradas = ler_pasta(&dados("v3"));
    let lido =
        Pacote::de_entradas(entradas.clone(), &Limites::default()).expect("o exemplo v3 abre");
    assert_eq!(lido, esperado());
    // Aberto, é um arquivo da versão atual (as conversões 3 → 4, 4 → 5 e 5 → 6 do pacote).
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.projeto.meta().versao_formato, VERSAO_FORMATO);
    assert!(lido.projeto.vistas().is_empty());
    assert!(lido.projeto.pranchas().is_empty());

    // Gravar hoje dá o `projeto.json` do exemplo v3 mudado só no que a conversão muda: a versão
    // do `meta`, as duas tabelas novas, vazias, as receitas com `trechos` e a folga de encaixe do
    // padrão (valor padrão ao ler, da versão 5: o projeto de hoje a grava e o JSON da época não a
    // tem). Os desenhos e os recursos saem iguais, byte a
    // byte (no JSON, fora a troca de fim de linha que o git pode fazer ao baixar no Windows).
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
    let mut gravado = esperado().para_entradas().unwrap();
    gravado.sort_by(|a, b| a.nome.cmp(&b.nome));
    let antigas = sem_cr(entradas);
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
                let mut p: serde_json::Value = serde_json::from_slice(&velho.bytes).unwrap();
                let mut hoje: serde_json::Value = serde_json::from_slice(&novo.bytes).unwrap();
                assert!(
                    sem_folga_de_encaixe(&mut hoje) > 0,
                    "o projeto de hoje a grava"
                );
                p["meta"]["versao_formato"] = serde_json::json!(4);
                p["vistas"] = serde_json::json!({});
                p["pranchas"] = serde_json::json!({});
                assert_eq!(hoje, json_v4_para_v6(p));
            }
            _ => assert_eq!(novo.bytes, velho.bytes, "{}", novo.nome),
        }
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
    assert!(
        matches!(
            a.avisos.as_slice(),
            [Aviso::ArquivoDeVersaoAnterior { arquivo: 3, .. }]
        ),
        "{:?}",
        a.avisos
    );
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

#[test]
#[ignore = "só para gravar o exemplo do ZIP ao criar uma versão nova do formato (nunca regrava um existente)"]
fn gravar_exemplo_zip() {
    if std::env::var("GRAVAR_EXEMPLO").as_deref() != Ok("1") {
        return;
    }
    let destino = dados("exemplo-v3.axarq");
    assert!(
        !destino.exists(),
        "exemplo-v3.axarq nunca é regravado; para uma versão nova, grave exemplo-v6.axarq"
    );
    let mut arquivo = fs::File::create(destino).unwrap();
    ConteinerZip
        .escrever(&esperado().para_entradas().unwrap(), &mut arquivo)
        .unwrap();
}

#[test]
#[ignore = "recusa: as entradas da versão 3 nunca são regravadas"]
fn gravar_exemplo() {
    if std::env::var("GRAVAR_EXEMPLO").as_deref() != Ok("1") {
        return;
    }
    let raiz = dados("v3");
    assert!(
        !raiz.exists(),
        "as entradas da versão 3 nunca são regravadas; para a versão 6, grave v6/"
    );
    for e in esperado().para_entradas().unwrap() {
        let caminho = raiz.join(&e.nome);
        fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        fs::write(caminho, &e.bytes).unwrap();
    }
}
