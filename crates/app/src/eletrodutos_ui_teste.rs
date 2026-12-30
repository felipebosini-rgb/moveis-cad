//! Testes da faixa dos eletrodutos na aba Planta (E6c): o modo da faixa por instalação, o "Ligar" e o
//! ponto ativo, o "Sugerir" (só luz, com a mensagem na linha de comando), o "Esquecer apagados", a seleção
//! de um eletroduto (percurso num passo de desfazer, "Vários" sem gravar, "Apagar") e a largura da faixa
//! dentro da planta em 1366x768 com a área dividida. As ações são as de `eletrodutos_ui` (`*_em`), que
//! não pedem o `Estado` do `main.rs`; a planta roda pela [`Mesa`] e a janela por uma `Janela` de teste.
//!
//! Cobre a faixa, a Comanda, a LINHA, "Dados e TV" com a folha ligada, o somente leitura, o cache
//! dos apagados e o foco da caixa "Percurso".

use editor::InstalacoesNaPlanta;
use editor::planta::Ferramenta2D;
use editor::planta::ponto_tecnico::TIPOS_DE_PONTO;
use editor::planta::{Cardinal, OpcaoDeVista};
use editor::{Item, ModoSelecao};
use modelo::{
    Ambiente, Comodo, EstadoDoEletroduto, FamiliaDoPonto, Fase, LadoReferencia, Nivel, Parede,
    PercursoDoEletroduto, PontoPlanta, Projeto, TipoDePonto,
};
use slint::ComponentHandle;
use slint::platform::Key;

use crate::Janela;
use crate::eletrodutos_ui::{
    ACOES, CacheDosApagados, FaixaDosEletrodutos, SELECAO, apagar_em, apagar_na_planta,
    escolher_percurso_em, escolher_percurso_na_planta, espelhar, esquecer_em, esquecer_na_planta,
    faixa_da_planta, nivel_e_familia, percurso_do_rotulo, regravar_percurso, sugerir_em,
    sugerir_na_planta,
};
use crate::planta_teste::{Mesa, TAMANHO, ponto};

struct Plataforma(std::time::Instant);

impl slint::platform::Platform for Plataforma {
    fn create_window_adapter(
        &self,
    ) -> Result<std::rc::Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
        use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }

    fn duration_since_start(&self) -> std::time::Duration {
        self.0.elapsed()
    }
}

/// Uma janela de teste de 1366x768, com a plataforma de teste da thread.
fn janela() -> Janela {
    slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
        .expect("plataforma de teste");
    let app = Janela::new().expect("janela de teste");
    app.window()
        .set_size(slint::LogicalSize::new(1366.0, 768.0));
    app.show().expect("mostra");
    app
}

/// Uma janela de 1366x768 com a área dividida (a planta na metade da tela), como a regra 8 pede.
fn janela_dividida() -> Janela {
    let app = janela();
    app.set_aba_ativa(0);
    app.set_dividida(true);
    app
}

fn assentar(app: &Janela) {
    for _ in 0..3 {
        slint::platform::update_timers_and_animations();
        app.window()
            .dispatch_event(slint::platform::WindowEvent::PointerMoved {
                position: slint::LogicalPosition::new(1.0, 1.0),
            });
    }
}

/// Um nível "Térreo" com a "Sala" (0,0)-(4000,3000) e as 4 paredes dela (como em
/// `instalacoes_ui_teste.rs`).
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

/// Mostra a instalação na planta (Luz, Força, Dados e TV...) e refaz o quadro.
fn mostrar(m: &mut Mesa, i: InstalacoesNaPlanta) {
    m.sessao
        .planta_com(|p, mundo| p.mostrar_instalacoes(mundo, i));
    m.quadro();
}

/// O que a faixa mostra agora (com cache novo). Refaz o quadro antes, como a janela faz depois de
/// cada mudança: sem ele, a planta gerada está velha e a faixa sai vazia.
fn faixa(m: &mut Mesa) -> FaixaDosEletrodutos {
    m.quadro();
    faixa_da_planta(&m.sessao, &mut CacheDosApagados::default())
}

/// Cria um ponto do tipo no lugar dado (mm), como o clique da aba Planta, e encerra o comando.
fn criar(m: &mut Mesa, tipo: TipoDePonto, x: f64, y: f64) {
    let indice = TIPOS_DE_PONTO
        .iter()
        .position(|t| *t == tipo)
        .expect("tipo na lista") as i32;
    m.botao(Ferramenta2D::PontoDeInstalacao);
    m.planta.escolher_tipo_do_ponto(&mut m.sessao, indice);
    m.clicar(ponto(x, y));
    // O comando de colocar ponto fica ativo; com ele, a faixa some (regra 1). Esc o encerra.
    m.esc();
}

/// Duas luzes de teto no piso, a 2 m uma da outra: o par que `sugerir` liga.
fn par_de_luzes(m: &mut Mesa) {
    criar(m, TipoDePonto::LuzDeTeto, 1000.0, 1000.0);
    criar(m, TipoDePonto::LuzDeTeto, 3000.0, 1000.0);
}

/// Seleciona o eletroduto do par de `par_de_luzes` clicando no arco, como `meio_do_arco` do editor: o
/// meio da reta de `a` a `b`, mais a flecha na normal de `a` para `b`. A ordem de `a` e `b` é sorteada,
/// então as posições das pontas vêm do próprio eletroduto.
fn selecionar_o_eletroduto(m: &mut Mesa) {
    m.esc();
    m.quadro();
    let (a, b, flecha) = {
        let e = m
            .sessao
            .projeto()
            .eletrodutos()
            .iter()
            .next()
            .expect("há um eletroduto")
            .1;
        (e.a, e.b, e.flecha)
    };
    let (x, y) = {
        let projeto = m.sessao.projeto();
        let pos = |id| {
            let p = projeto.pontos().obter(id).expect("ponto do eletroduto");
            modelo::posicao_do_ponto_em_planta(projeto, p).expect("posição em planta")
        };
        let (pa, pb) = (pos(a), pos(b));
        let (dx, dy) = (pb.x - pa.x, pb.y - pa.y);
        let d = dx.hypot(dy);
        let f = flecha.clamp(-d / 2.0, d / 2.0);
        let f = if f.abs() < 0.5 { 0.0 } else { f };
        let (nx, ny) = (-dy / d, dx / d);
        let (mx, my) = ((pa.x + pb.x) / 2.0, (pa.y + pb.y) / 2.0);
        (mx + f * nx, my + f * ny)
    };
    m.clicar(ponto(x, y));
}

fn percurso_do_unico_eletroduto(m: &Mesa) -> PercursoDoEletroduto {
    m.sessao
        .projeto()
        .eletrodutos()
        .iter()
        .next()
        .expect("há um eletroduto")
        .1
        .percurso
}

#[test]
fn modo_da_faixa_por_instalacao() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    assert_eq!(faixa(&mut m).modo, ACOES);
    mostrar(&mut m, InstalacoesNaPlanta::Forca);
    assert_eq!(faixa(&mut m).modo, ACOES);
    mostrar(&mut m, InstalacoesNaPlanta::DadosETv);
    assert_eq!(faixa(&mut m).modo, ACOES);
    mostrar(&mut m, InstalacoesNaPlanta::SoSimbolos);
    assert_eq!(faixa(&mut m).modo, 0);
    mostrar(&mut m, InstalacoesNaPlanta::Hidraulica);
    assert_eq!(faixa(&mut m).modo, 0);
}

#[test]
fn ligar_e_o_ponto_ativo_escondem_a_faixa() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    assert_eq!(faixa(&mut m).modo, ACOES);
    m.botao(Ferramenta2D::PontoDeInstalacao);
    assert_eq!(faixa(&mut m).modo, 0, "com o ponto ativo, a faixa some");
    m.esc();
    m.botao(Ferramenta2D::Ligar);
    assert_eq!(
        faixa(&mut m).modo,
        0,
        "com o comando Ligar ativo, a faixa some"
    );
}

#[test]
fn sugerir_em_luz_so_cria_luz_e_diz_na_linha_de_comando() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    par_de_luzes(&mut m);
    criar(&mut m, TipoDePonto::TomadaBaixa, 1000.0, 2000.0);
    criar(&mut m, TipoDePonto::TomadaBaixa, 3000.0, 2000.0);
    sugerir_em(&mut m.sessao);
    let pares: Vec<_> = m
        .sessao
        .projeto()
        .eletrodutos()
        .iter()
        .map(|(_, e)| (e.a, e.b))
        .collect();
    assert!(!pares.is_empty(), "sugeriu eletroduto de luz");
    for (a, b) in pares {
        for id in [a, b] {
            let familia = m
                .sessao
                .projeto()
                .pontos()
                .obter(id)
                .expect("ponto do eletroduto")
                .tipo
                .familia();
            assert!(
                familia == FamiliaDoPonto::Luz,
                "Sugerir em Luz não cria Força"
            );
        }
    }
    let texto = m.sessao.mensagem().to_owned();
    assert!(!texto.is_empty(), "a sessão disse o resultado");
    assert!(
        m.mensagens().contains(&texto),
        "a mensagem sai na linha de comando"
    );
}

#[test]
fn esquecer_apagados_fica_desabilitado_sem_apagado_e_some_depois() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    par_de_luzes(&mut m);
    assert!(
        !faixa(&mut m).esquecer_habilitado,
        "sem apagado, desabilitado"
    );
    sugerir_em(&mut m.sessao);
    let ids: Vec<_> = m.sessao.projeto().eletrodutos().ids().collect();
    assert!(!ids.is_empty(), "há um sugerido para apagar");
    m.sessao
        .apagar_eletrodutos(&ids[..1])
        .expect("apaga o sugerido");
    assert!(
        faixa(&mut m).esquecer_habilitado,
        "apagado no nível e na família"
    );
    esquecer_em(&mut m.sessao);
    assert!(
        !faixa(&mut m).esquecer_habilitado,
        "depois do clique, desabilitado"
    );
    assert_eq!(
        m.sessao.projeto().eletrodutos().ids().count(),
        ids.len() - 1,
        "o eletroduto esquecido saiu da tabela"
    );
}

#[test]
fn um_eletroduto_selecionado_mostra_o_percurso_e_a_dica() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    par_de_luzes(&mut m);
    sugerir_em(&mut m.sessao);
    selecionar_o_eletroduto(&mut m);
    let f = faixa(&mut m);
    assert_eq!(
        f.modo, SELECAO,
        "com um eletroduto selecionado, a faixa é a da seleção"
    );
    assert_eq!(f.texto_selecao, "1 eletroduto");
    assert!(f.dica, "com 1, a dica vale");
    assert_eq!(f.percursos, vec!["Teto", "Piso", "Parede"]);
}

#[test]
fn trocar_o_percurso_e_um_passo_de_desfazer_e_varios_nao_grava() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    par_de_luzes(&mut m);
    sugerir_em(&mut m.sessao);
    selecionar_o_eletroduto(&mut m);
    assert!(matches!(
        percurso_do_unico_eletroduto(&m),
        PercursoDoEletroduto::Teto
    ));
    escolher_percurso_em(&mut m.sessao, "Vários");
    assert!(
        matches!(percurso_do_unico_eletroduto(&m), PercursoDoEletroduto::Teto),
        "\"Vários\" não grava"
    );
    escolher_percurso_em(&mut m.sessao, "Piso");
    assert!(matches!(
        percurso_do_unico_eletroduto(&m),
        PercursoDoEletroduto::Piso
    ));
    m.sessao.desfazer();
    assert!(
        matches!(percurso_do_unico_eletroduto(&m), PercursoDoEletroduto::Teto),
        "um passo de desfazer volta o percurso"
    );
}

#[test]
fn apagar_o_selecionado_volta_as_acoes() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    par_de_luzes(&mut m);
    sugerir_em(&mut m.sessao);
    selecionar_o_eletroduto(&mut m);
    apagar_em(&mut m.sessao);
    assert_eq!(
        faixa(&mut m).modo,
        ACOES,
        "sem seleção, a faixa volta às ações"
    );
    let apagados = m
        .sessao
        .projeto()
        .eletrodutos()
        .iter()
        .filter(|(_, e)| e.estado == EstadoDoEletroduto::Recusado)
        .count();
    assert_eq!(apagados, 1, "o eletroduto selecionado ficou apagado");
}

#[test]
fn rotulos_da_caixa_percurso() {
    assert!(matches!(
        percurso_do_rotulo("Teto"),
        Some(PercursoDoEletroduto::Teto)
    ));
    assert!(matches!(
        percurso_do_rotulo("Piso"),
        Some(PercursoDoEletroduto::Piso)
    ));
    assert!(matches!(
        percurso_do_rotulo("Parede"),
        Some(PercursoDoEletroduto::Parede)
    ));
    assert!(
        percurso_do_rotulo("Vários").is_none(),
        "\"Vários\" não muda nada"
    );
    assert!(percurso_do_rotulo("Nada").is_none());
}

/// Mostra a faixa na janela e devolve a largura dela. A faixa tem de caber na planta, e o conteúdo
/// que ela pede (`largura-desejada`) tem de caber nela, sem espremer os botões (regra 8).
fn largura_da_faixa(app: &Janela, f: &FaixaDosEletrodutos) -> f32 {
    espelhar(app, f, None);
    assentar(app);
    let largura = app.get_planta_eletrodutos_largura();
    assert!(
        app.get_planta_eletrodutos_x() + largura <= app.get_planta_direita(),
        "a faixa cabe dentro da planta"
    );
    let desejada = app.get_planta_eletrodutos_largura_desejada();
    assert!(
        desejada <= largura + 0.5,
        "o conteúdo pede {desejada} px e a faixa tem {largura} px"
    );
    largura
}

#[test]
fn faixa_de_acoes_cabe_na_planta_em_1366x768_dividida() {
    let f = FaixaDosEletrodutos {
        modo: ACOES,
        mostra_sugerir: true,
        esquecer_habilitado: true,
        ..Default::default()
    };
    assert!(largura_da_faixa(&janela_dividida(), &f) > 0.0);
}

#[test]
fn faixa_de_selecao_cabe_na_planta_e_a_dica_so_entra_quando_cabe() {
    let base = FaixaDosEletrodutos {
        modo: SELECAO,
        texto_selecao: "1 eletroduto".to_owned(),
        percursos: vec!["Teto", "Piso", "Parede"],
        ..Default::default()
    };
    let app = janela_dividida();
    let sem_dica = largura_da_faixa(&app, &base);
    let com_dica = largura_da_faixa(
        &app,
        &FaixaDosEletrodutos {
            dica: true,
            ..base.clone()
        },
    );
    // Dividida (1366x768): a planta tem menos espaço que o conteúdo com a dica; ela sai e a faixa fica igual.
    assert_eq!(com_dica, sem_dica, "dividida: a dica não cabe e não entra");
    // Janela inteira: a dica cabe e entra na faixa.
    app.set_dividida(false);
    let sem_dica = largura_da_faixa(&app, &base);
    let com_dica = largura_da_faixa(&app, &FaixaDosEletrodutos { dica: true, ..base });
    assert!(
        com_dica > sem_dica,
        "inteira: com 1 eletroduto, a dica entra na faixa ({com_dica} > {sem_dica})"
    );
}

#[test]
fn faixa_de_selecao_com_varios_percursos_cabe_na_planta() {
    let f = FaixaDosEletrodutos {
        modo: SELECAO,
        texto_selecao: "2 eletrodutos".to_owned(),
        percursos: vec!["Vários", "Teto", "Piso", "Parede"],
        ..Default::default()
    };
    assert!(largura_da_faixa(&janela_dividida(), &f) > 0.0);
}

/// Seleciona pela sessão (o que a planta faria), sem clique: o primeiro item sai, os outros se somam.
fn selecionar(m: &mut Mesa, itens: Vec<Item>) {
    m.sessao.planta_com(|_, mundo| {
        let Some(sel) = mundo.selecao_do_modelo.as_mut() else {
            return;
        };
        let mut itens = itens.into_iter();
        if let Some(primeiro) = itens.next() {
            sel.selecionar_so(primeiro);
        }
        for item in itens {
            sel.clicar_objeto_do_modelo(item, ModoSelecao::Somar);
        }
    });
}

/// O percurso de um eletroduto do projeto.
fn percurso_de(m: &Mesa, id: modelo::Id<modelo::Eletroduto>) -> PercursoDoEletroduto {
    m.sessao
        .projeto()
        .eletrodutos()
        .obter(id)
        .expect("eletroduto")
        .percurso
}

/// Um par de luzes sugerido, com o primeiro eletroduto selecionado.
fn com_um_eletroduto_selecionado() -> Mesa {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    par_de_luzes(&mut m);
    sugerir_em(&mut m.sessao);
    let id = m
        .sessao
        .projeto()
        .eletrodutos()
        .ids()
        .next()
        .expect("eletroduto");
    selecionar(&mut m, vec![Item::Eletroduto(id)]);
    m
}

#[test]
fn comanda_ativa_com_eletroduto_selecionado_some_a_faixa() {
    // A Comanda começa com um interruptor sozinho selecionado (com outros itens ela é recusada).
    let mut m = com_um_eletroduto_selecionado();
    criar(&mut m, TipoDePonto::Interruptor, 1000.0, 0.0);
    let interruptor = m
        .sessao
        .projeto()
        .pontos()
        .iter()
        .find(|(_, p)| matches!(p.tipo, TipoDePonto::Interruptor))
        .map(|(id, _)| id)
        .expect("interruptor");
    selecionar(&mut m, vec![Item::Ponto(interruptor)]);
    crate::propriedades_objeto_ui::comecar_comanda_na_sessao(&mut m.sessao, &mut m.planta);
    assert!(
        m.sessao.planta().comando_ativo().is_some(),
        "a Comanda começou"
    );
    // Com a Comanda ativa, o eletroduto selecionado não traz a faixa dele (regra 1).
    let eletroduto = m
        .sessao
        .projeto()
        .eletrodutos()
        .ids()
        .next()
        .expect("eletroduto");
    selecionar(&mut m, vec![Item::Eletroduto(eletroduto)]);
    assert_eq!(
        faixa(&mut m).modo,
        0,
        "com a Comanda ativa, a faixa do eletroduto não aparece"
    );
}

#[test]
fn linha_ativa_com_eletroduto_selecionado_some_a_faixa() {
    let mut m = com_um_eletroduto_selecionado();
    m.digitar("LINHA");
    assert_eq!(faixa(&mut m).modo, 0, "com a LINHA ativa, a faixa some");
}

#[test]
fn eletroduto_e_ponto_selecionados_mostram_as_acoes() {
    let mut m = com_um_eletroduto_selecionado();
    let eletroduto = m
        .sessao
        .projeto()
        .eletrodutos()
        .ids()
        .next()
        .expect("eletroduto");
    let ponto_id = m.sessao.projeto().pontos().ids().next().expect("ponto");
    selecionar(
        &mut m,
        vec![Item::Eletroduto(eletroduto), Item::Ponto(ponto_id)],
    );
    assert_eq!(faixa(&mut m).modo, ACOES, "seleção mista cai nas ações");
}

#[test]
fn elevacao_esconde_a_faixa() {
    let mut m = com_um_eletroduto_selecionado();
    m.planta.escolher_vista(
        &mut m.sessao,
        OpcaoDeVista::Elevacao(Cardinal::Norte).indice() as i32,
    );
    assert_eq!(faixa(&mut m).modo, 0, "na elevação não há eletroduto");
}

#[test]
fn dados_e_tv_com_folha_propria_mostra_acoes_sem_sugerir() {
    let mut m = mesa();
    m.sessao
        .definir_dados_e_tv_em_folha_propria(true)
        .expect("liga a folha");
    mostrar(&mut m, InstalacoesNaPlanta::DadosETv);
    let f = faixa(&mut m);
    assert_eq!(f.modo, ACOES);
    assert!(!f.mostra_sugerir, "Dados e TV não mostra Sugerir");
}

#[test]
fn dois_eletrodutos_varios_percurso_um_desfazer_e_apagar() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    criar(&mut m, TipoDePonto::LuzDeTeto, 500.0, 1000.0);
    criar(&mut m, TipoDePonto::LuzDeTeto, 1800.0, 1000.0);
    criar(&mut m, TipoDePonto::LuzDeTeto, 3200.0, 1000.0);
    sugerir_em(&mut m.sessao);
    let ids: Vec<_> = m.sessao.projeto().eletrodutos().ids().collect();
    assert!(
        ids.len() >= 2,
        "três luzes em linha sugerem ao menos dois eletrodutos"
    );
    let (a, b) = (ids[0], ids[1]);
    m.sessao
        .mudar_percurso_dos_eletrodutos(&[a], PercursoDoEletroduto::Piso)
        .expect("muda um para Piso");
    selecionar(&mut m, vec![Item::Eletroduto(a), Item::Eletroduto(b)]);
    let f = faixa(&mut m);
    assert_eq!(f.modo, SELECAO);
    assert_eq!(f.texto_selecao, "2 eletrodutos");
    assert!(!f.dica, "com 2, a dica não aparece");
    assert_eq!(f.percursos, vec!["Vários", "Teto", "Piso", "Parede"]);
    assert_eq!(f.percurso_atual, 0, "percursos diferentes: \"Vários\"");
    escolher_percurso_em(&mut m.sessao, "Parede");
    assert!(matches!(percurso_de(&m, a), PercursoDoEletroduto::Parede));
    assert!(matches!(percurso_de(&m, b), PercursoDoEletroduto::Parede));
    m.sessao.desfazer();
    assert!(
        matches!(percurso_de(&m, a), PercursoDoEletroduto::Piso),
        "um desfazer volta o primeiro"
    );
    assert!(
        matches!(percurso_de(&m, b), PercursoDoEletroduto::Teto),
        "e o segundo, no mesmo passo"
    );
    selecionar(&mut m, vec![Item::Eletroduto(a), Item::Eletroduto(b)]);
    apagar_em(&mut m.sessao);
    assert_eq!(
        faixa(&mut m).modo,
        ACOES,
        "apagados os dois, a faixa volta às ações"
    );
}

#[test]
fn somente_leitura_nao_grava_e_diz_na_linha() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    par_de_luzes(&mut m);
    sugerir_em(&mut m.sessao);
    let id = m
        .sessao
        .projeto()
        .eletrodutos()
        .ids()
        .next()
        .expect("eletroduto");
    selecionar(&mut m, vec![Item::Eletroduto(id)]);
    m.sessao.definir_somente_leitura(true);
    let versao = m.sessao.versao_do_projeto();
    sugerir_em(&mut m.sessao);
    assert_eq!(m.sessao.versao_do_projeto(), versao, "sugerir não grava");
    assert!(m.mensagens().contains("somente para leitura"));
    escolher_percurso_em(&mut m.sessao, "Parede");
    assert_eq!(m.sessao.versao_do_projeto(), versao, "o percurso não grava");
    assert!(m.mensagens().contains("somente para leitura"));
    apagar_em(&mut m.sessao);
    assert_eq!(m.sessao.versao_do_projeto(), versao, "apagar não grava");
    assert!(m.mensagens().contains("somente para leitura"));
    esquecer_em(&mut m.sessao);
    assert_eq!(m.sessao.versao_do_projeto(), versao, "esquecer não grava");
    assert!(m.mensagens().contains("somente para leitura"));
}

/// Uma tecla, como a janela a entrega (pressiona e solta).
fn tecla(app: &Janela, texto: impl Into<slint::SharedString>) {
    use slint::platform::WindowEvent;
    let text = texto.into();
    app.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    app.window()
        .dispatch_event(WindowEvent::KeyReleased { text });
    assentar(app);
}

/// Um clique com o botão esquerdo, como a janela o entrega.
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

/// A faixa de seleção (1 eletroduto, com a dica) na aba Planta, com a planta de teste na janela.
fn selecao_f() -> FaixaDosEletrodutos {
    FaixaDosEletrodutos {
        modo: SELECAO,
        texto_selecao: "1 eletroduto".to_owned(),
        percursos: vec!["Teto", "Piso", "Parede"],
        dica: true,
        ..Default::default()
    }
}

fn faixa_de_selecao_na_tela(app: &Janela, dividida: bool) {
    app.set_aba_ativa(0);
    app.set_dividida(dividida);
    app.on_planta_tecla(|_, _, _, _| false);
    espelhar(app, &selecao_f(), None);
    assentar(app);
}

fn meio_da_caixa_percurso(app: &Janela) -> (f32, f32) {
    (
        app.get_planta_eletrodutos_caixa_x() + 20.0,
        app.get_planta_eletrodutos_caixa_y() + 16.0,
    )
}

#[test]
fn percurso_esc_na_caixa_fecha_a_lista_e_o_segundo_devolve_o_teclado() {
    let app = janela();
    faixa_de_selecao_na_tela(&app, false);
    let (x, y) = meio_da_caixa_percurso(&app);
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
fn percurso_clique_no_fundo_da_faixa_devolve_o_teclado() {
    let app = janela();
    faixa_de_selecao_na_tela(&app, false);
    let (fx, fy) = (
        app.get_planta_eletrodutos_x(),
        app.get_planta_eletrodutos_y(),
    );
    clique(&app, fx + 3.0, fy + 20.0);
    tecla(&app, "x");
    assert_eq!(app.get_planta_linha_texto().as_str(), "x");
}

#[test]
fn percurso_com_a_faixa_que_some_devolve_o_teclado() {
    let app = janela();
    faixa_de_selecao_na_tela(&app, false);
    let (x, y) = meio_da_caixa_percurso(&app);
    clique(&app, x, y);
    // A faixa passa de seleção a ações: a caixa tinha o foco e ele volta à linha (`changed modo`).
    espelhar(
        &app,
        &FaixaDosEletrodutos {
            modo: ACOES,
            mostra_sugerir: true,
            ..Default::default()
        },
        Some(&selecao_f()),
    );
    assentar(&app);
    tecla(&app, "x");
    assert_eq!(app.get_planta_linha_texto().as_str(), "x");
}

#[test]
fn del_na_caixa_percurso_nao_apaga_nem_escreve_na_linha() {
    let app = janela();
    faixa_de_selecao_na_tela(&app, false);
    let apagou = std::rc::Rc::new(std::cell::Cell::new(0));
    {
        let apagou = apagou.clone();
        app.on_planta_eletrodutos_apagar_clique(move || apagou.set(apagou.get() + 1));
    }
    let (x, y) = meio_da_caixa_percurso(&app);
    clique(&app, x, y);
    tecla(&app, Key::Delete);
    assert_eq!(apagou.get(), 0, "Del na caixa não chama Apagar");
    assert_eq!(
        app.get_planta_linha_texto().as_str(),
        "",
        "Del não escreve na linha"
    );
}

#[test]
fn trocar_a_faixa_de_seleção_para_ações_nao_rouba_o_teclado() {
    let app = janela();
    faixa_de_selecao_na_tela(&app, false);
    // O teclado começa na linha: um clique no fundo da faixa o devolve (como em `percurso_clique_no_fundo`).
    let (fx, fy) = (
        app.get_planta_eletrodutos_x(),
        app.get_planta_eletrodutos_y(),
    );
    clique(&app, fx + 3.0, fy + 20.0);
    espelhar(
        &app,
        &FaixaDosEletrodutos {
            modo: ACOES,
            mostra_sugerir: true,
            ..Default::default()
        },
        Some(&selecao_f()),
    );
    assentar(&app);
    tecla(&app, "x");
    assert_eq!(
        app.get_planta_linha_texto().as_str(),
        "x",
        "a troca de modo não tira o teclado da linha"
    );
}

#[test]
fn cache_dos_apagados_nao_refaz_sem_mudar_o_projeto() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    m.quadro();
    let mut cache = CacheDosApagados::default();
    faixa_da_planta(&m.sessao, &mut cache);
    faixa_da_planta(&m.sessao, &mut cache);
    assert_eq!(cache.recalculos(), 1, "sem mudança no projeto, não refaz");
    criar(&mut m, TipoDePonto::LuzDeTeto, 2000.0, 2500.0);
    m.quadro();
    faixa_da_planta(&m.sessao, &mut cache);
    assert_eq!(cache.recalculos(), 2, "mudando o projeto, refaz");
}

/// Com a sessão em somente leitura e o quadro feito, a ação (que a sessão recusa) deixa a planta
/// marcada para refazer o quadro. Devolve o `precisa_de_quadro` depois da ação.
fn pede_quadro_depois(acao: impl FnOnce(&mut Mesa)) -> bool {
    let mut m = com_um_eletroduto_selecionado();
    m.sessao.definir_somente_leitura(true);
    m.quadro();
    assert!(
        !m.planta.precisa_de_quadro(&m.sessao, TAMANHO),
        "com o quadro feito, nada pede outro"
    );
    acao(&mut m);
    m.planta.precisa_de_quadro(&m.sessao, TAMANHO)
}

#[test]
fn acoes_recusadas_em_somente_leitura_pedem_quadro() {
    assert!(
        pede_quadro_depois(|m| sugerir_na_planta(&mut m.sessao, &mut m.planta)),
        "sugerir recusado ainda pede quadro"
    );
    assert!(
        pede_quadro_depois(|m| esquecer_na_planta(&mut m.sessao, &mut m.planta)),
        "esquecer recusado ainda pede quadro"
    );
    assert!(
        pede_quadro_depois(|m| escolher_percurso_na_planta(&mut m.sessao, &mut m.planta, "Parede")),
        "percurso recusado ainda pede quadro"
    );
    assert!(
        pede_quadro_depois(|m| apagar_na_planta(&mut m.sessao, &mut m.planta)),
        "apagar recusado ainda pede quadro"
    );
}

#[test]
fn escolha_recusada_na_caixa_volta_a_mostrar_o_percurso_da_faixa() {
    let mut m = com_um_eletroduto_selecionado();
    m.sessao.definir_somente_leitura(true);
    let app = janela();
    let f = faixa(&mut m);
    espelhar(&app, &f, None);
    assentar(&app);
    // O usuário escolheu "Parede" na caixa; a sessão recusa e a caixa volta ao percurso da faixa.
    app.set_planta_eletrodutos_percurso(2);
    escolher_percurso_na_planta(&mut m.sessao, &mut m.planta, "Parede");
    regravar_percurso(&app, &f);
    assert_eq!(
        app.get_planta_eletrodutos_percurso(),
        0,
        "a caixa mostra Teto"
    );
}

/// Uma sessão com o par de luzes sugerido: uma com o eletroduto apagado, outra com uma luz a mais
/// (o mesmo número de mudanças, então a mesma versão, e nenhum apagado).
fn sessao_com_luzes(apagar: bool) -> Mesa {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    par_de_luzes(&mut m);
    sugerir_em(&mut m.sessao);
    if apagar {
        let id = m
            .sessao
            .projeto()
            .eletrodutos()
            .ids()
            .next()
            .expect("eletroduto");
        m.sessao
            .apagar_eletrodutos(&[id])
            .expect("apaga o sugerido");
    } else {
        criar(&mut m, TipoDePonto::LuzDeTeto, 2000.0, 2500.0);
    }
    m
}

#[test]
fn cache_dos_apagados_nao_mistura_duas_sessoes_de_mesma_versao() {
    let mut com = sessao_com_luzes(true);
    let mut sem = sessao_com_luzes(false);
    assert_eq!(
        com.sessao.versao_do_projeto(),
        sem.sessao.versao_do_projeto(),
        "as duas estão na mesma versão"
    );
    com.quadro();
    sem.quadro();
    let (nivel, familia) = nivel_e_familia(&com.sessao).expect("planta com eletroduto");
    let mut cache = CacheDosApagados::default();
    assert!(
        cache.ha(&com.sessao, nivel, familia),
        "a com apagado tem apagado"
    );
    assert!(
        !cache.ha(&sem.sessao, nivel, familia),
        "a outra sessão, de mesma versão e nível, não herda o cache"
    );
}

#[test]
fn caixa_percurso_com_a_lista_fechada_e_modo_2_para_0_devolve_o_teclado() {
    let app = janela();
    faixa_de_selecao_na_tela(&app, false);
    let (x, y) = meio_da_caixa_percurso(&app);
    clique(&app, x, y);
    tecla(&app, Key::Escape);
    espelhar(&app, &FaixaDosEletrodutos::default(), Some(&selecao_f()));
    assentar(&app);
    tecla(&app, "x");
    assert_eq!(
        app.get_planta_linha_texto().as_str(),
        "x",
        "o modo 2 -> 0 não tira o teclado da linha"
    );
}

#[test]
fn botao_cabe_na_faixa_e_o_pe_fica_acima_do_rodape() {
    let acoes = FaixaDosEletrodutos {
        modo: ACOES,
        mostra_sugerir: true,
        esquecer_habilitado: true,
        ..Default::default()
    };
    let app = janela_dividida();
    for f in [acoes, selecao_f()] {
        espelhar(&app, &f, None);
        assentar(&app);
        let altura = app.get_planta_eletrodutos_altura();
        let preferida = app.get_planta_eletrodutos_altura_preferida();
        assert!(
            altura >= preferida,
            "a faixa tem {altura} px e o conteúdo (com o botão de 44 px) pede {preferida}"
        );
        assert!(
            app.get_planta_eletrodutos_pe() <= app.get_planta_base(),
            "o pé da faixa fica acima do rodapé da planta"
        );
    }
}
