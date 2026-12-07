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

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use vista3d::abertura::{DispositivoAberto, abrir_dispositivo};
use vista3d::exemplos::{
    APARENCIA_VERDE, camera_da_cozinha, camera_da_sala_do_espelho, camera_do_cornell, cornell_com,
    cornell_de_teste, cozinha_de_teste, opcoes_da_cozinha, opcoes_da_cozinha_noite,
    opcoes_da_sala_do_espelho, opcoes_do_cornell, sala_do_espelho,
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
    quadro_em(r, camera, o, L, A)
}

/// Um quadro de `largura x altura` (os testes de redimensionar mudam o tamanho entre quadros).
fn quadro_em(
    r: &mut Renderizador,
    camera: &CameraVista,
    o: &OpcoesRealista,
    largura: u32,
    altura: u32,
) -> ImagemCor {
    r.desenhar(
        camera,
        &OpcoesDesenho {
            modo: ModoVista::Realista,
            realista: Some(o),
            ..OpcoesDesenho::default()
        },
        largura,
        altura,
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
    acumular_ate_o_teto_em(r, camera, o, L, A)
}

fn acumular_ate_o_teto_em(
    r: &mut Renderizador,
    camera: &CameraVista,
    o: &OpcoesRealista,
    largura: u32,
    altura: u32,
) -> ImagemCor {
    r.definir_camera_parada(true);
    let mut img = quadro_em(r, camera, o, largura, altura);
    for _ in 0..4000 {
        if !r.pede_novo_quadro() {
            return img;
        }
        img = quadro_em(r, camera, o, largura, altura);
    }
    panic!("a acumulação não terminou: {:?}", r.estado_da_indireta());
}

/// O estado e as amostras do acumulador dizem a mesma coisa (nunca um quadro de atraso).
fn confere_estado_e_amostras(r: &Renderizador) {
    match r.estado_da_indireta() {
        EstadoDaIndireta::Acumulando { amostras, .. } | EstadoDaIndireta::Completa { amostras } => {
            assert_eq!(
                amostras,
                r.amostras_indiretas(),
                "o estado está atrasado em relação ao acumulador"
            );
        }
        _ => {}
    }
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

// ---------------------------------------------------------------------------------------------
// Reinício, orçamento, identidade da cena, vista grande (achados A1, A2, A3, A6 da revisão)
// ---------------------------------------------------------------------------------------------

#[test]
fn depois_de_completar_o_teto_mexer_a_camera_e_parar_volta_a_acumular() {
    // A1 (sonda S4): `decidir` olhava as amostras do acumulador velho (no teto), e o quadro que
    // reiniciava somava 1 amostra e ficava `Completa`: a vista parava em 1 amostra para sempre.
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 8);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    acumular_ate_o_teto(&mut r, &camera, &o);
    assert_eq!(
        r.estado_da_indireta(),
        EstadoDaIndireta::Completa { amostras: 8 }
    );
    // Como o app: um quadro em movimento com a câmera nova, depois parada.
    let mut outra = camera;
    outra.olho[0] += 40.0;
    r.definir_camera_parada(false);
    quadro(&mut r, &outra, &o);
    assert_eq!(r.estado_da_indireta(), EstadoDaIndireta::EmMovimento);
    r.definir_camera_parada(true);
    quadro(&mut r, &outra, &o);
    let depois = r.estado_da_indireta();
    assert!(
        r.pede_novo_quadro() && r.amostras_indiretas() < 8,
        "travou: {depois:?}, {} amostras, pede_novo_quadro {}",
        r.amostras_indiretas(),
        r.pede_novo_quadro()
    );
    confere_estado_e_amostras(&r);
    // E chega ao teto outra vez, com o estado sempre igual às amostras (M3).
    let mut quadros = 0;
    while r.pede_novo_quadro() && quadros < 100 {
        quadro(&mut r, &outra, &o);
        confere_estado_e_amostras(&r);
        quadros += 1;
    }
    assert_eq!(
        r.estado_da_indireta(),
        EstadoDaIndireta::Completa { amostras: 8 }
    );
    assert_eq!(r.amostras_indiretas(), 8);
}

#[test]
fn depois_de_completar_o_teto_redimensionar_volta_a_acumular_com_a_imagem_certa() {
    // A1 (sonda S5): o mesmo ao redimensionar. E a imagem do tamanho novo tem de ser a de um
    // renderizador que sempre teve esse tamanho (os caches e o G-buffer foram refeitos: sem isso a
    // composição leria alvos vazios).
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 8);
    let (l2, a2) = (L * 4 / 5, A * 4 / 5);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    acumular_ate_o_teto(&mut r, &camera, &o);
    quadro_em(&mut r, &camera, &o, l2, a2);
    assert!(
        r.pede_novo_quadro() && r.amostras_indiretas() < 8,
        "travou depois de redimensionar: {:?}",
        r.estado_da_indireta()
    );
    confere_estado_e_amostras(&r);
    let redimensionada = acumular_ate_o_teto_em(&mut r, &camera, &o, l2, a2);
    assert_eq!(r.amostras_indiretas(), 8);
    let mut nova = renderizador(a, cornell_de_teste(), &camera);
    esperar_a_bvh(&mut nova, &camera, &o);
    let referencia = acumular_ate_o_teto_em(&mut nova, &camera, &o, l2, a2);
    confere_quase_iguais(
        "redimensionada contra renderizador novo do mesmo tamanho",
        &redimensionada,
        &referencia,
    );
}

#[test]
fn o_orcamento_do_quadro_cresce_no_maximo_o_dobro_e_respeita_os_30_ms() {
    // A2 (sonda S1): o custo por passada já vinha dividido pelo lote e o plano dividia de novo; as
    // passadas por quadro subiam de 1 a 64 (quadros de quase 1 s).
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 1024);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    r.definir_camera_parada(true);
    let mut antes = 0;
    let mut menor_ms = f64::MAX;
    let mut lotes = Vec::new();
    for _ in 0..24 {
        quadro(&mut r, &camera, &o);
        let agora = r.amostras_indiretas();
        lotes.push(agora - antes);
        antes = agora;
        if let Some(ms) = r.ultima_duracao_da_indireta_ms()
            && ms > 0.0
        {
            menor_ms = menor_ms.min(ms);
        }
        if agora >= 1024 {
            break;
        }
    }
    eprintln!("passadas por quadro: {lotes:?}; menor custo medido por passada {menor_ms:.2} ms");
    assert_eq!(lotes[0], 1, "o quadro que reinicia soma 1 amostra");
    for par in lotes.windows(2) {
        assert!(
            par[1] <= (2 * par[0]).max(1),
            "mais que o dobro do lote anterior: {lotes:?}"
        );
    }
    // Nunca mais passadas que as que cabem em 30 ms pela MENOR medida da GPU (com 1 de folga).
    let cabem = (30.0 / menor_ms).floor().max(1.0) as u32 + 1;
    assert!(
        lotes.iter().all(|&n| n <= cabem.max(2)),
        "lotes {lotes:?} passam do que cabe em 30 ms ({menor_ms:.2} ms por passada)"
    );
}

#[test]
fn a_cena_velha_fica_viva_ate_a_bvh_trocar_e_a_cena_nova_aparece() {
    // A3 (sonda S2c): a identidade da cena era o endereço do `Arc`; solta a velha, a nova podia
    // nascer no mesmo endereço e a vista parada ficava com a cena velha. Agora o `Arc` fica
    // guardado (e se compara com `Arc::ptr_eq`): o endereço da velha não pode ser reaproveitado.
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 16);
    let velha = Arc::new(cornell_de_teste());
    let viva_so_na_bvh = Arc::downgrade(&velha);
    let mut r = Renderizador::novo(&a.dispositivo, &a.fila);
    r.definir_cena(velha, camera.alvo);
    esperar_a_bvh(&mut r, &camera, &o);
    let antes = acumular_ate_o_teto(&mut r, &camera, &o);
    // Duas trocas sem quadro no meio: a 1ª é o Cornell igual, a 2ª tem as paredes verdes.
    r.definir_cena(Arc::new(cornell_de_teste()), camera.alvo);
    r.definir_cena(
        Arc::new(cornell_com(APARENCIA_VERDE, APARENCIA_VERDE)),
        camera.alvo,
    );
    assert!(
        viva_so_na_bvh.upgrade().is_some(),
        "a cena da BVH foi solta antes de a BVH nova ser pedida: o endereço dela pode ser reusado"
    );
    esperar_a_bvh(&mut r, &camera, &o);
    let depois = acumular_ate_o_teto(&mut r, &camera, &o);
    assert!(
        viva_so_na_bvh.upgrade().is_none(),
        "a cena velha ficou guardada depois da BVH nova"
    );
    let mut nova = renderizador(a, cornell_com(APARENCIA_VERDE, APARENCIA_VERDE), &camera);
    esperar_a_bvh(&mut nova, &camera, &o);
    let referencia = acumular_ate_o_teto(&mut nova, &camera, &o);
    let (d_nova, d_velha) = (
        diferenca_media(&depois, &referencia),
        diferenca_media(&depois, &antes),
    );
    eprintln!("depois da troca: {d_nova:.3} da cena nova, {d_velha:.3} da velha");
    assert!(d_nova < 1.0, "a vista não mostra a cena nova: {d_nova}");
    assert!(d_velha > 5.0, "a vista ficou com a cena velha: {d_velha}");
}

#[test]
fn uma_vista_grande_demais_nao_deixa_a_indireta_indisponivel_para_sempre() {
    // A6 (sonda S7): o acumulador que não cabia no binding marcava a BVH como indisponível;
    // voltar a um tamanho que cabe não trazia a luz indireta de volta.
    let (_g, a) = precisa_de_compute!();
    let binding = a.dispositivo.limits().max_storage_buffer_binding_size;
    let lado = ((binding / 24) as f64).sqrt() as u32 + 16;
    if lado > 4096 {
        eprintln!(
            "AVISO: o binding de {} MiB é grande demais para o teste",
            binding >> 20
        );
        return;
    }
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 8);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    r.definir_camera_parada(true);
    quadro(&mut r, &camera, &o);
    let pequena = r.memoria_realista().expect("memória").indireta;
    assert!(matches!(
        r.estado_da_indireta(),
        EstadoDaIndireta::Acumulando { .. }
    ));
    quadro_em(&mut r, &camera, &o, lado, lado);
    assert!(
        matches!(r.estado_da_indireta(), EstadoDaIndireta::Indisponivel(_)),
        "{:?}",
        r.estado_da_indireta()
    );
    assert!(!r.pede_novo_quadro());
    // Os alvos (32 B/px) foram soltos: sobra só a BVH e as fontes.
    let grande = r.memoria_realista().expect("memória").indireta;
    assert!(
        grande < u64::from(lado) * u64::from(lado) * 32 && grande < pequena,
        "os alvos da vista que não coube ficaram alocados: {grande} bytes (pequena: {pequena})"
    );
    // De volta ao tamanho que cabe: acumula de novo, sem refazer a BVH.
    quadro(&mut r, &camera, &o);
    quadro(&mut r, &camera, &o);
    assert!(
        !matches!(r.estado_da_indireta(), EstadoDaIndireta::Indisponivel(_)),
        "a luz indireta não voltou: {:?}",
        r.estado_da_indireta()
    );
    assert!(r.amostras_indiretas() >= 1);
    acumular_ate_o_teto(&mut r, &camera, &o);
    assert_eq!(r.amostras_indiretas(), 8);
}

// ---------------------------------------------------------------------------------------------
// O que reinicia a acumulação: luzes e sol (R5, N7)
// ---------------------------------------------------------------------------------------------

/// As somas dos dois acumuladores são iguais (mesmas amostras, mesma ordem de soma).
fn acumuladores_iguais(nome: &str, x: &Renderizador, y: &Renderizador) {
    let (lx, ly) = (
        x.ler_acumulador_indireta().expect("acumulador x"),
        y.ler_acumulador_indireta().expect("acumulador y"),
    );
    assert_eq!(lx.amostras, ly.amostras, "{nome}: amostras");
    let soma = |v: &[f32]| v.iter().map(|c| f64::from(*c)).sum::<f64>();
    let (sx, sy) = (soma(&lx.indireta), soma(&ly.indireta));
    assert!(sx > 1.0, "{nome}: a imagem não tem luz ({sx})");
    let maior = lx
        .indireta
        .iter()
        .zip(&ly.indireta)
        .map(|(p, q)| (p - q).abs())
        .fold(0.0f32, f32::max);
    let maximo = lx.indireta.iter().copied().fold(0.0f32, f32::max);
    // O resultado de cada pixel só depende de (pixel, amostra): a mesma luz dá a mesma soma.
    assert!(
        (sx - sy).abs() <= 1e-5 * sx && maior <= 1e-4 * maximo,
        "{nome}: soma {sx} contra {sy}, maior diferença por canal {maior} (máximo {maximo})"
    );
}

#[test]
fn trocar_as_luzes_parado_reinicia_e_chega_ao_mesmo_que_um_renderizador_novo() {
    // R5: a chave do quadro tem as luzes (elas vão por textura, fora dos globais). N7: o
    // reinício reenvia as fontes (sol, céu e luzes) ao compute.
    let (_g, a) = precisa_de_compute!();
    let camera = camera_da_cozinha();
    let mut o = opcoes_da_cozinha_noite(qualidade());
    o.luz_indireta = true;
    o.amostras_indireta_maximas = 16;
    assert!(o.luzes.len() >= 2, "a cozinha à noite tem luzes de teste");
    let mut r = renderizador(a, cozinha_de_teste(), &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    acumular_ate_o_teto(&mut r, &camera, &o);
    assert_eq!(r.amostras_indiretas(), 16);
    o.luzes.pop();
    quadro(&mut r, &camera, &o);
    assert!(
        r.amostras_indiretas() < 16 && r.pede_novo_quadro(),
        "trocar as luzes não reiniciou: {} amostras, {:?}",
        r.amostras_indiretas(),
        r.estado_da_indireta()
    );
    acumular_ate_o_teto(&mut r, &camera, &o);
    let mut nova = renderizador(a, cozinha_de_teste(), &camera);
    esperar_a_bvh(&mut nova, &camera, &o);
    acumular_ate_o_teto(&mut nova, &camera, &o);
    acumuladores_iguais("luzes trocadas contra renderizador novo", &r, &nova);
}

#[test]
fn trocar_a_hora_do_sol_parado_reinicia_e_chega_ao_mesmo_que_um_renderizador_novo() {
    let (_g, a) = precisa_de_compute!();
    let camera = camera_da_cozinha();
    let mut o = opcoes_da_cozinha(10.0, qualidade());
    o.luz_indireta = true;
    o.amostras_indireta_maximas = 16;
    let mut r = renderizador(a, cozinha_de_teste(), &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    acumular_ate_o_teto(&mut r, &camera, &o);
    let manha = r.ler_acumulador_indireta().expect("acumulador");
    let mut tarde = opcoes_da_cozinha(15.0, qualidade());
    tarde.luz_indireta = true;
    tarde.amostras_indireta_maximas = 16;
    quadro(&mut r, &camera, &tarde);
    assert!(r.amostras_indiretas() < 16, "trocar a hora não reiniciou");
    acumular_ate_o_teto(&mut r, &camera, &tarde);
    let depois = r.ler_acumulador_indireta().expect("acumulador");
    assert_ne!(manha.indireta, depois.indireta, "a hora não mudou a luz");
    let mut nova = renderizador(a, cozinha_de_teste(), &camera);
    esperar_a_bvh(&mut nova, &camera, &tarde);
    acumular_ate_o_teto(&mut nova, &camera, &tarde);
    acumuladores_iguais("hora trocada contra renderizador novo", &r, &nova);
}

#[test]
fn mais_de_1024_luzes_dao_um_aviso_uma_vez() {
    // M4: só as 1024 mais intensas contam (na fase A e na luz indireta); a cena não pode calar.
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let mut o = opcoes_cornell(true, 4);
    let luz = o.luzes[0].clone();
    o.luzes = vec![luz; 1100];
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    acumular_ate_o_teto(&mut r, &camera, &o);
    let avisos: Vec<_> = r
        .avisos_realista()
        .into_iter()
        .filter(|m| m.contains("1100 luzes"))
        .collect();
    assert_eq!(avisos.len(), 1, "{:?}", r.avisos_realista());
    // Com poucas luzes não há aviso.
    let mut r2 = renderizador(a, cornell_de_teste(), &camera);
    let o2 = opcoes_cornell(true, 4);
    esperar_a_bvh(&mut r2, &camera, &o2);
    acumular_ate_o_teto(&mut r2, &camera, &o2);
    assert!(r2.avisos_realista().iter().all(|m| !m.contains("luzes;")));
}
