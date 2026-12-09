//! Bancada da luz indireta (fase B, PR B1): mede a BVH e o caminho de luz de referência da CPU e
//! grava os PNG para olhar.
//!
//! ```text
//! cargo run --release -p vista3d --example bancada_indireta -- [opções]
//!
//!   --cena C             cozinha, cornell, apartamento ou todas (padrão: as três, uma depois da outra).
//!                        O apartamento tem ~2,8 milhões de triângulos (o máximo que a placa aceita
//!                        no buffer de vértices): só a BVH é medida, a imagem usa `--imagem-apartamento`
//!   --largura L --altura A   tamanho da imagem (padrão 960 540)
//!   --amostras N         amostras por pixel das imagens gravadas (padrão 64)
//!   --fios N             threads (0 = todos os núcleos, o padrão)
//!   --salvar PASTA       grava os PNG (direta da CPU, indireta, soma) de cada cena em PASTA
//!   --ev EV              exposição dos PNG (padrão: a das opções da cena)
//!   --qualidade-bvh Q    rapida, media (padrão) ou lenta
//!   --folha N            triângulos por folha (1 a 8; padrão 4)
//!   --triangulos-total N apartamento: triângulos da cena toda (padrão 2 790 000)
//!   --imagem-apartamento também renderiza o apartamento (sem níveis de detalhe: a BVH de 2,8 M)
//!   --medir-taxa         mede as amostras por segundo a 1080p e a 540p em cada cena
//!   --placa-real         a bancada da PLACA REAL (B3): em 1080p (ou no `--largura`/`--altura`
//!                        dado), na cozinha e no apartamento (`--cena`), com o G-buffer da vista,
//!                        mede o custo de GPU por passada (timestamp), a compilação do pipeline, e
//!                        simula o laço de 60 Hz pelo `Renderizador`: parede por quadro, lote,
//!                        amostras por segundo e o tempo até 64 e 1024 amostras, com e sem a
//!                        consulta de tempo. Grava um relatório .txt (ver abaixo). Sem as outras
//!                        medidas (BVH da CPU, taxa da CPU, PNG)
//!   --backend B          dx12, vulkan, gl ou metal (só a bancada da placa real; equivale a
//!                        `WGPU_BACKEND`, mas dá erro se o nome for desconhecido)
//!   --adaptador A        programa (padrão), baixo ou alto. `programa` abre a placa como o app abre
//!                        (backends do Slint, preferência de energia nenhuma, `WGPU_ADAPTER_NAME`);
//!                        `baixo` é a integrada primeiro, `alto` a dedicada primeiro. O relatório
//!                        diz qual placa o app escolheria e se a rodada mediu essa
//!   --apartamento-em LxA o tamanho do quadro SÓ no apartamento (por exemplo `960x540`), para a placa
//!                        integrada: uma passada de 1080p no apartamento leva de 1,5 a 2 s nela e
//!                        encosta no TDR do Windows (2 s). O `--largura`/`--altura` valem para as
//!                        outras cenas
//!   --ab-pilha           (com --placa-real) a rodada A/B das variantes do shader em vez dos laços:
//!                        passadas inteiras com a pilha da travessia em memória de grupo de 64 níveis
//!                        (o padrão), 8 x 4, `var<private>` e a de 32 níveis com a BVH limitada,
//!                        com o custo por passada (timestamp) e as amostras por segundo de cada uma.
//!                        As mesmas variantes valem fora da rodada pelas variáveis
//!                        `AXIORDOS_PILHA_INDIRETA` (grupo, privada, grupo32) e
//!                        `AXIORDOS_GRUPO_INDIRETA` (8x8, 8x4, 4x8)
//!   --resolucao-indireta cheia|meia   (com --placa-real) a resolução da luz indireta na vista:
//!                        `meia` (padrão do app) traça 1 pixel por bloco 2x2 e reconstrói na
//!                        composição com o G-buffer; `cheia` traça um por pixel. O relatório diz qual
//!   --rebatimentos N     (com --placa-real) os rebatimentos do caminho de luz da prévia (padrão do
//!                        app: 3). A referência da CPU e o `--gpu` usam o padrão do caminho (também 3)
//!   --hz N               a tela simulada (padrão 60)
//!   --limite-s N         o máximo de segundos de cada laço (padrão 90)
//!   --relatorio ARQ      onde gravar o relatório (padrão:
//!                        `relatorio-bancada-indireta[-backend]-adaptador.txt` ao lado do executável)
//!   --pausa              espera Enter no fim (duplo clique no Windows)
//!   --gpu                faz o mesmo no compute da GPU (a que o programa abriria: `WGPU_ADAPTER_NAME`
//!                        escolhe; sem placa, o lavapipe): amostras/s, memória e, com `--salvar`, os PNG
//!                        `*-gpu-indireta.png` e `*-gpu-ceu-visivel.png`
//! ```
//!
//! Imprime, por cena: o tempo de montagem da BVH (conversão e árvore), a memória dos buffers planos
//! (o que o B2 sobe para a GPU), o pico de memória do processo (VmHWM, Linux), e as amostras por
//! segundo da CPU.

use std::path::PathBuf;
use std::time::Instant;

#[path = "bancada_indireta/placa.rs"]
mod placa;

use vista3d::abertura::{DispositivoAberto, abrir_dispositivo};
use vista3d::exemplos::{
    apartamento_com, camera_da_cozinha, camera_do_apartamento, camera_do_cornell, cornell_de_teste,
    cozinha_de_teste, opcoes_da_cozinha, opcoes_do_apartamento, opcoes_do_cornell,
};
use vista3d::realista::indireta::acumulador::{Acumulador, acumular, gravar_png};
use vista3d::realista::indireta::gpu::{
    AcumuladorGpu, BvhNaGpu, CaminhoGpu, ConfigGpu, FontesNaGpu, LimitesDeEnvio, Primario,
};
use vista3d::realista::indireta::{
    BvhPlana, ContextoDoCaminho, FontesDeLuz, LARGURA_DO_CEU, OpcoesBvh, OpcoesCaminho,
    QualidadeBvh, montar,
};
use vista3d::{CameraVista, CenaVista, OpcoesRealista, QualidadeRealista};

struct Args {
    cena: String,
    largura: u32,
    altura: u32,
    amostras: u32,
    fios: usize,
    salvar: Option<PathBuf>,
    ev: Option<f32>,
    qualidade_bvh: QualidadeBvh,
    folha: u32,
    triangulos_total: usize,
    imagem_apartamento: bool,
    medir_taxa: bool,
    gpu: bool,
    /// A bancada da placa real (`placa.rs`).
    placa_real: bool,
    backend: Option<String>,
    adaptador: String,
    hz: f64,
    limite_s: f64,
    relatorio: Option<PathBuf>,
    pausa: bool,
    /// `--largura` e `--altura` como foram dados (a placa real usa 1920 x 1080 sem eles).
    largura_pedida: Option<u32>,
    altura_pedida: Option<u32>,
    /// `--apartamento-em LxA`: o tamanho do quadro só no apartamento (N4 do PR 45).
    apartamento_em: Option<(u32, u32)>,
    /// `--ab-pilha`: a rodada A/B das variantes do shader (I4 do PR 51).
    ab_pilha: bool,
    /// `--resolucao-indireta`: `None` = a do app (`ResolucaoDaIndireta::PADRAO`).
    resolucao_indireta: Option<vista3d::realista::ResolucaoDaIndireta>,
    /// `--rebatimentos`: `None` = o da prévia do app.
    rebatimentos: Option<u32>,
}

fn ler_args() -> Args {
    let mut a = Args {
        cena: "todas".into(),
        largura: 960,
        altura: 540,
        amostras: 64,
        fios: 0,
        salvar: None,
        ev: None,
        qualidade_bvh: QualidadeBvh::Media,
        folha: 4,
        triangulos_total: 2_790_000,
        imagem_apartamento: false,
        medir_taxa: false,
        gpu: false,
        placa_real: false,
        backend: None,
        adaptador: "programa".into(),
        hz: 60.0,
        limite_s: 90.0,
        relatorio: None,
        pausa: false,
        largura_pedida: None,
        altura_pedida: None,
        apartamento_em: None,
        ab_pilha: false,
        resolucao_indireta: None,
        rebatimentos: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let mut v = || it.next().unwrap_or_default();
        match k.as_str() {
            "--cena" => a.cena = v(),
            "--largura" => {
                a.largura = v().parse().unwrap_or(960).max(1);
                a.largura_pedida = Some(a.largura);
            }
            "--altura" => {
                a.altura = v().parse().unwrap_or(540).max(1);
                a.altura_pedida = Some(a.altura);
            }
            "--amostras" => a.amostras = v().parse().unwrap_or(64).max(1),
            "--fios" => a.fios = v().parse().unwrap_or(0),
            "--salvar" => a.salvar = Some(PathBuf::from(v())),
            "--ev" => a.ev = v().replace(',', ".").parse().ok(),
            "--qualidade-bvh" => {
                a.qualidade_bvh = match v().as_str() {
                    "rapida" | "rápida" => QualidadeBvh::Rapida,
                    "lenta" => QualidadeBvh::Lenta,
                    _ => QualidadeBvh::Media,
                }
            }
            "--folha" => a.folha = v().parse().unwrap_or(4).clamp(1, 8),
            "--triangulos-total" => a.triangulos_total = v().parse().unwrap_or(2_790_000),
            "--imagem-apartamento" => a.imagem_apartamento = true,
            "--medir-taxa" => a.medir_taxa = true,
            "--gpu" => a.gpu = true,
            "--placa-real" => a.placa_real = true,
            "--ab-pilha" => a.ab_pilha = true,
            "--resolucao-indireta" => {
                let t = v();
                a.resolucao_indireta = vista3d::realista::ResolucaoDaIndireta::do_texto(&t);
                if a.resolucao_indireta.is_none() {
                    eprintln!("--resolucao-indireta: use cheia ou meia, não {t:?}");
                }
            }
            "--rebatimentos" => {
                let t = v();
                a.rebatimentos = t.trim().parse::<u32>().ok().filter(|n| (1..=8).contains(n));
                if a.rebatimentos.is_none() {
                    eprintln!("--rebatimentos: use um número de 1 a 8, não {t:?}");
                }
            }
            "--backend" => a.backend = Some(v()),
            "--adaptador" => a.adaptador = v(),
            "--apartamento-em" => {
                let t = v();
                a.apartamento_em = placa::ler_tamanho(&t);
                if a.apartamento_em.is_none() {
                    eprintln!(
                        "--apartamento-em: use LARGURAxALTURA (por exemplo 960x540), não {t:?}"
                    );
                }
            }
            "--hz" => {
                a.hz = v()
                    .replace(',', ".")
                    .parse()
                    .unwrap_or(60.0f64)
                    .clamp(1.0, 1000.0)
            }
            "--limite-s" => {
                a.limite_s = v()
                    .replace(',', ".")
                    .parse()
                    .unwrap_or(90.0f64)
                    .clamp(1.0, 7200.0);
            }
            "--relatorio" => a.relatorio = Some(PathBuf::from(v())),
            "--pausa" => a.pausa = true,
            outro => eprintln!("opção desconhecida: {outro}"),
        }
    }
    a
}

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

fn mib(bytes: usize) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

struct Cenario {
    nome: &'static str,
    cena: CenaVista,
    camera: CameraVista,
    opcoes: OpcoesRealista,
}

fn cenarios(args: &Args, quais: &str) -> Vec<Cenario> {
    let q = QualidadeRealista::navegacao();
    let mut v = Vec::new();
    if matches!(quais, "cozinha" | "todas") {
        v.push(Cenario {
            nome: "cozinha",
            cena: cozinha_de_teste(),
            camera: camera_da_cozinha(),
            opcoes: opcoes_da_cozinha(15.5, q),
        });
    }
    if matches!(quais, "cornell" | "todas") {
        v.push(Cenario {
            nome: "cornell",
            cena: cornell_de_teste(),
            camera: camera_do_cornell(),
            opcoes: opcoes_do_cornell(q),
        });
    }
    if matches!(quais, "apartamento" | "todas") {
        // `apartamento_com(n)` tem n triângulos de decoração mais a mobília e o ambiente: ajusta n
        // para a cena toda ter `triangulos_total` (duas tentativas).
        let total = |c: &CenaVista| {
            c.objetos
                .iter()
                .map(|o| o.malha.triangulos.len())
                .sum::<usize>()
        };
        let mut n = args.triangulos_total;
        let mut cena = apartamento_com(n);
        for _ in 0..2 {
            let t = total(&cena);
            if t.abs_diff(args.triangulos_total) < 20_000 {
                break;
            }
            n = (n + args.triangulos_total).saturating_sub(t).max(12);
            cena = apartamento_com(n);
        }
        v.push(Cenario {
            nome: "apartamento",
            cena,
            camera: camera_do_apartamento(),
            opcoes: opcoes_do_apartamento(q),
        });
    }
    v
}

/// Abre o dispositivo como o programa abre (com compute) e diz qual placa é.
fn abrir_a_gpu() -> Option<DispositivoAberto> {
    let mut d = vista3d::wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    d.backends = vista3d::abertura::backends_do_slint(d.backends);
    let instancia = vista3d::wgpu::Instance::new(d);
    match abrir_dispositivo(instancia, vista3d::abertura::preferencia_do_programa()) {
        Ok(a) if a.decisao.indireta_disponivel() => {
            let i = a.adaptador.get_info();
            println!("GPU: {} ({:?}, {:?})", i.name, i.device_type, i.backend);
            Some(a)
        }
        Ok(a) => {
            println!("GPU: sem compute utilizável ({:?})", a.decisao.sem_indireta);
            None
        }
        Err(e) => {
            println!("GPU: não abriu ({e})");
            None
        }
    }
}

fn medir_bvh(args: &Args, c: &Cenario) -> Result<BvhPlana, String> {
    let triangulos: usize = c
        .cena
        .objetos
        .iter()
        .map(|o| o.malha.triangulos.len())
        .sum();
    println!("\n=== {} ===", c.nome);
    println!(
        "cena: {} objetos, {} triângulos, {} aparências",
        c.cena.objetos.len(),
        triangulos,
        c.cena.aparencias.len()
    );
    // Zera o pico de memória do processo (Linux: `clear_refs` 5), para o VmHWM abaixo ser só o da
    // montagem da BVH e não o da geração da cena de teste.
    let _ = std::fs::write("/proc/self/clear_refs", "5");
    let rss_antes = kib_do_processo("VmRSS:");
    let opcoes = OpcoesBvh {
        qualidade: args.qualidade_bvh,
        triangulos_por_folha: args.folha,
        tolerancia_de_nivel_mm: None,
        profundidade_maxima: None,
    };
    let t = Instant::now();
    let bvh = montar(&c.cena, None, &opcoes).map_err(|e| e.to_string())?;
    let total = t.elapsed();
    let e = &bvh.estatisticas;
    println!(
        "BVH ({:?}, até {} triângulos por folha): {:.2} s no total | conversão {:.2} s | árvore (obvhs) {:.2} s",
        args.qualidade_bvh,
        args.folha,
        total.as_secs_f64(),
        e.tempo_de_conversao.as_secs_f64(),
        e.tempo_da_arvore.as_secs_f64()
    );
    println!(
        "  {} triângulos na BVH (+{} de vidro e {} degenerados fora) | {} nós ({} folhas) | profundidade {} de {}",
        e.triangulos,
        e.triangulos_de_vidro,
        e.triangulos_degenerados,
        e.nos,
        e.folhas,
        e.profundidade,
        vista3d::realista::indireta::PILHA_MAXIMA
    );
    println!(
        "  buffers planos: nós {:.1} MiB + triângulos {:.1} MiB + materiais {:.4} MiB = {:.1} MiB ({:.1} B por triângulo)",
        mib(bvh.bytes_dos_nos()),
        mib(bvh.bytes_dos_triangulos()),
        mib(bvh.bytes_dos_materiais()),
        mib(bvh.bytes()),
        bvh.bytes() as f64 / e.triangulos.max(1) as f64
    );
    println!(
        "  memória do processo: RSS antes {:.0} MiB | agora {:.0} MiB | PICO (VmHWM, só desde a montagem) {:.0} MiB",
        rss_antes as f64 / 1024.0,
        kib_do_processo("VmRSS:") as f64 / 1024.0,
        kib_do_processo("VmHWM:") as f64 / 1024.0
    );
    Ok(bvh)
}

fn taxa(
    ctx_cena: &Cenario,
    bvh: &BvhPlana,
    fontes: &FontesDeLuz,
    largura: u32,
    altura: u32,
    fios: usize,
    amostras: u32,
) {
    let ctx = ContextoDoCaminho::novo(
        bvh,
        fontes,
        &ctx_cena.camera,
        largura,
        altura,
        OpcoesCaminho::default(),
    )
    .expect("câmera");
    let mut acc = Acumulador::novo(largura, altura, false);
    // Uma passada fria (páginas, caches) e depois as medidas.
    acumular(&ctx, &mut acc, 1, fios, &|| false);
    acc.reiniciar();
    let t = Instant::now();
    let feitas = acumular(&ctx, &mut acc, amostras, fios, &|| false);
    let s = t.elapsed().as_secs_f64();
    let por_seg = f64::from(largura) * f64::from(altura) * f64::from(feitas) / s;
    println!(
        "  {largura}x{altura}: {feitas} amostras por pixel em {s:.2} s = {:.2} Mamostras/s ({:.2} amostras por pixel por segundo)",
        por_seg / 1e6,
        f64::from(feitas) / s
    );
}

/// O mesmo caminho de luz no compute da GPU: envio da BVH, taxa a 540p e a 1080p, e os PNG.
fn bancada_gpu(
    args: &Args,
    aberto: &DispositivoAberto,
    c: &Cenario,
    bvh: &BvhPlana,
    fontes: &FontesDeLuz,
) {
    let limites = LimitesDeEnvio::do_dispositivo(&aberto.dispositivo);
    let caminho = match CaminhoGpu::novo(&aberto.dispositivo, &aberto.fila) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("GPU: sem o caminho de luz ({e})");
            return;
        }
    };
    let t = Instant::now();
    let na_gpu = match BvhNaGpu::enviar(&aberto.dispositivo, bvh, limites) {
        Ok(b) => b,
        Err(e) => {
            println!(
                "GPU: a BVH de {} não cabe ({e}); a luz indireta cai para a fase A",
                c.nome
            );
            return;
        }
    };
    let f = FontesNaGpu::enviar(&aberto.dispositivo, fontes).expect("fontes");
    println!(
        "GPU: BVH enviada em {:.2} s: {:.1} MiB ({:?}), fontes {:.2} MiB",
        t.elapsed().as_secs_f64(),
        mib(na_gpu.bytes as usize),
        na_gpu.plano,
        mib(f.bytes() as usize)
    );
    let esperar = || {
        let _ = aberto
            .dispositivo
            .poll(vista3d::wgpu::PollType::wait_indefinitely());
    };
    let rodar = |largura: u32, altura: u32, amostras: u32| -> Option<AcumuladorGpu> {
        let mut acc = AcumuladorGpu::novo(&aberto.dispositivo, largura, altura, limites).ok()?;
        let cfg = ConfigGpu {
            largura,
            altura,
            opcoes: OpcoesCaminho::default(),
            demodular: false,
        };
        let primario = Primario::Camera(&c.camera);
        caminho
            .acumular(&na_gpu, &f, &mut acc, &cfg, &primario, 1)
            .ok()?;
        esperar();
        acc.zerar(&aberto.dispositivo, &aberto.fila);
        let t = Instant::now();
        caminho
            .acumular(&na_gpu, &f, &mut acc, &cfg, &primario, amostras)
            .ok()?;
        esperar();
        let s = t.elapsed().as_secs_f64();
        println!(
            "  GPU {largura}x{altura}: {amostras} amostras por pixel em {s:.2} s = {:.2} Mamostras/s ({:.2} amostras por pixel por segundo; {:.1} MiB de acumulador)",
            f64::from(largura) * f64::from(altura) * f64::from(amostras) / s / 1e6,
            f64::from(amostras) / s,
            mib(acc.bytes() as usize)
        );
        Some(acc)
    };
    println!("taxa do caminho de luz da GPU:");
    rodar(960, 540, 4);
    rodar(1920, 1080, 2);
    if let Some(pasta) = &args.salvar {
        let (l, a) = (args.largura, args.altura);
        let Some(acc) = rodar(l, a, args.amostras) else {
            return;
        };
        let Ok(leitura) = acc.ler(&aberto.dispositivo, &aberto.fila) else {
            return;
        };
        println!("  amostras inválidas: {}", leitura.invalidas);
        std::fs::create_dir_all(pasta).expect("cria a pasta");
        let ev = args.ev.unwrap_or(c.opcoes.exposicao_ev);
        let como_rgb =
            |v: &[f32]| -> Vec<[f32; 3]> { v.chunks(3).map(|p| [p[0], p[1], p[2]]).collect() };
        let (ind, ceu) = (
            como_rgb(&leitura.media_indireta()),
            como_rgb(&leitura.media_ceu_visivel()),
        );
        for (sufixo, imagem, ev) in [
            ("gpu-ceu-visivel", &ceu, ev),
            ("gpu-indireta", &ind, ev),
            ("gpu-indireta-mais-2ev", &ind, ev - 2.0),
        ] {
            let arquivo = pasta.join(format!("{}-{sufixo}.png", c.nome));
            match gravar_png(&arquivo, l, a, imagem, ev) {
                Ok(()) => println!("PNG: {}", arquivo.display()),
                Err(e) => eprintln!("não gravou {}: {e}", arquivo.display()),
            }
        }
    }
}

fn renderizar(args: &Args, c: &Cenario, bvh: &BvhPlana, fontes: &FontesDeLuz) {
    let (l, a) = (args.largura, args.altura);
    let ctx = ContextoDoCaminho::novo(
        bvh,
        fontes,
        &c.camera,
        l,
        a,
        OpcoesCaminho {
            com_direta: true,
            ..OpcoesCaminho::default()
        },
    )
    .expect("câmera");
    let mut acc = Acumulador::novo(l, a, true);
    let t = Instant::now();
    let feitas = acumular(&ctx, &mut acc, args.amostras, args.fios, &|| false);
    let s = t.elapsed().as_secs_f64();
    println!(
        "imagem {l}x{a} com {feitas} amostras por pixel: {s:.2} s ({:.2} Mamostras/s, com a luz direta da CPU)",
        f64::from(l) * f64::from(a) * f64::from(feitas) / s / 1e6
    );
    if let Some(pasta) = &args.salvar {
        std::fs::create_dir_all(pasta).expect("cria a pasta");
        let ev = args.ev.unwrap_or(c.opcoes.exposicao_ev);
        let indireta = acc.imagem_indireta();
        let ceu_visivel = acc.imagem_ceu_visivel();
        let (direta, soma) = (
            acc.imagem_direta().unwrap_or_default(),
            acc.imagem_soma().unwrap_or_default(),
        );
        for (sufixo, imagem, ev) in [
            ("direta", &direta, ev),
            ("ceu-visivel", &ceu_visivel, ev),
            ("indireta", &indireta, ev),
            ("indireta-mais-2ev", &indireta, ev - 2.0),
            ("soma", &soma, ev),
        ] {
            let arquivo = pasta.join(format!("{}-{sufixo}.png", c.nome));
            match gravar_png(&arquivo, l, a, imagem, ev) {
                Ok(()) => println!("PNG: {}", arquivo.display()),
                Err(e) => eprintln!("não gravou {}: {e}", arquivo.display()),
            }
        }
    }
}

/// Mensagem do último pânico (para o relatório da placa real: a bancada não fecha sem mostrá-la).
static PANICO: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

fn bancada_da_placa_real(args: &Args) {
    std::panic::set_hook(Box::new(|info| {
        if let Ok(mut m) = PANICO.lock() {
            *m = info.to_string();
        }
    }));
    let mut saida = placa::Saida::default();
    let resultado = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        placa::executar(&mut saida, args)
    }));
    let mut falhou = false;
    match resultado {
        Ok(Ok(())) => {}
        Ok(Err(erro)) => {
            falhou = true;
            saida.texto.push_str(&format!("\nERRO: {erro}\n"));
            println!("\nERRO: {erro}");
        }
        Err(_) => {
            falhou = true;
            let msg = PANICO.lock().map(|m| m.clone()).unwrap_or_default();
            saida
                .texto
                .push_str(&format!("\nERRO INESPERADO (a bancada parou): {msg}\n"));
            println!("\nERRO INESPERADO (a bancada parou): {msg}");
        }
    }
    placa::gravar(args, &saida.texto);
    if args.pausa {
        println!("\nPressione Enter para fechar ...");
        let mut resto = String::new();
        let _ = std::io::stdin().read_line(&mut resto);
    }
    if falhou {
        std::process::exit(1);
    }
}

fn main() {
    let args = ler_args();
    if args.placa_real {
        bancada_da_placa_real(&args);
        return;
    }
    let aberto = args.gpu.then(abrir_a_gpu).flatten();
    for c in cenarios(&args, &args.cena) {
        let bvh = match medir_bvh(&args, &c) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("BVH de {} falhou: {e}", c.nome);
                continue;
            }
        };
        let fontes = FontesDeLuz::de_opcoes(&c.opcoes, bvh.origem, LARGURA_DO_CEU);
        if args.medir_taxa {
            println!(
                "taxa do caminho de luz da CPU ({} fios):",
                if args.fios == 0 {
                    vista3d::realista::indireta::acumulador::fios_automaticos()
                } else {
                    args.fios
                }
            );
            taxa(&c, &bvh, &fontes, 960, 540, args.fios, 4);
            taxa(&c, &bvh, &fontes, 1920, 1080, args.fios, 2);
        }
        if let Some(aberto) = &aberto {
            bancada_gpu(&args, aberto, &c, &bvh, &fontes);
        }
        if c.nome != "apartamento" || args.imagem_apartamento {
            renderizar(&args, &c, &bvh, &fontes);
        }
    }
}
