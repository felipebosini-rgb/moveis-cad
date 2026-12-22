//! Ferramenta de curadoria: prepara um GLB ou glTF para o acervo de objetos.
//!
//! Uso: `preparar-objeto <entrada.glb|entrada.gltf> <pasta_de_saida> --origem TEXTO [--conferido TEXTO]
//!       [--teto-triangulos N]`
//! Ver também `preparar-objeto <entrada> <pasta_vazia> --so-miniatura`: grava `miniatura.jpg` (256 px) e
//! `miniatura-1024.jpg` do arquivo como ele está, sem travas e sem GLB (para olhar o original, ou o objeto
//! preparado, em 1024 px).
//!
//! Aprovado: grava `objeto.glb`, `miniatura.jpg` e `laudo.json` na pasta de saída; código de saída 0.
//! Recusado: grava só o `laudo.json` (com o motivo); código de saída 2. Erro de uso ou de ambiente (origem ou
//! `--conferido` fora das regras, sem GPU, arquivo de saída já existente): código de saída 1, sem gravar nada.
//! A ferramenta não apaga nada.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use preparar_objeto::{Desfecho, Opcoes, preparar_arquivo};
use vista3d::wgpu;

const USO: &str = "uso: preparar-objeto <entrada.glb|entrada.gltf> <pasta_de_saida> --origem TEXTO [--conferido TEXTO] [--teto-triangulos N]\n     preparar-objeto <entrada> <pasta_vazia> --so-miniatura   (grava miniatura.jpg e miniatura-1024.jpg, sem travas)";

/// Os nomes que a ferramenta grava na pasta de saída: nada deles pode já estar lá.
const SAIDAS_DO_OBJETO: [&str; 3] = ["objeto.glb", "miniatura.jpg", "laudo.json"];
const SAIDAS_DA_MINIATURA: [&str; 2] = ["miniatura.jpg", "miniatura-1024.jpg"];

struct Argumentos {
    entrada: PathBuf,
    saida: PathBuf,
    origem: Option<String>,
    conferido: Option<String>,
    teto: Option<usize>,
    so_miniatura: bool,
}

fn interpretar(argumentos: &[String]) -> Result<Argumentos, String> {
    let mut posicionais: Vec<&String> = Vec::new();
    let mut origem = None;
    let mut conferido = None;
    let mut teto = None;
    let mut so_miniatura = false;
    let mut i = 0;
    while i < argumentos.len() {
        if argumentos[i] == "--origem" {
            let valor = argumentos
                .get(i + 1)
                .ok_or_else(|| "--origem pede um texto".to_owned())?;
            origem = Some(valor.clone());
            i += 2;
        } else if argumentos[i] == "--conferido" {
            let valor = argumentos
                .get(i + 1)
                .ok_or_else(|| "--conferido pede um motivo".to_owned())?;
            conferido = Some(valor.clone());
            i += 2;
        } else if argumentos[i] == "--teto-triangulos" {
            let valor = argumentos
                .get(i + 1)
                .ok_or_else(|| "--teto-triangulos pede um número".to_owned())?;
            teto = Some(
                valor
                    .parse::<usize>()
                    .map_err(|_| "--teto-triangulos pede um número inteiro".to_owned())?,
            );
            i += 2;
        } else if argumentos[i] == "--so-miniatura" {
            so_miniatura = true;
            i += 1;
        } else {
            posicionais.push(&argumentos[i]);
            i += 1;
        }
    }
    match posicionais.as_slice() {
        [entrada, saida] => {
            if !so_miniatura && origem.is_none() {
                return Err("falta --origem TEXTO (ex.: \"glTF 1K da API oficial\")".to_owned());
            }
            Ok(Argumentos {
                entrada: PathBuf::from(entrada),
                saida: PathBuf::from(saida),
                origem,
                conferido,
                teto,
                so_miniatura,
            })
        }
        _ => Err("faltam argumentos".to_owned()),
    }
}

/// Dispositivo wgpu para a miniatura (o mesmo caminho dos testes de GPU do `vista3d`). `None` se não houver.
fn criar_gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instancia =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adaptador = pollster::block_on(instancia.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        ..Default::default()
    }))
    .ok()?;
    pollster::block_on(adaptador.request_device(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits::downlevel_webgl2_defaults(),
        ..Default::default()
    }))
    .ok()
}

fn gravar_laudo(
    pasta: &Path,
    laudo: &preparar_objeto::laudo::LaudoDePreparo,
) -> Result<(), String> {
    let mut texto = serde_json::to_string_pretty(laudo).map_err(|e| e.to_string())?;
    texto.push('\n');
    std::fs::write(pasta.join("laudo.json"), texto).map_err(|e| format!("laudo não gravado: {e}"))
}

/// `--so-miniatura`: grava `miniatura.jpg` (256 px) e `miniatura-1024.jpg` do arquivo, sem travas e sem GLB.
fn so_miniatura(args: &Argumentos) -> ExitCode {
    if let Some(nome) = preparar_objeto::primeiro_existente(&args.saida, &SAIDAS_DA_MINIATURA) {
        eprintln!("a pasta de saída já tem {nome}; escolha uma pasta vazia");
        return ExitCode::from(1);
    }
    let Some((dispositivo, fila)) = criar_gpu() else {
        eprintln!("sem adaptador de GPU");
        return ExitCode::from(1);
    };
    if let Err(e) = std::fs::create_dir_all(&args.saida) {
        eprintln!("pasta de saída não criada: {e}");
        return ExitCode::from(1);
    }
    match preparar_objeto::miniaturas_do_arquivo(&args.entrada, (&dispositivo, &fila)) {
        Ok((pequena, grande)) => {
            let gravou = std::fs::write(args.saida.join("miniatura.jpg"), pequena)
                .and_then(|()| std::fs::write(args.saida.join("miniatura-1024.jpg"), grande));
            match gravou {
                Ok(()) => {
                    println!("miniaturas do arquivo: {}", args.saida.display());
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("miniatura não gravada: {e}");
                    ExitCode::from(1)
                }
            }
        }
        Err(motivo) => {
            eprintln!("{motivo}");
            ExitCode::from(2)
        }
    }
}

fn main() -> ExitCode {
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    let args = match interpretar(&argumentos) {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("{msg}\n{USO}");
            return ExitCode::from(1);
        }
    };
    if args.so_miniatura {
        return so_miniatura(&args);
    }
    let opcoes = Opcoes {
        origem: args.origem.clone(),
        conferido: args.conferido.clone(),
        triangulos_maximos: args.teto.unwrap_or(Opcoes::default().triangulos_maximos),
        ..Opcoes::default()
    };
    // Erro de uso (origem ou `--conferido` fora das regras) para antes de qualquer gravação: código 1.
    if let Err(msg) = preparar_objeto::validar_uso(&opcoes) {
        eprintln!("{msg}\n{USO}");
        return ExitCode::from(1);
    }
    if let Some(nome) = preparar_objeto::primeiro_existente(&args.saida, &SAIDAS_DO_OBJETO) {
        eprintln!("a pasta de saída já tem {nome}; escolha outra pasta");
        return ExitCode::from(1);
    }
    // Sem GPU a miniatura não sai: é erro de ambiente, não defeito do objeto (código 1, nada gravado).
    let Some(gpu) = criar_gpu() else {
        eprintln!("sem adaptador de GPU: a miniatura precisa dela; nada foi gravado");
        return ExitCode::from(1);
    };
    if let Err(e) = std::fs::create_dir_all(&args.saida) {
        eprintln!("pasta de saída não criada: {e}");
        return ExitCode::from(1);
    }
    // Aviso de tempo: a redução de malha densa e plana pode levar minutos sem mensagem (limite do simplificador,
    // registrado no LEIA-ME.md).
    eprintln!(
        "preparando: malhas densas e planas podem levar vários minutos na redução (ver LEIA-ME.md)"
    );
    let desfecho = preparar_arquivo(&args.entrada, &opcoes, Some((&gpu.0, &gpu.1)));
    match desfecho {
        Desfecho::Aprovado(objeto) => {
            let gravou = std::fs::write(args.saida.join("objeto.glb"), &objeto.glb)
                .and_then(|()| std::fs::write(args.saida.join("miniatura.jpg"), &objeto.miniatura));
            if let Err(e) = gravou {
                eprintln!("saída não gravada: {e}");
                return ExitCode::from(1);
            }
            if let Err(e) = gravar_laudo(&args.saida, &objeto.laudo) {
                eprintln!("{e}");
                return ExitCode::from(1);
            }
            println!("aprovado: {}", args.saida.display());
            ExitCode::SUCCESS
        }
        Desfecho::Recusado(recusa) => {
            if let Err(e) = gravar_laudo(&args.saida, &recusa.laudo) {
                eprintln!("{e}");
            }
            eprintln!("recusado: {}", recusa.motivo);
            ExitCode::from(2)
        }
    }
}
