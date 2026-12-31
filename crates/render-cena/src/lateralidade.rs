//! Cena de prova de lateralidade: uma caixa vermelha à direita (+X) e uma azul à esquerda (-X)
//! de uma câmera que olha para +Y. Se o motor espelhar a imagem, o vermelho aparece à esquerda.
//! É a prova que pega erro de conversão de eixos entre o programa (Z para cima) e o glTF/Cycles.

use crate::cena::{
    Camera, CenaRender, Ceu, Saida, Sol, VERSAO_DA_CENA, para_gltf, para_gltf_direcao,
};
use crate::cozinha::Cozinha;
use crate::glb::{MaterialRender, PecaRender};

/// Os 12 triângulos de uma caixa `[min, max]` (mm, Z para cima), já em espaço glTF.
fn caixa(min: [f64; 3], max: [f64; 3]) -> Vec<[[f32; 3]; 3]> {
    let c = |x: usize, y: usize, z: usize| {
        para_gltf([
            [min[0], max[0]][x],
            [min[1], max[1]][y],
            [min[2], max[2]][z],
        ])
    };
    // Cada face com os cantos em sentido anti-horário visto de fora.
    let faces: [[(usize, usize, usize); 4]; 6] = [
        [(0, 0, 0), (0, 1, 0), (1, 1, 0), (1, 0, 0)], // baixo (-Z)
        [(0, 0, 1), (1, 0, 1), (1, 1, 1), (0, 1, 1)], // cima (+Z)
        [(0, 0, 0), (1, 0, 0), (1, 0, 1), (0, 0, 1)], // frente (-Y)
        [(0, 1, 0), (0, 1, 1), (1, 1, 1), (1, 1, 0)], // trás (+Y)
        [(0, 0, 0), (0, 0, 1), (0, 1, 1), (0, 1, 0)], // esquerda (-X)
        [(1, 0, 0), (1, 1, 0), (1, 1, 1), (1, 0, 1)], // direita (+X)
    ];
    let mut tris = Vec::new();
    for f in faces {
        let p: Vec<[f32; 3]> = f.iter().map(|&(x, y, z)| c(x, y, z)).collect();
        tris.push([p[0], p[1], p[2]]);
        tris.push([p[0], p[2], p[3]]);
    }
    tris
}

/// A cena de lateralidade: câmera em (0, -4000, 1000) olhando para +Y.
pub fn cena_de_lateralidade(largura: u32, altura: u32, amostras: u32) -> Cozinha {
    let material = |nome: &str, cor: [u8; 4]| MaterialRender::de_srgb(nome, cor, 0.6, 0.0);
    let pecas = vec![
        PecaRender {
            nome: "Vermelha (+X)".into(),
            material: material("vermelho", [220, 30, 30, 255]),
            triangulos: caixa([500.0, 0.0, 0.0], [1300.0, 600.0, 900.0]),
            uvs: Vec::new(),
        },
        PecaRender {
            nome: "Azul (-X)".into(),
            material: material("azul", [30, 30, 220, 255]),
            triangulos: caixa([-1300.0, 0.0, 0.0], [-500.0, 600.0, 900.0]),
            uvs: Vec::new(),
        },
        PecaRender {
            nome: "Piso".into(),
            material: material("piso", [200, 200, 200, 255]),
            triangulos: caixa([-4000.0, -1000.0, -30.0], [4000.0, 3000.0, 0.0]),
            uvs: Vec::new(),
        },
    ];
    let cena = CenaRender {
        versao: VERSAO_DA_CENA,
        modelo: "lateralidade.glb".into(),
        saida: Saida {
            largura,
            altura,
            amostras,
            semente: 1,
        },
        camera: Camera {
            olho: para_gltf([0.0, -4000.0, 1000.0]),
            alvo: para_gltf([0.0, 0.0, 450.0]),
            cima: [0.0, 1.0, 0.0],
            campo_de_visao_graus: 50.0,
            exposicao_ev: -1.5,
        },
        sol: Sol {
            // Sol alto, de trás da câmera.
            direcao: para_gltf_direcao([0.0, -0.4, 0.9165]),
            intensidade: 4.0,
            tamanho_graus: 0.8,
            cor: [1.0, 1.0, 1.0],
        },
        ceu: Ceu {
            tipo: "cor".into(),
            intensidade: 1.0,
            cor: [0.35, 0.35, 0.35],
        },
    };
    Cozinha { cena, pecas }
}

/// Cena de prova do céu: nenhuma geometria, sol sem luz direta (`intensidade` 0) a 8 graus de
/// altura e a câmera olhando **para o sol** (`para_o_sol = true`) ou para o lado oposto. O céu
/// tem de ficar mais claro na direção do sol; se o azimute do céu estiver girado ou espelhado
/// em relação à luz direcional, a conta inverte (foi um erro real da primeira versão).
pub fn cena_de_ceu(para_o_sol: bool) -> Cozinha {
    // Sol no azimute 135 graus do programa (Z para cima), 8 graus acima do horizonte.
    let elevacao = 8.0_f64.to_radians();
    let azimute = 135.0_f64.to_radians();
    let sol = [
        elevacao.cos() * azimute.cos(),
        elevacao.cos() * azimute.sin(),
        elevacao.sin(),
    ];
    let sinal = if para_o_sol { 1.0 } else { -1.0 };
    let alvo = [
        sinal * sol[0] * 1000.0,
        sinal * sol[1] * 1000.0,
        sol[2] * 1000.0,
    ];
    let cena = CenaRender {
        versao: VERSAO_DA_CENA,
        modelo: "ceu.glb".into(),
        saida: Saida {
            largura: 48,
            altura: 48,
            amostras: 8,
            semente: 1,
        },
        camera: Camera {
            olho: [0.0, 0.0, 0.0],
            alvo: para_gltf(alvo),
            cima: [0.0, 1.0, 0.0],
            campo_de_visao_graus: 60.0,
            exposicao_ev: 0.0,
        },
        sol: Sol {
            direcao: para_gltf_direcao(sol),
            intensidade: 0.0,
            tamanho_graus: 0.5,
            cor: [1.0, 1.0, 1.0],
        },
        ceu: Ceu {
            tipo: "nishita".into(),
            intensidade: 1.0,
            cor: [0.0, 0.0, 0.0],
        },
    };
    Cozinha {
        cena,
        pecas: Vec::new(),
    }
}
