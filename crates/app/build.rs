//! Compila a interface Slint e, no Windows, embute o ícone da marca no `.exe` (ícone 0).
//!
//! O ícone vem de `icones/marca/axiordos-arq.ico` e vira um `.res` gerado pelo `build_icone.rs`
//! (compartilhado com o instalador). MSVC: o `.res` entra direto no link. GNU: o `.res` é
//! convertido pelo `windres` em um objeto; sem `windres` só sai um aviso, e o `.exe` fica sem ícone.

use std::path::PathBuf;
use std::process::Command;

#[path = "build_icone.rs"]
mod build_icone;

/// Ferramentas que testam o `windres` do MinGW, na ordem de preferência.
const WINDRES: [&str; 2] = ["x86_64-w64-mingw32-windres", "windres"];

fn main() {
    slint_build::compile("ui/principal.slint").expect("falha ao compilar a interface Slint");
    embutir_icone();
}

/// Gera `OUT_DIR/icone.res` a partir do `.ico` da marca e o liga ao executável (só no Windows).
fn embutir_icone() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let ico = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"))
        .join("icones")
        .join("marca")
        .join("axiordos-arq.ico");
    println!("cargo:rerun-if-changed={}", ico.display());
    let dados = std::fs::read(&ico)
        .unwrap_or_else(|e| panic!("não foi possível ler o ícone {}: {e}", ico.display()));
    let res = build_icone::res_do_ico(&dados)
        .unwrap_or_else(|e| panic!("ícone {} inválido: {e}", ico.display()));
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR definido pelo cargo"));
    let res_arquivo = out_dir.join("icone.res");
    std::fs::write(&res_arquivo, &res).expect("gravar icone.res em OUT_DIR");

    match std::env::var("CARGO_CFG_TARGET_ENV").as_deref() {
        Ok("msvc") => println!("cargo:rustc-link-arg-bins={}", res_arquivo.display()),
        Ok("gnu") => {
            let windres = WINDRES.iter().find(|ferramenta| {
                Command::new(ferramenta)
                    .arg("--version")
                    .output()
                    .map(|saida| saida.status.success())
                    .unwrap_or(false)
            });
            let Some(windres) = windres else {
                println!(
                    "cargo:warning=windres do MinGW não encontrado: o .exe sai sem o ícone da marca"
                );
                return;
            };
            let objeto = out_dir.join("icone.o");
            let resultado = Command::new(windres)
                .args(["-J", "res", "-O", "coff", "-i"])
                .arg(&res_arquivo)
                .arg("-o")
                .arg(&objeto)
                .output();
            match resultado {
                Ok(saida) if saida.status.success() => {
                    println!("cargo:rustc-link-arg-bins={}", objeto.display());
                }
                Ok(saida) => panic!(
                    "windres falhou ao converter o ícone ({}): {}",
                    saida.status,
                    String::from_utf8_lossy(&saida.stderr).trim()
                ),
                Err(e) => panic!("não foi possível rodar {windres}: {e}"),
            }
        }
        _ => {}
    }
}
