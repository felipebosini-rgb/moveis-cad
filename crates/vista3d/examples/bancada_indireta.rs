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
//! ```
//!
//! Imprime, por cena: o tempo de montagem da BVH (conversão e árvore), a memória dos buffers planos
//! (o que o B2 sobe para a GPU), o pico de memória do processo (VmHWM, Linux), e as amostras por
//! segundo da CPU.

use std::path::PathBuf;
use std::time::Instant;

use vista3d::exemplos::{
    apartamento_com, camera_da_cozinha, camera_do_apartamento, camera_do_cornell, cornell_de_teste,
    cozinha_de_teste, opcoes_da_cozinha, opcoes_do_apartamento, opcoes_do_cornell,
};
use vista3d::realista::indireta::acumulador::{Acumulador, acumular, gravar_png};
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
    };
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let mut v = || it.next().unwrap_or_default();
        match k.as_str() {
            "--cena" => a.cena = v(),
            "--largura" => a.largura = v().parse().unwrap_or(960).max(1),
            "--altura" => a.altura = v().parse().unwrap_or(540).max(1),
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

fn cenarios(args: &Args) -> Vec<Cenario> {
    let q = QualidadeRealista::navegacao();
    let mut v = Vec::new();
    if matches!(args.cena.as_str(), "cozinha" | "todas") {
        v.push(Cenario {
            nome: "cozinha",
            cena: cozinha_de_teste(),
            camera: camera_da_cozinha(),
            opcoes: opcoes_da_cozinha(15.5, q),
        });
    }
    if matches!(args.cena.as_str(), "cornell" | "todas") {
        v.push(Cenario {
            nome: "cornell",
            cena: cornell_de_teste(),
            camera: camera_do_cornell(),
            opcoes: opcoes_do_cornell(q),
        });
    }
    if matches!(args.cena.as_str(), "apartamento" | "todas") {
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

fn main() {
    let args = ler_args();
    for c in cenarios(&args) {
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
        if c.nome != "apartamento" || args.imagem_apartamento {
            renderizar(&args, &c, &bvh, &fontes);
        }
    }
}
