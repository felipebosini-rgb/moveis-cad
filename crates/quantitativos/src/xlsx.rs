//! Planilha `.xlsx` dos quadros: SpreadsheetML mínimo dentro de um ZIP, escrito aqui mesmo.
//!
//! # Conteúdo
//!
//! Partes do ZIP, sempre nesta ordem: `[Content_Types].xml`, `_rels/.rels`, `xl/workbook.xml`,
//! `xl/_rels/workbook.xml.rels`, `xl/styles.xml` e `xl/worksheets/sheetN.xml` (uma por aba).
//! Todas com data fixa (1980-01-01 00:00), só deflate: mesmos dados, mesmos bytes.
//!
//! # Abas
//!
//! Uma por quadro ligado (nomes em [`nome_da_aba`]) e a aba de avisos (código, texto) quando
//! há aviso; todos os nomes e os títulos da aba de avisos vêm do perfil ([`ConfigPlanilha`]).
//! Se nada sobra para escrever, sai uma aba vazia: uma pasta de trabalho sem aba não abre no
//! Excel. A primeira linha é o cabeçalho (negrito, congelada).
//!
//! # Células
//!
//! - Texto: `t="inlineStr"` (sem tabela de textos compartilhados), sempre texto, nunca fórmula
//!   (a proteção com `'` do CSV não se aplica). Escape XML de `& < > "`; caracteres proibidos no
//!   XML 1.0 (controles exceto tabulação, LF e CR, e os não-caracteres) são removidos; o texto
//!   é cortado em 32767 caracteres, o limite do Excel.
//! - Número: o valor já arredondado, escrito a partir do inteiro com ponto decimal
//!   ([`formatar_unidades`]), nunca de um `f64`, com o formato de casas do perfil
//!   (`0`, `0.0`, `0.00`, `0.000`, `0.0000`).
//! - Linhas de subtotal e total: negrito. Largura das colunas pelo maior conteúdo.

use std::fmt;
use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, System, ZipWriter};

use crate::calculo::AvisoQuantitativo;
use crate::csv::formatar_unidades;
use crate::perfil::{ConfigPlanilha, Quadro};
use crate::tabela::{Celula, LinhaTabela, Tabela};

/// Tamanho máximo do nome de uma aba.
pub const TAMANHO_MAXIMO_DO_NOME_DA_ABA: usize = 31;

/// Limite de caracteres de uma célula de texto no Excel.
const MAXIMO_DE_CARACTERES_DA_CELULA: usize = 32767;

/// Largura mínima e máxima de coluna, em caracteres.
const LARGURA_MINIMA: usize = 8;
const LARGURA_MAXIMA: usize = 60;

/// Casas decimais com formato próprio (0 a 4, o intervalo do perfil).
const FORMATOS_DE_CASAS: usize = 5;

/// Primeiro `numFmtId` personalizado do Excel.
const PRIMEIRO_FORMATO: usize = 164;

const CABECALHO_XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const NS_PLANILHA: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const NS_RELACOES_DOC: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NS_RELACOES_PACOTE: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const TIPO_DOCUMENTO: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
const TIPO_PLANILHA: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet";
const TIPO_ESTILOS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles";

/// Nome da aba de um quadro, como o perfil manda.
pub fn nome_da_aba(planilha: &ConfigPlanilha, quadro: Quadro) -> &str {
    planilha.aba_do_quadro(quadro)
}

/// Uma aba pronta para escrever.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aba {
    pub nome: String,
    pub titulos: Vec<String>,
    pub linhas: Vec<LinhaTabela>,
}

impl Aba {
    /// A aba de um quadro (mesmos títulos, linhas e totais do CSV).
    pub fn do_quadro(tabela: &Tabela, planilha: &ConfigPlanilha) -> Aba {
        Aba {
            nome: nome_da_aba(planilha, tabela.quadro).to_owned(),
            titulos: tabela.titulos.clone(),
            linhas: tabela.linhas.clone(),
        }
    }

    /// A aba "Avisos": código e texto de cada aviso.
    pub fn de_avisos(avisos: &[AvisoQuantitativo], planilha: &ConfigPlanilha) -> Aba {
        Aba {
            nome: planilha.aba_avisos.clone(),
            titulos: vec![
                planilha.titulo_aviso_codigo.clone(),
                planilha.titulo_aviso_texto.clone(),
            ],
            linhas: avisos
                .iter()
                .map(|a| LinhaTabela {
                    celulas: vec![
                        Celula::Texto(a.codigo.to_owned()),
                        Celula::Texto(a.texto.clone()),
                    ],
                    destaque: false,
                })
                .collect(),
        }
    }
}

/// Por que a planilha não saiu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroXlsx {
    /// Nome de aba vazio, com mais de 31 caracteres, com `[ ] : * ? / \`, que começa ou
    /// termina com `'` ou repetido (sem diferenciar maiúsculas).
    NomeDeAbaInvalido(String),
    /// Falha ao montar o ZIP (em memória; não deve acontecer).
    Zip(String),
}

impl fmt::Display for ErroXlsx {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroXlsx::NomeDeAbaInvalido(n) => write!(f, "nome de aba inválido: {n:?}"),
            ErroXlsx::Zip(e) => write!(f, "falha ao montar a planilha: {e}"),
        }
    }
}

impl std::error::Error for ErroXlsx {}

/// Confere o nome de uma aba: de 1 a 31 caracteres, sem `[ ] : * ? / \`, sem `'` nas pontas,
/// sem caractere de controle (nem outro que o XML 1.0 não admite e o `escapar_xml` tiraria),
/// não vazio depois do `trim` e diferente de `History` (reservado pelo Excel; sem diferenciar
/// maiúsculas).
pub fn nome_de_aba_valido(nome: &str) -> bool {
    let tamanho = nome.chars().count();
    (1..=TAMANHO_MAXIMO_DO_NOME_DA_ABA).contains(&tamanho)
        && !nome.trim().is_empty()
        && !nome.trim().eq_ignore_ascii_case("history")
        && !nome.chars().any(|c| c.is_control() || !permitido_no_xml(c))
        && !nome.contains(['[', ']', ':', '*', '?', '/', '\\'])
        && !nome.starts_with('\'')
        && !nome.ends_with('\'')
}

/// Nome da coluna em letras: 0 é `A`, 25 é `Z`, 26 é `AA`.
pub fn letras_da_coluna(indice: usize) -> String {
    let mut n = indice + 1;
    let mut letras = Vec::new();
    while n > 0 {
        n -= 1;
        // `n % 26` cabe em u8.
        letras.push(b'A' + u8::try_from(n % 26).unwrap_or(0));
        n /= 26;
    }
    letras.reverse();
    String::from_utf8(letras).unwrap_or_default()
}

/// Referência de célula (`A1`, `AA1`) de coluna e linha de base 0.
pub fn referencia(coluna: usize, linha: usize) -> String {
    format!("{}{}", letras_da_coluna(coluna), linha + 1)
}

/// Se o caractere pode aparecer em XML 1.0.
fn permitido_no_xml(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r')
        || matches!(c, '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}')
}

/// Escape de texto e de atributo XML; remove o que o XML 1.0 não admite.
pub fn escapar_xml(texto: &str) -> String {
    let mut saida = String::with_capacity(texto.len());
    for c in texto.chars().filter(|c| permitido_no_xml(*c)) {
        match c {
            '&' => saida.push_str("&amp;"),
            '<' => saida.push_str("&lt;"),
            '>' => saida.push_str("&gt;"),
            '"' => saida.push_str("&quot;"),
            '\'' => saida.push_str("&apos;"),
            // O leitor de XML normaliza CR para LF; como referência ele se preserva.
            '\r' => saida.push_str("&#13;"),
            outro => saida.push(outro),
        }
    }
    saida
}

/// Índice do estilo (`cellXfs`): 0 texto, 1 texto em negrito, depois número por casas e
/// negrito.
const fn estilo_do_numero(casas: u8, negrito: bool) -> usize {
    2 + if negrito { FORMATOS_DE_CASAS } else { 0 } + casas as usize
}

const fn estilo_do_texto(negrito: bool) -> usize {
    if negrito { 1 } else { 0 }
}

fn largura_da_celula(celula: &Celula) -> usize {
    match celula {
        Celula::Vazia => 0,
        Celula::Texto(t) => t.lines().map(|l| l.chars().count()).max().unwrap_or(0),
        Celula::Numero { unidades, casas } => formatar_unidades(*unidades, *casas, '.').len(),
    }
}

fn celula_de_texto(saida: &mut String, ref_celula: &str, estilo: usize, texto: &str) {
    let cortado: String = texto
        .chars()
        .filter(|c| permitido_no_xml(*c))
        .take(MAXIMO_DE_CARACTERES_DA_CELULA)
        .collect();
    saida.push_str(&format!(
        "<c r=\"{ref_celula}\" s=\"{estilo}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
        escapar_xml(&cortado)
    ));
}

fn celula_de_numero(saida: &mut String, ref_celula: &str, estilo: usize, valor: &str) {
    saida.push_str(&format!(
        "<c r=\"{ref_celula}\" s=\"{estilo}\"><v>{valor}</v></c>"
    ));
}

fn xml_da_aba(aba: &Aba, selecionada: bool) -> String {
    let colunas = aba
        .linhas
        .iter()
        .map(|l| l.celulas.len())
        .chain(std::iter::once(aba.titulos.len()))
        .max()
        .unwrap_or(0);
    let total_de_linhas = 1 + aba.linhas.len();
    let ultima = if colunas == 0 {
        "A1".to_owned()
    } else {
        referencia(colunas - 1, total_de_linhas - 1)
    };

    let mut x = String::from(CABECALHO_XML);
    x.push_str(&format!("<worksheet xmlns=\"{NS_PLANILHA}\">"));
    x.push_str(&format!("<dimension ref=\"A1:{ultima}\"/>"));
    x.push_str("<sheetViews><sheetView workbookViewId=\"0\"");
    if selecionada {
        x.push_str(" tabSelected=\"1\"");
    }
    x.push_str(
        "><pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/>\
         <selection pane=\"bottomLeft\" activeCell=\"A2\" sqref=\"A2\"/></sheetView></sheetViews>",
    );
    x.push_str("<sheetFormatPr defaultRowHeight=\"15\"/>");
    if colunas > 0 {
        x.push_str("<cols>");
        for c in 0..colunas {
            let mut maior = aba.titulos.get(c).map_or(0, |t| t.chars().count());
            for l in &aba.linhas {
                if let Some(cel) = l.celulas.get(c) {
                    maior = maior.max(largura_da_celula(cel));
                }
            }
            let largura = (maior + 2).clamp(LARGURA_MINIMA, LARGURA_MAXIMA);
            x.push_str(&format!(
                "<col min=\"{n}\" max=\"{n}\" width=\"{largura}\" customWidth=\"1\"/>",
                n = c + 1
            ));
        }
        x.push_str("</cols>");
    }
    x.push_str("<sheetData>");

    // Cabeçalho.
    x.push_str("<row r=\"1\">");
    for (c, t) in aba.titulos.iter().enumerate() {
        celula_de_texto(&mut x, &referencia(c, 0), estilo_do_texto(true), t);
    }
    x.push_str("</row>");
    for (i, linha) in aba.linhas.iter().enumerate() {
        let r = i + 1;
        x.push_str(&format!("<row r=\"{}\">", r + 1));
        for (c, celula) in linha.celulas.iter().enumerate() {
            let ref_celula = referencia(c, r);
            match celula {
                Celula::Vazia => {}
                Celula::Texto(t) => {
                    celula_de_texto(&mut x, &ref_celula, estilo_do_texto(linha.destaque), t)
                }
                Celula::Numero { unidades, casas } => celula_de_numero(
                    &mut x,
                    &ref_celula,
                    estilo_do_numero((*casas).min(4), linha.destaque),
                    &formatar_unidades(*unidades, *casas, '.'),
                ),
            }
        }
        x.push_str("</row>");
    }
    x.push_str("</sheetData></worksheet>");
    x
}

fn xml_dos_tipos(abas: usize) -> String {
    let mut x = String::from(CABECALHO_XML);
    x.push_str("<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">");
    x.push_str("<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>");
    x.push_str("<Default Extension=\"xml\" ContentType=\"application/xml\"/>");
    x.push_str("<Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>");
    for n in 1..=abas {
        x.push_str(&format!(
            "<Override PartName=\"/xl/worksheets/sheet{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"
        ));
    }
    x.push_str("<Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>");
    x.push_str("</Types>");
    x
}

fn xml_das_relacoes_do_pacote() -> String {
    format!(
        "{CABECALHO_XML}<Relationships xmlns=\"{NS_RELACOES_PACOTE}\">\
         <Relationship Id=\"rId1\" Type=\"{TIPO_DOCUMENTO}\" Target=\"xl/workbook.xml\"/>\
         </Relationships>"
    )
}

fn xml_da_pasta(abas: &[Aba]) -> String {
    let mut x = format!(
        "{CABECALHO_XML}<workbook xmlns=\"{NS_PLANILHA}\" xmlns:r=\"{NS_RELACOES_DOC}\">\
         <bookViews><workbookView activeTab=\"0\"/></bookViews><sheets>"
    );
    for (i, aba) in abas.iter().enumerate() {
        x.push_str(&format!(
            "<sheet name=\"{}\" sheetId=\"{n}\" r:id=\"rId{n}\"/>",
            escapar_xml(&aba.nome),
            n = i + 1
        ));
    }
    x.push_str("</sheets></workbook>");
    x
}

fn xml_das_relacoes_da_pasta(abas: usize) -> String {
    let mut x = format!("{CABECALHO_XML}<Relationships xmlns=\"{NS_RELACOES_PACOTE}\">");
    for n in 1..=abas {
        x.push_str(&format!(
            "<Relationship Id=\"rId{n}\" Type=\"{TIPO_PLANILHA}\" Target=\"worksheets/sheet{n}.xml\"/>"
        ));
    }
    x.push_str(&format!(
        "<Relationship Id=\"rId{}\" Type=\"{TIPO_ESTILOS}\" Target=\"styles.xml\"/>",
        abas + 1
    ));
    x.push_str("</Relationships>");
    x
}

/// Estilos: fonte normal e negrito; formatos de 0 a 4 casas; `cellXfs` na ordem de
/// [`estilo_do_numero`].
fn xml_dos_estilos() -> String {
    let mut x = format!("{CABECALHO_XML}<styleSheet xmlns=\"{NS_PLANILHA}\">");
    x.push_str(&format!("<numFmts count=\"{FORMATOS_DE_CASAS}\">"));
    for casas in 0..FORMATOS_DE_CASAS {
        let codigo = if casas == 0 {
            "0".to_owned()
        } else {
            format!("0.{}", "0".repeat(casas))
        };
        x.push_str(&format!(
            "<numFmt numFmtId=\"{}\" formatCode=\"{codigo}\"/>",
            PRIMEIRO_FORMATO + casas
        ));
    }
    x.push_str("</numFmts>");
    x.push_str(
        "<fonts count=\"2\">\
         <font><sz val=\"11\"/><name val=\"Calibri\"/></font>\
         <font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font>\
         </fonts>\
         <fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill>\
         <fill><patternFill patternType=\"gray125\"/></fill></fills>\
         <borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders>\
         <cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>",
    );
    x.push_str(&format!(
        "<cellXfs count=\"{}\">",
        2 + 2 * FORMATOS_DE_CASAS
    ));
    x.push_str("<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>");
    x.push_str(
        "<xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/>",
    );
    for fonte in 0..2 {
        for casas in 0..FORMATOS_DE_CASAS {
            x.push_str(&format!(
                "<xf numFmtId=\"{}\" fontId=\"{fonte}\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\" applyFont=\"1\"/>",
                PRIMEIRO_FORMATO + casas
            ));
        }
    }
    x.push_str("</cellXfs>");
    x.push_str(
        "<cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>\
         </styleSheet>",
    );
    x
}

fn opcoes_do_zip() -> SimpleFileOptions {
    SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(6))
        .last_modified_time(DateTime::DEFAULT)
        .system(System::Unix)
        .unix_permissions(0o644)
        .large_file(false)
}

/// Escreve a planilha com as abas dadas, na ordem dada. Sem abas, sai a aba vazia
/// `aba_vazia` do perfil (`nome_da_aba_vazia`). Nome de aba inválido ou repetido (sem diferenciar maiúsculas) é erro.
pub fn escrever_abas(abas: &[Aba], nome_da_aba_vazia: &str) -> Result<Vec<u8>, ErroXlsx> {
    let vazia;
    let abas = if abas.is_empty() {
        vazia = [Aba {
            nome: nome_da_aba_vazia.to_owned(),
            titulos: Vec::new(),
            linhas: Vec::new(),
        }];
        &vazia[..]
    } else {
        abas
    };
    let mut vistos: Vec<String> = Vec::new();
    for aba in abas {
        let minusculo = aba.nome.to_lowercase();
        if !nome_de_aba_valido(&aba.nome) || vistos.contains(&minusculo) {
            return Err(ErroXlsx::NomeDeAbaInvalido(aba.nome.clone()));
        }
        vistos.push(minusculo);
    }

    let mut partes: Vec<(String, String)> = vec![
        ("[Content_Types].xml".to_owned(), xml_dos_tipos(abas.len())),
        ("_rels/.rels".to_owned(), xml_das_relacoes_do_pacote()),
        ("xl/workbook.xml".to_owned(), xml_da_pasta(abas)),
        (
            "xl/_rels/workbook.xml.rels".to_owned(),
            xml_das_relacoes_da_pasta(abas.len()),
        ),
        ("xl/styles.xml".to_owned(), xml_dos_estilos()),
    ];
    for (i, aba) in abas.iter().enumerate() {
        partes.push((
            format!("xl/worksheets/sheet{}.xml", i + 1),
            xml_da_aba(aba, i == 0),
        ));
    }

    let para_erro = |e: &dyn fmt::Display| ErroXlsx::Zip(e.to_string());
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (nome, conteudo) in &partes {
        zip.start_file(nome.as_str(), opcoes_do_zip())
            .map_err(|e| para_erro(&e))?;
        zip.write_all(conteudo.as_bytes())
            .map_err(|e| para_erro(&e))?;
    }
    let cursor = zip.finish().map_err(|e| para_erro(&e))?;
    Ok(cursor.into_inner())
}

/// Escreve a planilha dos quadros (na ordem dada) e, quando há avisos, a aba "Avisos".
pub fn escrever(
    tabelas: &[&Tabela],
    avisos: &[AvisoQuantitativo],
    planilha: &ConfigPlanilha,
) -> Result<Vec<u8>, ErroXlsx> {
    let mut abas: Vec<Aba> = tabelas
        .iter()
        .map(|t| Aba::do_quadro(t, planilha))
        .collect();
    if !avisos.is_empty() {
        abas.push(Aba::de_avisos(avisos, planilha));
    }
    escrever_abas(&abas, &planilha.aba_vazia)
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::io::Read;
    use zip::ZipArchive;

    /// Escreve com a aba vazia padrão do perfil.
    fn escrever_abas(abas: &[Aba]) -> Result<Vec<u8>, ErroXlsx> {
        super::escrever_abas(abas, &ConfigPlanilha::default().aba_vazia)
    }

    fn partes(bytes: &[u8]) -> Vec<(String, String)> {
        let mut z = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
        (0..z.len())
            .map(|i| {
                let mut f = z.by_index(i).expect("parte");
                let mut s = String::new();
                f.read_to_string(&mut s).expect("utf-8");
                (f.name().expect("nome").into_owned(), s)
            })
            .collect()
    }

    fn aba_de_teste(celulas: Vec<Celula>, destaque: bool) -> Aba {
        Aba {
            nome: "Teste".to_owned(),
            titulos: vec!["A".to_owned(); celulas.len().max(1)],
            linhas: vec![LinhaTabela { celulas, destaque }],
        }
    }

    fn folha(bytes: &[u8], n: usize) -> String {
        partes(bytes)
            .into_iter()
            .find(|(nome, _)| *nome == format!("xl/worksheets/sheet{n}.xml"))
            .expect("folha")
            .1
    }

    #[test]
    fn letras_das_colunas() {
        assert_eq!(letras_da_coluna(0), "A");
        assert_eq!(letras_da_coluna(25), "Z");
        assert_eq!(letras_da_coluna(26), "AA");
        assert_eq!(letras_da_coluna(27), "AB");
        assert_eq!(letras_da_coluna(51), "AZ");
        assert_eq!(letras_da_coluna(52), "BA");
        assert_eq!(letras_da_coluna(701), "ZZ");
        assert_eq!(letras_da_coluna(702), "AAA");
        assert_eq!(referencia(26, 0), "AA1");
        assert_eq!(referencia(0, 9), "A10");
    }

    #[test]
    fn nomes_de_aba() {
        for ok in ["Áreas", "Resumo de acabamentos", "Avisos", &"a".repeat(31)] {
            assert!(nome_de_aba_valido(ok), "{ok}");
        }
        for ruim in [
            "",
            &"a".repeat(32),
            "a[b",
            "a]b",
            "a:b",
            "a*b",
            "a?b",
            "a/b",
            "a\\b",
            "'a",
            "a'",
            // Controle, vazio após o trim e o nome reservado "History".
            "\u{1}",
            "Áreas\u{7}",
            "a\tb",
            "a\u{FFFE}",
            "   ",
            "History",
            "history",
            "HISTORY",
            " History ",
        ] {
            assert!(!nome_de_aba_valido(ruim), "{ruim}");
        }
        for q in Quadro::TODOS {
            assert!(nome_de_aba_valido(nome_da_aba(
                &ConfigPlanilha::default(),
                q
            )));
        }
        let repetida = [
            Aba::de_avisos(&[], &ConfigPlanilha::default()),
            Aba {
                nome: "AVISOS".to_owned(),
                ..Aba::de_avisos(&[], &ConfigPlanilha::default())
            },
        ];
        assert!(matches!(
            escrever_abas(&repetida),
            Err(ErroXlsx::NomeDeAbaInvalido(_))
        ));
        let ruim = Aba {
            nome: "a/b".to_owned(),
            ..Aba::de_avisos(&[], &ConfigPlanilha::default())
        };
        assert!(escrever_abas(&[ruim]).is_err());
    }

    #[test]
    fn escape_xml_e_caracteres_proibidos() {
        assert_eq!(
            escapar_xml("a&b<c>d\"e'f"),
            "a&amp;b&lt;c&gt;d&quot;e&apos;f"
        );
        assert_eq!(escapar_xml("a\u{0}b\u{1}c\u{B}d\u{1F}e\u{FFFE}f"), "abcdef");
        assert_eq!(escapar_xml("a\tb\nc"), "a\tb\nc");
        assert_eq!(escapar_xml("a\rb"), "a&#13;b");
        assert_eq!(escapar_xml("Áreas 😀"), "Áreas 😀");
    }

    #[test]
    fn partes_do_zip_em_ordem_e_com_declaracao() {
        let bytes = escrever_abas(&[
            aba_de_teste(vec![Celula::Texto("x".to_owned())], false),
            Aba::de_avisos(&[], &ConfigPlanilha::default()),
        ])
        .expect("xlsx");
        let p = partes(&bytes);
        let nomes: Vec<&str> = p.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            nomes,
            [
                "[Content_Types].xml",
                "_rels/.rels",
                "xl/workbook.xml",
                "xl/_rels/workbook.xml.rels",
                "xl/styles.xml",
                "xl/worksheets/sheet1.xml",
                "xl/worksheets/sheet2.xml",
            ]
        );
        for (n, conteudo) in &p {
            assert!(
                conteudo.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\""),
                "{n}"
            );
        }
        let pasta = &p[2].1;
        assert!(pasta.contains("<sheet name=\"Teste\" sheetId=\"1\" r:id=\"rId1\"/>"));
        assert!(pasta.contains("<sheet name=\"Avisos\" sheetId=\"2\" r:id=\"rId2\"/>"));
        assert!(p[3].1.contains("Target=\"styles.xml\""));
        // Data fixa no ZIP.
        let mut z = ZipArchive::new(Cursor::new(bytes)).expect("zip");
        for i in 0..z.len() {
            let f = z.by_index(i).expect("parte");
            assert_eq!(f.last_modified(), Some(DateTime::DEFAULT));
        }
    }

    #[test]
    fn texto_com_caracteres_especiais_sai_escapado_e_sempre_como_texto() {
        let bytes = escrever_abas(&[aba_de_teste(
            vec![
                Celula::Texto("Sala & \"copa\" <1>".to_owned()),
                Celula::Texto("=SOMA(A1)".to_owned()),
            ],
            false,
        )])
        .expect("xlsx");
        let f = folha(&bytes, 1);
        assert!(
            f.contains("<t xml:space=\"preserve\">Sala &amp; &quot;copa&quot; &lt;1&gt;</t>"),
            "{f}"
        );
        // Sem `'` de proteção: no xlsx texto é texto.
        assert!(f.contains(">=SOMA(A1)</t>"), "{f}");
        assert!(f.contains("t=\"inlineStr\""));
    }

    #[test]
    fn numero_sai_como_numero_a_partir_do_inteiro() {
        let bytes = escrever_abas(&[aba_de_teste(
            vec![
                Celula::Numero {
                    unidades: 1200,
                    casas: 2,
                },
                Celula::Numero {
                    unidades: -5,
                    casas: 3,
                },
                Celula::Numero {
                    unidades: 7,
                    casas: 0,
                },
            ],
            true,
        )])
        .expect("xlsx");
        let f = folha(&bytes, 1);
        // Linha de destaque: estilos em negrito (2 + 5 + casas).
        assert!(f.contains("<c r=\"A2\" s=\"9\"><v>12.00</v></c>"), "{f}");
        assert!(f.contains("<c r=\"B2\" s=\"10\"><v>-0.005</v></c>"), "{f}");
        assert!(f.contains("<c r=\"C2\" s=\"7\"><v>7</v></c>"), "{f}");
        let estilos = partes(&bytes)[4].1.clone();
        assert!(estilos.contains("formatCode=\"0.00\""));
        assert!(estilos.contains("formatCode=\"0.0000\""));
        assert!(estilos.contains("<cellXfs count=\"12\">"));
    }

    #[test]
    fn vigesima_setima_coluna_e_aa() {
        let celulas = (0..27)
            .map(|i| Celula::Texto(format!("c{i}")))
            .collect::<Vec<_>>();
        let bytes = escrever_abas(&[aba_de_teste(celulas, false)]).expect("xlsx");
        let f = folha(&bytes, 1);
        assert!(f.contains("<c r=\"AA1\""), "{f}");
        assert!(f.contains("<c r=\"AA2\""), "{f}");
        assert!(f.contains("<dimension ref=\"A1:AA2\"/>"), "{f}");
        assert!(f.contains("<col min=\"27\" max=\"27\""), "{f}");
    }

    #[test]
    fn cabecalho_em_negrito_congelado_e_celula_vazia_omitida() {
        let bytes = escrever_abas(&[Aba {
            nome: "T".to_owned(),
            titulos: vec!["Nome".to_owned(), "Valor".to_owned()],
            linhas: vec![LinhaTabela {
                celulas: vec![Celula::Vazia, Celula::Texto("x".to_owned())],
                destaque: false,
            }],
        }])
        .expect("xlsx");
        let f = folha(&bytes, 1);
        assert!(f.contains("<c r=\"A1\" s=\"1\" t=\"inlineStr\">"), "{f}");
        assert!(f.contains("state=\"frozen\""), "{f}");
        assert!(!f.contains("r=\"A2\""), "{f}");
        assert!(f.contains("<c r=\"B2\" s=\"0\""), "{f}");
    }

    #[test]
    fn sem_abas_sai_aba_vazia_que_abre() {
        let bytes = escrever(&[], &[], &ConfigPlanilha::default()).expect("xlsx");
        let p = partes(&bytes);
        assert!(p[2].1.contains("name=\"Quantitativos\""));
        let f = folha(&bytes, 1);
        assert!(!f.contains("<cols>"));
        assert!(f.contains("<dimension ref=\"A1:A1\"/>"), "{f}");
    }

    #[test]
    fn avisos_viram_aba_e_o_zip_e_deterministico() {
        let avisos = vec![AvisoQuantitativo {
            codigo: "QT003",
            texto: "Porta \"P1\" & cia".to_owned(),
        }];
        let a = escrever(&[], &avisos, &ConfigPlanilha::default()).expect("a");
        let b = escrever(&[], &avisos, &ConfigPlanilha::default()).expect("b");
        assert_eq!(a, b);
        let p = partes(&a);
        assert!(p[2].1.contains("name=\"Avisos\""));
        let f = folha(&a, 1);
        assert!(f.contains(">QT003</t>"));
        assert!(f.contains("Porta &quot;P1&quot; &amp; cia"));
    }
}
