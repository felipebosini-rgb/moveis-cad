//! Limites e escolhas da leitura.

use std::time::Duration;

/// Tamanho máximo do arquivo em disco: 500 MB (base 1024).
pub const TAMANHO_MAXIMO_ARQUIVO: u64 = 500 * 1024 * 1024;
/// Total máximo descomprimido numa leitura: 2 GB (base 1024).
pub const TOTAL_DESCOMPRIMIDO_MAXIMO: u64 = 2 * 1024 * 1024 * 1024;
/// Tempo máximo de leitura de um arquivo.
pub const TEMPO_MAXIMO: Duration = Duration::from_secs(30);
/// Máximo de entidades num desenho.
pub const ENTIDADES_MAXIMAS: usize = 2_000_000;

/// Opções de leitura. O [`Default`] traz os limites do produto.
#[derive(Debug, Clone, PartialEq)]
pub struct Opcoes {
    /// Tamanho máximo do arquivo, em bytes, conferido antes de ler o conteúdo.
    pub tamanho_maximo_arquivo: u64,
    /// Total máximo descomprimido numa leitura, em bytes. Também é o limite de uma seção
    /// (a `acadrust` tem 1 GB por seção por padrão, e já viu arquivo de 424 MB com seção de 1,25 GB).
    pub total_descomprimido_maximo: u64,
    /// Tempo máximo da leitura; passou disso, a leitura é interrompida e vira
    /// [`Erro::TempoEsgotado`](crate::Erro::TempoEsgotado).
    pub tempo_maximo: Duration,
    /// Máximo de entidades (espaço do modelo, folhas e blocos somados).
    pub entidades_maximas: usize,
    /// Senha, para desenhos protegidos.
    pub senha: Option<String>,
    /// Modo tolerante: tenta aproveitar o que der de um arquivo danificado (ligado por padrão).
    /// O que foi pulado aparece em [`Relatorio::avisos`](crate::Relatorio::avisos).
    pub tolerante: bool,
}

impl Default for Opcoes {
    fn default() -> Self {
        Self {
            tamanho_maximo_arquivo: TAMANHO_MAXIMO_ARQUIVO,
            total_descomprimido_maximo: TOTAL_DESCOMPRIMIDO_MAXIMO,
            tempo_maximo: TEMPO_MAXIMO,
            entidades_maximas: ENTIDADES_MAXIMAS,
            senha: None,
            tolerante: true,
        }
    }
}

impl Opcoes {
    /// Opções da `acadrust` equivalentes a estas.
    pub(crate) fn para_acadrust(&self) -> acadrust::DwgReadOptions {
        let total = usize::try_from(self.total_descomprimido_maximo).unwrap_or(usize::MAX);
        let mut opcoes = if self.tolerante {
            acadrust::DwgReadOptions::failsafe()
        } else {
            acadrust::DwgReadOptions::default()
        }
        .with_max_decompressed_bytes(total)
        .with_max_section_bytes(total)
        // Só lemos: sem os bytes originais de cada entidade (que servem para regravar o DWG sem perda), a memória cai.
        .without_roundtrip_data();
        if let Some(senha) = &self.senha {
            opcoes = opcoes.with_password(senha.clone());
        }
        opcoes
    }
}
