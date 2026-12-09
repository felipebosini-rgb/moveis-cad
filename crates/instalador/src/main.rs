//! Linha de comando de teste do instalador. Neste PR é só um jeito de testar o núcleo à mão; o
//! PR 2 troca isto pelas telas do desenho.
//!
//! ```text
//! axiordos-arq-instalador instalar --pasta <dir> [--todos] [--todos-usuarios] [--atalho-area] [--sem-axarq] [--pacote <zip>]
//! axiordos-arq-instalador reparar|atualizar --pasta <dir> [--todos] [--pacote <zip>]
//! axiordos-arq-instalador desinstalar --pasta <dir> [--apagar-config]
//! axiordos-arq-instalador info [--pacote <zip>]
//! ```
//!
//! `--todos` inclui os componentes opcionais; `--todos-usuarios` escolhe o escopo de todos os
//! usuários (registro em HKLM). Sem ele, a instalação é só para o usuário atual.

use std::path::PathBuf;
use std::process::ExitCode;

use instalador::local::{Ambiente, Escopo};
use instalador::sistema;
use instalador::transacao::{
    Andamento, Contexto, Injecao, PedidoAtualizar, PedidoDesinstalar, PedidoInstalar,
    PedidoReparar, Relatorio,
};
use instalador::{Codigo, Erro, Pacote, pacote_embutido};

const AJUDA: &str = "Uso:
  axiordos-arq-instalador instalar --pasta <dir> [--todos] [--todos-usuarios] [--atalho-area] [--sem-axarq] [--pacote <zip>]
  axiordos-arq-instalador reparar --pasta <dir> [--pacote <zip>]
  axiordos-arq-instalador atualizar --pasta <dir> [--todos] [--pacote <zip>]
  axiordos-arq-instalador desinstalar --pasta <dir> [--apagar-config]
  axiordos-arq-instalador info [--pacote <zip>]";

#[derive(Default, Debug)]
struct Opcoes {
    pasta: Option<PathBuf>,
    pacote: Option<PathBuf>,
    todos: bool,
    todos_usuarios: bool,
    atalho_area: bool,
    sem_axarq: bool,
    apagar_config: bool,
}

enum Falha {
    Uso(String),
    Erro(Erro),
}

impl From<Erro> for Falha {
    fn from(e: Erro) -> Self {
        Falha::Erro(e)
    }
}

fn interpretar(argumentos: &[String]) -> Result<(String, Opcoes), Falha> {
    let mut iter = argumentos.iter();
    let comando = iter
        .next()
        .cloned()
        .ok_or_else(|| Falha::Uso("Diga o que fazer.".into()))?;
    let mut o = Opcoes::default();
    while let Some(arg) = iter.next() {
        let mut valor = |nome: &str| {
            iter.next()
                .cloned()
                .ok_or_else(|| Falha::Uso(format!("{nome} pede um valor.")))
        };
        match arg.as_str() {
            "--pasta" => o.pasta = Some(PathBuf::from(valor("--pasta")?)),
            "--pacote" => o.pacote = Some(PathBuf::from(valor("--pacote")?)),
            "--todos" => o.todos = true,
            "--todos-usuarios" => o.todos_usuarios = true,
            "--atalho-area" => o.atalho_area = true,
            "--sem-axarq" => o.sem_axarq = true,
            "--apagar-config" => o.apagar_config = true,
            outro => return Err(Falha::Uso(format!("Opção desconhecida: {outro}"))),
        }
    }
    Ok((comando, o))
}

fn pasta_obrigatoria(o: &Opcoes) -> Result<PathBuf, Falha> {
    o.pasta
        .clone()
        .ok_or_else(|| Falha::Uso("Falta --pasta <dir>.".into()))
}

fn carregar_pacote(o: &Opcoes) -> Result<Pacote, Erro> {
    if let Some(caminho) = &o.pacote {
        return Pacote::abrir_arquivo(caminho);
    }
    match pacote_embutido() {
        Some(bytes) => Pacote::abrir(bytes.to_vec()),
        None => Err(Erro::new(
            Codigo::PacoteAusente,
            "Este instalador não tem o programa dentro. Use --pacote <zip>.",
        )),
    }
}

fn copia_de_si() -> Result<PathBuf, Erro> {
    std::env::current_exe()
        .map_err(|e| Erro::new(Codigo::Arquivo, format!("não sei onde estou: {e}")))
}

fn mostrar(relatorio: &Relatorio) {
    println!("{}", relatorio.mensagem);
    println!("Pasta: {}", relatorio.pasta.display());
    for aviso in &relatorio.avisos {
        println!("Aviso: {aviso}");
    }
    println!(
        "Registro de eventos: {}",
        relatorio.registro_de_eventos.display()
    );
}

fn executar(argumentos: &[String]) -> Result<(), Falha> {
    let (comando, o) = interpretar(argumentos)?;
    let ambiente = Ambiente::do_sistema();
    let sistema = sistema::padrao();
    let pasta_de_log = std::env::temp_dir();
    let mut ultima = "";
    let mut andamento = |a: Andamento| {
        if a.etapa != ultima {
            println!("{}", a.etapa);
            ultima = a.etapa;
        }
    };
    let mut ctx = Contexto {
        sistema: sistema.as_ref(),
        ambiente: &ambiente,
        pasta_de_log: &pasta_de_log,
        cancelar: None,
        andamento: &mut andamento,
        injecao: Injecao::default(),
    };
    let relatorio = match comando.as_str() {
        "instalar" => {
            let pasta = pasta_obrigatoria(&o)?;
            let mut pacote = carregar_pacote(&o)?;
            let pedido = PedidoInstalar {
                pasta,
                escopo: if o.todos_usuarios {
                    Escopo::TodosUsuarios
                } else {
                    Escopo::SoParaMim
                },
                todos_componentes: o.todos,
                atalho_area: o.atalho_area,
                associar: !o.sem_axarq,
            };
            instalador::transacao::instalar(&mut ctx, &pedido, &mut pacote, &copia_de_si()?)?
        }
        "atualizar" => {
            let pasta = pasta_obrigatoria(&o)?;
            let mut pacote = carregar_pacote(&o)?;
            let pedido = PedidoAtualizar {
                pasta,
                todos_componentes: o.todos,
            };
            instalador::transacao::atualizar(&mut ctx, &pedido, &mut pacote, &copia_de_si()?)?
        }
        "reparar" => {
            let pasta = pasta_obrigatoria(&o)?;
            let mut pacote = carregar_pacote(&o)?;
            let pedido = PedidoReparar { pasta };
            instalador::transacao::reparar(&mut ctx, &pedido, &mut pacote, &copia_de_si()?)?
        }
        "desinstalar" => {
            let pasta = pasta_obrigatoria(&o)?;
            let pedido = PedidoDesinstalar {
                pasta,
                apagar_config: o.apagar_config,
            };
            instalador::transacao::desinstalar(&mut ctx, &pedido)?
        }
        "info" => {
            let pacote = carregar_pacote(&o)?;
            println!("Produto: {}", pacote.manifesto.produto);
            println!("Versão do pacote: {}", pacote.manifesto.versao);
            for c in pacote.componentes() {
                println!(
                    "Componente {} ({} arquivo(s)){}",
                    c.id,
                    c.arquivos.len(),
                    if c.obrigatorio { " [obrigatório]" } else { "" }
                );
            }
            println!("Windows: {}", ctx.sistema.versao_do_windows());
            if let Some(pasta) = local_padrao(ctx.ambiente) {
                println!("Pasta padrão (só para mim): {}", pasta.display());
            }
            return Ok(());
        }
        "ajuda" | "--ajuda" | "-h" => {
            println!("{AJUDA}");
            return Ok(());
        }
        outro => return Err(Falha::Uso(format!("Comando desconhecido: {outro}"))),
    };
    mostrar(&relatorio);
    Ok(())
}

fn local_padrao(ambiente: &Ambiente) -> Option<PathBuf> {
    instalador::local::pasta_padrao(Escopo::SoParaMim, ambiente)
}

fn main() -> ExitCode {
    let argumentos: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    match executar(&argumentos) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Falha::Uso(mensagem)) => {
            eprintln!("{mensagem}\n\n{AJUDA}");
            ExitCode::from(2)
        }
        Err(Falha::Erro(e)) => {
            eprintln!("{}", e.detalhes());
            ExitCode::FAILURE
        }
    }
}
