//! Testes das instalações na tela da planta (E5c): o seletor "Instalações" da aba Planta, o painel do
//! ponto (potência, letras, altura do miolo e "Comanda..."), a faixa da Comanda, o caderno (a caixa de
//! dados e TV) e a mensagem da aba "A DEFINIR". A planta roda pela [`Mesa`]; o painel e a faixa, por uma
//! `Janela` de teste, como em `ponto_de_instalacao_teste.rs`.

use std::cell::RefCell;
use std::rc::Rc;

use editor::InstalacoesNaPlanta;
use editor::planta::ponto_tecnico::TIPOS_DE_PONTO;
use editor::planta::{Ferramenta2D, OpcaoDeVista, Verbo};
use modelo::{
    Ambiente, Comodo, Fase, Id, IdQualquer, LadoReferencia, Nivel, Parede, Ponto, PontoPlanta,
    Projeto, TipoDePonto,
};
use slint::platform::Key;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::a_definir_ui::mensagem_de_fora_da_planta;
use crate::planta_teste::{Mesa, ponto};
use crate::propriedades_objeto_ui;
use crate::saidas_arquitetura_ui::{
    TelaSaidas, linhas_da_previa, mudar_dados_e_tv_em_folha, valor_da_caixa_dados_e_tv,
};
use crate::{Janela, PropriedadesObjetoUi};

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

/// Um nível com o cômodo "Sala" (0,0)-(4000,3000) e as 4 paredes dele (como em
/// `ponto_de_instalacao_teste.rs`).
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

/// Posição (no `TIPOS_DE_PONTO`) do tipo, como a caixa do painel e a faixa a conhecem.
fn indice(tipo: TipoDePonto) -> i32 {
    TIPOS_DE_PONTO
        .iter()
        .position(|t| *t == tipo)
        .expect("tipo na lista") as i32
}

/// Cria um ponto do tipo e devolve o id. O interruptor vai na parede (no piso ele é recusado); os
/// outros tipos, no piso. O ponto fica selecionado.
fn ponto_criado_para(m: &mut Mesa, tipo: TipoDePonto) -> Id<Ponto> {
    let (x, y) = match tipo {
        TipoDePonto::Interruptor | TipoDePonto::InterruptorParalelo => (1000.0, 0.0),
        _ => (2000.0, 1500.0),
    };
    m.botao(Ferramenta2D::PontoDeInstalacao);
    m.planta.escolher_tipo_do_ponto(&mut m.sessao, indice(tipo));
    m.clicar(ponto(x, y));
    m.sessao
        .projeto()
        .pontos()
        .ids()
        .find(|id| {
            m.sessao
                .projeto()
                .pontos()
                .obter(*id)
                .is_some_and(|p| p.tipo == tipo)
        })
        .expect("um ponto criado")
}

fn opcoes_com(nomes: &[&str], atual: i32) -> Option<(Vec<String>, i32)> {
    Some((nomes.iter().map(|n| n.to_string()).collect(), atual))
}

// ---------------------------------------------------------------- 1. seletor

#[test]
fn seletor_tem_quatro_opcoes_sem_dados_em_folha() {
    let mut m = mesa();
    assert_eq!(
        m.quadro().rotulos.instalacoes,
        opcoes_com(&["Só símbolos", "Luz", "Força", "Hidráulica"], 0)
    );
}

#[test]
fn escolher_luz_muda_o_indice_para_1() {
    let mut m = mesa();
    m.planta.escolher_instalacao(&mut m.sessao, 1);
    assert_eq!(
        m.quadro().rotulos.instalacoes,
        opcoes_com(&["Só símbolos", "Luz", "Força", "Hidráulica"], 1)
    );
    assert_eq!(
        m.sessao.planta().instalacoes(m.sessao.projeto()),
        InstalacoesNaPlanta::Luz
    );
}

#[test]
fn com_dados_e_tv_em_folha_propria_sao_cinco_opcoes() {
    let mut m = mesa();
    m.sessao
        .definir_dados_e_tv_em_folha_propria(true)
        .expect("liga a folha própria");
    assert_eq!(
        m.quadro().rotulos.instalacoes,
        opcoes_com(
            &["Só símbolos", "Luz", "Força", "Dados e TV", "Hidráulica"],
            0
        )
    );
}

#[test]
fn seletor_some_no_corte_e_no_desenho_livre() {
    let mut m = mesa();
    m.planta
        .escolher_vista(&mut m.sessao, OpcaoDeVista::Corte.indice() as i32);
    assert_eq!(m.quadro().rotulos.instalacoes, None, "no corte");
    m.planta
        .escolher_vista(&mut m.sessao, OpcaoDeVista::DesenhoLivre.indice() as i32);
    assert_eq!(m.quadro().rotulos.instalacoes, None, "no desenho livre");
}

#[test]
fn indice_invalido_nao_muda_nada() {
    let mut m = mesa();
    let antes = m.quadro().rotulos.instalacoes;
    m.planta.escolher_instalacao(&mut m.sessao, 99);
    m.planta.escolher_instalacao(&mut m.sessao, -1);
    assert_eq!(m.quadro().rotulos.instalacoes, antes);
    assert_eq!(
        m.sessao.planta().instalacoes(m.sessao.projeto()),
        InstalacoesNaPlanta::SoSimbolos
    );
}

// ---------------------------------------------------------------- 2. painel do ponto

/// Rótulo da linha de potência e de letras do painel, como o Slint as decide: pela caixa.
fn linha_de_potencia(ui: &PropriedadesObjetoUi) -> bool {
    ui.get_ponto_tipos_com_potencia()
        .row_data(ui.get_ponto_tipo() as usize)
        .unwrap_or(false)
}

fn quantas_letras(ui: &PropriedadesObjetoUi) -> i32 {
    ui.get_ponto_tipos_letras()
        .row_data(ui.get_ponto_tipo() as usize)
        .unwrap_or(0)
}

fn painel(m: &Mesa) -> Janela {
    let app = janela();
    espelhar_painel(&app, m);
    app
}

fn espelhar_painel(app: &Janela, m: &Mesa) {
    propriedades_objeto_ui::preencher_tipos_do_ponto(app);
    propriedades_objeto_ui::espelhar(app, &m.sessao);
}

#[test]
fn painel_tomada_baixa_mostra_potencia_e_nao_letras() {
    let mut m = mesa();
    ponto_criado_para(&mut m, TipoDePonto::TomadaBaixa);
    let app = painel(&m);
    let ui = app.global::<PropriedadesObjetoUi>();
    assert!(linha_de_potencia(&ui));
    assert_eq!(quantas_letras(&ui), 0);
}

#[test]
fn painel_interruptor_mostra_letras_e_nao_potencia() {
    let mut m = mesa();
    ponto_criado_para(&mut m, TipoDePonto::Interruptor);
    let app = painel(&m);
    let ui = app.global::<PropriedadesObjetoUi>();
    assert!(!linha_de_potencia(&ui));
    assert_eq!(quantas_letras(&ui), 3);
}

#[test]
fn painel_luz_de_teto_mostra_potencia_e_uma_letra() {
    let mut m = mesa();
    ponto_criado_para(&mut m, TipoDePonto::LuzDeTeto);
    let app = painel(&m);
    let ui = app.global::<PropriedadesObjetoUi>();
    assert!(linha_de_potencia(&ui));
    assert_eq!(quantas_letras(&ui), 1);
}

#[test]
fn trocar_o_tipo_na_caixa_muda_as_linhas() {
    let mut m = mesa();
    ponto_criado_para(&mut m, TipoDePonto::TomadaBaixa);
    let app = painel(&m);
    let ui = app.global::<PropriedadesObjetoUi>();
    ui.set_ponto_tipo(indice(TipoDePonto::Interruptor));
    assert!(!linha_de_potencia(&ui));
    assert_eq!(quantas_letras(&ui), 3);
}

#[test]
fn aplicar_grava_600_watts_na_luz() {
    let mut m = mesa();
    let id = ponto_criado_para(&mut m, TipoDePonto::LuzDeTeto);
    let app = painel(&m);
    let ui = app.global::<PropriedadesObjetoUi>();
    ui.set_ponto_potencia("600".into());
    ui.set_ponto_letras("a".into());
    let gravado = m.sessao.propriedades_do_ponto(id).expect("o ponto");
    let lido = propriedades_objeto_ui::ler_ponto(&app, &gravado).expect("painel lido");
    m.sessao
        .aplicar_propriedades_do_ponto(id, lido)
        .expect("aplicar");
    let depois = m.sessao.propriedades_do_ponto(id).expect("o ponto");
    assert_eq!(depois.potencia_w, Some(600));
    assert_eq!(depois.comandos, vec!["a".to_owned()]);
}

#[test]
fn aplicar_grava_as_letras_do_interruptor_separadas_por_virgula() {
    let mut m = mesa();
    let id = ponto_criado_para(&mut m, TipoDePonto::Interruptor);
    let app = painel(&m);
    let ui = app.global::<PropriedadesObjetoUi>();
    ui.set_ponto_letras("a, b".into());
    let gravado = m.sessao.propriedades_do_ponto(id).expect("o ponto");
    let lido = propriedades_objeto_ui::ler_ponto(&app, &gravado).expect("painel lido");
    m.sessao
        .aplicar_propriedades_do_ponto(id, lido)
        .expect("aplicar");
    let depois = m.sessao.propriedades_do_ponto(id).expect("o ponto");
    assert_eq!(depois.comandos, vec!["a".to_owned(), "b".to_owned()]);
}

#[test]
fn potencia_que_nao_e_numero_da_aviso_e_nao_grava() {
    let mut m = mesa();
    let id = ponto_criado_para(&mut m, TipoDePonto::LuzDeTeto);
    let app = painel(&m);
    let ui = app.global::<PropriedadesObjetoUi>();
    ui.set_ponto_potencia("abc".into());
    let gravado = m.sessao.propriedades_do_ponto(id).expect("o ponto");
    let erro = propriedades_objeto_ui::ler_ponto(&app, &gravado).expect_err("abc recusado");
    assert!(erro.contains("watts"), "aviso: {erro}");
    assert_eq!(
        m.sessao
            .propriedades_do_ponto(id)
            .expect("o ponto")
            .potencia_w,
        None
    );
}

#[test]
fn campo_sem_toque_nao_cria_passo_de_desfazer() {
    let mut m = mesa();
    let id = ponto_criado_para(&mut m, TipoDePonto::LuzDeTeto);
    let mut com_potencia = m.sessao.propriedades_do_ponto(id).expect("o ponto");
    com_potencia.potencia_w = Some(600);
    m.sessao
        .aplicar_propriedades_do_ponto(id, com_potencia)
        .expect("potência 600");
    let gravado = m.sessao.propriedades_do_ponto(id).expect("o ponto");
    let app = painel(&m);
    let lido = propriedades_objeto_ui::ler_ponto(&app, &gravado).expect("painel lido");
    m.sessao
        .aplicar_propriedades_do_ponto(id, lido)
        .expect("aplicar sem mudança");
    m.sessao.desfazer();
    assert_eq!(
        m.sessao
            .propriedades_do_ponto(id)
            .expect("o ponto")
            .potencia_w,
        None,
        "o desfazer tira a potência de 600, e não o aplicar sem mudança"
    );
}

#[test]
fn potencia_escondida_se_mantem() {
    let mut m = mesa();
    let id = ponto_criado_para(&mut m, TipoDePonto::Interruptor);
    let gravado = m.sessao.propriedades_do_ponto(id).expect("o ponto");
    let app = painel(&m);
    let ui = app.global::<PropriedadesObjetoUi>();
    // A linha da potência não aparece para o interruptor; um texto qualquer nela não vale.
    ui.set_ponto_potencia("999".into());
    let lido = propriedades_objeto_ui::ler_ponto(&app, &gravado).expect("painel lido");
    assert_eq!(lido.potencia_w, gravado.potencia_w);
}

#[test]
fn letras_sem_toque_voltam_as_gravadas_quando_o_tipo_fica_menor() {
    // Interruptor com a, b, c trocado para luz de parede: o painel devolve as gravadas (o editor corta
    // para "a" ao gravar, num passo só).
    let mut m = mesa();
    let id = ponto_criado_para(&mut m, TipoDePonto::Interruptor);
    let mut com_tres = m.sessao.propriedades_do_ponto(id).expect("o ponto");
    com_tres.comandos = vec!["a".into(), "b".into(), "c".into()];
    m.sessao
        .aplicar_propriedades_do_ponto(id, com_tres)
        .expect("três letras");
    let gravado = m.sessao.propriedades_do_ponto(id).expect("o ponto");
    let app = painel(&m);
    let ui = app.global::<PropriedadesObjetoUi>();
    ui.set_ponto_tipo(indice(TipoDePonto::LuzDeParede));
    let lido = propriedades_objeto_ui::ler_ponto(&app, &gravado).expect("painel lido");
    assert_eq!(lido.comandos, vec!["a", "b", "c"]);
    let passos_antes = m.sessao.projeto().pontos().ids().count();
    m.sessao
        .aplicar_propriedades_do_ponto(id, lido)
        .expect("vira luz");
    let depois = m.sessao.propriedades_do_ponto(id).expect("o ponto");
    assert_eq!(depois.tipo, TipoDePonto::LuzDeParede);
    assert_eq!(depois.comandos, vec!["a".to_owned()]);
    assert_eq!(m.sessao.projeto().pontos().ids().count(), passos_antes);
    m.sessao.desfazer();
    let volta = m.sessao.propriedades_do_ponto(id).expect("o ponto");
    assert_eq!(volta.tipo, TipoDePonto::Interruptor, "um passo só");
    assert_eq!(volta.comandos.len(), 3);
}

// ---------------------------------------------------------------- 3. "Comanda..."

#[test]
fn comanda_em_so_simbolos_vai_para_luz_e_mantem_o_interruptor() {
    let mut m = mesa();
    let id = ponto_criado_para(&mut m, TipoDePonto::Interruptor);
    // O ponto criado já fica selecionado sozinho; um clique a mais selecionaria a parede também.
    m.esc();
    propriedades_objeto_ui::comecar_comanda_na_sessao(&mut m.sessao, &mut m.planta);
    assert_eq!(
        m.sessao.planta().instalacoes(m.sessao.projeto()),
        InstalacoesNaPlanta::Luz
    );
    assert_eq!(m.sessao.planta().comando_ativo(), Some(Verbo::Comanda));
    let selecionados: Vec<_> = m.sessao.selecao().itens().collect();
    assert!(
        selecionados.contains(&editor::Item::Ponto(id)),
        "o interruptor continua selecionado"
    );
}

#[test]
fn comanda_em_somente_leitura_nao_comeca_e_diz_o_motivo() {
    let mut m = mesa();
    ponto_criado_para(&mut m, TipoDePonto::Interruptor);
    // O ponto criado já fica selecionado sozinho; um clique a mais selecionaria a parede também.
    m.esc();
    m.sessao.definir_somente_leitura(true);
    propriedades_objeto_ui::comecar_comanda_na_sessao(&mut m.sessao, &mut m.planta);
    assert_ne!(m.sessao.planta().comando_ativo(), Some(Verbo::Comanda));
    assert!(
        m.mensagens().contains("somente para leitura"),
        "o motivo sai na linha de comando: {}",
        m.mensagens()
    );
}

// ---------------------------------------------------------------- 6. "A DEFINIR"

#[test]
fn a_definir_de_ponto_em_luz_diz_como_voltar_o_seletor() {
    let mut m = mesa();
    let id = ponto_criado_para(&mut m, TipoDePonto::Interruptor);
    m.planta.escolher_instalacao(&mut m.sessao, 1);
    assert_eq!(
        mensagem_de_fora_da_planta(&m.sessao, IdQualquer::de(id)),
        "O ponto não aparece em Luz: volte o seletor Instalações para \"Só símbolos\" e clique de novo."
    );
}

#[test]
fn a_definir_de_ponto_em_so_simbolos_e_de_parede_mantem_a_de_hoje() {
    let mut m = mesa();
    let id = ponto_criado_para(&mut m, TipoDePonto::Interruptor);
    let hoje = "O objeto não aparece na vista atual da planta: troque o nível ou o seletor da planta e clique de novo.";
    assert_eq!(
        mensagem_de_fora_da_planta(&m.sessao, IdQualquer::de(id)),
        hoje,
        "em Só símbolos"
    );
    m.planta.escolher_instalacao(&mut m.sessao, 1);
    let parede = m
        .sessao
        .projeto()
        .paredes()
        .ids()
        .next()
        .expect("uma parede");
    assert_eq!(
        mensagem_de_fora_da_planta(&m.sessao, IdQualquer::de(parede)),
        hoje,
        "parede em Luz"
    );
}

// ---------------------------------------------------------------- 4. faixa da Comanda

/// A faixa da Comanda na tela (o que o Slint mostra), depois de um quadro.
fn faixa_da_comanda(m: &mut Mesa) -> Option<(Vec<String>, i32)> {
    m.quadro().rotulos.comanda
}

/// Um interruptor na parede, na aba Planta em Luz, com a Comanda começada.
fn comanda_do_interruptor(m: &mut Mesa) -> Id<Ponto> {
    let id = ponto_criado_para(m, TipoDePonto::Interruptor);
    m.esc();
    m.planta.escolher_instalacao(&mut m.sessao, 1);
    m.planta.acionar(&mut m.sessao, Ferramenta2D::Comanda);
    id
}

#[test]
fn faixa_da_comanda_aparece_e_some_com_esc() {
    let mut m = mesa();
    comanda_do_interruptor(&mut m);
    assert_eq!(faixa_da_comanda(&mut m), opcoes_com(&["Tecla nova"], 0));
    m.esc();
    assert_eq!(faixa_da_comanda(&mut m), None);
}

#[test]
fn depois_do_clique_na_luz_a_caixa_mostra_tecla_a_e_tecla_nova_volta() {
    let mut m = mesa();
    ponto_criado_para(&mut m, TipoDePonto::LuzDeTeto);
    m.esc();
    comanda_do_interruptor(&mut m);
    m.clicar(ponto(2000.0, 1500.0));
    assert_eq!(
        faixa_da_comanda(&mut m),
        opcoes_com(&["Tecla nova", "Tecla a"], 1),
        "o primeiro clique numa luz põe a tecla a"
    );
    m.planta.escolher_tecla_da_comanda(&mut m.sessao, 0);
    assert_eq!(
        faixa_da_comanda(&mut m),
        opcoes_com(&["Tecla nova", "Tecla a"], 0),
        "Tecla nova volta para nova"
    );
}

#[test]
fn com_tres_teclas_nao_ha_tecla_nova() {
    let mut m = mesa();
    let id = ponto_criado_para(&mut m, TipoDePonto::Interruptor);
    m.esc();
    let mut com_tres = m.sessao.propriedades_do_ponto(id).expect("o ponto");
    com_tres.comandos = vec!["a".into(), "b".into(), "c".into()];
    m.sessao
        .aplicar_propriedades_do_ponto(id, com_tres)
        .expect("três letras");
    m.planta.escolher_instalacao(&mut m.sessao, 1);
    m.planta.acionar(&mut m.sessao, Ferramenta2D::Comanda);
    assert_eq!(
        faixa_da_comanda(&mut m),
        opcoes_com(&["Tecla a", "Tecla b", "Tecla c"], 0)
    );
    m.planta.escolher_tecla_da_comanda(&mut m.sessao, 1);
    assert_eq!(
        faixa_da_comanda(&mut m),
        opcoes_com(&["Tecla a", "Tecla b", "Tecla c"], 1)
    );
}

// ---------------------------------------------------------------- 5. caderno

#[test]
fn marcar_dados_e_tv_grava_na_hora_e_a_previa_tem_a_folha() {
    let mut m = mesa();
    ponto_criado_para(&mut m, TipoDePonto::Dados);
    m.esc();
    let mut tela = TelaSaidas::caderno(cad2d::caderno::OpcoesDoCaderno::default());
    mudar_dados_e_tv_em_folha(&mut m.sessao, &mut tela, true);
    assert!(m.sessao.projeto().meta().dados_e_tv_em_folha_propria);
    assert!(tela.mensagem.is_empty(), "sem erro: {}", tela.mensagem);
    let linhas = linhas_da_previa(&tela.previa);
    assert!(
        linhas.iter().any(|l| l.contains("Dados e TV")),
        "a prévia tem a folha Dados e TV: {linhas:?}"
    );
    m.sessao.desfazer();
    assert!(
        !m.sessao.projeto().meta().dados_e_tv_em_folha_propria,
        "um passo só"
    );
}

#[test]
fn caderno_em_somente_leitura_mostra_o_motivo_e_a_caixa_volta() {
    let mut m = mesa();
    m.sessao.definir_somente_leitura(true);
    let mut tela = TelaSaidas::caderno(cad2d::caderno::OpcoesDoCaderno::default());
    mudar_dados_e_tv_em_folha(&mut m.sessao, &mut tela, true);
    assert!(!m.sessao.projeto().meta().dados_e_tv_em_folha_propria);
    assert!(
        !valor_da_caixa_dados_e_tv(&m.sessao),
        "a caixa volta ao valor do projeto"
    );
    assert!(
        tela.mensagem.contains("somente para leitura"),
        "mensagem: {}",
        tela.mensagem
    );
}

// ---------------------------------------------------------------- correções da revisão (rodada 1)

/// Deixa o Slint processar a janela (como `assentar` em `ponto_de_instalacao_teste.rs`).
fn assentar(app: &Janela) {
    for _ in 0..3 {
        slint::platform::update_timers_and_animations();
        app.window()
            .dispatch_event(slint::platform::WindowEvent::PointerMoved {
                position: slint::LogicalPosition::new(1.0, 1.0),
            });
    }
}

#[test]
fn miolo_do_ponto_tem_280_px_visiveis_em_1366x768_com_e_sem_aviso() {
    let mut m = mesa();
    ponto_criado_para(&mut m, TipoDePonto::TomadaBaixa);
    let app = janela();
    propriedades_objeto_ui::preencher_tipos_do_ponto(&app);
    propriedades_objeto_ui::espelhar(&app, &m.sessao);
    app.global::<PropriedadesObjetoUi>().set_aberto(true);
    assentar(&app);
    let _ = app.window().take_snapshot();
    assentar(&app);
    let altura = app
        .global::<PropriedadesObjetoUi>()
        .get_altura_miolo_ponto();
    assert!(altura >= 280.0, "miolo visível: {altura} px");
    app.global::<PropriedadesObjetoUi>()
        .set_aviso("Há mudança não aplicada. Use Aplicar para gravá-la.".into());
    assentar(&app);
    let _ = app.window().take_snapshot();
    let com_aviso = app
        .global::<PropriedadesObjetoUi>()
        .get_altura_miolo_ponto();
    assert!(com_aviso >= 280.0, "miolo com aviso: {com_aviso} px");
}

#[test]
fn pto_ativo_e_comanda_nunca_ao_mesmo_tempo() {
    let mut m = mesa();
    m.botao(Ferramenta2D::PontoDeInstalacao);
    let r = m.quadro().rotulos;
    assert!(r.ponto_novo.is_some());
    assert_eq!(r.comanda, None);
    m.esc();
    ponto_criado_para(&mut m, TipoDePonto::Interruptor);
    m.esc();
    m.planta.escolher_instalacao(&mut m.sessao, 1);
    m.planta.acionar(&mut m.sessao, Ferramenta2D::Comanda);
    let r = m.quadro().rotulos;
    assert!(r.comanda.is_some());
    assert_eq!(r.ponto_novo, None);
}

#[test]
fn dados_e_tv_em_vigor_com_folha_desligada_vira_forca() {
    let mut m = mesa();
    m.sessao
        .definir_dados_e_tv_em_folha_propria(true)
        .expect("liga a folha");
    m.planta.escolher_instalacao(&mut m.sessao, 3);
    assert_eq!(
        m.sessao.planta().instalacoes(m.sessao.projeto()),
        InstalacoesNaPlanta::DadosETv
    );
    m.sessao
        .definir_dados_e_tv_em_folha_propria(false)
        .expect("desliga a folha");
    assert_eq!(
        m.quadro().rotulos.instalacoes,
        opcoes_com(&["Só símbolos", "Luz", "Força", "Hidráulica"], 2)
    );
}

#[test]
fn seletor_fica_vazio_na_elevacao() {
    let mut m = mesa();
    m.planta.escolher_vista(
        &mut m.sessao,
        OpcaoDeVista::Elevacao(editor::planta::Cardinal::Norte).indice() as i32,
    );
    assert_eq!(m.quadro().rotulos.instalacoes, None);
}

#[test]
fn espelhar_leva_o_seletor_e_a_faixa_as_janelas() {
    let mut m = mesa();
    m.planta.escolher_instalacao(&mut m.sessao, 1);
    let r = m.quadro().rotulos;
    let app = janela();
    crate::planta_ui::espelhar(&app, &r, None, &mut 0);
    assert_eq!(app.get_planta_instalacoes().row_count(), 4);
    assert_eq!(app.get_planta_instalacao(), 1);
    assert!(!app.get_planta_comanda_ativa());
    ponto_criado_para(&mut m, TipoDePonto::Interruptor);
    m.esc();
    m.planta.acionar(&mut m.sessao, Ferramenta2D::Comanda);
    let r = m.quadro().rotulos;
    crate::planta_ui::espelhar(&app, &r, None, &mut 0);
    assert!(app.get_planta_comanda_ativa());
    assert_eq!(app.get_planta_teclas_da_comanda().row_count(), 1);
    assert_eq!(app.get_planta_tecla_da_comanda(), 0);
}

#[test]
fn comanda_com_mudanca_nao_aplicada_e_recusada_e_a_aba_nao_muda() {
    let mut m = mesa();
    let id = ponto_criado_para(&mut m, TipoDePonto::Interruptor);
    m.esc();
    let app = janela();
    propriedades_objeto_ui::preencher_tipos_do_ponto(&app);
    propriedades_objeto_ui::espelhar(&app, &m.sessao);
    app.global::<PropriedadesObjetoUi>().set_aberto(true);
    app.global::<PropriedadesObjetoUi>()
        .set_ponto_letras("a".into());
    m.sessao.abas_mut().selecionar(editor::Aba::Vista3d);
    assert!(propriedades_objeto_ui::ponto_com_mudanca_nao_aplicada(
        &app, &m.sessao
    ));
    let passo = propriedades_objeto_ui::passo_do_botao_comanda(true, m.sessao.abas());
    assert_eq!(passo, propriedades_objeto_ui::PassoDoBotaoComanda::Recusar);
    assert_eq!(
        m.sessao.abas().ativa(),
        editor::Aba::Vista3d,
        "a aba não muda"
    );
    assert_ne!(m.sessao.planta().comando_ativo(), Some(Verbo::Comanda));
    assert_eq!(
        m.sessao
            .propriedades_do_ponto(id)
            .expect("o ponto")
            .comandos
            .len(),
        0
    );
}

#[test]
fn botao_comanda_leva_a_planta_partindo_do_3d_e_da_prancha() {
    use propriedades_objeto_ui::PassoDoBotaoComanda as P;
    let mut m = mesa();
    m.sessao.abas_mut().selecionar(editor::Aba::Vista3d);
    assert_eq!(
        propriedades_objeto_ui::passo_do_botao_comanda(false, m.sessao.abas()),
        P::IrParaPlanta
    );
    m.sessao.abas_mut().selecionar(editor::Aba::Prancha);
    assert_eq!(
        propriedades_objeto_ui::passo_do_botao_comanda(false, m.sessao.abas()),
        P::IrParaPlanta
    );
    m.sessao.abas_mut().selecionar(editor::Aba::Planta);
    assert_eq!(
        propriedades_objeto_ui::passo_do_botao_comanda(false, m.sessao.abas()),
        P::Comecar
    );
    m.sessao.abas_mut().selecionar(editor::Aba::Vista3d);
    m.sessao.abas_mut().dividir();
    assert_eq!(
        propriedades_objeto_ui::passo_do_botao_comanda(false, m.sessao.abas()),
        P::Comecar,
        "dividida: a planta já aparece"
    );
}

#[test]
fn comanda_recusada_na_sessao_nao_deixa_a_planta_em_luz() {
    let mut m = mesa();
    ponto_criado_para(&mut m, TipoDePonto::Interruptor);
    m.esc();
    m.sessao.definir_somente_leitura(true);
    propriedades_objeto_ui::comecar_comanda_na_sessao(&mut m.sessao, &mut m.planta);
    assert_eq!(
        m.sessao.planta().instalacoes(m.sessao.projeto()),
        InstalacoesNaPlanta::SoSimbolos,
        "a Comanda recusada não deixa a planta em Luz"
    );
}

// ---------------------------------------------------------------- foco da faixa da Comanda

type Log<T> = Rc<RefCell<Vec<T>>>;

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

/// A faixa da Comanda na aba Planta (dividida ou não), com a caixa "Tecla" mostrando "Tecla nova".
fn faixa_da_comanda_na_tela(app: &Janela, dividida: bool) -> Log<i32> {
    app.set_aba_ativa(0);
    app.set_dividida(dividida);
    app.set_planta_teclas_da_comanda(ModelRc::new(VecModel::from(vec![SharedString::from(
        "Tecla nova",
    )])));
    app.set_planta_tecla_da_comanda(0);
    app.set_planta_comanda_ativa(true);
    let escolhas: Log<i32> = Rc::default();
    {
        let e = escolhas.clone();
        app.on_planta_escolher_tecla_comanda(move |i| e.borrow_mut().push(i));
    }
    app.on_planta_tecla(|_, _, _, _| false);
    assentar(app);
    escolhas
}

fn meio_da_caixa_da_comanda(app: &Janela) -> (f32, f32) {
    (
        app.get_planta_comanda_caixa_x() + 20.0,
        app.get_planta_comanda_caixa_y() + 16.0,
    )
}

#[test]
fn faixa_da_comanda_esc_fecha_a_lista_e_o_segundo_devolve_o_teclado() {
    let app = janela();
    faixa_da_comanda_na_tela(&app, false);
    let (x, y) = meio_da_caixa_da_comanda(&app);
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
fn faixa_da_comanda_clique_no_fundo_devolve_o_teclado() {
    let app = janela();
    faixa_da_comanda_na_tela(&app, false);
    let (fx, fy) = (
        app.get_planta_comanda_faixa_x(),
        app.get_planta_comanda_faixa_y(),
    );
    clique(&app, fx + 3.0, fy + 20.0);
    tecla(&app, "x");
    assert_eq!(app.get_planta_linha_texto().as_str(), "x");
}

#[test]
fn faixa_da_comanda_dividida_com_foco_na_caixa_marca_a_planta() {
    let app = janela();
    faixa_da_comanda_na_tela(&app, true);
    let (x, y) = meio_da_caixa_da_comanda(&app);
    clique(&app, x, y);
    assert!(app.get_planta_linha_com_foco());
}

#[test]
fn comanda_que_termina_com_o_foco_na_caixa_devolve_o_teclado() {
    let app = janela();
    faixa_da_comanda_na_tela(&app, false);
    let (x, y) = meio_da_caixa_da_comanda(&app);
    clique(&app, x, y);
    app.set_planta_comanda_ativa(false);
    assentar(&app);
    tecla(&app, "x");
    assert_eq!(app.get_planta_linha_texto().as_str(), "x");
}

#[test]
fn rotulos_sem_dados_de_planta_nao_mostram_os_seletores() {
    // Caminho da aba Prancha: `rotulos_da_planta` com os dados vazios (`DadosDosRotulos::default`).
    let mut m = mesa();
    m.planta.escolher_instalacao(&mut m.sessao, 1);
    let r = crate::planta_ui::rotulos_da_planta(
        m.sessao.planta(),
        false,
        crate::planta_ui::DadosDosRotulos::default(),
    );
    assert_eq!(r.instalacoes, None);
    assert_eq!(r.comanda, None);
}

#[test]
fn aplicar_fica_na_linha_de_botoes_e_o_clique_chama_aplicar_ponto() {
    let mut m = mesa();
    ponto_criado_para(&mut m, TipoDePonto::TomadaBaixa);
    let app = janela();
    propriedades_objeto_ui::preencher_tipos_do_ponto(&app);
    propriedades_objeto_ui::espelhar(&app, &m.sessao);
    app.global::<PropriedadesObjetoUi>().set_aberto(true);
    assentar(&app);
    let _ = app.window().take_snapshot();
    assentar(&app);
    let ui = app.global::<PropriedadesObjetoUi>();
    let (x, y, altura) = (
        ui.get_linha_botoes_x(),
        ui.get_linha_botoes_y(),
        ui.get_linha_botoes_altura(),
    );
    assert!(altura > 0.0, "a linha de botões foi medida");
    assert!(
        y + altura <= 768.0,
        "a linha de botões cabe na janela: {y} + {altura}"
    );
    let chamadas: Log<()> = Rc::default();
    {
        let c = chamadas.clone();
        ui.on_aplicar_ponto(move || c.borrow_mut().push(()));
    }
    // "Aplicar" é o primeiro botão da linha: o clique no começo dela o acerta.
    clique(&app, x + 20.0, y + altura / 2.0);
    assert_eq!(chamadas.borrow().len(), 1, "o clique chamou aplicar-ponto");
}

#[test]
fn a_caixa_tecla_chama_o_callback_com_o_indice_escolhido() {
    let app = janela();
    let escolhas = faixa_da_comanda_na_tela(&app, false);
    app.set_planta_teclas_da_comanda(ModelRc::new(VecModel::from(vec![
        SharedString::from("Tecla nova"),
        SharedString::from("Tecla a"),
    ])));
    app.set_planta_tecla_da_comanda(0);
    assentar(&app);
    let (x, y) = meio_da_caixa_da_comanda(&app);
    clique(&app, x, y);
    tecla(&app, Key::DownArrow);
    tecla(&app, Key::Return);
    assert_eq!(
        *escolhas.borrow(),
        vec![1],
        "a caixa escolhe a segunda tecla"
    );
}
