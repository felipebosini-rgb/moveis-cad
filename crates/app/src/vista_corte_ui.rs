//! O diálogo "Gerar vista 2D do corte" (PR 2 das linhas ocultas), menu Exibir, com o corte 3D ligado: a escala
//! (1:E, padrão 1:50) e a caixa "Mostrar ocultas tracejadas" (padrão desligada). O cálculo roda numa thread fora da
//! janela, com o tempo decorrido no diálogo e Cancelar. Ao terminar, a vista vira um desenho 2D do projeto (que a
//! Planta abre pelo seletor, sem trocar o desenho livre); os avisos da vista (teto de entidades, objetos de fora)
//! vão para a barra de mensagens.
//!
//! Segue o padrão da Faxina: o estado fica em `Estado`, o cálculo é um [`Calculo`] (o mesmo do trabalho de bloco) e
//! o tique da janela recebe o resultado. Cancelar não interrompe a thread (o cálculo do upstream só para por prazo
//! da própria thread): o cálculo cancelado fica guardado até a thread terminar, o resultado dele é descartado, e
//! nenhuma vista nova começa antes disso (não se empilham threads). Trocar de projeto faz o mesmo. O prazo de
//! segurança ([`PRAZO_DO_CALCULO`]) garante que a thread termina, e um cálculo que passa dele vira mensagem de tempo
//! esgotado.

use std::time::{Duration, Instant};

use editor::pedido_de_corte::PedidoDeVistaDeCorte;
use slint::ComponentHandle;
use vista_corte::{ErroCorte, VistaDeCorte};

use crate::arquivo_ui::Ctx;
use crate::trabalho_de_bloco::{Calculo, FalhaDaThread};
use crate::{Estado, Janela, VistaCorteUi};

/// De quanto em quanto tempo o diálogo atualiza o tempo decorrido do cálculo.
pub const TIQUE: Duration = Duration::from_millis(200);

/// O prazo de segurança de um cálculo: passado, ele é cancelado (sem desenho gravado) e o diálogo diz que o tempo
/// esgotou. O cálculo de uma cena grande leva 1 a 2 s, então dois minutos sobram.
pub const PRAZO_DO_CALCULO: Duration = Duration::from_secs(120);

/// A mensagem quando a thread do cálculo entra em pânico: nada foi gravado.
const FALHA_INTERNA: &str = "Falha interna ao calcular a vista do corte; nada foi alterado.";

/// A mensagem quando o usuário cancela: o resultado que ainda chegar é descartado.
const CANCELADO_PELO_USUARIO: &str = "Cancelado. O cálculo que já começou termina em segundo plano, e o resultado \
     é descartado. Gere de novo quando ele terminar.";

/// A mensagem de quem tenta gerar enquanto o cálculo cancelado ainda roda (não se empilham threads).
const CANCELADO_AINDA_RODANDO: &str = "A vista cancelada ainda está terminando em segundo plano; espere um instante e \
     gere de novo.";

/// A mensagem quando o cálculo passa do prazo de segurança: nada foi gravado.
fn mensagem_de_tempo_esgotado() -> String {
    format!(
        "A vista passou de {} s e foi cancelada por tempo esgotado; nada foi alterado.",
        PRAZO_DO_CALCULO.as_secs()
    )
}

/// Um cálculo em curso: a escala (para o estilo de cota) e quando começou (para o tempo no diálogo).
struct Tarefa {
    calculo: Calculo<Result<VistaDeCorte, ErroCorte>>,
    escala: u32,
    inicio: Instant,
}

/// Estado do diálogo. A escala e a caixa das ocultas ficam no próprio diálogo, que o usuário digita; o Rust só as
/// lê na hora de gerar.
#[derive(Default)]
pub struct EstadoDaVistaCorte {
    pub aberta: bool,
    /// A mensagem de erro do diálogo (escala inválida, corte desligado, falha, cancelado, tempo esgotado).
    pub erro: String,
    tarefa: Option<Tarefa>,
    /// Um cálculo que foi cancelado (ou que era de um projeto que saiu) e ainda roda. O resultado dele nunca vai
    /// para o projeto. Enquanto ele existe, nenhuma vista nova começa. Nunca coexiste com `tarefa`.
    cancelado: Option<Calculo<Result<VistaDeCorte, ErroCorte>>>,
}

impl EstadoDaVistaCorte {
    pub(crate) fn calculando(&self) -> bool {
        self.tarefa.is_some()
    }
}

/// Cancela o cálculo em curso: a thread fica guardada até terminar, e o resultado dela é descartado.
fn cancelar(vista: &mut EstadoDaVistaCorte) {
    if let Some(tarefa) = vista.tarefa.take() {
        vista.cancelado = Some(tarefa.calculo);
        vista.erro = CANCELADO_PELO_USUARIO.to_owned();
    }
}

/// Solta o diálogo ao trocar de projeto: o cálculo em curso vira "cancelado" (a thread termina sozinha, e o resultado
/// dela não entra no projeto novo).
pub fn abandonar(vista: &mut EstadoDaVistaCorte) {
    if let Some(tarefa) = vista.tarefa.take() {
        vista.cancelado = Some(tarefa.calculo);
    }
    vista.aberta = false;
    vista.erro.clear();
}

/// Confere se um cálculo cancelado já terminou; se terminou, ele sai (e o resultado é jogado fora).
fn ver_cancelado(vista: &mut EstadoDaVistaCorte) {
    let terminou = vista
        .cancelado
        .as_ref()
        .is_some_and(|calculo| !matches!(calculo.receber(), Ok(None)));
    if terminou {
        vista.cancelado = None;
    }
}

/// A recusa de começar uma vista nova: enquanto a anterior cancelada roda, nada começa.
fn recusa_de_comecar(vista: &EstadoDaVistaCorte) -> Option<&'static str> {
    vista.cancelado.is_some().then_some(CANCELADO_AINDA_RODANDO)
}

/// Põe o estado no diálogo `VistaCorteUi`. Não mexe na escala nem na caixa das ocultas (são do usuário).
pub fn espelhar(app: &Janela, e: &Estado) {
    let ui = app.global::<VistaCorteUi>();
    ui.set_aberta(e.vista_corte.aberta);
    ui.set_calculando(e.vista_corte.calculando());
    ui.set_erro_mensagem(e.vista_corte.erro.clone().into());
    let progresso = match &e.vista_corte.tarefa {
        Some(t) => format!(
            "Calculando as linhas ocultas… {} s (cenas grandes levam alguns segundos).",
            t.inicio.elapsed().as_secs()
        ),
        None => String::new(),
    };
    ui.set_rotulo_progresso(progresso.into());
}

/// A escala digitada: um inteiro, com ou sem o "1:" (50 e 1:50 valem o mesmo). A faixa (1 a 1000) é conferida na
/// sessão, que tem a mesma regra do `vista_corte`.
fn escala_do_texto(texto: &str) -> Result<u32, String> {
    let limpo = texto.trim().trim_start_matches("1:").trim();
    limpo.parse::<u32>().map_err(|_| {
        format!(
            "A escala «{}» não é um número inteiro: digite, por exemplo, 50 para 1:50.",
            texto.trim()
        )
    })
}

/// Liga os callbacks do diálogo `VistaCorteUi` ao estado da janela.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<VistaCorteUi>();

    {
        let ctx = ctx.clone();
        ui.on_abrir_tela(move || {
            ctx.com_estado_e_janela(|app, e| {
                if !e.vista_corte.calculando() {
                    // Cada abertura começa no padrão (1:50, sem ocultas), salvo um cálculo em curso.
                    let ui = app.global::<VistaCorteUi>();
                    ui.set_escala_texto("50".into());
                    ui.set_ocultas(false);
                    e.vista_corte.erro.clear();
                }
                e.vista_corte.aberta = true;
                espelhar(app, e);
            });
        });
    }

    {
        let ctx = ctx.clone();
        ui.on_gerar(move |texto, ocultas| {
            ctx.com_estado_e_janela(|app, e| {
                if let Err(erro) = comecar(e, texto.as_str(), ocultas) {
                    e.vista_corte.erro = erro;
                }
                espelhar(app, e);
            });
        });
    }

    {
        let ctx = ctx.clone();
        ui.on_cancelar(move || {
            ctx.com_estado_e_janela(|app, e| {
                cancelar(&mut e.vista_corte);
                espelhar(app, e);
            });
        });
    }

    {
        let ctx = ctx.clone();
        ui.on_fechar(move || {
            ctx.com_estado_e_janela(|app, e| {
                // Com o cálculo rodando, o diálogo só fecha por Cancelar.
                if e.vista_corte.calculando() {
                    return;
                }
                e.vista_corte.aberta = false;
                espelhar(app, e);
            });
        });
    }
}

/// Começa o cálculo da vista com a escala e a caixa dadas. Erro (escala inválida, corte desligado, outro trabalho
/// em curso, projeto só para leitura, cálculo cancelado ainda rodando) sai na hora, sem thread, e fica no diálogo.
fn comecar(e: &mut Estado, texto: &str, ocultas: bool) -> Result<(), String> {
    if e.vista_corte.calculando() {
        return Ok(());
    }
    if let Some(recusa) = recusa_de_comecar(&e.vista_corte) {
        return Err(recusa.to_owned());
    }
    if let Some(recusa) = crate::trabalho_de_bloco::recusa_de_novo_trabalho(e) {
        return Err(recusa.to_owned());
    }
    let escala = escala_do_texto(texto)?;
    let data_hora = chrono::Local::now().format("%d/%m/%Y %H:%M").to_string();
    let pedido: PedidoDeVistaDeCorte = e
        .projeto
        .sessao
        .preparar_vista_de_corte(escala, ocultas, &data_hora)?;
    let calculo = Calculo::iniciar("vista-corte", move || {
        pedido.calcular_com_prazo(PRAZO_DO_CALCULO)
    })
    .map_err(|erro| erro.to_string())?;
    e.vista_corte.erro.clear();
    e.vista_corte.tarefa = Some(Tarefa {
        calculo,
        escala,
        inicio: Instant::now(),
    });
    Ok(())
}

/// Chamado pelo timer da janela: atualiza o tempo decorrido e, quando o cálculo termina, guarda a vista como desenho
/// do projeto (ou põe o erro no diálogo). O cálculo cancelado só é visto para saber se já terminou.
pub fn tique(ctx: &Ctx) {
    ctx.com_estado_e_janela(|app, e| {
        ver_cancelado(&mut e.vista_corte);
        let Some((escala, recebido)) = e
            .vista_corte
            .tarefa
            .as_ref()
            .map(|t| (t.escala, t.calculo.receber()))
        else {
            return;
        };
        let resultado = match recebido {
            Ok(None) => {
                espelhar(app, e);
                return;
            }
            Ok(Some(resultado)) => resultado,
            Err(FalhaDaThread) => Err(ErroCorte::Falha(FALHA_INTERNA.to_owned())),
        };
        e.vista_corte.tarefa = None;
        match resultado {
            Ok(vista) => {
                let nome = vista.nome.clone();
                match e.projeto.sessao.guardar_vista_de_corte(vista, escala) {
                    Ok((_, avisos)) => {
                        e.vista_corte.aberta = false;
                        e.vista_corte.erro.clear();
                        let mut mensagem = format!(
                            "Vista 2D guardada como «{nome}». Abra-a pelo seletor da Planta; o desenho livre não muda."
                        );
                        for aviso in avisos {
                            mensagem.push(' ');
                            mensagem.push_str(&aviso);
                        }
                        e.projeto.sessao.definir_mensagem(mensagem);
                        crate::redesenhar(app, e);
                    }
                    Err(erro) => e.vista_corte.erro = erro,
                }
            }
            // Cancelado chega aqui só pelo prazo: o cancelamento do usuário descarta o resultado antes.
            Err(ErroCorte::Cancelado) => e.vista_corte.erro = mensagem_de_tempo_esgotado(),
            Err(erro) => e.vista_corte.erro = erro.to_string(),
        }
        espelhar(app, e);
    });
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn escala_aceita_inteiro_com_ou_sem_o_um_dois_pontos() {
        assert_eq!(escala_do_texto("50"), Ok(50));
        assert_eq!(escala_do_texto(" 1:20 "), Ok(20));
        assert_eq!(escala_do_texto("1000"), Ok(1000));
        assert!(escala_do_texto("cinquenta").is_err());
        assert!(escala_do_texto("50,5").is_err());
        assert!(escala_do_texto("").is_err());
        // A faixa 1 a 1000 é conferida na sessão, não aqui.
        assert_eq!(escala_do_texto("0"), Ok(0));
    }

    #[test]
    fn abandonar_solta_o_dialogo_e_guarda_o_calculo_ate_ele_acabar() {
        let mut vista = EstadoDaVistaCorte {
            aberta: true,
            erro: "antigo".into(),
            ..EstadoDaVistaCorte::default()
        };
        abandonar(&mut vista);
        assert!(!vista.aberta);
        assert!(vista.erro.is_empty());
        assert!(!vista.calculando());
    }

    #[test]
    fn cancelado_que_ainda_roda_recusa_a_vista_nova_ate_terminar() {
        // Um cálculo que só termina quando o teste manda (no lugar do cálculo de verdade).
        let (soltar, esperar) = mpsc::channel::<()>();
        let calculo = Calculo::iniciar("teste-cancelado", move || {
            let _ = esperar.recv();
            Err(ErroCorte::Cancelado)
        })
        .expect("a thread de teste");
        let mut vista = EstadoDaVistaCorte {
            cancelado: Some(calculo),
            ..EstadoDaVistaCorte::default()
        };
        assert_eq!(recusa_de_comecar(&vista), Some(CANCELADO_AINDA_RODANDO));
        ver_cancelado(&mut vista);
        assert!(vista.cancelado.is_some(), "a thread ainda espera");
        soltar.send(()).expect("solta a thread");
        for _ in 0..500 {
            ver_cancelado(&mut vista);
            if vista.cancelado.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(vista.cancelado.is_none(), "o cancelado sai quando termina");
        assert_eq!(recusa_de_comecar(&vista), None);
    }

    #[test]
    fn tempo_esgotado_diz_o_prazo() {
        let msg = mensagem_de_tempo_esgotado();
        assert!(msg.contains("120 s"), "{msg}");
        assert!(msg.contains("tempo esgotado"), "{msg}");
    }
}
