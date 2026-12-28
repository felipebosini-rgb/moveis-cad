//! Testes do ponto de instalação na tela (E0a-2): a faixa da ferramenta PTO na planta e o painel
//! "Propriedades do ponto". A planta roda pela [`Mesa`] (os mesmos eventos da janela) e o painel por
//! uma `Janela` de teste, como em `caixa_de_opcoes_teste.rs`. Não abre janela de verdade.

use std::cell::RefCell;
use std::rc::Rc;

use editor::LugarDoPonto;
use editor::planta::Ferramenta2D;
use modelo::{
    Ambiente, ApoioDoPonto, Comodo, Fase, Id, LadoReferencia, Nivel, Parede, Ponto, PontoPlanta,
    Projeto, TipoDePonto,
};
use slint::ComponentHandle;

use crate::planta_teste::{Mesa, ponto};
use crate::planta_ui::{Rotulos, espelhar};
use crate::propriedades_objeto_ui;
use crate::{Janela, PropriedadesObjetoUi};
use editor::planta::ponto_tecnico::TIPOS_DE_PONTO;
use slint::platform::Key;
use slint::{ModelRc, SharedString, VecModel};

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

/// Uma janela de teste, com a plataforma de teste da thread.
fn janela() -> Janela {
    slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
        .expect("plataforma de teste");
    let app = Janela::new().expect("janela de teste");
    app.window()
        .set_size(slint::LogicalSize::new(1366.0, 768.0));
    app.show().expect("mostra");
    app
}

/// Um nível com o cômodo "Sala" (0,0)-(4000,3000) e as 4 paredes dele: 150 mm de espessura, 2700 mm
/// de altura.
fn projeto_com_sala() -> Projeto {
    let mut projeto = Projeto::novo("Obra");
    let cantos = [(0.0, 0.0), (4000.0, 0.0), (4000.0, 3000.0), (0.0, 3000.0)];
    let contorno: Vec<PontoPlanta> = cantos
        .iter()
        .map(|&(x, y)| PontoPlanta::novo(x, y))
        .collect();
    let lados = [
        (cantos[0], cantos[1]),
        (cantos[1], cantos[2]),
        (cantos[2], cantos[3]),
        (cantos[3], cantos[0]),
    ];
    projeto
        .transacao("sala", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: Vec::new(),
            });
            let ambiente = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: Vec::new(),
                codigo: 1,
            });
            for (a, b) in lados {
                tx.inserir(Parede {
                    ambiente,
                    nivel: Some(nivel),
                    inicio: PontoPlanta::novo(a.0, a.1),
                    fim: PontoPlanta::novo(b.0, b.1),
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: LadoReferencia::Centro,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                    material_face_esquerda: None,
                    material_face_direita: None,
                });
            }
            tx.inserir(Comodo {
                nome: "Sala".into(),
                nivel,
                ambiente: Some(ambiente),
                contorno,
                pe_direito: None,
                etiquetas: Vec::new(),
                medidas_travadas: Vec::new(),
            });
            Ok(())
        })
        .expect("cena de teste");
    projeto
}

fn mesa() -> Mesa {
    Mesa::com_projeto(projeto_com_sala())
}

/// O ponto criado pelo teste (o único do projeto).
fn ponto_criado(m: &Mesa) -> Id<Ponto> {
    m.sessao
        .projeto()
        .pontos()
        .ids()
        .next()
        .expect("um ponto criado")
}

#[test]
fn o_botao_liga_o_comando_e_esc_o_desliga() {
    let mut m = mesa();
    assert_eq!(m.quadro().rotulos.ponto_novo, None);
    m.botao(Ferramenta2D::PontoDeInstalacao);
    assert_eq!(m.quadro().rotulos.ponto_novo, Some((0, None)));
    m.esc();
    assert_eq!(m.quadro().rotulos.ponto_novo, None);
}

#[test]
fn a_faixa_escolhe_tipo_e_altura_e_o_clique_na_parede_cria_o_ponto() {
    let mut m = mesa();
    m.botao(Ferramenta2D::PontoDeInstalacao);
    // O índice 4 de TIPOS_DE_PONTO é o interruptor.
    m.planta.escolher_tipo_do_ponto(&mut m.sessao, 4);
    assert_eq!(m.planta.editar_altura_do_ponto(&mut m.sessao, "1,10 m"), "");
    m.clicar(ponto(1000.0, 0.0));
    let id = ponto_criado(&m);
    let criado = m
        .sessao
        .projeto()
        .pontos()
        .obter(id)
        .expect("o ponto")
        .clone();
    assert_eq!(criado.tipo, TipoDePonto::Interruptor);
    assert_eq!(criado.altura, Some(1100.0));
    assert!(matches!(criado.apoio, ApoioDoPonto::Parede { .. }));
}

#[test]
fn trocar_o_tipo_apaga_a_altura_e_o_mesmo_tipo_nao_apaga() {
    let mut m = mesa();
    m.botao(Ferramenta2D::PontoDeInstalacao);
    m.planta.escolher_tipo_do_ponto(&mut m.sessao, 4);
    m.planta.editar_altura_do_ponto(&mut m.sessao, "900");
    assert_eq!(
        m.quadro().rotulos.ponto_novo,
        Some((4, Some("900".to_owned())))
    );
    m.planta.escolher_tipo_do_ponto(&mut m.sessao, 4);
    assert_eq!(
        m.quadro().rotulos.ponto_novo,
        Some((4, Some("900".to_owned()))),
        "o mesmo tipo mantém a altura"
    );
    m.planta.escolher_tipo_do_ponto(&mut m.sessao, 0);
    assert_eq!(
        m.quadro().rotulos.ponto_novo,
        Some((0, None)),
        "tipo novo: a altura some"
    );
}

#[test]
fn a_altura_da_faixa_le_metro_e_vazio_e_recusa_o_resto() {
    let mut m = mesa();
    m.botao(Ferramenta2D::PontoDeInstalacao);
    assert_eq!(m.planta.editar_altura_do_ponto(&mut m.sessao, "1,10 m"), "");
    assert_eq!(
        m.quadro().rotulos.ponto_novo,
        Some((0, Some("1100".to_owned())))
    );
    assert_eq!(m.planta.editar_altura_do_ponto(&mut m.sessao, ""), "");
    assert_eq!(m.quadro().rotulos.ponto_novo, Some((0, None)));
    for texto in ["abc", "-5", "20001"] {
        assert_eq!(
            m.planta.editar_altura_do_ponto(&mut m.sessao, texto),
            "Altura inválida: o ponto sai A DEFINIR.",
            "texto {texto:?}"
        );
        assert_eq!(
            m.quadro().rotulos.ponto_novo,
            Some((0, None)),
            "texto {texto:?}"
        );
    }
    assert_eq!(m.planta.editar_altura_do_ponto(&mut m.sessao, "20000"), "");
    assert_eq!(
        m.quadro().rotulos.ponto_novo,
        Some((0, Some("20000".to_owned())))
    );
}

#[test]
fn ler_altura_do_ponto_aceita_numero_e_vazio_e_recusa_o_resto() {
    use crate::planta_ui::ler_altura_do_ponto;
    assert_eq!(ler_altura_do_ponto(""), Ok(None));
    assert_eq!(ler_altura_do_ponto("  "), Ok(None));
    assert_eq!(ler_altura_do_ponto("0"), Ok(Some(0.0)));
    assert_eq!(ler_altura_do_ponto("1,10 m"), Ok(Some(1100.0)));
    assert_eq!(ler_altura_do_ponto("20000"), Ok(Some(20000.0)));
    for texto in ["abc", "-5", "20001"] {
        assert_eq!(ler_altura_do_ponto(texto), Err(()), "texto {texto:?}");
    }
}

#[test]
fn o_painel_mostra_o_ponto_de_parede() {
    let mut m = mesa();
    m.botao(Ferramenta2D::PontoDeInstalacao);
    m.planta.escolher_tipo_do_ponto(&mut m.sessao, 4);
    m.clicar(ponto(1000.0, 0.0));
    let id = ponto_criado(&m);
    let gravado = m.sessao.propriedades_do_ponto(id).expect("o ponto");
    let app = janela();
    propriedades_objeto_ui::espelhar(&app, &m.sessao);
    let ui = app.global::<PropriedadesObjetoUi>();
    assert_eq!(ui.get_tipo(), 3);
    assert_eq!(ui.get_ponto_tipo(), 4);
    assert!(ui.get_ponto_na_parede());
    let LugarDoPonto::NaParede { posicao } = gravado.lugar else {
        panic!("o ponto devia estar na parede");
    };
    assert_eq!(
        ui.get_ponto_posicao().as_str(),
        crate::obra_ui::mm_em_texto(posicao)
    );
    assert_eq!(ui.get_ponto_altura().as_str(), "", "sem altura: A DEFINIR");
}

#[test]
fn o_painel_mostra_x_e_y_no_piso() {
    let mut m = mesa();
    m.botao(Ferramenta2D::PontoDeInstalacao);
    m.planta.escolher_tipo_do_ponto(&mut m.sessao, 0);
    m.clicar(ponto(2000.0, 1500.0));
    let id = ponto_criado(&m);
    let gravado = m.sessao.propriedades_do_ponto(id).expect("o ponto");
    let app = janela();
    propriedades_objeto_ui::espelhar(&app, &m.sessao);
    let ui = app.global::<PropriedadesObjetoUi>();
    assert_eq!(ui.get_tipo(), 3);
    assert!(!ui.get_ponto_na_parede());
    assert_eq!(ui.get_ponto_onde().as_str(), "No piso de Sala");
    let LugarDoPonto::NoPiso { x, y } = gravado.lugar else {
        panic!("o ponto devia estar no piso");
    };
    assert_eq!(ui.get_ponto_x().as_str(), crate::obra_ui::mm_em_texto(x));
    assert_eq!(ui.get_ponto_y().as_str(), crate::obra_ui::mm_em_texto(y));
}

#[test]
fn campo_sem_toque_nao_muda_o_valor_gravado_com_decimais() {
    let mut m = mesa();
    m.botao(Ferramenta2D::PontoDeInstalacao);
    m.planta.escolher_tipo_do_ponto(&mut m.sessao, 4);
    m.clicar(ponto(1000.0, 0.0));
    let id = ponto_criado(&m);
    let mut com_decimais = m.sessao.propriedades_do_ponto(id).expect("o ponto");
    com_decimais.lugar = LugarDoPonto::NaParede { posicao: 1234.56 };
    m.sessao
        .aplicar_propriedades_do_ponto(id, com_decimais)
        .expect("posição nova");
    let gravado = m.sessao.propriedades_do_ponto(id).expect("o ponto");
    let app = janela();
    propriedades_objeto_ui::espelhar(&app, &m.sessao);
    let ui = app.global::<PropriedadesObjetoUi>();
    // O painel mostra 1234,6, mas o campo não foi tocado: Aplicar lê o valor gravado.
    assert_eq!(ui.get_ponto_posicao().as_str(), "1234,6");
    let lido = propriedades_objeto_ui::ler_ponto(&app, &gravado).expect("painel lido");
    assert_eq!(lido, gravado);
    m.sessao
        .aplicar_propriedades_do_ponto(id, lido)
        .expect("aplicar sem mudança");
    // Nenhum passo novo: o desfazer tira a última edição de verdade (a posição de antes).
    m.sessao.desfazer();
    assert_ne!(
        m.sessao.propriedades_do_ponto(id).expect("o ponto").lugar,
        LugarDoPonto::NaParede { posicao: 1234.56 }
    );
}

// --------------------------------------------------------------------------------------------
// A faixa na janela de 1366x768: a aba Planta (dividida ou não), as teclas e os cliques.
// --------------------------------------------------------------------------------------------

type Log<T> = Rc<RefCell<Vec<T>>>;

const AVISO_INVALIDO: &str = "Altura inválida: o ponto sai A DEFINIR.";

fn assentar(app: &Janela) {
    for _ in 0..3 {
        slint::platform::update_timers_and_animations();
        app.window()
            .dispatch_event(slint::platform::WindowEvent::PointerMoved {
                position: slint::LogicalPosition::new(1.0, 1.0),
            });
    }
}

fn tecla(app: &Janela, texto: impl Into<SharedString>) {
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

/// A faixa ligada na aba Planta (dividida ou não), com os tipos e os callbacks que guardam o que
/// recebem. `planta-tecla` devolve `false`, como o `main.rs` faz para a linha de comando.
fn faixa_na_tela(app: &Janela, dividida: bool) -> (Log<i32>, Log<String>) {
    app.set_aba_ativa(0);
    app.set_dividida(dividida);
    let nomes: Vec<SharedString> = TIPOS_DE_PONTO
        .iter()
        .map(|t| SharedString::from(t.nome()))
        .collect();
    app.set_planta_ponto_tipos(ModelRc::new(VecModel::from(nomes)));
    app.set_planta_ponto_tipo(0);
    app.set_planta_ponto_ativo(true);
    let escolhas: Log<i32> = Rc::default();
    let alturas: Log<String> = Rc::default();
    {
        let e = escolhas.clone();
        app.on_planta_ponto_escolher_tipo(move |i| e.borrow_mut().push(i));
    }
    {
        let a = alturas.clone();
        app.on_planta_ponto_editar_altura(move |t| a.borrow_mut().push(t.to_string()));
    }
    app.on_planta_tecla(|_, _, _, _| false);
    assentar(app);
    (escolhas, alturas)
}

/// O meio da caixa do tipo, e o meio do campo de altura, na janela.
fn meio_da_caixa(app: &Janela) -> (f32, f32) {
    (
        app.get_planta_caixa_x() + 20.0,
        app.get_planta_caixa_y() + 16.0,
    )
}

fn meio_do_campo(app: &Janela) -> (f32, f32) {
    (
        app.get_planta_campo_x() + 12.0,
        app.get_planta_campo_y() + 12.0,
    )
}

#[test]
fn aba_planta_sem_divisao_a_caixa_escolhe_o_tipo_e_o_campo_recebe_a_altura() {
    let app = janela();
    let (escolhas, alturas) = faixa_na_tela(&app, false);
    let (x, y) = meio_da_caixa(&app);
    clique(&app, x, y);
    tecla(&app, Key::DownArrow);
    tecla(&app, Key::Return);
    assert_eq!(
        *escolhas.borrow(),
        vec![1],
        "a caixa escolhe o segundo tipo"
    );
    let (x, y) = meio_do_campo(&app);
    clique(&app, x, y);
    tecla(&app, "9");
    assert_eq!(*alturas.borrow(), vec!["9".to_owned()]);
    assert_eq!(
        app.get_planta_linha_texto().as_str(),
        "",
        "a letra não vai para a linha"
    );
}

#[test]
fn dividida_a_faixa_cabe_na_planta_e_o_campo_e_o_tipo_funcionam() {
    let app = janela();
    let (escolhas, alturas) = faixa_na_tela(&app, true);
    let (fx, fl) = (app.get_planta_faixa_x(), app.get_planta_faixa_largura());
    let direita = app.get_planta_direita();
    assert!(
        fx + fl <= direita - 12.0,
        "a faixa passa da planta: termina em {}, a planta acaba em {direita}",
        fx + fl
    );
    let campo_x = app.get_planta_campo_x();
    assert!(
        campo_x + 100.0 <= fx + fl,
        "o campo sai da faixa: começa em {campo_x}, a faixa acaba em {}",
        fx + fl
    );
    let (x, y) = meio_da_caixa(&app);
    clique(&app, x, y);
    tecla(&app, Key::DownArrow);
    tecla(&app, Key::Return);
    assert_eq!(
        *escolhas.borrow(),
        vec![1],
        "a caixa escolhe o segundo tipo"
    );
    let (x, y) = meio_do_campo(&app);
    clique(&app, x, y);
    tecla(&app, "9");
    assert_eq!(*alturas.borrow(), vec!["9".to_owned()]);
    assert_eq!(app.get_planta_linha_texto().as_str(), "");
}

#[test]
fn aba_3d_sem_divisao_o_clique_no_lugar_da_faixa_nao_chama_nada() {
    let app = janela();
    let (escolhas, alturas) = faixa_na_tela(&app, false);
    let (x, y) = meio_da_caixa(&app);
    app.set_aba_ativa(1);
    assentar(&app);
    clique(&app, x, y);
    assert!(escolhas.borrow().is_empty());
    assert!(alturas.borrow().is_empty());
}

#[test]
fn esc_fecha_a_lista_e_o_segundo_leva_o_teclado_a_linha() {
    let app = janela();
    faixa_na_tela(&app, false);
    let (x, y) = meio_da_caixa(&app);
    clique(&app, x, y);
    assert!(app.get_planta_linha_com_foco());
    tecla(&app, Key::Escape);
    assert!(
        app.get_planta_linha_com_foco(),
        "a lista fechou; o foco segue na faixa"
    );
    tecla(&app, Key::Escape);
    tecla(&app, "x");
    assert_eq!(app.get_planta_linha_texto().as_str(), "x");
}

#[test]
fn esc_no_campo_de_altura_leva_o_teclado_a_linha() {
    let app = janela();
    faixa_na_tela(&app, false);
    let (x, y) = meio_do_campo(&app);
    clique(&app, x, y);
    tecla(&app, Key::Escape);
    tecla(&app, "y");
    assert_eq!(app.get_planta_linha_texto().as_str(), "y");
}

#[test]
fn clique_no_fundo_da_faixa_devolve_o_teclado_a_linha() {
    let app = janela();
    faixa_na_tela(&app, false);
    let (fx, fy) = (app.get_planta_faixa_x(), app.get_planta_faixa_y());
    clique(&app, fx + 3.0, fy + 20.0);
    tecla(&app, "x");
    assert_eq!(app.get_planta_linha_texto().as_str(), "x");
}

#[test]
fn dividida_com_o_foco_no_campo_marca_a_planta_com_o_teclado() {
    let app = janela();
    faixa_na_tela(&app, true);
    let (x, y) = meio_do_campo(&app);
    clique(&app, x, y);
    assert!(app.get_planta_linha_com_foco());
}

#[test]
fn ferramenta_que_termina_com_o_foco_na_faixa_devolve_o_teclado() {
    let app = janela();
    faixa_na_tela(&app, false);
    let (x, y) = meio_do_campo(&app);
    clique(&app, x, y);
    app.set_planta_ponto_ativo(false);
    assentar(&app);
    tecla(&app, "x");
    assert_eq!(app.get_planta_linha_texto().as_str(), "x");
}

/// Desenha os rótulos da `Mesa` na janela, como a tela faz a cada quadro.
fn pintar(app: &Janela, m: &mut Mesa, anterior: &mut Option<Rotulos>) {
    let r = m.quadro().rotulos;
    espelhar(app, &r, anterior.as_ref(), &mut 0);
    *anterior = Some(r);
}

#[test]
fn espelhar_nao_troca_o_texto_que_a_pessoa_digita() {
    let app = janela();
    let mut m = mesa();
    let mut anterior = None;
    m.botao(Ferramenta2D::PontoDeInstalacao);
    pintar(&app, &mut m, &mut anterior);

    // (a) 25000 com aviso; desligada e ligada de novo: campo vazio e sem aviso.
    app.set_planta_ponto_altura("25000".into());
    let aviso = m.planta.editar_altura_do_ponto(&mut m.sessao, "25000");
    app.set_planta_ponto_aviso(aviso.into());
    pintar(&app, &mut m, &mut anterior);
    assert_eq!(app.get_planta_ponto_aviso().as_str(), AVISO_INVALIDO);
    m.esc();
    pintar(&app, &mut m, &mut anterior);
    m.botao(Ferramenta2D::PontoDeInstalacao);
    pintar(&app, &mut m, &mut anterior);
    assert_eq!(
        app.get_planta_ponto_altura().as_str(),
        "",
        "(a) campo vazio"
    );
    assert_eq!(app.get_planta_ponto_aviso().as_str(), "", "(a) sem aviso");

    // (b) abc com aviso; a altura vira 300 por fora: o campo mostra 300, sem aviso.
    app.set_planta_ponto_altura("abc".into());
    let aviso = m.planta.editar_altura_do_ponto(&mut m.sessao, "abc");
    app.set_planta_ponto_aviso(aviso.into());
    pintar(&app, &mut m, &mut anterior);
    assert_eq!(
        app.get_planta_ponto_altura().as_str(),
        "abc",
        "(b) o texto digitado fica"
    );
    m.planta.editar_altura_do_ponto(&mut m.sessao, "300");
    pintar(&app, &mut m, &mut anterior);
    assert_eq!(
        app.get_planta_ponto_altura().as_str(),
        "300",
        "(b) campo mostra 300"
    );
    assert_eq!(app.get_planta_ponto_aviso().as_str(), "", "(b) sem aviso");

    // (c) digitando, o texto nunca é trocado.
    for texto in ["1", "1,", "1,1", "1,10", "1,10 ", "1,10 m"] {
        app.set_planta_ponto_altura(texto.into());
        let aviso = m.planta.editar_altura_do_ponto(&mut m.sessao, texto);
        app.set_planta_ponto_aviso(aviso.into());
        pintar(&app, &mut m, &mut anterior);
        assert_eq!(
            app.get_planta_ponto_altura().as_str(),
            texto,
            "(c) ao digitar {texto:?}"
        );
    }

    // (d) abc com aviso e tipo trocado: campo vazio, sem aviso.
    app.set_planta_ponto_altura("abc".into());
    let aviso = m.planta.editar_altura_do_ponto(&mut m.sessao, "abc");
    app.set_planta_ponto_aviso(aviso.into());
    pintar(&app, &mut m, &mut anterior);
    m.planta.escolher_tipo_do_ponto(&mut m.sessao, 1);
    pintar(&app, &mut m, &mut anterior);
    assert_eq!(
        app.get_planta_ponto_altura().as_str(),
        "",
        "(d) campo vazio"
    );
    assert_eq!(app.get_planta_ponto_aviso().as_str(), "", "(d) sem aviso");
}

#[test]
fn tab_com_a_ferramenta_desligada_nao_chega_a_faixa() {
    let app = janela();
    let (escolhas, alturas) = faixa_na_tela(&app, false);
    app.set_planta_ponto_ativo(false);
    assentar(&app);
    app.invoke_focar_area();
    assentar(&app);
    for _ in 0..30 {
        tecla(&app, Key::Tab);
        tecla(&app, "9");
    }
    assert!(
        alturas.borrow().is_empty(),
        "o Tab levou a letra ao campo escondido: {:?}",
        alturas.borrow()
    );
    assert!(
        escolhas.borrow().is_empty(),
        "o Tab chegou à caixa escondida: {:?}",
        escolhas.borrow()
    );
}

#[test]
fn aba_trocada_com_o_foco_no_campo_nao_recebe_a_letra() {
    let app = janela();
    let (_, alturas) = faixa_na_tela(&app, false);
    let (x, y) = meio_do_campo(&app);
    clique(&app, x, y);
    assert!(app.get_planta_linha_com_foco());
    app.set_aba_ativa(1);
    app.invoke_focar_area();
    assentar(&app);
    tecla(&app, "9");
    assert!(
        alturas.borrow().is_empty(),
        "a letra foi ao campo depois da troca de aba: {:?}",
        alturas.borrow()
    );
    assert!(!app.get_planta_linha_com_foco());
}
