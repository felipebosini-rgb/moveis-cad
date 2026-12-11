//! O exemplo da versão 16 do formato (arremate, `Acabamentos::arremate`) é histórico: abre pelas
//! conversões até a atual (16 → 17 por último) e avisa da primeira gravação. O exemplo da versão
//! atual é o de `formato_v17`.
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v16/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v16.axarq` (gravado pelo programa da versão 16 e **nunca mais regravado**).
//! O projeto de partida é o [`projeto_completo_v16`].

mod comum;

use std::fs;
use std::path::Path;

use arquivo::*;
use comum::*;
use modelo::VERSAO_FORMATO;

/// SHA-256 de `exemplo-v16.axarq`. Se mudar, alguém regravou o arquivo (proibido).
const SHA256_DO_EXEMPLO_V16: &str =
    "06bb90cd0c12fdf7143e40bb1b95f356a205142445a0330d85f3ee5f008008ea";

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
fn exemplo_v16_abre_como_documento_pelas_conversoes() {
    let pasta = PastaTemp::nova("v16");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v16")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, projeto_completo_v16());
    assert!(
        matches!(a.avisos.as_slice(), [Aviso::ArquivoDeVersaoAnterior { .. }]),
        "{:?}",
        a.avisos
    );
    assert_eq!(a.documento.id_projeto(), manifesto_fixo().id_projeto);
    assert_eq!(a.documento.miniatura(), Some(MINIATURA));
}

#[test]
fn exemplo_v16_axarq_nao_foi_regravado() {
    let bytes = fs::read(dados("exemplo-v16.axarq")).expect("o exemplo da versão 16 existe");
    assert_eq!(hash_sha256(&bytes), SHA256_DO_EXEMPLO_V16);
}

#[test]
fn exemplo_v16_axarq_abre_como_documento_e_regrava_na_atual() {
    let pasta = PastaTemp::nova("v16-zip");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v16.axarq"), &caminho).unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
    assert_eq!(a.projeto, projeto_completo_v16());
    assert!(
        matches!(a.avisos.as_slice(), [Aviso::ArquivoDeVersaoAnterior { .. }]),
        "{:?}",
        a.avisos
    );
    // Regravado pelo programa de hoje (versão atual), o projeto é o mesmo e sem quarentena.
    let mut doc = a.documento;
    doc.salvar(&a.projeto).unwrap();
    doc.fechar().unwrap();
    let bytes = fs::read(&caminho).unwrap();
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .unwrap();
    let projeto_json = entradas
        .iter()
        .find(|e| e.nome == NOME_PROJETO)
        .expect("o projeto.json regravado");
    let texto_do_projeto = std::str::from_utf8(&projeto_json.bytes).unwrap();
    assert!(
        !texto_do_projeto.contains("\"quarentena\""),
        "o projeto v16 regravado não tem quarentena, e a chave não sai no JSON"
    );
    let relido = Pacote::de_entradas(entradas, &Limites::default()).unwrap();
    assert_eq!(relido.projeto, projeto_completo_v16());
    assert_eq!(relido.projeto.meta().versao_formato, VERSAO_FORMATO);
    assert_eq!(relido.manifesto.versao_formato, VERSAO_FORMATO);
    assert!(relido.laudos.is_empty());
    for (_, m) in relido.projeto.malhas().iter() {
        assert!(m.quarentena.is_none());
        assert!(m.partes_em_quarentena.is_empty());
        assert!(!m.liberado_pela_pessoa);
        assert!(m.recurso_original.is_none());
        assert!(m.laudo.is_none());
    }
}
