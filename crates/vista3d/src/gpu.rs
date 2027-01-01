//! O renderizador wgpu: desenha a cena numa textura e produz a imagem de id.
//!
//! Nunca abre janela nem usa `Surface`: quem chama passa o `Device` e a `Queue` (o Slint cria
//! os dele; os testes criam um dispositivo sem janela) e recebe uma [`wgpu::Texture`] pronta
//! para ser mostrada.
//!
//! # O que é desenhado em cada quadro
//!
//! 1. **Passe de id**: cada triângulo escreve o id do seu objeto numa textura `R32Uint`
//!    (com profundidade). É a base da seleção por clique e, depois, das máscaras do render
//!    por IA. Ler de volta: [`Renderizador::ler_id_em`] e [`Renderizador::ler_imagem_id`].
//! 2. **Passe de cor**: faces sombreadas (ou translúcidas, no raio X), arestas e linhas de
//!    anotação. Nos modos opacos a profundidade do passe de id é reaproveitada.
//! 3. **Silhueta** (só no modo Maquete): lê a imagem de id e desenha o traço grosso onde o
//!    grupo (móvel ou decoração) muda. Ver [`crate::maquete`].
//!    Depois, o **Véu** (só se há): triângulos translúcidos do que está fora do grupo aberto, antes das anotações.
//! 4. **Anotações**: linhas de medida e guias, sempre por cima.
//! 5. **Passe de contorno**: lê a imagem de id e desenha um contorno ao redor dos objetos
//!    selecionados (a cor do objeto não muda).
//!
//! # Precisão
//!
//! A cena fica em `f64`; os vértices sobem para a GPU como `f32` relativos a uma origem
//! perto do **alvo** da câmera ([`crate::montagem`]). Quando o alvo se afasta da origem mais
//! que `max(5 m, 0,5 · distância olho-alvo)`, a malha é refeita com origem nova.

use std::sync::Arc;

use bytemuck::{Pod, Zeroable, cast_slice};
use wgpu::util::DeviceExt as _;

use crate::blocos::{TETO_DO_BLOCO_BYTES, cortar_em_intervalos, vertices_de_linha_por_bloco};
use crate::camera::{CameraVista, camera_isometrica_para};
use crate::cena::{CenaVista, CenasImportadas};
use crate::corte::PlanoDeCorte;
use crate::desenho::{BaseDoGrupo, LayoutDeMalhas, PlanoDeDesenho, Planos, Volume};
use crate::limite_de_malha::{
    BYTES_POR_TRIANGULO, ExcessoDeMalha, TETO_TOTAL_TRIANGULOS, ajustar_ao_teto_de_triangulos,
};
use crate::maquete::{
    FATOR_DO_TRACO, FUNDO_MINIATURA, LIMITE_CONTRA_A_LUZ, LIMITE_ILUMINADA, LIMITE_POR_BAIXO,
    LUZ_MAQUETE, VarianteMaquete, grupos_da_cena,
};
use crate::matematica::{V3, normalizar, para_f32};
use crate::montagem::{
    DadosInstancia, Destaque3d, Linha3d, Vertice, VerticeLinha, montar_anotacoes,
    montar_arestas_da_malha, montar_arestas_diretas, montar_arestas_soltas_diretas,
    montar_destaques, origem_para, origem_precisa_mudar, para_cada_vertice_da_malha_no_intervalo,
    para_cada_vertice_direto_do_intervalo, para_cada_vertice_dos_niveis_do_intervalo,
};
use crate::realista::janela::{JanelaImagem, com_janela};
use crate::realista::materiais::{DadosVertice, para_cada_dados_dos_niveis_do_intervalo};
use crate::realista::render::{ContextoRealista, NiveisParaDesenho, RenderRealista};
use crate::realista::{Capacidades, MemoriaRealista, OpcoesRealista};
use crate::simplificacao::NiveisDaCena;

mod esmaecer;

/// Formato da textura de cor (a que o Slint mostra). `Unorm` e não `UnormSrgb`: o shader
/// grava os valores já codificados em sRGB, e o Slint mostra a textura sem converter (com
/// `UnormSrgb` a imagem aparecia escura demais na tela).
pub const FORMATO_COR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// A cor (RGB) do contorno de seleção do 3D (laranja). A elevação da edição do móvel usa a mesma,
/// para a chapa escolhida ter a mesma cor nos dois desenhos.
pub const COR_DO_CONTORNO_DE_SELECAO: [u8; 3] = [255, 138, 0];
/// Formato da imagem de id: um `u32` por pixel.
pub const FORMATO_ID: wgpu::TextureFormat = wgpu::TextureFormat::R32Uint;
/// Largura da textura de marcas (precisa ser igual ao 1024 do shader).
const LARGURA_MARCAS: u32 = 1024;
const FORMATO_PROFUNDIDADE: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Como a cena é desenhada.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ModoVista {
    /// Faces sombreadas.
    Sombreado,
    /// Faces sombreadas com as arestas por cima.
    #[default]
    SombreadoComArestas,
    /// Faces translúcidas e arestas visíveis através delas.
    RaioX,
    /// Só as arestas (com as faces ocultas desenhadas na cor do fundo).
    SoArestas,
    /// Maquete: cor lisa por face, tons em degraus por lado, traço da cor da face e silhueta
    /// (ver [`crate::maquete`]).
    Maquete { variante: VarianteMaquete },
    /// Realista: materiais físicos, sol com sombra, céu e luz de ambiente, oclusão de ambiente e
    /// curva de tom (ver [`crate::realista`]). As opções vêm de [`OpcoesDesenho::realista`].
    Realista,
}

impl ModoVista {
    fn codigo(self) -> u32 {
        match self {
            ModoVista::Sombreado => 0,
            ModoVista::SombreadoComArestas => 1,
            ModoVista::RaioX => 2,
            ModoVista::SoArestas => 3,
            ModoVista::Maquete { .. } => 4,
            ModoVista::Realista => 5,
        }
    }
}

/// Opções de um quadro.
#[derive(Clone, Copy, Debug)]
pub struct OpcoesDesenho<'a> {
    pub modo: ModoVista,
    /// Ids (da cena) dos objetos com contorno de seleção.
    pub selecionados: &'a [u32],
    /// Linhas de anotação (medidas, guias), sempre visíveis por cima da cena.
    pub anotacoes: &'a [Linha3d],
    /// Véu: triângulos translúcidos que esmaecem parte da cena (o que está fora do grupo aberto). Desenhados depois da
    /// silhueta e antes das anotações, com teste de profundidade. `None` ou lista vazia não desenha nada. O `Arc` diz se
    /// a lista é a mesma do quadro anterior: o buffer da GPU só se refaz quando ela ou a origem muda.
    pub veu: Option<&'a Arc<Vec<Destaque3d>>>,
    /// Triângulos de destaque (a escolha do modo de edição): por cima da cena, com teste de profundidade. Vazio não
    /// desenha nada: a imagem sai igual à de antes.
    pub destaques: &'a [Destaque3d],
    /// Cor do fundo (sRGB).
    pub fundo: [u8; 3],
    /// Opções do modo [`ModoVista::Realista`] (`None` = os padrões de [`OpcoesRealista`]). Os
    /// demais modos ignoram.
    pub realista: Option<&'a OpcoesRealista>,
}

impl Default for OpcoesDesenho<'_> {
    fn default() -> Self {
        OpcoesDesenho {
            modo: ModoVista::default(),
            selecionados: &[],
            anotacoes: &[],
            veu: None,
            destaques: &[],
            fundo: [236, 238, 242],
            realista: None,
        }
    }
}

/// A imagem de id lida de volta: `dados[y * largura + x]` é o id do objeto naquele pixel
/// (0 = nada).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImagemId {
    pub largura: u32,
    pub altura: u32,
    pub dados: Vec<u32>,
}

impl ImagemId {
    pub fn id_em(&self, x: u32, y: u32) -> u32 {
        if x < self.largura && y < self.altura {
            self.dados[(y * self.largura + x) as usize]
        } else {
            0
        }
    }
}

/// Imagem RGBA8 lida de volta (a textura de cor, em sRGB).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImagemCor {
    pub largura: u32,
    pub altura: u32,
    /// RGBA, linha por linha, de cima para baixo.
    pub dados: Vec<u8>,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globais {
    vp: [f32; 16],
    olho: [f32; 4],
    para_olho: [f32; 4],
    luz: [f32; 4],
    fundo: [f32; 4],
    cor_contorno: [f32; 4],
    modo: [u32; 4],
    maquete: [f32; 4],
    limites: [f32; 4],
    luz_maquete: [f32; 4],
    tons: [f32; 4],
    cor_face: [f32; 4],
    cor_traco: [f32; 4],
    cor_silhueta: [f32; 4],
    // Plano de corte (ver `corte.rs`): xyz normal do lado que fica; w distância à origem.
    corte: [f32; 4],
    // rgb: cor sólida da tampa; w = 1 liga o corte, 0 desliga.
    corte_tampa: [f32; 4],
    // Ids (até 16) dos objetos esmaecidos que recuam; zero no resto (ver `shader.wgsl`).
    recuados: [[u32; 4]; 4],
}

/// Cor sólida (sRGB) da tampa do corte: a face de trás que aparece pelo plano.
pub const COR_DA_TAMPA: [u8; 3] = [214, 206, 190];

struct Alvos {
    largura: u32,
    altura: u32,
    cor: wgpu::Texture,
    id: wgpu::Texture,
    profundidade: wgpu::Texture,
}

/// Memória de GPU (em bytes) alocada pelo [`Renderizador`] para a geometria da cena atual.
///
/// Compara o consumo real (com instanciamento GPU das decorações repetidas) com o que a mesma
/// geometria ocuparia em vértices sem instanciamento. A BVH da luz indireta fica fora desta conta
/// (continua usando triângulos copiados no módulo `realista::indireta`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoriaGeometriaGpu {
    /// Bytes nos buffers de vértices da malha direta (chapas, ferragens e decorações únicas).
    pub vertices_diretos: u64,
    /// Bytes nos buffers de vértices das malhas-base compartilhadas (1 cópia por grupo).
    pub vertices_instanciados: u64,
    /// Bytes nos buffers de instâncias (`DadosInstancia`, 88 B por cópia).
    pub buffer_instancias: u64,
    /// Bytes nos buffers de arestas (diretas + malhas-base instanciadas).
    pub arestas: u64,
    /// Bytes nos buffers de níveis simplificados (só existem durante a navegação do Realista).
    pub niveis: u64,
    /// Total de triângulos desenhados na cena (diretos + `N × triângulos` das decorações
    /// instanciadas — a mesma contagem do teto de 8 milhões).
    pub triangulos_desenhados: u64,
    /// Quantidade de grupos de decorações instanciadas ativos na GPU.
    pub grupos_instanciados: usize,
    /// Total de cópias desenhadas via instanciamento GPU.
    pub total_instancias: usize,
    /// Bytes que os vértices de triângulos ocupariam sem instanciamento
    /// (`triangulos_desenhados × BYTES_POR_TRIANGULO`).
    pub bytes_vertices_sem_instanciamento: u64,
}

impl MemoriaGeometriaGpu {
    /// Total de bytes alocados na GPU para os buffers de vértices (diretos + bases + instâncias).
    pub fn bytes_vertices_com_instanciamento(&self) -> u64 {
        self.vertices_diretos + self.vertices_instanciados + self.buffer_instancias
    }

    /// Total de bytes alocados na GPU para toda a geometria do `Renderizador` (vértices,
    /// instâncias, arestas e níveis).
    pub fn total_bytes(&self) -> u64 {
        self.bytes_vertices_com_instanciamento() + self.arestas + self.niveis
    }
}

struct Geometria {
    /// A malha completa direta, bloco a bloco (ver [`crate::blocos`]); vazia se não há diretos.
    blocos: Vec<BlocoNaGpu>,
    /// Grupos de decorações repetidas na GPU (1 malha-base + buffer de N instâncias por grupo).
    instanciados: Vec<GrupoInstanciadoNaGpu>,
    /// As arestas diretas, em pedaços de no máximo um bloco (cada um com a sua contagem de vértices).
    arestas: Vec<(wgpu::Buffer, u32)>,
    /// As arestas soltas do modelo livre (sem face): desenhadas também no Sombreado (B8). Repetem as de `arestas`.
    arestas_soltas: Vec<(wgpu::Buffer, u32)>,
    /// Os níveis simplificados dos objetos pesados (só o Realista na navegação os desenha).
    niveis: Option<NiveisNaGpu>,
}

impl Geometria {
    /// A geometria direta que o Realista recebe: `Some` se há bloco direto ou grupo instanciado (o
    /// sol e os espelhos dependem dela mesmo quando só há cópias), `None` se a cena não tem nada.
    fn geometria_do_realista(&self) -> Option<&[BlocoNaGpu]> {
        (!self.blocos.is_empty() || !self.instanciados.is_empty()).then_some(self.blocos.as_slice())
    }
}

/// Um bloco da malha completa na GPU: o buffer de vértices (32 bytes por vértice, sem índice) e
/// quantos vértices ele tem. Os dados por vértice do Realista e as listas de índices dele estão em
/// [`crate::realista::render`], no mesmo índice do bloco.
pub struct BlocoNaGpu {
    pub(crate) vertices: wgpu::Buffer,
    pub(crate) n: u32,
}

/// Um grupo de decorações instanciadas na GPU: a malha-base local (em blocos) + arestas locais +
/// o buffer de instâncias (`DadosInstancia`, 88 bytes por cópia).
pub struct GrupoInstanciadoNaGpu {
    pub(crate) blocos: Vec<BlocoNaGpu>,
    pub(crate) arestas: Vec<(wgpu::Buffer, u32)>,
    pub(crate) instancias: wgpu::Buffer,
    pub(crate) n_instancias: u32,
    pub(crate) triangulos_da_base: u64,
}

/// Um bloco dos níveis simplificados: os vértices (32 bytes) e os dados por vértice do Realista.
pub struct BlocoDeNivelNaGpu {
    pub(crate) vertices: wgpu::Buffer,
    pub(crate) dados: wgpu::Buffer,
    pub(crate) n: u32,
}

/// Os níveis simplificados de todos os blocos (ver [`crate::blocos`]). Criados no primeiro quadro do
/// Realista na navegação e soltos ao sair dele.
pub(crate) struct NiveisNaGpu {
    pub(crate) blocos: Vec<BlocoDeNivelNaGpu>,
}

fn criar_buffer_de_vertices(device: &wgpu::Device, nome: &str, dados: &[u8]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(nome),
        contents: dados,
        usage: wgpu::BufferUsages::VERTEX,
    })
}

/// Itens de um pedaço na escrita de um buffer mapeado (ver [`criar_buffer_de_faixa`]).
const ITENS_POR_PEDACO: usize = 4096;

/// Cria um buffer de `n` elementos e o enche com o que `produzir` emite, **direto no buffer mapeado**
/// e em pedaços de [`ITENS_POR_PEDACO`]: a faixa de um bloco nunca fica inteira na RAM (o pico é um
/// pedaço, não o bloco). Um bloco da malha, dos níveis ou dos dados do Realista é montado assim (ver
/// [`crate::blocos`]). O mapeamento do wgpu 30 só escreve (`WriteOnly`), por isso o pedaço é copiado.
pub(crate) fn criar_buffer_de_faixa<T: bytemuck::Pod>(
    device: &wgpu::Device,
    nome: &str,
    n: usize,
    produzir: impl FnOnce(&mut dyn FnMut(T)),
) -> wgpu::Buffer {
    let bytes_do_buffer = (n * size_of::<T>()) as u64;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(nome),
        size: bytes_do_buffer,
        usage: wgpu::BufferUsages::VERTEX,
        mapped_at_creation: true,
    });
    {
        let mut mapeado = buffer
            .slice(..)
            .get_mapped_range_mut()
            .expect("o buffer recém-criado está mapeado");
        let mut pedaco: Vec<T> = Vec::with_capacity(ITENS_POR_PEDACO);
        let mut posicao = 0usize;
        produzir(&mut |x: T| {
            pedaco.push(x);
            if pedaco.len() == ITENS_POR_PEDACO {
                escrever_pedaco(&mut mapeado, &mut posicao, &mut pedaco);
            }
        });
        escrever_pedaco(&mut mapeado, &mut posicao, &mut pedaco);
        debug_assert_eq!(
            posicao as u64, bytes_do_buffer,
            "faixa com o número previsto"
        );
    }
    buffer.unmap();
    buffer
}

/// Copia o pedaço para a posição (em bytes) do buffer mapeado e o esvazia.
fn escrever_pedaco<T: bytemuck::Pod>(
    mapeado: &mut wgpu::BufferViewMut,
    posicao: &mut usize,
    pedaco: &mut Vec<T>,
) {
    if pedaco.is_empty() {
        return;
    }
    let bytes: &[u8] = bytemuck::cast_slice(pedaco);
    mapeado
        .slice(*posicao..*posicao + bytes.len())
        .copy_from_slice(bytes);
    *posicao += bytes.len();
    pedaco.clear();
}

/// O véu já na GPU: o buffer da lista `lista`, relativo à `origem` em que foi montado. Guardar o `Arc` impede que o
/// endereço seja reaproveitado por outra lista.
struct VeuNaGpu {
    lista: Arc<Vec<Destaque3d>>,
    origem: V3,
    buffer: wgpu::Buffer,
    vertices: u32,
}

/// Desenha a cena. Ver o [módulo](self).
pub struct Renderizador {
    device: wgpu::Device,
    queue: wgpu::Queue,
    globais: wgpu::Buffer,
    grupo_globais: wgpu::BindGroup,
    layout_contorno: wgpu::BindGroupLayout,
    pipeline_id: wgpu::RenderPipeline,
    pipeline_id_instanciado: wgpu::RenderPipeline,
    pipeline_faces: wgpu::RenderPipeline,
    pipeline_faces_instanciadas: wgpu::RenderPipeline,
    pipeline_faces_translucidas: wgpu::RenderPipeline,
    pipeline_faces_translucidas_instanciadas: wgpu::RenderPipeline,
    pipeline_linhas: wgpu::RenderPipeline,
    pipeline_linhas_instanciadas: wgpu::RenderPipeline,
    pipeline_linhas_sobrepostas: wgpu::RenderPipeline,
    /// Triângulos de destaque (lista de triângulos, alfa, profundidade do modelo sem escrever nela).
    pipeline_destaques: wgpu::RenderPipeline,
    pipeline_linhas_sobrepostas_instanciadas: wgpu::RenderPipeline,
    pipeline_contorno: wgpu::RenderPipeline,
    pipeline_silhueta: wgpu::RenderPipeline,
    /// Ids dos esmaecidos tratados (até 16, com malha; ver `esmaecer::tratados`): bit 31 das marcas e recuo.
    esmaecidos: Vec<u32>,
    /// Até 16 desses ids, para o uniforme de recuo (ver `esmaecer::ids_recuados`).
    recuados: [[u32; 4]; 4],
    marcas: wgpu::Texture,
    marcas_linhas: u32,
    /// Grupo de cada objeto (índice = id), para a silhueta do modo Maquete.
    grupos: Vec<u32>,
    geometria: Geometria,
    /// Teto, em bytes, de cada buffer de bloco (o menor entre ele e `max_buffer_size` vale; ver
    /// [`crate::blocos`]).
    teto_do_bloco: u64,
    /// Teto total de triângulos desenhados de uma vez (ver [`crate::limite_de_malha`]); o padrão é
    /// [`TETO_TOTAL_TRIANGULOS`]. Passando dele, saem peças de decorações e decorações inteiras (ver
    /// [`definir_cena`](Self::definir_cena)). Só muda nos testes, pelo gancho de `cfg(feature = "exemplos")`.
    teto_total: u64,
    cena: Option<Arc<CenaVista>>,
    /// Os níveis de detalhe das decorações pesadas como foram dados (a cena pode ter mudado) e,
    /// em `niveis`, só os que ainda valem para a cena atual.
    niveis_dados: Option<Arc<NiveisDaCena>>,
    niveis: Option<Arc<NiveisDaCena>>,
    /// Onde cada objeto está nos buffers (e os níveis dele).
    layout: Arc<LayoutDeMalhas>,
    /// A cena passou do teto total de triângulos: o que ficou de fora do desenho, decorações inteiras e
    /// peças de decorações (ver [`crate::limite_de_malha`]).
    excesso: Option<ExcessoDeMalha>,
    /// Quantas vezes a malha completa subiu para a GPU (a medida do trabalho de `definir_cena`).
    envios_da_malha: u32,
    /// Uma exportação está em curso: usa sempre a malha completa.
    exportando: bool,
    /// O que a placa sabe fazer (formatos renderizáveis, adaptador).
    capacidades: Capacidades,
    origem: V3,
    alvos: Option<Alvos>,
    /// O véu já na GPU (ver `atualizar_veu`).
    veu_na_gpu: Option<VeuNaGpu>,
    /// O modo Realista: criado na primeira vez que ele é usado (os outros modos não pagam nada).
    realista: Option<RenderRealista>,
    /// A câmera está parada (a luz indireta do Realista só acumula assim).
    camera_parada: bool,
    /// Plano de corte da vista (ver [`definir_corte`](Self::definir_corte)).
    corte: Option<PlanoDeCorte>,
    /// Usa a consulta de tempo da GPU na luz indireta, se o dispositivo a tem (a bancada e os
    /// testes desligam para simular uma placa sem `TIMESTAMP_QUERY`).
    #[cfg(feature = "exemplos")]
    timestamp_da_indireta: bool,
    /// Tempo da mistura da luz indireta com a fase A fixado (só os testes).
    #[cfg(feature = "exemplos")]
    tempo_da_mistura_fixo: Option<f64>,
    /// Só os testes: atraso artificial da thread de compilação dos pipelines da luz indireta.
    #[cfg(feature = "exemplos")]
    atraso_da_compilacao_da_indireta_ms: u64,
    #[cfg(feature = "exemplos")]
    atraso_do_envio_da_bvh_ms: u64,
    /// Só os testes: faixas por passada forçadas na luz indireta.
    #[cfg(feature = "exemplos")]
    faixas_forcadas_da_indireta: Option<u32>,
    /// Só os testes: tempo de parede e callback fixos (ms) na política do lote da luz indireta.
    #[cfg(feature = "exemplos")]
    medidas_fixas_da_indireta_ms: Option<(f64, f64)>,
    /// Só os testes: a thread do envio da BVH dá pânico.
    #[cfg(feature = "exemplos")]
    panico_no_envio_da_bvh: bool,
    /// A janela do último quadro desenhado (`None` = o quadro era a imagem inteira).
    ultima_janela: Option<JanelaImagem>,
    /// Recorta pela câmera nos modos comuns (os testes desligam com `definir_recorte_da_vista`; no
    /// Realista vale a opção dele).
    recorte_nos_modos_comuns: bool,
    /// O que o plano da câmera do último quadro desenhou (`None` sem recorte).
    estatisticas_da_vista: Option<crate::desenho::EstatisticasDeDesenho>,
}

fn atributos_vertice() -> [wgpu::VertexAttribute; 4] {
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Unorm8x4, 3 => Uint32]
}

fn atributos_linha() -> [wgpu::VertexAttribute; 3] {
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Unorm8x4, 2 => Unorm8x4]
}

/// Atributos completos de [`DadosInstancia`] (modelo 3×4 + normal 3×3 + id), nas locations 6..12.
pub(crate) fn atributos_instancia() -> [wgpu::VertexAttribute; 7] {
    [
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: 0,
            shader_location: 6,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: 16,
            shader_location: 7,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: 32,
            shader_location: 8,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x3,
            offset: 48,
            shader_location: 9,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x3,
            offset: 60,
            shader_location: 10,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x3,
            offset: 72,
            shader_location: 11,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Uint32,
            offset: 84,
            shader_location: 12,
        },
    ]
}

/// Atributos de [`DadosInstancia`] sem o `id` (modelo 3×4 + normal 3×3), locations 6..11.
pub(crate) fn atributos_instancia_sem_id() -> [wgpu::VertexAttribute; 6] {
    let t = atributos_instancia();
    [t[0], t[1], t[2], t[3], t[4], t[5]]
}

/// Atributos de posição de [`DadosInstancia`] (modelo 3×4), locations 6..8.
pub(crate) fn atributos_instancia_pos() -> [wgpu::VertexAttribute; 3] {
    let t = atributos_instancia();
    [t[0], t[1], t[2]]
}

impl Renderizador {
    /// Cria o renderizador sobre um dispositivo já existente.
    pub fn novo(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        Self::novo_com_capacidades(device, queue, Capacidades::do_dispositivo(device))
    }

    /// Como [`novo`](Self::novo), com o que a placa sabe fazer já consultado (use
    /// [`Capacidades::do_adaptador`] quando o programa tem o adaptador: é a consulta exata, e a
    /// única que vale no navegador).
    pub fn novo_com_capacidades(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        capacidades: Capacidades,
    ) -> Self {
        let device = device.clone();
        let queue = queue.clone();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vista3d"),
            source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(include_str!(
                "shader.wgsl"
            ))),
        });

        let layout_globais = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globais"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let layout_contorno = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("contorno"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let layout_basico = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("basico"),
            bind_group_layouts: &[Some(&layout_globais)],
            immediate_size: 0,
        });
        let layout_com_contorno = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("com contorno"),
            bind_group_layouts: &[Some(&layout_globais), Some(&layout_contorno)],
            immediate_size: 0,
        });

        let globais = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globais"),
            size: std::mem::size_of::<Globais>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let grupo_globais = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globais"),
            layout: &layout_globais,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globais.as_entire_binding(),
            }],
        });

        let atrib_v = atributos_vertice();
        let atrib_l = atributos_linha();
        let atrib_i = atributos_instancia();
        let buffer_v = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertice>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &atrib_v,
        };
        let buffer_l = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<VerticeLinha>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &atrib_l,
        };
        let buffer_i = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<DadosInstancia>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &atrib_i,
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
        let alfa = Some(wgpu::BlendState::ALPHA_BLENDING);

        let criar_pipeline_id = |nome: &'static str, entrada: &'static str, instanciado: bool| {
            let buffers_direto = [Some(buffer_v.clone())];
            let buffers_inst = [Some(buffer_v.clone()), Some(buffer_i.clone())];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(nome),
                layout: Some(&layout_basico),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(entrada),
                    buffers: if instanciado {
                        &buffers_inst
                    } else {
                        &buffers_direto
                    },
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_id"),
                    compilation_options: Default::default(),
                    targets: &[Some(FORMATO_ID.into())],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: profundidade(true, wgpu::CompareFunction::Less),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline_id = criar_pipeline_id("id", "vs_malha", false);
        let pipeline_id_instanciado =
            criar_pipeline_id("id instanciado", "vs_malha_instanciada", true);

        let faces = |nome: &'static str,
                     entrada: &'static str,
                     instanciado: bool,
                     compara: wgpu::CompareFunction,
                     mistura: Option<wgpu::BlendState>| {
            let buffers_direto = [Some(buffer_v.clone())];
            let buffers_inst = [Some(buffer_v.clone()), Some(buffer_i.clone())];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(nome),
                layout: Some(&layout_basico),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(entrada),
                    buffers: if instanciado {
                        &buffers_inst
                    } else {
                        &buffers_direto
                    },
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_cor"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: FORMATO_COR,
                        blend: mistura,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                // Passe de cor: profundidade só para leitura.
                depth_stencil: profundidade(false, compara),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline_faces = faces(
            "faces",
            "vs_malha",
            false,
            wgpu::CompareFunction::LessEqual,
            None,
        );
        let pipeline_faces_instanciadas = faces(
            "faces instanciadas",
            "vs_malha_instanciada",
            true,
            wgpu::CompareFunction::LessEqual,
            None,
        );
        let pipeline_faces_translucidas = faces(
            "faces translucidas",
            "vs_malha",
            false,
            wgpu::CompareFunction::Always,
            alfa,
        );
        let pipeline_faces_translucidas_instanciadas = faces(
            "faces translucidas instanciadas",
            "vs_malha_instanciada",
            true,
            wgpu::CompareFunction::Always,
            alfa,
        );

        let linhas = |nome: &'static str,
                      entrada: &'static str,
                      instanciado: bool,
                      compara: wgpu::CompareFunction| {
            let buffers_direto = [Some(buffer_l.clone())];
            let buffers_inst = [Some(buffer_l.clone()), Some(buffer_i.clone())];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(nome),
                layout: Some(&layout_com_contorno),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(entrada),
                    buffers: if instanciado {
                        &buffers_inst
                    } else {
                        &buffers_direto
                    },
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_linha"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: FORMATO_COR,
                        blend: alfa,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::LineList,
                    ..Default::default()
                },
                depth_stencil: profundidade(false, compara),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline_linhas = linhas(
            "linhas",
            "vs_linha",
            false,
            wgpu::CompareFunction::LessEqual,
        );
        let pipeline_linhas_instanciadas = linhas(
            "linhas instanciadas",
            "vs_linha_instanciada",
            true,
            wgpu::CompareFunction::LessEqual,
        );
        let pipeline_linhas_sobrepostas = linhas(
            "linhas sobrepostas",
            "vs_linha",
            false,
            wgpu::CompareFunction::Always,
        );
        let pipeline_linhas_sobrepostas_instanciadas = linhas(
            "linhas sobrepostas instanciadas",
            "vs_linha_instanciada",
            true,
            wgpu::CompareFunction::Always,
        );

        // Destaques: os mesmos pontos de entrada das linhas, em lista de triângulos, com a profundidade da cena.
        let pipeline_destaques = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("destaques"),
            layout: Some(&layout_com_contorno),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_linha"),
                buffers: &[Some(buffer_l.clone())],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_linha"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FORMATO_COR,
                    blend: alfa,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: profundidade(false, wgpu::CompareFunction::LessEqual),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let pipeline_contorno = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("contorno"),
            layout: Some(&layout_com_contorno),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_tela"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_contorno"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FORMATO_COR,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let pipeline_silhueta = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("silhueta"),
            layout: Some(&layout_com_contorno),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_tela"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_silhueta"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FORMATO_COR,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let marcas = Self::criar_marcas(&device, 1);

        Renderizador {
            device,
            queue,
            globais,
            grupo_globais,
            layout_contorno,
            pipeline_id,
            pipeline_id_instanciado,
            pipeline_faces,
            pipeline_faces_instanciadas,
            pipeline_faces_translucidas,
            pipeline_faces_translucidas_instanciadas,
            pipeline_linhas,
            pipeline_linhas_instanciadas,
            pipeline_linhas_sobrepostas,
            pipeline_linhas_sobrepostas_instanciadas,
            pipeline_destaques,
            pipeline_contorno,
            pipeline_silhueta,
            esmaecidos: Vec::new(),
            recuados: [[0; 4]; 4],
            marcas,
            marcas_linhas: 1,
            grupos: vec![0],
            geometria: Geometria {
                blocos: Vec::new(),
                instanciados: Vec::new(),
                arestas: Vec::new(),
                arestas_soltas: Vec::new(),
                niveis: None,
            },
            teto_do_bloco: TETO_DO_BLOCO_BYTES,
            teto_total: TETO_TOTAL_TRIANGULOS,
            cena: None,
            niveis_dados: None,
            niveis: None,
            layout: Arc::new(LayoutDeMalhas::default()),
            excesso: None,
            envios_da_malha: 0,
            exportando: false,
            capacidades,
            origem: [0.0; 3],
            alvos: None,
            veu_na_gpu: None,
            realista: None,
            camera_parada: false,
            corte: None,
            #[cfg(feature = "exemplos")]
            timestamp_da_indireta: true,
            #[cfg(feature = "exemplos")]
            tempo_da_mistura_fixo: None,
            #[cfg(feature = "exemplos")]
            atraso_da_compilacao_da_indireta_ms: 0,
            #[cfg(feature = "exemplos")]
            atraso_do_envio_da_bvh_ms: 0,
            #[cfg(feature = "exemplos")]
            faixas_forcadas_da_indireta: None,
            #[cfg(feature = "exemplos")]
            medidas_fixas_da_indireta_ms: None,
            #[cfg(feature = "exemplos")]
            panico_no_envio_da_bvh: false,
            ultima_janela: None,
            recorte_nos_modos_comuns: true,
            estatisticas_da_vista: None,
        }
    }

    /// Textura de marcas: `LARGURA_MARCAS` texels por linha, `linhas` linhas.
    fn criar_marcas(device: &wgpu::Device, linhas: u32) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("marcas"),
            size: wgpu::Extent3d {
                width: LARGURA_MARCAS,
                height: linhas,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMATO_ID,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    }

    /// Troca a cena desenhada. A malha sobe para a GPU relativa a `origem` (use o **alvo** da
    /// câmera, [`crate::montagem::origem_para`]); o renderizador a refaz sozinho se o alvo se afastar demais.
    ///
    /// A malha vai em blocos de GPU, cada um dentro do `max_buffer_size` da placa (ver
    /// [`crate::blocos`]): uma cena grande não derruba o programa. Só passando do teto total de
    /// triângulos ([`crate::limite_de_malha::TETO_TOTAL_TRIANGULOS`]) sai do desenho da mais pesada para a mais
    /// leve, até caber: as peças de uma decoração importada e as decorações que não se dividem disputam juntas
    /// (chapas só em último caso). Uma peça grande pode sair por um excesso pequeno.
    /// [`malha_acima_do_limite`](Self::malha_acima_do_limite) diz o que ficou de fora. A exportação de imagem recusa uma cena assim (o render
    /// tem de ser fiel ao modelo).
    pub fn definir_cena(&mut self, cena: Arc<CenaVista>, origem: V3) {
        let (cena, excesso) = ajustar_ao_teto_de_triangulos(cena, self.teto_total);
        self.excesso = excesso;
        self.grupos = grupos_da_cena(&cena);
        self.esmaecidos = esmaecer::tratados(&cena);
        self.recuados = esmaecer::ids_recuados(&self.esmaecidos);
        // Os níveis de antes só valem para os objetos que não mudaram.
        self.niveis = self
            .niveis_dados
            .as_ref()
            .map(|n| Arc::new(n.validar(&cena)));
        self.cena = Some(cena);
        self.refazer_layout();
        if let (Some(r), Some(c)) = (self.realista.as_mut(), self.cena.as_ref()) {
            r.definir_cena(Arc::clone(c), &self.layout);
        }
        self.reenviar(origem);
    }

    /// Muda o teto total de triângulos desenhados (o padrão é [`TETO_TOTAL_TRIANGULOS`]). Vale a
    /// partir da próxima [`definir_cena`](Self::definir_cena): o teste põe o teto antes da cena e
    /// confere o aviso, a exportação e a cena do app com uma cena pequena (ver `tests/pr4_gpu.rs`).
    /// Gancho só de teste: existe com a feature `exemplos` (a dos testes e da bancada), não no app.
    #[cfg(feature = "exemplos")]
    pub fn definir_teto_total_de_triangulos(&mut self, triangulos: u64) {
        self.teto_total = triangulos.max(1);
    }

    /// Muda o teto de cada buffer de bloco (em bytes; vale o menor entre ele e `max_buffer_size`) e
    /// refaz os blocos da cena atual. Os testes usam um teto pequeno para forçar cenas pequenas em
    /// vários blocos; a bancada e o programa não mexem nele. Gancho só de teste (feature
    /// `exemplos`), como [`definir_teto_total_de_triangulos`](Self::definir_teto_total_de_triangulos).
    #[cfg(feature = "exemplos")]
    pub fn definir_teto_do_bloco(&mut self, bytes: u64) {
        self.teto_do_bloco = bytes.max(1);
        if self.cena.is_some() {
            self.refazer_layout();
            if let (Some(r), Some(c)) = (self.realista.as_mut(), self.cena.as_ref()) {
                r.definir_cena(Arc::clone(c), &self.layout);
            }
            self.reenviar(self.origem);
        }
    }

    /// Define os níveis de detalhe das decorações pesadas (ver [`crate::simplificacao`]; gerados
    /// uma vez, fora da thread da interface, e compartilhados). Só a navegação do Realista os
    /// desenha; a imagem final, a exportação, a seleção e a medida usam sempre a malha completa.
    /// Níveis de objetos que a cena atual não tem (ou que mudaram) são ignorados.
    pub fn definir_niveis(&mut self, niveis: Arc<NiveisDaCena>) {
        let validos = self
            .cena
            .as_ref()
            .map_or_else(NiveisDaCena::default, |c| niveis.validar(c));
        self.niveis_dados = Some(niveis);
        self.niveis = Some(Arc::new(validos));
        self.refazer_layout();
        // Só os níveis mudam: o buffer da malha completa (centenas de MiB) não é refeito. O dos
        // níveis sai no próximo quadro do Realista na navegação (e só nele).
        self.geometria.niveis = None;
    }

    /// A cena como o renderizador a desenha: a cena dada a `definir_cena` sem os objetos deixados
    /// de fora pelo teto total de triângulos (malha vazia) e sem as peças que saíram (ver
    /// [`crate::limite_de_malha`]). Os níveis de
    /// detalhe devem ser gerados a partir dela, não da cena inteira. `None` antes da primeira cena.
    pub fn cena_desenhada(&self) -> Option<Arc<CenaVista>> {
        self.cena.clone()
    }

    /// A cena passou do teto total de triângulos ([`crate::limite_de_malha::TETO_TOTAL_TRIANGULOS`]):
    /// o que ficou de fora do desenho, objetos inteiros e peças de decorações (ver
    /// [`ExcessoDeMalha`]). `None` = a cena inteira é desenhada. O app deve avisar a pessoa (o `Display`
    /// do aviso já é a mensagem).
    pub fn malha_acima_do_limite(&self) -> Option<&ExcessoDeMalha> {
        self.excesso.as_ref()
    }

    /// O que a passada da câmera do último quadro Realista desenhou: objetos, recortados pela
    /// visão, em nível simplificado e triângulos. `None` antes do primeiro quadro Realista.
    pub fn estatisticas_realista(&self) -> Option<crate::desenho::EstatisticasDeDesenho> {
        self.realista
            .as_ref()
            .and_then(RenderRealista::estatisticas)
    }

    /// O que o plano da câmera do último quadro desenhou (objetos, recortados, triângulos e
    /// chamadas), em qualquer modo. As chamadas contam só o passe principal: id e cor dos modos comuns
    /// desenham o plano completo, sem a lista de vidro (por isso `estatisticas(false)`). `None` antes
    /// do primeiro quadro e quando o quadro não recortou pela câmera. Ao contrário de [`estatisticas_realista`](Self::estatisticas_realista), vale
    /// também fora do Realista.
    pub fn estatisticas_da_vista(&self) -> Option<crate::desenho::EstatisticasDeDesenho> {
        self.estatisticas_da_vista
    }

    /// Só os testes: liga ou desliga o recorte pela câmera nos modos comuns (no Realista vale a opção
    /// dele, `recorte_pela_visao`).
    #[doc(hidden)]
    pub fn definir_recorte_da_vista(&mut self, ligado: bool) {
        self.recorte_nos_modos_comuns = ligado;
    }

    /// Desenha os blocos da malha completa no passe (o pipeline já está escolhido). Com plano, só as
    /// faixas dele; sem plano, tudo. Usado pela imagem de id e pela cor dos modos comuns.
    fn desenhar_blocos(&self, p: &mut wgpu::RenderPass<'_>, plano: Option<&PlanoDeDesenho>) {
        match plano {
            Some(plano) => {
                // Um bloco só é religado quando muda (o último ligado fica no passe).
                let mut ligado = None;
                for f in &plano.completo {
                    let b = &self.geometria.blocos[f.bloco as usize];
                    if ligado != Some(f.bloco) {
                        p.set_vertex_buffer(0, b.vertices.slice(..));
                        ligado = Some(f.bloco);
                    }
                    p.draw(f.intervalo.clone(), 0..1);
                }
            }
            None => {
                for b in &self.geometria.blocos {
                    p.set_vertex_buffer(0, b.vertices.slice(..));
                    p.draw(0..b.n, 0..1);
                }
            }
        }
    }

    /// Desenha as cópias dos grupos instanciados no passe (o pipeline já está escolhido). Com plano,
    /// só as faixas dele, na ordem em que vêm no plano (no Raio X a ordem muda a cor); uma sequência
    /// seguida do mesmo grupo sai bloco por fora e faixa por dentro. Sem plano, todas. Usado pela
    /// imagem de id e pela cor dos modos comuns.
    fn desenhar_grupos(&self, p: &mut wgpu::RenderPass<'_>, plano: Option<&PlanoDeDesenho>) {
        match plano {
            Some(plano) => {
                for deste in plano.instancias.chunk_by(|a, b| a.grupo == b.grupo) {
                    let g = &self.geometria.instanciados[deste[0].grupo as usize];
                    p.set_vertex_buffer(1, g.instancias.slice(..));
                    for b in &g.blocos {
                        p.set_vertex_buffer(0, b.vertices.slice(..));
                        for f in deste {
                            p.draw(0..b.n, f.instancias.clone());
                        }
                    }
                }
            }
            None => {
                for g in &self.geometria.instanciados {
                    p.set_vertex_buffer(1, g.instancias.slice(..));
                    for b in &g.blocos {
                        p.set_vertex_buffer(0, b.vertices.slice(..));
                        p.draw(0..b.n, 0..g.n_instancias);
                    }
                }
            }
        }
    }

    /// Desenha as arestas dos grupos instanciados (o pipeline já está escolhido). As faixas são as
    /// mesmas de [`desenhar_grupos`](Self::desenhar_grupos); as arestas diretas não passam por aqui.
    fn desenhar_arestas_dos_grupos(
        &self,
        p: &mut wgpu::RenderPass<'_>,
        plano: Option<&PlanoDeDesenho>,
    ) {
        match plano {
            Some(plano) => {
                for deste in plano.instancias.chunk_by(|a, b| a.grupo == b.grupo) {
                    let g = &self.geometria.instanciados[deste[0].grupo as usize];
                    if g.arestas.is_empty() {
                        continue;
                    }
                    p.set_vertex_buffer(1, g.instancias.slice(..));
                    for (buf, n) in &g.arestas {
                        p.set_vertex_buffer(0, buf.slice(..));
                        for f in deste {
                            p.draw(0..*n, f.instancias.clone());
                        }
                    }
                }
            }
            None => {
                for g in &self.geometria.instanciados {
                    if g.arestas.is_empty() {
                        continue;
                    }
                    p.set_vertex_buffer(1, g.instancias.slice(..));
                    for (buf, n) in &g.arestas {
                        p.set_vertex_buffer(0, buf.slice(..));
                        p.draw(0..*n, 0..g.n_instancias);
                    }
                }
            }
        }
    }

    /// Os formatos dos alvos de cor HDR e de oclusão que o Realista está usando (`None` se o modo
    /// nunca foi usado): 16 bits de ponto flutuante, ou 8 bits no modo de compatibilidade sem
    /// ponto flutuante renderizável.
    pub fn formatos_dos_alvos_realista(
        &self,
    ) -> Option<(wgpu::TextureFormat, wgpu::TextureFormat)> {
        self.realista
            .as_ref()
            .map(RenderRealista::formatos_dos_alvos)
    }

    /// As opções que o quadro realmente usa nesta placa (o modo de compatibilidade aplicado; ver
    /// [`crate::realista::compat::opcoes_efetivas`]). A margem dos blocos e a estimativa de memória
    /// da exportação partem destas.
    pub fn opcoes_efetivas(&self, opcoes: &OpcoesRealista) -> OpcoesRealista {
        crate::realista::compat::opcoes_efetivas(opcoes, &self.capacidades)
    }

    /// O que a placa sabe fazer (ver [`Capacidades`]).
    pub fn capacidades(&self) -> &Capacidades {
        &self.capacidades
    }

    /// Marca que uma exportação está em curso: o Realista usa só a malha completa.
    pub(crate) fn definir_exportando(&mut self, exportando: bool) {
        self.exportando = exportando;
    }

    /// Quantos objetos têm níveis de detalhe na cena atual.
    pub fn objetos_com_niveis(&self) -> usize {
        self.layout
            .objetos
            .iter()
            .filter(|o| !o.niveis.is_empty())
            .count()
    }

    /// Os triângulos que cabem num bloco (o menor entre `max_buffer_size` e o teto do bloco).
    fn triangulos_por_bloco(&self) -> u32 {
        crate::blocos::triangulos_por_bloco(
            self.device.limits().max_buffer_size,
            self.teto_do_bloco,
        )
    }

    fn refazer_layout(&mut self) {
        let por_bloco = self.triangulos_por_bloco();
        self.layout = Arc::new(match &self.cena {
            Some(c) => LayoutDeMalhas::novo(c, self.niveis.as_deref(), por_bloco),
            None => LayoutDeMalhas::default(),
        });
    }

    /// A origem (em `f64`) a que os vértices na GPU são relativos.
    pub fn origem(&self) -> V3 {
        self.origem
    }

    /// Memória de GPU alocada para os buffers de geometria da cena atual (vértices diretos,
    /// malhas-base instanciadas, buffers de instâncias, arestas e níveis) e a comparação com o
    /// consumo sem instanciamento.
    pub fn memoria_geometria_gpu(&self) -> MemoriaGeometriaGpu {
        let bytes_por_vertice = size_of::<Vertice>() as u64;
        let bytes_por_linha = size_of::<VerticeLinha>() as u64;
        let bytes_por_instancia = size_of::<DadosInstancia>() as u64;
        let vertices_diretos: u64 = self
            .geometria
            .blocos
            .iter()
            .map(|b| u64::from(b.n) * bytes_por_vertice)
            .sum();
        let triangulos_diretos: u64 = self
            .geometria
            .blocos
            .iter()
            .map(|b| u64::from(b.n) / 3)
            .sum();
        let mut vertices_instanciados = 0u64;
        let mut buffer_instancias = 0u64;
        let mut arestas_instanciadas = 0u64;
        let mut triangulos_instanciados = 0u64;
        let mut total_instancias = 0usize;
        for g in &self.geometria.instanciados {
            vertices_instanciados += g
                .blocos
                .iter()
                .map(|b| u64::from(b.n) * bytes_por_vertice)
                .sum::<u64>();
            buffer_instancias += u64::from(g.n_instancias) * bytes_por_instancia;
            arestas_instanciadas += g
                .arestas
                .iter()
                .map(|(_, n)| u64::from(*n) * bytes_por_linha)
                .sum::<u64>();
            triangulos_instanciados += g.triangulos_da_base * u64::from(g.n_instancias);
            total_instancias += g.n_instancias as usize;
        }
        let arestas_diretas: u64 = self
            .geometria
            .arestas
            .iter()
            .chain(&self.geometria.arestas_soltas)
            .map(|(_, n)| u64::from(*n) * bytes_por_linha)
            .sum();
        let bytes_por_nivel = (size_of::<Vertice>() + size_of::<DadosVertice>()) as u64;
        let niveis: u64 = self.geometria.niveis.as_ref().map_or(0, |nv| {
            nv.blocos
                .iter()
                .map(|b| u64::from(b.n) * bytes_por_nivel)
                .sum()
        });
        let triangulos_desenhados = triangulos_diretos + triangulos_instanciados;
        MemoriaGeometriaGpu {
            vertices_diretos,
            vertices_instanciados,
            buffer_instancias,
            arestas: arestas_diretas + arestas_instanciadas,
            niveis,
            triangulos_desenhados,
            grupos_instanciados: self.geometria.instanciados.len(),
            total_instancias,
            bytes_vertices_sem_instanciamento: triangulos_desenhados * BYTES_POR_TRIANGULO,
        }
    }

    /// Sobe a malha completa e as arestas para a GPU, relativas a `origem`, em blocos (ver
    /// [`crate::blocos`]): cada bloco do layout vira um buffer. Os níveis simplificados **não**
    /// sobem aqui: só o Realista na navegação os usa, e eles são criados nesse quadro
    /// ([`garantir_niveis_na_gpu`](Self::garantir_niveis_na_gpu)).
    fn reenviar(&mut self, origem: V3) {
        self.origem = origem;
        let Some(cena) = self.cena.as_ref() else {
            return;
        };
        self.envios_da_malha += 1;
        // Cada bloco monta só a sua faixa de triângulos: o pico de memória da CPU no envio é de um
        // bloco (no máximo 128 MiB), não da cena inteira.
        let device = &self.device;
        let diretos = &self.layout.diretos;
        let trechos = &self.layout.trechos;
        let blocos = self
            .layout
            .blocos
            .iter()
            .map(|r| {
                let n = 3 * r.len();
                let vertices =
                    criar_buffer_de_faixa(device, "triangulos", n, |f: &mut dyn FnMut(Vertice)| {
                        para_cada_vertice_direto_do_intervalo(cena, trechos, origem, r.clone(), f);
                    });
                BlocoNaGpu {
                    vertices,
                    n: n as u32,
                }
            })
            .collect();
        let limite = self.device.limits().max_buffer_size;
        let por_bloco_linha = vertices_de_linha_por_bloco(limite, self.teto_do_bloco);
        let instanciados = self
            .layout
            .instanciados
            .iter()
            .map(|grupo| {
                let malha_base = grupo.malha(cena);
                let inicio = grupo.inicio();
                let ponto_base = grupo.ponto_base;
                let blocos_base = grupo
                    .blocos
                    .iter()
                    .map(|r| {
                        let n = 3 * r.len();
                        let vertices = criar_buffer_de_faixa(
                            device,
                            "triangulos base instanciada",
                            n,
                            |f: &mut dyn FnMut(Vertice)| {
                                para_cada_vertice_da_malha_no_intervalo(
                                    malha_base,
                                    ponto_base,
                                    inicio,
                                    r.clone(),
                                    f,
                                );
                            },
                        );
                        BlocoNaGpu {
                            vertices,
                            n: n as u32,
                        }
                    })
                    .collect();
                let a_base = if matches!(grupo.base, BaseDoGrupo::Malha(_)) {
                    montar_arestas_da_malha(malha_base, ponto_base)
                } else {
                    Vec::new()
                };
                let arestas_base = cortar_em_intervalos(a_base.len(), por_bloco_linha)
                    .into_iter()
                    .map(|r| {
                        let fatia = &a_base[r];
                        (
                            criar_buffer_de_vertices(
                                device,
                                "arestas base instanciada",
                                cast_slice(fatia),
                            ),
                            fatia.len() as u32,
                        )
                    })
                    .collect();
                drop(a_base);
                let dados_instancias: Vec<DadosInstancia> = grupo
                    .instancias
                    .iter()
                    .map(|inst| {
                        DadosInstancia::de(&inst.transformacao, ponto_base, origem, inst.id)
                    })
                    .collect();
                let instancias = criar_buffer_de_vertices(
                    device,
                    "instancias decoracao",
                    cast_slice(&dados_instancias),
                );
                GrupoInstanciadoNaGpu {
                    blocos: blocos_base,
                    arestas: arestas_base,
                    instancias,
                    n_instancias: dados_instancias.len() as u32,
                    triangulos_da_base: u64::from(grupo.triangulos_da_base),
                }
            })
            .collect();
        let a = montar_arestas_diretas(cena, diretos, origem, &self.esmaecidos);
        let arestas = cortar_em_intervalos(a.len(), por_bloco_linha)
            .into_iter()
            .map(|r| {
                let fatia = &a[r];
                (
                    criar_buffer_de_vertices(device, "arestas", cast_slice(fatia)),
                    fatia.len() as u32,
                )
            })
            .collect();
        drop(a);
        let soltas = montar_arestas_soltas_diretas(cena, diretos, origem);
        let arestas_soltas = cortar_em_intervalos(soltas.len(), por_bloco_linha)
            .into_iter()
            .map(|r| {
                let fatia = &soltas[r];
                (
                    criar_buffer_de_vertices(device, "arestas soltas", cast_slice(fatia)),
                    fatia.len() as u32,
                )
            })
            .collect();
        drop(soltas);
        self.geometria = Geometria {
            blocos,
            instanciados,
            arestas,
            arestas_soltas,
            niveis: None,
        };
    }

    /// Cria os buffers de vértices dos níveis e os dados por vértice do Realista (aparência e UV), em
    /// blocos (os mesmos do layout dos níveis), se ainda não existem. Só o Realista na navegação
    /// chama (ver `desenhar_em_janela`): nos outros modos os níveis não ocupam nada na GPU.
    fn garantir_niveis_na_gpu(&mut self) {
        if self.geometria.niveis.is_some() || !self.layout.tem_niveis() {
            return;
        }
        let (Some(cena), Some(niveis)) = (self.cena.as_ref(), self.niveis.as_ref()) else {
            return;
        };
        // Como a malha completa: cada bloco dos níveis monta só a sua faixa.
        let origem = self.origem;
        let device = &self.device;
        let blocos = self
            .layout
            .blocos_niveis
            .iter()
            .map(|r| {
                let n = 3 * r.len();
                let vertices =
                    criar_buffer_de_faixa(device, "niveis", n, |f: &mut dyn FnMut(Vertice)| {
                        para_cada_vertice_dos_niveis_do_intervalo(
                            cena,
                            niveis,
                            origem,
                            r.clone(),
                            f,
                        );
                    });
                let dados = criar_buffer_de_faixa(
                    device,
                    "niveis dados por vertice",
                    n,
                    |f: &mut dyn FnMut(DadosVertice)| {
                        para_cada_dados_dos_niveis_do_intervalo(cena, niveis, r.clone(), f);
                    },
                );
                BlocoDeNivelNaGpu {
                    vertices,
                    dados,
                    n: n as u32,
                }
            })
            .collect();
        self.geometria.niveis = Some(NiveisNaGpu { blocos });
    }

    fn garantir_alvos(&mut self, largura: u32, altura: u32) {
        let (largura, altura) = (largura.max(1), altura.max(1));
        if let Some(a) = &self.alvos
            && a.largura == largura
            && a.altura == altura
        {
            return;
        }
        let textura = |nome: &str, formato, uso| {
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
                usage: uso,
                view_formats: &[],
            })
        };
        self.alvos = Some(Alvos {
            largura,
            altura,
            cor: textura(
                "cor",
                FORMATO_COR,
                wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
            ),
            id: textura(
                "id",
                FORMATO_ID,
                wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
            ),
            profundidade: textura(
                "profundidade",
                FORMATO_PROFUNDIDADE,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            ),
        });
    }

    /// Põe o véu na GPU. A lista só vai de novo quando é outra (outro `Arc`) ou quando a origem muda (o buffer é
    /// relativo a ela). Lista ausente ou vazia tira o véu. Sem `Arc::ptr_eq`, o véu antigo seria desenhado no lugar do novo.
    fn atualizar_veu(&mut self, veu: Option<&Arc<Vec<Destaque3d>>>) {
        let Some(lista) = veu.filter(|l| !l.is_empty()) else {
            self.veu_na_gpu = None;
            return;
        };
        if let Some(v) = &self.veu_na_gpu
            && Arc::ptr_eq(&v.lista, lista)
            && v.origem == self.origem
        {
            return;
        }
        // Lista que não cabe num buffer da placa: sem véu, em vez de pânico ao criar o buffer.
        if lista.len() as u64 * 3 * size_of::<VerticeLinha>() as u64
            > self.device.limits().max_buffer_size
        {
            self.veu_na_gpu = None;
            return;
        }
        let pontos = montar_destaques(lista.as_slice(), self.origem);
        let buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("veu"),
                contents: cast_slice(&pontos),
                usage: wgpu::BufferUsages::VERTEX,
            });
        self.veu_na_gpu = Some(VeuNaGpu {
            lista: Arc::clone(lista),
            origem: self.origem,
            buffer,
            vertices: pontos.len() as u32,
        });
    }

    /// Um passe de triângulos (véu e destaques): com a profundidade da cena, sem gravá-la, por cima do que já está na
    /// cor. Quem chama só passa o buffer quando há triângulos.
    fn passe_de_triangulos(
        &self,
        enc: &mut wgpu::CommandEncoder,
        vistas: (&wgpu::TextureView, &wgpu::TextureView),
        rotulo: &str,
        buf: &wgpu::Buffer,
        n: u32,
        grupo: &wgpu::BindGroup,
    ) {
        let (vista_cor, vista_prof) = vistas;
        let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(rotulo),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: vista_cor,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: vista_prof,
                depth_ops: None,
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        p.set_bind_group(0, &self.grupo_globais, &[]);
        p.set_bind_group(1, grupo, &[]);
        p.set_pipeline(&self.pipeline_destaques);
        p.set_vertex_buffer(0, buf.slice(..));
        p.draw(0..n, 0..1);
    }

    /// Desenha um quadro `largura × altura` e devolve a textura de cor (a mesma a cada
    /// chamada com o mesmo tamanho). A imagem de id do mesmo quadro fica disponível em
    /// [`ler_id_em`](Self::ler_id_em) e [`ler_imagem_id`](Self::ler_imagem_id).
    pub fn desenhar(
        &mut self,
        camera: &CameraVista,
        opcoes: &OpcoesDesenho<'_>,
        largura: u32,
        altura: u32,
    ) -> wgpu::Texture {
        self.desenhar_em_janela(camera, opcoes, largura, altura, None)
    }

    /// Como [`desenhar`](Self::desenhar), mas desenha só um **bloco** de uma imagem maior: o alvo
    /// tem `largura × altura` pixels e cada pixel dele é o pixel correspondente da imagem inteira
    /// (`janela`: o canto do bloco e o tamanho da imagem inteira; a proporção da câmera é a da
    /// imagem inteira). Com `janela = None` é o `desenhar` comum. É a base da exportação em
    /// blocos ([`crate::exportacao`]).
    pub fn desenhar_em_janela(
        &mut self,
        camera: &CameraVista,
        opcoes: &OpcoesDesenho<'_>,
        largura: u32,
        altura: u32,
        janela: Option<JanelaImagem>,
    ) -> wgpu::Texture {
        self.ultima_janela = janela;
        self.garantir_alvos(largura, altura);
        if opcoes.modo == ModoVista::Realista && self.realista.is_none() {
            let mut r = RenderRealista::novo(&self.device, &self.queue, &self.capacidades);
            if let Some(c) = &self.cena {
                r.definir_cena(Arc::clone(c), &self.layout);
            }
            self.realista = Some(r);
        }
        // Fora do Realista, solta os alvos e as sombras dele (dezenas de MiB; numa integrada a
        // memória é compartilhada com o sistema). Os outros modos não pagam nada por isto.
        if opcoes.modo != ModoVista::Realista
            && let Some(r) = self.realista.as_mut()
        {
            r.liberar_alvos();
        }
        if self.cena.is_some() && origem_precisa_mudar(self.origem, camera) {
            self.reenviar(origem_para(camera));
        }
        let (largura, altura) = (largura.max(1), altura.max(1));
        let aspecto = match &janela {
            Some(j) => f64::from(j.largura_total.max(1)) / f64::from(j.altura_total.max(1)),
            None => f64::from(largura) / f64::from(altura),
        };

        // Uniformes.
        let vp = com_janela(
            &camera.matriz_visao_projecao_relativa(self.origem, aspecto),
            janela.as_ref(),
            largura,
            altura,
        );
        let olho_rel = [
            (camera.olho[0] - self.origem[0]) as f32,
            (camera.olho[1] - self.origem[1]) as f32,
            (camera.olho[2] - self.origem[2]) as f32,
        ];
        let frente = camera.direcao_de_visao();
        let perspectiva = matches!(camera.projecao, modelo::Projecao::Perspectiva { .. });
        let luz = normalizar([-0.45, -0.6, 0.8]);
        let luz_maquete = normalizar(LUZ_MAQUETE);
        let cor = |c: [u8; 3]| {
            [
                f32::from(c[0]) / 255.0,
                f32::from(c[1]) / 255.0,
                f32::from(c[2]) / 255.0,
                1.0,
            ]
        };
        let (variante, em_maquete) = match opcoes.modo {
            ModoVista::Maquete { variante } => (variante, true),
            _ => (VarianteMaquete::default(), false),
        };
        let em_realista = opcoes.modo == ModoVista::Realista;
        let paleta = variante.paleta();
        let escala_silhueta = (altura as f32 / 1080.0).max(1.0);
        let cor3 = |c: [u8; 3], w: f32| {
            [
                f32::from(c[0]) / 255.0,
                f32::from(c[1]) / 255.0,
                f32::from(c[2]) / 255.0,
                w,
            ]
        };
        // Corte: o Realista não recebe o plano ainda (A3); os outros modos recebem.
        let corte_rel = match opcoes.modo {
            ModoVista::Realista => None,
            _ => self.corte.map(|c| c.relativo_a(self.origem)),
        };
        let (corte_normal, corte_d) = corte_rel.unwrap_or(([0.0; 3], 0.0));
        let g = Globais {
            vp: para_f32(&vp),
            olho: [
                olho_rel[0],
                olho_rel[1],
                olho_rel[2],
                if perspectiva { 1.0 } else { 0.0 },
            ],
            para_olho: [-frente[0] as f32, -frente[1] as f32, -frente[2] as f32, 0.0],
            luz: [luz[0] as f32, luz[1] as f32, luz[2] as f32, 0.0],
            fundo: cor(opcoes.fundo),
            cor_contorno: cor(COR_DO_CONTORNO_DE_SELECAO),
            modo: [opcoes.modo.codigo(), 0, 0, 0],
            maquete: [
                paleta.raio_dentro * escala_silhueta,
                FATOR_DO_TRACO,
                paleta.raio_fora * escala_silhueta,
                0.0,
            ],
            limites: [LIMITE_ILUMINADA, LIMITE_CONTRA_A_LUZ, LIMITE_POR_BAIXO, 0.0],
            luz_maquete: [
                luz_maquete[0] as f32,
                luz_maquete[1] as f32,
                luz_maquete[2] as f32,
                0.0,
            ],
            tons: paleta.tons,
            cor_face: cor3(
                paleta.cor_unica.unwrap_or([0; 3]),
                f32::from(paleta.cor_unica.is_some()),
            ),
            cor_traco: cor3(
                paleta.traco.unwrap_or([0; 3]),
                f32::from(paleta.traco.is_some()),
            ),
            cor_silhueta: cor3(paleta.silhueta, 1.0),
            corte: [
                corte_normal[0] as f32,
                corte_normal[1] as f32,
                corte_normal[2] as f32,
                corte_d as f32,
            ],
            corte_tampa: cor3(COR_DA_TAMPA, f32::from(corte_rel.is_some())),
            // O Realista tem shader próprio e não recebe o recuo.
            recuados: if em_realista {
                [[0; 4]; 4]
            } else {
                self.recuados
            },
        };
        self.queue
            .write_buffer(&self.globais, 0, bytemuck::bytes_of(&g));

        // Marcas de seleção, um texel por id.
        let n_ids = self.cena.as_ref().map_or(0, |c| c.objetos.len()) + 1;
        let linhas = (n_ids as u32).div_ceil(LARGURA_MARCAS).max(1);
        if linhas > self.marcas_linhas {
            self.marcas = Self::criar_marcas(&self.device, linhas);
            self.marcas_linhas = linhas;
        }
        // Cada texel: bit 0 = selecionado; acima dele, o grupo do objeto (silhueta).
        let mut marcas = vec![0u32; (self.marcas_linhas * LARGURA_MARCAS) as usize];
        for (id, grupo) in self.grupos.iter().enumerate().skip(1) {
            if let Some(m) = marcas.get_mut(id) {
                *m = grupo << 1;
            }
        }
        // Bit 31: objeto esmaecido (a silhueta lê; a seleção não usa).
        for id in &self.esmaecidos {
            if let Some(m) = marcas.get_mut(*id as usize) {
                *m |= esmaecer::BIT_ESMAECIDO;
            }
        }
        for id in opcoes.selecionados {
            if let Some(m) = marcas.get_mut(*id as usize)
                && *id != 0
            {
                *m |= 1;
            }
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.marcas,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            cast_slice(&marcas),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(LARGURA_MARCAS * 4),
                rows_per_image: Some(self.marcas_linhas),
            },
            wgpu::Extent3d {
                width: LARGURA_MARCAS,
                height: self.marcas_linhas,
                depth_or_array_layers: 1,
            },
        );

        let anotacoes = montar_anotacoes(opcoes.anotacoes, self.origem, &vp);
        let buffer_anotacoes = (!anotacoes.is_empty()).then(|| {
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("anotacoes"),
                    contents: cast_slice(&anotacoes),
                    usage: wgpu::BufferUsages::VERTEX,
                })
        });
        let destaques = montar_destaques(opcoes.destaques, self.origem);
        let buffer_destaques = (!destaques.is_empty()).then(|| {
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("destaques"),
                    contents: cast_slice(&destaques),
                    usage: wgpu::BufferUsages::VERTEX,
                })
        });

        // O véu (o que está fora do grupo aberto) tem buffer próprio, guardado na GPU entre quadros: desenhado antes
        // das anotações.
        self.atualizar_veu(opcoes.veu);

        // Níveis simplificados: só na navegação do Realista e nunca durante uma exportação.
        let usa_niveis = em_realista
            && !self.exportando
            && opcoes.realista.map_or(
                OpcoesRealista::default().qualidade.simplificar_malhas,
                |o| o.qualidade.simplificar_malhas,
            );
        if usa_niveis {
            self.garantir_niveis_na_gpu();
        } else if !em_realista {
            // Fora do Realista os níveis não ocupam nada na GPU (nem foram criados).
            self.geometria.niveis = None;
        }
        let Some(alvos) = self.alvos.as_ref() else {
            unreachable!("os alvos foram criados acima");
        };
        let vista_cor = alvos
            .cor
            .create_view(&wgpu::TextureViewDescriptor::default());
        let vista_id = alvos
            .id
            .create_view(&wgpu::TextureViewDescriptor::default());
        let vista_prof = alvos
            .profundidade
            .create_view(&wgpu::TextureViewDescriptor::default());

        let recorte = if em_realista {
            opcoes.realista.map_or(
                OpcoesRealista::default().qualidade.recorte_pela_visao,
                |o| o.qualidade.recorte_pela_visao,
            )
        } else {
            self.recorte_nos_modos_comuns
        };
        let plano_da_camera: Option<PlanoDeDesenho> = recorte.then(|| {
            let volume = Volume::novo(&vp, self.origem, Planos::TODOS, 1.5, largura.min(altura));
            let mut plano = self.layout.listar(&[], &|c| volume.pode_ver(c));
            // Fora do Realista, uma vez só: por grupo e pela primeira cópia, a ordem de hoje (no Raio X a cor
            // depende dela, e a ordem de `listar` muda com a câmera). O Realista segue a ordem em que desenha.
            if !em_realista {
                plano
                    .instancias
                    .sort_by_key(|f| (f.grupo, f.instancias.start));
            }
            plano
        });
        self.estatisticas_da_vista = plano_da_camera.as_ref().map(|p| p.estatisticas(false));

        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("quadro"),
            });

        // 1. Imagem de id.
        {
            let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("id"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &vista_id,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &vista_prof,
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
            // A imagem de id é sempre da malha completa (a seleção por clique não pode errar por causa
            // de um nível simplificado); ela deixa de fora o que a câmera não vê.
            if !self.geometria.blocos.is_empty() {
                p.set_pipeline(&self.pipeline_id);
                p.set_bind_group(0, &self.grupo_globais, &[]);
                self.desenhar_blocos(&mut p, plano_da_camera.as_ref());
            }
            if !self.geometria.instanciados.is_empty() {
                p.set_pipeline(&self.pipeline_id_instanciado);
                p.set_bind_group(0, &self.grupo_globais, &[]);
                self.desenhar_grupos(&mut p, plano_da_camera.as_ref());
            }
        }

        // A imagem de id e as marcas (seleção, grupos, esmaecidos): os passes de linha e de contorno as leem.
        let grupo_id_e_marcas = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("contorno"),
            layout: &self.layout_contorno,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&vista_id),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(
                        &self
                            .marcas
                            .create_view(&wgpu::TextureViewDescriptor::default()),
                    ),
                },
            ],
        });

        // 2. Cor (o Realista tem os passes dele, feitos antes do envio, e escreve na mesma textura).
        if em_realista {
            let padrao = OpcoesRealista::default();
            let o = opcoes.realista.unwrap_or(&padrao);
            let caixa = self
                .cena
                .as_ref()
                .map(|c| c.caixa())
                .unwrap_or(crate::matematica::Caixa3::VAZIA);
            let geometria = self.geometria.geometria_do_realista();
            let niveis = self
                .geometria
                .niveis
                .as_ref()
                .filter(|_| usa_niveis)
                .map(|n| NiveisParaDesenho { blocos: &n.blocos });
            if let Some(r) = self.realista.as_mut() {
                r.definir_camera_parada(self.camera_parada);
                #[cfg(feature = "exemplos")]
                {
                    r.definir_timestamp_da_indireta(self.timestamp_da_indireta);
                    r.fixar_o_tempo_da_mistura_da_indireta(self.tempo_da_mistura_fixo);
                    r.definir_atraso_da_compilacao_da_indireta(
                        self.atraso_da_compilacao_da_indireta_ms,
                    );
                    r.definir_atraso_do_envio_da_bvh_da_indireta(self.atraso_do_envio_da_bvh_ms);
                    r.forcar_as_faixas_da_indireta(self.faixas_forcadas_da_indireta);
                    r.fixar_as_medidas_de_parede_da_indireta(self.medidas_fixas_da_indireta_ms);
                    r.provocar_panico_no_envio_da_bvh_da_indireta(self.panico_no_envio_da_bvh);
                }
                if let Some(n) = &self.niveis {
                    r.definir_niveis_da_bvh(Arc::clone(n));
                }
                r.desenhar(&ContextoRealista {
                    camera,
                    largura,
                    altura,
                    origem: self.origem,
                    caixa,
                    geometria,
                    instanciados: self.geometria.instanciados.as_slice(),
                    layout: Some(&self.layout),
                    niveis,
                    destino: &alvos.cor,
                    opcoes: o,
                    janela,
                    exportando: self.exportando,
                });
            }
            // No Realista, as arestas soltas do modelo livre (uma linha sem face) saem por cima da cena, como no
            // Sombreado: um passe próprio, logo depois do Realista e antes das anotações, com a profundidade da cena
            // só de leitura (a caixa esconde o que está atrás). Sem aresta solta, o passe não existe.
            if !self.geometria.arestas_soltas.is_empty() {
                let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("arestas soltas do Realista"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &vista_cor,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &vista_prof,
                        depth_ops: None,
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                p.set_bind_group(0, &self.grupo_globais, &[]);
                p.set_bind_group(1, &grupo_id_e_marcas, &[]);
                p.set_pipeline(&self.pipeline_linhas);
                for (buf, n) in &self.geometria.arestas_soltas {
                    p.set_vertex_buffer(0, buf.slice(..));
                    p.draw(0..*n, 0..1);
                }
            }
        } else {
            let fundo = wgpu::Color {
                r: f64::from(opcoes.fundo[0]) / 255.0,
                g: f64::from(opcoes.fundo[1]) / 255.0,
                b: f64::from(opcoes.fundo[2]) / 255.0,
                a: 1.0,
            };
            let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cor"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &vista_cor,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(fundo),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &vista_prof,
                    depth_ops: None,
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            p.set_bind_group(0, &self.grupo_globais, &[]);
            p.set_bind_group(1, &grupo_id_e_marcas, &[]);
            let raio_x = opcoes.modo == ModoVista::RaioX;
            if !self.geometria.blocos.is_empty() {
                p.set_pipeline(if raio_x {
                    &self.pipeline_faces_translucidas
                } else {
                    &self.pipeline_faces
                });
                self.desenhar_blocos(&mut p, plano_da_camera.as_ref());
            }
            if !self.geometria.instanciados.is_empty() {
                p.set_pipeline(if raio_x {
                    &self.pipeline_faces_translucidas_instanciadas
                } else {
                    &self.pipeline_faces_instanciadas
                });
                self.desenhar_grupos(&mut p, plano_da_camera.as_ref());
            }
            // No Sombreado, só as arestas soltas do modelo livre (uma linha sem face) aparecem: as das faces não (B8).
            if opcoes.modo == ModoVista::Sombreado && !self.geometria.arestas_soltas.is_empty() {
                p.set_pipeline(&self.pipeline_linhas);
                for (buf, n) in &self.geometria.arestas_soltas {
                    p.set_vertex_buffer(0, buf.slice(..));
                    p.draw(0..*n, 0..1);
                }
            }
            if opcoes.modo != ModoVista::Sombreado {
                if !self.geometria.arestas.is_empty() {
                    p.set_pipeline(if raio_x {
                        &self.pipeline_linhas_sobrepostas
                    } else {
                        &self.pipeline_linhas
                    });
                    for (buf, n) in &self.geometria.arestas {
                        p.set_vertex_buffer(0, buf.slice(..));
                        p.draw(0..*n, 0..1);
                    }
                }
                if self
                    .geometria
                    .instanciados
                    .iter()
                    .any(|g| !g.arestas.is_empty())
                {
                    p.set_pipeline(if raio_x {
                        &self.pipeline_linhas_sobrepostas_instanciadas
                    } else {
                        &self.pipeline_linhas_instanciadas
                    });
                    self.desenhar_arestas_dos_grupos(&mut p, plano_da_camera.as_ref());
                }
            }
        }

        // 3. Silhueta do modo Maquete.
        if em_maquete {
            let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("silhueta"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &vista_cor,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            p.set_pipeline(&self.pipeline_silhueta);
            p.set_bind_group(0, &self.grupo_globais, &[]);
            p.set_bind_group(1, &grupo_id_e_marcas, &[]);
            p.draw(0..3, 0..1);
        }

        // 3b. Véu do que está fora do grupo aberto: antes das anotações, que ficam por cima dele.
        if let Some(v) = &self.veu_na_gpu {
            self.passe_de_triangulos(
                &mut enc,
                (&vista_cor, &vista_prof),
                "veu",
                &v.buffer,
                v.vertices,
                &grupo_id_e_marcas,
            );
        }

        // 4. Anotações (medidas e guias), por cima da silhueta.
        if let Some(buf) = &buffer_anotacoes {
            let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("anotacoes"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &vista_cor,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &vista_prof,
                    depth_ops: None,
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            p.set_bind_group(0, &self.grupo_globais, &[]);
            p.set_bind_group(1, &grupo_id_e_marcas, &[]);
            p.set_pipeline(&self.pipeline_linhas_sobrepostas);
            p.set_vertex_buffer(0, buf.slice(..));
            p.draw(0..anotacoes.len() as u32, 0..1);
        }

        // 4b. Destaques (a escolha do modo de edição): triângulos translúcidos com a profundidade da cena.
        if let Some(buf) = &buffer_destaques {
            self.passe_de_triangulos(
                &mut enc,
                (&vista_cor, &vista_prof),
                "destaques",
                buf,
                destaques.len() as u32,
                &grupo_id_e_marcas,
            );
        }

        // 5. Contorno da seleção.
        if !opcoes.selecionados.is_empty() {
            let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("contorno"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &vista_cor,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            p.set_pipeline(&self.pipeline_contorno);
            p.set_bind_group(0, &self.grupo_globais, &[]);
            p.set_bind_group(1, &grupo_id_e_marcas, &[]);
            p.draw(0..3, 0..1);
        }

        self.queue.submit(Some(enc.finish()));
        alvos.cor.clone()
    }

    /// Desenha os **passes para a IA** (albedo, id, normal, profundidade e aparência) do último
    /// quadro Realista desenhado, com a mesma câmera, as mesmas opções e a mesma janela, e entrega a
    /// região `(x, y, largura, altura)` do alvo em faixas de linhas. Ver [`crate::exportacao`].
    ///
    /// `tamanho` é o do alvo desenhado (o do bloco). Os passes **não leem** os alvos de tela (cor,
    /// id, HDR, acúmulo, GTAO): eles podem já ter sido soltos
    /// ([`soltar_alvos_de_tela`](Self::soltar_alvos_de_tela)) para o pico de memória não somá-los
    /// aos alvos dos passes.
    pub(crate) fn desenhar_passes_do_ultimo_quadro(
        &mut self,
        camera: &CameraVista,
        opcoes: &OpcoesRealista,
        regiao: (u32, u32, u32, u32),
        tamanho: (u32, u32),
        faixa: &mut dyn FnMut(u32, crate::realista::render::PassesBrutosDoBloco) -> bool,
    ) -> Result<(), String> {
        let (largura, altura) = tamanho;
        let caixa = self
            .cena
            .as_ref()
            .map(|c| c.caixa())
            .unwrap_or(crate::matematica::Caixa3::VAZIA);
        let geometria = self.geometria.geometria_do_realista();
        // O `ContextoRealista` pede um destino de cor, mas os passes não desenham nele.
        let destino = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("destino dos passes (não usado)"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMATO_COR,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let r = self
            .realista
            .as_mut()
            .ok_or("o modo Realista ainda não foi usado")?;
        r.desenhar_passes(
            &ContextoRealista {
                camera,
                largura,
                altura,
                origem: self.origem,
                caixa,
                geometria,
                instanciados: self.geometria.instanciados.as_slice(),
                layout: Some(&self.layout),
                niveis: None,
                destino: &destino,
                opcoes,
                janela: self.ultima_janela,
                exportando: self.exportando,
            },
            regiao,
            faixa,
        )
    }

    /// Roda `f` com dois **escopos de erro** do wgpu na thread de quem chama: um de falta de memória
    /// e um de validação. Sem eles um erro do wgpu (por exemplo, a falta de memória ao criar os
    /// alvos de 4K numa placa integrada) cai no tratador de erros não capturados do dispositivo,
    /// que no app (o dispositivo é do Slint, sem tratador) vira **pânico**. Devolve o resultado de
    /// `f` e o primeiro erro capturado: `(é falta de memória, descrição)`.
    ///
    /// Os escopos do wgpu são por thread; o do desenho da interface (outra thread) não é afetado.
    /// Onde o `pop` não resolve na hora (navegador), não há erro a relatar.
    pub fn capturar_erros_de_gpu<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> T,
    ) -> (T, Option<(bool, String)>) {
        let validacao = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let memoria = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let resultado = f(self);
        // Fecha na ordem inversa da abertura.
        let erro_de_memoria = resolvido_na_hora(memoria.pop()).flatten();
        let erro_de_validacao = resolvido_na_hora(validacao.pop()).flatten();
        let erro = erro_de_memoria
            .map(|e| (true, e.to_string()))
            .or_else(|| erro_de_validacao.map(|e| (false, e.to_string())));
        (resultado, erro)
    }

    /// Solta os alvos de tela (cor, id e profundidade do `Renderizador`; HDR, acúmulo, profundidade
    /// e GTAO do Realista) do último quadro. A exportação chama isto depois de ler a cor e antes de
    /// desenhar os passes (que não os usam): a 4K são 285 MiB que não precisam coexistir com os
    /// 158 MiB dos passes. O próximo [`desenhar`](Self::desenhar) os recria. Depois disto
    /// [`ler_imagem_cor`](Self::ler_imagem_cor), [`ler_imagem_id`](Self::ler_imagem_id) e
    /// [`ler_id_em`](Self::ler_id_em) não têm o que ler até o próximo quadro.
    pub(crate) fn soltar_alvos_de_tela(&mut self) {
        self.alvos = None;
        if let Some(r) = self.realista.as_mut() {
            r.soltar_alvos_de_tela();
        }
    }

    /// Solta os alvos dos passes para a IA (20 B/px).
    pub(crate) fn soltar_alvos_dos_passes(&mut self) {
        if let Some(r) = self.realista.as_mut() {
            r.soltar_alvos_dos_passes();
        }
    }

    /// A cena desenhada agora (a última passada a [`definir_cena`](Self::definir_cena)).
    pub(crate) fn cena_atual(&self) -> Option<Arc<CenaVista>> {
        self.cena.clone()
    }

    /// O maior lado de textura 2D do dispositivo (`max_texture_dimension_2d`).
    pub fn limite_de_textura(&self) -> u32 {
        self.device.limits().max_texture_dimension_2d
    }

    /// Lê a região `(x, y, largura, altura)` do último quadro de cor (RGBA de 8 bits, sRGB).
    pub(crate) fn ler_cor_da_regiao(
        &self,
        regiao: (u32, u32, u32, u32),
    ) -> Result<Vec<u8>, String> {
        let a = self.alvos.as_ref().ok_or("nenhum quadro desenhado")?;
        let (x, y, l, h) = regiao;
        if x + l > a.largura || y + h > a.altura {
            return Err("região fora do quadro".to_string());
        }
        crate::leitura::ler_regiao(&self.device, &self.queue, &a.cor, 4, x, y, l, h)
    }

    /// A memória de GPU dos alvos dos passes para a IA (zero se ainda não foram pedidos).
    pub fn memoria_dos_passes(&self) -> u64 {
        self.realista
            .as_ref()
            .map_or(0, RenderRealista::memoria_dos_passes)
    }

    /// Solta **todos** os recursos do modo Realista (alvos, sombras, céu, pipelines): a memória
    /// volta ao que era antes do primeiro uso, e o modo é recriado (com os shaders recompilados
    /// e o céu refeito) quando for desenhado de novo. Sem chamar isto, desenhar em outro modo já
    /// solta os alvos e as sombras (ver [`RenderRealista::liberar_alvos`]).
    pub fn liberar_realista(&mut self) {
        self.realista = None;
    }

    /// A câmera parou (`true`) ou está em movimento. Com a luz indireta ligada, o Realista só
    /// acumula amostras com a câmera parada (ver [`crate::realista::EstadoDaIndireta`]).
    pub fn definir_camera_parada(&mut self, parada: bool) {
        self.camera_parada = parada;
    }

    /// Liga (`Some`) ou desliga (`None`) o plano de corte da vista 3D. Vale para os modos de
    /// sombreado, arestas, raio X, só arestas e Maquete; o Realista ainda não recebe o corte (fase
    /// A3), então desenha a cena inteira.
    pub fn definir_corte(&mut self, corte: Option<PlanoDeCorte>) {
        self.corte = corte;
    }

    /// O estado da luz indireta do Realista (`Desligada` se o modo nunca foi usado).
    pub fn estado_da_indireta(&self) -> crate::realista::EstadoDaIndireta {
        self.realista
            .as_ref()
            .map_or(crate::realista::EstadoDaIndireta::Desligada, |r| {
                r.estado_da_indireta().clone()
            })
    }

    /// Amostras por pixel que a luz indireta já acumulou (0 sem ela).
    pub fn amostras_indiretas(&self) -> u32 {
        self.realista
            .as_ref()
            .map_or(0, RenderRealista::amostras_indiretas)
    }

    /// Define os `ObjetoVista::id` excluídos da BVH nesta sessão de render (fusível do render).
    pub fn definir_objetos_excluidos_indireta(
        &mut self,
        excluidos: std::collections::BTreeSet<u32>,
    ) {
        if let Some(r) = self.realista.as_mut() {
            r.definir_objetos_excluidos_indireta(excluidos);
        }
    }

    /// Retira as leituras assíncronas prontas dos contadores por objeto da luz indireta.
    pub fn coletar_leituras_fusivel_indireta(
        &mut self,
    ) -> Vec<crate::realista::indireta::LeituraContadoresObjeto> {
        self.realista
            .as_mut()
            .map_or_else(Vec::new, RenderRealista::coletar_leituras_fusivel_indireta)
    }

    /// Total de amostras inválidas conhecido na última leitura assíncrona da luz indireta.
    pub fn total_invalidas_indireta(&self) -> u32 {
        self.realista
            .as_ref()
            .map_or(0, RenderRealista::total_invalidas_indireta)
    }

    /// Quantas vezes a vista refez a composição da luz indireta (compor, vidro e tom): um quadro
    /// parado sem amostra completa nova reaproveita a imagem e não conta.
    #[cfg(feature = "exemplos")]
    pub fn composicoes_da_indireta(&self) -> u64 {
        self.realista
            .as_ref()
            .map_or(0, RenderRealista::composicoes_da_indireta)
    }

    /// O que a acumulação da luz indireta mostra: de onde veio a medida do custo (timestamp, parede
    /// ou callback), os ms por passada, as passadas do último quadro e as amostras por segundo.
    pub fn diagnostico_da_indireta(&self) -> crate::realista::DiagnosticoDaIndireta {
        self.realista
            .as_ref()
            .map_or_else(Default::default, |r| r.diagnostico_da_indireta())
    }

    /// Fixa os milissegundos desde que a câmera parou que a mistura da luz indireta com a fase A
    /// usa (`None` volta ao relógio). Só para os testes (atrás da feature `exemplos`: o app não
    /// leva este gancho no binário).
    #[cfg(feature = "exemplos")]
    pub fn fixar_o_tempo_da_mistura_da_indireta(&mut self, ms: Option<f64>) {
        self.tempo_da_mistura_fixo = ms;
        if let Some(r) = self.realista.as_mut() {
            r.fixar_o_tempo_da_mistura_da_indireta(ms);
        }
    }

    /// Só para os testes: atraso artificial (ms) da thread que compila os pipelines da luz indireta,
    /// para provar que o quadro não espera por ela. Vale para a compilação que ainda não começou.
    #[cfg(feature = "exemplos")]
    pub fn definir_atraso_da_compilacao_da_indireta(&mut self, ms: u64) {
        self.atraso_da_compilacao_da_indireta_ms = ms;
        if let Some(r) = self.realista.as_mut() {
            r.definir_atraso_da_compilacao_da_indireta(ms);
        }
    }

    /// Só para os testes: atraso artificial (ms) do envio da BVH à placa (thread própria), para
    /// provar que o quadro não espera por ele. Vale para o envio que ainda não começou.
    #[cfg(feature = "exemplos")]
    pub fn definir_atraso_do_envio_da_bvh_da_indireta(&mut self, ms: u64) {
        self.atraso_do_envio_da_bvh_ms = ms;
        if let Some(r) = self.realista.as_mut() {
            r.definir_atraso_do_envio_da_bvh_da_indireta(ms);
        }
    }

    /// Só para os testes: força as faixas por passada da luz indireta (`Some(1)` = passadas
    /// inteiras; `None` volta ao automático).
    #[cfg(feature = "exemplos")]
    pub fn forcar_as_faixas_da_indireta(&mut self, faixas: Option<u32>) {
        self.faixas_forcadas_da_indireta = faixas;
        if let Some(r) = self.realista.as_mut() {
            r.forcar_as_faixas_da_indireta(faixas);
        }
    }

    /// Só para os testes: quantos envios da BVH à placa a thread chegou a fazer (o envio cancelado
    /// antes de começar não conta).
    #[cfg(feature = "exemplos")]
    pub fn envios_da_bvh_feitos_da_indireta(&self) -> u32 {
        self.realista
            .as_ref()
            .map_or(0, |r| r.envios_da_bvh_feitos_da_indireta())
    }

    /// Só para os testes: a thread que envia a BVH à placa dá pânico (o quadro não pode ficar em
    /// "montando" para sempre). Vale para o envio que ainda não começou.
    #[cfg(feature = "exemplos")]
    pub fn provocar_panico_no_envio_da_bvh_da_indireta(&mut self, provocar: bool) {
        self.panico_no_envio_da_bvh = provocar;
        if let Some(r) = self.realista.as_mut() {
            r.provocar_panico_no_envio_da_bvh_da_indireta(provocar);
        }
    }

    /// Só para os testes: fixa o tempo de parede entre quadros e a duração do callback (ms) que a
    /// política do lote e das faixas da luz indireta lê (`None` volta ao relógio).
    #[cfg(feature = "exemplos")]
    pub fn fixar_as_medidas_de_parede_da_indireta(&mut self, medidas_ms: Option<(f64, f64)>) {
        self.medidas_fixas_da_indireta_ms = medidas_ms;
        if let Some(r) = self.realista.as_mut() {
            r.fixar_as_medidas_de_parede_da_indireta(medidas_ms);
        }
    }

    /// Quanto a thread dos pipelines da luz indireta levou para compilá-los (ms), quando já
    /// terminou: no DX12 é o FXC (cerca de 8 s numa RTX 3050), que não trava mais a janela.
    pub fn tempo_da_compilacao_da_indireta_ms(&self) -> Option<f64> {
        self.realista
            .as_ref()
            .and_then(RenderRealista::tempo_da_compilacao_da_indireta_ms)
    }

    /// Os pipelines da luz indireta já foram compilados pela thread (e aceitos pela placa).
    pub fn pipelines_da_indireta_prontos(&self) -> bool {
        self.realista
            .as_ref()
            .is_some_and(RenderRealista::pipelines_da_indireta_prontos)
    }

    /// Só para os testes: o custo fixo do quadro (ms) que a política de faixas da luz indireta
    /// aprendeu (a parede menos o compute), se já aprendeu.
    #[cfg(feature = "exemplos")]
    pub fn custo_fixo_da_indireta_ms(&self) -> Option<f64> {
        self.realista
            .as_ref()
            .and_then(RenderRealista::custo_fixo_da_indireta_ms)
    }

    /// Em quantas faixas a passada da luz indireta está dividida agora (1 = passadas inteiras).
    pub fn faixas_da_indireta_por_passada(&self) -> u32 {
        self.realista
            .as_ref()
            .map_or(1, RenderRealista::faixas_da_indireta_por_passada)
    }

    /// Só para os testes: a placa recusa o próximo comando por causa da consulta de tempo.
    #[cfg(feature = "exemplos")]
    pub fn provocar_recusa_do_timestamp_da_indireta(&self) {
        if let Some(r) = self.realista.as_ref() {
            r.provocar_recusa_do_timestamp_da_indireta();
        }
    }

    /// A vista mede a luz indireta pela consulta de tempo da GPU (`TIMESTAMP_QUERY`).
    pub fn mede_a_indireta_por_timestamp(&self) -> bool {
        self.realista
            .as_ref()
            .is_some_and(RenderRealista::mede_a_indireta_por_timestamp)
    }

    /// Liga ou desliga a consulta de tempo da GPU na luz indireta (a bancada compara as duas
    /// políticas; os testes simulam uma placa sem a feature). Atrás da feature `exemplos`.
    #[cfg(feature = "exemplos")]
    pub fn definir_timestamp_da_indireta(&mut self, usar: bool) {
        self.timestamp_da_indireta = usar;
        if let Some(r) = self.realista.as_mut() {
            r.definir_timestamp_da_indireta(usar);
        }
    }

    /// Custo, em ms, de uma passada da luz indireta: o da consulta de tempo da GPU se há, senão a
    /// latência do callback (limite superior).
    pub fn ultima_duracao_da_indireta_ms(&self) -> Option<f64> {
        self.realista
            .as_ref()
            .and_then(RenderRealista::ultima_duracao_da_indireta_ms)
    }

    /// A soma do acumulador da luz indireta (para testes e a bancada; bloqueia até a GPU terminar).
    pub fn ler_acumulador_indireta(
        &self,
    ) -> Option<crate::realista::indireta::gpu::LeituraDoAcumulador> {
        self.realista
            .as_ref()
            .and_then(RenderRealista::ler_acumulador_indireta)
    }

    /// O que a composição da luz indireta leu e escreveu no último quadro (para testes e a
    /// bancada; bloqueia até a GPU terminar). `None` sem composição.
    pub fn ler_composicao_da_indireta(&self) -> Option<crate::realista::ComposicaoLida> {
        self.realista
            .as_ref()
            .and_then(RenderRealista::ler_composicao_da_indireta)
    }

    /// A interface deve pedir outro quadro: a BVH da luz indireta está saindo ou a acumulação
    /// continua.
    pub fn pede_novo_quadro(&self) -> bool {
        self.realista
            .as_ref()
            .is_some_and(RenderRealista::pede_novo_quadro)
    }

    /// A memória de GPU que os recursos do modo Realista ocupam agora (`None` se o modo nunca
    /// foi usado). Soma texturas e buffers criados; ver [`crate::realista::memoria`].
    pub fn memoria_realista(&self) -> Option<MemoriaRealista> {
        self.realista.as_ref().map(RenderRealista::memoria_alocada)
    }

    /// Bytes de GPU dos níveis simplificados (vértices e dados por vértice do Realista): 0 sem
    /// níveis. Não entram em [`memoria_realista`](Self::memoria_realista): são do `Renderizador`,
    /// como o buffer de vértices completo, e somam ao alocador do driver.
    pub fn memoria_dos_niveis(&self) -> u64 {
        self.geometria.niveis.as_ref().map_or(0, |n| {
            n.blocos
                .iter()
                .map(|b| b.vertices.size() + b.dados.size())
                .sum()
        })
    }

    /// Quantas vezes o buffer da malha completa foi refeito (`definir_cena` e a origem que se
    /// afastou). `definir_niveis` **não** o refaz: só os níveis mudam.
    pub fn envios_da_malha(&self) -> u32 {
        self.envios_da_malha
    }

    /// Bytes do buffer de vértices da malha completa.
    pub fn memoria_da_malha(&self) -> u64 {
        self.geometria
            .blocos
            .iter()
            .map(|b| b.vertices.size())
            .sum()
    }

    /// Quantos conjuntos de textura o modo Realista gerou na GPU (os guardados que voltaram a
    /// uso não contam). Zero se o modo nunca foi usado.
    pub fn conjuntos_de_textura_gerados(&self) -> u64 {
        self.realista
            .as_ref()
            .map_or(0, RenderRealista::conjuntos_gerados)
    }

    /// Bytes de fotos do catálogo decodificadas que o modo Realista mantém na RAM da CPU (zero
    /// depois de montar as texturas: as fotos ficam só na GPU).
    pub fn imagens_realista_em_ram(&self) -> u64 {
        self.realista
            .as_ref()
            .map_or(0, RenderRealista::imagens_em_ram)
    }

    /// Quantas vezes o modo Realista calculou o agrupamento de luzes por região (um quadro parado
    /// ou a troca de qualidade reaproveitam o anterior). Zero se o modo nunca foi usado.
    pub fn agrupamentos_de_luzes_calculados(&self) -> u64 {
        self.realista
            .as_ref()
            .map_or(0, RenderRealista::agrupamentos_calculados)
    }

    /// Avisos do modo Realista para o usuário (textura que não pôde ser lida e caiu na cor do
    /// material, texturas reduzidas pelo orçamento de memória). Vazio se está tudo bem ou se o modo
    /// nunca foi usado.
    pub fn avisos_realista(&self) -> Vec<String> {
        self.realista
            .as_ref()
            .map(|r| r.avisos().to_vec())
            .unwrap_or_default()
    }

    /// Tamanho do último quadro desenhado.
    pub fn tamanho(&self) -> Option<(u32, u32)> {
        self.alvos.as_ref().map(|a| (a.largura, a.altura))
    }

    /// O id do objeto no pixel `(x, y)` do último quadro (0 = nada; pixel fora = 0).
    pub fn ler_id_em(&self, x: u32, y: u32) -> u32 {
        let Some(a) = &self.alvos else { return 0 };
        if x >= a.largura || y >= a.altura {
            return 0;
        }
        let bytes = self.ler_regiao(&a.id, 4, x, y, 1, 1);
        bytes
            .get(0..4)
            .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// A imagem de id inteira do último quadro.
    pub fn ler_imagem_id(&self) -> Option<ImagemId> {
        let a = self.alvos.as_ref()?;
        let bytes = self.ler_regiao(&a.id, 4, 0, 0, a.largura, a.altura);
        let dados = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        Some(ImagemId {
            largura: a.largura,
            altura: a.altura,
            dados,
        })
    }

    /// A imagem de cor (sRGB) do último quadro, para captura de tela e testes.
    pub fn ler_imagem_cor(&self) -> Option<ImagemCor> {
        let a = self.alvos.as_ref()?;
        let dados = self.ler_regiao(&a.cor, 4, 0, 0, a.largura, a.altura);
        Some(ImagemCor {
            largura: a.largura,
            altura: a.altura,
            dados,
        })
    }

    /// Desenha a miniatura de um projeto (para os cartões da tela inicial e da biblioteca):
    /// monta a cena, põe a câmera isométrica enquadrando a caixa do projeto e desenha em
    /// Maquete Colorida sobre o fundo de miniatura. Decorações importadas só aparecem em
    /// [`desenhar_miniatura_com`](Self::desenhar_miniatura_com).
    ///
    /// Usa o mesmo `Renderizador`, fora da tela: a cena e os alvos do quadro anterior (a
    /// textura de cor, a imagem de id e o tamanho) são restaurados. Logo depois da miniatura,
    /// [`tamanho`](Self::tamanho) e [`ler_id_em`](Self::ler_id_em) valem para o último quadro
    /// da janela, e a textura que a interface está mostrando não muda.
    pub fn desenhar_miniatura(
        &mut self,
        projeto: &modelo::Projeto,
        largura: u32,
        altura: u32,
    ) -> ImagemCor {
        self.desenhar_miniatura_com(projeto, &CenasImportadas::new(), largura, altura)
    }

    /// Como [`desenhar_miniatura`](Self::desenhar_miniatura), com as cenas das decorações.
    pub fn desenhar_miniatura_com(
        &mut self,
        projeto: &modelo::Projeto,
        importadas: &CenasImportadas,
        largura: u32,
        altura: u32,
    ) -> ImagemCor {
        let (largura, altura) = (largura.max(1), altura.max(1));
        let anterior = self.cena.clone();
        let excesso_anterior = self.excesso.clone();
        let origem_anterior = self.origem;
        // Os alvos da janela saem de cena: o `desenhar` abaixo cria os da miniatura (320 × 240,
        // por exemplo) e eles são descartados no fim.
        let alvos_anteriores = self.alvos.take();
        let cena = Arc::new(CenaVista::montar(projeto, importadas));
        let camera = camera_isometrica_para(
            cena.objetos
                .iter()
                .flat_map(|o| o.malha.posicoes.iter().copied()),
            f64::from(largura) / f64::from(altura),
        );
        self.definir_cena(cena, camera.alvo);
        self.desenhar(
            &camera,
            &OpcoesDesenho {
                modo: ModoVista::Maquete {
                    variante: VarianteMaquete::Colorida,
                },
                fundo: FUNDO_MINIATURA,
                ..OpcoesDesenho::default()
            },
            largura,
            altura,
        );
        let imagem = self.ler_imagem_cor().unwrap_or(ImagemCor {
            largura,
            altura,
            dados: vec![0; (largura * altura * 4) as usize],
        });
        self.alvos = alvos_anteriores;
        match anterior {
            Some(c) => self.definir_cena(c, origem_anterior),
            None => {
                self.cena = None;
                self.grupos = vec![0];
                self.geometria = Geometria {
                    blocos: Vec::new(),
                    instanciados: Vec::new(),
                    arestas: Vec::new(),
                    arestas_soltas: Vec::new(),
                    niveis: None,
                };
                self.layout = Arc::new(LayoutDeMalhas::default());
                // O véu também sai com a geometria: ele fica guardado na GPU entre quadros.
                self.veu_na_gpu = None;
            }
        }
        // `anterior` já era a cena ajustada ao limite: o aviso dela volta como estava.
        self.excesso = excesso_anterior;
        imagem
    }

    /// Copia uma região de uma textura para a CPU (bloqueia até terminar). Devolve as linhas
    /// seguidas, sem o preenchimento de alinhamento (zeros se a leitura falhar).
    fn ler_regiao(
        &self,
        textura: &wgpu::Texture,
        bytes_por_pixel: u32,
        x: u32,
        y: u32,
        largura: u32,
        altura: u32,
    ) -> Vec<u8> {
        crate::leitura::ler_regiao(
            &self.device,
            &self.queue,
            textura,
            bytes_por_pixel,
            x,
            y,
            largura,
            altura,
        )
        .unwrap_or_else(|_| vec![0; (largura * bytes_por_pixel * altura) as usize])
    }
}

/// O resultado de um futuro que já está pronto (o `pop` de um escopo de erro no wgpu nativo), ou
/// `None` se ele não resolve na hora. Sem executor e sem dependência.
pub(crate) fn resolvido_na_hora<F: std::future::Future>(futuro: F) -> Option<F::Output> {
    let mut futuro = std::pin::pin!(futuro);
    let mut contexto = std::task::Context::from_waker(std::task::Waker::noop());
    match futuro.as_mut().poll(&mut contexto) {
        std::task::Poll::Ready(v) => Some(v),
        std::task::Poll::Pending => None,
    }
}

/// Roda `f` com os três escopos de erro do wgpu (`Validation`, `Internal` e `OutOfMemory`) e devolve
/// o primeiro erro capturado em português, em vez de deixar o *handler* padrão do wgpu (que dá
/// pânico) agir. Serve à criação de pipelines (o compilador do backend, FXC/DXC/Metal/GLSL, recusa
/// como `Internal`) e de buffers e alvos grandes (falta de memória). O erro vira "indisponível" com
/// aviso, nunca queda do programa.
pub(crate) const PREFIXO_FALTA_DE_MEMORIA: &str = "falta de memória na placa";

pub(crate) fn com_escopos_de_erro<T>(
    device: &wgpu::Device,
    f: impl FnOnce() -> T,
) -> Result<T, String> {
    let validacao = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let interno = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let memoria = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let resultado = f();
    // Fecha na ordem inversa da abertura.
    let erro_de_memoria = resolvido_na_hora(memoria.pop()).flatten();
    let erro_interno = resolvido_na_hora(interno.pop()).flatten();
    let erro_de_validacao = resolvido_na_hora(validacao.pop()).flatten();
    if let Some(e) = erro_de_memoria {
        Err(format!("{PREFIXO_FALTA_DE_MEMORIA}: {e}"))
    } else if let Some(e) = erro_interno {
        Err(format!("erro interno do driver: {e}"))
    } else if let Some(e) = erro_de_validacao {
        Err(format!("a placa recusou: {e}"))
    } else {
        Ok(resultado)
    }
}
