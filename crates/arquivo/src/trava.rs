//! Trava de edição: um editor por vez.
//!
//! # Dois arquivos
//!
//! - `<projeto>.trava`: JSON legível com os dados da sessão dona ([`DadosTrava`]). **Nunca
//!   fica aberto.** É criado com `create_new` (escreve, sincroniza com o disco e fecha), e o
//!   sinal de vida é renovado gravando um temporário e trocando-o por cima com `rename`
//!   (atômico), depois de reler o arquivo e confirmar que a trava ainda é desta sessão
//!   (`id_sessao`). Como ninguém o segura aberto, outras sessões leem, renomeiam e apagam o
//!   arquivo sem esbarrar em exclusão pendente (Windows, pasta de rede SMB).
//! - `<projeto>.trava.viva`: arquivo vazio, separado, sobre o qual a sessão dona segura o
//!   bloqueio exclusivo do sistema ([`File::try_lock`]) o tempo todo. Ninguém lê nem apaga
//!   esse arquivo enquanto houver dono. Ele só responde "o processo dono ainda vive?": quem
//!   examina tenta o bloqueio; conseguiu (e solta em seguida, a menos que esteja assumindo)
//!   = o dono morreu; [`WouldBlock`](TryLockError::WouldBlock) = vivo; qualquer outro erro
//!   (o sistema de arquivos não suporta bloqueio, por exemplo) = desconhecido.
//!   O resultado é o enum [`Vida`] de três estados, nunca um booleano.
//!
//! O bloqueio some sozinho quando o processo morre, mesmo por queda: é assim que uma trava
//! largada é reconhecida. **Só vale na mesma máquina e em sistemas de arquivos que tratam o
//! bloqueio direito**: em pasta de rede o bloqueio de outra máquina pode não aparecer, e um
//! NAS que aceita qualquer bloqueio faria o dono parecer morto. Por isso a tomada automática
//! exige as duas coisas: **mesma máquina** e `.trava.viva` **comprovadamente livre**
//! (existia antes e o bloqueio foi obtido). Em qualquer outro caso o usuário decide.
//!
//! # Assumir
//!
//! Nunca se apaga a trava de outra sessão para criar a nossa em seguida. Assumir é: renomear
//! `<projeto>.trava` para um nome único (`.trava.<uuid>.antiga`), conferir que o que saiu era
//! a trava esperada, `create_new` da nossa, reler e confirmar o `id_sessao`; só então apagar a
//! renomeada (melhor esforço). Se o `create_new` falha porque outra sessão chegou antes, o
//! resultado é "travado" com os dados do vencedor. Duas sessões disputando a mesma trava
//! morta: exatamente uma ganha.
//!
//! # Idade do sinal de vida
//!
//! O dono renova o sinal de vida a cada minuto. A idade é medida pelo relógio do **servidor
//! de arquivos**: data de modificação do `.trava` comparada à de um arquivo-sonda recém-criado
//! na mesma pasta (e apagado em seguida), de modo que relógios diferentes entre as máquinas
//! não contam. Se a sonda falhar (pasta só de leitura), usa-se o relógio local e a idade vem
//! marcada como aproximada ([`IdadeDoSinal::aproximada`]).
//!
//! # Limites que restam
//!
//! A renovação troca o arquivo por `rename`, que não confere quem está lá: uma sessão que
//! assume exatamente entre a releitura e o `rename` da renovação perde a trava para a dona
//! antiga por alguns instantes. As duas descobrem na próxima conferência (antes de cada
//! passo crítico da gravação) e quem não é o dono recebe [`Erro::TravaPerdida`].

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use modelo::Uuid;
use serde::{Deserialize, Serialize};

use crate::ambiente::{Identidade, Relogio};
use crate::data::DataHora;
use crate::disco;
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
    /// Último sinal de vida (renovado pelo programa a cada minuto), pelo relógio de quem
    /// escreveu. Para mostrar ao usuário: a idade usada para decidir vem da data de
    /// modificação do arquivo ([`IdadeDoSinal`]).
    pub sinal_de_vida: DataHora,
}

/// O processo dono da trava ainda vive?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vida {
    /// O bloqueio de `.trava.viva` está seguro por alguém: o dono vive.
    Viva,
    /// O bloqueio estava livre e o arquivo já existia: o processo dono morreu (só vale na
    /// mesma máquina e em sistema de arquivos com bloqueio confiável).
    Morta,
    /// Não dá para saber: não há `.trava.viva`, o sistema de arquivos não suporta bloqueio,
    /// ou a consulta falhou. Cai-se para o sinal de vida por tempo.
    Desconhecida,
}

/// Idade do sinal de vida de uma trava.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdadeDoSinal {
    pub duracao: Duration,
    /// `true` se a idade foi calculada com o relógio local em vez do relógio do servidor de
    /// arquivos (a sonda de criação de arquivo falhou).
    pub aproximada: bool,
}

/// Trava de outra sessão, encontrada ao abrir.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TravaAlheia {
    /// O arquivo de trava.
    pub caminho: PathBuf,
    /// Os dados de quem está com o projeto; `None` se a trava estiver vazia, ilegível ou
    /// ainda sem arquivo (sessão no meio da criação).
    pub dados: Option<DadosTrava>,
    /// O dono ainda vive? Ver [`Vida`].
    pub vida: Vida,
    /// Idade do sinal de vida; `None` se não foi possível medir.
    pub idade_do_sinal: Option<IdadeDoSinal>,
    /// O sinal de vida é mais antigo que o limite de abandono. Só uma indicação: o programa
    /// nunca assume sozinho por isso (só pela [`Vida::Morta`] na mesma máquina).
    pub provavelmente_abandonada: bool,
}

/// Aviso dado junto com uma abertura que deu certo.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Aviso {
    /// A trava era de um processo desta mesma máquina que não existe mais (o bloqueio do
    /// sistema estava livre): foi assumida sem perguntar.
    TravaAbandonadaAssumida { anterior: DadosTrava },
    /// O sistema de arquivos não suporta bloqueio (algumas pastas de rede): a abertura
    /// funcionou, mas outras sessões não conseguem saber se esta está viva, só pelo sinal
    /// de vida por tempo.
    BloqueioNaoSuportado { caminho: PathBuf },
    /// O arquivo de recuperação (salvamento automático) não está protegendo o trabalho agora:
    /// uma escrita falhou, ou a trava passou para outra sessão. Com a falha de escrita, o
    /// próximo registro tenta recriar o arquivo inteiro; com a trava perdida, só "salvar como"
    /// em outro caminho protege.
    RecuperacaoSemProtecao { motivo: String },
    /// Um arquivo de recuperação antigo (de outra gravação, de outro projeto ou de outra
    /// versão do formato) ou vazio não pôde ser guardado de lado nem apagado; o projeto abriu
    /// assim mesmo, mas o salvamento automático fica desligado até ele sair do lugar.
    RecuperacaoAntigaNaoGuardada { caminho: PathBuf, motivo: String },
    /// Os bytes de recursos adicionados e ainda não gravados não puderam ser guardados com a
    /// recuperação (o recurso está na memória, mas não sobreviveria a uma queda).
    RecursoSemProtecao { nome: String, motivo: String },
    /// O projeto abriu, mas a tabela de recursos cita estes (`<hash>.<extensao>`) e eles não
    /// estão no arquivo (por exemplo uma textura que se perdeu). O resto do projeto está
    /// inteiro.
    RecursosAusentes { nomes: Vec<String> },
}

/// Caminho do arquivo de trava de um projeto: `<arquivo>.trava`.
pub fn caminho_da_trava(projeto: &Path) -> PathBuf {
    com_sufixo(projeto, ".trava")
}

/// Caminho do arquivo de vida de uma trava: `<arquivo>.trava.viva`.
pub(crate) fn caminho_da_vida(trava: &Path) -> PathBuf {
    com_sufixo(trava, ".viva")
}

/// O caminho com um sufixo acrescentado ao nome (`obra.axarq` → `obra.axarq.trava`).
pub(crate) fn com_sufixo(caminho: &Path, sufixo: &str) -> PathBuf {
    let mut nome = caminho.file_name().unwrap_or_default().to_os_string();
    nome.push(sufixo);
    caminho.with_file_name(nome)
}

/// Resultado de tentar obter ou assumir a trava.
#[derive(Debug)]
pub(crate) enum Obtencao {
    Obtida(Trava, Vec<Aviso>),
    Alheia(TravaAlheia),
}

/// A trava desta sessão. Enquanto existir, segura o bloqueio de `.trava.viva`. Ao ser
/// descartada, apaga `.trava` e `.trava.viva` se a trava ainda for desta sessão (melhor
/// esforço).
#[derive(Debug)]
pub(crate) struct Trava {
    caminho: PathBuf,
    caminho_viva: PathBuf,
    /// O arquivo de vida com o bloqueio exclusivo; `None` se o sistema não suporta bloqueio
    /// ou se o dono anterior (vivo) ainda o segura (nova tentativa a cada renovação).
    viva: Option<File>,
    dados: DadosTrava,
    relogio: Arc<dyn Relogio>,
    /// Já solta ou perdida: o `Drop` não mexe em nada.
    liberada: bool,
}

/// O que se obteve de um arquivo de vida.
pub(crate) enum Bloqueio {
    Obtido {
        arquivo: File,
        /// O arquivo não existia (foi criado agora).
        nova: bool,
    },
    Ocupado,
    Indisponivel,
}

/// Resultado de tomar a trava de outra sessão.
enum Tomada {
    Ganhou(Trava),
    Perdeu(TravaAlheia),
}

impl Trava {
    /// Tenta obter a trava. Primeiro o bloqueio de vida (quem o tem é o único que cria a
    /// trava), depois `create_new` de `.trava`. Se `.trava` já existe: sendo da mesma
    /// máquina, com dados legíveis e com a vida comprovadamente livre (o processo morreu),
    /// assume e devolve um aviso; senão devolve os dados de quem tem.
    pub(crate) fn obter(
        caminho: &Path,
        id_sessao: Uuid,
        identidade: &Identidade,
        relogio: &Arc<dyn Relogio>,
        limite_abandono: Duration,
    ) -> Result<Obtencao, Erro> {
        let caminho_viva = caminho_da_vida(caminho);
        let mut avisos = Vec::new();
        // Voltas extras só quando a trava some ou aparece no meio da consulta.
        for _ in 0..3 {
            let (viva, nova) = match bloquear_viva(&caminho_viva)? {
                Bloqueio::Obtido { arquivo, nova } => (Some(arquivo), nova),
                Bloqueio::Ocupado => {
                    // Alguém vivo segura o bloqueio: é o dono (ou quem está assumindo).
                    let alheia = examinar(caminho, relogio.as_ref(), limite_abandono, Vida::Viva)?
                        .unwrap_or_else(|| sem_trava(caminho, Vida::Viva));
                    return Ok(Obtencao::Alheia(alheia));
                }
                Bloqueio::Indisponivel => {
                    avisos.push(Aviso::BloqueioNaoSuportado {
                        caminho: caminho_viva.clone(),
                    });
                    (None, false)
                }
            };
            if let Some(dados) = criar_arquivo(
                caminho,
                id_sessao,
                identidade,
                relogio.as_ref(),
                DataHora::de_system_time(relogio.agora()),
            )? {
                return Ok(Obtencao::Obtida(
                    Trava::nova(caminho, viva, dados, relogio),
                    avisos,
                ));
            }
            // `.trava` já existe.
            let vida = match (&viva, nova) {
                (Some(_), false) => Vida::Morta,
                // Sem `.trava.viva` anterior, ou sem bloqueio: não há prova de nada.
                _ => Vida::Desconhecida,
            };
            let Some(alheia) = examinar(caminho, relogio.as_ref(), limite_abandono, vida)? else {
                // Sumiu entre a criação e a consulta: tenta de novo.
                continue;
            };
            let automatica = vida == Vida::Morta
                && alheia
                    .dados
                    .as_ref()
                    .is_some_and(|d| identidade.mesma_maquina(&d.maquina));
            if !automatica {
                if nova {
                    // Criado só por esta consulta: não deixa lixo (o bloqueio é nosso).
                    disco::remover_sem_erro(relogio.as_ref(), &caminho_viva);
                }
                return Ok(Obtencao::Alheia(alheia));
            }
            let anterior = alheia.dados.clone().expect("conferido acima");
            let esperado = Some(anterior.id_sessao);
            return Ok(
                match tomar(
                    caminho,
                    viva,
                    esperado,
                    id_sessao,
                    identidade,
                    relogio,
                    limite_abandono,
                )? {
                    Tomada::Ganhou(trava) => {
                        Obtencao::Obtida(trava, vec![Aviso::TravaAbandonadaAssumida { anterior }])
                    }
                    Tomada::Perdeu(alheia) => Obtencao::Alheia(alheia),
                },
            );
        }
        Err(Erro::TravaMudou)
    }

    /// Assume a trava de outra sessão, por pedido explícito do usuário. Recusa
    /// ([`Erro::TravaMudou`]) se a trava não for mais a que foi mostrada (outro
    /// `id_sessao`). Se outra sessão assumir antes, devolve [`Obtencao::Alheia`] com os dados
    /// dela.
    pub(crate) fn assumir(
        caminho: &Path,
        mostrada: &TravaAlheia,
        id_sessao: Uuid,
        identidade: &Identidade,
        relogio: &Arc<dyn Relogio>,
        limite_abandono: Duration,
    ) -> Result<Obtencao, Erro> {
        let esperado = mostrada.dados.as_ref().map(|d| d.id_sessao);
        let atual = ler_trava(caminho, relogio.as_ref())?.ok_or(Erro::TravaMudou)?;
        if atual.dados.as_ref().map(|d| d.id_sessao) != esperado {
            return Err(Erro::TravaMudou);
        }
        // Se o dono ainda vive, ele segura o bloqueio: ficamos sem ele até ele largar (ao
        // perceber que perdeu a trava) e tentamos de novo a cada renovação.
        let viva = match bloquear_viva(&caminho_da_vida(caminho))? {
            Bloqueio::Obtido { arquivo, .. } => Some(arquivo),
            Bloqueio::Ocupado | Bloqueio::Indisponivel => None,
        };
        Ok(
            match tomar(
                caminho,
                viva,
                esperado,
                id_sessao,
                identidade,
                relogio,
                limite_abandono,
            )? {
                Tomada::Ganhou(t) => Obtencao::Obtida(t, Vec::new()),
                Tomada::Perdeu(a) => Obtencao::Alheia(a),
            },
        )
    }

    fn nova(
        caminho: &Path,
        viva: Option<File>,
        dados: DadosTrava,
        relogio: &Arc<dyn Relogio>,
    ) -> Trava {
        Trava {
            caminho: caminho.to_owned(),
            caminho_viva: caminho_da_vida(caminho),
            viva,
            dados,
            relogio: Arc::clone(relogio),
            liberada: false,
        }
    }

    pub(crate) fn dados(&self) -> &DadosTrava {
        &self.dados
    }

    /// Confere, relendo do disco, que a trava ainda é desta sessão.
    pub(crate) fn conferir(&self) -> Result<(), Erro> {
        match ler_dados(&self.caminho, self.relogio.as_ref()) {
            Ok(Some(d)) if d.id_sessao == self.dados.id_sessao => Ok(()),
            Ok(dono) => Err(Erro::TravaPerdida { dono }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Err(Erro::TravaPerdida { dono: None }),
            Err(e) => Err(Erro::io(Operacao::Ler, &self.caminho, e)),
        }
    }

    /// Atualiza o sinal de vida: relê e confirma que a trava ainda é nossa, grava um
    /// temporário sincronizado e o troca por cima com `rename` (atômico). Recusa com
    /// [`Erro::TravaPerdida`] se outra sessão assumiu. Se a sessão está sem o bloqueio de
    /// vida (dono anterior vivo, ou erro passageiro), tenta de novo obtê-lo.
    pub(crate) fn renovar(&mut self) -> Result<(), Erro> {
        self.conferir()?;
        if self.viva.is_none()
            && let Ok(Bloqueio::Obtido { arquivo, .. }) = bloquear_viva(&self.caminho_viva)
        {
            self.viva = Some(arquivo);
        }
        let mut novos = self.dados.clone();
        novos.sinal_de_vida = DataHora::de_system_time(self.relogio.agora());
        let temporario = com_sufixo(&self.caminho, &format!(".{}.tmp", Uuid::new_v4().simple()));
        escrever_arquivo(&temporario, &novos)
            .map_err(|e| Erro::io(Operacao::Gravar, &temporario, e))
            .inspect_err(|_| disco::remover_sem_erro(self.relogio.as_ref(), &temporario))?;
        // Última conferência antes de trocar: uma assunção que aconteceu enquanto o
        // temporário era gravado não é desfeita pela renovação.
        let trocar = self.conferir().and_then(|()| {
            disco::renomear(self.relogio.as_ref(), &temporario, &self.caminho)
                .map_err(|e| Erro::io(Operacao::Renomear, &temporario, e))
        });
        if let Err(e) = trocar {
            disco::remover_sem_erro(self.relogio.as_ref(), &temporario);
            return Err(e);
        }
        self.dados = novos;
        Ok(())
    }

    /// Marca a trava como perdida: solta o bloqueio de vida (para quem assumiu poder
    /// obtê-lo) sem apagar nada, porque nada mais é nosso.
    pub(crate) fn perdida(&mut self) {
        self.viva = None;
        self.liberada = true;
    }

    /// Solta a trava: apaga `.trava` e `.trava.viva` se ainda for desta sessão.
    pub(crate) fn soltar(mut self) {
        self.soltar_agora();
    }

    fn soltar_agora(&mut self) {
        if self.liberada {
            return;
        }
        self.liberada = true;
        let relogio = self.relogio.as_ref();
        if self.conferir().is_ok() {
            // O arquivo de vida só é apagado enquanto o bloqueio ainda é nosso: assim ninguém
            // trava um arquivo que estamos prestes a apagar.
            disco::remover_sem_erro(relogio, &self.caminho);
            if self.viva.is_some() {
                disco::remover_sem_erro(relogio, &self.caminho_viva);
            }
        }
        // Fechar o descritor solta o bloqueio do sistema.
        self.viva = None;
    }
}

impl Drop for Trava {
    fn drop(&mut self) {
        self.soltar_agora();
    }
}

/// Toma a trava existente: renomeia para um nome único, confere que o que saiu era a trava
/// esperada, cria a nossa, relê e confirma. Nunca apaga a trava de outro para criar a
/// nossa em seguida.
fn tomar(
    caminho: &Path,
    viva: Option<File>,
    esperado: Option<Uuid>,
    id_sessao: Uuid,
    identidade: &Identidade,
    relogio: &Arc<dyn Relogio>,
    limite_abandono: Duration,
) -> Result<Tomada, Erro> {
    let antiga = com_sufixo(caminho, &format!(".{}.antiga", Uuid::new_v4().simple()));
    let rel = relogio.as_ref();
    let perdeu = |viva: Option<File>| -> Result<Tomada, Erro> {
        drop(viva); // quem ganhou precisa poder obter o bloqueio
        let alheia = examinar(caminho, rel, limite_abandono, Vida::Desconhecida)?
            .unwrap_or_else(|| sem_trava(caminho, Vida::Desconhecida));
        Ok(Tomada::Perdeu(alheia))
    };
    let renomeada = match disco::renomear(rel, caminho, &antiga) {
        Ok(()) => true,
        // Outra sessão levou antes de nós.
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => return Err(Erro::io(Operacao::Renomear, caminho, e)),
    };
    if renomeada {
        // O que saiu precisa ser o que esperávamos: entre a consulta e o `rename` outra
        // sessão pode ter assumido, e então levamos a trava nova dela. Devolve-se (sem
        // sobrescrever nada: `hard_link` falha se o nome já existe).
        let saiu = ler_dados(&antiga, rel).ok().map(|d| d.map(|d| d.id_sessao));
        if saiu != Some(esperado) {
            // Se já há outra trava no lugar (de quem chegou depois), essa é a vencedora.
            let _ = fs::hard_link(&antiga, caminho);
            disco::remover_sem_erro(rel, &antiga);
            return perdeu(viva);
        }
    }
    let agora = DataHora::de_system_time(relogio.agora());
    let criada = match criar_arquivo(caminho, id_sessao, identidade, rel, agora) {
        Ok(c) => c,
        Err(e) => {
            if renomeada && !caminho.exists() {
                // Falhou de verdade: devolve a trava que tirou do lugar.
                let _ = fs::hard_link(&antiga, caminho);
            }
            disco::remover_sem_erro(rel, &antiga);
            return Err(e);
        }
    };
    if renomeada {
        disco::remover_sem_erro(rel, &antiga);
    }
    let Some(dados) = criada else {
        // Outra sessão criou a dela antes: devolve os dados do vencedor.
        return perdeu(viva);
    };
    // Relê e confirma: se outra sessão sobrescreveu a nossa, perdemos.
    match ler_dados(caminho, rel) {
        Ok(Some(d)) if d.id_sessao == id_sessao => {}
        _ => return perdeu(viva),
    }
    Ok(Tomada::Ganhou(Trava::nova(caminho, viva, dados, relogio)))
}

/// Cria `.trava` com `create_new`: escreve, sincroniza com o disco e fecha. `None` se já
/// existe.
fn criar_arquivo(
    caminho: &Path,
    id_sessao: Uuid,
    identidade: &Identidade,
    relogio: &dyn Relogio,
    agora: DataHora,
) -> Result<Option<DadosTrava>, Erro> {
    let dados = DadosTrava {
        usuario: identidade.usuario.clone(),
        maquina: identidade.maquina.clone(),
        pid: identidade.pid,
        id_sessao,
        aberto_em: agora,
        sinal_de_vida: agora,
    };
    match escrever_arquivo(caminho, &dados) {
        Ok(()) => Ok(Some(dados)),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(None),
        Err(e) => {
            // O arquivo pode ter ficado pela metade: era nosso (o `create_new` deu certo).
            disco::remover_sem_erro(relogio, caminho);
            Err(Erro::io(Operacao::Criar, caminho, e))
        }
    }
}

/// `create_new` + conteúdo + `sync_all` + fechar. `AlreadyExists` se o arquivo existe. Se a
/// escrita falhar depois de criar, apaga o que criou.
fn escrever_arquivo(caminho: &Path, dados: &DadosTrava) -> io::Result<()> {
    let mut texto = serde_json::to_vec_pretty(dados).map_err(io::Error::other)?;
    texto.push(b'\n');
    let mut arquivo = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(caminho)?;
    let resultado = arquivo.write_all(&texto).and_then(|()| arquivo.sync_all());
    drop(arquivo);
    if resultado.is_err() {
        let _ = fs::remove_file(caminho);
    }
    resultado
}

/// Tenta o bloqueio exclusivo de `.trava.viva`, criando o arquivo se não existir.
pub(crate) fn bloquear_viva(caminho: &Path) -> Result<Bloqueio, Erro> {
    // Repete só se o arquivo some entre o `create_new` e a abertura (o dono largou agora).
    for _ in 0..3 {
        let (arquivo, nova) = match OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(caminho)
        {
            Ok(f) => (f, true),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                match OpenOptions::new().read(true).open(caminho) {
                    Ok(f) => (f, false),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                    Err(e) => return Err(Erro::io(Operacao::Ler, caminho, e)),
                }
            }
            Err(e) => return Err(Erro::io(Operacao::Criar, caminho, e)),
        };
        return Ok(match classificar(arquivo.try_lock()) {
            Classe::Obtido => Bloqueio::Obtido { arquivo, nova },
            Classe::Ocupado => Bloqueio::Ocupado,
            Classe::Indisponivel => {
                if nova {
                    drop(arquivo);
                    let _ = fs::remove_file(caminho);
                }
                Bloqueio::Indisponivel
            }
        });
    }
    Ok(Bloqueio::Indisponivel)
}

/// Só consulta um arquivo de vida, sem criar nada: `None` se o arquivo não existe (ninguém
/// segura). Conseguindo o bloqueio, solta em seguida ([`Vida::Morta`]).
pub(crate) fn consultar_vida(caminho: &Path) -> Result<Option<Vida>, Erro> {
    let arquivo = match OpenOptions::new().read(true).open(caminho) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Erro::io(Operacao::Ler, caminho, e)),
    };
    Ok(Some(match classificar(arquivo.try_lock()) {
        Classe::Obtido => {
            let _ = arquivo.unlock();
            Vida::Morta
        }
        Classe::Ocupado => Vida::Viva,
        Classe::Indisponivel => Vida::Desconhecida,
    }))
}

/// O que o resultado de `try_lock` diz.
#[derive(Debug, PartialEq, Eq)]
enum Classe {
    Obtido,
    /// Outro processo (ou outro descritor) segura o bloqueio: está vivo.
    Ocupado,
    /// O sistema de arquivos não suporta bloqueio (ou falhou por outro motivo): não dá para
    /// saber.
    Indisponivel,
}

fn classificar(resultado: Result<(), TryLockError>) -> Classe {
    match resultado {
        Ok(()) => Classe::Obtido,
        Err(TryLockError::WouldBlock) => Classe::Ocupado,
        Err(TryLockError::Error(_)) => Classe::Indisponivel,
    }
}

/// Lê os dados da trava. `Ok(None)` se o arquivo existe mas está vazio ou ilegível. Repete
/// em acesso negado passageiro (a trava é trocada por `rename` a cada renovação).
fn ler_dados(caminho: &Path, relogio: &dyn Relogio) -> io::Result<Option<DadosTrava>> {
    let bytes = disco::com_tentativas(relogio, || {
        let mut bytes = Vec::new();
        File::open(caminho)?.take(1 << 20).read_to_end(&mut bytes)?;
        Ok(bytes)
    })?;
    Ok(serde_json::from_slice(&bytes).ok())
}

/// Os dados e a data de modificação de `.trava`; `None` se o arquivo não existe.
struct Lida {
    dados: Option<DadosTrava>,
    modificada: Option<SystemTime>,
}

fn ler_trava(caminho: &Path, relogio: &dyn Relogio) -> Result<Option<Lida>, Erro> {
    let dados = match ler_dados(caminho, relogio) {
        Ok(d) => d,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Erro::io(Operacao::Ler, caminho, e)),
    };
    let modificada = fs::metadata(caminho).and_then(|m| m.modified()).ok();
    Ok(Some(Lida { dados, modificada }))
}

/// Trava que ainda não tem arquivo (sessão no meio da criação).
fn sem_trava(caminho: &Path, vida: Vida) -> TravaAlheia {
    TravaAlheia {
        caminho: caminho.to_owned(),
        dados: None,
        vida,
        idade_do_sinal: None,
        provavelmente_abandonada: false,
    }
}

/// Consulta uma trava existente. `None` se o arquivo não existe.
fn examinar(
    caminho: &Path,
    relogio: &dyn Relogio,
    limite_abandono: Duration,
    vida: Vida,
) -> Result<Option<TravaAlheia>, Erro> {
    let Some(lida) = ler_trava(caminho, relogio)? else {
        return Ok(None);
    };
    let sonda = sonda_do_servidor(caminho, relogio);
    let idade = calcular_idade(
        lida.modificada,
        lida.dados.as_ref().map(|d| d.sinal_de_vida),
        relogio.agora(),
        sonda,
    );
    Ok(Some(TravaAlheia {
        caminho: caminho.to_owned(),
        dados: lida.dados,
        vida,
        idade_do_sinal: idade,
        provavelmente_abandonada: idade.is_some_and(|i| i.duracao > limite_abandono),
    }))
}

/// A hora do servidor de arquivos agora: a data de modificação de um arquivo vazio recém
/// criado na pasta da trava, apagado em seguida.
fn sonda_do_servidor(trava: &Path, relogio: &dyn Relogio) -> io::Result<SystemTime> {
    let sonda = com_sufixo(trava, &format!(".{}.sonda", Uuid::new_v4().simple()));
    let arquivo = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&sonda)?;
    let hora = arquivo.metadata().and_then(|m| m.modified());
    drop(arquivo);
    disco::remover_sem_erro(relogio, &sonda);
    hora
}

/// Idade do sinal de vida. Com a hora do servidor (`sonda`) e a data de modificação da
/// trava, é a diferença entre as duas, sem relógio local no meio. Sem a sonda, cai para o
/// relógio local (`agora_local`) e a idade sai marcada como aproximada. Sem data de
/// modificação usa o sinal de vida gravado na trava.
fn calcular_idade(
    modificada: Option<SystemTime>,
    sinal_gravado: Option<DataHora>,
    agora_local: SystemTime,
    sonda: io::Result<SystemTime>,
) -> Option<IdadeDoSinal> {
    if let (Some(m), Ok(s)) = (modificada, &sonda) {
        return Some(IdadeDoSinal {
            duracao: s.duration_since(m).unwrap_or(Duration::ZERO),
            aproximada: false,
        });
    }
    let sinal = modificada.or_else(|| sinal_gravado.and_then(DataHora::para_system_time))?;
    Some(IdadeDoSinal {
        duracao: agora_local.duration_since(sinal).unwrap_or(Duration::ZERO),
        aproximada: true,
    })
}

#[cfg(test)]
mod testes {
    use std::time::UNIX_EPOCH;

    use super::*;

    fn em(s: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(s)
    }

    #[test]
    fn idade_vem_do_relogio_do_servidor_e_nao_do_local() {
        // O relógio local está uma hora adiantado: não conta.
        let idade = calcular_idade(Some(em(1000)), None, em(1000 + 3600 + 400), Ok(em(1400)));
        assert_eq!(
            idade,
            Some(IdadeDoSinal {
                duracao: Duration::from_secs(400),
                aproximada: false
            })
        );
    }

    #[test]
    fn sem_sonda_usa_o_relogio_local_e_marca_aproximada() {
        let falha = || Err(io::Error::from(io::ErrorKind::PermissionDenied));
        let idade = calcular_idade(Some(em(1000)), None, em(1500), falha());
        assert_eq!(
            idade,
            Some(IdadeDoSinal {
                duracao: Duration::from_secs(500),
                aproximada: true
            })
        );
        // Sem data de modificação, usa o sinal de vida gravado.
        let idade = calcular_idade(None, Some(DataHora::de_segundos(1200)), em(1500), falha());
        assert_eq!(
            idade,
            Some(IdadeDoSinal {
                duracao: Duration::from_secs(300),
                aproximada: true
            })
        );
        // Nada para medir.
        assert_eq!(calcular_idade(None, None, em(1500), falha()), None);
        // Relógio local atrasado: zero, nunca negativo.
        let idade = calcular_idade(Some(em(2000)), None, em(1500), falha()).unwrap();
        assert_eq!(idade.duracao, Duration::ZERO);
    }

    #[test]
    fn bloqueio_tem_tres_resultados_e_o_nao_suportado_nao_e_ocupado() {
        assert_eq!(classificar(Ok(())), Classe::Obtido);
        assert_eq!(classificar(Err(TryLockError::WouldBlock)), Classe::Ocupado);
        for tipo in [
            io::ErrorKind::Unsupported,
            io::ErrorKind::PermissionDenied,
            io::ErrorKind::Other,
        ] {
            assert_eq!(
                classificar(Err(TryLockError::Error(io::Error::from(tipo)))),
                Classe::Indisponivel,
                "{tipo:?}"
            );
        }
    }

    #[test]
    fn sonda_real_cria_e_apaga_o_arquivo() {
        let dir = std::env::temp_dir().join(format!("arquivo-sonda-{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        let hora = sonda_do_servidor(&dir.join("x.trava"), &crate::RelogioSistema).unwrap();
        assert!(hora.elapsed().unwrap_or_default() < Duration::from_secs(60));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "sonda apagada");
        // Pasta que não existe: a sonda falha e a idade cai para o relógio local.
        assert!(sonda_do_servidor(&dir.join("nada/x.trava"), &crate::RelogioSistema).is_err());
        let _ = fs::remove_dir_all(dir);
    }
}
