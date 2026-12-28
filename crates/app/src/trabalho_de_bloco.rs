//! O trabalho pesado de um bloco fora da thread da janela: o Corrigir do painel "Blocos com
//! problema", a aplicação da simplificação e a redução de texturas (painel de peso). A resposta a
//! decisões B06/B17 e a troca de unidade da tela de importação usam o mesmo [`Calculo`].
//!
//! É o padrão da importação em segundo plano e da prévia de simplificação: uma thread com nome, um
//! canal para o resultado, e um tique da janela que o recebe. A thread só calcula sobre cópias do
//! bloco (sem `&mut Sessao`); a aplicação no projeto acontece no tique, numa transação, e a sessão
//! recusa se o bloco mudou enquanto o cálculo rodava. Só um trabalho desses roda por vez.

use std::io;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use editor::{
    CalculoCorrecaoBloco, ErroQuarentena, PedidoDeReducaoTexturas, PedidoDeSimplificacao,
    PreviaDeSimplificacao, VersaoReduzida, VersaoSimplificada,
};
use modelo::{Id, ObjetoMalha, Recurso};

use crate::simplificacao_ui::PedidoDeAplicacao;
use crate::{Estado, Janela};

/// De quanto em quanto tempo a janela pergunta aos cálculos se eles terminaram (dez vezes por segundo).
pub const TIQUE: Duration = Duration::from_millis(100);

/// A mensagem quando a thread de um cálculo entra em pânico: nada foi gravado.
pub const MENSAGEM_FALHA: &str = "Falha interna ao calcular; nada foi alterado.";

/// A recusa de um trabalho novo enquanto outro roda (no bloco ou na importação).
pub const MENSAGEM_OCUPADO: &str = "Já há um trabalho em andamento; espere ele terminar.";

/// A thread de um [`Calculo`] acabou sem devolver resultado (entrou em pânico).
#[derive(Debug, PartialEq, Eq)]
pub struct FalhaDaThread;

/// Um cálculo numa thread de trabalho com nome: a thread manda o resultado por um canal e a janela
/// o recebe no tique, sem esperar.
pub struct Calculo<T> {
    resposta: Receiver<T>,
}

impl<T: Send + 'static> Calculo<T> {
    /// Começa `calcular` numa thread chamada `nome`.
    pub fn iniciar(nome: &str, calcular: impl FnOnce() -> T + Send + 'static) -> io::Result<Self> {
        let (enviar, resposta) = mpsc::channel();
        std::thread::Builder::new()
            .name(nome.to_owned())
            .spawn(move || {
                // Se a janela já não espera (trocou de projeto), o resultado é descartado.
                let _ = enviar.send(calcular());
            })?;
        Ok(Self { resposta })
    }

    /// `Ok(None)` enquanto o cálculo segue; `Err` se a thread terminou sem resultado.
    pub fn receber(&self) -> Result<Option<T>, FalhaDaThread> {
        match self.resposta.try_recv() {
            Ok(valor) => Ok(Some(valor)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(FalhaDaThread),
        }
    }
}

/// O trabalho de bloco em curso. Só um por vez: o painel recusa outro enquanto este roda.
pub enum EmCurso {
    /// O cálculo do Corrigir (ver `Sessao::preparar_correcao_bloco`).
    Corrigir(Calculo<Result<CalculoCorrecaoBloco, ErroQuarentena>>),
    /// A versão limpa da simplificação, com o bloco e o erro máximo do pedido.
    Simplificar {
        pedido: PedidoDeAplicacao,
        calculo: Calculo<Result<(PedidoDeSimplificacao, VersaoSimplificada), ErroQuarentena>>,
    },
    /// A versão limpa das texturas reduzidas.
    Reduzir(Calculo<Result<(PedidoDeReducaoTexturas, VersaoReduzida), ErroQuarentena>>),
}

/// O que um [`EmCurso`] entregou ao terminar, pronto para a aplicação no projeto.
pub enum Desfecho {
    Corrigir(Result<CalculoCorrecaoBloco, ErroQuarentena>),
    Simplificar {
        pedido: PedidoDeAplicacao,
        resultado: Result<(PedidoDeSimplificacao, VersaoSimplificada), ErroQuarentena>,
    },
    Reduzir(Result<(PedidoDeReducaoTexturas, VersaoReduzida), ErroQuarentena>),
}

impl EmCurso {
    /// O desfecho, se o cálculo já terminou; `None` enquanto segue.
    pub fn receber(&self) -> Option<Desfecho> {
        match self {
            EmCurso::Corrigir(calculo) => pronto(calculo).map(Desfecho::Corrigir),
            EmCurso::Simplificar { pedido, calculo } => {
                pronto(calculo).map(|resultado| Desfecho::Simplificar {
                    pedido: pedido.clone(),
                    resultado,
                })
            }
            EmCurso::Reduzir(calculo) => pronto(calculo).map(Desfecho::Reduzir),
        }
    }
}

/// O resultado do cálculo, se ele terminou. Uma thread que caiu vira erro com a mensagem de falha.
fn pronto<T: Send + 'static>(
    calculo: &Calculo<Result<T, ErroQuarentena>>,
) -> Option<Result<T, ErroQuarentena>> {
    match calculo.receber() {
        Ok(None) => None,
        Ok(Some(resultado)) => Some(resultado),
        Err(FalhaDaThread) => Some(Err(ErroQuarentena::Invalido(MENSAGEM_FALHA.to_owned()))),
    }
}

/// A mensagem de quem tenta abrir um projeto enquanto um trabalho de bloco roda.
pub const MENSAGEM_ABRIR_COM_TRABALHO: &str =
    "Espere o trabalho do bloco terminar antes de abrir outro projeto.";

/// A mensagem de quem tenta começar a Faxina enquanto um trabalho de bloco roda.
pub const MENSAGEM_FAXINA_COM_TRABALHO: &str =
    "Espere o trabalho do bloco terminar antes de começar a Faxina.";

/// A mensagem de quem tenta começar a Faxina enquanto a vista 2D do corte é calculada: a vista, gravada no meio
/// da Faxina, faria o plano da Faxina ser recusado (o projeto muda).
pub const MENSAGEM_FAXINA_COM_VISTA: &str =
    "Espere a vista 2D do corte terminar antes de começar a Faxina.";

/// O que está em curso na janela e pesa numa recusa: um trabalho de bloco, a importação sendo
/// recalculada, uma abertura de projeto, a Faxina ou a vista 2D do corte sendo calculada.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ocupacao {
    pub trabalho_de_bloco: bool,
    pub importacao: bool,
    pub abertura: bool,
    pub faxina: bool,
    pub vista_de_corte: bool,
}

impl Ocupacao {
    /// A ocupação da janela agora.
    pub fn de(e: &Estado) -> Self {
        Self {
            trabalho_de_bloco: e.trabalho_de_bloco.is_some(),
            importacao: e.importacao.as_ref().is_some_and(|tela| tela.trabalhando()),
            abertura: e.abertura_em_curso.is_some(),
            faxina: e.faxina_projeto.calculando(),
            vista_de_corte: e.vista_corte.calculando(),
        }
    }
}

/// A recusa de um trabalho de bloco novo (e da vista 2D do corte): com outro trabalho desses em curso, a
/// importação, uma abertura ou a Faxina, nada começa. Um resultado nunca cai no meio de outra operação que troca
/// o projeto.
pub fn recusa_de(ocupacao: Ocupacao) -> Option<&'static str> {
    let ocupado = ocupacao.trabalho_de_bloco
        || ocupacao.importacao
        || ocupacao.abertura
        || ocupacao.faxina
        || ocupacao.vista_de_corte;
    ocupado.then_some(MENSAGEM_OCUPADO)
}

/// A recusa de um trabalho de bloco novo, lida da janela (ver [`recusa_de`]).
pub fn recusa_de_novo_trabalho(e: &Estado) -> Option<&'static str> {
    recusa_de(Ocupacao::de(e))
}

/// A recusa de abrir um projeto: um trabalho de bloco em curso aplicaria o resultado no projeto
/// que está saindo.
pub fn recusa_de_abrir(ocupacao: Ocupacao) -> Option<&'static str> {
    ocupacao
        .trabalho_de_bloco
        .then_some(MENSAGEM_ABRIR_COM_TRABALHO)
}

/// A recusa de começar a Faxina: o plano seria calculado sobre um projeto que um bloco muda, e
/// depois recusado.
pub fn recusa_da_faxina(ocupacao: Ocupacao) -> Option<&'static str> {
    if ocupacao.trabalho_de_bloco {
        return Some(MENSAGEM_FAXINA_COM_TRABALHO);
    }
    ocupacao.vista_de_corte.then_some(MENSAGEM_FAXINA_COM_VISTA)
}

/// Começa em segundo plano o Corrigir do bloco `objeto` (botão Corrigir do painel).
pub fn comecar_correcao(e: &mut Estado, objeto: Id<ObjetoMalha>) -> Result<(), String> {
    let entrada = e
        .projeto
        .sessao
        .preparar_correcao_bloco(objeto)
        .map_err(|erro| erro.to_string())?;
    let calculo = Calculo::iniciar("corrigir-bloco", move || entrada.calcular())
        .map_err(|erro| erro.to_string())?;
    e.trabalho_de_bloco = Some(EmCurso::Corrigir(calculo));
    Ok(())
}

/// Começa em segundo plano a aplicação da simplificação `previa` às cópias do `recurso`, do bloco
/// `nome`. A recusa de quem pede (somente leitura, quarentena, pouco alívio) sai na hora, antes da
/// thread.
pub fn comecar_simplificacao(
    e: &mut Estado,
    recurso: Id<Recurso>,
    nome: String,
    previa: PreviaDeSimplificacao,
) -> Result<(), String> {
    let pedido = PedidoDeAplicacao {
        recurso,
        nome,
        texto_erro: previa.texto_erro_mm(),
    };
    let pedido_da_sessao = e
        .projeto
        .sessao
        .pedido_de_simplificacao_do_recurso(recurso, previa)
        .map_err(|erro| erro.to_string())?;
    let calculo = Calculo::iniciar("aplicar-simplificacao", move || {
        let versao = pedido_da_sessao.calcular()?;
        Ok((pedido_da_sessao, versao))
    })
    .map_err(|erro| erro.to_string())?;
    e.trabalho_de_bloco = Some(EmCurso::Simplificar { pedido, calculo });
    Ok(())
}

/// Começa em segundo plano a redução de texturas das cópias do `recurso`.
pub fn comecar_reducao(e: &mut Estado, recurso: Id<Recurso>) -> Result<(), String> {
    let pedido = e
        .projeto
        .sessao
        .pedido_de_reducao_de_texturas_do_recurso(recurso)
        .map_err(|erro| erro.to_string())?;
    let calculo = Calculo::iniciar("reduzir-texturas", move || {
        let versao = pedido.calcular()?;
        Ok((pedido, versao))
    })
    .map_err(|erro| erro.to_string())?;
    e.trabalho_de_bloco = Some(EmCurso::Reduzir(calculo));
    Ok(())
}

/// Solta o trabalho de bloco em curso (o projeto está sendo trocado): o resultado é descartado.
pub fn abandonar(e: &mut Estado) {
    e.trabalho_de_bloco = None;
}

/// O tique da janela: quando um trabalho de bloco termina, aplica o resultado no projeto e põe o
/// aviso no painel dele; quando a resposta da importação termina, põe a importação nova no lugar.
pub fn tique(app: &Janela, e: &mut Estado) {
    if let Some(desfecho) = e.trabalho_de_bloco.as_ref().and_then(EmCurso::receber) {
        e.trabalho_de_bloco = None;
        match desfecho {
            Desfecho::Corrigir(resultado) => {
                crate::quarentena_ui::concluir_correcao(app, e, resultado);
            }
            Desfecho::Simplificar { pedido, resultado } => {
                crate::simplificacao_ui::concluir_aplicacao(app, e, pedido, resultado);
            }
            Desfecho::Reduzir(resultado) => {
                crate::peso_projeto_ui::concluir_reducao(app, e, resultado);
            }
        }
        // O projeto mudou: a previsão do teto da importação aberta acompanha, sem apagar o erro da tela.
        if e.importacao.is_some() {
            let erro = slint::ComponentHandle::global::<crate::ImportacaoUi>(app)
                .get_erro()
                .to_string();
            crate::espelhar_importacao(app, e, &erro);
        }
    }
    if let Some(resultado) = e
        .importacao
        .as_mut()
        .and_then(|tela| tela.receber_trabalho())
    {
        // Acabou (com sucesso ou não): a barra deixa de dizer "Trocando a unidade…" ou "Aplicando…".
        e.projeto.sessao.definir_mensagem(String::new());
        let erro = resultado.err().unwrap_or_default();
        crate::espelhar_importacao(app, e, &erro);
        crate::redesenhar(app, e);
    }
}

#[cfg(test)]
mod testes {
    use std::time::Instant;

    use super::*;

    /// Uma ocupação só com o que está marcado.
    fn so(trabalho_de_bloco: bool, importacao: bool, abertura: bool, faxina: bool) -> Ocupacao {
        Ocupacao {
            trabalho_de_bloco,
            importacao,
            abertura,
            faxina,
            vista_de_corte: false,
        }
    }

    #[test]
    fn vista_em_calculo_espera_a_faxina_e_o_trabalho_de_bloco() {
        // R10: a vista gravada no meio da Faxina faria o plano da Faxina ser recusado. A Faxina não começa com a
        // vista em cálculo, e a vista não começa com a Faxina (ou um bloco) em curso.
        let vista = Ocupacao {
            vista_de_corte: true,
            ..Ocupacao::default()
        };
        assert_eq!(recusa_da_faxina(vista), Some(MENSAGEM_FAXINA_COM_VISTA));
        assert_eq!(recusa_de(vista), Some(MENSAGEM_OCUPADO));
        assert_eq!(recusa_de_abrir(vista), None);
        assert_eq!(recusa_de(Ocupacao::default()), None);
    }

    #[test]
    fn trabalho_novo_de_bloco_espera_qualquer_outro_trabalho_em_curso() {
        assert_eq!(recusa_de(so(false, false, false, false)), None);
        assert_eq!(
            recusa_de(so(true, false, false, false)),
            Some(MENSAGEM_OCUPADO)
        );
        assert_eq!(
            recusa_de(so(false, true, false, false)),
            Some(MENSAGEM_OCUPADO)
        );
        // Uma abertura de projeto no meio não recebe o resultado de um bloco.
        assert_eq!(
            recusa_de(so(false, false, true, false)),
            Some(MENSAGEM_OCUPADO)
        );
        assert_eq!(
            recusa_de(so(false, false, false, true)),
            Some(MENSAGEM_OCUPADO)
        );
    }

    #[test]
    fn abrir_projeto_e_faxina_esperam_o_trabalho_de_bloco() {
        let bloco = so(true, false, false, false);
        assert_eq!(recusa_de_abrir(bloco), Some(MENSAGEM_ABRIR_COM_TRABALHO));
        assert_eq!(recusa_da_faxina(bloco), Some(MENSAGEM_FAXINA_COM_TRABALHO));
        assert_eq!(recusa_de_abrir(so(false, false, false, false)), None);
        assert_eq!(recusa_da_faxina(so(false, false, false, false)), None);
        // Só o trabalho de bloco segura abrir e a Faxina: a importação tem a recusa dela.
        assert_eq!(recusa_de_abrir(so(false, true, false, false)), None);
        assert_eq!(recusa_da_faxina(so(false, true, false, false)), None);
    }

    /// Espera o resultado do cálculo (no máximo 10 s).
    fn esperar<T: Send + 'static>(calculo: &Calculo<T>) -> Result<T, FalhaDaThread> {
        let limite = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(valor) = calculo.receber()? {
                return Ok(valor);
            }
            assert!(Instant::now() < limite, "o cálculo não terminou em 10 s");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn o_calculo_entrega_o_resultado_pelo_canal() {
        let calculo = Calculo::iniciar("teste-calculo", || 21 * 2).expect("thread");
        assert_eq!(esperar(&calculo), Ok(42));
    }

    #[test]
    fn a_thread_que_entra_em_panico_da_falha_e_nao_trava() {
        let calculo: Calculo<u32> =
            Calculo::iniciar("teste-panico", || panic!("erro de teste")).expect("thread");
        assert_eq!(esperar(&calculo), Err(FalhaDaThread));
    }

    #[test]
    fn falha_da_thread_vira_erro_de_quarentena_com_a_mensagem_de_falha() {
        let calculo: Calculo<Result<u32, ErroQuarentena>> =
            Calculo::iniciar("teste-panico-quarentena", || panic!("erro de teste"))
                .expect("thread");
        let resultado = loop {
            if let Some(r) = pronto(&calculo) {
                break r;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(matches!(
            resultado,
            Err(ErroQuarentena::Invalido(ref m)) if m == MENSAGEM_FALHA
        ));
    }
}
