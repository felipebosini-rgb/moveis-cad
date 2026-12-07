//! O carimbo da empresa (etapa 6D, parte 2): o bloco importado de um DXF que as pranchas **novas**
//! passam a usar, guardado na configuração do usuário (fora do projeto).
//!
//! O pacote `editor` só conhece **bytes e texto** (o disco é do `app`, como nas tabelas de penas):
//!
//! - [`CarimboDaEmpresa::para_gravar`] dá os dois arquivos: o **DXF** do carimbo (o bloco, as
//!   dependências e as tabelas, gravado pelo gravador do `cad2d`) e o **JSON** (nome do bloco,
//!   casamento de cada etiqueta, tamanho e SHA-256 do DXF);
//! - [`CarimboDaEmpresa::ler`] faz o caminho inverso, e **recusa** o par que não confere (o DXF não
//!   é o que o JSON descreve, o bloco sumiu, o número de campos mudou): quem chama avisa e cai no
//!   carimbo padrão.
//!
//! O carimbo guardado é o que **já foi aplicado** ([`PacoteDoCarimbo::com_destinos`]): as etiquetas
//! dos campos automáticos já estão reescritas (`PROJETO`, `CLIENTE`...) e as livres têm a etiqueta
//! de origem. O casamento vai no JSON mesmo assim: um campo que a pessoa deixou "à mão" cuja
//! etiqueta é um apelido (`OBRA`) voltaria a casar sozinho se só o DXF fosse lido.
//!
//! Dois arquivos, não um: o DXF é ANSI_1252 e o JSON é UTF-8; juntar os dois pediria codificar o
//! DXF em texto (base 64) sem ganho. O SHA-256 no JSON detecta o par pela metade (gravação que parou
//! entre um arquivo e outro); o `app` grava o DXF primeiro e o JSON por último.

use std::fmt;

use cad2d::dxf::gravar_dxf;
use cad2d::prancha::{ErroDoCarimbo, OpcoesDaImportacao, importar_carimbo_dxf};
// A tela (`app`) não depende do `cad2d`: os tipos da importação chegam por aqui.
pub use cad2d::prancha::{
    CampoImportado, CandidatoDeCarimbo, CarimboImportado, DestinoDoCampo, OrigemDoCandidato,
    PacoteDoCarimbo,
};
use modelo::CampoAutomatico;
use serde::{Deserialize, Serialize};

use crate::recurso_arquivo::hash_sha256;

/// A versão do JSON do carimbo da empresa.
pub const VERSAO_DO_ARQUIVO: u32 = 1;
/// Teto do JSON lido (o de verdade tem uns 2 KB).
pub const MAX_BYTES_DO_JSON: usize = 1024 * 1024;
/// O marcador do campo "preenchido à mão" no JSON.
const A_MAO: &str = "@mao";

/// Lê o DXF que a pessoa escolheu e devolve os carimbos que ele oferece (blocos com atributos, ou o
/// arquivo de WBLOCK), com o casamento sugerido de cada etiqueta. `nome_do_arquivo` (com ou sem
/// pasta e extensão) dá o nome do bloco do WBLOCK. A recusa vem em português, pronta para a tela.
///
/// # Erros
///
/// Arquivo grande demais, binário, truncado ou sem nenhum carimbo aproveitável (ver
/// [`importar_carimbo_dxf`]).
pub fn importar_do_dxf(
    bytes: &[u8],
    nome_do_arquivo: Option<&str>,
) -> Result<CarimboImportado, String> {
    importar_carimbo_dxf(
        bytes,
        &OpcoesDaImportacao {
            nome_do_arquivo: nome_do_arquivo.map(str::to_owned),
            ..OpcoesDaImportacao::default()
        },
    )
    .map_err(|e| e.to_string())
}

/// O carimbo da empresa: o pacote (já com as etiquetas reescritas) e o casamento de cada campo.
#[derive(Clone, Debug, PartialEq)]
pub struct CarimboDaEmpresa {
    pacote: PacoteDoCarimbo,
    destinos: Vec<DestinoDoCampo>,
}

/// Os dois arquivos do carimbo da empresa, prontos para o `app` gravar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArquivosDoCarimbo {
    /// O JSON (UTF-8).
    pub json: String,
    /// O DXF (ANSI_1252, o do gravador do `cad2d`).
    pub dxf: Vec<u8>,
}

/// Por que o carimbo da empresa não pôde ser guardado ou lido.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroDoCarimboDaEmpresa {
    /// O pacote ou os destinos não servem (ver [`ErroDoCarimbo`]).
    Carimbo(ErroDoCarimbo),
    /// O DXF não pôde ser gravado.
    Gravacao(String),
    /// O JSON não é um JSON do carimbo (estragado, de outra versão, grande demais).
    Json(String),
    /// O DXF não é o que o JSON descreve (outro arquivo, pela metade).
    DxfNaoConfere,
    /// O bloco do JSON não está no DXF.
    BlocoNaoAchado(String),
    /// O número de campos do bloco não é o dos destinos do JSON.
    CamposNaoConferem { no_json: usize, no_bloco: usize },
}

impl fmt::Display for ErroDoCarimboDaEmpresa {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Carimbo(e) => write!(f, "{e}"),
            Self::Gravacao(m) => write!(f, "Não deu para gerar o DXF do carimbo: {m}"),
            Self::Json(m) => write!(f, "o arquivo do carimbo não é válido ({m})"),
            Self::DxfNaoConfere => write!(
                f,
                "o DXF do carimbo não é o que o arquivo de configuração descreve"
            ),
            Self::BlocoNaoAchado(n) => write!(f, "o bloco «{n}» não está no DXF do carimbo"),
            Self::CamposNaoConferem { no_json, no_bloco } => write!(
                f,
                "o carimbo tem {no_bloco} campos e a configuração, {no_json}"
            ),
        }
    }
}

impl std::error::Error for ErroDoCarimboDaEmpresa {}

impl From<ErroDoCarimbo> for ErroDoCarimboDaEmpresa {
    fn from(e: ErroDoCarimbo) -> Self {
        Self::Carimbo(e)
    }
}

#[derive(Serialize, Deserialize)]
struct Json {
    formato: u32,
    /// O nome do bloco do carimbo no DXF.
    bloco: String,
    /// Um por definição de atributo, na ordem do bloco: a etiqueta do campo automático ou `@mao`.
    destinos: Vec<String>,
    /// Bytes e SHA-256 do DXF que vai ao lado.
    bytes_do_dxf: usize,
    sha256_do_dxf: String,
}

fn texto_do_destino(d: DestinoDoCampo) -> String {
    match d {
        DestinoDoCampo::Automatico(c) => c.etiqueta().to_owned(),
        DestinoDoCampo::AMao => A_MAO.to_owned(),
    }
}

fn destino_do_texto(t: &str) -> Option<DestinoDoCampo> {
    if t == A_MAO {
        Some(DestinoDoCampo::AMao)
    } else {
        CampoAutomatico::da_etiqueta(t).map(DestinoDoCampo::Automatico)
    }
}

impl CarimboDaEmpresa {
    /// Guarda o `pacote` importado com o casamento `destinos` (um por definição de atributo, na ordem
    /// do bloco): as etiquetas são reescritas já aqui ([`PacoteDoCarimbo::com_destinos`]).
    ///
    /// # Erros
    ///
    /// `destinos` que não conferem com os atributos do bloco.
    pub fn novo(
        pacote: &PacoteDoCarimbo,
        destinos: &[DestinoDoCampo],
    ) -> Result<Self, ErroDoCarimboDaEmpresa> {
        Ok(CarimboDaEmpresa {
            pacote: pacote.com_destinos(destinos)?,
            destinos: destinos.to_vec(),
        })
    }

    /// O pacote com as etiquetas já reescritas (o que se aplica a uma prancha nova).
    pub fn pacote(&self) -> &PacoteDoCarimbo {
        &self.pacote
    }

    /// O casamento de cada campo, na ordem do bloco.
    pub fn destinos(&self) -> &[DestinoDoCampo] {
        &self.destinos
    }

    /// O nome do bloco do carimbo.
    pub fn nome(&self) -> &str {
        self.pacote.nome()
    }

    /// Os dois arquivos para gravar.
    ///
    /// # Erros
    ///
    /// O gravador de DXF recusa o documento (número que não é finito...).
    pub fn para_gravar(&self) -> Result<ArquivosDoCarimbo, ErroDoCarimboDaEmpresa> {
        let g = gravar_dxf(&self.pacote.em_documento())
            .map_err(|e| ErroDoCarimboDaEmpresa::Gravacao(e.to_string()))?;
        let json = Json {
            formato: VERSAO_DO_ARQUIVO,
            bloco: self.nome().to_owned(),
            destinos: self
                .destinos
                .iter()
                .copied()
                .map(texto_do_destino)
                .collect(),
            bytes_do_dxf: g.bytes.len(),
            sha256_do_dxf: hash_sha256(&g.bytes),
        };
        let json = serde_json::to_string_pretty(&json)
            .map_err(|e| ErroDoCarimboDaEmpresa::Json(e.to_string()))?;
        Ok(ArquivosDoCarimbo { json, dxf: g.bytes })
    }

    /// Lê o par de arquivos (ver o módulo).
    ///
    /// # Erros
    ///
    /// JSON estragado, de outra versão ou grande demais; DXF que não confere com o JSON ou que o
    /// leitor recusa; bloco que não está no DXF; destinos que não conferem com os campos.
    pub fn ler(json: &str, dxf: &[u8]) -> Result<Self, ErroDoCarimboDaEmpresa> {
        if json.len() > MAX_BYTES_DO_JSON {
            return Err(ErroDoCarimboDaEmpresa::Json("grande demais".to_owned()));
        }
        let j: Json =
            serde_json::from_str(json).map_err(|e| ErroDoCarimboDaEmpresa::Json(e.to_string()))?;
        if j.formato != VERSAO_DO_ARQUIVO {
            return Err(ErroDoCarimboDaEmpresa::Json(format!(
                "versão {} que este programa não conhece",
                j.formato
            )));
        }
        if dxf.len() != j.bytes_do_dxf || hash_sha256(dxf) != j.sha256_do_dxf {
            return Err(ErroDoCarimboDaEmpresa::DxfNaoConfere);
        }
        let destinos: Vec<DestinoDoCampo> = j
            .destinos
            .iter()
            .map(|t| destino_do_texto(t))
            .collect::<Option<_>>()
            .ok_or_else(|| ErroDoCarimboDaEmpresa::Json("destino de campo desconhecido".into()))?;
        // Só o bloco do JSON, pelo nome: o carimbo não pode sumir por causa da ordem nem do teto de
        // candidatos (um carimbo com dezenas de blocos aninhados com atributo).
        let importado = importar_carimbo_dxf(
            dxf,
            &OpcoesDaImportacao {
                so_o_bloco: Some(j.bloco.clone()),
                ..OpcoesDaImportacao::default()
            },
        )
        .map_err(|e| match e {
            ErroDoCarimbo::SemCarimbo(_) => ErroDoCarimboDaEmpresa::BlocoNaoAchado(j.bloco.clone()),
            outro => outro.into(),
        })?;
        let candidato = importado
            .candidatos
            .into_iter()
            .find(|c| c.pacote.nome() == j.bloco)
            .ok_or_else(|| ErroDoCarimboDaEmpresa::BlocoNaoAchado(j.bloco.clone()))?;
        if candidato.campos.len() != destinos.len() {
            return Err(ErroDoCarimboDaEmpresa::CamposNaoConferem {
                no_json: destinos.len(),
                no_bloco: candidato.campos.len(),
            });
        }
        // As etiquetas já estão reescritas no DXF; reaplicar o casamento é idempotente.
        CarimboDaEmpresa::novo(&candidato.pacote, &destinos)
    }
}
