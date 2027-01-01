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
    cornell_com_cubo_de_vidro, cornell_com_cubo_emissivo, cornell_de_teste, cozinha_de_teste,
    opcoes_da_cozinha, opcoes_da_cozinha_noite, opcoes_da_sala_do_espelho, opcoes_do_cornell,
    sala_do_espelho,
};
use vista3d::exportacao::PedidoExportacao;
use vista3d::realista::indireta::acumulador::{Acumulador, acumular};
use vista3d::realista::indireta::{
    ContextoDoCaminho, FontesDeLuz, OpcoesBvh, OpcoesCaminho, montar,
};
use vista3d::realista::{
    Capacidades, EstadoDaIndireta, ModoCompatibilidade, OpcoesRealista, QualidadeRealista,
    ResolucaoDaIndireta,
};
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

/// Pula um teste que mede a **velocidade** da política de tempo (orçamento do quadro, faixas,
/// consulta de tempo, relógio da mistura) quando a placa é o WARP, a placa simulada na CPU do DX12
/// (a do runner do Windows no CI): lá uma passada leva cerca de 12 s, e as premissas desses testes
/// (uma placa de verdade, em milissegundos) não valem. Os testes de resultado (imagem, memória,
/// travessia) continuam rodando no WARP. No Linux o lavapipe roda todos.
macro_rules! pula_na_placa_simulada_do_windows {
    ($a:expr) => {{
        let info = $a.adaptador.get_info();
        if info.backend == wgpu_::Backend::Dx12 && info.device_type == wgpu_::DeviceType::Cpu {
            eprintln!(
                "pulado: mede a velocidade da política de tempo, e a placa é a simulada na CPU ({})",
                info.name
            );
            return;
        }
    }};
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

/// Desenha até a BVH sair e os pipelines compilarem (as duas coisas são em threads à parte).
fn esperar_a_bvh(r: &mut Renderizador, camera: &CameraVista, o: &OpcoesRealista) {
    let limite = Instant::now() + Duration::from_secs(120);
    loop {
        quadro(r, camera, o);
        match r.estado_da_indireta() {
            EstadoDaIndireta::MontandoBvh | EstadoDaIndireta::CompilandoPipelines => {}
            EstadoDaIndireta::Indisponivel(m) => panic!("luz indireta indisponível: {m}"),
            // Em movimento a vista é a fase A: só vale depois de os pipelines saírem.
            _ if r.pipelines_da_indireta_prontos() => return,
            _ => {}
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

/// O reinício da luz indireta (caches A e B, G-buffer) leva uma etapa por quadro (P7): três quadros
/// sem amostra, com a imagem da fase A, antes de o primeiro somar.
const QUADROS_DO_REINICIO: usize = 3;

/// Faz os quadros do reinício (a câmera já parada) e confere que nenhum soma amostra.
fn fazer_o_reinicio(r: &mut Renderizador, camera: &CameraVista, o: &OpcoesRealista) {
    for i in 0..QUADROS_DO_REINICIO {
        quadro(r, camera, o);
        assert_eq!(
            r.amostras_indiretas(),
            0,
            "o quadro {i} do reinício somou amostra"
        );
        assert!(r.pede_novo_quadro(), "o reinício pede outro quadro");
    }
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

/// As duas resoluções da indireta: `Meia` é o padrão da vista, e os testes de ponta a ponta de
/// espelho, vidro, redimensionar, reaproveitar a imagem composta e reiniciar rodam nas duas
/// (revisão do PR 55, I2: quase tudo ficava fixado em `Cheia`).
fn resolucoes() -> [ResolucaoDaIndireta; 2] {
    [ResolucaoDaIndireta::Cheia, ResolucaoDaIndireta::Meia]
}

fn opcoes_cornell(luz_indireta: bool, teto: u32) -> OpcoesRealista {
    opcoes_cornell_em(luz_indireta, teto, ResolucaoDaIndireta::Cheia)
}

fn opcoes_cornell_em(
    luz_indireta: bool,
    teto: u32,
    resolucao: ResolucaoDaIndireta,
) -> OpcoesRealista {
    let mut o = opcoes_do_cornell(qualidade());
    o.resolucao_da_indireta = resolucao;
    o.luz_indireta = luz_indireta;
    o.amostras_indireta_maximas = teto;
    o
}

/// O caminho de luz da CPU com os rebatimentos que a vista usa (a prévia: `rebatimentos_da_previa`).
fn caminho_da_vista(o: &OpcoesRealista) -> OpcoesCaminho {
    OpcoesCaminho {
        rebatimentos: o.rebatimentos_da_previa,
        ..OpcoesCaminho::default()
    }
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
    for p in img.dados.as_chunks::<4>().0 {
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
    // Passadas inteiras: numa placa lenta (o WARP do Windows) a política dividiria a passada em
    // faixas e um quadro não fecharia amostra; aqui o que se testa é reiniciar e continuar.
    r.forcar_as_faixas_da_indireta(Some(1));
    esperar_a_bvh(&mut r, &camera, &o);
    r.definir_camera_parada(true);
    fazer_o_reinicio(&mut r, &camera, &o);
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
    for res in resolucoes() {
        let camera = camera_da_sala_do_espelho();
        let teto = 16;
        let mut o = opcoes_da_sala_do_espelho(qualidade());
        o.resolucao_da_indireta = res;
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
}

#[test]
fn a_cozinha_parada_nao_escurece_nem_estoura_em_relacao_a_fase_a() {
    // P2 do B1: a luz indireta troca o ambiente da fase A (compensado por `intensidade_ceu`), e a
    // imagem parada tem de ficar numa faixa razoável do brilho da fase A. O número medido vai para
    // a especificação; aqui só a faixa (0,5 a 2) que um erro de unidade ou de exposição romperia.
    let (_g, a) = precisa_de_compute!();
    let camera = camera_da_cozinha();
    let mut o = opcoes_da_cozinha(10.0, qualidade());
    o.resolucao_da_indireta = ResolucaoDaIndireta::Cheia;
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
    let ctx = ContextoDoCaminho::novo(&bvh, &fontes, &camera, L, A, caminho_da_vista(&o))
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

#[test]
fn o_gbuffer_da_fase_a_grava_a_normal_geometrica_do_triangulo_virada_para_o_olho() {
    // B3b, M6: o terceiro alvo do G-buffer (octaedro `Rg16Float`, 4 bytes por pixel) tem a normal do
    // triângulo. O Cornell só tem paredes alinhadas aos eixos e sem relevo: a geométrica de cada
    // pixel com geometria é unitária, **alinhada a um eixo** e igual (a menos de f16) à de
    // sombreamento que a fase A grava. Sem o alvo (zeros) ou com a codificação errada, falha.
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 4);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    acumular_ate_o_teto(&mut r, &camera, &o);
    let c = r.ler_composicao_da_indireta().expect("composição");
    let n = (c.largura * c.altura) as usize;
    let (mut com_geometria, mut iguais) = (0usize, 0usize);
    let mut eixos = [0usize; 3];
    for px in 0..n {
        let gb = c.base_metalico[px];
        if gb[0] + gb[1] + gb[2] <= 0.0 {
            continue; // fundo (G-buffer limpo)
        }
        com_geometria += 1;
        let g = c.normal_geometrica[px];
        let s = c.normal_rugosidade[px];
        let comprimento = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt();
        assert!((comprimento - 1.0).abs() < 2e-3, "px {px}: {g:?}");
        let eixo = (0..3)
            .max_by(|&i, &j| g[i].abs().total_cmp(&g[j].abs()))
            .expect("3 eixos");
        assert!(
            g[eixo].abs() > 0.99,
            "px {px}: a parede não está alinhada: {g:?}"
        );
        eixos[eixo] += 1;
        if g[0] * s[0] + g[1] * s[1] + g[2] * s[2] > 0.99 {
            iguais += 1;
        }
    }
    assert!(
        com_geometria > n / 2,
        "pouca geometria: {com_geometria} de {n}"
    );
    assert_eq!(
        iguais, com_geometria,
        "a geométrica difere da de sombreamento sem relevo"
    );
    assert!(
        eixos.iter().filter(|&&e| e > 0).count() >= 2,
        "o Cornell tem paredes em mais de um eixo: {eixos:?}"
    );
}

/// B3b, item 7 (N3 da revisão do PR 42): uma placa de azulejo (textura com mapa de normais) vista de
/// cima. A normal de sombreamento que a fase A grava no G-buffer leva o relevo do veio; a geométrica
/// é o +z liso. O teste mede os dois: sem o `perturba_normal` no `fs_gbuffer` (a mutação N3) as duas
/// são iguais em todo pixel e o teste reprova.
#[test]
fn o_gbuffer_da_fase_a_leva_o_relevo_do_mapa_de_normais() {
    use modelo::{Id, PadraoMaterial, Transformacao};
    use vista3d::realista::texturas::TexturaCena;
    use vista3d::{Aparencia, MalhaMundo, ReferenciaObjeto};
    let (_g, a) = precisa_de_compute!();
    let mut cena = CenaVista::vazia();
    let mut ap = Aparencia::opaca("azulejo", [200, 200, 195], 0.55, 0.0);
    // Azulejo com rejunte largo e fundo (0,6 mm): a normal se inclina forte nas bordas dele.
    ap.textura_cor = Some(
        cena.adicionar_textura(TexturaCena::gerada(PadraoMaterial::Azulejo {
            cor_peca: [220, 218, 210],
            cor_rejunte: [150, 148, 140],
            peca_mm: [100.0, 100.0],
            rejunte_mm: 12.0,
            semente: 21,
        })),
    );
    let id = cena.adicionar_aparencia(ap);
    let malha = MalhaMundo::caixa_orientada(
        &Transformacao::translacao(-500.0, -500.0, 0.0),
        1000.0,
        1000.0,
        18.0,
        [128, 128, 128, 255],
    )
    .com_aparencia(id);
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "placa".into(),
        malha,
    );
    let camera = CameraVista {
        olho: [0.0, 1.0, 700.0],
        alvo: [0.0, 0.0, 0.0],
        cima: [0.0, 1.0, 0.0],
        projecao: vista3d::Projecao::Perspectiva {
            campo_de_visao: 30.0,
        },
        perto: 50.0,
        longe: 20_000.0,
    };
    let mut o = opcoes_do_cornell(qualidade());
    o.luz_indireta = true;
    o.amostras_indireta_maximas = 2;
    let mut r = renderizador(a, cena, &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    acumular_ate_o_teto(&mut r, &camera, &o);
    let c = r.ler_composicao_da_indireta().expect("composição");
    let n = (c.largura * c.altura) as usize;
    let (mut com_geometria, mut com_relevo) = (0usize, 0usize);
    let mut maior_desvio = 0.0f32;
    for px in 0..n {
        let gb = c.base_metalico[px];
        if gb[0] + gb[1] + gb[2] <= 0.0 {
            continue;
        }
        com_geometria += 1;
        let (s, g) = (c.normal_rugosidade[px], c.normal_geometrica[px]);
        let desvio = ((s[0] - g[0]).powi(2) + (s[1] - g[1]).powi(2) + (s[2] - g[2]).powi(2)).sqrt();
        maior_desvio = maior_desvio.max(desvio);
        // A geométrica é o +z do topo da placa; o relevo do veio a desvia a de sombreamento muito
        // além do erro de f16 (5e-4) e do octaedro.
        assert!(g[2] > 0.99, "px {px}: {g:?}");
        if desvio > 0.01 {
            com_relevo += 1;
        }
    }
    eprintln!(
        "placa de azulejo: {com_geometria} pixels, {com_relevo} com relevo (maior desvio {maior_desvio:.4})"
    );
    assert!(
        com_geometria > n / 2,
        "pouca geometria: {com_geometria} de {n}"
    );
    assert!(
        com_relevo * 4 > com_geometria,
        "o G-buffer não leva o relevo: {com_relevo} de {com_geometria} pixels com a normal inclinada"
    );
}

/// Revisão do PR 67 (M1, a parte que o G-buffer real permite): a normal geométrica de um prisma de
/// 8 lados (faces **inclinadas** em relação aos eixos, o octaedro com `x` e `y` diferentes de 0) é a
/// do triângulo: cada pixel com geometria tem a geométrica igual (a menos de f16) a uma das nove
/// normais do prisma, e a de sombreamento (sem relevo) igual à geométrica. A vista vê o topo e várias
/// faces laterais. **Limite conhecido**: o formato de vértice do Realista só tem a normal da **face**
/// (sombreado por face, `montagem::Vertice`), então a normal interpolada **é** a geométrica e a
/// mutação W19 (`var ng = n` no `fs_gbuffer`) é equivalente hoje; este teste vale para quando houver
/// normais suavizadas (ver "Correções da revisão do PR 67" na especificação).
#[test]
fn o_gbuffer_da_fase_a_grava_a_normal_do_triangulo_nas_faces_inclinadas_de_um_prisma() {
    use modelo::Id;
    use vista3d::{Aparencia, MalhaMundo, ReferenciaObjeto};
    let (_g, a) = precisa_de_compute!();
    let mut cena = CenaVista::vazia();
    let id = cena.adicionar_aparencia(Aparencia::opaca("prisma", [200, 200, 200], 0.6, 0.0));
    let (lados, raio, altura) = (8usize, 300.0f64, 600.0f64);
    let vert = |k: usize, z: f64| {
        let a = std::f64::consts::TAU * k as f64 / lados as f64;
        [raio * a.cos(), raio * a.sin(), z]
    };
    let mut sopa = Vec::new();
    let mut esperadas = vec![[0.0f32, 0.0, 1.0]];
    for k in 0..lados {
        let (a, b) = (vert(k, 0.0), vert(k + 1, 0.0));
        let (c, d) = (vert(k + 1, altura), vert(k, altura));
        sopa.push(([a, b, c], [255; 4], id));
        sopa.push(([a, c, d], [255; 4], id));
        sopa.push(([[0.0, 0.0, altura], d, c], [255; 4], id));
        let meio = std::f64::consts::TAU * (k as f64 + 0.5) / lados as f64;
        esperadas.push([meio.cos() as f32, meio.sin() as f32, 0.0]);
    }
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "prisma".into(),
        MalhaMundo::de_sopa_com_aparencia(sopa),
    );
    let camera = CameraVista {
        olho: [900.0, 450.0, 900.0],
        alvo: [0.0, 0.0, 250.0],
        cima: [0.0, 0.0, 1.0],
        projecao: vista3d::Projecao::Perspectiva {
            campo_de_visao: 50.0,
        },
        perto: 50.0,
        longe: 20_000.0,
    };
    let mut o = opcoes_do_cornell(qualidade());
    o.luz_indireta = true;
    o.amostras_indireta_maximas = 2;
    let mut r = renderizador(a, cena, &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    acumular_ate_o_teto(&mut r, &camera, &o);
    let c = r.ler_composicao_da_indireta().expect("composição");
    let n = (c.largura * c.altura) as usize;
    let mut vistas = vec![0usize; esperadas.len()];
    let (mut com_geometria, mut fora) = (0usize, 0usize);
    for px in 0..n {
        let gb = c.base_metalico[px];
        if gb[0] + gb[1] + gb[2] <= 0.0 {
            continue;
        }
        com_geometria += 1;
        let (g, s) = (c.normal_geometrica[px], c.normal_rugosidade[px]);
        let melhor = esperadas
            .iter()
            .enumerate()
            .map(|(i, e)| (i, g[0] * e[0] + g[1] * e[1] + g[2] * e[2]))
            .max_by(|x, y| x.1.total_cmp(&y.1))
            .expect("nove normais");
        if melhor.1 < 0.999 {
            fora += 1;
            continue;
        }
        vistas[melhor.0] += 1;
        assert!(
            g[0] * s[0] + g[1] * s[1] + g[2] * s[2] > 0.99,
            "px {px}: a de sombreamento {s:?} difere da geométrica {g:?} sem relevo"
        );
    }
    eprintln!("prisma: {com_geometria} pixels, {fora} fora das nove normais, por face {vistas:?}");
    assert!(com_geometria > n / 10, "pouca geometria: {com_geometria}");
    assert_eq!(fora, 0, "pixels com geométrica que não é a de uma face");
    assert!(vistas[0] > 20, "o topo some: {vistas:?}");
    assert!(
        vistas[1..].iter().filter(|&&v| v > 20).count() >= 3,
        "o prisma mostra pelo menos 3 faces laterais: {vistas:?}"
    );
}

/// B3b, item 7 (N5): um segundo espelho que o quadro não reflete (a navegação reflete só o maior) é
/// "metal liso" no G-buffer: metálico 1 e rugosidade no máximo 0,08, mesmo com o material dielétrico
/// de rugosidade 0,5. O espelho planar do quadro sai com metálico -1. Sem o ramo `reflexo > 0.5` no
/// `fs_gbuffer` (a mutação N5) o G-buffer não tem pixel de metal e o teste reprova.
#[test]
fn o_gbuffer_da_fase_a_marca_o_espelho_nao_planar_como_metal_liso() {
    use modelo::{Id, Transformacao};
    use vista3d::{Aparencia, MalhaMundo, ReferenciaObjeto};
    let (_g, a) = precisa_de_compute!();
    let mut cena = vista3d::exemplos::sala_do_espelho();
    // Um espelho menor na parede esquerda (x = 0), dielétrico e de rugosidade 0,5 no material.
    let mut esp = Aparencia::opaca("Espelho menor", [236, 238, 240], 0.5, 0.0);
    esp.reflexo = 1.0;
    let id = cena.adicionar_aparencia(esp);
    let malha = MalhaMundo::caixa_orientada(
        &Transformacao::translacao(0.0, 1900.0, 700.0),
        20.0,
        650.0,
        1000.0,
        [236, 238, 240, 255],
    )
    .com_aparencia(id);
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "espelho menor".into(),
        malha,
    );
    let camera = camera_da_sala_do_espelho();
    let mut o = opcoes_da_sala_do_espelho(qualidade());
    o.luz_indireta = true;
    o.amostras_indireta_maximas = 2;
    let mut r = renderizador(a, cena, &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    acumular_ate_o_teto(&mut r, &camera, &o);
    let c = r.ler_composicao_da_indireta().expect("composição");
    let n = (c.largura * c.altura) as usize;
    let (mut planares, mut lisos) = (0usize, 0usize);
    for px in 0..n {
        let (gb, nr) = (c.base_metalico[px], c.normal_rugosidade[px]);
        if gb[3] < -0.5 {
            planares += 1;
        } else if gb[3] > 0.99 {
            // O metal liso: a rugosidade do espelho (<= 0,08, e o mínimo de 0,045 da fase A).
            assert!(nr[3] <= 0.0805, "px {px}: rugosidade {} num espelho", nr[3]);
            lisos += 1;
        }
    }
    eprintln!("sala do espelho: {planares} pixels de espelho planar, {lisos} de metal liso");
    assert!(
        planares > 100,
        "o espelho planar sumiu do G-buffer: {planares}"
    );
    assert!(
        lisos > 50,
        "o espelho não planar não é metal liso: {lisos} pixels"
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
    // O laço espera pelo relógio, não por um número de quadros: a mistura dura 300 ms de relógio,
    // e em placa rápida 100 quadros acabam antes disso.
    let limite = Instant::now() + Duration::from_secs(120);
    while r.pede_novo_quadro() {
        quadro(&mut r, &outra, &o);
        confere_estado_e_amostras(&r);
        assert!(
            Instant::now() < limite,
            "não terminou em 120 s: {:?}",
            r.estado_da_indireta()
        );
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
    for res in resolucoes() {
        let camera = camera_do_cornell();
        let o = opcoes_cornell_em(true, 8, res);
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
    fazer_o_reinicio(&mut r, &camera, &o);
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
    assert_eq!(
        lotes[0], 1,
        "o primeiro quadro depois do reinício soma 1 amostra"
    );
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
    // De volta ao tamanho que cabe: reinicia (3 quadros) e acumula de novo, sem refazer a BVH.
    for _ in 0..=QUADROS_DO_REINICIO {
        quadro(&mut r, &camera, &o);
    }
    assert!(
        !matches!(r.estado_da_indireta(), EstadoDaIndireta::Indisponivel(_)),
        "a luz indireta não voltou: {:?}",
        r.estado_da_indireta()
    );
    assert!(r.amostras_indiretas() >= 1);
    acumular_ate_o_teto(&mut r, &camera, &o);
    assert_eq!(r.amostras_indiretas(), 8);
}

#[test]
fn redesenhar_sem_mudar_nada_depois_de_completar_continua_completa() {
    // N7 (sonda P4, mutação A1a): sem a segunda decisão, depois de completar um redesenho sem
    // mudança (clicar para selecionar) deixava `Acumulando { 0/8 }` e pedia quadro sem parar.
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 8);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    acumular_ate_o_teto(&mut r, &camera, &o);
    for i in 0..2 {
        quadro(&mut r, &camera, &o);
        assert_eq!(
            r.estado_da_indireta(),
            EstadoDaIndireta::Completa { amostras: 8 },
            "redesenho {i}"
        );
        assert!(!r.pede_novo_quadro(), "redesenho {i} pede quadro");
        assert_eq!(r.amostras_indiretas(), 8);
    }
}

#[test]
fn voltar_do_tamanho_grande_demais_da_a_imagem_de_um_renderizador_novo() {
    // N7 (sonda P5, mutação N2b): pequena, grande demais e pequena de novo: os alvos voltam novos
    // (caches e G-buffer em branco) e só o zerar da chave os redesenha. Compara a imagem, não só o
    // estado.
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
    let (l, h) = (48, 32);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    acumular_ate_o_teto_em(&mut r, &camera, &o, l, h);
    quadro_em(&mut r, &camera, &o, lado, lado);
    assert!(matches!(
        r.estado_da_indireta(),
        EstadoDaIndireta::Indisponivel(_)
    ));
    let volta = acumular_ate_o_teto_em(&mut r, &camera, &o, l, h);
    let mut nova = renderizador(a, cornell_de_teste(), &camera);
    esperar_a_bvh(&mut nova, &camera, &o);
    let referencia = acumular_ate_o_teto_em(&mut nova, &camera, &o, l, h);
    confere_quase_iguais(
        "de volta ao tamanho pequeno contra renderizador novo",
        &volta,
        &referencia,
    );
}

#[test]
fn no_modo_de_compatibilidade_a_cena_velha_nao_fica_retida() {
    // N2 (sonda P2): com a compatibilidade ligada `tratar_bvh` não roda e o `Arc` da cena da BVH
    // segurava a cena velha (e a BVH, as fontes e os alvos) enquanto a pessoa editava.
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let mut o = opcoes_cornell(true, 8);
    let velha = Arc::new(cornell_de_teste());
    let fraca = Arc::downgrade(&velha);
    let mut r = Renderizador::novo(&a.dispositivo, &a.fila);
    r.definir_cena(velha, camera.alvo);
    esperar_a_bvh(&mut r, &camera, &o);
    r.definir_camera_parada(true);
    quadro(&mut r, &camera, &o);
    assert!(r.memoria_realista().expect("memória").indireta > 0);
    o.compatibilidade = ModoCompatibilidade::Compativel;
    for _ in 0..3 {
        r.definir_cena(Arc::new(cornell_de_teste()), camera.alvo);
        quadro(&mut r, &camera, &o);
    }
    assert!(matches!(
        r.estado_da_indireta(),
        EstadoDaIndireta::Indisponivel(_)
    ));
    assert!(
        fraca.upgrade().is_none(),
        "a cena velha continua viva no modo de compatibilidade"
    );
    assert_eq!(
        r.memoria_realista().expect("memória").indireta,
        0,
        "a BVH, as fontes e os alvos continuam na placa"
    );
    // Desligar a compatibilidade traz a luz indireta de volta (a BVH é refeita).
    o.compatibilidade = ModoCompatibilidade::Automatico;
    esperar_a_bvh(&mut r, &camera, &o);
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
    for res in resolucoes() {
        let camera = camera_da_cozinha();
        let mut o = opcoes_da_cozinha_noite(qualidade());
        o.resolucao_da_indireta = res;
        o.luz_indireta = true;
        o.amostras_indireta_maximas = 16;
        assert!(o.luzes.len() >= 2, "a cozinha à noite tem luzes de teste");
        let mut r = renderizador(a, cozinha_de_teste(), &camera);
        esperar_a_bvh(&mut r, &camera, &o);
        acumular_ate_o_teto(&mut r, &camera, &o);
        assert_eq!(r.amostras_indiretas(), 16);
        // Primeiro uma troca que NÃO muda a quantidade de luzes (a temperatura de cor de uma delas):
        // nada nos globais da fase A a denuncia, só a chave do quadro (R5); depois, uma luz a menos.
        type Edicao = (&'static str, fn(&mut OpcoesRealista));
        let edicoes: [Edicao; 2] = [
            ("temperatura de uma luz", |o| {
                o.luzes[0].temperatura_k = 2200.0
            }),
            ("uma luz a menos", |o| {
                o.luzes.pop();
            }),
        ];
        for (nome, editar) in edicoes {
            editar(&mut o);
            quadro(&mut r, &camera, &o);
            assert!(
                r.amostras_indiretas() < 16 && r.pede_novo_quadro(),
                "{nome}: não reiniciou: {} amostras, {:?}",
                r.amostras_indiretas(),
                r.estado_da_indireta()
            );
            acumular_ate_o_teto(&mut r, &camera, &o);
            let mut nova = renderizador(a, cozinha_de_teste(), &camera);
            esperar_a_bvh(&mut nova, &camera, &o);
            acumular_ate_o_teto(&mut nova, &camera, &o);
            acumuladores_iguais(&format!("{nome}: contra renderizador novo"), &r, &nova);
        }
    }
}

#[test]
fn trocar_a_hora_do_sol_parado_reinicia_e_chega_ao_mesmo_que_um_renderizador_novo() {
    let (_g, a) = precisa_de_compute!();
    for res in resolucoes() {
        let camera = camera_da_cozinha();
        let mut o = opcoes_da_cozinha(10.0, qualidade());
        o.resolucao_da_indireta = res;
        o.luz_indireta = true;
        o.amostras_indireta_maximas = 16;
        let mut r = renderizador(a, cozinha_de_teste(), &camera);
        esperar_a_bvh(&mut r, &camera, &o);
        acumular_ate_o_teto(&mut r, &camera, &o);
        let manha = r.ler_acumulador_indireta().expect("acumulador");
        let mut tarde = opcoes_da_cozinha(15.0, qualidade());
        tarde.resolucao_da_indireta = res;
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

// ---------------------------------------------------------------------------------------------
// A composição, pixel a pixel (A7: C2, C3, C6)
// ---------------------------------------------------------------------------------------------

/// Confere a composição do último quadro contra uma referência montada na CPU com os mesmos
/// canais: `mistura(A, B + exposição · (ceu_visivel + indireta) · albedo, peso)`, lendo os caches A
/// e B, o albedo do G-buffer e o acumulador. A exposição e o peso vêm **das opções e das amostras**
/// (não do que o renderizador diz ter usado, que só é conferido contra eles). Devolve quantos
/// pixels mudam de verdade por causa de cada termo, para o teste provar que cada um pesa.
struct SensibilidadeDaComposicao {
    conferidos: usize,
    total: usize,
    com_ceu: usize,
    com_albedo: usize,
    com_mistura: usize,
}

fn confere_a_composicao(r: &Renderizador, o: &OpcoesRealista) -> SensibilidadeDaComposicao {
    let c = r.ler_composicao_da_indireta().expect("composição");
    let acc = r.ler_acumulador_indireta().expect("acumulador");
    assert_eq!((c.largura, c.altura), (acc.largura, acc.altura));
    assert_eq!(c.amostras, acc.amostras);
    // O peso vem das amostras do acumulador e do tempo que a vista diz ter usado (M2).
    let peso =
        vista3d::realista::indireta::orcamento::peso_da_mistura(acc.amostras, c.ms_da_mistura);
    let exposicao = vista3d::realista::tom::fator_de_exposicao(o.exposicao_ev);
    assert!(
        (c.peso - peso).abs() < 1e-6,
        "peso {} contra {peso}",
        c.peso
    );
    assert!(
        (c.exposicao - exposicao).abs() <= 1e-6 * exposicao,
        "exposição {} contra {exposicao}",
        c.exposicao
    );
    let k = 1.0 / acc.amostras as f32;
    let (mut conferidos, mut diferentes) = (0usize, 0usize);
    let (mut com_ceu, mut com_albedo, mut com_mistura) = (0usize, 0usize, 0usize);
    let n = (c.largura * c.altura) as usize;
    for px in 0..n {
        let gb = c.base_metalico[px];
        // Céu e vazio (G-buffer limpo) e espelho planar ficam com a fase A.
        if gb[3] < -0.5 || gb[0] + gb[1] + gb[2] <= 0.0 {
            continue;
        }
        let (a, b, h) = (c.cache_a[px], c.cache_b[px], c.hdr[px]);
        let canal = |i: usize| -> (f32, f32) {
            let ind = acc.indireta[3 * px + i] * k;
            let ceu = acc.ceu_visivel[3 * px + i] * k;
            let albedo = gb[i].max(1e-3);
            let termo = ((ind + ceu) * albedo * exposicao).min(1000.0);
            let composto = b[i] + termo;
            (a[i] + (composto - a[i]) * peso, termo)
        };
        let mut ok = true;
        for (i, &valor) in h.iter().enumerate().take(3) {
            let (esperado, _) = canal(i);
            if (valor - esperado).abs() > 0.004 * esperado.abs() + 2e-3 {
                ok = false;
            }
        }
        conferidos += 1;
        if !ok {
            diferentes += 1;
        }
        // Quanto cada termo pesa neste pixel (para o teste não passar com um termo irrelevante).
        let (cheio, _) = canal(0);
        let sem_ceu = {
            let ind = acc.indireta[3 * px] * k;
            let albedo = gb[0].max(1e-3);
            let composto = b[0] + ((ind) * albedo * exposicao).min(1000.0);
            a[0] + (composto - a[0]) * peso
        };
        let sem_albedo = {
            let ind = acc.indireta[3 * px] * k;
            let ceu = acc.ceu_visivel[3 * px] * k;
            let composto = b[0] + ((ind + ceu) * exposicao).min(1000.0);
            a[0] + (composto - a[0]) * peso
        };
        let sem_mistura = {
            let ind = acc.indireta[3 * px] * k;
            let ceu = acc.ceu_visivel[3 * px] * k;
            b[0] + (((ind + ceu) * gb[0].max(1e-3)) * exposicao).min(1000.0)
        };
        let pesa = |outro: f32| (outro - cheio).abs() > 0.02 * cheio.abs() + 4e-3;
        com_ceu += usize::from(pesa(sem_ceu));
        com_albedo += usize::from(pesa(sem_albedo));
        com_mistura += usize::from(pesa(sem_mistura));
    }
    // Vidro (o forno da cozinha) é desenhado por cima e muda o HDR depois da composição: uma
    // folga de 1,5 % dos pixels conferidos; um termo faltando muda a imagem toda.
    assert!(
        conferidos > n / 2,
        "só {conferidos} de {n} pixels conferidos"
    );
    assert!(
        diferentes * 1000 <= conferidos * 15,
        "{diferentes} de {conferidos} pixels não batem com a composição esperada \
         (peso {peso}, exposição {exposicao})"
    );
    SensibilidadeDaComposicao {
        conferidos,
        total: n,
        com_ceu,
        com_albedo,
        com_mistura,
    }
}

#[test]
fn a_composicao_confere_pixel_a_pixel_com_a_referencia_da_cpu() {
    // C2 (albedo), C3 (mistura no tempo) e C6 (céu visível): uma faixa de brilho não vê um canal
    // inteiro faltando; a referência por pixel, sim. A cozinha tem a janela (céu visível) e
    // albedos bem diferentes de 1.
    let (_g, a) = precisa_de_compute!();
    let camera = camera_da_cozinha();
    let mut o = opcoes_da_cozinha(10.0, qualidade());
    o.resolucao_da_indireta = ResolucaoDaIndireta::Cheia;
    o.luz_indireta = true;
    o.amostras_indireta_maximas = 16;
    let mut sem_vidro = cozinha_de_teste();
    for ap in &mut sem_vidro.aparencias {
        ap.transparencia = 0.0;
    }
    let mut r = renderizador(a, sem_vidro, &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    r.definir_camera_parada(true);
    // O tempo da mistura fica fora da conta (muito tempo já passou): o peso é o das amostras.
    r.fixar_o_tempo_da_mistura_da_indireta(Some(1.0e6));
    // O primeiro quadro depois do reinício soma 1 amostra: peso 1/8 (mistura com a fase A).
    fazer_o_reinicio(&mut r, &camera, &o);
    quadro(&mut r, &camera, &o);
    assert_eq!(r.amostras_indiretas(), 1);
    let s1 = confere_a_composicao(&r, &o);
    // O teto: peso 1.
    acumular_ate_o_teto(&mut r, &camera, &o);
    assert_eq!(r.amostras_indiretas(), 16);
    let s16 = confere_a_composicao(&r, &o);
    eprintln!(
        "composição: {} de {} pixels conferidos; pesam o céu {} / o albedo {} / a mistura {} (1 amostra: {} / {} / {})",
        s16.conferidos,
        s16.total,
        s16.com_ceu,
        s16.com_albedo,
        s16.com_mistura,
        s1.com_ceu,
        s1.com_albedo,
        s1.com_mistura
    );
    // Cada termo pesa em boa parte da imagem: sem isso, o teste passaria com ele faltando.
    let pesa = |n: usize| n * 10 >= s16.conferidos;
    assert!(
        pesa(s16.com_ceu),
        "o céu visível pesa em {} pixels",
        s16.com_ceu
    );
    assert!(
        pesa(s16.com_albedo),
        "o albedo pesa em {} pixels",
        s16.com_albedo
    );
    // A mistura só existe com menos de 8 amostras.
    assert!(
        s1.com_mistura * 10 >= s1.conferidos,
        "a mistura no tempo pesa em {} pixels",
        s1.com_mistura
    );
    assert_eq!(
        s16.com_mistura, 0,
        "com 16 amostras o peso é 1: sem mistura"
    );
}

#[test]
fn o_vidro_e_redesenhado_por_cima_da_imagem_composta() {
    // N1: a composição sai antes do vidro, que é desenhado depois (como na fase A). Sem esse passe
    // um cubo de vidro some da imagem parada: o fundo aparece sem a cor e o reflexo dele.
    let (_g, a) = precisa_de_compute!();
    for res in resolucoes() {
        let camera = camera_do_cornell();
        let o = opcoes_cornell_em(true, 16, res);
        let com_vidro = cornell_com_cubo_de_vidro();
        let mut sem_cubo = com_vidro.clone();
        sem_cubo.objetos.retain(|obj| obj.nome != "Cubo");
        // A fase A (em movimento) das duas cenas: onde o vidro muda a imagem.
        let em_movimento = |cena: CenaVista| {
            let mut r = renderizador(a, cena, &camera);
            esperar_a_bvh(&mut r, &camera, &o);
            r.definir_camera_parada(false);
            quadro(&mut r, &camera, &o)
        };
        let a_vidro = em_movimento(com_vidro.clone());
        let a_sem = em_movimento(sem_cubo.clone());
        let parada_de = |cena: CenaVista| {
            let mut r = renderizador(a, cena, &camera);
            esperar_a_bvh(&mut r, &camera, &o);
            acumular_ate_o_teto(&mut r, &camera, &o)
        };
        let parada = parada_de(com_vidro.clone());
        let parada_sem = parada_de(sem_cubo);
        // Onde o vidro aparece na fase A, o quanto a imagem é azulada, (B - R) / (R + G + B): o vidro
        // é azul-claro e tinge o que está atrás; sem o passe do vidro a imagem parada fica sem a cor.
        let mascara: Vec<bool> = a_vidro
            .dados
            .as_chunks::<4>()
            .0
            .iter()
            .zip(a_sem.dados.as_chunks::<4>().0.iter())
            .map(|(pv, ps)| (0..3).any(|i| pv[i].abs_diff(ps[i]) > 12))
            .collect();
        let n = mascara.iter().filter(|m| **m).count();
        assert!(n > 200, "o vidro aparece em só {n} pixels");
        let azulado = |img: &ImagemCor| {
            let (mut soma, mut k) = (0.0f64, 0usize);
            for (p, m) in img.dados.as_chunks::<4>().0.iter().zip(&mascara) {
                if *m {
                    let (r, g, b) = (f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
                    soma += (b - r) / (r + g + b + 1.0);
                    k += 1;
                }
            }
            soma / k as f64
        };
        let (fase_a, com, sem) = (azulado(&a_vidro), azulado(&parada), azulado(&parada_sem));
        eprintln!(
            "vidro em {n} pixels; azulado: fase A com vidro {fase_a:.3}, parada com vidro {com:.3}, parada sem o cubo {sem:.3}"
        );
        assert!(
            com - sem > 0.5 * (fase_a - azulado(&a_sem)),
            "o vidro sumiu da imagem parada: azulado {com:.3} com o cubo de vidro contra {sem:.3} sem o cubo"
        );
    }
}

#[test]
fn o_gbuffer_com_a_origem_da_vista_longe_da_origem_da_bvh_confere_com_a_cpu() {
    // W24, W25: o ponto do G-buffer vem da profundidade e da origem da VISTA; a BVH tem a origem
    // dela (`desloc` = a diferença). Com a origem da vista no centro da cena o `desloc` é quase
    // nulo e esquecê-lo passa; aqui a origem fica a metros de distância. A indireta demodulada da
    // GPU vezes o albedo do G-buffer tem de bater, bloco a bloco, com a da CPU (raio da câmera na
    // BVH, sem demodular).
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    const N: u32 = 64;
    let o = opcoes_cornell(true, N);
    let longe = [
        camera.alvo[0] + 3500.0,
        camera.alvo[1] - 2500.0,
        camera.alvo[2] + 1800.0,
    ];
    let mut r = Renderizador::novo(&a.dispositivo, &a.fila);
    r.definir_cena(Arc::new(cornell_de_teste()), longe);
    esperar_a_bvh(&mut r, &camera, &o);
    acumular_ate_o_teto(&mut r, &camera, &o);
    let gpu = r.ler_acumulador_indireta().expect("acumulador");
    let composicao = r.ler_composicao_da_indireta().expect("composição");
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
    // A origem da BVH não é a da vista: o `desloc` do compute é grande.
    let desloc = [
        longe[0] - bvh.origem[0],
        longe[1] - bvh.origem[1],
        longe[2] - bvh.origem[2],
    ];
    assert!(
        desloc.iter().map(|d| d * d).sum::<f64>().sqrt() > 2000.0,
        "a origem da vista está perto da origem da BVH: {desloc:?}"
    );
    let fontes = FontesDeLuz::de_opcoes(&o, bvh.origem, 512);
    let ctx = ContextoDoCaminho::novo(&bvh, &fontes, &camera, L, A, caminho_da_vista(&o))
        .expect("câmera");
    let mut acc = Acumulador::novo(L, A, false);
    acumular(&ctx, &mut acc, N, 0, &|| false);
    let cpu = acc.imagem_indireta();

    let lado = 8;
    let (mut blocos, mut bons) = (0usize, 0usize);
    let (mut soma_gpu, mut soma_cpu) = (0.0f64, 0.0f64);
    let mut pior = 0.0f64;
    for by in (A / 6 / lado)..(5 * A / 6 / lado) {
        for bx in (L / 6 / lado)..(5 * L / 6 / lado) {
            let (mut g, mut c) = (0.0f64, 0.0f64);
            for y in by * lado..(by + 1) * lado {
                for x in bx * lado..(bx + 1) * lado {
                    let i = (y * L + x) as usize;
                    let albedo = composicao.base_metalico[i];
                    for k in 0..3 {
                        g += f64::from(m[3 * i + k] * albedo[k].max(1e-3));
                        c += f64::from(cpu[i][k]);
                    }
                }
            }
            blocos += 1;
            soma_gpu += g;
            soma_cpu += c;
            let rel = (g - c).abs() / c.abs().max(1e-3);
            pior = pior.max(rel);
            if rel < 0.10 {
                bons += 1;
            }
        }
    }
    let media = (soma_gpu - soma_cpu).abs() / soma_cpu;
    eprintln!(
        "G-buffer com origem longe: {bons} de {blocos} blocos a menos de 10 %, pior {pior:.3}, média da região {media:.4}"
    );
    assert!(soma_cpu > 1.0, "a CPU não tem luz nessa região");
    assert!(media < 0.03, "a média da região difere {media:.4}");
    assert!(
        bons * 100 >= blocos * 90,
        "só {bons} de {blocos} blocos a menos de 10 % (pior {pior:.3})"
    );
}

// ---------------------------------------------------------------------------------------------
// B3a: o orçamento medido de verdade (N1) e a mistura no tempo (M2)
// ---------------------------------------------------------------------------------------------

use vista3d::realista::OrigemDaMedida;

/// Desenha `quadros` quadros parados e devolve as amostras somadas em cada um e o diagnóstico
/// depois de cada um.
fn quadros_parados(
    r: &mut Renderizador,
    camera: &CameraVista,
    o: &OpcoesRealista,
    quadros: usize,
) -> (Vec<u32>, Vec<vista3d::realista::DiagnosticoDaIndireta>) {
    r.definir_camera_parada(true);
    // Uma segunda chamada continua a acumulação da primeira: só a que começa do zero reinicia.
    if r.amostras_indiretas() == 0 {
        fazer_o_reinicio(r, camera, o);
    }
    let (mut lotes, mut diagnosticos) = (Vec::new(), Vec::new());
    let mut antes = 0;
    for _ in 0..quadros {
        quadro(r, camera, o);
        let agora = r.amostras_indiretas();
        lotes.push(agora.saturating_sub(antes));
        antes = agora;
        diagnosticos.push(r.diagnostico_da_indireta());
        if !r.pede_novo_quadro() {
            break;
        }
    }
    (lotes, diagnosticos)
}

#[test]
fn a_vista_mede_pelo_timestamp_quando_o_dispositivo_o_tem_e_diz_de_onde_veio_a_medida() {
    let (_g, a) = precisa_de_compute!();
    pula_na_placa_simulada_do_windows!(a);
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 1024);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    let (lotes, diag) = quadros_parados(&mut r, &camera, &o, 40);
    if !r.mede_a_indireta_por_timestamp() {
        eprintln!("AVISO: este adaptador não tem TIMESTAMP_QUERY; teste ignorado");
        return;
    }
    eprintln!("lotes {lotes:?}");
    // O quadro que reinicia não tem medida (e soma 1); depois de a primeira medida chegar (1 a 2
    // quadros), a origem é o timestamp e o custo é o da GPU.
    assert_eq!(diag[0].origem, OrigemDaMedida::Nenhuma);
    let medido = diag
        .iter()
        .find(|d| d.origem == OrigemDaMedida::Timestamp)
        .expect("a medida de timestamp chegou");
    let ms = medido.ms_por_passada.expect("ms por passada");
    assert!(ms > 0.0 && ms < 5_000.0, "{ms}");
    assert!(medido.passadas_no_quadro >= 1);
    // Em cada quadro medido por timestamp o lote é exatamente o que cabe nos 30 ms pelo custo que
    // o diagnóstico mostra, limitado ao máximo por quadro e ao dobro do lote anterior.
    // Numa máquina lenta a passada passa dos 30 ms e se divide em faixas: ela termina a cada dois ou
    // mais quadros (lote 0, 1, 0, 1...) e a mesma conta vale na unidade da faixa.
    let mut conferidos = 0;
    for i in 1..diag.len() {
        let d = &diag[i];
        if d.origem != OrigemDaMedida::Timestamp {
            continue;
        }
        let ms = d.ms_por_passada.expect("custo do quadro");
        let faixas = d.faixas_por_passada.max(1);
        let cabem = ((30.0 * f64::from(faixas) / ms).floor() as u32).clamp(1, 64);
        let quadro = format!("quadro {i}: custo {ms} ms, {d:?}, lotes {lotes:?}");
        if faixas > 1 {
            // O quadro faz só as faixas que cabem. A passada começada num quadro termina noutro, e a
            // faixa arredonda as linhas para cima: por isso o quadro pode fechar uma passada a mais.
            assert!((1..=cabem).contains(&d.passadas_no_quadro), "{quadro}");
            assert!(
                lotes[i] <= d.passadas_no_quadro.div_ceil(faixas) + 1,
                "{quadro}"
            );
        } else if diag[i - 1].faixas_por_passada > 1 {
            // Saiu das faixas agora: o lote anterior estava noutra unidade.
            assert!((1..=cabem).contains(&lotes[i]), "{quadro}");
            assert_eq!(d.passadas_no_quadro, lotes[i], "{quadro}");
        } else {
            assert_eq!(lotes[i], cabem.min(2 * lotes[i - 1]), "{quadro}");
            assert_eq!(d.passadas_no_quadro, lotes[i], "{quadro}");
        }
        conferidos += 1;
    }
    assert!(
        lotes.iter().sum::<u32>() >= 10,
        "a acumulação não anda: {lotes:?}"
    );
    assert!(
        conferidos >= 10,
        "só {conferidos} quadros medidos por timestamp"
    );
    // O custo de uma passada é o mesmo que o da vista lê pelo acessor de sempre.
    assert!(r.ultima_duracao_da_indireta_ms().is_some_and(|x| x > 0.0));
}

#[test]
fn sem_timestamp_a_vista_se_guia_pelo_tempo_de_parede_e_cresce_no_maximo_o_dobro() {
    // Simula uma placa sem `TIMESTAMP_QUERY` (a feature é desligada na vista): a medida do
    // callback é só um limite superior e quem manda é o tempo de parede entre os quadros.
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 1024);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    r.definir_timestamp_da_indireta(false);
    esperar_a_bvh(&mut r, &camera, &o);
    let (lotes, diag) = quadros_parados(&mut r, &camera, &o, 40);
    eprintln!("lotes {lotes:?}");
    assert!(!r.mede_a_indireta_por_timestamp());
    assert!(
        diag.iter().all(|d| d.origem != OrigemDaMedida::Timestamp),
        "usou o timestamp com ele desligado"
    );
    // O primeiro quadro depois do reinício soma 1 e não tem parede; o seguinte também não (o
    // intervalo dele inclui o custo de uma vez só do primeiro compute); a parede só vale do
    // terceiro em diante.
    assert_eq!(lotes[0], 1);
    assert!(diag[0].parede_ms.is_none() && diag[1].parede_ms.is_none());
    let com_parede = diag
        .iter()
        .find(|d| d.parede_ms.is_some())
        .expect("a parede foi medida");
    assert!(com_parede.parede_ms.unwrap() > 0.0);
    // Com a parede o lote é decidido por ela (o callback só vale sem parede), nunca "sem medida".
    assert!(
        diag.iter()
            .skip(3)
            .all(|d| d.origem == OrigemDaMedida::Parede),
        "{diag:?}"
    );
    // As amostras por segundo aparecem e o custo mostrado é um limite superior positivo.
    let ultimo = diag.last().unwrap();
    assert!(
        ultimo.amostras_por_segundo.is_some_and(|x| x > 0.0),
        "{ultimo:?}"
    );
    assert!(ultimo.ms_por_passada.is_some_and(|x| x > 0.0));
    for par in lotes.windows(2) {
        assert!(par[1] <= (2 * par[0]).max(1), "mais que o dobro: {lotes:?}");
    }
    // As amostras seguem somando (o defeito do N1 era o lote preso em 1: sem a parede nunca sairia).
    assert!(r.amostras_indiretas() > 1);
}

#[test]
fn sem_timestamp_um_quadro_lento_de_verdade_chega_a_politica_como_parede_e_o_lote_nao_cresce() {
    // M6/V1 do PR 45: se a vista não passasse a parede à política, o callback (que mede latência,
    // nunca o custo) prenderia o lote em 1 numa placa sem timestamp, o N1 de volta. Aqui os quadros
    // vêm espaçados de 90 ms (o `sleep` é um limite inferior: não depende da velocidade da máquina)
    // e a parede tem de aparecer no diagnóstico, ser a origem da decisão e impedir o crescimento.
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 1024);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    r.definir_timestamp_da_indireta(false);
    esperar_a_bvh(&mut r, &camera, &o);
    let (lotes_antes, _) = quadros_parados(&mut r, &camera, &o, 10);
    let lote_antes = *lotes_antes.last().unwrap();
    let (mut lotes, mut diag) = (Vec::new(), Vec::new());
    for _ in 0..8 {
        std::thread::sleep(Duration::from_millis(90));
        let antes = r.amostras_indiretas();
        quadro(&mut r, &camera, &o);
        lotes.push(r.amostras_indiretas() - antes);
        diag.push(r.diagnostico_da_indireta());
    }
    for d in &diag {
        assert!(
            d.parede_ms.is_some_and(|w| w >= 90.0),
            "a parede não chegou à política: {d:?}"
        );
        assert_eq!(d.origem, OrigemDaMedida::Parede, "{d:?}");
    }
    assert!(
        lotes.iter().all(|&n| n <= lote_antes.max(1)),
        "o lote cresceu com quadros de 90 ms: antes {lote_antes}, depois {lotes:?}"
    );
    if lote_antes >= 4 {
        assert!(
            *lotes.last().unwrap() < lote_antes,
            "a parede de 90 ms devia cortar o lote: antes {lote_antes}, depois {lotes:?}"
        );
    }
}

#[test]
fn o_tempo_da_mistura_recomeca_no_reinicio_da_acumulacao() {
    // M6/V3 do PR 45: o quadro que reinicia (a câmera mexeu) tem de zerar o relógio da mistura.
    // Sem isso a mistura continua da acumulação velha e a imagem de fase A some de uma vez.
    let (_g, a) = precisa_de_compute!();
    pula_na_placa_simulada_do_windows!(a);
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 64);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    r.definir_camera_parada(true);
    for _ in 0..6 {
        quadro(&mut r, &camera, &o);
    }
    std::thread::sleep(Duration::from_millis(400));
    // A composição só se refaz quando o quadro fecha amostra nova ou muda o peso da mistura. Sem isso
    // o programa reaproveita a imagem de antes da espera, com o tempo de antes dela: desenha até a
    // composição lida passar dos 400 ms.
    let mut velho = None;
    for _ in 0..200 {
        quadro(&mut r, &camera, &o);
        let c = r.ler_composicao_da_indireta().expect("composição");
        let pronta = c.ms_da_mistura >= 400.0;
        velho = Some(c);
        if pronta {
            break;
        }
    }
    let velho = velho.expect("ao menos um quadro");
    assert!(
        velho.ms_da_mistura >= 400.0,
        "a composição lida ainda tem {} ms de mistura com {} amostras, depois de 200 quadros",
        velho.ms_da_mistura,
        velho.amostras
    );
    let mut outra = camera;
    outra.olho[0] += 40.0;
    // O quadro que reinicia: tempo da mistura ~0, então o peso tem de ser ~0 (a imagem é a fase A).
    quadro(&mut r, &outra, &o);
    let c = r.ler_composicao_da_indireta().expect("composição");
    assert!(
        c.ms_da_mistura < 100.0,
        "o relógio da mistura não recomeçou: {} ms",
        c.ms_da_mistura
    );
    assert!(c.peso < 0.05, "peso {} no quadro do reinício", c.peso);
}

#[test]
fn a_mistura_com_a_fase_a_so_termina_com_as_amostras_e_o_tempo_o_que_demorar_mais() {
    // M2: numa placa rápida o teto de amostras chega em poucos quadros e a imagem trocava de
    // brilho de uma vez (+10 % na cozinha). Com o tempo da mistura fixo o teste não depende da
    // velocidade da máquina.
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 8);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    r.definir_camera_parada(true);
    r.fixar_o_tempo_da_mistura_da_indireta(Some(100.0));
    quadro(&mut r, &camera, &o);
    for _ in 0..200 {
        if r.amostras_indiretas() >= 8 {
            break;
        }
        quadro(&mut r, &camera, &o);
    }
    assert_eq!(r.amostras_indiretas(), 8, "chegou ao teto");
    // Teto, mas só 100 ms: a mistura vale 1/3 e a vista continua pedindo quadros.
    let img = quadro(&mut r, &camera, &o);
    assert_eq!(
        r.estado_da_indireta(),
        EstadoDaIndireta::Acumulando {
            amostras: 8,
            maximo: 8
        }
    );
    assert!(r.pede_novo_quadro(), "a mistura ainda não terminou");
    let c = r.ler_composicao_da_indireta().expect("composição");
    assert!((c.peso - 1.0 / 3.0).abs() < 1e-5, "peso {}", c.peso);
    assert_eq!(c.amostras, 8);
    // 150 ms: metade.
    r.fixar_o_tempo_da_mistura_da_indireta(Some(150.0));
    quadro(&mut r, &camera, &o);
    assert!((r.ler_composicao_da_indireta().unwrap().peso - 0.5).abs() < 1e-5);
    assert!(r.pede_novo_quadro());
    // 300 ms: terminou. A imagem final é diferente da de 1/3 e o estado é `Completa`.
    r.fixar_o_tempo_da_mistura_da_indireta(Some(300.0));
    let final_ = quadro(&mut r, &camera, &o);
    assert_eq!(
        r.estado_da_indireta(),
        EstadoDaIndireta::Completa { amostras: 8 }
    );
    assert!(!r.pede_novo_quadro());
    assert_eq!(r.ler_composicao_da_indireta().unwrap().peso, 1.0);
    assert!(
        diferenca_media(&img, &final_) > 0.0,
        "a imagem a 1/3 da mistura é a mesma da mistura completa"
    );
    // Mexer a câmera recomeça a contagem de tempo.
    r.fixar_o_tempo_da_mistura_da_indireta(None);
    let mut outra = camera;
    outra.olho[0] += 40.0;
    quadro(&mut r, &outra, &o);
    assert!(r.pede_novo_quadro());
    assert!(r.ler_composicao_da_indireta().unwrap().ms_da_mistura < 5_000.0);
}

#[test]
fn se_a_placa_recusa_o_timestamp_a_vista_segue_acumulando_pela_parede_sem_panico() {
    // "Se o QuerySet falhar, cai para a política sem timestamp": a recusa vira um quadro sem
    // amostras novas e a vista continua, sem a consulta de tempo, até o fim.
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 64);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    let (_, diag) = quadros_parados(&mut r, &camera, &o, 8);
    if !r.mede_a_indireta_por_timestamp() {
        eprintln!("AVISO: este adaptador não tem TIMESTAMP_QUERY; teste ignorado");
        return;
    }
    assert!(diag.iter().any(|d| d.origem == OrigemDaMedida::Timestamp));
    let antes = r.amostras_indiretas();
    r.provocar_recusa_do_timestamp_da_indireta();
    quadro(&mut r, &camera, &o);
    assert_eq!(
        r.amostras_indiretas(),
        antes,
        "o quadro recusado não soma amostras"
    );
    assert!(!r.mede_a_indireta_por_timestamp(), "o medidor saiu de uso");
    // Daí em diante a vista acumula até o teto sem timestamp, pela parede ou pelo callback.
    let (_, depois) = quadros_parados(&mut r, &camera, &o, 400);
    assert!(r.amostras_indiretas() > antes);
    assert!(
        depois.iter().all(|d| d.origem != OrigemDaMedida::Timestamp),
        "usou o timestamp depois da recusa: {depois:?}"
    );
    assert!(!r.pede_novo_quadro() || r.amostras_indiretas() > antes);
}

// ---------------------------------------------------------------------------------------------
// N1 da segunda revisão do PR 45: a política do lote (`EstadoDoLote`) tem de valer **na vista**,
// entre quadros, e o reinício da acumulação tem de zerá-la. Os testes puros de `orcamento.rs` não
// pegam a ligação (a vista guardar o estado e zerá-lo): as mutações "a vista não guarda
// `estado_do_lote`" e "o reinício não o zera" sobreviviam a todos. Este teste mata as duas.
// ---------------------------------------------------------------------------------------------

/// Quadros de 48 x 36 (passadas baratas no lavapipe: o lote ideal passa de 4) e `sleep` de 120 ms
/// como limite inferior para a parede, sem depender da máquina; roda em poucos segundos.
#[test]
fn o_teto_da_parede_vale_entre_quadros_na_vista_e_o_reinicio_o_solta() {
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 1024);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    // Passadas inteiras: numa placa lenta (o WARP do Windows) a política dividiria a passada em
    // faixas; a passada demora, a faixa não fecha a amostra e o quadro soma 0. Aqui o quadro sempre
    // soma o lote inteiro.
    r.forcar_as_faixas_da_indireta(Some(1));
    esperar_a_bvh(&mut r, &camera, &o);
    quadro_em(&mut r, &camera, &o, 48, 36);
    let (lotes, _) = parados_pequeno(&mut r, &camera, &o, 16);
    if !r.mede_a_indireta_por_timestamp() {
        eprintln!("AVISO: sem timestamp; sonda ignorada");
        return;
    }
    let ideal = *lotes.iter().max().unwrap();
    eprintln!(
        "lotes ao parar: {lotes:?} (faixas {})",
        r.faixas_da_indireta_por_passada()
    );
    if ideal < 4 {
        eprintln!("AVISO: lote ideal {ideal}; pouco para distinguir");
        return;
    }
    // Quadros espaçados de 120 ms (o `sleep` é um limite inferior): parede > 46,7 ms seguidas, a
    // proteção corta e fixa o teto.
    let mut lentos = Vec::new();
    for _ in 0..8 {
        std::thread::sleep(Duration::from_millis(120));
        let antes = r.amostras_indiretas();
        quadro_em(&mut r, &camera, &o, 48, 36);
        lentos.push(r.amostras_indiretas() - antes);
    }
    eprintln!("quadros lentos: {lentos:?}");
    assert!(
        lentos.iter().all(|&n| n > 0),
        "um quadro lento somou 0 amostra (a passada não fechou): {lentos:?}"
    );
    let teto = *lentos.last().unwrap();
    assert!(teto < ideal, "a proteção não cortou na vista: {lentos:?}");
    // Daqui em diante a parede fica fixa (16 ms entre quadros, 6 ms de callback): um soluço da
    // máquina não zera a conta dos quadros bons.
    r.fixar_as_medidas_de_parede_da_indireta(Some((16.0, 6.0)));
    // Quadros normais de novo, poucos (menos que `QUADROS_PARA_SOLTAR_O_TETO`): o teto ainda vale
    // (sem o estado guardado entre quadros, o lote voltaria ao ideal).
    let (depois, _) = parados_pequeno(&mut r, &camera, &o, 10);
    eprintln!("depois, sem soluço: {depois:?}");
    assert!(
        depois.iter().all(|&n| n <= teto),
        "o teto da parede não ficou entre quadros: teto {teto}, lotes {depois:?}"
    );
    // N2: o teto não é para sempre. Depois de 30 quadros sem excesso ele dobra e o lote sobe.
    // Quadro a quadro, até o primeiro acima do teto (no máximo 45).
    let mut mais = Vec::new();
    let mut recuperado = None;
    for _ in 0..45 {
        let antes = r.amostras_indiretas();
        quadro_em(&mut r, &camera, &o, 48, 36);
        let lote = r.amostras_indiretas().saturating_sub(antes);
        mais.push(lote);
        if lote > teto {
            recuperado = Some(lote);
            break;
        }
    }
    eprintln!("mais quadros normais: {mais:?}");
    let recuperado = recuperado.unwrap_or_else(|| {
        panic!("o teto da parede não se recuperou: teto {teto}, lotes {mais:?}")
    });
    // A câmera mexe: o reinício solta o teto e o lote volta a subir acima do que se recuperou.
    let mut outra = camera;
    outra.olho[0] += 40.0;
    let (reinicio, _) = parados_pequeno(&mut r, &outra, &o, 16);
    eprintln!("depois do reinício: {reinicio:?} (teto {teto}, recuperado {recuperado})");
    assert!(
        reinicio.iter().copied().max().unwrap_or(0) > recuperado,
        "o teto sobreviveu ao reinício: teto {teto}, recuperado {recuperado}, lotes {reinicio:?}"
    );
}

/// `quadros_parados` num quadro de 48 x 36 (passadas baratas no lavapipe: lote ideal maior).
fn parados_pequeno(
    r: &mut Renderizador,
    camera: &CameraVista,
    o: &OpcoesRealista,
    quadros: usize,
) -> (Vec<u32>, ()) {
    r.definir_camera_parada(true);
    let mut lotes = Vec::new();
    for _ in 0..quadros {
        let antes = r.amostras_indiretas();
        quadro_em(r, camera, o, 48, 36);
        lotes.push(r.amostras_indiretas().saturating_sub(antes));
        if !r.pede_novo_quadro() {
            break;
        }
    }
    (lotes, ())
}

// ---------------------------------------------------------------------------------------------
// B3 desempenho: a compilação fora da thread da janela e a passada em faixas
// ---------------------------------------------------------------------------------------------

/// Desenha quadros até o estado ser o pedido (ou o tempo acabar) e devolve o maior tempo de parede
/// de um quadro, em ms.
fn ate_o_estado_medindo_o_quadro(
    r: &mut Renderizador,
    camera: &CameraVista,
    o: &OpcoesRealista,
    parado: bool,
    chegou: impl Fn(&EstadoDaIndireta) -> bool,
    limite_s: u64,
) -> (f64, usize) {
    let limite = Instant::now() + Duration::from_secs(limite_s);
    let (mut maior, mut quadros) = (0.0f64, 0usize);
    r.definir_camera_parada(parado);
    while !chegou(&r.estado_da_indireta()) {
        let t = Instant::now();
        quadro(r, camera, o);
        maior = maior.max(t.elapsed().as_secs_f64() * 1000.0);
        quadros += 1;
        assert!(Instant::now() < limite, "o estado não chegou");
        std::thread::sleep(Duration::from_millis(10));
    }
    (maior, quadros)
}

#[test]
fn a_compilacao_dos_pipelines_nao_trava_o_quadro_e_a_vista_fica_na_fase_a() {
    let (_g, a) = precisa_de_compute!();
    pula_na_placa_simulada_do_windows!(a);
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 16);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    // A compilação leva 2,5 s (a thread dorme): se o quadro a esperasse, passaria disso.
    r.definir_atraso_da_compilacao_da_indireta(2500);
    // Parada desde o começo: a BVH sai e a compilação começa (aquecimento). O quadro que a
    // começa também não pode esperar por ela.
    let (maior_ate_aqui, _) = ate_o_estado_medindo_o_quadro(
        &mut r,
        &camera,
        &o,
        true,
        |e| *e == EstadoDaIndireta::CompilandoPipelines,
        120,
    );
    assert!(!r.pipelines_da_indireta_prontos());
    assert_eq!(r.tempo_da_compilacao_da_indireta_ms(), None);
    // Durante a compilação: cada quadro é rápido, pede outro quadro e é a imagem da fase A.
    let mut ref_r = renderizador(a, cornell_de_teste(), &camera);
    let fase_a = quadro(&mut ref_r, &camera, &opcoes_cornell(false, 16));
    let inicio = Instant::now();
    let mut maior = 0.0f64;
    let mut quadros_compilando = 0;
    while r.estado_da_indireta() == EstadoDaIndireta::CompilandoPipelines {
        let t = Instant::now();
        let img = quadro(&mut r, &camera, &o);
        maior = maior.max(t.elapsed().as_secs_f64() * 1000.0);
        if r.estado_da_indireta() == EstadoDaIndireta::CompilandoPipelines {
            quadros_compilando += 1;
            assert!(r.pede_novo_quadro(), "compilando tem de pedir outro quadro");
            assert_eq!(r.amostras_indiretas(), 0);
            confere_iguais("compilando", &img, &fase_a);
        }
        assert!(
            inicio.elapsed() < Duration::from_secs(60),
            "a compilação não acabou"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(quadros_compilando >= 3, "{quadros_compilando} quadros");
    let maior = maior.max(maior_ate_aqui);
    assert!(
        maior < 1200.0,
        "um quadro esperou a compilação: {maior:.0} ms (a compilação leva 2500 ms)"
    );
    // Depois: acumula, e o tempo da thread ficou registrado (inclui o atraso).
    let t = r.tempo_da_compilacao_da_indireta_ms().expect("tempo");
    assert!(t >= 2500.0, "{t}");
    assert!(r.pipelines_da_indireta_prontos());
    let img = acumular_ate_o_teto(&mut r, &camera, &o);
    assert_eq!(r.amostras_indiretas(), 16);
    assert!(diferenca_media(&img, &fase_a) > 0.5);
}

#[test]
fn o_reinicio_faz_uma_etapa_por_quadro_e_a_vista_fica_na_fase_a_ate_acabar() {
    // P7: o reinício redesenha a cena três vezes (cache A, cache B, G-buffer). Num quadro só, o
    // quadro do reinício passava de 2 s em software a 480 x 270; agora cada quadro faz uma etapa,
    // não soma amostras e mostra a imagem da fase A (o peso da mistura é 0).
    let (_g, a) = precisa_de_compute!();
    for res in resolucoes() {
        let camera = camera_do_cornell();
        let o = opcoes_cornell_em(true, 16, res);
        let mut r = renderizador(a, cornell_de_teste(), &camera);
        esperar_a_bvh(&mut r, &camera, &o);
        let mut ref_r = renderizador(a, cornell_de_teste(), &camera);
        let fase_a = quadro(&mut ref_r, &camera, &opcoes_cornell_em(false, 16, res));
        r.definir_camera_parada(true);
        for i in 0..QUADROS_DO_REINICIO {
            let img = quadro(&mut r, &camera, &o);
            assert_eq!(r.amostras_indiretas(), 0, "etapa {i}");
            assert_eq!(
                r.diagnostico_da_indireta().passadas_no_quadro,
                0,
                "etapa {i}"
            );
            assert!(r.pede_novo_quadro(), "etapa {i}");
            confere_iguais(&format!("etapa {i} do reinício"), &img, &fase_a);
        }
        // O quadro seguinte já soma, e a imagem passa a ter a luz indireta.
        let img = quadro(&mut r, &camera, &o);
        assert!(r.amostras_indiretas() >= 1, "{}", r.amostras_indiretas());
        let img = if r.amostras_indiretas() >= 16 {
            img
        } else {
            acumular_ate_o_teto(&mut r, &camera, &o)
        };
        assert_eq!(r.amostras_indiretas(), 16);
        assert!(diferenca_media(&img, &fase_a) > 0.5);
    }
}

#[test]
fn um_quadro_sem_luz_indireta_no_meio_do_reinicio_recomeca_o_reinicio() {
    // As etapas já feitas confiam na profundidade e nos caches que o quadro anterior deixou. Se a
    // fase A desenhou no meio, nada disso vale: o reinício recomeça do cache A.
    let (_g, a) = precisa_de_compute!();
    for res in resolucoes() {
        let camera = camera_do_cornell();
        let o = opcoes_cornell_em(true, 16, res);
        let mut r = renderizador(a, cornell_de_teste(), &camera);
        esperar_a_bvh(&mut r, &camera, &o);
        r.definir_camera_parada(true);
        quadro(&mut r, &camera, &o);
        quadro(&mut r, &camera, &o);
        assert_eq!(r.amostras_indiretas(), 0);
        // A câmera "se mexe" por um quadro (a vista não compõe a indireta) e para de novo.
        r.definir_camera_parada(false);
        quadro(&mut r, &camera, &o);
        assert_ne!(
            r.estado_da_indireta(),
            EstadoDaIndireta::Completa { amostras: 16 }
        );
        r.definir_camera_parada(true);
        fazer_o_reinicio(&mut r, &camera, &o);
        quadro(&mut r, &camera, &o);
        assert!(r.amostras_indiretas() >= 1);
    }
}

#[test]
fn o_envio_da_bvh_a_placa_nao_trava_o_quadro_e_a_vista_fica_na_fase_a() {
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 16);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    // O envio leva 2,5 s (a thread dorme): se o quadro o esperasse, passaria disso (P7).
    r.definir_atraso_do_envio_da_bvh_da_indireta(2500);
    r.definir_camera_parada(true);
    let mut ref_r = renderizador(a, cornell_de_teste(), &camera);
    let fase_a = quadro(&mut ref_r, &camera, &opcoes_cornell(false, 16));
    let inicio = Instant::now();
    let mut maior = 0.0f64;
    let mut quadros_montando = 0;
    loop {
        let t = Instant::now();
        let img = quadro(&mut r, &camera, &o);
        maior = maior.max(t.elapsed().as_secs_f64() * 1000.0);
        if r.estado_da_indireta() != EstadoDaIndireta::MontandoBvh {
            break;
        }
        quadros_montando += 1;
        assert!(
            r.pede_novo_quadro(),
            "montando a BVH tem de pedir outro quadro"
        );
        assert_eq!(r.amostras_indiretas(), 0);
        confere_iguais("enviando a BVH", &img, &fase_a);
        assert!(
            inicio.elapsed() < Duration::from_secs(60),
            "o envio não acabou"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    // Se o atraso não tivesse valido, o teste não provaria nada.
    assert!(
        inicio.elapsed() >= Duration::from_millis(2400),
        "o envio acabou cedo demais: {:?}",
        inicio.elapsed()
    );
    assert!(quadros_montando >= 3, "{quadros_montando} quadros");
    assert!(
        maior < 1200.0,
        "um quadro esperou o envio da BVH: {maior:.0} ms (o envio leva 2500 ms)"
    );
    // Depois do envio: acumula normalmente e a imagem sai da fase A.
    let img = acumular_ate_o_teto(&mut r, &camera, &o);
    assert_eq!(r.amostras_indiretas(), 16);
    assert!(diferenca_media(&img, &fase_a) > 0.5);
}

#[test]
fn trocar_a_cena_durante_o_envio_da_bvh_nao_aceita_o_envio_da_cena_velha() {
    // Revisão do PR 55, I2 (mutação R9). O envio da BVH da cena velha leva 2 s (a thread dorme) e a
    // cena troca no meio dele. A thread velha não pode ser cancelada e termina o envio; o resultado
    // dela não vale para a cena nova. Sem largar o receptor na troca, o envio velho era aceito como
    // a BVH da cena nova (fase `Pronta`) e a cena nova era traçada contra a BVH da velha: aqui a nova
    // tem um cubo emissivo que a velha não tem, e a imagem parada sem ele sairia sem a luz do cubo.
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 16);
    let nova = || cornell_com_cubo_emissivo(300.0);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    r.definir_atraso_do_envio_da_bvh_da_indireta(2000);
    r.definir_camera_parada(true);
    // Deixa a BVH velha sair da montagem e entrar no envio (a thread dormindo).
    let inicio = Instant::now();
    while inicio.elapsed() < Duration::from_millis(800) {
        quadro(&mut r, &camera, &o);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        r.estado_da_indireta(),
        EstadoDaIndireta::MontandoBvh,
        "o envio da cena velha devia estar em curso"
    );
    r.definir_cena(Arc::new(nova()), camera.alvo);
    // O envio velho acaba (2 s depois de começar) bem antes do da cena nova (que também leva 2 s).
    let limite = Instant::now() + Duration::from_secs(120);
    while r.estado_da_indireta() == EstadoDaIndireta::MontandoBvh
        || !r.pipelines_da_indireta_prontos()
    {
        quadro(&mut r, &camera, &o);
        assert!(Instant::now() < limite, "a BVH da cena nova não saiu");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        inicio.elapsed() >= Duration::from_millis(2800),
        "a BVH da cena nova foi aceita antes do envio dela terminar ({:?}): era o envio da velha",
        inicio.elapsed()
    );
    // O envio da cena velha ainda dormia quando a cena trocou: a thread vê que ninguém o espera e nem
    // sobe a BVH (não há dois envios na placa); só o da cena nova foi feito.
    assert_eq!(r.envios_da_bvh_feitos_da_indireta(), 1);
    let img = acumular_ate_o_teto(&mut r, &camera, &o);
    let mut ref_r = renderizador(a, nova(), &camera);
    esperar_a_bvh(&mut ref_r, &camera, &o);
    let referencia = acumular_ate_o_teto(&mut ref_r, &camera, &o);
    confere_quase_iguais("cena trocada durante o envio", &img, &referencia);
}

#[test]
fn se_a_thread_do_envio_da_bvh_morre_a_vista_nao_fica_montando_para_sempre() {
    // Revisão do PR 55, I2 (mutação R10). `enviar` não dá pânico, mas se desse a vista tem de sair
    // de "montando": a thread morta solta o canal, e isso é uma falha do envio, não "ainda enviando".
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 16);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    r.provocar_panico_no_envio_da_bvh_da_indireta(true);
    r.definir_camera_parada(true);
    let limite = Instant::now() + Duration::from_secs(60);
    loop {
        quadro(&mut r, &camera, &o);
        match r.estado_da_indireta() {
            EstadoDaIndireta::Indisponivel(m) => {
                assert!(m.contains("envio"), "o motivo não diz do envio: {m}");
                break;
            }
            EstadoDaIndireta::MontandoBvh | EstadoDaIndireta::CompilandoPipelines => {}
            outro => panic!("estado inesperado: {outro:?}"),
        }
        assert!(
            Instant::now() < limite,
            "a vista ficou em {:?} com a thread do envio morta",
            r.estado_da_indireta()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    // A imagem é a da fase A e a vista segue desenhando sem pânico.
    let mut sem = renderizador(a, cornell_de_teste(), &camera);
    let esperada = quadro(&mut sem, &camera, &opcoes_cornell(false, 16));
    confere_iguais(
        "vista com o envio morto",
        &quadro(&mut r, &camera, &o),
        &esperada,
    );
}

#[test]
fn a_compilacao_comeca_com_a_camera_em_movimento_e_ja_esta_pronta_quando_ela_para() {
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 16);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    // Sempre em movimento: o aquecimento não espera a câmera parar.
    r.definir_camera_parada(false);
    let limite = Instant::now() + Duration::from_secs(120);
    while !r.pipelines_da_indireta_prontos() {
        quadro(&mut r, &camera, &o);
        assert_eq!(
            r.estado_da_indireta(),
            match r.estado_da_indireta() {
                EstadoDaIndireta::MontandoBvh => EstadoDaIndireta::MontandoBvh,
                _ => EstadoDaIndireta::EmMovimento,
            }
        );
        assert!(Instant::now() < limite, "os pipelines não ficaram prontos");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(r.tempo_da_compilacao_da_indireta_ms().is_some());
    // Ao parar, o primeiro quadro já acumula (não passa por `CompilandoPipelines`).
    r.definir_camera_parada(true);
    fazer_o_reinicio(&mut r, &camera, &o);
    quadro(&mut r, &camera, &o);
    assert!(
        matches!(
            r.estado_da_indireta(),
            EstadoDaIndireta::Acumulando { .. } | EstadoDaIndireta::Completa { .. }
        ),
        "{:?}",
        r.estado_da_indireta()
    );
    assert!(r.amostras_indiretas() >= 1 || r.faixas_da_indireta_por_passada() > 1);
}

#[test]
fn desligar_a_luz_indireta_nao_compila_nada() {
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let o = opcoes_cornell(false, 16);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    for _ in 0..10 {
        quadro(&mut r, &camera, &o);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!r.pipelines_da_indireta_prontos());
    assert_eq!(r.tempo_da_compilacao_da_indireta_ms(), None);
}

#[test]
fn em_faixas_a_imagem_so_ganha_amostras_inteiras_e_chega_ao_mesmo_acumulador() {
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 3);

    // Referência: passadas inteiras.
    let mut inteiro = renderizador(a, cornell_de_teste(), &camera);
    inteiro.forcar_as_faixas_da_indireta(Some(1));
    esperar_a_bvh(&mut inteiro, &camera, &o);
    acumular_ate_o_teto(&mut inteiro, &camera, &o);
    assert_eq!(inteiro.amostras_indiretas(), 3);
    assert_eq!(inteiro.faixas_da_indireta_por_passada(), 1);

    // Em 5 faixas por passada: o contador só sobe quando a amostra fecha, e o acumulador nunca
    // tem uma amostra pela metade.
    let mut faixas = renderizador(a, cornell_de_teste(), &camera);
    faixas.forcar_as_faixas_da_indireta(Some(5));
    esperar_a_bvh(&mut faixas, &camera, &o);
    faixas.definir_camera_parada(true);
    let mut vistos = Vec::new();
    let mut quadros = 0;
    while faixas.amostras_indiretas() < 3 {
        quadro(&mut faixas, &camera, &o);
        quadros += 1;
        confere_estado_e_amostras(&faixas);
        vistos.push(faixas.amostras_indiretas());
        assert!(quadros < 2000, "não terminou: {vistos:?}");
    }
    assert_eq!(faixas.faixas_da_indireta_por_passada(), 5);
    assert!(
        vistos.windows(2).all(|p| p[1] >= p[0]) && vistos.iter().all(|&n| n <= 3),
        "{vistos:?}"
    );
    // 3 amostras de 5 faixas são 15 faixas: não cabem num quadro só (o lote cresce no máximo o
    // dobro por quadro: 1, 2, 4, ...), então houve quadros sem amostra nova.
    assert!(quadros >= 3, "{quadros} quadros: {vistos:?}");
    assert_eq!(vistos.last(), Some(&3));
    assert!(
        vistos[0] < 3,
        "o primeiro quadro não pode ter feito tudo: {vistos:?}"
    );
    acumuladores_iguais("faixas contra passadas inteiras", &faixas, &inteiro);
}

#[test]
fn num_quadro_grande_sem_medida_a_primeira_passada_ja_sai_em_faixas() {
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 2);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    r.definir_camera_parada(true);
    // 1024 x 768 = 0,79 Mpx: sem medida nenhuma, 4 faixas por passada (1 por 0,25 Mpx).
    let mut img = quadro_em(&mut r, &camera, &o, 1024, 768);
    assert!(
        r.faixas_da_indireta_por_passada() >= 2,
        "faixas: {}",
        r.faixas_da_indireta_por_passada()
    );
    assert!(
        r.amostras_indiretas() == 0 || r.faixas_da_indireta_por_passada() > 1,
        "uma passada inteira num quadro grande sem medida"
    );
    // A imagem do quadro sem amostra completa é a da fase A.
    if r.amostras_indiretas() == 0 {
        let mut ref_r = renderizador(a, cornell_de_teste(), &camera);
        let fase_a = quadro_em(&mut ref_r, &camera, &opcoes_cornell(false, 2), 1024, 768);
        confere_iguais("sem amostra completa", &img, &fase_a);
    }
    for _ in 0..400 {
        if !r.pede_novo_quadro() {
            break;
        }
        img = quadro_em(&mut r, &camera, &o, 1024, 768);
    }
    assert_eq!(r.amostras_indiretas(), 2);
    let _ = img;
}

// ---------------------------------------------------------------------------------------------
// Correções da revisão do PR 51: as faixas desligam (I1), a vazão com faixas (I5), a unidade do lote
// (V3) e o diagnóstico em faixas (V7, V8)
// ---------------------------------------------------------------------------------------------

/// A câmera olhando para fora da caixa: quase todo pixel é fundo e a passada custa poucos ms mesmo a
/// 1024 x 768.
fn camera_para_fora_do_cornell() -> CameraVista {
    let mut camera = camera_do_cornell();
    camera.olho = [1000.0, -50000.0, 1000.0];
    camera.alvo = [1000.0, -100000.0, 1000.0];
    camera
}

/// As faixas por passada de cada quadro parado de `largura x altura`, até `quadros` quadros.
fn faixas_dos_quadros_parados(
    r: &mut Renderizador,
    camera: &CameraVista,
    o: &OpcoesRealista,
    largura: u32,
    altura: u32,
    quadros: usize,
) -> Vec<u32> {
    r.definir_camera_parada(true);
    let mut faixas = Vec::new();
    for _ in 0..quadros {
        quadro_em(r, camera, o, largura, altura);
        faixas.push(r.faixas_da_indireta_por_passada());
        if !r.pede_novo_quadro() {
            break;
        }
    }
    faixas
}

/// I1 da revisão do PR 51: sem consulta de tempo, a 1024 x 768 o primeiro quadro (sem medida) já
/// pede 4 faixas e, antes da correção, a divisão **nunca** desligava (`custo_conhecido` só era
/// atualizado com 1 faixa). Com o custo medido em faixas reescalado para a passada inteira, a cena
/// barata volta a 1 faixa. Também é a volta com timestamp (V2: o custo exato diminui as faixas).
///
/// Revisão do PR 55 (I3): sem timestamp a política mede o custo pela parede, e a parede do lavapipe
/// inclui o custo fixo do quadro e a CPU que outro processo rouba; com a máquina ocupada o teste
/// reprovava sempre (na base `2825d18` também). A parede e o callback ficam **fixos** (12 e 6 ms: a
/// passada que cabe de sobra), e o que se confere é a política, não a velocidade da máquina.
#[test]
fn sem_a_consulta_de_tempo_as_faixas_voltam_a_passada_inteira_quando_ela_cabe() {
    let (_g, a) = precisa_de_compute!();
    pula_na_placa_simulada_do_windows!(a);
    let camera = camera_para_fora_do_cornell();
    let o = opcoes_cornell(true, 1024);
    for usar_timestamp in [false, true] {
        let mut r = renderizador(a, cornell_de_teste(), &camera);
        r.definir_timestamp_da_indireta(usar_timestamp);
        r.fixar_as_medidas_de_parede_da_indireta(Some((12.0, 6.0)));
        esperar_a_bvh(&mut r, &camera, &o);
        let faixas = faixas_dos_quadros_parados(&mut r, &camera, &o, 1024, 768, 120);
        // Sem a consulta de tempo a vista nunca a usa, mesmo com o dispositivo a oferecendo.
        assert!(usar_timestamp || !r.mede_a_indireta_por_timestamp());
        // O primeiro quadro, sem medida, divide (quadro de 0,79 Mpx) ...
        assert!(faixas[0] >= 2, "o 1º quadro devia dividir: {faixas:?}");
        // ... e a cena barata volta à passada inteira e fica nela.
        assert_eq!(
            faixas.last(),
            Some(&1),
            "timestamp={usar_timestamp}: as faixas não voltaram a 1: {faixas:?}"
        );
        let volta = faixas.iter().position(|&f| f == 1).expect("volta");
        assert!(
            faixas[volta..].iter().all(|&f| f == 1),
            "a divisão ligou de novo depois de voltar: {faixas:?}"
        );
        assert!(r.amostras_indiretas() > 4, "quase não acumulou");
    }
}

/// O contrário: sem timestamp, uma cena pesada **continua** em faixas (o limite superior da parede
/// não prova que a passada cabe), e o diagnóstico diz o custo da passada inteira.
#[test]
fn sem_a_consulta_de_tempo_a_cena_pesada_continua_em_faixas() {
    let (_g, a) = precisa_de_compute!();
    // A câmera dentro da caixa: a passada de 1024 x 768 custa centenas de ms no lavapipe.
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 1024);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    r.definir_timestamp_da_indireta(false);
    esperar_a_bvh(&mut r, &camera, &o);
    let faixas = faixas_dos_quadros_parados(&mut r, &camera, &o, 1024, 768, 30);
    assert!(
        faixas.iter().all(|&f| f >= 2),
        "a cena pesada voltou à passada inteira: {faixas:?}"
    );
    let d = r.diagnostico_da_indireta();
    assert_eq!(d.faixas_por_passada, *faixas.last().expect("quadros"));
    // O custo mostrado é o da passada **inteira** (até 1 s no lavapipe a 1024 x 768), não o de uma faixa.
    let ms = d.ms_por_passada.expect("custo medido pela parede");
    assert!(ms > ORCAMENTO_MS_DA_VISTA, "{ms} ms por passada: {d:?}");
}

const ORCAMENTO_MS_DA_VISTA: f64 = vista3d::realista::indireta::orcamento::ORCAMENTO_MS;

/// I5 da revisão do PR 51: com timestamp numa placa lenta, as faixas de 7,5 ms deixavam o custo fixo
/// do quadro dominar (no lavapipe, a 1024 x 768, 0,8 amostra/s contra 2,5 com passadas inteiras). A
/// faixa passa a custar pelo menos o dobro do custo fixo medido: a vazão com faixas automáticas não
/// cai abaixo de 70 % da de passadas inteiras.
#[test]
fn com_timestamp_numa_placa_lenta_as_faixas_nao_perdem_a_vazao_das_passadas_inteiras() {
    let (_g, a) = precisa_de_compute!();
    pula_na_placa_simulada_do_windows!(a);
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 100_000);
    let (largura, altura) = (640, 480);
    let janela = Duration::from_secs(14);
    let taxa = |faixas_forcadas: Option<u32>| {
        let mut r = renderizador(a, cornell_de_teste(), &camera);
        r.forcar_as_faixas_da_indireta(faixas_forcadas);
        esperar_a_bvh(&mut r, &camera, &o);
        r.definir_camera_parada(true);
        // Aquece (reinício e medidas) e conta o que sai numa janela de tempo fixa.
        for _ in 0..6 {
            quadro_em(&mut r, &camera, &o, largura, altura);
        }
        let (antes, t) = (r.amostras_indiretas(), Instant::now());
        let mut faixas = Vec::new();
        while t.elapsed() < janela {
            quadro_em(&mut r, &camera, &o, largura, altura);
            faixas.push(r.faixas_da_indireta_por_passada());
        }
        let n = r.amostras_indiretas() - antes;
        (f64::from(n) / t.elapsed().as_secs_f64(), faixas)
    };
    let (inteiras, _) = taxa(Some(1));
    let (automatico, faixas) = taxa(None);
    let maior = faixas.iter().copied().max().unwrap_or(1);
    eprintln!(
        "amostras/s: passadas inteiras {inteiras:.2}, faixas automáticas {automatico:.2} (até {maior} faixas)"
    );
    assert!(maior >= 2, "o teste não exercitou as faixas: {faixas:?}");
    assert!(
        automatico >= 0.7 * inteiras,
        "as faixas automáticas perdem vazão: {automatico:.2} contra {inteiras:.2} amostras/s ({faixas:?})"
    );
}

/// I5b da revisão do PR 51 (mutação "custo fixo do quadro sempre zero"): com timestamp numa placa
/// lenta (lavapipe, 1024 x 768, com a leitura da imagem a cada quadro) a parede passa de 33 ms
/// com o compute de uma ou duas faixas, e a política tem de **aprender** esse custo fixo (parede
/// menos compute) e fazer a faixa custar pelo menos o triplo dele: o número de faixas fica abaixo do
/// que o custo-alvo fixo de 7,5 ms daria (`custo / 7,5`, dezenas de faixas). Sem aprender o custo fixo, a vazão
/// medida em `...nao_perdem_a_vazao...` é só ruído; este teste é determinístico no que importa
/// (o custo fixo ser medido e usado), não na taxa.
#[test]
fn com_timestamp_numa_placa_lenta_a_politica_aprende_o_custo_fixo_do_quadro_e_o_usa() {
    let (_g, a) = precisa_de_compute!();
    pula_na_placa_simulada_do_windows!(a);
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 100_000);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    r.definir_camera_parada(true);
    let mut fixo = None;
    let mut faixas = Vec::new();
    let limite = Instant::now() + Duration::from_secs(40);
    while Instant::now() < limite {
        quadro_em(&mut r, &camera, &o, 1024, 768);
        fixo = r.custo_fixo_da_indireta_ms();
        faixas.push(r.faixas_da_indireta_por_passada());
        if fixo.is_some_and(|f| f > 10.0) && faixas.len() > 12 {
            break;
        }
    }
    let fixo = fixo.unwrap_or(0.0);
    assert!(
        fixo > 10.0,
        "o custo fixo do quadro não foi aprendido: {fixo:.1} ms ({faixas:?})"
    );
    let ultimas = &faixas[faixas.len().saturating_sub(4)..];
    assert!(
        ultimas.iter().all(|&f| (2..=16).contains(&f)),
        "com o custo fixo de {fixo:.1} ms a faixa devia custar o triplo dele (poucas faixas, não as ~40 \
         de 7,5 ms): {faixas:?}"
    );
}

/// V3: ao mudar as faixas por passada (a unidade do lote) o lote do quadro anterior vale na unidade
/// nova. Passadas inteiras crescem o lote até o teto do quadro; ao passar a 5 faixas por passada, o
/// lote do quadro seguinte é o do anterior vezes 5 (até o dobro disso), e não "o anterior" lido em
/// faixas (que o faria recomeçar de 1 a 2 faixas por quadro).
#[test]
fn ao_mudar_as_faixas_por_passada_o_lote_do_quadro_anterior_vale_na_unidade_nova() {
    let (_g, a) = precisa_de_compute!();
    let camera = camera_para_fora_do_cornell();
    let o = opcoes_cornell(true, 100_000);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    r.forcar_as_faixas_da_indireta(Some(1));
    esperar_a_bvh(&mut r, &camera, &o);
    r.definir_camera_parada(true);
    // Passadas inteiras e baratas: o lote dobra até chegar a 8 ou mais.
    let mut lote_antes = 0;
    for _ in 0..40 {
        quadro(&mut r, &camera, &o);
        lote_antes = r.diagnostico_da_indireta().passadas_no_quadro;
        if lote_antes >= 8 {
            break;
        }
    }
    assert!(lote_antes >= 8, "o lote não cresceu: {lote_antes}");
    r.forcar_as_faixas_da_indireta(Some(5));
    quadro(&mut r, &camera, &o);
    let d = r.diagnostico_da_indireta();
    assert_eq!(d.faixas_por_passada, 5, "{d:?}");
    // Sem reescalar o lote seria no máximo 2 × `lote_antes` (em faixas); reescalado, até 10 ×.
    assert!(
        d.passadas_no_quadro > 3 * lote_antes,
        "lote em faixas {} depois de {lote_antes} passadas inteiras: a unidade não foi reescalada",
        d.passadas_no_quadro
    );
}

/// V7 e V8: com faixas, o diagnóstico continua em passadas inteiras (custo da passada, não da faixa)
/// e a taxa de amostras por segundo conta as faixas por passada.
#[test]
fn o_diagnostico_em_faixas_mostra_o_custo_da_passada_inteira_e_a_taxa_certa() {
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let o = opcoes_cornell(true, 100_000);
    let (largura, altura) = (320, 240);
    let faixas = 5;
    let rodar = |forcadas: u32| {
        let mut r = renderizador(a, cornell_de_teste(), &camera);
        r.forcar_as_faixas_da_indireta(Some(forcadas));
        esperar_a_bvh(&mut r, &camera, &o);
        r.definir_camera_parada(true);
        for _ in 0..8 {
            quadro_em(&mut r, &camera, &o, largura, altura);
        }
        let (antes, t) = (r.amostras_indiretas(), Instant::now());
        let mut custos = Vec::new();
        while t.elapsed() < Duration::from_secs(6) {
            quadro_em(&mut r, &camera, &o, largura, altura);
            if let Some(ms) = r.diagnostico_da_indireta().ms_por_passada {
                custos.push(ms);
            }
        }
        let medida = f64::from(r.amostras_indiretas() - antes) / t.elapsed().as_secs_f64();
        let d = r.diagnostico_da_indireta();
        custos.sort_by(f64::total_cmp);
        (custos[custos.len() / 2], medida, d)
    };
    let (custo_inteiro, _, _) = rodar(1);
    let (custo_faixas, medida, d) = rodar(faixas);
    assert_eq!(d.faixas_por_passada, faixas, "{d:?}");
    // O custo mostrado é o da passada inteira: perto do das passadas inteiras (uma faixa custaria
    // 1/5 disso).
    let razao = custo_faixas / custo_inteiro;
    assert!(
        (0.5..=2.5).contains(&razao),
        "custo por passada {custo_faixas:.2} ms em faixas contra {custo_inteiro:.2} ms inteiras"
    );
    // A taxa que a vista mostra é a das amostras inteiras por segundo (não a das faixas).
    let taxa = d.amostras_por_segundo.expect("taxa");
    assert!(
        (0.4..=2.5).contains(&(taxa / medida)),
        "a vista diz {taxa:.2} amostras/s e o relógio mediu {medida:.2}"
    );
}

// ---------------------------------------------------------------------------------------------
// B3 desempenho 2, P2: os rebatimentos da prévia
// ---------------------------------------------------------------------------------------------

#[test]
fn o_padrao_liga_a_indireta_e_sem_compute_a_vista_e_a_da_fase_a_sem_nada_na_placa() {
    // M8: com `luz_indireta` ligada por padrão, a placa sem compute (ou os limites pequenos
    // demais) segue exatamente como a fase A: nenhum erro, nenhuma BVH nem alvo na placa, e a
    // imagem é a de quem pediu a fase A com a opção desligada.
    let (_g, a) = precisa_de_compute!();
    assert!(OpcoesRealista::default().luz_indireta);
    let camera = camera_do_cornell();
    let mut ligada = opcoes_do_cornell(qualidade());
    ligada.luz_indireta = OpcoesRealista::default().luz_indireta;
    ligada.amostras_indireta_maximas = 8;
    let mut desligada = ligada.clone();
    desligada.luz_indireta = false;
    let sem_compute = || Capacidades {
        compute: false,
        limite_de_binding: 0,
        ..Capacidades::completas()
    };
    let novo = |a: &DispositivoAberto| {
        let mut r = Renderizador::novo_com_capacidades(&a.dispositivo, &a.fila, sem_compute());
        r.definir_cena(Arc::new(cornell_de_teste()), camera.alvo);
        r.definir_camera_parada(true);
        r
    };
    let mut r = novo(a);
    let mut referencia = novo(a);
    let (mut imagem, mut fase_a) = (None, None);
    for _ in 0..6 {
        imagem = Some(quadro(&mut r, &camera, &ligada));
        fase_a = Some(quadro(&mut referencia, &camera, &desligada));
        assert!(
            matches!(r.estado_da_indireta(), EstadoDaIndireta::Indisponivel(_)),
            "{:?}",
            r.estado_da_indireta()
        );
        assert_eq!(referencia.estado_da_indireta(), EstadoDaIndireta::Desligada);
        assert!(!r.pede_novo_quadro());
    }
    assert_eq!(r.memoria_realista().expect("memória").indireta, 0);
    assert_eq!(r.amostras_indiretas(), 0);
    confere_quase_iguais(
        "sem compute com a indireta ligada contra a fase A",
        &imagem.expect("quadros"),
        &fase_a.expect("quadros"),
    );
}

#[test]
fn a_exportacao_em_bloco_unico_e_qualidade_de_navegacao_nao_roda_a_indireta() {
    // Revisão do PR 65, A1: com o padrão ligado, uma exportação de bloco único em qualidade de
    // navegação (1 amostra, sem janela, sem `imagem_final`) parecia uma vista de navegação para
    // `planejar_indireta`: montava a BVH em thread, aquecia os pipelines e deixava o estado em
    // `MontandoBvh`. A exportação nunca roda a indireta: o estado fica `Desligada`, nada ocupa a
    // placa e nenhuma BVH é montada.
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let mut o = opcoes_do_cornell(qualidade());
    o.luz_indireta = OpcoesRealista::default().luz_indireta;
    assert!(o.luz_indireta, "o padrão liga a indireta");
    assert_eq!(o.qualidade.amostras_antisserrilhado, 1);
    assert!(!o.qualidade.imagem_final);
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    let pedido = PedidoExportacao::nova(160, 120, &o);
    let imagem = r
        .exportar_imagem(&camera, &pedido, None)
        .expect("exportação");
    assert_eq!(
        (imagem.largura, imagem.altura, imagem.blocos),
        (160, 120, 1)
    );
    assert_eq!(r.estado_da_indireta(), EstadoDaIndireta::Desligada);
    // Dá tempo a uma BVH que (por engano) tivesse sido pedida: nenhuma chega à placa.
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(r.estado_da_indireta(), EstadoDaIndireta::Desligada);
    assert_eq!(r.envios_da_bvh_feitos_da_indireta(), 0);
    assert_eq!(r.memoria_realista().map_or(0, |m| m.indireta), 0);
    // Na vista, logo depois, a indireta volta a valer: só a exportação a recusava.
    quadro(&mut r, &camera, &o);
    assert_ne!(r.estado_da_indireta(), EstadoDaIndireta::Desligada);
}

#[test]
fn a_previa_usa_3_rebatimentos_como_a_referencia_da_cpu() {
    // Decisão do Felipe (2026-12-09), medida no Vulkan: a prévia passou de 2 para 3.
    assert_eq!(OpcoesRealista::default().rebatimentos_da_previa, 3);
    assert_eq!(OpcoesCaminho::default().rebatimentos, 3);
}

/// A luminância média da imagem parada da cozinha (160 x 120, `teto` amostras) com `k`
/// rebatimentos na vista, e a média (linear, antes da curva de tom) do que a luz indireta soma ao
/// HDR (a composição menos a fase A sem ambiente).
fn luminancia_da_cozinha_com(a: &DispositivoAberto, k: u32, teto: u32) -> (f64, f64) {
    let camera = camera_da_cozinha();
    let mut o = opcoes_da_cozinha(10.0, qualidade());
    o.resolucao_da_indireta = ResolucaoDaIndireta::Cheia;
    o.luz_indireta = true;
    o.amostras_indireta_maximas = teto;
    o.rebatimentos_da_previa = k;
    let mut r = renderizador(a, cozinha_de_teste(), &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    let imagem = luminancia_media(&acumular_ate_o_teto(&mut r, &camera, &o));
    let c = r.ler_composicao_da_indireta().expect("composição");
    let termo: f64 = c
        .hdr
        .iter()
        .zip(&c.cache_b)
        .map(|(h, b)| f64::from(h[0] + h[1] + h[2] - b[0] - b[1] - b[2]))
        .sum::<f64>()
        / (3 * c.hdr.len()) as f64;
    (imagem, termo)
}

#[test]
fn cada_rebatimento_a_mais_clareia_a_cozinha_e_o_terceiro_pesa_pouco() {
    // O número vai para a especificação (diferença de luminância contra 4 rebatimentos); aqui o que
    // não pode mudar: a vista obedece a opção (mais rebatimentos, mais luz) e o 3º e o 4º
    // rebatimentos pesam pouco contra o 2º. A prévia usa 3 por decisão do Felipe (2026-12-09);
    // o teste continua garantindo a ordem e o limite do 2º.
    let (_g, a) = precisa_de_compute!();
    let medidas: Vec<(f64, f64)> = (1..=4)
        .map(|k| luminancia_da_cozinha_com(a, k, 64))
        .collect();
    let l: Vec<f64> = medidas.iter().map(|m| m.0).collect();
    let t: Vec<f64> = medidas.iter().map(|m| m.1).collect();
    eprintln!(
        "cozinha, com 1 a 4 rebatimentos: luminância da imagem {l:.4?} (2 contra 4: {:.1} %, 3 contra 4: {:.1} %); \
         termo indireto linear {t:.5?} (2 contra 4: {:.1} %, 3 contra 4: {:.1} %)",
        (l[1] / l[3] - 1.0) * 100.0,
        (l[2] / l[3] - 1.0) * 100.0,
        (t[1] / t[3] - 1.0) * 100.0,
        (t[2] / t[3] - 1.0) * 100.0
    );
    assert!(l[0] < l[1] && l[1] < l[2] && l[2] < l[3], "{l:?}");
    assert!(t[0] < t[1] && t[1] < t[2] && t[2] < t[3], "{t:?}");
    assert!(
        l[1] > 0.92 * l[3],
        "2 rebatimentos perdem mais de 8 % do brilho de 4: {l:?}"
    );
}

#[test]
fn mudar_os_rebatimentos_da_previa_com_a_camera_parada_reinicia_a_acumulacao() {
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let mut o = opcoes_cornell(true, 16);
    o.rebatimentos_da_previa = 2;
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    esperar_a_bvh(&mut r, &camera, &o);
    acumular_ate_o_teto(&mut r, &camera, &o);
    assert_eq!(r.amostras_indiretas(), 16);
    o.rebatimentos_da_previa = 3;
    quadro(&mut r, &camera, &o);
    assert!(
        r.amostras_indiretas() < 16,
        "a acumulação com 2 rebatimentos não pode continuar com 3: {} amostras",
        r.amostras_indiretas()
    );
}

// ---------------------------------------------------------------------------------------------
// B3 desempenho 2, P3: não compor quando não há amostra nova
// ---------------------------------------------------------------------------------------------

#[test]
fn parada_no_teto_a_vista_reaproveita_a_imagem_composta_e_nao_recompoe() {
    let (_g, a) = precisa_de_compute!();
    for res in resolucoes() {
        let camera = camera_do_cornell();
        let o = opcoes_cornell_em(true, 8, res);
        let mut r = renderizador(a, cornell_de_teste(), &camera);
        esperar_a_bvh(&mut r, &camera, &o);
        // O tempo da mistura fora da conta: o peso depende só das amostras.
        r.fixar_o_tempo_da_mistura_da_indireta(Some(1.0e6));
        let img = acumular_ate_o_teto(&mut r, &camera, &o);
        assert_eq!(r.amostras_indiretas(), 8);
        let composicoes = r.composicoes_da_indireta();
        assert!(
            composicoes >= 2,
            "durante a acumulação cada amostra nova compõe"
        );
        for _ in 0..4 {
            let mais = quadro(&mut r, &camera, &o);
            confere_iguais("quadro parado no teto", &mais, &img);
        }
        assert_eq!(
            r.composicoes_da_indireta(),
            composicoes,
            "quadros parados sem amostra nova recompuseram a imagem"
        );
    }
}

#[test]
fn depois_de_um_quadro_em_movimento_a_imagem_composta_nao_e_reaproveitada() {
    // A câmera se mexe (a vista é a fase A, que escreve nos mesmos alvos) e volta ao mesmo ponto:
    // a chave do quadro é a mesma e a acumulação continua, mas o HDR dos alvos já não é a imagem
    // composta. O quadro que para de novo a refaz, e a imagem é a de antes.
    let (_g, a) = precisa_de_compute!();
    for res in resolucoes() {
        let camera = camera_do_cornell();
        let o = opcoes_cornell_em(true, 8, res);
        let mut r = renderizador(a, cornell_de_teste(), &camera);
        esperar_a_bvh(&mut r, &camera, &o);
        r.fixar_o_tempo_da_mistura_da_indireta(Some(1.0e6));
        let img = acumular_ate_o_teto(&mut r, &camera, &o);
        let composicoes = r.composicoes_da_indireta();
        r.definir_camera_parada(false);
        let movimento = quadro(&mut r, &camera, &o);
        assert_ne!(
            movimento.dados, img.dados,
            "em movimento a vista é a fase A"
        );
        assert_eq!(r.composicoes_da_indireta(), composicoes);
        r.definir_camera_parada(true);
        let de_novo = quadro(&mut r, &camera, &o);
        assert_eq!(r.composicoes_da_indireta(), composicoes + 1);
        confere_iguais("parada de novo no mesmo ponto", &de_novo, &img);
    }
}

#[test]
fn em_faixas_so_a_amostra_que_fecha_recompoe_e_a_imagem_nao_muda_entre_elas() {
    // Um quadro grande para o lavapipe (cada amostra leva vários quadros, em faixas).
    let (_g, a) = precisa_de_compute!();
    for res in resolucoes() {
        let camera = camera_do_cornell();
        let (l, h) = (480, 360);
        // Passando das 8 amostras da mistura o peso é 1: só a contagem de amostras diz que a imagem mudou.
        let o = opcoes_cornell_em(true, 10, res);
        let mut r = renderizador(a, cornell_de_teste(), &camera);
        esperar_a_bvh(&mut r, &camera, &o);
        r.fixar_o_tempo_da_mistura_da_indireta(Some(1.0e6));
        r.forcar_as_faixas_da_indireta(Some(8));
        r.definir_camera_parada(true);
        let mut anterior = quadro_em(&mut r, &camera, &o, l, h);
        let (mut amostras, mut composicoes) = (r.amostras_indiretas(), r.composicoes_da_indireta());
        let mut sem_amostra_nova = 0;
        for _ in 0..200 {
            if !r.pede_novo_quadro() {
                break;
            }
            let img = quadro_em(&mut r, &camera, &o, l, h);
            let (a1, c1) = (r.amostras_indiretas(), r.composicoes_da_indireta());
            if a1 == amostras {
                sem_amostra_nova += 1;
                assert_eq!(c1, composicoes, "uma faixa que não fechou amostra recompôs");
                confere_iguais("entre amostras", &img, &anterior);
            } else {
                assert_eq!(c1, composicoes + 1, "a amostra nova tem de recompor");
            }
            (amostras, composicoes, anterior) = (a1, c1, img);
        }
        assert_eq!(r.amostras_indiretas(), 10);
        assert!(
            sem_amostra_nova >= 3,
            "com 8 faixas por passada deveria haver quadros sem amostra nova ({sem_amostra_nova})"
        );
    }
}

#[test]
fn a_imagem_composta_so_e_reaproveitada_com_o_mesmo_peso_da_mistura() {
    // Mesmas amostras, mas a mistura com a fase A anda com o tempo (`min(amostras / 8, ms / 300)`):
    // o peso mudou, a imagem mudou, e a composição tem de ser refeita.
    let (_g, a) = precisa_de_compute!();
    for res in resolucoes() {
        let camera = camera_do_cornell();
        let o = opcoes_cornell_em(true, 8, res);
        let mut r = renderizador(a, cornell_de_teste(), &camera);
        esperar_a_bvh(&mut r, &camera, &o);
        r.fixar_o_tempo_da_mistura_da_indireta(Some(1.0e6));
        let completa = acumular_ate_o_teto(&mut r, &camera, &o);
        let c0 = r.composicoes_da_indireta();
        // O tempo da mistura volta a 150 ms (peso 0,5): outra imagem.
        r.fixar_o_tempo_da_mistura_da_indireta(Some(150.0));
        let meio = quadro(&mut r, &camera, &o);
        assert_eq!(r.composicoes_da_indireta(), c0 + 1);
        assert_ne!(meio.dados, completa.dados, "o peso mudou e a imagem não");
        // O mesmo peso no quadro seguinte: reaproveita.
        let igual = quadro(&mut r, &camera, &o);
        assert_eq!(r.composicoes_da_indireta(), c0 + 1);
        confere_iguais("mesmo peso", &igual, &meio);
        // E de volta ao peso 1: compõe de novo e a imagem é a completa.
        r.fixar_o_tempo_da_mistura_da_indireta(Some(1.0e6));
        let volta = quadro(&mut r, &camera, &o);
        assert_eq!(r.composicoes_da_indireta(), c0 + 2);
        confere_iguais("peso 1 de novo", &volta, &completa);
    }
}
