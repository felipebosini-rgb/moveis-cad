//! O projeto aberto no programa: a [`Sessao`] (editor) ligada ao [`Documento`] (arquivo
//! `.axarq`). Sem Slint: toda a lógica de abrir, salvar, recuperar e fechar mora aqui e é
//! testada com arquivos reais.
//!
//! # Quem faz o quê
//!
//! - A sessão **fila** os registros aplicados ao projeto (transação, desfazer, refazer) e guarda
//!   os bytes das decorações importadas. [`ProjetoAberto::drenar`] os entrega ao documento
//!   (`Documento::registrar`, e antes `adicionar_recurso` para os recursos novos).
//! - Salvar entrega ao documento os recursos novos e o projeto inteiro
//!   (`Documento::salvar`); os registros que ainda estavam na fila já estão no arquivo gravado e
//!   são **descartados** (entregá-los depois à recuperação a estragaria).
//! - Uma thread de trabalho ([`Vigia`]) sincroniza a recuperação a cada ~2 s e renova a trava a
//!   cada minuto, com o documento atrás de um `Mutex`. A thread da interface nunca espera por
//!   ela para editar: usa `try_lock` e deixa a fila para o próximo tique. Só salvar, abrir e
//!   fechar esperam o `Mutex` (é a pessoa que pediu).
//!
//! # Modo só leitura
//!
//! A sessão recusa editar ([`Sessao::definir_somente_leitura`]) e [`ProjetoAberto::salvar`]
//! recusa; "salvar como" em outro caminho funciona e passa a editar lá.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, TryLockError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use arquivo::{
    Aberto, Abertura, Aviso, Configuracao, DadosTrava, DataHora, Documento, Erro, FalhaAoRecuperar,
    RecuperacaoPendente, SituacaoRecuperacao, TravaAlheia, Vida,
};
use editor::{LimitesDeDecoracao, PuloDeModelo, Sessao};
use importador::Acompanhamento;
use modelo::Projeto;

/// Intervalo entre as sincronizações da recuperação (o pacote `arquivo` só sincroniza de fato
/// quando o intervalo configurado dele vence).
pub const INTERVALO_SINCRONIZACAO: Duration = Duration::from_secs(2);
/// Intervalo entre as renovações da trava.
pub const INTERVALO_TRAVA: Duration = Duration::from_secs(60);

/// Folga que o limite total de decorações deixa para a miniatura do projeto (o pacote `arquivo`
/// a soma ao total, além de uma parte do JSON).
const FOLGA_DA_MINIATURA: u64 = 8 << 20;

/// O que o arquivo do projeto aceita de decorações, a partir dos limites do pacote `arquivo`
/// (o editor não o conhece): o mesmo teto por recurso e o total sem a folga do JSON e da
/// miniatura, que o pacote já reserva ao conferir o total.
pub fn limites_de_decoracao(cfg: &Configuracao) -> LimitesDeDecoracao {
    let l = &cfg.limites;
    let folga_do_json = (l.max_total / 8).min(l.max_total_json);
    LimitesDeDecoracao {
        por_decoracao: l.max_entrada,
        total: l
            .max_total
            .saturating_sub(folga_do_json)
            .saturating_sub(FOLGA_DA_MINIATURA),
    }
}

/// O documento compartilhado com a thread de trabalho. `None`: já foi fechado.
type Compartilhado = Arc<Mutex<Option<Documento>>>;

/// Eventos da thread de trabalho, cada um com a época do documento em que nasceu (sobe a cada
/// "salvar como": o que nasceu antes diz respeito ao arquivo anterior).
type Fila = Arc<Mutex<Vec<(u64, Evento)>>>;

fn travar(doc: &Compartilhado) -> MutexGuard<'_, Option<Documento>> {
    doc.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Algo que a thread de trabalho (ou uma entrega ao arquivo) descobriu e que a interface
/// precisa mostrar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Evento {
    /// Outra pessoa assumiu o projeto (ou a trava sumiu): o que for gravado aqui não vale mais
    /// no arquivo original; só "salvar como" em outro caminho.
    TravaPerdida { dono: Option<DadosTrava> },
    /// Aviso tipado do pacote `arquivo` (salvamento automático parou, por exemplo).
    Aviso(Aviso),
    /// Erro de disco ao sincronizar, renovar a trava ou registrar uma alteração.
    Erro(String),
}

// ------------------------------------------------------------------------------------------
// Thread de trabalho.
// ------------------------------------------------------------------------------------------

/// A thread que sincroniza a recuperação e renova a trava. Parar é só sinalizar: a thread
/// acaba sozinha (no pior caso, depois de uma sincronização de poucos milissegundos).
struct Vigia {
    parar: Arc<(Mutex<bool>, Condvar)>,
    fio: Option<JoinHandle<()>>,
}

impl Vigia {
    fn iniciar(
        doc: Compartilhado,
        eventos: Fila,
        perda_avisada: Arc<AtomicBool>,
        epoca: Arc<AtomicU64>,
        sincronizar_cada: Duration,
        renovar_cada: Duration,
    ) -> Self {
        let parar = Arc::new((Mutex::new(false), Condvar::new()));
        let parar_no_fio = Arc::clone(&parar);
        let eventos_do_erro = Arc::clone(&eventos);
        let epoca_do_erro = Arc::clone(&epoca);
        let fio = std::thread::Builder::new()
            .name("axarq-vigia".into())
            .spawn(move || {
                let mut proxima_renovacao = Instant::now() + renovar_cada;
                loop {
                    {
                        let (parado, aviso) = &*parar_no_fio;
                        let guarda = parado.lock().unwrap_or_else(|e| e.into_inner());
                        let (guarda, _) = aviso
                            .wait_timeout_while(guarda, sincronizar_cada, |p| !*p)
                            .unwrap_or_else(|e| e.into_inner());
                        if *guarda {
                            return;
                        }
                    }
                    // A interface está salvando ou abrindo: pula este tique.
                    let mut guarda = match doc.try_lock() {
                        Ok(g) => g,
                        Err(TryLockError::WouldBlock) => continue,
                        Err(TryLockError::Poisoned(e)) => e.into_inner(),
                    };
                    let Some(d) = guarda.as_mut() else { return };
                    // Lida com o documento em mãos: um "salvar como" sobe a época com ele preso.
                    let nascida_em = epoca.load(Ordering::SeqCst);
                    let mut novos = Vec::new();
                    let mut resultados = vec![d.sincronizar_se_vencido()];
                    if Instant::now() >= proxima_renovacao {
                        proxima_renovacao = Instant::now() + renovar_cada;
                        resultados.push(d.renovar_trava());
                    }
                    for r in resultados {
                        match r {
                            Ok(()) => {}
                            Err(Erro::TravaPerdida { dono }) => {
                                if !perda_avisada.swap(true, Ordering::SeqCst) {
                                    novos.push(Evento::TravaPerdida { dono });
                                }
                            }
                            Err(e) => novos.push(Evento::Erro(e.to_string())),
                        }
                    }
                    novos.extend(d.tomar_avisos().into_iter().map(Evento::Aviso));
                    drop(guarda);
                    if !novos.is_empty() {
                        eventos
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .extend(novos.into_iter().map(|e| (nascida_em, e)));
                    }
                }
            })
            .map_err(|e| {
                // Sem a thread não há salvamento automático nem renovação da trava: em cerca de
                // 5 minutos outra sessão veria o projeto como abandonado.
                eventos_do_erro
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push((
                        epoca_do_erro.load(Ordering::SeqCst),
                        Evento::Erro(format!(
                            "o salvamento automático e a renovação da trava não puderam começar: {e}"
                        )),
                    ));
            })
            .ok();
        Vigia { parar, fio }
    }

    fn sinalizar(&self) {
        let (parado, aviso) = &*self.parar;
        *parado.lock().unwrap_or_else(|e| e.into_inner()) = true;
        aviso.notify_all();
    }

    /// Para e espera a thread acabar (no pior caso, o fim de uma sincronização).
    fn parar_e_esperar(mut self) {
        self.sinalizar();
        if let Some(f) = self.fio.take() {
            let _ = f.join();
        }
    }
}

impl Drop for Vigia {
    fn drop(&mut self) {
        self.sinalizar();
    }
}

// ------------------------------------------------------------------------------------------
// O projeto aberto.
// ------------------------------------------------------------------------------------------

/// A sessão de edição ligada ao arquivo.
pub struct ProjetoAberto {
    pub sessao: Sessao,
    documento: Compartilhado,
    vigia: Option<Vigia>,
    eventos: Fila,
    /// Sobe a cada "salvar como" que dá certo (ver [`Fila`]).
    epoca: Arc<AtomicU64>,
    /// Os recursos que o documento já tem, por nome (`<hash>.<ext>`, como na tabela `recursos`
    /// do projeto), com o tamanho em bytes: é o que ele retém na memória e soma no total.
    entregues: HashMap<String, u64>,
    /// Decorações (por hash) cuja falha ao entregar ao arquivo já foi dita: não repete a cada
    /// tique.
    falhas_avisadas: HashSet<String>,
    /// A thread de trabalho já avisou a perda da trava (ou `drenar` descobriu): volta a `false`
    /// quando um "salvar como" dá ao documento uma trava nova, para a próxima perda ser dita.
    perda_avisada: Arc<AtomicBool>,
    /// O que não foi para o arquivo na última gravação (decorações que o arquivo recusou).
    problemas_ao_salvar: Vec<String>,
    cfg: Configuracao,
    caminho: Option<PathBuf>,
    somente_leitura: bool,
    salvo_em: Option<Instant>,
    trava_perdida: bool,
    /// O documento ainda existe (não foi encerrado).
    aberto: bool,
    sincronizar_cada: Duration,
    renovar_cada: Duration,
}

impl std::fmt::Debug for ProjetoAberto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProjetoAberto")
            .field("caminho", &self.caminho)
            .field("somente_leitura", &self.somente_leitura)
            .field("alterado", &self.sessao.alterado())
            .finish_non_exhaustive()
    }
}

/// O resultado de abrir um arquivo.
#[derive(Debug)]
pub enum Aberta {
    /// Abriu; com os textos dos avisos da abertura.
    Pronta(Box<ProjetoAberto>, Vec<String>),
    /// Outra sessão está com o projeto: quem decide é a pessoa.
    Travada(Box<TravaAlheia>),
    /// Há alterações não salvas de uma sessão anterior: recuperar ou descartar.
    Recuperacao(Box<RecuperacaoPendente>),
}

/// Por que uma recuperação não resultou num projeto aberto.
#[derive(Debug)]
pub enum FalhaRecuperacao {
    /// Erro de disco: a recuperação continua pendente (tentar de novo, ou descartar).
    Disco {
        pendente: Box<RecuperacaoPendente>,
        erro: Erro,
    },
}

/// Para as aberturas sem cancelamento (o `Acompanhamento` padrão nunca cancela): tira o `Option`.
fn sem_cancelamento<T>(resultado: Option<T>) -> T {
    resultado.expect("o Acompanhamento padrão não cancela a abertura")
}

impl ProjetoAberto {
    fn montar(
        sessao: Sessao,
        documento: Option<Documento>,
        cfg: &Configuracao,
        entregues: HashMap<String, u64>,
    ) -> Self {
        let caminho = documento
            .as_ref()
            .and_then(|d| d.caminho().map(Path::to_path_buf));
        let somente_leitura = documento.as_ref().is_some_and(Documento::somente_leitura);
        let mut p = ProjetoAberto {
            sessao,
            documento: Arc::new(Mutex::new(documento)),
            vigia: None,
            eventos: Arc::new(Mutex::new(Vec::new())),
            epoca: Arc::new(AtomicU64::new(0)),
            entregues,
            falhas_avisadas: HashSet::new(),
            perda_avisada: Arc::new(AtomicBool::new(false)),
            problemas_ao_salvar: Vec::new(),
            cfg: cfg.clone(),
            caminho,
            somente_leitura,
            salvo_em: None,
            trava_perdida: false,
            aberto: true,
            sincronizar_cada: INTERVALO_SINCRONIZACAO,
            renovar_cada: INTERVALO_TRAVA,
        };
        p.sessao.definir_somente_leitura(somente_leitura);
        p.sessao.definir_acervo(crate::acervo_app::instalado());
        p.sessao
            .definir_limites_de_decoracao(Some(limites_de_decoracao(cfg)));
        p.informar_retidos();
        p.iniciar_vigia();
        p
    }

    /// Diz à sessão quanto o documento retém de cada recurso, para o teto das importações
    /// descontar o que ele guarda e o projeto não cita (importações desfeitas, que saem quando o
    /// projeto é salvo).
    fn informar_retidos(&mut self) {
        let retidos: BTreeMap<String, u64> = self
            .entregues
            .iter()
            .map(|(nome, bytes)| {
                let hash = nome.split('.').next().unwrap_or(nome);
                (hash.to_string(), *bytes)
            })
            .collect();
        self.sessao.definir_retidos_no_arquivo(retidos);
    }

    fn iniciar_vigia(&mut self) {
        if self.vigia.is_none() && !self.somente_leitura && travar(&self.documento).is_some() {
            self.vigia = Some(Vigia::iniciar(
                Arc::clone(&self.documento),
                Arc::clone(&self.eventos),
                Arc::clone(&self.perda_avisada),
                Arc::clone(&self.epoca),
                self.sincronizar_cada,
                self.renovar_cada,
            ));
        }
    }

    /// Projeto novo, ainda sem arquivo (com recuperação própria). Se o salvamento automático
    /// não pôde ser iniciado, o projeto abre assim mesmo e o texto diz por quê.
    pub fn novo(projeto: Projeto, cfg: &Configuracao) -> (Self, Option<String>) {
        let (documento, aviso) = match Documento::novo(&projeto, cfg.clone()) {
            Ok(d) => (Some(d), None),
            Err(e) => (
                None,
                Some(format!(
                    "O salvamento automático não pôde ser iniciado ({e}). Salve o projeto para não perder o trabalho."
                )),
            ),
        };
        (
            Self::montar(Sessao::com_projeto(projeto), documento, cfg, HashMap::new()),
            aviso,
        )
    }

    /// Ajusta o intervalo da thread de trabalho (só os testes usam intervalos curtos).
    #[cfg(test)]
    fn com_intervalos(mut self, sincronizar: Duration, renovar: Duration) -> Self {
        // Espera a thread antiga acabar: sem isso ela ainda segura o documento um instante.
        if let Some(v) = self.vigia.take() {
            v.parar_e_esperar();
        }
        self.sincronizar_cada = sincronizar;
        self.renovar_cada = renovar;
        self.iniciar_vigia();
        self
    }

    /// A sessão do arquivo aberto, com os textos dos avisos. `None`: cancelada no meio da leitura
    /// dos modelos (o `Aberto` é solto e a trava some).
    fn de_aberto_acompanhado(
        aberto: Aberto,
        cfg: &Configuracao,
        acomp: &Acompanhamento,
        pular: Option<&PuloDeModelo>,
    ) -> Option<(Self, Vec<String>)> {
        let Aberto {
            documento,
            projeto,
            recuperacao,
            avisos,
        } = aberto;
        let (sessao, avisos_do_editor) = Sessao::de_arquivo_com_laudos_e_pulo(
            projeto,
            documento.recursos(),
            documento.laudos(),
            acomp,
            pular,
        )?;
        Some(Self::montar_de_sessao(
            sessao,
            avisos_do_editor,
            documento,
            &recuperacao,
            &avisos,
            cfg,
        ))
    }

    fn montar_de_sessao(
        mut sessao: Sessao,
        avisos_do_editor: Vec<editor::AvisoAoAbrir>,
        documento: Documento,
        recuperacao: &arquivo::SituacaoRecuperacao,
        avisos: &[arquivo::Aviso],
        cfg: &Configuracao,
    ) -> (Self, Vec<String>) {
        // Modelo livre sem geometria tirado ao abrir (B8): fora do histórico e sem marcar o projeto como alterado.
        sessao.tirar_modelos_livres_vazios_ao_abrir();
        if documento.alterado() {
            sessao.marcar_como_alterado();
        }
        let mut textos: Vec<String> = avisos.iter().map(texto_do_aviso).collect();
        textos.extend(avisos_do_editor.iter().map(ToString::to_string));
        if let Some(t) = texto_da_recuperacao(recuperacao) {
            textos.push(t);
        }
        let entregues = documento
            .recursos()
            .iter()
            .map(|(nome, bytes)| (nome.clone(), bytes.len() as u64))
            .collect();
        let mut aberto = Self::montar(sessao, Some(documento), cfg, entregues);
        // Arquivo de antes da numeração fixa: ambientes, móveis e peças sem número ganham o seu
        // agora, para a exportação para a fábrica não recusar o projeto (FB012).
        if aberto.sessao.numerar_pendentes() > 0 {
            textos.push(
                "Este arquivo é de uma versão anterior: ambientes, móveis e peças receberam a numeração fixa que vai nas etiquetas. Salve o projeto para guardá-la."
                    .to_owned(),
            );
        }
        (aberto, textos)
    }

    /// Abre um arquivo para edição.
    #[cfg(test)]
    pub fn abrir(caminho: &Path, cfg: &Configuracao) -> Result<Aberta, Erro> {
        Self::abrir_acompanhado_com_pulo(caminho, cfg, &Acompanhamento::default(), None)
            .map(sem_cancelamento)
    }

    /// Como [`ProjetoAberto::abrir`], com progresso, cancelamento e suporte a [`PuloDeModelo`]
    /// (a abertura em segundo plano). `Ok(None)`: cancelada; o que já se leu é solto e a trava some.
    pub fn abrir_acompanhado_com_pulo(
        caminho: &Path,
        cfg: &Configuracao,
        acomp: &Acompanhamento,
        pular: Option<&PuloDeModelo>,
    ) -> Result<Option<Aberta>, Erro> {
        // Cancelado antes de começar, nem o arquivo é aberto: a trava não é pega.
        if acomp.cancelado() {
            return Ok(None);
        }
        acomp.etapa("Lendo o arquivo", 0);
        let abertura = Documento::abrir(caminho, cfg.clone())?;
        Ok(Self::da_abertura_acompanhada(abertura, cfg, acomp, pular))
    }

    /// Assume a trava de outra sessão (pedido explícito da pessoa) e abre.
    #[cfg(test)]
    pub fn assumir(
        caminho: &Path,
        mostrada: &TravaAlheia,
        cfg: &Configuracao,
    ) -> Result<Aberta, Erro> {
        Self::assumir_acompanhado_com_pulo(caminho, mostrada, cfg, &Acompanhamento::default(), None)
            .map(sem_cancelamento)
    }

    /// Como [`ProjetoAberto::assumir`], com progresso, cancelamento e suporte a [`PuloDeModelo`].
    ///
    /// Os modelos 3D são lidos **antes** de tomar a trava da outra sessão: se o usuário cancelar
    /// durante a abertura, a trava da outra sessão permanece intacta no disco em vez de ser
    /// tomada e apagada em seguida.
    pub fn assumir_acompanhado_com_pulo(
        caminho: &Path,
        mostrada: &TravaAlheia,
        cfg: &Configuracao,
        acomp: &Acompanhamento,
        pular: Option<&PuloDeModelo>,
    ) -> Result<Option<Aberta>, Erro> {
        if acomp.cancelado() {
            return Ok(None);
        }
        acomp.etapa("Lendo o arquivo", 0);
        let aberto_sl = Documento::abrir_somente_leitura(caminho, cfg.clone())?;
        let id_gravacao_sl = aberto_sl.documento.id_gravacao();
        // Projeto, recursos e laudos vêm da mesma leitura. Os laudos entram junto: sem eles a
        // sessão começa com a lista vazia e o próximo salvar apaga os do arquivo.
        let Some((sessao, avisos_do_editor)) = Sessao::de_arquivo_com_laudos_e_pulo(
            aberto_sl.projeto,
            aberto_sl.documento.recursos(),
            aberto_sl.documento.laudos(),
            acomp,
            pular,
        ) else {
            return Ok(None);
        };
        drop(aberto_sl.documento);
        if acomp.cancelado() {
            return Ok(None);
        }
        let abertura = Documento::assumir_trava(caminho, mostrada, cfg.clone())?;
        Ok(match abertura {
            Abertura::Aberto(a) => {
                if id_gravacao_sl.is_some() && a.documento.id_gravacao() == id_gravacao_sl {
                    let (p, textos) = Self::montar_de_sessao(
                        sessao,
                        avisos_do_editor,
                        a.documento,
                        &a.recuperacao,
                        &a.avisos,
                        cfg,
                    );
                    Some(Aberta::Pronta(Box::new(p), textos))
                } else {
                    drop(sessao);
                    Self::de_aberto_acompanhado(*a, cfg, acomp, pular)
                        .map(|(p, textos)| Aberta::Pronta(Box::new(p), textos))
                }
            }
            Abertura::Recuperacao(r) => Some(Aberta::Recuperacao(r)),
            Abertura::Travado(t) => Some(Aberta::Travada(Box::new(t))),
        })
    }

    fn da_abertura_acompanhada(
        abertura: Abertura,
        cfg: &Configuracao,
        acomp: &Acompanhamento,
        pular: Option<&PuloDeModelo>,
    ) -> Option<Aberta> {
        match abertura {
            Abertura::Aberto(a) => Self::de_aberto_acompanhado(*a, cfg, acomp, pular)
                .map(|(p, textos)| Aberta::Pronta(Box::new(p), textos)),
            Abertura::Recuperacao(r) => Some(Aberta::Recuperacao(r)),
            Abertura::Travado(t) => Some(Aberta::Travada(Box::new(t))),
        }
    }

    /// Abre só para leitura (sem trava, sem recuperação).
    #[cfg(test)]
    pub fn abrir_somente_leitura(
        caminho: &Path,
        cfg: &Configuracao,
    ) -> Result<(Self, Vec<String>), Erro> {
        Self::abrir_somente_leitura_acompanhado_com_pulo(
            caminho,
            cfg,
            &Acompanhamento::default(),
            None,
        )
        .map(sem_cancelamento)
    }

    /// Como [`ProjetoAberto::abrir_somente_leitura`], com progresso, cancelamento e suporte a
    /// [`PuloDeModelo`].
    pub fn abrir_somente_leitura_acompanhado_com_pulo(
        caminho: &Path,
        cfg: &Configuracao,
        acomp: &Acompanhamento,
        pular: Option<&PuloDeModelo>,
    ) -> Result<Option<(Self, Vec<String>)>, Erro> {
        if acomp.cancelado() {
            return Ok(None);
        }
        acomp.etapa("Lendo o arquivo", 0);
        let aberto = Documento::abrir_somente_leitura(caminho, cfg.clone())?;
        Ok(Self::de_aberto_acompanhado(aberto, cfg, acomp, pular))
    }

    /// Aplica a recuperação pendente. Se um passo dela não aplica, o projeto abre com o que foi
    /// aplicado e um texto de aviso.
    pub fn recuperar(
        pendente: RecuperacaoPendente,
        cfg: &Configuracao,
    ) -> Result<(Self, Vec<String>), FalhaRecuperacao> {
        Self::recuperar_acompanhado(pendente, cfg, &Acompanhamento::default()).map(sem_cancelamento)
    }

    /// Como [`ProjetoAberto::recuperar`], com progresso e cancelamento. Cancelado antes de
    /// aplicar, a recuperação não é tocada. Cancelado depois, ela já foi reescrita pelo pacote
    /// `arquivo` (os registros continuam no arquivo de recuperação) e volta a ser oferecida.
    pub fn recuperar_acompanhado(
        pendente: RecuperacaoPendente,
        cfg: &Configuracao,
        acomp: &Acompanhamento,
    ) -> Result<Option<(Self, Vec<String>)>, FalhaRecuperacao> {
        Self::recuperar_acompanhado_com_pulo(pendente, cfg, acomp, None)
    }

    /// Como [`ProjetoAberto::recuperar_acompanhado`], aceitando [`PuloDeModelo`].
    pub fn recuperar_acompanhado_com_pulo(
        pendente: RecuperacaoPendente,
        cfg: &Configuracao,
        acomp: &Acompanhamento,
        pular: Option<&PuloDeModelo>,
    ) -> Result<Option<(Self, Vec<String>)>, FalhaRecuperacao> {
        if acomp.cancelado() {
            return Ok(None);
        }
        acomp.etapa("Aplicando a recuperação", 0);
        match pendente.aplicar() {
            Ok(aberto) => Ok(Self::de_aberto_acompanhado(aberto, cfg, acomp, pular)),
            Err(FalhaAoRecuperar::Disco { pendente, erro }) => {
                Err(FalhaRecuperacao::Disco { pendente, erro })
            }
            Err(FalhaAoRecuperar::PassoNaoAplicou {
                aberto,
                passo,
                aplicados,
                erro,
            }) => Ok(Self::de_aberto_acompanhado(*aberto, cfg, acomp, pular).map(|(p, mut textos)| {
                textos.push(format!(
                    "A recuperação parou no passo {passo} ({aplicados} aplicados): {erro}. O arquivo de recuperação original foi guardado de lado."
                ));
                (p, textos)
            })),
        }
    }

    /// Descarta a recuperação pendente e abre o projeto como está gravado.
    #[cfg(test)]
    pub fn descartar_recuperacao(
        pendente: RecuperacaoPendente,
        cfg: &Configuracao,
    ) -> Result<(Self, Vec<String>), FalhaRecuperacao> {
        Self::descartar_recuperacao_acompanhado_com_pulo(
            pendente,
            cfg,
            &Acompanhamento::default(),
            None,
        )
        .map(sem_cancelamento)
    }

    /// Como [`ProjetoAberto::descartar_recuperacao`], com progresso, cancelamento e suporte a
    /// [`PuloDeModelo`]. O arquivo de recuperação já foi renomeado de lado (`.descartada-<data>`)
    /// quando a leitura é cancelada.
    pub fn descartar_recuperacao_acompanhado_com_pulo(
        pendente: RecuperacaoPendente,
        cfg: &Configuracao,
        acomp: &Acompanhamento,
        pular: Option<&PuloDeModelo>,
    ) -> Result<Option<(Self, Vec<String>)>, FalhaRecuperacao> {
        if acomp.cancelado() {
            return Ok(None);
        }
        acomp.etapa("Descartando a recuperação", 0);
        match pendente.descartar() {
            Ok(aberto) => Ok(Self::de_aberto_acompanhado(aberto, cfg, acomp, pular)),
            Err(FalhaAoRecuperar::Disco { pendente, erro }) => {
                Err(FalhaRecuperacao::Disco { pendente, erro })
            }
            Err(FalhaAoRecuperar::PassoNaoAplicou { aberto, .. }) => {
                Ok(Self::de_aberto_acompanhado(*aberto, cfg, acomp, pular))
            }
        }
    }

    // ---------------------------------------------------------------- leitura

    pub fn caminho(&self) -> Option<&Path> {
        self.caminho.as_deref()
    }

    pub fn somente_leitura(&self) -> bool {
        self.somente_leitura
    }

    /// Há alteração sem gravar.
    pub fn alterado(&self) -> bool {
        self.sessao.alterado()
    }

    /// A trava foi perdida: só "salvar como" em outro caminho grava.
    pub fn trava_perdida(&self) -> bool {
        self.trava_perdida
    }

    /// Outra sessão assumiu o projeto (a gravação descobriu antes da thread de trabalho).
    pub fn marcar_trava_perdida(&mut self) {
        self.trava_perdida = true;
    }

    /// "Salvar" vale: não é só leitura e a trava ainda é nossa. (Sem arquivo ainda, salvar
    /// pede o nome, como "salvar como".)
    pub fn pode_salvar(&self) -> bool {
        !self.somente_leitura && !self.trava_perdida
    }

    /// Nome para mostrar: o do arquivo, ou o nome do projeto enquanto não tem arquivo.
    pub fn nome(&self) -> String {
        match &self.caminho {
            Some(c) => c.file_name().map_or_else(
                || c.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            ),
            None => self.sessao.projeto().meta().nome.clone(),
        }
    }

    /// O estado do arquivo em texto verdadeiro: o que há de não gravado, ou há quanto tempo
    /// gravou. (O programa não conhece o fuso do usuário sem dependência nova, por isso o
    /// tempo é relativo e não uma hora do relógio.)
    pub fn estado_em_texto(&self, agora: Instant) -> String {
        let mut partes: Vec<String> = Vec::new();
        if self.somente_leitura {
            partes.push("somente leitura".into());
        }
        if self.trava_perdida {
            partes.push("outra pessoa assumiu o projeto".into());
        }
        if self.sessao.alterado() {
            partes.push("alterações não salvas".into());
        } else if let Some(t) = self.salvo_em {
            partes.push(texto_salvo_ha(agora.saturating_duration_since(t)));
        } else if self.caminho.is_none() {
            partes.push("sem arquivo".into());
        } else if !self.somente_leitura {
            partes.push("sem alterações".into());
        }
        if self.caminho.is_none() && self.sessao.alterado() {
            partes.push("sem arquivo".into());
        }
        partes.join(" · ")
    }

    /// O texto do cabeçalho: `nome · estado`.
    pub fn cabecalho(&self, agora: Instant) -> String {
        format!("{} · {}", self.nome(), self.estado_em_texto(agora))
    }

    /// O título da janela: `nome` (com `*` se há alteração sem gravar) e o nome do programa.
    pub fn titulo_da_janela(&self) -> String {
        format!(
            "{}{} - Axiordos Arq",
            if self.sessao.alterado() { "*" } else { "" },
            self.nome()
        )
    }

    // ---------------------------------------------------------------- entrega ao arquivo

    /// Entrega ao arquivo o que a sessão anotou (recursos novos e registros aplicados). Não
    /// espera pela thread de trabalho: se o documento está ocupado, a fila fica para a próxima
    /// chamada. Devolve o que deu errado.
    pub fn drenar(&mut self) -> Vec<Evento> {
        if !self.sessao.tem_registros_pendentes() {
            return Vec::new();
        }
        let documento = Arc::clone(&self.documento);
        let mut guarda = match documento.try_lock() {
            Ok(g) => g,
            Err(TryLockError::WouldBlock) => return Vec::new(),
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
        };
        let Some(d) = guarda.as_mut() else {
            // Sem documento (o salvamento automático não subiu): nada a entregar, e a fila não
            // pode crescer sem fim.
            let _ = self.sessao.tomar_registros();
            return Vec::new();
        };
        self.entregar_a(d)
    }

    /// Entrega a fila da sessão ao documento `d` (recursos novos antes dos registros).
    fn entregar_a(&mut self, d: &mut Documento) -> Vec<Evento> {
        let mut eventos = Vec::new();
        let falhas = entregar_recursos(&self.sessao, d, &mut self.entregues);
        self.informar_retidos();
        for (hash, texto) in falhas {
            if self.falhas_avisadas.insert(hash) {
                eventos.push(Evento::Erro(texto));
            }
        }
        for registro in self.sessao.tomar_registros() {
            match d.registrar(&registro) {
                Ok(()) => {}
                // A trava passou para outra sessão e a thread de trabalho ainda não viu (ou
                // já viu e a recuperação continuou parada): a pessoa precisa saber, porque
                // o que ela faz agora não está protegido.
                Err(Erro::RecuperacaoInterrompida) => {
                    self.perda_avisada.store(true, Ordering::SeqCst);
                    if !self.trava_perdida {
                        self.trava_perdida = true;
                        eventos.push(Evento::TravaPerdida { dono: None });
                    }
                }
                Err(e) => eventos.push(Evento::Erro(e.to_string())),
            }
        }
        eventos.extend(d.tomar_avisos().into_iter().map(Evento::Aviso));
        eventos
    }

    /// O que a thread de trabalho encontrou desde a última chamada.
    pub fn tomar_eventos(&mut self) -> Vec<Evento> {
        let tomados = std::mem::take(&mut *self.eventos.lock().unwrap_or_else(|e| e.into_inner()));
        let epoca = self.epoca.load(Ordering::SeqCst);
        // Perda de trava e avisos de um arquivo que já foi trocado por um "salvar como" são
        // falso alarme para o arquivo novo; erros de disco continuam valendo.
        let eventos: Vec<Evento> = tomados
            .into_iter()
            .filter(|(nascida_em, e)| *nascida_em == epoca || matches!(e, Evento::Erro(_)))
            .map(|(_, e)| e)
            .collect();
        if eventos
            .iter()
            .any(|e| matches!(e, Evento::TravaPerdida { .. }))
        {
            self.trava_perdida = true;
        }
        eventos
    }

    // ---------------------------------------------------------------- salvar

    /// Salva no arquivo atual.
    ///
    /// # Erros
    ///
    /// [`ErroAoSalvar`]: [`Erro::SomenteLeitura`], [`Erro::SemCaminho`], [`Erro::TravaPerdida`] e
    /// [`Erro::Gravacao`] (com [`Erro::ArquivoMudouPorFora`] dentro): a interface oferece
    /// "salvar como". Nada do arquivo anterior é substituído em nenhum deles.
    pub fn salvar(&mut self) -> Result<Vec<Aviso>, ErroAoSalvar> {
        self.gravar(None)
    }

    /// Salva em outro caminho e passa a editar lá (inclusive depois de abrir só para leitura
    /// ou de perder a trava).
    pub fn salvar_como(&mut self, destino: &Path) -> Result<Vec<Aviso>, ErroAoSalvar> {
        let avisos = self.gravar(Some(destino))?;
        self.caminho = Some(destino.to_path_buf());
        self.somente_leitura = false;
        self.trava_perdida = false;
        self.sessao.definir_somente_leitura(false);
        self.iniciar_vigia();
        Ok(avisos)
    }

    /// Grava uma cópia de segurança independente em `destino` (por exemplo,
    /// `<nome>.antes-da-faxina.axarq`) com o estado atual da sessão, sem alterar o arquivo aberto,
    /// a trava nem a recuperação.
    pub fn salvar_copia_de_seguranca(&mut self, destino: &Path) -> Result<(), ErroAoSalvar> {
        self.sessao.cancelar_arrasto_decoracao();
        let documento = Arc::clone(&self.documento);
        let mut guarda = travar(&documento);
        if guarda.is_none() {
            *guarda = Some(Documento::novo(self.sessao.projeto(), self.cfg.clone())?);
        }
        let d = guarda.as_mut().expect("documento criado acima");
        let falhas = entregar_recursos(&self.sessao, d, &mut self.entregues);
        // A faxina tira os originais do projeto, e a cópia é onde eles ficam: sem um deles, não grava a
        // cópia incompleta. Falha de outro recurso segue como antes.
        let originais = hashes_dos_originais(&self.sessao);
        if let Some((_, texto)) = falhas.iter().find(|(hash, _)| originais.contains(hash)) {
            return Err(ErroAoSalvar::CopiaIncompleta(format!(
                "a cópia ficaria sem um arquivo original guardado ({texto})"
            )));
        }
        d.definir_laudos(self.sessao.laudos().clone());
        d.gravar_copia(destino, self.sessao.projeto())?;
        Ok(())
    }

    fn gravar(&mut self, destino: Option<&Path>) -> Result<Vec<Aviso>, ErroAoSalvar> {
        self.sessao.cancelar_arrasto_decoracao();
        if destino.is_none() {
            if self.somente_leitura {
                return Err(Erro::SomenteLeitura.into());
            }
            if self.caminho.is_none() {
                return Err(Erro::SemCaminho.into());
            }
        }
        let documento = Arc::clone(&self.documento);
        let mut guarda = travar(&documento);
        if guarda.is_none() {
            // O salvamento automático não subiu quando o projeto foi criado: tenta de novo, já
            // com o projeto como está agora.
            *guarda = Some(Documento::novo(self.sessao.projeto(), self.cfg.clone())?);
        }
        let d = guarda.as_mut().expect("documento criado acima");
        // Uma decoração que o arquivo recusa não impede de gravar o resto: a gravação segue e a
        // interface diz qual ficou de fora (e o projeto continua "alterado").
        let falhas = entregar_recursos(&self.sessao, d, &mut self.entregues);
        d.definir_laudos(self.sessao.laudos().clone());
        self.informar_retidos();
        let avisos = match destino {
            Some(destino) => d.salvar_como(destino, self.sessao.projeto())?,
            None => d.salvar(self.sessao.projeto())?,
        };
        // O que está na fila já está no arquivo gravado.
        let _ = self.sessao.tomar_registros();
        // O documento soltou da memória os recursos que o projeto gravado não cita (importações
        // desfeitas): esquece-os aqui também. Um refazer que os cite de novo os entrega outra
        // vez, a partir da sessão (que guarda todos), e o teto das importações deixa de contá-los.
        self.entregues
            .retain(|nome, _| d.recursos().contains_key(nome));
        self.informar_retidos();
        if destino.is_some() {
            // O documento tem uma trava nova: uma perda futura dela precisa ser avisada, e o que
            // a thread de trabalho disse sobre o arquivo anterior já não vale.
            self.perda_avisada.store(false, Ordering::SeqCst);
            self.epoca.fetch_add(1, Ordering::SeqCst);
        }
        self.problemas_ao_salvar = falhas.into_iter().map(|(_, texto)| texto).collect();
        if self.problemas_ao_salvar.is_empty() {
            self.sessao.marcar_como_salvo();
            self.salvo_em = Some(Instant::now());
        }
        Ok(avisos)
    }

    /// As decorações que a última gravação não conseguiu levar para o arquivo (o resto foi
    /// gravado), com o motivo. Vazio quando tudo foi. Enquanto houver, o projeto continua
    /// "alterado".
    pub fn tomar_problemas_ao_salvar(&mut self) -> Vec<String> {
        std::mem::take(&mut self.problemas_ao_salvar)
    }

    // ---------------------------------------------------------------- fechar

    /// Encerra o documento: solta a trava e para a thread de trabalho. Com `descartar`, as
    /// alterações não salvas são deixadas de lado (a recuperação é guardada de lado, nunca
    /// apagada); sem ele, alteração não salva continua protegida pela recuperação. Chamar de
    /// novo não faz nada.
    pub fn encerrar(&mut self, descartar: bool) -> Result<(), Erro> {
        if !std::mem::replace(&mut self.aberto, false) {
            return Ok(());
        }
        if let Some(v) = self.vigia.take() {
            v.parar_e_esperar();
        }
        let documento = {
            let compartilhado = Arc::clone(&self.documento);
            let mut guarda = travar(&compartilhado);
            if !descartar
                && self.sessao.tem_registros_pendentes()
                && let Some(d) = guarda.as_mut()
            {
                // O que ainda estava na fila entra na recuperação antes de fechar (aqui pode
                // esperar: a thread de trabalho já parou).
                let _ = self.entregar_a(d);
            }
            guarda.take()
        };
        match documento {
            Some(d) if descartar => d.fechar_descartando(),
            Some(d) => d.fechar(),
            None => Ok(()),
        }
    }
}

impl Drop for ProjetoAberto {
    fn drop(&mut self) {
        // Sem `encerrar`: o documento é solto (a trava some) e a recuperação fica, como numa
        // queda. Espera a thread de trabalho acabar para ela não segurar o documento.
        if let Some(v) = self.vigia.take() {
            v.parar_e_esperar();
        }
    }
}

/// Dá ao documento o conteúdo dos recursos importados que a tabela `recursos` do projeto cita
/// e que ele ainda não tem (antes dos registros que os citam). As importações desfeitas não são
/// entregues: voltam quando o refazer as citar de novo (e, depois de salvar, quando o documento
/// as soltou, `gravar` as esquece de `entregues` para serem entregues outra vez). A chave é a da tabela (`<hash>.<ext>`),
/// a mesma com que o documento guarda o que abriu do arquivo.
///
/// Um recurso que o arquivo recusa (grande demais, estourou o total, hash que não confere) não
/// para os outros: volta na lista, com o hash e o texto que diz qual decoração é e por quê.
fn entregar_recursos(
    sessao: &Sessao,
    d: &mut Documento,
    entregues: &mut HashMap<String, u64>,
) -> Vec<(String, String)> {
    let mut falhas = Vec::new();
    for (id, linha) in sessao.projeto().recursos().iter() {
        let nome = format!("{}.{}", linha.hash, linha.extensao);
        if entregues.contains_key(&nome) {
            continue;
        }
        // O conteúdo do recurso: uma decoração (importada, com o nome do arquivo de origem) ou a foto
        // de um material (cor, relevo ou rugosidade), que leva o nome original da linha. Sem os bytes
        // na sessão, o arquivo não tinha o recurso (o pacote já avisou).
        let (conteudo, nome_arquivo, tamanho) =
            if let Some(a) = sessao.arquivos_dos_recursos().get(&linha.hash) {
                (
                    a.conteudo_no_arquivo().into_owned(),
                    a.nome_arquivo.clone(),
                    a.tamanho_no_arquivo(),
                )
            } else if let Some(bytes) = sessao.imagens_dos_materiais().get(&id) {
                (
                    bytes.to_vec(),
                    linha.nome_original.clone(),
                    bytes.len() as u64,
                )
            } else {
                continue;
            };
        match d.adicionar_recurso(conteudo, &linha.extensao, &nome_arquivo) {
            Ok(recurso) if recurso.hash == linha.hash => {
                entregues.insert(nome, tamanho);
            }
            Ok(recurso) => {
                // Defeito do programa (os dois SHA-256 divergem), não do usuário: não grava um
                // recurso que a reabertura não acharia.
                falhas.push((
                    linha.hash.clone(),
                    format!(
                        "o recurso {} ficou com dois hashes diferentes ({} e {})",
                        nome_arquivo, linha.hash, recurso.hash
                    ),
                ));
            }
            Err(e) => falhas.push((
                linha.hash.clone(),
                format!("o recurso {nome_arquivo} não foi guardado no arquivo: {e}"),
            )),
        }
    }
    falhas
}

/// Hashes dos originais guardados: os recursos citados como `recurso_original` por alguma malha.
fn hashes_dos_originais(sessao: &Sessao) -> HashSet<String> {
    let projeto = sessao.projeto();
    projeto
        .malhas()
        .iter()
        .filter_map(|(_, malha)| malha.recurso_original)
        .filter_map(|id| projeto.obter(id))
        .map(|recurso| recurso.hash.clone())
        .collect()
}

/// Por que salvar não deu certo.
#[derive(Debug)]
pub enum ErroAoSalvar {
    /// O pacote `arquivo` recusou ou falhou (nada do arquivo anterior foi substituído).
    Arquivo(Erro),
    /// A cópia ficaria sem um arquivo original guardado. O texto diz qual e por quê.
    CopiaIncompleta(String),
}

impl From<Erro> for ErroAoSalvar {
    fn from(e: Erro) -> Self {
        ErroAoSalvar::Arquivo(e)
    }
}

impl std::fmt::Display for ErroAoSalvar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroAoSalvar::Arquivo(Erro::SomenteLeitura) => {
                f.write_str("O projeto está aberto só para leitura. Use Salvar como…")
            }
            ErroAoSalvar::Arquivo(e) => e.fmt(f),
            ErroAoSalvar::CopiaIncompleta(texto) => f.write_str(texto),
        }
    }
}

impl ErroAoSalvar {
    /// A gravação foi recusada porque o arquivo mudou por fora desde que foi aberto ou gravado
    /// por último (outra máquina, ou a sincronização de uma pasta como o OneDrive).
    pub fn mudou_por_fora(&self) -> bool {
        matches!(
            self,
            ErroAoSalvar::Arquivo(Erro::Gravacao { causa, .. })
                if matches!(**causa, Erro::ArquivoMudouPorFora { .. })
        ) || matches!(
            self,
            ErroAoSalvar::Arquivo(Erro::ArquivoMudouPorFora { .. })
        )
    }

    /// A gravação foi recusada porque outra pessoa assumiu o projeto (a trava não é mais
    /// nossa).
    pub fn trava_perdida(&self) -> bool {
        matches!(
            self,
            ErroAoSalvar::Arquivo(Erro::Gravacao { causa, .. })
                if matches!(**causa, Erro::TravaPerdida { .. })
        ) || matches!(self, ErroAoSalvar::Arquivo(Erro::TravaPerdida { .. }))
    }

    /// Quem assumiu o projeto, se a trava foi perdida e a trava diz quem.
    pub fn novo_dono(&self) -> Option<&DadosTrava> {
        match self {
            ErroAoSalvar::Arquivo(Erro::TravaPerdida { dono: Some(d) }) => Some(d),
            ErroAoSalvar::Arquivo(Erro::Gravacao { causa, .. }) => match &**causa {
                Erro::TravaPerdida { dono: Some(d) } => Some(d),
                _ => None,
            },
            _ => None,
        }
    }
}

// ------------------------------------------------------------------------------------------
// Textos.
// ------------------------------------------------------------------------------------------

/// "salvo agora", "salvo há 3 min", "salvo há 2 h".
pub fn texto_salvo_ha(passou: Duration) -> String {
    let s = passou.as_secs();
    match s {
        0..=59 => "salvo agora".into(),
        60..=3599 => format!("salvo há {} min", s / 60),
        _ => format!("salvo há {} h", s / 3600),
    }
}

/// "há 3 min", "há 2 h", "há 4 dias".
pub fn texto_ha(passou: Duration) -> String {
    let s = passou.as_secs();
    match s {
        0..=59 => "há menos de 1 min".into(),
        60..=3599 => format!("há {} min", s / 60),
        3600..=86_399 => format!("há {} h", s / 3600),
        _ => format!("há {} dias", s / 86_400),
    }
}

/// `dd/mm/aaaa hh:mm UTC`. Fica em UTC de propósito: só a data da exportação usa o fuso local.
pub fn texto_da_data(d: DataHora) -> String {
    match d.para_iso() {
        Ok(iso) if iso.len() >= 16 => format!(
            "{}/{}/{} {} UTC",
            &iso[8..10],
            &iso[5..7],
            &iso[0..4],
            &iso[11..16]
        ),
        _ => d.to_string(),
    }
}

/// Texto de um aviso tipado do pacote `arquivo`.
pub fn texto_do_aviso(aviso: &Aviso) -> String {
    match aviso {
        Aviso::TravaAbandonadaAssumida { anterior } => format!(
            "O projeto estava marcado como aberto por {}, mas essa sessão não existe mais; ele foi assumido.",
            texto_de_quem(anterior)
        ),
        Aviso::BloqueioNaoSuportado { .. } => {
            "Esta pasta não permite saber se outra pessoa está com o projeto aberto; evite abri-lo em dois lugares.".into()
        }
        Aviso::RecuperacaoSemProtecao { motivo } => format!(
            "O salvamento automático não está protegendo o trabalho agora ({motivo}). Salve o projeto."
        ),
        Aviso::RecuperacaoAntigaNaoGuardada { caminho, motivo } => format!(
            "Um arquivo de recuperação antigo ({}) não pôde ser guardado de lado: {motivo}. O salvamento automático fica desligado.",
            caminho.display()
        ),
        Aviso::RecursoSemProtecao { nome, motivo } => format!(
            "O arquivo {nome} não pôde ser guardado com a recuperação ({motivo})."
        ),
        Aviso::RecursosAusentes { nomes } => format!(
            "{} no projeto não {} no arquivo; o resto abriu normalmente.",
            quantos(nomes.len(), "decoração ou textura", "decorações ou texturas"),
            if nomes.len() == 1 { "está" } else { "estão" }
        ),
        Aviso::RecursosCorrompidos { nomes } => format!(
            "{} no arquivo {} estragad{} e não {} regravad{}.",
            quantos(nomes.len(), "decoração ou textura", "decorações ou texturas"),
            if nomes.len() == 1 { "está" } else { "estão" },
            if nomes.len() == 1 { "a" } else { "as" },
            if nomes.len() == 1 { "será" } else { "serão" },
            if nomes.len() == 1 { "a" } else { "as" },
        ),
        Aviso::ArquivoRecriado { caminho } => format!(
            "O arquivo {} tinha sido apagado ou movido; foi criado de novo.",
            caminho.display()
        ),
        Aviso::ArquivoDeVersaoAnterior { arquivo, programa } => format!(
            "Este arquivo foi gravado na versão {arquivo} do formato. Ao salvar, ele passa para a \
             versão {programa} e deixa de abrir nas versões antigas do programa; a cópia .bak guarda \
             o arquivo antigo só até a segunda gravação. Se precisar dele nas versões antigas, \
             faça uma cópia antes de salvar."
        ),
        outro => format!("Aviso do arquivo: {outro:?}"),
    }
}

pub fn quantos(n: usize, singular: &str, plural: &str) -> String {
    if n == 1 {
        format!("1 {singular}")
    } else {
        format!("{n} {plural}")
    }
}

/// Texto da recuperação que **não** foi oferecida (de outra gravação, de outra versão).
fn texto_da_recuperacao(s: &SituacaoRecuperacao) -> Option<String> {
    match s {
        SituacaoRecuperacao::DeOutraGravacao { movido_para, .. } => Some(format!(
            "Havia alterações não salvas de outra gravação do arquivo; elas não foram aplicadas e ficaram em {}.",
            movido_para.display()
        )),
        SituacaoRecuperacao::DeOutraVersaoDoFormato { movido_para, .. } => Some(format!(
            "Havia alterações não salvas de outra versão do programa; elas não foram aplicadas e ficaram em {}.",
            movido_para.display()
        )),
        _ => None,
    }
}

/// "usuário em máquina" (ou só a máquina, se o sistema não deu o nome do usuário).
pub fn texto_de_quem(d: &DadosTrava) -> String {
    match (d.usuario.is_empty(), d.maquina.is_empty()) {
        (false, false) => format!("{} em {}", d.usuario, d.maquina),
        (false, true) => d.usuario.clone(),
        (true, false) => format!("alguém em {}", d.maquina),
        (true, true) => "outra pessoa".into(),
    }
}

/// Quem está com o projeto, em uma frase.
pub fn texto_do_dono(alheia: &TravaAlheia) -> String {
    match &alheia.dados {
        Some(d) => texto_de_quem(d),
        None => "outra pessoa (a trava não diz quem)".into(),
    }
}

/// Se a pessoa pode assumir a trava: não quando o dono está com o projeto aberto agora (sinal de
/// vida recente e bloqueio vivo). Dono morto, desconhecido ou provavelmente abandonado pode.
pub fn pode_assumir(alheia: &TravaAlheia) -> bool {
    alheia.vida != Vida::Viva || alheia.provavelmente_abandonada
}

/// A próxima recuperação de projeto que **nunca foi gravado** (achada ao iniciar o programa), ou
/// `None`. As vazias (o programa caiu antes de qualquer alteração) são limpas no caminho, sem
/// perguntar nada à pessoa.
pub fn proxima_recuperacao_sem_arquivo(cfg: &Configuracao) -> Option<RecuperacaoPendente> {
    let pasta = cfg.pasta_de_recuperacao_sem_arquivo();
    let lista = arquivo::listar_recuperacoes_sem_arquivo(&pasta).ok()?;
    for caminho in lista.disponiveis {
        let Ok(pendente) = Documento::abrir_recuperacao_sem_arquivo(&caminho, cfg.clone()) else {
            continue;
        };
        if pendente.passos() > 0 {
            return Some(pendente);
        }
        if let Ok((mut vazio, _)) = ProjetoAberto::recuperar(pendente, cfg) {
            let _ = vazio.encerrar(false);
        }
    }
    None
}

/// Quantas recuperações de projetos nunca gravados esperam por uma decisão (sem abri-las). A do
/// projeto que a janela já recuperou está em uso e não entra.
pub fn recuperacoes_sem_arquivo_esperando(cfg: &Configuracao) -> usize {
    arquivo::listar_recuperacoes_sem_arquivo(&cfg.pasta_de_recuperacao_sem_arquivo())
        .map_or(0, |l| l.disponiveis.len())
}

/// Quando o arquivo de recuperação foi escrito pela última vez (a data do arquivo), para o
/// diálogo "Recuperar alterações não salvas".
pub fn data_da_recuperacao(pendente: &RecuperacaoPendente) -> Option<DataHora> {
    let caminho = pendente.documento().caminho_recuperacao()?;
    let modificado = std::fs::metadata(caminho).ok()?.modified().ok()?;
    Some(DataHora::de_system_time(modificado))
}

#[cfg(test)]
mod testes {
    use super::*;
    use importador::recursos::{RecursosEmMemoria, SemRecursos};
    use std::sync::atomic::{AtomicU32, Ordering};

    const OBJ_COM_MTL: &str =
        "mtllib m.mtl\no tri\nv 0 0 0\nv 100 0 0\nv 0 100 0\nusemtl mat\nf 1 2 3\n";
    const OBJ_SIMPLES: &str = "o tri\nv 0 0 0\nv 100 0 0\nv 0 100 0\nf 1 2 3\n";

    /// Pasta temporária própria do teste (apagada ao fim), com a recuperação dentro dela.
    struct Pasta(PathBuf);

    impl Pasta {
        fn nova() -> Self {
            static N: AtomicU32 = AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!(
                "axarq-app-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Pasta(p)
        }
        fn arquivo(&self, nome: &str) -> PathBuf {
            self.0.join(nome)
        }
        fn cfg(&self) -> Configuracao {
            let mut c = Configuracao::padrao();
            c.pasta_recuperacao = Some(self.0.join("recuperacao"));
            c
        }
    }

    impl Drop for Pasta {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Material vermelho (R = 255 na cena) ou azul (R = 0).
    fn mtl(vermelho: bool) -> Vec<u8> {
        let kd = if vermelho { "1 0 0" } else { "0 0 1" };
        format!("newmtl mat\nKd {kd}\n").into_bytes()
    }

    fn importar_com_mtl(p: &mut ProjetoAberto, nome: &str, vermelho: bool) {
        let fonte = RecursosEmMemoria::novo().com("m.mtl", mtl(vermelho));
        p.sessao
            .importar_decoracao(OBJ_COM_MTL.as_bytes(), nome, &fonte)
            .unwrap();
    }

    fn novo(pasta: &Pasta) -> ProjetoAberto {
        let (p, aviso) = ProjetoAberto::novo(Projeto::novo("Obra"), &pasta.cfg());
        assert_eq!(aviso, None);
        p
    }

    fn pronta(a: Result<Aberta, Erro>) -> (ProjetoAberto, Vec<String>) {
        match a.unwrap() {
            Aberta::Pronta(p, textos) => (*p, textos),
            Aberta::Travada(t) => panic!("travada: {t:?}"),
            Aberta::Recuperacao(r) => panic!("recuperação pendente: {} passos", r.passos()),
        }
    }

    /// A cor (R) do primeiro triângulo da primeira decoração da cena.
    fn vermelho_das_decoracoes(p: &mut ProjetoAberto) -> Vec<u8> {
        let cena = p.sessao.cena();
        let mut cores: Vec<u8> = cena
            .objetos
            .iter()
            .filter(|o| matches!(o.referencia, vista3d::ReferenciaObjeto::Decoracao { .. }))
            .map(|o| o.malha.cores[0][0])
            .collect();
        cores.sort_unstable();
        cores
    }

    /// Acervo de teste numa subpasta da `pasta`: um material com cor, relevo e rugosidade (bytes que o
    /// pacote confere pelo tamanho e pelo sha256; não são imagens decodificadas, e não precisam ser).
    fn acervo_de_teste(pasta: &Pasta) -> acervo::Acervos {
        let raiz = pasta.arquivo("pasta-do-acervo");
        std::fs::create_dir_all(raiz.join("materiais")).unwrap();
        std::fs::create_dir_all(raiz.join("LICENCAS")).unwrap();
        std::fs::write(
            raiz.join("LICENCAS/CC0-1.0.txt"),
            include_bytes!("../../../acervo/LICENCAS/CC0-1.0.txt"),
        )
        .unwrap();
        std::fs::write(
            raiz.join("LICENCAS/Apache-2.0.txt"),
            include_bytes!("../../../acervo/LICENCAS/Apache-2.0.txt"),
        )
        .unwrap();
        let arquivos: [(&str, &str, &[u8]); 3] = [
            ("materiais/Carv_cor.png", "cor", b"cor-do-carvalho"),
            ("materiais/Carv_relevo.png", "relevo", b"relevo-do-carvalho"),
            (
                "materiais/Carv_rugosidade.png",
                "rugosidade",
                b"rugosidade-do-carvalho",
            ),
        ];
        let mut registros = Vec::new();
        for (caminho, papel, bytes) in arquivos {
            std::fs::write(raiz.join(caminho), bytes).unwrap();
            registros.push(format!(
                r#"{{"caminho":"{caminho}","papel":"{papel}","sha256":"{}","bytes":{}}}"#,
                acervo::sha256_hex(bytes),
                bytes.len()
            ));
        }
        let manifesto = format!(
            r#"{{"formato":1,"versao":"acervo-v1","itens":[{{"id":"ambientcg/Carv","revisao":1,"nome":"Carvalho de teste","categoria":"madeira","fonte":"ambientCG","url":"https://ambientcg.com/view?id=Carv","autor":"ambientCG","licenca":"CC0-1.0","obtido_em":"2026-12-05","arquivos":[{}],"tamanho_mm":[2750.0,1850.0],"alterado":"sem alteração"}}]}}"#,
            registros.join(",")
        );
        std::fs::write(raiz.join("acervo.json"), manifesto).unwrap();
        acervo::Acervos::abrir_um(&raiz).expect("o acervo de teste abre")
    }

    /// Um móvel com a cópia do acervo, e um segundo móvel inserido **sem** o acervo: a cópia que o
    /// projeto já tem é reaproveitada (um material só, com as imagens), e a fabricação (peças, chapas
    /// e orçamento) é a mesma que a da inserção com o acervo nas duas vezes.
    #[test]
    fn insercao_sem_acervo_depois_de_com_acervo_nao_muda_a_fabricacao() {
        use modelo::{Medida, RegraFuracao};
        let catalogo = {
            let chapa = |codigo: &str, com_acervo: bool| modelo::Material {
                nome: if com_acervo {
                    "Carvalho de teste"
                } else {
                    "MDF"
                }
                .into(),
                codigo: codigo.into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: modelo::TipoMaterial::Chapa {
                    espessura: Medida::de_decimos(180),
                    comprimento: Medida::de_decimos(27500),
                    largura: Medida::de_decimos(18500),
                    tem_veio: false,
                    refilo: Medida::ZERO,
                },
                cor: (!com_acervo).then_some([200, 200, 200]),
                textura: None,
                aparencia: com_acervo.then(|| modelo::AparenciaMaterial {
                    acervo: Some(modelo::OrigemAcervo {
                        id: "ambientcg/Carv".into(),
                        revisao: 1,
                        licenca: "CC0-1.0".into(),
                    }),
                    tamanho_mm: Some([2750.0, 1850.0]),
                    ..modelo::AparenciaMaterial::default()
                }),
            };
            let item = |codigo: &str, regra: RegraFuracao| modelo::ItemFerragem {
                nome: codigo.into(),
                codigo: codigo.into(),
                revisao: 1,
                tipo: "ferragem".into(),
                unidade: "un".into(),
                pecas_por_unidade: 1,
                codigos_externos: Default::default(),
                regra,
                conferido_em: None,
                forma: Default::default(),
            };
            catalogo::CatalogoDaEmpresa {
                materiais: vec![
                    chapa("CARV", true),
                    chapa("MDF-B06", false),
                    chapa("MDF-B18", false),
                ],
                itens: vec![
                    item("MINIFIX", RegraFuracao::minifix()),
                    item("CAVILHA", RegraFuracao::cavilha()),
                    item("DOB-35", RegraFuracao::dobradica_caneco()),
                ],
                ..catalogo::CatalogoDaEmpresa::default()
            }
        };
        let pedido = editor::PedidoDeInsercao {
            partida: editor::PontoDePartida::Balcao,
            nome: None,
            ambiente: None,
            material_caixa: "CARV".into(),
            material_fundo: "MDF-B06".into(),
            material_frente: "MDF-B18".into(),
            fita_caixa: None,
            fita_frente: None,
            minifix: Some("MINIFIX".into()),
            cavilha: Some("CAVILHA".into()),
            parafuso: None,
            suporte_prateleira: None,
            dobradica: Some("DOB-35".into()),
            puxador: None,
            pistao: None,
            corredica: None,
            trilho: None,
            ligacao: None,
            ferragem_de_canto: None,
            roldanas: None,
            larguras: [None; 3],
        };
        let perfil = fabricacao::perfis_de_fabrica().remove(0);
        let pasta = Pasta::nova();
        let acervo = std::sync::Arc::new(acervo_de_teste(&pasta));
        // Com `segunda_com_acervo`, a segunda inserção também tem o acervo (o controle).
        let medir = |segunda_com_acervo: bool| {
            let mut s = editor::Sessao::nova();
            s.definir_acervo(Some(acervo.clone()));
            s.inserir_movel_com_medidas(&pedido, &catalogo, [None; 2])
                .unwrap();
            if !segunda_com_acervo {
                s.definir_acervo(None);
            }
            s.inserir_movel_com_medidas(&pedido, &catalogo, [None; 2])
                .unwrap();
            let materiais_carv = s
                .projeto()
                .materiais()
                .iter()
                .filter(|(_, m)| m.codigo == "CARV")
                .count();
            let pecas = fabricacao::pecas_do_projeto(s.projeto(), &perfil);
            let ferragens = fabricacao::ferragens_do_projeto(s.projeto(), &perfil);
            let plano = fabricacao::planejar(s.projeto(), &perfil, &pecas).unwrap();
            let do_carvalho = || {
                plano
                    .por_material
                    .iter()
                    .filter(|m| m.nome_material.contains("Carvalho"))
            };
            let grupos = do_carvalho().count();
            let chapas: usize = do_carvalho().map(|m| m.chapas).sum();
            let linhas = fabricacao::lista::linhas_do_orcamento(&pecas, &ferragens);
            (materiais_carv, grupos, chapas, linhas)
        };
        let controle = medir(true);
        let caso = medir(false);
        assert_eq!(caso.0, 1, "devia haver um material CARV só");
        assert_eq!(
            controle, caso,
            "a disponibilidade do acervo mudou a fabricação"
        );
    }

    /// Um material do acervo (cor, relevo e rugosidade) salvo no arquivo e reaberto **sem** a pasta do
    /// acervo: as três imagens voltam do arquivo, iguais, sem aviso de decoração ilegível.
    #[test]
    fn material_do_acervo_salvo_reabre_com_as_imagens_sem_a_pasta_do_acervo() {
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("obra.axarq");
        let acervo = acervo_de_teste(&pasta);
        let mut p = novo(&pasta);
        let material = p
            .sessao
            .material_do_acervo(&acervo, "ambientcg/Carv")
            .expect("traz o material do acervo");
        assert!(p.drenar().is_empty());
        let avisos = p.salvar_como(&destino).unwrap();
        assert!(avisos.is_empty(), "{avisos:?}");
        p.encerrar(false).unwrap();

        // Reabre com a pasta do acervo apagada: as imagens têm de vir do próprio arquivo.
        std::fs::remove_dir_all(pasta.arquivo("pasta-do-acervo")).unwrap();
        let (reaberto, textos) = pronta(ProjetoAberto::abrir(&destino, &pasta.cfg()));
        assert!(textos.is_empty(), "{textos:?}");
        let m = reaberto
            .sessao
            .projeto()
            .obter(material)
            .expect("o material");
        let textura = m.textura.expect("a cor");
        let mapas = m
            .aparencia
            .as_ref()
            .and_then(|a| a.mapas.clone())
            .expect("mapas");
        let imagens = reaberto.sessao.imagens_dos_materiais();
        assert_eq!(imagens.len(), 3);
        assert_eq!(imagens[&textura].as_ref(), b"cor-do-carvalho");
        assert_eq!(
            imagens[&mapas.relevo.expect("relevo")].as_ref(),
            b"relevo-do-carvalho"
        );
        assert_eq!(
            imagens[&mapas.rugosidade.expect("rugosidade")].as_ref(),
            b"rugosidade-do-carvalho"
        );
    }

    #[test]
    fn novo_importar_decoracao_salvar_reabrir_a_decoracao_continua_la() {
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("obra.axarq");
        let mut p = novo(&pasta);
        assert!(!p.alterado());
        importar_com_mtl(&mut p, "colorida.obj", true);
        importar_decoracao_simples(&mut p);
        assert!(p.alterado());
        assert!(p.drenar().is_empty());
        assert!(!p.sessao.tem_registros_pendentes());
        let avisos = p.salvar_como(&destino).unwrap();
        assert!(avisos.is_empty(), "{avisos:?}");
        assert!(!p.alterado());
        assert_eq!(p.caminho(), Some(destino.as_path()));
        assert_eq!(p.nome(), "obra.axarq");
        // O hash que o editor pôs na tabela é o SHA-256 que o pacote arquivo calcula.
        for (_, r) in p.sessao.projeto().recursos().iter() {
            let a = &p.sessao.arquivos_dos_recursos()[&r.hash];
            assert_eq!(arquivo::hash_sha256(&a.conteudo_no_arquivo()), r.hash);
        }
        p.encerrar(false).unwrap();

        let (mut reaberto, textos) = pronta(ProjetoAberto::abrir(&destino, &pasta.cfg()));
        assert!(textos.is_empty(), "{textos:?}");
        assert!(!reaberto.alterado());
        assert_eq!(reaberto.sessao.cenas_importadas().len(), 2);
        assert_eq!(vermelho_das_decoracoes(&mut reaberto), vec![190, 255]);
        assert_eq!(reaberto.sessao.projeto().malhas().len(), 2);
        // Dá para salvar de novo sem perder a decoração.
        importar_com_mtl(&mut reaberto, "outra.obj", false);
        reaberto.drenar();
        reaberto.salvar().unwrap();
        reaberto.encerrar(false).unwrap();
        let (mut de_novo, _) = pronta(ProjetoAberto::abrir(&destino, &pasta.cfg()));
        assert_eq!(vermelho_das_decoracoes(&mut de_novo), vec![0, 190, 255]);
        de_novo.encerrar(false).unwrap();
    }

    /// Acervo de teste com um objeto de verdade (o `.glb` dado) numa subpasta da `pasta`.
    fn acervo_com_objeto(pasta: &Pasta, glb: &[u8]) -> acervo::Acervos {
        let raiz = pasta.arquivo("pasta-do-acervo-com-objeto");
        std::fs::create_dir_all(raiz.join("objetos")).unwrap();
        std::fs::create_dir_all(raiz.join("LICENCAS")).unwrap();
        std::fs::write(
            raiz.join("LICENCAS/CC0-1.0.txt"),
            include_bytes!("../../../acervo/LICENCAS/CC0-1.0.txt"),
        )
        .unwrap();
        std::fs::write(
            raiz.join("LICENCAS/Apache-2.0.txt"),
            include_bytes!("../../../acervo/LICENCAS/Apache-2.0.txt"),
        )
        .unwrap();
        std::fs::write(raiz.join("objetos/Armario01.glb"), glb).unwrap();
        let manifesto = format!(
            r#"{{"formato":1,"versao":"acervo-v1","itens":[{{"id":"quaternius/Armario01","revisao":1,"nome":"Armário de teste","categoria":"objeto","fonte":"Quaternius","url":"https://exemplo.invalido/armario","autor":"Quaternius","licenca":"CC0-1.0","obtido_em":"2026-12-05","arquivos":[{{"caminho":"objetos/Armario01.glb","papel":"objeto","sha256":"{}","bytes":{}}}],"alterado":"sem alteração"}}]}}"#,
            acervo::sha256_hex(glb),
            glb.len()
        );
        std::fs::write(raiz.join("acervo.json"), manifesto).unwrap();
        acervo::Acervos::abrir_um(&raiz).expect("o acervo de teste abre")
    }

    /// Mínimo e máximo (em mm) da decoração `malha` na cena da sessão.
    fn caixa_da_decoracao(
        p: &mut ProjetoAberto,
        malha: modelo::Id<modelo::ObjetoMalha>,
    ) -> ([f64; 3], [f64; 3]) {
        let cena = p.sessao.cena();
        let o = cena
            .objetos
            .iter()
            .find(|o| o.referencia == vista3d::ReferenciaObjeto::Decoracao { malha })
            .expect("decoração na cena");
        (o.caixa.min, o.caixa.max)
    }

    #[test]
    fn objeto_do_acervo_salvar_e_reabrir_sem_a_pasta_do_acervo_fica_no_mesmo_lugar() {
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("obra.axarq");
        let pasta_do_acervo = pasta.arquivo("pasta-do-acervo-com-objeto");
        // O armário de exemplo do importador: um .glb de verdade, lido como qualquer modelo.
        let glb: &[u8] = include_bytes!("../../importador/tests/dados/exemplo.glb");
        let acervo = acervo_com_objeto(&pasta, glb);
        let mut p = novo(&pasta);
        let id = p
            .sessao
            .inserir_objeto_do_acervo(
                &acervo,
                "quaternius/Armario01",
                Some(modelo::PontoPlanta::novo(2000.0, 1000.0)),
            )
            .expect("insere o armário");
        let malha_antes = p.sessao.projeto().obter(id).unwrap().clone();
        assert_eq!(malha_antes.nome, "Armário de teste");
        let caixa_antes = caixa_da_decoracao(&mut p, id);
        let recursos_antes = p.sessao.projeto().recursos().len();
        let bytes_em_uso = |p: &ProjetoAberto, malha: &modelo::ObjetoMalha| {
            let recurso = p.sessao.projeto().obter(malha.recurso).unwrap();
            p.sessao.arquivos_dos_recursos()[&recurso.hash]
                .conteudo_no_arquivo()
                .into_owned()
        };
        let bytes_antes = bytes_em_uso(&p, &malha_antes);
        p.salvar_como(&destino).unwrap();
        p.encerrar(false).unwrap();

        // Sem a pasta do acervo, o projeto abre igual: o .glb foi copiado para dentro do arquivo.
        std::fs::remove_dir_all(&pasta_do_acervo).unwrap();
        let (mut reaberto, textos) = pronta(ProjetoAberto::abrir(&destino, &pasta.cfg()));
        assert!(textos.is_empty(), "{textos:?}");
        assert_eq!(reaberto.sessao.projeto().malhas().len(), 1);
        assert_eq!(reaberto.sessao.projeto().recursos().len(), recursos_antes);
        let (id_reaberto, malha) = reaberto.sessao.projeto().malhas().iter().next().unwrap();
        assert_eq!(*malha, malha_antes);
        // O registro do arquivo que chegou (o .glb do acervo) confere nome, tamanho e SHA-256 dos
        // bytes entregues. O projeto não guarda esses bytes: só a versão limpa, em `malha.recurso`.
        assert_eq!(malha.recurso_original, None);
        let registro = malha
            .arquivo_original
            .as_ref()
            .expect("o .glb do acervo tem arquivo_original");
        assert_eq!(registro.nome, "quaternius__Armario01.glb");
        assert_eq!(registro.tamanho, glb.len() as u64);
        assert_eq!(registro.sha256, arquivo::hash_sha256(glb));
        assert_eq!(bytes_em_uso(&reaberto, malha), bytes_antes);
        assert_eq!(caixa_da_decoracao(&mut reaberto, id_reaberto), caixa_antes);
        reaberto.encerrar(false).unwrap();
    }

    fn importar_decoracao_simples(p: &mut ProjetoAberto) {
        p.sessao
            .importar_decoracao(OBJ_SIMPLES.as_bytes(), "simples.obj", &SemRecursos)
            .unwrap();
    }

    #[test]
    fn salvar_sem_drenar_antes_tambem_leva_a_decoracao() {
        // O que está na fila de registros já está no projeto gravado: salvar a descarta.
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("obra.axarq");
        let mut p = novo(&pasta);
        importar_com_mtl(&mut p, "colorida.obj", false);
        assert!(p.sessao.tem_registros_pendentes());
        p.salvar_como(&destino).unwrap();
        assert!(!p.sessao.tem_registros_pendentes());
        p.encerrar(false).unwrap();
        let (mut r, _) = pronta(ProjetoAberto::abrir(&destino, &pasta.cfg()));
        assert_eq!(vermelho_das_decoracoes(&mut r), vec![0]);
        r.encerrar(false).unwrap();
    }

    #[test]
    fn desfazer_depois_de_salvar_marca_alterado_e_o_cabecalho_diz() {
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("obra.axarq");
        let mut p = novo(&pasta);
        assert!(p.cabecalho(Instant::now()).ends_with("Obra · sem arquivo"));
        importar_decoracao_simples(&mut p);
        let agora = Instant::now();
        assert_eq!(
            p.cabecalho(agora),
            "Obra · alterações não salvas · sem arquivo"
        );
        p.salvar_como(&destino).unwrap();
        assert_eq!(p.cabecalho(Instant::now()), "obra.axarq · salvo agora");
        assert_eq!(p.titulo_da_janela(), "obra.axarq - Axiordos Arq");
        p.sessao.desfazer().unwrap();
        assert!(p.alterado(), "desfazer depois de salvar altera o projeto");
        assert_eq!(
            p.cabecalho(Instant::now()),
            "obra.axarq · alterações não salvas"
        );
        assert_eq!(p.titulo_da_janela(), "*obra.axarq - Axiordos Arq");
        p.drenar();
        p.salvar().unwrap();
        assert!(!p.alterado());
        p.sessao.refazer().unwrap();
        assert!(p.alterado(), "refazer depois de salvar altera o projeto");
        p.encerrar(true).unwrap();
    }

    #[test]
    fn desfazer_a_importacao_e_salvar_nao_leva_a_decoracao_desfeita() {
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("obra.axarq");
        let mut p = novo(&pasta);
        importar_com_mtl(&mut p, "colorida.obj", true);
        p.sessao.desfazer().unwrap();
        p.salvar_como(&destino).unwrap();
        p.encerrar(false).unwrap();
        let (r, textos) = pronta(ProjetoAberto::abrir(&destino, &pasta.cfg()));
        assert!(textos.is_empty(), "{textos:?}");
        assert!(r.sessao.projeto().recursos().is_empty());
        assert!(r.sessao.cenas_importadas().is_empty());
    }

    #[test]
    fn queda_simulada_oferece_recuperar_e_traz_a_decoracao_de_volta() {
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("obra.axarq");
        let mut p = novo(&pasta);
        importar_com_mtl(&mut p, "primeira.obj", true);
        p.salvar_como(&destino).unwrap();
        // Trabalho depois da gravação: uma decoração nova (com recurso novo) e um desfazer.
        importar_com_mtl(&mut p, "segunda.obj", false);
        importar_decoracao_simples(&mut p);
        p.sessao.desfazer().unwrap();
        assert!(p.drenar().is_empty());
        // "Queda": o programa some sem fechar o documento (a trava solta, a recuperação fica).
        drop(p);

        let Aberta::Recuperacao(pendente) = ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap()
        else {
            panic!("devia oferecer a recuperação");
        };
        assert_eq!(pendente.passos(), 3, "importar, importar, desfazer");
        assert!(data_da_recuperacao(&pendente).is_some());
        let (mut r, textos) = ProjetoAberto::recuperar(*pendente, &pasta.cfg()).unwrap();
        assert!(textos.is_empty(), "{textos:?}");
        assert!(r.alterado(), "recuperado: difere do arquivo");
        assert_eq!(
            r.cabecalho(Instant::now()),
            "obra.axarq · alterações não salvas"
        );
        // A primeira (gravada) e a segunda (só na recuperação); a simples foi desfeita.
        assert_eq!(vermelho_das_decoracoes(&mut r), vec![0, 255]);
        r.drenar();
        r.salvar().unwrap();
        r.encerrar(false).unwrap();
        let (mut final_, _) = pronta(ProjetoAberto::abrir(&destino, &pasta.cfg()));
        assert_eq!(vermelho_das_decoracoes(&mut final_), vec![0, 255]);
        final_.encerrar(false).unwrap();
    }

    /// Um projeto com uma queda depois da gravação: a recuperação (dois passos de importação) fica
    /// no disco. Devolve o arquivo; a trava e a recuperação estão soltas quando devolve.
    fn queda_com_recuperacao(pasta: &Pasta) -> PathBuf {
        let destino = pasta.arquivo("obra.axarq");
        let mut p = novo(pasta);
        importar_com_mtl(&mut p, "primeira.obj", true);
        p.salvar_como(&destino).unwrap();
        importar_com_mtl(&mut p, "segunda.obj", false);
        // As alterações chegam à recuperação pelo `drenar`; sem ele a queda não deixa nada.
        assert!(p.drenar().is_empty());
        drop(p);
        destino
    }

    #[test]
    fn recuperar_cancelada_antes_de_aplicar_nao_toca_a_recuperacao() {
        let pasta = Pasta::nova();
        let destino = queda_com_recuperacao(&pasta);
        let Aberta::Recuperacao(pendente) = ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap()
        else {
            panic!("devia oferecer a recuperação");
        };
        let passos = pendente.passos();
        let cancelado = Acompanhamento::default();
        cancelado.cancelar();
        assert!(matches!(
            ProjetoAberto::recuperar_acompanhado(*pendente, &pasta.cfg(), &cancelado),
            Ok(None)
        ));
        // Nada foi aplicado: a recuperação continua no disco, com os mesmos passos.
        let Aberta::Recuperacao(de_novo) = ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap()
        else {
            panic!("a recuperação devia continuar pendente");
        };
        assert_eq!(de_novo.passos(), passos);
    }

    #[test]
    fn cancelar_depois_de_aplicar_a_recuperacao_a_devolve_para_oferecer_de_novo() {
        let pasta = Pasta::nova();
        let destino = queda_com_recuperacao(&pasta);
        let Aberta::Recuperacao(pendente) = ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap()
        else {
            panic!("devia oferecer a recuperação");
        };
        let passos = pendente.passos();
        // A recuperação é aplicada (o `Aberto` sai do pendente) e a pessoa cancela na releitura dos
        // modelos: `de_aberto_acompanhado` devolve None e o `Aberto` é solto (a trava some).
        let aberto = match (*pendente).aplicar() {
            Ok(aberto) => aberto,
            Err(_) => panic!("a recuperação devia aplicar"),
        };
        let cancelado = Acompanhamento::default();
        cancelado.cancelar();
        assert!(
            ProjetoAberto::de_aberto_acompanhado(aberto, &pasta.cfg(), &cancelado, None).is_none()
        );
        // Sem perda: a recuperação volta a ser oferecida, com os mesmos passos.
        let Aberta::Recuperacao(de_novo) = ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap()
        else {
            panic!("a recuperação devia ser oferecida de novo");
        };
        assert_eq!(de_novo.passos(), passos);
    }

    #[test]
    fn projeto_nunca_salvo_que_caiu_e_oferecido_e_o_vazio_e_limpo_sem_perguntar() {
        let pasta = Pasta::nova();
        // Queda sem nenhuma alteração: nada a oferecer, e o arquivo some.
        let vazio = novo(&pasta);
        drop(vazio);
        assert!(proxima_recuperacao_sem_arquivo(&pasta.cfg()).is_none());
        let listagem = arquivo::listar_recuperacoes_sem_arquivo(
            &pasta.cfg().pasta_de_recuperacao_sem_arquivo(),
        )
        .unwrap();
        assert!(listagem.disponiveis.is_empty(), "{listagem:?}");

        // Queda depois de importar uma decoração: oferece, e recuperar traz tudo de volta.
        let mut p = novo(&pasta);
        importar_com_mtl(&mut p, "colorida.obj", true);
        assert!(p.drenar().is_empty());
        drop(p);
        let pendente = proxima_recuperacao_sem_arquivo(&pasta.cfg()).expect("devia oferecer");
        assert_eq!(pendente.passos(), 1);
        assert!(pendente.documento().caminho().is_none());
        let (mut r, textos) = ProjetoAberto::recuperar(pendente, &pasta.cfg()).unwrap();
        assert!(textos.is_empty(), "{textos:?}");
        assert!(r.alterado());
        assert_eq!(r.nome(), "Obra");
        assert_eq!(vermelho_das_decoracoes(&mut r), vec![255]);
        // Salvar o recuperado leva a decoração.
        let destino = pasta.arquivo("recuperado.axarq");
        r.salvar_como(&destino).unwrap();
        r.encerrar(false).unwrap();
        let (mut reaberto, _) = pronta(ProjetoAberto::abrir(&destino, &pasta.cfg()));
        assert_eq!(vermelho_das_decoracoes(&mut reaberto), vec![255]);
        reaberto.encerrar(false).unwrap();
        assert!(proxima_recuperacao_sem_arquivo(&pasta.cfg()).is_none());
    }

    #[test]
    fn descartar_a_recuperacao_abre_o_projeto_como_foi_salvo() {
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("obra.axarq");
        let mut p = novo(&pasta);
        importar_com_mtl(&mut p, "primeira.obj", true);
        p.salvar_como(&destino).unwrap();
        importar_com_mtl(&mut p, "segunda.obj", false);
        p.drenar();
        drop(p);

        let Aberta::Recuperacao(pendente) = ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap()
        else {
            panic!("devia oferecer a recuperação");
        };
        let (mut r, _) = ProjetoAberto::descartar_recuperacao(*pendente, &pasta.cfg()).unwrap();
        assert!(!r.alterado());
        assert_eq!(vermelho_das_decoracoes(&mut r), vec![255]);
        r.encerrar(false).unwrap();
        // Descartada, não volta a ser oferecida.
        let (r2, _) = pronta(ProjetoAberto::abrir(&destino, &pasta.cfg()));
        drop(r2);
    }

    #[test]
    fn encerrar_descartando_nao_oferece_a_recuperacao_de_novo() {
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("obra.axarq");
        let mut p = novo(&pasta);
        p.salvar_como(&destino).unwrap();
        importar_decoracao_simples(&mut p);
        p.drenar();
        p.encerrar(true).unwrap();
        let (r, _) = pronta(ProjetoAberto::abrir(&destino, &pasta.cfg()));
        assert!(!r.alterado());
    }

    #[test]
    fn encerrar_sem_descartar_com_alteracao_guarda_a_recuperacao() {
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("obra.axarq");
        let mut p = novo(&pasta);
        p.salvar_como(&destino).unwrap();
        importar_decoracao_simples(&mut p);
        p.drenar();
        p.encerrar(false).unwrap();
        assert!(matches!(
            ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap(),
            Aberta::Recuperacao(_)
        ));
    }

    #[test]
    fn aberto_por_outra_sessao_vem_travado_e_so_leitura_nao_edita_nem_salva() {
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("obra.axarq");
        let mut dono = novo(&pasta);
        dono.salvar_como(&destino).unwrap();

        let Aberta::Travada(alheia) = ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap() else {
            panic!("devia estar travado");
        };
        assert!(texto_do_dono(&alheia).contains(" em "));
        assert_eq!(alheia.vida, Vida::Viva);
        assert!(!pode_assumir(&alheia), "dono vivo: não se assume");

        let (mut leitura, _) =
            ProjetoAberto::abrir_somente_leitura(&destino, &pasta.cfg()).unwrap();
        assert!(leitura.somente_leitura());
        assert!(!leitura.pode_salvar());
        assert_eq!(
            leitura.cabecalho(Instant::now()),
            "obra.axarq · somente leitura"
        );
        assert!(
            leitura
                .sessao
                .importar_decoracao(OBJ_SIMPLES.as_bytes(), "x.obj", &SemRecursos)
                .is_err()
        );
        assert!(!leitura.alterado());
        assert!(matches!(
            leitura.salvar(),
            Err(ErroAoSalvar::Arquivo(Erro::SomenteLeitura))
        ));
        // Salvar como em outro caminho funciona e libera a edição.
        let outro = pasta.arquivo("copia.axarq");
        leitura.salvar_como(&outro).unwrap();
        assert!(!leitura.somente_leitura());
        importar_decoracao_simples(&mut leitura);
        leitura.drenar();
        leitura.salvar().unwrap();
        leitura.encerrar(false).unwrap();
        dono.encerrar(false).unwrap();
    }

    #[test]
    fn assumir_a_trava_faz_o_dono_descobrir_ao_salvar_e_pela_thread() {
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("obra.axarq");
        let mut dono = novo(&pasta);
        dono.salvar_como(&destino).unwrap();
        let mut dono = dono.com_intervalos(Duration::from_millis(20), Duration::from_millis(40));

        let Aberta::Travada(alheia) = ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap() else {
            panic!("devia estar travado");
        };
        let Aberta::Pronta(assumiu, _) =
            ProjetoAberto::assumir(&destino, &alheia, &pasta.cfg()).unwrap()
        else {
            panic!("assumir devia abrir");
        };

        // A thread de trabalho do dono antigo descobre sozinha.
        let inicio = Instant::now();
        let mut achou = false;
        while inicio.elapsed() < Duration::from_secs(10) && !achou {
            achou = dono
                .tomar_eventos()
                .iter()
                .any(|e| matches!(e, Evento::TravaPerdida { .. }));
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(achou, "a thread de trabalho devia avisar a perda da trava");
        assert!(dono.trava_perdida());
        assert!(!dono.pode_salvar());
        // E salvar é recusado, com a opção de salvar como.
        importar_decoracao_simples(&mut dono);
        let erro = dono.salvar().unwrap_err();
        assert!(erro.trava_perdida(), "{erro}");
        // Salvar como em outro caminho resolve.
        let copia = pasta.arquivo("copia.axarq");
        dono.salvar_como(&copia).unwrap();
        assert!(!dono.trava_perdida() && dono.pode_salvar());
        dono.encerrar(false).unwrap();
        assumiu.sessao.projeto().validar().unwrap();
        drop(assumiu);
    }

    /// I4: assumir um arquivo aberto em outra janela não pode perder o laudo do bloco. A sessão
    /// nasce da leitura de antes da trava; o laudo tem de vir dela, como o projeto.
    #[test]
    fn assumir_arquivo_com_laudo_mantem_o_laudo_ao_salvar_e_reabrir() {
        let pasta = Pasta::nova();
        let cfg = pasta.cfg();
        let destino = pasta.arquivo("obra.axarq");
        let mut projeto = Projeto::novo("Obra");
        let mut doc = Documento::novo(&projeto, cfg.clone()).unwrap();
        let rec = doc
            .adicionar_recurso(OBJ_SIMPLES.as_bytes().to_vec(), "obj", "bloco.obj")
            .unwrap();
        let chave = modelo::ChaveDoLaudo {
            hash_recurso: rec.hash.clone(),
            mm_por_unidade: 1000.0,
            versao_regras: 1,
        };
        let laudo = inspecao::Laudo {
            versao_das_regras: 1,
            mm_por_unidade: 1000.0,
            achados: Vec::new(),
            resumo: inspecao::ResumoDoLaudo::default(),
        };
        let bytes_laudo = serde_json::to_vec_pretty(&laudo).unwrap();
        doc.adicionar_laudo(&chave, bytes_laudo.clone());
        projeto
            .transacao("Importar bloco", |tx| {
                let recurso = tx.inserir(rec.clone());
                let ambiente = tx.inserir(modelo::Ambiente {
                    codigo: 0,
                    nome: "A".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                });
                tx.inserir(modelo::ObjetoMalha {
                    credito: None,
                    ambiente,
                    recurso,
                    nome: "bloco".into(),
                    posicao: modelo::Transformacao::identidade(),
                    dicas: None,
                    etiquetas: vec![],
                    partes_ocultas: vec![],
                    mm_por_unidade: None,
                    impressoes_das_partes: vec![],
                    quarentena: None,
                    partes_em_quarentena: Vec::new(),
                    impressoes_das_partes_em_quarentena: Vec::new(),
                    liberado_pela_pessoa: false,
                    recurso_original: None,
                    arquivo_original: None,
                    laudo: Some(chave.clone()),
                    parametrico: None,
                });
                Ok(())
            })
            .unwrap();
        doc.salvar_como(&destino, &projeto).unwrap();
        doc.fechar().unwrap();

        // Uma janela segura a trava; esta assume.
        let (mut dono, _) = pronta(ProjetoAberto::abrir(&destino, &cfg));
        let Aberta::Travada(alheia) = ProjetoAberto::abrir(&destino, &cfg).unwrap() else {
            panic!("devia estar travado");
        };
        let (mut assumiu, _) = pronta(ProjetoAberto::assumir(&destino, &alheia, &cfg));
        assert_eq!(
            assumiu.sessao.laudos().get(&chave.nome_arquivo()),
            Some(&bytes_laudo),
            "o laudo do arquivo tem de chegar à sessão assumida"
        );
        assumiu.salvar().unwrap();
        assumiu.encerrar(false).unwrap();
        dono.encerrar(false).unwrap();

        let (mut reaberto, _) = pronta(ProjetoAberto::abrir(&destino, &cfg));
        assert_eq!(
            reaberto.sessao.laudos().get(&chave.nome_arquivo()),
            Some(&bytes_laudo),
            "salvar a sessão assumida não pode apagar o laudo"
        );
        reaberto.encerrar(false).unwrap();
    }

    #[test]
    fn arquivo_trocado_por_fora_recusa_salvar_e_oferece_salvar_como() {
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("obra.axarq");
        let estranho = pasta.arquivo("estranho.axarq");
        let mut outro = novo(&pasta);
        outro.sessao.projeto().validar().unwrap();
        outro.salvar_como(&estranho).unwrap();
        outro.encerrar(false).unwrap();

        let mut p = novo(&pasta);
        p.salvar_como(&destino).unwrap();
        importar_decoracao_simples(&mut p);
        p.drenar();
        // Outro computador (ou a sincronização da pasta) troca o arquivo.
        std::fs::copy(&estranho, &destino).unwrap();
        let erro = p.salvar().unwrap_err();
        assert!(erro.mudou_por_fora(), "{erro}");
        assert!(!erro.trava_perdida());
        assert!(p.alterado(), "nada foi gravado");
        // Salvar como em outro caminho funciona.
        let copia = pasta.arquivo("copia.axarq");
        p.salvar_como(&copia).unwrap();
        assert!(!p.alterado());
        p.encerrar(false).unwrap();
    }

    #[test]
    fn a_thread_de_trabalho_renova_a_trava() {
        let pasta = Pasta::nova();
        let destino = pasta.arquivo("obra.axarq");
        let mut p = novo(&pasta);
        p.salvar_como(&destino).unwrap();
        let mut p = p.com_intervalos(Duration::from_millis(20), Duration::from_millis(60));
        let trava = arquivo::caminho_da_trava(&destino);
        let mtime = || std::fs::metadata(&trava).unwrap().modified().unwrap();
        let antes = mtime();
        let inicio = Instant::now();
        while mtime() == antes && inicio.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_ne!(mtime(), antes, "a trava devia ter sido renovada");
        p.encerrar(false).unwrap();
    }

    #[test]
    fn drenar_nao_espera_pela_thread_de_trabalho() {
        let pasta = Pasta::nova();
        let mut p = novo(&pasta);
        importar_decoracao_simples(&mut p);
        // A thread de trabalho (ou um salvar) está com o documento.
        let ocupado = Arc::clone(&p.documento);
        let guarda = travar(&ocupado);
        let t = Instant::now();
        assert!(p.drenar().is_empty());
        assert!(t.elapsed() < Duration::from_millis(500));
        assert!(
            p.sessao.tem_registros_pendentes(),
            "a fila fica para depois"
        );
        drop(guarda);
        assert!(p.drenar().is_empty());
        assert!(!p.sessao.tem_registros_pendentes());
        p.encerrar(true).unwrap();
    }

    #[test]
    fn encerrar_duas_vezes_nao_faz_nada() {
        let pasta = Pasta::nova();
        let mut p = novo(&pasta);
        p.encerrar(false).unwrap();
        p.encerrar(true).unwrap();
        // Sem documento: nada a entregar e a fila não cresce.
        importar_decoracao_simples(&mut p);
        assert!(p.drenar().is_empty());
        assert!(!p.sessao.tem_registros_pendentes());
    }

    #[test]
    fn textos_do_tempo_e_da_data() {
        assert_eq!(texto_salvo_ha(Duration::from_secs(5)), "salvo agora");
        assert_eq!(texto_salvo_ha(Duration::from_secs(125)), "salvo há 2 min");
        assert_eq!(texto_salvo_ha(Duration::from_secs(7300)), "salvo há 2 h");
        assert_eq!(texto_ha(Duration::from_secs(90_000)), "há 1 dias");
        assert_eq!(
            texto_da_data(DataHora::de_iso("2026-12-04T14:32:10Z").unwrap()),
            "04/12/2026 14:32 UTC"
        );
    }

    #[test]
    fn todo_aviso_tem_texto_em_portugues() {
        let avisos = [
            Aviso::RecuperacaoSemProtecao {
                motivo: "disco cheio".into(),
            },
            Aviso::RecursosAusentes {
                nomes: vec!["a.glb".into(), "b.glb".into()],
            },
            Aviso::RecursosCorrompidos {
                nomes: vec!["a.glb".into()],
            },
            Aviso::ArquivoRecriado {
                caminho: "x.axarq".into(),
            },
            Aviso::BloqueioNaoSuportado {
                caminho: "x".into(),
            },
        ];
        for a in avisos {
            let t = texto_do_aviso(&a);
            assert!(!t.is_empty() && !t.contains("Aviso do arquivo:"), "{t}");
        }
    }

    /// Projeto com dois móveis sem número (como o de um arquivo de antes da numeração).
    fn projeto_com_moveis_sem_numero() -> Projeto {
        let mut projeto = Projeto::novo("Obra");
        projeto
            .transacao("moveis", |tx| {
                let ambiente = tx.inserir(modelo::Ambiente {
                    codigo: 0,
                    nome: "Cozinha".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                });
                for nome in ["Balcão", "Aéreo"] {
                    tx.inserir(modelo::Movel {
                        proximo_numero_peca: 1,
                        ambiente,
                        nome: nome.into(),
                        posicao: modelo::Transformacao::identidade(),
                        receita: None,
                        ajustes: vec![],
                        encostado_em: None,
                        etiquetas: vec![],
                        numero: 0,
                        bancada: None,
                    });
                }
                Ok(())
            })
            .unwrap();
        projeto
    }

    fn numeros_dos_moveis(p: &ProjetoAberto) -> Vec<(String, u32)> {
        let mut v: Vec<_> = p
            .sessao
            .projeto()
            .moveis()
            .iter()
            .map(|(_, m)| (m.nome.clone(), m.numero))
            .collect();
        v.sort();
        v
    }

    #[test]
    fn abrir_arquivo_antigo_numera_os_moveis_sem_numero_e_avisa() {
        let pasta = Pasta::nova();
        let cfg = pasta.cfg();
        let destino = pasta.arquivo("antigo.axarq");
        let (mut p, _) = ProjetoAberto::novo(projeto_com_moveis_sem_numero(), &cfg);
        // Um projeto novo não é numerado sozinho: só a abertura de um arquivo.
        assert_eq!(
            numeros_dos_moveis(&p),
            [("Aéreo".into(), 0), ("Balcão".into(), 0)]
        );
        p.salvar_como(&destino).unwrap();
        p.encerrar(false).unwrap();

        let (mut r, textos) = pronta(ProjetoAberto::abrir(&destino, &cfg));
        assert_eq!(
            numeros_dos_moveis(&r),
            [("Aéreo".into(), 1), ("Balcão".into(), 2)]
        );
        assert!(r.alterado(), "numerar muda o projeto: pede para salvar");
        assert!(
            textos.iter().any(|t| t.contains("numeração fixa")),
            "{textos:?}"
        );
        assert_eq!(r.sessao.projeto().meta().proximo_numero_movel, 3);
        // Não entra no desfazer: desfazer devolveria o projeto ao estado sem número.
        assert!(!r.sessao.pode_desfazer());
        assert!(r.drenar().is_empty());
        r.salvar().unwrap();
        r.encerrar(false).unwrap();

        // Depois de salvo, reabrir não numera de novo, não avisa e não altera.
        let (r2, textos) = pronta(ProjetoAberto::abrir(&destino, &cfg));
        assert_eq!(
            numeros_dos_moveis(&r2),
            [("Aéreo".into(), 1), ("Balcão".into(), 2)]
        );
        assert!(textos.is_empty(), "{textos:?}");
        assert!(!r2.alterado());
    }

    #[test]
    fn numeracao_da_abertura_sobrevive_a_queda_pela_recuperacao() {
        let pasta = Pasta::nova();
        let cfg = pasta.cfg();
        let destino = pasta.arquivo("antigo.axarq");
        let (mut p, _) = ProjetoAberto::novo(projeto_com_moveis_sem_numero(), &cfg);
        p.salvar_como(&destino).unwrap();
        p.encerrar(false).unwrap();
        let (mut r, _) = pronta(ProjetoAberto::abrir(&destino, &cfg));
        assert!(r.drenar().is_empty());
        // "Queda": o programa some sem salvar. O passo da numeração está no diário.
        drop(r);
        let Aberta::Recuperacao(pendente) = ProjetoAberto::abrir(&destino, &cfg).unwrap() else {
            panic!("devia oferecer a recuperação");
        };
        assert_eq!(pendente.passos(), 1, "a numeração");
        let (r2, _) = ProjetoAberto::recuperar(*pendente, &cfg).unwrap();
        assert_eq!(
            numeros_dos_moveis(&r2),
            [("Aéreo".into(), 1), ("Balcão".into(), 2)]
        );
    }

    #[test]
    fn abrir_somente_leitura_nao_numera() {
        let pasta = Pasta::nova();
        let cfg = pasta.cfg();
        let destino = pasta.arquivo("antigo.axarq");
        let (mut p, _) = ProjetoAberto::novo(projeto_com_moveis_sem_numero(), &cfg);
        p.salvar_como(&destino).unwrap();
        p.encerrar(false).unwrap();
        let (r, textos) = ProjetoAberto::abrir_somente_leitura(&destino, &cfg).unwrap();
        assert_eq!(
            numeros_dos_moveis(&r),
            [("Aéreo".into(), 0), ("Balcão".into(), 0)]
        );
        assert!(textos.is_empty(), "{textos:?}");
        assert!(!r.alterado());
    }
}

#[cfg(test)]
mod sondas {
    use super::*;
    use importador::recursos::{RecursosEmMemoria, SemRecursos};
    use std::sync::atomic::{AtomicU32, Ordering};

    struct Pasta(PathBuf);
    impl Pasta {
        fn nova() -> Self {
            static N: AtomicU32 = AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!(
                "axarq-sonda-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Pasta(p)
        }
        fn arquivo(&self, nome: &str) -> PathBuf {
            self.0.join(nome)
        }
        fn cfg(&self) -> Configuracao {
            let mut c = Configuracao::padrao();
            c.pasta_recuperacao = Some(self.0.join("recuperacao"));
            c
        }
    }
    impl Drop for Pasta {
        fn drop(&mut self) {
            if std::env::var_os("SONDA_MANTER").is_none() {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    fn obj(k: u32) -> String {
        format!("o tri\nv 0 0 0\nv {} 0 0\nv 0 100 0\nf 1 2 3\n", 100 + k)
    }
    const OBJ_COM_MTL: &str =
        "mtllib m.mtl\no tri\nv 0 0 0\nv 100 0 0\nv 0 100 0\nusemtl mat\nf 1 2 3\n";
    fn mtl(k: u32) -> Vec<u8> {
        format!("newmtl mat\nKd {} 0 1\n", (k % 10) as f64 / 10.0).into_bytes()
    }

    // ---- S1 (revisão do .axarq, O1): uma decoração que o arquivo recusa não trava as gravações.
    fn limite_pequeno(pasta: &Pasta) -> Configuracao {
        let mut cfg = pasta.cfg();
        cfg.limites.max_entrada = 8_000; // o OBJ simples (~500 B em .glb) cabe; a malha densa (~17 KiB) não.
        cfg
    }

    #[test]
    fn s1_importar_o_que_passa_do_limite_do_arquivo_e_recusado_com_mensagem_clara() {
        let pasta = Pasta::nova();
        let cfg = limite_pequeno(&pasta);
        let (mut p, _) = ProjetoAberto::novo(Projeto::novo("Obra"), &cfg);
        p.sessao
            .importar_decoracao(obj(0).as_bytes(), "a.obj", &SemRecursos)
            .unwrap();
        let grande = obj_com_triangulos(10, 200);
        let erro = p
            .sessao
            .importar_decoracao(&grande, "grande.obj", &SemRecursos)
            .unwrap_err();
        let texto = erro.to_string();
        assert!(
            texto.contains("grande.obj") && texto.contains("aceita até"),
            "{texto}"
        );
        assert!(p.sessao.mensagem().contains("grande.obj"));
        // O projeto continua igual e grava normalmente.
        assert_eq!(p.sessao.projeto().recursos().len(), 1);
        assert!(p.drenar().is_empty());
        p.salvar_como(&pasta.arquivo("a.axarq")).unwrap();
        assert!(p.tomar_problemas_ao_salvar().is_empty());
    }

    #[test]
    fn s1_o_total_das_decoracoes_citadas_tambem_tem_teto_e_o_desfeito_nao_pesa() {
        let pasta = Pasta::nova();
        let cfg = pasta.cfg();
        let (mut p, _) = ProjetoAberto::novo(Projeto::novo("Obra"), &cfg);
        let tamanho = |p: &ProjetoAberto| {
            p.sessao
                .arquivos_dos_recursos()
                .values()
                .map(|a| a.conteudo_no_arquivo().len() as u64)
                .sum::<u64>()
        };
        p.sessao
            .importar_decoracao(obj(0).as_bytes(), "a.obj", &SemRecursos)
            .unwrap();
        let um = tamanho(&p);
        // Cabe uma e meia: a segunda não.
        p.sessao
            .definir_limites_de_decoracao(Some(editor::LimitesDeDecoracao {
                por_decoracao: 1000,
                total: um + um / 2,
            }));
        let erro = p
            .sessao
            .importar_decoracao(obj(1).as_bytes(), "b.obj", &SemRecursos)
            .unwrap_err();
        assert!(erro.to_string().contains("não cabe"), "{erro}");
        // Desfeita a primeira, a segunda cabe (o que foi desfeito não pesa).
        p.sessao.desfazer().unwrap();
        p.sessao
            .importar_decoracao(obj(1).as_bytes(), "b.obj", &SemRecursos)
            .unwrap();
    }

    #[test]
    fn s1_recurso_que_o_arquivo_recusa_nao_impede_de_salvar_o_resto_e_e_dito() {
        let pasta = Pasta::nova();
        let cfg = limite_pequeno(&pasta);
        let (mut p, _) = ProjetoAberto::novo(Projeto::novo("Obra"), &cfg);
        // Sem o teto da sessão (como um arquivo antigo ou outro programa): o arquivo recusa.
        p.sessao.definir_limites_de_decoracao(None);
        p.sessao
            .importar_decoracao(obj(0).as_bytes(), "a.obj", &SemRecursos)
            .unwrap();
        let grande = obj_com_triangulos(11, 200);
        p.sessao
            .importar_decoracao(&grande, "grande.obj", &SemRecursos)
            .unwrap();
        let eventos = p.drenar();
        let textos: Vec<_> = eventos
            .iter()
            .filter_map(|e| match e {
                Evento::Erro(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(textos.len(), 1, "{eventos:?}");
        assert!(textos[0].contains("grande.obj"), "{textos:?}");
        // Não repete a cada tique.
        p.sessao
            .importar_decoracao(obj(2).as_bytes(), "c.obj", &SemRecursos)
            .unwrap();
        assert!(p.drenar().is_empty());
        // Salvar grava o resto, diz qual ficou de fora e o projeto continua alterado.
        p.salvar_como(&pasta.arquivo("a.axarq")).unwrap();
        let problemas = p.tomar_problemas_ao_salvar();
        assert_eq!(problemas.len(), 1, "{problemas:?}");
        assert!(problemas[0].contains("grande.obj"), "{problemas:?}");
        assert!(p.alterado());
        // Desfazer a importação grande e salvar de novo: sem problema, e o projeto fica salvo.
        // (A ordem: a grande foi a segunda importação; desfaz c.obj antes.)
        p.sessao.desfazer().unwrap();
        p.sessao.desfazer().unwrap();
        p.salvar().unwrap();
        assert!(p.tomar_problemas_ao_salvar().is_empty());
        assert!(!p.alterado());
        assert_eq!(p.sessao.projeto().recursos().len(), 1);
    }

    // ---- S2: segunda perda de trava (depois de salvar como) não é avisada pela thread.
    #[test]
    fn s2_segunda_perda_de_trava_nao_avisada() {
        let pasta = Pasta::nova();
        let cfg = pasta.cfg();
        let a = pasta.arquivo("a.axarq");
        let b = pasta.arquivo("b.axarq");
        let (p, _) = ProjetoAberto::novo(Projeto::novo("Obra"), &cfg);
        let mut p = p.com_intervalos(Duration::from_millis(20), Duration::from_millis(40));
        p.salvar_como(&a).unwrap();
        let esperar = |p: &mut ProjetoAberto| {
            let t = Instant::now();
            while t.elapsed() < Duration::from_secs(4) {
                if p.tomar_eventos()
                    .iter()
                    .any(|e| matches!(e, Evento::TravaPerdida { .. }))
                {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            false
        };
        let Aberta::Travada(t) = ProjetoAberto::abrir(&a, &cfg).unwrap() else {
            panic!()
        };
        let Aberta::Pronta(outro, _) = ProjetoAberto::assumir(&a, &t, &cfg).unwrap() else {
            panic!()
        };
        assert!(esperar(&mut p), "primeira perda avisada");
        p.salvar_como(&b).unwrap();
        assert!(!p.trava_perdida());
        let Aberta::Travada(t2) = ProjetoAberto::abrir(&b, &cfg).unwrap() else {
            panic!()
        };
        let Aberta::Pronta(outro2, _) = ProjetoAberto::assumir(&b, &t2, &cfg).unwrap() else {
            panic!()
        };
        let avisou = esperar(&mut p);
        eprintln!(
            "segunda perda avisada pela thread: {avisou}; trava_perdida()={}",
            p.trava_perdida()
        );
        // E o trabalho feito agora não vai para a recuperação, sem aviso:
        p.sessao
            .importar_decoracao(obj(1).as_bytes(), "x.obj", &SemRecursos)
            .unwrap();
        eprintln!("drenar depois da perda: {:?}", p.drenar());
        drop((outro, outro2));
        assert!(avisou, "SONDA: segunda perda de trava não avisada");
    }

    // ---- S3: sequência aleatória; queda; recuperar dá exatamente o projeto de antes da queda.
    struct Lcg(u64);
    impl Lcg {
        fn n(&mut self, m: u32) -> u32 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((self.0 >> 33) % u64::from(m)) as u32
        }
    }

    fn reabrir(caminho: Option<&Path>, cfg: &Configuracao) -> ProjetoAberto {
        match caminho {
            Some(c) => match ProjetoAberto::abrir(c, cfg).unwrap() {
                Aberta::Pronta(p, t) => {
                    assert!(t.is_empty(), "{t:?}");
                    *p
                }
                Aberta::Recuperacao(r) => {
                    let (p, t) = ProjetoAberto::recuperar(*r, cfg).unwrap();
                    assert!(t.is_empty(), "{t:?}");
                    p
                }
                Aberta::Travada(_) => panic!("travada"),
            },
            None => {
                let r = proxima_recuperacao_sem_arquivo(cfg).expect("recuperação sem arquivo");
                let (p, t) = ProjetoAberto::recuperar(r, cfg).unwrap();
                assert!(t.is_empty(), "{t:?}");
                p
            }
        }
    }

    fn conferir_cena(p: &mut ProjetoAberto) {
        // Cada recurso citado tem cena e bytes na sessão.
        for (id, r) in p.sessao.projeto().recursos().iter() {
            assert!(
                p.sessao.arquivos_dos_recursos().contains_key(&r.hash),
                "bytes de {}",
                r.nome_original
            );
            assert!(
                p.sessao
                    .cenas_importadas()
                    .keys()
                    .any(|chave| chave.recurso == id),
                "cena de {}",
                r.nome_original
            );
        }
    }

    fn rodar(semente: u64, passos: usize, intervalo: Option<Duration>) {
        let pasta = Pasta::nova();
        let cfg = pasta.cfg();
        let destino = pasta.arquivo("obra.axarq");
        let mut rng = Lcg(semente);
        let (p, _) = ProjetoAberto::novo(Projeto::novo("Obra"), &cfg);
        let mut p = match intervalo {
            Some(i) => p.com_intervalos(i, i * 3),
            None => p,
        };
        let mut salvo: Option<Projeto> = None; // o que está no arquivo
        let mut log = Vec::new();
        for _ in 0..passos {
            let op = rng.n(9);
            log.push(op);
            match op {
                0 | 1 => {
                    let k = rng.n(4);
                    let _ = p.sessao.importar_decoracao(
                        obj(k).as_bytes(),
                        &format!("s{k}.obj"),
                        &SemRecursos,
                    );
                }
                2 => {
                    let k = rng.n(3);
                    let fonte = RecursosEmMemoria::novo().com("m.mtl", mtl(k));
                    let _ = p.sessao.importar_decoracao(
                        OBJ_COM_MTL.as_bytes(),
                        &format!("c{k}.obj"),
                        &fonte,
                    );
                }
                3 => {
                    p.sessao.desfazer();
                }
                4 => {
                    p.sessao.refazer();
                }
                5 => {
                    let ev = p.drenar();
                    assert!(ev.is_empty(), "{ev:?}");
                }
                6 => {
                    let r = if p.caminho().is_some() {
                        p.salvar()
                    } else {
                        p.salvar_como(&destino)
                    };
                    r.unwrap_or_else(|e| panic!("salvar: {e} ({log:?})"));
                    salvo = Some(p.sessao.projeto().clone());
                    assert!(!p.alterado());
                }
                7 | 8 => {
                    // Queda (com a fila entregue: o que o tique entregaria).
                    while p.sessao.tem_registros_pendentes() {
                        let ev = p.drenar();
                        assert!(ev.is_empty(), "{ev:?}");
                    }
                    let antes = p.sessao.projeto().clone();
                    let alterado = p.alterado();
                    let caminho = p.caminho().map(Path::to_path_buf);
                    drop(p);
                    if caminho.is_none() && !alterado {
                        // Nada a recuperar: começa de novo.
                        let (n, _) = ProjetoAberto::novo(Projeto::novo("Obra"), &cfg);
                        p = n;
                        if antes != *p.sessao.projeto() {
                            // Projeto novo inalterado = vazio.
                        }
                        continue;
                    }
                    p = reabrir(caminho.as_deref(), &cfg);
                    if let Some(i) = intervalo {
                        p = p.com_intervalos(i, i * 3);
                    }
                    assert!(
                        *p.sessao.projeto() == antes,
                        "SONDA: recuperação diferente do projeto antes da queda (semente {semente}, {log:?})"
                    );
                    conferir_cena(&mut p);
                    if caminho.is_some() && !alterado {
                        assert!(!p.alterado());
                    }
                }
                _ => unreachable!(),
            }
        }
        // Fim: salva, reabre do arquivo e confere.
        let ev = p.drenar();
        assert!(ev.is_empty(), "{ev:?}");
        if p.caminho().is_some() {
            p.salvar().unwrap();
        } else {
            p.salvar_como(&destino).unwrap();
        }
        let final_ = p.sessao.projeto().clone();
        p.encerrar(false).unwrap();
        let mut r = reabrir(Some(&destino), &cfg);
        assert!(*r.sessao.projeto() == final_, "reaberto difere ({log:?})");
        assert!(!r.alterado());
        conferir_cena(&mut r);
        r.encerrar(false).unwrap();
        let _ = salvo;
    }

    #[test]
    fn s3_sequencias_aleatorias_com_quedas() {
        for semente in 0..60 {
            rodar(semente, 40, None);
        }
    }

    #[test]
    fn s3b_sequencias_com_thread_rapida() {
        for semente in 100..120 {
            rodar(semente, 40, Some(Duration::from_millis(1)));
        }
    }

    // ---- S4: queda SEM drenar a fila (o que acontece em até 250 ms).
    #[test]
    fn s4_encerrar_sem_drenar_perde_registros_da_recuperacao() {
        let pasta = Pasta::nova();
        let cfg = pasta.cfg();
        let destino = pasta.arquivo("obra.axarq");
        let (mut p, _) = ProjetoAberto::novo(Projeto::novo("Obra"), &cfg);
        p.salvar_como(&destino).unwrap();
        p.sessao
            .importar_decoracao(obj(0).as_bytes(), "a.obj", &SemRecursos)
            .unwrap();
        p.drenar();
        p.sessao
            .importar_decoracao(obj(1).as_bytes(), "b.obj", &SemRecursos)
            .unwrap();
        let antes = p.sessao.projeto().clone();
        // encerrar(false) sem drenar (como o fim de main.rs ou o substituir).
        p.encerrar(false).unwrap();
        let r = reabrir(Some(&destino), &cfg);
        eprintln!(
            "malhas antes: {}, recuperadas: {}",
            antes.malhas().len(),
            r.sessao.projeto().malhas().len()
        );
        assert!(
            *r.sessao.projeto() == antes,
            "SONDA: encerrar(false) não entrega a fila"
        );
    }

    // ---- S5 (forte): o pacote .axmod de uma parte só (feito por outro programa) é regravado
    // sem perda, sem problema ao salvar e sem "alterado".
    #[test]
    fn s5_axmod_de_uma_parte_so_e_regravado_bit_a_bit() {
        use editor::recurso_arquivo::empacotar;
        let pasta = Pasta::nova();
        let cfg = pasta.cfg();
        let destino = pasta.arquivo("obra.axarq");
        let pacote = empacotar(
            "x.obj",
            obj(0).as_bytes(),
            &std::collections::BTreeMap::new(),
        );
        let mut projeto = Projeto::novo("Obra");
        let mut doc = Documento::novo(&projeto, cfg.clone()).unwrap();
        let rec = doc
            .adicionar_recurso(pacote.clone(), "axmod", "x.obj")
            .unwrap();
        projeto
            .transacao("Importar", |tx| {
                let recurso = tx.inserir(rec.clone());
                let ambiente = tx.inserir(modelo::Ambiente {
                    codigo: 0,
                    nome: "A".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                });
                tx.inserir(modelo::ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    ambiente,
                    recurso,
                    nome: "x".into(),
                    posicao: modelo::Transformacao::identidade(),
                    dicas: None,
                    etiquetas: vec![],
                    partes_ocultas: vec![],
                    mm_por_unidade: None,
                    impressoes_das_partes: vec![],
                    quarentena: None,
                    partes_em_quarentena: Vec::new(),
                    impressoes_das_partes_em_quarentena: Vec::new(),
                    liberado_pela_pessoa: false,
                    recurso_original: None,
                    arquivo_original: None,
                    laudo: None,
                });
                Ok(())
            })
            .unwrap();
        doc.salvar_como(&destino, &projeto).unwrap();
        doc.fechar().unwrap();
        let Aberta::Pronta(mut p, textos) = ProjetoAberto::abrir(&destino, &cfg).unwrap() else {
            panic!()
        };
        // O pacote de uma parte só vira decoração ilegível (dita ao abrir) e é regravado como está.
        assert!(textos.iter().any(|t| t.contains("x.obj")), "{textos:?}");
        p.sessao
            .importar_decoracao(obj(1).as_bytes(), "y.obj", &SemRecursos)
            .unwrap();
        assert!(p.drenar().is_empty());
        p.salvar().unwrap();
        assert!(p.tomar_problemas_ao_salvar().is_empty());
        assert!(!p.alterado());
        p.encerrar(false).unwrap();
        let Aberta::Pronta(r, _) = ProjetoAberto::abrir(&destino, &cfg).unwrap() else {
            panic!()
        };
        let d = travar(&r.documento);
        let nome = format!("{}.axmod", rec.hash);
        assert_eq!(
            d.as_ref().unwrap().recursos().get(&nome),
            Some(&pacote),
            "pacote regravado bit a bit"
        );
    }

    // ---- S7 (O4): o documento retém as importações desfeitas; o teto da sessão desconta isso e
    // recusa já na importação, com a saída certa na mensagem.
    fn obj_com_triangulos(k: u32, n: usize) -> Vec<u8> {
        use std::fmt::Write;
        let mut s = String::with_capacity(n * 48);
        let dx = (k as f64) * 0.5;
        for i in 0..n {
            let x = ((i % 100) as f64) * 2.0 + dx;
            let y = ((i / 100) as f64) * 2.0;
            let base = i * 3 + 1;
            let _ = writeln!(s, "v {x} {y} 0");
            let _ = writeln!(s, "v {} {y} 0", x + 1.5);
            let _ = writeln!(s, "v {x} {} 1", y + 1.5);
            let _ = writeln!(s, "f {base} {} {}", base + 1, base + 2);
        }
        s.into_bytes()
    }

    #[test]
    fn s7_o_teto_desconta_o_que_o_documento_retem_das_importacoes_desfeitas() {
        let pasta = Pasta::nova();
        let mut cfg = pasta.cfg();
        // 10 MiB total − 1,25 MiB (folga JSON) − 8 MiB (folga miniatura) = 768 KiB para decorações.
        cfg.limites.max_total = 10 << 20;
        cfg.limites.max_entrada = 512 << 10;
        let (mut p, _) = ProjetoAberto::novo(Projeto::novo("Obra"), &cfg);
        // g0 e g1 (~340 KiB cada em .glb): importadas, entregues ao documento e desfeitas.
        for k in 0..2 {
            p.sessao
                .importar_decoracao(
                    &obj_com_triangulos(k, 7_000),
                    &format!("g{k}.obj"),
                    &SemRecursos,
                )
                .unwrap();
            assert!(p.drenar().is_empty());
            p.sessao.desfazer().unwrap();
        }
        assert!(p.sessao.projeto().recursos().is_empty());
        // g2 (~340 KiB) não cabe: o documento retém g0 e g1 (~680 KiB) e o teto é de 768 KiB. A
        // recusa é já na importação, e a mensagem diz o que fazer.
        let erro = p
            .sessao
            .importar_decoracao(&obj_com_triangulos(2, 7_000), "g2.obj", &SemRecursos)
            .unwrap_err();
        let texto = erro.to_string();
        assert!(
            texto.contains("g2.obj")
                && texto.contains("importadas e desfeitas")
                && texto.contains("salve o projeto para liberar"),
            "{texto}"
        );
        assert!(!p.sessao.tem_registros_pendentes() || p.drenar().is_empty());
        // Nada ficou de fora ao salvar.
        p.salvar_como(&pasta.arquivo("a.axarq")).unwrap();
        assert!(p.tomar_problemas_ao_salvar().is_empty());
        assert!(!p.alterado());
        // A saída dita funciona **sem fechar**: salvar soltou o desfeito, e a importação cabe.
        p.sessao
            .importar_decoracao(&obj_com_triangulos(2, 7_000), "g2.obj", &SemRecursos)
            .unwrap();
        assert!(p.drenar().is_empty());
        p.salvar().unwrap();
        assert!(p.tomar_problemas_ao_salvar().is_empty());
        assert_eq!(p.sessao.projeto().recursos().len(), 1);
        p.encerrar(false).unwrap();
        let Aberta::Pronta(p, _) = ProjetoAberto::abrir(&pasta.arquivo("a.axarq"), &cfg).unwrap()
        else {
            panic!()
        };
        assert_eq!(p.sessao.projeto().recursos().len(), 1);
        assert_eq!(p.sessao.cenas_importadas().len(), 1);
    }

    // ---- P1: salvar solta do documento o que o projeto gravado não cita.
    #[test]
    fn p1_importar_desfazer_salvar_libera_o_total_na_memoria_do_documento() {
        let pasta = Pasta::nova();
        let (mut p, _) = ProjetoAberto::novo(Projeto::novo("Obra"), &pasta.cfg());
        p.sessao
            .importar_decoracao(obj(0).as_bytes(), "a.obj", &SemRecursos)
            .unwrap();
        assert!(p.drenar().is_empty());
        let nome_do_recurso = {
            let (_, r) = p.sessao.projeto().recursos().iter().next().unwrap();
            format!("{}.{}", r.hash, r.extensao)
        };
        assert!(p.entregues.contains_key(&nome_do_recurso));
        p.sessao.desfazer().unwrap();
        assert!(p.drenar().is_empty());
        // Desfeito, mas retido pelo documento (e contado no total) até salvar.
        assert!(p.entregues.contains_key(&nome_do_recurso));
        assert!(
            travar(&p.documento)
                .as_ref()
                .unwrap()
                .recursos()
                .contains_key(&nome_do_recurso)
        );

        p.salvar_como(&pasta.arquivo("a.axarq")).unwrap();
        assert!(p.entregues.is_empty(), "{:?}", p.entregues);
        assert!(travar(&p.documento).as_ref().unwrap().recursos().is_empty());
        // A sessão guarda os bytes (um refazer precisa deles), mas já não há o que descontar.
        assert_eq!(p.sessao.arquivos_dos_recursos().len(), 1);
    }

    #[test]
    fn p1_importar_desfazer_salvar_refazer_salvar_reabrir_a_decoracao_esta_la() {
        let pasta = Pasta::nova();
        let cfg = pasta.cfg();
        let destino = pasta.arquivo("a.axarq");
        let (mut p, _) = ProjetoAberto::novo(Projeto::novo("Obra"), &cfg);
        p.sessao
            .importar_decoracao(obj(0).as_bytes(), "a.obj", &SemRecursos)
            .unwrap();
        assert!(p.drenar().is_empty());
        p.sessao.desfazer().unwrap();
        assert!(p.drenar().is_empty());
        p.salvar_como(&destino).unwrap();
        assert!(p.sessao.projeto().malhas().is_empty());

        // Refazer depois de salvar: o projeto cita o recurso de novo e o documento o recebe de
        // novo, a partir da sessão.
        assert!(p.sessao.refazer().is_some());
        assert!(p.drenar().is_empty());
        assert_eq!(p.entregues.len(), 1);
        p.salvar().unwrap();
        assert!(p.tomar_problemas_ao_salvar().is_empty());
        assert!(!p.alterado());
        p.encerrar(false).unwrap();

        let Aberta::Pronta(mut p, avisos) = ProjetoAberto::abrir(&destino, &cfg).unwrap() else {
            panic!()
        };
        assert!(avisos.is_empty(), "{avisos:?}");
        assert_eq!(p.sessao.projeto().malhas().len(), 1);
        assert_eq!(p.sessao.projeto().recursos().len(), 1);
        assert_eq!(p.sessao.cenas_importadas().len(), 1);
        assert_eq!(p.sessao.cena().objetos.len(), 1, "a decoração é desenhada");
    }

    #[test]
    fn p1_refazer_e_salvar_sem_drenar_entre_os_passos_tambem_leva_a_decoracao() {
        // O mesmo caminho, mas salvando direto depois do refazer (sem o tique que drena).
        let pasta = Pasta::nova();
        let cfg = pasta.cfg();
        let destino = pasta.arquivo("b.axarq");
        let (mut p, _) = ProjetoAberto::novo(Projeto::novo("Obra"), &cfg);
        p.sessao
            .importar_decoracao(obj(1).as_bytes(), "b.obj", &SemRecursos)
            .unwrap();
        p.sessao.desfazer().unwrap();
        p.salvar_como(&destino).unwrap();
        p.sessao.refazer().unwrap();
        p.salvar().unwrap();
        p.encerrar(false).unwrap();
        let Aberta::Pronta(p, _) = ProjetoAberto::abrir(&destino, &cfg).unwrap() else {
            panic!()
        };
        assert_eq!(p.sessao.projeto().malhas().len(), 1);
        assert_eq!(p.sessao.cenas_importadas().len(), 1);
    }

    // ---- P2: reimportar depois de desfazer não conta os bytes duas vezes no teto.
    #[test]
    fn p2_reimportar_o_mesmo_modelo_depois_de_desfazer_cabe_no_teto() {
        let pasta = Pasta::nova();
        let mut cfg = pasta.cfg();
        cfg.limites.max_total = 10 << 20;
        cfg.limites.max_entrada = 512 << 10;
        let (mut p, _) = ProjetoAberto::novo(Projeto::novo("Obra"), &cfg);
        // ~430 KiB: duas cópias (~860 KiB) passariam dos 768 KiB; uma só cabe.
        let modelo = obj_com_triangulos(0, 9_000);
        p.sessao
            .importar_decoracao(&modelo, "g.obj", &SemRecursos)
            .unwrap();
        assert!(p.drenar().is_empty());
        p.sessao.desfazer().unwrap();
        assert!(p.drenar().is_empty());
        p.sessao
            .importar_decoracao(&modelo, "g.obj", &SemRecursos)
            .expect("o documento já retém estes bytes: não soma de novo");
        assert!(p.drenar().is_empty());
        p.salvar_como(&pasta.arquivo("a.axarq")).unwrap();
        assert!(p.tomar_problemas_ao_salvar().is_empty());
    }

    #[test]
    fn s7_a_decoracao_ilegivel_ao_abrir_tambem_conta_no_total() {
        // RN5: o documento soma os bytes da decoração que a sessão não conseguiu ler.
        use editor::recurso_arquivo::empacotar;
        let pasta = Pasta::nova();
        let mut cfg = pasta.cfg();
        cfg.limites.max_total = 10 << 20;
        cfg.limites.max_entrada = 512 << 10;
        let destino = pasta.arquivo("obra.axarq");
        let pacote = empacotar(
            "x.obj",
            &vec![b'x'; 340_000],
            &std::collections::BTreeMap::new(),
        );
        let mut projeto = Projeto::novo("Obra");
        let mut doc = Documento::novo(&projeto, cfg.clone()).unwrap();
        let rec = doc.adicionar_recurso(pacote, "axmod", "x.obj").unwrap();
        projeto
            .transacao("Importar", |tx| {
                let recurso = tx.inserir(rec.clone());
                let ambiente = tx.inserir(modelo::Ambiente {
                    codigo: 0,
                    nome: "A".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                });
                tx.inserir(modelo::ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    ambiente,
                    recurso,
                    nome: "x".into(),
                    posicao: modelo::Transformacao::identidade(),
                    dicas: None,
                    etiquetas: vec![],
                    partes_ocultas: vec![],
                    mm_por_unidade: None,
                    impressoes_das_partes: vec![],
                    quarentena: None,
                    partes_em_quarentena: Vec::new(),
                    impressoes_das_partes_em_quarentena: Vec::new(),
                    liberado_pela_pessoa: false,
                    recurso_original: None,
                    arquivo_original: None,
                    laudo: None,
                });
                Ok(())
            })
            .unwrap();
        doc.salvar_como(&destino, &projeto).unwrap();
        doc.fechar().unwrap();
        let Aberta::Pronta(mut p, _) = ProjetoAberto::abrir(&destino, &cfg).unwrap() else {
            panic!()
        };
        // ~340 KiB ilegíveis + ~340 KiB novos = ~680 KiB cabem; mais ~340 KiB (~1020 > 768) não.
        p.sessao
            .importar_decoracao(&obj_com_triangulos(1, 7_000), "g1.obj", &SemRecursos)
            .unwrap();
        let erro = p
            .sessao
            .importar_decoracao(&obj_com_triangulos(2, 7_000), "g2.obj", &SemRecursos)
            .unwrap_err();
        assert!(erro.to_string().contains("não cabe"), "{erro}");
    }

    // ---- S6: grava e reabre; os recursos voltam bit a bit; nova gravação não muda os recursos.
    #[test]
    fn s6_bit_a_bit() {
        let pasta = Pasta::nova();
        let cfg = pasta.cfg();
        let a = pasta.arquivo("a.axarq");
        let b = pasta.arquivo("b.axarq");
        let (mut p, _) = ProjetoAberto::novo(Projeto::novo("Obra"), &cfg);
        let tex: Vec<u8> = (0..=255u8).cycle().take(5000).collect();
        let mtl = b"newmtl mat\nKd 1 1 1\nmap_Kd tex/t.png\n".to_vec();
        let fonte = RecursosEmMemoria::novo()
            .com("m.mtl", mtl.clone())
            .com("tex/t.png", tex.clone());
        p.sessao
            .importar_decoracao(OBJ_COM_MTL.as_bytes(), "c.obj", &fonte)
            .unwrap();
        let antes: Vec<_> = p.sessao.arquivos_dos_recursos().values().cloned().collect();
        eprintln!(
            "externos lidos: {:?}",
            antes[0].externos.keys().collect::<Vec<_>>()
        );
        p.salvar_como(&a).unwrap();
        p.encerrar(false).unwrap();
        let Aberta::Pronta(mut r, t) = ProjetoAberto::abrir(&a, &cfg).unwrap() else {
            panic!()
        };
        assert!(t.is_empty(), "{t:?}");
        let depois: Vec<_> = r.sessao.arquivos_dos_recursos().values().cloned().collect();
        assert_eq!(antes, depois);
        r.salvar_como(&b).unwrap();
        r.encerrar(false).unwrap();
        if std::env::var_os("SONDA_MANTER").is_some() {
            eprintln!("PASTA {}", pasta.0.display());
        }
    }

    // RN1: um evento de perda de trava que a thread deixou na fila antes de um "salvar como" não
    // marca o arquivo novo (que é nosso) como perdido.
    #[test]
    fn evento_velho_de_trava_depois_de_salvar_como_nao_marca_o_arquivo_novo() {
        let pasta = Pasta::nova();
        let cfg = pasta.cfg();
        let a = pasta.arquivo("a.axarq");
        let b = pasta.arquivo("b.axarq");
        let (p, _) = ProjetoAberto::novo(Projeto::novo("Obra"), &cfg);
        let mut p = p.com_intervalos(Duration::from_millis(20), Duration::from_millis(40));
        p.salvar_como(&a).unwrap();
        let Aberta::Travada(t) = ProjetoAberto::abrir(&a, &cfg).unwrap() else {
            panic!()
        };
        let Aberta::Pronta(outro, _) = ProjetoAberto::assumir(&a, &t, &cfg).unwrap() else {
            panic!()
        };
        // A thread viu a perda e pôs o evento na fila.
        let t0 = Instant::now();
        while p.eventos.lock().unwrap().is_empty() && t0.elapsed() < Duration::from_secs(4) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!p.eventos.lock().unwrap().is_empty(), "a thread avisou");
        // A pessoa salvou como antes de o tique ler o evento.
        p.salvar_como(&b).unwrap();
        let ev = p.tomar_eventos();
        assert!(
            !ev.iter()
                .any(|e| matches!(e, Evento::TravaPerdida { .. } | Evento::Aviso(_))),
            "{ev:?}"
        );
        assert!(!p.trava_perdida());
        drop(outro);
    }

    // RN3: com duas recuperações de projetos nunca salvos, depois de recuperar a primeira a
    // outra é contada como esperando (a que está em uso não entra).
    #[test]
    fn recuperacoes_esperando_nao_contam_a_que_a_janela_ja_recuperou() {
        let pasta = Pasta::nova();
        let cfg = pasta.cfg();
        for k in 0..2 {
            let (mut p, _) = ProjetoAberto::novo(Projeto::novo("Obra"), &cfg);
            p.sessao
                .importar_decoracao(obj(k).as_bytes(), "a.obj", &SemRecursos)
                .unwrap();
            assert!(p.drenar().is_empty());
            drop(p); // queda
        }
        assert_eq!(recuperacoes_sem_arquivo_esperando(&cfg), 2);
        let primeira = proxima_recuperacao_sem_arquivo(&cfg).expect("há recuperação");
        let (recuperado, _) = ProjetoAberto::recuperar(primeira, &cfg).unwrap();
        assert!(recuperado.alterado());
        assert_eq!(recuperacoes_sem_arquivo_esperando(&cfg), 1);
    }

    // Projeto antigo: o recurso do bloco é o OBJ com o .mtl (o pacote). Corrigir e salvar tira o OBJ do
    // arquivo; desfazer, salvar de novo no MESMO documento e reabrir devolvem os mesmos bytes.
    #[test]
    fn copia_que_perderia_o_original_guardado_e_recusada_sem_gravar_o_destino() {
        let pasta = Pasta::nova();
        let mut cfg = pasta.cfg();
        cfg.limites.max_total = 10 << 20;
        cfg.limites.max_entrada = 9 << 20;
        // Original `.obj` legível de ~340 KB: um triângulo e comentários `#` até completar.
        let mut obj = String::from("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n");
        while obj.len() < 340 * 1024 {
            obj.push_str("# preenchimento do original\n");
        }
        let cena = importador::ler_bytes(
            importador::Formato::Obj,
            b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n",
            &SemRecursos,
            &importador::Opcoes::default(),
        )
        .expect("ler obj");
        let glb_limpo = importador::escrita_glb::escrever_glb(&cena).expect("escrever glb");
        // `.axarq` antigo: bloco .glb limpo com o .obj como `recurso_original`.
        let a = pasta.arquivo("antigo.axarq");
        let mut projeto = Projeto::novo("Obra");
        let mut doc = Documento::novo(&projeto, cfg.clone()).unwrap();
        let rec_obj = doc
            .adicionar_recurso(obj.into_bytes(), "obj", "original.obj")
            .unwrap();
        let rec_glb = doc
            .adicionar_recurso(glb_limpo, "glb", "bloco.glb")
            .unwrap();
        projeto
            .transacao("Montar projeto antigo", |tx| {
                let id_glb = tx.inserir(rec_glb.clone());
                let id_obj = tx.inserir(rec_obj.clone());
                let ambiente = tx.inserir(modelo::Ambiente {
                    codigo: 0,
                    nome: "A".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                });
                tx.inserir(modelo::ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    ambiente,
                    recurso: id_glb,
                    nome: "bloco".into(),
                    posicao: modelo::Transformacao::translacao(0.0, 0.0, 0.0),
                    dicas: None,
                    etiquetas: vec![],
                    partes_ocultas: vec![],
                    mm_por_unidade: None,
                    impressoes_das_partes: vec![],
                    quarentena: None,
                    partes_em_quarentena: vec![],
                    impressoes_das_partes_em_quarentena: vec![],
                    liberado_pela_pessoa: false,
                    recurso_original: Some(id_obj),
                    arquivo_original: None,
                    laudo: None,
                });
                Ok(())
            })
            .expect("montar projeto antigo");
        doc.gravar_copia(&a, &projeto).unwrap();

        let Aberta::Pronta(pronta, _) = ProjetoAberto::abrir(&a, &cfg).expect("abrir") else {
            panic!("o .axarq antigo devia abrir pronto");
        };
        let mut p = *pronta;
        editor::faxina::executar_faxina(&mut p.sessao).expect("faxina");
        p.salvar().unwrap();
        // Um recurso que enche o documento: a cópia não cabe mais, e o original sairia dela.
        travar(&p.documento)
            .as_mut()
            .unwrap()
            .adicionar_recurso(vec![0; 8_900_000], "bin", "enche.bin")
            .unwrap();
        assert!(p.sessao.desfazer().is_some());

        let destino = pasta.arquivo("copia.axarq");
        let erro = p.salvar_copia_de_seguranca(&destino).unwrap_err();
        assert!(matches!(erro, ErroAoSalvar::CopiaIncompleta(_)), "{erro}");
        assert!(!destino.exists(), "a cópia incompleta não pode ser gravada");
    }

    #[test]
    fn obj_com_mtl_corrigido_salvo_desfeito_e_salvo_de_novo_volta_com_os_mesmos_bytes() {
        use editor::recurso_arquivo::empacotar;
        // Um cubo com uma face repetida (B03), que a correção tira.
        const CUBO_DUP_COM_MTL: &str = "mtllib m.mtl\no cubo\n\
            v 0 0 0\nv 400 0 0\nv 400 400 0\nv 0 400 0\n\
            v 0 0 400\nv 400 0 400\nv 400 400 400\nv 0 400 400\n\
            usemtl mat\nf 1 3 2\nf 1 3 2\nf 1 4 3\nf 5 6 7\nf 5 7 8\nf 1 2 6\nf 1 6 5\n\
            f 2 3 7\nf 2 7 6\nf 3 4 8\nf 3 8 7\nf 4 1 5\nf 4 5 8\n";
        let pasta = Pasta::nova();
        let cfg = pasta.cfg();
        let a = pasta.arquivo("a.axarq");
        let externos = std::collections::BTreeMap::from([("m.mtl".to_owned(), mtl(1))]);
        let pacote = empacotar("cubo.obj", CUBO_DUP_COM_MTL.as_bytes(), &externos);
        let mut projeto = Projeto::novo("Obra");
        let mut doc = Documento::novo(&projeto, cfg.clone()).unwrap();
        let rec = doc
            .adicionar_recurso(pacote.clone(), "axmod", "cubo.obj")
            .unwrap();
        let (id, _) = projeto
            .transacao("Importar", |tx| {
                let recurso = tx.inserir(rec.clone());
                let ambiente = tx.inserir(modelo::Ambiente {
                    codigo: 0,
                    nome: "A".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                });
                Ok(tx.inserir(modelo::ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    ambiente,
                    recurso,
                    nome: "cubo".into(),
                    posicao: modelo::Transformacao::identidade(),
                    dicas: None,
                    etiquetas: vec![],
                    partes_ocultas: vec![],
                    mm_por_unidade: None,
                    impressoes_das_partes: vec![],
                    quarentena: None,
                    partes_em_quarentena: Vec::new(),
                    impressoes_das_partes_em_quarentena: Vec::new(),
                    liberado_pela_pessoa: false,
                    recurso_original: None,
                    arquivo_original: None,
                    laudo: None,
                }))
            })
            .unwrap();
        doc.salvar_como(&a, &projeto).unwrap();
        doc.fechar().unwrap();
        let abrir = || match ProjetoAberto::abrir(&a, &cfg).unwrap() {
            Aberta::Pronta(p, textos) => {
                assert!(textos.is_empty(), "{textos:?}");
                p
            }
            _ => panic!("esperava o projeto pronto"),
        };
        let tem_o_obj = |p: &ProjetoAberto| {
            p.sessao
                .projeto()
                .recursos()
                .iter()
                .any(|(_, r)| r.hash == rec.hash)
        };

        let mut p = abrir();
        let antes = p.sessao.projeto().obter(id).unwrap().clone();
        let res = p.sessao.corrigir_bloco(id).unwrap();
        assert!(
            matches!(res, editor::ResultadoCorrecaoBloco::Corrigido { .. }),
            "{res:?}"
        );
        assert!(!tem_o_obj(&p), "a correção tira o OBJ da tabela");
        p.salvar().unwrap();
        p.sessao.desfazer().unwrap();
        p.salvar().unwrap();
        assert!(p.tomar_problemas_ao_salvar().is_empty());
        p.encerrar(false).unwrap();

        let mut r = abrir();
        assert_eq!(*r.sessao.projeto().obter(id).unwrap(), antes);
        assert!(tem_o_obj(&r));
        assert_eq!(
            r.sessao.arquivos_dos_recursos()[&rec.hash]
                .conteudo_no_arquivo()
                .into_owned(),
            pacote,
            "o OBJ e o .mtl voltam com os mesmos bytes"
        );
        assert!(!r.sessao.cena().objetos.is_empty(), "a cena abre");
        r.encerrar(false).unwrap();
    }
}
