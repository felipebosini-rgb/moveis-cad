//! Entrada única para FBX: detecção do formato (binário, ASCII e extensão), `ler_bytes`
//! e `ler_arquivo` com um arquivo `.fbx` de verdade.

mod fbx_comum;
use fbx_comum::*;

use importador::cena::Formato as F;
use importador::{ErroImportacao, ler_arquivo, ler_bytes};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

struct PastaTemporaria(PathBuf);

impl PastaTemporaria {
    fn nova() -> Self {
        static CONTADOR: AtomicU32 = AtomicU32::new(0);
        let n = CONTADOR.fetch_add(1, Ordering::SeqCst);
        let caminho =
            std::env::temp_dir().join(format!("importador-fbx-entrada-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&caminho);
        fs::create_dir_all(&caminho).expect("criar pasta temporária");
        Self(caminho)
    }

    fn arquivo(&self, nome: &str, bytes: &[u8]) -> PathBuf {
        let destino = self.0.join(nome);
        fs::write(&destino, bytes).expect("gravar arquivo");
        destino
    }
}

impl Drop for PastaTemporaria {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn detecta_fbx_binario_pelo_conteudo() {
    let bytes = caixa_binaria(1.0, 1.0, 1.0, 1.0);
    assert_eq!(F::detectar(None, &bytes), Some(F::Fbx));
    assert_eq!(F::detectar(Some("fbx"), &bytes), Some(F::Fbx));
    // O conteúdo vale mais que a extensão (como no glTF).
    assert_eq!(F::detectar(Some("obj"), &bytes), Some(F::Fbx));
}

#[test]
fn detecta_fbx_ascii_pelo_comentario_inicial() {
    let bytes = caixa_ascii(1.0, 1.0, 1.0, Some(1.0));
    assert_eq!(F::detectar(None, &bytes), Some(F::Fbx));
    let com_bom = [&[0xEFu8, 0xBB, 0xBF, b'\n', b' '][..], &bytes[..]].concat();
    assert_eq!(F::detectar(None, &com_bom), Some(F::Fbx));
}

#[test]
fn detecta_fbx_pela_extensao_sem_maiusculas_ou_minusculas() {
    let semelhante_a_fbx = b"qualquer coisa que nao e fbx";
    assert_eq!(F::detectar(Some("fbx"), semelhante_a_fbx), Some(F::Fbx));
    assert_eq!(F::detectar(Some("FBX"), semelhante_a_fbx), Some(F::Fbx));
    assert_eq!(F::detectar(Some("xyz"), semelhante_a_fbx), None);
}

#[test]
fn ler_bytes_com_fbx_devolve_a_cena() {
    let cena = ler_bytes(
        F::Fbx,
        &caixa_ascii(100.0, 100.0, 100.0, Some(1.0)),
        &SemRecursos,
        &Opcoes::default(),
    )
    .expect("leitura");
    assert_eq!(cena.formato, F::Fbx);
    assert_eq!(cena.mm_por_unidade, 10.0);
}

#[test]
fn ler_bytes_com_fbx_vazio_da_erro_de_fbx() {
    let erro = ler_bytes(F::Fbx, &[], &SemRecursos, &Opcoes::default()).expect_err("vazio");
    assert!(matches!(erro, ErroImportacao::Fbx(_)), "{erro:?}");
}

#[test]
fn ler_arquivo_le_um_fbx_do_disco() {
    let pasta = PastaTemporaria::nova();
    let caminho = pasta.arquivo("cubo.fbx", &caixa_binaria(100.0, 100.0, 100.0, 1.0));
    let cena = ler_arquivo(&caminho, &Opcoes::default()).expect("leitura do disco");
    assert_eq!(cena.formato, F::Fbx);
    assert!(cena.unidade_informada);
    assert_eq!(cena.malhas[0].triangulos.len(), 12);
}

#[test]
fn ler_arquivo_com_extensao_fbx_e_conteudo_ascii() {
    let pasta = PastaTemporaria::nova();
    let caminho = pasta.arquivo("cubo.fbx", &caixa_ascii(100.0, 100.0, 100.0, Some(1.0)));
    let cena = ler_arquivo(Path::new(&caminho), &Opcoes::default()).expect("leitura");
    assert_eq!(cena.formato, F::Fbx);
}

#[test]
fn formato_desconhecido_lista_o_fbx_entre_os_suportados() {
    let pasta = PastaTemporaria::nova();
    let caminho = pasta.arquivo("modelo.xyz", b"nada de 3d aqui");
    let erro = ler_arquivo(&caminho, &Opcoes::default()).expect_err("formato");
    assert!(erro.to_string().contains(".3ds e .fbx"), "{erro}");
}
