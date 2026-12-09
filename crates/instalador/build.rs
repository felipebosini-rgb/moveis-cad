//! Copia o pacote do programa (ZIP) para `OUT_DIR`, para o binário embuti-lo com `include_bytes!`.
//!
//! A origem vem da variável `AXARQ_PACOTE_INSTALADOR` (o caminho do ZIP gerado pelo
//! `empacotar`). Sem ela, embute um ZIP vazio: é o "instalador de desenvolvimento", que só
//! funciona com `--pacote`.

use std::path::PathBuf;

/// Um ZIP sem entradas: só o registro do fim do diretório central (22 bytes).
const ZIP_VAZIO: [u8; 22] = [
    0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

fn main() {
    // A janela do instalador (`ui/instalador.slint`); gera `JanelaInstalador` no `include_modules!`.
    slint_build::compile("ui/instalador.slint")
        .expect("falha ao compilar a interface Slint do instalador");

    println!("cargo:rerun-if-env-changed=AXARQ_PACOTE_INSTALADOR");
    let saida = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR definido pelo cargo"))
        .join("pacote.zip");
    match std::env::var_os("AXARQ_PACOTE_INSTALADOR") {
        Some(origem) => {
            let origem = PathBuf::from(origem);
            println!("cargo:rerun-if-changed={}", origem.display());
            std::fs::copy(&origem, &saida).unwrap_or_else(|e| {
                panic!("não foi possível copiar o pacote {}: {e}", origem.display())
            });
        }
        None => std::fs::write(&saida, ZIP_VAZIO).expect("gravar o pacote vazio em OUT_DIR"),
    }
}
