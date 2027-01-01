//! Os testes da tela da foto final: a conta do pedido, as mensagens, os callbacks e o encerramento.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use modelo::Id;

use super::*;

struct Plataforma(Instant);

impl slint::platform::Platform for Plataforma {
    fn create_window_adapter(
        &self,
    ) -> Result<Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
        use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }

    fn duration_since_start(&self) -> Duration {
        self.0.elapsed()
    }
}

/// Uma janela de teste. A plataforma só pode ser ajustada uma vez por thread: se já foi, segue.
fn janela() -> Janela {
    let _ = slint::platform::set_platform(Box::new(Plataforma(Instant::now())));
    Janela::new().expect("janela de teste")
}

pub(super) fn entrada(
    camera: CameraVista,
    programa: Option<PathBuf>,
    qualidade: Qualidade,
) -> Entrada {
    Entrada {
        cena: CenaVista::default(),
        camera,
        realista: OpcoesRealista {
            exposicao_ev: 9.0,
            ..OpcoesRealista::default()
        },
        sem_sombra: vec![ReferenciaObjeto::Decoracao { malha: Id::novo() }],
        so_para_a_camera: Vec::new(),
        escolhas: Escolhas {
            qualidade,
            tamanho: 1,
            proporcao: false,
            tipo: Tipo::Foto,
            comodo: None,
        },
        vista: (1000, 500),
        destino: PathBuf::from("/x/foto.png"),
        programa,
        titulo: String::new(),
    }
}

pub(super) fn perspectiva() -> CameraVista {
    CameraVista {
        projecao: Projecao::Perspectiva {
            campo_de_visao: 60.0,
        },
        ..CameraVista::default()
    }
}

#[test]
fn a_qualidade_da_amostras_e_a_padrao_vem_marcada() {
    assert_eq!(Qualidade::Rapida.amostras(), 32);
    assert_eq!(Qualidade::Padrao.amostras(), 128);
    assert_eq!(Qualidade::Alta.amostras(), 512);
    assert_eq!(Qualidade::default(), Qualidade::Padrao);
    assert_eq!(Qualidade::do_indice(0), Qualidade::Rapida);
    assert_eq!(Qualidade::do_indice(1), Qualidade::Padrao);
    assert_eq!(Qualidade::do_indice(2), Qualidade::Alta);
    assert_eq!(Qualidade::do_indice(9), Qualidade::Padrao);
    assert_eq!(Qualidade::do_indice(-1), Qualidade::Padrao);
    assert_eq!(Qualidade::Alta.indice(), 2);
}

#[test]
fn a_porcentagem_e_a_parte_inteira() {
    assert_eq!(porcentagem(0.0), 0);
    assert_eq!(porcentagem(0.42), 42);
    assert_eq!(porcentagem(0.999), 99);
    assert_eq!(porcentagem(1.0), 100);
    assert_eq!(porcentagem(1.7), 100);
    assert_eq!(porcentagem(-0.2), 0);
    assert_eq!(porcentagem(f32::NAN), 0);
}

#[test]
fn o_tempo_que_falta_segue_a_conta_do_contrato() {
    // t=30 s, p=0,25: 90 s de falta, que sobem para 2 minutos.
    assert_eq!(
        texto_do_tempo(Duration::from_secs(30), 0.25),
        "faltam cerca de 2 min"
    );
    // Sem estimativa antes de 5% e de 10 s.
    assert_eq!(
        texto_do_tempo(Duration::from_secs(30), 0.0),
        "calculando o tempo"
    );
    assert_eq!(
        texto_do_tempo(Duration::from_secs(30), 0.04),
        "calculando o tempo"
    );
    assert_eq!(
        texto_do_tempo(Duration::from_secs(5), 0.5),
        "calculando o tempo"
    );
    // Pronto, ou até 60 s de falta.
    assert_eq!(
        texto_do_tempo(Duration::from_secs(30), 1.0),
        "falta menos de 1 min"
    );
    assert_eq!(
        texto_do_tempo(Duration::from_secs(60), 0.5),
        "falta menos de 1 min"
    );
    // Minutos, e horas a partir de 60 min: t=600 s, p=0,1 dá 5400 s de falta.
    assert_eq!(
        texto_do_tempo(Duration::from_secs(60), 0.05),
        "faltam cerca de 19 min"
    );
    assert_eq!(
        texto_do_tempo(Duration::from_secs(600), 0.1),
        "faltam cerca de 1 h 30 min"
    );
    assert_eq!(
        texto_do_tempo(Duration::from_secs(600), 0.04),
        "calculando o tempo"
    );
    assert_eq!(
        texto_do_tempo(Duration::from_secs(30), f32::NAN),
        "calculando o tempo"
    );
}

#[test]
fn a_duracao_e_a_faixa_e_o_fim_com_o_texto_do_contrato() {
    assert_eq!(texto_da_duracao(Duration::from_secs(45)), "45 s");
    assert_eq!(texto_da_duracao(Duration::from_secs(130)), "2 min 10 s");
    assert_eq!(
        texto_da_faixa(Tipo::Foto, 1920, 1080, Duration::from_secs(30), 0.25),
        "Foto final 1920 × 1080: 25%, faltam cerca de 2 min"
    );
    assert_eq!(
        texto_do_fim(
            Tipo::Foto,
            Path::new("/tmp/pasta/foto.png"),
            1920,
            1080,
            Duration::from_secs(130)
        ),
        "Foto final gravada em /tmp/pasta/foto.png (1920 × 1080, 2 min 10 s)."
    );
}

#[test]
fn o_andamento_vira_a_faixa_na_ordem_do_contrato() {
    let mut inicio = None;
    assert_eq!(
        texto_do_andamento(Tipo::Foto, Andamento::Preparando, 640, 360, &mut inicio),
        ("Preparando a foto final…".to_owned(), 0.0)
    );
    assert_eq!(
        texto_do_andamento(Tipo::Foto, Andamento::Limpando, 640, 360, &mut inicio),
        ("Limpando o ruído…".to_owned(), 1.0)
    );
    assert_eq!(
        texto_do_andamento(Tipo::Foto, Andamento::Gravando, 640, 360, &mut inicio),
        ("Gravando…".to_owned(), 1.0)
    );
    // O primeiro render marca o começo; sem tempo decorrido, ainda não há estimativa.
    let (texto, fracao) = texto_do_andamento(
        Tipo::Foto,
        Andamento::Renderizando(0.0),
        640,
        360,
        &mut inicio,
    );
    assert_eq!(texto, "Foto final 640 × 360: 0%, calculando o tempo");
    assert_eq!(fracao, 0.0);
    assert!(inicio.is_some());
}

#[test]
fn o_resultado_mostra_o_caminho_os_avisos_o_ceu_e_as_falhas() {
    let foto = FotoPronta {
        caminho: PathBuf::from("/x/foto.png"),
        avisos: vec!["Luz fora da cena.".to_owned()],
        duracao: Duration::from_secs(130),
        pagina: Pagina::Nenhuma,
    };
    let texto = texto_do_resultado(
        Tipo::Foto,
        Ok(foto),
        640,
        360,
        Some("Bloco suspeito."),
        None,
        Some("O céu ainda carrega."),
    );
    assert!(
        texto.starts_with("Foto final gravada em /x/foto.png (640 × 360, 2 min 10 s)"),
        "{texto}"
    );
    assert!(texto.contains("Luz fora da cena."), "{texto}");
    assert!(texto.contains("O céu ainda carrega."), "{texto}");
    assert!(texto.ends_with("Bloco suspeito."), "{texto}");
    assert_eq!(
        texto_do_resultado(
            Tipo::Foto,
            Err(Falha::Cancelada),
            640,
            360,
            None,
            None,
            None
        ),
        "Foto final cancelada."
    );
    assert!(
        texto_do_resultado(
            Tipo::Foto,
            Err(Falha::SemImagem),
            640,
            360,
            None,
            None,
            None
        )
        .contains("sem gerar a imagem")
    );
}

#[test]
fn o_resumo_traz_o_tamanho_e_a_frase_do_contrato() {
    assert_eq!(
        resumo_da_foto(1920, 1080),
        "1920 × 1080 px. Calculada no processador. O tempo depende do computador e da cena."
    );
}

#[test]
fn o_pedido_leva_as_amostras_o_tamanho_a_limpeza_e_a_semente() {
    for qualidade in [Qualidade::Rapida, Qualidade::Padrao, Qualidade::Alta] {
        let e = entrada(perspectiva(), Some(PathBuf::from("/x/render")), qualidade);
        let pedido = montar_pedido(e).expect("o pedido");
        assert_eq!(pedido.opcoes.saida.amostras, qualidade.amostras());
    }
    let e = entrada(
        perspectiva(),
        Some(PathBuf::from("/x/render")),
        Qualidade::Padrao,
    );
    let sem_sombra = e.sem_sombra.clone();
    let realista = format!("{:?}", e.realista);
    let pedido = montar_pedido(e).expect("o pedido");
    // O tamanho é o de "Exportar imagem" (índice 1, sem proporção da vista).
    assert_eq!(
        (pedido.opcoes.saida.largura, pedido.opcoes.saida.altura),
        imagem_ui::tamanho_escolhido(1, false, (1000, 500))
    );
    assert!(pedido.opcoes.saida.limpar_ruido);
    assert_eq!(pedido.opcoes.saida.semente, 1);
    assert_eq!(pedido.opcoes.sem_sombra, sem_sombra);
    assert_eq!(pedido.opcoes.realista.exposicao_ev, 9.0);
    // A exposição e o resto do Realista são os da vista, como estão.
    assert_eq!(format!("{:?}", pedido.opcoes.realista), realista);
    assert_eq!(pedido.opcoes.nome, "foto");
    assert_eq!(pedido.destino, PathBuf::from("/x/foto.png"));
    assert_eq!(pedido.programa, PathBuf::from("/x/render"));
}

#[test]
fn a_vista_paralela_e_o_programa_sumido_sao_recusados_com_o_motivo() {
    let ortogonal = CameraVista {
        projecao: Projecao::Ortogonal { altura: 1000.0 },
        ..CameraVista::default()
    };
    let r = montar_pedido(entrada(
        ortogonal,
        Some(PathBuf::from("/x/render")),
        Qualidade::Padrao,
    ));
    assert_eq!(r.err(), Some(Motivo::Paralela));
    let r = montar_pedido(entrada(perspectiva(), None, Qualidade::Padrao));
    assert_eq!(r.err(), Some(Motivo::SemPrograma));
}

#[test]
fn cancelar_pede_a_parada_e_mostra_cancelando() {
    let app = janela();
    let foto = EstadoDaFoto::default();
    pedir_cancelamento(&app, &foto);
    assert!(foto.cancelar.load(Ordering::Relaxed));
    let g = app.global::<FotoFinal>();
    assert!(g.get_cancelando());
    assert_eq!(g.get_faixa().as_str(), "Cancelando…");
}

#[test]
fn um_andamento_atrasado_nao_apaga_cancelando() {
    let app = janela();
    let g = app.global::<FotoFinal>();
    g.set_cancelando(true);
    g.set_faixa("Cancelando…".into());
    andamento_na_faixa(
        &app,
        "Foto final 640 × 360: 40%, faltam cerca de 1 min".into(),
        0.4,
    );
    assert_eq!(g.get_faixa().as_str(), "Cancelando…");
    g.set_cancelando(false);
    andamento_na_faixa(
        &app,
        "Foto final 640 × 360: 40%, faltam cerca de 1 min".into(),
        0.4,
    );
    assert_eq!(
        g.get_faixa().as_str(),
        "Foto final 640 × 360: 40%, faltam cerca de 1 min"
    );
}

#[test]
fn os_callbacks_do_global_recebem_os_argumentos_de_cada_botao() {
    let app = janela();
    let g = app.global::<FotoFinal>();
    let chamadas = Rc::new(RefCell::new(Vec::<String>::new()));
    {
        let c = Rc::clone(&chamadas);
        g.on_abrir(move || c.borrow_mut().push("abrir".to_owned()));
    }
    {
        let c = Rc::clone(&chamadas);
        g.on_escolhas(move |q, t, p| c.borrow_mut().push(format!("escolhas {q} {t} {p}")));
    }
    {
        let c = Rc::clone(&chamadas);
        g.on_confirmar(move |q, t, p| c.borrow_mut().push(format!("confirmar {q} {t} {p}")));
    }
    {
        let c = Rc::clone(&chamadas);
        g.on_fechar(move || c.borrow_mut().push("fechar".to_owned()));
    }
    {
        let c = Rc::clone(&chamadas);
        g.on_cancelar(move || c.borrow_mut().push("cancelar".to_owned()));
    }
    {
        let c = Rc::clone(&chamadas);
        g.on_dispensar(move || c.borrow_mut().push("dispensar".to_owned()));
    }
    g.invoke_abrir();
    g.invoke_escolhas(0, 2, true);
    g.invoke_confirmar(2, 3, false);
    g.invoke_fechar();
    g.invoke_cancelar();
    g.invoke_dispensar();
    assert_eq!(
        chamadas.borrow().as_slice(),
        [
            "abrir",
            "escolhas 0 2 true",
            "confirmar 2 3 false",
            "fechar",
            "cancelar",
            "dispensar",
        ]
    );
}

#[test]
fn um_pânico_da_foto_zera_ocupada_e_a_mensagem_e_a_do_contrato() {
    let ocupada = AtomicBool::new(true);
    let resultado = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _guarda = GuardaDeOcupada(&ocupada);
        panic!("falha de teste");
    }));
    assert!(resultado.is_err());
    assert!(!ocupada.load(Ordering::Relaxed));
    assert_eq!(
        FALHA_DO_PROGRAMA,
        "A foto final parou por um erro do programa. Tente de novo."
    );
}

#[test]
fn o_destino_ganha_png_como_na_exportacao_de_imagem() {
    assert_eq!(
        destino_da_foto(Path::new("/x/sala")),
        PathBuf::from("/x/sala.png")
    );
    assert_eq!(
        destino_da_foto(Path::new("/x/sala.jpg")),
        PathBuf::from("/x/sala.jpg.png")
    );
    assert_eq!(
        destino_da_foto(Path::new("/x/foto-final.png")),
        PathBuf::from("/x/foto-final.png")
    );
}

#[test]
fn encerrar_sem_foto_em_andamento_nao_espera_nada() {
    let mut foto = EstadoDaFoto::default();
    let inicio = Instant::now();
    encerrar(&mut foto);
    assert!(foto.cancelar.load(Ordering::Relaxed));
    assert!(inicio.elapsed() < Duration::from_millis(500));
}

#[test]
fn o_aviso_do_ceu_so_aparece_quando_ele_ainda_carrega() {
    assert_eq!(
        aviso_para_o_ceu(true),
        Some(imagem_ui::AVISO_DO_CEU_CARREGANDO)
    );
    assert_eq!(aviso_para_o_ceu(false), None);
}

#[test]
fn reabrir_com_o_motivo_mantem_as_escolhas_e_explica() {
    let app = janela();
    let escolhas = Escolhas {
        qualidade: Qualidade::Rapida,
        tamanho: 2,
        proporcao: true,
        tipo: Tipo::Foto,
        comodo: None,
    };
    reabrir_com(&app, Motivo::SemPrograma, escolhas);
    let g = app.global::<FotoFinal>();
    assert!(g.get_dialogo());
    assert!(g.get_sem_programa());
    assert_eq!(g.get_qualidade(), 0);
    assert_eq!(g.get_tamanho(), 2);
    assert!(g.get_proporcao_vista());
    reabrir_com(&app, Motivo::Paralela, escolhas);
    assert!(g.get_dialogo());
    assert_eq!(g.get_aviso_paralela().as_str(), AVISO_PARALELA);
}

#[test]
fn encerrar_espera_a_foto_que_obedece_ao_cancelamento() {
    let cancelar = Arc::new(AtomicBool::new(false));
    let do_trabalho = Arc::clone(&cancelar);
    let acabou = Arc::new(AtomicBool::new(false));
    let do_acabou = Arc::clone(&acabou);
    let (thread, terminou) = lancar(
        Arc::new(AtomicBool::new(true)),
        move || {
            while !do_trabalho.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(5));
            }
            do_acabou.store(true, Ordering::Relaxed);
            String::new()
        },
        |_| {},
    )
    .expect("a thread de teste");
    let mut foto = EstadoDaFoto {
        ocupada: Arc::new(AtomicBool::new(false)),
        cancelar,
        thread: Some(thread),
        terminou: Some(terminou),
        comodos_360: Vec::new(),
        escolhido_360: None,
        pagina: Arc::default(),
    };
    let inicio = Instant::now();
    encerrar(&mut foto);
    assert!(
        inicio.elapsed() < ESPERA_AO_FECHAR,
        "{:?}",
        inicio.elapsed()
    );
    assert!(acabou.load(Ordering::Relaxed));
}

#[test]
fn encerrar_volta_em_ate_1_5_s_com_a_foto_presa() {
    let (thread, terminou) = lancar(
        Arc::new(AtomicBool::new(true)),
        || {
            std::thread::sleep(Duration::from_secs(4));
            String::new()
        },
        |_| {},
    )
    .expect("a thread de teste");
    let mut foto = EstadoDaFoto {
        ocupada: Arc::new(AtomicBool::new(false)),
        cancelar: Arc::new(AtomicBool::new(false)),
        thread: Some(thread),
        terminou: Some(terminou),
        comodos_360: Vec::new(),
        escolhido_360: None,
        pagina: Arc::default(),
    };
    let inicio = Instant::now();
    encerrar(&mut foto);
    let gasto = inicio.elapsed();
    assert!(gasto >= Duration::from_millis(900), "{gasto:?}");
    assert!(gasto < Duration::from_millis(1500), "{gasto:?}");
}

#[test]
fn uma_foto_que_entra_em_panico_de_verdade_zera_ocupada_e_entrega_a_mensagem() {
    let ocupada = Arc::new(AtomicBool::new(true));
    let (entrega, recebido) = mpsc::channel::<String>();
    let (thread, _terminou) = lancar(
        Arc::clone(&ocupada),
        || -> String { panic!("pânico de teste") },
        move |texto| {
            let _ = entrega.send(texto);
        },
    )
    .expect("a thread de teste");
    thread
        .join()
        .expect("a thread não deve cair fora da guarda");
    assert!(!ocupada.load(Ordering::Relaxed));
    assert_eq!(recebido.recv().expect("a mensagem"), FALHA_DO_PROGRAMA);
}

#[test]
fn a_frase_tem_maiuscula_e_ponto() {
    assert_eq!(frase("luz fora da cena"), "Luz fora da cena.");
    assert_eq!(frase("  Bloco suspeito.  "), "Bloco suspeito.");
    assert_eq!(frase("Pronto!"), "Pronto!");
    assert_eq!(frase(""), "");
}

#[test]
fn o_aviso_do_ceu_acompanha_todo_andamento_como_frase_separada() {
    let texto = com_aviso(
        "Preparando a foto final…".to_owned(),
        Some("O céu carrega."),
    );
    assert_eq!(texto, "Preparando a foto final… O céu carrega.");
    assert_eq!(com_aviso("Gravando…".to_owned(), None), "Gravando…");
}

#[test]
fn depois_da_limpeza_um_andamento_de_render_atrasado_nao_volta() {
    let mut limpando = false;
    assert!(andamento_visivel(&Andamento::Preparando, &mut limpando));
    assert!(andamento_visivel(
        &Andamento::Renderizando(0.5),
        &mut limpando
    ));
    assert!(andamento_visivel(&Andamento::Limpando, &mut limpando));
    assert!(!andamento_visivel(
        &Andamento::Renderizando(0.9),
        &mut limpando
    ));
    assert!(andamento_visivel(&Andamento::Gravando, &mut limpando));
}

/// Um clique de mouse no ponto (x, y) da janela, como a mão de quem usa.
pub(super) fn clicar(app: &Janela, x: f32, y: f32) {
    let position = slint::LogicalPosition::new(x, y);
    let button = slint::platform::PointerEventButton::Left;
    app.window()
        .dispatch_event(slint::platform::WindowEvent::PointerMoved { position });
    app.window()
        .dispatch_event(slint::platform::WindowEvent::PointerPressed { position, button });
    app.window()
        .dispatch_event(slint::platform::WindowEvent::PointerReleased { position, button });
    slint::platform::update_timers_and_animations();
}

/// Varre a área (x0 a x1, y0 a y1) com cliques a cada `passo` px. Os botões que ela acerta respondem.
pub(super) fn varrer(app: &Janela, (x0, x1): (f32, f32), (y0, y1): (f32, f32), passo: f32) {
    let mut y = y0;
    while y <= y1 {
        let mut x = x0;
        while x <= x1 {
            clicar(app, x, y);
            x += passo;
        }
        y += passo;
    }
}

/// Uma janela de 1366 × 768, como a da varredura dos avisos da elétrica.
pub(super) fn janela_de_1366() -> Janela {
    let app = janela();
    app.window()
        .set_size(slint::LogicalSize::new(1366.0, 768.0));
    app.show().expect("mostrar a janela de teste");
    app
}

/// Grava, em texto e na ordem, o que os callbacks do diálogo devolvem.
pub(super) fn gravar_chamadas(app: &Janela) -> Rc<RefCell<Vec<String>>> {
    let chamadas = Rc::new(RefCell::new(Vec::new()));
    let g = app.global::<FotoFinal>();
    {
        let c = Rc::clone(&chamadas);
        g.on_escolhas(move |q, t, p| c.borrow_mut().push(format!("escolhas {q} {t} {p}")));
    }
    {
        let c = Rc::clone(&chamadas);
        g.on_confirmar(move |q, t, p| c.borrow_mut().push(format!("confirmar {q} {t} {p}")));
    }
    {
        let c = Rc::clone(&chamadas);
        g.on_fechar(move || c.borrow_mut().push("fechar".to_owned()));
    }
    {
        let c = Rc::clone(&chamadas);
        g.on_trocar_tipo(move |t| c.borrow_mut().push(format!("trocar-tipo {t}")));
    }
    {
        let c = Rc::clone(&chamadas);
        g.on_trocar_comodo(move |i| c.borrow_mut().push(format!("trocar-comodo {i}")));
    }
    chamadas
}

#[test]
fn clicar_no_dialogo_manda_a_escolha_de_cada_botao() {
    let app = janela_de_1366();
    let g = app.global::<FotoFinal>();
    let chamadas = gravar_chamadas(&app);
    g.set_dialogo(true);
    g.set_sem_programa(false);
    g.set_aviso_paralela("".into());
    // O cartão fica no centro da janela de 1366 × 768: a varredura cobre o miolo dele.
    varrer(&app, (400.0, 966.0), (120.0, 650.0), 6.0);
    let chamadas = chamadas.borrow();
    // Varrendo de cima para a esquerda, a primeira vez que cada qualidade aparece segue a ordem 0, 1, 2.
    let mut qualidades: Vec<&str> = Vec::new();
    for c in chamadas.iter().filter(|c| c.starts_with("escolhas ")) {
        let q = c.split_whitespace().nth(1).expect("a qualidade");
        if !qualidades.contains(&q) {
            qualidades.push(q);
        }
    }
    assert_eq!(qualidades, ["0", "1", "2"], "{chamadas:?}");
    // Os tamanhos 0 a 3 chegam todos (o 1 também vem do valor inicial).
    for tamanho in 0..4 {
        let tamanho = tamanho.to_string();
        assert!(
            chamadas
                .iter()
                .any(|c| c.split_whitespace().nth(2) == Some(tamanho.as_str())),
            "o tamanho {tamanho} não chegou: {chamadas:?}"
        );
    }
    assert!(
        chamadas.iter().any(|c| c.starts_with("confirmar ")),
        "{chamadas:?}"
    );
    assert!(chamadas.iter().any(|c| c == "fechar"), "{chamadas:?}");
}

#[test]
fn a_tela_sabe_se_o_programa_de_render_esta_instalado_ao_ligar() {
    // `ligar` chama `atualizar_sem_programa`: a tela fica igual a `processo::localizar`, com ou sem o
    // motor. Começa trocada, para provar que a função escreve de fato.
    let app = janela();
    let g = app.global::<FotoFinal>();
    g.set_sem_programa(processo::localizar().is_some());
    atualizar_sem_programa(&app);
    assert_eq!(g.get_sem_programa(), processo::localizar().is_none());
}

#[test]
fn sem_programa_o_dialogo_nao_oferece_escolher_o_arquivo() {
    let app = janela_de_1366();
    let g = app.global::<FotoFinal>();
    let chamadas = gravar_chamadas(&app);
    g.set_dialogo(true);
    g.set_sem_programa(true);
    g.set_aviso_paralela("".into());
    varrer(&app, (400.0, 966.0), (120.0, 650.0), 6.0);
    let chamadas = chamadas.borrow();
    assert!(
        !chamadas.iter().any(|c| c.starts_with("confirmar ")),
        "sem programa, o Escolher não devia existir: {chamadas:?}"
    );
    assert!(chamadas.iter().any(|c| c == "fechar"), "{chamadas:?}");
}

#[test]
fn o_botao_foto_final_da_barra_so_abre_sem_foto_ocupada() {
    // Teste de fonte: o botão "Foto final" do principal.slint tem de exigir `!FotoFinal.ocupada`.
    let principal = include_str!("../../ui/principal.slint");
    assert_eq!(principal.matches("texto: \"Foto final\";").count(), 1);
    let inicio = principal
        .find("texto: \"Foto final\";")
        .expect("o botão Foto final");
    let botao = &principal[inicio..];
    let antes_do_clique = &botao[..botao.find("clicado =>").expect("o clique do botão")];
    assert!(
        antes_do_clique.contains("habilitado: !FotoFinal.ocupada"),
        "{antes_do_clique}"
    );
}

#[test]
fn vista_paralela_nao_oferece_escolher_o_arquivo() {
    let app = janela_de_1366();
    let g = app.global::<FotoFinal>();
    let chamadas = gravar_chamadas(&app);
    g.set_dialogo(true);
    g.set_sem_programa(false);
    g.set_aviso_paralela("A foto final usa a vista em perspectiva.".into());
    varrer(&app, (400.0, 966.0), (120.0, 650.0), 6.0);
    let chamadas = chamadas.borrow();
    assert!(
        !chamadas.iter().any(|c| c.starts_with("confirmar ")),
        "na vista paralela, o Escolher não devia existir: {chamadas:?}"
    );
    assert!(chamadas.iter().any(|c| c == "fechar"), "{chamadas:?}");
}

#[test]
fn o_cancelar_da_faixa_chama_cancelar() {
    let app = janela_de_1366();
    let g = app.global::<FotoFinal>();
    let cancelou = Rc::new(Cell::new(0));
    {
        let cancelou = Rc::clone(&cancelou);
        g.on_cancelar(move || cancelou.set(cancelou.get() + 1));
    }
    g.set_faixa("Foto final 1280 × 720: 42%, faltam cerca de 3 min.".into());
    g.set_exportando(true);
    g.set_cancelando(false);
    // A posição da faixa vem do principal.slint: a varredura cobre a janela inteira.
    varrer(&app, (0.0, 1365.0), (0.0, 767.0), 8.0);
    assert!(cancelou.get() > 0, "o Cancelar da faixa não respondeu");
}

#[test]
fn o_aviso_entra_depois_de_um_ponto_quando_o_texto_nao_fecha_a_frase() {
    let texto = com_aviso(
        "Foto final 1280 × 720: 42%, faltam cerca de 3 min".to_owned(),
        Some("O céu escolhido ainda está carregando."),
    );
    assert_eq!(
        texto,
        "Foto final 1280 × 720: 42%, faltam cerca de 3 min. O céu escolhido ainda está carregando."
    );
    assert_eq!(
        com_aviso("Gravando…".to_owned(), Some("O céu.")),
        "Gravando… O céu."
    );
}

#[test]
fn a_foto_guardada_leva_os_avisos_e_o_credito_como_o_sucesso() {
    let texto = texto_do_resultado(
        Tipo::Foto,
        Err(Falha::Guardada {
            caminho: PathBuf::from("/x/guardadas/foto-1.png"),
            avisos: vec!["luz fora da cena".to_owned()],
        }),
        640,
        360,
        Some("Bloco suspeito."),
        Some("Crédito de teste."),
        Some("O céu ainda carrega."),
    );
    // O crédito sai na frente, como no sucesso; a mensagem da guarda vem com o caminho.
    assert!(
        texto.contains(
            "Não foi possível gravar no lugar escolhido. A foto pronta ficou guardada em /x/guardadas/foto-1.png."
        ),
        "{texto}"
    );
    assert!(texto.contains("Luz fora da cena."), "{texto}");
    assert!(texto.contains("O céu ainda carrega."), "{texto}");
    assert!(texto.contains("Bloco suspeito."), "{texto}");
    assert!(texto.contains("Crédito de teste"), "{texto}");
}

#[test]
fn o_abrir_no_navegador_so_aparece_com_a_pagina_pronta_e_sem_exportar() {
    let app = janela_de_1366();
    let g = app.global::<FotoFinal>();
    let abriu = Rc::new(Cell::new(0));
    {
        let abriu = Rc::clone(&abriu);
        g.on_abrir_pagina(move || abriu.set(abriu.get() + 1));
    }
    g.set_faixa("Foto 360° pronta.".into());
    g.set_exportando(false);
    g.set_pagina_pronta(false);
    varrer(&app, (0.0, 1365.0), (0.0, 767.0), 8.0);
    assert_eq!(abriu.get(), 0, "sem a página pronta, não há botão");
    g.set_pagina_pronta(true);
    varrer(&app, (0.0, 1365.0), (0.0, 767.0), 8.0);
    assert!(abriu.get() > 0, "o botão Abrir no navegador não respondeu");
    let antes = abriu.get();
    g.set_exportando(true);
    varrer(&app, (0.0, 1365.0), (0.0, 767.0), 8.0);
    assert_eq!(abriu.get(), antes, "exportando, o botão não aparece");
}
