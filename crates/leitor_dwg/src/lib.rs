//! Leitor de DWG somente leitura (etapa 0): abre arquivos .dwg com a biblioteca `acadrust`,
//! embrulhada com limites, tempo máximo e proteção contra panic, e mede o que ela entrega.
//!
//! Como a leitura é protegida:
//!
//! 1. O arquivo é lido **inteiro** para um `Vec<u8>` (nunca `mmap`), depois de conferir que é um
//!    arquivo comum (não pasta nem FIFO) e o tamanho pelos metadados contra
//!    [`Opcoes::tamanho_maximo_arquivo`]. A leitura do disco acontece na thread de quem chamou e
//!    **não entra** no [`Opcoes::tempo_maximo`].
//! 2. Os primeiros bytes são conferidos por [`versao::conferir_assinatura`] antes de chamar a
//!    `acadrust`: arquivo que não é DWG ou versão desconhecida nem chega a ela.
//! 3. A `acadrust` roda numa thread própria (pilha de 64 MB), dentro de `catch_unwind`. Um
//!    panic vira [`Erro::Danificado`] com o texto técnico guardado em
//!    [`Erro::detalhe_tecnico`]; o processo segue. Isto vale **só para panic**: falta de memória e
//!    estouro de pilha abortam o processo e não são pegos por `catch_unwind` (ver "Memória").
//! 4. Quem chamou espera com `recv_timeout`; passado [`Opcoes::tempo_maximo`], devolve
//!    [`Erro::TempoEsgotado`] e **cancela de verdade** a leitura (ver "Cancelamento").
//! 5. Depois de ler, confere o limite de entidades e monta o [`Relatorio`].
//!
//! # Cancelamento
//!
//! A `acadrust` não tem um sinalizador de cancelamento. O `read_visiting` só deixa filtrar
//! entidades (não devolve `Break`) e o `read_sharded` só para com erro do próprio callback,
//! que roda depois de cada lote já decodificado. O que existe é o callback de progresso
//! (`set_progress_callback`), chamado a cada fase e a cada lote de 2048 registros na segunda
//! passada, fora dos `catch_unwind` por registro. Aqui o callback consulta um `AtomicBool` e,
//! cancelado, **sai por `resume_unwind`** (que não passa pelo panic hook, então não imprime
//! nada); o `catch_unwind` externo da `acadrust` o transforma em erro e a thread termina.
//!
//! Limite: o cancelamento só é visto entre lotes. A descompressão das seções, o mapa de
//! objetos (antes da segunda passada) e o laço de vértices do achado 1 não consultam o
//! callback: **não terminam em tempo linear no tamanho do arquivo** (um arquivo de 62 KB
//! estragado segurou a thread por cerca de 3 s e chegou a 1,78 GB de memória, fora do limite
//! de descompressão). Depois de um [`Erro::TempoEsgotado`] a thread **continua viva** até o
//! próximo ponto de consulta, sem prender o chamador.
//!
//! # Memória e leituras soltas
//!
//! Como a thread solta pode segurar gigabytes, um contador global de leituras ativas
//! ([`leituras_em_andamento`]) limita quantas existem ao mesmo tempo: com a conta cheia
//! ([`Opcoes::leituras_simultaneas_maximas`], padrão 1), `ler_bytes` e `ler_arquivo` devolvem
//! [`Erro::Ocupado`] em vez de abrir mais uma. O contador sobe antes de criar a thread e desce
//! quando a thread de leitura termina (num guarda que roda no `Drop`, dentro dela), inclusive
//! as soltas depois do tempo esgotado. **Falta de memória e estouro de pilha não são pegos por
//! `catch_unwind`**: abortam o processo inteiro. O limite de descompressão só cobre os buffers das
//! seções, não as estruturas que a montagem dos registros aloca; o que protege o processo, até a
//! `acadrust` ser corrigida, é o `tempo_maximo` junto com o limite de leituras simultâneas.
//!
//! # Panic
//!
//! Nenhum panic hook é instalado ou trocado: o padrão apenas imprime e deixa o `catch_unwind`
//! agir. Isto exige `panic = "unwind"` (o padrão do Cargo); com `panic = "abort"` a crate não
//! compila.
//!
//! # Gravação (prova)
//!
//! O módulo [`gravacao`] leva o desenho 2D do `cad2d` até um DWG pela ponte DXF, para a prova de que
//! nada se perde além do que `docs/gravar-dwg-prova.md` lista. É só para prova: sem `catch_unwind`,
//! sem tempo máximo e sem gravação atômica (isso é a etapa G1), e nenhuma tela o chama.

#![forbid(unsafe_code)]

#[cfg(panic = "abort")]
compile_error!(
    "leitor_dwg precisa de panic = \"unwind\": a proteção contra panic da leitura usa catch_unwind"
);

pub mod comparacao;
pub mod conversao;
pub mod erro;
pub mod gravacao;
pub mod opcoes;
pub mod relatorio;
pub mod versao;

use std::io::{Cursor, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Instant;

use acadrust::notification::NotificationType;
use acadrust::{CadDocument, DwgReader, DxfError, ReadOutcome};

pub use conversao::{Conversao, converter, converter_com_versao};
pub use erro::Erro;
pub use opcoes::Opcoes;
pub use relatorio::Relatorio;

/// Pilha da thread de leitura: a decodificação da `acadrust` é recursiva em alguns objetos.
const PILHA_THREAD: usize = 64 * 1024 * 1024;

/// Um desenho lido e o relatório do que a leitura encontrou.
pub struct Leitura {
    /// O documento, no modelo da `acadrust` (etapa 0: ainda não é o modelo do programa).
    pub documento: CadDocument,
    /// Contagens, avisos e tempos.
    pub relatorio: Relatorio,
}

// `Debug` à mão: o `CadDocument` despeja centenas de KB (tabelas, classes, variáveis).
impl std::fmt::Debug for Leitura {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Leitura")
            .field("documento", &"CadDocument { .. }")
            .field("relatorio", &self.relatorio)
            .finish()
    }
}

/// Lê um arquivo .dwg do disco.
///
/// Recusa o que não é arquivo comum (pasta, FIFO...) antes de abrir, confere o tamanho pelos
/// metadados contra o limite, lê no máximo `limite + 1` bytes e exige que o que foi lido tenha
/// o tamanho dos metadados ([`Erro::ArquivoMudou`] se não tiver); depois segue como
/// [`ler_bytes`]. O [`Relatorio::tempo_disco`] fica preenchido. A leitura do disco acontece na
/// thread de quem chamou: **não entra no [`Opcoes::tempo_maximo`]** e não pode ser cancelada
/// (num disco de rede lento, ler 500 MB pode demorar).
pub fn ler_arquivo(caminho: impl AsRef<Path>, opcoes: &Opcoes) -> Result<Leitura, Erro> {
    let inicio = Instant::now();
    let caminho = caminho.as_ref();
    let nao_abriu = |e: std::io::Error| Erro::NaoAbriu { tipo: e.kind() };
    // Antes do `open`: abrir um FIFO bloquearia para sempre.
    if !std::fs::metadata(caminho).map_err(nao_abriu)?.is_file() {
        return Err(Erro::NaoEArquivo);
    }
    // Com a conta de leituras cheia não adianta gastar disco: a leitura seguinte seria recusada.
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
    // `take(limite + 1)`: protege a memória mesmo que o arquivo cresça (ou que os metadados
    // mintam, como em alguns sistemas de arquivos virtuais); o que passar do limite é recusado.
    (&mut arquivo)
        .take(limite.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(nao_abriu)?;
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

/// Leituras da `acadrust` ativas agora no processo: as que o chamador ainda espera e as que ele
/// abandonou por [`Erro::TempoEsgotado`], mas cuja thread ainda não terminou. Quando chega a
/// [`Opcoes::leituras_simultaneas_maximas`], novas leituras devolvem [`Erro::Ocupado`].
pub fn leituras_em_andamento() -> usize {
    LEITURAS_ATIVAS.load(Ordering::SeqCst)
}

/// Contador global (um por processo: a memória que as leituras soltas seguram também é do processo).
static LEITURAS_ATIVAS: AtomicUsize = AtomicUsize::new(0);

/// Uma vaga no contador. Vive dentro da thread de leitura e devolve a vaga no `Drop`, qualquer
/// que seja o jeito de a thread acabar (resultado, erro, panic).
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

/// Lê um desenho DWG que já está na memória (aceita `Vec<u8>`, sem cópia, ou `&[u8]`).
pub fn ler_bytes(bytes: impl Into<Vec<u8>>, opcoes: &Opcoes) -> Result<Leitura, Erro> {
    ler_com(bytes.into(), opcoes, Box::new(leitor_acadrust))
}

/// Função que faz a leitura de verdade. Recebe os bytes, as opções da `acadrust` e a bandeira
/// de cancelamento; existe como tipo para os testes poderem injetar um leitor que dá panic ou
/// que demora.
type LeitorInterno = Box<
    dyn FnOnce(Vec<u8>, acadrust::DwgReadOptions, Arc<AtomicBool>) -> Result<ReadOutcome, DxfError>
        + Send
        + 'static,
>;

/// Marcador do cancelamento (carga do `resume_unwind`).
struct Cancelado;

/// O leitor real: `DwgReader` sobre os bytes, com o callback de progresso que cancela.
fn leitor_acadrust(
    bytes: Vec<u8>,
    opcoes: acadrust::DwgReadOptions,
    cancelar: Arc<AtomicBool>,
) -> Result<ReadOutcome, DxfError> {
    let mut leitor = DwgReader::from_stream_with_options(Cursor::new(bytes), opcoes);
    leitor.set_progress_callback(Arc::new(move |_| {
        if cancelar.load(Ordering::Relaxed) {
            // `resume_unwind` não chama o panic hook: cancelar não imprime nada.
            std::panic::resume_unwind(Box::new(Cancelado));
        }
    }));
    leitor.read_with_stats()
}

/// O que a thread devolve: a leitura pronta, ou o erro já traduzido.
type Resultado = Result<Leitura, Erro>;

fn ler_com(bytes: Vec<u8>, opcoes: &Opcoes, leitor: LeitorInterno) -> Resultado {
    if bytes.len() as u64 > opcoes.tamanho_maximo_arquivo {
        return Err(Erro::ArquivoGrande {
            tamanho: bytes.len() as u64,
            limite: opcoes.tamanho_maximo_arquivo,
        });
    }
    let codigo = versao::conferir_assinatura(&bytes)?;
    let tamanho_arquivo = bytes.len() as u64;
    let opcoes_acadrust = opcoes.para_acadrust();
    let senha_informada = opcoes.senha.is_some();
    let limite_entidades = opcoes.entidades_maximas;
    let limite_conteudo = opcoes.total_descomprimido_maximo;

    // A vaga é reservada aqui e entregue à thread, que a devolve ao terminar (se a thread não
    // puder ser criada, a vaga some junto com a função e é devolvida também).
    let vaga = Vaga::reservar(opcoes.leituras_simultaneas_maximas)?;

    let cancelar = Arc::new(AtomicBool::new(false));
    let cancelar_thread = Arc::clone(&cancelar);
    let (envio, recebimento) = mpsc::channel::<Resultado>();
    let inicio = Instant::now();

    let thread = std::thread::Builder::new()
        .name("leitor_dwg".to_string())
        .stack_size(PILHA_THREAD)
        .spawn(move || {
            let vaga = vaga;
            let resultado = catch_unwind(AssertUnwindSafe(|| {
                let saida = leitor(bytes, opcoes_acadrust, cancelar_thread)
                    .map_err(|e| traduzir_erro(&e, senha_informada, limite_conteudo))?;
                montar_leitura(
                    saida,
                    codigo,
                    tamanho_arquivo,
                    limite_entidades,
                    inicio,
                    senha_informada,
                    limite_conteudo,
                )
            }))
            .unwrap_or_else(|carga| {
                Err(Erro::danificado(format!(
                    "panic na leitura: {}",
                    texto_do_panic(carga.as_ref())
                )))
            });
            // A vaga é devolvida ANTES de entregar o resultado: quem recebe o resultado e já lê de
            // novo não pode esbarrar na própria thread, que ainda estaria saindo.
            drop(vaga);
            // O chamador pode ter desistido (tempo esgotado): sem receptor, o resultado some.
            let _ = envio.send(resultado);
        });
    // Resultado na mão: a thread já está saindo, e o `join` espera só esse fim. Soltar a alça nessa hora
    // podia derrubar o processo no Linux: o `pthread_detach` da glibc lê a memória da thread depois de
    // marcá-la solta, e outra thread que termina junto pode já ter devolvido essa memória ao sistema.
    // No tempo esgotado não há `join`: a alça é solta antes do sinal de cancelar, com a thread ainda
    // trabalhando (em geral), e o chamador segue em frente; a thread solta termina quando o cancelamento for
    // visto (pode demorar: ver "Cancelamento"); até lá ela ocupa uma vaga em `leituras_em_andamento`.
    let thread = match thread {
        Ok(thread) => thread,
        Err(e) => {
            return Err(Erro::danificado(format!(
                "não foi possível criar a thread de leitura: {e}"
            )));
        }
    };

    match recebimento.recv_timeout(opcoes.tempo_maximo) {
        Ok(resultado) => {
            let _ = thread.join();
            resultado
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            drop(thread);
            cancelar.store(true, Ordering::Relaxed);
            Err(Erro::TempoEsgotado {
                limite: opcoes.tempo_maximo,
            })
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            let _ = thread.join();
            Err(Erro::danificado(
                "a thread de leitura terminou sem devolver resultado",
            ))
        }
    }
}

/// Conta, confere o limite de entidades e monta o relatório. Roda dentro da thread, então o
/// tempo da contagem também entra no tempo máximo.
fn montar_leitura(
    saida: ReadOutcome,
    codigo: &'static str,
    tamanho_arquivo: u64,
    limite_entidades: usize,
    inicio: Instant,
    senha_informada: bool,
    limite_conteudo: u64,
) -> Resultado {
    let ReadOutcome { document, stats } = saida;
    // No modo tolerante, a `acadrust` não devolve erro quando nem o cabeçalho ou a lista de
    // objetos foi lida: devolve um documento vazio e deixa o motivo nos avisos. Para quem usa
    // o leitor isso é "não abriu", não "desenho vazio".
    if !stats.has_usable_drawing_data() {
        // Procura a causa conhecida (senha, orçamento) em TODAS as notificações de erro: a primeira
        // nem sempre é a que explica. Sem causa conhecida, vale a primeira, como "danificado".
        let mensagens: Vec<&str> = document
            .notifications
            .iter()
            .filter(|n| n.notification_type == NotificationType::Error)
            .map(|n| n.message.as_str())
            .collect();
        let conhecido = mensagens
            .iter()
            .map(|m| traduzir_mensagem(m, senha_informada, limite_conteudo))
            .find(|e| !matches!(e, Erro::Danificado { .. }));
        return Err(conhecido.unwrap_or_else(|| {
            Erro::danificado(
                mensagens
                    .first()
                    .copied()
                    .unwrap_or("nenhum registro do desenho pôde ser lido"),
            )
        }));
    }
    // Atenção: a conferência vem depois da leitura. A memória das entidades já foi gasta; o
    // limite protege o que vem a seguir (conversão, desenho), não a própria leitura.
    let quantidade = document.entities().count();
    if quantidade > limite_entidades {
        return Err(Erro::EntidadesDemais {
            quantidade,
            limite: limite_entidades,
        });
    }
    let mut relatorio = Relatorio {
        versao_codigo: codigo.to_string(),
        versao_nome: versao::nome_da_versao(codigo)
            .unwrap_or_default()
            .to_string(),
        tamanho_arquivo,
        ..Relatorio::default()
    };
    relatorio::contar(&document, &mut relatorio);
    relatorio::copiar_avisos(&document, &stats, &mut relatorio);
    relatorio.tempo_leitura = inicio.elapsed();
    Ok(Leitura {
        documento: document,
        relatorio,
    })
}

/// Texto de um panic capturado (`&str` ou `String`; qualquer outra carga vira texto fixo).
fn texto_do_panic(carga: &(dyn std::any::Any + Send)) -> String {
    carga
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| carga.downcast_ref::<&str>().map(|s| (*s).to_string()))
        .unwrap_or_else(|| "panic sem texto".to_string())
}

/// Traduz um erro da `acadrust` para o nosso.
///
/// A `acadrust` só distingue "senha" pelo texto da mensagem (variante `Decryption`), e o
/// estouro do total descomprimido pelo texto "decompressed bytes"; por isso a comparação por
/// texto aqui, em inglês. Se a biblioteca mudar as mensagens (a versão está fixada em `=0.6.9`)
/// esses casos caem em [`Erro::Danificado`], nunca em silêncio.
fn traduzir_erro(erro: &DxfError, senha_informada: bool, limite_conteudo: u64) -> Erro {
    if let DxfError::UnsupportedVersion(codigo) = erro {
        return Erro::VersaoNaoSuportada {
            codigo: codigo.trim().trim_matches('"').to_string(),
            mais_nova: false,
        };
    }
    traduzir_mensagem(&erro.to_string(), senha_informada, limite_conteudo)
}

/// Como [`traduzir_erro`], a partir do texto da mensagem (que também é o que o modo tolerante
/// deixa nos avisos quando desiste de ler o cabeçalho).
fn traduzir_mensagem(mensagem: &str, senha_informada: bool, limite_conteudo: u64) -> Erro {
    if mensagem.contains("provide a password") {
        Erro::SenhaNecessaria
    } else if mensagem.contains("Invalid password")
        || (mensagem.contains("Decryption error") && senha_informada)
    {
        Erro::SenhaIncorreta
    } else if mensagem.contains("decompressed bytes but only") {
        Erro::ConteudoGrande {
            limite: limite_conteudo,
        }
    } else {
        Erro::danificado(mensagem)
    }
}

/// Peças para os testes de `tests/` injetarem leitores que dão panic ou demoram. Não faz
/// parte da API: pode mudar sem aviso.
#[doc(hidden)]
pub mod interno_para_testes {
    use super::*;

    /// Lê como [`ler_bytes`], mas com um leitor injetado no lugar da `acadrust`.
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

    /// Leitor que dá panic com uma carga que não é texto.
    pub fn leitor_com_panic_sem_texto() -> Leitor {
        Leitor(Box::new(|_, _, _| std::panic::panic_any(42u8)))
    }

    /// Leitor lento: espera `duracao` em passos de 5 ms. Se `respeita_cancelamento`, sai assim
    /// que o chamador desiste. Ao terminar (de qualquer jeito) liga `terminou`.
    pub fn leitor_lento(
        duracao: std::time::Duration,
        respeita_cancelamento: bool,
        terminou: Arc<AtomicBool>,
    ) -> Leitor {
        Leitor(Box::new(move |_, _, cancelar| {
            let inicio = Instant::now();
            while inicio.elapsed() < duracao {
                if respeita_cancelamento && cancelar.load(Ordering::Relaxed) {
                    terminou.store(true, Ordering::SeqCst);
                    return Err(DxfError::Custom("cancelado".into()));
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            terminou.store(true, Ordering::SeqCst);
            Err(DxfError::Custom("leitor lento terminou".into()))
        }))
    }

    /// Leitor que dá erro na hora, mas cuja thread ainda leva `demora` para sair: um valor `thread_local`
    /// espera no `Drop` e só então liga `saiu`. Serve para provar que a leitura espera a thread acabar.
    pub fn leitor_de_saida_lenta(demora: std::time::Duration, saiu: Arc<AtomicBool>) -> Leitor {
        struct NaSaida(std::time::Duration, Arc<AtomicBool>);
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
            Err(DxfError::Custom("leitor de saída lenta".into()))
        }))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn traduz_senha_e_limite() {
        let necessaria =
            DxfError::Decryption("Drawing is password protected; please provide a password".into());
        assert_eq!(traduzir_erro(&necessaria, false, 7), Erro::SenhaNecessaria);
        let errada = DxfError::Decryption("Invalid password for encrypted DWG drawing".into());
        assert_eq!(traduzir_erro(&errada, true, 7), Erro::SenhaIncorreta);
        let outra = DxfError::Decryption(
            "Section 'x' is encrypted but no decryption key is available".into(),
        );
        assert_eq!(traduzir_erro(&outra, true, 7), Erro::SenhaIncorreta);
        let grande = DxfError::InvalidFormat(
            "AC18 section map needs 9 decompressed bytes but only 1 of the 2-byte budget remains"
                .into(),
        );
        assert_eq!(
            traduzir_erro(&grande, false, 7),
            Erro::ConteudoGrande { limite: 7 }
        );
        let versao = DxfError::UnsupportedVersion("AC1099".into());
        assert!(
            matches!(traduzir_erro(&versao, false, 7), Erro::VersaoNaoSuportada { codigo, .. } if codigo == "AC1099")
        );
        let comum = DxfError::Parse("qualquer".into());
        assert!(matches!(
            traduzir_erro(&comum, false, 7),
            Erro::Danificado { .. }
        ));
    }
}

/// Um desenho DWG aberto e convertido para o documento do CAD 2D.
#[derive(Debug, Clone, PartialEq)]
pub struct Desenho {
    /// O desenho, no documento do CAD 2D.
    pub documento: modelo::Documento2D,
    /// Avisos da leitura (da biblioteca) e da conversão, em português, sem repetição. A
    /// mensagem pode citar nomes que estão no desenho: é para a tela do dono do arquivo.
    pub avisos: Vec<String>,
    /// Contagens e tempos da leitura.
    pub relatorio: Relatorio,
}

/// Lê um arquivo .dwg do disco (leitura protegida, ver [`ler_arquivo`]) e o converte para o
/// documento do CAD 2D.
pub fn ler_desenho_arquivo(caminho: impl AsRef<Path>, opcoes: &Opcoes) -> Result<Desenho, Erro> {
    converter_leitura(ler_arquivo(caminho, opcoes)?)
}

/// Lê um desenho DWG da memória (leitura protegida, ver [`ler_bytes`]) e o converte para o
/// documento do CAD 2D.
pub fn ler_desenho_bytes(bytes: impl Into<Vec<u8>>, opcoes: &Opcoes) -> Result<Desenho, Erro> {
    converter_leitura(ler_bytes(bytes, opcoes)?)
}

/// Converte uma leitura pronta. A conversão roda dentro de `catch_unwind`: um panic inesperado
/// vira [`Erro::Danificado`] em vez de derrubar o programa.
pub fn converter_leitura(leitura: Leitura) -> Result<Desenho, Erro> {
    let Leitura {
        documento,
        relatorio,
    } = leitura;
    let versao = relatorio.versao_codigo.clone();
    let convertido = catch_unwind(AssertUnwindSafe(|| {
        converter_com_versao(&documento, &versao)
    }))
    .map_err(|causa| Erro::danificado(format!("conversão: {}", texto_do_panic(causa.as_ref()))))?;
    let mut avisos: Vec<String> = Vec::new();
    let por_tipo = relatorio.avisos_por_tipo();
    if !por_tipo.is_empty() || relatorio.avisos_omitidos > 0 {
        let resumo = por_tipo
            .iter()
            .map(|(tipo, quantidade)| format!("{}: {quantidade}", tipo.nome()))
            .collect::<Vec<_>>()
            .join(", ");
        avisos.push(format!(
            "A leitura do DWG registrou avisos da biblioteca ({resumo}); os detalhes estão no \
             relatório da leitura."
        ));
    }
    avisos.extend(convertido.avisos);
    Ok(Desenho {
        documento: convertido.documento,
        avisos,
        relatorio,
    })
}
