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

/// Deixa o relógio real andar por `ms`, em quadros de 16 ms, como uma tela aberta: os timers e as
/// animações avançam a cada quadro.
fn deixar_correr(app: &Janela, ms: u64) {
    let fim = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    while std::time::Instant::now() < fim {
        std::thread::sleep(std::time::Duration::from_millis(16));
        assentar(app);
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

fn mover(app: &Janela, x: f32, y: f32) {
    use slint::platform::WindowEvent;
    app.window().dispatch_event(WindowEvent::PointerMoved {
        position: slint::LogicalPosition::new(x, y),
    });
    assentar(app);
}

/// Aperta em (x, y0), move até y1 e solta: o gesto de arrastar a barra de rolagem.
fn arrastar(app: &Janela, x: f32, y0: f32, y1: f32) {
    use slint::platform::{PointerEventButton, WindowEvent};
    let button = PointerEventButton::Left;
    app.window().dispatch_event(WindowEvent::PointerPressed {
        position: slint::LogicalPosition::new(x, y0),
        button,
    });
    mover(app, x, (y0 + y1) / 2.0);
    mover(app, x, y1);
    app.window().dispatch_event(WindowEvent::PointerReleased {
        position: slint::LogicalPosition::new(x, y1),
        button,
    });
    assentar(app);
}

#[test]
fn tab_com_a_lista_aberta_fecha_sem_escolher_e_segue_o_foco() {
    let (app, escolhas) = tela();
    let g = app.global::<Exportacao>();
    clique(&app, 450.0, 112.0);
    tecla(&app, Key::Tab);
    assert_eq!(g.get_perfil_indice(), 4, "o Tab trocou a escolha");
    assert!(escolhas.borrow().is_empty(), "{:?}", escolhas.borrow());
    // O foco saiu da caixa: a seta para baixo não a alcança.
    tecla(&app, Key::DownArrow);
    assert_eq!(g.get_perfil_indice(), 4, "o foco não saiu da caixa");
    assert!(escolhas.borrow().is_empty());
    // Shift+Tab devolve o foco à caixa, já fechada: a seta agora troca uma vez. Com a lista ainda
    // aberta, a seta só moveria o realce.
    tecla(&app, Key::Backtab);
    tecla(&app, Key::DownArrow);
    assert_eq!(
        g.get_perfil_indice(),
        5,
        "a lista ficou aberta depois do Tab"
    );
    assert_eq!(*escolhas.borrow(), vec![5]);
}

#[test]
fn backtab_com_a_lista_aberta_fecha_sem_escolher() {
    let (app, escolhas) = tela();
    let g = app.global::<Exportacao>();
    clique(&app, 450.0, 112.0);
    tecla(&app, Key::Backtab);
    assert_eq!(g.get_perfil_indice(), 4);
    assert!(escolhas.borrow().is_empty());
    // O Tab devolve o foco à caixa, já fechada: a seta agora troca uma vez.
    tecla(&app, Key::Tab);
    tecla(&app, Key::DownArrow);
    assert_eq!(
        g.get_perfil_indice(),
        5,
        "a lista ficou aberta depois do Shift+Tab"
    );
    assert_eq!(*escolhas.borrow(), vec![5]);
}

#[test]
fn arrastar_a_barra_da_lista_nao_fecha_nem_escolhe() {
    let (app, escolhas) = tela();
    let g = app.global::<Exportacao>();
    clique(&app, 450.0, 112.0);
    // A barra de rolagem fica à direita da lista (a lista vai de x 276 a 624, y 140 a 332).
    arrastar(&app, 619.0, 170.0, 220.0);
    assert_eq!(g.get_perfil_indice(), 4);
    assert!(
        escolhas.borrow().is_empty(),
        "o arrastar escolheu: {:?}",
        escolhas.borrow()
    );
    // Continua aberta: a seta só move o realce (se a lista tivesse fechado, a seta trocaria a escolha).
    tecla(&app, Key::DownArrow);
    assert_eq!(g.get_perfil_indice(), 4, "a barra fechou a lista");
    assert!(escolhas.borrow().is_empty());
    tecla(&app, Key::Return);
    assert_eq!(g.get_perfil_indice(), 5);
    assert_eq!(*escolhas.borrow(), vec![5]);
}

#[test]
fn clique_na_caixa_com_a_lista_aberta_fecha_e_nao_reabre() {
    let (app, escolhas) = tela();
    let g = app.global::<Exportacao>();
    clique(&app, 450.0, 112.0);
    clique(&app, 450.0, 112.0);
    assert_eq!(g.get_perfil_indice(), 4);
    assert!(escolhas.borrow().is_empty());
    // Fechada, a seta troca uma vez; reaberta, só moveria o realce.
    tecla(&app, Key::DownArrow);
    assert_eq!(g.get_perfil_indice(), 5, "o clique reabriu a lista");
    assert_eq!(*escolhas.borrow(), vec![5]);
}

#[test]
fn lista_aberta_com_menos_itens_nao_escolhe_fora_da_faixa() {
    let (app, escolhas) = tela();
    let g = app.global::<Exportacao>();
    // A lista abre com o realce em 4; os itens passam a 3 com ela aberta.
    clique(&app, 450.0, 112.0);
    let tres: Vec<slint::SharedString> = (0..3).map(|i| format!("Q{i}").into()).collect();
    g.set_perfis(ModelRc::new(VecModel::from(tres)));
    assentar(&app);
    assert_eq!(g.get_perfil_indice(), 2);
    // Enter: a lista estava fechada pela mudança, então o primeiro Enter a abre; o segundo escolhe.
    tecla(&app, Key::Return);
    tecla(&app, Key::Return);
    assert!(
        escolhas.borrow().iter().all(|&i| (0..=2).contains(&i)),
        "escolha fora de 0..2: {:?}",
        escolhas.borrow()
    );
    assert_eq!(*escolhas.borrow(), vec![2]);
    assert_eq!(g.get_perfil_indice(), 2);
}

/// Como `assentar`, mas sem mandar nenhum evento de ponteiro: só deixa os timers e as animações
/// andarem. Usada no teste do ponteiro parado, para que o ponteiro fique onde o teste o pôs.
fn assentar_so_relogio() {
    for _ in 0..3 {
        slint::platform::update_timers_and_animations();
    }
}

fn tecla_so_relogio(app: &Janela, texto: impl Into<slint::SharedString>) {
    use slint::platform::WindowEvent;
    let text = texto.into();
    app.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    app.window()
        .dispatch_event(WindowEvent::KeyReleased { text });
    assentar_so_relogio();
}

fn mover_so_relogio(app: &Janela, x: f32, y: f32) {
    use slint::platform::WindowEvent;
    app.window().dispatch_event(WindowEvent::PointerMoved {
        position: slint::LogicalPosition::new(x, y),
    });
    assentar_so_relogio();
}

#[test]
fn o_ponteiro_que_anda_move_o_realce_e_o_parado_nao_desfaz_a_seta() {
    let (app, escolhas) = tela();
    let g = app.global::<Exportacao>();
    clique(&app, 450.0, 112.0);
    // A linha 2 fica entre 204 e 236 (a lista começa em 140).
    mover_so_relogio(&app, 450.0, 220.0);
    tecla_so_relogio(&app, Key::Return);
    assert_eq!(
        g.get_perfil_indice(),
        2,
        "o Enter não escolheu a linha em que o ponteiro passou"
    );
    assert_eq!(*escolhas.borrow(), vec![2]);

    // De novo: o ponteiro fica parado na linha 2; as setas levam o realce a 6, rolando a lista.
    escolhas.borrow_mut().clear();
    clique(&app, 450.0, 112.0);
    mover_so_relogio(&app, 450.0, 220.0);
    for _ in 0..4 {
        tecla_so_relogio(&app, Key::DownArrow);
    }
    tecla_so_relogio(&app, Key::Return);
    assert_eq!(g.get_perfil_indice(), 6, "o ponteiro parado desfez a seta");
    assert_eq!(*escolhas.borrow(), vec![6]);
}

/// A caixa "Dado" da aba Colunas (1366 de largura): fica a 123 px do pé da janela, nas duas alturas
/// (520 e 768). A lista não cabe embaixo, então abre para cima.
#[test]
fn a_lista_da_caixa_dado_abre_para_cima_e_o_clique_acima_escolhe_520() {
    // 520: a caixa está em y 365..397; a lista, 204 px acima dela (de 159 a 363).
    let app = tela_colunas(520.0);
    let g = app.global::<Exportacao>();
    clique(&app, 369.0, 381.0);
    tecla(&app, Key::DownArrow);
    assert_eq!(
        g.get_dado_escolhido(),
        0,
        "a seta mudou o valor com a lista aberta"
    );
    // 100 px acima da caixa cai na linha 3 (a lista começa em 165, com linhas de 32 px).
    clique(&app, 369.0, 265.0);
    assert_eq!(g.get_dado_escolhido(), 3);
}

#[test]
fn a_lista_da_caixa_dado_abre_para_cima_tambem_na_janela_de_768() {
    // 768: a caixa está em y 613..645; a lista abre para cima, de 407 a 611 (começa em 413).
    let app = tela_colunas(768.0);
    let g = app.global::<Exportacao>();
    clique(&app, 369.0, 629.0);
    tecla(&app, Key::DownArrow);
    assert_eq!(g.get_dado_escolhido(), 0);
    clique(&app, 369.0, 513.0);
    assert_eq!(g.get_dado_escolhido(), 3);
}

fn tela_colunas(altura: f32) -> Janela {
    slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
        .expect("plataforma de teste");
    let app = Janela::new().expect("janela de teste");
    app.window()
        .set_size(slint::LogicalSize::new(1366.0, altura));
    app.show().expect("mostra");
    let g = app.global::<Exportacao>();
    let perfis: Vec<slint::SharedString> = (0..9).map(|i| format!("P{i}").into()).collect();
    g.set_perfis(ModelRc::new(VecModel::from(perfis)));
    g.set_perfil_indice(4);
    g.set_perfil_de_fabrica(false);
    g.set_editando(true);
    g.set_aba(2);
    g.set_visivel(true);
    let dados: Vec<slint::SharedString> = (0..8).map(|i| format!("Dado {i}").into()).collect();
    g.set_dados_rotulos(ModelRc::new(VecModel::from(dados.clone())));
    g.set_dados_explicacoes(ModelRc::new(VecModel::from(dados)));
    assentar(&app);
    app
}

#[test]
fn a_lista_aberta_acompanha_a_caixa_quando_ela_se_move() {
    // 768: a caixa "Dado" está em y 613..645 e a lista abre para cima. A janela cresce para 900: a
    // caixa desce para y 715..747, e a lista tem de ir com ela (o popup não anda sozinho).
    let app = tela_colunas(768.0);
    let g = app.global::<Exportacao>();
    clique(&app, 369.0, 629.0);
    app.window()
        .set_size(slint::LogicalSize::new(1366.0, 900.0));
    // O acompanhamento espera a caixa parar (60 ms sem mudar de lugar): o relógio tem de andar.
    deixar_correr(&app, 300);
    // 100 px acima da caixa nova (y 715) cai na linha 3 da lista, que agora começa em 515. Com a lista
    // na posição antiga (de 407 a 611), o clique cairia fora dela e a escolha não mudaria.
    clique(&app, 369.0, 615.0);
    assert_eq!(g.get_dado_escolhido(), 3, "a lista ficou na posição antiga");
}

/// Aperta, deixa um quadro passar e solta: o clique de quem segura o botão um instante.
fn aperta_um_quadro_e_solta(app: &Janela, x: f32, y: f32) {
    use slint::platform::{PointerEventButton, WindowEvent};
    let position = slint::LogicalPosition::new(x, y);
    let button = PointerEventButton::Left;
    app.window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    slint::platform::update_timers_and_animations();
    app.window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
    assentar(app);
}

/// A aba DXF (aba 5) da exportação, na tela de 1366x768, com o perfil editável.
fn tela_aba_dxf() -> Janela {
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
    g.set_perfil_de_fabrica(false);
    g.set_editando(true);
    g.set_aba(5);
    assentar(&app);
    app
}

/// A caixa "Unidade" da aba DXF, com a roda de uma notch sobre a área de rolagem. Medidas por sonda
/// (1366x768, uma notch de roda em (550, 400)): a caixa fica cortada no alto da área, e só de y 194 a
/// 218 é clicável. Clicar em y 208 abre a lista. Em 600 ms a rolagem a traz para inteira (de y 196 a
/// 228), e a lista vai de y 236 a 332: Milímetro em 236 a 268, Centímetro em 268 a 300, Polegada em
/// 300 a 332 (centro 316).
#[test]
fn caixa_meio_escondida_na_tela_que_rola_escolhe_no_primeiro_clique() {
    const X: f32 = 550.0;
    const Y_PARTE_VISIVEL: f32 = 208.0;
    const Y_POLEGADA: f32 = 316.0;
    let app = tela_aba_dxf();
    let g = app.global::<Exportacao>();
    roda(&app, X, 400.0, -60.0);
    deixar_correr(&app, 500);
    let mut ed = g.get_ed();
    ed.unidade = 1;
    g.set_ed(ed);
    assentar(&app);

    clique(&app, X, Y_PARTE_VISIVEL);
    deixar_correr(&app, 600);
    aperta_um_quadro_e_solta(&app, X, Y_POLEGADA);
    assert_eq!(
        g.get_ed().unidade,
        2,
        "o primeiro clique na caixa cortada não escolheu Polegada"
    );
}

/// Como `arrastar`, mas sem o evento de ponteiro que `assentar` manda para (1, 1) entre um movimento e
/// outro: aquele pulo tirava o ponteiro da barra no meio do gesto, e a lista não rolava.
fn arrastar_sem_ponteiro_extra(app: &Janela, x: f32, y0: f32, y1: f32) {
    use slint::platform::{PointerEventButton, WindowEvent};
    let button = PointerEventButton::Left;
    app.window().dispatch_event(WindowEvent::PointerPressed {
        position: slint::LogicalPosition::new(x, y0),
        button,
    });
    for y in [(y0 + y1) / 2.0, y1] {
        app.window().dispatch_event(WindowEvent::PointerMoved {
            position: slint::LogicalPosition::new(x, y),
        });
        assentar_so_relogio();
    }
    app.window().dispatch_event(WindowEvent::PointerReleased {
        position: slint::LogicalPosition::new(x, y1),
        button,
    });
    assentar(app);
}

/// A barra de rolagem da lista, arrastada, rola a lista: a linha de cima passa a ser outra. Com a
/// lista aberta, o clique em (450, 152) (a primeira linha visível sem arrastar, que é Milímetro,
/// índice 0) escolhe outro índice depois do arrasto.
#[test]
fn arrastar_a_barra_rola_a_lista_e_a_primeira_linha_muda() {
    let (app, escolhas) = tela();
    clique(&app, 450.0, 112.0);
    arrastar_sem_ponteiro_extra(&app, 619.0, 170.0, 220.0);
    clique(&app, 450.0, 152.0);
    let depois = escolhas.borrow().clone();
    assert_eq!(
        depois.len(),
        1,
        "o clique na linha não escolheu: {depois:?}"
    );
    assert_ne!(
        depois[0], 0,
        "a linha de cima continuou a mesma depois do arrasto"
    );
}
