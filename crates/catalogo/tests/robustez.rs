//! Robustez da leitura da planilha contra arquivo hostil e a regra de que a revisão de um item
//! nunca desce (casos achados na revisão da etapa 3).

use std::io::{Cursor, Write};

use catalogo::xlsx::{AbaParaEscrever, Celula, ErroXlsx, Limites, escrever, ler};
use catalogo::{CatalogoDaEmpresa, ErroPlanilha, planilha};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// Um .xlsx com UM texto compartilhado de 4096 caracteres e uma aba de `linhas` x 64 células
/// que apontam todas para ele. As três abas do catálogo apontam para a MESMA parte.
fn bomba(linhas: usize) -> Vec<u8> {
    let workbook = "<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
        xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets>\
        <sheet name=\"Chapas\" sheetId=\"1\" r:id=\"rId1\"/>\
        <sheet name=\"Fitas\" sheetId=\"2\" r:id=\"rId1\"/>\
        <sheet name=\"Ferragens\" sheetId=\"3\" r:id=\"rId1\"/></sheets></workbook>";
    let rels = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"x\" Target=\"worksheets/sheet1.xml\"/></Relationships>";
    let sst = format!(
        "<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><si><t>{}</t></si></sst>",
        "a".repeat(4096)
    );
    let mut folha = String::from(
        "<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>",
    );
    let linha: String = std::iter::repeat_n("<c t=\"s\"><v>0</v></c>", 64).collect();
    for _ in 0..linhas {
        folha.push_str("<row>");
        folha.push_str(&linha);
        folha.push_str("</row>");
    }
    folha.push_str("</sheetData></worksheet>");
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let op = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (nome, conteudo) in [
        ("xl/workbook.xml", workbook.to_owned()),
        ("xl/_rels/workbook.xml.rels", rels.to_owned()),
        ("xl/sharedStrings.xml", sst),
        ("xl/worksheets/sheet1.xml", folha),
    ] {
        zip.start_file(nome, op).unwrap();
        zip.write_all(conteudo.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// Um texto compartilhado citado em milhares de células passa pelos limites de cada texto, de
/// linhas e de colunas, mas multiplica a memória: o limite do total de texto recusa.
#[test]
fn texto_compartilhado_repetido_em_milhoes_de_celulas_e_recusado() {
    let bytes = bomba(1000);
    assert!(bytes.len() < 1024 * 1024, "o arquivo é pequeno");
    let erro = ler(&bytes, &Limites::default()).unwrap_err();
    match &erro {
        ErroXlsx::Grande(m) => {
            assert!(m.contains("Chapas") && m.contains("somados"), "{m}");
        }
        outro => panic!("esperava Grande, veio {outro:?}"),
    }
    // Pela planilha do catálogo o usuário recebe a frase em português, sem estourar a memória.
    let e = planilha::ler(&bytes, &CatalogoDaEmpresa::default(), None).unwrap_err();
    assert!(matches!(e, ErroPlanilha::Arquivo(_)), "{e:?}");
}

/// Uma planilha normal gasta bem menos que o limite de texto.
#[test]
fn planilha_normal_cabe_folgada_no_limite_de_texto() {
    let t = |s: &str| Celula::texto(s);
    let linhas: Vec<Vec<Celula>> = (0..5000)
        .map(|i| {
            (0..8)
                .map(|c| t(&format!("valor {i} coluna {c}")))
                .collect()
        })
        .collect();
    let bytes = escrever(&[AbaParaEscrever {
        nome: "Chapas",
        linhas: &linhas,
        larguras: &[],
    }]);
    ler(&bytes, &Limites::default()).expect("5 mil linhas de 8 colunas cabem");
}

/// Linha com `r` no limite do número seguida de linha sem `r`: não estoura.
#[test]
fn numero_de_linha_no_limite_do_inteiro_nao_estoura() {
    let workbook = "<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
        xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets>\
        <sheet name=\"Chapas\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>";
    let rels = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"x\" Target=\"worksheets/sheet1.xml\"/></Relationships>";
    let folha = format!(
        "<worksheet><sheetData><row r=\"{}\"/><row/></sheetData></worksheet>",
        usize::MAX
    );
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (nome, conteudo) in [
        ("xl/workbook.xml", workbook.to_owned()),
        ("xl/_rels/workbook.xml.rels", rels.to_owned()),
        ("xl/worksheets/sheet1.xml", folha),
    ] {
        zip.start_file(nome, SimpleFileOptions::default()).unwrap();
        zip.write_all(conteudo.as_bytes()).unwrap();
    }
    let bytes = zip.finish().unwrap().into_inner();
    // Sem pânico: ou lê, ou recusa com uma frase.
    let _ = ler(&bytes, &Limites::default());
}

fn planilha_de_chapas(chapas: &[(&str, &str)]) -> Vec<u8> {
    let t = |s: &str| Celula::texto(s);
    let n = |s: &str| Celula::numero(s);
    let mut linhas = vec![
        [
            "código",
            "nome",
            "espessura",
            "comprimento",
            "largura",
            "tem veio",
        ]
        .iter()
        .map(|s| t(s))
        .collect::<Vec<_>>(),
    ];
    for (c, larg) in chapas {
        linhas.push(vec![t(c), t("MDF"), n("18"), n("2750"), n(larg), t("não")]);
    }
    let fitas = vec![
        ["código", "nome", "largura", "espessura"]
            .iter()
            .map(|s| t(s))
            .collect::<Vec<_>>(),
    ];
    let ferr = vec![
        ["código", "nome", "tipo", "unidade", "modelo"]
            .iter()
            .map(|s| t(s))
            .collect::<Vec<_>>(),
    ];
    escrever(&[
        AbaParaEscrever {
            nome: "Chapas",
            linhas: &linhas,
            larguras: &[],
        },
        AbaParaEscrever {
            nome: "Fitas",
            linhas: &fitas,
            larguras: &[],
        },
        AbaParaEscrever {
            nome: "Ferragens",
            linhas: &ferr,
            larguras: &[],
        },
    ])
}

fn aplicar(bytes: &[u8], atual: &CatalogoDaEmpresa) -> CatalogoDaEmpresa {
    planilha::ler(bytes, atual, None)
        .expect("planilha boa")
        .catalogo
}

/// O código que sai da planilha e volta continua da última revisão: o par código e revisão
/// nunca se repete com outro conteúdo (os projetos antigos guardam a cópia com a revisão).
#[test]
fn codigo_que_sai_e_volta_nao_reinicia_a_revisao() {
    let c1 = aplicar(
        &planilha_de_chapas(&[("X", "1850"), ("Y", "1850")]),
        &CatalogoDaEmpresa::default(),
    );
    assert_eq!(c1.material("X").unwrap().revisao, 1);
    let c2 = aplicar(&planilha_de_chapas(&[("X", "1830"), ("Y", "1850")]), &c1);
    assert_eq!(c2.material("X").unwrap().revisao, 2);
    assert!(c2.revisoes_de_removidos.is_empty());
    // X sai: a revisão dele fica guardada.
    let c3 = aplicar(&planilha_de_chapas(&[("Y", "1850")]), &c2);
    assert!(c3.material("X").is_none());
    assert_eq!(c3.revisoes_de_removidos.get("m:X"), Some(&2));
    // Fica fora por mais uma importação: continua guardada.
    let c3b = aplicar(&planilha_de_chapas(&[("Y", "1850")]), &c3);
    assert_eq!(c3b.revisoes_de_removidos.get("m:X"), Some(&2));
    // X volta com outro conteúdo: revisão 3, não 1.
    let c4 = aplicar(&planilha_de_chapas(&[("X", "1800"), ("Y", "1850")]), &c3b);
    assert_eq!(c4.material("X").unwrap().revisao, 3);
    assert!(c4.revisoes_de_removidos.is_empty());
    // Y nunca mudou: segue na revisão 1.
    assert_eq!(c4.material("Y").unwrap().revisao, 1);
    // O que foi guardado sobrevive ao JSON.
    assert_eq!(CatalogoDaEmpresa::de_json(&c3.para_json()).unwrap(), c3);
}

/// Catálogo gravado antes do campo existir continua legível.
#[test]
fn json_antigo_sem_o_campo_de_removidos_le() {
    let json = r#"{"versao":1,"materiais":[],"itens":[]}"#;
    let c = CatalogoDaEmpresa::de_json(json).unwrap();
    assert!(c.revisoes_de_removidos.is_empty());
}
