//! O exemplo da versão 13 do formato (um cabideiro, `Item::Cabideiro`, no vão livre de um móvel
//! do exemplo, junto da porta de canto e da ferragem de canto da versão 12) é histórico: abre pelas
//! conversões até a atual (13 → 14 por último) e avisa da primeira gravação. O exemplo da versão
//! atual é o de `formato_v14`.
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v13/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v13.axarq` (gravado pelo programa da versão 13 e **nunca mais regravado**).
//! O projeto de partida é o [`projeto_completo_v13`].

mod comum;

use std::fs;
use std::path::Path;

use arquivo::*;
use comum::*;
use modelo::VERSAO_FORMATO;

/// SHA-256 de `exemplo-v13.axarq`. Se mudar, alguém regravou o arquivo (proibido).
const SHA256_DO_EXEMPLO_V13: &str =
    "5d849d715b27eadbf8a23c79bed4cb941fcc9eabe1fb583e676be4834e0327df";

const MINIATURA: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

fn ler_pasta(raiz: &Path) -> Vec<Entrada> {
    fn visitar(raiz: &Path, pasta: &Path, saida: &mut Vec<Entrada>) {
        for e in fs::read_dir(pasta).unwrap() {
            let caminho = e.unwrap().path();
            if caminho.is_dir() {
                visitar(raiz, &caminho, saida);
            } else {
                let nome = caminho
                    .strip_prefix(raiz)
                    .unwrap()
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                saida.push(Entrada {
                    nome,
                    bytes: fs::read(&caminho).unwrap(),
                });
            }
        }
    }
    let mut v = Vec::new();
    visitar(raiz, raiz, &mut v);
    v.sort_by(|a, b| a.nome.cmp(&b.nome));
    v
}

#[test]
fn exemplo_v13_abre_como_documento_pelas_conversoes() {
    let pasta = PastaTemp::nova("v13");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v13")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, projeto_completo_v13());
    assert!(
        matches!(a.avisos.as_slice(), [Aviso::ArquivoDeVersaoAnterior { .. }]),
        "{:?}",
        a.avisos
    );
    assert_eq!(a.documento.id_projeto(), manifesto_fixo().id_projeto);
    assert_eq!(a.documento.miniatura(), Some(MINIATURA));
}

#[test]
fn exemplo_v13_axarq_nao_foi_regravado() {
    let bytes = fs::read(dados("exemplo-v13.axarq")).expect("o exemplo da versão 13 existe");
    assert_eq!(hash_sha256(&bytes), SHA256_DO_EXEMPLO_V13);
}

#[test]
fn exemplo_v13_axarq_abre_como_documento_e_regrava_na_atual() {
    let pasta = PastaTemp::nova("v13-zip");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v13.axarq"), &caminho).unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
    assert_eq!(a.projeto, projeto_completo_v13());
    assert!(
        matches!(a.avisos.as_slice(), [Aviso::ArquivoDeVersaoAnterior { .. }]),
        "{:?}",
        a.avisos
    );
    // Regravado pelo programa de hoje (versão atual), o projeto é o mesmo.
    let mut doc = a.documento;
    doc.salvar(&a.projeto).unwrap();
    doc.fechar().unwrap();
    let bytes = fs::read(&caminho).unwrap();
    let relido = Pacote::de_entradas(
        ConteinerZip
            .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
            .unwrap(),
        &Limites::default(),
    )
    .unwrap();
    assert_eq!(relido.projeto.meta().versao_formato, VERSAO_FORMATO);
    assert_eq!(relido.manifesto.versao_formato, VERSAO_FORMATO);
}

#[test]
fn exemplo_v13_tem_o_cabideiro_no_vao() {
    let entradas = ler_pasta(&dados("v13"));
    let projeto = entradas.iter().find(|e| e.nome == "projeto.json").unwrap();
    let texto = String::from_utf8(projeto.bytes.clone()).unwrap();
    let json: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(json["meta"]["versao_formato"], 13);
    let receita = &json["moveis"]["00000000-0000-0000-0000-000000000079"]["receita"];
    let vao = &receita["trechos"][0]["interior"]["conteudo"];
    assert_eq!(vao["tipo"], "livre");
    let itens = vao["valor"].as_array().unwrap();
    assert_eq!(itens.len(), 1);
    assert_eq!(itens[0]["tipo"], "cabideiro");
    assert_eq!(
        receita["trechos"][1]["frentes"][0]["tipo"]["tipo"],
        "porta_de_canto"
    );
}
