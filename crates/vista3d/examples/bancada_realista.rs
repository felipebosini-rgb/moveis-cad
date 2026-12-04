//! Bancada do modo Realista: desenha a cozinha de teste a 1920 x 1080 e mede o tempo por quadro e a
//! memória de GPU.
//!
//! ```text
//! cargo run --release -p vista3d --example bancada_realista -- [opções]
//!
//!   --quadros N          quadros medidos por qualidade (padrão 10)
//!   --qualidade Q        navegacao, final ou ambas (padrão ambas)
//!   --ev EV              exposição manual em EV (padrão: a das opções)
//!   --hora H             hora local decimal do sol (padrão 15,5)
//!   --ceu C              procedural (padrão), hdr (o HDR embutido) ou arquivo.hdr
//!   --largura L --altura A   tamanho do quadro (padrão 1920 1080)
//!   --salvar PASTA       grava um PNG de cada qualidade (nome com a hora e o céu)
//!   --adaptador A        baixo (padrão: o que o wgpu escolher), alto ou software
//! ```
//!
//! O tempo é de relógio de parede e **inclui a espera real da GPU** (`device.poll` até o fim do
//! trabalho). Os números impressos são: o primeiro quadro (compila os shaders e calcula o céu na
//! CPU), um quadro com o céu mudado (a hora muda e o IBL é refeito) e depois a média, o mínimo e o
//! máximo de N quadros com a cena parada. Roda em qualquer sistema que o wgpu suporte (Vulkan,
//! DX12, Metal). Os limites do dispositivo são os "downlevel" que o Slint pede, para medir o que o
//! programa de verdade encontra.

use std::sync::Arc;
use std::time::Instant;

use vista3d::exemplos::{camera_da_cozinha, cozinha_de_teste, opcoes_da_cozinha};
use vista3d::realista::{Ceu, ler_hdr, memoria_estimada};
use vista3d::{ModoVista, OpcoesDesenho, OpcoesRealista, QualidadeRealista, Renderizador, wgpu};

struct Args {
    quadros: u32,
    qualidade: String,
    hora: f64,
    ev: Option<f32>,
    ceu: String,
    largura: u32,
    altura: u32,
    salvar: Option<String>,
    adaptador: String,
}

fn ler_args() -> Args {
    let mut a = Args {
        quadros: 10,
        qualidade: "ambas".into(),
        hora: 15.5,
        ev: None,
        ceu: "procedural".into(),
        largura: 1920,
        altura: 1080,
        salvar: None,
        adaptador: "padrao".into(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let mut v = || it.next().unwrap_or_default();
        match k.as_str() {
            "--quadros" => a.quadros = v().parse().unwrap_or(10).max(1),
            "--qualidade" => a.qualidade = v(),
            "--hora" => a.hora = v().replace(',', ".").parse().unwrap_or(15.5),
            "--ev" => a.ev = v().replace(',', ".").parse().ok(),
            "--ceu" => a.ceu = v(),
            "--largura" => a.largura = v().parse().unwrap_or(1920),
            "--altura" => a.altura = v().parse().unwrap_or(1080),
            "--salvar" => a.salvar = Some(v()),
            "--adaptador" => a.adaptador = v(),
            outro => eprintln!("opção desconhecida: {outro}"),
        }
    }
    a
}

fn main() {
    let args = ler_args();
    let instancia =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let preferencia = match args.adaptador.as_str() {
        "alto" => wgpu::PowerPreference::HighPerformance,
        "baixo" => wgpu::PowerPreference::LowPower,
        _ => wgpu::PowerPreference::None,
    };
    let adaptador =
        match pollster::block_on(instancia.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: preferencia,
            force_fallback_adapter: args.adaptador == "software",
            ..Default::default()
        })) {
            Ok(a) => a,
            Err(e) => {
                eprintln!("Sem adaptador wgpu: {e}");
                std::process::exit(1);
            }
        };
    let info = adaptador.get_info();
    println!(
        "Adaptador: {} | tipo {:?} | backend {:?} | driver {} {}",
        info.name, info.device_type, info.backend, info.driver, info.driver_info
    );
    let (device, queue) = pollster::block_on(adaptador.request_device(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits::downlevel_webgl2_defaults(),
        ..Default::default()
    }))
    .expect("dispositivo wgpu");

    let ceu = match args.ceu.as_str() {
        "procedural" => Ceu::default(),
        "hdr" => Ceu::HdrEmbutido,
        caminho => {
            let bytes = std::fs::read(caminho).expect("ler o arquivo .hdr");
            Ceu::Hdr(Arc::new(ler_hdr(&bytes).expect(".hdr válido")))
        }
    };
    let cena = Arc::new(cozinha_de_teste());
    let camera = camera_da_cozinha();
    let triangulos: usize = cena.objetos.iter().map(|o| o.malha.triangulos.len()).sum();
    println!(
        "Cena: cozinha de teste, {} objetos, {} triângulos, {} aparências | quadro {}x{}",
        cena.objetos.len(),
        triangulos,
        cena.aparencias.len(),
        args.largura,
        args.altura
    );

    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(cena.clone(), camera.alvo);

    let qualidades: Vec<(&str, QualidadeRealista)> = match args.qualidade.as_str() {
        "navegacao" => vec![("navegação", QualidadeRealista::navegacao())],
        "final" => vec![("imagem final", QualidadeRealista::imagem_final())],
        _ => vec![
            ("navegação", QualidadeRealista::navegacao()),
            ("imagem final", QualidadeRealista::imagem_final()),
        ],
    };
    for (nome, qualidade) in qualidades {
        let mut opcoes: OpcoesRealista = opcoes_da_cozinha(args.hora, qualidade);
        opcoes.ceu = ceu.clone();
        if let Some(ev) = args.ev {
            opcoes.exposicao_ev = ev;
        }
        if !matches!(ceu, Ceu::Procedural { .. }) {
            // O HDR embutido tem o sol a 36° do norte e 10° de altura.
            opcoes.sol.origem = vista3d::OrigemDoSol::Manual {
                azimute_graus: 36.0,
                altura_graus: 10.0,
            };
        }
        let mut desenhar = |opcoes: &OpcoesRealista| -> f64 {
            let t = Instant::now();
            r.desenhar(
                &camera,
                &OpcoesDesenho {
                    modo: ModoVista::Realista,
                    realista: Some(opcoes),
                    ..OpcoesDesenho::default()
                },
                args.largura,
                args.altura,
            );
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
            t.elapsed().as_secs_f64() * 1000.0
        };
        println!("\n== Qualidade: {nome} ==");
        let primeiro = desenhar(&opcoes);
        println!("primeiro quadro (shaders + céu na CPU): {primeiro:8.1} ms");
        let mut outra = opcoes.clone();
        if let vista3d::OrigemDoSol::Geografica(l) = &mut outra.sol.origem {
            l.hora_local += 0.5;
        }
        let ceu_novo = desenhar(&outra);
        println!("quadro com o céu refeito (hora +0,5 h): {ceu_novo:8.1} ms");
        // Volta à hora pedida (refaz o céu de novo) e mede com a cena parada.
        desenhar(&opcoes);
        let mut tempos = Vec::new();
        for _ in 0..args.quadros {
            tempos.push(desenhar(&opcoes));
        }
        let media = tempos.iter().sum::<f64>() / tempos.len() as f64;
        let max = tempos.iter().copied().fold(0.0, f64::max);
        let min = tempos.iter().copied().fold(f64::MAX, f64::min);
        println!(
            "{} quadros parados: média {media:8.1} ms | mínimo {min:8.1} ms | máximo {max:8.1} ms",
            tempos.len()
        );
        let estimada = memoria_estimada(
            args.largura,
            args.altura,
            &opcoes,
            triangulos,
            cena.aparencias.len(),
        );
        let alocada = r.memoria_realista().unwrap_or_default();
        println!(
            "memória de GPU (recursos do Realista): estimada {:.1} MiB | alocada {:.1} MiB",
            estimada.total_mib(),
            alocada.total_mib()
        );
        println!(
            "  alvos {:.1} | sombras {:.1} | céu {:.1} | materiais+BRDF {:.3} | geometria {:.2} (MiB)",
            alocada.alvos as f64 / 1048576.0,
            alocada.sombra as f64 / 1048576.0,
            alocada.ceu as f64 / 1048576.0,
            (alocada.materiais + alocada.tabela_brdf) as f64 / 1048576.0,
            alocada.geometria as f64 / 1048576.0
        );
        if let Some(pasta) = &args.salvar {
            let img = r.ler_imagem_cor().expect("imagem de cor");
            std::fs::create_dir_all(pasta).expect("criar a pasta");
            let nome_arquivo = format!(
                "{pasta}/cozinha-{}-{}-{:02}h{:02}.png",
                if nome == "navegação" {
                    "navegacao"
                } else {
                    "final"
                },
                args.ceu.rsplit('/').next().unwrap_or("ceu"),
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
            .expect("gravar o PNG");
            println!("PNG: {nome_arquivo}");
        }
    }
}
