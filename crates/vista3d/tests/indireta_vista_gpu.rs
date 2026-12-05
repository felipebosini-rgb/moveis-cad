//! A luz indireta progressiva na **vista Realista** (B2), de ponta a ponta no `Renderizador`:
//!
//! - em movimento a imagem é a da fase A, byte a byte (ligar a opção não muda nada);
//! - parada, a imagem acumula, reinicia quando a câmera muda, continua quando não muda, para no
//!   teto e é determinística (duas execuções, mesma imagem);
//! - os dois termos de ambiente da fase A **saem**: com a luz indireta, `intensidade_ceu` não muda
//!   a imagem (na fase A ela é o ambiente);
//! - o espelho planar fica como na fase A (o reflexo não é contado duas vezes).
//!
//! Sem adaptador com compute cada teste avisa e passa; com `AXIORDOS_EXIGIR_GPU=1` a falta dele é
//! falha.

use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use vista3d::abertura::{DispositivoAberto, abrir_dispositivo};
use vista3d::exemplos::{
    camera_da_cozinha, camera_da_sala_do_espelho, camera_do_cornell, cornell_de_teste,
    cozinha_de_teste, opcoes_da_cozinha, opcoes_da_sala_do_espelho, opcoes_do_cornell,
    sala_do_espelho,
};
use vista3d::realista::indireta::acumulador::{Acumulador, acumular};
use vista3d::realista::indireta::{
    ContextoDoCaminho, FontesDeLuz, OpcoesBvh, OpcoesCaminho, montar,
};
use vista3d::realista::{EstadoDaIndireta, OpcoesRealista, QualidadeRealista};
use vista3d::wgpu as wgpu_;
use vista3d::{CameraVista, CenaVista, ImagemCor, ModoVista, OpcoesDesenho, Renderizador};

fn exigir_gpu() -> bool {
    std::env::var("AXIORDOS_EXIGIR_GPU").is_ok_and(|v| !v.is_empty() && v != "0")
}

fn aberto_unico() -> &'static Option<DispositivoAberto> {
    static C: OnceLock<Option<DispositivoAberto>> = OnceLock::new();
    C.get_or_init(|| {
        let instancia =
            wgpu_::Instance::new(wgpu_::InstanceDescriptor::new_without_display_handle_from_env());
        let a = abrir_dispositivo(instancia, wgpu_::PowerPreference::LowPower).ok()?;
        a.decisao.indireta_disponivel().then_some(a)
    })
}

fn trava() -> MutexGuard<'static, ()> {
    static T: Mutex<()> = Mutex::new(());
    T.lock().unwrap_or_else(|e| e.into_inner())
}

macro_rules! precisa_de_compute {
    () => {{
        let guarda = trava();
        match aberto_unico() {
            Some(a) => (guarda, a),
            None => {
                if exigir_gpu() {
                    panic!("sem GPU com compute, e AXIORDOS_EXIGIR_GPU=1 pede uma");
                }
                eprintln!("AVISO: sem adaptador com compute; teste de GPU ignorado");
                return;
            }
        }
    }};
}

const L: u32 = 160;
const A: u32 = 120;

fn renderizador(a: &DispositivoAberto, cena: CenaVista, camera: &CameraVista) -> Renderizador {
    let mut r = Renderizador::novo(&a.dispositivo, &a.fila);
    r.definir_cena(std::sync::Arc::new(cena), camera.alvo);
    r
}

fn quadro(r: &mut Renderizador, camera: &CameraVista, o: &OpcoesRealista) -> ImagemCor {
    r.desenhar(
        camera,
        &OpcoesDesenho {
            modo: ModoVista::Realista,
            realista: Some(o),
            ..OpcoesDesenho::default()
        },
        L,
        A,
    );
    r.ler_imagem_cor().expect("imagem de cor")
}

/// Desenha até a BVH sair (a montagem é numa thread).
fn esperar_a_bvh(r: &mut Renderizador, camera: &CameraVista, o: &OpcoesRealista) {
    let limite = Instant::now() + Duration::from_secs(120);
    loop {
        quadro(r, camera, o);
        match r.estado_da_indireta() {
            EstadoDaIndireta::MontandoBvh => {}
            EstadoDaIndireta::Indisponivel(m) => panic!("luz indireta indisponível: {m}"),
            _ => return,
        }
        assert!(Instant::now() < limite, "a BVH não saiu em 120 s");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Desenha com a câmera parada até a acumulação completar (o teto está nas opções).
fn acumular_ate_o_teto(
    r: &mut Renderizador,
    camera: &CameraVista,
    o: &OpcoesRealista,
) -> ImagemCor {
    r.definir_camera_parada(true);
    let mut img = quadro(r, camera, o);
    for _ in 0..4000 {
        if !r.pede_novo_quadro() {
            return img;
        }
        img = quadro(r, camera, o);
    }
    panic!("a acumulação não terminou: {:?}", r.estado_da_indireta());
}

fn qualidade() -> QualidadeRealista {
    let mut q = QualidadeRealista::navegacao();
    q.lado_textura = 128;
    q
}

fn opcoes_cornell(luz_indireta: bool, teto: u32) -> OpcoesRealista {
    let mut o = opcoes_do_cornell(qualidade());
    o.luz_indireta = luz_indireta;
    o.amostras_indireta_maximas = teto;
    o
}

fn diferenca_media(a: &ImagemCor, b: &ImagemCor) -> f64 {
    assert_eq!(a.dados.len(), b.dados.len());
    let soma: u64 = a
        .dados
        .iter()
        .zip(&b.dados)
        .map(|(x, y)| u64::from(x.abs_diff(*y)))
        .sum();
    soma as f64 / a.dados.len() as f64
}

/// Compara duas imagens byte a byte; a mensagem de falha resume (quantos bytes, o maior desvio)
/// em vez de despejar as imagens.
fn confere_iguais(nome: &str, a: &ImagemCor, b: &ImagemCor) {
    assert_eq!(a.dados.len(), b.dados.len(), "{nome}: tamanhos");
    let difs: Vec<u8> = a
        .dados
        .iter()
        .zip(&b.dados)
        .map(|(x, y)| x.abs_diff(*y))
        .filter(|d| *d > 0)
        .collect();
    assert!(
        difs.is_empty(),
        "{nome}: {} de {} bytes diferem (maior desvio {})",
        difs.len(),
        a.dados.len(),
        difs.iter().max().copied().unwrap_or(0)
    );
}

/// Como [`confere_iguais`], com a folga que o backend GL do lavapipe pede: no GL alguns bytes
/// (menos de 0,1 %) saem 1 acima ou abaixo (arredondamento do Rgba16Float para o 8 bits); no Vulkan
/// as duas imagens são idênticas.
fn confere_quase_iguais(nome: &str, a: &ImagemCor, b: &ImagemCor) {
    assert_eq!(a.dados.len(), b.dados.len(), "{nome}: tamanhos");
    let difs: Vec<u8> = a
        .dados
        .iter()
        .zip(&b.dados)
        .map(|(x, y)| x.abs_diff(*y))
        .filter(|d| *d > 0)
        .collect();
    let maior = difs.iter().max().copied().unwrap_or(0);
    assert!(
        maior <= 1 && difs.len() * 1000 <= a.dados.len(),
        "{nome}: {} de {} bytes diferem (maior desvio {maior})",
        difs.len(),
        a.dados.len(),
    );
}

fn luminancia_media(img: &ImagemCor) -> f64 {
    let mut s = 0.0;
    for p in img.dados.chunks_exact(4) {
        s += 0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2]);
    }
    s / (img.dados.len() / 4) as f64 / 255.0
}

#[test]
fn em_movimento_a_imagem_e_a_da_fase_a_byte_a_byte() {
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    let ligada = opcoes_cornell(true, 64);
    esperar_a_bvh(&mut r, &camera, &ligada);
    r.definir_camera_parada(false);
    let em_movimento = quadro(&mut r, &camera, &ligada);
    assert_eq!(r.estado_da_indireta(), EstadoDaIndireta::EmMovimento);

    let mut ref_r = renderizador(a, cornell_de_teste(), &camera);
    let fase_a = quadro(&mut ref_r, &camera, &opcoes_cornell(false, 64));
    confere_iguais("em movimento", &em_movimento, &fase_a);
}

#[test]
fn parada_acumula_ate_o_teto_e_e_deterministica() {
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 24);
    let fazer = || {
        let mut r = renderizador(a, cornell_de_teste(), &camera);
        esperar_a_bvh(&mut r, &camera, &o);
        let img = acumular_ate_o_teto(&mut r, &camera, &o);
        assert_eq!(r.amostras_indiretas(), 24, "o teto das amostras");
        assert!(matches!(
            r.estado_da_indireta(),
            EstadoDaIndireta::Completa { amostras: 24 }
        ));
        assert!(!r.pede_novo_quadro());
        // Outro quadro depois do teto não muda nada.
        let mais = quadro(&mut r, &camera, &o);
        confere_iguais("depois do teto", &mais, &img);
        img
    };
    let um = fazer();
    let dois = fazer();
    confere_iguais("duas execuções", &um, &dois);

    // E a luz indireta mudou a imagem em relação à fase A.
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    let fase_a = quadro(&mut r, &camera, &opcoes_cornell(false, 24));
    let d = diferenca_media(&um, &fase_a);
    assert!(
        d > 0.5,
        "a imagem com luz indireta é igual à da fase A ({d})"
    );
}

#[test]
fn mexer_na_camera_reinicia_e_sem_mexer_continua() {
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 1024);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    r.definir_camera_parada(true);
    quadro(&mut r, &camera, &o);
    let primeira = r.amostras_indiretas();
    assert!(primeira >= 1);
    for _ in 0..3 {
        quadro(&mut r, &camera, &o);
    }
    let depois = r.amostras_indiretas();
    assert!(depois > primeira, "continua: {primeira} -> {depois}");
    // A câmera muda um pouco: reinicia (o contador cai para o de um quadro só).
    let mut outra = camera;
    outra.olho[0] += 40.0;
    quadro(&mut r, &outra, &o);
    let reiniciou = r.amostras_indiretas();
    assert!(
        reiniciou < depois,
        "reinicia: {depois} -> {reiniciou} (amostras)"
    );
    // Câmera em movimento: o quadro é a fase A e o contador fica onde estava, sem avançar.
    r.definir_camera_parada(false);
    quadro(&mut r, &outra, &o);
    assert_eq!(r.amostras_indiretas(), reiniciou);
}

#[test]
fn com_luz_indireta_o_ambiente_da_fase_a_sai_e_intensidade_ceu_nao_muda_a_imagem() {
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let teto = 16;
    let com = |intensidade: f32, indireta: bool| {
        let mut o = opcoes_cornell(indireta, teto);
        o.intensidade_ceu = intensidade;
        let mut r = renderizador(a, cornell_de_teste(), &camera);
        if indireta {
            esperar_a_bvh(&mut r, &camera, &o);
            acumular_ate_o_teto(&mut r, &camera, &o)
        } else {
            quadro(&mut r, &camera, &o)
        }
    };
    // Na fase A a intensidade do céu é o ambiente: muda a imagem.
    let fase_a_baixa = com(0.2, false);
    let fase_a_alta = com(1.5, false);
    assert!(
        diferenca_media(&fase_a_baixa, &fase_a_alta) > 0.3,
        "a fase A deveria depender de intensidade_ceu"
    );
    // Com a luz indireta o ambiente da fase A saiu: a imagem não depende dela.
    let baixa = com(0.2, true);
    let alta = com(1.5, true);
    confere_quase_iguais("o ambiente da fase A continua na imagem", &baixa, &alta);
}

#[test]
fn o_espelho_planar_fica_como_na_fase_a() {
    let (_g, a) = precisa_de_compute!();
    let camera = camera_da_sala_do_espelho();
    let teto = 16;
    let mut o = opcoes_da_sala_do_espelho(qualidade());
    o.amostras_indireta_maximas = teto;
    let mut fase_a_o = o.clone();
    fase_a_o.luz_indireta = false;
    let mut ind_o = o.clone();
    ind_o.luz_indireta = true;

    let mut r0 = renderizador(a, sala_do_espelho(), &camera);
    let fase_a = quadro(&mut r0, &camera, &fase_a_o);
    let mut r1 = renderizador(a, sala_do_espelho(), &camera);
    esperar_a_bvh(&mut r1, &camera, &ind_o);
    let com_luz = acumular_ate_o_teto(&mut r1, &camera, &ind_o);

    // A imagem inteira mudou (a parede, o piso...), mas o miolo do espelho (o reflexo planar) não:
    // o pixel igual ao da fase A em boa parte do espelho (em torno do centro da imagem).
    let mut iguais = 0usize;
    let mut total = 0usize;
    let (x0, x1, y0, y1) = (L / 3, 2 * L / 3, A / 4, 3 * A / 4);
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * L + x) * 4) as usize;
            total += 1;
            if fase_a.dados[i..i + 3] == com_luz.dados[i..i + 3] {
                iguais += 1;
            }
        }
    }
    let geral = diferenca_media(&fase_a, &com_luz);
    assert!(geral > 0.3, "a luz indireta não mudou a sala ({geral})");
    assert!(
        iguais * 10 >= total * 2,
        "o reflexo planar mudou: só {iguais} de {total} pixels do miolo iguais à fase A"
    );
}

#[test]
fn a_cozinha_parada_nao_escurece_nem_estoura_em_relacao_a_fase_a() {
    // P2 do B1: a luz indireta troca o ambiente da fase A (compensado por `intensidade_ceu`), e a
    // imagem parada tem de ficar numa faixa razoável do brilho da fase A. O número medido vai para
    // a especificação; aqui só a faixa (0,5 a 2) que um erro de unidade ou de exposição romperia.
    let (_g, a) = precisa_de_compute!();
    let camera = camera_da_cozinha();
    let mut o = opcoes_da_cozinha(10.0, qualidade());
    o.amostras_indireta_maximas = 64;
    let mut fase_a_o = o.clone();
    fase_a_o.luz_indireta = false;
    let mut ind_o = o.clone();
    ind_o.luz_indireta = true;
    let mut r0 = renderizador(a, cozinha_de_teste(), &camera);
    let fase_a = quadro(&mut r0, &camera, &fase_a_o);
    let mut r1 = renderizador(a, cozinha_de_teste(), &camera);
    esperar_a_bvh(&mut r1, &camera, &ind_o);
    let parada = acumular_ate_o_teto(&mut r1, &camera, &ind_o);
    let mem = r1.memoria_realista().expect("memória");
    let sem = r0.memoria_realista().expect("memória");
    // A memória da luz indireta entra no total (BVH, fontes, acumulador, caches e G-buffer).
    assert_eq!(sem.indireta, 0);
    assert!(mem.indireta > 0 && mem.total() > sem.total());
    // 56 bytes por pixel (acumulador 24 + dois caches HDR 16 + dois G-buffers 16) mais a BVH e as
    // fontes (céu 512 x 256 x 16 B = 2 MiB).
    assert!(mem.indireta >= u64::from(L * A) * 56 + 2 * 1024 * 1024);
    eprintln!(
        "cozinha {L}x{A}: memória da luz indireta {:.2} MiB (total do Realista {:.1} MiB, sem ela {:.1} MiB)",
        mem.indireta as f64 / 1048576.0,
        mem.total_mib(),
        sem.total_mib()
    );
    let (la, lp) = (luminancia_media(&fase_a), luminancia_media(&parada));
    eprintln!(
        "cozinha 10 h: luminância média fase A {la:.4}, parada (64 amostras) {lp:.4}, razão {:.3}",
        lp / la
    );
    assert!(lp / la > 0.5 && lp / la < 2.0, "razão {}", lp / la);
}

#[test]
fn o_gbuffer_da_fase_a_da_o_mesmo_ponto_que_o_raio_da_camera() {
    // O acumulador do modo G-buffer (demodulado pelo albedo) contra o da CPU (raio da câmera, sem
    // demodular): a razão entre os dois por bloco é o albedo do ponto visível. Numa parede branca
    // ela é a mesma em todos os blocos; um G-buffer com a normal, a profundidade ou o albedo
    // errados a faria variar (ou zerar).
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    const N: u32 = 64;
    let o = opcoes_cornell(true, N);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    acumular_ate_o_teto(&mut r, &camera, &o);
    let gpu = r.ler_acumulador_indireta().expect("acumulador");
    assert_eq!(gpu.amostras, N);
    assert_eq!(gpu.invalidas, 0);
    let m = gpu.media_indireta();

    let cena = cornell_de_teste();
    let bvh = montar(
        &cena,
        None,
        &OpcoesBvh {
            tolerancia_de_nivel_mm: None,
            ..OpcoesBvh::default()
        },
    )
    .expect("monta");
    let fontes = FontesDeLuz::de_opcoes(&o, bvh.origem, 512);
    let ctx = ContextoDoCaminho::novo(&bvh, &fontes, &camera, L, A, OpcoesCaminho::default())
        .expect("câmera");
    let mut acc = Acumulador::novo(L, A, false);
    acumular(&ctx, &mut acc, N, 0, &|| false);
    let cpu = acc.imagem_indireta();

    let lado = 8;
    let mut razoes = Vec::new();
    for by in (A / 4 / lado)..(3 * A / 4 / lado) {
        for bx in (L / 3 / lado)..(2 * L / 3 / lado) {
            let (mut g, mut c) = (0.0f64, 0.0f64);
            for y in by * lado..(by + 1) * lado {
                for x in bx * lado..(bx + 1) * lado {
                    let i = (y * L + x) as usize;
                    g += f64::from(m[3 * i] + m[3 * i + 1] + m[3 * i + 2]);
                    c += f64::from(cpu[i][0] + cpu[i][1] + cpu[i][2]);
                }
            }
            if g > 1e-3 && c > 1e-3 {
                razoes.push(c / g);
            }
        }
    }
    assert!(razoes.len() > 20, "poucos blocos com luz: {}", razoes.len());
    razoes.sort_by(|a, b| a.partial_cmp(b).expect("sem NaN"));
    let mediana = razoes[razoes.len() / 2];
    assert!(
        mediana > 0.1 && mediana < 1.0,
        "a razão (o albedo) fora do possível: {mediana}"
    );
    let perto = razoes
        .iter()
        .filter(|r| (**r / mediana - 1.0).abs() < 0.3)
        .count();
    assert!(
        perto * 10 >= razoes.len() * 6,
        "só {perto} de {} blocos com o albedo da mediana ({mediana:.3})",
        razoes.len()
    );
}
