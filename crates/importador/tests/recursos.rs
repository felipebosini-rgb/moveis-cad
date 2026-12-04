//! Testes de `importador::recursos`: leitura de arquivos externos sem sair da pasta.

use importador::recursos::{
    ErroRecurso, Recursos, RecursosDaPasta, RecursosEmMemoria, SemRecursos,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// Pasta temporária com nome único, apagada ao sair de escopo.
struct PastaTemporaria(PathBuf);

impl PastaTemporaria {
    fn nova() -> Self {
        static CONTADOR: AtomicU32 = AtomicU32::new(0);
        let n = CONTADOR.fetch_add(1, Ordering::SeqCst);
        let caminho =
            std::env::temp_dir().join(format!("importador-recursos-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&caminho);
        fs::create_dir_all(&caminho).expect("criar pasta temporária");
        Self(caminho)
    }

    fn caminho(&self) -> &Path {
        &self.0
    }

    fn arquivo(&self, nome: &str, bytes: &[u8]) {
        let destino = self.0.join(nome);
        if let Some(pai) = destino.parent() {
            fs::create_dir_all(pai).expect("criar subpasta");
        }
        fs::write(destino, bytes).expect("gravar arquivo");
    }
}

impl Drop for PastaTemporaria {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const GRANDE: usize = 1 << 20;

// ---------------------------------------------------------------------------
// SemRecursos e RecursosEmMemoria
// ---------------------------------------------------------------------------

#[test]
fn sem_recursos_nunca_encontra() {
    assert_eq!(
        SemRecursos.ler("a.bin", GRANDE),
        Err(ErroRecurso::NaoEncontrado)
    );
}

#[test]
fn em_memoria_devolve_os_bytes_dados() {
    let recursos = RecursosEmMemoria::novo()
        .com("a.bin", vec![1, 2, 3])
        .com("texturas/madeira.png", vec![9]);
    assert_eq!(recursos.ler("a.bin", GRANDE), Ok(vec![1, 2, 3]));
    assert_eq!(recursos.ler("texturas/madeira.png", GRANDE), Ok(vec![9]));
    assert_eq!(
        recursos.ler("outro.bin", GRANDE),
        Err(ErroRecurso::NaoEncontrado)
    );
    assert_eq!(
        RecursosEmMemoria::novo().ler("a.bin", GRANDE),
        Err(ErroRecurso::NaoEncontrado)
    );
}

#[test]
fn em_memoria_respeita_o_tamanho_maximo() {
    let recursos = RecursosEmMemoria::novo().com("a.bin", vec![0; 10]);
    assert_eq!(recursos.ler("a.bin", 10), Ok(vec![0; 10]));
    assert_eq!(
        recursos.ler("a.bin", 9),
        Err(ErroRecurso::GrandeDemais { maximo: 9 })
    );
}

#[test]
fn em_memoria_normaliza_o_nome_como_a_pasta() {
    let recursos = RecursosEmMemoria::novo().com("sub/a.bin", vec![7]);
    assert_eq!(recursos.ler("sub\\a.bin", GRANDE), Ok(vec![7]));
    assert_eq!(recursos.ler("./sub//a.bin", GRANDE), Ok(vec![7]));
    assert_eq!(
        recursos.ler("../sub/a.bin", GRANDE),
        Err(ErroRecurso::ForaDaPasta)
    );
    assert_eq!(
        recursos.ler("/sub/a.bin", GRANDE),
        Err(ErroRecurso::ForaDaPasta)
    );
}

// ---------------------------------------------------------------------------
// RecursosDaPasta
// ---------------------------------------------------------------------------

#[test]
fn le_arquivo_da_pasta_e_de_subpasta() {
    let pasta = PastaTemporaria::nova();
    pasta.arquivo("a.bin", &[1, 2, 3]);
    pasta.arquivo("texturas/madeira.png", &[4, 5]);
    let recursos = RecursosDaPasta::nova(pasta.caminho());
    assert_eq!(recursos.ler("a.bin", GRANDE), Ok(vec![1, 2, 3]));
    assert_eq!(recursos.ler("texturas/madeira.png", GRANDE), Ok(vec![4, 5]));
    // Aceita o que é equivalente e não sai da pasta.
    assert_eq!(recursos.ler("./a.bin", GRANDE), Ok(vec![1, 2, 3]));
    assert_eq!(
        recursos.ler("texturas//madeira.png", GRANDE),
        Ok(vec![4, 5])
    );
}

#[test]
fn barra_invertida_vira_barra() {
    let pasta = PastaTemporaria::nova();
    pasta.arquivo("texturas/madeira.png", &[4, 5]);
    let recursos = RecursosDaPasta::nova(pasta.caminho());
    assert_eq!(
        recursos.ler("texturas\\madeira.png", GRANDE),
        Ok(vec![4, 5])
    );
}

#[test]
fn nome_com_espaco_e_acento() {
    let pasta = PastaTemporaria::nova();
    pasta.arquivo("minha textura é boa.png", &[1]);
    let recursos = RecursosDaPasta::nova(pasta.caminho());
    assert_eq!(recursos.ler("minha textura é boa.png", GRANDE), Ok(vec![1]));
}

#[test]
fn arquivo_inexistente() {
    let pasta = PastaTemporaria::nova();
    let recursos = RecursosDaPasta::nova(pasta.caminho());
    assert_eq!(
        recursos.ler("nao_existe.bin", GRANDE),
        Err(ErroRecurso::NaoEncontrado)
    );
    assert_eq!(recursos.ler("", GRANDE), Err(ErroRecurso::NaoEncontrado));
    assert_eq!(recursos.ler(".", GRANDE), Err(ErroRecurso::NaoEncontrado));
}

#[test]
fn pasta_inexistente() {
    let pasta = PastaTemporaria::nova();
    let recursos = RecursosDaPasta::nova(pasta.caminho().join("nao_existe"));
    assert_eq!(
        recursos.ler("a.bin", GRANDE),
        Err(ErroRecurso::NaoEncontrado)
    );
}

#[test]
fn diretorio_nao_e_arquivo() {
    let pasta = PastaTemporaria::nova();
    fs::create_dir_all(pasta.caminho().join("sub")).unwrap();
    let recursos = RecursosDaPasta::nova(pasta.caminho());
    assert!(matches!(
        recursos.ler("sub", GRANDE),
        Err(ErroRecurso::Es(_))
    ));
}

#[test]
fn recusa_componente_ponto_ponto() {
    let pasta = PastaTemporaria::nova();
    // O arquivo existe fora da subpasta, mas `..` é recusado mesmo assim.
    pasta.arquivo("segredo.bin", &[1]);
    pasta.arquivo("modelo/a.bin", &[2]);
    let recursos = RecursosDaPasta::nova(pasta.caminho().join("modelo"));
    for nome in [
        "../segredo.bin",
        "..\\segredo.bin",
        "..",
        "texturas/../../segredo.bin",
        "a.bin/../../segredo.bin",
    ] {
        assert_eq!(
            recursos.ler(nome, GRANDE),
            Err(ErroRecurso::ForaDaPasta),
            "{nome}"
        );
    }
}

#[test]
fn recusa_caminho_absoluto() {
    let pasta = PastaTemporaria::nova();
    pasta.arquivo("a.bin", &[1]);
    let recursos = RecursosDaPasta::nova(pasta.caminho().join("vazia"));
    let absoluto = pasta.caminho().join("a.bin");
    let absoluto = absoluto.to_string_lossy().to_string();
    assert_eq!(
        recursos.ler(&absoluto, GRANDE),
        Err(ErroRecurso::ForaDaPasta)
    );
    for nome in [
        "/etc/passwd",
        "\\\\servidor\\pasta\\a.bin",
        "\\a.bin",
        "//a.bin",
    ] {
        assert_eq!(
            recursos.ler(nome, GRANDE),
            Err(ErroRecurso::ForaDaPasta),
            "{nome}"
        );
    }
}

#[test]
fn recusa_letra_de_unidade() {
    let pasta = PastaTemporaria::nova();
    let recursos = RecursosDaPasta::nova(pasta.caminho());
    for nome in ["C:\\modelo\\a.bin", "c:/a.bin", "D:a.bin", "Z:"] {
        assert_eq!(
            recursos.ler(nome, GRANDE),
            Err(ErroRecurso::ForaDaPasta),
            "{nome}"
        );
    }
}

#[test]
fn nome_com_nul_nao_e_lido() {
    let pasta = PastaTemporaria::nova();
    pasta.arquivo("a.bin", &[1]);
    let recursos = RecursosDaPasta::nova(pasta.caminho());
    assert!(recursos.ler("a.bin\0.png", GRANDE).is_err());
}

#[cfg(unix)]
#[test]
fn recusa_link_simbolico_para_fora_da_pasta() {
    use std::os::unix::fs::symlink;
    let pasta = PastaTemporaria::nova();
    pasta.arquivo("segredo.bin", &[1]);
    pasta.arquivo("modelo/a.bin", &[2]);
    symlink(
        pasta.caminho().join("segredo.bin"),
        pasta.caminho().join("modelo/atalho.bin"),
    )
    .unwrap();
    symlink(pasta.caminho(), pasta.caminho().join("modelo/pasta_fora")).unwrap();
    let recursos = RecursosDaPasta::nova(pasta.caminho().join("modelo"));
    assert_eq!(
        recursos.ler("atalho.bin", GRANDE),
        Err(ErroRecurso::ForaDaPasta)
    );
    assert_eq!(
        recursos.ler("pasta_fora/segredo.bin", GRANDE),
        Err(ErroRecurso::ForaDaPasta)
    );
    // O que está dentro continua sendo lido.
    assert_eq!(recursos.ler("a.bin", GRANDE), Ok(vec![2]));
}

#[cfg(unix)]
#[test]
fn aceita_link_simbolico_que_fica_dentro_da_pasta() {
    use std::os::unix::fs::symlink;
    let pasta = PastaTemporaria::nova();
    pasta.arquivo("real/a.bin", &[2]);
    symlink(pasta.caminho().join("real"), pasta.caminho().join("atalho")).unwrap();
    let recursos = RecursosDaPasta::nova(pasta.caminho());
    assert_eq!(recursos.ler("atalho/a.bin", GRANDE), Ok(vec![2]));
}

#[test]
fn arquivo_grande_demais() {
    let pasta = PastaTemporaria::nova();
    pasta.arquivo("a.bin", &[0; 100]);
    let recursos = RecursosDaPasta::nova(pasta.caminho());
    assert_eq!(recursos.ler("a.bin", 100), Ok(vec![0; 100]));
    assert_eq!(
        recursos.ler("a.bin", 99),
        Err(ErroRecurso::GrandeDemais { maximo: 99 })
    );
    assert_eq!(
        recursos.ler("a.bin", 0),
        Err(ErroRecurso::GrandeDemais { maximo: 0 })
    );
}

#[test]
fn arquivo_vazio_cabe_em_maximo_zero() {
    let pasta = PastaTemporaria::nova();
    pasta.arquivo("vazio.bin", &[]);
    let recursos = RecursosDaPasta::nova(pasta.caminho());
    assert_eq!(recursos.ler("vazio.bin", 0), Ok(Vec::new()));
}

// ---------------------------------------------------------------------------
// Mensagens
// ---------------------------------------------------------------------------

#[test]
fn mensagens_em_portugues() {
    let erros = [
        ErroRecurso::NaoEncontrado,
        ErroRecurso::ForaDaPasta,
        ErroRecurso::GrandeDemais { maximo: 10 },
        ErroRecurso::Es("sem permissão".to_string()),
    ];
    for erro in erros {
        let texto = erro.to_string();
        assert!(texto.ends_with('.'), "{texto}");
        let _: &dyn std::error::Error = &erro;
    }
    assert!(
        ErroRecurso::GrandeDemais { maximo: 10 }
            .to_string()
            .contains("10")
    );
    assert!(
        ErroRecurso::Es("sem permissão".to_string())
            .to_string()
            .contains("sem permissão")
    );
}
