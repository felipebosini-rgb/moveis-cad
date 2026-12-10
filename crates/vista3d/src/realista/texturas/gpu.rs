//! Geração das texturas na **GPU**, só com passes de fragmento (sem compute nem buffers de
//! armazenamento, como o dispositivo do Slint exige). O shader é `gerador.wgsl` e a receita é a do
//! gerador de referência em Rust ([`super::geradas`]).
//!
//! Para cada textura procedural, nesta ordem, num único comando:
//!
//! 1. **gerar**: um passe com dois alvos, a cor sRGB com a rugosidade no alfa (nível 0 da camada de
//!    cor) e a altura em ponto fixo de 24 bits (um alvo auxiliar RGBA8, reaproveitado);
//! 2. **normal**: um passe que lê as alturas (diferenças centrais com volta, a textura repete) e
//!    grava o nível 0 da camada de normais;
//! 3. **mipmaps**: um passe por nível e camada, média 2x2 (cor em luz linear: amostrar sRGB e
//!    gravar em sRGB converte sozinho; normais renormalizadas). Depois de **todos** os níveis 0, e
//!    nível por nível: cada passe lê o array inteiro (vista `D2Array` do nível anterior, a camada
//!    num uniforme, `textureLoad`), o que funciona também no backend GL/WebGL2 do wgpu.
//!
//! As fotos do catálogo sobem o nível 0 (já reamostrado na CPU) e também ganham os mipmaps aqui; o
//! relevo de uma foto (se ela tem) sobe para a camada de normais e segue os mesmos passes.
//! Nada fica na CPU além do que o chamador já tinha; o determinismo é o do driver (mesma GPU e
//! mesmo driver dão os mesmos bytes; entre GPUs não se exige igualdade de bytes).
//!
//! Memória transitória: o alvo auxiliar das alturas (`lado²` × 4 bytes, 16 MiB a 2048) existe só
//! durante a geração.

use bytemuck::{Pod, Zeroable};
use modelo::PadraoMaterial;
use wgpu::util::DeviceExt as _;

use super::geradas::{cor_de, par_f32, tamanho_do_ladrilho, tamanho_padrao_mm};
use super::imagem::ImagemRgba8;
use super::mips::niveis_da_cadeia;

/// Formato dos arrays de cor (cor sRGB e rugosidade no alfa) e de normais.
pub const FORMATO_COR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
pub const FORMATO_NORMAL: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Formato do alvo auxiliar das alturas (24 bits em ponto fixo nos canais r, g, b).
const FORMATO_ALTURA: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Os parâmetros de um padrão para o shader (o mesmo layout de `Parametros` no WGSL).
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct ParametrosGpu {
    /// x: tipo (0 madeira, 1 pedra, 2 ladrilho, 3 concreto, 4 metal escovado, 5 laminado);
    /// y: lado; z: semente; w: reservado.
    pub a: [u32; 4],
    /// xy: tamanho físico coberto (mm); zw: tamanho do texel (mm).
    pub tam: [f32; 4],
    pub cor0: [f32; 4],
    pub cor1: [f32; 4],
    pub cor2: [f32; 4],
    pub p0: [f32; 4],
    pub p1: [f32; 4],
    pub p2: [f32; 4],
}

fn rgba(c: [f32; 3]) -> [f32; 4] {
    [c[0], c[1], c[2], 1.0]
}

/// Traduz um padrão para os parâmetros do shader, com as mesmas faixas e valores derivados do
/// gerador de referência (`lado` é uma potência de dois entre `LADO_MINIMO` e `LADO_MAXIMO`).
pub fn parametros(padrao: &PadraoMaterial, lado: u32) -> ParametrosGpu {
    let tam = tamanho_padrao_mm(padrao);
    let texel = [tam[0] / lado as f32, tam[1] / lado as f32];
    let mut p = ParametrosGpu::zeroed();
    p.a[1] = lado;
    p.tam = [tam[0], tam[1], texel[0], texel[1]];
    match padrao {
        PadraoMaterial::Madeira {
            cor_clara,
            cor_escura,
            espacamento_mm,
            semente,
        } => {
            let esp = *espacamento_mm as f32;
            let espacamento = if esp.is_finite() {
                esp.clamp(1.0, 200.0)
            } else {
                6.0
            };
            let aneis = (tam[1] / espacamento).round().max(1.0);
            let max_celulas = (lado / 3).max(2);
            let fibras_v = ((tam[1] / (espacamento * 0.4)).round() as u32).clamp(4, max_celulas);
            let poros_v = (lado * 2 / 5).max(8);
            p.a[0] = 0;
            p.a[2] = *semente;
            p.cor0 = rgba(cor_de(*cor_clara));
            p.cor1 = rgba(cor_de(*cor_escura));
            p.p0 = [aneis, fibras_v as f32, poros_v as f32, 0.0];
        }
        PadraoMaterial::Pedra {
            cor_base,
            cor_clara,
            cor_escura,
            grao_mm,
            semente,
        } => {
            let g = *grao_mm as f32;
            let grao = if g.is_finite() {
                g.clamp(0.5, 100.0)
            } else {
                3.0
            };
            let maximo = (lado / 3).max(4);
            let celulas = ((tam[0] / grao).round() as u32).clamp(4, maximo);
            let finas = (celulas * 3).min(maximo);
            p.a[0] = 1;
            p.a[2] = *semente;
            p.cor0 = rgba(cor_de(*cor_base));
            p.cor1 = rgba(cor_de(*cor_clara));
            p.cor2 = rgba(cor_de(*cor_escura));
            p.p0 = [celulas as f32, finas as f32, 0.0, 0.0];
        }
        PadraoMaterial::Azulejo {
            cor_peca,
            cor_rejunte,
            peca_mm,
            rejunte_mm,
            semente,
        } => ladrilho(
            &mut p,
            (cor_de(*cor_peca), cor_de(*cor_rejunte)),
            (par_f32(*peca_mm), *rejunte_mm as f32),
            (0.035, 0.015, 0.55),
            *semente,
            lado,
        ),
        PadraoMaterial::Piso {
            cor,
            cor_junta,
            peca_mm,
            junta_mm,
            semente,
        } => ladrilho(
            &mut p,
            (cor_de(*cor), cor_de(*cor_junta)),
            (par_f32(*peca_mm), *junta_mm as f32),
            (0.05, 0.05, 0.8),
            *semente,
            lado,
        ),
        PadraoMaterial::Concreto { cor, semente } => {
            p.a[0] = 3;
            p.a[2] = *semente;
            p.cor0 = rgba(cor_de(*cor));
            p.p0[0] = (lado / 3).max(8) as f32;
        }
        PadraoMaterial::MetalEscovado { cor, semente } => {
            p.a[0] = 4;
            p.a[2] = *semente;
            p.cor0 = rgba(cor_de(*cor));
            p.p0 = [
                (lado * 3 / 5).max(8) as f32,
                (lado / 4).max(8) as f32,
                0.0,
                0.0,
            ];
        }
        PadraoMaterial::Laminado { cor, semente } => {
            p.a[0] = 5;
            p.a[2] = *semente;
            p.cor0 = rgba(cor_de(*cor));
        }
    }
    p
}

/// Ladrilho (azulejo e piso): `(cor da peça, cor da junta)`, `(peça em mm, junta em mm)` e
/// `(variação entre peças, manchas, rugosidade da peça)`.
fn ladrilho(
    p: &mut ParametrosGpu,
    (cor_peca, cor_junta): ([f32; 3], [f32; 3]),
    (peca_mm, junta_mm): ([f32; 2], f32),
    (variacao, manchas, rug_peca): (f32, f32, f32),
    semente: u32,
    lado: u32,
) {
    let (tam, (nx, ny, passo_mm)) = tamanho_do_ladrilho(peca_mm, junta_mm);
    let junta = if junta_mm.is_finite() {
        junta_mm.clamp(0.0, 50.0)
    } else {
        0.0
    };
    let texel = (tam[0] / lado as f32).max(tam[1] / lado as f32);
    p.a[0] = 2;
    p.a[2] = semente;
    p.cor0 = rgba(cor_peca);
    p.cor1 = rgba(cor_junta);
    p.p0 = [nx as f32, ny as f32, passo_mm[0], passo_mm[1]];
    p.p1 = [junta, texel, variacao, manchas];
    p.p2 = [rug_peca, 0.0, 0.0, 0.0];
}

/// O que gerar numa camada.
pub enum Tarefa<'a> {
    /// Padrão procedural: gera cor (camada `cor`) e normal (camada `normal`).
    Gerada {
        padrao: &'a PadraoMaterial,
        cor: u32,
        normal: u32,
    },
    /// Foto já reamostrada para `lado × lado` (RGBA8 sRGB, rugosidade no alfa) na camada `cor`.
    /// Com `relevo` (a imagem já reamostrada e a camada de normais), o relevo também vai para a GPU
    /// e ganha os mipmaps dela.
    Foto {
        imagem: &'a ImagemRgba8,
        cor: u32,
        relevo: Option<(&'a ImagemRgba8, u32)>,
    },
}

/// Os pipelines do gerador (criados uma vez por dispositivo, na primeira textura).
pub struct GeradorGpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    layout_gerar: wgpu::BindGroupLayout,
    layout_normal: wgpu::BindGroupLayout,
    layout_mip: wgpu::BindGroupLayout,
    pipeline_gerar: wgpu::RenderPipeline,
    pipeline_normal: wgpu::RenderPipeline,
    pipeline_mip_cor: wgpu::RenderPipeline,
    pipeline_mip_normal: wgpu::RenderPipeline,
}

impl GeradorGpu {
    pub fn novo(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("realista gerador de texturas"),
            source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(include_str!(
                "gerador.wgsl"
            ))),
        });
        let uniforme = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let textura = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = |nome: &str, entradas: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(nome),
                entries: entradas,
            })
        };
        let layout_gerar = layout("gerador gerar", &[uniforme(0)]);
        let layout_normal = layout("gerador normal", &[uniforme(0), textura(1)]);
        // O passe de mip lê o array inteiro (binding 2) e a camada vem num uniforme (binding 3).
        let textura_array = wgpu::BindGroupLayoutEntry {
            binding: 2,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2Array,
                multisampled: false,
            },
            count: None,
        };
        let layout_mip = layout("gerador mip", &[textura_array, uniforme(3)]);
        let pipeline = |nome: &str,
                        layout: &wgpu::BindGroupLayout,
                        fs: &str,
                        alvos: &[wgpu::TextureFormat]| {
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(nome),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            });
            let alvos: Vec<Option<wgpu::ColorTargetState>> = alvos
                .iter()
                .map(|f| {
                    Some(wgpu::ColorTargetState {
                        format: *f,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })
                })
                .collect();
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(nome),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_tela"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &alvos,
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        GeradorGpu {
            device: device.clone(),
            queue: queue.clone(),
            pipeline_gerar: pipeline(
                "gerador gerar",
                &layout_gerar,
                "fs_gerar",
                &[FORMATO_COR, FORMATO_ALTURA],
            ),
            pipeline_normal: pipeline(
                "gerador normal",
                &layout_normal,
                "fs_normal",
                &[FORMATO_NORMAL],
            ),
            pipeline_mip_cor: pipeline(
                "gerador mip cor",
                &layout_mip,
                "fs_mip_cor",
                &[FORMATO_COR],
            ),
            pipeline_mip_normal: pipeline(
                "gerador mip normal",
                &layout_mip,
                "fs_mip_normal",
                &[FORMATO_NORMAL],
            ),
            layout_gerar,
            layout_normal,
            layout_mip,
        }
    }

    /// Preenche as camadas (todos os níveis) dos arrays `cor` e `normal` (de `lado × lado`, com a
    /// cadeia completa de mipmaps e `RENDER_ATTACHMENT`) e envia o comando.
    pub fn preencher(
        &self,
        cor: &wgpu::Texture,
        normal: &wgpu::Texture,
        lado: u32,
        tarefas: &[Tarefa<'_>],
    ) {
        let niveis = niveis_da_cadeia(lado);
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("realista texturas"),
            });
        let altura = tarefas
            .iter()
            .any(|t| matches!(t, Tarefa::Gerada { .. }))
            .then(|| {
                self.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("gerador alturas (transitória)"),
                    size: wgpu::Extent3d {
                        width: lado,
                        height: lado,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: FORMATO_ALTURA,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
            });
        let vista = |t: &wgpu::Texture, camada: u32, nivel: u32| {
            t.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_mip_level: nivel,
                mip_level_count: Some(1),
                base_array_layer: camada,
                array_layer_count: Some(1),
                ..Default::default()
            })
        };
        let vista_altura = altura
            .as_ref()
            .map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        for tarefa in tarefas {
            match tarefa {
                Tarefa::Gerada {
                    padrao,
                    cor: c,
                    normal: n,
                } => {
                    let (Some(altura), Some(vista_altura)) = (&altura, &vista_altura) else {
                        continue;
                    };
                    let _ = altura;
                    let par = self
                        .device
                        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("realista gerador parametros"),
                            contents: bytemuck::bytes_of(&parametros(padrao, lado)),
                            usage: wgpu::BufferUsages::UNIFORM,
                        });
                    let g_gerar = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("gerador gerar"),
                        layout: &self.layout_gerar,
                        entries: &[wgpu::BindGroupEntry {
                            binding: 0,
                            resource: par.as_entire_binding(),
                        }],
                    });
                    let v_cor = vista(cor, *c, 0);
                    passe(
                        &mut enc,
                        "gerar",
                        &[&v_cor, vista_altura],
                        &self.pipeline_gerar,
                        &g_gerar,
                    );
                    let g_normal = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("gerador normal"),
                        layout: &self.layout_normal,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: par.as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::TextureView(vista_altura),
                            },
                        ],
                    });
                    let v_normal = vista(normal, *n, 0);
                    passe(
                        &mut enc,
                        "normal",
                        &[&v_normal],
                        &self.pipeline_normal,
                        &g_normal,
                    );
                }
                Tarefa::Foto {
                    imagem,
                    cor: c,
                    relevo,
                } => {
                    self.queue.write_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: cor,
                            mip_level: 0,
                            origin: wgpu::Origin3d { x: 0, y: 0, z: *c },
                            aspect: wgpu::TextureAspect::All,
                        },
                        &imagem.dados,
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
                    if let Some((rel, n)) = relevo {
                        self.queue.write_texture(
                            wgpu::TexelCopyTextureInfo {
                                texture: normal,
                                mip_level: 0,
                                origin: wgpu::Origin3d { x: 0, y: 0, z: *n },
                                aspect: wgpu::TextureAspect::All,
                            },
                            &rel.dados,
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
                    }
                }
            }
        }
        // Mipmaps, **nível por nível** (e dentro dele camada por camada): cada passe lê o nível
        // `n - 1` do array inteiro, então todas as camadas já têm de ter o nível `n - 1` pronto.
        let mut camadas_cor = Vec::new();
        let mut camadas_normal = Vec::new();
        for tarefa in tarefas {
            match tarefa {
                Tarefa::Gerada {
                    cor: c, normal: n, ..
                } => {
                    camadas_cor.push(self.uniforme_da_camada(*c));
                    camadas_normal.push(self.uniforme_da_camada(*n));
                }
                Tarefa::Foto { cor: c, relevo, .. } => {
                    camadas_cor.push(self.uniforme_da_camada(*c));
                    if let Some((_, n)) = relevo {
                        camadas_normal.push(self.uniforme_da_camada(*n));
                    }
                }
            }
        }
        for nivel in 1..niveis {
            self.mips(
                &mut enc,
                normal,
                &camadas_normal,
                nivel,
                &self.pipeline_mip_normal,
                &vista,
            );
            self.mips(
                &mut enc,
                cor,
                &camadas_cor,
                nivel,
                &self.pipeline_mip_cor,
                &vista,
            );
        }
        self.queue.submit([enc.finish()]);
    }

    /// O uniforme que diz ao passe de mip qual camada reduzir.
    fn uniforme_da_camada(&self, camada: u32) -> (u32, wgpu::Buffer) {
        let b = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("gerador mip camada"),
                contents: bytemuck::bytes_of(&[camada, 0u32, 0, 0]),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        (camada, b)
    }

    /// O nível `nivel` das `camadas` de um array, a partir do nível `nivel - 1`.
    ///
    /// A origem é uma vista `D2Array` do array **inteiro** (todas as camadas, só o nível
    /// `nivel - 1`) e a camada vai num uniforme: a vista de uma camada só de um array não existe no
    /// backend GL/WebGL2 do wgpu. O destino é a vista de uma camada e um nível (o nível `nivel`,
    /// que a origem não inclui: sem laço de realimentação).
    fn mips(
        &self,
        enc: &mut wgpu::CommandEncoder,
        textura: &wgpu::Texture,
        camadas: &[(u32, wgpu::Buffer)],
        nivel: u32,
        pipeline: &wgpu::RenderPipeline,
        vista: &dyn Fn(&wgpu::Texture, u32, u32) -> wgpu::TextureView,
    ) {
        if camadas.is_empty() {
            return;
        }
        let origem = textura.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            base_mip_level: nivel - 1,
            mip_level_count: Some(1),
            base_array_layer: 0,
            array_layer_count: None,
            ..Default::default()
        });
        for (camada, uniforme) in camadas {
            let destino = vista(textura, *camada, nivel);
            let g = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("gerador mip"),
                layout: &self.layout_mip,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&origem),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: uniforme.as_entire_binding(),
                    },
                ],
            });
            passe(enc, "mip", &[&destino], pipeline, &g);
        }
    }
}

/// Um passe de tela cheia com os alvos dados (sem limpar: o triângulo cobre tudo).
fn passe(
    enc: &mut wgpu::CommandEncoder,
    nome: &str,
    alvos: &[&wgpu::TextureView],
    pipeline: &wgpu::RenderPipeline,
    grupo: &wgpu::BindGroup,
) {
    let anexos: Vec<Option<wgpu::RenderPassColorAttachment>> = alvos
        .iter()
        .map(|v| {
            Some(wgpu::RenderPassColorAttachment {
                view: v,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })
        })
        .collect();
    let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(nome),
        color_attachments: &anexos,
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    p.set_pipeline(pipeline);
    p.set_bind_group(0, grupo, &[]);
    p.draw(0..3, 0..1);
}
