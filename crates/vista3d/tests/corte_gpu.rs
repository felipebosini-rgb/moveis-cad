//! Plano de corte da vista 3D, na GPU: o que está do lado retirado some, a tampa aparece no corte
//! e a imagem de id segue o mesmo corte. Sem adaptador, cada teste avisa e passa (como em
//! `gpu.rs`); com o lavapipe instalado ele roda de verdade.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use vista3d::wgpu as wgpu_;

use modelo::{Id, Transformacao};
use vista3d::gpu::COR_DA_TAMPA;
use vista3d::{
    CameraVista, CenaVista, ImagemCor, MalhaMundo, ModoVista, OpcoesDesenho, PlanoDeCorte,
    Projecao, ReferenciaObjeto, Renderizador,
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
