//! Arestas soltas do modelo livre na GPU (PR 2B, rodada 3, item 2): uma linha sem face aparece por cima da cena no
//! Realista (um passe próprio, depois do Realista e antes das anotações), como já aparecia no Sombreado. A linha que
//! a caixa esconde não muda nenhum pixel. Sem adaptador, cada teste avisa e passa; com `AXIORDOS_EXIGIR_GPU=1` a falta
//! dele é falha (ver `realista_gpu.rs`).

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use modelo::{Id, Transformacao};
use vista3d::exportacao::PedidoExportacao;
use vista3d::matematica::V3;
use vista3d::wgpu as wgpu_;

use vista3d::{
    CameraVista, CenaVista, ImagemCor, MalhaMundo, ModoVista, OpcoesDesenho, OpcoesRealista,
    OpcoesSol, OrigemDoSol, Projecao, ReferenciaObjeto, Renderizador,
};

const LADO: u32 = 200;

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

/// A cena: uma caixa de 500 mm centrada na origem (z de -250 a 250), vermelha, e um objeto de modelo livre com os dois
/// pontos da linha (sem triângulo). Com `com_aresta`, o objeto leva a aresta que os liga. É a única diferença entre as
/// duas cenas de cada prova: a caixa de cena (e a sombra que depende dela) é a mesma, e só a aresta muda o quadro.
fn cena(linha: (V3, V3), com_aresta: bool) -> Arc<CenaVista> {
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
    let (a, b) = linha;
    let solta = MalhaMundo {
        posicoes: vec![a, b],
        triangulos: Vec::new(),
        cores: Vec::new(),
        aparencias: Vec::new(),
        uvs: Vec::new(),
        arestas: if com_aresta { vec![[0, 1]] } else { Vec::new() },
    };
    c.adicionar(
        ReferenciaObjeto::ModeloLivre { objeto: Id::novo() },
        "linha solta".into(),
        solta,
    );
    // A linha sem face é a aresta solta que o modelo livre leva à vista (não se deduz dos triângulos).
    if com_aresta && let Some(o) = c.objetos.last_mut() {
        o.soltas = vec![[0, 1]];
    }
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

/// Realista com sol manual e sem luz indireta (a placa de teste pode não ter compute).
fn opcoes_realista() -> OpcoesRealista {
    OpcoesRealista {
        sol: OpcoesSol {
            origem: OrigemDoSol::Manual {
                azimute_graus: 135.0,
                altura_graus: 45.0,
            },
            ..OpcoesSol::default()
        },
        exposicao_ev: 14.0,
        luz_indireta: false,
        ..OpcoesRealista::default()
    }
}

fn quadro(r: &mut Renderizador, modo: ModoVista) -> ImagemCor {
    let cam = camera();
    let realista = opcoes_realista();
    r.desenhar(
        &cam,
        &OpcoesDesenho {
            modo,
            realista: Some(&realista),
            ..Default::default()
        },
        LADO,
        LADO,
    );
    r.ler_imagem_cor().expect("imagem de cor")
}

fn luminancia(img: &ImagemCor, x: u32, y: u32) -> f32 {
    let i = ((y * img.largura + x) * 4) as usize;
    let c = |k: usize| f32::from(img.dados[i + k]) / 255.0;
    0.2126 * c(0) + 0.7152 * c(1) + 0.0722 * c(2)
}

/// Quantos pixels mudaram, e quantos deles ficaram mais escuros (a linha é escura: `COR_ARESTA`).
fn diferenca(antes: &ImagemCor, depois: &ImagemCor) -> (usize, usize) {
    let (mut mudou, mut escurou) = (0, 0);
    for y in 0..LADO {
        for x in 0..LADO {
            let (la, ld) = (luminancia(antes, x, y), luminancia(depois, x, y));
            if la != ld {
                mudou += 1;
                if ld < la - 0.1 {
                    escurou += 1;
                }
            }
        }
    }
    (mudou, escurou)
}

/// Uma linha à frente da caixa, que cruza a face de frente (y = -400, fora da caixa).
const LINHA_NA_FRENTE: (V3, V3) = ([-400.0, -400.0, 0.0], [400.0, -400.0, 0.0]);
/// Uma linha dentro da caixa, longe da frente: a face da frente a esconde por inteiro.
const LINHA_ESCONDIDA: (V3, V3) = ([-50.0, 50.0, 0.0], [50.0, 50.0, 0.0]);
/// Uma linha atrás da caixa (y = 400): a caixa a esconde.
const LINHA_ATRAS: (V3, V3) = ([-100.0, 400.0, 0.0], [100.0, 400.0, 0.0]);

#[test]
fn realista_linha_solta_na_frente_aparece_com_pontos_escuros_onde_ela_passa() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena(LINHA_NA_FRENTE, false), [0.0; 3]);
    let sem = quadro(&mut r, ModoVista::Realista);
    r.definir_cena(cena(LINHA_NA_FRENTE, true), [0.0; 3]);
    let com = quadro(&mut r, ModoVista::Realista);
    let (mudou, escurou) = diferenca(&sem, &com);
    assert!(
        mudou >= 15,
        "a linha solta aparece no Realista: {mudou} pixels mudaram"
    );
    assert!(
        escurou >= 15,
        "onde a linha passa, o pixel fica escuro: {escurou} de {mudou} mais escuros"
    );
}

#[test]
fn realista_linha_escondida_pela_caixa_nao_muda_nenhum_pixel() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    for (nome, linha) in [("dentro", LINHA_ESCONDIDA), ("atras", LINHA_ATRAS)] {
        r.definir_cena(cena(linha, false), [0.0; 3]);
        let sem = quadro(&mut r, ModoVista::Realista);
        r.definir_cena(cena(linha, true), [0.0; 3]);
        let com = quadro(&mut r, ModoVista::Realista);
        let (mudou, _) = diferenca(&sem, &com);
        assert_eq!(mudou, 0, "linha {nome} da caixa: não pode aparecer");
    }
}

#[test]
fn realista_cena_aberta_direto_no_realista_ja_leva_a_linha() {
    // Sem nenhum quadro antes em outro modo: a cena com a aresta entra direto no Realista.
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut so_pontos = Renderizador::novo(&device, &queue);
    so_pontos.definir_cena(cena(LINHA_NA_FRENTE, false), [0.0; 3]);
    let sem = quadro(&mut so_pontos, ModoVista::Realista);
    let mut direto = Renderizador::novo(&device, &queue);
    direto.definir_cena(cena(LINHA_NA_FRENTE, true), [0.0; 3]);
    let com = quadro(&mut direto, ModoVista::Realista);
    let (mudou, _) = diferenca(&sem, &com);
    assert!(
        mudou >= 15,
        "a linha entra no Realista sem passar pelo Sombreado: {mudou}"
    );
}

#[test]
fn sombreado_linha_solta_na_frente_aparece_e_a_escondida_nao() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena(LINHA_NA_FRENTE, false), [0.0; 3]);
    let sem = quadro(&mut r, ModoVista::Sombreado);
    r.definir_cena(cena(LINHA_NA_FRENTE, true), [0.0; 3]);
    let com = quadro(&mut r, ModoVista::Sombreado);
    let (mudou, escurou) = diferenca(&sem, &com);
    assert!(
        mudou >= 15 && escurou >= 15,
        "Sombreado: a linha da frente aparece: {mudou}, {escurou}"
    );
    for (nome, linha) in [("dentro", LINHA_ESCONDIDA), ("atras", LINHA_ATRAS)] {
        r.definir_cena(cena(linha, false), [0.0; 3]);
        let sem = quadro(&mut r, ModoVista::Sombreado);
        r.definir_cena(cena(linha, true), [0.0; 3]);
        let escondida = quadro(&mut r, ModoVista::Sombreado);
        let (mudou, _) = diferenca(&sem, &escondida);
        assert_eq!(mudou, 0, "Sombreado, linha {nome}: não aparece");
    }
}

#[test]
fn exportacao_da_imagem_do_realista_leva_a_linha_solta() {
    // A exportação de imagem do Realista passa pelo mesmo desenho (`desenhar_em_janela`): a linha sai na imagem exportada.
    let (_guarda, device, queue) = precisa_de_gpu!();
    let opcoes = opcoes_realista();
    let cam = camera();
    let mut r = Renderizador::novo(&device, &queue);
    let mut exportar = |aresta: bool| -> Vec<u8> {
        r.definir_cena(cena(LINHA_NA_FRENTE, aresta), [0.0; 3]);
        let pedido = PedidoExportacao::nova(LADO, LADO, &opcoes);
        r.exportar_imagem(&cam, &pedido, None)
            .expect("exportação")
            .cor
    };
    let sem = exportar(false);
    let com = exportar(true);
    let mudou = sem
        .chunks(3)
        .zip(com.chunks(3))
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        mudou >= 15,
        "a imagem exportada do Realista tem a linha solta: {mudou} pixels mudaram"
    );
}
