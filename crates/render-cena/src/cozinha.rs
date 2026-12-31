//! A cozinha de teste do render: o projeto de exemplo do editor (um balcão e um aéreo) mais
//! piso e duas paredes, com câmera e sol fixos. É a mesma cena em todas as provas do motor.

use std::collections::BTreeMap;

use std::sync::Arc;

use editor::Sessao;
use editor::exemplo::{projeto_de_exemplo, projeto_de_exemplo_com_obra};
use vista3d::{CameraVista, CenaVista, MalhaMundo, Projecao, V3};

use crate::cena::{
    Camera, CenaRender, Ceu, Saida, Sol, VERSAO_DA_CENA, para_gltf, para_gltf_direcao,
};
use crate::glb::{MaterialRender, PecaRender};
use crate::projeto::OpcoesDaFoto;

/// O que a cozinha de teste produz: o arquivo de cena e as peças do `.glb`.
pub struct Cozinha {
    pub cena: CenaRender,
    pub pecas: Vec<PecaRender>,
}

const COR_PISO: [u8; 4] = [150, 118, 86, 255];
const COR_PAREDE: [u8; 4] = [226, 222, 214, 255];

fn caixa_axial(min: V3, max: V3, cor: [u8; 4]) -> MalhaMundo {
    use modelo::Transformacao;
    MalhaMundo::caixa_orientada(
        &Transformacao::translacao(min[0], min[1], min[2]),
        max[0] - min[0],
        max[1] - min[1],
        max[2] - min[2],
        cor,
    )
}

/// Os triângulos de uma malha do mundo, em espaço glTF.
fn triangulos_gltf(m: &MalhaMundo, cor: [u8; 4]) -> Vec<[[f32; 3]; 3]> {
    m.triangulos
        .iter()
        .zip(&m.cores)
        .filter(|(_, c)| **c == cor)
        .map(|(t, _)| {
            [
                para_gltf(m.posicoes[t[0] as usize]),
                para_gltf(m.posicoes[t[1] as usize]),
                para_gltf(m.posicoes[t[2] as usize]),
            ]
        })
        .collect()
}

/// Peças de uma malha: uma por cor distinta (o `.glb` tem um material por peça).
fn pecas_da_malha(nome: &str, m: &MalhaMundo, rugosidade: f32) -> Vec<PecaRender> {
    let mut cores: Vec<[u8; 4]> = Vec::new();
    for c in &m.cores {
        if !cores.contains(c) {
            cores.push(*c);
        }
    }
    cores
        .into_iter()
        .map(|cor| PecaRender {
            nome: nome.to_string(),
            material: MaterialRender::de_srgb(
                format!("{nome} #{:02x}{:02x}{:02x}", cor[0], cor[1], cor[2]),
                cor,
                rugosidade,
                0.0,
            ),
            triangulos: triangulos_gltf(m, cor),
            uvs: Vec::new(),
        })
        .collect()
}

fn normalizar(v: V3) -> V3 {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] / n, v[1] / n, v[2] / n]
}

/// Sol da cozinha de teste: de fim de manhã, vindo da frente e da direita (alto), entrando pelo
/// lado aberto. Direção já no espaço glTF.
pub(crate) fn sol_de_teste() -> Sol {
    Sol {
        direcao: para_gltf_direcao(normalizar([0.45, 0.65, 0.62])),
        intensidade: 4.0,
        tamanho_graus: 0.8,
        cor: [1.0, 0.95, 0.86],
    }
}

/// Céu da cozinha de teste (céu físico do Cycles, com a intensidade padrão).
pub(crate) fn ceu_de_teste() -> Ceu {
    Ceu {
        tipo: "nishita".into(),
        intensidade: 1.0,
        cor: [0.5, 0.6, 0.8],
    }
}

/// A cozinha de teste, no tamanho de imagem pedido e com `amostras` por pixel.
pub fn cozinha_de_teste(largura: u32, altura: u32, amostras: u32) -> Cozinha {
    let projeto = projeto_de_exemplo();
    let cena_mundo = CenaVista::montar(&projeto, &BTreeMap::new());
    let caixa = cena_mundo.caixa();
    let (min, max) = (caixa.min, caixa.max);

    let mut pecas: Vec<PecaRender> = Vec::new();
    for o in &cena_mundo.objetos {
        // Rugosidade de um MDF melamínico: levemente fosco.
        pecas.extend(pecas_da_malha(&o.nome, &o.malha, 0.45));
    }

    // A ordem das chapas no projeto depende de ids aleatórios; ordenar por nome e posição
    // faz a mesma cozinha dar sempre o mesmo arquivo (e a mesma imagem, com a mesma semente).
    pecas.sort_by(|a, b| {
        let chave = |p: &PecaRender| p.triangulos.first().map(|t| t[0]).unwrap_or([0.0; 3]);
        a.nome.cmp(&b.nome).then_with(|| {
            chave(a)
                .iter()
                .zip(chave(b))
                .map(|(x, y)| x.total_cmp(&y))
                .find(|o| o.is_ne())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    });

    // Quarto aberto: piso, parede do fundo (atrás dos armários) e parede da esquerda.
    let folga = 1800.0;
    let (x0, x1) = (min[0] - folga, max[0] + folga);
    let (y0, y1) = (min[1] - 20.0, max[1] + 3200.0);
    let altura_parede = 2700.0;
    let piso = caixa_axial([x0, y0, -30.0], [x1, y1, 0.0], COR_PISO);
    let fundo = caixa_axial([x0, y0 - 100.0, -30.0], [x1, y0, altura_parede], COR_PAREDE);
    let lateral = caixa_axial(
        [x0 - 100.0, y0 - 100.0, -30.0],
        [x0, y1, altura_parede],
        COR_PAREDE,
    );
    pecas.extend(pecas_da_malha("Piso", &piso, 0.30));
    pecas.extend(pecas_da_malha("Parede do fundo", &fundo, 0.90));
    pecas.extend(pecas_da_malha("Parede lateral", &lateral, 0.90));

    // Câmera na altura dos olhos, de frente e um pouco de lado, olhando o meio dos armários.
    let centro = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0, 1000.0];
    let olho = [centro[0] + 1400.0, centro[1] + 3000.0, 1550.0];
    let camera = Camera {
        olho: para_gltf(olho),
        alvo: para_gltf(centro),
        cima: [0.0, 1.0, 0.0],
        campo_de_visao_graus: 50.0,
        exposicao_ev: -2.5,
    };
    let sol = sol_de_teste();
    let ceu = ceu_de_teste();
    let cena = CenaRender {
        versao: VERSAO_DA_CENA,
        modelo: "cozinha.glb".into(),
        saida: Saida {
            largura,
            altura,
            amostras,
            semente: 1,
        },
        camera,
        sol,
        ceu,
    };
    Cozinha { cena, pecas }
}

/// O projeto de exemplo do editor com obra (a cozinha aberta no programa), como a foto final a
/// vê: câmera de 60 graus, exposição −1 EV, o mesmo sol e céu da cozinha de teste. Devolve a cena
/// e as opções; o nome dos arquivos é `projeto`.
pub fn cena_do_projeto_de_exemplo(
    largura: u32,
    altura: u32,
    amostras: u32,
) -> (Arc<CenaVista>, OpcoesDaFoto) {
    let mut sessao = Sessao::com_projeto(projeto_de_exemplo_com_obra());
    let cena = sessao.cena();
    let opcoes = OpcoesDaFoto {
        nome: "projeto".into(),
        saida: Saida {
            largura,
            altura,
            amostras,
            semente: 1,
        },
        camera: CameraVista {
            olho: [3100.0, 2700.0, 1550.0],
            alvo: [900.0, 200.0, 1050.0],
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Perspectiva {
                campo_de_visao: 60.0,
            },
            // Plano próximo e distante: a exportação não os usa.
            perto: 1.0,
            longe: 100_000.0,
        },
        exposicao_ev: -1.0,
        sol: sol_de_teste(),
        ceu: ceu_de_teste(),
    };
    (cena, opcoes)
}
