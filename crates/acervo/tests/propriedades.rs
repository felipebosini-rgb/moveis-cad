//! Propriedades: bytes e JSON aleatórios nunca fazem `ler_manifesto` entrar em pânico.

use acervo::ler_manifesto;
use proptest::prelude::*;
use serde_json::{Value, json};

const CHAVES: &[&str] = &[
    "formato",
    "versao",
    "itens",
    "id",
    "revisao",
    "nome",
    "categoria",
    "fonte",
    "url",
    "autor",
    "licenca",
    "aviso",
    "obtido_em",
    "arquivos",
    "caminho",
    "papel",
    "sha256",
    "bytes",
    "tamanho_mm",
    "valores",
    "alterado",
    "rugosidade",
    "metal",
    "extra",
];

/// JSON aleatório pequeno, com chaves parecidas com as do manifesto.
fn json_aleatorio() -> impl Strategy<Value = Value> {
    let folha = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        any::<i64>().prop_map(|n| json!(n)),
        any::<f64>().prop_filter_map("finito", |x| serde_json::Number::from_f64(x)
            .map(Value::Number)),
        "[ -~]{0,12}".prop_map(Value::String),
    ];
    folha.prop_recursive(4, 64, 6, |interno| {
        prop_oneof![
            prop::collection::vec(interno.clone(), 0..6).prop_map(Value::Array),
            prop::collection::hash_map(
                prop::sample::select(CHAVES).prop_map(String::from),
                interno,
                0..6
            )
            .prop_map(|mapa| Value::Object(mapa.into_iter().collect())),
        ]
    })
}

proptest! {
    #[test]
    fn bytes_aleatorios_nunca_entram_em_panico(bytes in prop::collection::vec(any::<u8>(), 0..4096)) {
        let _ = ler_manifesto(&bytes);
    }

    #[test]
    fn json_aleatorio_nunca_entra_em_panico(documento in json_aleatorio()) {
        let bytes = serde_json::to_vec(&documento).expect("serializa");
        let _ = ler_manifesto(&bytes);
    }

    #[test]
    fn manifesto_de_forma_certa_com_itens_aleatorios_nunca_entra_em_panico(
        itens in prop::collection::vec(json_aleatorio(), 0..4),
        formato in prop_oneof![Just(1u32), any::<u32>()],
        versao in "[a-z0-9.-]{0,8}",
    ) {
        let documento = json!({ "formato": formato, "versao": versao, "itens": itens });
        let bytes = serde_json::to_vec(&documento).expect("serializa");
        let _ = ler_manifesto(&bytes);
    }
}
