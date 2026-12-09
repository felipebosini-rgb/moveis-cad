//! O caminho de luz de referência (CPU): para cada pixel, o raio da câmera até o ponto visível e,
//! dali, o rebatimento da luz.
//!
//! # O que se calcula
//!
//! Cada amostra de um pixel devolve **canais separados** (a composição, que decide como somá-los
//! numa imagem, está em [`super::composicao`] e pode ser trocada sem mexer aqui):
//!
//! - [`indireta`](AmostraDoPixel::indireta): a luz que o ponto visível recebe **depois de ter
//!   batido em pelo menos uma outra superfície**, vezes a BRDF dele. Não tem a luz direta do ponto
//!   visível (sol e luzes artificiais: são da fase A) nem o céu que ele vê direto (vai no canal
//!   seguinte).
//! - [`ceu_visivel`](AmostraDoPixel::ceu_visivel): o céu que o ponto visível recebe **diretamente**,
//!   com oclusão: o raio sorteado pelo hemisfério (cosseno ou GGX) que escapa da cena sem bater em
//!   nada. É o que a fase A aproxima, sem oclusão, pela luz de ambiente (SH × `intensidade_ceu` ×
//!   AO, mais a cubemap especular): ver "O céu" abaixo.
//! - [`direta`](AmostraDoPixel::direta), só com [`OpcoesCaminho::com_direta`] e **só para a imagem
//!   de inspeção da CPU**: a emissão do ponto visível e a luz direta dele (sol e luzes artificiais,
//!   com raio de sombra), mais o céu do fundo nos pixels que não acertam nada. Não é a luz direta
//!   da fase A (essa é a da GPU, com sombras em cascata e GTAO).
//!
//! Um caminho `x0 → y1 → y2 → y3` (até [`OpcoesCaminho::rebatimentos`] superfícies `y`) soma, para
//! cada `y_k` atingido por um raio sorteado a partir da superfície anterior, na **indireta**:
//!
//! - a **emissão** de `y_k`: é a luz **direta de um emissor** vista por `x0` por um rebatimento (a
//!   fase A não ilumina com emissão), mas conta aqui, na indireta, por ser luz que chega a `x0`
//!   vinda de outra superfície. Cuidado: uma luminária com malha emissiva **e** uma
//!   [`Luz`](crate::realista::luzes::Luz) no mesmo lugar conta **duas vezes** (a `Luz` ilumina a
//!   cena toda e a malha emissiva, por sorteio, também);
//! - a luz **direta** em `y_k`: o sol (um ponto sorteado no disco, com raio de sombra) e uma luz
//!   artificial (escolhida entre as da cena com probabilidade proporcional à contribuição
//!   estimada, com raio de sombra; pontual, spot e fita, com as mesmas fórmulas e o mesmo alcance
//!   da fase A);
//! - o **céu** que o raio sorteado de `y_k` enxerga ao escapar da cena (a partir do rebatimento 2:
//!   o do primeiro raio, o que sai de `x0`, é o `ceu_visivel`). Um raio a mais, depois de `y3`, só
//!   confere o céu.
//!
//! Tudo ponderado por `f · cos / pdf` (a BRDF da fase A, ver abaixo) e pela **roleta russa** a
//! partir do 2º rebatimento (sobrevive com probabilidade `min(1, maior canal do peso)`; o peso é
//! dividido por ela, então não há viés). É uma estimativa **não enviesada** de um caminho de
//! no máximo `rebatimentos + 1` segmentos: a luz de ordem maior que isso é cortada (energia a menos,
//! nunca a mais).
//!
//! # O céu
//!
//! O céu que o caminho traça é **físico**: a radiância da tabela do céu, **sem** o fator
//! `intensidade_ceu` das opções. Aquele fator é a compensação que a fase A aplica à luz de ambiente
//! **por não ter iluminação global** (a cozinha usa 0,35); aplicá-lo ao céu traçado de verdade
//! (com oclusão) tiraria ~65 % da luz que entra pela janela. E a luz de ambiente da fase A, que não
//! tem oclusão, já ilumina o interior com o céu: somar a indireta a ela contaria o céu duas vezes.
//! Por isso `ceu_visivel` e `indireta` saem em canais separados e a composição troca o ambiente da
//! fase A por eles quando a luz indireta está ligada (ver [`super::composicao`]).
//!
//! # A BRDF
//!
//! A do shader da fase A (`brdf_direta`), com **um** acréscimo (B3b, conservação de energia): o
//! difuso leva `1 − F(n·v)`, o Fresnel de Schlick do ângulo de saída, por canal (a fase A não faz
//! isso; ver a especificação). `f = difusa · (1 − F(n·v)) / π + D · V · F`, com `D` a GGX
//! (`alfa = rugosidade²`, `D` com `alfa²`), `V` a visibilidade de Smith correlacionada e `F` o
//! Schlick, `f0 = mix(0,04; cor; metálico)`, `difusa = cor · (1 − metálico)` e a rugosidade
//! limitada a [0,045; 1]. A direção é sorteada por uma **mistura**: com probabilidade `ps` o
//! meio-vetor da GGX, senão o cosseno; o peso usa a densidade da mistura (as duas), então os dois
//! lobos entram sem viés. As duas faces valem (a normal olha sempre para o lado de onde a luz
//! chega) e a normal é a da face (sombreamento chapado, como a fase A).
//!
//! # Vidro e espelho
//!
//! O **vidro** (B3b) está na BVH, marcado no material, e a luz o **atravessa sem refração**
//! multiplicada pela transmissão dele (`transparência × cor × (1 − F(θ))`, a de `avalia_vidro` da
//! fase A): os raios de rebatimento ([`BvhPlana::atravessar`]) e os de sombra do sol e das luzes
//! ([`BvhPlana::sombra`]) que cruzam uma vidraça valem a transmissão dela e seguem. O raio
//! **primário** (o do G-buffer na vista, o da câmera aqui) ignora o vidro: a fase A o redesenha por
//! cima da imagem composta, com a transmissão dela. **Não** há o reflexo do vidro na luz indireta
//! (a metade `F` do Fresnel some, o que dá energia a menos, nunca a mais) nem a sombra da vidraça na
//! luz direta da fase A. O espelho é metal liso (ver [`MaterialPlano`](super::bvh::MaterialPlano)).
//!
//! # Reservatório com visibilidade (B3b)
//!
//! A luz artificial de cada superfície é escolhida por **reservatório** (uma passada, um
//! [`peso_da_luz`] por luz). Dois acréscimos do B3b, ambos **sem viés**:
//!
//! 1. o peso leva o **cosseno do receptor**: uma luz atrás do plano da superfície pesa 0 (a
//!    contribuição dela seria 0, então não se gasta a escolha);
//! 2. [`OpcoesCaminho::candidatos_de_luz`] `M > 1` sorteia `M` candidatos, lança o raio de sombra de
//!    cada um e fica com um dos **visíveis** (probabilidade ∝ a luminância da transmissão `τ`),
//!    multiplicando a contribuição por `(Σ τ / M) / τ_y` (reamostragem por importância com alvo
//!    `peso · τ`). Com `M = 1` é a escolha de antes.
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
    DIM_DIRECAO_U, DIM_DIRECAO_V, DIM_LOBO, DIM_LUZ, DIM_LUZ_V, DIM_PIXEL_X, DIM_PIXEL_Y,
    DIM_ROLETA, DIM_SOL_U, DIM_SOL_V, Sorteio, cosseno_no_hemisferio, densidade_da_ggx,
    densidade_do_cosseno, dentro_do_cone, dim_da_escolha, dim_do_ponto_da_luz, meio_vetor_ggx,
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
    /// Calcula também a luz **direta** no ponto visível (sol, luzes e emissão; e o céu do fundo nos
    /// pixels que não acertam nada), para a imagem de inspeção da CPU ([`super::composicao`]): não é
    /// a luz direta da fase A (essa é a da GPU, com sombras em cascata e GTAO).
    pub com_direta: bool,
    /// Teto de brilho (B3b), em cd/m² de **luminância**, da contribuição de cada caminho a partir do
    /// **2º rebatimento** (`k ≥ 2`: a luz que chega por dois ou mais rebatimentos de BRDF
    /// sorteados, ver [`limitar`](ContextoDoCaminho)). Doma os "vagalumes" (um metal liso com sol: a
    /// luz do sol refletida por um GGX quase espelho, de densidade enorme e probabilidade
    /// minúscula). Acima do teto a contribuição é **escalada** até a luminância dele (a cor não
    /// muda); abaixo, nada muda. É um **viés para baixo**, assumido: a energia que os caminhos
    /// raríssimos e fortes carregariam se perde. `None` = sem teto (a referência sem viés).
    /// Padrão: [`TETO_DE_BRILHO_PADRAO`], justificado por medida (ver a especificação).
    pub teto_de_brilho: Option<f32>,
    /// A partir de que raio de rebatimento `k` o teto vale (1 = também a luz de um rebatimento só,
    /// o sol refletido por um metal liso visto de uma superfície difusa; 2 = só a de dois ou mais,
    /// o padrão do B3b). O raio `k` é o `k`-ésimo sorteado pela BRDF a partir do ponto visível.
    pub teto_a_partir_do_rebatimento: u32,
    /// Candidatos da escolha da luz artificial (B3b, "reservatório com visibilidade"): quantas luzes
    /// (com repetição) o ponto sorteia, cada uma com o seu raio de sombra, antes de ficar com uma
    /// **visível**. 1 = a escolha de antes (um candidato, um raio de sombra); mais candidatos gastam
    /// mais raios de sombra por superfície e tiram o ruído de uma luz forte escondida (a oclusão
    /// entra no peso: ver [`escolher_luzes_do_ponto`] e "Reservatório com visibilidade" no módulo).
    /// Entre 1 e [`CANDIDATOS_DE_LUZ_MAXIMOS`]. Padrão: [`CANDIDATOS_DE_LUZ_PADRAO`].
    pub candidatos_de_luz: u32,
}

/// O máximo de [`OpcoesCaminho::candidatos_de_luz`] (o WGSL guarda este número de candidatos).
pub const CANDIDATOS_DE_LUZ_MAXIMOS: u32 = 4;
/// O padrão de [`OpcoesCaminho::candidatos_de_luz`], justificado por medida (ver "B3b" na
/// especificação).
pub const CANDIDATOS_DE_LUZ_PADRAO: u32 = 1;

/// O teto de brilho padrão (cd/m² de luminância) de [`OpcoesCaminho::teto_de_brilho`]: 10⁸, ~3 000
/// vezes o brilho de uma superfície branca iluminada de frente pelo sol (~3 × 10⁴ cd/m²). Medido com
/// o método **pareado** (a mesma amostra com e sem teto, 512 conjuntos de 32 amostras; ver "B3b" e
/// "Correções da revisão do PR 67" na especificação): não toca em nada da cozinha nem do metal
/// semi-liso (rugosidade 0,25); perde **1,9 %** da luz média no espelho da BVH (rugosidade 0,08) e
/// **10 %** no metal de rugosidade 0,05, onde a luz cortada existe de verdade (a mancha de sol que o
/// espelho cria no piso e que rebate para a sala). Os tetos menores (10⁷, 10⁶) tiram 13 a 16 % no
/// mesmo metal e quase nada a mais de ruído. O teto **não** doma os vagalumes de `k = 1` (o sol no
/// espelho visto de um difuso), que seguem como o ruído dominante dessas cenas.
pub const TETO_DE_BRILHO_PADRAO: f32 = 1.0e8;

impl Default for OpcoesCaminho {
    fn default() -> Self {
        OpcoesCaminho {
            rebatimentos: 3,
            roleta_a_partir_de: 2,
            so_difuso: false,
            com_direta: false,
            teto_de_brilho: Some(TETO_DE_BRILHO_PADRAO),
            teto_a_partir_do_rebatimento: 2,
            candidatos_de_luz: CANDIDATOS_DE_LUZ_PADRAO,
        }
    }
}

/// O valor de uma amostra de um pixel, em canais (cd/m², sem exposição). Ver "O que se calcula"
/// no [módulo](self).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AmostraDoPixel {
    /// O rebatimento: a luz que chega depois de bater em outra superfície.
    pub indireta: V,
    /// O céu que o ponto visível recebe diretamente (com oclusão).
    pub ceu_visivel: V,
    /// Só com [`OpcoesCaminho::com_direta`] (a imagem de inspeção da CPU).
    pub direta: V,
    /// Algum dos canais não era um número finito e foi zerado (ver o contador de amostras
    /// inválidas do [`Acumulador`](super::acumulador::Acumulador)).
    pub invalida: bool,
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
    /// Normal de **sombreamento**, do lado de onde a luz chega (no G-buffer, a com relevo).
    n: V,
    /// Normal **geométrica** (a do triângulo), do mesmo lado: dá o viés da origem dos raios (B3b,
    /// M6). Igual a `n` nos pontos da BVH (a normal de sombreamento deles é a do triângulo).
    ng: V,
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
        // O raio primário atravessa o vidro sem multiplicar: a fase A o redesenha por cima.
        let Some(a) = self.bvh.atravessar(o, d, LONGE, false).0 else {
            // O fundo: o céu físico (só entra na imagem de inspeção; o da fase A é o dela).
            let direta = if self.opcoes.com_direta {
                self.fontes.ceu.amostrar(d)
            } else {
                [0.0; 3]
            };
            return AmostraDoPixel {
                direta,
                ..AmostraDoPixel::default()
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
        let (mut ind, mut dir, mut ceu) = ([0.0f32; 3], [0.0f32; 3], [0.0f32; 3]);
        let mut invalida = false;
        for i in 0..amostras {
            let a =
                self.amostra_do_ponto(p, normal, para_o_observador, base, rugosidade, metalico, i);
            ind = somar(ind, a.indireta);
            dir = somar(dir, a.direta);
            ceu = somar(ceu, a.ceu_visivel);
            invalida |= a.invalida;
        }
        let k = 1.0 / amostras.max(1) as f32;
        AmostraDoPixel {
            indireta: escalar(ind, k),
            ceu_visivel: escalar(ceu, k),
            direta: escalar(dir, k),
            invalida,
        }
    }

    /// **Uma** amostra (a de índice `amostra`) do ponto de [`amostrar_ponto`](Self::amostrar_ponto):
    /// para medir a variância por amostra e a média de muitas amostras diferentes.
    #[allow(clippy::too_many_arguments)] // os atributos do material, um a um, como na fase A
    pub fn amostra_do_ponto(
        &self,
        p: V3,
        normal: V,
        para_o_observador: V,
        base: V,
        rugosidade: f32,
        metalico: f32,
        amostra: u32,
    ) -> AmostraDoPixel {
        self.amostra_do_ponto_com_relevo(
            p,
            normal,
            normal,
            para_o_observador,
            base,
            rugosidade,
            metalico,
            amostra,
        )
    }

    /// Como [`amostra_do_ponto`](Self::amostra_do_ponto), com a normal **geométrica** (o lado e o
    /// viés da origem dos raios) separada da de **sombreamento** (`normal`, a com o relevo): o que o
    /// G-buffer da vista tem (B3b, M6). A geométrica é virada para o lado de `para_o_observador`
    /// (como a GPU) e a de sombreamento para o lado da geométrica (m5 da revisão do PR 67).
    #[allow(clippy::too_many_arguments)] // os atributos do material, um a um, como na fase A
    pub fn amostra_do_ponto_com_relevo(
        &self,
        p: V3,
        normal_geometrica: V,
        normal: V,
        para_o_observador: V,
        base: V,
        rugosidade: f32,
        metalico: f32,
        amostra: u32,
    ) -> AmostraDoPixel {
        // Como o compute da GPU (`caminho_gbuffer`): a geométrica é virada para o lado de quem olha
        // e a de sombreamento para o lado da geométrica.
        let wo = normalizar(para_o_observador);
        let mut ng = normalizar(normal_geometrica);
        if dot(ng, wo) < 0.0 {
            ng = negar(ng);
        }
        let mut n = normalizar(normal);
        if dot(n, ng) < 0.0 {
            n = negar(n);
        }
        let s = Superficie {
            p: self.bvh.para_a_bvh(p),
            n,
            ng,
            base,
            rugosidade,
            metalico,
            emissao: [0.0; 3],
        };
        self.caminho(
            s,
            normalizar(para_o_observador),
            &Sorteio {
                pixel: u32::MAX,
                amostra,
            },
        )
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
            ng: n,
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
        let n_v = dot(s.n, wo).max(1e-4);
        let mut difusa = escalar(s.base, 1.0 - metalico);
        if !self.opcoes.so_difuso {
            // Conservação de energia (B3b): o que o especular reflete não vai para o difuso. O
            // difuso leva `1 − F(n·v)` (o Fresnel de Schlick do ângulo de saída, por canal), e o
            // albedo direcional `∫ f · cos dω` fica ≤ 1 em todos os ângulos e rugosidades (o
            // máximo medido é 1,0001). A fase A não faz isso (ver a especificação, B3b).
            let f = schlick(f0, n_v);
            difusa = [
                difusa[0] * (1.0 - f[0]),
                difusa[1] * (1.0 - f[1]),
                difusa[2] * (1.0 - f[2]),
            ];
        }
        Lobos {
            alfa,
            f0,
            difusa,
            n_v,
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
        let mut ceu_visivel = [0.0f32; 3];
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
            let origem = somar_escalado(s.p, s.ng, self.bvh.vies_mm);
            // O vidro no caminho do raio multiplica o peso (a transmissão de cada vidraça).
            let (acerto, transmissao) = self.bvh.atravessar(origem, wi, LONGE, true);
            peso = multiplicar(peso, transmissao);
            match acerto {
                None => {
                    // O céu físico (sem `intensidade_ceu`). O raio 1 sai do ponto visível: é o céu
                    // que ele vê direto (canal próprio). Os seguintes são rebatimento.
                    let c = multiplicar(peso, self.fontes.ceu_na_direcao(wi));
                    if k >= 2 {
                        indireta = somar(indireta, self.limitar(c, k));
                    } else {
                        ceu_visivel = somar(ceu_visivel, c);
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
                    let c = multiplicar(peso, luz);
                    indireta = somar(indireta, self.limitar(c, k));
                    s = y;
                    wo = wo_y;
                }
            }
        }
        let mut invalida = false;
        AmostraDoPixel {
            indireta: self.sanear(indireta, &mut invalida),
            ceu_visivel: self.sanear(ceu_visivel, &mut invalida),
            direta: self.sanear(direta, &mut invalida),
            invalida,
        }
    }

    /// O teto de brilho ([`OpcoesCaminho::teto_de_brilho`]) de uma contribuição do raio `k` (vale
    /// a partir de `teto_a_partir_do_rebatimento`, 2 por padrão): acima
    /// do teto, escala a cor até a luminância dele (mesma cor, menos brilho). Um valor que não é
    /// número passa intacto (o `sanear` o conta e o zera). O WGSL repete a conta (`limitar`).
    fn limitar(&self, c: V, k: u32) -> V {
        let Some(teto) = self.opcoes.teto_de_brilho else {
            return c;
        };
        if k < self.opcoes.teto_a_partir_do_rebatimento {
            return c;
        }
        let l = luminancia(c);
        if l > teto { escalar(c, teto / l) } else { c }
    }

    /// Zera o que não é número (e marca `invalida`: é contado, não escondido) e o que é negativo.
    fn sanear(&self, c: V, invalida: &mut bool) -> V {
        if !finito(c) {
            *invalida = true;
            return [0.0; 3];
        }
        [c[0].max(0.0), c[1].max(0.0), c[2].max(0.0)]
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
        let origem = somar_escalado(s.p, s.ng, self.bvh.vies_mm);
        if let Some(sol) = &self.fontes.sol {
            let l = dentro_do_cone(
                sol.direcao,
                sol.cos_raio,
                sorteio.u(j, DIM_SOL_U),
                sorteio.u(j, DIM_SOL_V),
            );
            let n_l = dot(s.n, l);
            if n_l > 0.0 {
                // A transmissão das vidraças entre o ponto e o sol (0 se há algo opaco).
                let t = self.bvh.sombra(origem, l, LONGE);
                if t != [0.0; 3] {
                    total = somar(
                        total,
                        multiplicar(
                            multiplicar(self.brdf(l, wo, s.n, &lb), escalar(sol.lux, n_l)),
                            t,
                        ),
                    );
                }
            }
        }
        if !self.fontes.luzes.is_empty() {
            total = somar(total, self.luz_artificial(s, wo, &lb, origem, sorteio, j));
        }
        total
    }

    /// A luz **artificial** em `s` (B3b: reservatório com visibilidade). Sorteia
    /// [`OpcoesCaminho::candidatos_de_luz`] candidatos (uma luz e um ponto nela cada um, com
    /// probabilidade ∝ [`peso_da_luz`], que já leva o cosseno do receptor), lança o raio de sombra de
    /// cada um (o vidro atenua) e fica com **um dos visíveis**, com probabilidade ∝ a luminância da
    /// transmissão `τ`. É a reamostragem por importância (RIS) com alvo `peso · τ`: a contribuição
    /// do escolhido `y`, dividida pela chance de ter sido sorteado como candidato, vale
    /// `f · L · cos · T / p_y`, e o fator `(Σ τ / M) / τ_y` corrige a escolha entre os visíveis, de
    /// modo que a média é a mesma da escolha de um só candidato (**não viesada**) e a variância
    /// cai quando uma luz forte está escondida. Com `M = 1` a conta é a de antes (o fator vale 1).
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
        let m = self
            .opcoes
            .candidatos_de_luz
            .clamp(1, CANDIDATOS_DE_LUZ_MAXIMOS) as usize;
        let (escolhidas, soma) = escolher_luzes_do_ponto(luzes, s.p, s.n, sorteio, j, m);
        // Os candidatos visíveis: (luz, contribuição já com a transmissão e o 1/p, τ).
        let mut candidatos: [Option<(usize, V, f32)>; CANDIDATOS_DE_LUZ_MAXIMOS as usize] =
            [None; CANDIDATOS_DE_LUZ_MAXIMOS as usize];
        for c in 0..m {
            let Some((k, peso)) = escolhidas[c] else {
                continue;
            };
            // Uma luz pontual ou spot repetida entre os candidatos tem o mesmo raio de sombra: o
            // resultado do primeiro é reaproveitado (a fita sorteia um ponto por candidato).
            if (luzes[k][0][3] + 0.5) as i32 != 2
                && let Some(antes) = (0..c).find(|&a| escolhidas[a].is_some_and(|(ka, _)| ka == k))
            {
                candidatos[c] = candidatos[antes];
                continue;
            }
            let p_escolha = peso / soma;
            let Some((l, distancia, lux)) = amostrar_luz(
                &luzes[k],
                s.p,
                sorteio.u(j, dim_do_ponto_da_luz(c as u32)),
                sorteio.u(j, DIM_LUZ_V),
            ) else {
                continue;
            };
            let n_l = dot(s.n, l);
            if n_l <= 0.0 {
                continue;
            }
            // O raio de sombra pára um pouco antes da luz.
            let t_max = (distancia * (1.0 - 1e-4) - self.bvh.vies_mm).max(0.0);
            if t_max <= 0.0 {
                continue;
            }
            let t = self.bvh.sombra(origem, l, t_max);
            let tau = luminancia(t);
            if tau <= 0.0 {
                continue;
            }
            let valor = escalar(
                multiplicar(multiplicar(self.brdf(l, wo, s.n, lb), escalar(lux, n_l)), t),
                1.0 / p_escolha,
            );
            candidatos[c] = Some((k, valor, tau));
        }
        let soma_tau: f32 = candidatos.iter().flatten().map(|c| c.2).sum();
        if soma_tau <= 0.0 {
            return [0.0; 3];
        }
        // O escolhido entre os visíveis, com probabilidade ∝ τ (só se há mais de um candidato).
        let mut y = candidatos.iter().flatten().next().expect("há um visível");
        if m > 1 {
            let alvo = sorteio.u(j, DIM_LUZ) * soma_tau;
            let mut acumulado = 0.0;
            for c in candidatos.iter().flatten() {
                acumulado += c.2;
                y = c;
                if alvo < acumulado {
                    break;
                }
            }
        }
        escalar(y.1, (soma_tau / m as f32) / y.2)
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

/// Escolhe uma entre `n` luzes por **reservatório**, numa passada só e sem vetor de pesos (B3):
/// `peso(k)` é chamado **uma vez** por luz, e `u(k)` é o número em `[0, 1)` da luz `k` (a dimensão
/// `DIM_LUZ_ESCOLHA + k`). A luz `k` com peso `p > 0` toma o lugar da escolhida quando
/// `u(k) · (soma até k) < p`, isto é, com probabilidade `p / (soma até k)`; a chance final de cada
/// luz é `peso / soma total`, a da escolha em duas passadas do B2. Devolve `(índice, peso, soma
/// total)`, ou `None` se nenhuma luz tem peso positivo. O WGSL repete as mesmas contas.
pub fn escolher_luz(
    n: usize,
    mut peso: impl FnMut(usize) -> f32,
    u: impl Fn(usize) -> f32,
) -> Option<(usize, f32, f32)> {
    let (mut soma, mut escolhida) = (0.0f32, None);
    for k in 0..n {
        let p = peso(k);
        if p > 0.0 {
            soma += p;
            if u(k) * soma < p {
                escolhida = Some((k, p));
            }
        }
    }
    escolhida.map(|(k, p)| (k, p, soma))
}

/// A escolha de luz de `luz_artificial` com **um** candidato: [`escolher_luz`] com o peso de cada
/// luz no ponto `p` de normal `n` ([`peso_da_luz`]) e o número `DIM_LUZ_ESCOLHA + k` do sorteio do
/// passo `j` (o que o WGSL repete em `escolher_a_luz`). À parte para os testes compararem a escolha
/// **real** da CPU (as dimensões do sorteio incluídas) com a da GPU.
pub fn escolher_luz_do_ponto(
    luzes: &[LuzDaTabela],
    p: V,
    n: V,
    sorteio: &Sorteio,
    j: u32,
) -> Option<(usize, f32, f32)> {
    let (e, soma) = escolher_luzes_do_ponto(luzes, p, n, sorteio, j, 1);
    e[0].map(|(k, peso)| (k, peso, soma))
}

/// A escolha de `candidatos` luzes (com repetição) numa passada só: um [`peso_da_luz`] por luz, e
/// para cada candidato `c` o número `dim_da_escolha(c, k)` da luz `k` (o candidato 0 usa
/// `DIM_LUZ_ESCOLHA + k`, como a escolha de um só). Devolve, por candidato, `(luz, peso)`, e a soma
/// dos pesos (a mesma para todos).
pub fn escolher_luzes_do_ponto(
    luzes: &[LuzDaTabela],
    p: V,
    n: V,
    sorteio: &Sorteio,
    j: u32,
    candidatos: usize,
) -> (
    [Option<(usize, f32)>; CANDIDATOS_DE_LUZ_MAXIMOS as usize],
    f32,
) {
    let mut escolhidas = [None; CANDIDATOS_DE_LUZ_MAXIMOS as usize];
    let mut soma = 0.0f32;
    for (k, luz) in luzes.iter().enumerate() {
        let pk = peso_da_luz(luz, p, n);
        if pk > 0.0 {
            soma += pk;
            for (c, e) in escolhidas.iter_mut().enumerate().take(candidatos) {
                if sorteio.u(j, dim_da_escolha(c as u32, k as u32)) * soma < pk {
                    *e = Some((k, pk));
                }
            }
        }
    }
    (escolhidas, soma)
}

/// O peso de escolha de uma luz para o ponto `p` de normal `n`: a iluminância estimada **sem sombra**
/// e **com o cosseno do receptor** (B3b). Positivo exatamente onde a luz pode contribuir: uma luz
/// **atrás do plano do receptor** (`n · l ≤ 0`; na fita, as duas pontas atrás) tem peso 0, e a
/// escolha não a gasta (a contribuição dela seria zero de qualquer jeito, então o estimador segue
/// não viesado). A fita usa o ponto mais perto do segmento para a distância e a janela e o maior
/// cosseno entre as pontas e o meio para o receptor.
pub fn peso_da_luz(l: &LuzDaTabela, p: V, n: V) -> f32 {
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
            // O cosseno do receptor: o maior entre as pontas e o meio (positivo se alguma parte do
            // segmento está à frente do plano, o que a combinação linear garante pelas pontas).
            let cos_r = [0.0, 0.5, 1.0]
                .iter()
                .map(|&f| {
                    let q = sub(somar_escalado(pos, u, f * comp), p);
                    dot(n, q) / super::vetor::comprimento(q).max(1e-3)
                })
                .fold(0.0f32, f32::max);
            if cos_r <= 0.0 {
                return 0.0;
            }
            cos_r * intensidade * (comp / 1000.0) * janela / (d * d * 1e-6)
        }
        _ => {
            let para_luz = sub(pos, p);
            let d = super::vetor::comprimento(para_luz).max(DISTANCIA_MINIMA_DA_LUZ_MM);
            // O cosseno do receptor: luz atrás do plano, peso 0.
            let cos_r = dot(n, para_luz) / super::vetor::comprimento(para_luz).max(1e-3);
            if cos_r <= 0.0 {
                return 0.0;
            }
            let mut cone = 1.0;
            if tipo == 1 {
                let c = dot(negar(escalar(para_luz, 1.0 / d)), [t2[0], t2[1], t2[2]]);
                if c <= t2[3] {
                    return 0.0;
                }
                cone = rampa_do_cone(c, t2[3], t3[0]);
            }
            cos_r * intensidade * cone * janela_de_alcance(d, t1[3]) / (d * d * 1e-6)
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

#[cfg(test)]
mod testes_da_escolha_de_luz {
    use super::super::amostragem::{DIM_LUZ_ESCOLHA, aleatorio};
    use super::*;

    #[test]
    fn o_reservatorio_chama_o_peso_uma_vez_por_luz_e_nunca_duas() {
        // B3: a escolha em duas passadas avaliava `peso_da_luz` 2 vezes por luz por ponto (100
        // avaliações com as 50 luzes do apartamento).
        let pesos = [0.0, 3.0, 1.0, 0.0, 2.0];
        let mut chamadas = vec![0u32; pesos.len()];
        let r = escolher_luz(
            pesos.len(),
            |k| {
                chamadas[k] += 1;
                pesos[k]
            },
            |_| 0.5,
        );
        assert!(r.is_some());
        assert_eq!(chamadas, vec![1; pesos.len()]);
    }

    #[test]
    fn a_chance_de_cada_luz_e_o_peso_dividido_pela_soma() {
        // A mesma distribuição da escolha em duas passadas: 1/12, 1/4 e 2/3 para os pesos 1, 3, 8
        // (a luz de peso 0 nunca sai). 120 mil sorteios com o hash do próprio caminho.
        let pesos = [1.0f32, 0.0, 3.0, 8.0];
        let mut contagem = [0u32; 4];
        let n = 120_000u32;
        for pixel in 0..n {
            let (k, p, soma) = escolher_luz(
                pesos.len(),
                |k| pesos[k],
                |k| aleatorio(pixel, 0, 1, DIM_LUZ_ESCOLHA + k as u32),
            )
            .expect("há luz");
            assert_eq!(p, pesos[k]);
            assert_eq!(soma, 12.0);
            contagem[k] += 1;
        }
        assert_eq!(contagem[1], 0, "luz sem peso nunca é escolhida");
        for (k, esperado) in [(0, 1.0 / 12.0), (2, 3.0 / 12.0), (3, 8.0 / 12.0)] {
            let f = f64::from(contagem[k]) / f64::from(n);
            assert!(
                (f - esperado).abs() < 0.006,
                "luz {k}: {f:.4} em vez de {esperado:.4}"
            );
        }
    }

    #[test]
    fn sem_luz_com_peso_nao_ha_escolha_e_a_ultima_com_peso_vale_com_u_perto_de_1() {
        assert_eq!(escolher_luz(3, |_| 0.0, |_| 0.0), None);
        assert_eq!(escolher_luz(0, |_| 1.0, |_| 0.0), None);
        // A única luz com peso é sempre a escolhida (u < 1).
        let u_maximo = f32::from_bits(0x3f7f_ffff);
        assert_eq!(
            escolher_luz(3, |k| if k == 1 { 5.0 } else { 0.0 }, |_| u_maximo),
            Some((1, 5.0, 5.0))
        );
    }
}
