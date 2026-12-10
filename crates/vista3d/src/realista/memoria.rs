//! Memória de GPU do modo Realista: a conta, sem GPU.
//!
//! [`memoria_estimada`] soma o que o [`super::render::RenderRealista`] cria (texturas e buffers),
//! com as mesmas fórmulas. Um teste de GPU compara cada grupo com o que o alocador da GPU
//! (`Device::generate_allocator_report`, só no Vulkan) de fato reservou para cada recurso, pelo
//! rótulo: o alocado é o estimado mais o preenchimento do driver (no lavapipe, de 0 a 3 % nos
//! alvos grandes). É a **memória dos recursos**; o buffer de vértices é do `Renderizador` e fica
//! de fora (ver [`BYTES_VERTICE_DO_RENDERIZADOR`]).

use super::ceu::Ceu;
use super::hdr::{dimensoes_reduzidas, fator_de_reducao};
use super::ibl::LADO_TABELA_BRDF;
use super::materiais::dimensoes_da_textura;
use super::opcoes::OpcoesRealista;

/// Bytes por texel: `Rgba16Float`.
pub const BYTES_RGBA16F: u64 = 8;
/// Bytes por texel: `Rgba32Float`.
pub const BYTES_RGBA32F: u64 = 16;
/// Bytes por texel: `Depth32Float`.
pub const BYTES_PROFUNDIDADE: u64 = 4;
/// Bytes por texel: `R16Float`.
pub const BYTES_R16F: u64 = 2;
/// Bytes por texel: `Rg16Float`.
pub const BYTES_RG16F: u64 = 4;
/// Bytes por vértice que o Realista cria: o índice de aparência (`u32`) e o UV em mm (2 `f32`),
/// num buffer só dele. Os 32 bytes de posição, normal e cor (`BYTES_VERTICE_DO_RENDERIZADOR`) ficam no buffer de vértices do
/// [`Renderizador`](crate::Renderizador), que existe em todos os modos e o Realista só lê.
pub const BYTES_POR_VERTICE: u64 = 12;
/// Bytes por índice (`u32`) das listas de triângulos opacos e de vidro.
pub const BYTES_POR_INDICE: u64 = 4;
/// Bytes por vértice do buffer do `Renderizador` (compartilhado, **não** contado em
/// [`MemoriaRealista`]): some `triângulos × 3 × 32` ao orçamento de uma cena grande.
pub const BYTES_VERTICE_DO_RENDERIZADOR: u64 = 32;
/// Camadas mínimas da textura de sombra, qualquer que seja o número de cascatas. Com uma só camada
/// o wgpu cria, no backend GL/WebGL, uma textura 2D simples, e a vista em array (`D2Array`) do
/// shader deixaria de casar; com duas camadas a textura é sempre um array.
pub const CAMADAS_MINIMAS_DE_SOMBRA: u32 = 2;
/// Bytes da tabela de materiais de uma textura de 1024 x 1 `Rgba32Float`, usada quando não há cena.
pub const BYTES_MATERIAIS_VAZIOS: u64 = 1024 * BYTES_RGBA32F;

/// Camadas da textura de sombra para `cascatas` cascatas.
pub fn camadas_de_sombra(cascatas: u32) -> u32 {
    cascatas.max(CAMADAS_MINIMAS_DE_SOMBRA)
}
/// Largura da equirretangular do céu procedural.
pub const EQUIRRET_PROCEDURAL: (u32, u32) = (512, 256);
/// Maior lado (largura ou altura) da equirretangular de um HDR: 2048, o limite de textura mais
/// restritivo (o dos testes e, no navegador, o do WebGL2).
pub const EQUIRRET_LADO_MAXIMO: u32 = 2048;

/// Bytes de uma textura 2D com `camadas` e `niveis` de mip.
pub fn bytes_de_textura(
    largura: u32,
    altura: u32,
    camadas: u32,
    niveis: u32,
    bytes_por_texel: u64,
) -> u64 {
    (0..niveis.max(1))
        .map(|n| {
            u64::from((largura >> n).max(1)) * u64::from((altura >> n).max(1)) * u64::from(camadas)
        })
        .sum::<u64>()
        * bytes_por_texel
}

/// Quantos níveis tem a cubemap do céu para um lado dado: do lado até 2 × 2.
pub fn niveis_do_cubo(resolucao: u32) -> u32 {
    resolucao.max(2).ilog2().max(1)
}

/// Dimensões da equirretangular de fundo para um céu.
pub fn dimensoes_da_equirretangular(ceu: &Ceu) -> (u32, u32) {
    // A mesma conta de `ImagemHdr::reduzida_para`: pelo MAIOR lado.
    let hdr = |l: usize, a: usize| {
        let fator = fator_de_reducao(l, a, EQUIRRET_LADO_MAXIMO as usize);
        let (rl, ra) = dimensoes_reduzidas(l, a, fator);
        (rl as u32, ra as u32)
    };
    match ceu {
        Ceu::Procedural { .. } => EQUIRRET_PROCEDURAL,
        Ceu::HdrEmbutido => {
            let h = super::ceu::hdr_embutido();
            hdr(h.largura, h.altura)
        }
        Ceu::Hdr(h) => hdr(h.largura, h.altura),
    }
}

/// Memória de GPU do Realista, por grupo, em bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoriaRealista {
    /// HDR, acúmulo, profundidade e as duas texturas do GTAO.
    pub alvos: u64,
    /// Mapas de sombra das cascatas.
    pub sombra: u64,
    /// Cubemap pré-filtrada e equirretangular do céu.
    pub ceu: u64,
    /// Tabela BRDF.
    pub tabela_brdf: u64,
    /// Tabela de materiais (mais a tabela vazia de 16 KiB, criada uma vez).
    pub materiais: u64,
    /// Aparência e UV por vértice (o buffer de vértices em si é do `Renderizador`).
    pub geometria: u64,
    /// Arrays de textura dos materiais (cor + normais, com mipmaps).
    pub texturas: u64,
    /// Conjuntos de textura que saíram de uso e ficam guardados na GPU para voltar sem gerar de
    /// novo (só depois de trocar de qualidade ou de cena; a estimativa não os conta).
    pub texturas_guardadas: u64,
    /// Uniformes (globais e matrizes das cascatas e dos spots).
    pub uniformes: u64,
    /// Luzes: tabela, grade de regiões, lista e mapas de sombra dos spots.
    pub luzes: u64,
    /// Espelhos planares: o reflexo (2 camadas HDR) e a profundidade da passada, só com espelho
    /// visível, mais a camada vazia de 1 texel.
    pub espelhos: u64,
    /// Luz indireta: a BVH, as fontes e o acumulador na GPU, os caches da composição e o G-buffer
    /// (zero com a opção desligada).
    pub indireta: u64,
}

impl MemoriaRealista {
    pub fn total(&self) -> u64 {
        self.alvos
            + self.sombra
            + self.ceu
            + self.tabela_brdf
            + self.materiais
            + self.geometria
            + self.texturas
            + self.texturas_guardadas
            + self.uniformes
            + self.luzes
            + self.espelhos
            + self.indireta
    }

    pub fn total_mib(&self) -> f64 {
        self.total() as f64 / (1024.0 * 1024.0)
    }
}

/// Bytes dos alvos de tela de `largura × altura`.
pub fn bytes_dos_alvos(largura: u32, altura: u32) -> u64 {
    bytes_dos_alvos_com(largura, altura, BYTES_RGBA16F, BYTES_R16F)
}

/// Como [`bytes_dos_alvos`], com os bytes por texel dos alvos de cor (dois: HDR e acumulado) e de
/// oclusão (dois). O modo de compatibilidade sem ponto flutuante usa 4 e 1.
pub fn bytes_dos_alvos_com(largura: u32, altura: u32, bytes_cor: u64, bytes_ao: u64) -> u64 {
    let px = u64::from(largura.max(1)) * u64::from(altura.max(1));
    px * (2 * bytes_cor + BYTES_PROFUNDIDADE + 2 * bytes_ao)
}

/// Bytes dos uniformes (o struct de globais e 8 matrizes alinhadas em 256: 4 cascatas do sol e 4
/// spots com sombra).
pub const BYTES_UNIFORMES: u64 = 3 * 1168 + 8 * 256;
/// Camadas do reflexo dos espelhos planares: sempre 2 (uma textura em array precisa de ao menos 2
/// camadas no GL; ver [`CAMADAS_MINIMAS_DE_SOMBRA`]) e é o máximo de espelhos por quadro.
pub const CAMADAS_DE_ESPELHO: u32 = 2;
/// Bytes da camada vazia (2 camadas de 1 x 1 `Rgba16Float`), criada uma vez.
pub const BYTES_ESPELHO_VAZIO: u64 = 2 * BYTES_RGBA16F;

/// A memória de GPU que o modo Realista usa para um quadro `largura × altura`, com as `opcoes`,
/// `triangulos` triângulos na cena e `aparencias` aparências. É função pura: serve para o
/// programa avisar antes de alocar e para a bancada imprimir.
pub fn memoria_estimada(
    largura: u32,
    altura: u32,
    opcoes: &OpcoesRealista,
    triangulos: usize,
    aparencias: usize,
) -> MemoriaRealista {
    memoria_estimada_com_texturas(largura, altura, opcoes, triangulos, aparencias, (0, 0))
}

/// O que a cena traz e muda a conta de memória.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConteudoDaCena {
    pub triangulos: usize,
    pub aparencias: usize,
    /// `(camadas de cor, camadas de normal)` das texturas (têm normal as geradas e as fotos com
    /// relevo ligado).
    pub texturas: (u32, u32),
    /// A cena tem espelhos planos: se a qualidade pede reflexo planar, os alvos do reflexo são
    /// contados (como se um espelho estivesse visível).
    pub com_espelho: bool,
    /// Triângulos de vidro: com vidro, o Realista guarda índices (4 bytes) de todos os triângulos.
    pub triangulos_de_vidro: usize,
    /// Bytes de GPU que a luz indireta **da vista** segura enquanto este quadro (ou esta
    /// exportação) é desenhado: a exportação é outro `Renderizador` na mesma placa, e a BVH, o
    /// acumulador, os caches e o G-buffer da vista continuam alocados (116 MiB a 1080p, mais a
    /// BVH). É `MemoriaRealista::indireta` da vista (`Renderizador::memoria_realista`); a própria
    /// exportação não usa a luz indireta, então este é o único jeito de ela entrar na conta (M5).
    pub indireta_da_vista: u64,
}

/// Como [`memoria_estimada`], com `texturas = (camadas de cor, camadas de normal)` (texturas
/// diferentes na cena; têm normal as geradas e as fotos com relevo ligado). O lado das texturas é o da qualidade, reduzido
/// até caber no orçamento (`escolher_lado`).
pub fn memoria_estimada_com_texturas(
    largura: u32,
    altura: u32,
    opcoes: &OpcoesRealista,
    triangulos: usize,
    aparencias: usize,
    texturas: (u32, u32),
) -> MemoriaRealista {
    memoria_estimada_completa(
        largura,
        altura,
        opcoes,
        &ConteudoDaCena {
            triangulos,
            aparencias,
            texturas,
            com_espelho: false,
            triangulos_de_vidro: 0,
            indireta_da_vista: 0,
        },
    )
}

/// A estimativa completa, para uma cena descrita por [`ConteudoDaCena`].
pub fn memoria_estimada_completa(
    largura: u32,
    altura: u32,
    opcoes: &OpcoesRealista,
    cena: &ConteudoDaCena,
) -> MemoriaRealista {
    let ConteudoDaCena {
        triangulos,
        aparencias,
        texturas,
        com_espelho,
        triangulos_de_vidro,
        indireta_da_vista,
    } = *cena;
    let q = opcoes.qualidade.validada(2048);
    let (eq_l, eq_a) = dimensoes_da_equirretangular(&opcoes.ceu);
    let niveis = niveis_do_cubo(q.resolucao_ceu);
    let (ml, ma) = dimensoes_da_textura(aparencias);
    MemoriaRealista {
        alvos: bytes_dos_alvos(largura, altura),
        sombra: bytes_de_textura(
            q.tamanho_sombra,
            q.tamanho_sombra,
            camadas_de_sombra(q.cascatas),
            1,
            BYTES_PROFUNDIDADE,
        ),
        ceu: bytes_de_textura(q.resolucao_ceu, q.resolucao_ceu, 6, niveis, BYTES_RGBA16F)
            + bytes_de_textura(eq_l, eq_a, 1, 1, BYTES_RGBA16F),
        tabela_brdf: bytes_de_textura(
            LADO_TABELA_BRDF as u32,
            LADO_TABELA_BRDF as u32,
            1,
            1,
            BYTES_RG16F,
        ),
        materiais: bytes_de_textura(ml, ma, 1, 1, BYTES_RGBA32F) + BYTES_MATERIAIS_VAZIOS,
        geometria: triangulos as u64 * 3 * BYTES_POR_VERTICE
            + if triangulos_de_vidro > 0 {
                triangulos as u64 * 3 * BYTES_POR_INDICE
            } else {
                0
            },
        texturas: if texturas.0 == 0 {
            0
        } else {
            let lado = super::texturas::escolher_lado(
                q.lado_textura,
                texturas.0,
                texturas.1,
                u64::from(q.orcamento_texturas_mib) * 1024 * 1024,
            );
            super::texturas::bytes_dos_arrays(lado, texturas.0, texturas.1)
        },
        texturas_guardadas: 0,
        uniformes: BYTES_UNIFORMES,
        espelhos: BYTES_ESPELHO_VAZIO
            + if com_espelho && q.espelhos_planares > 0 {
                bytes_de_textura(largura, altura, CAMADAS_DE_ESPELHO, 1, BYTES_RGBA16F)
                    + bytes_de_textura(largura, altura, 1, 1, BYTES_PROFUNDIDADE)
            } else {
                0
            },
        luzes: {
            let prep = super::luzes::preparar(&opcoes.luzes);
            let spots = prep.sombras(&q, [0.0; 3]).len() as u32;
            super::luzes_gpu::bytes_das_luzes(
                prep.luzes.len(),
                (
                    largura.max(1).div_ceil(super::luzes::LADO_REGIAO_PX),
                    altura.max(1).div_ceil(super::luzes::LADO_REGIAO_PX),
                ),
                // A grade da câmera e, com espelho planar, uma por espelho (no máximo).
                1 + if com_espelho {
                    q.espelhos_planares.min(super::opcoes::ESPELHOS_MAXIMOS)
                } else {
                    0
                },
                spots,
                q.tamanho_sombra_spot,
            )
        },
        // O Realista deste quadro não usa a luz indireta (a exportação não a usa), mas a da vista,
        // outro `Renderizador` na mesma placa, continua alocada: entra na conta (M5).
        indireta: indireta_da_vista,
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::realista::opcoes::QualidadeRealista;

    #[test]
    fn a_cadeia_de_mips_soma_como_esperado() {
        // 4 x 4 com 3 níveis: 16 + 4 + 1 texels.
        assert_eq!(bytes_de_textura(4, 4, 1, 3, 8), (16 + 4 + 1) * 8);
        // Camadas multiplicam.
        assert_eq!(bytes_de_textura(8, 8, 6, 1, 8), 64 * 6 * 8);
        assert_eq!(niveis_do_cubo(64), 6);
        assert_eq!(niveis_do_cubo(32), 5);
        assert_eq!(niveis_do_cubo(2), 1);
    }

    #[test]
    fn a_imagem_final_a_1080p_cabe_com_folga_em_um_gigabyte() {
        let o = OpcoesRealista::default().para_imagem_final();
        let m = memoria_estimada(1920, 1080, &o, 200_000, 200);
        // Alvos de 1080p: 24 bytes por pixel = 47,5 MiB.
        assert_eq!(m.alvos, 1920 * 1080 * 24);
        // 4 mapas de 2048: 64 MiB.
        assert_eq!(m.sombra, 4 * 2048 * 2048 * 4);
        // Uma cascata só aloca 2 camadas (a vista em array precisa de uma textura em array).
        let mut uma = o.clone();
        uma.qualidade.cascatas = 1;
        assert_eq!(
            memoria_estimada(1920, 1080, &uma, 1, 1).sombra,
            2 * 2048 * 2048 * 4
        );
        assert_eq!(camadas_de_sombra(0), 2);
        assert_eq!(camadas_de_sombra(3), 3);
        assert!(
            m.total_mib() > 100.0 && m.total_mib() < 400.0,
            "{}",
            m.total_mib()
        );
        assert_eq!(
            m.total(),
            m.alvos
                + m.sombra
                + m.ceu
                + m.tabela_brdf
                + m.materiais
                + m.geometria
                + m.texturas
                + m.uniformes
                + m.luzes
                + m.espelhos
        );
        // Sem espelho só há a camada vazia.
        assert_eq!(m.espelhos, BYTES_ESPELHO_VAZIO);
        // Sem luzes só há as texturas vazias de 1 texel.
        assert_eq!(m.luzes, super::super::luzes_gpu::BYTES_LUZES_VAZIAS);
    }

    #[test]
    fn as_luzes_entram_na_conta_da_memoria() {
        use super::super::luzes::Luz;
        let sem = OpcoesRealista::default().para_imagem_final();
        let mut com = sem.clone();
        com.luzes = vec![
            Luz::pontual([0.0, 0.0, 2000.0], 800.0, 3000.0),
            Luz::spot(
                [0.0, 0.0, 2400.0],
                [0.0, 0.0, -1.0],
                60.0,
                0.3,
                800.0,
                3000.0,
            ),
        ];
        let (a, b) = (
            memoria_estimada(1920, 1080, &sem, 10, 1),
            memoria_estimada(1920, 1080, &com, 10, 1),
        );
        assert!(b.luzes > a.luzes);
        // Um spot com sombra de 1024 (imagem final) custa pelo menos o mapa dele (2 camadas).
        assert!(b.luzes - a.luzes >= 2 * 1024 * 1024 * 4);
        assert_eq!(b.total() - a.total(), b.luzes - a.luzes);
    }

    #[test]
    fn a_navegacao_gasta_menos_que_a_final() {
        let n = OpcoesRealista {
            qualidade: QualidadeRealista::navegacao(),
            ..OpcoesRealista::default()
        };
        let f = OpcoesRealista::default().para_imagem_final();
        let (mn, mf) = (
            memoria_estimada(1280, 720, &n, 1000, 10),
            memoria_estimada(1920, 1080, &f, 1000, 10),
        );
        assert!(mn.total() < mf.total());
        // A estimativa cresce com a cena.
        assert!(memoria_estimada(1280, 720, &n, 100_000, 10).geometria > mn.geometria);
    }

    #[test]
    fn hdr_grande_e_reduzido_para_2048() {
        let h = crate::realista::hdr::ImagemHdr {
            largura: 8192,
            altura: 4096,
            pixels: vec![],
        };
        let c = Ceu::Hdr(std::sync::Arc::new(h));
        assert_eq!(dimensoes_da_equirretangular(&c), (2048, 1024));
        assert_eq!(dimensoes_da_equirretangular(&Ceu::HdrEmbutido), (1024, 512));
    }

    #[test]
    fn hdr_alto_e_estreito_tambem_cabe_no_limite_de_textura() {
        // Achado da revisão: 16 x 4096 virava uma textura de altura 4096 (acima do limite).
        for (l, a) in [(16, 4096), (4096, 16), (1, 8192), (4096, 2048)] {
            let h = crate::realista::hdr::ImagemHdr {
                largura: l,
                altura: a,
                pixels: vec![],
            };
            let (tl, ta) = dimensoes_da_equirretangular(&Ceu::Hdr(std::sync::Arc::new(h)));
            assert!(
                tl <= EQUIRRET_LADO_MAXIMO && ta <= EQUIRRET_LADO_MAXIMO && tl >= 1 && ta >= 1,
                "{l}x{a} -> {tl}x{ta}"
            );
        }
    }
}
