//! O exemplo da versão 1 do formato continua abrindo: o programa converte para a versão 2
//! (o desenho 2D troca o texto opaco `conteudo` pelo `documento`) sem perder dado.
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v1/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v1.axarq` (gravado pela etapa 2 do arquivo e **nunca mais regravado**:
//! é a prova de que o que o programa gravou na versão 1 continua abrindo). Nenhum teste grava
//! nesses arquivos; o teste do SHA-256 abaixo acusa qualquer mudança neles.

mod comum;

use std::fs;
use std::path::Path;

use arquivo::conversao::{CONVERSOES, DadosJson, converter_em_cadeia, de_1_para_2};
use arquivo::*;
use comum::*;
use modelo::{Documento2D, Id, Projeto, VERSAO_FORMATO};
use serde_json::{Value, json};

/// SHA-256 de `exemplo-v1.axarq`. Se mudar, alguém regravou o arquivo (proibido).
const SHA256_DO_EXEMPLO_V1: &str =
    "bc21670ff34d04edfeacddcfa9d9e023dc0332d4b0b477183d8f4fb15eb8ea91";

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

/// O projeto do exemplo v1 como deve ficar depois de convertido, montado à mão a partir do
/// JSON da época: versão 2 no `meta` e, em cada desenho, `documento` no lugar de `conteudo`.
fn projeto_esperado_depois_de_convertido() -> Projeto {
    let mut v = projeto_completo_v1_json();
    v["meta"]["versao_formato"] = json!(2);
    for (_, desenho) in v["desenhos"].as_object_mut().unwrap() {
        let objeto = desenho.as_object_mut().unwrap();
        let conteudo = objeto.remove("conteudo").unwrap();
        objeto.insert(
            "documento".into(),
            if conteudo == "" {
                json!({})
            } else {
                json!({ "legado_v1": conteudo })
            },
        );
    }
    serde_json::from_value(v).expect("o projeto convertido à mão abre")
}

fn id_do_desenho(n: u128) -> Id<modelo::Desenho2D> {
    Id::de_uuid(modelo::Uuid::from_u128(n))
}

#[test]
fn exemplo_v1_axarq_nao_foi_regravado() {
    let bytes = fs::read(dados("exemplo-v1.axarq")).expect("o exemplo da versão 1 existe");
    assert_eq!(hash_sha256(&bytes), SHA256_DO_EXEMPLO_V1);
}

#[test]
fn exemplo_v1_abre_e_converte_para_a_versao_atual() {
    let entradas = ler_pasta(&dados("v1"));
    // As entradas gravadas na época são mesmo da versão 1.
    let manifesto: Value = serde_json::from_slice(
        &entradas
            .iter()
            .find(|e| e.nome == "manifesto.json")
            .unwrap()
            .bytes,
    )
    .unwrap();
    assert_eq!(manifesto["versao_formato"], 1);
    assert!(
        entradas
            .iter()
            .filter(|e| e.nome.starts_with("desenhos/"))
            .all(|e| std::str::from_utf8(&e.bytes)
                .unwrap()
                .contains("\"conteudo\""))
    );

    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v1 abre");
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.manifesto.id_projeto, manifesto_fixo().id_projeto);
    assert_eq!(lido.projeto.meta().versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.projeto, projeto_esperado_depois_de_convertido());

    // Nada se perdeu: o texto reservado do desenho "Folha A3" está em `legado_v1`, e o da
    // planta (vazio) virou documento vazio.
    let folha = lido.projeto.desenhos().obter(id_do_desenho(0x47)).unwrap();
    assert_eq!(folha.nome, "Folha A3");
    assert_eq!(
        folha.documento.legado_v1.as_deref(),
        Some("{\"reservado\":true}")
    );
    let mut vazio = Documento2D::novo();
    vazio.legado_v1 = folha.documento.legado_v1.clone();
    assert_eq!(folha.documento, vazio);
    let planta = lido.projeto.desenhos().obter(id_do_desenho(0x46)).unwrap();
    assert_eq!(planta.documento, Documento2D::novo());
    assert_eq!(planta.documento.legado_v1, None);

    // O resto do pacote é o mesmo.
    assert_eq!(lido.miniatura.as_deref(), Some(MINIATURA));
    assert_eq!(lido.recursos.len(), 2);
}

/// PNG de 1×1 pixel (o mesmo gravado no exemplo).
const MINIATURA: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

#[test]
fn exemplo_v1_axarq_e_um_zip_real_que_abre_e_converte() {
    let bytes = fs::read(dados("exemplo-v1.axarq")).expect("o exemplo da versão 1 existe");
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v1 abre");
    // As mesmas entradas da pasta solta (o ZIP as guarda na ordem fixa do formato).
    let mut do_zip: Vec<&str> = entradas.iter().map(|e| e.nome.as_str()).collect();
    do_zip.sort_unstable();
    let solta = ler_pasta(&dados("v1"));
    let da_pasta: Vec<&str> = solta.iter().map(|e| e.nome.as_str()).collect();
    assert_eq!(do_zip, da_pasta);
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v1 abre");
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.projeto, projeto_esperado_depois_de_convertido());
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
    let a = aberto(Documento::abrir(&caminho, cfg).unwrap());
    assert_eq!(a.projeto, projeto_esperado_depois_de_convertido());
    assert!(a.avisos.is_empty());
    assert_eq!(a.documento.id_projeto(), manifesto_fixo().id_projeto);

    // Regravado pelo programa de hoje: já é um arquivo da versão atual, e o texto antigo
    // continua guardado.
    let mut doc = a.documento;
    doc.salvar(&a.projeto).unwrap();
    doc.fechar().unwrap();
    let bytes = fs::read(&caminho).unwrap();
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .unwrap();
    let manifesto: Value = serde_json::from_slice(
        &entradas
            .iter()
            .find(|e| e.nome == "manifesto.json")
            .unwrap()
            .bytes,
    )
    .unwrap();
    assert_eq!(manifesto["versao_formato"], VERSAO_FORMATO);
    let relido = Pacote::de_entradas(entradas, &Limites::default()).unwrap();
    assert_eq!(relido.projeto, projeto_esperado_depois_de_convertido());
    assert_eq!(
        relido
            .projeto
            .desenhos()
            .obter(id_do_desenho(0x47))
            .unwrap()
            .documento
            .legado_v1
            .as_deref(),
        Some("{\"reservado\":true}")
    );
}

#[test]
fn a_lista_real_tem_a_conversao_de_1_para_2() {
    assert_eq!(VERSAO_FORMATO, 2);
    assert_eq!(CONVERSOES.len(), 1);
    assert_eq!(CONVERSOES[0].de, 1);
}

fn dados_v1(desenhos: Value) -> DadosJson {
    DadosJson {
        manifesto: json!({"formato": "axiordos-arq-projeto", "versao_formato": 1}),
        projeto: json!({"meta": {"nome": "X", "versao_formato": 1}}),
        desenhos: desenhos.as_object().unwrap().clone(),
    }
}

#[test]
fn conversao_de_1_para_2_conteudo_vazio_vira_documento_vazio() {
    let mut d = dados_v1(json!({
        "a": {"dono": {"tipo": "projeto"}, "nome": "Planta", "conteudo": ""}
    }));
    converter_em_cadeia(&mut d, 1, 2, CONVERSOES).unwrap();
    assert_eq!(d.manifesto["versao_formato"], 2);
    assert_eq!(d.projeto["meta"]["versao_formato"], 2);
    assert_eq!(
        d.desenhos["a"],
        json!({"dono": {"tipo": "projeto"}, "nome": "Planta", "documento": {}})
    );
}

#[test]
fn conversao_de_1_para_2_guarda_o_texto_antigo() {
    let mut d = dados_v1(json!({
        "a": {"dono": {"tipo": "projeto"}, "nome": "Folha", "conteudo": "{\"reservado\":true}"},
        "b": {"dono": {"tipo": "projeto"}, "nome": "Outra", "conteudo": "texto com acentuação: ção"}
    }));
    de_1_para_2(&mut d).unwrap();
    assert_eq!(
        d.desenhos["a"]["documento"],
        json!({"legado_v1": "{\"reservado\":true}"})
    );
    assert_eq!(
        d.desenhos["b"]["documento"],
        json!({"legado_v1": "texto com acentuação: ção"})
    );
    assert!(d.desenhos["a"].get("conteudo").is_none());
    // O documento `{"legado_v1": ...}` é lido como um documento novo com o texto guardado.
    let doc: Documento2D = serde_json::from_value(d.desenhos["a"]["documento"].clone()).unwrap();
    assert_eq!(doc.legado_v1.as_deref(), Some("{\"reservado\":true}"));
    assert_eq!(doc.camadas, Documento2D::novo().camadas);
}

#[test]
fn conversao_de_1_para_2_recusa_desenho_sem_conteudo_de_texto() {
    let mut d = dados_v1(json!({"a": {"dono": {"tipo": "projeto"}, "nome": "X"}}));
    assert!(
        de_1_para_2(&mut d)
            .unwrap_err()
            .contains("não tem conteudo")
    );
    let mut d = dados_v1(json!({"a": {"nome": "X", "conteudo": 5}}));
    assert!(de_1_para_2(&mut d).unwrap_err().contains("não é texto"));
    let mut d = dados_v1(json!({"a": 5}));
    assert!(de_1_para_2(&mut d).unwrap_err().contains("não é um objeto"));
    let mut d = dados_v1(json!({}));
    d.projeto = json!([]);
    assert!(de_1_para_2(&mut d).is_err());
}
