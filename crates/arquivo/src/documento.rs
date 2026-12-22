//! O documento aberto: caminho, trava, arquivo de recuperação e identificadores. É a API que
//! a interface usa para criar, abrir, salvar, salvar como, registrar transações, recuperar e
//! soltar a trava.
//!
//! O [`Projeto`] em si fica com quem chama (é ele que faz as transações e o desfazer): o
//! documento recebe o projeto para salvar e recebe cada [`Registro`] efetivamente aplicado
//! (transação, desfazer, refazer) em [`Documento::registrar`].
//!
//! # Recuperação pendente
//!
//! Se, ao abrir para edição, há recuperação a oferecer, o resultado é
//! [`Abertura::Recuperacao`]: um [`RecuperacaoPendente`], que só vira [`Aberto`] (com o
//! [`Documento`] editável) depois de [`aplicar`](RecuperacaoPendente::aplicar) ou
//! [`descartar`](RecuperacaoPendente::descartar). Não existe `Documento` "pendente".
//!
//! # De quem é cada arquivo
//!
//! O arquivo de recuperação leva o `id_sessao` de quem o escreve. Antes de apagar, mover,
//! truncar ou substituir o arquivo ao lado do projeto, o documento confere (a) que a trava
//! ainda é desta sessão e (b) que o arquivo em disco é desta sessão; senão não toca. A
//! exceção é herdar o arquivo da sessão anterior ao assumir a trava (ver
//! [`RecuperacaoPendente`]). Acrescentar a um arquivo que o documento já tem aberto não
//! precisa da conferência: se outra sessão trocou o arquivo, as linhas vão para o arquivo
//! antigo, que já saiu do lugar.

use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use modelo::{Projeto, Recurso, Registro, Uuid};

use crate::ambiente::{Identidade, Relogio, RelogioSistema};
use crate::conteiner_zip::ConteinerZip;
use crate::data::DataHora;
use crate::disco::{self, Espera};
use crate::erro::{Erro, ErroPacote, Operacao, PassoGravacao};
use crate::pacote::{Conteiner, Limites, Manifesto, NOME_FORMATO, Pacote, montar_entradas};
use crate::recuperacao::{
    self, Ajustes, Cabecalho, Criacao, Decisao, Diario, DonoDoDiario, Leitura, Motivo,
    ProblemaRecuperacao, SituacaoRecuperacao, caminho_da_recuperacao,
    caminho_da_recuperacao_sem_arquivo, caminho_da_vida_sem_arquivo, copiar_de_lado,
    guardar_recurso, ler_recurso_guardado, mover_de_lado, pasta_dos_recursos, remover_diario,
};
use crate::recursos::{conferir_linha, hash_sha256, nome_do_recurso, recurso_de_bytes};
use crate::trava::{
    Aviso, Bloqueio, Obtencao, Trava, TravaAlheia, bloquear_viva, caminho_da_trava, com_sufixo,
    e_vida_de_trava, limpar_vidas_mortas,
};

/// Extensão do arquivo de projeto, sem ponto. **Provisória**: a escolha final está com o
/// dono do produto; trocar aqui troca em todo lugar.
pub const EXTENSAO: &str = "axarq";

/// A chave do manifesto que [`Documento::id_do_definitivo`] lê **crua**, sem passar pela cadeia
/// de conversão de versões (só o manifesto, sem ler o projeto). O teste
/// `a_chave_crua_do_id_da_gravacao_e_a_do_manifesto` quebra se o manifesto ou uma conversão
/// futura a renomear.
const CHAVE_ID_GRAVACAO: &str = "id_gravacao";

/// Configuração do pacote `arquivo`. Os testes trocam o relógio, a identidade e o
/// contêiner.
#[derive(Clone, Debug)]
pub struct Configuracao {
    /// O contêiner que junta as entradas num arquivo ([`ConteinerZip`] em [`padrao`](Self::padrao)).
    pub conteiner: Arc<dyn Conteiner>,
    /// Limites ao abrir.
    pub limites: Limites,
    pub relogio: Arc<dyn Relogio>,
    /// Quem abre (vai para a trava).
    pub identidade: Identidade,
    /// Versão do programa, gravada no manifesto.
    pub versao_programa: String,
    /// **A** pasta dos arquivos de recuperação. `None` (o padrão): projeto com arquivo ao
    /// lado dele (`<arquivo>.recuperacao`) e projeto ainda sem arquivo (que não tem "ao
    /// lado") numa pasta do usuário
    /// ([`pasta_de_recuperacao_sem_arquivo`](Self::pasta_de_recuperacao_sem_arquivo)). `Some(pasta)`: **todos** vão para essa pasta
    /// (útil para tirar a recuperação de uma pasta de rede ou do OneDrive); os de projeto com
    /// arquivo têm o caminho do projeto no nome (ver [`caminho_da_recuperacao`]).
    pub pasta_recuperacao: Option<PathBuf>,
    /// Intervalo mínimo entre sincronizações do arquivo de recuperação (padrão 2 s).
    pub intervalo_sincronizacao: Duration,
    /// Sinal de vida mais velho que isto marca a trava como provavelmente abandonada
    /// (padrão 5 min).
    pub limite_abandono: Duration,
    /// Por quanto tempo, no total, repetir `rename`, remoção e abertura de arquivo quando
    /// falham por motivo que costuma passar (antivírus, indexador ou cliente de sincronização
    /// com o arquivo aberto; falha passageira da pasta de rede). As esperas começam em 100 ms
    /// e dobram até 1 s. Padrão 3 s; zero desliga as novas tentativas.
    pub tempo_de_novas_tentativas: Duration,
}

impl Default for Configuracao {
    fn default() -> Self {
        Self::padrao()
    }
}

impl Configuracao {
    /// A configuração do produto: contêiner [`ConteinerZip`], relógio e identidade do
    /// sistema. A interface usa esta; os testes usam [`nova`](Self::nova) com outro
    /// contêiner.
    pub fn padrao() -> Self {
        Self::nova(Arc::new(ConteinerZip))
    }

    /// Configuração padrão com o contêiner dado: relógio e identidade do sistema, versão do
    /// programa deste pacote, recuperação ao lado do projeto.
    pub fn nova(conteiner: Arc<dyn Conteiner>) -> Self {
        Configuracao {
            conteiner,
            limites: Limites::default(),
            relogio: Arc::new(RelogioSistema),
            identidade: Identidade::do_sistema(),
            versao_programa: env!("CARGO_PKG_VERSION").to_owned(),
            pasta_recuperacao: None,
            intervalo_sincronizacao: Duration::from_secs(2),
            limite_abandono: Duration::from_secs(5 * 60),
            tempo_de_novas_tentativas: Duration::from_secs(3),
        }
    }

    /// A pasta das recuperações de projetos ainda sem arquivo: `pasta_recuperacao` se
    /// configurada; senão a pasta de dados do usuário
    /// (`%LOCALAPPDATA%\Axiordos Arq\recuperacao` no Windows,
    /// `$XDG_STATE_HOME/Axiordos Arq/recuperacao` ou `~/.local/state/...` nos outros) e, sem
    /// ela, a pasta temporária. É a pasta para
    /// [`listar_recuperacoes_sem_arquivo`](crate::listar_recuperacoes_sem_arquivo) ao
    /// iniciar.
    pub fn pasta_de_recuperacao_sem_arquivo(&self) -> PathBuf {
        self.pasta_recuperacao
            .clone()
            .unwrap_or_else(pasta_padrao_de_recuperacao)
    }

    fn agora(&self) -> DataHora {
        DataHora::de_system_time(self.relogio.agora())
    }

    /// O relógio e o orçamento de novas tentativas, para as operações de disco.
    pub(crate) fn espera(&self) -> Espera<'_> {
        Espera::nova(self.relogio.as_ref(), self.tempo_de_novas_tentativas)
    }
}

fn pasta_padrao_de_recuperacao() -> PathBuf {
    let ambiente = |nome: &str| std::env::var_os(nome).filter(|v| !v.is_empty());
    let base = if cfg!(windows) {
        ambiente("LOCALAPPDATA").map(PathBuf::from)
    } else {
        ambiente("XDG_STATE_HOME")
            .map(PathBuf::from)
            .or_else(|| ambiente("HOME").map(|h| PathBuf::from(h).join(".local").join("state")))
    };
    base.unwrap_or_else(std::env::temp_dir)
        .join("Axiordos Arq")
        .join("recuperacao")
}

/// Projeto aberto, pronto para editar.
#[derive(Debug)]
pub struct Aberto {
    pub documento: Documento,
    /// O projeto como está gravado, mais a recuperação aplicada se houve.
    pub projeto: Projeto,
    /// O que se fez com um arquivo de recuperação que **não** foi oferecido (de outra
    /// gravação, de outra versão do formato...). Nunca é
    /// [`SituacaoRecuperacao::Disponivel`]: recuperação a oferecer vem como
    /// [`Abertura::Recuperacao`].
    pub recuperacao: SituacaoRecuperacao,
    pub avisos: Vec<Aviso>,
}

/// Resultado de abrir para edição.
#[derive(Debug)]
pub enum Abertura {
    Aberto(Box<Aberto>),
    /// O arquivo foi aberto e há trabalho não gravado para recuperar: aplique ou descarte para
    /// obter o [`Aberto`].
    Recuperacao(Box<RecuperacaoPendente>),
    /// Outra sessão está com o projeto. A interface oferece
    /// [`Documento::abrir_somente_leitura`] ou [`Documento::assumir_trava`].
    Travado(TravaAlheia),
}

/// Função que um teste do pacote roda no meio de uma gravação.
#[cfg(test)]
pub(crate) struct Gancho(pub(crate) std::cell::RefCell<Option<Box<dyn FnOnce()>>>);

#[cfg(test)]
impl fmt::Debug for Gancho {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Gancho")
    }
}

/// Se o salvamento automático está protegendo o trabalho agora.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Protecao {
    /// Cada registro vai para o arquivo de recuperação.
    Ativa,
    /// Uma escrita falhou (ou o arquivo de recuperação ao lado é de outro dono): os registros
    /// ficam na memória e o próximo [`Documento::registrar`] tenta recriar o arquivo inteiro.
    Falhou { motivo: String },
    /// A trava passou para outra sessão: o arquivo de recuperação ao lado do projeto não é
    /// mais nosso e não é tocado. Só "salvar como" em outro caminho volta a proteger.
    TravaPerdida,
}

/// O que se confere no definitivo que já está no lugar antes de trocá-lo.
#[derive(Clone, Copy, Debug)]
enum Conferencia {
    /// "Salvar": o que está lá tem de ser a gravação que o documento abriu ou gravou por
    /// último (`None`: o documento não conhece nenhuma, e nenhum arquivo é aceito).
    Esperada(Option<Uuid>),
    /// "Salvar como": o destino é escolha do usuário; o que existir é substituído.
    Nenhuma,
}

/// Se havia um definitivo no lugar na hora da troca.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Presenca {
    Presente,
    Ausente,
}

/// O que `gravar_definitivo` gravou.
struct Gravada {
    id_gravacao: Uuid,
    /// O definitivo tinha sido apagado por fora e a gravação o recriou.
    aviso: Option<Aviso>,
}

/// Como tratar o arquivo de recuperação que já existe ao substituí-lo.
#[derive(Clone, Copy, Debug)]
enum Guardar {
    /// Substitui (só é permitido sobre arquivo nosso ou herdado).
    Nao,
    /// Guarda o nosso (ou herdado) de lado com este rótulo antes de substituir.
    Original(&'static str),
    /// Se for de outro dono, guarda de lado com este rótulo e segue; nosso é substituído.
    SeAlheio(&'static str),
}

/// De quem é o arquivo de recuperação que está em disco, para este documento.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Posse {
    /// Não existe.
    Livre,
    /// É desta sessão (ou da sessão cujo arquivo herdamos).
    Nossa,
    /// É de outra sessão ou está ilegível.
    Alheia,
    /// Esta sessão não tem mais direito de mexer nos arquivos (trava perdida).
    SemDireito,
}

#[derive(Debug)]
enum Substituicao {
    Feita,
    NaoMexeu(Motivo),
}

/// Recuperação encontrada ao abrir, à espera de aplicar ou descartar.
#[derive(Debug)]
struct Pendente {
    registros: Vec<Registro>,
    problema: Option<ProblemaRecuperacao>,
    /// A sessão que escreveu o arquivo (a que caiu): o dono que herdamos.
    sessao_origem: Uuid,
}

/// O que `examinar_recuperacao` encontrou.
#[derive(Debug)]
enum Achado {
    Nenhuma,
    /// Havia arquivo que não se oferece; foi guardado de lado.
    Guardada(SituacaoRecuperacao),
    Pendente(Pendente),
}

/// Projeto sem arquivo: pasta da recuperação, projeto de partida e bloqueio de vida.
#[derive(Debug)]
struct SemArquivo {
    pasta: PathBuf,
    base: Projeto,
    /// Bloqueio exclusivo do sistema, seguro enquanto a sessão vive (`None` se o sistema de
    /// arquivos não suporta bloqueio). Fica num arquivo de vida ao lado (`.viva`), e não no
    /// arquivo de recuperação, porque este é substituído por `rename` a cada recriação.
    bloqueio: Option<File>,
}

/// Recuperação à espera de aplicar ou descartar. Carrega o [`Documento`] (ainda não
/// editável), o projeto como está gravado e os passos lidos do arquivo de recuperação.
///
/// Quem **assume** a trava herda o arquivo de recuperação da sessão anterior: é este tipo que
/// o oferece. Só depois de [`aplicar`](Self::aplicar) ou [`descartar`](Self::descartar) há um
/// [`Aberto`].
#[derive(Debug)]
pub struct RecuperacaoPendente {
    documento: Documento,
    projeto: Projeto,
    pendente: Pendente,
    avisos: Vec<Aviso>,
}

/// Por que não se obteve o [`Aberto`] de uma [`RecuperacaoPendente`].
#[derive(Debug)]
pub enum FalhaAoRecuperar {
    /// Erro de disco: nada mudou e a recuperação continua pendente (tente de novo, ou
    /// descarte).
    Disco {
        pendente: Box<RecuperacaoPendente>,
        erro: Erro,
    },
    /// O passo `passo` (contado de 1) da recuperação não aplicou; os `aplicados` anteriores
    /// ficaram aplicados e o documento está pronto para editar. O arquivo original ficou
    /// guardado de lado (`.nao-aplicada-<data>`).
    PassoNaoAplicou {
        aberto: Box<Aberto>,
        passo: usize,
        aplicados: usize,
        erro: Box<modelo::Erro>,
    },
}

impl fmt::Display for FalhaAoRecuperar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FalhaAoRecuperar::Disco { erro, .. } => {
                write!(f, "a recuperação não pôde ser feita: {erro}")
            }
            FalhaAoRecuperar::PassoNaoAplicou {
                passo,
                aplicados,
                erro,
                ..
            } => write!(
                f,
                "o passo {passo} da recuperação não aplicou ({erro}); {aplicados} aplicados"
            ),
        }
    }
}

impl std::error::Error for FalhaAoRecuperar {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            FalhaAoRecuperar::Disco { erro, .. } => Some(erro),
            FalhaAoRecuperar::PassoNaoAplicou { erro, .. } => Some(&**erro),
        }
    }
}

impl RecuperacaoPendente {
    /// Quantos passos a recuperação tem para aplicar.
    pub fn passos(&self) -> usize {
        self.pendente.registros.len()
    }

    /// Defeito encontrado ao ler os passos (a última linha cortada, ou uma linha estragada
    /// no meio: a leitura parou ali).
    pub fn problema(&self) -> Option<ProblemaRecuperacao> {
        self.pendente.problema
    }

    /// Como [`SituacaoRecuperacao::Disponivel`].
    pub fn situacao(&self) -> SituacaoRecuperacao {
        SituacaoRecuperacao::Disponivel {
            passos: self.passos(),
            problema: self.problema(),
        }
    }

    /// O projeto como está gravado (a recuperação ainda não foi aplicada).
    pub fn projeto(&self) -> &Projeto {
        &self.projeto
    }

    /// O documento, só para consulta (caminho, identificadores, trava).
    pub fn documento(&self) -> &Documento {
        &self.documento
    }

    /// Avisos da abertura.
    pub fn avisos(&self) -> &[Aviso] {
        &self.avisos
    }

    /// Atualiza o sinal de vida da trava enquanto o usuário decide entre
    /// [`aplicar`](Self::aplicar) e [`descartar`](Self::descartar): a janela de decisão pode
    /// durar mais que o limite de abandono, e sem renovar a trava pareceria abandonada. Como
    /// [`Documento::renovar_trava`]; o programa chama a cada minuto, também aqui.
    pub fn renovar_trava(&mut self) -> Result<(), Erro> {
        self.documento.renovar_trava()
    }

    /// Aplica a recuperação ao projeto, passo a passo, por [`Projeto::aplicar`] (com a
    /// validação normal). Se um passo não aplica, para ali:
    /// [`FalhaAoRecuperar::PassoNaoAplicou`] traz o documento com os passos anteriores
    /// aplicados.
    ///
    /// O arquivo de recuperação é regravado com os passos aplicados, para continuar
    /// protegendo o que ainda não foi salvo. **Antes** de ser regravado, o original é guardado
    /// de lado (`.nao-aplicada-<data>` se um passo não aplicou, `.com-defeito-<data>` se havia
    /// linha estragada): nenhuma linha se perde. Em erro de disco, nada muda
    /// ([`FalhaAoRecuperar::Disco`]). Se a trava passou para outra sessão nesse meio-tempo, o
    /// arquivo de recuperação não é tocado, a recuperação é aplicada na memória e o
    /// documento volta com [`Protecao::TravaPerdida`] e o aviso correspondente.
    pub fn aplicar(self) -> Result<Aberto, FalhaAoRecuperar> {
        let RecuperacaoPendente {
            mut documento,
            projeto,
            pendente,
            mut avisos,
        } = self;
        let mut copia = projeto.clone();
        let mut aplicados = Vec::new();
        let mut falha = None;
        for (i, r) in pendente.registros.iter().enumerate() {
            match copia.aplicar(r) {
                Ok(feito) => aplicados.push(feito),
                Err(e) => {
                    falha = Some((i + 1, e));
                    break;
                }
            }
        }
        let guardar = if falha.is_some() {
            Guardar::Original("nao-aplicada")
        } else if matches!(
            pendente.problema,
            Some(ProblemaRecuperacao::LinhaEstragada { .. })
        ) {
            Guardar::Original("com-defeito")
        } else {
            Guardar::Nao
        };
        let n_aplicados = aplicados.len();
        documento.registros = aplicados;
        // Antes de o arquivo original ir para o lado: o conteúdo dos recursos novos.
        let carregados = documento.carregar_recursos_da_recuperacao(&copia);
        match documento.recriar_diario(guardar) {
            // Sem direito sobre o arquivo (trava perdida): segue só na memória.
            Ok(()) | Err(Erro::RecuperacaoInterrompida) => {}
            Err(erro) => {
                documento.registros.clear();
                documento.protecao = Protecao::Ativa;
                return Err(FalhaAoRecuperar::Disco {
                    pendente: Box::new(RecuperacaoPendente {
                        documento,
                        projeto,
                        pendente,
                        avisos,
                    }),
                    erro,
                });
            }
        }
        for nome in &carregados {
            documento.proteger_recurso(nome);
        }
        if let Some(a) = documento.aviso_de_protecao() {
            avisos.push(a);
        }
        documento.alterado = n_aplicados > 0;
        avisos.extend(documento.tomar_avisos());
        avisos.retain(|a| !matches!(a, Aviso::RecursosAusentes { .. }));
        let ausentes: Vec<String> = copia
            .recursos()
            .iter()
            .map(|(_, r)| nome_do_recurso(r))
            .filter(|n| {
                !documento.recursos.contains_key(n) && !documento.recursos_corrompidos.contains(n)
            })
            .collect();
        if !ausentes.is_empty() {
            avisos.push(Aviso::RecursosAusentes { nomes: ausentes });
        }
        let aberto = Aberto {
            documento,
            projeto: copia,
            recuperacao: SituacaoRecuperacao::Nenhuma,
            avisos,
        };
        match falha {
            Some((passo, erro)) => Err(FalhaAoRecuperar::PassoNaoAplicou {
                aberto: Box::new(aberto),
                passo,
                aplicados: n_aplicados,
                erro: Box::new(erro),
            }),
            None => Ok(aberto),
        }
    }

    /// Descarta a recuperação: o arquivo é renomeado de lado (`.descartada-<data>`), nunca
    /// apagado. Se a trava passou para outra sessão, o arquivo não é tocado (e o documento
    /// volta com [`Protecao::TravaPerdida`]).
    pub fn descartar(self) -> Result<Aberto, FalhaAoRecuperar> {
        let RecuperacaoPendente {
            mut documento,
            projeto,
            pendente,
            mut avisos,
        } = self;
        if let Err(erro) = documento.guardar_diario_de_lado("descartada") {
            return Err(FalhaAoRecuperar::Disco {
                pendente: Box::new(RecuperacaoPendente {
                    documento,
                    projeto,
                    pendente,
                    avisos,
                }),
                erro,
            });
        }
        if let Some(a) = documento.aviso_de_protecao() {
            avisos.push(a);
        }
        avisos.extend(documento.tomar_avisos());
        Ok(Aberto {
            documento,
            projeto,
            recuperacao: SituacaoRecuperacao::Nenhuma,
            avisos,
        })
    }
}

/// O documento aberto. Ver o módulo.
#[derive(Debug)]
pub struct Documento {
    cfg: Configuracao,
    /// Identificador desta sessão: o `id_sessao` da trava (novo a cada abertura).
    id_sessao: Uuid,
    caminho: Option<PathBuf>,
    /// O arquivo de recuperação do projeto com arquivo (`None` sem arquivo ou só leitura),
    /// calculado **uma vez**, quando o caminho é definido: a pasta canônica pode mudar de
    /// resultado de uma chamada para outra (link, unidade que some), e o nome do arquivo de
    /// recuperação não pode mudar no meio da sessão.
    caminho_do_diario: Option<PathBuf>,
    somente_leitura: bool,
    trava: Option<Trava>,
    id_projeto: Uuid,
    criado_em: DataHora,
    /// A gravação de onde o projeto em memória partiu (`None` sem arquivo).
    id_gravacao: Option<Uuid>,
    miniatura: Option<Vec<u8>>,
    recursos: BTreeMap<String, Vec<u8>>,
    /// Recursos que a tabela cita e que estavam corrompidos no arquivo aberto (não carregados,
    /// não regravados; ver [`Aviso::RecursosCorrompidos`]).
    recursos_corrompidos: Vec<String>,
    laudos: BTreeMap<String, Vec<u8>>,
    sem_arquivo: Option<SemArquivo>,
    /// Os registros aplicados desde a base (a gravação, ou o projeto de partida): se o
    /// arquivo de recuperação falhar, o próximo `registrar` o recria inteiro a partir deles.
    registros: Vec<Registro>,
    diario: Option<Diario>,
    /// A sessão cujo arquivo de recuperação herdamos e ainda está em disco (aceita como
    /// "nosso" até a primeira substituição).
    herdado_de: Option<Uuid>,
    protecao: Protecao,
    avisos: Vec<Aviso>,
    alterado: bool,
    #[cfg(test)]
    pub(crate) falhar_em: Option<PassoGravacao>,
    /// Roda uma vez, no ponto de injeção do passo dado (só nos testes do pacote).
    #[cfg(test)]
    pub(crate) gancho: Option<(PassoGravacao, Gancho)>,
    /// Faz toda criação do arquivo de recuperação falhar (só nos testes do pacote).
    #[cfg(test)]
    pub(crate) falhar_diario: bool,
    /// O `rename` da troca dá certo, mas devolve erro (só nos testes do pacote).
    #[cfg(test)]
    pub(crate) erro_apos_trocar: bool,
}

#[cfg(test)]
thread_local! {
    /// Só nos testes: todo documento criado nesta thread já nasce com `falhar_diario`, para
    /// exercitar a falha na criação do arquivo de recuperação dentro de [`Documento::novo`].
    pub(crate) static FALHAR_DIARIO_AO_CRIAR: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
}

impl Documento {
    fn vazio(cfg: Configuracao, id_projeto: Uuid, criado_em: DataHora) -> Self {
        Documento {
            cfg,
            id_sessao: Uuid::new_v4(),
            caminho: None,
            caminho_do_diario: None,
            somente_leitura: false,
            trava: None,
            id_projeto,
            criado_em,
            id_gravacao: None,
            miniatura: None,
            recursos: BTreeMap::new(),
            recursos_corrompidos: Vec::new(),
            laudos: BTreeMap::new(),
            sem_arquivo: None,
            registros: Vec::new(),
            diario: None,
            herdado_de: None,
            protecao: Protecao::Ativa,
            avisos: Vec::new(),
            alterado: false,
            #[cfg(test)]
            falhar_em: None,
            #[cfg(test)]
            gancho: None,
            #[cfg(test)]
            falhar_diario: FALHAR_DIARIO_AO_CRIAR.with(std::cell::Cell::get),
            #[cfg(test)]
            erro_apos_trocar: false,
        }
    }

    /// Documento de um projeto novo, ainda sem arquivo. A recuperação vai para
    /// `<pasta>/<id do projeto>.recuperacao`, em que `pasta` é
    /// [`Configuracao::pasta_de_recuperacao_sem_arquivo`], e já guarda `projeto` como ponto
    /// de partida (por isso é criada aqui). Enquanto a sessão vive, o arquivo fica com
    /// bloqueio exclusivo do sistema: outra instância não o lista como disponível, não o abre
    /// nem o descarta ([`listar_recuperacoes_sem_arquivo`](crate::listar_recuperacoes_sem_arquivo)).
    /// Sistema de arquivos sem bloqueio: segue sem ele, com [`Aviso::BloqueioNaoSuportado`]
    /// em [`tomar_avisos`](Self::tomar_avisos).
    pub fn novo(projeto: &Projeto, cfg: Configuracao) -> Result<Documento, Erro> {
        let agora = cfg.agora();
        let pasta = cfg.pasta_de_recuperacao_sem_arquivo();
        fs::create_dir_all(&pasta).map_err(|e| Erro::io(Operacao::Criar, &pasta, e))?;
        recuperacao::limpar_pasta_sem_arquivo(cfg.espera(), &pasta, cfg.relogio.agora());
        let mut doc = Documento::vazio(cfg, Uuid::new_v4(), agora);
        let diario = caminho_da_recuperacao_sem_arquivo(&pasta, doc.id_projeto);
        let vida = caminho_da_vida_sem_arquivo(&diario);
        let bloqueio = match bloquear_viva(doc.cfg.espera(), &vida)? {
            Bloqueio::Obtido { arquivo, .. } => Some(arquivo),
            Bloqueio::Ocupado => return Err(Erro::RecuperacaoEmUso { caminho: diario }),
            Bloqueio::Indisponivel => {
                doc.avisos
                    .push(Aviso::BloqueioNaoSuportado { caminho: vida });
                None
            }
        };
        doc.sem_arquivo = Some(SemArquivo {
            pasta,
            base: projeto.clone(),
            bloqueio,
        });
        // Se o arquivo de recuperação não pôde ser criado, não fica nada para trás: o arquivo
        // de vida (já bloqueado) é apagado junto.
        if let Err(e) = doc.recriar_diario(Guardar::Nao) {
            doc.largar();
            return Err(e);
        }
        Ok(doc)
    }

    /// Abre para edição: obtém a trava, lê o arquivo e procura recuperação.
    pub fn abrir(caminho: &Path, cfg: Configuracao) -> Result<Abertura, Erro> {
        let obtencao = Trava::obter(&caminho_da_trava(caminho), Uuid::new_v4(), &cfg)?;
        Self::depois_da_trava(caminho, cfg, obtencao)
    }

    fn depois_da_trava(
        caminho: &Path,
        cfg: Configuracao,
        obtencao: Obtencao,
    ) -> Result<Abertura, Erro> {
        match obtencao {
            Obtencao::Alheia(a) => Ok(Abertura::Travado(a)),
            Obtencao::Obtida(trava, avisos) => Self::abrir_com_trava(caminho, cfg, trava, avisos),
        }
    }

    /// Assume a trava de outra sessão (pedido explícito do usuário) e abre para edição.
    /// Recusa com [`Erro::TravaMudou`] se a trava não for mais a que foi mostrada. Se outra
    /// sessão assumiu antes, devolve [`Abertura::Travado`] com os dados do vencedor. A sessão
    /// que perdeu a trava descobre ao renovar a trava ou ao tentar salvar.
    ///
    /// Quem assume herda o arquivo de recuperação da sessão anterior: vem como
    /// [`Abertura::Recuperacao`] se houver trabalho a recuperar.
    pub fn assumir_trava(
        caminho: &Path,
        mostrada: &TravaAlheia,
        cfg: Configuracao,
    ) -> Result<Abertura, Erro> {
        let obtencao = Trava::assumir(&caminho_da_trava(caminho), mostrada, Uuid::new_v4(), &cfg)?;
        Self::depois_da_trava(caminho, cfg, obtencao)
    }

    /// Abre só para leitura: não cria trava, não lê nem grava recuperação, e recusa salvar
    /// no mesmo caminho ("salvar como" em outro caminho funciona e passa a editar lá).
    pub fn abrir_somente_leitura(caminho: &Path, cfg: Configuracao) -> Result<Aberto, Erro> {
        let (pacote, versao_lida) = ler_pacote(caminho, &cfg)?;
        let avisos = avisos_do_pacote(&pacote, versao_lida);
        let mut doc =
            Documento::vazio(cfg, pacote.manifesto.id_projeto, pacote.manifesto.criado_em);
        doc.definir_caminho(caminho);
        doc.somente_leitura = true;
        doc.id_gravacao = Some(pacote.manifesto.id_gravacao);
        doc.miniatura = pacote.miniatura;
        doc.recursos = pacote.recursos;
        doc.recursos_corrompidos = pacote.recursos_corrompidos;
        doc.laudos = pacote.laudos;
        Ok(Aberto {
            documento: doc,
            projeto: pacote.projeto,
            recuperacao: SituacaoRecuperacao::Nenhuma,
            avisos,
        })
    }

    /// Abre a recuperação de um projeto que nunca foi gravado (achada com
    /// [`listar_recuperacoes_sem_arquivo`](crate::listar_recuperacoes_sem_arquivo)). O
    /// projeto é o de partida; a recuperação fica pendente. Recusa com
    /// [`Erro::RecuperacaoEmUso`] se outra janela está com ela.
    pub fn abrir_recuperacao_sem_arquivo(
        arquivo_recuperacao: &Path,
        cfg: Configuracao,
    ) -> Result<RecuperacaoPendente, Erro> {
        let invalida = |motivo: &str| Erro::RecuperacaoInvalida {
            caminho: arquivo_recuperacao.to_owned(),
            motivo: motivo.to_owned(),
        };
        let vida = caminho_da_vida_sem_arquivo(arquivo_recuperacao);
        let (bloqueio, nova, aviso) = match bloquear_viva(cfg.espera(), &vida)? {
            Bloqueio::Obtido { arquivo, nova } => (Some(arquivo), nova, None),
            Bloqueio::Ocupado => {
                return Err(Erro::RecuperacaoEmUso {
                    caminho: arquivo_recuperacao.to_owned(),
                });
            }
            Bloqueio::Indisponivel => (
                None,
                false,
                Some(Aviso::BloqueioNaoSuportado {
                    caminho: vida.clone(),
                }),
            ),
        };
        let (relogio, orcamento) = (Arc::clone(&cfg.relogio), cfg.tempo_de_novas_tentativas);
        let abrir = || -> Result<RecuperacaoPendente, Erro> {
            let bytes = fs::read(arquivo_recuperacao)
                .map_err(|e| Erro::io(Operacao::Ler, arquivo_recuperacao, e))?;
            let (lida, convertido) = match recuperacao::ler_com_conversao(&bytes) {
                Leitura::Atual(lida) => (lida, false),
                Leitura::Convertida { lida, .. } => (lida, true),
                Leitura::ConversaoFalhou { de, motivo } => {
                    return Err(invalida(&format!(
                        "escrita na versão {de} do formato do projeto, e a conversão para a {} \
                         falhou ({motivo}); o arquivo não foi alterado",
                        modelo::VERSAO_FORMATO
                    )));
                }
                Leitura::SemConversao { versao_formato } => {
                    return Err(invalida(&format!(
                        "escrita na versão {versao_formato} do formato do projeto, e este \
                         programa lê a {} (sem conversão do diário dessa versão)",
                        modelo::VERSAO_FORMATO
                    )));
                }
            };
            let cabecalho = lida
                .cabecalho
                .ok_or_else(|| invalida("cabeçalho ilegível"))?;
            let (None, Some(base)) = (cabecalho.id_gravacao, cabecalho.projeto_base) else {
                return Err(invalida("não é de projeto sem arquivo"));
            };
            let pasta = arquivo_recuperacao
                .parent()
                .ok_or_else(|| invalida("sem pasta"))?;
            if caminho_da_recuperacao_sem_arquivo(pasta, cabecalho.id_projeto)
                != arquivo_recuperacao
            {
                return Err(invalida("o nome não confere com o projeto"));
            }
            if convertido {
                // O original, de versão anterior, fica intacto ao lado antes de a recuperação
                // ser aplicada (ela regrava o diário na versão atual). Sem a cópia, não se
                // oferece nada: o arquivo continua como está.
                copiar_de_lado(arquivo_recuperacao, "outra-versao", cfg.agora())
                    .map_err(|e| invalida(&format!("a cópia do original não saiu: {e}")))?;
            }
            let mut doc = Documento::vazio(cfg, cabecalho.id_projeto, cabecalho.criado_em);
            doc.sem_arquivo = Some(SemArquivo {
                pasta: pasta.to_owned(),
                base: base.clone(),
                bloqueio,
            });
            doc.herdado_de = Some(cabecalho.id_sessao);
            Ok(RecuperacaoPendente {
                documento: doc,
                projeto: base,
                pendente: Pendente {
                    registros: lida.registros,
                    problema: lida.problema,
                    sessao_origem: cabecalho.id_sessao,
                },
                avisos: aviso.into_iter().collect(),
            })
        };
        // Se não deu para abrir, o arquivo de vida criado por esta tentativa não fica.
        abrir().inspect_err(|_| {
            if nova {
                disco::remover_sem_erro(Espera::nova(relogio.as_ref(), orcamento), &vida);
            }
        })
    }

    fn abrir_com_trava(
        caminho: &Path,
        cfg: Configuracao,
        trava: Trava,
        avisos: Vec<Aviso>,
    ) -> Result<Abertura, Erro> {
        // Lido depois de travar: ninguém grava no meio. Se falhar, a trava é solta no `Drop`.
        let (pacote, versao_lida) = ler_pacote(caminho, &cfg)?;
        let mut doc =
            Documento::vazio(cfg, pacote.manifesto.id_projeto, pacote.manifesto.criado_em);
        doc.avisos = avisos;
        doc.avisos.extend(avisos_do_pacote(&pacote, versao_lida));
        doc.definir_caminho(caminho);
        doc.id_sessao = trava.dados().id_sessao;
        doc.trava = Some(trava);
        doc.id_gravacao = Some(pacote.manifesto.id_gravacao);
        doc.miniatura = pacote.miniatura;
        doc.recursos = pacote.recursos;
        doc.recursos_corrompidos = pacote.recursos_corrompidos;
        doc.laudos = pacote.laudos;
        let projeto = pacote.projeto;
        doc.limpar_temporarios_orfaos();
        let achado = doc.examinar_recuperacao()?;
        // Só `Ok(false)` é trava perdida. Um erro de leitura não diz de quem é o `.trava`:
        // sobe, sem desligar a recuperação nem apagar arquivo de vida (o `Drop` da trava, sem
        // saber de quem é o `.trava`, também não apaga nada).
        if !doc.tem_direito()? {
            doc.perdeu_a_trava();
        }
        let avisos = doc.tomar_avisos();
        Ok(match achado {
            Achado::Pendente(pendente) => {
                doc.herdado_de = Some(pendente.sessao_origem);
                Abertura::Recuperacao(Box::new(RecuperacaoPendente {
                    documento: doc,
                    projeto,
                    pendente,
                    avisos,
                }))
            }
            Achado::Nenhuma => Abertura::Aberto(Box::new(Aberto {
                documento: doc,
                projeto,
                recuperacao: SituacaoRecuperacao::Nenhuma,
                avisos,
            })),
            Achado::Guardada(recuperacao) => Abertura::Aberto(Box::new(Aberto {
                documento: doc,
                projeto,
                recuperacao,
                avisos,
            })),
        })
    }

    /// Procura o arquivo de recuperação do arquivo recém-aberto. A trava acabou de ser obtida:
    /// o que está ali é da sessão anterior (herdado), nunca de uma sessão viva. Arquivo que
    /// não pôde ser guardado de lado ou apagado não impede abrir: vira aviso.
    fn examinar_recuperacao(&mut self) -> Result<Achado, Erro> {
        let Some(caminho) = self.caminho_recuperacao() else {
            return Ok(Achado::Nenhuma);
        };
        let bytes = match fs::read(&caminho) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Achado::Nenhuma),
            Err(e) => return Err(Erro::io(Operacao::Ler, &caminho, e)),
        };
        if bytes.is_empty() {
            self.apagar_ou_avisar(&caminho);
            return Ok(Achado::Nenhuma);
        }
        // O diário de uma versão anterior do formato (a queda costuma ser o motivo da
        // atualização do programa) é convertido na memória e oferecido como qualquer outro.
        let (lida, convertido_de) = match recuperacao::ler_com_conversao(&bytes) {
            Leitura::Atual(lida) => (lida, None),
            Leitura::Convertida { lida, de } => (lida, Some(de)),
            Leitura::ConversaoFalhou { de, .. } | Leitura::SemConversao { versao_formato: de } => {
                // Guardado de lado, intacto, sem aplicar: o aviso da abertura diz a versão.
                let movido = self.guardar_ou_avisar(&caminho, "outra-versao");
                return Ok(guardada(movido.map(|movido_para| {
                    SituacaoRecuperacao::DeOutraVersaoDoFormato {
                        versao_formato: de,
                        movido_para,
                    }
                })));
            }
        };
        let Some(cabecalho) = lida.cabecalho else {
            let movido = self.guardar_ou_avisar(&caminho, "antiga");
            return Ok(guardada(movido.map(|movido_para| {
                SituacaoRecuperacao::DeOutraGravacao {
                    id_projeto: None,
                    id_gravacao: None,
                    movido_para,
                }
            })));
        };
        if cabecalho.id_projeto != self.id_projeto || cabecalho.id_gravacao != self.id_gravacao {
            let movido = self.guardar_ou_avisar(&caminho, "antiga");
            return Ok(guardada(movido.map(|movido_para| {
                SituacaoRecuperacao::DeOutraGravacao {
                    id_projeto: Some(cabecalho.id_projeto),
                    id_gravacao: cabecalho.id_gravacao,
                    movido_para,
                }
            })));
        }
        let nada = lida.registros.is_empty()
            && matches!(
                lida.problema,
                None | Some(ProblemaRecuperacao::UltimaLinhaCortada)
            );
        if nada {
            self.apagar_ou_avisar(&caminho);
            return Ok(Achado::Nenhuma);
        }
        if let Some(de) = convertido_de {
            // O original, da versão `de`, fica intacto ao lado antes de a recuperação ser
            // aplicada (ela regrava o diário na versão atual). Se a cópia não sai, nada é
            // oferecido: o original vai de lado, como num diário sem conversão.
            if let Err(motivo) = self.copiar_de_lado(&caminho, "outra-versao") {
                self.avisos.push(Aviso::RecuperacaoAntigaNaoGuardada {
                    caminho: caminho.clone(),
                    motivo,
                });
                let movido = self.guardar_ou_avisar(&caminho, "outra-versao");
                return Ok(guardada(movido.map(|movido_para| {
                    SituacaoRecuperacao::DeOutraVersaoDoFormato {
                        versao_formato: de,
                        movido_para,
                    }
                })));
            }
        }
        Ok(Achado::Pendente(Pendente {
            registros: lida.registros,
            problema: lida.problema,
            sessao_origem: cabecalho.id_sessao,
        }))
    }

    /// Copia o arquivo de recuperação para um nome livre ao lado (`<arquivo>.<rotulo>-<data>`),
    /// sem mexer no original. Só com direito sobre ele (trava ainda desta sessão).
    fn copiar_de_lado(&mut self, caminho: &Path, rotulo: &str) -> Result<PathBuf, String> {
        match self.tem_direito() {
            Ok(true) => {}
            Ok(false) => return Err("a trava do projeto passou para outra sessão".to_owned()),
            Err(e) => return Err(format!("não foi possível conferir a trava do projeto: {e}")),
        }
        copiar_de_lado(caminho, rotulo, self.cfg.agora()).map_err(|e| e.to_string())
    }

    /// Apaga o que uma queda largou (mais de um dia de idade): temporários de gravação, de
    /// cópia de segurança, de recuperação e da trava (`.tmp`, `.antiga`, `.sonda`) ao lado do
    /// projeto e na pasta de recuperação configurada, temporários dentro de `.recursos/` e
    /// arquivos de vida de sessões mortas (mais de um dia **e** bloqueio obtido; ver
    /// [`trava`](crate::trava)). A trava já é nossa; o que é de uma gravação em curso em outra
    /// sessão (de "salvar como" para este caminho) é recente e fica, e a vida de uma sessão
    /// viva tem o bloqueio ocupado e fica.
    fn limpar_temporarios_orfaos(&self) {
        let (Some(caminho), Some(recuperacao)) = (&self.caminho, self.caminho_recuperacao()) else {
            return;
        };
        let espera = self.cfg.espera();
        let agora = self.cfg.relogio.agora();
        let pasta_de = |c: &Path| c.parent().map(Path::to_owned).unwrap_or_else(|| ".".into());
        let nome_de = |c: &Path| c.file_name().map(|n| n.to_string_lossy().into_owned());
        if let Some(nome) = nome_de(caminho) {
            let pasta = pasta_de(caminho);
            disco::limpar_temporarios_orfaos(espera, &pasta, &nome, agora);
            limpar_vidas_mortas(espera, &pasta, |n| e_vida_de_trava(&nome, n), agora);
        }
        if let Some(nome) = nome_de(&recuperacao)
            && let Some(base) = nome.strip_suffix(recuperacao::SUFIXO_RECUPERACAO)
            && pasta_de(&recuperacao) != pasta_de(caminho)
        {
            disco::limpar_temporarios_orfaos(espera, &pasta_de(&recuperacao), base, agora);
        }
        disco::limpar_velhos(
            espera,
            &pasta_dos_recursos(&recuperacao),
            disco::e_temporario_de_recurso,
            agora,
        );
    }

    /// Confere a trava imediatamente antes de mexer no arquivo de recuperação encontrado ao
    /// abrir: ler o projeto e o arquivo leva tempo, e a trava pode ter passado para outra
    /// sessão nesse intervalo (o que está lá é dela, e não se toca). Sem direito: um aviso,
    /// e [`abrir_com_trava`](Self::abrir_com_trava) marca a proteção como perdida.
    fn ainda_tem_direito(&mut self, caminho: &Path) -> bool {
        let motivo = match self.tem_direito() {
            Ok(true) => return true,
            Ok(false) => "a trava do projeto passou para outra sessão".to_owned(),
            Err(e) => format!("não foi possível conferir a trava do projeto: {e}"),
        };
        self.avisos.push(Aviso::RecuperacaoAntigaNaoGuardada {
            caminho: caminho.to_owned(),
            motivo,
        });
        false
    }

    /// Guarda o arquivo de lado; falhando, o aviso diz e a abertura segue.
    fn guardar_ou_avisar(&mut self, caminho: &Path, rotulo: &str) -> Option<PathBuf> {
        if !self.ainda_tem_direito(caminho) {
            return None;
        }
        match mover_de_lado(self.cfg.espera(), caminho, rotulo, self.cfg.agora()) {
            Ok(destino) => Some(destino),
            Err(e) => {
                self.avisos.push(Aviso::RecuperacaoAntigaNaoGuardada {
                    caminho: caminho.to_owned(),
                    motivo: e.to_string(),
                });
                None
            }
        }
    }

    fn apagar_ou_avisar(&mut self, caminho: &Path) {
        if !self.ainda_tem_direito(caminho) {
            return;
        }
        if let Err(e) = remover_diario(self.cfg.espera(), caminho) {
            self.avisos.push(Aviso::RecuperacaoAntigaNaoGuardada {
                caminho: caminho.to_owned(),
                motivo: e.to_string(),
            });
        }
    }

    /// Caminho do arquivo de recuperação deste documento (`None` só para leitura).
    pub fn caminho_recuperacao(&self) -> Option<PathBuf> {
        if self.somente_leitura {
            return None;
        }
        match (&self.caminho_do_diario, &self.sem_arquivo) {
            (Some(d), _) => Some(d.clone()),
            (None, Some(s)) => Some(caminho_da_recuperacao_sem_arquivo(
                &s.pasta,
                self.id_projeto,
            )),
            (None, None) => None,
        }
    }

    /// Define o caminho do projeto e, junto, o do arquivo de recuperação (calculado agora, uma
    /// única vez).
    fn definir_caminho(&mut self, caminho: &Path) {
        let diario = caminho_da_recuperacao(caminho, self.cfg.pasta_recuperacao.as_deref());
        self.definir_caminho_com(caminho, diario);
    }

    fn definir_caminho_com(&mut self, caminho: &Path, diario: PathBuf) {
        self.caminho = Some(caminho.to_owned());
        self.caminho_do_diario = Some(diario);
    }

    pub fn caminho(&self) -> Option<&Path> {
        self.caminho.as_deref()
    }
    pub fn somente_leitura(&self) -> bool {
        self.somente_leitura
    }
    pub fn id_projeto(&self) -> Uuid {
        self.id_projeto
    }
    /// A gravação de onde o projeto em memória partiu (`None` se nunca foi gravado).
    pub fn id_gravacao(&self) -> Option<Uuid> {
        self.id_gravacao
    }
    pub fn criado_em(&self) -> DataHora {
        self.criado_em
    }
    /// Se houve alteração desde a última gravação (ou abertura).
    pub fn alterado(&self) -> bool {
        self.alterado
    }
    /// Se o salvamento automático está protegendo o trabalho agora. Uma falha de escrita não é
    /// permanente: o próximo [`registrar`](Self::registrar) tenta recriar o arquivo inteiro.
    pub fn protecao(&self) -> &Protecao {
        &self.protecao
    }
    /// `true` se o salvamento automático **não** está protegendo o trabalho agora (ver
    /// [`protecao`](Self::protecao)).
    pub fn recuperacao_interrompida(&self) -> bool {
        !self.somente_leitura && self.protecao != Protecao::Ativa
    }
    /// Os avisos acumulados desde a última chamada (falha do salvamento automático, bloqueio
    /// não suportado...), que a interface mostra ao usuário. Esvazia a lista.
    pub fn tomar_avisos(&mut self) -> Vec<Aviso> {
        std::mem::take(&mut self.avisos)
    }
    /// Os dados da trava desta sessão (`None` só para leitura ou sem arquivo).
    pub fn trava(&self) -> Option<&crate::DadosTrava> {
        self.trava.as_ref().map(Trava::dados)
    }
    pub fn configuracao(&self) -> &Configuracao {
        &self.cfg
    }
    pub fn miniatura(&self) -> Option<&[u8]> {
        self.miniatura.as_deref()
    }
    /// Troca a miniatura (PNG) gravada na próxima gravação.
    pub fn definir_miniatura(&mut self, png: Option<Vec<u8>>) {
        self.miniatura = png;
    }
    /// Recursos em memória, pelo nome (`<hash>.<ext>`): os lidos do arquivo (com o hash
    /// conferido, só os que a tabela cita) e os adicionados nesta sessão. São gravados de
    /// volta na gravação, os que a tabela `recursos` do projeto cita; **os que ela não cita
    /// são soltos da memória quando a gravação dá certo** (importação desfeita, por exemplo):
    /// quem precisar deles de novo os entrega com [`adicionar_recurso`](Self::adicionar_recurso).
    pub fn recursos(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.recursos
    }

    /// Laudos de inspeção em memória (`<hash>-<mm>-v<versao>.json` → bytes JSON opacos). Só são
    /// gravados os laudos citados por algum `ObjetoMalha::laudo`.
    pub fn laudos(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.laudos
    }

    /// Guarda os bytes JSON de um laudo em memória para ser gravado em `laudos/` ao salvar.
    ///
    /// Limitação (decisão: o formato do diário de recuperação não muda): o laudo **não entra no
    /// diário**. Depois de uma queda, os laudos que já estavam no `.axarq` voltam (vêm da base,
    /// como na abertura comum; teste `laudo_que_ja_estava_no_arquivo_sobrevive_a_queda`). Só se
    /// perde o laudo novo da sessão perdida, e o bloco dele é reexaminado em segundo plano.
    pub fn adicionar_laudo(&mut self, chave: &modelo::ChaveDoLaudo, bytes: Vec<u8>) {
        self.laudos.insert(chave.nome_arquivo(), bytes);
    }

    /// Substitui o mapa de laudos em memória (útil ao sincronizar com a sessão antes de salvar).
    pub fn definir_laudos(&mut self, laudos: BTreeMap<String, Vec<u8>>) {
        self.laudos = laudos;
    }

    /// Solta da memória os laudos que nenhum `ObjetoMalha::laudo` do projeto cita.
    fn soltar_laudos_sem_uso(&mut self, projeto: &Projeto) {
        let citados: std::collections::HashSet<String> = projeto
            .malhas()
            .iter()
            .filter_map(|(_, m)| m.laudo.as_ref().map(|c| c.nome_arquivo()))
            .collect();
        self.laudos.retain(|nome, _| citados.contains(nome));
    }

    /// Adiciona um recurso novo (textura, malha) a partir do conteúdo: calcula o SHA-256 e
    /// devolve o [`Recurso`] pronto, que o chamador insere na tabela `recursos` por
    /// transação (e entrega o registro a [`registrar`](Self::registrar)). Só entra na
    /// gravação depois que uma linha da tabela o cita. O mesmo conteúdo duas vezes é um
    /// recurso só (use [`procurar_recurso`](crate::procurar_recurso) antes de inserir uma
    /// linha nova).
    ///
    /// # Contrato: adicione, cite e só então salve
    ///
    /// Um recurso adicionado e **ainda não citado** pela tabela `recursos` do projeto é, para a
    /// gravação, um recurso solto: [`salvar`](Self::salvar) e
    /// [`salvar_como`](Self::salvar_como) o **soltam da memória** (como o de uma importação
    /// desfeita) e ele não vai para o arquivo. Nada avisa, nem na gravação nem depois, quando a
    /// linha que o cita entra em seguida: [`registrar`](Self::registrar) não confere que o
    /// recurso citado ainda está na memória, e a gravação seguinte grava o projeto citando um
    /// recurso que o arquivo não tem (ao reabrir, vem o aviso
    /// [`Aviso::RecursosAusentes`]). Por isso **o chamador deve registrar a transação que
    /// cita o recurso antes de qualquer salvar**: o app só entrega ao documento recursos que o
    /// projeto já cita (e os entrega de novo no refazer). Se uma gravação puder acontecer
    /// entre os dois passos, chame `adicionar_recurso` outra vez depois dela (o conteúdo é o
    /// mesmo, então o hash e o nome também).
    pub fn adicionar_recurso(
        &mut self,
        bytes: Vec<u8>,
        extensao: &str,
        nome_original: &str,
    ) -> Result<Recurso, Erro> {
        let limite = self.cfg.limites.max_entrada;
        if bytes.len() as u64 > limite {
            return Err(ErroPacote::EntradaGrande {
                nome: nome_original.to_owned(),
                limite,
            }
            .into());
        }
        let recurso = recurso_de_bytes(&bytes, extensao, nome_original)?;
        let nome = nome_do_recurso(&recurso);
        if !self.recursos.contains_key(&nome) {
            self.conferir_total(bytes.len() as u64)?;
            self.recursos.insert(nome.clone(), bytes);
            self.proteger_recurso(&nome);
        }
        Ok(recurso)
    }

    /// Confere que um recurso novo de `novo` bytes ainda cabe no limite total do pacote
    /// ([`Limites::max_total`]): os recursos que já estão na memória, mais o novo, mais a
    /// miniatura e uma folga para o JSON do projeto (1/8 do limite, no máximo
    /// [`Limites::max_total_json`]). Sem isto, recursos aceitos um a um passariam do limite e
    /// nenhuma gravação mais caberia no arquivo. A folga é uma estimativa: o projeto pode
    /// crescer além dela, e então a gravação falha com [`ErroPacote::PacoteGrande`] como antes.
    fn conferir_total(&self, novo: u64) -> Result<(), Erro> {
        let limites = &self.cfg.limites;
        let recursos: u64 = self.recursos.values().map(|b| b.len() as u64).sum();
        let miniatura = self.miniatura.as_ref().map_or(0, |m| m.len() as u64);
        let folga_do_json = (limites.max_total / 8).min(limites.max_total_json);
        let presente = recursos
            .saturating_add(miniatura)
            .saturating_add(folga_do_json);
        if presente.saturating_add(novo) > limites.max_total {
            return Err(Erro::RecursoPassaDoTotal {
                presente,
                novo,
                limite: limites.max_total,
            });
        }
        Ok(())
    }

    /// Guarda os bytes de um recurso ainda não gravado na pasta de recursos da recuperação
    /// (`<recuperação>.recursos/`), para uma queda não perder o conteúdo que o registro da
    /// tabela `recursos` cita. Falha vira aviso (o recurso segue na memória). Não mexe em nada
    /// se a trava passou para outra sessão.
    fn proteger_recurso(&mut self, nome: &str) {
        if self.somente_leitura
            || self.protecao == Protecao::TravaPerdida
            || !matches!(self.tem_direito(), Ok(true))
        {
            return;
        }
        let (Some(diario), Some(bytes)) = (self.caminho_recuperacao(), self.recursos.get(nome))
        else {
            return;
        };
        if let Err(e) = guardar_recurso(self.cfg.espera(), &diario, nome, bytes) {
            self.avisos.push(Aviso::RecuperacaoSemProtecao {
                motivo: format!("não foi possível guardar o recurso {nome}: {e}"),
            });
        }
    }

    /// Ao aplicar uma recuperação: traz da pasta de recursos os recursos que a tabela do
    /// projeto recuperado cita e que não estão no arquivo, conferindo o hash. Devolve os
    /// nomes trazidos; os que continuam faltando vêm em [`Aviso::RecursosAusentes`].
    fn carregar_recursos_da_recuperacao(&mut self, projeto: &Projeto) -> Vec<String> {
        let Some(diario) = self.caminho_recuperacao() else {
            return Vec::new();
        };
        let limite = self.cfg.limites.max_entrada;
        let mut carregados = Vec::new();
        for (_, r) in projeto.recursos().iter() {
            let nome = nome_do_recurso(r);
            if conferir_linha(r).is_err() || self.recursos.contains_key(&nome) {
                continue;
            }
            if let Some(bytes) = ler_recurso_guardado(&diario, &nome, limite)
                && hash_sha256(&bytes) == r.hash
            {
                self.recursos.insert(nome.clone(), bytes);
                carregados.push(nome);
            }
        }
        carregados
    }

    /// Depois de uma gravação: solta da memória os recursos que o projeto gravado **não cita**
    /// (por exemplo, o de uma importação desfeita). Eles não entraram no arquivo, e deixá-los
    /// na memória os contaria para sempre no limite total do pacote
    /// ([`conferir_total`](Self::conferir_total)); também **não** voltam à pasta de recursos da
    /// recuperação (a gravação a esvazia). Quem os quiser de novo, por exemplo num refazer, os
    /// entrega outra vez com [`adicionar_recurso`](Self::adicionar_recurso): o recurso é
    /// identificado pelo conteúdo, então o hash e o nome são os mesmos. Devolve os nomes
    /// soltos (quem guarda os bytes por conta própria compara com [`recursos`](Self::recursos)).
    fn soltar_recursos_sem_uso(&mut self, projeto: &Projeto) -> Vec<String> {
        let citados: std::collections::HashSet<String> = projeto
            .recursos()
            .iter()
            .map(|(_, r)| nome_do_recurso(r))
            .collect();
        let soltos: Vec<String> = self
            .recursos
            .keys()
            .filter(|n| !citados.contains(*n))
            .cloned()
            .collect();
        for nome in &soltos {
            self.recursos.remove(nome);
        }
        soltos
    }

    /// Registra no arquivo de recuperação um registro **efetivamente aplicado** ao projeto
    /// (de uma transação, de um desfazer ou de um refazer), na ordem em que foram aplicados.
    /// Escreve na hora; sincroniza com o disco no máximo a cada intervalo configurado.
    ///
    /// Para desfazer e refazer, entregue o registro que [`modelo::Historico::desfazer`] e
    /// [`modelo::Historico::refazer`] devolvem (o efetivamente aplicado, não o passo
    /// guardado no histórico); para uma transação, o registro que `Projeto::transacao`
    /// devolve.
    ///
    /// O documento guarda na memória todos os registros desde a base. Se a escrita falhar, o
    /// erro desta chamada diz o que houve e a situação fica em [`protecao`](Self::protecao)
    /// (e no aviso [`Aviso::RecuperacaoSemProtecao`], em [`tomar_avisos`](Self::tomar_avisos));
    /// **a próxima chamada recria o arquivo inteiro**, de forma atômica, com tudo que foi
    /// registrado. Perdida a trava, só devolve [`Erro::RecuperacaoInterrompida`] (o registro
    /// fica na memória; "salvar como" em outro caminho volta a proteger).
    ///
    /// Só leitura: só marca como alterado.
    pub fn registrar(&mut self, registro: &Registro) -> Result<(), Erro> {
        if registro.e_vazio() {
            return Ok(());
        }
        self.alterado = true;
        if self.somente_leitura {
            return Ok(());
        }
        self.registros.push(registro.clone());
        let estava_ativa = self.protecao == Protecao::Ativa;
        let resultado = match (&self.protecao, &mut self.diario) {
            (Protecao::TravaPerdida, _) => return Err(Erro::RecuperacaoInterrompida),
            (Protecao::Ativa, Some(diario)) => diario.registrar(registro).inspect_err(|e| {
                self.protecao = Protecao::Falhou {
                    motivo: e.to_string(),
                };
                self.diario = None;
            }),
            // Primeiro registro de uma sessão sem arquivo ainda, ou recuperação depois de uma
            // falha: cria o arquivo completo.
            _ => self.recriar_diario(Guardar::Nao),
        };
        if resultado.is_err()
            && estava_ativa
            && let Some(aviso) = self.aviso_de_protecao()
        {
            self.avisos.push(aviso);
        }
        resultado
    }

    /// Sincroniza a recuperação com o disco se o intervalo venceu. O programa chama de
    /// tempos em tempos (por exemplo junto com [`renovar_trava`](Self::renovar_trava)), para
    /// a última alteração não ficar sem sincronizar.
    ///
    /// Também confere a trava (uma leitura pequena a cada chamada): a sessão que perdeu a
    /// disputa descobre em segundos, e não só na renovação do minuto. Ao descobrir, volta
    /// [`Erro::TravaPerdida`] e o salvamento automático para, como em
    /// [`renovar_trava`](Self::renovar_trava). Um erro de leitura da trava não decide nada: a
    /// conferência seguinte repete.
    pub fn sincronizar_se_vencido(&mut self) -> Result<(), Erro> {
        if self.diario.is_none() {
            return Ok(());
        }
        if let Some(t) = &self.trava
            && let Err(e @ Erro::TravaPerdida { .. }) = t.conferir()
        {
            self.perdeu_a_trava();
            return Err(e);
        }
        let Some(diario) = &mut self.diario else {
            return Ok(());
        };
        diario.sincronizar_se_vencido().inspect_err(|e| {
            self.protecao = Protecao::Falhou {
                motivo: e.to_string(),
            };
            self.diario = None;
            if let Some(a) = self.aviso_de_protecao() {
                self.avisos.push(a);
            }
        })
    }

    /// Atualiza o sinal de vida da trava (o programa chama a cada minuto). Recusa com
    /// [`Erro::TravaPerdida`] se outra sessão assumiu.
    ///
    /// Trava perdida também para o salvamento automático desta sessão (o arquivo de
    /// recuperação ao lado do projeto passa a ser de quem assumiu e não é mais tocado): as
    /// alterações daqui em diante só ficam protegidas com "salvar como" em outro caminho.
    pub fn renovar_trava(&mut self) -> Result<(), Erro> {
        let resultado = match &mut self.trava {
            Some(t) => t.renovar(),
            None => Ok(()),
        };
        if let Err(Erro::TravaPerdida { .. }) = &resultado {
            self.perdeu_a_trava();
        }
        resultado
    }

    fn perdeu_a_trava(&mut self) {
        if let Some(t) = &mut self.trava {
            t.perdida();
        }
        self.diario = None;
        if self.protecao != Protecao::TravaPerdida {
            self.protecao = Protecao::TravaPerdida;
            if let Some(a) = self.aviso_de_protecao() {
                self.avisos.push(a);
            }
        }
    }

    /// O aviso que corresponde à proteção de agora (`None` se está ativa).
    fn aviso_de_protecao(&self) -> Option<Aviso> {
        match &self.protecao {
            Protecao::Ativa => None,
            Protecao::Falhou { motivo } => Some(Aviso::RecuperacaoSemProtecao {
                motivo: motivo.clone(),
            }),
            Protecao::TravaPerdida => Some(Aviso::RecuperacaoSemProtecao {
                motivo: "a trava do projeto passou para outra sessão".to_owned(),
            }),
        }
    }

    // ----------------------------------------------------------------------------------
    // Arquivo de recuperação: de quem é e como se substitui.
    // ----------------------------------------------------------------------------------

    /// Se esta sessão ainda pode mexer nos arquivos de recuperação: tem a trava (projeto com
    /// arquivo) ou é dona do projeto sem arquivo (que ninguém mais abre enquanto vive).
    fn tem_direito(&self) -> Result<bool, Erro> {
        if self.sem_arquivo.is_some() {
            return Ok(true);
        }
        match &self.trava {
            Some(t) => match t.conferir() {
                Ok(()) => Ok(true),
                Err(Erro::TravaPerdida { .. }) => Ok(false),
                Err(e) => Err(e),
            },
            None => Ok(false),
        }
    }

    fn posse_do_diario(&self, caminho: &Path) -> Result<Posse, Erro> {
        if !self.tem_direito()? {
            return Ok(Posse::SemDireito);
        }
        // Lacuna conhecida (B3, PR 1B): a linha de dono é lida até o limite de uma entrada JSON. A base
        // do diário leva o projeto inteiro numa linha só, com a geometria dos modelos livres dentro. Com
        // ela acima desse limite (dentro dos tetos novos basta, por exemplo, 28 MiB de modelos livres e
        // 5 MiB de `projeto.json`), a recuperação aplica tudo, mas o salvamento automático fica desligado,
        // com aviso. Não há perda; é caso raro, e o arquivo salvo não é afetado.
        let dono = recuperacao::ler_dono(caminho, self.cfg.limites.max_entrada_json)
            .map_err(|e| Erro::io(Operacao::Ler, caminho, e))?;
        Ok(match dono {
            DonoDoDiario::Ausente => Posse::Livre,
            DonoDoDiario::Cabecalho(c)
                if c.id_sessao == self.id_sessao || Some(c.id_sessao) == self.herdado_de =>
            {
                Posse::Nossa
            }
            _ => Posse::Alheia,
        })
    }

    /// Substitui o arquivo de recuperação por um novo com `passos`, **atômico** (temporário
    /// completo antes de qualquer outra coisa). Só mexe se a trava é nossa e o arquivo em
    /// disco é nosso (ou não existe); senão devolve [`Substituicao::NaoMexeu`].
    fn substituir_diario(
        &mut self,
        passos: &[Registro],
        guardar: Guardar,
    ) -> Result<Substituicao, Erro> {
        // Solta o arquivo aberto antes de trocar o que está no caminho.
        self.diario = None;
        let Some(caminho) = self.caminho_recuperacao() else {
            return Ok(Substituicao::Feita);
        };
        self.injetar_diario(&caminho)?;
        // Primeira conferência: evita escrever um temporário grande sem direito algum.
        if let Err(motivo) = decidir_substituicao(self.posse_do_diario(&caminho)?, guardar) {
            return Ok(Substituicao::NaoMexeu(motivo));
        }
        let cabecalho = Cabecalho::novo(
            self.id_projeto,
            self.id_gravacao,
            self.id_sessao,
            self.cfg.agora(),
            self.sem_arquivo.as_ref().map(|s| s.base.clone()),
        );
        // A conferência que vale é a segunda, depois de o temporário estar escrito e
        // imediatamente antes de trocar (ver `Diario::criar_conferindo`).
        let decidir = || -> Result<Decisao, Erro> {
            Ok(decidir_substituicao(
                self.posse_do_diario(&caminho)?,
                guardar,
            ))
        };
        let diario = match Diario::criar_conferindo(
            &caminho,
            &cabecalho,
            passos,
            Ajustes {
                relogio: Arc::clone(&self.cfg.relogio),
                intervalo: self.cfg.intervalo_sincronizacao,
                orcamento: self.cfg.tempo_de_novas_tentativas,
            },
            self.cfg.agora(),
            &decidir,
        )? {
            Criacao::Feita(diario) => diario,
            Criacao::Recusada(motivo) => return Ok(Substituicao::NaoMexeu(motivo)),
        };
        self.diario = Some(diario);
        self.herdado_de = None;
        Ok(Substituicao::Feita)
    }

    /// Recria o arquivo de recuperação inteiro a partir dos registros em memória e acerta a
    /// [`Protecao`]. Erro: de disco, ou [`Erro::RecuperacaoInterrompida`] se não pôde mexer
    /// (trava perdida, arquivo de outro dono).
    fn recriar_diario(&mut self, guardar: Guardar) -> Result<(), Erro> {
        let passos = std::mem::take(&mut self.registros);
        let resultado = self.substituir_diario(&passos, guardar);
        self.registros = passos;
        match resultado {
            Ok(Substituicao::Feita) => {
                self.protecao = Protecao::Ativa;
                Ok(())
            }
            Ok(Substituicao::NaoMexeu(Motivo::TravaPerdida)) => {
                self.diario = None;
                self.protecao = Protecao::TravaPerdida;
                Err(Erro::RecuperacaoInterrompida)
            }
            Ok(Substituicao::NaoMexeu(Motivo::DiarioAlheio)) => {
                self.diario = None;
                self.protecao = Protecao::Falhou {
                    motivo: "o arquivo de recuperação que está no lugar é de outra sessão"
                        .to_owned(),
                };
                Err(Erro::RecuperacaoInterrompida)
            }
            Err(e) => {
                self.diario = None;
                self.protecao = Protecao::Falhou {
                    motivo: e.to_string(),
                };
                Err(e)
            }
        }
    }

    /// Guarda de lado o arquivo de recuperação (se for nosso). Sem direito sobre ele (trava
    /// perdida, outro dono), não toca e marca a proteção.
    fn guardar_diario_de_lado(&mut self, rotulo: &str) -> Result<(), Erro> {
        self.diario = None;
        let Some(caminho) = self.caminho_recuperacao() else {
            return Ok(());
        };
        match self.posse_do_diario(&caminho)? {
            Posse::Livre => {}
            Posse::Nossa => {
                mover_de_lado(self.cfg.espera(), &caminho, rotulo, self.cfg.agora())?;
                self.herdado_de = None;
            }
            Posse::SemDireito => self.protecao = Protecao::TravaPerdida,
            Posse::Alheia => {
                self.protecao = Protecao::Falhou {
                    motivo: "o arquivo de recuperação que está no lugar é de outra sessão"
                        .to_owned(),
                }
            }
        }
        Ok(())
    }

    /// Recomeça o arquivo de recuperação depois de uma gravação: a base mudou, os registros
    /// anteriores já estão no definitivo. Falha aqui não desfaz a gravação: vira aviso.
    fn recomecar_apos_gravar(&mut self, projeto: &Projeto) -> Vec<Aviso> {
        self.registros.clear();
        self.protecao = Protecao::Ativa;
        // Os recursos que a gravação levou para o arquivo não precisam mais da pasta.
        if let Some(c) = self.caminho_recuperacao()
            && matches!(self.posse_do_diario(&c), Ok(Posse::Nossa | Posse::Livre))
        {
            let _ = fs::remove_dir_all(pasta_dos_recursos(&c));
        }
        let mut avisos = match self.recriar_diario(Guardar::Nao) {
            Ok(()) => Vec::new(),
            Err(_) => self.aviso_de_protecao().into_iter().collect(),
        };
        self.soltar_recursos_sem_uso(projeto);
        self.soltar_laudos_sem_uso(projeto);
        avisos.extend(self.tomar_avisos());
        avisos
    }

    // ----------------------------------------------------------------------------------
    // Gravação.
    // ----------------------------------------------------------------------------------

    /// Grava no caminho atual. Ver [`salvar_como`](Self::salvar_como) para os passos.
    /// Devolve avisos (o arquivo de recuperação novo não pôde ser iniciado, por exemplo: a
    /// gravação valeu).
    ///
    /// **Recursos soltos:** os recursos em memória que o `projeto` gravado não cita são soltos
    /// da memória quando a gravação dá certo. Quem chamou [`adicionar_recurso`](Self::adicionar_recurso)
    /// precisa ter registrado antes a transação que cita o recurso; senão ele se perde sem
    /// aviso (ver o contrato em `adicionar_recurso`).
    pub fn salvar(&mut self, projeto: &Projeto) -> Result<Vec<Aviso>, Erro> {
        if self.somente_leitura {
            return Err(Erro::SomenteLeitura);
        }
        let caminho = self.caminho.clone().ok_or(Erro::SemCaminho)?;
        let resultado = match &self.trava {
            // O definitivo que está no lugar tem de ser o que este documento abriu ou gravou
            // por último.
            Some(t) => self.gravar_definitivo(
                &caminho,
                projeto,
                t,
                Conferencia::Esperada(self.id_gravacao),
            ),
            None => Err(Erro::Gravacao {
                passo: PassoGravacao::ConferirTrava,
                causa: Box::new(Erro::TravaPerdida { dono: None }),
            }),
        };
        match resultado {
            Ok(gravada) => {
                self.id_gravacao = Some(gravada.id_gravacao);
                self.alterado = false;
                self.diario = None;
                let mut avisos: Vec<Aviso> = gravada.aviso.into_iter().collect();
                avisos.extend(self.recomecar_apos_gravar(projeto));
                Ok(avisos)
            }
            Err(e) => {
                if let Erro::Gravacao { causa, .. } = &e
                    && matches!(**causa, Erro::TravaPerdida { .. })
                {
                    self.perdeu_a_trava();
                }
                Err(e)
            }
        }
    }

    /// Grava em outro caminho e passa a editar lá: cria a trava no destino, grava, e só
    /// então solta a trava antiga e apaga a recuperação antiga (se ainda forem nossas: depois
    /// de perder a trava, "salvar como" não mexe no que é de quem assumiu). Destino aberto
    /// por outra sessão: [`Erro::DestinoTravado`]. Mesmo caminho: é [`salvar`](Self::salvar)
    /// (e só leitura recusa). Um arquivo de recuperação de outro dono no destino é guardado de
    /// lado (`.alheia-<data>`), não sobrescrito.
    ///
    /// # Passos da gravação
    ///
    /// 1. Confere que a trava ainda é desta sessão.
    /// 2. Grava num temporário na mesma pasta e sincroniza com o disco.
    /// 3. Reabre o temporário e confere (entradas iguais, manifesto e projeto lidos iguais).
    /// 4. Confere que o definitivo que está no lugar é a gravação que este documento conhece
    ///    (`id_gravacao` do manifesto; senão [`Erro::ArquivoMudouPorFora`], e o `.bak` nem é
    ///    tocado), confere a trava de novo e copia o arquivo atual para `<arquivo>.bak` (por
    ///    temporário e `rename`).
    /// 5. Confere a trava e o definitivo mais uma vez e troca o temporário pelo definitivo com
    ///    `rename` (e sincroniza a pasta, no Unix). Resta uma janela de microssegundos entre a
    ///    última conferência e o `rename`. Se o `rename` devolve erro mas o definitivo já é a
    ///    gravação nova, a gravação vale. "Salvar como" em destino que já existe não confere o
    ///    definitivo (a escolha do usuário é substituir); a gravação sobre arquivo apagado por
    ///    fora é feita e vem com [`Aviso::ArquivoRecriado`].
    /// 6. Inicia o arquivo de recuperação novo (só se a trava ainda é nossa).
    ///
    /// Falha em 1 a 5: o definitivo anterior fica intacto e o temporário é apagado. Falha em
    /// 6 não é erro: o definitivo já é o novo, e o resultado traz
    /// [`Aviso::RecuperacaoSemProtecao`] (o próximo `registrar` tenta de novo).
    ///
    /// **Recursos soltos:** depois de gravar, os recursos em memória que o `projeto` não cita
    /// são soltos (não entram no arquivo e saem da memória). Um recurso adicionado com
    /// [`adicionar_recurso`](Self::adicionar_recurso) e ainda não citado é solto também: o
    /// chamador deve registrar a transação que o cita **antes** de salvar.
    pub fn salvar_como(&mut self, destino: &Path, projeto: &Projeto) -> Result<Vec<Aviso>, Erro> {
        if let Some(atual) = &self.caminho
            && mesmo_arquivo(atual, destino)
        {
            return self.salvar(projeto);
        }
        let (trava, mut avisos) =
            match Trava::obter(&caminho_da_trava(destino), self.id_sessao, &self.cfg)? {
                Obtencao::Obtida(t, a) => (t, a),
                Obtencao::Alheia(a) => return Err(Erro::DestinoTravado(Box::new(a))),
            };
        // Se falhar, a trava nova é solta no `Drop`; o documento continua como estava.
        // (O destino é escolha do usuário: se já existe um arquivo lá, é substituído.)
        let id_gravacao = self
            .gravar_definitivo(destino, projeto, &trava, Conferencia::Nenhuma)?
            .id_gravacao;

        // O definitivo é o novo. A recuperação e a pasta `.recursos/` do lugar de partida
        // saem agora, ainda com a trava antiga na mão e com a posse conferida de novo: a
        // gravação acima levou tempo, e uma sessão que assumiu a origem nesse intervalo é
        // dona do que está lá.
        self.diario = None;
        // O caminho da recuperação do destino é calculado uma vez e serve aos dois usos.
        let diario_novo = caminho_da_recuperacao(destino, self.cfg.pasta_recuperacao.as_deref());
        avisos.extend(self.largar_recuperacao_antiga(&diario_novo));
        if let Some(antiga) = self.trava.replace(trava) {
            antiga.soltar();
        }
        let sem_arquivo = self.sem_arquivo.take();
        self.definir_caminho_com(destino, diario_novo);
        self.somente_leitura = false;
        self.id_gravacao = Some(id_gravacao);
        self.alterado = false;
        self.registros.clear();
        self.herdado_de = None;
        self.protecao = Protecao::Ativa;
        // Recuperação nova ao lado do destino (guardando de lado a de outro dono, se houver).
        avisos.extend(match self.recriar_diario(Guardar::SeAlheio("alheia")) {
            Ok(()) => None,
            Err(_) => self.aviso_de_protecao(),
        });
        self.soltar_recursos_sem_uso(projeto);
        self.soltar_laudos_sem_uso(projeto);
        avisos.extend(self.tomar_avisos());
        if let Some(sem) = sem_arquivo {
            soltar_sem_arquivo(self.cfg.espera(), &self.id_projeto, sem);
        }
        Ok(avisos)
    }

    /// Grava uma cópia de segurança independente em `destino` (por exemplo,
    /// `<nome>.antes-da-faxina.axarq`) com o estado atual do `projeto`, recursos e laudos, sem
    /// alterar o caminho do documento aberto, a trava nem a recuperação.
    ///
    /// A escrita vai para um arquivo temporário na mesma pasta, é conferida e renomeada
    /// atomicamente para `destino`.
    pub fn gravar_copia(&self, destino: &Path, projeto: &Projeto) -> Result<(), Erro> {
        let falhou = |passo: PassoGravacao| {
            move |causa: Erro| Erro::Gravacao {
                passo,
                causa: Box::new(causa),
            }
        };
        let relogio = self.cfg.espera();
        let manifesto = Manifesto {
            formato: NOME_FORMATO.into(),
            versao_formato: modelo::VERSAO_FORMATO,
            versao_programa: self.cfg.versao_programa.clone(),
            criado_em: self.criado_em,
            gravado_em: self.cfg.agora(),
            id_projeto: self.id_projeto,
            id_gravacao: Uuid::new_v4(),
        };
        let pasta = destino.parent().unwrap_or(Path::new("."));
        let nome = destino.file_name().unwrap_or_default().to_string_lossy();
        let temporario = pasta.join(format!(".{nome}.{}.tmp", Uuid::new_v4().simple()));
        let limpar = |e: Erro| {
            disco::remover_sem_erro(relogio, &temporario);
            e
        };

        let entradas = montar_entradas(
            &manifesto,
            projeto,
            self.miniatura.as_deref(),
            &self.recursos,
            &self.laudos,
        )
        .map_err(Erro::from)
        .and_then(|entradas| {
            self.escrever_temporario(&temporario, &entradas)?;
            Ok(entradas)
        })
        .map_err(limpar)
        .map_err(falhou(PassoGravacao::GravarTemporario))?;

        self.conferir_temporario(&temporario, &entradas, &manifesto, projeto)
            .map_err(limpar)
            .map_err(falhou(PassoGravacao::ConferirTemporario))?;

        self.trocar(&temporario, destino, manifesto.id_gravacao)
            .map_err(limpar)
            .map_err(falhou(PassoGravacao::Trocar))?;
        disco::sincronizar_pasta(destino);
        Ok(())
    }

    /// Apaga a recuperação (e a pasta de recursos dela) do lugar de partida de um "salvar
    /// como", se ainda forem desta sessão: a posse é conferida aqui, com a trava de partida
    /// ainda na mão, imediatamente antes de apagar. O trabalho já está no definitivo novo.
    /// Falha ao apagar vira aviso (o arquivo é nosso e fica de sobra).
    fn largar_recuperacao_antiga(&self, novo: &Path) -> Option<Aviso> {
        let antigo = self.caminho_recuperacao()?;
        if antigo == novo {
            return None;
        }
        match self.posse_do_diario(&antigo) {
            Ok(Posse::Nossa | Posse::Livre) => remover_diario(self.cfg.espera(), &antigo)
                .err()
                .map(|e| Aviso::RecuperacaoAntigaNaoGuardada {
                    caminho: antigo,
                    motivo: e.to_string(),
                }),
            // De outra sessão, sem direito (a trava de partida passou para outra) ou erro de
            // leitura: não se apaga o que não se sabe ser nosso.
            Ok(Posse::Alheia | Posse::SemDireito) | Err(_) => None,
        }
    }

    /// Os passos 1 a 5 da gravação. Ver [`salvar_como`](Self::salvar_como). Devolve o
    /// identificador da gravação nova.
    fn gravar_definitivo(
        &self,
        destino: &Path,
        projeto: &Projeto,
        trava: &Trava,
        conferencia: Conferencia,
    ) -> Result<Gravada, Erro> {
        let falhou = |passo: PassoGravacao| {
            move |causa: Erro| Erro::Gravacao {
                passo,
                causa: Box::new(causa),
            }
        };
        let relogio = self.cfg.espera();

        // 1. A trava ainda é nossa.
        trava
            .conferir()
            .and_then(|()| self.injetar(PassoGravacao::ConferirTrava, destino))
            .map_err(falhou(PassoGravacao::ConferirTrava))?;

        let manifesto = Manifesto {
            formato: NOME_FORMATO.into(),
            versao_formato: modelo::VERSAO_FORMATO,
            versao_programa: self.cfg.versao_programa.clone(),
            criado_em: self.criado_em,
            gravado_em: self.cfg.agora(),
            id_projeto: self.id_projeto,
            id_gravacao: Uuid::new_v4(),
        };
        let pasta = destino.parent().unwrap_or(Path::new("."));
        let nome = destino.file_name().unwrap_or_default().to_string_lossy();
        let temporario = pasta.join(format!(".{nome}.{}.tmp", Uuid::new_v4().simple()));
        let limpar = |e: Erro| {
            disco::remover_sem_erro(relogio, &temporario);
            e
        };

        // 2. Temporário na mesma pasta, sincronizado.
        let entradas = montar_entradas(
            &manifesto,
            projeto,
            self.miniatura.as_deref(),
            &self.recursos,
            &self.laudos,
        )
        .map_err(Erro::from)
        .and_then(|entradas| {
            self.escrever_temporario(&temporario, &entradas)?;
            self.injetar(PassoGravacao::GravarTemporario, &temporario)?;
            Ok(entradas)
        })
        .map_err(limpar)
        .map_err(falhou(PassoGravacao::GravarTemporario))?;

        // 3. Reabre e confere.
        self.conferir_temporario(&temporario, &entradas, &manifesto, projeto)
            .and_then(|()| self.injetar(PassoGravacao::ConferirTemporario, &temporario))
            .map_err(limpar)
            .map_err(falhou(PassoGravacao::ConferirTemporario))?;

        // 4. Antes de a cópia de segurança tocar em qualquer coisa: o definitivo que está no
        // lugar é o que abrimos? (Se mudou por fora, nem o `.bak` é substituído.)
        self.conferir_definitivo(destino, conferencia)
            .map_err(limpar)
            .map_err(falhou(PassoGravacao::Trocar))?;

        // Cópia de segurança do atual, com a trava conferida de novo: a escrita e a
        // conferência acima levam tempo, e outra sessão pode ter assumido nesse intervalo.
        trava
            .conferir()
            .and_then(|()| copiar_bak(relogio, destino))
            .and_then(|()| self.injetar(PassoGravacao::CopiarBak, destino))
            .map_err(limpar)
            .map_err(falhou(PassoGravacao::CopiarBak))?;

        // 5. Troca atômica, com a trava conferida mais uma vez logo antes. No Windows o
        // `rename` da biblioteca padrão substitui o destino, mas falha se outro programa
        // estiver com o definitivo aberto sem compartilhar exclusão (antivírus, indexador,
        // cliente do OneDrive): por isso o `rename` é repetido algumas vezes (ver `disco`); se
        // ainda falhar, o definitivo anterior continua intacto e o erro é deste passo.
        let mut presenca = Presenca::Presente;
        self.injetar(PassoGravacao::Trocar, destino)
            .and_then(|()| trava.conferir())
            .and_then(|()| {
                // A conferência do definitivo vem imediatamente antes do `rename`. Resta uma
                // janela de microssegundos entre ela e a troca (não há "trocar se o arquivo
                // ainda for este" no sistema de arquivos): uma sincronização que gravar
                // exatamente aí é substituída.
                presenca = self.conferir_definitivo(destino, conferencia)?;
                self.trocar(&temporario, destino, manifesto.id_gravacao)
            })
            .map_err(limpar)
            .map_err(falhou(PassoGravacao::Trocar))?;
        disco::sincronizar_pasta(destino);
        let aviso = (presenca == Presenca::Ausente
            && matches!(conferencia, Conferencia::Esperada(Some(_))))
        .then(|| Aviso::ArquivoRecriado {
            caminho: destino.to_owned(),
        });
        Ok(Gravada {
            id_gravacao: manifesto.id_gravacao,
            aviso,
        })
    }

    /// A troca atômica: `rename` do temporário por cima do definitivo. Se o `rename` devolve
    /// erro, confere se mesmo assim o definitivo já é a gravação nova (acontece em pasta de
    /// rede: o servidor fez a troca e a resposta se perdeu); nesse caso a troca valeu.
    fn trocar(&self, temporario: &Path, destino: &Path, id_gravacao: Uuid) -> Result<(), Erro> {
        let resultado = disco::renomear(self.cfg.espera(), temporario, destino);
        #[cfg(test)]
        let resultado = match resultado {
            Ok(()) if self.erro_apos_trocar => Err(std::io::Error::other("resposta perdida")),
            outro => outro,
        };
        match resultado {
            Ok(()) => Ok(()),
            Err(e) => {
                if matches!(self.id_do_definitivo(destino), Ok(Some(id)) if id == id_gravacao) {
                    Ok(())
                } else {
                    Err(Erro::io(Operacao::Renomear, temporario, e))
                }
            }
        }
    }

    /// A gravação (`id_gravacao`) do arquivo que está em `caminho`, lida só do manifesto.
    /// `Ok(None)`: o arquivo existe mas não é legível (ou não é projeto). `Err`: o arquivo não
    /// pôde ser lido por erro de disco (não é "mudou por fora"). `Err(NotFound)` à parte:
    /// ver [`conferir_definitivo`](Self::conferir_definitivo).
    fn id_do_definitivo(&self, caminho: &Path) -> Result<Option<Uuid>, Erro> {
        let arquivo = disco::com_tentativas(self.cfg.espera(), || File::open(caminho))
            .map_err(|e| Erro::io(Operacao::Ler, caminho, e))?;
        let bytes = match self
            .cfg
            .conteiner
            .ler_manifesto(&mut BufReader::new(arquivo), &self.cfg.limites)
        {
            Ok(b) => b,
            // Erro de disco na leitura: não é o arquivo que mudou.
            Err(e @ ErroPacote::Leitura(_)) => return Err(e.into()),
            // Não é ZIP, manifesto ausente ou estragado...: ilegível.
            Err(_) => return Ok(None),
        };
        // A chave crua do manifesto, sem a cadeia de conversão de versões: ela é a que o
        // `Manifesto` grava (`CHAVE_ID_GRAVACAO`) e um teste confere isso. Se uma conversão
        // futura renomear `id_gravacao`, o teste quebra e esta leitura precisa acompanhar.
        Ok(serde_json::from_slice::<serde_json::Value>(&bytes)
            .ok()
            .and_then(|v| {
                v.get(CHAVE_ID_GRAVACAO)
                    .and_then(|id| id.as_str().map(str::to_owned))
            })
            .and_then(|id| Uuid::parse_str(&id).ok()))
    }

    /// Antes de trocar o definitivo: ele ainda é a gravação que este documento conhece? Só
    /// lê o manifesto. Ausente é permitido (primeira gravação, ou apagado por fora: o chamador
    /// decide o aviso); outra gravação, ou um arquivo ilegível, é
    /// [`Erro::ArquivoMudouPorFora`].
    fn conferir_definitivo(
        &self,
        destino: &Path,
        conferencia: Conferencia,
    ) -> Result<Presenca, Erro> {
        let Conferencia::Esperada(esperada) = conferencia else {
            return Ok(if destino.exists() {
                Presenca::Presente
            } else {
                Presenca::Ausente
            });
        };
        let encontrada = match self.id_do_definitivo(destino) {
            Ok(id) => id,
            Err(Erro::Io { erro, .. }) if erro.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Presenca::Ausente);
            }
            Err(e) => return Err(e),
        };
        if encontrada.is_some() && encontrada == esperada {
            return Ok(Presenca::Presente);
        }
        Err(Erro::ArquivoMudouPorFora {
            caminho: destino.to_owned(),
            esperada,
            encontrada,
        })
    }

    fn escrever_temporario(
        &self,
        temporario: &Path,
        entradas: &[crate::Entrada],
    ) -> Result<(), Erro> {
        let arquivo = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(temporario)
            .map_err(|e| Erro::io(Operacao::Criar, temporario, e))?;
        let mut escritor = BufWriter::new(arquivo);
        self.cfg
            .conteiner
            .escrever(entradas, &mut escritor)
            .and_then(|()| escritor.flush())
            .map_err(|e| Erro::io(Operacao::Gravar, temporario, e))?;
        let arquivo = escritor
            .into_inner()
            .map_err(|e| Erro::io(Operacao::Gravar, temporario, e.into_error()))?;
        arquivo
            .sync_all()
            .map_err(|e| Erro::io(Operacao::Sincronizar, temporario, e))
    }

    fn conferir_temporario(
        &self,
        temporario: &Path,
        entradas: &[crate::Entrada],
        manifesto: &Manifesto,
        projeto: &Projeto,
    ) -> Result<(), Erro> {
        let arquivo = File::open(temporario).map_err(|e| Erro::io(Operacao::Ler, temporario, e))?;
        let lidas = self
            .cfg
            .conteiner
            .ler(&mut BufReader::new(arquivo), &self.cfg.limites)?;
        if lidas != entradas {
            return Err(Erro::TemporarioDiferente);
        }
        let pacote = Pacote::de_entradas(lidas, &self.cfg.limites)?;
        if pacote.manifesto != *manifesto || pacote.projeto != *projeto {
            return Err(Erro::TemporarioDiferente);
        }
        Ok(())
    }

    // ----------------------------------------------------------------------------------
    // Fechar.
    // ----------------------------------------------------------------------------------

    /// Fecha o documento e solta a trava. A recuperação é apagada se não houver alteração
    /// sem gravar; havendo, fica (o trabalho continua protegido). Para fechar sem salvar de
    /// propósito, use [`fechar_descartando`](Self::fechar_descartando). Depois de perder a
    /// trava, nada do que é de quem assumiu é apagado.
    pub fn fechar(mut self) -> Result<(), Erro> {
        let sincronizou = match self.diario.take() {
            Some(mut d) => d.sincronizar(),
            None => Ok(()),
        };
        let nada_a_guardar = self.registros.is_empty() && !self.alterado;
        let apagou = match self.caminho_recuperacao() {
            Some(c) if nada_a_guardar => match self.posse_do_diario(&c) {
                Ok(Posse::Nossa) => remover_diario(self.cfg.espera(), &c)
                    .map_err(|e| Erro::io(Operacao::Remover, &c, e)),
                // Sem arquivo, só a pasta de recursos soltos que esta sessão guardou.
                Ok(Posse::Livre) => {
                    let _ = fs::remove_dir_all(pasta_dos_recursos(&c));
                    Ok(())
                }
                _ => Ok(()),
            },
            _ => Ok(()),
        };
        self.largar();
        sincronizou.and(apagou)
    }

    /// Fecha sem salvar, por escolha do usuário: a recuperação é renomeada de lado
    /// (`.descartada-<data>`, nunca apagada) e a trava é solta. Depois de perder a trava, a
    /// recuperação (que passou a ser de quem assumiu) não é tocada.
    pub fn fechar_descartando(mut self) -> Result<(), Erro> {
        let resultado = self.guardar_diario_de_lado("descartada");
        self.largar();
        resultado
    }

    /// Solta a trava e o bloqueio do projeto sem arquivo (apagando o arquivo de vida).
    fn largar(&mut self) {
        if let Some(t) = self.trava.take() {
            t.soltar();
        }
        if let Some(sem) = self.sem_arquivo.take() {
            soltar_sem_arquivo(self.cfg.espera(), &self.id_projeto, sem);
        }
    }

    /// Ponto de injeção de falha (só nos testes do pacote).
    #[cfg(test)]
    fn injetar(&self, passo: PassoGravacao, caminho: &Path) -> Result<(), Erro> {
        if let Some((p, g)) = &self.gancho
            && *p == passo
            && let Some(f) = g.0.borrow_mut().take()
        {
            f();
        }
        if self.falhar_em == Some(passo) {
            return Err(Erro::io(
                Operacao::Gravar,
                caminho,
                std::io::Error::other("falha injetada"),
            ));
        }
        Ok(())
    }

    #[cfg(not(test))]
    #[inline(always)]
    fn injetar(&self, _passo: PassoGravacao, _caminho: &Path) -> Result<(), Erro> {
        Ok(())
    }

    #[cfg(test)]
    fn injetar_diario(&self, caminho: &Path) -> Result<(), Erro> {
        if self.falhar_diario {
            return Err(Erro::io(
                Operacao::Criar,
                caminho,
                std::io::Error::other("falha injetada no arquivo de recuperação"),
            ));
        }
        Ok(())
    }

    #[cfg(not(test))]
    #[inline(always)]
    fn injetar_diario(&self, _caminho: &Path) -> Result<(), Erro> {
        Ok(())
    }
}

/// O que fazer com o arquivo de recuperação que está em disco, dada a posse dele e o pedido:
/// o rótulo com que guardá-lo de lado (`Some`), substituí-lo direto (`None`) ou recusar.
fn decidir_substituicao(posse: Posse, guardar: Guardar) -> Decisao {
    match (posse, guardar) {
        (Posse::SemDireito, _) => Err(Motivo::TravaPerdida),
        (Posse::Alheia, Guardar::SeAlheio(r)) | (Posse::Nossa, Guardar::Original(r)) => Ok(Some(r)),
        (Posse::Alheia, _) => Err(Motivo::DiarioAlheio),
        _ => Ok(None),
    }
}

fn guardada(situacao: Option<SituacaoRecuperacao>) -> Achado {
    // Sem situação: o arquivo não pôde ser guardado (há um aviso) e a abertura segue.
    situacao.map_or(Achado::Nenhuma, Achado::Guardada)
}

/// Solta o bloqueio de um projeto sem arquivo, apagando o arquivo de vida enquanto o
/// bloqueio ainda é nosso.
fn soltar_sem_arquivo(espera: Espera<'_>, id_projeto: &Uuid, sem: SemArquivo) {
    if sem.bloqueio.is_some() {
        let diario = caminho_da_recuperacao_sem_arquivo(&sem.pasta, *id_projeto);
        disco::remover_sem_erro(espera, &caminho_da_vida_sem_arquivo(&diario));
    }
}

/// Avisos de uma abertura que deu certo, vindos do conteúdo do pacote.
fn avisos_do_pacote(pacote: &Pacote, versao_lida: Option<u32>) -> Vec<Aviso> {
    let mut avisos = Vec::new();
    // Arquivo de versão anterior: a primeira gravação o regrava na versão nova (O1 do 6A).
    if let Some(arquivo) = versao_lida.filter(|v| *v < modelo::VERSAO_FORMATO) {
        avisos.push(Aviso::ArquivoDeVersaoAnterior {
            arquivo,
            programa: modelo::VERSAO_FORMATO,
        });
    }
    let ausentes = pacote.recursos_ausentes();
    if !ausentes.is_empty() {
        avisos.push(Aviso::RecursosAusentes { nomes: ausentes });
    }
    if !pacote.recursos_corrompidos.is_empty() {
        avisos.push(Aviso::RecursosCorrompidos {
            nomes: pacote.recursos_corrompidos.clone(),
        });
    }
    avisos
}

/// Lê e abre o pacote de um arquivo, com a versão do formato em que ele estava gravado (antes da
/// conversão), se o manifesto a diz.
fn ler_pacote(caminho: &Path, cfg: &Configuracao) -> Result<(Pacote, Option<u32>), Erro> {
    let arquivo = File::open(caminho).map_err(|e| Erro::io(Operacao::Ler, caminho, e))?;
    let lidas = cfg
        .conteiner
        .ler_tolerante(&mut BufReader::new(arquivo), &cfg.limites)?;
    let versao_lida = crate::pacote::versao_do_manifesto(&lidas.entradas);
    Ok((Pacote::de_entradas_lidas(lidas, &cfg.limites)?, versao_lida))
}

/// Copia o definitivo atual (se existir) para `<arquivo>.bak`: para um temporário na mesma
/// pasta, sincronizado, e só então `rename` por cima do `.bak` (um disco cheio no meio da
/// cópia deixa o `.bak` anterior intacto, nunca um `.bak` parcial).
fn copiar_bak(relogio: Espera<'_>, destino: &Path) -> Result<(), Erro> {
    if !destino.exists() {
        return Ok(());
    }
    let bak = com_sufixo(destino, ".bak");
    let temporario = com_sufixo(destino, &format!(".bak.{}.tmp", Uuid::new_v4().simple()));
    let copiar = || -> Result<(), Erro> {
        fs::copy(destino, &temporario).map_err(|e| Erro::io(Operacao::Copiar, &temporario, e))?;
        disco::sincronizar_arquivo(&temporario)
            .map_err(|e| Erro::io(Operacao::Sincronizar, &temporario, e))?;
        disco::renomear(relogio, &temporario, &bak)
            .map_err(|e| Erro::io(Operacao::Renomear, &temporario, e))
    };
    copiar().inspect_err(|_| disco::remover_sem_erro(relogio, &temporario))
}

/// Se os dois caminhos são o mesmo arquivo (pela pasta canônica e pelo nome; o arquivo pode
/// ainda não existir). No Windows a comparação do nome ignora maiúsculas.
fn mesmo_arquivo(a: &Path, b: &Path) -> bool {
    disco::caminho_canonico(a) == disco::caminho_canonico(b)
}

#[cfg(test)]
mod testes;
