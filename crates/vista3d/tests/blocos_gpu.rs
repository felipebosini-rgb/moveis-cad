//! Testes de GPU da malha em blocos (ver `vista3d::blocos`): a imagem não depende de como a malha é
//! partida nos buffers. Com um teto de bloco pequeno, a cena de exemplo sai em muitos blocos (e os
//! objetos maiores que um bloco são partidos em triângulos), e cada modo tem de sair igual, byte a
//! byte, ao da malha num bloco só. Mesmo padrão dos outros testes de GPU: sem adaptador cada teste
//! avisa e passa; com `AXIORDOS_EXIGIR_GPU=1` a falta dele é falha.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use vista3d::exemplos::{
    apartamento_com, camera_da_cozinha, camera_da_sala_do_espelho, camera_do_apartamento,
    cozinha_de_teste, opcoes_da_cozinha, opcoes_da_sala_do_espelho, opcoes_do_apartamento,
    sala_do_espelho,
};
use vista3d::exportacao::PedidoExportacao;
use vista3d::limite_de_malha::BYTES_POR_TRIANGULO;
use vista3d::simplificacao::{CacheDeNiveis, ConfigNiveis, NiveisDaCena};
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

/// Um teto de bloco de 50 triângulos: a cozinha (objetos de 128 triângulos) e o apartamento partem
/// as peças grandes em vários blocos, e o vidro, os níveis, os passes da IA, o espelho e a seleção
/// passam por blocos de poucos triângulos.
const TETO_DE_50: u64 = 50 * BYTES_POR_TRIANGULO;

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
    selecionados: &[u32],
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
                    selecionados,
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
    selecionados: &[u32],
    largura: u32,
    altura: u32,
) -> ImagemCor {
    r.desenhar(
        camera,
        &OpcoesDesenho {
            modo: ModoVista::Realista,
            selecionados,
            realista: Some(opcoes),
            ..OpcoesDesenho::default()
        },
        largura,
        altura,
    );
    r.ler_imagem_cor().expect("imagem de cor")
}

/// Um caso de teste: a cena, a câmera, as opções do Realista, os níveis (se houver), a seleção e o
/// teto de bloco pequeno contra o qual a cena é conferida.
struct Caso<'a> {
    cena: Arc<CenaVista>,
    camera: &'a CameraVista,
    opcoes: &'a OpcoesRealista,
    niveis: Option<Arc<NiveisDaCena>>,
    selecionados: &'a [u32],
    teto: u64,
}

/// Compara a cena num bloco só e no teto pequeno do caso: os modos (com a seleção), o Realista na
/// navegação (com os níveis, se houver) e a imagem final com os passes da IA (pela exportação) têm de
/// sair iguais, byte a byte. Com um teto pequeno a malha tem de ter mais chamadas de desenho.
fn conferir_que_o_bloco_nao_muda_a_imagem(
    device: &wgpu_::Device,
    queue: &wgpu_::Queue,
    caso: &Caso<'_>,
) {
    const LARGURA: u32 = 240;
    const ALTURA: u32 = 135;
    let camera = caso.camera;
    let opcoes = caso.opcoes;
    let sel = caso.selecionados;

    let mut r = Renderizador::novo(device, queue);
    r.definir_cena(caso.cena.clone(), camera.alvo);
    if let Some(niveis) = &caso.niveis {
        r.definir_niveis(niveis.clone());
    }
    let um_bloco = quadros(&mut r, camera, sel, LARGURA, ALTURA);
    let realista_um = realista(&mut r, camera, opcoes, sel, LARGURA, ALTURA);
    let estat_um = r.estatisticas_realista().expect("estatísticas do Realista");
    if caso.niveis.is_some() {
        assert!(
            estat_um.com_nivel > 0,
            "a cena não usou os níveis: o teste não prova nada"
        );
    }
    let final_ = opcoes.clone().para_imagem_final();
    let pedido = PedidoExportacao::nova(LARGURA, ALTURA, &final_).com_passes();
    let exportada_um = r
        .exportar_imagem(camera, &pedido, None)
        .expect("exportação com um bloco");
    assert!(exportada_um.passes.is_some(), "a exportação sem passes");

    r.definir_teto_do_bloco(caso.teto);
    assert!(r.malha_acima_do_limite().is_none());
    let pequenos = quadros(&mut r, camera, sel, LARGURA, ALTURA);
    for (i, (a, b)) in um_bloco.iter().zip(&pequenos).enumerate() {
        assert!(a.0 == b.0, "modo {i}: a cor mudou com o tamanho do bloco");
        assert!(
            a.1 == b.1,
            "modo {i}: os ids mudaram com o tamanho do bloco"
        );
    }
    let realista_pequeno = realista(&mut r, camera, opcoes, sel, LARGURA, ALTURA);
    assert!(
        realista_pequeno == realista_um,
        "o Realista mudou com o tamanho do bloco"
    );
    let estat_pequeno = r.estatisticas_realista().expect("estatísticas do Realista");
    assert!(
        estat_pequeno.chamadas > estat_um.chamadas,
        "o teto pequeno não partiu nenhuma peça ({} chamadas, antes {})",
        estat_pequeno.chamadas,
        estat_um.chamadas
    );
    assert_eq!(
        estat_pequeno.com_nivel, estat_um.com_nivel,
        "os níveis escolhidos mudaram com o tamanho do bloco"
    );
    let exportada_pequenos = r
        .exportar_imagem(camera, &pedido, None)
        .expect("exportação em blocos pequenos");
    assert!(
        exportada_um.cor == exportada_pequenos.cor,
        "a imagem final mudou com o tamanho do bloco"
    );
    assert!(
        exportada_um.passes == exportada_pequenos.passes,
        "os passes da IA mudaram com o tamanho do bloco"
    );
}

/// O dispositivo de GPU, ou `None` (com aviso, ou falha se `AXIORDOS_EXIGIR_GPU` pede a placa).
fn dispositivo_ou_pular() -> Option<(wgpu_::Device, wgpu_::Queue)> {
    let d = dispositivo();
    if d.is_none() {
        if exigir_gpu() {
            panic!("sem adaptador wgpu, e AXIORDOS_EXIGIR_GPU=1 pede um");
        }
        eprintln!("AVISO: sem adaptador wgpu; teste de GPU ignorado");
    }
    d
}

#[test]
fn a_cozinha_em_blocos_pequenos_sai_igual_em_todos_os_modos() {
    let _guarda = trava_de_gpu();
    let Some((device, queue)) = dispositivo_ou_pular() else {
        return;
    };
    let opcoes = opcoes_da_cozinha(15.5, QualidadeRealista::navegacao());
    conferir_que_o_bloco_nao_muda_a_imagem(
        &device,
        &queue,
        &Caso {
            cena: Arc::new(cozinha_de_teste()),
            camera: &camera_da_cozinha(),
            opcoes: &opcoes,
            niveis: None,
            selecionados: &[],
            teto: TETO_PEQUENO,
        },
    );
}

#[test]
fn o_apartamento_com_decoracoes_partidas_em_blocos_sai_igual() {
    let _guarda = trava_de_gpu();
    let Some((device, queue)) = dispositivo_ou_pular() else {
        return;
    };
    // Decorações de 5 mil triângulos (maiores que o bloco de mil): cada uma é partida no meio.
    let opcoes = opcoes_do_apartamento(QualidadeRealista::navegacao());
    conferir_que_o_bloco_nao_muda_a_imagem(
        &device,
        &queue,
        &Caso {
            cena: Arc::new(apartamento_com(4 * 5000)),
            camera: &camera_do_apartamento(),
            opcoes: &opcoes,
            niveis: None,
            selecionados: &[],
            teto: TETO_PEQUENO,
        },
    );
}

#[test]
fn a_cozinha_com_blocos_de_50_triangulos_sai_igual_com_vidro_partido_e_selecao() {
    let _guarda = trava_de_gpu();
    let Some((device, queue)) = dispositivo_ou_pular() else {
        return;
    };
    let cena = Arc::new(cozinha_de_teste());
    // Metade dos objetos selecionados: o contorno de seleção passa pelos blocos (todos os modos e o
    // Realista).
    let selecionados: Vec<u32> = cena.objetos.iter().step_by(2).map(|o| o.id).collect();
    let camera = camera_da_cozinha();
    let opcoes = opcoes_da_cozinha(15.5, QualidadeRealista::navegacao());
    conferir_que_o_bloco_nao_muda_a_imagem(
        &device,
        &queue,
        &Caso {
            cena,
            camera: &camera,
            opcoes: &opcoes,
            niveis: None,
            selecionados: &selecionados,
            teto: TETO_DE_50,
        },
    );
}

#[test]
fn a_sala_do_espelho_com_blocos_de_50_triangulos_sai_igual() {
    let _guarda = trava_de_gpu();
    let Some((device, queue)) = dispositivo_ou_pular() else {
        return;
    };
    let cena = Arc::new(sala_do_espelho());
    let camera = camera_da_sala_do_espelho();
    let opcoes = opcoes_da_sala_do_espelho(QualidadeRealista::navegacao());
    conferir_que_o_bloco_nao_muda_a_imagem(
        &device,
        &queue,
        &Caso {
            cena,
            camera: &camera,
            opcoes: &opcoes,
            niveis: None,
            selecionados: &[],
            teto: TETO_DE_50,
        },
    );
}

#[test]
fn o_apartamento_com_niveis_em_blocos_de_50_triangulos_sai_igual() {
    let _guarda = trava_de_gpu();
    let Some((device, queue)) = dispositivo_ou_pular() else {
        return;
    };
    // Doze decorações de 3 mil triângulos, com níveis (gerados já, como no programa).
    let cena = Arc::new(apartamento_com(12 * 3000));
    let config = ConfigNiveis {
        triangulos_minimos: 1000,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    let niveis = Arc::new(NiveisDaCena::gerar(&cena, &CacheDeNiveis::novo(), &config));
    assert_eq!(niveis.objetos_com_niveis(), 12);
    let camera = camera_do_apartamento();
    let opcoes = opcoes_do_apartamento(QualidadeRealista::navegacao());
    conferir_que_o_bloco_nao_muda_a_imagem(
        &device,
        &queue,
        &Caso {
            cena,
            camera: &camera,
            opcoes: &opcoes,
            niveis: Some(niveis),
            selecionados: &[],
            teto: TETO_DE_50,
        },
    );
}
