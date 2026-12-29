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
//! dia), nunca é engolido. Se o que saiu chega vazio (a outra sessão acabou de criar o `.trava`
//! e ainda não escreveu), relê-se algumas vezes antes de decidir; se continua vazio, não se
//! devolve, porque um `.trava` vazio no lugar trava o projeto para todos e não diz de quem é.
//!
//! **Janela que resta:** entre o `rename` e a devolução (alguns milissegundos; até uns 150 se
//! o que saiu estava vazio), o `.trava`
//! não existe. Uma terceira sessão que criar o dela nesse intervalo vence (é a regra "sem
//! `.trava`, qualquer um cria"), e a sessão cuja trava foi devolvida, ou não foi, recebe
//! [`Erro::TravaPerdida`] na próxima conferência. Para a sessão dona não perceber um
//! `.trava` ausente por esse instante, a conferência tenta de novo algumas vezes antes de
//! declarar a trava perdida.
//!
//! **`rename` não é "por caminho" no Windows.** O sistema abre o arquivo de origem e troca o nome
//! pelo descritor. Duas sessões que abrem o `.trava` quase juntas seguram o mesmo arquivo, e as
//! duas trocas dão certo: a segunda leva o arquivo que a primeira já tinha renomeado. A
//! primeira, ao reler o seu `.antiga`, acha **nada** (e, nesse instante, o `.trava` pode nem
//! existir): isso é "outra sessão chegou antes", não erro de disco. Toda leitura que dá "não
//! achado" (o `rename`, o `.antiga`, o `.trava`) vale como disputa perdida ou em andamento: o
//! `.trava` é reexaminado algumas vezes (e o vencedor é sempre o `create_new`), e o resultado
//! é "travado" com o dono de agora ou [`Erro::TravaMudou`]. O laço do `rename` também reconfere
//! o `id_sessao` do `.trava` antes de cada nova tentativa: repetir às cegas levaria a trava de
//! quem acabou de vencer.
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
/// Quem lê o `.trava` e o acha ausente, vazio ou ilegível (a sessão que o devolve ou o cria
/// leva alguns milissegundos entre `create_new` e o fim da escrita) espera estas vezes, por este
/// tempo cada, antes de decidir (ver "Janela que resta" no módulo).
const REPETICOES_DA_CONFERENCIA: u32 = 3;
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
    /// O arquivo foi gravado numa versão **anterior** do formato (`arquivo`) e foi convertido
    /// na memória para a versão deste programa (`programa`). A **primeira gravação** o regrava na
    /// versão nova, e ele deixa de abrir nos programas antigos; o `.bak` guarda o arquivo antigo
    /// só até a **segunda** gravação (revisão do 6A, O1). Quem abre mostra o aviso e sugere uma
    /// cópia do arquivo antes de salvar.
    ArquivoDeVersaoAnterior { arquivo: u32, programa: u32 },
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
    /// achado, ou que está vazio ou ilegível, é lido de novo algumas vezes (a devolução de uma
    /// trava tomada por engano leva alguns milissegundos: ver o módulo) antes de se declarar a
    /// trava perdida. O `id_sessao` de outra sessão vale na hora.
    pub(crate) fn conferir(&self) -> Result<(), Erro> {
        match ler_dados_firme(&self.caminho, self.espera()) {
            Ok(Some(d)) if d.id_sessao == self.dados.id_sessao => Ok(()),
            Ok(dono) => Err(Erro::TravaPerdida { dono }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Err(Erro::TravaPerdida { dono: None }),
            Err(e) => Err(Erro::io(Operacao::Ler, &self.caminho, e)),
        }
    }

    /// Atualiza o sinal de vida **sem trocar o arquivo**: abre o `.trava` existente com
    /// escrita, lê e confere o `id_sessao`, atualiza a data de modificação no próprio
    /// descritor com a hora do servidor de arquivos e confere de novo. Recusa com
    /// [`Erro::TravaPerdida`] se o `.trava` sumiu ou é de outra sessão.
    pub(crate) fn renovar(&mut self) -> Result<(), Erro> {
        let espera = self.espera();
        // `.trava` ausente, vazio ou ilegível por um instante (a devolução de uma trava tomada
        // por engano) tem as mesmas poucas novas tentativas da conferência.
        let mut tentativa = 0;
        let arquivo = loop {
            match self.abrir_e_ler() {
                Ok((arquivo, bytes)) => match serde_json::from_slice::<DadosTrava>(&bytes) {
                    Ok(d) if d.id_sessao == self.dados.id_sessao => break arquivo,
                    Ok(d) => return Err(Erro::TravaPerdida { dono: Some(d) }),
                    Err(_) => {}
                },
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(Erro::io(Operacao::Ler, &self.caminho, e)),
            }
            if tentativa >= REPETICOES_DA_CONFERENCIA {
                return Err(Erro::TravaPerdida { dono: None });
            }
            tentativa += 1;
            self.relogio.dormir(ESPERA_DA_CONFERENCIA);
        };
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

    /// Abre o `.trava` com escrita (com novas tentativas para erro passageiro) e lê o conteúdo.
    fn abrir_e_ler(&self) -> io::Result<(File, Vec<u8>)> {
        let mut arquivo = disco::com_tentativas(self.espera(), || {
            OpenOptions::new()
                .read(true)
                .write(true)
                .open(&self.caminho)
        })?;
        let mut bytes = Vec::new();
        (&mut arquivo).take(1 << 20).read_to_end(&mut bytes)?;
        Ok((arquivo, bytes))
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
        self.vida.apagar = match self.apagar_se_ainda_for_nossa(&|c| fs::remove_file(c)) {
            // Perdida: nada mais cita o nosso arquivo de vida.
            Saida::Apagada | Saida::Perdida => true,
            // Erro ao conferir ou ao apagar: não se sabe de quem é o `.trava`, ou ele ficou.
            Saida::Incerta => false,
        };
        self.vida.descartar();
    }

    /// Apaga o `.trava` se ainda é desta sessão. O `id_sessao` é conferido **antes de cada
    /// tentativa** de apagar: repetir a remoção às cegas, passado um erro passageiro, apagaria a
    /// trava de quem assumiu nesse intervalo.
    fn apagar_se_ainda_for_nossa(&self, remover: &dyn Fn(&Path) -> io::Result<()>) -> Saida {
        let espera = self.espera();
        let mut esperas = espera.esperas();
        loop {
            match self.conferir() {
                Ok(()) => {}
                Err(Erro::TravaPerdida { .. }) => return Saida::Perdida,
                Err(_) => return Saida::Incerta,
            }
            match remover(&self.caminho) {
                Ok(()) => return Saida::Apagada,
                // Sumiu entre a conferência e a remoção: não há mais o que apagar.
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Saida::Apagada,
                Err(e) if disco::erro_passageiro(&e) => match esperas.next() {
                    Some(duracao) => espera.relogio.dormir(duracao),
                    None => return Saida::Incerta,
                },
                Err(_) => return Saida::Incerta,
            }
        }
    }
}

/// O que sobrou da tentativa de soltar a trava.
#[derive(Debug, PartialEq, Eq)]
enum Saida {
    Apagada,
    Perdida,
    Incerta,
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
    tomar_com_ganchos(caminho, vida, esperado, id_sessao, cfg, &Ganchos::default())
}

/// A função de `rename` da trava (`de`, `para`).
type FnRenomear<'a> = dyn Fn(&Path, &Path) -> io::Result<()> + 'a;

/// Pontos em que os testes mexem na tomada (e a falha que injetam no `rename`).
#[derive(Default)]
struct Ganchos<'a> {
    /// Entre a conferência de quem está no lugar e o `rename`.
    antes_do_rename: Option<&'a dyn Fn()>,
    /// Logo depois de um `rename` que deu certo, com o caminho do `.antiga`.
    depois_do_rename: Option<&'a dyn Fn(&Path)>,
    /// Depois de criar a nossa e antes de reler para confirmar.
    depois_de_criar: Option<&'a dyn Fn()>,
    /// Troca o `rename` do sistema.
    renomear: Option<&'a FnRenomear<'a>>,
}

/// O que o laço do `rename` da trava concluiu.
#[derive(Debug, PartialEq, Eq)]
enum Renomeio {
    /// A trava esperada saiu do lugar: está no `.antiga`.
    Feito,
    /// Não há `.trava` (outra sessão levou antes de nós, ou o dono largou agora).
    Ausente,
    /// O `.trava` já não é o esperado: não se mexe nele.
    Mudou,
}

/// `rename` de `.trava` para `antiga` com novas tentativas **para erro passageiro**, num laço
/// próprio: antes de cada nova tentativa relê o `id_sessao` do `.trava` e desiste se já não é o
/// esperado. Repetir às cegas (como o laço genérico de [`disco`]) levaria, passado o instante, a
/// trava de quem acabou de vencer.
fn renomear_a_trava(
    espera: Espera<'_>,
    caminho: &Path,
    antiga: &Path,
    esperado: Option<Uuid>,
    renomear: &FnRenomear<'_>,
) -> Result<Renomeio, Erro> {
    let mut esperas = espera.esperas();
    loop {
        match renomear(caminho, antiga) {
            Ok(()) => return Ok(Renomeio::Feito),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Renomeio::Ausente),
            Err(e) if disco::erro_passageiro(&e) => {
                let Some(duracao) = esperas.next() else {
                    return Err(Erro::io(Operacao::Renomear, caminho, e));
                };
                espera.relogio.dormir(duracao);
                match ler_dados(caminho, espera) {
                    Ok(dados) if dados.as_ref().map(|d| d.id_sessao) != esperado => {
                        return Ok(Renomeio::Mudou);
                    }
                    Ok(_) => {}
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        return Ok(Renomeio::Ausente);
                    }
                    Err(e) => return Err(Erro::io(Operacao::Ler, caminho, e)),
                }
            }
            Err(e) => return Err(Erro::io(Operacao::Renomear, caminho, e)),
        }
    }
}

/// [`tomar`], com os ganchos de teste.
fn tomar_com_ganchos(
    caminho: &Path,
    vida: ArquivoDeVida,
    esperado: Option<Uuid>,
    id_sessao: Uuid,
    cfg: &Configuracao,
    ganchos: &Ganchos<'_>,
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
    if let Some(gancho) = ganchos.antes_do_rename {
        gancho();
    }
    let antiga = com_sufixo(caminho, &format!(".{}.antiga", Uuid::new_v4().simple()));
    let do_sistema = |de: &Path, para: &Path| fs::rename(de, para);
    let renomear = ganchos.renomear.unwrap_or(&do_sistema);
    let renomeada = match renomear_a_trava(espera, caminho, &antiga, esperado, renomear)? {
        Renomeio::Feito => true,
        // Outra sessão levou antes de nós (ou o dono largou agora).
        Renomeio::Ausente => false,
        // Já é outra: nada saiu do lugar, nada a devolver.
        Renomeio::Mudou => return perdeu(caminho, vida, cfg),
    };
    if renomeada {
        if let Some(gancho) = ganchos.depois_do_rename {
            gancho(&antiga);
        }
        // O que saiu precisa ser o que esperávamos: entre a consulta e o `rename` outra
        // sessão pode ter assumido, e então levamos a trava nova dela. Devolve-se.
        let saiu = match ler_o_que_saiu(&antiga, espera, esperado) {
            Ok(dados) => dados,
            // O `rename` deu certo e o `.antiga` não existe: outra sessão levou o mesmo arquivo
            // de novo (no Windows o `rename` troca o nome do arquivo aberto, e o nosso já tinha
            // sido renomeado: ver o módulo). Ela o tem agora e decide; não há o que devolver.
            Err(e) if e.kind() == io::ErrorKind::NotFound => return perdeu(caminho, vida, cfg),
            Err(e) => {
                devolver(espera, &antiga, caminho)?;
                return Err(Erro::io(Operacao::Ler, &antiga, e));
            }
        };
        if saiu.as_ref().map(|d| d.id_sessao) != esperado {
            // Um `.trava` que nunca ficou legível não se devolve: vazio no lugar trava o projeto
            // para todos e não diz de quem é. Quem abrir depois tenta de novo.
            if saiu.is_none() {
                disco::remover_sem_erro(espera, &antiga);
            } else {
                devolver(espera, &antiga, caminho)?;
            }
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
    if let Some(gancho) = ganchos.depois_de_criar {
        gancho();
    }
    // Relê e confirma: se outra sessão sobrescreveu a nossa, perdemos. Uma sessão que levou a
    // nossa por engano a devolve em instantes, então "ausente" e "vazio" são esperados algumas
    // vezes antes de valer como perdido.
    match ler_dados_firme(caminho, espera) {
        Ok(Some(d)) if d.id_sessao == id_sessao => {
            Ok(Tomada::Ganhou(Trava::nova(caminho, vida, dados, cfg)))
        }
        Ok(_) => perdeu(caminho, vida, cfg),
        Err(e) if e.kind() == io::ErrorKind::NotFound => perdeu(caminho, vida, cfg),
        Err(e) => Err(Erro::io(Operacao::Ler, caminho, e)),
    }
}

/// Perdemos a disputa: o nosso arquivo de vida some (nenhum `.trava` o cita) e o resultado traz
/// os dados de quem ficou. O `.trava` pode estar ausente ou vazio por um instante (a sessão que
/// venceu o cria; a que o devolve ainda escreve): examina-se algumas vezes antes de dizer que
/// não há ninguém ou que não se sabe quem é.
fn perdeu(caminho: &Path, vida: ArquivoDeVida, cfg: &Configuracao) -> Result<Tomada, Erro> {
    drop(vida);
    let mut tentativa = 0;
    loop {
        let alheia = examinar(caminho, cfg)?;
        let incompleta = alheia.as_ref().is_none_or(|a| a.dados.is_none());
        if !incompleta || tentativa >= REPETICOES_DA_CONFERENCIA {
            return Ok(Tomada::Perdeu(alheia));
        }
        tentativa += 1;
        cfg.relogio.dormir(ESPERA_DA_CONFERENCIA);
    }
}

/// O que aconteceu ao devolver uma trava tirada do lugar.
#[derive(Debug, PartialEq, Eq)]
enum Devolucao {
    Devolvida,
    /// Outra sessão já criou o `.trava` dela: a devolvida seria sobrescrita, então se descarta.
    Ocupado,
    /// O arquivo renomeado já não existe (outra sessão o levou de novo): não há o que devolver.
    Sumida,
}

/// Devolve ao `.trava` a trava renomeada para `antiga`: `create_new` com o conteúdo, que só
/// vale se `.trava` não existir (nunca sobrescreve). O arquivo renomeado só é apagado se a
/// devolução termina; com erro ele fica, e o erro é do chamador.
fn devolver(espera: Espera<'_>, antiga: &Path, caminho: &Path) -> Result<Devolucao, Erro> {
    let bytes = match disco::com_tentativas(espera, || fs::read(antiga)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Devolucao::Sumida),
        Err(e) => return Err(Erro::io(Operacao::Ler, antiga, e)),
    };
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
    criar_arquivo_com(caminho, id_sessao, cfg, &escrever_arquivo)
}

/// [`criar_arquivo`], com a escrita trocável (os testes injetam a falha). Quando `escrever`
/// falha, **nada é apagado aqui**: o `.trava` pode ser de outra sessão (um erro como acesso
/// negado ou exclusão pendente não quer dizer que o arquivo é nosso). Quem cria o arquivo e
/// falha ao escrever, [`escrever_arquivo`], apaga o que ele mesmo criou.
fn criar_arquivo_com(
    caminho: &Path,
    id_sessao: Uuid,
    cfg: &Configuracao,
    escrever: &dyn Fn(&Path, &DadosTrava) -> io::Result<()>,
) -> Result<Option<DadosTrava>, Erro> {
    let dados = DadosTrava {
        usuario: cfg.identidade.usuario.clone(),
        maquina: cfg.identidade.maquina.clone(),
        pid: cfg.identidade.pid,
        id_sessao,
        aberto_em: DataHora::de_system_time(cfg.relogio.agora()),
    };
    match escrever(caminho, &dados) {
        Ok(()) => Ok(Some(dados)),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(None),
        Err(e) => Err(Erro::io(Operacao::Criar, caminho, e)),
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

/// [`ler_dados`] para quem decide algo pelo resultado: se o `.trava` não existe (`NotFound`) ou
/// está vazio ou ilegível (`Ok(None)`), tenta de novo algumas vezes, curtas. Os dois são
/// instantâneos normais de uma devolução (`create_new` e só depois o conteúdo) e de uma
/// disputa que está se resolvendo. Esgotadas as tentativas, devolve o último resultado.
fn ler_dados_firme(caminho: &Path, espera: Espera<'_>) -> io::Result<Option<DadosTrava>> {
    let mut tentativa = 0;
    loop {
        let lido = ler_dados(caminho, espera);
        let passageiro = match &lido {
            Ok(dados) => dados.is_none(),
            Err(e) => e.kind() == io::ErrorKind::NotFound,
        };
        if !passageiro || tentativa >= REPETICOES_DA_CONFERENCIA {
            return lido;
        }
        tentativa += 1;
        espera.relogio.dormir(ESPERA_DA_CONFERENCIA);
    }
}

/// Lê o que saiu do lugar. Vazio ou ilegível, pode ser de uma sessão que acabou de criar o
/// `.trava` e ainda não escreveu (ver "Assumir"): relê-se algumas vezes, com uma espera curta entre
/// elas. Só quando se esperava uma trava com dados; quem assume uma trava já vazia não espera.
/// `Ok(Some)` e qualquer erro voltam na hora.
fn ler_o_que_saiu(
    antiga: &Path,
    espera: Espera<'_>,
    esperado: Option<Uuid>,
) -> io::Result<Option<DadosTrava>> {
    let mut tentativa = 0;
    loop {
        match ler_dados(antiga, espera) {
            Ok(None) if esperado.is_some() && tentativa < REPETICOES_DA_CONFERENCIA => {
                tentativa += 1;
                espera.relogio.dormir(ESPERA_DA_CONFERENCIA);
            }
            resultado => return resultado,
        }
    }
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
        let Tomada::Perdeu(Some(alheia)) = tomar_com_ganchos(
            &trava,
            vida,
            Some(Uuid::from_u128(1)),
            Uuid::from_u128(9),
            &c,
            &Ganchos {
                antes_do_rename: Some(&trocar),
                ..Ganchos::default()
            },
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

    // ------------------------------------------------------------------
    // Disputa pela tomada: as ordens que só acontecem no Windows (o `rename` troca o
    // arquivo aberto, e não o caminho), simuladas aqui com ganchos.
    // ------------------------------------------------------------------

    use std::fmt;
    use std::sync::Mutex;

    /// Relógio que não dorme: só conta as esperas e, na primeira, roda uma ação (a "outra
    /// sessão" que age enquanto esperamos).
    #[derive(Default)]
    struct RelogioDoTeste {
        esperas: Mutex<u32>,
        na_primeira: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    }

    impl fmt::Debug for RelogioDoTeste {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("RelogioDoTeste")
        }
    }

    impl RelogioDoTeste {
        fn com_acao_na_primeira_espera(acao: impl FnOnce() + Send + 'static) -> Arc<Self> {
            let r = RelogioDoTeste::default();
            *r.na_primeira.lock().unwrap() = Some(Box::new(acao));
            Arc::new(r)
        }
        fn esperas(&self) -> u32 {
            *self.esperas.lock().unwrap()
        }
    }

    impl Relogio for RelogioDoTeste {
        fn agora(&self) -> SystemTime {
            SystemTime::UNIX_EPOCH + Duration::from_secs(1_796_391_910)
        }
        fn dormir(&self, _: Duration) {
            *self.esperas.lock().unwrap() += 1;
            let acao = self.na_primeira.lock().unwrap().take();
            if let Some(acao) = acao {
                acao();
            }
        }
    }

    fn cfg_com(relogio: Arc<RelogioDoTeste>) -> Configuracao {
        let mut c = cfg();
        c.relogio = relogio;
        c
    }

    fn id_no_disco(trava: &Path) -> Option<Uuid> {
        serde_json::from_slice::<DadosTrava>(&fs::read(trava).ok()?)
            .ok()
            .map(|d| d.id_sessao)
    }

    /// Descrição de um resultado de tomada para as mensagens dos testes.
    fn descrever(t: &Tomada) -> String {
        match t {
            Tomada::Ganhou(_) => "ganhou".to_owned(),
            Tomada::Perdeu(a) => format!("perdeu {:?}", a.as_ref().map(|a| &a.dados)),
        }
    }

    /// Tomada da trava `dados(1)` por `Uuid(9)` com os ganchos dados.
    fn tomar_de_1(dir: &Path, c: &Configuracao, ganchos: &Ganchos<'_>) -> Result<Tomada, Erro> {
        let trava = dir.join("obra.axarq.trava");
        let (vida, _) = ArquivoDeVida::criar(&trava, Uuid::from_u128(9), c).unwrap();
        tomar_com_ganchos(
            &trava,
            vida,
            Some(Uuid::from_u128(1)),
            Uuid::from_u128(9),
            c,
            ganchos,
        )
    }

    fn pasta_com_trava_de_1() -> (PathBuf, PathBuf) {
        let dir = pasta();
        let trava = dir.join("obra.axarq.trava");
        escrever(&trava, &dados(1));
        (dir, trava)
    }

    #[test]
    fn rename_que_deu_certo_e_antiga_levada_por_outra_sessao_e_disputa_perdida() {
        // Windows: duas sessões abriram o mesmo `.trava`; a outra renomeou o arquivo (já
        // renomeado por nós) de novo. O `.antiga` nosso não existe, e o `.trava` ainda não foi
        // criado pela vencedora. Nada de `Erro::Io`: perdemos, e ninguém está no lugar ainda.
        let (dir, trava) = pasta_com_trava_de_1();
        let relogio = Arc::new(RelogioDoTeste::default());
        let c = cfg_com(relogio.clone());
        let levar = |antiga: &Path| fs::rename(antiga, antiga.with_extension("da-outra")).unwrap();
        let r = tomar_de_1(
            &dir,
            &c,
            &Ganchos {
                depois_do_rename: Some(&levar),
                ..Ganchos::default()
            },
        )
        .expect("disputa perdida não é erro de disco");
        assert!(matches!(r, Tomada::Perdeu(None)), "{}", descrever(&r));
        assert!(relogio.esperas() > 0, "reexaminou o `.trava` algumas vezes");
        assert!(!trava.exists());
        assert!(
            !nomes(&dir).iter().any(|n| n.contains(".viva.")),
            "o nosso arquivo de vida sumiu: {:?}",
            nomes(&dir)
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn antiga_levada_e_vencedora_cria_o_trava_durante_o_reexame_devolve_travado() {
        let (dir, trava) = pasta_com_trava_de_1();
        let da_vencedora = trava.clone();
        let relogio = RelogioDoTeste::com_acao_na_primeira_espera(move || {
            escrever_arquivo(&da_vencedora, &dados(7)).unwrap();
        });
        let c = cfg_com(relogio);
        let levar = |antiga: &Path| fs::remove_file(antiga).unwrap();
        let Tomada::Perdeu(Some(alheia)) = tomar_de_1(
            &dir,
            &c,
            &Ganchos {
                depois_do_rename: Some(&levar),
                ..Ganchos::default()
            },
        )
        .unwrap() else {
            panic!("deveria perder, com os dados de quem venceu")
        };
        assert_eq!(alheia.dados, Some(dados(7)));
        assert_eq!(id_no_disco(&trava), Some(Uuid::from_u128(7)));
        assert_eq!(nomes(&dir), ["obra.axarq.trava"]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn devolver_com_o_antiga_sumido_nao_e_erro() {
        let dir = pasta();
        let relogio = crate::RelogioSistema;
        let espera = Espera::nova(&relogio, Duration::from_secs(3));
        let r = devolver(
            espera,
            &dir.join("obra.axarq.trava.0123.antiga"),
            &dir.join("obra.axarq.trava"),
        );
        assert_eq!(r.unwrap(), Devolucao::Sumida);
        assert!(nomes(&dir).is_empty(), "nada foi criado");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn trava_que_some_antes_do_rename_deixa_criar_a_nossa() {
        // O dono largou (ou outra sessão levou o `.trava`): nada a tirar do lugar, e a nossa
        // se cria.
        let (dir, trava) = pasta_com_trava_de_1();
        let sumir = || fs::remove_file(dir.join("obra.axarq.trava")).unwrap();
        let r = tomar_de_1(
            &dir,
            &cfg(),
            &Ganchos {
                antes_do_rename: Some(&sumir),
                ..Ganchos::default()
            },
        )
        .unwrap();
        assert!(matches!(r, Tomada::Ganhou(_)), "{}", descrever(&r));
        assert_eq!(id_no_disco(&trava), Some(Uuid::from_u128(9)));
        drop(r);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn confirmacao_espera_a_devolucao_de_quem_levou_a_nossa_por_engano() {
        // Depois de criar a nossa, outra sessão a leva por engano (o `rename` dela chegou
        // tarde) e a devolve em instantes: o `.trava` some, depois volta com o nosso conteúdo.
        let (dir, trava) = pasta_com_trava_de_1();
        let guardada = dir.join("levada");
        let (t, g) = (trava.clone(), guardada.clone());
        let relogio = RelogioDoTeste::com_acao_na_primeira_espera(move || {
            fs::rename(&g, &t).unwrap();
        });
        let c = cfg_com(relogio);
        let levar = || fs::rename(dir.join("obra.axarq.trava"), &guardada).unwrap();
        let r = tomar_de_1(
            &dir,
            &c,
            &Ganchos {
                depois_de_criar: Some(&levar),
                ..Ganchos::default()
            },
        )
        .unwrap();
        assert!(matches!(r, Tomada::Ganhou(_)), "{}", descrever(&r));
        assert_eq!(id_no_disco(&trava), Some(Uuid::from_u128(9)));
        drop(r);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn confirmacao_com_o_trava_de_outra_sessao_perde() {
        let (dir, _) = pasta_com_trava_de_1();
        let sobrescrever = || {
            fs::remove_file(dir.join("obra.axarq.trava")).unwrap();
            escrever(&dir.join("obra.axarq.trava"), &dados(7));
        };
        let Tomada::Perdeu(Some(alheia)) = tomar_de_1(
            &dir,
            &cfg(),
            &Ganchos {
                depois_de_criar: Some(&sobrescrever),
                ..Ganchos::default()
            },
        )
        .unwrap() else {
            panic!("deveria perder")
        };
        assert_eq!(alheia.dados, Some(dados(7)));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn trava_levada_antes_de_ser_escrita_espera_o_conteudo_e_volta_inteira() {
        // A sessão 2 cria o `.trava` vazio (create_new) depois de a nossa ler a trava morta, e o
        // `rename` nosso leva esse arquivo ainda vazio. A 2 escreve o conteúdo dela no mesmo
        // arquivo, que agora é o `.antiga`, na primeira espera: a trava tem de voltar inteira.
        let (dir, trava) = pasta_com_trava_de_1();
        let aberto: Arc<Mutex<Option<File>>> = Arc::new(Mutex::new(None));
        let (t, guarda) = (trava.clone(), aberto.clone());
        let trocar = move || {
            fs::remove_file(&t).unwrap();
            let f = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&t)
                .unwrap();
            *guarda.lock().unwrap() = Some(f);
        };
        let guarda = aberto.clone();
        let relogio = RelogioDoTeste::com_acao_na_primeira_espera(move || {
            let mut f = guarda.lock().unwrap().take().unwrap();
            serde_json::to_writer(&mut f, &dados(2)).unwrap();
        });
        let c = cfg_com(relogio);
        let Tomada::Perdeu(Some(alheia)) = tomar_de_1(
            &dir,
            &c,
            &Ganchos {
                antes_do_rename: Some(&trocar),
                ..Ganchos::default()
            },
        )
        .unwrap() else {
            panic!("deveria perder")
        };
        assert_eq!(alheia.dados, Some(dados(2)), "os dados de quem estava lá");
        assert_eq!(id_no_disco(&trava), Some(Uuid::from_u128(2)));
        assert_eq!(nomes(&dir), ["obra.axarq.trava"]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn trava_levada_que_fica_vazia_nao_volta_e_a_disputa_segue() {
        // Como o teste acima, mas ninguém escreve: a trava que saiu fica vazia para sempre. Um
        // `.trava` vazio no lugar trava o projeto para todos e não diz de quem é, então não se
        // devolve: a disputa segue, e quem abrir depois pega a trava.
        let (dir, trava) = pasta_com_trava_de_1();
        let t = trava.clone();
        let trocar = move || {
            fs::remove_file(&t).unwrap();
            fs::write(&t, b"").unwrap();
        };
        let c = cfg_com(Arc::new(RelogioDoTeste::default()));
        let r = tomar_de_1(
            &dir,
            &c,
            &Ganchos {
                antes_do_rename: Some(&trocar),
                ..Ganchos::default()
            },
        )
        .unwrap();
        assert!(matches!(r, Tomada::Perdeu(None)), "{}", descrever(&r));
        assert!(!trava.exists(), "o `.trava` vazio ficou no lugar");
        assert!(nomes(&dir).is_empty(), "sobrou {:?}", nomes(&dir));
        let t = obter_trava(&dir, &cfg_com(Arc::new(RelogioDoTeste::default())));
        assert_eq!(id_no_disco(&trava), Some(Uuid::from_u128(9)));
        drop(t);
        let _ = fs::remove_dir_all(dir);
    }

    fn negado() -> io::Error {
        io::Error::from(io::ErrorKind::PermissionDenied)
    }

    #[test]
    fn rename_repetido_reconfere_quem_esta_no_trava_e_desiste_se_mudou() {
        // O `rename` falha por um instante (antivírus, indexador) e, nesse intervalo, outra
        // sessão assume. Repetir às cegas levaria a trava dela: a repetição não acontece.
        let (dir, trava) = pasta_com_trava_de_1();
        let chamadas = Mutex::new(0);
        let t = trava.clone();
        let falha_e_troca = move |_: &Path, _: &Path| {
            *chamadas.lock().unwrap() += 1;
            assert_eq!(*chamadas.lock().unwrap(), 1, "não deveria repetir");
            fs::remove_file(&t).unwrap();
            escrever(&t, &dados(2));
            Err(negado())
        };
        let r = tomar_de_1(
            &dir,
            &cfg_com(Arc::new(RelogioDoTeste::default())),
            &Ganchos {
                renomear: Some(&falha_e_troca),
                ..Ganchos::default()
            },
        )
        .unwrap();
        let Tomada::Perdeu(Some(alheia)) = &r else {
            panic!("deveria perder: {}", descrever(&r))
        };
        assert_eq!(alheia.dados, Some(dados(2)));
        assert_eq!(id_no_disco(&trava), Some(Uuid::from_u128(2)));
        assert_eq!(nomes(&dir), ["obra.axarq.trava"]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rename_repetido_passa_quando_ninguem_mexeu_e_desiste_ao_esgotar_o_orcamento() {
        let (dir, trava) = pasta_com_trava_de_1();
        let antiga = dir.join("obra.axarq.trava.0123.antiga");
        let relogio = RelogioDoTeste::default();
        let espera = Espera::nova(&relogio, Duration::from_secs(3));
        let esperado = Some(Uuid::from_u128(1));
        let chamadas = Mutex::new(0);
        let duas_falhas = |de: &Path, para: &Path| {
            *chamadas.lock().unwrap() += 1;
            if *chamadas.lock().unwrap() < 3 {
                Err(negado())
            } else {
                fs::rename(de, para)
            }
        };
        let r = renomear_a_trava(espera, &trava, &antiga, esperado, &duas_falhas);
        assert_eq!(r.unwrap(), Renomeio::Feito);
        assert_eq!(*chamadas.lock().unwrap(), 3);
        assert!(antiga.exists() && !trava.exists());

        // Falha sempre: esgota o orçamento e o erro sobe tipado.
        fs::rename(&antiga, &trava).unwrap();
        let sempre = |_: &Path, _: &Path| Err(negado());
        let sem_orcamento = Espera::nova(&relogio, Duration::ZERO);
        let r = renomear_a_trava(sem_orcamento, &trava, &antiga, esperado, &sempre);
        assert!(matches!(
            r,
            Err(Erro::Io {
                operacao: Operacao::Renomear,
                ..
            })
        ));
        // Some no meio das repetições: ausente.
        let t = trava.clone();
        let some = move |_: &Path, _: &Path| {
            fs::remove_file(&t).unwrap();
            Err(negado())
        };
        let r = renomear_a_trava(espera, &trava, &antiga, esperado, &some);
        assert_eq!(r.unwrap(), Renomeio::Ausente);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rename_com_erro_de_outro_tipo_sobe_na_hora() {
        let (dir, trava) = pasta_com_trava_de_1();
        let relogio = RelogioDoTeste::default();
        let espera = Espera::nova(&relogio, Duration::from_secs(3));
        let outro = |_: &Path, _: &Path| Err(io::Error::from(io::ErrorKind::InvalidInput));
        let r = renomear_a_trava(
            espera,
            &trava,
            &dir.join("x.antiga"),
            Some(Uuid::from_u128(1)),
            &outro,
        );
        assert!(matches!(r, Err(Erro::Io { .. })));
        assert_eq!(relogio.esperas(), 0);
        let _ = fs::remove_dir_all(dir);
    }

    // ------------------------------------------------------------------
    // Quem lê tolera o instante em que o `.trava` está ausente ou vazio.
    // ------------------------------------------------------------------

    fn obter_trava(dir: &Path, c: &Configuracao) -> Trava {
        let trava = dir.join("obra.axarq.trava");
        match Trava::obter(&trava, Uuid::from_u128(9), c).unwrap() {
            Obtencao::Obtida(t, _) => t,
            Obtencao::Alheia(a) => panic!("deveria obter: {a:?}"),
        }
    }

    /// Deixa o `.trava` vazio ou ausente, e a "outra sessão" o devolve na primeira espera.
    fn esvaziar_e_devolver_na_primeira_espera(trava: &Path, vazio: bool) -> Arc<RelogioDoTeste> {
        let bytes = fs::read(trava).unwrap();
        let t = trava.to_owned();
        let relogio = RelogioDoTeste::com_acao_na_primeira_espera(move || {
            fs::write(&t, &bytes).unwrap();
        });
        esvaziar(trava, vazio);
        relogio
    }

    fn esvaziar(trava: &Path, vazio: bool) {
        if vazio {
            fs::write(trava, b"").unwrap();
        } else {
            fs::remove_file(trava).unwrap();
        }
    }

    #[test]
    fn conferir_espera_o_trava_vazio_ou_ausente_por_um_instante() {
        for vazio in [true, false] {
            let dir = pasta();
            let trava = dir.join("obra.axarq.trava");
            let mut t = obter_trava(&dir, &cfg());
            let relogio = esvaziar_e_devolver_na_primeira_espera(&trava, vazio);
            t.relogio = relogio.clone();
            assert!(t.conferir().is_ok(), "vazio={vazio}");
            assert_eq!(relogio.esperas(), 1);
            drop(t);
            let _ = fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn conferir_vazio_ou_ausente_para_sempre_perde_e_outra_sessao_perde_na_hora() {
        let dir = pasta();
        let trava = dir.join("obra.axarq.trava");
        let mut t = obter_trava(&dir, &cfg());
        let relogio = Arc::new(RelogioDoTeste::default());
        t.relogio = relogio.clone();
        // Vazio e depois ausente, sem que ninguém o devolva.
        for vazio in [true, false] {
            fs::write(&trava, b"").unwrap();
            esvaziar(&trava, vazio);
            assert!(matches!(
                t.conferir(),
                Err(Erro::TravaPerdida { dono: None })
            ));
            assert_eq!(relogio.esperas(), REPETICOES_DA_CONFERENCIA);
            *relogio.esperas.lock().unwrap() = 0;
        }
        // De outra sessão: na hora, sem esperar.
        escrever(&trava, &dados(5));
        assert!(matches!(
            t.conferir(),
            Err(Erro::TravaPerdida { dono: Some(d) }) if d == dados(5)
        ));
        assert_eq!(relogio.esperas(), 0);
        t.perdida();
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn renovar_espera_o_trava_ausente_ou_vazio_por_um_instante_e_perde_se_demora() {
        for vazio in [true, false] {
            let dir = pasta();
            let trava = dir.join("obra.axarq.trava");
            let mut t = obter_trava(&dir, &cfg());
            let relogio = esvaziar_e_devolver_na_primeira_espera(&trava, vazio);
            t.relogio = relogio.clone();
            t.renovar().expect("o `.trava` voltou a tempo");
            assert!(relogio.esperas() >= 1, "vazio={vazio}");

            // Que não volta: trava perdida, sem dono conhecido.
            t.relogio = Arc::new(RelogioDoTeste::default());
            esvaziar(&trava, vazio);
            assert!(matches!(
                t.renovar(),
                Err(Erro::TravaPerdida { dono: None })
            ));
            t.perdida();
            let _ = fs::remove_dir_all(dir);
        }
    }

    // ------------------------------------------------------------------
    // Soltar e criar não tocam na trava de terceiros.
    // ------------------------------------------------------------------

    #[test]
    fn soltar_reconfere_o_id_antes_de_cada_tentativa_de_apagar() {
        let dir = pasta();
        let trava = dir.join("obra.axarq.trava");
        let mut t = obter_trava(&dir, &cfg_com(Arc::new(RelogioDoTeste::default())));
        t.relogio = Arc::new(RelogioDoTeste::default());
        let chamadas = Mutex::new(0);
        let t2 = trava.clone();
        // A primeira remoção falha por um instante e, nesse intervalo, outra sessão assume.
        let remover = move |c: &Path| {
            *chamadas.lock().unwrap() += 1;
            assert_eq!(*chamadas.lock().unwrap(), 1, "não deveria repetir");
            fs::remove_file(c).unwrap();
            escrever(&t2, &dados(5));
            Err(negado())
        };
        assert_eq!(t.apagar_se_ainda_for_nossa(&remover), Saida::Perdida);
        assert_eq!(id_no_disco(&trava), Some(Uuid::from_u128(5)));
        t.perdida();
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn soltar_apaga_o_nosso_com_novas_tentativas() {
        let dir = pasta();
        let trava = dir.join("obra.axarq.trava");
        let mut t = obter_trava(&dir, &cfg());
        t.relogio = Arc::new(RelogioDoTeste::default());
        let chamadas = Mutex::new(0);
        let remover = |c: &Path| {
            *chamadas.lock().unwrap() += 1;
            if *chamadas.lock().unwrap() < 3 {
                Err(negado())
            } else {
                fs::remove_file(c)
            }
        };
        assert_eq!(t.apagar_se_ainda_for_nossa(&remover), Saida::Apagada);
        assert_eq!(*chamadas.lock().unwrap(), 3);
        assert!(!trava.exists());
        // Falha sempre: o `.trava` fica (e o arquivo de vida também, por quem chama).
        escrever(&trava, t.dados());
        let sempre = |_: &Path| Err(negado());
        assert_eq!(t.apagar_se_ainda_for_nossa(&sempre), Saida::Incerta);
        assert!(trava.exists());
        drop(t);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn criar_arquivo_que_falha_por_outro_motivo_nao_apaga_o_trava_de_terceiro() {
        let dir = pasta();
        let trava = dir.join("obra.axarq.trava");
        escrever(&trava, &dados(5));
        let antes = fs::read(&trava).unwrap();
        let c = cfg();
        // Acesso negado ao abrir (por exemplo, exclusão pendente): não prova que o arquivo é
        // nosso.
        let recusa = |_: &Path, _: &DadosTrava| Err(negado());
        let r = criar_arquivo_com(&trava, Uuid::from_u128(9), &c, &recusa);
        assert!(matches!(
            r,
            Err(Erro::Io {
                operacao: Operacao::Criar,
                ..
            })
        ));
        assert_eq!(fs::read(&trava).unwrap(), antes, "intacto");
        // Já existe: `None`, sem apagar.
        let r = criar_arquivo(&trava, Uuid::from_u128(9), &c);
        assert!(r.unwrap().is_none());
        assert_eq!(fs::read(&trava).unwrap(), antes);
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
