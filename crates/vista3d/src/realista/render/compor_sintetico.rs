//! A composição da luz indireta (`compor.wgsl`) rodando sobre **entradas montadas à mão**, sem
//! caminho de luz e sem ruído: o teste da reconstrução guiada da meia resolução (B3 desempenho 2)
//! põe um G-buffer com uma silhueta ou uma quina e um acumulador com um valor por objeto, e confere
//! que a luz de um objeto não passa para o outro, de modo exato. Usa o **mesmo pipeline e o mesmo
//! uniforme** da vista (`pipeline_de_compor`, `parametros_da_composicao`). Só com a feature
//! `exemplos` (testes e bancada).

use super::indireta_vista::{
    TOLERANCIA_DO_PLANO_EM_PIXELS, escrever_parametros_da_composicao, meia_para_f32,
    pipeline_de_compor,
};
use crate::matematica::Mat4;

/// O que a composição lê.
pub struct EntradaDaComposicao<'a> {
    pub largura: u32,
    pub altura: u32,
    /// Profundidade (NDC), `largura × altura`; 1 ou mais = céu.
    pub profundidade: &'a [f32],
    /// Normal (xyz) e rugosidade (w), por pixel.
    pub normal_rugosidade: &'a [[f32; 4]],
    /// Albedo (xyz) e metálico (w; -1 = espelho planar), por pixel.
    pub base_metalico: &'a [[f32; 4]],
    /// A fase A e a fase A sem ambiente, por pixel.
    pub cache_a: &'a [[f32; 4]],
    pub cache_b: &'a [[f32; 4]],
    /// O acumulador: 6 floats (indireta e céu visível, RGB) por pixel dele, linha a linha.
    pub acumulador: &'a [f32],
    /// Tamanho do acumulador (igual ao quadro com `meia = false`).
    pub largura_do_acumulador: u32,
    pub altura_do_acumulador: u32,
    pub meia: bool,
    pub amostras: u32,
    pub exposicao: f32,
    pub peso: f32,
    /// Recorte -> mundo relativo à origem da vista.
    pub recorte_para_o_mundo: Mat4,
}

/// Roda a composição e devolve o HDR (`[r, g, b, a]` por pixel, linha a linha).
pub fn compor_sintetico(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    e: &EntradaDaComposicao<'_>,
) -> Vec<[f32; 4]> {
    let tex = |nome: &str, formato, uso| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(nome),
            size: wgpu::Extent3d {
                width: e.largura,
                height: e.altura,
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
    let escrever = |t: &wgpu::Texture, bytes: &[u8], bytes_por_pixel: u32| {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: t,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(e.largura * bytes_por_pixel),
                rows_per_image: Some(e.altura),
            },
            wgpu::Extent3d {
                width: e.largura,
                height: e.altura,
                depth_or_array_layers: 1,
            },
        );
    };
    let uso = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
    let rgba32 = |nome: &str, dados: &[[f32; 4]]| {
        let t = tex(nome, wgpu::TextureFormat::Rgba32Float, uso);
        escrever(&t, bytemuck::cast_slice(dados), 16);
        t
    };
    // `R32Float` em vez de `Depth32Float` (a cópia da CPU para a profundidade é proibida); para a
    // composição, que só lê `.x`, é a mesma coisa.
    let prof = tex("sintetico profundidade", wgpu::TextureFormat::R32Float, uso);
    escrever(&prof, bytemuck::cast_slice(e.profundidade), 4);
    let normal = rgba32("sintetico normal", e.normal_rugosidade);
    let base = rgba32("sintetico base", e.base_metalico);
    let a = rgba32("sintetico cache a", e.cache_a);
    let b = rgba32("sintetico cache b", e.cache_b);
    let destino = tex(
        "sintetico hdr",
        wgpu::TextureFormat::Rgba16Float,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let acc = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sintetico acumulador"),
        size: (e.acumulador.len() * 4).max(16) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&acc, 0, bytemuck::cast_slice(e.acumulador));
    let pc = pipeline_de_compor(device, wgpu::TextureFormat::Rgba16Float);
    escrever_parametros_da_composicao(
        queue,
        &pc.uniformes,
        (e.largura, e.altura),
        (e.largura_do_acumulador, e.altura_do_acumulador),
        e.meia,
        e.exposicao,
        e.peso,
        e.amostras,
        TOLERANCIA_DO_PLANO_EM_PIXELS,
        &e.recorte_para_o_mundo,
    );
    let vista = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
    let (vp, vn, vb, va, vbb) = (
        vista(&prof),
        vista(&normal),
        vista(&base),
        vista(&a),
        vista(&b),
    );
    let grupo = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sintetico compor"),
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
                resource: wgpu::BindingResource::TextureView(&vbb),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&vp),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(&vb),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: acc.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::TextureView(&vn),
            },
        ],
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("sintetico compor"),
    });
    {
        let vd = vista(&destino);
        let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sintetico compor"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &vd,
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
    queue.submit(Some(enc.finish()));
    let bytes = crate::leitura::ler_regiao(device, queue, &destino, 8, 0, 0, e.largura, e.altura)
        .expect("leitura do HDR");
    bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|p| {
            std::array::from_fn(|i| meia_para_f32(u16::from_le_bytes([p[2 * i], p[2 * i + 1]])))
        })
        .collect()
}
