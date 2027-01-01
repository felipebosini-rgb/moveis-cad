//! Prova de orientação das texturas, que o C2b vai renderizar: duas placas quadradas de 400 mm no
//! plano y = 0, de frente para −Y. Vista da câmera (em −Y olhando +Y, com Z para cima), a placa 1
//! fica à esquerda e a placa 2, à direita. A textura da placa 1 tem quadrantes coloridos (a imagem
//! não pode sair espelhada nem de cabeça para baixo); a da placa 2 tem um relevo, que mostra se a
//! normal está para o lado certo. A placa 3 (inclinada para refletir o sol na câmera) mostra o
//! mapa de rugosidade: metade esquerda lisa, metade direita fosca, metal.

use modelo::Id;
use vista3d::exportacao::png::{FormatoPng, codificar_png};
use vista3d::matematica::{cruz, escalar, normalizar, somar, subtrair};
use vista3d::realista::texturas::{ImagemDoCatalogo, MapaDeRugosidade, MapasFoto, TexturaCena};
use vista3d::{Aparencia, CameraVista, CenaVista, MalhaMundo, Projecao, ReferenciaObjeto, V3};

use std::sync::Arc;

use vista3d::realista::ceu::Ceu;
use vista3d::realista::hdr::ImagemHdr;
use vista3d::realista::opcoes::OpcoesRealista;

use crate::cena::Saida;
use crate::cozinha::sol_manual_de;
use crate::projeto::OpcoesDaFoto;

const LADO: u32 = 64;
const TAMANHO_DA_PLACA_MM: f64 = 400.0;

/// A cena de prova das texturas e as opções da foto (640x360, 64 amostras, semente 1).
pub fn cena_de_texturas() -> (CenaVista, OpcoesDaFoto) {
    let mut cena = CenaVista::vazia();
    cena.aparencias = vec![
        Aparencia {
            textura_cor: Some(0),
            ..Aparencia::opaca("Placa com foto", [255, 255, 255], 0.55, 0.0)
        },
        Aparencia {
            textura_cor: Some(1),
            ..Aparencia::opaca("Placa com relevo", [150, 150, 150], 0.55, 0.0)
        },
        Aparencia {
            textura_cor: Some(2),
            ..Aparencia::opaca("Placa metálica", [200, 120, 40], 1.0, 1.0)
        },
    ];
    let tamanho = [TAMANHO_DA_PLACA_MM as f32, TAMANHO_DA_PLACA_MM as f32];
    let relevo = ImagemDoCatalogo::nova(png_relevo());
    cena.texturas = vec![
        TexturaCena::foto(png_quadrantes(), tamanho),
        TexturaCena {
            mapas: MapasFoto {
                relevo: Some(relevo),
                rugosidade: None,
            },
            ..TexturaCena::foto(png_liso([150, 150, 150]), tamanho)
        },
        TexturaCena {
            mapas: MapasFoto {
                relevo: None,
                rugosidade: Some(MapaDeRugosidade {
                    imagem: ImagemDoCatalogo::nova(png_rugosidade()),
                }),
            },
            ..TexturaCena::foto(png_liso([200, 120, 40]), [300.0, 300.0])
        },
    ];
    for (nome, cx, aparencia) in [("Placa 1", -300.0, 1), ("Placa 2", 300.0, 2)] {
        cena.adicionar(
            ReferenciaObjeto::ModeloLivre { objeto: Id::novo() },
            nome.into(),
            placa(cx, aparencia),
        );
    }
    cena.adicionar(
        ReferenciaObjeto::ModeloLivre { objeto: Id::novo() },
        "Placa 3".into(),
        placa_inclinada(3),
    );

    let opcoes = OpcoesDaFoto {
        sem_sombra: Vec::new(),
        so_para_a_camera: Vec::new(),
        panorama: false,
        nome: "texturas".into(),
        saida: Saida {
            limpar_ruido: false,
            largura: 640,
            altura: 360,
            amostras: 64,
            semente: 1,
        },
        camera: CameraVista {
            olho: [0.0, -2000.0, 0.0],
            alvo: [0.0, 0.0, 0.0],
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Perspectiva {
                campo_de_visao: 40.0,
            },
            // Plano próximo e distante: a exportação não os usa.
            perto: 1.0,
            longe: 100_000.0,
        },
        realista: texturas_realista(),
    };
    (cena, opcoes)
}

/// Luz da prova: sol manual na direção de antes e céu de 300 cd/m² (0,3 · 1000 de antes), como um
/// HDR 8 x 4 com 300 / 5000 em cada pixel. EV 17,0, medido em 31/12/2026 pelo critério do C2c:
/// nenhum ponto medido (janela da placa) com canal acima de 245. Na grade de 0,25 EV, o maior canal
/// é 247,9 em 16,5 e 242,4 em 17,0 (o ponto mais claro é a placa metálica, à esquerda).
fn texturas_realista() -> OpcoesRealista {
    let mut opcoes = OpcoesRealista::default();
    opcoes.sol.origem = sol_manual_de(normalizar([0.5, -0.7, 0.5]));
    opcoes.ceu = Ceu::Hdr(Arc::new(ImagemHdr {
        largura: 8,
        altura: 4,
        pixels: vec![[0.06; 3]; 32],
    }));
    opcoes.exposicao_ev = 17.0;
    opcoes
}

/// Uma placa de 400 mm centrada em `(cx, 0)`, com duas faces (dois triângulos), de frente para −Y.
/// Cantos: BL, BR, TR, TL (vistos de −Y, com x para a direita e z para cima).
fn placa(cx: f64, aparencia: u32) -> MalhaMundo {
    let (x0, x1) = (
        cx - TAMANHO_DA_PLACA_MM / 2.0,
        cx + TAMANHO_DA_PLACA_MM / 2.0,
    );
    let (z0, z1) = (-TAMANHO_DA_PLACA_MM / 2.0, TAMANHO_DA_PLACA_MM / 2.0);
    let posicoes: Vec<V3> = vec![[x0, 0.0, z0], [x1, 0.0, z0], [x1, 0.0, z1], [x0, 0.0, z1]];
    // UV em mm: u = 0 na borda esquerda (x menor), v = 0 na borda de cima (z maior).
    let uv = |p: V3| [(p[0] - x0) as f32, (z1 - p[2]) as f32];
    let (a, b, c, d) = (posicoes[0], posicoes[1], posicoes[2], posicoes[3]);
    MalhaMundo {
        posicoes: posicoes.clone(),
        triangulos: vec![[0, 1, 2], [0, 2, 3]],
        cores: vec![[255, 255, 255, 255]; 2],
        aparencias: vec![aparencia; 2],
        uvs: vec![[uv(a), uv(b), uv(c)], [uv(a), uv(c), uv(d)]],
        ..Default::default()
    }
}

/// Direção do sol do programa (para o sol), antes da conversão para glTF.
const SOL_DO_PROGRAMA: V3 = [0.5, -0.7, 0.5];
/// Centro da placa 3 e olho da câmera da prova, em mm.
const CENTRO_DA_PLACA_3: V3 = [0.0, 0.0, -450.0];
const OLHO_DA_PROVA: V3 = [0.0, -2000.0, 0.0];
const TAMANHO_DA_PLACA_3_MM: f64 = 300.0;

/// A placa 3: 300 mm, centrada em (0, 0, −450) e inclinada para refletir o sol na câmera. A normal é
/// normalizar(s + v), com s a direção do sol e v a do centro da placa ao olho. u vai para +X
/// (u = normalizar(normal × −Z)) e v desce (v = u × normal). Cantos: alto-esquerda, alto-direita,
/// baixo-direita, baixo-esquerda. UV em mm: u = 0 à esquerda, v = 0 em cima.
fn placa_inclinada(aparencia: u32) -> MalhaMundo {
    let s = normalizar(SOL_DO_PROGRAMA);
    let v = normalizar(subtrair(OLHO_DA_PROVA, CENTRO_DA_PLACA_3));
    let normal = normalizar(somar(s, v));
    let u = normalizar(cruz(normal, [0.0, 0.0, -1.0]));
    let desce = cruz(u, normal);
    let meio = TAMANHO_DA_PLACA_3_MM / 2.0;
    let no_plano =
        |su: f64, sv: f64| somar(CENTRO_DA_PLACA_3, somar(escalar(u, su), escalar(desce, sv)));
    let cantos = [(-meio, -meio), (meio, -meio), (meio, meio), (-meio, meio)];
    let posicoes: Vec<V3> = cantos.iter().map(|&(su, sv)| no_plano(su, sv)).collect();
    let uv = |(su, sv): (f64, f64)| [(su + meio) as f32, (sv + meio) as f32];
    MalhaMundo {
        posicoes,
        triangulos: vec![[0, 1, 2], [0, 2, 3]],
        cores: vec![[255, 255, 255, 255]; 2],
        aparencias: vec![aparencia; 2],
        uvs: vec![
            [uv(cantos[0]), uv(cantos[1]), uv(cantos[2])],
            [uv(cantos[0]), uv(cantos[2]), uv(cantos[3])],
        ],
        ..Default::default()
    }
}

/// Mapa de rugosidade 64x64 da placa 3: metade esquerda 77 e metade direita 230 no canal R, que é
/// o que o exportador lê. G e B têm valores próprios, para que trocar o canal apareça.
fn png_rugosidade() -> Vec<u8> {
    let mut dados = Vec::with_capacity((LADO * LADO * 3) as usize);
    for _y in 0..LADO {
        for x in 0..LADO {
            let r = if x < LADO / 2 { 77 } else { 230 };
            dados.extend_from_slice(&[r, 40, 200]);
        }
    }
    codificar(&dados, FormatoPng::Rgb8Dados)
}

/// Quadrantes: cima-esquerda vermelho, cima-direita verde, baixo-esquerda azul, baixo-direita
/// amarelo (vistos na imagem).
fn png_quadrantes() -> Vec<u8> {
    let cores = [[200, 30, 30], [30, 160, 30], [30, 30, 200], [200, 180, 30]];
    let mut dados = Vec::with_capacity((LADO * LADO * 3) as usize);
    for y in 0..LADO {
        for x in 0..LADO {
            let q = usize::from(y >= LADO / 2) * 2 + usize::from(x >= LADO / 2);
            dados.extend_from_slice(&cores[q]);
        }
    }
    codificar(&dados, FormatoPng::Rgb8Srgb)
}

fn png_liso(cor: [u8; 3]) -> Vec<u8> {
    let dados: Vec<u8> = (0..LADO * LADO).flat_map(|_| cor).collect();
    codificar(&dados, FormatoPng::Rgb8Srgb)
}

/// Relevo: cima-esquerda inclinada 35 graus para a direita, cima-direita para a esquerda,
/// baixo-esquerda para o topo, baixo-direita para baixo. Byte = round((n·0,5 + 0,5)·255).
fn png_relevo() -> Vec<u8> {
    let inclina = 35.0f64.to_radians();
    let (s, c) = (inclina.sin(), inclina.cos());
    let normais = [[s, 0.0, c], [-s, 0.0, c], [0.0, s, c], [0.0, -s, c]];
    let byte = |v: f64| ((v * 0.5 + 0.5) * 255.0).round() as u8;
    let mut dados = Vec::with_capacity((LADO * LADO * 3) as usize);
    for y in 0..LADO {
        for x in 0..LADO {
            let q = usize::from(y >= LADO / 2) * 2 + usize::from(x >= LADO / 2);
            let n = normais[q];
            dados.extend_from_slice(&[byte(n[0]), byte(n[1]), byte(n[2])]);
        }
    }
    codificar(&dados, FormatoPng::Rgb8Dados)
}

fn codificar(dados: &[u8], formato: FormatoPng) -> Vec<u8> {
    codificar_png(LADO, LADO, dados, formato, &[]).expect("PNG de prova de 64 x 64 sempre codifica")
}
