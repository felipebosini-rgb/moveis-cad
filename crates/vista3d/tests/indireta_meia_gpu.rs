//! A **meia resolução** da luz indireta (B3 desempenho 2, P1) de ponta a ponta no `Renderizador`:
//!
//! - o acumulador tem um pixel por bloco 2 x 2 e a composição reconstrói a luz de cada pixel
//!   cheio com um filtro guiado pela profundidade e pela normal do G-buffer cheio;
//! - em regiões planas a meia é estatisticamente a cheia; nas silhuetas e nas quinas a luz de um
//!   objeto não passa para o outro;
//! - a determinação do ponto de cada bloco e o hash são por (pixel da meia, amostra).
//!
//! Sem adaptador com compute cada teste avisa e passa; com `AXIORDOS_EXIGIR_GPU=1` a falta dele é
//! falha.

use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use vista3d::abertura::{DispositivoAberto, abrir_dispositivo};
use vista3d::exemplos::{
    camera_do_cornell, cornell_com_cubo_emissivo, cornell_de_teste, opcoes_do_cornell,
};
use vista3d::realista::render::compor_sintetico::{EntradaDaComposicao, compor_sintetico};
use vista3d::realista::{
    ComposicaoLida, EstadoDaIndireta, OpcoesRealista, QualidadeRealista, ResolucaoDaIndireta,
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

fn quadro(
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

fn esperar_a_bvh(r: &mut Renderizador, camera: &CameraVista, o: &OpcoesRealista, l: u32, a: u32) {
    let limite = Instant::now() + Duration::from_secs(120);
    loop {
        quadro(r, camera, o, l, a);
        match r.estado_da_indireta() {
            EstadoDaIndireta::MontandoBvh | EstadoDaIndireta::CompilandoPipelines => {}
            EstadoDaIndireta::Indisponivel(m) => panic!("luz indireta indisponível: {m}"),
            _ if r.pipelines_da_indireta_prontos() => return,
            _ => {}
        }
        assert!(Instant::now() < limite, "a BVH não saiu em 120 s");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn acumular_ate_o_teto(
    r: &mut Renderizador,
    camera: &CameraVista,
    o: &OpcoesRealista,
    l: u32,
    a: u32,
) -> ImagemCor {
    r.definir_camera_parada(true);
    r.fixar_o_tempo_da_mistura_da_indireta(Some(1.0e6));
    let mut img = quadro(r, camera, o, l, a);
    for _ in 0..4000 {
        if !r.pede_novo_quadro() {
            return img;
        }
        img = quadro(r, camera, o, l, a);
    }
    panic!("a acumulação não terminou: {:?}", r.estado_da_indireta());
}

fn qualidade() -> QualidadeRealista {
    let mut q = QualidadeRealista::navegacao();
    q.lado_textura = 128;
    q
}

fn opcoes(resolucao: ResolucaoDaIndireta, teto: u32) -> OpcoesRealista {
    let mut o = opcoes_do_cornell(qualidade());
    o.luz_indireta = true;
    o.amostras_indireta_maximas = teto;
    o.resolucao_da_indireta = resolucao;
    o
}

// ---------------------------------------------------------------------------------------------
// A reconstrução guiada, sem ruído: G-buffer e acumulador montados à mão
// ---------------------------------------------------------------------------------------------

/// Um quadro sintético: o que cada pixel é (profundidade, normal, albedo 1) e a luz (irradiância
/// demodulada) de cada pixel. O acumulador da meia é o que o compute escreveria: em cada bloco 2 x 2
/// a luz do pixel **mais próximo da câmera** (o primeiro, na ordem de leitura, em caso de empate).
struct Sintetico {
    largura: u32,
    altura: u32,
    profundidade: Vec<f32>,
    normal: Vec<[f32; 4]>,
    luz: Vec<f32>,
    /// Espelho planar (o compute não traça: o acumulador fica zero; a composição o deixa à fase A).
    espelho: Vec<bool>,
}

const SX: f64 = 500.0;
const SZ: f64 = 10_000.0;

impl Sintetico {
    fn novo(largura: u32, altura: u32, pixel: impl Fn(u32, u32) -> (f32, [f32; 3], f32)) -> Self {
        let n = (largura * altura) as usize;
        let mut q = Sintetico {
            largura,
            altura,
            profundidade: Vec::with_capacity(n),
            normal: Vec::with_capacity(n),
            luz: Vec::with_capacity(n),
            espelho: vec![false; n],
        };
        for y in 0..altura {
            for x in 0..largura {
                let (z, nm, e) = pixel(x, y);
                q.profundidade.push(z);
                q.normal.push([nm[0], nm[1], nm[2], 0.9]);
                q.luz.push(e);
            }
        }
        q
    }

    fn com_espelho(mut self, e: impl Fn(u32, u32) -> bool) -> Self {
        for y in 0..self.altura {
            for x in 0..self.largura {
                self.espelho[(y * self.largura + x) as usize] = e(x, y);
            }
        }
        self
    }

    fn acumulador_da_meia(&self) -> (Vec<f32>, u32, u32) {
        let (aw, ah) = (self.largura.div_ceil(2), self.altura.div_ceil(2));
        let mut acc = vec![0.0f32; (aw * ah * 6) as usize];
        for by in 0..ah {
            for bx in 0..aw {
                let (mut melhor, mut z) = (None, 2.0f32);
                for k in 0..4u32 {
                    let (x, y) = (2 * bx + (k & 1), 2 * by + (k >> 1));
                    if x < self.largura && y < self.altura {
                        let zq = self.profundidade[(y * self.largura + x) as usize];
                        if zq < z {
                            z = zq;
                            melhor = Some((y * self.largura + x) as usize);
                        }
                    }
                }
                if let Some(i) = melhor.filter(|&i| z < 1.0 && !self.espelho[i]) {
                    let o = ((by * aw + bx) * 6) as usize;
                    acc[o..o + 3].fill(self.luz[i]);
                }
            }
        }
        (acc, aw, ah)
    }

    fn acumulador_cheio(&self) -> (Vec<f32>, u32, u32) {
        let mut acc = vec![0.0f32; (self.largura * self.altura * 6) as usize];
        for (i, e) in self.luz.iter().enumerate() {
            acc[i * 6..i * 6 + 3].fill(*e);
        }
        (acc, self.largura, self.altura)
    }

    fn compor(&self, a: &DispositivoAberto, meia: bool) -> Vec<[f32; 4]> {
        self.compor_com_fase_a(a, meia, 0.0)
    }

    /// Como `compor`, com a fase A (o `cache_a`) valendo `fase_a` em todo pixel: para distinguir o
    /// pixel que a composição deixa à fase A do que ela cobre com luz indireta (peso 1).
    fn compor_com_fase_a(&self, a: &DispositivoAberto, meia: bool, fase_a: f32) -> Vec<[f32; 4]> {
        let n = (self.largura * self.altura) as usize;
        let base: Vec<[f32; 4]> = self
            .espelho
            .iter()
            .map(|e| [1.0, 1.0, 1.0, if *e { -1.0 } else { 0.0 }])
            .collect();
        let zeros = vec![[0.0f32; 4]; n];
        let fase_a = vec![[fase_a, fase_a, fase_a, 1.0]; n];
        let (acc, aw, ah) = if meia {
            self.acumulador_da_meia()
        } else {
            self.acumulador_cheio()
        };
        let m = |sx: f64, sy: f64, sz: f64| {
            [
                sx, 0.0, 0.0, 0.0, 0.0, sy, 0.0, 0.0, 0.0, 0.0, sz, 0.0, 0.0, 0.0, 0.0, 1.0,
            ]
        };
        compor_sintetico(
            &a.dispositivo,
            &a.fila,
            &EntradaDaComposicao {
                largura: self.largura,
                altura: self.altura,
                profundidade: &self.profundidade,
                normal_rugosidade: &self.normal,
                base_metalico: &base,
                cache_a: &fase_a,
                cache_b: &zeros,
                acumulador: &acc,
                largura_do_acumulador: aw,
                altura_do_acumulador: ah,
                meia,
                amostras: 1,
                exposicao: 1.0,
                peso: 1.0,
                recorte_para_o_mundo: m(
                    SX,
                    SX * f64::from(self.altura) / f64::from(self.largura),
                    SZ,
                ),
            },
        )
    }

    /// O maior desvio relativo entre o que a composição deu e a luz do próprio pixel, e onde.
    fn maior_desvio(&self, hdr: &[[f32; 4]]) -> (f32, (u32, u32)) {
        let mut pior = (0.0f32, (0, 0));
        for y in 0..self.altura {
            for x in 0..self.largura {
                let i = (y * self.largura + x) as usize;
                if self.profundidade[i] >= 1.0 || self.espelho[i] {
                    continue;
                }
                for canal in &hdr[i][..3] {
                    let d = (canal - self.luz[i]).abs() / self.luz[i].max(1e-3);
                    if d > pior.0 {
                        pior = (d, (x, y));
                    }
                }
            }
        }
        pior
    }
}

const PERTO: f32 = 0.3;
const LONGE: f32 = 0.7;
const PARA_A_CAMERA: [f32; 3] = [0.0, 0.0, 1.0];

#[test]
fn a_luz_de_um_objeto_nao_passa_para_o_outro_pela_silhueta() {
    // O objeto da frente (luz 8) e a parede do fundo (luz 1), de mesma normal: só a profundidade as
    // separa. Todo alinhamento da borda com a grade de blocos 2 x 2, e o objeto dos dois lados.
    let (_g, a) = precisa_de_compute!();
    for x0 in 9..=16u32 {
        for perto_na_esquerda in [true, false] {
            let q = Sintetico::novo(32, 24, |x, _| {
                let perto = (x < x0) == perto_na_esquerda;
                if perto {
                    (PERTO, PARA_A_CAMERA, 8.0)
                } else {
                    (LONGE, PARA_A_CAMERA, 1.0)
                }
            });
            let (d, onde) = q.maior_desvio(&q.compor(a, true));
            assert!(
                d < 3e-3,
                "borda em x = {x0}, objeto perto {}: o pixel {onde:?} saiu {:.1} % errado",
                if perto_na_esquerda {
                    "à esquerda"
                } else {
                    "à direita"
                },
                d * 100.0
            );
        }
    }
    // E a borda horizontal (blocos de linhas).
    for y0 in 9..=14u32 {
        let q = Sintetico::novo(32, 24, |_, y| {
            if y < y0 {
                (PERTO, PARA_A_CAMERA, 8.0)
            } else {
                (LONGE, PARA_A_CAMERA, 1.0)
            }
        });
        let (d, onde) = q.maior_desvio(&q.compor(a, true));
        assert!(
            d < 3e-3,
            "borda em y = {y0}: o pixel {onde:?} saiu {:.1} % errado",
            d * 100.0
        );
    }
}

#[test]
fn a_luz_de_uma_superficie_nao_passa_para_a_outra_pela_quina() {
    // Duas superfícies na mesma profundidade (uma quina de 90°): a profundidade e o plano não as
    // separam, só a normal.
    let (_g, a) = precisa_de_compute!();
    for x0 in 9..=16u32 {
        let q = Sintetico::novo(32, 24, |x, _| {
            if x < x0 {
                (0.5, [0.0, 0.0, 1.0], 8.0)
            } else {
                (0.5, [1.0, 0.0, 0.0], 1.0)
            }
        });
        let (d, onde) = q.maior_desvio(&q.compor(a, true));
        assert!(
            d < 3e-3,
            "quina em x = {x0}: o pixel {onde:?} saiu {:.1} % errado",
            d * 100.0
        );
    }
}

#[test]
fn uma_quina_de_45_graus_deixa_passar_menos_de_2_por_cento_da_outra_face() {
    // Duas faces na mesma profundidade a 45° uma da outra: o cosseno entre as normais é 0,707 e
    // elevado à 16 pesa 0,4 %. A fração da diferença entre as luzes (8 e 1) que vaza para cada
    // lado fica abaixo de 2 %.
    let (_g, a) = precisa_de_compute!();
    let r = std::f32::consts::FRAC_1_SQRT_2;
    for x0 in 9..=16u32 {
        let q = Sintetico::novo(32, 24, |x, _| {
            if x < x0 {
                (0.5, [0.0, 0.0, 1.0], 8.0)
            } else {
                (0.5, [r, 0.0, r], 1.0)
            }
        });
        let hdr = q.compor(a, true);
        for y in 0..24u32 {
            for x in 0..32u32 {
                let i = (y * 32 + x) as usize;
                let (proprio, outro) = if x < x0 { (8.0f32, 1.0f32) } else { (1.0, 8.0) };
                let vazou = (hdr[i][0] - proprio).abs() / (outro - proprio).abs();
                assert!(
                    vazou < 0.02,
                    "quina de 45° em x = {x0}: ({x},{y}) vazou {:.1} %",
                    vazou * 100.0
                );
            }
        }
    }
}

#[test]
fn um_espelho_rente_a_parede_nao_apaga_a_luz_da_parede() {
    // O compute não traça o espelho planar (o bloco cujo ponto mais próximo é do espelho fica em
    // zero): a parede que divide o bloco com ele não pode receber esse zero.
    let (_g, a) = precisa_de_compute!();
    for x0 in 9..=16u32 {
        let q =
            Sintetico::novo(32, 24, |_, _| (0.5, PARA_A_CAMERA, 3.0)).com_espelho(|x, _| x < x0);
        let (d, onde) = q.maior_desvio(&q.compor(a, true));
        assert!(
            d < 3e-3,
            "espelho até x = {x0}: o pixel {onde:?} saiu {:.1} % errado",
            d * 100.0
        );
    }
}

#[test]
fn uma_feicao_de_um_pixel_de_largura_fica_com_a_luz_do_proprio_bloco() {
    let (_g, a) = precisa_de_compute!();
    for x0 in [13u32, 14] {
        let q = Sintetico::novo(32, 24, |x, _| {
            if x == x0 {
                (PERTO, PARA_A_CAMERA, 4.0)
            } else {
                (LONGE, PARA_A_CAMERA, 1.0)
            }
        });
        let (d, onde) = q.maior_desvio(&q.compor(a, true));
        assert!(
            d < 3e-3,
            "linha em x = {x0}: o pixel {onde:?} saiu {:.1} % errado",
            d * 100.0
        );
    }
}

#[test]
fn num_plano_inclinado_a_reconstrucao_reproduz_a_rampa_de_luz_sem_degraus() {
    // Região plana: a profundidade varia (plano inclinado), a normal é a do plano e a luz é uma
    // rampa linear em x. A reconstrução é a interpolação bilinear dos blocos, que reproduz a rampa
    // (a menos do ponto de cada bloco, meio pixel fora do centro, e dos pixels da borda do quadro,
    // onde o bloco de fora não existe).
    let (_g, a) = precisa_de_compute!();
    let (l, h) = (40u32, 24u32);
    // z_ndc = 0,3 + 0,004 x: no mundo z = SZ z e x = SX ndc_x, ndc_x = 2 (x + 0,5) / l - 1.
    let m = SZ * 0.004 * f64::from(l) / (2.0 * SX);
    let norma = (m * m + 1.0).sqrt();
    let normal = [(-m / norma) as f32, 0.0, (1.0 / norma) as f32];
    let q = Sintetico::novo(l, h, |x, _| {
        (0.3 + 0.004 * x as f32, normal, 2.0 + 0.1 * (x as f32 + 0.5))
    });
    let hdr = q.compor(a, true);
    // O ponto de cada bloco é o mais próximo da câmera (aqui, o da esquerda), meio pixel fora do
    // centro do bloco: a rampa sai deslocada de no máximo meio pixel (0,05 de luz), sem degraus.
    let mut maior = 0.0f32;
    for y in 0..h {
        for x in 3..l - 3 {
            let i = (y * l + x) as usize;
            for canal in &hdr[i][..3] {
                maior = maior.max((canal - q.luz[i]).abs());
            }
            let seguinte = hdr[i + 1][0] - hdr[i][0];
            assert!(
                (-0.01..=0.2).contains(&seguinte),
                "degrau em ({x},{y}): passo {seguinte} (a rampa anda 0,1 por pixel)"
            );
        }
    }
    assert!(
        maior < 0.06,
        "a rampa saiu {maior} de luz fora do lugar (o limite é 0,06)"
    );
    // Nas bordas do quadro (o bloco de fora é o do próprio lado) a luz continua dentro da rampa.
    for y in 0..h {
        for x in [0, 1, l - 2, l - 1] {
            let i = (y * l + x) as usize;
            assert!(
                (hdr[i][0] - q.luz[i]).abs() < 0.25,
                "borda ({x},{y}): {} contra {}",
                hdr[i][0],
                q.luz[i]
            );
        }
    }
}

#[test]
fn com_a_resolucao_cheia_a_composicao_e_a_de_sempre() {
    // `meia = false`: o acumulador é lido pixel a pixel, sem filtro: o mesmo valor, qualquer que
    // seja a vizinhança (aqui, luz diferente em cada pixel).
    let (_g, a) = precisa_de_compute!();
    let q = Sintetico::novo(32, 24, |x, y| {
        let e = 1.0 + ((x * 7 + y * 13) % 17) as f32;
        (0.3 + 0.01 * (x % 5) as f32, PARA_A_CAMERA, e)
    });
    let hdr = q.compor(a, false);
    for (i, h) in hdr.iter().enumerate() {
        for canal in &h[..3] {
            assert!(
                (canal - q.luz[i]).abs() <= 2e-3 * q.luz[i],
                "pixel {i}: {canal} contra {}",
                q.luz[i]
            );
        }
    }
}

#[test]
fn o_ponto_do_bloco_e_escolhido_pelo_mesmo_codigo_no_compute_e_na_composicao() {
    // O compute traça o ponto mais próximo de cada bloco e a composição o reencontra: são duas
    // cópias da mesma função WGSL (não há como compartilhar código entre dois módulos), e uma
    // diferença entre elas dá luz de um ponto no outro. Confere o texto, letra a letra.
    let compute = include_str!("../src/realista/indireta/caminho.wgsl");
    let compor = include_str!("../src/realista/compor.wgsl");
    let corpo = |t: &str| -> String {
        let i = t.find("fn representante(").expect("a função existe");
        let f = &t[i..];
        let fim = f.find("\n}\n").expect("a função termina");
        f[..fim].to_string()
    };
    assert_eq!(corpo(compute), corpo(compor));
}

#[test]
fn uma_fresta_do_fundo_que_nenhum_bloco_tracou_fica_com_a_fase_a_e_nao_com_a_luz_da_frente() {
    // Revisão do PR 55, I1 (e a mutação W5). A fresta entre duas portas: o fundo (luz 1, mais longe)
    // aparece numa faixa de `w` pixels entre duas superfícies da frente (luz 8, de mesma normal). O
    // ponto de cada bloco 2 x 2 é o mais próximo da câmera: com 1 pixel (em qualquer x) ou 2
    // desalinhados com a grade, nenhum bloco traçou o fundo, e o melhor dos 4 era a luz da porta
    // (+700 %). Agora o pixel fica com a fase A (aqui 0,25), que é o ambiente sem a luz da porta; com
    // 2 alinhados ou 3 ou mais, um bloco o traçou e a luz é a do fundo.
    let (_g, a) = precisa_de_compute!();
    const FASE_A: f32 = 0.25;
    for w in [1u32, 2, 3, 4] {
        for x0 in 12..=15u32 {
            let q = Sintetico::novo(32, 24, |x, _| {
                if x >= x0 && x < x0 + w {
                    (LONGE, PARA_A_CAMERA, 1.0)
                } else {
                    (PERTO, PARA_A_CAMERA, 8.0)
                }
            });
            let hdr = q.compor_com_fase_a(a, true, FASE_A);
            // Algum bloco 2 x 2 da fresta tem o fundo como ponto mais próximo?
            let traçada = (x0..x0 + w).any(|x| {
                let b = x / 2;
                // o bloco inteiro (as duas colunas) está na fresta
                2 * b >= x0 && 2 * b + 1 < x0 + w
            });
            for x in x0..x0 + w {
                let v = hdr[(5 * 32 + x) as usize][0];
                let esperado = if traçada { 1.0 } else { FASE_A };
                assert!(
                    (v - esperado).abs() <= 3e-3 * esperado,
                    "fresta de {w} px em x0 = {x0}: o pixel {x} saiu {v} (esperado {esperado}; a luz \
                     da porta é 8)"
                );
            }
            // A frente continua com a luz dela.
            for x in (0..x0).chain(x0 + w..32) {
                let v = hdr[(5 * 32 + x) as usize][0];
                assert!(
                    (v - 8.0).abs() <= 3e-3 * 8.0,
                    "fresta de {w} px em x0 = {x0}: o pixel {x} da frente saiu {v}"
                );
            }
        }
    }
}

#[test]
fn um_degrau_de_poucas_pegadas_com_a_mesma_normal_nao_passa_luz() {
    // Revisão do PR 55, menor 1 (mutação W8). A porta 4 pegadas à frente do corpo do armário (18 mm
    // a 5 m em 1080p), as duas com a mesma normal: só a distância ao plano as separa. Com a tolerância
    // de 6 pegadas (e peso cheio até 3) passava 350 a 525 % da luz da porta para o corpo.
    let (_g, a) = precisa_de_compute!();
    let pegada = SX * 2.0 / 32.0;
    for pegadas in [4.0f64, 5.0, 8.0] {
        let dz = (pegadas * pegada / SZ) as f32;
        for x0 in 13..=14u32 {
            let q = Sintetico::novo(32, 24, |x, _| {
                if x < x0 {
                    (0.5 - dz, PARA_A_CAMERA, 8.0)
                } else {
                    (0.5, PARA_A_CAMERA, 1.0)
                }
            });
            let (d, onde) = q.maior_desvio(&q.compor(a, true));
            assert!(
                d < 3e-3,
                "degrau de {pegadas} pegadas em x = {x0}: o pixel {onde:?} saiu {:.1} % errado",
                d * 100.0
            );
        }
    }
}

#[test]
fn uma_borda_de_albedo_no_mesmo_plano_nao_cria_halo_de_luz_indireta() {
    // Revisão do PR 55, B1. Xadrez preto (12) e branco (235) coplanar na parede do fundo do Cornell.
    // O compute divide a radiância do caminho pelo albedo do representante e a composição multiplica
    // pelo do pixel: só cancela no termo difuso. O lobo especular do 1º vértice (F0 = 0,04 num
    // dielétrico) não depende do albedo; sem o peso de semelhança de albedo na reconstrução, o
    // pixel claro ao lado do preto herdava o especular dividido pelo albedo do preto: 4,09 vezes a
    // luz da cheia com rugosidade 0,15, 2,42 com 0,9. Mede a luz indireta somada (HDR menos a fase A
    // sem ambiente) na meia contra a cheia, em quatro classes de pixel do mesmo plano.
    let (_g, a) = precisa_de_compute!();
    for rug in [0.15f32, 0.9] {
        let (m, _, _) = compor_cena(a, cornell_com_xadrez(rug), ResolucaoDaIndireta::Meia, 256);
        let (c, _, _) = compor_cena(a, cornell_com_xadrez(rug), ResolucaoDaIndireta::Cheia, 256);
        let (l, h) = (L as i32, A as i32);
        let normal = |x: i32, y: i32| c.normal_rugosidade[(y * l + x) as usize];
        // (borda clara, borda escura, miolo claro, miolo escuro): (soma meia, soma cheia, pixels)
        let mut acc = [(0.0f64, 0.0f64, 0usize); 4];
        for y in 4..h - 4 {
            for x in 4..l - 4 {
                let a0 = albedo(&c, x, y);
                let n0 = normal(x, y);
                if n0[1].abs() < 0.99 {
                    continue; // só a parede do fundo (normal em y)
                }
                let (mut borda, mut plano) = (false, true);
                for dy in -2..=2 {
                    for dx in -2..=2 {
                        let n1 = normal(x + dx, y + dy);
                        if n0[0] * n1[0] + n0[1] * n1[1] + n0[2] * n1[2] < 0.99 {
                            plano = false;
                        }
                        let a1 = albedo(&c, x + dx, y + dy);
                        if dx.abs() <= 1 && dy.abs() <= 1 && (a1 > 4.0 * a0 || a0 > 4.0 * a1) {
                            borda = true;
                        }
                    }
                }
                if !plano {
                    continue;
                }
                let k = match (borda, a0 > 0.3) {
                    (true, true) => 0,
                    (true, false) => 1,
                    (false, true) => 2,
                    (false, false) => 3,
                };
                let i = (y * l + x) as usize;
                acc[k].0 += termo(&m, i);
                acc[k].1 += termo(&c, i);
                acc[k].2 += 1;
            }
        }
        for (k, nome) in ["borda clara", "borda escura", "miolo claro", "miolo escuro"]
            .iter()
            .enumerate()
        {
            let (sm, sc, n) = acc[k];
            assert!(
                n >= 20,
                "rugosidade {rug}, {nome}: só {n} pixels (a cena mudou?)"
            );
            let razao = sm / sc;
            assert!(
                (0.9..=1.1).contains(&razao),
                "rugosidade {rug}, {nome} ({n} px): a luz indireta da meia é {razao:.3} vezes a da cheia \
                 (esperado 1 +- 10 %)"
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// De ponta a ponta, no `Renderizador`
// ---------------------------------------------------------------------------------------------

fn cena_do_cubo_claro_na_frente_da_parede_escura() -> CenaVista {
    // Cubo emissivo (claro: albedo 0,83) na frente do fundo escuro (albedo 0,013): a luz que o fundo
    // recebe é maior que a que a frente do cubo recebe, e o albedo difere 60 vezes. Se o compute e a
    // composição não escolhessem o mesmo ponto de cada bloco, o fundo escuro dividiria a luz que a
    // frente do cubo multiplica (e a frente sairia ~60 vezes mais clara).
    let mut cena = cornell_com_cubo_emissivo(300.0);
    let id = cena.adicionar_aparencia(vista3d::Aparencia::opaca("Escuro", [30, 30, 30], 0.9, 0.0));
    for o in cena.objetos.iter_mut().filter(|o| o.nome == "Fundo") {
        o.malha = std::mem::take(&mut o.malha).com_aparencia(id);
    }
    cena
}

fn cornell_com_xadrez(rugosidade: f32) -> CenaVista {
    // A parede do fundo do Cornell (y = 2000 mm) refeita em 10 x 10 ladrilhos coplanares, preto
    // (12) e branco (235): bordas de albedo (20 vezes) sem nenhuma borda de geometria.
    let mut cena = cornell_de_teste();
    let escuro = cena.adicionar_aparencia(vista3d::Aparencia::opaca(
        "Escuro",
        [12, 12, 12],
        rugosidade,
        0.0,
    ));
    let claro = cena.adicionar_aparencia(vista3d::Aparencia::opaca(
        "Claro",
        [235, 235, 235],
        rugosidade,
        0.0,
    ));
    let lado_total = 2000.0f64;
    let y = lado_total - 0.5;
    let n = 10u32;
    let lado = lado_total / f64::from(n);
    for o in cena.objetos.iter_mut().filter(|o| o.nome == "Fundo") {
        let m = &mut o.malha;
        if m.aparencias.len() < m.triangulos.len() {
            let a0 = m.aparencias.first().copied().unwrap_or(0);
            m.aparencias.resize(m.triangulos.len(), a0);
        }
        m.uvs.clear();
        for i in 0..n {
            for j in 0..n {
                let (x0, z0) = (f64::from(i) * lado, f64::from(j) * lado);
                let base = m.posicoes.len() as u32;
                m.posicoes.push([x0, y, z0]);
                m.posicoes.push([x0 + lado, y, z0]);
                m.posicoes.push([x0 + lado, y, z0 + lado]);
                m.posicoes.push([x0, y, z0 + lado]);
                let (ap, cor) = if (i + j) % 2 == 0 {
                    (escuro, [12, 12, 12, 255])
                } else {
                    (claro, [235, 235, 235, 255])
                };
                for t in [[base, base + 2, base + 1], [base, base + 3, base + 2]] {
                    m.triangulos.push(t);
                    m.cores.push(cor);
                    m.aparencias.push(ap);
                }
            }
        }
    }
    cena
}

fn luminancia(v: [f32; 4]) -> f32 {
    0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2]
}

/// A luz que a composição somou ao pixel (o HDR menos a fase A sem ambiente).
fn termo(c: &ComposicaoLida, i: usize) -> f64 {
    f64::from(luminancia(c.hdr[i]) - luminancia(c.cache_b[i]))
}

fn albedo(c: &ComposicaoLida, x: i32, y: i32) -> f32 {
    luminancia(c.base_metalico[(y * c.largura as i32 + x) as usize])
}

/// A composição de `cena` com a câmera do Cornell, na resolução dada, parada até o teto.
fn compor_cena(
    a: &DispositivoAberto,
    cena: CenaVista,
    resolucao: ResolucaoDaIndireta,
    teto: u32,
) -> (ComposicaoLida, u32, u32) {
    let camera = camera_do_cornell();
    let mut r = renderizador(a, cena, &camera);
    let o = opcoes(resolucao, teto);
    esperar_a_bvh(&mut r, &camera, &o, L, A);
    acumular_ate_o_teto(&mut r, &camera, &o, L, A);
    assert_eq!(r.amostras_indiretas(), teto);
    let acc = r.ler_acumulador_indireta().expect("acumulador");
    (
        r.ler_composicao_da_indireta().expect("composição"),
        acc.largura,
        acc.altura,
    )
}

#[test]
fn a_meia_tem_um_quarto_dos_pixels_e_a_memoria_do_acumulador_cai() {
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let mut meia = None;
    let mut cheia = None;
    for (resolucao, guardar) in [
        (ResolucaoDaIndireta::Meia, &mut meia),
        (ResolucaoDaIndireta::Cheia, &mut cheia),
    ] {
        let mut r = renderizador(a, cornell_de_teste(), &camera);
        let o = opcoes(resolucao, 4);
        // Fixa o orçamento do quadro: com um custo medido maior, a passada vira faixas e o buffer
        // da amostra em curso entra na conta (691200 B em vez de 345600 B). Este teste mede a
        // memória do desenho, não a velocidade da máquina; o caso de faixas tem o seu próprio teste.
        // Sem a consulta de tempo da GPU: com ela (o lavapipe a tem) o custo medido na placa decide
        // as faixas por cima das medidas fixas, e num runner lento a passada ainda virava faixas.
        r.definir_timestamp_da_indireta(false);
        r.fixar_as_medidas_de_parede_da_indireta(Some((1.0, 0.1)));
        esperar_a_bvh(&mut r, &camera, &o, L, A);
        acumular_ate_o_teto(&mut r, &camera, &o, L, A);
        let acc = r.ler_acumulador_indireta().expect("acumulador");
        *guardar = Some((
            (acc.largura, acc.altura),
            r.memoria_realista().expect("memória").indireta,
        ));
    }
    let (tm, mm) = meia.unwrap();
    let (tc, mc) = cheia.unwrap();
    assert_eq!(tc, (L, A));
    assert_eq!(tm, (L / 2, A / 2));
    // O acumulador custa 24 B por pixel: a meia economiza 3/4 dele (18 B por pixel cheio).
    let economia = mc - mm;
    assert_eq!(
        economia,
        u64::from(L * A) * 18,
        "a economia de memória: {economia} B"
    );
}

#[test]
fn com_um_tamanho_impar_o_acumulador_arredonda_para_cima_e_o_quadro_sai() {
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    let o = opcoes(ResolucaoDaIndireta::Meia, 4);
    esperar_a_bvh(&mut r, &camera, &o, 81, 61);
    let img = acumular_ate_o_teto(&mut r, &camera, &o, 81, 61);
    let acc = r.ler_acumulador_indireta().expect("acumulador");
    assert_eq!((acc.largura, acc.altura), (41, 31));
    assert!(img.dados.iter().any(|v| *v > 0));
    // O último pixel (x = 80, y = 60) tem o bloco só dele: a composição o reconstrói do bloco 40.
    let c = r.ler_composicao_da_indireta().expect("composição");
    let i = (60 * 81 + 80) as usize;
    assert!(
        c.hdr[i][0].is_finite() && termo(&c, i) > 0.0,
        "canto: {:?}",
        c.hdr[i]
    );
}

#[test]
fn a_meia_concorda_com_a_cheia_em_regioes_planas() {
    // Em regiões planas (a mesma normal e o mesmo albedo em volta) a meia é a cheia, a menos do
    // ruído: a média por bloco de 8 x 8 e a média de tudo.
    let (_g, a) = precisa_de_compute!();
    let (m, _, _) = compor_cena(a, cornell_de_teste(), ResolucaoDaIndireta::Meia, 256);
    let (c, _, _) = compor_cena(a, cornell_de_teste(), ResolucaoDaIndireta::Cheia, 256);
    let (l, h) = (L as i32, A as i32);
    let plano = |x: i32, y: i32| {
        if x < 3 || y < 3 || x >= l - 3 || y >= h - 3 {
            return false;
        }
        let a0 = albedo(&c, x, y);
        if a0 <= 0.0 {
            return false;
        }
        let n0 = c.normal_rugosidade[(y * l + x) as usize];
        (-3..=3).all(|dy| {
            (-3..=3).all(|dx| {
                let i = ((y + dy) * l + x + dx) as usize;
                let n1 = c.normal_rugosidade[i];
                (albedo(&c, x + dx, y + dy) - a0).abs() < 0.2 * a0
                    && n0[0] * n1[0] + n0[1] * n1[1] + n0[2] * n1[2] > 0.99
            })
        })
    };
    let (mut soma_m, mut soma_c, mut pixels) = (0.0f64, 0.0f64, 0usize);
    let mut dif_dos_blocos: Vec<f64> = Vec::new();
    for by in 0..(h / 8) {
        for bx in 0..(l / 8) {
            let mut todos = true;
            let (mut sm, mut sc) = (0.0f64, 0.0f64);
            for y in by * 8..by * 8 + 8 {
                for x in bx * 8..bx * 8 + 8 {
                    if !plano(x, y) {
                        todos = false;
                        continue;
                    }
                    let i = (y * l + x) as usize;
                    sm += termo(&m, i);
                    sc += termo(&c, i);
                }
            }
            if todos {
                dif_dos_blocos.push((sm - sc).abs() / sc);
            }
            for y in by * 8..by * 8 + 8 {
                for x in bx * 8..bx * 8 + 8 {
                    if plano(x, y) {
                        let i = (y * l + x) as usize;
                        soma_m += termo(&m, i);
                        soma_c += termo(&c, i);
                        pixels += 1;
                    }
                }
            }
        }
    }
    dif_dos_blocos.sort_by(f64::total_cmp);
    let mediana = dif_dos_blocos[dif_dos_blocos.len() / 2];
    let p90 = dif_dos_blocos[dif_dos_blocos.len() * 9 / 10];
    eprintln!(
        "planas: {pixels} px em {} blocos; razão geral {:.4}; diferença por bloco: mediana {:.1} %, p90 {:.1} %",
        dif_dos_blocos.len(),
        soma_m / soma_c,
        mediana * 100.0,
        p90 * 100.0
    );
    assert!(
        pixels > 2000 && dif_dos_blocos.len() >= 40,
        "só {pixels} pixels planos"
    );
    // O ruído da meia é maior (um caminho por bloco): a média de um bloco de 8 x 8 tem metade dos
    // caminhos independentes da cheia por quatro. O viés é o que não pode haver.
    assert!(
        (soma_m / soma_c - 1.0).abs() < 0.02,
        "a razão geral meia/cheia é {}",
        soma_m / soma_c
    );
    assert!(
        mediana < 0.05,
        "a mediana das diferenças por bloco é {:.1} %",
        mediana * 100.0
    );
    assert!(
        p90 < 0.12,
        "o percentil 90 das diferenças por bloco é {:.1} %",
        p90 * 100.0
    );
}

#[test]
fn o_cubo_claro_na_frente_da_parede_escura_sai_do_mesmo_brilho_na_meia_e_na_cheia() {
    // Os 4 pixels de cada lado da borda do cubo contra o fundo (mesma normal; só a profundidade e o
    // albedo as separam): se o compute dividisse a luz pelo albedo do fundo e a composição a
    // multiplicasse pelo albedo do cubo, a frente do cubo sairia dezenas de vezes mais clara.
    let (_g, a) = precisa_de_compute!();
    let (m, _, _) = compor_cena(
        a,
        cena_do_cubo_claro_na_frente_da_parede_escura(),
        ResolucaoDaIndireta::Meia,
        256,
    );
    let (c, _, _) = compor_cena(
        a,
        cena_do_cubo_claro_na_frente_da_parede_escura(),
        ResolucaoDaIndireta::Cheia,
        256,
    );
    let l = L as i32;
    let (mut sm_c, mut sc_c, mut n_c) = (0.0f64, 0.0f64, 0);
    let (mut sm_p, mut sc_p, mut n_p) = (0.0f64, 0.0f64, 0);
    for y in 92..112 {
        let mut xl = None;
        let mut xr = None;
        for x in 30..l - 30 {
            if albedo(&c, x, y) > 0.3 {
                xl = xl.or(Some(x));
                xr = Some(x);
            }
        }
        let (Some(xl), Some(xr)) = (xl, xr) else {
            continue;
        };
        for x in [xl, xl + 1, xr - 1, xr] {
            let i = (y * l + x) as usize;
            sm_c += termo(&m, i);
            sc_c += termo(&c, i);
            n_c += 1;
        }
        for x in [xl - 2, xl - 1, xr + 1, xr + 2] {
            let i = (y * l + x) as usize;
            sm_p += termo(&m, i);
            sc_p += termo(&c, i);
            n_p += 1;
        }
    }
    assert!(n_c >= 60 && n_p >= 60, "só {n_c} e {n_p} pixels");
    let (rc, rp) = (sm_c / sc_c, sm_p / sc_p);
    eprintln!("borda do cubo: lado do cubo meia/cheia {rc:.3}; lado da parede {rp:.3}");
    assert!(
        (0.9..1.1).contains(&rc),
        "o lado do cubo saiu {rc} vezes o da cheia"
    );
    assert!(
        (0.85..1.15).contains(&rp),
        "o lado da parede saiu {rp} vezes o da cheia"
    );
}

#[test]
fn a_meia_e_deterministica_e_a_chave_inclui_a_resolucao() {
    let (_g, a) = precisa_de_compute!();
    let camera = camera_do_cornell();
    let om = opcoes(ResolucaoDaIndireta::Meia, 8);
    let fazer = || {
        let mut r = renderizador(a, cornell_de_teste(), &camera);
        esperar_a_bvh(&mut r, &camera, &om, L, A);
        acumular_ate_o_teto(&mut r, &camera, &om, L, A)
    };
    let (um, dois) = (fazer(), fazer());
    assert_eq!(um.dados, dois.dados, "duas execuções da meia");

    // Trocar a resolução com a câmera parada (e a acumulação completa) recomeça, com o acumulador
    // do tamanho novo.
    let mut r = renderizador(a, cornell_de_teste(), &camera);
    esperar_a_bvh(&mut r, &camera, &om, L, A);
    acumular_ate_o_teto(&mut r, &camera, &om, L, A);
    assert_eq!(r.ler_acumulador_indireta().unwrap().largura, L / 2);
    let oc = opcoes(ResolucaoDaIndireta::Cheia, 8);
    quadro(&mut r, &camera, &oc, L, A);
    let acc = r.ler_acumulador_indireta().unwrap();
    assert_eq!((acc.largura, acc.altura), (L, A));
    assert!(acc.amostras < 8, "recomeçou: {} amostras", acc.amostras);
}
