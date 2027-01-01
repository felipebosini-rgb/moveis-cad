//! Testes de GPU do PR 4 (Realista rápido, parte 3): recorte pela visão, níveis de detalhe das
//! decorações pesadas e modo de compatibilidade. Mesmo padrão de `realista_gpu.rs`: sem adaptador
//! cada teste avisa e passa; com `AXIORDOS_EXIGIR_GPU=1` a falta dele é falha. O dispositivo tem os
//! limites "downlevel" do Slint (textura de até 2048).

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use vista3d::exemplos::{
    apartamento_com, camera_da_cozinha, camera_da_sala_do_espelho, camera_do_apartamento,
    camera_do_quarto_do_apartamento, cozinha_de_teste, opcoes_da_cozinha,
    opcoes_da_sala_do_espelho, opcoes_do_apartamento, sala_do_espelho,
};
use vista3d::exportacao::{ErroExportacao, PedidoExportacao};
use vista3d::realista::{Capacidades, ModoCompatibilidade};
use vista3d::simplificacao::{CacheDeNiveis, ConfigNiveis, NiveisDaCena};
use vista3d::wgpu as wgpu_;
use vista3d::{
    CameraVista, CenaVista, ImagemCor, ModoVista, OpcoesDesenho, OpcoesRealista, Projecao,
    QualidadeRealista, Renderizador,
};

fn criar_dispositivo() -> Option<(wgpu_::Device, wgpu_::Queue)> {
    let instancia =
        wgpu_::Instance::new(wgpu_::InstanceDescriptor::new_without_display_handle_from_env());
    let adaptador = pollster::block_on(instancia.request_adapter(&wgpu_::RequestAdapterOptions {
        power_preference: wgpu_::PowerPreference::LowPower,
        ..Default::default()
    }))
    .ok()?;
    pollster::block_on(adaptador.request_device(&wgpu_::DeviceDescriptor {
        required_limits: wgpu_::Limits::downlevel_webgl2_defaults(),
        ..Default::default()
    }))
    .ok()
}

/// Dispositivo único do processo (o lavapipe não gosta de criar e destruir vários).
fn dispositivo() -> Option<(wgpu_::Device, wgpu_::Queue)> {
    static DISPOSITIVO: OnceLock<Option<(wgpu_::Device, wgpu_::Queue)>> = OnceLock::new();
    DISPOSITIVO.get_or_init(criar_dispositivo).clone()
}

fn trava_de_gpu() -> MutexGuard<'static, ()> {
    static TRAVA: Mutex<()> = Mutex::new(());
    TRAVA.lock().unwrap_or_else(|e| e.into_inner())
}

fn exigir_gpu() -> bool {
    std::env::var("AXIORDOS_EXIGIR_GPU").is_ok_and(|v| !v.is_empty() && v != "0")
}

macro_rules! precisa_de_gpu {
    () => {{
        let guarda = trava_de_gpu();
        match dispositivo() {
            Some((device, queue)) => (guarda, device, queue),
            None => {
                if exigir_gpu() {
                    panic!("sem adaptador wgpu, e AXIORDOS_EXIGIR_GPU=1 pede um");
                }
                eprintln!("AVISO: sem adaptador wgpu; teste de GPU ignorado");
                return;
            }
        }
    }};
}

fn desenhar(
    r: &mut Renderizador,
    camera: &CameraVista,
    opcoes: &OpcoesRealista,
    largura: u32,
    altura: u32,
) -> ImagemCor {
    r.desenhar(
        camera,
        &OpcoesDesenho {
            modo: ModoVista::Realista,
            realista: Some(opcoes),
            ..OpcoesDesenho::default()
        },
        largura,
        altura,
    );
    r.ler_imagem_cor().expect("imagem de cor")
}

fn luminancia_media(img: &ImagemCor) -> f64 {
    let mut soma = 0.0;
    for p in img.dados.as_chunks::<4>().0 {
        soma += 0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2]);
    }
    soma / (img.dados.len() / 4) as f64 / 255.0
}

/// Diferença média absoluta por canal (em níveis de 0 a 255) entre duas imagens.
fn diferenca_media(a: &ImagemCor, b: &ImagemCor) -> f64 {
    assert_eq!(a.dados.len(), b.dados.len());
    let mut soma = 0u64;
    let mut n = 0u64;
    for (pa, pb) in a
        .dados
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.dados.as_chunks::<4>().0.iter())
    {
        for k in 0..3 {
            soma += u64::from(pa[k].abs_diff(pb[k]));
            n += 1;
        }
    }
    soma as f64 / n as f64
}

fn opcoes_da_cozinha_rapida(hora: f64, qualidade: QualidadeRealista) -> OpcoesRealista {
    let mut o = opcoes_da_cozinha(hora, qualidade);
    o.qualidade.lado_textura = 128;
    o
}

fn sem_recorte(mut o: OpcoesRealista) -> OpcoesRealista {
    o.qualidade.recorte_pela_visao = false;
    o
}

/// Cozinha vista de perto da geladeira: o balcão, os aéreos e o painel ficam fora do quadro.
fn camera_perto_da_geladeira() -> CameraVista {
    CameraVista {
        olho: [2200.0, 2600.0, 1300.0],
        alvo: [450.0, 3300.0, 1000.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 45.0,
        },
        perto: 100.0,
        longe: 50_000.0,
    }
}

// ---------------------------------------------------------------------------------------------
// Recorte pela visão: nenhum byte muda
// ---------------------------------------------------------------------------------------------

#[test]
fn o_recorte_pela_visao_nao_muda_um_byte_da_cozinha_na_navegacao_nem_na_imagem_final() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let cena = Arc::new(cozinha_de_teste());
    let mut total_recortados = 0;
    for camera in [camera_da_cozinha(), camera_perto_da_geladeira()] {
        for qualidade in [
            QualidadeRealista::navegacao(),
            QualidadeRealista::imagem_final(),
        ] {
            let com = opcoes_da_cozinha_rapida(16.0, qualidade);
            let sem = sem_recorte(com.clone());
            let mut r = Renderizador::novo(&device, &queue);
            r.definir_cena(cena.clone(), camera.alvo);
            let a = desenhar(&mut r, &camera, &com, 320, 180);
            let est_com = r.estatisticas_realista().expect("estatísticas");
            let b = desenhar(&mut r, &camera, &sem, 320, 180);
            let est_sem = r.estatisticas_realista().expect("estatísticas");
            assert_eq!(est_sem.recortados, 0, "sem recorte nada pode sair");
            assert_eq!(est_sem.objetos as usize, cena.objetos.len());
            assert!(
                a == b,
                "o recorte mudou a imagem (recortados: {})",
                est_com.recortados
            );
            assert!(est_com.triangulos <= est_sem.triangulos);
            total_recortados += est_com.recortados;
        }
    }
    // A câmera de perto da geladeira tem de recortar de verdade (senão o teste não prova nada).
    assert!(
        total_recortados > 0,
        "nenhum objeto foi recortado em nenhuma câmera"
    );
}

#[test]
fn o_recorte_tira_objetos_do_apartamento_e_a_imagem_continua_igual() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let cena = Arc::new(apartamento_com(12 * 3000));
    // A terceira câmera olha para a janela: quase tudo fica atrás dela.
    let para_a_janela = CameraVista {
        olho: [1500.0, 3000.0, 1500.0],
        alvo: [-5000.0, 3000.0, 1500.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 60.0,
        },
        perto: 100.0,
        longe: 50_000.0,
    };
    let mut maior = 0;
    for camera in [
        camera_do_apartamento(),
        camera_do_quarto_do_apartamento(),
        para_a_janela,
    ] {
        let com = opcoes_do_apartamento(QualidadeRealista::navegacao());
        let sem = sem_recorte(com.clone());
        let mut r = Renderizador::novo(&device, &queue);
        r.definir_cena(cena.clone(), camera.alvo);
        let a = desenhar(&mut r, &camera, &com, 320, 180);
        let est = r.estatisticas_realista().unwrap();
        let b = desenhar(&mut r, &camera, &sem, 320, 180);
        let est_sem = r.estatisticas_realista().unwrap();
        assert!(a == b, "o recorte mudou a imagem do apartamento");
        assert!(est.recortados > 0, "nada recortado: {est:?}");
        assert!(est.triangulos < est_sem.triangulos);
        assert_eq!(est.objetos + est.recortados, est_sem.objetos);
        maior = maior.max(est.recortados);
    }
    assert!(
        maior as usize > cena.objetos.len() / 2,
        "olhando para fora da janela deveria sobrar menos da metade: {maior} recortados"
    );
}

/// O recorte do passe do **espelho** é pela pirâmide da câmera refletida, não pela da câmera: o
/// espelho mostra o que está atrás de quem olha (a janela e a porta da parede da frente), e um
/// recorte pela câmera tiraria esses objetos do reflexo. Na sala do espelho (com o espelho, a
/// janela de vidro, a porta, a mesa e o spot com sombra) os bytes têm de ser iguais com e sem
/// recorte, nas duas qualidades, com a câmera olhando o espelho de frente, de lado e de costas
/// para ele. (Recortar o espelho pela câmera muda os bytes: conferido.)
#[test]
fn o_recorte_nao_corta_o_que_o_espelho_mostra_atras_da_camera() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let cena = Arc::new(sala_do_espelho());
    let de_lado = CameraVista {
        olho: [2700.0, 900.0, 1500.0],
        alvo: [1200.0, 2600.0, 1250.0],
        ..camera_da_sala_do_espelho()
    };
    let de_costas = CameraVista {
        olho: [1500.0, 2300.0, 1500.0],
        alvo: [1500.0, 0.0, 1300.0],
        ..camera_da_sala_do_espelho()
    };
    let mut recortados = 0;
    for (camera, tem_espelho_na_tela) in [
        (camera_da_sala_do_espelho(), true),
        (de_lado, true),
        (de_costas, false),
    ] {
        for qualidade in [
            QualidadeRealista::navegacao(),
            QualidadeRealista::imagem_final(),
        ] {
            let mut com = opcoes_da_sala_do_espelho(qualidade);
            com.qualidade.lado_textura = 128;
            let sem = sem_recorte(com.clone());
            let mut r = Renderizador::novo(&device, &queue);
            r.definir_cena(cena.clone(), camera.alvo);
            let a = desenhar(&mut r, &camera, &com, 320, 180);
            let est = r.estatisticas_realista().expect("estatísticas");
            let b = desenhar(&mut r, &camera, &sem, 320, 180);
            assert!(
                a == b,
                "o recorte mudou a imagem da sala do espelho (espelho na tela: {tem_espelho_na_tela})"
            );
            recortados += est.recortados;
        }
    }
    assert!(recortados > 0, "nada foi recortado: o teste não prova nada");
}

// ---------------------------------------------------------------------------------------------
// Níveis de detalhe
// ---------------------------------------------------------------------------------------------

/// O apartamento pequeno (decorações de 6 mil triângulos) e os níveis dele, gerados já.
fn apartamento_com_niveis() -> (Arc<CenaVista>, Arc<NiveisDaCena>) {
    let cena = Arc::new(apartamento_com(12 * 6000));
    let config = ConfigNiveis {
        triangulos_minimos: 3000,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    let niveis = Arc::new(NiveisDaCena::gerar(&cena, &CacheDeNiveis::novo(), &config));
    assert_eq!(niveis.objetos_com_niveis(), 12);
    (cena, niveis)
}

/// A câmera da sala, mas olhando de longe: as decorações ficam pequenas na tela.
fn camera_de_longe() -> CameraVista {
    CameraVista {
        olho: [500.0, 300.0, 1500.0],
        alvo: [8000.0, 3000.0, 900.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 60.0,
        },
        perto: 100.0,
        longe: 50_000.0,
    }
}

#[test]
fn na_navegacao_as_decoracoes_pesadas_saem_em_nivel_e_a_imagem_quase_nao_muda() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let (cena, niveis) = apartamento_com_niveis();
    let camera = camera_do_apartamento();
    let opcoes = opcoes_do_apartamento(QualidadeRealista::navegacao());
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena.clone(), camera.alvo);
    let cheia = desenhar(&mut r, &camera, &opcoes, 480, 270);
    let est_cheia = r.estatisticas_realista().unwrap();
    assert_eq!(est_cheia.com_nivel, 0);
    r.definir_niveis(niveis.clone());
    assert_eq!(r.objetos_com_niveis(), 12);
    let simples = desenhar(&mut r, &camera, &opcoes, 480, 270);
    let est = r.estatisticas_realista().unwrap();
    assert!(est.com_nivel > 0, "nenhum objeto em nível: {est:?}");
    assert!(
        est.triangulos < est_cheia.triangulos,
        "os níveis não pouparam triângulos: {est:?} contra {est_cheia:?}"
    );
    let dif = diferenca_media(&cheia, &simples);
    assert!(dif < 1.0, "diferença média de {dif:.3} níveis por canal");
    // Os níveis só valem na navegação: desligados na qualidade, a imagem volta a ser a cheia.
    let mut sem_nivel = opcoes.clone();
    sem_nivel.qualidade.simplificar_malhas = false;
    let volta = desenhar(&mut r, &camera, &sem_nivel, 480, 270);
    assert!(volta == cheia);
    assert_eq!(r.estatisticas_realista().unwrap().com_nivel, 0);
}

#[test]
fn de_longe_os_niveis_poupam_mais_e_a_cena_vista_nao_muda() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let (cena, niveis) = apartamento_com_niveis();
    let antes = (*cena).clone();
    let camera = camera_de_longe();
    let opcoes = opcoes_do_apartamento(QualidadeRealista::navegacao());
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena.clone(), camera.alvo);
    r.definir_niveis(niveis);
    let perto = {
        desenhar(&mut r, &camera_do_apartamento(), &opcoes, 480, 270);
        r.estatisticas_realista().unwrap()
    };
    desenhar(&mut r, &camera, &opcoes, 480, 270);
    let longe = r.estatisticas_realista().unwrap();
    assert!(longe.com_nivel > 0);
    assert!(
        longe.com_nivel >= perto.com_nivel || longe.triangulos < perto.triangulos,
        "perto {perto:?}, longe {longe:?}"
    );
    // A cena (a malha completa que a seleção, a medida e a exportação usam) é a mesma.
    assert!(*cena == antes);
}

#[test]
fn a_imagem_final_a_exportacao_e_a_selecao_usam_sempre_a_malha_completa() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let (cena, niveis) = apartamento_com_niveis();
    let camera = camera_do_apartamento();

    // Imagem final com e sem níveis na memória: bytes iguais, nenhum objeto em nível.
    let final_ = opcoes_do_apartamento(QualidadeRealista::imagem_final());
    let mut a = Renderizador::novo(&device, &queue);
    a.definir_cena(cena.clone(), camera.alvo);
    let sem = desenhar(&mut a, &camera, &final_, 160, 90);
    a.definir_niveis(niveis.clone());
    let com = desenhar(&mut a, &camera, &final_, 160, 90);
    assert_eq!(a.estatisticas_realista().unwrap().com_nivel, 0);
    assert!(sem == com, "a imagem final mudou com os níveis na memória");

    // Mesmo pedindo níveis na qualidade (`simplificar_malhas`), a exportação os ignora.
    let mut forcada = opcoes_do_apartamento(QualidadeRealista::navegacao());
    forcada.qualidade.simplificar_malhas = true;
    forcada.qualidade.lado_textura = 128;
    let exportada_com = a
        .exportar_imagem(&camera, &PedidoExportacao::nova(160, 90, &forcada), None)
        .expect("exportação com níveis");
    let mut b = Renderizador::novo(&device, &queue);
    b.definir_cena(cena.clone(), camera.alvo);
    let exportada_sem = b
        .exportar_imagem(&camera, &PedidoExportacao::nova(160, 90, &forcada), None)
        .expect("exportação sem níveis");
    assert!(
        exportada_com.cor == exportada_sem.cor,
        "a exportação usou os níveis"
    );
    // E a navegação logo depois da exportação volta a usá-los.
    desenhar(&mut a, &camera, &forcada, 160, 90);
    assert!(a.estatisticas_realista().unwrap().com_nivel > 0);

    // Seleção: a imagem de ids é a da malha completa, mesmo na navegação com níveis.
    let nav = opcoes_do_apartamento(QualidadeRealista::navegacao());
    desenhar(&mut a, &camera, &nav, 160, 90);
    assert!(a.estatisticas_realista().unwrap().com_nivel > 0);
    let ids_com = a.ler_imagem_id().expect("ids");
    desenhar(&mut b, &camera, &nav, 160, 90);
    let ids_sem = b.ler_imagem_id().expect("ids");
    assert!(ids_com == ids_sem, "a seleção enxergou os níveis");
    assert!(ids_com.dados.iter().any(|&i| i != 0));
}

#[test]
fn trocar_a_cena_descarta_os_niveis_do_que_mudou() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let (cena, niveis) = apartamento_com_niveis();
    let camera = camera_do_apartamento();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena.clone(), camera.alvo);
    r.definir_niveis(niveis);
    assert_eq!(r.objetos_com_niveis(), 12);
    // Uma decoração muda de forma: o nível dela não vale mais; as outras 11 seguem.
    let mut mudada = (*cena).clone();
    let i = mudada
        .objetos
        .iter()
        .position(|o| o.malha.triangulos.len() > 3000)
        .unwrap();
    // Muda a forma (uma translação do objeto inteiro não conta: a chave é invariante a ela).
    let n = mudada.objetos[i].malha.posicoes.len();
    for p in &mut mudada.objetos[i].malha.posicoes[..n / 2] {
        p[2] += 7.0;
    }
    mudada.objetos[i].caixa = mudada.objetos[i].malha.caixa();
    r.definir_cena(Arc::new(mudada), camera.alvo);
    assert_eq!(r.objetos_com_niveis(), 11);
    let opcoes = opcoes_do_apartamento(QualidadeRealista::navegacao());
    desenhar(&mut r, &camera, &opcoes, 160, 90);
}

// ---------------------------------------------------------------------------------------------
// O1: cena maior que o buffer da placa (vai em blocos)
// ---------------------------------------------------------------------------------------------

/// Um dispositivo com um limite de buffer pequeno (como uma placa fraca): a malha não cabe num buffer só.
fn criar_dispositivo_com_buffer_pequeno(bytes: u64) -> Option<(wgpu_::Device, wgpu_::Queue)> {
    let instancia =
        wgpu_::Instance::new(wgpu_::InstanceDescriptor::new_without_display_handle_from_env());
    let adaptador = pollster::block_on(instancia.request_adapter(&wgpu_::RequestAdapterOptions {
        power_preference: wgpu_::PowerPreference::LowPower,
        ..Default::default()
    }))
    .ok()?;
    let mut limites = wgpu_::Limits::downlevel_webgl2_defaults();
    limites.max_buffer_size = bytes;
    pollster::block_on(adaptador.request_device(&wgpu_::DeviceDescriptor {
        required_limits: limites,
        ..Default::default()
    }))
    .ok()
}

/// Uma cena maior que o buffer da placa não cabe num buffer só, mas vai em blocos (ver `vista3d::blocos`):
/// nada é omitido (a cena cabe no teto total), todos os modos desenham sem erro de validação e a
/// malha ocupa a soma dos blocos. A imagem não depende do tamanho do bloco: com um teto pequeno, a
/// mesma cena partida em muitos blocos sai igual, byte a byte.
#[test]
fn uma_cena_maior_que_o_buffer_da_placa_vai_em_blocos_e_nao_omite_nada() {
    let _guarda = trava_de_gpu();
    let Some((device, queue)) = criar_dispositivo_com_buffer_pequeno(4 << 20) else {
        if exigir_gpu() {
            panic!("sem adaptador wgpu, e AXIORDOS_EXIGIR_GPU=1 pede um");
        }
        eprintln!("AVISO: sem adaptador wgpu; teste de GPU ignorado");
        return;
    };
    // 12 decorações de 5000 triângulos mais a mobília: ~61 mil. Um bloco de 4 MiB tem 43 690.
    let cena = Arc::new(apartamento_com(12 * 5000));
    let total: u64 = cena
        .objetos
        .iter()
        .map(|o| o.malha.triangulos.len() as u64)
        .sum();
    assert!(
        total * vista3d::limite_de_malha::BYTES_POR_TRIANGULO > 4 << 20,
        "a cena precisa passar do buffer da placa"
    );
    let camera = camera_do_apartamento();
    let opcoes = opcoes_do_apartamento(QualidadeRealista::navegacao());
    let mut r = Renderizador::novo(&device, &queue);
    let (_, erro) = r.capturar_erros_de_gpu(|r| {
        r.definir_cena(cena.clone(), camera.alvo);
        for modo in [
            ModoVista::default(),
            ModoVista::Maquete {
                variante: vista3d::VarianteMaquete::Colorida,
            },
        ] {
            r.desenhar(
                &camera,
                &OpcoesDesenho {
                    modo,
                    ..OpcoesDesenho::default()
                },
                160,
                90,
            );
        }
        desenhar(r, &camera, &opcoes, 160, 90);
    });
    assert_eq!(erro, None, "erro da placa com a cena grande");
    // Nada foi omitido: a cena cabe no teto total, e a malha inteira está nos blocos.
    assert!(r.malha_acima_do_limite().is_none());
    assert_eq!(
        r.memoria_da_malha(),
        total * vista3d::limite_de_malha::BYTES_POR_TRIANGULO
    );
    assert!(*r.cena_desenhada().expect("cena desenhada") == *cena);
    // A imagem é a mesma com blocos de mil triângulos (a cena fica partida em muitos blocos, e
    // decorações partidas no meio).
    let grande = desenhar(&mut r, &camera, &opcoes, 160, 90);
    let ids_grandes = r.ler_imagem_id().expect("ids").dados;
    r.definir_teto_do_bloco(1000 * vista3d::limite_de_malha::BYTES_POR_TRIANGULO);
    let pequena = desenhar(&mut r, &camera, &opcoes, 160, 90);
    let ids_pequenos = r.ler_imagem_id().expect("ids").dados;
    assert!(grande == pequena, "a imagem muda com o tamanho do bloco");
    assert!(
        ids_grandes == ids_pequenos,
        "os ids mudam com o tamanho do bloco"
    );
    // A exportação também sai (a cena não tem objeto de fora).
    r.exportar_imagem(&camera, &PedidoExportacao::nova(160, 90, &opcoes), None)
        .expect("exportação da cena em blocos");
}

/// Uma cena acima do teto total de triângulos não derruba o programa: o que passa do teto fica de fora
/// do desenho (as decorações mais pesadas), o aviso diz quais, a seleção continua com os ids da cena
/// inteira, a `CenaVista` do app não muda e a exportação recusa em vez de entregar uma imagem
/// incompleta. Com a cena dentro do teto o aviso some. O teto é posto pelo gancho de teste em 43 690
/// triângulos (o que cabe num buffer de 4 MiB), e a cena tem ~61 mil. (Restaurado: o PR de blocos o
/// tinha tirado, e ele era a única cobertura do caminho de excesso.)
#[test]
fn uma_cena_acima_do_teto_total_nao_derruba_e_avisa_o_que_ficou_de_fora() {
    let _guarda = trava_de_gpu();
    let Some((device, queue)) = criar_dispositivo_com_buffer_pequeno(4 << 20) else {
        if exigir_gpu() {
            panic!("sem adaptador wgpu, e AXIORDOS_EXIGIR_GPU=1 pede um");
        }
        eprintln!("AVISO: sem adaptador wgpu; teste de GPU ignorado");
        return;
    };
    let teto = (4u64 << 20) / vista3d::limite_de_malha::BYTES_POR_TRIANGULO;
    // 12 decorações de 5000 triângulos mais a mobília: ~61 mil, e só 43 690 cabem no teto.
    let cena = Arc::new(apartamento_com(12 * 5000));
    let total: u64 = cena
        .objetos
        .iter()
        .map(|o| o.malha.triangulos.len() as u64)
        .sum();
    assert!(total > teto, "a cena precisa passar do teto");
    let antes = (*cena).clone();
    let camera = camera_do_apartamento();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_teto_total_de_triangulos(teto);
    let (_, erro) = r.capturar_erros_de_gpu(|r| {
        r.definir_cena(cena.clone(), camera.alvo);
        for modo in [
            ModoVista::default(),
            ModoVista::Maquete {
                variante: vista3d::VarianteMaquete::Colorida,
            },
        ] {
            r.desenhar(
                &camera,
                &OpcoesDesenho {
                    modo,
                    ..OpcoesDesenho::default()
                },
                160,
                90,
            );
        }
        let opcoes = opcoes_do_apartamento(QualidadeRealista::navegacao());
        desenhar(r, &camera, &opcoes, 160, 90);
    });
    assert_eq!(erro, None, "erro da placa com a cena grande");
    let e = r
        .malha_acima_do_limite()
        .expect("o aviso de que a cena não coube")
        .clone();
    assert_eq!(e.triangulos, total);
    assert_eq!(e.limite_de_triangulos, teto);
    assert!(!e.omitidos.is_empty());
    assert!(e.triangulos_omitidos >= total - teto);
    // Só decoração pesada ficou de fora, e a malha que sobrou cabe no teto.
    assert_eq!(e.decoracoes_omitidas, e.omitidos.len());
    // O aviso diz **quais** pelo nome.
    assert_eq!(e.nomes.len(), e.omitidos.len());
    for id in &e.omitidos {
        let nome = &cena.objeto(*id).unwrap().nome;
        assert!(e.nomes.contains(nome), "{nome} não está em {:?}", e.nomes);
    }
    assert!(e.to_string().contains(&e.nomes[0]), "{e}");
    assert!(r.memoria_da_malha() > 0 && r.memoria_da_malha() <= 4 << 20);
    for id in &e.omitidos {
        assert!(matches!(
            cena.objeto(*id).unwrap().referencia,
            vista3d::ReferenciaObjeto::Decoracao { .. }
        ));
    }
    // A mobília continua desenhada: a imagem de ids ainda tem objetos, e nenhum é um omitido.
    let ids = r.ler_imagem_id().expect("ids");
    assert!(ids.dados.iter().any(|&i| i != 0));
    assert!(ids.dados.iter().all(|i| !e.omitidos.contains(i)));
    // A cena do app (seleção, medida) é a mesma: nada foi esvaziado nela.
    assert!(*cena == antes);
    // A cena desenhada (a de que saem os níveis de detalhe) não tem os objetos deixados de fora.
    let desenhada = r.cena_desenhada().expect("cena desenhada");
    assert_eq!(desenhada.objetos.len(), cena.objetos.len());
    for o in &desenhada.objetos {
        assert_eq!(
            o.malha.triangulos.is_empty(),
            e.omitidos.contains(&o.id),
            "{}: só os omitidos ficam sem malha",
            o.nome
        );
    }
    let config = vista3d::simplificacao::ConfigNiveis {
        triangulos_minimos: 1000,
        ..Default::default()
    };
    assert!(
        vista3d::simplificacao::triangulos_de_decoracao_pesada(&desenhada, &config)
            < vista3d::simplificacao::triangulos_de_decoracao_pesada(&cena, &config)
    );
    // A exportação não entrega uma imagem sem a decoração.
    let opcoes = opcoes_do_apartamento(QualidadeRealista::navegacao());
    match r.exportar_imagem(&camera, &PedidoExportacao::nova(160, 90, &opcoes), None) {
        Err(ErroExportacao::CenaAcimaDoLimite(x)) => assert_eq!(x, e),
        outro => panic!(
            "esperava recusar a exportação, veio {:?}",
            outro.map(|i| i.blocos)
        ),
    }
    // A miniatura (que troca a cena por um instante) devolve o aviso como estava.
    let projeto = modelo::Projeto::novo("teste");
    let _ = r.desenhar_miniatura_com(&projeto, &vista3d::CenasImportadas::default(), 32, 32);
    assert_eq!(r.malha_acima_do_limite(), Some(&e));
    // Uma cena que cabe tira o aviso, e a exportação volta a funcionar.
    let pequena = Arc::new(cozinha_de_teste());
    r.definir_cena(pequena, camera_da_cozinha().alvo);
    assert!(r.malha_acima_do_limite().is_none());
    let o = opcoes_da_cozinha_rapida(15.5, QualidadeRealista::navegacao());
    r.exportar_imagem(
        &camera_da_cozinha(),
        &PedidoExportacao::nova(64, 36, &o),
        None,
    )
    .expect("exportação da cena que cabe");
}

// ---------------------------------------------------------------------------------------------
// ---------------------------------------------------------------------------------------------
// O2: os níveis só existem na GPU no Realista
// ---------------------------------------------------------------------------------------------

/// O buffer dos níveis nasce no primeiro quadro do Realista na navegação e é solto ao sair dele;
/// o Sombreado e o Maquete nunca o têm, mesmo com os níveis já entregues. E a chegada dos níveis
/// (`definir_niveis`) não refaz o buffer da malha completa.
#[test]
fn os_niveis_so_ocupam_a_gpu_no_realista_na_navegacao() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let (cena, niveis) = apartamento_com_niveis();
    let camera = camera_do_apartamento();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena, camera.alvo);
    let envios = r.envios_da_malha();
    r.definir_niveis(niveis);
    assert_eq!(r.objetos_com_niveis(), 12);
    assert_eq!(
        r.envios_da_malha(),
        envios,
        "definir_niveis refez o buffer da malha completa"
    );
    assert_eq!(
        r.memoria_dos_niveis(),
        0,
        "os níveis subiram sem o Realista"
    );
    let sombreado = OpcoesDesenho {
        modo: ModoVista::Sombreado,
        ..OpcoesDesenho::default()
    };
    r.desenhar(&camera, &sombreado, 160, 90);
    assert_eq!(r.memoria_dos_niveis(), 0, "níveis na GPU no Sombreado");
    // Realista na navegação: criados.
    let nav = opcoes_do_apartamento(QualidadeRealista::navegacao());
    desenhar(&mut r, &camera, &nav, 160, 90);
    assert!(r.memoria_dos_niveis() > 0);
    assert!(r.estatisticas_realista().unwrap().com_nivel > 0);
    assert_eq!(r.envios_da_malha(), envios);
    // Os modos antigos soltam.
    r.desenhar(&camera, &sombreado, 160, 90);
    assert_eq!(
        r.memoria_dos_niveis(),
        0,
        "os níveis ficaram ao sair do Realista"
    );
    let maquete = OpcoesDesenho {
        modo: ModoVista::Maquete {
            variante: vista3d::VarianteMaquete::Colorida,
        },
        ..OpcoesDesenho::default()
    };
    desenhar(&mut r, &camera, &nav, 160, 90);
    assert!(r.memoria_dos_niveis() > 0);
    r.desenhar(&camera, &maquete, 160, 90);
    assert_eq!(r.memoria_dos_niveis(), 0);
    // E voltam, iguais, ao reentrar no Realista.
    let a = desenhar(&mut r, &camera, &nav, 160, 90);
    assert!(r.memoria_dos_niveis() > 0);
    let b = desenhar(&mut r, &camera, &nav, 160, 90);
    assert!(a == b);
}

// ---------------------------------------------------------------------------------------------
// Modo de compatibilidade
// ---------------------------------------------------------------------------------------------

fn sem_float() -> Capacidades {
    Capacidades {
        hdr_renderizavel: false,
        ao_renderizavel: false,
        compute: false,
        limite_de_binding: 0,
        limite_de_buffer: 0,
        nome: "simulada sem float renderizável".into(),
    }
}

#[test]
fn o_modo_automatico_na_placa_boa_e_o_normal_dao_os_mesmos_bytes() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let cena = Arc::new(cozinha_de_teste());
    let camera = camera_da_cozinha();
    let mut a = Renderizador::novo(&device, &queue);
    a.definir_cena(cena.clone(), camera.alvo);
    let automatico = opcoes_da_cozinha_rapida(16.0, QualidadeRealista::navegacao());
    let mut normal = automatico.clone();
    normal.compatibilidade = ModoCompatibilidade::Normal;
    let x = desenhar(&mut a, &camera, &automatico, 320, 180);
    let y = desenhar(&mut a, &camera, &normal, 320, 180);
    assert!(x == y);
    // Float renderizável: nada de 8 bits.
    let (hdr, ao) = a.formatos_dos_alvos_realista().unwrap();
    if !a.capacidades().incompleta() {
        assert_eq!(hdr, wgpu_::TextureFormat::Rgba16Float);
        assert_eq!(ao, wgpu_::TextureFormat::R16Float);
    }
}

#[test]
fn o_modo_compativel_forcado_desenha_algo_parecido_com_menos_recursos() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let cena = Arc::new(cozinha_de_teste());
    let camera = camera_da_cozinha();
    for qualidade in [
        QualidadeRealista::navegacao(),
        QualidadeRealista::imagem_final(),
    ] {
        let normal = opcoes_da_cozinha_rapida(16.0, qualidade);
        let mut compat = normal.clone();
        compat.compatibilidade = ModoCompatibilidade::Compativel;
        let mut r = Renderizador::novo(&device, &queue);
        r.definir_cena(cena.clone(), camera.alvo);
        let a = desenhar(&mut r, &camera, &normal, 320, 180);
        let mem_normal = r.memoria_realista().unwrap();
        let b = desenhar(&mut r, &camera, &compat, 320, 180);
        let mem_compat = r.memoria_realista().unwrap();
        assert!(a != b, "o modo compatível não mudou nada");
        let (la, lb) = (luminancia_media(&a), luminancia_media(&b));
        assert!(lb > 0.05, "imagem compatível escura demais: {lb}");
        assert!((la - lb).abs() < 0.08, "luminância {la:.3} contra {lb:.3}");
        assert!(
            diferenca_media(&a, &b) < 12.0,
            "o modo compatível ficou muito diferente"
        );
        // Uma cascata só e sombra menor: os mapas de sombra ocupam menos.
        assert!(
            mem_compat.sombra < mem_normal.sombra,
            "sombra {} contra {}",
            mem_compat.sombra,
            mem_normal.sombra
        );
    }
}

#[test]
fn sem_float_renderizavel_os_alvos_caem_para_8_bits_e_a_imagem_continua_plausivel() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let cena = Arc::new(cozinha_de_teste());
    let camera = camera_da_cozinha();
    for qualidade in [
        QualidadeRealista::navegacao(),
        QualidadeRealista::imagem_final(),
    ] {
        let opcoes = opcoes_da_cozinha_rapida(16.0, qualidade);
        let mut normal = Renderizador::novo(&device, &queue);
        normal.definir_cena(cena.clone(), camera.alvo);
        let a = desenhar(&mut normal, &camera, &opcoes, 320, 180);
        let mem_normal = normal.memoria_realista().unwrap();

        // A placa que "não desenha em float": o modo `Normal` pedido pelo usuário não vale.
        let mut pedido_normal = opcoes.clone();
        pedido_normal.compatibilidade = ModoCompatibilidade::Normal;
        let mut r = Renderizador::novo_com_capacidades(&device, &queue, sem_float());
        r.definir_cena(cena.clone(), camera.alvo);
        let b = desenhar(&mut r, &camera, &pedido_normal, 320, 180);
        let (hdr, ao) = r.formatos_dos_alvos_realista().unwrap();
        assert_eq!(hdr, wgpu_::TextureFormat::Rgba8UnormSrgb);
        assert_eq!(ao, wgpu_::TextureFormat::R8Unorm);
        let mem = r.memoria_realista().unwrap();
        assert!(
            mem.alvos < mem_normal.alvos,
            "alvos de 8 bits ocupam {} contra {}",
            mem.alvos,
            mem_normal.alvos
        );
        let (la, lb) = (luminancia_media(&a), luminancia_media(&b));
        assert!(lb > 0.05, "imagem de 8 bits escura demais: {lb}");
        assert!((la - lb).abs() < 0.10, "luminância {la:.3} contra {lb:.3}");
        assert!(
            diferenca_media(&a, &b) < 18.0,
            "a imagem de 8 bits ficou muito diferente"
        );
        // Sem erro de validação no caminho todo (o escopo de erros devolve `None`).
        let (_, erro) = r.capturar_erros_de_gpu(|r| {
            desenhar(r, &camera, &opcoes, 320, 180);
        });
        assert!(erro.is_none(), "erro de GPU no modo de 8 bits: {erro:?}");
    }
}

#[test]
fn o_teto_do_raio_do_gtao_no_modo_compativel_reduz_os_blocos_da_exportacao() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let cena = Arc::new(cozinha_de_teste());
    let camera = camera_da_cozinha();
    let final_ = opcoes_da_cozinha_rapida(16.0, QualidadeRealista::imagem_final());
    let mut compat = final_.clone();
    compat.compatibilidade = ModoCompatibilidade::Compativel;
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena, camera.alvo);
    // 960 x 540 com textura de 768: a margem normal é 0,3 x 540 + 9 = 171 -> 192 (blocos de 384
    // úteis, 6 blocos); a do modo compatível, 96 + 9 = 105 -> 128 (blocos de 512, 4 blocos).
    let mut alta = |o: &OpcoesRealista| {
        let mut p = PedidoExportacao::nova(960, 540, o);
        p.limite_de_textura = Some(768);
        r.exportar_imagem(&camera, &p, None).expect("exportação")
    };
    let normal = alta(&final_);
    let comp = alta(&compat);
    assert!(
        comp.margem < normal.margem,
        "margem compat {} contra normal {}",
        comp.margem,
        normal.margem
    );
    assert!(
        comp.blocos < normal.blocos,
        "blocos compat {} contra normal {}",
        comp.blocos,
        normal.blocos
    );
    let (ln, lc) = (
        normal.cor.iter().map(|&v| f64::from(v)).sum::<f64>(),
        comp.cor.iter().map(|&v| f64::from(v)).sum::<f64>(),
    );
    assert!((ln - lc).abs() / ln < 0.15, "luminância total {ln} {lc}");
}

/// Uma decoração de duas peças acima do teto total perde só a peça mais pesada: a outra continua desenhada e
/// aparece na imagem de ids com o id do objeto; no lugar da que saiu não sobra nada. As duas peças ficam em
/// lugares separados do plano, enquadradas pela câmera. O aviso diz qual peça saiu, nenhum objeto inteiro
/// sai, e a exportação de imagem continua recusada.
#[test]
fn uma_decoracao_acima_do_teto_perde_so_a_peca_mais_pesada() {
    let _guarda = trava_de_gpu();
    let Some((device, queue)) = criar_dispositivo_com_buffer_pequeno(4 << 20) else {
        if exigir_gpu() {
            panic!("sem adaptador wgpu, e AXIORDOS_EXIGIR_GPU=1 pede um");
        }
        eprintln!("AVISO: sem adaptador wgpu; teste de GPU ignorado");
        return;
    };
    // Duas peças de 2000 triângulos (4000 ao todo): a Tampo à esquerda, a Gaveta à direita, separadas no plano.
    // Com teto de 3000 sai a Gaveta (a de trás da lista, no empate).
    let malha = vista3d::MalhaMundo {
        posicoes: vec![
            [0.0, 0.0, 0.0],
            [1000.0, 0.0, 0.0],
            [0.0, 1000.0, 0.0],
            [2000.0, 0.0, 0.0],
            [3000.0, 0.0, 0.0],
            [2000.0, 1000.0, 0.0],
        ],
        triangulos: (0..4000)
            .map(|i| if i < 2000 { [0, 1, 2] } else { [3, 4, 5] })
            .collect(),
        cores: vec![[200, 200, 200, 255]; 4000],
        ..vista3d::MalhaMundo::default()
    };
    let mut cena_vista = CenaVista::vazia();
    cena_vista.adicionar(
        vista3d::ReferenciaObjeto::Decoracao {
            malha: modelo::Id::novo(),
        },
        "Armário".into(),
        malha,
    );
    cena_vista.objetos[0].pecas = vec![
        vista3d::PecaDoObjeto {
            nome: "Tampo".into(),
            no: 0,
            triangulos: 0..2000,
        },
        vista3d::PecaDoObjeto {
            nome: "Gaveta".into(),
            no: 1,
            triangulos: 2000..4000,
        },
    ]
    .into();
    let cena = Arc::new(cena_vista);
    let camera =
        vista3d::camera_isometrica_para([[0.0, 0.0, 0.0], [3000.0, 1000.0, 0.0]], 160.0 / 90.0);
    let desenho = OpcoesDesenho {
        modo: ModoVista::default(),
        ..OpcoesDesenho::default()
    };

    // A cena inteira (teto que cabe tudo) e a cortada (teto de 3000), desenhadas com a mesma câmera.
    let mut inteira = Renderizador::novo(&device, &queue);
    inteira.definir_teto_total_de_triangulos(10_000);
    let (_, erro) = inteira.capturar_erros_de_gpu(|r| {
        r.definir_cena(cena.clone(), camera.alvo);
        r.desenhar(&camera, &desenho, 160, 90);
    });
    assert_eq!(erro, None, "erro da placa com a cena inteira");
    let ids_inteira = inteira.ler_imagem_id().expect("ids").dados;

    let mut r = Renderizador::novo(&device, &queue);
    r.definir_teto_total_de_triangulos(3_000);
    let (_, erro) = r.capturar_erros_de_gpu(|r| {
        r.definir_cena(cena.clone(), camera.alvo);
        r.desenhar(&camera, &desenho, 160, 90);
    });
    assert_eq!(erro, None, "erro da placa com a cena grande");
    let e = r
        .malha_acima_do_limite()
        .expect("o aviso de que a cena não coube")
        .clone();
    assert!(e.omitidos.is_empty(), "nenhum objeto inteiro sai");
    assert_eq!(e.pecas.len(), 1);
    assert_eq!(e.pecas[0].nome, "Gaveta");
    assert_eq!(e.pecas[0].triangulos, 2000);

    // Na imagem de ids: onde a peça que ficou aparece, o id do objeto; onde só a que saiu aparecia, nada.
    let ids_cortada = r.ler_imagem_id().expect("ids").dados;
    let objeto = 1u32;
    let largura = 160usize;
    let mut ficou = Vec::new();
    let mut saiu = Vec::new();
    for (p, (&antes, &depois)) in ids_inteira.iter().zip(&ids_cortada).enumerate() {
        assert!(depois == 0 || depois == objeto, "pixel {p} com id {depois}");
        if depois == objeto {
            ficou.push(p % largura);
        }
        if antes == objeto && depois == 0 {
            saiu.push(p % largura);
        }
    }
    assert!(
        !ficou.is_empty(),
        "a peça que ficou aparece com o id do objeto"
    );
    assert!(!saiu.is_empty(), "a peça que saiu aparecia na cena inteira");
    let media = |v: &[usize]| v.iter().sum::<usize>() as f64 / v.len() as f64;
    assert!(
        media(&ficou) < media(&saiu),
        "a peça que ficou (esquerda) e a que saiu (direita) estão em lugares separados"
    );

    // A cena desenhada tem a outra peça (2000 triângulos) e o objeto continua com a malha.
    let desenhada = r.cena_desenhada().expect("cena desenhada");
    assert_eq!(desenhada.objetos[0].malha.triangulos.len(), 2000);
    assert_eq!(desenhada.objetos[0].pecas.len(), 1);
    assert_eq!(desenhada.objetos[0].pecas[0].nome, "Tampo");
    // A exportação não entrega uma imagem sem a peça.
    let opcoes = opcoes_do_apartamento(QualidadeRealista::navegacao());
    match r.exportar_imagem(&camera, &PedidoExportacao::nova(160, 90, &opcoes), None) {
        Err(ErroExportacao::CenaAcimaDoLimite(x)) => assert_eq!(x, e),
        outro => panic!(
            "esperava recusar a exportação, veio {:?}",
            outro.map(|i| i.blocos)
        ),
    }
}
