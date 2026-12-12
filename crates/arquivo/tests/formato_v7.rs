//! O exemplo da versão 7 do formato (medidas de construção próprias do gaveteiro) abre, é igual
//! ao esperado, faz ida e volta sem perda; um arquivo v6 abre pela conversão 6 → 7 e grava igual,
//! exceto o número da versão; e um programa que só conhece até a versão 6 recusa o arquivo v7
//! (por isso a versão sobe: ele ignoraria o campo `construcao` e perderia as sobrescritas ao
//! regravar).
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v7/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v7.axarq` (gravado pelo programa de hoje e **nunca mais regravado**). O
//! projeto é o [`projeto_completo_v7`]: o completo da versão 6 com sobrescritas no gaveteiro do
//! balcão da pia.
//!
//! Para gravar (só ao criar o exemplo; recusa se já existe):
//! `GRAVAR_EXEMPLO=1 cargo test -p arquivo --test formato_v7 -- --ignored`.

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use arquivo::conversao::CONVERSOES;
use arquivo::*;
use comum::*;
use modelo::VERSAO_FORMATO;

/// SHA-256 de `exemplo-v7.axarq`. Se mudar, alguém regravou o arquivo (proibido).
const SHA256_DO_EXEMPLO_V7: &str =
    "5e68ec8b509cfeb3c9779e48e890d1ce23adea52f5ccf9ebb5d0fd0a229fabcb";

/// SHA-256 de `exemplo-v6.axarq` (fixo desde a versão 7).
const SHA256_DO_EXEMPLO_V6: &str =
    "3a3a7bc07a2a1f018bdf268ac141e9fc9655f2deffb233618163e1fd9a0f76c8";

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
        projeto: projeto_completo_v7(),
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
fn exemplo_v7_abre_pela_conversao_e_e_igual_ao_esperado() {
    let entradas = ler_pasta(&dados("v7"));
    // O arquivo é mesmo da versão 7: o manifesto e o projeto gravam 7.
    let manifesto: serde_json::Value = serde_json::from_slice(
        &entradas
            .iter()
            .find(|e| e.nome == "manifesto.json")
            .unwrap()
            .bytes,
    )
    .unwrap();
    assert_eq!(manifesto["versao_formato"], 7);
    let lido =
        Pacote::de_entradas(entradas.clone(), &Limites::default()).expect("o exemplo v7 abre");
    assert_eq!(lido, esperado());
    // Aberto, é um arquivo da versão atual (a conversão 7 → 8 do pacote).
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.projeto.meta().versao_formato, VERSAO_FORMATO);

    // Gravar hoje dá os mesmos bytes do exemplo, mudados só no que a conversão muda: a versão do
    // manifesto e do `meta` (a 7 → 8 não muda mais nada). No JSON, fora a troca de fim de linha
    // que o git pode fazer ao baixar no Windows: ida e volta sem perda.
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
                let p = projeto_ate_a_atual(7, serde_json::from_slice(&velho.bytes).unwrap());
                let hoje: serde_json::Value = serde_json::from_slice(&novo.bytes).unwrap();
                assert_eq!(hoje, p);
            }
            _ => assert_eq!(novo.bytes, velho.bytes, "{}", novo.nome),
        }
    }
}

#[test]
fn exemplo_v7_abre_como_documento() {
    let pasta = PastaTemp::nova("v7");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v7")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, projeto_completo_v7());
    // Versão anterior à atual: o único aviso é o de que a primeira gravação a passa para a atual.
    assert!(
        matches!(
            a.avisos.as_slice(),
            [Aviso::ArquivoDeVersaoAnterior { arquivo: 7, .. }]
        ),
        "{:?}",
        a.avisos
    );
    assert_eq!(a.documento.id_projeto(), manifesto_fixo().id_projeto);
    assert_eq!(a.documento.miniatura(), Some(MINIATURA));
    assert_eq!(a.documento.recursos(), &esperado().recursos);
    // E grava de volta com as mesmas sobrescritas, recursos e miniatura.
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
fn exemplo_v7_axarq_nao_foi_regravado() {
    let bytes = fs::read(dados("exemplo-v7.axarq")).expect("o exemplo da versão 7 existe");
    assert_eq!(hash_sha256(&bytes), SHA256_DO_EXEMPLO_V7);
}

#[test]
fn exemplo_v7_axarq_e_um_zip_real_que_abre_e_e_igual_ao_esperado() {
    let bytes = fs::read(dados("exemplo-v7.axarq")).expect("o exemplo da versão 7 existe");
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v7 abre");
    let nomes: Vec<&str> = entradas.iter().map(|e| e.nome.as_str()).collect();
    let esperadas = esperado().para_entradas().unwrap();
    let nomes_esperados: Vec<&str> = esperadas.iter().map(|e| e.nome.as_str()).collect();
    assert_eq!(nomes, nomes_esperados);
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v7 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.miniatura.as_deref(), Some(MINIATURA));
}

#[test]
fn exemplo_v7_axarq_abre_como_documento_e_regrava() {
    let pasta = PastaTemp::nova("v7-zip");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v7.axarq"), &caminho).unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
    assert_eq!(a.projeto, projeto_completo_v7());
    // Versão anterior à atual: o único aviso é o de que a primeira gravação a passa para a atual.
    assert!(
        matches!(
            a.avisos.as_slice(),
            [Aviso::ArquivoDeVersaoAnterior { arquivo: 7, .. }]
        ),
        "{:?}",
        a.avisos
    );
    // Regravado pelo programa de hoje, ainda é o mesmo projeto, com as mesmas sobrescritas.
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

/// Acha, no JSON de um projeto, os itens `gaveteiro` de todas as receitas.
fn gaveteiros(projeto: &serde_json::Value) -> Vec<&serde_json::Value> {
    fn andar<'a>(v: &'a serde_json::Value, saida: &mut Vec<&'a serde_json::Value>) {
        match v {
            serde_json::Value::Object(o) => {
                if o.get("tipo").and_then(|t| t.as_str()) == Some("gaveteiro") {
                    saida.push(v);
                }
                o.values().for_each(|f| andar(f, saida));
            }
            serde_json::Value::Array(a) => a.iter().for_each(|f| andar(f, saida)),
            _ => {}
        }
    }
    let mut saida = Vec::new();
    andar(&projeto["moveis"], &mut saida);
    saida
}

/// O exemplo v7 traz as sobrescritas do gaveteiro do balcão da pia, com os nomes dos campos e as medidas
/// em milímetros, e nenhum outro gaveteiro grava `construcao`.
#[test]
fn exemplo_v7_tem_o_que_a_versao_traz() {
    let entradas = ler_pasta(&dados("v7"));
    let projeto = entradas.iter().find(|e| e.nome == "projeto.json").unwrap();
    let json: serde_json::Value = serde_json::from_slice(&projeto.bytes).unwrap();
    assert_eq!(json["meta"]["versao_formato"], 7);
    let todos = gaveteiros(&json);
    assert!(!todos.is_empty());
    let com: Vec<_> = todos
        .iter()
        .filter(|g| g.get("construcao").is_some())
        .collect();
    assert_eq!(
        com.len(),
        1,
        "só o gaveteiro do balcão da pia tem sobrescritas"
    );
    let c = &com[0]["construcao"];
    assert_eq!(c["material_caixa"], "00000000-0000-0000-0000-00000000000e");
    assert_eq!(c["material_fundo"], "00000000-0000-0000-0000-00000000000b");
    assert_eq!(c["recuo_baixo"], 25.0);
    assert_eq!(c["recuo_cima"], 30.0);
    assert_eq!(c["folga_vao"], 6.0);
    assert_eq!(c["altura_minima"], 70.0);
    assert_eq!(c["folga_entre_frentes"], 4.0);
    assert_eq!(c["recuo_frontal"], 10.0);
    // O que as versões anteriores trouxeram segue no v7.
    let lido = Pacote::de_entradas(entradas, &Limites::default()).unwrap();
    assert_eq!(lido.projeto.vistas().len(), 2);
    assert_eq!(lido.projeto.pranchas().len(), 2);
    assert!(
        lido.projeto
            .moveis()
            .iter()
            .any(|(_, m)| m.receita.as_ref().is_some_and(|r| r.trechos.len() == 2))
    );
}

/// Um projeto v7 com gaveteiro **sem** sobrescritas grava igual ao v6, exceto o número da versão:
/// o gaveteiro do exemplo v6, aberto pela conversão, regrava sem `construcao`.
#[test]
fn gaveteiro_sem_sobrescritas_grava_igual_ao_v6_exceto_a_versao() {
    let v6 = ler_pasta(&dados("v6"));
    let projeto_v6: serde_json::Value =
        serde_json::from_slice(&v6.iter().find(|e| e.nome == "projeto.json").unwrap().bytes)
            .unwrap();
    let lido = Pacote::de_entradas(v6, &Limites::default()).unwrap();
    let gravado = lido.para_entradas().unwrap();
    let hoje: serde_json::Value = serde_json::from_slice(
        &gravado
            .iter()
            .find(|e| e.nome == "projeto.json")
            .unwrap()
            .bytes,
    )
    .unwrap();
    assert!(!gaveteiros(&hoje).is_empty());
    assert!(
        gaveteiros(&hoje)
            .iter()
            .all(|g| g.get("construcao").is_none())
    );
    let esperado = projeto_ate_a_atual(6, projeto_v6);
    assert_eq!(hoje, esperado);
}

/// Um programa que só conhece até a versão 6 recusa o arquivo v7 com a versão dele e a do
/// programa, antes de olhar o resto, sem mexer em nada: o arquivo no disco fica como está.
#[test]
fn programa_da_versao_6_recusa_o_arquivo_v7_sem_perda() {
    let bytes = fs::read(dados("exemplo-v7.axarq")).unwrap();
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .unwrap();
    // O programa de antes da versão 7 tinha esta lista de conversões (1 → 2 até 5 → 6) e
    // destino 6.
    let erro =
        Pacote::de_entradas_com_conversoes(entradas, &Limites::default(), 6, &CONVERSOES[..5])
            .unwrap_err();
    match &erro {
        ErroPacote::VersaoMaisNova { arquivo, programa } => {
            assert_eq!((*arquivo, *programa), (7, 6));
        }
        outro => panic!("{outro:?}"),
    }
    let texto = erro.to_string();
    assert!(
        texto.contains("versão 7") && texto.contains("(6)"),
        "{texto}"
    );
    assert!(texto.contains("atualize o programa"), "{texto}");
    assert_eq!(fs::read(dados("exemplo-v7.axarq")).unwrap(), bytes);
    // O v6 de ouro segue como era.
    let v6 = fs::read(dados("exemplo-v6.axarq")).unwrap();
    assert_eq!(hash_sha256(&v6), SHA256_DO_EXEMPLO_V6);
}

/// Um arquivo gravado por uma versão mais nova que a deste programa (aqui a 10) é recusado com o
/// aviso de versão mais nova, antes de tentar ler o resto.
#[test]
fn versao_futura_e_recusada_com_o_aviso_de_versao_mais_nova() {
    let futura = modelo::VERSAO_FORMATO + 1;
    let mut entradas = ler_pasta(&dados("v7"));
    for e in &mut entradas {
        if e.nome == "manifesto.json" {
            let mut m: serde_json::Value = serde_json::from_slice(&e.bytes).unwrap();
            m["versao_formato"] = serde_json::json!(futura);
            e.bytes = serde_json::to_vec_pretty(&m).unwrap();
        }
    }
    let erro = Pacote::de_entradas(entradas, &Limites::default()).unwrap_err();
    assert!(
        matches!(
            erro,
            ErroPacote::VersaoMaisNova {
                arquivo,
                programa
            } if arquivo == futura && programa == modelo::VERSAO_FORMATO
        ),
        "{erro:?}"
    );
    assert!(
        erro.to_string().contains(&format!("versão {futura}"))
            && erro.to_string().contains("mais nova"),
        "{erro}"
    );
}

/// Um arquivo v6 abre pela conversão 6 → 7 pelo `Documento`, aceita sobrescritas no gaveteiro, e
/// o que se grava depois reabre igual (e como v7).
#[test]
fn arquivo_v6_abre_como_v7_recebe_sobrescritas_e_regrava_sem_perda() {
    let pasta = PastaTemp::nova("v6-para-v7");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v6.axarq"), &caminho).unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
    assert_eq!(a.projeto, projeto_completo_v6());
    assert_eq!(a.projeto.meta().versao_formato, VERSAO_FORMATO);
    let alvo = projeto_completo_v7();
    let movel: modelo::Id<modelo::Movel> = modelo::Id::de_uuid(modelo::Uuid::from_u128(0x28));
    let receita = alvo.obter(movel).unwrap().receita.clone().unwrap();
    let mut projeto = a.projeto;
    let mut doc = a.documento;
    projeto
        .transacao("medidas do gaveteiro", |tx| {
            tx.alterar(movel, |m| m.receita = Some(receita))
        })
        .unwrap();
    assert_eq!(projeto, alvo);
    doc.salvar(&projeto).unwrap();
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
    assert_eq!(relido.projeto, projeto);
    // O v6 original dos dados de teste continua como era.
    let v6 = fs::read(dados("exemplo-v6.axarq")).unwrap();
    assert_eq!(hash_sha256(&v6), SHA256_DO_EXEMPLO_V6);
}

/// Sobrescrita inválida do gaveteiro dentro de um arquivo v7 (material que não existe, medida
/// negativa, altura mínima zero, valor absurdo): recusada ao abrir, dizendo o campo.
#[test]
fn arquivo_v7_com_sobrescrita_invalida_e_recusado_ao_abrir() {
    let boas = ler_pasta(&dados("v7"));
    Pacote::de_entradas(boas.clone(), &Limites::default()).expect("a base abre");
    let mutar = |f: &dyn Fn(&mut serde_json::Value)| -> String {
        let mut entradas = boas.clone();
        let e = entradas
            .iter_mut()
            .find(|e| e.nome == "projeto.json")
            .unwrap();
        let mut v: serde_json::Value = serde_json::from_slice(&e.bytes).unwrap();
        // O gaveteiro com sobrescritas: o `construcao` dele.
        fn achar(v: &mut serde_json::Value) -> Option<&mut serde_json::Value> {
            match v {
                serde_json::Value::Object(o) => {
                    if o.contains_key("construcao") {
                        return o.get_mut("construcao");
                    }
                    o.values_mut().find_map(achar)
                }
                serde_json::Value::Array(a) => a.iter_mut().find_map(achar),
                _ => None,
            }
        }
        f(achar(&mut v["moveis"]).expect("o exemplo tem sobrescritas"));
        e.bytes = serde_json::to_vec(&v).unwrap();
        match Pacote::de_entradas(entradas, &Limites::default()) {
            Err(ErroPacote::ProjetoInvalido { detalhe }) => detalhe,
            outro => panic!("devia ser ProjetoInvalido: {outro:?}"),
        }
    };
    let inexistente = "00000000-0000-0000-0000-0000000fffff";
    assert!(
        mutar(&|c| c["material_caixa"] = serde_json::json!(inexistente))
            .contains("construcao.material_caixa")
    );
    // Uma fita no lugar da chapa (o material 0x0c é fita).
    assert!(
        mutar(&|c| c["material_fundo"] = serde_json::json!("00000000-0000-0000-0000-00000000000c"))
            .contains("construcao.material_fundo")
    );
    assert!(
        mutar(&|c| c["recuo_cima"] = serde_json::json!(-1.0)).contains("construcao.recuo_cima")
    );
    assert!(
        mutar(&|c| c["altura_minima"] = serde_json::json!(0.0))
            .contains("construcao.altura_minima")
    );
    assert!(
        mutar(&|c| c["recuo_frontal"] = serde_json::json!(5000.0))
            .contains("construcao.recuo_frontal")
    );
}

#[test]
#[ignore = "só para gravar o exemplo do ZIP (nunca regrava um existente)"]
fn gravar_exemplo_zip() {
    if std::env::var("GRAVAR_EXEMPLO").as_deref() != Ok("1") {
        return;
    }
    let destino = dados("exemplo-v7.axarq");
    assert!(!destino.exists(), "exemplo-v7.axarq nunca é regravado");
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
    let raiz = dados("v7");
    assert!(
        !raiz.exists(),
        "as entradas da versão 7 nunca são regravadas"
    );
    for e in esperado().para_entradas().unwrap() {
        let caminho = raiz.join(&e.nome);
        fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        fs::write(caminho, &e.bytes).unwrap();
    }
}
