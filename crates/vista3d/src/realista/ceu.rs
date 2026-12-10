//! O céu do modo Realista: o modelo procedural de Preetham, ligado ao sol, e o HDR de arquivo.
//!
//! # Unidades
//!
//! O céu devolve **radiância em cd/m² (nits)**, RGB linear com as cores primárias do sRGB. A luz
//! do sol (lux) vem de [`super::sol`]; as duas escalas são as da vida real, e a exposição em EV
//! faz a ponte para a tela.
//!
//! # Céu procedural (Preetham, Shirley, Smits, 1999)
//!
//! "A Practical Analytic Model for Daylight": a distribuição de Perez
//! `F(θ, γ) = (1 + A·e^(B/cosθ)) · (1 + C·e^(Dγ) + E·cos²γ)` aplicada à luminância Y e às
//! cromaticidades x e y, com coeficientes lineares na turbidez T, e os valores no zênite dados
//! por polinômios no ângulo zenital do sol. Aqui:
//!
//! - abaixo do horizonte o céu se mistura, em poucos graus, a uma cor de **chão** (albedo 0,2
//!   iluminado pelo sol e pelo céu, estimada, sem sombras);
//! - com o sol abaixo de 2° de altura (o modelo só vale acima do horizonte) o céu é calculado
//!   com o sol a 88° do zênite e escurece por um fator de crepúsculo `10^((h − 2°)/3°)` (cerca de
//!   duas ordens de grandeza a −6°), com piso para a noite;
//! - o disco do sol **não** está no céu da tabela (ele é a luz direta, com sombra); o fundo
//!   desenha um disco à parte.
//!
//! # HDR de arquivo
//!
//! Um HDR equirretangular ([`ImagemHdr`]) vale `NITS_POR_UNIDADE_HDR` cd/m² por unidade de pixel
//! (a escala de um HDR de arquivo é relativa; este valor põe um céu de pixel ~1 perto da
//! luminância real de um céu claro, e a exposição ajusta o resto). O centro da imagem aponta
//! para o norte do projeto; a imagem pode ser girada.

use std::sync::{Arc, OnceLock};

use crate::matematica::{V3, dot, normalizar};

use super::hdr::{HDR_EMBUTIDO, ImagemHdr, ler_hdr};

/// Cd/m² para cada unidade de pixel de um HDR de arquivo (estimado: um céu claro tem de 3 a 8 mil
/// cd/m² na média; o HDR de pixel 1 fica no meio disso).
pub const NITS_POR_UNIDADE_HDR: f32 = 5000.0;
/// Turbidez padrão do céu procedural (2 = muito limpo, 6 = enevoado; 2,5 a 3 é um dia claro).
pub const TURBIDEZ_PADRAO: f64 = 2.5;
/// Albedo do chão do céu procedural (estimado: grama e solo seco ficam entre 0,15 e 0,3).
pub const ALBEDO_DO_CHAO: f64 = 0.2;

/// De onde vem o céu.
#[derive(Clone, Debug)]
pub enum Ceu {
    /// Modelo analítico de Preetham ligado ao sol.
    Procedural { turbidez: f64 },
    /// O HDR "Quarry 01" (CC0) embutido no programa.
    HdrEmbutido,
    /// Um HDR lido de arquivo (ver [`super::hdr::ler_hdr`]).
    Hdr(Arc<ImagemHdr>),
}

impl Default for Ceu {
    fn default() -> Self {
        Ceu::Procedural {
            turbidez: TURBIDEZ_PADRAO,
        }
    }
}

/// O HDR embutido já decodificado (uma vez por processo).
pub fn hdr_embutido() -> &'static ImagemHdr {
    static IMAGEM: OnceLock<ImagemHdr> = OnceLock::new();
    IMAGEM.get_or_init(|| {
        ler_hdr(HDR_EMBUTIDO).unwrap_or(ImagemHdr {
            largura: 1,
            altura: 1,
            pixels: vec![[0.5; 3]],
        })
    })
}

/// Coordenadas equirretangulares `(u, v)` (0..1, `v = 0` em cima) de uma direção do mundo: o
/// centro da imagem é o +Y do projeto (o norte, com `norte_graus = 0`) e a imagem anda para a
/// direita no sentido horário visto de cima. `rotacao_graus` gira a imagem no sentido horário.
pub fn uv_equirretangular(d: V3, rotacao_graus: f64) -> (f32, f32) {
    let az = d[0].atan2(d[1]);
    let u = (0.5 + az / std::f64::consts::TAU - rotacao_graus / 360.0).rem_euclid(1.0);
    let v = 0.5 - d[2].clamp(-1.0, 1.0).asin() / std::f64::consts::PI;
    (u as f32, v as f32)
}

/// Radiância (cd/m²) de uma direção do mundo num HDR de arquivo.
pub fn radiancia_hdr(imagem: &ImagemHdr, d: V3, rotacao_graus: f64) -> [f32; 3] {
    let (u, v) = uv_equirretangular(d, rotacao_graus);
    let p = imagem.amostrar(u, v);
    [
        p[0] * NITS_POR_UNIDADE_HDR,
        p[1] * NITS_POR_UNIDADE_HDR,
        p[2] * NITS_POR_UNIDADE_HDR,
    ]
}

/// Quantos texels de largura (e de altura) tem a equirretangular reduzida de onde a fonte do IBL é
/// amostrada, por texel de lado de uma face do cubo: o equador do cubo tem `4 × lado` texels, então
/// a cópia reduzida tem cerca de um pixel por texel do cubo.
pub const PIXELS_FONTE_POR_LADO_DO_CUBO: usize = 4;

/// A fonte (cubo `n × n × 6` de radiância em cd/m²) da luz de ambiente de um HDR de arquivo.
///
/// Amostrar o HDR original (2K, 4K) direto deixaria cada texel do cubo com 4 pontos de uma região
/// de dezenas de colunas: um detalhe claro pequeno (o disco do sol, uma lâmpada) entra ou sai da
/// conta conforme a rotação, e o especular cintila ao girar o céu. Por isso a imagem é antes
/// **reduzida por média de blocos** até ter ~[`PIXELS_FONTE_POR_LADO_DO_CUBO`] × `n` de maior lado,
/// o que conserva a energia de cada pixel claro (a média de um bloco de pixels de 1000 e de
/// 999 zeros vale o mesmo no bloco vizinho, e a amostragem bilinear deixa de pular pixels).
pub fn fonte_ibl_hdr(imagem: &ImagemHdr, n: usize, rotacao_graus: f64) -> Vec<[f32; 3]> {
    let reduzida = imagem.reduzida_para(PIXELS_FONTE_POR_LADO_DO_CUBO * n.max(1));
    super::ibl::construir_fonte(n, 2, &|d| radiancia_hdr(&reduzida, d, rotacao_graus))
}

/// Coeficientes de Perez de uma grandeza (A, B, C, D, E).
type Perez = [f64; 5];

fn f_perez(c: &Perez, cos_theta: f64, gama: f64) -> f64 {
    (1.0 + c[0] * (c[1] / cos_theta).exp())
        * (1.0 + c[2] * (c[3] * gama).exp() + c[4] * gama.cos().powi(2))
}

/// O céu de Preetham para um sol e uma turbidez.
#[derive(Clone, Copy, Debug)]
pub struct CeuPreetham {
    /// Direção unitária **para** o sol (eixos do projeto, Z para cima).
    pub sol: V3,
    pub turbidez: f64,
    perez_y: Perez,
    perez_x: Perez,
    perez_cy: Perez,
    /// Luminância (cd/m²), x e y no zênite.
    zenite_y: f64,
    zenite_x: f64,
    zenite_cy: f64,
    /// `F(0, θs)` das três grandezas, o denominador da normalização.
    f_sol: [f64; 3],
    /// Fator de crepúsculo (1 com o sol acima de 2°).
    fator: f64,
    /// Radiância do chão (cd/m², RGB).
    chao: [f32; 3],
}

impl CeuPreetham {
    /// `sol` é a direção para o sol; `iluminancia_sol` (lux por canal, plano perpendicular) e a
    /// altura do sol dão a luz que o chão recebe.
    pub fn novo(sol: V3, turbidez: f64, iluminancia_sol: [f32; 3]) -> Self {
        let sol = normalizar(sol);
        let t = turbidez.clamp(1.7, 10.0);
        let altura = sol[2].clamp(-1.0, 1.0).asin().to_degrees();
        // O modelo só vale com o sol acima do horizonte: abaixo de 2° usa 88° do zênite.
        let theta_s = (90.0 - altura.max(2.0)).to_radians();
        let fator = if altura >= 2.0 {
            1.0
        } else {
            10f64.powf((altura - 2.0) / 3.0).max(2.0e-5)
        };
        let perez_y = [
            0.1787 * t - 1.4630,
            -0.3554 * t + 0.4275,
            -0.0227 * t + 5.3251,
            0.1206 * t - 2.5771,
            -0.0670 * t + 0.3703,
        ];
        let perez_x = [
            -0.0193 * t - 0.2592,
            -0.0665 * t + 0.0008,
            -0.0004 * t + 0.2125,
            -0.0641 * t - 0.8989,
            -0.0033 * t + 0.0452,
        ];
        let perez_cy = [
            -0.0167 * t - 0.2608,
            -0.0950 * t + 0.0092,
            -0.0079 * t + 0.2102,
            -0.0441 * t - 1.6537,
            -0.0109 * t + 0.0529,
        ];
        let chi = (4.0 / 9.0 - t / 120.0) * (std::f64::consts::PI - 2.0 * theta_s);
        // kcd/m² para cd/m².
        let zenite_y = ((4.0453 * t - 4.9710) * chi.tan() - 0.2155 * t + 2.4192).max(0.05) * 1000.0;
        let (a, b, c) = (theta_s.powi(3), theta_s.powi(2), theta_s);
        let zenite_x = t * t * (0.00166 * a - 0.00375 * b + 0.00209 * c)
            + t * (-0.02903 * a + 0.06377 * b - 0.03202 * c + 0.00394)
            + (0.11693 * a - 0.21196 * b + 0.06052 * c + 0.25886);
        let zenite_cy = t * t * (0.00275 * a - 0.00610 * b + 0.00317 * c)
            + t * (-0.04214 * a + 0.08970 * b - 0.04153 * c + 0.00516)
            + (0.15346 * a - 0.26756 * b + 0.06670 * c + 0.26688);
        let f_sol = [
            f_perez(&perez_y, 1.0, theta_s),
            f_perez(&perez_x, 1.0, theta_s),
            f_perez(&perez_cy, 1.0, theta_s),
        ];
        // Chão: albedo/π vezes a iluminância horizontal (sol + céu). A do céu é estimada como
        // π · 0,45 · (luminância do zênite): um céu claro tem a média perto de metade do zênite.
        let lum_sol = f64::from(luminancia(iluminancia_sol));
        let horizontal = lum_sol * sol[2].max(0.0) + std::f64::consts::PI * 0.45 * zenite_y * fator;
        let chao_nits = ALBEDO_DO_CHAO / std::f64::consts::PI * horizontal;
        let chao = [
            (chao_nits * 1.00) as f32,
            (chao_nits * 0.95) as f32,
            (chao_nits * 0.85) as f32,
        ];
        CeuPreetham {
            sol,
            turbidez: t,
            perez_y,
            perez_x,
            perez_cy,
            zenite_y,
            zenite_x,
            zenite_cy,
            f_sol,
            fator,
            chao,
        }
    }

    /// Luminância (cd/m²) no zênite, depois do fator de crepúsculo.
    pub fn luminancia_do_zenite(&self) -> f64 {
        self.zenite_y * self.fator
    }

    /// Radiância (cd/m², RGB linear) da direção `d` (unitária, eixos do projeto).
    pub fn radiancia(&self, d: V3) -> [f32; 3] {
        let ceu_na_altura = |cos_theta: f64| {
            let cos_gama = dot(d, self.sol).clamp(-1.0, 1.0);
            // Abaixo do horizonte, o céu "do horizonte": a direção é projetada nele.
            let gama = if d[2] >= 0.0 {
                cos_gama.acos()
            } else {
                let h = normalizar([d[0], d[1], 0.0]);
                dot(h, self.sol).clamp(-1.0, 1.0).acos()
            };
            let c = cos_theta.max(0.01);
            let y = self.zenite_y * f_perez(&self.perez_y, c, gama) / self.f_sol[0];
            let x = self.zenite_x * f_perez(&self.perez_x, c, gama) / self.f_sol[1];
            let cy = self.zenite_cy * f_perez(&self.perez_cy, c, gama) / self.f_sol[2];
            xyy_para_rgb(x, cy, (y * self.fator).max(0.0))
        };
        if d[2] >= 0.0 {
            ceu_na_altura(d[2])
        } else {
            let horizonte = ceu_na_altura(0.0);
            // Mistura suave do horizonte para o chão nos primeiros 6° abaixo dele.
            let t = ((-d[2]) / 0.1).clamp(0.0, 1.0);
            let t = t * t * (3.0 - 2.0 * t);
            let t = t as f32;
            [
                horizonte[0] * (1.0 - t) + self.chao[0] * t,
                horizonte[1] * (1.0 - t) + self.chao[1] * t,
                horizonte[2] * (1.0 - t) + self.chao[2] * t,
            ]
        }
    }
}

/// Luminância Y de um RGB linear (primárias do sRGB).
pub fn luminancia(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// xyY (Y em cd/m²) para RGB linear do sRGB (D65).
fn xyy_para_rgb(x: f64, y: f64, lum: f64) -> [f32; 3] {
    let y = y.max(1e-4);
    let (cx, cz) = (x / y * lum, (1.0 - x - y) / y * lum);
    let r = 3.2406 * cx - 1.5372 * lum - 0.4986 * cz;
    let g = -0.9689 * cx + 1.8758 * lum + 0.0415 * cz;
    let b = 0.0557 * cx - 0.2040 * lum + 1.0570 * cz;
    [r.max(0.0) as f32, g.max(0.0) as f32, b.max(0.0) as f32]
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::realista::sol::{direcao_do_azimute, iluminancia_do_sol};

    fn ceu(altura: f64, azimute: f64) -> CeuPreetham {
        let sol = direcao_do_azimute(azimute, altura, 0.0);
        CeuPreetham::novo(
            sol,
            TURBIDEZ_PADRAO,
            iluminancia_do_sol(altura, TURBIDEZ_PADRAO),
        )
    }

    #[test]
    fn o_zenite_ao_meio_dia_e_de_milhares_de_nits_e_mais_claro_que_ao_entardecer() {
        let meio_dia = ceu(65.0, 0.0);
        let tarde = ceu(5.0, 270.0);
        let z = |c: &CeuPreetham| luminancia(c.radiancia([0.0, 0.0, 1.0]));
        assert!(
            z(&meio_dia) > 3000.0 && z(&meio_dia) < 40_000.0,
            "{}",
            z(&meio_dia)
        );
        assert!(
            z(&meio_dia) > 2.0 * z(&tarde),
            "{} {}",
            z(&meio_dia),
            z(&tarde)
        );
    }

    #[test]
    fn o_ceu_e_azulado_no_zenite_e_mais_claro_perto_do_sol() {
        let c = ceu(40.0, 90.0);
        let z = c.radiancia([0.0, 0.0, 1.0]);
        assert!(z[2] > z[0], "azul acima do vermelho: {z:?}");
        let perto = c.radiancia(direcao_do_azimute(90.0, 35.0, 0.0));
        let longe = c.radiancia(direcao_do_azimute(270.0, 35.0, 0.0));
        assert!(luminancia(perto) > 1.5 * luminancia(longe));
    }

    #[test]
    fn a_noite_o_ceu_fica_escuro_e_sem_valores_ruins() {
        let c = ceu(-30.0, 0.0);
        for d in [
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.2],
            [0.0, 1.0, -0.5],
            [0.0, 0.0, -1.0],
        ] {
            let r = c.radiancia(normalizar(d));
            assert!(r.iter().all(|v| v.is_finite() && *v >= 0.0), "{r:?}");
            assert!(luminancia(r) < 5.0, "{r:?}");
        }
        // Todas as direções, em todas as alturas do sol, dão números válidos.
        for alt in [-90.0, -10.0, -1.0, 0.0, 1.0, 2.0, 10.0, 45.0, 90.0] {
            let c = ceu(alt, 123.0);
            for z in [-1.0, -0.2, -0.01, 0.0, 0.01, 0.5, 1.0] {
                let xy = (1.0f64 - z * z).max(0.0).sqrt();
                let r = c.radiancia([xy, 0.0, z]);
                assert!(
                    r.iter().all(|v| v.is_finite() && *v >= 0.0),
                    "{alt} {z} {r:?}"
                );
            }
        }
    }

    #[test]
    fn abaixo_do_horizonte_o_ceu_vira_chao_sem_salto() {
        let c = ceu(50.0, 0.0);
        let acima = c.radiancia(normalizar([1.0, 0.0, 0.001]));
        let abaixo = c.radiancia(normalizar([1.0, 0.0, -0.001]));
        for k in 0..3 {
            assert!(
                (acima[k] - abaixo[k]).abs() < 0.05 * acima[k].max(1.0),
                "{acima:?} {abaixo:?}"
            );
        }
        let chao = c.radiancia([0.0, 0.0, -1.0]);
        assert!(luminancia(chao) < luminancia(acima));
    }

    #[test]
    fn mapeamento_equirretangular_tem_o_norte_no_centro_e_o_zenite_em_cima() {
        let (u, v) = uv_equirretangular([0.0, 1.0, 0.0], 0.0);
        assert!((u - 0.5).abs() < 1e-6 && (v - 0.5).abs() < 1e-6);
        let (u, _) = uv_equirretangular([1.0, 0.0, 0.0], 0.0);
        assert!((u - 0.75).abs() < 1e-6, "leste à direita do norte: {u}");
        let (_, v) = uv_equirretangular([0.0, 0.0, 1.0], 0.0);
        assert!(v.abs() < 1e-6);
        // Girar a imagem 90° no sentido horário leva o que estava no leste para o sul... o
        // ponto que estava no centro passa a aparecer a 90° do norte.
        let (u, _) = uv_equirretangular([0.0, 1.0, 0.0], 90.0);
        assert!((u - 0.25).abs() < 1e-6);
    }

    #[test]
    fn girar_180_graus_troca_o_norte_e_o_sul_do_hdr() {
        // Uma faixa clara só em volta do norte (o centro da imagem). Girado 180°, o clarão vai para o sul.
        let (l, a) = (256usize, 128usize);
        let mut pixels = Vec::with_capacity(l * a);
        for _ in 0..a {
            for x in 0..l {
                let u = x as f32 / l as f32;
                pixels.push(if (u - 0.5).abs() < 0.1 {
                    [8.0; 3]
                } else {
                    [0.2; 3]
                });
            }
        }
        let imagem = ImagemHdr {
            largura: l,
            altura: a,
            pixels,
        };
        let lum = |d: V3, rot: f64| luminancia(radiancia_hdr(&imagem, d, rot));
        let (norte, sul) = ([0.0, 1.0, 0.0], [0.0, -1.0, 0.0]);
        assert!(lum(norte, 0.0) > 10.0 * lum(sul, 0.0));
        assert!(lum(sul, 180.0) > 10.0 * lum(norte, 180.0));
        // Girar 180° é olhar para o lado oposto (o giro é em torno do zênite): para qualquer direção,
        // o HDR girado e o oposto sem giro dão a mesma radiância.
        for d in [normalizar([0.3, 0.8, 0.2]), normalizar([-0.6, 0.1, 0.5])] {
            let oposto = [-d[0], -d[1], d[2]];
            let girado = radiancia_hdr(&imagem, d, 180.0);
            let sem_giro = radiancia_hdr(&imagem, oposto, 0.0);
            for k in 0..3 {
                assert!(
                    (girado[k] - sem_giro[k]).abs() < 1e-3 * girado[k].max(1.0),
                    "{girado:?} {sem_giro:?}"
                );
            }
        }
        // E um giro que não é meia volta muda a radiância da mesma direção.
        let d = [0.0, 1.0, 0.0];
        assert!(lum(d, 0.0) > 10.0 * lum(d, 90.0));
    }

    #[test]
    fn o_hdr_embutido_responde_em_nits() {
        let h = hdr_embutido();
        let r = radiancia_hdr(h, [0.0, 0.0, 1.0], 0.0);
        assert!(r.iter().all(|v| v.is_finite() && *v >= 0.0));
        assert!(r[1] > 0.0);
    }

    /// HDR 2048 x 1024 de fundo escuro com 6 pontos de um pixel e brilho alto (como o disco de um
    /// sol ou uma lâmpada muito pequena).
    fn ceu_com_pontos_claros() -> ImagemHdr {
        let (l, a) = (2048usize, 1024usize);
        let mut pixels = vec![[0.1f32; 3]; l * a];
        for (x, y) in [
            (100, 300),
            (555, 410),
            (1000, 200),
            (1500, 640),
            (1777, 120),
            (2000, 500),
        ] {
            pixels[y * l + x] = [5.0; 3];
        }
        ImagemHdr {
            largura: l,
            altura: a,
            pixels,
        }
    }

    /// Variação relativa (máximo contra mínimo) do brilho do texel mais claro da fonte ao girar o
    /// HDR em passos pequenos: é o que faz o reflexo de um objeto liso cintilar.
    fn variacao_do_pico(fonte: impl Fn(f64) -> Vec<[f32; 3]>) -> f64 {
        let picos: Vec<f64> = (0..24)
            .map(|k| {
                fonte(f64::from(k) * 0.37)
                    .iter()
                    .map(|p| f64::from(p[1]))
                    .fold(0.0, f64::max)
            })
            .collect();
        let max = picos.iter().copied().fold(f64::MIN, f64::max);
        let min = picos.iter().copied().fold(f64::MAX, f64::min);
        (max - min) / max
    }

    #[test]
    fn a_fonte_do_ibl_nao_cintila_ao_girar_um_hdr_grande() {
        let imagem = ceu_com_pontos_claros();
        let n = 32;
        // Amostrar o HDR original (4 pontos por texel do cubo) pula os pontos claros ou os conta
        // de mais conforme a rotação; a cópia reduzida conserva a energia deles.
        let direta = variacao_do_pico(|rot| {
            crate::realista::ibl::construir_fonte(n, 2, &|d| radiancia_hdr(&imagem, d, rot))
        });
        let reduzida = variacao_do_pico(|rot| fonte_ibl_hdr(&imagem, n, rot));
        eprintln!("variação do pico da fonte: direta {direta:.4}, reduzida {reduzida:.4}");
        assert!(reduzida < 0.1, "a fonte reduzida cintila: {reduzida}");
        assert!(
            reduzida * 3.0 < direta,
            "a redução deveria estabilizar bem mais: direta {direta}, reduzida {reduzida}"
        );
    }
}
