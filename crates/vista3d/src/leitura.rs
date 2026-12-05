//! Leitura de uma região de uma textura para a CPU (bloqueia a thread que chama até terminar, mas
//! sem segurar a trava do dispositivo: ver o laço de espera).

/// Copia a região `(x, y, largura × altura)` de `textura` (nível 0, camada 0) para a CPU e devolve
/// as linhas seguidas, sem o preenchimento de alinhamento da cópia. `bytes_por_pixel` é o do
/// formato da textura (que precisa ter `COPY_SRC`). Erro se o mapeamento do buffer falhar.
#[allow(clippy::too_many_arguments)]
pub(crate) fn ler_regiao(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textura: &wgpu::Texture,
    bytes_por_pixel: u32,
    x: u32,
    y: u32,
    largura: u32,
    altura: u32,
) -> Result<Vec<u8>, String> {
    let linha = largura * bytes_por_pixel;
    let alinhada =
        linha.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("leitura"),
        size: u64::from(alinhada) * u64::from(altura),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("leitura"),
    });
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: textura,
            mip_level: 0,
            origin: wgpu::Origin3d { x, y, z: 0 },
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(alinhada),
                rows_per_image: Some(altura),
            },
        },
        wgpu::Extent3d {
            width: largura,
            height: altura,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(enc.finish()));
    let (tx, rx) = std::sync::mpsc::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    esperar_o_mapeamento(device, &rx)?;
    let vista = buffer
        .slice(..)
        .get_mapped_range()
        .map_err(|e| e.to_string())?;
    let mut saida = Vec::with_capacity((linha * altura) as usize);
    for l in 0..altura as usize {
        let ini = l * alinhada as usize;
        saida.extend_from_slice(&vista[ini..ini + linha as usize]);
    }
    drop(vista);
    buffer.unmap();
    Ok(saida)
}

/// Copia `bytes` do começo de `origem` (que precisa ter `COPY_SRC`) para a CPU. Bloqueia a thread
/// que chama até terminar (ver [`ler_regiao`]).
pub(crate) fn ler_buffer(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    origem: &wgpu::Buffer,
    bytes: u64,
) -> Result<Vec<u8>, String> {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("leitura de buffer"),
        size: bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("leitura de buffer"),
    });
    enc.copy_buffer_to_buffer(origem, 0, &buffer, 0, bytes);
    queue.submit(Some(enc.finish()));
    let (tx, rx) = std::sync::mpsc::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    esperar_o_mapeamento(device, &rx)?;
    let vista = buffer
        .slice(..)
        .get_mapped_range()
        .map_err(|e| e.to_string())?;
    let saida = vista.to_vec();
    drop(vista);
    buffer.unmap();
    Ok(saida)
}

/// Espera o mapeamento de `buffer` (já pedido com `map_async`, cujo resultado chega em `rx`) sem
/// segurar a trava do dispositivo.
fn esperar_o_mapeamento(
    device: &wgpu::Device,
    rx: &std::sync::mpsc::Receiver<Result<(), wgpu::BufferAsyncError>>,
) -> Result<(), String> {
    let mut voltas = 0u32;
    loop {
        let _ = device.poll(wgpu::PollType::Poll);
        match rx.try_recv() {
            Ok(Ok(())) => break,
            Ok(Err(e)) => return Err(e.to_string()),
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                return Err("a leitura da GPU não terminou".to_string());
            }
        }
        // Uma leitura curta (a seleção por clique) termina em microssegundos: cede a vez; uma
        // longa dorme 1 ms entre as consultas.
        voltas = voltas.saturating_add(1);
        if voltas < 64 {
            std::thread::yield_now();
        } else {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    Ok(())
}
