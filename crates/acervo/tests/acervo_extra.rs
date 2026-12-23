//! Pacote extra (`acervo-extra/`): só objetos, só CC-BY-4.0, com crédito (autor, título original,
//! url, alterações) que a validação exige. Os pacotes Principal e de Objetos continuam recusando CC-BY.

use std::fs;

use acervo::{Acervo, Acervos, ErroAcervo, TipoDePacote, ler_manifesto, sha256_hex};
use serde_json::{Value, json};
use tempfile::TempDir;

const MINIATURA: &[u8] = b"\xff\xd8 miniatura de teste";

fn glb() -> Vec<u8> {
    let mut v = b"glTF".to_vec();
    v.resize(2048, 7);
    v
}

/// Objeto CC-BY com todos os campos, e um campo trocado por `campo`.
fn objeto_cc_by(campo: &str, valor: Value) -> Value {
    let glb = glb();
    let mut item = json!({
        "id": "wikimedia/cadeira_de_teste",
        "revisao": 1,
        "nome": "Cadeira de teste",
        "categoria": "objeto",
        "fonte": "Wikimedia Commons",
        "url": "https://commons.wikimedia.org/wiki/File:Cadeira_de_teste.glb",
        "autor": "Maria de Teste",
        "licenca": "CC-BY-4.0",
        "titulo_original": "Cadeira de teste (original)",
        "obtido_em": "2026-12-20",
        "arquivos": [
            {"caminho": "objetos/cadeira_de_teste.glb", "papel": "objeto",
             "sha256": sha256_hex(&glb), "bytes": glb.len()},
            {"caminho": "objetos/cadeira_de_teste-miniatura.jpg", "papel": "miniatura",
             "sha256": sha256_hex(MINIATURA), "bytes": MINIATURA.len()}
        ],
        "alterado": "redimensionada e exportada em GLB",
        "subcategoria": "cadeira",
        "apoio": "chao",
        "medida_mm": [450.0, 500.0, 900.0]
    });
    item[campo] = valor;
    item
}

fn manifesto(versao: &str, itens: Vec<Value>) -> Vec<u8> {
    serde_json::to_vec(&json!({"formato": 1, "versao": versao, "itens": itens})).expect("json")
}

fn erro_de(bytes: &[u8]) -> String {
    match ler_manifesto(bytes) {
        Err(ErroAcervo::Manifesto(texto)) => texto,
        outro => panic!("esperava recusa do manifesto, veio {outro:?}"),
    }
}

#[test]
fn versao_acervo_extra_e_o_terceiro_tipo_com_teto_e_pasta_proprios() {
    assert_eq!(
        TipoDePacote::da_versao("acervo-extra-v1"),
        TipoDePacote::Extra
    );
    assert_eq!(TipoDePacote::Extra.nome_da_pasta(), "acervo-extra");
    assert_eq!(TipoDePacote::Extra.teto_bytes(), 400 * 1024 * 1024);
    // "acervo-extra" sem o hífen final não é o pacote extra.
    assert_eq!(
        TipoDePacote::da_versao("acervo-extra"),
        TipoDePacote::Principal
    );
}

#[test]
fn cc_by_valido_no_pacote_extra_e_aceito() {
    let bytes = manifesto(
        "acervo-extra-v1",
        vec![objeto_cc_by("id", json!("wikimedia/cadeira_de_teste"))],
    );
    let m = ler_manifesto(&bytes).expect("CC-BY com crédito completo deve passar");
    assert_eq!(m.tipo(), TipoDePacote::Extra);
    assert_eq!(
        m.itens[0].titulo_original.as_deref(),
        Some("Cadeira de teste (original)")
    );
}

#[test]
fn cc_by_sem_autor_real_e_recusado_com_o_item_e_o_motivo() {
    for autor_ruim in [
        "",
        "   ",
        "desconhecido",
        "Vários",
        "anônimo",
        "Wikimedia Commons",
    ] {
        let bytes = manifesto(
            "acervo-extra-v1",
            vec![objeto_cc_by("autor", json!(autor_ruim))],
        );
        let texto = erro_de(&bytes);
        assert!(texto.contains("wikimedia/cadeira_de_teste"), "{texto}");
        assert!(texto.contains("autor"), "autor {autor_ruim:?}: {texto}");
    }
}

#[test]
fn cc_by_sem_url_https_e_recusado() {
    for url in [
        "",
        "http://commons.wikimedia.org/x",
        "commons.wikimedia.org/x",
    ] {
        let bytes = manifesto("acervo-extra-v1", vec![objeto_cc_by("url", json!(url))]);
        let texto = erro_de(&bytes);
        assert!(texto.contains("url"), "url {url:?}: {texto}");
    }
}

#[test]
fn cc_by_sem_titulo_original_e_recusado() {
    let mut item = objeto_cc_by("id", json!("wikimedia/cadeira_de_teste"));
    item.as_object_mut()
        .expect("objeto")
        .remove("titulo_original");
    let bytes = manifesto("acervo-extra-v1", vec![item]);
    let texto = erro_de(&bytes);
    assert!(texto.contains("titulo_original"), "{texto}");
    assert!(texto.contains("wikimedia/cadeira_de_teste"), "{texto}");
}

#[test]
fn cc_by_com_titulo_original_vazio_e_recusado() {
    let bytes = manifesto(
        "acervo-extra-v1",
        vec![objeto_cc_by("titulo_original", json!("  "))],
    );
    assert!(erro_de(&bytes).contains("titulo_original"));
}

#[test]
fn cc_by_sem_alteracao_descrita_e_recusado() {
    let bytes = manifesto("acervo-extra-v1", vec![objeto_cc_by("alterado", json!(""))]);
    let texto = erro_de(&bytes);
    assert!(texto.contains("alterado"), "{texto}");
    assert!(texto.contains("wikimedia/cadeira_de_teste"), "{texto}");
}

#[test]
fn cc_by_nao_entra_no_pacote_principal_nem_no_de_objetos() {
    for versao in ["acervo-v1", "acervo-objetos-v1"] {
        let bytes = manifesto(
            versao,
            vec![objeto_cc_by("id", json!("wikimedia/cadeira_de_teste"))],
        );
        let texto = erro_de(&bytes);
        assert!(texto.contains("CC-BY"), "{versao}: {texto}");
    }
}

#[test]
fn cc0_nao_entra_no_pacote_extra() {
    let mut item = objeto_cc_by("id", json!("wikimedia/cadeira_de_teste"));
    item["licenca"] = json!("CC0-1.0");
    item.as_object_mut()
        .expect("objeto")
        .remove("titulo_original");
    let texto = erro_de(&manifesto("acervo-extra-v1", vec![item]));
    assert!(texto.contains("CC-BY-4.0"), "{texto}");
}

#[test]
fn pacote_extra_so_traz_objetos() {
    let mut item = objeto_cc_by("id", json!("wikimedia/cadeira_de_teste"));
    item["categoria"] = json!("madeira");
    let texto = erro_de(&manifesto("acervo-extra-v1", vec![item]));
    assert!(texto.contains("objeto"), "{texto}");
}

#[test]
fn pasta_extra_so_abre_com_o_texto_da_cc_by_na_pasta() {
    let pasta = TempDir::new().expect("pasta temporária");
    let glb = glb();
    let caminhos = [
        ("objetos/cadeira_de_teste.glb", glb.as_slice()),
        ("objetos/cadeira_de_teste-miniatura.jpg", MINIATURA),
    ];
    fs::create_dir_all(pasta.path().join("objetos")).expect("objetos");
    for (c, b) in caminhos {
        fs::write(pasta.path().join(c), b).expect("arquivo");
    }
    fs::write(
        pasta.path().join("acervo.json"),
        manifesto(
            "acervo-extra-v1",
            vec![objeto_cc_by("id", json!("wikimedia/cadeira_de_teste"))],
        ),
    )
    .expect("json");
    fs::create_dir_all(pasta.path().join("LICENCAS")).expect("LICENCAS");
    // Sem o texto da CC-BY a pasta não abre.
    let texto = match Acervo::abrir(pasta.path()) {
        Err(ErroAcervo::Pasta(texto)) => texto,
        outro => panic!("esperava pasta recusada, veio {outro:?}"),
    };
    assert!(texto.contains("LICENCAS/CC-BY-4.0.txt"), "{texto}");
    fs::write(
        pasta.path().join("LICENCAS/CC-BY-4.0.txt"),
        "texto de teste\n",
    )
    .expect("txt");
    let abrio = Acervo::abrir(pasta.path()).expect("com o texto, abre");
    assert_eq!(abrio.tipo(), TipoDePacote::Extra);
}

#[test]
fn pacote_extra_ausente_sem_manifesto_nao_aparece_nem_quebra() {
    let vazia = TempDir::new().expect("pasta temporária");
    fs::create_dir_all(vazia.path().join("LICENCAS")).expect("LICENCAS");
    fs::write(vazia.path().join("LEIA-ME.md"), "pacote extra\n").expect("leia-me");
    fs::write(vazia.path().join("LICENCAS/CC-BY-4.0.txt"), "texto\n").expect("txt");
    let conjunto = Acervos::abrir_com_extra(None, None, Some(vazia.path()));
    assert!(!conjunto.ha_algum_instalado());
    assert_eq!(conjunto.total_de_itens(), 0);
    assert_eq!(
        conjunto.estado(TipoDePacote::Extra),
        &acervo::EstadoDoPacote::Ausente
    );
}

#[test]
fn pacote_extra_com_manifesto_entra_no_conjunto_e_seus_itens_aparecem() {
    let pasta = TempDir::new().expect("pasta temporária");
    let glb = glb();
    fs::create_dir_all(pasta.path().join("objetos")).expect("objetos");
    fs::write(pasta.path().join("objetos/cadeira_de_teste.glb"), &glb).expect("glb");
    fs::write(
        pasta.path().join("objetos/cadeira_de_teste-miniatura.jpg"),
        MINIATURA,
    )
    .expect("jpg");
    fs::create_dir_all(pasta.path().join("LICENCAS")).expect("LICENCAS");
    fs::write(pasta.path().join("LICENCAS/CC-BY-4.0.txt"), "texto\n").expect("txt");
    fs::write(
        pasta.path().join("acervo.json"),
        manifesto(
            "acervo-extra-v1",
            vec![objeto_cc_by("id", json!("wikimedia/cadeira_de_teste"))],
        ),
    )
    .expect("json");
    let conjunto = Acervos::abrir_com_extra(None, None, Some(pasta.path()));
    assert!(conjunto.ha_algum_instalado());
    let item = conjunto
        .item("wikimedia/cadeira_de_teste")
        .expect("item do extra");
    assert_eq!(item.autor, "Maria de Teste");
    assert_eq!(
        conjunto
            .acervo_do_item("wikimedia/cadeira_de_teste")
            .map(|a| a.tipo()),
        Some(TipoDePacote::Extra)
    );
}

#[test]
fn cc_by_com_autor_generico_de_outras_formas_e_recusado() {
    for autor_ruim in [
        "Vários autores",
        "varios",
        "Autor desconhecido",
        "unknown",
        "Anonymous",
        "n/a",
        "-",
    ] {
        let bytes = manifesto(
            "acervo-extra-v1",
            vec![objeto_cc_by("autor", json!(autor_ruim))],
        );
        let texto = erro_de(&bytes);
        assert!(texto.contains("autor"), "autor {autor_ruim:?}: {texto}");
    }
}

#[test]
fn cc_by_com_alteracao_so_traco_e_recusado() {
    let bytes = manifesto(
        "acervo-extra-v1",
        vec![objeto_cc_by("alterado", json!("-"))],
    );
    assert!(erro_de(&bytes).contains("alterado"));
}

#[test]
fn cc_by_com_url_que_engana_e_recusada() {
    for url in [
        "https://commons.wikimedia.org/\u{202E}wiki/File:X",
        "https://site@outro.org/obra",
        "https://commons.wikimedia.org/wiki/Arquivo_ção",
        "https://commons.wikimedia.org/\u{200B}wiki/File:X",
    ] {
        let bytes = manifesto("acervo-extra-v1", vec![objeto_cc_by("url", json!(url))]);
        let texto = erro_de(&bytes);
        assert!(texto.contains("url"), "url {url:?}: {texto}");
    }
}

#[test]
fn cc_by_com_separador_de_linha_no_titulo_e_recusado() {
    let bytes = manifesto(
        "acervo-extra-v1",
        vec![objeto_cc_by("titulo_original", json!("Cadeira\u{2028}CC0"))],
    );
    assert!(erro_de(&bytes).contains("titulo_original"));
}

#[test]
fn alterado_aceita_seiscentos_e_recusa_seiscentos_e_um() {
    let no_limite = "a".repeat(600);
    let bytes = manifesto(
        "acervo-extra-v1",
        vec![objeto_cc_by("alterado", json!(no_limite))],
    );
    assert!(ler_manifesto(&bytes).is_ok(), "600 caracteres cabem");
    let acima = "a".repeat(601);
    let bytes = manifesto(
        "acervo-extra-v1",
        vec![objeto_cc_by("alterado", json!(acima))],
    );
    assert!(erro_de(&bytes).contains("alterado"));
}

#[test]
fn aviso_do_licenciador_e_opcional_e_tem_teto_de_seiscentos() {
    let com_aviso = manifesto(
        "acervo-extra-v1",
        vec![objeto_cc_by(
            "aviso_do_licenciador",
            json!("Copyright 2026 Maria de Teste. Sem garantias."),
        )],
    );
    let m = ler_manifesto(&com_aviso).expect("aviso curto passa");
    assert_eq!(
        m.itens[0].aviso_do_licenciador.as_deref(),
        Some("Copyright 2026 Maria de Teste. Sem garantias.")
    );
    let acima = manifesto(
        "acervo-extra-v1",
        vec![objeto_cc_by("aviso_do_licenciador", json!("a".repeat(601)))],
    );
    assert!(erro_de(&acima).contains("aviso_do_licenciador"));
}
