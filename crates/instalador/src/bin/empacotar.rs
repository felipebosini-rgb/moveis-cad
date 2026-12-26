//! Gera o pacote do programa (ZIP com `manifesto.json`) a partir das pastas do build e,
//! opcionalmente, anexa-o ao final de um executável base do instalador (overlay ZIP em streaming).
//!
//! ```text
//! cargo run -p instalador --bin empacotar -- --programa <pasta> [--acervo <pasta>] [--objetos <pasta>] [--extra <pasta>] [--cycles <pasta>] --versao X --saida pacote.zip [--anexar-em <executavel_base>] [--instalador-de-teste revit]
//! ```

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use instalador::empacotar::{
    OrigemDeComponente, anexar_pacote_em_executavel, conferir_o_tipo_de_instalador,
    empacotar_em_arquivo,
};
use instalador::pacote::{
    COMPONENTE_ACERVO, COMPONENTE_CYCLES, COMPONENTE_EXTRA, COMPONENTE_OBJETOS,
    COMPONENTE_OBRIGATORIO,
};

fn uso() -> ExitCode {
    eprintln!(
        "Uso: empacotar --programa <pasta> [--acervo <pasta>] [--objetos <pasta>] [--extra <pasta>] [--cycles <pasta>] --versao <X> --saida <arquivo> [--anexar-em <executavel_base>] [--instalador-de-teste revit]"
    );
    ExitCode::from(2)
}

fn caminho_zip_temporario(saida: &Path) -> PathBuf {
    let mut os = OsString::from(saida.as_os_str());
    os.push(".pacote.tmp.zip");
    PathBuf::from(os)
}

fn main() -> ExitCode {
    let argumentos: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let (mut programa, mut acervo, mut cycles, mut versao, mut saida, mut anexar_em) =
        (None, None, None, None, None, None);
    let (mut objetos, mut extra) = (None, None);
    let mut de_teste = false;
    let mut iter = argumentos.iter();
    while let Some(arg) = iter.next() {
        let Some(valor) = iter.next() else {
            return uso();
        };
        match arg.as_str() {
            "--programa" => programa = Some(PathBuf::from(valor)),
            "--acervo" => acervo = Some(PathBuf::from(valor)),
            "--objetos" => objetos = Some(PathBuf::from(valor)),
            "--extra" => extra = Some(PathBuf::from(valor)),
            "--cycles" => cycles = Some(PathBuf::from(valor)),
            "--versao" => versao = Some(valor.clone()),
            "--saida" => saida = Some(PathBuf::from(valor)),
            "--anexar-em" => anexar_em = Some(PathBuf::from(valor)),
            "--instalador-de-teste" if valor == "revit" => de_teste = true,
            _ => return uso(),
        }
    }
    let (Some(programa), Some(versao), Some(saida)) = (programa, versao, saida) else {
        return uso();
    };
    if let Err(e) = conferir_o_tipo_de_instalador(&programa, &saida, de_teste) {
        eprintln!("{}", e.detalhes());
        return ExitCode::FAILURE;
    }
    let mut componentes = vec![OrigemDeComponente {
        id: COMPONENTE_OBRIGATORIO.into(),
        obrigatorio: true,
        pasta: programa,
    }];
    if let Some(pasta) = acervo {
        componentes.push(OrigemDeComponente {
            id: COMPONENTE_ACERVO.into(),
            obrigatorio: false,
            pasta,
        });
    }
    if let Some(pasta) = objetos {
        componentes.push(OrigemDeComponente {
            id: COMPONENTE_OBJETOS.into(),
            obrigatorio: false,
            pasta,
        });
    }
    if let Some(pasta) = extra {
        componentes.push(OrigemDeComponente {
            id: COMPONENTE_EXTRA.into(),
            obrigatorio: false,
            pasta,
        });
    }
    if let Some(pasta) = cycles {
        componentes.push(OrigemDeComponente {
            id: COMPONENTE_CYCLES.into(),
            obrigatorio: false,
            pasta,
        });
    }
    let resultado = if let Some(executavel_base) = anexar_em {
        let zip_temp = caminho_zip_temporario(&saida);
        let res = empacotar_em_arquivo(&versao, &componentes, &zip_temp)
            .and_then(|_| anexar_pacote_em_executavel(&executavel_base, &zip_temp, &saida));
        let _ = std::fs::remove_file(&zip_temp);
        res.map(|tamanho| format!("Instalador gravado: {} ({tamanho} bytes)", saida.display()))
    } else {
        empacotar_em_arquivo(&versao, &componentes, &saida)
            .map(|tamanho| format!("Pacote gravado: {} ({tamanho} bytes)", saida.display()))
    };
    match resultado {
        Ok(mensagem) => {
            println!("{mensagem}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{}", e.detalhes());
            ExitCode::FAILURE
        }
    }
}
