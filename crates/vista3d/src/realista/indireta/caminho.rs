//! O caminho de luz de referência (CPU): para cada pixel, o raio da câmera até o ponto visível e,
//! dali, o rebatimento da luz.
//!
//! # O que se calcula
//!
//! A saída principal é a radiância **indireta** do ponto visível em direção à câmera: a luz que
//! chega a ele **depois de ter batido em pelo menos uma outra superfície**, multiplicada pela BRDF
//! dele. A luz que chega direto (sol, luzes artificiais, o céu visto de frente) é da fase A, e a
//! imagem final é `direta (fase A) + indireta`.
//!
//! Um caminho `x0 → y1 → y2 → y3` (até [`OpcoesCaminho::rebatimentos`] superfícies `y`) soma, para
//! cada `y_k` atingido por um raio sorteado a partir da superfície anterior:
//!
//! - a **emissão** de `y_k` (materiais com emissão iluminam, como área de luz, só por sorteio);
//! - a luz **direta** em `y_k`: o sol (um ponto sorteado no disco, com raio de sombra) e uma luz
//!   artificial (escolhida entre as da cena com probabilidade proporcional à contribuição
//!   estimada, com raio de sombra; pontual, spot e fita, com as mesmas fórmulas e o mesmo alcance
//!   da fase A);
//! - o **céu** que o raio sorteado de `y_k` enxerga ao escapar da cena (rebatimento 2 em diante: o
//!   céu visto direto de `x0` é da fase A). Um raio a mais, depois de `y3`, só confere o céu.
//!
//! Tudo ponderado por `f · cos / pdf` (a BRDF da fase A, ver abaixo) e pela **roleta russa** a
//! partir do 2º rebatimento (sobrevive com probabilidade `min(1, maior canal do peso)`; o peso é
//! dividido por ela, então não há viés). É uma estimativa **não enviesada** de um caminho de
//! no máximo `rebatimentos + 1` segmentos: a luz de ordem maior que isso é cortada (energia a menos,
//! nunca a mais).
//!
//! # A BRDF
//!
//! A mesma do shader da fase A (`brdf_direta`): `f = difusa / π + D · V · F`, com `D` a GGX
//! (`alfa = rugosidade²`, `D` com `alfa²`), `V` a visibilidade de Smith correlacionada e `F` o
//! Schlick, `f0 = mix(0,04; cor; metálico)`, `difusa = cor · (1 − metálico)` e a rugosidade
//! limitada a [0,045; 1]. A direção é sorteada por uma **mistura**: com probabilidade `ps` o
//! meio-vetor da GGX, senão o cosseno; o peso usa a densidade da mistura (as duas), então os dois
//! lobos entram sem viés. As duas faces valem (a normal olha sempre para o lado de onde a luz
//! chega) e a normal é a da face (sombreamento chapado, como a fase A).
//!
//! # Vidro e espelho
//!
//! O vidro **não está na BVH**: a luz o atravessa sem refração, o raio primário também. O espelho
//! é metal liso (ver [`MaterialPlano`](super::bvh::MaterialPlano)).
//!
//! # Unidades
//!
//! Milímetros e eixo Z para cima. Radiância em **cd/m² sem exposição** (a exposição de
//! `tom.rs` só entra ao gravar a imagem: [`super::acumulador::imagem_para_rgb8`]).
//!
//! # Determinismo
//!
//! Todo número sorteado vem de [`amostragem::aleatorio`](super::amostragem::aleatorio) com
//! `(pixel, amostra, rebatimento, dimensão)`: o resultado de um pixel não depende de mais nada.

use crate::camera::CameraVista;
use crate::matematica::{
    Mat4, V3, inversa, normalizar as normalizar64, subtrair, transformar_ponto,
};
use crate::realista::ibl::d_ggx;
use crate::realista::materiais::srgb_para_linear;

use super::ambiente::{FontesDeLuz, LuzDaTabela};
use super::amostragem::{
    DIM_DIRECAO_U, DIM_DIRECAO_V, DIM_LOBO, DIM_LUZ, DIM_LUZ_U, DIM_LUZ_V, DIM_PIXEL_X,
    DIM_PIXEL_Y, DIM_ROLETA, DIM_SOL_U, DIM_SOL_V, Sorteio, cosseno_no_hemisferio,
    densidade_da_ggx, densidade_do_cosseno, dentro_do_cone, meio_vetor_ggx,
};
use super::bvh::{Acerto, BvhPlana};
use super::vetor::{
    V, do_espaco_tangente, dot, escalar, finito, luminancia, maximo, multiplicar, negar,
    normalizar, somar, somar_escalado, subtrair as sub,
};

/// Rugosidade mínima (a do shader da fase A: abaixo disso a GGX é uma agulha).
const RUGOSIDADE_MINIMA: f32 = 0.045;
/// Distância mínima à luz, em mm (a do shader).
const DISTANCIA_MINIMA_DA_LUZ_MM: f32 = 8.0;
/// Comprimento mínimo de visão da fita, em mm (`B_MINIMO_FITA` do shader).
const B_MINIMO_FITA: f32 = 8.0;
/// "Infinito" dos raios (cabe nas contas de `f32` sem estourar).
const LONGE: f32 = 1.0e30;

/// Opções do caminho.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpcoesCaminho {
    /// Quantas superfícies (rebatimentos) o caminho visita depois do ponto visível (1 a 8).
    pub rebatimentos: u32,
    /// A roleta russa começa neste rebatimento (1 = desde o primeiro).
    pub roleta_a_partir_de: u32,
    /// Sem o lobo especular (só o difuso `cor / π`): para o teste do forno e para quem quer só a
    /// luz difusa. Padrão: desligado (a BRDF completa da fase A).
    pub so_difuso: bool,
    /// Calcula também a luz **direta** no ponto visível (sol, luzes, emissão e o céu visto de
    /// frente), para a imagem de inspeção "direta + indireta" só da CPU: não é a luz direta da fase
    /// A (essa é a da GPU, com sombras em cascata e GTAO).
    pub com_direta: bool,
    /// Teto de cada componente de uma amostra, em cd/m² (para domar "vagalumes" de caminhos raros,
    /// com viés para baixo). Padrão: sem teto.
    pub teto_de_brilho: f32,
}

impl Default for OpcoesCaminho {
    fn default() -> Self {
        OpcoesCaminho {
            rebatimentos: 3,
            roleta_a_partir_de: 2,
            so_difuso: false,
            com_direta: false,
            teto_de_brilho: f32::INFINITY,
        }
    }
}

/// A valor de uma amostra de um pixel (cd/m², sem exposição).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AmostraDoPixel {
    pub indireta: V,
    /// Só com [`OpcoesCaminho::com_direta`].
    pub direta: V,
}

/// Raios da câmera, com a inversa da matriz calculada uma vez (a de
/// [`CameraVista::raio_do_pixel`] inverte a matriz a cada raio) e no sistema da BVH.
#[derive(Clone, Copy, Debug)]
pub struct GeradorDeRaios {
    inversa: Mat4,
    largura: f64,
    altura: f64,
    origem: V3,
}

impl GeradorDeRaios {
    /// `None` se a matriz da câmera não tem inversa. `origem` é a da BVH.
    pub fn novo(camera: &CameraVista, largura: u32, altura: u32, origem: V3) -> Option<Self> {
        let (l, a) = (f64::from(largura.max(1)), f64::from(altura.max(1)));
        Some(GeradorDeRaios {
            inversa: inversa(&camera.matriz_visao_projecao(l / a))?,
            largura: l,
            altura: a,
            origem,
        })
    }

    /// O raio (origem e direção unitária, no sistema da BVH) que passa pelo ponto `(x, y)` da
    /// imagem (pixels, origem no canto superior esquerdo): a mesma conta de
    /// [`CameraVista::raio_do_pixel`].
    pub fn raio(&self, x: f64, y: f64) -> Option<(V, V)> {
        let ndc_x = 2.0 * x / self.largura - 1.0;
        let ndc_y = 1.0 - 2.0 * y / self.altura;
        let perto = transformar_ponto(&self.inversa, [ndc_x, ndc_y, 0.0]);
        let longe = transformar_ponto(&self.inversa, [ndc_x, ndc_y, 1.0]);
        let d = normalizar64(subtrair(longe, perto));
        if !d.iter().all(|c| c.is_finite()) {
            return None;
        }
        let o = subtrair(perto, self.origem);
        Some((
            [o[0] as f32, o[1] as f32, o[2] as f32],
            [d[0] as f32, d[1] as f32, d[2] as f32],
        ))
    }
}

/// O ponto de uma superfície a ser sombreado.
#[derive(Clone, Copy, Debug)]
struct Superficie {
    p: V,
    /// Normal da face, do lado de onde a luz chega.
    n: V,
    base: V,
    rugosidade: f32,
    metalico: f32,
    emissao: V,
}

/// Os termos da BRDF que dependem só da superfície e da direção de saída.
#[derive(Clone, Copy)]
struct Lobos {
    alfa: f32,
    f0: V,
    difusa: V,
    n_v: f32,
}

/// Tudo o que o caminho de uma amostra precisa.
#[derive(Clone, Copy)]
pub struct ContextoDoCaminho<'a> {
    pub bvh: &'a BvhPlana,
    pub fontes: &'a FontesDeLuz,
    pub opcoes: OpcoesCaminho,
    pub largura: u32,
    pub altura: u32,
    gerador: GeradorDeRaios,
}

impl<'a> ContextoDoCaminho<'a> {
    /// `None` se a câmera não tem matriz inversa.
    pub fn novo(
        bvh: &'a BvhPlana,
        fontes: &'a FontesDeLuz,
        camera: &CameraVista,
        largura: u32,
        altura: u32,
        opcoes: OpcoesCaminho,
    ) -> Option<Self> {
        Some(ContextoDoCaminho {
            bvh,
            fontes,
            opcoes: OpcoesCaminho {
                rebatimentos: opcoes.rebatimentos.clamp(1, 8),
                roleta_a_partir_de: opcoes.roleta_a_partir_de.max(1),
                ..opcoes
            },
            largura: largura.max(1),
            altura: altura.max(1),
            gerador: GeradorDeRaios::novo(camera, largura, altura, bvh.origem)?,
        })
    }

    /// O gerador de raios da câmera (para os testes compararem com [`CameraVista::raio_do_pixel`]).
    pub fn gerador(&self) -> &GeradorDeRaios {
        &self.gerador
    }

    /// Uma amostra do pixel `(x, y)`. O sorteio depende só de `(pixel, amostra)`.
    pub fn amostra(&self, x: u32, y: u32, amostra: u32) -> AmostraDoPixel {
        let pixel = y * self.largura + x;
        let sorteio = Sorteio { pixel, amostra };
        let jx = f64::from(sorteio.u(0, DIM_PIXEL_X));
        let jy = f64::from(sorteio.u(0, DIM_PIXEL_Y));
        let Some((o, d)) = self.gerador.raio(f64::from(x) + jx, f64::from(y) + jy) else {
            return AmostraDoPixel::default();
        };
        let Some(a) = self.bvh.interseccao(o, d, LONGE) else {
            // O fundo: o céu (só entra na imagem de inspeção; o da fase A é o dela).
            let direta = if self.opcoes.com_direta {
                self.fontes.ceu.amostrar(d)
            } else {
                [0.0; 3]
            };
            return AmostraDoPixel {
                indireta: [0.0; 3],
                direta,
            };
        };
        let s = self.superficie(&a, d);
        self.caminho(s, negar(d), &sorteio)
    }

    /// A radiância indireta (e, com `com_direta`, a direta) média de `amostras` amostras em um
    /// ponto **qualquer** da cena, olhado da direção `para_o_observador` (unitária, do ponto para
    /// quem olha). `p` está no mundo (`f64`), `normal` do lado do observador, `base` linear. É a
    /// ferramenta dos testes e da bancada para medir a luz em lugares conhecidos, sem montar uma
    /// câmera. Sequencial.
    #[allow(clippy::too_many_arguments)] // os atributos do material, um a um, como na fase A
    pub fn amostrar_ponto(
        &self,
        p: V3,
        normal: V,
        para_o_observador: V,
        base: V,
        rugosidade: f32,
        metalico: f32,
        amostras: u32,
    ) -> AmostraDoPixel {
        let s = Superficie {
            p: self.bvh.para_a_bvh(p),
            n: normalizar(normal),
            base,
            rugosidade,
            metalico,
            emissao: [0.0; 3],
        };
        let wo = normalizar(para_o_observador);
        let (mut ind, mut dir) = ([0.0f32; 3], [0.0f32; 3]);
        for i in 0..amostras {
            let a = self.caminho(
                s,
                wo,
                &Sorteio {
                    pixel: u32::MAX,
                    amostra: i,
                },
            );
            ind = somar(ind, a.indireta);
            dir = somar(dir, a.direta);
        }
        let k = 1.0 / amostras.max(1) as f32;
        AmostraDoPixel {
            indireta: escalar(ind, k),
            direta: escalar(dir, k),
        }
    }

    /// A superfície atingida por `a`, vista por quem vem na direção `d`.
    fn superficie(&self, a: &Acerto, d: V) -> Superficie {
        let tri = &self.bvh.triangulos[a.triangulo as usize];
        let mut n = normalizar(super::vetor::cruz(tri.e1, tri.e2));
        if dot(n, d) > 0.0 {
            n = negar(n);
        }
        let p = [
            tri.v0[0] + a.u * tri.e1[0] + a.v * tri.e2[0],
            tri.v0[1] + a.u * tri.e1[1] + a.v * tri.e2[1],
            tri.v0[2] + a.u * tri.e1[2] + a.v * tri.e2[2],
        ];
        let m = &self.bvh.materiais[tri.aparencia as usize];
        let base = if tri.aparencia == 0 {
            let c = tri.cor.to_le_bytes();
            [
                srgb_para_linear(c[0]),
                srgb_para_linear(c[1]),
                srgb_para_linear(c[2]),
            ]
        } else {
            m.base
        };
        Superficie {
            p,
            n,
            base,
            rugosidade: m.rugosidade,
            metalico: m.metalico,
            emissao: m.emissao,
        }
    }

    fn lobos(&self, s: &Superficie, wo: V) -> Lobos {
        let rug = s.rugosidade.clamp(RUGOSIDADE_MINIMA, 1.0);
        let alfa = rug * rug;
        let metalico = s.metalico.clamp(0.0, 1.0);
        let f0 = [
            0.04 + (s.base[0] - 0.04) * metalico,
            0.04 + (s.base[1] - 0.04) * metalico,
            0.04 + (s.base[2] - 0.04) * metalico,
        ];
        Lobos {
            alfa,
            f0,
            difusa: escalar(s.base, 1.0 - metalico),
            n_v: dot(s.n, wo).max(1e-4),
        }
    }

    /// `f(wo, l)` sem o cosseno: `difusa / π + D · V · F` (a `brdf_direta` do shader da fase A).
    fn brdf(&self, l: V, wo: V, n: V, lb: &Lobos) -> V {
        let n_l = dot(n, l);
        let difusa = escalar(lb.difusa, std::f32::consts::FRAC_1_PI);
        if self.opcoes.so_difuso || n_l <= 0.0 {
            return difusa;
        }
        let h = normalizar(somar(l, wo));
        let n_h = dot(n, h).clamp(0.0, 1.0);
        let v_h = dot(wo, h).clamp(0.0, 1.0);
        let k = d_ggx(n_h, lb.alfa) * visibilidade_de_smith(lb.n_v, n_l, lb.alfa);
        let f = schlick(lb.f0, v_h);
        somar(difusa, escalar(f, k))
    }

    /// O caminho de uma amostra a partir de `s0`, vista na direção `wo0`.
    fn caminho(&self, s0: Superficie, wo0: V, sorteio: &Sorteio) -> AmostraDoPixel {
        let o = &self.opcoes;
        let mut indireta = [0.0f32; 3];
        let mut direta = [0.0f32; 3];
        if o.com_direta {
            direta = somar(s0.emissao, self.luz_direta(&s0, wo0, sorteio, 0));
        }
        let (mut s, mut wo, mut peso) = (s0, wo0, [1.0f32; 3]);
        for k in 1..=o.rebatimentos + 1 {
            // `j` é a superfície de onde o raio `k` sai (0 = o ponto visível).
            let j = k - 1;
            let lb = self.lobos(&s, wo);
            let Some((wi, w)) = self.sortear_direcao(&s, &lb, wo, sorteio, j) else {
                break;
            };
            peso = multiplicar(peso, w);
            if k >= o.roleta_a_partir_de {
                let q = maximo(peso).clamp(0.0, 1.0);
                if q <= 0.0 || sorteio.u(j, DIM_ROLETA) >= q {
                    break;
                }
                peso = escalar(peso, 1.0 / q);
            }
            let origem = somar_escalado(s.p, s.n, self.bvh.vies_mm);
            match self.bvh.interseccao(origem, wi, LONGE) {
                None => {
                    let c = multiplicar(peso, self.fontes.ceu_na_direcao(wi));
                    if k >= 2 {
                        indireta = somar(indireta, c);
                    } else if o.com_direta {
                        direta = somar(direta, c);
                    }
                    break;
                }
                Some(a) => {
                    if k > o.rebatimentos {
                        break;
                    }
                    let y = self.superficie(&a, wi);
                    let wo_y = negar(wi);
                    let luz = somar(y.emissao, self.luz_direta(&y, wo_y, sorteio, k));
                    indireta = somar(indireta, multiplicar(peso, luz));
                    s = y;
                    wo = wo_y;
                }
            }
        }
        AmostraDoPixel {
            indireta: self.sanear(indireta),
            direta: self.sanear(direta),
        }
    }

    /// Zera o que não é número e aplica o teto de brilho.
    fn sanear(&self, c: V) -> V {
        if !finito(c) {
            return [0.0; 3];
        }
        let t = self.opcoes.teto_de_brilho;
        [c[0].clamp(0.0, t), c[1].clamp(0.0, t), c[2].clamp(0.0, t)]
    }

    /// Sorteia a direção de saída (a mistura difuso + GGX) e devolve `(wi, f · cos / pdf)`.
    fn sortear_direcao(
        &self,
        s: &Superficie,
        lb: &Lobos,
        wo: V,
        sorteio: &Sorteio,
        j: u32,
    ) -> Option<(V, V)> {
        let peso_do_especular = if self.opcoes.so_difuso {
            0.0
        } else {
            luminancia(schlick(lb.f0, lb.n_v))
        };
        let peso_do_difuso = luminancia(lb.difusa);
        let ps = if peso_do_especular <= 0.0 {
            0.0
        } else if peso_do_difuso <= 1e-6 {
            1.0
        } else {
            (peso_do_especular / (peso_do_especular + peso_do_difuso)).clamp(0.05, 0.95)
        };
        if ps == 0.0 && peso_do_difuso <= 1e-6 {
            return None;
        }
        let (u1, u2) = (sorteio.u(j, DIM_DIRECAO_U), sorteio.u(j, DIM_DIRECAO_V));
        let wi = if sorteio.u(j, DIM_LOBO) < ps {
            let h = meio_vetor_ggx(s.n, lb.alfa, u1, u2);
            let v_h = dot(wo, h);
            if v_h <= 0.0 {
                return None;
            }
            somar_escalado(negar(wo), h, 2.0 * v_h)
        } else {
            do_espaco_tangente(cosseno_no_hemisferio(u1, u2), s.n)
        };
        let n_l = dot(s.n, wi);
        if n_l <= 1e-6 {
            return None;
        }
        let h = normalizar(somar(wi, wo));
        let pdf_especular =
            densidade_da_ggx(dot(s.n, h).clamp(0.0, 1.0), dot(wo, h).max(1e-6), lb.alfa);
        let pdf = ps * pdf_especular + (1.0 - ps) * densidade_do_cosseno(n_l);
        if pdf <= 1e-12 {
            return None;
        }
        let f = self.brdf(wi, wo, s.n, lb);
        let w = escalar(f, n_l / pdf);
        finito(w).then_some((wi, w))
    }

    /// A luz **direta** em `s` que vai para `wo`: o sol e uma luz artificial, com raio de sombra.
    /// `j` é o índice da superfície (para o sorteio).
    fn luz_direta(&self, s: &Superficie, wo: V, sorteio: &Sorteio, j: u32) -> V {
        let lb = self.lobos(s, wo);
        let mut total = [0.0f32; 3];
        let origem = somar_escalado(s.p, s.n, self.bvh.vies_mm);
        if let Some(sol) = &self.fontes.sol {
            let l = dentro_do_cone(
                sol.direcao,
                sol.cos_raio,
                sorteio.u(j, DIM_SOL_U),
                sorteio.u(j, DIM_SOL_V),
            );
            let n_l = dot(s.n, l);
            if n_l > 0.0 && !self.bvh.ocluido(origem, l, LONGE) {
                total = somar(
                    total,
                    multiplicar(self.brdf(l, wo, s.n, &lb), escalar(sol.lux, n_l)),
                );
            }
        }
        if !self.fontes.luzes.is_empty() {
            total = somar(total, self.luz_artificial(s, wo, &lb, origem, sorteio, j));
        }
        total
    }

    /// Escolhe uma das luzes artificiais (probabilidade ∝ a contribuição sem sombra), sorteia um
    /// ponto nela e soma a contribuição, dividida pela probabilidade de ter sido escolhida.
    fn luz_artificial(
        &self,
        s: &Superficie,
        wo: V,
        lb: &Lobos,
        origem: V,
        sorteio: &Sorteio,
        j: u32,
    ) -> V {
        let luzes = &self.fontes.luzes;
        let mut soma = 0.0f32;
        // Soma acumulada dos pesos (até 1024 luzes: 4 KiB na pilha).
        let mut acumulado = [0.0f32; crate::realista::luzes::MAX_LUZES];
        for (k, l) in luzes.iter().enumerate() {
            soma += peso_da_luz(l, s.p);
            acumulado[k] = soma;
        }
        if soma <= 0.0 {
            return [0.0; 3];
        }
        let alvo = sorteio.u(j, DIM_LUZ) * soma;
        let mut escolhida = luzes.len() - 1;
        for (k, &a) in acumulado.iter().enumerate() {
            if a > alvo {
                escolhida = k;
                break;
            }
        }
        // Se a última tem peso nulo (o arredondamento deixou `alvo` passar), anda para trás.
        while escolhida > 0 && peso_da_luz(&luzes[escolhida], s.p) <= 0.0 {
            escolhida -= 1;
        }
        let peso = peso_da_luz(&luzes[escolhida], s.p);
        if peso <= 0.0 {
            return [0.0; 3];
        }
        let p_escolha = peso / soma;
        let Some((l, distancia, lux)) = amostrar_luz(
            &luzes[escolhida],
            s.p,
            sorteio.u(j, DIM_LUZ_U),
            sorteio.u(j, DIM_LUZ_V),
        ) else {
            return [0.0; 3];
        };
        let n_l = dot(s.n, l);
        if n_l <= 0.0 {
            return [0.0; 3];
        }
        // O raio de sombra pára um pouco antes da luz.
        let t_max = (distancia * (1.0 - 1e-4) - self.bvh.vies_mm).max(0.0);
        if t_max <= 0.0 || self.bvh.ocluido(origem, l, t_max) {
            return [0.0; 3];
        }
        escalar(
            multiplicar(self.brdf(l, wo, s.n, lb), escalar(lux, n_l)),
            1.0 / p_escolha,
        )
    }
}

/// `V` de Smith correlacionada (a `v_smith_correlacionada` do shader).
#[inline(always)]
fn visibilidade_de_smith(n_v: f32, n_l: f32, alfa: f32) -> f32 {
    let a2 = alfa * alfa;
    let gv = n_l * (n_v * n_v * (1.0 - a2) + a2).sqrt();
    let gl = n_v * (n_l * n_l * (1.0 - a2) + a2).sqrt();
    0.5 / (gv + gl).max(1e-5)
}

/// Fresnel de Schlick.
#[inline(always)]
fn schlick(f0: V, v_h: f32) -> V {
    let f = (1.0 - v_h).powi(5);
    [
        f0[0] + (1.0 - f0[0]) * f,
        f0[1] + (1.0 - f0[1]) * f,
        f0[2] + (1.0 - f0[2]) * f,
    ]
}

/// A janela de alcance da fase A: a luz some suavemente nos últimos 20 % do alcance.
#[inline(always)]
fn janela_de_alcance(d: f32, alcance: f32) -> f32 {
    let t = ((1.0 - d / alcance.max(1.0)) / 0.2).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A rampa do cone de um spot (a `smoothstep` do shader entre o cosseno de corte e o interno).
#[inline(always)]
fn rampa_do_cone(c: f32, corte: f32, interno: f32) -> f32 {
    let t = ((c - corte) / (interno - corte).max(1e-4)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// O peso de escolha de uma luz para o ponto `p`: a iluminância estimada sem sombra e sem o
/// cosseno do receptor. Positivo exatamente onde a luz pode contribuir (a fita usa o ponto mais
/// perto do segmento, que tem a janela maior e o cone mais aberto).
fn peso_da_luz(l: &LuzDaTabela, p: V) -> f32 {
    let [t0, t1, t2, t3] = l;
    let pos = [t0[0], t0[1], t0[2]];
    let intensidade = luminancia([t1[0], t1[1], t1[2]]);
    let tipo = (t0[3] + 0.5) as i32;
    match tipo {
        2 => {
            let comp = t2[3];
            let u = [t3[0], t3[1], t3[2]];
            let w = sub(pos, p);
            let s = (-dot(w, u)).clamp(0.0, comp);
            let perto = somar_escalado(w, u, s);
            let d = super::vetor::comprimento(perto).max(B_MINIMO_FITA);
            let janela = janela_de_alcance(d, t1[3] + 0.5 * comp);
            intensidade * (comp / 1000.0) * janela / (d * d * 1e-6)
        }
        _ => {
            let para_luz = sub(pos, p);
            let d = super::vetor::comprimento(para_luz).max(DISTANCIA_MINIMA_DA_LUZ_MM);
            let mut cone = 1.0;
            if tipo == 1 {
                let c = dot(negar(escalar(para_luz, 1.0 / d)), [t2[0], t2[1], t2[2]]);
                if c <= t2[3] {
                    return 0.0;
                }
                cone = rampa_do_cone(c, t2[3], t3[0]);
            }
            intensidade * cone * janela_de_alcance(d, t1[3]) / (d * d * 1e-6)
        }
    }
}

/// Um ponto da luz `l` visto de `p`: `(direção para a luz, distância até ela, iluminância
/// perpendicular em lux por canal)`. A fita sorteia um ponto do segmento com `u1`; as outras
/// luzes não sorteiam nada.
fn amostrar_luz(l: &LuzDaTabela, p: V, u1: f32, _u2: f32) -> Option<(V, f32, V)> {
    let [t0, t1, t2, t3] = l;
    let pos = [t0[0], t0[1], t0[2]];
    let cor = [t1[0], t1[1], t1[2]];
    let tipo = (t0[3] + 0.5) as i32;
    if tipo == 2 {
        let comp = t2[3];
        let u = [t3[0], t3[1], t3[2]];
        let e = [t2[0], t2[1], t2[2]];
        // A janela vem do ponto mais perto do segmento (a do shader).
        let w = sub(pos, p);
        let s_perto = (-dot(w, u)).clamp(0.0, comp);
        let d_perto = super::vetor::comprimento(somar_escalado(w, u, s_perto)).max(B_MINIMO_FITA);
        let janela = janela_de_alcance(d_perto, t1[3] + 0.5 * comp);
        if janela <= 0.0 {
            return None;
        }
        let ponto = somar_escalado(pos, u, u1 * comp);
        let delta = sub(ponto, p);
        let dist = super::vetor::comprimento(delta);
        if dist < 1e-3 {
            return None;
        }
        let l_dir = escalar(delta, 1.0 / dist);
        let cos_e = dot(e, negar(l_dir));
        if cos_e <= 0.0 {
            return None;
        }
        let r = dist.max(B_MINIMO_FITA);
        // dE = J0 · cos θ_e · dl / r²: `dl` em mm e `r` em mm dão 1/mm; ×1000 dá 1/m.
        let k = cos_e * comp * 1000.0 * janela / (r * r);
        return Some((l_dir, dist, escalar(cor, k)));
    }
    let para_luz = sub(pos, p);
    let dist = super::vetor::comprimento(para_luz);
    if dist < 1e-3 {
        return None;
    }
    let d = dist.max(DISTANCIA_MINIMA_DA_LUZ_MM);
    let l_dir = escalar(para_luz, 1.0 / dist);
    let mut cone = 1.0;
    if tipo == 1 {
        let c = dot(negar(l_dir), [t2[0], t2[1], t2[2]]);
        if c <= t2[3] {
            return None;
        }
        cone = rampa_do_cone(c, t2[3], t3[0]);
    }
    let k = cone * janela_de_alcance(d, t1[3]) / (d * d * 1e-6);
    (k > 0.0).then(|| (l_dir, dist, escalar(cor, k)))
}
