//! O exemplo da versão 15 do formato (um móvel em L com canto diagonal, `TipoDeCanto::Diagonal`,
//! e uma fita no recorte de uma chapa da torre, `Usinagem::Recorte` com `fita`) é histórico: abre
//! pelas conversões até a atual (15 → 16 por último) e avisa da primeira gravação. O exemplo da
//! versão atual é o de `formato_v16`.
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v15/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v15.axarq` (gravado pelo programa da versão 15 e **nunca mais regravado**).
//! O projeto de partida é o [`projeto_completo_v15`].

mod comum;

use std::fs;
use std::path::Path;

use arquivo::*;
use comum::*;
use modelo::VERSAO_FORMATO;

/// SHA-256 de `exemplo-v15.axarq`. Se mudar, alguém regravou o arquivo (proibido).
const SHA256_DO_EXEMPLO_V15: &str =
    "d61d209bbada50260ed3ca5c344e79287ad4b99453fd1f6f6c0d7c7b2107a227";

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
fn exemplo_v15_abre_como_documento_pelas_conversoes() {
    let pasta = PastaTemp::nova("v15");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v15")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, projeto_completo_v15());
    assert!(
        matches!(a.avisos.as_slice(), [Aviso::ArquivoDeVersaoAnterior { .. }]),
        "{:?}",
        a.avisos
    );
    assert_eq!(a.documento.id_projeto(), manifesto_fixo().id_projeto);
    assert_eq!(a.documento.miniatura(), Some(MINIATURA));
}

#[test]
fn exemplo_v15_axarq_nao_foi_regravado() {
    let bytes = fs::read(dados("exemplo-v15.axarq")).expect("o exemplo da versão 15 existe");
    assert_eq!(hash_sha256(&bytes), SHA256_DO_EXEMPLO_V15);
}

#[test]
fn exemplo_v15_axarq_abre_como_documento_e_regrava_na_atual() {
    let pasta = PastaTemp::nova("v15-zip");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v15.axarq"), &caminho).unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());
    assert_eq!(a.projeto, projeto_completo_v15());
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
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .unwrap();
    // O projeto v15 não tem arremate: regravado na versão atual, o `projeto.json` não leva a chave
    // `"arremate"` (o campo é omitido quando não há arremate).
    let projeto_json = entradas
        .iter()
        .find(|e| e.nome == NOME_PROJETO)
        .expect("o projeto.json regravado");
    let texto_do_projeto = std::str::from_utf8(&projeto_json.bytes).unwrap();
    assert!(
        !texto_do_projeto.contains("\"arremate\""),
        "o projeto v15 regravado não tem arremate, e a chave não sai no JSON"
    );
    let relido = Pacote::de_entradas(entradas, &Limites::default()).unwrap();
    assert_eq!(relido.projeto.meta().versao_formato, VERSAO_FORMATO);
    assert_eq!(relido.manifesto.versao_formato, VERSAO_FORMATO);
}

#[test]
fn exemplo_v15_tem_o_canto_diagonal_e_a_fita_do_recorte() {
    let entradas = ler_pasta(&dados("v15"));
    let projeto = entradas.iter().find(|e| e.nome == "projeto.json").unwrap();
    let texto = String::from_utf8(projeto.bytes.clone()).unwrap();
    let json: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(json["meta"]["versao_formato"], 15);
    // O móvel do canto diagonal é um L com o canto `diagonal` (sem régua no vão).
    let receita = &json["moveis"]["00000000-0000-0000-0000-00000000007b"]["receita"];
    assert_eq!(receita["trechos"].as_array().unwrap().len(), 2);
    assert_eq!(receita["cantos"][0]["tipo"], "diagonal");
    // A chapa com o recorte leva a fita (material 0x0c, do tipo fita) e a fita não é gravada nos
    // recortes sem fita.
    let fita = "00000000-0000-0000-0000-00000000000c";
    let recortes: Vec<&serde_json::Value> = json["chapas"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|c| c["usinagens"].as_array().into_iter().flatten())
        .filter(|u| u["tipo"] == "recorte")
        .collect();
    assert!(recortes.iter().any(|u| u["fita"] == fita), "{recortes:?}");
    let lido = Pacote::de_entradas(entradas, &Limites::default()).unwrap();
    assert!(
        lido.projeto
            .moveis()
            .iter()
            .any(|(_, m)| m.receita.as_ref().is_some_and(|r| r
                .cantos
                .iter()
                .any(|c| c.tipo == modelo::TipoDeCanto::Diagonal)))
    );
}
