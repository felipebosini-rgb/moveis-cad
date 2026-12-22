//! Destaques da escolha do modo de edição (triângulos translúcidos por cima da cena), na GPU, com câmera fixa:
//! o destaque na frente da caixa mistura a cor dele com a de baixo (a face fica visível por baixo do azul); o
//! destaque atrás da caixa não muda nenhum pixel (teste de profundidade); e sem destaque a imagem é a de antes.
//! Sem adaptador, o teste avisa e passa (como em `corte_gpu.rs`); com o lavapipe ele roda de verdade.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use vista3d::wgpu as wgpu_;

use modelo::{Id, Transformacao};
use vista3d::{
    CameraVista, CenaVista, Destaque3d, ImagemCor, MalhaMundo, ModoVista, OpcoesDesenho, Projecao,
    ReferenciaObjeto, Renderizador,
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

fn dispositivo() -> Option<(wgpu_::Device, wgpu_::Queue)> {
    static DISPOSITIVO: OnceLock<Option<(wgpu_::Device, wgpu_::Queue)>> = OnceLock::new();
    DISPOSITIVO.get_or_init(criar_dispositivo).clone()
}

fn trava_de_gpu() -> MutexGuard<'static, ()> {
    static TRAVA: Mutex<()> = Mutex::new(());
    TRAVA.lock().unwrap_or_else(|e| e.into_inner())
}

macro_rules! precisa_de_gpu {
    () => {{
        let guarda = trava_de_gpu();
        match dispositivo() {
            Some((device, queue)) => (guarda, device, queue),
            None => {
                eprintln!("AVISO: sem adaptador wgpu; teste de GPU ignorado");
                return;
            }
        }
    }};
}

/// Uma caixa de 500 mm centrada na origem (z de -250 a 250), vermelha.
fn cena_caixa() -> Arc<CenaVista> {
    let mut c = CenaVista::vazia();
    let malha = MalhaMundo::caixa_orientada(
        &Transformacao::translacao(-250.0, -250.0, -250.0),
        500.0,
        500.0,
        500.0,
        [200, 60, 60, 255],
    );
    c.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "caixa".into(),
        malha,
    );
    Arc::new(c)
}

fn camera() -> CameraVista {
    CameraVista {
        olho: [0.0, -1800.0, 1800.0],
        alvo: [0.0, 0.0, 0.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 45.0,
        },
        perto: 100.0,
        longe: 20_000.0,
    }
}

/// Um quadrado de `2 · meia` mm no plano `y = y0` centrado no eixo, dois triângulos, na cor `cor`.
fn quadrado_em_y(y0: f64, meia: f64, cor: [u8; 4]) -> Vec<Destaque3d> {
    let (a, b, c, d) = (
        [-meia, y0, -meia],
        [meia, y0, -meia],
        [meia, y0, meia],
        [-meia, y0, meia],
    );
    vec![
        Destaque3d { a, b, c, cor },
        Destaque3d { a, b: c, c: d, cor },
    ]
}

fn pixel(img: &ImagemCor, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * img.largura + x) * 4) as usize;
    [img.dados[i], img.dados[i + 1], img.dados[i + 2]]
}

fn quadro(r: &mut Renderizador, destaques: &[Destaque3d]) -> ImagemCor {
    let cam = camera();
    r.desenhar(
        &cam,
        &OpcoesDesenho {
            modo: ModoVista::Sombreado,
            destaques,
            ..Default::default()
        },
        200,
        200,
    );
    r.ler_imagem_cor().unwrap()
}

#[test]
fn destaque_na_frente_mistura_a_cor_e_deixa_a_face_por_baixo_aparecer() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena_caixa(), [0.0; 3]);
    let base = quadro(&mut r, &[]);
    // Azul translúcido (alfa 70 de 255) na frente da face de baixo da caixa (y = -250), mais perto da câmera.
    let azul = [40, 100, 230, 70];
    let destaque = quadrado_em_y(-300.0, 400.0, azul);
    let com = quadro(&mut r, &destaque);

    let mut mudou = 0;
    for y in 0..200 {
        for x in 0..200 {
            if pixel(&base, x, y) != pixel(&com, x, y) {
                mudou += 1;
            }
        }
    }
    assert!(
        mudou > 1000,
        "o destaque aparece na imagem: {mudou} pixels mudaram"
    );

    // No centro, a cor nova é a mistura do destaque (alfa 70 de 255) com a de baixo: translúcido, não tampa.
    let (antes, depois) = (pixel(&base, 100, 100), pixel(&com, 100, 100));
    let a = 70.0 / 255.0;
    for k in 0..3 {
        let esperado = f64::from(antes[k]) * (1.0 - a) + f64::from(azul[k]) * a;
        assert!(
            (f64::from(depois[k]) - esperado).abs() <= 12.0,
            "canal {k}: antes {antes:?}, depois {depois:?}, esperado {esperado:.1}"
        );
    }
    assert_ne!(antes, depois, "o centro muda");
}

#[test]
fn destaque_atras_da_caixa_nao_muda_nenhum_pixel() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena_caixa(), [0.0; 3]);
    let base = quadro(&mut r, &[]);
    // Dentro da caixa, no plano central (y = 0, 200 mm de meia-largura): a câmera vê primeiro as faces da caixa, e o
    // teste de profundidade tira o destaque. A projeção do quadrado cai dentro da silhueta da caixa.
    let atras = quadrado_em_y(0.0, 200.0, [40, 100, 230, 255]);
    let com = quadro(&mut r, &atras);
    let diferentes = (0..200)
        .flat_map(|y| (0..200).map(move |x| (x, y)))
        .filter(|&(x, y)| pixel(&base, x, y) != pixel(&com, x, y))
        .count();
    assert_eq!(diferentes, 0, "o destaque escondido pela caixa não aparece");
}

#[test]
fn sem_destaque_a_imagem_e_a_de_antes() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena_caixa(), [0.0; 3]);
    let a = quadro(&mut r, &[]);
    let b = quadro(&mut r, &[]);
    assert!(
        a.dados == b.dados,
        "sem destaque, a imagem é a mesma de sempre"
    );
    // Um quadro com destaque no meio não deixa resíduo: o quadro seguinte sem destaque é byte a byte igual ao primeiro.
    let azul = [40, 100, 230, 70];
    let com = quadro(&mut r, &quadrado_em_y(-300.0, 400.0, azul));
    assert!(a.dados != com.dados, "o destaque muda a imagem");
    let c = quadro(&mut r, &[]);
    assert!(
        a.dados == c.dados,
        "depois de um destaque, sem destaque, a imagem volta a ser a de antes (byte a byte)"
    );
}
