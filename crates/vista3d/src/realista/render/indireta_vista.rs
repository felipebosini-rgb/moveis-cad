//! A **luz indireta progressiva** na vista Realista (B2).
//!
//! Com a opção ligada e a câmera parada, o ambiente da fase A (SH × `intensidade_ceu` e a cubemap
//! especular) dá lugar ao `ceu_visivel` e à `indireta` que o compute traça na GPU, acumulados
//! quadro a quadro até o teto de amostras. Em movimento a vista é a fase A de sempre.
//!
//! # O que acontece em cada quadro (câmera parada)
//!
//! 1. A **chave do quadro** (câmera, sol, céu, luzes, cena, tamanho, opções) mudou? Então o quadro
//!    reinicia: desenha a fase A duas vezes até antes do vidro (cache **A**, com o ambiente, e
//!    cache **B**, sem os dois termos de ambiente), grava o G-buffer (normal, rugosidade, albedo,
//!    metálico) e zera o acumulador. Senão, esses passos são pulados.
//! 2. Soma algumas amostras ao acumulador (as que cabem em ~30 ms, medidas na GPU).
//! 3. **Compõe** (`compor.wgsl`): `B + exposição × (ceu_visivel + indireta) × albedo`, misturado
//!    com A por `min(1, amostras / 8)` (sem salto de brilho quando a câmera para).
//! 4. Desenha o vidro por cima, a curva de tom e o passe final, como na fase A.
//!
//! Espelho planar e céu ficam com a fase A. O vidro é o da fase A (a luz indireta que passa por
//! ele fica para o B3).
//!
//! # Quando a luz indireta não vale
//!
//! [`decidir`] é uma função pura: placa sem compute, modo de compatibilidade, BVH que não coube na
//! placa (nem com níveis de detalhe) ou que não saiu. Nesses casos a vista continua como a fase A,
//! e o motivo vai para [`EstadoDaIndireta::Indisponivel`] (e para os avisos).

use super::*;
use crate::realista::indireta::gpu::{
    AcumuladorGpu, BvhNaGpu, CaminhoGpu, ConfigGpu, ErroDeEnvio, FontesNaGpu, GBufferGpu,
    LimitesDeEnvio, Primario,
};
use crate::realista::indireta::{
    FontesDeLuz, LARGURA_DO_CEU, OpcoesBvh, OpcoesCaminho, ReconstrutorDaBvh,
};
use crate::simplificacao::NiveisDaCena;

/// Tempo de GPU por quadro para a luz indireta (ms).
pub const ORCAMENTO_MS: f64 = 30.0;
/// Máximo de amostras somadas num quadro.
pub const PASSADAS_MAXIMAS_POR_QUADRO: u32 = 64;
/// Amostras para a luz indireta tomar o lugar da fase A por inteiro (mistura no tempo).
pub const AMOSTRAS_DA_MISTURA: u32 = 8;
/// Formato do G-buffer.
const FORMATO_GBUFFER: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Bytes por pixel dos alvos da luz indireta: os dois caches (HDR) e os dois G-buffers (16F x 4).
const BYTES_POR_PIXEL_DOS_ALVOS: u64 = 4 * 8;

/// O peso da luz indireta na imagem (`min(1, amostras / 8)`).
pub fn peso_da_mistura(amostras: u32) -> f32 {
    (amostras as f32 / AMOSTRAS_DA_MISTURA as f32).min(1.0)
}

/// Quantas amostras somar neste quadro: as que cabem em [`ORCAMENTO_MS`] segundo o custo medido
/// por amostra (`None` = ainda não medido: 1), no mínimo 1 e sem passar do que falta para o teto.
pub fn passadas_do_quadro(ms_por_passada: Option<f64>, restantes: u32) -> u32 {
    let cabem = match ms_por_passada {
        Some(ms) if ms.is_finite() && ms > 0.0 => (ORCAMENTO_MS / ms).floor() as u32,
        _ => 1,
    };
    cabem.clamp(1, PASSADAS_MAXIMAS_POR_QUADRO).min(restantes)
}

/// Em que pé está a BVH da cena na GPU.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FaseDaBvh {
    Ausente,
    Montando,
    Pronta,
    /// Não saiu ou não coube: o motivo, para o aviso.
    Indisponivel(String),
}

/// O que fazer quando a BVH da cena não cabe nos buffers da placa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeNaoCouber {
    /// Refaz com os níveis de detalhe das decorações pesadas (menos triângulos).
    RefazerComNiveis,
    Desistir,
}

/// A primeira tentativa usa a malha completa; se não coube e há níveis ainda não usados, tenta com
/// eles; senão desiste.
pub fn se_nao_couber(niveis_disponiveis: bool, ja_com_niveis: bool) -> SeNaoCouber {
    if niveis_disponiveis && !ja_com_niveis {
        SeNaoCouber::RefazerComNiveis
    } else {
        SeNaoCouber::Desistir
    }
}

/// O estado da luz indireta, para a interface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EstadoDaIndireta {
    /// Opção desligada (ou fora da vista: imagem final e exportação).
    Desligada,
    /// A BVH ainda está sendo montada.
    MontandoBvh,
    /// Câmera em movimento: a fase A.
    EmMovimento,
    Acumulando {
        amostras: u32,
        maximo: u32,
    },
    Completa {
        amostras: u32,
    },
    /// Ligada, mas esta placa ou esta cena não a permite (o motivo, em português).
    Indisponivel(String),
}

impl EstadoDaIndireta {
    /// Vale a pena pedir outro quadro agora.
    pub fn pede_novo_quadro(&self) -> bool {
        matches!(
            self,
            EstadoDaIndireta::MontandoBvh | EstadoDaIndireta::Acumulando { .. }
        )
    }
}

/// Entrada de [`decidir`].
#[derive(Clone, Debug)]
pub struct EntradaDaDecisao {
    pub luz_indireta: bool,
    /// A placa tem compute (e os limites que a luz indireta pede).
    pub compute: bool,
    pub compativel: bool,
    /// Vista de navegação: um quadro só (sem acúmulo subpixel), sem janela, não é imagem final.
    pub so_vista: bool,
    pub camera_parada: bool,
    pub bvh: FaseDaBvh,
    pub amostras: u32,
    pub maximo: u32,
}

/// Decide o estado (função pura; os testes cobrem cada ramo).
pub fn decidir(e: &EntradaDaDecisao) -> EstadoDaIndireta {
    if !e.luz_indireta || !e.so_vista {
        return EstadoDaIndireta::Desligada;
    }
    if !e.compute {
        return EstadoDaIndireta::Indisponivel(
            "a placa não tem compute (ou os limites dela são pequenos demais)".into(),
        );
    }
    if e.compativel {
        return EstadoDaIndireta::Indisponivel("o modo de compatibilidade está ligado".into());
    }
    match &e.bvh {
        FaseDaBvh::Indisponivel(m) => return EstadoDaIndireta::Indisponivel(m.clone()),
        FaseDaBvh::Ausente | FaseDaBvh::Montando => return EstadoDaIndireta::MontandoBvh,
        FaseDaBvh::Pronta => {}
    }
    if !e.camera_parada {
        return EstadoDaIndireta::EmMovimento;
    }
    if e.amostras >= e.maximo {
        return EstadoDaIndireta::Completa {
            amostras: e.amostras,
        };
    }
    EstadoDaIndireta::Acumulando {
        amostras: e.amostras,
        maximo: e.maximo,
    }
}

/// Alvos de tela da luz indireta.
pub(in crate::realista) struct AlvosIndireta {
    pub largura: u32,
    pub altura: u32,
    pub cache_a: wgpu::Texture,
    pub cache_b: wgpu::Texture,
    /// (normal, rugosidade).
    pub gb_a: wgpu::Texture,
    /// (albedo, metálico).
    pub gb_b: wgpu::Texture,
}

struct PipelineCompor {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    uniformes: wgpu::Buffer,
}

/// Tudo da luz indireta que o renderizador guarda entre quadros.
pub(in crate::realista) struct RecursosIndireta {
    reconstrutor: ReconstrutorDaBvh,
    caminho: Option<Result<CaminhoGpu, String>>,
    cena_da_bvh: Option<usize>,
    com_niveis: bool,
    pub niveis: Option<Arc<NiveisDaCena>>,
    bvh: Option<BvhNaGpu>,
    pub fase: FaseDaBvh,
    fontes: Option<FontesNaGpu>,
    pub acc: Option<AcumuladorGpu>,
    pub alvos: Option<AlvosIndireta>,
    pub pipeline_gbuffer: Option<wgpu::RenderPipeline>,
    compor: Option<PipelineCompor>,
    chave: Option<u64>,
    passadas_do_ultimo_lote: u32,
    pub camera_parada: bool,
    pub estado: EstadoDaIndireta,
    /// Aviso já dado (não repete a cada quadro).
    aviso_dado: Option<String>,
}

impl Default for RecursosIndireta {
    fn default() -> Self {
        RecursosIndireta {
            reconstrutor: ReconstrutorDaBvh::default(),
            caminho: None,
            cena_da_bvh: None,
            com_niveis: false,
            niveis: None,
            bvh: None,
            fase: FaseDaBvh::Ausente,
            fontes: None,
            acc: None,
            alvos: None,
            pipeline_gbuffer: None,
            compor: None,
            chave: None,
            passadas_do_ultimo_lote: 1,
            camera_parada: false,
            estado: EstadoDaIndireta::Desligada,
            aviso_dado: None,
        }
    }
}

impl RecursosIndireta {
    /// Solta o que ocupa GPU (a opção foi desligada, ou o renderizador liberou os alvos).
    pub fn liberar(&mut self) {
        self.reconstrutor.cancelar();
        self.cena_da_bvh = None;
        self.com_niveis = false;
        self.bvh = None;
        self.fase = FaseDaBvh::Ausente;
        self.fontes = None;
        self.acc = None;
        self.alvos = None;
        self.chave = None;
        self.estado = EstadoDaIndireta::Desligada;
    }

    /// Bytes de GPU da luz indireta (BVH, fontes, acumulador, caches e G-buffer).
    pub fn bytes(&self) -> u64 {
        let alvos = self.alvos.as_ref().map_or(0, |a| {
            u64::from(a.largura) * u64::from(a.altura) * BYTES_POR_PIXEL_DOS_ALVOS
        });
        self.bvh.as_ref().map_or(0, |b| b.bytes)
            + self.fontes.as_ref().map_or(0, FontesNaGpu::bytes)
            + self.acc.as_ref().map_or(0, AcumuladorGpu::bytes)
            + alvos
    }

    /// Amostras já somadas.
    pub fn amostras(&self) -> u32 {
        self.acc.as_ref().map_or(0, |a| a.amostras)
    }
}

/// O que o desenho do quadro faz com a luz indireta.
pub(in crate::realista) struct PlanoIndireta {
    /// Refaz os caches, o G-buffer e zera o acumulador.
    pub reiniciar: bool,
    pub passadas: u32,
}

fn chave_do_quadro(
    g0: &GlobaisRealista,
    c: &ContextoRealista<'_>,
    cena: usize,
    maximo: u32,
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytemuck::bytes_of(g0).hash(&mut h);
    cena.hash(&mut h);
    (c.largura, c.altura, maximo).hash(&mut h);
    // As luzes não estão nos globais (vão por textura).
    format!("{:?}", c.opcoes.luzes).hash(&mut h);
    c.opcoes.luz_indireta.hash(&mut h);
    h.finish()
}

impl RenderRealista {
    /// A câmera parou (`true`) ou está se movendo. A luz indireta só acumula parada.
    pub fn definir_camera_parada(&mut self, parada: bool) {
        self.indireta.camera_parada = parada;
    }

    /// Os níveis de detalhe que a BVH usa se a malha completa não couber na placa.
    pub fn definir_niveis_da_bvh(&mut self, niveis: Arc<NiveisDaCena>) {
        self.indireta.niveis = Some(niveis);
    }

    /// O estado da luz indireta no último quadro.
    pub fn estado_da_indireta(&self) -> &EstadoDaIndireta {
        &self.indireta.estado
    }

    /// A interface deve pedir outro quadro (a BVH está saindo ou a acumulação continua).
    pub fn pede_novo_quadro(&self) -> bool {
        self.indireta.estado.pede_novo_quadro()
    }

    /// Amostras por pixel acumuladas.
    pub fn amostras_indiretas(&self) -> u32 {
        self.indireta.amostras()
    }

    /// Tempo, em ms, da última leva de amostras na GPU.
    pub fn ultima_duracao_da_indireta_ms(&self) -> Option<f64> {
        match self.indireta.caminho.as_ref() {
            Some(Ok(c)) => Some(c.ultima_duracao_ms()),
            _ => None,
        }
    }

    /// A soma que o acumulador da luz indireta tem agora (bloqueia até a GPU terminar). Para os
    /// testes e a bancada.
    pub fn ler_acumulador_indireta(
        &self,
    ) -> Option<crate::realista::indireta::gpu::LeituraDoAcumulador> {
        self.indireta
            .acc
            .as_ref()?
            .ler(&self.device, &self.queue)
            .ok()
    }

    pub(super) fn bytes_da_indireta(&self) -> u64 {
        self.indireta.bytes()
    }

    fn avisar_uma_vez(&mut self, r: &mut RecursosIndireta, motivo: &str) {
        if r.aviso_dado.as_deref() != Some(motivo) {
            r.aviso_dado = Some(motivo.to_string());
            self.avisos
                .push(format!("A luz indireta não está disponível: {motivo}."));
        }
    }

    /// Cuida da BVH da cena: pede, recebe, sobe para a GPU, refaz com níveis se não couber.
    fn tratar_bvh(&mut self, r: &mut RecursosIndireta) {
        let Some(cena) = self.cena_atual.clone() else {
            return;
        };
        let id = Arc::as_ptr(&cena) as usize;
        if r.cena_da_bvh != Some(id) {
            r.cena_da_bvh = Some(id);
            r.com_niveis = false;
            r.bvh = None;
            r.chave = None;
            r.fase = FaseDaBvh::Montando;
            r.reconstrutor
                .pedir(cena.clone(), None, OpcoesBvh::default());
            return;
        }
        if r.fase != FaseDaBvh::Montando {
            return;
        }
        let ocupado = r.reconstrutor.ocupado();
        if let Some(bvh) = r.reconstrutor.receber() {
            let limites = LimitesDeEnvio::do_dispositivo(&self.device);
            match BvhNaGpu::enviar(&self.device, &bvh, limites) {
                Ok(g) => {
                    r.bvh = Some(g);
                    r.fase = FaseDaBvh::Pronta;
                    r.chave = None;
                }
                Err(e @ ErroDeEnvio::NaoCabe { .. }) => {
                    match se_nao_couber(r.niveis.is_some(), r.com_niveis) {
                        SeNaoCouber::RefazerComNiveis => {
                            r.com_niveis = true;
                            r.reconstrutor
                                .pedir(cena, r.niveis.clone(), OpcoesBvh::default());
                        }
                        SeNaoCouber::Desistir => {
                            r.fase = FaseDaBvh::Indisponivel(format!(
                                "a cena não cabe na memória da placa ({e})"
                            ));
                        }
                    }
                }
                Err(e) => r.fase = FaseDaBvh::Indisponivel(e.to_string()),
            }
        } else if !ocupado {
            r.fase = FaseDaBvh::Indisponivel("a BVH da cena não pôde ser montada".into());
        }
    }

    /// Decide o que o quadro faz com a luz indireta e prepara os recursos (BVH, fontes, alvos,
    /// acumulador). `None` = quadro da fase A.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn planejar_indireta(
        &mut self,
        r: &mut RecursosIndireta,
        c: &ContextoRealista<'_>,
        q: &QualidadeRealista,
        compativel: bool,
        n_amostras: u32,
        g0: &GlobaisRealista,
    ) -> Option<PlanoIndireta> {
        let so_vista = n_amostras == 1 && c.janela.is_none() && !q.imagem_final;
        if !c.opcoes.luz_indireta || !so_vista {
            if r.estado != EstadoDaIndireta::Desligada || r.bvh.is_some() {
                r.liberar();
            }
            return None;
        }
        let maximo = c
            .opcoes
            .amostras_indireta_maximas
            .clamp(1, super::super::opcoes::AMOSTRAS_INDIRETA_MAXIMAS);
        if self.capacidades.compute && !compativel {
            self.tratar_bvh(r);
        }
        let entrada = EntradaDaDecisao {
            luz_indireta: true,
            compute: self.capacidades.compute,
            compativel,
            so_vista,
            camera_parada: r.camera_parada,
            bvh: r.fase.clone(),
            amostras: r.amostras(),
            maximo,
        };
        r.estado = decidir(&entrada);
        if let EstadoDaIndireta::Indisponivel(m) = &r.estado.clone() {
            self.avisar_uma_vez(r, m);
            return None;
        }
        if !matches!(
            r.estado,
            EstadoDaIndireta::Acumulando { .. } | EstadoDaIndireta::Completa { .. }
        ) {
            return None;
        }

        // Pipelines (uma vez).
        if r.caminho.is_none() {
            r.caminho =
                Some(CaminhoGpu::novo(&self.device, &self.queue).map_err(|e| e.to_string()));
        }
        if let Some(Err(m)) = &r.caminho {
            let m = m.clone();
            r.fase = FaseDaBvh::Indisponivel(m.clone());
            r.estado = EstadoDaIndireta::Indisponivel(m.clone());
            self.avisar_uma_vez(r, &m);
            return None;
        }
        if r.pipeline_gbuffer.is_none() {
            r.pipeline_gbuffer = Some(self.criar_pipeline_do_gbuffer());
        }
        if r.compor.is_none() {
            r.compor = Some(self.criar_pipeline_de_compor());
        }
        // Alvos e acumulador no tamanho do quadro.
        if r.alvos
            .as_ref()
            .is_none_or(|a| (a.largura, a.altura) != (c.largura, c.altura))
        {
            r.alvos = Some(self.criar_alvos_da_indireta(c.largura, c.altura));
            r.acc = None;
            r.chave = None;
        }
        if r.acc.is_none() {
            let limites = LimitesDeEnvio::do_dispositivo(&self.device);
            match AcumuladorGpu::novo(&self.device, c.largura, c.altura, limites) {
                Ok(a) => r.acc = Some(a),
                Err(e) => {
                    let m = format!("o acumulador não cabe na placa ({e})");
                    r.fase = FaseDaBvh::Indisponivel(m.clone());
                    r.estado = EstadoDaIndireta::Indisponivel(m.clone());
                    self.avisar_uma_vez(r, &m);
                    return None;
                }
            }
        }
        let cena_id = r.cena_da_bvh.unwrap_or(0);
        let chave = chave_do_quadro(g0, c, cena_id, maximo);
        let reiniciar = r.chave != Some(chave);
        if reiniciar {
            r.chave = Some(chave);
            if let Some(acc) = r.acc.as_mut() {
                acc.zerar(&self.device, &self.queue);
            }
            let origem = r.bvh.as_ref().map_or(c.origem, |b| b.origem);
            let fontes = FontesDeLuz::de_opcoes(c.opcoes, origem, LARGURA_DO_CEU);
            r.fontes = Some(FontesNaGpu::enviar(&self.device, &fontes));
            r.passadas_do_ultimo_lote = 1;
        }
        let amostras = r.amostras();
        let ms_por_passada = match r.caminho.as_ref() {
            Some(Ok(cam)) if !reiniciar => {
                let ms = cam.ultima_duracao_ms();
                (ms > 0.0).then(|| ms / f64::from(r.passadas_do_ultimo_lote.max(1)))
            }
            _ => None,
        };
        let restantes = maximo.saturating_sub(amostras);
        let passadas = if restantes == 0 {
            0
        } else {
            passadas_do_quadro(ms_por_passada, restantes)
        };
        Some(PlanoIndireta {
            reiniciar,
            passadas,
        })
    }

    fn criar_alvos_da_indireta(&self, largura: u32, altura: u32) -> AlvosIndireta {
        let criar = |nome: &str, formato, extra: wgpu::TextureUsages| {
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
                usage: wgpu::TextureUsages::TEXTURE_BINDING | extra,
                view_formats: &[],
            })
        };
        AlvosIndireta {
            largura,
            altura,
            cache_a: criar(
                "indireta cache A",
                self.formato_hdr,
                wgpu::TextureUsages::COPY_DST,
            ),
            cache_b: criar(
                "indireta cache B",
                self.formato_hdr,
                wgpu::TextureUsages::COPY_DST,
            ),
            gb_a: criar(
                "indireta gbuffer a",
                FORMATO_GBUFFER,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            ),
            gb_b: criar(
                "indireta gbuffer b",
                FORMATO_GBUFFER,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            ),
        }
    }

    fn criar_pipeline_do_gbuffer(&self) -> wgpu::RenderPipeline {
        let atributos_vertice =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Unorm8x4, 3 => Uint32];
        let atributos_aparencia = wgpu::vertex_attr_array![4 => Uint32, 5 => Float32x2];
        let alvo = || {
            Some(wgpu::ColorTargetState {
                format: FORMATO_GBUFFER,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })
        };
        self.device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("realista gbuffer"),
                layout: Some(&self.layout_pipeline_cena),
                vertex: wgpu::VertexState {
                    module: &self.shader,
                    entry_point: Some("vs_principal"),
                    buffers: &[
                        Some(wgpu::VertexBufferLayout {
                            array_stride: std::mem::size_of::<crate::montagem::Vertice>() as u64,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &atributos_vertice,
                        }),
                        Some(wgpu::VertexBufferLayout {
                            array_stride: std::mem::size_of::<
                                crate::realista::materiais::DadosVertice,
                            >() as u64,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &atributos_aparencia,
                        }),
                    ],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &self.shader,
                    entry_point: Some("fs_gbuffer"),
                    compilation_options: Default::default(),
                    targets: &[alvo(), alvo()],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: FORMATO_PROFUNDIDADE,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
    }

    fn criar_pipeline_de_compor(&self) -> PipelineCompor {
        let modulo = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("realista compor"),
                source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(include_str!(
                    "../compor.wgsl"
                ))),
            });
        let tex = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = self
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("realista compor"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                    tex(1),
                    tex(2),
                    tex(3),
                    tex(4),
                    wgpu::BindGroupLayoutEntry {
                        binding: 5,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Storage { read_only: true },
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                ],
            });
        let pl = self
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("realista compor"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
        let pipeline = self
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("realista compor"),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &modulo,
                    entry_point: Some("vs_tela"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &modulo,
                    entry_point: Some("fs_compor"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: self.formato_hdr,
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
        let uniformes = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("realista compor uniformes"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        PipelineCompor {
            layout,
            pipeline,
            uniformes,
        }
    }

    /// Soma `plano.passadas` amostras ao acumulador, com o G-buffer deste quadro.
    pub(super) fn somar_amostras_indiretas(
        &self,
        r: &mut RecursosIndireta,
        c: &ContextoRealista<'_>,
        g0: &GlobaisRealista,
        v_prof: &wgpu::TextureView,
        passadas: u32,
    ) {
        if passadas == 0 {
            return;
        }
        let (Some(Ok(caminho)), Some(bvh), Some(fontes), Some(alvos)) = (
            r.caminho.as_ref(),
            r.bvh.as_ref(),
            r.fontes.as_ref(),
            r.alvos.as_ref(),
        ) else {
            return;
        };
        let Some(acc) = r.acc.as_mut() else {
            return;
        };
        let v_a = alvos
            .gb_a
            .create_view(&wgpu::TextureViewDescriptor::default());
        let v_b = alvos
            .gb_b
            .create_view(&wgpu::TextureViewDescriptor::default());
        let identidade = crate::matematica::IDENTIDADE;
        let vp = c.na_janela(
            &c.camera
                .matriz_visao_projecao_relativa(c.origem, c.aspecto()),
        );
        let g = GBufferGpu {
            profundidade: v_prof,
            normal_rugosidade: &v_a,
            base_metalico: &v_b,
            recorte_para_o_mundo: inversa(&vp).unwrap_or(identidade),
            origem_da_vista: c.origem,
            olho: [
                f64::from(g0.olho[0]),
                f64::from(g0.olho[1]),
                f64::from(g0.olho[2]),
            ],
            perspectiva: g0.olho[3] > 0.5,
            para_o_olho: [
                f64::from(g0.para_olho[0]),
                f64::from(g0.para_olho[1]),
                f64::from(g0.para_olho[2]),
            ],
        };
        let cfg = ConfigGpu {
            largura: c.largura,
            altura: c.altura,
            opcoes: OpcoesCaminho::default(),
            demodular: true,
        };
        if let Err(e) = caminho.acumular(bvh, fontes, acc, &cfg, &Primario::GBuffer(&g), passadas) {
            eprintln!("luz indireta: {e}");
            return;
        }
        r.passadas_do_ultimo_lote = passadas;
    }

    /// Escreve os parâmetros da composição e a desenha em `destino` (o HDR).
    pub(super) fn compor_indireta(
        &self,
        r: &RecursosIndireta,
        enc: &mut wgpu::CommandEncoder,
        destino: &wgpu::TextureView,
        v_prof: &wgpu::TextureView,
        exposicao: f32,
    ) {
        let (Some(pc), Some(alvos), Some(acc)) =
            (r.compor.as_ref(), r.alvos.as_ref(), r.acc.as_ref())
        else {
            return;
        };
        let amostras = acc.amostras;
        let params: [f32; 8] = [
            alvos.largura as f32,
            alvos.altura as f32,
            exposicao,
            peso_da_mistura(amostras),
            1.0 / amostras.max(1) as f32,
            1.0,
            0.0,
            0.0,
        ];
        self.queue
            .write_buffer(&pc.uniformes, 0, bytemuck::cast_slice(&params));
        let vista = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let (va, vb, vgb) = (
            vista(&alvos.cache_a),
            vista(&alvos.cache_b),
            vista(&alvos.gb_b),
        );
        let grupo = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("realista compor"),
            layout: &pc.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: pc.uniformes.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&va),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&vb),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(v_prof),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&vgb),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: acc.acc.as_entire_binding(),
                },
            ],
        });
        let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("compor luz indireta"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: destino,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        p.set_pipeline(&pc.pipeline);
        p.set_bind_group(0, &grupo, &[]);
        p.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn entrada() -> EntradaDaDecisao {
        EntradaDaDecisao {
            luz_indireta: true,
            compute: true,
            compativel: false,
            so_vista: true,
            camera_parada: true,
            bvh: FaseDaBvh::Pronta,
            amostras: 0,
            maximo: 1024,
        }
    }

    #[test]
    fn cada_ramo_da_decisao() {
        let e = entrada();
        assert_eq!(
            decidir(&e),
            EstadoDaIndireta::Acumulando {
                amostras: 0,
                maximo: 1024
            }
        );
        let desligada = |f: &dyn Fn(&mut EntradaDaDecisao)| {
            let mut x = e.clone();
            f(&mut x);
            decidir(&x)
        };
        assert_eq!(
            desligada(&|x| x.luz_indireta = false),
            EstadoDaIndireta::Desligada
        );
        // Imagem final, janela ou acúmulo subpixel: fora da vista, a opção não age.
        assert_eq!(
            desligada(&|x| x.so_vista = false),
            EstadoDaIndireta::Desligada
        );
        assert!(matches!(
            desligada(&|x| x.compute = false),
            EstadoDaIndireta::Indisponivel(_)
        ));
        assert!(matches!(
            desligada(&|x| x.compativel = true),
            EstadoDaIndireta::Indisponivel(_)
        ));
        assert_eq!(
            desligada(&|x| x.bvh = FaseDaBvh::Montando),
            EstadoDaIndireta::MontandoBvh
        );
        assert_eq!(
            desligada(&|x| x.bvh = FaseDaBvh::Ausente),
            EstadoDaIndireta::MontandoBvh
        );
        assert_eq!(
            desligada(&|x| x.bvh = FaseDaBvh::Indisponivel("x".into())),
            EstadoDaIndireta::Indisponivel("x".into())
        );
        assert_eq!(
            desligada(&|x| x.camera_parada = false),
            EstadoDaIndireta::EmMovimento
        );
        assert_eq!(
            desligada(&|x| x.amostras = 1024),
            EstadoDaIndireta::Completa { amostras: 1024 }
        );
    }

    #[test]
    fn so_acumulando_e_montando_pedem_quadro() {
        assert!(EstadoDaIndireta::MontandoBvh.pede_novo_quadro());
        assert!(
            EstadoDaIndireta::Acumulando {
                amostras: 1,
                maximo: 2
            }
            .pede_novo_quadro()
        );
        for e in [
            EstadoDaIndireta::Desligada,
            EstadoDaIndireta::EmMovimento,
            EstadoDaIndireta::Completa { amostras: 4 },
            EstadoDaIndireta::Indisponivel("x".into()),
        ] {
            assert!(!e.pede_novo_quadro(), "{e:?}");
        }
    }

    #[test]
    fn a_bvh_que_nao_cabe_tenta_os_niveis_uma_vez_e_depois_desiste() {
        assert_eq!(se_nao_couber(true, false), SeNaoCouber::RefazerComNiveis);
        assert_eq!(se_nao_couber(true, true), SeNaoCouber::Desistir);
        assert_eq!(se_nao_couber(false, false), SeNaoCouber::Desistir);
    }

    #[test]
    fn a_mistura_no_tempo_sobe_ate_8_amostras() {
        assert_eq!(peso_da_mistura(0), 0.0);
        assert_eq!(peso_da_mistura(4), 0.5);
        assert_eq!(peso_da_mistura(8), 1.0);
        assert_eq!(peso_da_mistura(1024), 1.0);
    }

    #[test]
    fn as_passadas_do_quadro_seguem_o_orcamento_e_o_teto() {
        assert_eq!(passadas_do_quadro(None, 1024), 1);
        assert_eq!(passadas_do_quadro(Some(3.0), 1024), 10);
        assert_eq!(passadas_do_quadro(Some(100.0), 1024), 1);
        assert_eq!(
            passadas_do_quadro(Some(0.01), 1024),
            PASSADAS_MAXIMAS_POR_QUADRO
        );
        assert_eq!(passadas_do_quadro(Some(1.0), 5), 5);
        assert_eq!(passadas_do_quadro(Some(f64::NAN), 9), 1);
        assert_eq!(passadas_do_quadro(Some(0.0), 9), 1);
    }
}
