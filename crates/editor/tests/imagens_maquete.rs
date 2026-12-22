//! Imagens de comparação da cozinha de exemplo no modo Maquete (testes de GPU). Ficam no
//! `editor`, e não no `vista3d`, porque o projeto de exemplo é do `editor`: assim o `vista3d`
//! não precisa de uma dev-dependency no `editor` (que formaria um ciclo).
//!
//! Sem adaptador wgpu o teste avisa e passa; com `AXIORDOS_EXIGIR_GPU=1` a falta é falha.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use modelo::{PontoPlanta, TipoParametrico};
use vista3d::maquete::{FUNDO_MAQUETE, VarianteMaquete};
use vista3d::wgpu as wgpu_;
use vista3d::{
    CenaVista, ImagemCor, ModoVista, OpcoesDesenho, OpcoesRealista, Renderizador,
    camera_isometrica_para,
};

/// Dispositivo wgpu com os limites mínimos que o Slint pede, criado uma vez só (ver a
/// explicação em `crates/vista3d/tests/gpu.rs`).
fn dispositivo() -> Option<(wgpu_::Device, wgpu_::Queue)> {
    static DISPOSITIVO: OnceLock<Option<(wgpu_::Device, wgpu_::Queue)>> = OnceLock::new();
    DISPOSITIVO
        .get_or_init(|| {
            let instancia = wgpu_::Instance::new(
                wgpu_::InstanceDescriptor::new_without_display_handle_from_env(),
            );
            let adaptador =
                pollster::block_on(instancia.request_adapter(&wgpu_::RequestAdapterOptions {
                    power_preference: wgpu_::PowerPreference::LowPower,
                    ..Default::default()
                }))
                .ok()?;
            pollster::block_on(adaptador.request_device(&wgpu_::DeviceDescriptor {
                required_limits: wgpu_::Limits::downlevel_webgl2_defaults(),
                ..Default::default()
            }))
            .ok()
        })
        .clone()
}

fn trava_de_gpu() -> MutexGuard<'static, ()> {
    static TRAVA: Mutex<()> = Mutex::new(());
    TRAVA.lock().unwrap_or_else(|e| e.into_inner())
}

fn exigir_gpu() -> bool {
    std::env::var("AXIORDOS_EXIGIR_GPU").is_ok_and(|v| !v.is_empty() && v != "0")
}

macro_rules! precisa_de_gpu {
    () => {{
        let guarda = trava_de_gpu();
        match dispositivo() {
            Some((device, queue)) => (guarda, device, queue),
            None => {
                if exigir_gpu() {
                    panic!("sem adaptador wgpu, e AXIORDOS_EXIGIR_GPU=1 pede um");
                }
                eprintln!("AVISO: sem adaptador wgpu; teste de GPU ignorado");
                return;
            }
        }
    }};
}

fn desenhar_maquete(
    r: &mut Renderizador,
    camera: &vista3d::CameraVista,
    variante: VarianteMaquete,
    l: u32,
    a: u32,
) -> ImagemCor {
    r.desenhar(
        camera,
        &OpcoesDesenho {
            modo: ModoVista::Maquete { variante },
            fundo: FUNDO_MAQUETE,
            ..Default::default()
        },
        l,
        a,
    );
    r.ler_imagem_cor().unwrap()
}

/// Imagens de comparação com a tela de design: a cozinha de exemplo nas três variantes do
/// Maquete e a miniatura. Vão sempre para `target/imagens-maquete/`; com
/// `AXIORDOS_GRAVAR_IMAGENS_DOCS=1` vão também para `docs/imagens/` (os arquivos de lá foram
/// recomprimidos depois, sem mudar os pixels).
#[test]
fn imagens_de_comparacao_da_cozinha_de_exemplo() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let projeto = editor::exemplo::projeto_de_exemplo();
    let cena = Arc::new(CenaVista::montar(&projeto, &Default::default()));
    let (w, h) = (960, 600);
    let camera = camera_isometrica_para(
        cena.objetos
            .iter()
            .flat_map(|o| o.malha.posicoes.iter().copied()),
        f64::from(w) / f64::from(h),
    );
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena, camera.alvo);

    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut pastas = vec![raiz.join("target/imagens-maquete")];
    if std::env::var("AXIORDOS_GRAVAR_IMAGENS_DOCS").is_ok_and(|v| v == "1") {
        pastas.push(raiz.join("docs/imagens"));
    }
    for pasta in &pastas {
        std::fs::create_dir_all(pasta).unwrap();
    }
    let mut cores_por_variante = Vec::new();
    for (variante, nome) in [
        (VarianteMaquete::Colorida, "maquete-colorida"),
        (VarianteMaquete::Branca, "maquete-branca"),
        (VarianteMaquete::Esboco, "maquete-esboco"),
    ] {
        let img = desenhar_maquete(&mut r, &camera, variante, w, h);
        let distintas: std::collections::BTreeSet<[u8; 3]> = img
            .dados
            .chunks_exact(4)
            .map(|p| [p[0], p[1], p[2]])
            .collect();
        cores_por_variante.push((variante, distintas.len()));
        // A imagem tem o fundo, faces e traço: bem mais que uma cor, e bem menos que uma
        // foto (sem textura nem luz contínua).
        assert!(
            (3..200).contains(&distintas.len()),
            "{variante:?}: {} cores",
            distintas.len()
        );
        for pasta in &pastas {
            std::fs::write(
                pasta.join(format!("{nome}.png")),
                png_sem_compressao(img.largura, img.altura, &img.dados),
            )
            .unwrap();
        }
    }
    let mini = r.desenhar_miniatura(&projeto, 320, 240);
    for pasta in &pastas {
        std::fs::write(
            pasta.join("miniatura-cozinha.png"),
            png_sem_compressao(mini.largura, mini.altura, &mini.dados),
        )
        .unwrap();
    }
}

/// Uma imagem por tipo de eletrodoméstico gerado por código (PR 5): a receita típica de cada
/// variante, numa sessão nova, na variante Colorida do Maquete. Vão para `target/imagens-eletro/`
/// (o nome é o número da variante na ordem de `objetos::familias()`).
#[test]
fn imagens_dos_eletrodomesticos_por_tipo() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pasta = raiz.join("target/imagens-eletro");
    std::fs::create_dir_all(&pasta).unwrap();
    let mut r = Renderizador::novo(&device, &queue);
    let (w, h) = (960, 600);
    let tipos: Vec<_> = objetos::familias()
        .iter()
        .flat_map(objetos::variantes)
        .collect();
    for (i, tipo) in tipos.iter().enumerate() {
        let mut s = editor::Sessao::nova();
        s.inserir_objeto_parametrico(objetos::padrao(tipo), None)
            .unwrap();
        let cena = s.cena();
        let camera = camera_isometrica_para(
            cena.objetos
                .iter()
                .flat_map(|o| o.malha.posicoes.iter().copied()),
            f64::from(w) / f64::from(h),
        );
        r.definir_cena(cena, camera.alvo);
        let img = desenhar_maquete(&mut r, &camera, VarianteMaquete::Colorida, w, h);
        let distintas: std::collections::BTreeSet<[u8; 3]> = img
            .dados
            .chunks_exact(4)
            .map(|p| [p[0], p[1], p[2]])
            .collect();
        assert!(distintas.len() >= 3, "{tipo:?}: {} cores", distintas.len());
        std::fs::write(
            pasta.join(format!("eletro-{i:02}.png")),
            png_sem_compressao(img.largura, img.altura, &img.dados),
        )
        .unwrap();
    }
}

/// Uma imagem por variante das louças e metais gerados por código (PR 7): a receita típica de cada
/// variante, numa sessão nova, na variante Colorida do Maquete. Vão para `target/imagens-eletro/`
/// com o prefixo `louca-` e o número na ordem de `objetos::familias_de_loucas()` (com as variantes).
#[test]
fn imagens_das_loucas_por_variante() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pasta = raiz.join("target/imagens-eletro");
    std::fs::create_dir_all(&pasta).unwrap();
    let mut r = Renderizador::novo(&device, &queue);
    let (w, h) = (960, 600);
    let tipos: Vec<_> = objetos::familias_de_loucas()
        .iter()
        .flat_map(objetos::variantes)
        .collect();
    for (i, tipo) in tipos.iter().enumerate() {
        let mut s = editor::Sessao::nova();
        s.inserir_objeto_parametrico(objetos::padrao(tipo), None)
            .unwrap();
        let cena = s.cena();
        let camera = camera_isometrica_para(
            cena.objetos
                .iter()
                .flat_map(|o| o.malha.posicoes.iter().copied()),
            f64::from(w) / f64::from(h),
        );
        r.definir_cena(cena, camera.alvo);
        let img = desenhar_maquete(&mut r, &camera, VarianteMaquete::Colorida, w, h);
        let distintas: std::collections::BTreeSet<[u8; 3]> = img
            .dados
            .chunks_exact(4)
            .map(|p| [p[0], p[1], p[2]])
            .collect();
        assert!(distintas.len() >= 3, "{tipo:?}: {} cores", distintas.len());
        eprintln!("louca-{i:02}: {tipo:?}");
        std::fs::write(
            pasta.join(format!("louca-{i:02}.png")),
            png_sem_compressao(img.largura, img.altura, &img.dados),
        )
        .unwrap();
    }
}

/// PR 7 (correção): cada louça em Sombreado e no Realista. No Realista, a peça de vidro (o box) tem uma
/// bacia atrás dela, para conferir se o vidro deixa ver o que está por trás.
#[test]
fn imagens_das_loucas_sombreado_e_realista() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pasta = raiz.join("target/imagens-eletro-pr7");
    std::fs::create_dir_all(&pasta).unwrap();
    let mut r = Renderizador::novo(&device, &queue);
    let (w, h) = (960, 600);
    let tipos: Vec<_> = objetos::familias_de_loucas()
        .iter()
        .flat_map(objetos::variantes)
        .collect();
    for (i, tipo) in tipos.iter().enumerate() {
        for realista in [false, true] {
            let mut s = editor::Sessao::nova();
            s.inserir_objeto_parametrico(
                objetos::padrao(tipo),
                Some(PontoPlanta { x: 0.0, y: 0.0 }),
            )
            .unwrap();
            if realista && matches!(tipo, TipoParametrico::BoxDeVidro { .. }) {
                // Atrás do box: a parede do fundo fica em +Y; a bacia vai mais para trás.
                let y = if matches!(tipo, TipoParametrico::BoxDeVidro { de_canto: true }) {
                    900.0
                } else {
                    400.0
                };
                s.inserir_objeto_parametrico(
                    objetos::padrao(&TipoParametrico::Bacia { com_caixa: true }),
                    Some(PontoPlanta { x: 0.0, y }),
                )
                .unwrap();
            }
            let cena = s.cena();
            let camera = camera_isometrica_para(
                cena.objetos
                    .iter()
                    .flat_map(|o| o.malha.posicoes.iter().copied()),
                f64::from(w) / f64::from(h),
            );
            r.definir_cena(cena, camera.alvo);
            let opcoes_realista = OpcoesRealista::default();
            let (modo, nome, realista_opt) = if realista {
                (ModoVista::Realista, "realista", Some(&opcoes_realista))
            } else {
                (ModoVista::Sombreado, "sombreado", None)
            };
            r.desenhar(
                &camera,
                &OpcoesDesenho {
                    modo,
                    realista: realista_opt,
                    ..Default::default()
                },
                w,
                h,
            );
            let img = r.ler_imagem_cor().unwrap();
            let distintas: std::collections::BTreeSet<[u8; 3]> = img
                .dados
                .chunks_exact(4)
                .map(|p| [p[0], p[1], p[2]])
                .collect();
            assert!(
                distintas.len() >= 3,
                "{tipo:?} {nome}: {} cores",
                distintas.len()
            );
            std::fs::write(
                pasta.join(format!("louca-{i:02}-{nome}.png")),
                png_sem_compressao(img.largura, img.altura, &img.dados),
            )
            .unwrap();
        }
    }
}

/// PR 7 (segunda rodada): a bacia com caixa, a convencional e o box de canto, de trás e de lado, em
/// Sombreado e no Realista. Vão para `target/imagens-eletro-pr7-tras-lado/` (a pasta de telas-pr7 recebe
/// a cópia). A câmera é a isométrica da peça, com a direção de vista trocada.
#[test]
fn imagens_da_bacia_e_do_box_de_tras_e_de_lado() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pasta = raiz.join("target/imagens-eletro-pr7-tras-lado");
    std::fs::create_dir_all(&pasta).unwrap();
    let mut r = Renderizador::novo(&device, &queue);
    let (w, h) = (960, 600);
    let pecas = [
        ("bacia-caixa", TipoParametrico::Bacia { com_caixa: true }),
        (
            "bacia-convencional",
            TipoParametrico::Bacia { com_caixa: false },
        ),
        (
            "box-de-canto",
            TipoParametrico::BoxDeVidro { de_canto: true },
        ),
    ];
    // De trás (+Y, a parede do fundo) e de lado (+X, a direita), ambos um pouco de cima.
    let vistas = [("tras", [0.0, 1.0, 0.35]), ("lado", [1.0, 0.0, 0.35])];
    for (nome_da_peca, tipo) in pecas {
        for (nome_da_vista, direcao) in vistas {
            for realista in [false, true] {
                let mut s = editor::Sessao::nova();
                s.inserir_objeto_parametrico(
                    objetos::padrao(&tipo),
                    Some(PontoPlanta { x: 0.0, y: 0.0 }),
                )
                .unwrap();
                let cena = s.cena();
                let isometrica = camera_isometrica_para(
                    cena.objetos
                        .iter()
                        .flat_map(|o| o.malha.posicoes.iter().copied()),
                    f64::from(w) / f64::from(h),
                );
                let camera = camera_de_direcao(isometrica, direcao);
                r.definir_cena(cena, camera.alvo);
                let opcoes_realista = OpcoesRealista::default();
                let (modo, nome_do_modo, realista_opt) = if realista {
                    (ModoVista::Realista, "realista", Some(&opcoes_realista))
                } else {
                    (ModoVista::Sombreado, "sombreado", None)
                };
                r.desenhar(
                    &camera,
                    &OpcoesDesenho {
                        modo,
                        realista: realista_opt,
                        ..Default::default()
                    },
                    w,
                    h,
                );
                let img = r.ler_imagem_cor().unwrap();
                std::fs::write(
                    pasta.join(format!("{nome_da_peca}-{nome_da_vista}-{nome_do_modo}.png")),
                    png_sem_compressao(img.largura, img.altura, &img.dados),
                )
                .unwrap();
            }
        }
    }
}

/// A câmera com o olho na direção `dir` a partir do alvo (a mesma distância), com a cima de `c`
/// (a convenção de `elevar_a_camera`).
fn camera_de_direcao(mut c: vista3d::CameraVista, dir: [f64; 3]) -> vista3d::CameraVista {
    let d = [
        c.olho[0] - c.alvo[0],
        c.olho[1] - c.alvo[1],
        c.olho[2] - c.alvo[2],
    ];
    let r = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    let n = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    c.olho = [
        c.alvo[0] + r * dir[0] / n,
        c.alvo[1] + r * dir[1] / n,
        c.alvo[2] + r * dir[2] / n,
    ];
    let f = [
        c.alvo[0] - c.olho[0],
        c.alvo[1] - c.olho[1],
        c.alvo[2] - c.olho[2],
    ];
    let fn_ = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
    let frente = [f[0] / fn_, f[1] / fn_, f[2] / fn_];
    let dir_raw = [frente[1], -frente[0], 0.0];
    let dn = (dir_raw[0] * dir_raw[0] + dir_raw[1] * dir_raw[1]).sqrt();
    let direita = [dir_raw[0] / dn, dir_raw[1] / dn, 0.0];
    c.cima = [
        direita[1] * frente[2] - direita[2] * frente[1],
        direita[2] * frente[0] - direita[0] * frente[2],
        direita[0] * frente[1] - direita[1] * frente[0],
    ];
    c
}

/// M2 (PR 6): as cubas, de cima. A câmera isométrica padrão não alcança a rampa e o ralo numa cuba
/// de 350 mm de altura; esta é a mesma distância e o mesmo azimute, com a elevação de 60 graus.
#[test]
fn imagem_dos_tanques_de_cima() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pasta = raiz.join("target/imagens-eletro");
    std::fs::create_dir_all(&pasta).unwrap();
    let mut r = Renderizador::novo(&device, &queue);
    let (w, h) = (960, 600);
    for (com_coluna, nome) in [(true, "com-coluna"), (false, "sem-coluna")] {
        let mut s = editor::Sessao::nova();
        s.inserir_objeto_parametrico(
            objetos::padrao(&modelo::TipoParametrico::Tanque { com_coluna }),
            None,
        )
        .unwrap();
        let cena = s.cena();
        let padrao = camera_isometrica_para(
            cena.objetos
                .iter()
                .flat_map(|o| o.malha.posicoes.iter().copied()),
            f64::from(w) / f64::from(h),
        );
        let camera = elevar_a_camera(padrao, 60.0);
        r.definir_cena(cena, camera.alvo);
        let img = desenhar_maquete(&mut r, &camera, VarianteMaquete::Colorida, w, h);
        std::fs::write(
            pasta.join(format!("tanque-{nome}-de-cima.png")),
            png_sem_compressao(img.largura, img.altura, &img.dados),
        )
        .unwrap();
    }
}

/// A mesma câmera, com o olho numa elevação de `graus` (a distância ao alvo e o azimute não mudam).
fn elevar_a_camera(mut c: vista3d::CameraVista, graus: f64) -> vista3d::CameraVista {
    let d = [
        c.olho[0] - c.alvo[0],
        c.olho[1] - c.alvo[1],
        c.olho[2] - c.alvo[2],
    ];
    let r = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    let hz = (d[0] * d[0] + d[1] * d[1]).sqrt();
    let (ux, uy) = (d[0] / hz, d[1] / hz);
    let el = graus.to_radians();
    c.olho = [
        c.alvo[0] + r * el.cos() * ux,
        c.alvo[1] + r * el.cos() * uy,
        c.alvo[2] + r * el.sin(),
    ];
    // A frente da vista e a sua cima, com a mesma convenção da câmera padrão (direita × frente).
    let f = [
        c.alvo[0] - c.olho[0],
        c.alvo[1] - c.olho[1],
        c.alvo[2] - c.olho[2],
    ];
    let fn_ = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
    let frente = [f[0] / fn_, f[1] / fn_, f[2] / fn_];
    let dir_raw = [frente[1], -frente[0], 0.0];
    let dn = (dir_raw[0] * dir_raw[0] + dir_raw[1] * dir_raw[1]).sqrt();
    let direita = [dir_raw[0] / dn, dir_raw[1] / dn, 0.0];
    let cima_raw = [
        direita[1] * frente[2] - direita[2] * frente[1],
        direita[2] * frente[0] - direita[0] * frente[2],
        direita[0] * frente[1] - direita[1] * frente[0],
    ];
    let cn =
        (cima_raw[0] * cima_raw[0] + cima_raw[1] * cima_raw[1] + cima_raw[2] * cima_raw[2]).sqrt();
    c.cima = [cima_raw[0] / cn, cima_raw[1] / cn, cima_raw[2] / cn];
    c
}

/// PNG RGBA de 8 bits sem compressão (blocos "stored" do deflate): o suficiente para os
/// testes gravarem imagens sem uma dependência nova.
fn png_sem_compressao(largura: u32, altura: u32, rgba: &[u8]) -> Vec<u8> {
    fn crc32(partes: &[&[u8]]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for parte in partes {
            for b in *parte {
                crc ^= u32::from(*b);
                for _ in 0..8 {
                    crc = if crc & 1 != 0 {
                        (crc >> 1) ^ 0xedb8_8320
                    } else {
                        crc >> 1
                    };
                }
            }
        }
        !crc
    }
    fn bloco(saida: &mut Vec<u8>, tipo: &[u8; 4], dados: &[u8]) {
        saida.extend_from_slice(&(dados.len() as u32).to_be_bytes());
        saida.extend_from_slice(tipo);
        saida.extend_from_slice(dados);
        saida.extend_from_slice(&crc32(&[tipo, dados]).to_be_bytes());
    }
    let mut cru = Vec::with_capacity(((largura * 4 + 1) * altura) as usize);
    for linha in rgba.chunks_exact((largura * 4) as usize) {
        cru.push(0); // filtro "nenhum"
        cru.extend_from_slice(linha);
    }
    let mut zlib = vec![0x78, 0x01];
    let mut pedacos = cru.chunks(65_535).peekable();
    while let Some(p) = pedacos.next() {
        zlib.push(u8::from(pedacos.peek().is_none()));
        zlib.extend_from_slice(&(p.len() as u16).to_le_bytes());
        zlib.extend_from_slice(&(!(p.len() as u16)).to_le_bytes());
        zlib.extend_from_slice(p);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for x in &cru {
        a = (a + u32::from(*x)) % 65_521;
        b = (b + a) % 65_521;
    }
    zlib.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&largura.to_be_bytes());
    ihdr.extend_from_slice(&altura.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    bloco(&mut png, b"IHDR", &ihdr);
    bloco(&mut png, b"IDAT", &zlib);
    bloco(&mut png, b"IEND", &[]);
    png
}
