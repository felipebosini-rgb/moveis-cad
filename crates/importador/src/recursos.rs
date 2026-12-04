//! Leitura de arquivos externos ao arquivo do modelo (texturas, `.bin`, `.mtl`).
//!
//! Vários formatos referenciam outros arquivos pelo nome: o `.gltf` aponta para o
//! `.bin`, o OBJ para o `.mtl`, e os materiais para as texturas. Os leitores não abrem
//! arquivos por conta própria: pedem a um [`Recursos`], que decide de onde vêm os
//! bytes. Assim os testes usam [`RecursosEmMemoria`], a aplicação usa
//! [`RecursosDaPasta`] (que nunca sai da pasta do modelo) e quem lê só os bytes do
//! arquivo principal usa [`SemRecursos`].
//!
//! # Nomes
//!
//! O `nome` é o caminho relativo como aparece no arquivo do modelo, já decodificado
//! (por exemplo, sem `%20`). A barra invertida (`\`) vale como barra, componentes
//! vazios e `.` são ignorados. São recusados ([`ErroRecurso::ForaDaPasta`]), em qualquer
//! sistema (defesa em profundidade: o mesmo modelo pode ser aberto no Windows):
//!
//! - o caminho absoluto, inclusive o de rede (`\\servidor`, `//servidor`);
//! - qualquer componente `..`;
//! - componente com `:` (letra de unidade `C:` e fluxos alternativos `a.bin:fluxo`);
//! - componente terminado em ponto ou espaço (o Windows os apaga e o nome vira outro);
//! - nomes reservados do Windows (`CON`, `PRN`, `AUX`, `NUL`, `COM1` a `COM9`, `LPT1` a
//!   `LPT9`), com ou sem extensão, sem diferenciar maiúsculas de minúsculas.
//!
//! # Orçamento
//!
//! Cada leitor cobra os bytes externos de um orçamento: a soma do arquivo principal
//! com os externos não passa de [`crate::cena::Limites::tamanho_max_bytes`]. Por isso
//! [`Recursos::ler`] recebe o máximo de bytes que o chamador ainda aceita.

use std::collections::HashMap;
use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Fonte de arquivos externos ao arquivo do modelo.
pub trait Recursos {
    /// Lê o arquivo `nome` (caminho relativo como aparece no modelo, já decodificado),
    /// que não pode passar de `max_bytes`.
    fn ler(&self, nome: &str, max_bytes: usize) -> Result<Vec<u8>, ErroRecurso>;
}

/// Motivo pelo qual um arquivo externo não pôde ser lido.
///
/// As mensagens (`Display`) são frases completas, escritas para o usuário final, em
/// português; os erros dos formatos as usam depois do nome do arquivo.
///
/// O enum é `#[non_exhaustive]`: novas variantes podem surgir nas próximas etapas.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErroRecurso {
    /// O arquivo não existe (ou não há onde procurá-lo).
    NaoEncontrado,
    /// O nome aponta para fora da pasta do modelo (caminho absoluto, letra de unidade,
    /// `..` ou link simbólico para fora) e por isso não é lido.
    ForaDaPasta,
    /// O arquivo é maior que o máximo permitido.
    GrandeDemais {
        /// O máximo de bytes que era permitido.
        maximo: usize,
    },
    /// Falha do sistema de arquivos (permissão, não é um arquivo comum...). Traz a
    /// mensagem, em português.
    Es(String),
}

impl fmt::Display for ErroRecurso {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NaoEncontrado => write!(f, "O arquivo não foi encontrado."),
            Self::ForaDaPasta => write!(
                f,
                "O arquivo fica fora da pasta do modelo e por isso não foi aberto."
            ),
            Self::GrandeDemais { maximo } => write!(
                f,
                "O arquivo é grande demais (o máximo permitido é {maximo} bytes)."
            ),
            Self::Es(mensagem) => write!(f, "Falha ao ler o arquivo: {mensagem}."),
        }
    }
}

impl std::error::Error for ErroRecurso {}

/// Nenhum recurso: todo pedido dá [`ErroRecurso::NaoEncontrado`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SemRecursos;

impl Recursos for SemRecursos {
    fn ler(&self, _nome: &str, _max_bytes: usize) -> Result<Vec<u8>, ErroRecurso> {
        Err(ErroRecurso::NaoEncontrado)
    }
}

/// Recursos guardados em memória, por nome (para testes e para quem já tem os bytes).
///
/// Os nomes passam pela mesma normalização de [`RecursosDaPasta`] (barra invertida,
/// `.`, `..` e caminho absoluto), tanto ao guardar quanto ao pedir.
#[derive(Debug, Clone, Default)]
pub struct RecursosEmMemoria {
    arquivos: HashMap<String, Vec<u8>>,
}

impl RecursosEmMemoria {
    /// Sem nenhum arquivo.
    pub fn novo() -> Self {
        Self::default()
    }

    /// Acrescenta o arquivo `nome` com os `bytes` dados (se o nome já existe, troca).
    ///
    /// Um nome que a normalização recusa (por exemplo `../a.bin`) não pode ser pedido
    /// depois e por isso é ignorado.
    #[must_use]
    pub fn com(mut self, nome: &str, bytes: impl Into<Vec<u8>>) -> Self {
        if let Ok(Some(chave)) = normalizar(nome) {
            self.arquivos.insert(chave.join("/"), bytes.into());
        }
        self
    }
}

impl Recursos for RecursosEmMemoria {
    fn ler(&self, nome: &str, max_bytes: usize) -> Result<Vec<u8>, ErroRecurso> {
        let chave = normalizar(nome)?
            .ok_or(ErroRecurso::NaoEncontrado)?
            .join("/");
        let bytes = self
            .arquivos
            .get(&chave)
            .ok_or(ErroRecurso::NaoEncontrado)?;
        if bytes.len() > max_bytes {
            return Err(ErroRecurso::GrandeDemais { maximo: max_bytes });
        }
        Ok(bytes.clone())
    }
}

/// Recursos lidos de uma pasta do disco, sem nunca sair dela.
///
/// Recusa caminho absoluto, letra de unidade, componente `..` e, depois de resolver os
/// links simbólicos (`canonicalize`), qualquer caminho que fique fora da pasta
/// ([`ErroRecurso::ForaDaPasta`]). Confere o tamanho pelos metadados antes de ler
/// ([`ErroRecurso::GrandeDemais`]) e, por garantia, também durante a leitura.
#[derive(Debug, Clone)]
pub struct RecursosDaPasta {
    pasta: PathBuf,
}

impl RecursosDaPasta {
    /// Recursos da pasta dada (em geral, a pasta do arquivo do modelo).
    pub fn nova(pasta: impl Into<PathBuf>) -> Self {
        Self {
            pasta: pasta.into(),
        }
    }
}

impl Recursos for RecursosDaPasta {
    fn ler(&self, nome: &str, max_bytes: usize) -> Result<Vec<u8>, ErroRecurso> {
        let componentes = normalizar(nome)?.ok_or(ErroRecurso::NaoEncontrado)?;
        let pasta = self.pasta.canonicalize().map_err(erro_es)?;
        let mut caminho = pasta.clone();
        caminho.extend(&componentes);
        let caminho = caminho.canonicalize().map_err(erro_es)?;
        if !caminho.starts_with(&pasta) {
            return Err(ErroRecurso::ForaDaPasta);
        }
        ler_arquivo_limitado(&caminho, max_bytes)
    }
}

/// Lê o arquivo inteiro, conferindo `max_bytes` antes (metadados) e durante a leitura.
fn ler_arquivo_limitado(caminho: &Path, max_bytes: usize) -> Result<Vec<u8>, ErroRecurso> {
    // Confere o tipo ANTES de abrir: abrir um FIFO (pipe) para leitura trava até
    // aparecer um escritor.
    let antes = std::fs::metadata(caminho).map_err(erro_es)?;
    if !antes.is_file() {
        return Err(ErroRecurso::Es(MENSAGEM_NAO_E_ARQUIVO_COMUM.to_string()));
    }
    let mut arquivo = std::fs::File::open(caminho).map_err(erro_es)?;
    let metadados = arquivo.metadata().map_err(erro_es)?;
    if !metadados.is_file() {
        return Err(ErroRecurso::Es(MENSAGEM_NAO_E_ARQUIVO_COMUM.to_string()));
    }
    let maximo = max_bytes as u64;
    if metadados.len() > maximo {
        return Err(ErroRecurso::GrandeDemais { maximo: max_bytes });
    }
    // O arquivo pode crescer depois dos metadados: lê no máximo um byte além do limite.
    let mut bytes = Vec::with_capacity(metadados.len() as usize);
    arquivo
        .by_ref()
        .take(maximo.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(erro_es)?;
    if bytes.len() > max_bytes {
        return Err(ErroRecurso::GrandeDemais { maximo: max_bytes });
    }
    Ok(bytes)
}

/// Mensagem para o que existe mas não é um arquivo comum (pasta, pipe, dispositivo...).
pub(crate) const MENSAGEM_NAO_E_ARQUIVO_COMUM: &str =
    "o caminho não é um arquivo comum (é uma pasta, um pipe ou outro tipo especial)";

/// Mensagem em português para um erro de E/S, por tipo de erro: o texto do sistema
/// (em inglês, ou no idioma do sistema) nunca é mostrado ao usuário.
pub(crate) fn mensagem_es(erro: &std::io::Error) -> &'static str {
    use std::io::ErrorKind;
    match erro.kind() {
        ErrorKind::NotFound => "o arquivo não foi encontrado",
        ErrorKind::PermissionDenied => "sem permissão para ler o arquivo",
        ErrorKind::IsADirectory | ErrorKind::NotADirectory => MENSAGEM_NAO_E_ARQUIVO_COMUM,
        ErrorKind::InvalidFilename => "o nome do arquivo é inválido",
        ErrorKind::InvalidData => "o conteúdo do arquivo não pôde ser lido",
        ErrorKind::TimedOut | ErrorKind::Interrupted => "a leitura do arquivo foi interrompida",
        _ => "erro do sistema ao ler o arquivo",
    }
}

fn erro_es(erro: std::io::Error) -> ErroRecurso {
    if erro.kind() == std::io::ErrorKind::NotFound {
        ErroRecurso::NaoEncontrado
    } else {
        ErroRecurso::Es(mensagem_es(&erro).to_string())
    }
}

/// Normaliza um nome de recurso: troca `\` por `/` e separa em componentes, ignorando
/// os vazios e os `.`.
///
/// Devolve `Ok(None)` se não sobra componente nenhum (nome vazio ou só `.`). Recusa
/// caminho absoluto ou de rede (começa com `/` ou `\`), componente `..`, componente
/// com `:`, terminado em ponto ou espaço, ou com nome reservado do Windows (ver a
/// documentação do módulo), e nome com caractere nulo.
fn normalizar(nome: &str) -> Result<Option<Vec<&str>>, ErroRecurso> {
    if nome.contains('\0') {
        return Err(ErroRecurso::Es(
            "o nome do arquivo tem um caractere nulo".to_string(),
        ));
    }
    if nome.starts_with(['/', '\\']) {
        return Err(ErroRecurso::ForaDaPasta);
    }
    let mut componentes = Vec::new();
    for parte in nome.split(['/', '\\']) {
        match parte {
            "" | "." => {}
            ".." => return Err(ErroRecurso::ForaDaPasta),
            outro if componente_perigoso(outro) => return Err(ErroRecurso::ForaDaPasta),
            outro => componentes.push(outro),
        }
    }
    Ok(if componentes.is_empty() {
        None
    } else {
        Some(componentes)
    })
}

/// Componente que o Windows trata de outro jeito: com `:` (unidade, fluxo alternativo),
/// terminado em ponto ou espaço, ou com nome reservado (`CON`, `NUL`, `COM1`...).
fn componente_perigoso(componente: &str) -> bool {
    if componente.contains(':') || componente.ends_with(['.', ' ']) {
        return true;
    }
    // O nome reservado vale com qualquer extensão (`CON.txt`) e com espaços antes do
    // ponto (`CON .txt`).
    let base = componente
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|prefixo| {
            base.strip_prefix(prefixo)
                .is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']))
        })
}
