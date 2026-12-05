//! O exemplo da versão 2 do formato continua abrindo e é igual ao esperado.
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v2/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v2.axarq` (gravado pela etapa 1 do Modo Arquitetura e **nunca mais regravado**: é a prova
//! de que o que o programa gravou na versão 2 continua abrindo). Os recursos de exemplo têm o
//! conteúdo `test` e `test2`, cujo SHA-256 é o `hash` gravado na tabela `recursos`.
//!
//! As entradas soltas podem ser regravadas só ao criar uma versão nova do formato, nunca para
//! "consertar" este teste: `GRAVAR_EXEMPLO=1 cargo test -p arquivo --test formato_v2 --
//! --ignored`. O `.axarq` nunca é sobrescrito: se já existe, o teste de gravar recusa (para
//! uma versão nova, grave `exemplo-v3.axarq`).
//!
//! Exceção já feita: campos **acrescentados** à versão 2 com valor padrão ao ler (hoje os
//! limites de espessura de chapa em `padrao.limites`) não estão nos arquivos de exemplo, que
//! seguem como foram gravados; o teste de "gravar hoje" tira esses campos antes de comparar, e o
//! teste de abrir prova que o arquivo antigo, sem eles, abre igual ao esperado.

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use arquivo::*;
use comum::*;

/// Campos acrescentados à versão 2 depois dos arquivos de exemplo, sempre com valor padrão ao
/// ler (por isso o exemplo antigo continua abrindo, igual ao esperado). Hoje: os limites de
/// espessura de chapa na importação, em `padrao.limites`. O que se grava hoje os traz; o arquivo
/// antigo não. Não é mudança de formato (a versão continua 2).
const CAMPOS_ACRESCENTADOS_DEPOIS: [&str; 2] = ["espessura_minima_chapa", "espessura_maxima_chapa"];

/// Tira de um JSON os [`CAMPOS_ACRESCENTADOS_DEPOIS`], em qualquer profundidade, e devolve
/// quantos tirou (para conferir que estavam lá).
fn sem_campos_acrescentados(valor: &mut serde_json::Value) -> usize {
    match valor {
        serde_json::Value::Object(mapa) => {
            let mut tirados = 0;
            for campo in CAMPOS_ACRESCENTADOS_DEPOIS {
                tirados += usize::from(mapa.remove(campo).is_some());
            }
            tirados
                + mapa
                    .values_mut()
                    .map(sem_campos_acrescentados)
                    .sum::<usize>()
        }
        serde_json::Value::Array(itens) => itens.iter_mut().map(sem_campos_acrescentados).sum(),
        _ => 0,
    }
}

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

#[test]
fn exemplo_v2_abre_e_e_igual_ao_esperado() {
    let entradas = ler_pasta(&dados("v2"));
    let lido =
        Pacote::de_entradas(entradas.clone(), &Limites::default()).expect("o exemplo v2 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, 2);

    // Gravar hoje dá o mesmo conteúdo do exemplo (no JSON, fora a troca de fim de linha que
    // o git pode fazer ao baixar no Windows e fora os campos acrescentados depois, que o
    // arquivo antigo não tem: conferimos que o que se grava hoje os traz, tiramos e comparamos).
    let mut gravado = esperado().para_entradas().unwrap();
    gravado.sort_by(|a, b| a.nome.cmp(&b.nome));
    let mut tirados = 0;
    let sem_acrescimos = |v: Vec<Entrada>, tirados: &mut usize| -> Vec<Entrada> {
        v.into_iter()
            .map(|mut e| {
                if e.nome.ends_with(".json") {
                    let mut valor: serde_json::Value = serde_json::from_slice(&e.bytes).unwrap();
                    *tirados += sem_campos_acrescentados(&mut valor);
                    e.bytes = serde_json::to_vec(&valor).unwrap();
                }
                e
            })
            .collect()
    };
    let gravado = sem_acrescimos(gravado, &mut tirados);
    assert!(tirados > 0, "o que se grava hoje traz os campos novos");
    let mut do_arquivo_tirados = 0;
    let do_arquivo = sem_acrescimos(entradas, &mut do_arquivo_tirados);
    assert_eq!(
        do_arquivo_tirados, 0,
        "o arquivo antigo não tem os campos novos"
    );
    assert_eq!(gravado, do_arquivo);
}

#[test]
fn exemplo_v2_abre_como_documento() {
    let pasta = PastaTemp::nova("v2");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v2")))).unwrap();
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
fn exemplo_v2_axarq_e_um_zip_real_que_abre_e_e_igual_ao_esperado() {
    let bytes = fs::read(dados("exemplo-v2.axarq")).expect("o exemplo da versão 2 existe");
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v2 abre");
    let nomes: Vec<&str> = entradas.iter().map(|e| e.nome.as_str()).collect();
    let esperadas = esperado().para_entradas().unwrap();
    let nomes_esperados: Vec<&str> = esperadas.iter().map(|e| e.nome.as_str()).collect();
    assert_eq!(nomes, nomes_esperados);
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v2 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, 2);
    assert_eq!(lido.miniatura.as_deref(), Some(MINIATURA));
}

#[test]
fn exemplo_v2_axarq_abre_como_documento_e_regrava() {
    let pasta = PastaTemp::nova("v2-zip");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v2.axarq"), &caminho).unwrap();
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
    assert_eq!(relido.projeto, esperado().projeto);
    assert_eq!(relido.recursos, esperado().recursos);
    assert_eq!(relido.miniatura, esperado().miniatura);
}

#[test]
#[ignore = "só para gravar o exemplo do ZIP ao criar uma versão nova do formato (nunca regrava um que já existe)"]
fn gravar_exemplo_zip() {
    if std::env::var("GRAVAR_EXEMPLO").as_deref() != Ok("1") {
        return;
    }
    let destino = dados("exemplo-v2.axarq");
    assert!(
        !destino.exists(),
        "exemplo-v2.axarq nunca é regravado; para uma versão nova, grave exemplo-v3.axarq"
    );
    let mut arquivo = fs::File::create(destino).unwrap();
    ConteinerZip
        .escrever(&esperado().para_entradas().unwrap(), &mut arquivo)
        .unwrap();
}

#[test]
#[ignore = "só para regravar o exemplo ao criar uma versão nova do formato"]
fn gravar_exemplo() {
    if std::env::var("GRAVAR_EXEMPLO").as_deref() != Ok("1") {
        return;
    }
    let raiz = dados("v2");
    let _ = fs::remove_dir_all(&raiz);
    for e in esperado().para_entradas().unwrap() {
        let caminho = raiz.join(&e.nome);
        fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        fs::write(caminho, &e.bytes).unwrap();
    }
}
