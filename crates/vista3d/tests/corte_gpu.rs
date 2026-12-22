//! Plano de corte da vista 3D, na GPU: o que está do lado retirado some, a tampa aparece no corte
//! e a imagem de id segue o mesmo corte. Sem adaptador, cada teste avisa e passa (como em
//! `gpu.rs`); com o lavapipe instalado ele roda de verdade.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use vista3d::wgpu as wgpu_;

use modelo::{Id, Transformacao};
use vista3d::gpu::COR_DA_TAMPA;
use vista3d::{
    CameraVista, CenaVista, FUNDO_MAQUETE, ImagemCor, MalhaMundo, ModoVista, OpcoesDesenho,
    PlanoDeCorte, Projecao, ReferenciaObjeto, Renderizador, VarianteMaquete,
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

/// Uma caixa de 500 mm centrada na origem (z de -250 a 250), id 1.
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

/// Câmera de cima e da frente, olhando para o centro da caixa.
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

fn perto_da_tampa(p: [u8; 3]) -> bool {
    (0..3).all(|i| (i32::from(p[i]) - i32::from(COR_DA_TAMPA[i])).abs() <= 2)
}

fn pixel(img: &ImagemCor, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * img.largura + x) * 4) as usize;
    [img.dados[i], img.dados[i + 1], img.dados[i + 2]]
}

fn quadro(
    r: &mut Renderizador,
    modo: ModoVista,
    corte: Option<PlanoDeCorte>,
) -> (ImagemCor, Vec<u32>) {
    r.definir_corte(corte);
    let cam = camera();
    r.desenhar(
        &cam,
        &OpcoesDesenho {
            modo,
            ..Default::default()
        },
        200,
        200,
    );
    let cor = r.ler_imagem_cor().unwrap();
    let ids = r.ler_imagem_id().unwrap().dados;
    (cor, ids)
}

#[test]
fn sem_corte_nao_aparece_tampa() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena_caixa(), [0.0; 3]);
    let (cor, _) = quadro(&mut r, ModoVista::Sombreado, None);
    let tampas = cor
        .dados
        .chunks_exact(4)
        .filter(|p| perto_da_tampa([p[0], p[1], p[2]]))
        .count();
    assert_eq!(tampas, 0, "sem corte não pode haver pixel da cor da tampa");
}

#[test]
fn corte_no_meio_da_caixa_mostra_a_tampa_no_centro() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena_caixa(), [0.0; 3]);
    let plano = PlanoDeCorte::horizontal(0.0);
    let (cor, ids) = quadro(&mut r, ModoVista::Sombreado, Some(plano));
    // O centro da imagem olha para dentro da caixa cortada: a parede de baixo, por dentro.
    assert!(
        perto_da_tampa(pixel(&cor, 100, 100)),
        "centro: {:?}",
        pixel(&cor, 100, 100)
    );
    // A tampa é do objeto: seleciona-se por ela.
    assert_eq!(ids[100 * 200 + 100], 1);
    assert!(
        cor.dados
            .chunks_exact(4)
            .any(|p| perto_da_tampa([p[0], p[1], p[2]]))
    );
}

#[test]
fn plano_acima_da_caixa_nao_muda_a_imagem() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena_caixa(), [0.0; 3]);
    let (sem, ids_sem) = quadro(&mut r, ModoVista::Sombreado, None);
    let (com, ids_com) = quadro(
        &mut r,
        ModoVista::Sombreado,
        Some(PlanoDeCorte::horizontal(400.0)),
    );
    assert_eq!(sem.dados, com.dados);
    assert_eq!(ids_sem, ids_com);
}

#[test]
fn plano_abaixo_da_caixa_tira_tudo_da_imagem_de_id() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena_caixa(), [0.0; 3]);
    let (_, ids) = quadro(
        &mut r,
        ModoVista::Sombreado,
        Some(PlanoDeCorte::horizontal(-400.0)),
    );
    assert!(
        ids.iter().all(|&id| id == 0),
        "nada do objeto pode ser selecionável"
    );
}

#[test]
fn desligar_o_corte_volta_a_imagem_inteira() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena_caixa(), [0.0; 3]);
    let (sem, _) = quadro(&mut r, ModoVista::Sombreado, None);
    let _ = quadro(
        &mut r,
        ModoVista::Sombreado,
        Some(PlanoDeCorte::horizontal(0.0)),
    );
    let (volta, _) = quadro(&mut r, ModoVista::Sombreado, None);
    assert_eq!(sem.dados, volta.dados);
}

#[test]
fn so_arestas_com_plano_abaixo_nao_desenha_nada_do_objeto() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena_caixa(), [0.0; 3]);
    let (_, ids) = quadro(
        &mut r,
        ModoVista::SoArestas,
        Some(PlanoDeCorte::horizontal(-400.0)),
    );
    assert!(ids.iter().all(|&id| id == 0));
}

#[test]
fn raio_x_com_corte_nao_pinta_tampa_na_cena_inteira() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena_caixa(), [0.0; 3]);
    let (cor, _) = quadro(
        &mut r,
        ModoVista::RaioX,
        Some(PlanoDeCorte::horizontal(0.0)),
    );
    let tampas = cor
        .dados
        .chunks_exact(4)
        .filter(|p| perto_da_tampa([p[0], p[1], p[2]]))
        .count();
    assert_eq!(tampas, 0, "no Raio X a tampa não se aplica");
}

const LARGURA_DA_SOBRE_PISO: u32 = 480;
const ALTURA_DA_SOBRE_PISO: u32 = 300;

/// Uma caixa de 600 mm com a base em `base` (mm), sobre um piso de 6 m cujo topo está em z = 0.
/// `chapa` troca a decoração por uma chapa; `piso_primeiro` põe o piso antes ou depois da caixa.
fn cena_sobre_o_piso(chapa: bool, piso_primeiro: bool, base: f64) -> Arc<CenaVista> {
    let adicionar_piso = |c: &mut CenaVista| {
        c.adicionar(
            ReferenciaObjeto::Piso { piso: Id::novo() },
            "piso".into(),
            MalhaMundo::caixa_orientada(
                &Transformacao::translacao(-3000.0, -3000.0, -20.0),
                6000.0,
                6000.0,
                20.0,
                [206, 200, 188, 255],
            ),
        );
    };
    let referencia = if chapa {
        ReferenciaObjeto::Chapa {
            chapa: Id::novo(),
            movel: Id::novo(),
        }
    } else {
        ReferenciaObjeto::Decoracao { malha: Id::novo() }
    };
    let mut c = CenaVista::vazia();
    if piso_primeiro {
        adicionar_piso(&mut c);
    }
    c.adicionar(
        referencia,
        "caixa".into(),
        MalhaMundo::caixa_orientada(
            &Transformacao::translacao(1800.0, 0.0, base),
            600.0,
            600.0,
            600.0,
            [190, 192, 200, 255],
        ),
    );
    if !piso_primeiro {
        adicionar_piso(&mut c);
    }
    Arc::new(c)
}

/// Três câmeras em perspectiva (duas de frente e uma quase de cima) e uma ortogonal, todas
/// olhando para o centro da caixa.
fn cameras_sobre_o_piso() -> [CameraVista; 4] {
    let alvo = [2100.0, 300.0, 150.0];
    let perspectiva = |olho: [f64; 3], cima: [f64; 3]| CameraVista {
        olho,
        alvo,
        cima,
        projecao: Projecao::Perspectiva {
            campo_de_visao: 20.0,
        },
        perto: 50.0,
        longe: 50_000.0,
    };
    [
        perspectiva([2600.0, -2500.0, 2000.0], [0.0, 0.0, 1.0]),
        perspectiva([5200.0, -3000.0, 3500.0], [0.0, 0.0, 1.0]),
        perspectiva([2100.0, 299.0, 7000.0], [0.0, 1.0, 0.0]),
        CameraVista {
            olho: [2100.0, -2500.0, 4000.0],
            alvo,
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Ortogonal { altura: 2000.0 },
            perto: 50.0,
            longe: 50_000.0,
        },
    ]
}

fn modos_sobre_o_piso() -> [ModoVista; 2] {
    [
        ModoVista::Maquete {
            variante: VarianteMaquete::Colorida,
        },
        ModoVista::SombreadoComArestas,
    ]
}

fn menos(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Faixa, em pixels, junto às arestas projetadas da caixa que a amostra deixa de fora. A silhueta
/// da Maquete (variante Colorida) tem 2 px de traço, 1 px de cada lado do limite de id (raios
/// `RAIO_SILHUETA_DENTRO` e `RAIO_SILHUETA_FORA`), e esse limite pode ficar até 1 px da aresta
/// geométrica: 3 px tiram o traço inteiro. Medido com a base a 0 mm, com 2 px dois pontos ainda
/// ficavam colados na borda do traço, a 1,96 e 2,04 px do aro do corte. Nesta câmera 10 mm valem
/// 1,25 px.
const FAIXA_DE_ARESTA_PX: f64 = 3.0;

/// Arestas da caixa na tela, com a base em `base`: o pé e o aro do corte (z = 300), e as verticais
/// até o corte.
fn arestas_da_caixa(base: f64) -> Vec<([f64; 3], [f64; 3])> {
    let mut arestas = Vec::new();
    for z in [base, 300.0] {
        for y in [0.0, 600.0] {
            arestas.push(([1800.0, y, z], [2400.0, y, z]));
        }
        for x in [1800.0, 2400.0] {
            arestas.push(([x, 0.0, z], [x, 600.0, z]));
        }
    }
    for x in [1800.0, 2400.0] {
        for y in [0.0, 600.0] {
            arestas.push(([x, y, base], [x, y, 300.0]));
        }
    }
    arestas
}

/// Distância, em pixels, do ponto `p` ao segmento de `a` a `b`, todos na tela.
fn distancia_ao_segmento(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

/// Pixel (x, y) onde cai a amostra (i, j) da grade, com a base em `base`, ou `None` se ela não
/// vale. A reta até a câmera tem de cruzar o corte dentro da caixa, com 15 mm de folga para as
/// paredes; o pixel tem de estar na tela e a mais de `FAIXA_DE_ARESTA_PX` de uma aresta da caixa.
fn pixel_da_amostra(cam: &CameraVista, i: u32, j: u32, base: f64) -> Option<(u32, u32)> {
    let p = [1800.0 + 10.0 * f64::from(i), 10.0 * f64::from(j), base];
    // Direção do fundo para a câmera: na perspectiva, para o olho; na ortogonal, a do eixo de
    // visão (todas as retas são paralelas).
    let v = match cam.projecao {
        Projecao::Perspectiva { .. } => menos(cam.olho, p),
        Projecao::Ortogonal { .. } => menos(cam.olho, cam.alvo),
    };
    let t = (300.0 - base) / v[2];
    let (x, y) = (p[0] + t * v[0], p[1] + t * v[1]);
    if !(1815.0..2385.0).contains(&x) || !(15.0..585.0).contains(&y) {
        return None;
    }
    let (w, h) = (
        f64::from(LARGURA_DA_SOBRE_PISO),
        f64::from(ALTURA_DA_SOBRE_PISO),
    );
    let (px, py, _) = cam.projetar(p, w, h)?;
    if !(0.0..w).contains(&px) || !(0.0..h).contains(&py) {
        return None;
    }
    let perto_de_aresta = arestas_da_caixa(base).into_iter().any(|(a, b)| {
        match (cam.projetar(a, w, h), cam.projetar(b, w, h)) {
            (Some((ax, ay, _)), Some((bx, by, _))) => {
                distancia_ao_segmento((px, py), (ax, ay), (bx, by)) < FAIXA_DE_ARESTA_PX
            }
            _ => false,
        }
    });
    if perto_de_aresta {
        return None;
    }
    Some((px as u32, py as u32))
}

/// Os (i, j) da grade que valem nas duas bases, 0 e 1 mm. É a mesma lista para os dois lados da
/// comparação: a contagem com a base a 1 mm é o ruído do mesmo conjunto de pontos.
fn amostras_da_grade(cam: &CameraVista) -> Vec<(u32, u32)> {
    let mut amostras = Vec::new();
    for i in 1..60u32 {
        for j in 1..60u32 {
            if pixel_da_amostra(cam, i, j, 0.0).is_some()
                && pixel_da_amostra(cam, i, j, 1.0).is_some()
            {
                amostras.push((i, j));
            }
        }
    }
    amostras
}

/// Quantos pontos de `amostras` (da grade de `amostras_da_grade`) saem com a cor do piso em vez
/// da cor da tampa, com a base em `base`. Devolve `(errados, pontos)`.
fn pontos_da_tampa_errados(
    r: &mut Renderizador,
    cena: Arc<CenaVista>,
    cam: &CameraVista,
    base: f64,
    modo: ModoVista,
    amostras: &[(u32, u32)],
) -> (u32, u32) {
    r.definir_cena(cena, cam.alvo);
    r.definir_corte(Some(PlanoDeCorte::horizontal(300.0)));
    r.desenhar(
        cam,
        &OpcoesDesenho {
            modo,
            fundo: FUNDO_MAQUETE,
            ..Default::default()
        },
        LARGURA_DA_SOBRE_PISO,
        ALTURA_DA_SOBRE_PISO,
    );
    let img = r.ler_imagem_cor().unwrap();
    let (mut errados, mut pontos) = (0, 0);
    for &(i, j) in amostras {
        let (px, py) = pixel_da_amostra(cam, i, j, base)
            .expect("a amostra vale nas duas bases, ver amostras_da_grade");
        let o = ((py * LARGURA_DA_SOBRE_PISO + px) * 4) as usize;
        pontos += 1;
        if !perto_da_tampa([img.dados[o], img.dados[o + 1], img.dados[o + 2]]) {
            errados += 1;
        }
    }
    (errados, pontos)
}

/// A tampa da caixa (a face de trás da base) e o piso ficam no mesmo plano quando a base está
/// em z = 0: a profundidade empata e a cor do piso ganhava pixel a pixel. Com a base a 1 mm, não
/// há disputa de profundidade, e os pontos errados que sobram são só o ruído de borda que já
/// existe ali. Esse ruído é o limite: com a base em 0, a contagem não pode passar dele, na mesma
/// câmera, modo, ordem da cena e tipo de objeto. Os dois lados usam os mesmos pontos, e os pixels
/// a até `FAIXA_DE_ARESTA_PX` de uma aresta da caixa ficam de fora.
#[test]
fn tampa_sobre_o_piso_no_corte_nao_pega_a_cor_do_piso() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let mut falhas = Vec::new();
    for chapa in [false, true] {
        for piso_primeiro in [false, true] {
            for modo in modos_sobre_o_piso() {
                for (k, cam) in cameras_sobre_o_piso().iter().enumerate() {
                    let amostras = amostras_da_grade(cam);
                    let (ruido, pontos) = pontos_da_tampa_errados(
                        &mut r,
                        cena_sobre_o_piso(chapa, piso_primeiro, 1.0),
                        cam,
                        1.0,
                        modo,
                        &amostras,
                    );
                    let (errados, _) = pontos_da_tampa_errados(
                        &mut r,
                        cena_sobre_o_piso(chapa, piso_primeiro, 0.0),
                        cam,
                        0.0,
                        modo,
                        &amostras,
                    );
                    let rotulo = format!(
                        "chapa={chapa} piso_primeiro={piso_primeiro} modo={modo:?} camera={k}: \
                         base 0 errados {errados}, limite (ruido com base 1 mm) {ruido} de {pontos}"
                    );
                    assert!(pontos > 0, "a câmera não viu o fundo da caixa: {rotulo}");
                    // Sem isto, um quadro todo com a cor do piso daria limite igual ao erro e passaria.
                    assert!(
                        ruido * 2 < pontos,
                        "com a base a 1 mm a tampa tem de dominar os pontos: {rotulo}"
                    );
                    if errados > ruido {
                        falhas.push(rotulo);
                    }
                }
            }
        }
    }
    assert!(
        falhas.is_empty(),
        "pontos da tampa com cor do piso acima do ruído de borda:\n{}",
        falhas.join("\n")
    );
}
