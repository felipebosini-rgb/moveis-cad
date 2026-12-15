//! S7 (revisão 2 do PR 130): `exportar_pdf_caderno` põe o selo CONFERIR só nas pranchas do caderno
//! (ORIGEM_CADERNO), como a tela e o PDF do editor. Uma prancha feita à mão, com o mesmo selo de
//! fase, não pode sair com CONFERIR.

use cad2d::caderno::{CAMPO_ORIGEM_CADERNO, OpcoesDoCaderno, aplicar, exportar_pdf_caderno, gerar};
use cad2d::prancha::OpcoesDaPrancha;
use cad2d::saida::pdf::OpcoesDoPdf;
use modelo::{Agua, Cobertura, Fase, Nivel, PontoPlanta, Projeto};

/// Procura as cadeias de texto do PDF: descompacta cada fluxo zlib e junta tudo.
fn conteudo_descompactado(pdf: &[u8]) -> Vec<u8> {
    let mut saida = Vec::new();
    let mut i = 0;
    while let Some(pos) = pdf[i..].windows(7).position(|w| w == b"stream\n") {
        let inicio = i + pos + 7;
        let Some(fim_rel) = pdf[inicio..].windows(9).position(|w| w == b"endstream") else {
            break;
        };
        let fim = inicio + fim_rel;
        if let Ok(bytes) = miniz_oxide::inflate::decompress_to_vec_zlib(&pdf[inicio..fim]) {
            saida.extend_from_slice(&bytes);
            saida.push(b'\n');
        }
        i = fim + 9;
    }
    saida
}

fn tem(texto: &[u8], trecho: &str) -> bool {
    texto.windows(trecho.len()).any(|w| w == trecho.as_bytes())
}

#[test]
fn s7_pdf_do_caderno_nao_poe_conferir_em_prancha_feita_a_mao() {
    let mut projeto = Projeto::novo("S7");
    let nivel = projeto
        .transacao("nível", |tx| {
            Ok(tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            }))
        })
        .expect("nível")
        .0;
    // Caderno gerado sem pendência; depois aparece uma cobertura sem caimento (pendência aberta).
    let plano = gerar(&projeto, &OpcoesDoCaderno::default());
    let res = aplicar(&mut projeto, &plano).expect("aplicar caderno");
    let id_caderno = res.pranchas_criadas[0];
    projeto
        .transacao("cobertura sem caimento", |tx| {
            tx.inserir(Cobertura {
                nivel,
                contorno: vec![
                    PontoPlanta::novo(0.0, 0.0),
                    PontoPlanta::novo(4000.0, 0.0),
                    PontoPlanta::novo(4000.0, 3000.0),
                    PontoPlanta::novo(0.0, 3000.0),
                ],
                aguas: vec![Agua {
                    aresta_baixa: (0, 1),
                    caimento: None,
                }],
                beiral: 0.0,
                platibanda: None,
                material: None,
                acabamento: String::new(),
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("cobertura");

    // Prancha feita à mão: cópia da do caderno, sem a origem do caderno, com a fase padrão.
    let mut manual = projeto
        .obter(id_caderno)
        .expect("prancha do caderno")
        .clone();
    manual.nome = "Prancha à mão".into();
    manual.numero = 99;
    manual.carimbo.campos.remove(CAMPO_ORIGEM_CADERNO);
    let id_manual = projeto
        .transacao("prancha à mão", |tx| Ok(tx.inserir(manual)))
        .expect("prancha à mão")
        .0;

    let op_pr = OpcoesDaPrancha::default();
    let op_pdf = OpcoesDoPdf::default();

    // Controle: a prancha do caderno sai com CONFERIR (o teste lê o PDF de verdade).
    let do_caderno = exportar_pdf_caderno(&projeto, &[id_caderno], &op_pr, &op_pdf, true)
        .expect("PDF do caderno");
    assert!(
        tem(&conteudo_descompactado(&do_caderno.bytes), "CONFERIR"),
        "controle: a prancha do caderno tem de sair com CONFERIR"
    );

    // Alvo: a prancha feita à mão não recebe o selo do caderno.
    let manual_pdf = exportar_pdf_caderno(&projeto, &[id_manual], &op_pr, &op_pdf, true)
        .expect("PDF da prancha à mão");
    assert!(
        !tem(&conteudo_descompactado(&manual_pdf.bytes), "CONFERIR"),
        "a prancha feita à mão não pode sair com CONFERIR"
    );

    // O projeto do usuário não muda: o carimbo gravado da prancha à mão continua sem selo.
    let gravado = projeto.obter(id_manual).expect("prancha à mão");
    assert!(
        !gravado
            .carimbo
            .campos
            .values()
            .any(|v| v.contains("CONFERIR")),
        "a exportação não pode gravar o selo no projeto"
    );
}
