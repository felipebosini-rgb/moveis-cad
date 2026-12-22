//! O exemplo congelado da geometria do modelo livre no formato 23 (etapa 1B).
//!
//! `arquivo/tests/dados/geometria-v23.json` é a geometria do exemplo, **gerada uma vez** com o núcleo
//! real: o modelo que os testes montam à mão (`origem`) é lido por `de_geometria` e regravado por
//! `para_geometria`. O `arquivo` não depende deste pacote, então o exemplo fica como arquivo, e os testes
//! daqui confirmam que o núcleo lê o congelado sem reparos e que ele é o que `para_geometria` grava hoje.
//!
//! Para gerar de novo (só ao criar o exemplo; a versão 23 ainda não foi publicada):
//! `GRAVAR_EXEMPLO=1 cargo test -p modelo_livre --test exemplo_v23 -- --ignored`.

use std::fs;
use std::path::PathBuf;

use modelo::GeometriaLivre;
use modelo_livre::{de_geometria, para_geometria};
use serde_json::{Value, json};
use sketchcraft::model::Model;

/// A geometria do exemplo congelado (lida pelo `arquivo/tests/formato_v23.rs`).
fn geometria_congelada() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../arquivo/tests/dados/geometria-v23.json")
}

/// O exemplo de registro de `arquivo/tests/dados/registro-modelo-livre-v23.json` usa esta mesma geometria.
fn entrada_congelada() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../arquivo/tests/dados/v23/modelos_livres/00000000-0000-0000-0000-000000000600.json")
}

/// A geometria de origem, à mão, no formato do núcleo: vértices, uma aresta, uma face com furo, um grupo,
/// um material, uma definição (com o modelo inteiro do núcleo, que a leitura exige) e uma instância.
fn origem() -> Value {
    // A definição precisa do modelo inteiro do núcleo (todas as tabelas), não de um `{"next_id": 1}`.
    let mut modelo_da_definicao = serde_json::to_value(Model::default()).unwrap();
    modelo_da_definicao["next_id"] = json!(1);
    json!({
        "formato": 1,
        "next_id": 22,
        "vertices": {
            "1": {"p": [0.0, 0.0, 0.0], "group": null},
            "2": {"p": [1.0, 0.0, 0.0], "group": 11},
            "3": {"p": [1.0, 1.0, 0.0], "group": 11},
            "4": {"p": [0.0, 1.0, 0.0], "group": 11},
            "5": {"p": [0.25, 0.25, 0.0], "group": 11},
            "6": {"p": [0.75, 0.25, 0.0], "group": 11},
            "7": {"p": [0.75, 0.75, 0.0], "group": 11},
            "8": {"p": [0.25, 0.75, 0.0], "group": 11}
        },
        "edges": {
            "9": {"a": 1, "b": 2, "group": 11, "soft": false},
            "14": {"a": 2, "b": 3, "group": 11, "soft": false},
            "15": {"a": 3, "b": 4, "group": 11, "soft": false},
            "16": {"a": 4, "b": 1, "group": 11, "soft": false},
            "17": {"a": 5, "b": 6, "group": 11, "soft": false},
            "18": {"a": 6, "b": 7, "group": 11, "soft": false},
            "19": {"a": 7, "b": 8, "group": 11, "soft": false},
            "20": {"a": 8, "b": 5, "group": 11, "soft": false}
        },
        "faces": {
            "10": {"outer": [1, 2, 3, 4], "holes": [[5, 6, 7, 8]], "material": "madeira", "group": 11}
        },
        "groups": {
            "11": {"name": "tampo", "tag": null, "hidden": false, "parent": null, "locked": false, "axes": null}
        },
        "materials": {
            "madeira": {"color": [0.6, 0.4, 0.2], "texture": null, "opacity": 1.0, "roughness": null}
        },
        "definitions": {
            "12": {"name": "peca", "model": modelo_da_definicao, "attrs": {}, "source": null, "cuts": false, "face_me": false}
        },
        "instances": {
            "21": {
                "def": 12,
                "name": "peca-1",
                "transform": [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
                "tag": null,
                "hidden": false,
                "attrs": {},
                "parent": null
            }
        },
        "active_group": null,
        "units": "m"
    })
}

/// Lê a geometria do JSON: a forma do arquivo (`formato` e as seções), sem reparos.
fn ler_sem_reparos(texto: &str, nome: &str) -> Value {
    let geo: GeometriaLivre = serde_json::from_str(texto).unwrap_or_else(|e| panic!("{nome}: {e}"));
    let (modelo, reparos) = de_geometria(&geo).unwrap_or_else(|e| panic!("{nome}: {e:?}"));
    assert!(
        reparos.is_empty(),
        "{nome} precisou de reparos: {reparos:?}"
    );
    serde_json::to_value(para_geometria(&modelo).unwrap()).unwrap()
}

#[test]
fn geometria_congelada_do_v23_le_sem_reparos_e_e_a_que_o_nucleo_grava() {
    let texto =
        fs::read_to_string(geometria_congelada()).expect("o exemplo da geometria v23 existe");
    let regravada = ler_sem_reparos(&texto, "geometria-v23.json");
    let congelada: Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(regravada, congelada, "o núcleo grava o que está congelado");
}

#[test]
fn entrada_congelada_do_v23_le_sem_reparos() {
    let texto = fs::read_to_string(entrada_congelada()).expect("a entrada v23 do exemplo existe");
    let regravada = ler_sem_reparos(&texto, "modelos_livres/...600.json");
    let congelada: Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(regravada, congelada);
}

#[test]
#[ignore = "gera a geometria congelada do exemplo v23 (só ao criar o exemplo; nunca regrava)"]
fn gerar_geometria_congelada_do_v23() {
    assert!(
        std::env::var_os("GRAVAR_EXEMPLO").is_some(),
        "defina GRAVAR_EXEMPLO=1 para gerar a geometria do exemplo v23"
    );
    assert!(
        !geometria_congelada().exists(),
        "a geometria do exemplo v23 já existe: nunca regrave"
    );
    let geo: GeometriaLivre = serde_json::from_value(origem()).unwrap();
    let (modelo, reparos) = de_geometria(&geo).expect("o núcleo lê a origem");
    assert!(reparos.is_empty(), "{reparos:?}");
    let canonica = para_geometria(&modelo).unwrap();
    let mut bytes = serde_json::to_vec(&canonica).unwrap();
    bytes.push(b'\n');
    fs::write(geometria_congelada(), bytes).unwrap();
}
