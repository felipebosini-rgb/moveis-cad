//! Testes de GPU da malha em blocos (ver `vista3d::blocos`): a imagem não depende de como a malha é
//! partida nos buffers. Com um teto de bloco pequeno, a cena de exemplo sai em muitos blocos (e os
//! objetos maiores que um bloco são partidos em triângulos), e cada modo tem de sair igual, byte a
//! byte, ao da malha num bloco só. Mesmo padrão dos outros testes de GPU: sem adaptador cada teste
//! avisa e passa; com `AXIORDOS_EXIGIR_GPU=1` a falta dele é falha.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use vista3d::exemplos::{
    apartamento_com, camera_da_cozinha, camera_do_apartamento, cozinha_de_teste, opcoes_da_cozinha,
    opcoes_do_apartamento,
};
use vista3d::exportacao::PedidoExportacao;
use vista3d::limite_de_malha::BYTES_POR_TRIANGULO;
use vista3d::wgpu as wgpu_;
use vista3d::{
    CameraVista, CenaVista, ImagemCor, ModoVista, OpcoesDesenho, OpcoesRealista, QualidadeRealista,
    Renderizador, VarianteMaquete,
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

/// Um teto de bloco de mil triângulos: a cena de exemplo sai em dezenas de blocos.
const TETO_PEQUENO: u64 = 1000 * BYTES_POR_TRIANGULO;

/// Os modos de desenho que o `Renderizador` faz sem o Realista, e o Maquete.
fn modos() -> [ModoVista; 5] {
    [
        ModoVista::Sombreado,
        ModoVista::SombreadoComArestas,
        ModoVista::RaioX,
        ModoVista::SoArestas,
        ModoVista::Maquete {
            variante: VarianteMaquete::Colorida,
        },
    ]
}

/// Desenha a cena em cada modo e devolve as imagens de cor e de id (na mesma ordem de `modos`).
fn quadros(
    r: &mut Renderizador,
    camera: &CameraVista,
    largura: u32,
    altura: u32,
) -> Vec<(ImagemCor, Vec<u32>)> {
    modos()
        .into_iter()
        .map(|modo| {
            r.desenhar(
                camera,
                &OpcoesDesenho {
                    modo,
                    ..OpcoesDesenho::default()
                },
                largura,
                altura,
            );
            let cor = r.ler_imagem_cor().expect("imagem de cor");
            let ids = r.ler_imagem_id().expect("imagem de id").dados;
            (cor, ids)
        })
        .collect()
}

/// O Realista (qualidade dada) na cena e no teto de bloco atuais.
fn realista(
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

/// Compara a cena no teto padrão (um bloco, na placa de 256 MiB) e no teto pequeno: os modos, o Realista
/// na navegação e a imagem final (pela exportação) têm de sair iguais, byte a byte.
fn conferir_que_o_bloco_nao_muda_a_imagem(
    device: &wgpu_::Device,
    queue: &wgpu_::Queue,
    cena: Arc<CenaVista>,
    camera: &CameraVista,
    opcoes: &OpcoesRealista,
) {
    let mut r = Renderizador::novo(device, queue);
    r.definir_cena(cena.clone(), camera.alvo);
    let um_bloco = quadros(&mut r, camera, 240, 135);
    let realista_um = realista(&mut r, camera, opcoes, 240, 135);
    let final_ = opcoes.clone().para_imagem_final();
    let exportada_um = r
        .exportar_imagem(camera, &PedidoExportacao::nova(240, 135, &final_), None)
        .expect("exportação com um bloco")
        .cor;

    r.definir_teto_do_bloco(TETO_PEQUENO);
    assert!(r.malha_acima_do_limite().is_none());
    let pequenos = quadros(&mut r, camera, 240, 135);
    for (i, (a, b)) in um_bloco.iter().zip(&pequenos).enumerate() {
        assert!(a.0 == b.0, "modo {i}: a cor mudou com o tamanho do bloco");
        assert!(
            a.1 == b.1,
            "modo {i}: os ids mudaram com o tamanho do bloco"
        );
    }
    assert!(realista(&mut r, camera, opcoes, 240, 135) == realista_um);
    let exportada_pequenos = r
        .exportar_imagem(camera, &PedidoExportacao::nova(240, 135, &final_), None)
        .expect("exportação em blocos pequenos")
        .cor;
    assert!(exportada_um == exportada_pequenos);
}

#[test]
fn a_cozinha_em_blocos_pequenos_sai_igual_em_todos_os_modos() {
    let _guarda = trava_de_gpu();
    let Some((device, queue)) = dispositivo() else {
        if exigir_gpu() {
            panic!("sem adaptador wgpu, e AXIORDOS_EXIGIR_GPU=1 pede um");
        }
        eprintln!("AVISO: sem adaptador wgpu; teste de GPU ignorado");
        return;
    };
    let opcoes = opcoes_da_cozinha(15.5, QualidadeRealista::navegacao());
    conferir_que_o_bloco_nao_muda_a_imagem(
        &device,
        &queue,
        Arc::new(cozinha_de_teste()),
        &camera_da_cozinha(),
        &opcoes,
    );
}

#[test]
fn o_apartamento_com_decoracoes_partidas_em_blocos_sai_igual() {
    let _guarda = trava_de_gpu();
    let Some((device, queue)) = dispositivo() else {
        if exigir_gpu() {
            panic!("sem adaptador wgpu, e AXIORDOS_EXIGIR_GPU=1 pede um");
        }
        eprintln!("AVISO: sem adaptador wgpu; teste de GPU ignorado");
        return;
    };
    // Decorações de 5 mil triângulos (maiores que o bloco de mil): cada uma é partida no meio.
    let opcoes = opcoes_do_apartamento(QualidadeRealista::navegacao());
    conferir_que_o_bloco_nao_muda_a_imagem(
        &device,
        &queue,
        Arc::new(apartamento_com(4 * 5000)),
        &camera_do_apartamento(),
        &opcoes,
    );
}
