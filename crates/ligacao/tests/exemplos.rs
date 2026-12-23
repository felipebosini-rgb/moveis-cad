//! Os exemplos de `tests/dados/protocolo-v1/`: cada arquivo é lido pelo tipo dele e, gravado de
//! volta, dá o mesmo JSON. A pasta não pode ter arquivo que nenhum teste leia.

use std::collections::HashSet;
use std::path::PathBuf;

use ligacao::endereco::LinkAbrir;
use ligacao::protocolo::{
    CodigoDeErro, PedidoDeTroca, RespostaDaDevolucao, RespostaDaTroca, RespostaDeErro,
    RespostaDoEncerramento, RespostaDoEstado,
};
use serde_json::Value;

const ARQUIVOS: [&str; 12] = [
    "troca-pedido.json",
    "troca-resposta.json",
    "troca-resposta-sem-desenho.json",
    "estado-resposta.json",
    "estado-resposta-sem-desenho.json",
    "devolucao-guardada.json",
    "devolucao-ja-guardada.json",
    "devolucao-ja-guardada-nao-atual.json",
    "devolucao-conflito.json",
    "encerrar-resposta.json",
    "erros.json",
    "links.json",
];

fn pasta() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/dados/protocolo-v1")
}

fn bytes_do_exemplo(nome: &str) -> Vec<u8> {
    std::fs::read(pasta().join(nome)).unwrap_or_else(|e| panic!("{nome}: {e}"))
}

/// Confere um exemplo pelo tipo dele. Cada arquivo da pasta tem aqui o seu teste; arquivo sem
/// teste faz o teste falhar.
fn conferir(nome: &str) {
    let bytes = bytes_do_exemplo(nome);
    let valor: Value = serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{nome}: {e}"));
    match nome {
        "troca-pedido.json" => {
            let pedido: PedidoDeTroca = serde_json::from_slice(&bytes).expect(nome);
            assert_eq!(serde_json::to_value(&pedido).unwrap(), valor, "{nome}");
        }
        "troca-resposta.json" | "troca-resposta-sem-desenho.json" => {
            let r = RespostaDaTroca::ler(&bytes).expect(nome);
            assert_eq!(serde_json::to_value(&r).unwrap(), valor, "{nome}");
        }
        "estado-resposta.json" | "estado-resposta-sem-desenho.json" => {
            let r = RespostaDoEstado::ler(&bytes).expect(nome);
            assert_eq!(serde_json::to_value(&r).unwrap(), valor, "{nome}");
        }
        "devolucao-guardada.json"
        | "devolucao-ja-guardada.json"
        | "devolucao-ja-guardada-nao-atual.json"
        | "devolucao-conflito.json" => {
            let r = RespostaDaDevolucao::ler(&bytes).expect(nome);
            assert_eq!(serde_json::to_value(&r).unwrap(), valor, "{nome}");
        }
        "encerrar-resposta.json" => {
            let r = RespostaDoEncerramento::ler(&bytes).expect(nome);
            assert_eq!(serde_json::to_value(&r).unwrap(), valor, "{nome}");
        }
        "erros.json" => conferir_erros(&valor),
        // Os links são conferidos em `tests/links.rs`, que lê este mesmo arquivo.
        "links.json" => conferir_links(&valor),
        outro => panic!("exemplo sem teste: {outro}"),
    }
}

fn conferir_erros(valor: &Value) {
    let itens = valor.as_array().expect("erros.json é uma lista");
    let mut vistos = Vec::new();
    for item in itens {
        let corpo = &item["corpo"];
        let erro = RespostaDeErro::ler(&serde_json::to_vec(corpo).unwrap()).expect("corpo de erro");
        assert_eq!(serde_json::to_value(&erro).unwrap(), *corpo);
        assert_eq!(corpo["erro"], erro.erro.como_texto());
        let http_esperado: Vec<u64> = item["http"]
            .as_array()
            .expect("http é lista")
            .iter()
            .map(|h| h.as_u64().expect("http é número"))
            .collect();
        let http: Vec<u64> = erro.erro.http().iter().map(|h| u64::from(*h)).collect();
        assert_eq!(http, http_esperado, "status de {}", erro.erro.como_texto());
        vistos.push(erro.erro);
    }
    let unicos: HashSet<CodigoDeErro> = vistos.iter().copied().collect();
    assert_eq!(unicos.len(), vistos.len(), "código repetido em erros.json");
    for codigo in CodigoDeErro::TODOS {
        assert!(unicos.contains(&codigo), "falta {}", codigo.como_texto());
    }
    assert_eq!(
        vistos.len(),
        CodigoDeErro::TODOS.len(),
        "sobra código em erros.json"
    );
    assert!(!unicos.contains(&CodigoDeErro::Desconhecido));
}

fn conferir_links(valor: &Value) {
    assert!(valor["aceitos"].is_array(), "links.json sem `aceitos`");
    assert!(valor["recusados"].is_array(), "links.json sem `recusados`");
    for item in valor["aceitos"].as_array().unwrap() {
        assert!(LinkAbrir::ler(item["link"].as_str().unwrap()).is_ok());
    }
}

#[test]
fn pasta_tem_so_os_arquivos_que_os_testes_leem() {
    let mut encontrados: Vec<String> = std::fs::read_dir(pasta())
        .expect("pasta de exemplos")
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    encontrados.sort();
    let mut esperados: Vec<String> = ARQUIVOS.iter().map(|s| s.to_string()).collect();
    esperados.sort();
    assert_eq!(encontrados, esperados);
}

#[test]
fn cada_exemplo_lido_pelo_tipo_e_gravado_de_volta_fica_igual() {
    for nome in ARQUIVOS {
        conferir(nome);
    }
}

#[test]
fn devolucao_ja_guardada_nao_atual_avisa_como_conflito() {
    let bytes = bytes_do_exemplo("devolucao-ja-guardada-nao-atual.json");
    let r = RespostaDaDevolucao::ler(&bytes).expect("devolucao-ja-guardada-nao-atual.json");
    assert_eq!(r.situacao, ligacao::protocolo::Situacao::JaGuardada);
    assert_ne!(r.versao, r.versao_atual);
}

#[test]
fn exemplos_terminam_em_lf_e_com_linha_final() {
    for nome in ARQUIVOS {
        let bytes = bytes_do_exemplo(nome);
        assert!(!bytes.contains(&b'\r'), "{nome} tem CR");
        assert_eq!(bytes.last(), Some(&b'\n'), "{nome} sem linha final");
    }
}
