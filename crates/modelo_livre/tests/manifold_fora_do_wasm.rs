//! A biblioteca manifold-rust só entra fora do wasm: o bloco `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]`
//! do `Cargo.toml` do modelo_livre. O `cargo check` de wasm não acusaria a mudança, porque, se a linha saísse dali, a
//! biblioteca simplesmente não seria compilada no wasm e nenhum erro apareceria. Este teste lê o `Cargo.toml` como texto
//! (sem pacote novo) e confere que a linha `manifold-rust` está nessa seção, e só nela.

const SECAO_FORA_DO_WASM: &str = "[target.'cfg(not(target_arch = \"wasm32\"))'.dependencies]";

#[test]
fn manifold_rust_so_entra_fora_do_wasm() {
    let texto = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .expect("o Cargo.toml do modelo_livre tem de ser lido como texto");

    // Para cada linha que começa com `manifold-rust`, guarda a seção em que ela está (a última linha que começa com `[`).
    let mut secao_atual = String::new();
    let mut secoes_das_linhas = Vec::new();
    for linha in texto.lines() {
        let inicio = linha.trim_start();
        if inicio.starts_with('[') {
            secao_atual = linha.trim().to_string();
        } else if inicio.starts_with("manifold-rust") {
            secoes_das_linhas.push(secao_atual.clone());
        }
    }

    assert_eq!(
        secoes_das_linhas,
        vec![SECAO_FORA_DO_WASM.to_string()],
        "a linha `manifold-rust` tem de existir uma vez só, na seção fora do wasm"
    );
}
