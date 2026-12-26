//! Destaques da escolha do modo de edição (triângulos translúcidos por cima da cena), na GPU, com câmera fixa:
//! o destaque na frente da caixa mistura a cor dele com a de baixo (a face fica visível por baixo do azul); o
//! destaque atrás da caixa não muda nenhum pixel (teste de profundidade).
//! O véu (`OpcoesDesenho::veu`, uma lista guardada na GPU) cobre a face exata da caixa, sem se afastar do
//! observador, em todas as câmeras; e trocar a lista ou a origem da cena não deixa a lista antiga na tela.
//! Sem adaptador, o teste avisa e passa (como em `corte_gpu.rs`); com o lavapipe ele roda de verdade.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use vista3d::wgpu as wgpu_;

use modelo::{Id, Transformacao};
use vista3d::{
    CameraVista, CenaVista, Destaque3d, ImagemCor, ImagemId, Linha3d, MalhaMundo, ModoVista,
    OpcoesDesenho, Projecao, ReferenciaObjeto, Renderizador,
};

/// A cor do véu (a de `COR_DO_VEU` no editor): fundo da Maquete, meio transparente.
const COR_VEU: [u8; 4] = [0xf7, 0xf2, 0xe9, 150];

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

/// Os 12 triângulos das faces da caixa de `cena_caixa` (cubo de -250 a 250 mm), na cor `cor`: o véu exatamente
/// sobre as faces, sem deslocar. Ordem: x -250, x +250, y -250, y +250, z -250, z +250 (2 triângulos cada).
fn faces_da_caixa(cor: [u8; 4]) -> Vec<Destaque3d> {
    let h = 250.0;
    let mut tris = Vec::new();
    for eixo in 0..3 {
        let (i, j) = ((eixo + 1) % 3, (eixo + 2) % 3);
        for s in [-h, h] {
            let ponto = |u: f64, v: f64| {
                let mut p = [0.0; 3];
                p[eixo] = s;
                p[i] = u;
                p[j] = v;
                p
            };
            let (c0, c1, c2, c3) = (ponto(-h, -h), ponto(h, -h), ponto(h, h), ponto(-h, h));
            tris.push(Destaque3d {
                a: c0,
                b: c1,
                c: c2,
                cor,
            });
            tris.push(Destaque3d {
                a: c0,
                b: c2,
                c: c3,
                cor,
            });
        }
    }
    tris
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

/// Como `quadro`, com o véu e as anotações.
fn quadro_com(
    r: &mut Renderizador,
    veu: Option<&Arc<Vec<Destaque3d>>>,
    destaques: &[Destaque3d],
    anotacoes: &[Linha3d],
) -> ImagemCor {
    let cam = camera();
    r.desenhar(
        &cam,
        &OpcoesDesenho {
            modo: ModoVista::Sombreado,
            veu,
            destaques,
            anotacoes,
            ..Default::default()
        },
        200,
        200,
    );
    r.ler_imagem_cor().unwrap()
}

/// Um quadro `lado × lado` de `cam` (modo Sombreado), com o véu dado.
fn quadro_em(
    r: &mut Renderizador,
    cam: &CameraVista,
    lado: u32,
    veu: Option<&Arc<Vec<Destaque3d>>>,
) -> ImagemCor {
    r.desenhar(
        cam,
        &OpcoesDesenho {
            modo: ModoVista::Sombreado,
            veu,
            ..Default::default()
        },
        lado,
        lado,
    );
    r.ler_imagem_cor().unwrap()
}

/// As câmeras de `veu_coplanar_cobre_a_face_inteira_sem_falha`, cada uma com o lado da imagem em pixels.
fn cameras_do_veu() -> Vec<(&'static str, CameraVista, u32)> {
    // De perto: a caixa ocupa boa parte do quadro de 200 px.
    let perto = camera();
    // A mesma direção com o olho 20 vezes mais longe: a caixa fica pequena na tela (o plano longe acompanha).
    // O quadro é de 1600 px para a caixa ter pixels para a checagem (5x5 uniforme, a mais de 2 px da borda).
    let longe = CameraVista {
        olho: [0.0, -36_000.0, 36_000.0],
        longe: 200_000.0,
        ..camera()
    };
    // Rasante: o olho 3 graus acima do plano do topo (z = 250), a 3000 mm do centro do topo.
    let (seno, cosseno) = 3.0_f64.to_radians().sin_cos();
    let rasante = CameraVista {
        olho: [0.0, -3000.0 * cosseno, 250.0 + 3000.0 * seno],
        alvo: [0.0, 0.0, 250.0],
        ..camera()
    };
    // Projeção paralela: a altura visível de 1200 mm, a caixa de 500 mm no meio do quadro.
    let paralela = CameraVista {
        projecao: Projecao::Ortogonal { altura: 1200.0 },
        ..camera()
    };
    vec![
        ("de perto", perto, 200),
        ("longe, caixa pequena", longe, 1600),
        ("rasante", rasante, 200),
        ("paralela", paralela, 200),
    ]
}

fn dist2(a: [u8; 3], b: [u8; 3]) -> i64 {
    (0..3)
        .map(|k| {
            let d = i64::from(a[k]) - i64::from(b[k]);
            d * d
        })
        .sum()
}

/// Um pixel que o véu não clareou: a posição, a cor sem véu e a cor com véu.
type Falha = ((u32, u32), [u8; 3], [u8; 3]);

/// Para cada pixel do objeto (id diferente de 0 sem véu) com a vizinhança 5x5 de uma só cor sem véu (ou seja, a mais de
/// 2 px da silhueta e das arestas), confere se o pixel com véu ficou mais perto da cor do véu. Devolve quantos pixels
/// foram conferidos e os que não ficaram (posição, cor sem véu, cor com véu).
fn confere_veu(
    base: &ImagemCor,
    ids: &ImagemId,
    com: &ImagemCor,
    cor_do_veu: [u8; 3],
) -> (usize, Vec<Falha>) {
    let (w, h) = (base.largura, base.altura);
    let mut conferidos = 0;
    let mut falhas = Vec::new();
    for y in 2..h - 2 {
        for x in 2..w - 2 {
            if ids.dados[(y * w + x) as usize] == 0 {
                continue;
            }
            let antes = pixel(base, x, y);
            let uniforme =
                (y - 2..=y + 2).all(|yy| (x - 2..=x + 2).all(|xx| pixel(base, xx, yy) == antes));
            if !uniforme {
                continue;
            }
            conferidos += 1;
            let depois = pixel(com, x, y);
            if dist2(depois, cor_do_veu) >= dist2(antes, cor_do_veu) {
                falhas.push(((x, y), antes, depois));
            }
        }
    }
    (conferidos, falhas)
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
fn veu_esmaece_a_face_e_nao_cobre_a_anotacao() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena_caixa(), [0.0; 3]);
    // Linha laranja no plano y = -260: entre o véu (y = -300) e a face da caixa (y = -250), cruzando a face.
    let anotacoes = [Linha3d {
        a: [-300.0, -260.0, 0.0],
        b: [300.0, -260.0, 0.0],
        cor: [240, 120, 20, 255],
    }];
    let veu = Arc::new(quadrado_em_y(-300.0, 400.0, COR_VEU));

    let sem = quadro_com(&mut r, None, &[], &anotacoes);
    let com_veu = quadro_com(&mut r, Some(&veu), &[], &anotacoes);
    // Controle: a mesma lista como destaque (desenhado por cima das anotações) tem de mudar a linha.
    let como_destaque = quadro_com(&mut r, None, veu.as_slice(), &anotacoes);

    let pixels = || (0..200).flat_map(|y| (0..200).map(move |x| (x, y)));

    // A linha: o véu não a cobre, então o pixel é o mesmo com e sem véu.
    let laranjas: Vec<(u32, u32)> = pixels()
        .filter(|&(x, y)| {
            let p = pixel(&sem, x, y);
            p[0] >= 200 && (90..=170).contains(&p[1]) && p[2] <= 80
        })
        .collect();
    assert!(!laranjas.is_empty(), "a linha laranja aparece sem o véu");
    for &(x, y) in &laranjas {
        assert_eq!(
            pixel(&com_veu, x, y),
            pixel(&sem, x, y),
            "o véu cobre a anotação em ({x}, {y})"
        );
    }
    assert!(
        laranjas
            .iter()
            .any(|&(x, y)| pixel(&como_destaque, x, y) != pixel(&sem, x, y)),
        "o mesmo véu como destaque muda a linha (controle)"
    );

    // A face: o véu esmaece a caixa, e o pixel dela clareia.
    let mudou = pixels()
        .filter(|&(x, y)| pixel(&sem, x, y) != pixel(&com_veu, x, y))
        .count();
    assert!(mudou > 1000, "o véu esmaece a face: {mudou} pixels mudaram");
    let (fx, fy) = pixels()
        .find(|&(x, y)| {
            let p = pixel(&sem, x, y);
            p[0] >= 100 && p[1] < 100 && p[2] < 100 && pixel(&com_veu, x, y) != p
        })
        .expect("a face vermelha aparece e o véu a cobre");
    let soma = |c: [u8; 3]| u32::from(c[0]) + u32::from(c[1]) + u32::from(c[2]);
    let (antes, depois) = (pixel(&sem, fx, fy), pixel(&com_veu, fx, fy));
    assert!(
        soma(depois) > soma(antes),
        "a face clareia com o véu: antes {antes:?}, depois {depois:?}"
    );

    // Véu vazio: a imagem é a de sempre (sem o campo preenchido, nada muda).
    let vazio = Arc::new(Vec::new());
    assert!(
        quadro(&mut r, &[]).dados == quadro_com(&mut r, Some(&vazio), &[], &[]).dados,
        "véu vazio: imagem de sempre"
    );
}

#[test]
fn veu_coplanar_cobre_a_face_inteira_sem_falha() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena_caixa(), [0.0; 3]);
    let veu = Arc::new(faces_da_caixa(COR_VEU));
    assert_eq!(veu.len(), 12, "as 6 faces da caixa, 2 triângulos cada");
    let cor_do_veu = [COR_VEU[0], COR_VEU[1], COR_VEU[2]];

    for (nome, cam, lado) in cameras_do_veu() {
        let base = quadro_em(&mut r, &cam, lado, None);
        // A imagem de id do quadro sem véu: é ela que diz quais pixels são do objeto.
        let ids = r.ler_imagem_id().expect("a imagem de id");
        let com = quadro_em(&mut r, &cam, lado, Some(&veu));
        let (conferidos, falhas) = confere_veu(&base, &ids, &com, cor_do_veu);
        assert!(
            conferidos > 0,
            "{nome}: nenhum pixel do objeto para conferir"
        );
        assert!(
            falhas.is_empty(),
            "{nome}: {} de {conferidos} pixels do objeto não ficaram mais perto da cor do véu; primeiros (posição, sem véu, com véu): {:?}",
            falhas.len(),
            &falhas[..falhas.len().min(5)]
        );
    }
}

#[test]
fn veu_troca_quando_a_lista_troca() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena_caixa(), [0.0; 3]);
    let cam = camera();
    // Lista 1: um quadrado grande na frente da caixa. Lista 2: só a face de cima da caixa (outra face).
    let l1 = Arc::new(quadrado_em_y(-300.0, 400.0, COR_VEU));
    let l2 = Arc::new(faces_da_caixa([40, 100, 230, 200])[10..12].to_vec());

    let mut imagens = Vec::new();
    for veu in [Some(&l1), Some(&l2), None] {
        let na_mesma = quadro_em(&mut r, &cam, 200, veu);
        // Um renderizador novo, com a mesma cena e a mesma origem, desenha só este quadro.
        let mut novo = Renderizador::novo(&device, &queue);
        novo.definir_cena(cena_caixa(), [0.0; 3]);
        let do_zero = quadro_em(&mut novo, &cam, 200, veu);
        assert!(
            na_mesma.dados == do_zero.dados,
            "o véu do quadro não é o da lista dele (lista {:?})",
            veu.map(|v| v.len())
        );
        imagens.push(na_mesma);
    }
    // Os três quadros são diferentes: a comparação acima prova alguma coisa.
    assert_ne!(
        imagens[0].dados, imagens[1].dados,
        "as listas 1 e 2 dão imagens diferentes"
    );
    assert_ne!(
        imagens[1].dados, imagens[2].dados,
        "a lista 2 e nenhum véu dão imagens diferentes"
    );
}

#[test]
fn veu_troca_quando_a_origem_troca() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let cena = cena_caixa();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(Arc::clone(&cena), [0.0; 3]);
    let veu = Arc::new(quadrado_em_y(-300.0, 400.0, COR_VEU));
    let cam = camera();
    // O véu fica guardado com a origem [0; 3].
    let _ = quadro_em(&mut r, &cam, 200, Some(&veu));

    // A mesma cena, com o alvo 20 m longe da origem antiga: a origem vira o alvo. O olho segue na mesma
    // direção (a caixa aparece no mesmo lugar da tela), a 20 m do alvo.
    let d = 20_000.0 * std::f64::consts::FRAC_1_SQRT_2;
    let longe = CameraVista {
        alvo: [0.0, -1800.0 + d, 1800.0 - d],
        longe: 20_000.0,
        ..camera()
    };
    r.definir_cena(Arc::clone(&cena), longe.alvo);
    let com_origem_nova = quadro_em(&mut r, &longe, 200, Some(&veu));

    let mut novo = Renderizador::novo(&device, &queue);
    novo.definir_cena(Arc::clone(&cena), longe.alvo);
    let do_zero = quadro_em(&mut novo, &longe, 200, Some(&veu));
    assert!(
        com_origem_nova.dados == do_zero.dados,
        "com a origem nova, o véu é o de um renderizador novo"
    );

    // A caixa está na tela: sem véu a imagem é outra (senão a comparação acima não diz nada).
    let sem = quadro_em(&mut novo, &longe, 200, None);
    let mudou = (0..200)
        .flat_map(|y| (0..200).map(move |x| (x, y)))
        .filter(|&(x, y)| pixel(&sem, x, y) != pixel(&com_origem_nova, x, y))
        .count();
    assert!(
        mudou > 1000,
        "o véu aparece com a origem nova: {mudou} pixels mudaram"
    );
}
