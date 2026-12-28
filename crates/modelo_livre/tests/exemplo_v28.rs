//! O exemplo congelado da pintura do modelo livre no formato 28 (P7c).
//!
//! `arquivo/tests/dados/geometria-v28.json` é a geometria de uma caixa de 600 x 400 x 300 mm com a face de maior
//! id pintada com o material do projeto `0x0a` ("MDF Branco 15" no exemplo), **gerada uma vez** com o núcleo real.
//! O `arquivo` não depende deste pacote, então o exemplo fica como arquivo; os testes daqui confirmam que o núcleo
//! lê o congelado sem reparos, que ele é o que `para_geometria` grava hoje, e que a pintura cita só esse material.
//!
//! Para gerar de novo (só ao criar o exemplo; recusa se já existe):
//! `GRAVAR_EXEMPLO=1 cargo test -p modelo_livre --test exemplo_v28 --locked -- --ignored`.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use modelo::{GeometriaLivre, Id, Material, Uuid};
use modelo_livre::pintar::{Quais, Tinta, pintar};
use modelo_livre::{ModeloLivre, caixa_em_mm, de_geometria, para_geometria};
use serde_json::Value;

/// A geometria do exemplo congelado (lida pelo `arquivo/tests/formato_v28.rs`).
fn geometria_congelada() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../arquivo/tests/dados/geometria-v28.json")
}

/// O material do projeto que pinta a face do exemplo.
fn material_do_exemplo() -> Id<Material> {
    Id::de_uuid(Uuid::from_u128(0x0a))
}

/// A caixa de 600 x 400 x 300 mm com a face de maior id pintada com o material do exemplo.
fn caixa_pintada() -> ModeloLivre {
    let geometria = caixa_em_mm([600.0, 400.0, 300.0]).expect("caixa de teste");
    let (mut m, reparos) = de_geometria(&geometria).expect("abre a caixa");
    assert!(reparos.is_empty(), "{reparos:?}");
    let face = m
        .modelo()
        .faces
        .keys()
        .copied()
        .max()
        .expect("a caixa tem faces");
    let tinta = Tinta::do_projeto(material_do_exemplo(), [200, 100, 50]);
    let pintado = pintar(&mut m, &[face], Some(&tinta), Quais::Todas, None).expect("pinta");
    assert_eq!(pintado.mudaram, 1);
    m
}

/// Lê a geometria do JSON, sem reparos, e devolve o que o núcleo grava de volta.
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
fn geometria_congelada_do_v28_le_sem_reparos_e_e_a_que_o_nucleo_grava() {
    let texto =
        fs::read_to_string(geometria_congelada()).expect("o exemplo da geometria v28 existe");
    let regravada = ler_sem_reparos(&texto, "geometria-v28.json");
    let congelada: Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(regravada, congelada, "o núcleo grava o que está congelado");
}

#[test]
fn a_pintura_do_exemplo_v28_cita_so_o_material_do_projeto() {
    let texto =
        fs::read_to_string(geometria_congelada()).expect("o exemplo da geometria v28 existe");
    let geo: GeometriaLivre = serde_json::from_str(&texto).unwrap();
    let esperado: BTreeSet<Id<Material>> = BTreeSet::from([material_do_exemplo()]);
    assert_eq!(geo.materiais_do_projeto(), esperado);
}

#[test]
#[ignore = "gera a geometria congelada do exemplo v28 (só ao criar o exemplo; nunca regrava)"]
fn gerar_geometria_congelada_do_v28() {
    assert!(
        std::env::var_os("GRAVAR_EXEMPLO").is_some(),
        "defina GRAVAR_EXEMPLO=1 para gerar a geometria do exemplo v28"
    );
    assert!(
        !geometria_congelada().exists(),
        "a geometria do exemplo v28 já existe: nunca regrave"
    );
    let canonica = para_geometria(&caixa_pintada()).unwrap();
    let mut bytes = serde_json::to_vec(&canonica).unwrap();
    bytes.push(b'\n');
    fs::write(geometria_congelada(), bytes).unwrap();
}
