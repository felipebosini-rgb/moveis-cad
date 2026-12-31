//! Cena de fotometria: um piso fosco que o adaptador tem de medir certo.
//!
//! O piso é uma placa de 20 m, cor linear 0,5 cinza, rugosidade 1, vista de cima. Há duas
//! variantes: só sol (50.000 lux por canal, a 60 graus de altura, céu apagado) e só céu (céu de
//! cor de 1000 cd/m², sol apagado). Pelas contas do Realista, o centro do piso tem de sair perto de
//! 6.892 cd/m² no sol (50.000 · sen 60° · 0,5 / π) e 500 cd/m² no céu (o céu cobre o hemisfério).

use vista3d::realista::Luz;

use crate::cena::{
    Camera, CenaRender, Ceu, LuzCena, Saida, Sol, VERSAO_DA_CENA, para_gltf, para_gltf_direcao,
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
    let piso = piso_fosco();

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
        luzes: Vec::new(),
    };
    Cozinha {
        cena,
        pecas: vec![piso],
        arquivos: Vec::new(),
    }
}

/// O piso fosco de 20 m: cor linear 0,5 cinza, rugosidade 1, vista de cima.
fn piso_fosco() -> PecaRender {
    let l = MEIO_LADO_MM;
    // Duas faces de cima, em sentido anti-horário visto de cima (+Z).
    let cantos = [[-l, -l, 0.0], [l, -l, 0.0], [l, l, 0.0], [-l, l, 0.0]];
    let p = |i: usize| para_gltf(cantos[i]);
    let triangulos = vec![[p(0), p(1), p(2)], [p(0), p(2), p(3)]];
    PecaRender {
        sem_sombra: false,
        nome: "Piso fosco".into(),
        material: MaterialRender {
            emissao: [0.0; 3],
            intensidade_emissao: 0.0,
            transmissao: 0.0,
            nome: "piso_fosco".into(),
            cor_linear: [0.5, 0.5, 0.5, 1.0],
            rugosidade: 1.0,
            metalico: 0.0,
            texturas: TexturasDoMaterial::default(),
        },
        triangulos,
        uvs: Vec::new(),
    }
}

/// Uma luz por imagem, para a prova de fotometria das luzes artificiais.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LuzDeProva {
    /// Pontual de 1000 lm, 2 m acima do piso.
    Pontual,
    /// Spot de 1000 lm, abertura 60°, suavidade 0,4, 2 m acima do piso, para baixo.
    Spot,
    /// Fita de 1 m com 1000 lm, 2 m acima do piso, emitindo para baixo.
    Fita,
}

impl LuzDeProva {
    /// O nome da prova (vira nome de arquivo e aparece no comando).
    pub fn nome(self) -> &'static str {
        match self {
            LuzDeProva::Pontual => "pontual",
            LuzDeProva::Spot => "spot",
            LuzDeProva::Fita => "fita",
        }
    }

    /// O nome da prova que o programa aceita; `None` se não for um deles.
    pub fn de_nome(nome: &str) -> Option<Self> {
        [LuzDeProva::Pontual, LuzDeProva::Spot, LuzDeProva::Fita]
            .into_iter()
            .find(|l| l.nome() == nome)
    }
}

/// A cena de fotometria das luzes: piso fosco, sol e céu apagados, e uma luz (`luz`) de cada vez.
///
/// A câmera está 6 m acima do centro do piso, olhando para baixo, com o campo de visão de 40 graus:
/// o centro do piso cai no centro da imagem, e um ponto a 1,1547 m do centro (o de 30 graus do spot)
/// cai a 95 pixels dele, em 640x360. Cor neutra, luminância 1 (as contas dão a luminância da luz).
pub fn cena_de_fotometria_luzes(
    luz: LuzDeProva,
    largura: u32,
    altura: u32,
    amostras: u32,
) -> Cozinha {
    let luzes = vec![match luz {
        LuzDeProva::Pontual => LuzCena::Pontual {
            posicao: [0.0, 2.0, 0.0],
            lumens: 1000.0,
            cor: [1.0; 3],
        },
        LuzDeProva::Spot => {
            // As contas do próprio programa (intensidade e cones), não números copiados.
            let l = Luz::spot(
                [0.0, 0.0, 2000.0],
                [0.0, 0.0, -1.0],
                60.0,
                0.4,
                1000.0,
                4000.0,
            );
            let (cos_interno, cos_corte) = l.cossenos_do_cone();
            LuzCena::Spot {
                posicao: [0.0, 2.0, 0.0],
                direcao: [0.0, -1.0, 0.0],
                candelas: l.intensidade_cd() as f32,
                cos_interno: cos_interno as f32,
                cos_corte: cos_corte as f32,
                cor: [1.0; 3],
            }
        }
        LuzDeProva::Fita => LuzCena::Fita {
            inicio: [-0.5, 2.0, 0.0],
            fim: [0.5, 2.0, 0.0],
            emissao: [0.0, -1.0, 0.0],
            lumens: 1000.0,
            cor: [1.0; 3],
        },
    }];
    let cena = CenaRender {
        versao: VERSAO_DA_CENA,
        modelo: format!("fotometria_luz_{}.glb", luz.nome()),
        saida: Saida {
            largura,
            altura,
            amostras,
            semente: 1,
        },
        camera: Camera {
            olho: para_gltf([0.0, 0.0, 6000.0]),
            alvo: para_gltf([0.0, 0.0, 0.0]),
            // Para cima do programa (+Y) é −Z do glTF: a imagem não fica de cabeça para baixo.
            cima: para_gltf_direcao([0.0, 1.0, 0.0]),
            campo_de_visao_graus: 40.0,
            exposicao_ev: 13.0,
        },
        sol: Sol {
            direcao: [0.0, 1.0, 0.0],
            lux: [0.0; 3],
            tamanho_graus: 0.5,
        },
        ceu: Ceu::Cor { nits: [0.0; 3] },
        luzes,
    };
    Cozinha {
        cena,
        pecas: vec![piso_fosco()],
        arquivos: Vec::new(),
    }
}
