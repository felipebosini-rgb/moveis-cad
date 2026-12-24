//! Linhas de anotação longas (a linha-guia do modelo livre tem 40 m, com pontas atrás da câmera), na GPU: o trecho que
//! a câmera vê tem de aparecer inteiro.
//! Sem adaptador, o teste avisa e passa (como em `corte_gpu.rs`); com `AXIORDOS_EXIGIR_GPU=1` a falta é falha.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use vista3d::wgpu as wgpu_;

use modelo::{Id, Transformacao};
use vista3d::{
    CameraVista, CenaVista, ImagemCor, Linha3d, MalhaMundo, ModoVista, OpcoesDesenho, Projecao,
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

/// Se a falta de adaptador deve falhar o teste (`AXIORDOS_EXIGIR_GPU` diferente de vazio e
/// de `0`).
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

/// A câmera da sonda: olha a origem de (1300; -1500; 1400) mm, com `perto` e projeção dados.
fn camera(perto: f64, projecao: Projecao) -> CameraVista {
    CameraVista {
        olho: [1300.0, -1500.0, 1400.0],
        alvo: [0.0, 0.0, 0.0],
        cima: [0.0, 0.0, 1.0],
        projecao,
        perto,
        longe: 100_000.0,
    }
}

const LARANJA: [u8; 4] = [230, 120, 0, 255];
const LADO: u32 = 1000;

/// Meias-extensões da linha de anotação (mm): de 2,5 m a 100 m de comprimento total na metade.
const MEIAS: [f64; 4] = [2_500.0, 5_000.0, 20_000.0, 100_000.0];
/// As quatro direções da sonda (a última é diagonal no plano).
const DIRECOES: [[f64; 3]; 4] = [
    [1.0, 0.0, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, 0.0, 1.0],
    [1.0, 1.0, 0.0],
];

/// De 400 pontos da linha que a câmera vê, quantos caem na tela e quantos têm um pixel da cor a até 1 px.
fn vistos_e_pintados(r: &mut Renderizador, cam: &CameraVista, l: Linha3d) -> (u32, u32) {
    r.desenhar(
        cam,
        &OpcoesDesenho {
            modo: ModoVista::Sombreado,
            anotacoes: &[l],
            ..Default::default()
        },
        LADO,
        LADO,
    );
    let img: ImagemCor = r.ler_imagem_cor().expect("imagem");
    let (mut vistos, mut pintados) = (0, 0);
    // o trecho a até 1 m do meio da linha: é o que interessa perto da peça
    for i in 0..400 {
        let k = f64::from(i) / 399.0 * 2.0 - 1.0;
        let meio: [f64; 3] = std::array::from_fn(|c| (l.a[c] + l.b[c]) / 2.0);
        let comp = vista3d::matematica::distancia(l.a, l.b);
        let p: [f64; 3] = std::array::from_fn(|c| meio[c] + (l.b[c] - l.a[c]) / comp * k * 1000.0);
        let Some((x, y, z)) = cam.projetar(p, f64::from(LADO), f64::from(LADO)) else {
            continue;
        };
        let dentro = |v: f64| (2.0..f64::from(LADO) - 2.0).contains(&v);
        if !dentro(x) || !dentro(y) || !(0.0..=1.0).contains(&z) {
            continue;
        }
        vistos += 1;
        let (x, y) = (x as u32, y as u32);
        let achou = (y - 1..=y + 1).any(|yy| {
            (x - 1..=x + 1).any(|xx| {
                let i = ((yy * img.largura + xx) * 4) as usize;
                img.dados[i..i + 3] == LARANJA[..3]
            })
        });
        pintados += u32::from(achou);
    }
    (vistos, pintados)
}

fn linha(meio: [f64; 3], d: [f64; 3], meia: f64) -> Linha3d {
    let d = vista3d::matematica::normalizar(d);
    let p = |s: f64| std::array::from_fn(|c| meio[c] + d[c] * meia * s);
    Linha3d {
        a: p(-1.0),
        b: p(1.0),
        cor: LARANJA,
    }
}

/// Para cada meia-extensão e cada direção, a parte da linha que a câmera vê tem de aparecer
/// inteira: todo ponto visto tem a cor da linha por perto. Sem a correção, a linha com uma
/// ponta atrás da câmera some de vez (nada é pintado). Devolve o que falhou, para o teste
/// juntar tudo antes de dar o veredito.
fn falhas_das_linhas(r: &mut Renderizador, cam: &CameraVista, rotulo: &str) -> Vec<String> {
    let mut falhas = Vec::new();
    for meia in MEIAS {
        for d in DIRECOES {
            let (vistos, pintados) = vistos_e_pintados(r, cam, linha([0.0, 100.0, 250.0], d, meia));
            if vistos <= 100 || pintados != vistos {
                falhas.push(format!(
                    "{rotulo}, meia {meia} mm, direção {d:?}: vistos {vistos}, pintados {pintados}"
                ));
            }
        }
    }
    falhas
}

#[test]
fn linha_longa_aparece_inteira_em_perspectiva() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena_caixa(), [0.0; 3]);
    let mut falhas = Vec::new();
    for perto in [1.0, 10.0, 100.0, 300.0] {
        let cam = camera(
            perto,
            Projecao::Perspectiva {
                campo_de_visao: 45.0,
            },
        );
        falhas.extend(falhas_das_linhas(
            &mut r,
            &cam,
            &format!("perspectiva, perto {perto} mm"),
        ));
    }
    assert!(
        falhas.is_empty(),
        "linhas longas que somem:\n{}",
        falhas.join("\n")
    );
}

#[test]
fn linha_longa_aparece_inteira_em_paralela() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena_caixa(), [0.0; 3]);
    let cam = camera(10.0, Projecao::Ortogonal { altura: 1500.0 });
    let falhas = falhas_das_linhas(&mut r, &cam, "paralela, perto 10 mm");
    assert!(
        falhas.is_empty(),
        "linhas longas que somem:\n{}",
        falhas.join("\n")
    );
}
