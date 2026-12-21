//! Testes de GPU do modo Realista. Mesmo padrão de `gpu.rs`: sem adaptador cada teste avisa e
//! passa; com `AXIORDOS_EXIGIR_GPU=1` a falta dele é falha. O dispositivo tem os limites
//! "downlevel" do Slint.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use modelo::{Id, Transformacao};
use vista3d::exemplos::{camera_da_cozinha, cozinha_de_teste};
use vista3d::realista::{Ceu, ImagemHdr, ler_hdr, memoria_estimada};
use vista3d::wgpu as wgpu_;
use vista3d::{
    Aparencia, CameraVista, CenaVista, ImagemCor, MalhaMundo, ModoVista, OpcoesDesenho,
    OpcoesRealista, OpcoesSol, OrigemDoSol, Projecao, QualidadeRealista, ReferenciaObjeto,
    Renderizador, VarianteMaquete,
};

/// As opções da cozinha com texturas pequenas: a geração em CPU de uma textura de 2048 é lenta em
/// build de depuração, e estes testes não olham a textura (os de textura têm os próprios).
fn opcoes_da_cozinha_rapida(hora: f64, qualidade: QualidadeRealista) -> OpcoesRealista {
    let mut o = vista3d::exemplos::opcoes_da_cozinha(hora, qualidade);
    o.qualidade.lado_textura = 128;
    o
}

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

/// Dispositivo único do processo (ver `gpu.rs`: o lavapipe não gosta de criar e destruir vários).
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

fn luminancia(img: &ImagemCor, x: u32, y: u32) -> f32 {
    let i = ((y * img.largura + x) * 4) as usize;
    let c = |k: usize| f32::from(img.dados[i + k]) / 255.0;
    0.2126 * c(0) + 0.7152 * c(1) + 0.0722 * c(2)
}

/// Luminância média de um bloco `(2r+1)²` em torno de `(x, y)`.
fn media(img: &ImagemCor, x: u32, y: u32, r: u32) -> f32 {
    let mut soma = 0.0;
    let mut n = 0.0;
    for yy in y.saturating_sub(r)..=(y + r).min(img.altura - 1) {
        for xx in x.saturating_sub(r)..=(x + r).min(img.largura - 1) {
            soma += luminancia(img, xx, yy);
            n += 1.0;
        }
    }
    soma / n
}

fn opcoes_manual(azimute: f64, altura: f64) -> OpcoesRealista {
    OpcoesRealista {
        sol: OpcoesSol {
            origem: OrigemDoSol::Manual {
                azimute_graus: azimute,
                altura_graus: altura,
            },
            ..OpcoesSol::default()
        },
        exposicao_ev: 14.0,
        // Estes testes são da fase A: o padrão do app liga a luz indireta (M8), e numa placa sem
        // compute ela avisaria que não está disponível.
        luz_indireta: false,
        ..OpcoesRealista::default()
    }
}

fn desenhar_realista(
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

/// Chão de 6 m e uma chapa de 18 mm de espessura em pé (1 m de comprimento ao longo de Y,
/// 500 mm de altura), com aparência opaca cinza claro.
fn cena_da_chapa() -> Arc<CenaVista> {
    let mut c = CenaVista::vazia();
    let cinza = c.adicionar_aparencia(Aparencia::opaca("cinza", [190, 190, 190], 0.7, 0.0));
    let chao = MalhaMundo::caixa_orientada(
        &Transformacao::translacao(-3000.0, -3000.0, -20.0),
        6000.0,
        6000.0,
        20.0,
        [190, 190, 190, 255],
    )
    .com_aparencia(cinza);
    let chapa = MalhaMundo::caixa_orientada(
        &Transformacao::translacao(-9.0, -500.0, 0.0),
        18.0,
        1000.0,
        500.0,
        [190, 190, 190, 255],
    )
    .com_aparencia(cinza);
    c.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "chao".into(),
        chao,
    );
    c.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "chapa".into(),
        chapa,
    );
    Arc::new(c)
}

fn camera_da_chapa() -> CameraVista {
    CameraVista {
        olho: [0.0, -1800.0, 1100.0],
        alvo: [0.0, 0.0, 100.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 45.0,
        },
        perto: 100.0,
        longe: 20_000.0,
    }
}

/// Pixel `(x, y)` (inteiros) de um ponto do mundo.
fn pixel_de(camera: &CameraVista, p: [f64; 3], l: u32, a: u32) -> (u32, u32) {
    let (x, y, _) = camera
        .projetar(p, f64::from(l), f64::from(a))
        .expect("projeta");
    (x.round() as u32, y.round() as u32)
}

#[test]
fn a_sombra_do_sol_cai_do_lado_certo() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let camera = camera_da_chapa();
    let cena = cena_da_chapa();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena, camera.alvo);
    // Sol a leste (+X), 35° de altura: a sombra da chapa vai para −X, com 500/tan35° = 714 mm.
    let (l, a) = (1280, 720);
    let mut opcoes = opcoes_manual(90.0, 35.0);
    opcoes.exposicao_ev = 15.5;
    let img = desenhar_realista(&mut r, &camera, &opcoes, l, a);
    let (xs, ys) = pixel_de(&camera, [-350.0, 0.0, 0.0], l, a);
    let (xl, yl) = pixel_de(&camera, [350.0, 0.0, 0.0], l, a);
    let sombra = media(&img, xs, ys, 3);
    let luz = media(&img, xl, yl, 3);
    assert!(luz > 1.35 * sombra, "luz {luz} sombra {sombra}");
    assert!(luz > 0.15, "o chão iluminado ficou escuro demais: {luz}");
    // A sombra acaba onde deve: 900 mm atrás da chapa (além dos 714 mm) o chão já está iluminado.
    let (xf, yf) = pixel_de(&camera, [-900.0, 0.0, 0.0], l, a);
    let alem = media(&img, xf, yf, 3);
    assert!(
        alem > 0.8 * luz,
        "o chão além da sombra: {alem} (luz {luz})"
    );
}

#[test]
fn sem_acne_o_chao_iluminado_tem_o_brilho_da_referencia_sem_sombra() {
    // O chão iluminado, longe da chapa, precisa ter o MESMO brilho que o do mesmo quadro com as
    // sombras fora de alcance (`alcance_sombra_mm` mínimo = nenhuma sombra). Acne (o chão
    // sombreando a si mesmo) escurece o chão iluminado: sem o viés do receptor ele perde 3 a 5 %
    // aqui. Medir contra a referência pega isso; "o chão é uniforme" não pega, porque a acne é
    // uniforme.
    let (_guarda, device, queue) = precisa_de_gpu!();
    let camera = camera_da_chapa();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena_da_chapa(), camera.alvo);
    let (l, a) = (1280, 720);
    for altura in [10.0, 35.0] {
        let mut opcoes = opcoes_manual(90.0, altura);
        opcoes.exposicao_ev = 14.0;
        opcoes.oclusao_ambiente = false;
        let com = desenhar_realista(&mut r, &camera, &opcoes, l, a);
        opcoes.alcance_sombra_mm = 1.0;
        let sem = desenhar_realista(&mut r, &camera, &opcoes, l, a);
        let mut pior = 0.0f32;
        for dx in [250.0, 450.0, 800.0] {
            for dy in [-300.0, 0.0, 300.0] {
                let (x, y) = pixel_de(&camera, [dx, dy, 0.0], l, a);
                let (c, s) = (media(&com, x, y, 1), media(&sem, x, y, 1));
                assert!(s > 0.05, "a referência ficou escura: {s}");
                pior = pior.max((s - c) / s);
            }
        }
        assert!(
            pior < 0.01,
            "acne a {altura} graus: o chão iluminado perde {:.2} % contra a referência sem sombra",
            pior * 100.0
        );
    }
}

#[test]
fn sem_peter_panning_a_sombra_encosta_na_chapa() {
    // A sombra tem de começar no pé da chapa. Perto, com texel de 1 a 2 mm, 25 mm do pé já seria
    // escuro até com um viés exagerado; por isso o teste mede a 8 mm do pé (a chapa tem 18 mm) numa
    // vista longe (câmera a 6 m, na última cascata, com texel de alguns mm): ali um viés 4 vezes
    // maior empurra o ponto para o outro lado da chapa e a luz vaza.
    //
    // Com o mapa de 1024 um viés 2 vezes maior vaza só 2 % da luz, a 3 mm do pé: menos que um
    // degrau de 8 bits, então não dá para testar sem fragilidade. Por isso há uma segunda medida,
    // com o mapa de 512 (texel 2 vezes maior, e o viés em milímetros cresce junto): o viés atual
    // ainda vaza até uns 9 mm do pé, e de 12 mm em diante o chão está inteiro na sombra (0 % da
    // luz, contra o limite de 25 %). Com o viés 1,5 vez maior vazam uns 35 % a 12 mm, e com 2 vezes
    // 40 a 50 %; um viés 1,25 vez maior ainda passa.
    let (_guarda, device, queue) = precisa_de_gpu!();
    let camera = CameraVista {
        olho: [0.0, -6000.0, 2500.0],
        alvo: [0.0, 0.0, 100.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 14.0,
        },
        perto: 100.0,
        longe: 20_000.0,
    };
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena_da_chapa(), camera.alvo);
    let (l, a) = (1920, 1080);
    // (tamanho do mapa de sombra, distâncias do pé da chapa, em mm). A 512 o vazamento legítimo do
    // viés atual vai até uns 9 mm, por isso só se mede dali em diante.
    for (tamanho, distancias) in [(1024, [8.0, 10.0, 14.0]), (512, [12.0, 14.0, 16.0])] {
        let mut opcoes = opcoes_manual(90.0, 35.0);
        opcoes.exposicao_ev = 15.5;
        opcoes.oclusao_ambiente = false;
        opcoes.qualidade.tamanho_sombra = tamanho;
        let img = desenhar_realista(&mut r, &camera, &opcoes, l, a);
        let (xs, ys) = pixel_de(&camera, [-350.0, 0.0, 0.0], l, a);
        let (xl, yl) = pixel_de(&camera, [350.0, 0.0, 0.0], l, a);
        let (sombra, luz) = (media(&img, xs, ys, 2), media(&img, xl, yl, 2));
        assert!(luz > 1.35 * sombra, "luz {luz} sombra {sombra}");
        for distancia_do_pe in distancias {
            let (x, y) = pixel_de(&camera, [-9.0 - distancia_do_pe, 0.0, 0.0], l, a);
            let junto_ao_pe = media(&img, x, y, 0);
            assert!(
                junto_ao_pe < sombra + 0.25 * (luz - sombra),
                "sombra descolada da chapa a {distancia_do_pe} mm do pé (mapa de {tamanho}): {junto_ao_pe} (sombra {sombra}, luz {luz})"
            );
        }
    }
}

#[test]
fn com_o_sol_abaixo_do_horizonte_nao_ha_sombra_do_sol() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let camera = camera_da_chapa();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena_da_chapa(), camera.alvo);
    let (l, a) = (640, 360);
    let (xs, ys) = pixel_de(&camera, [-350.0, 0.0, 0.0], l, a);
    let (xl, yl) = pixel_de(&camera, [350.0, 0.0, 0.0], l, a);
    let com_sol = desenhar_realista(&mut r, &camera, &opcoes_manual(90.0, 35.0), l, a);
    let sem_sol = desenhar_realista(&mut r, &camera, &opcoes_manual(90.0, -5.0), l, a);
    // Dos dois lados da chapa o chão recebe só a luz do céu: igual (a chapa tapa pouco céu).
    let (esq, dir) = (media(&sem_sol, xs, ys, 3), media(&sem_sol, xl, yl, 3));
    assert!(
        (esq - dir).abs() < 0.15 * esq.max(dir).max(0.01),
        "{esq} {dir}"
    );
    // E bem mais escuro que o chão com o sol.
    assert!(dir < 0.5 * media(&com_sol, xl, yl, 3), "{dir}");
    // Sol desligado nas opções, com o sol alto: o mesmo que abaixo do horizonte, quanto à sombra.
    let mut desligado = opcoes_manual(90.0, 35.0);
    desligado.sol.ligado = false;
    let img = desenhar_realista(&mut r, &camera, &desligado, l, a);
    let (esq, dir) = (media(&img, xs, ys, 3), media(&img, xl, yl, 3));
    assert!(
        (esq - dir).abs() < 0.15 * esq.max(dir).max(0.01),
        "{esq} {dir}"
    );
}

#[test]
fn o_ceu_e_mais_claro_ao_meio_dia_que_ao_entardecer() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    // Cena vazia: só o céu. A câmera olha quase para o zênite.
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(Arc::new(CenaVista::vazia()), [0.0; 3]);
    let camera = CameraVista {
        olho: [0.0, 0.0, 1000.0],
        alvo: [0.0, 300.0, 3000.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 60.0,
        },
        perto: 100.0,
        longe: 20_000.0,
    };
    let brilho = |img: &ImagemCor| media(img, img.largura / 2, img.altura / 2, 8);
    let meio_dia = desenhar_realista(&mut r, &camera, &opcoes_manual(180.0, 65.0), 64, 64);
    let tarde = desenhar_realista(&mut r, &camera, &opcoes_manual(180.0, 3.0), 64, 64);
    let (m, t) = (brilho(&meio_dia), brilho(&tarde));
    assert!(m > 1.3 * t, "meio-dia {m} entardecer {t}");
    assert!(m > 0.1 && m < 1.0, "meio-dia fora de faixa: {m}");
    // Ao meio-dia o céu é azulado (azul acima do vermelho no pixel do céu).
    let i = ((32 * 64 + 32) * 4) as usize;
    assert!(
        meio_dia.dados[i + 2] > meio_dia.dados[i],
        "{:?}",
        &meio_dia.dados[i..i + 3]
    );
}

#[test]
fn a_mesma_cena_e_as_mesmas_opcoes_dao_os_mesmos_bytes() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let cena = Arc::new(cozinha_de_teste());
    let camera = camera_da_cozinha();
    for qualidade in [
        QualidadeRealista::navegacao(),
        QualidadeRealista::imagem_final(),
    ] {
        let opcoes = opcoes_da_cozinha_rapida(16.0, qualidade);
        let mut a = Renderizador::novo(&device, &queue);
        a.definir_cena(cena.clone(), camera.alvo);
        let primeira = desenhar_realista(&mut a, &camera, &opcoes, 320, 180);
        let segunda = desenhar_realista(&mut a, &camera, &opcoes, 320, 180);
        assert!(
            primeira == segunda,
            "duas renderizações do mesmo Renderizador diferem"
        );
        // Outro Renderizador no mesmo dispositivo.
        let mut b = Renderizador::novo(&device, &queue);
        b.definir_cena(cena.clone(), camera.alvo);
        let terceira = desenhar_realista(&mut b, &camera, &opcoes, 320, 180);
        assert!(primeira == terceira, "dois Renderizadores diferem");
        // Entre um quadro com o céu mudado e a volta à hora original, nada fica para trás.
        let outra = opcoes_da_cozinha_rapida(9.0, qualidade);
        let diferente = desenhar_realista(&mut a, &camera, &outra, 320, 180);
        assert!(diferente != primeira);
        let de_volta = desenhar_realista(&mut a, &camera, &opcoes, 320, 180);
        assert!(
            de_volta == primeira,
            "voltar à hora original não repete a imagem"
        );
    }
}

#[test]
fn o_maquete_nao_muda_por_causa_do_realista() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let cena = Arc::new(cozinha_de_teste());
    let camera = camera_da_cozinha();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena.clone(), camera.alvo);
    let maquete = |r: &mut Renderizador| {
        r.desenhar(
            &camera,
            &OpcoesDesenho {
                modo: ModoVista::Maquete {
                    variante: VarianteMaquete::Colorida,
                },
                ..OpcoesDesenho::default()
            },
            320,
            180,
        );
        r.ler_imagem_cor().unwrap()
    };
    let antes = maquete(&mut r);
    // Usar o Realista (e as opções dele nas opções do quadro) não toca o Maquete.
    let _ = desenhar_realista(
        &mut r,
        &camera,
        &opcoes_da_cozinha_rapida(12.0, QualidadeRealista::navegacao()),
        320,
        180,
    );
    let depois = maquete(&mut r);
    assert!(antes == depois, "o Maquete mudou depois do Realista");
    // Um Renderizador que nunca usou o Realista dá a mesma imagem.
    let mut novo = Renderizador::novo(&device, &queue);
    novo.definir_cena(cena, camera.alvo);
    assert!(maquete(&mut novo) == antes);
    // E os modos antigos seguem sem o Realista criado.
    assert!(novo.memoria_realista().is_none());
}

/// Memória de GPU que o alocador do dispositivo reservou para cada grupo de recursos do Realista,
/// somando as alocações pelo rótulo (o Vulkan e o DX12 informam; nos outros backends, `None`). Uma
/// alocação com rótulo `realista ...` que não está em nenhum grupo derruba o teste: um recurso novo
/// precisa entrar na conta de `memoria_estimada`. Devolve os bytes e, no mesmo formato, quantas
/// alocações cada grupo tem (para a folga de alinhamento de [`confere_grupo`]).
fn alocado_pelo_driver(
    device: &wgpu_::Device,
) -> Option<(
    vista3d::realista::MemoriaRealista,
    vista3d::realista::MemoriaRealista,
)> {
    let relatorio = device.generate_allocator_report()?;
    let soma = |rotulos: &[&str]| -> u64 {
        relatorio
            .allocations
            .iter()
            .filter(|a| rotulos.contains(&a.name.as_str()))
            .map(|a| a.size)
            .sum()
    };
    let conta = |rotulos: &[&str]| -> u64 {
        relatorio
            .allocations
            .iter()
            .filter(|a| rotulos.contains(&a.name.as_str()))
            .count() as u64
    };
    let grupos: [&[&str]; 10] = [
        &[
            "realista hdr",
            "realista profundidade",
            "realista ao a",
            "realista ao b",
            "realista acumulado",
        ],
        &["realista sombras"],
        &["realista ceu cubo", "realista ceu equirretangular"],
        &["realista tabela brdf"],
        &["realista materiais", "realista materiais vazios"],
        &[
            "realista dados por vertice",
            "realista indices opacos",
            "realista indices vidro",
        ],
        &[
            "realista globais",
            "realista globais espelho",
            "realista cascatas",
        ],
        &[
            "realista texturas cor",
            "realista texturas normal",
            "realista textura cor vazia",
            "realista textura normal vazia",
        ],
        &[
            "realista luzes tabela",
            "realista luzes grade",
            "realista luzes lista",
            "realista sombras spot",
            "realista luzes vazia tabela",
            "realista luzes vazia grade",
            "realista luzes vazia lista",
            "realista luzes vazia sombra",
        ],
        &[
            "realista espelhos cor",
            "realista espelhos profundidade",
            "realista espelho vazio",
        ],
    ];
    for a in &relatorio.allocations {
        if a.name.starts_with("realista ") {
            assert!(
                grupos.iter().any(|g| g.contains(&a.name.as_str())),
                "recurso do Realista fora da conta de memória: {}",
                a.name
            );
        }
    }
    let por_grupo = |f: &dyn Fn(&[&str]) -> u64| vista3d::realista::MemoriaRealista {
        alvos: f(grupos[0]),
        sombra: f(grupos[1]),
        ceu: f(grupos[2]),
        tabela_brdf: f(grupos[3]),
        materiais: f(grupos[4]),
        geometria: f(grupos[5]),
        uniformes: f(grupos[6]),
        texturas: f(grupos[7]),
        texturas_guardadas: 0,
        luzes: f(grupos[8]),
        espelhos: f(grupos[9]),
        indireta: 0,
    };
    Some((por_grupo(&soma), por_grupo(&conta)))
}

/// O alocado (que inclui o preenchimento do driver) nunca é menor que o estimado e, nos grupos
/// grandes, passa dele em até 5 %; nos pequenos, em até 256 KiB (o lavapipe arredonda tudo para
/// cima). No Windows (DX12) cada recurso ocupa um múltiplo de 64 KiB (o alinhamento de um recurso
/// posicionado no D3D12), então lá a folga ganha 64 KiB por recurso do grupo (no CI do Windows, as
/// luzes da cozinha pediam 2.146.734 B e o driver reservou 2.555.904 B, 39 × 64 KiB).
fn confere_grupo(nome: &str, estimado: u64, alocado: u64, recursos: u64) {
    let alinhamento = if cfg!(windows) {
        recursos * (64 << 10)
    } else {
        0
    };
    let folga = alinhamento
        + if estimado > 4 << 20 {
            estimado / 20
        } else {
            256 << 10
        };
    assert!(
        alocado >= estimado.saturating_sub(estimado / 100) && alocado <= estimado + folga,
        "{nome}: estimado {estimado} B, alocado pelo driver {alocado} B"
    );
}

#[test]
fn a_memoria_estimada_bate_com_o_que_o_driver_alocou() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let cena = Arc::new(cozinha_de_teste());
    let camera = camera_da_cozinha();
    let triangulos: usize = cena.objetos.iter().map(|o| o.malha.triangulos.len()).sum();
    for (qualidade, ceu) in [
        (QualidadeRealista::navegacao(), Ceu::default()),
        (QualidadeRealista::imagem_final(), Ceu::HdrEmbutido),
    ] {
        let mut r = Renderizador::novo(&device, &queue);
        r.definir_cena(cena.clone(), camera.alvo);
        let mut opcoes = opcoes_da_cozinha_rapida(15.0, qualidade);
        opcoes.ceu = ceu;
        // Com luzes (uma pontual e dois spots com sombra): a tabela, a grade, a lista e os mapas
        // de sombra dos spots entram na conta.
        opcoes.luzes = vec![
            Luz::pontual([1000.0, 1000.0, 2000.0], 800.0, 3000.0),
            Luz::spot(
                [500.0, 500.0, 2300.0],
                [0.0, 0.0, -1.0],
                60.0,
                0.3,
                800.0,
                3000.0,
            ),
            Luz::spot(
                [900.0, 500.0, 2300.0],
                [0.0, 0.0, -1.0],
                60.0,
                0.3,
                800.0,
                3000.0,
            ),
        ];
        desenhar_realista(&mut r, &camera, &opcoes, 400, 225);
        let _ = device.poll(wgpu_::PollType::wait_indefinitely());
        let rastreada = r.memoria_realista().expect("o Realista foi usado");
        let estimada = vista3d::realista::memoria_estimada_completa(
            400,
            225,
            &opcoes,
            &vista3d::realista::ConteudoDaCena {
                triangulos,
                aparencias: cena.aparencias.len(),
                texturas: vista3d::realista::texturas::camadas_necessarias(
                    &cena.texturas,
                    vista3d::realista::render::CAMADAS_MAXIMAS_TEXTURA,
                ),
                com_espelho: false,
                triangulos_de_vidro: vista3d::realista::materiais::triangulos_de_vidro(&cena),
                indireta_da_vista: 0,
            },
        );
        // Por baixo, o que o próprio renderizador soma dos descritores que criou.
        assert_eq!(rastreada, estimada);
        assert!(rastreada.total() > 1_000_000);
        // O que o driver reservou de fato (Vulkan e DX12).
        match alocado_pelo_driver(&device) {
            Some((d, n)) => {
                confere_grupo("alvos", estimada.alvos, d.alvos, n.alvos);
                confere_grupo("sombra", estimada.sombra, d.sombra, n.sombra);
                confere_grupo("céu", estimada.ceu, d.ceu, n.ceu);
                confere_grupo(
                    "tabela BRDF",
                    estimada.tabela_brdf,
                    d.tabela_brdf,
                    n.tabela_brdf,
                );
                confere_grupo("materiais", estimada.materiais, d.materiais, n.materiais);
                confere_grupo("geometria", estimada.geometria, d.geometria, n.geometria);
                confere_grupo("texturas", estimada.texturas, d.texturas, n.texturas);
                confere_grupo("uniformes", estimada.uniformes, d.uniformes, n.uniformes);
                confere_grupo("luzes", estimada.luzes, d.luzes, n.luzes);
                confere_grupo("espelhos", estimada.espelhos, d.espelhos, n.espelhos);
            }
            None => eprintln!(
                "AVISO: o backend não informa as alocações; só a soma interna foi conferida"
            ),
        }
    }
}

#[test]
fn sem_cena_a_tabela_de_materiais_vazia_e_criada_uma_vez_so() {
    // Antes, cada quadro sem cena criava uma textura nova ("materiais vazios").
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let camera = camera_da_chapa();
    for _ in 0..4 {
        desenhar_realista(&mut r, &camera, &opcoes_manual(90.0, 35.0), 64, 64);
        let _ = device.poll(wgpu_::PollType::wait_indefinitely());
    }
    let m = r.memoria_realista().expect("o Realista foi usado");
    assert_eq!(m.geometria, 0);
    assert_eq!(
        m.materiais,
        vista3d::realista::memoria::BYTES_MATERIAIS_VAZIOS
    );
    if let Some(rel) = device.generate_allocator_report() {
        let vazias = rel
            .allocations
            .iter()
            .filter(|a| a.name == "realista materiais vazios")
            .count();
        assert_eq!(
            vazias, 1,
            "uma textura de materiais vazios por quadro vaza memória"
        );
    }
}

#[test]
fn uma_cascata_tem_sombra_e_a_textura_tem_ao_menos_duas_camadas() {
    // Com uma camada só, o wgpu cria no GL/WebGL uma textura 2D simples e a vista em array não
    // casa; por isso a textura de sombra tem sempre 2 camadas ou mais.
    let (_guarda, device, queue) = precisa_de_gpu!();
    let camera = camera_da_chapa();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena_da_chapa(), camera.alvo);
    let (l, a) = (640, 360);
    let mut opcoes = opcoes_manual(90.0, 35.0);
    opcoes.exposicao_ev = 15.5;
    opcoes.qualidade.cascatas = 1;
    let img = desenhar_realista(&mut r, &camera, &opcoes, l, a);
    let (xs, ys) = pixel_de(&camera, [-350.0, 0.0, 0.0], l, a);
    let (xl, yl) = pixel_de(&camera, [350.0, 0.0, 0.0], l, a);
    let (sombra, luz) = (media(&img, xs, ys, 3), media(&img, xl, yl, 3));
    assert!(luz > 1.35 * sombra, "1 cascata: sombra {sombra} luz {luz}");
    let m = r.memoria_realista().expect("o Realista foi usado");
    let lado = u64::from(opcoes.qualidade.tamanho_sombra);
    assert_eq!(m.sombra, 2 * lado * lado * 4);
    assert_eq!(
        m,
        memoria_estimada(l, a, &opcoes, 24, 1),
        "a estimativa conta as 2 camadas"
    );
}

#[test]
fn sair_do_realista_solta_os_alvos_e_as_sombras() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let cena = Arc::new(cozinha_de_teste());
    let camera = camera_da_cozinha();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena, camera.alvo);
    let opcoes = opcoes_da_cozinha_rapida(15.0, QualidadeRealista::imagem_final());
    let antes = desenhar_realista(&mut r, &camera, &opcoes, 320, 180);
    let usada = r.memoria_realista().expect("o Realista foi usado");
    assert!(usada.alvos > 0 && usada.sombra > 0);
    // Um quadro em outro modo solta o que é grande e depende do tamanho do quadro.
    r.desenhar(
        &camera,
        &OpcoesDesenho {
            modo: ModoVista::Maquete {
                variante: VarianteMaquete::Colorida,
            },
            ..OpcoesDesenho::default()
        },
        320,
        180,
    );
    let fora = r.memoria_realista().expect("o Realista continua criado");
    assert_eq!((fora.alvos, fora.sombra), (0, 0));
    // O que é pequeno e caro de refazer (céu, materiais, tabela BRDF) fica.
    assert_eq!(fora.ceu, usada.ceu);
    assert_eq!(fora.materiais, usada.materiais);
    // Voltar ao Realista recria tudo e dá a mesma imagem.
    let depois = desenhar_realista(&mut r, &camera, &opcoes, 320, 180);
    assert!(antes == depois, "a imagem mudou depois de sair e voltar");
    assert_eq!(r.memoria_realista(), Some(usada));
    // `liberar_realista` solta tudo, e o modo nunca usado volta a "não criado".
    r.liberar_realista();
    assert!(r.memoria_realista().is_none());
    let de_novo = desenhar_realista(&mut r, &camera, &opcoes, 320, 180);
    assert!(
        antes == de_novo,
        "a imagem mudou depois de recriar o Realista"
    );
}

#[test]
fn o_reflexo_do_ceu_vem_da_direcao_certa() {
    // Convenção das faces da cubemap (CPU) contra a da GPU: uma chapa de metal liso olhando
    // para o leste reflete o céu do leste, onde está o sol baixo, e fica bem mais clara que a
    // olhando para o oeste. O sol direto fica desligado (só o ambiente conta).
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut c = CenaVista::vazia();
    let espelho = c.adicionar_aparencia(Aparencia::opaca("metal", [230, 230, 230], 0.08, 1.0));
    // Chapa em x = 0 (normal ±X), 2 m por 2 m.
    let chapa = MalhaMundo::caixa_orientada(
        &Transformacao::translacao(-5.0, -1000.0, 0.0),
        10.0,
        2000.0,
        2000.0,
        [230; 4],
    )
    .com_aparencia(espelho);
    c.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "chapa".into(),
        chapa,
    );
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(Arc::new(c), [0.0; 3]);
    let mut opcoes = opcoes_manual(90.0, 8.0);
    opcoes.sol.ligado = false;
    opcoes.oclusao_ambiente = false;
    // Câmera a oeste olhando para leste vê a face de −X da chapa (reflete o oeste); a câmera a
    // leste olhando para oeste vê a face de +X (reflete o leste, onde está o sol).
    let olhar = |de: f64| CameraVista {
        olho: [de, 0.0, 1000.0],
        alvo: [0.0, 0.0, 1000.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 30.0,
        },
        perto: 100.0,
        longe: 20_000.0,
    };
    let do_leste = desenhar_realista(&mut r, &olhar(3000.0), &opcoes, 64, 64);
    let do_oeste = desenhar_realista(&mut r, &olhar(-3000.0), &opcoes, 64, 64);
    let (le, lo) = (media(&do_leste, 32, 32, 6), media(&do_oeste, 32, 32, 6));
    assert!(le > 1.25 * lo, "reflexo do leste {le}, do oeste {lo}");
}

#[test]
fn o_hdr_embutido_ilumina_e_aparece_no_fundo() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let cena = Arc::new(cozinha_de_teste());
    let camera = camera_da_cozinha();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena, camera.alvo);
    let mut opcoes = opcoes_da_cozinha_rapida(15.0, QualidadeRealista::navegacao());
    opcoes.ceu = Ceu::HdrEmbutido;
    opcoes.sol.origem = OrigemDoSol::Manual {
        azimute_graus: 36.0,
        altura_graus: 10.0,
    };
    let img = desenhar_realista(&mut r, &camera, &opcoes, 256, 144);
    // Sem pixels pretos puros em massa nem saturados em massa: a imagem tem conteúdo.
    let m: f32 = (0..img.altura)
        .flat_map(|y| (0..img.largura).map(move |x| (x, y)))
        .map(|(x, y)| luminancia(&img, x, y))
        .sum::<f32>()
        / (img.largura * img.altura) as f32;
    assert!(m > 0.05 && m < 0.9, "luminância média {m}");
    // Fundo de um HDR: a câmera olhando para fora, sem geometria, vê o HDR (não um cinza liso).
    let mut vazio = Renderizador::novo(&device, &queue);
    vazio.definir_cena(Arc::new(CenaVista::vazia()), [0.0; 3]);
    let fora = CameraVista {
        olho: [0.0, 0.0, 1000.0],
        alvo: [0.0, 1000.0, 1800.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 90.0,
        },
        perto: 100.0,
        longe: 20_000.0,
    };
    let ceu = desenhar_realista(&mut vazio, &fora, &opcoes, 64, 64);
    let valores: Vec<f32> = (0..64).map(|x| luminancia(&ceu, x, 32)).collect();
    let (mn, mx) = valores
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    assert!(mx - mn > 0.02, "o fundo do HDR é liso: {mn}..{mx}");
}

#[test]
fn a_oclusao_de_ambiente_escurece_a_quina_e_a_qualidade_final_nao_quebra() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    // Câmera a leste, olhando a face da chapa (+X) de frente.
    let camera = CameraVista {
        olho: [1800.0, 0.0, 1100.0],
        ..camera_da_chapa()
    };
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena_da_chapa(), camera.alvo);
    let (l, a) = (640, 360);
    // Sol desligado e céu iluminando: só a luz de ambiente, que o GTAO modula.
    let mut opcoes = opcoes_manual(90.0, 40.0);
    opcoes.sol.ligado = false;
    let com_ao = desenhar_realista(&mut r, &camera, &opcoes, l, a);
    opcoes.oclusao_ambiente = false;
    let sem_ao = desenhar_realista(&mut r, &camera, &opcoes, l, a);
    // No pé da chapa (quina entre o chão e a chapa) o GTAO escurece; longe dela, quase nada.
    let (xq, yq) = pixel_de(&camera, [45.0, 0.0, 0.0], l, a);
    let (xo, yo) = pixel_de(&camera, [300.0, 1300.0, 0.0], l, a);
    let (quina_com, quina_sem) = (media(&com_ao, xq, yq, 1), media(&sem_ao, xq, yq, 1));
    let (aberto_com, aberto_sem) = (media(&com_ao, xo, yo, 1), media(&sem_ao, xo, yo, 1));
    assert!(
        quina_com < 0.95 * quina_sem,
        "quina: {quina_com} contra {quina_sem}"
    );
    assert!(
        aberto_com > 0.93 * aberto_sem,
        "chão aberto: {aberto_com} contra {aberto_sem}"
    );
}

/// HDR de uma cor só (para testar a troca do céu).
fn hdr_uniforme(largura: usize, altura: usize, cor: [f32; 3]) -> ImagemHdr {
    ImagemHdr {
        largura,
        altura,
        pixels: vec![cor; largura * altura],
    }
}

fn camera_do_ceu() -> CameraVista {
    CameraVista {
        olho: [0.0, 0.0, 1000.0],
        alvo: [0.0, 1000.0, 1000.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 60.0,
        },
        perto: 100.0,
        longe: 20_000.0,
    }
}

#[test]
fn um_hdr_mais_alto_que_largo_nao_derruba_o_programa() {
    // Achado da revisão: 16 x 4096 era aceito pelo leitor e virava uma textura de altura 4096,
    // acima do limite de 2048 do dispositivo: erro de validação do wgpu (pânico).
    let (_guarda, device, queue) = precisa_de_gpu!();
    for (l, a) in [(16usize, 4096usize), (4096, 16)] {
        let mut bytes =
            format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y {a} +X {l}\n").into_bytes();
        for _ in 0..l * a {
            bytes.extend_from_slice(&[128, 128, 128, 129]);
        }
        let img = ler_hdr(&bytes).expect("o leitor aceita o arquivo");
        assert_eq!((img.largura, img.altura), (l, a));
        let mut r = Renderizador::novo(&device, &queue);
        r.definir_cena(cena_da_chapa(), [0.0; 3]);
        let mut opcoes = opcoes_manual(90.0, 35.0);
        opcoes.ceu = Ceu::Hdr(Arc::new(img));
        let img = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            desenhar_realista(&mut r, &camera_da_chapa(), &opcoes, 64, 64)
        }))
        .expect("o desenho com o HDR fora de proporção entrou em pânico");
        assert!(
            img.dados
                .chunks(4)
                .any(|p| p[0] > 0 || p[1] > 0 || p[2] > 0)
        );
        // A textura de céu cabe no limite e a memória estimada é a da alocada.
        let m = r.memoria_realista().expect("o Realista foi usado");
        let e = memoria_estimada(64, 64, &opcoes, 24, 1);
        assert_eq!(m.ceu, e.ceu);
    }
}

#[test]
fn um_hdr_montado_a_mao_e_invalido_cai_no_ceu_procedural_sem_panico() {
    // Os campos de `ImagemHdr` são públicos: a quantidade de pixels pode não bater com as dimensões.
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(Arc::new(CenaVista::vazia()), [0.0; 3]);
    let procedural = desenhar_realista(&mut r, &camera_do_ceu(), &opcoes_manual(0.0, 40.0), 32, 32);
    let invalidas = [
        ImagemHdr {
            largura: 8,
            altura: 4,
            pixels: vec![[1.0; 3]; 5],
        },
        ImagemHdr {
            largura: 0,
            altura: 4,
            pixels: vec![],
        },
        ImagemHdr {
            largura: 100_000,
            altura: 100_000,
            pixels: vec![],
        },
    ];
    for imagem in invalidas {
        let mut opcoes = opcoes_manual(0.0, 40.0);
        opcoes.ceu = Ceu::Hdr(Arc::new(imagem));
        let img = desenhar_realista(&mut r, &camera_do_ceu(), &opcoes, 32, 32);
        assert!(
            img == procedural,
            "o HDR inválido deveria virar o céu procedural"
        );
    }
}

#[test]
fn trocar_o_hdr_de_arquivo_sempre_troca_o_ceu() {
    // A chave do céu segura o `Arc` do HDR (e compara com `ptr_eq`): o endereço de um HDR solto não
    // pode ser reaproveitado por outro e enganar a chave (ABA).
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(Arc::new(CenaVista::vazia()), [0.0; 3]);
    let camera = camera_do_ceu();
    let i = ((16 * 32 + 16) * 4) as usize;
    let mut opcoes = opcoes_manual(0.0, 40.0);
    opcoes.exposicao_ev = 12.0;
    for k in 0..40 {
        let cor = if k % 2 == 0 {
            [1.0, 0.02, 0.02]
        } else {
            [0.02, 0.02, 1.0]
        };
        // O antigo sai de `opcoes` antes de o novo nascer.
        opcoes.ceu = Ceu::default();
        opcoes.ceu = Ceu::Hdr(Arc::new(hdr_uniforme(64, 32, cor)));
        let img = desenhar_realista(&mut r, &camera, &opcoes, 32, 32);
        let azul = img.dados[i + 2] > img.dados[i];
        assert_eq!(
            azul,
            k % 2 == 1,
            "k={k}: o céu não acompanhou a troca do HDR"
        );
    }
    // O renderizador mantém o HDR vivo enquanto ele é o céu atual (é isso que impede o reuso do
    // endereço) e o solta quando o céu muda.
    let hdr = Arc::new(hdr_uniforme(64, 32, [1.0; 3]));
    let fraca = Arc::downgrade(&hdr);
    opcoes.ceu = Ceu::Hdr(hdr);
    desenhar_realista(&mut r, &camera, &opcoes, 32, 32);
    opcoes.ceu = Ceu::default();
    assert!(
        fraca.upgrade().is_some(),
        "a chave do céu devia segurar o HDR"
    );
    desenhar_realista(&mut r, &camera, &opcoes, 32, 32);
    assert!(
        fraca.upgrade().is_none(),
        "o HDR devia ser solto ao trocar o céu"
    );
}

#[test]
fn o_reflexo_do_ceu_nos_eixos_z_e_y() {
    // Convenção do cubo nos três eixos (o teste do eixo X está acima). Z: um espelho horizontal
    // visto de cima reflete o céu (claro) e visto de baixo reflete o chão (escuro). Y: um espelho
    // voltado para o norte reflete o norte, onde está o sol baixo, e fica mais claro que voltado
    // para o sul. Trocar Y e Z no `reflect`, ou inverter o Y, derruba estes testes.
    let (_guarda, device, queue) = precisa_de_gpu!();
    let espelho = |t: Transformacao, c: f64, l: f64, e: f64| {
        let mut cena = CenaVista::vazia();
        let m = cena.adicionar_aparencia(Aparencia::opaca("metal", [230; 3], 0.08, 1.0));
        cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "espelho".into(),
            MalhaMundo::caixa_orientada(&t, c, l, e, [230; 4]).com_aparencia(m),
        );
        Arc::new(cena)
    };
    let mut opcoes = opcoes_manual(0.0, 8.0);
    opcoes.sol.ligado = false;
    opcoes.oclusao_ambiente = false;
    let camera = |olho: [f64; 3], alvo: [f64; 3]| CameraVista {
        olho,
        alvo,
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 20.0,
        },
        perto: 100.0,
        longe: 20_000.0,
    };
    // Z: chapa horizontal de 2 x 2 m em z = 0.
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(
        espelho(
            Transformacao::translacao(-1000.0, -1000.0, -5.0),
            2000.0,
            2000.0,
            10.0,
        ),
        [0.0; 3],
    );
    let de_cima = desenhar_realista(
        &mut r,
        &camera([0.0, -3000.0, 3000.0], [0.0; 3]),
        &opcoes,
        64,
        64,
    );
    let de_baixo = desenhar_realista(
        &mut r,
        &camera([0.0, -3000.0, -3000.0], [0.0; 3]),
        &opcoes,
        64,
        64,
    );
    let (c, b) = (media(&de_cima, 32, 32, 4), media(&de_baixo, 32, 32, 4));
    // Certo: cerca de 4 vezes; com Y e Z trocados no `reflect`, cerca de 1,3.
    assert!(c > 2.0 * b, "de cima {c}, de baixo {b}");
    // Y: chapa vertical em y = 0 (normal ±Y); o sol está ao norte (+Y com norte 0).
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(
        espelho(
            Transformacao::translacao(-1000.0, -5.0, 0.0),
            2000.0,
            10.0,
            2000.0,
        ),
        [0.0; 3],
    );
    let do_norte = desenhar_realista(
        &mut r,
        &camera([0.0, 3000.0, 1000.0], [0.0, 0.0, 1000.0]),
        &opcoes,
        64,
        64,
    );
    let do_sul = desenhar_realista(
        &mut r,
        &camera([0.0, -3000.0, 1000.0], [0.0, 0.0, 1000.0]),
        &opcoes,
        64,
        64,
    );
    let (n, s) = (media(&do_norte, 32, 32, 4), media(&do_sul, 32, 32, 4));
    assert!(n > 1.25 * s, "do norte {n}, do sul {s}");
}

fn srgb_para_linear(v: u8) -> f32 {
    let c = f32::from(v) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[test]
fn o_antisserrilhado_da_imagem_final_soma_em_luz_linear() {
    // A média dos quadros do acúmulo é feita em linear, e só depois vem a codificação sRGB. Num
    // pixel de borda meio coberto por um objeto claro sobre um fundo escuro, a média em luz dá um
    // valor mais alto que a média dos valores já codificados em sRGB (que escurece a borda).
    // Referência: a mesma cena com o dobro da resolução (1 amostra, sem FXAA), reduzida por blocos
    // 2 x 2 em luz linear e em sRGB; nos pixels de borda a imagem final tem de ficar bem mais
    // perto da primeira.
    let (_guarda, device, queue) = precisa_de_gpu!();
    // Um bloco escuro de 1 x 1 m, de frente para a câmera, diante do céu claro e do chão.
    let mut cena = CenaVista::vazia();
    let escuro = cena.adicionar_aparencia(Aparencia::opaca("escuro", [20, 20, 20], 0.9, 0.0));
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "bloco".into(),
        MalhaMundo::caixa_orientada(
            &Transformacao::translacao(-500.0, -50.0, 200.0),
            1000.0,
            100.0,
            1000.0,
            [20; 4],
        )
        .com_aparencia(escuro),
    );
    let camera = CameraVista {
        olho: [300.0, -3500.0, 700.0],
        alvo: [0.0, 0.0, 700.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 30.0,
        },
        perto: 100.0,
        longe: 20_000.0,
    };
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(Arc::new(cena), camera.alvo);
    let mut final_ = opcoes_manual(90.0, 35.0);
    final_.qualidade = QualidadeRealista::imagem_final();
    final_.exposicao_ev = 14.0;
    let (l, a) = (240u32, 135u32);
    let boa = desenhar_realista(&mut r, &camera, &final_, l, a);
    let mut grande = final_.clone();
    grande.qualidade.amostras_antisserrilhado = 1;
    grande.qualidade.fxaa = false;
    let ref2x = desenhar_realista(&mut r, &camera, &grande, 2 * l, 2 * a);
    let (mut vies_lin, mut vies_srgb, mut bordas) = (0.0f32, 0.0f32, 0u32);
    for y in 0..a {
        for x in 0..l {
            let sub: Vec<f32> = (0..4)
                .map(|k| {
                    let (xx, yy) = (2 * x + (k & 1), 2 * y + (k >> 1));
                    luminancia(&ref2x, xx, yy)
                })
                .collect();
            let (mn, mx) = sub
                .iter()
                .fold((f32::MAX, f32::MIN), |(p, q), v| (p.min(*v), q.max(*v)));
            if mx - mn < 0.3 {
                continue;
            }
            bordas += 1;
            let i = ((y * l + x) * 4 + 1) as usize;
            let obtido = f32::from(boa.dados[i]) / 255.0;
            let (mut soma_lin, mut soma_srgb) = (0.0f32, 0.0f32);
            for k in 0..4u32 {
                let j = (((2 * y + (k >> 1)) * 2 * l + 2 * x + (k & 1)) * 4 + 1) as usize;
                soma_lin += srgb_para_linear(ref2x.dados[j]);
                soma_srgb += f32::from(ref2x.dados[j]) / 255.0;
            }
            let ref_lin = {
                let v = soma_lin / 4.0;
                if v <= 0.003_130_8 {
                    v * 12.92
                } else {
                    1.055 * v.powf(1.0 / 2.4) - 0.055
                }
            };
            vies_lin += obtido - ref_lin;
            vies_srgb += obtido - soma_srgb / 4.0;
        }
    }
    assert!(bordas >= 20, "poucos pixels de borda: {bordas}");
    let (vies_lin, vies_srgb) = (vies_lin / bordas as f32, vies_srgb / bordas as f32);
    // Média em luz: o viés contra a referência linear fica perto de zero (+0,02 aqui). Média em sRGB:
    // as bordas escurecem (−0,06) e ficam perto da referência em sRGB.
    assert!(
        vies_lin > -0.03 && vies_lin.abs() < 0.5 * vies_srgb.abs(),
        "bordas ({bordas} pixels): viés contra a média em luz {vies_lin}, contra a média em sRGB {vies_srgb}"
    );
}

// ---------------------------------------------------------------------------------------------
// Texturas e veio
// ---------------------------------------------------------------------------------------------

/// Uma placa de 1 m x 1 m x 18 mm no chão, vista de cima, com a aparência dada.
fn cena_da_placa(
    textura: Option<vista3d::realista::texturas::TexturaCena>,
    eixo: vista3d::EixoLocal,
) -> Arc<CenaVista> {
    let mut c = CenaVista::vazia();
    let mut a = Aparencia::opaca("placa", [128, 128, 128], 0.9, 0.0);
    if let Some(t) = textura {
        a.textura_cor = Some(c.adicionar_textura(t));
    }
    let id = c.adicionar_aparencia(a);
    let placa = MalhaMundo::caixa_orientada_veio(
        &Transformacao::translacao(-500.0, -500.0, 0.0),
        1000.0,
        1000.0,
        18.0,
        [128, 128, 128, 255],
        eixo,
    )
    .com_aparencia(id);
    c.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "placa".into(),
        placa,
    );
    Arc::new(c)
}

fn camera_de_cima() -> CameraVista {
    CameraVista {
        olho: [0.0, 0.0, 1500.0],
        alvo: [0.0, 0.0, 0.0],
        // Para cima na imagem = +Y do mundo.
        cima: [0.0, 1.0, 0.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 40.0,
        },
        perto: 100.0,
        longe: 10_000.0,
    }
}

/// Qualidade barata, com texturas pequenas (a geração em CPU de uma 2048 é lenta em debug).
fn opcoes_de_textura() -> OpcoesRealista {
    let mut o = opcoes_manual(0.0, 90.0);
    o.exposicao_ev = 13.5;
    o.qualidade.lado_textura = 256;
    o.oclusao_ambiente = false;
    o
}

/// Madeira de contraste máximo (listras brancas e pretas): o veio corre ao longo de U.
fn madeira_preto_e_branco() -> vista3d::realista::texturas::TexturaCena {
    vista3d::realista::texturas::TexturaCena::gerada(modelo::PadraoMaterial::Madeira {
        cor_clara: [255, 255, 255],
        cor_escura: [0, 0, 0],
        espacamento_mm: 12.0,
        semente: 5,
    })
}

/// Energia dos gradientes horizontal e vertical (soma de |diferença| entre vizinhos) de um bloco
/// da imagem.
fn gradientes(img: &ImagemCor, x0: u32, y0: u32, lado: u32) -> (f32, f32) {
    let (mut gx, mut gy) = (0.0, 0.0);
    for y in y0..y0 + lado {
        for x in x0..x0 + lado {
            let l = luminancia(img, x, y);
            gx += (luminancia(img, x + 1, y) - l).abs();
            gy += (luminancia(img, x, y + 1) - l).abs();
        }
    }
    (gx, gy)
}

#[test]
fn a_textura_aparece_na_placa_e_so_nela_e_desligada_fica_lisa() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let camera = camera_de_cima();
    let opcoes = opcoes_de_textura();
    let (l, a) = (256, 256);
    let desenhar = |cena: Arc<CenaVista>| {
        let mut r = Renderizador::novo(&device, &queue);
        r.definir_cena(cena, camera.alvo);
        desenhar_realista(&mut r, &camera, &opcoes, l, a)
    };
    let com = desenhar(cena_da_placa(
        Some(madeira_preto_e_branco()),
        vista3d::EixoLocal::X,
    ));
    let sem = desenhar(cena_da_placa(None, vista3d::EixoLocal::X));
    // No miolo da placa: com textura há muito contraste; sem ela a placa é lisa.
    let (cx, cy, lado) = (96, 96, 64);
    let (gx, gy) = gradientes(&com, cx, cy, lado);
    let (sx, sy) = gradientes(&sem, cx, cy, lado);
    assert!(gx + gy > 8.0 * (sx + sy), "com {gx}+{gy}, sem {sx}+{sy}");
    // Fora da placa (o canto da imagem, onde só há céu) não há listras: o céu é liso.
    let (ex, ey) = gradientes(&com, 2, 2, 24);
    assert!(ex + ey < 0.25 * (gx + gy), "fora {ex}+{ey}");
}

#[test]
fn o_veio_gira_com_o_eixo_da_chapa_listras_horizontais_ou_verticais() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let camera = camera_de_cima();
    let opcoes = opcoes_de_textura();
    let (l, a) = (256, 256);
    let medir = |eixo| {
        let mut r = Renderizador::novo(&device, &queue);
        r.definir_cena(
            cena_da_placa(Some(madeira_preto_e_branco()), eixo),
            camera.alvo,
        );
        let img = desenhar_realista(&mut r, &camera, &opcoes, l, a);
        gradientes(&img, 96, 96, 64)
    };
    // Veio ao longo de X (a tela, com +Y para cima, mostra X na horizontal): listras horizontais,
    // então o brilho muda ao descer (gradiente vertical forte, horizontal fraco).
    let (hx, hy) = medir(vista3d::EixoLocal::X);
    assert!(hy > 3.0 * hx, "veio em X: gx {hx} gy {hy}");
    // Veio ao longo de Y: listras verticais.
    let (vx, vy) = medir(vista3d::EixoLocal::Y);
    assert!(vx > 3.0 * vy, "veio em Y: gx {vx} gy {vy}");
}

fn png_metade_vermelha_metade_azul() -> Vec<u8> {
    let mut img = image::RgbaImage::new(64, 32);
    for (x, _, p) in img.enumerate_pixels_mut() {
        *p = if x < 32 {
            image::Rgba([230, 20, 20, 255])
        } else {
            image::Rgba([20, 20, 230, 255])
        };
    }
    let mut s = std::io::Cursor::new(Vec::new());
    img.write_to(&mut s, image::ImageFormat::Png).unwrap();
    s.into_inner()
}

/// Alternar entre duas qualidades (navegação ↔ imagem final) gera cada conjunto de textura uma
/// vez só: o que sai de uso fica guardado na GPU e volta sem gerar nada, com a mesma imagem.
#[test]
fn alternar_a_qualidade_nao_regenera_as_texturas() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let camera = camera_de_cima();
    let mut pequena = opcoes_de_textura();
    pequena.qualidade.lado_textura = 128;
    let mut grande = opcoes_de_textura();
    grande.qualidade.lado_textura = 256;
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(
        cena_da_placa(Some(madeira_preto_e_branco()), vista3d::EixoLocal::X),
        camera.alvo,
    );
    let a1 = desenhar_realista(&mut r, &camera, &pequena, 96, 96);
    assert_eq!(r.conjuntos_de_textura_gerados(), 1);
    assert_eq!(r.memoria_realista().unwrap().texturas_guardadas, 0);
    let b1 = desenhar_realista(&mut r, &camera, &grande, 96, 96);
    assert_eq!(r.conjuntos_de_textura_gerados(), 2);
    assert!(r.memoria_realista().unwrap().texturas_guardadas > 0);
    // Voltar e ir de novo: nada é gerado, e as imagens são as mesmas.
    let a2 = desenhar_realista(&mut r, &camera, &pequena, 96, 96);
    let b2 = desenhar_realista(&mut r, &camera, &grande, 96, 96);
    assert_eq!(
        r.conjuntos_de_textura_gerados(),
        2,
        "regenerou o que estava guardado"
    );
    assert_eq!(a1.dados, a2.dados);
    assert_eq!(b1.dados, b2.dados);
}

/// A madeira de contraste máximo com outra semente (outro conteúdo, mesmo tamanho).
fn madeira_com_semente(semente: u32) -> vista3d::realista::texturas::TexturaCena {
    vista3d::realista::texturas::TexturaCena::gerada(modelo::PadraoMaterial::Madeira {
        cor_clara: [255, 255, 255],
        cor_escura: [0, 0, 0],
        espacamento_mm: 12.0,
        semente,
    })
}

/// Editar o material (a textura muda) empurra o conjunto antigo para o guardado, mas só o mais
/// recente fica (o "desfazer"): cada edição não empilha um conjunto inteiro de texturas na GPU. E
/// desfazer a última edição volta ao conjunto guardado sem gerar nada.
#[test]
fn editar_o_material_so_guarda_o_conjunto_anterior_para_desfazer() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let camera = camera_de_cima();
    let opcoes = opcoes_de_textura();
    let mut r = Renderizador::novo(&device, &queue);
    let cena = |semente| cena_da_placa(Some(madeira_com_semente(semente)), vista3d::EixoLocal::X);
    r.definir_cena(cena(5), camera.alvo);
    let antes = desenhar_realista(&mut r, &camera, &opcoes, 96, 96);
    for semente in 6..12 {
        r.definir_cena(cena(semente), camera.alvo);
        desenhar_realista(&mut r, &camera, &opcoes, 96, 96);
        let m = r.memoria_realista().unwrap();
        assert!(
            m.texturas_guardadas <= m.texturas,
            "semente {semente}: {} B guardados contra {} B em uso (só um conjunto)",
            m.texturas_guardadas,
            m.texturas
        );
    }
    assert_eq!(r.conjuntos_de_textura_gerados(), 7);
    assert!(r.memoria_realista().unwrap().texturas_guardadas > 0);
    // Desfazer a última edição: volta do guardado, sem gerar.
    r.definir_cena(cena(10), camera.alvo);
    desenhar_realista(&mut r, &camera, &opcoes, 96, 96);
    assert_eq!(r.conjuntos_de_textura_gerados(), 7, "regenerou o desfazer");
    // Já o conteúdo original, de 6 edições atrás, foi solto: gera de novo, com a mesma imagem.
    r.definir_cena(cena(5), camera.alvo);
    let depois = desenhar_realista(&mut r, &camera, &opcoes, 96, 96);
    assert_eq!(r.conjuntos_de_textura_gerados(), 8);
    assert_eq!(antes.dados, depois.dados);
}

/// Sair do Realista (desenhar em outro modo) solta os conjuntos guardados; o em uso fica.
#[test]
fn sair_do_realista_solta_os_conjuntos_guardados() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let camera = camera_de_cima();
    let mut pequena = opcoes_de_textura();
    pequena.qualidade.lado_textura = 128;
    let mut grande = opcoes_de_textura();
    grande.qualidade.lado_textura = 256;
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(
        cena_da_placa(Some(madeira_preto_e_branco()), vista3d::EixoLocal::X),
        camera.alvo,
    );
    desenhar_realista(&mut r, &camera, &pequena, 96, 96);
    desenhar_realista(&mut r, &camera, &grande, 96, 96);
    let m = r.memoria_realista().unwrap();
    assert!(m.texturas_guardadas > 0 && m.texturas > 0);
    r.desenhar(&camera, &OpcoesDesenho::default(), 96, 96);
    let fora = r.memoria_realista().unwrap();
    assert_eq!(fora.texturas_guardadas, 0, "o guardado ficou na GPU");
    assert_eq!(fora.texturas, m.texturas, "o conjunto em uso deve ficar");
}

/// Só fotos (nenhuma textura com relevo): o array de normais é de 1 x 1 e a memória confere com a
/// estimada.
#[test]
fn so_com_fotos_o_array_de_normais_e_de_1_por_1() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let camera = camera_de_cima();
    let opcoes = opcoes_de_textura();
    let foto = vista3d::realista::texturas::TexturaCena::foto(
        png_metade_vermelha_metade_azul(),
        [2000.0, 1000.0],
    );
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(
        cena_da_placa(Some(foto), vista3d::EixoLocal::X),
        camera.alvo,
    );
    desenhar_realista(&mut r, &camera, &opcoes, 64, 64);
    // A foto decodificada não fica na RAM depois de subir para a GPU.
    assert_eq!(r.imagens_realista_em_ram(), 0);
    let m = r.memoria_realista().unwrap();
    let esperado = vista3d::realista::texturas::bytes_dos_arrays(256, 1, 0);
    assert_eq!(m.texturas, esperado);
    assert!(m.texturas < 2 * 1024 * 1024, "{} B", m.texturas);
}

#[test]
fn a_foto_do_catalogo_cobre_o_tamanho_pedido_e_a_ruim_cai_na_cor_e_avisa() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let camera = camera_de_cima();
    let opcoes = opcoes_de_textura();
    let (l, a) = (256, 256);
    // A foto de 2000 x 1000 mm: a placa de 1000 x 1000 mostra só a metade esquerda (vermelha).
    let foto = vista3d::realista::texturas::TexturaCena::foto(
        png_metade_vermelha_metade_azul(),
        [2000.0, 1000.0],
    );
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(
        cena_da_placa(Some(foto), vista3d::EixoLocal::X),
        camera.alvo,
    );
    let img = desenhar_realista(&mut r, &camera, &opcoes, l, a);
    let px = |x: u32, y: u32| {
        let i = ((y * img.largura + x) * 4) as usize;
        [img.dados[i], img.dados[i + 1], img.dados[i + 2]]
    };
    let c = px(128, 128);
    assert!(c[0] > c[2] + 40, "esperava vermelho no meio: {c:?}");
    assert!(r.avisos_realista().is_empty());
    // Foto estragada: a placa fica na cor cinza do material e o aviso diz o material.
    let ruim =
        vista3d::realista::texturas::TexturaCena::foto(b"nao e png".to_vec(), [1000.0, 1000.0]);
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(
        cena_da_placa(Some(ruim), vista3d::EixoLocal::X),
        camera.alvo,
    );
    let img = desenhar_realista(&mut r, &camera, &opcoes, l, a);
    let i = ((128 * img.largura + 128) * 4) as usize;
    let c = [img.dados[i], img.dados[i + 1], img.dados[i + 2]];
    assert!(
        (i32::from(c[0]) - i32::from(c[2])).abs() < 12,
        "cinza esperado: {c:?}"
    );
    let avisos = r.avisos_realista();
    assert!(avisos.iter().any(|a| a.contains("placa")), "{avisos:?}");
}

// ---------------------------------------------------------------------------------------------
// Luzes artificiais (pontual, spot, fita de LED)
// ---------------------------------------------------------------------------------------------

use vista3d::realista::Luz;

/// Só as luzes: sem sol, sem céu, sem oclusão de ambiente.
fn opcoes_so_luzes(luzes: Vec<Luz>) -> OpcoesRealista {
    let mut o = opcoes_manual(0.0, 90.0);
    o.sol.intensidade = 0.0;
    o.intensidade_ceu = 0.0;
    o.oclusao_ambiente = false;
    o.exposicao_ev = 6.0;
    o.luzes = luzes;
    o
}

fn cor_em(img: &ImagemCor, x: u32, y: u32) -> [f32; 3] {
    let i = ((y * img.largura + x) * 4) as usize;
    [
        f32::from(img.dados[i]) / 255.0,
        f32::from(img.dados[i + 1]) / 255.0,
        f32::from(img.dados[i + 2]) / 255.0,
    ]
}

/// Desenha a placa (lisa) vista de cima com as opções dadas, em `256 x 256`.
fn placa_com(
    device: &wgpu_::Device,
    queue: &wgpu_::Queue,
    opcoes: &OpcoesRealista,
) -> (ImagemCor, CameraVista) {
    let camera = camera_de_cima();
    let mut r = Renderizador::novo(device, queue);
    r.definir_cena(cena_da_placa(None, vista3d::EixoLocal::X), camera.alvo);
    let img = desenhar_realista(&mut r, &camera, opcoes, 256, 256);
    (img, camera)
}

/// Luminância da placa a `(x, y)` mm do centro (a placa tem a face de cima em z = 18).
fn lum_da_placa(img: &ImagemCor, camera: &CameraVista, x: f64, y: f64) -> f32 {
    let (px, py) = pixel_de(camera, [x, y, 18.0], img.largura, img.altura);
    media(img, px, py, 2)
}

#[test]
fn sem_luzes_e_sem_sol_a_placa_e_preta_e_uma_luz_pontual_a_acende_e_cai_com_a_distancia() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let (escuro, camera) = placa_com(&device, &queue, &opcoes_so_luzes(Vec::new()));
    assert!(lum_da_placa(&escuro, &camera, 0.0, 0.0) < 0.02);

    let luz = Luz::pontual([0.0, 0.0, 700.0], 800.0, 4000.0);
    let (img, camera) = placa_com(&device, &queue, &opcoes_so_luzes(vec![luz.clone()]));
    let (centro, meio, borda) = (
        lum_da_placa(&img, &camera, 0.0, 0.0),
        lum_da_placa(&img, &camera, 300.0, 0.0),
        lum_da_placa(&img, &camera, 480.0, 480.0),
    );
    assert!(centro > 0.1, "o centro devia acender: {centro}");
    assert!(
        centro > 1.06 * meio && meio > 1.15 * borda,
        "devia cair com a distância: {centro} > {meio} > {borda}"
    );
    // Simétrica em torno da luz.
    let oposto = lum_da_placa(&img, &camera, -300.0, 0.0);
    assert!((meio - oposto).abs() < 0.03, "{meio} contra {oposto}");

    // Mais lúmens, mais luz.
    let mais = Luz::pontual([0.0, 0.0, 700.0], 1600.0, 4000.0);
    let (img2, _) = placa_com(&device, &queue, &opcoes_so_luzes(vec![mais]));
    assert!(lum_da_placa(&img2, &camera, 0.0, 0.0) > 1.15 * centro);

    // Uma luz fora do alcance (60 m ao lado) não acende nada.
    let longe = Luz::pontual([60_000.0, 0.0, 700.0], 800.0, 4000.0);
    let (img3, _) = placa_com(&device, &queue, &opcoes_so_luzes(vec![longe]));
    assert!(lum_da_placa(&img3, &camera, 0.0, 0.0) < 0.02);
}

#[test]
fn o_spot_faz_um_cone_e_a_direcao_importa() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    // Spot a 800 mm de altura, 40 graus de abertura: o disco no chão tem uns 290 mm de raio.
    let apontado = |direcao: [f64; 3]| {
        let mut l = Luz::spot([0.0, 0.0, 818.0], direcao, 40.0, 0.2, 800.0, 3000.0);
        l.sombra = false;
        l
    };
    let (img, camera) = placa_com(
        &device,
        &queue,
        &opcoes_so_luzes(vec![apontado([0.0, 0.0, -1.0])]),
    );
    let dentro = lum_da_placa(&img, &camera, 100.0, 0.0);
    let fora = lum_da_placa(&img, &camera, 450.0, 0.0);
    assert!(dentro > 0.1, "dentro do cone: {dentro}");
    assert!(fora < 0.04, "fora do cone: {fora}");
    assert!(dentro > 6.0 * fora);
    // Apontado para cima não acende a placa.
    let (cima, _) = placa_com(
        &device,
        &queue,
        &opcoes_so_luzes(vec![apontado([0.0, 0.0, 1.0])]),
    );
    assert!(lum_da_placa(&cima, &camera, 100.0, 0.0) < 0.02);
}

#[test]
fn a_fita_de_led_ilumina_uma_faixa_ao_longo_do_segmento() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    // Fita de 600 mm ao longo de X, y = 0, a 250 mm da placa, emitindo para baixo.
    let fita = Luz::fita(
        [-300.0, 0.0, 268.0],
        [300.0, 0.0, 268.0],
        [0.0, 0.0, -1.0],
        900.0,
        3000.0,
    );
    let (img, camera) = placa_com(&device, &queue, &opcoes_so_luzes(vec![fita]));
    let (na_faixa, ao_lado, alem) = (
        lum_da_placa(&img, &camera, 0.0, 0.0),
        lum_da_placa(&img, &camera, 0.0, 400.0),
        lum_da_placa(&img, &camera, 480.0, 0.0),
    );
    assert!(na_faixa > 0.1, "sob a fita: {na_faixa}");
    assert!(
        na_faixa > 1.6 * ao_lado,
        "{na_faixa} contra o lado {ao_lado}"
    );
    assert!(na_faixa > 1.3 * alem, "{na_faixa} contra o além {alem}");
    // Quase uniforme ao longo do segmento (longe das pontas).
    let (a, b) = (
        lum_da_placa(&img, &camera, -120.0, 0.0),
        lum_da_placa(&img, &camera, 120.0, 0.0),
    );
    assert!(
        (a - b).abs() < 0.04 && (a - na_faixa).abs() < 0.08,
        "{a} {b} {na_faixa}"
    );
}

#[test]
fn a_temperatura_de_cor_tinge_a_luz() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let cor_com = |k: f64| {
        let (img, camera) = placa_com(
            &device,
            &queue,
            &opcoes_so_luzes(vec![Luz::pontual([0.0, 0.0, 700.0], 800.0, k)]),
        );
        let (px, py) = pixel_de(&camera, [0.0, 0.0, 18.0], 256, 256);
        cor_em(&img, px, py)
    };
    let (quente, neutra, fria) = (cor_com(2700.0), cor_com(6500.0), cor_com(10000.0));
    assert!(quente[0] > 1.2 * quente[2], "quente: {quente:?}");
    assert!(fria[2] > 1.05 * fria[0], "fria: {fria:?}");
    let razao = neutra[0] / neutra[2].max(1e-3);
    assert!(
        razao > 0.8 && razao < 1.25,
        "6500 K quase neutra: {neutra:?}"
    );
}

#[test]
fn a_sombra_do_spot_cai_atras_da_chapa_e_desligada_some() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let camera = camera_da_chapa();
    let (l, a) = (640, 360);
    let spot = |sombra: bool| {
        // Em +X, a 1 m de altura, apontado para o chão atrás da chapa (em −X): a sombra da chapa
        // (500 mm de altura) vai de x = −600 a x = 0.
        let mut s = Luz::spot(
            [600.0, 0.0, 1000.0],
            [-900.0, 0.0, -1000.0],
            100.0,
            0.1,
            3000.0,
            4000.0,
        );
        s.sombra = sombra;
        s
    };
    let razao = |sombra: bool| {
        let mut r = Renderizador::novo(&device, &queue);
        r.definir_cena(cena_da_chapa(), camera.alvo);
        let img = desenhar_realista(&mut r, &camera, &opcoes_so_luzes(vec![spot(sombra)]), l, a);
        let (xs, ys) = pixel_de(&camera, [-300.0, 0.0, 0.0], l, a);
        let (xl, yl) = pixel_de(&camera, [300.0, 0.0, 0.0], l, a);
        let (na_sombra, na_luz) = (media(&img, xs, ys, 3), media(&img, xl, yl, 3));
        assert!(na_luz > 0.1, "o chão iluminado ficou escuro: {na_luz}");
        na_luz / na_sombra.max(1e-3)
    };
    let com = razao(true);
    let sem = razao(false);
    assert!(com > 4.0, "com sombra: {com}");
    assert!(sem < 2.5, "sem sombra o lado de lá é só mais fraco: {sem}");
}

#[test]
fn as_luzes_sao_deterministicas_e_mil_luzes_nao_quebram() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut luzes = Vec::new();
    for i in 0..1100 {
        let (x, y) = (
            f64::from(i % 33) * 40.0 - 640.0,
            f64::from(i / 33) * 40.0 - 640.0,
        );
        luzes.push(Luz::pontual([x, y, 300.0], 40.0, 3000.0 + f64::from(i)));
    }
    let o = opcoes_so_luzes(luzes);
    let (a, camera) = placa_com(&device, &queue, &o);
    let (b, _) = placa_com(&device, &queue, &o);
    assert!(a.dados == b.dados, "mesmas luzes, mesmos bytes");
    assert!(lum_da_placa(&a, &camera, 0.0, 0.0) > 0.05);
}

// ---------------------------------------------------------------------------------------------
// Vidro
// ---------------------------------------------------------------------------------------------

/// A placa com madeira em preto e branco e, sobre a metade de +X dela, uma vidraça de 4 mm a 80 mm
/// de altura (branca, com a transparência dada).
fn cena_da_placa_com_vidraca(transparencia: f32) -> Arc<CenaVista> {
    let mut c = CenaVista::vazia();
    let mut a = Aparencia::opaca("placa", [128, 128, 128], 0.9, 0.0);
    a.textura_cor = Some(c.adicionar_textura(madeira_preto_e_branco()));
    let placa_id = c.adicionar_aparencia(a);
    let mut v = Aparencia::opaca("vidraca", [255, 255, 255], 0.05, 0.0);
    v.transparencia = transparencia;
    let vidro_id = c.adicionar_aparencia(v);
    let placa = MalhaMundo::caixa_orientada_veio(
        &Transformacao::translacao(-500.0, -500.0, 0.0),
        1000.0,
        1000.0,
        18.0,
        [128, 128, 128, 255],
        vista3d::EixoLocal::X,
    )
    .com_aparencia(placa_id);
    let vidraca = MalhaMundo::caixa_orientada(
        &Transformacao::translacao(0.0, -500.0, 80.0),
        500.0,
        1000.0,
        4.0,
        [255, 255, 255, 255],
    )
    .com_aparencia(vidro_id);
    for (nome, m) in [("placa", placa), ("vidraca", vidraca)] {
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            nome.into(),
            m,
        );
    }
    Arc::new(c)
}

#[test]
fn o_vidro_deixa_ver_o_que_esta_atras_e_sem_transparencia_vira_parede() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let camera = camera_de_cima();
    let mut opcoes = opcoes_de_textura();
    // Menos exposição: a curva de tom comprime os claros e esconderia o filtro do vidro.
    opcoes.exposicao_ev = 15.0;
    let desenhar = |transparencia: f32| {
        let mut r = Renderizador::novo(&device, &queue);
        r.definir_cena(cena_da_placa_com_vidraca(transparencia), camera.alvo);
        let img = desenhar_realista(&mut r, &camera, &opcoes, 256, 256);
        let m = r.memoria_realista().expect("o Realista foi usado");
        (img, m)
    };
    // A mesma placa sem a vidraça: a referência do que há "atrás" do vidro.
    let sem_vidraca = {
        let mut r = Renderizador::novo(&device, &queue);
        r.definir_cena(
            cena_da_placa(Some(madeira_preto_e_branco()), vista3d::EixoLocal::X),
            camera.alvo,
        );
        desenhar_realista(&mut r, &camera, &opcoes, 256, 256)
    };
    // Um bloco de 64 x 64 px dentro da placa, sob o vidro (metade de +X), com a madeira de listras
    // pretas e brancas.
    let (dir, lado, y0) = (150, 64, 96);
    let medida = |img: &ImagemCor, x0: u32| {
        let (gx, gy) = gradientes(img, x0, y0, lado);
        let brilho = media(img, x0 + lado / 2, y0 + lado / 2, lado / 2 - 2);
        (gx + gy, brilho)
    };

    let (vidro, memoria) = desenhar(0.9);
    let (g_esq, b_esq) = medida(&sem_vidraca, dir);
    let (g_dir, b_dir) = medida(&vidro, dir);
    // Sob o vidro ainda se vê a madeira (o contraste continua alto), um pouco mais escura.
    assert!(
        g_dir > 0.45 * g_esq,
        "contraste sob o vidro {g_dir} contra {g_esq}"
    );
    assert!(
        b_dir < 0.98 * b_esq && b_dir > 0.4 * b_esq,
        "o vidro filtra: {b_dir} contra {b_esq}"
    );
    // Com vidro, os índices opacos e de vidro entram na geometria da memória.
    let triangulos = 24;
    assert_eq!(
        memoria,
        vista3d::realista::memoria_estimada_completa(
            256,
            256,
            &opcoes,
            &vista3d::realista::ConteudoDaCena {
                triangulos,
                aparencias: 2,
                texturas: (1, 1),
                com_espelho: false,
                triangulos_de_vidro: 12,
                indireta_da_vista: 0,
            },
        )
    );

    // Sem transparência a vidraça é uma chapa branca opaca: esconde a madeira.
    let (opaco, _) = desenhar(0.0);
    let (g_op, b_op) = medida(&opaco, dir);
    assert!(
        g_op < 0.2 * g_dir,
        "opaca esconde a madeira: {g_op} contra {g_dir}"
    );
    assert!(
        b_op > b_dir * 1.2,
        "a chapa branca é mais clara: {b_op} contra {b_dir}"
    );
}

// ---------------------------------------------------------------------------------------------
// Espelho plano
// ---------------------------------------------------------------------------------------------

/// Espelho de 1 m x 1 m na parede do fundo (face para -Y, em y = 1000) e, ATRÁS da câmera, uma
/// caixa vermelha em +X e uma verde em -X: elas só aparecem no espelho.
fn cena_do_espelho(com_espelho: bool) -> Arc<CenaVista> {
    let mut c = CenaVista::vazia();
    let mut e = Aparencia::opaca("espelho", [235, 235, 235], 0.02, 0.0);
    e.reflexo = if com_espelho { 1.0 } else { 0.0 };
    let espelho_id = c.adicionar_aparencia(e);
    let parede_id = c.adicionar_aparencia(Aparencia::opaca("parede", [120, 120, 120], 0.9, 0.0));
    let vermelho = c.adicionar_aparencia(Aparencia::opaca("vermelho", [220, 20, 20], 0.8, 0.0));
    let verde = c.adicionar_aparencia(Aparencia::opaca("verde", [20, 200, 20], 0.8, 0.0));
    let caixas = [
        (
            "espelho",
            Transformacao::translacao(-500.0, 1000.0, 200.0),
            [1000.0, 6.0, 1000.0],
            espelho_id,
        ),
        (
            "parede",
            Transformacao::translacao(-3000.0, 1006.0, 0.0),
            [6000.0, 60.0, 2500.0],
            parede_id,
        ),
        (
            "chao",
            Transformacao::translacao(-3000.0, -4000.0, -20.0),
            [6000.0, 5100.0, 20.0],
            parede_id,
        ),
        (
            "vermelha",
            Transformacao::translacao(250.0, -3100.0, 0.0),
            [300.0, 300.0, 1500.0],
            vermelho,
        ),
        (
            "verde",
            Transformacao::translacao(-550.0, -3100.0, 0.0),
            [300.0, 300.0, 1500.0],
            verde,
        ),
    ];
    for (nome, t, d, id) in caixas {
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            nome.into(),
            MalhaMundo::caixa_orientada(&t, d[0], d[1], d[2], [128, 128, 128, 255])
                .com_aparencia(id),
        );
    }
    Arc::new(c)
}

fn camera_do_espelho() -> CameraVista {
    CameraVista {
        olho: [0.0, -2500.0, 700.0],
        alvo: [0.0, 1000.0, 700.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 40.0,
        },
        perto: 100.0,
        longe: 30_000.0,
    }
}

#[test]
fn o_espelho_mostra_o_que_esta_atras_da_camera_do_lado_certo() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let camera = camera_do_espelho();
    let (l, a) = (480, 270);
    let desenhar = |planares: u32, com_espelho: bool| {
        let mut r = Renderizador::novo(&device, &queue);
        r.definir_cena(cena_do_espelho(com_espelho), camera.alvo);
        let mut opcoes = opcoes_manual(200.0, 50.0);
        opcoes.exposicao_ev = 14.0;
        opcoes.qualidade.espelhos_planares = planares;
        let img = desenhar_realista(&mut r, &camera, &opcoes, l, a);
        (
            img,
            r.memoria_realista().expect("o Realista foi usado"),
            opcoes,
        )
    };
    // No espelho, à direita do centro vê-se o vermelho (a caixa em +X) e à esquerda o verde.
    let ponto = |x: f64| {
        let (px, py) = pixel_de(&camera, [x, 1000.0, 700.0], l, a);
        (px, py)
    };
    let cor = |img: &ImagemCor, x: f64| {
        let (px, py) = ponto(x);
        let mut soma = [0.0f32; 3];
        for dy in 0..5 {
            for dx in 0..5 {
                let c = cor_em(img, px - 2 + dx, py - 2 + dy);
                for k in 0..3 {
                    soma[k] += c[k] / 25.0;
                }
            }
        }
        soma
    };
    let (com, memoria, opcoes) = desenhar(1, true);
    let direita = cor(&com, 190.0);
    let esquerda = cor(&com, -190.0);
    assert!(
        direita[0] > 1.5 * direita[1] && direita[0] > 0.12,
        "à direita devia estar o vermelho: {direita:?}"
    );
    assert!(
        esquerda[1] > 1.5 * esquerda[0] && esquerda[1] > 0.12,
        "à esquerda devia estar o verde: {esquerda:?}"
    );
    // Os alvos do reflexo entraram na memória, e a estimativa bate com o que o Realista criou.
    assert!(memoria.espelhos > 2 * u64::from(l) * u64::from(a) * 8);
    assert_eq!(
        memoria,
        vista3d::realista::memoria_estimada_completa(
            l,
            a,
            &opcoes,
            &vista3d::realista::ConteudoDaCena {
                triangulos: 60,
                aparencias: 4,
                texturas: (0, 0),
                com_espelho: true,
                triangulos_de_vidro: 0,
                indireta_da_vista: 0,
            },
        )
    );
    // Desligado (0 espelhos planares) ou sem o reflexo no material, o mesmo ponto é só ambiente.
    let (sem_planar, memoria0, _) = desenhar(0, true);
    let (sem_material, _, _) = desenhar(1, false);
    for img in [&sem_planar, &sem_material] {
        let d = cor(img, 190.0);
        assert!(
            !(d[0] > 1.5 * d[1] && d[0] > 0.12),
            "sem o reflexo planar não há vermelho: {d:?}"
        );
    }
    assert!(memoria0.espelhos < memoria.espelhos);
    // Fora do espelho a imagem é a mesma (a parede cinza).
    let (px, py) = pixel_de(&camera, [1500.0, 1000.0, 700.0], l, a);
    let (c1, c2) = (cor_em(&com, px, py), cor_em(&sem_planar, px, py));
    for k in 0..3 {
        assert!((c1[k] - c2[k]).abs() < 0.02, "a parede muda: {c1:?} {c2:?}");
    }
}

#[test]
fn o_espelho_vale_na_imagem_acumulada_e_e_deterministico() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let camera = camera_do_espelho();
    let (l, a) = (320, 180);
    let desenhar = || {
        let mut r = Renderizador::novo(&device, &queue);
        r.definir_cena(cena_do_espelho(true), camera.alvo);
        let mut opcoes = opcoes_manual(200.0, 50.0);
        opcoes.exposicao_ev = 14.0;
        opcoes.qualidade.amostras_antisserrilhado = 3;
        opcoes.qualidade.fxaa = false;
        opcoes.qualidade.espelhos_planares = 2;
        desenhar_realista(&mut r, &camera, &opcoes, l, a)
    };
    let (a1, a2) = (desenhar(), desenhar());
    assert!(a1.dados == a2.dados, "mesmo quadro, mesmos bytes");
    let (px, py) = pixel_de(&camera, [190.0, 1000.0, 700.0], l, a);
    let c = cor_em(&a1, px, py);
    assert!(
        c[0] > 1.5 * c[1] && c[0] > 0.12,
        "vermelho no espelho: {c:?}"
    );
}

#[test]
fn o_mapa_de_normais_da_relevo_a_luz_rasante_mesmo_com_a_cor_lisa() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    // Azulejo cuja peça e cujo rejunte têm a MESMA cor: a cor é lisa, só o mapa de normais
    // (rejunte afundado) muda a luz. Uma luz baixa, de lado, realça o relevo.
    let relevo =
        vista3d::realista::texturas::TexturaCena::gerada(modelo::PadraoMaterial::Azulejo {
            cor_peca: [128; 3],
            cor_rejunte: [128; 3],
            peca_mm: [188.0, 188.0],
            rejunte_mm: 12.0,
            semente: 4,
        });
    let camera = camera_de_cima();
    let mut opcoes = opcoes_so_luzes(vec![Luz::pontual([-900.0, 0.0, 60.0], 3000.0, 4000.0)]);
    opcoes.qualidade.lado_textura = 512;
    let desenhar = |textura: Option<vista3d::realista::texturas::TexturaCena>| {
        let mut r = Renderizador::novo(&device, &queue);
        r.definir_cena(cena_da_placa(textura, vista3d::EixoLocal::X), camera.alvo);
        desenhar_realista(&mut r, &camera, &opcoes, 256, 256)
    };
    let com = desenhar(Some(relevo));
    let sem = desenhar(None);
    let (gx, gy) = gradientes(&com, 100, 100, 64);
    let (sx, sy) = gradientes(&sem, 100, 100, 64);
    assert!(
        gx + gy > 3.0 * (sx + sy),
        "o relevo do rejunte devia aparecer: com {gx}+{gy}, sem {sx}+{sy}"
    );
}

#[test]
fn o_vidro_reflete_o_ceu_alem_de_filtrar() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    // Placa preta e fosca (quase não reflete) com uma vidraça sobre a metade de +X: só o reflexo do
    // céu (Fresnel x IBL) da vidraça pode clarear essa metade.
    let cena = {
        let mut c = CenaVista::vazia();
        let placa = c.adicionar_aparencia(Aparencia::opaca("placa", [0, 0, 0], 1.0, 0.0));
        let mut v = Aparencia::opaca("vidraca", [255, 255, 255], 0.05, 0.0);
        v.transparencia = 0.9;
        let vidro = c.adicionar_aparencia(v);
        for (nome, t, d, id) in [
            (
                "placa",
                Transformacao::translacao(-500.0, -500.0, 0.0),
                [1000.0, 1000.0, 18.0],
                placa,
            ),
            (
                "vidraca",
                Transformacao::translacao(0.0, -500.0, 80.0),
                [500.0, 1000.0, 4.0],
                vidro,
            ),
        ] {
            c.adicionar(
                ReferenciaObjeto::Decoracao { malha: Id::novo() },
                nome.into(),
                MalhaMundo::caixa_orientada(&t, d[0], d[1], d[2], [0, 0, 0, 255]).com_aparencia(id),
            );
        }
        Arc::new(c)
    };
    let camera = camera_de_cima();
    let mut opcoes = opcoes_so_luzes(Vec::new());
    opcoes.intensidade_ceu = 1.0;
    opcoes.exposicao_ev = 11.0;
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena, camera.alvo);
    let img = desenhar_realista(&mut r, &camera, &opcoes, 256, 256);
    let (x_sem, x_com, y) = (60, 180, 128);
    let sem = media(&img, x_sem, y, 12);
    let com = media(&img, x_com, y, 12);
    assert!(
        com > 1.2 * sem + 0.005,
        "a vidraça devia refletir o céu: com {com}, sem {sem}"
    );
}

// ---------------------------------------------------------------------------------------------
// Luzes (revisão do PR 2): cone de meia intensidade, fita sem "bolinhas", sombra rasante,
// agrupamento por região e luz também no reflexo
// ---------------------------------------------------------------------------------------------

/// Adiciona uma caixa de cor lisa à cena.
fn caixa_lisa(cena: &mut CenaVista, min: [f64; 3], max: [f64; 3], aparencia: u32) {
    let m = MalhaMundo::caixa_orientada(
        &Transformacao::translacao(min[0], min[1], min[2]),
        max[0] - min[0],
        max[1] - min[1],
        max[2] - min[2],
        [200, 200, 200, 255],
    )
    .com_aparencia(aparencia);
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "caixa".into(),
        m,
    );
}

#[test]
fn o_spot_chega_a_meia_intensidade_na_abertura_do_catalogo_com_qualquer_suavidade() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    // Spot de 40° (meia intensidade a 20° do eixo) a 800 mm da placa. Uma luz PONTUAL com a
    // intensidade de meio eixo do spot (2π · I₀ lúmens = Φ / (1 − cos 20°)) acende o ponto a 20°
    // do eixo exatamente como o spot: a mesma intensidade na mesma direção e distância. O fluxo
    // nominal vale com ou sem suavidade, então a intensidade do eixo é a mesma nos dois casos.
    let altura = 800.0;
    let raio_da_abertura = altura * 20f64.to_radians().tan();
    let lumens = 800.0;
    let pontual = Luz::pontual(
        [0.0, 0.0, 18.0 + altura],
        lumens / (1.0 - 20f64.to_radians().cos()),
        3000.0,
    );
    let mut o_ref = opcoes_so_luzes(vec![pontual]);
    o_ref.exposicao_ev = 8.0;
    let (ref_img, camera) = placa_com(&device, &queue, &o_ref);
    let referencia = lum_da_placa(&ref_img, &camera, raio_da_abertura, 0.0);
    assert!(referencia > 0.05, "a referência está escura: {referencia}");
    for suavidade in [0.3, 0.8] {
        let mut spot = Luz::spot(
            [0.0, 0.0, 18.0 + altura],
            [0.0, 0.0, -1.0],
            40.0,
            suavidade,
            lumens,
            3000.0,
        );
        spot.sombra = false;
        let mut o = opcoes_so_luzes(vec![spot]);
        o.exposicao_ev = 8.0;
        let (img, camera) = placa_com(&device, &queue, &o);
        let na_abertura = lum_da_placa(&img, &camera, raio_da_abertura, 0.0);
        assert!(
            (na_abertura - referencia).abs() < 0.12 * referencia,
            "suavidade {suavidade}: a 20° do eixo {na_abertura}, a meia intensidade esperada {referencia}"
        );
        // No eixo o spot é o dobro da pontual de meia intensidade (mais claro).
        let eixo = lum_da_placa(&img, &camera, 0.0, 0.0);
        assert!(eixo > 1.2 * na_abertura, "{eixo} contra {na_abertura}");
    }
}

/// Uma parede vertical lisa e brilhante (rugosidade 0,3) em y = 0 e uma fita de LED de 2940 mm
/// paralela a ela, a 330 mm, em z = 1450, emitindo para baixo (a configuração da cozinha: fita sob
/// os aéreos). A câmera, baixa e longe, vê o reflexo especular da fita na parede: com poucas
/// amostras fixas ele aparece como uma fileira de manchas (as "bolinhas").
fn parede_com_fita() -> (Arc<CenaVista>, CameraVista, Luz) {
    let mut c = CenaVista::vazia();
    let cinza = c.adicionar_aparencia(Aparencia::opaca("parede", [200, 200, 200], 0.3, 0.0));
    caixa_lisa(&mut c, [-3000.0, 0.0, 0.0], [3000.0, 60.0, 2400.0], cinza);
    let camera = CameraVista {
        olho: [0.0, -2500.0, 300.0],
        alvo: [0.0, 0.0, 1300.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 50.0,
        },
        perto: 100.0,
        longe: 20_000.0,
    };
    let fita = Luz::fita(
        [-1470.0, -330.0, 1450.0],
        [1470.0, -330.0, 1450.0],
        [0.0, 0.0, -1.0],
        600.0,
        3000.0,
    );
    (Arc::new(c), camera, fita)
}

#[test]
fn a_fita_de_led_nao_faz_bolinhas_na_parede_brilhante() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let (cena, camera, fita) = parede_com_fita();
    let (l, a) = (960, 540);
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena, camera.alvo);
    let mut o = opcoes_so_luzes(vec![fita]);
    o.exposicao_ev = 4.0;
    let img = desenhar_realista(&mut r, &camera, &o, l, a);
    // Em cada linha da faixa de parede logo abaixo da fita, a ondulação do brilho ao longo de x no
    // meio da fita (longe das pontas, onde o brilho cai de verdade) depois de tirar a tendência
    // suave (média móvel de um período das manchas antigas, 245 mm = ~25 px): uma linha contínua dá
    // ondulação quase nula; 12 amostras fixas dão uma fileira de manchas.
    let (x0, y_alto) = pixel_de(&camera, [-900.0, 0.0, 1440.0], l, a);
    let (x1, y_baixo) = pixel_de(&camera, [900.0, 0.0, 700.0], l, a);
    let (pa, _) = pixel_de(&camera, [-122.5, 0.0, 1000.0], l, a);
    let (pb, _) = pixel_de(&camera, [122.5, 0.0, 1000.0], l, a);
    let janela = (pb - pa).max(3) as usize;
    let mut pior = 0.0f32;
    let mut media_geral = 0.0f32;
    for y in y_alto..=y_baixo {
        let linha: Vec<f32> = (x0..=x1).map(|x| media(&img, x, y, 1)).collect();
        let m = linha.iter().sum::<f32>() / linha.len() as f32;
        media_geral = media_geral.max(m);
        // Tendência: média móvel de uma janela (um período) centrada.
        let mut maior = 0.0f32;
        for i in janela..linha.len().saturating_sub(janela) {
            let tendencia =
                linha[i - janela / 2..=i + janela / 2].iter().sum::<f32>() / (janela + 1) as f32;
            maior = maior.max((linha[i] - tendencia).abs());
        }
        pior = pior.max(maior / m.max(0.05));
    }
    assert!(media_geral > 0.1, "a parede ficou escura: {media_geral}");
    assert!(
        pior < 0.02,
        "ondulação de {:.1} % ao longo da fita (bolinhas)",
        pior * 100.0
    );
}

/// Média da luminância da parede sob a fita (a região visível entre x = -600 e 600, z = 600 a
/// 1400) para uma parede de aparência dada, iluminada por `luzes`.
fn media_da_parede_sob_a_fita(
    device: &wgpu_::Device,
    queue: &wgpu_::Queue,
    aparencia: Aparencia,
    luzes: Vec<Luz>,
) -> f32 {
    let mut c = CenaVista::vazia();
    let ap = c.adicionar_aparencia(aparencia);
    caixa_lisa(&mut c, [-3000.0, 0.0, 0.0], [3000.0, 60.0, 2400.0], ap);
    let (_, camera, _) = parede_com_fita();
    let (l, a) = (480, 270);
    let mut r = Renderizador::novo(device, queue);
    r.definir_cena(Arc::new(c), camera.alvo);
    let mut o = opcoes_so_luzes(luzes);
    o.exposicao_ev = 4.0;
    let img = desenhar_realista(&mut r, &camera, &o, l, a);
    let (xa, ya) = pixel_de(&camera, [-600.0, 0.0, 1400.0], l, a);
    let (xb, yb) = pixel_de(&camera, [600.0, 0.0, 600.0], l, a);
    let mut soma = 0.0;
    let mut n = 0.0;
    for y in ya..yb {
        for x in xa..xb {
            soma += luminancia(&img, x, y);
            n += 1.0;
        }
    }
    soma / n
}

/// A fita analítica e N luzes pontuais ao longo dela, com o mesmo pico de intensidade total (o
/// fluxo por metro vezes o comprimento), têm de dar o mesmo brilho médio numa parede de metal: o
/// termo especular da fita não pode sumir (erro de unidade de ~1000x já houve). A razão fica um
/// pouco abaixo de 1 porque os pontos são isotrópicos e a fita é Lambert.
#[test]
fn a_fita_de_led_acende_o_reflexo_especular_na_parede_de_metal() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let (_cena, _camera, fita) = parede_com_fita();
    let lumens_por_m = 600.0_f64;
    let (x0, x1) = (-1470.0_f64, 1470.0_f64);
    let comprimento_m = (x1 - x0) / 1000.0;
    let n = 60;
    // Intensidade (cd) de cada ponto = J0 * L / n, com J0 = (lúmens por metro) / pi.
    let cd = lumens_por_m / std::f64::consts::PI * comprimento_m / f64::from(n);
    let pontos: Vec<Luz> = (0..n)
        .map(|i| {
            let x = x0 + (x1 - x0) * (f64::from(i) + 0.5) / f64::from(n);
            Luz::pontual([x, -330.0, 1450.0], cd * 4.0 * std::f64::consts::PI, 3000.0)
        })
        .collect();
    for rugosidade in [0.25_f32, 0.5] {
        let metal = Aparencia::opaca("parede de metal", [230, 230, 230], rugosidade, 1.0);
        let da_fita =
            media_da_parede_sob_a_fita(&device, &queue, metal.clone(), vec![fita.clone()]);
        let dos_pontos = media_da_parede_sob_a_fita(&device, &queue, metal, pontos.clone());
        assert!(
            dos_pontos > 0.2,
            "rugosidade {rugosidade}: os pontos deviam iluminar a parede: {dos_pontos}"
        );
        let razao = da_fita / dos_pontos;
        assert!(
            (0.5..1.2).contains(&razao),
            "rugosidade {rugosidade}: fita {da_fita}, pontos {dos_pontos}, razão {razao} (esperada entre 0,5 e 1,2)"
        );
    }
}

/// O agrupamento de luzes por região é calculado de novo só quando a vista, o tamanho ou as luzes
/// mudam: quadro parado e troca de qualidade (mesmo tamanho) reaproveitam o anterior, e a imagem
/// é a mesma.
#[test]
fn o_agrupamento_de_luzes_so_e_refeito_quando_a_vista_ou_as_luzes_mudam() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let (cena, camera, fita) = parede_com_fita();
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena, camera.alvo);
    assert_eq!(r.agrupamentos_de_luzes_calculados(), 0);
    let o = opcoes_so_luzes(vec![fita.clone()]);
    let a1 = desenhar_realista(&mut r, &camera, &o, 160, 90);
    assert_eq!(r.agrupamentos_de_luzes_calculados(), 1);
    let a2 = desenhar_realista(&mut r, &camera, &o, 160, 90);
    assert_eq!(r.agrupamentos_de_luzes_calculados(), 1, "quadro parado");
    assert_eq!(a1.dados, a2.dados);
    // Outra qualidade, mesma vista: mesma grade.
    let mut final_ = o.clone();
    final_.qualidade = QualidadeRealista::imagem_final();
    final_.qualidade.lado_textura = 64;
    desenhar_realista(&mut r, &camera, &final_, 160, 90);
    assert_eq!(
        r.agrupamentos_de_luzes_calculados(),
        1,
        "troca de qualidade"
    );
    // Câmera, tamanho e luzes: refazem.
    let mut outra = camera;
    outra.olho[0] += 200.0;
    desenhar_realista(&mut r, &outra, &o, 160, 90);
    assert_eq!(r.agrupamentos_de_luzes_calculados(), 2, "câmera mexida");
    desenhar_realista(&mut r, &outra, &o, 200, 90);
    assert_eq!(r.agrupamentos_de_luzes_calculados(), 3, "outro tamanho");
    let mut mais = o.clone();
    mais.luzes
        .push(Luz::pontual([0.0, -500.0, 1200.0], 300.0, 3000.0));
    desenhar_realista(&mut r, &outra, &mais, 200, 90);
    assert_eq!(r.agrupamentos_de_luzes_calculados(), 4, "luz nova");
}

#[test]
fn o_viés_da_sombra_do_spot_em_luz_rasante_nao_encurta_a_sombra_do_puxador() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    // Porta vertical (face em y = 0, voltada para -Y) e um puxador de 15 mm de altura que sai 28 mm
    // dela. Spot a 302 mm da porta e 1900 mm acima do puxador, apontado para a porta.
    let mut c = CenaVista::vazia();
    let cinza = c.adicionar_aparencia(Aparencia::opaca("porta", [200, 200, 200], 0.9, 0.0));
    caixa_lisa(&mut c, [-1500.0, 0.0, 0.0], [1500.0, 18.0, 2200.0], cinza);
    let (z_base, z_topo) = (795.0, 810.0);
    caixa_lisa(&mut c, [-300.0, -28.0, z_base], [300.0, 0.0, z_topo], cinza);
    let spot_pos = [0.0, -302.0, z_base + 1900.0];
    let alvo_do_spot = [0.0, 0.0, 1100.0];
    let direcao = [
        alvo_do_spot[0] - spot_pos[0],
        alvo_do_spot[1] - spot_pos[1],
        alvo_do_spot[2] - spot_pos[2],
    ];
    let camera = CameraVista {
        olho: [0.0, -2200.0, 1000.0],
        alvo: [0.0, 0.0, 1000.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 40.0,
        },
        perto: 100.0,
        longe: 20_000.0,
    };
    // Comprimento geométrico: o raio pela aresta de baixo da frente do puxador (y = -28, z = base)
    // chega à porta (y = 0) em z_fim.
    let t = (0.0 - spot_pos[1]) / (-28.0 - spot_pos[1]);
    let z_fim = spot_pos[2] + (z_base - spot_pos[2]) * t;
    let geometrico = z_base - z_fim;
    assert!((geometrico - 195.0).abs() < 10.0, "{geometrico}");
    let (l, a) = (960, 540);
    let cena = Arc::new(c);
    let perfil = |sombra: bool| {
        let mut r = Renderizador::novo(&device, &queue);
        r.definir_cena(cena.clone(), camera.alvo);
        let mut o = opcoes_so_luzes(vec![{
            let mut s = Luz::spot(spot_pos, direcao, 70.0, 0.3, 1500.0, 3000.0);
            s.sombra = sombra;
            s
        }]);
        o.qualidade = QualidadeRealista::imagem_final();
        o.qualidade.lado_textura = 256;
        o.exposicao_ev = 6.0;
        let img = desenhar_realista(&mut r, &camera, &o, l, a);
        // Luminância da porta ao longo de z, no meio do puxador (x = 0), a cada 4 mm.
        (400..=830)
            .step_by(4)
            .map(|z| {
                let (px, py) = pixel_de(&camera, [0.0, -0.5, f64::from(z)], l, a);
                (f64::from(z), media(&img, px, py, 1))
            })
            .collect::<Vec<_>>()
    };
    let com = perfil(true);
    let sem = perfil(false);
    // Sem sombra a porta é uniforme: o nível aceso de referência.
    let aceso = sem
        .iter()
        .filter(|(z, _)| *z < z_base - 250.0)
        .map(|(_, v)| *v)
        .sum::<f32>()
        / sem.iter().filter(|(z, _)| *z < z_base - 250.0).count() as f32;
    assert!(aceso > 0.04, "a porta ficou escura: {aceso}");
    // Sem acne: abaixo da sombra, a porta com sombra tem o nível aceso da referência (±15 %).
    let abaixo = com
        .iter()
        .filter(|(z, _)| *z < z_base - 250.0)
        .map(|(_, v)| *v)
        .sum::<f32>()
        / com.iter().filter(|(z, _)| *z < z_base - 250.0).count() as f32;
    assert!(
        (abaixo - aceso).abs() < 0.15 * aceso,
        "acne ou vazamento: {abaixo} contra {aceso}"
    );
    // A sombra do puxador vai de z_base para baixo até onde a luminância volta a passar da
    // metade entre o escuro e o aceso. Mede o fim (o ponto mais baixo ainda na sombra).
    let escuro = com
        .iter()
        .filter(|(z, _)| *z > z_fim + 30.0 && *z < z_base - 20.0)
        .map(|(_, v)| *v)
        .fold(f32::MAX, f32::min);
    assert!(
        escuro < 0.5 * aceso,
        "não há sombra: {escuro} contra {aceso}"
    );
    let limiar = 0.5 * (escuro + aceso);
    let fim_medido = com
        .iter()
        .filter(|(z, _)| *z < z_base - 10.0)
        .rev()
        .find(|(_, v)| *v >= limiar)
        .map(|(z, _)| *z)
        .expect("a sombra termina");
    // O ponto mais baixo da sombra é o primeiro abaixo de `z_base` com luminância abaixo do
    // limiar, contando de baixo para cima.
    let mais_baixo = com
        .iter()
        .find(|(z, v)| *z > z_fim - 150.0 && *v < limiar)
        .map(|(z, _)| *z)
        .expect("há sombra");
    let medido = z_base - mais_baixo;
    assert!(
        medido > 0.85 * geometrico && medido < 1.15 * geometrico,
        "sombra de {medido} mm, geométrica {geometrico} mm (fim da transição em z = {fim_medido})"
    );
}

#[test]
fn num_apartamento_com_muitos_spots_as_luzes_perto_da_camera_acendem_o_chao_embaixo_delas() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    // 12 x 10 spots de 500 lm (60°, para baixo) a 2600 mm, numa grade de 1,5 m; chão cinza.
    let mut c = CenaVista::vazia();
    let cinza = c.adicionar_aparencia(Aparencia::opaca("chao", [200, 200, 200], 0.9, 0.0));
    caixa_lisa(&mut c, [0.0, 0.0, -20.0], [18_000.0, 15_000.0, 0.0], cinza);
    let mut luzes = Vec::new();
    for i in 0..12 {
        for j in 0..10 {
            let mut s = Luz::spot(
                [
                    750.0 + 1500.0 * f64::from(i),
                    750.0 + 1500.0 * f64::from(j),
                    2600.0,
                ],
                [0.0, 0.0, -1.0],
                60.0,
                0.5,
                500.0,
                3000.0,
            );
            s.sombra = false;
            luzes.push(s);
        }
    }
    let camera = CameraVista {
        olho: [16_000.0, 10_000.0, 1700.0],
        alvo: [16_500.0, 13_500.0, 0.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 60.0,
        },
        perto: 100.0,
        longe: 50_000.0,
    };
    let (l, a) = (960, 540);
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(Arc::new(c), camera.alvo);
    let mut o = opcoes_so_luzes(luzes.clone());
    o.exposicao_ev = 6.0;
    let img = desenhar_realista(&mut r, &camera, &o, l, a);
    // O chão logo abaixo de cada uma das luzes que a câmera enxerga perto (as 8 mais próximas do
    // olho e dentro do quadro) está aceso, e o entre-luzes (no meio da grade) é mais escuro.
    let mut perto: Vec<(f64, usize)> = luzes
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let d = ((s.posicao[0] - camera.olho[0]).powi(2)
                + (s.posicao[1] - camera.olho[1]).powi(2))
            .sqrt();
            (d, i)
        })
        .collect();
    perto.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut conferidas = 0;
    for (_, i) in perto.iter().filter(|(d, _)| *d < 8000.0).take(30) {
        let p = luzes[*i].posicao;
        let Some((x, y, _)) = camera.projetar([p[0], p[1], 0.0], f64::from(l), f64::from(a)) else {
            continue;
        };
        if x < 4.0 || y < 4.0 || x > f64::from(l) - 4.0 || y > f64::from(a) - 4.0 {
            continue;
        }
        let sob_a_luz = media(&img, x as u32, y as u32, 2);
        assert!(
            sob_a_luz > 0.1,
            "o chão sob a luz {i} (perto da câmera) está escuro: {sob_a_luz}"
        );
        conferidas += 1;
    }
    assert!(conferidas >= 5, "só {conferidas} luzes dentro do quadro");
}

#[test]
fn a_luz_de_alcance_curto_que_so_o_reflexo_enxerga_acende_a_face_no_espelho() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    // Sala escura 4 x 4 m: espelho na parede do fundo (y = 4000) e uma caixa branca na frente
    // do espelho, FORA do quadro direto (à direita); uma luz de 2 lm (alcance ~0,5 m) ao lado
    // dela. A câmera só vê a face dessa caixa pelo espelho.
    let mut c = CenaVista::vazia();
    let cinza = c.adicionar_aparencia(Aparencia::opaca("cinza", [120, 120, 120], 0.9, 0.0));
    let branco = c.adicionar_aparencia(Aparencia::opaca("branco", [240, 240, 240], 0.9, 0.0));
    let mut e = Aparencia::opaca("espelho", [240, 240, 240], 0.02, 0.0);
    e.reflexo = 1.0;
    let espelho = c.adicionar_aparencia(e);
    caixa_lisa(
        &mut c,
        [-2000.0, -4000.0, -50.0],
        [2000.0, 4000.0, 0.0],
        cinza,
    );
    caixa_lisa(
        &mut c,
        [-2000.0, 4000.0, 0.0],
        [2000.0, 4050.0, 2600.0],
        cinza,
    );
    caixa_lisa(
        &mut c,
        [-1000.0, 3994.0, 500.0],
        [1000.0, 4000.0, 2200.0],
        espelho,
    );
    caixa_lisa(
        &mut c,
        [1000.0, 800.0, 1200.0],
        [1150.0, 1200.0, 1800.0],
        branco,
    );
    let cena = Arc::new(c);
    let camera = CameraVista {
        olho: [0.0, 0.0, 1500.0],
        alvo: [0.0, 4000.0, 1300.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 40.0,
        },
        perto: 100.0,
        longe: 30_000.0,
    };
    let luz = Luz::pontual([1075.0, 1400.0, 1500.0], 2.0, 4000.0);
    let mut o = opcoes_so_luzes(vec![luz]);
    o.exposicao_ev = 0.0;
    o.qualidade = QualidadeRealista::navegacao();
    let (l, a) = (640, 360);
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena.clone(), camera.alvo);
    let img = desenhar_realista(&mut r, &camera, &o, l, a);
    // Onde a face acesa (y = 1200, virada para +Y... a luz está em y = 1400, do lado de +Y da caixa)
    // aparece no espelho: o ponto refletido em y = 3994.
    let refletido = [1075.0, 2.0 * 3994.0 - 1200.0, 1500.0];
    let (px, py) = pixel_de(&camera, refletido, l, a);
    let no_espelho = media(&img, px, py, 2);
    // Referência: a mesma face vista direto por uma câmera diante dela.
    let direta = CameraVista {
        olho: [1075.0, 2500.0, 1500.0],
        alvo: [1075.0, 1200.0, 1500.0],
        ..camera
    };
    let mut r2 = Renderizador::novo(&device, &queue);
    r2.definir_cena(cena, direta.alvo);
    let img_d = desenhar_realista(&mut r2, &direta, &o, l, a);
    let (qx, qy) = pixel_de(&direta, [1075.0, 1200.0, 1500.0], l, a);
    let vista_direto = media(&img_d, qx, qy, 2);
    assert!(
        vista_direto > 0.05,
        "a face acesa vista direto está escura: {vista_direto}"
    );
    assert!(
        no_espelho > 0.5 * vista_direto,
        "a face acesa no reflexo: {no_espelho}, vista direto: {vista_direto} (a luz falta na grade do espelho)"
    );
}

/// PNG de 256 x 256 em xadrez de um texel (3,9 mm na decoração de 1 m): o detalhe que a textura
/// tem que mostrar na tela.
fn png_xadrez() -> Vec<u8> {
    let img = image::RgbaImage::from_fn(256, 256, |x, y| {
        let c = if (x + y) % 2 == 0 { 255 } else { 0 };
        image::Rgba([c, c, c, 255])
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    img.write_to(&mut bytes, image::ImageFormat::Png)
        .expect("PNG de teste");
    bytes.into_inner()
}

/// Uma decoração importada de 1 m no chão, com a aparência de `textura` (ou só a cor) e os UV
/// normalizados de um quadrado (0 a 1 em cada eixo): é a forma que a montagem da cena dá a uma
/// decoração com imagem.
fn cena_da_decoracao(textura: Option<Vec<u8>>) -> Arc<CenaVista> {
    let mut c = CenaVista::vazia();
    let mut a = Aparencia::opaca(
        "madeira",
        [128, 128, 128],
        vista3d::RUGOSIDADE_PADRAO_DECORACAO,
        0.0,
    );
    let com_uv = textura.is_some();
    if let Some(bytes) = textura {
        a.textura_cor = Some(
            c.adicionar_textura(vista3d::realista::texturas::TexturaCena::foto(
                bytes,
                [1.0, 1.0],
            )),
        );
    }
    let id = c.adicionar_aparencia(a);
    let p = |x: f64, y: f64| [x, y, 0.0];
    let uv = |cantos: [[f32; 2]; 3]| com_uv.then_some(cantos);
    let sopa = [
        (
            [p(-500.0, -500.0), p(500.0, -500.0), p(500.0, 500.0)],
            [128, 128, 128, 255],
            id,
            uv([[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]),
        ),
        (
            [p(-500.0, -500.0), p(500.0, 500.0), p(-500.0, 500.0)],
            [128, 128, 128, 255],
            id,
            uv([[0.0, 0.0], [1.0, 1.0], [0.0, 1.0]]),
        ),
    ];
    let malha = MalhaMundo::de_sopa_com_uvs(sopa);
    c.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "decoracao".into(),
        malha,
    );
    Arc::new(c)
}

#[test]
fn a_imagem_da_decoracao_importada_aparece_na_malha_e_sem_ela_fica_lisa() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let camera = camera_de_cima();
    let opcoes = opcoes_de_textura();
    let (l, a) = (256, 256);
    let desenhar = |cena: Arc<CenaVista>| {
        let mut r = Renderizador::novo(&device, &queue);
        r.definir_cena(cena, camera.alvo);
        desenhar_realista(&mut r, &camera, &opcoes, l, a)
    };
    let com = desenhar(cena_da_decoracao(Some(png_xadrez())));
    let sem = desenhar(cena_da_decoracao(None));
    // No miolo do quadrado: o xadrez da imagem dá muito contraste; sem a imagem, a cor é lisa.
    let (cx, cy, lado) = (96, 96, 64);
    let (gx, gy) = gradientes(&com, cx, cy, lado);
    let (sx, sy) = gradientes(&sem, cx, cy, lado);
    assert!(gx + gy > 8.0 * (sx + sy), "com {gx}+{gy}, sem {sx}+{sy}");
}

/// Duas placas lado a lado, cada uma com a sua textura (ou sem).
fn cena_de_duas_placas(
    primeira: Option<vista3d::realista::texturas::TexturaCena>,
    segunda: Option<vista3d::realista::texturas::TexturaCena>,
) -> Arc<CenaVista> {
    let mut c = CenaVista::vazia();
    for (k, textura) in [primeira, segunda].into_iter().enumerate() {
        let mut a = Aparencia::opaca("placa", [128, 128, 128], 0.9, 0.0);
        if let Some(t) = textura {
            a.textura_cor = Some(c.adicionar_textura(t));
        }
        let id = c.adicionar_aparencia(a);
        let x = -1000.0 + 1000.0 * k as f64;
        let placa = MalhaMundo::caixa_orientada_veio(
            &Transformacao::translacao(x, -500.0, 0.0),
            1000.0,
            1000.0,
            18.0,
            [128, 128, 128, 255],
            vista3d::EixoLocal::X,
        )
        .com_aparencia(id);
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            format!("placa {k}"),
            placa,
        );
    }
    Arc::new(c)
}

/// PNG de 64 x 64 de uma cor só (cada cor, uma imagem diferente).
fn png_de_cor(cor: [u8; 3]) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(64, 64, image::Rgba([cor[0], cor[1], cor[2], 255]));
    let mut s = std::io::Cursor::new(Vec::new());
    img.write_to(&mut s, image::ImageFormat::Png).unwrap();
    s.into_inner()
}

/// Seis chapas de padrão gerado (cada uma com a sua semente) e `decoracoes` decorações com foto
/// (cada uma com uma cor própria), todas na cena.
fn cena_de_chapas_e_decoracoes(chapas: u32, decoracoes: u32) -> Arc<CenaVista> {
    let mut c = CenaVista::vazia();
    for k in 0..chapas {
        let padrao = modelo::PadraoMaterial::Madeira {
            cor_clara: [218, 185, 143],
            cor_escura: [138, 98, 56],
            espacamento_mm: 6.0,
            semente: k,
        };
        let mut a = Aparencia::opaca("chapa", [128, 128, 128], 0.9, 0.0);
        a.textura_cor =
            Some(c.adicionar_textura(vista3d::realista::texturas::TexturaCena::gerada(padrao)));
        let id = c.adicionar_aparencia(a);
        let placa = MalhaMundo::caixa_orientada_veio(
            &Transformacao::translacao(-500.0 + 10.0 * k as f64, -500.0, 0.0),
            1000.0,
            1000.0,
            18.0,
            [128, 128, 128, 255],
            vista3d::EixoLocal::X,
        )
        .com_aparencia(id);
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            format!("chapa {k}"),
            placa,
        );
    }
    for k in 0..decoracoes {
        let cor = [40 + 20 * k as u8, 200 - 10 * k as u8, 90];
        let imagem = vista3d::realista::texturas::ImagemDoCatalogo::nova(png_de_cor(cor));
        let mut a = Aparencia::opaca(
            "decoracao",
            [128, 128, 128],
            vista3d::RUGOSIDADE_PADRAO_DECORACAO,
            0.0,
        );
        a.textura_cor = Some(c.adicionar_textura(
            vista3d::realista::texturas::TexturaCena::de_decoracao(imagem),
        ));
        let id = c.adicionar_aparencia(a);
        let p = |x: f64, y: f64| [x, y, 0.0];
        let sopa = [
            (
                [p(-400.0, -400.0), p(400.0, -400.0), p(400.0, 400.0)],
                [128, 128, 128, 255],
                id,
                Some([[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]),
            ),
            (
                [p(-400.0, -400.0), p(400.0, 400.0), p(-400.0, 400.0)],
                [128, 128, 128, 255],
                id,
                Some([[0.0, 0.0], [1.0, 1.0], [0.0, 1.0]]),
            ),
        ];
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            format!("decoracao {k}"),
            MalhaMundo::de_sopa_com_uvs(sopa),
        );
    }
    Arc::new(c)
}

/// A troca de conjunto copia na GPU as fotos que já estavam lá: a imagem sai igual à de um conjunto
/// montado do zero.
#[test]
fn a_troca_de_conjunto_copia_as_fotos_da_gpu_e_a_imagem_nao_muda() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let camera = camera_de_cima();
    let opcoes = opcoes_de_textura();
    let foto =
        |bytes: Vec<u8>| vista3d::realista::texturas::TexturaCena::foto(bytes, [1000.0, 1000.0]);
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(
        cena_de_duas_placas(Some(foto(png_xadrez())), None),
        camera.alvo,
    );
    desenhar_realista(&mut r, &camera, &opcoes, 128, 128);
    // O conjunto novo traz a mesma foto (que sai da GPU) e mais uma (decodificada).
    r.definir_cena(
        cena_de_duas_placas(
            Some(foto(png_xadrez())),
            Some(foto(png_metade_vermelha_metade_azul())),
        ),
        camera.alvo,
    );
    let trocada = desenhar_realista(&mut r, &camera, &opcoes, 128, 128);
    let mut direto = Renderizador::novo(&device, &queue);
    direto.definir_cena(
        cena_de_duas_placas(
            Some(foto(png_xadrez())),
            Some(foto(png_metade_vermelha_metade_azul())),
        ),
        camera.alvo,
    );
    let montado = desenhar_realista(&mut direto, &camera, &opcoes, 128, 128);
    assert_eq!(trocada.dados, montado.dados);
}

/// Seis chapas de padrão gerado e sete decorações com foto, com orçamento de 20 MiB e 512 px: o lado
/// é o das chapas (sem redução), e só as decorações que cabem nas camadas que sobram ganham textura.
#[test]
fn as_decoracoes_nao_tiram_a_resolucao_das_chapas() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let camera = camera_de_cima();
    let mut opcoes = opcoes_de_textura();
    opcoes.qualidade.lado_textura = 512;
    opcoes.qualidade.orcamento_texturas_mib = 20;
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena_de_chapas_e_decoracoes(6, 7), camera.alvo);
    desenhar_realista(&mut r, &camera, &opcoes, 128, 128);
    let avisos = r.avisos_realista();
    assert!(
        !avisos.iter().any(|a| a.contains("reduzidas")),
        "{avisos:?}"
    );
    assert!(
        avisos.iter().any(|a| a.contains("cabem no orçamento")),
        "{avisos:?}"
    );
    // Seis chapas (cor e normal) e mais três decorações: o que cabe em 20 MiB a 512 px.
    let m = r.memoria_realista().unwrap();
    assert_eq!(
        m.texturas,
        vista3d::realista::texturas::bytes_dos_arrays(512, 9, 6)
    );
}

/// PNG de 4 quadrantes, com a origem em cima (como a imagem é vista): vermelho em cima à esquerda,
/// verde em cima à direita, azul embaixo à esquerda, amarelo embaixo à direita.
fn png_quadrantes() -> Vec<u8> {
    let img = image::RgbaImage::from_fn(64, 64, |x, y| {
        let c = match (x < 32, y < 32) {
            (true, true) => [230, 20, 20],
            (false, true) => [20, 230, 20],
            (true, false) => [20, 20, 230],
            (false, false) => [230, 230, 20],
        };
        image::Rgba([c[0], c[1], c[2], 255])
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    img.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    bytes.into_inner()
}

/// Média RGB de um bloco `(2r+1)²` em torno de `(x, y)`.
fn cor_media_do_bloco(img: &ImagemCor, x: u32, y: u32, r: u32) -> [f32; 3] {
    let mut soma = [0.0f32; 3];
    let mut n = 0.0f32;
    for yy in y - r..=y + r {
        for xx in x - r..=x + r {
            let i = ((yy * img.largura + xx) * 4) as usize;
            for (acumulado, valor) in soma.iter_mut().zip(&img.dados[i..i + 3]) {
                *acumulado += f32::from(*valor);
            }
            n += 1.0;
        }
    }
    soma.map(|s| s / n)
}

/// A orientação da imagem na decoração: a origem da imagem (em cima à esquerda) cai em cima à esquerda
/// da tela, sem espelho nem V invertido. Os quatro quadrantes têm de sair nos quatro cantos certos.
#[test]
fn a_decoracao_com_imagem_sai_com_a_orientacao_da_imagem() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let camera = camera_de_cima();
    let opcoes = opcoes_de_textura();
    let mut c = CenaVista::vazia();
    let mut a = Aparencia::opaca(
        "quadro",
        [128, 128, 128],
        vista3d::RUGOSIDADE_PADRAO_DECORACAO,
        0.0,
    );
    a.textura_cor = Some(c.adicionar_textura(
        vista3d::realista::texturas::TexturaCena::de_decoracao(
            vista3d::realista::texturas::ImagemDoCatalogo::nova(png_quadrantes()),
        ),
    ));
    let id = c.adicionar_aparencia(a);
    // Quadrado de 1 m. Mundo: +Y para cima na tela. UV (0, 0) é o canto de cima à esquerda da imagem.
    let (se, sd, ie, id_) = (
        [-500.0, 500.0, 0.0],
        [500.0, 500.0, 0.0],
        [-500.0, -500.0, 0.0],
        [500.0, -500.0, 0.0],
    );
    let sopa = [
        (
            [se, ie, id_],
            [128, 128, 128, 255],
            id,
            Some([[0.0, 0.0], [0.0, 1.0], [1.0, 1.0]]),
        ),
        (
            [se, id_, sd],
            [128, 128, 128, 255],
            id,
            Some([[0.0, 0.0], [1.0, 1.0], [1.0, 0.0]]),
        ),
    ];
    c.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "quadro".into(),
        MalhaMundo::de_sopa_com_uvs(sopa),
    );
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(Arc::new(c), camera.alvo);
    let img = desenhar_realista(&mut r, &camera, &opcoes, 256, 256);
    let cores = [
        ("em cima à esquerda", (64, 64), [230.0, 20.0, 20.0]),
        ("em cima à direita", (192, 64), [20.0, 230.0, 20.0]),
        ("embaixo à esquerda", (64, 192), [20.0, 20.0, 230.0]),
        ("embaixo à direita", (192, 192), [230.0, 230.0, 20.0]),
    ];
    // Os canais fortes (os de pelo menos 3/4 do maior) dizem a cor: vermelho, verde, azul ou amarelo.
    let fortes = |m: [f32; 3]| -> Vec<usize> {
        let maior = m.iter().copied().fold(0.0, f32::max);
        (0..3).filter(|&k| m[k] >= 0.75 * maior).collect()
    };
    for (nome, (x, y), esperado) in cores {
        let m = cor_media_do_bloco(&img, x, y, 4);
        assert_eq!(
            fortes(m),
            fortes(esperado),
            "{nome}: medido {m:?}, esperado {esperado:?}"
        );
    }
}
