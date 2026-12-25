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

use super::filho::{
    self, ARGUMENTO, COMECE, NAO_GRAVOU, NAO_PREPAROU, PASSOU_DO_PRAZO, RELATORIO_GRANDE, RESPONDEU,
};
use super::mensagem::{self, Defeito, Pedido, RESPOSTA_MAXIMA, Resposta};
use super::pasta::{self, ERROS, PEDIDO, PastaDaLeitura, RESPOSTA};
use super::teto::Teto;

/// Tempo máximo da leitura inteira, contado aqui: o do `leitor_rvt`.
pub const PRAZO: Duration = leitor_rvt::opcoes::TEMPO_MAXIMO;
/// O filho se encerra sozinho um pouco depois, se o pai não o matou.
const FOLGA_DO_FILHO: Duration = Duration::from_secs(10);
/// Passado o prazo, a tela ainda espera isto pelo fim normal (matar o filho e apagar a pasta). Depois, segue sem
/// a thread, que pode estar presa numa chamada do sistema.
const FOLGA_DA_TELA: Duration = Duration::from_secs(5);
/// Teto de memória do filho, no Windows: 4 GB. A maior leitura medida chega a 1,6 GB.
pub const TETO_DE_MEMORIA: u64 = 4 * 1024 * 1024 * 1024;
/// De quanto em quanto tempo se pergunta se o filho acabou. Cancelar não espera por isto.
const INTERVALO: Duration = Duration::from_millis(20);
/// Quanto a saída de erro do filho pode crescer: passou disso, ele está desgovernado.
const ERROS_MAXIMO: u64 = 16 * 1024 * 1024;
/// O que a biblioteca padrão do Rust escreve na saída de erro antes de derrubar o processo sem memória. Um
/// teste confere que ainda é assim.
const TEXTO_SEM_MEMORIA: &str = "memory allocation of ";

/// O que falhou, para quem dá suporte: a etapa e o número que o sistema deu. Nunca tem nome nem caminho de
/// arquivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Detalhe {
    pub etapa: &'static str,
    /// O código de erro do sistema, ou o de saída do filho. `None` se não houve.
    pub codigo: Option<i32>,
}

impl Detalhe {
    pub fn novo(etapa: &'static str, codigo: Option<i32>) -> Self {
        Self { etapa, codigo }
    }

    /// Do erro só se guarda o número: o texto pode ter um caminho.
    fn do_sistema(etapa: &'static str) -> impl Fn(io::Error) -> Self {
        move |erro| Self::novo(etapa, erro.raw_os_error())
    }
}

impl fmt::Display for Detalhe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.codigo {
            Some(codigo) => write!(f, "{}: {codigo}", self.etapa),
            None => f.write_str(self.etapa),
        }
    }
}

/// Por que não há projeto. O `Display` é a mensagem para a pessoa, sem nome nem caminho de arquivo; o
/// [`Falha::detalhe_tecnico`] é para o suporte.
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
    Parou(Detalhe),
    /// O filho acabou, mas a resposta está cortada, a mais ou estragada.
    RespostaIlegivel(Detalhe),
    /// O relatório passou do tamanho que a resposta aceita.
    RelatorioGrande,
    /// O filho não conseguiu gravar a resposta.
    NaoGravou(Detalhe),
    /// O teto de memória não pôde ser criado ou aplicado: a leitura nem começou.
    SemProtecao(Detalhe),
    /// A pasta temporária, o processo ou as vigias dele não puderam ser criados: a leitura nem começou.
    NaoComecou(Detalhe),
}

/// A saída que sempre existe, quando a leitura não dá certo.
const SAIDA_PELO_IFC: &str = "No Revit, exporte o projeto como IFC e importe o IFC.";

impl Falha {
    /// O que falhou por dentro, para o suporte, quando há o que dizer.
    pub fn detalhe_tecnico(&self) -> Option<Detalhe> {
        match self {
            Self::Parou(detalhe)
            | Self::RespostaIlegivel(detalhe)
            | Self::NaoGravou(detalhe)
            | Self::SemProtecao(detalhe)
            | Self::NaoComecou(detalhe) => Some(*detalhe),
            Self::Cancelada
            | Self::Recusada(_)
            | Self::TempoEsgotado(_)
            | Self::FaltouMemoria
            | Self::RelatorioGrande => None,
        }
    }
}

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
            Self::Parou(_) => write!(
                f,
                "A leitura deste projeto parou no meio. {SAIDA_PELO_IFC}"
            ),
            Self::RespostaIlegivel(_) => write!(
                f,
                "A leitura deste projeto não chegou inteira. Tente de novo. Se acontecer outra vez: {SAIDA_PELO_IFC}"
            ),
            Self::RelatorioGrande => write!(
                f,
                "Este projeto tem informação demais para o programa ler assim. {SAIDA_PELO_IFC}"
            ),
            Self::NaoGravou(_) => f.write_str(
                "Não foi possível guardar o resultado da leitura. Confira se há espaço livre no disco.",
            ),
            Self::SemProtecao(_) => f.write_str(
                "A leitura não começou: o Windows não deixou limitar a memória que ela pode usar.",
            ),
            Self::NaoComecou(_) => f.write_str(
                "A leitura não começou: não foi possível preparar a pasta temporária ou abrir o processo de leitura.",
            ),
        }
    }
}

impl std::error::Error for Falha {}

/// Monta o comando do filho para a pasta dada.
pub type ComandoDoFilho = Box<dyn Fn(&Path) -> io::Result<Command> + Send>;

/// Cria o teto com o limite em bytes.
pub type CriarTeto = Box<dyn Fn(u64) -> io::Result<Teto> + Send>;
/// Põe o filho debaixo do teto.
pub type AplicarTeto = Box<dyn Fn(&Teto, &Child) -> io::Result<()> + Send>;

/// O que os testes trocam.
pub struct Ajustes {
    /// Onde nasce a pasta da leitura. `None` se o sistema não diz qual é a pasta do usuário.
    pub base: Option<PathBuf>,
    pub comando: ComandoDoFilho,
    pub prazo: Duration,
    pub prazo_do_filho: Duration,
    /// Quanto a tela espera além do prazo por uma thread presa.
    pub folga_da_tela: Duration,
    pub teto: u64,
    pub criar_teto: CriarTeto,
    pub aplicar_teto: AplicarTeto,
    pub resposta_maxima: u64,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self {
            base: pasta::pasta_base(),
            comando: Box::new(comando_do_programa),
            prazo: PRAZO,
            prazo_do_filho: PRAZO + FOLGA_DO_FILHO,
            folga_da_tela: FOLGA_DA_TELA,
            teto: TETO_DE_MEMORIA,
            criar_teto: Box::new(Teto::novo),
            aplicar_teto: Box::new(Teto::aplicar),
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
    let base = ajustes
        .base
        .as_deref()
        .ok_or(Falha::NaoComecou(Detalhe::novo(
            "sem pasta do usuário",
            None,
        )))?;
    let pasta = PastaDaLeitura::criar(base)
        .map_err(Detalhe::do_sistema("criar a pasta da leitura"))
        .map_err(Falha::NaoComecou)?;
    let pedido = Pedido {
        caminho: caminho.to_path_buf(),
        prazo: ajustes.prazo_do_filho,
    };
    fs::write(pasta.arquivo(PEDIDO), pedido.em_bytes())
        .map_err(Detalhe::do_sistema("gravar o pedido"))
        .map_err(Falha::NaoComecou)?;
    let teto = (ajustes.criar_teto)(ajustes.teto)
        .map_err(Detalhe::do_sistema("criar o teto de memória"))
        .map_err(Falha::SemProtecao)?;
    let mut filho = Filho::chamar(&pasta, ajustes)?;
    (ajustes.aplicar_teto)(&teto, &filho.processo)
        .map_err(Detalhe::do_sistema("aplicar o teto de memória"))
        .map_err(Falha::SemProtecao)?;
    filho.comecar();

    let saida = loop {
        match filho.processo.try_wait() {
            Ok(Some(saida)) => break saida,
            Ok(None) => {}
            Err(erro) => {
                return Err(Falha::Parou(Detalhe::do_sistema("esperar o processo")(
                    erro,
                )));
            }
        }
        if inicio.elapsed() >= ajustes.prazo {
            return Err(Falha::TempoEsgotado(ajustes.prazo));
        }
        if tamanho(&pasta.arquivo(RESPOSTA)) > ajustes.resposta_maxima
            || tamanho(&pasta.arquivo(ERROS)) > ERROS_MAXIMO
        {
            return Err(Falha::RespostaIlegivel(Detalhe::novo(
                "o processo escreveu demais",
                None,
            )));
        }
        match cancelar.recv_timeout(INTERVALO) {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(()) | Err(RecvTimeoutError::Disconnected) => return Err(Falha::Cancelada),
        }
    };
    if saida.code() != Some(RESPONDEU) {
        return Err(falha_da_saida(saida, &pasta, &teto, ajustes));
    }
    ler_resposta(&pasta, cancelar, ajustes, inicio)
}

fn foi_cancelada(cancelar: &Receiver<()>) -> bool {
    !matches!(cancelar.try_recv(), Err(TryRecvError::Empty))
}

/// O tamanho do arquivo agora (zero se ainda não existe).
fn tamanho(caminho: &Path) -> u64 {
    fs::metadata(caminho).map_or(0, |m| m.len())
}

/// Lê e confere a resposta. O prazo, contado de `inicio`, também vale aqui.
pub fn ler_resposta(
    pasta: &PastaDaLeitura,
    cancelar: &Receiver<()>,
    ajustes: &Ajustes,
    inicio: Instant,
) -> Result<Box<Leitura>, Falha> {
    let passou_do_prazo = || inicio.elapsed() >= ajustes.prazo;
    let conferir = || -> Result<Resposta, Defeito> {
        let mut arquivo = File::open(pasta.arquivo(RESPOSTA))?;
        let tamanho = arquivo.metadata()?.len();
        if tamanho > ajustes.resposta_maxima {
            return Err(Defeito::Ilegivel("tamanho"));
        }
        mensagem::ler(&mut arquivo, tamanho, &mut || {
            passou_do_prazo() || foi_cancelada(cancelar)
        })
    };
    match conferir() {
        Ok(Resposta::Lida(leitura)) => Ok(leitura),
        Ok(Resposta::Recusada(mensagem)) => Err(Falha::Recusada(mensagem)),
        Err(Defeito::Interrompida) if passou_do_prazo() => Err(Falha::TempoEsgotado(ajustes.prazo)),
        Err(Defeito::Interrompida) => Err(Falha::Cancelada),
        Err(Defeito::SemMemoria) => Err(Falha::FaltouMemoria),
        Err(Defeito::Ilegivel(o_que)) => Err(Falha::RespostaIlegivel(Detalhe::novo(o_que, None))),
        Err(Defeito::Sistema(codigo)) => Err(Falha::RespostaIlegivel(Detalhe::novo(
            "abrir ou ler a resposta",
            codigo,
        ))),
    }
}

/// O motivo de o filho ter saído sem resposta.
fn falha_da_saida(
    saida: ExitStatus,
    pasta: &PastaDaLeitura,
    teto: &Teto,
    ajustes: &Ajustes,
) -> Falha {
    let erros = o_que_o_filho_disse(&pasta.arquivo(ERROS));
    if erros.contains(TEXTO_SEM_MEMORIA) {
        return Falha::FaltouMemoria;
    }
    let do_filho = |etapa| Detalhe::novo(etapa, filho::codigo_relatado(&erros));
    match saida.code() {
        Some(NAO_GRAVOU) => Falha::NaoGravou(do_filho("gravar a resposta")),
        Some(NAO_PREPAROU) => Falha::NaoComecou(do_filho("ligar as vigias do processo")),
        Some(RELATORIO_GRANDE) => Falha::RelatorioGrande,
        Some(PASSOU_DO_PRAZO) => Falha::TempoEsgotado(ajustes.prazo_do_filho),
        _ if teto.encostou() => Falha::FaltouMemoria,
        _ => Falha::Parou(detalhe_da_saida(saida)),
    }
}

/// A saída de erro do filho. Vazia se não der para ler.
fn o_que_o_filho_disse(erros: &Path) -> String {
    let mut texto = Vec::new();
    // O que se leu antes de um erro também serve.
    let _ = File::open(erros).and_then(|a| a.take(ERROS_MAXIMO).read_to_end(&mut texto));
    String::from_utf8_lossy(&texto).into_owned()
}

/// Como o filho saiu: o código, ou o sinal que o derrubou (Unix).
fn detalhe_da_saida(saida: ExitStatus) -> Detalhe {
    #[cfg(unix)]
    if let Some(sinal) = std::os::unix::process::ExitStatusExt::signal(&saida) {
        return Detalhe::novo("sinal que derrubou o processo", Some(sinal));
    }
    Detalhe::novo("código de saída do processo", saida.code())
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
            .map_err(Detalhe::do_sistema("abrir o processo"))
            .map_err(Falha::NaoComecou)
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
