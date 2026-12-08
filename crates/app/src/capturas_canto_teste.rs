//! Capturas da tela do canto (F2b-2 §4): a vista 3D e a planta renderizadas na GPU (de software,
//! sob Xvfb + lavapipe) e gravadas em PNG. Só roda com `AXIORDOS_CAPTURAS=<pasta>` e um adaptador
//! wgpu; sem a variável o teste não faz nada, como as demais capturas do app.

use std::path::{Path, PathBuf};

use editor::{PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{Ambiente, Fase, Id, LadoReferencia, Movel, Parede, PontoPlanta, Projeto};
use vista3d::exportacao::png::{FormatoPng, codificar_png, textos_padrao};
use vista3d::{
    CameraVista, CenaVista, ImagemCor, ModoVista, OpcoesDesenho, Renderizador, V3,
    camera_isometrica_para,
};

use crate::gaveteiro_ui::camera_da_previa;
use crate::movel_ui::testes::{catalogo, pedido};
use crate::planta_teste::{Mesa, dispositivo_ou_aviso};

/// A sala 3000 × 2500 (eixos na face de dentro), como nos testes de encaixe.
fn sala() -> Sessao {
    use LadoReferencia::{Direito, Esquerdo};
    let paredes = [
        ((0.0, 0.0), (3000.0, 0.0), Esquerdo),
        ((3000.0, 0.0), (3000.0, 2500.0), Esquerdo),
        ((3000.0, 2500.0), (0.0, 2500.0), Esquerdo),
        ((0.0, 0.0), (0.0, 2500.0), Direito),
    ];
    let mut p = Projeto::novo("Canto");
    p.transacao("Sala", |tx| {
        let ambiente = tx.inserir(Ambiente {
            codigo: 0,
            nome: "Cozinha".into(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
        });
        for (a, b, lado) in paredes {
            tx.inserir(Parede {
                ambiente,
                inicio: PontoPlanta::novo(a.0, a.1),
                fim: PontoPlanta::novo(b.0, b.1),
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: lado,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
        }
        Ok(())
    })
    .unwrap();
    Sessao::com_projeto(p)
}

/// Um móvel de partida encaixado no canto mais perto (o primeiro da lista). Devolve o ponto do
/// canto, em planta, para o close-up.
fn movel_no_canto(partida: PontoDePartida) -> (Sessao, Id<Movel>, [f64; 2]) {
    let mut s = sala();
    let c = catalogo();
    let p = PedidoDeInsercao {
        partida,
        ..pedido()
    };
    let m = s.inserir_movel_de_partida(&p, &c).expect("inserir o móvel");
    let encaixe = s.encaixar_no_canto(m, 0).expect("encaixar no canto");
    (s, m, encaixe.ponto)
}

/// Renderiza a cena inteira (ou só o que está perto do canto) e lê a imagem de volta.
fn vista_3d(
    s: &mut Sessao,
    device: &vista3d::wgpu::Device,
    queue: &vista3d::wgpu::Queue,
    camera: &CameraVista,
    tamanho: (u32, u32),
) -> ImagemCor {
    let mut r = Renderizador::novo(device, queue);
    r.definir_cena(s.cena(), camera.alvo);
    let _ = r.desenhar(
        camera,
        &OpcoesDesenho {
            modo: ModoVista::SombreadoComArestas,
            selecionados: &[],
            anotacoes: &[],
            fundo: vista3d::FUNDO_MAQUETE,
            realista: None,
        },
        tamanho.0,
        tamanho.1,
    );
    r.ler_imagem_cor().expect("imagem da vista 3D")
}

/// Câmera isométrica que enquadra só os pontos a menos de `raio` mm do canto (planta).
fn camera_de_perto(cena: &CenaVista, canto: [f64; 2], raio: f64, aspecto: f64) -> CameraVista {
    camera_isometrica_para(
        cena.objetos
            .iter()
            .flat_map(|o| o.malha.posicoes.iter().copied())
            .filter(|p: &V3| (p[0] - canto[0]).hypot(p[1] - canto[1]) < raio),
        aspecto,
    )
}

fn gravar(img: &ImagemCor, pasta: &Path, nome: &str) {
    let rgb: Vec<u8> = img
        .dados
        .chunks_exact(4)
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let mut textos = textos_padrao();
    textos.push(("Description".into(), format!("F2b-2 §4: {nome}")));
    let png = codificar_png(img.largura, img.altura, &rgb, FormatoPng::Rgb8Srgb, &textos)
        .expect("codificar o PNG");
    std::fs::write(pasta.join(nome), png).expect("gravar o PNG");
}

#[test]
fn com_gpu_capturas_da_tela_do_canto() {
    let Ok(pasta) = std::env::var("AXIORDOS_CAPTURAS") else {
        return;
    };
    let Some((device, queue)) = dispositivo_ou_aviso() else {
        return;
    };
    let pasta = PathBuf::from(pasta);
    std::fs::create_dir_all(&pasta).expect("criar a pasta das capturas");
    let tamanho = (1200, 800);
    let aspecto = f64::from(tamanho.0) / f64::from(tamanho.1);

    // 01 e 05: o balcão em L no canto (a vista inteira e a régua de perto).
    let (mut s, _, canto) = movel_no_canto(PontoDePartida::BalcaoEmL);
    let cena = s.cena();
    let inteira = camera_da_previa(&cena, aspecto);
    let img = vista_3d(&mut s, &device, &queue, &inteira, tamanho);
    gravar(&img, &pasta, "01-balcao-em-l-3d.png");
    let perto = camera_de_perto(&cena, canto, 1100.0, aspecto);
    let img = vista_3d(&mut s, &device, &queue, &perto, tamanho);
    gravar(&img, &pasta, "05-regua-de-perto.png");

    // 02: o roupeiro em U no canto.
    let (mut s, _, _) = movel_no_canto(PontoDePartida::RoupeiroEmU);
    let cena = s.cena();
    let camera = camera_da_previa(&cena, aspecto);
    let img = vista_3d(&mut s, &device, &queue, &camera, tamanho);
    gravar(&img, &pasta, "02-roupeiro-em-u.png");

    // 03: a planta com o contorno em L e as paredes (a mesma planta que a janela desenha).
    let (s, _, _) = movel_no_canto(PontoDePartida::BalcaoEmL);
    let mut mesa = Mesa::com_sessao(s);
    mesa.planta.render = Some(vista3d::desenho2d::Renderizador2D::novo(&device, &queue));
    mesa.planta.enquadrar_tudo(&mut mesa.sessao);
    let _ = mesa
        .planta
        .desenhar(&mut mesa.sessao, 0, (1100, 800), 1.0)
        .expect("textura da planta");
    let img = mesa
        .planta
        .render
        .as_ref()
        .expect("renderizador da planta")
        .ler_imagem_cor()
        .expect("imagem da planta");
    gravar(&img, &pasta, "03-planta-em-l.png");
}
