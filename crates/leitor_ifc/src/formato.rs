//! Reconhecimento do formato pelos bytes e leitura do cabeçalho STEP (`FILE_SCHEMA`,
//! `FILE_NAME`, `IFCAPPLICATION`). Tudo sem alocar além do texto que já está na memória.

use crate::erro::Erro;
use crate::relatorio::Esquema;

/// Assinatura do cabeçalho STEP (ISO 10303-21).
const ASSINATURA_STEP: &[u8] = b"ISO-10303-21;";
/// Assinatura de um arquivo ZIP (local file header).
const ASSINATURA_ZIP: &[u8] = b"PK\x03\x04";
/// Assinatura de um ZIP vazio (só o registro final: não tem entrada nenhuma).
const ASSINATURA_ZIP_VAZIO: &[u8] = b"PK\x05\x06";

/// Formato reconhecido pelos primeiros bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Formato {
    /// STEP (`.ifc`).
    Step,
    /// ZIP (`.ifczip`): precisa ser descompactado antes.
    Zip,
    /// JSON (IFC5/IFCX): ainda não lido nesta etapa.
    Json,
    /// Nenhum dos anteriores.
    Outro,
}

/// Posição do primeiro byte útil: pula o BOM UTF-8 e os espaços (inclusive quebras de linha)
/// do começo.
pub(crate) fn inicio_util(bytes: &[u8]) -> usize {
    let mut i = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        3
    } else {
        0
    };
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

/// Reconhece o formato pelos primeiros bytes. Só olha o começo do arquivo.
pub(crate) fn detectar(bytes: &[u8]) -> Formato {
    if bytes.starts_with(ASSINATURA_ZIP) || bytes.starts_with(ASSINATURA_ZIP_VAZIO) {
        return Formato::Zip;
    }
    let inicio = inicio_util(bytes);
    let resto = &bytes[inicio..];
    if resto.starts_with(ASSINATURA_STEP) {
        Formato::Step
    } else if resto.first() == Some(&b'{') {
        Formato::Json
    } else {
        Formato::Outro
    }
}

/// O que o cabeçalho STEP diz sobre o arquivo.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Cabecalho {
    /// Esquema declarado em `FILE_SCHEMA`.
    pub esquema: Esquema,
    /// Sistema de origem (6º argumento de `FILE_NAME`), se houver.
    pub origem: Option<String>,
    /// Se a seção `DATA;` existe.
    pub tem_dados: bool,
}

/// Lê o cabeçalho do texto STEP. Não falha por cabeçalho incompleto: o que faltar vira `None`
/// ou `Desconhecido`, e a conferência de "arquivo incompleto" é feita por quem chama.
pub(crate) fn ler_cabecalho(texto: &[u8]) -> Result<Cabecalho, Erro> {
    let inicio = inicio_util(texto);
    // A seção de dados começa com o token `DATA;`, depois de espaço, quebra de linha (LF ou CR)
    // ou `;` (o `ENDSEC; DATA;` numa linha só também vale).
    let tem_dados = encontrar_token_data(&texto[inicio..]).is_some();
    let mut esquema = Esquema::Desconhecido;
    let mut origem = None;
    // FILE_SCHEMA(('IFC4X3_ADD2')): o primeiro texto entre aspas é o nome do esquema.
    if let Some(p) = encontrar(texto, b"FILE_SCHEMA")
        && let Some(args) = conteudo_entre_parenteses(&texto[p..])
        && let Some(nome) = primeira_string(args)
    {
        esquema = Esquema::de_nome(&nome);
    }
    if let Some(p) = encontrar(texto, b"FILE_NAME")
        && let Some(args) = conteudo_entre_parenteses(&texto[p..])
    {
        let partes = dividir_argumentos(args);
        origem = partes.get(5).and_then(|a| texto_de_argumento(a));
    }
    Ok(Cabecalho {
        esquema,
        origem,
        tem_dados,
    })
}

/// Posição do token `DATA;` (início da seção de dados): precedido por início do texto, espaço,
/// tabulação, quebra de linha (LF ou CR) ou `;`.
pub(crate) fn encontrar_token_data(texto: &[u8]) -> Option<usize> {
    const TOKEN: &[u8] = b"DATA;";
    texto.windows(TOKEN.len()).enumerate().find_map(|(i, w)| {
        let antes_ok = i == 0 || matches!(texto[i - 1], b' ' | b'\t' | b'\n' | b'\r' | b';');
        (w == TOKEN && antes_ok).then_some(i)
    })
}

/// Posição da primeira ocorrência de `padrao` em `texto`.
pub(crate) fn encontrar(texto: &[u8], padrao: &[u8]) -> Option<usize> {
    texto.windows(padrao.len()).position(|w| w == padrao)
}

/// O texto entre o primeiro `(` e o `)` que o fecha (respeitando aspas), a partir de `texto`.
/// Iterativo, sem limite de profundidade (só conta parênteses).
pub(crate) fn conteudo_entre_parenteses(texto: &[u8]) -> Option<&str> {
    let abre = texto.iter().position(|&b| b == b'(')?;
    let mut profundidade = 0usize;
    let mut em_texto = false;
    for (i, &b) in texto.iter().enumerate().skip(abre) {
        if em_texto {
            if b == b'\'' {
                em_texto = false;
            }
            continue;
        }
        match b {
            b'\'' => em_texto = true,
            b'(' => profundidade += 1,
            b')' => {
                profundidade -= 1;
                if profundidade == 0 {
                    return std::str::from_utf8(&texto[abre + 1..i]).ok();
                }
            }
            b';' => return None,
            _ => {}
        }
    }
    None
}

/// Divide os argumentos do primeiro nível de `texto` por vírgulas (respeitando aspas e parênteses).
pub(crate) fn dividir_argumentos(texto: &str) -> Vec<&str> {
    let mut partes = Vec::new();
    let mut profundidade = 0usize;
    let mut em_texto = false;
    let mut inicio = 0;
    for (i, b) in texto.bytes().enumerate() {
        if em_texto {
            if b == b'\'' {
                em_texto = false;
            }
            continue;
        }
        match b {
            b'\'' => em_texto = true,
            b'(' => profundidade += 1,
            b')' => profundidade = profundidade.saturating_sub(1),
            b',' if profundidade == 0 => {
                partes.push(texto[inicio..i].trim());
                inicio = i + 1;
            }
            _ => {}
        }
    }
    partes.push(texto[inicio..].trim());
    partes
}

/// Primeiro texto entre aspas simples de `texto` (sem as aspas).
pub(crate) fn primeira_string(texto: &str) -> Option<String> {
    let inicio = texto.find('\'')? + 1;
    let fim = texto[inicio..].find('\'')? + inicio;
    Some(texto[inicio..fim].to_string())
}

/// Texto de um argumento STEP: `'abc'` vira `abc`; `$` e `*` viram `None`.
pub(crate) fn texto_de_argumento(argumento: &str) -> Option<String> {
    let a = argumento.trim();
    if a.starts_with('\'') && a.ends_with('\'') && a.len() >= 2 {
        Some(a[1..a.len() - 1].replace("''", "'"))
    } else {
        None
    }
}

impl Esquema {
    /// Esquema a partir do nome declarado em `FILE_SCHEMA`.
    pub(crate) fn de_nome(nome: &str) -> Self {
        let maiusculo = nome.trim().to_ascii_uppercase();
        if maiusculo.starts_with("IFC4X3") {
            Self::Ifc4x3
        } else if maiusculo.starts_with("IFC4") {
            Self::Ifc4
        } else if maiusculo.starts_with("IFC2X3") {
            Self::Ifc2x3
        } else if maiusculo.is_empty() {
            Self::Desconhecido
        } else {
            Self::Outro(nome.trim().to_string())
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn detecta_step_com_bom_e_espacos() {
        assert_eq!(detectar(b"ISO-10303-21;\nHEADER;"), Formato::Step);
        let mut com_bom = vec![0xEF, 0xBB, 0xBF];
        com_bom.extend_from_slice(b"  \r\n ISO-10303-21;");
        assert_eq!(detectar(&com_bom), Formato::Step);
        assert_eq!(detectar(b"PK\x03\x04resto"), Formato::Zip);
        assert_eq!(detectar(b"PK\x05\x06resto"), Formato::Zip);
        assert_eq!(detectar(b"  {\"header\": {}}"), Formato::Json);
        assert_eq!(detectar(b"<html>"), Formato::Outro);
        assert_eq!(detectar(b""), Formato::Outro);
    }

    #[test]
    fn le_esquema_origem_e_dados() {
        let texto = b"ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [X]'),'2;1');\nFILE_NAME('a.ifc','2026-01-01T00:00:00',('Fulano'),('Org'),'pre','Sistema X','');\nFILE_SCHEMA(('IFC4X3_ADD2'));\nENDSEC;\nDATA;\n#1=IFCPROJECT('x',$,$,$,$,$,$,$,$);\nENDSEC;\nEND-ISO-10303-21;\n";
        let c = ler_cabecalho(texto).unwrap();
        assert_eq!(c.esquema, Esquema::Ifc4x3);
        assert_eq!(c.origem.as_deref(), Some("Sistema X"));
        assert!(c.tem_dados);
    }

    #[test]
    fn token_data_aceita_linha_unica_e_so_cr() {
        assert_eq!(
            encontrar_token_data(b"HEADER;\nENDSEC; DATA;\n#1=X;"),
            Some(16)
        );
        assert_eq!(encontrar_token_data(b"ENDSEC;\rDATA;\r#1=X;"), Some(8));
        assert_eq!(encontrar_token_data(b"ENDSEC;\r\nDATA;\r\n"), Some(9));
        assert_eq!(encontrar_token_data(b"FILE_NAME('XDATA;');"), None);
        assert_eq!(encontrar_token_data(b"sem dados"), None);
    }

    #[test]
    fn divide_argumentos_respeita_aspas_e_parenteses() {
        let partes = dividir_argumentos("'a, b',(1,2),$, 'c''d'");
        assert_eq!(partes, vec!["'a, b'", "(1,2)", "$", "'c''d'"]);
    }

    #[test]
    fn esquema_por_nome() {
        assert_eq!(Esquema::de_nome("IFC2X3"), Esquema::Ifc2x3);
        assert_eq!(Esquema::de_nome("IFC4"), Esquema::Ifc4);
        assert_eq!(Esquema::de_nome("IFC4X3_ADD2"), Esquema::Ifc4x3);
        assert_eq!(Esquema::de_nome("IFC5"), Esquema::Outro("IFC5".into()));
        assert_eq!(Esquema::de_nome(""), Esquema::Desconhecido);
    }
}
