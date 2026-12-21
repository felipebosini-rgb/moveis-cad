//! O manifesto de verdade, no repositório: `acervo/acervo.json`, os textos de licença e o céu Quarry.

use std::fs;
use std::path::{Path, PathBuf};

use acervo::{Acervo, Categoria, Conferencia, ler_manifesto, sha256_hex};

fn raiz_do_acervo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../acervo")
}

#[test]
fn manifesto_do_repositorio_valida_e_bate_com_o_ceu_do_vista3d() {
    let raiz = raiz_do_acervo();
    let bytes = fs::read(raiz.join("acervo.json")).expect("acervo/acervo.json existe");
    let manifesto = ler_manifesto(&bytes).expect("o manifesto do repositório é válido");

    // O arquivo está no formato canônico do serde_json (mesma ordem de campos, 2 espaços). No Windows o
    // checkout pode gravar CRLF: a comparação é feita com LF.
    let canonico = serde_json::to_string_pretty(&manifesto).expect("serializa");
    let texto = String::from_utf8(bytes)
        .expect("UTF-8")
        .replace("\r\n", "\n");
    assert_eq!(
        texto.trim_end(),
        canonico,
        "acervo.json fora do formato canônico (regrave a partir do próprio manifesto)"
    );

    for relativo in ["LICENCAS/CC0-1.0.txt", "LICENCAS/Apache-2.0.txt"] {
        assert!(raiz.join(relativo).is_file(), "falta {relativo}");
    }

    let item = manifesto
        .itens
        .iter()
        .find(|item| item.id == "polyhaven/quarry_01")
        .expect("o item polyhaven/quarry_01 existe");
    assert_eq!(item.licenca, "CC0-1.0");
    assert_eq!(item.arquivos.len(), 1);
    let arquivo = &item.arquivos[0];

    let ceu_do_vista3d =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../vista3d/ativos/quarry_01_1k.hdr");
    let original = fs::read(&ceu_do_vista3d).expect("o céu do vista3d existe");
    assert_eq!(
        arquivo.bytes,
        original.len() as u64,
        "tamanho do céu registrado"
    );
    assert_eq!(
        arquivo.sha256,
        sha256_hex(&original),
        "sha256 do céu registrado"
    );
}

#[test]
fn todo_objeto_do_repositorio_tem_subcategoria_apoio_e_medida() {
    let bytes = fs::read(raiz_do_acervo().join("acervo.json")).expect("acervo/acervo.json existe");
    let manifesto = ler_manifesto(&bytes).expect("o manifesto do repositório é válido");
    let objetos: Vec<_> = manifesto
        .itens
        .iter()
        .filter(|item| item.categoria == Categoria::Objeto)
        .collect();
    assert_eq!(objetos.len(), 37, "o acervo tem 37 objetos");
    for item in objetos {
        assert!(item.subcategoria.is_some(), "{} sem subcategoria", item.id);
        assert!(item.apoio.is_some(), "{} sem apoio", item.id);
        assert!(item.medida_mm.is_some(), "{} sem medida_mm", item.id);
    }
}

#[test]
fn pasta_instalada_do_repositorio_confere_quando_existe() {
    let raiz = raiz_do_acervo();
    if !raiz.join("ceus").is_dir() {
        eprintln!(
            "aviso: acervo/ceus/ não existe (o ZIP da release não foi baixado); \
             a conferência completa da pasta fica para depois do download"
        );
        return;
    }
    let acervo = Acervo::abrir(&raiz).expect("a pasta do repositório abre");
    let problemas = acervo.conferir(Conferencia::Completa);
    assert!(problemas.is_empty(), "problemas na pasta: {problemas:?}");
}
