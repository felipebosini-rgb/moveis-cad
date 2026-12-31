//! Cena de fotometria: um piso fosco que o adaptador tem de medir certo.
//!
//! O piso é uma placa de 20 m, cor linear 0,5 cinza, rugosidade 1, vista de cima. Há duas
//! variantes: só sol (50.000 lux por canal, a 60 graus de altura, céu apagado) e só céu (céu de
//! cor de 1000 cd/m², sol apagado). Pelas contas do Realista, o centro do piso tem de sair perto de
//! 6.892 cd/m² no sol (50.000 · sen 60° · 0,5 / π) e 500 cd/m² no céu (o céu cobre o hemisfério).

use crate::cena::{
    Camera, CenaRender, Ceu, Saida, Sol, VERSAO_DA_CENA, para_gltf, para_gltf_direcao,
};
use crate::cozinha::Cozinha;
use crate::glb::{MaterialRender, PecaRender, TexturasDoMaterial};

/// Iluminância do sol, por canal, em lux (plano perpendicular).
pub const LUX_DO_SOL: f32 = 50_000.0;
/// Luminância do céu de cor, em cd/m².
pub const NITS_DO_CEU: f32 = 1000.0;
/// Altura do sol acima do horizonte, em graus.
pub const ALTURA_DO_SOL_GRAUS: f64 = 60.0;
/// Meio-lado do piso, em mm (20 m no total).
const MEIO_LADO_MM: f64 = 10_000.0;

/// A cena de fotometria: só sol (`com_sol`) ou só céu.
pub fn cena_de_fotometria(com_sol: bool, largura: u32, altura: u32, amostras: u32) -> Cozinha {
    let l = MEIO_LADO_MM;
    // Duas faces de cima, em sentido anti-horário visto de cima (+Z).
    let cantos = [[-l, -l, 0.0], [l, -l, 0.0], [l, l, 0.0], [-l, l, 0.0]];
    let p = |i: usize| para_gltf(cantos[i]);
    let triangulos = vec![[p(0), p(1), p(2)], [p(0), p(2), p(3)]];
    let piso = PecaRender {
        nome: "Piso fosco".into(),
        material: MaterialRender {
            nome: "piso_fosco".into(),
            cor_linear: [0.5, 0.5, 0.5, 1.0],
            rugosidade: 1.0,
            metalico: 0.0,
            texturas: TexturasDoMaterial::default(),
        },
        triangulos,
        uvs: Vec::new(),
    };

    // Câmera quase vertical, 5 m acima do centro, olhando o centro do piso.
    let olho = [0.0, -1000.0, 5000.0];
    let alvo = [0.0, 0.0, 0.0];
    let altura_do_sol = ALTURA_DO_SOL_GRAUS.to_radians();
    // Direção para o sol: horizontal cos(altura), vertical sen(altura), no eixo +Y do programa.
    let direcao_do_sol = [0.0, altura_do_sol.cos(), altura_do_sol.sin()];

    let (lux, nits) = if com_sol {
        ([LUX_DO_SOL; 3], [0.0; 3])
    } else {
        ([0.0; 3], [NITS_DO_CEU; 3])
    };
    let cena = CenaRender {
        versao: VERSAO_DA_CENA,
        modelo: "fotometria.glb".into(),
        saida: Saida {
            largura,
            altura,
            amostras,
            semente: 1,
        },
        camera: Camera {
            olho: para_gltf(olho),
            alvo: para_gltf(alvo),
            cima: [0.0, 1.0, 0.0],
            campo_de_visao_graus: 40.0,
            exposicao_ev: 13.0,
        },
        sol: Sol {
            direcao: para_gltf_direcao(direcao_do_sol),
            lux,
            tamanho_graus: 0.5,
        },
        ceu: Ceu::Cor { nits },
    };
    Cozinha {
        cena,
        pecas: vec![piso],
        arquivos: Vec::new(),
    }
}
