//! Leitor de IFC somente leitura (etapa 0): abre um modelo IFC (STEP `.ifc` ou `.ifczip`) com a
//! biblioteca `ifc-lite`, embrulhada com limites, tempo máximo e proteção contra panic, e mede o
//! que ela entrega. Não altera o modelo nem o programa: não há escrita, nem conversão para os
//! tipos do programa (isso é a etapa 1).
//!
//! Como a leitura é protegida (mesma receita do `leitor_dwg`):
//!
//! 1. O arquivo é lido **inteiro** para a memória (nunca `mmap`), depois de conferir que é um
//!    arquivo comum (não pasta nem FIFO) e o tamanho pelos metadados contra
//!    [`Opcoes::tamanho_maximo_arquivo`]. A leitura do disco não entra no tempo máximo.
//! 2. Uma thread própria (pilha de 64 MB, nome `leitor_ifc`) faz o resto dentro de `catch_unwind`:
//!    reconhece o formato, descompacta o `.ifczip` (com limites), escaneia os registros e confere
//!    os limites de entidades e de profundidade de referências, e só então gera as malhas
//!    (se [`Opcoes::gerar_geometria`]), cada objeto com os seus tetos (um objeto que passa de um
//!    teto vira falha dele no relatório, e o arquivo segue).
//! 3. Um panic vira [`Erro::Danificado`] com o texto guardado em [`Erro::detalhe_tecnico`].
//! 4. Quem chama espera com `recv_timeout`; passado [`Opcoes::tempo_maximo`], recebe
//!    [`Erro::TempoEsgotado`] e a thread é cancelada no próximo ponto de consulta.
//!
//! Cancelamento: o pedido (por tempo esgotado ou por desistência) vale para as etapas nossas
//! (contagem, por lote de entidades, por elemento da geometria) e para a conta de recursos do
//! elemento que está sendo montado (`ExecutionAccount`, da `ifc-lite-geometry`). A conta é
//! consultada pela própria biblioteca nos pontos de parada dela (cada reserva de memória ou de
//! trabalho), então a montagem de um elemento também para, sem esperar o elemento terminar.
//!
//! O que o cancelamento **não** alcança: o recorte de um elemento com vazios
//! (`process_element_with_voids_parts`) não passa pela conta. Um elemento com muitas aberturas
//! segue até acabar, e por isso há o teto de aberturas por elemento
//! ([`Opcoes::aberturas_maximas_por_hospedeiro`], 256): com esse teto, o pior recorte medido leva
//! ~1 s, e a vaga volta nesse atraso depois do tempo esgotado (`tests/cancelamento_aberturas.rs`).
//! Enquanto a thread vive ela ocupa uma vaga em [`leituras_em_andamento`].
//!
//! Falta de memória e estouro de pilha abortam o processo e não são pegos por `catch_unwind`.

#![forbid(unsafe_code)]

// No alvo wasm32 o Rust usa `panic = "abort"` e o `catch_unwind` não desfaz isso: o guarda só vale fora dele.
#[cfg(all(panic = "abort", not(target_family = "wasm")))]
compile_error!(
    "leitor_ifc precisa de panic = \"unwind\": a proteção contra panic da leitura usa catch_unwind"
);

pub mod conversao;
pub mod erro;
pub mod opcoes;
pub mod relatorio;

mod escaneio;
mod formato;
mod geometria;
mod ifczip;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::time::{Duration, Instant};

use ifc_lite_core::{EntityDecoder, scan_report_events, set_report_sink};
use ifc_lite_geometry::resource::ExecutionAccount;

/// Diagnósticos de varredura da biblioteca (`[ifc-lite] ...`) não vão para o erro padrão: a
/// biblioteca os emite por registro estragado, e um arquivo ruim geraria dezenas de milhares de
/// linhas. Eles são só contados (o relatório diz quantos saíram na leitura).
fn descartar_diagnosticos(_mensagem: &str) {}

/// Instala o destino dos diagnósticos uma vez no processo (a biblioteca aceita um só).
pub(crate) fn instalar_destino_de_diagnosticos() {
    static UMA_VEZ: std::sync::Once = std::sync::Once::new();
    UMA_VEZ.call_once(|| {
        set_report_sink(descartar_diagnosticos);
    });
}

pub use conversao::{
    AvisoIfc, Comparacao, Contagem, Conversao, DEGRAU_GRANDE_MM, ErroAplicacao, MarcaDoGiro,
    MotivoReferencia, ObjetoAConferir, OpcoesConversao, OpcoesDoRevit, ParedeSimplificada,
    PeitorilSimplificado, PendenteDeReferencia, PontaDaParede, QUEDA_GRANDE_MM, ReferenciaLida,
    RelatorioConversao, ResumoAplicacao, SuspeitaDoRevit, TipoObjeto, converter, converter_arquivo,
    converter_bytes,
};
pub use erro::{Erro, Limite};
pub use geometria::MalhaLida;
pub use opcoes::Opcoes;
pub use relatorio::{Caixa, Esquema, Relatorio, ResumoZip};

/// Pilha da thread de leitura.
const PILHA_THREAD: usize = 64 * 1024 * 1024;

/// Um modelo lido, o relatório e as malhas (vazias sem geometria).
#[derive(Clone)]
pub struct Leitura {
    /// O texto STEP já validado (o `.ifc`, já descompactado). Compartilhado, sem cópia.
    pub texto: Arc<Vec<u8>>,
    /// Contagens, esquema, unidade, tempos, falhas e avisos.
    pub relatorio: Relatorio,
    /// Malhas dos elementos de construção, em mm (só com [`Opcoes::gerar_geometria`]).
    pub malhas: Vec<MalhaLida>,
}

// `Debug` à mão: o texto do modelo pode ter centenas de MB.
impl std::fmt::Debug for Leitura {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Leitura")
            .field("texto", &format_args!("{} bytes", self.texto.len()))
            .field("relatorio", &self.relatorio)
            .field("malhas", &self.malhas.len())
            .finish()
    }
}

/// Pedido de cancelamento de uma leitura. A thread de leitura consulta [`Cancelamento::cancelado`]
/// entre as etapas nossas. Enquanto um elemento da geometria é montado, a conta dele fica ligada
/// aqui: [`Cancelamento::cancelar`] também a cancela, e a biblioteca para no próximo ponto de
/// consulta dela (cada reserva de memória ou de trabalho).
#[derive(Default)]
pub(crate) struct Cancelamento {
    sinal: AtomicBool,
    conta: Mutex<Option<ExecutionAccount>>,
}

impl Cancelamento {
    /// Pede o cancelamento. Vale de qualquer thread: a flag e a conta ligada são compartilhadas.
    pub(crate) fn cancelar(&self) {
        self.sinal.store(true, Ordering::SeqCst);
        if let Some(conta) = self.trava().as_ref() {
            conta.cancel();
        }
    }

    pub(crate) fn cancelado(&self) -> bool {
        self.sinal.load(Ordering::SeqCst)
    }

    /// Liga a conta do elemento que está sendo montado. Se o cancelamento já foi pedido, a conta
    /// nasce cancelada (a trava garante que não há janela entre a conferência e a ligação).
    pub(crate) fn ligar_conta(&self, conta: ExecutionAccount) {
        let mut ligada = self.trava();
        if self.cancelado() {
            conta.cancel();
        }
        *ligada = Some(conta);
    }

    pub(crate) fn desligar_conta(&self) {
        *self.trava() = None;
    }

    fn trava(&self) -> MutexGuard<'_, Option<ExecutionAccount>> {
        self.conta.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Controle de uma leitura: o cancelamento (pedido pelo chamador ao desistir) e o prazo.
pub(crate) struct Controle<'a> {
    pub(crate) cancelamento: &'a Cancelamento,
    /// `None` quando o prazo não cabe no relógio (tempo máximo muito grande): sem prazo.
    pub(crate) prazo: Option<Instant>,
    pub(crate) limite: Duration,
}

impl Controle<'_> {
    /// `Err(TempoEsgotado)` se a leitura foi cancelada ou passou do prazo.
    pub(crate) fn conferir(&self) -> Result<(), Erro> {
        let passou = self.prazo.is_some_and(|prazo| Instant::now() > prazo);
        if passou || self.cancelamento.cancelado() {
            Err(self.tempo_esgotado())
        } else {
            Ok(())
        }
    }

    pub(crate) fn tempo_esgotado(&self) -> Erro {
        Erro::TempoEsgotado {
            limite: self.limite,
        }
    }
}

/// Lê um modelo IFC do disco (`.ifc` ou `.ifczip`).
///
/// Recusa o que não é arquivo comum antes de abrir, confere o tamanho pelos metadados, lê no
/// máximo `limite + 1` bytes e exige que o que foi lido tenha o tamanho dos metadados
/// ([`Erro::ArquivoMudou`] se não tiver). A leitura do disco acontece na thread de quem chama e
/// **não entra** no [`Opcoes::tempo_maximo`].
pub fn ler_arquivo(caminho: impl AsRef<Path>, opcoes: &Opcoes) -> Result<Leitura, Erro> {
    let inicio = Instant::now();
    let caminho = caminho.as_ref();
    let nao_abriu = |e: std::io::Error| Erro::NaoAbriu { tipo: e.kind() };
    // Antes do `open`: abrir um FIFO bloquearia para sempre.
    if !std::fs::metadata(caminho).map_err(nao_abriu)?.is_file() {
        return Err(Erro::NaoEArquivo);
    }
    if leituras_em_andamento() >= opcoes.leituras_simultaneas_maximas {
        return Err(Erro::Ocupado);
    }
    let mut arquivo = std::fs::File::open(caminho).map_err(nao_abriu)?;
    let metadados = arquivo.metadata().map_err(nao_abriu)?;
    if !metadados.is_file() {
        return Err(Erro::NaoEArquivo);
    }
    let tamanho = metadados.len();
    let limite = opcoes.tamanho_maximo_arquivo;
    if tamanho > limite {
        return Err(Erro::ArquivoGrande { tamanho, limite });
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(usize::try_from(tamanho.min(limite)).unwrap_or(usize::MAX))
        .map_err(|_| Erro::ArquivoGrande { tamanho, limite })?;
    // `take(limite + 1)`: protege a memória mesmo que o arquivo cresça.
    let mut limitado = std::io::Read::take(&mut arquivo, limite.saturating_add(1));
    std::io::Read::read_to_end(&mut limitado, &mut bytes).map_err(nao_abriu)?;
    let lidos = bytes.len() as u64;
    if lidos > limite {
        return Err(Erro::ArquivoGrande {
            tamanho: lidos,
            limite,
        });
    }
    if lidos != tamanho {
        return Err(Erro::ArquivoMudou);
    }
    let tempo_disco = inicio.elapsed();
    let mut leitura = ler_bytes(bytes, opcoes)?;
    leitura.relatorio.tempo_disco = Some(tempo_disco);
    Ok(leitura)
}

/// Lê um modelo IFC que já está na memória (`.ifc` STEP ou `.ifczip`), com a leitura protegida.
pub fn ler_bytes(bytes: impl Into<Vec<u8>>, opcoes: &Opcoes) -> Result<Leitura, Erro> {
    ler_com(bytes.into(), opcoes, Box::new(leitor_real))
}

/// Leituras da biblioteca ativas agora no processo: as que o chamador ainda espera e as que ele
/// abandonou por [`Erro::TempoEsgotado`], mas cuja thread ainda não terminou.
pub fn leituras_em_andamento() -> usize {
    LEITURAS_ATIVAS.load(Ordering::SeqCst)
}

/// Contador global (um por processo: a memória das leituras soltas também é do processo).
static LEITURAS_ATIVAS: AtomicUsize = AtomicUsize::new(0);

/// Uma vaga no contador. Vive dentro da thread de leitura e devolve a vaga no `Drop`.
struct Vaga;

impl Vaga {
    /// Reserva uma vaga, ou `Err(Ocupado)` se já houver `maximo` leituras ativas.
    fn reservar(maximo: usize) -> Result<Self, Erro> {
        LEITURAS_ATIVAS
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |ativas| {
                (ativas < maximo).then_some(ativas + 1)
            })
            .map(|_| Self)
            .map_err(|_| Erro::Ocupado)
    }
}

impl Drop for Vaga {
    fn drop(&mut self) {
        LEITURAS_ATIVAS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Função que faz a leitura de verdade. Existe como tipo para os testes injetarem um leitor que
/// dá panic ou que demora.
type LeitorInterno =
    Box<dyn FnOnce(Vec<u8>, Opcoes, Arc<Cancelamento>) -> Result<Leitura, Erro> + Send + 'static>;

/// Resultado da leitura dentro da thread.
type Resultado = Result<Leitura, Erro>;

fn ler_com(bytes: Vec<u8>, opcoes: &Opcoes, leitor: LeitorInterno) -> Resultado {
    if bytes.len() as u64 > opcoes.tamanho_maximo_arquivo {
        return Err(Erro::ArquivoGrande {
            tamanho: bytes.len() as u64,
            limite: opcoes.tamanho_maximo_arquivo,
        });
    }
    let opcoes_thread = opcoes.clone();
    executar_protegido(
        "leitura",
        opcoes.leituras_simultaneas_maximas,
        opcoes.tempo_maximo,
        Box::new(move |cancelamento| leitor(bytes, opcoes_thread, cancelamento)),
    )
}

/// Roda `tarefa` numa thread própria, com a mesma proteção da leitura: uma vaga do contador
/// global (ou `Err(Ocupado)`), `catch_unwind` (panic vira `Danificado` com o texto guardado), e
/// tempo máximo (passado ele, o chamador recebe `TempoEsgotado` e o `Cancelamento` é pedido, para
/// a tarefa parar no próximo ponto de consulta). A conversão de [`conversao`] usa esta mesma
/// função, então leitura e conversão dividem a vaga.
pub(crate) fn executar_protegido<T: Send + 'static>(
    rotulo: &'static str,
    leituras_simultaneas_maximas: usize,
    tempo_maximo: Duration,
    tarefa: Box<dyn FnOnce(Arc<Cancelamento>) -> Result<T, Erro> + Send + 'static>,
) -> Result<T, Erro> {
    // A vaga é reservada aqui e entregue à thread, que a devolve ao terminar.
    let vaga = Vaga::reservar(leituras_simultaneas_maximas)?;

    let cancelamento = Arc::new(Cancelamento::default());
    let cancelamento_thread = Arc::clone(&cancelamento);
    let (envio, recebimento) = mpsc::channel::<Result<T, Erro>>();

    let thread = std::thread::Builder::new()
        .name("leitor_ifc".to_string())
        .stack_size(PILHA_THREAD)
        .spawn(move || {
            let vaga = vaga;
            let resultado = catch_unwind(AssertUnwindSafe(|| tarefa(cancelamento_thread)))
                .unwrap_or_else(|carga| {
                    Err(Erro::danificado(format!(
                        "panic na {rotulo}: {}",
                        texto_do_panic(carga.as_ref())
                    )))
                });
            // A vaga é devolvida ANTES de entregar o resultado.
            drop(vaga);
            // O chamador pode ter desistido (tempo esgotado): sem receptor, o resultado some.
            let _ = envio.send(resultado);
        });
    // Resultado na mão: a thread já está saindo, e o `join` espera só esse fim. Soltar a alça nessa hora
    // podia derrubar o processo no Linux: o `pthread_detach` da glibc lê a memória da thread depois de
    // marcá-la solta, e outra thread que termina junto pode já ter devolvido essa memória ao sistema.
    // No tempo esgotado não há `join`: a alça é solta antes do sinal de cancelar, com a thread ainda
    // trabalhando (em geral), e o chamador segue em frente; a thread solta é cancelada no próximo ponto de
    // consulta.
    let thread = match thread {
        Ok(thread) => thread,
        Err(e) => {
            return Err(Erro::danificado(format!(
                "não foi possível criar a thread de {rotulo}: {e}"
            )));
        }
    };

    match recebimento.recv_timeout(tempo_maximo) {
        Ok(resultado) => {
            let _ = thread.join();
            resultado
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            drop(thread);
            cancelamento.cancelar();
            Err(Erro::TempoEsgotado {
                limite: tempo_maximo,
            })
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            let _ = thread.join();
            Err(Erro::danificado(format!(
                "a thread de {rotulo} terminou sem devolver resultado"
            )))
        }
    }
}

/// A leitura de verdade (roda na thread de leitura, com a vaga e o `catch_unwind` de fora).
fn leitor_real(bytes: Vec<u8>, opcoes: Opcoes, cancelamento: Arc<Cancelamento>) -> Resultado {
    instalar_destino_de_diagnosticos();
    let inicio = Instant::now();
    let diagnosticos_antes = scan_report_events();
    let controle = Controle {
        cancelamento: &cancelamento,
        prazo: inicio.checked_add(opcoes.tempo_maximo),
        limite: opcoes.tempo_maximo,
    };
    let tamanho_arquivo = bytes.len() as u64;
    let mut tempo_descompactar = Duration::ZERO;
    let (texto, zip) = match formato::detectar(&bytes) {
        formato::Formato::Step => (bytes, None),
        formato::Formato::Zip => {
            let t = Instant::now();
            let descompactado = ifczip::descompactar(&bytes, &opcoes, &controle)?;
            tempo_descompactar = t.elapsed();
            drop(bytes);
            if formato::detectar(&descompactado.texto) != formato::Formato::Step {
                return Err(Erro::NaoEIfc);
            }
            let resumo = ResumoZip {
                entradas: descompactado.entradas,
                tamanho_descompactado: descompactado.texto.len() as u64,
            };
            (descompactado.texto, Some(resumo))
        }
        formato::Formato::Json => {
            return Err(Erro::FormatoNaoSuportado {
                formato: "IFC5 (JSON)",
            });
        }
        formato::Formato::Outro => return Err(Erro::NaoEIfc),
    };
    let cabecalho = formato::ler_cabecalho(&texto)?;
    controle.conferir()?;

    let t = Instant::now();
    let escaneio = escaneio::escanear(&texto, cabecalho.clone(), &opcoes, &controle)?;
    let tempo_escanear = t.elapsed();

    let mut relatorio = Relatorio {
        esquema: cabecalho.esquema.clone(),
        origem: cabecalho.origem.clone(),
        aplicativo: geometria::aplicativo(&texto, &escaneio),
        unidade_comprimento: geometria::unidade_de_comprimento(&texto, &escaneio),
        escala_metros: EntityDecoder::new(&texto).length_unit_scale(),
        tamanho_arquivo,
        tamanho_texto: texto.len() as u64,
        zip,
        entidades_total: escaneio.registros.len(),
        elementos_construcao: escaneio.produtos_com_representacao.len(),
        profundidade_referencias: escaneio.profundidade,
        ciclos_referencias: escaneio.ciclos,
        geometria_pedida: opcoes.gerar_geometria,
        tempo_descompactar,
        tempo_escanear,
        ..Relatorio::default()
    };
    for registro in &escaneio.registros {
        *relatorio
            .entidades_por_tipo
            .entry(registro.tipo.clone())
            .or_default() += 1;
    }
    let diagnosticos = scan_report_events().saturating_sub(diagnosticos_antes);
    if diagnosticos > 0 {
        relatorio.avisos.push(format!(
            "a biblioteca registrou {diagnosticos} diagnóstico(s) de varredura (registros que não puderam ser lidos inteiros): o modelo pode estar incompleto."
        ));
    }
    if cabecalho.esquema.nome_da_biblioteca().is_none() {
        relatorio.avisos.push(match cabecalho.esquema {
            Esquema::Desconhecido => "o arquivo não declara o esquema (FILE_SCHEMA): os elementos de construção não são identificados e a geometria não é gerada.".to_string(),
            _ => format!(
                "esquema {} não é IFC2X3, IFC4 nem IFC4X3: os elementos de construção não são identificados e a geometria não é gerada.",
                cabecalho.esquema.nome()
            ),
        });
    }
    if escaneio.ciclos > 0 {
        relatorio.avisos.push(format!(
            "{} referência(s) circular(es) no modelo; a geometria segue com o que a biblioteca consegue ler.",
            escaneio.ciclos
        ));
    }

    let malhas = if opcoes.gerar_geometria {
        let t = Instant::now();
        let malhas = geometria::gerar(&texto, &escaneio, &opcoes, &controle, &mut relatorio)?;
        relatorio.tempo_geometria = t.elapsed();
        malhas
    } else {
        Vec::new()
    };

    // Memória estimada: o texto, os registros, as malhas guardadas e a maior saída de um objeto (o
    // pico transitório da montagem). É uma conta nossa, calibrada no corpus (ver `memoria_estimada`).
    relatorio.memoria_estimada = memoria_estimada(
        texto.len() as u64,
        escaneio.registros.len() as u64,
        relatorio.bytes_malhas,
        relatorio.maior_saida_de_objeto,
    );
    if relatorio.memoria_estimada > opcoes.memoria_aviso {
        relatorio.avisos.push(format!(
            "memória estimada de {} passa do aviso de {}",
            relatorio::formatar_mb(relatorio.memoria_estimada),
            relatorio::formatar_mb(opcoes.memoria_aviso)
        ));
    }
    relatorio.tempo_total = inicio.elapsed();
    Ok(Leitura {
        texto: Arc::new(texto),
        relatorio,
        malhas,
    })
}

/// Memória estimada de uma leitura, em bytes. É uma conta nossa, não a medida do processo:
///
/// - `2 × (texto + registros × 96)`: o texto do arquivo e a tabela de registros, mais o modelo que a
///   biblioteca decodifica e guarda enquanto lê. O fator 2 é medido no corpus público: o pico do
///   processo menos a linha de base (~10 MB) dividido por `texto + registros × 96` dá de 1,9 a 2,4;
/// - `bytes_malhas`: o que fica guardado nas malhas (posições, normais e índices, de verdade);
/// - `maior_saida_de_objeto`: o que a biblioteca contou de saída de um único objeto, o pico
///   transitório da montagem (zero no corpus, ~100 MB no `mapeado` de 30 itens de 20 mil).
///
/// Medido: o erro contra o pico menos a linha de base vai de -2% a +23% nos quatro arquivos do
/// corpus (ver `docs/leitor-ifc-etapa0.md`, §11).
fn memoria_estimada(texto: u64, registros: u64, bytes_malhas: u64, maior_saida: u64) -> u64 {
    texto
        .saturating_add(registros.saturating_mul(96))
        .saturating_mul(2)
        .saturating_add(bytes_malhas)
        .saturating_add(maior_saida)
}

/// Texto de um panic capturado (`&str` ou `String`; qualquer outra carga vira texto fixo).
fn texto_do_panic(carga: &(dyn std::any::Any + Send)) -> String {
    carga
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| carga.downcast_ref::<&str>().map(|s| (*s).to_string()))
        .unwrap_or_else(|| "panic sem texto".to_string())
}

/// Peças para os testes de `tests/` injetarem leitores que dão panic ou demoram. Não faz parte
/// da API: pode mudar sem aviso.
#[doc(hidden)]
pub mod interno_para_testes {
    use super::*;

    /// Lê como [`ler_bytes`], mas com um leitor injetado no lugar do real.
    pub fn ler_bytes_com_leitor(
        bytes: impl Into<Vec<u8>>,
        opcoes: &Opcoes,
        leitor: Leitor,
    ) -> Result<Leitura, Erro> {
        ler_com(bytes.into(), opcoes, leitor.0)
    }

    /// Leitor injetado.
    pub struct Leitor(LeitorInterno);

    /// Leitor que dá panic com este texto.
    pub fn leitor_com_panic(texto: &'static str) -> Leitor {
        Leitor(Box::new(move |_, _, _| panic!("{texto}")))
    }

    /// Conversão que dá panic com este texto, dentro da mesma proteção da conversão real.
    pub fn converter_com_panic(texto: &'static str) -> Result<conversao::Conversao, Erro> {
        executar_protegido(
            "conversão",
            usize::MAX,
            Duration::from_secs(60),
            Box::new(move |_| -> Result<conversao::Conversao, Erro> { panic!("{texto}") }),
        )
    }

    /// Leitor que dá panic com uma carga que não é texto.
    pub fn leitor_com_panic_sem_texto() -> Leitor {
        Leitor(Box::new(|_, _, _| std::panic::panic_any(42u8)))
    }

    /// Leitor lento: espera `duracao` em passos de 5 ms. Se `respeita_cancelamento`, sai assim
    /// que o chamador desiste. Ao terminar (de qualquer jeito) liga `terminou`.
    pub fn leitor_lento(
        duracao: Duration,
        respeita_cancelamento: bool,
        terminou: Arc<AtomicBool>,
    ) -> Leitor {
        Leitor(Box::new(move |_, _, cancelamento| {
            let inicio = Instant::now();
            while inicio.elapsed() < duracao {
                if respeita_cancelamento && cancelamento.cancelado() {
                    terminou.store(true, Ordering::SeqCst);
                    return Err(Erro::danificado("cancelado"));
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            terminou.store(true, Ordering::SeqCst);
            Err(Erro::danificado("leitor lento terminou"))
        }))
    }

    /// Leitor que dá erro na hora, mas cuja thread ainda leva `demora` para sair: um valor `thread_local`
    /// espera no `Drop` e só então liga `saiu`. Serve para provar que a leitura espera a thread acabar.
    pub fn leitor_de_saida_lenta(demora: Duration, saiu: Arc<AtomicBool>) -> Leitor {
        struct NaSaida(Duration, Arc<AtomicBool>);
        impl Drop for NaSaida {
            fn drop(&mut self) {
                std::thread::sleep(self.0);
                self.1.store(true, Ordering::SeqCst);
            }
        }
        thread_local! {
            static NA_SAIDA: std::cell::RefCell<Option<NaSaida>> = const { std::cell::RefCell::new(None) };
        }
        Leitor(Box::new(move |_, _, _| {
            NA_SAIDA.with(|v| *v.borrow_mut() = Some(NaSaida(demora, saiu)));
            Err(Erro::danificado("leitor de saída lenta"))
        }))
    }

    /// O leitor real, como o de [`ler_bytes`] (para testes que medem a leitura sem a vaga do
    /// chamador).
    pub fn leitor_real() -> Leitor {
        Leitor(Box::new(super::leitor_real))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn estimativa_usa_bytes_reais_e_o_pico_do_objeto() {
        // 2 × (texto + registros × 96) + malhas guardadas + maior saída de um objeto.
        assert_eq!(memoria_estimada(1000, 10, 0, 0), 2 * (1000 + 960));
        assert_eq!(memoria_estimada(0, 0, 84, 252), 84 + 252);
        assert_eq!(memoria_estimada(0, 0, 0, 0), 0);
    }
}
