//! O exemplo da versão 4 do formato (a "conversão do sem fundo": `Fundo::SemFundo`) continua
//! abrindo e é igual ao esperado.
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v4/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v4.axarq` (gravado pela decisão F4, com um balcão de pia sem fundo, e
//! **nunca mais regravado**: é a prova de que o que o programa gravou na versão 4 continua
//! abrindo). Os recursos de exemplo têm o conteúdo `test` e `test2`, cujo SHA-256 é o `hash`
//! gravado na tabela `recursos`.
//!
//! As entradas soltas podem ser regravadas só ao criar uma versão nova do formato, nunca para
//! "consertar" este teste: `GRAVAR_EXEMPLO=1 cargo test -p arquivo --test formato_v4 --
//! --ignored`. O `.axarq` nunca é sobrescrito: se já existe, o teste de gravar recusa (para
//! uma versão nova, grave `exemplo-v5.axarq`).

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use arquivo::*;
use comum::*;

/// SHA-256 de `exemplo-v4.axarq`. Se mudar, alguém regravou o arquivo (proibido).
const SHA256_DO_EXEMPLO_V4: &str =
    "352ce47031f10e25d4969875e48760592a2a295e7d99a0218770d0689d1b7a2d";

/// PNG de 1×1 pixel.
const MINIATURA: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// O projeto do exemplo v4: o projeto completo dos outros exemplos (que nada tem de sem fundo,
/// para os arquivos antigos convertidos continuarem iguais a ele) mais um balcão de pia sem
/// fundo, cópia da torre com `padrao.fundo = {"tipo": "sem_fundo"}`, e o contador de números
/// de móvel adiantado.
fn projeto_v4() -> modelo::Projeto {
    let texto = fs::read_to_string(dados("projeto-completo.json")).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&texto).unwrap();
    let moveis = v["moveis"].as_object_mut().unwrap();
    let torre = moveis
        .values()
        .find(|m| m["receita"]["padrao"]["fundo"]["tipo"] == "rasgo")
        .expect("a torre do exemplo tem fundo em rasgo")
        .clone();
    let mut pia = torre;
    pia["nome"] = "Balcão da pia".into();
    pia["numero"] = 4.into();
    pia["receita"]["padrao"]["fundo"] = serde_json::json!({"tipo": "sem_fundo"});
    moveis.insert("00000000-0000-0000-0000-000000000125".into(), pia);
    v["meta"]["proximo_numero_movel"] = 5.into();
    serde_json::from_value(v).expect("o projeto do exemplo v4 abre")
}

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
        projeto: projeto_v4(),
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
fn exemplo_v4_abre_e_e_igual_ao_esperado() {
    let entradas = ler_pasta(&dados("v4"));
    let lido =
        Pacote::de_entradas(entradas.clone(), &Limites::default()).expect("o exemplo v4 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, 4);

    // Gravar hoje dá os mesmos bytes do exemplo (no JSON, fora a troca de fim de linha que
    // o git pode fazer ao baixar no Windows).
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
fn exemplo_v4_abre_como_documento() {
    let pasta = PastaTemp::nova("v4");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v4")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, projeto_v4());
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
fn exemplo_v4_tem_balcao_de_pia_sem_fundo() {
    let entradas = ler_pasta(&dados("v4"));
    let projeto = std::str::from_utf8(
        &entradas
            .iter()
            .find(|e| e.nome == "projeto.json")
            .unwrap()
            .bytes,
    )
    .unwrap()
    .to_owned();
    assert!(projeto.contains("\"tipo\": \"sem_fundo\""));
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v4 abre");
    let sem_fundo: Vec<_> = lido
        .projeto
        .moveis()
        .iter()
        .filter(|(_, m)| {
            m.receita
                .as_ref()
                .is_some_and(|r| r.padrao.fundo == modelo::Fundo::SemFundo)
        })
        .collect();
    assert_eq!(sem_fundo.len(), 1);
    assert_eq!(sem_fundo[0].1.nome, "Balcão da pia");
}

/// Um arquivo gravado por uma versão mais nova que a deste programa (aqui a 5) é recusado com o
/// aviso de versão mais nova, antes de tentar ler o resto.
#[test]
fn versao_5_e_recusada_com_o_aviso_de_versao_mais_nova() {
    let mut entradas = ler_pasta(&dados("v4"));
    for e in &mut entradas {
        if e.nome == "manifesto.json" {
            let mut m: serde_json::Value = serde_json::from_slice(&e.bytes).unwrap();
            m["versao_formato"] = serde_json::json!(5);
            e.bytes = serde_json::to_vec_pretty(&m).unwrap();
        }
    }
    let erro = Pacote::de_entradas(entradas, &Limites::default()).unwrap_err();
    assert!(
        matches!(
            erro,
            ErroPacote::VersaoMaisNova {
                arquivo: 5,
                programa: 4
            }
        ),
        "{erro:?}"
    );
    assert!(
        erro.to_string().contains("versão 5") && erro.to_string().contains("mais nova"),
        "{erro}"
    );
}

#[test]
fn exemplo_v4_axarq_nao_foi_regravado() {
    let bytes = fs::read(dados("exemplo-v4.axarq")).expect("o exemplo da versão 4 existe");
    assert_eq!(hash_sha256(&bytes), SHA256_DO_EXEMPLO_V4);
}

#[test]
fn exemplo_v4_axarq_e_um_zip_real_que_abre_e_e_igual_ao_esperado() {
    let bytes = fs::read(dados("exemplo-v4.axarq")).expect("o exemplo da versão 4 existe");
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v4 abre");
    let nomes: Vec<&str> = entradas.iter().map(|e| e.nome.as_str()).collect();
    let esperadas = esperado().para_entradas().unwrap();
    let nomes_esperados: Vec<&str> = esperadas.iter().map(|e| e.nome.as_str()).collect();
    assert_eq!(nomes, nomes_esperados);
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v4 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, 4);
    assert_eq!(lido.miniatura.as_deref(), Some(MINIATURA));
}

#[test]
fn exemplo_v4_axarq_abre_como_documento_e_regrava() {
    let pasta = PastaTemp::nova("v4-zip");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v4.axarq"), &caminho).unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
    assert_eq!(a.projeto, projeto_v4());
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
#[ignore = "só para gravar o exemplo do ZIP ao criar uma versão nova do formato (nunca regrava um existente)"]
fn gravar_exemplo_zip() {
    if std::env::var("GRAVAR_EXEMPLO").as_deref() != Ok("1") {
        return;
    }
    let destino = dados("exemplo-v4.axarq");
    assert!(
        !destino.exists(),
        "exemplo-v4.axarq nunca é regravado; para uma versão nova, grave exemplo-v5.axarq"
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
    let raiz = dados("v4");
    let _ = fs::remove_dir_all(&raiz);
    for e in esperado().para_entradas().unwrap() {
        let caminho = raiz.join(&e.nome);
        fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        fs::write(caminho, &e.bytes).unwrap();
    }
}
