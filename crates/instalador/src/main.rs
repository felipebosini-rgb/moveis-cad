//! Instalador do Axiordos Arq. Sem argumentos, abre a janela (ver `telas`). Com um subcomando
//! (ou `--acao`), roda como linha de comando, sem janela: útil para TI e testes.
//!
//! ```text
//! axiordos-arq-instalador instalar --pasta <dir> [--todos] [--com-acervo | --sem-acervo] [--com-objetos | --sem-objetos] [--com-extra | --sem-extra] [--com-cycles] [--todos-usuarios] [--atalho-area] [--sem-axarq] [--pacote <zip>]
//! axiordos-arq-instalador reparar [--pasta <dir>] [--pacote <zip>]
//! axiordos-arq-instalador atualizar [--pasta <dir>] [--todos] [--com-acervo | --sem-acervo] [--com-objetos | --sem-objetos] [--com-extra | --sem-extra] [--com-cycles] [--pacote <zip>]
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
//!
//! Uma opção dada duas vezes é erro de uso, e a janela e a linha de comando leem os argumentos
//! com o mesmo parser. Um processo elevado (ou administrador) não aceita `--pacote`: usa só o
//! pacote que vem dentro do próprio executável.

// Subsistema de janela: nada de janela preta de console atrás do instalador. A linha de comando
// reanexa-se ao terminal que a chamou (ver `processo::anexar_ao_terminal`).
#![cfg_attr(windows, windows_subsystem = "windows")]

mod telas;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use instalador::fluxo::Operacao;
use instalador::local::{self, Ambiente, Escopo};
use instalador::pacote::{
    COMPONENTE_ACERVO, COMPONENTE_CYCLES, COMPONENTE_EXTRA, COMPONENTE_OBJETOS, Componente,
    NOME_INSTALACAO,
};
use instalador::processo;
use instalador::registro_de_eventos;
use instalador::sistema;
use instalador::transacao::{
    Andamento, Contexto, Injecao, PedidoAtualizar, PedidoDesinstalar, PedidoInstalar,
    PedidoReparar, Relatorio,
};
use instalador::{Codigo, Erro, Pacote};

const AJUDA: &str = "Uso:
  axiordos-arq-instalador instalar --pasta <dir> [--todos] [--com-acervo | --sem-acervo] [--com-objetos | --sem-objetos] [--com-extra | --sem-extra] [--com-cycles] [--todos-usuarios] [--atalho-area] [--sem-axarq] [--pacote <zip>]
  axiordos-arq-instalador reparar [--pasta <dir>] [--pacote <zip>]
  axiordos-arq-instalador atualizar [--pasta <dir>] [--todos] [--com-acervo | --sem-acervo] [--com-objetos | --sem-objetos] [--com-extra | --sem-extra] [--com-cycles] [--pacote <zip>]
  axiordos-arq-instalador desinstalar [--pasta <dir>] [--apagar-config]
  axiordos-arq-instalador --acao <reparar|desinstalar> [--pasta <dir>]
  axiordos-arq-instalador info [--pacote <zip>]";

/// As opções lidas da linha de comando. A janela e a linha de comando usam este mesmo parser.
#[derive(Default, Debug)]
struct Opcoes {
    /// O comando: o primeiro argumento (`instalar`, `info`...) ou o valor de `--acao`.
    comando: Option<String>,
    /// O valor de `--acao`, a forma que "Programas e Recursos" grava.
    acao: Option<String>,
    pasta: Option<PathBuf>,
    pacote: Option<PathBuf>,
    todos: bool,
    com_acervo: bool,
    sem_acervo: bool,
    com_objetos: bool,
    sem_objetos: bool,
    com_extra: bool,
    sem_extra: bool,
    com_cycles: bool,
    todos_usuarios: bool,
    atalho_area: bool,
    sem_axarq: bool,
    apagar_config: bool,
    /// `--elevado`: o filho elevado de um relançamento.
    elevado: bool,
    /// `--copia-temporaria`: a cópia de %TEMP% que desinstala e se apaga ao fim.
    copia_temporaria: bool,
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

impl Opcoes {
    /// A ação que abre a janela direto na manutenção: `--acao reparar` ou `--acao desinstalar`, as
    /// duas que "Programas e Recursos" grava. Outra ação de `--acao` segue para a linha de comando.
    fn acao_da_janela(&self) -> Option<Operacao> {
        match self.acao.as_deref()? {
            "reparar" => Some(Operacao::Reparar),
            "desinstalar" => Some(Operacao::Desinstalar),
            _ => None,
        }
    }

    /// `true` quando não há nada além de `--pacote` (ou nada): a janela abre sem ação.
    fn so_pacote_ou_nada(&self) -> bool {
        self.comando.is_none()
            && !self.elevado
            && !self.copia_temporaria
            && self.pasta.is_none()
            && !self.todos
            && !self.com_acervo
            && !self.sem_acervo
            && !self.com_objetos
            && !self.sem_objetos
            && !self.com_extra
            && !self.sem_extra
            && !self.com_cycles
            && !self.todos_usuarios
            && !self.atalho_area
            && !self.sem_axarq
            && !self.apagar_config
    }

    /// `true` quando a linha pede a janela: é um relançamento (`--elevado` ou `--copia-temporaria`),
    /// uma ação de "Programas e Recursos", ou não tem nada além de `--pacote`. Qualquer outra coisa
    /// (subcomando) segue para a linha de comando.
    fn modo_janela(&self) -> bool {
        self.elevado
            || self.copia_temporaria
            || self.acao_da_janela().is_some()
            || self.so_pacote_ou_nada()
    }
}

/// Interpreta a linha de comando, para a janela e para a linha de comando (N1). Opção repetida é
/// erro de uso: `--pasta` duas vezes não diz qual pasta vale. Há um comando só: o primeiro
/// argumento ou `--acao`, não os dois.
fn interpretar(argumentos: &[String]) -> Result<Opcoes, Falha> {
    let mut o = Opcoes::default();
    let mut vistas: Vec<&str> = Vec::new();
    let mut iter = argumentos.iter();
    while let Some(arg) = iter.next() {
        let nome = arg.as_str();
        match nome {
            "--acao" | "--pasta" | "--pacote" => {
                registrar(&mut vistas, nome)?;
                let valor = iter
                    .next()
                    .ok_or_else(|| Falha::Uso(format!("{nome} pede um valor.")))?;
                match nome {
                    "--acao" => {
                        definir_comando(&mut o, valor.clone())?;
                        o.acao = Some(valor.clone());
                    }
                    "--pasta" => o.pasta = Some(PathBuf::from(valor)),
                    _ => o.pacote = Some(PathBuf::from(valor)),
                }
            }
            "--todos"
            | "--com-acervo"
            | "--sem-acervo"
            | "--com-objetos"
            | "--sem-objetos"
            | "--com-extra"
            | "--sem-extra"
            | "--com-cycles"
            | "--todos-usuarios"
            | "--atalho-area"
            | "--sem-axarq"
            | "--apagar-config"
            | processo::OPCAO_ELEVADO
            | processo::OPCAO_COPIA_TEMPORARIA => {
                registrar(&mut vistas, nome)?;
                match nome {
                    "--todos" => o.todos = true,
                    "--com-acervo" => o.com_acervo = true,
                    "--sem-acervo" => o.sem_acervo = true,
                    "--com-objetos" => o.com_objetos = true,
                    "--sem-objetos" => o.sem_objetos = true,
                    "--com-extra" => o.com_extra = true,
                    "--sem-extra" => o.sem_extra = true,
                    "--com-cycles" => o.com_cycles = true,
                    "--todos-usuarios" => o.todos_usuarios = true,
                    "--atalho-area" => o.atalho_area = true,
                    "--sem-axarq" => o.sem_axarq = true,
                    "--apagar-config" => o.apagar_config = true,
                    processo::OPCAO_ELEVADO => o.elevado = true,
                    _ => o.copia_temporaria = true,
                }
            }
            "--ajuda" | "-h" => {
                registrar(&mut vistas, nome)?;
                definir_comando(&mut o, nome.to_string())?;
            }
            outro if !outro.starts_with("--") => definir_comando(&mut o, outro.to_string())?,
            outro => return Err(Falha::Uso(format!("Opção desconhecida: {outro}"))),
        }
    }
    if o.com_acervo && o.sem_acervo {
        return Err(Falha::Uso(
            "Não use --com-acervo e --sem-acervo juntos.".into(),
        ));
    }
    if o.com_objetos && o.sem_objetos {
        return Err(Falha::Uso(
            "Não use --com-objetos e --sem-objetos juntos.".into(),
        ));
    }
    if o.com_extra && o.sem_extra {
        return Err(Falha::Uso(
            "Não use --com-extra e --sem-extra juntos.".into(),
        ));
    }
    Ok(o)
}

/// Marca uma opção como vista; a segunda vez é erro de uso.
fn registrar<'a>(vistas: &mut Vec<&'a str>, nome: &'a str) -> Result<(), Falha> {
    if vistas.contains(&nome) {
        return Err(Falha::Uso(format!("{nome} foi dado mais de uma vez.")));
    }
    vistas.push(nome);
    Ok(())
}

fn definir_comando(o: &mut Opcoes, comando: String) -> Result<(), Falha> {
    if let Some(ja_dado) = &o.comando {
        return Err(Falha::Uso(format!(
            "Diga uma ação só: já vi {ja_dado} e agora {comando}."
        )));
    }
    o.comando = Some(comando);
    Ok(())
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
    Pacote::abrir_embutido()
}

/// Monta o pedido de instalação a partir das opções da CLI e dos componentes do pacote. Alinhado à
/// GUI: o acervo e os objetos 3D entram por padrão quando o pacote os traz (`--sem-acervo` e
/// `--sem-objetos` tiram); o extra (crédito obrigatório) e o Cycles só com a opção de inclusão.
/// `--todos` leva todos os opcionais, salvo os que têm `--sem-`.
fn pedido_instalar(o: &Opcoes, pasta: PathBuf, pacote: &Pacote) -> PedidoInstalar {
    // Quem o `--sem-` tira, dos opcionais.
    let sem = |id: &str| match id {
        COMPONENTE_ACERVO => o.sem_acervo,
        COMPONENTE_OBJETOS => o.sem_objetos,
        COMPONENTE_EXTRA => o.sem_extra,
        _ => false,
    };
    // Sem `--todos`: o padrão de cada um, mais o que foi pedido com `--com-`.
    let padrao = |id: &str| match id {
        COMPONENTE_ACERVO => !o.sem_acervo,
        COMPONENTE_OBJETOS => !o.sem_objetos,
        COMPONENTE_EXTRA => o.com_extra,
        COMPONENTE_CYCLES => o.com_cycles,
        _ => false,
    };
    let opcionais: Vec<&Componente> = pacote
        .componentes()
        .iter()
        .filter(|c| !c.obrigatorio)
        .collect();
    let todos_componentes = o.todos
        && !opcionais
            .iter()
            .any(|c| sem(&c.id) && pacote_tem(pacote, &c.id));
    let componentes_opcionais = if todos_componentes {
        Vec::new()
    } else {
        opcionais
            .iter()
            .filter(|c| if o.todos { !sem(&c.id) } else { padrao(&c.id) })
            .map(|c| c.id.clone())
            .collect()
    };
    PedidoInstalar {
        pasta,
        escopo: if o.todos_usuarios {
            Escopo::TodosUsuarios
        } else {
            Escopo::SoParaMim
        },
        todos_componentes,
        componentes_opcionais,
        atalho_area: o.atalho_area,
        associar: !o.sem_axarq,
    }
}

/// Recusa `--com-cycles` quando o pacote não traz o motor. A recusa sai antes de qualquer arquivo ser
/// tocado: nunca se aceita o pedido e se ignora (B1).
fn conferir_motor_pedido(o: &Opcoes, pacote: &Pacote) -> Result<(), Falha> {
    if o.com_cycles && !pacote_tem(pacote, COMPONENTE_CYCLES) {
        return Err(Falha::Erro(Erro::new(
            Codigo::PacoteInvalido,
            "Este instalador não traz o motor de render final (Cycles).",
        )));
    }
    Ok(())
}

/// Se o pacote traz o componente `id`.
fn pacote_tem(pacote: &Pacote, id: &str) -> bool {
    pacote.componentes().iter().any(|c| c.id == id)
}

/// Monta o pedido de atualização: mantém os componentes já instalados, podendo adicionar
/// (`--com-acervo`, `--com-objetos`, `--com-extra`, `--com-cycles`) ou omitir (`--sem-`) cada um. O
/// motor (`cycles`) só se adiciona com `--com-cycles` e não tem `--sem-cycles`: sem a opção ele não é
/// puxado, e o que já estiver instalado fica.
fn pedido_atualizar(o: &Opcoes, pasta: PathBuf) -> PedidoAtualizar {
    let mut adicionar_componentes = Vec::new();
    let mut remover_componentes = Vec::new();
    for (com, sem, id) in [
        (o.com_acervo, o.sem_acervo, COMPONENTE_ACERVO),
        (o.com_objetos, o.sem_objetos, COMPONENTE_OBJETOS),
        (o.com_extra, o.sem_extra, COMPONENTE_EXTRA),
        (o.com_cycles, false, COMPONENTE_CYCLES),
    ] {
        if com {
            adicionar_componentes.push(id.to_string());
        }
        if sem {
            remover_componentes.push(id.to_string());
        }
    }
    PedidoAtualizar {
        pasta,
        todos_componentes: o.todos,
        adicionar_componentes,
        remover_componentes,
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

fn executar(o: &Opcoes) -> Result<(), Falha> {
    let comando = o
        .comando
        .as_deref()
        .ok_or_else(|| Falha::Uso("Diga o que fazer.".into()))?;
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
    let relatorio = match comando {
        "instalar" => {
            let pasta = pasta_obrigatoria(o)?;
            let mut pacote = carregar_pacote(o)?;
            conferir_motor_pedido(o, &pacote)?;
            let pedido = pedido_instalar(o, pasta, &pacote);
            instalador::transacao::instalar(&mut ctx, &pedido, &mut pacote, &copia_de_si()?)?
        }
        "atualizar" => {
            let pasta = pasta_da_manutencao(o)?;
            let mut pacote = carregar_pacote(o)?;
            conferir_motor_pedido(o, &pacote)?;
            let pedido = pedido_atualizar(o, pasta);
            instalador::transacao::atualizar(&mut ctx, &pedido, &mut pacote, &copia_de_si()?)?
        }
        "reparar" => {
            let pasta = pasta_da_manutencao(o)?;
            let mut pacote = carregar_pacote(o)?;
            let pedido = PedidoReparar { pasta };
            instalador::transacao::reparar(&mut ctx, &pedido, &mut pacote, &copia_de_si()?)?
        }
        "desinstalar" => {
            let pasta = pasta_da_manutencao(o)?;
            let pedido = PedidoDesinstalar {
                pasta,
                apagar_config: o.apagar_config,
            };
            instalador::transacao::desinstalar(&mut ctx, &pedido)?
        }
        "info" => {
            let pacote = carregar_pacote(o)?;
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

/// As opções do relançamento elevado ou da cópia temporária, para a janela começar sozinha.
fn automatico(o: &Opcoes) -> Result<telas::Automatico, Falha> {
    let comando = o
        .comando
        .as_deref()
        .ok_or_else(|| Falha::Uso("Diga o que fazer.".into()))?;
    let operacao = match comando {
        "instalar" => Operacao::Instalar,
        "atualizar" => Operacao::Atualizar,
        "reparar" => Operacao::Reparar,
        "desinstalar" => Operacao::Desinstalar,
        outro => return Err(Falha::Uso(format!("Comando desconhecido: {outro}"))),
    };
    Ok(telas::Automatico {
        operacao,
        pasta: o.pasta.clone(),
        escopo: if o.todos_usuarios {
            Escopo::TodosUsuarios
        } else {
            Escopo::SoParaMim
        },
        todos_componentes: o.todos,
        incluir_acervo: !o.sem_acervo,
        incluir_objetos: !o.sem_objetos,
        incluir_extra: o.com_extra || (o.todos && !o.sem_extra),
        incluir_cycles: o.com_cycles,
        atalho_area: o.atalho_area,
        associar: !o.sem_axarq,
        apagar_config: o.apagar_config,
        copia_temporaria: o.copia_temporaria,
        elevado: o.elevado,
    })
}

/// A pasta que a janela recebe. Processo elevado ou administrador: a que `conferir_processo_elevado`
/// conferiu (a de `--pasta`, ou a do exe se tiver `instalacao.json`), e só ela (R2). Os outros: a de
/// `--pasta`.
fn pasta_da_janela(o: &Opcoes, administrador: bool) -> Option<PathBuf> {
    if o.elevado || administrador {
        pasta_do_processo_elevado(
            o.elevado,
            administrador,
            o.pasta.clone(),
            pasta_do_proprio_exe(std::env::current_exe().ok().as_deref()),
        )
        .ok()
        .flatten()
    } else {
        o.pasta.clone()
    }
}

fn inicio_da_janela(o: &Opcoes, administrador: bool) -> Result<telas::Inicio, Falha> {
    let automatico = if o.elevado || o.copia_temporaria {
        Some(automatico(o)?)
    } else {
        None
    };
    Ok(telas::Inicio {
        pacote: o.pacote.clone(),
        pasta: pasta_da_janela(o, administrador),
        acao: o.acao_da_janela(),
        automatico,
    })
}

/// A pasta que um processo elevado confere (B3). `None` quando não é elevado ou não há pasta de
/// instalação (instalar do zero, em que a pasta ainda vai ser escolhida). Sem o `--elevado` e sem
/// ser administrador, nada a conferir.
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

/// Um processo elevado (ou administrador) não aceita `--pacote`: instala só o pacote que vem
/// dentro do próprio executável (N5). Função pura.
fn conferir_pacote(elevado: bool, administrador: bool, pacote: Option<&Path>) -> Result<(), Erro> {
    if (elevado || administrador) && pacote.is_some() {
        return Err(Erro::new(
            Codigo::Uso,
            "Processo elevado não aceita --pacote: ele usa só o pacote que vem dentro do instalador.",
        ));
    }
    Ok(())
}

/// Um processo elevado só trabalha em pasta dentro de %ProgramFiles% (B3). A pasta conferida é a
/// mesma que a operação vai usar (a de `--pasta` ou a do próprio exe), e a conferência roda antes
/// de qualquer recuperação, trava ou leitura de diário (N1).
fn conferir_pasta(
    elevado: bool,
    administrador: bool,
    pasta_da_linha: Option<PathBuf>,
    pasta_do_exe: Option<PathBuf>,
    ambiente: &Ambiente,
) -> Result<(), Erro> {
    match pasta_do_processo_elevado(elevado, administrador, pasta_da_linha, pasta_do_exe)? {
        Some(pasta) => local::conferir_pasta_do_escopo(&pasta, Escopo::TodosUsuarios, ambiente),
        None => Ok(()),
    }
}

/// As duas conferências do processo elevado, antes de qualquer coisa.
fn conferir_processo_elevado(
    o: &Opcoes,
    administrador: bool,
    ambiente: &Ambiente,
) -> Result<(), Erro> {
    conferir_pacote(o.elevado, administrador, o.pacote.as_deref())?;
    conferir_pasta(
        o.elevado,
        administrador,
        o.pasta.clone(),
        pasta_do_proprio_exe(std::env::current_exe().ok().as_deref()),
        ambiente,
    )
}

/// Recupera o que uma desinstalação elevada deixou para trás (ver
/// `processo::recuperar_desinstalador_esquecido`). Só na linha de comando, no processo elevado ou
/// administrador, depois de conferir a pasta, e só nos comandos que mexem numa instalação que já
/// existe: `desinstalar`, `reparar` e `atualizar`. Com a janela (`modo_janela`), quem recupera é
/// `telas::iniciar_operacao`, então não roda duas vezes. A pasta é a que `pasta_da_janela` dá, a mesma
/// que a conferência acabou de aprovar. Antes, `recuperar_se_preciso` desfaz o diário de uma operação
/// que caiu; se isso falha, o desinstalador não é mexido. Os avisos vão para o registro de eventos.
fn recuperar_desinstalador(o: &Opcoes, administrador: bool) {
    if o.modo_janela()
        || !(o.elevado || administrador)
        || !matches!(
            o.comando.as_deref(),
            Some("desinstalar" | "reparar" | "atualizar")
        )
    {
        return;
    }
    let Some(pasta) = pasta_da_janela(o, administrador) else {
        return;
    };
    let mut avisos = Vec::new();
    match instalador::transacao::recuperar_se_preciso(&pasta) {
        Ok(recuperado) => {
            if recuperado {
                avisos.push(format!(
                    "Diário de uma operação anterior recuperado em {}.",
                    pasta.display()
                ));
            }
            avisos.extend(processo::recuperar_desinstalador_esquecido(
                &pasta,
                processo::pasta_privada_atual().as_deref(),
            ));
        }
        Err(erro) => avisos.push(format!(
            "Não recuperei a operação anterior em {}: {erro}. O desinstalador esquecido ficou para depois.",
            pasta.display()
        )),
    }
    registro_de_eventos::gravar_avisos("recuperacao", &avisos);
}

fn main() -> ExitCode {
    // Antes de qualquer DLL: só System32 para as cargas dinâmicas (B2).
    processo::endurecer_busca_de_dlls();
    let argumentos: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let opcoes = match interpretar(&argumentos) {
        Ok(o) => o,
        Err(falha) => return sair_com_falha(falha),
    };
    // Fora do Windows, o stub de `sou_administrador` diz que sim (é o modo de teste). A regra de
    // administrador só vale no Windows.
    let administrador = cfg!(windows) && processo::sou_administrador();
    if let Err(erro) = conferir_processo_elevado(&opcoes, administrador, &Ambiente::do_sistema()) {
        processo::mostrar_erro(&erro.detalhes());
        return ExitCode::FAILURE;
    }
    recuperar_desinstalador(&opcoes, administrador);
    if opcoes.modo_janela() {
        return match inicio_da_janela(&opcoes, administrador) {
            Ok(inicio) => {
                let codigo = telas::abrir(inicio);
                // A cópia do `manutencao.exe` que saiu da instalação (N4) se apaga ao fim.
                processo::apagar_copia_movida();
                codigo
            }
            Err(falha) => sair_com_falha(falha),
        };
    }
    processo::anexar_ao_terminal();
    match executar(&opcoes) {
        Ok(()) => ExitCode::SUCCESS,
        Err(falha) => sair_com_falha(falha),
    }
}

fn sair_com_falha(falha: Falha) -> ExitCode {
    match falha {
        Falha::Uso(mensagem) => {
            eprintln!("{mensagem}\n\n{AJUDA}");
            ExitCode::from(2)
        }
        Falha::Erro(e) => {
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

    fn args(lista: &[&str]) -> Vec<String> {
        lista.iter().map(|a| a.to_string()).collect()
    }

    fn ler(lista: &[&str]) -> Opcoes {
        interpretar(&args(lista))
            .ok()
            .expect("a linha deve ser aceita")
    }

    fn e_uso(lista: &[&str]) -> bool {
        matches!(interpretar(&args(lista)), Err(Falha::Uso(_)))
    }

    fn amb_pf() -> Ambiente {
        Ambiente::de(&[("ProgramFiles", "C:\\Program Files")])
    }

    #[test]
    fn acao_do_windows_sem_pasta_e_aceita() {
        let o = ler(&["--acao", "desinstalar"]);
        assert_eq!(o.comando.as_deref(), Some("desinstalar"));
        assert!(o.pasta.is_none());
        assert_eq!(
            ler(&["--acao", "reparar"]).comando.as_deref(),
            Some("reparar")
        );
    }

    #[test]
    fn forma_posicional_continua_valendo() {
        let o = ler(&["instalar", "--pasta", "C:\\X", "--todos"]);
        assert_eq!(o.comando.as_deref(), Some("instalar"));
        assert_eq!(o.pasta, Some(PathBuf::from("C:\\X")));
        assert!(o.todos);
    }

    #[test]
    fn sem_valor_ou_com_opcao_desconhecida_e_uso() {
        assert!(ler(&[]).comando.is_none());
        assert!(e_uso(&["--acao"]));
        assert!(e_uso(&["desinstalar", "--nao-existe"]));
    }

    /// N1: opção repetida é erro de uso, em qualquer ordem e para qualquer opção.
    #[test]
    fn opcao_repetida_e_uso_nas_duas_ordens() {
        assert!(e_uso(&[
            "--elevado",
            "--acao",
            "reparar",
            "--pasta",
            "C:\\A",
            "--pasta",
            "C:\\B"
        ]));
        assert!(e_uso(&[
            "--elevado",
            "--acao",
            "reparar",
            "--pasta",
            "C:\\B",
            "--pasta",
            "C:\\A"
        ]));
        assert!(e_uso(&[
            "desinstalar",
            "--pasta",
            "C:\\A",
            "--pasta",
            "C:\\B"
        ]));
        assert!(e_uso(&["--acao", "reparar", "--acao", "reparar"]));
        assert!(e_uso(&["--pacote", "a.zip", "--pacote", "b.zip"]));
        assert!(e_uso(&["instalar", "--todos", "--todos"]));
        assert!(e_uso(&["--elevado", "--elevado", "--acao", "reparar"]));
    }

    /// N1: um comando só, pelo primeiro argumento ou por `--acao`.
    #[test]
    fn dois_comandos_sao_uso() {
        assert!(e_uso(&["instalar", "--acao", "reparar"]));
        assert!(e_uso(&["desinstalar", "instalar"]));
        assert!(e_uso(&["--ajuda", "--acao", "reparar"]));
    }

    #[test]
    fn linhas_gravadas_no_registro_sao_aceitas() {
        let valores = RegistroPrograma::para(Path::new("C:\\Arq\\Pasta"), "1.0", 10);
        for linha in [&valores.desinstalar, &valores.modificar] {
            let partes = dividir(linha);
            assert!(partes[0].ends_with("manutencao.exe"), "{partes:?}");
            let o = interpretar(&partes[1..])
                .ok()
                .expect("a linha gravada deve ser aceita");
            assert!(matches!(
                o.comando.as_deref(),
                Some("desinstalar" | "reparar")
            ));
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

    #[test]
    fn sem_argumentos_ou_so_com_pacote_abre_a_janela() {
        assert!(ler(&[]).modo_janela());
        assert!(ler(&["--pacote", "C:\\dist\\pacote.zip"]).modo_janela());
    }

    #[test]
    fn subcomando_e_acao_que_nao_e_manutencao_ficam_na_linha_de_comando() {
        assert!(!ler(&["instalar", "--pasta", "C:\\X"]).modo_janela());
        assert!(!ler(&["desinstalar", "--pasta", "C:\\X"]).modo_janela());
        assert!(!ler(&["info"]).modo_janela());
        assert!(!ler(&["--acao", "atualizar", "--pasta", "C:\\X"]).modo_janela());
        assert!(!ler(&["--todos"]).modo_janela());
    }

    #[test]
    fn acao_de_programas_e_recursos_abre_a_janela_na_manutencao() {
        assert_eq!(
            ler(&["--acao", "reparar", "--pasta", "C:\\X"]).acao_da_janela(),
            Some(Operacao::Reparar)
        );
        assert_eq!(
            ler(&["--acao", "desinstalar"]).acao_da_janela(),
            Some(Operacao::Desinstalar)
        );
        assert!(ler(&["--acao", "desinstalar"]).modo_janela());
        assert!(ler(&["--acao", "reparar", "--pasta", "C:\\X"]).modo_janela());
    }

    #[test]
    fn acao_da_janela_so_vale_para_reparar_e_desinstalar() {
        assert_eq!(ler(&["desinstalar"]).acao_da_janela(), None);
        assert_eq!(ler(&["--acao", "instalar"]).acao_da_janela(), None);
        assert_eq!(ler(&[]).acao_da_janela(), None);
    }

    #[test]
    fn inicio_da_janela_leva_a_acao_e_a_pasta() {
        let o = ler(&[
            "--acao",
            "desinstalar",
            "--pasta",
            "C:\\Program Files\\Axiordos\\Arq",
            "--apagar-config",
        ]);
        let inicio = inicio_da_janela(&o, false)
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
    fn relancamento_abre_a_janela_com_a_operacao() {
        let o = ler(&[
            "--elevado",
            "--acao",
            "instalar",
            "--pasta",
            "C:\\Program Files\\Axiordos\\Arq",
            "--todos-usuarios",
            "--sem-axarq",
        ]);
        assert!(o.modo_janela());
        let auto = automatico(&o).ok().expect("o relançamento deve ser aceito");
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

    /// N1 (B3): a pasta conferida é a pasta da operação. Com `--pasta` repetido nada chega a ser
    /// conferido, porque a linha já é recusada.
    #[test]
    fn processo_elevado_so_opera_em_arquivos_de_programas_a_mesma_pasta() {
        let amb = amb_pf();
        let fora = ler(&[
            "--elevado",
            "--acao",
            "reparar",
            "--pasta",
            "C:\\Users\\comum\\Arq",
        ]);
        assert!(conferir_processo_elevado(&fora, false, &amb).is_err());
        let dentro = ler(&[
            "--elevado",
            "--acao",
            "reparar",
            "--pasta",
            "C:\\Program Files\\Axiordos\\Arq",
        ]);
        assert!(conferir_processo_elevado(&dentro, false, &amb).is_ok());
        // Administrador também: a mesma regra.
        let admin_fora = ler(&["--acao", "desinstalar", "--pasta", "C:\\Users\\comum\\Arq"]);
        assert!(conferir_processo_elevado(&admin_fora, true, &amb).is_err());
        // Sem elevação e sem administrador, a pasta não é conferida (o usuário comum).
        assert!(conferir_processo_elevado(&admin_fora, false, &amb).is_ok());
    }

    /// N5: processo elevado ou administrador recusa `--pacote`.
    #[test]
    fn processo_elevado_ou_administrador_recusa_pacote() {
        let pacote = Some(Path::new("C:\\Users\\comum\\x.zip"));
        assert!(conferir_pacote(true, false, pacote).is_err());
        assert!(conferir_pacote(false, true, pacote).is_err());
        assert!(conferir_pacote(false, false, pacote).is_ok());
        assert!(conferir_pacote(true, false, None).is_ok());
        let o = ler(&[
            "--elevado",
            "--acao",
            "atualizar",
            "--pasta",
            "C:\\Program Files\\Axiordos\\Arq",
            "--todos-usuarios",
            "--pacote",
            "C:\\Users\\comum\\x.zip",
        ]);
        assert!(conferir_processo_elevado(&o, false, &amb_pf()).is_err());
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
        let o = interpretar(&copia).ok().expect("a cópia deve ser aceita");
        assert!(o.modo_janela());
        let auto = automatico(&o).ok().expect("a cópia deve ser aceita");
        assert_eq!(auto.operacao, Operacao::Desinstalar);
        assert!(auto.copia_temporaria);
        assert!(auto.apagar_config);
        assert!(!auto.elevado);
    }

    fn pacote_de_teste(com_acervo: bool, com_cycles: bool) -> Pacote {
        use instalador::empacotar::{
            ARQUIVOS_DO_CYCLES_OBRIGATORIOS, LICENCAS_ACERVO_OBRIGATORIAS,
            NOME_AVISOS_DE_TERCEIROS, NOME_LICENCA_OPENSKP, NOME_LICENCA_SKETCHCRAFT,
            NOME_MANIFESTO_ACERVO, OrigemDeComponente, empacotar,
        };
        let tmp = tempfile::tempdir().unwrap();
        let prog = tmp.path().join("prog");
        std::fs::create_dir_all(&prog).unwrap();
        std::fs::write(prog.join("axiordos-arq.exe"), b"EXE").unwrap();
        std::fs::write(prog.join(NOME_LICENCA_OPENSKP), b"MIT").unwrap();
        std::fs::write(prog.join(NOME_LICENCA_SKETCHCRAFT), b"MIT").unwrap();
        std::fs::write(prog.join(NOME_AVISOS_DE_TERCEIROS), b"AVISOS").unwrap();
        let mut origens = vec![OrigemDeComponente {
            id: instalador::pacote::COMPONENTE_OBRIGATORIO.to_string(),
            obrigatorio: true,
            pasta: prog,
        }];
        if com_acervo {
            let acervo = tmp.path().join("acervo");
            std::fs::create_dir_all(acervo.join("LICENCAS")).unwrap();
            std::fs::write(
                acervo.join(NOME_MANIFESTO_ACERVO.trim_start_matches("acervo/")),
                b"{}",
            )
            .unwrap();
            for lic in LICENCAS_ACERVO_OBRIGATORIAS {
                std::fs::write(acervo.join(lic.trim_start_matches("acervo/")), b"LIC").unwrap();
            }
            origens.push(OrigemDeComponente {
                id: COMPONENTE_ACERVO.to_string(),
                obrigatorio: false,
                pasta: acervo,
            });
        }
        if com_cycles {
            let cycles = tmp.path().join("cycles");
            for relativo in ARQUIVOS_DO_CYCLES_OBRIGATORIOS {
                let caminho = cycles.join(relativo.trim_start_matches("cycles/"));
                std::fs::create_dir_all(caminho.parent().unwrap()).unwrap();
                std::fs::write(caminho, b"CYC").unwrap();
            }
            origens.push(OrigemDeComponente {
                id: COMPONENTE_CYCLES.to_string(),
                obrigatorio: false,
                pasta: cycles,
            });
        }
        Pacote::abrir(empacotar("1.0.0", &origens).unwrap()).unwrap()
    }

    #[test]
    fn instalar_inclui_acervo_por_padrao_e_respeita_sem_acervo() {
        let pac_com = pacote_de_teste(true, true);
        let pac_sem = pacote_de_teste(false, true);

        // Sem flags: inclui acervo por padrão quando presente no pacote (sem puxar cycles).
        let o_padrao = ler(&["instalar", "--pasta", "C:\\Arq"]);
        let p_padrao = pedido_instalar(&o_padrao, PathBuf::from("C:\\Arq"), &pac_com);
        assert!(!p_padrao.todos_componentes);
        assert_eq!(p_padrao.componentes_opcionais, vec![COMPONENTE_ACERVO]);

        // Sem acervo no pacote: lista opcional fica vazia.
        let p_ausente = pedido_instalar(&o_padrao, PathBuf::from("C:\\Arq"), &pac_sem);
        assert!(p_ausente.componentes_opcionais.is_empty());

        // --com-acervo continua aceito como alias explícito/idempotente.
        let o_com = ler(&["instalar", "--pasta", "C:\\Arq", "--com-acervo"]);
        let p_com = pedido_instalar(&o_com, PathBuf::from("C:\\Arq"), &pac_com);
        assert_eq!(p_com.componentes_opcionais, vec![COMPONENTE_ACERVO]);

        // --sem-acervo omite o acervo.
        let o_sem = ler(&["instalar", "--pasta", "C:\\Arq", "--sem-acervo"]);
        let p_sem = pedido_instalar(&o_sem, PathBuf::from("C:\\Arq"), &pac_com);
        assert!(!p_sem.todos_componentes);
        assert!(p_sem.componentes_opcionais.is_empty());

        // --com-acervo e --sem-acervo juntos são erro de uso.
        assert!(e_uso(&[
            "instalar",
            "--pasta",
            "C:\\Arq",
            "--com-acervo",
            "--sem-acervo"
        ]));
    }

    #[test]
    fn atualizar_aceita_com_acervo_e_sem_acervo() {
        let o_com = ler(&["atualizar", "--pasta", "C:\\Arq", "--com-acervo"]);
        let p_com = pedido_atualizar(&o_com, PathBuf::from("C:\\Arq"));
        assert!(!p_com.todos_componentes);
        assert_eq!(p_com.adicionar_componentes, vec![COMPONENTE_ACERVO]);
        assert!(p_com.remover_componentes.is_empty());

        let o_sem = ler(&["atualizar", "--pasta", "C:\\Arq", "--sem-acervo"]);
        let p_sem = pedido_atualizar(&o_sem, PathBuf::from("C:\\Arq"));
        assert!(!p_sem.todos_componentes);
        assert!(p_sem.adicionar_componentes.is_empty());
        assert_eq!(p_sem.remover_componentes, vec![COMPONENTE_ACERVO]);

        assert!(e_uso(&[
            "atualizar",
            "--pasta",
            "C:\\Arq",
            "--com-acervo",
            "--sem-acervo"
        ]));
    }

    #[test]
    fn automatico_inclui_acervo_por_padrao_e_respeita_sem_acervo() {
        let o_padrao = ler(&[
            "--elevado",
            "--acao",
            "instalar",
            "--pasta",
            "C:\\Program Files\\Axiordos\\Arq",
            "--todos-usuarios",
        ]);
        let auto_padrao = automatico(&o_padrao).ok().expect("aceito");
        assert!(auto_padrao.incluir_acervo);

        let o_sem = ler(&[
            "--elevado",
            "--acao",
            "instalar",
            "--pasta",
            "C:\\Program Files\\Axiordos\\Arq",
            "--todos-usuarios",
            "--sem-acervo",
        ]);
        let auto_sem = automatico(&o_sem).ok().expect("aceito");
        assert!(!auto_sem.incluir_acervo);
    }

    /// Um pacote com o programa e os dois pacotes de biblioteca mínimos (acervo.json com um item, as
    /// licenças e o `release.json`): `objetos` e `extra` ligam cada um, quando pedidos.
    fn pacote_com_biblioteca() -> Pacote {
        use instalador::empacotar::{
            NOME_AVISOS_DE_TERCEIROS, NOME_LICENCA_OPENSKP, NOME_LICENCA_SKETCHCRAFT,
            OrigemDeComponente, empacotar,
        };
        let tmp = tempfile::tempdir().unwrap();
        let prog = tmp.path().join("prog");
        std::fs::create_dir_all(&prog).unwrap();
        std::fs::write(prog.join("axiordos-arq.exe"), b"EXE").unwrap();
        for nome in [
            NOME_LICENCA_OPENSKP,
            NOME_LICENCA_SKETCHCRAFT,
            NOME_AVISOS_DE_TERCEIROS,
        ] {
            std::fs::write(prog.join(nome), b"MIT").unwrap();
        }
        let mut origens = vec![OrigemDeComponente {
            id: instalador::pacote::COMPONENTE_OBRIGATORIO.to_string(),
            obrigatorio: true,
            pasta: prog,
        }];
        for (id, versao, licencas) in [
            (
                COMPONENTE_OBJETOS,
                "acervo-objetos-teste",
                ["CC0-1.0.txt", "Apache-2.0.txt"].as_slice(),
            ),
            (
                COMPONENTE_EXTRA,
                "acervo-extra-teste",
                ["CC-BY-4.0.txt"].as_slice(),
            ),
        ] {
            let pasta = tmp.path().join(id);
            std::fs::create_dir_all(pasta.join("LICENCAS")).unwrap();
            // Pasta de biblioteca precisa de ao menos um item: sem ele o componente não entra.
            let glb = b"GLB-MODELO";
            std::fs::create_dir_all(pasta.join("objetos")).unwrap();
            std::fs::write(pasta.join("objetos").join("modelo.glb"), glb).unwrap();
            let manifesto = format!(
                r#"{{"formato":1,"versao":"{versao}","itens":[{{"id":"modelo","arquivos":[{{"caminho":"objetos/modelo.glb","bytes":{},"sha256":"{}"}}]}}]}}"#,
                glb.len(),
                instalador::pacote::sha256_hex(glb)
            );
            std::fs::write(pasta.join("acervo.json"), manifesto).unwrap();
            std::fs::write(pasta.join("release.json"), b"{}").unwrap();
            std::fs::write(pasta.join("LEIA-ME.md"), b"Leia-me").unwrap();
            for lic in licencas {
                std::fs::write(pasta.join("LICENCAS").join(lic), b"LIC").unwrap();
            }
            origens.push(OrigemDeComponente {
                id: id.to_string(),
                obrigatorio: false,
                pasta,
            });
        }
        Pacote::abrir(empacotar("1.0.0", &origens).unwrap()).unwrap()
    }

    #[test]
    fn objetos_vem_por_padrao_e_o_extra_so_com_com_extra() {
        let pacote = pacote_com_biblioteca();
        let pasta = PathBuf::from("C:\\Arq");
        let padrao = pedido_instalar(
            &ler(&["instalar", "--pasta", "C:\\Arq"]),
            pasta.clone(),
            &pacote,
        );
        assert!(!padrao.todos_componentes);
        assert_eq!(padrao.componentes_opcionais, vec![COMPONENTE_OBJETOS]);

        let com = pedido_instalar(
            &ler(&["instalar", "--pasta", "C:\\Arq", "--com-extra"]),
            pasta.clone(),
            &pacote,
        );
        assert_eq!(
            com.componentes_opcionais,
            vec![COMPONENTE_OBJETOS, COMPONENTE_EXTRA]
        );

        let sem = pedido_instalar(
            &ler(&["instalar", "--pasta", "C:\\Arq", "--sem-objetos"]),
            pasta,
            &pacote,
        );
        assert!(sem.componentes_opcionais.is_empty());
    }

    #[test]
    fn todos_leva_o_extra_e_o_sem_extra_o_tira() {
        let pacote = pacote_com_biblioteca();
        let pasta = PathBuf::from("C:\\Arq");
        let todos = pedido_instalar(
            &ler(&["instalar", "--pasta", "C:\\Arq", "--todos"]),
            pasta.clone(),
            &pacote,
        );
        assert!(todos.todos_componentes);

        let sem_extra = pedido_instalar(
            &ler(&["instalar", "--pasta", "C:\\Arq", "--todos", "--sem-extra"]),
            pasta,
            &pacote,
        );
        assert!(!sem_extra.todos_componentes);
        assert_eq!(sem_extra.componentes_opcionais, vec![COMPONENTE_OBJETOS]);
    }

    #[test]
    fn com_e_sem_do_mesmo_componente_novo_e_uso() {
        assert!(e_uso(&[
            "instalar",
            "--pasta",
            "C:\\Arq",
            "--com-extra",
            "--sem-extra"
        ]));
        assert!(e_uso(&[
            "instalar",
            "--pasta",
            "C:\\Arq",
            "--com-objetos",
            "--sem-objetos"
        ]));
        assert!(e_uso(&[
            "atualizar",
            "--pasta",
            "C:\\Arq",
            "--com-extra",
            "--sem-extra"
        ]));
    }

    #[test]
    fn atualizar_adiciona_e_remove_objetos_e_extra() {
        let o = ler(&[
            "atualizar",
            "--pasta",
            "C:\\Arq",
            "--com-extra",
            "--sem-objetos",
        ]);
        let p = pedido_atualizar(&o, PathBuf::from("C:\\Arq"));
        assert_eq!(p.adicionar_componentes, vec![COMPONENTE_EXTRA]);
        assert_eq!(p.remover_componentes, vec![COMPONENTE_OBJETOS]);
        assert!(!p.todos_componentes);
    }

    const SEM_MOTOR: &str = "Este instalador não traz o motor de render final (Cycles).";

    fn recusado_por_falta_do_motor(r: Result<(), Falha>) -> bool {
        matches!(r, Err(Falha::Erro(e)) if e.detalhes().contains(SEM_MOTOR))
    }

    #[test]
    fn instalar_com_cycles_sem_o_motor_no_pacote_e_recusado_antes_de_mexer() {
        let o = ler(&["instalar", "--pasta", "C:\\Arq", "--com-cycles"]);
        assert!(recusado_por_falta_do_motor(conferir_motor_pedido(
            &o,
            &pacote_de_teste(true, false)
        )));
        assert!(conferir_motor_pedido(&o, &pacote_de_teste(true, true)).is_ok());
    }

    #[test]
    fn atualizar_com_cycles_sem_o_motor_no_pacote_e_recusado_antes_de_mexer() {
        let o = ler(&["atualizar", "--pasta", "C:\\Arq", "--com-cycles"]);
        assert!(recusado_por_falta_do_motor(conferir_motor_pedido(
            &o,
            &pacote_de_teste(false, false)
        )));
        assert!(conferir_motor_pedido(&o, &pacote_de_teste(false, true)).is_ok());
        // Sem `--com-cycles`, um pacote sem o motor passa.
        let sem = ler(&["atualizar", "--pasta", "C:\\Arq"]);
        assert!(conferir_motor_pedido(&sem, &pacote_de_teste(false, false)).is_ok());
    }

    #[test]
    fn atualizar_so_puxa_o_cycles_com_a_opcao_e_nao_tem_sem() {
        // Sem `--com-cycles`, a atualização não puxa o motor.
        let o_padrao = ler(&["atualizar", "--pasta", "C:\\Arq"]);
        let p_padrao = pedido_atualizar(&o_padrao, PathBuf::from("C:\\Arq"));
        assert!(p_padrao.adicionar_componentes.is_empty());
        assert!(p_padrao.remover_componentes.is_empty());

        // Com `--com-cycles`, ele entra; nada sai.
        let o_com = ler(&["atualizar", "--pasta", "C:\\Arq", "--com-cycles"]);
        let p_com = pedido_atualizar(&o_com, PathBuf::from("C:\\Arq"));
        assert_eq!(p_com.adicionar_componentes, vec![COMPONENTE_CYCLES]);
        assert!(p_com.remover_componentes.is_empty());
        assert!(!p_com.todos_componentes);

        // Não há `--sem-cycles`: o motor não sai pela atualização.
        assert!(e_uso(&["atualizar", "--pasta", "C:\\Arq", "--sem-cycles"]));
    }

    #[test]
    fn automatico_leva_objetos_por_padrao_e_o_extra_so_quando_pedido() {
        let base = [
            "--elevado",
            "--acao",
            "instalar",
            "--pasta",
            "C:\\Program Files\\Axiordos\\Arq",
            "--todos-usuarios",
        ];
        let padrao = automatico(&ler(&base)).ok().expect("aceito");
        assert!(padrao.incluir_objetos);
        assert!(!padrao.incluir_extra);

        let com = automatico(&ler(&[&base[..], &["--com-extra"]].concat()))
            .ok()
            .expect("aceito");
        assert!(com.incluir_extra);

        let todos = automatico(&ler(&[&base[..], &["--todos"]].concat()))
            .ok()
            .expect("aceito");
        assert!(todos.incluir_extra && todos.incluir_objetos);

        let sem = automatico(&ler(&[&base[..], &["--sem-objetos"]].concat()))
            .ok()
            .expect("aceito");
        assert!(!sem.incluir_objetos);
    }
}
