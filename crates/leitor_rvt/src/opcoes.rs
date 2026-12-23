//! Limites e escolhas da leitura.

use std::time::Duration;

/// Tamanho máximo do arquivo em disco: 500 MB (base 1024).
pub const TAMANHO_MAXIMO_ARQUIVO: u64 = 500 * 1024 * 1024;
/// Conteúdo máximo de cada fluxo do arquivo, depois de descomprimido: 256 MB (base 1024).
pub const CONTEUDO_MAXIMO_POR_FLUXO: u64 = 256 * 1024 * 1024;
/// Tamanho máximo do IFC gerado: 1 GB (base 1024).
pub const IFC_MAXIMO: u64 = 1024 * 1024 * 1024;
/// Tempo máximo de leitura de um projeto, depois que o arquivo está na memória.
pub const TEMPO_MAXIMO: Duration = Duration::from_secs(180);
/// Leituras ao mesmo tempo no processo, contando as que o chamador já abandonou por tempo esgotado
/// mas cujas threads ainda não terminaram (ver [`leituras_em_andamento`](crate::leituras_em_andamento)).
pub const LEITURAS_SIMULTANEAS_MAXIMAS: usize = 1;

/// Opções de leitura. O [`Default`] traz os limites do produto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opcoes {
    /// Tamanho máximo do arquivo, em bytes, conferido antes de ler o conteúdo.
    pub tamanho_maximo_arquivo: u64,
    /// Conteúdo máximo de cada fluxo do arquivo, em bytes, depois de descomprimido. Passou disso,
    /// o fluxo não é lido e o projeto sai como [`Erro::ConteudoGrande`](crate::Erro::ConteudoGrande):
    /// nunca um modelo pela metade em silêncio.
    pub conteudo_maximo_por_fluxo: u64,
    /// Tamanho máximo do IFC gerado, em bytes.
    pub ifc_maximo: u64,
    /// Tempo máximo da leitura **depois que o arquivo está na memória**. Passou disso, o chamador
    /// recebe [`Erro::TempoEsgotado`](crate::Erro::TempoEsgotado) e a leitura é cancelada no próximo
    /// ponto de consulta da biblioteca; até lá a thread continua viva e conta em
    /// [`leituras_em_andamento`](crate::leituras_em_andamento). O tempo de ler o arquivo do disco
    /// (`ler_arquivo`) **não entra** neste limite.
    pub tempo_maximo: Duration,
    /// Quantas leituras podem estar ativas ao mesmo tempo no processo (padrão 1). Com a conta cheia,
    /// `ler_bytes` e `ler_arquivo` devolvem [`Erro::Ocupado`](crate::Erro::Ocupado). Cada leitura
    /// abandonada pode segurar memória até terminar, por isso o padrão é 1; quem chama decide o valor.
    pub leituras_simultaneas_maximas: usize,
}

impl Default for Opcoes {
    fn default() -> Self {
        Self {
            tamanho_maximo_arquivo: TAMANHO_MAXIMO_ARQUIVO,
            conteudo_maximo_por_fluxo: CONTEUDO_MAXIMO_POR_FLUXO,
            ifc_maximo: IFC_MAXIMO,
            tempo_maximo: TEMPO_MAXIMO,
            leituras_simultaneas_maximas: LEITURAS_SIMULTANEAS_MAXIMAS,
        }
    }
}
