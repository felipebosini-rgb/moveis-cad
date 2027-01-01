//! Cena de prova de lateralidade: uma caixa vermelha à direita (+X) e uma azul à esquerda (-X)
//! de uma câmera que olha para +Y. Se o motor espelhar a imagem, o vermelho aparece à esquerda.
//! É a prova que pega erro de conversão de eixos entre o programa (Z para cima) e o glTF/Cycles.

use crate::cena::{
    Camera, CenaRender, Ceu, ProjecaoDaCamera, Saida, Sol, VERSAO_DA_CENA, para_gltf,
    para_gltf_direcao,
};
use crate::cozinha::{Cozinha, realista_de_teste, sol_manual_de};
use crate::luz::luz_da_cena;

/// EV da cena de lateralidade: o brilho de antes (sol de intensidade 4 e cor 1, EV −1,5 antigo)
/// pela conta 9,70243 − (−1,5), com 9,70243 = log2(1000 / 1,2).
pub(crate) const EV_LATERALIDADE: f32 = 11.202_43;
use crate::glb::{MaterialRender, PecaRender};

/// Os 12 triângulos de uma caixa `[min, max]` (mm, Z para cima), já em espaço glTF.
pub(crate) fn caixa(min: [f64; 3], max: [f64; 3]) -> Vec<[[f32; 3]; 3]> {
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
            sem_sombra: false,
            so_para_a_camera: false,
            nome: "Vermelha (+X)".into(),
            material: material("vermelho", [220, 30, 30, 255]),
            triangulos: caixa([500.0, 0.0, 0.0], [1300.0, 600.0, 900.0]),
            uvs: Vec::new(),
        },
        PecaRender {
            sem_sombra: false,
            so_para_a_camera: false,
            nome: "Azul (-X)".into(),
            material: material("azul", [30, 30, 220, 255]),
            triangulos: caixa([-1300.0, 0.0, 0.0], [-500.0, 600.0, 900.0]),
            uvs: Vec::new(),
        },
        PecaRender {
            sem_sombra: false,
            so_para_a_camera: false,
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
            limpar_ruido: false,
            largura,
            altura,
            amostras,
            semente: 1,
        },
        camera: Camera {
            olho: para_gltf([0.0, -4000.0, 1000.0]),
            alvo: para_gltf([0.0, 0.0, 450.0]),
            cima: [0.0, 1.0, 0.0],
            projecao: ProjecaoDaCamera::Perspectiva {
                campo_de_visao_graus: 50.0,
            },
            // EV equivalente ao de antes (−1,5 com o sol de intensidade 4): 9,70243 − (−1,5).
            exposicao_ev: EV_LATERALIDADE,
        },
        sol: Sol {
            // Sol alto, de trás da câmera. Lux = intensidade (4) · cor (1) · 1000.
            direcao: para_gltf_direcao([0.0, -0.4, 0.9165]),
            lux: [4000.0, 4000.0, 4000.0],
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
    // Sol manual na direção de antes (sem luz direta: lux zero abaixo); céu procedural padrão.
    let mut opcoes = realista_de_teste();
    opcoes.sol.origem = sol_manual_de(sol);
    let luz = luz_da_cena(&opcoes);
    let cena = CenaRender {
        versao: VERSAO_DA_CENA,
        modelo: "ceu.glb".into(),
        saida: Saida {
            limpar_ruido: false,
            largura: 48,
            altura: 48,
            amostras: 8,
            semente: 1,
        },
        camera: Camera {
            olho: [0.0, 0.0, 0.0],
            alvo: para_gltf(alvo),
            cima: [0.0, 1.0, 0.0],
            projecao: ProjecaoDaCamera::Perspectiva {
                campo_de_visao_graus: 60.0,
            },
            exposicao_ev: opcoes.exposicao_ev,
        },
        // Sem luz direta: o sol só marca a direção; o céu é o da foto.
        sol: Sol {
            direcao: luz.sol.direcao,
            lux: [0.0; 3],
            tamanho_graus: 0.5,
        },
        ceu: luz.ceu,
        luzes: Vec::new(),
    };
    Cozinha {
        arquivos: luz.arquivos,
        cena,
        pecas: Vec::new(),
    }
}
