//! Camada de XML do leitor de Collada: decodificação do texto, análise com a
//! `roxmltree`, conferência de profundidade e auxiliares para ler elementos, atributos,
//! números e referências locais (`#id`).
//!
//! Os elementos são casados pelo nome local (o namespace é ignorado). Nada aqui é
//! recursivo: a `roxmltree` guarda o documento numa lista plana, e os percursos usam
//! os iteradores dela.

use super::erro::ErroCollada;
use roxmltree::{Document, Node, ParsingOptions};
use std::borrow::Cow;
use std::collections::HashMap;

/// Profundidade máxima dos elementos XML (a raiz tem profundidade 1).
pub(super) const PROFUNDIDADE_MAX: usize = 256;

/// Máximo de nós (elementos, textos, comentários...) que o analisador aceita.
const NOS_XML_MAX: u32 = 4_000_000;

/// Devolve o texto do arquivo: sem BOM UTF-8 e sem espaços antes do primeiro `<`.
///
/// Se a declaração XML pede `ISO-8859-1`, `latin1` ou `windows-1252` (sem diferenciar
/// maiúsculas), cada byte vale o caractere Latin-1 de mesmo código (o windows-1252 é
/// tratado como Latin-1). UTF-16 (com ou sem BOM) e qualquer outro texto que não seja
/// UTF-8 válido dão erro.
pub(super) fn decodificar(bytes: &[u8]) -> Result<Cow<'_, str>, ErroCollada> {
    let utf16 = bytes.starts_with(&[0xFF, 0xFE])
        || bytes.starts_with(&[0xFE, 0xFF])
        || bytes.starts_with(&[b'<', 0])
        || bytes.starts_with(&[0, b'<']);
    if utf16 {
        return Err(ErroCollada::CodificacaoNaoSuportada(
            "o arquivo parece estar em UTF-16; salve-o novamente em UTF-8".to_string(),
        ));
    }
    let sem_bom = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if codificacao_latin1(sem_bom) {
        let texto: String = sem_bom.iter().map(|&b| char::from(b)).collect();
        return Ok(Cow::Owned(texto.trim_start().to_string()));
    }
    let texto = std::str::from_utf8(sem_bom).map_err(|e| {
        ErroCollada::CodificacaoNaoSuportada(format!(
            "há um byte que não é UTF-8 válido na posição {}",
            e.valid_up_to()
        ))
    })?;
    Ok(Cow::Borrowed(texto.trim_start()))
}

/// A declaração XML (`<?xml ... encoding="..."?>`) pede Latin-1 ou windows-1252.
fn codificacao_latin1(bytes: &[u8]) -> bool {
    const LIMITE: usize = 256;
    let inicio = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    let bytes = &bytes[inicio..];
    if !bytes.starts_with(b"<?xml") {
        return false;
    }
    let cabecalho = &bytes[..bytes.len().min(LIMITE)];
    let fim = cabecalho
        .windows(2)
        .position(|j| j == b"?>")
        .unwrap_or(cabecalho.len());
    let declaracao = String::from_utf8_lossy(&cabecalho[..fim]).to_ascii_lowercase();
    let Some(depois) = declaracao.split("encoding").nth(1) else {
        return false;
    };
    let depois = depois.trim_start().strip_prefix('=').map(str::trim_start);
    let Some(depois) = depois else {
        return false;
    };
    let Some(aspas) = depois.chars().next().filter(|c| *c == '"' || *c == '\'') else {
        return false;
    };
    let valor = depois[1..].split(aspas).next().unwrap_or_default();
    matches!(valor.trim(), "iso-8859-1" | "latin1" | "windows-1252")
}

/// Analisa o XML sem DTD (portanto, sem entidades próprias) e com limite de nós, e
/// confere a profundidade.
pub(super) fn analisar(texto: &str) -> Result<Document<'_>, ErroCollada> {
    let opcoes = ParsingOptions {
        allow_dtd: false,
        nodes_limit: NOS_XML_MAX,
        ..ParsingOptions::default()
    };
    let doc = Document::parse_with_options(texto, opcoes).map_err(|erro| match erro {
        roxmltree::Error::DtdDetected => ErroCollada::DtdNaoPermitido,
        roxmltree::Error::NodesLimitReached => ErroCollada::limite(
            "o número de elementos XML",
            u64::from(NOS_XML_MAX) + 1,
            u64::from(NOS_XML_MAX),
        ),
        outro => {
            let pos = outro.pos();
            ErroCollada::XmlInvalido(format!("linha {}, coluna {}: {outro}", pos.row, pos.col))
        }
    })?;
    conferir_profundidade(&doc)?;
    Ok(doc)
}

/// Erro se algum elemento está mais fundo que [`PROFUNDIDADE_MAX`]. Percurso plano, na
/// ordem do documento (o pai sempre vem antes do filho).
fn conferir_profundidade(doc: &Document<'_>) -> Result<(), ErroCollada> {
    let mut profundidades: Vec<u32> = Vec::new();
    for no in doc.descendants() {
        let profundidade = match no.parent() {
            Some(pai) => profundidades
                .get(pai.id().get_usize())
                .copied()
                .unwrap_or(0)
                .saturating_add(1),
            None => 0,
        };
        let indice = no.id().get_usize();
        if profundidades.len() <= indice {
            profundidades.resize(indice + 1, 0);
        }
        profundidades[indice] = profundidade;
        if profundidade as usize > PROFUNDIDADE_MAX {
            return Err(ErroCollada::limite(
                "a profundidade dos elementos XML",
                u64::from(profundidade),
                PROFUNDIDADE_MAX as u64,
            ));
        }
    }
    Ok(())
}

/// O nome local do elemento (sem prefixo de namespace).
pub(super) fn nome_local<'a>(no: Node<'a, '_>) -> &'a str {
    no.tag_name().name()
}

/// Os filhos elemento de `no` com o nome local `nome`, na ordem do documento.
pub(super) fn filhos<'a, 'i: 'a>(
    no: Node<'a, 'i>,
    nome: &'static str,
) -> impl Iterator<Item = Node<'a, 'i>> {
    no.children()
        .filter(move |f| f.is_element() && nome_local(*f) == nome)
}

/// O primeiro filho elemento de `no` com o nome local `nome`.
pub(super) fn filho<'a, 'i: 'a>(no: Node<'a, 'i>, nome: &'static str) -> Option<Node<'a, 'i>> {
    filhos(no, nome).next()
}

/// Segue uma cadeia de filhos (`filho(filho(no, a), b)...`).
pub(super) fn caminho<'a, 'i: 'a>(
    no: Node<'a, 'i>,
    nomes: &[&'static str],
) -> Option<Node<'a, 'i>> {
    nomes.iter().try_fold(no, |atual, nome| filho(atual, nome))
}

/// O texto do elemento (junta os nós de texto filhos; comentários são ignorados).
pub(super) fn texto<'a>(no: Node<'a, '_>) -> Cow<'a, str> {
    let mut partes = no
        .children()
        .filter(|f| f.is_text())
        .filter_map(|f| f.text());
    match (partes.next(), partes.next()) {
        (None, _) => Cow::Borrowed(""),
        (Some(unica), None) => Cow::Borrowed(unica),
        (Some(primeira), Some(segunda)) => {
            let mut junto = String::from(primeira);
            junto.push_str(segunda);
            for resto in partes {
                junto.push_str(resto);
            }
            Cow::Owned(junto)
        }
    }
}

/// O texto de um elemento que guarda uma referência a arquivo (`init_from`): o texto
/// do próprio elemento ou, no Collada 1.5, o do filho `ref`. Sem espaços nas pontas.
pub(super) fn texto_de_referencia(no: Node<'_, '_>) -> String {
    match filho(no, "ref") {
        Some(r) => texto(r).trim().to_string(),
        None => texto(no).trim().to_string(),
    }
}

/// Descrição curta de um elemento para as mensagens de erro: `<nome id="...">`.
pub(super) fn descrever(no: Node<'_, '_>) -> String {
    match no.attribute("id").or_else(|| no.attribute("name")) {
        Some(id) => format!("<{} id=\"{id}\">", nome_local(no)),
        None => format!("<{}>", nome_local(no)),
    }
}

/// Lê um número `f64` finito de um texto.
fn numero_finito(token: &str, onde: &str) -> Result<f64, ErroCollada> {
    let valor: f64 = token
        .parse()
        .map_err(|_| ErroCollada::dado(onde, format!("\"{}\" não é um número", abreviar(token))))?;
    if !valor.is_finite() {
        return Err(ErroCollada::dado(
            onde,
            format!("o número \"{}\" não é finito", abreviar(token)),
        ));
    }
    Ok(valor)
}

/// Encurta um trecho de texto do arquivo para caber numa mensagem.
fn abreviar(texto: &str) -> String {
    const MAX: usize = 40;
    if texto.chars().count() <= MAX {
        texto.to_string()
    } else {
        let mut curto: String = texto.chars().take(MAX).collect();
        curto.push_str("...");
        curto
    }
}

/// Lê todos os números (separados por espaço em branco) de um texto. A memória fica
/// proporcional ao texto. Número mal escrito ou não finito dá erro.
pub(super) fn numeros(texto: &str, onde: &str) -> Result<Vec<f64>, ErroCollada> {
    texto
        .split_ascii_whitespace()
        .map(|t| numero_finito(t, onde))
        .collect()
}

/// Como [`numeros`], mas exige exatamente `quantos` números.
pub(super) fn numeros_exatos(
    texto: &str,
    quantos: usize,
    onde: &str,
) -> Result<Vec<f64>, ErroCollada> {
    let mut valores = Vec::with_capacity(quantos);
    for token in texto.split_ascii_whitespace() {
        if valores.len() == quantos {
            return Err(ErroCollada::dado(
                onde,
                format!("esperava exatamente {quantos} números, mas há mais"),
            ));
        }
        valores.push(numero_finito(token, onde)?);
    }
    if valores.len() != quantos {
        return Err(ErroCollada::dado(
            onde,
            format!(
                "esperava exatamente {quantos} números, mas há {}",
                valores.len()
            ),
        ));
    }
    Ok(valores)
}

/// Lê todos os inteiros sem sinal (separados por espaço em branco) de um texto.
pub(super) fn indices(texto: &str, onde: &str) -> Result<Vec<u32>, ErroCollada> {
    texto
        .split_ascii_whitespace()
        .map(|t| {
            t.parse::<u32>().map_err(|_| {
                ErroCollada::dado(
                    onde,
                    format!(
                        "\"{}\" não é um índice válido (inteiro sem sinal)",
                        abreviar(t)
                    ),
                )
            })
        })
        .collect()
}

/// Lê um atributo inteiro sem sinal opcional; ausente dá `padrao`.
pub(super) fn atributo_usize(
    no: Node<'_, '_>,
    nome: &str,
    padrao: usize,
    onde: &str,
) -> Result<usize, ErroCollada> {
    match no.attribute(nome) {
        None => Ok(padrao),
        Some(valor) => valor.trim().parse::<usize>().map_err(|_| {
            ErroCollada::dado(
                onde,
                format!(
                    "o atributo {nome}=\"{}\" não é um inteiro sem sinal",
                    abreviar(valor)
                ),
            )
        }),
    }
}

/// Extrai o id de uma referência local (`#id`). Referência externa dá erro.
pub(super) fn id_local<'a>(referencia: &'a str, onde: &str) -> Result<&'a str, ErroCollada> {
    match referencia.trim().strip_prefix('#') {
        Some(id) if !id.is_empty() => Ok(id),
        _ => Err(ErroCollada::ReferenciaExterna {
            onde: onde.to_string(),
            referencia: abreviar(referencia),
        }),
    }
}

/// Os elementos do documento que podem ser alvo de referência, por id (o primeiro
/// elemento com cada id vale).
pub(super) struct Indice<'a, 'i> {
    /// `geometry`.
    pub geometrias: HashMap<&'a str, Node<'a, 'i>>,
    /// `material` de `library_materials`.
    pub materiais: HashMap<&'a str, Node<'a, 'i>>,
    /// `effect`.
    pub efeitos: HashMap<&'a str, Node<'a, 'i>>,
    /// `image`.
    pub imagens: HashMap<&'a str, Node<'a, 'i>>,
    /// `node` (da cena e de `library_nodes`).
    pub nos: HashMap<&'a str, Node<'a, 'i>>,
    /// `visual_scene`, por id.
    pub cenas: HashMap<&'a str, Node<'a, 'i>>,
    /// `visual_scene`, na ordem do documento.
    pub cenas_em_ordem: Vec<Node<'a, 'i>>,
}

impl<'a, 'i: 'a> Indice<'a, 'i> {
    /// Percorre o documento uma vez e guarda os elementos com id.
    pub(super) fn construir(doc: &'a Document<'i>) -> Self {
        let mut indice = Self {
            geometrias: HashMap::new(),
            materiais: HashMap::new(),
            efeitos: HashMap::new(),
            imagens: HashMap::new(),
            nos: HashMap::new(),
            cenas: HashMap::new(),
            cenas_em_ordem: Vec::new(),
        };
        for no in doc.descendants().filter(|n| n.is_element()) {
            let nome = nome_local(no);
            if nome == "visual_scene" {
                indice.cenas_em_ordem.push(no);
            }
            let Some(id) = no.attribute("id") else {
                continue;
            };
            let mapa = match nome {
                "geometry" => &mut indice.geometrias,
                "material" => &mut indice.materiais,
                "effect" => &mut indice.efeitos,
                "image" => &mut indice.imagens,
                "node" => &mut indice.nos,
                "visual_scene" => &mut indice.cenas,
                _ => continue,
            };
            mapa.entry(id).or_insert(no);
        }
        indice
    }
}

/// Procura `referencia` (`#id`) em `mapa`. Referência externa ou inexistente dá erro.
pub(super) fn resolver<'a, 'i: 'a>(
    mapa: &HashMap<&'a str, Node<'a, 'i>>,
    referencia: &str,
    onde: &str,
) -> Result<Node<'a, 'i>, ErroCollada> {
    let id = id_local(referencia, onde)?;
    mapa.get(id)
        .copied()
        .ok_or_else(|| ErroCollada::ReferenciaNaoEncontrada {
            onde: onde.to_string(),
            referencia: abreviar(referencia),
        })
}
