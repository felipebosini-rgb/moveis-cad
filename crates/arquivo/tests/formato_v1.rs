//! O exemplo da versão 1 do formato continua abrindo, agora **pela cadeia de conversões
//! 1 → 2 → 3 → 4 → 5 → 6** (objetos de construção do Modo Arquitetura, o `documento` do desenho 2D,
//! as tabelas de vistas e de pranchas e, por fim, só a versão do sem fundo, do pistão e da folga
//! de encaixe).
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v1/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v1.axarq` (gravado pela etapa 2 e **nunca mais regravado**: é a prova
//! de que o que o programa gravou na versão 1 continua abrindo). Os recursos de exemplo têm o
//! conteúdo `test` e `test2`, cujo SHA-256 é o `hash` gravado na tabela `recursos`.
//!
//! Nada aqui grava os arquivos da versão 1: eles são históricos (o teste do SHA-256 abaixo
//! acusa qualquer mudança no `.axarq`). O exemplo da versão 2 está em `formato_v2.rs` e o da
//! versão atual em `formato_v3.rs`.

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use arquivo::conversao::{CONVERSOES, DadosJson, converter_em_cadeia};
use arquivo::*;
use comum::*;
use modelo::{Documento2D, Fase, Id, Projeto, VERSAO_FORMATO};
use serde_json::{Value, json};

/// SHA-256 de `exemplo-v1.axarq`. Se mudar, alguém regravou o arquivo (proibido).
const SHA256_DO_EXEMPLO_V1: &str =
    "bc21670ff34d04edfeacddcfa9d9e023dc0332d4b0b477183d8f4fb15eb8ea91";

/// PNG de 1×1 pixel.
const MINIATURA: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// O projeto do exemplo v1 como ele sai da cadeia, montado à mão a partir do JSON da época
/// (sem usar o código de conversão do pacote):
///
/// - 1 → 2: sem nenhum objeto de construção (tabelas vazias), com as paredes e aberturas na
///   fase existente e os ambientes sem nível;
/// - 2 → 3: em cada desenho, `documento` no lugar de `conteudo` (ver `projeto_v2_json_para_v6`);
/// - 3 → 4: as tabelas `vistas` e `pranchas`, vazias, e 4 → 5: só a versão (feitas no mesmo
///   ponto); 5 → 6: as receitas com `trechos`.
fn projeto_convertido() -> Projeto {
    let mut v = projeto_completo_v1_json();
    for tabela in ["niveis", "comodos", "pisos", "forros"] {
        v[tabela] = json!({});
    }
    for tabela in ["paredes", "aberturas"] {
        for o in v[tabela].as_object_mut().unwrap().values_mut() {
            o["fase"] = json!("existente");
        }
    }
    for o in v["ambientes"].as_object_mut().unwrap().values_mut() {
        o["nivel"] = Value::Null;
    }
    projeto_v2_json_para_v6(v)
}

/// O pacote que o exemplo da versão 1 vira ao abrir (já na versão atual).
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
        projeto: projeto_convertido(),
        miniatura: Some(MINIATURA.to_vec()),
        recursos,
        recursos_corrompidos: Vec::new(),
        laudos: std::collections::BTreeMap::new(),
    }
}

fn id_do_desenho(n: u128) -> Id<modelo::Desenho2D> {
    Id::de_uuid(modelo::Uuid::from_u128(n))
}

/// O que o exemplo tem de novo depois de convertido, conferido objeto a objeto (sem usar o
/// `projeto_convertido`).
fn conferir_convertido(p: &Projeto) {
    assert!(p.niveis().is_empty());
    assert!(p.comodos().is_empty());
    assert!(p.pisos().is_empty());
    assert!(p.forros().is_empty());
    assert_eq!(p.paredes().len(), 3);
    assert_eq!(p.aberturas().len(), 3);
    assert_eq!(p.ambientes().len(), 1);
    assert!(p.paredes().iter().all(|(_, x)| x.fase == Fase::Existente));
    assert!(p.aberturas().iter().all(|(_, x)| x.fase == Fase::Existente));
    assert!(p.ambientes().iter().all(|(_, x)| x.nivel.is_none()));
    // O desenho 2D (conversão 2 → 3): nada se perdeu. O texto reservado do desenho "Folha A3"
    // está em `legado_texto`, e o da planta (vazio) virou documento vazio.
    assert_eq!(p.desenhos().len(), 2);
    let folha = p.desenhos().obter(id_do_desenho(0x47)).unwrap();
    assert_eq!(folha.nome, "Folha A3");
    assert_eq!(
        folha.documento.legado_texto.as_deref(),
        Some("{\"reservado\":true}")
    );
    let mut vazio = Documento2D::novo();
    vazio.legado_texto = folha.documento.legado_texto.clone();
    assert_eq!(folha.documento, vazio);
    let planta = p.desenhos().obter(id_do_desenho(0x46)).unwrap();
    assert_eq!(planta.nome, "Planta da cozinha");
    assert_eq!(planta.documento, Documento2D::novo());
    assert_eq!(planta.documento.legado_texto, None);
    p.validar().unwrap();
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
fn exemplo_v1_axarq_nao_foi_regravado() {
    let bytes = fs::read(dados("exemplo-v1.axarq")).expect("o exemplo da versão 1 existe");
    assert_eq!(hash_sha256(&bytes), SHA256_DO_EXEMPLO_V1);
}

#[test]
fn exemplo_v1_abre_pela_conversao_e_e_igual_ao_esperado() {
    let entradas = ler_pasta(&dados("v1"));
    // O arquivo é mesmo da versão 1: o manifesto grava 1 e o projeto não tem as tabelas
    // novas (a conversão é que as acrescenta).
    let manifesto: serde_json::Value = serde_json::from_slice(
        &entradas
            .iter()
            .find(|e| e.nome == "manifesto.json")
            .unwrap()
            .bytes,
    )
    .unwrap();
    assert_eq!(manifesto["versao_formato"], 1);
    let projeto: serde_json::Value = serde_json::from_slice(
        &entradas
            .iter()
            .find(|e| e.nome == "projeto.json")
            .unwrap()
            .bytes,
    )
    .unwrap();
    assert!(projeto.get("niveis").is_none());
    assert!(
        projeto["paredes"]
            .as_object()
            .unwrap()
            .values()
            .all(|p| p.get("fase").is_none())
    );

    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v1 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    conferir_convertido(&lido.projeto);

    // Gravar de novo produz a versão atual, que abre sem conversão e dá o mesmo projeto.
    let regravado = lido.para_entradas().unwrap();
    let manifesto: serde_json::Value = serde_json::from_slice(
        &regravado
            .iter()
            .find(|e| e.nome == "manifesto.json")
            .unwrap()
            .bytes,
    )
    .unwrap();
    assert_eq!(manifesto["versao_formato"], VERSAO_FORMATO);
    let relido =
        Pacote::de_entradas_com_conversoes(regravado, &Limites::default(), VERSAO_FORMATO, &[])
            .expect("a versão atual não precisa de conversão");
    assert_eq!(relido, lido);
}

#[test]
fn exemplo_v1_abre_como_documento() {
    let pasta = PastaTemp::nova("v1");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v1")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, projeto_convertido());
    conferir_convertido(&a.projeto);
    assert_eq!(a.documento.id_projeto(), manifesto_fixo().id_projeto);
    assert_eq!(
        a.documento.id_gravacao(),
        Some(manifesto_fixo().id_gravacao)
    );
    assert_eq!(a.documento.miniatura(), Some(MINIATURA));
    assert_eq!(a.documento.recursos(), &esperado().recursos);
    // E grava de volta (agora na versão atual) com os mesmos recursos e miniatura.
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
    assert_eq!(relido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(relido.projeto, esperado().projeto);
    assert_eq!(relido.miniatura, esperado().miniatura);
    assert_eq!(relido.recursos, esperado().recursos);
}

#[test]
fn exemplo_v1_axarq_e_um_zip_real_que_abre_pela_conversao() {
    let bytes = fs::read(dados("exemplo-v1.axarq")).expect("o exemplo da versão 1 existe");
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v1 abre");
    let nomes: Vec<&str> = entradas.iter().map(|e| e.nome.as_str()).collect();
    let esperadas = esperado().para_entradas().unwrap();
    let nomes_esperados: Vec<&str> = esperadas.iter().map(|e| e.nome.as_str()).collect();
    assert_eq!(nomes, nomes_esperados);
    let manifesto: serde_json::Value = serde_json::from_slice(
        &entradas
            .iter()
            .find(|e| e.nome == "manifesto.json")
            .unwrap()
            .bytes,
    )
    .unwrap();
    assert_eq!(manifesto["versao_formato"], 1, "o arquivo é da versão 1");
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v1 abre");
    assert_eq!(lido, esperado());
    assert_eq!(
        lido.manifesto.versao_formato, VERSAO_FORMATO,
        "já convertido"
    );
    conferir_convertido(&lido.projeto);
    assert_eq!(lido.miniatura.as_deref(), Some(MINIATURA));
}

#[test]
fn exemplo_v1_axarq_abre_como_documento_e_regrava_na_versao_atual() {
    let pasta = PastaTemp::nova("v1-zip");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v1.axarq"), &caminho).unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
    assert_eq!(a.projeto, projeto_convertido());
    conferir_convertido(&a.projeto);
    // Arquivo de versão anterior: o único aviso é o de que o programa o regrava na versão atual.
    assert!(
        matches!(
            a.avisos.as_slice(),
            [Aviso::ArquivoDeVersaoAnterior { arquivo: 1, .. }]
        ),
        "{:?}",
        a.avisos
    );
    assert_eq!(a.documento.id_projeto(), manifesto_fixo().id_projeto);
    assert_eq!(a.documento.recursos(), &esperado().recursos);
    // Regravado pelo programa de hoje, é o mesmo projeto, com os mesmos recursos, na
    // versão atual.
    let mut doc = a.documento;
    doc.salvar(&a.projeto).unwrap();
    doc.fechar().unwrap();
    let bytes = fs::read(&caminho).unwrap();
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .unwrap();
    let manifesto: serde_json::Value = serde_json::from_slice(
        &entradas
            .iter()
            .find(|e| e.nome == "manifesto.json")
            .unwrap()
            .bytes,
    )
    .unwrap();
    assert_eq!(manifesto["versao_formato"], VERSAO_FORMATO);
    let relido = Pacote::de_entradas(entradas, &Limites::default()).unwrap();
    assert_eq!(relido.projeto, esperado().projeto);
    assert_eq!(relido.recursos, esperado().recursos);
    assert_eq!(relido.miniatura, esperado().miniatura);
}

/// As entradas JSON do exemplo v1, como as conversões as veem.
fn dados_do_exemplo_v1() -> DadosJson {
    let entradas = ler_pasta(&dados("v1"));
    let json_de = |nome: &str| -> Value {
        serde_json::from_slice(&entradas.iter().find(|e| e.nome == nome).unwrap().bytes).unwrap()
    };
    let mut desenhos = serde_json::Map::new();
    for e in entradas.iter().filter(|e| e.nome.starts_with("desenhos/")) {
        let id = e
            .nome
            .trim_start_matches("desenhos/")
            .trim_end_matches(".json");
        desenhos.insert(id.to_owned(), serde_json::from_slice(&e.bytes).unwrap());
    }
    DadosJson {
        manifesto: json_de("manifesto.json"),
        projeto: json_de("projeto.json"),
        desenhos,
    }
}

/// A cadeia passo a passo sobre o JSON do exemplo: depois da 1 → 2 o desenho ainda tem
/// `conteudo` (e já há objetos de construção); depois da 2 → 3 ele tem `documento`; depois da
/// 3 → 4 há as tabelas de vistas e de pranchas; a 4 → 5 só sobe a versão; depois da 5 → 6 as
/// receitas têm `trechos`.
#[test]
fn cadeia_do_exemplo_v1_passa_pelas_versoes_2_3_e_4_e_chega_na_8() {
    let mut dados = dados_do_exemplo_v1();
    assert_eq!(dados.manifesto["versao_formato"], 1);

    converter_em_cadeia(&mut dados, 1, 2, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 2);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 2);
    assert!(dados.projeto["niveis"].is_object());
    assert!(dados.desenhos.values().all(|d| d.get("conteudo").is_some()));
    assert!(
        dados
            .desenhos
            .values()
            .all(|d| d.get("documento").is_none())
    );

    converter_em_cadeia(&mut dados, 2, 3, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 3);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 3);
    assert!(dados.desenhos.values().all(|d| d.get("conteudo").is_none()));
    let folha = &dados.desenhos["00000000-0000-0000-0000-000000000047"];
    assert_eq!(
        folha["documento"],
        json!({"legado_texto": "{\"reservado\":true}"})
    );
    let planta = &dados.desenhos["00000000-0000-0000-0000-000000000046"];
    assert_eq!(planta["documento"], json!({}));

    assert!(dados.projeto.get("vistas").is_none());
    converter_em_cadeia(&mut dados, 3, 4, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 4);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 4);
    assert_eq!(dados.projeto["vistas"], json!({}));
    assert_eq!(dados.projeto["pranchas"], json!({}));

    // A 4 → 5 (a conversão do sem fundo, do pistão e da folga de encaixe) só sobe a versão.
    let antes_da_5 = dados.clone();
    converter_em_cadeia(&mut dados, 4, 5, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 5);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 5);
    assert_eq!(dados.desenhos, antes_da_5.desenhos);
    assert_eq!(dados.projeto["vistas"], antes_da_5.projeto["vistas"]);

    // A 5 → 6 (receita com trechos) move `caixa`, `interior` e `frentes` para `trechos`.
    assert!(
        dados.projeto["moveis"]
            .as_object()
            .unwrap()
            .values()
            .all(|m| m["receita"].is_null() || m["receita"].get("caixa").is_some())
    );
    converter_em_cadeia(&mut dados, 5, 6, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 6);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 6);
    // A 6 → 7 (as medidas do gaveteiro) só sobe a versão.
    converter_em_cadeia(&mut dados, 6, 7, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 7);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 7);
    // A 7 → 8 (a porta de correr com trilho) também só sobe a versão.
    converter_em_cadeia(&mut dados, 7, 8, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 8);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 8);
    assert!(
        dados.projeto["moveis"]
            .as_object()
            .unwrap()
            .values()
            .all(|m| m["receita"].is_null() || m["receita"].get("trechos").is_some())
    );
    // A 8 → 9 (os cantos entre trechos) sobe a versão e acrescenta o canto padrão dos móveis de
    // mais de um trecho.
    converter_em_cadeia(&mut dados, 8, 9, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 9);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 9);
    // A 9 → 10 (a régua do canto de fábrica) só sobe a versão: a régua ganha o valor de
    // fábrica pelo padrão do campo, não pela conversão.
    converter_em_cadeia(&mut dados, 9, 10, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 10);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 10);
    // A 10 → 11 (o reforço de canto e o canto aberto) também só sobe a versão.
    converter_em_cadeia(&mut dados, 10, 11, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 11);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 11);
    // A 11 → 12 (a porta de canto e a ferragem de canto) também só sobe a versão.
    converter_em_cadeia(&mut dados, 11, 12, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 12);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 12);
    // A 12 → 13 (o cabideiro no vão) também só sobe a versão.
    converter_em_cadeia(&mut dados, 12, 13, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 13);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 13);
    // A 13 → 14 (o tamponamento) também só sobe a versão.
    converter_em_cadeia(&mut dados, 13, 14, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 14);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 14);
    // A 14 → 15 (o canto diagonal e a fita do recorte) também só sobe a versão.
    converter_em_cadeia(&mut dados, 14, 15, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 15);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 15);
    // A 15 → 16 (o arremate) também só sobe a versão.
    converter_em_cadeia(&mut dados, 15, 16, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 16);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 16);
    // A 16 → 17 (laje, cobertura, escada/rampa e pavimentos — D4).
    converter_em_cadeia(&mut dados, 16, 17, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 17);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 17);
    // A 17 → 18 (pontos, detalhe da esquadria e NBR 5444 — D5).
    converter_em_cadeia(&mut dados, 17, 18, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 18);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 18);
    // A 18 → 19 (vistas Fachada/Cobertura/Situação e caderno automático — D7).
    converter_em_cadeia(&mut dados, 18, 19, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 19);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 19);
    // A 19 → 20 (quarentena e laudos — Q4).
    converter_em_cadeia(&mut dados, 19, 20, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 20);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 20);
    // A 20 → 21 (vistas de forro e de paginação de piso, B5): só sobe a versão.
    converter_em_cadeia(&mut dados, 20, 21, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 21);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 21);
    // A 21 → 22 (corte do prédio inteiro, D7): só sobe a versão.
    converter_em_cadeia(&mut dados, 21, 22, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 22);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 22);
    // A 22 → 23 (modelo livre, etapa 1B): só sobe a versão.
    converter_em_cadeia(&mut dados, 22, 23, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 23);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 23);
    // A 23 → 24 (crédito do objeto do acervo): só sobe a versão.
    converter_em_cadeia(&mut dados, 23, 24, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 24);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 24);
    // A 24 → 25 (medidas travadas do cômodo): só sobe a versão.
    converter_em_cadeia(&mut dados, 24, 25, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 25);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 25);
    // A 25 → 26 (vista de detalhamento de marcenaria e cota a chapa): só sobe a versão.
    converter_em_cadeia(&mut dados, 25, 26, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 26);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 26);
    // A 26 → 27 (impressão digital do arquivo recebido): só sobe a versão.
    converter_em_cadeia(&mut dados, 26, 27, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 27);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 27);
    // A 27 → 28 (pintura do modelo livre): só sobe a versão.
    converter_em_cadeia(&mut dados, 27, 28, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 28);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 28);
    // A 28 → 29 (caminho da tubulação e registros): só sobe a versão.
    converter_em_cadeia(&mut dados, 28, 29, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 29);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 29);
    // A 29 → 30 (quadro, potência, letras, eletrodutos e a opção de dados e TV): só sobe a versão.
    converter_em_cadeia(&mut dados, 29, 30, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 30);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 30);
    // A 30 → 31 (ponte com o arquiteto e índice de blocos): só sobe a versão.
    converter_em_cadeia(&mut dados, 30, 31, CONVERSOES).unwrap();
    assert_eq!(dados.manifesto["versao_formato"], 31);
    assert_eq!(dados.projeto["meta"]["versao_formato"], 31);

    // De uma vez só dá o mesmo resultado.
    let mut de_uma_vez = dados_do_exemplo_v1();
    converter_em_cadeia(&mut de_uma_vez, 1, VERSAO_FORMATO, CONVERSOES).unwrap();
    assert_eq!(de_uma_vez, dados);

    // E o que a cadeia produz é o que o modelo lê e o teste monta à mão.
    let mut projeto = de_uma_vez.projeto;
    projeto["desenhos"] = Value::Object(de_uma_vez.desenhos);
    let lido: Projeto = serde_json::from_value(projeto).unwrap();
    assert_eq!(lido, projeto_convertido());
}
