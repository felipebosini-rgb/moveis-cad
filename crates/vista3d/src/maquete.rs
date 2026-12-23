//! O estilo Maquete (especificação `docs/especificacoes/2026-12-04-estilo-maquete.md`):
//! cor lisa por face, tons em degraus por lado, traço escuro e silhueta.
//!
//! Este módulo guarda só **dados e regras puras** (testáveis sem GPU): as paletas das três
//! variantes, os degraus de tom e o agrupamento de objetos para a silhueta. O desenho em si
//! está em `gpu.rs` e `shader.wgsl`.

use std::collections::HashMap;

use crate::cena::{CenaVista, ReferenciaObjeto};

/// Qual das três paletas do modo Maquete.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum VarianteMaquete {
    /// Cor do material, com os tons por lado.
    #[default]
    Colorida,
    /// Maquete de papel: todas as faces brancas, com os tons por lado.
    Branca,
    /// Faces cor de papel, sem tons, com traço mais grosso.
    Esboco,
}

impl VarianteMaquete {
    pub const TODAS: [VarianteMaquete; 3] = [
        VarianteMaquete::Colorida,
        VarianteMaquete::Branca,
        VarianteMaquete::Esboco,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            VarianteMaquete::Colorida => "Colorida",
            VarianteMaquete::Branca => "Branca",
            VarianteMaquete::Esboco => "Esboço",
        }
    }

    /// As cores e espessuras da variante.
    pub fn paleta(self) -> PaletaMaquete {
        match self {
            VarianteMaquete::Colorida => PaletaMaquete {
                cor_unica: None,
                tons: TONS,
                traco: None,
                silhueta: COR_SILHUETA,
                raio_dentro: RAIO_SILHUETA_DENTRO,
                raio_fora: RAIO_SILHUETA_FORA,
            },
            VarianteMaquete::Branca => PaletaMaquete {
                cor_unica: Some([255, 255, 255]),
                tons: TONS,
                traco: Some([0xa8, 0xa8, 0xa2]),
                silhueta: [0x8f, 0x8f, 0x8a],
                raio_dentro: RAIO_SILHUETA_DENTRO,
                raio_fora: RAIO_SILHUETA_FORA,
            },
            VarianteMaquete::Esboco => PaletaMaquete {
                cor_unica: Some([0xff, 0xfd, 0xf8]),
                tons: [1.0; 4],
                traco: Some([0x1d, 0x2a, 0x2d]),
                silhueta: [0x1d, 0x2a, 0x2d],
                raio_dentro: RAIO_SILHUETA_ESBOCO_DENTRO,
                raio_fora: RAIO_SILHUETA_ESBOCO_FORA,
            },
        }
    }
}

/// Fatores de tom, na ordem: mais iluminada, meio, contra a luz, por baixo.
pub const TONS: [f32; 4] = [1.00, 0.94, 0.88, 0.84];
/// Direção PARA a luz do modo Maquete (não precisa estar normalizada), presa à cena. É uma luz
/// própria do Maquete: os outros modos usam a deles. Decisão do Felipe
/// (4/12/2026): com ela a frente fica no degrau 1,00, o topo no 0,94, os lados no 0,88 e a
/// face por baixo no 0,84, como na tabela "Cores de referência" da especificação. Para
/// trocar a luz, basta mudar esta constante; os limites abaixo continuam valendo.
pub const LUZ_MAQUETE: [f64; 3] = [-0.15, -0.85, 0.50];
/// A face é "mais iluminada" quando a componente difusa é ao menos isto.
pub const LIMITE_ILUMINADA: f32 = 0.55;
/// Abaixo disto a face está contra a luz.
pub const LIMITE_CONTRA_A_LUZ: f32 = 0.20;
/// Uma face com `n.z` abaixo disto é "por baixo" (vence as outras faixas).
pub const LIMITE_POR_BAIXO: f32 = -0.5;
/// O traço da aresta é a cor da face escurecida para este fator.
pub const FATOR_DO_TRACO: f32 = 0.55;
/// Cor da silhueta na variante Colorida (`#4a443b`).
pub const COR_SILHUETA: [u8; 3] = [0x4a, 0x44, 0x3b];
/// Raio da silhueta, em pixels numa tela de 1080 linhas, do lado do objeto: 1 px.
pub const RAIO_SILHUETA_DENTRO: f32 = 1.0;
/// Idem, do lado do fundo: 1 px, o que dá 2 px de traço.
pub const RAIO_SILHUETA_FORA: f32 = 1.0;
/// No Esboço a silhueta é mais grossa (2,5 px na especificação): 2 px do lado do objeto e
/// 1 px do lado do fundo, 3 px no total. O raio é assimétrico porque um raio único de 1,5 só
/// acrescentaria as diagonais (a distância 2 não entra), e o traço sairia com 2 px.
pub const RAIO_SILHUETA_ESBOCO_DENTRO: f32 = 2.0;
/// Idem, do lado do fundo.
pub const RAIO_SILHUETA_ESBOCO_FORA: f32 = 1.0;
/// Fundo do modo Maquete no modelador (creme da paleta Petróleo e creme).
pub const FUNDO_MAQUETE: [u8; 3] = [0xf7, 0xf2, 0xe9];
/// Fundo das miniaturas, para o móvel branco destacar.
pub const FUNDO_MINIATURA: [u8; 3] = [0xe2, 0xda, 0xcb];

/// As cores e espessuras de uma variante.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaletaMaquete {
    /// Cor de todas as faces (Branca, Esboço); `None` usa a cor do material.
    pub cor_unica: Option<[u8; 3]>,
    /// Fatores dos quatro degraus ([`TONS`], ou tudo 1,0 no Esboço).
    pub tons: [f32; 4],
    /// Cor fixa do traço; `None` = a cor da face escurecida para [`FATOR_DO_TRACO`].
    pub traco: Option<[u8; 3]>,
    pub silhueta: [u8; 3],
    /// Raio da silhueta em pixels (a 1080 linhas), do lado do objeto.
    pub raio_dentro: f32,
    /// Raio da silhueta em pixels (a 1080 linhas), do lado do fundo.
    pub raio_fora: f32,
}

/// O fator de tom de uma face, dada a normal já voltada para a câmera (`nz` = componente Z)
/// e a componente difusa (`n · luz`, não negativa). É a mesma regra do shader (`fs_cor`).
pub fn indice_do_tom(difusa: f32, nz: f32) -> usize {
    if nz < LIMITE_POR_BAIXO {
        3
    } else if difusa >= LIMITE_ILUMINADA {
        0
    } else if difusa >= LIMITE_CONTRA_A_LUZ {
        1
    } else {
        2
    }
}

/// Um número de grupo (não zero) por objeto da cena: as chapas de um mesmo móvel formam um
/// grupo só; cada decoração é um grupo. A silhueta é desenhada onde o grupo muda, para só o
/// contorno **de fora** do móvel ser grosso (a divisão entre portas e gavetas do mesmo móvel
/// fica com o traço fino da aresta). A posição `i` é o grupo do objeto de id `i`; a posição 0
/// (o fundo) é 0.
pub fn grupos_da_cena(cena: &CenaVista) -> Vec<u32> {
    let mut grupos = vec![0u32; cena.objetos.len() + 1];
    let mut por_movel = HashMap::new();
    let mut proximo = 1u32;
    for o in &cena.objetos {
        grupos[o.id as usize] = match o.referencia {
            ReferenciaObjeto::Chapa { movel, .. }
            | ReferenciaObjeto::Ferragem { movel, .. }
            | ReferenciaObjeto::FerragemDesenhada { movel, .. }
            | ReferenciaObjeto::Bancada { movel } => *por_movel.entry(movel).or_insert_with(|| {
                proximo += 1;
                proximo - 1
            }),
            ReferenciaObjeto::Decoracao { .. }
            | ReferenciaObjeto::ModeloLivre { .. }
            | ReferenciaObjeto::Parede { .. }
            | ReferenciaObjeto::Abertura { .. }
            | ReferenciaObjeto::Pilar { .. }
            | ReferenciaObjeto::Viga { .. }
            | ReferenciaObjeto::Laje { .. }
            | ReferenciaObjeto::Cobertura { .. }
            | ReferenciaObjeto::Piso { .. }
            | ReferenciaObjeto::Forro { .. }
            | ReferenciaObjeto::Ponto { .. }
            | ReferenciaObjeto::Escada { .. } => {
                proximo += 1;
                proximo - 1
            }
        };
    }
    grupos
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cena::MalhaMundo;
    use modelo::{Id, Transformacao};

    #[test]
    fn degraus_de_tom_seguem_a_tabela_da_especificacao() {
        assert_eq!(indice_do_tom(0.80, 0.9), 0);
        assert_eq!(indice_do_tom(0.55, 0.0), 0);
        assert_eq!(indice_do_tom(0.54, 0.0), 1);
        assert_eq!(indice_do_tom(0.20, 0.0), 1);
        assert_eq!(indice_do_tom(0.19, 0.0), 2);
        assert_eq!(indice_do_tom(0.0, 0.0), 2);
        // Por baixo vence as outras faixas.
        assert_eq!(indice_do_tom(0.90, -0.6), 3);
        assert_eq!(indice_do_tom(0.0, -0.5), 2);
    }

    #[test]
    fn o_shader_nao_tem_limites_de_tom_escritos_a_mao() {
        // Os limites e a luz do Maquete vêm do uniforme (`Globais`), preenchido a partir das
        // constantes deste módulo: nada de 0.55, 0.20 ou -0.5 no ramo Maquete de `fs_cor`.
        let shader = include_str!("shader.wgsl");
        let inicio = shader.find("fn fs_cor").expect("fs_cor");
        let fim = shader[inicio..]
            .find("let ceu")
            .expect("fim do ramo Maquete")
            + inicio;
        let ramo = &shader[inicio..fim];
        for literal in ["0.55", "0.20", "-0.5"] {
            assert!(!ramo.contains(literal), "limite à mão no shader: {literal}");
        }
        assert!(ramo.contains("g.limites.x"));
        assert!(ramo.contains("g.limites.y"));
        assert!(ramo.contains("g.limites.z"));
        assert!(ramo.contains("g.luz_maquete"));
    }

    #[test]
    fn a_luz_do_maquete_da_os_degraus_da_tabela_de_referencia() {
        let l = LUZ_MAQUETE;
        let n = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
        let difusa = |normal: [f64; 3]| {
            ((normal[0] * l[0] + normal[1] * l[1] + normal[2] * l[2]) / n).max(0.0) as f32
        };
        // Frente (-Y), topo (+Z), lados (-X e +X), fundo (+Y) e por baixo (-Z).
        assert_eq!(indice_do_tom(difusa([0.0, -1.0, 0.0]), 0.0), 0);
        assert_eq!(indice_do_tom(difusa([0.0, 0.0, 1.0]), 1.0), 1);
        assert_eq!(indice_do_tom(difusa([-1.0, 0.0, 0.0]), 0.0), 2);
        assert_eq!(indice_do_tom(difusa([1.0, 0.0, 0.0]), 0.0), 2);
        assert_eq!(indice_do_tom(difusa([0.0, 1.0, 0.0]), 0.0), 2);
        assert_eq!(indice_do_tom(difusa([0.0, 0.0, -1.0]), -1.0), 3);
    }

    #[test]
    fn as_tres_variantes_tem_paletas_distintas() {
        let c = VarianteMaquete::Colorida.paleta();
        let b = VarianteMaquete::Branca.paleta();
        let e = VarianteMaquete::Esboco.paleta();
        assert!(c.cor_unica.is_none() && c.traco.is_none());
        assert_eq!(b.cor_unica, Some([255, 255, 255]));
        assert_eq!(b.traco, Some([0xa8, 0xa8, 0xa2]));
        assert_eq!(e.tons, [1.0; 4]);
        assert!(e.raio_dentro + e.raio_fora > c.raio_dentro + c.raio_fora);
    }

    #[test]
    fn grupos_juntam_as_chapas_do_mesmo_movel() {
        let mut cena = CenaVista::vazia();
        let m1 = Id::novo();
        let m2 = Id::novo();
        let caixa =
            || MalhaMundo::caixa_orientada(&Transformacao::identidade(), 1.0, 1.0, 1.0, [0; 4]);
        for movel in [m1, m1, m2] {
            cena.adicionar(
                ReferenciaObjeto::Chapa {
                    chapa: Id::novo(),
                    movel,
                },
                "c".into(),
                caixa(),
            );
        }
        cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "d".into(),
            caixa(),
        );
        let g = grupos_da_cena(&cena);
        assert_eq!(g.len(), 5);
        assert_eq!(g[0], 0);
        assert_eq!(g[1], g[2]);
        assert_ne!(g[1], g[3]);
        assert_ne!(g[3], g[4]);
        assert!(g[1..].iter().all(|x| *x != 0));
    }
}
