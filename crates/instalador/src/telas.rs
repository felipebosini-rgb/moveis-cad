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

use instalador::empacotar::NOME_AVISO_RVT;
use instalador::fluxo::{self, Aba, Comando, Evento, Fluxo, Gesto, Operacao, Situacao, Tela};
use instalador::instalacao::Instalacao;
use instalador::local::{self, Ambiente, Escopo};
use instalador::pacote::{
    COMPONENTE_ACERVO, COMPONENTE_CYCLES, COMPONENTE_EXTRA, COMPONENTE_OBJETOS,
    COMPONENTE_OBRIGATORIO, NOME_INSTALADOR, NOME_PROGRAMA, Pacote,
};
use instalador::processo::{
    self, AberturaDoPrograma, CODIGO_CONCLUIDO_ABRIR_PROGRAMA, CODIGO_ERRO,
    CODIGO_FECHADO_SEM_CONCLUIR, ErroProcesso, FimDoFilho,
};
use instalador::registro_de_eventos;
use instalador::sistema::{self, Sistema};
use instalador::transacao::{self, Andamento, Contexto, Injecao, Relatorio};
use instalador::{Codigo, Erro};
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
    pub incluir_acervo: bool,
    /// Os objetos 3D entram (padrão: sim, salvo `--sem-objetos`).
    pub incluir_objetos: bool,
    /// O extra entra (só com `--com-extra`, ou com `--todos`).
    pub incluir_extra: bool,
    pub incluir_cycles: bool,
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
    /// Número da tela mostrada; muda a cada troca de tela. Os botões levam o número (I4).
    geracao: i32,
    /// Tela que a janela mostra agora, para saber quando a geração muda.
    tela_mostrada: Option<Tela>,
    /// Quando a tela atual foi mostrada: cliques logo depois da troca são ignorados (I4).
    trocada_em: std::time::Instant,
}

/// Cliques nos botões são ignorados por este tempo depois de uma troca de tela (I4).
const PRAZO_DO_CLIQUE: Duration = Duration::from_millis(300);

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
    let (fluxo, entrada) = fluxo_inicial(&inicio);
    janela.set_versao(versao_da(&entrada).into());
    janela.set_versao_nova(entrada.pacote.versao.clone().into());
    janela.set_animar(!processo::reduzir_movimento());
    janela.set_creditos(modelo(
        fluxo::creditos_para(&entrada)
            .into_iter()
            .map(|c| Credito {
                nome: c.nome.into(),
                uso: c.uso.into(),
                licenca: c.licenca.into(),
            })
            .collect(),
    ));
    ligar(&janela);
    // O X e o Alt+F4 passam por `fechar_pela_janela`: com operação em curso, nada fecha (I2 e I3).
    janela.window().on_close_requested(|| {
        fechar_pela_janela();
        slint::CloseRequestResponse::KeepWindowShown
    });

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
            geracao: 0,
            tela_mostrada: None,
            trocada_em: std::time::Instant::now(),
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

/// O fluxo da abertura: a instalação achada, o erro de abertura (se houver) e a ação pedida pela
/// linha de comando. Também usado por "Tentar de novo" na tela de erro da abertura.
fn fluxo_inicial(inicio: &Inicio) -> (Fluxo, fluxo::Entrada) {
    let (entrada, erro_inicial) = montar(inicio);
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
    (fluxo, entrada)
}

/// "Tentar de novo" numa falha da abertura: refaz a abertura inteira (pacote, recuperação e a
/// instalação achada) e troca o fluxo da janela.
fn recomecar() {
    let Some(inicio) = com_ponte(|p| p.inicio.clone()) else {
        return;
    };
    let (fluxo, entrada) = fluxo_inicial(&inicio);
    com_ponte(|p| {
        p.fluxo = fluxo;
        p.janela.set_versao(versao_da(&entrada).into());
        p.janela
            .set_versao_nova(entrada.pacote.versao.clone().into());
    });
    atualizar();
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
    com_ponte(|p| {
        let tela = p.fluxo.tela();
        if p.tela_mostrada != Some(tela) {
            p.tela_mostrada = Some(tela);
            p.geracao += 1;
            p.trocada_em = std::time::Instant::now();
        }
        atualizar_janela(&p.fluxo, &p.janela, p.geracao);
    });
}

/// Copia o estado do `Fluxo` para as propriedades da janela. Não mexe nas propriedades de
/// configuração (versão, créditos, animação), que são preenchidas uma vez na abertura.
pub fn atualizar_janela(fluxo: &Fluxo, janela: &JanelaInstalador, geracao: i32) {
    janela.set_tela(indice_da_tela(fluxo.tela()));
    janela.set_rodape(fluxo.rodape().into());
    // Os modelos só são trocados quando o conteúdo muda (I5): trocar recria as linhas da janela.
    let passos = fluxo
        .passos()
        .into_iter()
        .map(|p| Passo {
            numero: p.numero.into(),
            nome: p.nome.into(),
            feito: p.situacao == Situacao::Feita,
            atual: p.situacao == Situacao::Agora,
        })
        .collect();
    trocar_se_mudou(janela.get_passos(), passos, |m| janela.set_passos(m));

    // Boas-vindas.
    let requisitos = fluxo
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
        .collect();
    trocar_se_mudou(janela.get_requisitos(), requisitos, |m| {
        janela.set_requisitos(m);
    });
    // Barra de baixo: a lista inteira vem do `Fluxo`. Cada botão leva o código do gesto e a
    // geração da tela; `on_botao_clicado` só aceita o clique de um botão que ainda existe (I4).
    let botoes = fluxo
        .botoes()
        .into_iter()
        .map(|b| BotaoTela {
            gesto: codigo_do_gesto(b.gesto),
            geracao,
            texto: b.rotulo.into(),
            habilitado: b.habilitado,
            estilo: codigo_do_estilo(b.estilo),
        })
        .collect();
    trocar_se_mudou(janela.get_botoes(), botoes, |m| janela.set_botoes(m));

    // Licença.
    janela.set_aba_creditos(fluxo.aba() == Aba::Creditos);
    janela.set_aceite(fluxo.aceite());

    // Local.
    janela.set_para_todos(fluxo.escopo() == Escopo::TodosUsuarios);
    janela.set_pasta(fluxo.pasta().display().to_string().into());
    let opcoes = fluxo
        .opcoes()
        .into_iter()
        .map(|o| Opcao {
            nome: o.nome.into(),
            nota: o.nota.into(),
            ligado: o.ligado,
            habilitada: o.disponivel,
            ajuda: o.ajuda.into(),
        })
        .collect();
    trocar_se_mudou(janela.get_opcoes(), opcoes, |m| janela.set_opcoes(m));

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
        let (titulo, texto) = fluxo.texto_do_erro();
        janela.set_erro_titulo(titulo.into());
        janela.set_erro_texto(texto.into());
    }

    // Manutenção.
    janela.set_acao(id_da_acao(fluxo.acao()).into());
    let acoes = fluxo
        .acoes()
        .into_iter()
        .map(|a| Acao {
            id: id_da_acao(a.operacao).into(),
            nome: a.nome.into(),
            texto: a.texto.into(),
            selo: a.selo.unwrap_or_default().into(),
            icone: icone_da_acao(a.operacao).into(),
        })
        .collect();
    trocar_se_mudou(janela.get_acoes(), acoes, |m| janela.set_acoes(m));

    // Confirmar.
    let confirmacao = fluxo.confirmacao();
    janela.set_conf_titulo(confirmacao.titulo.into());
    janela.set_conf_texto(confirmacao.texto.into());
    janela.set_conf_nota(confirmacao.nota.into());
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
    let etapas = andamento
        .etapas
        .into_iter()
        .map(|e| Etapa {
            nome: e.nome.into(),
            feita: e.situacao == Situacao::Feita,
            agora: e.situacao == Situacao::Agora,
        })
        .collect();
    trocar_se_mudou(janela.get_etapas(), etapas, |m| janela.set_etapas(m));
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
    let administrador = cfg!(windows) && processo::sou_administrador();
    let do_exe = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let pasta_preferida = pasta_preferida(
        inicio.pasta.clone(),
        do_exe,
        inicio.elevado() || administrador,
    );
    let instalacao = achar_instalacao(
        sistema.as_ref(),
        pasta_preferida.as_deref(),
        inicio.elevado(),
    );
    // Sem diário, nada é gravado na pasta ao abrir (B1). Numa pasta de todos os usuários sem
    // administrador, a recuperação fica para a próxima operação, que sobe elevada e recupera antes
    // de tudo. Um administrador só recupera pasta dentro de Arquivos de Programas (B3).
    let mut erro = None;
    if let Some(i) = &instalacao {
        let dentro = local::dentro_de_arquivos_de_programas(&i.pasta, &ambiente);
        match recuperacao_na_abertura(
            instalador::diario::caminho_do_diario(&i.pasta).exists(),
            i.escopo,
            processo::sou_administrador(),
            inicio.elevado(),
            dentro,
        ) {
            RecuperacaoNaAbertura::Recuperar => {
                if let Err(e) = transacao::recuperar_se_preciso(&i.pasta) {
                    erro = Some(e);
                }
            }
            RecuperacaoNaAbertura::Recusar => {
                erro = Some(
                    Erro::new(
                        Codigo::Recuperacao,
                        "Esta pasta tem uma operação interrompida. Abra o instalador sem ser administrador para terminá-la.",
                    )
                    .em(&i.pasta),
                );
            }
            RecuperacaoNaAbertura::Nenhuma => {}
        }
    }
    let pacote = match abrir_pacote(inicio.pacote.as_deref()) {
        Ok(pacote) => pacote_info(&pacote),
        Err(e) => {
            erro = erro.or(Some(e));
            fluxo::PacoteInfo {
                versao: String::new(),
                componentes: Vec::new(),
                tamanho_instalador: 0,
                leitor_de_revit: false,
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

fn tamanho_do_executavel_atual() -> u64 {
    std::env::current_exe()
        .ok()
        .and_then(|p| std::fs::metadata(p).ok())
        .map_or(0, |m| m.len())
}

/// Resumo do pacote que a tela usa: a versão, o tamanho de cada componente e o tamanho do
/// próprio instalador (`manutencao.exe`).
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
                // Os modelos são os GLB do componente (um por objeto no pacote de biblioteca).
                modelos: u32::try_from(
                    c.arquivos
                        .iter()
                        .filter(|a| a.caminho.to_ascii_lowercase().ends_with(".glb"))
                        .count(),
                )
                .unwrap_or(u32::MAX),
            })
            .collect(),
        tamanho_instalador: tamanho_do_executavel_atual(),
        // O empacotador só aceita o aviso da rvt junto do programa que a leva.
        leitor_de_revit: pacote.componentes().iter().any(|c| {
            c.id == COMPONENTE_OBRIGATORIO && c.arquivos.iter().any(|a| a.caminho == NOME_AVISO_RVT)
        }),
    }
}

/// O que a abertura faz com uma pasta que tem (ou não) diário de operação interrompida (B1, B3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecuperacaoNaAbertura {
    /// Não há diário, ou a próxima operação elevada recupera. A pasta não é tocada.
    Nenhuma,
    /// Recupera agora (este processo tem o direito de mexer na pasta).
    Recuperar,
    /// Administrador fora de Arquivos de Programas: não recupera, manda abrir sem administrador.
    Recusar,
}

/// Decide a recuperação na abertura. Função pura (testada no Linux).
pub fn recuperacao_na_abertura(
    tem_diario: bool,
    escopo: Escopo,
    administrador: bool,
    ja_elevado: bool,
    dentro_de_arquivos_de_programas: bool,
) -> RecuperacaoNaAbertura {
    if !tem_diario || precisa_elevar(escopo, administrador, ja_elevado) {
        RecuperacaoNaAbertura::Nenhuma
    } else if administrador && !dentro_de_arquivos_de_programas {
        RecuperacaoNaAbertura::Recusar
    } else {
        RecuperacaoNaAbertura::Recuperar
    }
}

/// A pasta em que `montar` procura a instalação (R2). Processo elevado ou administrador: só a que o
/// `main` conferiu (`conferida`), sem a pasta do exe, que não foi conferida. Os outros: a conferida
/// (a de `--pasta`) e, sem ela, a do exe (onde fica o `instalacao.json`). Função pura.
fn pasta_preferida(
    conferida: Option<PathBuf>,
    do_exe: Option<PathBuf>,
    elevado_ou_administrador: bool,
) -> Option<PathBuf> {
    if elevado_ou_administrador {
        conferida
    } else {
        conferida.or(do_exe)
    }
}

/// A instalação existente: a pasta preferida (se tiver `instalacao.json`), depois a entrada do
/// Windows em todos os usuários e, fora do processo elevado, a do usuário atual. O filho elevado
/// não usa a entrada do HKCU (B3): ela é do usuário que o UAC pode não ser.
fn achar_instalacao(
    sistema: &dyn Sistema,
    pasta_preferida: Option<&Path>,
    elevado: bool,
) -> Option<fluxo::InstalacaoAtual> {
    if let Some(pasta) = pasta_preferida
        && let Some(i) = Instalacao::ler(pasta).ok().flatten()
    {
        return Some(fluxo::InstalacaoAtual {
            versao: i.versao,
            pasta: pasta.to_path_buf(),
            escopo: i.escopo,
            componentes: i.componentes,
        });
    }
    for escopo in [Escopo::TodosUsuarios, Escopo::SoParaMim] {
        if elevado && escopo == Escopo::SoParaMim {
            continue;
        }
        if let Ok(Some(registro)) = sistema.registro_ler(escopo) {
            return Some(fluxo::InstalacaoAtual {
                versao: registro.versao,
                pasta: PathBuf::from(registro.pasta),
                escopo,
                componentes: Vec::new(),
            });
        }
    }
    None
}

fn abrir_pacote(arquivo: Option<&Path>) -> Result<Pacote, Erro> {
    match arquivo {
        Some(caminho) => Pacote::abrir_arquivo(caminho),
        None => Pacote::abrir_embutido(),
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
    // Desinstalar pela linha de relançamento começa na Confirmação, que `abrir_na_acao` já levou
    // a ela; o pai já confirmou, então a operação segue daí (I1).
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
                (
                    fluxo::Opcao::Acervo,
                    auto.todos_componentes || auto.incluir_acervo,
                ),
                // Os novos já trazem o `--todos` no próprio campo (`--todos --sem-objetos` tira os objetos).
                (fluxo::Opcao::Objetos, auto.incluir_objetos),
                (fluxo::Opcao::Extra, auto.incluir_extra),
                (
                    fluxo::Opcao::Cycles,
                    auto.todos_componentes || auto.incluir_cycles,
                ),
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
            let na_confirmacao = fluxo.tela() == Tela::Confirmar && fluxo.acao() == auto.operacao;
            if fluxo.tela() != Tela::Manutencao && !na_confirmacao {
                return None;
            }
            if !fluxo.acoes().iter().any(|a| a.operacao == auto.operacao) {
                return None;
            }
            if !na_confirmacao {
                fluxo.acionar(Gesto::EscolherAcao(auto.operacao));
                fluxo.acionar(Gesto::Continuar);
            }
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
            } else {
                if p.componentes_opcionais
                    .iter()
                    .any(|c| c == COMPONENTE_ACERVO)
                {
                    extras.push("--com-acervo".into());
                } else {
                    extras.push("--sem-acervo".into());
                }
                if p.componentes_opcionais
                    .iter()
                    .any(|c| c == COMPONENTE_OBJETOS)
                {
                    extras.push("--com-objetos".into());
                } else {
                    extras.push("--sem-objetos".into());
                }
                if p.componentes_opcionais
                    .iter()
                    .any(|c| c == COMPONENTE_EXTRA)
                {
                    extras.push("--com-extra".into());
                } else {
                    extras.push("--sem-extra".into());
                }
                if p.componentes_opcionais
                    .iter()
                    .any(|c| c == COMPONENTE_CYCLES)
                {
                    extras.push("--com-cycles".into());
                }
            }
            if p.atalho_area {
                extras.push("--atalho-area".into());
            }
            if !p.associar {
                extras.push("--sem-axarq".into());
            }
        }
        Comando::Atualizar(p) => {
            if p.todos_componentes {
                extras.push("--todos".into());
            }
            if p.adicionar_componentes
                .iter()
                .any(|c| c == COMPONENTE_ACERVO)
            {
                extras.push("--com-acervo".into());
            }
            if p.remover_componentes.iter().any(|c| c == COMPONENTE_ACERVO) {
                extras.push("--sem-acervo".into());
            }
            if p.adicionar_componentes
                .iter()
                .any(|c| c == COMPONENTE_OBJETOS)
            {
                extras.push("--com-objetos".into());
            }
            if p.remover_componentes
                .iter()
                .any(|c| c == COMPONENTE_OBJETOS)
            {
                extras.push("--sem-objetos".into());
            }
            if p.adicionar_componentes
                .iter()
                .any(|c| c == COMPONENTE_EXTRA)
            {
                extras.push("--com-extra".into());
            }
            if p.remover_componentes.iter().any(|c| c == COMPONENTE_EXTRA) {
                extras.push("--sem-extra".into());
            }
            if p.adicionar_componentes
                .iter()
                .any(|c| c == COMPONENTE_CYCLES)
            {
                extras.push("--com-cycles".into());
            }
        }
        Comando::Desinstalar(p) if p.apagar_config => extras.push("--apagar-config".into()),
        _ => {}
    }
    extras
}

/// Os argumentos do relançamento elevado de uma operação: `--elevado --acao <op> --pasta <p>`
/// e as opções que a operação usa. O filho elevado não leva `--pacote`: usa o pacote que vem
/// dentro do próprio executável (N5), e o `main` recusa `--pacote` num processo elevado.
pub fn argumentos_de_relancamento(comando: &Comando) -> Option<Vec<String>> {
    let acao = match comando {
        Comando::Instalar(_) => "instalar",
        Comando::Atualizar(_) => "atualizar",
        Comando::Reparar(_) => "reparar",
        Comando::Desinstalar(_) => "desinstalar",
        _ => return None,
    };
    let pasta = comando.pasta()?;
    let extras = opcoes_do_comando(comando);
    Some(processo::argumentos_do_relancamento(
        acao, pasta, true, false, &extras,
    ))
}

/// Precisa de administrador quando a instalação é de todos os usuários e este processo não é
/// administrador. O filho elevado não eleva de novo.
pub fn precisa_elevar(escopo: Escopo, administrador: bool, ja_elevado: bool) -> bool {
    escopo == Escopo::TodosUsuarios && !administrador && !ja_elevado
}

/// Tira `--apagar-config` das opções. O processo elevado nunca apaga a configuração do usuário
/// que pediu (I8): quem apaga é o pai, sem elevação, depois que o filho termina bem.
pub fn sem_apagar_config(extras: Vec<String>) -> Vec<String> {
    extras
        .into_iter()
        .filter(|a| a != "--apagar-config")
        .collect()
}

/// Um clique num botão vale só se a tela que o mostrou ainda é a atual (mesma geração) e se já
/// passou o prazo depois da troca de tela (I4). Função pura.
pub fn clique_aceito(geracao_do_botao: i32, geracao_atual: i32, desde_a_troca: Duration) -> bool {
    geracao_do_botao == geracao_atual && desde_a_troca >= PRAZO_DO_CLIQUE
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
        Comando::Fechar { abrir_programa } => sair(abrir_programa, codigo_do_fluxo()),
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
    // Apagar a configuração é decisão de quem pediu: o pai (sem elevação) a apaga depois que o
    // filho elevado termina bem. O filho elevado nunca apaga a configuração (I8).
    let apagar_config = matches!(&comando, Comando::Desinstalar(p) if p.apagar_config);
    let administrador = processo::sou_administrador();
    let elevado = inicio.elevado() || administrador;
    // B3 no ponto de uso: o processo elevado (ou administrador) só opera em pasta de Arquivos de
    // Programas, a mesma pasta que a operação vai usar (N1 e R2).
    if exige_pasta_de_programas(&comando, escopo, elevado)
        && let Some(pasta) = comando.pasta()
        && let Err(erro) =
            local::conferir_pasta_do_escopo(pasta, Escopo::TodosUsuarios, &Ambiente::do_sistema())
    {
        falha(erro);
        return;
    }
    // Uma desinstalação elevada que morreu no meio deixa o `manutencao.exe` fora da pasta, ou uma
    // pasta `.desinstalador-` órfã. Antes de mexer numa instalação que já existe, recupera o diário
    // (`recuperar_se_preciso`) e, se isso deu certo, o desinstalador (R1); os avisos vão para o
    // registro de eventos, sem erro na tela. Instalar não tem o que recuperar.
    if elevado
        && !matches!(&comando, Comando::Instalar(_))
        && let Some(pasta) = comando.pasta()
    {
        let mut avisos = Vec::new();
        match transacao::recuperar_se_preciso(pasta) {
            Ok(recuperado) => {
                if recuperado {
                    avisos.push(format!(
                        "Diário de uma operação anterior recuperado em {}.",
                        pasta.display()
                    ));
                }
                avisos.extend(processo::recuperar_desinstalador_esquecido(
                    pasta,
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
    if let Comando::Desinstalar(pedido) = &comando
        && !inicio.copia()
        && e_copia_necessaria(&exe, &pedido.pasta)
    {
        if escopo == Escopo::TodosUsuarios && elevado {
            // O executável está dentro da pasta da instalação: sai de lá antes de desinstalar, para
            // nenhum processo com imagem dentro dela ficar vivo quando os arquivos saem (N4).
            match processo::mover_para_privada(&pedido.pasta) {
                Ok(()) => iniciar_thread(comando, inicio.pacote),
                Err(e) => falha(Erro::new(Codigo::Windows, e.to_string())),
            }
            return;
        }
        // Sem elevação (só para mim, ou todos os usuários antes do UAC): a cópia temporária sai de
        // %TEMP%, pede a elevação e espera. Este processo sai já, sem segurar a pasta (N4). A
        // configuração é apagada por quem pediu, em quem espera a cópia.
        let extras = opcoes_do_comando(&comando);
        match processo::iniciar_copia_temporaria(&pedido.pasta, "desinstalar", &extras) {
            Ok(()) => sair(None, 0),
            Err(e) => falha(Erro::new(Codigo::Windows, e.to_string())),
        }
        return;
    }
    if precisa_elevar(escopo, administrador, inicio.elevado())
        && let Some(args) = argumentos_de_relancamento(&comando)
    {
        let args = sem_apagar_config(args);
        match exe_do_relancamento(comando.pasta(), inicio.copia(), &Ambiente::do_sistema()) {
            Ok(exe) => elevar(
                exe,
                args,
                comando.pasta().map(Path::to_path_buf),
                apagar_config,
            ),
            Err(erro) => falha(erro),
        }
        return;
    }
    iniciar_thread(comando, inicio.pacote);
}

/// Quando o processo elevado (ou administrador) confere a pasta no ponto de uso (R2). Em instalação
/// existente (reparar, atualizar, desinstalar), sempre, sem olhar o escopo: ele vem do
/// `instalacao.json`, que quem não é administrador pode ter escrito. Instalar só confere quando o
/// escopo é de todos os usuários. Função pura.
fn exige_pasta_de_programas(comando: &Comando, escopo: Escopo, elevado: bool) -> bool {
    elevado && (escopo == Escopo::TodosUsuarios || !matches!(comando, Comando::Instalar(_)))
}

/// O executável que um relançamento elevado sobe. Fora da cópia temporária, é o próprio. A cópia
/// (que está em %TEMP%) não sobe: sobe o `manutencao.exe` da pasta da instalação, e só se essa
/// pasta for de Arquivos de Programas, para não elevar código que o usuário pode trocar (B2).
fn exe_do_relancamento(
    pasta: Option<&Path>,
    copia: bool,
    ambiente: &Ambiente,
) -> Result<PathBuf, Erro> {
    if !copia {
        return std::env::current_exe()
            .map_err(|e| Erro::new(Codigo::Arquivo, format!("não sei onde estou: {e}")));
    }
    let pasta = pasta.ok_or_else(|| Erro::new(Codigo::Uso, "Falta a pasta da instalação."))?;
    local::conferir_pasta_do_escopo(pasta, Escopo::TodosUsuarios, ambiente)?;
    Ok(pasta.join(NOME_INSTALADOR))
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
    let evento = match evento {
        Evento::Falhou(erro) => Evento::Falhou(devolver_se_movida(erro)),
        Evento::Concluido(relatorio) => {
            processo::registrar_desinstalacao_concluida();
            Evento::Concluido(relatorio)
        }
        outro => outro,
    };
    com_ponte(|p| p.fluxo.evento(evento));
    atualizar();
}

/// Se a desinstalação tirou o `manutencao.exe` da pasta da instalação, ele volta antes de o erro
/// aparecer (R1). Se a devolução também falhar, o erro diz isso, porque a instalação fica sem o
/// desinstalador.
fn devolver_se_movida(erro: Erro) -> Erro {
    match processo::devolver_copia_movida() {
        Ok(()) => erro,
        Err(falha) => Erro {
            mensagem: format!(
                "{} Também não consegui devolver o desinstalador para a pasta da instalação: {falha}",
                erro.mensagem
            ),
            ..erro
        },
    }
}

/// Mostra um erro que não veio de uma operação (por exemplo, a cópia temporária não saiu).
fn falha(erro: Erro) {
    receber(Evento::Falhou(erro));
}

/// Esconde a janela e espera o filho elevado, que sobe `exe`. O resultado volta por
/// [`fim_elevacao`]. `apagar_config` é a escolha de quem pediu a desinstalação: este processo a
/// aplica no fim.
fn elevar(exe: PathBuf, args: Vec<String>, pasta: Option<PathBuf>, apagar_config: bool) {
    com_ponte(|p| {
        let _ = p.janela.hide();
    });
    std::thread::spawn(move || {
        let resultado = processo::relancar_elevado(&exe, &args);
        let _ =
            slint::invoke_from_event_loop(move || fim_elevacao(resultado, pasta, apagar_config));
    });
}

/// O filho elevado terminou. Com `ConcluidoAbrirPrograma`, quem abre o programa é este processo
/// (sem elevação). Se o usuário recusou o aviso do Windows, a janela volta com o erro.
fn fim_elevacao(
    resultado: Result<FimDoFilho, ErroProcesso>,
    pasta: Option<PathBuf>,
    apagar_config: bool,
) {
    com_ponte(|p| {
        let _ = p.janela.show();
    });
    if apaga_configuracao_depois(&resultado, apagar_config) {
        apagar_configuracao_do_usuario();
    }
    match resultado {
        Ok(FimDoFilho::Concluido) => sair(None, 0),
        Ok(FimDoFilho::ConcluidoAbrirPrograma) => sair(pasta, 0),
        Ok(FimDoFilho::FechadoSemConcluir) => sair(None, CODIGO_FECHADO_SEM_CONCLUIR as u8),
        Ok(FimDoFilho::Falhou(_)) => sair(None, CODIGO_ERRO as u8),
        Err(e) => falha(Erro::new(Codigo::Windows, e.to_string())),
    }
}

/// N2: a configuração só é apagada quando quem pediu a desinstalação (`apagar_config`) recebe do
/// filho elevado o código de sucesso. Fechar sem concluir, erro, cancelamento e janela fechada
/// não apagam nada.
fn apaga_configuracao_depois(
    resultado: &Result<FimDoFilho, ErroProcesso>,
    apagar_config: bool,
) -> bool {
    apagar_config && matches!(resultado, Ok(FimDoFilho::Concluido))
}

/// Apaga a configuração de quem pediu a desinstalação (`%APPDATA%\AxiordosArq`), menos os
/// projetos `.axarq`. Roda no processo **sem** elevação, para apagar a pasta do usuário certo
/// (I8). É melhor esforço: o que não sair, fica.
fn apagar_configuracao_do_usuario() {
    let ambiente = Ambiente::do_sistema();
    if let Some(pasta) = local::pasta_de_configuracao(&ambiente) {
        apagar_configuracao(&pasta);
        let _ = std::fs::remove_dir(&pasta);
    }
}

fn apagar_configuracao(dir: &Path) {
    let Ok(entradas) = std::fs::read_dir(dir) else {
        return;
    };
    for entrada in entradas.flatten() {
        let caminho = entrada.path();
        let Ok(meta) = std::fs::symlink_metadata(&caminho) else {
            continue;
        };
        if meta.is_dir() {
            apagar_configuracao(&caminho);
            let _ = std::fs::remove_dir(&caminho);
        } else if meta.is_file()
            && !caminho
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("axarq"))
        {
            let _ = std::fs::remove_file(&caminho);
        }
    }
}

/// Fecha a janela. Com `abrir`, o programa instalado abre (sem elevação); no filho elevado,
/// só se sinaliza com o código de saída, e o pai é quem abre.
fn sair(abrir: Option<PathBuf>, codigo: u8) {
    com_ponte(|p| {
        let elevado = p.inicio.elevado();
        let mut codigo_final = codigo;
        if let Some(pasta) = abrir {
            // I6: o programa nunca abre como administrador. Elevado, o pai é quem abre.
            match processo::decidir_abertura(processo::sou_administrador(), elevado) {
                AberturaDoPrograma::AbrirAqui => {
                    let _ = processo::abrir_programa(&pasta.join(NOME_PROGRAMA));
                }
                AberturaDoPrograma::DevolverAoPai => {
                    codigo_final = CODIGO_CONCLUIDO_ABRIR_PROGRAMA as u8;
                }
                AberturaDoPrograma::NaoAbrir => {}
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
    if gesto == Gesto::TentarDeNovo && com_ponte(|p| p.fluxo.falha_na_abertura()) == Some(true) {
        recomecar();
        return;
    }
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
    let Some(em_curso) = com_ponte(|p| p.fluxo.em_curso()) else {
        return;
    };
    if em_curso {
        return;
    }
    sair(None, codigo_do_fluxo());
}

/// Código de saída que o `Fluxo` dá ao fechar (N2): 0 só depois de uma operação concluída.
fn codigo_do_fluxo() -> u8 {
    com_ponte(|p| p.fluxo.codigo_de_saida())
        .and_then(|c| u8::try_from(c).ok())
        .unwrap_or(CODIGO_ERRO as u8)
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
    // O clique vale só se o botão ainda existe na tela de quem o mostrou (mesma geração), está
    // habilitado e não veio logo depois da troca de tela (I4).
    janela.on_botao_clicado(|codigo, geracao| {
        let escolhido = com_ponte(|p| {
            if !clique_aceito(geracao, p.geracao, p.trocada_em.elapsed()) {
                return None;
            }
            p.fluxo
                .botoes()
                .into_iter()
                .find(|b| b.habilitado && codigo_do_gesto(b.gesto) == codigo)
                .map(|b| b.gesto)
        })
        .flatten();
        if let Some(g) = escolhido {
            gesto(g);
        }
    });
    // Esc: Cancelar ou Fechar, o que a tela tiver habilitado.
    janela.on_esc_pressionado(|| {
        let escolhido = com_ponte(|p| {
            p.fluxo
                .botoes()
                .into_iter()
                .find(|b| b.habilitado && matches!(b.gesto, Gesto::Cancelar | Gesto::Fechar))
                .map(|b| b.gesto)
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

/// Chama `trocar` com um modelo novo só quando o conteúdo atual da janela é outro (I5).
fn trocar_se_mudou<T: Clone + PartialEq + 'static>(
    atual: ModelRc<T>,
    novos: Vec<T>,
    trocar: impl FnOnce(ModelRc<T>),
) {
    let igual = atual.row_count() == novos.len()
        && novos
            .iter()
            .enumerate()
            .all(|(i, novo)| atual.row_data(i).as_ref() == Some(novo));
    if !igual {
        trocar(modelo(novos));
    }
}

/// Código estável de cada gesto de botão: vai para a janela e volta no clique (I4). `0` para
/// quem não é gesto de botão.
fn codigo_do_gesto(gesto: Gesto) -> i32 {
    match gesto {
        Gesto::Comecar => 1,
        Gesto::Avancar => 2,
        Gesto::Voltar => 3,
        Gesto::Cancelar => 4,
        Gesto::Instalar => 5,
        Gesto::Concluir => 6,
        Gesto::Continuar => 7,
        Gesto::Confirmar => 8,
        Gesto::Fechar => 9,
        Gesto::CopiarDetalhes => 10,
        Gesto::OutraPasta => 11,
        Gesto::TentarDeNovo => 12,
        _ => 0,
    }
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
        2 => Some(fluxo::Opcao::Acervo),
        3 => Some(fluxo::Opcao::Objetos),
        4 => Some(fluxo::Opcao::Extra),
        5 => Some(fluxo::Opcao::Cycles),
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
    use instalador::transacao::{PedidoDesinstalar, PedidoInstalar, PedidoReparar};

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
                    modelos: 0,
                },
                ComponentePacote {
                    id: "cycles".into(),
                    tamanho: 400 << 20,
                    modelos: 0,
                },
            ],
            tamanho_instalador: 0,
            leitor_de_revit: false,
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
            incluir_acervo: true,
            incluir_objetos: true,
            incluir_extra: false,
            incluir_cycles: false,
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
            componentes: Vec::new(),
        }
    }

    #[test]
    fn administrador_so_procura_a_pasta_que_o_main_conferiu() {
        // R2: quem é administrador não procura instalação na pasta do exe (não conferida).
        let do_exe = Some(PathBuf::from("C:\\Users\\comum\\Downloads"));
        let conferida = Some(PathBuf::from("C:\\Program Files\\Axiordos\\Arq"));
        assert_eq!(pasta_preferida(None, do_exe.clone(), true), None);
        assert_eq!(
            pasta_preferida(conferida.clone(), do_exe.clone(), true),
            conferida
        );
        // Os demais seguem como antes: a conferida e, sem ela, a do exe.
        assert_eq!(pasta_preferida(None, do_exe.clone(), false), do_exe);
        assert_eq!(pasta_preferida(conferida.clone(), do_exe, false), conferida);
    }

    #[test]
    fn administrador_confere_toda_operacao_sobre_instalacao_existente() {
        // R2: o escopo gravado no `instalacao.json` não decide. Instalar confere só para todos.
        let pasta = PathBuf::from("C:\\Users\\comum\\Arq");
        let reparar = Comando::Reparar(PedidoReparar {
            pasta: pasta.clone(),
        });
        let desinstalar = Comando::Desinstalar(PedidoDesinstalar {
            pasta: pasta.clone(),
            apagar_config: false,
        });
        let instalar = Comando::Instalar(PedidoInstalar {
            pasta,
            escopo: Escopo::SoParaMim,
            todos_componentes: false,
            componentes_opcionais: Vec::new(),
            atalho_area: false,
            associar: true,
        });
        assert!(exige_pasta_de_programas(&reparar, Escopo::SoParaMim, true));
        assert!(exige_pasta_de_programas(
            &desinstalar,
            Escopo::SoParaMim,
            true
        ));
        assert!(!exige_pasta_de_programas(
            &instalar,
            Escopo::SoParaMim,
            true
        ));
        assert!(exige_pasta_de_programas(
            &instalar,
            Escopo::TodosUsuarios,
            true
        ));
        // Sem elevação e sem administrador, nada a conferir.
        assert!(!exige_pasta_de_programas(
            &reparar,
            Escopo::SoParaMim,
            false
        ));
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
    fn recuperacao_na_abertura_so_mexe_com_diario_e_com_direito() {
        use RecuperacaoNaAbertura::*;
        // Sem diário, nunca: a pasta nem é tocada (B1).
        assert_eq!(
            recuperacao_na_abertura(false, Escopo::TodosUsuarios, false, false, true),
            Nenhuma
        );
        // Todos os usuários sem administrador: a operação elevada recupera.
        assert_eq!(
            recuperacao_na_abertura(true, Escopo::TodosUsuarios, false, false, true),
            Nenhuma
        );
        // Só para mim: o próprio usuário recupera.
        assert_eq!(
            recuperacao_na_abertura(true, Escopo::SoParaMim, false, false, false),
            Recuperar
        );
        // Administrador dentro de Arquivos de Programas recupera; fora, recusa (B3).
        assert_eq!(
            recuperacao_na_abertura(true, Escopo::TodosUsuarios, true, true, true),
            Recuperar
        );
        assert_eq!(
            recuperacao_na_abertura(true, Escopo::SoParaMim, true, false, false),
            Recusar
        );
    }

    #[test]
    fn clique_so_vale_na_geracao_atual_e_depois_do_prazo() {
        let prazo = PRAZO_DO_CLIQUE;
        // Duplo clique logo depois da troca: o segundo não vale (I4).
        assert!(!clique_aceito(2, 2, Duration::from_millis(10)));
        assert!(!clique_aceito(2, 2, prazo - Duration::from_millis(1)));
        assert!(clique_aceito(2, 2, prazo));
        // Botão de outra tela (geração antiga) nunca vale.
        assert!(!clique_aceito(1, 2, prazo * 10));
    }

    /// N2: só o `Concluido` de uma desinstalação com `apagar_config` apaga a configuração.
    #[test]
    fn so_sucesso_da_desinstalacao_apaga_a_configuracao() {
        assert!(apaga_configuracao_depois(&Ok(FimDoFilho::Concluido), true));
        assert!(!apaga_configuracao_depois(
            &Ok(FimDoFilho::Concluido),
            false
        ));
        assert!(!apaga_configuracao_depois(
            &Ok(FimDoFilho::FechadoSemConcluir),
            true
        ));
        assert!(!apaga_configuracao_depois(&Ok(FimDoFilho::Falhou(1)), true));
        assert!(!apaga_configuracao_depois(
            &Ok(FimDoFilho::ConcluidoAbrirPrograma),
            true
        ));
        assert!(!apaga_configuracao_depois(
            &Err(ErroProcesso::UacRecusado),
            true
        ));
    }

    #[test]
    fn apagar_config_nunca_vai_para_a_copia_elevada() {
        let extras = vec!["--todos".to_string(), "--apagar-config".to_string()];
        assert_eq!(sem_apagar_config(extras), vec!["--todos".to_string()]);
    }

    #[test]
    fn trocar_so_quando_o_conteudo_muda() {
        // I5: o modelo só é trocado quando a lista é outra; igual, a janela fica como está.
        let atual = ModelRc::new(VecModel::from(vec![1, 2, 3]));
        let mut trocou = false;
        trocar_se_mudou(atual.clone(), vec![1, 2, 3], |_| trocou = true);
        assert!(!trocou);
        trocar_se_mudou(atual, vec![1, 2, 4], |_| trocou = true);
        assert!(trocou);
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
            componentes_opcionais: Vec::new(),
            atalho_area: false,
            associar: false,
        };
        let args = argumentos_de_relancamento(&Comando::Instalar(pedido))
            .expect("instalar tem argumentos");
        for esperado in [
            "--elevado",
            "--acao",
            "instalar",
            "--pasta",
            "--todos-usuarios",
            "--todos",
            "--sem-axarq",
        ] {
            assert!(
                args.iter().any(|a| a == esperado),
                "falta {esperado}: {args:?}"
            );
        }
        // N5: o filho elevado nunca leva `--pacote` (usa o pacote embutido).
        assert!(!args.iter().any(|a| a == "--pacote"), "{args:?}");
        assert!(!args.iter().any(|a| a == "--copia-temporaria"), "{args:?}");
        assert!(!args.iter().any(|a| a == "--atalho-area"));
        assert!(!args.iter().any(|a| a == "--copia-temporaria"));
    }

    #[test]
    fn copia_temporaria_eleva_o_manutencao_da_instalacao_so_em_arquivos_de_programas() {
        let amb = Ambiente::de(&[("ProgramFiles", "C:\\Program Files")]);
        let pasta = Path::new("C:\\Program Files\\Axiordos\\Arq");
        let exe = exe_do_relancamento(Some(pasta), true, &amb).expect("PF");
        assert_eq!(exe, pasta.join(NOME_INSTALADOR));
        // A pasta do usuário não é elevada, nem a cópia que está em %TEMP%.
        let usuario = Path::new("C:\\Users\\ana\\Arq");
        assert!(exe_do_relancamento(Some(usuario), true, &amb).is_err());
        assert!(exe_do_relancamento(None, true, &amb).is_err());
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
    fn relancamento_e_roteiro_respeitam_acervo_padrao_e_sem_acervo() {
        let mut dados = entrada(None, "1.2.0");
        dados.pacote.componentes.push(ComponentePacote {
            id: COMPONENTE_ACERVO.into(),
            tamanho: 500 << 20,
            modelos: 0,
        });

        // Padrão do modo automático: inclui acervo quando presente no pacote.
        let mut fluxo_com = Fluxo::novo(dados.clone());
        let auto_padrao = Automatico {
            pasta: Some(PathBuf::from("D:\\Apps\\Arq")),
            ..automatico(Operacao::Instalar)
        };
        let Some(Comando::Instalar(pedido_com)) =
            roteiro(&mut fluxo_com, &auto_padrao, &espaco_de_teste)
        else {
            panic!("o roteiro deve chegar a Instalar");
        };
        assert!(pedido_com.inclui_componente(COMPONENTE_ACERVO));
        assert!(!pedido_com.inclui_componente(COMPONENTE_CYCLES));
        let args_com = opcoes_do_comando(&Comando::Instalar(pedido_com));
        assert!(args_com.iter().any(|a| a == "--com-acervo"), "{args_com:?}");
        assert!(
            !args_com.iter().any(|a| a == "--sem-acervo"),
            "{args_com:?}"
        );

        // Com incluir_acervo = false (--sem-acervo): desmarca o acervo e emite --sem-acervo.
        let mut fluxo_sem = Fluxo::novo(dados);
        let auto_sem = Automatico {
            pasta: Some(PathBuf::from("D:\\Apps\\Arq")),
            incluir_acervo: false,
            ..automatico(Operacao::Instalar)
        };
        let Some(Comando::Instalar(pedido_sem)) =
            roteiro(&mut fluxo_sem, &auto_sem, &espaco_de_teste)
        else {
            panic!("o roteiro deve chegar a Instalar");
        };
        assert!(!pedido_sem.inclui_componente(COMPONENTE_ACERVO));
        let args_sem = opcoes_do_comando(&Comando::Instalar(pedido_sem));
        assert!(args_sem.iter().any(|a| a == "--sem-acervo"), "{args_sem:?}");
        assert!(
            !args_sem.iter().any(|a| a == "--com-acervo"),
            "{args_sem:?}"
        );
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
        atualizar_janela(&fluxo, &janela, 1);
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

    #[test]
    fn opcoes_do_comando_levam_objetos_e_extra_como_a_tela_escolheu() {
        let pedido = PedidoInstalar {
            pasta: PathBuf::from("C:\\Arq"),
            escopo: Escopo::SoParaMim,
            todos_componentes: false,
            componentes_opcionais: vec![COMPONENTE_OBJETOS.to_string()],
            atalho_area: false,
            associar: true,
        };
        let args = opcoes_do_comando(&Comando::Instalar(pedido));
        assert!(args.contains(&"--com-objetos".to_string()), "{args:?}");
        assert!(args.contains(&"--sem-extra".to_string()), "{args:?}");
        assert!(!args.contains(&"--com-extra".to_string()), "{args:?}");
    }

    #[test]
    fn opcoes_do_comando_atualizar_leva_com_cycles_so_quando_o_pedido_o_tem() {
        let com = instalador::transacao::PedidoAtualizar {
            pasta: PathBuf::from("C:\\Arq"),
            todos_componentes: false,
            adicionar_componentes: vec![COMPONENTE_CYCLES.to_string()],
            remover_componentes: Vec::new(),
        };
        let args = opcoes_do_comando(&Comando::Atualizar(com));
        assert!(args.contains(&"--com-cycles".to_string()), "{args:?}");

        let sem = instalador::transacao::PedidoAtualizar {
            pasta: PathBuf::from("C:\\Arq"),
            todos_componentes: false,
            adicionar_componentes: Vec::new(),
            remover_componentes: Vec::new(),
        };
        let args = opcoes_do_comando(&Comando::Atualizar(sem));
        assert!(!args.contains(&"--com-cycles".to_string()), "{args:?}");
    }
}
