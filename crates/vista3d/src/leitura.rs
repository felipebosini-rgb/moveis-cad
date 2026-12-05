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
    // Espera sem bloquear: `poll(wait_indefinitely)` segura o `snatchable_lock` do dispositivo
    // (leitura) durante toda a espera, e o `present` da superfície do Slint, que o pede para
    // escrita, ficaria parado até a GPU terminar (segundos num 4K numa integrada): a janela
    // congelaria. Com `poll(Poll)` o trava é solto entre as consultas. O resultado é o mesmo.
    // Atenção (wasm): `std::thread::sleep` entra em pânico no wasm32-unknown-unknown. Hoje nenhum
    // caminho do navegador chama `ler_regiao`; se um dia chamar, esta espera precisa de outra
    // forma (a leitura assíncrona do navegador).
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
