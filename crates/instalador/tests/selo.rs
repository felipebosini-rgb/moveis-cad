//! Selo do Slint na aba Créditos da licença.
//!
//! O `AboutSlint` tem um TouchArea próprio que abre o site do Slint no navegador. Como o instalador
//! pode estar elevado, o TouchArea que está por cima dele engole o clique. Estes testes conferem
//! que nenhum clique na aba Créditos chega ao site, e que o selo continua no código.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use instalador::fluxo::CREDITOS;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, LogicalSize, ModelRc, VecModel};

slint::include_modules!();

const SELO_NO_CODIGO: &str = "AboutSlint { }";

struct Plataforma {
    relogio: Rc<Cell<Duration>>,
    urls: Rc<RefCell<Vec<String>>>,
}

impl Platform for Plataforma {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }
    fn duration_since_start(&self) -> Duration {
        self.relogio.get()
    }
    fn open_url(&self, url: &str) -> Result<(), PlatformError> {
        self.urls.borrow_mut().push(url.to_string());
        Ok(())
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

#[test]
fn clique_na_aba_creditos_nao_abre_o_site_do_slint() {
    let relogio = Rc::new(Cell::new(Duration::from_secs(1)));
    let urls = Rc::new(RefCell::new(Vec::new()));
    slint::platform::set_platform(Box::new(Plataforma {
        relogio: relogio.clone(),
        urls: urls.clone(),
    }))
    .unwrap();
    let janela = JanelaInstalador::new().unwrap();
    janela.window().set_size(LogicalSize::new(880.0, 560.0));
    janela.set_tela(1);
    janela.set_aba_creditos(true);
    let creditos: Vec<Credito> = CREDITOS
        .iter()
        .map(|c| Credito {
            nome: c.nome.into(),
            uso: c.uso.into(),
            licenca: c.licenca.into(),
        })
        .collect();
    janela.set_creditos(ModelRc::new(VecModel::from(creditos)));
    janela.show().unwrap();
    passar(&relogio, 1600);
    // Varre a janela inteira: o selo fica no topo da aba, mas o teste não depende da posição exata.
    for y in (0..560u32).step_by(8) {
        for x in (0..880u32).step_by(8) {
            clicar(&janela, x as f32, y as f32);
        }
    }
    assert!(
        urls.borrow().is_empty(),
        "cliques na aba Créditos abriram o site {} vez(es)",
        urls.borrow().len()
    );
}

#[test]
fn aba_creditos_usa_o_selo_do_slint_com_toque_por_cima() {
    let fonte = include_str!("../ui/instalador.slint");
    let import_std = fonte
        .lines()
        .find(|l| l.starts_with("import {") && l.contains("\"std-widgets.slint\""))
        .expect("import de std-widgets.slint");
    assert!(
        import_std.contains("AboutSlint"),
        "AboutSlint precisa vir de std-widgets: {import_std}"
    );
    let inicio = fonte
        .find(SELO_NO_CODIGO)
        .expect("o selo AboutSlint sumiu da aba Créditos");
    let depois = &fonte[inicio + SELO_NO_CODIGO.len()..];
    let fim = depois
        .find("Text {")
        .expect("o texto ao lado do selo vem depois dele");
    assert!(
        depois[..fim].contains("TouchArea {"),
        "falta o TouchArea que engole o clique logo depois do AboutSlint"
    );
}
