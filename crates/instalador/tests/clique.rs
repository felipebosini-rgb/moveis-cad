//! Clique do mouse nos botões do rodapé, com a janela real do Slint (plataforma de software).
//!
//! N3 da 2ª revisão do PR 2: o `FocusScope` do `Botao` não pode engolir o primeiro clique. Um
//! clique = um gesto, também depois da troca de tela (quando os botões são recriados).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, LogicalSize, ModelRc, VecModel};

slint::include_modules!();

struct Plataforma(Rc<Cell<Duration>>);

impl Platform for Plataforma {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }
    fn duration_since_start(&self) -> Duration {
        self.0.get()
    }
}

fn passar(relogio: &Cell<Duration>, ms: u64) {
    for _ in 0..(ms / 16) {
        relogio.set(relogio.get() + Duration::from_millis(16));
        slint::platform::update_timers_and_animations();
    }
}

fn clicar(janela: &JanelaInstalador, x: f32, y: f32) {
    let w = janela.window();
    let position = LogicalPosition::new(x, y);
    w.dispatch_event(WindowEvent::PointerMoved { position });
    w.dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Left,
    });
    w.dispatch_event(WindowEvent::PointerReleased {
        position,
        button: PointerEventButton::Left,
    });
}

fn botao(gesto: i32, geracao: i32) -> BotaoTela {
    BotaoTela {
        gesto,
        geracao,
        texto: "Começar".into(),
        habilitado: true,
        estilo: 1,
    }
}

#[test]
fn um_clique_no_botao_do_rodape_e_um_gesto() {
    let relogio = Rc::new(Cell::new(Duration::from_secs(1)));
    slint::platform::set_platform(Box::new(Plataforma(relogio.clone()))).unwrap();
    let janela = JanelaInstalador::new().unwrap();
    janela.window().set_size(LogicalSize::new(880.0, 560.0));
    janela.set_tela(0);
    janela.set_botoes(ModelRc::new(VecModel::from(vec![botao(1, 1)])));
    let cliques = Rc::new(RefCell::new(Vec::new()));
    let c = cliques.clone();
    janela.on_botao_clicado(move |g, ger| c.borrow_mut().push((g, ger)));
    janela.show().unwrap();
    passar(&relogio, 1600);
    // Ponto dentro do botão (o rodapé centraliza os botões na faixa de 76 px).
    let (x, y) = (515.0, 520.0);
    clicar(&janela, x, y);
    let n1 = cliques.borrow().len();
    passar(&relogio, 500);
    clicar(&janela, x, y);
    let n2 = cliques.borrow().len();
    // Troca de tela: a geração muda e os botões são recriados (sem foco).
    janela.set_botoes(ModelRc::new(VecModel::from(vec![botao(2, 2)])));
    passar(&relogio, 500);
    clicar(&janela, x, y);
    let n3 = cliques.borrow().len();
    passar(&relogio, 500);
    clicar(&janela, x, y);
    let n4 = cliques.borrow().len();
    assert_eq!(n1, 1, "o primeiro clique já vale");
    assert_eq!(n2, 2, "o segundo clique vale de novo");
    assert_eq!(n3, 3, "na tela nova, o primeiro clique também vale");
    assert_eq!(n4, 4);
    assert_eq!(
        cliques.borrow()[2],
        (2, 2),
        "o clique da tela nova leva o gesto novo"
    );
}
