//! Capturas offscreen do canto (F2b-2 §4, plano das capturas da revisão): a vista 3D renderizada
//! na GPU (de software, sob Xvfb + lavapipe) e gravada em PNG. A 02 (roupeiro em U) e a 05 (a
//! régua de perto) saem daqui; a 01, a 03 e a 04 são do programa de verdade (ver `main.rs` e
//! `AXIORDOS_TESTE_CANTO`). Só roda com `AXIORDOS_CAPTURAS=<pasta>` e um adaptador wgpu; sem a
//! variável o teste não faz nada, como as demais capturas do app.

use std::path::{Path, PathBuf};

use editor::{PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Ambiente, Fase, Id, LadoReferencia, Movel, Papel, Parede, PontoPlanta, Projecao, Projeto,
};
use vista3d::exportacao::png::{FormatoPng, codificar_png, textos_padrao};
use vista3d::{
    CameraVista, CenaVista, ImagemCor, ModoVista, OpcoesDesenho, ReferenciaObjeto, Renderizador, V3,
};

use crate::movel_ui::testes::{catalogo, pedido};
use crate::planta_teste::dispositivo_ou_aviso;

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
                nivel: None,
                inicio: PontoPlanta::novo(a.0, a.1),
                fim: PontoPlanta::novo(b.0, b.1),
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: lado,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            });
        }
        Ok(())
    })
    .unwrap();
    Sessao::com_projeto(p)
}

/// Um móvel de partida encaixado no canto de cima à esquerda da sala: o de menor `x − y` entre os
/// encaixes. Ali as normais para dentro são +x e −y, então a frente do móvel vira para a câmera da
/// vista 3D (+x, −y, +z). O canto é escolhido pelo ponto, não pelo índice da lista.
fn movel_no_canto(partida: PontoDePartida) -> (Sessao, Id<Movel>, [f64; 2]) {
    let mut s = sala();
    let c = catalogo();
    let p = PedidoDeInsercao {
        partida,
        ..pedido()
    };
    let m = s.inserir_movel_de_partida(&p, &c).expect("inserir o móvel");
    let escolhido = s
        .encaixes_no_canto(m)
        .into_iter()
        .min_by(|a, b| (a.ponto[0] - a.ponto[1]).total_cmp(&(b.ponto[0] - b.ponto[1])))
        .expect("a sala tem cantos");
    let encaixe = s
        .encaixar_no_canto(m, escolhido.parede_do_fundo, escolhido.parede_do_lado)
        .expect("encaixar no canto");
    (s, m, encaixe.ponto)
}

/// Um móvel de partida encaixado no canto de cima à esquerda, com o fundo na parede de cima (y =
/// 2500): a abertura do móvel fica para −y, para a sala. É o encaixe de cima de menor `x`.
fn movel_no_canto_de_cima(partida: PontoDePartida) -> (Sessao, Id<Movel>) {
    let mut s = sala();
    let c = catalogo();
    let p = PedidoDeInsercao {
        partida,
        ..pedido()
    };
    let m = s.inserir_movel_de_partida(&p, &c).expect("inserir o móvel");
    let escolhido = s
        .encaixes_no_canto(m)
        .into_iter()
        .filter(|e| (e.ponto[1] - 2500.0).abs() < 1e-6 && e.posicao.rotacao[1][1] > 0.5)
        .min_by(|a, b| a.ponto[0].total_cmp(&b.ponto[0]))
        .expect("a sala tem canto na parede de cima");
    s.encaixar_no_canto(m, escolhido.parede_do_fundo, escolhido.parede_do_lado)
        .expect("encaixar no canto");
    (s, m)
}

/// O centro, no mundo, da chapa da régua do canto do móvel (`Papel::Regua`): a caixa dela na cena.
fn centro_da_regua(cena: &CenaVista, s: &Sessao, m: Id<Movel>) -> V3 {
    let (regua, _) = s
        .projeto()
        .chapas_do_movel(m)
        .find(|(_, c)| c.papel == Papel::Regua)
        .expect("o balcão em L tem a régua do canto");
    let objeto = cena
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { chapa, .. } if chapa == regua))
        .expect("a régua está na cena");
    let (lo, hi) = (objeto.caixa.min, objeto.caixa.max);
    [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0)
}

/// Perspectiva de perto, a 1300 mm da régua pela bissetriz do canto (para dentro da sala, em +x e
/// −y) e 500 mm acima dela.
fn camera_da_regua(alvo: V3) -> CameraVista {
    let d = std::f64::consts::FRAC_1_SQRT_2;
    CameraVista {
        olho: [alvo[0] + 1300.0 * d, alvo[1] - 1300.0 * d, alvo[2] + 500.0],
        alvo,
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 40.0,
        },
        perto: 10.0,
        longe: 100_000.0,
    }
}

/// Perspectiva de frente para a abertura do móvel (para −y), a 2,5 vezes a largura dele, 25° acima
/// do alvo e com campo de visão de 45°. De fora da abertura, as frentes das asas (que olham para
/// dentro do U, em X) saem de perfil; só a do meio aparece de frente.
fn camera_de_frente_para_a_abertura(alvo: V3, largura: f64) -> CameraVista {
    let d = 2.5 * largura;
    CameraVista {
        olho: [alvo[0], alvo[1] - d, alvo[2] + d * 25f64.to_radians().tan()],
        alvo,
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 45.0,
        },
        perto: 10.0,
        longe: 100_000.0,
    }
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
            veu: None,
            modo: ModoVista::SombreadoComArestas,
            selecionados: &[],
            anotacoes: &[],
            destaques: &[],
            fundo: vista3d::FUNDO_MAQUETE,
            realista: None,
        },
        tamanho.0,
        tamanho.1,
    );
    r.ler_imagem_cor().expect("imagem da vista 3D")
}

fn gravar(img: &ImagemCor, pasta: &Path, nome: &str) {
    let rgb: Vec<u8> = img
        .dados
        .as_chunks::<4>()
        .0
        .iter()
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

    // 02: o roupeiro em U com o fundo na parede de cima e a abertura para −y, visto de frente para
    // a abertura. A frente do meio (B) aparece de frente; as frentes das asas (A e C) olham uma
    // para a outra e saem de perfil daqui (ver a revisão, §Imagens).
    let (mut s, _) = movel_no_canto_de_cima(PontoDePartida::RoupeiroEmU);
    let cena = s.cena();
    let caixa = cena.caixa();
    let largura = caixa.max[0] - caixa.min[0];
    let camera = camera_de_frente_para_a_abertura(caixa.centro(), largura);
    let img = vista_3d(&mut s, &device, &queue, &camera, tamanho);
    gravar(&img, &pasta, "02-roupeiro-em-u.png");

    // 05: a régua do balcão em L de perto, em perspectiva.
    let (mut s, m, _) = movel_no_canto(PontoDePartida::BalcaoEmL);
    let cena = s.cena();
    let alvo = centro_da_regua(&cena, &s, m);
    let camera = camera_da_regua(alvo);
    let img = vista_3d(&mut s, &device, &queue, &camera, tamanho);
    gravar(&img, &pasta, "05-regua-de-perto.png");
}
