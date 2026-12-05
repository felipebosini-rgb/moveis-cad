//! Testes do renderizador 2D (`vista3d::desenho2d`) que precisam de GPU. Sem adaptador (o CI não
//! tem placa), cada teste avisa e passa; com o adaptador de software (lavapipe) rodam de verdade.
//! Com `AXIORDOS_EXIGIR_GPU=1` a falta de adaptador é **falha**.
//!
//! Cada teste desenha uma cena pequena, lê a textura de volta e confere pixels-chave: a linha onde
//! deve estar, o fundo onde deve estar, a cor da camada, a hachura, a suavização.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Instant;

use vista3d::ImagemCor;
use vista3d::desenho2d::{
    Camada2D, Cena2D, FUNDO_PAPEL, Janela2D, LARGURA_MINIMA_PX, Renderizador2D,
};
use vista3d::wgpu as wgpu_;

fn criar_dispositivo() -> Option<(wgpu_::Device, wgpu_::Queue)> {
    let instancia =
        wgpu_::Instance::new(wgpu_::InstanceDescriptor::new_without_display_handle_from_env());
    let adaptador = pollster::block_on(instancia.request_adapter(&wgpu_::RequestAdapterOptions {
        power_preference: wgpu_::PowerPreference::LowPower,
        ..Default::default()
    }))
    .ok()?;
    // Os mesmos limites mínimos que o Slint pede.
    pollster::block_on(adaptador.request_device(&wgpu_::DeviceDescriptor {
        required_limits: wgpu_::Limits::downlevel_webgl2_defaults(),
        ..Default::default()
    }))
    .ok()
}

/// Um dispositivo só para todos os testes do arquivo (ver `tests/gpu.rs`: criar e destruir
/// dispositivos em threads paralelas derrubou o lavapipe).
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

const TINTA: [u8; 4] = [0x1d, 0x2a, 0x2d, 0xff];
const PETROLEO: [u8; 4] = [0x15, 0x43, 0x4d, 0xff];
const LATAO: [u8; 4] = [0x82, 0x60, 0x1c, 0xff];

fn pixel(img: &ImagemCor, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * img.largura + x) * 4) as usize;
    [
        img.dados[i],
        img.dados[i + 1],
        img.dados[i + 2],
        img.dados[i + 3],
    ]
}

fn perto(a: [u8; 4], b: [u8; 4], tol: i32) -> bool {
    (0..3).all(|i| (i32::from(a[i]) - i32::from(b[i])).abs() <= tol)
}

fn cena(estatica: Vec<Camada2D>) -> Cena2D {
    Cena2D {
        geracao: 1,
        estatica: Arc::new(estatica),
        dinamica: Vec::new(),
    }
}

/// Desenha e lê de volta.
fn quadro(r: &mut Renderizador2D, c: &Cena2D, j: &Janela2D, w: u32, h: u32) -> ImagemCor {
    let _ = r.desenhar(c, j, w, h);
    r.ler_imagem_cor().expect("imagem")
}

#[test]
fn fundo_de_papel_onde_nao_ha_nada_e_linha_onde_deve() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador2D::novo(&device, &queue);
    let mut c = Camada2D::nova();
    // Horizontal em y = 0 (o meio da imagem), de x = -40 a x = 40, com 4 px.
    c.segmento([-40.0, 0.0], [40.0, 0.0], TINTA, 4.0);
    let img = quadro(
        &mut r,
        &cena(vec![c]),
        &Janela2D::nova([0.0, 0.0], 1.0),
        100,
        60,
    );
    assert_eq!((img.largura, img.altura), (100, 60));
    // No meio da linha: tinta pura.
    assert!(
        perto(pixel(&img, 50, 29), TINTA, 3),
        "{:?}",
        pixel(&img, 50, 29)
    );
    assert!(perto(pixel(&img, 50, 30), TINTA, 3));
    // Longe dela: o papel.
    assert!(perto(pixel(&img, 50, 10), FUNDO_PAPEL, 0));
    assert!(perto(pixel(&img, 5, 55), FUNDO_PAPEL, 0));
    // Fora do comprimento (x > 40 + cantos): papel.
    assert!(perto(pixel(&img, 95, 30), FUNDO_PAPEL, 0));
    // Espessura de 4 px: as linhas 28 e 31 já são tinta, e a 26 e a 33 já não são.
    assert!(perto(pixel(&img, 50, 28), TINTA, 3));
    assert!(perto(pixel(&img, 50, 31), TINTA, 3));
    assert!(perto(pixel(&img, 50, 26), FUNDO_PAPEL, 0));
    assert!(perto(pixel(&img, 50, 33), FUNDO_PAPEL, 0));
}

#[test]
fn y_do_desenho_sobe_na_tela_e_x_vai_para_a_direita() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador2D::novo(&device, &queue);
    let mut c = Camada2D::nova();
    // Um ponto (segmento de comprimento zero) em (20, 10): 20 px à direita e 10 px acima do centro.
    c.segmento([20.0, 10.0], [20.0, 10.0], PETROLEO, 5.0);
    let img = quadro(
        &mut r,
        &cena(vec![c]),
        &Janela2D::nova([0.0, 0.0], 1.0),
        100,
        60,
    );
    assert!(
        perto(pixel(&img, 70, 20), PETROLEO, 3),
        "{:?}",
        pixel(&img, 70, 20)
    );
    // O simétrico (abaixo e à esquerda) é papel.
    assert!(perto(pixel(&img, 30, 40), FUNDO_PAPEL, 0));
    // Zoom: 2 unidades por pixel leva o ponto para 10 px e 5 px.
    let img = quadro(
        &mut r,
        &cena(vec![{
            let mut c = Camada2D::nova();
            c.segmento([20.0, 10.0], [20.0, 10.0], PETROLEO, 5.0);
            c
        }]),
        &Janela2D::nova([0.0, 0.0], 2.0),
        100,
        60,
    );
    assert!(
        perto(pixel(&img, 60, 25), PETROLEO, 3),
        "{:?}",
        pixel(&img, 60, 25)
    );
}

#[test]
fn a_linha_diagonal_e_suavizada() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador2D::novo(&device, &queue);
    let mut c = Camada2D::nova();
    c.segmento([-40.0, -25.0], [40.0, 25.0], TINTA, 1.5);
    let img = quadro(
        &mut r,
        &cena(vec![c]),
        &Janela2D::nova([0.0, 0.0], 1.0),
        100,
        60,
    );
    // Conta pixels totalmente de papel, totalmente de tinta e os intermediários.
    let (mut papel, mut cheio, mut meio) = (0, 0, 0);
    for y in 0..60 {
        for x in 0..100 {
            let p = pixel(&img, x, y);
            if perto(p, FUNDO_PAPEL, 0) {
                papel += 1;
            } else if perto(p, TINTA, 4) {
                cheio += 1;
            } else {
                meio += 1;
            }
        }
    }
    assert!(
        meio > 60,
        "poucos pixels suavizados: {meio} (papel {papel}, cheio {cheio})"
    );
    assert!(papel > 5000, "o fundo continua papel: {papel}");
}

#[test]
fn a_linha_fina_tem_espessura_minima_legivel() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador2D::novo(&device, &queue);
    let mut c = Camada2D::nova();
    // 0,05 pixel pedido: vale o mínimo. A linha em y = 0 fica entre as linhas 29 e 30 da imagem.
    c.segmento([-40.0, 0.0], [40.0, 0.0], TINTA, 0.05);
    let img = quadro(
        &mut r,
        &cena(vec![c]),
        &Janela2D::nova([0.0, 0.0], 1.0),
        100,
        60,
    );
    let a = pixel(&img, 50, 29);
    let b = pixel(&img, 50, 30);
    let soma_de_tinta: i32 = (0..3)
        .map(|i| {
            (i32::from(FUNDO_PAPEL[i]) - i32::from(a[i]))
                + (i32::from(FUNDO_PAPEL[i]) - i32::from(b[i]))
        })
        .sum();
    // Espessura de LARGURA_MINIMA_PX = 1: as duas linhas somam uma linha de tinta (3 canais).
    let esperado: i32 = (0..3)
        .map(|i| i32::from(FUNDO_PAPEL[i]) - i32::from(TINTA[i]))
        .sum::<i32>()
        * LARGURA_MINIMA_PX as i32;
    assert!(
        (soma_de_tinta - esperado).abs() < esperado / 5,
        "tinta {soma_de_tinta} esperada {esperado}"
    );
}

#[test]
fn triangulo_cheio_pinta_dentro_e_nao_fora_e_o_segmento_fica_por_cima() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador2D::novo(&device, &queue);
    let mut c = Camada2D::nova();
    // A hachura sólida (latão) cobre o quadrado -20..20; a linha de tinta passa por cima.
    c.triangulo([[-20.0, -20.0], [20.0, -20.0], [20.0, 20.0]], LATAO);
    c.triangulo([[-20.0, -20.0], [20.0, 20.0], [-20.0, 20.0]], LATAO);
    c.segmento([-30.0, 0.0], [30.0, 0.0], TINTA, 2.0);
    let img = quadro(
        &mut r,
        &cena(vec![c]),
        &Janela2D::nova([0.0, 0.0], 1.0),
        100,
        60,
    );
    assert!(
        perto(pixel(&img, 40, 20), LATAO, 2),
        "{:?}",
        pixel(&img, 40, 20)
    );
    assert!(perto(pixel(&img, 60, 40), LATAO, 2));
    assert!(
        perto(pixel(&img, 50, 30), TINTA, 4),
        "{:?}",
        pixel(&img, 50, 30)
    );
    // Fora do quadrado (x = 20 + 10 px) é papel.
    assert!(perto(pixel(&img, 85, 20), FUNDO_PAPEL, 0));
    assert!(perto(pixel(&img, 50, 5), FUNDO_PAPEL, 0));
}

#[test]
fn a_borda_do_triangulo_e_multiamostrada() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador2D::novo(&device, &queue);
    let mut c = Camada2D::nova();
    c.triangulo([[-30.0, -20.0], [30.0, -20.0], [0.0, 20.0]], PETROLEO);
    let img = quadro(
        &mut r,
        &cena(vec![c]),
        &Janela2D::nova([0.0, 0.0], 1.0),
        100,
        60,
    );
    let meios = (0..60)
        .flat_map(|y| (0..100).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let p = pixel(&img, x, y);
            !perto(p, FUNDO_PAPEL, 0) && !perto(p, PETROLEO, 2)
        })
        .count();
    assert!(meios > 40, "bordas do triângulo sem suavização: {meios}");
}

#[test]
fn camada_esmaecida_mistura_com_o_papel() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador2D::novo(&device, &queue);
    let mut forte = Camada2D::nova();
    forte.segmento([-40.0, 10.0], [40.0, 10.0], PETROLEO, 4.0);
    let mut fraca = Camada2D::nova();
    fraca.opacidade = 0.4;
    fraca.segmento([-40.0, -10.0], [40.0, -10.0], PETROLEO, 4.0);
    let img = quadro(
        &mut r,
        &cena(vec![forte, fraca]),
        &Janela2D::nova([0.0, 0.0], 1.0),
        100,
        60,
    );
    // y = +10 fica na linha 20; y = -10 na linha 40.
    let f = pixel(&img, 50, 20);
    let e = pixel(&img, 50, 40);
    assert!(perto(f, PETROLEO, 3), "{f:?}");
    // 40% de petróleo sobre o papel.
    for i in 0..3 {
        let esperado = f32::from(FUNDO_PAPEL[i]) * 0.6 + f32::from(PETROLEO[i]) * 0.4;
        assert!(
            (f32::from(e[i]) - esperado).abs() < 4.0,
            "canal {i}: {} esperado {esperado}",
            e[i]
        );
    }
}

#[test]
fn pan_e_zoom_nao_reenviam_a_estatica_e_a_geracao_nova_reenvia() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador2D::novo(&device, &queue);
    let mut c = Camada2D::nova();
    c.segmento([0.0, 0.0], [0.0, 0.0], PETROLEO, 5.0);
    let mut cena1 = cena(vec![c]);
    let a = quadro(&mut r, &cena1, &Janela2D::nova([0.0, 0.0], 1.0), 100, 60);
    assert!(perto(pixel(&a, 50, 30), PETROLEO, 3));
    assert_eq!(r.estatisticas().envios_da_estatica, 1);
    // Pan: o ponto vai para a esquerda (o centro anda para a direita 20 unidades).
    let b = quadro(&mut r, &cena1, &Janela2D::nova([20.0, 0.0], 1.0), 100, 60);
    assert!(perto(pixel(&b, 50, 30), FUNDO_PAPEL, 0));
    assert!(
        perto(pixel(&b, 30, 30), PETROLEO, 3),
        "{:?}",
        pixel(&b, 30, 30)
    );
    // Zoom e outro tamanho.
    let _ = quadro(&mut r, &cena1, &Janela2D::nova([20.0, 0.0], 0.25), 160, 90);
    assert_eq!(r.tamanho(), Some((160, 90)));
    assert_eq!(
        r.estatisticas().envios_da_estatica,
        1,
        "pan, zoom e redimensionar só trocam o uniforme"
    );
    // Geração nova: reenvia.
    cena1.geracao = 2;
    let _ = quadro(&mut r, &cena1, &Janela2D::nova([0.0, 0.0], 1.0), 100, 60);
    assert_eq!(r.estatisticas().envios_da_estatica, 2);
}

#[test]
fn a_dinamica_muda_a_cada_quadro_sem_tocar_na_estatica() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador2D::novo(&device, &queue);
    let mut base = Camada2D::nova();
    base.segmento([-40.0, 0.0], [40.0, 0.0], TINTA, 2.0);
    let mut c = cena(vec![base]);
    let mut din = Camada2D::nova();
    din.segmento([0.0, -20.0], [0.0, 20.0], LATAO, 3.0);
    c.dinamica = vec![din];
    let a = quadro(&mut r, &c, &Janela2D::nova([0.0, 0.0], 1.0), 100, 60);
    assert!(
        perto(pixel(&a, 50, 10), LATAO, 3),
        "{:?}",
        pixel(&a, 50, 10)
    );
    assert!(perto(pixel(&a, 20, 30), TINTA, 4));
    // Sem a dinâmica, a linha vertical some e a horizontal continua.
    c.dinamica = Vec::new();
    let b = quadro(&mut r, &c, &Janela2D::nova([0.0, 0.0], 1.0), 100, 60);
    assert!(perto(pixel(&b, 50, 10), FUNDO_PAPEL, 0));
    assert!(perto(pixel(&b, 20, 30), TINTA, 4));
    assert_eq!(r.estatisticas().envios_da_estatica, 1);
}

#[test]
fn coordenadas_enormes_longe_da_origem_nao_tremem() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador2D::novo(&device, &queue);
    // Obra a 5 km da origem do desenho: o desenho é relativo à origem da cena, não à do CAD.
    let (x0, y0) = (5_000_000.0, -3_000_000.0);
    let mut c = Camada2D::nova();
    c.segmento([x0 - 40.0, y0], [x0 + 40.0, y0], TINTA, 2.0);
    let img = quadro(
        &mut r,
        &cena(vec![c]),
        &Janela2D::nova([x0, y0], 1.0),
        100,
        60,
    );
    assert!(perto(pixel(&img, 50, 29), TINTA, 6) || perto(pixel(&img, 50, 30), TINTA, 6));
    assert!(perto(pixel(&img, 50, 10), FUNDO_PAPEL, 0));
}

#[test]
fn entrada_hostil_nao_quebra() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador2D::novo(&device, &queue);
    let mut c = Camada2D::nova();
    c.segmento([f64::NAN, 0.0], [10.0, 0.0], TINTA, 2.0);
    c.segmento([0.0, 0.0], [f64::INFINITY, 0.0], TINTA, 2.0);
    c.segmento([-40.0, 0.0], [40.0, 0.0], TINTA, f32::NAN);
    c.triangulo([[f64::NAN, 0.0], [1.0, 1.0], [2.0, 0.0]], LATAO);
    let cena1 = cena(vec![c]);
    let img = quadro(&mut r, &cena1, &Janela2D::nova([0.0, 0.0], 1.0), 100, 60);
    // Só o segmento bom, com a espessura mínima.
    assert_eq!(r.estatisticas().segmentos_estaticos, 1);
    assert_eq!(r.estatisticas().triangulos_estaticos, 0);
    assert!(!perto(pixel(&img, 50, 30), FUNDO_PAPEL, 0));
    // Janela inválida: só o fundo.
    for j in [
        Janela2D::nova([0.0, 0.0], 0.0),
        Janela2D::nova([0.0, 0.0], f64::NAN),
        Janela2D::nova([f64::NAN, 0.0], 1.0),
    ] {
        let img = quadro(&mut r, &cena1, &j, 100, 60);
        assert!(perto(pixel(&img, 50, 30), FUNDO_PAPEL, 0), "{j:?}");
    }
    // Tamanho zero vira 1x1; cena vazia só o fundo.
    let _ = r.desenhar(&Cena2D::vazia(), &Janela2D::nova([0.0, 0.0], 1.0), 0, 0);
    assert_eq!(r.tamanho(), Some((1, 1)));
}

#[test]
fn cor_de_fundo_da_janela() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador2D::novo(&device, &queue);
    let mut j = Janela2D::nova([0.0, 0.0], 1.0);
    j.fundo = [0x15, 0x43, 0x4d, 0xff];
    let img = quadro(&mut r, &Cena2D::vazia(), &j, 20, 20);
    assert!(perto(pixel(&img, 10, 10), PETROLEO, 0));
}

/// Medida de desempenho (rodar com `--ignored --nocapture`): 100 mil segmentos.
#[test]
#[ignore = "medida de desempenho: rode com --ignored --nocapture (lento no lavapipe em debug)"]
fn desempenho_de_100_mil_segmentos() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador2D::novo(&device, &queue);
    let mut c = Camada2D::nova();
    for i in 0..400 {
        for j in 0..250 {
            let (x, y) = (f64::from(i) * 20.0, f64::from(j) * 20.0);
            c.segmento([x, y], [x + 15.0, y + 5.0], TINTA, 1.0);
        }
    }
    assert_eq!(c.segmentos.len(), 100_000);
    let mut cena1 = cena(vec![c]);
    let janela = Janela2D::nova([4000.0, 2500.0], 8.0);
    let t = Instant::now();
    let _ = r.desenhar(&cena1, &janela, 1000, 700);
    let _ = r.ler_imagem_cor();
    let primeiro = t.elapsed();
    // Quadro sem mudança nenhuma: a mesma cena e a mesma janela.
    let t = Instant::now();
    for _ in 0..5 {
        let _ = r.desenhar(&cena1, &janela, 1000, 700);
        let _ = r.ler_imagem_cor();
    }
    let identico = t.elapsed() / 5;
    let t = Instant::now();
    for k in 0..5 {
        let j = Janela2D::nova([4000.0 + f64::from(k) * 100.0, 2500.0], 8.0);
        let _ = r.desenhar(&cena1, &j, 1000, 700);
        let _ = r.ler_imagem_cor();
    }
    let seguintes = t.elapsed() / 5;
    println!(
        "100 mil segmentos, 1000x700: primeiro quadro (envio + desenho + leitura) {primeiro:?}; \
         quadro sem mudança {identico:?}; quadro de pan (só desenho + leitura) {seguintes:?}; \
         bytes na GPU {}",
        r.estatisticas().bytes_na_gpu
    );
    assert_eq!(r.estatisticas().envios_da_estatica, 1);
    cena1.geracao += 1;
    let t = Instant::now();
    let _ = r.desenhar(&cena1, &janela, 1000, 700);
    println!("reenvio de uma geração nova: {:?}", t.elapsed());
}
