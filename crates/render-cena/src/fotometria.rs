//! Cena de fotometria: um piso fosco que o adaptador tem de medir certo.
//!
//! O piso é uma placa de 20 m, cor linear 0,5 cinza, rugosidade 1, vista de cima. Há duas
//! variantes: só sol (50.000 lux por canal, a 60 graus de altura, céu apagado) e só céu (céu de
//! cor de 1000 cd/m², sol apagado). Pelas contas do Realista, o centro do piso tem de sair perto de
//! 6.892 cd/m² no sol (50.000 · sen 60° · 0,5 / π) e 500 cd/m² no céu (o céu cobre o hemisfério).

use vista3d::realista::Luz;

use crate::cena::{
    Camera, CenaRender, Ceu, LuzCena, ProjecaoDaCamera, Saida, Sol, VERSAO_DA_CENA, para_gltf,
    para_gltf_direcao,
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
            limpar_ruido: false,
            largura,
            altura,
            amostras,
            semente: 1,
        },
        camera: Camera {
            olho: para_gltf(olho),
            alvo: para_gltf(alvo),
            cima: [0.0, 1.0, 0.0],
            projecao: ProjecaoDaCamera::Perspectiva {
                campo_de_visao_graus: 40.0,
            },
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
        so_para_a_camera: false,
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
            limpar_ruido: false,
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
            projecao: ProjecaoDaCamera::Perspectiva {
                campo_de_visao_graus: 40.0,
            },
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

/// Lado da placa de vidro da prova de fotometria, em mm (600 x 600 x 6 mm).
const LADO_DA_PLACA_MM: f64 = 600.0;
/// Espessura da placa, em mm.
const ESPESSURA_DA_PLACA_MM: f64 = 6.0;
/// Altura da base da placa acima do piso, em mm.
const BASE_DA_PLACA_MM: f64 = 1000.0;
/// Cor sRGB da placa (liso: a cor do material; textura: a cor do PNG 4x4).
pub const COR_DA_PLACA_SRGB: [u8; 3] = [200, 120, 60];
/// Transmissão da placa.
pub const TRANSMISSAO_DA_PLACA: f32 = 0.8;
/// Nome do PNG da cor da placa na variante `textura` (fica ao lado do .glb).
pub const ARQUIVO_DA_COR_DA_PLACA: &str = "vidro_cor.png";

/// A prova do vidro: `liso` (a cor no material) ou `textura` (a cor num PNG 4x4 uniforme, com UV).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VarianteDoVidro {
    Liso,
    Textura,
}

impl VarianteDoVidro {
    /// O nome da variante, como na linha de comando.
    pub fn nome(self) -> &'static str {
        match self {
            VarianteDoVidro::Liso => "liso",
            VarianteDoVidro::Textura => "textura",
        }
    }

    /// A variante pelo nome da linha de comando (`liso` ou `textura`).
    pub fn de_nome(nome: &str) -> Option<Self> {
        [VarianteDoVidro::Liso, VarianteDoVidro::Textura]
            .into_iter()
            .find(|v| v.nome() == nome)
    }
}

/// A cena de fotometria do vidro: piso fosco, só o sol (50.000 lux a 60 graus, 0,5 grau), e uma placa
/// fechada de vidro de 600 x 600 x 6 mm, com a base a 1000 mm e o centro em x = y = 0. A câmera está
/// 6 m acima do centro, como na das luzes, com 640 x 360 e 64 amostras (ou o que vier na linha).
/// Devolve também o PNG da cor (só na variante `textura`).
pub fn cena_de_fotometria_vidro(
    variante: VarianteDoVidro,
    largura: u32,
    altura: u32,
    amostras: u32,
) -> Cozinha {
    let altura_do_sol = ALTURA_DO_SOL_GRAUS.to_radians();
    let direcao_do_sol = [0.0, altura_do_sol.cos(), altura_do_sol.sin()];
    let cena = CenaRender {
        versao: VERSAO_DA_CENA,
        modelo: format!("fotometria_vidro_{}.glb", variante.nome()),
        saida: Saida {
            limpar_ruido: false,
            largura,
            altura,
            amostras,
            semente: 1,
        },
        camera: Camera {
            olho: para_gltf([0.0, 0.0, 6000.0]),
            alvo: para_gltf([0.0, 0.0, 0.0]),
            cima: para_gltf_direcao([0.0, 1.0, 0.0]),
            projecao: ProjecaoDaCamera::Perspectiva {
                campo_de_visao_graus: 40.0,
            },
            exposicao_ev: 13.0,
        },
        sol: Sol {
            direcao: para_gltf_direcao(direcao_do_sol),
            lux: [LUX_DO_SOL; 3],
            tamanho_graus: 0.5,
        },
        ceu: Ceu::Cor { nits: [0.0; 3] },
        luzes: Vec::new(),
    };
    let (placa, arquivos) = match variante {
        VarianteDoVidro::Liso => (placa_de_vidro(None), Vec::new()),
        VarianteDoVidro::Textura => (
            placa_de_vidro(Some(ARQUIVO_DA_COR_DA_PLACA)),
            vec![(ARQUIVO_DA_COR_DA_PLACA.to_string(), png_da_cor_da_placa())],
        ),
    };
    Cozinha {
        cena,
        pecas: vec![piso_fosco(), placa],
        arquivos,
    }
}

/// O PNG 4 x 4 uniforme com a cor sRGB da placa.
fn png_da_cor_da_placa() -> Vec<u8> {
    use vista3d::exportacao::png::{FormatoPng, codificar_png};
    let dados: Vec<u8> = (0..16).flat_map(|_| COR_DA_PLACA_SRGB).collect();
    codificar_png(4, 4, &dados, FormatoPng::Rgb8Srgb, &[]).expect("PNG 4 x 4 sempre codifica")
}

/// A placa fechada: 12 triângulos, com a face de fora em cada um (conferido pela normal). Na
/// variante `liso` a cor vai no material; na `textura`, a cor vem do PNG, com UV, e o material
/// tem cor linear branca.
fn placa_de_vidro(textura: Option<&str>) -> PecaRender {
    let m = LADO_DA_PLACA_MM / 2.0;
    let z0 = BASE_DA_PLACA_MM;
    let z1 = BASE_DA_PLACA_MM + ESPESSURA_DA_PLACA_MM;
    // Oito cantos: (x, y, z) em mm, depois para glTF.
    let c = |x: f64, y: f64, z: f64| para_gltf([x, y, z]);
    let faces = [
        // Topo e base, e as quatro laterais (o nó de cada face em ordem).
        [c(-m, -m, z1), c(m, -m, z1), c(m, m, z1), c(-m, m, z1)],
        [c(-m, -m, z0), c(-m, m, z0), c(m, m, z0), c(m, -m, z0)],
        [c(m, -m, z0), c(m, m, z0), c(m, m, z1), c(m, -m, z1)],
        [c(-m, -m, z0), c(-m, -m, z1), c(-m, m, z1), c(-m, m, z0)],
        [c(-m, m, z0), c(-m, m, z1), c(m, m, z1), c(m, m, z0)],
        [c(-m, -m, z0), c(m, -m, z0), c(m, -m, z1), c(-m, -m, z1)],
    ];
    let centro = para_gltf([0.0, 0.0, (z0 + z1) / 2.0]);
    let mut triangulos = Vec::new();
    for [a, b, cc, d] in faces {
        for [p, q, r] in [[a, b, cc], [a, cc, d]] {
            // A normal aponta para fora da placa: se não aponta, troca dois vértices.
            let u = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
            let v = [r[0] - p[0], r[1] - p[1], r[2] - p[2]];
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let meio = [
                (p[0] + q[0] + r[0]) / 3.0,
                (p[1] + q[1] + r[1]) / 3.0,
                (p[2] + q[2] + r[2]) / 3.0,
            ];
            let para_fora = [
                meio[0] - centro[0],
                meio[1] - centro[1],
                meio[2] - centro[2],
            ];
            let produto: f32 = (0..3).map(|i| n[i] * para_fora[i]).sum();
            triangulos.push(if produto >= 0.0 { [p, q, r] } else { [p, r, q] });
        }
    }
    let uvs = vec![[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]; triangulos.len()];
    let material = match textura {
        None => {
            let mut m = MaterialRender::de_srgb(
                "vidro_fotometria",
                [
                    COR_DA_PLACA_SRGB[0],
                    COR_DA_PLACA_SRGB[1],
                    COR_DA_PLACA_SRGB[2],
                    255,
                ],
                0.0,
                0.0,
            );
            m.transmissao = TRANSMISSAO_DA_PLACA;
            m
        }
        Some(arquivo) => MaterialRender {
            emissao: [0.0; 3],
            intensidade_emissao: 0.0,
            transmissao: TRANSMISSAO_DA_PLACA,
            nome: "vidro_fotometria_textura".into(),
            cor_linear: [1.0, 1.0, 1.0, 1.0],
            rugosidade: 0.0,
            metalico: 0.0,
            texturas: TexturasDoMaterial {
                cor: Some(arquivo.to_string()),
                ..TexturasDoMaterial::default()
            },
        },
    };
    let uvs = if textura.is_some() { uvs } else { Vec::new() };
    PecaRender {
        sem_sombra: false,
        so_para_a_camera: false,
        nome: "Placa de vidro".into(),
        material,
        triangulos,
        uvs,
    }
}
