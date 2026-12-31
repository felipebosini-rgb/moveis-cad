//! Testes de tela da aba "Corte 3D" (rodada 1 do PR 3). Abrem a `Janela` inteira em 1440x900 com a aba aberta, clicam e
//! digitam como a pessoa, e gravam o que os callbacks do `Corte3dUi` recebem. O texto que aparece no campo é lido pelos
//! pixels (`regiao`); o que se prova também é a chamada (quantas vezes, com qual valor e em que ordem). As coordenadas são as da aba na
//! captura de 1440x900 (coluna de 240 px à direita da vista; campo "Posição" em 1000,483).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use slint::ComponentHandle;
use slint::platform::Key;

use editor::camera::VistaPronta;
use editor::exemplo::projeto_de_exemplo;
use editor::{DirecaoDoCorte, Sessao};

use crate::{Corte3dUi, Janela, VistaCorteUi};

struct Plataforma {
    inicio: std::time::Instant,
    /// O relógio de teste, quando o teste precisa avançar o tempo; sem ele, o relógio real.
    relogio: Option<Rc<Cell<std::time::Duration>>>,
}

impl slint::platform::Platform for Plataforma {
    fn create_window_adapter(
        &self,
    ) -> Result<Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
        use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }

    fn duration_since_start(&self) -> std::time::Duration {
        match &self.relogio {
            Some(r) => r.get(),
            None => self.inicio.elapsed(),
        }
    }
}

/// Deixa a tela montar o que falta (os `if` e os `changed`).
fn assentar(app: &Janela) {
    for _ in 0..3 {
        slint::platform::update_timers_and_animations();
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

/// Aperta o botão do mouse sobre (x, y) e não solta. Sem `assentar` depois: ele manda um movimento do ponteiro, e
/// com o botão apertado o movimento arrasta a barra.
fn apertar(app: &Janela, x: f32, y: f32) {
    use slint::platform::{PointerEventButton, WindowEvent};
    app.window().dispatch_event(WindowEvent::PointerPressed {
        position: slint::LogicalPosition::new(x, y),
        button: PointerEventButton::Left,
    });
}

fn soltar(app: &Janela, x: f32, y: f32) {
    use slint::platform::{PointerEventButton, WindowEvent};
    app.window().dispatch_event(WindowEvent::PointerReleased {
        position: slint::LogicalPosition::new(x, y),
        button: PointerEventButton::Left,
    });
    assentar(app);
}

/// O registro das chamadas, em ordem.
type Registro = Rc<RefCell<Vec<String>>>;

/// A janela em 1440x900, com a aba aberta e ligada, na direção De frente, posição 1600 e barra de 0 a 3000.
fn tela() -> (Janela, Registro) {
    tela_com(None)
}

/// A janela de `tela`, com o relógio de teste dado (ver `Plataforma`).
fn tela_com(relogio: Option<Rc<Cell<std::time::Duration>>>) -> (Janela, Registro) {
    slint::platform::set_platform(Box::new(Plataforma {
        inicio: std::time::Instant::now(),
        relogio,
    }))
    .expect("plataforma de teste");
    let app = Janela::new().expect("janela de teste");
    app.window()
        .set_size(slint::LogicalSize::new(1440.0, 900.0));
    app.show().expect("mostra");
    app.set_aba_ativa(1);
    let g = app.global::<Corte3dUi>();
    g.set_ligado(true);
    g.set_aberta(true);
    g.set_direcao(1);
    // O campo começa vazio: o que se digita não soma ao valor do plano.
    g.set_posicao("".into());
    g.set_barra_visivel(true);
    g.set_barra_min(0.0);
    g.set_barra_max(3000.0);
    g.set_barra_valor(1600.0);
    g.set_ajuda("Escolha a direção e a posição do corte.".into());
    let registro: Registro = Rc::new(RefCell::new(Vec::new()));
    {
        let r = registro.clone();
        let janela = app.as_weak();
        g.on_digitar_posicao(move |texto| {
            r.borrow_mut().push(format!("digitar:{texto}"));
            // Como o Rust real: o plano repõe o campo (sobe a geração).
            if let Some(app) = janela.upgrade() {
                let g = app.global::<Corte3dUi>();
                g.set_geracao(g.get_geracao() + 1);
            }
        });
    }
    {
        let r = registro.clone();
        g.on_digitar_inclinacao(move |texto| {
            r.borrow_mut().push(format!("digitar-inclinacao:{texto}"))
        });
    }
    {
        let r = registro.clone();
        g.on_digitar_giro(move |texto| r.borrow_mut().push(format!("digitar-giro:{texto}")));
    }
    {
        let r = registro.clone();
        g.on_passo_posicao(move |d| r.borrow_mut().push(format!("passo:{d}")));
    }
    {
        let r = registro.clone();
        g.on_arrastar_barra(move |v| r.borrow_mut().push(format!("arrastar:{v}")));
    }
    {
        let r = registro.clone();
        g.on_soltar_barra(move || r.borrow_mut().push("soltar".into()));
    }
    {
        let r = registro.clone();
        g.on_alternar(move || r.borrow_mut().push("alternar".into()));
    }
    {
        // Ligação de teste: o Rust real tira o foco da vista pelo `invoke_focar_vista`.
        let janela = app.as_weak();
        g.on_devolver_foco(move || {
            if let Some(app) = janela.upgrade() {
                app.invoke_focar_vista();
            }
        });
    }
    {
        let r = registro.clone();
        app.global::<VistaCorteUi>()
            .on_abrir_tela(move || r.borrow_mut().push("abrir".into()));
    }
    assentar(&app);
    (app, registro)
}

/// O campo "Posição" (o TextInput), e os botões − e + logo abaixo dele.
const CAMPO_POSICAO: (f32, f32) = (1000.0, 448.0);
const BOTAO_MAIS: (f32, f32) = (955.0, 489.0);
/// A chave "Ligado".
const CHAVE_LIGADO: (f32, f32) = (900.0, 223.0);
/// A barra de posição (a faixa do meio) e o botão "Gerar vista 2D".
const BARRA_Y: f32 = 526.0;
const BARRA_ESQUERDA: f32 = 892.0;
const BARRA_LARGURA: f32 = 216.0;
const BOTAO_GERAR: (f32, f32) = (1000.0, 605.0);
/// O campo do giro, no Inclinado (com a aba a 35 px acima da captura).
const GIRO: (f32, f32) = (1000.0, 686.0);
/// Um ponto da vista 3D (fora da aba): tira o foco do campo sem mexer em nada.
const VISTA: (f32, f32) = (400.0, 665.0);

fn chamadas(registro: &Registro) -> Vec<String> {
    registro.borrow().clone()
}

#[test]
fn enter_no_campo_chama_digitar_uma_vez() {
    let (app, registro) = tela();
    clique(&app, CAMPO_POSICAO.0, CAMPO_POSICAO.1);
    tecla(&app, "1");
    tecla(&app, "5");
    tecla(&app, "0");
    tecla(&app, "0");
    tecla(&app, Key::Return);
    assert_eq!(chamadas(&registro), vec!["digitar:1500".to_string()]);
}

#[test]
fn texto_invalido_vai_ao_rust_que_recusa_e_repoe_pela_geracao() {
    let (app, registro) = tela();
    clique(&app, CAMPO_POSICAO.0, CAMPO_POSICAO.1);
    tecla(&app, "a");
    tecla(&app, "b");
    tecla(&app, "c");
    tecla(&app, Key::Return);
    // O Rust decide: o texto inválido chega como está, e o campo volta quando a geração sobe.
    assert_eq!(chamadas(&registro), vec!["digitar:abc".to_string()]);
}

#[test]
fn esc_repoe_o_campo_sem_chamar_nada() {
    let (app, registro) = tela();
    clique(&app, CAMPO_POSICAO.0, CAMPO_POSICAO.1);
    tecla(&app, "9");
    tecla(&app, Key::Escape);
    // Esc devolve o foco à vista, que tira o foco do campo: o texto repetido não pode aplicar.
    clique(&app, VISTA.0, VISTA.1);
    assert!(chamadas(&registro).is_empty(), "{:?}", chamadas(&registro));
}

#[test]
fn desmarcar_ligado_chama_alternar_uma_vez() {
    let (app, registro) = tela();
    clique(&app, CHAVE_LIGADO.0, CHAVE_LIGADO.1);
    assert_eq!(chamadas(&registro), vec!["alternar".to_string()]);
}

#[test]
fn sair_do_campo_sem_enter_aplica_uma_vez() {
    let (app, registro) = tela();
    clique(&app, CAMPO_POSICAO.0, CAMPO_POSICAO.1);
    tecla(&app, "8");
    tecla(&app, "0");
    tecla(&app, "0");
    clique(&app, VISTA.0, VISTA.1);
    assert_eq!(chamadas(&registro), vec!["digitar:800".to_string()]);
}

#[test]
fn digitar_e_clicar_mais_nao_aplica_o_texto_pendente() {
    let (app, registro) = tela();
    clique(&app, CAMPO_POSICAO.0, CAMPO_POSICAO.1);
    tecla(&app, "8");
    tecla(&app, "0");
    tecla(&app, "0");
    clique(&app, BOTAO_MAIS.0, BOTAO_MAIS.1);
    // O passo vale sobre o plano (1600), e o texto pendente é descartado.
    assert_eq!(chamadas(&registro), vec!["passo:10".to_string()]);
}

#[test]
fn bolinha_na_ponta_esquerda_nao_arrasta_so_solta() {
    // Valor 0: a bolinha está na ponta esquerda. Apertar nela não manda `arrastar`.
    let (app, registro) = tela();
    app.global::<Corte3dUi>().set_barra_valor(0.0);
    assentar(&app);
    apertar(&app, BARRA_ESQUERDA + 7.0, BARRA_Y);
    soltar(&app, BARRA_ESQUERDA + 7.0, BARRA_Y);
    assert_eq!(chamadas(&registro), vec!["soltar".to_string()]);
}

#[test]
fn bolinha_na_ponta_direita_nao_arrasta_so_solta() {
    let (app, registro) = tela();
    app.global::<Corte3dUi>().set_barra_valor(3000.0);
    assentar(&app);
    apertar(&app, BARRA_ESQUERDA + BARRA_LARGURA - 7.0, BARRA_Y);
    soltar(&app, BARRA_ESQUERDA + BARRA_LARGURA - 7.0, BARRA_Y);
    assert_eq!(chamadas(&registro), vec!["soltar".to_string()]);
}

#[test]
fn bolinha_no_centro_com_cinco_pixels_de_folga_nao_arrasta() {
    let (app, registro) = tela();
    app.global::<Corte3dUi>().set_barra_valor(1500.0);
    assentar(&app);
    // Centro da bolinha em 1500: 892 + 7 + 202 × 0,5 = 1000. Apertar a +5 px não move o valor.
    apertar(&app, 1005.0, BARRA_Y);
    soltar(&app, 1005.0, BARRA_Y);
    assert_eq!(chamadas(&registro), vec!["soltar".to_string()]);
}

#[test]
fn bolinha_com_folga_arrasta_so_quando_o_ponteiro_anda() {
    let (app, registro) = tela();
    app.global::<Corte3dUi>().set_barra_valor(1500.0);
    assentar(&app);
    apertar(&app, 1005.0, BARRA_Y);
    mover(&app, 1025.0, BARRA_Y);
    soltar(&app, 1025.0, BARRA_Y);
    let vistos = chamadas(&registro);
    assert_eq!(vistos.len(), 2, "{vistos:?}");
    // Centro + 20 px: (133 − 5 − 7) / 202 × 3000 = 1797,03.
    assert!(
        (valor_do_arrasto(&vistos[0]) - 1797.03).abs() <= 1.0,
        "{vistos:?}"
    );
    assert_eq!(vistos[1], "soltar");
}

#[test]
fn trilho_longe_da_bolinha_leva_a_bolinha_ao_ponteiro() {
    let (app, registro) = tela();
    app.global::<Corte3dUi>().set_barra_valor(1500.0);
    assentar(&app);
    // 50 px do começo do trilho, longe da bolinha (centro em 108 px): (50 − 7) / 202 × 3000 = 638,61.
    apertar(&app, BARRA_ESQUERDA + 50.0, BARRA_Y);
    soltar(&app, BARRA_ESQUERDA + 50.0, BARRA_Y);
    let vistos = chamadas(&registro);
    assert!(
        (valor_do_arrasto(&vistos[0]) - 638.61).abs() <= 1.0,
        "{vistos:?}"
    );
    assert_eq!(vistos[1], "soltar");
}

#[test]
fn soltar_a_barra_devolve_o_foco() {
    let (app, registro) = tela();
    let devolucoes = Rc::new(Cell::new(0u32));
    {
        let d = devolucoes.clone();
        app.global::<Corte3dUi>()
            .on_devolver_foco(move || d.set(d.get() + 1));
    }
    app.global::<Corte3dUi>().set_barra_valor(1500.0);
    assentar(&app);
    apertar(&app, 1005.0, BARRA_Y);
    soltar(&app, 1005.0, BARRA_Y);
    assert_eq!(chamadas(&registro), vec!["soltar".to_string()]);
    assert_eq!(devolucoes.get(), 1);
}

#[test]
fn texto_pendente_nao_sobrevive_a_religar_e_gerar_nao_aplica() {
    let (app, registro) = tela();
    clique(&app, CAMPO_POSICAO.0, CAMPO_POSICAO.1);
    tecla(&app, "8");
    tecla(&app, "0");
    tecla(&app, "0");
    clique(&app, CHAVE_LIGADO.0, CHAVE_LIGADO.1);
    let g = app.global::<Corte3dUi>();
    g.set_ligado(false);
    assentar(&app);
    g.set_ligado(true);
    assentar(&app);
    clique(&app, BOTAO_GERAR.0, BOTAO_GERAR.1);
    let vistos = chamadas(&registro);
    assert!(
        !vistos.iter().any(|c| c.starts_with("digitar:")),
        "{vistos:?}"
    );
    assert!(vistos.contains(&"abrir".to_string()), "{vistos:?}");
}

#[test]
fn religar_mostra_a_chave_marcada() {
    let (app, _registro) = tela();
    let antes = regiao(&app, 885, 1100, 210, 240);
    clique(&app, CHAVE_LIGADO.0, CHAVE_LIGADO.1);
    let g = app.global::<Corte3dUi>();
    g.set_ligado(false);
    assentar(&app);
    g.set_ligado(true);
    assentar(&app);
    mover(&app, 1.0, 1.0);
    let depois = regiao(&app, 885, 1100, 210, 240);
    assert!(antes == depois, "a chave religada não é igual à de antes");
}

#[test]
fn campo_volta_ao_valor_do_plano_depois_do_invalido() {
    let (app, registro) = tela();
    app.global::<Corte3dUi>().set_posicao("1600".into());
    assentar(&app);
    clique(&app, CAMPO_POSICAO.0, CAMPO_POSICAO.1);
    tecla(&app, "a");
    tecla(&app, "b");
    tecla(&app, "c");
    tecla(&app, Key::Return);
    clique(&app, CAMPO_POSICAO.0, CAMPO_POSICAO.1);
    tecla(&app, Key::End);
    tecla(&app, "5");
    tecla(&app, Key::Return);
    // O "abc" entra depois do 1600; o plano repõe o campo, e o End + "5" dá 16005.
    assert_eq!(
        chamadas(&registro),
        vec!["digitar:1600abc".to_string(), "digitar:16005".to_string()]
    );
}

#[test]
fn esc_volta_ao_valor_do_plano() {
    let (app, registro) = tela();
    app.global::<Corte3dUi>().set_posicao("1600".into());
    assentar(&app);
    clique(&app, CAMPO_POSICAO.0, CAMPO_POSICAO.1);
    tecla(&app, "9");
    tecla(&app, Key::Escape);
    clique(&app, CAMPO_POSICAO.0, CAMPO_POSICAO.1);
    tecla(&app, Key::End);
    tecla(&app, "5");
    tecla(&app, Key::Return);
    assert_eq!(chamadas(&registro), vec!["digitar:16005".to_string()]);
}

#[test]
fn campo_acompanha_o_plano_depois_de_digitar() {
    let (app, registro) = tela();
    app.global::<Corte3dUi>().set_posicao("1600".into());
    assentar(&app);
    clique(&app, CAMPO_POSICAO.0, CAMPO_POSICAO.1);
    tecla(&app, Key::End);
    tecla(&app, "1");
    tecla(&app, Key::Return);
    app.global::<Corte3dUi>().set_posicao("1700".into());
    assentar(&app);
    clique(&app, CAMPO_POSICAO.0, CAMPO_POSICAO.1);
    tecla(&app, Key::End);
    tecla(&app, "5");
    tecla(&app, Key::Return);
    assert_eq!(
        chamadas(&registro),
        vec!["digitar:16001".to_string(), "digitar:17005".to_string()]
    );
}

#[test]
fn giro_desabilitado_nao_recebe_digitacao() {
    let (app, registro) = tela();
    let g = app.global::<Corte3dUi>();
    g.set_direcao(3);
    g.set_giro("0".into());
    g.set_giro_habilitado(false);
    assentar(&app);
    clique(&app, GIRO.0, GIRO.1);
    tecla(&app, "5");
    tecla(&app, Key::Return);
    clique(&app, VISTA.0, VISTA.1);
    let vistos = chamadas(&registro);
    assert!(
        !vistos.iter().any(|c| c.starts_with("digitar-giro")),
        "{vistos:?}"
    );
}

#[test]
fn digitar_e_clicar_gerar_aplica_antes_de_abrir_a_vista_2d() {
    let (app, registro) = tela();
    clique(&app, CAMPO_POSICAO.0, CAMPO_POSICAO.1);
    tecla(&app, "9");
    tecla(&app, "0");
    tecla(&app, "0");
    clique(&app, BOTAO_GERAR.0, BOTAO_GERAR.1);
    assert_eq!(
        chamadas(&registro),
        vec!["digitar:900".to_string(), "abrir".to_string()]
    );
}

/// Ponteiro andando, sem `assentar` (o botão pode estar apertado, e `assentar` manda um movimento a mais).
fn mover(app: &Janela, x: f32, y: f32) {
    app.window()
        .dispatch_event(slint::platform::WindowEvent::PointerMoved {
            position: slint::LogicalPosition::new(x, y),
        });
}

/// O valor (mm) de uma chamada `arrastar:<valor>`.
fn valor_do_arrasto(chamada: &str) -> f64 {
    chamada
        .strip_prefix("arrastar:")
        .expect("chamada de arrasto")
        .parse::<f64>()
        .expect("valor do arrasto")
}

/// As cores (r, g, b) de uma região da janela, em linhas.
fn regiao(app: &Janela, x0: u32, x1: u32, y0: u32, y1: u32) -> Vec<(u8, u8, u8)> {
    for _ in 0..3 {
        assentar(app);
        let _ = app.window().take_snapshot();
    }
    let foto = app.window().take_snapshot().expect("foto da janela");
    let largura = foto.width() as usize;
    let pixels = foto.as_slice();
    let mut cores = Vec::new();
    for y in y0..y1 {
        for x in x0..x1 {
            let p = pixels[y as usize * largura + x as usize];
            cores.push((p.r, p.g, p.b));
        }
    }
    cores
}

#[test]
fn giro_habilitado_recebe_digitacao() {
    let (app, registro) = tela();
    let g = app.global::<Corte3dUi>();
    g.set_direcao(3);
    g.set_giro("0".into());
    g.set_giro_habilitado(true);
    assentar(&app);
    clique(&app, GIRO.0, GIRO.1);
    tecla(&app, "5");
    tecla(&app, Key::Return);
    clique(&app, VISTA.0, VISTA.1);
    let vistos = chamadas(&registro);
    assert!(
        vistos.iter().any(|c| c.starts_with("digitar-giro:")),
        "{vistos:?}"
    );
}

/// A origem (px da janela) da vista 3D na captura de 1440x900. Estimada pela caixa dos pixels laranja de uma seta de
/// teste: x de 215 a 408, y de 257 a 266 (as pontas e a cabeça perdem a borda para o contorno branco). A seta de teste
/// vai de (100, 100) a (300, 100) em px lógicos da vista.
const ORIGEM_DA_VISTA: (u32, u32) = (112, 162);
const LARANJA: (u8, u8, u8) = (0xff, 0x8a, 0x00);
const CINZA: (u8, u8, u8) = (0x8a, 0x8a, 0x8a);

/// Põe a seta de teste na vista: visível ou não, pega ou não.
fn seta_de_teste(app: &Janela, visivel: bool, pega: bool) {
    let g = app.global::<Corte3dUi>();
    g.set_seta_comandos(
        crate::seta_corte_ui::comandos_da_seta((100.0, 100.0), (300.0, 100.0), false).into(),
    );
    g.set_seta_visivel(visivel);
    g.set_seta_pega(pega);
    assentar(app);
}

/// Há um pixel da cor numa área de 3 × 3 px em volta do ponto (`dx`, `dy`, px lógicos) a partir do meio da haste.
fn tem_cor_perto_do_meio_da_haste(app: &Janela, dx: i32, dy: i32, cor: (u8, u8, u8)) -> bool {
    let (ox, oy) = ORIGEM_DA_VISTA;
    let x = (ox as i32 + 200 + dx) as u32;
    let y = (oy as i32 + 100 + dy) as u32;
    regiao(app, x - 1, x + 2, y - 1, y + 2).contains(&cor)
}

#[test]
fn seta_pega_e_laranja_na_coordenada_pedida_e_cinza_sem_pega() {
    let (app, _) = tela();
    seta_de_teste(&app, true, true);
    assert!(tem_cor_perto_do_meio_da_haste(&app, 0, 0, LARANJA));
    // A 20 px acima da haste, fora da seta: não há cor de seta. Prova que o viewbox não estica o desenho.
    assert!(!tem_cor_perto_do_meio_da_haste(&app, 0, -20, LARANJA));
    assert!(!tem_cor_perto_do_meio_da_haste(&app, 0, -20, CINZA));
    seta_de_teste(&app, true, false);
    assert!(tem_cor_perto_do_meio_da_haste(&app, 0, 0, CINZA));
    assert!(!tem_cor_perto_do_meio_da_haste(&app, 0, 0, LARANJA));
}

#[test]
fn seta_invisivel_nao_desenha_nem_laranja_nem_cinza() {
    let (app, _) = tela();
    seta_de_teste(&app, false, true);
    assert!(!tem_cor_perto_do_meio_da_haste(&app, 0, 0, LARANJA));
    assert!(!tem_cor_perto_do_meio_da_haste(&app, 0, 0, CINZA));
}

/// Põe o arco de teste na vista: um traço horizontal de (100, 200) a (300, 200), com as pontas, visível, pega ou não.
fn arco_de_teste(app: &Janela, pega: bool) {
    let g = app.global::<Corte3dUi>();
    let pontos = [(100.0, 200.0), (200.0, 200.0), (300.0, 200.0)];
    g.set_arco_comandos(crate::seta_corte_ui::comandos_do_arco(&pontos).into());
    g.set_arco_pontas(crate::seta_corte_ui::pontas_do_arco(&pontos, false).into());
    g.set_arco_visivel(true);
    g.set_arco_pega(pega);
    assentar(app);
}

/// Há um pixel da cor numa área de 3 × 3 px em volta do ponto (`x`, `y`, px lógicos da vista).
fn tem_cor_na_vista(app: &Janela, x: i32, y: i32, cor: (u8, u8, u8)) -> bool {
    let (ox, oy) = ORIGEM_DA_VISTA;
    let x = (ox as i32 + x) as u32;
    let y = (oy as i32 + y) as u32;
    regiao(app, x - 1, x + 2, y - 1, y + 2).contains(&cor)
}

#[test]
fn arco_pega_e_laranja_no_traco_e_cinza_sem_pega() {
    let (app, _) = tela();
    arco_de_teste(&app, true);
    assert!(tem_cor_na_vista(&app, 200, 200, LARANJA), "no traço");
    assert!(tem_cor_na_vista(&app, 305, 200, LARANJA), "na ponta");
    // A 20 px do traço não há cor de arco: prova que o viewbox não estica o desenho.
    assert!(!tem_cor_na_vista(&app, 200, 180, LARANJA));
    assert!(!tem_cor_na_vista(&app, 200, 180, CINZA));
    arco_de_teste(&app, false);
    assert!(tem_cor_na_vista(&app, 200, 200, CINZA), "sem pega: cinza");
    assert!(!tem_cor_na_vista(&app, 200, 200, LARANJA));
}

#[test]
fn rotulo_do_giro_aparece_so_com_texto() {
    let (app, _) = tela();
    arco_de_teste(&app, true);
    let g = app.global::<Corte3dUi>();
    g.set_arco_angulo_x(200.0);
    g.set_arco_angulo_y(200.0);
    // O rótulo fica a 16 px à direita e 28 px acima do ponteiro, na faixa 216..290 e 174..190 da vista.
    let (ox, oy) = ORIGEM_DA_VISTA;
    let area = |app: &Janela| regiao(app, ox + 216, ox + 290, oy + 174, oy + 190);
    g.set_arco_angulo("".into());
    assentar(&app);
    let sem_texto = area(&app);
    g.set_arco_angulo("30°".into());
    assentar(&app);
    let com_texto = area(&app);
    assert_ne!(sem_texto, com_texto, "o rótulo devia aparecer com texto");
}

/// Um corte de verdade (projeto de exemplo, Inclinado 45°, isométrica, escala 1,5), com o arco pegável.
fn sessao_do_arco() -> Sessao {
    let mut s = Sessao::com_projeto(projeto_de_exemplo());
    s.definir_vista(VistaPronta::Isometrica);
    s.definir_viewport(1000.0, 700.0);
    s.escolher_direcao_do_corte(DirecaoDoCorte::Inclinado);
    assert!(s.definir_angulo_do_corte(45.0, 0.0), "o ângulo não pegou");
    s.alternar_corte_3d();
    s.definir_escala(1.5);
    s.enquadrar_tudo();
    s
}

#[test]
fn espelhar_mostra_o_realce_e_o_giro_do_arco() {
    let (app, _) = tela();
    let g = app.global::<Corte3dUi>();
    let mut s = sessao_do_arco();
    let meio = s.arco_do_corte().expect("há arco").pontos[10];
    // Parado, com o cursor no meio do arco e sem botão: o arco realça, a seta não, e não há giro.
    crate::seta_corte_ui::espelhar(&app, &mut s, meio, true);
    assert!(g.get_arco_realce(), "parado sobre o arco devia realçar");
    assert!(!g.get_seta_realce(), "a seta não devia realçar");
    assert_eq!(g.get_arco_angulo().as_str(), "");
    // Girando 30° pelo arco: o rótulo "30°", na posição do cursor (÷ 1,5), a seta sem realce e a dica do Ctrl.
    let mais30 = s.arco_do_corte().expect("há arco").pontos[16];
    assert!(s.pegar_alca_do_corte(meio));
    assert!(s.arrastar_alca_do_corte(mais30, false));
    crate::seta_corte_ui::espelhar(&app, &mut s, mais30, false);
    assert_eq!(g.get_arco_angulo().as_str(), "30°");
    assert!((g.get_arco_angulo_x() - (mais30.0 / 1.5) as f32).abs() < 1e-3);
    assert!((g.get_arco_angulo_y() - (mais30.1 / 1.5) as f32).abs() < 1e-3);
    assert!(!g.get_seta_realce(), "girando o arco, a seta não realça");
    assert!(g.get_ajuda().contains("Segure Ctrl"), "{}", g.get_ajuda());
    // Depois de soltar, o rótulo some.
    s.soltar_alca_do_corte();
    crate::seta_corte_ui::espelhar(&app, &mut s, mais30, true);
    assert_eq!(g.get_arco_angulo().as_str(), "");
}

#[test]
fn espelhar_some_o_rotulo_com_o_esc() {
    let (app, _) = tela();
    let g = app.global::<Corte3dUi>();
    let mut s = sessao_do_arco();
    let meio = s.arco_do_corte().expect("há arco").pontos[10];
    let mais30 = s.arco_do_corte().expect("há arco").pontos[16];
    assert!(s.pegar_alca_do_corte(meio));
    assert!(s.arrastar_alca_do_corte(mais30, false));
    crate::seta_corte_ui::espelhar(&app, &mut s, mais30, false);
    assert_eq!(g.get_arco_angulo().as_str(), "30°");
    // O Esc volta o corte ao do começo e o rótulo some.
    assert!(s.cancelar_alca_do_corte());
    crate::seta_corte_ui::espelhar(&app, &mut s, mais30, true);
    assert_eq!(g.get_arco_angulo().as_str(), "");
}

#[test]
fn clique_na_haste_desenhada_chega_a_on_ponteiro() {
    let (app, _) = tela();
    let pontos: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    {
        let r = pontos.clone();
        app.on_ponteiro(move |botao, tipo, x, y, _, _, _| {
            r.borrow_mut().push(format!("{botao}:{tipo}:{x}:{y}"));
        });
    }
    seta_de_teste(&app, true, true);
    pontos.borrow_mut().clear();
    let (ox, oy) = ORIGEM_DA_VISTA;
    clique(&app, (ox + 200) as f32, (oy + 100) as f32);
    // A coordenada do `ponteiro` é a da vista (o `toque` fica sobre ela): 200 e 100, e o aperto é o tipo 0.
    let vistos = pontos.borrow().clone();
    assert_eq!(
        vistos.first().map(String::as_str),
        Some("0:0:200:100"),
        "{vistos:?}"
    );
}

#[test]
fn texto_pendente_nao_e_aplicado_depois_do_aperto_na_seta() {
    let (app, registro) = tela();
    seta_de_teste(&app, true, true);
    {
        // O descarte que o `ao_apertar` faz ao pegar a seta (`descartar_pendente`): zera o pendente e sobe a geração.
        let janela = app.as_weak();
        app.on_ponteiro(move |botao, tipo, _, _, _, _, _| {
            if let (0, 0, Some(app)) = (botao, tipo, janela.upgrade()) {
                let g = app.global::<Corte3dUi>();
                g.set_pendente_de(0);
                g.set_pendente_texto("".into());
                g.set_geracao(g.get_geracao() + 1);
            }
        });
    }
    // Digita 800 em Posição, sem Enter, e aperta sobre a seta desenhada.
    clique(&app, CAMPO_POSICAO.0, CAMPO_POSICAO.1);
    tecla(&app, "8");
    tecla(&app, "0");
    tecla(&app, "0");
    let (ox, oy) = ORIGEM_DA_VISTA;
    clique(&app, (ox + 200) as f32, (oy + 100) as f32);
    let vistos = chamadas(&registro);
    assert!(
        !vistos.iter().any(|c| c.starts_with("digitar:")),
        "{vistos:?}"
    );
}

/// Um trecho de código: do `assinatura` até o fim da função (a linha `}` em coluna zero).
fn corpo_da_funcao<'a>(codigo: &'a str, assinatura: &str) -> &'a str {
    let inicio = codigo
        .find(assinatura)
        .unwrap_or_else(|| panic!("{assinatura} não existe"));
    let resto = &codigo[inicio..];
    &resto[..resto.find("\n}\n").expect("o fim da função")]
}

#[test]
fn parada_dispara_corte_parou_uma_vez_150_ms_depois_da_ultima_atualizacao() {
    let relogio = Rc::new(Cell::new(std::time::Duration::ZERO));
    let (app, _) = tela_com(Some(relogio.clone()));
    let disparos = Rc::new(Cell::new(0));
    {
        let d = disparos.clone();
        app.global::<Corte3dUi>()
            .on_corte_parou(move || d.set(d.get() + 1));
    }
    let parada = slint::Timer::default();
    let avanca = |ms: u64| {
        relogio.set(relogio.get() + std::time::Duration::from_millis(ms));
        slint::platform::update_timers_and_animations();
    };
    crate::corte_3d::armar_parada_com(&parada, &app);
    avanca(60);
    // A segunda atualização reinicia a contagem: 149 ms depois dela, ainda não dispara.
    crate::corte_3d::armar_parada_com(&parada, &app);
    avanca(149);
    assert_eq!(
        disparos.get(),
        0,
        "disparou antes de 150 ms da última atualização"
    );
    avanca(2);
    assert_eq!(disparos.get(), 1, "o corte-parou devia disparar uma vez");
    avanca(500);
    assert_eq!(disparos.get(), 1, "um disparo só, sem repetir");
}

#[test]
fn os_arrastos_armam_a_parada_e_o_fim_dele_a_para() {
    let corte = include_str!("corte_3d.rs");
    let main = include_str!("main.rs");
    assert!(corpo_da_funcao(corte, "fn arrastar(").contains("armar_parada(app, e)"));
    assert!(
        corpo_da_funcao(main, "fn ao_mover_o_ponteiro(").contains("corte_3d::armar_parada(app, e)")
    );
    assert!(corpo_da_funcao(corte, "fn soltar(").contains("parar_parada(e)"));
    assert!(corpo_da_funcao(main, "fn ao_digitar(").contains("corte_3d::parar_parada(e)"));
}
