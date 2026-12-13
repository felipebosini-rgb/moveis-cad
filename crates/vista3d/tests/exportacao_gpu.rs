//! Testes de GPU da exportação de imagem e dos passes para a IA. Mesmo padrão de `realista_gpu.rs`:
//! sem adaptador cada teste avisa e passa; com `AXIORDOS_EXIGIR_GPU=1` a falta dele é falha. O
//! dispositivo tem os limites "downlevel" do Slint (textura de até 2048 nos testes).

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use modelo::{
    Ambiente, Chapa, Fitas, Id, Material, Medida, Movel, Origem, Papel, Projeto, TipoMaterial,
    Transformacao, Veio,
};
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
    Aparencia, CameraVista, CenaVista, CenasImportadas, MalhaMundo, ModoVista, OpcoesDesenho,
    OpcoesRealista, Projecao, QualidadeRealista, ReferenciaObjeto, Renderizador, VarianteMaquete,
};

fn criar_dispositivo() -> Option<(wgpu_::Device, wgpu_::Queue)> {
    criar_dispositivo_com(|_| {})
}

/// Como [`criar_dispositivo`], com os limites ajustados por `ajustar`.
fn criar_dispositivo_com(
    ajustar: impl FnOnce(&mut wgpu_::Limits),
) -> Option<(wgpu_::Device, wgpu_::Queue)> {
    let mut limites = wgpu_::Limits::downlevel_webgl2_defaults();
    ajustar(&mut limites);
    let instancia =
        wgpu_::Instance::new(wgpu_::InstanceDescriptor::new_without_display_handle_from_env());
    let adaptador = pollster::block_on(instancia.request_adapter(&wgpu_::RequestAdapterOptions {
        power_preference: wgpu_::PowerPreference::LowPower,
        ..Default::default()
    }))
    .ok()?;
    pollster::block_on(adaptador.request_device(&wgpu_::DeviceDescriptor {
        required_limits: limites,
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
    // A exportação solta os alvos de tela ao fim (memória): o passe de id da seleção vem de um
    // quadro desenhado de novo, com a mesma câmera, as mesmas opções e o mesmo tamanho.
    assert!(r.ler_imagem_id().is_none());
    r.desenhar(
        &camera_da_cozinha(),
        &OpcoesDesenho {
            modo: ModoVista::Realista,
            realista: Some(&opcoes),
            ..OpcoesDesenho::default()
        },
        480,
        270,
    );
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
            let nome_nosso = nomes_nossos.get(&(p.grupos[i] as u8)).map(String::as_str);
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

/// Os vãos da cozinha de teste batem com as medidas da cena (`teste-render-ia/cena.html`, metros
/// para mm): geladeira de 0,12 a 0,87 m em X, balcão de 0,95 a 3,95, bancada de 0,94 a 3,96 e de
/// 0,87 a 0,91 de altura, aéreos a partir de 1,45 m, painel em 3,962 m, cooktop até 0,92 m e a
/// torneira da cuba até 1,213 m.
#[test]
fn os_vaos_da_cozinha_batem_com_a_cena_de_teste() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    cozinha(&mut r);
    let opcoes = opcoes_rapidas(qualidade_sem_suavizar());
    let e = exportar(&mut r, &camera_da_cozinha(), &pedido(640, 360, &opcoes));
    let j = analisar(&e.passes.unwrap().medidas).expect("JSON válido");
    assert_eq!(
        j.chave("vao_maximo_mm").unwrap().como_numero(),
        Some(1500.0)
    );
    let vaos = j.chave("vaos").unwrap().como_lista().unwrap();
    let texto = |v: &Valor, k: &str| v.chave(k).unwrap().como_texto().unwrap().to_string();
    let achar = |eixo: &str, a: &str, b: &str| -> Option<&Valor> {
        vaos.iter().find(|v| {
            texto(v, "eixo") == eixo && texto(v, "nome_a") == a && texto(v, "nome_b") == b
        })
    };
    let esperados = [
        // Horizontais (eixo X): geladeira com o que está ao lado dela.
        ("x", "Geladeira", "Balcão", 80.0),
        ("x", "Geladeira", "Bancada", 70.0),
        ("x", "Geladeira", "Aéreos", 80.0),
        // O painel de 18 mm na ponta direita.
        ("x", "Balcão", "Painel", 12.0),
        ("x", "Bancada", "Painel", 2.0),
        ("x", "Aéreos", "Painel", 12.0),
        // Cooktop e cuba lado a lado na bancada.
        ("x", "Cooktop", "Cuba", 190.0),
        // Verticais (eixo Z): bancada e aéreo, e os objetos sobre a bancada.
        ("z", "Bancada", "Aéreos", 540.0),
        ("z", "Cooktop", "Aéreos", 530.0),
        ("z", "Cuba", "Aéreos", 237.0),
        // O balcão sob a bancada, e o cooktop e a cuba sobre ela.
        ("z", "Balcão", "Bancada", 0.0),
        ("z", "Bancada", "Cooktop", 0.0),
        ("z", "Bancada", "Cuba", 0.0),
        // A bancada livre ao lado da cuba, até o painel (a cuba termina em x = 3700 mm).
        ("x", "Cuba", "Painel", 262.0),
    ];
    // A lista é EXATA: nenhum vão a mais. Em especial o forno, embutido no balcão, não tem vão com
    // o painel nem com a bancada (entre eles há balcão, não vão).
    assert_eq!(
        vaos.len(),
        esperados.len(),
        "vãos a mais: {:?}",
        vaos.iter()
            .map(|v| (texto(v, "eixo"), texto(v, "nome_a"), texto(v, "nome_b")))
            .collect::<Vec<_>>()
    );
    for (eixo, a, b, mm) in esperados {
        let v = achar(eixo, a, b).unwrap_or_else(|| panic!("falta o vão {a} - {b} em {eixo}"));
        let medido = numero(v, "vao_mm");
        assert!(
            (medido - mm).abs() <= 3.0,
            "vão {a} - {b}: {medido} mm, esperado {mm}"
        );
        // Os dois grupos estão no JSON e o vão fecha: fim - início = vão.
        for k in ["grupo_a", "grupo_b"] {
            let indice = numero(v, k);
            assert!(
                j.chave("grupos")
                    .unwrap()
                    .como_lista()
                    .unwrap()
                    .iter()
                    .any(|g| numero(g, "indice") == indice)
            );
        }
        assert!((numero(v, "fim_mm") - numero(v, "inicio_mm") - medido).abs() < 0.01);
        assert_eq!(v.chave("aproximado"), Some(&Valor::Booleano(false)));
        let tipo = if eixo == "z" {
            "vertical"
        } else {
            "horizontal"
        };
        assert_eq!(texto(v, "tipo"), tipo);
    }
    // O balcão não tem vão com o aéreo: a bancada está no meio. E o ambiente não participa.
    assert!(achar("z", "Balcão", "Aéreos").is_none());
    for v in vaos {
        for k in ["nome_a", "nome_b"] {
            assert!(!["Parede", "Piso", "Azulejo", "Janela"].contains(&texto(v, k).as_str()));
        }
        let mm = numero(v, "vao_mm");
        assert!((0.0..=1500.0).contains(&mm), "{mm}");
    }
}

// ---------------------------------------------------------------------------------------------
// Medidas do móvel de um Projeto real (CenaVista::montar), ponta a ponta na GPU.
// ---------------------------------------------------------------------------------------------

fn mm(v: f64) -> Medida {
    Medida::de_decimos((v * 10.0).round() as i32)
}

/// Rotação que leva o X local para +Z, Y para +Y e Z para -X (det = +1): uma lateral em pé.
fn em_pe() -> Transformacao {
    Transformacao {
        translacao: [0.0; 3],
        rotacao: [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]],
    }
}

/// Um projeto com dois móveis-caixa (laterais em pé, base e tampo): `nome1` de 800 x 550 x 720 em
/// (0, 0, 0) girado `giro1` graus, e `nome2` de 400 x 300 x 900 em (2200, 0, 0) girado `giro2`.
/// Largura = X, profundidade = Y e altura = Z do móvel, como em `chapas/src/motor/orientacoes.rs`.
fn projeto_de_dois_moveis(nome1: &str, giro1: f64, nome2: &str, giro2: f64) -> Projeto {
    let mut p = Projeto::novo("Teste");
    p.transacao("Montar", |tx| {
        let material = tx.inserir(Material {
            nome: "MDF".into(),
            codigo: "MDF".into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Chapa {
                espessura: mm(18.0),
                comprimento: mm(2750.0),
                largura: mm(1850.0),
                tem_veio: false,
                refilo: mm(0.0),
            },
            cor: Some([200, 160, 110]),
            textura: None,
            aparencia: None,
        });
        let ambiente = tx.inserir(Ambiente {
            codigo: 0,
            nome: "Sala".into(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
        });
        for (nome, giro, x, (l, pr, a)) in [
            (nome1, giro1, 0.0, (800.0, 550.0, 720.0)),
            (nome2, giro2, 2200.0, (400.0, 300.0, 900.0)),
        ] {
            let movel = tx.inserir(Movel {
                proximo_numero_peca: 1,
                ambiente,
                nome: nome.into(),
                posicao: Transformacao::rotacao_z(giro).com_translacao(x, 0.0, 0.0),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            });
            let e = 18.0;
            let pecas = [
                // (comprimento, largura, posição no móvel)
                (a, pr, em_pe().com_translacao(e, 0.0, 0.0)),
                (a, pr, em_pe().com_translacao(l, 0.0, 0.0)),
                (l - 2.0 * e, pr, Transformacao::translacao(e, 0.0, 0.0)),
                (l - 2.0 * e, pr, Transformacao::translacao(e, 0.0, a - e)),
            ];
            for (c, lg, posicao) in pecas {
                tx.inserir(Chapa {
                    numero: 0,
                    movel,
                    nome: None,
                    origem: Origem::Manual,
                    papel: Papel::Outro("Peça".into()),
                    comprimento: mm(c),
                    largura: mm(lg),
                    espessura: mm(e),
                    material,
                    veio: Veio::Indiferente,
                    fitas: Fitas::default(),
                    usinagens: vec![],
                    posicao,
                    etiquetas: vec![],
                });
            }
        }
        Ok(())
    })
    .expect("montar");
    p
}

fn camera_dos_dois_moveis() -> CameraVista {
    CameraVista {
        olho: [1100.0, -3800.0, 1600.0],
        alvo: [1100.0, 300.0, 400.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 55.0,
        },
        perto: 100.0,
        longe: 20_000.0,
    }
}

/// Exporta `cena` com passes (480 x 270, sem suavização) e devolve o JSON lido e a imagem.
fn exportar_cena_e_json(
    r: &mut Renderizador,
    cena: CenaVista,
    camera: &CameraVista,
) -> (Valor, ImagemExportada) {
    r.definir_cena(Arc::new(cena), camera.alvo);
    let opcoes = opcoes_rapidas(qualidade_sem_suavizar());
    let p = PedidoExportacao::nova(480, 270, &opcoes).com_passes();
    let e = exportar(r, camera, &p);
    let j = analisar(&e.passes.as_ref().unwrap().medidas).expect("JSON válido");
    (j, e)
}

fn grupo_por_nome<'a>(j: &'a Valor, nome: &str) -> &'a Valor {
    j.chave("grupos")
        .unwrap()
        .como_lista()
        .unwrap()
        .iter()
        .find(|g| g.chave("nome").and_then(Valor::como_texto) == Some(nome))
        .unwrap_or_else(|| panic!("grupo {nome} fora da imagem"))
}

fn numero(v: &Valor, k: &str) -> f64 {
    v.chave(k).unwrap().como_numero().unwrap()
}

fn dimensoes_do_grupo(g: &Valor) -> (f64, f64, f64, String) {
    let d = g.chave("dimensoes_mm").unwrap();
    (
        numero(d, "largura"),
        numero(d, "profundidade"),
        numero(d, "altura"),
        d.chave("origem").unwrap().como_texto().unwrap().to_string(),
    )
}

/// O retângulo (x, y, largura, altura) que o JSON dá, e o que sai dos pixels dos `ids` na imagem.
fn retangulo_do_json(v: &Valor) -> [f64; 4] {
    let r = v.chave("retangulo").unwrap();
    ["x", "y", "largura", "altura"].map(|k| numero(r, k))
}

fn retangulo_dos_pixels(ids: &[u32], largura: u32, quais: &[u32]) -> [f64; 4] {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
    for (i, id) in ids.iter().enumerate() {
        if quais.contains(id) {
            let (x, y) = (i as u32 % largura, i as u32 / largura);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    assert!(x0 <= x1, "objeto fora da imagem");
    [
        f64::from(x0),
        f64::from(y0),
        f64::from(x1 - x0 + 1),
        f64::from(y1 - y0 + 1),
    ]
}

fn ids_do_grupo(g: &Valor) -> Vec<u32> {
    g.chave("objetos")
        .unwrap()
        .como_lista()
        .unwrap()
        .iter()
        .map(|v| v.como_numero().unwrap() as u32)
        .collect()
}

/// As medidas do móvel inteiro (não as da caixa do mundo) com o móvel girado, de ponta a ponta:
/// Projeto -> `CenaVista::montar` -> GPU -> JSON. Valores diferentes nos três eixos pegam a troca
/// de largura, profundidade e altura; os giros de 30, 90 e -45 graus pegam o uso da caixa do mundo.
#[test]
fn movel_girado_tem_no_json_as_medidas_do_movel() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    for (g1, g2) in [(0.0, 0.0), (30.0, 90.0), (-45.0, 180.0)] {
        let projeto = projeto_de_dois_moveis("Balcão", g1, "Torre", g2);
        let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
        let (j, e) = exportar_cena_e_json(&mut r, cena, &camera_dos_dois_moveis());
        let balcao = grupo_por_nome(&j, "Balcão");
        let torre = grupo_por_nome(&j, "Torre");
        assert_eq!(
            dimensoes_do_grupo(balcao),
            (800.0, 550.0, 720.0, "movel".into()),
            "Balcão girado {g1}"
        );
        assert_eq!(
            dimensoes_do_grupo(torre),
            (400.0, 300.0, 900.0, "movel".into()),
            "Torre girada {g2}"
        );
        for g in [balcao, torre] {
            assert_eq!(g.chave("tipo").unwrap().como_texto(), Some("movel"));
            assert_eq!(g.chave("classe").unwrap().como_texto(), Some("travado"));
            assert_eq!(ids_do_grupo(g).len(), 4, "as quatro peças do móvel");
        }
        // As peças trazem as medidas reais delas (comprimento x largura x espessura), não as da
        // caixa do mundo.
        let reais = [
            (720.0, 550.0, 18.0),
            (764.0, 550.0, 18.0),
            (900.0, 300.0, 18.0),
            (364.0, 300.0, 18.0),
        ];
        for o in j.chave("objetos").unwrap().como_lista().unwrap() {
            let peca = o.chave("peca_mm").unwrap();
            let medida = (
                numero(peca, "comprimento"),
                numero(peca, "largura"),
                numero(peca, "espessura"),
            );
            assert!(reais.contains(&medida), "peça {medida:?}");
        }
        // O vão entre os dois móveis: exato com os móveis alinhados (800 mm de largura de um e o
        // outro a partir de 2200); com um girado fora de 90 graus a caixa do mundo é só uma
        // envolvente e o vão sai marcado como aproximado.
        let vaos = j.chave("vaos").unwrap().como_lista().unwrap();
        if g1 == 0.0 {
            assert_eq!(vaos.len(), 1, "{vaos:?}");
            assert_eq!(numero(&vaos[0], "vao_mm"), 1400.0);
            assert_eq!(vaos[0].chave("aproximado"), Some(&Valor::Booleano(false)));
        } else {
            for v in vaos {
                assert_eq!(v.chave("aproximado"), Some(&Valor::Booleano(true)));
            }
        }
        // O retângulo de cada grupo é a caixa exata dos pixels dos objetos dele.
        let p = e.passes.as_ref().unwrap();
        for g in [balcao, torre] {
            assert_eq!(
                retangulo_do_json(g),
                retangulo_dos_pixels(&p.ids, e.largura, &ids_do_grupo(g)),
                "retângulo do grupo {:?}",
                g.chave("nome")
            );
        }
        // E o de cada objeto.
        for o in j.chave("objetos").unwrap().como_lista().unwrap() {
            let id = numero(o, "id") as u32;
            assert_eq!(
                retangulo_do_json(o),
                retangulo_dos_pixels(&p.ids, e.largura, &[id]),
                "retângulo do objeto {id}"
            );
        }
    }
}

/// Dois móveis de mesmo nome são "Balcão" e "Balcão (2)", cada um com a medida dele; duas
/// decorações homônimas são dois grupos; uma decoração com o nome de um móvel não entra no grupo
/// dele (nem herda tipo, classe e medidas).
#[test]
fn nomes_repetidos_nao_misturam_grupos_nem_medidas() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let projeto = projeto_de_dois_moveis("Balcão", 30.0, "Balcão", 90.0);
    let mut cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let caixa = |x: f64, y: f64, l: f64, p: f64, a: f64| {
        MalhaMundo::caixa_orientada(
            &Transformacao::translacao(x, y, 0.0),
            l,
            p,
            a,
            [90, 90, 200, 255],
        )
    };
    let deco = |c: &mut CenaVista, nome: &str, m: MalhaMundo| {
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            nome.into(),
            m,
        )
    };
    let deco_balcao = deco(
        &mut cena,
        "Balcão",
        caixa(-1300.0, -200.0, 300.0, 300.0, 300.0),
    );
    deco(
        &mut cena,
        "Cadeira",
        caixa(-700.0, -900.0, 450.0, 450.0, 900.0),
    );
    deco(
        &mut cena,
        "Cadeira",
        caixa(2900.0, -900.0, 450.0, 450.0, 900.0),
    );
    let (j, e) = exportar_cena_e_json(&mut r, cena, &camera_dos_dois_moveis());

    let b1 = grupo_por_nome(&j, "Balcão");
    let b2 = grupo_por_nome(&j, "Balcão (2)");
    // Qual móvel ficou com "Balcão" e qual com "Balcão (2)" depende da ordem das chapas no
    // projeto; cada um tem a medida do seu.
    let mut medidas = [dimensoes_do_grupo(b1), dimensoes_do_grupo(b2)];
    medidas.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(
        medidas,
        [
            (400.0, 300.0, 900.0, "movel".into()),
            (800.0, 550.0, 720.0, "movel".into())
        ]
    );
    assert!(!ids_do_grupo(b1).contains(&deco_balcao));
    assert!(!ids_do_grupo(b2).contains(&deco_balcao));
    assert_eq!(ids_do_grupo(b1).len(), 4);
    assert_eq!(ids_do_grupo(b2).len(), 4);

    // A decoração "Balcão": o próprio grupo, livre, com a caixa dela.
    let da_decoracao = j
        .chave("grupos")
        .unwrap()
        .como_lista()
        .unwrap()
        .iter()
        .find(|g| ids_do_grupo(g) == [deco_balcao])
        .expect("grupo próprio da decoração");
    assert_eq!(
        da_decoracao.chave("tipo").unwrap().como_texto(),
        Some("decoracao")
    );
    assert_eq!(
        da_decoracao.chave("classe").unwrap().como_texto(),
        Some("livre")
    );
    assert_eq!(
        dimensoes_do_grupo(da_decoracao),
        (300.0, 300.0, 300.0, "caixa_do_mundo".into())
    );
    // O retângulo do móvel não ficou maior por causa dela.
    let p = e.passes.as_ref().unwrap();
    for b in [b1, b2] {
        assert_eq!(
            retangulo_do_json(b),
            retangulo_dos_pixels(&p.ids, e.largura, &ids_do_grupo(b))
        );
    }

    // As duas cadeiras: dois grupos de 450 x 450 x 900, e não um de 4050 de largura.
    let c1 = grupo_por_nome(&j, "Cadeira");
    let c2 = grupo_por_nome(&j, "Cadeira (2)");
    for c in [c1, c2] {
        assert_eq!(
            dimensoes_do_grupo(c),
            (450.0, 450.0, 900.0, "caixa_do_mundo".into())
        );
        assert_eq!(ids_do_grupo(c).len(), 1);
    }
}

/// "Parar" cancela em **qualquer** ponto do progresso, inclusive na imagem de um bloco só e na
/// chamada final: o resultado é `Cancelada` e nada é devolvido.
#[test]
fn parar_cancela_em_qualquer_ponto_inclusive_com_um_bloco() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    cozinha(&mut r);
    let opcoes = opcoes_rapidas(qualidade_sem_suavizar());
    let cam = camera_da_cozinha();
    for (limite, passes) in [(None, true), (None, false), (Some(100), true)] {
        let mut p = PedidoExportacao::nova(160, 90, &opcoes);
        p.limite_de_textura = limite;
        if limite.is_some() {
            p.margem_forcada = Some(8); // só interessa o número de blocos
        }
        if passes {
            p = p.com_passes();
        }
        // Quantas vezes o progresso é chamado numa exportação sem cancelar.
        let mut chamadas = Vec::new();
        let mut contar = |feito: usize, total: usize| {
            chamadas.push((feito, total));
            true
        };
        let ok = r
            .exportar_imagem(&cam, &p, Some(&mut contar))
            .expect("sem cancelar");
        let total = ok.blocos;
        assert_eq!(limite.is_none(), total == 1, "{total} blocos");
        // Antes de cada bloco, depois da cor e (com passes) a cada faixa, mais a final.
        assert!(
            chamadas.len() > 2 * total,
            "{} chamadas para {total} bloco(s): {chamadas:?}",
            chamadas.len()
        );
        assert_eq!(chamadas.last(), Some(&(total, total)));
        // Cancelando na chamada de número `n` (de 0 em diante), dá `Cancelada`, para toda `n`.
        for n in 0..chamadas.len() {
            let mut k = 0;
            let mut parar_em_n = |_: usize, _: usize| {
                k += 1;
                k - 1 != n
            };
            let res = r.exportar_imagem(&cam, &p, Some(&mut parar_em_n));
            assert!(
                matches!(res, Err(ErroExportacao::Cancelada)),
                "cancelando na chamada {n} de {} ({total} bloco(s), passes {passes}): {:?}",
                chamadas.len(),
                res.map(|i| i.blocos)
            );
        }
    }
}

/// Um erro do wgpu dentro do escopo vira valor de retorno (no app, o dispositivo do Slint não tem
/// tratador de erro e o erro viraria pânico na thread de exportação); sem erro, nada é relatado e a
/// exportação segue igual.
#[test]
fn erros_do_wgpu_na_exportacao_viram_resultado_e_nao_panico() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    // Uma textura de largura zero é erro de validação: sem o escopo, o tratador padrão entra em
    // pânico.
    let (_, erro) = r.capturar_erros_de_gpu(|_| {
        device.create_texture(&wgpu_::TextureDescriptor {
            label: Some("inválida"),
            size: wgpu_::Extent3d {
                width: 0,
                height: 4,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu_::TextureDimension::D2,
            format: wgpu_::TextureFormat::Rgba8Unorm,
            usage: wgpu_::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
    });
    let (e_memoria, texto) = erro.expect("o erro de validação foi capturado");
    assert!(!e_memoria);
    assert!(!texto.is_empty());
    // Sem erro: nada capturado, e o valor volta.
    let (v, erro) = r.capturar_erros_de_gpu(|_| 7);
    assert_eq!((v, erro), (7, None));
    // O escopo foi fechado: uma exportação normal logo depois funciona.
    cozinha(&mut r);
    let opcoes = opcoes_rapidas(qualidade_sem_suavizar());
    let e = exportar(&mut r, &camera_da_cozinha(), &pedido(64, 36, &opcoes));
    assert_eq!(e.cor.len(), 64 * 36 * 3);
}

/// O escopo de erro está DENTRO de `exportar_imagem` (não só em `capturar_erros_de_gpu`): num
/// dispositivo cujo `max_buffer_size` é de 4 MiB, a exportação de 1920 x 1080 com passes pede um
/// buffer de leitura de 8,3 MB, e o erro de validação do wgpu volta como `Err`, sem pânico (no app
/// seria o pânico da thread de exportação). Sem o escopo, este teste entra em pânico. O
/// `Renderizador` continua usável: uma exportação pequena depois é igual à de antes.
#[test]
fn exportar_imagem_devolve_erro_e_nao_panico_quando_o_wgpu_recusa_um_buffer() {
    let _guarda = trava_de_gpu();
    let Some((device, queue)) = criar_dispositivo_com(|l| l.max_buffer_size = 4 << 20) else {
        if exigir_gpu() {
            panic!("sem adaptador wgpu, e AXIORDOS_EXIGIR_GPU=1 pede um");
        }
        eprintln!("AVISO: sem adaptador wgpu; teste de GPU ignorado");
        return;
    };
    let mut r = Renderizador::novo(&device, &queue);
    cozinha(&mut r);
    let opcoes = opcoes_rapidas(QualidadeRealista::navegacao());
    let camera = camera_da_cozinha();
    let pequeno = pedido(320, 180, &opcoes);
    let antes = exportar(&mut r, &camera, &pequeno);
    let grande = pedido(1920, 1080, &opcoes);
    let resultado = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        r.exportar_imagem(&camera, &grande, None)
    }));
    match resultado {
        Ok(Err(erro @ ErroExportacao::ErroDaPlaca(_))) => {
            let texto = erro.to_string();
            assert!(texto.starts_with("Erro da placa de vídeo"), "{texto}");
            assert!(!texto.contains("ler a imagem"), "{texto}");
        }
        Ok(outro) => panic!(
            "esperava um erro da GPU, veio {:?}",
            outro.map(|i| i.blocos)
        ),
        Err(_) => panic!("o erro do wgpu virou pânico: falta o escopo dentro de exportar_imagem"),
    }
    let depois = exportar(&mut r, &camera, &pequeno);
    assert!(antes == depois, "a exportação seguinte mudou");
}

/// Uma imagem de um bloco só com passes solta os alvos de tela antes dos passes e os alvos dos
/// passes no fim (o pico de GPU a 4K cai de 753 para 595 MiB estimados): depois da exportação nada
/// disso fica alocado, e a exportação seguinte dá os mesmos bytes.
#[test]
fn a_exportacao_solta_os_alvos_de_tela_e_dos_passes() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    cozinha(&mut r);
    let opcoes = opcoes_rapidas(qualidade_sem_suavizar());
    let p = pedido(320, 180, &opcoes);
    let primeira = exportar(&mut r, &camera_da_cozinha(), &p);
    assert_eq!(primeira.blocos, 1);
    assert!(
        r.tamanho().is_none(),
        "os alvos de cor e id do Renderizador"
    );
    let realista = r.memoria_realista().expect("o Realista foi usado");
    assert_eq!(realista.alvos, 0, "HDR, acúmulo, profundidade e GTAO");
    assert_eq!(r.memoria_dos_passes(), 0, "alvos dos passes");
    // O que fica (sombras, céu, tabelas) é o que torna a próxima exportação barata.
    assert!(realista.total() > 0);
    let segunda = exportar(&mut r, &camera_da_cozinha(), &p);
    assert_eq!(primeira, segunda);
}

/// Mais de 255 grupos: `-grupos.png` passa a 16 bits e cada grupo tem o próprio cinza (em 8 bits o
/// cinza saturaria em 255 e dois grupos ficariam iguais). Até 255 continua em 8 bits.
#[test]
fn mais_de_255_grupos_vao_para_um_png_de_16_bits_sem_colisao() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let cena_com = |n: usize| {
        let mut cena = CenaVista::vazia();
        // Uma parede de caixas de 100 mm, 20 por fileira, cada uma um objeto (um grupo).
        for k in 0..n {
            let (col, fil) = ((k % 20) as f64, (k / 20) as f64);
            let m = MalhaMundo::caixa_orientada(
                &Transformacao::translacao(col * 150.0, 0.0, fil * 150.0),
                100.0,
                100.0,
                100.0,
                [90, 90, 200, 255],
            );
            cena.adicionar(
                ReferenciaObjeto::Decoracao { malha: Id::novo() },
                format!("Caixa {k}"),
                m,
            );
        }
        cena
    };
    let camera = CameraVista {
        olho: [1500.0, -4200.0, 1100.0],
        alvo: [1500.0, 0.0, 1100.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Ortogonal { altura: 2400.0 },
        perto: 100.0,
        longe: 20_000.0,
    };
    let opcoes = opcoes_rapidas(qualidade_sem_suavizar());
    for (n, em_16_bits) in [(255usize, false), (300, true)] {
        r.definir_cena(Arc::new(cena_com(n)), camera.alvo);
        let p = PedidoExportacao::nova(960, 540, &opcoes).com_passes();
        let e = exportar(&mut r, &camera, &p);
        let passes = e.passes.as_ref().unwrap();
        assert_eq!(passes.grupos_em_16_bits, em_16_bits, "{n} grupos");
        // Cada id visível tem um cinza só e dois ids têm cinzas diferentes.
        let mut cinza_do_id = std::collections::BTreeMap::new();
        for (&id, &g) in passes.ids.iter().zip(&passes.grupos) {
            if id != 0 {
                assert_eq!(*cinza_do_id.entry(id).or_insert(g), g);
            }
        }
        let distintos: std::collections::BTreeSet<_> = cinza_do_id.values().collect();
        assert_eq!(
            distintos.len(),
            cinza_do_id.len(),
            "cinzas repetidos com {n} grupos"
        );
        assert!(
            cinza_do_id.len() > 200,
            "{} objetos à vista",
            cinza_do_id.len()
        );
        assert_eq!(passes.grupos.iter().any(|&g| g > 255), em_16_bits);
        // O arquivo e o JSON dizem o formato.
        let arquivos = passes.arquivos("g", &[]).unwrap();
        let png = &arquivos
            .iter()
            .find(|a| a.nome == "g-grupos.png")
            .unwrap()
            .bytes;
        let img = image::load_from_memory(png).unwrap();
        assert_eq!(
            img.color(),
            if em_16_bits {
                image::ColorType::L16
            } else {
                image::ColorType::L8
            }
        );
        let j = analisar(&passes.medidas).unwrap();
        let formato = j
            .chave("passes")
            .unwrap()
            .chave("grupos")
            .unwrap()
            .chave("formato")
            .unwrap();
        assert_eq!(
            formato.como_texto(),
            Some(if em_16_bits {
                "PNG cinza 16 bits"
            } else {
                "PNG cinza 8 bits"
            })
        );
        if em_16_bits {
            let luma = img.to_luma16();
            assert!(
                luma.as_raw()
                    .iter()
                    .zip(&passes.grupos)
                    .all(|(a, b)| a == b)
            );
        }
    }
}
