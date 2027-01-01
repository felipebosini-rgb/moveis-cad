//! Cena de prova das seis direções para a foto 360° (equirretangular): um cubo de 400 mm em cada
//! eixo, com o centro a 1000 mm do olho (em (0, 0, 0)). Cada cubo tem uma cor: +X vermelho, -X azul,
//! +Y verde, -Y amarelo, +Z magenta e -Z ciano. Se a imagem sair espelhada ou girada, uma cor sai
//! no lugar errado.
//!
//! São duas cenas: com o alvo em +Y e 300 mm abaixo do olho (`para_x = false`), ou com o alvo em
//! +X e 400 mm acima do olho (`para_x = true`). O alvo fica fora do horizonte de propósito: quem
//! nivela é o motor (e a foto 360° da exportação), não esta cena.

use crate::cena::{
    Camera, CenaRender, Ceu, ProjecaoDaCamera, Saida, Sol, VERSAO_DA_CENA, para_gltf,
    para_gltf_direcao,
};
use crate::cozinha::Cozinha;
use crate::glb::{MaterialRender, PecaRender};
use crate::lateralidade::{EV_LATERALIDADE, caixa};

/// Lado de cada cubo, em mm.
const LADO_DO_CUBO_MM: f64 = 400.0;
/// Distância do olho ao centro de cada cubo, em mm.
const DISTANCIA_DO_CUBO_MM: f64 = 1000.0;

/// A cena das seis direções, em foto 360° (`Equirretangular`), com a saída de `largura` por `altura`
/// pixels e `amostras` por pixel. O nome do `.glb` é `seis_direcoes_y.glb` (com `para_x = false`) ou
/// `seis_direcoes_x.glb` (com `para_x = true`).
pub fn cena_das_seis_direcoes(para_x: bool, largura: u32, altura: u32, amostras: u32) -> Cozinha {
    let d = DISTANCIA_DO_CUBO_MM;
    let cubos: [(&str, [f64; 3], [u8; 4]); 6] = [
        ("Vermelho (+X)", [d, 0.0, 0.0], [220, 30, 30, 255]),
        ("Azul (-X)", [-d, 0.0, 0.0], [30, 30, 220, 255]),
        ("Verde (+Y)", [0.0, d, 0.0], [30, 200, 30, 255]),
        ("Amarelo (-Y)", [0.0, -d, 0.0], [220, 220, 30, 255]),
        ("Magenta (+Z)", [0.0, 0.0, d], [220, 30, 220, 255]),
        ("Ciano (-Z)", [0.0, 0.0, -d], [30, 220, 220, 255]),
    ];
    let meio = LADO_DO_CUBO_MM / 2.0;
    let pecas = cubos
        .iter()
        .map(|(nome, centro, cor)| PecaRender {
            sem_sombra: false,
            so_para_a_camera: false,
            nome: (*nome).into(),
            material: MaterialRender::de_srgb(*nome, *cor, 1.0, 0.0),
            triangulos: caixa(
                [centro[0] - meio, centro[1] - meio, centro[2] - meio],
                [centro[0] + meio, centro[1] + meio, centro[2] + meio],
            ),
            uvs: Vec::new(),
        })
        .collect();
    let (modelo, alvo) = if para_x {
        ("seis_direcoes_x.glb", [1000.0, 0.0, 400.0])
    } else {
        ("seis_direcoes_y.glb", [0.0, 1000.0, -300.0])
    };
    let cena = CenaRender {
        versao: VERSAO_DA_CENA,
        modelo: modelo.into(),
        saida: Saida {
            limpar_ruido: true,
            largura,
            altura,
            amostras,
            semente: 1,
        },
        camera: Camera {
            olho: para_gltf([0.0, 0.0, 0.0]),
            alvo: para_gltf(alvo),
            cima: [0.0, 1.0, 0.0],
            projecao: ProjecaoDaCamera::Equirretangular,
            // O mesmo EV da cena de lateralidade.
            exposicao_ev: EV_LATERALIDADE,
        },
        // Sem luz direta (lux zero): o sol só marca a direção, como na cena de lateralidade.
        sol: Sol {
            direcao: para_gltf_direcao([0.0, -0.4, 0.9165]),
            lux: [0.0; 3],
            tamanho_graus: 0.8,
        },
        // Céu de cor: nits = cor (0,35) · intensidade (1) · 1000.
        ceu: Ceu::Cor {
            nits: [350.0, 350.0, 350.0],
        },
        luzes: Vec::new(),
    };
    Cozinha {
        cena,
        pecas,
        arquivos: Vec::new(),
    }
}
