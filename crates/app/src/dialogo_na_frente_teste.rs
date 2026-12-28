//! Testes da ordem dos diálogos do `principal.slint`: a pergunta de salvar alterações (e os erros e a trava) tem de
//! ficar por cima de qualquer tela, inclusive do painel de importação e da janela de configuração. Abre a janela de
//! verdade (plataforma de teste, sem tela) e clica numa grade de 10 px sobre a janela inteira.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, VecModel};

use crate::Janela;

struct Plataforma(std::time::Instant);

impl slint::platform::Platform for Plataforma {
    fn create_window_adapter(
        &self,
    ) -> Result<Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
        use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }

    fn duration_since_start(&self) -> std::time::Duration {
        self.0.elapsed()
    }
}

/// Cria o que os `if` da tela pedem e roda os `changed` e os `init`.
fn assentar(app: &Janela) {
    for _ in 0..3 {
        slint::platform::update_timers_and_animations();
        // Um evento sem efeito: antes de entregá-lo o Slint monta o que falta na tela.
        app.window()
            .dispatch_event(slint::platform::WindowEvent::PointerMoved {
                position: slint::LogicalPosition::new(1.0, 1.0),
            });
    }
}

fn clique(app: &Janela, x: f32, y: f32) {
    use slint::platform::{PointerEventButton, WindowEvent};
    let position = slint::LogicalPosition::new(x, y);
    let button = PointerEventButton::Left;
    app.window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    app.window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
    assentar(app);
}

/// Uma janela de 1366x768 com a pergunta de salvar aberta, e o que `por_cima` abre atrás dela.
fn janela(por_cima: impl FnOnce(&Janela)) -> Janela {
    slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
        .expect("plataforma de teste");
    let app = Janela::new().expect("janela de teste");
    app.window()
        .set_size(slint::LogicalSize::new(1366.0, 768.0));
    app.show().expect("mostra");
    let botoes: Vec<slint::SharedString> = ["Salvar", "Não salvar", "Cancelar"]
        .into_iter()
        .map(Into::into)
        .collect();
    app.set_dlg_visivel(true);
    app.set_dlg_titulo("Salvar alterações?".into());
    app.set_dlg_texto("O projeto mudou desde a última vez.".into());
    app.set_dlg_altura(260.0);
    app.set_dlg_botoes(ModelRc::new(VecModel::from(botoes)));
    por_cima(&app);
    assentar(&app);
    app
}

/// Guarda os cliques dos botões do diálogo e quantas vezes o "Cancelar" da importação foi chamado.
fn registrar(app: &Janela) -> (Rc<RefCell<Vec<i32>>>, Rc<Cell<u32>>) {
    let botoes = Rc::new(RefCell::new(Vec::new()));
    let cancelou = Rc::new(Cell::new(0));
    {
        let botoes = botoes.clone();
        app.on_dialogo_botao(move |indice| botoes.borrow_mut().push(indice));
    }
    {
        let cancelou = cancelou.clone();
        app.on_cancelar_importacao(move || cancelou.set(cancelou.get() + 1));
    }
    (botoes, cancelou)
}

/// Clica numa grade de 10 px sobre a janela inteira.
fn varrer_a_janela(app: &Janela) {
    for y in (0..768).step_by(10) {
        for x in (0..1366).step_by(10) {
            clique(app, x as f32, y as f32);
        }
    }
}

fn conferir(botoes: &Rc<RefCell<Vec<i32>>>, cancelou: &Rc<Cell<u32>>) {
    let mut vistos = botoes.borrow().clone();
    vistos.sort();
    vistos.dedup();
    assert_eq!(
        vistos,
        vec![0, 1, 2],
        "os três botões da pergunta de salvar precisam receber clique"
    );
    assert_eq!(
        cancelou.get(),
        0,
        "o clique foi parar no painel de importação, que está atrás"
    );
}

#[test]
fn a_pergunta_de_salvar_fica_por_cima_do_painel_de_importacao() {
    let app = janela(|app| app.set_importando(true));
    let (botoes, cancelou) = registrar(&app);
    varrer_a_janela(&app);
    conferir(&botoes, &cancelou);
}

#[test]
fn a_pergunta_de_salvar_fica_por_cima_da_configuracao() {
    let app = janela(|app| app.set_mostrar_config(true));
    let (botoes, cancelou) = registrar(&app);
    varrer_a_janela(&app);
    conferir(&botoes, &cancelou);
    assert!(
        app.get_mostrar_config(),
        "o clique fechou a configuração, que está atrás"
    );
}
