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

// ------------------------------------------------------------------------------------------
// Modo Maquete (docs/especificacoes/2026-12-04-estilo-maquete.md)
// ------------------------------------------------------------------------------------------

use vista3d::maquete::{COR_SILHUETA, FUNDO_MAQUETE, FUNDO_MINIATURA, TONS, VarianteMaquete};
use vista3d::{Caixa3, ImagemCor, camera_isometrica, camera_isometrica_para};

const MDF_BRANCO: [u8; 4] = [236, 232, 224, 255];

fn maquete(variante: VarianteMaquete) -> ModoVista {
    ModoVista::Maquete { variante }
}

fn pixel(img: &ImagemCor, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * img.largura + x) * 4) as usize;
    [img.dados[i], img.dados[i + 1], img.dados[i + 2]]
}

/// `base * fator`, arredondado como a GPU faz ao gravar em 8 bits.
fn tom(base: [u8; 4], fator: f32) -> [u8; 3] {
    let f = |c: u8| (f32::from(c) * fator).round() as u8;
    [f(base[0]), f(base[1]), f(base[2])]
}

fn perto(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 1)
}

/// Uma caixa de 1 m de lado, de MDF branco, no meio.
fn caixa_unica(cor: [u8; 4]) -> Arc<CenaVista> {
    let mut c = CenaVista::vazia();
    c.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "caixa".into(),
        MalhaMundo::caixa_orientada(
            &Transformacao::translacao(-500.0, -500.0, -500.0),
            1000.0,
            1000.0,
            1000.0,
            cor,
        ),
    );
    Arc::new(c)
}

/// Câmera paralela olhando o ponto `alvo` do azimute/elevação dados (graus; mesma convenção
/// do editor: azimute 45° e elevação 35,26° dão a isométrica).
fn camera_em(alvo: [f64; 3], azimute: f64, elevacao: f64) -> CameraVista {
    let (az, el) = (azimute.to_radians(), elevacao.to_radians());
    let para_olho = [az.sin() * el.cos(), -az.cos() * el.cos(), el.sin()];
    let direita = [az.cos(), az.sin(), 0.0];
    let frente = [-para_olho[0], -para_olho[1], -para_olho[2]];
    let cima = [
        direita[1] * frente[2] - direita[2] * frente[1],
        direita[2] * frente[0] - direita[0] * frente[2],
        direita[0] * frente[1] - direita[1] * frente[0],
    ];
    CameraVista {
        olho: [
            alvo[0] + para_olho[0] * 8000.0,
            alvo[1] + para_olho[1] * 8000.0,
            alvo[2] + para_olho[2] * 8000.0,
        ],
        alvo,
        cima,
        projecao: Projecao::Ortogonal { altura: 2600.0 },
        perto: 1000.0,
        longe: 20_000.0,
    }
}

const ELEVACAO_ISO: f64 = 35.264_389_682_754_654;

fn desenhar_maquete(
    r: &mut Renderizador,
    camera: &CameraVista,
    variante: VarianteMaquete,
    l: u32,
    a: u32,
) -> ImagemCor {
    r.desenhar(
        camera,
        &OpcoesDesenho {
            modo: maquete(variante),
            fundo: FUNDO_MAQUETE,
            ..Default::default()
        },
        l,
        a,
    );
    r.ler_imagem_cor().unwrap()
}

#[test]
fn maquete_caixa_de_mdf_branco_mostra_no_maximo_tres_cores_de_face() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(caixa_unica(MDF_BRANCO), [0.0; 3]);
    let camera = camera_em([0.0; 3], 45.0, ELEVACAO_ISO);
    let (w, h) = (400, 300);
    let img = desenhar_maquete(&mut r, &camera, VarianteMaquete::Colorida, w, h);

    let esperadas: Vec<[u8; 3]> = TONS.iter().map(|f| tom(MDF_BRANCO, *f)).collect();
    let mut cores_de_face: Vec<[u8; 3]> = Vec::new();
    let mut traco = 0;
    for y in 0..h {
        for x in 0..w {
            let p = pixel(&img, x, y);
            if p == FUNDO_MAQUETE {
                continue;
            }
            if let Some(e) = esperadas.iter().find(|e| perto(p, **e)) {
                if !cores_de_face.contains(e) {
                    cores_de_face.push(*e);
                }
            } else {
                // Tudo o que não é face nem fundo é traço: bem mais escuro que qualquer tom.
                assert!(
                    p.iter().all(|c| *c < 180),
                    "pixel ({x}, {y}) = {p:?} não é fundo, face nem traço"
                );
                traco += 1;
            }
        }
    }
    assert!(
        (2..=3).contains(&cores_de_face.len()),
        "faces: {cores_de_face:?}"
    );
    assert!(traco > 100, "traço ausente: {traco} pixels");
    // Os tons dessa vista: frente (mais iluminada), topo (meio) e lado direito (contra a luz).
    assert!(cores_de_face.contains(&tom(MDF_BRANCO, TONS[0])));
    assert!(cores_de_face.contains(&tom(MDF_BRANCO, TONS[1])));
    assert!(cores_de_face.contains(&tom(MDF_BRANCO, TONS[2])));
    // O MDF branco continua claro: o tom mais escuro ainda passa de 180 em todos os canais.
    assert!(tom(MDF_BRANCO, TONS[2]).iter().all(|c| *c > 180));
}

#[test]
fn maquete_pixel_da_borda_contra_o_fundo_e_a_silhueta() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(caixa_unica(MDF_BRANCO), [0.0; 3]);
    let camera = camera_em([0.0; 3], 45.0, ELEVACAO_ISO);
    let (w, h) = (400, 300);
    // Espessura em pixels (a imagem tem menos de 1080 linhas, então o raio não escala):
    // Colorida e Branca têm 2 px (1 do lado do fundo e 1 do lado do objeto); o Esboço, 3 px
    // (1 do lado do fundo e 2 do lado do objeto).
    for (variante, silhueta, do_lado_do_objeto) in [
        (VarianteMaquete::Colorida, COR_SILHUETA, 1),
        (VarianteMaquete::Branca, [0x8f, 0x8f, 0x8a], 1),
        (VarianteMaquete::Esboco, [0x1d, 0x2a, 0x2d], 2),
    ] {
        let img = desenhar_maquete(&mut r, &camera, variante, w, h);
        let ids = r.ler_imagem_id().unwrap();
        let y = h / 2;
        // Na linha do meio: o primeiro e o último pixel do objeto são a borda contra o fundo.
        let esq = (0..w).find(|x| ids.id_em(*x, y) != 0).unwrap();
        let dir = (0..w).rev().find(|x| ids.id_em(*x, y) != 0).unwrap();
        assert_eq!(pixel(&img, esq, y), silhueta, "{variante:?} esquerda");
        assert_eq!(pixel(&img, dir, y), silhueta, "{variante:?} direita");
        // Do lado do fundo: 1 px de silhueta, o seguinte (esq - 2) já é fundo.
        assert_eq!(pixel(&img, esq - 1, y), silhueta, "{variante:?} fora");
        assert_eq!(
            pixel(&img, esq - 2, y),
            FUNDO_MAQUETE,
            "{variante:?}: o 2º pixel de fora é fundo"
        );
        // Do lado do objeto: 1 px de silhueta (a borda); o Esboço tem mais um (`esq + 1`).
        for k in 0..=3 {
            let p = pixel(&img, esq + k, y);
            assert_eq!(
                p == silhueta,
                k < do_lado_do_objeto,
                "{variante:?}: pixel esq + {k} = {p:?}"
            );
            let q = pixel(&img, dir - k, y);
            assert_eq!(
                q == silhueta,
                k < do_lado_do_objeto,
                "{variante:?}: pixel dir - {k} = {q:?}"
            );
        }
        assert_eq!(
            pixel(&img, dir + 1, y),
            silhueta,
            "{variante:?} fora, direita"
        );
        assert_eq!(
            pixel(&img, dir + 2, y),
            FUNDO_MAQUETE,
            "{variante:?} fundo, direita"
        );
    }
}

/// Brilho de um pixel (soma dos canais).
fn brilho(p: [u8; 3]) -> u32 {
    p.iter().map(|c| u32::from(*c)).sum()
}

#[test]
fn maquete_na_isometrica_a_frente_e_mais_clara_que_o_topo_que_e_mais_clara_que_o_lado() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(caixa_unica(MDF_BRANCO), [0.0; 3]);
    let camera = camera_em([0.0; 3], 45.0, ELEVACAO_ISO);
    let (w, h) = (400, 300);
    let img = desenhar_maquete(&mut r, &camera, VarianteMaquete::Colorida, w, h);
    let no_centro = |c: [f64; 3]| {
        let (x, y, _) = camera.projetar(c, f64::from(w), f64::from(h)).unwrap();
        pixel(&img, x as u32, y as u32)
    };
    let frente = no_centro([0.0, -500.0, 0.0]);
    let topo = no_centro([0.0, 0.0, 500.0]);
    let lado = no_centro([500.0, 0.0, 0.0]);
    assert!(
        brilho(frente) > brilho(topo),
        "frente {frente:?}, topo {topo:?}"
    );
    assert!(brilho(topo) > brilho(lado), "topo {topo:?}, lado {lado:?}");
    // E são exatamente os degraus 1,00, 0,94 e 0,88 da tabela de referência.
    assert_eq!(frente, tom(MDF_BRANCO, TONS[0]));
    assert_eq!(topo, tom(MDF_BRANCO, TONS[1]));
    assert_eq!(lado, tom(MDF_BRANCO, TONS[2]));
}

#[test]
fn maquete_a_face_por_baixo_usa_o_degrau_0_84() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(caixa_unica(MDF_BRANCO), [0.0; 3]);
    // Câmera abaixo do piso da caixa: a face visível do meio é a de baixo (limite vindo do
    // uniforme).
    let camera = camera_em([0.0; 3], 45.0, -ELEVACAO_ISO);
    let (w, h) = (400, 300);
    let img = desenhar_maquete(&mut r, &camera, VarianteMaquete::Colorida, w, h);
    let (x, y, _) = camera
        .projetar([0.0, 0.0, -500.0], f64::from(w), f64::from(h))
        .unwrap();
    assert_eq!(pixel(&img, x as u32, y as u32), tom(MDF_BRANCO, TONS[3]));
}

#[test]
fn maquete_girar_a_camera_dez_graus_nao_muda_o_tom_das_faces_visiveis() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(caixa_unica(MDF_BRANCO), [0.0; 3]);
    let (w, h) = (400, 300);
    // Centro de cada face visível da isométrica: topo, frente (−Y) e lado (+X).
    let centros: [[f64; 3]; 3] = [[0.0, 0.0, 500.0], [0.0, -500.0, 0.0], [500.0, 0.0, 0.0]];
    for variante in [VarianteMaquete::Colorida, VarianteMaquete::Branca] {
        let mut antes = Vec::new();
        for (i, az) in [45.0, 55.0, 35.0].into_iter().enumerate() {
            let camera = camera_em([0.0; 3], az, ELEVACAO_ISO);
            let img = desenhar_maquete(&mut r, &camera, variante, w, h);
            let tons: Vec<[u8; 3]> = centros
                .iter()
                .map(|c| {
                    let (x, y, _) = camera.projetar(*c, f64::from(w), f64::from(h)).unwrap();
                    pixel(&img, x as u32, y as u32)
                })
                .collect();
            if i == 0 {
                antes = tons;
            } else {
                assert_eq!(tons, antes, "{variante:?}, azimute {az}");
            }
        }
        // E os três tons são mesmo diferentes entre si.
        assert!(antes[0] != antes[1] && antes[1] != antes[2] && antes[0] != antes[2]);
    }
}

#[test]
fn maquete_variantes_usam_as_cores_da_especificacao() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    // Cor do material forte: só a Colorida a mantém.
    let cor = [180, 120, 60, 255];
    r.definir_cena(caixa_unica(cor), [0.0; 3]);
    let camera = camera_em([0.0; 3], 45.0, ELEVACAO_ISO);
    let (w, h) = (400, 300);
    let topo = camera
        .projetar([0.0, 0.0, 500.0], f64::from(w), f64::from(h))
        .unwrap();
    let (tx, ty) = (topo.0 as u32, topo.1 as u32);
    let colorida = desenhar_maquete(&mut r, &camera, VarianteMaquete::Colorida, w, h);
    // O topo é o degrau do meio (0,94); a frente é a mais iluminada (1,00).
    assert_eq!(pixel(&colorida, tx, ty), tom(cor, TONS[1]));
    let frente_c = camera
        .projetar([0.0, -500.0, 0.0], f64::from(w), f64::from(h))
        .unwrap();
    assert_eq!(
        pixel(&colorida, frente_c.0 as u32, frente_c.1 as u32),
        tom(cor, TONS[0])
    );
    let branca = desenhar_maquete(&mut r, &camera, VarianteMaquete::Branca, w, h);
    assert_eq!(pixel(&branca, tx, ty), tom([255, 255, 255, 255], TONS[1]));
    let esboco = desenhar_maquete(&mut r, &camera, VarianteMaquete::Esboco, w, h);
    // No Esboço todas as faces têm a mesma cor de papel (sem tons).
    let frente = camera
        .projetar([0.0, -500.0, 0.0], f64::from(w), f64::from(h))
        .unwrap();
    assert_eq!(pixel(&esboco, tx, ty), [0xff, 0xfd, 0xf8]);
    assert_eq!(
        pixel(&esboco, frente.0 as u32, frente.1 as u32),
        [0xff, 0xfd, 0xf8]
    );
    // O traço da Colorida é a cor da face a 55%; o da Branca é fixo (#a8a8a2).
    let tem =
        |img: &ImagemCor, c: [u8; 3]| (0..h).any(|y| (0..w).any(|x| perto(pixel(img, x, y), c)));
    assert!(tem(&colorida, tom(cor, 0.55)));
    assert!(tem(&branca, [0xa8, 0xa8, 0xa2]));
    assert!(tem(&esboco, [0x1d, 0x2a, 0x2d]));
}

#[test]
fn maquete_silhueta_so_entre_grupos_e_anotacao_continua_por_cima() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let movel = Id::novo();
    let mut c = CenaVista::vazia();
    // Duas chapas do mesmo móvel, lado a lado (grupo único), e uma decoração encostada.
    for (i, x) in [-1000.0, 0.0].into_iter().enumerate() {
        c.adicionar(
            ReferenciaObjeto::Chapa {
                chapa: Id::novo(),
                movel,
            },
            format!("chapa {i}"),
            MalhaMundo::caixa_orientada(
                &Transformacao::translacao(x, -500.0, -500.0),
                1000.0,
                1000.0,
                1000.0,
                MDF_BRANCO,
            ),
        );
    }
    c.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "decoracao".into(),
        MalhaMundo::caixa_orientada(
            &Transformacao::translacao(1000.0, -500.0, -500.0),
            1000.0,
            1000.0,
            1000.0,
            MDF_BRANCO,
        ),
    );
    r.definir_cena(Arc::new(c), [0.0; 3]);
    // De frente (olhando +Y): as três caixas aparecem lado a lado.
    let mut camera = camera_em([0.0, 0.0, 0.0], 0.0, 0.0);
    camera.projecao = Projecao::Ortogonal { altura: 2400.0 };
    let (w, h) = (600, 300);
    let vermelho = [255u8, 0, 0, 255];
    let anotacao = vista3d::Linha3d {
        a: [-1500.0, -600.0, 0.0],
        b: [1500.0, -600.0, 0.0],
        cor: vermelho,
    };
    r.desenhar(
        &camera,
        &OpcoesDesenho {
            modo: maquete(VarianteMaquete::Colorida),
            fundo: FUNDO_MAQUETE,
            anotacoes: &[anotacao],
            ..Default::default()
        },
        w,
        h,
    );
    let img = r.ler_imagem_cor().unwrap();
    let ids = r.ler_imagem_id().unwrap();
    // Fronteira entre a chapa 1 e a 2 (mesmo móvel): sem silhueta nos dois lados dela.
    let y = h / 2 + 40;
    let x12 = (0..w).find(|x| ids.id_em(*x, y) == 2).unwrap();
    for dx in [x12 - 1, x12, x12 + 1] {
        assert_ne!(pixel(&img, dx, y), COR_SILHUETA, "silhueta dentro do móvel");
    }
    // Fronteira entre a chapa 2 e a decoração: silhueta.
    let x23 = (0..w).find(|x| ids.id_em(*x, y) == 3).unwrap();
    assert_eq!(pixel(&img, x23, y), COR_SILHUETA);
    assert_eq!(pixel(&img, x23 - 1, y), COR_SILHUETA);
    // A anotação vermelha passa por cima de tudo, inclusive da silhueta.
    let xs = vec![x12, x23];
    let (ay, _) = {
        let p = camera
            .projetar([0.0, -600.0, 0.0], f64::from(w), f64::from(h))
            .unwrap();
        (p.1 as u32, p.0)
    };
    for x in xs {
        let achou = (ay.saturating_sub(1)..=ay + 1).any(|yy| pixel(&img, x, yy) == [255, 0, 0]);
        assert!(achou, "anotação ausente em x = {x}");
    }
}

#[test]
fn modos_antigos_continuam_com_fundo_proprio_e_maquete_aceita_o_fundo_creme() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let (cena, camera) = cena_de_teste();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena, camera.alvo);
    for variante in VarianteMaquete::TODAS {
        let img = desenhar_maquete(&mut r, &camera, variante, 200, 100);
        assert_eq!(pixel(&img, 0, 0), FUNDO_MAQUETE, "{variante:?}");
        assert!(
            img.dados.chunks_exact(4).any(|p| p[0..3] != FUNDO_MAQUETE),
            "{variante:?} em branco"
        );
    }
}

#[test]
fn miniatura_320_por_240_em_maquete_colorida_com_o_fundo_de_miniatura() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let projeto = editor::exemplo::projeto_de_exemplo();
    let mut r = Renderizador::novo(&device, &queue);
    // Uma cena anterior no renderizador é restaurada depois da miniatura.
    let (cena, camera) = cena_de_teste();
    r.definir_cena(cena, camera.alvo);
    // O quadro da janela, antes da miniatura: 800 × 600, com um pixel de objeto qualquer.
    r.desenhar(&camera, &OpcoesDesenho::default(), 800, 600);
    let imagem_id_antes = r.ler_imagem_id().unwrap();
    let (px, py) = (0..800)
        .flat_map(|x| (0..600).map(move |y| (x, y)))
        .find(|(x, y)| imagem_id_antes.id_em(*x, *y) != 0)
        .unwrap();
    let id_antes = r.ler_id_em(px, py);
    assert_ne!(id_antes, 0);
    let img = r.desenhar_miniatura(&projeto, 320, 240);
    // Sem redesenhar: o tamanho e a imagem de id são os do quadro da janela, e não os da
    // miniatura (que uma leitura de clique logo depois pegaria por engano).
    assert_eq!(r.tamanho(), Some((800, 600)));
    assert_eq!(r.ler_id_em(px, py), id_antes);
    assert_eq!(r.ler_imagem_id().unwrap(), imagem_id_antes);
    assert_eq!((img.largura, img.altura), (320, 240));
    assert_eq!(pixel(&img, 0, 0), FUNDO_MINIATURA);
    let objeto = img
        .dados
        .chunks_exact(4)
        .filter(|p| p[0..3] != FUNDO_MINIATURA)
        .count();
    assert!(objeto > 3000, "o móvel quase não aparece: {objeto} pixels");
    // O móvel cabe na imagem: as bordas da imagem continuam fundo.
    for x in 0..320 {
        assert_eq!(pixel(&img, x, 0), FUNDO_MINIATURA);
        assert_eq!(pixel(&img, x, 239), FUNDO_MINIATURA);
    }
    // A cena anterior voltou: o desenho normal enxerga as duas caixas do teste.
    r.desenhar(&camera, &OpcoesDesenho::default(), 200, 100);
    let ids: std::collections::BTreeSet<u32> =
        r.ler_imagem_id().unwrap().dados.into_iter().collect();
    assert_eq!(ids, [0, 1, 2].into_iter().collect());
    // Projeto vazio: só o fundo, sem pânico.
    let vazio = r.desenhar_miniatura(&modelo::Projeto::novo("vazio"), 64, 48);
    assert!(
        vazio
            .dados
            .chunks_exact(4)
            .all(|p| p[0..3] == FUNDO_MINIATURA)
    );
}

#[test]
fn camera_isometrica_enquadra_a_caixa() {
    let caixa = Caixa3::de_pontos([[0.0, 0.0, 0.0], [3000.0, 600.0, 2400.0]]);
    let camera = camera_isometrica(&caixa, 4.0 / 3.0);
    for p in caixa.cantos() {
        let (x, y, z) = camera.projetar(p, 320.0, 240.0).unwrap();
        assert!(
            (0.0..=320.0).contains(&x) && (0.0..=240.0).contains(&y),
            "{x} {y}"
        );
        assert!((0.0..=1.0).contains(&z));
    }
}

/// Imagens de comparação com a tela de design: a cozinha de exemplo nas três variantes do
/// Maquete e a miniatura. Vão sempre para `target/imagens-maquete/`; com
/// `AXIORDOS_GRAVAR_IMAGENS_DOCS=1` vão também para `docs/imagens/` (os arquivos de lá foram
/// recomprimidos depois, sem mudar os pixels).
#[test]
fn imagens_de_comparacao_da_cozinha_de_exemplo() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let projeto = editor::exemplo::projeto_de_exemplo();
    let cena = Arc::new(CenaVista::montar(&projeto, &Default::default()));
    let (w, h) = (960, 600);
    let camera = camera_isometrica_para(
        cena.objetos
            .iter()
            .flat_map(|o| o.malha.posicoes.iter().copied()),
        f64::from(w) / f64::from(h),
    );
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena, camera.alvo);

    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut pastas = vec![raiz.join("target/imagens-maquete")];
    if std::env::var("AXIORDOS_GRAVAR_IMAGENS_DOCS").is_ok_and(|v| v == "1") {
        pastas.push(raiz.join("docs/imagens"));
    }
    for pasta in &pastas {
        std::fs::create_dir_all(pasta).unwrap();
    }
    let mut cores_por_variante = Vec::new();
    for (variante, nome) in [
        (VarianteMaquete::Colorida, "maquete-colorida"),
        (VarianteMaquete::Branca, "maquete-branca"),
        (VarianteMaquete::Esboco, "maquete-esboco"),
    ] {
        let img = desenhar_maquete(&mut r, &camera, variante, w, h);
        let distintas: std::collections::BTreeSet<[u8; 3]> = img
            .dados
            .chunks_exact(4)
            .map(|p| [p[0], p[1], p[2]])
            .collect();
        cores_por_variante.push((variante, distintas.len()));
        // A imagem tem o fundo, faces e traço: bem mais que uma cor, e bem menos que uma
        // foto (sem textura nem luz contínua).
        assert!(
            (3..200).contains(&distintas.len()),
            "{variante:?}: {} cores",
            distintas.len()
        );
        for pasta in &pastas {
            std::fs::write(
                pasta.join(format!("{nome}.png")),
                png_sem_compressao(img.largura, img.altura, &img.dados),
            )
            .unwrap();
        }
    }
    let mini = r.desenhar_miniatura(&projeto, 320, 240);
    for pasta in &pastas {
        std::fs::write(
            pasta.join("miniatura-cozinha.png"),
            png_sem_compressao(mini.largura, mini.altura, &mini.dados),
        )
        .unwrap();
    }
}

/// PNG RGBA de 8 bits sem compressão (blocos "stored" do deflate): o suficiente para os
/// testes gravarem imagens sem uma dependência nova.
fn png_sem_compressao(largura: u32, altura: u32, rgba: &[u8]) -> Vec<u8> {
    fn crc32(partes: &[&[u8]]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for parte in partes {
            for b in *parte {
                crc ^= u32::from(*b);
                for _ in 0..8 {
                    crc = if crc & 1 != 0 {
                        (crc >> 1) ^ 0xedb8_8320
                    } else {
                        crc >> 1
                    };
                }
            }
        }
        !crc
    }
    fn bloco(saida: &mut Vec<u8>, tipo: &[u8; 4], dados: &[u8]) {
        saida.extend_from_slice(&(dados.len() as u32).to_be_bytes());
        saida.extend_from_slice(tipo);
        saida.extend_from_slice(dados);
        saida.extend_from_slice(&crc32(&[tipo, dados]).to_be_bytes());
    }
    let mut cru = Vec::with_capacity(((largura * 4 + 1) * altura) as usize);
    for linha in rgba.chunks_exact((largura * 4) as usize) {
        cru.push(0); // filtro "nenhum"
        cru.extend_from_slice(linha);
    }
    let mut zlib = vec![0x78, 0x01];
    let mut pedacos = cru.chunks(65_535).peekable();
    while let Some(p) = pedacos.next() {
        zlib.push(u8::from(pedacos.peek().is_none()));
        zlib.extend_from_slice(&(p.len() as u16).to_le_bytes());
        zlib.extend_from_slice(&(!(p.len() as u16)).to_le_bytes());
        zlib.extend_from_slice(p);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for x in &cru {
        a = (a + u32::from(*x)) % 65_521;
        b = (b + a) % 65_521;
    }
    zlib.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&largura.to_be_bytes());
    ihdr.extend_from_slice(&altura.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    bloco(&mut png, b"IHDR", &ihdr);
    bloco(&mut png, b"IDAT", &zlib);
    bloco(&mut png, b"IEND", &[]);
    png
}
