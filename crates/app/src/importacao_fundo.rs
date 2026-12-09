//! A importação de um modelo 3D em segundo plano. O app lê o arquivo e mede o modelo numa thread
//! de trabalho (`importacao-3d`), e a janela segue respondendo: um tique da janela (dez vezes por
//! segundo) mostra o progresso e recebe o resultado pelo canal. Cancelar pede a parada à leitura
//! pelo `Acompanhamento`; a thread para no próximo ponto de checagem.
//!
//! A leitura, o texto do painel e o desfecho não falam com o Slint, e são testados aqui. Só
//! [`comecar`], [`cancelar_em_curso`], [`abandonar`] e [`tique`] mexem na janela e no estado.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use editor::{ErroImportar, Importacao, PedidoDeImportacao};
use importador::recursos::RecursosDaPasta;
use importador::{Acompanhamento, ErroImportacao, Progresso};

use crate::importacao_ui::TelaDeImportacao;
use crate::{Estado, Janela, espelhar_importacao, redesenhar};

/// De quanto em quanto tempo a janela pergunta à thread de trabalho (dez vezes por segundo).
pub const TIQUE: Duration = Duration::from_millis(100);

/// O que a thread de trabalho entrega: o modelo pronto para a tela de importação, ou a mensagem
/// para a barra de status.
pub type Desfecho = Result<Importacao, String>;

/// Uma importação lendo em segundo plano.
pub struct LeituraEmCurso {
    nome: String,
    acomp: Acompanhamento,
    resposta: Receiver<Desfecho>,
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
        Ok(Self {
            nome,
            acomp,
            resposta,
        })
    }

    /// O nome do arquivo que está sendo lido.
    pub fn nome(&self) -> &str {
        &self.nome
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
            Err(TryRecvError::Disconnected) => {
                Some(Err(format!("A leitura de {} foi interrompida.", self.nome)))
            }
        }
    }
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
    let bytes =
        std::fs::read(caminho).map_err(|erro| format!("Não foi possível ler {nome}: {erro}"))?;
    let pasta = caminho
        .parent()
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    let recursos = RecursosDaPasta::nova(pasta);
    pedido
        .preparar(&bytes, nome, &recursos, acomp)
        .map_err(|erro| match erro {
            ErroImportar::Arquivo(ErroImportacao::Cancelado) => {
                ErroImportacao::Cancelado.to_string()
            }
            outro => format!("Não foi possível importar {nome}: {outro}"),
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
            app.set_importando(true);
            app.set_texto_importando(format!("Importando {nome}…").into());
            app.set_fracao_importando(0.0);
            e.projeto
                .sessao
                .definir_mensagem(format!("Importando {nome}…"));
            e.leitura_em_curso = Some(leitura);
        }
        Err(mensagem) => e
            .projeto
            .sessao
            .definir_mensagem(format!("Não foi possível importar {nome}: {mensagem}")),
    }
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
/// de importação (ou põe o erro na barra de status). Sem leitura, esconde o painel.
pub fn tique(app: &Janela, e: &mut Estado) {
    let Some(leitura) = e.leitura_em_curso.as_ref() else {
        app.set_importando(false);
        return;
    };
    match leitura.receber() {
        None => {
            let texto = if leitura.cancelando() {
                format!("Cancelando a importação de {}…", leitura.nome())
            } else {
                texto_do_painel(leitura.nome(), &leitura.progresso())
            };
            app.set_texto_importando(texto.into());
            app.set_fracao_importando(fracao_da_barra(&leitura.progresso()));
        }
        Some(desfecho) => {
            e.leitura_em_curso = None;
            app.set_importando(false);
            match desfecho {
                Ok(importacao) => {
                    e.importacao = Some(TelaDeImportacao::nova(importacao));
                    e.versao_da_previa = 0;
                    espelhar_importacao(app, e, "");
                }
                Err(mensagem) => e.projeto.sessao.definir_mensagem(mensagem),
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
        let importacao = resultado.expect("o OBJ se lê");
        assert_eq!(importacao.nome(), "tri");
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
        assert_eq!(desfecho.expect("o OBJ se lê").nome(), stem);
    }

    #[test]
    fn cancelado_antes_da_leitura_da_a_mensagem_de_cancelado() {
        let caminho = arquivo_temporario("fundo-cancelado.obj", OBJ.as_bytes());
        let acomp = Acompanhamento::default();
        acomp.cancelar();
        let resultado = ler_em_fundo(pedido(), &caminho, "tri.obj", &acomp);
        let _ = std::fs::remove_file(&caminho);
        assert_eq!(resultado.err().as_deref(), Some("Importação cancelada."));
    }

    #[test]
    fn arquivo_que_nao_existe_da_a_mensagem_de_leitura() {
        let caminho = std::env::temp_dir().join("axiordos-nao-existe-de-verdade.obj");
        let acomp = Acompanhamento::default();
        let mensagem = ler_em_fundo(pedido(), &caminho, "sumiu.obj", &acomp)
            .expect_err("um arquivo que não existe não se lê");
        assert!(
            mensagem.starts_with("Não foi possível ler sumiu.obj: "),
            "{mensagem}"
        );
    }

    #[test]
    fn texto_do_painel_mostra_a_etapa_e_a_porcentagem() {
        let progresso = Progresso {
            etapa: "Lendo o .skp".into(),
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
            fracao,
        };
        assert_eq!(fracao_da_barra(&com(None)), 0.0);
        assert_eq!(fracao_da_barra(&com(Some(1.7))), 1.0);
        assert_eq!(fracao_da_barra(&com(Some(-0.5))), 0.0);
        assert_eq!(fracao_da_barra(&com(Some(f64::NAN))), 0.0);
        assert_eq!(fracao_da_barra(&com(Some(0.25))), 0.25);
    }
}
