//! O exemplo da versão 6 do formato (receita do móvel com trechos) abre pela conversão 6 → 7, é
//! igual ao esperado, faz ida e volta sem perda, e as versões antigas (a 5 em particular) abrem
//! como a versão atual.
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v6/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v6.axarq` (gravado pelo programa de hoje e **nunca mais regravado**). O
//! projeto é o [`projeto_completo_v6`]: o completo da versão 4 (vistas, pranchas, carimbo, desenho
//! livre de uma vista) com um segundo trecho ("B") no móvel que tinha um só.
//!
//! Para gravar (só ao criar o exemplo; recusa se já existe):
//! `GRAVAR_EXEMPLO=1 cargo test -p arquivo --test formato_v6 -- --ignored`.

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use arquivo::conversao::CONVERSOES;
use arquivo::*;
use comum::*;
use modelo::VERSAO_FORMATO;

/// SHA-256 de `exemplo-v6.axarq`. Se mudar, alguém regravou o arquivo (proibido).
const SHA256_DO_EXEMPLO_V6: &str =
    "3a3a7bc07a2a1f018bdf268ac141e9fc9655f2deffb233618163e1fd9a0f76c8";

/// SHA-256 de `exemplo-v5.axarq` (fixo desde a versão 6).
const SHA256_DO_EXEMPLO_V5: &str =
    "7a4c533e97b37a784014c15bc09d3375af8b04defa7a20f0462da69b5607b255";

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
        projeto: projeto_completo_v6(),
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
fn exemplo_v6_abre_pela_conversao_e_e_igual_ao_esperado() {
    let entradas = ler_pasta(&dados("v6"));
    // O arquivo é mesmo da versão 6: o manifesto e o projeto gravam 6.
    let manifesto: serde_json::Value = serde_json::from_slice(
        &entradas
            .iter()
            .find(|e| e.nome == "manifesto.json")
            .unwrap()
            .bytes,
    )
    .unwrap();
    assert_eq!(manifesto["versao_formato"], 6);
    let lido =
        Pacote::de_entradas(entradas.clone(), &Limites::default()).expect("o exemplo v6 abre");
    assert_eq!(lido, esperado());
    // Aberto, é um arquivo da versão atual (a conversão 6 → 7 do pacote).
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.projeto.meta().versao_formato, VERSAO_FORMATO);

    // Gravar hoje dá os mesmos bytes do exemplo, mudados só no que a conversão muda: a versão do
    // manifesto e do `meta` (a 6 → 7 não muda mais nada). No JSON, fora a troca de fim de linha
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
                let p = projeto_ate_a_atual(6, serde_json::from_slice(&velho.bytes).unwrap());
                let hoje: serde_json::Value = serde_json::from_slice(&novo.bytes).unwrap();
                assert_eq!(hoje, p);
            }
            _ => assert_eq!(novo.bytes, velho.bytes, "{}", novo.nome),
        }
    }
}

#[test]
fn exemplo_v6_abre_como_documento() {
    let pasta = PastaTemp::nova("v6");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v6")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, projeto_completo_v6());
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
fn exemplo_v6_axarq_nao_foi_regravado() {
    let bytes = fs::read(dados("exemplo-v6.axarq")).expect("o exemplo da versão 6 existe");
    assert_eq!(hash_sha256(&bytes), SHA256_DO_EXEMPLO_V6);
}

#[test]
fn exemplo_v6_axarq_e_um_zip_real_que_abre_e_e_igual_ao_esperado() {
    let bytes = fs::read(dados("exemplo-v6.axarq")).expect("o exemplo da versão 6 existe");
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v6 abre");
    let nomes: Vec<&str> = entradas.iter().map(|e| e.nome.as_str()).collect();
    let esperadas = esperado().para_entradas().unwrap();
    let nomes_esperados: Vec<&str> = esperadas.iter().map(|e| e.nome.as_str()).collect();
    assert_eq!(nomes, nomes_esperados);
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v6 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.miniatura.as_deref(), Some(MINIATURA));
}

#[test]
fn exemplo_v6_axarq_abre_como_documento_e_regrava() {
    let pasta = PastaTemp::nova("v6-zip");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v6.axarq"), &caminho).unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
    assert_eq!(a.projeto, projeto_completo_v6());
    // Versão anterior à atual: o único aviso é o de que a primeira gravação a passa para a atual.
    assert!(
        matches!(
            a.avisos.as_slice(),
            [Aviso::ArquivoDeVersaoAnterior { arquivo: 6, .. }]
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

/// O exemplo v6 tem tudo o que a versão traz: receita com `trechos` (um móvel com dois), as vistas
/// e pranchas da versão 4 e o desenho da prancha numa entrada própria. Receita sem `caixa`,
/// `interior` e `frentes` soltos: eles vivem dentro de cada trecho.
#[test]
fn exemplo_v6_tem_o_que_a_versao_traz() {
    let lido = Pacote::de_entradas(ler_pasta(&dados("v6")), &Limites::default()).unwrap();
    assert_eq!(lido.projeto.vistas().len(), 2);
    assert_eq!(lido.projeto.pranchas().len(), 2);
    assert_eq!(lido.projeto.desenhos().len(), 4);
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    let entradas = ler_pasta(&dados("v6"));
    let projeto = entradas.iter().find(|e| e.nome == "projeto.json").unwrap();
    let texto = String::from_utf8(projeto.bytes.clone()).unwrap();
    assert!(texto.contains("\"vistas\""));
    assert!(texto.contains("\"pranchas\""));
    assert!(texto.contains("\"trechos\""));
    let json: serde_json::Value = serde_json::from_str(&texto).unwrap();
    let receita = &json["moveis"]["00000000-0000-0000-0000-000000000078"]["receita"];
    assert_eq!(receita["trechos"].as_array().unwrap().len(), 2);
    assert!(receita.get("caixa").is_none() && receita.get("interior").is_none());
    // O que a versão 5 acrescentou segue no v6: balcão sem fundo, pistão numa frente de trecho e
    // a folga de encaixe de 8 mm.
    assert!(texto.contains("\"sem_fundo\""));
    let moveis = json["moveis"].as_object().unwrap();
    assert!(
        moveis
            .values()
            .any(|m| m["receita"]["padrao"]["fundo"]["tipo"] == "sem_fundo")
    );
    assert!(
        moveis
            .values()
            .any(|m| m["receita"]["padrao"]["folga_de_encaixe"] == 8.0)
    );
    assert!(
        moveis
            .values()
            .any(|m| m["receita"]["trechos"].as_array().is_some_and(|ts| ts
                .iter()
                .flat_map(|t| t["frentes"].as_array().unwrap())
                .any(|f| f.get("pistao").is_some_and(|v| !v.is_null()))))
    );
    assert!(
        !texto.contains("\"desenhos\""),
        "os desenhos ficam em entradas próprias"
    );
    let janelas: String = entradas
        .iter()
        .filter(|e| e.nome.starts_with("desenhos/"))
        .map(|e| String::from_utf8(e.bytes.clone()).unwrap())
        .collect();
    assert!(janelas.contains("\"travada\": true"));
    assert!(janelas.contains("\"tipo\": \"prancha\""));
    assert!(janelas.contains("\"tipo\": \"vista\""));
}

/// Um programa que só conhece até a versão 5 recusa o arquivo v6 com a versão dele e a do
/// programa, antes de olhar o resto, sem mexer em nada: o arquivo no disco fica como está.
#[test]
fn programa_da_versao_5_recusa_o_arquivo_v6_sem_perda() {
    let bytes = fs::read(dados("exemplo-v6.axarq")).unwrap();
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .unwrap();
    // O programa de antes da versão 6 tinha esta lista de conversões (1 → 2, 2 → 3, 3 → 4 e
    // 4 → 5) e destino 5.
    let erro =
        Pacote::de_entradas_com_conversoes(entradas, &Limites::default(), 5, &CONVERSOES[..4])
            .unwrap_err();
    match &erro {
        ErroPacote::VersaoMaisNova { arquivo, programa } => {
            assert_eq!((*arquivo, *programa), (6, 5));
        }
        outro => panic!("{outro:?}"),
    }
    let texto = erro.to_string();
    assert!(
        texto.contains("versão 6") && texto.contains("(5)"),
        "{texto}"
    );
    assert!(texto.contains("atualize o programa"), "{texto}");
    assert_eq!(fs::read(dados("exemplo-v6.axarq")).unwrap(), bytes);
}

/// Um arquivo gravado por uma versão mais nova que a deste programa (aqui a 10) é recusado com o
/// aviso de versão mais nova, antes de tentar ler o resto.
#[test]
fn versao_futura_e_recusada_com_o_aviso_de_versao_mais_nova() {
    let futura = modelo::VERSAO_FORMATO + 1;
    let mut entradas = ler_pasta(&dados("v6"));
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

/// A cadeia inteira, de cada versão antiga real até a atual: o arquivo abre como versão 8 pelo
/// `Documento`, regrava como versão 8 e reabre igual.
#[test]
fn cada_versao_antiga_abre_e_regrava_como_v8() {
    // Versões sem `exemplo-vN.axarq` na pasta de dados: a fila D4 a D7 (17, 18 e 19) não foi
    // congelada em exemplo. Qualquer outra versão precisa ter o exemplo, e se faltar o teste
    // falha (B9: antes o teste pulava em silêncio).
    const VERSOES_SEM_EXEMPLO: [u32; 3] = [17, 18, 19];
    for versao in 1..VERSAO_FORMATO {
        let origem = dados(&format!("exemplo-v{versao}.axarq"));
        if VERSOES_SEM_EXEMPLO.contains(&versao) {
            assert!(
                !origem.exists(),
                "exemplo-v{versao} apareceu: tire a versão de VERSOES_SEM_EXEMPLO"
            );
            continue;
        }
        assert!(
            origem.exists(),
            "falta o exemplo-v{versao}.axarq na pasta de dados"
        );
        let pasta = PastaTemp::nova(&format!("cadeia-v{versao}"));
        let relogio = RelogioFalso::novo();
        let caminho = pasta.caminho("exemplo.axarq");
        fs::copy(&origem, &caminho).unwrap();
        let mut cfg = configuracao(&relogio);
        cfg.conteiner = std::sync::Arc::new(ConteinerZip);
        let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
        assert_eq!(a.projeto.meta().versao_formato, VERSAO_FORMATO, "v{versao}");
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
        assert_eq!(relido.manifesto.versao_formato, VERSAO_FORMATO, "v{versao}");
        assert_eq!(relido.projeto, a.projeto, "v{versao}");
    }
}

/// Um arquivo da versão 5 abre como a versão atual pelo `Documento`, aceita um trecho novo na receita, e
/// o que se grava depois reabre igual.
#[test]
fn arquivo_v5_abre_como_v6_recebe_trecho_e_regrava_sem_perda() {
    let pasta = PastaTemp::nova("v5-para-v6");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v5.axarq"), &caminho).unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
    assert_eq!(a.projeto, projeto_completo_v5());
    assert_eq!(a.projeto.meta().versao_formato, VERSAO_FORMATO);
    let movel: modelo::Id<modelo::Movel> = modelo::Id::de_uuid(modelo::Uuid::from_u128(0x78));
    let mut projeto = a.projeto;
    let mut doc = a.documento;
    projeto
        .transacao("segundo trecho", |tx| {
            tx.alterar(movel, |m| {
                let r = m.receita.as_mut().expect("o móvel 0x78 tem receita");
                assert_eq!(r.trechos.len(), 1);
                let mut trecho = r.trechos[0].clone();
                trecho.interior = modelo::Vao {
                    no: r.proximo_no,
                    conteudo: modelo::Conteudo::Livre(Vec::new()),
                };
                trecho.frentes.clear();
                r.proximo_no += 1;
                r.trechos.push(trecho);
                r.cantos.push(modelo::Canto {
                    virada: modelo::Lado::Direita,
                    passa: modelo::Passa::Primeiro,
                    tipo: modelo::TipoDeCanto::Cego,
                    regua: modelo::Medida::ZERO,
                });
            })
        })
        .unwrap();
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
    assert_eq!(relido.recursos, esperado().recursos);
    // O v5 original dos dados de teste continua como era.
    let v5 = fs::read(dados("exemplo-v5.axarq")).unwrap();
    assert_eq!(hash_sha256(&v5), SHA256_DO_EXEMPLO_V5);
}

/// Receita malformada no arquivo v5 (sem `caixa`): a conversão 5 → 6 falha dizendo qual móvel, e o
/// arquivo no disco não é mexido.
#[test]
fn arquivo_v5_com_receita_malformada_falha_ao_converter_sem_mexer() {
    let pasta = PastaTemp::nova("v5-malformado");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("estragado.axarq");
    let mut entradas = ler_pasta(&dados("v5"));
    let e = entradas
        .iter_mut()
        .find(|e| e.nome == "projeto.json")
        .unwrap();
    let mut v: serde_json::Value = serde_json::from_slice(&e.bytes).unwrap();
    v["moveis"]["00000000-0000-0000-0000-000000000078"]["receita"]
        .as_object_mut()
        .unwrap()
        .remove("caixa")
        .expect("a receita v5 tinha caixa");
    e.bytes = serde_json::to_vec(&v).unwrap();
    // Pelo pacote: erro de conversão 5 → 6 com o móvel no texto.
    match Pacote::de_entradas(entradas.clone(), &Limites::default()) {
        Err(ErroPacote::ConversaoFalhou { de: 5, motivo }) => {
            assert!(
                motivo.contains("00000000-0000-0000-0000-000000000078"),
                "{motivo}"
            );
            assert!(motivo.contains("caixa"), "{motivo}");
        }
        outro => panic!("{outro:?}"),
    }
    // Pelo documento: não abre, e o arquivo fica byte a byte como estava.
    let bytes = em_bytes(&entradas);
    fs::write(&caminho, &bytes).unwrap();
    assert!(Documento::abrir(&caminho, configuracao(&relogio)).is_err());
    assert_eq!(fs::read(&caminho).unwrap(), bytes);
}

/// Receita sem trecho, ou com trechos demais, dentro de um arquivo v6: recusada ao abrir.
#[test]
fn arquivo_v6_com_receita_sem_trecho_e_recusado_ao_abrir() {
    let mut entradas = ler_pasta(&dados("v6"));
    let e = entradas
        .iter_mut()
        .find(|e| e.nome == "projeto.json")
        .unwrap();
    let mut v: serde_json::Value = serde_json::from_slice(&e.bytes).unwrap();
    v["moveis"]["00000000-0000-0000-0000-000000000078"]["receita"]["trechos"] =
        serde_json::json!([]);
    e.bytes = serde_json::to_vec(&v).unwrap();
    match Pacote::de_entradas(entradas, &Limites::default()) {
        Err(ErroPacote::ProjetoInvalido { detalhe }) => {
            assert!(detalhe.contains("trecho"), "{detalhe}");
        }
        outro => panic!("devia ser ProjetoInvalido: {outro:?}"),
    }
}

/// Escala absurda, folha gigante e nome vazio dentro do arquivo: recusados ao abrir, com o que
/// está errado, sem pânico.
#[test]
fn arquivo_v6_hostil_e_recusado_ao_abrir() {
    let boas = ler_pasta(&dados("v6"));
    Pacote::de_entradas(boas.clone(), &Limites::default()).expect("a base abre");
    let mutar = |f: &dyn Fn(&mut serde_json::Value)| -> String {
        let mut entradas = boas.clone();
        let e = entradas
            .iter_mut()
            .find(|e| e.nome == "projeto.json")
            .unwrap();
        let mut v: serde_json::Value = serde_json::from_slice(&e.bytes).unwrap();
        f(&mut v);
        e.bytes = serde_json::to_vec(&v).unwrap();
        match Pacote::de_entradas(entradas, &Limites::default()) {
            Err(ErroPacote::ProjetoInvalido { detalhe }) => detalhe,
            outro => panic!("devia ser ProjetoInvalido: {outro:?}"),
        }
    };
    let vista = "00000000-0000-0000-0000-000000000400";
    let prancha = "00000000-0000-0000-0000-000000000411";
    assert!(mutar(&|v| v["vistas"][vista]["escala"] = serde_json::json!(0)).contains("escala"));
    assert!(
        mutar(&|v| v["vistas"][vista]["escala"] = serde_json::json!(4_000_000_000_u64))
            .contains("escala")
    );
    assert!(mutar(&|v| v["vistas"][vista]["nome"] = serde_json::json!("  ")).contains("vazio"));
    assert!(
        mutar(&|v| v["pranchas"][prancha]["formato"]["largura"] = serde_json::json!(1e9))
            .contains("formato.largura")
    );
    assert!(mutar(&|v| v["pranchas"][prancha]["numero"] = serde_json::json!(1)).contains("numero"));
}

#[test]
#[ignore = "só para gravar o exemplo do ZIP (nunca regrava um existente)"]
fn gravar_exemplo_zip() {
    if std::env::var("GRAVAR_EXEMPLO").as_deref() != Ok("1") {
        return;
    }
    let destino = dados("exemplo-v6.axarq");
    assert!(!destino.exists(), "exemplo-v6.axarq nunca é regravado");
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
    let raiz = dados("v6");
    assert!(
        !raiz.exists(),
        "as entradas da versão 6 nunca são regravadas"
    );
    for e in esperado().para_entradas().unwrap() {
        let caminho = raiz.join(&e.nome);
        fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        fs::write(caminho, &e.bytes).unwrap();
    }
}
