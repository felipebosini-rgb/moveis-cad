//! O papel do pai: criar a pasta da leitura, chamar o filho com o teto de memória, esperar, conferir a resposta
//! e não deixar nada para trás.
//!
//! O filho não tem cano que encha: a saída padrão é descartada, a de erro vai para um arquivo da pasta e a
//! resposta também. Pela entrada padrão só passa um byte.

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::time::{Duration, Instant};

use leitor_rvt::Leitura;

use super::filho::{ARGUMENTO, COMECE, NAO_GRAVOU, PASSOU_DO_PRAZO, RESPONDEU};
use super::mensagem::{self, Defeito, Pedido, RESPOSTA_MAXIMA, Resposta};
use super::pasta::{self, ERROS, PEDIDO, PastaDaLeitura, RESPOSTA};
use super::teto::Teto;

/// Tempo máximo da leitura inteira, contado aqui: o do `leitor_rvt`.
pub const PRAZO: Duration = leitor_rvt::opcoes::TEMPO_MAXIMO;
/// O filho se encerra sozinho um pouco depois, se o pai não o matou.
const FOLGA_DO_FILHO: Duration = Duration::from_secs(10);
/// Teto de memória do filho, no Windows: 4 GB. A maior leitura medida chega a 1,6 GB.
pub const TETO_DE_MEMORIA: u64 = 4 * 1024 * 1024 * 1024;
/// De quanto em quanto tempo se pergunta se o filho acabou. Cancelar não espera por isto.
const INTERVALO: Duration = Duration::from_millis(20);
/// Quanto a saída de erro do filho pode crescer: passou disso, ele está desgovernado.
const ERROS_MAXIMO: u64 = 16 * 1024 * 1024;
/// O que a biblioteca padrão do Rust escreve na saída de erro antes de derrubar o processo sem memória. Um
/// teste confere que ainda é assim.
const TEXTO_SEM_MEMORIA: &str = "memory allocation of ";

/// Por que não há projeto. O `Display` é a mensagem para a pessoa, sem nome nem caminho de arquivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Falha {
    /// A pessoa cancelou, ou quem pediu a leitura foi embora.
    Cancelada,
    /// O `leitor_rvt` recusou o arquivo: a mensagem dele.
    Recusada(String),
    /// Passou do prazo.
    TempoEsgotado(Duration),
    FaltouMemoria,
    /// O filho caiu.
    Parou,
    /// O filho acabou, mas a resposta está cortada, a mais ou estragada.
    RespostaIlegivel,
    /// O filho não conseguiu gravar a resposta.
    NaoGravou,
    /// O teto de memória não pôde ser criado: a leitura nem começou.
    SemProtecao,
    /// A pasta temporária ou o processo não pôde ser criado: a leitura nem começou.
    NaoComecou,
}

/// A saída que sempre existe, quando a leitura não dá certo.
const SAIDA_PELO_IFC: &str = "No Revit, exporte o projeto como IFC e importe o IFC.";

impl fmt::Display for Falha {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelada => f.write_str("Leitura cancelada."),
            Self::Recusada(mensagem) => f.write_str(mensagem),
            Self::TempoEsgotado(limite) => {
                leitor_rvt::Erro::TempoEsgotado { limite: *limite }.fmt(f)
            }
            Self::FaltouMemoria => {
                write!(f, "Faltou memória para ler este projeto. {SAIDA_PELO_IFC}")
            }
            Self::Parou => write!(
                f,
                "A leitura deste projeto parou no meio. {SAIDA_PELO_IFC}"
            ),
            Self::RespostaIlegivel => write!(
                f,
                "A leitura deste projeto não chegou inteira. Tente de novo. Se acontecer outra vez: {SAIDA_PELO_IFC}"
            ),
            Self::NaoGravou => f.write_str(
                "Não foi possível guardar o resultado da leitura. Confira se há espaço livre no disco.",
            ),
            Self::SemProtecao => f.write_str(
                "A leitura não começou: o Windows não deixou limitar a memória que ela pode usar.",
            ),
            Self::NaoComecou => f.write_str(
                "A leitura não começou: não foi possível preparar a pasta temporária ou abrir o processo de leitura.",
            ),
        }
    }
}

impl std::error::Error for Falha {}

/// Monta o comando do filho para a pasta dada.
pub type ComandoDoFilho = Box<dyn Fn(&Path) -> io::Result<Command> + Send>;

/// O que os testes trocam.
pub struct Ajustes {
    /// Onde nasce a pasta da leitura. `None` se o sistema não diz qual é a pasta do usuário.
    pub base: Option<PathBuf>,
    pub comando: ComandoDoFilho,
    pub prazo: Duration,
    pub prazo_do_filho: Duration,
    pub teto: u64,
    pub resposta_maxima: u64,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self {
            base: pasta::pasta_base(),
            comando: Box::new(comando_do_programa),
            prazo: PRAZO,
            prazo_do_filho: PRAZO + FOLGA_DO_FILHO,
            teto: TETO_DE_MEMORIA,
            resposta_maxima: RESPOSTA_MAXIMA,
        }
    }
}

/// Este mesmo programa, no papel do filho.
fn comando_do_programa(pasta: &Path) -> io::Result<Command> {
    let mut comando = Command::new(std::env::current_exe()?);
    comando.arg(ARGUMENTO).arg(pasta);
    Ok(comando)
}

/// Lê `caminho` em outro processo e espera o resultado. **Bloqueia**: chame de uma thread de trabalho (ou use
/// o [`EmCurso`](super::EmCurso)). Cancela na hora com uma mensagem em `cancelar`, ou quando quem envia por
/// ele é solto.
pub fn ler(caminho: &Path, cancelar: &Receiver<()>) -> Result<Box<Leitura>, Falha> {
    ler_com(caminho, cancelar, &Ajustes::default())
}

/// Como [`ler`], com os ajustes.
pub fn ler_com(
    caminho: &Path,
    cancelar: &Receiver<()>,
    ajustes: &Ajustes,
) -> Result<Box<Leitura>, Falha> {
    let inicio = Instant::now();
    if foi_cancelada(cancelar) {
        return Err(Falha::Cancelada);
    }
    // A ordem importa: as variáveis somem de baixo para cima, então o filho morre antes de a pasta sair.
    let base = ajustes.base.as_deref().ok_or(Falha::NaoComecou)?;
    let pasta = PastaDaLeitura::criar(base).map_err(|_| Falha::NaoComecou)?;
    let pedido = Pedido {
        caminho: caminho.to_path_buf(),
        prazo: ajustes.prazo_do_filho,
    };
    fs::write(pasta.arquivo(PEDIDO), pedido.em_bytes()).map_err(|_| Falha::NaoComecou)?;
    let teto = Teto::novo(ajustes.teto).map_err(|_| Falha::SemProtecao)?;
    let mut filho = Filho::chamar(&pasta, ajustes)?;
    teto.aplicar(&filho.processo)
        .map_err(|_| Falha::SemProtecao)?;
    filho.comecar();

    let saida = loop {
        match filho.processo.try_wait() {
            Ok(Some(saida)) => break saida,
            Ok(None) => {}
            Err(_) => return Err(Falha::Parou),
        }
        if inicio.elapsed() >= ajustes.prazo {
            return Err(Falha::TempoEsgotado(ajustes.prazo));
        }
        if tamanho(&pasta.arquivo(RESPOSTA)) > ajustes.resposta_maxima
            || tamanho(&pasta.arquivo(ERROS)) > ERROS_MAXIMO
        {
            return Err(Falha::RespostaIlegivel);
        }
        match cancelar.recv_timeout(INTERVALO) {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(()) | Err(RecvTimeoutError::Disconnected) => return Err(Falha::Cancelada),
        }
    };
    if saida.code() != Some(RESPONDEU) {
        return Err(falha_da_saida(saida, &pasta, &teto, ajustes));
    }
    match ler_resposta(&pasta, cancelar, ajustes) {
        Ok(Resposta::Lida(leitura)) => Ok(leitura),
        Ok(Resposta::Recusada(mensagem)) => Err(Falha::Recusada(mensagem)),
        Err(Defeito::Cancelada) => Err(Falha::Cancelada),
        Err(Defeito::SemMemoria) => Err(Falha::FaltouMemoria),
        Err(Defeito::Ilegivel(_)) => Err(Falha::RespostaIlegivel),
    }
}

fn foi_cancelada(cancelar: &Receiver<()>) -> bool {
    !matches!(cancelar.try_recv(), Err(TryRecvError::Empty))
}

/// O tamanho do arquivo agora (zero se ainda não existe).
fn tamanho(caminho: &Path) -> u64 {
    fs::metadata(caminho).map_or(0, |m| m.len())
}

fn ler_resposta(
    pasta: &PastaDaLeitura,
    cancelar: &Receiver<()>,
    ajustes: &Ajustes,
) -> Result<Resposta, Defeito> {
    let ausente = |_| Defeito::Ilegivel("sem resposta");
    let mut arquivo = File::open(pasta.arquivo(RESPOSTA)).map_err(ausente)?;
    let tamanho = arquivo.metadata().map_err(ausente)?.len();
    if tamanho > ajustes.resposta_maxima {
        return Err(Defeito::Ilegivel("tamanho"));
    }
    mensagem::ler(&mut arquivo, tamanho, &mut || foi_cancelada(cancelar))
}

/// O motivo de o filho ter saído sem resposta.
fn falha_da_saida(
    saida: ExitStatus,
    pasta: &PastaDaLeitura,
    teto: &Teto,
    ajustes: &Ajustes,
) -> Falha {
    if disse_que_faltou_memoria(&pasta.arquivo(ERROS)) {
        return Falha::FaltouMemoria;
    }
    match saida.code() {
        Some(NAO_GRAVOU) => Falha::NaoGravou,
        Some(PASSOU_DO_PRAZO) => Falha::TempoEsgotado(ajustes.prazo_do_filho),
        _ if teto.encostou() => Falha::FaltouMemoria,
        _ => Falha::Parou,
    }
}

fn disse_que_faltou_memoria(erros: &Path) -> bool {
    let mut texto = Vec::new();
    File::open(erros).is_ok_and(|arquivo| {
        arquivo.take(ERROS_MAXIMO).read_to_end(&mut texto).is_ok()
            && String::from_utf8_lossy(&texto).contains(TEXTO_SEM_MEMORIA)
    })
}

/// O processo do filho. No `Drop`, ele é morto (se ainda vive) e recolhido: nunca sobra processo nem zumbi.
struct Filho {
    processo: Child,
}

impl Filho {
    fn chamar(pasta: &PastaDaLeitura, ajustes: &Ajustes) -> Result<Self, Falha> {
        let abrir = || -> io::Result<Child> {
            let mut comando = (ajustes.comando)(pasta.caminho())?;
            comando
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(File::create_new(pasta.arquivo(ERROS))?);
            sem_janela(&mut comando);
            comando.spawn()
        };
        abrir()
            .map(|processo| Self { processo })
            .map_err(|_| Falha::NaoComecou)
    }

    /// Dá o sinal de começar. A entrada continua aberta, no `Child`, até o filho acabar. Se ele já caiu, a
    /// escrita falha, e quem espera descobre pela saída dele.
    fn comecar(&mut self) {
        if let Some(entrada) = self.processo.stdin.as_mut() {
            let _ = entrada.write_all(&[COMECE]);
        }
    }
}

impl Drop for Filho {
    fn drop(&mut self) {
        let _ = self.processo.kill();
        let _ = self.processo.wait();
    }
}

/// No Windows, o filho não abre console (na compilação de depuração o programa é de console).
fn sem_janela(comando: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        comando.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = comando;
}
