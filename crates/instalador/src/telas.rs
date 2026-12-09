//! Ponte entre a janela Slint (`ui/instalador.slint`) e a máquina de estados (`fluxo.rs`).
//!
//! A janela só mostra o que [`atualizar_janela`] copia do [`Fluxo`] e só avisa os cliques pelos
//! callbacks. Cada clique vira um [`Gesto`]; o `Fluxo` devolve um [`Comando`] quando há trabalho,
//! e este módulo o executa: operações numa thread (com [`Contexto`] e a flag de cancelamento),
//! diálogo de pasta, cópia para a área de transferência, elevação e encerramento.
//!
//! Tudo o que toca o Slint fica na thread da interface. As threads de trabalho voltam com
//! `slint::invoke_from_event_loop`.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use instalador::fluxo::{self, Aba, Comando, Evento, Fluxo, Gesto, Operacao, Situacao, Tela};
use instalador::instalacao::Instalacao;
use instalador::local::{self, Ambiente, Escopo};
use instalador::pacote::{NOME_PROGRAMA, Pacote};
use instalador::processo::{
    self, CODIGO_CONCLUIDO_ABRIR_PROGRAMA, CODIGO_ERRO, ErroProcesso, FimDoFilho,
};
use instalador::sistema::{self, Sistema};
use instalador::transacao::{self, Andamento, Contexto, Injecao, Relatorio};
use instalador::{Codigo, Erro, pacote_embutido};
use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, Model, ModelRc, VecModel};

slint::include_modules!();

/// Ícones das ações da manutenção (comandos SVG do desenho, viewBox 24).
const ICONE_ATUALIZAR: &str = "M12 4v11M7 10l5 5l5-5M5 20h14";
const ICONE_REPARAR: &str = "M14.5 5.5a4 4 0 0 0-5 5L4 16l4 4l5.5-5.5a4 4 0 0 0 5-5l-2.5 2.5l-3-3z";
const ICONE_DESINSTALAR: &str = "M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13";

/// Intervalo da dica do andamento (o desenho troca a cada 4,2 s).
const INTERVALO_DICA: Duration = Duration::from_millis(4200);

/// O que a linha de comando pediu para a janela: o pacote de `--pacote`, a pasta de `--pasta`, a
/// ação de `--acao` (que abre a manutenção já nela) e, nos relançamentos (`--elevado` ou
/// `--copia-temporaria`), a operação que começa sozinha.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inicio {
    pub pacote: Option<PathBuf>,
    pub pasta: Option<PathBuf>,
    pub acao: Option<Operacao>,
    pub automatico: Option<Automatico>,
}

/// Uma operação pedida pela linha de comando de um relançamento. O roteiro segue as mesmas
/// telas que o usuário percorreria (ver [`roteiro`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Automatico {
    pub operacao: Operacao,
    pub pasta: Option<PathBuf>,
    pub escopo: Escopo,
    pub todos_componentes: bool,
    pub atalho_area: bool,
    pub associar: bool,
    pub apagar_config: bool,
    /// Processo é a cópia temporária do `manutencao.exe` (apaga-se ao sair).
    pub copia_temporaria: bool,
    /// Processo é o filho elevado: não eleva de novo e não abre o programa (quem abre é o pai).
    pub elevado: bool,
}

impl Inicio {
    fn elevado(&self) -> bool {
        self.automatico.as_ref().is_some_and(|a| a.elevado)
    }

    fn copia(&self) -> bool {
        self.automatico.as_ref().is_some_and(|a| a.copia_temporaria)
    }
}

/// Estado da janela, guardado na thread da interface.
struct Ponte {
    janela: JanelaInstalador,
    fluxo: Fluxo,
    inicio: Inicio,
    /// Flag de cancelamento da operação em curso.
    cancelar: Option<Arc<AtomicBool>>,
    /// Código de saída do processo, definido quando a janela fecha.
    codigo: u8,
    /// Mantém o timer da dica vivo enquanto a janela existe.
    _dicas: slint::Timer,
}

thread_local! {
    static PONTE: RefCell<Option<Ponte>> = const { RefCell::new(None) };
}

/// Abre a janela do instalador e espera até ela fechar. Devolve o código de saída.
pub fn abrir(inicio: Inicio) -> ExitCode {
    let janela = match JanelaInstalador::new() {
        Ok(janela) => janela,
        Err(e) => {
            eprintln!("Não foi possível abrir a janela do instalador: {e}");
            return ExitCode::FAILURE;
        }
    };
    let (entrada, erro_inicial) = montar(&inicio);
    let mut fluxo = Fluxo::novo(entrada.clone());
    if let Some(erro) = erro_inicial {
        fluxo.falha_ao_abrir(erro);
    } else if let Some(acao) = inicio.acao
        && !fluxo.abrir_na_acao(acao)
    {
        fluxo.falha_ao_abrir(Erro::new(
            Codigo::Registro,
            "Não há instalação do Axiordos Arq para esta ação.",
        ));
    }
    janela.set_versao(versao_da(&entrada).into());
    janela.set_versao_nova(entrada.pacote.versao.clone().into());
    janela.set_animar(!processo::reduzir_movimento());
    janela.set_creditos(modelo(
        fluxo::CREDITOS
            .iter()
            .map(|c| Credito {
                nome: c.nome.into(),
                uso: c.uso.into(),
                licenca: c.licenca.into(),
            })
            .collect(),
    ));
    ligar(&janela);

    let dicas = slint::Timer::default();
    dicas.start(slint::TimerMode::Repeated, INTERVALO_DICA, gesto_da_dica);
    let automatico = inicio.automatico.clone();
    PONTE.with(|c| {
        *c.borrow_mut() = Some(Ponte {
            janela,
            fluxo,
            inicio,
            cancelar: None,
            codigo: 0,
            _dicas: dicas,
        })
    });
    atualizar();
    let _ = com_ponte(|p| p.janela.show());
    if let Some(auto) = automatico {
        if let Some(Some(comando)) = com_ponte(|p| roteiro(&mut p.fluxo, &auto, &espaco_da_pasta)) {
            executar_comando(comando);
        }
        atualizar();
    }
    if let Err(e) = slint::run_event_loop_until_quit() {
        eprintln!("Falha na janela do instalador: {e}");
        return ExitCode::FAILURE;
    }
    let codigo = PONTE
        .with(|c| c.borrow_mut().take())
        .map_or(0, |p| p.codigo);
    ExitCode::from(codigo)
}

/// Roda `f` com a ponte da janela. `None` quando a janela já foi fechada.
///
/// Não chame `gesto`, `atualizar` ou outra função deste módulo dentro de `f`: elas também
/// pegam a ponte, e a segunda tentativa entraria em pânico.
fn com_ponte<R>(f: impl FnOnce(&mut Ponte) -> R) -> Option<R> {
    PONTE.with(|c| c.borrow_mut().as_mut().map(f))
}

/// Copia o estado do `Fluxo` para as propriedades da janela.
fn atualizar() {
    com_ponte(|p| atualizar_janela(&p.fluxo, &p.janela));
}

/// Copia o estado do `Fluxo` para as propriedades da janela. Não mexe nas propriedades de
/// configuração (versão, créditos, animação), que são preenchidas uma vez na abertura.
pub fn atualizar_janela(fluxo: &Fluxo, janela: &JanelaInstalador) {
    janela.set_tela(indice_da_tela(fluxo.tela()));
    janela.set_rodape(fluxo.rodape().into());
    janela.set_passos(modelo(
        fluxo
            .passos()
            .into_iter()
            .map(|p| Passo {
                numero: p.numero.into(),
                nome: p.nome.into(),
                feito: p.situacao == Situacao::Feita,
                atual: p.situacao == Situacao::Agora,
            })
            .collect(),
    ));

    // Boas-vindas.
    janela.set_requisitos(modelo(
        fluxo
            .requisitos()
            .into_iter()
            .enumerate()
            .map(|(i, r)| Requisito {
                nome: r.nome.into(),
                valor: r.valor.into(),
                atende: r.atende,
                aviso: if r.atende {
                    "".into()
                } else {
                    aviso_do_requisito(i).into()
                },
            })
            .collect(),
    ));
    // Barra de baixo: a lista inteira vem do `Fluxo`. O `gesto` de cada item é a posição dele na
    // lista; `on_botao_clicado` volta a posição para o `Gesto` (ver `ligar`).
    janela.set_botoes(modelo(
        fluxo
            .botoes()
            .into_iter()
            .enumerate()
            .map(|(posicao, b)| BotaoTela {
                gesto: posicao as i32,
                texto: b.rotulo.into(),
                habilitado: b.habilitado,
                estilo: codigo_do_estilo(b.estilo),
            })
            .collect(),
    ));

    // Licença.
    janela.set_aba_creditos(fluxo.aba() == Aba::Creditos);
    janela.set_aceite(fluxo.aceite());

    // Local.
    janela.set_para_todos(fluxo.escopo() == Escopo::TodosUsuarios);
    janela.set_pasta(fluxo.pasta().display().to_string().into());
    janela.set_opcoes(modelo(
        fluxo
            .opcoes()
            .into_iter()
            .map(|o| Opcao {
                nome: o.nome.into(),
                nota: o.nota.into(),
                ligado: o.ligado,
                habilitada: o.disponivel,
            })
            .collect(),
    ));

    atualizar_andamento(fluxo, janela);

    // Pronto.
    let fim = fluxo.fim();
    janela.set_fim_titulo(fim.titulo.into());
    janela.set_fim_texto(fim.texto.into());
    janela.set_fim_mouse(fim.lembrete_mouse.is_some());
    janela.set_fim_abrir(fim.pode_abrir);
    janela.set_abrir(fim.abrir_marcado);

    // Erro.
    if let Some(erro) = fluxo.erro() {
        janela.set_erro_codigo(erro.codigo.texto().into());
        janela.set_erro_caminho(
            erro.caminho
                .as_ref()
                .map_or_else(|| "—".to_string(), |c| c.display().to_string())
                .into(),
        );
        let mensagem = match &erro.do_sistema {
            Some(sistema) => format!("{}\n{sistema}", erro.mensagem),
            None => erro.mensagem.clone(),
        };
        janela.set_erro_mensagem(mensagem.into());
        janela.set_erro_registro(
            erro.registro
                .as_ref()
                .map_or_else(String::new, |r| r.display().to_string())
                .into(),
        );
    }

    // Manutenção.
    janela.set_acao(id_da_acao(fluxo.acao()).into());
    janela.set_acoes(modelo(
        fluxo
            .acoes()
            .into_iter()
            .map(|a| Acao {
                id: id_da_acao(a.operacao).into(),
                nome: a.nome.into(),
                texto: a.texto.into(),
                selo: a.selo.unwrap_or_default().into(),
                icone: icone_da_acao(a.operacao).into(),
            })
            .collect(),
    ));

    // Confirmar.
    let confirmacao = fluxo.confirmacao();
    janela.set_conf_titulo(confirmacao.titulo.into());
    janela.set_conf_texto(confirmacao.texto.into());
    janela.set_conf_aviso(confirmacao.aviso.into());
    janela.set_conf_aviso_verde(confirmacao.aviso_verde);
    janela.set_conf_botao(confirmacao.rotulo_botao.into());
    janela.set_conf_botao_perigo(confirmacao.estilo == fluxo::Estilo::Perigo);
    janela.set_mostrar_apagar(confirmacao.apagar.is_some());
    janela.set_apagar_config(confirmacao.apagar.as_ref().is_some_and(|a| a.marcado));
}

/// O andamento e as dicas. As dicas são trocadas só quando mudam de tela, para não reiniciar
/// o efeito de troca a cada evento de andamento.
fn atualizar_andamento(fluxo: &Fluxo, janela: &JanelaInstalador) {
    let Some(andamento) = fluxo.andamento() else {
        return;
    };
    // Dica e esboço são do núcleo (`proxima_dica` pelo timer); a janela só mostra com o fade.
    janela.set_dica_atual(fluxo.indice_dica() as i32);
    janela.set_quadro((fluxo.indice_dica() % 3) as i32);
    janela.set_andamento_rotulo(andamento.rotulo.into());
    janela.set_progresso(i32::from(andamento.percentual));
    janela.set_etapa_atual(andamento.etapa_atual.into());
    janela.set_etapas(modelo(
        andamento
            .etapas
            .into_iter()
            .map(|e| Etapa {
                nome: e.nome.into(),
                feita: e.situacao == Situacao::Feita,
                agora: e.situacao == Situacao::Agora,
            })
            .collect(),
    ));
    let com_dicas = andamento.dica.is_some();
    let esperadas = if com_dicas { fluxo::DICAS.len() } else { 0 };
    if janela.get_dicas().row_count() != esperadas {
        janela.set_dicas(modelo(
            fluxo::DICAS
                .iter()
                .take(esperadas)
                .map(|(titulo, texto)| Dica {
                    titulo: (*titulo).into(),
                    texto: (*texto).into(),
                })
                .collect(),
        ));
    }
}

/// Monta a entrada do fluxo a partir do que o Windows e a linha de comando informam. Devolve
/// também o erro que precisa aparecer logo na abertura (pacote ausente ou recuperação falhou).
fn montar(inicio: &Inicio) -> (fluxo::Entrada, Option<Erro>) {
    let ambiente = Ambiente::do_sistema();
    let sistema = sistema::padrao();
    // A pasta de `--pasta` manda; sem ela, a pasta do próprio exe (onde fica o `instalacao.json`).
    let pasta_preferida = inicio.pasta.clone().or_else(|| {
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
    });
    let instalacao = achar_instalacao(sistema.as_ref(), pasta_preferida.as_deref());
    let mut erro = None;
    if let Some(i) = &instalacao
        && let Err(e) = transacao::recuperar_se_preciso(&i.pasta)
    {
        erro = Some(e);
    }
    let pacote = match abrir_pacote(inicio.pacote.as_deref()) {
        Ok(pacote) => pacote_info(&pacote),
        Err(e) => {
            erro = erro.or(Some(e));
            fluxo::PacoteInfo {
                versao: String::new(),
                componentes: Vec::new(),
            }
        }
    };
    let pasta_do_espaco = instalacao
        .as_ref()
        .map(|i| i.pasta.clone())
        .or_else(|| local::pasta_padrao(Escopo::TodosUsuarios, &ambiente))
        .unwrap_or_default();
    let computador = dados_do_computador(sistema.as_ref(), &pasta_do_espaco);
    (
        montar_entrada(computador, pacote, instalacao, &ambiente),
        erro,
    )
}

/// A entrada do fluxo, com as pastas padrão de cada escopo. Função pura: recebe os dados prontos.
pub fn montar_entrada(
    computador: fluxo::Computador,
    pacote: fluxo::PacoteInfo,
    instalacao: Option<fluxo::InstalacaoAtual>,
    ambiente: &Ambiente,
) -> fluxo::Entrada {
    fluxo::Entrada {
        computador,
        pacote,
        instalacao,
        pasta_todos: local::pasta_padrao(Escopo::TodosUsuarios, ambiente).unwrap_or_default(),
        pasta_so_mim: local::pasta_padrao(Escopo::SoParaMim, ambiente).unwrap_or_default(),
    }
}

fn dados_do_computador(sistema: &dyn Sistema, pasta: &Path) -> fluxo::Computador {
    let suporte = processo::suporte_grafico();
    fluxo::Computador {
        versao_windows: sistema.versao_do_windows(),
        windows_64: sistema.windows_de_64_bits(),
        placa: suporte.adaptador,
        placa_atende: suporte.directx12 || suporte.vulkan,
        espaco_livre: sistema.espaco_livre(pasta).unwrap_or(0),
    }
}

/// Resumo do pacote que a tela usa: a versão e o tamanho de cada componente.
pub fn pacote_info(pacote: &Pacote) -> fluxo::PacoteInfo {
    fluxo::PacoteInfo {
        versao: pacote.manifesto.versao.clone(),
        componentes: pacote
            .componentes()
            .iter()
            .map(|c| fluxo::ComponentePacote {
                id: c.id.clone(),
                tamanho: c
                    .arquivos
                    .iter()
                    .fold(0u64, |soma, a| soma.saturating_add(a.tamanho)),
            })
            .collect(),
    }
}

/// A instalação existente: a pasta preferida (se tiver `instalacao.json`), depois a entrada do
/// Windows em todos os usuários e a do usuário atual.
fn achar_instalacao(
    sistema: &dyn Sistema,
    pasta_preferida: Option<&Path>,
) -> Option<fluxo::InstalacaoAtual> {
    if let Some(pasta) = pasta_preferida
        && let Some(i) = Instalacao::ler(pasta).ok().flatten()
    {
        return Some(fluxo::InstalacaoAtual {
            versao: i.versao,
            pasta: pasta.to_path_buf(),
            escopo: i.escopo,
        });
    }
    for escopo in [Escopo::TodosUsuarios, Escopo::SoParaMim] {
        if let Ok(Some(registro)) = sistema.registro_ler(escopo) {
            return Some(fluxo::InstalacaoAtual {
                versao: registro.versao,
                pasta: PathBuf::from(registro.pasta),
                escopo,
            });
        }
    }
    None
}

fn abrir_pacote(arquivo: Option<&Path>) -> Result<Pacote, Erro> {
    match arquivo {
        Some(caminho) => Pacote::abrir_arquivo(caminho),
        None => match pacote_embutido() {
            Some(bytes) => Pacote::abrir(bytes.to_vec()),
            None => Err(Erro::new(
                Codigo::PacoteAusente,
                "Este instalador não tem o programa dentro. Use --pacote <zip>.",
            )),
        },
    }
}

fn versao_da(entrada: &fluxo::Entrada) -> String {
    entrada
        .instalacao
        .as_ref()
        .map_or_else(|| entrada.pacote.versao.clone(), |i| i.versao.clone())
}

/// Roteiro de uma operação pedida pela linha de comando de um relançamento. Anda pelas mesmas
/// telas que o usuário percorreria e devolve o comando que a tela Confirmar/Instalar geraria.
/// Quando algo não pode seguir (por exemplo, a operação não está disponível), devolve `None`
/// e a janela fica na tela em que parou.
pub fn roteiro(
    fluxo: &mut Fluxo,
    auto: &Automatico,
    espaco_de: &dyn Fn(&Path) -> u64,
) -> Option<Comando> {
    match auto.operacao {
        Operacao::Instalar => {
            if fluxo.tela() == Tela::Boasvindas {
                fluxo.acionar(Gesto::Comecar);
            }
            if fluxo.tela() == Tela::Licenca {
                if !fluxo.aceite() {
                    fluxo.acionar(Gesto::AlternarAceite);
                }
                fluxo.acionar(Gesto::Avancar);
            }
            if fluxo.tela() != Tela::Local {
                return None;
            }
            fluxo.acionar(Gesto::EscolherEscopo(auto.escopo));
            if let Some(pasta) = &auto.pasta {
                fluxo.definir_pasta(pasta.clone());
            }
            fluxo.definir_espaco_livre(espaco_de(&fluxo.pasta()));
            let desejadas = [
                (fluxo::Opcao::Atalho, auto.atalho_area),
                (fluxo::Opcao::AbrirAxarq, auto.associar),
                (fluxo::Opcao::Cycles, auto.todos_componentes),
            ];
            for (opcao, desejada) in desejadas {
                let vista = fluxo.opcoes().into_iter().find(|o| o.opcao == opcao);
                if vista.is_some_and(|v| v.disponivel && v.ligado != desejada) {
                    fluxo.acionar(Gesto::AlternarOpcao(opcao));
                }
            }
            fluxo.acionar(Gesto::Instalar)
        }
        _ => {
            if fluxo.tela() != Tela::Manutencao {
                return None;
            }
            if !fluxo.acoes().iter().any(|a| a.operacao == auto.operacao) {
                return None;
            }
            fluxo.acionar(Gesto::EscolherAcao(auto.operacao));
            fluxo.acionar(Gesto::Continuar);
            if auto.operacao == Operacao::Desinstalar && fluxo.apagar_config() != auto.apagar_config
            {
                fluxo.acionar(Gesto::AlternarApagarConfig);
            }
            fluxo.acionar(Gesto::Confirmar)
        }
    }
}

/// As opções que a operação leva na linha de comando, como a tela as escolheu: as da instalação e
/// `--apagar-config` da desinstalação. Não inclui a pasta nem o pacote.
pub fn opcoes_do_comando(comando: &Comando) -> Vec<String> {
    let mut extras: Vec<String> = Vec::new();
    match comando {
        Comando::Instalar(p) => {
            if p.escopo == Escopo::TodosUsuarios {
                extras.push("--todos-usuarios".into());
            }
            if p.todos_componentes {
                extras.push("--todos".into());
            }
            if p.atalho_area {
                extras.push("--atalho-area".into());
            }
            if !p.associar {
                extras.push("--sem-axarq".into());
            }
        }
        Comando::Desinstalar(p) if p.apagar_config => extras.push("--apagar-config".into()),
        _ => {}
    }
    extras
}

/// Os argumentos do relançamento elevado de uma operação: `--elevado --acao <op> --pasta <p>`
/// e as opções que a operação usa. `copia` indica que o processo é a cópia temporária.
pub fn argumentos_de_relancamento(
    comando: &Comando,
    copia: bool,
    pacote: Option<&Path>,
) -> Option<Vec<String>> {
    let acao = match comando {
        Comando::Instalar(_) => "instalar",
        Comando::Atualizar(_) => "atualizar",
        Comando::Reparar(_) => "reparar",
        Comando::Desinstalar(_) => "desinstalar",
        _ => return None,
    };
    let pasta = comando.pasta()?;
    let mut extras = opcoes_do_comando(comando);
    if let Some(caminho) = pacote {
        extras.push("--pacote".into());
        extras.push(caminho.to_string_lossy().into_owned());
    }
    Some(processo::argumentos_do_relancamento(
        acao, pasta, true, copia, &extras,
    ))
}

/// Precisa de administrador quando a instalação é de todos os usuários e este processo não é
/// administrador. O filho elevado não eleva de novo.
pub fn precisa_elevar(escopo: Escopo, administrador: bool, ja_elevado: bool) -> bool {
    escopo == Escopo::TodosUsuarios && !administrador && !ja_elevado
}

/// Pela desinstalação feita de dentro da própria pasta, o executável não pode apagar a si mesmo:
/// é preciso a cópia temporária.
pub fn e_copia_necessaria(exe: &Path, pasta: &Path) -> bool {
    // Texto, e não `Path::parent`: caminhos do Windows com `\` precisam ser lidos assim em
    // qualquer plataforma (e nos testes do Linux).
    let exe = exe.to_string_lossy();
    exe.rsplit_once(['\\', '/'])
        .is_some_and(|(dir, _)| chave_de_caminho(dir) == chave_de_caminho(&pasta.to_string_lossy()))
}

fn chave_de_caminho(texto: &str) -> String {
    texto
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

/// Dispara um comando do `Fluxo` com a janela. Chamado por [`gesto`] e pelo roteiro.
fn executar_comando(comando: Comando) {
    match comando {
        Comando::EscolherPasta => escolher_pasta(),
        Comando::CancelarOperacao => {
            com_ponte(|p| {
                if let Some(flag) = &p.cancelar {
                    flag.store(true, Ordering::SeqCst);
                }
            });
        }
        Comando::CopiarDetalhes(texto) => {
            let _ = processo::copiar_texto(&texto);
        }
        Comando::Fechar { abrir_programa } => sair(abrir_programa, 0),
        operacao => iniciar_operacao(operacao),
    }
}

fn escolher_pasta() {
    if let Some(pasta) = rfd::FileDialog::new().pick_folder() {
        com_ponte(|p| {
            p.fluxo.definir_pasta(pasta);
            medir_espaco(&mut p.fluxo);
        });
    }
}

/// O espaço livre da pasta que vale agora (a do escopo escolhido ou a escolhida pela pessoa).
fn espaco_da_pasta(pasta: &Path) -> u64 {
    sistema::padrao().espaco_livre(pasta).unwrap_or(0)
}

/// Mede de novo o espaço livre na pasta que vale agora: o rodapé e Começar/Instalar dependem dele.
fn medir_espaco(fluxo: &mut Fluxo) {
    let pasta = fluxo.pasta();
    fluxo.definir_espaco_livre(espaco_da_pasta(&pasta));
}

/// Começa a operação: pela cópia temporária (desinstalar de dentro da pasta), pela elevação
/// (todos os usuários sem administrador) ou direto numa thread.
fn iniciar_operacao(comando: Comando) {
    let Some((escopo, inicio)) = com_ponte(|p| (p.fluxo.escopo(), p.inicio.clone())) else {
        return;
    };
    let exe = std::env::current_exe().unwrap_or_default();
    if let Comando::Desinstalar(pedido) = &comando
        && !inicio.copia()
        && e_copia_necessaria(&exe, &pedido.pasta)
    {
        // Com a instalação de todos os usuários, a cópia já sobe elevada (uma permissão só).
        let elevada = precisa_elevar(escopo, processo::sou_administrador(), inicio.elevado());
        let extras = opcoes_do_comando(&comando);
        match processo::iniciar_copia_temporaria(&pedido.pasta, "desinstalar", &extras, elevada) {
            Ok(()) => sair(None, 0),
            Err(e) => falha(Erro::new(Codigo::Windows, e.to_string())),
        }
        return;
    }
    if precisa_elevar(escopo, processo::sou_administrador(), inicio.elevado())
        && let Some(args) =
            argumentos_de_relancamento(&comando, inicio.copia(), inicio.pacote.as_deref())
    {
        elevar(args, comando.pasta().map(Path::to_path_buf));
        return;
    }
    iniciar_thread(comando, inicio.pacote);
}

/// Roda a operação numa thread. O andamento e o fim voltam pelo laço de eventos.
fn iniciar_thread(comando: Comando, pacote: Option<PathBuf>) {
    let cancelar = Arc::new(AtomicBool::new(false));
    let flag = cancelar.clone();
    com_ponte(|p| p.cancelar = Some(cancelar));
    std::thread::spawn(move || {
        let evento = match executar_operacao(&comando, &flag, pacote.as_deref()) {
            Ok(relatorio) => Evento::Concluido(relatorio),
            Err(erro) => Evento::Falhou(erro),
        };
        let _ = slint::invoke_from_event_loop(move || receber(evento));
    });
}

fn executar_operacao(
    comando: &Comando,
    cancelar: &AtomicBool,
    pacote: Option<&Path>,
) -> Result<Relatorio, Erro> {
    let ambiente = Ambiente::do_sistema();
    let sistema = sistema::padrao();
    let pasta_de_log = std::env::temp_dir();
    let copia = std::env::current_exe()
        .map_err(|e| Erro::new(Codigo::Arquivo, format!("não sei onde estou: {e}")))?;
    let mut andamento = |a: Andamento| {
        let _ = slint::invoke_from_event_loop(move || receber(Evento::Andamento(a)));
    };
    let mut ctx = Contexto {
        sistema: sistema.as_ref(),
        ambiente: &ambiente,
        pasta_de_log: &pasta_de_log,
        cancelar: Some(cancelar),
        andamento: &mut andamento,
        injecao: Injecao::default(),
    };
    match comando {
        Comando::Instalar(pedido) => {
            let mut pacote = abrir_pacote(pacote)?;
            transacao::instalar(&mut ctx, pedido, &mut pacote, &copia)
        }
        Comando::Atualizar(pedido) => {
            let mut pacote = abrir_pacote(pacote)?;
            transacao::atualizar(&mut ctx, pedido, &mut pacote, &copia)
        }
        Comando::Reparar(pedido) => {
            let mut pacote = abrir_pacote(pacote)?;
            transacao::reparar(&mut ctx, pedido, &mut pacote, &copia)
        }
        Comando::Desinstalar(pedido) => transacao::desinstalar(&mut ctx, pedido),
        _ => Err(Erro::new(Codigo::Uso, "Esta ação não é uma operação.")),
    }
}

/// Recebe o andamento, o fim ou a falha da operação (sempre na thread da interface).
fn receber(evento: Evento) {
    com_ponte(|p| p.fluxo.evento(evento));
    atualizar();
}

/// Mostra um erro que não veio de uma operação (por exemplo, a cópia temporária não saiu).
fn falha(erro: Erro) {
    receber(Evento::Falhou(erro));
}

/// Esconde a janela e espera o filho elevado. O resultado volta por [`fim_elevacao`].
fn elevar(args: Vec<String>, pasta: Option<PathBuf>) {
    com_ponte(|p| {
        let _ = p.janela.hide();
    });
    std::thread::spawn(move || {
        let resultado = processo::relancar_elevado(&args);
        let _ = slint::invoke_from_event_loop(move || fim_elevacao(resultado, pasta));
    });
}

/// O filho elevado terminou. Com `ConcluidoAbrirPrograma`, quem abre o programa é este processo
/// (sem elevação). Se o usuário recusou o aviso do Windows, a janela volta com o erro.
fn fim_elevacao(resultado: Result<FimDoFilho, ErroProcesso>, pasta: Option<PathBuf>) {
    com_ponte(|p| {
        let _ = p.janela.show();
    });
    match resultado {
        Ok(FimDoFilho::Concluido) => sair(None, 0),
        Ok(FimDoFilho::ConcluidoAbrirPrograma) => sair(pasta, 0),
        Ok(FimDoFilho::Falhou(_)) => sair(None, CODIGO_ERRO as u8),
        Err(e) => falha(Erro::new(Codigo::Windows, e.to_string())),
    }
}

/// Fecha a janela. Com `abrir`, o programa instalado abre (sem elevação); no filho elevado,
/// só se sinaliza com o código de saída, e o pai é quem abre.
fn sair(abrir: Option<PathBuf>, codigo: u8) {
    com_ponte(|p| {
        let elevado = p.inicio.elevado();
        let mut codigo_final = codigo;
        if let Some(pasta) = abrir {
            if elevado {
                codigo_final = CODIGO_CONCLUIDO_ABRIR_PROGRAMA as u8;
            } else {
                let _ = processo::abrir_programa(&pasta.join(NOME_PROGRAMA));
            }
        }
        if p.inicio.copia()
            && let Ok(exe) = std::env::current_exe()
        {
            let _ = processo::apagar_ao_sair(&exe);
        }
        p.codigo = codigo_final;
    });
    let _ = slint::quit_event_loop();
}

/// Gesto da tela: aplica no `Fluxo` e executa o comando que ele devolver. Trocar o escopo ou a
/// pasta muda o espaço livre que vale, então ele é medido de novo.
fn gesto(gesto: Gesto) {
    let troca_pasta = matches!(gesto, Gesto::EscolherEscopo(_) | Gesto::AlterarPasta);
    let comando = com_ponte(|p| {
        let comando = p.fluxo.acionar(gesto);
        if troca_pasta {
            medir_espaco(&mut p.fluxo);
        }
        comando
    });
    if let Some(Some(comando)) = comando {
        executar_comando(comando);
    }
    atualizar();
}

/// Gesto que só vale quando o valor pedido é diferente do atual (os callbacks de caixa avisam o
/// novo valor, e o `Fluxo` só alterna).
fn gesto_se(decidir: impl FnOnce(&mut Ponte) -> Option<Gesto>) {
    if let Some(Some(g)) = com_ponte(decidir) {
        gesto(g);
    }
}

fn gesto_da_dica() {
    com_ponte(|p| p.fluxo.proxima_dica());
    atualizar();
}

/// Clique no X da janela. Durante uma operação o X é ignorado (não se abandona a instalação
/// pela metade). Na tela de erro, o código de saída informa a falha.
fn fechar_pela_janela() {
    let Some((em_curso, tela)) = com_ponte(|p| (p.fluxo.em_curso(), p.fluxo.tela())) else {
        return;
    };
    if em_curso {
        return;
    }
    let codigo = if tela == Tela::Erro {
        CODIGO_ERRO as u8
    } else {
        0
    };
    sair(None, codigo);
}

fn ligar(janela: &JanelaInstalador) {
    janela.on_minimizar(|| {
        com_ponte(|p| {
            p.janela.window().set_minimized(true);
        });
    });
    janela.on_fechar(fechar_pela_janela);
    // Arrastar pela faixa de cima: o winit começa o arrasto com o botão do mouse ainda apertado.
    janela.on_arrastar(|| {
        com_ponte(|p| {
            let _ = p.janela.window().with_winit_window(|w| w.drag_window());
        });
    });
    janela.on_alterar_pasta(|| gesto(Gesto::AlterarPasta));
    // Todos os botões da barra vêm por aqui: `posicao` é o índice em `Fluxo::botoes()` (ver
    // `atualizar_janela`). Só vale o botão habilitado; o gesto sai da lista atual.
    janela.on_botao_clicado(|posicao| {
        let escolhido = com_ponte(|p| {
            usize::try_from(posicao).ok().and_then(|i| {
                p.fluxo
                    .botoes()
                    .get(i)
                    .filter(|b| b.habilitado)
                    .map(|b| b.gesto)
            })
        })
        .flatten();
        if let Some(g) = escolhido {
            gesto(g);
        }
    });
    janela.on_mudar_aba(|creditos| {
        gesto(if creditos {
            Gesto::MostrarCreditos
        } else {
            Gesto::MostrarContrato
        });
    });
    janela.on_aceite_alterado(|valor| {
        gesto_se(move |p| (p.fluxo.aceite() != valor).then_some(Gesto::AlternarAceite));
    });
    janela.on_escopo_escolhido(|todos| {
        gesto(Gesto::EscolherEscopo(if todos {
            Escopo::TodosUsuarios
        } else {
            Escopo::SoParaMim
        }));
    });
    janela.on_opcao_alternada(|indice, valor| {
        gesto_se(move |p| {
            let opcao = opcao_do_indice(indice)?;
            let vista = p.fluxo.opcoes().into_iter().find(|o| o.opcao == opcao)?;
            (vista.disponivel && vista.ligado != valor).then_some(Gesto::AlternarOpcao(opcao))
        });
    });
    janela.on_acao_escolhida(|id| {
        if let Some(operacao) = operacao_do_id(id.as_str()) {
            gesto(Gesto::EscolherAcao(operacao));
        }
    });
    janela.on_apagar_config_alterado(|valor| {
        gesto_se(move |p| {
            (p.fluxo.apagar_config() != valor).then_some(Gesto::AlternarApagarConfig)
        });
    });
    janela.on_abrir_alterado(|valor| {
        gesto_se(move |p| {
            (p.fluxo.abrir_programa() != valor).then_some(Gesto::AlternarAbrirPrograma)
        });
    });
}

/// Código do estilo do botão na janela: 0 secundário, 1 primário, 2 perigo (ver `BotaoTela`).
fn codigo_do_estilo(estilo: fluxo::Estilo) -> i32 {
    match estilo {
        fluxo::Estilo::Secundario => 0,
        fluxo::Estilo::Primario => 1,
        fluxo::Estilo::Perigo => 2,
    }
}

fn modelo<T: Clone + 'static>(itens: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(itens))
}

fn indice_da_tela(tela: Tela) -> i32 {
    match tela {
        Tela::Boasvindas => 0,
        Tela::Licenca => 1,
        Tela::Local => 2,
        Tela::Andamento => 3,
        Tela::Fim => 4,
        Tela::Erro => 5,
        Tela::Manutencao => 6,
        Tela::Confirmar => 7,
    }
}

fn id_da_acao(operacao: Operacao) -> &'static str {
    match operacao {
        Operacao::Atualizar => "atualizar",
        Operacao::Reparar => "reparar",
        Operacao::Desinstalar => "desinstalar",
        Operacao::Instalar => "instalar",
    }
}

fn operacao_do_id(id: &str) -> Option<Operacao> {
    match id {
        "atualizar" => Some(Operacao::Atualizar),
        "reparar" => Some(Operacao::Reparar),
        "desinstalar" => Some(Operacao::Desinstalar),
        _ => None,
    }
}

fn icone_da_acao(operacao: Operacao) -> &'static str {
    match operacao {
        Operacao::Atualizar => ICONE_ATUALIZAR,
        Operacao::Reparar => ICONE_REPARAR,
        Operacao::Desinstalar | Operacao::Instalar => ICONE_DESINSTALAR,
    }
}

fn opcao_do_indice(indice: i32) -> Option<fluxo::Opcao> {
    match indice {
        0 => Some(fluxo::Opcao::Atalho),
        1 => Some(fluxo::Opcao::AbrirAxarq),
        2 => Some(fluxo::Opcao::Cycles),
        _ => None,
    }
}

/// Aviso de cada requisito da lista de boas-vindas, pela posição (0 Windows, 1 placa, 2 espaço).
fn aviso_do_requisito(indice: usize) -> &'static str {
    match indice {
        0 => "Este instalador precisa de Windows de 64 bits",
        1 => "Sem DirectX 12 nem Vulkan: o render 3D pode não funcionar",
        _ => "Falta espaço no disco para instalar",
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use instalador::fluxo::{
        ComponentePacote, Computador, InstalacaoAtual, PacoteInfo, PassoPainel,
    };
    use instalador::transacao::PedidoInstalar;

    const GIGA: u64 = 1 << 30;

    fn espaco_de_teste(_: &Path) -> u64 {
        10 * GIGA
    }

    fn pouco_espaco(_: &Path) -> u64 {
        1 << 20
    }

    fn entrada(instalacao: Option<InstalacaoAtual>, versao_do_pacote: &str) -> fluxo::Entrada {
        let computador = Computador {
            versao_windows: "Windows 11 (25H2)".into(),
            windows_64: true,
            placa: Some("Placa de teste".into()),
            placa_atende: true,
            espaco_livre: 10 * GIGA,
        };
        let pacote = PacoteInfo {
            versao: versao_do_pacote.into(),
            componentes: vec![
                ComponentePacote {
                    id: "programa".into(),
                    tamanho: 100 << 20,
                },
                ComponentePacote {
                    id: "cycles".into(),
                    tamanho: 400 << 20,
                },
            ],
        };
        let ambiente = Ambiente::de(&[
            ("ProgramFiles", "C:\\Program Files"),
            ("LOCALAPPDATA", "C:\\Users\\Ana\\AppData\\Local"),
        ]);
        montar_entrada(computador, pacote, instalacao, &ambiente)
    }

    fn automatico(operacao: Operacao) -> Automatico {
        Automatico {
            operacao,
            pasta: None,
            escopo: Escopo::SoParaMim,
            todos_componentes: false,
            atalho_area: false,
            associar: true,
            apagar_config: false,
            copia_temporaria: false,
            elevado: false,
        }
    }

    fn instalado(versao: &str) -> InstalacaoAtual {
        InstalacaoAtual {
            versao: versao.into(),
            pasta: PathBuf::from("C:\\Program Files\\Axiordos\\Arq"),
            escopo: Escopo::TodosUsuarios,
        }
    }

    #[test]
    fn montar_entrada_usa_as_pastas_padrao_de_cada_escopo() {
        let e = entrada(None, "1.2.0");
        assert!(e.pasta_todos.to_string_lossy().contains("Program Files"));
        assert!(e.pasta_so_mim.to_string_lossy().contains("Programs"));
        assert!(e.instalacao.is_none());
        assert_eq!(e.pacote.versao, "1.2.0");
    }

    #[test]
    fn precisa_elevar_so_para_todos_os_usuarios_sem_administrador() {
        assert!(precisa_elevar(Escopo::TodosUsuarios, false, false));
        assert!(!precisa_elevar(Escopo::TodosUsuarios, true, false));
        assert!(!precisa_elevar(Escopo::TodosUsuarios, false, true));
        assert!(!precisa_elevar(Escopo::SoParaMim, false, false));
    }

    #[test]
    fn copia_temporaria_so_quando_o_exe_esta_na_pasta() {
        let pasta = Path::new("C:\\Program Files\\Axiordos\\Arq");
        assert!(e_copia_necessaria(
            Path::new("C:\\Program Files\\Axiordos\\Arq\\manutencao.exe"),
            pasta
        ));
        assert!(e_copia_necessaria(
            Path::new("c:/program files/axiordos/arq/manutencao.exe"),
            pasta
        ));
        assert!(!e_copia_necessaria(
            Path::new("C:\\Users\\Ana\\AppData\\Local\\Temp\\manutencao.exe"),
            pasta
        ));
    }

    #[test]
    fn relancamento_leva_as_opcoes_da_instalacao() {
        let pedido = PedidoInstalar {
            pasta: PathBuf::from("C:\\Program Files\\Axiordos\\Arq"),
            escopo: Escopo::TodosUsuarios,
            todos_componentes: true,
            atalho_area: false,
            associar: false,
        };
        let args = argumentos_de_relancamento(
            &Comando::Instalar(pedido),
            false,
            Some(Path::new("C:\\dist\\pacote.zip")),
        )
        .expect("instalar tem argumentos");
        for esperado in [
            "--elevado",
            "--acao",
            "instalar",
            "--pasta",
            "--todos-usuarios",
            "--todos",
            "--sem-axarq",
            "--pacote",
        ] {
            assert!(
                args.iter().any(|a| a == esperado),
                "falta {esperado}: {args:?}"
            );
        }
        assert!(!args.iter().any(|a| a == "--atalho-area"));
        assert!(!args.iter().any(|a| a == "--copia-temporaria"));
    }

    #[test]
    fn roteiro_instala_no_escopo_e_nas_opcoes_pedidas() {
        let mut fluxo = Fluxo::novo(entrada(None, "1.2.0"));
        let auto = Automatico {
            pasta: Some(PathBuf::from("D:\\Apps\\Arq")),
            atalho_area: false,
            ..automatico(Operacao::Instalar)
        };
        let Some(Comando::Instalar(pedido)) = roteiro(&mut fluxo, &auto, &espaco_de_teste) else {
            panic!("o roteiro deve chegar a Instalar");
        };
        assert_eq!(pedido.pasta, PathBuf::from("D:\\Apps\\Arq"));
        assert_eq!(pedido.escopo, Escopo::SoParaMim);
        assert!(!pedido.atalho_area);
        assert!(pedido.associar);
        assert!(!pedido.todos_componentes);
    }

    #[test]
    fn roteiro_nao_instala_sem_espaco() {
        let mut dados = entrada(None, "1.2.0");
        dados.computador.espaco_livre = 1 << 20;
        let mut fluxo = Fluxo::novo(dados);
        assert!(roteiro(&mut fluxo, &automatico(Operacao::Instalar), &pouco_espaco).is_none());
        // Sem espaço, Começar fica desabilitado: a janela para nas boas-vindas.
        assert_eq!(fluxo.tela(), Tela::Boasvindas);
    }

    #[test]
    fn roteiro_desinstala_com_a_opcao_de_configuracoes() {
        let mut fluxo = Fluxo::novo(entrada(Some(instalado("1.0.0")), "1.2.0"));
        let auto = Automatico {
            apagar_config: true,
            ..automatico(Operacao::Desinstalar)
        };
        let Some(Comando::Desinstalar(pedido)) = roteiro(&mut fluxo, &auto, &espaco_de_teste)
        else {
            panic!("o roteiro deve chegar a Desinstalar");
        };
        assert!(pedido.apagar_config);
        assert_eq!(
            pedido.pasta,
            PathBuf::from("C:\\Program Files\\Axiordos\\Arq")
        );
    }

    #[test]
    fn roteiro_nao_atualiza_sem_versao_nova() {
        let mut fluxo = Fluxo::novo(entrada(Some(instalado("1.2.0")), "1.2.0"));
        assert!(
            roteiro(
                &mut fluxo,
                &automatico(Operacao::Atualizar),
                &espaco_de_teste
            )
            .is_none()
        );
        assert_eq!(fluxo.tela(), Tela::Manutencao);
    }

    #[test]
    fn atualizar_janela_mostra_a_tela_de_boas_vindas() {
        struct Plataforma(std::time::Instant);
        impl slint::platform::Platform for Plataforma {
            fn create_window_adapter(
                &self,
            ) -> Result<Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
                Ok(
                    slint::platform::software_renderer::MinimalSoftwareWindow::new(
                        slint::platform::software_renderer::RepaintBufferType::NewBuffer,
                    ),
                )
            }
            fn duration_since_start(&self) -> Duration {
                self.0.elapsed()
            }
        }
        use std::rc::Rc;
        slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
            .expect("plataforma de teste");
        let janela = JanelaInstalador::new().expect("janela de teste");
        let fluxo = Fluxo::novo(entrada(None, "1.2.0"));
        atualizar_janela(&fluxo, &janela);
        assert_eq!(janela.get_tela(), 0);
        assert_eq!(janela.get_passos().row_count(), 5);
        assert_eq!(janela.get_requisitos().row_count(), 3);
        let botoes = janela.get_botoes();
        assert_eq!(botoes.row_count(), 2);
        let comecar = botoes.row_data(1).expect("botão Começar");
        assert_eq!(comecar.texto.as_str(), "Começar");
        assert!(comecar.habilitado);
        let passos: Vec<PassoPainel> = fluxo.passos();
        assert_eq!(passos[0].situacao, Situacao::Agora);
    }
}
