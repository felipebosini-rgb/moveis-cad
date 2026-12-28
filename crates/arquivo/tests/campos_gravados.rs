//! Trava do formato: a lista dos campos que vão para o `.axarq` muda só junto com
//! `modelo::VERSAO_FORMATO`.
//!
//! Um campo novo gravado sem subir a versão faz o programa antigo apagá-lo ao salvar. O teste
//! lê o texto dos `.rs` de `modelo` (e de `arquivo`: só `pacote.rs`, `recuperacao.rs` e
//! `data.rs`), monta a lista dos campos que vão para o arquivo e compara com `lista.txt`. Não há
//! dependência nova: a leitura é de texto, com o formato do rustfmt (um item fecha na linha de
//! mesmo recuo que a abriu).
//!
//! Quando a lista muda de propósito, a mensagem do teste diz os dois caminhos: subir a versão
//! ou registrar a exceção em `excecoes.txt`. Em ambos, regrave com `ATUALIZAR_DADOS=1`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use modelo::VERSAO_FORMATO;

/// Atributos do serde que mudam o que vai para o arquivo. `default`, `skip_serializing_if`,
/// `bound`, `deny_unknown_fields` e `alias` ficam de fora: não mudam o que um programa antigo
/// perde.
const ATRIBUTOS_SERDE: &[&str] = &[
    "rename",
    "rename_all",
    "rename_all_fields",
    "tag",
    "content",
    "untagged",
    "transparent",
    "flatten",
    "with",
    "serialize_with",
    "deserialize_with",
    "skip",
    "skip_serializing",
    "skip_deserializing",
    "from",
    "into",
    "try_from",
    "remote",
];

const COMANDO: &str = "ATUALIZAR_DADOS=1 cargo test -p arquivo --locked --test campos_gravados";

/// Um `.rs` lido como texto.
struct Fonte {
    pacote: &'static str,
    /// Caminho do módulo no pacote (`desenho2d`, `diferenca::lista`); vazio em `lib.rs`.
    modulo: String,
    caminho: String,
    texto: String,
}

impl Fonte {
    fn ler(pacote: &'static str, raiz: &Path, arquivo: &Path) -> Fonte {
        let relativo = arquivo.strip_prefix(raiz).expect("arquivo dentro de src");
        let mut partes: Vec<String> = relativo
            .with_extension("")
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        if partes.last().is_some_and(|p| p == "mod") {
            partes.pop();
        }
        if partes == ["lib"] {
            partes.clear();
        }
        Fonte {
            pacote,
            modulo: partes.join("::"),
            caminho: relativo.display().to_string(),
            texto: fs::read_to_string(arquivo).expect("ler fonte"),
        }
    }
}

/// Uma linha da lista antes do nome do pacote: `sufixo` depois do nome do tipo, `tipo` do
/// campo (`None` para o próprio tipo e para variante sem campos) e os atributos do serde.
struct Item {
    sufixo: String,
    tipo: Option<String>,
    atributos: Vec<String>,
}

struct Tipo {
    nome: String,
    itens: Vec<Item>,
    /// Tem `derive(Serialize)`.
    derive_serialize: bool,
}

struct Extracao {
    tipos: Vec<Tipo>,
    /// Nomes de `impl Serialize for X`.
    impls: Vec<String>,
    /// Quantos `derive(.. Serialize ..)` o arquivo tem fora dos blocos de teste e de macros.
    derives: usize,
}

struct Campo {
    nome: String,
    tipo: String,
    atributos: Vec<String>,
}

struct Variante {
    nome: String,
    atributos: Vec<String>,
    campos: Vec<Campo>,
    /// `false` para variante sem campos (`Vazia`).
    com_campos: bool,
}

struct Analise {
    linhas: Vec<String>,
    /// Arquivos com `derive(Serialize)` que não renderam nenhum tipo: o leitor não os entendeu.
    sem_tipo: Vec<String>,
}

/// Remove os blocos `#[cfg(test)] mod x { ... }`: o bloco fecha na linha de mesmo recuo que o
/// `mod` abriu, com só `}`.
fn sem_modulos_de_teste(texto: &str) -> String {
    let linhas: Vec<&str> = texto.lines().collect();
    let mut saida = String::new();
    let mut i = 0;
    while i < linhas.len() {
        let linha = linhas[i];
        if linha.trim() == "#[cfg(test)]" && i + 1 < linhas.len() {
            let proxima = linhas[i + 1];
            if proxima.trim_start().starts_with("mod ") && proxima.trim_end().ends_with('{') {
                let recuo = proxima.len() - proxima.trim_start().len();
                let fecho = format!("{}}}", " ".repeat(recuo));
                i += 2;
                while i < linhas.len() && linhas[i] != fecho {
                    i += 1;
                }
                i += 1;
                continue;
            }
        }
        saida.push_str(linha);
        saida.push('\n');
        i += 1;
    }
    saida
}

/// Fim (depois do fecho) de uma string que começa em `inicio` (`"`), inclusive `r#"..."#`.
fn fim_de_string(b: &[u8], inicio: usize) -> usize {
    let mut hashes = 0;
    let mut k = inicio;
    while k > 0 && b[k - 1] == b'#' {
        hashes += 1;
        k -= 1;
    }
    let crua = k > 0 && b[k - 1] == b'r';
    let mut i = inicio + 1;
    while i < b.len() {
        if !crua && b[i] == b'\\' {
            i += 2;
            continue;
        }
        if b[i] == b'"' {
            let depois = &b[i + 1..];
            if !crua {
                return i + 1;
            }
            if depois.len() >= hashes && depois[..hashes].iter().all(|&c| c == b'#') {
                return i + 1 + hashes;
            }
        }
        i += 1;
    }
    b.len()
}

/// Fim de um caractere `'x'` ou `'\n'` que começa em `inicio`. Um lifetime (`'a`) não tem
/// fecho: nesse caso o fim é logo depois do apóstrofo.
fn fim_de_caractere(b: &[u8], inicio: usize) -> usize {
    if b.get(inicio + 1) == Some(&b'\\') {
        let mut i = inicio + 3;
        while i < b.len() && b[i] != b'\'' && b[i] != b'\n' {
            i += 1;
        }
        return (i + 1).min(b.len());
    }
    if b.get(inicio + 2) == Some(&b'\'') && b.get(inicio + 1) != Some(&b'\n') {
        return inicio + 3;
    }
    inicio + 1
}

/// Remove comentários `//` (inclusive `///` e `//!`) e `/* */`, respeitando strings e
/// caracteres. Mantém as quebras de linha.
fn sem_comentarios(texto: &str) -> String {
    let b = texto.as_bytes();
    let mut saida: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'"' => {
                let fim = fim_de_string(b, i);
                saida.extend_from_slice(&b[i..fim]);
                i = fim;
            }
            b'\'' => {
                let fim = fim_de_caractere(b, i);
                saida.extend_from_slice(&b[i..fim]);
                i = fim;
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i < b.len() && !(b[i] == b'*' && b.get(i + 1) == Some(&b'/')) {
                    if b[i] == b'\n' {
                        saida.push(b'\n');
                    }
                    i += 1;
                }
                i += 2;
            }
            c => {
                saida.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(saida).expect("texto válido")
}

/// Fim (depois do fecho) do grupo que abre em `inicio` com `(`, `[` ou `{`.
fn fim_do_grupo(b: &[u8], inicio: usize) -> usize {
    let mut profundidade = 0usize;
    let mut i = inicio;
    while i < b.len() {
        match b[i] {
            b'"' => {
                i = fim_de_string(b, i);
                continue;
            }
            b'\'' => {
                i = fim_de_caractere(b, i);
                continue;
            }
            b'(' | b'[' | b'{' => profundidade += 1,
            b')' | b']' | b'}' => {
                profundidade -= 1;
                if profundidade == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    b.len()
}

/// Fim (depois do `>`) dos genéricos que abrem em `inicio` com `<`. Ignora a seta `->`.
fn fim_dos_genericos(b: &[u8], inicio: usize) -> usize {
    let mut profundidade = 0usize;
    let mut i = inicio;
    while i < b.len() {
        match b[i] {
            b'-' if b.get(i + 1) == Some(&b'>') => i += 1,
            b'<' => profundidade += 1,
            b'>' => {
                profundidade -= 1;
                if profundidade == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    b.len()
}

fn pular_espacos(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

/// Separa um trecho pelas vírgulas de nível zero (dentro de `()`, `[]`, `{}` e `<>`, e de
/// strings, não separa).
fn partes(texto: &str) -> Vec<&str> {
    let b = texto.as_bytes();
    let mut saida = Vec::new();
    let mut inicio = 0;
    let mut profundidade = 0i32;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'"' => {
                i = fim_de_string(b, i);
                continue;
            }
            b'\'' => {
                i = fim_de_caractere(b, i);
                continue;
            }
            b'(' | b'[' | b'{' | b'<' => profundidade += 1,
            b')' | b']' | b'}' => profundidade -= 1,
            b'-' if b.get(i + 1) == Some(&b'>') => i += 1,
            b'>' => profundidade -= 1,
            b',' if profundidade == 0 => {
                saida.push(&texto[inicio..i]);
                inicio = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    saida.push(&texto[inicio..]);
    saida
        .into_iter()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect()
}

/// Tira `pub`, `pub(crate)` e afins do começo de um trecho.
fn sem_visibilidade(texto: &str) -> &str {
    let Some(resto) = texto.strip_prefix("pub") else {
        return texto;
    };
    if resto.starts_with('(') {
        let fim = resto.find(')').map_or(resto.len(), |p| p + 1);
        return resto[fim..].trim_start();
    }
    if resto.starts_with(char::is_whitespace) {
        return resto.trim_start();
    }
    texto
}

/// Separa os atributos `#[...]` do começo de um trecho; devolve o conteúdo de cada um e o resto.
fn separar_atributos(texto: &str) -> (Vec<&str>, &str) {
    let mut atributos = Vec::new();
    let mut resto = texto.trim_start();
    while resto.starts_with("#[") {
        let fim = fim_do_grupo(resto.as_bytes(), 1);
        atributos.push(&resto[2..fim - 1]);
        resto = resto[fim..].trim_start();
    }
    (atributos, resto)
}

fn normalizar_espacos(texto: &str) -> String {
    texto.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Forma única de um tipo: uma linha, um espaço depois de cada vírgula, sem espaço dentro de
/// `<>`, `()` e `[]`, e sem vírgula final.
fn normalizar_tipo(texto: &str) -> String {
    let mut tipo = normalizar_espacos(texto)
        .replace(" ,", ",")
        .replace(", ", ",")
        .replace(',', ", ");
    for fecho in [">", ")", "]"] {
        tipo = tipo.replace(&format!(", {fecho}"), fecho);
        tipo = tipo.replace(&format!(" {fecho}"), fecho);
    }
    for abertura in ["<", "(", "["] {
        tipo = tipo.replace(&format!("{abertura} "), abertura);
    }
    tipo.trim().trim_end_matches(',').trim_end().to_owned()
}

/// Os atributos de serde que entram na lista, já na forma `#[chave = valor]`, em ordem.
fn atributos_serde(atributos: &[&str]) -> Vec<String> {
    let mut saida = Vec::new();
    for atributo in atributos {
        let Some(interior) = atributo
            .trim()
            .strip_prefix("serde")
            .map(str::trim_start)
            .and_then(|r| r.strip_prefix('('))
            .and_then(|r| r.strip_suffix(')'))
        else {
            continue;
        };
        for item in partes(interior) {
            let tamanho = item
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(item.len());
            let chave = &item[..tamanho];
            if !ATRIBUTOS_SERDE.contains(&chave) {
                continue;
            }
            let resto = item[tamanho..].trim();
            let renderizado = if let Some(valor) = resto.strip_prefix('=') {
                format!("#[{chave} = {}]", normalizar_espacos(valor))
            } else if resto.starts_with('(') {
                format!("#[{chave}{}]", normalizar_espacos(resto))
            } else {
                format!("#[{chave}]")
            };
            saida.push(renderizado);
        }
    }
    saida.sort();
    saida.dedup();
    saida
}

fn derive_com_serialize(atributo: &str) -> bool {
    let Some(interior) = atributo
        .trim()
        .strip_prefix("derive(")
        .and_then(|r| r.strip_suffix(')'))
    else {
        return false;
    };
    partes(interior)
        .iter()
        .any(|p| p.rsplit("::").next() == Some("Serialize"))
}

/// Campos de um corpo `{ a: T, ... }` (nomeados) ou `(T, ...)` (de tupla; o nome é o índice).
fn campos(corpo: &str, nomeados: bool) -> Vec<Campo> {
    partes(corpo)
        .into_iter()
        .enumerate()
        .map(|(indice, parte)| {
            let (atributos, resto) = separar_atributos(parte);
            let resto = sem_visibilidade(resto);
            let (nome, tipo) = if nomeados {
                let (nome, tipo) = resto
                    .split_once(':')
                    .unwrap_or_else(|| panic!("campo sem tipo: {parte}"));
                (nome.trim().to_owned(), tipo)
            } else {
                (indice.to_string(), resto)
            };
            Campo {
                nome,
                tipo: normalizar_tipo(tipo),
                atributos: atributos_serde(&atributos),
            }
        })
        .collect()
}

fn variantes(corpo: &str) -> Vec<Variante> {
    partes(corpo)
        .into_iter()
        .map(|parte| {
            let (atributos, resto) = separar_atributos(parte);
            let tamanho = resto
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(resto.len());
            let nome = resto[..tamanho].to_owned();
            let depois = resto[tamanho..].trim_start();
            let (campos, com_campos) = if depois.starts_with('(') {
                let fim = fim_do_grupo(depois.as_bytes(), 0);
                (campos(&depois[1..fim - 1], false), true)
            } else if depois.starts_with('{') {
                let fim = fim_do_grupo(depois.as_bytes(), 0);
                (campos(&depois[1..fim - 1], true), true)
            } else {
                (Vec::new(), false)
            };
            Variante {
                nome,
                atributos: atributos_serde(&atributos),
                campos,
                com_campos,
            }
        })
        .collect()
}

fn itens_de_campos(prefixo: &str, campos: Vec<Campo>) -> Vec<Item> {
    campos
        .into_iter()
        .map(|c| Item {
            sufixo: format!("{prefixo}.{}", c.nome),
            tipo: Some(c.tipo),
            atributos: c.atributos,
        })
        .collect()
}

fn itens_de_variantes(corpo: &str) -> Vec<Item> {
    let mut itens = Vec::new();
    for v in variantes(corpo) {
        if !v.com_campos || !v.atributos.is_empty() {
            itens.push(Item {
                sufixo: format!("::{}", v.nome),
                tipo: None,
                atributos: v.atributos,
            });
        }
        itens.extend(itens_de_campos(&format!("::{}", v.nome), v.campos));
    }
    itens
}

/// Lê o `struct` ou `enum` que começa em `inicio`. Devolve o tipo e o fim do item.
fn ler_item(texto: &str, inicio: usize, atributos: &[&str]) -> (Tipo, usize) {
    let b = texto.as_bytes();
    let e_enum = texto[inicio..].starts_with("enum");
    let mut i = pular_espacos(b, inicio + if e_enum { 4 } else { 6 });
    let inicio_nome = i;
    while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
        i += 1;
    }
    let nome = texto[inicio_nome..i].to_owned();
    i = pular_espacos(b, i);
    if b.get(i) == Some(&b'<') {
        i = pular_espacos(b, fim_dos_genericos(b, i));
    }
    if texto[i..].starts_with("where") {
        i += texto[i..].find(['{', ';']).unwrap_or(texto.len() - i);
    }
    let (mut itens, fim) = match b.get(i).copied() {
        Some(b'(') if !e_enum => {
            let f = fim_do_grupo(b, i);
            let lista = campos(&texto[i + 1..f - 1], false);
            let fim = f + texto[f..].find(';').map_or(0, |p| p + 1);
            (itens_de_campos("", lista), fim)
        }
        Some(b'{') => {
            let f = fim_do_grupo(b, i);
            let corpo = &texto[i + 1..f - 1];
            let itens = if e_enum {
                itens_de_variantes(corpo)
            } else {
                itens_de_campos("", campos(corpo, true))
            };
            (itens, f)
        }
        _ => (Vec::new(), i + texto[i..].find(';').map_or(0, |p| p + 1)),
    };
    let atributos_do_tipo = atributos_serde(atributos);
    if !atributos_do_tipo.is_empty() || itens.is_empty() {
        itens.insert(
            0,
            Item {
                sufixo: String::new(),
                tipo: None,
                atributos: atributos_do_tipo,
            },
        );
    }
    let derive_serialize = atributos.iter().any(|a| derive_com_serialize(a));
    (
        Tipo {
            nome,
            itens,
            derive_serialize,
        },
        fim,
    )
}

/// Lê um arquivo: os tipos, os `impl Serialize` e quantos `derive(Serialize)` ele tem.
fn extrair(fonte: &Fonte) -> Extracao {
    let texto = sem_comentarios(&sem_modulos_de_teste(&fonte.texto));
    let b = texto.as_bytes();
    let mut ex = Extracao {
        tipos: Vec::new(),
        impls: Vec::new(),
        derives: 0,
    };
    let mut pendentes: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        i = pular_espacos(b, i);
        if i >= b.len() {
            break;
        }
        let resto = &texto[i..];
        if resto.starts_with("#![") {
            i = fim_do_grupo(b, i + 2);
            pendentes.clear();
        } else if resto.starts_with("#[") {
            let fim = fim_do_grupo(b, i + 1);
            let atributo = &texto[i + 2..fim - 1];
            if derive_com_serialize(atributo) {
                ex.derives += 1;
            }
            pendentes.push(atributo);
            i = fim;
        } else if resto.starts_with("macro_rules!") {
            // Corpo de macro não é lido: os tipos que ela gera ficam fora da trava (ver relatório).
            let abre = i + texto[i..].find('{').unwrap_or(texto.len() - i);
            i = fim_do_grupo(b, abre);
            pendentes.clear();
        } else if resto.starts_with("impl")
            && resto[4..].starts_with(|c: char| c.is_whitespace() || c == '<')
        {
            let linha = &resto[..resto.find('\n').unwrap_or(resto.len())];
            if let Some(p) = linha.find("Serialize for ") {
                let nome: String = linha[p + "Serialize for ".len()..]
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                ex.impls.push(nome);
            }
            pendentes.clear();
            i += linha.len();
        } else {
            let visivel = sem_visibilidade(resto);
            if visivel.starts_with("struct ") || visivel.starts_with("enum ") {
                let inicio = texto.len() - visivel.len();
                let (tipo, fim) = ler_item(&texto, inicio, &pendentes);
                ex.tipos.push(tipo);
                pendentes.clear();
                i = fim;
            } else {
                pendentes.clear();
                i += resto.find('\n').unwrap_or(resto.len());
            }
        }
    }
    ex
}

/// Monta as linhas da lista a partir de todos os arquivos lidos.
fn analisar(fontes: &[Fonte]) -> Analise {
    let extracoes: Vec<Extracao> = fontes.iter().map(extrair).collect();
    let mut impls: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (fonte, ex) in fontes.iter().zip(&extracoes) {
        impls
            .entry(fonte.pacote)
            .or_default()
            .extend(ex.impls.iter().map(String::as_str));
    }
    let mut incluidos: Vec<(&Fonte, &Tipo)> = Vec::new();
    let mut sem_tipo = Vec::new();
    for (fonte, ex) in fontes.iter().zip(&extracoes) {
        let mut com_derive = 0;
        for tipo in &ex.tipos {
            let em_impl = impls
                .get(fonte.pacote)
                .is_some_and(|nomes| nomes.contains(tipo.nome.as_str()));
            if tipo.derive_serialize || em_impl {
                incluidos.push((fonte, tipo));
            }
            if tipo.derive_serialize {
                com_derive += 1;
            }
        }
        if ex.derives > 0 && com_derive == 0 {
            sem_tipo.push(fonte.caminho.clone());
        }
    }
    // Nome repetido no mesmo pacote: a linha leva o módulo, para os dois.
    let mut contagem: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for (fonte, tipo) in &incluidos {
        *contagem
            .entry((fonte.pacote, tipo.nome.as_str()))
            .or_insert(0) += 1;
    }
    let mut linhas = Vec::new();
    for (fonte, tipo) in incluidos {
        let repetido = contagem[&(fonte.pacote, tipo.nome.as_str())] > 1;
        let base = if repetido && !fonte.modulo.is_empty() {
            format!("{}::{}", fonte.modulo, tipo.nome)
        } else {
            tipo.nome.clone()
        };
        for item in &tipo.itens {
            let mut linha = format!("{} {base}{}", fonte.pacote, item.sufixo);
            if let Some(tipo_do_campo) = &item.tipo {
                linha.push_str(": ");
                linha.push_str(tipo_do_campo);
            }
            for atributo in &item.atributos {
                linha.push(' ');
                linha.push_str(atributo);
            }
            linhas.push(linha);
        }
    }
    linhas.sort();
    linhas.dedup();
    Analise { linhas, sem_tipo }
}

fn recolher_rs(pasta: &Path, saida: &mut Vec<PathBuf>) {
    for entrada in fs::read_dir(pasta).expect("ler pasta de fontes") {
        let caminho = entrada.expect("entrada da pasta").path();
        if caminho.is_dir() {
            recolher_rs(&caminho, saida);
        } else if caminho.extension().and_then(|e| e.to_str()) == Some("rs") {
            saida.push(caminho);
        }
    }
}

/// Os `.rs` de `modelo` (recursivo) e os três de `arquivo` que entram na lista.
fn fontes_reais() -> Vec<Fonte> {
    let manifesto = Path::new(env!("CARGO_MANIFEST_DIR"));
    let raiz_modelo = manifesto.join("../modelo/src");
    let mut caminhos = Vec::new();
    recolher_rs(&raiz_modelo, &mut caminhos);
    caminhos.sort();
    let mut fontes: Vec<Fonte> = caminhos
        .iter()
        .map(|c| Fonte::ler("modelo", &raiz_modelo, c))
        .collect();
    let src = manifesto.join("src");
    for nome in ["pacote.rs", "recuperacao.rs", "data.rs"] {
        fontes.push(Fonte::ler("arquivo", &src, &src.join(nome)));
    }
    fontes
}

/// `lista.txt`: a versão do formato e as linhas.
#[derive(Debug, PartialEq)]
struct Lista {
    versao: u32,
    linhas: Vec<String>,
}

fn ler_lista(texto: &str) -> Result<Lista, String> {
    let mut linhas_do_texto = texto.lines();
    let cabecalho = linhas_do_texto.next().ok_or("lista.txt vazio")?;
    let versao: u32 = cabecalho
        .strip_prefix("versao_formato: ")
        .and_then(|v| v.trim().parse().ok())
        .ok_or_else(|| format!("cabeçalho inválido em lista.txt: {cabecalho}"))?;
    let linhas = linhas_do_texto
        .filter(|l| !l.trim().is_empty())
        .map(str::to_owned)
        .collect();
    Ok(Lista { versao, linhas })
}

fn escrever_lista(lista: &Lista) -> String {
    let mut texto = format!("versao_formato: {}\n\n", lista.versao);
    for linha in &lista.linhas {
        texto.push_str(linha);
        texto.push('\n');
    }
    texto
}

#[derive(Debug, PartialEq)]
enum Sinal {
    Mais,
    Menos,
}

/// Uma linha de `excecoes.txt`: `+ linha | motivo` ou `- linha | motivo`.
#[derive(Debug, PartialEq)]
struct Excecao {
    sinal: Sinal,
    linha: String,
    motivo: String,
}

fn ler_excecoes(texto: &str) -> Result<Vec<Excecao>, String> {
    let mut saida = Vec::new();
    for linha in texto.lines() {
        let linha = linha.trim();
        if linha.is_empty() || linha.starts_with('#') {
            continue;
        }
        let (sinal, resto) = if let Some(r) = linha.strip_prefix("+ ") {
            (Sinal::Mais, r)
        } else if let Some(r) = linha.strip_prefix("- ") {
            (Sinal::Menos, r)
        } else {
            return Err(format!("linha sem + ou -: {linha}"));
        };
        let Some((campo, motivo)) = resto.split_once(" | ") else {
            return Err(format!("falta o motivo: {linha}"));
        };
        let motivo = motivo.trim();
        if motivo.chars().count() < 15 {
            return Err(format!("motivo com menos de 15 caracteres: {linha}"));
        }
        saida.push(Excecao {
            sinal,
            linha: campo.trim().to_owned(),
            motivo: motivo.to_owned(),
        });
    }
    Ok(saida)
}

#[derive(Debug, PartialEq)]
enum Decisao {
    Passa,
    Grava,
    Falha(String),
}

/// Linhas que entraram (`+`) e saíram (`-`) em relação à lista gravada.
fn diferenca(gravada: &[String], atual: &[String]) -> (Vec<String>, Vec<String>) {
    let antes: BTreeSet<&str> = gravada.iter().map(String::as_str).collect();
    let depois: BTreeSet<&str> = atual.iter().map(String::as_str).collect();
    let mais = depois.difference(&antes).map(|s| s.to_string()).collect();
    let menos = antes.difference(&depois).map(|s| s.to_string()).collect();
    (mais, menos)
}

fn mensagem(gravada: &Lista, atual: &Lista, mais: &[String], menos: &[String]) -> String {
    let mut texto = if gravada.versao == atual.versao {
        format!(
            "A lista de campos gravados no .axarq mudou e modelo::VERSAO_FORMATO continua {}:\n",
            atual.versao
        )
    } else {
        format!(
            "modelo::VERSAO_FORMATO mudou de {} para {}, e lista.txt ainda é da versão antiga:\n",
            gravada.versao, atual.versao
        )
    };
    for linha in mais {
        texto.push_str(&format!("+ {linha}\n"));
    }
    for linha in menos {
        texto.push_str(&format!("- {linha}\n"));
    }
    if gravada.versao != atual.versao {
        texto.push_str(&format!("Confira o diff acima e regrave com: {COMANDO}\n"));
    } else {
        texto.push_str(
            "(1) Se a mudança afeta medida, chapa, ferragem, usinagem ou desenho, suba \
             modelo::VERSAO_FORMATO (ver \"Formato do arquivo\" no CLAUDE.md), faça a conversão \
             e o exemplo novo, e regrave com:\n",
        );
        texto.push_str(&format!("    {COMANDO}\n"));
        texto.push_str(
            "(2) Se a perda do campo não estraga o projeto, registre cada linha acima em \
             crates/arquivo/tests/campos_gravados/excecoes.txt (\"+ linha | motivo\" ou \
             \"- linha | motivo\") e regrave com:\n",
        );
        texto.push_str(&format!("    {COMANDO}\n"));
    }
    texto
}

/// A decisão do teste, sem tocar em arquivo: passa, falha, ou grava (só com `atualizar`).
fn decidir(
    gravada: Option<&Lista>,
    atual: &Lista,
    excecoes: &Result<Vec<Excecao>, String>,
    atualizar: bool,
) -> Decisao {
    let excecoes = match excecoes {
        Ok(e) => e,
        Err(erro) => return Decisao::Falha(format!("excecoes.txt: {erro}")),
    };
    let Some(gravada) = gravada else {
        return if atualizar {
            Decisao::Grava
        } else {
            Decisao::Falha(format!("falta lista.txt. Gere com: {COMANDO}"))
        };
    };
    if gravada == atual {
        return Decisao::Passa;
    }
    let (mais, menos) = diferenca(&gravada.linhas, &atual.linhas);
    if gravada.versao != atual.versao {
        return if atualizar {
            Decisao::Grava
        } else {
            Decisao::Falha(mensagem(gravada, atual, &mais, &menos))
        };
    }
    let coberta = |sinal: Sinal, linha: &String| {
        excecoes
            .iter()
            .any(|e| e.sinal == sinal && e.linha == *linha)
    };
    let todas = mais.iter().all(|l| coberta(Sinal::Mais, l))
        && menos.iter().all(|l| coberta(Sinal::Menos, l));
    if atualizar && todas {
        Decisao::Grava
    } else {
        Decisao::Falha(mensagem(gravada, atual, &mais, &menos))
    }
}

fn dir_de_dados() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/campos_gravados")
}

#[test]
fn campo_gravado_novo_sobe_a_versao() {
    let dir = dir_de_dados();
    let atual = Lista {
        versao: VERSAO_FORMATO,
        linhas: analisar(&fontes_reais()).linhas,
    };
    let caminho = dir.join("lista.txt");
    let gravada = fs::read_to_string(&caminho)
        .ok()
        .map(|t| ler_lista(&t).expect("lista.txt"));
    let excecoes =
        ler_excecoes(&fs::read_to_string(dir.join("excecoes.txt")).expect("excecoes.txt"));
    let atualizar = std::env::var_os("ATUALIZAR_DADOS").is_some();
    match decidir(gravada.as_ref(), &atual, &excecoes, atualizar) {
        Decisao::Passa => {}
        Decisao::Grava => fs::write(&caminho, escrever_lista(&atual)).expect("gravar lista.txt"),
        Decisao::Falha(msg) => panic!("{msg}"),
    }
}

#[test]
fn lista_tem_os_campos_de_referencia() {
    let linhas = analisar(&fontes_reais()).linhas;
    assert!(linhas.len() > 500, "lista com {} linhas", linhas.len());
    for esperada in [
        "modelo Meta.nome: String",
        "modelo Material.aparencia: Option<AparenciaMaterial>",
        "modelo Ponto.cano: Vec<CaminhoDoCano>",
    ] {
        assert!(
            linhas.iter().any(|l| l == esperada),
            "falta a linha: {esperada}"
        );
    }
}

#[test]
fn todo_arquivo_com_derive_serialize_rende_tipo() {
    assert_eq!(analisar(&fontes_reais()).sem_tipo, Vec::<String>::new());
}

fn linhas_de(texto: &str) -> Vec<String> {
    analisar(&[Fonte {
        pacote: "modelo",
        modulo: String::new(),
        caminho: "teste.rs".into(),
        texto: texto.into(),
    }])
    .linhas
}

fn lista(versao: u32, linhas: &[&str]) -> Lista {
    Lista {
        versao,
        linhas: linhas.iter().map(|l| l.to_string()).collect(),
    }
}

#[test]
fn campo_novo_aparece() {
    let antes = linhas_de("#[derive(Serialize)]\npub struct Meta {\n    pub nome: String,\n}\n");
    let depois = linhas_de(
        "#[derive(Serialize)]\npub struct Meta {\n    pub nome: String,\n    pub extra: u8,\n}\n",
    );
    assert_eq!(antes, vec!["modelo Meta.nome: String"]);
    assert_eq!(
        depois,
        vec!["modelo Meta.extra: u8", "modelo Meta.nome: String"]
    );
}

#[test]
fn doc_comentario_e_ordem_nao_mudam_a_lista() {
    let original =
        linhas_de("#[derive(Serialize)]\npub struct S {\n    pub a: u8,\n    pub b: u8,\n}\n");
    let reescrito = linhas_de(
        "/// Doc com chave } no meio\n#[derive(Serialize)]\npub struct S {\n    /// campo b }\n    pub b: u8, // comentário\n    pub a: u8,\n}\n",
    );
    assert_eq!(original, reescrito);
    assert_eq!(original, vec!["modelo S.a: u8", "modelo S.b: u8"]);
}

#[test]
fn comentario_com_chave_nao_encerra_o_item() {
    let linhas = linhas_de(
        r#"#[derive(Serialize)]
pub struct S {
    pub a: u8, /* } */
    // }
    pub b: u8,
}
struct Depois;
"#,
    );
    assert_eq!(linhas, vec!["modelo S.a: u8", "modelo S.b: u8"]);
}

#[test]
fn tipo_em_varias_linhas_vira_uma_com_genericos() {
    let linhas = linhas_de(
        r#"#[derive(Serialize)]
pub struct X {
    pub mapa: BTreeMap<
        String,
        Vec<(f64, f64)>,
    >,
}
"#,
    );
    assert_eq!(
        linhas,
        vec!["modelo X.mapa: BTreeMap<String, Vec<(f64, f64)>>"]
    );
}

#[test]
fn enum_com_variante_vazia_de_tupla_e_com_campos() {
    let linhas = linhas_de(
        "#[derive(Serialize)]\npub enum E {\n    Vazia,\n    Tupla(u8, String),\n    Campos { a: u8 },\n}\n",
    );
    assert_eq!(
        linhas,
        vec![
            "modelo E::Campos.a: u8",
            "modelo E::Tupla.0: u8",
            "modelo E::Tupla.1: String",
            "modelo E::Vazia",
        ]
    );
}

#[test]
fn rename_aparece_e_default_nao() {
    let linhas = linhas_de(
        r#"#[derive(Serialize)]
pub struct S {
    #[serde(default, rename = "nm")]
    pub nome: String,
    #[serde(default)]
    pub outro: u8,
}
"#,
    );
    assert_eq!(
        linhas,
        vec![
            "modelo S.nome: String #[rename = \"nm\"]",
            "modelo S.outro: u8",
        ]
    );
}

#[test]
fn atributo_do_tipo_entra_na_linha_do_tipo() {
    let linhas = linhas_de(
        r#"#[derive(Serialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum T {
    Um,
}
"#,
    );
    assert_eq!(
        linhas,
        vec![
            "modelo T #[rename_all = \"snake_case\"] #[tag = \"tipo\"]",
            "modelo T::Um",
        ]
    );
}

#[test]
fn tipo_sem_serialize_fica_fora() {
    assert!(linhas_de("#[derive(Debug, Clone)]\npub struct Sem {\n    pub x: u8,\n}\n").is_empty());
}

#[test]
fn bloco_cfg_test_fica_fora() {
    let linhas = linhas_de(
        r#"#[cfg(test)]
mod testes {
    use super::*;

    #[derive(Serialize)]
    struct T {
        x: u8,
    }
}
"#,
    );
    assert!(linhas.is_empty());
}

#[test]
fn impl_serialize_manual_entra() {
    let linhas = linhas_de(
        r#"pub struct M(pub u8);

impl Serialize for M {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u8(self.0)
    }
}
"#,
    );
    assert_eq!(linhas, vec!["modelo M.0: u8"]);
}

#[test]
fn impl_generico_com_seta_no_tipo() {
    let linhas = linhas_de(
        "pub struct Id<T> {\n    pub uuid: u8,\n    pub tipo: PhantomData<fn() -> T>,\n}\nimpl<T> Serialize for Id<T> {}\n",
    );
    assert_eq!(
        linhas,
        vec![
            "modelo Id.tipo: PhantomData<fn() -> T>",
            "modelo Id.uuid: u8",
        ]
    );
}

#[test]
fn decisao_igual_passa() {
    let l = lista(29, &["modelo X.a: u8"]);
    assert_eq!(
        decidir(Some(&l), &l, &Ok(Vec::new()), false),
        Decisao::Passa
    );
}

#[test]
fn decisao_mudou_com_mesma_versao_falha_mesmo_regravando() {
    let gravada = lista(29, &["modelo X.a: u8"]);
    let atual = lista(29, &["modelo X.a: u8", "modelo X.b: u8"]);
    for atualizar in [false, true] {
        match decidir(Some(&gravada), &atual, &Ok(Vec::new()), atualizar) {
            Decisao::Falha(msg) => {
                assert!(msg.contains("+ modelo X.b: u8"), "{msg}");
                assert!(msg.contains("(1)") && msg.contains("(2)"), "{msg}");
            }
            outra => panic!("esperava falha, veio {outra:?}"),
        }
    }
}

#[test]
fn decisao_mudou_com_versao_nova() {
    let gravada = lista(28, &["modelo X.a: u8"]);
    let atual = lista(29, &["modelo X.a: u8"]);
    assert!(matches!(
        decidir(Some(&gravada), &atual, &Ok(Vec::new()), false),
        Decisao::Falha(_)
    ));
    assert_eq!(
        decidir(Some(&gravada), &atual, &Ok(Vec::new()), true),
        Decisao::Grava
    );
}

#[test]
fn decisao_mudou_com_excecao_so_grava_se_cobre_tudo() {
    let gravada = lista(29, &["modelo X.a: u8"]);
    let atual = lista(29, &["modelo X.a: u8", "modelo X.b: u8"]);
    let cobre: Result<Vec<Excecao>, String> =
        ler_excecoes("+ modelo X.b: u8 | campo novo, não perde nada no projeto");
    assert_eq!(
        decidir(Some(&gravada), &atual, &cobre, true),
        Decisao::Grava
    );
    assert!(matches!(
        decidir(Some(&gravada), &atual, &cobre, false),
        Decisao::Falha(_)
    ));
    // Saiu um campo e a exceção só cobre o que entrou: não grava.
    let tirado = lista(29, &["modelo X.b: u8"]);
    let so_mais: Result<Vec<Excecao>, String> =
        ler_excecoes("+ modelo X.b: u8 | campo novo, não perde nada no projeto");
    assert!(matches!(
        decidir(Some(&gravada), &tirado, &so_mais, true),
        Decisao::Falha(_)
    ));
}

#[test]
fn decisao_excecao_sem_motivo_falha() {
    let gravada = lista(29, &["modelo X.a: u8"]);
    let atual = lista(29, &["modelo X.a: u8", "modelo X.b: u8"]);
    let excecoes = ler_excecoes("+ modelo X.b: u8 | curto");
    assert!(excecoes.is_err());
    assert!(matches!(
        decidir(Some(&gravada), &atual, &excecoes, true),
        Decisao::Falha(_)
    ));
}

#[test]
fn decisao_sem_lista_grava_so_com_atualizar() {
    let atual = lista(29, &["modelo X.a: u8"]);
    assert!(matches!(
        decidir(None, &atual, &Ok(Vec::new()), false),
        Decisao::Falha(_)
    ));
    assert_eq!(decidir(None, &atual, &Ok(Vec::new()), true), Decisao::Grava);
}

#[test]
fn lista_vai_e_volta_sem_perda() {
    let original = lista(29, &["modelo X.a: u8", "modelo X.b: Option<String>"]);
    assert_eq!(
        ler_lista(&escrever_lista(&original)).expect("lista"),
        original
    );
}
