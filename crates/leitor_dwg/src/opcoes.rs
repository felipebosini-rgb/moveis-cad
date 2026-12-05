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
/// Leituras ao mesmo tempo no processo, contando as que o chamador já abandonou por tempo esgotado
/// mas cujas threads ainda não terminaram (ver [`leituras_em_andamento`](crate::leituras_em_andamento)).
pub const LEITURAS_SIMULTANEAS_MAXIMAS: usize = 1;

/// Opções de leitura. O [`Default`] traz os limites do produto.
#[derive(Debug, Clone, PartialEq)]
pub struct Opcoes {
    /// Tamanho máximo do arquivo, em bytes, conferido antes de ler o conteúdo.
    pub tamanho_maximo_arquivo: u64,
    /// Total máximo descomprimido numa leitura, em bytes. Vale para a soma das seções e, como
    /// nenhuma seção pode passar do total, também para cada uma delas (o limite de 1 GB por seção
    /// que a `acadrust` traz por padrão não é usado, para o estouro sempre sair como
    /// [`Erro::ConteudoGrande`](crate::Erro::ConteudoGrande)). Só vale para os buffers das seções:
    /// a memória das estruturas montadas depois (achado 1 de `docs/leitor-dwg-achados.md`) não é
    /// limitada por ele.
    pub total_descomprimido_maximo: u64,
    /// Tempo máximo da leitura **depois que o arquivo está na memória**: passou disso, o chamador
    /// recebe [`Erro::TempoEsgotado`](crate::Erro::TempoEsgotado) e a leitura para no próximo ponto
    /// de consulta da biblioteca, que pode demorar (achado 4); até lá a thread continua viva e conta
    /// em [`leituras_em_andamento`](crate::leituras_em_andamento). O tempo de ler o arquivo do disco
    /// (`ler_arquivo`) **não entra** neste limite.
    pub tempo_maximo: Duration,
    /// Máximo de entidades (espaço do modelo, folhas e blocos somados).
    pub entidades_maximas: usize,
    /// Quantas leituras podem estar ativas ao mesmo tempo no processo (padrão 1), contando as
    /// threads que ficaram soltas depois de um tempo esgotado. Com a conta cheia, `ler_bytes` e
    /// `ler_arquivo` devolvem [`Erro::Ocupado`](crate::Erro::Ocupado). Cada leitura abandonada pode
    /// segurar gigabytes até terminar, por isso o padrão é 1; o valor é decidido por quem chama
    /// (um aplicativo que lê um desenho por vez deixa 1).
    pub leituras_simultaneas_maximas: usize,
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
            leituras_simultaneas_maximas: LEITURAS_SIMULTANEAS_MAXIMAS,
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
        // Sem limite por seção (o do total, abaixo, já vale para cada uma). Se o limite de seção fosse igual
        // ao total, uma seção grande seria recusada pela checagem de tamanho da seção ("size N is outside
        // the accepted range"), que não distinguimos de arquivo danificado; assim ela cai no orçamento do
        // total ("needs N decompressed bytes but only"), que vira `ConteudoGrande`. O orçamento é cobrado
        // ANTES de alocar o buffer da seção (AC15, AC18 e AC21 na 0.6.9), então nada é alocado sem passar por ele.
        .with_max_section_bytes(usize::MAX)
        // Só lemos: sem os bytes originais de cada entidade (que servem para regravar o DWG sem perda), a memória cai.
        .without_roundtrip_data();
        if let Some(senha) = &self.senha {
            opcoes = opcoes.with_password(senha.clone());
        }
        opcoes
    }
}
