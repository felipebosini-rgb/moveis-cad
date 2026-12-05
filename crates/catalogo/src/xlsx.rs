//! Leitura e escrita mínimas de pastas de trabalho do Excel (`.xlsx`).
//!
//! Só o que a planilha do catálogo precisa: abas com texto e números em células, nada de
//! fórmula calculada, estilo, imagem ou macro. Um `.xlsx` é um ZIP com partes em XML.
//!
//! # Defesas
//!
//! O arquivo vem do usuário e pode ser estragado ou malicioso: o tamanho do arquivo, o de cada
//! parte **depois de descomprimida** (contado ao ler, não pelo que o ZIP declara), a
//! quantidade de abas, de linhas, de colunas e o tamanho de cada texto têm limite
//! ([`Limites`]); o XML é lido sem DTD (sem entidades externas) e com limite de nós.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{Cursor, Read, Write};

use roxmltree::{Document, Node, ParsingOptions};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// Limites da leitura.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limites {
    /// Tamanho do arquivo `.xlsx` inteiro.
    pub arquivo: u64,
    /// Tamanho de cada parte do ZIP depois de descomprimida.
    pub parte: u64,
    pub abas: usize,
    pub linhas: usize,
    pub colunas: usize,
    /// Caracteres de um texto de célula.
    pub texto: usize,
    /// Nós de cada parte XML.
    pub nos: u32,
    /// Caracteres de texto somados em **todas** as células de **todas** as abas. Um texto
    /// compartilhado citado em milhões de células passa pelos limites de cima, mas multiplica a
    /// memória; este limite cobre a soma.
    pub texto_total: u64,
}

impl Default for Limites {
    fn default() -> Self {
        Limites {
            arquivo: 16 * 1024 * 1024,
            parte: 32 * 1024 * 1024,
            abas: 32,
            linhas: 20_000,
            colunas: 64,
            texto: 4_096,
            nos: 4_000_000,
            texto_total: 8 * 1024 * 1024,
        }
    }
}

/// Uma célula lida.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Celula {
    /// O conteúdo como o Excel guardou: texto, ou o número em notação com ponto decimal.
    pub valor: String,
    /// A célula guarda texto (e não um número, um sim/não ou uma data). Quem digitou `2.750` como texto
    /// quis dizer duas coisas diferentes em países diferentes; só o texto é ambíguo.
    pub e_texto: bool,
}

impl Celula {
    /// Célula de texto.
    pub fn texto(valor: impl Into<String>) -> Self {
        Celula {
            valor: valor.into(),
            e_texto: true,
        }
    }

    /// Célula numérica (o `valor` precisa ser um número com ponto decimal).
    pub fn numero(valor: impl Into<String>) -> Self {
        Celula {
            valor: valor.into(),
            e_texto: false,
        }
    }
}

/// Uma aba: linhas densas (coluna 0 = A), sem as linhas vazias do fim.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Aba {
    pub nome: String,
    pub linhas: Vec<Vec<Celula>>,
}

/// A pasta de trabalho lida.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pasta {
    pub abas: Vec<Aba>,
}

impl Pasta {
    /// A aba de nome dado (sem diferenciar maiúsculas de minúsculas nem espaços nas pontas).
    pub fn aba(&self, nome: &str) -> Option<&Aba> {
        let procurado = nome.trim().to_lowercase();
        self.abas
            .iter()
            .find(|a| a.nome.trim().to_lowercase() == procurado)
    }
}

/// Por que o arquivo não foi lido.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroXlsx {
    /// Não é um arquivo do Excel (`.xlsx`): não abre como ZIP.
    NaoEXlsx(String),
    /// Falta uma parte que todo `.xlsx` tem.
    ParteAusente(String),
    /// O XML de uma parte está estragado.
    XmlInvalido { parte: String, motivo: String },
    /// Passa de um dos [`Limites`].
    Grande(String),
}

impl fmt::Display for ErroXlsx {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroXlsx::NaoEXlsx(m) => write!(
                f,
                "o arquivo não é uma planilha do Excel (.xlsx): {m}. Planilhas antigas (.xls) e \
                 arquivos de texto (.csv) precisam ser salvos como .xlsx"
            ),
            ErroXlsx::ParteAusente(p) => write!(
                f,
                "a planilha está incompleta: falta a parte {p:?} do arquivo"
            ),
            ErroXlsx::XmlInvalido { parte, motivo } => {
                write!(f, "a parte {parte:?} da planilha está estragada: {motivo}")
            }
            ErroXlsx::Grande(m) => write!(f, "a planilha é grande demais: {m}"),
        }
    }
}

impl std::error::Error for ErroXlsx {}

const NS_RELACAO: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// Lê as abas de um `.xlsx`.
pub fn ler(bytes: &[u8], limites: &Limites) -> Result<Pasta, ErroXlsx> {
    if bytes.len() as u64 > limites.arquivo {
        return Err(ErroXlsx::Grande(format!(
            "o arquivo passa de {} MB",
            limites.arquivo / (1024 * 1024)
        )));
    }
    let mut zip =
        ZipArchive::new(Cursor::new(bytes)).map_err(|e| ErroXlsx::NaoEXlsx(e.to_string()))?;
    let mut ler_parte = |nome: &str| -> Result<Option<String>, ErroXlsx> {
        let entrada = match zip.by_name(nome) {
            Ok(e) => e,
            Err(zip::result::ZipError::FileNotFound) => return Ok(None),
            Err(e) => return Err(ErroXlsx::NaoEXlsx(e.to_string())),
        };
        let mut texto = Vec::new();
        // Conta o que sai da descompressão: o tamanho declarado no ZIP pode mentir.
        entrada
            .take(limites.parte + 1)
            .read_to_end(&mut texto)
            .map_err(|e| ErroXlsx::NaoEXlsx(format!("{nome}: {e}")))?;
        if texto.len() as u64 > limites.parte {
            return Err(ErroXlsx::Grande(format!(
                "a parte {nome:?} passa de {} MB descomprimida",
                limites.parte / (1024 * 1024)
            )));
        }
        String::from_utf8(texto)
            .map(Some)
            .map_err(|_| ErroXlsx::XmlInvalido {
                parte: nome.into(),
                motivo: "não está em UTF-8".into(),
            })
    };

    let workbook = ler_parte("xl/workbook.xml")?
        .ok_or_else(|| ErroXlsx::ParteAusente("xl/workbook.xml".into()))?;
    let relacoes = ler_parte("xl/_rels/workbook.xml.rels")?
        .ok_or_else(|| ErroXlsx::ParteAusente("xl/_rels/workbook.xml.rels".into()))?;
    let textos = match ler_parte("xl/sharedStrings.xml")? {
        Some(xml) => textos_compartilhados(&xml, limites)?,
        None => Vec::new(),
    };

    let doc_wb = analisar("xl/workbook.xml", &workbook, limites)?;
    let doc_rel = analisar("xl/_rels/workbook.xml.rels", &relacoes, limites)?;
    let alvos: BTreeMap<&str, &str> = doc_rel
        .descendants()
        .filter(|n| n.has_tag_name("Relationship"))
        .filter_map(|n| Some((n.attribute("Id")?, n.attribute("Target")?)))
        .collect();

    let mut abas = Vec::new();
    let mut orcamento = limites.texto_total;
    for aba in doc_wb.descendants().filter(|n| n.has_tag_name("sheet")) {
        let nome = aba.attribute("name").unwrap_or("").to_owned();
        let id = aba
            .attribute((NS_RELACAO, "id"))
            .ok_or_else(|| ErroXlsx::XmlInvalido {
                parte: "xl/workbook.xml".into(),
                motivo: format!("a aba {nome:?} não aponta para uma parte"),
            })?;
        let alvo = alvos.get(id).ok_or_else(|| ErroXlsx::XmlInvalido {
            parte: "xl/_rels/workbook.xml.rels".into(),
            motivo: format!("a aba {nome:?} aponta para {id:?}, que não existe"),
        })?;
        let caminho = match alvo.strip_prefix('/') {
            Some(absoluto) => absoluto.to_owned(),
            None => format!("xl/{alvo}"),
        };
        if abas.len() >= limites.abas {
            return Err(ErroXlsx::Grande(format!("mais de {} abas", limites.abas)));
        }
        let xml = ler_parte(&caminho)?.ok_or_else(|| ErroXlsx::ParteAusente(caminho.clone()))?;
        let linhas =
            ler_aba(&caminho, &xml, &textos, limites, &mut orcamento).map_err(|e| match e {
                ErroXlsx::Grande(m) => ErroXlsx::Grande(format!("aba {nome:?}: {m}")),
                outro => outro,
            })?;
        abas.push(Aba { nome, linhas });
    }
    Ok(Pasta { abas })
}

fn analisar<'a>(parte: &str, xml: &'a str, limites: &Limites) -> Result<Document<'a>, ErroXlsx> {
    let opcoes = ParsingOptions {
        // Sem DTD: sem entidades definidas pelo arquivo (a "bomba de bilhão de risos").
        allow_dtd: false,
        nodes_limit: limites.nos,
        ..ParsingOptions::default()
    };
    Document::parse_with_options(xml, opcoes).map_err(|e| ErroXlsx::XmlInvalido {
        parte: parte.into(),
        motivo: e.to_string(),
    })
}

/// O texto de um nó `<si>` ou `<is>`: todos os `<t>` de dentro, menos os da pronúncia
/// (`<rPh>`, furigana).
fn texto_do_no(no: Node<'_, '_>) -> String {
    let mut texto = String::new();
    for t in no.descendants().filter(|n| n.has_tag_name("t")) {
        if t.ancestors().any(|a| a.has_tag_name("rPh")) {
            continue;
        }
        texto.push_str(t.text().unwrap_or(""));
    }
    texto
}

fn textos_compartilhados(xml: &str, limites: &Limites) -> Result<Vec<String>, ErroXlsx> {
    let doc = analisar("xl/sharedStrings.xml", xml, limites)?;
    Ok(doc
        .descendants()
        .filter(|n| n.has_tag_name("si"))
        .map(texto_do_no)
        .collect())
}

/// A coluna (0 = A) de uma referência como `C7`, e a linha (0 = 1).
fn posicao(referencia: &str) -> Option<(usize, usize)> {
    let letras = referencia
        .chars()
        .take_while(char::is_ascii_alphabetic)
        .count();
    if letras == 0 || letras > 3 {
        return None;
    }
    let (col, lin) = referencia.split_at(letras);
    let mut coluna = 0usize;
    for c in col.chars() {
        coluna = coluna * 26 + (c.to_ascii_uppercase() as usize - 'A' as usize + 1);
    }
    let linha: usize = lin.parse().ok()?;
    (linha >= 1).then(|| (linha - 1, coluna - 1))
}

fn ler_aba(
    parte: &str,
    xml: &str,
    textos: &[String],
    limites: &Limites,
    orcamento: &mut u64,
) -> Result<Vec<Vec<Celula>>, ErroXlsx> {
    let doc = analisar(parte, xml, limites)?;
    let estragado = |motivo: String| ErroXlsx::XmlInvalido {
        parte: parte.into(),
        motivo,
    };
    let mut celulas: BTreeMap<(usize, usize), Celula> = BTreeMap::new();
    let mut proxima_linha = 0usize;
    for linha in doc.descendants().filter(|n| n.has_tag_name("row")) {
        let indice = match linha.attribute("r") {
            Some(r) => {
                r.parse::<usize>()
                    .ok()
                    .filter(|&n| n >= 1)
                    .ok_or_else(|| estragado(format!("número de linha {r:?} inválido")))?
                    - 1
            }
            None => proxima_linha,
        };
        proxima_linha = indice.saturating_add(1);
        if indice >= limites.linhas {
            // Linhas formatadas mas vazias lá embaixo não contam; só o que tem conteúdo.
            let tem_conteudo = linha.children().any(|c| {
                c.has_tag_name("c")
                    && c.children()
                        .any(|f| f.has_tag_name("v") || f.has_tag_name("is"))
            });
            if tem_conteudo {
                return Err(ErroXlsx::Grande(format!(
                    "a aba tem dados além da linha {}",
                    limites.linhas
                )));
            }
            continue;
        }
        let mut proxima_coluna = 0usize;
        for c in linha.children().filter(|n| n.has_tag_name("c")) {
            let (coluna, _) = match c.attribute("r") {
                Some(r) => posicao(r)
                    .map(|(l, col)| (col, l))
                    .ok_or_else(|| estragado(format!("referência de célula {r:?} inválida")))?,
                None => (proxima_coluna, indice),
            };
            proxima_coluna = coluna.saturating_add(1);
            let tipo = c.attribute("t").unwrap_or("n");
            let valor_v = c
                .children()
                .find(|f| f.has_tag_name("v"))
                .and_then(|v| v.text())
                .unwrap_or("");
            let (valor, e_texto) = match tipo {
                "s" => {
                    let i: usize = valor_v.trim().parse().map_err(|_| {
                        estragado(format!("texto compartilhado {valor_v:?} inválido"))
                    })?;
                    let t = textos.get(i).ok_or_else(|| {
                        estragado(format!("o texto compartilhado {i} não existe"))
                    })?;
                    (t.clone(), true)
                }
                "inlineStr" => (
                    c.children()
                        .find(|f| f.has_tag_name("is"))
                        .map(texto_do_no)
                        .unwrap_or_default(),
                    true,
                ),
                "str" | "e" => (valor_v.to_owned(), true),
                "b" => (
                    (if valor_v.trim() == "1" { "1" } else { "0" }).to_owned(),
                    false,
                ),
                _ => (valor_v.trim().to_owned(), false),
            };
            if valor.chars().count() > limites.texto {
                return Err(ErroXlsx::Grande(format!(
                    "um texto passa de {} caracteres",
                    limites.texto
                )));
            }
            if valor.is_empty() {
                continue;
            }
            let gasto = valor.chars().count() as u64;
            if gasto > *orcamento {
                return Err(ErroXlsx::Grande(format!(
                    "os textos somados passam de {} milhões de caracteres",
                    limites.texto_total / (1024 * 1024)
                )));
            }
            *orcamento -= gasto;
            if coluna >= limites.colunas {
                return Err(ErroXlsx::Grande(format!(
                    "a aba tem dados além da coluna {}",
                    limites.colunas
                )));
            }
            celulas.insert((indice, coluna), Celula { valor, e_texto });
        }
    }
    let Some(&(ultima_linha, _)) = celulas.keys().next_back() else {
        return Ok(Vec::new());
    };
    let colunas = celulas.keys().map(|&(_, c)| c).max().unwrap_or(0) + 1;
    let mut linhas = vec![vec![Celula::default(); colunas]; ultima_linha + 1];
    for ((l, c), celula) in celulas {
        linhas[l][c] = celula;
    }
    Ok(linhas)
}

// ------------------------------------------------------------------ escrita

/// Uma aba para escrever. Células de texto saem como texto e as numéricas como número.
pub struct AbaParaEscrever<'a> {
    pub nome: &'a str,
    pub linhas: &'a [Vec<Celula>],
    /// Larguras das colunas, em caracteres (`None` = padrão do Excel).
    pub larguras: &'a [f64],
}

fn escapar(texto: &str) -> String {
    let mut s = String::with_capacity(texto.len());
    for c in texto.chars() {
        match c {
            '&' => s.push_str("&amp;"),
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            '"' => s.push_str("&quot;"),
            // Caracteres de controle não existem em XML 1.0 (menos tab e quebra de linha).
            c if (c as u32) < 0x20 && c != '\t' && c != '\n' => {}
            c => s.push(c),
        }
    }
    s
}

fn letra_da_coluna(mut coluna: usize) -> String {
    let mut letras = Vec::new();
    loop {
        letras.push(b'A' + (coluna % 26) as u8);
        if coluna < 26 {
            break;
        }
        coluna = coluna / 26 - 1;
    }
    letras.reverse();
    String::from_utf8(letras).expect("letras ASCII")
}

fn xml_da_aba(aba: &AbaParaEscrever<'_>) -> String {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">",
    );
    if !aba.larguras.is_empty() {
        xml.push_str("<cols>");
        for (i, l) in aba.larguras.iter().enumerate() {
            xml.push_str(&format!(
                "<col min=\"{0}\" max=\"{0}\" width=\"{1}\" customWidth=\"1\"/>",
                i + 1,
                l
            ));
        }
        xml.push_str("</cols>");
    }
    xml.push_str("<sheetData>");
    for (i, linha) in aba.linhas.iter().enumerate() {
        xml.push_str(&format!("<row r=\"{}\">", i + 1));
        for (j, c) in linha.iter().enumerate() {
            if c.valor.is_empty() {
                continue;
            }
            let ref_ = format!("{}{}", letra_da_coluna(j), i + 1);
            // Estilo 1 = negrito, só no cabeçalho (primeira linha).
            let estilo = if i == 0 { " s=\"1\"" } else { "" };
            if c.e_texto {
                xml.push_str(&format!(
                    "<c r=\"{ref_}\"{estilo} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                    escapar(&c.valor)
                ));
            } else {
                xml.push_str(&format!(
                    "<c r=\"{ref_}\"{estilo}><v>{}</v></c>",
                    escapar(&c.valor)
                ));
            }
        }
        xml.push_str("</row>");
    }
    xml.push_str("</sheetData></worksheet>");
    xml
}

/// Escreve um `.xlsx` com as abas dadas (o Excel, o LibreOffice e o Google Planilhas abrem).
/// A saída é determinística: o mesmo conteúdo dá os mesmos bytes.
pub fn escrever(abas: &[AbaParaEscrever<'_>]) -> Vec<u8> {
    let opcoes = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::DEFAULT);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let mut gravar = |nome: &str, conteudo: &str| {
        zip.start_file(nome, opcoes)
            .expect("começar parte na memória");
        zip.write_all(conteudo.as_bytes())
            .expect("gravar na memória");
    };

    let mut tipos = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
         <Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>",
    );
    let mut workbook = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets>",
    );
    let mut relacoes = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    );
    for (i, aba) in abas.iter().enumerate() {
        let n = i + 1;
        tipos.push_str(&format!(
            "<Override PartName=\"/xl/worksheets/sheet{n}.xml\" \
             ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"
        ));
        workbook.push_str(&format!(
            "<sheet name=\"{}\" sheetId=\"{n}\" r:id=\"rId{n}\"/>",
            escapar(aba.nome)
        ));
        relacoes.push_str(&format!(
            "<Relationship Id=\"rId{n}\" \
             Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" \
             Target=\"worksheets/sheet{n}.xml\"/>"
        ));
    }
    let estilos_id = abas.len() + 1;
    relacoes.push_str(&format!(
        "<Relationship Id=\"rId{estilos_id}\" \
         Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" \
         Target=\"styles.xml\"/></Relationships>"
    ));
    tipos.push_str("</Types>");
    workbook.push_str("</sheets></workbook>");

    gravar("[Content_Types].xml", &tipos);
    gravar(
        "_rels/.rels",
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" \
         Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" \
         Target=\"xl/workbook.xml\"/></Relationships>",
    );
    gravar("xl/workbook.xml", &workbook);
    gravar("xl/_rels/workbook.xml.rels", &relacoes);
    gravar(
        "xl/styles.xml",
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
         <fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font>\
         <font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts>\
         <fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill>\
         <fill><patternFill patternType=\"gray125\"/></fill></fills>\
         <borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders>\
         <cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>\
         <cellXfs count=\"2\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>\
         <xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/></cellXfs>\
         <cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>\
         </styleSheet>",
    );
    for (i, aba) in abas.iter().enumerate() {
        gravar(
            &format!("xl/worksheets/sheet{}.xml", i + 1),
            &xml_da_aba(aba),
        );
    }
    zip.finish().expect("fechar o ZIP na memória").into_inner()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta_de_exemplo() -> Vec<u8> {
        let a = vec![
            vec![Celula::texto("código"), Celula::texto("espessura (mm)")],
            vec![Celula::texto("MDF & <18>"), Celula::numero("18.5")],
        ];
        let b = vec![vec![Celula::texto("só um")]];
        escrever(&[
            AbaParaEscrever {
                nome: "Chapas",
                linhas: &a,
                larguras: &[14.0, 12.0],
            },
            AbaParaEscrever {
                nome: "Fitas",
                linhas: &b,
                larguras: &[],
            },
        ])
    }

    #[test]
    fn escrever_e_ler_voltam_iguais() {
        let bytes = pasta_de_exemplo();
        let pasta = ler(&bytes, &Limites::default()).unwrap();
        assert_eq!(pasta.abas.len(), 2);
        let chapas = pasta.aba(" chapas ").unwrap();
        assert_eq!(chapas.linhas[1][0], Celula::texto("MDF & <18>"));
        assert_eq!(chapas.linhas[1][1], Celula::numero("18.5"));
        assert_eq!(pasta.aba("FITAS").unwrap().linhas[0][0].valor, "só um");
    }

    #[test]
    fn a_escrita_e_deterministica() {
        assert_eq!(pasta_de_exemplo(), pasta_de_exemplo());
    }

    #[test]
    fn referencias_de_celula() {
        assert_eq!(posicao("A1"), Some((0, 0)));
        assert_eq!(posicao("C7"), Some((6, 2)));
        assert_eq!(posicao("AA10"), Some((9, 26)));
        assert_eq!(posicao("7"), None);
        assert_eq!(posicao("A0"), None);
        assert_eq!(letra_da_coluna(0), "A");
        assert_eq!(letra_da_coluna(25), "Z");
        assert_eq!(letra_da_coluna(26), "AA");
        assert_eq!(letra_da_coluna(27), "AB");
    }

    #[test]
    fn nao_e_zip() {
        let e = ler(b"id;nome\n1;x", &Limites::default()).unwrap_err();
        assert!(matches!(e, ErroXlsx::NaoEXlsx(_)), "{e:?}");
        assert!(e.to_string().contains(".xlsx"));
    }

    #[test]
    fn arquivo_grande_demais() {
        let limites = Limites {
            arquivo: 10,
            ..Limites::default()
        };
        assert!(matches!(
            ler(&pasta_de_exemplo(), &limites),
            Err(ErroXlsx::Grande(_))
        ));
    }

    #[test]
    fn parte_descomprimida_grande_demais() {
        let limites = Limites {
            parte: 100,
            ..Limites::default()
        };
        assert!(matches!(
            ler(&pasta_de_exemplo(), &limites),
            Err(ErroXlsx::Grande(_))
        ));
    }

    #[test]
    fn linhas_demais_com_conteudo() {
        let limites = Limites {
            linhas: 1,
            ..Limites::default()
        };
        assert!(matches!(
            ler(&pasta_de_exemplo(), &limites),
            Err(ErroXlsx::Grande(_))
        ));
    }

    /// Monta um ZIP com as partes dadas (para testar o que o Excel escreve de verdade e que o
    /// nosso escritor não escreve: textos compartilhados, números, booleanos).
    fn zip_de(partes: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (nome, conteudo) in partes {
            zip.start_file(*nome, SimpleFileOptions::default()).unwrap();
            zip.write_all(conteudo.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    const WORKBOOK: &str = "<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
        xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
        <sheets><sheet name=\"Chapas\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>";
    const RELACOES: &str = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"x\" Target=\"/xl/worksheets/sheet1.xml\"/></Relationships>";

    #[test]
    fn le_o_que_o_excel_escreve() {
        let textos = "<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
            <si><t>código</t></si>\
            <si><r><t>MDF </t></r><r><t>Branco</t></r><rPh><t>ignorado</t></rPh></si></sst>";
        let folha = "<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>\
            <row r=\"1\"><c r=\"A1\" t=\"s\"><v>0</v></c><c r=\"C1\" t=\"s\"><v>1</v></c></row>\
            <row r=\"3\"><c r=\"B3\"><v>1.8E1</v></c><c r=\"C3\" t=\"b\"><v>1</v></c></row>\
            </sheetData></worksheet>";
        let bytes = zip_de(&[
            ("xl/workbook.xml", WORKBOOK),
            ("xl/_rels/workbook.xml.rels", RELACOES),
            ("xl/sharedStrings.xml", textos),
            ("xl/worksheets/sheet1.xml", folha),
        ]);
        let pasta = ler(&bytes, &Limites::default()).unwrap();
        let l = &pasta.abas[0].linhas;
        assert_eq!(l.len(), 3);
        assert_eq!(l[0][0], Celula::texto("código"));
        assert_eq!(l[0][1], Celula::default());
        assert_eq!(l[0][2], Celula::texto("MDF Branco"));
        assert_eq!(l[2][1], Celula::numero("1.8E1"));
        assert_eq!(l[2][2], Celula::numero("1"));
        assert!(l[1].iter().all(|c| c.valor.is_empty()));
    }

    #[test]
    fn dtd_e_recusado() {
        let folha = "<!DOCTYPE x [<!ENTITY a \"aaaa\">]><worksheet><sheetData/></worksheet>";
        let bytes = zip_de(&[
            ("xl/workbook.xml", WORKBOOK),
            ("xl/_rels/workbook.xml.rels", RELACOES),
            ("xl/worksheets/sheet1.xml", folha),
        ]);
        assert!(matches!(
            ler(&bytes, &Limites::default()),
            Err(ErroXlsx::XmlInvalido { .. })
        ));
    }

    #[test]
    fn parte_ausente() {
        let bytes = zip_de(&[("xl/workbook.xml", WORKBOOK)]);
        assert!(matches!(
            ler(&bytes, &Limites::default()),
            Err(ErroXlsx::ParteAusente(_))
        ));
        let bytes = zip_de(&[
            ("xl/workbook.xml", WORKBOOK),
            ("xl/_rels/workbook.xml.rels", RELACOES),
        ]);
        assert!(matches!(
            ler(&bytes, &Limites::default()),
            Err(ErroXlsx::ParteAusente(p)) if p == "xl/worksheets/sheet1.xml"
        ));
    }
}
