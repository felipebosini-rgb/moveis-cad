//! A importação de um modelo 3D (e a leitura de objetos `.glb` do acervo) em segundo plano. O app
//! lê o arquivo e mede o modelo numa thread de trabalho (`importacao-3d` ou `acervo-glb`), e a
//! janela segue respondendo: um tique da janela (dez vezes por segundo) mostra o progresso e recebe
//! o resultado pelo canal. Cancelar pede a parada à leitura pelo `Acompanhamento`; a thread para no
//! próximo ponto de checagem.
//!
//! A decisão do tique ([`LeituraEmCurso::passo`], com o [`Evento`] que devolve), a recusa de uma
//! segunda importação e o texto do painel não falam com o Slint, e são testados aqui. Só
//! [`comecar`], [`comecar_do_acervo`], [`cancelar_em_curso`], [`abandonar`] e [`tique`] mexem na
//! janela e no estado.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use acervo::Acervos;
use editor::{ErroImportar, Importacao, ObjetoDoAcervoPreparado, PedidoDeImportacao};
use importador::recursos::RecursosDaPasta;
use importador::{Acompanhamento, ErroImportacao, Progresso};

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
    /// A leitura acabou sem modelo (erro, cancelamento ou thread perdida): a mensagem vai para a
    /// barra de status.
    Mensagem(String),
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
}

impl LeituraEmCurso {
    /// Começa a ler `caminho` numa thread de trabalho com nome. O `pedido` veio da sessão (ver
    /// [`editor::Sessao::pedido_de_importacao`]), e a thread lê o arquivo e mede o modelo.
    pub fn iniciar(caminho: PathBuf, pedido: PedidoDeImportacao) -> io::Result<Self> {
        let nome = nome_do_arquivo(&caminho);
        let acomp = Acompanhamento::default();
        let (enviar, resposta) = mpsc::channel();
        let (nome_da_thread, acomp_da_thread) = (nome.clone(), acomp.clone());
        std::thread::Builder::new()
            .name("importacao-3d".into())
            .spawn(move || {
                let desfecho = ler_em_fundo(pedido, &caminho, &nome_da_thread, &acomp_da_thread);
                // Se a janela já não espera (fechou, ou trocou de projeto), o resultado é descartado.
                let _ = enviar.send(desfecho);
            })?;
        Ok(Self::montar(nome, false, acomp, resposta))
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

    /// Pede a parada da leitura. O desfecho chega por [`LeituraEmCurso::receber`].
    pub fn cancelar(&self) {
        self.acomp.cancelar();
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
                let texto = if self.cancelando() {
                    format!("Cancelando a importação de {}…", self.nome())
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

fn nome_do_arquivo(caminho: &Path) -> String {
    caminho
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A leitura e a medição, na thread de trabalho: os bytes do arquivo, a pasta como fonte dos
/// arquivos externos (`.bin`, `.mtl`), e o pedido da sessão. Um erro vira a mensagem da barra de
/// status; o cancelamento vira a mensagem de cancelado.
fn ler_em_fundo(
    pedido: PedidoDeImportacao,
    caminho: &Path,
    nome: &str,
    acomp: &Acompanhamento,
) -> Desfecho {
    let bytes: Arc<[u8]> = std::fs::read(caminho)
        .map(Arc::from)
        .map_err(|erro| ErroEmFundo::Mensagem(format!("Não foi possível ler {nome}: {erro}")))?;
    let pasta = caminho
        .parent()
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    let recursos = RecursosDaPasta::nova(pasta);
    pedido
        .preparar_compartilhado(bytes, nome, &recursos, acomp)
        .map(|importacao| {
            // A impressão da cena nova sai aqui, na thread de leitura, e não na tela na hora de confirmar.
            importacao.aquecer_impressao_de_geometria();
            Preparado::Importacao(Box::new(importacao))
        })
        .map_err(|erro| match erro {
            ErroImportar::Arquivo(ErroImportacao::Cancelado) => {
                ErroEmFundo::Mensagem(ErroImportacao::Cancelado.to_string())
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

/// O botão Cancelar: pede a parada. O tique mostra "Cancelando…" e, quando a thread termina,
/// põe "Importação cancelada." na barra de status.
pub fn cancelar_em_curso(e: &mut Estado) {
    if let Some(leitura) = e.leitura_em_curso.as_ref() {
        leitura.cancelar();
    }
}

/// Solta a leitura em curso sem esperar: o projeto está sendo trocado ou a janela fecha. A thread
/// para no próximo ponto de checagem e o resultado é descartado.
pub fn abandonar(e: &mut Estado) {
    if let Some(leitura) = e.leitura_em_curso.take() {
        leitura.cancelar();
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
            return;
        }
    };
    match evento {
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

    #[test]
    fn ler_em_fundo_devolve_a_importacao_do_arquivo() {
        let caminho = arquivo_temporario("fundo-ok.obj", OBJ.as_bytes());
        let acomp = Acompanhamento::default();
        let resultado = ler_em_fundo(pedido(), &caminho, "tri.obj", &acomp);
        let _ = std::fs::remove_file(&caminho);
        match resultado.expect("o OBJ se lê") {
            Preparado::Importacao(importacao) => assert_eq!(importacao.nome(), "tri"),
            Preparado::ObjetoDoAcervo(_) => panic!("esperava importação comum"),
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
            Preparado::ObjetoDoAcervo(_) => panic!("esperava importação comum"),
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
            Evento::Abrir(_) | Evento::InserirDoAcervo(_) => {
                panic!("cancelada, a tela de importação não pode abrir")
            }
            Evento::ArquivoNaoAbre { .. } => {
                panic!("cancelada, a tela de arquivo não abre não pode abrir")
            }
            Evento::Progresso { .. } => panic!("a leitura já tinha terminado"),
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
}
