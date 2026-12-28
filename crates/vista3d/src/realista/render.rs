//! O desenho do modo Realista na GPU (wgpu 30, só o que o WebGPU e os limites "downlevel" do Slint
//! garantem: passes de render, sem compute, sem buffers de armazenamento, texturas até 2048).
//!
//! # Passes de um quadro
//!
//! 1. **Sombras** (se o sol está acima do horizonte): um passe de profundidade por cascata
//!    (`Depth32Float`, camadas de uma textura em array).
//! 2. **Profundidade** da câmera (sem deslocamento) e **GTAO** em tela cheia (`R16Float`), com
//!    dois desfoques bilaterais. O ruído é fixo por pixel.
//! 3. Para cada amostra do acúmulo (1 na navegação; 4 na imagem final): profundidade com
//!    deslocamento subpixel (Halton 2,3), **sombreamento PBR** em `Rgba16Float` (sol com
//!    cascatas, IBL difuso por harmônicos esféricos e especular da cubemap pré-filtrada, tabela
//!    BRDF), **céu** onde não há geometria e **curva de tom AgX** somada (com peso `1/N`) ao
//!    buffer acumulado.
//! 4. **Passe final**: FXAA (navegação) e dither fixo, gravados na textura de cor do
//!    [`Renderizador`](crate::Renderizador) (`FORMATO_COR`).
//!
//! O céu e a luz de ambiente (CPU, [`super::ibl`]) só são refeitos quando o céu, o sol ou a
//! qualidade mudam (chave [`ChaveCeu`]).
//!
//! # Determinismo
//!
//! Nada lê o relógio nem sorteia: o ruído do GTAO e o dither são funções do pixel; os
//! deslocamentos do acúmulo e do pré-filtro são sequências fixas. A mesma cena e as mesmas
//! opções dão os mesmos bytes no mesmo dispositivo. Entre GPUs diferentes a igualdade de bytes
//! **não** é exigida (arredondamentos de `f16`, de funções transcendentais e de filtros variam).

use std::sync::Arc;

use bytemuck::{Pod, Zeroable, cast_slice};

use crate::camera::CameraVista;
use crate::cena::CenaVista;
use crate::desenho::{
    BaseDoGrupo, EstatisticasDeDesenho, LayoutDeMalhas, PlanoDeDesenho, Planos, Volume,
};
use crate::gpu::{BlocoDeNivelNaGpu, BlocoNaGpu, GrupoInstanciadoNaGpu};
use crate::matematica::{Caixa3, Mat4, V3, inversa, para_f32};
use crate::montagem::DadosInstancia;
use std::ops::Range;

use super::cascatas::{self, Cascata, ConfigCascatas};
use super::ceu::{self, Ceu, CeuPreetham, NITS_POR_UNIDADE_HDR, TURBIDEZ_PADRAO};
use super::compat::{self, Capacidades};
use super::espelhos::{self, PlanoEspelho, VistaEspelhada};
use super::hdr::ImagemHdr;
use super::ibl::{
    self, ESCALA_AMBIENTE, LADO_TABELA_BRDF, bytes_rgba16f, f32_para_f16, prefiltrar, projetar_sh,
    tabela_brdf,
};
use super::janela::{JanelaImagem, com_janela};
use super::luzes::{self, SombraSpot};
use super::luzes_gpu::{self, RecursosLuzes};
use super::materiais::{
    CamadasDaTextura, DadosVertice, cena_tem_vidro, dimensoes_da_textura,
    indices_da_malha_no_intervalo, indices_diretos_do_intervalo,
    para_cada_dados_da_malha_no_intervalo, para_cada_dados_diretos_do_intervalo, texels_da_tabela,
};
use super::memoria::{
    BYTES_MATERIAIS_VAZIOS, BYTES_PROFUNDIDADE, BYTES_RG16F, BYTES_RGBA16F, BYTES_RGBA32F,
    BYTES_UNIFORMES, MemoriaRealista, bytes_de_textura, camadas_de_sombra,
    dimensoes_da_equirretangular, niveis_do_cubo,
};
use super::opcoes::{ESPELHOS_MAXIMOS, OpcoesRealista, QualidadeRealista};
use super::sol::iluminancia_do_sol;
use super::texturas::gpu::{
    FORMATO_COR as FORMATO_TEX_COR, FORMATO_NORMAL as FORMATO_TEX_NORMAL, GeradorGpu, Tarefa,
};
use super::texturas::{self, FonteTextura, TexturaCena};

#[cfg(feature = "exemplos")]
pub mod compor_sintetico;
pub mod indireta_vista;
pub mod passes;

use indireta_vista::{EtapaDoReinicio, RecursosIndireta};
pub use passes::{
    BYTES_POR_PIXEL_DOS_PASSES, FORMATO_PASSES, LINHAS_POR_FAIXA, PassesBrutosDoBloco,
};

const FORMATO_HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const FORMATO_AO: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;
const FORMATO_PROFUNDIDADE: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Camadas máximas por array de textura (o WebGL2 garante 256; sobra folga).
pub const CAMADAS_MAXIMAS_TEXTURA: usize = 128;
/// Cosseno do raio angular do disco do sol (0,2666°).
pub(crate) const COS_RAIO_DO_SOL: f32 = 0.999_989_2;
/// Espaçamento das matrizes das cascatas no buffer (alinhamento de deslocamento dinâmico do
/// uniforme sob os limites "downlevel").
const PASSO_CASCATA: u64 = 256;
/// Entradas do buffer de matrizes de sombra: 4 cascatas do sol e 4 spots (nessa ordem).
const ENTRADAS_DE_SOMBRA: u64 = 8;
/// Primeira entrada dos spots no buffer de matrizes.
const PRIMEIRA_ENTRADA_SPOT: u64 = 4;

/// Uniformes de um quadro. Precisa casar com `struct GR` de `shader.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GlobaisRealista {
    vp: [f32; 16],
    vp_inv: [f32; 16],
    proj_inv: [f32; 16],
    cascata: [[f32; 16]; 4],
    divisoes: [f32; 4],
    texel_sombra: [f32; 4],
    olho: [f32; 4],
    para_olho: [f32; 4],
    frente: [f32; 4],
    sol_dir: [f32; 4],
    sol_cor: [f32; 4],
    sh: [[f32; 4]; 9],
    p0: [f32; 4],
    p1: [f32; 4],
    p2: [f32; 4],
    p3: [f32; 4],
    p4: [f32; 4],
    p5: [f32; 4],
    /// Matriz (mundo relativo → recorte) de cada spot com sombra.
    luz_sombra: [[f32; 16]; 4],
    /// x: regiões na horizontal; y: quantidade de luzes; z: lado da região (px); w: lado do mapa
    /// de sombra dos spots (texels).
    p6: [f32; 4],
    /// Plano `(normal, d)` de cada espelho planar deste quadro (mundo relativo).
    espelho_plano: [[f32; 4]; 2],
    /// x: quantos espelhos planares o quadro tem (0 na passada que desenha o reflexo).
    p7: [f32; 4],
    /// Direção da imagem para a direita, no mundo relativo (os passes da IA).
    cam_direita: [f32; 4],
    /// Direção da imagem para cima, no mundo relativo (os passes da IA).
    cam_cima: [f32; 4],
    /// Janela do bloco: x e y do canto do alvo na imagem inteira (px), z e w: tamanho da imagem
    /// inteira (px). `w = 0`: sem janela (o alvo é a imagem inteira).
    janela: [f32; 4],
}

/// Quanto a cena se estende a partir do olho (distância ao canto mais longe da caixa), para limitar
/// o volume que cada região da grade de luzes enxerga. `olho` e a caixa em relação a `origem`;
/// sem caixa (cena vazia), vale o `longe` da câmera.
fn fundo_da_cena(olho: V3, caixa: &Caixa3, origem: V3, longe: f64) -> f64 {
    if caixa.e_vazia() {
        return longe;
    }
    caixa
        .cantos()
        .iter()
        .map(|c| {
            let d = [
                c[0] - origem[0] - olho[0],
                c[1] - origem[1] - olho[1],
                c[2] - origem[2] - olho[2],
            ];
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        })
        .fold(0.0, f64::max)
        .min(longe)
        .max(1.0)
}

/// O que as luzes e os espelhos dizem sobre o quadro (para os uniformes).
struct LuzesDoQuadro<'a> {
    n: usize,
    regioes_x: u32,
    sombras: &'a [SombraSpot],
    espelhos: &'a [VistaEspelhada],
}

/// A cena desenhada vista pelos espelhos planares: uma camada (cor HDR) por espelho e uma
/// profundidade para a passada do reflexo (reaproveitada de um espelho para o outro).
struct EspelhosGpu {
    largura: u32,
    altura: u32,
    cor: wgpu::Texture,
    vista_array: wgpu::TextureView,
    vistas: Vec<wgpu::TextureView>,
    profundidade: wgpu::Texture,
    vista_profundidade: wgpu::TextureView,
}

/// O que identifica o céu já calculado: se a chave não muda, o céu não é refeito.
///
/// O HDR de arquivo entra na chave **segurando o `Arc`** e comparando com [`Arc::ptr_eq`]: guardar
/// só o endereço (`Arc::as_ptr`) deixaria um HDR novo, alocado no mesmo endereço de um antigo já
/// solto, passar por igual (problema ABA) e o céu não seria refeito. Enquanto a chave guarda o
/// `Arc`, o endereço não pode ser reusado por outro.
#[derive(Clone)]
struct ChaveCeu {
    /// 0 procedural, 1 HDR embutido, 2 HDR de arquivo.
    tipo: u8,
    turbidez: u64,
    sol: [u32; 3],
    lux: [u32; 3],
    arquivo: Option<Arc<ImagemHdr>>,
    resolucao: u32,
}

impl PartialEq for ChaveCeu {
    fn eq(&self, o: &Self) -> bool {
        let mesmo_arquivo = match (&self.arquivo, &o.arquivo) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        };
        mesmo_arquivo
            && self.tipo == o.tipo
            && self.turbidez == o.turbidez
            && self.sol == o.sol
            && self.lux == o.lux
            && self.resolucao == o.resolucao
    }
}

struct CeuGpu {
    chave: ChaveCeu,
    cubo: wgpu::Texture,
    vista_cubo: wgpu::TextureView,
    equirret: wgpu::Texture,
    vista_equirret: wgpu::TextureView,
    sh: [[f32; 4]; 9],
    niveis: u32,
}

struct SombraGpu {
    tamanho: u32,
    camadas: u32,
    vista_array: wgpu::TextureView,
    vistas: Vec<wgpu::TextureView>,
}

struct AlvosRealista {
    largura: u32,
    altura: u32,
    hdr: wgpu::Texture,
    profundidade: wgpu::Texture,
    ao_a: wgpu::Texture,
    ao_b: wgpu::Texture,
    acumulado: wgpu::Texture,
}

struct CenaGpu {
    /// Os recursos do Realista de cada bloco da malha direta (o mesmo índice do bloco de vértices).
    blocos: Vec<BlocoRealista>,
    /// Os recursos do Realista de cada grupo instanciado (um `Vec<BlocoRealista>` por grupo).
    instanciados: Vec<Vec<BlocoRealista>>,
    /// Vértices efetivamente alocados na GPU (diretos + uma cópia de cada malha-base instanciada).
    n_vertices: u32,
    /// Há triângulos de vidro: os passes opacos desenham só os índices opacos.
    com_vidro: bool,
    /// Os planos de espelho da cena (calculados uma vez, ao receber a cena).
    planos_espelho: Vec<PlanoEspelho>,
    vista_materiais: wgpu::TextureView,
    bytes_materiais: u64,
}

/// Os recursos do Realista de um bloco da malha (ver [`crate::blocos`]): os dados por vértice (aparência
/// e UV) e, com vidro na cena, as listas de índices dos triângulos opacos e de vidro **do bloco**, com a
/// quantidade de índices de cada uma. Os vértices vêm de [`BlocoNaGpu`], no mesmo índice.
struct BlocoRealista {
    aparencias: Option<wgpu::Buffer>,
    indices_opacos: Option<(wgpu::Buffer, u32)>,
    indices_vidro: Option<(wgpu::Buffer, u32)>,
}

/// Liga a malha de um bloco para um desenho: os vértices (buffer 0) e, se `com_aparencias`, os dados
/// por vértice do Realista (buffer 1). `false` se o bloco não tem os dados e não se desenha.
fn ligar_bloco(
    p: &mut wgpu::RenderPass<'_>,
    bloco: &BlocoNaGpu,
    recursos: &BlocoRealista,
    com_aparencias: bool,
) -> bool {
    p.set_vertex_buffer(0, bloco.vertices.slice(..));
    if com_aparencias {
        match &recursos.aparencias {
            Some(a) => p.set_vertex_buffer(1, a.slice(..)),
            None => return false,
        }
    }
    true
}

/// Os arrays de textura dos materiais (cor + rugosidade, normais) e o que se sabe deles.
struct TexturasGpu {
    /// Chaves (das fontes) na ordem das camadas de cor, o lado e quantas fontes (na ordem) cabem
    /// nas camadas de cor: iguais = não refaz.
    chaves: Vec<u64>,
    lado: u32,
    limite_cor: usize,
    cor: wgpu::Texture,
    vista_cor: wgpu::TextureView,
    normal: wgpu::Texture,
    vista_normal: wgpu::TextureView,
    camadas_cor: u32,
    camadas_normal: u32,
    /// Nenhuma textura tem normal: o array de normais é de 1 x 1.
    sem_normais: bool,
    /// Onde cada fonte (na ordem de `chaves`) ficou, e por que as que não puderam ser usadas
    /// ficaram de fora (índice da fonte e o motivo).
    por_fonte: Vec<Option<CamadasDaTextura>>,
    erros: Vec<(usize, String)>,
    /// Onde cada textura da cena (por índice) ficou: refeito cada vez que o conjunto entra em uso.
    camadas: Vec<Option<CamadasDaTextura>>,
}

impl TexturasGpu {
    /// Bytes de GPU dos dois arrays (com os mipmaps).
    fn bytes(&self) -> u64 {
        let n = texturas::mips::niveis_da_cadeia(self.lado);
        let lado_normal = self.lado_do_normal();
        bytes_de_textura(self.lado, self.lado, self.camadas_cor, n, 4)
            + bytes_de_textura(
                lado_normal,
                lado_normal,
                self.camadas_normal,
                texturas::mips::niveis_da_cadeia(lado_normal),
                4,
            )
    }

    /// O lado do array de normais: o da textura, ou 1 quando nenhuma textura tem relevo (só
    /// fotos), para não gastar dezenas de MiB num array que ninguém lê.
    fn lado_do_normal(&self) -> u32 {
        if self.sem_normais { 1 } else { self.lado }
    }
}

/// O que o [`Renderizador`](crate::Renderizador) entrega a cada quadro.
#[derive(Clone, Copy)]
pub struct ContextoRealista<'a> {
    pub camera: &'a CameraVista,
    pub largura: u32,
    pub altura: u32,
    /// Origem (em `f64`) a que os vértices da GPU são relativos.
    pub origem: V3,
    /// Caixa da cena (para o alcance das cascatas).
    pub caixa: Caixa3,
    /// Os blocos de vértices do passe de cor (32 bytes por vértice, ver [`crate::blocos`]); `None` se a
    /// cena não tem triângulos diretos.
    pub geometria: Option<&'a [BlocoNaGpu]>,
    /// Grupos de decorações instanciadas (uma malha-base + buffer de instâncias por grupo).
    pub instanciados: &'a [GrupoInstanciadoNaGpu],
    /// Onde cada objeto está no buffer (para o recorte pela visão e os níveis); `None` = desenha
    /// tudo de uma vez.
    pub layout: Option<&'a LayoutDeMalhas>,
    /// Os níveis simplificados (vértices e dados por vértice) a usar neste quadro, ou `None` para
    /// a malha completa (imagem final, exportação).
    pub niveis: Option<NiveisParaDesenho<'a>>,
    /// Textura de cor de destino (`FORMATO_COR`).
    pub destino: &'a wgpu::Texture,
    pub opcoes: &'a OpcoesRealista,
    /// Onde o alvo fica dentro de uma imagem maior (exportação em blocos); `None` = o alvo é a
    /// imagem inteira. Com janela, `largura` e `altura` são as do **alvo** e a proporção da câmera
    /// é a da imagem inteira.
    pub janela: Option<JanelaImagem>,
    /// O quadro faz parte de uma exportação de imagem (`exportar_imagem`). A luz indireta da vista
    /// nunca roda numa exportação, mesmo em qualidade de navegação e em bloco único.
    pub exportando: bool,
}

/// Os blocos dos níveis simplificados: vértices (como o buffer principal) e os dados por vértice do
/// Realista (aparência e UV) de cada bloco.
#[derive(Clone, Copy)]
pub struct NiveisParaDesenho<'a> {
    pub blocos: &'a [BlocoDeNivelNaGpu],
}

impl ContextoRealista<'_> {
    /// A proporção (largura / altura) da imagem inteira: a da câmera.
    fn aspecto(&self) -> f64 {
        match &self.janela {
            Some(j) => f64::from(j.largura_total.max(1)) / f64::from(j.altura_total.max(1)),
            None => f64::from(self.largura.max(1)) / f64::from(self.altura.max(1)),
        }
    }

    /// Uma matriz da imagem inteira levada para o alvo.
    fn na_janela(&self, m: &Mat4) -> Mat4 {
        com_janela(m, self.janela.as_ref(), self.largura, self.altura)
    }
}

/// Desenha o modo Realista. Ver o [módulo](self).
pub struct RenderRealista {
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// O que a placa deixa fazer e os formatos de alvo que saíram disso.
    capacidades: Capacidades,
    formato_hdr: wgpu::TextureFormat,
    formato_ao: wgpu::TextureFormat,
    globais: wgpu::Buffer,
    grupo_globais: wgpu::BindGroup,
    buffer_cascatas: wgpu::Buffer,
    grupo_cascata: wgpu::BindGroup,
    layout_cena: wgpu::BindGroupLayout,
    layout_ao: wgpu::BindGroupLayout,
    layout_desfoque: wgpu::BindGroupLayout,
    layout_tom: wgpu::BindGroupLayout,
    layout_final: wgpu::BindGroupLayout,
    pipeline_pre: wgpu::RenderPipeline,
    pipeline_pre_instanciado: wgpu::RenderPipeline,
    pipeline_sombra: wgpu::RenderPipeline,
    pipeline_sombra_instanciado: wgpu::RenderPipeline,
    pipeline_ao: wgpu::RenderPipeline,
    pipeline_desfoque_h: wgpu::RenderPipeline,
    pipeline_desfoque_v: wgpu::RenderPipeline,
    pipeline_principal: wgpu::RenderPipeline,
    pipeline_principal_instanciado: wgpu::RenderPipeline,
    pipeline_ceu: wgpu::RenderPipeline,
    pipeline_vidro_filtro: wgpu::RenderPipeline,
    pipeline_vidro_filtro_instanciado: wgpu::RenderPipeline,
    pipeline_vidro_soma: wgpu::RenderPipeline,
    pipeline_vidro_soma_instanciado: wgpu::RenderPipeline,
    pipeline_tom: wgpu::RenderPipeline,
    pipeline_final: wgpu::RenderPipeline,
    amostrador_comparacao: wgpu::Sampler,
    amostrador_linear: wgpu::Sampler,
    amostrador_equirret: wgpu::Sampler,
    vista_tabela_brdf: wgpu::TextureView,
    /// Tabela de materiais de 1024 x 1 texels, para o quadro sem cena (criada uma vez).
    vista_materiais_vazios: wgpu::TextureView,
    /// Arrays de 2 camadas 1 x 1 para quando a cena não tem textura (o layout pede o recurso).
    vista_tex_cor_vazia: wgpu::TextureView,
    vista_tex_normal_vazia: wgpu::TextureView,
    amostrador_textura: wgpu::Sampler,
    /// Imagens do catálogo já decodificadas, e os pipelines do gerador (criados na 1ª textura).
    gerador: Option<GeradorGpu>,
    /// Quantos conjuntos de textura foram gerados na GPU (os que voltaram do guardado não contam).
    conjuntos_gerados: u64,
    luzes: RecursosLuzes,
    /// O último agrupamento de luzes de cada vista (câmera e espelhos).
    agrupamentos: luzes::CacheDeAgrupamentos,
    /// Reflexo planar: o par (uniformes, grupo) de cada espelho, a camada vazia e os alvos.
    globais_espelho: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
    vista_espelho_vazio: wgpu::TextureView,
    espelhos: Option<EspelhosGpu>,
    cena_atual: Option<Arc<CenaVista>>,
    texturas: Option<TexturasGpu>,
    /// Conjuntos que saíram de uso e ficam na GPU para voltar sem gerar (do mais antigo ao mais
    /// recente).
    texturas_guardadas: Vec<TexturasGpu>,
    /// O maior orçamento de texturas (MiB) que este renderizador já usou: o teto do que fica
    /// guardado (uma máquina que trabalha sempre com 64 MiB não guarda 384).
    maior_orcamento_mib: u32,
    /// A tabela de materiais precisa ser refeita (cena nova ou texturas novas).
    tabela_pendente: bool,
    /// Avisos para o usuário (textura que não pôde ser lida, orçamento reduzido...).
    avisos: Vec<String>,
    cena: Option<CenaGpu>,
    ceu: Option<CeuGpu>,
    sombra: Option<SombraGpu>,
    alvos: Option<AlvosRealista>,
    /// O módulo de shader e o layout de pipeline da cena, guardados para criar o pipeline dos
    /// passes da IA só quando eles forem pedidos.
    shader: wgpu::ShaderModule,
    layout_pipeline_cena: wgpu::PipelineLayout,
    pipeline_passes: Option<wgpu::RenderPipeline>,
    pipeline_passes_instanciado: Option<wgpu::RenderPipeline>,
    alvos_passes: Option<passes::AlvosPasses>,
    /// A luz indireta progressiva (BVH, acumulador, caches; ver [`indireta_vista`]).
    indireta: RecursosIndireta,
    /// Tamanho e janela do último quadro desenhado (os passes só valem para ele).
    ultimo_quadro: Option<(u32, u32, Option<JanelaImagem>)>,
    /// O que a passada da câmera do último quadro desenhou (recorte e níveis).
    estatisticas: Option<EstatisticasDeDesenho>,
}

/// Bytes por texel dos formatos de alvo que o Realista escolhe.
fn bytes_do_formato(f: wgpu::TextureFormat) -> u64 {
    match f {
        wgpu::TextureFormat::Rgba16Float => BYTES_RGBA16F,
        wgpu::TextureFormat::R16Float => super::memoria::BYTES_R16F,
        wgpu::TextureFormat::R8Unorm => 1,
        _ => 4,
    }
}

fn sequencia_de_halton(mut i: u32, base: u32) -> f64 {
    let (mut f, mut r) = (1.0, 0.0);
    while i > 0 {
        f /= f64::from(base);
        r += f * f64::from(i % base);
        i /= base;
    }
    r
}

/// Deslocamento subpixel (em pixels, −0,5..0,5) da amostra `k` de `n`: nenhum se `n == 1`.
///
/// A sequência de Halton (2, 3) menos 0,5 **não tem média zero** (com 4 amostras a média é
/// (−0,094; −0,111) px): a imagem final de várias amostras fica deslocada cerca de 0,1 px para cima
/// e para a esquerda em relação aos passes da IA, que são desenhados no **centro do pixel**, sem
/// deslocamento. É desprezível para a IA e não foi corrigido porque centralizar a sequência mudaria
/// os bytes da imagem final (ver "Deslocamento de 0,1 px" na especificação).
pub fn deslocamento_subpixel(k: u32, n: u32) -> (f64, f64) {
    if n <= 1 {
        return (0.0, 0.0);
    }
    (
        sequencia_de_halton(k + 1, 2) - 0.5,
        sequencia_de_halton(k + 1, 3) - 0.5,
    )
}

/// Soma o deslocamento subpixel (em pixels) à matriz de recorte.
fn com_deslocamento(vp: &Mat4, dx_px: f64, dy_px: f64, largura: u32, altura: u32) -> Mat4 {
    let (dx, dy) = (
        2.0 * dx_px / f64::from(largura.max(1)),
        -2.0 * dy_px / f64::from(altura.max(1)),
    );
    let mut m = *vp;
    for c in 0..4 {
        m[c * 4] += dx * vp[c * 4 + 3];
        m[c * 4 + 1] += dy * vp[c * 4 + 3];
    }
    m
}

fn vec4(v: [f32; 3], w: f32) -> [f32; 4] {
    [v[0], v[1], v[2], w]
}

/// Os eixos da imagem no mundo (direita, cima): as linhas 0 e 1 da rotação da matriz de visão.
fn eixos_da_imagem(camera: &CameraVista) -> (V3, V3) {
    let m = camera.matriz_visao();
    ([m[0], m[4], m[8]], [m[1], m[5], m[9]])
}

impl RenderRealista {
    pub fn novo(device: &wgpu::Device, queue: &wgpu::Queue, capacidades: &Capacidades) -> Self {
        let device = device.clone();
        let queue = queue.clone();
        // Sem ponto flutuante renderizável: alvos de 8 bits (ver `compat`).
        let formato_hdr = if capacidades.hdr_renderizavel {
            FORMATO_HDR
        } else {
            wgpu::TextureFormat::Rgba8UnormSrgb
        };
        let formato_ao = if capacidades.ao_renderizavel {
            FORMATO_AO
        } else {
            wgpu::TextureFormat::R8Unorm
        };
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("realista"),
            source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(include_str!(
                "shader.wgsl"
            ))),
        });

        let entrada_uniforme =
            |binding: u32, dinamico: bool, visibilidade| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: visibilidade,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: dinamico,
                    min_binding_size: None,
                },
                count: None,
            };
        let textura =
            |binding: u32,
             sample_type: wgpu::TextureSampleType,
             view_dimension: wgpu::TextureViewDimension| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type,
                    view_dimension,
                    multisampled: false,
                },
                count: None,
            };
        let amostrador =
            |binding: u32, tipo: wgpu::SamplerBindingType| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(tipo),
                count: None,
            };
        let flt = wgpu::TextureSampleType::Float { filterable: true };
        let nao_flt = wgpu::TextureSampleType::Float { filterable: false };
        let d2 = wgpu::TextureViewDimension::D2;

        let layout_globais = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("realista globais"),
            entries: &[entrada_uniforme(
                0,
                false,
                wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            )],
        });
        let layout_cascata = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("realista cascata"),
            entries: &[entrada_uniforme(1, true, wgpu::ShaderStages::VERTEX)],
        });
        let layout_cena = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("realista cena"),
            entries: &[
                textura(
                    0,
                    wgpu::TextureSampleType::Depth,
                    wgpu::TextureViewDimension::D2Array,
                ),
                amostrador(1, wgpu::SamplerBindingType::Comparison),
                textura(2, nao_flt, d2),
                textura(3, flt, d2),
                textura(4, flt, wgpu::TextureViewDimension::Cube),
                amostrador(5, wgpu::SamplerBindingType::Filtering),
                textura(6, nao_flt, d2),
                textura(7, flt, d2),
                amostrador(8, wgpu::SamplerBindingType::Filtering),
                textura(12, flt, wgpu::TextureViewDimension::D2Array),
                textura(13, flt, wgpu::TextureViewDimension::D2Array),
                amostrador(14, wgpu::SamplerBindingType::Filtering),
                // Luzes: tabela, grade de regiões, lista de índices e sombras dos spots.
                textura(15, nao_flt, d2),
                textura(16, wgpu::TextureSampleType::Uint, d2),
                textura(17, wgpu::TextureSampleType::Uint, d2),
                textura(
                    18,
                    wgpu::TextureSampleType::Depth,
                    wgpu::TextureViewDimension::D2Array,
                ),
                // O reflexo dos espelhos planares (uma camada por espelho).
                textura(19, nao_flt, wgpu::TextureViewDimension::D2Array),
            ],
        });
        let layout_ao = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("realista ao"),
            entries: &[textura(9, nao_flt, d2)],
        });
        let layout_desfoque = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("realista desfoque"),
            entries: &[textura(2, nao_flt, d2), textura(9, nao_flt, d2)],
        });
        let layout_tom = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("realista tom"),
            entries: &[textura(10, flt, d2)],
        });
        let layout_final = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("realista final"),
            entries: &[
                textura(11, flt, d2),
                amostrador(5, wgpu::SamplerBindingType::Filtering),
            ],
        });

        let pl = |nome: &str, grupos: &[&wgpu::BindGroupLayout]| {
            let grupos: Vec<Option<&wgpu::BindGroupLayout>> =
                grupos.iter().map(|g| Some(*g)).collect();
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(nome),
                bind_group_layouts: &grupos,
                immediate_size: 0,
            })
        };
        let pl_pre = pl("realista pre", &[&layout_globais]);
        let pl_sombra = pl("realista sombra", &[&layout_cascata]);
        let pl_ao = pl("realista ao", &[&layout_globais, &layout_ao]);
        let pl_desfoque = pl("realista desfoque", &[&layout_globais, &layout_desfoque]);
        let pl_cena = pl("realista cena", &[&layout_globais, &layout_cena]);
        let pl_tom = pl("realista tom", &[&layout_globais, &layout_tom]);
        let pl_final = pl("realista final", &[&layout_globais, &layout_final]);

        let attr_pos = wgpu::vertex_attr_array![0 => Float32x3];
        let attr_cor = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Unorm8x4];
        let attr_aparencia = wgpu::vertex_attr_array![4 => Uint32, 5 => Float32x2];
        let passo_vertice = std::mem::size_of::<crate::montagem::Vertice>() as u64;
        let buf_pos = wgpu::VertexBufferLayout {
            array_stride: passo_vertice,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attr_pos,
        };
        let buf_cor = wgpu::VertexBufferLayout {
            array_stride: passo_vertice,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attr_cor,
        };
        let buf_aparencia = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<DadosVertice>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attr_aparencia,
        };
        let attr_inst_pos = crate::gpu::atributos_instancia_pos();
        let attr_inst = crate::gpu::atributos_instancia_sem_id();
        let passo_instancia = std::mem::size_of::<DadosInstancia>() as u64;
        let buf_inst_pos = wgpu::VertexBufferLayout {
            array_stride: passo_instancia,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &attr_inst_pos,
        };
        let buf_inst = wgpu::VertexBufferLayout {
            array_stride: passo_instancia,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &attr_inst,
        };
        let profundidade = |escreve: bool, compara: wgpu::CompareFunction| {
            Some(wgpu::DepthStencilState {
                format: FORMATO_PROFUNDIDADE,
                depth_write_enabled: Some(escreve),
                depth_compare: Some(compara),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            })
        };
        let alvo = |formato, mistura| {
            Some(wgpu::ColorTargetState {
                format: formato,
                blend: mistura,
                write_mask: wgpu::ColorWrites::ALL,
            })
        };
        let aditivo = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let mistura_aditiva = Some(wgpu::BlendState {
            color: aditivo,
            alpha: aditivo,
        });

        let so_profundidade = |nome: &str, layout: &wgpu::PipelineLayout, ponto: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(nome),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(ponto),
                    buffers: &[Some(buf_pos.clone())],
                    compilation_options: Default::default(),
                },
                fragment: None,
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: profundidade(true, wgpu::CompareFunction::Less),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline_pre = so_profundidade("realista pre", &pl_pre, "vs_pre");
        let pipeline_sombra = so_profundidade("realista sombra", &pl_sombra, "vs_sombra");
        let so_profundidade_instanciado =
            |nome: &str, layout: &wgpu::PipelineLayout, ponto: &str| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(nome),
                    layout: Some(layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some(ponto),
                        buffers: &[Some(buf_pos.clone()), Some(buf_inst_pos.clone())],
                        compilation_options: Default::default(),
                    },
                    fragment: None,
                    primitive: wgpu::PrimitiveState::default(),
                    depth_stencil: profundidade(true, wgpu::CompareFunction::Less),
                    multisample: wgpu::MultisampleState::default(),
                    multiview_mask: None,
                    cache: None,
                })
            };
        let pipeline_pre_instanciado =
            so_profundidade_instanciado("realista pre instanciado", &pl_pre, "vs_pre_instanciado");
        let pipeline_sombra_instanciado = so_profundidade_instanciado(
            "realista sombra instanciado",
            &pl_sombra,
            "vs_sombra_instanciado",
        );

        let tela = |nome: &str,
                    layout: &wgpu::PipelineLayout,
                    vs: &str,
                    fs: &str,
                    destino: Option<wgpu::ColorTargetState>,
                    prof: Option<wgpu::DepthStencilState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(nome),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[destino],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: prof,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline_ao = tela(
            "realista gtao",
            &pl_ao,
            "vs_tela",
            "fs_ao",
            alvo(formato_ao, None),
            None,
        );
        let pipeline_desfoque_h = tela(
            "realista desfoque h",
            &pl_desfoque,
            "vs_tela",
            "fs_desfoque_h",
            alvo(formato_ao, None),
            None,
        );
        let pipeline_desfoque_v = tela(
            "realista desfoque v",
            &pl_desfoque,
            "vs_tela",
            "fs_desfoque_v",
            alvo(formato_ao, None),
            None,
        );
        let pipeline_ceu = tela(
            "realista ceu",
            &pl_cena,
            "vs_ceu",
            "fs_ceu",
            alvo(formato_hdr, None),
            profundidade(false, wgpu::CompareFunction::LessEqual),
        );
        let pipeline_tom = tela(
            "realista tom",
            &pl_tom,
            "vs_tela",
            "fs_tom",
            alvo(formato_hdr, mistura_aditiva),
            None,
        );
        let pipeline_final = tela(
            "realista final",
            &pl_final,
            "vs_tela",
            "fs_final",
            alvo(crate::gpu::FORMATO_COR, None),
            None,
        );
        let pipeline_principal = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("realista principal"),
            layout: Some(&pl_cena),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_principal"),
                buffers: &[Some(buf_cor.clone()), Some(buf_aparencia.clone())],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_principal"),
                compilation_options: Default::default(),
                targets: &[alvo(formato_hdr, None)],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: profundidade(false, wgpu::CompareFunction::LessEqual),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let pipeline_principal_instanciado =
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("realista principal instanciado"),
                layout: Some(&pl_cena),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_principal_instanciado"),
                    buffers: &[
                        Some(buf_cor.clone()),
                        Some(buf_aparencia.clone()),
                        Some(buf_inst.clone()),
                    ],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_principal"),
                    compilation_options: Default::default(),
                    targets: &[alvo(formato_hdr, None)],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: profundidade(false, wgpu::CompareFunction::LessEqual),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            });

        // Vidro: o filtro multiplica o que já está no HDR; a soma acrescenta o reflexo.
        let pipeline_vidro = |nome: &str, fs: &str, mistura: wgpu::BlendState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(nome),
                layout: Some(&pl_cena),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_principal"),
                    buffers: &[Some(buf_cor.clone()), Some(buf_aparencia.clone())],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[alvo(formato_hdr, Some(mistura))],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: profundidade(false, wgpu::CompareFunction::LessEqual),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let mantem_alfa = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let mistura_vidro_filtro = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::Src,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: mantem_alfa,
        };
        let mistura_vidro_soma = wgpu::BlendState {
            color: aditivo,
            alpha: mantem_alfa,
        };
        let pipeline_vidro_filtro = pipeline_vidro(
            "realista vidro filtro",
            "fs_vidro_filtro",
            mistura_vidro_filtro,
        );
        let pipeline_vidro_soma =
            pipeline_vidro("realista vidro soma", "fs_vidro_soma", mistura_vidro_soma);
        let pipeline_vidro_instanciado = |nome: &str, fs: &str, mistura: wgpu::BlendState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(nome),
                layout: Some(&pl_cena),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_principal_instanciado"),
                    buffers: &[
                        Some(buf_cor.clone()),
                        Some(buf_aparencia.clone()),
                        Some(buf_inst.clone()),
                    ],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[alvo(formato_hdr, Some(mistura))],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: profundidade(false, wgpu::CompareFunction::LessEqual),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline_vidro_filtro_instanciado = pipeline_vidro_instanciado(
            "realista vidro filtro instanciado",
            "fs_vidro_filtro",
            mistura_vidro_filtro,
        );
        let pipeline_vidro_soma_instanciado = pipeline_vidro_instanciado(
            "realista vidro soma instanciado",
            "fs_vidro_soma",
            mistura_vidro_soma,
        );

        let globais = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("realista globais"),
            size: std::mem::size_of::<GlobaisRealista>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let grupo_globais = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("realista globais"),
            layout: &layout_globais,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globais.as_entire_binding(),
            }],
        });
        let buffer_cascatas = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("realista cascatas"),
            size: PASSO_CASCATA * ENTRADAS_DE_SOMBRA,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let grupo_cascata = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("realista cascata"),
            layout: &layout_cascata,
            entries: &[wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer_cascatas,
                    offset: 0,
                    size: std::num::NonZeroU64::new(64),
                }),
            }],
        });

        let amostrador_comparacao = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sombra"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let amostrador_linear = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linear"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let amostrador_equirret = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("equirretangular"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        // Anisotrópico (8x) e com repetição: as texturas cobrem um tamanho em mm e repetem.
        let amostrador_textura = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("texturas dos materiais"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let vazio_array = |nome: &str, formato| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(nome),
                    size: wgpu::Extent3d {
                        width: 1,
                        height: 1,
                        depth_or_array_layers: 2,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: formato,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2Array),
                    ..Default::default()
                })
        };
        let vista_tex_cor_vazia = vazio_array("realista textura cor vazia", FORMATO_TEX_COR);
        let vista_tex_normal_vazia =
            vazio_array("realista textura normal vazia", FORMATO_TEX_NORMAL);

        // Tabela BRDF (gerada uma vez por processo): Rg16Float.
        let lado = LADO_TABELA_BRDF as u32;
        let tabela = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("realista tabela brdf"),
            size: wgpu::Extent3d {
                width: lado,
                height: lado,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rg16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let mut bytes = Vec::with_capacity(LADO_TABELA_BRDF * LADO_TABELA_BRDF * 4);
        for p in tabela_brdf() {
            bytes.extend_from_slice(&f32_para_f16(p[0]).to_le_bytes());
            bytes.extend_from_slice(&f32_para_f16(p[1]).to_le_bytes());
        }
        queue.write_texture(
            tabela.as_image_copy(),
            &bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(lado * 4),
                rows_per_image: Some(lado),
            },
            wgpu::Extent3d {
                width: lado,
                height: lado,
                depth_or_array_layers: 1,
            },
        );
        let vista_tabela_brdf = tabela.create_view(&wgpu::TextureViewDescriptor::default());
        let vazios = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("realista materiais vazios"),
            size: wgpu::Extent3d {
                width: 1024,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let vista_materiais_vazios = vazios.create_view(&wgpu::TextureViewDescriptor::default());

        let luzes = RecursosLuzes::novo(&device, &queue);
        let vista_espelho_vazio = vazio_array("realista espelho vazio", FORMATO_HDR);
        let globais_espelho: Vec<_> = (0..ESPELHOS_MAXIMOS)
            .map(|_| {
                let b = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("realista globais espelho"),
                    size: std::mem::size_of::<GlobaisRealista>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let g = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("realista globais espelho"),
                    layout: &layout_globais,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: b.as_entire_binding(),
                    }],
                });
                (b, g)
            })
            .collect();
        RenderRealista {
            device,
            queue,
            estatisticas: None,
            capacidades: capacidades.clone(),
            formato_hdr,
            formato_ao,
            globais,
            grupo_globais,
            buffer_cascatas,
            grupo_cascata,
            layout_cena,
            layout_ao,
            layout_desfoque,
            layout_tom,
            layout_final,
            pipeline_pre,
            pipeline_pre_instanciado,
            pipeline_sombra,
            pipeline_sombra_instanciado,
            pipeline_ao,
            pipeline_desfoque_h,
            pipeline_desfoque_v,
            pipeline_principal,
            pipeline_principal_instanciado,
            pipeline_ceu,
            pipeline_vidro_filtro,
            pipeline_vidro_filtro_instanciado,
            pipeline_vidro_soma,
            pipeline_vidro_soma_instanciado,
            pipeline_tom,
            pipeline_final,
            amostrador_comparacao,
            amostrador_linear,
            amostrador_equirret,
            vista_tabela_brdf,
            vista_materiais_vazios,
            vista_tex_cor_vazia,
            vista_tex_normal_vazia,
            amostrador_textura,
            gerador: None,
            conjuntos_gerados: 0,
            luzes,
            agrupamentos: luzes::CacheDeAgrupamentos::default(),
            globais_espelho,
            vista_espelho_vazio,
            espelhos: None,
            cena_atual: None,
            texturas: None,
            texturas_guardadas: Vec::new(),
            maior_orcamento_mib: 0,
            tabela_pendente: false,
            avisos: Vec::new(),
            cena: None,
            ceu: None,
            sombra: None,
            alvos: None,
            shader,
            layout_pipeline_cena: pl_cena,
            pipeline_passes: None,
            pipeline_passes_instanciado: None,
            alvos_passes: None,
            indireta: RecursosIndireta::default(),
            ultimo_quadro: None,
        }
    }

    /// Prepara a cena (dados por vértice: aparência e UV). A tabela de materiais e as texturas são
    /// montadas no próximo quadro, quando a qualidade (e com ela a resolução das texturas) é
    /// conhecida; as texturas já geradas vêm do cache.
    pub fn definir_cena(&mut self, cena: Arc<CenaVista>, layout: &LayoutDeMalhas) {
        use wgpu::util::DeviceExt as _;
        let (largura, altura) = dimensoes_da_textura(cena.aparencias.len());
        // Tabela provisória (sem texturas); refeita em `garantir_texturas`.
        let vista_materiais = self.escrever_tabela(&cena, &[]);
        // Sem vidro, desenha-se tudo de uma vez (sem índices). Com vidro, cada bloco tem as suas
        // listas de índices (locais ao bloco) e uma lista só é criada se não está vazia. Cada bloco
        // monta só a sua faixa de triângulos (a cena inteira não passa pela RAM de uma vez).
        let com_vidro = cena_tem_vidro(&cena);
        let buffer = |nome: &str, dados: &[u8], uso: wgpu::BufferUsages| {
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(nome),
                    contents: dados,
                    usage: uso,
                })
        };
        let indices = |nome: &str, v: &[u32]| {
            (com_vidro && !v.is_empty()).then(|| {
                (
                    buffer(nome, cast_slice(v), wgpu::BufferUsages::INDEX),
                    v.len() as u32,
                )
            })
        };
        let blocos_realista = layout
            .blocos
            .iter()
            .map(|r| {
                let n = 3 * r.len();
                let (opacos, vidro) = if com_vidro {
                    indices_diretos_do_intervalo(&cena, &layout.trechos, r.clone())
                } else {
                    (Vec::new(), Vec::new())
                };
                BlocoRealista {
                    aparencias: Some(crate::gpu::criar_buffer_de_faixa(
                        &self.device,
                        "realista dados por vertice",
                        n,
                        |f: &mut dyn FnMut(DadosVertice)| {
                            para_cada_dados_diretos_do_intervalo(
                                &cena,
                                &layout.trechos,
                                r.clone(),
                                f,
                            );
                        },
                    )),
                    indices_opacos: indices("realista indices opacos", &opacos),
                    indices_vidro: indices("realista indices vidro", &vidro),
                }
            })
            .collect();
        let mut n_vertices = 3 * layout.blocos.last().map_or(0, |r| r.end);
        let instanciados = layout
            .instanciados
            .iter()
            .map(|g| {
                let malha_base = g.malha(&cena);
                let inicio = g.inicio();
                let origem_uv = match g.base {
                    BaseDoGrupo::Malha(_) => {
                        let caixa_base = malha_base.caixa();
                        if caixa_base.e_vazia() {
                            [0.0; 3]
                        } else {
                            caixa_base.min
                        }
                    }
                    BaseDoGrupo::Trecho { objeto, .. } => cena.objetos[objeto].caixa.min,
                };
                n_vertices = n_vertices.saturating_add(3 * g.blocos.last().map_or(0, |r| r.end));
                g.blocos
                    .iter()
                    .map(|r| {
                        let n = 3 * r.len();
                        let (opacos, vidro) = if com_vidro {
                            indices_da_malha_no_intervalo(&cena, malha_base, inicio, r.clone())
                        } else {
                            (Vec::new(), Vec::new())
                        };
                        BlocoRealista {
                            aparencias: Some(crate::gpu::criar_buffer_de_faixa(
                                &self.device,
                                "realista dados por vertice instanciado",
                                n,
                                |f: &mut dyn FnMut(DadosVertice)| {
                                    para_cada_dados_da_malha_no_intervalo(
                                        &cena,
                                        malha_base,
                                        inicio,
                                        origem_uv,
                                        r.clone(),
                                        f,
                                    );
                                },
                            )),
                            indices_opacos: indices("realista indices opacos instanciado", &opacos),
                            indices_vidro: indices("realista indices vidro instanciado", &vidro),
                        }
                    })
                    .collect()
            })
            .collect();
        self.cena = Some(CenaGpu {
            blocos: blocos_realista,
            instanciados,
            n_vertices,
            com_vidro,
            planos_espelho: espelhos::planos_da_cena(&cena),
            vista_materiais,
            bytes_materiais: bytes_de_textura(largura, altura, 1, 1, BYTES_RGBA32F),
        });
        self.cena_atual = Some(cena);
        self.tabela_pendente = true;
    }

    /// Cria a textura de materiais com `camadas` e a envia.
    fn escrever_tabela(
        &self,
        cena: &CenaVista,
        camadas: &[Option<CamadasDaTextura>],
    ) -> wgpu::TextureView {
        let (largura, altura) = dimensoes_da_textura(cena.aparencias.len());
        let materiais = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("realista materiais"),
            size: wgpu::Extent3d {
                width: largura,
                height: altura,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            materiais.as_image_copy(),
            cast_slice(&texels_da_tabela(cena, camadas)),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(largura * 16),
                rows_per_image: Some(altura),
            },
            wgpu::Extent3d {
                width: largura,
                height: altura,
                depth_or_array_layers: 1,
            },
        );
        materiais.create_view(&wgpu::TextureViewDescriptor::default())
    }

    /// O que a passada da câmera do último quadro desenhou.
    pub fn estatisticas(&self) -> Option<EstatisticasDeDesenho> {
        self.estatisticas
    }

    /// O formato dos alvos de cor HDR (16 bits de ponto flutuante, ou 8 bits sRGB no modo de
    /// compatibilidade sem ponto flutuante renderizável) e o do GTAO.
    pub fn formatos_dos_alvos(&self) -> (wgpu::TextureFormat, wgpu::TextureFormat) {
        (self.formato_hdr, self.formato_ao)
    }

    /// Quantos conjuntos de textura foram gerados na GPU até agora (os reaproveitados do guardado
    /// não contam): para os testes e a bancada.
    pub fn conjuntos_gerados(&self) -> u64 {
        self.conjuntos_gerados
    }

    /// RAM das fotos do catálogo decodificadas que o Realista guarda: sempre zero. A geração
    /// decodifica uma foto de cada vez e a solta logo depois (as fotos ficam só na GPU).
    pub fn imagens_em_ram(&self) -> u64 {
        0
    }

    /// Quantas vezes o agrupamento de luzes por região foi calculado (quadro parado, troca de
    /// qualidade e acúmulo reaproveitam o último, ver [`luzes::CacheDeAgrupamentos`]).
    pub fn agrupamentos_calculados(&self) -> u64 {
        self.agrupamentos.calculos()
    }

    /// Avisos para o usuário sobre as texturas do último quadro (imagem que não pôde ser lida,
    /// resolução reduzida pelo orçamento, texturas que passaram do limite de camadas).
    pub fn avisos(&self) -> &[String] {
        &self.avisos
    }

    /// Monta os arrays de textura da cena para a qualidade `q` e refaz a tabela de materiais.
    /// Não faz nada se a cena e a resolução são as mesmas. Os arrays saem de passes de fragmento
    /// na GPU ([`texturas::gpu`]); o conjunto que sai de uso fica guardado na GPU (até o teto
    /// das qualidades, ver [`Self::podar_texturas_guardadas`]), e voltar a ele (navegação ↔ imagem
    /// final, desfazer) não gera nada.
    fn garantir_texturas(&mut self, q: &QualidadeRealista, com_mapas: bool) {
        let Some(cena) = self.cena_atual.clone() else {
            return;
        };
        if cena.texturas.is_empty() {
            // Sem textura: nenhum array (os de 1 x 1 do `novo` bastam para o layout).
            if self.texturas.take().is_some() {
                self.avisos.clear();
            }
            if self.tabela_pendente {
                self.refazer_tabela(&cena);
            }
            return;
        }
        // As texturas como a GPU as usa (sem os mapas de relevo e rugosidade se a opção está
        // desligada: a foto volta a ser só a cor, e a chave dela é a de antes).
        let efetivas = texturas::texturas_efetivas(&cena.texturas, com_mapas);
        // Fontes únicas: primeiro as das chapas, depois as das decorações (cada grupo na ordem da
        // cena). Se o orçamento não couber tudo, quem perde a camada são as decorações.
        let mut chaves: Vec<u64> = Vec::new();
        let mut fontes: Vec<&TexturaCena> = Vec::new();
        let mut indice_da_fonte: Vec<usize> = vec![0; efetivas.len()];
        for da_decoracao in [false, true] {
            for (ti, t) in efetivas.iter().enumerate() {
                if t.da_decoracao != da_decoracao {
                    continue;
                }
                let k = t.chave();
                let i = chaves.iter().position(|c| *c == k).unwrap_or_else(|| {
                    chaves.push(k);
                    fontes.push(t);
                    chaves.len() - 1
                });
                indice_da_fonte[ti] = i;
            }
        }
        let limite_dispositivo = self.device.limits().max_texture_dimension_2d;
        let teto = u64::from(q.orcamento_texturas_mib) * 1024 * 1024;
        let pedido = q
            .lado_textura
            .min(limite_dispositivo.max(64))
            .min(texturas::LADO_MAXIMO);
        let (cor_chapas, normal_chapas) = texturas::camadas_necessarias_de(
            efetivas.iter().filter(|t| !t.da_decoracao),
            CAMADAS_MAXIMAS_TEXTURA,
        );
        let (cor_todas, normal_todas) =
            texturas::camadas_necessarias(&efetivas, CAMADAS_MAXIMAS_TEXTURA);
        // Com chapas, o lado é o delas (a resolução das chapas não cai por causa de decorações) e as
        // decorações ficam com o que sobra do orçamento nesse lado. Sem chapas, o lado cabe todas as
        // texturas, como antes.
        let (lado, limite_cor) = if cor_chapas > 0 {
            let lado = texturas::escolher_lado(pedido, cor_chapas, normal_chapas, teto);
            let sobra =
                teto.saturating_sub(texturas::bytes_dos_arrays(lado, cor_chapas, normal_chapas));
            let por_camada = texturas::mips::bytes_da_cadeia(lado).max(1);
            let extras = usize::try_from(sobra / por_camada).unwrap_or(usize::MAX);
            (
                lado,
                (cor_chapas as usize + extras).min(CAMADAS_MAXIMAS_TEXTURA),
            )
        } else {
            let lado = texturas::escolher_lado(pedido, cor_todas, normal_todas, teto);
            (lado, CAMADAS_MAXIMAS_TEXTURA)
        };
        // Mais camadas que fontes não muda nada: sem isto a navegação e a imagem final geram o
        // mesmo conjunto duas vezes quando chegam ao mesmo lado.
        let limite_cor = limite_cor.min(fontes.len());
        let mesma = self
            .texturas
            .as_ref()
            .is_some_and(|t| t.lado == lado && t.limite_cor == limite_cor && t.chaves == chaves);
        if mesma {
            if self.tabela_pendente {
                self.refazer_tabela(&cena);
            }
            return;
        }
        // O conjunto que sai de uso fica guardado; se há um igual ao que se pede, ele volta.
        if let Some(atual) = self.texturas.take() {
            self.texturas_guardadas.push(atual);
        }
        let guardado = self
            .texturas_guardadas
            .iter()
            .position(|t| t.lado == lado && t.limite_cor == limite_cor && t.chaves == chaves)
            .map(|i| self.texturas_guardadas.remove(i));
        self.podar_texturas_guardadas(q, &chaves);
        let mut conjunto = match guardado {
            Some(c) => c,
            None => self.gerar_texturas(&fontes, chaves, lado, limite_cor),
        };
        conjunto.camadas = indice_da_fonte
            .iter()
            .map(|i| conjunto.por_fonte.get(*i).copied().flatten())
            .collect();
        self.avisos.clear();
        if fontes.len() > limite_cor && limite_cor < CAMADAS_MAXIMAS_TEXTURA {
            self.avisos.push(format!(
                "A cena tem {} texturas diferentes; só {limite_cor} cabem no orçamento de {lado} \
                 pixels de lado, e as demais ficam com a cor do material.",
                fontes.len()
            ));
        }
        if lado < pedido {
            self.avisos.push(format!(
                "As texturas foram reduzidas de {pedido} para {lado} pixels de lado para caber \
                 no orçamento de {} MiB.",
                q.orcamento_texturas_mib
            ));
        }
        if fontes.len() > CAMADAS_MAXIMAS_TEXTURA {
            self.avisos.push(format!(
                "A cena tem {} texturas diferentes; só as primeiras {CAMADAS_MAXIMAS_TEXTURA} são usadas.",
                fontes.len()
            ));
        }
        for (i, erro) in &conjunto.erros {
            let nome = cena
                .aparencias
                .iter()
                .find(|a| {
                    a.textura_cor
                        .is_some_and(|k| indice_da_fonte.get(k as usize) == Some(i))
                })
                .map_or("sem nome", |a| a.nome.as_str());
            self.avisos.push(format!(
                "A textura do material \"{nome}\" não pôde ser usada ({erro}); vale a cor do material."
            ));
        }
        self.texturas = Some(conjunto);
        self.refazer_tabela(&cena);
    }

    /// Decide o que fica guardado depois de uma troca de conjunto (`chaves` são as do conjunto que
    /// entra em uso):
    ///
    /// - os de **mesmo conteúdo** (as mesmas `chaves`, outra qualidade) ficam: é o que alternar
    ///   entre navegação e imagem final volta a pedir;
    /// - dos de **outro conteúdo** (a cena ou um material mudou) fica só o mais recente, para o
    ///   "desfazer"; os mais velhos saem, senão cada edição de material empilharia um conjunto
    ///   inteiro (centenas de MiB) na GPU;
    /// - o total guardado cabe no maior orçamento de texturas que este renderizador já usou (não
    ///   o das duas qualidades predefinidas: numa máquina fraca que baixou o orçamento, o
    ///   guardado também é pequeno); se passar, saem os mais antigos.
    fn podar_texturas_guardadas(&mut self, q: &QualidadeRealista, chaves: &[u64]) {
        self.maior_orcamento_mib = self.maior_orcamento_mib.max(q.orcamento_texturas_mib);
        let mais_recente_de_outro = self
            .texturas_guardadas
            .iter()
            .rposition(|t| t.chaves != chaves);
        let mut i = 0;
        self.texturas_guardadas.retain(|t| {
            let manter = t.chaves == chaves || Some(i) == mais_recente_de_outro;
            i += 1;
            manter
        });
        let teto = u64::from(self.maior_orcamento_mib) * 1024 * 1024;
        while self
            .texturas_guardadas
            .iter()
            .map(TexturasGpu::bytes)
            .sum::<u64>()
            > teto
        {
            self.texturas_guardadas.remove(0);
        }
    }

    /// Cria os arrays de `lado` para as fontes e os preenche na GPU. As fotos que já estão no
    /// conjunto anterior do mesmo lado (o mais recente guardado) são copiadas na GPU, sem decodificar;
    /// as outras são decodificadas uma de cada vez (decodifica, reduz, sobe e solta).
    fn gerar_texturas(
        &mut self,
        fontes: &[&TexturaCena],
        chaves: Vec<u64>,
        lado: u32,
        limite_cor: usize,
    ) -> TexturasGpu {
        self.conjuntos_gerados += 1;
        // A origem sai da lista só durante a geração (ela é de onde saem as cópias).
        let origem_pos = self.texturas_guardadas.iter().rposition(|t| t.lado == lado);
        let origem = origem_pos.map(|i| self.texturas_guardadas.remove(i));
        let conjunto = self.preencher_conjunto(fontes, chaves, lado, limite_cor, origem.as_ref());
        if let (Some(i), Some(o)) = (origem_pos, origem) {
            self.texturas_guardadas.insert(i, o);
        }
        conjunto
    }

    fn preencher_conjunto(
        &mut self,
        fontes: &[&TexturaCena],
        chaves: Vec<u64>,
        lado: u32,
        limite_cor: usize,
        origem: Option<&TexturasGpu>,
    ) -> TexturasGpu {
        // Quem fica com qual camada (as que passam do limite, ou não são lidas, ficam sem camada).
        let mut por_fonte: Vec<Option<CamadasDaTextura>> = vec![None; fontes.len()];
        let mut erros: Vec<(usize, String)> = Vec::new();
        let (mut n_cor, mut n_normal) = (0u32, 0u32);
        // As camadas da origem (cor e normal) e as chaves delas, na mesma ordem.
        let camadas_origem: Vec<Option<CamadasDaTextura>> =
            origem.map(|o| o.por_fonte.clone()).unwrap_or_default();
        let chaves_origem: &[u64] = origem.map_or(&[], |o| o.chaves.as_slice());
        // Cópias na GPU de (camada na origem, camada aqui): a cor de toda foto que já está na origem,
        // e a normal das que têm relevo (a origem tem a mesma chave, logo o mesmo relevo).
        let mut copias: Vec<(u32, u32)> = Vec::new();
        let mut copias_normais: Vec<(u32, u32)> = Vec::new();
        // Fotos a decodificar (índice da fonte): as que não estão na origem, ou cujo relevo a origem
        // não tem. Decodificadas uma de cada vez, depois das geradas.
        let mut a_decodificar: Vec<usize> = Vec::new();
        for (i, t) in fontes.iter().enumerate().take(limite_cor) {
            match &t.fonte {
                FonteTextura::Gerada(_) => {
                    por_fonte[i] = Some(CamadasDaTextura {
                        cor: n_cor,
                        normal: Some(n_normal),
                        rugosidade_absoluta: false,
                    });
                    n_cor += 1;
                    n_normal += 1;
                }
                FonteTextura::Imagem(im) => {
                    // Lida pelo cabeçalho: a que não lê fica sem camada e nem tenta decodificar.
                    if let Err(e) = texturas::imagem::dimensoes(&im.bytes) {
                        erros.push((i, e.to_string()));
                        continue;
                    }
                    // Com relevo que lê pelo cabeçalho, a camada de normal é reservada (se a
                    // decodificação completa falhar, ela fica sem uso).
                    let relevo_legivel = t
                        .mapas
                        .relevo
                        .as_ref()
                        .is_some_and(|r| texturas::imagem::dimensoes(&r.bytes).is_ok());
                    let camada_normal = relevo_legivel.then(|| {
                        n_normal += 1;
                        n_normal - 1
                    });
                    let camada_cor = n_cor;
                    n_cor += 1;
                    match texturas::camada_da_origem(chaves[i], chaves_origem, &camadas_origem) {
                        // Copia se a origem tem a cor e, quando a foto tem relevo, a normal.
                        Some(antiga) if camada_normal.is_none() || antiga.normal.is_some() => {
                            copias.push((antiga.cor, camada_cor));
                            if let (Some(para), Some(de)) = (camada_normal, antiga.normal) {
                                copias_normais.push((de, para));
                            }
                            por_fonte[i] = Some(CamadasDaTextura {
                                cor: camada_cor,
                                normal: camada_normal,
                                rugosidade_absoluta: antiga.rugosidade_absoluta,
                            });
                        }
                        _ => {
                            a_decodificar.push(i);
                            por_fonte[i] = Some(CamadasDaTextura {
                                cor: camada_cor,
                                normal: camada_normal,
                                rugosidade_absoluta: false,
                            });
                        }
                    }
                }
            }
        }
        let criar = |nome: &str, formato, n: u32, lado: u32| {
            let t = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(nome),
                size: wgpu::Extent3d {
                    width: lado,
                    height: lado,
                    depth_or_array_layers: n.max(2),
                },
                mip_level_count: texturas::mips::niveis_da_cadeia(lado),
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: formato,
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_DST
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let v = t.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            });
            (t, v)
        };
        let (cor, vista_cor) = criar("realista texturas cor", FORMATO_TEX_COR, n_cor, lado);
        let (normal, vista_normal) = criar(
            "realista texturas normal",
            FORMATO_TEX_NORMAL,
            n_normal,
            if n_normal == 0 { 1 } else { lado },
        );
        // As fotos que já estavam na origem: cópia na GPU de todos os níveis de mip (que a origem já
        // tem prontos), da cor e, quando há, da normal.
        if let Some(o) = origem
            && (!copias.is_empty() || !copias_normais.is_empty())
        {
            let mut enc = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("realista copia de fotos"),
                });
            let niveis = texturas::mips::niveis_da_cadeia(lado);
            for (de_textura, para_textura, lista) in [
                (&o.cor, &cor, &copias),
                (&o.normal, &normal, &copias_normais),
            ] {
                for &(de, para) in lista {
                    for nivel in 0..niveis {
                        let l = (lado >> nivel).max(1);
                        enc.copy_texture_to_texture(
                            wgpu::TexelCopyTextureInfo {
                                texture: de_textura,
                                mip_level: nivel,
                                origin: wgpu::Origin3d { x: 0, y: 0, z: de },
                                aspect: wgpu::TextureAspect::All,
                            },
                            wgpu::TexelCopyTextureInfo {
                                texture: para_textura,
                                mip_level: nivel,
                                origin: wgpu::Origin3d {
                                    x: 0,
                                    y: 0,
                                    z: para,
                                },
                                aspect: wgpu::TextureAspect::All,
                            },
                            wgpu::Extent3d {
                                width: l,
                                height: l,
                                depth_or_array_layers: 1,
                            },
                        );
                    }
                }
            }
            self.queue.submit([enc.finish()]);
        }
        let gerador = self
            .gerador
            .get_or_insert_with(|| GeradorGpu::novo(&self.device, &self.queue));
        // As geradas, todas num comando.
        let tarefas: Vec<Tarefa<'_>> = fontes
            .iter()
            .zip(&por_fonte)
            .filter_map(|(t, c)| match (&t.fonte, c) {
                (FonteTextura::Gerada(padrao), Some(c)) => Some(Tarefa::Gerada {
                    padrao,
                    cor: c.cor,
                    normal: c.normal.unwrap_or(0),
                }),
                _ => None,
            })
            .collect();
        if !tarefas.is_empty() {
            gerador.preencher(&cor, &normal, lado, &tarefas);
        }
        // As fotos lidas do arquivo, uma de cada vez: decodifica (cor, rugosidade e relevo), reduz,
        // sobe e solta.
        for i in a_decodificar {
            let t = fontes[i];
            let (FonteTextura::Imagem(im), Some(c)) = (&t.fonte, por_fonte[i]) else {
                continue;
            };
            match texturas::foto_para_gpu(im, &t.mapas, lado) {
                Ok(foto) => {
                    // Relevo que não decodificou: a camada de normal reservada fica sem uso.
                    let camada_normal = if foto.relevo.is_some() {
                        c.normal
                    } else {
                        None
                    };
                    por_fonte[i] = Some(CamadasDaTextura {
                        cor: c.cor,
                        normal: camada_normal,
                        rugosidade_absoluta: foto.rugosidade_absoluta,
                    });
                    let relevo = foto.relevo.as_ref().zip(camada_normal);
                    gerador.preencher(
                        &cor,
                        &normal,
                        lado,
                        &[Tarefa::Foto {
                            imagem: &foto.cor,
                            cor: c.cor,
                            relevo,
                        }],
                    );
                }
                Err(e) => {
                    // A camada reservada fica sem uso (zerada na GPU).
                    erros.push((i, e.to_string()));
                    por_fonte[i] = None;
                }
            }
        }
        TexturasGpu {
            chaves,
            lado,
            limite_cor,
            cor,
            vista_cor,
            normal,
            vista_normal,
            camadas_cor: n_cor.max(2),
            camadas_normal: n_normal.max(2),
            sem_normais: n_normal == 0,
            por_fonte,
            erros,
            camadas: Vec::new(),
        }
    }

    fn refazer_tabela(&mut self, cena: &CenaVista) {
        let camadas = self
            .texturas
            .as_ref()
            .map(|t| t.camadas.clone())
            .unwrap_or_default();
        let vista = self.escrever_tabela(cena, &camadas);
        if let Some(c) = self.cena.as_mut() {
            c.vista_materiais = vista;
        }
        self.tabela_pendente = false;
    }

    /// Solta os recursos grandes que dependem do tamanho do quadro e da qualidade (alvos de tela e
    /// mapas de sombra: de 50 a 110 MiB a 1080p) e os conjuntos de textura guardados. O que é barato de manter e caro de refazer
    /// (pipelines, tabela BRDF, céu e a tabela de materiais) fica. Voltar ao Realista recria os
    /// alvos sozinho, no primeiro quadro.
    pub fn liberar_alvos(&mut self) {
        self.alvos = None;
        self.sombra = None;
        self.alvos_passes = None;
        self.indireta.liberar();
        self.ultimo_quadro = None;
        // Os conjuntos de textura guardados (até centenas de MiB) só servem a quem alterna no
        // Realista; o em uso fica.
        self.texturas_guardadas.clear();
    }

    /// A memória que os recursos do Realista ocupam agora (soma do que foi alocado).
    pub fn memoria_alocada(&self) -> MemoriaRealista {
        let mut m = MemoriaRealista {
            tabela_brdf: bytes_de_textura(
                LADO_TABELA_BRDF as u32,
                LADO_TABELA_BRDF as u32,
                1,
                1,
                BYTES_RG16F,
            ),
            uniformes: BYTES_UNIFORMES,
            materiais: BYTES_MATERIAIS_VAZIOS,
            ..Default::default()
        };
        if let Some(a) = &self.alvos {
            m.alvos = super::memoria::bytes_dos_alvos_com(
                a.largura,
                a.altura,
                bytes_do_formato(self.formato_hdr),
                bytes_do_formato(self.formato_ao),
            );
        }
        if let Some(s) = &self.sombra {
            m.sombra = bytes_de_textura(s.tamanho, s.tamanho, s.camadas, 1, BYTES_PROFUNDIDADE);
        }
        if let Some(c) = &self.ceu {
            let res = c.cubo.width();
            m.ceu = bytes_de_textura(res, res, 6, c.niveis, BYTES_RGBA16F)
                + bytes_de_textura(c.equirret.width(), c.equirret.height(), 1, 1, BYTES_RGBA16F);
        }
        if let Some(t) = &self.texturas {
            m.texturas = t.bytes();
            debug_assert_eq!(t.cor.size().depth_or_array_layers, t.camadas_cor);
            debug_assert_eq!(t.normal.size().depth_or_array_layers, t.camadas_normal);
        }
        m.texturas_guardadas = self.texturas_guardadas.iter().map(TexturasGpu::bytes).sum();
        m.luzes = self.luzes.memoria();
        m.indireta = self.bytes_da_indireta();
        m.espelhos = super::memoria::BYTES_ESPELHO_VAZIO;
        if let Some(e) = &self.espelhos {
            m.espelhos += bytes_de_textura(
                e.largura,
                e.altura,
                super::memoria::CAMADAS_DE_ESPELHO,
                1,
                BYTES_RGBA16F,
            ) + bytes_de_textura(e.largura, e.altura, 1, 1, BYTES_PROFUNDIDADE);
            debug_assert_eq!(
                e.cor.depth_or_array_layers(),
                super::memoria::CAMADAS_DE_ESPELHO
            );
            debug_assert_eq!(e.profundidade.width(), e.largura);
        }
        if let Some(c) = &self.cena {
            m.materiais += c.bytes_materiais;
            let indices =
                |i: &Option<(wgpu::Buffer, u32)>| i.as_ref().map_or(0, |(_, n)| u64::from(*n) * 4);
            m.geometria = u64::from(c.n_vertices) * super::memoria::BYTES_POR_VERTICE
                + c.blocos
                    .iter()
                    .map(|b| indices(&b.indices_opacos) + indices(&b.indices_vidro))
                    .sum::<u64>();
        }
        m
    }

    fn garantir_alvos(&mut self, largura: u32, altura: u32) {
        if let Some(a) = &self.alvos
            && a.largura == largura
            && a.altura == altura
        {
            return;
        }
        let criar = |nome: &str, formato| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(nome),
                size: wgpu::Extent3d {
                    width: largura,
                    height: altura,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: formato,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        self.alvos = Some(AlvosRealista {
            largura,
            altura,
            hdr: self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("realista hdr"),
                size: wgpu::Extent3d {
                    width: largura,
                    height: altura,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.formato_hdr,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            }),
            profundidade: criar("realista profundidade", FORMATO_PROFUNDIDADE),
            ao_a: criar("realista ao a", self.formato_ao),
            ao_b: criar("realista ao b", self.formato_ao),
            acumulado: criar("realista acumulado", self.formato_hdr),
        });
    }

    fn garantir_sombra(&mut self, q: &QualidadeRealista) {
        if let Some(s) = &self.sombra
            && s.tamanho == q.tamanho_sombra
            && s.camadas == camadas_de_sombra(q.cascatas)
        {
            return;
        }
        // Sempre um array de 2 camadas ou mais (ver `CAMADAS_MINIMAS_DE_SOMBRA`).
        let camadas = camadas_de_sombra(q.cascatas);
        let textura = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("realista sombras"),
            size: wgpu::Extent3d {
                width: q.tamanho_sombra,
                height: q.tamanho_sombra,
                depth_or_array_layers: camadas,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMATO_PROFUNDIDADE,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let vista_array = textura.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let vistas = (0..camadas)
            .map(|i| {
                textura.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: i,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        self.sombra = Some(SombraGpu {
            tamanho: q.tamanho_sombra,
            camadas,
            vista_array,
            vistas,
        });
    }

    fn chave_do_ceu(
        opcoes: &OpcoesRealista,
        sol: V3,
        lux: [f32; 3],
        q: &QualidadeRealista,
    ) -> ChaveCeu {
        let bits = |x: f64| x as f32;
        match &opcoes.ceu {
            Ceu::Procedural { turbidez } => ChaveCeu {
                tipo: 0,
                turbidez: turbidez.to_bits(),
                sol: [
                    bits(sol[0]).to_bits(),
                    bits(sol[1]).to_bits(),
                    bits(sol[2]).to_bits(),
                ],
                lux: [lux[0].to_bits(), lux[1].to_bits(), lux[2].to_bits()],
                arquivo: None,
                resolucao: q.resolucao_ceu,
            },
            Ceu::HdrEmbutido => ChaveCeu {
                tipo: 1,
                turbidez: 0,
                sol: [0; 3],
                lux: [0; 3],
                arquivo: None,
                resolucao: q.resolucao_ceu,
            },
            Ceu::Hdr(h) => ChaveCeu {
                tipo: 2,
                turbidez: 0,
                sol: [0; 3],
                lux: [0; 3],
                arquivo: Some(Arc::clone(h)),
                resolucao: q.resolucao_ceu,
            },
        }
    }

    /// Refaz o céu (CPU → GPU) se a chave mudou. A rotação do HDR não entra na chave: ela vale
    /// no shader (e a cubemap do HDR é refeita quando ela muda, ver abaixo).
    fn garantir_ceu(
        &mut self,
        opcoes: &OpcoesRealista,
        q: &QualidadeRealista,
        sol: V3,
        lux: [f32; 3],
    ) {
        let mut chave = Self::chave_do_ceu(opcoes, sol, lux, q);
        // O HDR guarda a rotação dentro da cubemap (IBL), então ela faz parte da chave.
        if chave.tipo != 0 {
            chave.turbidez = opcoes.rotacao_ceu_graus.to_bits();
        }
        if self.ceu.as_ref().is_some_and(|c| c.chave == chave) {
            return;
        }
        let res = q.resolucao_ceu as usize;
        let niveis = niveis_do_cubo(q.resolucao_ceu) as usize;
        let (fonte, equirret_pixels, (eq_l, eq_a)) = match &opcoes.ceu {
            Ceu::Procedural { turbidez } => {
                let preetham = CeuPreetham::novo(sol, *turbidez, lux);
                let fonte = ibl::construir_fonte(res, 2, &|d| preetham.radiancia(d));
                let (l, a) = (
                    super::memoria::EQUIRRET_PROCEDURAL.0 as usize,
                    super::memoria::EQUIRRET_PROCEDURAL.1 as usize,
                );
                let mut px = Vec::with_capacity(l * a);
                for y in 0..a {
                    let el = (0.5 - (y as f64 + 0.5) / a as f64) * std::f64::consts::PI;
                    for x in 0..l {
                        let az = ((x as f64 + 0.5) / l as f64 - 0.5) * std::f64::consts::TAU;
                        let d = [az.sin() * el.cos(), az.cos() * el.cos(), el.sin()];
                        px.push(preetham.radiancia(d));
                    }
                }
                (fonte, px, (l as u32, a as u32))
            }
            Ceu::HdrEmbutido | Ceu::Hdr(_) => {
                let imagem: &ImagemHdr = match &opcoes.ceu {
                    Ceu::Hdr(h) => h.as_ref(),
                    _ => ceu::hdr_embutido(),
                };
                let rot = opcoes.rotacao_ceu_graus;
                // A luz de ambiente sai de uma cópia reduzida (sem cintilar ao girar o céu) e o
                // fundo, de outra, com o maior lado dentro do limite de textura.
                let fonte = ceu::fonte_ibl_hdr(imagem, res, rot);
                let reduzida = imagem.reduzida_para(super::memoria::EQUIRRET_LADO_MAXIMO as usize);
                let px: Vec<[f32; 3]> = reduzida
                    .pixels
                    .iter()
                    .map(|p| {
                        [
                            p[0] * NITS_POR_UNIDADE_HDR,
                            p[1] * NITS_POR_UNIDADE_HDR,
                            p[2] * NITS_POR_UNIDADE_HDR,
                        ]
                    })
                    .collect();
                let dims = (reduzida.largura as u32, reduzida.altura as u32);
                (fonte, px, dims)
            }
        };
        debug_assert_eq!((eq_l, eq_a), dimensoes_da_equirretangular(&opcoes.ceu));
        let sh9 = projetar_sh(&fonte, res);
        let cubo_cpu = prefiltrar(&fonte, res, niveis);

        // Solta o céu velho antes de criar o novo: sem isto os dois existiriam ao mesmo tempo (o
        // equirretangular de um HDR chega a 16 MiB) até o fim da função.
        self.ceu = None;
        let cubo = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("realista ceu cubo"),
            size: wgpu::Extent3d {
                width: q.resolucao_ceu,
                height: q.resolucao_ceu,
                depth_or_array_layers: 6,
            },
            mip_level_count: niveis as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMATO_HDR,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (nivel, dados) in cubo_cpu.niveis.iter().enumerate() {
            let lado = (q.resolucao_ceu >> nivel).max(1);
            let por_face = (lado * lado) as usize;
            for face in 0..6usize {
                let bytes = bytes_rgba16f(
                    &dados[face * por_face..(face + 1) * por_face],
                    ESCALA_AMBIENTE,
                );
                self.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &cubo,
                        mip_level: nivel as u32,
                        origin: wgpu::Origin3d {
                            x: 0,
                            y: 0,
                            z: face as u32,
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    &bytes,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(lado * 8),
                        rows_per_image: Some(lado),
                    },
                    wgpu::Extent3d {
                        width: lado,
                        height: lado,
                        depth_or_array_layers: 1,
                    },
                );
            }
        }
        let vista_cubo = cubo.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });
        let equirret = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("realista ceu equirretangular"),
            size: wgpu::Extent3d {
                width: eq_l,
                height: eq_a,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMATO_HDR,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            equirret.as_image_copy(),
            &bytes_rgba16f(&equirret_pixels, ESCALA_AMBIENTE),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(eq_l * 8),
                rows_per_image: Some(eq_a),
            },
            wgpu::Extent3d {
                width: eq_l,
                height: eq_a,
                depth_or_array_layers: 1,
            },
        );
        let vista_equirret = equirret.create_view(&wgpu::TextureViewDescriptor::default());
        let mut sh = [[0.0f32; 4]; 9];
        for (k, c) in sh9.iter().enumerate() {
            sh[k] = vec4(*c, 0.0);
        }
        self.ceu = Some(CeuGpu {
            chave,
            cubo,
            vista_cubo,
            equirret,
            vista_equirret,
            sh,
            niveis: niveis as u32,
        });
    }

    /// Monta os uniformes de um quadro. `deslocamento` em pixels (subpixel).
    #[allow(clippy::too_many_arguments)]
    fn globais(
        &self,
        c: &ContextoRealista<'_>,
        q: &QualidadeRealista,
        cascatas: &[Cascata],
        sol: Option<(V3, [f32; 3])>,
        deslocamento: (f64, f64),
        peso: f32,
        luzes: &LuzesDoQuadro<'_>,
    ) -> GlobaisRealista {
        let camera = c.camera;
        let aspecto = c.aspecto();
        let vp_f64 = c.na_janela(&camera.matriz_visao_projecao_relativa(c.origem, aspecto));
        let vp = com_deslocamento(&vp_f64, deslocamento.0, deslocamento.1, c.largura, c.altura);
        let identidade = crate::matematica::IDENTIDADE;
        let vp_inv = inversa(&vp).unwrap_or(identidade);
        let projecao = c.na_janela(&camera.matriz_projecao(aspecto));
        let proj_inv = inversa(&projecao).unwrap_or(identidade);
        let rel = |p: V3| {
            [
                (p[0] - c.origem[0]) as f32,
                (p[1] - c.origem[1]) as f32,
                (p[2] - c.origem[2]) as f32,
            ]
        };
        let frente = camera.direcao_de_visao();
        let perspectiva = matches!(camera.projecao, modelo::Projecao::Perspectiva { .. });
        let mut g = GlobaisRealista::zeroed();
        g.vp = para_f32(&vp);
        g.vp_inv = para_f32(&vp_inv);
        g.proj_inv = para_f32(&proj_inv);
        for (i, casc) in cascatas.iter().enumerate().take(4) {
            g.cascata[i] = para_f32(&casc.matriz);
            g.divisoes[i] = casc.fim_mm as f32;
            g.texel_sombra[i] = casc.texel_mm as f32;
        }
        g.olho = vec4(rel(camera.olho), if perspectiva { 1.0 } else { 0.0 });
        g.para_olho = [-frente[0] as f32, -frente[1] as f32, -frente[2] as f32, 0.0];
        g.frente = [frente[0] as f32, frente[1] as f32, frente[2] as f32, 0.0];
        if let Some((dir, lux)) = sol {
            g.sol_dir = [dir[0] as f32, dir[1] as f32, dir[2] as f32, 1.0];
            g.sol_cor = [lux[0], lux[1], lux[2], COS_RAIO_DO_SOL];
        }
        if let Some(ceu) = &self.ceu {
            g.sh = ceu.sh;
            g.p0[3] = (ceu.niveis.max(1) - 1) as f32;
        }
        let o = c.opcoes;
        g.p0[0] = super::tom::fator_de_exposicao(o.exposicao_ev);
        g.p0[1] = o.intensidade_ceu.max(0.0);
        g.p0[2] = cascatas.len() as f32;
        g.p1 = [
            c.largura as f32,
            c.altura as f32,
            1.0 / c.largura as f32,
            1.0 / c.altura as f32,
        ];
        g.p2 = [
            o.raio_ao_mm.max(1.0),
            o.intensidade_ao.clamp(0.0, 4.0),
            q.ao_fatias as f32,
            q.ao_passos as f32,
        ];
        g.p3 = [
            peso,
            q.raio_pcf as f32,
            if q.fxaa { 1.0 } else { 0.0 },
            if o.oclusao_ambiente { 1.0 } else { 0.0 },
        ];
        let giro = match o.ceu {
            Ceu::Procedural { .. } => 0.0,
            _ => (o.rotacao_ceu_graus / 360.0) as f32,
        };
        g.p4 = [
            projecao[0] as f32,
            projecao[5] as f32,
            q.tamanho_sombra as f32,
            giro,
        ];
        g.p5 = [
            COS_RAIO_DO_SOL,
            if matches!(o.ceu, Ceu::Procedural { .. }) {
                1.0
            } else {
                0.0
            },
            if self.capacidades.hdr_renderizavel {
                0.0
            } else {
                1.0
            },
            q.teto_raio_ao_px as f32,
        ];
        for (i, sp) in luzes.sombras.iter().enumerate().take(4) {
            g.luz_sombra[i] = para_f32(&sp.matriz);
        }
        for (i, e) in luzes.espelhos.iter().enumerate().take(2) {
            let (n, d) = e.plano;
            g.espelho_plano[i] = [n[0] as f32, n[1] as f32, n[2] as f32, d as f32];
        }
        g.p7[0] = luzes.espelhos.len().min(2) as f32;
        let (direita, cima) = eixos_da_imagem(camera);
        g.cam_direita = vec4(
            [direita[0] as f32, direita[1] as f32, direita[2] as f32],
            0.0,
        );
        g.cam_cima = vec4([cima[0] as f32, cima[1] as f32, cima[2] as f32], 0.0);
        if let Some(j) = &c.janela {
            g.janela = [
                j.x as f32,
                j.y as f32,
                j.largura_total as f32,
                j.altura_total as f32,
            ];
        }
        g.p6 = [
            luzes.regioes_x as f32,
            luzes.n as f32,
            luzes::LADO_REGIAO_PX as f32,
            q.tamanho_sombra_spot as f32,
        ];
        g
    }

    /// Os uniformes da passada do reflexo de um espelho: os do quadro, com a câmera refletida, o
    /// corte oblíquo, sem GTAO e sem espelhos (um espelho não reflete outro).
    fn globais_do_espelho(
        base: &GlobaisRealista,
        v: &VistaEspelhada,
        c: &ContextoRealista<'_>,
        deslocamento: (f64, f64),
    ) -> GlobaisRealista {
        let mut g = *base;
        let vp = com_deslocamento(
            &c.na_janela(&v.vp),
            deslocamento.0,
            deslocamento.1,
            c.largura,
            c.altura,
        );
        let vp_ceu = com_deslocamento(
            &c.na_janela(&v.vp_sem_corte),
            deslocamento.0,
            deslocamento.1,
            c.largura,
            c.altura,
        );
        g.vp = para_f32(&vp);
        g.vp_inv = para_f32(&inversa(&vp_ceu).unwrap_or(crate::matematica::IDENTIDADE));
        let f = |p: V3| [p[0] as f32, p[1] as f32, p[2] as f32];
        g.olho = vec4(f(v.olho), 1.0);
        g.frente = vec4(f(v.frente), 0.0);
        g.para_olho = vec4(f([-v.frente[0], -v.frente[1], -v.frente[2]]), 0.0);
        g.p3[3] = 0.0;
        g.p7[0] = 0.0;
        g
    }

    /// Cria (ou refaz, se o tamanho mudou) os alvos do reflexo; solta-os quando não há espelho
    /// visível e a cena deixou de ter espelho no quadro.
    fn garantir_espelhos(&mut self, largura: u32, altura: u32, preciso: bool) {
        if !preciso {
            return;
        }
        if let Some(e) = &self.espelhos
            && e.largura == largura
            && e.altura == altura
        {
            return;
        }
        let criar = |nome: &str, formato, camadas| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(nome),
                size: wgpu::Extent3d {
                    width: largura,
                    height: altura,
                    depth_or_array_layers: camadas,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: formato,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        let cor = criar(
            "realista espelhos cor",
            FORMATO_HDR,
            super::memoria::CAMADAS_DE_ESPELHO,
        );
        let vista_array = cor.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let vistas = (0..super::memoria::CAMADAS_DE_ESPELHO)
            .map(|i| {
                cor.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: i,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let profundidade = criar("realista espelhos profundidade", FORMATO_PROFUNDIDADE, 1);
        let vista_profundidade = profundidade.create_view(&wgpu::TextureViewDescriptor::default());
        self.espelhos = Some(EspelhosGpu {
            largura,
            altura,
            cor,
            vista_array,
            vistas,
            profundidade,
            vista_profundidade,
        });
    }

    /// O grupo 1 (cena) dos passes que sombreiam ou leem materiais: sombras, ambiente, tabela de
    /// materiais, texturas e luzes. `ao` é a textura de oclusão, `reflexo` a do espelho. `None` se o
    /// quadro ainda não criou as sombras ou o céu.
    fn criar_grupo_cena(
        &self,
        ao: &wgpu::TextureView,
        reflexo: &wgpu::TextureView,
        vistas_luzes: &luzes_gpu::VistasLuzes<'_>,
    ) -> Option<wgpu::BindGroup> {
        let (sombra, ceu) = (self.sombra.as_ref()?, self.ceu.as_ref()?);
        let vista_materiais = match self.cena.as_ref() {
            Some(m) => &m.vista_materiais,
            None => &self.vista_materiais_vazios,
        };
        let (vista_tex_cor, vista_tex_normal) = match &self.texturas {
            Some(t) => (&t.vista_cor, &t.vista_normal),
            None => (&self.vista_tex_cor_vazia, &self.vista_tex_normal_vazia),
        };
        Some(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("realista cena"),
            layout: &self.layout_cena,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&sombra.vista_array),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.amostrador_comparacao),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(ao),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&self.vista_tabela_brdf),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&ceu.vista_cubo),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(&self.amostrador_linear),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(vista_materiais),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::TextureView(&ceu.vista_equirret),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::Sampler(&self.amostrador_equirret),
                },
                wgpu::BindGroupEntry {
                    binding: 12,
                    resource: wgpu::BindingResource::TextureView(vista_tex_cor),
                },
                wgpu::BindGroupEntry {
                    binding: 13,
                    resource: wgpu::BindingResource::TextureView(vista_tex_normal),
                },
                wgpu::BindGroupEntry {
                    binding: 14,
                    resource: wgpu::BindingResource::Sampler(&self.amostrador_textura),
                },
                wgpu::BindGroupEntry {
                    binding: 15,
                    resource: wgpu::BindingResource::TextureView(vistas_luzes.tabela),
                },
                wgpu::BindGroupEntry {
                    binding: 16,
                    resource: wgpu::BindingResource::TextureView(vistas_luzes.grade),
                },
                wgpu::BindGroupEntry {
                    binding: 17,
                    resource: wgpu::BindingResource::TextureView(vistas_luzes.lista),
                },
                wgpu::BindGroupEntry {
                    binding: 18,
                    resource: wgpu::BindingResource::TextureView(vistas_luzes.sombra),
                },
                wgpu::BindGroupEntry {
                    binding: 19,
                    resource: wgpu::BindingResource::TextureView(reflexo),
                },
            ],
        }))
    }

    /// Desenha um quadro Realista na textura de destino.
    ///
    /// Entradas fora do que o desenho aguenta são corrigidas, sem pânico: largura ou altura zero
    /// valem 1, e um HDR montado à mão que não passa em [`ImagemHdr::validar`] (lados nulos,
    /// quantidade de pixels que não bate, grande demais) é trocado pelo céu procedural padrão.
    pub fn desenhar(&mut self, c: &ContextoRealista<'_>) {
        // A luz indireta sai do renderizador durante o quadro: o acumulador é alterado enquanto as
        // passadas do quadro emprestam o resto.
        let mut indireta = std::mem::take(&mut self.indireta);
        self.desenhar_quadro(c, &mut indireta);
        self.indireta = indireta;
    }

    fn desenhar_quadro(&mut self, c: &ContextoRealista<'_>, ind: &mut RecursosIndireta) {
        let hdr_invalido = matches!(&c.opcoes.ceu, Ceu::Hdr(h) if h.validar().is_err());
        let opcoes_corrigidas;
        let corrigido;
        let c = if hdr_invalido {
            opcoes_corrigidas = OpcoesRealista {
                ceu: Ceu::default(),
                ..c.opcoes.clone()
            };
            corrigido = ContextoRealista {
                largura: c.largura.max(1),
                altura: c.altura.max(1),
                opcoes: &opcoes_corrigidas,
                ..*c
            };
            &corrigido
        } else {
            corrigido = ContextoRealista {
                largura: c.largura.max(1),
                altura: c.altura.max(1),
                ..*c
            };
            &corrigido
        };
        // Modo de compatibilidade: as opções efetivas trazem os limites dele.
        let resolvido = compat::resolver(c.opcoes.compatibilidade, &self.capacidades);
        let opcoes_compat;
        let contexto_compat;
        let c = if resolvido.compativel {
            opcoes_compat = compat::efetivas(c.opcoes, &resolvido);
            contexto_compat = ContextoRealista {
                opcoes: &opcoes_compat,
                ..*c
            };
            &contexto_compat
        } else {
            c
        };
        let limite = self.device.limits().max_texture_dimension_2d;
        let q = c.opcoes.qualidade.validada(limite);
        let (largura, altura) = (c.largura.max(1), c.altura.max(1));
        self.ultimo_quadro = Some((largura, altura, c.janela));
        self.garantir_alvos(largura, altura);
        self.garantir_sombra(&q);
        self.garantir_texturas(&q, c.opcoes.relevo_das_fotos);

        // Sol.
        let (_, altura_sol) = c.opcoes.sol.azimute_e_altura();
        let direcao_sol = c.opcoes.sol.direcao_para_o_sol();
        let turbidez = match c.opcoes.ceu {
            Ceu::Procedural { turbidez } => turbidez,
            _ => TURBIDEZ_PADRAO,
        };
        let lux_cru = iluminancia_do_sol(altura_sol, turbidez);
        self.garantir_ceu(c.opcoes, &q, direcao_sol, lux_cru);
        let intensidade = c.opcoes.sol.intensidade.max(0.0);
        let lux = [
            lux_cru[0] * intensidade,
            lux_cru[1] * intensidade,
            lux_cru[2] * intensidade,
        ];
        let aspecto = c.aspecto();
        let cascatas: Vec<Cascata> = if c.opcoes.sol.sol_visivel() && c.geometria.is_some() {
            cascatas::calcular(
                c.camera,
                aspecto,
                c.origem,
                direcao_sol,
                &c.caixa,
                &ConfigCascatas {
                    quantidade: q.cascatas as usize,
                    tamanho: q.tamanho_sombra,
                    lambda: 0.6,
                    distancia_maxima_mm: c.opcoes.alcance_sombra_mm,
                    alcance_estavel: q.alcance_estavel,
                },
            )
            .unwrap_or_default()
        } else {
            Vec::new()
        };
        // Sol abaixo do horizonte (ou desligado): sem luz direta, sem sombra e sem disco.
        let sol = c.opcoes.sol.sol_visivel().then_some((direcao_sol, lux));
        let com_sombra = !cascatas.is_empty();

        for (i, casc) in cascatas.iter().enumerate() {
            self.queue.write_buffer(
                &self.buffer_cascatas,
                i as u64 * PASSO_CASCATA,
                cast_slice(&para_f32(&casc.matriz)),
            );
        }

        // Espelhos planares: os maiores visíveis, até o que a qualidade permite.
        let vistas_espelho: Vec<VistaEspelhada> = match (&self.cena, c.geometria) {
            (Some(cena), Some(_)) if q.espelhos_planares > 0 => {
                espelhos::escolher(&cena.planos_espelho, c.camera, q.espelhos_planares as usize)
                    .iter()
                    .filter_map(|p| espelhos::vista_espelhada(c.camera, aspecto, c.origem, p))
                    .collect()
            }
            _ => Vec::new(),
        };
        self.garantir_espelhos(largura, altura, !vistas_espelho.is_empty());
        // Luzes: ordenadas, com sombra para os spots mais fortes, agrupadas por região da tela:
        // uma grade para a câmera e uma para a vista refletida de cada espelho (a luz que só o
        // reflexo enxerga também precisa acender o que está nele).
        let mut luzes_prep = luzes::preparar_com_limiar(
            &c.opcoes.luzes,
            luzes::limiar_para_ev(f64::from(c.opcoes.exposicao_ev)),
        );
        // As mais intensas (a lista já vem ordenada); o modo compatível limita.
        luzes_prep.luzes.truncate(q.luzes_maximas as usize);
        let sombras_spot = luzes_prep.sombras(&q, c.origem);
        let vp_sem_deslocamento =
            c.na_janela(&c.camera.matriz_visao_projecao_relativa(c.origem, aspecto));
        let rel_olho = |p: V3| [p[0] - c.origem[0], p[1] - c.origem[1], p[2] - c.origem[2]];

        // O que desenhar em cada passe: recorte pela pirâmide de visão (a caixa de cada objeto) e,
        // na navegação, o nível de detalhe de cada objeto pesado (o mesmo em todos os passes do
        // quadro, para a profundidade, a sombra e o sombreamento verem a mesma superfície).
        let altura_da_imagem = c.janela.map_or(altura, |j| j.altura_total);
        let escolhas: Vec<u8> = match (c.layout, c.niveis.is_some()) {
            (Some(l), true) => crate::desenho::escolher_niveis(
                l,
                c.camera,
                altura_da_imagem,
                crate::simplificacao::TOLERANCIA_PADRAO_PX,
            ),
            _ => Vec::new(),
        };
        let plano_para = |planos: Planos, matriz: &Mat4| -> Option<PlanoDeDesenho> {
            let l = c.layout?;
            Some(if q.recorte_pela_visao {
                let v = Volume::novo(matriz, c.origem, planos, 2.0, largura.min(altura));
                l.listar(&escolhas, &|b| v.pode_ver(b))
            } else {
                l.listar(&escolhas, &|_| true)
            })
        };
        let plano_camera = plano_para(Planos::TODOS, &vp_sem_deslocamento);
        self.estatisticas = plano_camera
            .as_ref()
            .map(|p| p.estatisticas(c.layout.is_some_and(|l| l.com_vidro)));
        let plano_cascata: Vec<Option<PlanoDeDesenho>> = cascatas
            .iter()
            .map(|casc| plano_para(Planos::LATERAIS, &casc.matriz))
            .collect();
        let plano_spot: Vec<Option<PlanoDeDesenho>> = sombras_spot
            .iter()
            .map(|sp| plano_para(Planos::LATERAIS, &sp.matriz))
            .collect();
        let plano_espelho: Vec<Option<PlanoDeDesenho>> = vistas_espelho
            .iter()
            .map(|v| plano_para(Planos::SEM_PERTO, &c.na_janela(&v.vp_sem_corte)))
            .collect();
        let agrupamento = (!luzes_prep.luzes.is_empty()).then(|| {
            self.agrupamentos.obter(
                0,
                &luzes_prep,
                c.origem,
                &vp_sem_deslocamento,
                (largura, altura),
                fundo_da_cena(rel_olho(c.camera.olho), &c.caixa, c.origem, c.camera.longe),
            )
        });
        let agrupamentos_espelho: Vec<luzes::Agrupamento> = if luzes_prep.luzes.is_empty() {
            Vec::new()
        } else {
            vistas_espelho
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    // O `vp_sem_corte` tem o mesmo x e y do oblíquo (o corte só mexe na
                    // profundidade) e o z de uma projeção comum, que é o que a grade supõe.
                    self.agrupamentos.obter(
                        i + 1,
                        &luzes_prep,
                        c.origem,
                        &c.na_janela(&v.vp_sem_corte),
                        (largura, altura),
                        fundo_da_cena(v.olho, &c.caixa, c.origem, c.camera.longe),
                    )
                })
                .collect()
        };
        let mut todos_agrupamentos: Vec<&luzes::Agrupamento> = agrupamento.iter().collect();
        todos_agrupamentos.extend(agrupamentos_espelho.iter());
        self.luzes.atualizar(
            &luzes_prep,
            c.origem,
            &sombras_spot,
            &q,
            &todos_agrupamentos,
        );
        for (i, sp) in sombras_spot.iter().enumerate() {
            self.queue.write_buffer(
                &self.buffer_cascatas,
                (PRIMEIRA_ENTRADA_SPOT + i as u64) * PASSO_CASCATA,
                cast_slice(&para_f32(&sp.matriz)),
            );
        }
        let info_luzes = LuzesDoQuadro {
            n: luzes_prep.luzes.len(),
            regioes_x: agrupamento.as_ref().map_or(0, |a| a.regioes_x),
            sombras: &sombras_spot,
            espelhos: &vistas_espelho,
        };

        let n_amostras = q.amostras_antisserrilhado;
        let g0 = self.globais(
            c,
            &q,
            &cascatas,
            sol,
            (0.0, 0.0),
            1.0 / n_amostras as f32,
            &info_luzes,
        );
        // Luz indireta: o plano do quadro (e a preparação da BVH, do acumulador e dos alvos).
        let plano_ind = self.planejar_indireta(ind, c, &q, resolvido.compativel, n_amostras, &g0);
        // Um quadro que não compõe a luz indireta deixa o HDR dos alvos com outra imagem.
        if plano_ind.is_none() || ind.alvos.is_none() {
            ind.esquecer_a_composicao();
            ind.abandonar_o_reinicio_em_curso();
        }
        let (Some(alvos), Some(sombra)) = (self.alvos.as_ref(), self.sombra.as_ref()) else {
            return;
        };
        let materiais = self.cena.as_ref();

        let vista = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let v_hdr = vista(&alvos.hdr);
        let v_prof = vista(&alvos.profundidade);
        let v_ao_a = vista(&alvos.ao_a);
        let v_ao_b = vista(&alvos.ao_b);
        let v_acum = vista(&alvos.acumulado);
        let v_destino = vista(c.destino);

        let grupo_cena = |ao: &wgpu::TextureView,
                          reflexo: &wgpu::TextureView,
                          vistas_luzes: &luzes_gpu::VistasLuzes<'_>| {
            self.criar_grupo_cena(ao, reflexo, vistas_luzes)
        };
        // O GTAO termina no `ao_a` (h: a → b, v: b → a).
        let vista_reflexo = match &self.espelhos {
            Some(e) if !vistas_espelho.is_empty() => &e.vista_array,
            _ => &self.vista_espelho_vazio,
        };
        let Some(g_cena) = grupo_cena(&v_ao_a, vista_reflexo, &self.luzes.vistas(0)) else {
            return;
        };
        // A passada do reflexo não lê o que ela mesma escreve: usa a camada vazia, e a grade de
        // luzes da vista refletida de cada espelho.
        let g_cena_espelho: Vec<wgpu::BindGroup> = (0..vistas_espelho.len())
            .filter_map(|i| {
                grupo_cena(
                    &v_ao_a,
                    &self.vista_espelho_vazio,
                    &self.luzes.vistas(1 + i),
                )
            })
            .collect();
        let g_ao = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("realista ao"),
            layout: &self.layout_ao,
            entries: &[wgpu::BindGroupEntry {
                binding: 9,
                resource: wgpu::BindingResource::TextureView(&v_prof),
            }],
        });
        let g_desfoque = |origem: &wgpu::TextureView| {
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("realista desfoque"),
                layout: &self.layout_desfoque,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(origem),
                    },
                    wgpu::BindGroupEntry {
                        binding: 9,
                        resource: wgpu::BindingResource::TextureView(&v_prof),
                    },
                ],
            })
        };
        let g_desfoque_h = g_desfoque(&v_ao_a);
        let g_desfoque_v = g_desfoque(&v_ao_b);
        let g_tom = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("realista tom"),
            layout: &self.layout_tom,
            entries: &[wgpu::BindGroupEntry {
                binding: 10,
                resource: wgpu::BindingResource::TextureView(&v_hdr),
            }],
        });
        let g_final = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("realista final"),
            layout: &self.layout_final,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: wgpu::BindingResource::TextureView(&v_acum),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(&self.amostrador_linear),
                },
            ],
        });

        let geometria = c.geometria;
        let recursos: &[BlocoRealista] = materiais.map_or(&[][..], |m| m.blocos.as_slice());
        let instanciados_gpu = c.instanciados;
        let recursos_instanciados: &[Vec<BlocoRealista>] =
            materiais.map_or(&[][..], |m| m.instanciados.as_slice());
        let com_vidro = materiais.is_some_and(|m| m.com_vidro);
        let niveis_gpu = c.niveis;
        // `vidro`: só os triângulos de vidro; senão, os opacos (todos, se a cena não tem vidro).
        // `plano`: o que o passe desenha (recorte e níveis); `None` = tudo, como antes do recorte.
        // Cada bloco liga o seu buffer de vértices, o seu de dados e as suas listas de índices.
        let desenhar_malha_de = |p: &mut wgpu::RenderPass<'_>,
                                 plano: Option<&PlanoDeDesenho>,
                                 com_aparencias: bool,
                                 vidro: bool| {
            let Some(blocos) = geometria else {
                return;
            };
            let usa_indices = vidro || com_vidro;
            let Some(plano) = plano else {
                for (i, bloco) in blocos.iter().enumerate() {
                    let Some(r) = recursos.get(i) else {
                        continue;
                    };
                    if !ligar_bloco(p, bloco, r, com_aparencias) {
                        continue;
                    }
                    if usa_indices {
                        let lista = if vidro {
                            &r.indices_vidro
                        } else {
                            &r.indices_opacos
                        };
                        if let Some((ind, k)) = lista {
                            p.set_index_buffer(ind.slice(..), wgpu::IndexFormat::Uint32);
                            p.draw_indexed(0..*k, 0, 0..1);
                        }
                    } else {
                        p.draw(0..bloco.n, 0..1);
                    }
                }
                return;
            };
            // Um bloco só é religado quando muda: o último ligado (e a sua lista de índices) fica no
            // passe. `None` depois de uma falha de `ligar_bloco` (que já pôs o vértice dele no passe).
            if usa_indices {
                let intervalos = if vidro { &plano.vidro } else { &plano.opacos };
                let mut ligado = None;
                for f in intervalos {
                    let (Some(bloco), Some(r)) =
                        (blocos.get(f.bloco as usize), recursos.get(f.bloco as usize))
                    else {
                        continue;
                    };
                    let lista = if vidro {
                        &r.indices_vidro
                    } else {
                        &r.indices_opacos
                    };
                    let Some((ind, _)) = lista else {
                        continue;
                    };
                    if ligado != Some(f.bloco) {
                        ligado = None;
                        if !ligar_bloco(p, bloco, r, com_aparencias) {
                            continue;
                        }
                        p.set_index_buffer(ind.slice(..), wgpu::IndexFormat::Uint32);
                        ligado = Some(f.bloco);
                    }
                    p.draw_indexed(f.intervalo.clone(), 0, 0..1);
                }
            } else {
                let mut ligado = None;
                for f in &plano.completo {
                    let (Some(bloco), Some(r)) =
                        (blocos.get(f.bloco as usize), recursos.get(f.bloco as usize))
                    else {
                        continue;
                    };
                    if ligado != Some(f.bloco) {
                        ligado = None;
                        if !ligar_bloco(p, bloco, r, com_aparencias) {
                            continue;
                        }
                        ligado = Some(f.bloco);
                    }
                    p.draw(f.intervalo.clone(), 0..1);
                }
            }
            // Os objetos pesados em nível simplificado (nunca vidro: não ganham níveis).
            if !vidro
                && !plano.niveis.is_empty()
                && let Some(nv) = niveis_gpu
            {
                let mut ligado = None;
                for f in &plano.niveis {
                    let Some(nb) = nv.blocos.get(f.bloco as usize) else {
                        continue;
                    };
                    if ligado != Some(f.bloco) {
                        p.set_vertex_buffer(0, nb.vertices.slice(..));
                        if com_aparencias {
                            p.set_vertex_buffer(1, nb.dados.slice(..));
                        }
                        ligado = Some(f.bloco);
                    }
                    p.draw(f.intervalo.clone(), 0..1);
                }
            }
        };
        let desenhar_instanciados_de = |p: &mut wgpu::RenderPass<'_>,
                                        plano: Option<&PlanoDeDesenho>,
                                        com_aparencias: bool,
                                        vidro: bool| {
            if instanciados_gpu.is_empty() {
                return;
            }
            let usa_indices = vidro || com_vidro;
            let slot_inst = if com_aparencias { 2 } else { 1 };
            let desenhar_grupo =
                |p: &mut wgpu::RenderPass<'_>, g_idx: usize, faixas: Range<u32>| {
                    let (Some(g), Some(recs)) = (
                        instanciados_gpu.get(g_idx),
                        recursos_instanciados.get(g_idx),
                    ) else {
                        return;
                    };
                    p.set_vertex_buffer(slot_inst, g.instancias.slice(..));
                    for (bloco, r) in g.blocos.iter().zip(recs) {
                        if !ligar_bloco(p, bloco, r, com_aparencias) {
                            continue;
                        }
                        if usa_indices {
                            let lista = if vidro {
                                &r.indices_vidro
                            } else {
                                &r.indices_opacos
                            };
                            if let Some((ind, k)) = lista {
                                p.set_index_buffer(ind.slice(..), wgpu::IndexFormat::Uint32);
                                p.draw_indexed(0..*k, 0, faixas.clone());
                            }
                        } else {
                            p.draw(0..bloco.n, faixas.clone());
                        }
                    }
                };
            match plano {
                None => {
                    for (g_idx, g) in instanciados_gpu.iter().enumerate() {
                        if g.n_instancias > 0 {
                            desenhar_grupo(p, g_idx, 0..g.n_instancias);
                        }
                    }
                }
                Some(plano) => {
                    for f in &plano.instancias {
                        desenhar_grupo(p, f.grupo as usize, f.instancias.clone());
                    }
                }
            }
        };
        let passe_profundidade = |enc: &mut wgpu::CommandEncoder,
                                  nome: &str,
                                  vista: &wgpu::TextureView,
                                  pipeline: &wgpu::RenderPipeline,
                                  pipeline_inst: &wgpu::RenderPipeline,
                                  grupo: &wgpu::BindGroup,
                                  deslocamento: &[u32],
                                  plano: Option<&PlanoDeDesenho>| {
            let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(nome),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: vista,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            p.set_pipeline(pipeline);
            p.set_bind_group(0, grupo, deslocamento);
            desenhar_malha_de(&mut p, plano, false, false);
            if !instanciados_gpu.is_empty() {
                p.set_pipeline(pipeline_inst);
                desenhar_instanciados_de(&mut p, plano, false, false);
            }
        };
        let passe_tela = |enc: &mut wgpu::CommandEncoder,
                          nome: &str,
                          destino: &wgpu::TextureView,
                          carga: wgpu::LoadOp<wgpu::Color>,
                          pipeline: &wgpu::RenderPipeline,
                          grupo1: &wgpu::BindGroup| {
            let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(nome),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: destino,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: carga,
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            p.set_pipeline(pipeline);
            p.set_bind_group(0, &self.grupo_globais, &[]);
            p.set_bind_group(1, grupo1, &[]);
            p.draw(0..3, 0..1);
        };
        let limpa = wgpu::LoadOp::Clear(wgpu::Color::BLACK);

        let passe_vidro = |enc: &mut wgpu::CommandEncoder| {
            let tem_vidro = recursos.iter().any(|r| r.indices_vidro.is_some())
                || recursos_instanciados
                    .iter()
                    .any(|g| g.iter().any(|r| r.indices_vidro.is_some()));
            if tem_vidro {
                let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("vidro"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &v_hdr,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &v_prof,
                        depth_ops: None,
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                p.set_bind_group(0, &self.grupo_globais, &[]);
                p.set_bind_group(1, &g_cena, &[]);
                p.set_pipeline(&self.pipeline_vidro_filtro);
                desenhar_malha_de(&mut p, plano_camera.as_ref(), true, true);
                if !instanciados_gpu.is_empty() {
                    p.set_pipeline(&self.pipeline_vidro_filtro_instanciado);
                    desenhar_instanciados_de(&mut p, plano_camera.as_ref(), true, true);
                }
                p.set_pipeline(&self.pipeline_vidro_soma);
                desenhar_malha_de(&mut p, plano_camera.as_ref(), true, true);
                if !instanciados_gpu.is_empty() {
                    p.set_pipeline(&self.pipeline_vidro_soma_instanciado);
                    desenhar_instanciados_de(&mut p, plano_camera.as_ref(), true, true);
                }
            }
        };

        // Parte do quadro que se repete por amostra do acúmulo: profundidade (com deslocamento),
        // sombreamento, céu e curva de tom somada ao acumulado.
        let amostra = |enc: &mut wgpu::CommandEncoder,
                       primeira: bool,
                       refazer_profundidade: bool,
                       parada: Option<&wgpu::Texture>| {
            if refazer_profundidade {
                passe_profundidade(
                    enc,
                    "profundidade",
                    &v_prof,
                    &self.pipeline_pre,
                    &self.pipeline_pre_instanciado,
                    &self.grupo_globais,
                    &[],
                    plano_camera.as_ref(),
                );
            }
            // O reflexo de cada espelho: a cena vista pela câmera refletida, sem GTAO.
            if let Some(e) = self.espelhos.as_ref() {
                for (i, camada) in e.vistas.iter().enumerate().take(vistas_espelho.len()) {
                    passe_profundidade(
                        enc,
                        "profundidade espelho",
                        &e.vista_profundidade,
                        &self.pipeline_pre,
                        &self.pipeline_pre_instanciado,
                        &self.globais_espelho[i].1,
                        &[],
                        plano_espelho.get(i).and_then(Option::as_ref),
                    );
                    let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("reflexo"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: camada,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                store: wgpu::StoreOp::Store,
                            },
                            depth_slice: None,
                        })],
                        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                            view: &e.vista_profundidade,
                            depth_ops: None,
                            stencil_ops: None,
                        }),
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    p.set_bind_group(0, &self.globais_espelho[i].1, &[]);
                    p.set_bind_group(1, &g_cena_espelho[i], &[]);
                    p.set_pipeline(&self.pipeline_principal);
                    desenhar_malha_de(
                        &mut p,
                        plano_espelho.get(i).and_then(Option::as_ref),
                        true,
                        false,
                    );
                    if !instanciados_gpu.is_empty() {
                        p.set_pipeline(&self.pipeline_principal_instanciado);
                        desenhar_instanciados_de(
                            &mut p,
                            plano_espelho.get(i).and_then(Option::as_ref),
                            true,
                            false,
                        );
                    }
                    p.set_pipeline(&self.pipeline_ceu);
                    p.draw(0..3, 0..1);
                }
            }
            {
                let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("sombreamento"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &v_hdr,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &v_prof,
                        depth_ops: None,
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                p.set_bind_group(0, &self.grupo_globais, &[]);
                p.set_bind_group(1, &g_cena, &[]);
                p.set_pipeline(&self.pipeline_principal);
                desenhar_malha_de(&mut p, plano_camera.as_ref(), true, false);
                if !instanciados_gpu.is_empty() {
                    p.set_pipeline(&self.pipeline_principal_instanciado);
                    desenhar_instanciados_de(&mut p, plano_camera.as_ref(), true, false);
                }
                p.set_pipeline(&self.pipeline_ceu);
                p.draw(0..3, 0..1);
            }
            if let Some(destino) = parada {
                // Luz indireta: guarda o sombreamento (antes do vidro) e para aqui.
                enc.copy_texture_to_texture(
                    alvos.hdr.as_image_copy(),
                    destino.as_image_copy(),
                    wgpu::Extent3d {
                        width: largura,
                        height: altura,
                        depth_or_array_layers: 1,
                    },
                );
                return;
            }
            passe_vidro(enc);
            passe_tela(
                enc,
                "tom",
                &v_acum,
                if primeira { limpa } else { wgpu::LoadOp::Load },
                &self.pipeline_tom,
                &g_tom,
            );
        };

        // Os uniformes de cada espelho acompanham os do quadro (mesmo deslocamento subpixel).
        let escrever_espelhos = |g: &GlobaisRealista, d: (f64, f64)| {
            for (i, v) in vistas_espelho.iter().enumerate() {
                let ge = Self::globais_do_espelho(g, v, c, d);
                self.queue
                    .write_buffer(&self.globais_espelho[i].0, 0, bytemuck::bytes_of(&ge));
            }
        };
        // --- Envio 1: sombras, profundidade sem deslocamento, GTAO e (sem acúmulo) o quadro todo.
        self.queue
            .write_buffer(&self.globais, 0, bytemuck::bytes_of(&g0));
        escrever_espelhos(&g0, (0.0, 0.0));
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("realista 1"),
            });
        // Luz indireta com o quadro igual ao anterior: as sombras e o GTAO já estão prontos.
        let reaproveitar = plano_ind
            .as_ref()
            .is_some_and(|p| p.etapa != Some(EtapaDoReinicio::CacheA));
        if com_sombra && !reaproveitar {
            for (i, vista) in sombra.vistas.iter().enumerate().take(cascatas.len()) {
                passe_profundidade(
                    &mut enc,
                    "sombra",
                    vista,
                    &self.pipeline_sombra,
                    &self.pipeline_sombra_instanciado,
                    &self.grupo_cascata,
                    &[(i as u64 * PASSO_CASCATA) as u32],
                    plano_cascata.get(i).and_then(Option::as_ref),
                );
            }
        }
        for (i, vista) in self
            .luzes
            .camadas_de_sombra()
            .iter()
            .enumerate()
            .take(if reaproveitar { 0 } else { sombras_spot.len() })
        {
            passe_profundidade(
                &mut enc,
                "sombra spot",
                vista,
                &self.pipeline_sombra,
                &self.pipeline_sombra_instanciado,
                &self.grupo_cascata,
                &[((PRIMEIRA_ENTRADA_SPOT + i as u64) * PASSO_CASCATA) as u32],
                plano_spot.get(i).and_then(Option::as_ref),
            );
        }
        if c.opcoes.oclusao_ambiente && !reaproveitar {
            passe_profundidade(
                &mut enc,
                "profundidade ao",
                &v_prof,
                &self.pipeline_pre,
                &self.pipeline_pre_instanciado,
                &self.grupo_globais,
                &[],
                plano_camera.as_ref(),
            );
            passe_tela(&mut enc, "gtao", &v_ao_a, limpa, &self.pipeline_ao, &g_ao);
            passe_tela(
                &mut enc,
                "desfoque h",
                &v_ao_b,
                limpa,
                &self.pipeline_desfoque_h,
                &g_desfoque_h,
            );
            // O desfoque vertical termina no `ao_a`, que é o que o sombreamento lê.
            passe_tela(
                &mut enc,
                "desfoque v",
                &v_ao_a,
                limpa,
                &self.pipeline_desfoque_v,
                &g_desfoque_v,
            );
        }
        if let (Some(plano), Some(alv_ind)) = (plano_ind.as_ref(), ind.alvos.as_ref()) {
            // --- Luz indireta (câmera parada): ver `render::indireta_vista`.
            let vista_ind =
                |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
            // Uma etapa do reinício por quadro (P7): o quadro não passa de uma redesenho da cena.
            // O que as etapas anteriores deixaram (sombras, GTAO, profundidade, caches) segue valendo:
            // a câmera e as luzes não mudaram (a chave é a mesma).
            if plano.etapa == Some(EtapaDoReinicio::CacheA) {
                // Cache A: a fase A com o ambiente, antes do vidro.
                amostra(
                    &mut enc,
                    true,
                    !c.opcoes.oclusao_ambiente,
                    Some(&alv_ind.cache_a),
                );
                self.queue.submit(Some(enc.finish()));
            } else if plano.etapa == Some(EtapaDoReinicio::CacheB) {
                // Nada foi gravado em `enc` neste quadro (as sombras e o GTAO ficam do quadro da etapa A).
                self.queue.submit(Some(enc.finish()));
                // Cache B: sem os dois termos de ambiente.
                let mut gb = g0;
                gb.p7[1] = 1.0;
                self.queue
                    .write_buffer(&self.globais, 0, bytemuck::bytes_of(&gb));
                escrever_espelhos(&gb, (0.0, 0.0));
                let mut enc_b =
                    self.device
                        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                            label: Some("realista cache b"),
                        });
                amostra(&mut enc_b, true, false, Some(&alv_ind.cache_b));
                self.queue.submit(Some(enc_b.finish()));
            } else if plano.etapa == Some(EtapaDoReinicio::GBuffer) {
                self.queue.submit(Some(enc.finish()));
                // G-buffer: normal, rugosidade, albedo e metálico do que a fase A desenhou.
                self.queue
                    .write_buffer(&self.globais, 0, bytemuck::bytes_of(&g0));
                escrever_espelhos(&g0, (0.0, 0.0));
                let mut enc_g =
                    self.device
                        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                            label: Some("realista gbuffer"),
                        });
                if let Some(pipeline) = ind.pipeline_gbuffer.as_ref() {
                    let (v_ga, v_gb, v_gc) = (
                        vista_ind(&alv_ind.gb_a),
                        vista_ind(&alv_ind.gb_b),
                        vista_ind(&alv_ind.gb_c),
                    );
                    let alvo = |v| {
                        Some(wgpu::RenderPassColorAttachment {
                            view: v,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                                store: wgpu::StoreOp::Store,
                            },
                            depth_slice: None,
                        })
                    };
                    let mut p = enc_g.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("gbuffer"),
                        color_attachments: &[alvo(&v_ga), alvo(&v_gb), alvo(&v_gc)],
                        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                            view: &v_prof,
                            depth_ops: None,
                            stencil_ops: None,
                        }),
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    p.set_bind_group(0, &self.grupo_globais, &[]);
                    p.set_bind_group(1, &g_cena, &[]);
                    p.set_pipeline(pipeline);
                    desenhar_malha_de(&mut p, plano_camera.as_ref(), true, false);
                    if !instanciados_gpu.is_empty()
                        && let Some(pipeline_inst) = ind.pipeline_gbuffer_instanciado.as_ref()
                    {
                        p.set_pipeline(pipeline_inst);
                        desenhar_instanciados_de(&mut p, plano_camera.as_ref(), true, false);
                    }
                }
                self.queue.submit(Some(enc_g.finish()));
            } else {
                self.queue.submit(Some(enc.finish()));
            }
            // Soma as amostras deste quadro.
            self.somar_amostras_indiretas(ind, c, &g0, &v_prof, plano);
            // Compõe, desenha o vidro, a curva de tom e o passe final. Parado e sem amostra completa
            // nova (uma faixa que não fechou a amostra, ou o teto já atingido) a imagem composta é a
            // mesma do quadro anterior: reaproveita o HDR e o resultado do tom e só refaz o passe
            // final (que escreve no destino, onde o contorno da seleção e as anotações vão por cima).
            let mut enc_c = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("realista indireta"),
                });
            if plano.etapa == Some(EtapaDoReinicio::CacheA) || !ind.a_composicao_serve() {
                self.compor_indireta(ind, c, &mut enc_c, &v_hdr, &v_prof, g0.p0[0]);
                passe_vidro(&mut enc_c);
                passe_tela(
                    &mut enc_c,
                    "tom",
                    &v_acum,
                    limpa,
                    &self.pipeline_tom,
                    &g_tom,
                );
            }
            passe_tela(
                &mut enc_c,
                "final",
                &v_destino,
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                &self.pipeline_final,
                &g_final,
            );
            self.queue.submit(Some(enc_c.finish()));
            return;
        }
        if n_amostras == 1 {
            // Sem acúmulo o deslocamento é zero: a profundidade do GTAO serve ao sombreamento.
            amostra(&mut enc, true, !c.opcoes.oclusao_ambiente, None);
            passe_tela(
                &mut enc,
                "final",
                &v_destino,
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                &self.pipeline_final,
                &g_final,
            );
            self.queue.submit(Some(enc.finish()));
            return;
        }
        self.queue.submit(Some(enc.finish()));

        // --- Envios 2 a N + 1: uma amostra do acúmulo cada, com deslocamento subpixel.
        for k in 0..n_amostras {
            let d = deslocamento_subpixel(k, n_amostras);
            let g = self.globais(
                c,
                &q,
                &cascatas,
                sol,
                d,
                1.0 / n_amostras as f32,
                &info_luzes,
            );
            self.queue
                .write_buffer(&self.globais, 0, bytemuck::bytes_of(&g));
            escrever_espelhos(&g, d);
            let mut enc = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("realista amostra"),
                });
            amostra(&mut enc, k == 0, true, None);
            self.queue.submit(Some(enc.finish()));
        }
        // --- Envio final: FXAA/dither e gravação na textura de cor.
        self.queue
            .write_buffer(&self.globais, 0, bytemuck::bytes_of(&g0));
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("realista final"),
            });
        passe_tela(
            &mut enc,
            "final",
            &v_destino,
            wgpu::LoadOp::Clear(wgpu::Color::BLACK),
            &self.pipeline_final,
            &g_final,
        );
        self.queue.submit(Some(enc.finish()));
    }
}
