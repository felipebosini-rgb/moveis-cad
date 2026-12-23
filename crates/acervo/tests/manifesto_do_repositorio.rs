//! O manifesto de verdade, no repositório: `acervo/acervo.json`, os textos de licença e o céu Quarry.

use std::fs;
use std::path::{Path, PathBuf};

use acervo::{Acervo, Categoria, Conferencia, Papel, ler_manifesto, sha256_hex};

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
    assert!(!objetos.is_empty(), "o acervo tem objetos");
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

fn raiz_dos_objetos() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../acervo-objetos")
}

#[test]
fn manifesto_dos_objetos_do_repositorio_valida_e_esta_no_formato_canonico() {
    let raiz = raiz_dos_objetos();
    let bytes = fs::read(raiz.join("acervo.json")).expect("acervo-objetos/acervo.json existe");
    let manifesto = ler_manifesto(&bytes).expect("o manifesto de objetos do repositório é válido");
    assert!(!manifesto.itens.is_empty(), "o pacote de objetos tem itens");

    // Mesmo critério do manifesto principal: formato canônico do serde_json, comparado com LF.
    let canonico = serde_json::to_string_pretty(&manifesto).expect("serializa");
    let texto = String::from_utf8(bytes)
        .expect("UTF-8")
        .replace("\r\n", "\n");
    assert_eq!(
        texto.trim_end(),
        canonico,
        "acervo-objetos/acervo.json fora do formato canônico (regrave a partir do próprio manifesto)"
    );

    for relativo in ["LICENCAS/CC0-1.0.txt", "LICENCAS/Apache-2.0.txt"] {
        assert!(raiz.join(relativo).is_file(), "falta {relativo}");
    }
}

#[test]
fn todo_objeto_do_pacote_de_objetos_do_repositorio_tem_campos_e_arquivos() {
    let bytes = fs::read(raiz_dos_objetos().join("acervo.json"))
        .expect("acervo-objetos/acervo.json existe");
    let manifesto = ler_manifesto(&bytes).expect("o manifesto de objetos do repositório é válido");
    for item in &manifesto.itens {
        assert_eq!(
            item.categoria,
            Categoria::Objeto,
            "{} não é objeto",
            item.id
        );
        assert!(item.subcategoria.is_some(), "{} sem subcategoria", item.id);
        assert!(item.apoio.is_some(), "{} sem apoio", item.id);
        assert!(item.medida_mm.is_some(), "{} sem medida_mm", item.id);
        assert_eq!(
            item.licenca, "CC0-1.0",
            "{} com licença fora do pacote",
            item.id
        );
        let miniaturas = item
            .arquivos
            .iter()
            .filter(|arquivo| arquivo.papel == Papel::Miniatura)
            .count();
        assert_eq!(
            miniaturas, 1,
            "{} precisa de exatamente uma miniatura",
            item.id
        );
    }
}

#[test]
fn pasta_de_objetos_do_repositorio_confere_quando_existe() {
    let raiz = raiz_dos_objetos();
    if !raiz.join("objetos").is_dir() {
        eprintln!(
            "aviso: acervo-objetos/objetos/ não existe (os objetos ficam no ZIP da release, fora do Git); \
             a conferência completa da pasta fica para depois do download"
        );
        return;
    }
    let acervo = Acervo::abrir(&raiz).expect("a pasta de objetos do repositório abre");
    let problemas = acervo.conferir(Conferencia::Completa);
    assert!(
        problemas.is_empty(),
        "problemas na pasta de objetos: {problemas:?}"
    );
}

fn raiz_do_extra() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../acervo-extra")
}

#[test]
fn manifesto_do_extra_do_repositorio_valida_e_esta_no_formato_canonico() {
    let raiz = raiz_do_extra();
    let bytes = fs::read(raiz.join("acervo.json")).expect("acervo-extra/acervo.json existe");
    let manifesto = ler_manifesto(&bytes).expect("o manifesto extra do repositório é válido");
    assert!(!manifesto.itens.is_empty(), "o pacote extra tem itens");
    assert_eq!(
        manifesto.versao, "acervo-extra-v1",
        "versão do pacote extra"
    );

    // Mesmo critério dos outros manifestos: formato canônico do serde_json, comparado com LF.
    let canonico = serde_json::to_string_pretty(&manifesto).expect("serializa");
    let texto = String::from_utf8(bytes)
        .expect("UTF-8")
        .replace("\r\n", "\n");
    assert_eq!(
        texto.trim_end(),
        canonico,
        "acervo-extra/acervo.json fora do formato canônico (regrave a partir do próprio manifesto)"
    );

    assert!(
        raiz.join("LICENCAS/CC-BY-4.0.txt").is_file(),
        "falta o texto da CC-BY-4.0 em acervo-extra/LICENCAS/"
    );

    // O registro da release tem de apontar para o ZIP desta versão.
    let release: serde_json::Value = serde_json::from_slice(
        &fs::read(raiz.join("release.json")).expect("acervo-extra/release.json existe"),
    )
    .expect("release.json é JSON");
    assert_eq!(
        release["versao"],
        manifesto.versao.as_str(),
        "versão da release"
    );
    assert_eq!(
        release["arquivo"],
        format!("{}.zip", manifesto.versao).as_str(),
        "arquivo da release"
    );
    assert!(
        release["sha256"].as_str().is_some_and(|s| s.len() == 64),
        "sha256 da release com 64 caracteres"
    );
    assert!(
        release["bytes"].as_u64().is_some_and(|b| b > 0),
        "bytes da release"
    );
}

#[test]
fn todo_item_do_pacote_extra_do_repositorio_e_objeto_cc_by_com_credito() {
    let bytes =
        fs::read(raiz_do_extra().join("acervo.json")).expect("acervo-extra/acervo.json existe");
    let manifesto = ler_manifesto(&bytes).expect("o manifesto extra do repositório é válido");
    for item in &manifesto.itens {
        assert_eq!(
            item.categoria,
            Categoria::Objeto,
            "{} não é objeto",
            item.id
        );
        assert_eq!(
            item.licenca, "CC-BY-4.0",
            "{} com licença fora do pacote extra",
            item.id
        );
        assert!(item.subcategoria.is_some(), "{} sem subcategoria", item.id);
        assert!(item.apoio.is_some(), "{} sem apoio", item.id);
        assert!(item.medida_mm.is_some(), "{} sem medida_mm", item.id);
        assert!(
            item.titulo_original.is_some(),
            "{} sem título original",
            item.id
        );
        assert!(
            !item.alterado.trim().is_empty(),
            "{} sem descrição de alteração",
            item.id
        );
        let miniaturas = item
            .arquivos
            .iter()
            .filter(|arquivo| arquivo.papel == Papel::Miniatura)
            .count();
        assert_eq!(
            miniaturas, 1,
            "{} precisa de exatamente uma miniatura",
            item.id
        );
    }
}
