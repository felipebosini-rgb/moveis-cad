//! Revisão do PR 6C (editor): M1 formato com janela fora da folha, M2 renomear tabela e desfazer,
//! M4 "100%" com o fator de escala da tela, M5 prancha sem desenho, M6 duas instâncias e as
//! tabelas, O5 a frase da linha de comando.

use editor::Sessao;
use editor::prancha::operacoes::{self, janelas_da_prancha};
use modelo::{
    Ambiente, Desenho2D, EscopoDaVista, Fase, FormatoDaPrancha, Id, LadoReferencia, Objeto,
    Orientacao, Parede, Ponto2D, PontoPlanta, Prancha, Projeto, SerieDePapel, TipoDaVista,
};

fn a4_retrato() -> FormatoDaPrancha {
    FormatoDaPrancha::Normalizado {
        serie: SerieDePapel::A4,
        orientacao: Orientacao::Retrato,
    }
}

fn a2_paisagem() -> FormatoDaPrancha {
    FormatoDaPrancha::Normalizado {
        serie: SerieDePapel::A2,
        orientacao: Orientacao::Paisagem,
    }
}

fn p(x: f64, y: f64) -> Ponto2D {
    Ponto2D::novo(x, y)
}

fn inserir<T: Objeto>(projeto: &mut Projeto, v: T) -> Id<T> {
    projeto
        .transacao("inserir", |tx| Ok(tx.inserir(v)))
        .expect("inserir")
        .0
}

fn projeto_com_parede() -> Projeto {
    let mut projeto = Projeto::novo("Casa");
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
    inserir(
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
    projeto
}

fn sessao() -> Sessao {
    let mut s = Sessao::com_projeto(projeto_com_parede());
    s.prancha_com(|e, _| {
        e.definir_hoje("2026-12-07");
        e.definir_tamanho(1200.0, 800.0);
    });
    s
}

fn planta() -> TipoDaVista {
    TipoDaVista::Planta {
        escopo: EscopoDaVista::Nivel { nivel: None },
    }
}

// ---------------------------------------------------------------------------------------
// M1
// ---------------------------------------------------------------------------------------

/// Uma A3 com duas janelas: a primeira centrada em (95, 150), a segunda em (330, 150).
fn a3_com_duas_janelas(s: &mut Sessao) -> (Id<Prancha>, [Id<modelo::Entidade2D>; 2]) {
    s.prancha_com(|e, m| {
        let prancha = e
            .criar_prancha(m, "Folha", FormatoDaPrancha::A3_PAISAGEM)
            .unwrap();
        let vista = operacoes::criar_vista(m, "Planta", 50, planta()).unwrap();
        let a = e.colocar_vista(m, vista, Some(p(95.0, 150.0))).unwrap();
        let b = e.colocar_vista(m, vista, Some(p(330.0, 150.0))).unwrap();
        (prancha, [a, b])
    })
}

#[test]
fn trocar_para_formato_menor_traz_a_janela_para_dentro_e_avisa_sem_perder_nada() {
    let mut s = sessao();
    let (prancha, [a, b]) = a3_com_duas_janelas(&mut s);
    let antes = janelas_da_prancha(s.projeto(), prancha);
    assert_eq!(antes.len(), 2);
    // A segunda janela está em x ~ 330 (A3 tem 420): em A4 retrato (210 x 297) fica fora.
    let aviso = s
        .prancha_com(|_, m| operacoes::mudar_formato(m, prancha, a4_retrato()))
        .unwrap();
    let aviso = aviso.expect("trouxe janela: avisa");
    assert!(aviso.contains("trazidas"), "{aviso}");
    let depois = janelas_da_prancha(s.projeto(), prancha);
    assert_eq!(depois.len(), 2, "nenhuma janela se perde");
    let (l, h) = a4_retrato().dimensoes();
    for j in &depois {
        let r = j.retangulo;
        assert!(
            r.x0 >= -1e-6 && r.x1 <= l + 1e-6 && r.y0 >= -1e-6 && r.y1 <= h + 1e-6,
            "janela {} fora da folha: {r:?}",
            j.numero
        );
    }
    assert_ne!(
        depois.iter().find(|j| j.id == b).unwrap().retangulo,
        antes.iter().find(|j| j.id == b).unwrap().retangulo,
        "a segunda estava fora e andou"
    );
    // Tudo num passo só: desfazer volta o formato e as janelas.
    assert_eq!(s.desfazer().as_deref(), Some("Formato da prancha"));
    let voltou = janelas_da_prancha(s.projeto(), prancha);
    assert_eq!(voltou, antes);
    assert_eq!(
        s.projeto().obter(prancha).unwrap().formato,
        FormatoDaPrancha::A3_PAISAGEM
    );
    let _ = a;
}

#[test]
fn janela_travada_fica_onde_esta_e_o_aviso_diz_quais() {
    let mut s = sessao();
    let (prancha, [a, b]) = a3_com_duas_janelas(&mut s);
    s.prancha_com(|_, m| operacoes::travar_janela(m, prancha, b, true))
        .unwrap();
    let antes = janelas_da_prancha(s.projeto(), prancha);
    let aviso = s
        .prancha_com(|_, m| operacoes::mudar_formato(m, prancha, a4_retrato()))
        .unwrap()
        .expect("avisa");
    assert!(aviso.contains("travada"), "{aviso}");
    let depois = janelas_da_prancha(s.projeto(), prancha);
    let da = |v: &[operacoes::InfoDaJanela], id| v.iter().find(|j| j.id == id).unwrap().clone();
    assert_eq!(
        da(&depois, b).retangulo,
        da(&antes, b).retangulo,
        "travada não anda"
    );
    let _ = a;
    // A montagem também avisa da janela que passa da folha.
    let montada = s.prancha_com(|e, m| e.montar(m)).unwrap();
    assert!(
        montada
            .exibicao
            .avisos
            .iter()
            .any(|a| a.mensagem.contains("passa da borda da folha")),
        "{:?}",
        montada.exibicao.avisos
    );
}

#[test]
fn trocar_para_formato_maior_nao_mexe_nas_janelas_e_nao_avisa() {
    let mut s = sessao();
    let (prancha, _) = a3_com_duas_janelas(&mut s);
    let antes = janelas_da_prancha(s.projeto(), prancha);
    let aviso = s
        .prancha_com(|_, m| operacoes::mudar_formato(m, prancha, a2_paisagem()))
        .unwrap();
    assert_eq!(aviso, None);
    assert_eq!(janelas_da_prancha(s.projeto(), prancha), antes);
}

// ---------------------------------------------------------------------------------------
// M2
// ---------------------------------------------------------------------------------------

fn prancha_com_tabela(s: &mut Sessao, tabela: &str) -> Id<Prancha> {
    let id = s.prancha_com(|e, m| {
        e.criar_prancha(m, "Folha", FormatoDaPrancha::A3_PAISAGEM)
            .unwrap()
    });
    s.prancha_com(|e, _| e.editar_tabelas(|g| g.criar(tabela)))
        .unwrap();
    s.prancha_com(|_, m| operacoes::escolher_tabela_de_penas(m, id, Some(tabela)))
        .unwrap();
    id
}

fn tabela_da(s: &Sessao, id: Id<Prancha>) -> Option<String> {
    s.projeto().obter(id).unwrap().tabela_de_penas.clone()
}

#[test]
fn renomear_a_tabela_e_desfazer_leva_a_tabela_junto_e_a_prancha_nao_se_solta() {
    let mut s = sessao();
    let id = prancha_com_tabela(&mut s, "Obra");
    s.prancha_com(|e, m| e.renomear_tabela(m, "Obra", "Da obra"))
        .unwrap();
    assert_eq!(tabela_da(&s, id).as_deref(), Some("Da obra"));
    // Desfazer o passo: a prancha volta a "Obra" e a tabela também (senão a prancha apontaria para
    // uma tabela que não existe e sairia com a padrão).
    assert_eq!(s.desfazer().as_deref(), Some("Renomear tabela de penas"));
    let montada = s.prancha_com(|e, m| {
        e.ativar(m, Some(id)).unwrap();
        e.montar(m).unwrap()
    });
    assert_eq!(tabela_da(&s, id).as_deref(), Some("Obra"));
    assert!(s.prancha().tabelas().existe("Obra"));
    assert!(!s.prancha().tabelas().existe("Da obra"));
    assert!(montada.tabela.aviso.is_none(), "{:?}", montada.tabela.aviso);
    // Refazer: tudo vai junto de novo.
    assert!(s.refazer().is_some());
    let montada = s.prancha_com(|e, m| e.montar(m)).unwrap();
    assert_eq!(tabela_da(&s, id).as_deref(), Some("Da obra"));
    assert!(s.prancha().tabelas().existe("Da obra"));
    assert!(!s.prancha().tabelas().existe("Obra"));
    assert!(montada.tabela.aviso.is_none());
}

#[test]
fn renomear_tabela_em_projeto_somente_leitura_nao_acontece() {
    let mut s = sessao();
    let id = prancha_com_tabela(&mut s, "Obra");
    s.definir_somente_leitura(true);
    let r = s.prancha_com(|e, m| e.renomear_tabela(m, "Obra", "Outra"));
    let erro = r.expect_err("somente leitura recusa");
    assert!(erro.contains("somente para leitura"), "{erro}");
    // Nem a tabela nem a prancha mudaram, e não há nada novo a gravar além da criação.
    assert!(s.prancha().tabelas().existe("Obra"));
    assert!(!s.prancha().tabelas().existe("Outra"));
    assert_eq!(tabela_da(&s, id).as_deref(), Some("Obra"));
}

// ---------------------------------------------------------------------------------------
// M4
// ---------------------------------------------------------------------------------------

#[test]
fn cem_por_cento_usa_pixels_logicos_vezes_o_fator_da_tela() {
    let mut s = sessao();
    s.prancha_com(|e, m| {
        e.criar_prancha(m, "Folha", FormatoDaPrancha::A3_PAISAGEM)
            .unwrap();
        e.definir_fator_da_tela(1.5);
        e.zoom_100();
    });
    // 100 mm de papel = 96/25,4 x 100 pixels lógicos = x 1,5 pixels físicos.
    let mm_por_px = s.prancha().visao_do_papel().escala();
    let px_por_100mm = 100.0 / mm_por_px;
    assert!(
        (px_por_100mm - 377.952_755_9 * 1.5).abs() < 0.01,
        "{px_por_100mm}"
    );
    assert!((s.prancha().zoom_em_porcento() - 100.0).abs() < 1e-6);
    // Sem escala do sistema, como antes.
    s.prancha_com(|e, _| {
        e.definir_fator_da_tela(1.0);
        e.zoom_100();
    });
    assert!((100.0 / s.prancha().visao_do_papel().escala() - 377.952_755_9).abs() < 0.01);
    // Fator ruim vale 1.
    for ruim in [0.0, -2.0, f64::NAN, f64::INFINITY, 100.0] {
        s.prancha_com(|e, _| e.definir_fator_da_tela(ruim));
        assert_eq!(s.prancha().fator_da_tela(), 1.0, "{ruim}");
    }
}

// ---------------------------------------------------------------------------------------
// M5
// ---------------------------------------------------------------------------------------

#[test]
fn prancha_sem_desenho_ganha_o_desenho_ao_abrir_o_projeto_sem_passo_e_sem_alterado() {
    let mut projeto = projeto_com_parede();
    let prancha = inserir(
        &mut projeto,
        Prancha::nova("Velha", 1, FormatoDaPrancha::A3_PAISAGEM),
    );
    assert!(projeto.vista().desenho_da_prancha(prancha).is_none());
    let mut s = Sessao::com_projeto(projeto);
    assert!(s.projeto().vista().desenho_da_prancha(prancha).is_some());
    s.prancha_com(|e, _| e.definir_tamanho(1200.0, 800.0));
    assert!(!s.alterado());
    assert!(!s.pode_desfazer());
    s.prancha_com(|e, m| e.ativar(m, Some(prancha))).unwrap();
    assert!(
        !s.alterado(),
        "abrir a aba não marca o projeto como alterado"
    );
    assert!(!s.pode_desfazer(), "abrir a aba não grava passo");
    assert!(s.tomar_registros().is_empty());
    // E dá para desenhar no papel.
    s.prancha_com(|e, m| {
        for l in ["L", "10,10", "60,10", ""] {
            e.linha_enter(m, l);
        }
    });
    assert!(s.pode_desfazer(), "a linha desenhada é um passo");
}

#[test]
fn desfazer_que_tira_o_desenho_da_prancha_aberta_larga_a_prancha_com_mensagem() {
    let mut s = sessao();
    let id = s.prancha_com(|e, m| {
        e.criar_prancha(m, "Folha", FormatoDaPrancha::A3_PAISAGEM)
            .unwrap()
    });
    let desenho = s.projeto().vista().desenho_da_prancha(id).unwrap().0;
    // O desenho some por uma operação direta (o que um desfazer de fora faria).
    s.prancha_com(|_, m| m.transacao("tirar o desenho", |tx| tx.remover::<Desenho2D>(desenho)))
        .unwrap();
    let montada = s.prancha_com(|e, m| e.montar(m));
    assert!(montada.is_none());
    assert_eq!(
        s.prancha().prancha_ativa(),
        None,
        "não aponta para o desenho que sumiu"
    );
    assert!(
        s.prancha().mensagem().contains("sem desenho"),
        "{}",
        s.prancha().mensagem()
    );
}

// ---------------------------------------------------------------------------------------
// O5
// ---------------------------------------------------------------------------------------

#[test]
fn a_linha_de_comando_da_prancha_diz_prancha_e_depois_vista_com_o_nome() {
    let mut s = sessao();
    let primeira = s
        .prancha()
        .planta()
        .linha_de_comando()
        .linhas()
        .front()
        .unwrap()
        .texto
        .clone();
    assert!(primeira.starts_with("Prancha:"), "{primeira}");
    assert!(!primeira.starts_with("Planta:"));
    let (prancha, janela) = s.prancha_com(|e, m| {
        let prancha = e
            .criar_prancha(m, "Folha", FormatoDaPrancha::A3_PAISAGEM)
            .unwrap();
        let vista = operacoes::criar_vista(m, "Elevação sul", 50, planta()).unwrap();
        let janela = e.colocar_vista(m, vista, Some(p(210.0, 150.0))).unwrap();
        (prancha, janela)
    });
    let _ = prancha;
    s.prancha_com(|e, m| e.entrar_na_vista(m, janela)).unwrap();
    let ultima = s
        .prancha()
        .planta()
        .linha_de_comando()
        .linhas()
        .back()
        .unwrap()
        .texto
        .clone();
    assert!(ultima.starts_with("Vista Elevação sul:"), "{ultima}");
    s.prancha_com(|e, m| e.sair_da_vista(m));
    let ultima = s
        .prancha()
        .planta()
        .linha_de_comando()
        .linhas()
        .back()
        .unwrap()
        .texto
        .clone();
    assert!(ultima.starts_with("Prancha:"), "{ultima}");
    // A aba Planta continua dizendo "Planta:".
    let planta_da_aba = s
        .planta()
        .linha_de_comando()
        .linhas()
        .front()
        .unwrap()
        .texto
        .clone();
    assert!(planta_da_aba.starts_with("Planta:"), "{planta_da_aba}");
}

// ---------------------------------------------------------------------------------------
// M6
// ---------------------------------------------------------------------------------------

fn nomes(s: &Sessao) -> Vec<String> {
    s.prancha()
        .tabelas()
        .da_empresa()
        .iter()
        .map(|t| t.nome.clone())
        .collect()
}

/// A "gravação" de uma instância contra um arquivo (texto) comum: lê, mescla, grava.
fn gravar(s: &mut Sessao, arquivo: &mut Option<String>) {
    let texto = s.prancha_com(|e, _| e.tomar_tabelas_para_gravar_mesclando(arquivo.as_deref()));
    if let Some(t) = texto {
        *arquivo = Some(t);
        s.prancha_com(|e, _| e.confirmar_gravacao_das_tabelas());
    }
}

#[test]
fn duas_instancias_nao_apagam_as_tabelas_uma_da_outra() {
    let mut arquivo: Option<String> = None;
    let mut a = sessao();
    let mut b = sessao();
    // As duas abriram com o arquivo vazio.
    a.prancha_com(|e, _| e.editar_tabelas(|g| g.criar("Obra 1")))
        .unwrap();
    gravar(&mut a, &mut arquivo);
    b.prancha_com(|e, _| e.editar_tabelas(|g| g.criar("Obra 2")))
        .unwrap();
    gravar(&mut b, &mut arquivo);
    // O arquivo tem as duas, e a B passou a ver a "Obra 1" também.
    let (g, avisos) = editor::prancha::GerenciadorDeTabelas::de_texto(arquivo.as_deref().unwrap());
    assert!(avisos.is_empty());
    assert!(g.existe("Obra 1") && g.existe("Obra 2"));
    assert!(nomes(&b).contains(&"Obra 1".to_owned()));
    // A apaga a "Obra 1": sai do arquivo, e a "Obra 2" (que a A nunca viu) fica.
    a.prancha_com(|e, _| e.editar_tabelas(|g| g.apagar("Obra 1")))
        .unwrap();
    gravar(&mut a, &mut arquivo);
    let (g, _) = editor::prancha::GerenciadorDeTabelas::de_texto(arquivo.as_deref().unwrap());
    assert!(!g.existe("Obra 1"), "o que a A apagou saiu");
    assert!(g.existe("Obra 2"), "o que a B gravou ficou");
    assert!(nomes(&a).contains(&"Obra 2".to_owned()));
}

#[test]
fn renomear_numa_instancia_nao_ressuscita_nem_apaga_as_da_outra() {
    let mut arquivo: Option<String> = None;
    let mut a = sessao();
    a.prancha_com(|e, _| e.editar_tabelas(|g| g.criar("Comum")))
        .unwrap();
    gravar(&mut a, &mut arquivo);
    // A B abre agora e vê "Comum".
    let mut b = sessao();
    b.prancha_com(|e, _| e.carregar_tabelas(arquivo.as_deref().unwrap()));
    // A renomeia; B cria outra, sem ter visto a renomeação.
    a.prancha_com(|e, _| e.editar_tabelas(|g| g.renomear("Comum", "Renomeada")))
        .unwrap();
    gravar(&mut a, &mut arquivo);
    b.prancha_com(|e, _| e.editar_tabelas(|g| g.criar("Da B")))
        .unwrap();
    gravar(&mut b, &mut arquivo);
    let (g, _) = editor::prancha::GerenciadorDeTabelas::de_texto(arquivo.as_deref().unwrap());
    assert!(g.existe("Renomeada") && g.existe("Da B"));
    assert!(!g.existe("Comum"), "a antiga não ressuscita");
}

#[test]
fn arquivo_estragado_no_disco_nao_impede_a_gravacao() {
    let mut arquivo = Some("{ isto não é json".to_owned());
    let mut a = sessao();
    a.prancha_com(|e, _| e.editar_tabelas(|g| g.criar("Boa")))
        .unwrap();
    gravar(&mut a, &mut arquivo);
    let (g, avisos) = editor::prancha::GerenciadorDeTabelas::de_texto(arquivo.as_deref().unwrap());
    assert!(avisos.is_empty() && g.existe("Boa"));
}

#[test]
fn gravacao_que_falha_nao_perde_a_mudanca_nem_a_mesclagem() {
    let mut arquivo: Option<String> = None;
    let mut a = sessao();
    a.prancha_com(|e, _| e.editar_tabelas(|g| g.criar("Primeira")))
        .unwrap();
    gravar(&mut a, &mut arquivo);
    a.prancha_com(|e, _| e.editar_tabelas(|g| g.criar("Segunda")))
        .unwrap();
    // A gravação falha: entrega o texto e não confirma.
    let texto = a.prancha_com(|e, _| e.tomar_tabelas_para_gravar_mesclando(arquivo.as_deref()));
    assert!(texto.is_some());
    a.prancha_com(|e, _| e.remarcar_tabelas_para_gravar());
    assert!(a.prancha().tabelas().alterado());
    gravar(&mut a, &mut arquivo);
    let (g, _) = editor::prancha::GerenciadorDeTabelas::de_texto(arquivo.as_deref().unwrap());
    assert!(g.existe("Primeira") && g.existe("Segunda"));
}
