//! A leitura em segundo plano, como a tela a usa: uma thread de trabalho espera o filho, e o tique da janela
//! pergunta por [`EmCurso::passo`] (o mesmo desenho de `importacao_fundo` e `abertura_fundo`).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use leitor_rvt::Leitura;

use super::pai::{Ajustes, Detalhe, Falha, ler_com};

/// Quanto o programa espera, ao fechar, a leitura cancelada matar o filho e apagar a pasta.
pub const ESPERA_AO_FECHAR: Duration = Duration::from_secs(1);

/// O que o tique recebe.
#[derive(Debug)]
pub enum Evento {
    /// A leitura segue: o texto do painel. O leitor não informa quanto falta.
    Progresso(String),
    /// A leitura acabou. Vem uma vez só.
    Fim(Result<Box<Leitura>, Falha>),
}

/// Um `.rvt` sendo lido. Soltar o `EmCurso` (a pessoa trocou de projeto, por exemplo) cancela a leitura.
pub struct EmCurso {
    nome: String,
    inicio: Instant,
    prazo: Duration,
    folga: Duration,
    /// Enquanto existe, a leitura segue: a thread cancela quando ele some.
    seguir: Option<Sender<()>>,
    resposta: Receiver<Result<Box<Leitura>, Falha>>,
    fio: JoinHandle<()>,
}

impl EmCurso {
    /// Começa a ler. Falha só se a thread não puder ser criada.
    pub fn iniciar(caminho: PathBuf) -> io::Result<Self> {
        Self::iniciar_com(caminho, Ajustes::default())
    }

    /// Como [`EmCurso::iniciar`], com os ajustes.
    pub fn iniciar_com(caminho: PathBuf, ajustes: Ajustes) -> io::Result<Self> {
        let nome = nome_do_arquivo(&caminho);
        let (prazo, folga) = (ajustes.prazo, ajustes.folga_da_tela);
        let inicio = Instant::now();
        let (seguir, cancelar) = mpsc::channel();
        let (enviar, resposta) = mpsc::channel();
        let fio = std::thread::Builder::new()
            .name("leitura-revit".into())
            .spawn(move || {
                // Se a janela já não espera, o resultado é descartado.
                let _ = enviar.send(ler_com(&caminho, &cancelar, &ajustes));
            })?;
        Ok(Self {
            nome,
            inicio,
            prazo,
            folga,
            seguir: Some(seguir),
            resposta,
            fio,
        })
    }

    /// O nome do arquivo, para a tela. Não o grave em log.
    pub fn nome(&self) -> &str {
        &self.nome
    }

    /// Cancela. O próximo [`EmCurso::passo`] já devolve o fim; a thread mata o filho e apaga a pasta.
    pub fn cancelar(&mut self) {
        self.seguir = None;
    }

    /// A thread acabou: o filho morreu e a pasta foi apagada. A tela guarda a leitura cancelada até aqui, para
    /// [`EmCurso::encerrar_em`] ainda a alcançar se o programa fechar antes.
    pub fn terminou(&self) -> bool {
        self.fio.is_finished()
    }

    /// Cancela e espera a thread matar o filho e apagar a pasta, no máximo `espera` (na saída do programa,
    /// [`ESPERA_AO_FECHAR`]): sem isto, o processo acaba antes da limpeza, e a pasta fica até a próxima
    /// abertura. `false` se não deu tempo. O filho se encerra sozinho de qualquer jeito.
    pub fn encerrar_em(mut self, espera: Duration) -> bool {
        self.cancelar();
        let inicio = Instant::now();
        while !self.fio.is_finished() {
            if inicio.elapsed() >= espera {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        // Já acabou: não bloqueia. Se caiu, não há o que fazer na saída.
        let _ = self.fio.join();
        true
    }

    /// O que o tique faz agora. Passado o prazo mais a folga, devolve o fim mesmo que a thread esteja presa.
    pub fn passo(&self) -> Evento {
        if self.seguir.is_none() {
            // Nada do que chegar depois de cancelar interessa.
            return Evento::Fim(Err(Falha::Cancelada));
        }
        match self.resposta.try_recv() {
            Ok(resultado) => Evento::Fim(resultado),
            Err(TryRecvError::Empty) if self.inicio.elapsed() >= self.prazo + self.folga => {
                Evento::Fim(Err(Falha::TempoEsgotado(self.prazo)))
            }
            Err(TryRecvError::Empty) => Evento::Progresso(format!(
                "Lendo {}… {} s",
                self.nome,
                self.inicio.elapsed().as_secs()
            )),
            Err(TryRecvError::Disconnected) => Evento::Fim(Err(Falha::Parou(Detalhe::novo(
                "a thread da leitura caiu",
                None,
            )))),
        }
    }
}

fn nome_do_arquivo(caminho: &Path) -> String {
    caminho
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}
