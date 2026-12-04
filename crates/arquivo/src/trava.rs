//! Trava de edição: um editor por vez.
//!
//! O arquivo `<projeto>.trava` (JSON legível) diz quem está com o projeto aberto. Ele é
//! criado com `create_new` (duas sessões nunca criam a mesma trava) e, enquanto a sessão
//! vive, o processo segura também o bloqueio do sistema operacional sobre ele
//! ([`File::try_lock_shared`]). O bloqueio some sozinho quando o processo morre: é assim que
//! uma trava largada por um programa que caiu é reconhecida, **mas só na mesma máquina**
//! (em pasta de rede o bloqueio de outra máquina pode não aparecer).
//!
//! # Por que bloqueio compartilhado
//!
//! No Windows o bloqueio é obrigatório: com bloqueio exclusivo, nenhum outro processo
//! conseguiria **ler** a trava para mostrar quem está com o projeto. Com o compartilhado,
//! os outros leem, e quem consulta tenta o exclusivo só para saber se há alguém vivo
//! segurando. No Unix (`flock`) o bloqueio é só consultivo; ele conflita também entre dois
//! descritores do mesmo processo, o que permite testar duas sessões num processo só.
//!
//! No Windows, o compartilhado impede também a **escrita** pelo próprio dono: por isso
//! [`Trava::renovar`] solta e retoma o bloqueio em volta da escrita (só no Windows), e a
//! criação grava o conteúdo antes de bloquear. Nessas janelas curtas, outra sessão da mesma
//! máquina poderia tomar a trava por abandonada; a conferência antes de salvar
//! ([`Trava::conferir`]) pega esse caso e a gravação é recusada.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use modelo::Uuid;
use serde::{Deserialize, Serialize};

use crate::ambiente::{Identidade, Relogio};
use crate::data::DataHora;
use crate::erro::{Erro, Operacao};

/// O conteúdo do arquivo de trava.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DadosTrava {
    pub usuario: String,
    pub maquina: String,
    pub pid: u32,
    /// Identificador da sessão: novo a cada abertura.
    pub id_sessao: Uuid,
    pub aberto_em: DataHora,
    /// Último sinal de vida (renovado pelo programa a cada minuto).
    pub sinal_de_vida: DataHora,
}

/// Trava de outra sessão, encontrada ao abrir.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TravaAlheia {
    /// O arquivo de trava.
    pub caminho: PathBuf,
    /// Os dados de quem está com o projeto; `None` se a trava estiver vazia ou ilegível
    /// (programa que caiu no meio da criação, por exemplo).
    pub dados: Option<DadosTrava>,
    /// O sinal de vida (ou, sem dados, a data de modificação do arquivo) é mais antigo que o
    /// limite de abandono. Só uma indicação: o programa nunca assume sozinho por isso.
    pub provavelmente_abandonada: bool,
}

/// Aviso dado junto com uma abertura que deu certo.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Aviso {
    /// A trava era de um processo desta mesma máquina que não existe mais (o bloqueio do
    /// sistema estava livre): foi assumida sem perguntar.
    TravaAbandonadaAssumida { anterior: DadosTrava },
    /// O projeto abriu, mas a tabela de recursos cita estes (`<hash>.<extensao>`) e eles não
    /// estão no arquivo (por exemplo uma textura que se perdeu). O resto do projeto está
    /// inteiro.
    RecursosAusentes { nomes: Vec<String> },
}

/// Caminho do arquivo de trava de um projeto: `<arquivo>.trava`.
pub fn caminho_da_trava(projeto: &Path) -> PathBuf {
    com_sufixo(projeto, ".trava")
}

/// O caminho com um sufixo acrescentado ao nome (`obra.axarq` → `obra.axarq.trava`).
pub(crate) fn com_sufixo(caminho: &Path, sufixo: &str) -> PathBuf {
    let mut nome = caminho.file_name().unwrap_or_default().to_os_string();
    nome.push(sufixo);
    caminho.with_file_name(nome)
}

/// Resultado de tentar obter a trava.
#[derive(Debug)]
pub(crate) enum Obtencao {
    Obtida(Trava, Option<Aviso>),
    Alheia(TravaAlheia),
}

/// A trava desta sessão. Enquanto existir, segura o bloqueio do sistema operacional. Ao ser
/// descartada, apaga o arquivo de trava se ele ainda for desta sessão (melhor esforço).
#[derive(Debug)]
pub(crate) struct Trava {
    caminho: PathBuf,
    arquivo: Option<File>,
    dados: DadosTrava,
    relogio: Arc<dyn Relogio>,
}

/// O que a consulta encontrou numa trava existente.
struct Exame {
    alheia: TravaAlheia,
    /// O bloqueio do sistema estava livre (ninguém vivo segurando, nesta máquina).
    bloqueio_livre: bool,
}

impl Trava {
    /// Tenta criar a trava. Se já existe: sendo da mesma máquina, com dados legíveis e com o
    /// bloqueio do sistema livre (o processo morreu), assume e devolve um aviso; senão
    /// devolve os dados de quem tem.
    pub(crate) fn obter(
        caminho: &Path,
        identidade: &Identidade,
        relogio: &Arc<dyn Relogio>,
        limite_abandono: Duration,
    ) -> Result<Obtencao, Erro> {
        let mut aviso = None;
        // Duas voltas: a segunda só acontece depois de apagar uma trava morta; se outra
        // sessão criar a trava nesse meio-tempo, ela é devolvida como alheia.
        for _ in 0..2 {
            match Self::criar(caminho, identidade, relogio)? {
                Some(trava) => return Ok(Obtencao::Obtida(trava, aviso)),
                None => {
                    let Some(exame) = examinar(caminho, relogio.as_ref(), limite_abandono)? else {
                        // Sumiu entre a criação e a consulta: tenta de novo.
                        continue;
                    };
                    match &exame.alheia.dados {
                        Some(dados)
                            if exame.bloqueio_livre
                                && identidade.mesma_maquina(&dados.maquina)
                                && aviso.is_none() =>
                        {
                            aviso = Some(Aviso::TravaAbandonadaAssumida {
                                anterior: dados.clone(),
                            });
                            remover_se_existe(caminho)?;
                        }
                        _ => return Ok(Obtencao::Alheia(exame.alheia)),
                    }
                }
            }
        }
        match examinar(caminho, relogio.as_ref(), limite_abandono)? {
            Some(exame) => Ok(Obtencao::Alheia(exame.alheia)),
            None => Err(Erro::TravaMudou),
        }
    }

    /// Assume a trava de outra sessão, por pedido explícito do usuário. Recusa
    /// ([`Erro::TravaMudou`]) se a trava não for mais a que foi mostrada.
    pub(crate) fn assumir(
        caminho: &Path,
        mostrada: &TravaAlheia,
        identidade: &Identidade,
        relogio: &Arc<dyn Relogio>,
        limite_abandono: Duration,
    ) -> Result<Trava, Erro> {
        let atual = examinar(caminho, relogio.as_ref(), limite_abandono)?;
        if atual.map(|e| e.alheia.dados) != Some(mostrada.dados.clone()) {
            return Err(Erro::TravaMudou);
        }
        // No Windows, apagar um arquivo aberto por outro processo funciona porque a
        // biblioteca padrão abre com compartilhamento de exclusão; o outro processo continua
        // com o descritor do arquivo antigo e descobre ao conferir.
        remover_se_existe(caminho)?;
        Self::criar(caminho, identidade, relogio)?.ok_or(Erro::TravaMudou)
    }

    /// Cria a trava com `create_new`. `None` se já existe.
    fn criar(
        caminho: &Path,
        identidade: &Identidade,
        relogio: &Arc<dyn Relogio>,
    ) -> Result<Option<Trava>, Erro> {
        let arquivo = match OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(caminho)
        {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(None),
            Err(e) => return Err(Erro::io(Operacao::Criar, caminho, e)),
        };
        let agora = DataHora::de_system_time(relogio.agora());
        let mut trava = Trava {
            caminho: caminho.to_owned(),
            arquivo: Some(arquivo),
            dados: DadosTrava {
                usuario: identidade.usuario.clone(),
                maquina: identidade.maquina.clone(),
                pid: identidade.pid,
                id_sessao: Uuid::new_v4(),
                aberto_em: agora,
                sinal_de_vida: agora,
            },
            relogio: Arc::clone(relogio),
        };
        // Se algo falhar daqui para frente, o `Drop` apaga o arquivo criado (é nosso).
        #[cfg(not(windows))]
        {
            trava.bloquear()?;
            trava.gravar_dados()?;
        }
        #[cfg(windows)]
        {
            trava.gravar_dados()?;
            trava.bloquear()?;
        }
        Ok(Some(trava))
    }

    fn bloquear(&self) -> Result<(), Erro> {
        let Some(arquivo) = &self.arquivo else {
            return Ok(());
        };
        arquivo.try_lock_shared().map_err(|e| {
            let erro = match e {
                TryLockError::Error(e) => e,
                TryLockError::WouldBlock => io::Error::from(io::ErrorKind::WouldBlock),
            };
            Erro::io(Operacao::Travar, &self.caminho, erro)
        })
    }

    /// Grava os dados no próprio arquivo (pelo descritor que segura o bloqueio).
    fn gravar_dados(&mut self) -> Result<(), Erro> {
        let Some(arquivo) = &mut self.arquivo else {
            return Ok(());
        };
        let mut texto = serde_json::to_vec_pretty(&self.dados)
            .map_err(|e| Erro::io(Operacao::Gravar, &self.caminho, io::Error::other(e)))?;
        texto.push(b'\n');
        let gravar = |arquivo: &mut File| -> io::Result<()> {
            arquivo.seek(SeekFrom::Start(0))?;
            arquivo.write_all(&texto)?;
            arquivo.set_len(texto.len() as u64)?;
            arquivo.sync_data()
        };
        gravar(arquivo).map_err(|e| Erro::io(Operacao::Gravar, &self.caminho, e))
    }

    pub(crate) fn dados(&self) -> &DadosTrava {
        &self.dados
    }

    /// Confere, relendo do disco, que a trava ainda é desta sessão.
    pub(crate) fn conferir(&self) -> Result<(), Erro> {
        match ler_dados(&self.caminho) {
            Ok(Some(d)) if d.id_sessao == self.dados.id_sessao => Ok(()),
            Ok(dono) => Err(Erro::TravaPerdida { dono }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Err(Erro::TravaPerdida { dono: None }),
            Err(e) => Err(Erro::io(Operacao::Ler, &self.caminho, e)),
        }
    }

    /// Atualiza o sinal de vida. Recusa com [`Erro::TravaPerdida`] se outra sessão assumiu.
    pub(crate) fn renovar(&mut self) -> Result<(), Erro> {
        self.conferir()?;
        self.dados.sinal_de_vida = DataHora::de_system_time(self.relogio.agora());
        // No Windows o bloqueio compartilhado impede a escrita até pelo dono.
        #[cfg(windows)]
        if let Some(a) = &self.arquivo {
            a.unlock()
                .map_err(|e| Erro::io(Operacao::Travar, &self.caminho, e))?;
        }
        let gravado = self.gravar_dados();
        #[cfg(windows)]
        self.bloquear()?;
        gravado
    }

    /// Solta a trava: apaga o arquivo se ainda for desta sessão.
    pub(crate) fn soltar(mut self) {
        self.soltar_agora();
    }

    fn soltar_agora(&mut self) {
        let nossa = self.conferir().is_ok();
        // Fechar o descritor solta o bloqueio do sistema.
        if self.arquivo.take().is_none() {
            return;
        }
        if nossa {
            let _ = fs::remove_file(&self.caminho);
        }
    }
}

impl Drop for Trava {
    fn drop(&mut self) {
        self.soltar_agora();
    }
}

/// Lê os dados da trava. `Ok(None)` se o arquivo existe mas está vazio ou ilegível.
fn ler_dados(caminho: &Path) -> io::Result<Option<DadosTrava>> {
    let bytes = fs::read(caminho)?;
    Ok(serde_json::from_slice(&bytes).ok())
}

/// Consulta uma trava existente. `None` se o arquivo não existe.
fn examinar(
    caminho: &Path,
    relogio: &dyn Relogio,
    limite_abandono: Duration,
) -> Result<Option<Exame>, Erro> {
    let mut arquivo = match File::open(caminho) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Erro::io(Operacao::Ler, caminho, e)),
    };
    let mut bytes = Vec::new();
    Read::by_ref(&mut arquivo)
        .take(1 << 20)
        .read_to_end(&mut bytes)
        .map_err(|e| Erro::io(Operacao::Ler, caminho, e))?;
    let dados: Option<DadosTrava> = serde_json::from_slice(&bytes).ok();
    // Exclusivo só para testar; solto logo em seguida.
    let bloqueio_livre = match arquivo.try_lock() {
        Ok(()) => {
            let _ = arquivo.unlock();
            true
        }
        Err(_) => false,
    };
    let sinal = match &dados {
        Some(d) => Some(d.sinal_de_vida),
        None => arquivo
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .map(DataHora::de_system_time),
    };
    let agora = DataHora::de_system_time(relogio.agora());
    let provavelmente_abandonada = sinal.is_some_and(|s| agora.desde(s) > limite_abandono);
    Ok(Some(Exame {
        alheia: TravaAlheia {
            caminho: caminho.to_owned(),
            dados,
            provavelmente_abandonada,
        },
        bloqueio_livre,
    }))
}

fn remover_se_existe(caminho: &Path) -> Result<(), Erro> {
    match fs::remove_file(caminho) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Erro::io(Operacao::Remover, caminho, e)),
    }
}
