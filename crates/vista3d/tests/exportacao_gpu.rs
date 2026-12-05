//! Testes de GPU da exportação de imagem e dos passes para a IA. Mesmo padrão de `realista_gpu.rs`:
//! sem adaptador cada teste avisa e passa; com `AXIORDOS_EXIGIR_GPU=1` a falta dele é falha. O
//! dispositivo tem os limites "downlevel" do Slint (textura de até 2048 nos testes).

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use modelo::{Id, Transformacao};
use vista3d::exemplos::{
    GRUPOS_DO_PROTOTIPO, camera_da_cozinha, cozinha_de_teste, opcoes_da_cozinha,
};
use vista3d::exportacao::json::{Valor, analisar};
use vista3d::exportacao::passes::{
    MASCARA_LIVRE, MASCARA_TRAVADO, MASCARA_VAZIO, NORMAL_VAZIA, decodificar_normal,
};
use vista3d::exportacao::{ClasseIa, ErroExportacao, ImagemExportada, PedidoExportacao};
use vista3d::wgpu as wgpu_;
use vista3d::{
    Aparencia, CameraVista, CenaVista, MalhaMundo, ModoVista, OpcoesDesenho, OpcoesRealista,
    Projecao, QualidadeRealista, ReferenciaObjeto, Renderizador, VarianteMaquete,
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

/// As opções da cozinha com texturas pequenas (a geração delas é lenta em CPU) e a qualidade pedida.
fn opcoes_rapidas(qualidade: QualidadeRealista) -> OpcoesRealista {
    let mut o = opcoes_da_cozinha(15.5, qualidade);
    o.qualidade.lado_textura = 128;
    o
}

/// Navegação sem FXAA e sem acúmulo: uma amostra por pixel, no centro, como os passes.
fn qualidade_sem_suavizar() -> QualidadeRealista {
    QualidadeRealista {
        fxaa: false,
        ..QualidadeRealista::navegacao()
    }
}

fn cozinha(r: &mut Renderizador) -> Arc<CenaVista> {
    let cena = Arc::new(cozinha_de_teste());
    r.definir_cena(Arc::clone(&cena), camera_da_cozinha().alvo);
    cena
}

fn pedido<'a>(l: u32, a: u32, o: &'a OpcoesRealista) -> PedidoExportacao<'a> {
    let mut p = PedidoExportacao::nova(l, a, o).com_passes();
    p.ordem_dos_grupos = GRUPOS_DO_PROTOTIPO.iter().map(|s| s.to_string()).collect();
    p
}

fn exportar(
    r: &mut Renderizador,
    camera: &CameraVista,
    p: &PedidoExportacao<'_>,
) -> ImagemExportada {
    r.exportar_imagem(camera, p, None).expect("exportação")
}

#[test]
fn passes_da_cozinha_tem_ids_mascara_e_albedo_coerentes() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let cena = cozinha(&mut r);
    let opcoes = opcoes_rapidas(qualidade_sem_suavizar());
    let e = exportar(&mut r, &camera_da_cozinha(), &pedido(320, 180, &opcoes));
    let p = e.passes.as_ref().expect("passes");
    assert_eq!((e.largura, e.altura, e.blocos), (320, 180, 1));
    assert_eq!(e.cor.len(), 320 * 180 * 3);
    // Vários objetos à vista, e a máscara bate com a classe de cada id.
    let mut vistos = std::collections::BTreeSet::new();
    for (i, &id) in p.ids.iter().enumerate() {
        vistos.insert(id);
        let esperado = if id == 0 {
            MASCARA_VAZIO
        } else {
            match vista3d::exportacao::RegrasDeClasse::default()
                .classificar(cena.objeto(id).unwrap())
            {
                ClasseIa::Travado => MASCARA_TRAVADO,
                ClasseIa::Livre => MASCARA_LIVRE,
            }
        };
        assert_eq!(p.mascara[i], esperado, "pixel {i} id {id}");
    }
    assert!(vistos.len() > 20, "{} objetos à vista", vistos.len());
    // O chão e as paredes são "livres" e a bancada, o balcão e os aéreos "travados".
    assert!(p.mascara.contains(&MASCARA_TRAVADO) && p.mascara.contains(&MASCARA_LIVRE));
    eprintln!("objetos à vista: {}", vistos.len());
}

/// Os ids dos passes são os mesmos do passe de id do `Renderizador` (o da seleção por clique).
#[test]
fn ids_dos_passes_sao_os_do_passe_de_id_da_selecao() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    cozinha(&mut r);
    let opcoes = opcoes_rapidas(qualidade_sem_suavizar());
    let e = exportar(&mut r, &camera_da_cozinha(), &pedido(480, 270, &opcoes));
    let passes = e.passes.unwrap();
    let id = r.ler_imagem_id().expect("imagem de id");
    let diferentes = id
        .dados
        .iter()
        .zip(&passes.ids)
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(id.dados.len(), passes.ids.len());
    // Mesma matriz e mesma geometria: no máximo um pixel de borda por mil pode divergir.
    assert!(
        diferentes * 1000 <= id.dados.len(),
        "{diferentes} de {} pixels diferem",
        id.dados.len()
    );
    eprintln!("ids diferentes do passe de seleção: {diferentes}");
}

/// Três caixas que só emitem luz (vermelha, verde, azul) sobre o vazio: a cor do pixel diz qual
/// objeto o cobre, e os passes têm de dizer o mesmo.
fn cena_emissiva() -> (Arc<CenaVista>, CameraVista, OpcoesRealista) {
    let mut c = CenaVista::vazia();
    let mut emite = |nome: &str, rgb: [f32; 3]| {
        let mut a = Aparencia::opaca(nome, [0, 0, 0], 1.0, 0.0);
        a.emissao = rgb;
        a.intensidade_emissao = 9000.0;
        c.adicionar_aparencia(a)
    };
    let cores = [
        emite("vermelho", [1.0, 0.0, 0.0]),
        emite("verde", [0.0, 1.0, 0.0]),
        emite("azul", [0.0, 0.0, 1.0]),
    ];
    for (k, ap) in cores.into_iter().enumerate() {
        let malha = MalhaMundo::caixa_orientada(
            &Transformacao::translacao(-1500.0 + 1000.0 * k as f64, -200.0 + 150.0 * k as f64, 0.0),
            800.0,
            600.0,
            900.0 + 300.0 * k as f64,
            [0, 0, 0, 255],
        )
        .com_aparencia(ap);
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            format!("caixa {k}"),
            malha,
        );
    }
    let camera = CameraVista {
        olho: [-300.0, -4200.0, 1700.0],
        alvo: [0.0, 0.0, 600.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 45.0,
        },
        perto: 100.0,
        longe: 30_000.0,
    };
    let mut o = OpcoesRealista {
        qualidade: qualidade_sem_suavizar(),
        oclusao_ambiente: false,
        intensidade_ceu: 0.0,
        exposicao_ev: 12.0,
        ..OpcoesRealista::default()
    };
    o.sol.intensidade = 0.0;
    (Arc::new(c), camera, o)
}

#[test]
fn passes_alinhados_pixel_a_pixel_com_a_imagem() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let (cena, camera, opcoes) = cena_emissiva();
    r.definir_cena(Arc::clone(&cena), camera.alvo);
    let (l, a) = (400u32, 300u32);
    let e = exportar(&mut r, &camera, &pedido(l, a, &opcoes));
    let p = e.passes.as_ref().unwrap();
    let (mut total, mut erros, mut cobertos) = (0, 0, [0u32; 4]);
    for i in 0..(l * a) as usize {
        let (cr, cg, cb) = (
            i32::from(e.cor[i * 3]),
            i32::from(e.cor[i * 3 + 1]),
            i32::from(e.cor[i * 3 + 2]),
        );
        // Qual caixa a cor da imagem diz (0 = nenhuma: fundo escuro).
        let dominante = if cr > 60 && cr > cg + 40 && cr > cb + 40 {
            1
        } else if cg > 60 && cg > cr + 40 && cg > cb + 40 {
            2
        } else if cb > 60 && cb > cr + 40 && cb > cg + 40 {
            3
        } else {
            0
        };
        total += 1;
        cobertos[p.ids[i].min(3) as usize] += 1;
        if dominante != p.ids[i] as i32 {
            erros += 1;
        }
    }
    // Cada caixa aparece e a imagem concorda com os ids em quase todos os pixels (sem
    // antisserrilhado e sem deslocamento, só a borda exata pode divergir).
    assert!(cobertos.iter().all(|&n| n > 500), "{cobertos:?}");
    assert!(erros * 500 <= total, "{erros} de {total} pixels discordam");
    eprintln!("discordâncias imagem x ids: {erros} de {total}");
    // E a profundidade só existe onde há objeto, em mm razoáveis (a câmera fica a ~4,5 m).
    for (i, &z) in p.profundidade.iter().enumerate() {
        assert_eq!(z == 0, p.ids[i] == 0, "pixel {i}");
        if z != 0 {
            assert!((3000..7000).contains(&z), "z = {z}");
        }
    }
}

#[test]
fn profundidade_e_normais_dizem_a_geometria() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let (cena, camera, opcoes) = cena_emissiva();
    r.definir_cena(Arc::clone(&cena), camera.alvo);
    let (l, a) = (400u32, 300u32);
    let e = exportar(&mut r, &camera, &pedido(l, a, &opcoes));
    let p = e.passes.as_ref().unwrap();
    // Pixel central da imagem: o raio do centro é o do eixo da câmera, e a distância ao plano da
    // câmera ali é a distância ao ponto atingido.
    let raio = camera
        .raio_do_pixel(
            f64::from(l / 2) + 0.5,
            f64::from(a / 2) + 0.5,
            f64::from(l),
            f64::from(a),
        )
        .unwrap();
    let frente = camera.direcao_de_visao();
    let i = (a / 2 * l + l / 2) as usize;
    let id = p.ids[i];
    assert_ne!(id, 0);
    // A distância esperada: interseção do raio com as 6 faces da caixa (a mais perto).
    let o = cena.objeto(id).unwrap();
    let (mut melhor, mut normal_mundo) = (f64::INFINITY, [0.0; 3]);
    for eixo in 0..3 {
        for (lado, plano) in [(-1.0, o.caixa.min[eixo]), (1.0, o.caixa.max[eixo])] {
            let t = (plano - raio.origem[eixo]) / raio.direcao[eixo];
            if t > 0.0 && t < melhor {
                let ponto: Vec<f64> = (0..3)
                    .map(|k| raio.origem[k] + t * raio.direcao[k])
                    .collect();
                let dentro = (0..3).all(|k| {
                    k == eixo
                        || (ponto[k] >= o.caixa.min[k] - 1e-6 && ponto[k] <= o.caixa.max[k] + 1e-6)
                });
                if dentro {
                    melhor = t;
                    normal_mundo = [0.0; 3];
                    normal_mundo[eixo] = lado;
                }
            }
        }
    }
    let ponto = [
        raio.origem[0] + melhor * raio.direcao[0],
        raio.origem[1] + melhor * raio.direcao[1],
        raio.origem[2] + melhor * raio.direcao[2],
    ];
    let z_esperado = (0..3)
        .map(|k| (ponto[k] - camera.olho[k]) * frente[k])
        .sum::<f64>();
    let z = f64::from(p.profundidade[i]);
    assert!(
        (z - z_esperado).abs() <= 1.5,
        "profundidade {z} contra {z_esperado}"
    );
    // A normal na câmera: o mundo girado para os eixos da imagem (direita, cima, para a câmera),
    // virada para quem olha.
    let direita = vista3d::matematica::normalizar(vista3d::matematica::cruz(frente, camera.cima));
    let cima = vista3d::matematica::cruz(direita, frente);
    let mut n = [
        vista3d::matematica::dot(normal_mundo, direita),
        vista3d::matematica::dot(normal_mundo, cima),
        -vista3d::matematica::dot(normal_mundo, frente),
    ];
    // A face escolhida olha para a câmera quando o produto com o raio é negativo.
    if vista3d::matematica::dot(normal_mundo, raio.direcao) > 0.0 {
        n = [-n[0], -n[1], -n[2]];
    }
    let lida = decodificar_normal([p.normais[i * 3], p.normais[i * 3 + 1], p.normais[i * 3 + 2]]);
    for k in 0..3 {
        assert!(
            (lida[k] - n[k]).abs() < 0.02,
            "eixo {k}: {} contra {}",
            lida[k],
            n[k]
        );
    }
    // Fundo: sem normal, sem profundidade, albedo branco.
    assert_eq!(p.ids[0], 0);
    assert_eq!(&p.normais[0..3], &NORMAL_VAZIA);
    assert_eq!(&p.albedo[0..3], &[255, 255, 255]);
}

#[test]
fn exportar_duas_vezes_da_os_mesmos_bytes() {
    let (_g, device, queue) = precisa_de_gpu!();
    let opcoes = opcoes_rapidas(QualidadeRealista::imagem_final());
    let mut r1 = Renderizador::novo(&device, &queue);
    cozinha(&mut r1);
    let a = exportar(&mut r1, &camera_da_cozinha(), &pedido(320, 180, &opcoes));
    let b = exportar(&mut r1, &camera_da_cozinha(), &pedido(320, 180, &opcoes));
    assert_eq!(a, b, "duas exportações no mesmo renderizador");
    let mut r2 = Renderizador::novo(&device, &queue);
    cozinha(&mut r2);
    let c = exportar(&mut r2, &camera_da_cozinha(), &pedido(320, 180, &opcoes));
    assert_eq!(a, c, "dois renderizadores separados");
    // Os PNG também são determinísticos.
    assert_eq!(a.png_da_cor(&[]).unwrap(), c.png_da_cor(&[]).unwrap());
}

#[test]
fn exportar_nao_muda_os_modos_antigos() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    cozinha(&mut r);
    let camera = camera_da_cozinha();
    let opcoes = opcoes_rapidas(QualidadeRealista::navegacao());
    // Os modos de sempre e o Realista de navegação, antes e depois de exportar em BLOCOS (o último
    // bloco deixa uma janela de imagem armada: o desenho comum tem de voltar à imagem inteira).
    let modos = [
        ModoVista::Maquete {
            variante: VarianteMaquete::Colorida,
        },
        ModoVista::SombreadoComArestas,
        ModoVista::Realista,
    ];
    let desenha = |r: &mut Renderizador, modo: ModoVista| {
        r.desenhar(
            &camera,
            &OpcoesDesenho {
                modo,
                realista: Some(&opcoes),
                ..OpcoesDesenho::default()
            },
            320,
            180,
        );
        r.ler_imagem_cor().unwrap()
    };
    let antes: Vec<_> = modos.iter().map(|&m| desenha(&mut r, m)).collect();
    let mut p = pedido(256, 144, &opcoes);
    p.limite_de_textura = Some(128);
    p.margem_forcada = Some(0);
    let e = exportar(&mut r, &camera, &p);
    assert!(e.blocos > 1, "a exportação tem de ter sido em blocos");
    for (&m, antes) in modos.iter().zip(&antes) {
        assert!(*antes == desenha(&mut r, m), "o modo {m:?} mudou");
    }
}

#[test]
fn tamanhos_fora_do_limite_dao_erro_claro() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    cozinha(&mut r);
    let opcoes = opcoes_rapidas(QualidadeRealista::navegacao());
    let erro = r
        .exportar_imagem(
            &camera_da_cozinha(),
            &PedidoExportacao::nova(4000, 2250, &opcoes),
            None,
        )
        .unwrap_err();
    assert!(matches!(erro, ErroExportacao::TamanhoInvalido(_)));
    assert!(erro.to_string().contains("3840"));
    // Limite de textura pequeno demais para a margem.
    let mut p = PedidoExportacao::nova(2000, 1500, &opcoes);
    p.limite_de_textura = Some(512);
    assert!(matches!(
        r.exportar_imagem(&camera_da_cozinha(), &p, None),
        Err(ErroExportacao::LimiteBaixoDemais { .. })
    ));
    // Cancelar pelo progresso.
    let mut parar = |_: usize, _: usize| false;
    let cancelada = r.exportar_imagem(
        &camera_da_cozinha(),
        &PedidoExportacao::nova(320, 180, &opcoes),
        Some(&mut parar),
    );
    assert_eq!(cancelada.unwrap_err(), ErroExportacao::Cancelada);
}

#[test]
fn o_json_da_cozinha_traz_as_medidas_da_cena_de_teste() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    cozinha(&mut r);
    let opcoes = opcoes_rapidas(qualidade_sem_suavizar());
    let e = exportar(&mut r, &camera_da_cozinha(), &pedido(640, 360, &opcoes));
    let j = analisar(&e.passes.unwrap().medidas).expect("JSON válido");
    let grupos = j.chave("grupos").unwrap().como_lista().unwrap();
    let achar = |nome: &str| -> &Valor {
        grupos
            .iter()
            .find(|g| g.chave("nome").unwrap().como_texto() == Some(nome))
            .unwrap_or_else(|| panic!("grupo {nome} fora da imagem"))
    };
    let dim = |g: &Valor, k: &str| {
        g.chave("dimensoes_mm")
            .unwrap()
            .chave(k)
            .unwrap()
            .como_numero()
            .unwrap()
    };
    // Medidas de cena.html (metros -> mm). Balcão: x de 0,95 a 3,95 (3000), de y = 0 (rodapé) a
    // 0,87; fundo de z = 0,02 (caixa) a 0,58 + 0,018 + 0,028 (puxador do gaveteiro) = 0,626.
    let b = achar("Balcão");
    assert!(
        (dim(b, "largura") - 3000.0).abs() < 1.0,
        "{}",
        dim(b, "largura")
    );
    assert!((dim(b, "altura") - 870.0).abs() < 1.0);
    assert!((dim(b, "profundidade") - 606.0).abs() < 1.0);
    // Aéreos: 3000 de largura, de 1,45 a 2,15 (700), fundo 0 a 0,35 + 0,018 + 0,027 = 0,395.
    let ae = achar("Aéreos");
    assert!((dim(ae, "largura") - 3000.0).abs() < 1.0);
    assert!((dim(ae, "altura") - 700.0).abs() < 1.0);
    assert!((dim(ae, "profundidade") - 395.0).abs() < 1.0);
    // Geladeira: 0,12 a 0,87 (750), 0,02 a 1,92 (1900), z de 0,03 a 0,78 (750).
    let g = achar("Geladeira");
    assert!((dim(g, "largura") - 750.0).abs() < 1.0);
    assert!((dim(g, "altura") - 1900.0).abs() < 1.0);
    assert!((dim(g, "profundidade") - 750.0).abs() < 1.0);
    // Bancada de granito: 3020 x 40 x 620.
    let ba = achar("Bancada");
    assert!((dim(ba, "largura") - 3020.0).abs() < 1.0);
    assert!((dim(ba, "altura") - 40.0).abs() < 1.0);
    assert!((dim(ba, "profundidade") - 620.0).abs() < 1.0);
    // Travado e livre pela regra: móveis fabricados travados, eletrodoméstico e cuba livres.
    for (nome, classe) in [
        ("Balcão", "travado"),
        ("Aéreos", "travado"),
        ("Bancada", "travado"),
        ("Painel", "travado"),
        ("Geladeira", "livre"),
        ("Forno", "livre"),
        ("Cuba", "livre"),
        ("Cooktop", "livre"),
        ("Parede", "livre"),
        ("Piso", "livre"),
    ] {
        assert_eq!(
            achar(nome).chave("classe").unwrap().como_texto(),
            Some(classe),
            "{nome}"
        );
    }
    // O cinza do grupo segue a ordem do protótipo (passo 20): Parede = 20, Balcão = 6 * 20.
    assert_eq!(
        achar("Parede").chave("cinza").unwrap().como_numero(),
        Some(20.0)
    );
    assert_eq!(
        achar("Balcão").chave("cinza").unwrap().como_numero(),
        Some(120.0)
    );
    // Câmera: a da cozinha (52 graus, em mm).
    let cam = j.chave("camera").unwrap();
    assert_eq!(
        cam.chave("campo_de_visao_vertical_graus")
            .unwrap()
            .como_numero(),
        Some(52.0)
    );
    let pos = cam.chave("posicao_mm").unwrap().como_lista().unwrap();
    assert_eq!(pos[0].como_numero(), Some(2550.0));
    // Cada objeto visível tem retângulo dentro da imagem e fração entre 0 e 1.
    for o in j.chave("objetos").unwrap().como_lista().unwrap() {
        let r = o.chave("retangulo").unwrap();
        let (x, y, w, h) = (
            r.chave("x").unwrap().como_numero().unwrap(),
            r.chave("y").unwrap().como_numero().unwrap(),
            r.chave("largura").unwrap().como_numero().unwrap(),
            r.chave("altura").unwrap().como_numero().unwrap(),
        );
        assert!(x >= 0.0 && y >= 0.0 && x + w <= 640.0 && y + h <= 360.0);
        let f = o.chave("fracao_visivel").unwrap().como_numero().unwrap();
        assert!((0.0..=1.0).contains(&f));
    }
}

/// Diferença entre duas imagens RGB: (média absoluta por canal, pixels com diferença > 8 em algum
/// canal) em todo o quadro e só nas faixas de `raio` pixels ao redor das emendas `(xs, ys)`.
struct Diferenca {
    media: f64,
    ruins: usize,
    media_nas_emendas: f64,
    ruins_nas_emendas: usize,
    pixels_nas_emendas: usize,
}

fn comparar(a: &[u8], b: &[u8], l: u32, h: u32, xs: &[u32], ys: &[u32], raio: u32) -> Diferenca {
    let perto = |v: u32, cortes: &[u32]| cortes.iter().any(|&c| v + raio >= c && v < c + raio);
    let (mut soma, mut ruins, mut soma_e, mut ruins_e, mut n_e) = (0u64, 0, 0u64, 0, 0);
    for y in 0..h {
        for x in 0..l {
            let i = ((y * l + x) * 3) as usize;
            let d: Vec<i32> = (0..3)
                .map(|k| (i32::from(a[i + k]) - i32::from(b[i + k])).abs())
                .collect();
            let s: i32 = d.iter().sum();
            let ruim = d.iter().any(|&v| v > 8);
            soma += s as u64;
            ruins += usize::from(ruim);
            if perto(x, xs) || perto(y, ys) {
                n_e += 1;
                soma_e += s as u64;
                ruins_e += usize::from(ruim);
            }
        }
    }
    let n = f64::from(l * h);
    Diferenca {
        media: soma as f64 / (n * 3.0),
        ruins,
        media_nas_emendas: soma_e as f64 / (n_e.max(1) as f64 * 3.0),
        ruins_nas_emendas: ruins_e,
        pixels_nas_emendas: n_e,
    }
}

/// As emendas (x e y de início de cada bloco depois do primeiro) do plano de blocos.
fn emendas(l: u32, h: u32, limite: u32, margem: u32) -> (Vec<u32>, Vec<u32>) {
    let blocos = vista3d::exportacao::planejar_blocos(l, h, limite, margem).unwrap();
    let mut xs: Vec<u32> = blocos
        .iter()
        .map(|b| b.conteudo.x)
        .filter(|&x| x > 0)
        .collect();
    let mut ys: Vec<u32> = blocos
        .iter()
        .map(|b| b.conteudo.y)
        .filter(|&y| y > 0)
        .collect();
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    (xs, ys)
}

fn blocos_contra_inteira(
    qualidade: QualidadeRealista,
    (l, h): (u32, u32),
    limite: u32,
) -> (
    Diferenca,
    Diferenca,
    usize,
    usize,
    ImagemExportada,
    ImagemExportada,
) {
    let (_g, device, queue) = precisa_de_gpu_ou_none().expect("gpu");
    let mut r = Renderizador::novo(&device, &queue);
    cozinha(&mut r);
    let opcoes = opcoes_rapidas(qualidade);
    let camera = camera_da_cozinha();
    let inteira = exportar(&mut r, &camera, &pedido(l, h, &opcoes));
    assert_eq!(inteira.blocos, 1);
    let mut p = pedido(l, h, &opcoes);
    p.limite_de_textura = Some(limite);
    let em_blocos = exportar(&mut r, &camera, &p);
    let margem = em_blocos.margem;
    let (xs, ys) = emendas(l, h, limite, margem);
    let com_margem = comparar(&inteira.cor, &em_blocos.cor, l, h, &xs, &ys, 3);
    // Controle: os mesmos blocos sem margem.
    let mut p0 = pedido(l, h, &opcoes);
    p0.limite_de_textura = Some(limite);
    p0.margem_forcada = Some(0);
    let sem_margem = exportar(&mut r, &camera, &p0);
    let (xs0, ys0) = emendas(l, h, limite, 0);
    let sem = comparar(&inteira.cor, &sem_margem.cor, l, h, &xs0, &ys0, 3);
    (
        com_margem,
        sem,
        em_blocos.blocos,
        sem_margem.blocos,
        inteira,
        em_blocos,
    )
}

fn precisa_de_gpu_ou_none() -> Option<(MutexGuard<'static, ()>, wgpu_::Device, wgpu_::Queue)> {
    let guarda = trava_de_gpu();
    match dispositivo() {
        Some((d, q)) => Some((guarda, d, q)),
        None => {
            if exigir_gpu() {
                panic!("sem adaptador wgpu, e AXIORDOS_EXIGIR_GPU=1 pede um");
            }
            None
        }
    }
}

#[test]
fn imagem_em_blocos_e_igual_a_imagem_inteira_na_navegacao() {
    if precisa_de_gpu_ou_none().is_none() {
        eprintln!("AVISO: sem adaptador wgpu; teste de GPU ignorado");
        return;
    }
    let (b, sem, n_blocos, n_sem, inteira, em_blocos) =
        blocos_contra_inteira(QualidadeRealista::navegacao(), (768, 432), 512);
    let (l, h) = (768usize, 432usize);
    assert!(n_blocos >= 4, "{n_blocos} blocos");
    eprintln!(
        "navegação, {n_blocos} blocos: média {:.4}, ruins {}, emendas: média {:.4}, ruins {} de {}; sem margem ({n_sem} blocos): média {:.4}, ruins {}, emendas: média {:.4}, ruins {}",
        b.media,
        b.ruins,
        b.media_nas_emendas,
        b.ruins_nas_emendas,
        b.pixels_nas_emendas,
        sem.media,
        sem.ruins,
        sem.media_nas_emendas,
        sem.ruins_nas_emendas
    );
    // A diferença é desprezível no quadro todo e, em particular, nas emendas.
    assert!(b.media < 0.05, "média {}", b.media);
    assert!(b.ruins * 2000 <= l * h, "{} pixels ruins", b.ruins);
    assert!(b.media_nas_emendas < 0.1, "emendas {}", b.media_nas_emendas);
    assert!(
        b.ruins_nas_emendas * 1000 <= b.pixels_nas_emendas.max(1),
        "{}",
        b.ruins_nas_emendas
    );
    // O controle: sem a margem as emendas aparecem (o teste enxerga o defeito).
    assert!(
        sem.media_nas_emendas > 5.0 * b.media_nas_emendas.max(0.01),
        "controle fraco: {} contra {}",
        sem.media_nas_emendas,
        b.media_nas_emendas
    );
    // Os passes também: ids iguais, a menos de pixels de borda.
    let (pi, pb) = (inteira.passes.unwrap(), em_blocos.passes.unwrap());
    let dif = pi.ids.iter().zip(&pb.ids).filter(|(a, b)| a != b).count();
    assert!(dif * 1000 <= l * h, "{dif} ids diferentes");
    let dif_prof = pi
        .profundidade
        .iter()
        .zip(&pb.profundidade)
        .filter(|(a, b)| a.abs_diff(**b) > 2)
        .count();
    assert!(
        dif_prof * 1000 <= l * h,
        "{dif_prof} profundidades diferentes"
    );
}

#[test]
fn imagem_em_blocos_e_igual_a_imagem_inteira_na_imagem_final() {
    if precisa_de_gpu_ou_none().is_none() {
        eprintln!("AVISO: sem adaptador wgpu; teste de GPU ignorado");
        return;
    }
    let (b, sem, n_blocos, _, _, _) =
        blocos_contra_inteira(QualidadeRealista::imagem_final(), (640, 360), 448);
    eprintln!(
        "final, {n_blocos} blocos: média {:.4}, ruins {}, emendas: média {:.4}, ruins {}; sem margem: emendas média {:.4}",
        b.media, b.ruins, b.media_nas_emendas, b.ruins_nas_emendas, sem.media_nas_emendas
    );
    assert!(n_blocos >= 4);
    assert!(b.media < 0.08, "média {}", b.media);
    assert!(b.ruins * 1000 <= 640 * 360, "{} pixels ruins", b.ruins);
    assert!(
        b.media_nas_emendas < 0.15,
        "emendas {}",
        b.media_nas_emendas
    );
    assert!(sem.media_nas_emendas > 5.0 * b.media_nas_emendas.max(0.01));
}

const PASTA_PROTOTIPO: &str = "/mnt/project-files/teste-render-ia/";

fn imagem_do_prototipo(nome: &str) -> Option<image::DynamicImage> {
    image::open(format!("{PASTA_PROTOTIPO}{nome}")).ok()
}

/// A cozinha em Rust contra as imagens do protótipo (three.js, 2560 x 1440): a mesma câmera, então
/// as classes têm de cair nas mesmas regiões (a janela é uma abertura de verdade aqui e um painel
/// lá, e os cilindros têm 32 lados: por isso a comparação é estrutural, com tolerância).
#[test]
fn passes_da_cozinha_conferem_com_as_imagens_do_prototipo() {
    let (_g, device, queue) = precisa_de_gpu!();
    let (Some(mascara), Some(ids), Some(albedo)) = (
        imagem_do_prototipo("cozinha-mascara.png"),
        imagem_do_prototipo("cozinha-ids.png"),
        imagem_do_prototipo("cozinha-albedo.png"),
    ) else {
        eprintln!("AVISO: imagens do protótipo ausentes; comparação ignorada");
        return;
    };
    let (mascara, ids, albedo) = (mascara.to_rgb8(), ids.to_rgb8(), albedo.to_rgb8());
    assert_eq!(mascara.dimensions(), (2560, 1440));
    let mut r = Renderizador::novo(&device, &queue);
    cozinha(&mut r);
    let opcoes = opcoes_rapidas(qualidade_sem_suavizar());
    let (l, h) = (1280u32, 720u32);
    let e = exportar(&mut r, &camera_da_cozinha(), &pedido(l, h, &opcoes));
    let p = e.passes.unwrap();
    // O protótipo é o dobro (deviceScaleFactor 2): o pixel (x, y) nosso é o (2x, 2y) dele.
    let proto = |img: &image::RgbImage, x: u32, y: u32| img.get_pixel(2 * x, 2 * y).0;
    // Nome do grupo pelo cinza, no protótipo (índice · 20) e no nosso (pelo JSON).
    let json = analisar(&p.medidas).unwrap();
    let nomes_nossos: std::collections::BTreeMap<u8, String> = json
        .chave("grupos")
        .unwrap()
        .como_lista()
        .unwrap()
        .iter()
        .map(|g| {
            (
                g.chave("cinza").unwrap().como_numero().unwrap() as u8,
                g.chave("nome").unwrap().como_texto().unwrap().to_string(),
            )
        })
        .collect();
    let (mut mascara_igual, mut grupo_igual, mut dif_albedo, mut n) = (0u64, 0u64, 0u64, 0u64);
    for y in 0..h {
        for x in 0..l {
            let i = (y * l + x) as usize;
            n += 1;
            let m = proto(&mascara, x, y)[0];
            let classe = if m > 200 {
                MASCARA_TRAVADO
            } else if m > 40 {
                MASCARA_LIVRE
            } else {
                MASCARA_VAZIO
            };
            mascara_igual += u64::from(classe == p.mascara[i]);
            let g_proto = usize::from(proto(&ids, x, y)[0]) / 20;
            let nome_proto = if g_proto == 0 {
                None
            } else {
                Some(GRUPOS_DO_PROTOTIPO[g_proto - 1])
            };
            let nome_nosso = nomes_nossos.get(&p.grupos[i]).map(String::as_str);
            grupo_igual += u64::from(nome_proto == nome_nosso);
            let a = proto(&albedo, x, y);
            for (k, &canal) in a.iter().enumerate() {
                dif_albedo += u64::from(canal.abs_diff(p.albedo[i * 3 + k]));
            }
        }
    }
    let f = |v: u64| v as f64 / n as f64;
    eprintln!(
        "protótipo x Rust: máscara igual {:.4}, grupo igual {:.4}, albedo diferença média {:.2}/255",
        f(mascara_igual),
        f(grupo_igual),
        dif_albedo as f64 / (n * 3) as f64
    );
    assert!(f(mascara_igual) > 0.99, "máscara {}", f(mascara_igual));
    assert!(f(grupo_igual) > 0.98, "grupos {}", f(grupo_igual));
    assert!(dif_albedo as f64 / (n * 3) as f64 <= 9.0);
}

#[test]
#[ignore]
fn depuracao_grava_pngs() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    cozinha(&mut r);
    let opcoes = opcoes_rapidas(QualidadeRealista::navegacao());
    let e = exportar(&mut r, &camera_da_cozinha(), &pedido(640, 360, &opcoes));
    let pasta = std::path::Path::new("/tmp/pr3-dbg");
    std::fs::create_dir_all(pasta).unwrap();
    std::fs::write(pasta.join("cor.png"), e.png_da_cor(&[]).unwrap()).unwrap();
    for a in e.passes.as_ref().unwrap().arquivos("k", &[]).unwrap() {
        std::fs::write(pasta.join(a.nome), a.bytes).unwrap();
    }
}
