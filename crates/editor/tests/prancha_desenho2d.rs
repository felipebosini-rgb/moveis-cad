//! Etapa 6C (parte 2): a prancha montada e o quadro viram as camadas do renderizador 2D, sem GPU.
//! Recorte das janelas, espessuras ligadas e desligadas, cache das estáticas, alças da janela
//! selecionada, o arrasto e a vista aberta.

use std::sync::Arc;

use editor::Sessao;
use editor::mouse::Modificadores;
use editor::planta::BotaoDoMouse;
use editor::prancha::desenho2d::{ConversorDePrancha, OpcoesDaFolha};
use editor::prancha::operacoes;
use modelo::{
    Ambiente, DirecaoCardeal, EscopoDaVista, Fase, FormatoDaPrancha, Id, LadoReferencia, Objeto,
    Parede, Ponto2D, PontoPlanta, Prancha, Projeto, TipoDaVista,
};

fn p(x: f64, y: f64) -> Ponto2D {
    Ponto2D::novo(x, y)
}

fn inserir<T: Objeto>(projeto: &mut Projeto, v: T) -> Id<T> {
    projeto
        .transacao("inserir", |tx| Ok(tx.inserir(v)))
        .expect("inserir")
        .0
}

/// Uma sala com uma parede de 5 m, a prancha A3 com a planta 1:50 e a elevação 1:25.
fn cenario() -> (Sessao, Id<Prancha>, [Id<modelo::Entidade2D>; 2]) {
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
    let (prancha, janelas) = s.prancha_com(|e, m| {
        e.definir_hoje("2026-12-07");
        e.definir_tamanho(1200.0, 800.0);
        let prancha = e
            .criar_prancha(m, "Planta e elevação", FormatoDaPrancha::A3_PAISAGEM)
            .unwrap();
        let vp = operacoes::criar_vista(
            m,
            "Planta baixa",
            50,
            TipoDaVista::Planta {
                escopo: EscopoDaVista::Nivel { nivel: None },
            },
        )
        .unwrap();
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
        let a = e.colocar_vista(m, vp, Some(p(95.0, 160.0))).unwrap();
        let b = e.colocar_vista(m, ve, Some(p(290.0, 175.0))).unwrap();
        e.enquadrar_folha(m);
        (prancha, [a, b])
    });
    (s, prancha, janelas)
}

fn converter(
    s: &mut Sessao,
    conv: &mut ConversorDePrancha,
) -> (vista3d::desenho2d::Cena2D, vista3d::desenho2d::Janela2D) {
    let (montada, quadro) = s.prancha_com(|e, m| (e.montar(m).unwrap(), e.quadro(m).unwrap()));
    conv.converter(&montada, &quadro, &OpcoesDaFolha::default())
}

fn largura_maxima(c: &vista3d::desenho2d::Cena2D) -> f32 {
    c.estatica
        .iter()
        .flat_map(|c| c.segmentos.iter())
        .map(|s| s.largura_px)
        .fold(0.0, f32::max)
}

#[test]
fn a_folha_sai_com_papel_moldura_e_o_conteudo_cortado_nas_janelas() {
    let (mut s, _, _) = cenario();
    let mut conv = ConversorDePrancha::novo();
    let (cena, janela) = converter(&mut s, &mut conv);
    // Fundo da mesa, centro e escala da visão.
    assert_eq!(janela.fundo, editor::prancha::desenho2d::COR_DA_MESA);
    assert!(janela.unidades_por_pixel > 0.0);
    // A primeira camada é o papel (dois triângulos) e depois vem o desenho.
    assert_eq!(cena.estatica[0].triangulos.len(), 2);
    assert!(cena.estatica.len() >= 2);
    let desenho = &cena.estatica[1];
    assert!(desenho.segmentos.len() > 50, "{}", desenho.segmentos.len());
    // Nada passa da folha (420 x 297): o recorte das janelas corta o que sai delas.
    for s in &desenho.segmentos {
        for q in [s.a, s.b] {
            assert!(
                (-0.01..=420.01).contains(&q[0]) && (-0.01..=297.01).contains(&q[1]),
                "{q:?}"
            );
        }
    }
}

#[test]
fn espessuras_desligadas_sao_fio_de_cabelo_e_ligadas_sao_a_pena_da_tabela() {
    let (mut s, _, _) = cenario();
    let mut conv = ConversorDePrancha::novo();
    let (desligadas, _) = converter(&mut s, &mut conv);
    assert_eq!(largura_maxima(&desligadas), 1.0, "fio de cabelo: 1 pixel");
    assert!(!s.prancha().espessuras_visiveis());
    // Liga e aproxima (100%: 3,78 pixels por mm): a parede e a moldura engrossam.
    s.prancha_com(|e, _| {
        e.alternar_espessuras();
        e.zoom_100();
    });
    let antes = conv.estaticas_refeitas();
    let (ligadas, _) = converter(&mut s, &mut conv);
    assert!(
        conv.estaticas_refeitas() > antes,
        "ligar refaz as estáticas"
    );
    let maior = largura_maxima(&ligadas);
    assert!(maior > 1.5, "a moldura é de 0,7 mm: {maior} px");
    assert_ne!(ligadas.geracao, desligadas.geracao);
    // Mesmo quadro de novo: nada refeito.
    let n = conv.estaticas_refeitas();
    let _ = converter(&mut s, &mut conv);
    assert_eq!(conv.estaticas_refeitas(), n);
    // Com as espessuras ligadas, o zoom refaz (a largura em pixels muda); desligadas, não.
    s.prancha_com(|e, _| e.aproximar(2.0));
    let _ = converter(&mut s, &mut conv);
    assert!(conv.estaticas_refeitas() > n);
    s.prancha_com(|e, _| {
        e.alternar_espessuras();
    });
    let _ = converter(&mut s, &mut conv);
    let n = conv.estaticas_refeitas();
    s.prancha_com(|e, _| e.aproximar(1.01));
    let _ = converter(&mut s, &mut conv);
    assert_eq!(
        conv.estaticas_refeitas(),
        n,
        "desligadas: zoom no mesmo nível não refaz"
    );
}

#[test]
fn pena_invisivel_nao_desenha_o_traco_com_as_espessuras_ligadas() {
    let (mut s, prancha, _) = cenario();
    // A tabela "Monocromática" é preta cheia; uma da empresa com intensidade 0 na pena de cada
    // cor apaga o desenho (as penas 1 a 255).
    s.prancha_com(|e, m| {
        let nome = e.editar_tabelas(|g| g.criar("Fantasma")).unwrap();
        let todas: Vec<usize> = (1..=255).collect();
        e.editar_tabelas(|g| {
            g.editar_penas(
                &nome,
                &todas,
                editor::prancha::tabelas::MudancaDePena {
                    intensidade: Some(0),
                    ..Default::default()
                },
            )
        })
        .unwrap();
        operacoes::escolher_tabela_de_penas(m, prancha, Some("Fantasma")).unwrap();
        e.alternar_espessuras();
    });
    let mut conv = ConversorDePrancha::novo();
    let (cena, _) = converter(&mut s, &mut conv);
    let segs: usize = cena
        .estatica
        .iter()
        .skip(1)
        .map(|c| c.segmentos.len())
        .sum();
    assert_eq!(segs, 0, "tudo invisível: só o papel fica");
}

#[test]
fn janela_selecionada_tem_alcas_e_travada_nao_tem() {
    let (mut s, _, [planta, _]) = cenario();
    let mut conv = ConversorDePrancha::novo();
    // A última janela posta fica selecionada: limpa para começar sem seleção.
    s.prancha_com(|e, m| e.selecionar_janela(m, None));
    let (sem, _) = converter(&mut s, &mut conv);
    let sem_dinamica = sem
        .dinamica
        .iter()
        .map(|c| c.triangulos.len())
        .sum::<usize>();
    s.prancha_com(|e, m| e.selecionar_janela(m, Some(planta)));
    let (com, _) = converter(&mut s, &mut conv);
    let n = com
        .dinamica
        .iter()
        .map(|c| c.triangulos.len())
        .sum::<usize>();
    // A película (2) e as quatro alças (2 triângulos cada).
    assert!(n >= sem_dinamica + 2 + 8, "{n} contra {sem_dinamica}");
    // As estáticas não foram refeitas só por selecionar.
    assert_eq!(com.geracao, sem.geracao);
    // Travada: o cadeado (mais um quadrado cheio) e nenhuma alça.
    s.prancha_com(|e, m| e.travar_janela_selecionada(m, true).unwrap());
    let q = s.prancha_com(|e, m| e.quadro(m).unwrap());
    assert!(q.alcas.is_empty());
    let (travada, _) = converter(&mut s, &mut conv);
    let t = travada
        .dinamica
        .iter()
        .map(|c| c.triangulos.len())
        .sum::<usize>();
    assert!(t < n, "sem as quatro alças: {t} contra {n}");
    assert!(t >= sem_dinamica + 2 + 2, "mas com a película e o cadeado");
}

#[test]
fn o_arrasto_aparece_como_retangulo_e_a_janela_so_muda_ao_soltar() {
    let (mut s, prancha, [planta, _]) = cenario();
    let mut conv = ConversorDePrancha::novo();
    let antes = operacoes::janelas_da_prancha(s.projeto(), prancha)
        .into_iter()
        .find(|j| j.id == planta)
        .unwrap()
        .retangulo;
    let de = s.prancha().papel_para_tela(antes.centro());
    let para = s
        .prancha()
        .papel_para_tela(p(antes.centro().x + 20.0, antes.centro().y));
    s.prancha_com(|e, m| {
        e.botao_baixo(m, de, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        e.mover_mouse(m, (de.0 + 8.0, de.1), Modificadores::NENHUM);
        e.mover_mouse(m, para, Modificadores::NENHUM);
    });
    let q = s.prancha_com(|e, m| e.quadro(m).unwrap());
    let (id, r) = q.retangulo_em_gesto.expect("o arrasto em andamento");
    assert_eq!(id, planta);
    assert!((r.x0 - (antes.x0 + 20.0)).abs() < 0.5, "{r:?}");
    let (cena, _) = converter(&mut s, &mut conv);
    assert!(cena.dinamica.iter().any(|c| !c.segmentos.is_empty()));
    // A janela ainda não mudou no projeto.
    let ainda = operacoes::janelas_da_prancha(s.projeto(), prancha)
        .into_iter()
        .find(|j| j.id == planta)
        .unwrap()
        .retangulo;
    assert_eq!(ainda, antes);
    s.prancha_com(|e, m| e.botao_cima(m, para, BotaoDoMouse::Esquerdo, Modificadores::NENHUM));
    let depois = operacoes::janelas_da_prancha(s.projeto(), prancha)
        .into_iter()
        .find(|j| j.id == planta)
        .unwrap()
        .retangulo;
    assert!((depois.x0 - (antes.x0 + 20.0)).abs() < 0.5);
}

#[test]
fn dentro_da_vista_a_folha_esmaece_e_a_moldura_engrossa() {
    let (mut s, _, [planta, _]) = cenario();
    let mut conv = ConversorDePrancha::novo();
    let (fora, _) = converter(&mut s, &mut conv);
    s.prancha_com(|e, m| e.entrar_na_vista(m, planta).unwrap());
    let (dentro, _) = converter(&mut s, &mut conv);
    // O véu (faixas da cor da mesa, translúcidas) aparece só dentro da vista, e as alças da janela
    // somem (ela não se mexe de dentro).
    let veu = |c: &vista3d::desenho2d::Cena2D| {
        c.dinamica
            .iter()
            .flat_map(|c| c.triangulos.iter())
            .filter(|t| t.cor[3] == 0x9c)
            .count()
    };
    assert_eq!(veu(&fora), 0);
    assert!(veu(&dentro) >= 4, "{}", veu(&dentro));
    // As estáticas são as mesmas: entrar na vista não refaz a folha.
    assert!(Arc::ptr_eq(&dentro.estatica, &fora.estatica));
    // Esc sai e o véu vai embora.
    s.prancha_com(|e, m| {
        e.tecla(m, editor::planta::TeclaDeComando::Esc);
    });
    let (saiu, _) = converter(&mut s, &mut conv);
    assert_eq!(veu(&saiu), 0);
}

#[test]
fn a_janela_nova_deixa_folga_em_volta_do_desenho_para_o_titulo_da_vista() {
    let (s, _, _) = cenario();
    let projeto = s.projeto();
    // A vista de elevação 1:25 da parede: a extensão que a janela usa é a do desenho mais a folga.
    let vista = operacoes::linhas_das_vistas(projeto)
        .into_iter()
        .find(|l| l.nome == "Elevação sul")
        .expect("a vista")
        .id;
    let v = cad2d::prancha::gerar_vista(
        projeto,
        vista,
        cad2d::vistas::LimitesDaVista::default(),
        &cad2d::exibicao::OpcoesExibicao::default(),
    );
    let (mn, mx) = v.exibicao.limites().expect("a vista tem desenho");
    let (pmn, pmx) = operacoes::extensao_da_vista(projeto, vista).expect("extensão");
    let folga = operacoes::FOLGA_DA_JANELA_MM * 25.0;
    let baixo = operacoes::FOLGA_INFERIOR_DA_JANELA_MM * 25.0;
    assert!((mn.x - pmn.x - folga).abs() < 1e-6 && (pmx.x - mx.x - folga).abs() < 1e-6);
    assert!((mn.y - pmn.y - baixo).abs() < 1e-6 && (pmx.y - mx.y - folga).abs() < 1e-6);
}

#[test]
fn entrar_na_vista_cancela_o_arrasto_do_segundo_clique_do_duplo_clique() {
    let (mut s, prancha, janelas) = cenario();
    // O duplo clique sobre a elevação, e a mão tremendo antes de soltar o segundo clique.
    let (px, retangulos) = s.prancha_com(|e, m| {
        e.definir_tamanho(1200.0, 800.0);
        e.enquadrar_folha(m);
        let info = operacoes::janelas_da_prancha(m.projeto, prancha)
            .into_iter()
            .find(|i| i.id == janelas[1])
            .unwrap();
        let c = info.retangulo.centro();
        let px = e.papel_para_tela(c);
        let rets: Vec<_> = operacoes::janelas_da_prancha(m.projeto, prancha)
            .iter()
            .map(|i| i.retangulo)
            .collect();
        (px, rets)
    });
    let m0 = Modificadores::NENHUM;
    s.prancha_com(|e, m| {
        e.botao_baixo(m, px, BotaoDoMouse::Esquerdo, m0);
        e.botao_cima(m, px, BotaoDoMouse::Esquerdo, m0);
        e.botao_baixo(m, px, BotaoDoMouse::Esquerdo, m0);
        e.duplo_clique(m, px);
        assert!(e.dentro().is_some());
        let longe = (px.0 + 40.0, px.1 + 25.0);
        e.mover_mouse(m, longe, m0);
        e.botao_cima(m, longe, BotaoDoMouse::Esquerdo, m0);
    });
    let depois: Vec<_> = s.prancha_com(|_, m| {
        operacoes::janelas_da_prancha(m.projeto, prancha)
            .iter()
            .map(|i| i.retangulo)
            .collect()
    });
    assert_eq!(depois, retangulos, "a janela não anda dentro da vista");
}
