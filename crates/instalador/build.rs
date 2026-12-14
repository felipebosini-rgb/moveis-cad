//! Copia o pacote do programa (ZIP) para `OUT_DIR`, para o binário embuti-lo com `include_bytes!`.
//!
//! A origem vem da variável `AXARQ_PACOTE_INSTALADOR` (o caminho do ZIP gerado pelo
//! `empacotar`). Sem ela, embute um ZIP vazio: é o "instalador de desenvolvimento", que só
//! funciona com `--pacote`.
//!
//! Também embute o manifesto `windows/instalador.manifest` no `.exe` (só no Windows): nível
//! `asInvoker`, DPI, Common Controls v6 e UTF-8. Sem ele, o Windows pede UAC sozinho para o nome
//! que contém "instal" (detecção de instalador).

use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "../app/build_icone.rs"]
mod build_icone;

/// Um ZIP sem entradas: só o registro do fim do diretório central (22 bytes).
const ZIP_VAZIO: [u8; 22] = [
    0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

/// Ferramentas que testam o `windres` do MinGW, na ordem de preferência.
const WINDRES: [&str; 2] = ["x86_64-w64-mingw32-windres", "windres"];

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

    embutir_manifesto();
    embutir_icone();
}

/// Ícone da marca: o mesmo do programa (`crates/app/icones/marca`).
fn caminho_icone() -> PathBuf {
    PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR definido pelo cargo"),
    )
    .join("..")
    .join("app")
    .join("icones")
    .join("marca")
    .join("axiordos-arq.ico")
}

/// Embute o ícone da marca como ícone 0 do `.exe` (só no Windows). MSVC: o `.res` gerado pelo
/// `build_icone` entra direto no link. GNU: a linha `1 ICON` vai no mesmo `.rc` do manifesto
/// (ver `embutir_com_windres`), e nada é feito aqui.
fn embutir_icone() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let ico = caminho_icone();
    println!("cargo:rerun-if-changed={}", ico.display());
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let dados = std::fs::read(&ico)
        .unwrap_or_else(|e| panic!("não foi possível ler o ícone {}: {e}", ico.display()));
    let res = build_icone::res_do_ico(&dados)
        .unwrap_or_else(|e| panic!("ícone {} inválido: {e}", ico.display()));
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR definido pelo cargo"));
    let res_arquivo = out_dir.join("icone.res");
    std::fs::write(&res_arquivo, &res).expect("gravar icone.res em OUT_DIR");
    println!("cargo:rustc-link-arg-bins={}", res_arquivo.display());
}

/// Embute `windows/instalador.manifest` no executável do Windows, conforme o toolchain.
fn embutir_manifesto() {
    let manifesto = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR definido pelo cargo"),
    )
    .join("windows")
    .join("instalador.manifest");
    println!("cargo:rerun-if-changed={}", manifesto.display());

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    match std::env::var("CARGO_CFG_TARGET_ENV").as_deref() {
        // MSVC: o link.exe aceita o manifesto direto. `/MANIFESTUAC:NO` impede um `trustInfo`
        // próprio do linker (o nosso manifesto já tem o nível `asInvoker`). `/DEPENDENTLOADFLAG`
        // faz as DLLs importadas (d3d12, dxgi, dwmapi...) saírem só de System32 (B2).
        Ok("msvc") => {
            println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
            println!(
                "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
                manifesto.display()
            );
            println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:NO");
            println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
        }
        // GNU: o manifesto vai num recurso (tipo 24 = RT_MANIFEST) compilado pelo windres.
        Ok("gnu") => embutir_com_windres(&manifesto),
        _ => {}
    }
}

/// Variável que deixa o build de Windows seguir sem o `windres` (só para desenvolvimento). Sem ela,
/// o `.exe` sairia sem `asInvoker` e o Windows o elevaria pelo nome, o que não pode acontecer num
/// instalador de release (I10).
const VAR_SEM_WINDRES: &str = "AXARQ_PERMITIR_SEM_WINDRES";

fn embutir_com_windres(manifesto: &Path) {
    println!("cargo:rerun-if-env-changed={VAR_SEM_WINDRES}");
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR definido pelo cargo"));
    let rc = out_dir.join("instalador.rc");
    let objeto = out_dir.join("manifesto.o");
    // O caminho entra entre aspas no .rc; o windres lê barras `/` sem escape.
    let caminho = manifesto.to_string_lossy().replace('\\', "/");
    // O ícone (`1 ICON`) vai no mesmo .rc: o windres lê o .ico direto, sem o `.res` do MSVC.
    let ico = caminho_icone().to_string_lossy().replace('\\', "/");
    if let Err(e) = std::fs::write(&rc, format!("1 24 \"{caminho}\"\n1 ICON \"{ico}\"\n")) {
        println!(
            "cargo:warning=não foi possível gravar {}: {e}",
            rc.display()
        );
        return;
    }

    let windres = WINDRES.iter().find(|ferramenta| {
        Command::new(ferramenta)
            .arg("--version")
            .output()
            .map(|saida| saida.status.success())
            .unwrap_or(false)
    });
    let Some(windres) = windres else {
        if std::env::var_os(VAR_SEM_WINDRES).is_some() {
            println!(
                "cargo:warning=windres do MinGW não encontrado: o .exe sai sem o manifesto (sem asInvoker); permitido por {VAR_SEM_WINDRES}"
            );
            return;
        }
        panic!(
            "windres do MinGW não encontrado: sem ele o instalador.exe sai sem o manifesto (sem asInvoker) e o Windows o eleva pelo nome. Instale o binutils do MinGW, ou defina {VAR_SEM_WINDRES} só para desenvolvimento."
        );
    };

    let resultado = Command::new(windres)
        .args(["-O", "coff", "-i"])
        .arg(&rc)
        .arg("-o")
        .arg(&objeto)
        .output();
    match resultado {
        Ok(saida) if saida.status.success() => {
            println!("cargo:rustc-link-arg-bins={}", objeto.display());
        }
        Ok(saida) => panic!(
            "windres falhou ao compilar o manifesto ({}): {}",
            saida.status,
            String::from_utf8_lossy(&saida.stderr).trim()
        ),
        Err(e) => panic!("não foi possível rodar {windres}: {e}"),
    }
}
