//! Testes do gerador de texturas na GPU (`realista::texturas::gpu`): o resultado confere com o
//! gerador de referência em Rust, repete bit a bit no mesmo dispositivo, não tem emenda e os
//! mipmaps são a média em luz linear. Mesmo padrão de `realista_gpu.rs`: sem adaptador o teste
//! avisa e passa; com `AXIORDOS_EXIGIR_GPU=1` a falta dele é falha.

use std::sync::{Mutex, MutexGuard, OnceLock};

use modelo::PadraoMaterial;
use vista3d::realista::texturas::geradas::gerar;
use vista3d::realista::texturas::gpu::{FORMATO_COR, FORMATO_NORMAL, GeradorGpu, Tarefa};
use vista3d::realista::texturas::imagem::ImagemRgba8;
use vista3d::realista::texturas::mips;
use vista3d::wgpu as wgpu_;

fn criar_dispositivo() -> Option<(wgpu_::Device, wgpu_::Queue)> {
    let instancia =
        wgpu_::Instance::new(wgpu_::InstanceDescriptor::new_without_display_handle_from_env());
    let adaptador = pollster::block_on(instancia.request_adapter(&wgpu_::RequestAdapterOptions {
        power_preference: wgpu_::PowerPreference::LowPower,
        ..Default::default()
    }))
    .ok()?;
    pollster::block_on(adaptador.request_device(&wgpu_::DeviceDescriptor {
        required_limits: wgpu_::Limits::downlevel_webgl2_defaults(),
        ..Default::default()
    }))
    .ok()
}

fn dispositivo() -> Option<(wgpu_::Device, wgpu_::Queue)> {
    static DISPOSITIVO: OnceLock<Option<(wgpu_::Device, wgpu_::Queue)>> = OnceLock::new();
    DISPOSITIVO.get_or_init(criar_dispositivo).clone()
}

fn trava_de_gpu() -> MutexGuard<'static, ()> {
    static TRAVA: Mutex<()> = Mutex::new(());
    TRAVA.lock().unwrap_or_else(|e| e.into_inner())
}

macro_rules! precisa_de_gpu {
    () => {{
        let guarda = trava_de_gpu();
        match dispositivo() {
            Some((device, queue)) => (guarda, device, queue),
            None => {
                if std::env::var("AXIORDOS_EXIGIR_GPU").is_ok_and(|v| !v.is_empty() && v != "0") {
                    panic!("sem adaptador wgpu, e AXIORDOS_EXIGIR_GPU=1 pede um");
                }
                eprintln!("AVISO: sem adaptador wgpu; teste de GPU ignorado");
                return;
            }
        }
    }};
}

fn todos() -> Vec<(&'static str, PadraoMaterial)> {
    vec![
        (
            "madeira",
            PadraoMaterial::Madeira {
                cor_clara: [218, 185, 143],
                cor_escura: [138, 98, 56],
                espacamento_mm: 6.0,
                semente: 7,
            },
        ),
        (
            "pedra",
            PadraoMaterial::Pedra {
                cor_base: [150, 150, 150],
                cor_clara: [200, 198, 190],
                cor_escura: [90, 88, 85],
                grao_mm: 4.0,
                semente: 3,
            },
        ),
        (
            "azulejo",
            PadraoMaterial::Azulejo {
                cor_peca: [240, 240, 235],
                cor_rejunte: [150, 150, 145],
                peca_mm: [150.0, 150.0],
                rejunte_mm: 3.0,
                semente: 1,
            },
        ),
        (
            "piso",
            PadraoMaterial::Piso {
                cor: [190, 160, 120],
                cor_junta: [60, 50, 40],
                peca_mm: [600.0, 300.0],
                junta_mm: 2.0,
                semente: 4,
            },
        ),
        (
            "concreto",
            PadraoMaterial::Concreto {
                cor: [140, 140, 140],
                semente: 9,
            },
        ),
        (
            "metal",
            PadraoMaterial::MetalEscovado {
                cor: [180, 182, 186],
                semente: 2,
            },
        ),
        (
            "laminado",
            PadraoMaterial::Laminado {
                cor: [200, 200, 205],
                semente: 5,
            },
        ),
    ]
}

/// Um array de `lado` com 2 camadas e todos os mips, e o nível lido de volta.
fn criar(device: &wgpu_::Device, formato: wgpu_::TextureFormat, lado: u32) -> wgpu_::Texture {
    device.create_texture(&wgpu_::TextureDescriptor {
        label: Some("teste"),
        size: wgpu_::Extent3d {
            width: lado,
            height: lado,
            depth_or_array_layers: 2,
        },
        mip_level_count: mips::niveis_da_cadeia(lado),
        sample_count: 1,
        dimension: wgpu_::TextureDimension::D2,
        format: formato,
        usage: wgpu_::TextureUsages::TEXTURE_BINDING
            | wgpu_::TextureUsages::COPY_DST
            | wgpu_::TextureUsages::COPY_SRC
            | wgpu_::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    })
}

/// Lê o nível `nivel` da camada `camada` (RGBA8, sem preenchimento de linha).
fn ler(
    device: &wgpu_::Device,
    queue: &wgpu_::Queue,
    t: &wgpu_::Texture,
    camada: u32,
    nivel: u32,
) -> Vec<u8> {
    let l = (t.width() >> nivel).max(1);
    let linha = (l * 4).next_multiple_of(256);
    let buffer = device.create_buffer(&wgpu_::BufferDescriptor {
        label: Some("leitura"),
        size: u64::from(linha) * u64::from(l),
        usage: wgpu_::BufferUsages::COPY_DST | wgpu_::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        wgpu_::TexelCopyTextureInfo {
            texture: t,
            mip_level: nivel,
            origin: wgpu_::Origin3d {
                x: 0,
                y: 0,
                z: camada,
            },
            aspect: wgpu_::TextureAspect::All,
        },
        wgpu_::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu_::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(linha),
                rows_per_image: Some(l),
            },
        },
        wgpu_::Extent3d {
            width: l,
            height: l,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([enc.finish()]);
    let fatia = buffer.slice(..);
    fatia.map_async(wgpu_::MapMode::Read, |r| r.unwrap());
    device
        .poll(wgpu_::PollType::wait_indefinitely())
        .expect("poll");
    let dados = fatia.get_mapped_range().expect("mapeado");
    let mut saida = Vec::with_capacity((l * l * 4) as usize);
    for y in 0..l {
        let i = (y * linha) as usize;
        saida.extend_from_slice(&dados[i..i + (l * 4) as usize]);
    }
    saida
}

struct Gerada {
    cor: wgpu_::Texture,
    normal: wgpu_::Texture,
}

fn gerar_na_gpu(
    device: &wgpu_::Device,
    queue: &wgpu_::Queue,
    padrao: &PadraoMaterial,
    lado: u32,
) -> Gerada {
    let g = GeradorGpu::novo(device, queue);
    let cor = criar(device, FORMATO_COR, lado);
    let normal = criar(device, FORMATO_NORMAL, lado);
    g.preencher(
        &cor,
        &normal,
        lado,
        &[Tarefa::Gerada {
            padrao,
            cor: 1,
            normal: 1,
        }],
    );
    Gerada { cor, normal }
}

/// (diferença média absoluta, maior diferença) entre dois buffers RGBA8, nos canais dados.
fn diferenca(a: &[u8], b: &[u8], canais: usize) -> (f64, u32) {
    assert_eq!(a.len(), b.len());
    let mut soma = 0u64;
    let mut maior = 0u32;
    let mut n = 0u64;
    for (pa, pb) in a.chunks(4).zip(b.chunks(4)) {
        for k in 0..canais {
            let d = u32::from(pa[k].abs_diff(pb[k]));
            soma += u64::from(d);
            maior = maior.max(d);
            n += 1;
        }
    }
    (soma as f64 / n as f64, maior)
}

#[test]
fn o_gerador_da_gpu_confere_com_o_de_referencia_em_cpu() {
    let (_g, device, queue) = precisa_de_gpu!();
    for (nome, padrao) in todos() {
        let lado = 128;
        let ref_cpu = gerar(&padrao, lado);
        let gpu = gerar_na_gpu(&device, &queue, &padrao, lado);
        let cor = ler(&device, &queue, &gpu.cor, 1, 0);
        let normal = ler(&device, &queue, &gpu.normal, 1, 0);
        let (mc, xc) = diferenca(&cor, &ref_cpu.cor, 4);
        let (mn, xn) = diferenca(&normal, &ref_cpu.normal, 3);
        eprintln!("{nome}: cor media {mc:.3} max {xc}; normal media {mn:.3} max {xn}");
        assert!(mc < 1.0, "{nome}: cor media {mc}");
        assert!(mn < 2.0, "{nome}: normal media {mn}");
    }
}

#[test]
fn a_mesma_geracao_repete_bit_a_bit_no_mesmo_dispositivo() {
    let (_g, device, queue) = precisa_de_gpu!();
    for (nome, padrao) in todos() {
        let a = gerar_na_gpu(&device, &queue, &padrao, 128);
        let b = gerar_na_gpu(&device, &queue, &padrao, 128);
        for nivel in [0, 3, 7] {
            assert_eq!(
                ler(&device, &queue, &a.cor, 1, nivel),
                ler(&device, &queue, &b.cor, 1, nivel),
                "{nome}: cor, nivel {nivel}"
            );
            assert_eq!(
                ler(&device, &queue, &a.normal, 1, nivel),
                ler(&device, &queue, &b.normal, 1, nivel),
                "{nome}: normal, nivel {nivel}"
            );
        }
    }
}

#[test]
fn a_textura_repete_sem_emenda() {
    let (_g, device, queue) = precisa_de_gpu!();
    for (nome, padrao) in todos() {
        let lado = 128usize;
        let gpu = gerar_na_gpu(&device, &queue, &padrao, lado as u32);
        for (que, t, canais) in [("cor", &gpu.cor, 3), ("normal", &gpu.normal, 3)] {
            let px = ler(&device, &queue, t, 1, 0);
            // Diferença entre os texels vizinhos através da borda comparada com a de dentro.
            let passo = |x0: usize, x1: usize, horizontal: bool| -> f64 {
                let mut s = 0.0;
                for i in 0..lado {
                    let (a, b) = if horizontal {
                        ((i * lado + x0) * 4, (i * lado + x1) * 4)
                    } else {
                        ((x0 * lado + i) * 4, (x1 * lado + i) * 4)
                    };
                    for k in 0..canais {
                        s += f64::from(px[a + k].abs_diff(px[b + k]));
                    }
                }
                s / (lado * canais) as f64
            };
            for horizontal in [true, false] {
                let borda = passo(lado - 1, 0, horizontal);
                let dentro = (0..lado - 1)
                    .map(|x| passo(x, x + 1, horizontal))
                    .fold(0.0, f64::max);
                assert!(
                    borda <= dentro * 1.5 + 4.0,
                    "{nome} {que} (horizontal={horizontal}): borda {borda:.2} contra {dentro:.2}"
                );
            }
        }
    }
}

#[test]
fn os_mipmaps_sao_a_media_em_luz_linear_e_as_normais_saem_unitarias() {
    let (_g, device, queue) = precisa_de_gpu!();
    let (_, padrao) = todos().remove(0);
    let lado = 64u32;
    let gpu = gerar_na_gpu(&device, &queue, &padrao, lado);
    // Cor: cada nível confere com a redução de referência do nível anterior (±1 nível sRGB).
    let mut anterior = ler(&device, &queue, &gpu.cor, 1, 0);
    let mut l = lado;
    for n in 1..mips::niveis_da_cadeia(lado) {
        let atual = ler(&device, &queue, &gpu.cor, 1, n);
        let esperado = mips::reduzir_cor(&anterior, l);
        let (media, maior) = diferenca(&atual, &esperado, 3);
        assert!(
            media < 0.6 && maior <= 2,
            "cor nivel {n}: {media} / {maior}"
        );
        anterior = atual;
        l /= 2;
    }
    // Normal: renormalizada em cada nível.
    let mut anterior = ler(&device, &queue, &gpu.normal, 1, 0);
    let mut l = lado;
    for n in 1..mips::niveis_da_cadeia(lado) {
        let atual = ler(&device, &queue, &gpu.normal, 1, n);
        let esperado = mips::reduzir_normal(&anterior, l);
        let (media, maior) = diferenca(&atual, &esperado, 3);
        assert!(
            media < 1.0 && maior <= 4,
            "normal nivel {n}: {media} / {maior}"
        );
        anterior = atual;
        l /= 2;
    }
}

#[test]
fn a_foto_sobe_inteira_no_nivel_0_e_ganha_os_mipmaps_na_gpu() {
    let (_g, device, queue) = precisa_de_gpu!();
    let lado = 32u32;
    let mut dados = Vec::new();
    for y in 0..lado {
        for x in 0..lado {
            dados.extend_from_slice(&[(x * 8) as u8, (y * 8) as u8, 50, 128]);
        }
    }
    let imagem = ImagemRgba8 {
        largura: lado,
        altura: lado,
        dados: dados.clone(),
    };
    let g = GeradorGpu::novo(&device, &queue);
    let cor = criar(&device, FORMATO_COR, lado);
    g.preencher(
        &cor,
        &criar(&device, FORMATO_NORMAL, lado),
        lado,
        &[Tarefa::Foto {
            imagem: &imagem,
            cor: 0,
            relevo: None,
        }],
    );
    assert_eq!(ler(&device, &queue, &cor, 0, 0), dados);
    let n1 = ler(&device, &queue, &cor, 0, 1);
    let esperado = mips::reduzir_cor(&dados, lado);
    let (media, maior) = diferenca(&n1, &esperado, 3);
    assert!(media < 0.6 && maior <= 2, "{media} / {maior}");
    // O último nível é um texel só.
    assert_eq!(
        ler(&device, &queue, &cor, 0, mips::niveis_da_cadeia(lado) - 1).len(),
        4
    );
}
