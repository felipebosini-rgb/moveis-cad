//! Testes da janela de importação com o "Projeto do arquiteto", na janela mínima (1280 x 620, `principal.slint`).
//! Abre a janela de verdade (plataforma de teste, sem tela), espelha uma tela com 30 linhas na árvore e clica
//! numa grade de 10 px sobre a janela inteira. Os callbacks só anotam o que recebem: nenhum muda o estado da
//! tela, então a varredura é a mesma do começo ao fim. Defeito evitado: um botão ou um campo fora da janela
//! mínima, que nenhum outro teste vê.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalSize, ModelRc, SharedString, VecModel};

use crate::importacao_ui::MENSAGEM_DE_CORTE_DO_ARQUITETO;
use crate::{ImportacaoUi, Janela, LinhaImpUi};

const LARGURA_MINIMA: f32 = 1280.0;
const ALTURA_MINIMA: f32 = 620.0;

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

/// Deixa o Slint montar o que os `if` pedem e rodar os `init`.
fn assentar(app: &Janela) {
    for _ in 0..3 {
        slint::platform::update_timers_and_animations();
        app.window().dispatch_event(WindowEvent::PointerMoved {
            position: slint::LogicalPosition::new(1.0, 1.0),
        });
    }
}

fn clique(app: &Janela, x: f32, y: f32) {
    let position = slint::LogicalPosition::new(x, y);
    let button = PointerEventButton::Left;
    app.window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    app.window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
    assentar(app);
}

/// Clica no ponto (o campo, se há um, ganha o foco) e digita `texto`.
fn digitar(app: &Janela, x: f32, y: f32, texto: &str) {
    clique(app, x, y);
    let text = SharedString::from(texto);
    app.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    app.window()
        .dispatch_event(WindowEvent::KeyReleased { text });
    assentar(app);
}

/// Uma linha da árvore por peça: nomes inventados, uma em cada três marcada.
fn linhas() -> ModelRc<LinhaImpUi> {
    let linhas: Vec<LinhaImpUi> = (0..30)
        .map(|i| LinhaImpUi {
            nome: format!("Peça {}", i + 1).into(),
            nivel: 0,
            tem_sugestao: true,
            marcada: i % 3 == 0,
            travada: false,
            selecionada: false,
            detalhe: "".into(),
            so_grupo: false,
        })
        .collect();
    ModelRc::new(VecModel::from(linhas))
}

/// A janela de `largura` x `altura` com a tela de importação aberta: `entrada` (0, 1 ou 2) e se o
/// "Projeto do arquiteto" aparece (`pode_ser_do_arquiteto`).
fn abrir(entrada: i32, pode_ser_do_arquiteto: bool, largura: f32, altura: f32) -> Janela {
    slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
        .expect("plataforma de teste");
    let app = Janela::new().expect("janela de teste");
    app.window().set_size(LogicalSize::new(largura, altura));
    app.show().expect("mostra");
    let ui = app.global::<ImportacaoUi>();
    ui.set_titulo("Modelo de exemplo".into());
    ui.set_resumo("30 peças sugeridas como chapa".into());
    ui.set_linhas(linhas());
    ui.set_entrar_como(entrada);
    ui.set_pode_ser_do_arquiteto(pode_ser_do_arquiteto);
    ui.set_saude_pode_confirmar(true);
    ui.set_aberta(true);
    assentar(&app);
    app
}

/// O que cada callback recebeu durante a varredura.
#[derive(Default)]
struct Anotacoes {
    confirmou: Cell<u32>,
    cancelou: Cell<u32>,
    escolhas: RefCell<BTreeSet<i32>>,
    dados_do_arquiteto: Cell<u32>,
    /// Digitação chegou ao campo "De quem veio" (o texto recebido tem `x`).
    de_quem_recebeu: Cell<bool>,
    /// Digitação chegou ao campo "Observação" (o texto recebido tem `x`).
    observacao_recebeu: Cell<bool>,
}

fn registrar(app: &Janela) -> Rc<Anotacoes> {
    let a = Rc::new(Anotacoes::default());
    let ui = app.global::<ImportacaoUi>();
    let c = a.clone();
    ui.on_confirmar(move || c.confirmou.set(c.confirmou.get() + 1));
    let c = a.clone();
    ui.on_cancelar(move || c.cancelou.set(c.cancelou.get() + 1));
    let c = a.clone();
    ui.on_escolher_como(move |i| {
        c.escolhas.borrow_mut().insert(i);
    });
    let c = a.clone();
    ui.on_mudar_dados_do_arquiteto(move |de_quem, observacao| {
        c.dados_do_arquiteto.set(c.dados_do_arquiteto.get() + 1);
        if de_quem.contains('x') {
            c.de_quem_recebeu.set(true);
        }
        if observacao.contains('x') {
            c.observacao_recebeu.set(true);
        }
    });
    a
}

/// Varre a janela inteira numa grade de 10 px. Com `digitar_tambem`, digita uma letra em cada ponto.
fn varrer(app: &Janela, largura: u32, altura: u32, digitar_tambem: bool) {
    for y in (0..altura).step_by(10) {
        for x in (0..largura).step_by(10) {
            let (x, y) = (x as f32, y as f32);
            if digitar_tambem {
                digitar(app, x, y, "x");
            } else {
                clique(app, x, y);
            }
        }
    }
}

/// Na janela mínima, com "Projeto do arquiteto" disponível: os três botões de "Entrar como" e
/// "Importar" e "Cancelar" recebem clique, e os campos recebem a digitação.
#[test]
fn projeto_do_arquiteto_na_janela_minima_deixa_botoes_e_campos_ao_alcance() {
    let app = abrir(2, true, LARGURA_MINIMA, ALTURA_MINIMA);
    let a = registrar(&app);
    varrer(&app, LARGURA_MINIMA as u32, ALTURA_MINIMA as u32, true);
    assert!(
        a.confirmou.get() > 0,
        "o botão \"Importar\" precisa ficar ao alcance do clique dentro da janela mínima"
    );
    assert!(
        a.cancelou.get() > 0,
        "o botão \"Cancelar\" precisa ficar ao alcance do clique"
    );
    assert_eq!(
        *a.escolhas.borrow(),
        BTreeSet::from([0, 1, 2]),
        "os três botões de \"Entrar como\" precisam caber e receber clique"
    );
    assert!(
        a.de_quem_recebeu.get(),
        "o campo \"De quem veio\" precisa receber a digitação"
    );
    assert!(
        a.observacao_recebeu.get(),
        "o campo \"Observação\" precisa receber a digitação"
    );
}

/// Com "Decoração", os campos do arquiteto não existem: a digitação não chega aos callbacks.
#[test]
fn decoracao_na_janela_minima_nao_mostra_os_campos_do_arquiteto() {
    let app = abrir(0, true, LARGURA_MINIMA, ALTURA_MINIMA);
    let a = registrar(&app);
    varrer(&app, LARGURA_MINIMA as u32, ALTURA_MINIMA as u32, true);
    assert!(
        a.confirmou.get() > 0,
        "\"Importar\" precisa ficar ao alcance"
    );
    assert_eq!(
        *a.escolhas.borrow(),
        BTreeSet::from([0, 1, 2]),
        "o botão do projeto do arquiteto aparece em \"Decoração\" quando a tela deixa"
    );
    assert_eq!(
        a.dados_do_arquiteto.get(),
        0,
        "em \"Decoração\" não há campo do arquiteto para digitar"
    );
}

/// Numa tela de troca (`pode_ser_do_arquiteto = false`), a varredura nunca escolhe o "Projeto do arquiteto".
#[test]
fn troca_nunca_escolhe_o_projeto_do_arquiteto() {
    let app = abrir(0, false, LARGURA_MINIMA, ALTURA_MINIMA);
    let a = registrar(&app);
    varrer(&app, LARGURA_MINIMA as u32, ALTURA_MINIMA as u32, false);
    let escolhas = a.escolhas.borrow();
    assert!(
        escolhas.contains(&0) && escolhas.contains(&1),
        "a varredura pega os dois botões"
    );
    assert!(
        !escolhas.contains(&2),
        "na troca, \"Projeto do arquiteto\" não pode ser escolhido"
    );
}

/// Digitar mais que o limite no campo: o campo fica com 200 letras e a linha de erro diz o corte. Usa o mesmo
/// caminho do programa (`mudar_dados_do_arquiteto_na_janela`) com o que a janela põe no campo.
#[test]
fn texto_acima_do_limite_no_campo_fica_cortado_e_avisa_na_linha_de_erro() {
    let app = abrir(2, true, LARGURA_MINIMA, ALTURA_MINIMA);
    let _a = registrar(&app);
    let ui = app.global::<ImportacaoUi>();
    ui.set_arquiteto_de_quem("b".repeat(250).into());
    let de_quem = ui.get_arquiteto_de_quem().to_string();
    let observacao = ui.get_arquiteto_observacao().to_string();
    assert!(crate::importacao_ui::mudar_dados_do_arquiteto_na_janela(
        &app,
        None,
        &de_quem,
        &observacao
    ));
    assert_eq!(ui.get_arquiteto_de_quem().chars().count(), 200);
    assert_eq!(ui.get_erro().as_str(), MENSAGEM_DE_CORTE_DO_ARQUITETO);
}
