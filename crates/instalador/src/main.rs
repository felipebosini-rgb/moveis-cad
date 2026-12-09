//! Linha de comando de teste do instalador. Neste PR é só um jeito de testar o núcleo à mão; o
//! PR 2 troca isto pelas telas do desenho.
//!
//! ```text
//! axiordos-arq-instalador instalar --pasta <dir> [--todos] [--todos-usuarios] [--atalho-area] [--sem-axarq] [--pacote <zip>]
//! axiordos-arq-instalador reparar|atualizar [--pasta <dir>] [--todos] [--pacote <zip>]
//! axiordos-arq-instalador desinstalar [--pasta <dir>] [--apagar-config]
//! axiordos-arq-instalador --acao reparar|desinstalar [--pasta <dir>]
//! axiordos-arq-instalador info [--pacote <zip>]
//! ```
//!
//! `--acao` é a forma que o Windows usa em "Programas e Recursos" (`UninstallString` e
//! `ModifyPath`). Para reparar, atualizar e desinstalar, sem `--pasta` a pasta é a do próprio
//! executável, que fica dentro da instalação.
//!
//! `--todos` inclui os componentes opcionais; `--todos-usuarios` escolhe o escopo de todos os
//! usuários (registro em HKLM). Sem ele, a instalação é só para o usuário atual.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use instalador::local::{Ambiente, Escopo};
use instalador::pacote::NOME_INSTALACAO;
use instalador::sistema;
use instalador::transacao::{
    Andamento, Contexto, Injecao, PedidoAtualizar, PedidoDesinstalar, PedidoInstalar,
    PedidoReparar, Relatorio,
};
use instalador::{Codigo, Erro, Pacote, pacote_embutido};

const AJUDA: &str = "Uso:
  axiordos-arq-instalador instalar --pasta <dir> [--todos] [--todos-usuarios] [--atalho-area] [--sem-axarq] [--pacote <zip>]
  axiordos-arq-instalador reparar [--pasta <dir>] [--pacote <zip>]
  axiordos-arq-instalador atualizar [--pasta <dir>] [--todos] [--pacote <zip>]
  axiordos-arq-instalador desinstalar [--pasta <dir>] [--apagar-config]
  axiordos-arq-instalador --acao <reparar|desinstalar> [--pasta <dir>]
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

/// Interpreta a linha de comando. O comando vem como primeiro argumento (`instalar`, `info`...)
/// ou como `--acao <comando>`, a forma que o Windows grava em "Programas e Recursos".
fn interpretar(argumentos: &[String]) -> Result<(String, Opcoes), Falha> {
    let mut iter = argumentos.iter();
    let mut comando: Option<String> = None;
    let mut o = Opcoes::default();
    while let Some(arg) = iter.next() {
        let mut valor = |nome: &str| {
            iter.next()
                .cloned()
                .ok_or_else(|| Falha::Uso(format!("{nome} pede um valor.")))
        };
        match arg.as_str() {
            "--acao" => comando = Some(valor("--acao")?),
            "--ajuda" | "-h" => comando = Some(arg.clone()),
            "--pasta" => o.pasta = Some(PathBuf::from(valor("--pasta")?)),
            "--pacote" => o.pacote = Some(PathBuf::from(valor("--pacote")?)),
            "--todos" => o.todos = true,
            "--todos-usuarios" => o.todos_usuarios = true,
            "--atalho-area" => o.atalho_area = true,
            "--sem-axarq" => o.sem_axarq = true,
            "--apagar-config" => o.apagar_config = true,
            outro if comando.is_none() && !outro.starts_with("--") => {
                comando = Some(outro.to_string());
            }
            outro => return Err(Falha::Uso(format!("Opção desconhecida: {outro}"))),
        }
    }
    let comando = comando.ok_or_else(|| Falha::Uso("Diga o que fazer.".into()))?;
    Ok((comando, o))
}

fn pasta_obrigatoria(o: &Opcoes) -> Result<PathBuf, Falha> {
    o.pasta
        .clone()
        .ok_or_else(|| Falha::Uso("Falta --pasta <dir>.".into()))
}

/// A pasta de uma operação de manutenção: a de `--pasta` ou, sem ela, a pasta do próprio
/// executável (o `manutencao.exe` fica dentro da instalação). Só vale se lá houver o registro
/// `instalacao.json`.
fn pasta_da_manutencao(o: &Opcoes) -> Result<PathBuf, Falha> {
    if let Some(pasta) = &o.pasta {
        return Ok(pasta.clone());
    }
    pasta_do_proprio_exe(std::env::current_exe().ok().as_deref())
        .ok_or_else(|| Falha::Uso("Falta --pasta <dir>.".into()))
}

fn pasta_do_proprio_exe(exe: Option<&Path>) -> Option<PathBuf> {
    let pasta = exe?.parent()?;
    pasta
        .join(NOME_INSTALACAO)
        .is_file()
        .then(|| pasta.to_path_buf())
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
            let pasta = pasta_da_manutencao(&o)?;
            let mut pacote = carregar_pacote(&o)?;
            let pedido = PedidoAtualizar {
                pasta,
                todos_componentes: o.todos,
            };
            instalador::transacao::atualizar(&mut ctx, &pedido, &mut pacote, &copia_de_si()?)?
        }
        "reparar" => {
            let pasta = pasta_da_manutencao(&o)?;
            let mut pacote = carregar_pacote(&o)?;
            let pedido = PedidoReparar { pasta };
            instalador::transacao::reparar(&mut ctx, &pedido, &mut pacote, &copia_de_si()?)?
        }
        "desinstalar" => {
            let pasta = pasta_da_manutencao(&o)?;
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

#[cfg(test)]
mod testes {
    use super::*;
    use instalador::sistema::RegistroPrograma;

    /// Divide uma linha de comando como o Windows: os trechos entre aspas são um argumento só.
    fn dividir(linha: &str) -> Vec<String> {
        let (mut partes, mut atual, mut aspas, mut tem) = (Vec::new(), String::new(), false, false);
        for c in linha.chars() {
            match c {
                '"' => {
                    aspas = !aspas;
                    tem = true;
                }
                ' ' if !aspas => {
                    if tem {
                        partes.push(std::mem::take(&mut atual));
                        tem = false;
                    }
                }
                _ => {
                    atual.push(c);
                    tem = true;
                }
            }
        }
        if tem {
            partes.push(atual);
        }
        partes
    }

    fn ok(argumentos: &[&str]) -> (String, Opcoes) {
        let args: Vec<String> = argumentos.iter().map(|a| a.to_string()).collect();
        interpretar(&args).ok().expect("a linha deve ser aceita")
    }

    #[test]
    fn acao_do_windows_sem_pasta_e_aceita() {
        let (comando, o) = ok(&["--acao", "desinstalar"]);
        assert_eq!(comando, "desinstalar");
        assert!(o.pasta.is_none());
        let (comando, _) = ok(&["--acao", "reparar"]);
        assert_eq!(comando, "reparar");
    }

    #[test]
    fn forma_posicional_continua_valendo() {
        let (comando, o) = ok(&["instalar", "--pasta", "C:\\X", "--todos"]);
        assert_eq!(comando, "instalar");
        assert_eq!(o.pasta, Some(PathBuf::from("C:\\X")));
        assert!(o.todos);
    }

    #[test]
    fn sem_comando_ou_com_opcao_desconhecida_e_uso() {
        let vazio: Vec<String> = Vec::new();
        assert!(matches!(interpretar(&vazio), Err(Falha::Uso(_))));
        let args = vec!["--acao".to_string()];
        assert!(matches!(interpretar(&args), Err(Falha::Uso(_))));
        let args = vec!["desinstalar".to_string(), "--nao-existe".to_string()];
        assert!(matches!(interpretar(&args), Err(Falha::Uso(_))));
    }

    #[test]
    fn linhas_gravadas_no_registro_sao_aceitas() {
        let valores = RegistroPrograma::para(Path::new("C:\\Arq\\Pasta"), "1.0", 10);
        for linha in [&valores.desinstalar, &valores.modificar] {
            let partes = dividir(linha);
            assert!(partes[0].ends_with("manutencao.exe"), "{partes:?}");
            let (comando, o) = interpretar(&partes[1..])
                .ok()
                .expect("a linha gravada deve ser aceita");
            assert!(matches!(comando.as_str(), "desinstalar" | "reparar"));
            assert!(o.pasta.is_none());
        }
    }

    #[test]
    fn pasta_do_proprio_exe_so_vale_com_registro() {
        let pasta = tempfile::tempdir().unwrap();
        let exe = pasta.path().join("manutencao.exe");
        assert_eq!(pasta_do_proprio_exe(Some(&exe)), None);
        std::fs::write(pasta.path().join(NOME_INSTALACAO), b"{}").unwrap();
        assert_eq!(
            pasta_do_proprio_exe(Some(&exe)),
            Some(pasta.path().to_path_buf())
        );
    }
}
