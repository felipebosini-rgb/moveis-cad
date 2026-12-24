//! O perfil em arquivo (`.axperfil`): o perfil inteiro, com a máquina CNC e a ficha dela, para levar de um
//! computador a outro ou de uma empresa a outra.
//!
//! São só dados em JSON; nada do arquivo é executado. O arquivo vem de fora, então é tratado como dado não
//! confiável. A versão se olha antes do resto, e só entra o que passa em tudo, nesta ordem (para no primeiro
//! erro): tamanho; JSON, com `tipo` e `versao` (um arquivo de máquina é recusado com outra mensagem);
//! `versao` do envelope; envelope inteiro, sem campo a mais; `versao_formato` do perfil; a marca de teste,
//! tirada do JSON antes de o perfil ser lido; o perfil, com `Perfil::de_json`; nome aparado; limites (parte
//! A-2); `Perfil::validar`; e, com máquina de corte e G-code, o autoteste da máquina (o mesmo do `.axmaq`).
//!
//! A marca de teste ("testado no destino") não sai no arquivo e não entra na leitura. Ela descreve um teste
//! feito pela empresa que exportou, leva o nome de uma pessoa, e qualquer um poderia escrevê-la à mão. O
//! arquivo que a trouxer entra sem ela, e quem importa é avisado.

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::arquivo_de_maquina::{self, PROBLEMAS_MAXIMO, cortar, ler_arquivo_de_maquina};
use crate::maquina_no_perfil::{ErroAoSalvar, arquivo_da_maquina};
use crate::perfil::{ErroPerfil, Perfil, VERSAO_FORMATO_PERFIL};

/// O valor do campo `tipo`: diz que o JSON é um arquivo de perfil.
pub const TIPO_DO_ARQUIVO: &str = "axiordos_perfil";
/// A versão que este programa escreve, e a maior que ele lê.
pub const VERSAO_DO_ARQUIVO: u64 = 1;
/// Maior arquivo aceito, em bytes: o mesmo do `.axmaq` (1 MB).
pub const TAMANHO_MAXIMO: usize = crate::arquivo_de_maquina::TAMANHO_MAXIMO;
/// Maior nome de perfil, de sistema de códigos e de ficha, em caracteres.
pub const NOME_MAXIMO: usize = 80;

/// Um perfil lido de um arquivo, já conferido, e o que dizer dele.
#[derive(Clone, Debug, PartialEq)]
pub struct PerfilDoArquivo {
    /// Sem a marca de teste (ver o módulo).
    pub perfil: Perfil,
    /// O arquivo trazia uma marca de teste, que não entrou.
    pub tinha_marca: bool,
    /// O que o autoteste da máquina não soube julgar.
    pub avisos_da_maquina: Vec<String>,
}

/// Por que o arquivo de perfil não é aceito.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroDoArquivoDePerfil {
    /// Maior que [`TAMANHO_MAXIMO`].
    MuitoGrande,
    /// O JSON está estragado ou incompleto. O texto cita o arquivo, então sai sem controle e cortado.
    Json(String),
    /// É um arquivo de máquina (`.axmaq`), não de perfil.
    DeMaquina,
    /// O `tipo` não é o de um arquivo de perfil.
    OutroTipo,
    /// Feito por um programa mais novo: a versão se olha antes do resto.
    VersaoMaisNova,
    /// A `versao` ou a `versao_formato` falta ou não é um número a partir de 1.
    VersaoInvalida,
    /// O perfil não vale (`Perfil::validar` ou os limites). Os [`PROBLEMAS_MAXIMO`] primeiros e a conta
    /// dos outros.
    Problemas {
        primeiros: Vec<ErroPerfil>,
        outros: usize,
    },
    /// A máquina do perfil não passou no autoteste.
    Maquina(String),
}

impl fmt::Display for ErroDoArquivoDePerfil {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDoArquivoDePerfil::MuitoGrande => {
                write!(f, "o arquivo tem mais de 1 MB: não é um arquivo de perfil")
            }
            ErroDoArquivoDePerfil::Json(motivo) => write!(
                f,
                "o arquivo de perfil está estragado ou incompleto (detalhe técnico: {motivo})"
            ),
            ErroDoArquivoDePerfil::DeMaquina => write!(
                f,
                "é um arquivo de máquina, não de perfil: use \"Importar máquina…\""
            ),
            ErroDoArquivoDePerfil::OutroTipo => {
                write!(f, "não é um arquivo de perfil do Axiordos")
            }
            ErroDoArquivoDePerfil::VersaoMaisNova => write!(
                f,
                "o arquivo de perfil foi feito por um programa mais novo: atualize o programa"
            ),
            ErroDoArquivoDePerfil::VersaoInvalida => write!(
                f,
                "a versão do arquivo de perfil não é um número a partir de 1"
            ),
            ErroDoArquivoDePerfil::Problemas { primeiros, outros } => {
                let mut partes: Vec<String> = primeiros.iter().map(ToString::to_string).collect();
                if *outros > 0 {
                    partes.push(format!("e mais {outros}"));
                }
                write!(
                    f,
                    "o perfil do arquivo tem problemas: {}",
                    partes.join("; ")
                )
            }
            ErroDoArquivoDePerfil::Maquina(motivo) => write!(
                f,
                "a máquina do perfil não passou no teste do programa: {motivo}"
            ),
        }
    }
}

impl std::error::Error for ErroDoArquivoDePerfil {}

/// O motivo de um JSON ruim: troca cada caractere de controle por espaço (o texto vem do arquivo) e corta
/// em [`arquivo_de_maquina::MOTIVO_DO_JSON_MAXIMO`] caracteres. Todo `Json` passa por aqui.
fn motivo_do_json(motivo: &str) -> ErroDoArquivoDePerfil {
    let limpo: String = motivo
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    ErroDoArquivoDePerfil::Json(cortar(&limpo))
}

/// O erro de `Perfil::de_json`: tira o prefixo e o fim ` at line …`. O último ` at line ` é o da posição
/// no arquivo; um texto citado pode trazer a mesma frase antes dele.
fn motivo_do_perfil(erro: String) -> ErroDoArquivoDePerfil {
    let sem_prefixo = erro
        .strip_prefix("JSON inválido: ")
        .unwrap_or(erro.as_str());
    let motivo = match sem_prefixo.rfind(" at line ") {
        Some(i) => &sem_prefixo[..i],
        None => sem_prefixo,
    };
    motivo_do_json(motivo)
}

/// Só o começo do arquivo: um de versão mais nova pode ter campos que este programa não conhece, e a
/// resposta certa é "atualize", não "campo desconhecido".
#[derive(Deserialize)]
struct Cabecalho {
    #[serde(default)]
    tipo: Value,
    #[serde(default)]
    versao: Value,
}

/// O envelope inteiro. O `perfil` fica como `Value` até a versão do perfil ser olhada. `tipo` e `versao`
/// já foram olhados em [`Cabecalho`]: aqui estão para o envelope recusar campo a mais.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    #[serde(rename = "tipo")]
    _tipo: String,
    #[serde(rename = "versao")]
    _versao: u64,
    perfil: Value,
}

/// O envelope como é escrito, na ordem dos campos. `perfil` é a referência, para manter a ordem do
/// [`Perfil`] (um `Value` embaralharia).
#[derive(Serialize)]
struct EnvelopeDeEscrita<'a> {
    tipo: &'static str,
    versao: u64,
    perfil: &'a Perfil,
}

/// Lê, valida e testa um arquivo de perfil. Só devolve um perfil que passou em tudo (ver o módulo).
pub fn ler_arquivo_de_perfil(bytes: &[u8]) -> Result<PerfilDoArquivo, ErroDoArquivoDePerfil> {
    if bytes.len() > TAMANHO_MAXIMO {
        return Err(ErroDoArquivoDePerfil::MuitoGrande);
    }
    // Alguns editores do Windows põem a marca de ordem de bytes no começo.
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let cabecalho: Cabecalho =
        serde_json::from_slice(bytes).map_err(|e| motivo_do_json(&e.to_string()))?;
    match cabecalho.tipo.as_str() {
        Some(tipo) if tipo == TIPO_DO_ARQUIVO => {}
        Some(tipo) if tipo == arquivo_de_maquina::TIPO_DO_ARQUIVO => {
            return Err(ErroDoArquivoDePerfil::DeMaquina);
        }
        _ => return Err(ErroDoArquivoDePerfil::OutroTipo),
    }
    match cabecalho.versao.as_u64() {
        None | Some(0) => return Err(ErroDoArquivoDePerfil::VersaoInvalida),
        Some(versao) if versao > VERSAO_DO_ARQUIVO => {
            return Err(ErroDoArquivoDePerfil::VersaoMaisNova);
        }
        Some(_) => {}
    }
    let envelope: Envelope =
        serde_json::from_slice(bytes).map_err(|e| motivo_do_json(&e.to_string()))?;
    let mut valor = envelope.perfil;
    if !valor.is_object() {
        return Err(motivo_do_json("o campo `perfil` não é um objeto JSON"));
    }
    match valor.get("versao_formato").and_then(Value::as_u64) {
        Some(versao) if versao >= 1 => {
            if versao > u64::from(VERSAO_FORMATO_PERFIL) {
                return Err(ErroDoArquivoDePerfil::VersaoMaisNova);
            }
        }
        _ => return Err(ErroDoArquivoDePerfil::VersaoInvalida),
    }
    // A marca sai antes de o perfil ser lido: ela tem três campos obrigatórios, e uma marca estragada
    // recusaria o arquivo inteiro. `null` é o mesmo que não ter marca.
    let tinha_marca = match valor
        .as_object_mut()
        .and_then(|o| o.remove("situacao_do_teste"))
    {
        Some(marca) => !marca.is_null(),
        None => false,
    };
    let mut perfil = Perfil::de_json(&valor.to_string()).map_err(motivo_do_perfil)?;
    perfil.identificacao.nome = perfil.identificacao.nome.trim().to_owned();
    perfil.versao_formato = perfil.versao_necessaria();
    // Os limites do arquivo de fora entram aqui (parte A-2).

    let problemas = perfil.validar();
    if !problemas.is_empty() {
        let outros = problemas.len().saturating_sub(PROBLEMAS_MAXIMO);
        let primeiros = problemas
            .into_iter()
            .take(PROBLEMAS_MAXIMO)
            .collect::<Vec<_>>();
        return Err(ErroDoArquivoDePerfil::Problemas { primeiros, outros });
    }

    // Sem `corte` ou sem `gcode` não há G-code a testar: vale só a validação acima.
    let mut avisos_da_maquina = Vec::new();
    let com_teste = perfil
        .maquina
        .as_ref()
        .is_some_and(|m| m.corte.is_some() && m.gcode.is_some());
    if com_teste {
        let texto = arquivo_da_maquina(&perfil).map_err(|e| match e {
            ErroAoSalvar::NaoSeriaAceito(erro) => ErroDoArquivoDePerfil::Maquina(erro.to_string()),
            outro => ErroDoArquivoDePerfil::Maquina(outro.to_string()),
        })?;
        let lido = ler_arquivo_de_maquina(texto.as_bytes())
            .map_err(|e| ErroDoArquivoDePerfil::Maquina(e.to_string()))?;
        avisos_da_maquina = lido.avisos;
    }

    Ok(PerfilDoArquivo {
        perfil,
        tinha_marca,
        avisos_da_maquina,
    })
}

/// O perfil em arquivo (UTF-8), sem a marca de teste. Só devolve o texto que [`ler_arquivo_de_perfil`]
/// leria de volta: o que não passaria na leitura não é gravado.
pub fn arquivo_do_perfil(perfil: &Perfil) -> Result<String, ErroDoArquivoDePerfil> {
    let mut gravado = perfil.clone();
    gravado.situacao_do_teste = None;
    gravado.versao_formato = gravado.versao_necessaria();
    let texto = serde_json::to_string_pretty(&EnvelopeDeEscrita {
        tipo: TIPO_DO_ARQUIVO,
        versao: VERSAO_DO_ARQUIVO,
        perfil: &gravado,
    })
    .map_err(|e| motivo_do_json(&e.to_string()))?;
    ler_arquivo_de_perfil(texto.as_bytes())?;
    Ok(texto)
}
