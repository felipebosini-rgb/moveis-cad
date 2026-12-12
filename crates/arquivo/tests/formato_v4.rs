//! O exemplo da versão 4 do formato (vistas nomeadas e pranchas, CAD 2D etapa 6A) continua
//! abrindo, agora **pela cadeia 4 → 5 → 6** (a 4 → 5 é a "conversão do sem fundo, do pistão e da
//! folga de encaixe", que só sobe a versão; a 5 → 6 põe as receitas em `trechos`), é igual ao
//! esperado e faz ida e volta sem perda; a versão 3 abre pela cadeia 3 → 4 → 5 → 6.
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v4/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v4.axarq` (gravados pela etapa 6A e **nunca mais regravados**: o teste do
//! SHA-256 acusa qualquer mudança no `.axarq`). O projeto, já na forma da versão atual (receitas
//! com `trechos`), é o [`projeto_completo_v4`]: o completo da versão 3 mais duas vistas, duas
//! pranchas (carimbo, janelas com vista, uma solta e travada) e o desenho livre de uma vista. O
//! exemplo da versão atual é o de `formato_v6.rs`.
//!
//! Os testes de gravar daqui recusam se o destino já existe.

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use arquivo::conversao::CONVERSOES;
use arquivo::*;
use comum::*;
use modelo::VERSAO_FORMATO;

/// SHA-256 de `exemplo-v4.axarq`. Se mudar, alguém regravou o arquivo (proibido).
const SHA256_DO_EXEMPLO_V4: &str =
    "9406e3a62835f5c220ef8e23314fa08acece2c40cf704f31370c254f2693aff5";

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
        projeto: projeto_completo_v4(),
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
fn exemplo_v4_abre_pela_conversao_e_e_igual_ao_esperado() {
    let entradas = ler_pasta(&dados("v4"));
    // O arquivo é mesmo da versão 4: o manifesto e o projeto gravam 4.
    let manifesto: serde_json::Value = serde_json::from_slice(
        &entradas
            .iter()
            .find(|e| e.nome == "manifesto.json")
            .unwrap()
            .bytes,
    )
    .unwrap();
    assert_eq!(manifesto["versao_formato"], 4);
    let lido =
        Pacote::de_entradas(entradas.clone(), &Limites::default()).expect("o exemplo v4 abre");
    assert_eq!(lido, esperado());
    // Aberto, é um arquivo da versão atual (a cadeia 4 → 5 → 6 do pacote).
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.projeto.meta().versao_formato, VERSAO_FORMATO);

    // Gravar hoje dá os mesmos bytes do exemplo, mudados só no que a cadeia muda: a versão do
    // manifesto e do `meta`, as receitas com `trechos` e a folga de encaixe do padrão (valor
    // padrão ao ler, da versão 5: o projeto de hoje a grava e o JSON da época não a tem). Os
    // desenhos e os recursos saem iguais, byte a byte (no JSON, fora a troca de fim de linha que
    // o git pode fazer ao baixar no Windows): ida e volta sem perda.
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
                let p: serde_json::Value = serde_json::from_slice(&velho.bytes).unwrap();
                let mut hoje: serde_json::Value = serde_json::from_slice(&novo.bytes).unwrap();
                assert!(
                    sem_folga_de_encaixe(&mut hoje) > 0,
                    "o projeto de hoje a grava"
                );
                assert_eq!(hoje, json_v4_para_v6(p));
            }
            _ => assert_eq!(novo.bytes, velho.bytes, "{}", novo.nome),
        }
    }
}

#[test]
fn exemplo_v4_abre_como_documento() {
    let pasta = PastaTemp::nova("v4");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v4")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, projeto_completo_v4());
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
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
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
    assert_eq!(a.projeto, projeto_completo_v4());
    // Versão anterior à atual: o único aviso é o de que a primeira gravação a passa para a atual.
    assert!(
        matches!(
            a.avisos.as_slice(),
            [Aviso::ArquivoDeVersaoAnterior { arquivo: 4, .. }]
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

/// O exemplo v4 tem tudo o que a versão traz: vistas, pranchas, os desenhos de dono vista e
/// prancha, o carimbo e os campos novos da janela, e o desenho da prancha vai numa entrada própria.
#[test]
fn exemplo_v4_tem_o_que_a_versao_traz() {
    let lido = Pacote::de_entradas(ler_pasta(&dados("v4")), &Limites::default()).unwrap();
    assert_eq!(lido.projeto.vistas().len(), 2);
    assert_eq!(lido.projeto.pranchas().len(), 2);
    assert_eq!(lido.projeto.desenhos().len(), 4);
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    let entradas = ler_pasta(&dados("v4"));
    let projeto = entradas.iter().find(|e| e.nome == "projeto.json").unwrap();
    let texto = String::from_utf8(projeto.bytes.clone()).unwrap();
    assert!(texto.contains("\"vistas\""));
    assert!(texto.contains("\"pranchas\""));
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

/// Um programa que só conhece até a versão 3 recusa o arquivo v4 com a versão dele e a do
/// programa, antes de olhar o resto, sem mexer em nada: o arquivo no disco fica como está.
#[test]
fn programa_da_versao_3_recusa_o_arquivo_v4_sem_perda() {
    let bytes = fs::read(dados("exemplo-v4.axarq")).unwrap();
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .unwrap();
    // O programa de antes da versão 4 tinha esta lista de conversões (1 → 2 e 2 → 3) e destino 3.
    let erro =
        Pacote::de_entradas_com_conversoes(entradas, &Limites::default(), 3, &CONVERSOES[..2])
            .unwrap_err();
    match &erro {
        ErroPacote::VersaoMaisNova { arquivo, programa } => {
            assert_eq!((*arquivo, *programa), (4, 3));
        }
        outro => panic!("{outro:?}"),
    }
    let texto = erro.to_string();
    assert!(
        texto.contains("versão 4") && texto.contains("(3)"),
        "{texto}"
    );
    assert!(texto.contains("atualize o programa"), "{texto}");
    assert_eq!(fs::read(dados("exemplo-v4.axarq")).unwrap(), bytes);
}

/// Um arquivo da versão 3 abre como a versão atual pelo `Documento` (cadeia 3 → 4 → 5 → 6), aceita
/// vistas e pranchas novas, e o que se grava depois reabre igual.
#[test]
fn arquivo_v3_abre_como_v5_recebe_prancha_e_regrava_sem_perda() {
    let pasta = PastaTemp::nova("v3-para-v6");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v3.axarq"), &caminho).unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
    assert_eq!(a.projeto, projeto_completo());
    assert_eq!(a.projeto.meta().versao_formato, VERSAO_FORMATO);
    let mut projeto = a.projeto;
    let mut doc = a.documento;
    projeto
        .transacao("prancha", |tx| {
            let v = tx.inserir(modelo::DefinicaoDeVista::nova(
                "Planta",
                modelo::EscalaDaVista::PADRAO,
                modelo::TipoDaVista::Planta {
                    escopo: modelo::EscopoDaVista::Nivel { nivel: None },
                },
            ));
            let pr = tx.criar_prancha(modelo::Prancha::nova(
                "P1",
                1,
                modelo::FormatoDaPrancha::A3_PAISAGEM,
            ))?;
            let d = tx.garantir_desenho_da_prancha(pr)?;
            tx.alterar(d, |d| {
                d.documento.folhas[0]
                    .entidades
                    .push(modelo::Entidade2D::nova(modelo::Forma2D::Janela(
                        modelo::Janela {
                            vista: Some(v),
                            ..modelo::Janela::default()
                        },
                    )));
            })?;
            Ok(())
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
    // O v3 original no disco do teste de dados continua como era.
    let v3 = fs::read(dados("exemplo-v3.axarq")).unwrap();
    assert_eq!(
        hash_sha256(&v3),
        "74e5689b573ec89fea397d99212a582042ac9fece2caddd980f0a8f2f15cab91"
    );
}

/// Escala absurda, folha gigante e nome vazio dentro do arquivo: recusados ao abrir, com o que
/// está errado, sem pânico.
#[test]
fn arquivo_v4_hostil_e_recusado_ao_abrir() {
    let boas = ler_pasta(&dados("v4"));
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
#[ignore = "recusa: o exemplo da versão 4 nunca é regravado"]
fn gravar_exemplo_zip() {
    if std::env::var("GRAVAR_EXEMPLO").as_deref() != Ok("1") {
        return;
    }
    let destino = dados("exemplo-v4.axarq");
    assert!(
        !destino.exists(),
        "exemplo-v4.axarq nunca é regravado; para uma versão nova, grave exemplo-v6.axarq"
    );
    let mut arquivo = fs::File::create(destino).unwrap();
    ConteinerZip
        .escrever(&esperado().para_entradas().unwrap(), &mut arquivo)
        .unwrap();
}

#[test]
#[ignore = "recusa: as entradas da versão 4 nunca são regravadas"]
fn gravar_exemplo() {
    if std::env::var("GRAVAR_EXEMPLO").as_deref() != Ok("1") {
        return;
    }
    let raiz = dados("v4");
    assert!(
        !raiz.exists(),
        "as entradas da versão 4 nunca são regravadas; para a versão 6, grave v6/"
    );
    for e in esperado().para_entradas().unwrap() {
        let caminho = raiz.join(&e.nome);
        fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        fs::write(caminho, &e.bytes).unwrap();
    }
}

/// O1 da revisão do 6A: abrir um arquivo de versão anterior avisa que a primeira gravação o passa
/// para a versão nova (e que ele deixa de abrir nos programas antigos); um arquivo já na versão
/// atual não avisa nada disso. O arquivo não é tocado na abertura.
#[test]
fn abrir_arquivo_de_versao_anterior_avisa_da_primeira_gravacao() {
    for (exemplo, de) in [
        ("exemplo-v14.axarq", 14),
        ("exemplo-v13.axarq", 13),
        ("exemplo-v12.axarq", 12),
        ("exemplo-v5.axarq", 5),
        ("exemplo-v4.axarq", 4),
        ("exemplo-v3.axarq", 3),
        ("exemplo-v2.axarq", 2),
        ("exemplo-v1.axarq", 1),
    ] {
        let pasta = PastaTemp::nova("aviso-versao-anterior");
        let relogio = RelogioFalso::novo();
        let caminho = pasta.caminho("obra.axarq");
        fs::copy(dados(exemplo), &caminho).unwrap();
        let antes = fs::read(&caminho).unwrap();
        let mut cfg = configuracao(&relogio);
        cfg.conteiner = std::sync::Arc::new(ConteinerZip);
        let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
        assert!(
            a.avisos.iter().any(|x| matches!(x,
                Aviso::ArquivoDeVersaoAnterior { arquivo, programa }
                    if *arquivo == de && *programa == VERSAO_FORMATO)),
            "{exemplo}: {:?}",
            a.avisos
        );
        a.documento.fechar().unwrap();
        assert_eq!(fs::read(&caminho).unwrap(), antes, "abrir não grava");
        // Somente leitura: o mesmo aviso.
        let ro = Documento::abrir_somente_leitura(&caminho, cfg).unwrap();
        assert!(
            ro.avisos
                .iter()
                .any(|x| matches!(x, Aviso::ArquivoDeVersaoAnterior { .. }))
        );
    }
    let pasta = PastaTemp::nova("sem-aviso-atual");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("obra.axarq");
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let proj_atual = projeto_completo_v16();
    let mut doc = Documento::novo(&proj_atual, cfg.clone()).unwrap();
    doc.salvar_como(&caminho, &proj_atual).unwrap();
    doc.fechar().unwrap();
    let a = aberto(Documento::abrir(&caminho, cfg).unwrap());
    assert!(
        !a.avisos
            .iter()
            .any(|x| matches!(x, Aviso::ArquivoDeVersaoAnterior { .. }))
    );
}
