//! Os testes da foto 360° na tela: o pedido (1), a entrada que `iniciar` monta a partir da sessão (2), o plano
//! da tela (3), a troca de cômodo (4), o destino do JPG (6) e os textos (7). Usam os auxiliares de `testes.rs`.

use std::time::Duration;

use modelo::{Erro, Nivel, PontoPlanta, Projeto};

use super::panorama::{destino_360, nome_trocado_que_existe, plano_para_a_tela};
use super::testes::{entrada, gravar_chamadas, janela_de_1366, perspectiva, varrer};
use super::*;
use crate::foto_final::processo::{Andamento, Falha};
use editor::sessao::Sessao;
use slint::{ModelRc, SharedString, VecModel};

/// Uma câmera paralela (ortogonal): a foto final a recusa, a foto 360° não.
fn paralela() -> CameraVista {
    CameraVista {
        projecao: Projecao::Ortogonal { altura: 2000.0 },
        ..perspectiva()
    }
}

/// Um retângulo de cômodo, em mm.
fn retangulo(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<PontoPlanta> {
    vec![
        PontoPlanta::novo(x0, y0),
        PontoPlanta::novo(x1, y0),
        PontoPlanta::novo(x1, y1),
        PontoPlanta::novo(x0, y1),
    ]
}

/// Um térreo de pé-direito 2700 mm com os cômodos `(nome, contorno)`. Dados inventados.
fn projeto_com(comodos: &[(&str, Vec<PontoPlanta>)]) -> (Projeto, Vec<Id<Comodo>>) {
    let mut projeto = Projeto::novo("Teste");
    let (ids, _) = projeto
        .transacao("obra", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let ids: Vec<Id<Comodo>> = comodos
                .iter()
                .map(|(nome, contorno)| {
                    tx.inserir(Comodo {
                        nome: nome.to_string(),
                        nivel,
                        ambiente: None,
                        contorno: contorno.clone(),
                        pe_direito: None,
                        etiquetas: vec![],
                        medidas_travadas: vec![],
                    })
                })
                .collect();
            Ok::<_, Erro>(ids)
        })
        .unwrap();
    (projeto, ids)
}

/// Uma sala de 4000 x 3000 mm, sem piso nem forro. Devolve o projeto e o id da sala.
fn sala_4000_3000() -> (Projeto, Id<Comodo>) {
    let (projeto, ids) = projeto_com(&[("Sala", retangulo(0.0, 0.0, 4000.0, 3000.0))]);
    (projeto, ids[0])
}

#[test]
fn montar_pedido_360_aceita_a_paralela_e_leva_o_que_so_a_camera_ve() {
    let camera = paralela();
    let teto = ReferenciaObjeto::Decoracao { malha: Id::novo() };
    let mut e = entrada(
        camera,
        Some(PathBuf::from("/x/axiordos-render")),
        Qualidade::Padrao,
    );
    e.escolhas.tipo = Tipo::Foto360;
    e.so_para_a_camera = vec![teto];
    let sem_sombra = e.sem_sombra.clone();
    let pedido = montar_pedido(e).expect("a foto 360° aceita a paralela");
    assert_eq!(
        (pedido.opcoes.saida.largura, pedido.opcoes.saida.altura),
        (4096, 2048)
    );
    assert!(pedido.opcoes.panorama);
    assert_eq!(pedido.opcoes.so_para_a_camera, vec![teto]);
    assert_eq!(pedido.opcoes.sem_sombra, sem_sombra);
    assert_eq!(pedido.opcoes.camera, camera);
}

#[test]
fn montar_pedido_da_foto_comum_nao_leva_360_mesmo_com_itens_na_entrada() {
    let mut e = entrada(
        perspectiva(),
        Some(PathBuf::from("/x/r")),
        Qualidade::Padrao,
    );
    e.so_para_a_camera = vec![ReferenciaObjeto::Decoracao { malha: Id::novo() }];
    let pedido = montar_pedido(e).expect("a foto de perspectiva sai");
    assert!(!pedido.opcoes.panorama);
    assert!(pedido.opcoes.so_para_a_camera.is_empty());
}

#[test]
fn a_foto_comum_continua_recusando_a_paralela() {
    let e = entrada(paralela(), Some(PathBuf::from("/x/r")), Qualidade::Padrao);
    assert_eq!(montar_pedido(e).err(), Some(Motivo::Paralela));
}

#[test]
fn a_entrada_da_360_tem_piso_teto_e_camera_do_ponto_e_a_da_foto_comum_e_a_da_vista() {
    let (projeto, comodo) = sala_4000_3000();
    let mut sessao = Sessao::com_projeto(projeto);
    let escolhas = Escolhas {
        qualidade: Qualidade::Padrao,
        tamanho: 1,
        proporcao: false,
        tipo: Tipo::Foto360,
        comodo: None,
    };
    let (foto_360, _) = entrada_da_foto(
        &mut sessao,
        &OpcoesRealista::default(),
        escolhas,
        (1000, 500),
        PathBuf::from("/x/foto-360.jpg"),
        Some(PathBuf::from("/x/r")),
    )
    .expect("a sala tem um ponto de vista");
    let cena_da_vista = sessao.cena();
    assert!(
        foto_360.cena.objetos.len() > cena_da_vista.objetos.len(),
        "o piso e o teto entram na cena da 360°"
    );
    // O piso e o teto automáticos saem do uuid do cômodo (é assim que a sessão os nomeia).
    let teto = ReferenciaObjeto::Forro {
        forro: Id::de_uuid(comodo.uuid()),
    };
    let piso = ReferenciaObjeto::Piso {
        piso: Id::de_uuid(comodo.uuid()),
    };
    assert!(
        foto_360.so_para_a_camera.contains(&teto),
        "o teto do cômodo fica só para a câmera"
    );
    assert!(
        foto_360.cena.objetos.iter().any(|o| o.referencia == piso),
        "o piso automático está na cena da 360°"
    );
    assert!(
        !cena_da_vista.objetos.iter().any(|o| o.referencia == piso),
        "a cena da vista não tem o piso automático"
    );
    assert!(
        (foto_360.camera.olho[2] - 1600.0).abs() < 1e-6,
        "o olho fica 1600 mm acima do piso"
    );
    let comum = Escolhas {
        tipo: Tipo::Foto,
        ..escolhas
    };
    let (foto, _) = entrada_da_foto(
        &mut sessao,
        &OpcoesRealista::default(),
        comum,
        (1000, 500),
        PathBuf::from("/x/foto.png"),
        Some(PathBuf::from("/x/r")),
    )
    .expect("a foto comum não depende do ponto");
    assert_eq!(foto.camera, sessao.camera_vista());
    assert!(foto.so_para_a_camera.is_empty());
}

#[test]
fn plano_para_a_tela_mostra_rotulos_e_ids_na_mesma_ordem() {
    let projeto = projeto_com(&[
        ("Sala", retangulo(0.0, 0.0, 3000.0, 3000.0)),
        ("Sala", retangulo(3150.0, 0.0, 6150.0, 3000.0)),
    ])
    .0;
    let mut sessao = Sessao::com_projeto(projeto);
    let plano = sessao.planejar_foto_360(None);
    let tela = plano_para_a_tela(&plano);
    assert_eq!(tela.rotulos.len(), 2);
    assert_ne!(
        tela.rotulos[0], tela.rotulos[1],
        "nomes repetidos ganham número"
    );
    let ordem: Vec<Id<Comodo>> = plano.comodos.iter().map(|c| c.id).collect();
    assert_eq!(tela.ids, ordem);
    assert!(tela.impedimento.is_empty());
    assert!(!tela.ponto.is_empty());
}

#[test]
fn comodo_lotado_da_o_indice_dele_e_a_frase_do_impedimento() {
    let (projeto, ids) = projeto_com(&[
        ("Grande", retangulo(0.0, 0.0, 3000.0, 3000.0)),
        ("Mini", retangulo(5000.0, 0.0, 5020.0, 20.0)),
    ]);
    let mini = ids[1];
    let mut sessao = Sessao::com_projeto(projeto);
    let tela = plano_para_a_tela(&sessao.planejar_foto_360(Some(mini)));
    let posicao = tela
        .ids
        .iter()
        .position(|id| *id == mini)
        .expect("o Mini está na lista");
    assert_eq!(
        tela.indice,
        i32::try_from(posicao).expect("posição pequena")
    );
    assert!(tela.ponto.is_empty());
    assert_eq!(
        tela.impedimento,
        SemPonto::SemEspaco { comodo: mini }.to_string()
    );
}

#[test]
fn sem_comodo_a_lista_e_vazia_e_o_indice_e_zero() {
    let mut sessao = Sessao::com_projeto(Projeto::novo("Teste"));
    let tela = plano_para_a_tela(&sessao.planejar_foto_360(None));
    assert!(tela.rotulos.is_empty());
    assert!(tela.ids.is_empty());
    assert_eq!(tela.indice, 0);
}

#[test]
fn trocar_para_a_segunda_de_duas_salas_iguais_guarda_o_id_dela() {
    let projeto = projeto_com(&[
        ("Sala", retangulo(0.0, 0.0, 3000.0, 3000.0)),
        ("Sala", retangulo(3150.0, 0.0, 6150.0, 3000.0)),
    ])
    .0;
    let mut sessao = Sessao::com_projeto(projeto);
    let primeiro = plano_para_a_tela(&sessao.planejar_foto_360(None));
    assert_eq!(
        comodo_na_posicao(&primeiro.ids, 5),
        None,
        "fora da lista, nada"
    );
    assert_eq!(comodo_na_posicao(&primeiro.ids, -1), None, "negativo, nada");
    let segunda = comodo_na_posicao(&primeiro.ids, 1).expect("a posição 1 existe");
    assert_ne!(segunda, primeiro.ids[0], "a segunda não é a primeira");
    let plano = sessao.planejar_foto_360(Some(segunda));
    assert_eq!(
        plano.ponto.as_ref().ok().and_then(|p| p.comodo),
        Some(segunda)
    );
    assert_eq!(plano_para_a_tela(&plano).indice, 1);
}

#[test]
fn destino_360_troca_so_a_extensao_de_imagem_e_acrescenta_jpg() {
    assert_eq!(destino_360(Path::new("a")), PathBuf::from("a.jpg"));
    assert_eq!(destino_360(Path::new("a.jpg")), PathBuf::from("a.jpg"));
    assert_eq!(destino_360(Path::new("a.png")), PathBuf::from("a.jpg"));
    assert_eq!(destino_360(Path::new("a.JPEG")), PathBuf::from("a.JPEG"));
    assert_eq!(destino_360(Path::new("a.JPG")), PathBuf::from("a.JPG"));
    assert_eq!(destino_360(Path::new("a.PNG")), PathBuf::from("a.jpg"));
    assert_eq!(
        destino_360(Path::new("Casa 2.5")),
        PathBuf::from("Casa 2.5.jpg")
    );
}

#[test]
fn o_resumo_da_360_nao_repete_o_tamanho() {
    let app = janela_de_1366();
    atualizar_resumo(&app, Tipo::Foto360, 0, false);
    let resumo = app.global::<FotoFinal>().get_resumo().to_string();
    assert!(
        !resumo.contains("4096"),
        "o resumo da 360° repete o tamanho: {resumo}"
    );
    assert_eq!(
        resumo,
        "Calculada no processador. O tempo depende do computador e da cena."
    );
}

#[test]
fn os_textos_da_360_saem_com_o_nome_dela() {
    assert_eq!(
        texto_da_faixa(Tipo::Foto360, 4096, 2048, Duration::from_secs(100), 0.42),
        "Foto 360° 4096 × 2048: 42%, faltam cerca de 3 min"
    );
    assert_eq!(
        texto_do_fim(
            Tipo::Foto360,
            Path::new("/x/foto-360.jpg"),
            4096,
            2048,
            Duration::from_secs(130),
        ),
        "Foto 360° gravada em /x/foto-360.jpg (4096 × 2048, 2 min 10 s)."
    );
    let mut inicio = None;
    assert_eq!(
        texto_do_andamento(
            Tipo::Foto360,
            Andamento::Preparando,
            4096,
            2048,
            &mut inicio
        ),
        ("Preparando a foto 360°…".to_owned(), 0.0)
    );
    assert_eq!(
        texto_do_resultado(
            Tipo::Foto360,
            Err(Falha::Cancelada),
            4096,
            2048,
            None,
            None,
            None
        ),
        "Foto 360° cancelada."
    );
}

/// Os dois cômodos de nome igual que a lista da 360° mostra, como a sessão os rotula.
fn dois_comodos_na_caixa(app: &Janela) {
    let rotulos = vec![
        SharedString::from("Sala (1)"),
        SharedString::from("Sala (2)"),
    ];
    app.global::<FotoFinal>()
        .set_comodos(ModelRc::new(VecModel::from(rotulos)));
}

#[test]
fn na_360_a_varredura_troca_o_tipo_e_so_deixa_escolher_sem_impedimento() {
    let app = janela_de_1366();
    let g = app.global::<FotoFinal>();
    let chamadas = gravar_chamadas(&app);
    g.set_dialogo(true);
    g.set_sem_programa(false);
    g.set_tipo(1);
    // A vista paralela não impede a 360°: o aviso cheio não tira o "Escolher".
    g.set_aviso_paralela("A foto final usa a vista em perspectiva.".into());
    g.set_impedimento_360("".into());
    g.set_ponto_360("A foto será tirada do meio do cômodo, na altura dos olhos (1,60 m).".into());
    dois_comodos_na_caixa(&app);
    g.set_comodo(0);
    varrer(&app, (400.0, 966.0), (120.0, 650.0), 6.0);
    let chamadas = chamadas.borrow();
    assert!(
        chamadas.iter().any(|c| c == "trocar-tipo 0"),
        "{chamadas:?}"
    );
    assert!(
        chamadas.iter().any(|c| c == "trocar-tipo 1"),
        "{chamadas:?}"
    );
    assert!(
        !chamadas
            .iter()
            .any(|c| c.starts_with("escolhas ") && c.split_whitespace().nth(2) != Some("1")),
        "na 360° o tamanho não muda: {chamadas:?}"
    );
    assert!(
        chamadas.iter().any(|c| c.starts_with("confirmar ")),
        "sem impedimento, o Escolher chega: {chamadas:?}"
    );
}

#[test]
fn na_360_com_impedimento_nao_oferece_escolher() {
    let app = janela_de_1366();
    let g = app.global::<FotoFinal>();
    let chamadas = gravar_chamadas(&app);
    g.set_dialogo(true);
    g.set_sem_programa(false);
    g.set_tipo(1);
    g.set_aviso_paralela("".into());
    g.set_impedimento_360("Não há espaço livre neste cômodo para a foto 360°.".into());
    g.set_ponto_360("".into());
    dois_comodos_na_caixa(&app);
    varrer(&app, (400.0, 966.0), (120.0, 650.0), 6.0);
    let chamadas = chamadas.borrow();
    assert!(
        !chamadas.iter().any(|c| c.starts_with("confirmar ")),
        "com impedimento, não chega confirmar: {chamadas:?}"
    );
    assert!(chamadas.iter().any(|c| c == "fechar"), "{chamadas:?}");
}

#[test]
fn sem_programa_o_360_nao_oferece_escolher_o_arquivo() {
    let app = janela_de_1366();
    let g = app.global::<FotoFinal>();
    let chamadas = gravar_chamadas(&app);
    g.set_dialogo(true);
    g.set_tipo(1);
    g.set_aviso_paralela("".into());
    g.set_impedimento_360("".into());
    g.set_ponto_360("A foto será tirada do meio do cômodo, na altura dos olhos (1,60 m).".into());
    dois_comodos_na_caixa(&app);
    g.set_sem_programa(true);
    varrer(&app, (400.0, 966.0), (120.0, 650.0), 6.0);
    {
        let chamadas = chamadas.borrow();
        assert!(
            !chamadas.iter().any(|c| c.starts_with("confirmar ")),
            "sem o programa de render, o 360° não devia oferecer Escolher: {chamadas:?}"
        );
        assert!(chamadas.iter().any(|c| c == "fechar"), "{chamadas:?}");
    }
    // Com o programa instalado, a mesma varredura chega ao "confirmar": ela alcança o botão.
    chamadas.borrow_mut().clear();
    g.set_sem_programa(false);
    varrer(&app, (400.0, 966.0), (120.0, 650.0), 6.0);
    let chamadas = chamadas.borrow();
    assert!(
        chamadas.iter().any(|c| c.starts_with("confirmar ")),
        "com o programa, o Escolher chega: {chamadas:?}"
    );
}

/// Deixa o Slint montar o que os `if` da tela pedem: um evento sem efeito depois do outro (como em
/// `caixa_de_opcoes_teste.rs`).
fn assentar(app: &Janela) {
    for _ in 0..3 {
        slint::platform::update_timers_and_animations();
        app.window()
            .dispatch_event(slint::platform::WindowEvent::PointerMoved {
                position: slint::LogicalPosition::new(1.0, 1.0),
            });
    }
}

/// Uma tecla pressionada e solta, com o Slint assentado depois.
fn tecla_na_janela(app: &Janela, tecla: slint::platform::Key) {
    use slint::platform::WindowEvent;
    let text: slint::SharedString = tecla.into();
    app.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    app.window()
        .dispatch_event(WindowEvent::KeyReleased { text });
    assentar(app);
}

#[test]
fn o_segundo_item_da_caixa_de_comodos_chama_trocar_comodo_com_1() {
    use slint::platform::Key;
    let app = janela_de_1366();
    let g = app.global::<FotoFinal>();
    let chamadas = gravar_chamadas(&app);
    g.set_dialogo(true);
    g.set_sem_programa(false);
    g.set_tipo(1);
    g.set_aviso_paralela("".into());
    g.set_impedimento_360("".into());
    dois_comodos_na_caixa(&app);
    g.set_comodo(0);
    assentar(&app);
    // Leva o foco à caixa pelo Tab e desce uma vez com a seta: com a caixa fechada, a seta troca e chama `selected`.
    let mut voltas = 0;
    while g.get_comodo() == 0 {
        tecla_na_janela(&app, Key::Tab);
        tecla_na_janela(&app, Key::DownArrow);
        voltas += 1;
        assert!(voltas < 200, "o Tab não chega à caixa de cômodos");
    }
    assert_eq!(g.get_comodo(), 1);
    let chamadas = chamadas.borrow();
    assert_eq!(
        chamadas
            .iter()
            .filter(|c| c.as_str() == "trocar-comodo 1")
            .count(),
        1,
        "{chamadas:?}"
    );
}

/// Uma pasta nova e única para o teste (apagada no fim do teste).
fn pasta_de_teste(nome: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let pasta =
        std::env::temp_dir().join(format!("axiordos-{nome}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&pasta).expect("criar a pasta de teste");
    pasta
}

#[test]
fn nome_trocado_que_existe_so_dispara_quando_outro_arquivo_ja_esta_la() {
    let pasta = pasta_de_teste("nome-trocado");
    let jpg = pasta.join("casa.jpg");
    std::fs::write(&jpg, b"antigo").expect("gravar o arquivo existente");
    // "casa.png" escolhido e "casa.jpg" na pasta: o destino é outro arquivo que já existe.
    let png = pasta.join("casa.png");
    assert!(nome_trocado_que_existe(&png, &destino_360(&png)));
    assert_eq!(
        std::fs::read(&jpg).expect("ler"),
        b"antigo",
        "o arquivo que já existe continua com os mesmos bytes"
    );
    // "casa.jpg" escolhido e existente: é o mesmo caminho, não é troca.
    assert!(!nome_trocado_que_existe(&jpg, &destino_360(&jpg)));
    // "casa" com "casa.jpg" na pasta: o nome ganha .jpg e existe.
    let sem_extensao = pasta.join("casa");
    assert!(nome_trocado_que_existe(
        &sem_extensao,
        &destino_360(&sem_extensao)
    ));
    // "outra.png" sem "outra.jpg" na pasta: falso.
    let outra = pasta.join("outra.png");
    assert!(!nome_trocado_que_existe(&outra, &destino_360(&outra)));
    let _ = std::fs::remove_dir_all(&pasta);
}

#[test]
fn a_confirmacao_leva_o_comodo_do_estado_so_na_360() {
    let segunda = Id::novo();
    let na_360 = escolhas_da_confirmacao(Tipo::Foto360, Qualidade::Padrao, 1, false, Some(segunda));
    assert_eq!(na_360.comodo, Some(segunda));
    assert_eq!(na_360.tipo, Tipo::Foto360);
    let na_foto = escolhas_da_confirmacao(Tipo::Foto, Qualidade::Padrao, 1, false, Some(segunda));
    assert_eq!(na_foto.comodo, None);
}

#[test]
fn a_entrada_da_360_sai_do_comodo_escolhido_entre_duas_salas_iguais() {
    let (projeto, ids) = projeto_com(&[
        ("Sala", retangulo(0.0, 0.0, 3000.0, 3000.0)),
        ("Sala", retangulo(3150.0, 0.0, 6150.0, 3000.0)),
    ]);
    let segunda = ids[1];
    let mut sessao = Sessao::com_projeto(projeto);
    let escolhas = Escolhas {
        qualidade: Qualidade::Padrao,
        tamanho: 1,
        proporcao: false,
        tipo: Tipo::Foto360,
        comodo: Some(segunda),
    };
    let (entrada, _) = entrada_da_foto(
        &mut sessao,
        &OpcoesRealista::default(),
        escolhas,
        (1000, 500),
        PathBuf::from("/x/foto-360.jpg"),
        Some(PathBuf::from("/x/r")),
    )
    .expect("a segunda sala tem ponto de vista");
    let [x, y, _] = entrada.camera.olho;
    assert!(
        (3150.0..=6150.0).contains(&x) && (0.0..=3000.0).contains(&y),
        "o olho {:?} não está dentro da segunda sala",
        entrada.camera.olho
    );
}

#[test]
fn o_titulo_vai_ao_pedido_so_na_360() {
    let mut em_360 = entrada(
        perspectiva(),
        Some(PathBuf::from("/x/axiordos-render")),
        Qualidade::Padrao,
    );
    em_360.escolhas.tipo = Tipo::Foto360;
    em_360.titulo = "Casa".to_owned();
    let pedido = montar_pedido(em_360).expect("a foto 360° monta o pedido");
    assert_eq!(pedido.pagina, Some("Casa".to_owned()));

    let mut comum = entrada(
        perspectiva(),
        Some(PathBuf::from("/x/axiordos-render")),
        Qualidade::Padrao,
    );
    comum.titulo = "Casa".to_owned();
    let pedido = montar_pedido(comum).expect("a foto final monta o pedido");
    assert_eq!(pedido.pagina, None);
}

#[test]
fn os_textos_do_fim_da_360_saem_exatos_nos_tres_casos() {
    let caminho = PathBuf::from("/x/casa.jpeg");
    let pronta = |pagina: Pagina| FotoPronta {
        caminho: caminho.clone(),
        avisos: Vec::new(),
        duracao: Duration::from_secs(130),
        pagina,
    };
    let texto =
        |foto: FotoPronta| texto_do_resultado(Tipo::Foto360, Ok(foto), 640, 360, None, None, None);
    assert_eq!(
        texto(pronta(Pagina::Gravada(PathBuf::from("/x/casa.html")))),
        "Foto 360° pronta em /x (640 × 360, 2 min 10 s). Foram gravados dois arquivos: o casa.jpeg, para Google Fotos e Facebook, e o casa.html, para o cliente abrir no celular."
    );
    assert_eq!(
        texto(pronta(Pagina::Falhou { antiga: false })),
        "Foto 360° gravada em /x/casa.jpeg (640 × 360, 2 min 10 s). A foto foi gravada, mas o arquivo .html não pôde ser criado."
    );
    assert_eq!(
        texto(pronta(Pagina::Nenhuma)),
        "Foto 360° gravada em /x/casa.jpeg (640 × 360, 2 min 10 s)."
    );
}

#[test]
fn o_texto_da_falha_da_pagina_diz_quando_o_html_e_da_foto_anterior() {
    let caminho = PathBuf::from("/x/casa.jpeg");
    let pronta = |pagina: Pagina| FotoPronta {
        caminho: caminho.clone(),
        avisos: Vec::new(),
        duracao: Duration::from_secs(130),
        pagina,
    };
    let texto =
        |foto: FotoPronta| texto_do_resultado(Tipo::Foto360, Ok(foto), 640, 360, None, None, None);
    assert_eq!(
        texto(pronta(Pagina::Falhou { antiga: true })),
        "Foto 360° gravada em /x/casa.jpeg (640 × 360, 2 min 10 s). A foto foi gravada, mas o arquivo .html não pôde ser criado. O .html que está na pasta é da foto anterior."
    );
}

#[test]
fn titulo_de_tira_a_extensao_e_trata_sem_titulo() {
    assert_eq!(titulo_de(Some(Path::new("/x/Casa.axarq")), ""), "Casa");
    assert_eq!(titulo_de(None, "Projeto novo"), "Projeto novo");
    assert_eq!(titulo_de(None, "Sem título"), "");
    assert_eq!(titulo_de(Some(Path::new("/x/Sem título.axarq")), ""), "");
}

#[test]
fn limpar_pagina_zera_o_caminho_o_botao_e_a_faixa() {
    let app = janela_de_1366();
    let g = app.global::<FotoFinal>();
    let foto = EstadoDaFoto::default();
    *foto.pagina.lock().unwrap() = Some(PathBuf::from("/x/casa.html"));
    g.set_pagina_pronta(true);
    g.set_faixa("Foto 360° pronta em /x.".into());
    limpar_pagina(&app, &foto);
    assert_eq!(*foto.pagina.lock().unwrap(), None);
    assert!(!g.get_pagina_pronta(), "o botão devia sumir");
    assert_eq!(g.get_faixa().to_string(), "");
}

#[test]
fn pagina_da_foto_so_dá_caminho_quando_gravou() {
    let gravada = FotoPronta {
        caminho: PathBuf::from("/x/casa.jpeg"),
        avisos: Vec::new(),
        duracao: Duration::from_secs(1),
        pagina: Pagina::Gravada(PathBuf::from("/x/casa.html")),
    };
    assert_eq!(
        pagina_da_foto(&Ok(gravada)),
        Some(PathBuf::from("/x/casa.html"))
    );
    let sem = |pagina: Pagina| FotoPronta {
        caminho: PathBuf::from("/x/casa.jpeg"),
        avisos: Vec::new(),
        duracao: Duration::from_secs(1),
        pagina,
    };
    assert_eq!(
        pagina_da_foto(&Ok(sem(Pagina::Falhou { antiga: false }))),
        None
    );
    assert_eq!(
        pagina_da_foto(&Ok(sem(Pagina::Falhou { antiga: true }))),
        None
    );
    assert_eq!(pagina_da_foto(&Ok(sem(Pagina::Nenhuma))), None);
    assert_eq!(pagina_da_foto(&Err(Falha::Cancelada)), None);
}

#[test]
fn abrir_pagina_sem_o_arquivo_diz_na_faixa_e_o_botao_fica() {
    let app = janela_de_1366();
    let g = app.global::<FotoFinal>();
    let html = PathBuf::from("/nao/existe/sumiu.html");
    let absoluto = std::path::absolute(&html).unwrap();
    let foto = EstadoDaFoto::default();
    *foto.pagina.lock().unwrap() = Some(html);
    g.set_pagina_pronta(true);
    // Sem o arquivo, o executor não é chamado: nenhum navegador abre.
    abrir_pagina(&app, &foto);
    assert_eq!(
        g.get_faixa().to_string(),
        format!("O arquivo {} não está mais na pasta.", absoluto.display())
    );
    assert!(g.get_pagina_pronta(), "o botão continua");
}
