//! Testes da tela do encaixe (B2a2-b/e): a janela mínima (1280 x 620) com o `PainelDaDecoracao` e as globais
//! `EncaixeUi` e `DecoracaoUi`, uma sessão de verdade com um modelo do arquiteto inventado (um cubo de 300 mm
//! em OBJ), e provas de fonte da ligação com o teclado, o mouse e a sincronização em `main.rs`.
//!
//! Os testes de janela varrem a faixa da bandeja (x a partir de 960) numa grade: de 10 px quando digitam, de 20 px
//! quando só clicam. Cada callback anota o nome do que recebeu, então "ao alcance do clique" é "algum ponto dispara".

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use editor::{DadosDaRemessa, Modificadores, Sessao, TipoProjecao, VistaPronta};
use importador::recursos::SemRecursos;
use modelo::{Id, Remessa};
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalSize, ModelRc, SharedString, VecModel};
use vista3d::exportacao::png::{FormatoPng, codificar_png, textos_padrao};

use crate::encaixe_ui::{SOBRA_ALTA, confirmar_pela_tela, espelhar, ja_encaixada_da};
use crate::{CampoUi, DecoracaoUi, Digitacao, EncaixeUi, Janela};

const LARGURA: f32 = 1280.0;
const ALTURA: f32 = 620.0;
/// A bandeja direita começa em x = 960 na janela de 1280: a varredura só passa por ela.
const X_DA_BANDEJA: u32 = 960;
/// A barra de baixo da janela: os botões do encaixe têm de caber acima dela.
const BARRA_DE_BAIXO_Y: f32 = 571.0;

thread_local! {
    /// A coordenada y do último clique de teste (pixels lógicos).
    static Y_ATUAL: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
    /// Os botões do encaixe que dispararam, com o y do clique que os disparou.
    static Y_DOS_BOTOES: RefCell<Vec<(&'static str, f32)>> = const { RefCell::new(Vec::new()) };
}

fn anotar_y(nome: &'static str) {
    Y_DOS_BOTOES.with(|v| v.borrow_mut().push((nome, Y_ATUAL.with(|y| y.get()))));
}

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

/// A janela principal de 1280 x 620, com a plataforma de teste da thread.
fn janela() -> Janela {
    slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
        .expect("plataforma de teste");
    let app = Janela::new().expect("janela de teste");
    app.window().set_size(LogicalSize::new(LARGURA, ALTURA));
    app.show().expect("mostra");
    assentar(&app);
    app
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

/// Um clique esquerdo no ponto (pixels lógicos).
fn clique(app: &Janela, x: f32, y: f32) {
    Y_ATUAL.with(|atual| atual.set(y));
    let position = slint::LogicalPosition::new(x, y);
    let button = PointerEventButton::Left;
    app.window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    app.window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
    assentar(app);
}

/// Uma tecla (o texto da tecla: "\n" é o Enter).
fn tecla(app: &Janela, texto: &str) {
    let text = SharedString::from(texto);
    app.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    app.window()
        .dispatch_event(WindowEvent::KeyReleased { text });
    assentar(app);
}

/// Varre a faixa da bandeja: de 10 px quando digita (o campo é pequeno), de 20 px quando só clica.
/// Com `digitar`, digita o texto depois de cada clique.
fn varrer(app: &Janela, digitar: Option<&str>) {
    let passo = if digitar.is_some() { 10 } else { 20 };
    for y in (0..ALTURA as u32).step_by(passo) {
        for x in (X_DA_BANDEJA..LARGURA as u32).step_by(passo) {
            clique(app, x as f32, y as f32);
            if let Some(texto) = digitar {
                for c in texto.chars() {
                    tecla(app, &c.to_string());
                }
            }
        }
    }
}

/// O que a janela mostra: os textos e as chaves do encaixe. Os padrões são o estado de nada selecionado.
#[derive(Default, Clone, Copy)]
struct Quadro {
    referencia: bool,
    encaixando: bool,
    ja_encaixada: bool,
    passo: &'static str,
    pode_girar: bool,
    giro: &'static str,
    pode_confirmar: bool,
    confirmar: &'static str,
    aviso: &'static str,
    medidas: &'static str,
    base: &'static str,
    pode_voltar: bool,
    parado: bool,
    /// Sem decoração selecionada na bandeja: o painel aparece só pelo encaixe.
    sem_decoracao: bool,
    /// A referência está travada na obra (o painel mostra Destravar e esconde X, Y, altura e giro).
    travada: bool,
    /// O quadro de "Tirar da obra" está aberto.
    confirmando_tirar: bool,
    /// O nome do arquivo do modelo do arquiteto (o quadro de tirar usa).
    nome: &'static str,
    /// O id da remessa selecionada (o quadro de tirar guarda o dele ao abrir).
    remessa_id: &'static str,
}

impl Quadro {
    /// Põe o quadro na janela. Com `sem_decoracao` falso, a decoração fica ativa, como com uma selecionada.
    fn aplicar(self, app: &Janela) {
        let decoracao = app.global::<DecoracaoUi>();
        decoracao.set_ativa(!self.sem_decoracao);
        let ui = app.global::<EncaixeUi>();
        ui.set_referencia(self.referencia);
        ui.set_encaixando(self.encaixando);
        ui.set_ja_encaixada(self.ja_encaixada);
        ui.set_passo_texto(self.passo.into());
        ui.set_medidas_texto(self.medidas.into());
        ui.set_base_texto(self.base.into());
        ui.set_pode_girar(self.pode_girar);
        ui.set_giro(self.giro.into());
        ui.set_pode_confirmar(self.pode_confirmar);
        ui.set_confirmar_texto(self.confirmar.into());
        ui.set_aviso_texto(self.aviso.into());
        ui.set_pode_voltar(self.pode_voltar);
        ui.set_parado(self.parado);
        ui.set_travada(self.travada);
        ui.set_confirmando_tirar(self.confirmando_tirar);
        ui.set_nome(self.nome.into());
        ui.set_remessa_id(self.remessa_id.into());
        ui.set_versao(ui.get_versao().wrapping_add(1));
        assentar(app);
    }
}

thread_local! {
    /// O texto do campo Giro no instante em que o Confirmar disparou.
    static GIRO_NO_CONFIRMAR: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Os callbacks que dispararam, pelo nome. Cada um anota o nome e não muda nada; os botões do encaixe anotam também
/// o y do clique.
fn registrar(app: &Janela) -> Rc<RefCell<Vec<&'static str>>> {
    let log = Rc::new(RefCell::new(Vec::new()));
    let ui = app.global::<EncaixeUi>();
    {
        let log = log.clone();
        ui.on_comecar(move || log.borrow_mut().push("comecar"));
    }
    {
        let log = log.clone();
        ui.on_aplicar_giro(move |_: SharedString| log.borrow_mut().push("aplicar-giro"));
    }
    {
        let log = log.clone();
        ui.on_voltar(move || {
            log.borrow_mut().push("voltar");
            anotar_y("voltar");
        });
    }
    {
        let log = log.clone();
        let janela = app.as_weak();
        ui.on_confirmar(move || {
            log.borrow_mut().push("confirmar");
            anotar_y("confirmar");
            if let Some(app) = janela.upgrade() {
                let digitado = app.global::<EncaixeUi>().get_giro_digitado().to_string();
                GIRO_NO_CONFIRMAR.with(|g| *g.borrow_mut() = digitado);
            }
        });
    }
    {
        let log = log.clone();
        ui.on_cancelar(move || {
            log.borrow_mut().push("cancelar");
            anotar_y("cancelar");
        });
    }
    {
        let log = log.clone();
        ui.on_continuar(move || log.borrow_mut().push("continuar"));
    }
    {
        let log = log.clone();
        ui.on_travar(move || log.borrow_mut().push("travar"));
    }
    {
        let log = log.clone();
        ui.on_travar_pendente(move || log.borrow_mut().push("travar-pendente"));
    }
    {
        let log = log.clone();
        ui.on_destravar(move || log.borrow_mut().push("destravar"));
    }
    {
        let log = log.clone();
        ui.on_tirar_desenho(move |_: SharedString| log.borrow_mut().push("tirar-desenho"));
    }
    {
        let log = log.clone();
        ui.on_tirar_tudo(move |_: SharedString| log.borrow_mut().push("tirar-tudo"));
    }
    let decoracao = app.global::<DecoracaoUi>();
    {
        let log = log.clone();
        decoracao.on_aplicar(move |_, _: SharedString| log.borrow_mut().push("aplicar"));
    }
    {
        let log = log.clone();
        decoracao.on_guardar_na_biblioteca(move || log.borrow_mut().push("guardar"));
    }
    log
}

/// Sem referência selecionada, o encaixe não aparece, e "Guardar na biblioteca da empresa" está na bandeja.
#[test]
fn sem_referencia_nada_do_encaixe_aparece_e_guardar_esta_la() {
    let app = janela();
    let log = registrar(&app);
    Quadro::default().aplicar(&app);
    varrer(&app, None);
    let log = log.borrow();
    assert!(
        !log.contains(&"comecar"),
        "sem referência, não há botão de encaixar"
    );
    assert!(
        log.contains(&"guardar"),
        "a bandeja de uma decoração comum tem Guardar na biblioteca"
    );
}

/// Com a referência selecionada, o botão "Encaixar na obra" chama `comecar`, e Guardar não está lá.
#[test]
fn com_referencia_o_botao_chama_comecar_e_guardar_nao_esta_la() {
    let app = janela();
    let log = registrar(&app);
    Quadro {
        referencia: true,
        ..Quadro::default()
    }
    .aplicar(&app);
    varrer(&app, None);
    let log = log.borrow();
    assert!(
        log.contains(&"comecar"),
        "o botão precisa estar ao alcance do clique"
    );
    assert!(
        !log.contains(&"guardar"),
        "o modelo do arquiteto não entra na biblioteca da empresa"
    );
}

/// Em Pronto, com o campo Giro, as duas frases, a base e os dois avisos, e com um objeto selecionado na bandeja,
/// os botões Confirmar, Voltar e Cancelar respondem e ficam acima da barra de baixo. A digitação não chega aos campos
/// X e Y, que somem com o encaixe.
#[test]
fn em_pronto_com_aviso_confirmar_voltar_e_cancelar_estao_ao_alcance() {
    let app = janela();
    let log = registrar(&app);
    selecao_de_teste(&app);
    quadro_pronto().aplicar(&app);
    varrer(&app, Some("x\n"));
    let log = log.borrow();
    for nome in ["confirmar", "voltar", "cancelar"] {
        assert!(
            log.contains(&nome),
            "{nome} precisa estar ao alcance do clique"
        );
    }
    let ys = Y_DOS_BOTOES.with(|v| v.borrow().clone());
    assert!(
        ys.iter().all(|(_, y)| *y < BARRA_DE_BAIXO_Y),
        "os botões precisam caber acima da barra de baixo (y < {BARRA_DE_BAIXO_Y}): {ys:?}"
    );
    assert!(
        !log.contains(&"aplicar"),
        "com o encaixe, X e Y somem: a digitação não chega à decoração"
    );
    assert!(
        !log.contains(&"guardar"),
        "com o encaixe, Guardar na biblioteca some"
    );
}

/// Na arquitetura (modo 1), o guia do encaixe toma o lugar do painel de obra: em Pronto, com o aviso, Confirmar,
/// Voltar e Cancelar respondem e ficam acima da barra de baixo, na janela de 1280 x 620.
#[test]
fn na_arquitetura_o_guia_do_encaixe_aparece_com_os_botoes_ao_alcance() {
    let app = janela();
    app.set_modo_trabalho(1);
    assentar(&app);
    let log = registrar(&app);
    selecao_de_teste(&app);
    quadro_pronto().aplicar(&app);
    varrer(&app, Some("x\n"));
    let log = log.borrow();
    for nome in ["confirmar", "voltar", "cancelar"] {
        assert!(
            log.contains(&nome),
            "{nome} precisa estar ao alcance do clique na arquitetura"
        );
    }
    let ys = Y_DOS_BOTOES.with(|v| v.borrow().clone());
    assert!(
        ys.iter().all(|(_, y)| *y < BARRA_DE_BAIXO_Y),
        "os botões precisam caber acima da barra de baixo (y < {BARRA_DE_BAIXO_Y}): {ys:?}"
    );
    assert!(
        !log.contains(&"aplicar"),
        "com o encaixe, X e Y somem: a digitação não chega à decoração"
    );
    assert!(
        !log.contains(&"guardar"),
        "com o encaixe, Guardar na biblioteca some"
    );
}

/// No passo 3, o campo Giro com Enter chama `aplicar-giro`.
#[test]
fn o_campo_giro_com_enter_chama_aplicar_giro() {
    let app = janela();
    let log = registrar(&app);
    Quadro {
        referencia: true,
        encaixando: true,
        passo: "3 de 4. Clique em outro canto do modelo, o mais longe que puder. Se já sabe o giro, digite abaixo.",
        giro: "0",
        pode_girar: true,
        pode_voltar: true,
        ..Quadro::default()
    }
    .aplicar(&app);
    varrer(&app, Some("9\n"));
    assert!(
        log.borrow().contains(&"aplicar-giro"),
        "o Enter no campo Giro precisa chamar aplicar-giro"
    );
}

/// Com a ferramenta fora de Encaixar (a câmera), o botão Continuar aparece e chama `continuar`.
#[test]
fn com_a_ferramenta_parada_o_continuar_chama_continuar() {
    let app = janela();
    let log = registrar(&app);
    Quadro {
        referencia: true,
        encaixando: true,
        passo: "Escolha \"Continuar\" para voltar aos cliques. 2 de 4. Clique no lugar desse canto na obra.",
        parado: true,
        pode_voltar: true,
        ..Quadro::default()
    }
    .aplicar(&app);
    varrer(&app, None);
    assert!(
        log.borrow().contains(&"continuar"),
        "o botão Continuar precisa estar ao alcance do clique"
    );
}

/// Fora do encaixe, com a referência já encaixada, o botão diz "Encaixar de novo" e chama `comecar`.
#[test]
fn fora_do_encaixe_ja_encaixada_o_botao_diz_encaixar_de_novo() {
    let app = janela();
    let log = registrar(&app);
    Quadro {
        referencia: true,
        ja_encaixada: true,
        ..Quadro::default()
    }
    .aplicar(&app);
    assert!(
        app.global::<EncaixeUi>().get_ja_encaixada(),
        "o painel sabe que a referência está encaixada"
    );
    varrer(&app, None);
    assert!(
        log.borrow().contains(&"comecar"),
        "Encaixar de novo chama comecar"
    );
}

/// Sem decoração selecionada na bandeja, o encaixe em curso continua com o painel: o Cancelar responde.
#[test]
fn sem_selecao_com_encaixe_o_cancelar_responde() {
    let app = janela();
    let log = registrar(&app);
    Quadro {
        referencia: true,
        encaixando: true,
        passo: "2 de 4. Clique no lugar desse canto na obra.",
        pode_voltar: true,
        sem_decoracao: true,
        ..Quadro::default()
    }
    .aplicar(&app);
    assert!(
        !app.global::<DecoracaoUi>().get_ativa(),
        "a seleção está vazia"
    );
    varrer(&app, None);
    assert!(
        log.borrow().contains(&"cancelar"),
        "o Cancelar precisa responder com a seleção vazia"
    );
}

/// Uma sessão de verdade: a referência do arquiteto (um cubo inventado de 300 mm) e os cliques do encaixe.
/// O painel acompanha cada passo, o Esc com pontos volta um passo, e a confirmação com 10 mm grava e trava.
#[test]
fn a_sessao_e_o_painel_acompanham_os_passos_e_os_10_mm_gravam() {
    let (mut s, remessa) = sessao_com_referencia();
    let app = janela();
    s.comecar_a_encaixar(remessa).expect("começa");
    espelhar(&app, &s);
    let ui = app.global::<EncaixeUi>();
    assert_eq!(
        ui.get_passo_texto().as_str(),
        "1 de 4. Clique num canto do modelo do arquiteto."
    );
    assert!(ui.get_encaixando());

    clicar_no(&mut s, A_NO_ARQUIVO);
    espelhar(&app, &s);
    assert_eq!(
        ui.get_passo_texto().as_str(),
        "2 de 4. Clique no lugar desse canto na obra. O modelo do arquiteto fica escondido neste passo."
    );
    clicar_no(&mut s, [600.0, 0.0, 0.0]);
    espelhar(&app, &s);
    assert_eq!(
        ui.get_passo_texto().as_str(),
        "3 de 4. Clique em outro canto do modelo, o mais longe que puder. Se já sabe o giro, digite abaixo."
    );
    assert!(ui.get_pode_girar(), "no passo 3 o campo Giro aparece");
    clicar_no(&mut s, B_NO_ARQUIVO);
    espelhar(&app, &s);
    assert_eq!(
        ui.get_passo_texto().as_str(),
        "4 de 4. Clique no lugar desse segundo canto na obra. O modelo do arquiteto fica escondido neste passo."
    );
    clicar_no(&mut s, OBRA_B_COM_10_MM);
    espelhar(&app, &s);
    assert_eq!(
        ui.get_passo_texto().as_str(),
        "Confira o contorno azul. Se está certo, confirme."
    );
    assert!(ui.get_pode_confirmar());
    assert_eq!(
        ui.get_confirmar_texto().as_str(),
        "Confirmar com 10,0 mm de diferença"
    );
    assert_eq!(ui.get_aviso_texto().as_str(), SOBRA_ALTA);
    assert_eq!(
        ui.get_medidas_texto().as_str(),
        "Entre os dois pontos: 300,0 mm no modelo e 310,0 mm na obra."
    );

    // Esc com pontos (o caminho do teclado): volta ao passo 4 e o painel acompanha.
    s.tecla_esc();
    espelhar(&app, &s);
    assert_eq!(
        ui.get_passo_texto().as_str(),
        "4 de 4. Clique no lugar desse segundo canto na obra. O modelo do arquiteto fica escondido neste passo."
    );
    assert!(!ui.get_pode_confirmar());

    clicar_no(&mut s, OBRA_B_COM_10_MM);
    espelhar(&app, &s);
    assert!(
        s.confirmar_encaixe(false).is_err(),
        "com 10 mm de sobra, sem confirmar, a sessão não grava"
    );
    let antes = s.projeto().remessas().obter(remessa).expect("remessa");
    assert!(
        !ja_encaixada_da(antes),
        "antes de confirmar, não está encaixada"
    );
    s.confirmar_encaixe(true)
        .expect("confirmar com 10 mm grava");
    let r = s.projeto().remessas().obter(remessa).expect("remessa");
    assert!(r.travada, "o encaixe trava a malha");
    assert!(r.encaixe.is_some(), "o encaixe fica gravado");
    assert!(
        ja_encaixada_da(r),
        "gravado, a referência aparece como encaixada"
    );
    espelhar(&app, &s);
    assert!(
        !ui.get_encaixando(),
        "depois de confirmar, o painel sai do encaixe"
    );
}

/// O quadro Pronto cheio: o campo Giro, as duas frases, a base, os dois avisos e os três botões.
fn quadro_pronto() -> Quadro {
    Quadro {
        referencia: true,
        encaixando: true,
        ja_encaixada: true,
        passo: "Confira o contorno azul. Se está certo, confirme.",
        pode_girar: true,
        giro: "37,13",
        medidas: "Entre os dois pontos: 3.600,0 mm no modelo e 3.590,0 mm na obra. O segundo ponto ficou 100,0 mm mais alto na obra que no modelo.",
        base: "A base do modelo fica 150,0 mm acima do piso.",
        confirmar: "Confirmar com 100,5 mm de diferença",
        aviso: "Os pontos não batem. Confira os cliques ou confirme assim mesmo. Encaixar de novo muda as diferenças de posição da conferência.",
        pode_confirmar: true,
        pode_voltar: true,
        ..Quadro::default()
    }
}

/// Uma seleção como a de um objeto: o título, o tipo e os campos preenchidos (a bandeja mostra o objeto).
fn selecao_de_teste(app: &Janela) {
    app.set_sel_tipo(1);
    app.set_sel_titulo("Armário de teste, com um nome longo".into());
    app.set_sel_campos(ModelRc::new(VecModel::from(vec![
        CampoUi {
            rotulo: "Largura".into(),
            valor: "600".into(),
        },
        CampoUi {
            rotulo: "Altura".into(),
            valor: "720".into(),
        },
    ])));
}

/// Grava três telas do painel em /tmp (fora, passo 1 e Pronto cheio, com uma seleção de objeto). Não roda por
/// padrão: é para ver a tela. Rode com `cargo test -p app --locked --bins captura -- --ignored`.
#[test]
#[ignore = "captura para ver a tela: grava /tmp/encaixe-*.png; rode com --ignored"]
fn captura_a_bandeja_do_encaixe() {
    let app = janela();
    Quadro {
        referencia: true,
        ..Quadro::default()
    }
    .aplicar(&app);
    gravar_tela(&app, "encaixe-fora.png");

    Quadro {
        referencia: true,
        encaixando: true,
        passo: "1 de 4. Clique num canto do modelo do arquiteto.",
        ..Quadro::default()
    }
    .aplicar(&app);
    gravar_tela(&app, "encaixe-passo1.png");

    selecao_de_teste(&app);
    quadro_pronto().aplicar(&app);
    gravar_tela(&app, "encaixe-pronto-aviso.png");
}

/// Grava a tela da arquitetura com o guia do encaixe em Pronto, na janela mínima, em /tmp. Não roda por padrão.
/// Rode com `cargo test -p app --locked --bins captura_a_arquitetura_do_encaixe -- --ignored`.
#[test]
#[ignore = "captura para ver a tela: grava /tmp/encaixe-arquitetura-1280x620.png; rode com --ignored"]
fn captura_a_arquitetura_do_encaixe() {
    let app = janela();
    app.set_modo_trabalho(1);
    assentar(&app);
    selecao_de_teste(&app);
    quadro_pronto().aplicar(&app);
    gravar_tela(&app, "encaixe-arquitetura-1280x620.png");
}

/// Grava a foto da janela em /tmp, como PNG.
fn gravar_tela(app: &Janela, nome: &str) {
    for _ in 0..3 {
        assentar(app);
        let _ = app.window().take_snapshot();
    }
    let foto = app.window().take_snapshot().expect("foto da janela");
    let rgb: Vec<u8> = foto
        .as_slice()
        .iter()
        .flat_map(|p| [p.r, p.g, p.b])
        .collect();
    let png = codificar_png(
        foto.width(),
        foto.height(),
        &rgb,
        FormatoPng::Rgb8Srgb,
        &textos_padrao(),
    )
    .expect("codificar o PNG");
    std::fs::write(Path::new("/tmp").join(nome), png).expect("gravar o PNG");
}

// ---- A sessão de verdade ----

/// Um cubo de 300 mm em OBJ, com a origem no canto de baixo (inventado).
const CUBO: &str = "o Cubo\n\
    v 0 0 0\nv 300 0 0\nv 300 300 0\nv 0 300 0\n\
    v 0 0 300\nv 300 0 300\nv 300 300 300\nv 0 300 300\n\
    f 1 2 3 4\nf 5 8 7 6\nf 1 5 6 2\nf 2 6 7 3\nf 3 7 8 4\nf 4 8 5 1\n";

/// Os dois cantos do topo do cubo que servem de pontos do modelo.
const A_NO_ARQUIVO: [f64; 3] = [0.0, 0.0, 300.0];
const B_NO_ARQUIVO: [f64; 3] = [300.0, 0.0, 300.0];
/// Na obra: o canto B 10 mm mais longe que a conta do modelo (A na obra fica em 600 mm; AB no modelo, 300 mm).
const OBRA_B_COM_10_MM: [f64; 3] = [910.0, 0.0, 0.0];

fn dados() -> DadosDaRemessa {
    DadosDaRemessa {
        data: "2026-12-31".into(),
        de_quem: "Escritório Exemplo".into(),
        observacao: String::new(),
    }
}

/// Importa o cubo como remessa do arquiteto, com a vista de cima e a câmera ortogonal.
fn sessao_com_referencia() -> (Sessao, Id<Remessa>) {
    let mut s = Sessao::nova();
    s.definir_viewport(1200.0, 800.0);
    s.definir_projecao(TipoProjecao::Paralela);
    s.definir_vista(VistaPronta::Topo);
    let imp = s
        .preparar_importacao(CUBO.as_bytes(), "arquiteto.obj", &SemRecursos)
        .expect("preparar");
    let feito = s
        .confirmar_importacao_do_arquiteto(&imp, &dados())
        .expect("importar do arquiteto");
    (s, feito.remessa.expect("remessa criada"))
}

/// Pixel de um ponto da obra (mm, Z para cima) na vista da sessão.
fn pixel(s: &mut Sessao, p: [f64; 3]) -> (f64, f64) {
    let (w, h) = s.viewport();
    let (x, y, _) = s
        .camera_vista()
        .projetar(p, w, h)
        .expect("ponto visível na câmera");
    (x, y)
}

/// Um clique com a ferramenta de encaixe no ponto (mm).
fn clicar_no(s: &mut Sessao, p: [f64; 3]) {
    let (x, y) = pixel(s, p);
    s.fita_mover(x, y);
    s.clicar_em(0, x, y, Modificadores::default());
}

/// O corpo de uma função do código, do `fn` até a função seguinte.
fn corpo_de<'a>(codigo: &'a str, assinatura: &str) -> &'a str {
    let inicio = codigo
        .find(assinatura)
        .unwrap_or_else(|| panic!("{assinatura} não existe"));
    let resto = &codigo[inicio..];
    let fim = resto[1..].find("\nfn ").map_or(resto.len(), |i| i + 1);
    &resto[..fim]
}

/// Prova de fonte: `main.rs` deixa a ferramenta Encaixar pela fita (o movimento do ponteiro chega à sessão) e protege
/// a vista do Delete (a fita passa a valer para o encaixe, então o Delete não apaga objeto).
#[test]
fn com_o_encaixe_o_delete_da_vista_nao_apaga_objeto() {
    let codigo = include_str!("main.rs");
    assert!(
        codigo.contains("Ferramenta::FitaMetrica | Ferramenta::Encaixar"),
        "fita_ativa precisa valer para a ferramenta Encaixar"
    );
}

#[test]
fn o_ponteiro_com_o_encaixe_chega_a_sessao() {
    let codigo = include_str!("main.rs");
    assert!(
        codigo.contains("|| e.projeto.sessao.ferramenta() == Ferramenta::Encaixar"),
        "ao_mover_o_ponteiro precisa aceitar a ferramenta Encaixar"
    );
}

/// Prova de fonte (item 1): o espelho do encaixe roda na sincronização, e não dentro de `sincronizar_bandejas`
/// (que sai cedo quando a cena e a seleção não mudam, e um clique do encaixe não muda nenhuma das duas).
#[test]
fn o_espelho_do_encaixe_roda_na_sincronizacao_e_nao_nas_bandejas() {
    let main = include_str!("main.rs");
    assert!(
        corpo_de(main, "fn sincronizar(").contains("encaixe_ui::espelhar_com_quarentena("),
        "sincronizar chama o espelho do encaixe"
    );
    assert!(
        !corpo_de(main, "fn sincronizar_bandejas(").contains("encaixe_ui::"),
        "sincronizar_bandejas não chama o espelho do encaixe"
    );
    assert!(
        !include_str!("decoracao_ui.rs").contains("encaixe_ui::espelhar"),
        "decoracao_ui não chama o espelho do encaixe"
    );
}

/// Prova de fonte (A1): com o encaixe em curso no modo Arquitetura, o guia toma o lugar do painel de obra.
#[test]
fn o_guia_do_encaixe_toma_o_lugar_do_painel_de_obra() {
    let principal = include_str!("../ui/principal.slint");
    assert!(
        principal.contains(
            "root.modo-trabalho == 1 && !root.modo-prancha && !root.painel-do-arquiteto && !EncaixeUi.encaixando: PainelDeObra {"
        ),
        "o painel de obra sai com o encaixe em curso"
    );
    assert!(
        principal.contains(
            "root.modo-trabalho == 1 && !root.modo-prancha && EncaixeUi.encaixando: GuiaDoEncaixeNaObra {"
        ),
        "o guia entra com o encaixe em curso"
    );
    let encaixe = include_str!("../ui/encaixe.slint");
    assert!(
        encaixe.contains("export component GuiaDoEncaixeNaObra inherits Rectangle"),
        "o guia existe em encaixe.slint"
    );
}

/// Prova de fonte (A2): dentro da edição de um móvel ou de um objeto livre, a remessa do painel não vale, e a
/// regra da seleção segue.
#[test]
fn a_remessa_do_painel_nao_vale_dentro_da_edicao_de_um_movel_ou_livre() {
    let remessa = corpo_de(include_str!("encaixe_ui.rs"), "fn remessa_da_selecao(");
    assert!(
        remessa
            .contains(".filter(|_| s.editando_livre().is_none() && s.edicao_do_movel().is_none())"),
        "a remessa do painel só vale fora da edição do móvel e do objeto livre"
    );
}

/// Prova de fonte (A3b): os dez botões que mudam a sessão devolvem o teclado à vista; só o giro não.
#[test]
fn os_botoes_do_encaixe_devolvem_o_teclado_menos_o_giro() {
    let ligar = corpo_de(include_str!("encaixe_ui.rs"), "pub fn ligar(");
    let mut conferidos = 0;
    for trecho in ligar.split("ui.on_").skip(1) {
        let nome = trecho.split('(').next().unwrap_or_default();
        let devolve = trecho.contains("com_foco(&ctx");
        assert_eq!(devolve, !matches!(nome, "aplicar_giro"), "{nome}");
        conferidos += 1;
    }
    assert_eq!(conferidos, 11, "os onze botões do encaixe em ligar");
}

/// Prova de fonte (A5): sem desenho, o quadro de tirar diz só o que sai.
#[test]
fn o_quadro_de_tirar_sem_desenho_diz_so_o_que_sai() {
    let encaixe = include_str!("../ui/encaixe.slint");
    assert!(
        encaixe.contains(
            "EncaixeUi.sem-desenho ? \"Saem as marcas e as justificativas. Ctrl+Z desfaz.\" : \"Só o desenho:"
        ),
        "o texto sem desenho está no quadro de tirar"
    );
}

/// Prova de fonte (item 4): a tecla R não gira a decoração com o encaixe em curso.
#[test]
fn o_r_nao_gira_com_o_encaixe_em_curso() {
    let main = include_str!("main.rs");
    let inicio = main
        .find("eh(&[\"r\", \"R\"])")
        .expect("o R existe no teclado");
    let trecho = main.get(inicio..inicio + 120).expect("o trecho do R");
    assert!(
        trecho.contains("encaixando().is_none()"),
        "o R precisa parar com o encaixe em curso: {trecho}"
    );
}

/// Prova de fonte (item 3): começar o encaixe leva para a vista 3D quando ela não está na tela.
#[test]
fn comecar_leva_para_a_vista_3d() {
    let codigo = include_str!("encaixe_ui.rs");
    assert!(
        codigo.contains("!crate::corte_3d::vista_3d_na_tela(e)")
            && codigo.contains("crate::trocar_de_aba(app, e, editor::Aba::Vista3d)"),
        "comecar troca para a vista 3D, e só com sucesso"
    );
}

/// Prova de fonte (item 2): o painel da decoração aparece também com a seleção vazia, quando o encaixe está em curso.
#[test]
fn o_painel_aparece_sem_selecao_com_encaixe() {
    assert!(
        include_str!("../ui/principal.slint")
            .contains("if DecoracaoUi.ativa || EncaixeUi.encaixando: PainelDaDecoracao"),
        "a condição do painel precisa aceitar o encaixe em curso"
    );
}

/// Giro digitado sem Enter: o texto chega ao Confirmar (o primeiro clique aplica o giro, sem gravar).
#[test]
fn o_giro_digitado_sem_enter_chega_ao_confirmar() {
    let app = janela();
    let _log = registrar(&app);
    quadro_pronto().aplicar(&app);
    clique(&app, 1100.0, 292.0);
    // O clique põe o cursor no início do campo: Delete (\u{7f}) apaga o "37,13" que já estava.
    for _ in 0..8 {
        tecla(&app, "\u{7f}");
    }
    for letra in "270".chars() {
        tecla(&app, &letra.to_string());
    }
    clique(&app, 1100.0, 491.0);
    assert_eq!(GIRO_NO_CONFIRMAR.with(|g| g.borrow().clone()), "270");
}

/// Com o giro digitado pendente, o Confirmar só aplica o giro: não grava, e a remessa segue destravada.
#[test]
fn o_giro_digitado_pendente_nao_grava() {
    let (mut s, remessa) = sessao_com_referencia();
    s.comecar_a_encaixar(remessa).expect("começa");
    clicar_no(&mut s, A_NO_ARQUIVO);
    clicar_no(&mut s, [600.0, 0.0, 0.0]);
    clicar_no(&mut s, B_NO_ARQUIVO);
    clicar_no(&mut s, OBRA_B_COM_10_MM);
    assert_eq!(
        confirmar_pela_tela(&mut s, "270"),
        Ok(false),
        "o giro digitado só se aplica"
    );
    let r = s.projeto().remessas().obter(remessa).expect("remessa");
    assert!(!r.travada, "sem gravar, a remessa não trava");
    assert!(
        s.mensagem()
            .contains("Giro aplicado. Confira o contorno azul e confirme."),
        "a barra avisa que o giro foi aplicado"
    );
    // O segundo clique, com o giro já aplicado no campo, grava.
    assert_eq!(confirmar_pela_tela(&mut s, "270"), Ok(true));
    let r = s.projeto().remessas().obter(remessa).expect("remessa");
    assert!(r.travada && r.encaixe.is_some(), "o segundo clique grava");
}

/// Travada: os botões Encaixar de novo e Destravar estão ao alcance; digitar não chega a aplicar nada
/// (X, Y, altura e giro somem) e Travar aqui não aparece.
#[test]
fn travada_mostra_os_botoes_e_digitar_nao_chega_a_aplicar() {
    let app = janela();
    let log = registrar(&app);
    Quadro {
        referencia: true,
        ja_encaixada: true,
        travada: true,
        nome: "Arquiteto",
        ..Quadro::default()
    }
    .aplicar(&app);
    varrer(&app, Some("9\n"));
    let chamados = log.borrow();
    assert!(chamados.contains(&"destravar"), "Destravar ao alcance");
    assert!(chamados.contains(&"comecar"), "Encaixar de novo ao alcance");
    assert!(
        !chamados.contains(&"travar"),
        "travada não oferece Travar aqui"
    );
    assert!(
        !chamados.contains(&"aplicar") && !chamados.contains(&"aplicar-giro"),
        "digitar, em travada, não chega a aplicar: {chamados:?}"
    );
}

/// O quadro de tirar, aberto sobre uma remessa travada (a tela dos três botões).
fn quadro_de_tirar() -> Quadro {
    Quadro {
        referencia: true,
        ja_encaixada: true,
        travada: true,
        confirmando_tirar: true,
        nome: "Arquiteto",
        ..Quadro::default()
    }
}

/// Cada botão do quadro, reaberto: "Só o desenho" chama só o seu callback. As coordenadas são as do quadro na janela
/// 1280 x 620 (a captura /tmp/trava-tirar.png).
#[test]
fn so_o_desenho_chama_so_o_seu_callback() {
    let app = janela();
    let log = registrar(&app);
    quadro_de_tirar().aplicar(&app);
    clique(&app, 1045.0, 420.0);
    assert_eq!(*log.borrow(), vec!["tirar-desenho"]);
    assert!(
        !app.global::<EncaixeUi>().get_confirmando_tirar(),
        "o quadro fecha"
    );
}

#[test]
fn tudo_chama_so_o_seu_callback() {
    let app = janela();
    let log = registrar(&app);
    quadro_de_tirar().aplicar(&app);
    clique(&app, 1140.0, 420.0);
    assert_eq!(*log.borrow(), vec!["tirar-tudo"]);
    assert!(
        !app.global::<EncaixeUi>().get_confirmando_tirar(),
        "o quadro fecha"
    );
}

#[test]
fn cancelar_do_quadro_nao_chama_nenhum_callback() {
    let app = janela();
    let log = registrar(&app);
    quadro_de_tirar().aplicar(&app);
    clique(&app, 1030.0, 460.0);
    assert!(
        log.borrow().is_empty(),
        "Cancelar não chama nada: {:?}",
        log.borrow()
    );
    assert!(
        !app.global::<EncaixeUi>().get_confirmando_tirar(),
        "o quadro fecha"
    );
}

/// Com sessão de verdade: gravar a trava, destravar, desfazer e tirar tudo refletem no painel.
#[test]
fn travar_destravar_e_tirar_refletem_no_painel_e_o_desfazer_volta() {
    let (mut s, remessa) = sessao_com_referencia();
    s.comecar_a_encaixar(remessa).expect("começa");
    clicar_no(&mut s, A_NO_ARQUIVO);
    clicar_no(&mut s, [600.0, 0.0, 0.0]);
    clicar_no(&mut s, B_NO_ARQUIVO);
    clicar_no(&mut s, OBRA_B_COM_10_MM);
    s.confirmar_encaixe(true).expect("grava com 10 mm");
    let app = janela();
    espelhar(&app, &s);
    let ui = app.global::<EncaixeUi>();
    assert!(ui.get_travada(), "gravado, o painel mostra travada");
    s.destravar_do_arquiteto(remessa).expect("destrava");
    espelhar(&app, &s);
    assert!(
        !ui.get_travada(),
        "destravada, o painel deixa de mostrar travada"
    );
    s.travar_do_arquiteto(remessa).expect("trava aqui");
    espelhar(&app, &s);
    assert!(ui.get_travada(), "Travar aqui reflete no painel");
    s.desfazer();
    espelhar(&app, &s);
    assert!(
        !ui.get_travada(),
        "desfazer o Travar aqui volta a destravada"
    );
    s.desfazer();
    espelhar(&app, &s);
    assert!(ui.get_travada(), "desfazer volta a travada");
    s.tirar_do_arquiteto(remessa, editor::sessao::TirarDoArquiteto::Tudo)
        .expect("tira tudo");
    espelhar(&app, &s);
    assert!(
        !ui.get_referencia(),
        "tirado, a seleção não é mais a referência"
    );
}

/// Capturas da trava: os três estados e o quadro de tirar, em /tmp/trava-*.png.
#[test]
#[ignore]
fn captura_os_tres_estados_da_trava_e_o_quadro_de_tirar() {
    let app = janela();
    let _log = registrar(&app);
    let nunca = Quadro {
        referencia: true,
        nome: "Arquiteto",
        ..Quadro::default()
    };
    let destravada = Quadro {
        referencia: true,
        ja_encaixada: true,
        nome: "Arquiteto",
        ..Quadro::default()
    };
    let travada = Quadro {
        referencia: true,
        ja_encaixada: true,
        travada: true,
        nome: "Arquiteto",
        ..Quadro::default()
    };
    let tirar = Quadro {
        referencia: true,
        ja_encaixada: true,
        travada: true,
        confirmando_tirar: true,
        nome: "Arquiteto",
        ..Quadro::default()
    };
    nunca.aplicar(&app);
    gravar_tela(&app, "trava-nunca.png");
    destravada.aplicar(&app);
    gravar_tela(&app, "trava-destravada.png");
    travada.aplicar(&app);
    gravar_tela(&app, "trava-travada.png");
    tirar.aplicar(&app);
    gravar_tela(&app, "trava-tirar.png");
}

/// Dois arquivos com o mesmo nome: o quadro de tirar só aceita o id da remessa que está selecionada.
#[test]
fn o_quadro_de_tirar_compara_o_id_e_nao_o_nome() {
    let (s_a, remessa_a) = sessao_com_referencia();
    let (_s_b, remessa_b) = sessao_com_referencia();
    assert_eq!(
        crate::encaixe_ui::remessa_do_quadro(&s_a, &remessa_a.to_string()),
        Ok(remessa_a),
        "o id da seleção tira"
    );
    assert!(
        crate::encaixe_ui::remessa_do_quadro(&s_a, &remessa_b.to_string()).is_err(),
        "outro arquivo, com o mesmo nome, é recusado"
    );
}

/// Trocar a seleção para outro arquivo de mesmo nome fecha o quadro de tirar.
#[test]
fn o_quadro_de_tirar_fecha_quando_o_id_da_selecao_muda() {
    let (s_a, _) = sessao_com_referencia();
    let (s_b, _) = sessao_com_referencia();
    let app = janela();
    espelhar(&app, &s_a);
    let ui = app.global::<EncaixeUi>();
    ui.set_confirmando_tirar(true);
    espelhar(&app, &s_a);
    assert!(
        ui.get_confirmando_tirar(),
        "mesma seleção, o quadro segue aberto"
    );
    espelhar(&app, &s_b);
    assert!(
        !ui.get_confirmando_tirar(),
        "outra remessa, mesmo nome, fecha o quadro"
    );
}

/// Excluir o modelo do arquiteto pelo bloco recusa com o texto do editor (a tela não pergunta antes).
#[test]
fn excluir_a_referencia_pelo_bloco_recusa_com_o_texto_do_editor() {
    let (mut s, remessa) = sessao_com_referencia();
    let malha = s
        .projeto()
        .remessas()
        .obter(remessa)
        .and_then(|r| r.malha)
        .expect("a malha da referência");
    let erro = s
        .excluir_bloco(malha)
        .expect_err("a referência não se exclui pelo bloco");
    assert_eq!(
        erro.to_string(),
        "este é o modelo do arquiteto: selecione-o e use \"Tirar da obra\" no painel dele."
    );
}

/// Começar o encaixe fecha o quadro de tirar, mesmo com a mesma remessa selecionada.
#[test]
fn comecar_o_encaixe_fecha_o_quadro_de_tirar() {
    let (mut s, remessa) = sessao_com_referencia();
    let app = janela();
    espelhar(&app, &s);
    let ui = app.global::<EncaixeUi>();
    ui.set_confirmando_tirar(true);
    s.comecar_a_encaixar(remessa).expect("começa");
    espelhar(&app, &s);
    assert!(
        !ui.get_confirmando_tirar(),
        "o encaixe em curso fecha o quadro"
    );
}

/// Uma remessa destravada e já encaixada (a captura /tmp/trava-destravada.png).
fn quadro_destravado() -> Quadro {
    Quadro {
        referencia: true,
        ja_encaixada: true,
        nome: "Arquiteto",
        remessa_id: "REMESSA-1",
        ..Quadro::default()
    }
}

/// Uma remessa travada (a captura /tmp/trava-travada.png).
fn quadro_travado() -> Quadro {
    Quadro {
        referencia: true,
        ja_encaixada: true,
        travada: true,
        nome: "Arquiteto",
        remessa_id: "REMESSA-1",
        ..Quadro::default()
    }
}

/// Uma remessa nunca encaixada (a captura /tmp/trava-nunca.png).
fn quadro_nunca() -> Quadro {
    Quadro {
        referencia: true,
        nome: "Arquiteto",
        remessa_id: "REMESSA-1",
        ..Quadro::default()
    }
}

/// Nunca encaixada: cada botão chama só o seu callback, e Tirar da obra abre o quadro com o id da remessa.
#[test]
fn nunca_encaixada_cada_botao_chama_so_o_seu_callback() {
    let app = janela();
    let log = registrar(&app);
    quadro_nunca().aplicar(&app);
    clique(&app, 1046.0, 358.0);
    assert_eq!(*log.borrow(), vec!["comecar"], "Encaixar na obra");
    log.borrow_mut().clear();
    clique(&app, 1172.0, 358.0);
    assert_eq!(
        *log.borrow(),
        vec!["travar"],
        "Travar aqui, sem medida pendente"
    );
    log.borrow_mut().clear();
    clique(&app, 1034.0, 398.0);
    assert!(log.borrow().is_empty(), "Tirar da obra só abre o quadro");
    let ui = app.global::<EncaixeUi>();
    assert!(ui.get_confirmando_tirar(), "o quadro abre");
    assert_eq!(
        ui.get_tirar_id().as_str(),
        "REMESSA-1",
        "com o id da remessa"
    );
}

/// Destravada já encaixada: cada botão chama só o seu callback, e Tirar da obra abre o quadro.
#[test]
fn destravada_cada_botao_chama_so_o_seu_callback() {
    let app = janela();
    let log = registrar(&app);
    quadro_destravado().aplicar(&app);
    clique(&app, 1030.0, 375.0);
    assert_eq!(*log.borrow(), vec!["travar"], "Travar aqui");
    log.borrow_mut().clear();
    clique(&app, 1156.0, 375.0);
    assert_eq!(*log.borrow(), vec!["comecar"], "Encaixar de novo");
    log.borrow_mut().clear();
    clique(&app, 1034.0, 414.0);
    assert!(log.borrow().is_empty(), "Tirar da obra só abre o quadro");
    let ui = app.global::<EncaixeUi>();
    assert!(ui.get_confirmando_tirar(), "o quadro abre");
    assert_eq!(
        ui.get_tirar_id().as_str(),
        "REMESSA-1",
        "com o id da remessa"
    );
}

/// Travar aqui com medida digitada e não aplicada: o primeiro clique não trava, baixa a medida pendente e pede o
/// Enter; o segundo clique trava.
#[test]
fn travar_aqui_com_medida_pendente_pede_o_enter_e_o_segundo_clique_trava() {
    let app = janela();
    let log = registrar(&app);
    quadro_destravado().aplicar(&app);
    app.global::<Digitacao>().set_pendente(true);
    clique(&app, 1030.0, 375.0);
    assert_eq!(
        *log.borrow(),
        vec!["travar-pendente"],
        "o primeiro clique não trava"
    );
    assert!(
        !app.global::<Digitacao>().get_pendente(),
        "o primeiro clique baixa a medida pendente"
    );
    log.borrow_mut().clear();
    clique(&app, 1030.0, 375.0);
    assert_eq!(*log.borrow(), vec!["travar"], "o segundo clique trava");
}

/// Destravar e Encaixar de novo baixam a medida pendente (o clique a descarta).
#[test]
fn destravar_e_encaixar_baixam_a_medida_pendente() {
    let app = janela();
    let log = registrar(&app);
    quadro_travado().aplicar(&app);
    app.global::<Digitacao>().set_pendente(true);
    clique(&app, 1170.0, 357.0);
    assert!(
        !app.global::<Digitacao>().get_pendente(),
        "Destravar baixa a medida pendente"
    );
    assert_eq!(*log.borrow(), vec!["destravar"]);
    log.borrow_mut().clear();
    app.global::<Digitacao>().set_pendente(true);
    clique(&app, 1048.0, 357.0);
    assert!(
        !app.global::<Digitacao>().get_pendente(),
        "Encaixar de novo baixa a medida pendente"
    );
    assert_eq!(*log.borrow(), vec!["comecar"]);
}

/// O item do menu Exibir: o callback e as propriedades que ele lê. Abrir o popup e acionar o
/// `ItemMenu` não é feito aqui: o backend de teste do Slint não está nas dependências do `app`.
#[test]
fn o_item_do_modelo_do_arquiteto_segue_as_propriedades_e_o_callback() {
    let app = janela();
    let chamadas = Rc::new(RefCell::new(0u32));
    let contar = chamadas.clone();
    app.on_alternar_modelo_do_arquiteto(move || *contar.borrow_mut() += 1);
    app.set_tem_modelo_do_arquiteto(false);
    assert!(
        !app.get_tem_modelo_do_arquiteto(),
        "sem remessa, desabilitado"
    );
    app.set_tem_modelo_do_arquiteto(true);
    app.set_mostrar_modelo_do_arquiteto(true);
    assert!(
        app.get_mostrar_modelo_do_arquiteto(),
        "marcado com o modelo à vista"
    );
    app.set_mostrar_modelo_do_arquiteto(false);
    assert!(
        !app.get_mostrar_modelo_do_arquiteto(),
        "desmarcado quando sai"
    );
    app.invoke_alternar_modelo_do_arquiteto();
    assert_eq!(*chamadas.borrow(), 1, "acionar chama o callback uma vez");
}
