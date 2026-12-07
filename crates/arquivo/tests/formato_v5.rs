//! O exemplo da versão 5 do formato (a "conversão do sem fundo, do pistão e da folga de encaixe":
//! `Fundo::SemFundo`, o `pistao` da frente basculante e a `folga_de_encaixe` do padrão) abre, é
//! igual ao esperado, faz ida e volta sem perda e carrega também o que a versão 4 trouxe (vistas
//! nomeadas, pranchas e o desenho livre de uma vista, CAD 2D etapa 6A).
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v5/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v5.axarq` (gravados pelo programa de hoje e **nunca mais regravados**: é
//! a prova de que o que o programa gravou na versão 5 continua abrindo). Os recursos de exemplo
//! têm o conteúdo `test` e `test2`, cujo SHA-256 é o `hash` gravado na tabela `recursos`. O
//! projeto é o [`projeto_completo_v5`].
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
    "7a4c533e97b37a784014c15bc09d3375af8b04defa7a20f0462da69b5607b255";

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
fn exemplo_v5_tem_balcao_de_pia_sem_fundo() {
    let entradas = ler_pasta(&dados("v5"));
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
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v5 abre");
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

/// O exemplo v5 tem o que a versão 4 trouxe (vistas, pranchas, os desenhos de dono vista e
/// prancha) e o que a 5 acrescenta (o sem fundo, o pistão e a folga de encaixe fora do padrão).
#[test]
fn exemplo_v5_tem_o_que_as_versoes_4_e_5_trazem() {
    let entradas = ler_pasta(&dados("v5"));
    let lido = Pacote::de_entradas(entradas.clone(), &Limites::default()).unwrap();
    assert_eq!(lido.manifesto.versao_formato, 5);
    // Da versão 4.
    assert_eq!(lido.projeto.vistas().len(), 2);
    assert_eq!(lido.projeto.pranchas().len(), 2);
    assert_eq!(lido.projeto.desenhos().len(), 4);
    let projeto = entradas.iter().find(|e| e.nome == "projeto.json").unwrap();
    let texto = String::from_utf8(projeto.bytes.clone()).unwrap();
    assert!(texto.contains("\"vistas\""));
    assert!(texto.contains("\"pranchas\""));
    assert!(
        !texto.contains("\"desenhos\""),
        "os desenhos ficam em entradas próprias"
    );
    let desenhos: String = entradas
        .iter()
        .filter(|e| e.nome.starts_with("desenhos/"))
        .map(|e| String::from_utf8(e.bytes.clone()).unwrap())
        .collect();
    assert!(desenhos.contains("\"travada\": true"));
    assert!(desenhos.contains("\"tipo\": \"prancha\""));
    assert!(desenhos.contains("\"tipo\": \"vista\""));
    // Da versão 5: o pistão (item do catálogo e frente que o usa) e a folga de encaixe.
    assert!(texto.contains("\"pistao\""));
    let com_pistao: Vec<_> = lido
        .projeto
        .moveis()
        .iter()
        .flat_map(|(_, m)| m.receita.iter().flat_map(|r| r.frentes.iter()))
        .filter(|f| f.pistao.is_some())
        .collect();
    assert_eq!(com_pistao.len(), 1);
    let folgas: Vec<f64> = lido
        .projeto
        .moveis()
        .iter()
        .filter_map(|(_, m)| m.receita.as_ref().map(|r| r.padrao.folga_de_encaixe.mm()))
        .collect();
    assert!(folgas.contains(&8.0) && folgas.contains(&5.0), "{folgas:?}");
}

/// Um arquivo gravado por uma versão mais nova que a deste programa (aqui a 6) é recusado com o
/// aviso de versão mais nova, antes de tentar ler o resto.
#[test]
fn versao_6_e_recusada_com_o_aviso_de_versao_mais_nova() {
    let mut entradas = ler_pasta(&dados("v5"));
    for e in &mut entradas {
        if e.nome == "manifesto.json" {
            let mut m: serde_json::Value = serde_json::from_slice(&e.bytes).unwrap();
            m["versao_formato"] = serde_json::json!(6);
            e.bytes = serde_json::to_vec_pretty(&m).unwrap();
        }
    }
    let erro = Pacote::de_entradas(entradas, &Limites::default()).unwrap_err();
    assert!(
        matches!(
            erro,
            ErroPacote::VersaoMaisNova {
                arquivo: 6,
                programa: 5
            }
        ),
        "{erro:?}"
    );
    assert!(
        erro.to_string().contains("versão 6") && erro.to_string().contains("mais nova"),
        "{erro}"
    );
}

/// Um programa que só conhece até a versão 4 recusa o arquivo v5 com a versão dele e a do
/// programa, antes de olhar o resto, sem mexer em nada: o arquivo no disco fica como está.
#[test]
fn programa_da_versao_4_recusa_o_arquivo_v5_sem_perda() {
    let bytes = fs::read(dados("exemplo-v5.axarq")).unwrap();
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .unwrap();
    // O programa de antes da versão 5 tinha esta lista de conversões (1 → 2, 2 → 3 e 3 → 4) e
    // destino 4.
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

/// A cadeia inteira, de cada versão antiga real até a atual: o arquivo abre como versão 5 pelo
/// `Documento`, regrava como versão 5 e reabre igual.
#[test]
fn cada_versao_antiga_abre_e_regrava_como_v5() {
    for versao in 1..VERSAO_FORMATO {
        let pasta = PastaTemp::nova(&format!("cadeia-v{versao}"));
        let relogio = RelogioFalso::novo();
        let caminho = pasta.caminho("exemplo.axarq");
        fs::copy(dados(&format!("exemplo-v{versao}.axarq")), &caminho).unwrap();
        let mut cfg = configuracao(&relogio);
        cfg.conteiner = std::sync::Arc::new(ConteinerZip);
        let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
        assert_eq!(a.projeto.meta().versao_formato, 5, "v{versao}");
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
        assert_eq!(relido.manifesto.versao_formato, 5, "v{versao}");
        assert_eq!(relido.projeto, a.projeto, "v{versao}");
    }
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

#[test]
#[ignore = "só para gravar o exemplo do ZIP ao criar uma versão nova do formato (nunca regrava um existente)"]
fn gravar_exemplo_zip() {
    if std::env::var("GRAVAR_EXEMPLO").as_deref() != Ok("1") {
        return;
    }
    let destino = dados("exemplo-v5.axarq");
    assert!(
        !destino.exists(),
        "exemplo-v5.axarq nunca é regravado; para uma versão nova, grave exemplo-v6.axarq"
    );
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
