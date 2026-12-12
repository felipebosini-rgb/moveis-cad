//! Bindings do diálogo "Faxina do projeto" (etapa Q8b) entre `editor::faxina` e
//! `faxina_projeto.slint`, com execução em segundo plano, progresso e cancelamento.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use editor::faxina::{
    ErroFaxina, EstimativaDaFaxina, PlanoDaFaxina, RelatorioDaFaxina, aplicar_plano_faxina,
    calcular_plano_faxina, caminho_copia_seguranca, estimar_faxina, preparar_snapshot_faxina,
};
use importador::Acompanhamento;
use inspecao::RegrasDeInspecao;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::arquivo_ui::Ctx;
use crate::{Estado, FaxinaProjetoUi, Janela};

/// Intervalo de acompanhamento da faxina em segundo plano.
pub const TIQUE: Duration = Duration::from_millis(80);

struct TarefaDaFaxina {
    acomp: Acompanhamento,
    concluida: Arc<AtomicBool>,
    alca: JoinHandle<Result<PlanoDaFaxina, ErroFaxina>>,
}

/// Estado local do diálogo "Faxina do projeto".
#[derive(Default)]
pub struct EstadoDaFaxinaProjeto {
    pub aberta: bool,
    /// 0 = estimativa prévia, 1 = em andamento, 2 = relatório final.
    pub fase: i32,
    pub estimativa: Option<EstimativaDaFaxina>,
    pub relatorio: Option<RelatorioDaFaxina>,
    pub erro: String,
    tarefa: Option<TarefaDaFaxina>,
}

/// Liga os callbacks do diálogo `FaxinaProjetoUi` ao estado da janela.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<FaxinaProjetoUi>();

    {
        let ctx = ctx.clone();
        ui.on_abrir_tela(move || {
            ctx.com_estado_e_janela(|app, e| {
                // Se já há uma faxina rodando, apenas reexibe o progresso.
                if e.faxina_projeto.tarefa.is_some() {
                    e.faxina_projeto.aberta = true;
                    e.faxina_projeto.fase = 1;
                    espelhar(app, e);
                    return;
                }
                e.faxina_projeto.aberta = true;
                e.faxina_projeto.fase = 0;
                e.faxina_projeto.erro.clear();
                e.faxina_projeto.relatorio = None;
                e.faxina_projeto.estimativa = Some(estimar_faxina(&e.projeto.sessao));
                espelhar(app, e);
            });
        });
    }

    {
        let ctx = ctx.clone();
        ui.on_iniciar(move || {
            ctx.com_estado_e_janela(|app, e| {
                if e.faxina_projeto.tarefa.is_some() {
                    return;
                }
                e.faxina_projeto.erro.clear();
                let snapshot =
                    match preparar_snapshot_faxina(&e.projeto.sessao, RegrasDeInspecao::padrao()) {
                        Ok(s) => s,
                        Err(err) => {
                            e.faxina_projeto.erro = err.to_string();
                            espelhar(app, e);
                            return;
                        }
                    };
                let acomp = Acompanhamento::default();
                let acomp_thread = acomp.clone();
                let concluida = Arc::new(AtomicBool::new(false));
                let concluida_thread = Arc::clone(&concluida);
                let alca = std::thread::spawn(move || {
                    let res = calcular_plano_faxina(snapshot, &acomp_thread);
                    concluida_thread.store(true, Ordering::Release);
                    res
                });
                e.faxina_projeto.tarefa = Some(TarefaDaFaxina {
                    acomp,
                    concluida,
                    alca,
                });
                e.faxina_projeto.fase = 1;
                espelhar(app, e);
            });
        });
    }

    {
        let ctx = ctx.clone();
        ui.on_cancelar(move || {
            ctx.com_estado_e_janela(|app, e| {
                if let Some(tarefa) = &e.faxina_projeto.tarefa {
                    tarefa.acomp.cancelar();
                }
                espelhar(app, e);
            });
        });
    }

    {
        let ctx = ctx.clone();
        ui.on_fechar(move || {
            ctx.com_estado_e_janela(|app, e| {
                if e.faxina_projeto.tarefa.is_some() {
                    return;
                }
                e.faxina_projeto.aberta = false;
                espelhar(app, e);
            });
        });
    }
}

/// Chamado periodicamente pelo timer da janela para atualizar a barra de progresso e aplicar o
/// plano da faxina quando o trabalho em segundo plano termina.
pub fn tique(ctx: &Ctx) {
    ctx.com_estado_e_janela(|app, e| {
        let concluida = e
            .faxina_projeto
            .tarefa
            .as_ref()
            .is_some_and(|t| t.concluida.load(Ordering::Acquire));

        if !concluida {
            if e.faxina_projeto.tarefa.is_some() {
                espelhar(app, e);
            }
            return;
        }

        let Some(tarefa) = e.faxina_projeto.tarefa.take() else {
            return;
        };
        let resultado_thread = match tarefa.alca.join() {
            Ok(res) => res,
            Err(_) => Err(ErroFaxina::Gravacao(
                "a tarefa da faxina foi interrompida inesperadamente".to_owned(),
            )),
        };

        match resultado_thread {
            Ok(plano) => {
                // Passo 5a: se o projeto tem caminho em disco, grava a cópia de segurança ANTES
                // de aplicar e sobrescrever o projeto.
                let caminho_copia = if let Some(caminho) =
                    e.projeto.caminho().map(std::path::Path::to_path_buf)
                {
                    let destino = caminho_copia_seguranca(&caminho);
                    if let Err(err) = e.projeto.salvar_copia_de_seguranca(&destino) {
                        e.faxina_projeto.fase = 0;
                        e.faxina_projeto.erro = format!(
                            "Não foi possível salvar a cópia de segurança antes da faxina: {err}"
                        );
                        espelhar(app, e);
                        return;
                    }
                    Some(destino)
                } else {
                    None
                };

                // Passos 1–4 aplicados em uma única transação desfazível.
                match aplicar_plano_faxina(&mut e.projeto.sessao, plano) {
                    Ok(mut relatorio) => {
                        // Passo 5b: grava o projeto limpo se havia arquivo salvo.
                        if let Some(copia) = caminho_copia {
                            relatorio.caminho_copia_seguranca = Some(copia);
                            if let Err(err) = e.projeto.salvar() {
                                e.faxina_projeto.erro = format!(
                                    "A faxina foi aplicada, mas houve erro ao salvar o projeto: {err}"
                                );
                            }
                        }
                        e.faxina_projeto.relatorio = Some(relatorio);
                        e.faxina_projeto.fase = 2;
                        crate::redesenhar(app, e);
                    }
                    Err(err) => {
                        e.faxina_projeto.fase = 0;
                        e.faxina_projeto.erro = err.to_string();
                        espelhar(app, e);
                    }
                }
            }
            Err(ErroFaxina::Cancelada) => {
                e.faxina_projeto.fase = 0;
                e.faxina_projeto.erro =
                    "Faxina cancelada. Nenhuma alteração foi feita no projeto.".to_owned();
                espelhar(app, e);
            }
            Err(err) => {
                e.faxina_projeto.fase = 0;
                e.faxina_projeto.erro = err.to_string();
                espelhar(app, e);
            }
        }
    });
}

/// Espelha o estado da faxina nas propriedades globais do Slint.
pub fn espelhar(app: &Janela, e: &mut Estado) {
    let ui = app.global::<FaxinaProjetoUi>();
    ui.set_aberta(e.faxina_projeto.aberta);
    ui.set_fase(e.faxina_projeto.fase);
    ui.set_somente_leitura(e.projeto.sessao.somente_leitura());
    ui.set_erro_mensagem(e.faxina_projeto.erro.clone().into());

    if let Some(est) = &e.faxina_projeto.estimativa {
        ui.set_resumo_economia(est.texto_economia().into());
        let linhas: Vec<SharedString> = est.linhas_resumo().into_iter().map(Into::into).collect();
        ui.set_linhas_estimativa(ModelRc::from(Rc::new(VecModel::from(linhas))));
        let aviso_copia = match e.projeto.caminho() {
            Some(c) => {
                let copia = caminho_copia_seguranca(c);
                let nome = copia
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("copia.antes-da-faxina.axarq");
                format!("Uma cópia de segurança «{nome}» será salva ao lado antes de gravar.")
            }
            None => {
                "Projeto ainda não salvo em arquivo: a faxina será aplicada em memória.".to_owned()
            }
        };
        ui.set_aviso_copia(aviso_copia.into());
    }

    if let Some(tarefa) = &e.faxina_projeto.tarefa {
        let progresso = tarefa.acomp.progresso();
        let texto = if !progresso.rotulo.is_empty() {
            progresso.rotulo
        } else if !progresso.etapa.is_empty() {
            progresso.etapa
        } else {
            "Processando blocos do projeto…".to_owned()
        };
        ui.set_rotulo_progresso(texto.into());
        ui.set_fracao_progresso(progresso.fracao.unwrap_or(0.0).clamp(0.0, 1.0) as f32);
    }

    if let Some(rel) = &e.faxina_projeto.relatorio {
        ui.set_relatorio_tamanho(rel.texto_tamanho().into());
        ui.set_relatorio_blocos(
            format!(
                "Blocos corrigidos ou atualizados: {} · Blocos isolados em quarentena: {}",
                rel.blocos_corrigidos, rel.blocos_isolados
            )
            .into(),
        );
        ui.set_relatorio_sobras(
            format!(
                "Sobras removidas: {} recursos · {} materiais · {} laudos",
                rel.recursos_removidos, rel.materiais_removidos, rel.laudos_removidos
            )
            .into(),
        );
        ui.set_caminho_copia(
            rel.caminho_copia_seguranca
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default()
                .into(),
        );
        let partes: Vec<SharedString> = rel
            .partes_que_nao_conferiram
            .iter()
            .map(|p| {
                let detalhe = match p.parte.corpo {
                    Some(c) => format!("{} (nó {}, corpo {})", p.nome_bloco, p.parte.no, c),
                    None => format!("{} (nó {})", p.nome_bloco, p.parte.no),
                };
                SharedString::from(detalhe)
            })
            .collect();
        ui.set_partes_nao_conferiram(ModelRc::from(Rc::new(VecModel::from(partes))));
    }
}
