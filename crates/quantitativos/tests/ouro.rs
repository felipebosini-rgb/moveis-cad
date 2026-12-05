//! Arquivos de ouro: o mesmo projeto e o mesmo perfil geram sempre os mesmos bytes.
//!
//! Os arquivos ficam em `tests/dados/<perfil>/`. Para regravar (e explicar no PR por quê):
//! `ATUALIZAR_OURO=1 cargo test -p quantitativos --test ouro`.

mod comum;

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use quantitativos::{ExportacaoQuantitativos, PerfilQuantitativos, exportar, perfis_de_fabrica};

/// Pasta do ouro de cada perfil de fábrica, na ordem de `perfis_de_fabrica()`.
const PASTAS: [&str; 2] = ["medicao-exata", "criterio-tcpo"];

fn perfil(i: usize) -> PerfilQuantitativos {
    perfis_de_fabrica().remove(i)
}

fn exportar_exemplo(perfil: &PerfilQuantitativos) -> ExportacaoQuantitativos {
    exportar(&comum::exemplo(), perfil).unwrap_or_else(|e| panic!("{e}"))
}

fn pasta_do_ouro(pasta: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("dados")
        .join(pasta)
}

fn atualizar() -> bool {
    std::env::var_os("ATUALIZAR_OURO").is_some_and(|v| v == "1")
}

fn conferir_pasta(pasta: &str, e: &ExportacaoQuantitativos) {
    let dir = pasta_do_ouro(pasta);
    if atualizar() {
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("criar pasta do ouro");
        for (nome, bytes) in &e.arquivos {
            fs::write(dir.join(nome), bytes).expect("gravar ouro");
        }
        return;
    }
    // Nem arquivo a mais nem a menos.
    let no_disco: BTreeSet<String> = fs::read_dir(&dir)
        .unwrap_or_else(|err| panic!("sem pasta de ouro {pasta}: {err}"))
        .map(|f| {
            f.expect("entrada")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    let gerados: BTreeSet<String> = e.arquivos.keys().cloned().collect();
    assert_eq!(no_disco, gerados, "arquivos do ouro de {pasta}");
    for (nome, bytes) in &e.arquivos {
        let ouro = fs::read(dir.join(nome)).unwrap_or_else(|err| panic!("sem ouro {nome}: {err}"));
        assert!(
            ouro == *bytes,
            "{pasta}/{nome} difere do ouro.\n--- ouro ---\n{}\n--- gerado ---\n{}",
            String::from_utf8_lossy(&ouro),
            String::from_utf8_lossy(bytes)
        );
    }
}

#[test]
fn arquivos_de_ouro_dos_perfis_de_fabrica() {
    for (i, pasta) in PASTAS.iter().enumerate() {
        let p = perfil(i);
        let e = exportar_exemplo(&p);
        assert_eq!(
            e.arquivos.keys().map(String::as_str).collect::<Vec<_>>(),
            [
                "acabamentos.csv",
                "areas.csv",
                "esquadrias.csv",
                "paredes.csv",
                "quantitativos.xlsx",
                "reforma.csv",
                "resumo-acabamentos.csv",
                "resumo.txt",
            ]
        );
        conferir_pasta(pasta, &e);
    }
}

#[test]
fn mesma_entrada_mesmos_bytes() {
    let projeto = comum::exemplo();
    for i in 0..PASTAS.len() {
        let p = perfil(i);
        let a = exportar(&projeto, &p).expect("a");
        let b = exportar(&projeto, &p).expect("b");
        assert_eq!(a.arquivos, b.arquivos);
    }
}

#[test]
fn projeto_remontado_com_outros_ids_da_os_mesmos_bytes() {
    // Os identificadores são aleatórios a cada montagem: nenhuma saída pode depender deles.
    for i in 0..PASTAS.len() {
        let p = perfil(i);
        let a = exportar(&comum::exemplo(), &p).expect("a");
        let b = exportar(&comum::exemplo(), &p).expect("b");
        assert_eq!(a.arquivos, b.arquivos);
    }
}

#[test]
fn os_dois_perfis_medem_diferente_a_mesma_obra() {
    let exato = exportar_exemplo(&perfil(0));
    let tcpo = exportar_exemplo(&perfil(1));
    // A janela de 3 m² da sala só tem 1 m² descontado pelo critério TCPO.
    assert_ne!(
        exato.arquivos["acabamentos.csv"],
        tcpo.arquivos["acabamentos.csv"]
    );
    assert_ne!(exato.arquivos["paredes.csv"], tcpo.arquivos["paredes.csv"]);
    // O que não depende do critério sai igual.
    assert_eq!(exato.arquivos["areas.csv"], tcpo.arquivos["areas.csv"]);
    assert_eq!(
        exato.arquivos["resumo-acabamentos.csv"],
        tcpo.arquivos["resumo-acabamentos.csv"]
    );
}

#[test]
fn o_exemplo_nao_gera_avisos_e_nao_mistura_os_niveis() {
    let e = exportar_exemplo(&perfil(0));
    let avisos: Vec<String> = e
        .quantitativos
        .avisos
        .iter()
        .map(|a| a.codigo.to_string())
        .collect();
    // A porta a demolir, solta no meio da sala, nunca desconta do estado final: sem QT003.
    // Nada de QT005 apesar das plantas sobrepostas em dois níveis, e nenhum outro aviso
    // (piso e forro previstos em todos os cômodos, divisas fechadas por parede).
    assert!(avisos.is_empty(), "{:?}", e.quantitativos.avisos);
}
