//! O exemplo da versão 16 do formato (o móvel de um trecho com arremate, `Acabamentos::arremate`:
//! um roupeiro com o arremate esquerdo e o superior, e um com o arremate direito de material
//! próprio, sobra 0 e retorno 0, junto do aéreo com tamponamento e do cabideiro da versão 12 a 14)
//! abre, é igual ao esperado, faz ida e volta sem perda; e um programa da versão 16 recusa o
//! arquivo v17 (ele não conhece o que vier depois e perderia os dados ao regravar). Os exemplos
//! anteriores ficam em `formato_v15` (histórico), `formato_v14` (histórico), `formato_v13`, `formato_v12`, `formato_v11` e
//! `formato_v10` e abrem pelas conversões até a atual.
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v16/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v16.axarq` (gravado pelo programa de hoje e **nunca mais regravado**). O
//! projeto é o [`projeto_completo_v16`].
//!
//! Para gravar (só ao criar o exemplo; recusa se já existe):
//! `GRAVAR_EXEMPLO=1 cargo test -p arquivo --test formato_v16 -- --ignored`.

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use arquivo::*;
use comum::*;
use modelo::VERSAO_FORMATO;

/// SHA-256 de `exemplo-v16.axarq`. Se mudar, alguém regravou o arquivo (proibido). Preenchido
/// depois de gravar o exemplo.
const SHA256_DO_EXEMPLO_V16: &str =
    "06bb90cd0c12fdf7143e40bb1b95f356a205142445a0330d85f3ee5f008008ea";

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
        projeto: projeto_completo_v16(),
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
fn exemplo_v16_abre_e_e_igual_ao_esperado() {
    let entradas = ler_pasta(&dados("v16"));
    let lido =
        Pacote::de_entradas(entradas.clone(), &Limites::default()).expect("o exemplo v16 abre");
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
fn exemplo_v16_abre_como_documento() {
    let pasta = PastaTemp::nova("v16");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v16")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, projeto_completo_v16());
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
fn exemplo_v16_axarq_nao_foi_regravado() {
    let bytes = fs::read(dados("exemplo-v16.axarq")).expect("o exemplo da versão 16 existe");
    assert_eq!(hash_sha256(&bytes), SHA256_DO_EXEMPLO_V16);
}

#[test]
fn exemplo_v16_axarq_e_um_zip_real_que_abre_e_e_igual_ao_esperado() {
    let bytes = fs::read(dados("exemplo-v16.axarq")).expect("o exemplo da versão 16 existe");
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v16 abre");
    let nomes: Vec<&str> = entradas.iter().map(|e| e.nome.as_str()).collect();
    let esperadas = esperado().para_entradas().unwrap();
    let nomes_esperados: Vec<&str> = esperadas.iter().map(|e| e.nome.as_str()).collect();
    assert_eq!(nomes, nomes_esperados);
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v16 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.miniatura.as_deref(), Some(MINIATURA));
}

#[test]
fn exemplo_v16_axarq_abre_como_documento_e_regrava() {
    let pasta = PastaTemp::nova("v16-zip");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v16.axarq"), &caminho).unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
    assert_eq!(a.projeto, projeto_completo_v16());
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
fn exemplo_v16_tem_o_cabideiro_no_vao() {
    let entradas = ler_pasta(&dados("v16"));
    let projeto = entradas.iter().find(|e| e.nome == "projeto.json").unwrap();
    let texto = String::from_utf8(projeto.bytes.clone()).unwrap();
    let json: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(json["meta"]["versao_formato"], VERSAO_FORMATO);
    // O móvel do cabideiro tem um só vão, livre, com o cabideiro como único item.
    let receita = &json["moveis"]["00000000-0000-0000-0000-000000000079"]["receita"];
    let vao = &receita["trechos"][0]["interior"]["conteudo"];
    assert_eq!(vao["tipo"], "livre");
    let itens = vao["valor"].as_array().unwrap();
    assert_eq!(itens.len(), 1);
    assert_eq!(itens[0]["tipo"], "cabideiro");
    assert_eq!(itens[0]["tubo"], "00000000-0000-0000-0000-000000000030");
    assert_eq!(itens[0]["suporte"], "00000000-0000-0000-0000-000000000031");
    assert_eq!(itens[0]["distancia_topo"], 100.0);
    // A cópia do U leva junto a porta de canto da versão 12 no trecho B (trecho 1).
    assert_eq!(
        receita["trechos"][1]["frentes"][0]["tipo"]["tipo"],
        "porta_de_canto"
    );
    // Os itens novos do catálogo vão com as regras de tubo e de suporte.
    let regras = &json["itens_ferragem"];
    assert_eq!(
        regras["00000000-0000-0000-0000-000000000030"]["regra"]["modelo"],
        "tubo_cabideiro"
    );
    assert_eq!(
        regras["00000000-0000-0000-0000-000000000031"]["regra"]["modelo"],
        "suporte_cabideiro"
    );
    let lido = Pacote::de_entradas(entradas, &Limites::default()).unwrap();
    assert!(
        lido.projeto
            .moveis()
            .iter()
            .any(|(_, m)| m.receita.as_ref().is_some_and(|r| r.trechos.len() == 3))
    );
}

#[test]
fn versao_17_e_recusada_com_o_aviso_de_versao_mais_nova() {
    let mut entradas = ler_pasta(&dados("v16"));
    for e in &mut entradas {
        if e.nome == "manifesto.json" {
            let mut m: serde_json::Value = serde_json::from_slice(&e.bytes).unwrap();
            m["versao_formato"] = serde_json::json!(17);
            e.bytes = serde_json::to_vec_pretty(&m).unwrap();
        }
    }
    let erro = Pacote::de_entradas(entradas, &Limites::default()).unwrap_err();
    assert!(
        matches!(
            erro,
            ErroPacote::VersaoMaisNova {
                arquivo: 17,
                programa: 16
            }
        ),
        "{erro:?}"
    );
    assert!(
        erro.to_string().contains("versão 17") && erro.to_string().contains("mais nova"),
        "{erro}"
    );
}

#[test]
fn exemplo_v16_tem_o_tamponamento_no_aereo() {
    let entradas = ler_pasta(&dados("v16"));
    let projeto = entradas.iter().find(|e| e.nome == "projeto.json").unwrap();
    let texto = String::from_utf8(projeto.bytes.clone()).unwrap();
    let json: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(json["meta"]["versao_formato"], VERSAO_FORMATO);
    // O aéreo: base suspensa e um trecho, com tamponamento nos lados esquerdo, superior e
    // inferior (a ordem do array é esquerdo, direito, superior, inferior).
    let receita = &json["moveis"]["00000000-0000-0000-0000-00000000007a"]["receita"];
    assert_eq!(receita["trechos"][0]["caixa"]["base"]["tipo"], "suspenso");
    let tampos = &receita["trechos"][0]["acabamentos"]["tamponamento"];
    assert_eq!(
        tampos[0]["material"],
        "00000000-0000-0000-0000-00000000000b"
    );
    assert_eq!(tampos[0]["avanco_frontal"], 30.0);
    assert!(tampos[0].get("avanco_frontal").is_some());
    assert_eq!(tampos[1], serde_json::Value::Null);
    assert!(tampos[2].is_object());
    assert!(tampos[3].is_object());
    assert!(tampos[2].get("material").is_none());
    assert!(tampos[2].get("avanco_frontal").is_none());
    // Móvel sem tamponamento: nenhuma chave `acabamentos` no trecho.
    let cabideiro = &json["moveis"]["00000000-0000-0000-0000-000000000079"]["receita"];
    assert!(cabideiro["trechos"][0].get("acabamentos").is_none());
    let lido = Pacote::de_entradas(entradas, &Limites::default()).unwrap();
    assert!(lido.projeto.moveis().iter().any(|(_, m)| {
        m.receita
            .as_ref()
            .is_some_and(|r| r.trechos[0].acabamentos.tamponamento[0].is_some())
    }));
}

#[test]
fn exemplo_v16_tem_os_arremates() {
    let entradas = ler_pasta(&dados("v16"));
    let projeto = entradas.iter().find(|e| e.nome == "projeto.json").unwrap();
    let texto = String::from_utf8(projeto.bytes.clone()).unwrap();
    let json: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(json["meta"]["versao_formato"], VERSAO_FORMATO);
    // O roupeiro: arremate esquerdo (folga 40 mm) e superior (folga 180 mm), sem o direito. O
    // array é esquerdo, direito, superior; sem sobra nem retorno nem material, essas chaves não
    // são gravadas (vale o de fábrica).
    let roupeiro = &json["moveis"]["00000000-0000-0000-0000-00000000007c"]["receita"];
    let arremates = &roupeiro["trechos"][0]["acabamentos"]["arremate"];
    assert_eq!(arremates[0]["folga"], 40.0);
    assert!(arremates[0].get("sobra").is_none());
    assert!(arremates[0].get("retorno").is_none());
    assert!(arremates[0].get("material").is_none());
    assert_eq!(arremates[1], serde_json::Value::Null);
    assert_eq!(arremates[2]["folga"], 180.0);
    // O de material próprio, no direito: a sobra 0 e o retorno 0 são valores, então vão gravados;
    // o material é o do fundo (`00...0b`, o mesmo do aéreo).
    let proprio = &json["moveis"]["00000000-0000-0000-0000-00000000007d"]["receita"];
    let arremates = &proprio["trechos"][0]["acabamentos"]["arremate"];
    assert_eq!(arremates[0], serde_json::Value::Null);
    assert_eq!(arremates[1]["folga"], 25.0);
    assert_eq!(arremates[1]["sobra"], 0.0);
    assert_eq!(arremates[1]["retorno"], 0.0);
    assert_eq!(
        arremates[1]["material"],
        "00000000-0000-0000-0000-00000000000b"
    );
    // Móvel sem arremate nenhum (o cabideiro): nenhuma chave `acabamentos` no trecho.
    let cabideiro = &json["moveis"]["00000000-0000-0000-0000-000000000079"]["receita"];
    assert!(cabideiro["trechos"][0].get("acabamentos").is_none());
    let lido = Pacote::de_entradas(entradas, &Limites::default()).unwrap();
    assert!(lido.projeto.moveis().iter().any(|(_, m)| {
        m.receita
            .as_ref()
            .is_some_and(|r| r.trechos[0].acabamentos.arremate[2].is_some())
    }));
}

#[test]
#[ignore = "só para gravar o exemplo do ZIP (nunca regrava um existente)"]
fn gravar_exemplo_zip() {
    if std::env::var("GRAVAR_EXEMPLO").as_deref() != Ok("1") {
        return;
    }
    let destino = dados("exemplo-v16.axarq");
    assert!(!destino.exists(), "exemplo-v16.axarq nunca é regravado");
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
    let raiz = dados("v16");
    assert!(
        !raiz.exists(),
        "as entradas da versão 16 nunca são regravadas"
    );
    for e in esperado().para_entradas().unwrap() {
        let caminho = raiz.join(&e.nome);
        fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        fs::write(caminho, &e.bytes).unwrap();
    }
}
