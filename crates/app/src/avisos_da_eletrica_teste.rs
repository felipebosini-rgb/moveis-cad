//! Testes dos avisos da elétrica na planta (E6d-1): a contagem do botão "Avisos (N)", o cache pela versão
//! do projeto e pelo nível, e o toque num aviso (`ir_ao_aviso_em`): troca de seletor, seleção de só um
//! item, "Nível sem quadro" que não faz nada e item apagado que dá a mensagem. A planta roda pela
//! [`Mesa`], como em `eletrodutos_ui_teste.rs`.

use editor::planta::Ferramenta2D;
use editor::planta::ponto_tecnico::TIPOS_DE_PONTO;
use editor::{AvisoDaEletrica, InstalacoesNaPlanta, Item, Sessao};
use modelo::{
    Ambiente, Comodo, Fase, Id, LadoReferencia, Nivel, Parede, Ponto, PontoPlanta, Projeto,
    TipoDePonto,
};

use crate::AvisosDaEletricaUi;
use crate::Janela;
use crate::LinhaAvisoUi;
use crate::avisos_da_eletrica_ui::{CacheDosAvisos, ir_ao_aviso_em};
use crate::avisos_da_eletrica_ui::{abrir_lista, aviso_da_linha, fechar_lista, linhas};
use crate::eletrodutos_ui::{
    ACOES, FaixaDosEletrodutos, escolher_percurso_em, espelhar, regravar_percurso,
};
use crate::eletrodutos_ui::{CacheDosApagados, faixa_da_planta, sugerir_em};
use crate::planta_teste::{Mesa, ponto};
use crate::planta_ui::EstadoDaPlanta;
use slint::{ComponentHandle, ModelRc, VecModel};
use std::cell::Cell;
use std::rc::Rc;

/// Um nível "Térreo" com a "Sala" (0,0)-(4000,3000) e as 4 paredes dela (como em `eletrodutos_ui_teste.rs`).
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

pub(crate) fn mesa() -> Mesa {
    Mesa::com_projeto(projeto_com_sala())
}

/// Mostra a instalação na planta e refaz o quadro (como a janela faz depois de cada mudança).
pub(crate) fn mostrar(m: &mut Mesa, i: InstalacoesNaPlanta) {
    m.sessao
        .planta_com(|p, mundo| p.mostrar_instalacoes(mundo, i));
    m.quadro();
}

/// Cria um ponto do tipo no lugar dado (mm), como o clique da aba Planta, e encerra o comando.
pub(crate) fn criar(m: &mut Mesa, tipo: TipoDePonto, x: f64, y: f64) {
    let indice = TIPOS_DE_PONTO
        .iter()
        .position(|t| *t == tipo)
        .expect("tipo na lista") as i32;
    m.botao(Ferramenta2D::PontoDeInstalacao);
    m.planta.escolher_tipo_do_ponto(&mut m.sessao, indice);
    m.clicar(ponto(x, y));
    m.esc();
    m.quadro();
}

/// O id do primeiro ponto do tipo no projeto.
pub(crate) fn id_do_ponto(sessao: &Sessao, tipo: TipoDePonto) -> Id<Ponto> {
    sessao
        .projeto()
        .pontos()
        .iter()
        .find(|(_, p)| p.tipo == tipo)
        .map(|(id, _)| id)
        .expect("ponto do tipo")
}

/// Os avisos do nível em exibição, pelo cache da tela (com a planta em dia).
fn avisos(m: &mut Mesa) -> Vec<AvisoDaEletrica> {
    m.quadro();
    let mut cache = CacheDosAvisos::default();
    cache.avisos(&m.sessao).to_vec()
}

pub(crate) fn aviso_do_ponto(id: Id<Ponto>) -> AvisoDaEletrica {
    AvisoDaEletrica {
        texto: "teste".into(),
        ponto: Some(id),
        eletroduto: None,
    }
}

// ------------------------------------------------------------------ contagem

#[test]
fn luz_sem_interruptor_e_sem_quadro_da_dois_avisos() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    criar(&mut m, TipoDePonto::LuzDeTeto, 1000.0, 1000.0);
    let lista = avisos(&mut m);
    let textos: Vec<&str> = lista.iter().map(|a| a.texto.as_str()).collect();
    assert_eq!(textos.len(), 2, "avisos: {textos:?}");
    assert!(textos.contains(&"Nível sem quadro"), "avisos: {textos:?}");
    assert!(
        textos.contains(&"Luz sem interruptor"),
        "avisos: {textos:?}"
    );
}

#[test]
fn sem_pontos_nao_ha_aviso() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    assert!(avisos(&mut m).is_empty());
}

#[test]
fn fora_da_planta_com_instalacao_nao_ha_aviso() {
    // Só símbolos não tem nível em exibição para a faixa: a conta sai vazia.
    let mut m = mesa();
    criar(&mut m, TipoDePonto::LuzDeTeto, 1000.0, 1000.0);
    mostrar(&mut m, InstalacoesNaPlanta::SoSimbolos);
    assert!(avisos(&mut m).is_empty());
}

#[test]
fn linha_de_aviso_com_ponto_mostra_o_tipo_e_o_comodo() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    criar(&mut m, TipoDePonto::LuzDeTeto, 1000.0, 1000.0);
    let lista = avisos(&mut m);
    let projeto = m.sessao.projeto();
    let linhas = linhas(projeto, &lista);
    let luz = linhas
        .iter()
        .find(|l| l.texto == "Luz sem interruptor")
        .expect("aviso da luz");
    assert!(luz.tocavel);
    assert_eq!(luz.onde.as_deref(), Some("Ponto de luz no teto, Sala"));
    let quadro = linhas
        .iter()
        .find(|l| l.texto == "Nível sem quadro")
        .expect("aviso do quadro");
    assert!(!quadro.tocavel);
    assert_eq!(quadro.onde, None);
}

// ------------------------------------------------------------------ cache

#[test]
fn cache_calcula_uma_vez_com_o_projeto_igual() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    criar(&mut m, TipoDePonto::LuzDeTeto, 1000.0, 1000.0);
    let mut cache = CacheDosAvisos::default();
    assert_eq!(cache.contagem(&m.sessao), 2);
    assert_eq!(cache.contagem(&m.sessao), 2);
    assert_eq!(cache.recalculos(), 1);
}

#[test]
fn cache_recalcula_ao_gravar() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    criar(&mut m, TipoDePonto::LuzDeTeto, 1000.0, 1000.0);
    let mut cache = CacheDosAvisos::default();
    assert_eq!(cache.contagem(&m.sessao), 2);
    let versao_antes = m.sessao.versao_do_projeto();
    criar(&mut m, TipoDePonto::LuzDeTeto, 3000.0, 1000.0);
    m.quadro();
    assert!(m.sessao.versao_do_projeto() > versao_antes);
    let n = cache.contagem(&m.sessao);
    assert_eq!(cache.recalculos(), 2);
    // Duas luzes sem interruptor e sem quadro: "Nível sem quadro" mais um aviso por luz.
    assert_eq!(n, 3);
}

// ------------------------------------------------------------------ toque

#[test]
fn tomada_em_luz_troca_para_forca_e_seleciona_so_a_tomada() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Forca);
    criar(&mut m, TipoDePonto::TomadaBaixa, 1000.0, 1000.0);
    let id = id_do_ponto(&m.sessao, TipoDePonto::TomadaBaixa);
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    let aviso = aviso_do_ponto(id);
    assert!(ir_ao_aviso_em(&mut m.sessao, &aviso));
    assert_eq!(
        m.sessao.planta().instalacoes(m.sessao.projeto()),
        InstalacoesNaPlanta::Forca
    );
    let itens: Vec<Item> = m.sessao.selecao().itens().collect();
    assert_eq!(itens, vec![Item::Ponto(id)]);
}

#[test]
fn ponto_que_o_seletor_mostra_nao_troca_o_seletor() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Forca);
    criar(&mut m, TipoDePonto::TomadaBaixa, 1000.0, 1000.0);
    let id = id_do_ponto(&m.sessao, TipoDePonto::TomadaBaixa);
    assert!(ir_ao_aviso_em(&mut m.sessao, &aviso_do_ponto(id)));
    assert_eq!(
        m.sessao.planta().instalacoes(m.sessao.projeto()),
        InstalacoesNaPlanta::Forca
    );
}

#[test]
fn eletroduto_seleciona_o_eletroduto_e_troca_para_a_familia_dele() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    criar(&mut m, TipoDePonto::LuzDeTeto, 1000.0, 1000.0);
    criar(&mut m, TipoDePonto::LuzDeTeto, 3000.0, 1000.0);
    sugerir_em(&mut m.sessao);
    m.quadro();
    let id = m
        .sessao
        .projeto()
        .eletrodutos()
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("eletroduto sugerido");
    mostrar(&mut m, InstalacoesNaPlanta::Forca);
    let aviso = AvisoDaEletrica {
        texto: "teste".into(),
        ponto: None,
        eletroduto: Some(id),
    };
    assert!(ir_ao_aviso_em(&mut m.sessao, &aviso));
    assert_eq!(
        m.sessao.planta().instalacoes(m.sessao.projeto()),
        InstalacoesNaPlanta::Luz
    );
    let itens: Vec<Item> = m.sessao.selecao().itens().collect();
    assert_eq!(itens, vec![Item::Eletroduto(id)]);
}

#[test]
fn nivel_sem_quadro_nao_muda_nada() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Forca);
    let sem_item = AvisoDaEletrica {
        texto: "Nível sem quadro".into(),
        ponto: None,
        eletroduto: None,
    };
    assert!(!ir_ao_aviso_em(&mut m.sessao, &sem_item));
    assert_eq!(
        m.sessao.planta().instalacoes(m.sessao.projeto()),
        InstalacoesNaPlanta::Forca
    );
    assert_eq!(m.sessao.selecao().itens().count(), 0);
    assert!(!m.mensagens().contains("Esse item não existe mais."));
}

#[test]
fn item_apagado_da_a_mensagem_e_nao_seleciona() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    let sumido = aviso_do_ponto(Id::novo());
    assert!(!ir_ao_aviso_em(&mut m.sessao, &sumido));
    assert!(m.mensagens().contains("Esse item não existe mais."));
    assert_eq!(m.sessao.selecao().itens().count(), 0);
}

#[test]
fn cache_dos_apagados_calcula_uma_vez_com_o_projeto_igual() {
    // A faixa dos eletrodutos (em Luz) consulta o cache de "há apagados": a segunda consulta, com o
    // mesmo projeto, nível e família, não refaz a conta.
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    let mut cache = CacheDosApagados::default();
    let primeira = faixa_da_planta(&m.sessao, &mut cache);
    let segunda = faixa_da_planta(&m.sessao, &mut cache);
    assert_eq!(primeira, segunda);
    assert_eq!(cache.recalculos(), 1);
}

// ------------------------------------------------------------------ lista e diálogo

#[test]
fn lista_abre_com_a_foto_e_fecha() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    criar(&mut m, TipoDePonto::LuzDeTeto, 1000.0, 1000.0);
    let mut planta = EstadoDaPlanta::default();
    abrir_lista(&mut planta, &m.sessao);
    assert_eq!(planta.lista_aberta.as_ref().map(Vec::len), Some(2));
    fechar_lista(&mut planta);
    assert!(planta.lista_aberta.is_none());
}

#[test]
fn toque_usa_o_indice_da_linha_e_nivel_sem_quadro_nao_reage() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    criar(&mut m, TipoDePonto::LuzDeTeto, 1000.0, 1000.0);
    let mut planta = EstadoDaPlanta::default();
    abrir_lista(&mut planta, &m.sessao);
    let lista = planta.lista_aberta.clone().expect("lista aberta");
    let linhas_da_tela = linhas(m.sessao.projeto(), &lista);
    // "Nível sem quadro" não tem item: a linha não é tocável.
    let sem_quadro = lista
        .iter()
        .position(|a| a.texto == "Nível sem quadro")
        .expect("aviso do nível");
    assert!(!linhas_da_tela[sem_quadro].tocavel);
    // A linha da luz leva à luz, pelo índice dela na lista.
    let luz = lista
        .iter()
        .position(|a| a.texto == "Luz sem interruptor")
        .expect("aviso da luz");
    assert!(linhas_da_tela[luz].tocavel);
    let aviso = aviso_da_linha(&planta, luz).expect("linha da luz");
    assert!(ir_ao_aviso_em(&mut m.sessao, &aviso));
    let itens: Vec<Item> = m.sessao.selecao().itens().collect();
    assert_eq!(itens, vec![Item::Ponto(aviso.ponto.expect("ponto"))]);
    assert!(aviso_da_linha(&planta, 99).is_none());
}

#[test]
fn aviso_de_dados_sem_folha_propria_vai_para_forca() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Forca);
    criar(&mut m, TipoDePonto::Dados, 1000.0, 1000.0);
    let id = id_do_ponto(&m.sessao, TipoDePonto::Dados);
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    assert!(ir_ao_aviso_em(&mut m.sessao, &aviso_do_ponto(id)));
    assert_eq!(
        m.sessao.planta().instalacoes(m.sessao.projeto()),
        InstalacoesNaPlanta::Forca
    );
}

#[test]
fn aviso_de_dados_com_folha_propria_vai_para_dados_e_tv() {
    let mut m = mesa();
    m.sessao
        .definir_dados_e_tv_em_folha_propria(true)
        .expect("liga a folha própria");
    mostrar(&mut m, InstalacoesNaPlanta::DadosETv);
    criar(&mut m, TipoDePonto::Dados, 1000.0, 1000.0);
    let id = id_do_ponto(&m.sessao, TipoDePonto::Dados);
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    assert!(ir_ao_aviso_em(&mut m.sessao, &aviso_do_ponto(id)));
    assert_eq!(
        m.sessao.planta().instalacoes(m.sessao.projeto()),
        InstalacoesNaPlanta::DadosETv
    );
}

/// Um Janela de teste de `largura` x `altura`, com a plataforma de teste da thread.
pub(crate) fn janela_de(largura: f32, altura: f32) -> Janela {
    slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
        .expect("plataforma de teste");
    let app = Janela::new().expect("janela de teste");
    app.window()
        .set_size(slint::LogicalSize::new(largura, altura));
    app.show().expect("mostra");
    app
}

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

pub(crate) fn assentar(app: &Janela) {
    for _ in 0..3 {
        slint::platform::update_timers_and_animations();
        app.window()
            .dispatch_event(slint::platform::WindowEvent::PointerMoved {
                position: slint::LogicalPosition::new(1.0, 1.0),
            });
    }
}

/// Quarenta avisos de mentira, para medir o diálogo (o texto e o lugar não importam aqui).
fn quarenta_linhas() -> ModelRc<LinhaAvisoUi> {
    let linhas: Vec<LinhaAvisoUi> = (0..40)
        .map(|i| LinhaAvisoUi {
            texto: format!("Aviso número {i}").into(),
            onde: "Tomada baixa, Sala".into(),
            tocavel: true,
        })
        .collect();
    ModelRc::new(VecModel::from(linhas))
}

/// Topo e pé do cartão do diálogo na janela de `altura` px: o `Dialogo` centraliza o cartão, com
/// altura `min(480, altura - 40)` (a altura do painel de avisos).
fn cartao_do_dialogo(altura: f32) -> (f32, f32) {
    let cartao = 480f32.min(altura - 40.0);
    let topo = (altura - cartao) / 2.0;
    (topo, topo + cartao)
}

fn caber_em_janela(largura: f32, altura: f32) {
    let app = janela_de(largura, altura);
    app.global::<AvisosDaEletricaUi>()
        .set_linhas(quarenta_linhas());
    app.global::<AvisosDaEletricaUi>().set_aberta(true);
    assentar(&app);
    let g = app.global::<AvisosDaEletricaUi>();
    let fim = g.get_fechar_y() + g.get_fechar_altura();
    assert!(
        g.get_fechar_altura() > 0.0 && fim > 0.0 && fim <= altura + 0.5,
        "o Fechar termina em {fim} px numa janela de {altura} px"
    );
    let (topo, pe) = cartao_do_dialogo(altura);
    let titulo = g.get_titulo_y();
    assert!(
        titulo >= topo && titulo < pe,
        "o título está em {titulo} px, fora do cartão ({topo} a {pe} px) em {largura}x{altura}"
    );
    assert!(
        fim <= pe + 0.5 && g.get_fechar_y() >= pe - 80.0,
        "o Fechar está em {} a {fim} px, fora dos últimos 80 px do cartão ({topo} a {pe} px) em {largura}x{altura}",
        g.get_fechar_y()
    );
}

#[test]
fn dialogo_com_quarenta_avisos_deixa_fechar_visivel_em_1366x768() {
    caber_em_janela(1366.0, 768.0);
}

#[test]
fn dialogo_com_quarenta_avisos_deixa_fechar_visivel_em_1280x720() {
    caber_em_janela(1280.0, 720.0);
}

#[test]
fn titulo_da_faixa_aparece_na_janela_inteira_e_some_na_dividida() {
    let app = janela_de(1366.0, 768.0);
    app.set_aba_ativa(0);
    let faixa = FaixaDosEletrodutos {
        modo: ACOES,
        mostra_sugerir: true,
        ..FaixaDosEletrodutos::default()
    };
    espelhar(&app, &faixa, None);
    assentar(&app);
    assert!(
        app.get_planta_eletrodutos_titulo(),
        "janela inteira: o título aparece"
    );
    app.set_dividida(true);
    espelhar(&app, &faixa, None);
    assentar(&app);
    assert!(
        !app.get_planta_eletrodutos_titulo(),
        "dividida: o título some"
    );
}

#[test]
fn cache_dos_avisos_nao_mistura_projetos_com_a_mesma_versao() {
    // Duas sessões com a mesma versão e o mesmo nível: o cache tem de refazer a conta ao trocar de projeto.
    // Duas sessões com a mesma versão e o mesmo nível: o mesmo projeto, clonado, para o nível ser o mesmo.
    let projeto = projeto_com_sala();
    let mut a = Mesa::com_projeto(projeto.clone());
    mostrar(&mut a, InstalacoesNaPlanta::Luz);
    criar(&mut a, TipoDePonto::LuzDeTeto, 1000.0, 1000.0);
    let mut b = Mesa::com_projeto(projeto);
    mostrar(&mut b, InstalacoesNaPlanta::Luz);
    criar(&mut b, TipoDePonto::TomadaBaixa, 1000.0, 1000.0);
    assert_eq!(
        a.sessao.versao_do_projeto(),
        b.sessao.versao_do_projeto(),
        "as duas sessões precisam ter a mesma versão"
    );
    let nivel_a = a
        .sessao
        .planta()
        .nivel_e_familia_dos_eletrodutos(a.sessao.projeto());
    let nivel_b = b
        .sessao
        .planta()
        .nivel_e_familia_dos_eletrodutos(b.sessao.projeto());
    assert!(
        nivel_a == nivel_b,
        "as duas sessões precisam ter o mesmo nível"
    );
    let mut cache = CacheDosAvisos::default();
    let textos_a: Vec<String> = cache
        .avisos(&a.sessao)
        .iter()
        .map(|x| x.texto.clone())
        .collect();
    let textos_b: Vec<String> = cache
        .avisos(&b.sessao)
        .iter()
        .map(|x| x.texto.clone())
        .collect();
    assert_eq!(textos_a.len(), 2, "a: {textos_a:?}");
    assert_eq!(
        textos_b,
        vec!["Nível sem quadro".to_owned()],
        "b: {textos_b:?}"
    );
}

#[test]
fn ir_ao_aviso_tira_a_selecao_anterior() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    criar(&mut m, TipoDePonto::LuzDeTeto, 1000.0, 1000.0);
    let parede = m
        .sessao
        .projeto()
        .paredes()
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("parede da sala");
    m.sessao.planta_com(|_, mundo| {
        if let Some(selecao) = mundo.selecao_do_modelo.as_deref_mut() {
            selecao.selecionar_so(Item::Parede(parede));
        }
    });
    let id = id_do_ponto(&m.sessao, TipoDePonto::LuzDeTeto);
    assert!(ir_ao_aviso_em(&mut m.sessao, &aviso_do_ponto(id)));
    let itens: Vec<Item> = m.sessao.selecao().itens().collect();
    assert_eq!(itens, vec![Item::Ponto(id)]);
}

#[test]
fn escolher_o_mesmo_percurso_nao_repete_a_mensagem() {
    let mut m = mesa();
    mostrar(&mut m, InstalacoesNaPlanta::Luz);
    criar(&mut m, TipoDePonto::LuzDeTeto, 1000.0, 1000.0);
    criar(&mut m, TipoDePonto::LuzDeTeto, 3000.0, 1000.0);
    sugerir_em(&mut m.sessao);
    m.quadro();
    let id = m
        .sessao
        .projeto()
        .eletrodutos()
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("eletroduto sugerido");
    m.sessao.planta_com(|_, mundo| {
        if let Some(selecao) = mundo.selecao_do_modelo.as_deref_mut() {
            selecao.selecionar_so(Item::Eletroduto(id));
        }
    });
    let antes = m.mensagens();
    escolher_percurso_em(&mut m.sessao, "Teto");
    assert_eq!(
        m.mensagens(),
        antes,
        "o percurso que já está não repete a mensagem"
    );
}

#[test]
fn regravar_percurso_devolve_a_caixa_ao_valor_da_faixa() {
    let app = janela_de(1366.0, 768.0);
    app.set_planta_eletrodutos_percurso(2);
    let faixa = FaixaDosEletrodutos {
        percurso_atual: 0,
        ..FaixaDosEletrodutos::default()
    };
    regravar_percurso(&app, &faixa);
    assert_eq!(app.get_planta_eletrodutos_percurso(), 0);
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

#[test]
fn esc_e_fechar_chamam_fechar_com_o_dialogo_na_frente() {
    let app = janela_de(1366.0, 768.0);
    let vezes = Rc::new(Cell::new(0));
    {
        let vezes = vezes.clone();
        app.global::<AvisosDaEletricaUi>()
            .on_fechar(move || vezes.set(vezes.get() + 1));
    }
    app.global::<AvisosDaEletricaUi>()
        .set_linhas(quarenta_linhas());
    app.global::<AvisosDaEletricaUi>().set_aberta(true);
    assentar(&app);
    app.window()
        .dispatch_event(slint::platform::WindowEvent::KeyPressed {
            text: "\u{1b}".into(),
        });
    assentar(&app);
    assert_eq!(vezes.get(), 1, "o Esc chega ao diálogo");
    let g = app.global::<AvisosDaEletricaUi>();
    clique(
        &app,
        g.get_fechar_x_direita() - 20.0,
        g.get_fechar_y() + g.get_fechar_altura() / 2.0,
    );
    assert_eq!(
        vezes.get(),
        2,
        "o clique em Fechar chega ao diálogo, por cima da tela"
    );
}

/// A faixa dividida (a metade da tela em 1366x768) com `n` avisos no botão: o conteúdo cabe.
fn faixa_dividida_cabe_com(n: i32) {
    let app = janela_de(1366.0, 768.0);
    app.set_aba_ativa(0);
    app.set_dividida(true);
    app.set_planta_eletrodutos_avisos(n);
    let faixa = FaixaDosEletrodutos {
        modo: ACOES,
        mostra_sugerir: true,
        ..FaixaDosEletrodutos::default()
    };
    espelhar(&app, &faixa, None);
    assentar(&app);
    let largura = app.get_planta_eletrodutos_largura();
    let desejada = app.get_planta_eletrodutos_largura_desejada();
    assert!(
        desejada <= largura + 0.5,
        "com {n} avisos, a faixa pede {desejada} px e tem {largura} px"
    );
}

#[test]
fn faixa_dividida_cabe_com_doze_avisos() {
    faixa_dividida_cabe_com(12);
}

#[test]
fn faixa_dividida_cabe_com_cento_e_vinte_avisos() {
    faixa_dividida_cabe_com(120);
}
