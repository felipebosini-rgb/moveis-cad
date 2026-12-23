//! Protocolo 1 entre o Axiordos e o marceneiro.app: os pedidos e as respostas das rotas
//! `/axiordos/v1/`. O texto completo do contrato está em `docs/especificacoes/ligacao-marceneiro-app.md`.
//!
//! Toda resposta é lida por uma função `ler(bytes)`, que confere o tamanho antes de ler o JSON,
//! confere os campos que têm regra e limpa os textos antes de a pessoa vê-los. Campo desconhecido
//! é ignorado (o servidor pode ser mais novo); campo obrigatório ausente é recusado.
//!
//! Nenhum erro deste módulo guarda o texto recebido: ele pode repetir a sessão.

#![forbid(unsafe_code)]

use std::fmt;

use arquivo::DataHora;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use uuid::Uuid;

use crate::endereco::{Codigo, segredo_valido};

/// Versão do protocolo deste programa: vai no link (`v1`), no caminho, no cabeçalho e na troca.
pub const VERSAO_DO_PROTOCOLO: u32 = 1;
/// Cabeçalho que o programa manda em toda rota do protocolo.
pub const CABECALHO_PROTOCOLO: &str = "X-Axiordos-Protocolo";
/// Cabeçalho com o sha256 do arquivo enviado na devolução.
pub const CABECALHO_SHA256: &str = "X-Axiordos-Sha256";
/// Maior arquivo aceito, em bytes (400 MB).
pub const MAXIMO_DO_ARQUIVO: u64 = 400 * 1024 * 1024;
/// Maior resposta lida, em bytes.
pub const MAXIMO_DA_RESPOSTA: usize = 64 * 1024;
/// Maior pedido enviado, em bytes.
pub const MAXIMO_DO_PEDIDO: usize = 4 * 1024;

/// Sessão: autorização de um projeto, trocada pelo código do link. Vale como senha: não aparece
/// em `Debug` nem em `Display`, e o texto só sai por [`Sessao::expor`].
#[derive(Clone, PartialEq, Eq)]
pub struct Sessao(String);

impl Sessao {
    /// Lê a sessão; mesma regra do código do link (43 caracteres, último restrito).
    pub fn ler(texto: &str) -> Option<Sessao> {
        segredo_valido(texto).then(|| Sessao(texto.to_string()))
    }

    /// O texto da sessão. Só para o cabeçalho `Authorization`.
    pub fn expor(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Sessao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Sessao(***)")
    }
}

impl Serialize for Sessao {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for Sessao {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let texto = String::deserialize(d)?;
        Sessao::ler(&texto).ok_or_else(|| serde::de::Error::custom("sessão inválida"))
    }
}

/// Gera um tipo de texto conferido: o campo é privado, só entra valor que passa em `$conferir`.
macro_rules! texto_conferido {
    ($(#[$atributo:meta])* $tipo:ident, $conferir:path, $descricao:literal) => {
        $(#[$atributo])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash)]
        pub struct $tipo(String);

        impl $tipo {
            /// Lê o texto; `None` se ele não passa na regra.
            pub fn ler(texto: &str) -> Option<Self> {
                $conferir(texto).then(|| Self(texto.to_string()))
            }

            /// O texto conferido.
            pub fn como_texto(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $tipo {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl Serialize for $tipo {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(&self.0)
            }
        }

        impl<'de> Deserialize<'de> for $tipo {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let texto = String::deserialize(d)?;
                Self::ler(&texto).ok_or_else(|| {
                    serde::de::Error::custom(concat!($descricao, " inválido"))
                })
            }
        }
    };
}

texto_conferido!(
    /// Nome do arquivo de uma versão: 16 caracteres hexadecimais minúsculos e `.axarq`.
    VersaoDoArquivo,
    versao_do_arquivo_valida,
    "versão do arquivo"
);

texto_conferido!(
    /// Sha256 em 64 caracteres hexadecimais minúsculos.
    Sha256,
    sha256_valido,
    "sha256"
);

texto_conferido!(
    /// Código do projeto no marceneiro.app: `[A-Za-z0-9_-]`, de 1 a 64 caracteres.
    ///
    /// Ele vira nome de pasta no Windows. Por isso os nomes reservados do Windows
    /// (`CON`, `PRN`, `AUX`, `NUL`, `COM0` a `COM9`, `LPT0` a `LPT9`) são recusados, sem diferença
    /// de maiúsculas. Dois códigos que só diferem em maiúscula são códigos diferentes, mas a mesma
    /// pasta no Windows: quem cuida disso é a cópia de trabalho, não este tipo.
    CodigoDoProjeto,
    codigo_do_projeto_valido,
    "código do projeto"
);

fn versao_do_arquivo_valida(texto: &str) -> bool {
    texto
        .strip_suffix(".axarq")
        .is_some_and(|h| hex_minusculo(h, 16))
}

fn sha256_valido(texto: &str) -> bool {
    hex_minusculo(texto, 64)
}

fn hex_minusculo(texto: &str, tamanho: usize) -> bool {
    texto.len() == tamanho
        && texto
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn codigo_do_projeto_valido(texto: &str) -> bool {
    (1..=64).contains(&texto.len())
        && texto
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        && !nome_reservado_no_windows(texto)
}

fn nome_reservado_no_windows(texto: &str) -> bool {
    let maiusculo = texto.to_ascii_uppercase();
    if matches!(maiusculo.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return true;
    }
    let b = maiusculo.as_bytes();
    b.len() == 4
        && (maiusculo.starts_with("COM") || maiusculo.starts_with("LPT"))
        && b[3].is_ascii_digit()
}

/// Situação de uma devolução.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Situacao {
    /// A versão virou a atual.
    Guardada,
    /// Esta gravação já estava no servidor; nada mudou. `versao` é a que já estava guardada.
    /// Se `versao` for diferente de `versao_atual`, ela não é a atual, e o programa avisa como em
    /// `Conflito` (caso da resposta de `conflito` que se perdeu e foi repetida).
    JaGuardada,
    /// Guardada, mas não virou a atual: a base da sessão já não é a atual.
    Conflito,
}

/// Código de erro das rotas. `Desconhecido` cobre código de servidor mais novo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodigoDeErro {
    Pedido,
    Autorizacao,
    Origem,
    SemPermissao,
    Versao,
    Projeto,
    FormatoNovo,
    OutroProjeto,
    GravacaoRepetida,
    Codigo,
    Tamanho,
    Grande,
    ArquivoInvalido,
    Conferencia,
    Protocolo,
    Tentativas,
    Gravacao,
    #[serde(other)]
    Desconhecido,
}

impl CodigoDeErro {
    /// Todos os códigos da tabela do protocolo 1 (sem `Desconhecido`).
    pub const TODOS: [CodigoDeErro; 17] = [
        CodigoDeErro::Pedido,
        CodigoDeErro::Autorizacao,
        CodigoDeErro::Origem,
        CodigoDeErro::SemPermissao,
        CodigoDeErro::Versao,
        CodigoDeErro::Projeto,
        CodigoDeErro::FormatoNovo,
        CodigoDeErro::OutroProjeto,
        CodigoDeErro::GravacaoRepetida,
        CodigoDeErro::Codigo,
        CodigoDeErro::Tamanho,
        CodigoDeErro::Grande,
        CodigoDeErro::ArquivoInvalido,
        CodigoDeErro::Conferencia,
        CodigoDeErro::Protocolo,
        CodigoDeErro::Tentativas,
        CodigoDeErro::Gravacao,
    ];

    /// O texto do código, como vem no campo `erro`.
    pub fn como_texto(self) -> &'static str {
        match self {
            CodigoDeErro::Pedido => "pedido",
            CodigoDeErro::Autorizacao => "autorizacao",
            CodigoDeErro::Origem => "origem",
            CodigoDeErro::SemPermissao => "sem_permissao",
            CodigoDeErro::Versao => "versao",
            CodigoDeErro::Projeto => "projeto",
            CodigoDeErro::FormatoNovo => "formato_novo",
            CodigoDeErro::OutroProjeto => "outro_projeto",
            CodigoDeErro::GravacaoRepetida => "gravacao_repetida",
            CodigoDeErro::Codigo => "codigo",
            CodigoDeErro::Tamanho => "tamanho",
            CodigoDeErro::Grande => "grande",
            CodigoDeErro::ArquivoInvalido => "arquivo_invalido",
            CodigoDeErro::Conferencia => "conferencia",
            CodigoDeErro::Protocolo => "protocolo",
            CodigoDeErro::Tentativas => "tentativas",
            CodigoDeErro::Gravacao => "gravacao",
            CodigoDeErro::Desconhecido => "desconhecido",
        }
    }

    /// Status HTTP que o protocolo usa para cada código. `Desconhecido` não tem status conhecido.
    pub fn http(self) -> &'static [u16] {
        match self {
            CodigoDeErro::Pedido => &[400],
            CodigoDeErro::Autorizacao => &[401],
            CodigoDeErro::Origem | CodigoDeErro::SemPermissao => &[403],
            CodigoDeErro::Versao | CodigoDeErro::Projeto => &[404],
            CodigoDeErro::FormatoNovo
            | CodigoDeErro::OutroProjeto
            | CodigoDeErro::GravacaoRepetida => &[409],
            CodigoDeErro::Codigo => &[410],
            CodigoDeErro::Tamanho => &[411],
            CodigoDeErro::Grande => &[413],
            CodigoDeErro::ArquivoInvalido => &[415],
            CodigoDeErro::Conferencia => &[422],
            CodigoDeErro::Protocolo => &[426],
            CodigoDeErro::Tentativas => &[429],
            CodigoDeErro::Gravacao => &[503, 507],
            CodigoDeErro::Desconhecido => &[],
        }
    }
}

/// Por que uma resposta do servidor não foi aceita.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErroDoProtocolo {
    /// Resposta maior que [`MAXIMO_DA_RESPOSTA`].
    RespostaGrande,
    /// JSON fora do formato, campo obrigatório ausente ou valor fora da regra.
    RespostaInvalida,
    /// Troca com `protocolo` diferente de [`VERSAO_DO_PROTOCOLO`].
    ProtocoloDiferente,
    /// Arquivo anunciado maior que [`MAXIMO_DO_ARQUIVO`].
    ArquivoGrande,
}

impl fmt::Display for ErroDoProtocolo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ErroDoProtocolo::RespostaGrande => "a resposta do servidor é grande demais",
            ErroDoProtocolo::RespostaInvalida => {
                "a resposta do servidor não está no formato esperado"
            }
            ErroDoProtocolo::ProtocoloDiferente => "o servidor usa outra versão do protocolo",
            ErroDoProtocolo::ArquivoGrande => "o arquivo anunciado pelo servidor é grande demais",
        })
    }
}

impl std::error::Error for ErroDoProtocolo {}

/// Pedido de troca do código do link pela sessão. `programa` é a versão do programa que pede.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PedidoDeTroca {
    pub codigo: Codigo,
    pub programa: String,
    pub formato: u32,
    pub instalacao: Uuid,
}

impl PedidoDeTroca {
    /// O corpo JSON do pedido. Não falha: todos os campos são texto ou número.
    pub fn para_json(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }
}

/// Projeto que a resposta da troca informa. `cliente` e `endereco` podem faltar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjetoRemoto {
    pub codigo: CodigoDoProjeto,
    pub nome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cliente: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endereco: Option<String>,
}

/// Versão do desenho que a sessão pode baixar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArquivoRemoto {
    pub versao: VersaoDoArquivo,
    pub tamanho: u64,
    pub sha256: Sha256,
    pub id_projeto: Uuid,
    pub id_gravacao: Uuid,
    pub formato: u32,
    pub gravado_em: DataHora,
}

/// Resposta da troca do código pela sessão. `arquivo` é `null` em projeto sem desenho.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RespostaDaTroca {
    pub protocolo: u32,
    pub sessao: Sessao,
    pub expira_em: DataHora,
    pub empresa: String,
    pub projeto: ProjetoRemoto,
    pub arquivo: Option<ArquivoRemoto>,
    pub pode_devolver: bool,
    pub max_envio: u64,
}

impl RespostaDaTroca {
    /// Lê a resposta. Confere o protocolo antes do resto, para que uma resposta de protocolo
    /// futuro dê `ProtocoloDiferente`, e não `RespostaInvalida`.
    pub fn ler(bytes: &[u8]) -> Result<Self, ErroDoProtocolo> {
        #[derive(Deserialize)]
        struct SoProtocolo {
            protocolo: u32,
        }
        let so: SoProtocolo = ler_json(bytes)?;
        if so.protocolo != VERSAO_DO_PROTOCOLO {
            return Err(ErroDoProtocolo::ProtocoloDiferente);
        }
        let mut r: RespostaDaTroca = ler_json(bytes)?;
        if let Some(arquivo) = &r.arquivo {
            if arquivo.tamanho == 0 || arquivo.formato == 0 {
                return Err(ErroDoProtocolo::RespostaInvalida);
            }
            if arquivo.tamanho > MAXIMO_DO_ARQUIVO {
                return Err(ErroDoProtocolo::ArquivoGrande);
            }
        }
        if r.max_envio == 0 {
            return Err(ErroDoProtocolo::RespostaInvalida);
        }
        r.empresa = limpar(&r.empresa, 120);
        r.projeto.nome = limpar(&r.projeto.nome, 120);
        r.projeto.cliente = opcional(r.projeto.cliente.take(), 120);
        r.projeto.endereco = opcional(r.projeto.endereco.take(), 200);
        Ok(r)
    }
}

/// Situação do projeto no servidor. Os campos que faltam (projeto sem desenho) vêm como `null`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RespostaDoEstado {
    pub versao_atual: Option<VersaoDoArquivo>,
    pub sua_base: Option<VersaoDoArquivo>,
    pub mudou: bool,
    pub quem: Option<String>,
    pub quando: Option<DataHora>,
    pub pode_devolver: bool,
}

impl RespostaDoEstado {
    /// Lê a resposta e limpa o nome de quem gravou por último.
    pub fn ler(bytes: &[u8]) -> Result<Self, ErroDoProtocolo> {
        let mut r: RespostaDoEstado = ler_json(bytes)?;
        r.quem = opcional(r.quem.take(), 120);
        Ok(r)
    }
}

/// Resposta da devolução: a versão guardada, a situação e a versão atual depois dela.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RespostaDaDevolucao {
    pub versao: VersaoDoArquivo,
    pub situacao: Situacao,
    pub versao_atual: VersaoDoArquivo,
}

impl RespostaDaDevolucao {
    /// Lê a resposta.
    pub fn ler(bytes: &[u8]) -> Result<Self, ErroDoProtocolo> {
        ler_json(bytes)
    }
}

/// Resposta do encerramento da sessão.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RespostaDoEncerramento {
    pub ok: bool,
}

impl RespostaDoEncerramento {
    /// Lê a resposta.
    pub fn ler(bytes: &[u8]) -> Result<Self, ErroDoProtocolo> {
        ler_json(bytes)
    }
}

/// Erro de uma rota. `mensagem` ausente vira texto vazio; os opcionais ausentes não são gravados.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RespostaDeErro {
    pub erro: CodigoDeErro,
    #[serde(default)]
    pub mensagem: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formato_arquivo: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minimo: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maximo: Option<u32>,
}

impl RespostaDeErro {
    /// Lê a resposta e limpa a mensagem para a pessoa.
    pub fn ler(bytes: &[u8]) -> Result<Self, ErroDoProtocolo> {
        let mut r: RespostaDeErro = ler_json(bytes)?;
        r.mensagem = limpar(&r.mensagem, 300);
        Ok(r)
    }
}

/// Lê o JSON depois de conferir o tamanho. O erro do serde não sai daqui: ele pode repetir o texto.
fn ler_json<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, ErroDoProtocolo> {
    if bytes.len() > MAXIMO_DA_RESPOSTA {
        return Err(ErroDoProtocolo::RespostaGrande);
    }
    serde_json::from_slice(bytes).map_err(|_| ErroDoProtocolo::RespostaInvalida)
}

/// Limpa um texto para mostrar a pessoa: troca caracteres de controle e separadores de linha
/// por espaço; remove os que mudam a direção do texto ou são invisíveis (eles servem para
/// disfarçar nome); junta espaços seguidos; apara as pontas; corta em `maximo` caracteres (não
/// bytes) e apara o fim de novo.
pub(crate) fn limpar(texto: &str, maximo: usize) -> String {
    let mut junto = String::with_capacity(texto.len());
    let mut no_espaco = false;
    for c in texto.chars() {
        if invisivel_ou_de_direcao(c) {
            continue;
        }
        let c = if c.is_control() || c == '\u{2028}' || c == '\u{2029}' {
            ' '
        } else {
            c
        };
        if c.is_whitespace() {
            if !no_espaco {
                junto.push(' ');
                no_espaco = true;
            }
        } else {
            junto.push(c);
            no_espaco = false;
        }
    }
    junto
        .trim()
        .chars()
        .take(maximo)
        .collect::<String>()
        .trim_end()
        .to_string()
}

/// Limpa um texto opcional; o que ficou vazio vira `None`.
fn opcional(texto: Option<String>, maximo: usize) -> Option<String> {
    texto.map(|t| limpar(&t, maximo)).filter(|t| !t.is_empty())
}

/// Caracteres que mudam a direção do texto ou não aparecem na tela. Servem para disfarçar nome.
/// U+3164 e U+FFA0 são preenchedores de Hangul: parecem nome vazio, por isso saem também.
fn invisivel_ou_de_direcao(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{115F}'
            | '\u{1160}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{3164}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{E0000}'..='\u{E007F}'
    )
}

#[cfg(test)]
mod testes {
    use super::*;

    const SEGREDO: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

    fn troca_minima(protocolo: u32) -> String {
        format!(
            r#"{{"protocolo":{protocolo},"sessao":"{SEGREDO}","expira_em":"2027-01-22T13:02:00Z","empresa":"Marcenaria Exemplo","projeto":{{"codigo":"proj-1","nome":"Cozinha"}},"arquivo":null,"pode_devolver":false,"max_envio":1}}"#
        )
    }

    #[test]
    fn limpar_troca_controle_e_direcao() {
        assert_eq!(limpar("a\u{0007}b\tc\u{2028}d", 120), "a b c d");
        assert_eq!(limpar("\u{202E}abc\u{200B}def", 120), "abcdef");
        assert_eq!(limpar("  muitos    espacos  ", 120), "muitos espacos");
    }

    #[test]
    fn limpar_corta_em_caracteres_e_apara_o_fim() {
        let texto = "ação 😀 ".repeat(40);
        let cortado = limpar(&texto, 120);
        assert_eq!(cortado.chars().count(), 120);
        assert!(!cortado.ends_with(' '));
        assert!(cortado.starts_with("ação 😀"));
        assert_eq!(limpar("é😀é", 2), "é😀");
    }

    #[test]
    fn opcional_vazio_vira_none() {
        assert_eq!(opcional(Some("  \u{200B} ".into()), 120), None);
        assert_eq!(opcional(None, 120), None);
    }

    #[test]
    fn campo_desconhecido_e_ignorado() {
        let r = RespostaDoEncerramento::ler(br#"{"ok":true,"novo":[1,2]}"#).unwrap();
        assert!(r.ok);
    }

    #[test]
    fn obrigatorio_ausente_e_recusado() {
        let r = RespostaDaDevolucao::ler(
            br#"{"versao":"0123456789abcdef.axarq","versao_atual":"0123456789abcdef.axarq"}"#,
        );
        assert_eq!(r, Err(ErroDoProtocolo::RespostaInvalida));
    }

    #[test]
    fn codigo_de_erro_desconhecido() {
        let r = RespostaDeErro::ler(br#"{"erro":"coisa_nova","mensagem":"x"}"#).unwrap();
        assert_eq!(r.erro, CodigoDeErro::Desconhecido);
        assert!(CodigoDeErro::Desconhecido.http().is_empty());
        assert!(!CodigoDeErro::TODOS.contains(&CodigoDeErro::Desconhecido));
    }

    #[test]
    fn tamanho_da_resposta_no_limite_e_um_byte_acima() {
        let base = br#"{"ok":true,"x":""}"#;
        let mut no_limite = base.to_vec();
        no_limite.resize(MAXIMO_DA_RESPOSTA, b' ');
        let r = RespostaDoEncerramento::ler(&no_limite[..]);
        assert_eq!(r, Ok(RespostaDoEncerramento { ok: true }));
        let mut acima = no_limite.clone();
        acima.push(b' ');
        assert_eq!(
            RespostaDoEncerramento::ler(&acima[..]),
            Err(ErroDoProtocolo::RespostaGrande)
        );
        assert_eq!(
            RespostaDoEncerramento::ler(b""),
            Err(ErroDoProtocolo::RespostaInvalida)
        );
    }

    #[test]
    fn tamanho_do_arquivo_zero_grande_e_no_limite() {
        let com_tamanho = |t: &str| {
            format!(
                r#"{{"protocolo":1,"sessao":"{SEGREDO}","expira_em":"2027-01-22T13:02:00Z","empresa":"E","projeto":{{"codigo":"p","nome":"N"}},"arquivo":{{"versao":"0123456789abcdef.axarq","tamanho":{t},"sha256":"{}","id_projeto":"00000000-0000-4000-8000-000000000001","id_gravacao":"00000000-0000-4000-8000-000000000002","formato":24,"gravado_em":"2026-12-23T10:00:00Z"}},"pode_devolver":true,"max_envio":1}}"#,
                "0".repeat(64)
            )
        };
        assert_eq!(
            RespostaDaTroca::ler(com_tamanho("0").as_bytes()),
            Err(ErroDoProtocolo::RespostaInvalida)
        );
        assert!(
            RespostaDaTroca::ler(com_tamanho(&MAXIMO_DO_ARQUIVO.to_string()).as_bytes()).is_ok()
        );
        assert_eq!(
            RespostaDaTroca::ler(com_tamanho(&(MAXIMO_DO_ARQUIVO + 1).to_string()).as_bytes()),
            Err(ErroDoProtocolo::ArquivoGrande)
        );
    }

    #[test]
    fn protocolo_dois_com_corpo_diferente() {
        assert_eq!(
            RespostaDaTroca::ler(troca_minima(2).as_bytes()),
            Err(ErroDoProtocolo::ProtocoloDiferente)
        );
        assert_eq!(
            RespostaDaTroca::ler(b"{\"protocolo\":2}"),
            Err(ErroDoProtocolo::ProtocoloDiferente)
        );
    }

    #[test]
    fn nomes_reservados_do_windows_sao_recusados() {
        for nome in [
            "CON", "con", "Prn", "AUX", "nul", "COM0", "com9", "LPT0", "lpt9",
        ] {
            assert_eq!(CodigoDoProjeto::ler(nome), None, "{nome}");
        }
        for nome in ["CON1", "COM10", "LPT", "projeto-con", "a"] {
            assert!(CodigoDoProjeto::ler(nome).is_some(), "{nome}");
        }
        assert_eq!(CodigoDoProjeto::ler(&"a".repeat(65)), None);
        assert!(CodigoDoProjeto::ler(&"a".repeat(64)).is_some());
    }

    #[test]
    fn debug_nao_mostra_sessao_nem_codigo() {
        let sessao = Sessao::ler(SEGREDO).unwrap();
        assert!(!format!("{sessao:?}").contains(SEGREDO));
        let pedido = PedidoDeTroca {
            codigo: Codigo::ler(SEGREDO).unwrap(),
            programa: "0.1.0".into(),
            formato: 24,
            instalacao: Uuid::nil(),
        };
        assert!(!format!("{pedido:?}").contains(SEGREDO));
        let resposta = RespostaDaTroca::ler(troca_minima(1).as_bytes()).unwrap();
        assert!(!format!("{resposta:?}").contains(SEGREDO));
        let erro = RespostaDeErro::ler(br#"{"erro":"autorizacao"}"#).unwrap();
        assert!(!format!("{erro:?}").contains(SEGREDO));
    }

    #[test]
    fn mensagens_de_erro_do_protocolo_nao_mostram_a_sessao() {
        let erros = [
            ErroDoProtocolo::RespostaGrande,
            ErroDoProtocolo::RespostaInvalida,
            ErroDoProtocolo::ProtocoloDiferente,
            ErroDoProtocolo::ArquivoGrande,
        ];
        for e in erros {
            assert!(!e.to_string().contains(SEGREDO));
            assert!(!format!("{e:?}").contains(SEGREDO));
        }
        // Resposta que não casa: o erro do serde (que pode repetir o texto) não sai.
        let ruim = format!(r#"{{"protocolo":1,"sessao":"{SEGREDO}x"}}"#);
        let erro = RespostaDaTroca::ler(ruim.as_bytes()).unwrap_err();
        assert!(!erro.to_string().contains(SEGREDO));
        assert!(!format!("{erro:?}").contains(SEGREDO));
    }

    #[test]
    fn pedido_de_troca_leva_o_codigo_no_json() {
        let pedido = PedidoDeTroca {
            codigo: Codigo::ler(SEGREDO).unwrap(),
            programa: "0.1.0".into(),
            formato: 24,
            instalacao: Uuid::nil(),
        };
        let json: serde_json::Value = serde_json::from_slice(&pedido.para_json()).unwrap();
        assert_eq!(json["codigo"], SEGREDO);
        assert_eq!(json["formato"], 24);
    }

    #[test]
    fn texto_de_resposta_e_limpo_na_leitura() {
        let json = format!(
            r#"{{"protocolo":1,"sessao":"{SEGREDO}","expira_em":"2027-01-22T13:02:00Z","empresa":"  Marcenaria\u202E  ","projeto":{{"codigo":"p","nome":"N","cliente":"\u200B","endereco":"Rua\tX"}},"arquivo":null,"pode_devolver":false,"max_envio":1}}"#
        );
        let r = RespostaDaTroca::ler(json.as_bytes()).unwrap();
        assert_eq!(r.empresa, "Marcenaria");
        assert_eq!(r.projeto.cliente, None);
        assert_eq!(r.projeto.endereco.as_deref(), Some("Rua X"));
    }

    fn bytes_da_troca(empresa: &str, nome: &str, cliente: &str, endereco: &str) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "protocolo": 1,
            "sessao": SEGREDO,
            "expira_em": "2027-01-22T13:02:00Z",
            "empresa": empresa,
            "projeto": {"codigo": "proj-1", "nome": nome, "cliente": cliente, "endereco": endereco},
            "arquivo": null,
            "pode_devolver": false,
            "max_envio": 1
        }))
        .unwrap()
    }

    fn troca_com_arquivo(formato: u64, max_envio: u64) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "protocolo": 1,
            "sessao": SEGREDO,
            "expira_em": "2027-01-22T13:02:00Z",
            "empresa": "E",
            "projeto": {"codigo": "p", "nome": "N"},
            "arquivo": {
                "versao": "0123456789abcdef.axarq",
                "tamanho": 10,
                "sha256": "0".repeat(64),
                "id_projeto": "00000000-0000-4000-8000-000000000001",
                "id_gravacao": "00000000-0000-4000-8000-000000000002",
                "formato": formato,
                "gravado_em": "2026-12-23T10:00:00Z"
            },
            "pode_devolver": true,
            "max_envio": max_envio
        }))
        .unwrap()
    }

    #[test]
    fn codigo_do_projeto_recusa_o_que_sai_do_conjunto() {
        for texto in ["", "..", "../x", "a/b", "a\\b", "a.b", "a b", "a:b", "ação"] {
            assert_eq!(CodigoDoProjeto::ler(texto), None, "{texto:?}");
        }
    }

    #[test]
    fn versao_do_arquivo_recusa_formas_erradas() {
        for texto in [
            "../../../../aaaa.axarq",
            "0123456789ABCDEF.axarq",
            "0123456789abcde.axarq",
            "0123456789abcdef0.axarq",
            "0123456789abcdef",
            "0123456789abcdef.AXARQ",
        ] {
            assert_eq!(VersaoDoArquivo::ler(texto), None, "{texto}");
        }
        assert!(VersaoDoArquivo::ler("0123456789abcdef.axarq").is_some());
    }

    #[test]
    fn sha256_recusa_tamanho_maiuscula_e_letra_fora_do_hex() {
        assert_eq!(Sha256::ler(&"a".repeat(63)), None);
        assert_eq!(Sha256::ler(&"a".repeat(65)), None);
        assert_eq!(Sha256::ler(&"A".repeat(64)), None);
        assert_eq!(Sha256::ler(&format!("{}g", "a".repeat(63))), None);
        assert!(Sha256::ler(&"a".repeat(64)).is_some());
    }

    #[test]
    fn troca_recusa_formato_zero_e_max_envio_zero() {
        assert_eq!(
            RespostaDaTroca::ler(&troca_com_arquivo(0, 1)),
            Err(ErroDoProtocolo::RespostaInvalida)
        );
        assert_eq!(
            RespostaDaTroca::ler(&troca_com_arquivo(24, 0)),
            Err(ErroDoProtocolo::RespostaInvalida)
        );
        assert!(RespostaDaTroca::ler(&troca_com_arquivo(24, 1)).is_ok());
    }

    #[test]
    fn troca_remove_caractere_de_direcao_em_cada_campo() {
        let r = RespostaDaTroca::ler(&bytes_da_troca(
            "\u{202E}Mar\u{202E}cenaria",
            "Cozinha\u{202E}",
            "\u{202E}",
            "Rua\u{202E} das Amostras",
        ))
        .unwrap();
        assert_eq!(r.empresa, "Marcenaria");
        assert_eq!(r.projeto.nome, "Cozinha");
        assert_eq!(r.projeto.cliente, None);
        assert_eq!(r.projeto.endereco.as_deref(), Some("Rua das Amostras"));
    }

    #[test]
    fn troca_corta_no_limite_exato_em_cada_campo() {
        let longo = |n: usize| "á".repeat(n);
        let r = RespostaDaTroca::ler(&bytes_da_troca(
            &longo(121),
            &longo(121),
            &longo(121),
            &longo(201),
        ))
        .unwrap();
        assert_eq!(r.empresa.chars().count(), 120);
        assert_eq!(r.projeto.nome.chars().count(), 120);
        assert_eq!(
            r.projeto.cliente.as_deref().map(|t| t.chars().count()),
            Some(120)
        );
        assert_eq!(
            r.projeto.endereco.as_deref().map(|t| t.chars().count()),
            Some(200)
        );
    }

    #[test]
    fn estado_e_erro_limpam_quem_e_a_mensagem() {
        let estado = |quem: &str| {
            serde_json::to_vec(&serde_json::json!({
                "versao_atual": null,
                "sua_base": null,
                "mudou": false,
                "quem": quem,
                "quando": null,
                "pode_devolver": true
            }))
            .unwrap()
        };
        let erro = |mensagem: &str| {
            serde_json::to_vec(&serde_json::json!({"erro": "pedido", "mensagem": mensagem}))
                .unwrap()
        };
        let r = RespostaDoEstado::ler(&estado("Ana\u{202E} Souza")).unwrap();
        assert_eq!(r.quem.as_deref(), Some("Ana Souza"));
        let r = RespostaDoEstado::ler(&estado(&"á".repeat(121))).unwrap();
        assert_eq!(r.quem.as_deref().map(|t| t.chars().count()), Some(120));
        let r = RespostaDeErro::ler(&erro("Falhou\u{202E}")).unwrap();
        assert_eq!(r.mensagem, "Falhou");
        let r = RespostaDeErro::ler(&erro(&"á".repeat(301))).unwrap();
        assert_eq!(r.mensagem.chars().count(), 300);
    }

    #[test]
    fn todos_os_invisiveis_saem_e_separadores_viram_espaco() {
        let removidos: Vec<char> = [
            '\u{00AD}', '\u{034F}', '\u{061C}', '\u{115F}', '\u{1160}', '\u{180E}', '\u{3164}',
            '\u{FFA0}', '\u{FEFF}',
        ]
        .into_iter()
        .chain('\u{200B}'..='\u{200F}')
        .chain('\u{202A}'..='\u{202E}')
        .chain('\u{2060}'..='\u{2069}')
        .chain('\u{E0000}'..='\u{E007F}')
        .collect();
        for c in removidos {
            assert_eq!(limpar(&format!("a{c}b"), 120), "ab", "U+{:04X}", c as u32);
        }
        assert_eq!(limpar("a\u{2028}b", 120), "a b");
        assert_eq!(limpar("a\u{2029}b", 120), "a b");
    }

    #[test]
    fn corte_nao_deixa_espaco_no_fim() {
        assert_eq!(
            limpar(&format!("{} b", "a".repeat(119)), 120),
            "a".repeat(119)
        );
    }

    #[test]
    fn erro_do_serde_nao_repete_segredo_invalido() {
        let sem_ultimo_valido = format!("{}B", "A".repeat(42));
        let comprido = format!("{SEGREDO}x");
        for texto in [sem_ultimo_valido.as_str(), comprido.as_str()] {
            let json = serde_json::to_string(texto).unwrap();
            let do_codigo = serde_json::from_str::<Codigo>(&json)
                .unwrap_err()
                .to_string();
            assert!(!do_codigo.contains(texto), "{do_codigo}");
            let da_sessao = serde_json::from_str::<Sessao>(&json)
                .unwrap_err()
                .to_string();
            assert!(!da_sessao.contains(texto), "{da_sessao}");
        }
    }

    #[test]
    fn pedido_de_troca_com_programa_normal_cabe_no_maximo() {
        let pedido = PedidoDeTroca {
            codigo: Codigo::ler(SEGREDO).unwrap(),
            programa: "1.2.3-beta.45".into(),
            formato: 24,
            instalacao: Uuid::nil(),
        };
        assert!(pedido.para_json().len() <= MAXIMO_DO_PEDIDO);
    }
}
