//! Bancada do modo Realista: desenha a cozinha de teste a 1920 x 1080 e mede o tempo por quadro e a
//! memória de GPU.
//!
//! # Dois jeitos de usar
//!
//! **Duplo clique** (o `.exe` do Windows, sem argumentos): a bancada roda sozinha com os padrões,
//! mostra o adaptador e o backend, os tempos e a memória, grava o relatório
//! `relatorio-bancada-realista.txt` na mesma pasta do `.exe` e espera a tecla Enter antes de
//! fechar (para a janela não sumir). Não abre janela gráfica: o dispositivo é criado sem superfície.
//!
//! **Linha de comando**:
//!
//! ```text
//! cargo run --release -p vista3d --example bancada_realista -- [opções]
//!
//!   --quadros N          quadros medidos por qualidade (padrão 10)
//!   --qualidade Q        navegacao, final ou ambas (padrão ambas)
//!   --ev EV              exposição manual em EV (padrão: a das opções)
//!   --cena C             cozinha (de dia, sem luzes), noite (a cozinha só com as luzes), espelho
//!                        (a sala do espelho, com vidro, espelho planar e um spot), apartamento
//!                        (~2 milhões de triângulos de decoração, mobília e 50 luzes: a cena
//!                        pesada do PR 4, com a medida dos níveis de detalhe e do recorte) ou todas
//!                        (padrão: as quatro, uma depois da outra)
//!   --hora H             hora local decimal do sol (padrão 15,5)
//!   --ceu C              procedural (padrão), hdr (o HDR embutido) ou arquivo.hdr
//!   --largura L --altura A   tamanho do quadro (padrão 1920 1080)
//!   --salvar PASTA       grava um PNG de cada qualidade (nome com a hora e o céu)
//!   --adaptador A        padrao (o mesmo critério do app), baixo (economia de energia, em geral a
//!                        integrada), alto (a dedicada) ou software
//!   --limites L          app (padrão: os do Slint, texturas até o limite do adaptador) ou webgl2
//!                        (os "downlevel" puros, texturas até 2048, o caso do navegador)
//!   --relatorio ARQUIVO  onde gravar o relatório (padrão: ao lado do executável)
//!   --triangulos N       com a cena apartamento: triângulos de decoração (padrão 1,92 milhão; o PR 4
//!                        pede ~2 milhões na cena toda)
//!   --compatibilidade M  automatico (padrão), normal ou compativel: o modo de compatibilidade do
//!                        Realista (sem GTAO na navegação, uma cascata, PCF pequeno, sem espelho
//!                        planar, luzes limitadas e, sem float renderizável, alvos de 8 bits)
//!   --sem-float          simula uma placa que não desenha em ponto flutuante (alvos de 8 bits): o
//!                        modo de compatibilidade é forçado, como no WebGL2 sem `EXT_color_buffer_float`
//!   --fotos-com-relevo N  a cozinha com N materiais de foto (cor, relevo e rugosidade, gerados por
//!                        código), cada qualidade medida com o relevo desligado e ligado; no fim,
//!                        a comparação (tempo médio e memória) com a regra dos 10 %
//!   --exportar           mede a EXPORTAÇÃO de imagem (PR 3) em vez dos quadros: uma exportação fria e N
//!                        com a cena parada, no tamanho de --largura/--altura (a cena de --cena, a
//!                        qualidade final); mostra o número de blocos, o pico de memória do processo
//!                        (VmHWM, Linux), o que o alocador da GPU reservou e a estimativa
//!   --passes             com --exportar: junto com os passes para a IA e os PNG de tudo
//!   --pausa / --sem-pausa  espera (ou não) o Enter no fim; sem argumentos o padrão é esperar
//! ```
//!
//! O tempo é de relógio de parede e **inclui a espera real da GPU** (`device.poll` até o fim do
//! trabalho). Cada qualidade começa com um `Renderizador` novo. Os números impressos são: o primeiro
//! quadro **frio** (compila os shaders, gera as texturas e calcula o céu na CPU), um quadro com o
//! céu mudado (a hora muda e o IBL é refeito) e depois a média, o mínimo e o máximo de N quadros
//! com a cena parada. A meta de tempo só vale como atendida se o primeiro quadro frio e a média
//! ficam abaixo de 2 s. Roda em qualquer sistema que o wgpu suporte (Vulkan,
//! DX12, Metal).
//!
//! # O dispositivo é o do app
//!
//! A instância, o adaptador e o dispositivo são pedidos como o Slint 1.19 pede no app
//! (`i-slint-core`, `graphics/wgpu_30.rs`): backends do ambiente ou todos, menos GL (e, fora do
//! Windows, DX12; fora da Apple, Metal); preferência de energia do ambiente (ou nenhuma); todas as
//! funcionalidades não experimentais que o adaptador tem; limites `downlevel_webgl2` com as
//! dimensões de textura do adaptador; dica de memória `MemoryUsage`. A única diferença é que não
//! há superfície (janela). Assim o que se mede é o que o programa encontra na máquina.

use std::io::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use vista3d::exemplos::{
    TRIANGULOS_DO_APARTAMENTO, apartamento_com, camera_da_cozinha, camera_da_sala_do_espelho,
    camera_do_apartamento, cozinha_de_teste, opcoes_da_cozinha, opcoes_da_cozinha_noite,
    opcoes_da_sala_do_espelho, opcoes_do_apartamento, sala_do_espelho,
};
use vista3d::realista::ModoCompatibilidade;
use vista3d::realista::materiais::triangulos_de_vidro;
use vista3d::realista::texturas::{
    ImagemDoCatalogo, MapaDeRugosidade, MapasFoto, TexturaCena, camadas_necessarias,
    texturas_efetivas,
};
use vista3d::realista::{Ceu, ConteudoDaCena, ler_hdr, memoria_estimada_completa};
use vista3d::simplificacao::{CacheDeNiveis, ConfigNiveis, NiveisDaCena};
use vista3d::{
    Aparencia, CameraVista, CenaVista, ModoVista, OpcoesDesenho, OpcoesRealista, OrigemDoSol,
    QualidadeRealista, Renderizador, VarianteMaquete, wgpu,
};

const NOME_DO_RELATORIO: &str = "relatorio-bancada-realista.txt";
/// Meta da fase A: imagem final de 1080p em menos de 2 s e menos de 1 GB de memória de GPU.
const META_TEMPO_MS: f64 = 2000.0;
const META_MEMORIA_MIB: f64 = 1024.0;

struct Args {
    cena: String,
    quadros: u32,
    qualidade: String,
    hora: f64,
    ev: Option<f32>,
    ceu: String,
    largura: u32,
    altura: u32,
    salvar: Option<String>,
    adaptador: String,
    limites: String,
    relatorio: Option<PathBuf>,
    pausa: bool,
    exportar: bool,
    passes: bool,
    triangulos: usize,
    compatibilidade: ModoCompatibilidade,
    sem_float: bool,
    fotos_com_relevo: usize,
}

fn ler_args() -> Args {
    let mut a = Args {
        cena: "todas".into(),
        quadros: 10,
        qualidade: "ambas".into(),
        hora: 15.5,
        ev: None,
        ceu: "procedural".into(),
        largura: 1920,
        altura: 1080,
        salvar: None,
        adaptador: "padrao".into(),
        limites: "app".into(),
        relatorio: None,
        pausa: false,
        exportar: false,
        passes: false,
        triangulos: TRIANGULOS_DO_APARTAMENTO,
        compatibilidade: ModoCompatibilidade::Automatico,
        sem_float: false,
        fotos_com_relevo: 0,
    };
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    // Sem argumentos: aberto por duplo clique (ou pelo atalho). Espera o Enter no fim.
    a.pausa = argumentos.is_empty();
    let mut it = argumentos.into_iter();
    while let Some(k) = it.next() {
        let mut v = || it.next().unwrap_or_default();
        match k.as_str() {
            "--cena" => a.cena = v(),
            "--quadros" => a.quadros = v().parse().unwrap_or(10).max(1),
            "--qualidade" => a.qualidade = v(),
            "--hora" => a.hora = v().replace(',', ".").parse().unwrap_or(15.5),
            "--ev" => a.ev = v().replace(',', ".").parse().ok(),
            "--ceu" => a.ceu = v(),
            "--largura" => a.largura = v().parse().unwrap_or(1920).max(1),
            "--altura" => a.altura = v().parse().unwrap_or(1080).max(1),
            "--salvar" => a.salvar = Some(v()),
            "--adaptador" => a.adaptador = v(),
            "--limites" => a.limites = v(),
            "--relatorio" => a.relatorio = Some(PathBuf::from(v())),
            "--exportar" => a.exportar = true,
            "--passes" => a.passes = true,
            "--sem-float" => a.sem_float = true,
            "--fotos-com-relevo" => a.fotos_com_relevo = v().parse().unwrap_or(0),
            "--triangulos" => {
                a.triangulos = v().parse().unwrap_or(TRIANGULOS_DO_APARTAMENTO).max(12)
            }
            "--compatibilidade" => {
                a.compatibilidade = match v().as_str() {
                    "normal" => ModoCompatibilidade::Normal,
                    "compativel" | "compatível" => ModoCompatibilidade::Compativel,
                    _ => ModoCompatibilidade::Automatico,
                }
            }
            "--pausa" => a.pausa = true,
            "--sem-pausa" => a.pausa = false,
            outro => eprintln!("opção desconhecida: {outro}"),
        }
    }
    a
}

/// Escreve na tela e guarda o texto para o relatório.
#[derive(Default)]
struct Saida {
    texto: String,
}

impl Saida {
    fn linha(&mut self, s: impl AsRef<str>) {
        println!("{}", s.as_ref());
        let _ = std::io::stdout().flush();
        self.texto.push_str(s.as_ref());
        self.texto.push('\n');
    }
}

macro_rules! linha {
    ($saida:expr, $($arg:tt)*) => {
        $saida.linha(format!($($arg)*))
    };
}

/// Um dispositivo wgpu do jeito do Slint no app, mas sem superfície.
struct Dispositivo {
    adaptador: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// Os adaptadores que o wgpu enxerga com os backends do app (para o relatório).
    todos: Vec<wgpu::AdapterInfo>,
}

fn backends_do_app() -> wgpu::Backends {
    // `default_backends_to_avoid` e `mask_backends` do Slint 1.19.
    let pedidos = wgpu::Backends::from_env().unwrap_or_default();
    let mut evitar = wgpu::Backends::GL;
    if !cfg!(target_vendor = "apple") {
        evitar.insert(wgpu::Backends::METAL);
    }
    if !cfg!(target_family = "windows") {
        evitar.insert(wgpu::Backends::DX12);
    }
    let sem_evitados = pedidos & !evitar;
    if sem_evitados.is_empty() {
        pedidos
    } else {
        sem_evitados
    }
}

fn criar_dispositivo(args: &Args) -> Result<Dispositivo, String> {
    let backends = backends_do_app();
    let instancia = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends,
        flags: wgpu::InstanceFlags::from_build_config().with_env(),
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        backend_options: wgpu::BackendOptions::from_env_or_default(),
        display: None,
    });
    let todos: Vec<wgpu::AdapterInfo> = pollster::block_on(instancia.enumerate_adapters(backends))
        .iter()
        .map(wgpu::Adapter::get_info)
        .collect();

    let preferencia = match args.adaptador.as_str() {
        "alto" => wgpu::PowerPreference::HighPerformance,
        "baixo" => wgpu::PowerPreference::LowPower,
        _ => wgpu::PowerPreference::from_env().unwrap_or_default(),
    };
    // O Slint tenta antes as variáveis de ambiente (WGPU_ADAPTER_NAME) e depois pede um adaptador.
    let do_ambiente = if args.adaptador == "padrao" {
        pollster::block_on(wgpu::util::initialize_adapter_from_env(&instancia, None)).ok()
    } else {
        None
    };
    let adaptador = match do_ambiente {
        Some(a) => a,
        None => pollster::block_on(instancia.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: preferencia,
            force_fallback_adapter: args.adaptador == "software",
            compatible_surface: None,
            apply_limit_buckets: false,
        }))
        .map_err(|e| format!("Nenhum adaptador de GPU encontrado: {e}"))?,
    };
    let limites = if args.limites == "webgl2" {
        wgpu::Limits::downlevel_webgl2_defaults()
    } else {
        wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adaptador.limits())
    };
    let (device, queue) = pollster::block_on(adaptador.request_device(&wgpu::DeviceDescriptor {
        label: None,
        required_features: adaptador.features() - wgpu::Features::all_experimental_mask(),
        required_limits: limites,
        experimental_features: wgpu::ExperimentalFeatures::disabled(),
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        trace: wgpu::Trace::default(),
    }))
    .map_err(|e| format!("Não foi possível criar o dispositivo wgpu: {e}"))?;
    Ok(Dispositivo {
        adaptador,
        device,
        queue,
        todos,
    })
}

/// Um `Renderizador` novo: com as capacidades reais da placa, ou com as de uma placa sem float
/// renderizável (`--sem-float`).
fn novo_renderizador(args: &Args, d: &Dispositivo) -> Renderizador {
    if args.sem_float {
        Renderizador::novo_com_capacidades(
            &d.device,
            &d.queue,
            vista3d::realista::Capacidades {
                hdr_renderizavel: false,
                ao_renderizavel: false,
                compute: false,
                limite_de_binding: 0,
                limite_de_buffer: 0,
                nome: "simulada (--sem-float)".into(),
            },
        )
    } else {
        Renderizador::novo(&d.device, &d.queue)
    }
}

/// Lado das fotos geradas pela bancada (`--fotos-com-relevo`), em texels.
const LADO_DAS_FOTOS_DA_BANCADA: u32 = 1024;

fn png_da_bancada(img: image::RgbaImage) -> Vec<u8> {
    let mut s = std::io::Cursor::new(Vec::new());
    img.write_to(&mut s, image::ImageFormat::Png)
        .expect("PNG da bancada");
    s.into_inner()
}

/// A foto de cor do material `k`: um veio ondulado com tons que mudam com `k`.
fn foto_de_cor(k: usize) -> Vec<u8> {
    let lado = LADO_DAS_FOTOS_DA_BANCADA;
    let mut img = image::RgbaImage::new(lado, lado);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let (fx, fy) = (x as f32, y as f32);
        let t = ((fy / 9.0 + (fx / 90.0).sin() * 2.0 + k as f32 * 0.37).sin() * 0.5) + 0.5;
        *p = image::Rgba([
            (200.0 - 60.0 * t) as u8,
            (150.0 - 50.0 * t) as u8,
            (100.0 - 40.0 * t) as u8,
            255,
        ]);
    }
    png_da_bancada(img)
}

/// O relevo do material `k` (normal map OpenGL, RGB = n x 0,5 + 0,5): ondas suaves.
fn relevo_de(k: usize) -> Vec<u8> {
    let lado = LADO_DAS_FOTOS_DA_BANCADA as usize;
    let altura = |x: usize, y: usize| {
        let (fx, fy) = (x as f32 * 0.05, y as f32 * 0.05);
        0.5 * (fx + k as f32).sin() * fy.cos()
    };
    let mut img = image::RgbaImage::new(lado as u32, lado as u32);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let (x, y) = (x as usize, y as usize);
        let xa = x.saturating_sub(1);
        let xb = (x + 1).min(lado - 1);
        let ya = y.saturating_sub(1);
        let yb = (y + 1).min(lado - 1);
        let dx = (altura(xb, y) - altura(xa, y)) * 4.0;
        let dy = (altura(x, yb) - altura(x, ya)) * 4.0;
        let c = (dx * dx + dy * dy + 1.0).sqrt();
        // OpenGL (+Y para cima): a linha da imagem cresce para baixo, então n_y = +dh/d(linha).
        let n = [-dx / c, dy / c, 1.0 / c];
        let cod = |v: f32| ((v * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
        *p = image::Rgba([cod(n[0]), cod(n[1]), cod(n[2]), 255]);
    }
    png_da_bancada(img)
}

/// A rugosidade do material `k` (tons de cinza, de 0,3 a 0,7).
fn rugosidade_de(k: usize) -> Vec<u8> {
    let lado = LADO_DAS_FOTOS_DA_BANCADA;
    let mut img = image::RgbaImage::new(lado, lado);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let t = 0.5 + 0.5 * ((x as f32 / 70.0 + y as f32 / 130.0 + k as f32).sin());
        let v = ((0.3 + 0.4 * t) * 255.0) as u8;
        *p = image::Rgba([v, v, v, 255]);
    }
    png_da_bancada(img)
}

/// A cozinha de teste com `n` materiais de foto (cor, relevo e rugosidade). Cada material vai
/// para um objeto da cozinha (em ordem; a geometria não muda).
fn cozinha_com_fotos(n: usize) -> CenaVista {
    let mut c = cozinha_de_teste();
    let objetos = c.objetos.len();
    for k in 0..n {
        let mut t = TexturaCena::foto(foto_de_cor(k), [600.0, 600.0]);
        t.mapas = MapasFoto {
            relevo: Some(ImagemDoCatalogo::nova(relevo_de(k))),
            rugosidade: Some(MapaDeRugosidade {
                imagem: ImagemDoCatalogo::nova(rugosidade_de(k)),
            }),
        };
        let indice = c.adicionar_textura(t);
        let mut a = Aparencia::opaca(&format!("Foto {}", k + 1), [128, 128, 128], 0.55, 0.0);
        a.textura_cor = Some(indice);
        let id = c.adicionar_aparencia(a);
        if objetos > 0 {
            let i = k % objetos;
            let malha = c.objetos[i].malha.clone().com_aparencia(id);
            c.objetos[i].malha = malha;
        }
    }
    c
}

/// O rótulo do relevo numa linha de medição.
fn rotulo_do_relevo(r: Option<bool>) -> &'static str {
    match r {
        None => "",
        Some(false) => " · relevo desligado",
        Some(true) => " · relevo ligado",
    }
}

fn mib(bytes: u64) -> f64 {
    bytes as f64 / 1_048_576.0
}

/// Uma cena da bancada: a cena, a câmera e como montar as opções (hora local, qualidade).
struct Cenario {
    nome: &'static str,
    cena: Arc<CenaVista>,
    camera: CameraVista,
    opcoes: fn(f64, QualidadeRealista) -> OpcoesRealista,
    /// Tem decorações pesadas: a bancada gera os níveis de detalhe e mede com e sem eles.
    pesada: bool,
}

fn cenarios(qual: &str, triangulos_de_decoracao: usize, fotos: usize) -> Vec<Cenario> {
    if fotos > 0 {
        return vec![Cenario {
            nome: "cozinha com fotos",
            cena: Arc::new(cozinha_com_fotos(fotos)),
            camera: camera_da_cozinha(),
            opcoes: opcoes_da_cozinha,
            pesada: false,
        }];
    }
    let cozinha = || Cenario {
        nome: "cozinha",
        cena: Arc::new(cozinha_de_teste()),
        camera: camera_da_cozinha(),
        opcoes: opcoes_da_cozinha,
        pesada: false,
    };
    let noite = || Cenario {
        nome: "noite",
        cena: Arc::new(cozinha_de_teste()),
        camera: camera_da_cozinha(),
        opcoes: |_, q| opcoes_da_cozinha_noite(q),
        pesada: false,
    };
    let espelho = || Cenario {
        nome: "espelho",
        cena: Arc::new(sala_do_espelho()),
        camera: camera_da_sala_do_espelho(),
        opcoes: |_, q| opcoes_da_sala_do_espelho(q),
        pesada: false,
    };
    let apartamento = || Cenario {
        nome: "apartamento",
        cena: Arc::new(apartamento_com(triangulos_de_decoracao)),
        camera: camera_do_apartamento(),
        opcoes: |_, q| opcoes_do_apartamento(q),
        pesada: true,
    };
    match qual {
        "cozinha" => vec![cozinha()],
        "noite" => vec![noite()],
        "espelho" => vec![espelho()],
        "apartamento" => vec![apartamento()],
        _ => vec![cozinha(), noite(), espelho(), apartamento()],
    }
}

/// O que ficou medido de uma qualidade, para o resumo.
struct Resultado {
    cenario: &'static str,
    nome: &'static str,
    primeiro_ms: f64,
    ceu_refeito_ms: f64,
    media_ms: f64,
    max_ms: f64,
    memoria_mib: f64,
    /// Tudo o que o driver alocou no dispositivo (inclui o buffer de vértices): `None` se o
    /// backend não informa.
    driver_mib: Option<f64>,
    pesada: bool,
    /// Com `--fotos-com-relevo`: o relevo das fotos desta medição (`None` sem o modo).
    relevo: Option<bool>,
}

fn executar(saida: &mut Saida, args: &Args) -> Result<Vec<Resultado>, String> {
    let inicio = Instant::now();
    linha!(saida, "Bancada do modo Realista (Axiordos Arq)");
    linha!(
        saida,
        "Sistema: {} {} | {} núcleos de CPU | versão do vista3d {}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::thread::available_parallelism().map_or(0, std::num::NonZero::get),
        env!("CARGO_PKG_VERSION")
    );
    linha!(saida, "Criando o dispositivo de GPU (sem janela) ...");
    let d = criar_dispositivo(args)?;
    let info = d.adaptador.get_info();
    linha!(saida, "");
    linha!(
        saida,
        "ADAPTADOR: {} | tipo {:?} | BACKEND {:?}",
        info.name,
        info.device_type,
        info.backend
    );
    linha!(
        saida,
        "Driver: {} {} | fornecedor {:#06x} | dispositivo {:#06x}",
        info.driver,
        info.driver_info,
        info.vendor,
        info.device
    );
    let outros: Vec<String> = d
        .todos
        .iter()
        .map(|i| format!("{} ({:?}, {:?})", i.name, i.device_type, i.backend))
        .collect();
    linha!(saida, "Adaptadores vistos: {}", outros.join("; "));
    let lim = d.device.limits();
    linha!(
        saida,
        "Limites pedidos ({}): textura 2D até {}, buffer uniforme até {} B, {} cores por passe",
        if args.limites == "webgl2" {
            "downlevel_webgl2 puro"
        } else {
            "como o Slint: downlevel_webgl2 e texturas do adaptador"
        },
        lim.max_texture_dimension_2d,
        lim.max_uniform_buffer_binding_size,
        lim.max_color_attachments
    );

    let ceu = match args.ceu.as_str() {
        "procedural" => Ceu::default(),
        "hdr" => Ceu::HdrEmbutido,
        caminho => {
            let bytes = std::fs::read(caminho)
                .map_err(|e| format!("Não foi possível ler {caminho}: {e}"))?;
            Ceu::Hdr(Arc::new(
                ler_hdr(&bytes).map_err(|e| format!("{caminho}: {e}"))?,
            ))
        }
    };
    if args.exportar {
        exportar_bancada(saida, args, &d, &ceu)?;
        return Ok(Vec::new());
    }
    let mut r = novo_renderizador(args, &d);
    linha!(
        saida,
        "Metas: imagem final < {:.0} s e memória de GPU < {:.0} MiB",
        META_TEMPO_MS / 1000.0,
        META_MEMORIA_MIB
    );
    let qualidades: Vec<(&'static str, QualidadeRealista)> = match args.qualidade.as_str() {
        "navegacao" => vec![("navegação", QualidadeRealista::navegacao())],
        "final" => vec![("imagem final", QualidadeRealista::imagem_final())],
        _ => vec![
            ("navegação", QualidadeRealista::navegacao()),
            ("imagem final", QualidadeRealista::imagem_final()),
        ],
    };
    let todos = cenarios(&args.cena, args.triangulos, args.fotos_com_relevo);
    let camera = todos[0].camera;
    // Com fotos, cada qualidade é medida com o relevo desligado e ligado (mesma cena e câmera).
    let relevos: Vec<Option<bool>> = if args.fotos_com_relevo > 0 {
        vec![Some(false), Some(true)]
    } else {
        vec![None]
    };
    let combinacoes: Vec<(&'static str, QualidadeRealista, Option<bool>)> = qualidades
        .iter()
        .flat_map(|(n, q)| relevos.iter().map(move |r| (*n, *q, *r)))
        .collect();
    let mut resultados = Vec::new();
    for cenario in &todos {
        let Cenario { cena, camera, .. } = cenario;
        let triangulos: usize = cena.objetos.iter().map(|o| o.malha.triangulos.len()).sum();
        linha!(saida, "");
        linha!(
            saida,
            "##### Cena {}: {} objetos, {} triângulos ({} de vidro), {} aparências, {} texturas, {} luzes | quadro {}x{} | céu {}",
            cenario.nome,
            cena.objetos.len(),
            triangulos,
            triangulos_de_vidro(cena),
            cena.aparencias.len(),
            cena.texturas.len(),
            (cenario.opcoes)(args.hora, QualidadeRealista::navegacao())
                .luzes
                .len(),
            args.largura,
            args.altura,
            args.ceu
        );
        // Cena pesada: gera os níveis de detalhe uma vez (como o app faz, fora do quadro) e mede.
        let niveis = cenario.pesada.then(|| gerar_niveis_medindo(saida, cena));
        for (nome, qualidade, relevo) in combinacoes.clone() {
            // Um `Renderizador` novo para cada qualidade: o primeiro quadro é sempre **frio**
            // (pipelines, céu e texturas feitos agora), como o primeiro clique em "imagem final".
            r = novo_renderizador(args, &d);
            r.definir_cena(cena.clone(), camera.alvo);
            let mut opcoes: OpcoesRealista = (cenario.opcoes)(args.hora, qualidade);
            opcoes.ceu = ceu.clone();
            opcoes.compatibilidade = args.compatibilidade;
            if let Some(b) = relevo {
                opcoes.relevo_das_fotos = b;
            }
            if let Some(ev) = args.ev {
                opcoes.exposicao_ev = ev;
            }
            if !matches!(ceu, Ceu::Procedural { .. }) {
                // O HDR embutido tem o sol a 36° do norte e 10° de altura.
                opcoes.sol.origem = OrigemDoSol::Manual {
                    azimute_graus: 36.0,
                    altura_graus: 10.0,
                };
            }
            let mut desenhar = |opcoes: &OpcoesRealista| -> f64 {
                let t = Instant::now();
                r.desenhar(
                    camera,
                    &OpcoesDesenho {
                        modo: ModoVista::Realista,
                        realista: Some(opcoes),
                        ..OpcoesDesenho::default()
                    },
                    args.largura,
                    args.altura,
                );
                let _ = d.device.poll(wgpu::PollType::wait_indefinitely());
                t.elapsed().as_secs_f64() * 1000.0
            };
            linha!(saida, "");
            linha!(saida, "== Qualidade: {nome}{} ==", rotulo_do_relevo(relevo));
            let primeiro = desenhar(&opcoes);
            linha!(
                saida,
                "primeiro quadro, frio (shaders + texturas + céu): {primeiro:8.1} ms"
            );
            let mut outra = opcoes.clone();
            if let OrigemDoSol::Geografica(l) = &mut outra.sol.origem {
                l.hora_local += 0.5;
            }
            let ceu_novo = desenhar(&outra);
            linha!(
                saida,
                "quadro com o céu refeito (hora +0,5 h): {ceu_novo:8.1} ms"
            );
            // Volta à hora pedida (refaz o céu de novo) e mede com a cena parada.
            desenhar(&opcoes);
            let mut tempos = Vec::new();
            for _ in 0..args.quadros {
                tempos.push(desenhar(&opcoes));
            }
            let media = tempos.iter().sum::<f64>() / tempos.len() as f64;
            let max = tempos.iter().copied().fold(0.0, f64::max);
            let min = tempos.iter().copied().fold(f64::MAX, f64::min);
            linha!(
                saida,
                "{} quadros parados: média {media:8.1} ms | mínimo {min:8.1} ms | máximo {max:8.1} ms",
                tempos.len()
            );
            let estimada = memoria_estimada_completa(
                args.largura,
                args.altura,
                &opcoes,
                &ConteudoDaCena {
                    triangulos,
                    aparencias: cena.aparencias.len(),
                    texturas: camadas_necessarias(
                        &texturas_efetivas(&cena.texturas, opcoes.relevo_das_fotos),
                        vista3d::realista::render::CAMADAS_MAXIMAS_TEXTURA,
                    ),
                    com_espelho: cenario.nome == "espelho",
                    triangulos_de_vidro: triangulos_de_vidro(cena),
                    indireta_da_vista: 0,
                },
            );
            let alocada = r.memoria_realista().unwrap_or_default();
            linha!(
                saida,
                "memória de GPU (recursos do Realista): estimada {:.1} MiB | alocada {:.1} MiB",
                estimada.total_mib(),
                alocada.total_mib()
            );
            linha!(
                saida,
                "  alvos {:.1} | sombras {:.1} | céu {:.1} | materiais+BRDF {:.3} | aparência por vértice {:.2} | texturas {:.1} | luzes {:.2} | espelhos {:.1} (MiB)",
                mib(alocada.alvos),
                mib(alocada.sombra),
                mib(alocada.ceu),
                mib(alocada.materiais + alocada.tabela_brdf),
                mib(alocada.geometria),
                mib(alocada.texturas),
                mib(alocada.luzes),
                mib(alocada.espelhos)
            );
            for aviso in r.avisos_realista() {
                linha!(saida, "  AVISO: {aviso}");
            }
            match d.device.generate_allocator_report() {
                Some(rel) => linha!(
                    saida,
                    "  alocador do driver (tudo no dispositivo, inclui o buffer de vértices e os alvos de id): {:.1} MiB em uso, {:.1} MiB reservados",
                    mib(rel.total_allocated_bytes),
                    mib(rel.total_reserved_bytes)
                ),
                None => linha!(
                    saida,
                    "  alocador do driver: este backend não informa (vale a conta acima)"
                ),
            }
            if let Some((hdr, ao)) = r.formatos_dos_alvos_realista() {
                linha!(
                    saida,
                    "  modo de compatibilidade pedido: {:?} | alvos de cor {hdr:?}, de oclusão {ao:?}",
                    args.compatibilidade
                );
            }
            linha!(
                saida,
                "  buffer de vértices da malha completa {:.1} MiB | níveis de detalhe na GPU {:.1} MiB",
                mib(r.memoria_da_malha()),
                mib(r.memoria_dos_niveis())
            );
            if let Some(est) = r.estatisticas_realista() {
                linha!(
                    saida,
                    "  último quadro: {} objetos desenhados, {} recortados pela visão, {} em nível simplificado, {} triângulos, {} chamadas",
                    est.objetos,
                    est.recortados,
                    est.com_nivel,
                    est.triangulos,
                    est.chamadas
                );
            }
            if let (Some(niveis), "navegação") = (&niveis, nome) {
                medir_niveis(saida, args, &d, &mut r, cenario, &opcoes, niveis);
            }
            if let Some(pasta) = &args.salvar {
                let img = r.ler_imagem_cor().ok_or("sem imagem de cor para salvar")?;
                std::fs::create_dir_all(pasta)
                    .map_err(|e| format!("Não foi possível criar a pasta {pasta}: {e}"))?;
                let nome_arquivo = format!(
                    "{pasta}/{}-{}-{}-{:02}h{:02}.png",
                    cenario.nome,
                    if nome == "navegação" {
                        "navegacao"
                    } else {
                        "final"
                    },
                    args.ceu.rsplit(['/', '\\']).next().unwrap_or("ceu"),
                    args.hora.floor() as i32,
                    (args.hora.fract() * 60.0).round() as i32
                );
                image::save_buffer(
                    &nome_arquivo,
                    &img.dados,
                    img.largura,
                    img.altura,
                    image::ColorType::Rgba8,
                )
                .map_err(|e| format!("Não foi possível gravar {nome_arquivo}: {e}"))?;
                linha!(saida, "PNG: {nome_arquivo}");
            }
            let driver_mib_depois = d
                .device
                .generate_allocator_report()
                .map(|r| mib(r.total_allocated_bytes));
            resultados.push(Resultado {
                cenario: cenario.nome,
                nome,
                primeiro_ms: primeiro,
                ceu_refeito_ms: ceu_novo,
                media_ms: media,
                max_ms: max,
                memoria_mib: alocada.total_mib(),
                driver_mib: driver_mib_depois,
                pesada: cenario.pesada,
                relevo,
            });
        }
    }

    if args.fotos_com_relevo > 0 {
        linha!(saida, "");
        linha!(
            saida,
            "== Relevo das texturas (fotos): ligado contra desligado =="
        );
        for q in ["navegação", "imagem final"] {
            let desligado = resultados
                .iter()
                .find(|x| x.nome == q && x.relevo == Some(false));
            let ligado = resultados
                .iter()
                .find(|x| x.nome == q && x.relevo == Some(true));
            if let (Some(a), Some(b)) = (desligado, ligado) {
                let dt = (b.media_ms / a.media_ms - 1.0) * 100.0;
                let dm = (b.memoria_mib / a.memoria_mib - 1.0) * 100.0;
                let veredito = if dt > 10.0 || dm > 10.0 {
                    "piora acima de 10 %: o padrão RELEVO_DAS_FOTOS_PADRAO vira false"
                } else {
                    "dentro da regra dos 10 %"
                };
                linha!(
                    saida,
                    "{q}: tempo médio {:.1} -> {:.1} ms ({dt:+.1} %) | memória {:.1} -> {:.1} MiB ({dm:+.1} %) | {veredito}",
                    a.media_ms,
                    b.media_ms,
                    a.memoria_mib,
                    b.memoria_mib
                );
            }
        }
    }

    // Referência: o modo Maquete (o mais leve dos modos de sólido) no mesmo quadro.
    linha!(saida, "");
    linha!(
        saida,
        "== Referência: modo Maquete, mesma cena e tamanho =="
    );
    let maquete = |r: &mut Renderizador| -> f64 {
        let t = Instant::now();
        r.desenhar(
            &camera,
            &OpcoesDesenho {
                modo: ModoVista::Maquete {
                    variante: VarianteMaquete::Colorida,
                },
                ..OpcoesDesenho::default()
            },
            args.largura,
            args.altura,
        );
        let _ = d.device.poll(wgpu::PollType::wait_indefinitely());
        t.elapsed().as_secs_f64() * 1000.0
    };
    maquete(&mut r);
    let tempos: Vec<f64> = (0..args.quadros).map(|_| maquete(&mut r)).collect();
    linha!(
        saida,
        "{} quadros: média {:.1} ms | máximo {:.1} ms",
        tempos.len(),
        tempos.iter().sum::<f64>() / tempos.len() as f64,
        tempos.iter().copied().fold(0.0, f64::max)
    );
    linha!(
        saida,
        "Depois do Maquete, a memória do Realista caiu para {:.1} MiB (alvos e sombras soltos).",
        r.memoria_realista().unwrap_or_default().total_mib()
    );
    linha!(
        saida,
        "Os níveis de detalhe saem da GPU junto com o Realista: {:.1} MiB depois do Maquete (buffer da malha completa {:.1} MiB).",
        mib(r.memoria_dos_niveis()),
        mib(r.memoria_da_malha())
    );

    linha!(saida, "");
    linha!(saida, "== RESUMO ==");
    linha!(
        saida,
        "Adaptador: {} | backend {:?} | {:?}",
        info.name,
        info.backend,
        info.device_type
    );
    for res in &resultados {
        linha!(
            saida,
            "{:8} {:13}: primeiro quadro {:7.0} ms | céu refeito {:7.0} ms | média {:7.0} ms | máximo {:7.0} ms | memória do Realista {:6.1} MiB | tudo no dispositivo (alocador) {}",
            res.cenario,
            res.nome,
            res.primeiro_ms,
            res.ceu_refeito_ms,
            res.media_ms,
            res.max_ms,
            res.memoria_mib,
            res.driver_mib
                .map_or("não informado".to_string(), |m| format!("{m:.1} MiB"))
        );
    }
    for f in resultados.iter().filter(|x| x.nome == "imagem final") {
        let situacao = |ok: bool| if ok { "ATENDIDA" } else { "NÃO atendida" };
        // A memória que vale é a de tudo o que o driver alocou no dispositivo (inclui o buffer de
        // vértices da cena e os alvos de id), quando o backend informa.
        let total = f.driver_mib.unwrap_or(f.memoria_mib);
        let memoria = format!(
            "meta de memória (< {:.0} MiB, {:.0} MiB no dispositivo): {}",
            META_MEMORIA_MIB,
            total,
            situacao(total < META_MEMORIA_MIB)
        );
        if f.pesada {
            // A meta de 2 s é da cozinha (1500 triângulos); numa cena de ~2 milhões de triângulos
            // o tempo é informativo.
            linha!(
                saida,
                "Cena {}: tempo da imagem final: primeiro quadro {:.0} ms, média parada {:.0} ms (a meta de 2 s não se aplica: cena de ~2 milhões de triângulos) | {memoria}",
                f.cenario,
                f.primeiro_ms,
                f.media_ms
            );
            continue;
        }
        // O tempo só é atendido se o primeiro quadro frio **e** a média dos parados ficam abaixo.
        let frio = f.primeiro_ms < META_TEMPO_MS;
        let parado = f.media_ms < META_TEMPO_MS;
        linha!(
            saida,
            "Cena {}: meta de tempo (imagem final < {:.0} s): {} (primeiro quadro frio {:.0} ms: {}; média parada {:.0} ms: {}) | {memoria}",
            f.cenario,
            META_TEMPO_MS / 1000.0,
            situacao(frio && parado),
            f.primeiro_ms,
            situacao(frio),
            f.media_ms,
            situacao(parado)
        );
    }
    if resultados.iter().any(|x| x.nome == "imagem final") {
        linha!(
            saida,
            "O primeiro quadro é frio (Renderizador novo: compila os shaders, gera as texturas na GPU e calcula o céu na CPU); a média é a de uma imagem final com a cena já pronta."
        );
    }
    linha!(
        saida,
        "Duração total da bancada: {:.1} s",
        inicio.elapsed().as_secs_f64()
    );
    Ok(resultados)
}

/// Gera os níveis de detalhe da cena duas vezes, em sequência (uma thread, como o navegador) e em
/// paralelo (como o app: metade dos núcleos), e imprime os tempos, as contagens e o erro de
/// cada nível.
fn gerar_niveis_medindo(saida: &mut Saida, cena: &Arc<CenaVista>) -> Arc<NiveisDaCena> {
    let config = ConfigNiveis::default();
    // Uma thread, em fatias de 2000 colapsos como o navegador faria: o tempo da maior fatia é o
    // quanto uma aba travaria de cada vez.
    const FATIA: usize = 2000;
    let t = Instant::now();
    let cache_seq = CacheDeNiveis::novo();
    let mut gerador = vista3d::simplificacao::GeradorDaCena::novo(cena, config.clone());
    let (mut chamadas, mut maior_fatia) = (0usize, 0.0f64);
    loop {
        let t_fatia = Instant::now();
        let fim = gerador.avancar(cena, &cache_seq, FATIA);
        maior_fatia = maior_fatia.max(t_fatia.elapsed().as_secs_f64() * 1000.0);
        chamadas += 1;
        if fim {
            break;
        }
    }
    let sequencial = gerador.concluir();
    let seg_sequencial = t.elapsed().as_secs_f64();
    linha!(
        saida,
        "  em fatias de {FATIA} colapsos (como o navegador): {chamadas} chamadas, a maior levou {maior_fatia:.0} ms"
    );
    let cache = CacheDeNiveis::novo();
    let fios = vista3d::simplificacao::fios_padrao();
    let t = Instant::now();
    let niveis = NiveisDaCena::gerar_em_paralelo(cena, &cache, &config, fios);
    let segundos = t.elapsed().as_secs_f64();
    assert_eq!(niveis.chaves, sequencial.chaves);
    let pesados: usize = cena
        .objetos
        .iter()
        .enumerate()
        .filter(|(i, _)| matches!(niveis.por_objeto.get(*i), Some(Some(_))))
        .map(|(_, o)| o.malha.triangulos.len())
        .sum();
    linha!(
        saida,
        "NÍVEIS DE DETALHE: {} objetos com níveis ({} triângulos nas malhas completas), {} entradas no cache",
        niveis.objetos_com_niveis(),
        pesados,
        cache.len()
    );
    let por_milhao = |s: f64| s / (pesados.max(1) as f64 / 1.0e6);
    linha!(
        saida,
        "  tempo de geração: {seg_sequencial:.1} s em 1 thread ({:.1} s por milhão de triângulos) | {segundos:.1} s em {fios} threads ({:.1} s por milhão)",
        por_milhao(seg_sequencial),
        por_milhao(segundos)
    );
    let mut soma_por_nivel: Vec<usize> = Vec::new();
    let mut pior_erro: Vec<f64> = Vec::new();
    for n in niveis.por_objeto.iter().flatten() {
        for (k, nivel) in n.niveis.iter().enumerate() {
            if soma_por_nivel.len() <= k {
                soma_por_nivel.resize(k + 1, 0);
                pior_erro.resize(k + 1, 0.0);
            }
            soma_por_nivel[k] += nivel.malha.triangulos.len();
            pior_erro[k] = f64::max(pior_erro[k], nivel.erro_mm);
        }
    }
    for (k, (t, e)) in soma_por_nivel.iter().zip(&pior_erro).enumerate() {
        linha!(
            saida,
            "  nível {}: {} triângulos no total, erro máximo medido {:.2} mm",
            k + 1,
            t,
            e
        );
    }
    Arc::new(niveis)
}

/// Mede a navegação do apartamento sem níveis, com níveis e sem o recorte pela visão.
fn medir_niveis(
    saida: &mut Saida,
    args: &Args,
    d: &Dispositivo,
    r: &mut Renderizador,
    cenario: &Cenario,
    opcoes: &OpcoesRealista,
    niveis: &Arc<NiveisDaCena>,
) {
    linha!(saida, "  -- navegação: níveis de detalhe e recorte --");
    let t = Instant::now();
    r.definir_niveis(niveis.clone());
    linha!(
        saida,
        "  entregar os níveis à vista (definir_niveis, sem refazer a malha completa; o buffer dos níveis sai no primeiro quadro abaixo): {:.1} ms; {} objetos com níveis",
        t.elapsed().as_secs_f64() * 1000.0,
        r.objetos_com_niveis()
    );
    let casos = [
        ("sem níveis, sem recorte", false, false),
        ("sem níveis, com recorte", false, true),
        ("com níveis, com recorte", true, true),
    ];
    for (rotulo, simplificar, recortar) in casos {
        let mut o = opcoes.clone();
        o.qualidade.simplificar_malhas = simplificar;
        o.qualidade.recorte_pela_visao = recortar;
        let quadro = |r: &mut Renderizador| -> f64 {
            let t = Instant::now();
            r.desenhar(
                &cenario.camera,
                &OpcoesDesenho {
                    modo: ModoVista::Realista,
                    realista: Some(&o),
                    ..OpcoesDesenho::default()
                },
                args.largura,
                args.altura,
            );
            let _ = d.device.poll(wgpu::PollType::wait_indefinitely());
            t.elapsed().as_secs_f64() * 1000.0
        };
        let primeiro = quadro(r);
        let tempos: Vec<f64> = (0..args.quadros).map(|_| quadro(r)).collect();
        let media = tempos.iter().sum::<f64>() / tempos.len() as f64;
        let minimo = tempos.iter().copied().fold(f64::MAX, f64::min);
        let est = r.estatisticas_realista().unwrap_or_default();
        linha!(
            saida,
            "  {rotulo:24}: primeiro {primeiro:8.1} ms | média {media:8.1} ms | mínimo {minimo:8.1} ms | {} objetos, {} recortados, {} em nível, {:.2} M triângulos, {} chamadas",
            est.objetos,
            est.recortados,
            est.com_nivel,
            f64::from(est.triangulos) / 1.0e6,
            est.chamadas
        );
    }
    linha!(
        saida,
        "  níveis de detalhe na GPU: {:.1} MiB (malha completa: {:.1} MiB)",
        mib(r.memoria_dos_niveis()),
        mib(r.memoria_da_malha())
    );
    if let Some(rel) = d.device.generate_allocator_report() {
        linha!(
            saida,
            "  alocador do driver com os níveis: {:.1} MiB em uso, {:.1} MiB reservados",
            mib(rel.total_allocated_bytes),
            mib(rel.total_reserved_bytes)
        );
    }
}

/// Uma linha de `/proc/self/status` em KiB (Linux; 0 nos outros sistemas).
fn kib_do_processo(campo: &str) -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|t| {
            t.lines()
                .find(|l| l.starts_with(campo))
                .and_then(|l| l.split_whitespace().nth(1).and_then(|n| n.parse().ok()))
        })
        .unwrap_or(0)
}

/// `--exportar`: o tempo e a memória de exportar a imagem final (com ou sem os passes).
fn exportar_bancada(
    saida: &mut Saida,
    args: &Args,
    d: &Dispositivo,
    ceu: &Ceu,
) -> Result<(), String> {
    use vista3d::exportacao::{PedidoExportacao, memoria_da_exportacao};
    let cenario = cenarios(
        if args.cena == "todas" {
            "cozinha"
        } else {
            &args.cena
        },
        args.triangulos,
        args.fotos_com_relevo,
    )
    .into_iter()
    .next()
    .ok_or("cena desconhecida")?;
    let cena = &cenario.cena;
    let mut opcoes = (cenario.opcoes)(args.hora, QualidadeRealista::imagem_final());
    opcoes.ceu = ceu.clone();
    let triangulos: usize = cena.objetos.iter().map(|o| o.malha.triangulos.len()).sum();
    let conteudo = ConteudoDaCena {
        triangulos,
        aparencias: cena.aparencias.len(),
        texturas: camadas_necessarias(
            &texturas_efetivas(&cena.texturas, opcoes.relevo_das_fotos),
            vista3d::realista::render::CAMADAS_MAXIMAS_TEXTURA,
        ),
        com_espelho: cenario.nome == "espelho",
        triangulos_de_vidro: triangulos_de_vidro(cena),
        indireta_da_vista: 0,
    };
    let limite = d.device.limits().max_texture_dimension_2d;
    let est = memoria_da_exportacao(
        args.largura,
        args.altura,
        limite,
        &opcoes,
        args.passes,
        &conteudo,
    )
    .map_err(|e| e.to_string())?;
    linha!(
        saida,
        "\n##### EXPORTAÇÃO da cena {} ({} objetos, {} triângulos): {}x{} {} | limite de textura {} | {} bloco(s), maior alvo {}x{}",
        cenario.nome,
        cena.objetos.len(),
        triangulos,
        args.largura,
        args.altura,
        if args.passes {
            "COM passes"
        } else {
            "SEM passes"
        },
        limite,
        est.blocos,
        est.maior_alvo.0,
        est.maior_alvo.1
    );
    linha!(
        saida,
        "estimativa: GPU {:.1} MiB (Realista {:.1} + Renderizador {:.1} + passes {:.1} + leitura {:.1}) | processo {:.1} MiB (cor {:.1} + passes {:.1} + PNG, pior caso {:.1} + leitura {:.1}) | total {:.1} MiB",
        mib(est.gpu_total()),
        est.gpu_realista.total_mib(),
        mib(est.gpu_renderizador),
        mib(est.gpu_passes),
        mib(est.gpu_leitura),
        mib(est.cpu_total()),
        mib(est.cpu_cor),
        mib(est.cpu_passes),
        mib(est.cpu_png),
        mib(est.cpu_leitura),
        est.total_mib()
    );
    let mut r = novo_renderizador(args, d);
    r.definir_cena(cena.clone(), cenario.camera.alvo);
    let rss_antes = kib_do_processo("VmRSS:");
    let mut pedido = PedidoExportacao::nova(args.largura, args.altura, &opcoes);
    if args.passes {
        pedido = pedido.com_passes();
    }
    if cenario.nome != "espelho" {
        // A ordem dos grupos do protótipo (cinza = índice · 20): a cozinha de teste.
        pedido.ordem_dos_grupos = vista3d::exemplos::GRUPOS_DO_PROTOTIPO
            .iter()
            .map(|s| (*s).to_string())
            .collect();
    }
    let exportar = |r: &mut Renderizador, gravar: bool| -> Result<(f64, f64, usize), String> {
        let t = Instant::now();
        let img = r
            .exportar_imagem(&cenario.camera, &pedido, None)
            .map_err(|e| e.to_string())?;
        let _ = d.device.poll(wgpu::PollType::wait_indefinitely());
        let ms_imagem = t.elapsed().as_secs_f64() * 1000.0;
        // O que o app grava: o PNG da imagem e, com passes, os 8 arquivos (PNG + JSON).
        let mut bytes = img.png_da_cor(&[]).map_err(|e| e.to_string())?.len();
        if let Some(p) = &img.passes {
            for a in p.arquivos("bancada", &[]).map_err(|e| e.to_string())? {
                bytes += a.bytes.len();
                if gravar && let Some(pasta) = &args.salvar {
                    let _ = std::fs::create_dir_all(pasta);
                    let _ = std::fs::write(format!("{pasta}/{}", a.nome), &a.bytes);
                }
            }
        }
        if gravar && let Some(pasta) = &args.salvar {
            let _ = std::fs::create_dir_all(pasta);
            let _ = std::fs::write(
                format!("{pasta}/bancada.png"),
                img.png_da_cor(&[]).map_err(|e| e.to_string())?,
            );
        }
        Ok((ms_imagem, t.elapsed().as_secs_f64() * 1000.0, bytes))
    };
    let (frio_img, frio_tudo, bytes) = exportar(&mut r, true)?;
    linha!(
        saida,
        "exportação FRIA: imagem{} {frio_img:8.0} ms | com a codificação dos PNG {frio_tudo:8.0} ms | arquivos {:.1} MiB",
        if args.passes { " e passes" } else { "" },
        mib(bytes as u64)
    );
    let (mut imgs, mut tudos) = (Vec::new(), Vec::new());
    for _ in 0..args.quadros.min(5) {
        let (a, b, _) = exportar(&mut r, false)?;
        imgs.push(a);
        tudos.push(b);
    }
    let media = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
    linha!(
        saida,
        "{} exportações com a cena pronta: imagem{} média {:8.0} ms (máx {:.0}) | com os PNG média {:8.0} ms",
        imgs.len(),
        if args.passes { " e passes" } else { "" },
        media(&imgs),
        imgs.iter().copied().fold(0.0, f64::max),
        media(&tudos)
    );
    let alocada = r.memoria_realista().unwrap_or_default();
    linha!(
        saida,
        "memória de GPU medida: Realista {:.1} MiB (alvos {:.1}) | alvos dos passes {:.1} MiB (agora; soltos ao fim)",
        alocada.total_mib(),
        mib(alocada.alvos),
        mib(r.memoria_dos_passes())
    );
    match d.device.generate_allocator_report() {
        Some(rel) => linha!(
            saida,
            "alocador do driver (tudo no dispositivo): {:.1} MiB em uso, {:.1} MiB reservados",
            mib(rel.total_allocated_bytes),
            mib(rel.total_reserved_bytes)
        ),
        None => linha!(saida, "alocador do driver: este backend não informa"),
    }
    linha!(
        saida,
        "memória do processo: RSS antes {:.0} MiB | RSS agora {:.0} MiB | PICO (VmHWM) {:.0} MiB",
        rss_antes as f64 / 1024.0,
        kib_do_processo("VmRSS:") as f64 / 1024.0,
        kib_do_processo("VmHWM:") as f64 / 1024.0
    );
    Ok(())
}

/// Mensagem do último pânico (para o relatório; o programa não fecha sem mostrá-la).
static PANICO: Mutex<String> = Mutex::new(String::new());

fn grava_relatorio(args: &Args, texto: &str) {
    let destino = args.relatorio.clone().unwrap_or_else(|| {
        std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|p| p.join(NOME_DO_RELATORIO)))
            .unwrap_or_else(|| PathBuf::from(NOME_DO_RELATORIO))
    });
    // BOM de UTF-8: o Bloco de Notas mais antigo do Windows abre o arquivo com os acentos certos.
    let conteudo = format!("\u{feff}{texto}");
    match std::fs::write(&destino, conteudo) {
        Ok(()) => println!("\nRelatório gravado em: {}", destino.display()),
        Err(e) => println!(
            "\nNão foi possível gravar o relatório em {}: {e}\n(copie o texto acima e envie)",
            destino.display()
        ),
    }
}

fn main() {
    let args = ler_args();
    std::panic::set_hook(Box::new(|info| {
        if let Ok(mut m) = PANICO.lock() {
            *m = info.to_string();
        }
    }));
    let mut saida = Saida::default();
    let resultado =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| executar(&mut saida, &args)));
    let mut falhou = false;
    match resultado {
        Ok(Ok(_)) => {}
        Ok(Err(erro)) => {
            falhou = true;
            linha!(saida, "");
            linha!(saida, "ERRO: {erro}");
        }
        Err(_) => {
            falhou = true;
            let msg = PANICO.lock().map(|m| m.clone()).unwrap_or_default();
            linha!(saida, "");
            linha!(saida, "ERRO INESPERADO (a bancada parou): {msg}");
        }
    }
    grava_relatorio(&args, &saida.texto);
    if args.pausa {
        println!("\nPressione Enter para fechar ...");
        let mut resto = String::new();
        let _ = std::io::stdin().read_line(&mut resto);
    }
    if falhou {
        std::process::exit(1);
    }
}
