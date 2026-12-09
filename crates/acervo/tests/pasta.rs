//! A pasta instalada: conferência por tamanho e por sha256, arquivos soltos, links, leitura conferida.
//!
//! Cada teste monta uma pasta temporária válida com dois itens pequenos (um material e um céu) e
//! mexe nela de um jeito só.

use std::fs;
use std::path::{Path, PathBuf};

use acervo::{Acervo, Conferencia, ErroAcervo, Papel, procurar_pasta, sha256_hex};
use serde_json::{Value, json};
use tempfile::TempDir;

const COR: &[u8] = b"cor de teste, bytes fixos";
const RUGOSIDADE: &[u8] = b"rugosidade de teste";
const MINIATURA: &[u8] = b"miniatura de teste";
const CEU: &[u8] = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n";

fn escreve(raiz: &Path, relativo: &str, bytes: &[u8]) {
    let caminho = raiz.join(relativo);
    fs::create_dir_all(caminho.parent().expect("tem pasta")).expect("cria pasta");
    fs::write(caminho, bytes).expect("grava");
}

fn arquivo(caminho: &str, papel: &str, bytes: &[u8]) -> Value {
    json!({ "caminho": caminho, "papel": papel, "sha256": sha256_hex(bytes), "bytes": bytes.len() })
}

/// Monta uma pasta de acervo válida dentro de `raiz/acervo` e devolve o caminho dela.
fn montar(raiz: &Path) -> PathBuf {
    let pasta = raiz.join("acervo");
    escreve(&pasta, "materiais/ambientcg-wood049/cor.jpg", COR);
    escreve(
        &pasta,
        "materiais/ambientcg-wood049/rugosidade.jpg",
        RUGOSIDADE,
    );
    escreve(
        &pasta,
        "materiais/ambientcg-wood049/miniatura.jpg",
        MINIATURA,
    );
    escreve(&pasta, "ceus/quarry.hdr", CEU);
    escreve(&pasta, "LICENCAS/CC0-1.0.txt", b"texto da CC0");
    escreve(&pasta, "LICENCAS/Apache-2.0.txt", b"texto da Apache");

    let manifesto = json!({
        "formato": 1,
        "versao": "acervo-v1",
        "itens": [
            {
                "id": "ambientcg/Wood049",
                "revisao": 1,
                "nome": "Carvalho",
                "categoria": "madeira",
                "fonte": "ambientCG",
                "url": "https://ambientcg.com/view?id=Wood049",
                "autor": "ambientCG",
                "licenca": "CC0-1.0",
                "obtido_em": "2026-12-05",
                "arquivos": [
                    arquivo("materiais/ambientcg-wood049/cor.jpg", "cor", COR),
                    arquivo("materiais/ambientcg-wood049/rugosidade.jpg", "rugosidade", RUGOSIDADE),
                    arquivo("materiais/ambientcg-wood049/miniatura.jpg", "miniatura", MINIATURA),
                ],
                "tamanho_mm": [600.0, 600.0],
                "alterado": "sem alteração"
            },
            {
                "id": "polyhaven/quarry_01",
                "revisao": 1,
                "nome": "Pedreira (céu de dia)",
                "categoria": "ceu",
                "fonte": "Poly Haven",
                "url": "https://polyhaven.com/a/quarry_01",
                "autor": "Poly Haven",
                "licenca": "CC0-1.0",
                "obtido_em": "2026-12-05",
                "arquivos": [arquivo("ceus/quarry.hdr", "ceu", CEU)],
                "alterado": "sem alteração"
            }
        ]
    });
    fs::write(
        pasta.join("acervo.json"),
        serde_json::to_vec_pretty(&manifesto).expect("serializa"),
    )
    .expect("grava o manifesto");
    pasta
}

fn abrir_montada() -> (TempDir, Acervo) {
    let raiz = TempDir::new().expect("pasta temporária");
    let pasta = montar(raiz.path());
    let acervo = Acervo::abrir(&pasta).expect("a pasta montada abre");
    (raiz, acervo)
}

fn todos_os_modos(acervo: &Acervo) -> [Vec<acervo::Problema>; 2] {
    [
        acervo.conferir(Conferencia::Tamanho),
        acervo.conferir(Conferencia::Completa),
    ]
}

#[test]
fn pasta_valida_nao_tem_problemas_em_nenhum_modo() {
    let (_raiz, acervo) = abrir_montada();
    for problemas in todos_os_modos(&acervo) {
        assert!(problemas.is_empty(), "{problemas:?}");
    }
    assert!(acervo.item("ambientcg/Wood049").is_some());
    assert!(acervo.item("nao/existe").is_none());
}

#[test]
fn arquivo_faltando_e_apontado_nos_dois_modos() {
    let (_raiz, acervo) = abrir_montada();
    fs::remove_file(
        acervo
            .pasta()
            .join("materiais/ambientcg-wood049/rugosidade.jpg"),
    )
    .expect("remove");
    for problemas in todos_os_modos(&acervo) {
        assert_eq!(problemas.len(), 1, "{problemas:?}");
        assert!(problemas[0].descricao.contains("faltando"));
        assert_eq!(
            problemas[0].caminho,
            "materiais/ambientcg-wood049/rugosidade.jpg"
        );
    }
}

#[test]
fn tamanho_diferente_e_apontado_nos_dois_modos() {
    let (_raiz, acervo) = abrir_montada();
    let caminho = acervo.pasta().join("ceus/quarry.hdr");
    let mut bytes = CEU.to_vec();
    bytes.push(b'\n');
    fs::write(&caminho, bytes).expect("grava");
    for problemas in todos_os_modos(&acervo) {
        assert_eq!(problemas.len(), 1, "{problemas:?}");
        assert!(problemas[0].descricao.contains("tamanho diferente"));
    }
}

#[test]
fn hash_diferente_com_o_mesmo_tamanho_so_aparece_no_modo_completo() {
    let (_raiz, acervo) = abrir_montada();
    // "cor" -> "COR": mesmo tamanho, conteúdo diferente.
    let alterado: Vec<u8> = COR.iter().map(|b| b.to_ascii_uppercase()).collect();
    assert_eq!(alterado.len(), COR.len());
    fs::write(
        acervo.pasta().join("materiais/ambientcg-wood049/cor.jpg"),
        &alterado,
    )
    .expect("grava");

    assert!(acervo.conferir(Conferencia::Tamanho).is_empty());
    let completa = acervo.conferir(Conferencia::Completa);
    assert_eq!(completa.len(), 1, "{completa:?}");
    assert!(completa[0].descricao.contains("hash"));
}

#[test]
fn arquivo_solto_e_apontado_mas_os_permitidos_sem_registro_passam() {
    let (_raiz, acervo) = abrir_montada();
    escreve(
        acervo.pasta(),
        "materiais/ambientcg-wood049/sobra.jpg",
        b"sobra",
    );
    escreve(acervo.pasta(), "LICENCAS/nota-extra.txt", b"pode");
    escreve(acervo.pasta(), "LEIA-ME.md", b"pode");
    for problemas in todos_os_modos(&acervo) {
        assert_eq!(problemas.len(), 1, "{problemas:?}");
        assert_eq!(
            problemas[0].caminho,
            "materiais/ambientcg-wood049/sobra.jpg"
        );
        assert!(problemas[0].descricao.contains("solto"));
    }
}

#[test]
fn pasta_nao_listada_com_mais_niveis_que_o_limite_para_com_um_problema() {
    let (_raiz, acervo) = abrir_montada();
    let mut dentro = acervo.pasta().to_path_buf();
    for nivel in 0..8 {
        dentro = dentro.join(format!("n{nivel}"));
    }
    fs::create_dir_all(&dentro).expect("cria");
    // Oito níveis ainda são aceitos; o nono é recusado.
    assert!(acervo.conferir(Conferencia::Tamanho).is_empty());
    fs::create_dir_all(dentro.join("n8")).expect("cria");
    let problemas = acervo.conferir(Conferencia::Tamanho);
    assert_eq!(problemas.len(), 1, "{problemas:?}");
    assert!(problemas[0].descricao.contains("aninhadas"));
}

#[cfg(unix)]
#[test]
fn link_simbolico_e_recusado_e_nunca_seguido() {
    let (raiz, acervo) = abrir_montada();
    // Um arquivo fora da pasta do acervo, com o mesmo conteúdo do céu: o link não pode levar até ele.
    escreve(raiz.path(), "fora.hdr", CEU);
    let caminho = acervo.pasta().join("ceus/quarry.hdr");
    fs::remove_file(&caminho).expect("remove");
    std::os::unix::fs::symlink(raiz.path().join("fora.hdr"), &caminho).expect("cria o link");

    for problemas in todos_os_modos(&acervo) {
        assert_eq!(problemas.len(), 1, "{problemas:?}");
        assert!(problemas[0].descricao.contains("link simbólico"));
    }
    assert!(
        acervo
            .ler_arquivo("polyhaven/quarry_01", Papel::Ceu)
            .is_err()
    );
}

#[cfg(unix)]
#[test]
fn pasta_intermediaria_como_link_e_recusada() {
    let (raiz, acervo) = abrir_montada();
    let desviada = raiz.path().join("desviada");
    escreve(&desviada, "cor.jpg", COR);
    escreve(&desviada, "rugosidade.jpg", RUGOSIDADE);
    escreve(&desviada, "miniatura.jpg", MINIATURA);
    fs::remove_dir_all(acervo.pasta().join("materiais/ambientcg-wood049")).expect("remove");
    std::os::unix::fs::symlink(
        &desviada,
        acervo.pasta().join("materiais/ambientcg-wood049"),
    )
    .expect("cria o link");

    // Três arquivos registrados (um problema cada) e o link da pasta, que é solto (mais um problema).
    let problemas = acervo.conferir(Conferencia::Completa);
    assert_eq!(problemas.len(), 4, "{problemas:?}");
    assert!(
        problemas
            .iter()
            .all(|p| p.descricao.contains("link simbólico"))
    );
}

#[test]
fn ler_arquivo_devolve_os_bytes_quando_bate() {
    let (_raiz, acervo) = abrir_montada();
    let bytes = acervo
        .ler_arquivo("ambientcg/Wood049", Papel::Cor)
        .expect("lê a cor");
    assert_eq!(bytes, COR);
}

#[test]
fn ler_arquivo_recusa_o_arquivo_adulterado() {
    let (_raiz, acervo) = abrir_montada();
    let alterado: Vec<u8> = COR.iter().map(|b| b.to_ascii_uppercase()).collect();
    fs::write(
        acervo.pasta().join("materiais/ambientcg-wood049/cor.jpg"),
        &alterado,
    )
    .expect("grava");
    let erro = acervo
        .ler_arquivo("ambientcg/Wood049", Papel::Cor)
        .unwrap_err();
    assert!(erro.to_string().contains("hash diferente"), "{erro}");
}

#[test]
fn ler_arquivo_recusa_arquivo_maior_que_o_manifesto() {
    let (_raiz, acervo) = abrir_montada();
    let mut maior = COR.to_vec();
    maior.extend_from_slice(b"a mais");
    fs::write(
        acervo.pasta().join("materiais/ambientcg-wood049/cor.jpg"),
        &maior,
    )
    .expect("grava");
    assert!(acervo.ler_arquivo("ambientcg/Wood049", Papel::Cor).is_err());
}

#[test]
fn ler_arquivo_de_papel_que_o_item_nao_tem_e_erro() {
    let (_raiz, acervo) = abrir_montada();
    assert!(matches!(
        acervo.ler_arquivo("ambientcg/Wood049", Papel::Relevo),
        Err(ErroAcervo::Pasta(_))
    ));
}

#[test]
fn sem_o_texto_da_licenca_a_pasta_nao_abre() {
    let raiz = TempDir::new().expect("pasta temporária");
    let pasta = montar(raiz.path());
    fs::remove_file(pasta.join("LICENCAS/Apache-2.0.txt")).expect("remove");
    let erro = Acervo::abrir(&pasta).unwrap_err();
    assert!(erro.to_string().contains("licença"), "{erro}");
}

#[test]
fn sem_acervo_json_a_pasta_nao_abre_e_nao_entra_em_panico() {
    let raiz = TempDir::new().expect("pasta temporária");
    assert!(Acervo::abrir(raiz.path()).is_err());
}

#[test]
fn procurar_pasta_acha_o_acervo_do_repositorio_em_depuracao() {
    if cfg!(debug_assertions) {
        let achada = procurar_pasta().expect("em depuração, a pasta do repositório serve");
        assert!(achada.join("acervo.json").is_file());
    }
}

#[cfg(target_os = "linux")]
#[test]
fn variante_de_caixa_de_arquivo_registrado_e_apontada_como_solta() {
    // No Linux, COR.jpg e cor.jpg são dois arquivos: a cópia com outra caixa não pode passar calada.
    let (_raiz, acervo) = abrir_montada();
    escreve(
        acervo.pasta(),
        "materiais/ambientcg-wood049/COR.jpg",
        b"outra cor",
    );
    for problemas in todos_os_modos(&acervo) {
        assert_eq!(problemas.len(), 1, "{problemas:?}");
        assert_eq!(problemas[0].caminho, "materiais/ambientcg-wood049/COR.jpg");
        assert!(problemas[0].descricao.contains("solto"));
    }
}

#[cfg(unix)]
#[test]
fn fifo_com_nome_permitido_sem_registro_e_acusado() {
    // Um FIFO chamado LEIA-ME.md não é o texto da pasta: não é arquivo comum, e a varredura acusa.
    let (_raiz, acervo) = abrir_montada();
    let caminho = acervo.pasta().join("LEIA-ME.md");
    let criado = std::process::Command::new("mkfifo")
        .arg(&caminho)
        .status()
        .expect("roda mkfifo");
    assert!(criado.success());
    for problemas in todos_os_modos(&acervo) {
        assert_eq!(problemas.len(), 1, "{problemas:?}");
        assert_eq!(problemas[0].caminho, "LEIA-ME.md");
        assert!(problemas[0].descricao.contains("não é arquivo comum"));
    }
}
