//! `gravar_pasta` com a exportação do projeto de exemplo, em pasta temporária.

mod comum;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use quantitativos::{exportar, gravar_pasta, perfis_de_fabrica};

/// Pasta temporária de nome único (processo + contador), apagada ao sair do teste.
struct PastaTemporaria(PathBuf);

impl PastaTemporaria {
    fn nova() -> Self {
        static CONTADOR: AtomicU32 = AtomicU32::new(0);
        let n = CONTADOR.fetch_add(1, Ordering::SeqCst);
        let p = std::env::temp_dir().join(format!(
            "axiordos-quantitativos-gravar-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&p);
        PastaTemporaria(p)
    }
}

impl Drop for PastaTemporaria {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn nome(pasta: &Path) -> String {
    pasta.file_name().unwrap().to_string_lossy().into_owned()
}

#[test]
fn grava_todos_os_arquivos_byte_a_byte_e_nunca_sobrescreve() {
    let raiz = PastaTemporaria::nova();
    let perfil = perfis_de_fabrica().remove(0);
    let e = exportar(&comum::exemplo(), &perfil).expect("exporta");

    let a = gravar_pasta(&raiz.0, "Casa Silva: reforma", &perfil, "2026-12-04", &e).expect("1");
    assert_eq!(
        nome(&a),
        "Casa Silva_ reforma-quantitativos-Medição exata-2026-12-04"
    );
    for (relativo, bytes) in &e.arquivos {
        assert_eq!(
            &fs::read(a.join(relativo)).expect(relativo),
            bytes,
            "{relativo}"
        );
    }
    let no_disco = fs::read_dir(&a).unwrap().count();
    assert_eq!(no_disco, e.arquivos.len());

    // Segunda e terceira gravações: pastas novas, a primeira intacta.
    let marca = a.join("areas.csv");
    let antes = fs::read(&marca).unwrap();
    let b = gravar_pasta(&raiz.0, "Casa Silva: reforma", &perfil, "2026-12-04", &e).expect("2");
    let c = gravar_pasta(&raiz.0, "Casa Silva: reforma", &perfil, "2026-12-04", &e).expect("3");
    assert_eq!(nome(&b), format!("{}-2", nome(&a)));
    assert_eq!(nome(&c), format!("{}-3", nome(&a)));
    assert_eq!(fs::read(&marca).unwrap(), antes);
    assert_ne!(a, b);

    // Outra data, outra pasta, sem sufixo.
    let d = gravar_pasta(&raiz.0, "Casa Silva: reforma", &perfil, "2026-12-05", &e).expect("4");
    assert!(nome(&d).ends_with("-2026-12-05"));
}

#[test]
fn cria_a_pasta_pai_que_falta() {
    let raiz = PastaTemporaria::nova();
    let perfil = perfis_de_fabrica().remove(1);
    let e = exportar(&comum::exemplo(), &perfil).expect("exporta");
    let fundo = raiz.0.join("a").join("b");
    let pasta = gravar_pasta(&fundo, "Obra", &perfil, "2026-12-04", &e).expect("grava");
    assert!(pasta.starts_with(&fundo));
    assert!(nome(&pasta).contains("-quantitativos-Critério TCPO (excedente de 2 m²)-"));
    assert!(pasta.join("resumo.txt").is_file());
}
