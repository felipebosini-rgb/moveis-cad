//! O exemplo da versão 12 do formato (a porta de canto `porta_de_canto` do móvel `0x78` com a
//! dobradiça de ligação, a ferragem de canto no vão do canto e o reforço de canto de 80 mm) abre, é
//! igual ao esperado, faz ida e volta sem perda; e um programa da versão 12 recusa o arquivo v13
//! (ele não conhece o que vier depois e perderia os dados ao regravar). Os exemplos anteriores ficam
//! em `formato_v11` e `formato_v10` e abrem pelas conversões até a atual.
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v12/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v12.axarq` (gravado pelo programa de hoje). O projeto é o
//! [`projeto_completo_v12`]. Ele foi regravado uma vez na correção da revisão do PR 69: a porta de
//! canto estava no trecho que para (A), o que dava `FrenteInvalida`; agora está no trecho que passa
//! (B). O formato não mudou, e a versão 12 ainda não saiu (o PR 69 não foi publicado).
//!
//! Para gravar (só ao criar o exemplo; recusa se já existe):
//! `GRAVAR_EXEMPLO=1 cargo test -p arquivo --test formato_v12 -- --ignored`.

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use arquivo::*;
use comum::*;
use modelo::VERSAO_FORMATO;

/// SHA-256 de `exemplo-v12.axarq`. Se mudar, alguém regravou o arquivo (proibido). Preenchido
/// depois de gravar o exemplo (a última gravação foi na correção da revisão do PR 69).
const SHA256_DO_EXEMPLO_V12: &str =
    "2f9f58105dcf2ac9650a397573df19ab41c4c0f349c81c683436d4cf27f55b92";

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
        projeto: projeto_completo_v12(),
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
fn exemplo_v12_abre_e_e_igual_ao_esperado() {
    let entradas = ler_pasta(&dados("v12"));
    let lido =
        Pacote::de_entradas(entradas.clone(), &Limites::default()).expect("o exemplo v12 abre");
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
fn exemplo_v12_abre_como_documento() {
    let pasta = PastaTemp::nova("v12");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v12")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, projeto_completo_v12());
    assert!(a.avisos.is_empty(), "{:?}", a.avisos);
    assert_eq!(a.documento.id_projeto(), manifesto_fixo().id_projeto);
    assert_eq!(a.documento.miniatura(), Some(MINIATURA));
    assert_eq!(a.documento.recursos(), &esperado().recursos);
    // E grava de volta com a régua, os recursos e a miniatura.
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
fn exemplo_v12_axarq_nao_foi_regravado() {
    let bytes = fs::read(dados("exemplo-v12.axarq")).expect("o exemplo da versão 12 existe");
    assert_eq!(hash_sha256(&bytes), SHA256_DO_EXEMPLO_V12);
}

#[test]
fn exemplo_v12_axarq_e_um_zip_real_que_abre_e_e_igual_ao_esperado() {
    let bytes = fs::read(dados("exemplo-v12.axarq")).expect("o exemplo da versão 12 existe");
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v12 abre");
    let nomes: Vec<&str> = entradas.iter().map(|e| e.nome.as_str()).collect();
    let esperadas = esperado().para_entradas().unwrap();
    let nomes_esperados: Vec<&str> = esperadas.iter().map(|e| e.nome.as_str()).collect();
    assert_eq!(nomes, nomes_esperados);
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v12 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.miniatura.as_deref(), Some(MINIATURA));
}

#[test]
fn exemplo_v12_axarq_abre_como_documento_e_regrava() {
    let pasta = PastaTemp::nova("v12-zip");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v12.axarq"), &caminho).unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
    assert_eq!(a.projeto, projeto_completo_v12());
    assert!(a.avisos.is_empty(), "{:?}", a.avisos);
    // Regravado pelo programa de hoje, ainda é o mesmo projeto, com a mesma régua.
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
fn exemplo_v12_tem_o_reforco_de_canto_fora_de_fabrica() {
    let entradas = ler_pasta(&dados("v12"));
    let projeto = entradas.iter().find(|e| e.nome == "projeto.json").unwrap();
    let texto = String::from_utf8(projeto.bytes.clone()).unwrap();
    let json: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(json["meta"]["versao_formato"], VERSAO_FORMATO);
    // A porta de canto (com a dobradiça de ligação) e a ferragem de canto estão no trecho B (o
    // que passa pelos dois cantos do U, trecho 1), no vão que vai de um canto ao outro.
    let receita = &json["moveis"]["00000000-0000-0000-0000-000000000078"]["receita"];
    let frente = &receita["trechos"][1]["frentes"][0];
    assert_eq!(frente["tipo"]["tipo"], "porta_de_canto");
    assert_eq!(frente["ligacao"], "00000000-0000-0000-0000-00000000001f");
    let itens = &receita["trechos"][1]["interior"]["conteudo"]["valor"];
    assert_eq!(itens[0]["tipo"], "ferragem_de_canto");
    assert_eq!(itens[0]["item"], "00000000-0000-0000-0000-00000000001e");
    // A régua do padrão do móvel 0x78 (30 mm) é gravada; o valor de fábrica (50 mm) não.
    let padrao = &json["moveis"]["00000000-0000-0000-0000-000000000078"]["receita"]["padrao"];
    assert_eq!(padrao["regua_de_canto"], 30.0);
    // O reforço de canto do mesmo padrão (80 mm) é gravado; só o de 100 mm, o de fábrica, não.
    assert_eq!(padrao["reforco_de_canto"], 80.0);
    // Os cantos entre trechos do U seguem como na versão 9.
    let cantos = json["moveis"]["00000000-0000-0000-0000-000000000078"]["receita"]["cantos"]
        .as_array()
        .unwrap();
    assert_eq!(cantos.len(), 2);
    let lido = Pacote::de_entradas(entradas, &Limites::default()).unwrap();
    assert!(
        lido.projeto
            .moveis()
            .iter()
            .any(|(_, m)| m.receita.as_ref().is_some_and(|r| r.trechos.len() == 3))
    );
}

#[test]
fn versao_13_e_recusada_com_o_aviso_de_versao_mais_nova() {
    let mut entradas = ler_pasta(&dados("v12"));
    for e in &mut entradas {
        if e.nome == "manifesto.json" {
            let mut m: serde_json::Value = serde_json::from_slice(&e.bytes).unwrap();
            m["versao_formato"] = serde_json::json!(13);
            e.bytes = serde_json::to_vec_pretty(&m).unwrap();
        }
    }
    let erro = Pacote::de_entradas(entradas, &Limites::default()).unwrap_err();
    assert!(
        matches!(
            erro,
            ErroPacote::VersaoMaisNova {
                arquivo: 13,
                programa: 12
            }
        ),
        "{erro:?}"
    );
    assert!(
        erro.to_string().contains("versão 13") && erro.to_string().contains("mais nova"),
        "{erro}"
    );
}

#[test]
#[ignore = "só para gravar o exemplo do ZIP (nunca regrava um existente)"]
fn gravar_exemplo_zip() {
    if std::env::var("GRAVAR_EXEMPLO").as_deref() != Ok("1") {
        return;
    }
    let destino = dados("exemplo-v12.axarq");
    assert!(!destino.exists(), "exemplo-v12.axarq nunca é regravado");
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
    let raiz = dados("v12");
    assert!(
        !raiz.exists(),
        "as entradas da versão 12 nunca são regravadas"
    );
    for e in esperado().para_entradas().unwrap() {
        let caminho = raiz.join(&e.nome);
        fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        fs::write(caminho, &e.bytes).unwrap();
    }
}
