//! Testes do painel "Modelo do arquiteto" (B3a-b). As funções de texto (data, medidas, conta, estado, lugar vazio e
//! aviso de escondido) são puras. Os testes de janela usam a janela de 1280 x 620 e uma sessão de verdade, com um
//! GLB inventado (dois armários, com porta e gaveta dentro do A, um sem nome e um nó sem geometria). Cada callback da
//! global `ModeloArquitetoUi` chama `aplicar_acao` e depois `espelhar_sessao`, como o programa faz.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use editor::blocos_do_arquiteto::LinhaDeBloco;
use editor::sessao::TirarDoArquiteto;
use editor::{DadosDaRemessa, Sessao};
use importador::Opcoes;
use importador::candidatas::Triangulo;
use importador::cena::{CenaBruta, Eixo, Formato, Malha, NoBruto, montar};
use importador::escrita_glb::escrever_glb;
use importador::recursos::SemRecursos;
use modelo::{Id, Remessa};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, LogicalSize, Model, SharedString, VecModel};
use vista3d::exportacao::png::{FormatoPng, codificar_png, textos_padrao};

use crate::modelo_arquiteto_ui::{
    Acao, EstadoDoPainel, aplicar_acao, conta_texto, data_texto, detalhe_texto, escondido_texto,
    espelhar_sessao, estado_texto, frase, linha_da_tela, linhas_da_tela, medidas_texto,
    montagens_da_lista, vazio_texto,
};
use crate::movel_ui::testes::{catalogo, pedido_do_ponto};
use crate::{EncaixeUi, Janela, LinhaBlocoUi, ModeloArquitetoUi};
use editor::PontoDePartida;

// ---- Funções de texto (puras) ----

#[test]
fn a_data_gravada_aparece_como_dia_mes_ano() {
    assert_eq!(data_texto("2026-03-12"), "12/03/2026");
}

#[test]
fn a_data_fora_do_formato_sai_como_esta() {
    assert_eq!(data_texto("12/03/2026"), "12/03/2026");
    assert_eq!(data_texto("2026-3-12"), "2026-3-12");
    assert_eq!(data_texto("2026-03-1x"), "2026-03-1x");
    assert_eq!(data_texto(""), "");
}

#[test]
fn o_detalhe_junta_data_e_quem_mandou_sem_de_se_vazio() {
    assert_eq!(
        detalhe_texto("2026-03-12", "Fulano"),
        "12/03/2026, de Fulano"
    );
    assert_eq!(detalhe_texto("2026-03-12", "   "), "12/03/2026");
    assert_eq!(detalhe_texto("", "Fulano"), "de Fulano");
    assert_eq!(detalhe_texto("", ""), "");
}

#[test]
fn as_medidas_saem_inteiras_com_ponto_de_milhar() {
    assert_eq!(medidas_texto([2400.0, 600.0, 720.0]), "2.400 × 600 × 720");
    assert_eq!(medidas_texto([2399.6, 0.4, 0.0]), "2.400 × 0 × 0");
    assert_eq!(medidas_texto([12345.0, 1.0, 2.0]), "12.345 × 1 × 2");
}

#[test]
fn a_conta_dos_marcados_e_curta_e_tem_plural() {
    assert_eq!(conta_texto(0), "Nenhum marcado");
    assert_eq!(conta_texto(1), "1 marcado");
    assert_eq!(conta_texto(12), "12 marcados");
    assert_eq!(conta_texto(1200), "1.200 marcados");
}

/// A recusa vira frase (maiúscula e ponto) só ao ser gravada; vazio fica vazio; pontuação final não ganha outra.
#[test]
fn a_recusa_vira_frase_com_maiuscula_e_ponto() {
    assert_eq!(
        frase("este bloco não existe no modelo do arquiteto"),
        "Este bloco não existe no modelo do arquiteto."
    );
    assert_eq!(frase(""), "");
    assert_eq!(
        frase("Já está marcado: Gaveta. Desmarque antes."),
        "Já está marcado: Gaveta. Desmarque antes."
    );
    assert_eq!(frase("Pronto!"), "Pronto!");
    assert_eq!(frase("ok?"), "Ok?");
}

/// Enter e Esc na busca pedem o teclado de volta (o callback da global); digitar uma letra não pede.
#[test]
fn enter_e_esc_na_busca_pedem_o_teclado_e_a_letra_nao() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    // A caixa da busca só ganha posição depois que o Slint monta o painel (o `init` dela).
    assentar(&t.app);
    clicar(&t.app, ui.get_busca_x() + 20.0, ui.get_busca_y() + 15.0);
    teclado(&t.app, "x");
    assert_eq!(
        ui.get_busca().as_str(),
        "x",
        "o clique pôs o foco na busca (caixa em {}, {})",
        ui.get_busca_x(),
        ui.get_busca_y()
    );
    assert_eq!(t.saidas.get(), 0, "digitar uma letra não pede o teclado");
    teclado(&t.app, Key::Return);
    assert_eq!(t.saidas.get(), 1, "Enter pede o teclado");
    teclado(&t.app, Key::Escape);
    assert_eq!(t.saidas.get(), 2, "Esc pede o teclado");
    assert_eq!(ui.get_busca().as_str(), "x", "o texto da busca fica");
}

/// Com o quadro de tirar aberto, a busca some e o teclado volta à vista; ao fechar o quadro, volta de novo.
#[test]
fn a_busca_some_com_o_quadro_de_tirar_e_o_teclado_volta_a_vista() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    assentar(&t.app);
    clicar(&t.app, ui.get_busca_x() + 20.0, ui.get_busca_y() + 15.0);
    teclado(&t.app, "x");
    assert_eq!(t.saidas.get(), 0, "digitar uma letra não pede o teclado");
    t.app
        .global::<crate::EncaixeUi>()
        .set_confirmando_tirar(true);
    assentar(&t.app);
    assert_eq!(
        t.saidas.get(),
        1,
        "o quadro de tirar abre: a busca some e o teclado volta"
    );
    t.app
        .global::<crate::EncaixeUi>()
        .set_confirmando_tirar(false);
    assentar(&t.app);
    assert_eq!(
        t.saidas.get(),
        2,
        "o quadro de tirar fecha: o teclado volta"
    );
}

/// A recusa some quando o projeto muda (o Ctrl+Z do que causou o conflito) e quando a busca muda.
#[test]
fn a_recusa_some_com_o_desfazer_e_com_a_busca() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    ui.invoke_seta(bloco_de(&t, "Armário A"));
    ui.invoke_marcar(bloco_de(&t, "Armário A"), true);
    ui.invoke_marcar(bloco_de(&t, "Gaveta"), true);
    assert!(!ui.get_recusa().is_empty(), "o conflito aparece");
    t.s.borrow_mut().desfazer();
    t.espelhar();
    assert!(ui.get_recusa().is_empty(), "desfazer tira a recusa");
    ui.invoke_marcar(bloco_de(&t, "Armário A"), true);
    ui.invoke_marcar(bloco_de(&t, "Gaveta"), true);
    assert!(!ui.get_recusa().is_empty(), "o conflito volta");
    ui.invoke_buscar("Gaveta".into());
    assert!(ui.get_recusa().is_empty(), "buscar tira a recusa");
}

/// Com o painel aberto e a remessa, a referência aparece; dentro da edição do móvel ela some (A2), e volta ao sair.
#[test]
fn a_remessa_do_painel_nao_vale_dentro_da_edicao_do_movel() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    let encaixe = t.app.global::<EncaixeUi>();
    ui.invoke_alternar();
    t.s.borrow_mut()
        .inserir_movel_de_partida(&pedido_do_ponto(PontoDePartida::Balcao), &catalogo())
        .expect("móvel de teste");
    t.espelhar();
    assert!(
        encaixe.get_referencia(),
        "com o painel aberto e a remessa, a referência aparece"
    );
    let abriu = t.s.borrow_mut().entrar_na_edicao_do_movel();
    assert!(abriu, "o móvel selecionado abre a edição");
    t.espelhar();
    assert!(
        !encaixe.get_referencia(),
        "dentro da edição do móvel, a remessa do painel não vale"
    );
    t.s.borrow_mut().sair_da_edicao_do_movel();
    t.espelhar();
    assert!(
        encaixe.get_referencia(),
        "ao sair da edição do móvel, a remessa volta"
    );
}

/// O corpo de uma função do código, do `fn` até a função seguinte (como em `encaixe_teste.rs`).
fn corpo_de<'a>(codigo: &'a str, assinatura: &str) -> &'a str {
    let inicio = codigo
        .find(assinatura)
        .unwrap_or_else(|| panic!("{assinatura} não existe"));
    let resto = &codigo[inicio..];
    let fim = resto[1..].find("\nfn ").map_or(resto.len(), |i| i + 1);
    &resto[..fim]
}

/// Prova de fonte (A3): toda ação do painel menos a busca devolve o teclado à vista 3D, depois de soltar o estado.
#[test]
fn toda_acao_do_painel_menos_a_busca_devolve_o_foco_depois_do_estado() {
    let codigo = include_str!("modelo_arquiteto_ui.rs");
    let fazer = corpo_de(codigo, "fn fazer_no_programa(");
    assert!(fazer.contains("Acao::Buscar(_)"), "a busca fica de fora");
    assert!(
        fazer.contains("devolver_foco(ctx)"),
        "as outras ações devolvem o foco"
    );
    assert_eq!(
        codigo.matches("app.invoke_focar_vista();").count(),
        1,
        "só devolver_foco chama o foco"
    );
    assert!(
        corpo_de(codigo, "pub fn ligar(").contains("on_sair_da_busca"),
        "Enter e Esc na busca ligam o callback"
    );
}

/// Prova de fonte (A8): a sincronização espelha o painel, e a ligação do encaixe liga o painel.
#[test]
fn o_painel_e_espelhado_na_sincronizacao_e_ligado_pelo_encaixe() {
    let main = include_str!("main.rs");
    assert!(
        corpo_de(main, "fn sincronizar(").contains("modelo_arquiteto_ui::espelhar("),
        "sincronizar espelha o painel"
    );
    let encaixe = include_str!("encaixe_ui.rs");
    assert!(
        corpo_de(encaixe, "pub fn ligar(").contains("crate::modelo_arquiteto_ui::ligar("),
        "o encaixe liga o painel"
    );
}

#[test]
fn o_estado_da_remessa_segue_a_ordem_sem_desenho_encaixe_trava() {
    assert_eq!(estado_texto(false, false, false), "sem desenho");
    assert_eq!(estado_texto(false, true, true), "sem desenho");
    assert_eq!(estado_texto(true, false, false), "ainda não encaixado");
    assert_eq!(estado_texto(true, true, true), "travado");
    assert_eq!(estado_texto(true, true, false), "destravado");
}

#[test]
fn a_lista_vazia_diz_o_que_falhou() {
    assert_eq!(vazio_texto("", false, 0), "");
    assert_eq!(
        vazio_texto("cadeira", false, 0),
        "Nenhum bloco com esse nome."
    );
    assert_eq!(
        vazio_texto("", true, 0),
        "Nenhum bloco marcado ainda. Marque os que a marcenaria vai fazer."
    );
    assert_eq!(
        vazio_texto("cadeira", true, 0),
        "Nenhum bloco com esse nome."
    );
    assert_eq!(vazio_texto("cadeira", false, 3), "");
}

#[test]
fn o_aviso_de_escondido_muda_no_realista() {
    assert_eq!(
        escondido_texto(false),
        "O modelo do arquiteto está escondido. Ligue em Exibir para clicar nele."
    );
    assert_eq!(
        escondido_texto(true),
        "No Realista o modelo do arquiteto não aparece. Troque o modo para clicar nele."
    );
}

// ---- A sessão e a janela de teste ----

struct Plataforma(Instant);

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

/// A janela principal no tamanho dado (pixels lógicos), com a plataforma de teste da thread.
fn janela_de(largura: f32, altura: f32) -> Janela {
    // Um teste pode montar duas janelas na mesma thread: a plataforma já posta serve para as duas.
    let _ = slint::platform::set_platform(Box::new(Plataforma(Instant::now())));
    let app = Janela::new().expect("janela de teste");
    app.window().set_size(LogicalSize::new(largura, altura));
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

const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

/// Translação (mm), sem giro.
fn em(x: f64, y: f64, z: f64) -> [f64; 16] {
    let mut m = IDENTIDADE;
    m[12] = x;
    m[13] = y;
    m[14] = z;
    m
}

/// Uma caixa de `dx` x `dy` x `dz` mm, com um canto na origem.
fn caixa(dx: f64, dy: f64, dz: f64) -> Vec<Triangulo> {
    let v = [
        [0.0, 0.0, 0.0],
        [dx, 0.0, 0.0],
        [dx, dy, 0.0],
        [0.0, dy, 0.0],
        [0.0, 0.0, dz],
        [dx, 0.0, dz],
        [dx, dy, dz],
        [0.0, dy, dz],
    ];
    let faces = [
        [0, 1, 2],
        [0, 2, 3],
        [4, 6, 5],
        [4, 7, 6],
        [0, 4, 5],
        [0, 5, 1],
        [1, 5, 6],
        [1, 6, 2],
        [2, 6, 7],
        [2, 7, 3],
        [3, 7, 4],
        [3, 4, 0],
    ];
    faces
        .iter()
        .map(|f| Triangulo {
            posicoes: [v[f[0]], v[f[1]], v[f[2]]],
            uvs: None,
            material: None,
            uv_para_veio: true,
        })
        .collect()
}

fn no(nome: Option<&str>, filhos: Vec<usize>, matriz: [f64; 16], malha: Option<usize>) -> NoBruto {
    NoBruto {
        nome: nome.map(Into::into),
        filhos,
        matriz_local: matriz,
        malha,
        extras: None,
    }
}

fn cena_para_glb(nos: Vec<NoBruto>, malhas: Vec<Malha>) -> Vec<u8> {
    let bruta = CenaBruta {
        formato: Formato::Glb,
        nos,
        raizes: vec![0],
        malhas,
        materiais: vec![],
        texturas: vec![],
        mm_por_unidade: 1.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Z,
        avisos: vec![],
        ocorrencias: vec![],
        gerador: Some("TesteModeloDoArquiteto".into()),
        extras: None,
    };
    let cena = montar(bruta, &Opcoes::default()).expect("montar a cena");
    escrever_glb(&cena).expect("escrever o GLB")
}

fn malha_de(i: usize, triangulos: Vec<Triangulo>) -> Malha {
    Malha {
        nome: Some(format!("Malha {i}")),
        triangulos,
        extras: None,
    }
}

/// O modelo do arquiteto inventado. Nós: 0 raiz, 1 grupo, 2 Armário A (com 6 Porta e 7 Gaveta dentro), 3 Armário B,
/// 4 armário sem nome, 5 Vazio (sem geometria).
fn glb_do_arquiteto() -> Vec<u8> {
    let nos = vec![
        no(Some("Raiz"), vec![1], IDENTIDADE, None),
        no(Some("Grupo"), vec![2, 3, 4, 5], IDENTIDADE, None),
        no(Some("Armário A"), vec![6, 7], em(0.0, 0.0, 0.0), Some(0)),
        no(Some("Armário B"), vec![], em(2000.0, 0.0, 0.0), Some(1)),
        no(None, vec![], em(4000.0, 0.0, 0.0), Some(2)),
        no(Some("Vazio"), vec![], em(6000.0, 0.0, 0.0), None),
        no(Some("Porta"), vec![], em(600.0, 10.0, 0.0), Some(3)),
        no(Some("Gaveta"), vec![], em(10.0, 10.0, 10.0), Some(4)),
    ];
    let malhas = vec![
        caixa(600.0, 600.0, 720.0),
        caixa(600.0, 400.0, 720.0),
        caixa(500.0, 500.0, 500.0),
        caixa(20.0, 580.0, 700.0),
        caixa(580.0, 200.0, 150.0),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, t)| malha_de(i, t))
    .collect();
    cena_para_glb(nos, malhas)
}

/// Um grupo com `n` blocos (cada um com a mesma caixa pequena), para medir a lista com muitos blocos.
fn glb_com_muitos_blocos(n: usize) -> Vec<u8> {
    let mut nos = vec![
        no(Some("Raiz"), vec![1], IDENTIDADE, None),
        no(Some("Grupo"), (2..2 + n).collect(), IDENTIDADE, None),
    ];
    for i in 0..n {
        nos.push(no(
            Some(&format!("Bloco {i}")),
            vec![],
            em(i as f64 * 20.0, 0.0, 0.0),
            Some(0),
        ));
    }
    cena_para_glb(nos, vec![malha_de(0, caixa(10.0, 10.0, 10.0))])
}

fn dados() -> DadosDaRemessa {
    DadosDaRemessa {
        data: "2026-03-12".into(),
        de_quem: "Escritório Exemplo".into(),
        observacao: String::new(),
    }
}

/// Uma sessão com a vista de teste (a tela de 1000 x 700 pixels).
fn sessao_nova() -> Sessao {
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 700.0);
    s
}

/// Importa um GLB como remessa do arquiteto.
fn importar(s: &mut Sessao, nome: &str, bytes: &[u8]) -> Id<Remessa> {
    let imp = s
        .preparar_importacao(bytes, nome, &SemRecursos)
        .expect("preparar");
    s.confirmar_importacao_do_arquiteto(&imp, &dados())
        .expect("importar do arquiteto")
        .remessa
        .expect("remessa criada")
}

/// A tela de teste: a janela de verdade, com a sessão e o painel num `Rc<RefCell>`. Os callbacks da global chamam
/// `aplicar_acao` e `espelhar_sessao`, como o programa.
struct Tela {
    app: Janela,
    s: Rc<RefCell<Sessao>>,
    p: Rc<RefCell<EstadoDoPainel>>,
    trocas: Rc<Cell<u64>>,
    /// Quantas vezes o Enter ou o Esc da busca pediu o teclado de volta (o callback da global).
    saidas: Rc<Cell<u32>>,
}

impl Tela {
    fn nova(s: Sessao) -> Tela {
        Tela::em(s, 1280.0, 620.0)
    }

    /// A tela na janela de `largura` x `altura` (pixels lógicos).
    fn em(s: Sessao, largura: f32, altura: f32) -> Tela {
        let tela = Tela {
            app: janela_de(largura, altura),
            s: Rc::new(RefCell::new(s)),
            p: Rc::new(RefCell::new(EstadoDoPainel::default())),
            trocas: Rc::new(Cell::new(0)),
            saidas: Rc::new(Cell::new(0)),
        };
        tela.ligar();
        tela.espelhar();
        tela
    }

    /// Liga os callbacks da global aos mesmos nomes de `ligar` (`aplicar_acao`, depois `espelhar_sessao`).
    fn ligar(&self) {
        let (s, p, trocas, janela) = (
            self.s.clone(),
            self.p.clone(),
            self.trocas.clone(),
            self.app.as_weak(),
        );
        let fazer: Rc<dyn Fn(Acao)> = Rc::new(move |acao: Acao| {
            aplicar_acao(&mut s.borrow_mut(), &mut p.borrow_mut(), acao);
            if let Some(app) = janela.upgrade() {
                espelhar_sessao(&app, &mut s.borrow_mut(), &mut p.borrow_mut(), trocas.get());
                crate::encaixe_ui::espelhar(&app, &s.borrow());
            }
        });
        let ui = self.app.global::<ModeloArquitetoUi>();
        let f = fazer.clone();
        ui.on_alternar(move || f(Acao::Alternar));
        let f = fazer.clone();
        ui.on_fechar(move || f(Acao::Fechar));
        let f = fazer.clone();
        ui.on_abrir_remessa(move |i: i32| f(Acao::AbrirRemessa(i as usize)));
        let f = fazer.clone();
        ui.on_buscar(move |texto: SharedString| f(Acao::Buscar(texto.to_string())));
        let f = fazer.clone();
        ui.on_limpar_busca(move || f(Acao::LimparBusca));
        let f = fazer.clone();
        ui.on_alternar_so_marcados(move || f(Acao::AlternarSoMarcados));
        let f = fazer.clone();
        ui.on_subir(move || f(Acao::Subir));
        let f = fazer.clone();
        ui.on_seta(move |b: i32| f(Acao::Seta(b as u32)));
        let f = fazer.clone();
        ui.on_escolher(move |b: i32| f(Acao::Escolher(b as u32)));
        let f = fazer.clone();
        ui.on_marcar(move |b: i32, m: bool| f(Acao::Marcar(b as u32, m)));
        let f = fazer.clone();
        self.app
            .global::<EncaixeUi>()
            .on_ver_blocos(move || f(Acao::VerBlocos));
        let saidas = self.saidas.clone();
        ui.on_sair_da_busca(move || saidas.set(saidas.get() + 1));
    }

    /// O espelho que a sincronização do programa faz, com o número de trocas atual.
    fn espelhar(&self) {
        espelhar_sessao(
            &self.app,
            &mut self.s.borrow_mut(),
            &mut self.p.borrow_mut(),
            self.trocas.get(),
        );
        crate::encaixe_ui::espelhar(&self.app, &self.s.borrow());
    }
}

/// Uma sessão com um modelo do arquiteto, com a janela montada.
fn tela_com_um_modelo() -> Tela {
    let mut s = sessao_nova();
    importar(&mut s, "arquiteto.glb", &glb_do_arquiteto());
    Tela::nova(s)
}

/// Os nomes das linhas que a lista mostra agora.
fn nomes(t: &Tela) -> Vec<String> {
    let linhas = t.app.global::<ModeloArquitetoUi>().get_linhas();
    (0..linhas.row_count())
        .filter_map(|i| linhas.row_data(i))
        .map(|l| l.nome.to_string())
        .collect()
}

/// A linha com este nome, se a lista a mostra.
fn linha(t: &Tela, nome: &str) -> Option<LinhaBlocoUi> {
    let linhas = t.app.global::<ModeloArquitetoUi>().get_linhas();
    (0..linhas.row_count())
        .filter_map(|i| linhas.row_data(i))
        .find(|l| l.nome.as_str() == nome)
}

/// A posição, no índice da remessa única do projeto, do bloco com este nome.
fn bloco_de(t: &Tela, nome: &str) -> i32 {
    let s = t.s.borrow();
    let (remessa, _) = s.projeto().remessas().iter().next().expect("uma remessa");
    let indice = s.indice_da_remessa(remessa).expect("índice da remessa");
    indice
        .blocos
        .iter()
        .position(|b| b.nome == nome)
        .unwrap_or_else(|| panic!("bloco {nome} no índice")) as i32
}

// ---- Os testes de janela ----

/// O item do menu e o "Ver blocos" abrem; o item do menu fecha de novo; o Fechar fecha.
#[test]
fn o_menu_e_o_ver_blocos_abrem_e_o_fechar_fecha() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    assert!(ui.get_aberto(), "o item do menu abre o painel");
    ui.invoke_alternar();
    assert!(!ui.get_aberto(), "o mesmo item fecha");
    t.app.global::<EncaixeUi>().invoke_ver_blocos();
    assert!(ui.get_aberto(), "o Ver blocos abre");
    ui.invoke_fechar();
    assert!(!ui.get_aberto(), "o Fechar fecha");
}

/// Sem remessa, o item do menu fica desabilitado; com uma, habilitado.
#[test]
fn sem_remessa_o_menu_fica_desabilitado_e_com_uma_fica_habilitado() {
    let t = Tela::nova(sessao_nova());
    assert!(!t.app.get_tem_remessa_do_arquiteto());
    let t = tela_com_um_modelo();
    assert!(t.app.get_tem_remessa_do_arquiteto());
}

/// Duas remessas: a lista curta com as duas. Uma só: sem a lista, com o nome do arquivo.
#[test]
fn duas_remessas_mostram_a_lista_curta_e_uma_so_mostra_o_nome() {
    let mut s = sessao_nova();
    importar(&mut s, "primeiro.glb", &glb_do_arquiteto());
    importar(&mut s, "segundo.glb", &glb_com_muitos_blocos(2));
    let t = Tela::nova(s);
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    assert!(ui.get_varias(), "duas remessas: a lista curta");
    assert_eq!(ui.get_remessas().row_count(), 2);

    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    assert!(!ui.get_varias(), "uma remessa: sem a lista curta");
    assert_eq!(ui.get_nome().as_str(), "arquiteto.glb");
}

/// A caixinha grava na sessão (a conta mostra a marca); o desfazer (Ctrl+Z) tira a marca da tela.
#[test]
fn a_caixinha_marca_na_sessao_e_o_desfazer_desmarca_na_tela() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    ui.invoke_marcar(bloco_de(&t, "Armário B"), true);
    assert_eq!(ui.get_conta().as_str(), "1 marcado");
    assert_eq!(linha(&t, "Armário B").map(|l| l.marcado), Some(true));

    t.s.borrow_mut().desfazer();
    t.espelhar();
    assert_eq!(ui.get_conta().as_str(), "Nenhum marcado");
    assert_eq!(linha(&t, "Armário B").map(|l| l.marcado), Some(false));
}

/// Marcar o Armário A e depois a Gaveta (dentro dele) é recusado: o texto aparece e a caixinha da Gaveta fica como
/// estava. O próximo clique no painel tira a recusa.
#[test]
fn recusa_por_conflito_mostra_o_texto_e_a_caixinha_nao_muda() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    ui.invoke_seta(bloco_de(&t, "Armário A"));
    ui.invoke_marcar(bloco_de(&t, "Armário A"), true);
    ui.invoke_marcar(bloco_de(&t, "Gaveta"), true);
    assert!(!ui.get_recusa().is_empty(), "o conflito aparece no quadro");
    assert_eq!(linha(&t, "Gaveta").map(|l| l.marcado), Some(false));
    ui.invoke_seta(bloco_de(&t, "Armário B"));
    assert!(ui.get_recusa().is_empty(), "o próximo clique tira a recusa");
}

/// A busca acha pelo nome com acento; sem achar, a frase de lista vazia; limpar a busca volta a lista.
#[test]
fn busca_com_acento_acha_o_nome_e_sem_achar_diz_nada_achado() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    ui.invoke_buscar("Armário".into());
    let achados = nomes(&t);
    assert!(achados.contains(&"Armário A".to_string()));
    assert!(achados.contains(&"Armário B".to_string()));
    assert!(!achados.contains(&"Vazio".to_string()));

    ui.invoke_buscar("Inexistente".into());
    assert!(nomes(&t).is_empty());
    assert_eq!(ui.get_vazio_texto().as_str(), "Nenhum bloco com esse nome.");

    ui.invoke_limpar_busca();
    assert!(!nomes(&t).is_empty(), "limpar a busca volta a lista");
}

/// "Só os marcados" mostra só o que está marcado, em lista plana (sem seta), e a conta acompanha.
#[test]
fn so_os_marcados_mostra_so_a_marcada_e_sem_seta() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    ui.invoke_marcar(bloco_de(&t, "Armário A"), true);
    ui.invoke_alternar_so_marcados();
    assert_eq!(nomes(&t), vec!["Armário A".to_string()]);
    assert_eq!(linha(&t, "Armário A").map(|l| l.tem_filhos), Some(false));
    assert_eq!(ui.get_conta().as_str(), "1 marcado");
}

/// A seta abre e fecha os filhos sem escolher nada.
#[test]
fn a_seta_abre_e_fecha_sem_escolher() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    let antes = nomes(&t).len();
    ui.invoke_seta(bloco_de(&t, "Armário A"));
    assert!(nomes(&t).len() > antes, "a seta abre os filhos");
    assert_eq!(linha(&t, "Armário A").map(|l| l.aberto), Some(true));
    assert!(
        t.s.borrow()
            .blocos_abertos()
            .expect("aberto")
            .escolhido
            .is_none(),
        "a seta não escolhe"
    );
    ui.invoke_seta(bloco_de(&t, "Armário A"));
    assert_eq!(nomes(&t).len(), antes, "a segunda seta fecha");
}

/// A escolha feita na 3D (pela sessão, não pela lista) abre os pais do bloco e pede a rolagem até ele.
#[test]
fn escolher_pela_sessao_abre_os_pais_e_pede_a_rolagem() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    let pedidos = ui.get_pedido_de_rolar();
    let gaveta = bloco_de(&t, "Gaveta") as u32;
    t.s.borrow_mut().escolher_bloco(gaveta);
    t.espelhar();
    assert_eq!(linha(&t, "Gaveta").map(|l| l.escolhido), Some(true));
    assert_eq!(
        linha(&t, "Armário A").map(|l| l.aberto),
        Some(true),
        "o pai abre"
    );
    assert!(ui.get_pedido_de_rolar() > pedidos, "pede a rolagem");
    assert!(ui.get_linha_a_mostrar() >= 0, "diz qual linha mostrar");
}

/// A escolha feita na lista não pede rolagem (a linha já está à vista).
#[test]
fn escolher_na_lista_nao_pede_rolagem() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    ui.invoke_seta(bloco_de(&t, "Armário A"));
    let pedidos = ui.get_pedido_de_rolar();
    ui.invoke_escolher(bloco_de(&t, "Gaveta"));
    assert_eq!(
        ui.get_pedido_de_rolar(),
        pedidos,
        "a lista não pede rolagem"
    );
    assert_eq!(linha(&t, "Gaveta").map(|l| l.escolhido), Some(true));
}

/// Uma sessão nova fecha o painel; ao abrir de novo numa remessa nova, a busca e "Só os marcados" começam zerados.
#[test]
fn sessao_nova_fecha_o_painel_e_zera_a_busca() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    ui.invoke_buscar("Armário".into());
    ui.invoke_alternar_so_marcados();

    let mut nova = sessao_nova();
    importar(&mut nova, "outro.glb", &glb_do_arquiteto());
    *t.s.borrow_mut() = nova;
    t.trocas.set(t.trocas.get() + 1);
    t.espelhar();
    assert!(!ui.get_aberto(), "a sessão nova fecha o painel");

    ui.invoke_alternar();
    assert!(ui.get_aberto(), "abre na remessa nova");
    assert_eq!(ui.get_busca().as_str(), "", "a busca começa zerada");
    assert!(!ui.get_so_marcados(), "Só os marcados começa desligado");
}

/// Um espelho sem mudança não refaz a lista; uma mudança de busca refaz (o contador prova as duas coisas).
#[test]
fn espelhar_sem_mudanca_nao_refaz_a_lista() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    let antes = montagens_da_lista();
    t.espelhar();
    assert_eq!(
        montagens_da_lista(),
        antes,
        "sem mudança, a lista não é refeita"
    );
    ui.invoke_buscar("Armário".into());
    assert_eq!(
        montagens_da_lista(),
        antes + 1,
        "mudou a busca, refez a lista"
    );
}

/// Vinte mil blocos: a conversão da lista inteira e a troca do modelo cabem em menos de um segundo (em debug). Sem
/// janela e sem GLB: os blocos são inventados.
#[test]
fn vinte_mil_blocos_espelham_em_menos_de_um_segundo() {
    let linhas: Vec<LinhaDeBloco> = (0..20_000u32)
        .map(|i| LinhaDeBloco {
            bloco: i,
            nome: format!("Bloco {i}"),
            recuo: 1,
            tem_filhos: false,
            aberto: false,
            medidas: [10.0, 10.0, 10.0],
            marcado: false,
            marcado_dentro: false,
            bloqueado: false,
            escolhido: false,
        })
        .collect();
    let modelo = VecModel::<LinhaBlocoUi>::default();
    let inicio = Instant::now();
    modelo.set_vec(linhas_da_tela(&linhas, false));
    let gasto = inicio.elapsed();
    assert!(
        gasto < Duration::from_secs(1),
        "espelhar 20.000 blocos levou {gasto:?}"
    );
    assert_eq!(modelo.row_count(), 20_000);
}

/// O recuo para no sexto nível (o limite da tela); a lista plana não mostra seta; a árvore mostra.
#[test]
fn o_recuo_para_no_sexto_nivel_e_a_lista_plana_nao_tem_seta() {
    let bloco = |recuo: u32, tem_filhos: bool| LinhaDeBloco {
        bloco: 0,
        nome: "Bloco".into(),
        recuo,
        tem_filhos,
        aberto: false,
        medidas: [1.0, 1.0, 1.0],
        marcado: false,
        marcado_dentro: false,
        bloqueado: false,
        escolhido: false,
    };
    assert_eq!(linha_da_tela(&bloco(0, false), false).recuo, 0);
    assert_eq!(linha_da_tela(&bloco(6, false), false).recuo, 6);
    assert_eq!(
        linha_da_tela(&bloco(9, false), false).recuo,
        6,
        "o recuo para no sexto nível"
    );
    assert!(
        linha_da_tela(&bloco(2, true), false).tem_filhos,
        "a árvore mostra a seta"
    );
    assert!(
        !linha_da_tela(&bloco(2, true), true).tem_filhos,
        "a lista plana não mostra seta"
    );
}

/// Remessa sem desenho (tirou só o desenho): a lista mostra "sem desenho", o painel sabe disso e continua aberto.
#[test]
fn remessa_sem_desenho_aparece_e_o_painel_so_deixa_tirar() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    let remessa =
        t.s.borrow()
            .projeto()
            .remessas()
            .iter()
            .next()
            .map(|(id, _)| id)
            .expect("uma remessa");
    t.s.borrow_mut()
        .tirar_do_arquiteto(remessa, TirarDoArquiteto::SoODesenho)
        .expect("tira o desenho");
    t.espelhar();
    assert_eq!(ui.get_estado().as_str(), "sem desenho");
    assert!(
        t.app.global::<EncaixeUi>().get_sem_desenho(),
        "o painel sabe que a remessa não tem desenho"
    );
    assert!(
        ui.get_aberto(),
        "a remessa segue na lista: o painel continua aberto"
    );
}

/// Com o encaixe em curso, o painel sai da frente; quando o encaixe acaba, ele volta sozinho.
#[test]
fn encaixe_em_curso_tira_o_painel_da_frente_e_ele_volta() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    assert!(
        t.app.get_painel_do_arquiteto(),
        "com o painel aberto, ele fica na frente"
    );
    t.app.global::<EncaixeUi>().set_encaixando(true);
    assert!(
        !t.app.get_painel_do_arquiteto(),
        "com o encaixe em curso, ele sai da frente"
    );
    t.app.global::<EncaixeUi>().set_encaixando(false);
    assert!(
        t.app.get_painel_do_arquiteto(),
        "acabou o encaixe: ele volta sozinho"
    );
}

/// O aviso de escondido: com Exibir desligado, manda ligar em Exibir; no Realista, manda trocar o modo.
#[test]
fn o_modelo_escondido_mostra_o_aviso_certo() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    assert_eq!(ui.get_escondido().as_str(), "", "visível: sem aviso");
    t.s.borrow_mut().alternar_modelo_do_arquiteto();
    t.espelhar();
    assert_eq!(ui.get_escondido().as_str(), escondido_texto(false));
    t.s.borrow_mut().alternar_modelo_do_arquiteto();
    t.s.borrow_mut()
        .definir_modo_vista(vista3d::ModoVista::Realista);
    t.espelhar();
    assert_eq!(ui.get_escondido().as_str(), escondido_texto(true));
}

/// A lista de 60 blocos, com "Bloco 2" e "Bloco 3" marcados e "Bloco 55" escolhido pela 3D (a lista rola até ele).
fn capturar_lista(largura: f32, altura: f32, nome: &str) {
    let mut s = sessao_nova();
    importar(&mut s, "muitos.glb", &glb_com_muitos_blocos(60));
    let t = Tela::em(s, largura, altura);
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    ui.invoke_marcar(bloco_de(&t, "Bloco 2"), true);
    ui.invoke_marcar(bloco_de(&t, "Bloco 3"), true);
    let escolhido = bloco_de(&t, "Bloco 55") as u32;
    t.s.borrow_mut().escolher_bloco(escolhido);
    t.espelhar();
    gravar_tela(&t.app, nome);
}

/// Captura (não roda por padrão): a lista com o escolhido da 3D à vista, em 1280 x 620 e em 1920 x 1080.
#[test]
#[ignore = "captura para ver a tela: grava /tmp/blocos-*.png; rode com --ignored"]
fn captura_a_lista_com_o_escolhido_a_vista() {
    capturar_lista(1280.0, 620.0, "blocos-lista-1280x620.png");
    capturar_lista(1920.0, 1080.0, "blocos-lista-1920x1080.png");
}

/// Captura: a busca "Bloco 5", em lista plana.
#[test]
#[ignore = "captura para ver a tela: grava /tmp/blocos-*.png; rode com --ignored"]
fn captura_a_busca() {
    let mut s = sessao_nova();
    importar(&mut s, "muitos.glb", &glb_com_muitos_blocos(60));
    let t = Tela::nova(s);
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    ui.invoke_buscar("Bloco 5".into());
    gravar_tela(&t.app, "blocos-busca-1280x620.png");
}

/// Captura: a remessa sem desenho (só "Tirar da obra" no painel).
#[test]
#[ignore = "captura para ver a tela: grava /tmp/blocos-*.png; rode com --ignored"]
fn captura_a_remessa_sem_desenho() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    let remessa =
        t.s.borrow()
            .projeto()
            .remessas()
            .iter()
            .next()
            .map(|(id, _)| id)
            .expect("uma remessa");
    t.s.borrow_mut()
        .tirar_do_arquiteto(remessa, TirarDoArquiteto::SoODesenho)
        .expect("tira o desenho");
    t.espelhar();
    gravar_tela(&t.app, "blocos-sem-desenho-1280x620.png");
}

/// Captura: a recusa de marcar (a Gaveta dentro do Armário A marcado).
#[test]
#[ignore = "captura para ver a tela: grava /tmp/blocos-*.png; rode com --ignored"]
fn captura_a_recusa() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    ui.invoke_seta(bloco_de(&t, "Armário A"));
    ui.invoke_marcar(bloco_de(&t, "Armário A"), true);
    ui.invoke_marcar(bloco_de(&t, "Gaveta"), true);
    gravar_tela(&t.app, "blocos-recusa-1280x620.png");
}

/// Captura: duas remessas (a lista curta no topo do painel).
#[test]
#[ignore = "captura para ver a tela: grava /tmp/blocos-*.png; rode com --ignored"]
fn captura_duas_remessas() {
    let mut s = sessao_nova();
    importar(&mut s, "primeiro.glb", &glb_do_arquiteto());
    importar(&mut s, "segundo.glb", &glb_com_muitos_blocos(2));
    let t = Tela::nova(s);
    t.app.global::<ModeloArquitetoUi>().invoke_alternar();
    gravar_tela(&t.app, "blocos-duas-remessas-1280x620.png");
}

/// Captura: o quadro de "Tirar da obra" aberto sobre o painel.
#[test]
#[ignore = "captura para ver a tela: grava /tmp/blocos-*.png; rode com --ignored"]
fn captura_o_quadro_de_tirar() {
    let t = tela_com_um_modelo();
    t.app.global::<ModeloArquitetoUi>().invoke_alternar();
    t.app.global::<EncaixeUi>().set_confirmando_tirar(true);
    gravar_tela(&t.app, "blocos-tirar-1280x620.png");
}

/// Escolher um bloco de cima, sem pais e sem abrir nada, troca a linha escolhida: a lista é refeita.
#[test]
fn escolher_um_bloco_de_cima_troca_a_linha_escolhida() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    let armario_b = bloco_de(&t, "Armário B") as u32;
    t.s.borrow_mut().escolher_bloco(armario_b);
    t.espelhar();
    assert_eq!(linha(&t, "Armário B").map(|l| l.escolhido), Some(true));
    let armario_a = bloco_de(&t, "Armário A") as u32;
    t.s.borrow_mut().escolher_bloco(armario_a);
    t.espelhar();
    assert_eq!(linha(&t, "Armário A").map(|l| l.escolhido), Some(true));
    assert_eq!(linha(&t, "Armário B").map(|l| l.escolhido), Some(false));
}

// ---- Rolagem por clique, botão "Subir" e capturas (B3a-b, etapa 2) ----

/// Uma tela com 60 blocos ("Bloco 0" a "Bloco 59") numa remessa só.
fn tela_de_60_blocos() -> Tela {
    let mut s = sessao_nova();
    importar(&mut s, "muitos.glb", &glb_com_muitos_blocos(60));
    Tela::nova(s)
}

/// Uma tecla na janela (o texto da tecla: "\n" é o Enter), com o Slint assentado depois.
fn teclado(app: &Janela, texto: impl Into<SharedString>) {
    let text = texto.into();
    app.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    app.window()
        .dispatch_event(WindowEvent::KeyReleased { text });
    assentar(app);
}

/// Um clique do mouse no ponto (x, y) da janela: o mouse chega, aperta e solta, e depois o Slint assenta.
fn clicar(app: &Janela, x: f32, y: f32) {
    let position = slint::LogicalPosition::new(x, y);
    let button = slint::platform::PointerEventButton::Left;
    app.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    app.window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    app.window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
    assentar(app);
}

/// Clica na linha `k` da vista (0 é a primeira, de cima), no meio da largura, 6 px abaixo do alto dela.
/// A posição vem da própria lista (gravada pelo Slint), então o clique cai na linha e não na seta.
fn clicar_na_linha_da_vista(t: &Tela, k: f32) {
    let ui = t.app.global::<ModeloArquitetoUi>();
    let x = ui.get_lista_x() + ui.get_lista_largura() / 2.0;
    let y = ui.get_lista_y() + 52.0 * k + 6.0;
    clicar(&t.app, x, y);
}

/// O nome do bloco escolhido, como a lista o mostra.
fn escolhido_nome(t: &Tela) -> String {
    let linhas = t.app.global::<ModeloArquitetoUi>().get_linhas();
    (0..linhas.row_count())
        .filter_map(|i| linhas.row_data(i))
        .find(|l| l.escolhido)
        .map(|l| l.nome.to_string())
        .expect("um bloco escolhido")
}

/// O número de "Bloco N" (0 se o nome não é desse jeito).
fn numero_do_bloco(nome: &str) -> u32 {
    nome.strip_prefix("Bloco ")
        .and_then(|n| n.parse::<u32>().ok())
        .unwrap_or(0)
}

/// A lista com 60 blocos, com o painel aberto e assentado, e "Bloco 55" escolhido pela sessão: a lista rola até ele.
/// Um clique no alto da primeira linha que está à vista escolhe um bloco de número maior que 40.
#[test]
fn clique_no_alto_da_lista_depois_de_rolar_escolhe_bloco_de_numero_maior_que_40() {
    let t = tela_de_60_blocos();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    assentar(&t.app);
    let bloco = bloco_de(&t, "Bloco 55") as u32;
    t.s.borrow_mut().escolher_bloco(bloco);
    t.espelhar();
    assentar(&t.app);
    clicar_na_linha_da_vista(&t, 0.0);
    let nome = escolhido_nome(&t);
    assert!(
        numero_do_bloco(&nome) > 40,
        "depois de rolar até o 55, o alto da lista é {nome}"
    );
}

/// Tira o painel da frente com o encaixe em curso e o põe de volta: o painel nasce de novo, com a lista no alto e o
/// Timer de 10 ms que rola até `linha-a-mostrar`. A espera de 20 ms deixa o Timer vencer antes do assentar.
fn sair_e_voltar_do_encaixe(app: &Janela) {
    let encaixe = app.global::<EncaixeUi>();
    encaixe.set_encaixando(true);
    assentar(app);
    encaixe.set_encaixando(false);
    assentar(app);
    std::thread::sleep(Duration::from_millis(20));
    assentar(app);
}

/// A posição, na lista que a tela mostra, do bloco escolhido (-1 se nenhum está na lista).
fn posicao_do_escolhido(t: &Tela) -> i32 {
    let linhas = t.app.global::<ModeloArquitetoUi>().get_linhas();
    (0..linhas.row_count())
        .find(|&i| linhas.row_data(i).is_some_and(|l| l.escolhido))
        .map_or(-1, |i| i as i32)
}

/// Ao voltar do encaixe, a lista mostra o bloco escolhido (o 55 da 3D), e não o alto da lista: o clique no alto
/// depois de voltar escolhe um bloco de número maior que 40.
#[test]
fn ao_voltar_do_encaixe_a_lista_mostra_o_bloco_escolhido() {
    let t = tela_de_60_blocos();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    assentar(&t.app);
    let bloco = bloco_de(&t, "Bloco 55") as u32;
    t.s.borrow_mut().escolher_bloco(bloco);
    t.espelhar();
    assentar(&t.app);
    sair_e_voltar_do_encaixe(&t.app);
    clicar_na_linha_da_vista(&t, 0.0);
    let nome = escolhido_nome(&t);
    assert!(
        numero_do_bloco(&nome) > 40,
        "ao voltar do encaixe, o alto da lista está em {nome}"
    );
}

/// Escolhido o 55 pela sessão (a lista rola até ele) e, sem outra escolha da 3D, um clique na segunda linha da lista
/// escolhe outro bloco perto do alto. Ao voltar do encaixe, a lista mostra a linha do bloco clicado, e não a do 55.
#[test]
fn ao_voltar_do_encaixe_a_lista_mostra_o_clicado_e_nao_o_da_3d() {
    let t = tela_de_60_blocos();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    assentar(&t.app);
    let bloco55 = bloco_de(&t, "Bloco 55") as u32;
    t.s.borrow_mut().escolher_bloco(bloco55);
    t.espelhar();
    assentar(&t.app);
    clicar_na_linha_da_vista(&t, 1.0);
    let clicado = escolhido_nome(&t);
    assert_ne!(
        clicado, "Bloco 55",
        "o clique escolheu outro bloco que não o da 3D"
    );
    let posicao = posicao_do_escolhido(&t);
    assert!(posicao >= 0, "o bloco clicado está na lista");
    sair_e_voltar_do_encaixe(&t.app);
    assert_eq!(
        ui.get_linha_a_mostrar(),
        posicao,
        "ao voltar, a lista mostra a linha de {clicado}"
    );
    assert_eq!(escolhido_nome(&t), clicado, "a escolha segue a mesma");
}

/// Escolher pela sessão um bloco que já está à vista não rola a lista: o mesmo clique no mesmo ponto dá o mesmo bloco.
#[test]
fn escolher_um_bloco_ja_a_vista_nao_rola_a_lista() {
    let t = tela_de_60_blocos();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    assentar(&t.app);
    clicar_na_linha_da_vista(&t, 0.0);
    let primeiro = escolhido_nome(&t);
    clicar_na_linha_da_vista(&t, 1.0);
    assert_ne!(
        escolhido_nome(&t),
        primeiro,
        "a segunda linha é outro bloco"
    );
    let bloco = bloco_de(&t, &primeiro) as u32;
    t.s.borrow_mut().escolher_bloco(bloco);
    t.espelhar();
    assentar(&t.app);
    clicar_na_linha_da_vista(&t, 0.0);
    assert_eq!(
        escolhido_nome(&t),
        primeiro,
        "o mesmo ponto dá o mesmo bloco: a lista não rolou"
    );
}

/// No nível inicial, "Subir um nível" está apagado: clicar nele não muda nada. O clique cai no meio do botão, que fica
/// na linha das medidas, logo acima da lista (26 px de altura, 6 px de espaço), à direita.
#[test]
fn subir_um_nivel_desabilitado_nao_clica() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    assentar(&t.app);
    assert!(!ui.get_pode_subir(), "no nível inicial não dá para subir");
    let antes = nomes(&t);
    let x = ui.get_lista_x() + ui.get_lista_largura() - 12.0;
    let y = ui.get_lista_y() - 19.0;
    clicar(&t.app, x, y);
    assert_eq!(nomes(&t), antes, "o botão apagado não muda a lista");
    assert!(!ui.get_pode_subir());
    assert!(ui.get_aberto(), "o painel segue aberto");
    // Controle: dentro do Armário A (a Gaveta escolhida desce o nível até ele), o mesmo ponto tem de subir.
    let gaveta = bloco_de(&t, "Gaveta") as u32;
    assert!(
        t.s.borrow_mut().escolher_bloco(gaveta),
        "a sessão escolhe a Gaveta"
    );
    t.espelhar();
    assentar(&t.app);
    assert!(ui.get_pode_subir(), "dentro do Armário A dá para subir");
    let x = ui.get_lista_x() + ui.get_lista_largura() - 12.0;
    let y = ui.get_lista_y() - 19.0;
    clicar(&t.app, x, y);
    assert!(!ui.get_pode_subir(), "o mesmo clique sobe até o grupo");
    assert_eq!(
        escolhido_nome(&t),
        "Armário A",
        "o nível de antes vira o escolhido"
    );
}

/// Captura: o GLB com o Armário A aberto (Porta e Gaveta dentro), a Gaveta escolhida e o Armário B marcado.
fn capturar_arvore(largura: f32, altura: f32, nome: &str) {
    let mut s = sessao_nova();
    importar(&mut s, "arquiteto.glb", &glb_do_arquiteto());
    let t = Tela::em(s, largura, altura);
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    ui.invoke_seta(bloco_de(&t, "Armário A"));
    ui.invoke_marcar(bloco_de(&t, "Armário B"), true);
    ui.invoke_escolher(bloco_de(&t, "Gaveta"));
    gravar_tela(&t.app, nome);
}

/// Captura (não roda por padrão): a árvore aberta, em 1280 x 620 e em 1920 x 1080.
#[test]
#[ignore = "captura para ver a tela: grava /tmp/blocos-*.png; rode com --ignored"]
fn captura_a_arvore_aberta() {
    capturar_arvore(1280.0, 620.0, "blocos-arvore-1280x620.png");
    capturar_arvore(1920.0, 1080.0, "blocos-arvore-1920x1080.png");
}

/// Captura: o quadro de "Tirar da obra" com a remessa sem desenho (só "Tudo" e "Cancelar" no quadro).
#[test]
#[ignore = "captura para ver a tela: grava /tmp/blocos-*.png; rode com --ignored"]
fn captura_o_quadro_de_tirar_sem_desenho() {
    let t = tela_com_um_modelo();
    let ui = t.app.global::<ModeloArquitetoUi>();
    ui.invoke_alternar();
    let remessa =
        t.s.borrow()
            .projeto()
            .remessas()
            .iter()
            .next()
            .map(|(id, _)| id)
            .expect("uma remessa");
    t.s.borrow_mut()
        .tirar_do_arquiteto(remessa, TirarDoArquiteto::SoODesenho)
        .expect("tira o desenho");
    t.espelhar();
    t.app.global::<EncaixeUi>().set_confirmando_tirar(true);
    gravar_tela(&t.app, "blocos-tirar-sem-desenho-1280x620.png");
}
