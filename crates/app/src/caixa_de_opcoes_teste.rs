//! Testes da caixa de opções (`CaixaDeOpcoes`, em `estilo.slint`). O `ComboBox` do Slint troca o
//! valor com a roda do mouse quando tem o foco, então nenhuma tela pode usá-lo. Lê os `.slint` de
//! `ui/` como texto; não abre janela.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use slint::platform::Key;
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::{Exportacao, Janela};

fn arquivos_slint(pasta: &Path, saida: &mut Vec<PathBuf>) {
    for entrada in fs::read_dir(pasta).expect("ler a pasta ui") {
        let caminho = entrada.expect("entrada da pasta ui").path();
        if caminho.is_dir() {
            arquivos_slint(&caminho, saida);
        } else if caminho
            .extension()
            .is_some_and(|extensao| extensao == "slint")
        {
            saida.push(caminho);
        }
    }
}

#[test]
fn nenhuma_tela_usa_o_combobox_do_slint() {
    let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui");
    let mut arquivos = Vec::new();
    arquivos_slint(&ui, &mut arquivos);
    assert!(
        arquivos.len() >= 6,
        "a pasta ui tem só {} arquivos .slint; o teste leu pouco",
        arquivos.len()
    );

    let mut com_caixa = 0;
    let mut achados = Vec::new();
    for arquivo in &arquivos {
        let texto = fs::read_to_string(arquivo).expect("ler arquivo .slint");
        if texto.contains("CaixaDeOpcoes") {
            com_caixa += 1;
        }
        let nome = arquivo.display();
        for (indice, linha) in texto.lines().enumerate() {
            if linha.trim_start().starts_with("//") {
                continue;
            }
            if linha.contains("ComboBox") {
                let numero = indice + 1;
                let trecho = linha.trim();
                achados.push(format!("{nome}:{numero}: {trecho}"));
            }
        }
    }

    assert!(
        achados.is_empty(),
        "tela usando o ComboBox do Slint (a roda troca o valor). Trocar por CaixaDeOpcoes:\n{}",
        achados.join("\n")
    );
    assert!(
        com_caixa >= 6,
        "só {com_caixa} arquivos .slint citam CaixaDeOpcoes; eram pelo menos 6 (estilo e as telas)"
    );
}

// --------------------------------------------------------------------------------------
// A caixa de verdade, na tela de exportação (1366x768). A caixa "Perfil" fica no centro (450, 112): nove
// perfis, índice 4, e `on_escolher_perfil` guarda cada escolha.
// --------------------------------------------------------------------------------------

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

fn tecla(app: &Janela, texto: impl Into<slint::SharedString>) {
    use slint::platform::WindowEvent;
    let text = texto.into();
    app.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    app.window()
        .dispatch_event(WindowEvent::KeyReleased { text });
    assentar(app);
}

/// Uma volta da roda: `delta_y` negativo rola para baixo, positivo para cima.
fn roda(app: &Janela, x: f32, y: f32, delta_y: f32) {
    use slint::platform::WindowEvent;
    app.window().dispatch_event(WindowEvent::PointerScrolled {
        position: slint::LogicalPosition::new(x, y),
        delta_x: 0.0,
        delta_y,
    });
    assentar(app);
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

type Escolhas = Rc<RefCell<Vec<i32>>>;

/// A tela de exportação com a caixa "Perfil" em 4, e a lista das escolhas feitas pela caixa.
fn tela() -> (Janela, Escolhas) {
    slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
        .expect("plataforma de teste");
    let app = Janela::new().expect("janela de teste");
    app.window()
        .set_size(slint::LogicalSize::new(1366.0, 768.0));
    app.show().expect("mostra");
    let perfis: Vec<slint::SharedString> = (0..9).map(|i| format!("P{i}").into()).collect();
    let g = app.global::<Exportacao>();
    g.set_perfis(ModelRc::new(VecModel::from(perfis)));
    g.set_perfil_indice(4);
    g.set_maquina_detalhe("Máquina".into());
    g.set_visivel(true);
    let escolhas: Escolhas = Rc::new(RefCell::new(Vec::new()));
    {
        let escolhas = escolhas.clone();
        g.on_escolher_perfil(move |i| escolhas.borrow_mut().push(i));
    }
    assentar(&app);
    (app, escolhas)
}

/// Leva o foco à caixa pelo Tab, como a tela faz, e a deixa em 4 sem chamadas.
fn focar(app: &Janela, escolhas: &Escolhas) {
    let g = app.global::<Exportacao>();
    let mut voltas = 0;
    while g.get_perfil_indice() == 4 {
        tecla(app, Key::Tab);
        tecla(app, Key::DownArrow);
        voltas += 1;
        assert!(voltas < 200, "o Tab não chega à caixa de perfil");
    }
    tecla(app, Key::UpArrow);
    assert_eq!(g.get_perfil_indice(), 4);
    escolhas.borrow_mut().clear();
}

#[test]
fn com_o_foco_a_roda_nao_troca_a_escolha() {
    let (app, escolhas) = tela();
    focar(&app, &escolhas);
    for delta in [-60.0, 60.0, -60.0, 60.0] {
        roda(&app, 450.0, 112.0, delta);
    }
    assert_eq!(app.global::<Exportacao>().get_perfil_indice(), 4);
    assert!(escolhas.borrow().is_empty(), "{:?}", escolhas.borrow());
}

#[test]
fn seta_fechada_troca_uma_vez_e_nas_pontas_nao_faz_nada() {
    let (app, escolhas) = tela();
    let g = app.global::<Exportacao>();
    focar(&app, &escolhas);

    tecla(&app, Key::DownArrow);
    assert_eq!(g.get_perfil_indice(), 5);
    assert_eq!(*escolhas.borrow(), vec![5]);
    escolhas.borrow_mut().clear();

    g.set_perfil_indice(8);
    tecla(&app, Key::DownArrow);
    assert_eq!(g.get_perfil_indice(), 8, "passou da última opção");
    assert!(escolhas.borrow().is_empty());

    g.set_perfil_indice(0);
    tecla(&app, Key::UpArrow);
    assert_eq!(g.get_perfil_indice(), 0, "passou da primeira opção");
    assert!(escolhas.borrow().is_empty());
}

#[test]
fn clique_abre_as_setas_so_movem_o_realce_e_o_enter_escolhe() {
    let (app, escolhas) = tela();
    let g = app.global::<Exportacao>();
    clique(&app, 450.0, 112.0);
    tecla(&app, Key::DownArrow);
    tecla(&app, Key::DownArrow);
    assert_eq!(g.get_perfil_indice(), 4, "as setas mudaram a escolha");
    assert!(escolhas.borrow().is_empty());

    tecla(&app, Key::Return);
    assert_eq!(g.get_perfil_indice(), 6);
    assert_eq!(*escolhas.borrow(), vec![6]);
}

#[test]
fn esc_fecha_sem_escolher_e_a_seta_fechada_volta_a_funcionar() {
    let (app, escolhas) = tela();
    let g = app.global::<Exportacao>();
    clique(&app, 450.0, 112.0);
    tecla(&app, Key::DownArrow);
    tecla(&app, Key::Escape);
    assert_eq!(g.get_perfil_indice(), 4);
    assert!(escolhas.borrow().is_empty());

    // O foco voltou à caixa: a seta, agora fechada, troca uma vez.
    tecla(&app, Key::DownArrow);
    assert_eq!(g.get_perfil_indice(), 5);
    assert_eq!(*escolhas.borrow(), vec![5]);
}

#[test]
fn clique_numa_linha_da_lista_escolhe_a_dela() {
    let (app, escolhas) = tela();
    let g = app.global::<Exportacao>();
    clique(&app, 450.0, 112.0);
    // A caixa tem 32 px de altura, centro em 112: a lista começa em 130, com 6 px de margem. A segunda
    // linha visível (índice 1) fica entre 168 e 200.
    clique(&app, 450.0, 184.0);
    assert_eq!(g.get_perfil_indice(), 1);
    assert_eq!(*escolhas.borrow(), vec![1]);
}

#[test]
fn clique_fora_da_lista_fecha_sem_escolher() {
    let (app, escolhas) = tela();
    let g = app.global::<Exportacao>();
    clique(&app, 450.0, 112.0);
    clique(&app, 900.0, 400.0);
    assert_eq!(g.get_perfil_indice(), 4);
    assert!(escolhas.borrow().is_empty());
}

#[test]
fn lista_com_menos_itens_prende_o_indice_sem_chamar() {
    let (app, escolhas) = tela();
    let g = app.global::<Exportacao>();
    let tres: Vec<slint::SharedString> = (0..3).map(|i| format!("Q{i}").into()).collect();
    g.set_perfis(ModelRc::new(VecModel::from(tres)));
    assentar(&app);
    assert_eq!(g.get_perfil_indice(), 2);
    assert!(escolhas.borrow().is_empty());

    g.set_perfis(ModelRc::new(VecModel::<slint::SharedString>::default()));
    assentar(&app);
    assert_eq!(g.get_perfil_indice(), 0);
    assert!(escolhas.borrow().is_empty());
}

#[test]
fn caixa_desligada_nao_abre_nem_troca() {
    let (app, escolhas) = tela();
    let g = app.global::<Exportacao>();
    // Com o foco nela, e depois desligada: o Enter e o clique não chegam a ela.
    focar(&app, &escolhas);
    g.set_ed_mudou(true);
    assentar(&app);
    clique(&app, 450.0, 112.0);
    tecla(&app, Key::Return);
    assert_eq!(g.get_perfil_indice(), 4);
    assert!(escolhas.borrow().is_empty());
}
