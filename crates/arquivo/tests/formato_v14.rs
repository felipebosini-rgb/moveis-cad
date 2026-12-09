//! O exemplo da versão 14 do formato (o aéreo com tamponamento, `Trecho::acabamentos`, junto do
//! cabideiro e da porta de canto das versões 12 e 13) é histórico: abre pelas conversões até a
//! atual (14 → 15 por último) e avisa da primeira gravação. O exemplo da versão atual é o de
//! `formato_v15`.
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v14/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v14.axarq` (gravado pelo programa da versão 14 e **nunca mais regravado**).
//! O projeto de partida é o [`projeto_completo_v14`].

mod comum;

use std::fs;
use std::path::Path;

use arquivo::*;
use comum::*;
use modelo::VERSAO_FORMATO;

/// SHA-256 de `exemplo-v14.axarq`. Se mudar, alguém regravou o arquivo (proibido).
const SHA256_DO_EXEMPLO_V14: &str =
    "d62e2166e211353876156d85c54a11197939788fcb47251d68f8353771789d5b";

const MINIATURA: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// Lê as entradas da pasta do exemplo (nomes com `/`), em ordem de nome.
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
fn exemplo_v14_abre_como_documento_pelas_conversoes() {
    let pasta = PastaTemp::nova("v14");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v14")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, projeto_completo_v14());
    assert!(
        matches!(a.avisos.as_slice(), [Aviso::ArquivoDeVersaoAnterior { .. }]),
        "{:?}",
        a.avisos
    );
    assert_eq!(a.documento.id_projeto(), manifesto_fixo().id_projeto);
    assert_eq!(a.documento.miniatura(), Some(MINIATURA));
}

#[test]
fn exemplo_v14_axarq_nao_foi_regravado() {
    let bytes = fs::read(dados("exemplo-v14.axarq")).expect("o exemplo da versão 14 existe");
    assert_eq!(hash_sha256(&bytes), SHA256_DO_EXEMPLO_V14);
}

#[test]
fn exemplo_v14_axarq_abre_como_documento_e_regrava_na_atual() {
    let pasta = PastaTemp::nova("v14-zip");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v14.axarq"), &caminho).unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
    assert_eq!(a.projeto, projeto_completo_v14());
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
fn exemplo_v14_tem_o_tamponamento_no_aereo() {
    let entradas = ler_pasta(&dados("v14"));
    let projeto = entradas.iter().find(|e| e.nome == "projeto.json").unwrap();
    let texto = String::from_utf8(projeto.bytes.clone()).unwrap();
    let json: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(json["meta"]["versao_formato"], 14);
    // O aéreo: base suspensa e um trecho, com tamponamento nos lados esquerdo, superior e
    // inferior (a ordem do array é esquerdo, direito, superior, inferior).
    let receita = &json["moveis"]["00000000-0000-0000-0000-00000000007a"]["receita"];
    assert_eq!(receita["trechos"][0]["caixa"]["base"]["tipo"], "suspenso");
    let tampos = &receita["trechos"][0]["acabamentos"]["tamponamento"];
    assert_eq!(
        tampos[0]["material"],
        "00000000-0000-0000-0000-00000000000b"
    );
    assert_eq!(tampos[0]["avanco_frontal"], 30.0);
    assert!(tampos[0].get("avanco_frontal").is_some());
    assert_eq!(tampos[1], serde_json::Value::Null);
    assert!(tampos[2].is_object());
    assert!(tampos[3].is_object());
    assert!(tampos[2].get("material").is_none());
    assert!(tampos[2].get("avanco_frontal").is_none());
    // Móvel sem tamponamento: nenhuma chave `acabamentos` no trecho.
    let cabideiro = &json["moveis"]["00000000-0000-0000-0000-000000000079"]["receita"];
    assert!(cabideiro["trechos"][0].get("acabamentos").is_none());
    let lido = Pacote::de_entradas(entradas, &Limites::default()).unwrap();
    assert!(lido.projeto.moveis().iter().any(|(_, m)| {
        m.receita
            .as_ref()
            .is_some_and(|r| r.trechos[0].acabamentos.tamponamento[0].is_some())
    }));
}
