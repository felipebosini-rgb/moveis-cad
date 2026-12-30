//! Testes do diálogo "Avisos da elétrica" com a janela de verdade (E6d): o clique numa linha, a rolagem
//! até o fim, a pergunta de salvar por cima do diálogo, a tecla "x" depois de fechar, e o toque na planta
//! (`tocar_na_planta`) com a vista, a seleção, o seletor, o item apagado e o eletroduto recusado. A janela
//! usa a plataforma de teste de `avisos_da_eletrica_teste.rs`.

use std::cell::RefCell;
use std::rc::Rc;

use editor::{AvisoDaEletrica, InstalacoesNaPlanta, Item};
use modelo::{EstadoDoEletroduto, Id, Ponto, TipoDePonto};
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::AvisosDaEletricaUi;
use crate::Janela;
use crate::LinhaAvisoUi;
use crate::avisos_da_eletrica_teste::{
    assentar, aviso_do_ponto, criar, id_do_ponto, janela_de, mesa, mostrar,
};
use crate::avisos_da_eletrica_ui::{fechar_na_janela, tocar_na_planta};
use crate::planta_teste::{Mesa, ponto};

/// Quarenta linhas; a primeira é "Nível sem quadro" (sem item). Todas têm uma linha de texto e uma de
/// lugar, para a altura de cada uma ser a mesma e o passo entre elas também.
fn quarenta_linhas() -> Vec<LinhaAvisoUi> {
    (0..40)
        .map(|i| LinhaAvisoUi {
            texto: if i == 0 {
                "Nível sem quadro".into()
            } else {
                format!("Aviso número {i}").into()
            },
            onde: "Tomada baixa, Sala".into(),
            tocavel: i != 0,
        })
        .collect()
}

/// Abre o diálogo com as linhas e devolve a janela e a lista dos índices que o toque mandou ao `tocar`.
fn dialogo_aberto(linhas: Vec<LinhaAvisoUi>) -> (Janela, Rc<RefCell<Vec<i32>>>) {
    let app = janela_de(1366.0, 768.0);
    let tocados = Rc::new(RefCell::new(Vec::new()));
    {
        let tocados = tocados.clone();
        app.global::<AvisosDaEletricaUi>()
            .on_tocar(move |i| tocados.borrow_mut().push(i));
    }
    let g = app.global::<AvisosDaEletricaUi>();
    g.set_linhas(ModelRc::new(VecModel::from(linhas)));
    g.set_aberta(true);
    assentar(&app);
    (app, tocados)
}

fn clique(app: &Janela, x: f32, y: f32) {
    let position = slint::LogicalPosition::new(x, y);
    let button = PointerEventButton::Left;
    // O mouse chega ao lugar antes de apertar, como na mão de quem usa.
    app.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    app.window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    app.window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
    assentar(app);
}

/// Uma rodada da roda do mouse sobre a lista, no ponto (x, y).
fn rolar(app: &Janela, x: f32, y: f32, delta_y: f32) {
    app.window().dispatch_event(WindowEvent::PointerScrolled {
        position: slint::LogicalPosition::new(x, y),
        delta_x: 0.0,
        delta_y,
    });
    assentar(app);
}

/// Os índices que a varredura tocou, sem repetir o que veio seguido. A varredura clica na coluna do meio
/// do cartão (x = 683, metade de 1366), de 4 em 4 px, do título até o "Fechar".
fn varrer_a_lista(app: &Janela, tocados: &Rc<RefCell<Vec<i32>>>) -> Vec<i32> {
    tocados.borrow_mut().clear();
    let g = app.global::<AvisosDaEletricaUi>();
    let (x, inicio, fim) = (683.0, g.get_titulo_y(), g.get_fechar_y());
    let mut y = inicio;
    while y < fim {
        clique(app, x, y);
        y += 4.0;
    }
    let mut sequencia: Vec<i32> = Vec::new();
    for i in tocados.borrow().iter() {
        if sequencia.last() != Some(i) {
            sequencia.push(*i);
        }
    }
    sequencia
}

/// Os índices vêm um depois do outro (1, 2, 3...).
fn seguidos(sequencia: &[i32]) -> bool {
    sequencia.windows(2).all(|w| w[1] == w[0] + 1)
}

#[test]
fn clique_na_primeira_linha_tocavel_chama_com_o_indice_dela() {
    let (app, tocados) = dialogo_aberto(quarenta_linhas());
    let sequencia = varrer_a_lista(&app, &tocados);
    assert!(
        sequencia.len() >= 5,
        "a varredura tocou poucas linhas: {sequencia:?}"
    );
    assert_eq!(
        sequencia[0], 1,
        "a primeira linha tocável é a 1: {sequencia:?}"
    );
    assert!(
        seguidos(&sequencia),
        "os índices não vieram seguidos: {sequencia:?}"
    );
}

#[test]
fn clique_na_linha_sem_item_nao_chama_o_toque() {
    let (app, tocados) = dialogo_aberto(quarenta_linhas());
    let sequencia = varrer_a_lista(&app, &tocados);
    assert!(
        !sequencia.contains(&0),
        "o nível sem quadro chamou o toque: {sequencia:?}"
    );
}

#[test]
fn rolando_ate_o_fim_a_varredura_termina_em_39_e_vem_seguida() {
    let (app, tocados) = dialogo_aberto(quarenta_linhas());
    let g = app.global::<AvisosDaEletricaUi>();
    let meio = (g.get_titulo_y() + g.get_fechar_y()) / 2.0;
    for _ in 0..60 {
        rolar(&app, 683.0, meio, -500.0);
    }
    let sequencia = varrer_a_lista(&app, &tocados);
    assert_eq!(
        sequencia.last(),
        Some(&39),
        "a rolagem não chegou ao fim: {sequencia:?}"
    );
    assert!(
        seguidos(&sequencia),
        "os índices não vieram seguidos: {sequencia:?}"
    );
}

#[test]
fn a_pergunta_de_salvar_fica_por_cima_do_dialogo_dos_avisos() {
    let app = janela_de(1366.0, 768.0);
    app.global::<AvisosDaEletricaUi>()
        .set_linhas(ModelRc::new(VecModel::from(quarenta_linhas())));
    app.global::<AvisosDaEletricaUi>().set_aberta(true);
    let botoes: Vec<slint::SharedString> = ["Salvar", "Não salvar", "Cancelar"]
        .into_iter()
        .map(Into::into)
        .collect();
    app.set_dlg_visivel(true);
    app.set_dlg_titulo("Salvar alterações?".into());
    app.set_dlg_texto("O projeto mudou desde a última vez.".into());
    app.set_dlg_altura(260.0);
    app.set_dlg_botoes(ModelRc::new(VecModel::from(botoes)));
    assentar(&app);
    let apertados = Rc::new(RefCell::new(Vec::new()));
    {
        let apertados = apertados.clone();
        app.on_dialogo_botao(move |indice| apertados.borrow_mut().push(indice));
    }
    for y in (0..768).step_by(10) {
        for x in (0..1366).step_by(10) {
            clique(&app, x as f32, y as f32);
        }
    }
    let mut vistos = apertados.borrow().clone();
    vistos.sort();
    vistos.dedup();
    assert_eq!(
        vistos,
        vec![0, 1, 2],
        "os três botões da pergunta de salvar precisam receber clique por cima dos avisos"
    );
}

fn devolve_o_teclado_depois_de_fechar(dividida: bool) {
    let app = janela_de(1366.0, 768.0);
    app.set_aba_ativa(0);
    app.set_dividida(dividida);
    app.global::<AvisosDaEletricaUi>()
        .set_linhas(ModelRc::new(VecModel::from(quarenta_linhas())));
    app.global::<AvisosDaEletricaUi>().set_aberta(true);
    assentar(&app);
    fechar_na_janela(&app);
    assentar(&app);
    assert!(
        !app.global::<AvisosDaEletricaUi>().get_aberta(),
        "o diálogo continua aberto"
    );
    tecla(&app, "x");
    assert_eq!(app.get_planta_linha_texto().as_str(), "x");
}

fn tecla(app: &Janela, texto: &str) {
    app.window()
        .dispatch_event(WindowEvent::KeyPressed { text: texto.into() });
    app.window()
        .dispatch_event(WindowEvent::KeyReleased { text: texto.into() });
    assentar(app);
}

#[test]
fn fechar_na_janela_devolve_o_teclado_a_linha_da_planta() {
    devolve_o_teclado_depois_de_fechar(false);
}

#[test]
fn fechar_na_janela_devolve_o_teclado_com_a_area_dividida() {
    devolve_o_teclado_depois_de_fechar(true);
}

/// Deixa só o item selecionado na sessão, como depois de um clique na planta.
fn selecionar(m: &mut Mesa, item: Item) {
    m.sessao.planta_com(|_, mundo| {
        if let Some(selecao) = mundo.selecao_do_modelo.as_deref_mut() {
            selecao.selecionar_so(item);
        }
    });
}

/// Os itens selecionados na sessão.
fn itens(m: &Mesa) -> Vec<Item> {
    m.sessao.selecao().itens().collect()
}

#[test]
fn tocar_na_planta_fora_da_vista_anda_ate_o_item_e_marca_a_planta() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    criar(&mut m, TipoDePonto::LuzDeTeto, 1000.0, 1000.0);
    let id = id_do_ponto(&m.sessao, TipoDePonto::LuzDeTeto);
    selecionar(&mut m, Item::Ponto(id));
    assert_eq!(
        itens(&m),
        vec![Item::Ponto(id)],
        "precondição: item selecionado"
    );
    m.sessao
        .planta_com(|p, _| p.visao_mut().definir_centro(ponto(900_000.0, 900_000.0)));
    m.quadro();
    let antes = m.sessao.planta().visao().caixa_visivel();
    m.planta.suja = false;
    assert!(tocar_na_planta(
        &mut m.sessao,
        &mut m.planta,
        &aviso_do_ponto(id)
    ));
    assert!(
        m.planta.suja,
        "a planta não foi marcada para desenhar de novo"
    );
    assert_ne!(
        antes,
        m.sessao.planta().visao().caixa_visivel(),
        "a vista não foi até o item, que está fora dela"
    );
    let (c0, c1) = m.sessao.planta().visao().caixa_visivel();
    assert!(
        c0.x.min(c1.x) <= 1000.0
            && 1000.0 <= c0.x.max(c1.x)
            && c0.y.min(c1.y) <= 1000.0
            && 1000.0 <= c0.y.max(c1.y),
        "o ponto (1000, 1000) ficou dentro da caixa visível"
    );
}

#[test]
fn tocar_na_planta_com_o_item_na_vista_nao_anda() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    criar(&mut m, TipoDePonto::LuzDeTeto, 1000.0, 1000.0);
    let id = id_do_ponto(&m.sessao, TipoDePonto::LuzDeTeto);
    m.sessao
        .planta_com(|p, _| p.visao_mut().definir_centro(ponto(1000.0, 1000.0)));
    m.quadro();
    let antes = m.sessao.planta().visao().caixa_visivel();
    m.planta.suja = false;
    assert!(tocar_na_planta(
        &mut m.sessao,
        &mut m.planta,
        &aviso_do_ponto(id)
    ));
    assert!(
        m.planta.suja,
        "a planta não foi marcada para desenhar de novo"
    );
    assert_eq!(
        antes,
        m.sessao.planta().visao().caixa_visivel(),
        "a vista andou com o item já dentro dela"
    );
}

#[test]
fn item_apagado_devolve_falso_marca_a_planta_e_avisa() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    m.planta.suja = false;
    assert!(!tocar_na_planta(
        &mut m.sessao,
        &mut m.planta,
        &aviso_do_ponto(Id::novo())
    ));
    assert!(
        m.planta.suja,
        "a planta não foi marcada para desenhar de novo"
    );
    assert!(
        m.mensagens().contains("Esse item não existe mais."),
        "mensagem: {}",
        m.mensagens()
    );
    assert!(itens(&m).is_empty());
}

#[test]
fn eletroduto_recusado_devolve_falso_e_marca_a_planta() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    criar(&mut m, TipoDePonto::LuzDeTeto, 1000.0, 1000.0);
    criar(&mut m, TipoDePonto::LuzDeTeto, 3000.0, 1000.0);
    let pontos: Vec<Id<Ponto>> = m
        .sessao
        .projeto()
        .pontos()
        .iter()
        .filter(|(_, p)| p.tipo == TipoDePonto::LuzDeTeto)
        .map(|(id, _)| id)
        .collect();
    assert_eq!(pontos.len(), 2, "precondição: duas luzes");
    let eletroduto = m
        .sessao
        .ligar_pontos(pontos[0], pontos[1])
        .expect("eletroduto entre as luzes");
    m.sessao
        .apagar_eletrodutos(&[eletroduto])
        .expect("apaga o eletroduto");
    assert!(
        m.sessao
            .projeto()
            .eletrodutos()
            .obter(eletroduto)
            .is_some_and(|e| e.estado == EstadoDoEletroduto::Recusado),
        "precondição: o eletroduto não ficou recusado"
    );
    let aviso = AvisoDaEletrica {
        texto: "teste".into(),
        ponto: None,
        eletroduto: Some(eletroduto),
    };
    let antes = itens(&m);
    m.planta.suja = false;
    assert!(!tocar_na_planta(&mut m.sessao, &mut m.planta, &aviso));
    assert!(
        m.planta.suja,
        "a planta não foi marcada para desenhar de novo"
    );
    assert_eq!(itens(&m), antes, "o eletroduto recusado mudou a seleção");
}

#[test]
fn ir_ao_aviso_limpa_a_linha_livre_selecionada() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    criar(&mut m, TipoDePonto::LuzDeTeto, 1000.0, 1000.0);
    let id = id_do_ponto(&m.sessao, TipoDePonto::LuzDeTeto);
    // A linha livre pelo comando "L" da linha de comando (como em `planta_grupo4.rs`), sem tocar no ponto.
    m.digitar_tudo(&["L", "0,2000", "3000,2000", ""]);
    m.sessao.planta_com(|p, mundo| p.enquadrar_tudo(mundo));
    m.quadro();
    m.clicar(ponto(1500.0, 2000.0));
    m.quadro();
    assert_eq!(
        m.sessao.planta().selecao().quantidade(),
        1,
        "precondição: a linha livre ficou selecionada"
    );
    assert!(tocar_na_planta(
        &mut m.sessao,
        &mut m.planta,
        &aviso_do_ponto(id)
    ));
    assert_eq!(
        m.sessao.planta().selecao().quantidade(),
        0,
        "a linha livre continuou selecionada ao ir ao aviso"
    );
    assert_eq!(itens(&m), vec![Item::Ponto(id)]);
}

#[test]
fn eletroduto_entre_quadro_e_dados_com_folha_propria_nao_troca_o_seletor() {
    let mut m = mesa();
    m.sessao
        .definir_dados_e_tv_em_folha_propria(true)
        .expect("liga a folha própria");
    mostrar(&mut m, InstalacoesNaPlanta::DadosETv);
    criar(&mut m, TipoDePonto::Quadro, 1000.0, 0.0);
    criar(&mut m, TipoDePonto::Dados, 3000.0, 0.0);
    let quadro = id_do_ponto(&m.sessao, TipoDePonto::Quadro);
    let dados = id_do_ponto(&m.sessao, TipoDePonto::Dados);
    let eletroduto = m
        .sessao
        .ligar_pontos(quadro, dados)
        .expect("eletroduto entre o quadro e os dados");
    mostrar(&mut m, InstalacoesNaPlanta::DadosETv);
    let aviso = AvisoDaEletrica {
        texto: "teste".into(),
        ponto: None,
        eletroduto: Some(eletroduto),
    };
    assert!(tocar_na_planta(&mut m.sessao, &mut m.planta, &aviso));
    assert_eq!(
        m.sessao.planta().instalacoes(m.sessao.projeto()),
        InstalacoesNaPlanta::DadosETv,
        "o seletor trocou com o aviso de um eletroduto que já aparece nele"
    );
    assert_eq!(itens(&m), vec![Item::Eletroduto(eletroduto)]);
}

#[test]
fn nivel_sem_quadro_na_planta_nao_muda_selecao_nem_seletor() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    criar(&mut m, TipoDePonto::LuzDeTeto, 1000.0, 1000.0);
    let id = id_do_ponto(&m.sessao, TipoDePonto::LuzDeTeto);
    mostrar(&mut m, InstalacoesNaPlanta::Forca);
    selecionar(&mut m, Item::Ponto(id));
    let sem_item = AvisoDaEletrica {
        texto: "Nível sem quadro".into(),
        ponto: None,
        eletroduto: None,
    };
    assert!(!tocar_na_planta(&mut m.sessao, &mut m.planta, &sem_item));
    assert_eq!(
        m.sessao.planta().instalacoes(m.sessao.projeto()),
        InstalacoesNaPlanta::Forca
    );
    assert_eq!(itens(&m), vec![Item::Ponto(id)]);
}
