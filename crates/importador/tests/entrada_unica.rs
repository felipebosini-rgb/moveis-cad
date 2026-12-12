//! Entrada única: detecção do formato, `ler_bytes` e `ler_arquivo`.

use importador::cena::{Formato, Opcoes};
use importador::gltf::ler_glb;
use importador::recursos::SemRecursos;
use importador::{Acompanhamento, ErroImportacao, ler_arquivo, ler_bytes};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

const EXEMPLO: &[u8] = include_bytes!("dados/exemplo.glb");
const CAMINHO_EXEMPLO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/dados/exemplo.glb");

struct PastaTemporaria(PathBuf);

impl PastaTemporaria {
    fn nova() -> Self {
        static CONTADOR: AtomicU32 = AtomicU32::new(0);
        let n = CONTADOR.fetch_add(1, Ordering::SeqCst);
        let caminho =
            std::env::temp_dir().join(format!("importador-entrada-{}-{n}", std::process::id()));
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

// ---------------------------------------------------------------------------
// Formato::detectar
// ---------------------------------------------------------------------------

#[test]
fn detecta_pelo_conteudo() {
    use Formato::*;
    assert_eq!(Formato::detectar(None, b"glTF\x02\0\0\0"), Some(Glb));
    // O conteúdo vence a extensão.
    assert_eq!(Formato::detectar(Some("obj"), b"glTF\x02\0\0\0"), Some(Glb));
    assert_eq!(
        Formato::detectar(Some("3ds"), b"{\"asset\":{}}"),
        Some(Gltf)
    );
    assert_eq!(Formato::detectar(None, b"{\"asset\":{}}"), Some(Gltf));
    assert_eq!(Formato::detectar(None, b"  \n\t{\"asset\":{}}"), Some(Gltf));
    assert_eq!(
        Formato::detectar(None, b"\xEF\xBB\xBF{\"asset\":{}}"),
        Some(Gltf)
    );
    assert_eq!(Formato::detectar(None, b"\x4D\x4D\x10\0\0\0"), Some(TresDs));
    assert_eq!(
        Formato::detectar(Some("3ds"), b"\x4D\x4D\x10\0\0\0"),
        Some(TresDs)
    );
    assert_eq!(
        Formato::detectar(Some("3DS"), b"\x4D\x4D\x10\0\0\0"),
        Some(TresDs)
    );
    assert_eq!(
        Formato::detectar(None, b"<?xml version=\"1.0\"?><COLLADA/>"),
        Some(Collada)
    );
    assert_eq!(
        Formato::detectar(Some("dae"), b"\xEF\xBB\xBF \r\n<COLLADA/>"),
        Some(Collada)
    );
}

#[test]
fn detecta_pela_extensao() {
    use Formato::*;
    let texto = b"v 0 0 0\n";
    assert_eq!(Formato::detectar(Some("obj"), texto), Some(Obj));
    assert_eq!(Formato::detectar(Some("OBJ"), texto), Some(Obj));
    assert_eq!(Formato::detectar(Some("glb"), texto), Some(Glb));
    assert_eq!(Formato::detectar(Some("gltf"), texto), Some(Gltf));
    assert_eq!(Formato::detectar(Some("dae"), texto), Some(Collada));
    assert_eq!(Formato::detectar(Some("DAE"), texto), Some(Collada));
    assert_eq!(Formato::detectar(Some("3ds"), texto), Some(TresDs));
    assert_eq!(Formato::detectar(Some("3Ds"), texto), Some(TresDs));
}

#[test]
fn detecta_skp_pelo_cabecalho_e_pela_extensao() {
    // O cabeçalho do SketchUp vale mesmo com outra extensão; sem cabeçalho, a extensão `skp` basta.
    let cabecalho: &[u8] = &[0xFF, 0xFE, 0xFF, 0x0E, 0x00];
    assert_eq!(Formato::detectar(None, cabecalho), Some(Formato::Skp));
    assert_eq!(
        Formato::detectar(Some("obj"), cabecalho),
        Some(Formato::Skp)
    );
    assert_eq!(
        Formato::detectar(Some("SKP"), b"\xFF\xFE"),
        Some(Formato::Skp)
    );
    assert_eq!(Formato::detectar(Some("skp"), b""), Some(Formato::Skp));
}

#[test]
fn nao_detecta_o_que_nao_conhece() {
    assert_eq!(Formato::detectar(None, b"v 0 0 0\n"), None);
    assert_eq!(Formato::detectar(None, b""), None);
    assert_eq!(Formato::detectar(Some(""), b"v 0 0 0\n"), None);
    assert_eq!(Formato::detectar(Some("stl"), b"solid x"), None);
    // XML de outro tipo de arquivo com extensão que não é de Collada.
    assert_eq!(Formato::detectar(Some("svg"), b"<svg/>"), None);
    // `MM` num arquivo com extensão de outro formato não é 3DS.
    assert_eq!(Formato::detectar(Some("obj"), b"MM"), Some(Formato::Obj));
    assert_eq!(Formato::detectar(Some("stl"), b"MM"), None);
    // Um byte só.
    assert_eq!(Formato::detectar(None, b"M"), None);
    assert_eq!(Formato::detectar(None, b"<"), Some(Formato::Collada));
}

// ---------------------------------------------------------------------------
// ler_bytes
// ---------------------------------------------------------------------------

#[test]
fn ler_bytes_le_o_glb() {
    let cena = ler_bytes(Formato::Glb, EXEMPLO, &SemRecursos, &Opcoes::default()).unwrap();
    assert_eq!(cena, ler_glb(EXEMPLO, &Opcoes::default()).unwrap());
    assert_eq!(cena.formato, Formato::Glb);
}

#[test]
fn ler_bytes_despacha_para_o_leitor_do_formato() {
    // Os leitores ainda podem ser esqueletos: vale devolver uma cena do formato pedido
    // ou o erro do formato pedido, e nunca o de outro.
    let casos: [(Formato, &[u8]); 5] = [
        (Formato::Gltf, b"{}"),
        (Formato::Obj, b"v 0 0 0\n"),
        (Formato::Collada, b"<COLLADA/>"),
        (Formato::TresDs, b"\x4D\x4D\x06\0\0\0"),
        (Formato::Skp, b"\xFF\xFE\xFF\x0E"),
    ];
    for (formato, bytes) in casos {
        match ler_bytes(formato, bytes, &SemRecursos, &Opcoes::default()) {
            Ok(cena) => assert_eq!(cena.formato, formato),
            Err(erro) => {
                let certo = match formato {
                    Formato::Gltf => matches!(erro, ErroImportacao::Gltf(_)),
                    Formato::Obj => matches!(erro, ErroImportacao::Obj(_)),
                    Formato::Collada => matches!(erro, ErroImportacao::Collada(_)),
                    Formato::TresDs => matches!(erro, ErroImportacao::TresDs(_)),
                    Formato::Skp => matches!(erro, ErroImportacao::SkpPeloLeitorSkp),
                    _ => unreachable!("formato fora da lista do teste"),
                };
                assert!(certo, "{formato:?} deu {erro:?}");
                assert!(!erro.to_string().is_empty());
            }
        }
    }
}

#[test]
fn ler_bytes_de_skp_recusa_com_erro_claro() {
    // O importador não lê .skp: a recusa diz para usar a importação de .skp, sem detalhe interno.
    let erro = ler_bytes(
        Formato::Skp,
        b"\xFF\xFE\xFF\x0E",
        &SemRecursos,
        &Opcoes::default(),
    )
    .unwrap_err();
    assert_eq!(erro, ErroImportacao::SkpPeloLeitorSkp);
    let texto = erro.to_string();
    assert!(texto.contains(".skp"), "{texto}");
    assert!(!texto.contains("leitor_skp"), "{texto}");
}

#[test]
fn ler_bytes_com_glb_corrompido_da_erro_do_gltf() {
    let erro = ler_bytes(Formato::Glb, b"glTF", &SemRecursos, &Opcoes::default()).unwrap_err();
    assert!(matches!(erro, ErroImportacao::Gltf(_)), "{erro:?}");
}

// ---------------------------------------------------------------------------
// ler_arquivo
// ---------------------------------------------------------------------------

#[test]
fn ler_arquivo_le_o_exemplo() {
    let cena = ler_arquivo(Path::new(CAMINHO_EXEMPLO), &Opcoes::default()).unwrap();
    assert_eq!(cena, ler_glb(EXEMPLO, &Opcoes::default()).unwrap());
    assert_eq!(cena.formato, Formato::Glb);
    assert!(cena.nos.iter().any(|n| n.candidata.is_some()));
}

#[test]
fn ler_arquivo_detecta_pelo_conteudo_sem_extensao_e_com_extensao_errada() {
    let pasta = PastaTemporaria::nova();
    for nome in ["modelo", "modelo.dat", "MODELO.GLB"] {
        let caminho = pasta.arquivo(nome, EXEMPLO);
        let cena = ler_arquivo(&caminho, &Opcoes::default()).unwrap();
        assert_eq!(cena.formato, Formato::Glb, "{nome}");
    }
}

#[test]
fn ler_arquivo_com_caminho_so_com_o_nome_do_arquivo() {
    // O caminho relativo sem pasta (`modelo.glb`) usa a pasta atual: o teste só confere
    // que não dá pânico nem erro de pasta (o arquivo não existe lá).
    let erro = ler_arquivo(Path::new("nao_existe_mesmo.glb"), &Opcoes::default()).unwrap_err();
    assert!(matches!(erro, ErroImportacao::Es(_)), "{erro:?}");
}

#[test]
fn ler_arquivo_formato_desconhecido() {
    let pasta = PastaTemporaria::nova();
    let caminho = pasta.arquivo("modelo.stl", b"solid x\nendsolid x\n");
    let erro = ler_arquivo(&caminho, &Opcoes::default()).unwrap_err();
    assert_eq!(
        erro,
        ErroImportacao::FormatoDesconhecido {
            extensao: Some("stl".to_string())
        }
    );
    assert!(erro.to_string().contains("stl"), "{erro}");
    let sem_extensao = pasta.arquivo("modelo", b"solid x\n");
    assert_eq!(
        ler_arquivo(&sem_extensao, &Opcoes::default()).unwrap_err(),
        ErroImportacao::FormatoDesconhecido { extensao: None }
    );
}

#[test]
fn ler_arquivo_inexistente_ou_diretorio() {
    let pasta = PastaTemporaria::nova();
    let erro = ler_arquivo(&pasta.0.join("nao_existe.glb"), &Opcoes::default()).unwrap_err();
    assert!(matches!(erro, ErroImportacao::Es(_)), "{erro:?}");
    let erro = ler_arquivo(&pasta.0, &Opcoes::default()).unwrap_err();
    assert!(matches!(erro, ErroImportacao::Es(_)), "{erro:?}");
}

#[test]
fn ler_arquivo_confere_o_tamanho_antes_de_ler() {
    let pasta = PastaTemporaria::nova();
    let caminho = pasta.arquivo("grande.obj", &[b'#'; 1000]);
    let mut opcoes = Opcoes::default();
    opcoes.limites.tamanho_max_bytes = 999;
    let erro = ler_arquivo(&caminho, &opcoes).unwrap_err();
    assert_eq!(
        erro,
        ErroImportacao::ArquivoGrandeDemais {
            tamanho: 1000,
            maximo: 999
        }
    );
    // No limite, não é recusado por tamanho.
    opcoes.limites.tamanho_max_bytes = 1000;
    let resultado = ler_arquivo(&caminho, &opcoes);
    assert!(
        !matches!(resultado, Err(ErroImportacao::ArquivoGrandeDemais { .. })),
        "{resultado:?}"
    );
}

#[test]
fn mensagens_em_portugues_e_trait_error() {
    let erros = [
        ErroImportacao::FormatoDesconhecido { extensao: None },
        ErroImportacao::FormatoDesconhecido {
            extensao: Some("xyz".to_string()),
        },
        ErroImportacao::Es("falha".to_string()),
        ErroImportacao::SkpPeloLeitorSkp,
        ErroImportacao::ArquivoGrandeDemais {
            tamanho: 10,
            maximo: 5,
        },
        ler_bytes(Formato::Glb, b"glTF", &SemRecursos, &Opcoes::default()).unwrap_err(),
    ];
    for erro in erros {
        let texto = erro.to_string();
        assert!(texto.ends_with('.'), "{texto}");
        let _: &dyn std::error::Error = &erro;
    }
}

#[test]
fn cancelar_antes_de_ler_devolve_cancelado_em_todos_os_formatos() {
    let acomp = Acompanhamento::default();
    acomp.cancelar();
    let opcoes = Opcoes::default();
    for formato in [
        Formato::Glb,
        Formato::Gltf,
        Formato::Obj,
        Formato::Collada,
        Formato::TresDs,
        Formato::Fbx,
    ] {
        let erro = importador::ler_bytes_acompanhado(
            formato,
            b"dados quaisquer",
            &SemRecursos,
            &opcoes,
            &acomp,
        )
        .unwrap_err();
        assert_eq!(erro, ErroImportacao::Cancelado, "formato {formato:?}");
    }
}
