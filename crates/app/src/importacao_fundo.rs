//! A importação de um modelo 3D (e a leitura de objetos `.glb` do acervo) em segundo plano. O app
//! lê o arquivo e mede o modelo numa thread de trabalho (`importacao-3d` ou `acervo-glb`), e a
//! janela segue respondendo: um tique da janela (dez vezes por segundo) mostra o progresso e recebe
//! o resultado pelo canal. Cancelar pede a parada à leitura pelo `Acompanhamento`; a thread para no
//! próximo ponto de checagem.
//!
//! Um .skp que pede mais memória do que o computador tem livre pergunta antes de ser lido: o tique mostra o
//! aviso ([`Evento::PerguntarMemoria`]) e a thread espera "Continuar" ou "Cancelar". Os outros formatos não perguntam.
//!
//! A decisão do tique ([`LeituraEmCurso::passo`], com o [`Evento`] que devolve), a recusa de uma
//! segunda importação e o texto do painel não falam com o Slint, e são testados aqui. Só
//! [`comecar`], [`comecar_do_acervo`], [`cancelar_em_curso`], [`abandonar`] e [`tique`] mexem na
//! janela e no estado.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use acervo::Acervos;
use editor::biblioteca::ItemDaBiblioteca;
use editor::biblioteca_empresa::{Entrada, arquivo_do_item, entrada_da_biblioteca};
use editor::{ErroImportar, Importacao, ObjetoDoAcervoPreparado, PedidoDeImportacao};
use importador::recursos::RecursosDaPasta;
use importador::{Acompanhamento, ErroImportacao, Progresso};
use modelo::ObjetoParametrico;

use crate::importacao_ui::{TelaArquivoNaoAbre, TelaDeImportacao};
use crate::{Estado, Janela, espelhar_importacao, redesenhar};

/// De quanto em quanto tempo a janela pergunta à thread de trabalho (dez vezes por segundo).
pub const TIQUE: Duration = Duration::from_millis(100);

/// Falha devolvida pela thread de trabalho ao tentar preparar a importação.
#[derive(Debug)]
pub enum ErroEmFundo {
    /// Erro comum ou cancelamento: a mensagem vai para a barra de status.
    Mensagem(String),
    /// O arquivo não abriu (erro de leitura, formato, limite ou tempo): abre a tela B18 com os
    /// três textos vindos do laudo, sem tocar no projeto.
    ArquivoNaoAbre {
        nome: String,
        laudo: Box<inspecao::Laudo>,
    },
}

/// O que a thread de trabalho preparou: uma importação comum (abre a tela de importação) ou um
/// objeto do acervo pronto para entrar no projeto como decoração.
pub enum Preparado {
    Importacao(Box<Importacao>),
    ObjetoDoAcervo(Box<ObjetoDoAcervoPreparado>),
    /// Um eletrodoméstico da biblioteca da empresa, pela receita já conferida (volta editável).
    Receita(Box<ReceitaDaBiblioteca>),
}

/// A receita de um item da biblioteca, conferida na thread de trabalho, com o nome que a pessoa deu ao item.
pub struct ReceitaDaBiblioteca {
    pub receita: ObjetoParametrico,
    pub nome: String,
    /// O nome do arquivo do GLB do item (com o código do item, N11): o objeto inserido guarda de onde veio.
    pub arquivo: String,
}

/// O que a thread de trabalho entrega: o modelo pronto, ou uma falha.
pub type Desfecho = Result<Preparado, ErroEmFundo>;

/// A mensagem da barra de status quando a importação foi cancelada (a mesma do erro `Cancelado`).
pub const MENSAGEM_CANCELADA: &str = "Importação cancelada.";

/// O que o tique faz com a leitura em curso (ver [`LeituraEmCurso::passo`]).
pub enum Evento {
    /// A leitura segue: o painel mostra o texto e a fração da barra.
    Progresso { texto: String, fracao: f32 },
    /// A leitura terminou com o modelo: abre a tela de importação.
    Abrir(Box<Importacao>),
    /// O arquivo não abriu: exibe a tela B18 com os três textos do laudo, sem tocar no projeto.
    ArquivoNaoAbre {
        nome: String,
        laudo: inspecao::Laudo,
    },
    /// A leitura de um objeto do acervo terminou: aplica no projeto como decoração.
    InserirDoAcervo(Box<ObjetoDoAcervoPreparado>),
    /// A leitura de um item da biblioteca da empresa, com receita, terminou: insere o eletrodoméstico.
    InserirReceita(Box<ReceitaDaBiblioteca>),
    /// Um .skp pede mais memória do que o computador tem livre: a pergunta "Continuar" ou "Cancelar"
    /// (`texto` é o aviso). A leitura espera a resposta do tique.
    PerguntarMemoria { texto: String },
    /// A leitura acabou sem modelo (erro, cancelamento ou thread perdida): a mensagem vai para a
    /// barra de status.
    Mensagem(String),
}

/// A pergunta de memória de um .skp: a thread de leitura a abre, e o tique da janela a responde.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PerguntaDeMemoria {
    /// Nenhuma pergunta aberta.
    Nenhuma,
    /// A leitura precisa de `precisa` bytes e só há `livre`: a janela pergunta e a thread espera.
    Esperando { precisa: u64, livre: u64 },
    /// A pessoa respondeu "Continuar": a thread segue.
    Continuar,
}

/// De quanto em quanto tempo a thread confere a resposta da pergunta de memória.
const INTERVALO_DA_PERGUNTA: Duration = Duration::from_millis(25);

/// Um gigabyte em bytes (1024³), a unidade do aviso de memória.
const UM_GB: u128 = 1024 * 1024 * 1024;

/// A trava da pergunta. Trava envenenada (uma thread que caiu com ela) vale o conteúdo assim mesmo.
fn travar(pergunta: &Mutex<PerguntaDeMemoria>) -> MutexGuard<'_, PerguntaDeMemoria> {
    pergunta.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A decisão de memória de um .skp, na thread de leitura (ver `PedidoDeImportacao::preparar_do_disco_com_aviso`).
/// Se cabe na memória livre, ou se a livre não se sabe, devolve `true` sem perguntar. Senão abre a pergunta e
/// espera o tique: "Continuar" devolve `true`; cancelar a leitura devolve `false`.
fn autorizar_memoria(
    pergunta: &Mutex<PerguntaDeMemoria>,
    acomp: &Acompanhamento,
    livre: Option<u64>,
    precisa: u64,
) -> bool {
    let Some(livre) = livre else {
        return true;
    };
    if precisa <= livre {
        return true;
    }
    *travar(pergunta) = PerguntaDeMemoria::Esperando { precisa, livre };
    loop {
        if *travar(pergunta) == PerguntaDeMemoria::Continuar {
            return true;
        }
        if acomp.cancelado() {
            return false;
        }
        std::thread::sleep(INTERVALO_DA_PERGUNTA);
    }
}

/// O aviso da pergunta de memória: `nome` precisa de uns X GB e este computador tem Y GB livres. A necessária
/// arredonda para cima e a livre para baixo, em uma casa decimal, para o aviso não mostrar mais livre do que há.
/// Função pura.
fn texto_do_aviso(nome: &str, precisa: u64, livre: u64) -> String {
    let precisa_gb = (u128::from(precisa) * 10).div_ceil(UM_GB);
    let livre_gb = (u128::from(livre) * 10) / UM_GB;
    format!(
        "{nome} precisa de uns {} GB de memória e este computador tem {} GB livres. Se continuar, o programa pode fechar sozinho. Para não arriscar, cancele, salve o projeto e feche outros programas.",
        decimo(precisa_gb),
        decimo(livre_gb),
    )
}

/// Décimos de GB escritos com vírgula, como em português (30 é "3,0").
fn decimo(decimos: u128) -> String {
    format!("{},{}", decimos / 10, decimos % 10)
}

/// Uma importação (ou leitura de objeto do acervo) rodando em segundo plano.
pub struct LeituraEmCurso {
    nome: String,
    do_acervo: bool,
    acomp: Acompanhamento,
    resposta: Receiver<Desfecho>,
    /// O bloco que este arquivo troca, quando a leitura é de "Trocar por outro arquivo". O alvo vai
    /// junto da leitura (a sessão o entrega com `tomar_troca_pendente`), e a tela de importação o
    /// recebe daqui: um clique recusado em "Trazer arquivo" não o apaga (S4).
    troca: Option<modelo::Id<modelo::ObjetoMalha>>,
    /// Se a leitura insere um item da biblioteca da empresa (o painel diz "Inserindo").
    da_biblioteca: bool,
    /// A pergunta de memória de um .skp: a thread escreve, o tique lê (ver `autorizar_memoria`).
    pergunta: Arc<Mutex<PerguntaDeMemoria>>,
}

impl LeituraEmCurso {
    /// Começa a ler `caminho` numa thread de trabalho com nome. O `pedido` veio da sessão (ver
    /// [`editor::Sessao::pedido_de_importacao`]), e a thread lê o arquivo e mede o modelo.
    pub fn iniciar(caminho: PathBuf, pedido: PedidoDeImportacao) -> io::Result<Self> {
        Self::iniciar_com_memoria(caminho, pedido, crate::memoria_do_sistema::livre)
    }

    /// Como [`LeituraEmCurso::iniciar`], com a medida da memória livre: `medir` roda na thread, antes de ler.
    /// Os testes passam uma medida fixa.
    fn iniciar_com_memoria(
        caminho: PathBuf,
        pedido: PedidoDeImportacao,
        medir: fn() -> Option<u64>,
    ) -> io::Result<Self> {
        let nome = nome_do_arquivo(&caminho);
        let acomp = Acompanhamento::default();
        let pergunta = Arc::new(Mutex::new(PerguntaDeMemoria::Nenhuma));
        let (enviar, resposta) = mpsc::channel();
        let (nome_da_thread, acomp_da_thread, pergunta_da_thread) =
            (nome.clone(), acomp.clone(), Arc::clone(&pergunta));
        std::thread::Builder::new()
            .name("importacao-3d".into())
            .spawn(move || {
                let livre = medir();
                let desfecho = ler_em_fundo_com_memoria(
                    pedido,
                    &caminho,
                    &nome_da_thread,
                    &acomp_da_thread,
                    &pergunta_da_thread,
                    livre,
                );
                // Se a janela já não espera (fechou, ou trocou de projeto), o resultado é descartado.
                let _ = enviar.send(desfecho);
            })?;
        Ok(Self {
            pergunta,
            ..Self::montar(nome, false, acomp, resposta)
        })
    }

    /// Começa a inserção de um item da biblioteca da empresa numa thread de trabalho: lê o GLB com a conferência
    /// do sha256, confere a receita (se há) e examina o objeto. Ocupa a leitura em curso como as outras, então
    /// tem progresso, Cancelar, recusa de segunda leitura e abandono na troca de projeto (B1).
    pub fn iniciar_da_biblioteca(
        pasta: PathBuf,
        item: ItemDaBiblioteca,
        pedido: PedidoDeImportacao,
    ) -> io::Result<Self> {
        let nome = item.nome.clone();
        let acomp = Acompanhamento::default();
        let (enviar, resposta) = mpsc::channel();
        let (nome_da_thread, acomp_da_thread) = (nome.clone(), acomp.clone());
        std::thread::Builder::new()
            .name("biblioteca-glb".into())
            .spawn(move || {
                let desfecho = inserir_da_biblioteca_em_fundo(
                    pedido,
                    &pasta,
                    &item,
                    &nome_da_thread,
                    &acomp_da_thread,
                );
                // Se a janela já não espera (fechou, ou trocou de projeto), o resultado é descartado.
                let _ = enviar.send(desfecho);
            })?;
        Ok(Self {
            da_biblioteca: true,
            ..Self::montar(nome, true, acomp, resposta)
        })
    }

    /// Começa a ler e interpretar o `.glb` do item `id` do `acervo` numa thread de trabalho. O
    /// `pedido` veio da sessão (ver [`editor::Sessao::pedido_de_importacao`]).
    pub fn iniciar_do_acervo(
        acervo: Arc<Acervos>,
        id: String,
        pedido: PedidoDeImportacao,
    ) -> io::Result<Self> {
        let nome = acervo
            .item(&id)
            .map_or_else(|| id.clone(), |i| i.nome.clone());
        let acomp = Acompanhamento::default();
        let (enviar, resposta) = mpsc::channel();
        let (nome_da_thread, acomp_da_thread) = (nome.clone(), acomp.clone());
        std::thread::Builder::new()
            .name("acervo-glb".into())
            .spawn(move || {
                let desfecho =
                    ler_do_acervo_em_fundo(pedido, &acervo, &id, &nome_da_thread, &acomp_da_thread);
                // Se a janela já não espera (fechou, ou trocou de projeto), o resultado é descartado.
                let _ = enviar.send(desfecho);
            })?;
        Ok(Self::montar(nome, true, acomp, resposta))
    }

    /// A leitura com o canal de desfecho já pronto (a thread é quem envia). Separado de
    /// [`LeituraEmCurso::iniciar`] para que os testes montem a leitura sem thread.
    fn montar(
        nome: String,
        do_acervo: bool,
        acomp: Acompanhamento,
        resposta: Receiver<Desfecho>,
    ) -> Self {
        Self {
            nome,
            do_acervo,
            acomp,
            resposta,
            troca: None,
            da_biblioteca: false,
            pergunta: Arc::new(Mutex::new(PerguntaDeMemoria::Nenhuma)),
        }
    }

    /// Leva para esta leitura o bloco à espera de troca (`None` = importação comum).
    pub fn com_troca(mut self, alvo: Option<modelo::Id<modelo::ObjetoMalha>>) -> Self {
        self.troca = alvo;
        self
    }

    /// O bloco que este arquivo troca, se a leitura é de uma troca.
    pub fn troca(&self) -> Option<modelo::Id<modelo::ObjetoMalha>> {
        self.troca
    }

    /// O nome do arquivo ou do objeto do acervo que está sendo lido.
    pub fn nome(&self) -> &str {
        &self.nome
    }

    /// Se esta leitura em curso é de um objeto do acervo (e não de uma importação comum).
    pub fn do_acervo(&self) -> bool {
        self.do_acervo
    }

    /// O progresso da leitura agora (etapa e fração, quando se sabe).
    pub fn progresso(&self) -> Progresso {
        self.acomp.progresso()
    }

    /// Se a parada já foi pedida (a thread ainda pode estar terminando).
    pub fn cancelando(&self) -> bool {
        self.acomp.cancelado()
    }

    /// Pede a parada da leitura. O desfecho chega por [`LeituraEmCurso::receber`]. Uma pergunta de memória
    /// aberta some: a barra volta ao texto de cancelamento.
    pub fn cancelar(&self) {
        self.acomp.cancelar();
        *travar(&self.pergunta) = PerguntaDeMemoria::Nenhuma;
    }

    /// O aviso da pergunta de memória, se a leitura espera "Continuar" ou "Cancelar".
    pub fn aviso_de_memoria(&self) -> Option<String> {
        match *travar(&self.pergunta) {
            PerguntaDeMemoria::Esperando { precisa, livre } => {
                Some(texto_do_aviso(&self.nome, precisa, livre))
            }
            _ => None,
        }
    }

    /// A resposta "Continuar" à pergunta de memória: a leitura segue. Sem pergunta aberta, não faz nada.
    pub fn continuar(&self) {
        let mut pergunta = travar(&self.pergunta);
        if matches!(*pergunta, PerguntaDeMemoria::Esperando { .. }) {
            *pergunta = PerguntaDeMemoria::Continuar;
        }
    }

    /// O desfecho, se a thread já terminou; `None` enquanto a leitura segue.
    pub fn receber(&self) -> Option<Desfecho> {
        match self.resposta.try_recv() {
            Ok(desfecho) => Some(desfecho),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(ErroEmFundo::Mensagem(format!(
                "A leitura de {} foi interrompida.",
                self.nome
            )))),
        }
    }

    /// O que o tique faz agora: o progresso, enquanto a leitura segue, ou o desfecho quando ela
    /// termina. Depois de [`LeituraEmCurso::cancelar`], um modelo que chega mesmo assim é descartado
    /// e a barra diz [`MENSAGEM_CANCELADA`]: nada se abre nem se aplica.
    pub fn passo(&self) -> Evento {
        match self.receber() {
            Some(desfecho) => self.ao_terminar(desfecho),
            None => {
                let pergunta = if self.cancelando() {
                    None
                } else {
                    self.aviso_de_memoria()
                };
                if let Some(texto) = pergunta {
                    return Evento::PerguntarMemoria { texto };
                }
                let texto = if self.cancelando() && self.da_biblioteca {
                    format!("Cancelando a inserção de {}…", self.nome())
                } else if self.cancelando() {
                    format!("Cancelando a importação de {}…", self.nome())
                } else if self.da_biblioteca {
                    texto_do_painel(self.nome(), &self.progresso()).replacen(
                        "Importando",
                        "Inserindo",
                        1,
                    )
                } else {
                    texto_do_painel(self.nome(), &self.progresso())
                };
                Evento::Progresso {
                    texto,
                    fracao: fracao_da_barra(&self.progresso()),
                }
            }
        }
    }

    fn ao_terminar(&self, desfecho: Desfecho) -> Evento {
        match desfecho {
            Ok(_) if self.cancelando() => Evento::Mensagem(MENSAGEM_CANCELADA.to_string()),
            Ok(Preparado::Importacao(importacao)) => Evento::Abrir(importacao),
            Ok(Preparado::ObjetoDoAcervo(preparado)) => Evento::InserirDoAcervo(preparado),
            Ok(Preparado::Receita(receita)) => Evento::InserirReceita(receita),
            Err(_) if self.cancelando() => Evento::Mensagem(MENSAGEM_CANCELADA.to_string()),
            Err(ErroEmFundo::ArquivoNaoAbre { nome, laudo }) => Evento::ArquivoNaoAbre {
                nome,
                laudo: *laudo,
            },
            Err(ErroEmFundo::Mensagem(mensagem)) => Evento::Mensagem(mensagem),
        }
    }
}

/// A recusa de um pedido de nova importação enquanto outra está em curso: a mensagem da barra de
/// status, ou `None` se o pedido pode começar.
pub fn recusa_de_nova_importacao(em_curso: Option<&LeituraEmCurso>) -> Option<&'static str> {
    em_curso.map(|_| "Já há uma importação em andamento; espere ela terminar ou cancele.")
}

/// A inserção de um item da biblioteca da empresa, na thread de trabalho: o GLB conferido pelo sha256, a receita
/// (se há, conferida contra a medida guardada) ou o objeto examinado como os do acervo. Um erro vira a mensagem
/// "Não foi possível inserir <nome>: ...".
fn inserir_da_biblioteca_em_fundo(
    pedido: PedidoDeImportacao,
    pasta: &Path,
    item: &ItemDaBiblioteca,
    nome: &str,
    acomp: &Acompanhamento,
) -> Desfecho {
    let falha = |motivo: String| {
        ErroEmFundo::Mensagem(format!("Não foi possível inserir {nome}: {motivo}"))
    };
    let glb =
        editor::biblioteca::ler_glb(pasta, &item.id).map_err(|erro| falha(erro.to_string()))?;
    // Receita que confere entra como eletrodoméstico editável; receita que não confere entra o GLB guardado, com o
    // aviso do que não bateu (N9).
    let aviso = match entrada_da_biblioteca(item) {
        Entrada::Receita(receita) => {
            return Ok(Preparado::Receita(Box::new(ReceitaDaBiblioteca {
                receita,
                nome: nome.to_owned(),
                arquivo: arquivo_do_item(&item.id),
            })));
        }
        Entrada::Decoracao { aviso } => aviso,
    };
    pedido
        .preparar_objeto_da_biblioteca(
            &glb,
            nome,
            &arquivo_do_item(&item.id),
            editor::biblioteca_empresa::credito_do_item(item),
            acomp,
        )
        .map(|preparado| {
            // A impressão da geometria sai aqui, na thread de trabalho, como nos objetos do acervo (menor 5).
            preparado.aquecer_impressao_de_geometria();
            Preparado::ObjetoDoAcervo(Box::new(preparado.com_aviso(aviso)))
        })
        .map_err(|erro| match erro {
            ErroImportar::Arquivo(ErroImportacao::Cancelado) => {
                ErroEmFundo::Mensagem(ErroImportacao::Cancelado.to_string())
            }
            outro => falha(outro.to_string()),
        })
}

fn nome_do_arquivo(caminho: &Path) -> String {
    caminho
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A leitura e a medição, na thread de trabalho: os bytes do arquivo, a pasta como fonte dos
/// arquivos externos (`.bin`, `.mtl`), e o pedido da sessão. Um erro vira a mensagem da barra de
/// status; o cancelamento vira a mensagem de cancelado.
#[cfg(test)]
fn ler_em_fundo(
    pedido: PedidoDeImportacao,
    caminho: &Path,
    nome: &str,
    acomp: &Acompanhamento,
) -> Desfecho {
    ler_em_fundo_com_memoria(
        pedido,
        caminho,
        nome,
        acomp,
        &Mutex::new(PerguntaDeMemoria::Nenhuma),
        None,
    )
}

/// A leitura na thread de trabalho com a pergunta de memória: um .skp que não cabe na `livre` espera o tique
/// (ver `autorizar_memoria`). Com `livre` `None`, nunca pergunta.
fn ler_em_fundo_com_memoria(
    pedido: PedidoDeImportacao,
    caminho: &Path,
    nome: &str,
    acomp: &Acompanhamento,
    pergunta: &Mutex<PerguntaDeMemoria>,
    livre: Option<u64>,
) -> Desfecho {
    let pasta = caminho
        .parent()
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    let recursos = RecursosDaPasta::nova(pasta);
    pedido
        .preparar_do_disco_com_aviso(caminho, nome, &recursos, acomp, &mut |precisa: u64| {
            autorizar_memoria(pergunta, acomp, livre, precisa)
        })
        .map(|importacao| {
            // A impressão da cena nova sai aqui, na thread de leitura, e não na tela na hora de confirmar.
            importacao.aquecer_impressao_de_geometria();
            importacao.aquecer_indice_do_arquiteto();
            Preparado::Importacao(Box::new(importacao))
        })
        .map_err(|erro| match erro {
            ErroImportar::Arquivo(ErroImportacao::Cancelado) => {
                ErroEmFundo::Mensagem(ErroImportacao::Cancelado.to_string())
            }
            // Falha ao ler o arquivo do disco (sumiu, sem permissão, não é arquivo comum): a barra de
            // status, como antes. O limite de tamanho não cai aqui: vai para a tela de arquivo que não abre.
            ErroImportar::Arquivo(ErroImportacao::Es(mensagem)) => {
                ErroEmFundo::Mensagem(format!("Não foi possível ler {nome}: {mensagem}"))
            }
            outro => {
                if let Some(laudo) = outro.laudo_b18() {
                    ErroEmFundo::ArquivoNaoAbre {
                        nome: nome.to_owned(),
                        laudo: Box::new(laudo),
                    }
                } else {
                    ErroEmFundo::Mensagem(format!("Não foi possível importar {nome}: {outro}"))
                }
            }
        })
}

/// A leitura conferida e a interpretação de um `.glb` do acervo, na thread de trabalho. Um erro
/// vira a mensagem de recusa; o cancelamento vira a mensagem de cancelado.
fn ler_do_acervo_em_fundo(
    pedido: PedidoDeImportacao,
    acervo: &Acervos,
    id: &str,
    nome: &str,
    acomp: &Acompanhamento,
) -> Desfecho {
    pedido
        .preparar_objeto_do_acervo(acervo, id, acomp)
        .map(|preparado| {
            preparado.aquecer_impressao_de_geometria();
            Preparado::ObjetoDoAcervo(Box::new(preparado))
        })
        .map_err(|erro| match erro {
            ErroImportar::Arquivo(ErroImportacao::Cancelado) => {
                ErroEmFundo::Mensagem(ErroImportacao::Cancelado.to_string())
            }
            outro => ErroEmFundo::Mensagem(format!("Não foi possível inserir {nome}: {outro}")),
        })
}

/// A fração da barra (de 0 a 1). Sem fração conhecida, a barra fica vazia.
pub fn fracao_da_barra(progresso: &Progresso) -> f32 {
    progresso
        .fracao
        .filter(|f| f.is_finite())
        .map_or(0.0, |f| f.clamp(0.0, 1.0) as f32)
}

/// O texto do painel: "Importando <nome>… <etapa> <porcentagem>". Sem fração, só a etapa.
pub fn texto_do_painel(nome: &str, progresso: &Progresso) -> String {
    let etapa = if progresso.etapa.is_empty() {
        "Lendo o modelo"
    } else {
        progresso.etapa.as_str()
    };
    match progresso.fracao.filter(|f| f.is_finite()) {
        Some(fracao) => format!(
            "Importando {nome}… {etapa} {:.0}%",
            fracao.clamp(0.0, 1.0) * 100.0
        ),
        None => format!("Importando {nome}… {etapa}"),
    }
}

/// Começa a importação de `caminho` em segundo plano: o painel aparece e a barra de status diz o
/// que se lê. Uma falha (a sessão em modo de leitura, por exemplo) vai para a barra de status e
/// nada começa.
pub fn comecar(app: &Janela, e: &mut Estado, caminho: PathBuf) {
    if let Some(recusa) = recusa_de_nova_importacao(e.leitura_em_curso.as_ref()) {
        e.projeto.sessao.definir_mensagem(recusa.to_string());
        e.projeto.sessao.cancelar_troca();
        redesenhar(app, e);
        return;
    }
    if e.abertura_em_curso.is_some() {
        e.projeto.sessao.definir_mensagem(
            "Há um projeto abrindo; espere ele abrir ou cancele a abertura.".to_string(),
        );
        e.projeto.sessao.cancelar_troca();
        redesenhar(app, e);
        return;
    }
    let nome = nome_do_arquivo(&caminho);
    let resultado = e
        .projeto
        .sessao
        .pedido_de_importacao()
        .map_err(|erro| erro.to_string())
        .and_then(|pedido| {
            LeituraEmCurso::iniciar(caminho, pedido).map_err(|erro| erro.to_string())
        });
    match resultado {
        Ok(leitura) => {
            // O bloco à espera de troca vai com a leitura: a marca sai da sessão agora.
            let leitura = leitura.com_troca(e.projeto.sessao.tomar_troca_pendente());
            app.set_importando(true);
            app.set_texto_importando(format!("Importando {nome}…").into());
            app.set_fracao_importando(0.0);
            e.projeto
                .sessao
                .definir_mensagem(format!("Importando {nome}…"));
            e.leitura_em_curso = Some(leitura);
        }
        Err(mensagem) => {
            e.projeto
                .sessao
                .definir_mensagem(format!("Não foi possível importar {nome}: {mensagem}"));
            e.projeto.sessao.cancelar_troca();
        }
    }
    redesenhar(app, e);
}

/// Começa a leitura e interpretação de um objeto `.glb` do acervo em segundo plano: o painel
/// aparece enquanto a thread trabalha e o tique aplica no projeto ao terminar. Uma falha imediata
/// (sessão somente leitura ou outra operação em curso) vai para a barra de status e para o aviso
/// da tela do acervo.
pub fn comecar_do_acervo(app: &Janela, e: &mut Estado, acervo: Arc<Acervos>, id: String) {
    if let Some(recusa) = recusa_de_nova_importacao(e.leitura_em_curso.as_ref()) {
        e.projeto.sessao.definir_mensagem(recusa.to_string());
        e.acervo.mostrar_aviso(recusa.to_string());
        crate::acervo_ui::atualizar(app, e);
        redesenhar(app, e);
        return;
    }
    if e.abertura_em_curso.is_some() {
        let aviso = "Há um projeto abrindo; espere ele abrir ou cancele a abertura.";
        e.projeto.sessao.definir_mensagem(aviso.to_string());
        e.acervo.mostrar_aviso(aviso.to_string());
        crate::acervo_ui::atualizar(app, e);
        redesenhar(app, e);
        return;
    }
    let nome = acervo
        .item(&id)
        .map_or_else(|| id.clone(), |i| i.nome.clone());
    let resultado = e
        .projeto
        .sessao
        .pedido_de_importacao()
        .map_err(|erro| erro.to_string())
        .and_then(|pedido| {
            LeituraEmCurso::iniciar_do_acervo(acervo, id, pedido).map_err(|erro| erro.to_string())
        });
    match resultado {
        Ok(leitura) => {
            app.set_importando(true);
            app.set_texto_importando(format!("Importando {nome}…").into());
            app.set_fracao_importando(0.0);
            e.projeto
                .sessao
                .definir_mensagem(format!("Importando {nome}…"));
            e.leitura_em_curso = Some(leitura);
        }
        Err(mensagem) => {
            let texto = format!("Não foi possível inserir {nome}: {mensagem}");
            e.projeto.sessao.definir_mensagem(texto.clone());
            e.acervo.mostrar_aviso(texto);
        }
    }
    crate::acervo_ui::atualizar(app, e);
    redesenhar(app, e);
}

/// Começa a inserção de um item da biblioteca da empresa em segundo plano (ver
/// [`LeituraEmCurso::iniciar_da_biblioteca`]). Mesmas recusas de [`comecar_do_acervo`]: outra leitura em curso ou
/// projeto abrindo; a falha vai para a barra e para o aviso da tela do acervo.
pub fn comecar_da_biblioteca(app: &Janela, e: &mut Estado, pasta: PathBuf, item: ItemDaBiblioteca) {
    if let Some(recusa) = recusa_de_nova_importacao(e.leitura_em_curso.as_ref()) {
        e.projeto.sessao.definir_mensagem(recusa.to_string());
        e.acervo.mostrar_aviso(recusa.to_string());
        crate::acervo_ui::atualizar(app, e);
        redesenhar(app, e);
        return;
    }
    if e.abertura_em_curso.is_some() {
        let aviso = "Há um projeto abrindo; espere ele abrir ou cancele a abertura.";
        e.projeto.sessao.definir_mensagem(aviso.to_string());
        e.acervo.mostrar_aviso(aviso.to_string());
        crate::acervo_ui::atualizar(app, e);
        redesenhar(app, e);
        return;
    }
    let nome = item.nome.clone();
    let resultado = e
        .projeto
        .sessao
        .pedido_de_importacao()
        .map_err(|erro| erro.to_string())
        .and_then(|pedido| {
            LeituraEmCurso::iniciar_da_biblioteca(pasta, item, pedido)
                .map_err(|erro| erro.to_string())
        });
    match resultado {
        Ok(leitura) => {
            app.set_importando(true);
            app.set_texto_importando(format!("Inserindo {nome}…").into());
            app.set_fracao_importando(0.0);
            e.projeto
                .sessao
                .definir_mensagem(format!("Inserindo {nome} da biblioteca…"));
            e.leitura_em_curso = Some(leitura);
        }
        Err(mensagem) => {
            let texto = format!("Não foi possível inserir {nome}: {mensagem}");
            e.projeto.sessao.definir_mensagem(texto.clone());
            e.acervo.mostrar_aviso(texto);
        }
    }
    crate::acervo_ui::atualizar(app, e);
    redesenhar(app, e);
}

/// O botão Cancelar. A inserção da biblioteca é solta na hora (ver [`cancelar_leitura`]): a barra diz "Importação
/// cancelada." e a lista do acervo também. As outras leituras pedem a parada, e o tique diz "Cancelando…".
pub fn cancelar_em_curso(app: &Janela, e: &mut Estado) {
    // Uma pergunta de memória aberta some na hora; a leitura só para no próximo ponto de checagem.
    app.set_aviso_de_memoria("".into());
    if cancelar_leitura(&mut e.leitura_em_curso) {
        app.set_importando(false);
        e.projeto
            .sessao
            .definir_mensagem(MENSAGEM_CANCELADA.to_string());
        e.projeto.sessao.cancelar_troca();
        e.acervo.mostrar_aviso(MENSAGEM_CANCELADA.to_string());
        crate::acervo_ui::atualizar(app, e);
    }
}

/// O botão Continuar da pergunta de memória: a leitura segue e o aviso some na hora.
pub fn continuar_em_curso(app: &Janela, e: &mut Estado) {
    if let Some(leitura) = e.leitura_em_curso.as_ref() {
        leitura.continuar();
    }
    app.set_aviso_de_memoria("".into());
}

/// O que Cancelar faz com a leitura em curso. A inserção da biblioteca é solta na hora: com a rede travada a leitura
/// não responde, e a janela não pode esperar por ela (N2). As outras pedem a parada e seguem até o próximo ponto de
/// checagem. Devolve `true` se soltou a leitura.
pub fn cancelar_leitura(leitura: &mut Option<LeituraEmCurso>) -> bool {
    let Some(em_curso) = leitura.as_ref() else {
        return false;
    };
    if em_curso.da_biblioteca {
        abandonar_leitura(leitura);
        true
    } else {
        em_curso.cancelar();
        false
    }
}

/// Solta a leitura em curso sem esperar: o projeto está sendo trocado ou a janela fecha. A thread
/// para no próximo ponto de checagem e o resultado é descartado.
pub fn abandonar(e: &mut Estado) {
    abandonar_leitura(&mut e.leitura_em_curso);
}

/// Solta a leitura que espera a pergunta de memória de um .skp, quando a janela fecha: a pergunta some, a leitura
/// para e a barra diz que a importação foi cancelada. Sem pergunta aberta, não faz nada.
pub fn soltar_pergunta(app: &Janela, e: &mut Estado) {
    let pergunta_aberta = e
        .leitura_em_curso
        .as_ref()
        .is_some_and(|leitura| leitura.aviso_de_memoria().is_some());
    if !pergunta_aberta {
        return;
    }
    abandonar(e);
    app.set_importando(false);
    app.set_aviso_de_memoria("".into());
    e.projeto.sessao.cancelar_troca();
    e.projeto
        .sessao
        .definir_mensagem(MENSAGEM_CANCELADA.to_string());
}

/// Solta a leitura guardada em `leitura`, se há: pede a parada e tira a leitura (o resultado que chegar depois é
/// descartado, porque ninguém mais o recebe). Pura, para o teste da troca de projeto.
pub fn abandonar_leitura(leitura: &mut Option<LeituraEmCurso>) {
    if let Some(em_curso) = leitura.take() {
        em_curso.cancelar();
    }
}

/// O tique da janela: mostra o progresso da leitura em curso e, quando ela termina, abre a tela
/// de importação, aplica o objeto do acervo no projeto, ou põe o erro na barra de status. Sem
/// leitura, esconde o painel.
pub fn tique(app: &Janela, e: &mut Estado) {
    let (do_acervo, troca, evento) = match e.leitura_em_curso.as_ref() {
        Some(leitura) => (leitura.do_acervo(), leitura.troca(), leitura.passo()),
        None => {
            app.set_importando(false);
            app.set_aviso_de_memoria("".into());
            return;
        }
    };
    // O aviso de memória só existe enquanto a pergunta está aberta.
    let aviso = match &evento {
        Evento::PerguntarMemoria { texto } => texto.clone(),
        _ => String::new(),
    };
    app.set_aviso_de_memoria(aviso.into());
    match evento {
        Evento::PerguntarMemoria { .. } => {}
        Evento::Progresso { texto, fracao } => {
            app.set_texto_importando(texto.into());
            app.set_fracao_importando(fracao);
        }
        Evento::Abrir(importacao) => {
            e.leitura_em_curso = None;
            app.set_importando(false);
            e.arquivo_nao_abre = None;
            e.importacao = Some(TelaDeImportacao::nova(*importacao).com_troca(troca));
            e.versao_da_previa = 0;
            espelhar_importacao(app, e, "");
            redesenhar(app, e);
        }
        Evento::ArquivoNaoAbre { nome, laudo } => {
            e.leitura_em_curso = None;
            app.set_importando(false);
            e.importacao = None;
            e.projeto.sessao.cancelar_troca();
            e.arquivo_nao_abre = Some(TelaArquivoNaoAbre::de_laudo(nome, &laudo));
            espelhar_importacao(app, e, "");
            redesenhar(app, e);
        }
        Evento::InserirReceita(receita) => {
            e.leitura_em_curso = None;
            app.set_importando(false);
            let resultado = e.projeto.sessao.inserir_objeto_parametrico_com_nome(
                receita.receita,
                &receita.nome,
                &receita.arquivo,
                None,
            );
            if let Err(erro) = resultado {
                let texto = format!("Não foi possível inserir {}: {erro}", receita.nome);
                e.projeto.sessao.definir_mensagem(texto.clone());
                e.acervo.mostrar_aviso(texto);
            } else {
                e.acervo.fechar();
            }
            crate::acervo_ui::atualizar(app, e);
            redesenhar(app, e);
        }
        Evento::InserirDoAcervo(preparado) => {
            e.leitura_em_curso = None;
            app.set_importando(false);
            let resultado = e
                .projeto
                .sessao
                .aplicar_objeto_do_acervo_preparado(&preparado, None);
            if resultado.is_ok() {
                e.acervo.fechar();
            } else {
                e.acervo
                    .mostrar_aviso(e.projeto.sessao.mensagem().to_owned());
            }
            crate::acervo_ui::atualizar(app, e);
            redesenhar(app, e);
        }
        Evento::Mensagem(mensagem) => {
            e.leitura_em_curso = None;
            app.set_importando(false);
            e.projeto.sessao.definir_mensagem(mensagem.clone());
            e.projeto.sessao.cancelar_troca();
            if do_acervo {
                e.acervo.mostrar_aviso(mensagem);
                crate::acervo_ui::atualizar(app, e);
            }
            redesenhar(app, e);
        }
    }
}

#[cfg(test)]
mod testes {
    use std::time::Instant;

    use super::*;

    const OBJ: &str = "o tri\nv 0 0 0\nv 100 0 0\nv 0 100 0\nf 1 2 3\n";

    fn pedido() -> PedidoDeImportacao {
        editor::Sessao::nova()
            .pedido_de_importacao()
            .expect("pedido de importação")
    }

    /// Grava um arquivo temporário do teste (com o nome do teste, para não colidir).
    fn arquivo_temporario(nome: &str, conteudo: &[u8]) -> PathBuf {
        let caminho = std::env::temp_dir().join(format!("axiordos-{}-{nome}", std::process::id()));
        std::fs::write(&caminho, conteudo).expect("gravar o arquivo do teste");
        caminho
    }

    /// Espera o desfecho da thread (no máximo 10 s).
    fn esperar(leitura: &LeituraEmCurso) -> Desfecho {
        let limite = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(desfecho) = leitura.receber() {
                return desfecho;
            }
            assert!(Instant::now() < limite, "a leitura não terminou em 10 s");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// O leitor de .skp aceita uma leitura por vez no processo: os testes que leem um .skp entram um de cada
    /// vez, senão um deles pode achar o leitor ocupado.
    #[cfg(feature = "skp")]
    fn vez_do_skp() -> std::sync::MutexGuard<'static, ()> {
        static VEZ: std::sync::Mutex<()> = std::sync::Mutex::new(());
        VEZ.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Um .skp de verdade e pequeno: a caixa `v06-extruded-box` do corpus do `leitor_skp` (10 KB).
    #[cfg(feature = "skp")]
    fn skp_da_caixa() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../leitor_skp/tests/corpus/testup-2/v06-extruded-box.skp")
    }

    /// Espera o tique que pergunta a memória (no máximo 10 s). Uma leitura que acaba sem perguntar falha o teste.
    #[cfg(feature = "skp")]
    fn esperar_pergunta(leitura: &LeituraEmCurso) -> String {
        let limite = Instant::now() + Duration::from_secs(10);
        loop {
            match leitura.passo() {
                Evento::PerguntarMemoria { texto } => return texto,
                Evento::Progresso { .. } => {}
                _ => panic!("a leitura acabou sem a pergunta de memória"),
            }
            assert!(
                Instant::now() < limite,
                "a pergunta de memória não apareceu em 10 s"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Espera o fim da leitura pelo tique (no máximo 10 s). Uma pergunta de memória aqui falha o teste.
    #[cfg(feature = "skp")]
    fn esperar_evento(leitura: &LeituraEmCurso) -> Evento {
        let limite = Instant::now() + Duration::from_secs(10);
        loop {
            match leitura.passo() {
                Evento::Progresso { .. } => {}
                Evento::PerguntarMemoria { texto } => {
                    panic!("perguntou a memória sem precisar: {texto}")
                }
                fim => return fim,
            }
            assert!(Instant::now() < limite, "a leitura não terminou em 10 s");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[cfg(feature = "skp")]
    #[test]
    fn skp_sem_memoria_pergunta_e_continuar_abre() {
        let _vez = vez_do_skp();
        let leitura = LeituraEmCurso::iniciar_com_memoria(skp_da_caixa(), pedido(), || Some(0))
            .expect("thread da leitura");
        let texto = esperar_pergunta(&leitura);
        assert!(
            texto.starts_with("v06-extruded-box.skp precisa de uns "),
            "{texto}"
        );
        assert!(texto.contains("tem 0,0 GB livres"), "{texto}");
        assert_eq!(leitura.aviso_de_memoria().as_deref(), Some(texto.as_str()));
        leitura.continuar();
        assert!(leitura.aviso_de_memoria().is_none());
        assert!(matches!(esperar_evento(&leitura), Evento::Abrir(_)));
    }

    #[cfg(feature = "skp")]
    #[test]
    fn skp_sem_memoria_cancelar_vai_para_a_mensagem_de_cancelado() {
        let _vez = vez_do_skp();
        let leitura = LeituraEmCurso::iniciar_com_memoria(skp_da_caixa(), pedido(), || Some(0))
            .expect("thread da leitura");
        esperar_pergunta(&leitura);
        leitura.cancelar();
        assert!(leitura.aviso_de_memoria().is_none());
        // A thread termina ao mandar o desfecho (é o último passo dela): o tique recebe a mensagem de cancelado.
        match esperar_evento(&leitura) {
            Evento::Mensagem(mensagem) => assert_eq!(mensagem, MENSAGEM_CANCELADA),
            _ => panic!("cancelar devia dar a mensagem de cancelado"),
        }
    }

    /// Solta a leitura com a pergunta de memória aberta: ela sai de `leitura_em_curso` e a thread termina. A prova
    /// da thread é a contagem do `Arc` que ela guarda (`pergunta`): quando a thread termina, solta o clone e a
    /// contagem volta a 1. (Não se usa `leituras_em_andamento`, porque o `app` não depende de `leitor_skp`.)
    #[cfg(feature = "skp")]
    #[test]
    fn abandonar_com_a_pergunta_aberta_solta_a_leitura() {
        let _vez = vez_do_skp();
        let leitura = LeituraEmCurso::iniciar_com_memoria(skp_da_caixa(), pedido(), || Some(0))
            .expect("thread da leitura");
        esperar_pergunta(&leitura);
        let marca = Arc::clone(&leitura.pergunta);
        let mut em_curso = Some(leitura);
        abandonar_leitura(&mut em_curso);
        assert!(em_curso.is_none());
        let limite = Instant::now() + Duration::from_secs(10);
        while Arc::strong_count(&marca) > 1 {
            assert!(
                Instant::now() < limite,
                "a thread da leitura não saiu em 10 s"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[cfg(feature = "skp")]
    #[test]
    fn skp_com_memoria_de_sobra_nao_pergunta() {
        let _vez = vez_do_skp();
        let leitura =
            LeituraEmCurso::iniciar_com_memoria(skp_da_caixa(), pedido(), || Some(u64::MAX))
                .expect("thread da leitura");
        match esperar_evento(&leitura) {
            Evento::Abrir(_) => {}
            Evento::Mensagem(mensagem) => panic!("sem pergunta, devia abrir: {mensagem}"),
            Evento::ArquivoNaoAbre { nome, .. } => panic!("sem pergunta, {nome} não abriu"),
            _ => panic!("sem pergunta, devia abrir o modelo"),
        }
    }

    #[cfg(feature = "skp")]
    #[test]
    fn skp_com_memoria_desconhecida_nao_pergunta() {
        let _vez = vez_do_skp();
        let leitura = LeituraEmCurso::iniciar_com_memoria(skp_da_caixa(), pedido(), || None)
            .expect("thread da leitura");
        assert!(matches!(esperar_evento(&leitura), Evento::Abrir(_)));
    }

    // Os testes de decisão usam o `acomp` já cancelado: se a decisão errasse e abrisse a pergunta, a espera
    // acabaria logo em `false`, e nunca trava o teste.

    #[test]
    fn memoria_igual_a_necessaria_nao_pergunta() {
        let pergunta = Mutex::new(PerguntaDeMemoria::Nenhuma);
        let acomp = Acompanhamento::default();
        acomp.cancelar();
        assert!(autorizar_memoria(&pergunta, &acomp, Some(4096), 4096));
        assert_eq!(*travar(&pergunta), PerguntaDeMemoria::Nenhuma);
    }

    #[test]
    fn memoria_que_cabe_ou_nao_se_sabe_nao_pergunta() {
        let pergunta = Mutex::new(PerguntaDeMemoria::Nenhuma);
        let acomp = Acompanhamento::default();
        acomp.cancelar();
        assert!(autorizar_memoria(&pergunta, &acomp, Some(u64::MAX), 1));
        assert!(autorizar_memoria(&pergunta, &acomp, None, u64::MAX));
        assert_eq!(*travar(&pergunta), PerguntaDeMemoria::Nenhuma);
    }

    #[test]
    fn cancelar_na_pergunta_devolve_false() {
        let pergunta = Mutex::new(PerguntaDeMemoria::Nenhuma);
        let acomp = Acompanhamento::default();
        acomp.cancelar();
        assert!(!autorizar_memoria(&pergunta, &acomp, Some(0), 1));
    }

    #[test]
    fn texto_do_aviso_arredonda_a_necessaria_para_cima_e_a_livre_para_baixo() {
        // 2 GB + 1 byte precisa de 2,1 (para cima); 2 GB livres são 2,0.
        assert_eq!(
            texto_do_aviso("caixa.skp", 2_147_483_649, 2_147_483_648),
            "caixa.skp precisa de uns 2,1 GB de memória e este computador tem 2,0 GB livres. Se continuar, o programa pode fechar sozinho. Para não arriscar, cancele, salve o projeto e feche outros programas."
        );
        // 4.080.218.931 bytes são 3,8 GB; 3 GB livres exatos são 3,0.
        assert_eq!(
            texto_do_aviso("caixa.skp", 4_080_218_931, 3_221_225_472),
            "caixa.skp precisa de uns 3,8 GB de memória e este computador tem 3,0 GB livres. Se continuar, o programa pode fechar sozinho. Para não arriscar, cancele, salve o projeto e feche outros programas."
        );
    }

    #[cfg(feature = "skp")]
    #[test]
    fn skp_grande_demais_vai_para_a_tela_com_o_limite_em_mb() {
        // Um .skp esparso de 500 MB + 1 byte: passa do limite e é recusado antes de ser lido.
        let caminho = arquivo_temporario("fundo-skp-grande.skp", b"");
        let arquivo = std::fs::File::create(&caminho).expect("criar o arquivo do teste");
        arquivo
            .set_len(500 * 1024 * 1024 + 1)
            .expect("tamanho esparso");
        drop(arquivo);
        let acomp = Acompanhamento::default();
        let resultado = ler_em_fundo(pedido(), &caminho, "grande.skp", &acomp);
        let _ = std::fs::remove_file(&caminho);
        match resultado {
            Err(ErroEmFundo::ArquivoNaoAbre { laudo, .. }) => {
                assert!(
                    format!("{laudo:?}").contains("500,0 MB"),
                    "laudo: {laudo:?}"
                );
            }
            _ => panic!("esperava a tela de arquivo que não abre"),
        }
    }

    #[test]
    fn ler_em_fundo_devolve_a_importacao_do_arquivo() {
        let caminho = arquivo_temporario("fundo-ok.obj", OBJ.as_bytes());
        let acomp = Acompanhamento::default();
        let resultado = ler_em_fundo(pedido(), &caminho, "tri.obj", &acomp);
        let _ = std::fs::remove_file(&caminho);
        match resultado.expect("o OBJ se lê") {
            Preparado::Importacao(importacao) => {
                assert_eq!(importacao.nome(), "tri");
                assert!(
                    importacao.indice_do_arquiteto_calculado(),
                    "a leitura em fundo devia deixar o índice do arquiteto calculado"
                );
            }
            Preparado::ObjetoDoAcervo(_) | Preparado::Receita(_) => {
                panic!("esperava importação comum")
            }
        }
    }

    #[test]
    fn a_thread_entrega_o_desfecho_pelo_canal() {
        let caminho = arquivo_temporario("fundo-canal.obj", OBJ.as_bytes());
        let leitura = LeituraEmCurso::iniciar(caminho.clone(), pedido()).expect("thread");
        let desfecho = esperar(&leitura);
        let _ = std::fs::remove_file(&caminho);
        let nome_do_arquivo = super::nome_do_arquivo(&caminho);
        let stem = caminho.file_stem().and_then(|s| s.to_str()).expect("nome");
        assert_eq!(leitura.nome(), nome_do_arquivo);
        match desfecho.expect("o OBJ se lê") {
            Preparado::Importacao(importacao) => assert_eq!(importacao.nome(), stem),
            Preparado::ObjetoDoAcervo(_) | Preparado::Receita(_) => {
                panic!("esperava importação comum")
            }
        }
    }

    #[test]
    fn cancelado_antes_da_leitura_da_a_mensagem_de_cancelado() {
        let caminho = arquivo_temporario("fundo-cancelado.obj", OBJ.as_bytes());
        let acomp = Acompanhamento::default();
        acomp.cancelar();
        let resultado = ler_em_fundo(pedido(), &caminho, "tri.obj", &acomp);
        let _ = std::fs::remove_file(&caminho);
        assert!(
            matches!(resultado, Err(ErroEmFundo::Mensagem(ref m)) if m == "Importação cancelada.")
        );
    }

    #[test]
    fn arquivo_que_nao_existe_da_a_mensagem_de_leitura() {
        let caminho = std::env::temp_dir().join("axiordos-nao-existe-de-verdade.obj");
        let acomp = Acompanhamento::default();
        let Err(erro) = ler_em_fundo(pedido(), &caminho, "sumiu.obj", &acomp) else {
            panic!("um arquivo que não existe não se lê");
        };
        let ErroEmFundo::Mensagem(mensagem) = erro else {
            panic!("esperava ErroEmFundo::Mensagem, veio {erro:?}");
        };
        assert!(
            mensagem.starts_with("Não foi possível ler sumiu.obj: "),
            "{mensagem}"
        );
    }

    #[test]
    fn texto_do_painel_mostra_a_etapa_e_a_porcentagem() {
        let progresso = Progresso {
            etapa: "Lendo o .skp".into(),
            rotulo: String::new(),
            fracao: Some(0.4),
        };
        assert_eq!(
            texto_do_painel("caixa.skp", &progresso),
            "Importando caixa.skp… Lendo o .skp 40%"
        );
    }

    #[test]
    fn texto_do_painel_sem_fracao_so_mostra_a_etapa() {
        let progresso = Progresso {
            etapa: "Montando a cena".into(),
            rotulo: String::new(),
            fracao: None,
        };
        assert_eq!(
            texto_do_painel("caixa.skp", &progresso),
            "Importando caixa.skp… Montando a cena"
        );
    }

    #[test]
    fn texto_do_painel_sem_etapa_diz_que_se_le_o_modelo() {
        let progresso = Progresso {
            etapa: String::new(),
            rotulo: String::new(),
            fracao: None,
        };
        assert_eq!(
            texto_do_painel("caixa.obj", &progresso),
            "Importando caixa.obj… Lendo o modelo"
        );
    }

    #[test]
    fn fracao_da_barra_fica_entre_zero_e_um() {
        let com = |fracao| Progresso {
            etapa: String::new(),
            rotulo: String::new(),
            fracao,
        };
        assert_eq!(fracao_da_barra(&com(None)), 0.0);
        assert_eq!(fracao_da_barra(&com(Some(1.7))), 1.0);
        assert_eq!(fracao_da_barra(&com(Some(-0.5))), 0.0);
        assert_eq!(fracao_da_barra(&com(Some(f64::NAN))), 0.0);
        assert_eq!(fracao_da_barra(&com(Some(0.25))), 0.25);
    }
}

/// O estado da importação em curso, sem janela e sem thread: o canal é alimentado pelo teste.
#[cfg(test)]
mod testes_de_estado {
    use std::sync::mpsc;
    use std::time::Instant;

    use importador::recursos::SemRecursos;

    use super::*;

    const OBJ: &str = "o tri\nv 0 0 0\nv 100 0 0\nv 0 100 0\nf 1 2 3\n";

    fn leitura_sem_thread(nome: &str) -> (LeituraEmCurso, mpsc::Sender<Desfecho>) {
        let (enviar, resposta) = mpsc::channel();
        let leitura =
            LeituraEmCurso::montar(nome.into(), false, Acompanhamento::default(), resposta);
        (leitura, enviar)
    }

    fn importacao_do_obj() -> Importacao {
        editor::Sessao::nova()
            .pedido_de_importacao()
            .expect("pedido de importação")
            .preparar(
                OBJ.as_bytes(),
                "t.obj",
                &SemRecursos,
                &Acompanhamento::default(),
            )
            .expect("importar o OBJ de teste")
    }

    #[test]
    fn sem_resultado_o_passo_e_o_progresso_da_leitura() {
        let (leitura, _enviar) = leitura_sem_thread("t.obj");
        match leitura.passo() {
            Evento::Progresso { texto, fracao } => {
                assert_eq!(texto, "Importando t.obj… Lendo o modelo");
                assert_eq!(fracao, 0.0);
            }
            _ => panic!("sem resultado, a leitura segue com o progresso"),
        }
    }

    #[test]
    fn cancelar_antes_do_resultado_descarta_o_modelo_que_chega() {
        let (leitura, enviar) = leitura_sem_thread("t.obj");
        leitura.cancelar();
        match leitura.passo() {
            Evento::Progresso { texto, .. } => {
                assert_eq!(texto, "Cancelando a importação de t.obj…");
            }
            _ => panic!("cancelado e sem resultado, o painel mostra o cancelamento"),
        }
        // O modelo chega depois do Cancelar: não se abre a tela, a barra diz que foi cancelada.
        enviar
            .send(Ok(Preparado::Importacao(Box::new(importacao_do_obj()))))
            .unwrap();
        match leitura.passo() {
            Evento::Mensagem(mensagem) => assert_eq!(mensagem, MENSAGEM_CANCELADA),
            Evento::Abrir(_) | Evento::InserirDoAcervo(_) | Evento::InserirReceita(_) => {
                panic!("cancelada, a tela de importação não pode abrir")
            }
            Evento::ArquivoNaoAbre { .. } => {
                panic!("cancelada, a tela de arquivo não abre não pode abrir")
            }
            Evento::Progresso { .. } => panic!("a leitura já tinha terminado"),
            Evento::PerguntarMemoria { .. } => {
                panic!("cancelada, não se pergunta mais a memória")
            }
        }
    }

    #[test]
    fn cancelado_com_o_erro_de_cancelamento_da_a_mensagem_de_cancelada() {
        let (leitura, enviar) = leitura_sem_thread("t.obj");
        leitura.cancelar();
        enviar
            .send(Err(ErroEmFundo::Mensagem(MENSAGEM_CANCELADA.to_string())))
            .unwrap();
        assert!(matches!(leitura.passo(), Evento::Mensagem(m) if m == MENSAGEM_CANCELADA));
    }

    #[test]
    fn sucesso_sem_cancelar_abre_a_tela() {
        let (leitura, enviar) = leitura_sem_thread("t.obj");
        enviar
            .send(Ok(Preparado::Importacao(Box::new(importacao_do_obj()))))
            .unwrap();
        assert!(matches!(leitura.passo(), Evento::Abrir(_)));
    }

    #[test]
    fn erro_vai_para_a_barra_de_status() {
        let (leitura, enviar) = leitura_sem_thread("t.obj");
        enviar
            .send(Err(ErroEmFundo::Mensagem(
                "Não foi possível importar t.obj: arquivo ruim".into(),
            )))
            .unwrap();
        match leitura.passo() {
            Evento::Mensagem(mensagem) => {
                assert_eq!(mensagem, "Não foi possível importar t.obj: arquivo ruim");
            }
            _ => panic!("um erro vai para a barra de status"),
        }
    }

    #[test]
    fn thread_que_some_sem_resultado_diz_que_a_leitura_foi_interrompida() {
        let (leitura, enviar) = leitura_sem_thread("t.obj");
        drop(enviar);
        assert!(matches!(
            leitura.passo(),
            Evento::Mensagem(m) if m == "A leitura de t.obj foi interrompida."
        ));
    }

    #[test]
    fn segunda_importacao_e_recusada_enquanto_ha_leitura() {
        assert!(recusa_de_nova_importacao(None).is_none());
        let (leitura, _enviar) = leitura_sem_thread("t.obj");
        assert!(recusa_de_nova_importacao(Some(&leitura)).is_some());
    }

    /// O desfecho da leitura, esperando até 10 s (a thread de trabalho entrega pelo canal).
    fn esperar_desfecho(leitura: &LeituraEmCurso) -> Desfecho {
        let limite = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(desfecho) = leitura.receber() {
                return desfecho;
            }
            assert!(Instant::now() < limite, "a leitura não terminou em 10 s");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Uma pasta da biblioteca com um item (GLB de `glb`, receita opcional), em pasta temporária nova.
    fn item_guardado(
        glb: &[u8],
        nome: &str,
        receita: Option<serde_json::Value>,
    ) -> (PathBuf, editor::biblioteca::ItemDaBiblioteca) {
        item_guardado_com(glb, nome, receita, None)
    }

    /// Como [`item_guardado`], com o crédito do objeto (JSON, como o item o grava).
    fn item_guardado_com(
        glb: &[u8],
        nome: &str,
        receita: Option<serde_json::Value>,
        credito: Option<serde_json::Value>,
    ) -> (PathBuf, editor::biblioteca::ItemDaBiblioteca) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        let pasta = std::env::temp_dir().join(format!(
            "importacao-fundo-biblioteca-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&pasta);
        editor::biblioteca::criar_pasta_padrao(&pasta).unwrap();
        let medida = editor::biblioteca_empresa::medida_do_glb(glb).unwrap();
        let novo = editor::biblioteca::NovoItem {
            nome: nome.to_owned(),
            subcategoria: acervo::Subcategoria::Decoracao,
            apoio: acervo::Apoio::Chao,
            medida_mm: medida,
            fonte: None,
            licenca: None,
            receita,
            credito,
        };
        let item = editor::biblioteca::guardar(&pasta, &novo, glb, None).unwrap();
        (pasta, item)
    }

    #[test]
    fn troca_de_projeto_solta_a_insercao_da_biblioteca() {
        // B1: a inserção da biblioteca ocupa a leitura em curso (recusa outra) e, na troca de projeto, é
        // solta: o objeto não pode cair no projeto novo.
        let (leitura, _enviar) = leitura_sem_thread("Coifa do cliente Silva");
        let leitura = LeituraEmCurso {
            da_biblioteca: true,
            ..leitura
        };
        let acomp = leitura.acomp.clone();
        let mut em_curso = Some(leitura);
        assert!(recusa_de_nova_importacao(em_curso.as_ref()).is_some());
        abandonar_leitura(&mut em_curso);
        assert!(em_curso.is_none());
        assert!(acomp.cancelado(), "a inserção solta tem de parar");
    }

    #[test]
    fn resultado_tardio_da_insercao_nao_tem_para_onde_ir_depois_da_troca() {
        // B1: a troca de projeto solta a inserção do projeto que sai. Depois disso o resultado que a thread entrega
        // não encontra quem o receba: nada entra no projeto novo.
        let (leitura, enviar) = leitura_sem_thread("Coifa do cliente Silva");
        let leitura = LeituraEmCurso {
            da_biblioteca: true,
            ..leitura
        };
        let mut em_curso = Some(leitura);
        abandonar_leitura(&mut em_curso);
        let tardio = Ok(Preparado::Receita(Box::new(ReceitaDaBiblioteca {
            receita: objetos::padrao(&modelo::TipoParametrico::Forno),
            nome: "Coifa do cliente Silva".into(),
            arquivo: "biblioteca-da-empresa-x.glb".into(),
        })));
        assert!(
            enviar.send(tardio).is_err(),
            "a leitura solta não recebe o resultado: o projeto novo não recebe o objeto"
        );
        assert!(em_curso.is_none());
    }

    #[test]
    fn insercao_da_biblioteca_sem_receita_entrega_o_objeto_com_o_nome_do_item() {
        let glb = objetos::gerar_glb(&objetos::padrao(&modelo::TipoParametrico::Fogao {
            bocas: 4,
        }))
        .unwrap();
        let (pasta, item) = item_guardado(&glb, "Caixa da empresa", None);
        let pedido = editor::Sessao::nova().pedido_de_importacao().unwrap();
        let leitura = LeituraEmCurso::iniciar_da_biblioteca(pasta.clone(), item, pedido).unwrap();
        assert!(leitura.da_biblioteca);
        match esperar_desfecho(&leitura) {
            Ok(Preparado::ObjetoDoAcervo(preparado)) => {
                assert_eq!(preparado.nome(), "Caixa da empresa")
            }
            outro => panic!("esperava o objeto pronto, veio {}", outro.is_ok()),
        }
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn insercao_da_biblioteca_com_receita_entrega_a_receita_e_o_nome_do_item() {
        let fogao = objetos::padrao(&modelo::TipoParametrico::Fogao { bocas: 4 });
        let glb = objetos::gerar_glb(&fogao).unwrap();
        let receita = serde_json::to_value(fogao).unwrap();
        let (pasta, item) = item_guardado(&glb, "Fogão do cliente", Some(receita));
        let pedido = editor::Sessao::nova().pedido_de_importacao().unwrap();
        let leitura = LeituraEmCurso::iniciar_da_biblioteca(pasta.clone(), item, pedido).unwrap();
        match esperar_desfecho(&leitura) {
            Ok(Preparado::Receita(r)) => {
                assert_eq!(r.nome, "Fogão do cliente");
                assert_eq!(r.receita, fogao);
            }
            outro => panic!("esperava a receita, veio {}", outro.is_ok()),
        }
        let _ = std::fs::remove_dir_all(&pasta);
    }

    /// O crédito do objeto do acervo, como o item o leva (os sete campos do `CreditoDoObjeto`).
    fn credito_de_item() -> modelo::CreditoDoObjeto {
        modelo::CreditoDoObjeto {
            titulo: "Cadeira (original)".into(),
            autor: "Maria de Teste".into(),
            url: "https://exemplo.org/cadeira".into(),
            licenca: "CC-BY-4.0".into(),
            alterado: "malha simplificada no Axiordos Arq".into(),
            fonte: "Exemplo".into(),
            aviso: Some("Copyright Maria de Teste".into()),
        }
    }

    #[test]
    fn insercao_real_da_biblioteca_leva_o_credito_do_item_ao_projeto() {
        // I2: o caminho que o programa usa (`inserir_da_biblioteca_em_fundo`, pela leitura em curso) entrega o
        // crédito do item ao objeto do projeto. Trocar o crédito por `None` nessa chamada derruba este teste.
        let glb = objetos::gerar_glb(&objetos::padrao(&modelo::TipoParametrico::Fogao {
            bocas: 4,
        }))
        .unwrap();
        let credito = credito_de_item();
        let (pasta, item) = item_guardado_com(
            &glb,
            "Cadeira CC",
            None,
            Some(serde_json::to_value(&credito).unwrap()),
        );
        let pedido = editor::Sessao::nova().pedido_de_importacao().unwrap();
        let leitura = LeituraEmCurso::iniciar_da_biblioteca(pasta.clone(), item, pedido).unwrap();
        let preparado = match esperar_desfecho(&leitura) {
            Ok(Preparado::ObjetoDoAcervo(preparado)) => preparado,
            outro => panic!("esperava o objeto pronto, veio {}", outro.is_ok()),
        };
        let mut sessao = editor::Sessao::nova();
        let id = sessao
            .aplicar_objeto_do_acervo_preparado(&preparado, None)
            .unwrap();
        assert_eq!(
            sessao.projeto().obter(id).and_then(|m| m.credito.clone()),
            Some(credito)
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn insercao_real_com_credito_e_receita_entra_como_glb_com_o_credito() {
        // Item com crédito e receita: entra o GLB guardado (não o eletrodoméstico gerado pela receita), com o crédito.
        let fogao = objetos::padrao(&modelo::TipoParametrico::Fogao { bocas: 4 });
        let glb = objetos::gerar_glb(&fogao).unwrap();
        let credito = credito_de_item();
        let (pasta, item) = item_guardado_com(
            &glb,
            "Fogão CC",
            Some(serde_json::to_value(fogao).unwrap()),
            Some(serde_json::to_value(&credito).unwrap()),
        );
        let pedido = editor::Sessao::nova().pedido_de_importacao().unwrap();
        let leitura = LeituraEmCurso::iniciar_da_biblioteca(pasta.clone(), item, pedido).unwrap();
        let preparado = match esperar_desfecho(&leitura) {
            Ok(Preparado::ObjetoDoAcervo(preparado)) => preparado,
            Ok(Preparado::Receita(_)) => panic!("com crédito, não entra a receita"),
            outro => panic!("esperava o objeto pronto, veio {}", outro.is_ok()),
        };
        let mut sessao = editor::Sessao::nova();
        let id = sessao
            .aplicar_objeto_do_acervo_preparado(&preparado, None)
            .unwrap();
        assert_eq!(
            sessao.projeto().obter(id).and_then(|m| m.credito.clone()),
            Some(credito)
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn cancelar_a_insercao_da_biblioteca_solta_a_leitura_presa() {
        // N2: a leitura não responde (a rede travou: o canal fica mudo). Cancelar a solta na hora, sem esperar.
        let (leitura, _resposta_que_nao_vem) = leitura_sem_thread("Caixa da empresa");
        let leitura = LeituraEmCurso {
            da_biblioteca: true,
            ..leitura
        };
        let acomp = leitura.acomp.clone();
        let mut em_curso = Some(leitura);
        assert!(
            cancelar_leitura(&mut em_curso),
            "a inserção da biblioteca é solta"
        );
        assert!(em_curso.is_none(), "a leitura presa sai da tela");
        assert!(acomp.cancelado(), "a thread recebe a parada");
    }

    #[test]
    fn cancelar_outra_leitura_so_pede_a_parada_e_segue() {
        let (leitura, _enviar) = leitura_sem_thread("t.obj");
        let mut em_curso = Some(leitura);
        assert!(!cancelar_leitura(&mut em_curso));
        assert!(em_curso.as_ref().is_some_and(LeituraEmCurso::cancelando));
    }

    #[test]
    fn cancelar_a_insercao_diz_que_cancela_a_insercao() {
        // N12: durante o cancelamento o painel diz "inserção", não "importação".
        let (leitura, _enviar) = leitura_sem_thread("Caixa");
        let leitura = LeituraEmCurso {
            da_biblioteca: true,
            ..leitura
        };
        leitura.cancelar();
        match leitura.passo() {
            Evento::Progresso { texto, .. } => {
                assert_eq!(texto, "Cancelando a inserção de Caixa…");
            }
            _ => panic!("cancelada e sem resultado, o painel mostra o cancelamento"),
        }
    }

    #[test]
    fn insercao_com_receita_que_nao_bate_entra_como_decoracao_com_aviso() {
        // N9: receita que não gera a medida guardada não recusa o item: entra o GLB guardado, com o aviso.
        let fogao = objetos::padrao(&modelo::TipoParametrico::Fogao { bocas: 4 });
        let glb = objetos::gerar_glb(&fogao).unwrap();
        let (pasta, mut item) = item_guardado(&glb, "Fogão do cliente", None);
        item.receita = Some(
            serde_json::to_value(objetos::padrao(&modelo::TipoParametrico::Coifa {
                ilha: false,
            }))
            .unwrap(),
        );
        let pedido = editor::Sessao::nova().pedido_de_importacao().unwrap();
        let leitura = LeituraEmCurso::iniciar_da_biblioteca(pasta.clone(), item, pedido).unwrap();
        match esperar_desfecho(&leitura) {
            Ok(Preparado::ObjetoDoAcervo(preparado)) => {
                assert_eq!(preparado.nome(), "Fogão do cliente");
                let aviso = preparado.aviso().expect("o aviso da receita que não bateu");
                assert_eq!(aviso, editor::biblioteca_empresa::AVISO_RECEITA_NAO_CONFERE);
            }
            outro => panic!("esperava a decoração com aviso, veio {}", outro.is_ok()),
        }
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn a_insercao_da_biblioteca_entrega_a_impressao_ja_calculada() {
        // Menor 5: a impressão da geometria sai na thread de trabalho, não na tela na hora de confirmar.
        let glb = objetos::gerar_glb(&objetos::padrao(&modelo::TipoParametrico::Fogao {
            bocas: 4,
        }))
        .unwrap();
        let (pasta, item) = item_guardado(&glb, "Fogão da empresa", None);
        let pedido = editor::Sessao::nova().pedido_de_importacao().unwrap();
        let leitura = LeituraEmCurso::iniciar_da_biblioteca(pasta.clone(), item, pedido).unwrap();
        match esperar_desfecho(&leitura) {
            Ok(Preparado::ObjetoDoAcervo(preparado)) => {
                assert!(
                    preparado.impressao_calculada(),
                    "a impressão devia sair na thread"
                );
            }
            outro => panic!("esperava o objeto pronto, veio {}", outro.is_ok()),
        }
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
