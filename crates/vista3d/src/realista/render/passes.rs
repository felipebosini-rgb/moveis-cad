//! Os **passes para a IA** na GPU: um desenho só, sem luz, do mesmo quadro e da mesma câmera da
//! imagem final (mesma janela, sem deslocamento subpixel), em quatro alvos `Rgba8Unorm` (ver o
//! shader, `fs_passes`):
//!
//! | Alvo | Conteúdo |
//! |---|---|
//! | albedo | cor do material sem luz, com a textura, em sRGB |
//! | id | id do objeto, 24 bits (R o menos significativo) |
//! | normal | normal geométrica no espaço da imagem, `(n + 1) / 2` |
//! | extra | R, G = distância ao plano da câmera em mm (16 bits); B, A = aparência (16 bits) |
//!
//! Só passes de render (sem compute, sem armazenamento): vale no `downlevel_webgl2` (4 alvos de cor,
//! 16 bytes por amostra). Os alvos são criados no tamanho do quadro e **não entram** na conta de
//! [`MemoriaRealista`](crate::realista::MemoriaRealista) (a exportação estima a parte dela:
//! [`crate::exportacao`]); `liberar_alvos` os solta.

use super::*;
use crate::montagem::{DadosInstancia, Vertice};

/// Formato dos quatro alvos dos passes.
pub const FORMATO_PASSES: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Quantas linhas de cada vez a leitura dos passes traz para o processo.
pub const LINHAS_POR_FAIXA: u32 = 256;
/// Bytes por pixel dos quatro alvos mais a profundidade de 32 bits.
pub const BYTES_POR_PIXEL_DOS_PASSES: u64 = 4 * 4 + 4;

/// Os alvos dos passes, no tamanho de um quadro (ou bloco).
pub(super) struct AlvosPasses {
    pub largura: u32,
    pub altura: u32,
    albedo: wgpu::Texture,
    id: wgpu::Texture,
    normal: wgpu::Texture,
    extra: wgpu::Texture,
    profundidade: wgpu::Texture,
}

impl AlvosPasses {
    fn novo(device: &wgpu::Device, largura: u32, altura: u32) -> Self {
        let textura = |nome: &str, formato, uso| {
            device.create_texture(&wgpu::TextureDescriptor {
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
        let cor = |nome| {
            textura(
                nome,
                FORMATO_PASSES,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            )
        };
        AlvosPasses {
            largura,
            altura,
            albedo: cor("passes albedo"),
            id: cor("passes id"),
            normal: cor("passes normal"),
            extra: cor("passes profundidade e aparencia"),
            profundidade: textura(
                "passes zbuffer",
                FORMATO_PROFUNDIDADE,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            ),
        }
    }

    /// Bytes de GPU dos alvos.
    pub fn bytes(&self) -> u64 {
        u64::from(self.largura) * u64::from(self.altura) * BYTES_POR_PIXEL_DOS_PASSES
    }
}

/// O que os passes deram para uma região de um bloco: RGBA de 8 bits, linha por linha, de cima
/// para baixo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PassesBrutosDoBloco {
    pub largura: u32,
    pub altura: u32,
    pub albedo: Vec<u8>,
    pub id: Vec<u8>,
    pub normal: Vec<u8>,
    pub extra: Vec<u8>,
}

impl RenderRealista {
    /// Solta os alvos de tela (HDR, acúmulo, profundidade e GTAO). O próximo quadro os recria. Os
    /// passes não precisam deles (ver [`desenhar_passes`](Self::desenhar_passes)).
    pub fn soltar_alvos_de_tela(&mut self) {
        self.alvos = None;
    }

    /// Solta os alvos dos passes para a IA.
    pub fn soltar_alvos_dos_passes(&mut self) {
        self.alvos_passes = None;
    }

    /// Bytes de GPU dos alvos dos passes (zero se ainda não foram criados).
    pub fn memoria_dos_passes(&self) -> u64 {
        self.alvos_passes.as_ref().map_or(0, AlvosPasses::bytes)
    }

    fn criar_pipeline_dos_passes(&self) -> wgpu::RenderPipeline {
        let atributos_vertice =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Unorm8x4, 3 => Uint32];
        let atributos_aparencia = wgpu::vertex_attr_array![4 => Uint32, 5 => Float32x2];
        let alvo = || {
            Some(wgpu::ColorTargetState {
                format: FORMATO_PASSES,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })
        };
        self.device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("realista passes"),
                layout: Some(&self.layout_pipeline_cena),
                vertex: wgpu::VertexState {
                    module: &self.shader,
                    entry_point: Some("vs_passes"),
                    buffers: &[
                        Some(wgpu::VertexBufferLayout {
                            array_stride: std::mem::size_of::<Vertice>() as u64,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &atributos_vertice,
                        }),
                        Some(wgpu::VertexBufferLayout {
                            array_stride: std::mem::size_of::<DadosVertice>() as u64,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &atributos_aparencia,
                        }),
                    ],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &self.shader,
                    entry_point: Some("fs_passes"),
                    compilation_options: Default::default(),
                    targets: &[alvo(), alvo(), alvo(), alvo()],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: FORMATO_PROFUNDIDADE,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
    }

    fn criar_pipeline_dos_passes_instanciado(&self) -> wgpu::RenderPipeline {
        let atributos_vertice =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Unorm8x4, 3 => Uint32];
        let atributos_aparencia = wgpu::vertex_attr_array![4 => Uint32, 5 => Float32x2];
        let atributos_instancia = crate::gpu::atributos_instancia();
        let alvo = || {
            Some(wgpu::ColorTargetState {
                format: FORMATO_PASSES,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })
        };
        self.device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("realista passes instanciado"),
                layout: Some(&self.layout_pipeline_cena),
                vertex: wgpu::VertexState {
                    module: &self.shader,
                    entry_point: Some("vs_passes_instanciado"),
                    buffers: &[
                        Some(wgpu::VertexBufferLayout {
                            array_stride: std::mem::size_of::<Vertice>() as u64,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &atributos_vertice,
                        }),
                        Some(wgpu::VertexBufferLayout {
                            array_stride: std::mem::size_of::<DadosVertice>() as u64,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &atributos_aparencia,
                        }),
                        Some(wgpu::VertexBufferLayout {
                            array_stride: std::mem::size_of::<DadosInstancia>() as u64,
                            step_mode: wgpu::VertexStepMode::Instance,
                            attributes: &atributos_instancia,
                        }),
                    ],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &self.shader,
                    entry_point: Some("fs_passes"),
                    compilation_options: Default::default(),
                    targets: &[alvo(), alvo(), alvo(), alvo()],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: FORMATO_PROFUNDIDADE,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
    }

    /// Desenha os passes para a IA do **último quadro** (o contexto precisa ser o do último
    /// [`desenhar`](Self::desenhar): mesmo tamanho e mesma janela, ou dá erro) e devolve a região
    /// `(x, y, largura, altura)` do alvo lida de volta.
    ///
    /// Usa os uniformes do quadro (sem deslocamento subpixel): cada pixel é o centro do pixel da
    /// imagem, e a profundidade e os ids saem exatos (sem antisserrilhado).
    /// Desenha os passes uma vez e entrega a `regiao` em **faixas** de até [`LINHAS_POR_FAIXA`]
    /// linhas: `faixa(y, passes)` recebe o `y` da faixa dentro da região e os bytes dela e devolve
    /// `false` para parar (as faixas que faltam não são lidas). Assim a
    /// memória do processo guarda uma faixa por vez, não os quatro alvos inteiros.
    pub fn desenhar_passes(
        &mut self,
        c: &ContextoRealista<'_>,
        regiao: (u32, u32, u32, u32),
        faixa: &mut dyn FnMut(u32, PassesBrutosDoBloco) -> bool,
    ) -> Result<(), String> {
        let (largura, altura) = (c.largura.max(1), c.altura.max(1));
        if self.ultimo_quadro != Some((largura, altura, c.janela)) {
            return Err(
                "os passes precisam do mesmo contexto do último quadro desenhado".to_string(),
            );
        }
        let (rx, ry, rl, ra) = regiao;
        if rl == 0 || ra == 0 || rx + rl > largura || ry + ra > altura {
            return Err(format!(
                "região {rl}x{ra} em ({rx}, {ry}) fora do alvo de {largura}x{altura}"
            ));
        }
        if self
            .alvos_passes
            .as_ref()
            .is_none_or(|a| a.largura != largura || a.altura != altura)
        {
            self.alvos_passes = Some(AlvosPasses::novo(&self.device, largura, altura));
        }
        if self.pipeline_passes.is_none() {
            self.pipeline_passes = Some(self.criar_pipeline_dos_passes());
        }
        if self.pipeline_passes_instanciado.is_none() {
            self.pipeline_passes_instanciado = Some(self.criar_pipeline_dos_passes_instanciado());
        }
        let (Some(alvos), Some(pipeline), Some(pipeline_inst)) = (
            self.alvos_passes.as_ref(),
            self.pipeline_passes.as_ref(),
            self.pipeline_passes_instanciado.as_ref(),
        ) else {
            return Err("alvos dos passes indisponíveis".to_string());
        };
        // Os passes não leem o GTAO: o grupo de cena recebe um de 1 x 1 (a 4K, o de tela já pode ter
        // sido solto).
        let ao_vazio = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("realista ao dos passes (vazio)"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMATO_AO,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let v_ao = ao_vazio.create_view(&wgpu::TextureViewDescriptor::default());
        let grupo = self
            .criar_grupo_cena(&v_ao, &self.vista_espelho_vazio, &self.luzes.vistas(0))
            .ok_or("sem céu ou sombras: desenhe um quadro antes dos passes")?;
        let vista = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let (v_albedo, v_id, v_normal, v_extra, v_prof) = (
            vista(&alvos.albedo),
            vista(&alvos.id),
            vista(&alvos.normal),
            vista(&alvos.extra),
            vista(&alvos.profundidade),
        );
        fn anexo(
            v: &wgpu::TextureView,
            cor: wgpu::Color,
        ) -> Option<wgpu::RenderPassColorAttachment<'_>> {
            Some(wgpu::RenderPassColorAttachment {
                view: v,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(cor),
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })
        }
        let branco = wgpu::Color::WHITE;
        let zero = wgpu::Color::BLACK;
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("realista passes"),
            });
        {
            let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("passes"),
                color_attachments: &[
                    anexo(&v_albedo, branco),
                    anexo(&v_id, zero),
                    anexo(&v_normal, zero),
                    anexo(&v_extra, zero),
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &v_prof,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let plano_passes = c.layout.map(|l| {
                if c.opcoes.qualidade.recorte_pela_visao {
                    let vp = c.na_janela(
                        &c.camera
                            .matriz_visao_projecao_relativa(c.origem, c.aspecto()),
                    );
                    let v = crate::desenho::Volume::novo(
                        &vp,
                        c.origem,
                        crate::desenho::Planos::TODOS,
                        1.5,
                        largura.min(altura),
                    );
                    l.listar(&[], &|b| v.pode_ver(b))
                } else {
                    l.tudo()
                }
            });
            p.set_bind_group(0, &self.grupo_globais, &[]);
            p.set_bind_group(1, &grupo, &[]);
            if let Some(blocos) = c.geometria {
                let recursos = self.cena.as_ref().map_or(&[][..], |m| m.blocos.as_slice());
                p.set_pipeline(pipeline);
                // Sempre a malha completa (os passes são os dados exatos para a IA). O recorte
                // pela visão só deixa de fora o que a câmera não vê, sem mudar um byte.
                match plano_passes.as_ref() {
                    Some(plano) => {
                        // Um bloco só é religado quando muda (`None` = nada ligado, ou o último
                        // `ligar_bloco` falhou e deixou o vértice dele no passe).
                        let mut ligado = None;
                        for f in &plano.completo {
                            let (Some(bloco), Some(r)) =
                                (blocos.get(f.bloco as usize), recursos.get(f.bloco as usize))
                            else {
                                continue;
                            };
                            if ligado != Some(f.bloco) {
                                ligado = None;
                                if !super::ligar_bloco(&mut p, bloco, r, true) {
                                    continue;
                                }
                                ligado = Some(f.bloco);
                            }
                            p.draw(f.intervalo.clone(), 0..1);
                        }
                    }
                    None => {
                        for (bloco, r) in blocos.iter().zip(recursos) {
                            if super::ligar_bloco(&mut p, bloco, r, true) {
                                p.draw(0..bloco.n, 0..1);
                            }
                        }
                    }
                }
            }
            if !c.instanciados.is_empty() {
                let recursos_inst = self
                    .cena
                    .as_ref()
                    .map_or(&[][..], |m| m.instanciados.as_slice());
                p.set_pipeline(pipeline_inst);
                match plano_passes.as_ref() {
                    Some(plano) => {
                        for f in &plano.instancias {
                            let (Some(g), Some(recs)) = (
                                c.instanciados.get(f.grupo as usize),
                                recursos_inst.get(f.grupo as usize),
                            ) else {
                                continue;
                            };
                            p.set_vertex_buffer(2, g.instancias.slice(..));
                            for (bloco, r) in g.blocos.iter().zip(recs) {
                                if super::ligar_bloco(&mut p, bloco, r, true) {
                                    p.draw(0..bloco.n, f.instancias.clone());
                                }
                            }
                        }
                    }
                    None => {
                        for (g, recs) in c.instanciados.iter().zip(recursos_inst) {
                            if g.n_instancias == 0 {
                                continue;
                            }
                            p.set_vertex_buffer(2, g.instancias.slice(..));
                            for (bloco, r) in g.blocos.iter().zip(recs) {
                                if super::ligar_bloco(&mut p, bloco, r, true) {
                                    p.draw(0..bloco.n, 0..g.n_instancias);
                                }
                            }
                        }
                    }
                }
            }
        }
        self.queue.submit(Some(enc.finish()));
        let mut y = 0;
        while y < ra {
            let altura_da_faixa = LINHAS_POR_FAIXA.min(ra - y);
            let ler = |t: &wgpu::Texture| {
                crate::leitura::ler_regiao(
                    &self.device,
                    &self.queue,
                    t,
                    4,
                    rx,
                    ry + y,
                    rl,
                    altura_da_faixa,
                )
            };
            let continuar = faixa(
                y,
                PassesBrutosDoBloco {
                    largura: rl,
                    altura: altura_da_faixa,
                    albedo: ler(&alvos.albedo)?,
                    id: ler(&alvos.id)?,
                    normal: ler(&alvos.normal)?,
                    extra: ler(&alvos.extra)?,
                },
            );
            if !continuar {
                break;
            }
            y += altura_da_faixa;
        }
        Ok(())
    }
}
