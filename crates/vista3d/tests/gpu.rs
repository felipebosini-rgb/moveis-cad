//! Testes que precisam de GPU. Sem adaptador (o CI não tem placa), cada teste avisa e passa.
//! Com adaptador de software (lavapipe/llvmpipe) eles rodam de verdade.
//!
//! Com a variável de ambiente `AXIORDOS_EXIGIR_GPU=1`, a falta de adaptador é **falha** (o CI
//! que instala o lavapipe a usa, para os testes não passarem em branco).

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use vista3d::wgpu as wgpu_;

use modelo::{Id, Transformacao};
use vista3d::{
    CameraVista, CenaVista, MalhaMundo, ModoVista, OpcoesDesenho, Projecao, ReferenciaObjeto,
    Renderizador,
};

/// Cria o dispositivo wgpu (a instância fica só durante a criação; o `Device` a mantém viva).
fn criar_dispositivo() -> Option<(wgpu_::Device, wgpu_::Queue)> {
    let instancia =
        wgpu_::Instance::new(wgpu_::InstanceDescriptor::new_without_display_handle_from_env());
    let adaptador = pollster::block_on(instancia.request_adapter(&wgpu_::RequestAdapterOptions {
        power_preference: wgpu_::PowerPreference::LowPower,
        ..Default::default()
    }))
    .ok()?;
    // Os mesmos limites mínimos que o Slint pede (sem buffers de armazenamento, por exemplo):
    // o renderizador precisa funcionar com eles.
    pollster::block_on(adaptador.request_device(&wgpu_::DeviceDescriptor {
        required_limits: wgpu_::Limits::downlevel_webgl2_defaults(),
        ..Default::default()
    }))
    .ok()
}

/// Dispositivo compartilhado por todos os testes deste arquivo, criado uma única vez.
///
/// Por que não um por teste: o harness roda os testes em threads paralelas, e criar/destruir
/// `Instance`/`Device` ao mesmo tempo derrubou o lavapipe (mesa 26.2.4) com SIGSEGV no CI. Um
/// `static` nunca é destruído, então também não há destruição do dispositivo concorrente ao
/// fim do processo. `Device` e `Queue` são `Clone` (contagem de referências).
fn dispositivo() -> Option<(wgpu_::Device, wgpu_::Queue)> {
    static DISPOSITIVO: OnceLock<Option<(wgpu_::Device, wgpu_::Queue)>> = OnceLock::new();
    DISPOSITIVO.get_or_init(criar_dispositivo).clone()
}

/// Serializa os testes de GPU: o lavapipe não é seguro para uso concorrente a partir de várias
/// threads, mesmo com um único dispositivo. A guarda é tomada no início de cada teste e fica
/// viva até o fim dele. Tolera envenenamento: um teste que falhou (panic) não deve fazer os
/// seguintes falharem em cascata com `PoisonError`.
fn trava_de_gpu() -> MutexGuard<'static, ()> {
    static TRAVA: Mutex<()> = Mutex::new(());
    TRAVA.lock().unwrap_or_else(|e| e.into_inner())
}

/// Se a falta de adaptador deve falhar o teste (`AXIORDOS_EXIGIR_GPU` diferente de vazio e
/// de `0`).
fn exigir_gpu() -> bool {
    std::env::var("AXIORDOS_EXIGIR_GPU").is_ok_and(|v| !v.is_empty() && v != "0")
}

/// Devolve `(guarda, device, queue)`; usar como `let (_guarda, device, queue) = ...` para a
/// guarda viver até o fim do teste (e ser solta depois de `device`, `queue` e do renderizador).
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

/// Duas caixas: o id 1 no centro e o id 2 mais à direita, e a câmera olhando de frente.
fn cena_de_teste() -> (Arc<CenaVista>, CameraVista) {
    let mut c = CenaVista::vazia();
    let a = MalhaMundo::caixa_orientada(
        &Transformacao::translacao(-250.0, -250.0, -250.0),
        500.0,
        500.0,
        500.0,
        [200, 60, 60, 255],
    );
    let b = MalhaMundo::caixa_orientada(
        &Transformacao::translacao(1000.0, -250.0, -250.0),
        500.0,
        500.0,
        500.0,
        [60, 60, 200, 255],
    );
    c.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "a".into(),
        a,
    );
    c.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "b".into(),
        b,
    );
    let camera = CameraVista {
        olho: [500.0, -4000.0, 0.0],
        alvo: [500.0, 0.0, 0.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 45.0,
        },
        perto: 100.0,
        longe: 20_000.0,
    };
    (Arc::new(c), camera)
}

#[test]
fn imagem_de_id_tem_o_id_do_objeto_no_pixel_certo() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let (cena, camera) = cena_de_teste();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena.clone(), camera.alvo);
    let (w, h) = (200, 100);
    r.desenhar(&camera, &OpcoesDesenho::default(), w, h);

    // O alvo da câmera (x = 500) fica no vão entre as duas caixas: fundo.
    assert_eq!(r.ler_id_em(w / 2, h / 2), 0);
    // Cada caixa aparece de um lado do centro: procura-as na imagem inteira.
    let img = r.ler_imagem_id().unwrap();
    assert_eq!((img.largura, img.altura), (w, h));
    let ids: std::collections::BTreeSet<u32> = img.dados.iter().copied().collect();
    assert_eq!(ids, [0, 1, 2].into_iter().collect());
    // A caixa 1 (esquerda) está à esquerda do centro, a 2 à direita.
    let esq = (0..w).find(|x| img.id_em(*x, h / 2) != 0).unwrap();
    assert_eq!(img.id_em(esq, h / 2), 1);
    let dir = (0..w).rev().find(|x| img.id_em(*x, h / 2) != 0).unwrap();
    assert_eq!(img.id_em(dir, h / 2), 2);
    // Leitura de um pixel só bate com a imagem inteira.
    assert_eq!(r.ler_id_em(esq, h / 2), 1);
    assert_eq!(r.ler_id_em(dir, h / 2), 2);
}

#[test]
fn pixel_do_centro_e_o_id_do_objeto_quando_a_camera_olha_para_ele() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let (cena, mut camera) = cena_de_teste();
    camera.alvo = [0.0, 0.0, 0.0];
    camera.olho = [0.0, -4000.0, 0.0];
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena, camera.alvo);
    r.desenhar(&camera, &OpcoesDesenho::default(), 160, 120);
    assert_eq!(r.ler_id_em(80, 60), 1);
    assert_eq!(r.ler_id_em(0, 0), 0);
    assert_eq!(r.ler_id_em(10_000, 10_000), 0);
}

#[test]
fn objeto_de_tras_nao_aparece_na_imagem_de_id() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut c = CenaVista::vazia();
    let frente = MalhaMundo::caixa_orientada(
        &Transformacao::translacao(-500.0, -1000.0, -500.0),
        1000.0,
        100.0,
        1000.0,
        [255, 0, 0, 255],
    );
    let atras = MalhaMundo::caixa_orientada(
        &Transformacao::translacao(-500.0, 500.0, -500.0),
        1000.0,
        100.0,
        1000.0,
        [0, 255, 0, 255],
    );
    // O objeto de trás é inserido primeiro: a profundidade, não a ordem, decide.
    c.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "atras".into(),
        atras,
    );
    c.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "frente".into(),
        frente,
    );
    let camera = CameraVista {
        olho: [0.0, -4000.0, 0.0],
        alvo: [0.0, 0.0, 0.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 45.0,
        },
        perto: 100.0,
        longe: 20_000.0,
    };
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(Arc::new(c), camera.alvo);
    r.desenhar(&camera, &OpcoesDesenho::default(), 100, 100);
    assert_eq!(r.ler_id_em(50, 50), 2);
}

#[test]
fn todos_os_modos_desenham_e_o_contorno_aparece_so_na_selecao() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let (cena, camera) = cena_de_teste();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena, camera.alvo);
    let (w, h) = (200, 100);

    let mut sem_selecao = None;
    for modo in [
        ModoVista::Sombreado,
        ModoVista::SombreadoComArestas,
        ModoVista::RaioX,
        ModoVista::SoArestas,
    ] {
        r.desenhar(
            &camera,
            &OpcoesDesenho {
                modo,
                ..Default::default()
            },
            w,
            h,
        );
        let img = r.ler_imagem_cor().unwrap();
        assert_eq!(img.dados.len(), (w * h * 4) as usize);
        // O fundo (canto) tem a cor de fundo e a imagem não é toda igual.
        assert_eq!(&img.dados[0..3], &[236, 238, 242], "{modo:?}");
        assert!(
            img.dados
                .chunks_exact(4)
                .any(|p| p[0..3] != [236, 238, 242]),
            "{modo:?}"
        );
        if modo == ModoVista::SombreadoComArestas {
            sem_selecao = Some(img);
        }
    }

    // Com seleção: aparecem pixels laranja (contorno), e só neles a imagem muda.
    r.desenhar(
        &camera,
        &OpcoesDesenho {
            selecionados: &[1],
            ..Default::default()
        },
        w,
        h,
    );
    let com = r.ler_imagem_cor().unwrap();
    let sem = sem_selecao.unwrap();
    let laranja = com
        .dados
        .chunks_exact(4)
        .filter(|p| p[0] > 240 && (120..160).contains(&p[1]) && p[2] < 40)
        .count();
    assert!(laranja > 20, "contorno ausente: {laranja} pixels laranja");
    // O centro da caixa selecionada continua com a cor do objeto (o contorno não troca a cor).
    let miolo = |img: &vista3d::ImagemCor, x: u32, y: u32| {
        let i = ((y * img.largura + x) * 4) as usize;
        [img.dados[i], img.dados[i + 1], img.dados[i + 2]]
    };
    let esq = (0..w).find(|x| r.ler_id_em(*x, h / 2) == 1).unwrap();
    let centro = esq + 8;
    assert_eq!(miolo(&com, centro, h / 2), miolo(&sem, centro, h / 2));
}

#[test]
fn quadro_pode_mudar_de_tamanho_e_a_imagem_de_id_acompanha() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let (cena, camera) = cena_de_teste();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena, camera.alvo);
    r.desenhar(&camera, &OpcoesDesenho::default(), 64, 64);
    assert_eq!(r.tamanho(), Some((64, 64)));
    r.desenhar(&camera, &OpcoesDesenho::default(), 333, 77);
    let img = r.ler_imagem_id().unwrap();
    assert_eq!((img.largura, img.altura), (333, 77));
    assert_eq!(img.dados.len(), 333 * 77);
}

#[test]
fn camera_longe_da_origem_refaz_a_malha_e_continua_acertando() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let longe = [30_000_000.0, 20_000_000.0, 0.0];
    let mut c = CenaVista::vazia();
    c.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "obra".into(),
        MalhaMundo::caixa_orientada(
            &Transformacao::translacao(longe[0] - 500.0, longe[1] - 500.0, -500.0),
            1000.0,
            1000.0,
            1000.0,
            [0, 150, 0, 255],
        ),
    );
    let camera = CameraVista {
        olho: [longe[0], longe[1] - 4000.0, 0.0],
        alvo: longe,
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 45.0,
        },
        perto: 100.0,
        longe: 20_000.0,
    };
    let mut r = Renderizador::novo(&device, &queue);
    // Origem inicial longe da câmera: o renderizador refaz a malha no primeiro quadro.
    r.definir_cena(Arc::new(c), [0.0; 3]);
    r.desenhar(&camera, &OpcoesDesenho::default(), 100, 100);
    assert_eq!(r.origem(), camera.alvo);
    assert_eq!(r.ler_id_em(50, 50), 1);
}

#[test]
fn orbitar_com_o_alvo_parado_nao_refaz_a_malha() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let (cena, mut camera) = cena_de_teste();
    camera.alvo = [0.0, 0.0, 0.0];
    camera.olho = [0.0, -30_000.0, 0.0];
    camera.longe = 100_000.0;
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena, camera.alvo);
    r.desenhar(&camera, &OpcoesDesenho::default(), 64, 64);
    assert_eq!(r.origem(), [0.0; 3]);
    // O olho dá a volta (30 m de raio): o alvo não saiu do lugar, a origem também não.
    camera.olho = [21_000.0, -21_000.0, 8_000.0];
    r.desenhar(&camera, &OpcoesDesenho::default(), 64, 64);
    assert_eq!(r.origem(), [0.0; 3]);
}

#[test]
fn contorno_funciona_com_mais_de_mil_objetos() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut c = CenaVista::vazia();
    // 1100 caixas em fila: o id 1100 fica na segunda linha da textura de marcas.
    for i in 0..1100 {
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            format!("c{i}"),
            MalhaMundo::caixa_orientada(
                &Transformacao::translacao(f64::from(i) * 300.0, -100.0, -100.0),
                200.0,
                200.0,
                200.0,
                [120, 160, 120, 255],
            ),
        );
    }
    let alvo = [1099.0 * 300.0 + 100.0, 0.0, 0.0];
    let camera = CameraVista {
        olho: [alvo[0], -2000.0, 0.0],
        alvo,
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 45.0,
        },
        perto: 100.0,
        longe: 20_000.0,
    };
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(Arc::new(c), camera.alvo);
    r.desenhar(
        &camera,
        &OpcoesDesenho {
            selecionados: &[1100],
            ..Default::default()
        },
        200,
        150,
    );
    assert_eq!(r.ler_id_em(100, 75), 1100);
    let img = r.ler_imagem_cor().unwrap();
    let laranja = img
        .dados
        .chunks_exact(4)
        .filter(|p| p[0] > 240 && (120..160).contains(&p[1]) && p[2] < 40)
        .count();
    assert!(laranja > 20, "contorno ausente: {laranja}");
}
