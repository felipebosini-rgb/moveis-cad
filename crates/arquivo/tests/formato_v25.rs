//! O exemplo da versão 25 do formato (medidas travadas do cômodo, `Comodo::medidas_travadas`): um projeto
//! com um cômodo que tem duas medidas travadas abre, é igual ao esperado, faz ida e volta sem perda; o
//! projeto com crédito do acervo (versão 24) continua abrindo; o programa atual recusa arquivo de versão
//! mais nova; e um projeto da versão 24 (sem medidas travadas) abre e, regravado, muda só o número da versão.
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v25/`, e o ZIP real
//! `tests/dados/exemplo-v25.axarq` (gravado pelo programa de hoje e **nunca mais regravado**).
//!
//! Para gravar (só ao criar o exemplo; recusa se já existe):
//! `GRAVAR_EXEMPLO=1 cargo test -p arquivo --test formato_v25 -- --ignored`.

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use arquivo::*;
use comum::*;
use modelo::{
    Comodo, CreditoDoObjeto, Id, MedidaTravada, ObjetoMalha, PontoPlanta, Projeto, Uuid,
    VERSAO_FORMATO,
};
use serde_json::Value;

fn fixo<T>(n: u128) -> Id<T> {
    Id::de_uuid(Uuid::from_u128(n))
}

/// O crédito do objeto de exemplo: a mesma forma que o acervo grava para uma obra CC-BY 4.0.
fn credito_do_exemplo() -> CreditoDoObjeto {
    CreditoDoObjeto {
        titulo: "Geladeira de teste (original)".into(),
        autor: "Autora de Teste".into(),
        url: "https://exemplo.org/obras/geladeira".into(),
        licenca: "CC-BY-4.0".into(),
        alterado: "redimensionada e sem a porta".into(),
        fonte: "Acervo de exemplo".into(),
        aviso: None,
    }
}

/// As duas medidas travadas da cozinha (`0x22`) do exemplo: duas arestas do contorno que o croqui conferiu.
pub fn medidas_do_exemplo() -> Vec<MedidaTravada> {
    vec![
        MedidaTravada {
            de: PontoPlanta::novo(0.0, 0.0),
            ate: PontoPlanta::novo(3200.5, 0.0),
        },
        MedidaTravada {
            de: PontoPlanta::novo(1000.0, 2000.0),
            ate: PontoPlanta::novo(1000.0, 3500.0),
        },
    ]
}

/// O projeto do exemplo da versão 25: o da versão 17 (com o bloco de malha em quarentena, o objeto
/// `0x3c`), o crédito CC-BY 4.0 nesse mesmo objeto e duas medidas travadas na cozinha (`0x22`, um cômodo
/// de `projeto_completo_v17`). Os exemplos antigos são de `tests/dados/`.
pub fn projeto_completo_v25() -> Projeto {
    let mut p = projeto_completo_v17();
    let id_malha: Id<ObjetoMalha> = fixo(0x3c);
    p.transacao("crédito do objeto do acervo do formato 24", |tx| {
        tx.alterar(id_malha, |m| {
            m.credito = Some(credito_do_exemplo());
        })?;
        Ok(())
    })
    .expect("exemplo v25 válido");
    p.transacao("medidas travadas da cozinha do formato 25", |tx| {
        tx.alterar(fixo::<Comodo>(0x22), |c| {
            c.medidas_travadas = medidas_do_exemplo();
        })?;
        Ok(())
    })
    .expect("exemplo v25 válido");
    p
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
    recursos.insert(
        "0682c5f2076f099c34cfdd15a9e063849ed437a49677e6fcc5b4198c76575be5.glb".to_owned(),
        b"original".to_vec(),
    );
    let mut laudos = BTreeMap::new();
    laudos.insert(
        NOME_LAUDO_V25.to_owned(),
        TEXTO_LAUDO_V25.as_bytes().to_vec(),
    );
    Pacote {
        manifesto: manifesto_fixo(),
        projeto: projeto_completo_v25(),
        miniatura: Some(MINIATURA.to_vec()),
        recursos,
        recursos_corrompidos: Vec::new(),
        laudos,
    }
}

const MINIATURA: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

const NOME_LAUDO_V25: &str =
    "60303ae22b998861bce3b28f33eec1be758a213c86c93c076dbe9f558c11c752-1000-v1.json";

const TEXTO_LAUDO_V25: &str = r#"{
  "versao_regras": 1,
  "decisao": "quarentena",
  "achados": [
    { "codigo": "B01", "mensagem": "bloco acima do limite de triângulos" },
    { "codigo": "B04", "mensagem": "dimensão fora de escala" }
  ]
}
"#;

/// SHA-256 de `exemplo-v25.axarq`. Se mudar, alguém regravou o arquivo (proibido).
const SHA256_DO_EXEMPLO_V25: &str =
    "a9b71b80592590429b34b858b6609eb704c2a3349244b7a644782d9cf50a80a2";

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
fn exemplo_v25_abre_e_e_igual_ao_esperado() {
    let entradas = ler_pasta(&dados("v25"));
    let lido =
        Pacote::de_entradas(entradas.clone(), &Limites::default()).expect("o exemplo v25 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
}

/// Gravar de novo o exemplo v25 dá o mesmo arquivo, byte a byte, trocando só o número da versão no texto
/// dos `.json` (25 pela versão atual). O exemplo segue congelado: o rigor do formato está aqui, não só
/// nos valores lidos.
#[test]
fn exemplo_v25_regravado_e_igual_byte_a_byte_trocando_so_o_numero_da_versao() {
    let mut gravado = esperado().para_entradas().unwrap();
    gravado.sort_by(|a, b| a.nome.cmp(&b.nome));
    // O exemplo, sem `\r` nos `.json` e com o número da versão trocado para o atual, em texto.
    let mut exemplo = ler_pasta(&dados("v25"));
    for e in exemplo.iter_mut().filter(|e| e.nome.ends_with(".json")) {
        e.bytes.retain(|&b| b != b'\r');
        let texto = String::from_utf8(std::mem::take(&mut e.bytes)).expect("json em UTF-8");
        let trocado = texto
            .replace(
                "\"versao_formato\":25",
                &format!("\"versao_formato\":{VERSAO_FORMATO}"),
            )
            .replace(
                "\"versao_formato\": 25",
                &format!("\"versao_formato\": {VERSAO_FORMATO}"),
            );
        e.bytes = trocado.into_bytes();
    }
    assert_eq!(
        gravado.iter().map(|e| &e.nome).collect::<Vec<_>>(),
        exemplo.iter().map(|e| &e.nome).collect::<Vec<_>>(),
        "as mesmas entradas"
    );
    for (g, e) in gravado.iter().zip(exemplo.iter()) {
        assert_eq!(g.bytes, e.bytes, "{} fica igual, só a versão muda", e.nome);
    }
}

#[test]
fn exemplo_v25_abre_como_documento_e_confere_o_credito_e_as_travas() {
    let pasta = PastaTemp::nova("v25");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v25")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, projeto_completo_v25());
    // Abrir uma versão anterior avisa uma vez (o programa grava a versão atual ao salvar).
    assert!(
        matches!(
            a.avisos.as_slice(),
            [Aviso::ArquivoDeVersaoAnterior { arquivo: 25, programa }] if *programa == VERSAO_FORMATO
        ),
        "{:?}",
        a.avisos
    );
    // O cômodo com as medidas travadas vem do arquivo.
    let cozinha = a
        .projeto
        .obter(fixo::<Comodo>(0x22))
        .expect("a cozinha existe no exemplo v25");
    assert_eq!(cozinha.medidas_travadas, medidas_do_exemplo());
    assert_eq!(
        a.projeto
            .malhas()
            .obter(fixo::<ObjetoMalha>(0x3c))
            .and_then(|m| m.credito.clone()),
        Some(credito_do_exemplo())
    );
    assert_eq!(a.documento.id_projeto(), manifesto_fixo().id_projeto);
    assert_eq!(a.documento.miniatura(), Some(MINIATURA));
    assert_eq!(a.documento.recursos(), &esperado().recursos);
    assert_eq!(a.documento.laudos(), &esperado().laudos);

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
    assert_eq!(relido.laudos, esperado().laudos);
}

#[test]
fn exemplo_v25_axarq_nao_foi_regravado() {
    let bytes = fs::read(dados("exemplo-v25.axarq")).expect("o exemplo da versão 25 existe");
    assert_eq!(hash_sha256(&bytes), SHA256_DO_EXEMPLO_V25);
}

#[test]
fn exemplo_v25_axarq_e_um_zip_real_que_abre_e_e_igual_ao_esperado() {
    let bytes = fs::read(dados("exemplo-v25.axarq")).expect("o exemplo da versão 25 existe");
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v25 abre");
    let nomes: Vec<&str> = entradas.iter().map(|e| e.nome.as_str()).collect();
    let esperadas = esperado().para_entradas().unwrap();
    let nomes_esperados: Vec<&str> = esperadas.iter().map(|e| e.nome.as_str()).collect();
    assert_eq!(nomes, nomes_esperados);
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v25 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.miniatura.as_deref(), Some(MINIATURA));
}

#[test]
fn versao_futura_e_recusada_pelo_programa_atual() {
    let futura = VERSAO_FORMATO + 1;
    let mut entradas = esperado().para_entradas().unwrap();
    let manifesto = entradas
        .iter_mut()
        .find(|e| e.nome == NOME_MANIFESTO)
        .unwrap();
    let mut v: Value = serde_json::from_slice(&manifesto.bytes).unwrap();
    v["versao_formato"] = serde_json::json!(futura);
    manifesto.bytes = serde_json::to_vec_pretty(&v).unwrap();

    let err = Pacote::de_entradas(entradas, &Limites::default())
        .expect_err("arquivo de versão mais nova precisa ser recusado");
    assert!(
        matches!(
            err,
            ErroPacote::VersaoMaisNova {
                arquivo,
                programa,
            } if arquivo == futura && programa == VERSAO_FORMATO
        ),
        "erro inesperado: {err:?}"
    );
}

/// Um projeto da versão 24 (sem medidas travadas) abre, não ganha medida nenhuma e, regravado, muda só o
/// número da versão nos dois JSON de topo: o resto das entradas fica igual, byte a byte.
#[test]
fn projeto_v24_sem_medidas_regrava_so_a_versao() {
    let bytes = fs::read(dados("exemplo-v24.axarq")).expect("o exemplo da versão 24 existe");
    let original = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v24 abre");
    let lido = Pacote::de_entradas(original.clone(), &Limites::default())
        .expect("o exemplo v24 abre no programa atual");
    assert!(
        lido.projeto
            .comodos()
            .iter()
            .all(|(_, c)| c.medidas_travadas.is_empty()),
        "projeto antigo não tem medida travada"
    );
    let regravado = lido.para_entradas().unwrap();

    let mapa = |v: &[Entrada]| -> BTreeMap<String, Vec<u8>> {
        v.iter()
            .map(|e| (e.nome.clone(), e.bytes.clone()))
            .collect()
    };
    let (antigo, novo) = (mapa(&original), mapa(&regravado));
    assert_eq!(
        antigo.keys().collect::<Vec<_>>(),
        novo.keys().collect::<Vec<_>>(),
        "as mesmas entradas"
    );
    for (nome, bytes_antigos) in &antigo {
        let bytes_novos = &novo[nome];
        if nome == NOME_MANIFESTO || nome == "projeto.json" {
            let mut a: Value = serde_json::from_slice(bytes_antigos).unwrap();
            let mut b: Value = serde_json::from_slice(bytes_novos).unwrap();
            for v in [&mut a, &mut b] {
                if let Some(obj) = v.as_object_mut() {
                    obj.remove("versao_formato");
                }
                if let Some(meta) = v.get_mut("meta").and_then(Value::as_object_mut) {
                    meta.remove("versao_formato");
                }
            }
            assert_eq!(a, b, "{nome}: só o número da versão muda");
        } else {
            assert_eq!(bytes_novos, bytes_antigos, "{nome} fica igual");
        }
    }
    let versao_nova = |m: &BTreeMap<String, Vec<u8>>| -> u64 {
        serde_json::from_slice::<Value>(&m[NOME_MANIFESTO]).unwrap()["versao_formato"]
            .as_u64()
            .unwrap()
    };
    assert_eq!(versao_nova(&antigo), 24);
    assert_eq!(versao_nova(&novo), u64::from(VERSAO_FORMATO));
}

#[test]
#[ignore = "grava os exemplos v25 que ainda não existem (nunca regrava)"]
fn gravar_exemplo_v25() {
    if std::env::var_os("GRAVAR_EXEMPLO").is_none() {
        panic!("defina GRAVAR_EXEMPLO=1 para gravar os exemplos da versão 25");
    }
    let pasta = dados("v25");
    let zip_caminho = dados("exemplo-v25.axarq");
    assert!(
        !pasta.exists() && !zip_caminho.exists(),
        "os exemplos v25 já existem — nunca regrave"
    );
    let entradas = esperado().para_entradas().unwrap();
    for e in &entradas {
        let destino = pasta.join(&e.nome);
        fs::create_dir_all(destino.parent().unwrap()).unwrap();
        fs::write(&destino, &e.bytes).unwrap();
    }
    let mut buf = std::io::Cursor::new(Vec::new());
    ConteinerZip.escrever(&entradas, &mut buf).unwrap();
    let bytes = buf.into_inner();
    fs::write(&zip_caminho, &bytes).unwrap();
    println!("SHA256_DO_EXEMPLO_V25 = {}", hash_sha256(&bytes));
}
