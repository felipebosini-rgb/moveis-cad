//! A leitura em segundo plano, como a tela a usa: uma thread de trabalho espera o filho, e o tique da janela
//! pergunta por [`EmCurso::passo`] (o mesmo desenho de `importacao_fundo` e `abertura_fundo`).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::Instant;

use leitor_rvt::Leitura;

use super::pai::{Ajustes, Falha, ler_com};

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
    /// Enquanto existe, a leitura segue: a thread cancela quando ele some.
    seguir: Option<Sender<()>>,
    resposta: Receiver<Result<Box<Leitura>, Falha>>,
}

impl EmCurso {
    /// Começa a ler. Falha só se a thread não puder ser criada.
    pub fn iniciar(caminho: PathBuf) -> io::Result<Self> {
        Self::iniciar_com(caminho, Ajustes::default())
    }

    /// Como [`EmCurso::iniciar`], com os ajustes.
    pub fn iniciar_com(caminho: PathBuf, ajustes: Ajustes) -> io::Result<Self> {
        let nome = nome_do_arquivo(&caminho);
        let (seguir, cancelar) = mpsc::channel();
        let (enviar, resposta) = mpsc::channel();
        std::thread::Builder::new()
            .name("leitura-revit".into())
            .spawn(move || {
                // Se a janela já não espera, o resultado é descartado.
                let _ = enviar.send(ler_com(&caminho, &cancelar, &ajustes));
            })?;
        Ok(Self {
            nome,
            inicio: Instant::now(),
            seguir: Some(seguir),
            resposta,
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

    /// O que o tique faz agora.
    pub fn passo(&self) -> Evento {
        if self.seguir.is_none() {
            // Nada do que chegar depois de cancelar interessa.
            return Evento::Fim(Err(Falha::Cancelada));
        }
        match self.resposta.try_recv() {
            Ok(resultado) => Evento::Fim(resultado),
            Err(TryRecvError::Empty) => Evento::Progresso(format!(
                "Lendo {}… {} s",
                self.nome,
                self.inicio.elapsed().as_secs()
            )),
            Err(TryRecvError::Disconnected) => Evento::Fim(Err(Falha::Parou)),
        }
    }
}

fn nome_do_arquivo(caminho: &Path) -> String {
    caminho
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}
