//! Leitura de uma região de uma textura para a CPU (bloqueia a thread que chama até terminar, mas
//! sem segurar a trava do dispositivo: ver o laço de espera). A espera tem prazo: uma GPU que não responde
//! vira erro, e a thread que pediu a leitura segue.

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// Quanto a leitura espera a GPU antes de desistir. A espera inclui o desenho que está na fila (uma exportação
/// grande em placa fraca leva muitos segundos), por isso o prazo é folgado: passando disso, a GPU não
/// respondeu.
const PRAZO_DA_LEITURA: Duration = Duration::from_secs(120);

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
/// segurar a trava do dispositivo. Erro se o `poll` falhar, se o mapeamento falhar, ou se passar do prazo.
fn esperar_o_mapeamento(
    device: &wgpu::Device,
    rx: &Receiver<Result<(), wgpu::BufferAsyncError>>,
) -> Result<(), String> {
    esperar_com_prazo(
        || {
            device
                .poll(wgpu::PollType::Poll)
                .map(|_| ())
                .map_err(|e| e.to_string())
        },
        rx,
        PRAZO_DA_LEITURA,
    )
}

/// Gira `girar` (o `poll` da GPU) até `rx` trazer o resultado. Erro se o giro falhar, se o resultado for de
/// erro, se o canal fechar sem resultado, ou se passar de `prazo`.
fn esperar_com_prazo<E: std::fmt::Display>(
    mut girar: impl FnMut() -> Result<(), String>,
    rx: &Receiver<Result<(), E>>,
    prazo: Duration,
) -> Result<(), String> {
    let inicio = Instant::now();
    let mut voltas = 0u32;
    loop {
        girar()?;
        match rx.try_recv() {
            Ok(Ok(())) => return Ok(()),
            Ok(Err(e)) => return Err(e.to_string()),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                return Err("a leitura da GPU não terminou".to_string());
            }
        }
        if inicio.elapsed() >= prazo {
            return Err("a GPU não respondeu à leitura a tempo".to_string());
        }
        // Uma leitura curta (a seleção por clique) termina em microssegundos: cede a vez; uma
        // longa dorme 1 ms entre as consultas.
        voltas = voltas.saturating_add(1);
        if voltas < 64 {
            std::thread::yield_now();
        } else {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn com_o_resultado_pronto_a_espera_termina_sem_erro() {
        let (tx, rx) = mpsc::channel::<Result<(), String>>();
        tx.send(Ok(())).unwrap();
        assert_eq!(
            esperar_com_prazo(|| Ok(()), &rx, Duration::from_secs(1)),
            Ok(())
        );
    }

    #[test]
    fn mapeamento_que_falha_devolve_o_erro() {
        let (tx, rx) = mpsc::channel::<Result<(), String>>();
        tx.send(Err("mapeamento recusado".to_string())).unwrap();
        assert_eq!(
            esperar_com_prazo(|| Ok(()), &rx, Duration::from_secs(1)),
            Err("mapeamento recusado".to_string())
        );
    }

    #[test]
    fn resultado_que_nunca_chega_sai_no_prazo_com_erro() {
        let (_tx, rx) = mpsc::channel::<Result<(), String>>();
        let inicio = Instant::now();
        let resultado = esperar_com_prazo(|| Ok(()), &rx, Duration::from_millis(50));
        assert!(resultado.is_err(), "sem resultado, a espera acaba com erro");
        assert!(
            inicio.elapsed() < Duration::from_secs(5),
            "a espera não passa do prazo"
        );
    }

    #[test]
    fn poll_que_falha_sai_na_hora_com_o_erro() {
        let (_tx, rx) = mpsc::channel::<Result<(), String>>();
        let mut voltas = 0;
        let resultado = esperar_com_prazo(
            || {
                voltas += 1;
                Err("a GPU recusou o poll".to_string())
            },
            &rx,
            Duration::from_secs(10),
        );
        assert_eq!(resultado, Err("a GPU recusou o poll".to_string()));
        assert_eq!(voltas, 1, "não gira de novo depois da falha");
    }

    #[test]
    fn canal_fechado_sem_resultado_sai_com_erro() {
        let (tx, rx) = mpsc::channel::<Result<(), String>>();
        drop(tx);
        assert!(esperar_com_prazo(|| Ok(()), &rx, Duration::from_secs(10)).is_err());
    }
}
