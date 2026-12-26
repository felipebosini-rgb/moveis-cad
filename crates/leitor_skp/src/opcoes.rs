//! Limites e escolhas da leitura.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// Tamanho máximo do arquivo em disco: 256 MB (base 1024). Não sobe sem subir também o limite do
/// `.axarq` (`arquivo::Limites::max_entrada`, 256 MB por recurso), que vale para a versão limpa: o
/// projeto não guarda o .skp (só nome, tamanho e SHA-256), mas o limite segue igual ao do `.axarq`;
/// subir é decisão separada, depois de baixar o pico de memória. O teste em
/// `crates/editor/tests/limite_do_skp.rs` amarra os dois limites: quem
/// subir um sobe o outro. Três arquivos reais de 161 a 229 MB ficam abaixo dele (ver
/// `docs/leitor-skp-achados.md`). A partir de 32 MiB a leitura vai uma peça por vez, e o
/// pico de memória ainda cresce com o conteúdo descomprimido: esse pico (1,1 a 2,4 GB na
/// importação completa, medido no Linux) é a pendência que fica para baixar.
pub const TAMANHO_MAXIMO_ARQUIVO: u64 = 256 * 1024 * 1024;
/// Tempo máximo de leitura de um arquivo (depois que ele está na memória).
pub const TEMPO_MAXIMO: Duration = Duration::from_secs(30);
/// Leituras ao mesmo tempo no processo, contando as que o chamador já abandonou por tempo esgotado
/// mas cujas threads ainda não terminaram (ver [`leituras_em_andamento`](crate::leituras_em_andamento)).
pub const LEITURAS_SIMULTANEAS_MAXIMAS: usize = 1;
/// Pilha da thread de leitura. A OpenSKP monta a hierarquia de grupos e componentes com recursão.
/// É o mesmo valor do `leitor_dwg`; **não foi medido** a profundidade real que a OpenSKP usa nos
/// arquivos (ver `docs/leitor-skp-achados.md`).
pub const PILHA_THREAD: usize = 64 * 1024 * 1024;
/// Triângulos nas definições (cada geometria contada uma vez). Igual ao `max_triangulos_lidos`
/// do importador, para o erro sair daqui com texto claro e não de dentro do importador.
pub const TRIANGULOS_MAXIMOS: u64 = 4_000_000;
/// Instâncias (nós da hierarquia, sem a raiz). Igual ao `max_nos` do importador.
pub const INSTANCIAS_MAXIMAS: u64 = 100_000;
/// Definições de geometria (malhas de definição de componente ou grupo).
pub const DEFINICOES_MAXIMAS: u64 = 100_000;
/// Texturas embutidas no arquivo.
pub const TEXTURAS_MAXIMAS: u64 = 1_000;
/// Bytes somados de todas as texturas embutidas: 512 MB (base 1024).
pub const BYTES_TEXTURAS_MAXIMOS: u64 = 512 * 1024 * 1024;
/// Bytes descomprimidos somados de todas as entradas de um arquivo VFF (o ZIP interno), conferidos
/// pelos tamanhos **declarados** antes de a OpenSKP descomprimir qualquer coisa: 1 GB (base 1024).
/// Ele barra a bomba de descompressão e vale só para VFF (SketchUp 2021 ou mais novo): o clássico
/// (até 2020) não passa por esta conta, e nenhum clássico grande foi medido. Três arquivos reais de
/// 161 a 229 MB declaram de 460 MB a 761 MB, abaixo do limite (ver `docs/leitor-skp-achados.md`). A
/// razão de até 1000:1 que a OpenSKP aceita faz um arquivo pequeno declarar 1 GB; essa recusa é a
/// proteção contra a bomba. No limite, o pico de memória projetado na importação completa é de
/// uns 4 GB lido em peças e 5 GB lido inteiro (4 e 5 vezes o declarado), e ele cresce com o conteúdo descomprimido.
pub const BYTES_DESCOMPRIMIDOS_MAXIMOS: u64 = 1024 * 1024 * 1024;

/// Opções de leitura. O [`Default`] traz os limites do produto.
#[derive(Debug, Clone)]
pub struct Opcoes {
    /// Tamanho máximo do arquivo, em bytes, conferido antes de ler o conteúdo.
    pub tamanho_maximo_arquivo: u64,
    /// Tempo máximo da leitura **depois que o arquivo está na memória**: passou disso, o chamador
    /// recebe [`Erro::TempoEsgotado`](crate::Erro::TempoEsgotado) e a thread para no próximo ponto de
    /// consulta (ver a documentação do crate). Até lá a thread continua viva e conta em
    /// [`leituras_em_andamento`](crate::leituras_em_andamento). O tempo de ler o arquivo do disco
    /// (`ler_arquivo`) **não entra** neste limite.
    ///
    /// `Duration::MAX` quer dizer sem prazo: a espera vai até a thread terminar (o cancelamento
    /// continua valendo). `Duration::ZERO` esgota de imediato.
    pub tempo_maximo: Duration,
    /// Quantas leituras podem estar ativas ao mesmo tempo no processo (padrão 1). Com a conta cheia,
    /// `ler_bytes` e `ler_arquivo` devolvem [`Erro::Ocupado`](crate::Erro::Ocupado). Zero recusa toda
    /// leitura com `Ocupado`.
    pub leituras_simultaneas_maximas: usize,
    /// Tamanho da pilha da thread de leitura, em bytes. Não há mínimo imposto: um valor pequeno
    /// demais faz a OpenSKP estourar a pilha, e estouro de pilha **aborta o processo** (não é panic,
    /// então a proteção não pega). Use valores de pelo menos alguns MB.
    pub tamanho_pilha: usize,
    /// Triângulos nas definições, depois da leitura.
    pub triangulos_maximos: u64,
    /// Instâncias (nós da hierarquia). A montagem confere este limite a cada 500 instâncias e
    /// interrompe a leitura ao passar dele (ver [`Erro::LimiteDuranteLeitura`](crate::Erro::LimiteDuranteLeitura));
    /// a conferência final, depois da leitura, é a exata.
    pub instancias_maximas: u64,
    /// Definições de geometria, depois da leitura.
    pub definicoes_maximas: u64,
    /// Texturas embutidas, depois da leitura.
    pub texturas_maximas: u64,
    /// Bytes somados das texturas embutidas, depois da leitura.
    pub bytes_texturas_maximos: u64,
    /// Bytes descomprimidos somados das entradas do ZIP de um VFF, conferidos pelos tamanhos
    /// declarados **antes** da leitura. Arquivos clássicos não têm ZIP e não passam por esta conta.
    pub bytes_descomprimidos_maximos: u64,
    /// Sinal de cancelamento, dado por quem chama. Quando fica `true`, a espera do chamador devolve
    /// [`Erro::Cancelado`](crate::Erro::Cancelado) em até uns 25 ms e a thread para no próximo ponto de
    /// consulta, como no tempo esgotado.
    pub cancelamento: Option<Arc<AtomicBool>>,
}

impl Default for Opcoes {
    fn default() -> Self {
        Self {
            tamanho_maximo_arquivo: TAMANHO_MAXIMO_ARQUIVO,
            tempo_maximo: TEMPO_MAXIMO,
            leituras_simultaneas_maximas: LEITURAS_SIMULTANEAS_MAXIMAS,
            tamanho_pilha: PILHA_THREAD,
            triangulos_maximos: TRIANGULOS_MAXIMOS,
            instancias_maximas: INSTANCIAS_MAXIMAS,
            definicoes_maximas: DEFINICOES_MAXIMAS,
            texturas_maximas: TEXTURAS_MAXIMAS,
            bytes_texturas_maximos: BYTES_TEXTURAS_MAXIMOS,
            bytes_descomprimidos_maximos: BYTES_DESCOMPRIMIDOS_MAXIMOS,
            cancelamento: None,
        }
    }
}
