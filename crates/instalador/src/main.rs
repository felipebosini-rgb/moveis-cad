//! Instalador do Axiordos Arq. Sem argumentos, abre a janela (ver `telas`). Com um subcomando
//! (ou `--acao`), roda como linha de comando, sem janela: útil para TI e testes.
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
//! `ModifyPath`). `--acao reparar` e `--acao desinstalar` abrem a janela na tela de manutenção
//! (a desinstalação já na confirmação); as outras linhas com `--acao` e os subcomandos rodam na
//! linha de comando, sem janela. Para reparar, atualizar e desinstalar, sem `--pasta` a pasta é a
//! do próprio executável, que fica dentro da instalação.
//!
//! `--todos` inclui os componentes opcionais; `--todos-usuarios` escolhe o escopo de todos os
//! usuários (registro em HKLM). Sem ele, a instalação é só para o usuário atual.

// Subsistema de janela: nada de janela preta de console atrás do instalador. A linha de comando
// reanexa-se ao terminal que a chamou (ver `processo::anexar_ao_terminal`).
#![cfg_attr(windows, windows_subsystem = "windows")]

mod telas;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use instalador::fluxo::Operacao;
use instalador::local::{Ambiente, Escopo};
use instalador::pacote::NOME_INSTALACAO;
use instalador::processo;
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

/// O argumento que vem depois de `flag` (ex.: o caminho de `--pacote`).
fn valor_de(args: &[String], flag: &str) -> Option<String> {
    let posicao = args.iter().position(|a| a == flag)?;
    args.get(posicao + 1).cloned()
}

/// A ação que abre a janela direto na manutenção: `--acao reparar` ou `--acao desinstalar`, as
/// duas que "Programas e Recursos" grava. Outra ação de `--acao` segue para a linha de comando.
fn acao_da_janela(args: &[String]) -> Option<Operacao> {
    if !args.iter().any(|a| a == "--acao") {
        return None;
    }
    match valor_de(args, "--acao")?.as_str() {
        "reparar" => Some(Operacao::Reparar),
        "desinstalar" => Some(Operacao::Desinstalar),
        _ => None,
    }
}

/// `true` quando a linha pede a janela: é um relançamento (`--elevado` ou `--copia-temporaria`),
/// uma ação de "Programas e Recursos" (ver [`acao_da_janela`]), ou não tem nada além de
/// `--pacote <zip>`. Qualquer outra coisa (subcomando) segue para a linha de comando.
fn modo_janela(args: &[String]) -> bool {
    let relancamento = processo::interpretar_relancamento(args);
    if relancamento.elevado || relancamento.copia_temporaria || acao_da_janela(args).is_some() {
        return true;
    }
    let mut restante = args.iter();
    while let Some(arg) = restante.next() {
        if arg == "--pacote" {
            restante.next();
        } else {
            return false;
        }
    }
    true
}

/// Tira de `args` as opções de relançamento (`--elevado` e `--copia-temporaria`), que a leitura
/// normal (`interpretar`) não conhece.
fn sem_opcoes_do_relancamento(args: &[String]) -> Vec<String> {
    args.iter()
        .filter(|a| {
            a.as_str() != processo::OPCAO_ELEVADO && a.as_str() != processo::OPCAO_COPIA_TEMPORARIA
        })
        .cloned()
        .collect()
}

/// As opções de um relançamento, lidas da linha de comando.
fn automatico(args: &[String]) -> Result<telas::Automatico, Falha> {
    let relancamento = processo::interpretar_relancamento(args);
    let (comando, o) = interpretar(&sem_opcoes_do_relancamento(args))?;
    let operacao = match comando.as_str() {
        "instalar" => Operacao::Instalar,
        "atualizar" => Operacao::Atualizar,
        "reparar" => Operacao::Reparar,
        "desinstalar" => Operacao::Desinstalar,
        outro => return Err(Falha::Uso(format!("Comando desconhecido: {outro}"))),
    };
    Ok(telas::Automatico {
        operacao,
        pasta: o.pasta,
        escopo: if o.todos_usuarios {
            Escopo::TodosUsuarios
        } else {
            Escopo::SoParaMim
        },
        todos_componentes: o.todos,
        atalho_area: o.atalho_area,
        associar: !o.sem_axarq,
        apagar_config: o.apagar_config,
        copia_temporaria: relancamento.copia_temporaria,
        elevado: relancamento.elevado,
    })
}

fn inicio_da_janela(args: &[String]) -> Result<telas::Inicio, Falha> {
    let relancamento = processo::interpretar_relancamento(args);
    let automatico = if relancamento.elevado || relancamento.copia_temporaria {
        Some(automatico(args)?)
    } else {
        None
    };
    let acao = acao_da_janela(args);
    if acao.is_some() {
        // Com a janela aberta na ação, as opções são conferidas como na linha de comando.
        interpretar(&sem_opcoes_do_relancamento(args))?;
    }
    Ok(telas::Inicio {
        pacote: valor_de(args, "--pacote").map(PathBuf::from),
        pasta: valor_de(args, "--pasta").map(PathBuf::from),
        acao,
        automatico,
    })
}

/// A pasta que um processo elevado confere (B3). `None` quando não é elevado ou não há pasta de
/// instalação (instalar do zero, em que a pasta ainda vai ser escolhida). Sem o `--elevado` e sem
/// ser administrador, nada a conferir.
#[cfg(any(windows, test))]
fn pasta_do_processo_elevado(
    elevado: bool,
    administrador: bool,
    do_relancamento: Option<PathBuf>,
    do_exe: Option<PathBuf>,
) -> Result<Option<PathBuf>, Erro> {
    if !elevado && !administrador {
        return Ok(None);
    }
    match do_relancamento.or(do_exe) {
        Some(pasta) => Ok(Some(pasta)),
        None if elevado => Err(Erro::new(
            Codigo::Uso,
            "O processo elevado precisa da pasta da instalação (--pasta).",
        )),
        None => Ok(None),
    }
}

/// Um processo elevado só trabalha em pasta dentro de %ProgramFiles% (B3). Feito antes de
/// qualquer recuperação, trava ou leitura de diário: fora disso, o processo para aqui.
#[cfg(windows)]
fn conferir_processo_elevado(args: &[String]) -> Result<(), Erro> {
    let relancamento = processo::interpretar_relancamento(args);
    let do_exe = pasta_do_proprio_exe(std::env::current_exe().ok().as_deref());
    let pasta = pasta_do_processo_elevado(
        relancamento.elevado,
        processo::sou_administrador(),
        relancamento.pasta,
        do_exe,
    )?;
    match pasta {
        Some(pasta) => instalador::local::conferir_pasta_do_escopo(
            &pasta,
            Escopo::TodosUsuarios,
            &Ambiente::do_sistema(),
        ),
        None => Ok(()),
    }
}

/// Fora do Windows não há elevação: nada a conferir.
#[cfg(not(windows))]
fn conferir_processo_elevado(_args: &[String]) -> Result<(), Erro> {
    Ok(())
}

fn main() -> ExitCode {
    // Antes de qualquer DLL: só System32 para as cargas dinâmicas (B2).
    processo::endurecer_busca_de_dlls();
    let argumentos: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    if let Err(erro) = conferir_processo_elevado(&argumentos) {
        processo::mostrar_erro(&erro.detalhes());
        return ExitCode::FAILURE;
    }
    if modo_janela(&argumentos) {
        return match inicio_da_janela(&argumentos) {
            Ok(inicio) => telas::abrir(inicio),
            Err(Falha::Uso(mensagem)) => {
                eprintln!("{mensagem}\n\n{AJUDA}");
                ExitCode::from(2)
            }
            Err(Falha::Erro(e)) => {
                eprintln!("{}", e.detalhes());
                ExitCode::FAILURE
            }
        };
    }
    processo::anexar_ao_terminal();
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

    fn args(lista: &[&str]) -> Vec<String> {
        lista.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn sem_argumentos_ou_so_com_pacote_abre_a_janela() {
        assert!(modo_janela(&args(&[])));
        assert!(modo_janela(&args(&["--pacote", "C:\\dist\\pacote.zip"])));
    }

    #[test]
    fn subcomando_e_acao_que_nao_e_manutencao_ficam_na_linha_de_comando() {
        assert!(!modo_janela(&args(&["instalar", "--pasta", "C:\\X"])));
        assert!(!modo_janela(&args(&["desinstalar", "--pasta", "C:\\X"])));
        assert!(!modo_janela(&args(&["info"])));
        assert!(!modo_janela(&args(&[
            "--acao",
            "atualizar",
            "--pasta",
            "C:\\X"
        ])));
    }

    #[test]
    fn acao_de_programas_e_recursos_abre_a_janela_na_manutencao() {
        assert_eq!(
            acao_da_janela(&args(&["--acao", "reparar", "--pasta", "C:\\X"])),
            Some(Operacao::Reparar)
        );
        assert_eq!(
            acao_da_janela(&args(&["--acao", "desinstalar"])),
            Some(Operacao::Desinstalar)
        );
        assert!(modo_janela(&args(&["--acao", "desinstalar"])));
        assert!(modo_janela(&args(&[
            "--acao", "reparar", "--pasta", "C:\\X"
        ])));
    }

    #[test]
    fn acao_da_janela_so_vale_para_reparar_e_desinstalar() {
        assert_eq!(acao_da_janela(&args(&["desinstalar"])), None);
        assert_eq!(acao_da_janela(&args(&["--acao", "instalar"])), None);
        assert_eq!(acao_da_janela(&args(&[])), None);
    }

    #[test]
    fn inicio_da_janela_leva_a_acao_e_a_pasta() {
        let inicio = inicio_da_janela(&args(&[
            "--acao",
            "desinstalar",
            "--pasta",
            "C:\\Program Files\\Axiordos\\Arq",
            "--apagar-config",
        ]))
        .ok()
        .expect("a ação de Programas e Recursos deve ser aceita");
        assert_eq!(inicio.acao, Some(Operacao::Desinstalar));
        assert_eq!(
            inicio.pasta,
            Some(PathBuf::from("C:\\Program Files\\Axiordos\\Arq"))
        );
        assert!(inicio.automatico.is_none());
    }

    #[test]
    fn acao_da_janela_com_opcao_desconhecida_e_uso() {
        assert!(matches!(
            inicio_da_janela(&args(&["--acao", "reparar", "--nao-existe"])),
            Err(Falha::Uso(_))
        ));
    }

    #[test]
    fn relancamento_abre_a_janela_com_a_operacao() {
        let filho = args(&[
            "--elevado",
            "--acao",
            "instalar",
            "--pasta",
            "C:\\Program Files\\Axiordos\\Arq",
            "--todos-usuarios",
            "--sem-axarq",
        ]);
        assert!(modo_janela(&filho));
        let auto = automatico(&filho)
            .ok()
            .expect("o relançamento deve ser aceito");
        assert_eq!(auto.operacao, Operacao::Instalar);
        assert!(auto.elevado);
        assert!(!auto.copia_temporaria);
        assert_eq!(auto.escopo, Escopo::TodosUsuarios);
        assert!(!auto.associar);
        assert!(!auto.atalho_area);
    }

    #[test]
    fn processo_elevado_confere_a_pasta_do_relancamento_ou_do_exe() {
        let exe = Some(PathBuf::from("C:\\Program Files\\Axiordos\\Arq"));
        let rel = Some(PathBuf::from("D:\\Marcenaria"));
        // Sem elevação e sem ser administrador: nada a conferir.
        assert_eq!(
            pasta_do_processo_elevado(false, false, rel.clone(), exe.clone()).ok(),
            Some(None)
        );
        // Elevado: a pasta do relançamento vem primeiro.
        assert_eq!(
            pasta_do_processo_elevado(true, false, rel.clone(), exe.clone()).ok(),
            Some(rel)
        );
        // Administrador sem relançamento: a pasta do próprio exe.
        assert_eq!(
            pasta_do_processo_elevado(false, true, None, exe.clone()).ok(),
            Some(exe)
        );
        // Elevado sem pasta nenhuma: erro, nada de recuperar às cegas.
        assert!(pasta_do_processo_elevado(true, false, None, None).is_err());
        // Administrador sem pasta (instalar do zero): sem o que conferir.
        assert_eq!(
            pasta_do_processo_elevado(false, true, None, None).ok(),
            Some(None)
        );
    }

    #[test]
    fn copia_temporaria_marca_a_cópia_para_apagar() {
        let copia = args(&[
            "--copia-temporaria",
            "--acao",
            "desinstalar",
            "--pasta",
            "C:\\X",
            "--apagar-config",
        ]);
        assert!(modo_janela(&copia));
        let auto = automatico(&copia).ok().expect("a cópia deve ser aceita");
        assert_eq!(auto.operacao, Operacao::Desinstalar);
        assert!(auto.copia_temporaria);
        assert!(auto.apagar_config);
        assert!(!auto.elevado);
    }
}
