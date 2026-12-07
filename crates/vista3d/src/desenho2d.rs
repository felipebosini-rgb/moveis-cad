//! O renderizador 2D: desenha a planta, a elevação, o corte e o detalhe (e o que se sobrepõe a
//! eles) numa textura wgpu, **sem janela**, no mesmo modelo do 3D: recebe o `Device` e a `Queue`
//! do Slint (ou de um dispositivo de teste) e devolve a textura que o Slint mostra como `Image`.
//!
//! # O que entra
//!
//! O pacote não conhece o CAD: recebe primitivas já prontas, em coordenadas do desenho
//! (`f64`, `y` para cima).
//!
//! - [`Segmento2D`]: dois pontos, a cor RGBA e a **espessura em pixels** (do alvo). Os tipos de
//!   linha (tracejado, eixo) já chegam como segmentos curtos; as curvas, ligadas em retas.
//! - [`Triangulo2D`]: três pontos e a cor (hachura sólida, preenchimento do texto, marcadores).
//! - [`Camada2D`]: um grupo de segmentos e triângulos desenhado numa ordem (triângulos, depois
//!   segmentos) e com uma opacidade (a camada esmaecida).
//! - [`Cena2D`]: as camadas **estáticas** (a vista gerada e o desenho livre, que só mudam quando o
//!   modelo muda) e as **dinâmicas** (grade, seleção, marcador da captura, elástico, prévia, caixa
//!   de seleção, alças, refeitas a cada quadro, poucas dezenas de itens).
//! - [`Janela2D`]: o centro, as unidades do desenho por pixel e a cor do fundo (o papel).
//!
//! # Como desenha
//!
//! - **Suavização.** O alvo é multiamostrado (4x, para as bordas dos triângulos) e cada segmento
//!   é um retângulo esticado em torno dele cujo fragmento calcula a **distância ao segmento**:
//!   a borda sai com cobertura fracionária, as pontas são redondas e a espessura é a pedida em
//!   pixels, com o mínimo [`LARGURA_MINIMA_PX`] (a linha fina nunca some). Um segmento de
//!   comprimento zero é um ponto redondo (a grade e os marcadores usam).
//! - **Desempenho.** As camadas estáticas viram buffers da GPU **uma vez por geração**
//!   ([`Cena2D::geracao`]); pan, zoom e redimensionamento só trocam o uniforme (e o alvo).
//!   Os buffers são reaproveitados (só crescem) e as camadas dinâmicas reescrevem os mesmos
//!   buffers a cada quadro. Cada segmento custa 24 bytes na GPU e um triângulo 36.
//! - **Precisão.** Os vértices vão em `f32` **relativos a uma origem** (o centro da caixa da
//!   cena estática; o centro da janela, nas dinâmicas), então nada tremeu em obra grande. Com
//!   zoom muito grande sobre um desenho muito comprido (mais de uns 10 milhões de pixels entre as
//!   pontas de um segmento) a reta perde precisão no `f32` da GPU; o desenho do CAD (mm, até
//!   centenas de metros) não chega perto.
//! - **Alvo.** A textura de cor é `Rgba8Unorm` com `RENDER_ATTACHMENT`, `TEXTURE_BINDING` e
//!   `COPY_SRC` (a mesma do 3D): o Slint a mostra e os testes a leem de volta. O mesmo objeto é
//!   devolvido a cada quadro do mesmo tamanho.
//!
//! O pacote continua sem `unsafe` e sem janela.

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};

use crate::gpu::{FORMATO_COR, ImagemCor};

/// Espessura mínima de uma linha, em pixels do alvo: abaixo disso a linha fica fraca demais para
/// ler (uma linha fina de 0,1 pixel some no monitor).
pub const LARGURA_MINIMA_PX: f32 = 1.0;
/// Espessura máxima, em pixels (um valor absurdo não vira uma faixa pela tela).
pub const LARGURA_MAXIMA_PX: f32 = 64.0;
/// Amostras por pixel do alvo.
const AMOSTRAS: u32 = 4;
/// A cor do fundo padrão: o papel `#fffdf8` do design.
pub const FUNDO_PAPEL: [u8; 4] = [0xff, 0xfd, 0xf8, 0xff];

/// Um segmento, em coordenadas do desenho.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segmento2D {
    pub a: [f64; 2],
    pub b: [f64; 2],
    /// RGBA, alfa direto (não pré-multiplicado).
    pub cor: [u8; 4],
    /// Espessura em pixels do alvo (limitada de [`LARGURA_MINIMA_PX`] a [`LARGURA_MAXIMA_PX`]).
    pub largura_px: f32,
}

/// Um triângulo cheio, em coordenadas do desenho.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Triangulo2D {
    pub pontos: [[f64; 2]; 3],
    pub cor: [u8; 4],
}

/// Um grupo de primitivas desenhado junto: primeiro os triângulos, depois os segmentos.
#[derive(Clone, Debug, PartialEq)]
pub struct Camada2D {
    pub triangulos: Vec<Triangulo2D>,
    pub segmentos: Vec<Segmento2D>,
    /// Multiplica o alfa de tudo na camada (1 = como veio; menos, esmaecida).
    pub opacidade: f32,
}

impl Default for Camada2D {
    fn default() -> Self {
        Camada2D::nova()
    }
}

impl Camada2D {
    /// Camada vazia, opaca.
    pub fn nova() -> Self {
        Camada2D {
            triangulos: Vec::new(),
            segmentos: Vec::new(),
            opacidade: 1.0,
        }
    }

    pub fn esta_vazia(&self) -> bool {
        self.triangulos.is_empty() && self.segmentos.is_empty()
    }

    /// Soma um segmento.
    pub fn segmento(&mut self, a: [f64; 2], b: [f64; 2], cor: [u8; 4], largura_px: f32) {
        self.segmentos.push(Segmento2D {
            a,
            b,
            cor,
            largura_px,
        });
    }

    /// Soma um triângulo.
    pub fn triangulo(&mut self, pontos: [[f64; 2]; 3], cor: [u8; 4]) {
        self.triangulos.push(Triangulo2D { pontos, cor });
    }

    /// A caixa `(mínimo, máximo)` de todos os pontos finitos; `None` se não há nenhum.
    pub fn caixa(&self) -> Option<([f64; 2], [f64; 2])> {
        let mut caixa: Option<([f64; 2], [f64; 2])> = None;
        let mut somar = |p: [f64; 2]| {
            if !(p[0].is_finite() && p[1].is_finite()) {
                return;
            }
            match &mut caixa {
                None => caixa = Some((p, p)),
                Some((mn, mx)) => {
                    mn[0] = mn[0].min(p[0]);
                    mn[1] = mn[1].min(p[1]);
                    mx[0] = mx[0].max(p[0]);
                    mx[1] = mx[1].max(p[1]);
                }
            }
        };
        for s in &self.segmentos {
            somar(s.a);
            somar(s.b);
        }
        for t in &self.triangulos {
            for p in t.pontos {
                somar(p);
            }
        }
        caixa
    }
}

/// Tudo o que um quadro desenha.
#[derive(Clone, Debug)]
pub struct Cena2D {
    /// Muda quando [`estatica`](Self::estatica) muda: enquanto for igual à do quadro anterior, as
    /// camadas estáticas **não são lidas nem reenviadas** à GPU. Quem monta a cena sobe o número
    /// a cada vez que refaz as camadas estáticas.
    pub geracao: u64,
    /// As camadas que só mudam com o modelo (de trás para a frente).
    pub estatica: Arc<Vec<Camada2D>>,
    /// As camadas refeitas a cada quadro, desenhadas por cima das estáticas.
    pub dinamica: Vec<Camada2D>,
}

impl Cena2D {
    /// Cena vazia (geração 0).
    pub fn vazia() -> Self {
        Cena2D {
            geracao: 0,
            estatica: Arc::new(Vec::new()),
            dinamica: Vec::new(),
        }
    }
}

/// O que a janela mostra do desenho.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Janela2D {
    /// O ponto do desenho no centro do alvo.
    pub centro: [f64; 2],
    /// Unidades do desenho por pixel (o inverso do zoom). Precisa ser finita e positiva.
    pub unidades_por_pixel: f64,
    /// A cor de fundo, RGBA.
    pub fundo: [u8; 4],
}

impl Janela2D {
    /// Janela sobre o papel.
    pub fn nova(centro: [f64; 2], unidades_por_pixel: f64) -> Self {
        Janela2D {
            centro,
            unidades_por_pixel,
            fundo: FUNDO_PAPEL,
        }
    }
}

/// O que o renderizador fez (para os testes e as medidas).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Estatisticas2D {
    /// Quantas vezes as camadas estáticas subiram para a GPU.
    pub envios_da_estatica: u64,
    /// Segmentos e triângulos das camadas estáticas na GPU.
    pub segmentos_estaticos: usize,
    pub triangulos_estaticos: usize,
    /// Segmentos e triângulos das camadas dinâmicas do último quadro.
    pub segmentos_dinamicos: usize,
    pub triangulos_dinamicos: usize,
    /// Quadros desenhados.
    pub quadros: u64,
    /// Bytes de buffers reservados na GPU (vértices e instâncias).
    pub bytes_na_gpu: u64,
    /// Algo não coube no maior buffer que a placa aceita e foi cortado.
    pub cortado: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globais {
    tamanho: [f32; 2],
    pixels_por_unidade: f32,
    sobra: f32,
    deslocamento: [f32; 2],
    sobra2: [f32; 2],
}

/// Um segmento na GPU (24 bytes).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct InstanciaSegmento {
    a: [f32; 2],
    b: [f32; 2],
    cor: [u8; 4],
    largura: f32,
}

/// Um vértice de triângulo na GPU (12 bytes).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct VerticeTriangulo {
    pos: [f32; 2],
    cor: [u8; 4],
}

/// Um buffer que só cresce (dobrando): o quadro seguinte escreve nos mesmos bytes.
struct BufferCrescente {
    buffer: Option<wgpu::Buffer>,
    capacidade: u64,
    uso: wgpu::BufferUsages,
    nome: &'static str,
}

impl BufferCrescente {
    fn novo(nome: &'static str, uso: wgpu::BufferUsages) -> Self {
        BufferCrescente {
            buffer: None,
            capacidade: 0,
            uso: uso | wgpu::BufferUsages::COPY_DST,
            nome,
        }
    }

    /// Escreve `dados` (cresce se não cabe). Devolve `true` se criou um buffer novo.
    fn escrever(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, dados: &[u8]) {
        if dados.is_empty() {
            return;
        }
        let preciso = dados.len() as u64;
        if self.buffer.is_none() || preciso > self.capacidade {
            let mut nova = self.capacidade.max(256);
            while nova < preciso {
                nova *= 2;
            }
            // Não pede mais do que a placa aceita.
            nova = nova.min(device.limits().max_buffer_size).max(preciso);
            self.buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(self.nome),
                size: nova,
                usage: self.uso,
                mapped_at_creation: false,
            }));
            self.capacidade = nova;
        }
        if let Some(b) = &self.buffer {
            queue.write_buffer(b, 0, dados);
        }
    }
}

/// Os buffers de uma camada na GPU.
struct Lote {
    triangulos: BufferCrescente,
    segmentos: BufferCrescente,
    n_vertices: u32,
    n_segmentos: u32,
}

impl Lote {
    fn novo() -> Self {
        Lote {
            triangulos: BufferCrescente::novo("2d triângulos", wgpu::BufferUsages::VERTEX),
            segmentos: BufferCrescente::novo("2d segmentos", wgpu::BufferUsages::VERTEX),
            n_vertices: 0,
            n_segmentos: 0,
        }
    }

    fn bytes(&self) -> u64 {
        self.triangulos.capacidade + self.segmentos.capacidade
    }
}

/// Um conjunto de lotes com o uniforme da origem dele.
struct Conjunto {
    lotes: Vec<Lote>,
    uniforme: wgpu::Buffer,
    grupo: wgpu::BindGroup,
    origem: [f64; 2],
}

struct Alvo {
    largura: u32,
    altura: u32,
    cor: wgpu::Texture,
    multiamostrada: wgpu::Texture,
}

/// O renderizador 2D. Ver o [módulo](self).
pub struct Renderizador2D {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline_triangulos: wgpu::RenderPipeline,
    pipeline_segmentos: wgpu::RenderPipeline,
    estatica: Conjunto,
    dinamica: Conjunto,
    /// A geração das camadas estáticas que estão na GPU (`None`: nenhuma ainda).
    geracao: Option<u64>,
    alvo: Option<Alvo>,
    estatisticas: Estatisticas2D,
    limite_de_buffer: u64,
    // Rascunhos reaproveitados (nenhuma alocação por quadro depois do primeiro).
    rascunho_segmentos: Vec<InstanciaSegmento>,
    rascunho_vertices: Vec<VerticeTriangulo>,
}

fn cor_com_opacidade(cor: [u8; 4], opacidade: f32) -> [u8; 4] {
    if opacidade >= 1.0 {
        return cor;
    }
    let o = if opacidade.is_finite() {
        opacidade.clamp(0.0, 1.0)
    } else {
        1.0
    };
    [
        cor[0],
        cor[1],
        cor[2],
        (f32::from(cor[3]) * o).round() as u8,
    ]
}

fn relativo(p: [f64; 2], origem: [f64; 2]) -> [f32; 2] {
    [(p[0] - origem[0]) as f32, (p[1] - origem[1]) as f32]
}

fn finito2(p: [f64; 2]) -> bool {
    p[0].is_finite() && p[1].is_finite()
}

impl Renderizador2D {
    /// Cria o renderizador sobre um dispositivo já existente.
    pub fn novo(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let device = device.clone();
        let queue = queue.clone();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("desenho2d"),
            source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(include_str!(
                "desenho2d.wgsl"
            ))),
        });
        let layout_grupo = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("2d globais"),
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
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("2d"),
            bind_group_layouts: &[Some(&layout_grupo)],
            immediate_size: 0,
        });
        let atrib_seg =
            wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Unorm8x4, 3 => Float32];
        let atrib_tri = wgpu::vertex_attr_array![0 => Float32x2, 1 => Unorm8x4];
        let multiamostra = wgpu::MultisampleState {
            count: AMOSTRAS,
            mask: !0,
            alpha_to_coverage_enabled: false,
        };
        let alvo_de_cor = [Some(wgpu::ColorTargetState {
            format: FORMATO_COR,
            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        })];
        let pipeline_segmentos = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("2d segmentos"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_segmento"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<InstanciaSegmento>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &atrib_seg,
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_segmento"),
                compilation_options: Default::default(),
                targets: &alvo_de_cor,
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: multiamostra,
            multiview_mask: None,
            cache: None,
        });
        let pipeline_triangulos = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("2d triângulos"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_triangulo"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<VerticeTriangulo>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &atrib_tri,
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_triangulo"),
                compilation_options: Default::default(),
                targets: &alvo_de_cor,
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: multiamostra,
            multiview_mask: None,
            cache: None,
        });
        let conjunto = |nome: &'static str| {
            let uniforme = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(nome),
                size: std::mem::size_of::<Globais>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let grupo = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(nome),
                layout: &layout_grupo,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforme.as_entire_binding(),
                }],
            });
            Conjunto {
                lotes: Vec::new(),
                uniforme,
                grupo,
                origem: [0.0, 0.0],
            }
        };
        let limite_de_buffer = device.limits().max_buffer_size;
        Renderizador2D {
            estatica: conjunto("2d estática"),
            dinamica: conjunto("2d dinâmica"),
            device,
            queue,
            pipeline_triangulos,
            pipeline_segmentos,
            geracao: None,
            alvo: None,
            estatisticas: Estatisticas2D::default(),
            limite_de_buffer,
            rascunho_segmentos: Vec::new(),
            rascunho_vertices: Vec::new(),
        }
    }

    /// O que o renderizador fez até agora.
    pub fn estatisticas(&self) -> Estatisticas2D {
        let mut e = self.estatisticas;
        e.bytes_na_gpu = self
            .estatica
            .lotes
            .iter()
            .chain(&self.dinamica.lotes)
            .map(Lote::bytes)
            .sum();
        e
    }

    /// O tamanho do alvo do último quadro.
    pub fn tamanho(&self) -> Option<(u32, u32)> {
        self.alvo.as_ref().map(|a| (a.largura, a.altura))
    }

    /// Solta o alvo (a textura e a multiamostrada) e as camadas estáticas da GPU; o próximo quadro
    /// as refaz. Para quando a aba some e a memória faz falta.
    pub fn liberar(&mut self) {
        self.alvo = None;
        self.estatica.lotes.clear();
        self.geracao = None;
    }

    fn garantir_alvo(&mut self, largura: u32, altura: u32) {
        let limite = self.device.limits().max_texture_dimension_2d;
        let (largura, altura) = (largura.clamp(1, limite), altura.clamp(1, limite));
        if let Some(a) = &self.alvo
            && a.largura == largura
            && a.altura == altura
        {
            return;
        }
        let tamanho = wgpu::Extent3d {
            width: largura,
            height: altura,
            depth_or_array_layers: 1,
        };
        let cor = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("2d cor"),
            size: tamanho,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMATO_COR,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let multiamostrada = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("2d multiamostrada"),
            size: tamanho,
            mip_level_count: 1,
            sample_count: AMOSTRAS,
            dimension: wgpu::TextureDimension::D2,
            format: FORMATO_COR,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        self.alvo = Some(Alvo {
            largura,
            altura,
            cor,
            multiamostrada,
        });
    }

    /// Sobe as camadas para os lotes do conjunto (`estatico` escolhe qual), relativas à origem.
    /// Devolve `(segmentos, triângulos)` enviados.
    fn enviar(&mut self, estatico: bool, camadas: &[Camada2D], origem: [f64; 2]) -> (usize, usize) {
        let max_seg =
            (self.limite_de_buffer / std::mem::size_of::<InstanciaSegmento>() as u64) as usize;
        let max_tri =
            (self.limite_de_buffer / std::mem::size_of::<VerticeTriangulo>() as u64) as usize;
        let mut cortado = false;
        let (mut total_seg, mut total_tri) = (0usize, 0usize);
        let mut segmentos = std::mem::take(&mut self.rascunho_segmentos);
        let mut vertices = std::mem::take(&mut self.rascunho_vertices);
        let device = self.device.clone();
        let queue = self.queue.clone();
        let conjunto = if estatico {
            &mut self.estatica
        } else {
            &mut self.dinamica
        };
        conjunto.origem = origem;
        if conjunto.lotes.len() > camadas.len() {
            conjunto.lotes.truncate(camadas.len());
        }
        while conjunto.lotes.len() < camadas.len() {
            conjunto.lotes.push(Lote::novo());
        }
        for (camada, lote) in camadas.iter().zip(conjunto.lotes.iter_mut()) {
            segmentos.clear();
            vertices.clear();
            let opac = camada.opacidade;
            for s in &camada.segmentos {
                if !(finito2(s.a) && finito2(s.b)) {
                    continue;
                }
                if segmentos.len() >= max_seg {
                    cortado = true;
                    break;
                }
                let largura = if s.largura_px.is_finite() {
                    s.largura_px.clamp(LARGURA_MINIMA_PX, LARGURA_MAXIMA_PX)
                } else {
                    LARGURA_MINIMA_PX
                };
                segmentos.push(InstanciaSegmento {
                    a: relativo(s.a, origem),
                    b: relativo(s.b, origem),
                    cor: cor_com_opacidade(s.cor, opac),
                    largura,
                });
            }
            for t in &camada.triangulos {
                if !t.pontos.iter().all(|p| finito2(*p)) {
                    continue;
                }
                if vertices.len() + 3 > max_tri {
                    cortado = true;
                    break;
                }
                let cor = cor_com_opacidade(t.cor, opac);
                for p in t.pontos {
                    vertices.push(VerticeTriangulo {
                        pos: relativo(p, origem),
                        cor,
                    });
                }
            }
            lote.n_segmentos = segmentos.len() as u32;
            lote.n_vertices = vertices.len() as u32;
            lote.segmentos
                .escrever(&device, &queue, bytemuck::cast_slice(&segmentos));
            lote.triangulos
                .escrever(&device, &queue, bytemuck::cast_slice(&vertices));
            total_seg += segmentos.len();
            total_tri += vertices.len() / 3;
        }
        self.rascunho_segmentos = segmentos;
        self.rascunho_vertices = vertices;
        if cortado {
            self.estatisticas.cortado = true;
        }
        (total_seg, total_tri)
    }

    fn escrever_globais(&self, conjunto: &Conjunto, janela: &Janela2D, largura: u32, altura: u32) {
        let u = janela.unidades_por_pixel;
        let pixels_por_unidade = 1.0 / u;
        let g = Globais {
            tamanho: [largura as f32, altura as f32],
            pixels_por_unidade: pixels_por_unidade as f32,
            sobra: 0.0,
            deslocamento: [
                ((conjunto.origem[0] - janela.centro[0]) * pixels_por_unidade) as f32,
                ((conjunto.origem[1] - janela.centro[1]) * pixels_por_unidade) as f32,
            ],
            sobra2: [0.0, 0.0],
        };
        self.queue
            .write_buffer(&conjunto.uniforme, 0, bytemuck::bytes_of(&g));
    }

    /// Desenha um quadro `largura × altura` e devolve a textura de cor (a mesma a cada chamada com
    /// o mesmo tamanho). As camadas estáticas só sobem para a GPU quando a geração da cena muda.
    ///
    /// Uma janela com `unidades_por_pixel` que não é finita e positiva desenha só o fundo.
    pub fn desenhar(
        &mut self,
        cena: &Cena2D,
        janela: &Janela2D,
        largura: u32,
        altura: u32,
    ) -> wgpu::Texture {
        self.garantir_alvo(largura, altura);
        let valida = janela.unidades_por_pixel.is_finite()
            && janela.unidades_por_pixel > 0.0
            && finito2(janela.centro);
        if valida {
            if self.geracao != Some(cena.geracao) {
                let mut caixa: Option<([f64; 2], [f64; 2])> = None;
                for c in cena.estatica.iter() {
                    if let Some((mn, mx)) = c.caixa() {
                        caixa = Some(match caixa {
                            None => (mn, mx),
                            Some((a, b)) => (
                                [a[0].min(mn[0]), a[1].min(mn[1])],
                                [b[0].max(mx[0]), b[1].max(mx[1])],
                            ),
                        });
                    }
                }
                let origem = caixa.map_or([0.0, 0.0], |(mn, mx)| {
                    [(mn[0] + mx[0]) / 2.0, (mn[1] + mx[1]) / 2.0]
                });
                self.estatisticas.cortado = false;
                let (s, t) = self.enviar(true, &cena.estatica, origem);
                self.estatisticas.segmentos_estaticos = s;
                self.estatisticas.triangulos_estaticos = t;
                self.estatisticas.envios_da_estatica += 1;
                self.geracao = Some(cena.geracao);
            }
            let (s, t) = self.enviar(false, &cena.dinamica, janela.centro);
            self.estatisticas.segmentos_dinamicos = s;
            self.estatisticas.triangulos_dinamicos = t;
            // O tamanho de verdade do alvo (limitado pela placa).
            let (largura, altura) = self.tamanho().unwrap_or((1, 1));
            self.escrever_globais(&self.estatica, janela, largura, altura);
            self.escrever_globais(&self.dinamica, janela, largura, altura);
        }
        let Some(alvo) = &self.alvo else {
            unreachable!("o alvo foi criado acima")
        };
        let vista_cor = alvo
            .cor
            .create_view(&wgpu::TextureViewDescriptor::default());
        let vista_ms = alvo
            .multiamostrada
            .create_view(&wgpu::TextureViewDescriptor::default());
        let fundo = wgpu::Color {
            r: f64::from(janela.fundo[0]) / 255.0,
            g: f64::from(janela.fundo[1]) / 255.0,
            b: f64::from(janela.fundo[2]) / 255.0,
            a: f64::from(janela.fundo[3]) / 255.0,
        };
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("desenho2d"),
            });
        {
            let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("desenho2d"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &vista_ms,
                    resolve_target: Some(&vista_cor),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(fundo),
                        store: wgpu::StoreOp::Discard,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if valida {
                for conjunto in [&self.estatica, &self.dinamica] {
                    p.set_bind_group(0, &conjunto.grupo, &[]);
                    for lote in &conjunto.lotes {
                        if lote.n_vertices > 0
                            && let Some(b) = &lote.triangulos.buffer
                        {
                            p.set_pipeline(&self.pipeline_triangulos);
                            p.set_vertex_buffer(0, b.slice(..));
                            p.draw(0..lote.n_vertices, 0..1);
                        }
                        if lote.n_segmentos > 0
                            && let Some(b) = &lote.segmentos.buffer
                        {
                            p.set_pipeline(&self.pipeline_segmentos);
                            p.set_vertex_buffer(0, b.slice(..));
                            p.draw(0..6, 0..lote.n_segmentos);
                        }
                    }
                }
            }
        }
        self.queue.submit(Some(enc.finish()));
        self.estatisticas.quadros += 1;
        alvo.cor.clone()
    }

    /// Lê de volta a textura do último quadro (para os testes e as capturas). Bloqueia até a GPU
    /// terminar.
    pub fn ler_imagem_cor(&self) -> Option<ImagemCor> {
        let a = self.alvo.as_ref()?;
        let dados = crate::leitura::ler_regiao(
            &self.device,
            &self.queue,
            &a.cor,
            4,
            0,
            0,
            a.largura,
            a.altura,
        )
        .ok()?;
        Some(ImagemCor {
            largura: a.largura,
            altura: a.altura,
            dados,
        })
    }
}
