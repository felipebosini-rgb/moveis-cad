//! Trava de edição: um editor por vez.
//!
//! # Dois tipos de arquivo
//!
//! - `<projeto>.trava`: JSON legível com os dados da sessão dona ([`DadosTrava`], inclusive o
//!   `id_sessao`). É criado com `create_new` (escreve, sincroniza com o disco e fecha) e só é
//!   aberto de novo, por instantes, para ler ou para renovar o sinal de vida.
//! - `<projeto>.trava.viva.<id_sessao>`: o **arquivo de vida da sessão**. Cada sessão tem o
//!   seu, vazio, e segura sobre ele o bloqueio exclusivo do sistema ([`File::try_lock`]) o
//!   tempo todo. Ele é criado e bloqueado **antes** de a sessão escrever o `.trava` (tanto ao
//!   obter quanto ao assumir): quem aparece no `.trava` já nasce com o bloqueio, e não existe
//!   instante em que a trava de uma sessão viva esteja sem prova de vida.
//!
//! O nome do arquivo de vida do dono sai do `id_sessao` do `.trava`. Quem examina abre esse
//! arquivo e tenta o bloqueio, só para testar e soltar em seguida ([`Vida`]):
//!
//! - bloqueio **obtido** = [`Vida::Morta`] (ninguém o segurava: o processo dono morreu);
//! - [`WouldBlock`](TryLockError::WouldBlock) = [`Vida::Viva`] (repetido algumas vezes, para
//!   um teste de outra sessão que segura o bloqueio por um instante não parecer um dono vivo);
//! - arquivo inexistente, erro ou "não suportado" = [`Vida::Desconhecida`].
//!
//! O bloqueio some sozinho quando o processo morre, mesmo por queda: é assim que uma trava
//! largada é reconhecida. **Só vale na mesma máquina e em sistemas de arquivos que tratam o
//! bloqueio direito**: em pasta de rede o bloqueio de outra máquina pode não aparecer, e um
//! NAS que aceita qualquer bloqueio faria o dono parecer morto. Por isso a tomada automática
//! exige as duas coisas: **mesma máquina** e vida **comprovadamente morta**. Arquivo de vida
//! inexistente é `Desconhecida` (e não `Morta`): um `.trava` recém-escrito por outro processo,
//! ou de um dono que não conseguiu bloquear, nunca é tomado sozinho. Em qualquer outro caso o
//! usuário decide.
//!
//! O arquivo de vida de uma sessão só é apagado por ela mesma, no fechamento limpo (depois de
//! apagar o `.trava`), ou pela limpeza de órfãos ao abrir (mais de um dia **e** bloqueio
//! obtido). Ninguém bloqueia o arquivo de vida alheio a não ser para testar e soltar, e é isso
//! que elimina o bloqueio obtido sobre um arquivo já apagado: não há mais um arquivo de vida
//! compartilhado que um dono apaga enquanto outra sessão o abre para travar.
//!
//! Sem `.trava`, qualquer sessão pode criar o seu (`create_new`); arquivos de vida soltos de
//! sessões que perderam a trava, ou caíram, não bloqueiam ninguém.
//!
//! # Assumir
//!
//! Nunca se apaga a trava de outra sessão para criar a nossa em seguida. Assumir é: criar e
//! bloquear o nosso arquivo de vida; renomear `<projeto>.trava` para um nome único
//! (`.trava.<uuid>.antiga`); **reler o arquivo renomeado** e conferir que é exatamente a
//! trava que se pretendia tomar (o mesmo `id_sessao` examinado antes); `create_new` da nossa;
//! reler e confirmar o `id_sessao`; só então apagar a renomeada (melhor esforço). Duas sessões
//! disputando a mesma trava morta: exatamente uma ganha.
//!
//! Se o que saiu do lugar **não** era a esperada (outra sessão chegou antes e o `.trava` já era
//! o dela), devolve-se: `create_new` do `.trava` com o conteúdo lido, que só vale se o
//! `.trava` ainda não existir. A biblioteca padrão não tem "renomear sem sobrescrever", e um
//! `rename` de volta pisaria numa trava criada nesse meio tempo. O resultado é "travado" com
//! os dados de quem estava lá. Se a devolução ou a criação da nossa falha, o erro é tipado e o
//! arquivo renomeado fica de sobra (`.antiga`, apagado pela limpeza de órfãos depois de um
//! dia), nunca é engolido.
//!
//! **Janela que resta:** entre o `rename` e a devolução (alguns milissegundos), o `.trava`
//! não existe. Uma terceira sessão que criar o dela nesse intervalo vence (é a regra "sem
//! `.trava`, qualquer um cria"), e a sessão cuja trava foi devolvida, ou não foi, recebe
//! [`Erro::TravaPerdida`] na próxima conferência. Para a sessão dona não perceber um
//! `.trava` ausente por esse instante, a conferência tenta de novo algumas vezes antes de
//! declarar a trava perdida.
//!
//! # Sinal de vida
//!
//! O dono renova o sinal de vida a cada minuto **sem trocar o arquivo**: abre o `.trava`
//! existente com escrita, lê e confere o `id_sessao`, atualiza a data de modificação no
//! próprio descritor (`set_modified`) e confere de novo. Se o `.trava` sumiu ou é de outra
//! sessão, é [`Erro::TravaPerdida`]: a sessão antiga nunca recoloca a própria trava por cima
//! de quem assumiu. A **idade do sinal é só a data de modificação do arquivo**; o JSON não
//! guarda hora de último sinal (só `aberto_em`).
//!
//! A hora gravada na renovação e a hora com que a idade é medida vêm do mesmo relógio, o do
//! **servidor de arquivos**: a data de modificação de um arquivo-sonda recém-criado na pasta
//! (e apagado em seguida), de modo que relógios diferentes entre as máquinas não contam. Se a
//! sonda falhar (pasta só de leitura), usa-se o relógio local e a idade vem marcada como
//! aproximada ([`IdadeDoSinal::aproximada`]).

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use modelo::Uuid;
use serde::{Deserialize, Serialize};

use crate::ambiente::Relogio;
use crate::data::DataHora;
use crate::disco::{self, Espera, IDADE_DE_TEMPORARIO_ORFAO};
use crate::documento::Configuracao;
use crate::erro::{Erro, Operacao};

/// Quantas vezes, além da primeira, o teste de vida repete um bloqueio ocupado antes de
/// concluir que o dono vive, e quanto espera entre elas.
const REPETICOES_DO_TESTE_DE_VIDA: u32 = 2;
const ESPERA_DO_TESTE_DE_VIDA: Duration = Duration::from_millis(25);
/// Conferências da trava que não acham o `.trava` esperam estas vezes (e por este tempo) antes
/// de declarar a trava perdida (ver "Janela que resta" no módulo).
const REPETICOES_DA_CONFERENCIA: u32 = 2;
const ESPERA_DA_CONFERENCIA: Duration = Duration::from_millis(50);

/// O conteúdo do arquivo de trava.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DadosTrava {
    pub usuario: String,
    pub maquina: String,
    pub pid: u32,
    /// Identificador da sessão: novo a cada abertura. O arquivo de vida da sessão é
    /// `<arquivo>.trava.viva.<id_sessao>`.
    pub id_sessao: Uuid,
    pub aberto_em: DataHora,
}

/// O processo dono da trava ainda vive?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vida {
    /// O arquivo de vida do dono tem o bloqueio seguro por alguém: o dono vive.
    Viva,
    /// O arquivo de vida existe e o bloqueio estava livre: o processo dono morreu (só vale na
    /// mesma máquina e em sistema de arquivos com bloqueio confiável).
    Morta,
    /// Não dá para saber: a trava não tem dados legíveis, o arquivo de vida do dono não existe
    /// (dono que não conseguiu bloquear, ou que acabou de escrever a trava), o sistema de
    /// arquivos não suporta bloqueio ou a consulta falhou. Cai-se para o sinal de vida por
    /// tempo, e nunca se assume sozinho.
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
    /// Os dados de quem está com o projeto; `None` se a trava estiver vazia ou ilegível (por
    /// exemplo, uma sessão no meio da criação).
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
    /// O projeto abriu, mas estes recursos (`<hash>.<extensao>`) estão **corrompidos** no
    /// arquivo (o conteúdo não tem o hash do nome, ou a leitura da entrada falhou). São
    /// distintos dos ausentes: o conteúdo estragado não foi carregado e **não será
    /// regravado** (a próxima gravação deixa de levá-los; o arquivo original continua como
    /// está até lá). O resto do projeto está inteiro.
    RecursosCorrompidos { nomes: Vec<String> },
    /// O arquivo do projeto não existia mais ao gravar (apagado ou movido por fora desde que
    /// foi aberto): a gravação o recriou.
    ArquivoRecriado { caminho: PathBuf },
}

/// Caminho do arquivo de trava de um projeto: `<arquivo>.trava`.
pub fn caminho_da_trava(projeto: &Path) -> PathBuf {
    com_sufixo(projeto, ".trava")
}

/// Caminho do arquivo de vida da sessão `id_sessao` de uma trava:
/// `<arquivo>.trava.viva.<id_sessao>`.
pub(crate) fn caminho_da_vida(trava: &Path, id_sessao: Uuid) -> PathBuf {
    com_sufixo(trava, &format!(".viva.{}", id_sessao.hyphenated()))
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

/// O arquivo de vida desta sessão, com o bloqueio exclusivo. Ao ser descartado com `apagar`,
/// o arquivo some **enquanto o bloqueio ainda é nosso** (o descritor só fecha depois).
#[derive(Debug)]
struct ArquivoDeVida {
    caminho: PathBuf,
    /// O descritor com o bloqueio; `None` se o sistema de arquivos não suporta bloqueio (e
    /// então o arquivo nem existe).
    bloqueio: Option<File>,
    /// Apagar o arquivo ao descartar. Só o dono o apaga, e só quando nada mais o cita.
    apagar: bool,
    relogio: Arc<dyn Relogio>,
    orcamento: Duration,
}

impl ArquivoDeVida {
    /// Cria o arquivo de vida da sessão (nome novo: `create_new`) e toma o bloqueio. Sem
    /// suporte a bloqueio, o arquivo não fica e vem o [`Aviso::BloqueioNaoSuportado`].
    fn criar(
        trava: &Path,
        id_sessao: Uuid,
        cfg: &Configuracao,
    ) -> Result<(Self, Option<Aviso>), Erro> {
        let caminho = caminho_da_vida(trava, id_sessao);
        let espera = cfg.espera();
        let arquivo = disco::com_tentativas(espera, || {
            OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(&caminho)
        })
        .map_err(|e| Erro::io(Operacao::Criar, &caminho, e))?;
        let mut vida = ArquivoDeVida {
            caminho,
            bloqueio: None,
            apagar: false,
            relogio: Arc::clone(&cfg.relogio),
            orcamento: cfg.tempo_de_novas_tentativas,
        };
        if tentar_bloqueio(&arquivo, espera) == Classe::Obtido {
            vida.bloqueio = Some(arquivo);
            vida.apagar = true;
            return Ok((vida, None));
        }
        // Sem bloqueio (não suportado; um nome novo não pode estar ocupado): o arquivo não
        // diria nada a ninguém.
        drop(arquivo);
        disco::remover_sem_erro(vida.espera(), &vida.caminho);
        let aviso = Aviso::BloqueioNaoSuportado {
            caminho: vida.caminho.clone(),
        };
        Ok((vida, Some(aviso)))
    }

    fn espera(&self) -> Espera<'_> {
        Espera::nova(self.relogio.as_ref(), self.orcamento)
    }

    /// Apaga o arquivo agora (se for para apagar) e solta o bloqueio.
    fn descartar(&mut self) {
        if self.apagar {
            self.apagar = false;
            disco::remover_sem_erro(self.espera(), &self.caminho);
        }
        self.bloqueio = None;
    }
}

impl Drop for ArquivoDeVida {
    fn drop(&mut self) {
        self.descartar();
    }
}

/// A trava desta sessão. Enquanto existir, segura o bloqueio do arquivo de vida da sessão. Ao
/// ser descartada, apaga `.trava` e o arquivo de vida se a trava ainda for desta sessão
/// (melhor esforço).
#[derive(Debug)]
pub(crate) struct Trava {
    caminho: PathBuf,
    vida: ArquivoDeVida,
    dados: DadosTrava,
    relogio: Arc<dyn Relogio>,
    orcamento: Duration,
    /// Já solta ou perdida: o `Drop` não mexe em nada.
    liberada: bool,
}

/// Resultado de tomar a trava de outra sessão.
enum Tomada {
    Ganhou(Trava),
    /// Outra sessão ficou com a trava (com os dados dela) ou, `None`, a trava sumiu no meio
    /// (quem chamou decide).
    Perdeu(Option<TravaAlheia>),
}

impl Trava {
    /// Tenta obter a trava. Primeiro o arquivo de vida da sessão (criado e bloqueado), depois
    /// `create_new` de `.trava`. Se `.trava` já existe: sendo da mesma máquina, com dados
    /// legíveis e com a vida do dono comprovadamente morta, assume e devolve um aviso; senão
    /// devolve os dados de quem tem.
    pub(crate) fn obter(
        caminho: &Path,
        id_sessao: Uuid,
        cfg: &Configuracao,
    ) -> Result<Obtencao, Erro> {
        // Voltas extras só quando a trava some ou muda no meio da consulta.
        for _ in 0..3 {
            if let Some(obtencao) = Self::tentar_obter(caminho, id_sessao, cfg)? {
                return Ok(obtencao);
            }
        }
        Err(Erro::TravaMudou)
    }

    fn tentar_obter(
        caminho: &Path,
        id_sessao: Uuid,
        cfg: &Configuracao,
    ) -> Result<Option<Obtencao>, Erro> {
        // Se algo falhar daqui em diante, `vida` apaga o arquivo que esta tentativa criou.
        let (vida, aviso) = ArquivoDeVida::criar(caminho, id_sessao, cfg)?;
        let mut avisos: Vec<Aviso> = aviso.into_iter().collect();
        if let Some(dados) = criar_arquivo(caminho, id_sessao, cfg)? {
            return Ok(Some(Obtencao::Obtida(
                Trava::nova(caminho, vida, dados, cfg),
                avisos,
            )));
        }
        // `.trava` já existe.
        let Some(alheia) = examinar(caminho, cfg)? else {
            // Sumiu entre a criação e a consulta: outra volta.
            return Ok(None);
        };
        let automatica = alheia.vida == Vida::Morta
            && alheia
                .dados
                .as_ref()
                .is_some_and(|d| cfg.identidade.mesma_maquina(&d.maquina));
        if !automatica {
            return Ok(Some(Obtencao::Alheia(alheia)));
        }
        let anterior = alheia.dados.clone().expect("conferido acima");
        Ok(
            match tomar(caminho, vida, Some(anterior.id_sessao), id_sessao, cfg)? {
                Tomada::Ganhou(trava) => {
                    avisos.push(Aviso::TravaAbandonadaAssumida { anterior });
                    Some(Obtencao::Obtida(trava, avisos))
                }
                Tomada::Perdeu(Some(alheia)) => Some(Obtencao::Alheia(alheia)),
                Tomada::Perdeu(None) => None,
            },
        )
    }

    /// Assume a trava de outra sessão, por pedido explícito do usuário. Recusa
    /// ([`Erro::TravaMudou`]) se a trava não for mais a que foi mostrada (outro
    /// `id_sessao`). Se outra sessão assumir antes, devolve [`Obtencao::Alheia`] com os dados
    /// dela.
    pub(crate) fn assumir(
        caminho: &Path,
        mostrada: &TravaAlheia,
        id_sessao: Uuid,
        cfg: &Configuracao,
    ) -> Result<Obtencao, Erro> {
        let esperado = mostrada.dados.as_ref().map(|d| d.id_sessao);
        let atual = ler_trava(caminho, cfg.espera())?.ok_or(Erro::TravaMudou)?;
        if atual.dados.as_ref().map(|d| d.id_sessao) != esperado {
            return Err(Erro::TravaMudou);
        }
        // O nosso arquivo de vida já nasce bloqueado, antes de a nossa trava existir: o dono
        // anterior, vivo, tem o dele; não há disputa por um arquivo comum.
        let (vida, aviso) = ArquivoDeVida::criar(caminho, id_sessao, cfg)?;
        Ok(match tomar(caminho, vida, esperado, id_sessao, cfg)? {
            Tomada::Ganhou(t) => Obtencao::Obtida(t, aviso.into_iter().collect()),
            Tomada::Perdeu(Some(a)) => Obtencao::Alheia(a),
            Tomada::Perdeu(None) => return Err(Erro::TravaMudou),
        })
    }

    fn nova(caminho: &Path, vida: ArquivoDeVida, dados: DadosTrava, cfg: &Configuracao) -> Trava {
        Trava {
            caminho: caminho.to_owned(),
            vida,
            dados,
            relogio: Arc::clone(&cfg.relogio),
            orcamento: cfg.tempo_de_novas_tentativas,
            liberada: false,
        }
    }

    fn espera(&self) -> Espera<'_> {
        Espera::nova(self.relogio.as_ref(), self.orcamento)
    }

    pub(crate) fn dados(&self) -> &DadosTrava {
        &self.dados
    }

    /// Confere, relendo do disco, que a trava ainda é desta sessão. Um `.trava` que não é
    /// achado é procurado de novo algumas vezes (a devolução de uma trava tomada por engano
    /// leva alguns milissegundos: ver o módulo) antes de se declarar a trava perdida.
    pub(crate) fn conferir(&self) -> Result<(), Erro> {
        let mut tentativa = 0;
        loop {
            match ler_dados(&self.caminho, self.espera()) {
                Ok(Some(d)) if d.id_sessao == self.dados.id_sessao => return Ok(()),
                Ok(dono) => return Err(Erro::TravaPerdida { dono }),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    if tentativa >= REPETICOES_DA_CONFERENCIA {
                        return Err(Erro::TravaPerdida { dono: None });
                    }
                    tentativa += 1;
                    self.relogio.dormir(ESPERA_DA_CONFERENCIA);
                }
                Err(e) => return Err(Erro::io(Operacao::Ler, &self.caminho, e)),
            }
        }
    }

    /// Atualiza o sinal de vida **sem trocar o arquivo**: abre o `.trava` existente com
    /// escrita, lê e confere o `id_sessao`, atualiza a data de modificação no próprio
    /// descritor com a hora do servidor de arquivos e confere de novo. Recusa com
    /// [`Erro::TravaPerdida`] se o `.trava` sumiu ou é de outra sessão.
    pub(crate) fn renovar(&mut self) -> Result<(), Erro> {
        let espera = self.espera();
        let aberto = disco::com_tentativas(espera, || {
            OpenOptions::new()
                .read(true)
                .write(true)
                .open(&self.caminho)
        });
        let mut arquivo = match aberto {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(Erro::TravaPerdida { dono: None });
            }
            Err(e) => return Err(Erro::io(Operacao::Ler, &self.caminho, e)),
        };
        let mut bytes = Vec::new();
        (&mut arquivo)
            .take(1 << 20)
            .read_to_end(&mut bytes)
            .map_err(|e| Erro::io(Operacao::Ler, &self.caminho, e))?;
        match serde_json::from_slice::<DadosTrava>(&bytes) {
            Ok(d) if d.id_sessao == self.dados.id_sessao => {}
            Ok(d) => return Err(Erro::TravaPerdida { dono: Some(d) }),
            Err(_) => return Err(Erro::TravaPerdida { dono: None }),
        }
        let hora =
            sonda_do_servidor(&self.caminho, espera).unwrap_or_else(|_| self.relogio.agora());
        arquivo
            .set_modified(hora)
            .map_err(|e| Erro::io(Operacao::Gravar, &self.caminho, e))?;
        drop(arquivo);
        // Entre a leitura e a atualização outra sessão pode ter assumido: o descritor
        // seguiria o arquivo renomeado, e a renovação pareceria ter dado certo.
        self.conferir()
    }

    /// Marca a trava como perdida: apaga o arquivo de vida desta sessão (nada mais o cita) e
    /// solta o bloqueio, sem mexer no `.trava`, que agora é de outra sessão.
    pub(crate) fn perdida(&mut self) {
        self.liberada = true;
        self.vida.apagar = true;
        self.vida.descartar();
    }

    /// Solta a trava: apaga `.trava` e o arquivo de vida se ainda for desta sessão.
    pub(crate) fn soltar(mut self) {
        self.soltar_agora();
    }

    fn soltar_agora(&mut self) {
        if self.liberada {
            return;
        }
        self.liberada = true;
        // O arquivo de vida só é apagado depois do `.trava`, e enquanto o bloqueio ainda é
        // nosso. Se o `.trava` não puder ser apagado, o arquivo de vida fica: sem bloqueio (o
        // processo termina) ele prova que o dono morreu, e a próxima abertura na mesma máquina
        // assume sozinha em vez de ficar sem prova alguma.
        self.vida.apagar = match self.conferir() {
            Ok(()) => disco::remover(self.espera(), &self.caminho).is_ok(),
            // Perdida: nada mais cita o nosso arquivo de vida.
            Err(Erro::TravaPerdida { .. }) => true,
            // Erro passageiro ao conferir: não se sabe de quem é o `.trava`; nada é apagado.
            Err(_) => false,
        };
        self.vida.descartar();
    }
}

impl Drop for Trava {
    fn drop(&mut self) {
        self.soltar_agora();
    }
}

/// Toma a trava existente: renomeia para um nome único, confere que o que saiu era a trava
/// esperada, cria a nossa, relê e confirma. Nunca apaga a trava de outro para criar a nossa
/// em seguida (ver "Assumir" no módulo).
fn tomar(
    caminho: &Path,
    vida: ArquivoDeVida,
    esperado: Option<Uuid>,
    id_sessao: Uuid,
    cfg: &Configuracao,
) -> Result<Tomada, Erro> {
    tomar_com_gancho(caminho, vida, esperado, id_sessao, cfg, &|| {})
}

/// [`tomar`], com `entre` chamado entre a conferência de quem está no lugar e o `rename` (os
/// testes mexem na trava nesse ponto).
fn tomar_com_gancho(
    caminho: &Path,
    vida: ArquivoDeVida,
    esperado: Option<Uuid>,
    id_sessao: Uuid,
    cfg: &Configuracao,
    entre: &dyn Fn(),
) -> Result<Tomada, Erro> {
    let espera = cfg.espera();
    // Só se renomeia a trava que se espera: se já é outra, não se mexe nela (e não se abre a
    // janela sem `.trava` à toa). O que sobra, a troca entre esta leitura e o `rename`, é
    // conferido de novo logo abaixo.
    match ler_dados(caminho, espera) {
        Ok(dados) if dados.as_ref().map(|d| d.id_sessao) != esperado => {
            return perdeu(caminho, vida, cfg);
        }
        Ok(_) => {}
        // Ausente: nada a tirar do lugar, a nossa se cria abaixo.
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(Erro::io(Operacao::Ler, caminho, e)),
    }
    entre();
    let antiga = com_sufixo(caminho, &format!(".{}.antiga", Uuid::new_v4().simple()));
    let renomeada = match disco::renomear(espera, caminho, &antiga) {
        Ok(()) => true,
        // Outra sessão levou antes de nós (ou o dono largou agora).
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => return Err(Erro::io(Operacao::Renomear, caminho, e)),
    };
    if renomeada {
        // O que saiu precisa ser o que esperávamos: entre a consulta e o `rename` outra
        // sessão pode ter assumido, e então levamos a trava nova dela. Devolve-se.
        let saiu = match ler_dados(&antiga, espera) {
            Ok(dados) => dados,
            Err(e) => {
                devolver(espera, &antiga, caminho)?;
                return Err(Erro::io(Operacao::Ler, &antiga, e));
            }
        };
        if saiu.map(|d| d.id_sessao) != esperado {
            devolver(espera, &antiga, caminho)?;
            return perdeu(caminho, vida, cfg);
        }
    }
    let criada = match criar_arquivo(caminho, id_sessao, cfg) {
        Ok(criada) => criada,
        Err(e) => {
            if renomeada {
                // Falhou de verdade: devolve a trava que tirou do lugar. Se a devolução
                // também falhar, o erro dela é o que importa (a trava se perdeu) e o arquivo
                // renomeado fica de sobra.
                devolver(espera, &antiga, caminho)?;
            }
            return Err(e);
        }
    };
    let Some(dados) = criada else {
        // Outra sessão criou a dela antes: ela fica com a trava. O que tiramos do lugar era a
        // esperada, e não se devolve.
        if renomeada {
            disco::remover_sem_erro(espera, &antiga);
        }
        return perdeu(caminho, vida, cfg);
    };
    if renomeada {
        disco::remover_sem_erro(espera, &antiga);
    }
    // Relê e confirma: se outra sessão sobrescreveu a nossa, perdemos.
    match ler_dados(caminho, espera) {
        Ok(Some(d)) if d.id_sessao == id_sessao => {
            Ok(Tomada::Ganhou(Trava::nova(caminho, vida, dados, cfg)))
        }
        Ok(_) => perdeu(caminho, vida, cfg),
        Err(e) if e.kind() == io::ErrorKind::NotFound => perdeu(caminho, vida, cfg),
        Err(e) => Err(Erro::io(Operacao::Ler, caminho, e)),
    }
}

/// Perdemos a disputa: o nosso arquivo de vida some (nenhum `.trava` o cita) e o resultado traz
/// os dados de quem ficou.
fn perdeu(caminho: &Path, vida: ArquivoDeVida, cfg: &Configuracao) -> Result<Tomada, Erro> {
    drop(vida);
    Ok(Tomada::Perdeu(examinar(caminho, cfg)?))
}

/// O que aconteceu ao devolver uma trava tirada do lugar.
#[derive(Debug, PartialEq, Eq)]
enum Devolucao {
    Devolvida,
    /// Outra sessão já criou o `.trava` dela: a devolvida seria sobrescrita, então se descarta.
    Ocupado,
}

/// Devolve ao `.trava` a trava renomeada para `antiga`: `create_new` com o conteúdo, que só
/// vale se `.trava` não existir (nunca sobrescreve). O arquivo renomeado só é apagado se a
/// devolução termina; com erro ele fica, e o erro é do chamador.
fn devolver(espera: Espera<'_>, antiga: &Path, caminho: &Path) -> Result<Devolucao, Erro> {
    let bytes = disco::com_tentativas(espera, || fs::read(antiga))
        .map_err(|e| Erro::io(Operacao::Ler, antiga, e))?;
    let mut arquivo = match OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(caminho)
    {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            disco::remover_sem_erro(espera, antiga);
            return Ok(Devolucao::Ocupado);
        }
        Err(e) => return Err(Erro::io(Operacao::Criar, caminho, e)),
    };
    let escrito = arquivo.write_all(&bytes).and_then(|()| arquivo.sync_all());
    drop(arquivo);
    if let Err(e) = escrito {
        // O arquivo pela metade era nosso (o `create_new` deu certo).
        disco::remover_sem_erro(espera, caminho);
        return Err(Erro::io(Operacao::Gravar, caminho, e));
    }
    disco::remover_sem_erro(espera, antiga);
    Ok(Devolucao::Devolvida)
}

/// Cria `.trava` com `create_new`: escreve, sincroniza com o disco e fecha. `None` se já
/// existe.
fn criar_arquivo(
    caminho: &Path,
    id_sessao: Uuid,
    cfg: &Configuracao,
) -> Result<Option<DadosTrava>, Erro> {
    let dados = DadosTrava {
        usuario: cfg.identidade.usuario.clone(),
        maquina: cfg.identidade.maquina.clone(),
        pid: cfg.identidade.pid,
        id_sessao,
        aberto_em: DataHora::de_system_time(cfg.relogio.agora()),
    };
    match escrever_arquivo(caminho, &dados) {
        Ok(()) => Ok(Some(dados)),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(None),
        Err(e) => {
            // O arquivo pode ter ficado pela metade: era nosso (o `create_new` deu certo).
            disco::remover_sem_erro(cfg.espera(), caminho);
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
        // Melhor esforço: o erro que importa é o da escrita.
        let _ = fs::remove_file(caminho);
    }
    resultado
}

/// O que se obteve de um arquivo de vida de projeto sem arquivo.
pub(crate) enum Bloqueio {
    Obtido {
        arquivo: File,
        /// O arquivo não existia (foi criado agora).
        nova: bool,
    },
    Ocupado,
    Indisponivel,
}

/// Tenta o bloqueio exclusivo de um arquivo de vida **compartilhado** (o do projeto ainda sem
/// arquivo, que várias janelas podem disputar), criando-o se não existir.
///
/// Como o dono apaga esse arquivo ao fechar, o bloqueio só vale se depois de obtido o caminho
/// ainda aponta para o mesmo arquivo: senão se teria o bloqueio de um arquivo sem nome, que
/// ninguém vê. Se o arquivo mudou no meio, tenta de novo.
pub(crate) fn bloquear_viva(espera: Espera<'_>, caminho: &Path) -> Result<Bloqueio, Erro> {
    for _ in 0..3 {
        let aberto = disco::com_tentativas(espera, || {
            match OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(caminho)
            {
                Ok(f) => Ok((f, true)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => OpenOptions::new()
                    .read(true)
                    .open(caminho)
                    .map(|f| (f, false)),
                Err(e) => Err(e),
            }
        });
        let (arquivo, nova) = match aberto {
            Ok(par) => par,
            // O dono largou entre o `create_new` e a abertura.
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(Erro::io(Operacao::Criar, caminho, e)),
        };
        match tentar_bloqueio(&arquivo, espera) {
            Classe::Obtido if mesmo_arquivo_no_caminho(&arquivo, caminho) => {
                return Ok(Bloqueio::Obtido { arquivo, nova });
            }
            // Obtido sobre um arquivo que já foi apagado ou trocado: outra volta.
            Classe::Obtido => {}
            Classe::Ocupado => return Ok(Bloqueio::Ocupado),
            Classe::Indisponivel => {
                if nova {
                    drop(arquivo);
                    disco::remover_sem_erro(espera, caminho);
                }
                return Ok(Bloqueio::Indisponivel);
            }
        }
    }
    Ok(Bloqueio::Indisponivel)
}

/// Se `caminho` ainda é o arquivo que `arquivo` tem aberto. No Unix compara o número do
/// arquivo; no Windows um arquivo apagado com o descritor aberto fica em exclusão pendente e
/// `metadata` já falha. (A biblioteca padrão não tem o índice do arquivo no Windows.)
fn mesmo_arquivo_no_caminho(arquivo: &File, caminho: &Path) -> bool {
    let Ok(no_caminho) = fs::metadata(caminho) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        arquivo
            .metadata()
            .is_ok_and(|a| a.ino() == no_caminho.ino() && a.dev() == no_caminho.dev())
    }
    #[cfg(not(unix))]
    {
        let _ = (arquivo, no_caminho);
        true
    }
}

/// Só consulta um arquivo de vida, sem criar nada: `None` se o arquivo não existe (ninguém
/// segura). Conseguindo o bloqueio, solta em seguida ([`Vida::Morta`]). Um bloqueio ocupado é
/// tentado de novo algumas vezes antes de valer como [`Vida::Viva`]: quem também está
/// testando segura o bloqueio por um instante.
pub(crate) fn consultar_vida(espera: Espera<'_>, caminho: &Path) -> Result<Option<Vida>, Erro> {
    let arquivo = match disco::com_tentativas(espera, || File::open(caminho)) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Erro::io(Operacao::Ler, caminho, e)),
    };
    for tentativa in 0..=REPETICOES_DO_TESTE_DE_VIDA {
        match tentar_bloqueio(&arquivo, espera) {
            // Fechar o descritor ao sair solta o bloqueio.
            Classe::Obtido => return Ok(Some(Vida::Morta)),
            Classe::Indisponivel => return Ok(Some(Vida::Desconhecida)),
            Classe::Ocupado if tentativa < REPETICOES_DO_TESTE_DE_VIDA => {
                espera.relogio.dormir(ESPERA_DO_TESTE_DE_VIDA);
            }
            Classe::Ocupado => {}
        }
    }
    Ok(Some(Vida::Viva))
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

/// `try_lock` com novas tentativas para erro passageiro (acesso negado por um instante).
fn tentar_bloqueio(arquivo: &File, espera: Espera<'_>) -> Classe {
    let resultado = disco::com_tentativas(espera, || match arquivo.try_lock() {
        Err(TryLockError::Error(e)) => Err(e),
        outro => Ok(classificar(outro)),
    });
    resultado.unwrap_or(Classe::Indisponivel)
}

/// Lê os dados da trava. `Ok(None)` se o arquivo existe mas está vazio ou ilegível. Repete
/// em acesso negado passageiro.
fn ler_dados(caminho: &Path, espera: Espera<'_>) -> io::Result<Option<DadosTrava>> {
    let bytes = disco::com_tentativas(espera, || {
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

fn ler_trava(caminho: &Path, espera: Espera<'_>) -> Result<Option<Lida>, Erro> {
    let dados = match ler_dados(caminho, espera) {
        Ok(d) => d,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Erro::io(Operacao::Ler, caminho, e)),
    };
    let modificada = fs::metadata(caminho).and_then(|m| m.modified()).ok();
    Ok(Some(Lida { dados, modificada }))
}

/// A vida do dono da trava de `dados`: pelo arquivo de vida da sessão dele. Sem dados, sem
/// arquivo ou com erro na consulta, desconhecida.
fn vida_do_dono(trava: &Path, dados: Option<&DadosTrava>, espera: Espera<'_>) -> Vida {
    let Some(dados) = dados else {
        return Vida::Desconhecida;
    };
    match consultar_vida(espera, &caminho_da_vida(trava, dados.id_sessao)) {
        Ok(Some(vida)) => vida,
        Ok(None) | Err(_) => Vida::Desconhecida,
    }
}

/// Consulta uma trava existente. `None` se o arquivo não existe.
fn examinar(caminho: &Path, cfg: &Configuracao) -> Result<Option<TravaAlheia>, Erro> {
    let espera = cfg.espera();
    let Some(lida) = ler_trava(caminho, espera)? else {
        return Ok(None);
    };
    let vida = vida_do_dono(caminho, lida.dados.as_ref(), espera);
    let sonda = sonda_do_servidor(caminho, espera);
    let idade = calcular_idade(lida.modificada, cfg.relogio.agora(), sonda);
    Ok(Some(TravaAlheia {
        caminho: caminho.to_owned(),
        dados: lida.dados,
        vida,
        idade_do_sinal: idade,
        provavelmente_abandonada: idade.is_some_and(|i| i.duracao > cfg.limite_abandono),
    }))
}

/// A hora do servidor de arquivos agora: a data de modificação de um arquivo vazio recém
/// criado na pasta da trava, apagado em seguida.
fn sonda_do_servidor(trava: &Path, espera: Espera<'_>) -> io::Result<SystemTime> {
    let sonda = com_sufixo(trava, &format!(".{}.sonda", Uuid::new_v4().simple()));
    let arquivo = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&sonda)?;
    let hora = arquivo.metadata().and_then(|m| m.modified());
    drop(arquivo);
    disco::remover_sem_erro(espera, &sonda);
    hora
}

/// Idade do sinal de vida. Com a hora do servidor (`sonda`) e a data de modificação da
/// trava, é a diferença entre as duas, sem relógio local no meio. Sem a sonda, cai para o
/// relógio local (`agora_local`) e a idade sai marcada como aproximada. Sem data de
/// modificação não há o que medir.
fn calcular_idade(
    modificada: Option<SystemTime>,
    agora_local: SystemTime,
    sonda: io::Result<SystemTime>,
) -> Option<IdadeDoSinal> {
    let modificada = modificada?;
    Some(match sonda {
        Ok(s) => IdadeDoSinal {
            duracao: s.duration_since(modificada).unwrap_or(Duration::ZERO),
            aproximada: false,
        },
        Err(_) => IdadeDoSinal {
            duracao: agora_local
                .duration_since(modificada)
                .unwrap_or(Duration::ZERO),
            aproximada: true,
        },
    })
}

// ----------------------------------------------------------------------------------
// Limpeza de órfãos.
// ----------------------------------------------------------------------------------

/// Se `nome` é o de um arquivo de vida de trava do projeto `base`:
/// `<base>.trava.viva.<uuid>`.
pub(crate) fn e_vida_de_trava(base: &str, nome: &str) -> bool {
    nome.strip_prefix(base)
        .and_then(|resto| resto.strip_prefix(".trava.viva."))
        .is_some_and(|id| id.len() == 36 && Uuid::parse_str(id).is_ok())
}

/// Apaga em `pasta` os arquivos de vida largados que `e_vida` reconhece: com mais de um dia
/// ([`IDADE_DE_TEMPORARIO_ORFAO`]) **e** com o bloqueio obtido agora (ninguém o segura: o
/// dono morreu). O arquivo é apagado enquanto o bloqueio é nosso. Um arquivo de vida de sessão
/// viva, mesmo com mais de um dia, tem o bloqueio ocupado e fica. Melhor esforço. Devolve
/// quantos apagou.
pub(crate) fn limpar_vidas_mortas(
    espera: Espera<'_>,
    pasta: &Path,
    e_vida: impl Fn(&str) -> bool,
    agora: SystemTime,
) -> usize {
    let Ok(entradas) = fs::read_dir(pasta) else {
        return 0;
    };
    let mut apagados = 0;
    for entrada in entradas.flatten() {
        let nome = entrada.file_name();
        let Some(nome) = nome.to_str() else { continue };
        if !e_vida(nome) {
            continue;
        }
        let caminho = entrada.path();
        let velho = fs::symlink_metadata(&caminho)
            .ok()
            .filter(|m| m.is_file())
            .and_then(|m| m.modified().ok())
            .and_then(|m| agora.duration_since(m).ok())
            .is_some_and(|idade| idade >= IDADE_DE_TEMPORARIO_ORFAO);
        if !velho {
            continue;
        }
        let Ok(arquivo) = File::open(&caminho) else {
            continue;
        };
        if tentar_bloqueio(&arquivo, espera) == Classe::Obtido
            && disco::remover(espera, &caminho).is_ok()
        {
            apagados += 1;
        }
    }
    apagados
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
        let idade = calcular_idade(Some(em(1000)), em(1000 + 3600 + 400), Ok(em(1400)));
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
        let idade = calcular_idade(Some(em(1000)), em(1500), falha());
        assert_eq!(
            idade,
            Some(IdadeDoSinal {
                duracao: Duration::from_secs(500),
                aproximada: true
            })
        );
        // Nada para medir.
        assert_eq!(calcular_idade(None, em(1500), falha()), None);
        // Relógio local atrasado: zero, nunca negativo.
        let idade = calcular_idade(Some(em(2000)), em(1500), falha()).unwrap();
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
    fn nome_do_arquivo_de_vida_sai_do_id_da_sessao() {
        let id = Uuid::from_u128(0xAB);
        let vida = caminho_da_vida(Path::new("/x/obra.axarq.trava"), id);
        assert_eq!(
            vida,
            Path::new("/x/obra.axarq.trava.viva.00000000-0000-0000-0000-0000000000ab")
        );
        let nome = vida.file_name().unwrap().to_str().unwrap();
        assert!(e_vida_de_trava("obra.axarq", nome));
        assert!(!e_vida_de_trava("outra.axarq", nome));
        assert!(!e_vida_de_trava("obra.axarq", "obra.axarq.trava.viva"));
        assert!(!e_vida_de_trava(
            "obra.axarq",
            "obra.axarq.trava.viva.curto"
        ));
        assert!(!e_vida_de_trava("obra.axarq", "obra.axarq.trava"));
    }

    // ------------------------------------------------------------------
    // Tomar a trava (achado 6): sem `hard_link`, nada engolido.
    // ------------------------------------------------------------------

    use crate::ambiente::Identidade;

    fn cfg() -> Configuracao {
        let mut c = Configuracao::padrao();
        c.identidade = Identidade {
            usuario: "ana".into(),
            maquina: "oficina".into(),
            pid: 1,
        };
        c
    }

    fn pasta() -> PathBuf {
        let p = std::env::temp_dir().join(format!("arquivo-trava-{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn dados(id: u128) -> DadosTrava {
        DadosTrava {
            usuario: format!("sessao{id}"),
            maquina: "balcao".into(),
            pid: 9,
            id_sessao: Uuid::from_u128(id),
            aberto_em: DataHora::de_segundos(1_796_000_000),
        }
    }

    fn escrever(caminho: &Path, d: &DadosTrava) {
        escrever_arquivo(caminho, d).unwrap();
    }

    fn nomes(pasta: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(pasta)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn tomar_a_trava_esperada_deixa_so_a_nossa() {
        let dir = pasta();
        let trava = dir.join("obra.axarq.trava");
        escrever(&trava, &dados(1));
        let c = cfg();
        let (vida, _) = ArquivoDeVida::criar(&trava, Uuid::from_u128(9), &c).unwrap();
        match tomar(
            &trava,
            vida,
            Some(Uuid::from_u128(1)),
            Uuid::from_u128(9),
            &c,
        )
        .unwrap()
        {
            Tomada::Ganhou(t) => assert_eq!(t.dados().id_sessao, Uuid::from_u128(9)),
            _ => panic!("deveria ganhar"),
        }
        // (a `Trava` foi solta ao sair do `match`: apagou `.trava` e o arquivo de vida)
        assert_eq!(nomes(&dir), Vec::<String>::new());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn tomar_nao_mexe_na_trava_que_ja_nao_e_a_esperada() {
        let dir = pasta();
        let trava = dir.join("obra.axarq.trava");
        escrever(&trava, &dados(2));
        let antes = fs::read(&trava).unwrap();
        let c = cfg();
        let (vida, _) = ArquivoDeVida::criar(&trava, Uuid::from_u128(9), &c).unwrap();
        // Esperava-se a trava 1 (morta); quando chegamos já era a da sessão 2.
        let Tomada::Perdeu(Some(alheia)) = tomar(
            &trava,
            vida,
            Some(Uuid::from_u128(1)),
            Uuid::from_u128(9),
            &c,
        )
        .unwrap() else {
            panic!("deveria perder")
        };
        assert_eq!(alheia.dados, Some(dados(2)));
        assert_eq!(fs::read(&trava).unwrap(), antes);
        assert_eq!(
            nomes(&dir),
            ["obra.axarq.trava"],
            "nem `.antiga` nem a nossa vida"
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn tomar_devolve_a_trava_levada_por_engano_sem_hard_link() {
        let dir = pasta();
        let trava = dir.join("obra.axarq.trava");
        escrever(&trava, &dados(1));
        let c = cfg();
        let (vida, _) = ArquivoDeVida::criar(&trava, Uuid::from_u128(9), &c).unwrap();
        // Entre a conferência e o `rename`, a sessão 1 largou e a 2 chegou: o `rename` leva
        // a trava da 2, que não era a esperada.
        let t2 = dir.join("obra.axarq.trava");
        let trocar = || {
            fs::remove_file(&t2).unwrap();
            escrever(&t2, &dados(2));
        };
        let Tomada::Perdeu(Some(alheia)) = tomar_com_gancho(
            &trava,
            vida,
            Some(Uuid::from_u128(1)),
            Uuid::from_u128(9),
            &c,
            &trocar,
        )
        .unwrap() else {
            panic!("deveria perder")
        };
        assert_eq!(alheia.dados, Some(dados(2)), "os dados de quem estava lá");
        let no_disco: DadosTrava = serde_json::from_slice(&fs::read(&trava).unwrap()).unwrap();
        assert_eq!(no_disco, dados(2), "a trava da 2 voltou ao lugar");
        assert_eq!(nomes(&dir), ["obra.axarq.trava"]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn devolver_nunca_sobrescreve_uma_trava_criada_no_meio_tempo() {
        let dir = pasta();
        let trava = dir.join("obra.axarq.trava");
        let antiga = dir.join("obra.axarq.trava.0123.antiga");
        let relogio = crate::RelogioSistema;
        let espera = Espera::nova(&relogio, Duration::from_secs(3));
        escrever(&antiga, &dados(1));
        // Sem `.trava`: devolve, com o mesmo conteúdo.
        assert_eq!(
            devolver(espera, &antiga, &trava).unwrap(),
            Devolucao::Devolvida
        );
        let no_disco: DadosTrava = serde_json::from_slice(&fs::read(&trava).unwrap()).unwrap();
        assert_eq!(no_disco, dados(1));
        assert!(!antiga.exists());
        // Com `.trava` de outra sessão no lugar: não toca nela e descarta a levada.
        fs::remove_file(&trava).unwrap();
        escrever(&trava, &dados(3));
        escrever(&antiga, &dados(1));
        assert_eq!(
            devolver(espera, &antiga, &trava).unwrap(),
            Devolucao::Ocupado
        );
        let no_disco: DadosTrava = serde_json::from_slice(&fs::read(&trava).unwrap()).unwrap();
        assert_eq!(no_disco, dados(3));
        assert!(!antiga.exists());
        // Erro de verdade: devolve o erro e mantém o arquivo levado.
        escrever(&antiga, &dados(1));
        let erro = devolver(espera, &antiga, &dir.join("nao/existe/obra.axarq.trava"));
        assert!(matches!(erro, Err(Erro::Io { .. })), "{erro:?}");
        assert!(
            antiga.exists(),
            "o arquivo levado fica de sobra, nunca é perdido"
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn sonda_real_cria_e_apaga_o_arquivo() {
        let dir = pasta();
        let relogio = crate::RelogioSistema;
        let espera = Espera::nova(&relogio, Duration::from_secs(3));
        let hora = sonda_do_servidor(&dir.join("x.trava"), espera).unwrap();
        assert!(hora.elapsed().unwrap_or_default() < Duration::from_secs(60));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "sonda apagada");
        // Pasta que não existe: a sonda falha e a idade cai para o relógio local.
        assert!(sonda_do_servidor(&dir.join("nada/x.trava"), espera).is_err());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn vida_inexistente_e_desconhecida_e_livre_e_morta_e_segura_e_viva() {
        let dir = pasta();
        let relogio = crate::RelogioSistema;
        let espera = Espera::nova(&relogio, Duration::from_secs(3));
        let arquivo = dir.join("v");
        assert_eq!(consultar_vida(espera, &arquivo).unwrap(), None);
        let c = cfg();
        let trava = dir.join("obra.axarq.trava");
        escrever(&trava, &dados(1));
        // Sem arquivo de vida da sessão 1: desconhecida (nunca morta).
        assert_eq!(
            vida_do_dono(&trava, Some(&dados(1)), c.espera()),
            Vida::Desconhecida
        );
        assert_eq!(vida_do_dono(&trava, None, c.espera()), Vida::Desconhecida);
        // Existe e ninguém segura: morta.
        let vida = caminho_da_vida(&trava, Uuid::from_u128(1));
        fs::write(&vida, b"").unwrap();
        assert_eq!(
            vida_do_dono(&trava, Some(&dados(1)), c.espera()),
            Vida::Morta
        );
        // Alguém segura: viva.
        let segura = File::open(&vida).unwrap();
        segura.try_lock().unwrap();
        assert_eq!(
            vida_do_dono(&trava, Some(&dados(1)), c.espera()),
            Vida::Viva
        );
        drop(segura);
        assert_eq!(
            vida_do_dono(&trava, Some(&dados(1)), c.espera()),
            Vida::Morta
        );
        let _ = fs::remove_dir_all(dir);
    }
}
