//! Etapa 6C (parte 1): a aba Prancha dentro da `Sessao`. Prancha A3 com a planta 1:50 e a elevação
//! 1:25 montada em mm de papel, cada operação como **um** passo do desfazer único, janela travada,
//! mouse (mover e redimensionar a janela), entrar e sair de uma vista, vista apagada com janela na
//! folha, tabela de penas ausente e exportar o PDF.

use cad2d::exibicao::{Exibicao, FormaPrimitiva, Primitiva};
use editor::Sessao;
use editor::mouse::Modificadores;
use editor::planta::{BotaoDoMouse, TeclaDeComando};
use editor::prancha::operacoes::{self, janelas_da_prancha};
use editor::prancha::saida::{OrigemDoAviso, Quais};
use editor::prancha::{Canto, ComoSai};
use modelo::{
    Ambiente, DirecaoCardeal, EscopoDaVista, Fase, Forma2D, FormatoDaPrancha, Id, LadoReferencia,
    Objeto, Parede, Ponto2D, PontoPlanta, Prancha, Projeto, TipoDaVista,
};

const HOJE: &str = "2026-12-07";

fn p(x: f64, y: f64) -> Ponto2D {
    Ponto2D::novo(x, y)
}

fn inserir<T: Objeto>(projeto: &mut Projeto, v: T) -> Id<T> {
    projeto
        .transacao("inserir", |tx| Ok(tx.inserir(v)))
        .expect("inserir")
        .0
}

struct Cenario {
    s: Sessao,
    parede: Id<Parede>,
}

fn cenario() -> Cenario {
    let mut projeto = Projeto::novo("Casa dos testes");
    let amb = inserir(
        &mut projeto,
        Ambiente {
            nome: "Sala".into(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
            codigo: 0,
        },
    );
    let parede = inserir(
        &mut projeto,
        Parede {
            ambiente: amb,
            nivel: None,
            inicio: PontoPlanta::novo(0.0, 0.0),
            fim: PontoPlanta::novo(5000.0, 0.0),
            espessura: 150.0,
            altura: 2700.0,
            lado_referencia: LadoReferencia::Centro,
            fase: Fase::Existente,
            etiquetas: vec![],
            material_face_esquerda: None,
            material_face_direita: None,
        },
    );
    let mut s = Sessao::com_projeto(projeto);
    s.prancha_com(|e, _| {
        e.definir_hoje(HOJE);
        e.definir_tamanho(1200.0, 800.0);
    });
    Cenario { s, parede }
}

fn planta_tipo() -> TipoDaVista {
    TipoDaVista::Planta {
        escopo: EscopoDaVista::Nivel { nivel: None },
    }
}

fn pontos(p: &Primitiva) -> Vec<(f64, f64)> {
    match &p.forma {
        FormaPrimitiva::Segmento { a, b } => vec![(a.x, a.y), (b.x, b.y)],
        FormaPrimitiva::Poligono { pontos, .. } => pontos.iter().map(|q| (q.x, q.y)).collect(),
        FormaPrimitiva::Arco { centro, raio, .. } => vec![
            (centro.x - raio, centro.y - raio),
            (centro.x + raio, centro.y + raio),
        ],
        FormaPrimitiva::Texto(t) => vec![(t.base.x, t.base.y)],
    }
}

/// A caixa das paredes dentro do recorte que começa em `(x0, y0)` (a janela).
fn caixa_das_paredes(x: &Exibicao, recorte_min: (f64, f64)) -> Option<(f64, f64, f64, f64)> {
    let mut caixa: Option<(f64, f64, f64, f64)> = None;
    for pr in x.primitivas.iter().filter(|q| &*q.camada == "AX-PAREDE") {
        let Some(r) = &pr.recorte else { continue };
        if (r.min.x - recorte_min.0).abs() > 1e-6 || (r.min.y - recorte_min.1).abs() > 1e-6 {
            continue;
        }
        for (px, py) in pontos(pr) {
            caixa = Some(match caixa {
                None => (px, py, px, py),
                Some((a, b, c, d)) => (a.min(px), b.min(py), c.max(px), d.max(py)),
            });
        }
    }
    caixa
}

struct Montagem {
    prancha: Id<Prancha>,
    janela_planta: Id<modelo::Entidade2D>,
    janela_elevacao: Id<modelo::Entidade2D>,
}

/// Uma prancha A3 com a planta 1:50 e a elevação 1:25, pelas operações da sessão.
fn montar_prancha(c: &mut Cenario) -> Montagem {
    let parede = c.parede;
    c.s.prancha_com(|e, m| {
        let prancha = e
            .criar_prancha(m, "Planta e elevação", FormatoDaPrancha::A3_PAISAGEM)
            .unwrap();
        let vp = operacoes::criar_vista(m, "Planta baixa", 50, planta_tipo()).unwrap();
        let ve = operacoes::criar_vista(
            m,
            "Elevação sul",
            25,
            TipoDaVista::Elevacao {
                parede,
                olhando_para: DirecaoCardeal::Norte,
            },
        )
        .unwrap();
        let janela_planta = e.colocar_vista(m, vp, Some(p(95.0, 160.0))).unwrap();
        let janela_elevacao = e.colocar_vista(m, ve, Some(p(290.0, 175.0))).unwrap();
        Montagem {
            prancha,
            janela_planta,
            janela_elevacao,
        }
    })
}

#[test]
fn prancha_a3_mede_a_parede_de_5000_mm_em_100_e_200_mm_de_papel() {
    let mut c = cenario();
    let mt = montar_prancha(&mut c);
    let montada = c.s.prancha_com(|e, m| e.montar(m)).expect("montada");
    assert_eq!(montada.exibicao.papel, (420.0, 297.0));
    assert!(
        montada.exibicao.avisos.is_empty(),
        "{:?}",
        montada.exibicao.avisos
    );
    let janelas = janelas_da_prancha(c.s.projeto(), mt.prancha);
    assert_eq!(janelas.len(), 2);
    let r_planta = janelas.iter().find(|j| j.id == mt.janela_planta).unwrap();
    let r_elev = janelas.iter().find(|j| j.id == mt.janela_elevacao).unwrap();
    let (x0, _, x1, _) = caixa_das_paredes(
        &montada.exibicao.exibicao,
        (r_planta.retangulo.x0, r_planta.retangulo.y0),
    )
    .expect("parede na planta");
    assert!(
        ((x1 - x0) - 100.0).abs() < 0.05,
        "planta 1:50: {} mm",
        x1 - x0
    );
    let (x0, _, x1, _) = caixa_das_paredes(
        &montada.exibicao.exibicao,
        (r_elev.retangulo.x0, r_elev.retangulo.y0),
    )
    .expect("parede na elevação");
    assert!(
        ((x1 - x0) - 200.0).abs() < 0.05,
        "elevação 1:25: {} mm",
        x1 - x0
    );
    // A mesma versão do projeto não monta de novo.
    let outra = c.s.prancha_com(|e, m| e.montar(m)).unwrap();
    assert!(std::sync::Arc::ptr_eq(&montada, &outra));
}

#[test]
fn exportar_gera_pdf_deterministico_e_avisa_antes_de_gravar() {
    let mut c = cenario();
    let mt = montar_prancha(&mut c);
    let gerar = |c: &mut Cenario| {
        c.s.prancha_com(|e, m| e.exportar(m, Quais::Todas, ComoSai::UmPdf))
            .unwrap()
    };
    let a = gerar(&mut c);
    let b = gerar(&mut c);
    assert_eq!(a.arquivos.len(), 1);
    assert!(a.arquivos[0].bytes.starts_with(b"%PDF"));
    assert_eq!(a.arquivos[0].bytes, b.arquivos[0].bytes, "determinístico");
    assert_eq!(a.arquivos[0].pranchas, vec![mt.prancha]);
    assert!(a.arquivos[0].nome_sugerido.ends_with(".pdf"));
    // Um PDF por prancha, e as marcadas.
    let um = c
        .s
        .prancha_com(|e, m| e.exportar(m, Quais::Marcadas(vec![mt.prancha]), ComoSai::UmPorPrancha))
        .unwrap();
    assert_eq!(um.arquivos.len(), 1);
    // Data inválida: recusa antes de gerar.
    c.s.prancha_com(|e, _| e.definir_hoje("ontem"));
    assert!(
        c.s.prancha_com(|e, m| e.exportar(m, Quais::Todas, ComoSai::UmPdf))
            .is_err()
    );
    // A impressão devolve o PDF, o nome único do temporário e o aviso de tamanho real.
    c.s.prancha_com(|e, _| e.definir_hoje(HOJE));
    let i1 = c.s.prancha_com(|e, m| e.imprimir(m, 77)).unwrap();
    let i2 = c.s.prancha_com(|e, m| e.imprimir(m, 77)).unwrap();
    assert!(i1.bytes.starts_with(b"%PDF"));
    assert_ne!(i1.nome_do_temporario, i2.nome_do_temporario);
    assert!(i1.aviso.contains("tamanho real"));
}

#[test]
fn cada_operacao_da_prancha_e_um_passo_do_desfazer_unico() {
    let mut c = cenario();
    assert!(!c.s.pode_desfazer());
    let mt = montar_prancha(&mut c);
    // Prancha + 2 vistas + 2 janelas: 5 passos.
    let mut passos = 5;
    let janela = mt.janela_planta;
    let antes = janelas_da_prancha(c.s.projeto(), mt.prancha);
    let op = |c: &mut Cenario,
              f: &dyn Fn(
        &mut editor::prancha::EstadoDaPrancha,
        &mut editor::planta::Mundo<'_>,
    ) -> Result<(), String>| {
        c.s.prancha_com(|e, m| f(e, m)).unwrap();
    };
    op(&mut c, &|_, m| {
        operacoes::mover_janela(m, mt.prancha, janela, p(120.0, 150.0))
    });
    passos += 1;
    op(&mut c, &|_, m| {
        operacoes::redimensionar_janela(
            m,
            mt.prancha,
            janela,
            Canto::SuperiorDireito,
            p(170.0, 200.0),
        )
    });
    passos += 1;
    op(&mut c, &|_, m| {
        operacoes::travar_janela(m, mt.prancha, janela, true)
    });
    passos += 1;
    op(&mut c, &|_, m| {
        operacoes::travar_janela(m, mt.prancha, janela, false)
    });
    passos += 1;
    op(&mut c, &|_, m| {
        operacoes::definir_campo_do_carimbo(m, mt.prancha, "DESENHISTA", "Ana")
    });
    passos += 1;
    op(&mut c, &|_, m| {
        operacoes::apagar_janela(m, mt.prancha, janela)
    });
    passos += 1;
    assert_eq!(janelas_da_prancha(c.s.projeto(), mt.prancha).len(), 1);
    for k in 0..passos {
        assert!(c.s.desfazer().is_some(), "desfazer {k} de {passos}");
    }
    assert!(!c.s.pode_desfazer(), "nada além dos {passos} passos");
    assert!(c.s.projeto().vista().pranchas_em_ordem().is_empty());
    assert!(c.s.projeto().vistas().iter().next().is_none());
    for k in 0..passos {
        assert!(c.s.refazer().is_some(), "refazer {k} de {passos}");
    }
    // Refeito: a janela apagada continua apagada, a outra no lugar.
    let depois = janelas_da_prancha(c.s.projeto(), mt.prancha);
    assert_eq!(depois.len(), 1);
    assert_eq!(depois[0].id, mt.janela_elevacao);
    assert_eq!(antes.len(), 2);
}

#[test]
fn janela_travada_nao_mexe_e_a_recusa_nao_deixa_rastro() {
    let mut c = cenario();
    let mt = montar_prancha(&mut c);
    let janela = mt.janela_planta;
    c.s.prancha_com(|_, m| operacoes::travar_janela(m, mt.prancha, janela, true))
        .unwrap();
    let registros = c.s.tomar_registros().len();
    let antes = janelas_da_prancha(c.s.projeto(), mt.prancha);
    let recusas = c.s.prancha_com(|_, m| {
        vec![
            operacoes::mover_janela(m, mt.prancha, janela, p(200.0, 100.0)),
            operacoes::redimensionar_janela(
                m,
                mt.prancha,
                janela,
                Canto::InferiorEsquerdo,
                p(10.0, 10.0),
            ),
            operacoes::apagar_janela(m, mt.prancha, janela),
        ]
    });
    for r in &recusas {
        let erro = r.as_ref().expect_err("travada recusa");
        assert!(erro.contains("travada"), "{erro}");
    }
    assert_eq!(
        c.s.tomar_registros().len(),
        0,
        "{registros} antes; nenhum depois"
    );
    assert_eq!(janelas_da_prancha(c.s.projeto(), mt.prancha), antes);
    assert_eq!(
        c.s.desfazer().as_deref(),
        Some("Travar janela"),
        "o último passo continua o de travar"
    );
}

/// Os pixels do centro da janela e de um canto, na visão da prancha.
fn px_do_papel(c: &Cenario, ponto: Ponto2D) -> (f64, f64) {
    c.s.prancha().papel_para_tela(ponto)
}

#[test]
fn mouse_move_e_redimensiona_a_janela_com_um_passo_do_desfazer_cada() {
    let mut c = cenario();
    let mt = montar_prancha(&mut c);
    c.s.prancha_com(|e, m| e.enquadrar_folha(m));
    let janela = mt.janela_planta;
    let inicial = janelas_da_prancha(c.s.projeto(), mt.prancha)
        .into_iter()
        .find(|j| j.id == janela)
        .unwrap()
        .retangulo;
    // Mover: arrasta do centro 30 mm de papel para a direita e 10 para cima.
    let centro = inicial.centro();
    let de = px_do_papel(&c, centro);
    let para = px_do_papel(&c, p(centro.x + 30.0, centro.y + 10.0));
    c.s.prancha_com(|e, m| {
        e.botao_baixo(m, de, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        e.mover_mouse(m, (de.0 + 10.0, de.1), Modificadores::NENHUM);
        e.mover_mouse(m, para, Modificadores::NENHUM);
        e.botao_cima(m, para, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    let movida = janelas_da_prancha(c.s.projeto(), mt.prancha)
        .into_iter()
        .find(|j| j.id == janela)
        .unwrap()
        .retangulo;
    assert!(
        (movida.centro().x - (centro.x + 30.0)).abs() < 0.5,
        "{movida:?}"
    );
    assert!(
        (movida.centro().y - (centro.y + 10.0)).abs() < 0.5,
        "{movida:?}"
    );
    assert!((movida.largura() - inicial.largura()).abs() < 1e-6);
    assert_eq!(c.s.prancha().janela_selecionada(), Some(janela));
    // Redimensionar: pega a alça do canto superior direito e puxa 20 mm para a direita.
    let alca = px_do_papel(&c, p(movida.x1, movida.y1));
    let alvo = px_do_papel(&c, p(movida.x1 + 20.0, movida.y1));
    c.s.prancha_com(|e, m| {
        e.botao_baixo(m, alca, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        e.mover_mouse(m, alvo, Modificadores::NENHUM);
        e.botao_cima(m, alvo, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    let maior = janelas_da_prancha(c.s.projeto(), mt.prancha)
        .into_iter()
        .find(|j| j.id == janela)
        .unwrap()
        .retangulo;
    assert!(
        (maior.largura() - (movida.largura() + 20.0)).abs() < 0.5,
        "{maior:?}"
    );
    assert!(
        (maior.x0 - movida.x0).abs() < 0.5,
        "o canto oposto fica parado"
    );
    // Cada gesto é um passo: desfazer duas vezes volta ao início.
    assert!(c.s.desfazer().is_some());
    assert!(c.s.desfazer().is_some());
    let volta = janelas_da_prancha(c.s.projeto(), mt.prancha)
        .into_iter()
        .find(|j| j.id == janela)
        .unwrap()
        .retangulo;
    assert_eq!(volta, inicial);
}

#[test]
fn clique_sem_arrastar_so_seleciona_a_janela_e_nao_gasta_desfazer() {
    let mut c = cenario();
    let mt = montar_prancha(&mut c);
    c.s.prancha_com(|e, m| e.enquadrar_folha(m));
    c.s.tomar_registros();
    let centro = janelas_da_prancha(c.s.projeto(), mt.prancha)[0]
        .retangulo
        .centro();
    let px = px_do_papel(&c, centro);
    c.s.prancha_com(|e, m| {
        e.botao_baixo(m, px, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        e.botao_cima(m, px, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    assert_eq!(
        c.s.prancha().janela_selecionada(),
        Some(janelas_da_prancha(c.s.projeto(), mt.prancha)[0].id)
    );
    assert!(c.s.tomar_registros().is_empty());
    // Esc tira a seleção.
    c.s.prancha_com(|e, m| e.tecla(m, TeclaDeComando::Esc));
    assert_eq!(c.s.prancha().janela_selecionada(), None);
}

#[test]
fn apagar_a_vista_deixa_a_janela_com_aviso_e_um_desfazer_traz_tudo_de_volta() {
    let mut c = cenario();
    let mt = montar_prancha(&mut c);
    let vista = janelas_da_prancha(c.s.projeto(), mt.prancha)
        .into_iter()
        .find(|j| j.id == mt.janela_planta)
        .unwrap()
        .vista
        .unwrap();
    c.s.prancha_com(|_, m| operacoes::apagar_vista(m, vista))
        .unwrap();
    // As janelas ficam na folha, só com a borda, e a montagem avisa.
    assert_eq!(janelas_da_prancha(c.s.projeto(), mt.prancha).len(), 2);
    assert!(c.s.projeto().obter(vista).is_none());
    let montada = c.s.prancha_com(|e, m| e.montar(m)).unwrap();
    assert!(!montada.exibicao.avisos.is_empty());
    // Um desfazer traz a vista de volta, sem aviso.
    assert_eq!(c.s.desfazer().as_deref(), Some("Apagar vista"));
    assert!(c.s.projeto().obter(vista).is_some());
    let montada = c.s.prancha_com(|e, m| e.montar(m)).unwrap();
    assert!(
        montada.exibicao.avisos.is_empty(),
        "{:?}",
        montada.exibicao.avisos
    );
}

#[test]
fn janela_com_vista_que_sumiu_avisa_na_montagem_e_nao_deixa_entrar() {
    let mut c = cenario();
    let mt = montar_prancha(&mut c);
    let vista = janelas_da_prancha(c.s.projeto(), mt.prancha)
        .into_iter()
        .find(|j| j.id == mt.janela_planta)
        .unwrap()
        .vista
        .unwrap();
    // Remove só a definição, sem a cascata (um arquivo de fora, ou uma operação antiga).
    c.s.prancha_com(|_, m| m.transacao("remover vista crua", |tx| tx.remover(vista)))
        .unwrap();
    let montada =
        c.s.prancha_com(|e, m| e.montar(m))
            .expect("monta sem pânico");
    assert!(
        !montada.exibicao.avisos.is_empty(),
        "deve avisar da vista apagada"
    );
    let r =
        c.s.prancha_com(|e, m| e.entrar_na_vista(m, mt.janela_planta));
    assert!(r.is_err(), "{r:?}");
    assert!(c.s.prancha().dentro().is_none());
}

#[test]
fn tabela_de_penas_ausente_avisa_e_cai_na_padrao() {
    let mut c = cenario();
    let mt = montar_prancha(&mut c);
    c.s.prancha_com(|_, m| {
        operacoes::escolher_tabela_de_penas(m, mt.prancha, Some("Tabela que sumiu"))
    })
    .unwrap();
    let montada = c.s.prancha_com(|e, m| e.montar(m)).unwrap();
    assert!(montada.tabela.aviso.is_some(), "{:?}", montada.tabela);
    let saida =
        c.s.prancha_com(|e, m| e.exportar(m, Quais::Todas, ComoSai::UmPdf))
            .unwrap();
    assert!(
        saida
            .avisos
            .iter()
            .any(|a| a.origem == OrigemDoAviso::Penas && a.mensagem.contains("Tabela que sumiu")),
        "{:?}",
        saida.avisos
    );
    assert!(
        saida.arquivos[0].bytes.starts_with(b"%PDF"),
        "exporta mesmo assim"
    );
}

#[test]
fn tabelas_da_empresa_passam_pela_sessao_e_renomear_leva_as_pranchas() {
    let mut c = cenario();
    let mt = montar_prancha(&mut c);
    let avisos =
        c.s.prancha_com(|e, _| e.carregar_tabelas("isto não é json"));
    assert!(!avisos.is_empty(), "arquivo estragado avisa");
    assert!(c.s.prancha().tabelas().da_empresa().is_empty());
    let nome =
        c.s.prancha_com(|e, _| e.editar_tabelas(|g| g.duplicar("Axiordos ABNT", Some("Minha"))))
            .unwrap();
    assert_eq!(nome, "Minha");
    c.s.prancha_com(|_, m| operacoes::escolher_tabela_de_penas(m, mt.prancha, Some("Minha")))
        .unwrap();
    let texto =
        c.s.prancha_com(|e, _| e.tomar_tabelas_para_gravar())
            .expect("mudou: há o que gravar");
    assert!(
        c.s.prancha_com(|e, _| e.tomar_tabelas_para_gravar())
            .is_none()
    );
    // Relê o que gravou, renomeia: a prancha acompanha, em um passo.
    c.s.prancha_com(|e, _| e.carregar_tabelas(&texto));
    let n =
        c.s.prancha_com(|e, m| e.renomear_tabela(m, "Minha", "Da obra"))
            .unwrap();
    assert_eq!(n, 1);
    assert_eq!(
        c.s.projeto()
            .obter(mt.prancha)
            .unwrap()
            .tabela_de_penas
            .as_deref(),
        Some("Da obra")
    );
    let montada = c.s.prancha_com(|e, m| e.montar(m)).unwrap();
    assert!(montada.tabela.aviso.is_none(), "{:?}", montada.tabela);
}

#[test]
fn entrar_na_vista_desenha_nas_coordenadas_dela_em_um_passo_e_esc_sai() {
    let mut c = cenario();
    let mt = montar_prancha(&mut c);
    c.s.prancha_com(|e, m| e.enquadrar_folha(m));
    let centro = janelas_da_prancha(c.s.projeto(), mt.prancha)
        .into_iter()
        .find(|j| j.id == mt.janela_planta)
        .unwrap()
        .retangulo
        .centro();
    let px = px_do_papel(&c, centro);
    c.s.prancha_com(|e, m| e.duplo_clique(m, px));
    let dentro = c.s.prancha().dentro().expect("entrou na vista");
    assert_eq!(dentro.janela, mt.janela_planta);
    assert_eq!(dentro.denominador, 50);
    // O desenho livre da vista nasce com o primeiro comando; uma linha de 1000 mm do modelo.
    let n_desenhos = c.s.projeto().desenhos().iter().count();
    c.s.prancha_com(|e, m| {
        for l in ["L", "0,0", "1000,0", ""] {
            e.linha_enter(m, l);
        }
    });
    let vista = dentro.vista;
    let (_, d) =
        c.s.projeto()
            .vista()
            .desenho_da_vista(vista)
            .expect("desenho livre da vista");
    assert_eq!(d.documento.modelo.len(), 1);
    match &d.documento.modelo[0].forma {
        Forma2D::Linha(l) => {
            assert!(
                (l.fim.x - 1000.0).abs() < 1e-6,
                "coordenadas do modelo: {l:?}"
            );
        }
        outra => panic!("esperava uma linha: {outra:?}"),
    }
    assert!(c.s.projeto().desenhos().iter().count() >= n_desenhos);
    // A prancha montada mostra a linha com 20 mm de papel (1000 mm a 1:50).
    let montada = c.s.prancha_com(|e, m| e.montar(m)).unwrap();
    assert!(
        montada.exibicao.avisos.is_empty(),
        "{:?}",
        montada.exibicao.avisos
    );
    // Um desfazer tira a linha (e só ela).
    assert!(c.s.desfazer().is_some());
    let vazio =
        c.s.projeto()
            .vista()
            .desenho_da_vista(vista)
            .is_none_or(|(_, d)| d.documento.modelo.is_empty());
    assert!(vazio, "um passo desfaz o comando inteiro");
    // Esc sai da vista (nenhum comando ativo, nada selecionado).
    c.s.prancha_com(|e, m| e.tecla(m, TeclaDeComando::Esc));
    assert!(c.s.prancha().dentro().is_none());
}

#[test]
fn janela_girada_nao_deixa_entrar_na_vista() {
    let mut c = cenario();
    let mt = montar_prancha(&mut c);
    let (desenho, _) =
        c.s.projeto()
            .vista()
            .desenho_da_prancha(mt.prancha)
            .unwrap();
    let id = mt.janela_planta;
    c.s.prancha_com(|_, m| {
        m.transacao("girar janela", |tx| {
            tx.alterar(desenho, |d: &mut modelo::Desenho2D| {
                for f in &mut d.documento.folhas {
                    for e in &mut f.entidades {
                        if e.id == id
                            && let Forma2D::Janela(j) = &mut e.forma
                        {
                            j.giro = 0.5;
                        }
                    }
                }
            })
        })
    })
    .unwrap();
    let r = c.s.prancha_com(|e, m| e.entrar_na_vista(m, id));
    let erro = r.expect_err("girada recusa");
    assert!(erro.contains("girada"), "{erro}");
}

#[test]
fn desfazer_pela_sessao_com_a_prancha_aberta_nao_quebra_o_estado() {
    let mut c = cenario();
    let mt = montar_prancha(&mut c);
    c.s.prancha_com(|e, m| e.selecionar_janela(m, Some(mt.janela_elevacao)));
    assert_eq!(c.s.prancha().janela_selecionada(), Some(mt.janela_elevacao));
    // Desfaz "pôr a elevação": a janela selecionada some, e a sessão da prancha percebe.
    assert!(c.s.desfazer().is_some());
    c.s.prancha_com(|e, m| {
        let _ = e.quadro(m);
    });
    assert_eq!(c.s.prancha().janela_selecionada(), None);
    // Desfaz tudo, inclusive a própria prancha: o estado larga a prancha.
    while c.s.desfazer().is_some() {}
    c.s.prancha_com(|e, m| {
        assert!(e.montar(m).is_none());
    });
    assert_eq!(c.s.prancha().prancha_ativa(), None);
}

#[test]
fn zoom_e_espessuras() {
    let mut c = cenario();
    montar_prancha(&mut c);
    c.s.prancha_com(|e, m| {
        e.enquadrar_folha(m);
        e.zoom_100();
    });
    assert!((c.s.prancha().zoom_em_porcento() - 100.0).abs() < 1e-6);
    assert!(!c.s.prancha().espessuras_visiveis());
    let ligado = c.s.prancha_com(|e, _| e.alternar_espessuras());
    assert!(ligado);
}
