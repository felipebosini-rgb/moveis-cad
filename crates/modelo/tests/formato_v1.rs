//! O arquivo de exemplo da versão 1 do formato continua abrindo e é igual ao esperado.
//!
//! Para regravar o arquivo (só ao criar uma versão nova do formato, nunca para "consertar"
//! este teste): `GRAVAR_EXEMPLO=1 cargo test -p modelo --test formato_v1 -- --ignored`.

mod comum;

use std::path::PathBuf;

use comum::*;
use modelo::*;

fn caminho() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/dados/projeto-v1.json")
}

#[test]
fn exemplo_v1_abre_e_e_igual_ao_esperado() {
    let texto = std::fs::read_to_string(caminho()).expect("arquivo de exemplo v1");
    let lido: Projeto = serde_json::from_str(&texto).expect("o exemplo v1 abre");
    assert_eq!(lido, exemplo());
    assert_eq!(lido.meta().versao_formato, 1);

    // A estrutura gravada hoje é a mesma do arquivo (independente de espaços).
    let gravado_hoje = serde_json::to_value(exemplo()).unwrap();
    let do_arquivo: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(gravado_hoje, do_arquivo);
}

#[test]
fn versao_diferente_e_recusada() {
    let texto = std::fs::read_to_string(caminho()).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&texto).unwrap();
    v["meta"]["versao_formato"] = serde_json::json!(2);
    let erro = serde_json::from_value::<Projeto>(v)
        .unwrap_err()
        .to_string();
    assert!(erro.contains("versão do formato 2"), "{erro}");
}

#[test]
fn arquivo_invalido_e_recusado_ao_abrir() {
    let texto = std::fs::read_to_string(caminho()).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&texto).unwrap();
    // A janela passa a apontar para uma parede que não existe.
    v["aberturas"]["00000000-0000-0000-0000-000000000020"]["parede"] =
        serde_json::json!("00000000-0000-0000-0000-0000000000ff");
    let erro = serde_json::from_value::<Projeto>(v)
        .unwrap_err()
        .to_string();
    assert!(erro.contains("não existe"), "{erro}");
}

#[test]
#[ignore = "regrava o arquivo de exemplo; usar só ao criar versão nova do formato"]
fn gravar_exemplo_v1() {
    if std::env::var_os("GRAVAR_EXEMPLO").is_none() {
        return;
    }
    let mut texto = serde_json::to_string_pretty(&exemplo()).unwrap();
    texto.push('\n');
    std::fs::write(caminho(), texto).unwrap();
}
