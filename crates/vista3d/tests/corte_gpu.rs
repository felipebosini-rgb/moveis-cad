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

/// Caixa de tudo da cena de `cena_sobre_o_piso`: o piso de 6 m (z de -20 a 0) e a caixa (até 601
/// mm, com a base a 1 mm).
const CAIXA_DE_TUDO: ([f64; 3], [f64; 3]) = ([-3000.0, -3000.0, -20.0], [3000.0, 3000.0, 601.0]);

fn modulo(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// Câmera em perspectiva como o programa a monta: olho e cima pela órbita (`Camera::direcoes`
/// em `crates/editor/src/camera.rs`), e planos como `Camera::para_vista`. O `vista3d` não depende
/// do `editor`, então a conta é copiada aqui: se ela mudar lá, mude aqui.
fn camera_do_programa(alvo: [f64; 3], distancia: f64, azimute: f64, elevacao: f64) -> CameraVista {
    let (az, el) = (azimute.to_radians(), elevacao.to_radians());
    let para_olho = [az.sin() * el.cos(), -az.cos() * el.cos(), el.sin()];
    let frente = [-para_olho[0], -para_olho[1], -para_olho[2]];
    let direita = [az.cos(), az.sin(), 0.0];
    let cima = [
        direita[1] * frente[2] - direita[2] * frente[1],
        direita[2] * frente[0] - direita[0] * frente[2],
        direita[0] * frente[1] - direita[1] * frente[0],
    ];
    let cima = {
        let n = modulo(cima);
        [cima[0] / n, cima[1] / n, cima[2] / n]
    };
    let (min, max) = CAIXA_DE_TUDO;
    let centro = [
        (min[0] + max[0]) / 2.0,
        (min[1] + max[1]) / 2.0,
        (min[2] + max[2]) / 2.0,
    ];
    let diagonal = modulo(menos(max, min));
    let extensao = modulo(menos(centro, alvo)) + diagonal / 2.0;
    CameraVista {
        olho: [
            alvo[0] + para_olho[0] * distancia,
            alvo[1] + para_olho[1] * distancia,
            alvo[2] + para_olho[2] * distancia,
        ],
        alvo,
        cima,
        projecao: Projecao::Perspectiva {
            campo_de_visao: 45.0,
        },
        perto: (distancia * 0.01).clamp(1.0, 500.0),
        longe: ((distancia + extensao) * 2.0).max(1000.0),
    }
}

/// Três câmeras do programa com a caixa no alvo, ao dobro e ao quádruplo da distância. 1494 mm é
/// a distância que `Camera::enquadrar` dá a uma caixa de 600 mm (diagonal 1039 mm, margem de 10%,
/// 45 graus, 480 x 300).
fn cameras_do_programa() -> [CameraVista; 3] {
    let alvo = [2100.0, 300.0, 150.0];
    [1.0, 2.0, 4.0].map(|k| camera_do_programa(alvo, 1494.0 * k, 10.0, 50.0))
}

/// Pixel (x, y) onde cai a amostra (i, j) da grade, com a base em `base`, ou `None` se ela não
/// vale. A reta até a câmera tem de cruzar o corte dentro da caixa, com 15 mm de folga para as
/// paredes; o pixel tem de estar na tela.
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

/// Pontos de `amostras` (da grade de `amostras_da_grade`) com a base em `base`, em um quadro com o
/// corte e o modo dados. Devolve `(errados, tampas, pontos)`: `errados` são os que não saem com a
/// cor da tampa e também não são traço de aresta.
///
/// O traço não conta como erro, e isso não esconde mancha: um pixel de aresta é desenhado por
/// cima da tampa (o passe de linhas ganha por 4e-6 de profundidade), nos dois modos. Para saber
/// quais pixels são traço, o mesmo quadro é refeito em "Só arestas", em que o fundo é pintado da
/// cor do fundo e só sobram as linhas. Nada além disso é descontado.
fn pontos_da_tampa_errados(
    r: &mut Renderizador,
    cena: Arc<CenaVista>,
    cam: &CameraVista,
    base: f64,
    modo: ModoVista,
    amostras: &[(u32, u32)],
) -> (u32, u32, u32) {
    r.definir_cena(cena, cam.alvo);
    r.definir_corte(Some(PlanoDeCorte::horizontal(300.0)));
    let opcoes = |modo| OpcoesDesenho {
        modo,
        fundo: FUNDO_MAQUETE,
        ..Default::default()
    };
    r.desenhar(
        cam,
        &opcoes(modo),
        LARGURA_DA_SOBRE_PISO,
        ALTURA_DA_SOBRE_PISO,
    );
    let img = r.ler_imagem_cor().unwrap();
    r.desenhar(
        cam,
        &opcoes(ModoVista::SoArestas),
        LARGURA_DA_SOBRE_PISO,
        ALTURA_DA_SOBRE_PISO,
    );
    let so_arestas = r.ler_imagem_cor().unwrap();
    let fundo = [FUNDO_MAQUETE[0], FUNDO_MAQUETE[1], FUNDO_MAQUETE[2]];
    let (mut errados, mut tampas, mut pontos) = (0, 0, 0);
    for &(i, j) in amostras {
        let (px, py) = pixel_da_amostra(cam, i, j, base)
            .expect("a amostra vale nas duas bases, ver amostras_da_grade");
        let o = ((py * LARGURA_DA_SOBRE_PISO + px) * 4) as usize;
        pontos += 1;
        let cor = [img.dados[o], img.dados[o + 1], img.dados[o + 2]];
        let sem_traco = [
            so_arestas.dados[o],
            so_arestas.dados[o + 1],
            so_arestas.dados[o + 2],
        ];
        if perto_da_tampa(cor) {
            tampas += 1;
        } else if sem_traco == fundo {
            errados += 1;
        }
    }
    (errados, tampas, pontos)
}

/// A tampa da caixa (a face de trás da base) e o piso ficam no mesmo plano quando a base está
/// em z = 0: a profundidade empata e a cor do piso ganhava pixel a pixel. Com a base a 1 mm não
/// há disputa de profundidade, e a contagem de pontos errados é zero; com a base em 0 o limite
/// também é zero, sem folga. O único desconto é o traço da própria aresta (ver
/// `pontos_da_tampa_errados`), que aparece em algumas câmeras pequenas. Câmeras 0 a 3 de
/// `cameras_sobre_o_piso`; 4 a 6 do programa (`cameras_do_programa`). Os dois lados usam os
/// mesmos pontos da grade.
#[test]
fn tampa_sobre_o_piso_no_corte_nao_pega_a_cor_do_piso() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let mut falhas = Vec::new();
    let cameras: Vec<CameraVista> = cameras_sobre_o_piso()
        .into_iter()
        .chain(cameras_do_programa())
        .collect();
    for chapa in [false, true] {
        for piso_primeiro in [false, true] {
            for modo in modos_sobre_o_piso() {
                for (k, cam) in cameras.iter().enumerate() {
                    let amostras = amostras_da_grade(cam);
                    let (errados_1mm, tampas_1mm, pontos) = pontos_da_tampa_errados(
                        &mut r,
                        cena_sobre_o_piso(chapa, piso_primeiro, 1.0),
                        cam,
                        1.0,
                        modo,
                        &amostras,
                    );
                    let (errados, tampas, _) = pontos_da_tampa_errados(
                        &mut r,
                        cena_sobre_o_piso(chapa, piso_primeiro, 0.0),
                        cam,
                        0.0,
                        modo,
                        &amostras,
                    );
                    let rotulo = format!(
                        "chapa={chapa} piso_primeiro={piso_primeiro} modo={modo:?} camera={k}: \
                         de {pontos} pontos, base 0 errados {errados} (tampa {tampas}), \
                         base 1 mm errados {errados_1mm} (tampa {tampas_1mm})"
                    );
                    assert!(pontos > 0, "a câmera não viu o fundo da caixa: {rotulo}");
                    // Sem isto, um quadro sem nenhuma tampa passaria com zero erros. Vale para a base
                    // a 1 mm, sem disputa; com a base em 0 a tampa pode estar toda errada (é o defeito).
                    assert!(
                        tampas_1mm > 0,
                        "a tampa não aparece nos pontos da grade: {rotulo}"
                    );
                    if errados > 0 || errados_1mm > 0 {
                        falhas.push(rotulo);
                    }
                }
            }
        }
    }
    assert!(
        falhas.is_empty(),
        "pontos da tampa com cor do piso (limite zero):\n{}",
        falhas.join("\n")
    );
}

/// Paralela de frente com corte vertical (y >= 300 fica): as quatro arestas do fundo da caixa caem
/// sobre a tampa, a parede de trás vista por dentro, e têm de continuar desenhadas. Com a folga
/// fixa de 0,05 mm (e0e9938), a tampa cobria essas arestas com a distância entre os planos abaixo
/// de ~12,5 m: 0 de 220 amostras com traço. Planos da paralela como o programa dá
/// (`Camera::para_vista`): perto = -(extensão + distância), longe = 2 x (distância + extensão).
#[test]
fn aresta_sobre_a_tampa_na_paralela_de_frente_continua_desenhada() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let (largura, altura) = (480u32, 300u32);
    let mut c = CenaVista::vazia();
    c.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "caixa".into(),
        MalhaMundo::caixa_orientada(
            &Transformacao::translacao(0.0, 0.0, 0.0),
            600.0,
            600.0,
            600.0,
            [190, 192, 200, 255],
        ),
    );
    let alvo = [300.0, 300.0, 300.0];
    let distancia = 900.0;
    // Extensão como `Camera::para_vista`: distância do centro da cena ao alvo (zero aqui) mais a
    // meia diagonal da caixa, que é a própria cena.
    let extensao = 600.0 * 3.0f64.sqrt() / 2.0;
    let cam = CameraVista {
        olho: [alvo[0], alvo[1] - distancia, alvo[2]],
        alvo,
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Ortogonal {
            altura: 2.0 * distancia * (45.0f64 / 2.0).to_radians().tan(),
        },
        perto: -(extensao + distancia),
        longe: ((distancia + extensao) * 2.0).max(1000.0),
    };
    r.definir_cena(Arc::new(c), alvo);
    r.definir_corte(Some(
        PlanoDeCorte::novo([0.0, 1.0, 0.0], [0.0, 300.0, 0.0]).expect("plano válido"),
    ));
    r.desenhar(
        &cam,
        &OpcoesDesenho {
            modo: ModoVista::SombreadoComArestas,
            fundo: FUNDO_MAQUETE,
            ..Default::default()
        },
        largura,
        altura,
    );
    let img = r.ler_imagem_cor().unwrap();
    let fundo = [FUNDO_MAQUETE[0], FUNDO_MAQUETE[1], FUNDO_MAQUETE[2]];
    let cor = |x: i64, y: i64| {
        let o = ((y as u32 * largura + x as u32) * 4) as usize;
        [img.dados[o], img.dados[o + 1], img.dados[o + 2]]
    };
    let tampas = (0..altura)
        .flat_map(|y| (0..largura).map(move |x| (x, y)))
        .filter(|&(x, y)| perto_da_tampa(cor(i64::from(x), i64::from(y))))
        .count();
    assert!(tampas > 0, "a tampa não aparece no corte da paralela");
    // Sem corte a cena só tem tampa, fundo e traço das arestas: traço é o que sobra.
    let arestas = [
        ([30.0, 600.0, 0.0], [570.0, 600.0, 0.0]),
        ([30.0, 600.0, 600.0], [570.0, 600.0, 600.0]),
        ([0.0, 600.0, 30.0], [0.0, 600.0, 570.0]),
        ([600.0, 600.0, 30.0], [600.0, 600.0, 570.0]),
    ];
    let (mut com_traco, mut total) = (0, 0);
    for (a, b) in arestas {
        for s in 0..=54 {
            let f = f64::from(s) / 54.0;
            let p = [
                a[0] + (b[0] - a[0]) * f,
                a[1] + (b[1] - a[1]) * f,
                a[2] + (b[2] - a[2]) * f,
            ];
            let (px, py, _) = cam
                .projetar(p, f64::from(largura), f64::from(altura))
                .expect("a aresta está na frente da câmera");
            let (x0, y0) = (px.floor() as i64, py.floor() as i64);
            // Um traço de 1 px cai num pixel vizinho do ponto exato: basta um na vizinhança 3x3.
            let achou = (-1..=1).any(|dy| {
                (-1..=1).any(|dx| {
                    let (x, y) = (x0 + dx, y0 + dy);
                    x >= 0
                        && y >= 0
                        && x < i64::from(largura)
                        && y < i64::from(altura)
                        && !perto_da_tampa(cor(x, y))
                        && cor(x, y) != fundo
                })
            });
            total += 1;
            if achou {
                com_traco += 1;
            }
        }
    }
    assert_eq!(
        com_traco, total,
        "arestas do fundo sobre a tampa sumiram na paralela: {com_traco} de {total} amostras com traço"
    );
}

/// Caixa grande (2400 mm, de -1200 a 1200 em x e y, 600 de altura) sobre o piso de 6 m. A base
/// da caixa é a face de trás (tampa com o corte) e fica no mesmo plano do topo do piso quando
/// `base` é 0. Com a câmera dentro da obra, parte dessa base e do piso fica atrás do olho.
fn cena_obra_grande(chapa: bool, base: f64) -> Arc<CenaVista> {
    let mut c = CenaVista::vazia();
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
    let referencia = if chapa {
        ReferenciaObjeto::Chapa {
            chapa: Id::novo(),
            movel: Id::novo(),
        }
    } else {
        ReferenciaObjeto::Decoracao { malha: Id::novo() }
    };
    c.adicionar(
        referencia,
        "caixa".into(),
        MalhaMundo::caixa_orientada(
            &Transformacao::translacao(-1200.0, -1200.0, base),
            2400.0,
            2400.0,
            600.0,
            [190, 192, 200, 255],
        ),
    );
    Arc::new(c)
}

/// Três câmeras em perspectiva dentro da caixa grande, acima do corte (z = 300), olhando para
/// o chão do lado oposto. O olho fica dentro da base (x e y entre -1200 e 1200).
fn cameras_dentro_da_obra() -> [CameraVista; 3] {
    let perspectiva = |olho: [f64; 3], alvo: [f64; 3]| CameraVista {
        olho,
        alvo,
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 45.0,
        },
        perto: 50.0,
        longe: 50_000.0,
    };
    [
        perspectiva([0.0, 0.0, 400.0], [1200.0, 500.0, 0.0]),
        perspectiva([-500.0, 300.0, 450.0], [900.0, -600.0, 0.0]),
        perspectiva([600.0, -700.0, 380.0], [-1000.0, 800.0, 0.0]),
    ]
}

/// Algum canto da base (z = 0 ou 1 mm) está atrás do plano do olho: a condição do defeito.
fn ha_canto_da_base_atras_do_olho(cam: &CameraVista) -> bool {
    let frente = menos(cam.alvo, cam.olho);
    [-1200.0, 1200.0].iter().any(|&x| {
        [-1200.0, 1200.0].iter().any(|&y| {
            [0.0, 1.0].iter().any(|&z| {
                let d = menos([x, y, z], cam.olho);
                d[0] * frente[0] + d[1] * frente[1] + d[2] * frente[2] < 0.0
            })
        })
    })
}

/// Pixel (x, y) de `p` na tela, ou `None` se `p` não cai dentro da imagem de teste.
fn pixel_na_tela(cam: &CameraVista, p: [f64; 3]) -> Option<(u32, u32)> {
    let (w, h) = (
        f64::from(LARGURA_DA_SOBRE_PISO),
        f64::from(ALTURA_DA_SOBRE_PISO),
    );
    let (px, py, _) = cam.projetar(p, w, h)?;
    if !(0.0..w).contains(&px) || !(0.0..h).contains(&py) {
        return None;
    }
    Some((px as u32, py as u32))
}

/// Grade (x, y) sobre a base da caixa grande que a câmera vê nas duas bases, 0 e 1 mm: a mesma
/// lista para os dois lados da comparação.
fn grade_da_obra(cam: &CameraVista) -> Vec<(f64, f64)> {
    (0..=56u32)
        .flat_map(|i| {
            (0..=56u32).map(move |j| (-1100.0 + 40.0 * f64::from(i), -1100.0 + 40.0 * f64::from(j)))
        })
        .filter(|&(x, y)| {
            pixel_na_tela(cam, [x, y, 0.0]).is_some() && pixel_na_tela(cam, [x, y, 1.0]).is_some()
        })
        .collect()
}

/// Pontos da grade com a base em `base` que não saem com a cor da tampa. Devolve
/// `(errados, tampas, pontos)`, com a mesma regra de `pontos_da_tampa_errados` (o traço da
/// aresta não conta, pelo quadro em "Só arestas").
fn pontos_da_obra_errados(
    r: &mut Renderizador,
    cam: &CameraVista,
    chapa: bool,
    base: f64,
    modo: ModoVista,
    grade: &[(f64, f64)],
) -> (u32, u32, u32) {
    r.definir_cena(cena_obra_grande(chapa, base), cam.alvo);
    r.definir_corte(Some(PlanoDeCorte::horizontal(300.0)));
    let opcoes = |modo| OpcoesDesenho {
        modo,
        fundo: FUNDO_MAQUETE,
        ..Default::default()
    };
    r.desenhar(
        cam,
        &opcoes(modo),
        LARGURA_DA_SOBRE_PISO,
        ALTURA_DA_SOBRE_PISO,
    );
    let img = r.ler_imagem_cor().unwrap();
    r.desenhar(
        cam,
        &opcoes(ModoVista::SoArestas),
        LARGURA_DA_SOBRE_PISO,
        ALTURA_DA_SOBRE_PISO,
    );
    let so_arestas = r.ler_imagem_cor().unwrap();
    let fundo = [FUNDO_MAQUETE[0], FUNDO_MAQUETE[1], FUNDO_MAQUETE[2]];
    let (mut errados, mut tampas, mut pontos) = (0, 0, 0);
    for &(x, y) in grade {
        let (px, py) = pixel_na_tela(cam, [x, y, base])
            .expect("o ponto vale nas duas bases, ver grade_da_obra");
        let o = ((py * LARGURA_DA_SOBRE_PISO + px) * 4) as usize;
        pontos += 1;
        let cor = [img.dados[o], img.dados[o + 1], img.dados[o + 2]];
        let sem_traco = [
            so_arestas.dados[o],
            so_arestas.dados[o + 1],
            so_arestas.dados[o + 2],
        ];
        if perto_da_tampa(cor) {
            tampas += 1;
        } else if sem_traco == fundo {
            errados += 1;
        }
    }
    (errados, tampas, pontos)
}

/// Câmera dentro da obra, com a base da caixa grande atrás do olho e o piso cruzando o plano da
/// câmera: a tampa (face de trás da base) tem de sair com a cor da tampa em todo ponto da grade,
/// com a base em 0 e em 1 mm, nos dois modos e com e sem chapa. Com a faixa de profundidade
/// errada, os vértices atrás do olho empurram a tampa para longe e a cor do piso ganha.
#[test]
fn tampa_de_caixa_grande_com_camera_dentro_da_obra_nao_pega_a_cor_do_piso() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let mut falhas = Vec::new();
    for chapa in [false, true] {
        for modo in modos_sobre_o_piso() {
            for (k, cam) in cameras_dentro_da_obra().iter().enumerate() {
                assert!(
                    ha_canto_da_base_atras_do_olho(cam),
                    "a câmera {k} não tem canto da base atrás do olho: o teste não exerce o defeito"
                );
                let grade = grade_da_obra(cam);
                let (errados_1mm, tampas_1mm, pontos) =
                    pontos_da_obra_errados(&mut r, cam, chapa, 1.0, modo, &grade);
                let (errados, tampas, _) =
                    pontos_da_obra_errados(&mut r, cam, chapa, 0.0, modo, &grade);
                let rotulo = format!(
                    "chapa={chapa} modo={modo:?} camera={k}: de {pontos} pontos, base 0 errados \
                     {errados} (tampa {tampas}), base 1 mm errados {errados_1mm} (tampa {tampas_1mm})"
                );
                assert!(pontos > 0, "a câmera não viu a base da caixa: {rotulo}");
                assert!(
                    tampas_1mm > 0,
                    "a tampa não aparece nos pontos da grade: {rotulo}"
                );
                if errados > 0 || errados_1mm > 0 {
                    falhas.push(rotulo);
                }
            }
        }
    }
    assert!(
        falhas.is_empty(),
        "pontos da tampa com cor do piso (limite zero):\n{}",
        falhas.join("\n")
    );
}
