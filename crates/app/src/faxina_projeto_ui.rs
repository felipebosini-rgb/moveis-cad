//! Bindings do diálogo "Faxina do projeto" (etapa Q8b) entre `editor::faxina` e
//! `faxina_projeto.slint`, com execução em segundo plano, progresso e cancelamento.

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use editor::faxina::{
    ErroFaxina, EstimativaDaFaxina, PlanoDaFaxina, RelatorioDaFaxina, aplicar_plano_faxina,
    calcular_plano_faxina, caminho_copia_seguranca_livre, estimar_faxina, preparar_snapshot_faxina,
};
use importador::Acompanhamento;
use inspecao::RegrasDeInspecao;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::arquivo_ui::Ctx;
use crate::projeto_aberto::ProjetoAberto;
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

/// Mensagem mostrada quando a thread do cálculo entra em pânico.
const FALHA_INTERNA: &str = "Falha interna ao calcular a Faxina; nada foi alterado.";

impl EstadoDaFaxinaProjeto {
    /// Há uma faxina calculando em segundo plano: o teclado e os menus de projeto esperam por ela.
    pub fn calculando(&self) -> bool {
        self.tarefa.is_some()
    }

    /// A tarefa acabou: a thread marcou `concluida` ou a alça já terminou. A segunda condição
    /// cobre o pânico, que impede a thread de ligar a flag.
    fn terminou(&self) -> bool {
        self.tarefa
            .as_ref()
            .is_some_and(|t| t.concluida.load(Ordering::Acquire) || t.alca.is_finished())
    }

    /// Tira a tarefa terminada do estado e devolve o resultado do cálculo. Se a thread entrou em
    /// pânico, grava a mensagem de falha interna, volta a fase para 0 e devolve `None`: o estado
    /// sai de "calculando" nos dois casos. Só deve ser chamada quando `terminou()` é verdadeiro.
    fn recolher(&mut self) -> Option<Result<PlanoDaFaxina, ErroFaxina>> {
        let tarefa = self.tarefa.take()?;
        match tarefa.alca.join() {
            Ok(res) => Some(res),
            Err(_) => {
                self.fase = 0;
                self.erro = FALHA_INTERNA.to_owned();
                None
            }
        }
    }
}

/// Cancela a faxina em segundo plano e fecha o diálogo. Chamado quando o projeto muda (abrir,
/// trocar ou fechar): o plano calculado para o projeto que sai não pode chegar ao que entra.
pub fn abandonar(faxina: &mut EstadoDaFaxinaProjeto) {
    if let Some(tarefa) = faxina.tarefa.take() {
        tarefa.acomp.cancelar();
    }
    faxina.aberta = false;
    faxina.fase = 0;
    faxina.erro.clear();
    faxina.relatorio = None;
    faxina.estimativa = None;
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
                if let Some(recusa) = crate::trabalho_de_bloco::recusa_da_faxina(
                    crate::trabalho_de_bloco::Ocupacao::de(e),
                ) {
                    e.faxina_projeto.erro = recusa.to_owned();
                    espelhar(app, e);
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
        if e.faxina_projeto.tarefa.is_none() {
            return;
        }
        if !e.faxina_projeto.terminou() {
            espelhar(app, e);
            return;
        }

        let Some(resultado_thread) = e.faxina_projeto.recolher() else {
            // Pânico: `recolher` já gravou a falha interna e saiu do estado calculando.
            espelhar(app, e);
            return;
        };

        match resultado_thread {
            Ok(plano) => {
                // A aplicação recusa (ErroFaxina::ProjetoMudou) se o projeto mudou durante o cálculo.
                match aplicar_plano_faxina(&mut e.projeto.sessao, plano) {
                    Ok(mut relatorio) => {
                        // Passo 5: se o projeto tem caminho em disco, grava a cópia de segurança do
                        // estado anterior à faxina (só depois da transação aplicada) e então o
                        // projeto limpo.
                        if let Some(caminho) = e.projeto.caminho().map(Path::to_path_buf) {
                            let destino = caminho_copia_seguranca_livre(&caminho);
                            if let Err(msg) = gravar_copia_antes_da_faxina(&mut e.projeto, &destino)
                            {
                                e.faxina_projeto.fase = 0;
                                e.faxina_projeto.erro = msg;
                                espelhar(app, e);
                                return;
                            }
                            relatorio.caminho_copia_seguranca = Some(destino);
                            match e.projeto.salvar() {
                                Ok(_) => {
                                    // Gravou: os campos de medida voltam ao valor do projeto, como no Ctrl+S.
                                    crate::arquivo_ui::campos_voltam_ao_salvo(app, e);
                                }
                                Err(err) => {
                                    e.faxina_projeto.erro = format!(
                                        "A faxina foi aplicada, mas houve erro ao salvar o projeto: {err}"
                                    );
                                }
                            }
                        }
                        // O refazer da cópia troca a mensagem da barra: a final é a da faxina.
                        e.projeto.sessao.definir_mensagem(format!(
                            "Faxina concluída: {}",
                            relatorio.texto_tamanho()
                        ));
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
                let copia = caminho_copia_seguranca_livre(c);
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

/// Grava a cópia de segurança com o projeto como estava antes da faxina. A faxina já foi aplicada
/// (uma única transação): desfaz, grava a cópia e refaz. Se a cópia falhar, a faxina fica desfeita
/// e nada é gravado em disco.
fn gravar_copia_antes_da_faxina(projeto: &mut ProjetoAberto, destino: &Path) -> Result<(), String> {
    if projeto.sessao.desfazer().is_none() {
        // A faxina já está aplicada na memória: a mensagem diz isso, e que o disco não mudou.
        return Err(
            "A faxina foi aplicada, mas a cópia de segurança não foi gravada: não foi possível desfazer a faxina para copiar o estado anterior. O projeto não foi salvo e a faxina segue aplicada na memória."
                .to_owned(),
        );
    }
    let gravada = projeto.salvar_copia_de_seguranca(destino);
    if let Err(err) = gravada {
        return Err(format!(
            "Não foi possível salvar a cópia de segurança antes da faxina: {err}. A faxina foi desfeita e nada foi gravado."
        ));
    }
    if projeto.sessao.refazer().is_none() {
        return Err("A cópia de segurança foi gravada, mas a faxina não pôde ser refeita: o projeto aberto está sem a faxina e nada foi salvo.".to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    /// R2: trocar de projeto cancela a faxina em segundo plano, e o diálogo fecha.
    #[test]
    fn abandonar_cancela_a_faxina_em_andamento() {
        let acomp = Acompanhamento::default();
        let vigia = acomp.clone();
        let mut estado = EstadoDaFaxinaProjeto {
            aberta: true,
            fase: 1,
            ..EstadoDaFaxinaProjeto::default()
        };
        estado.tarefa = Some(TarefaDaFaxina {
            acomp,
            concluida: Arc::new(AtomicBool::new(false)),
            alca: std::thread::spawn(|| Err(ErroFaxina::Cancelada)),
        });
        assert!(estado.calculando());
        abandonar(&mut estado);
        assert!(!estado.calculando());
        assert!(vigia.cancelado(), "a faxina não foi cancelada");
        assert!(!estado.aberta);
    }

    /// S1: se a thread do cálculo entra em pânico, a flag `concluida` nunca liga. O estado ainda
    /// tem de sair de "calculando", com a mensagem de falha interna e sem alterar o projeto.
    #[test]
    fn tarefa_em_panico_sai_do_estado_calculando() {
        let mut estado = EstadoDaFaxinaProjeto {
            aberta: true,
            fase: 1,
            ..EstadoDaFaxinaProjeto::default()
        };
        estado.tarefa = Some(TarefaDaFaxina {
            acomp: Acompanhamento::default(),
            concluida: Arc::new(AtomicBool::new(false)),
            alca: std::thread::spawn(|| -> Result<PlanoDaFaxina, ErroFaxina> {
                panic!("pânico de teste no cálculo da faxina")
            }),
        });
        assert!(estado.calculando());

        // Espera a thread acabar (o timer da janela não roda nos testes).
        let inicio = std::time::Instant::now();
        while !estado.terminou() {
            assert!(
                inicio.elapsed() < Duration::from_secs(10),
                "a thread em pânico não terminou"
            );
            std::thread::sleep(Duration::from_millis(5));
        }

        assert!(estado.recolher().is_none(), "pânico não devolve plano");
        assert!(!estado.calculando(), "o estado ficou preso em calculando");
        assert_eq!(estado.fase, 0);
        assert_eq!(
            estado.erro,
            "Falha interna ao calcular a Faxina; nada foi alterado."
        );
    }

    /// R7: se o desfazer que prepara a cópia falha, a mensagem diz a verdade: a faxina segue
    /// aplicada na memória, a cópia não foi gravada e o projeto não foi salvo.
    #[test]
    fn copia_sem_desfazer_diz_que_a_faxina_segue_aplicada() {
        let pasta = std::env::temp_dir().join(format!("faxina-r7-{}", std::process::id()));
        let mut cfg = arquivo::Configuracao::padrao();
        cfg.pasta_recuperacao = Some(pasta.join("recuperacao"));
        let (mut projeto, _) = ProjetoAberto::novo(modelo::Projeto::novo("Obra"), &cfg);
        let destino = pasta.join("copia.antes-da-faxina.axarq");
        let erro = gravar_copia_antes_da_faxina(&mut projeto, &destino)
            .expect_err("sem nada para desfazer, a cópia não pode ser preparada");
        let _ = std::fs::remove_dir_all(&pasta);
        assert!(erro.starts_with("A faxina foi aplicada"), "{erro}");
        assert!(
            erro.contains("cópia de segurança não foi gravada"),
            "{erro}"
        );
        assert!(erro.contains("segue aplicada na memória"), "{erro}");
        assert!(!destino.exists());
    }
}
