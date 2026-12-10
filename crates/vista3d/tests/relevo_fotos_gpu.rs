//! Testes de GPU do relevo e da rugosidade das **fotos** do catálogo (PR 5 do acervo). Mesmo padrão
//! de `realista_gpu.rs`: sem adaptador cada teste avisa e passa; com `AXIORDOS_EXIGIR_GPU=1` a
//! falta dele é falha.
//!
//! O que se prova aqui, com imagens geradas por código:
//! - com `relevo_das_fotos` desligado, a imagem é **byte a byte** a da foto sem mapas (a de antes);
//! - ligado, o relevo muda a luz, e o sentido é o certo: a rampa do mapa clareia do lado do sol,
//!   e o relevo **gira com o veio** (0° e 90°). Vale para o **verde** (topo do arquivo) e para o
//!   **vermelho** (direita da imagem): cada canal tem a sua rampa;
//! - a rugosidade do mapa (preto × branco) muda o brilho especular no sentido certo;
//! - um mapa que não decodifica não muda nada (a foto segue só com a cor), sem pânico nem aviso.

use std::sync::{Mutex, MutexGuard, OnceLock};

use modelo::{Id, Transformacao};
use vista3d::realista::Luz;
use vista3d::realista::texturas::{
    self, ImagemDoCatalogo, MapaDeRugosidade, MapasFoto, TexturaCena,
};
use vista3d::wgpu as wgpu_;
use vista3d::{
    Aparencia, CameraVista, CenaVista, ImagemCor, MalhaMundo, ModoVista, OpcoesDesenho,
    OpcoesRealista, OpcoesSol, OrigemDoSol, Projecao, ReferenciaObjeto, Renderizador,
    VeioAparencia,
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

// ---------------------------------------------------------------------------------------------
// Imagens geradas por código
// ---------------------------------------------------------------------------------------------

fn png(img: image::RgbaImage) -> Vec<u8> {
    let mut s = std::io::Cursor::new(Vec::new());
    img.write_to(&mut s, image::ImageFormat::Png).unwrap();
    s.into_inner()
}

/// Foto colorida (um gradiente), para a cor não ser lisa.
fn foto_colorida() -> Vec<u8> {
    let mut img = image::RgbaImage::new(96, 64);
    for (x, y, p) in img.enumerate_pixels_mut() {
        *p = image::Rgba([(x * 2) as u8, (y * 3) as u8, 140, 255]);
    }
    png(img)
}

/// Foto cinza lisa (para medir só a luz).
fn foto_cinza(v: u8) -> Vec<u8> {
    png(image::RgbaImage::from_pixel(
        32,
        32,
        image::Rgba([v, v, v, 255]),
    ))
}

/// Mapa de relevo com uma **rampa**: a inclinação da normal vai de `-amplitude` (no topo do
/// arquivo) a `+amplitude` (na base), em convenção OpenGL (RGB = n × 0,5 + 0,5; verde alto = a
/// normal aponta para o topo do arquivo). A metade cujas normais apontam para o sol é a que
/// clareia.
fn relevo_rampa(amplitude: f32) -> Vec<u8> {
    let a = amplitude.clamp(0.0, 1.0);
    let lado = 64u32;
    let mut img = image::RgbaImage::new(lado, lado);
    for (_, y, p) in img.enumerate_pixels_mut() {
        let v = y as f32 / (lado - 1) as f32;
        let s = a * (2.0 * v - 1.0);
        let z = (1.0 - s * s).max(0.0).sqrt();
        let cod = |c: f32| ((c * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
        *p = image::Rgba([cod(0.0), cod(s), cod(z), 255]);
    }
    png(img)
}

/// Mapa de relevo com uma rampa **só no vermelho**: a inclinação em x vai de `-amplitude` (a
/// esquerda da imagem) a `+amplitude` (a direita), com o verde fixo no meio (128). Em convenção
/// OpenGL, o vermelho alto é a normal apontando para a direita da imagem. Nenhuma variação em y.
fn relevo_rampa_no_vermelho(amplitude: f32) -> Vec<u8> {
    let a = amplitude.clamp(0.0, 1.0);
    let lado = 64u32;
    let mut img = image::RgbaImage::new(lado, lado);
    for (x, _, p) in img.enumerate_pixels_mut() {
        let u = x as f32 / (lado - 1) as f32;
        let s = a * (2.0 * u - 1.0);
        let z = (1.0 - s * s).max(0.0).sqrt();
        let cod = |c: f32| ((c * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
        *p = image::Rgba([cod(s), cod(0.0), cod(z), 255]);
    }
    png(img)
}

/// Mapa de rugosidade (cinza) com o valor `v` em [0, 1].
fn rugosidade_cinza(v: f32) -> Vec<u8> {
    let c = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    png(image::RgbaImage::from_pixel(
        32,
        32,
        image::Rgba([c, c, c, 255]),
    ))
}

// ---------------------------------------------------------------------------------------------
// Cena e opções
// ---------------------------------------------------------------------------------------------

/// Uma foto (com os mapas dados) numa chapa de 1000 × 1000 mm, vista de cima. `veio` gira a
/// textura (graus) no plano da chapa; 0 é o veio como a chapa o dá.
fn cena_da_placa(textura: Option<TexturaCena>, veio_graus: f32) -> std::sync::Arc<CenaVista> {
    let mut c = CenaVista::vazia();
    let mut a = Aparencia::opaca("placa", [128, 128, 128], 0.55, 0.0);
    a.veio = Some(VeioAparencia {
        direcao_graus: veio_graus,
        escala_mm: 0.0,
    });
    if let Some(t) = textura {
        a.textura_cor = Some(c.adicionar_textura(t));
    }
    let id = c.adicionar_aparencia(a);
    let placa = MalhaMundo::caixa_orientada_veio(
        &Transformacao::translacao(-500.0, -500.0, 0.0),
        1000.0,
        1000.0,
        18.0,
        [128, 128, 128, 255],
        vista3d::EixoLocal::X,
    )
    .com_aparencia(id);
    c.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "placa".into(),
        placa,
    );
    std::sync::Arc::new(c)
}

fn camera_de_cima() -> CameraVista {
    CameraVista {
        olho: [0.0, 0.0, 1500.0],
        alvo: [0.0, 0.0, 0.0],
        // Para cima na imagem = +Y do mundo.
        cima: [0.0, 1.0, 0.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 40.0,
        },
        perto: 100.0,
        longe: 10_000.0,
    }
}

/// O sol manual numa direção e altura; sem luz indireta nem oclusão, para medir só o sol e o
/// relevo.
fn opcoes_do_sol(azimute: f64, altura: f64) -> OpcoesRealista {
    let mut o = OpcoesRealista {
        sol: OpcoesSol {
            origem: OrigemDoSol::Manual {
                azimute_graus: azimute,
                altura_graus: altura,
            },
            ..OpcoesSol::default()
        },
        exposicao_ev: 13.5,
        luz_indireta: false,
        oclusao_ambiente: false,
        ..OpcoesRealista::default()
    };
    o.qualidade.lado_textura = 256;
    // Os testes deste arquivo medem o relevo e a rugosidade das fotos: ligados aqui, já que o padrão
    // (`RELEVO_DAS_FOTOS_PADRAO`) é desligado. O teste da opção desligada a põe explicitamente.
    o.relevo_das_fotos = true;
    o
}

fn desenhar(
    device: &wgpu_::Device,
    queue: &wgpu_::Queue,
    cena: std::sync::Arc<CenaVista>,
    opcoes: &OpcoesRealista,
) -> (ImagemCor, Renderizador) {
    let camera = camera_de_cima();
    let mut r = Renderizador::novo(device, queue);
    r.definir_cena(cena, camera.alvo);
    let img = {
        r.desenhar(
            &camera,
            &OpcoesDesenho {
                modo: ModoVista::Realista,
                realista: Some(opcoes),
                ..OpcoesDesenho::default()
            },
            256,
            256,
        );
        r.ler_imagem_cor().expect("imagem de cor")
    };
    (img, r)
}

/// A foto da placa, com os mapas dados.
fn foto_com_mapas(
    cor: Vec<u8>,
    relevo: Option<Vec<u8>>,
    rugosidade: Option<Vec<u8>>,
) -> TexturaCena {
    let mut t = TexturaCena::foto(cor, [1000.0, 1000.0]);
    t.mapas = MapasFoto {
        relevo: relevo.map(ImagemDoCatalogo::nova),
        rugosidade: rugosidade.map(|bytes| MapaDeRugosidade {
            imagem: ImagemDoCatalogo::nova(bytes),
        }),
    };
    t
}

/// Luminância média (0 a 1) de uma janela central da imagem.
fn luminancia_media(img: &ImagemCor, lado: u32) -> f32 {
    let (x0, y0) = (img.largura / 2 - lado / 2, img.altura / 2 - lado / 2);
    let mut soma = 0.0;
    let mut n = 0.0;
    for y in y0..y0 + lado {
        for x in x0..x0 + lado {
            let i = ((y * img.largura + x) * 4) as usize;
            let c = |k: usize| f32::from(img.dados[i + k]) / 255.0;
            soma += 0.2126 * c(0) + 0.7152 * c(1) + 0.0722 * c(2);
            n += 1.0;
        }
    }
    soma / n
}

// ---------------------------------------------------------------------------------------------
// Opção desligada: a imagem é a de antes
// ---------------------------------------------------------------------------------------------

#[test]
fn com_a_opcao_desligada_o_relevo_e_a_rugosidade_nao_mudam_a_imagem() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let so_cor = foto_com_mapas(foto_colorida(), None, None);
    let com_mapas = foto_com_mapas(
        foto_colorida(),
        Some(relevo_rampa(0.5)),
        Some(rugosidade_cinza(0.1)),
    );
    let mut opcoes = opcoes_do_sol(0.0, 25.0);
    opcoes.relevo_das_fotos = false;
    let (antes, _) = desenhar(&device, &queue, cena_da_placa(Some(so_cor), 0.0), &opcoes);
    let (depois, r) = desenhar(
        &device,
        &queue,
        cena_da_placa(Some(com_mapas), 0.0),
        &opcoes,
    );
    assert!(
        antes.dados == depois.dados,
        "com a opção desligada a imagem tem de ser a de antes (byte a byte)"
    );
    assert!(r.avisos_realista().is_empty(), "{:?}", r.avisos_realista());
}

#[test]
fn com_a_opcao_ligada_o_relevo_muda_a_imagem() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let so_cor = foto_com_mapas(foto_colorida(), None, None);
    let com_relevo = foto_com_mapas(foto_colorida(), Some(relevo_rampa(0.5)), None);
    let opcoes = opcoes_do_sol(0.0, 25.0);
    let (sem, _) = desenhar(&device, &queue, cena_da_placa(Some(so_cor), 0.0), &opcoes);
    let (com, _) = desenhar(
        &device,
        &queue,
        cena_da_placa(Some(com_relevo), 0.0),
        &opcoes,
    );
    let diferenca: f32 = sem
        .dados
        .iter()
        .zip(&com.dados)
        .map(|(a, b)| (f32::from(*a) - f32::from(*b)).abs())
        .sum::<f32>()
        / sem.dados.len() as f32;
    assert!(
        diferenca > 3.0,
        "o relevo quase não mudou a luz: {diferenca}"
    );
}

// ---------------------------------------------------------------------------------------------
// Sentido do relevo e veio
// ---------------------------------------------------------------------------------------------

/// Luminância média de uma faixa da imagem (0 a 1): `(x0, x1, y0, y1)` em pixels.
fn luminancia_na_faixa(img: &ImagemCor, (x0, x1, y0, y1): (u32, u32, u32, u32)) -> f32 {
    let mut soma = 0.0;
    let mut n = 0.0;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * img.largura + x) * 4) as usize;
            let c = |k: usize| f32::from(img.dados[i + k]) / 255.0;
            soma += 0.2126 * c(0) + 0.7152 * c(1) + 0.0722 * c(2);
            n += 1.0;
        }
    }
    soma / n
}

/// As quatro faixas da placa (dentro dela, sem a borda): topo, base, esquerda e direita da imagem
/// de 256 px. Com a câmera de cima, a imagem tem +Y para cima.
fn faixas(img: &ImagemCor) -> (f32, f32, f32, f32) {
    (
        luminancia_na_faixa(img, (40, 216, 30, 110)),
        luminancia_na_faixa(img, (40, 216, 146, 226)),
        luminancia_na_faixa(img, (30, 110, 40, 216)),
        luminancia_na_faixa(img, (146, 226, 40, 216)),
    )
}

/// A placa com a rampa do relevo, o sol no azimute e o veio dados, e as faixas (topo, base,
/// esquerda, direita) de luminância.
fn faixas_da_rampa(
    device: &wgpu_::Device,
    queue: &wgpu_::Queue,
    relevo: Option<Vec<u8>>,
    veio_graus: f32,
    azimute: f64,
) -> (f32, f32, f32, f32) {
    let foto = foto_com_mapas(foto_cinza(128), relevo, None);
    let opcoes = opcoes_do_sol(azimute, 25.0);
    let (img, _) = desenhar(
        device,
        queue,
        cena_da_placa(Some(foto), veio_graus),
        &opcoes,
    );
    faixas(&img)
}

#[test]
fn a_rampa_do_relevo_clareia_do_lado_do_sol_e_gira_com_o_veio() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let rampa = || Some(relevo_rampa(0.6));
    // Sem relevo, a placa plana é igual de um lado e do outro.
    let (t, b, e, d) = faixas_da_rampa(&device, &queue, None, 0.0, 180.0);
    assert!(
        (t - b).abs() < 0.01 && (e - d).abs() < 0.01,
        "a placa plana devia ser igual nas metades: {t} {b} {e} {d}"
    );
    // Veio 0°: a metade cuja normal aponta para o sol clareia. Sol em -Y (azimute 180): a metade
    // de cima da vista (a que tem a normal inclinada para -Y); com o sol em +Y (azimute 0), a de
    // baixo.
    let (t, b, _, _) = faixas_da_rampa(&device, &queue, rampa(), 0.0, 180.0);
    assert!(
        t > b + 0.05,
        "o sol em -Y devia clarear a metade de cima: topo {t}, base {b}"
    );
    let (t, b, _, _) = faixas_da_rampa(&device, &queue, rampa(), 0.0, 0.0);
    assert!(
        b > t + 0.05,
        "o sol em +Y devia clarear a metade de baixo: topo {t}, base {b}"
    );
    // Veio 90°: a rampa gira com o veio, então o claro-escuro passa para a esquerda e a direita.
    // Com o sol em -Y (180) o gradiente agora é perpendicular ao sol e some de cima para baixo;
    // com o sol em X (270) aparece de um lado a outro.
    let (t, b, _, _) = faixas_da_rampa(&device, &queue, rampa(), 90.0, 180.0);
    assert!(
        (t - b).abs() < 0.03,
        "com o veio a 90 graus e o sol em -Y não devia haver claro-escuro de cima para baixo: {t} {b}"
    );
    let (_, _, e, d) = faixas_da_rampa(&device, &queue, rampa(), 90.0, 270.0);
    assert!(
        d > e + 0.05,
        "com o veio a 90 graus e o sol em X (270) devia clarear a direita: esquerda {e}, direita {d}"
    );
}

#[test]
fn a_rampa_no_vermelho_clareia_do_lado_do_sol_nos_dois_veios() {
    // A rampa só varia o vermelho, então a luz tem de clarear o lado da imagem para onde o
    // vermelho alto aponta, a direita. Com o veio a 0°, a direita da imagem é +X (leste: azimute
    // 90 no `direcao_do_azimute`, com norte em +Y); com o veio a 90°, é −Y (sul: azimute 180).
    // Antes da inversão do vermelho (ver `foto_para_gpu`), os dois casos saíam trocados.
    let (_guarda, device, queue) = precisa_de_gpu!();
    let rampa = || Some(relevo_rampa_no_vermelho(0.6));
    // Veio 0°, sol em +X: clareia a direita (faixa `dir`) e não o topo/base (a rampa é só em x).
    let (t, b, e, d) = faixas_da_rampa(&device, &queue, rampa(), 0.0, 90.0);
    assert!(
        d > e + 0.05,
        "veio 0 com o sol em +X devia clarear a direita: esquerda {e}, direita {d}"
    );
    assert!(
        (t - b).abs() < 0.03,
        "a rampa é só no vermelho: topo {t} e base {b} não deviam diferir"
    );
    // Veio 0°, sol em -X: o inverso.
    let (_, _, e, d) = faixas_da_rampa(&device, &queue, rampa(), 0.0, 270.0);
    assert!(
        e > d + 0.05,
        "veio 0 com o sol em -X devia clarear a esquerda: esquerda {e}, direita {d}"
    );
    // Veio 90°: a direita da imagem agora é −Y, que aparece embaixo na vista (a faixa `base`).
    // Sol em -Y (180) clareia a base; sol em +Y (0) clareia o topo.
    let (t, b, _, _) = faixas_da_rampa(&device, &queue, rampa(), 90.0, 180.0);
    assert!(
        b > t + 0.05,
        "veio 90 com o sol em -Y devia clarear a base (a direita da imagem): topo {t}, base {b}"
    );
    let (t, b, _, _) = faixas_da_rampa(&device, &queue, rampa(), 90.0, 0.0);
    assert!(
        t > b + 0.05,
        "veio 90 com o sol em +Y devia clarear o topo (a esquerda da imagem): topo {t}, base {b}"
    );
}

// ---------------------------------------------------------------------------------------------
// Rugosidade
// ---------------------------------------------------------------------------------------------

#[test]
fn o_mapa_de_rugosidade_preto_brilha_mais_que_o_branco() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    // Só a luz pontual (sem sol, sem céu): o brilho especular é o da rugosidade. A luz em
    // (600, 0, 1000) e a câmera em (0, 0, 1500) fazem o reflexo no ponto x = 360 mm da placa, que
    // no quadro de 256 px cai perto de (212, 128). Preto (liso) e branco (fosco), mesma cor.
    let opcoes = {
        let mut o = opcoes_do_sol(0.0, 90.0);
        o.sol.intensidade = 0.0;
        o.intensidade_ceu = 0.0;
        o.exposicao_ev = 9.0;
        o.luzes = vec![Luz::pontual([600.0, 0.0, 1000.0], 3000.0, 4000.0)];
        o
    };
    let pico_do_reflexo = |v: f32| {
        let foto = foto_com_mapas(foto_cinza(128), None, Some(rugosidade_cinza(v)));
        let (img, _) = desenhar(&device, &queue, cena_da_placa(Some(foto), 0.0), &opcoes);
        luminancia_na_janela_maxima(&img, 212, 128, 6)
    };
    let liso = pico_do_reflexo(0.1);
    let fosco = pico_do_reflexo(1.0);
    assert!(
        liso > fosco * 1.2,
        "o liso devia brilhar mais que o fosco: liso {liso}, fosco {fosco}"
    );
}

/// Maior luminância (0 a 1) numa janela quadrada de raio `r` em torno de `(cx, cy)`.
fn luminancia_na_janela_maxima(img: &ImagemCor, cx: u32, cy: u32, r: u32) -> f32 {
    let mut m = 0.0f32;
    for y in cy - r..=cy + r {
        for x in cx - r..=cx + r {
            let i = ((y * img.largura + x) * 4) as usize;
            let c = |k: usize| f32::from(img.dados[i + k]) / 255.0;
            m = m.max(0.2126 * c(0) + 0.7152 * c(1) + 0.0722 * c(2));
        }
    }
    m
}

// ---------------------------------------------------------------------------------------------
// Mapa que não lê
// ---------------------------------------------------------------------------------------------

#[test]
fn mapa_que_nao_decodifica_fica_de_fora_e_a_imagem_e_a_da_so_cor() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let opcoes = opcoes_do_sol(0.0, 25.0);
    let so_cor = foto_com_mapas(foto_colorida(), None, None);
    let ruins = foto_com_mapas(
        foto_colorida(),
        Some(b"relevo quebrado".to_vec()),
        Some(b"rugosidade quebrada".to_vec()),
    );
    let (antes, _) = desenhar(&device, &queue, cena_da_placa(Some(so_cor), 0.0), &opcoes);
    let (depois, r) = desenhar(&device, &queue, cena_da_placa(Some(ruins), 0.0), &opcoes);
    assert!(
        antes.dados == depois.dados,
        "mapa ruim não pode mudar a imagem"
    );
    // Sem aviso de mapa (a foto segue como antes), e a cor do material aparece.
    assert!(r.avisos_realista().is_empty(), "{:?}", r.avisos_realista());
}

// ---------------------------------------------------------------------------------------------
// Memória
// ---------------------------------------------------------------------------------------------

#[test]
fn a_camada_de_normais_da_foto_entra_na_memoria_dos_arrays() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let opcoes = opcoes_do_sol(0.0, 25.0);
    let lado = 256;
    let sem = foto_com_mapas(foto_colorida(), None, None);
    let com = foto_com_mapas(foto_colorida(), Some(relevo_rampa(0.5)), None);
    let (_, r_sem) = desenhar(&device, &queue, cena_da_placa(Some(sem), 0.0), &opcoes);
    let (_, r_com) = desenhar(&device, &queue, cena_da_placa(Some(com), 0.0), &opcoes);
    let m_sem = r_sem.memoria_realista().expect("memória");
    let m_com = r_com.memoria_realista().expect("memória");
    // Uma foto: o array de cor são 2 camadas do lado; com relevo, o de normais também (2 camadas
    // do lado), em vez de 1 x 1.
    let esperado = texturas::bytes_dos_arrays(lado, 2, 2) - texturas::bytes_dos_arrays(lado, 2, 0);
    assert_eq!(m_com.texturas - m_sem.texturas, esperado);
}

// ---------------------------------------------------------------------------------------------
// Compatibilidade com a luz do sol e a luz pontual
// ---------------------------------------------------------------------------------------------

#[test]
fn a_luz_pontual_sozinha_tambem_recebe_o_relevo() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let opcoes = {
        let mut o = opcoes_do_sol(0.0, 90.0);
        o.sol.intensidade = 0.0;
        o.intensidade_ceu = 0.0;
        o.oclusao_ambiente = false;
        o.exposicao_ev = 6.0;
        o.luzes = vec![Luz::pontual([-900.0, 0.0, 60.0], 3000.0, 4000.0)];
        o
    };
    let sem = foto_com_mapas(foto_cinza(128), None, None);
    let com = foto_com_mapas(foto_cinza(128), Some(relevo_rampa(0.5)), None);
    let (a, _) = desenhar(&device, &queue, cena_da_placa(Some(sem), 0.0), &opcoes);
    let (b, _) = desenhar(&device, &queue, cena_da_placa(Some(com), 0.0), &opcoes);
    assert!(
        luminancia_media(&b, 64) != luminancia_media(&a, 64),
        "o relevo devia mudar a luz rasante"
    );
}

// ---------------------------------------------------------------------------------------------
// Troca de conjunto: a foto com relevo copiada da origem
// ---------------------------------------------------------------------------------------------

fn madeira(semente: u32) -> TexturaCena {
    TexturaCena::gerada(modelo::PadraoMaterial::Madeira {
        cor_clara: [230, 190, 140],
        cor_escura: [90, 50, 20],
        espacamento_mm: 15.0,
        semente,
    })
}

/// Até 4 placas de 420 mm numa grade 2 x 2, cada uma com a sua aparência e textura.
fn cena_de_placas(texturas: Vec<TexturaCena>) -> std::sync::Arc<CenaVista> {
    let mut c = CenaVista::vazia();
    let posicoes = [
        (-450.0, 30.0),
        (30.0, 30.0),
        (-450.0, -450.0),
        (30.0, -450.0),
    ];
    for (k, t) in texturas.into_iter().enumerate() {
        let mut a = Aparencia::opaca(&format!("placa {k}"), [128, 128, 128], 0.55, 0.0);
        a.veio = Some(VeioAparencia {
            direcao_graus: 0.0,
            escala_mm: 0.0,
        });
        a.textura_cor = Some(c.adicionar_textura(t));
        let id = c.adicionar_aparencia(a);
        let (x, y) = posicoes[k];
        let placa = MalhaMundo::caixa_orientada_veio(
            &Transformacao::translacao(x, y, 0.0),
            420.0,
            420.0,
            18.0,
            [128, 128, 128, 255],
            vista3d::EixoLocal::X,
        )
        .com_aparencia(id);
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            format!("placa {k}"),
            placa,
        );
    }
    std::sync::Arc::new(c)
}

fn desenhar_em(
    r: &mut Renderizador,
    cena: std::sync::Arc<CenaVista>,
    opcoes: &OpcoesRealista,
) -> ImagemCor {
    let camera = camera_de_cima();
    r.definir_cena(cena, camera.alvo);
    r.desenhar(
        &camera,
        &OpcoesDesenho {
            modo: ModoVista::Realista,
            realista: Some(opcoes),
            ..OpcoesDesenho::default()
        },
        256,
        256,
    );
    r.ler_imagem_cor().expect("imagem de cor")
}

#[test]
fn a_foto_com_relevo_copiada_do_conjunto_anterior_sai_igual_a_feita_do_zero() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    // Sol e luz pontual rasante: o relevo e a rugosidade aparecem na imagem.
    let mut op = opcoes_do_sol(30.0, 25.0);
    op.luzes = vec![Luz::pontual([600.0, 0.0, 300.0], 3000.0, 4000.0)];
    // P: foto com relevo e com rugosidade 0,1 (outra que a do material, 0,55).
    let p = || {
        foto_com_mapas(
            foto_colorida(),
            Some(relevo_rampa(0.6)),
            Some(rugosidade_cinza(0.1)),
        )
    };
    // Em S1 a P tem cor 0 e normal 0; em S2, cor 2 e normal 2 (a madeira nova e a foto Q, também
    // com relevo, vêm antes): a cópia tem de levar a cor e a normal para os índices novos, e a
    // rugosidade absoluta junto.
    let s1 = || cena_de_placas(vec![p(), madeira(5)]);
    let s2 = || {
        cena_de_placas(vec![
            madeira(9),
            foto_com_mapas(foto_cinza(150), Some(relevo_rampa_no_vermelho(0.7)), None),
            p(),
            madeira(5),
        ])
    };
    let (do_zero, _) = desenhar(&device, &queue, s2(), &op);
    let mut r = Renderizador::novo(&device, &queue);
    let _ = desenhar_em(&mut r, s1(), &op);
    let depois = desenhar_em(&mut r, s2(), &op);
    assert_eq!(r.conjuntos_de_textura_gerados(), 2);
    let diferentes = do_zero
        .dados
        .iter()
        .zip(&depois.dados)
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(
        diferentes, 0,
        "a S2 feita depois da S1 (com cópias) difere da S2 feita do zero"
    );
}
