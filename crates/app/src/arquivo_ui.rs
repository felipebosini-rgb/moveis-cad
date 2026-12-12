//! A ligação do arquivo `.axarq` com a janela: menu Arquivo, atalhos, diálogos (salvar
//! alterações, projeto travado, recuperação, erros ao salvar) e o tique que entrega o trabalho
//! ao arquivo. A lógica de abrir e salvar mora em [`crate::projeto_aberto`] (testada); aqui só
//! se decide o que perguntar e se espelha o estado na tela.
//!
//! Nada aqui bloqueia o laço do Slint por causa da thread de trabalho: os diálogos de arquivo
//! são assíncronos (`rfd`) e a entrega ao arquivo usa `try_lock`. Abrir, salvar e fechar rodam
//! na thread da interface porque foi a pessoa que pediu.

use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use arquivo::{EXTENSAO, RecuperacaoPendente, Vida};
use slint::{ModelRc, SharedString, VecModel};

use crate::abertura_fundo::{self, AberturaEmCurso, AoAbrir, Desfecho, Tarefa};
use crate::projeto_aberto::{
    ErroAoSalvar, Evento, FalhaRecuperacao, ProjetoAberto, data_da_recuperacao, pode_assumir,
    quantos, recuperacoes_sem_arquivo_esperando, texto_da_data, texto_de_quem, texto_do_aviso,
    texto_do_dono, texto_ha,
};
use crate::{Estado, Janela, redesenhar};

/// De quanto em quanto tempo o tique roda.
pub const TIQUE: Duration = Duration::from_millis(250);

/// O que fazer depois que a pessoa decidiu o destino das alterações não salvas.
#[derive(Debug)]
pub enum Depois {
    Novo,
    Abrir(PathBuf),
    Fechar,
    Sair,
}

/// O que um botão do diálogo faz.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Acao {
    Salvar,
    NaoSalvar,
    Cancelar,
    AbrirSoLeitura,
    Assumir,
    ConfirmarAssumir,
    Recuperar,
    Descartar,
    SalvarComo,
    Entendi,
}

/// O que o diálogo aberto guarda para quando a pessoa escolher.
pub enum Tipo {
    SalvarAlteracoes {
        depois: Depois,
    },
    Travado {
        caminho: PathBuf,
        alheia: Box<arquivo::TravaAlheia>,
        descartar: bool,
    },
    ConfirmarAssumir {
        caminho: PathBuf,
        alheia: Box<arquivo::TravaAlheia>,
        descartar: bool,
    },
    Recuperar {
        pendente: Box<RecuperacaoPendente>,
        descartar: bool,
        /// Recuperação de projeto que nunca foi gravado, achada ao iniciar o programa.
        ao_iniciar: bool,
    },
    /// Não gravou: a pessoa decide gravar em outro lugar.
    ErroAoSalvar {
        depois: Option<Depois>,
    },
    Mensagem,
}

/// Um diálogo na tela.
pub struct DialogoAtivo {
    pub titulo: String,
    pub texto: String,
    pub detalhe: String,
    pub botoes: Vec<(&'static str, Acao)>,
    pub principal: usize,
    pub altura: f32,
    pub tipo: Tipo,
}

/// O que as funções precisam para agir fora de um evento da tela (depois de um diálogo de
/// arquivo, por exemplo).
#[derive(Clone)]
pub struct Ctx {
    pub estado: Rc<RefCell<Estado>>,
    pub app: slint::Weak<Janela>,
    /// Um diálogo de arquivo do sistema está aberto (só um por vez).
    pub ocupado: Rc<Cell<bool>>,
}

impl Ctx {
    /// Lê o estado, sem a janela.
    pub fn com_estado<R>(&self, f: impl FnOnce(&Estado) -> R) -> Option<R> {
        self.estado.try_borrow().ok().map(|e| f(&e))
    }

    /// Roda `f` com a janela e o estado (se nenhum dos dois está emprestado agora).
    pub fn com_estado_e_janela(&self, f: impl FnOnce(&Janela, &mut Estado)) {
        if let (Some(app), Ok(mut e)) = (self.app.upgrade(), self.estado.try_borrow_mut()) {
            f(&app, &mut e);
        }
    }

    fn com<R>(&self, f: impl FnOnce(&Janela, &mut Estado) -> R) -> Option<R> {
        let app = self.app.upgrade()?;
        let mut e = self.estado.borrow_mut();
        Some(f(&app, &mut e))
    }
}

// ------------------------------------------------------------------------------------------
// Diálogos de arquivo do sistema.
// ------------------------------------------------------------------------------------------

/// Só nas compilações de teste (`debug_assertions`): `AXIORDOS_TESTE_ARQUIVO` faz "abrir" e
/// "salvar como" usarem esse caminho sem abrir o diálogo do sistema (que não existe sob Xvfb).
fn caminho_de_teste(variavel: &str) -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        std::env::var_os(variavel)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    } else {
        None
    }
}

async fn escolher_projeto_para_abrir() -> Option<PathBuf> {
    if let Some(c) = caminho_de_teste("AXIORDOS_TESTE_ARQUIVO") {
        return Some(c);
    }
    rfd::AsyncFileDialog::new()
        .set_title("Abrir projeto ou IFC")
        .add_filter("Projeto Axiordos Arq", &[EXTENSAO])
        .add_filter("IFC", &["ifc", "ifczip", "IFC", "IFCZIP"])
        .pick_file()
        .await
        .map(|a| a.path().to_path_buf())
}

async fn escolher_destino(nome: String, pasta: Option<PathBuf>) -> Option<PathBuf> {
    let escolhido = if let Some(c) = caminho_de_teste("AXIORDOS_TESTE_ARQUIVO") {
        Some(c)
    } else {
        let mut d = rfd::AsyncFileDialog::new()
            .set_title("Salvar projeto como")
            .add_filter("Projeto Axiordos Arq", &[EXTENSAO])
            .set_file_name(format!("{}.{EXTENSAO}", nome_de_arquivo(&nome)));
        if let Some(p) = pasta {
            d = d.set_directory(p);
        }
        d.save_file().await.map(|a| a.path().to_path_buf())
    };
    escolhido.map(com_extensao)
}

/// O nome do projeto como nome de arquivo: sem os caracteres que o Windows não aceita e sem
/// ponto, espaço ou traço no fim (o Windows os apaga).
fn nome_de_arquivo(nome: &str) -> String {
    let limpo: String = nome
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let limpo = limpo.trim_end_matches(['.', ' ']).trim_start();
    if limpo.is_empty() {
        "Projeto".to_string()
    } else {
        limpo.to_string()
    }
}

/// Acrescenta `.axarq` se a pessoa não escreveu extensão nenhuma (inclusive quando o nome
/// termina em ponto, como "obra.").
fn com_extensao(caminho: PathBuf) -> PathBuf {
    let nome = caminho
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let sem_ponto_no_fim = nome.trim_end_matches('.');
    if caminho.extension().is_some() && sem_ponto_no_fim == nome {
        return caminho;
    }
    caminho.with_file_name(format!("{sem_ponto_no_fim}.{EXTENSAO}"))
}

// ------------------------------------------------------------------------------------------
// Pedidos (menu, atalhos, janela).
// ------------------------------------------------------------------------------------------

/// Novo, Fechar e Sair: perguntam sobre as alterações não salvas e seguem.
pub fn pedir(ctx: &Ctx, depois: Depois) {
    // Com um diálogo de arquivo do sistema aberto (que não bloqueia a janela em todos os
    // sistemas), trocar o projeto faria o que a pessoa está escolhendo cair no projeto errado.
    if ctx.ocupado.get() {
        return;
    }
    ctx.com(|app, e| {
        if e.abertura_em_curso.is_some() {
            e.faixa = TEXTO_ABERTURA_EM_CURSO.into();
            return;
        }
        if e.dialogo.is_none() {
            iniciar(app, e, depois);
        }
    });
}

/// A faixa quando a pessoa pede uma troca de projeto, gravação ou abertura com uma abertura em
/// curso (o painel modal impede a maior parte, mas o teclado chega antes do painel na pilha).
const TEXTO_ABERTURA_EM_CURSO: &str =
    "Espere o projeto abrir ou cancele a abertura: o projeto atual segue aberto até lá.";

/// O `.axarq` pedido na linha de comando (`axiordos-arq.exe "C:\...\obra.axarq"`, o comando que a
/// associação de arquivos usa). `args` é o que o sistema entrega, com o nome do programa na frente:
/// o nome é ignorado e vale o primeiro argumento que termina em `.axarq` (sem diferença entre
/// maiúsculas e minúsculas). Os outros argumentos e as opções são ignorados. O arquivo não precisa
/// existir: se não abrir, o Abrir mostra o mesmo erro.
pub fn arquivo_da_linha_de_comando(args: impl Iterator<Item = OsString>) -> Option<PathBuf> {
    args.skip(1).map(PathBuf::from).find(|c| {
        c.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSAO))
    })
}

/// Abrir: primeiro escolhe o arquivo; só depois pergunta sobre as alterações do projeto atual.
pub fn pedir_abrir(ctx: &Ctx) {
    if ctx
        .com(|_, e| e.dialogo.is_some() || e.abertura_em_curso.is_some())
        .unwrap_or(true)
        || ctx.ocupado.replace(true)
    {
        return;
    }
    let ctx2 = ctx.clone();
    let lancado = slint::spawn_local(async move {
        let escolhido = escolher_projeto_para_abrir().await;
        ctx2.ocupado.set(false);
        // Um IFC aberto por aqui entra no projeto atual, como na importação (o .axarq abre o projeto).
        match escolhido {
            Some(caminho) if crate::ifc_ui::e_ifc(&caminho) => {
                ctx2.com_estado_e_janela(|app, e| {
                    if !e.ifc.ocupado() && e.importacao.is_none() && e.leitura_em_curso.is_none() {
                        crate::ifc_ui::comecar(app, e, caminho);
                    }
                });
            }
            Some(caminho) => pedir(&ctx2, Depois::Abrir(caminho)),
            None => {}
        }
    });
    if lancado.is_err() {
        ctx.ocupado.set(false);
    }
}

/// Ctrl+S e o item Salvar.
pub fn pedir_salvar(ctx: &Ctx) {
    let precisa_de_nome = ctx
        .com(|app, e| {
            if e.dialogo.is_some() || e.abertura_em_curso.is_some() {
                return false;
            }
            if e.projeto.somente_leitura() {
                e.projeto
                    .sessao
                    .definir_mensagem("Projeto aberto só para leitura: use Arquivo > Salvar como…");
                return false;
            }
            if e.projeto.trava_perdida() {
                abrir_dialogo(app, e, dialogo_trava_perdida(&e.projeto, None, None));
                return false;
            }
            if e.projeto.caminho().is_none() {
                return true;
            }
            salvar_agora(app, e, None);
            false
        })
        .unwrap_or(false);
    if precisa_de_nome {
        pedir_salvar_como(ctx, None);
    }
}

/// Ctrl+Shift+S, o item Salvar como… e o botão dos diálogos de erro. `depois`: o que fazer
/// quando gravar.
pub fn pedir_salvar_como(ctx: &Ctx, depois: Option<Depois>) {
    if ctx
        .com(|_, e| e.dialogo.is_some() || e.abertura_em_curso.is_some())
        .unwrap_or(true)
        || ctx.ocupado.replace(true)
    {
        return;
    }
    let ctx2 = ctx.clone();
    let lancado = slint::spawn_local(async move {
        let (nome, pasta) = ctx2
            .com(|_, e| {
                (
                    e.projeto.sessao.projeto().meta().nome.clone(),
                    e.projeto
                        .caminho()
                        .and_then(Path::parent)
                        .map(Path::to_path_buf),
                )
            })
            .unwrap_or_default();
        let destino = escolher_destino(nome, pasta).await;
        ctx2.ocupado.set(false);
        if let Some(destino) = destino {
            ctx2.com(|app, e| salvar_como_em(app, e, &destino, depois));
        }
    });
    if lancado.is_err() {
        ctx.ocupado.set(false);
    }
}

/// O botão X da janela: `true` se pode fechar já.
pub fn janela_pode_fechar(ctx: &Ctx) -> bool {
    if ctx.ocupado.get() {
        return false;
    }
    ctx.com(|app, e| {
        if e.dialogo.is_some() {
            return false;
        }
        // Um projeto abrindo em segundo plano não se fecha: a pessoa cancela a abertura primeiro.
        if e.abertura_em_curso.is_some() {
            e.faixa = TEXTO_ABERTURA_EM_CURSO.into();
            return false;
        }
        // Última chance das tabelas de penas que ainda não gravaram.
        e.prancha
            .gravar_tabelas_pendentes(&mut e.projeto.sessao, true);
        if e.projeto.alterado() {
            let d = dialogo_salvar_alteracoes(&e.projeto, Depois::Sair);
            abrir_dialogo(app, e, d);
            return false;
        }
        let _ = e.projeto.encerrar(false);
        true
    })
    .unwrap_or(true)
}

// ------------------------------------------------------------------------------------------
// Fluxos.
// ------------------------------------------------------------------------------------------

fn iniciar(app: &Janela, e: &mut Estado, depois: Depois) {
    if e.projeto.alterado() {
        let d = dialogo_salvar_alteracoes(&e.projeto, depois);
        abrir_dialogo(app, e, d);
    } else {
        continuar(app, e, depois, false);
    }
}

/// As alterações já têm destino (gravadas, ou descartadas de propósito): faz o que se pediu.
fn continuar(app: &Janela, e: &mut Estado, depois: Depois, descartar: bool) {
    match depois {
        Depois::Novo | Depois::Fechar => {
            let (novo, aviso) = ProjetoAberto::novo(modelo::Projeto::novo("Sem título"), &e.cfg);
            substituir(app, e, novo, descartar, aviso.into_iter().collect());
        }
        Depois::Abrir(caminho) => abrir_caminho(app, e, &caminho, descartar),
        Depois::Sair => {
            e.prancha
                .gravar_tabelas_pendentes(&mut e.projeto.sessao, true);
            let _ = e.projeto.encerrar(descartar);
            let _ = slint::quit_event_loop();
        }
    }
}

/// Troca o projeto aberto por `novo`: o antigo é encerrado (descartando ou não as alterações) e
/// a configuração do usuário passa para a sessão nova.
pub fn substituir(
    app: &Janela,
    e: &mut Estado,
    mut novo: ProjetoAberto,
    descartar: bool,
    mut textos: Vec<String>,
) {
    novo.sessao
        .definir_configuracao(e.projeto.sessao.configuracao().clone());
    // O que da empresa ficou por gravar (uma gravação anterior falhou) tenta de novo agora, antes
    // de a sessão do projeto que sai deixar de existir: ler o disco descartaria a alteração.
    e.prancha
        .gravar_tabelas_pendentes(&mut e.projeto.sessao, true);
    // As tabelas de penas da empresa são do usuário, não do projeto: vêm do disco para a sessão
    // nova (cada edição delas já foi gravada na hora).
    textos.extend(crate::tabelas_disco::carregar(
        &mut novo.sessao,
        e.prancha.caminho_das_tabelas.as_deref(),
    ));
    // O carimbo da empresa também é do usuário.
    textos.extend(crate::carimbo_disco::carregar_na_troca(
        &e.projeto.sessao,
        &mut novo.sessao,
        e.prancha.caminho_do_carimbo.as_deref(),
    ));
    e.prancha.projeto_trocou();
    novo.sessao
        .definir_modo_vista(e.projeto.sessao.modo_vista());
    // Uma perda de trava guardada era do projeto que está saindo.
    e.trava_perdida_pendente = None;
    // Uma importação lendo em segundo plano era do projeto que está saindo.
    crate::importacao_fundo::abandonar(e);
    e.trocas_de_projeto += 1;
    let mut antigo = std::mem::replace(&mut e.projeto, novo);
    if let Err(erro) = antigo.encerrar(descartar) {
        textos.push(format!(
            "O projeto anterior não foi fechado direito: {erro}"
        ));
    }
    drop(antigo);
    e.faixa = textos.join(" ");
    e.versao_da_cena = 0;
    // Os níveis de detalhe do projeto anterior não servem a este: cancela e esvazia o cache.
    e.niveis.novo_projeto();
    e.chave_das_bandejas = None;
    e.ultimo_clique = None;
    e.caixa_inicio = None;
    crate::redesenhar(app, e);
}

fn abrir_caminho(app: &Janela, e: &mut Estado, caminho: &Path, descartar: bool) {
    if e.projeto
        .caminho()
        .is_some_and(|c| mesmo_arquivo(c, caminho))
    {
        let d = dialogo_mensagem(
            "Este projeto já está aberto",
            &format!("«{}» já é o projeto desta janela.", nome_do(caminho)),
            "",
        );
        abrir_dialogo(app, e, d);
        return;
    }
    comecar_abertura(
        app,
        e,
        Tarefa::Abrir(caminho.to_path_buf()),
        AoAbrir::Abrir {
            caminho: caminho.to_path_buf(),
            descartar,
        },
        nome_do(caminho),
    );
}

/// Começa a abertura em segundo plano (ver `abertura_fundo`): o painel aparece, o projeto atual
/// segue aberto e o resultado chega pelo tique. Uma abertura, ou uma importação, por vez.
fn comecar_abertura(app: &Janela, e: &mut Estado, tarefa: Tarefa, ao_abrir: AoAbrir, nome: String) {
    if e.abertura_em_curso.is_some() {
        e.faixa = TEXTO_ABERTURA_EM_CURSO.into();
        devolver_recuperacao(app, e, tarefa, &ao_abrir, None);
    } else if e.leitura_em_curso.is_some() || e.ifc.ocupado() {
        e.faixa = "Espere a importação terminar ou cancele-a antes de abrir um projeto.".into();
        devolver_recuperacao(app, e, tarefa, &ao_abrir, None);
    } else {
        match AberturaEmCurso::iniciar(nome.clone(), tarefa, ao_abrir, e.cfg.clone()) {
            Ok(abertura) => {
                app.set_abrindo(true);
                app.set_texto_abrindo(format!("Abrindo «{nome}»…\nLendo o arquivo").into());
                app.set_fracao_abrindo(0.0);
                app.set_pode_pular_modelo_abrindo(false);
                e.abertura_em_curso = Some(abertura);
            }
            Err(falha) => {
                let motivo = falha.erro.to_string();
                if !devolver_recuperacao(
                    app,
                    e,
                    falha.tarefa,
                    &falha.ao_abrir,
                    Some(motivo.clone()),
                ) {
                    let d =
                        dialogo_mensagem(&format!("Não foi possível abrir «{nome}»"), &motivo, "");
                    abrir_dialogo(app, e, d);
                }
            }
        }
    }
    redesenhar(app, e);
}

/// Uma recuperação cuja abertura não começou (recusada, ou sem thread) volta ao diálogo de
/// recuperar, com o motivo. Ela continua no disco, mas sumir da tela sem dizer nada deixaria a
/// pessoa sem saber. `false` se a tarefa não é de recuperação (quem chamou mostra o que couber).
fn devolver_recuperacao(
    app: &Janela,
    e: &mut Estado,
    tarefa: Tarefa,
    ao_abrir: &AoAbrir,
    motivo: Option<String>,
) -> bool {
    let (pendente, descartar, ao_iniciar) = match (tarefa, ao_abrir) {
        (
            Tarefa::Recuperar(p),
            AoAbrir::Recuperar {
                descartar,
                ao_iniciar,
            },
        )
        | (
            Tarefa::Descartar(p),
            AoAbrir::Descartar {
                descartar,
                ao_iniciar,
            },
        ) => (p, *descartar, *ao_iniciar),
        _ => return false,
    };
    let d = dialogo_recuperar(*pendente, descartar, ao_iniciar, motivo);
    abrir_dialogo(app, e, d);
    true
}

/// O botão Cancelar do painel de abertura: pede a parada. O tique diz "Abertura cancelada" e o
/// projeto atual segue como estava.
pub fn cancelar_abertura(e: &Estado) {
    if let Some(abertura) = e.abertura_em_curso.as_ref() {
        abertura.cancelar();
    }
}

/// O botão "Pular este modelo" do painel de abertura: ignora apenas o modelo em leitura agora.
pub fn pular_modelo_abertura(e: &Estado) {
    if let Some(abertura) = e.abertura_em_curso.as_ref() {
        abertura.pular_modelo();
    }
}

/// O resultado de uma abertura em segundo plano segue o caminho que a pediu: o projeto abre no
/// lugar do atual, ou a pessoa é perguntada (projeto travado, recuperação, erro).
fn fim_da_abertura(app: &Janela, e: &mut Estado, ao_abrir: AoAbrir, desfecho: Desfecho) {
    if matches!(desfecho, Desfecho::Cancelada) {
        // O projeto atual não mudou. Recuperar cancelada deixa a recuperação no disco; descartar
        // cancelada já a guardou de lado (é o que o descarte faz).
        e.faixa = match ao_abrir {
            AoAbrir::Recuperar { .. } => {
                "Recuperação cancelada. As alterações não salvas continuam guardadas e serão oferecidas de novo.".into()
            }
            AoAbrir::Descartar { .. } => {
                "Abertura cancelada. As alterações descartadas ficaram guardadas de lado.".into()
            }
            _ => abertura_fundo::MENSAGEM_CANCELADA.into(),
        };
        return;
    }
    match ao_abrir {
        AoAbrir::Abrir { caminho, descartar } => {
            resultado_de_abrir(app, e, &caminho, descartar, desfecho);
        }
        AoAbrir::Assumir { caminho, descartar } => {
            if let Desfecho::Erro(arquivo::Erro::TravaMudou) = desfecho {
                let d = dialogo_mensagem(
                    "A trava mudou",
                    "Enquanto você decidia, o projeto foi aberto ou fechado por outra pessoa. Tente abrir de novo.",
                    "",
                );
                abrir_dialogo(app, e, d);
            } else {
                resultado_de_abrir(app, e, &caminho, descartar, desfecho);
            }
        }
        AoAbrir::SomenteLeitura { caminho, descartar } => {
            resultado_de_abrir(app, e, &caminho, descartar, desfecho);
        }
        AoAbrir::Recuperar {
            descartar,
            ao_iniciar,
        } => match desfecho {
            Desfecho::Pronta(novo, textos) => substituir(app, e, *novo, descartar, textos),
            Desfecho::FalhaRecuperacao(FalhaRecuperacao::Disco { pendente, erro }) => {
                let d = dialogo_recuperar(*pendente, descartar, ao_iniciar, Some(erro.to_string()));
                abrir_dialogo(app, e, d);
            }
            outro => falha_da_recuperacao(app, e, outro),
        },
        AoAbrir::Descartar {
            descartar,
            ao_iniciar,
        } => {
            match desfecho {
                Desfecho::Pronta(mut novo, textos) => {
                    if ao_iniciar {
                        // Projeto que nunca foi gravado e foi descartado: não há o que abrir, a
                        // janela segue com o projeto que já tinha.
                        let _ = novo.encerrar(false);
                        e.faixa = "As alterações descartadas ficaram guardadas de lado.".into();
                    } else {
                        substituir(app, e, *novo, descartar, textos);
                    }
                }
                Desfecho::FalhaRecuperacao(FalhaRecuperacao::Disco { pendente, erro }) => {
                    let d =
                        dialogo_recuperar(*pendente, descartar, ao_iniciar, Some(erro.to_string()));
                    abrir_dialogo(app, e, d);
                }
                outro => falha_da_recuperacao(app, e, outro),
            }
        }
    }
}

/// Um resultado de abertura de arquivo que não abriu o projeto: o diálogo certo para ele.
fn resultado_de_abrir(
    app: &Janela,
    e: &mut Estado,
    caminho: &Path,
    descartar: bool,
    desfecho: Desfecho,
) {
    match desfecho {
        Desfecho::Pronta(novo, textos) => substituir(app, e, *novo, descartar, textos),
        Desfecho::Travada(alheia) => {
            let d = dialogo_travado(caminho, alheia, descartar);
            abrir_dialogo(app, e, d);
        }
        Desfecho::Recuperacao(pendente) => {
            let d = dialogo_recuperar(*pendente, descartar, false, None);
            abrir_dialogo(app, e, d);
        }
        Desfecho::Erro(erro) => {
            let d = dialogo_mensagem(
                &format!("Não foi possível abrir «{}»", nome_do(caminho)),
                &erro.to_string(),
                "",
            );
            abrir_dialogo(app, e, d);
        }
        outro => {
            let d = dialogo_mensagem(
                &format!("Não foi possível abrir «{}»", nome_do(caminho)),
                &format!(
                    "A leitura do arquivo não terminou ({}).",
                    texto_do_desfecho(&outro)
                ),
                "",
            );
            abrir_dialogo(app, e, d);
        }
    }
}

/// Uma recuperação que não abriu o projeto (erro, ou um desfecho que não cabe a ela).
fn falha_da_recuperacao(app: &Janela, e: &mut Estado, desfecho: Desfecho) {
    let texto = match desfecho {
        Desfecho::Erro(erro) => erro.to_string(),
        outro => format!("A leitura não terminou ({}).", texto_do_desfecho(&outro)),
    };
    let d = dialogo_mensagem("Não foi possível abrir a recuperação", &texto, "");
    abrir_dialogo(app, e, d);
}

fn texto_do_desfecho(desfecho: &Desfecho) -> &'static str {
    match desfecho {
        Desfecho::Pronta(..) => "o projeto abriu",
        Desfecho::Travada(_) => "o projeto está travado",
        Desfecho::Recuperacao(_) => "há uma recuperação pendente",
        Desfecho::FalhaRecuperacao(_) => "a recuperação falhou",
        Desfecho::Erro(_) => "erro",
        Desfecho::Cancelada => "cancelada",
        Desfecho::Interrompida => "a thread de leitura parou",
    }
}

fn mesmo_arquivo(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn nome_do(caminho: &Path) -> String {
    caminho.file_name().map_or_else(
        || caminho.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// Salva no arquivo atual; `depois`: o que fazer se gravar.
fn salvar_agora(app: &Janela, e: &mut Estado, depois: Option<Depois>) {
    match e.projeto.salvar() {
        Ok(avisos) => {
            e.faixa = avisos
                .iter()
                .map(texto_do_aviso)
                .collect::<Vec<_>>()
                .join(" ");
            if decoracoes_que_ficaram_de_fora(app, e) {
                return;
            }
            e.projeto.sessao.definir_mensagem("Projeto salvo.");
            if let Some(d) = depois {
                continuar(app, e, d, false);
            } else {
                crate::redesenhar(app, e);
            }
        }
        Err(erro) => mostrar_erro_ao_salvar(app, e, &erro, depois),
    }
}

fn salvar_como_em(app: &Janela, e: &mut Estado, destino: &Path, depois: Option<Depois>) {
    match e.projeto.salvar_como(destino) {
        Ok(avisos) => {
            e.faixa = avisos
                .iter()
                .map(texto_do_aviso)
                .collect::<Vec<_>>()
                .join(" ");
            if decoracoes_que_ficaram_de_fora(app, e) {
                return;
            }
            e.projeto
                .sessao
                .definir_mensagem(format!("Projeto salvo em {}.", destino.display()));
            if let Some(d) = depois {
                continuar(app, e, d, false);
            } else {
                crate::redesenhar(app, e);
            }
        }
        Err(ErroAoSalvar::Arquivo(arquivo::Erro::DestinoTravado(alheia))) => {
            let d = dialogo_mensagem(
                "Esse arquivo está aberto por outra pessoa",
                &format!(
                    "«{}» está com {}. Escolha outro nome.",
                    nome_do(destino),
                    texto_do_dono(&alheia)
                ),
                "",
            );
            abrir_dialogo(app, e, d);
        }
        Err(erro) => {
            let d = dialogo_mensagem(
                &format!("Não foi possível salvar em «{}»", nome_do(destino)),
                &erro.to_string(),
                "",
            );
            abrir_dialogo(app, e, d);
        }
    }
}

/// O arquivo foi gravado, mas recusou alguma decoração: diz qual (e por quê) num diálogo, em vez
/// de seguir para o que viria depois (fechar, abrir outro projeto), porque o projeto continua
/// com alterações que não estão no arquivo. Devolve `true` se havia o que dizer.
fn decoracoes_que_ficaram_de_fora(app: &Janela, e: &mut Estado) -> bool {
    let problemas = e.projeto.tomar_problemas_ao_salvar();
    if problemas.is_empty() {
        return false;
    }
    let d = dialogo_mensagem(
        "O projeto foi salvo sem uma decoração",
        &texto_das_decoracoes_de_fora(&problemas),
        "",
    );
    let resumo = format!(
        "Projeto salvo sem {}.",
        quantos(problemas.len(), "decoração", "decorações")
    );
    e.projeto.sessao.definir_mensagem(resumo);
    if !e.faixa.is_empty() {
        e.faixa.push(' ');
    }
    e.faixa.push_str(&problemas.join(" "));
    crate::redesenhar(app, e);
    abrir_dialogo(app, e, d);
    true
}

/// O texto do diálogo "salvo sem uma decoração". A saída que funciona é salvar, fechar e abrir
/// o projeto de novo (o arquivo solta o que reteve) e importar a decoração outra vez; "Salvar
/// como" em outro lugar não ajuda, porque o limite não é do lugar.
fn texto_das_decoracoes_de_fora(problemas: &[String]) -> String {
    format!(
        "{}. O resto do projeto foi gravado, mas {} ficou de fora e o projeto continua com alterações não salvas. Para levá-la ao arquivo: salve o projeto, feche-o, abra-o de novo e importe a decoração outra vez.",
        problemas.join(" · "),
        if problemas.len() == 1 {
            "essa decoração"
        } else {
            "essas decorações"
        }
    )
}

fn mostrar_erro_ao_salvar(
    app: &Janela,
    e: &mut Estado,
    erro: &ErroAoSalvar,
    depois: Option<Depois>,
) {
    let d = if erro.mudou_por_fora() {
        dialogo_mudou_por_fora(&e.projeto, depois)
    } else if erro.trava_perdida() {
        e.projeto.marcar_trava_perdida();
        let dono = erro
            .novo_dono()
            .map(|d| format!("{} em {}", d.usuario, d.maquina));
        dialogo_trava_perdida(&e.projeto, dono, depois)
    } else {
        dialogo_mensagem(
            "Não foi possível salvar",
            &format!(
                "{erro}. O arquivo anterior não foi alterado. Tente de novo ou use Salvar como… para gravar em outro lugar."
            ),
            "",
        )
    };
    abrir_dialogo(app, e, d);
}

// ------------------------------------------------------------------------------------------
// Botões dos diálogos.
// ------------------------------------------------------------------------------------------

/// A pessoa tocou o botão `i` do diálogo aberto.
pub fn botao_do_dialogo(ctx: &Ctx, i: usize) {
    let tarefa = ctx.com(|app, e| {
        let d = e.dialogo.take()?;
        let acao = d.botoes.get(i).map(|b| b.1);
        fechar_dialogo(app);
        let Some(acao) = acao else {
            e.dialogo = Some(d);
            return None;
        };
        tratar(app, e, d.tipo, acao)
    });
    // O diálogo de salvar como é assíncrono e precisa do contexto, fora do empréstimo.
    if let Some(Some(depois)) = tarefa {
        pedir_salvar_como(ctx, depois);
    }
}

/// O nome de um projeto de uma recuperação, para o painel: o do arquivo, ou o de um projeto que
/// nunca foi salvo.
fn nome_da_recuperacao(pendente: &RecuperacaoPendente) -> String {
    pendente
        .documento()
        .caminho()
        .map_or_else(|| "projeto não salvo".to_owned(), nome_do)
}

/// `Some(depois)`: falta abrir o diálogo de "salvar como", para depois seguir com `depois`.
fn tratar(app: &Janela, e: &mut Estado, tipo: Tipo, acao: Acao) -> Option<Option<Depois>> {
    match (tipo, acao) {
        (Tipo::SalvarAlteracoes { depois }, Acao::Salvar) => {
            if e.projeto.caminho().is_some() && e.projeto.pode_salvar() {
                salvar_agora(app, e, Some(depois));
                None
            } else {
                Some(Some(depois))
            }
        }
        (Tipo::SalvarAlteracoes { depois }, Acao::NaoSalvar) => {
            continuar(app, e, depois, true);
            None
        }
        (Tipo::ErroAoSalvar { depois }, Acao::SalvarComo) => Some(depois),
        (
            Tipo::Travado {
                caminho,
                alheia,
                descartar,
            },
            Acao::AbrirSoLeitura,
        ) => {
            drop(alheia);
            let nome = nome_do(&caminho);
            comecar_abertura(
                app,
                e,
                Tarefa::SomenteLeitura(caminho.clone()),
                AoAbrir::SomenteLeitura { caminho, descartar },
                nome,
            );
            None
        }
        (
            Tipo::Travado {
                caminho,
                alheia,
                descartar,
            },
            Acao::Assumir,
        ) => {
            let d = dialogo_confirmar_assumir(caminho, alheia, descartar);
            abrir_dialogo(app, e, d);
            None
        }
        (
            Tipo::ConfirmarAssumir {
                caminho,
                alheia,
                descartar,
            },
            Acao::ConfirmarAssumir,
        ) => {
            let nome = nome_do(&caminho);
            comecar_abertura(
                app,
                e,
                Tarefa::Assumir {
                    caminho: caminho.clone(),
                    alheia,
                },
                AoAbrir::Assumir { caminho, descartar },
                nome,
            );
            None
        }
        (
            Tipo::Recuperar {
                pendente,
                descartar,
                ao_iniciar,
            },
            Acao::Recuperar,
        ) => {
            let nome = nome_da_recuperacao(&pendente);
            comecar_abertura(
                app,
                e,
                Tarefa::Recuperar(pendente),
                AoAbrir::Recuperar {
                    descartar,
                    ao_iniciar,
                },
                nome,
            );
            None
        }
        (
            Tipo::Recuperar {
                pendente,
                descartar,
                ao_iniciar,
            },
            Acao::Descartar,
        ) => {
            let nome = nome_da_recuperacao(&pendente);
            comecar_abertura(
                app,
                e,
                Tarefa::Descartar(pendente),
                AoAbrir::Descartar {
                    descartar,
                    ao_iniciar,
                },
                nome,
            );
            None
        }
        (Tipo::Recuperar { ao_iniciar, .. }, Acao::Cancelar) => {
            if ao_iniciar {
                // Sem decidir: a recuperação continua no disco para a próxima vez.
                e.faixa = "Há alterações não salvas de uma sessão anterior; elas aparecem de novo na próxima abertura do programa.".into();
            }
            None
        }
        _ => None,
    }
}

// ------------------------------------------------------------------------------------------
// Recuperação de projetos que nunca foram gravados.
// ------------------------------------------------------------------------------------------

/// Procura, na pasta própria, o trabalho de projetos que nunca foram gravados e que uma queda
/// deixou para trás; oferece o primeiro. Roda ao iniciar e depois de cada decisão (para quando
/// uma recuperação foi aplicada: ver abaixo).
pub fn iniciar_recuperacoes(app: &Janela, e: &mut Estado) {
    // Com um projeto abrindo em segundo plano, a recuperação espera o projeto abrir (o tique a
    // chama de novo, ver `tratar_abertura`).
    if e.abertura_em_curso.is_some() {
        e.recuperacoes_adiadas = true;
        return;
    }
    // Com um projeto alterado na janela (o que acabou de ser recuperado, por exemplo), recuperar
    // o próximo o fecharia sem perguntar e a recuperação dele ficaria no disco, para ser
    // oferecida de novo sem fim. A cadeia para aqui: as que sobram vêm na próxima abertura.
    if e.dialogo.is_some() {
        return;
    }
    if e.projeto.alterado() {
        let esperando = recuperacoes_sem_arquivo_esperando(&e.cfg);
        if esperando > 0 {
            if !e.faixa.is_empty() {
                e.faixa.push(' ');
            }
            e.faixa.push_str(&format!(
                "Há mais {} de projetos que não foram salvos esperando; {} na próxima abertura do programa.",
                quantos(esperando, "recuperação", "recuperações"),
                if esperando == 1 { "ela será oferecida" } else { "elas serão oferecidas" }
            ));
        }
        return;
    }
    if let Some(pendente) = crate::projeto_aberto::proxima_recuperacao_sem_arquivo(&e.cfg) {
        let d = dialogo_recuperar(pendente, false, true, None);
        abrir_dialogo(app, e, d);
    }
}

// ------------------------------------------------------------------------------------------
// Tique: entrega ao arquivo, eventos da thread de trabalho e texto do cabeçalho.
// ------------------------------------------------------------------------------------------

/// Roda a cada [`TIQUE`].
pub fn tique(app: &Janela, e: &mut Estado) {
    tratar_abertura(app, e);
    let mut eventos = e.projeto.drenar();
    eventos.extend(e.projeto.tomar_eventos());
    tratar_eventos(app, e, eventos);
    if !e.projeto.trava_perdida() {
        // A perda guardada era do arquivo anterior (um "salvar como" deu trava nova).
        e.trava_perdida_pendente = None;
    }
    if pode_mostrar_aviso(e.dialogo.is_some(), e.abertura_em_curso.is_some())
        && let Some(dono) = e.trava_perdida_pendente.take()
    {
        let d = dialogo_trava_perdida(&e.projeto, dono, None);
        abrir_dialogo(app, e, d);
    }
    // A recuperação pendente também precisa manter a trava viva enquanto a pessoa decide.
    if e.renovada_em.elapsed() >= crate::projeto_aberto::INTERVALO_TRAVA {
        e.renovada_em = Instant::now();
        if let Some(DialogoAtivo {
            tipo: Tipo::Recuperar { pendente, .. },
            ..
        }) = e.dialogo.as_mut()
        {
            let _ = pendente.renovar_trava();
        }
    }
    // As tabelas de penas que não gravaram (disco, arquivo aberto) são tentadas de novo.
    e.prancha
        .gravar_tabelas_pendentes(&mut e.projeto.sessao, false);
    espelhar(app, e);
}

/// Mostra o progresso da abertura em segundo plano e, quando ela termina, segue o caminho que a
/// pediu. Depois, a recuperação que esperou a abertura (a do início do programa) é oferecida.
fn tratar_abertura(app: &Janela, e: &mut Estado) {
    let evento = match e.abertura_em_curso.as_ref() {
        Some(abertura) => abertura.passo(),
        None => return,
    };
    match evento {
        abertura_fundo::Evento::Progresso {
            texto,
            fracao,
            pode_pular,
        } => {
            app.set_texto_abrindo(texto.into());
            app.set_fracao_abrindo(fracao);
            app.set_pode_pular_modelo_abrindo(pode_pular);
        }
        abertura_fundo::Evento::Fim(desfecho) => {
            let Some(abertura) = e.abertura_em_curso.take() else {
                return;
            };
            app.set_abrindo(false);
            app.set_pode_pular_modelo_abrindo(false);
            // As recuperações que esperaram a abertura são oferecidas aqui, uma vez só: a que a
            // abertura trouxe (do início do programa) entra junto, a menos que a pessoa tenha
            // cancelado (aí ela fica para a próxima abertura do programa, como antes).
            let adiadas = std::mem::take(&mut e.recuperacoes_adiadas);
            let cancelada = matches!(desfecho, abertura_fundo::Desfecho::Cancelada);
            let ao_iniciar = abertura.ao_abrir.ao_iniciar();
            fim_da_abertura(app, e, abertura.ao_abrir, desfecho);
            if adiadas || (ao_iniciar && !cancelada) {
                iniciar_recuperacoes(app, e);
            }
            // O foco volta à vista (o painel tomou as teclas); o do campo por baixo não fica.
            app.invoke_focar_vista();
            redesenhar(app, e);
        }
    }
}

/// O aviso sobre o projeto atual (trava perdida) só aparece com a tela livre: nem diálogo, nem
/// abertura em curso. Uma abertura que termina troca o projeto, e o aviso sobre o que saiu não pode
/// cair no projeto novo; por isso ele espera (`trava_perdida_pendente`).
fn pode_mostrar_aviso(tem_dialogo: bool, tem_abertura: bool) -> bool {
    !tem_dialogo && !tem_abertura
}

/// Mostra o que a entrega ao arquivo e a thread de trabalho descobriram.
pub fn tratar_eventos(app: &Janela, e: &mut Estado, eventos: Vec<Evento>) {
    for evento in eventos {
        match evento {
            Evento::TravaPerdida { dono } => {
                let dono = dono.as_ref().map(texto_de_quem);
                if pode_mostrar_aviso(e.dialogo.is_some(), e.abertura_em_curso.is_some()) {
                    let d = dialogo_trava_perdida(&e.projeto, dono, None);
                    abrir_dialogo(app, e, d);
                } else {
                    // Há outro diálogo na tela, ou uma abertura: o aviso sobre o projeto atual vem
                    // quando eles acabarem (uma abertura que termina troca o projeto, e o aviso
                    // não pode cair no projeto novo).
                    e.trava_perdida_pendente = Some(dono);
                }
            }
            Evento::Aviso(a) => e.faixa = texto_do_aviso(&a),
            Evento::Erro(m) => {
                e.faixa = format!("Problema com o arquivo: {m}");
            }
        }
    }
}

/// Espelha o estado do arquivo nas propriedades da janela (cabeçalho, título, menu, faixa).
pub fn espelhar(app: &Janela, e: &Estado) {
    app.set_estado_arquivo(e.projeto.cabecalho(Instant::now()).into());
    app.set_titulo_janela(e.projeto.titulo_da_janela().into());
    app.set_pode_salvar(e.projeto.pode_salvar());
    app.set_somente_leitura(e.projeto.somente_leitura());
    app.set_faixa_aviso(e.faixa.as_str().into());
}

// ------------------------------------------------------------------------------------------
// Diálogos: textos e botões.
// ------------------------------------------------------------------------------------------

/// Altura do cartão para o texto: o diálogo tem 560 px de largura (cerca de 66 caracteres por
/// linha no corpo, 40 no título) e o resto é título, botões e margens.
fn altura_para(titulo: &str, texto: &str, detalhe: &str) -> f32 {
    let linhas = |t: &str, por_linha: usize| t.chars().count().div_ceil(por_linha).max(1) as f32;
    let mut h = 48.0 + 12.0 + 44.0 + 12.0 + 8.0;
    h += 30.0 * linhas(titulo, 40);
    h += 19.0 * linhas(texto, 62) + 12.0;
    if !detalhe.is_empty() {
        h += 16.0 * linhas(detalhe, 66) + 20.0 + 12.0;
    }
    h
}

pub fn abrir_dialogo(app: &Janela, e: &mut Estado, mut d: DialogoAtivo) {
    d.altura = altura_para(&d.titulo, &d.texto, &d.detalhe);
    app.set_dlg_titulo(d.titulo.as_str().into());
    app.set_dlg_texto(d.texto.as_str().into());
    app.set_dlg_detalhe(d.detalhe.as_str().into());
    let rotulos: Vec<SharedString> = d.botoes.iter().map(|b| b.0.into()).collect();
    app.set_dlg_botoes(ModelRc::new(VecModel::from(rotulos)));
    app.set_dlg_principal(d.principal as i32);
    app.set_dlg_altura(d.altura);
    app.set_dlg_visivel(true);
    e.dialogo = Some(d);
}

fn fechar_dialogo(app: &Janela) {
    app.set_dlg_visivel(false);
}

fn dialogo_mensagem(titulo: &str, texto: &str, detalhe: &str) -> DialogoAtivo {
    DialogoAtivo {
        titulo: titulo.into(),
        texto: texto.into(),
        detalhe: detalhe.into(),
        botoes: vec![("Entendi", Acao::Entendi)],
        principal: 0,
        altura: 0.0,
        tipo: Tipo::Mensagem,
    }
}

pub fn dialogo_salvar_alteracoes(p: &ProjetoAberto, depois: Depois) -> DialogoAtivo {
    let o_que = match depois {
        Depois::Sair => "Antes de sair",
        Depois::Abrir(_) => "Antes de abrir outro projeto",
        Depois::Novo => "Antes de começar um projeto novo",
        Depois::Fechar => "Antes de fechar o projeto",
    };
    DialogoAtivo {
        titulo: "Salvar alterações?".into(),
        texto: format!(
            "{o_que}: «{}» tem alterações que ainda não foram salvas. Se você não salvar, elas ficam guardadas de lado pelo salvamento automático, mas não entram no arquivo.",
            p.nome()
        ),
        detalhe: String::new(),
        botoes: vec![
            ("Salvar", Acao::Salvar),
            ("Não salvar", Acao::NaoSalvar),
            ("Cancelar", Acao::Cancelar),
        ],
        principal: 0,
        altura: 0.0,
        tipo: Tipo::SalvarAlteracoes { depois },
    }
}

fn dialogo_travado(
    caminho: &Path,
    alheia: Box<arquivo::TravaAlheia>,
    descartar: bool,
) -> DialogoAtivo {
    let dono = texto_do_dono(&alheia);
    let situacao = match alheia.vida {
        Vida::Viva => "Ele está com o projeto aberto agora.".to_string(),
        Vida::Morta => {
            "A sessão dele não existe mais: o programa foi fechado sem soltar o projeto."
                .to_string()
        }
        Vida::Desconhecida => {
            let sinal = alheia.idade_do_sinal.map_or_else(String::new, |i| {
                format!(" O último sinal de vida foi {}.", texto_ha(i.duracao))
            });
            format!("Não dá para saber se essa sessão ainda está ativa.{sinal}")
        }
    };
    let pode = pode_assumir(&alheia);
    let mut texto = format!("«{}» está aberto por {dono}. {situacao}", nome_do(caminho));
    if !pode {
        texto.push_str(
            " Como ele está com o projeto agora, não dá para assumir: peça para fechar lá, ou abra só para leitura.",
        );
    }
    let detalhe = alheia
        .dados
        .as_ref()
        .map(|d| format!("aberto em {}", texto_da_data(d.aberto_em)))
        .unwrap_or_default();
    let mut botoes = vec![("Abrir só para leitura", Acao::AbrirSoLeitura)];
    if pode {
        botoes.push(("Assumir", Acao::Assumir));
    }
    botoes.push(("Cancelar", Acao::Cancelar));
    DialogoAtivo {
        titulo: "Este projeto está aberto em outro lugar".into(),
        texto,
        detalhe,
        botoes,
        principal: 0,
        altura: 0.0,
        tipo: Tipo::Travado {
            caminho: caminho.to_path_buf(),
            alheia,
            descartar,
        },
    }
}

fn dialogo_confirmar_assumir(
    caminho: PathBuf,
    alheia: Box<arquivo::TravaAlheia>,
    descartar: bool,
) -> DialogoAtivo {
    let dono = texto_do_dono(&alheia);
    DialogoAtivo {
        titulo: "Assumir o projeto?".into(),
        texto: format!(
            "{dono} deixa de poder salvar em «{}». O que essa pessoa ainda não salvou pode ser perdido. Só assuma se tiver certeza de que ela não está mais trabalhando nele.",
            nome_do(&caminho)
        ),
        detalhe: String::new(),
        botoes: vec![
            ("Assumir", Acao::ConfirmarAssumir),
            ("Cancelar", Acao::Cancelar),
        ],
        principal: 1,
        altura: 0.0,
        tipo: Tipo::ConfirmarAssumir {
            caminho,
            alheia,
            descartar,
        },
    }
}

fn dialogo_recuperar(
    pendente: RecuperacaoPendente,
    descartar: bool,
    ao_iniciar: bool,
    erro: Option<String>,
) -> DialogoAtivo {
    let quem = match pendente.documento().caminho() {
        Some(c) => format!("O projeto «{}»", nome_do(c)),
        None => "Um projeto que ainda não tinha sido salvo".to_string(),
    };
    let passos = pendente.passos();
    let quando = data_da_recuperacao(&pendente).map_or_else(String::new, |d| {
        let agora = arquivo::DataHora::de_system_time(std::time::SystemTime::now());
        format!(
            " O salvamento automático gravou por último {} ({}).",
            texto_ha(agora.desde(d)),
            texto_da_data(d)
        )
    });
    let incompleto = if pendente.problema().is_some() {
        " O fim do registro estava incompleto e foi ignorado."
    } else {
        ""
    };
    let texto = format!(
        "{quem} tem {} que não {} salv{} na última vez (o programa pode ter fechado de repente).{quando}{incompleto} Recuperar traz essas alterações de volta; Descartar abre o projeto como foi salvo e guarda as alterações de lado, sem apagá-las.",
        if passos == 1 {
            "1 alteração".to_string()
        } else {
            format!("{passos} alterações")
        },
        if passos == 1 { "foi" } else { "foram" },
        if passos == 1 { "a" } else { "as" },
    );
    DialogoAtivo {
        titulo: "Recuperar alterações não salvas".into(),
        texto,
        detalhe: erro.map_or_else(String::new, |m| format!("Não deu certo: {m}")),
        botoes: vec![
            ("Recuperar alterações", Acao::Recuperar),
            ("Descartar", Acao::Descartar),
            ("Cancelar", Acao::Cancelar),
        ],
        principal: 0,
        altura: 0.0,
        tipo: Tipo::Recuperar {
            pendente: Box::new(pendente),
            descartar,
            ao_iniciar,
        },
    }
}

fn dialogo_mudou_por_fora(p: &ProjetoAberto, depois: Option<Depois>) -> DialogoAtivo {
    DialogoAtivo {
        titulo: "O arquivo mudou fora do programa".into(),
        texto: format!(
            "«{}» foi trocado por outra pessoa, outro computador ou pela sincronização da pasta (OneDrive, por exemplo) depois que você o abriu. Para não apagar o trabalho que chegou lá, nada foi gravado. Salve uma cópia com outro nome e compare os dois arquivos depois.",
            p.nome()
        ),
        detalhe: String::new(),
        botoes: vec![
            ("Salvar como…", Acao::SalvarComo),
            ("Cancelar", Acao::Cancelar),
        ],
        principal: 0,
        altura: 0.0,
        tipo: Tipo::ErroAoSalvar { depois },
    }
}

fn dialogo_trava_perdida(
    p: &ProjetoAberto,
    dono: Option<String>,
    depois: Option<Depois>,
) -> DialogoAtivo {
    DialogoAtivo {
        titulo: "Outra pessoa assumiu este projeto".into(),
        texto: format!(
            "{} assumiu «{}» enquanto ele estava aberto aqui. O que você fizer a partir de agora não pode ser gravado nesse arquivo. Salve uma cópia com outro nome para não perder o trabalho.",
            dono.unwrap_or_else(|| "Outra sessão".into()),
            p.nome()
        ),
        detalhe: String::new(),
        botoes: vec![
            ("Salvar como…", Acao::SalvarComo),
            ("Cancelar", Acao::Cancelar),
        ],
        principal: 0,
        altura: 0.0,
        tipo: Tipo::ErroAoSalvar { depois },
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn aviso_da_trava_perdida_so_aparece_com_a_tela_livre() {
        assert!(pode_mostrar_aviso(false, false));
        assert!(
            !pode_mostrar_aviso(true, false),
            "um diálogo na tela: o aviso espera"
        );
        // Com uma abertura, o aviso espera: ela pode trocar o projeto, e o aviso é do que saiu.
        assert!(!pode_mostrar_aviso(false, true));
    }

    #[test]
    fn o_cartao_cresce_com_o_texto_e_com_o_detalhe() {
        let curto = altura_para("Título", "Texto curto.", "");
        let longo = altura_para("Título", &"palavra ".repeat(80), "");
        let com_detalhe = altura_para("Título", "Texto curto.", "detalhe");
        assert!(curto < longo && curto < com_detalhe);
        assert!(curto > 150.0 && longo < 600.0);
    }

    #[test]
    fn caminho_sem_extensao_ganha_axarq() {
        assert_eq!(
            com_extensao(PathBuf::from("/tmp/obra")),
            PathBuf::from("/tmp/obra.axarq")
        );
        assert_eq!(
            com_extensao(PathBuf::from("/tmp/obra.axarq")),
            PathBuf::from("/tmp/obra.axarq")
        );
        assert_eq!(
            com_extensao(PathBuf::from("/tmp/obra.outra")),
            PathBuf::from("/tmp/obra.outra")
        );
    }

    #[test]
    fn o_dialogo_de_decoracao_de_fora_diz_a_saida_que_funciona_e_nao_manda_salvar_como() {
        let um = texto_das_decoracoes_de_fora(&["a decoração g2.obj não foi guardada".to_string()]);
        assert!(
            um.contains("salve o projeto, feche-o, abra-o de novo e importe"),
            "{um}"
        );
        assert!(
            um.contains("essa decoração") && !um.contains("Salvar como"),
            "{um}"
        );
        let dois = texto_das_decoracoes_de_fora(&["a".into(), "b".into()]);
        assert!(
            dois.contains("essas decorações") && !dois.contains("Salvar como"),
            "{dois}"
        );
    }

    #[test]
    fn nome_de_arquivo_tira_o_que_o_windows_recusa() {
        assert_eq!(
            nome_de_arquivo("Cozinha: Ana/Pedro?"),
            "Cozinha_ Ana_Pedro_"
        );
        assert_eq!(nome_de_arquivo("obra."), "obra");
        assert_eq!(nome_de_arquivo("  . "), "Projeto");
        assert_eq!(nome_de_arquivo("Sem título"), "Sem título");
    }

    #[test]
    fn com_extensao_acrescenta_axarq_so_quando_falta() {
        let c = |t: &str| com_extensao(PathBuf::from(t));
        assert_eq!(c("/p/obra"), PathBuf::from("/p/obra.axarq"));
        assert_eq!(c("/p/obra."), PathBuf::from("/p/obra.axarq"));
        assert_eq!(c("/p/obra.axarq"), PathBuf::from("/p/obra.axarq"));
        assert_eq!(c("/p/obra.v2"), PathBuf::from("/p/obra.v2"));
    }

    fn linha(args: &[&str]) -> Option<PathBuf> {
        arquivo_da_linha_de_comando(args.iter().map(OsString::from))
    }

    #[test]
    fn linha_sem_argumento_nao_escolhe_nada() {
        assert_eq!(linha(&["axiordos-arq"]), None);
    }

    #[test]
    fn linha_escolhe_o_axarq() {
        assert_eq!(
            linha(&["axiordos-arq", "C:\\Obras\\Cozinha.axarq"]),
            Some(PathBuf::from("C:\\Obras\\Cozinha.axarq"))
        );
        assert_eq!(
            linha(&["axiordos-arq", "/p/Obra Ação.axarq"]),
            Some(PathBuf::from("/p/Obra Ação.axarq"))
        );
    }

    #[test]
    fn linha_aceita_axarq_em_maiusculas() {
        assert_eq!(
            linha(&["axiordos-arq", "/p/OBRA.AXARQ"]),
            Some(PathBuf::from("/p/OBRA.AXARQ"))
        );
    }

    #[test]
    fn linha_ignora_outro_arquivo() {
        assert_eq!(linha(&["axiordos-arq", "/p/planta.dwg"]), None);
        assert_eq!(linha(&["axiordos-arq", "/p/obra.axarq.bak"]), None);
    }

    #[test]
    fn linha_ignora_o_nome_do_programa() {
        assert_eq!(linha(&["axiordos-arq.axarq"]), None);
    }

    #[test]
    fn linha_pula_opcoes_antes_do_arquivo() {
        assert_eq!(
            linha(&["axiordos-arq", "--foo", "-x", "/p/obra.axarq"]),
            Some(PathBuf::from("/p/obra.axarq"))
        );
    }

    #[test]
    fn linha_fica_com_o_primeiro_axarq() {
        assert_eq!(
            linha(&["axiordos-arq", "/a.txt", "/b.axarq", "/c.axarq"]),
            Some(PathBuf::from("/b.axarq"))
        );
    }
}
