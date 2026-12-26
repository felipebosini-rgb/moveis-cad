//! A BVH da luz indireta: montagem com a biblioteca `obvhs`, o **layout plano** que sobe para a GPU
//! e a travessia da CPU sobre esse mesmo layout.
//!
//! # De onde vem a geometria
//!
//! Da **mesma malha que o Realista desenha**: a [`CenaVista`] que o `Renderizador` devolve em
//! `cena_desenhada()` (a do app, já sem as decorações que ficaram de fora pelo teto total de
//! triângulos; ver [`crate::limite_de_malha`]). Para decorações pesadas, com os níveis de detalhe do
//! PR 37 ([`NiveisDaCena`]) a BVH usa o nível mais grosso cujo erro cabe em
//! [`OpcoesBvh::tolerancia_de_nivel_mm`] (a luz indireta é de baixa frequência: não precisa dos
//! milhões de triângulos de um sofá, e a BVH de 2,8 milhões ocupa 183 MiB nos buffers planos, com
//! um pico de ~0,85 GiB só durante a montagem). Sem níveis, a malha
//! completa. **Vidro** (`transparencia` > [`LIMIAR_VIDRO`]) **entra** (B3b), marcado no material
//! ([`MaterialPlano::vidro`]): a fase A não o põe nas sombras nem na profundidade, mas o caminho de
//! luz o **atravessa multiplicando** a luz pela transmissão dele (sem refração): ver
//! [`BvhPlana::atravessar`] e [`BvhPlana::sombra`].
//!
//! # Coordenadas
//!
//! Tudo na BVH está em **`f32`, em milímetros, relativo a [`BvhPlana::origem`]** (o centro da
//! caixa da geometria, em `f64`): o mesmo truque da vista (`montagem.rs`) para um apartamento
//! longe da origem do mundo não perder precisão. Raios (origem e direção) entram no mesmo sistema.
//!
//! # O layout plano (o que o B2 sobe em `storage buffer`)
//!
//! Três vetores de structs `#[repr(C)]` e `bytemuck::Pod`, sem ponteiros, só índices `u32`. Os
//! tamanhos e deslocamentos valem para o `std430` do WGSL (um `vec3<f32>` seguido de um `u32` ocupa
//! 16 bytes: o `u32` entra no "padding" do `vec3`).
//!
//! | struct | bytes | campos (deslocamento) |
//! |---|---|---|
//! | [`NoBvh`] | 32 | `minimo: vec3<f32>` (0), `contagem: u32` (12), `maximo: vec3<f32>` (16), `primeiro: u32` (28) |
//! | [`TrianguloBvh`] | 48 | `v0: vec3<f32>` (0), `aparencia: u32` (12), `e1: vec3<f32>` (16), `cor: u32` (28), `e2: vec3<f32>` (32), `objeto: u32` (44) |
//! | [`MaterialPlano`] | 48 | `base: vec3<f32>` (0), `rugosidade: f32` (12), `emissao: vec3<f32>` (16), `metalico: f32` (28), `transmissao: vec3<f32>` (32), `vidro: f32` (44) |
//!
//! - **Nó**: `contagem == 0` é um nó **interno**: o filho esquerdo é `nos[primeiro]` e o direito
//!   `nos[primeiro + 1]` (sempre vizinhos). `contagem > 0` é uma **folha** com `contagem`
//!   triângulos seguidos a partir de `triangulos[primeiro]`. A raiz é `nos[0]`. A caixa do nó
//!   envolve tudo o que há abaixo dele.
//! - **Triângulo**: já **na ordem das folhas** (não há vetor de índices no meio: `primeiro` indexa
//!   `triangulos` direto). Três vértices `v0`, `v0 + e1`, `v0 + e2`; a normal da face é `e1 × e2`
//!   (o sombreamento é chapado, como na fase A, e as duas faces valem). `aparencia` é o
//!   [`IdAparencia`] da cena (0 = "só a cor do triângulo", que está em `cor`: RGBA de 8 bits sRGB,
//!   o byte do vermelho no menos significativo, ou seja, `unpack4x8unorm` do WGSL dá `(r, g, b, a)`).
//!   `objeto` é o `id` do [`ObjetoVista`](crate::ObjetoVista) de onde veio.
//! - **Material**: um por [`IdAparencia`], **indexado direto por ele**: `materiais[0]` é o material
//!   de quem não tem aparência (rugosidade 0,6, a cor vem do triângulo) e `materiais[n]` é
//!   `cena.aparencias[n - 1]`. Cor **linear**; emissão já em cd/m² (cor × luminância); espelho
//!   (`reflexo` > [`LIMIAR_ESPELHO`]) vira metal liso, como a fase A faz sem o reflexo planar.
//!   Texturas **não** têm uv na BVH: com `textura_cor` vale a **cor média linear da textura** que a
//!   fase A desenha (B3b, [`super::cor_media`]; sem textura legível, a `cor_base`).
//!
//! # A travessia (a que o WGSL repetirá)
//!
//! [`BvhPlana::interseccao`] percorre esse layout com uma **pilha** de [`PILHA_MAXIMA`] entradas:
//! em cada nó interno testa as caixas dos dois filhos (método das lâminas, com `1/direção`
//! calculado uma vez), vai primeiro ao filho mais perto e empilha o outro com a distância de
//! entrada (descartado depois se já há um acerto mais perto). Em cada folha testa os triângulos
//! pelo método de Möller-Trumbore (as duas faces). [`BvhPlana::ocluido`] é a mesma travessia que
//! para no primeiro acerto (raio de sombra). A montagem limita a profundidade da árvore à pilha da
//! GPU ([`OpcoesBvh::profundidade_maxima`]): cena real com peças de tamanhos muito diferentes chega a
//! centenas de níveis. Sem esse limite, uma árvore com mais de [`PILHA_MAXIMA`] níveis é recusada
//! ([`ErroBvh::ProfundidadeExcessiva`]).
//!
//! # Montagem cancelável
//!
//! [`montar_cancelavel`] confere `parar` entre os objetos e a cada ~64 mil triângulos da conversão
//! e entre as etapas; o `obvhs` **não** é interrompível por dentro (a construção da árvore de 2,8
//! milhões de triângulos leva alguns segundos e termina antes de a parada ser vista). Por isso o
//! [`ReconstrutorDaBvh`] roda **uma só thread** por vez (como a geração de níveis do PR 37): um
//! pedido novo substitui o que espera na fila e uma época atômica faz a montagem em curso ser
//! descartada ao terminar.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use bytemuck::{Pod, Zeroable};
use obvhs::BvhBuildParams;
use obvhs::aabb::Aabb;
use obvhs::bvh2::builder::build_bvh2;
use obvhs::ploc::SortPrecision;

use super::vetor::{V, cruz, dot, normalizar, subtrair};
use crate::cena::{Aparencia, CenaVista, IdAparencia, MalhaMundo};
use crate::matematica::{Caixa3, V3, relativo_f32};
use crate::realista::materiais::{LIMIAR_ESPELHO, LIMIAR_VIDRO, srgb_para_linear};
use crate::simplificacao::NiveisDaCena;

/// Profundidade máxima da árvore (e tamanho da pilha da travessia). É a do `obvhs`
/// (`DEFAULT_MAX_STACK_DEPTH`) e cabe folgada num `array<u32, 96>` do WGSL.
pub const PILHA_MAXIMA: usize = 96;

/// Triângulos por conferência de `parar` na conversão.
const LOTE_DE_CANCELAMENTO: usize = 1 << 16;

/// Rugosidade de quem não tem aparência (a de `RUGOSIDADE_PADRAO_DECORACAO`, a mesma do shader).
const RUGOSIDADE_SEM_APARENCIA: f32 = 0.6;
/// Rugosidade máxima de um espelho tratado como metal liso (a do shader da fase A).
const RUGOSIDADE_DO_ESPELHO: f32 = 0.08;

/// Quantas **faces** de vidro (triângulos acertados, não vidraças: um vidro com espessura tem 2 faces
/// por vidraça) um raio de rebatimento atravessa antes de o caminho morrer (B3b): acima disso a luz é
/// dada como absorvida (energia a menos, nunca a mais). Uma cristaleira com porta e 3 prateleiras de
/// vidro dá 8 faces num raio vertical; 16 deixam folga. O WGSL tem a mesma constante
/// (`FACES_DE_VIDRO_MAXIMAS`).
pub const FACES_DE_VIDRO_MAXIMAS: u32 = 16;
/// `F0` do vidro (a fase A usa 0,04 em `avalia_vidro`).
const F0_DO_VIDRO: f32 = 0.04;

/// Um nó da BVH (32 bytes; ver "O layout plano" no [módulo](self)).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct NoBvh {
    pub minimo: [f32; 3],
    /// 0 = nó interno; `n > 0` = folha com `n` triângulos.
    pub contagem: u32,
    pub maximo: [f32; 3],
    /// Interno: índice do filho esquerdo (o direito é `primeiro + 1`). Folha: índice do primeiro
    /// triângulo.
    pub primeiro: u32,
}

/// Um triângulo da BVH (48 bytes; ver "O layout plano" no [módulo](self)).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct TrianguloBvh {
    pub v0: [f32; 3],
    /// [`IdAparencia`] (0 = vale `cor`).
    pub aparencia: u32,
    /// `v1 - v0`.
    pub e1: [f32; 3],
    /// RGBA de 8 bits (sRGB), byte do vermelho no menos significativo.
    pub cor: u32,
    /// `v2 - v0`.
    pub e2: [f32; 3],
    /// `id` do objeto da cena.
    pub objeto: u32,
}

/// O material de uma aparência (48 bytes; ver "O layout plano" no [módulo](self)).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct MaterialPlano {
    /// Cor base, **linear**.
    pub base: [f32; 3],
    pub rugosidade: f32,
    /// Emissão em cd/m² (cor linear × luminância).
    pub emissao: [f32; 3],
    pub metalico: f32,
    /// Vidro (B3b): `transparência × cor` (cada canal em `[0, 1]`), a transmissão **no ângulo
    /// normal, sem o Fresnel**; o `(1 − F)` do ângulo entra em cada travessia
    /// ([`BvhPlana::transmissao_do_vidro`]). Zero fora do vidro.
    pub transmissao: [f32; 3],
    /// 1 = vidro (a luz o atravessa, multiplicada por `transmissao`, sem refração); 0 = opaco.
    pub vidro: f32,
}

// O layout que o WGSL (std430) assume, conferido **em tempo de compilação**: se alguém mexer num
// campo, o build quebra aqui (o naga, o compilador de WGSL do wgpu, deu os mesmos spans, offsets e
// strides: 32/48/32; ver a especificação).
const _: () = {
    use std::mem::{align_of, offset_of, size_of};
    assert!(size_of::<NoBvh>() == 32 && align_of::<NoBvh>() == 4);
    assert!(offset_of!(NoBvh, minimo) == 0 && offset_of!(NoBvh, contagem) == 12);
    assert!(offset_of!(NoBvh, maximo) == 16 && offset_of!(NoBvh, primeiro) == 28);
    assert!(size_of::<TrianguloBvh>() == 48 && align_of::<TrianguloBvh>() == 4);
    assert!(offset_of!(TrianguloBvh, v0) == 0 && offset_of!(TrianguloBvh, aparencia) == 12);
    assert!(offset_of!(TrianguloBvh, e1) == 16 && offset_of!(TrianguloBvh, cor) == 28);
    assert!(offset_of!(TrianguloBvh, e2) == 32 && offset_of!(TrianguloBvh, objeto) == 44);
    assert!(size_of::<MaterialPlano>() == 48 && align_of::<MaterialPlano>() == 4);
    assert!(offset_of!(MaterialPlano, base) == 0 && offset_of!(MaterialPlano, rugosidade) == 12);
    assert!(offset_of!(MaterialPlano, emissao) == 16 && offset_of!(MaterialPlano, metalico) == 28);
    assert!(offset_of!(MaterialPlano, transmissao) == 32 && offset_of!(MaterialPlano, vidro) == 44);
};

/// Quanto tempo gastar na árvore (mais tempo, travessia mais rápida).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QualidadeBvh {
    /// `obvhs::BvhBuildParams::fast_build`.
    Rapida,
    /// `obvhs::BvhBuildParams::medium_build`.
    Media,
    /// `obvhs::BvhBuildParams::slow_build`: busca mais larga na construção e mais reinserção (a
    /// árvore sai melhor e demora mais). **Não divide triângulos**: o `build_bvh2` do `obvhs` 0.4.0
    /// recebe só caixas e ignora o `pre_split` desses parâmetros, então cada triângulo está em uma
    /// folha só, em qualquer qualidade.
    Lenta,
}

/// Opções da montagem.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpcoesBvh {
    pub qualidade: QualidadeBvh,
    /// Triângulos por folha, no máximo (1 a 8).
    pub triangulos_por_folha: u32,
    /// Com níveis de detalhe: o nível mais grosso cujo erro (mm) não passa disto. `None` = sempre
    /// a malha completa.
    pub tolerancia_de_nivel_mm: Option<f64>,
    /// Limita a árvore a este número de níveis (a raiz é o 1): os ramos que passariam disso são
    /// refeitos equilibrados. O padrão é a pilha da GPU em uso
    /// ([`limite_da_bvh`](super::gpu::PilhaDaIndireta::limite_da_bvh)); `None` não limita, e uma árvore
    /// funda demais é recusada na montagem ou no envio.
    pub profundidade_maxima: Option<u32>,
}

impl Default for OpcoesBvh {
    fn default() -> Self {
        OpcoesBvh {
            qualidade: QualidadeBvh::Media,
            triangulos_por_folha: 4,
            tolerancia_de_nivel_mm: Some(10.0),
            profundidade_maxima: super::gpu::pilha_em_uso().limite_da_bvh(),
        }
    }
}

impl OpcoesBvh {
    fn parametros(&self) -> BvhBuildParams {
        let mut p = match self.qualidade {
            QualidadeBvh::Rapida => BvhBuildParams::fast_build(),
            QualidadeBvh::Media => BvhBuildParams::medium_build(),
            QualidadeBvh::Lenta => BvhBuildParams::slow_build(),
        };
        p.max_prims_per_leaf = self.triangulos_por_folha.clamp(1, 8);
        // A ordenação por Morton de 64 bits basta (a de 128, que a `slow_build` pediria, é para
        // cenas enormes).
        p.sort_precision = SortPrecision::U64;
        p
    }
}

/// Por que uma BVH não saiu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErroBvh {
    /// `parar` mandou parar.
    Cancelada,
    /// A árvore passou de [`PILHA_MAXIMA`] níveis (geometria degenerada).
    ProfundidadeExcessiva { profundidade: u32 },
    /// Mais triângulos do que um índice `u32` guarda.
    TriangulosDemais,
    /// A montagem entrou em pânico (só o [`ReconstrutorDaBvh`] a devolve).
    Interrompida,
    /// O sistema não criou a thread da montagem (só o [`ReconstrutorDaBvh`] a devolve).
    SemThread,
}

/// O texto aparece para quem usa o programa (o botão da luz indireta): sem termos técnicos.
impl std::fmt::Display for ErroBvh {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroBvh::Cancelada => write!(f, "a preparação da cena foi cancelada"),
            ErroBvh::ProfundidadeExcessiva { .. } => {
                write!(f, "a cena é complexa demais")
            }
            ErroBvh::TriangulosDemais => write!(f, "a cena tem triângulos demais"),
            ErroBvh::Interrompida => write!(f, "erro interno ao preparar a cena"),
            ErroBvh::SemThread => write!(f, "o computador está sem recursos livres"),
        }
    }
}

impl std::error::Error for ErroBvh {}

/// O que a montagem mediu.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EstatisticasBvh {
    /// Triângulos da cena que entraram (o vidro incluído; sem os degenerados).
    pub triangulos: usize,
    /// Dos que entraram, os de vidro (B3b: a luz os atravessa, ver [`MaterialPlano::vidro`]).
    pub triangulos_de_vidro: usize,
    /// Triângulos degenerados (área nula ou não finitos) deixados de fora.
    pub triangulos_degenerados: usize,
    /// Objetos que entraram num nível simplificado, e não na malha completa.
    pub objetos_em_nivel: usize,
    pub nos: usize,
    pub folhas: usize,
    /// Triângulos guardados nas folhas (igual a `triangulos`: nenhum é dividido nem repetido).
    pub triangulos_nas_folhas: usize,
    pub profundidade: u32,
    /// Conversão da cena para triângulos planos.
    pub tempo_de_conversao: Duration,
    /// A construção da árvore (`obvhs`).
    pub tempo_da_arvore: Duration,
    /// Tudo.
    pub tempo_total: Duration,
}

/// A BVH pronta: os três vetores planos e o que a travessia precisa saber.
#[derive(Clone, Debug)]
pub struct BvhPlana {
    pub nos: Vec<NoBvh>,
    pub triangulos: Vec<TrianguloBvh>,
    pub materiais: Vec<MaterialPlano>,
    /// A origem (mundo, `f64`) a que tudo acima é relativo.
    pub origem: V3,
    /// A caixa da geometria, no mundo.
    pub caixa: Caixa3,
    /// Folga, em mm, para a origem dos raios secundários (contra a autointerseção).
    pub vies_mm: f32,
    pub estatisticas: EstatisticasBvh,
}

/// O que a travessia procura.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Modo {
    /// O acerto mais perto (o vidro é um acerto como outro qualquer).
    MaisPerto,
    /// Qualquer acerto (o raio de sombra de geometria pura).
    Qualquer,
    /// Qualquer acerto **opaco**: o vidro multiplica a transmissão e a travessia segue.
    Sombra,
}

/// Um acerto: distância, triângulo e as coordenadas baricêntricas `(u, v)` do ponto
/// (`v0 + u · e1 + v · e2`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Acerto {
    pub t: f32,
    pub triangulo: u32,
    pub u: f32,
    pub v: f32,
}

impl BvhPlana {
    /// O maior `TrianguloBvh::objeto` presente na BVH (0 se vazia).
    pub fn maior_id_objeto(&self) -> u32 {
        self.triangulos.iter().map(|t| t.objeto).max().unwrap_or(0)
    }

    /// Bytes dos três buffers planos (o que o B2 sobe).
    pub fn bytes(&self) -> usize {
        self.bytes_dos_nos() + self.bytes_dos_triangulos() + self.bytes_dos_materiais()
    }

    pub fn bytes_dos_nos(&self) -> usize {
        self.nos.len() * size_of::<NoBvh>()
    }

    pub fn bytes_dos_triangulos(&self) -> usize {
        self.triangulos.len() * size_of::<TrianguloBvh>()
    }

    pub fn bytes_dos_materiais(&self) -> usize {
        self.materiais.len() * size_of::<MaterialPlano>()
    }

    /// Ponto do mundo (`f64`) → sistema da BVH (`f32`).
    pub fn para_a_bvh(&self, p: V3) -> V {
        relativo_f32(p, self.origem)
    }

    /// Os três vértices do triângulo `i`.
    pub fn vertices(&self, i: u32) -> [V; 3] {
        let t = &self.triangulos[i as usize];
        [
            t.v0,
            [t.v0[0] + t.e1[0], t.v0[1] + t.e1[1], t.v0[2] + t.e1[2]],
            [t.v0[0] + t.e2[0], t.v0[1] + t.e2[1], t.v0[2] + t.e2[2]],
        ]
    }

    /// Normal unitária da face do triângulo `i` (pelo enrolamento).
    pub fn normal(&self, i: u32) -> V {
        let t = &self.triangulos[i as usize];
        normalizar(cruz(t.e1, t.e2))
    }

    /// O acerto mais perto de `origem + t · direcao`, `0 < t < t_max`, ou `None` (as caixas dos nós
    /// valem até `t <= t_max`; o triângulo, só abaixo: um acerto em `t == t_max` não conta). `direcao` não
    /// precisa ser unitária, mas `t` está na escala dela.
    pub fn interseccao(&self, origem: V, direcao: V, t_max: f32) -> Option<Acerto> {
        self.percorrer(origem, direcao, t_max, Modo::MaisPerto, &mut [1.0; 3])
    }

    /// Há algum triângulo entre `origem` e `origem + t_max · direcao`? (A mesma travessia, que para
    /// no primeiro acerto.) **O vidro conta como parede**: é a pergunta de geometria pura; o raio de
    /// sombra do caminho de luz, que o atravessa, é [`sombra`](Self::sombra).
    pub fn ocluido(&self, origem: V, direcao: V, t_max: f32) -> bool {
        self.percorrer(origem, direcao, t_max, Modo::Qualquer, &mut [1.0; 3])
            .is_some()
    }

    /// O raio de sombra do caminho de luz (B3b): a fração da luz que passa de `origem` a
    /// `origem + t_max · direcao`. `[0; 3]` se algum triângulo **opaco** está no meio; senão o
    /// produto da transmissão de **cada** vidraça no caminho ([`transmissao_do_vidro`]
    /// (Self::transmissao_do_vidro): a cor, a transparência e o `1 − F` do ângulo), `[1; 3]` se não
    /// há nenhuma. Uma travessia só (a que para no primeiro opaco e multiplica as vidraças que vê,
    /// em qualquer ordem: o produto não depende dela).
    pub fn sombra(&self, origem: V, direcao: V, t_max: f32) -> V {
        let mut trans = [1.0; 3];
        match self.percorrer(origem, direcao, t_max, Modo::Sombra, &mut trans) {
            Some(_) => [0.0; 3],
            None => trans,
        }
    }

    /// `true` se o triângulo `k` é de vidro (ver [`MaterialPlano::vidro`]).
    #[inline]
    pub fn e_vidro(&self, k: u32) -> bool {
        self.materiais[self.triangulos[k as usize].aparencia as usize].vidro > 0.5
    }

    /// A fração da luz que o vidro do triângulo `k` deixa passar para um raio de direção `d`: a
    /// transmissão do material (`transparência × cor`) vezes `1 − F(cos θ)`, o Fresnel de Schlick com
    /// `F0 = 0,04` do ângulo entre `d` e a normal da face (a `transmissao` de `avalia_vidro` da fase
    /// A, que lê o `F` de uma tabela com a rugosidade; a diferença é pequena). Sem refração: o raio
    /// segue em linha reta. O WGSL repete a conta.
    pub fn transmissao_do_vidro(&self, k: u32, d: V) -> V {
        let t = &self.triangulos[k as usize];
        let n = normalizar(cruz(t.e1, t.e2));
        let c = dot(n, normalizar(d)).abs().clamp(0.0, 1.0);
        let f = F0_DO_VIDRO + (1.0 - F0_DO_VIDRO) * (1.0 - c).powi(5);
        let m = &self.materiais[t.aparencia as usize].transmissao;
        [m[0] * (1.0 - f), m[1] * (1.0 - f), m[2] * (1.0 - f)]
    }

    /// O acerto **opaco** mais perto de um raio de rebatimento, atravessando o vidro (B3b): devolve
    /// o acerto (ou `None`: o raio escapou) e a transmissão acumulada das vidraças que ele cruzou
    /// **antes** dele. Cada vidraça multiplica `[1; 3]` pela [`transmissao_do_vidro`]
    /// (Self::transmissao_do_vidro) se `multiplicar` (o raio primário não multiplica: a fase A
    /// redesenha o vidro por cima da imagem, ver "Vidro"), e o raio recomeça logo depois dela, no
    /// mesmo sentido. Acima de [`FACES_DE_VIDRO_MAXIMAS`] faces de vidro o raio é dado como absorvido
    /// (`None`, transmissão zero): é limite de laço, não física. `t` do acerto vale desde `origem`.
    pub fn atravessar(
        &self,
        origem: V,
        direcao: V,
        t_max: f32,
        multiplicar: bool,
    ) -> (Option<Acerto>, V) {
        let mut trans = [1.0f32; 3];
        let (mut o, mut restante, mut andado) = (origem, t_max, 0.0f32);
        for _ in 0..=FACES_DE_VIDRO_MAXIMAS {
            let Some(mut a) = self.interseccao(o, direcao, restante) else {
                return (None, trans);
            };
            if !self.e_vidro(a.triangulo) {
                a.t += andado;
                return (Some(a), trans);
            }
            if multiplicar {
                let m = self.transmissao_do_vidro(a.triangulo, direcao);
                trans = [trans[0] * m[0], trans[1] * m[1], trans[2] * m[2]];
            }
            // Recomeça depois da vidraça (o viés tira a origem do plano dela).
            let avanco = a.t + self.vies_mm;
            o = [
                o[0] + direcao[0] * avanco,
                o[1] + direcao[1] * avanco,
                o[2] + direcao[2] * avanco,
            ];
            restante -= avanco;
            andado += avanco;
            if restante <= 0.0 {
                return (None, trans);
            }
        }
        (None, [0.0; 3])
    }

    /// A travessia (ver "A travessia" no [módulo](self)). Em [`Modo::Sombra`] o vidro não para a
    /// travessia: multiplica `trans` e segue.
    #[inline]
    fn percorrer(&self, o: V, d: V, t_max: f32, modo: Modo, trans: &mut V) -> Option<Acerto> {
        let qualquer = modo != Modo::MaisPerto;
        if self.nos.is_empty() {
            return None;
        }
        // Componentes nulos viram um número minúsculo: `1/d` fica finito e nenhuma lâmina dá
        // `0 · ∞ = NaN`.
        let seguro = |c: f32| {
            if c.abs() < 1e-12 {
                1e-12f32.copysign(c)
            } else {
                c
            }
        };
        let inv = [1.0 / seguro(d[0]), 1.0 / seguro(d[1]), 1.0 / seguro(d[2])];
        let mut t_melhor = t_max;
        let mut melhor: Option<Acerto> = None;
        let mut pilha_no = [0u32; PILHA_MAXIMA];
        let mut pilha_t = [0f32; PILHA_MAXIMA];
        let mut sp = 0usize;
        let t_raiz = entrada_na_caixa(&self.nos[0], o, inv, t_melhor)?;
        let mut no = 0u32;
        let mut t_no = t_raiz;
        loop {
            if t_no <= t_melhor {
                let n = &self.nos[no as usize];
                if n.contagem > 0 {
                    let ini = n.primeiro as usize;
                    for k in ini..ini + n.contagem as usize {
                        if let Some((t, u, v)) =
                            interseccao_com_triangulo(&self.triangulos[k], o, d, t_melhor)
                        {
                            if modo == Modo::Sombra && self.e_vidro(k as u32) {
                                // Atravessa: nem `t_melhor` nem a parada (o produto das vidraças
                                // não depende da ordem em que a árvore as encontra).
                                let m = self.transmissao_do_vidro(k as u32, d);
                                *trans = [trans[0] * m[0], trans[1] * m[1], trans[2] * m[2]];
                                continue;
                            }
                            t_melhor = t;
                            melhor = Some(Acerto {
                                t,
                                triangulo: k as u32,
                                u,
                                v,
                            });
                            if qualquer {
                                return melhor;
                            }
                        }
                    }
                } else {
                    let (a, b) = (n.primeiro, n.primeiro + 1);
                    let ta = entrada_na_caixa(&self.nos[a as usize], o, inv, t_melhor);
                    let tb = entrada_na_caixa(&self.nos[b as usize], o, inv, t_melhor);
                    match (ta, tb) {
                        (Some(ta), Some(tb)) => {
                            let ((perto, t_perto), (longe, t_longe)) = if ta <= tb {
                                ((a, ta), (b, tb))
                            } else {
                                ((b, tb), (a, ta))
                            };
                            // O estouro da pilha não acontece: a profundidade foi conferida na
                            // montagem. (Se acontecesse, o índice fora do vetor derrubaria o
                            // programa em vez de dar uma imagem errada em silêncio.)
                            pilha_no[sp] = longe;
                            pilha_t[sp] = t_longe;
                            sp += 1;
                            no = perto;
                            t_no = t_perto;
                            continue;
                        }
                        (Some(ta), None) => {
                            no = a;
                            t_no = ta;
                            continue;
                        }
                        (None, Some(tb)) => {
                            no = b;
                            t_no = tb;
                            continue;
                        }
                        (None, None) => {}
                    }
                }
            }
            if sp == 0 {
                break;
            }
            sp -= 1;
            no = pilha_no[sp];
            t_no = pilha_t[sp];
        }
        melhor
    }

    /// O mesmo que [`interseccao`](Self::interseccao), testando **todos** os triângulos (sem a
    /// árvore). É a verdade contra a qual a BVH é testada.
    pub fn forca_bruta(&self, o: V, d: V, t_max: f32) -> Option<Acerto> {
        let mut t_melhor = t_max;
        let mut melhor = None;
        for (k, tri) in self.triangulos.iter().enumerate() {
            if let Some((t, u, v)) = interseccao_com_triangulo(tri, o, d, t_melhor) {
                t_melhor = t;
                melhor = Some(Acerto {
                    t,
                    triangulo: k as u32,
                    u,
                    v,
                });
            }
        }
        melhor
    }

    /// Confere a estrutura: cada triângulo está em uma folha, a caixa de cada nó envolve os filhos e os triângulos da folha, e a profundidade
    /// cabe na pilha. `Err` descreve o primeiro defeito.
    pub fn validar(&self) -> Result<(), String> {
        if self.nos.is_empty() {
            return if self.triangulos.is_empty() {
                Ok(())
            } else {
                Err("triângulos sem nós".into())
            };
        }
        let mut cobertura = vec![0u32; self.triangulos.len()];
        let mut pilha = vec![(0u32, 1u32)];
        let mut maior = 0;
        while let Some((i, prof)) = pilha.pop() {
            maior = maior.max(prof);
            let n = self
                .nos
                .get(i as usize)
                .ok_or_else(|| format!("nó {i} fora do vetor"))?;
            if n.contagem > 0 {
                let (ini, fim) = (n.primeiro as usize, (n.primeiro + n.contagem) as usize);
                if fim > self.triangulos.len() {
                    return Err(format!("folha {i} passa do fim dos triângulos"));
                }
                for (k, c) in cobertura.iter_mut().enumerate().take(fim).skip(ini) {
                    *c += 1;
                    for v in self.vertices(k as u32) {
                        for (e, &ve) in v.iter().enumerate() {
                            let folga = 1e-3 * (1.0 + ve.abs());
                            if ve < n.minimo[e] - folga || ve > n.maximo[e] + folga {
                                return Err(format!("o triângulo {k} sai da caixa da folha {i}"));
                            }
                        }
                    }
                }
            } else {
                for f in [n.primeiro, n.primeiro + 1] {
                    let filho = self
                        .nos
                        .get(f as usize)
                        .ok_or_else(|| format!("filho {f} do nó {i} fora do vetor"))?;
                    for e in 0..3 {
                        let folga = 1e-3 * (1.0 + n.maximo[e].abs());
                        if filho.minimo[e] < n.minimo[e] - folga
                            || filho.maximo[e] > n.maximo[e] + folga
                        {
                            return Err(format!("o filho {f} sai da caixa do nó {i}"));
                        }
                    }
                    pilha.push((f, prof + 1));
                }
            }
        }
        if maior as usize > PILHA_MAXIMA {
            return Err(format!("profundidade {maior} acima da pilha"));
        }
        if let Some(k) = cobertura.iter().position(|&c| c == 0) {
            return Err(format!("o triângulo {k} não está em nenhuma folha"));
        }
        Ok(())
    }
}

/// Distância de entrada do raio na caixa do nó (método das lâminas, com a folga de arredondamento
/// de Ize, 2013), ou `None` se erra a caixa ou ela começa depois de `t_max`.
#[inline(always)]
fn entrada_na_caixa(n: &NoBvh, o: V, inv: V, t_max: f32) -> Option<f32> {
    let t0x = (n.minimo[0] - o[0]) * inv[0];
    let t1x = (n.maximo[0] - o[0]) * inv[0];
    let t0y = (n.minimo[1] - o[1]) * inv[1];
    let t1y = (n.maximo[1] - o[1]) * inv[1];
    let t0z = (n.minimo[2] - o[2]) * inv[2];
    let t1z = (n.maximo[2] - o[2]) * inv[2];
    let entra = t0x.min(t1x).max(t0y.min(t1y)).max(t0z.min(t1z)).max(0.0);
    let sai = t0x.max(t1x).min(t0y.max(t1y)).min(t0z.max(t1z)) * (1.0 + 4.0 * f32::EPSILON);
    (entra <= sai && entra <= t_max).then_some(entra)
}

/// Möller-Trumbore, as duas faces. Devolve `(t, u, v)` se acerta com `0 < t < t_max`.
#[inline(always)]
fn interseccao_com_triangulo(
    tri: &TrianguloBvh,
    o: V,
    d: V,
    t_max: f32,
) -> Option<(f32, f32, f32)> {
    const FOLGA: f32 = 1e-6;
    let p = cruz(d, tri.e2);
    let det = dot(tri.e1, p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv_det = 1.0 / det;
    let s = subtrair(o, tri.v0);
    let u = dot(s, p) * inv_det;
    if !(-FOLGA..=1.0 + FOLGA).contains(&u) {
        return None;
    }
    let q = cruz(s, tri.e1);
    let v = dot(d, q) * inv_det;
    if v < -FOLGA || u + v > 1.0 + FOLGA {
        return None;
    }
    let t = dot(tri.e2, q) * inv_det;
    (t > 0.0 && t < t_max).then_some((t, u, v))
}

/// Material de cada aparência (índice = [`IdAparencia`]; o 0 é o de quem não tem aparência).
///
/// Com textura (`textura_cor`), a cor é a **média linear da textura** que a fase A desenha (ver
/// [`super::cor_media`]) e a rugosidade leva o fator médio dela, como `carrega_material` do shader;
/// sem textura, ou se ela não pôde ser lida, vale a `cor_base`.
pub fn materiais_da_cena(
    aparencias: &[Aparencia],
    texturas: &[crate::realista::texturas::TexturaCena],
) -> Vec<MaterialPlano> {
    let mut v = Vec::with_capacity(aparencias.len() + 1);
    v.push(MaterialPlano {
        base: [1.0; 3],
        rugosidade: RUGOSIDADE_SEM_APARENCIA,
        emissao: [0.0; 3],
        metalico: 0.0,
        transmissao: [0.0; 3],
        vidro: 0.0,
    });
    for a in aparencias {
        let espelho = a.reflexo > LIMIAR_ESPELHO;
        let vidro = a.transparencia > LIMIAR_VIDRO;
        let lum = a.intensidade_emissao.max(0.0);
        let media = a
            .textura_cor
            .and_then(|i| texturas.get(i as usize))
            .and_then(super::cor_media::cor_media);
        let base = media.map_or(
            [
                srgb_para_linear(a.cor_base[0]),
                srgb_para_linear(a.cor_base[1]),
                srgb_para_linear(a.cor_base[2]),
            ],
            |m| m.base,
        );
        let rugosidade =
            (a.rugosidade * media.map_or(1.0, |m| m.fator_de_rugosidade)).clamp(0.0, 1.0);
        v.push(MaterialPlano {
            base,
            rugosidade: if espelho {
                rugosidade.min(RUGOSIDADE_DO_ESPELHO)
            } else {
                rugosidade
            },
            emissao: [
                a.emissao[0].max(0.0) * lum,
                a.emissao[1].max(0.0) * lum,
                a.emissao[2].max(0.0) * lum,
            ],
            metalico: if espelho {
                1.0
            } else {
                a.metalico.clamp(0.0, 1.0)
            },
            transmissao: if vidro {
                let t = a.transparencia.clamp(0.0, 1.0);
                [
                    t * base[0].clamp(0.0, 1.0),
                    t * base[1].clamp(0.0, 1.0),
                    t * base[2].clamp(0.0, 1.0),
                ]
            } else {
                [0.0; 3]
            },
            vidro: f32::from(u8::from(vidro)),
        });
    }
    v
}

fn empacotar_cor(c: [u8; 4]) -> u32 {
    u32::from_le_bytes(c)
}

/// A malha que a BVH usa para um objeto: o nível simplificado escolhido, ou a completa.
fn malha_do_objeto<'a>(
    cena: &'a CenaVista,
    indice: usize,
    niveis: Option<&NiveisDaCena>,
    opcoes: &OpcoesBvh,
) -> (std::borrow::Cow<'a, MalhaMundo>, bool) {
    use std::borrow::Cow;
    let o = &cena.objetos[indice];
    if let (Some(niveis), Some(tolerancia)) = (niveis, opcoes.tolerancia_de_nivel_mm)
        && let Some(Some(n)) = niveis.por_objeto.get(indice)
    {
        // O mais grosso cujo erro cabe na tolerância (os níveis vêm do mais fino ao mais grosso).
        let mut escolhido = 0;
        for (k, nivel) in n.niveis.iter().enumerate() {
            if nivel.erro_mm <= tolerancia {
                escolhido = k + 1;
            } else {
                break;
            }
        }
        if escolhido > 0
            && let Some(m) = n.malha_do_nivel(escolhido, o.caixa.min)
        {
            return (Cow::Owned(m), true);
        }
    }
    (Cow::Borrowed(&o.malha), false)
}

/// Monta a BVH de `cena` (síncrono; ver [`montar_cancelavel`]).
pub fn montar(
    cena: &CenaVista,
    niveis: Option<&NiveisDaCena>,
    opcoes: &OpcoesBvh,
) -> Result<BvhPlana, ErroBvh> {
    montar_cancelavel(cena, niveis, opcoes, &|| false)
}

/// Monta a BVH de `cena` deixando de fora os objetos cujos `id`s estão em `excluidos`
/// (sem alterar o projeto; usado pelo fusível do render).
pub fn montar_sem_objetos(
    cena: &CenaVista,
    niveis: Option<&NiveisDaCena>,
    opcoes: &OpcoesBvh,
    excluidos: &BTreeSet<u32>,
) -> Result<BvhPlana, ErroBvh> {
    montar_cancelavel_sem_objetos(cena, niveis, opcoes, excluidos, &|| false)
}

/// Monta a BVH de `cena`, conferindo `parar` entre as etapas (ver "Montagem cancelável" no
/// [módulo](self)). `niveis` são os níveis de detalhe da cena (ver [`NiveisDaCena`]); sem eles, ou
/// com `tolerancia_de_nivel_mm` em `None`, vale a malha completa.
pub fn montar_cancelavel(
    cena: &CenaVista,
    niveis: Option<&NiveisDaCena>,
    opcoes: &OpcoesBvh,
    parar: &dyn Fn() -> bool,
) -> Result<BvhPlana, ErroBvh> {
    montar_cancelavel_sem_objetos(cena, niveis, opcoes, &BTreeSet::new(), parar)
}

/// Como [`montar_cancelavel`], mas exclui os objetos cujos `id`s estão em `excluidos`.
pub fn montar_cancelavel_sem_objetos(
    cena: &CenaVista,
    niveis: Option<&NiveisDaCena>,
    opcoes: &OpcoesBvh,
    excluidos: &BTreeSet<u32>,
    parar: &dyn Fn() -> bool,
) -> Result<BvhPlana, ErroBvh> {
    let inicio = Instant::now();
    let mut est = EstatisticasBvh::default();
    let validados = niveis.map(|n| n.validar(cena));
    let niveis = validados.as_ref();

    // 1. As malhas que entram (exceto os excluídos desta sessão de render) e a caixa delas.
    let mut ativos: Vec<(&crate::ObjetoVista, Cow<'_, MalhaMundo>)> =
        Vec::with_capacity(cena.objetos.len());
    for (i, obj) in cena.objetos.iter().enumerate() {
        if excluidos.contains(&obj.id) {
            continue;
        }
        let (m, em_nivel) = malha_do_objeto(cena, i, niveis, opcoes);
        est.objetos_em_nivel += usize::from(em_nivel);
        ativos.push((obj, m));
    }
    if parar() {
        return Err(ErroBvh::Cancelada);
    }
    let mut caixa = Caixa3::VAZIA;
    for (_, m) in &ativos {
        for p in &m.posicoes {
            if p.iter().all(|c| c.is_finite()) {
                caixa.incluir(*p);
            }
        }
    }
    let (origem, extensao) = if caixa.e_vazia() {
        ([0.0; 3], 0.0)
    } else {
        let e = caixa.max;
        let n = caixa.min;
        (
            caixa.centro(),
            (e[0] - n[0]).max(e[1] - n[1]).max(e[2] - n[2]),
        )
    };
    let vies_mm = (0.05f64.max(extensao * 2e-6)) as f32;

    // 2. Os triângulos planos (o vidro incluído, sem degenerados).
    let vidro: Vec<bool> = cena
        .aparencias
        .iter()
        .map(|a| a.transparencia > LIMIAR_VIDRO)
        .collect();
    let total: usize = ativos.iter().map(|(_, m)| m.triangulos.len()).sum();
    if total > (u32::MAX / 4) as usize {
        return Err(ErroBvh::TriangulosDemais);
    }
    let mut planos: Vec<TrianguloBvh> = Vec::with_capacity(total);
    let mut feitos = 0usize;
    for (obj, m) in &ativos {
        for (i, t) in m.triangulos.iter().enumerate() {
            feitos += 1;
            if feitos.is_multiple_of(LOTE_DE_CANCELAMENTO) && parar() {
                return Err(ErroBvh::Cancelada);
            }
            let id = m.aparencia_do_triangulo(i);
            let id: IdAparencia = if (id as usize) <= cena.aparencias.len() {
                id
            } else {
                0
            };
            if id > 0 && vidro[id as usize - 1] {
                // O vidro entra na BVH, marcado no material (B3b): o caminho o atravessa.
                est.triangulos_de_vidro += 1;
            }
            let (Some(a), Some(b), Some(c)) = (
                m.posicoes.get(t[0] as usize),
                m.posicoes.get(t[1] as usize),
                m.posicoes.get(t[2] as usize),
            ) else {
                est.triangulos_degenerados += 1;
                continue;
            };
            let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let n = crate::matematica::cruz(e1, e2);
            let finito = [a, b, c].iter().all(|p| p.iter().all(|x| x.is_finite()));
            if !finito || crate::matematica::dot(n, n) < 1e-12 {
                est.triangulos_degenerados += 1;
                continue;
            }
            planos.push(TrianguloBvh {
                v0: relativo_f32(*a, origem),
                aparencia: id,
                e1: [e1[0] as f32, e1[1] as f32, e1[2] as f32],
                cor: empacotar_cor(m.cores.get(i).copied().unwrap_or([200, 200, 200, 255])),
                e2: [e2[0] as f32, e2[1] as f32, e2[2] as f32],
                objeto: obj.id,
            });
        }
    }
    drop(ativos);
    est.triangulos = planos.len();
    est.tempo_de_conversao = inicio.elapsed();
    if parar() {
        return Err(ErroBvh::Cancelada);
    }
    let materiais = materiais_da_cena(&cena.aparencias, &cena.texturas);

    // 3. A árvore.
    let (nos, triangulos, tempo_da_arvore) = if planos.is_empty() {
        (Vec::new(), Vec::new(), Duration::ZERO)
    } else {
        // A caixa de cada triângulo. `Aabb` é `Pod` (min e max são `Vec3A`: x, y, z e um
        // preenchimento), então se monta direto dos oito `f32`, sem trazer a `glam` para cá.
        let caixas: Vec<Aabb> = planos
            .iter()
            .map(|t| {
                let p1 = [t.v0[0] + t.e1[0], t.v0[1] + t.e1[1], t.v0[2] + t.e1[2]];
                let p2 = [t.v0[0] + t.e2[0], t.v0[1] + t.e2[1], t.v0[2] + t.e2[2]];
                let mut f = [0.0f32; 8];
                for e in 0..3 {
                    f[e] = t.v0[e].min(p1[e]).min(p2[e]);
                    f[4 + e] = t.v0[e].max(p1[e]).max(p2[e]);
                }
                bytemuck::cast::<[f32; 8], Aabb>(f)
            })
            .collect();
        let t_arvore = Instant::now();
        let mut nucleo = Duration::ZERO;
        let bvh = build_bvh2(&caixas, opcoes.parametros(), &mut nucleo);
        let tempo_da_arvore = t_arvore.elapsed();
        drop(caixas);
        if parar() {
            return Err(ErroBvh::Cancelada);
        }
        // Os triângulos na ordem das folhas, **no lugar** (sem uma segunda cópia de 48 B por
        // triângulo: o que se poupa é a cópia, não o pico da montagem, que está dentro do `obvhs`
        // e fica em ~0,85 GiB nos 2,8 milhões). O `obvhs` não divide triângulos, então
        // `primitive_indices` é uma permutação; se não for, cai na cópia.
        let mut ordenados = planos;
        if !permutar_no_lugar(&mut ordenados, &bvh.primitive_indices) {
            let copia: Vec<TrianguloBvh> = bvh
                .primitive_indices
                .iter()
                .map(|&i| ordenados[i as usize])
                .collect();
            ordenados = copia;
        }
        let nos: Vec<NoBvh> = bvh
            .nodes
            .iter()
            .map(|n| NoBvh {
                minimo: caixa_conservadora(n.aabb.min.to_array(), -1.0),
                contagem: n.prim_count,
                maximo: caixa_conservadora(n.aabb.max.to_array(), 1.0),
                primeiro: n.first_index,
            })
            .collect();
        drop(bvh);
        (nos, ordenados, tempo_da_arvore)
    };
    est.tempo_da_arvore = tempo_da_arvore;
    let mut bvh = BvhPlana {
        nos,
        triangulos,
        materiais,
        origem,
        caixa,
        vies_mm,
        estatisticas: est,
    };
    let (mut profundidade, mut folhas, mut nos_alcancados, mut nas_folhas) = medir_a_arvore(&bvh);
    if let Some(maxima) = opcoes
        .profundidade_maxima
        .filter(|&m| m >= 1 && profundidade > m)
    {
        let (nos, triangulos) = limitar_a_profundidade(
            &bvh.nos,
            &bvh.triangulos,
            maxima,
            opcoes.triangulos_por_folha.clamp(1, 8),
            &parar,
        )
        .ok_or(ErroBvh::Cancelada)?;
        bvh.nos = nos;
        bvh.triangulos = triangulos;
        (profundidade, folhas, nos_alcancados, nas_folhas) = medir_a_arvore(&bvh);
    }
    if profundidade as usize > PILHA_MAXIMA {
        return Err(ErroBvh::ProfundidadeExcessiva { profundidade });
    }
    bvh.estatisticas.profundidade = profundidade;
    bvh.estatisticas.folhas = folhas;
    bvh.estatisticas.triangulos_nas_folhas = nas_folhas;
    bvh.estatisticas.nos = nos_alcancados;
    bvh.estatisticas.tempo_total = inicio.elapsed();
    Ok(bvh)
}

/// Afasta um canto da caixa de um nó para fora (`sinal` = -1 no mínimo, +1 no máximo) em
/// `|c| · 2⁻²⁰ + 1e-4 mm`. As caixas do `obvhs` são justas (os planos são exatamente as
/// coordenadas dos vértices) e a travessia é por lâminas com `1/direção`: com a origem **no plano**
/// de uma caixa e a direção paralela a ele, a lâmina dá `0 · ∞` e o nó inteiro seria descartado
/// (o raio atravessaria a emenda entre dois triângulos). A folga de ~1 ulp relativo (a ordem de
/// grandeza de `f32`·8) tira esses planos do contato exato. Só `f32`, sem nada que o WGSL não faça.
fn caixa_conservadora(canto: [f32; 3], sinal: f32) -> [f32; 3] {
    let f = |c: f32| c + sinal * (c.abs() * (1.0 / 1_048_576.0) + 1e-4);
    [f(canto[0]), f(canto[1]), f(canto[2])]
}

/// Reordena `v` de modo que `v_novo[j] = v_velho[indices[j]]`, sem alocar outro vetor de `T`
/// (só um bitmap de 1 bit por elemento). Devolve `false`, sem mexer em `v`, se `indices` não é
/// uma permutação de `0..v.len()`.
fn permutar_no_lugar<T: Copy>(v: &mut [T], indices: &[u32]) -> bool {
    let n = v.len();
    if indices.len() != n {
        return false;
    }
    let mut visto = vec![0u64; n.div_ceil(64)];
    for &i in indices {
        let i = i as usize;
        if i >= n || (visto[i / 64] >> (i % 64)) & 1 == 1 {
            return false;
        }
        visto[i / 64] |= 1 << (i % 64);
    }
    visto.fill(0);
    for inicio in 0..n {
        if (visto[inicio / 64] >> (inicio % 64)) & 1 == 1 {
            continue;
        }
        // Segue o ciclo: v[j] ← v[indices[j]], até voltar ao começo.
        let guardado = v[inicio];
        let mut j = inicio;
        loop {
            visto[j / 64] |= 1 << (j % 64);
            let k = indices[j] as usize;
            if k == inicio {
                v[j] = guardado;
                break;
            }
            v[j] = v[k];
            j = k;
        }
    }
    true
}

/// A mesma árvore com no máximo `maxima` níveis (a raiz é o nível 1). O que cabe fica como está. Uma
/// subárvore funda demais é seguida enquanto sobra nível para refazê-la **equilibrada** com até
/// `por_folha` triângulos por folha; no último nível em que isso ainda dá, ela é refeita (metade dos
/// triângulos para cada lado, pelo eixo mais longo). Só com uma `maxima` pequena demais para a cena as
/// folhas passam de `por_folha`. Cortar a árvore e juntar o resto numa folha seria mais simples, mas em
/// cena real dá folhas de centenas de triângulos, que travam a travessia. Nenhum triângulo é repetido
/// ou perdido, e cada folha continua contígua. A recursão vai no máximo a `maxima` níveis; o que
/// percorre a árvore de entrada (que pode ter centenas de níveis) usa pilha própria. `None` se `parar`
/// pedir: ele é consultado antes de cada subárvore grande refeita e no fim.
fn limitar_a_profundidade(
    nos: &[NoBvh],
    triangulos: &[TrianguloBvh],
    maxima: u32,
    por_folha: u32,
    parar: &dyn Fn() -> bool,
) -> Option<(Vec<NoBvh>, Vec<TrianguloBvh>)> {
    /// A partir de quantos triângulos vale consultar `parar` antes de dividir.
    const MUITOS: usize = 10_000;
    struct Limite<'a> {
        parar: &'a dyn Fn() -> bool,
        /// `parar` já pediu: nada mais é refeito, e a saída é jogada fora.
        parou: bool,
        nos: &'a [NoBvh],
        triangulos: &'a [TrianguloBvh],
        maxima: u32,
        por_folha: usize,
        /// Por nó de entrada: triângulos e níveis da subárvore dele.
        medidas: Vec<(u32, u32)>,
        saida_nos: Vec<NoBvh>,
        saida_tris: Vec<TrianguloBvh>,
    }
    impl Limite<'_> {
        /// Os triângulos de todas as folhas da subárvore de `i`.
        fn juntar(&self, i: u32) -> Vec<TrianguloBvh> {
            let mut juntos = Vec::with_capacity(self.medidas[i as usize].0 as usize);
            let mut pilha = vec![i];
            while let Some(i) = pilha.pop() {
                let n = self.nos[i as usize];
                if n.contagem > 0 {
                    let (ini, fim) = (n.primeiro as usize, (n.primeiro + n.contagem) as usize);
                    juntos.extend_from_slice(&self.triangulos[ini..fim]);
                } else {
                    pilha.push(n.primeiro + 1);
                    pilha.push(n.primeiro);
                }
            }
            juntos
        }

        /// Reserva os dois filhos lado a lado (o direito é `primeiro + 1`) e devolve o esquerdo.
        fn reservar_filhos(&mut self) -> usize {
            let filhos = self.saida_nos.len();
            self.saida_nos.extend([NoBvh::default(); 2]);
            filhos
        }

        /// Escreve o nó `i`, no nível `nivel`, na posição `posicao` da saída.
        fn emitir(&mut self, i: u32, nivel: u32, posicao: usize) {
            let n = self.nos[i as usize];
            let (quantos, altura) = self.medidas[i as usize];
            let restam = self.maxima.saturating_sub(nivel);
            if n.contagem > 0 {
                let inicio = self.saida_tris.len();
                let (ini, fim) = (n.primeiro as usize, (n.primeiro + n.contagem) as usize);
                self.saida_tris
                    .extend_from_slice(&self.triangulos[ini..fim]);
                self.saida_nos[posicao] = NoBvh {
                    primeiro: inicio as u32,
                    ..n
                };
            } else if altura > restam + 1
                && restam <= divisoes_para_equilibrar(quantos as usize, self.por_folha)
            {
                self.parou = self.parou || (self.parar)();
                if self.parou {
                    return;
                }
                let mut juntos = self.juntar(i);
                self.equilibrar(&mut juntos, nivel, posicao);
            } else {
                let filhos = self.reservar_filhos();
                self.saida_nos[posicao] = NoBvh {
                    primeiro: filhos as u32,
                    ..n
                };
                self.emitir(n.primeiro, nivel + 1, filhos);
                self.emitir(n.primeiro + 1, nivel + 1, filhos + 1);
            }
        }

        /// Escreve uma árvore equilibrada com `tris`, a partir do nível `nivel`, em `posicao`.
        fn equilibrar(&mut self, tris: &mut [TrianguloBvh], nivel: u32, posicao: usize) {
            self.parou = self.parou || (tris.len() >= MUITOS && (self.parar)());
            if self.parou {
                return;
            }
            let mut no = caixa_dos_triangulos(tris);
            if tris.len() <= self.por_folha || nivel >= self.maxima {
                no.contagem = tris.len() as u32;
                no.primeiro = self.saida_tris.len() as u32;
                self.saida_tris.extend_from_slice(tris);
                self.saida_nos[posicao] = no;
                return;
            }
            // O eixo em que os centros mais se espalham (três vezes o centro: só serve à ordem).
            let centro = |t: &TrianguloBvh, e: usize| 3.0 * t.v0[e] + t.e1[e] + t.e2[e];
            let espalhamento = |e: usize| {
                let (menor, maior) = tris
                    .iter()
                    .map(|t| centro(t, e))
                    .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), c| {
                        (a.min(c), b.max(c))
                    });
                maior - menor
            };
            let larguras = [espalhamento(0), espalhamento(1), espalhamento(2)];
            let eixo = (1..3).fold(0, |m, e| if larguras[e] > larguras[m] { e } else { m });
            let meio = tris.len().div_ceil(2);
            tris.select_nth_unstable_by(meio, |a, b| centro(a, eixo).total_cmp(&centro(b, eixo)));
            let filhos = self.reservar_filhos();
            no.primeiro = filhos as u32;
            self.saida_nos[posicao] = no;
            let (esquerda, direita) = tris.split_at_mut(meio);
            self.equilibrar(esquerda, nivel + 1, filhos);
            self.equilibrar(direita, nivel + 1, filhos + 1);
        }
    }
    if nos.is_empty() {
        return Some((Vec::new(), Vec::new()));
    }
    let mut l = Limite {
        parar,
        parou: false,
        nos,
        triangulos,
        maxima,
        por_folha: por_folha.max(1) as usize,
        medidas: medir_as_subarvores(nos),
        saida_nos: Vec::with_capacity(nos.len()),
        saida_tris: Vec::with_capacity(triangulos.len()),
    };
    l.saida_nos.push(NoBvh::default());
    l.emitir(0, 1, 0);
    (!l.parou && !parar()).then_some((l.saida_nos, l.saida_tris))
}

/// Quantas vezes é preciso dividir `n` triângulos ao meio para cada parte ter até `por_folha`.
fn divisoes_para_equilibrar(n: usize, por_folha: usize) -> u32 {
    let (mut n, mut vezes) = (n, 0);
    while n > por_folha {
        n = n.div_ceil(2);
        vezes += 1;
    }
    vezes
}

/// Triângulos e níveis da subárvore de cada nó (um nó que a raiz não alcança fica com zeros).
fn medir_as_subarvores(nos: &[NoBvh]) -> Vec<(u32, u32)> {
    let mut medidas = vec![(0, 0); nos.len()];
    // Pais antes dos filhos; de trás para a frente, os filhos já estão medidos.
    let mut ordem = Vec::with_capacity(nos.len());
    let mut pilha = vec![0u32];
    while let Some(i) = pilha.pop() {
        ordem.push(i);
        let n = &nos[i as usize];
        if n.contagem == 0 {
            pilha.extend([n.primeiro, n.primeiro + 1]);
        }
    }
    for &i in ordem.iter().rev() {
        let n = &nos[i as usize];
        medidas[i as usize] = if n.contagem > 0 {
            (n.contagem, 1)
        } else {
            let (a, b) = (
                medidas[n.primeiro as usize],
                medidas[n.primeiro as usize + 1],
            );
            (a.0 + b.0, 1 + a.1.max(b.1))
        };
    }
    medidas
}

/// Um nó (sem `contagem` nem `primeiro`) com a caixa conservadora que envolve `tris`.
fn caixa_dos_triangulos(tris: &[TrianguloBvh]) -> NoBvh {
    let (mut minimo, mut maximo) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for t in tris {
        for e in 0..3 {
            let (a, b, c) = (t.v0[e], t.v0[e] + t.e1[e], t.v0[e] + t.e2[e]);
            minimo[e] = minimo[e].min(a).min(b).min(c);
            maximo[e] = maximo[e].max(a).max(b).max(c);
        }
    }
    NoBvh {
        minimo: caixa_conservadora(minimo, -1.0),
        maximo: caixa_conservadora(maximo, 1.0),
        ..NoBvh::default()
    }
}

/// Profundidade, folhas, nós alcançáveis e triângulos nas folhas.
fn medir_a_arvore(bvh: &BvhPlana) -> (u32, usize, usize, usize) {
    if bvh.nos.is_empty() {
        return (0, 0, 0, 0);
    }
    let (mut maior, mut folhas, mut alcancados, mut nas_folhas) = (0u32, 0usize, 0usize, 0usize);
    let mut pilha = vec![(0u32, 1u32)];
    while let Some((i, prof)) = pilha.pop() {
        alcancados += 1;
        maior = maior.max(prof);
        let n = &bvh.nos[i as usize];
        if n.contagem > 0 {
            folhas += 1;
            nas_folhas += n.contagem as usize;
        } else {
            pilha.push((n.primeiro, prof + 1));
            pilha.push((n.primeiro + 1, prof + 1));
        }
    }
    (maior, folhas, alcancados, nas_folhas)
}

// ---------------------------------------------------------------------------------------------
// Reconstrução numa thread
// ---------------------------------------------------------------------------------------------

/// Um pedido de BVH.
struct Pedido {
    cena: Arc<CenaVista>,
    niveis: Option<Arc<NiveisDaCena>>,
    opcoes: OpcoesBvh,
    excluidos: Arc<BTreeSet<u32>>,
    epoca: u64,
}

#[derive(Default)]
struct Fila {
    /// O pedido mais novo que ainda não foi atendido.
    proxima: Option<Pedido>,
    /// Há uma thread viva.
    rodando: bool,
    /// O último resultado, esperando quem o pegue.
    entrega: Option<Arc<BvhPlana>>,
    /// Por que o último pedido não deu em nada (um pedido novo ou um cancelamento limpa).
    falha: Option<ErroBvh>,
}

struct Estado {
    fila: Mutex<Fila>,
    /// Sobe a cada pedido novo e a cada cancelamento: a montagem em curso é descartada se a época
    /// dela já passou.
    epoca: AtomicU64,
    /// Avisa que há um resultado novo (acorda a interface).
    avisar: Box<dyn Fn() + Send + Sync>,
}

fn travar(f: &Mutex<Fila>) -> MutexGuard<'_, Fila> {
    f.lock().unwrap_or_else(|e| e.into_inner())
}

/// Reconstrói a BVH numa thread quando a cena muda (ver "Montagem cancelável" no
/// [módulo](self)). Quem usa pede a BVH da cena atual com [`pedir`](Self::pedir) e pega o
/// resultado com [`receber`](Self::receber) quando quiser; um pedido novo cancela o anterior.
pub struct ReconstrutorDaBvh {
    estado: Arc<Estado>,
}

impl Default for ReconstrutorDaBvh {
    fn default() -> Self {
        Self::novo(|| {})
    }
}

impl ReconstrutorDaBvh {
    /// `avisar` roda (na thread de montagem) quando há um resultado novo para pegar ou a montagem
    /// falhou ([`falha`](Self::falha)).
    pub fn novo(avisar: impl Fn() + Send + Sync + 'static) -> Self {
        ReconstrutorDaBvh {
            estado: Arc::new(Estado {
                fila: Mutex::new(Fila::default()),
                epoca: AtomicU64::new(0),
                avisar: Box::new(avisar),
            }),
        }
    }

    /// Pede a BVH da cena. Cancela a montagem em curso e o resultado que ainda não foi pego (a
    /// cena que eles refletem já não vale). Não bloqueia.
    pub fn pedir(
        &self,
        cena: Arc<CenaVista>,
        niveis: Option<Arc<NiveisDaCena>>,
        opcoes: OpcoesBvh,
    ) {
        self.pedir_com_excluidos(cena, niveis, opcoes, Arc::new(BTreeSet::new()));
    }

    /// Como [`pedir`](Self::pedir), mas deixando de fora da BVH os objetos cujos `id`s estão em
    /// `excluidos` (fusível do render).
    pub fn pedir_com_excluidos(
        &self,
        cena: Arc<CenaVista>,
        niveis: Option<Arc<NiveisDaCena>>,
        opcoes: OpcoesBvh,
        excluidos: Arc<BTreeSet<u32>>,
    ) {
        let lancar = {
            let mut f = travar(&self.estado.fila);
            let epoca = self.estado.epoca.fetch_add(1, Ordering::SeqCst) + 1;
            f.proxima = Some(Pedido {
                cena,
                niveis,
                opcoes,
                excluidos,
                epoca,
            });
            f.entrega = None;
            f.falha = None;
            !std::mem::replace(&mut f.rodando, true)
        };
        if lancar {
            let estado = Arc::clone(&self.estado);
            let lancada = std::thread::Builder::new()
                .name("bvh-da-luz-indireta".into())
                .spawn(move || trabalhar(&estado));
            if lancada.is_err() {
                let mut f = travar(&self.estado.fila);
                f.rodando = false;
                f.proxima = None;
                f.falha = Some(ErroBvh::SemThread);
            }
        }
    }

    /// Cancela a montagem em curso e descarta o que esperava na fila ou na entrega.
    pub fn cancelar(&self) {
        let mut f = travar(&self.estado.fila);
        self.estado.epoca.fetch_add(1, Ordering::SeqCst);
        f.proxima = None;
        f.entrega = None;
        f.falha = None;
    }

    /// O resultado novo, se uma montagem terminou desde a última chamada.
    pub fn receber(&self) -> Option<Arc<BvhPlana>> {
        travar(&self.estado.fila).entrega.take()
    }

    /// Por que o último pedido falhou (`None` enquanto monta, se deu certo ou se foi cancelado).
    pub fn falha(&self) -> Option<ErroBvh> {
        travar(&self.estado.fila).falha
    }

    /// Há uma montagem em curso ou esperando.
    pub fn ocupado(&self) -> bool {
        let f = travar(&self.estado.fila);
        f.rodando || f.proxima.is_some()
    }

    /// Há um pedido na fila que a thread ainda **não começou** a atender (os testes usam para
    /// saber quando uma montagem já está em curso).
    pub fn em_espera(&self) -> bool {
        travar(&self.estado.fila).proxima.is_some()
    }
}

impl Drop for ReconstrutorDaBvh {
    /// Fechar a vista cancela: a montagem órfã vê a época passar na próxima conferência, termina
    /// sem entregar e solta a memória (o pico dela é de ~0,85 GiB nas cenas grandes).
    fn drop(&mut self) {
        self.cancelar();
    }
}

/// Guarda da thread de montagem: se ela sair por pânico (a malha, ou o `avisar`), a fila não fica
/// com `rodando = true` para sempre (o que impediria qualquer pedido novo de lançar outra thread).
struct SaidaDaThread<'a>(&'a Estado);

impl Drop for SaidaDaThread<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            travar(&self.0.fila).rodando = false;
        }
    }
}

/// O corpo da thread: atende os pedidos até a fila esvaziar.
fn trabalhar(estado: &Estado) {
    let _guarda = SaidaDaThread(estado);
    loop {
        let pedido = {
            let mut f = travar(&estado.fila);
            match f.proxima.take() {
                Some(p) => p,
                None => {
                    f.rodando = false;
                    return;
                }
            }
        };
        let parar = || estado.epoca.load(Ordering::SeqCst) != pedido.epoca;
        // Uma malha que derrube a montagem não derruba o programa: fica sem BVH, com o motivo.
        let feita = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            montar_cancelavel_sem_objetos(
                &pedido.cena,
                pedido.niveis.as_deref(),
                &pedido.opcoes,
                &pedido.excluidos,
                &parar,
            )
        }))
        .unwrap_or(Err(ErroBvh::Interrompida));
        // A conferência da época é feita **dentro** do lock da entrega.
        let mut f = travar(&estado.fila);
        if !parar() {
            match feita {
                Ok(bvh) => f.entrega = Some(Arc::new(bvh)),
                Err(e) => f.falha = Some(e),
            }
            drop(f);
            // Um `avisar` que entra em pânico não derruba a thread nem trava a fila.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                (estado.avisar)();
            }));
        }
    }
}

#[cfg(test)]
mod testes_internos {
    use super::*;

    /// Um embaralhamento fixo de `0..n`.
    fn permutacao(n: u32, semente: u64) -> Vec<u32> {
        let mut v: Vec<u32> = (0..n).collect();
        let mut s = semente;
        for i in (1..v.len()).rev() {
            s = s
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            v.swap(i, ((s >> 33) as usize) % (i + 1));
        }
        v
    }

    #[test]
    fn permutar_no_lugar_da_o_mesmo_que_copiar_pelos_indices() {
        for n in [0u32, 1, 2, 3, 100, 1000, 4097] {
            for semente in [1u64, 2, 3] {
                let indices = permutacao(n, semente);
                let original: Vec<u32> = (0..n).map(|i| i * 3 + 1).collect();
                let esperado: Vec<u32> = indices.iter().map(|&i| original[i as usize]).collect();
                let mut v = original.clone();
                assert!(permutar_no_lugar(&mut v, &indices));
                assert_eq!(v, esperado, "n = {n}");
            }
        }
        // A identidade e um único ciclo grande.
        let mut v: Vec<u32> = (0..50).collect();
        assert!(permutar_no_lugar(&mut v, &(0..50).collect::<Vec<_>>()));
        assert_eq!(v, (0..50).collect::<Vec<_>>());
        let ciclo: Vec<u32> = (0..50).map(|i| (i + 1) % 50).collect();
        let mut v: Vec<u32> = (0..50).collect();
        assert!(permutar_no_lugar(&mut v, &ciclo));
        assert_eq!(v, ciclo);
    }

    #[test]
    fn permutar_no_lugar_recusa_o_que_nao_e_permutacao_sem_mexer() {
        for indices in [
            vec![0u32, 0, 1],
            vec![0, 1],
            vec![0, 1, 3],
            vec![0, 1, 2, 3],
        ] {
            let mut v = vec![10u32, 20, 30];
            assert!(!permutar_no_lugar(&mut v, &indices), "{indices:?}");
            assert_eq!(v, [10, 20, 30]);
        }
    }

    /// Uma árvore em corrente: cada nó interno tem uma folha de um triângulo e o resto da corrente.
    fn corrente(n: u32) -> (Vec<NoBvh>, Vec<TrianguloBvh>) {
        let tris: Vec<TrianguloBvh> = (0..n)
            .map(|i| TrianguloBvh {
                v0: [i as f32 * 10.0, (i % 7) as f32, 0.0],
                e1: [8.0, 0.0, 0.0],
                e2: [0.0, 8.0, 1.0],
                objeto: i,
                ..TrianguloBvh::default()
            })
            .collect();
        let mut nos = vec![NoBvh::default()];
        let mut atual = 0;
        for i in 0..n {
            let resto = &tris[i as usize..];
            nos[atual] = caixa_dos_triangulos(resto);
            if resto.len() == 1 {
                (nos[atual].contagem, nos[atual].primeiro) = (1, i);
                break;
            }
            let filhos = nos.len();
            nos[atual].primeiro = filhos as u32;
            let folha = NoBvh {
                contagem: 1,
                primeiro: i,
                ..caixa_dos_triangulos(&resto[..1])
            };
            nos.extend([folha, NoBvh::default()]);
            atual = filhos + 1;
        }
        (nos, tris)
    }

    #[test]
    fn uma_arvore_de_centenas_de_niveis_cabe_na_pilha_sem_folhas_gigantes() {
        for (n, maxima) in [(300, 64), (5000, 64), (5000, 32), (60, 64), (5, 3)] {
            let (nos, tris) = corrente(n);
            let medir = |nos: &[NoBvh]| {
                let medidas = medir_as_subarvores(nos);
                (medidas[0].0, medidas[0].1)
            };
            assert_eq!(medir(&nos), (n, n), "a corrente do teste");
            let (nos, saida) = limitar_a_profundidade(&nos, &tris, maxima, 4, &|| false).unwrap();
            let (quantos, niveis) = medir(&nos);
            assert_eq!(quantos, n);
            assert!(niveis <= maxima, "{n} em {maxima}: {niveis} níveis");
            let maior = nos.iter().map(|n| n.contagem).max().unwrap_or(0);
            assert!(maior <= 4, "{n} em {maxima}: folha de {maior}");
            // Nenhum triângulo se perde nem se repete.
            let mut ids: Vec<u32> = saida.iter().map(|t| t.objeto).collect();
            ids.sort_unstable();
            assert_eq!(ids, (0..n).collect::<Vec<_>>());
            // Cada folha está dentro da caixa de todos os nós acima dela.
            let mut pilha = vec![(0usize, [f32::NEG_INFINITY; 3], [f32::INFINITY; 3])];
            while let Some((i, minimo, maximo)) = pilha.pop() {
                let no = nos[i];
                if no.contagem == 0 {
                    let mn = std::array::from_fn(|e| no.minimo[e].max(minimo[e]));
                    let mx = std::array::from_fn(|e| no.maximo[e].min(maximo[e]));
                    pilha.push((no.primeiro as usize, mn, mx));
                    pilha.push((no.primeiro as usize + 1, mn, mx));
                    continue;
                }
                let (a, b) = (no.primeiro as usize, (no.primeiro + no.contagem) as usize);
                for t in &saida[a..b] {
                    for e in 0..3 {
                        for p in [t.v0[e], t.v0[e] + t.e1[e], t.v0[e] + t.e2[e]] {
                            assert!(minimo[e] <= p && p <= maximo[e]);
                            assert!(no.minimo[e] <= p && p <= no.maximo[e]);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn triangulos_no_mesmo_lugar_tambem_sao_divididos() {
        // Centros iguais não têm eixo que os separe: a divisão é por quantidade, então termina.
        let (nos, mut tris) = corrente(1000);
        for t in &mut tris {
            t.v0 = [1.0, 2.0, 3.0];
        }
        let (nos, saida) = limitar_a_profundidade(&nos, &tris, 64, 4, &|| false).unwrap();
        assert_eq!(saida.len(), 1000);
        assert!(medir_as_subarvores(&nos)[0].1 <= 64);
        assert!(nos.iter().all(|n| n.contagem <= 4));
    }

    #[test]
    fn refazer_a_arvore_funda_para_no_meio_quando_pedem() {
        let (nos, tris) = corrente(12_000);
        // Para na n-ésima consulta: antes de refazer e no meio das divisões.
        for n in [1, 3] {
            let consultas = std::cell::Cell::new(0);
            let parar = || {
                consultas.set(consultas.get() + 1);
                consultas.get() >= n
            };
            assert!(limitar_a_profundidade(&nos, &tris, 64, 4, &parar).is_none());
            assert_eq!(consultas.get(), n, "continuou depois do pedido");
        }
    }

    #[test]
    fn a_caixa_conservadora_envolve_o_canto_com_folga_relativa_e_absoluta() {
        let min = caixa_conservadora([-1000.0, 0.0, 2.0], -1.0);
        let max = caixa_conservadora([-1000.0, 0.0, 2.0], 1.0);
        for e in 0..3 {
            assert!(min[e] < [-1000.0f32, 0.0, 2.0][e]);
            assert!(max[e] > [-1000.0f32, 0.0, 2.0][e]);
        }
        // Em 0 vale a folga absoluta (1e-4 mm); em 1000 mm, a relativa (~1e-3 mm).
        assert!((max[1] - 1e-4).abs() < 1e-9);
        assert!((min[0] + 1000.0) < -9.0e-4 && (min[0] + 1000.0) > -1.1e-3);
    }
}
