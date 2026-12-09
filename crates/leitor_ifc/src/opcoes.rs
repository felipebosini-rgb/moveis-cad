//! Limites e escolhas da leitura. Os padrões são os do produto (ver `docs/leitor-ifc-etapa0.md`).

use std::time::Duration;

/// Tamanho máximo do arquivo em disco: 1 GiB.
pub const TAMANHO_MAXIMO_ARQUIVO: u64 = 1024 * 1024 * 1024;
/// Tamanho máximo do conteúdo descompactado de um `.ifczip`: 1 GiB.
pub const TAMANHO_MAXIMO_DESCOMPACTADO: u64 = 1024 * 1024 * 1024;
/// Tempo máximo da leitura depois que o arquivo está na memória.
pub const TEMPO_MAXIMO: Duration = Duration::from_secs(120);
/// Leituras ao mesmo tempo no processo (contando as que ficaram soltas depois de um tempo esgotado).
pub const LEITURAS_SIMULTANEAS_MAXIMAS: usize = 1;
/// Máximo de entidades (registros `#n=...`) num modelo: 20 milhões.
pub const ENTIDADES_MAXIMAS: usize = 20_000_000;
/// Máximo de níveis de referência encadeada (nosso limite, além dos da biblioteca).
pub const PROFUNDIDADE_MAXIMA_REFERENCIAS: u32 = 64;
/// Triângulos de um objeto: 2 milhões.
pub const TRIANGULOS_MAXIMOS_POR_OBJETO: u64 = 2_000_000;
/// Triângulos do modelo inteiro: 50 milhões.
pub const TRIANGULOS_MAXIMOS_TOTAL: u64 = 50_000_000;
/// Aviso de memória estimada: 1,5 GiB.
pub const MEMORIA_AVISO: u64 = 1536 * 1024 * 1024;
/// Razão máxima entre o descompactado e o compactado de um `.ifczip`: 1000:1.
pub const RAZAO_COMPRESSAO_MAXIMA: u64 = 1000;

/// Opções de leitura. O [`Default`] traz os limites do produto.
#[derive(Debug, Clone, PartialEq)]
pub struct Opcoes {
    /// Tamanho máximo do arquivo, em bytes, conferido antes de ler o conteúdo.
    pub tamanho_maximo_arquivo: u64,
    /// Tamanho máximo do conteúdo descompactado de um `.ifczip`, em bytes. Vale para o tamanho
    /// **declarado** (conferido antes de descompactar) e para o **real** (conferido a cada bloco).
    pub tamanho_maximo_descompactado: u64,
    /// Tempo máximo da leitura **depois que o arquivo está na memória**: passou disso, o chamador
    /// recebe [`Erro::TempoEsgotado`] e a thread para no próximo ponto de consulta. O tempo de
    /// ler o disco (`ler_arquivo`) não entra aqui.
    pub tempo_maximo: Duration,
    /// Quantas leituras podem estar ativas ao mesmo tempo no processo (padrão 1).
    pub leituras_simultaneas_maximas: usize,
    /// Máximo de entidades, contadas pelo escaneamento rápido, antes de decodificar qualquer uma.
    pub entidades_maximas: usize,
    /// Máximo de níveis de referência encadeada (`#1` -> `#2` -> ...), conferido antes da geometria.
    pub profundidade_maxima_referencias: u32,
    /// Triângulos de um objeto. Conferido depois de cada objeto da geometria (o objeto já foi
    /// montado quando a conta é feita).
    pub triangulos_maximos_por_objeto: u64,
    /// Triângulos do modelo inteiro, conferidos a cada objeto: passou disso, a geometria para.
    pub triangulos_maximos_total: u64,
    /// Gera a malha de cada elemento de construção (a etapa 0 mede com e sem).
    pub gerar_geometria: bool,
    /// Memória estimada acima da qual o relatório ganha um aviso.
    pub memoria_aviso: u64,
    /// Razão máxima de compressão do `.ifczip` (ver [`RAZAO_COMPRESSAO_MAXIMA`]).
    pub razao_compressao_maxima: u64,
}

impl Default for Opcoes {
    fn default() -> Self {
        Self {
            tamanho_maximo_arquivo: TAMANHO_MAXIMO_ARQUIVO,
            tamanho_maximo_descompactado: TAMANHO_MAXIMO_DESCOMPACTADO,
            tempo_maximo: TEMPO_MAXIMO,
            leituras_simultaneas_maximas: LEITURAS_SIMULTANEAS_MAXIMAS,
            entidades_maximas: ENTIDADES_MAXIMAS,
            profundidade_maxima_referencias: PROFUNDIDADE_MAXIMA_REFERENCIAS,
            triangulos_maximos_por_objeto: TRIANGULOS_MAXIMOS_POR_OBJETO,
            triangulos_maximos_total: TRIANGULOS_MAXIMOS_TOTAL,
            gerar_geometria: false,
            memoria_aviso: MEMORIA_AVISO,
            razao_compressao_maxima: RAZAO_COMPRESSAO_MAXIMA,
        }
    }
}
