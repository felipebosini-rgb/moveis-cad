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
                let est = estimar_faxina(&e.projeto.sessao);
                if let Some(recusa) = recusa_sem_copia(e.projeto.caminho(), &est) {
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
                // Defesa: a versão do projeto não muda ao perder o caminho, então a recusa vale também aqui.
                let est = estimar_faxina(&e.projeto.sessao);
                if let Some(recusa) = recusa_sem_copia(e.projeto.caminho(), &est) {
                    e.faxina_projeto.fase = 0;
                    e.faxina_projeto.erro = recusa.to_owned();
                    espelhar(app, e);
                    return;
                }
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
            None => match recusa_sem_copia(None, est) {
                Some(recusa) => recusa.to_owned(),
                None => "Projeto ainda não salvo em arquivo: a faxina será aplicada em memória."
                    .to_owned(),
            },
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
        ui.set_relatorio_sobras(texto_sobras(rel).into());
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

/// Texto da linha de sobras do relatório. Com originais guardados tirados, começa pela contagem
/// deles: "Originais retirados: 3 · Sobras removidas: ...".
fn texto_sobras(rel: &RelatorioDaFaxina) -> String {
    let sobras = format!(
        "Sobras removidas: {} recursos · {} materiais · {} laudos",
        rel.recursos_removidos, rel.materiais_removidos, rel.laudos_removidos
    );
    let texto = if rel.originais_removidos > 0 {
        format!(
            "Originais retirados: {} · {sobras}",
            rel.originais_removidos
        )
    } else {
        sobras
    };
    if rel.originais_mantidos > 0 {
        format!(
            "{texto} · Originais mantidos (o bloco não foi aberto): {}",
            rel.originais_mantidos
        )
    } else {
        texto
    }
}

/// Recusa a faxina quando o projeto nunca foi salvo e ela tiraria originais (guardados, ou de bloco
/// com arquivo cru): sem arquivo não há cópia de segurança para voltar atrás.
fn recusa_sem_copia(caminho: Option<&Path>, est: &EstimativaDaFaxina) -> Option<&'static str> {
    let tira_originais = est.originais_guardados > 0 || est.blocos_com_arquivo_cru > 0;
    (caminho.is_none() && tira_originais).then_some(
        "Este projeto ainda não foi salvo, e sem arquivo não há cópia de segurança. Salve o projeto antes: a faxina vai tirar arquivos originais que estão nele.",
    )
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
            "Não foi possível salvar a cópia de segurança antes da faxina: {err}. A faxina foi desfeita e nada foi gravado. Refazer (Ctrl+Y) a aplicaria sem a cópia."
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
    use crate::projeto_aberto::Aberta;
    use std::path::PathBuf;

    /// Relatório sem nada tirado, para montar cada caso pelos campos que importam.
    fn relatorio_vazio() -> RelatorioDaFaxina {
        RelatorioDaFaxina {
            bytes_antes: 0,
            bytes_depois: 0,
            blocos_corrigidos: 0,
            blocos_isolados: 0,
            partes_que_nao_conferiram: Vec::new(),
            recursos_removidos: 0,
            originais_removidos: 0,
            originais_mantidos: 0,
            materiais_removidos: 0,
            laudos_removidos: 0,
            imagens_removidas: 0,
            caminho_copia_seguranca: None,
        }
    }

    #[test]
    fn texto_sobras_com_originais_comeca_pela_contagem_deles() {
        let rel = RelatorioDaFaxina {
            originais_removidos: 3,
            recursos_removidos: 2,
            materiais_removidos: 1,
            laudos_removidos: 0,
            ..relatorio_vazio()
        };
        assert_eq!(
            texto_sobras(&rel),
            "Originais retirados: 3 · Sobras removidas: 2 recursos · 1 materiais · 0 laudos"
        );
    }

    #[test]
    fn texto_sobras_sem_originais_fica_como_antes() {
        let rel = RelatorioDaFaxina {
            recursos_removidos: 2,
            materiais_removidos: 1,
            laudos_removidos: 0,
            ..relatorio_vazio()
        };
        assert_eq!(
            texto_sobras(&rel),
            "Sobras removidas: 2 recursos · 1 materiais · 0 laudos"
        );
    }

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

    #[test]
    fn texto_sobras_so_com_originais_mantidos_termina_com_o_aviso() {
        let rel = RelatorioDaFaxina {
            originais_mantidos: 1,
            recursos_removidos: 2,
            materiais_removidos: 1,
            laudos_removidos: 0,
            ..relatorio_vazio()
        };
        assert_eq!(
            texto_sobras(&rel),
            "Sobras removidas: 2 recursos · 1 materiais · 0 laudos · Originais mantidos (o bloco não foi aberto): 1"
        );
    }

    #[test]
    fn texto_sobras_com_retirados_e_mantidos_traz_os_dois() {
        let rel = RelatorioDaFaxina {
            originais_removidos: 3,
            originais_mantidos: 2,
            ..relatorio_vazio()
        };
        assert_eq!(
            texto_sobras(&rel),
            "Originais retirados: 3 · Sobras removidas: 0 recursos · 0 materiais · 0 laudos · Originais mantidos (o bloco não foi aberto): 2"
        );
    }

    /// Estimativa só com a contagem que a recusa olha: originais guardados e blocos de arquivo cru.
    fn estimativa_com(guardados: usize, cru: usize) -> EstimativaDaFaxina {
        EstimativaDaFaxina {
            bytes_atuais: 0,
            bytes_depois_estimado: 0,
            economia_estimada_bytes: 0,
            blocos_para_reexaminar: 0,
            blocos_com_correcoes_automaticas: 0,
            blocos_sem_versao_limpa: 0,
            blocos_com_arquivo_cru: cru,
            recursos_orfaos: 0,
            materiais_orfaos: 0,
            laudos_orfaos: 0,
            imagens_orfas: 0,
            originais_guardados: guardados,
            bytes_originais: 0,
            originais_mantidos: 0,
        }
    }

    #[test]
    fn recusa_sem_copia_so_sem_caminho_e_com_originais_ou_arquivo_cru() {
        let msg = "Este projeto ainda não foi salvo, e sem arquivo não há cópia de segurança. Salve o projeto antes: a faxina vai tirar arquivos originais que estão nele.";
        let salvo = Path::new("obra.axarq");
        assert_eq!(recusa_sem_copia(None, &estimativa_com(1, 0)), Some(msg));
        assert_eq!(recusa_sem_copia(None, &estimativa_com(0, 1)), Some(msg));
        assert_eq!(recusa_sem_copia(None, &estimativa_com(0, 0)), None);
        assert_eq!(recusa_sem_copia(Some(salvo), &estimativa_com(1, 0)), None);
        assert_eq!(recusa_sem_copia(Some(salvo), &estimativa_com(0, 1)), None);
        assert_eq!(recusa_sem_copia(Some(salvo), &estimativa_com(0, 0)), None);
    }

    /// Pasta própria do teste, apagada ao fim (também quando o teste falha).
    struct PastaDeTeste(PathBuf);

    impl Drop for PastaDeTeste {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn pasta_de_teste(nome: &str) -> PastaDeTeste {
        let p = std::env::temp_dir().join(format!("faxina-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        PastaDeTeste(p)
    }

    /// Bloco limpo (`.glb` legível, com cena carregada) e o OBJ guardado como `recurso_original`.
    const GLB_LIMPO: &[u8] = include_bytes!("../../importador/tests/dados/exemplo.glb");
    const OBJ_ORIGINAL: &str = "o cubo\nv 0 0 0\nv 400 0 0\nv 400 400 0\nf 1 2 3\n";

    fn cfg_na(pasta: &Path) -> arquivo::Configuracao {
        let mut cfg = arquivo::Configuracao::padrao();
        cfg.pasta_recuperacao = Some(pasta.join("recuperacao"));
        cfg
    }

    /// Um `.axarq` antigo, gravado em disco, com o bloco e o original guardado dentro.
    fn escrever_arquivo_antigo(pasta: &Path, cfg: &arquivo::Configuracao) -> PathBuf {
        let caminho = pasta.join("obra.axarq");
        let mut projeto = modelo::Projeto::novo("Obra");
        let mut doc = arquivo::Documento::novo(&projeto, cfg.clone()).unwrap();
        let rec_glb = doc
            .adicionar_recurso(GLB_LIMPO.to_vec(), "glb", "exemplo.glb")
            .unwrap();
        let rec_obj = doc
            .adicionar_recurso(OBJ_ORIGINAL.as_bytes().to_vec(), "obj", "cubo.obj")
            .unwrap();
        projeto
            .transacao("Importar", |tx| {
                let recurso = tx.inserir(rec_glb.clone());
                let original = tx.inserir(rec_obj.clone());
                let ambiente = tx.inserir(modelo::Ambiente {
                    codigo: 0,
                    nome: "A".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                });
                Ok(tx.inserir(modelo::ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    ambiente,
                    recurso,
                    nome: "cubo".into(),
                    posicao: modelo::Transformacao::identidade(),
                    dicas: None,
                    etiquetas: vec![],
                    partes_ocultas: vec![],
                    mm_por_unidade: None,
                    impressoes_das_partes: vec![],
                    quarentena: None,
                    partes_em_quarentena: Vec::new(),
                    impressoes_das_partes_em_quarentena: Vec::new(),
                    liberado_pela_pessoa: false,
                    recurso_original: Some(original),
                    arquivo_original: None,
                    laudo: None,
                }))
            })
            .unwrap();
        doc.salvar_como(&caminho, &projeto).unwrap();
        doc.fechar().unwrap();
        caminho
    }

    fn abrir_pronto(caminho: &Path, cfg: &arquivo::Configuracao) -> ProjetoAberto {
        match ProjetoAberto::abrir(caminho, cfg).unwrap() {
            Aberta::Pronta(p, textos) => {
                assert!(textos.is_empty(), "{textos:?}");
                *p
            }
            _ => panic!("esperava o projeto pronto"),
        }
    }

    fn bloco_unico(p: &ProjetoAberto) -> &modelo::ObjetoMalha {
        p.sessao
            .projeto()
            .malhas()
            .iter()
            .next()
            .expect("há um bloco")
            .1
    }

    /// Hash do OBJ guardado, lido pela ligação do bloco.
    fn hash_do_original(p: &ProjetoAberto) -> String {
        let id = bloco_unico(p)
            .recurso_original
            .expect("o bloco cita o original");
        p.sessao
            .projeto()
            .obter(id)
            .expect("o original está na tabela")
            .hash
            .clone()
    }

    /// Prova da cópia: a cópia volta com a ligação e os bytes do original; o arquivo principal sai
    /// sem o recurso e guarda o registro (nome, tamanho e SHA-256) do OBJ.
    #[test]
    fn copia_antes_da_faxina_volta_com_o_original_e_o_principal_guarda_o_registro() {
        let pasta = pasta_de_teste("copia-ok");
        let cfg = cfg_na(&pasta.0);
        let antigo = escrever_arquivo_antigo(&pasta.0, &cfg);
        let copia = pasta.0.join("obra.antes-da-faxina.axarq");

        let mut p = abrir_pronto(&antigo, &cfg);
        assert!(
            p.sessao
                .cenas_importadas()
                .contains_key(&vista3d::ChaveCena::do_objeto(bloco_unico(&p))),
            "o bloco limpo tem de ter a cena carregada"
        );
        let hash = hash_do_original(&p);
        let relatorio = editor::faxina::executar_faxina(&mut p.sessao).unwrap();
        assert_eq!(relatorio.originais_removidos, 1);
        gravar_copia_antes_da_faxina(&mut p, &copia).unwrap();
        p.salvar().unwrap();
        p.encerrar(false).unwrap();

        let mut principal = abrir_pronto(&antigo, &cfg);
        let bloco = bloco_unico(&principal);
        assert!(bloco.recurso_original.is_none());
        let registro = bloco
            .arquivo_original
            .clone()
            .expect("o principal guarda o registro do original");
        assert_eq!(registro.nome, "cubo.obj");
        assert_eq!(registro.tamanho, OBJ_ORIGINAL.len() as u64);
        assert_eq!(registro.sha256, hash);
        assert!(
            !principal
                .sessao
                .projeto()
                .recursos()
                .iter()
                .any(|(_, r)| r.hash == hash),
            "o arquivo principal não guarda o original"
        );
        principal.encerrar(false).unwrap();

        let c = abrir_pronto(&copia, &cfg);
        let bloco = bloco_unico(&c);
        assert!(bloco.arquivo_original.is_none());
        let id = bloco
            .recurso_original
            .expect("a cópia tem a ligação ao original");
        assert_eq!(c.sessao.projeto().obter(id).unwrap().hash, hash);
        assert_eq!(
            c.sessao.arquivos_dos_recursos()[&hash]
                .conteudo_no_arquivo()
                .into_owned(),
            OBJ_ORIGINAL.as_bytes(),
            "a cópia tem os mesmos bytes do original"
        );
    }

    /// Destino impossível (pasta que não existe): erro com a frase de refazer, o projeto em memória
    /// volta com o original e o arquivo do disco fica byte a byte igual.
    #[test]
    fn copia_que_nao_grava_desfaz_a_faxina_e_deixa_o_disco_igual() {
        let pasta = pasta_de_teste("copia-falha");
        let cfg = cfg_na(&pasta.0);
        let antigo = escrever_arquivo_antigo(&pasta.0, &cfg);
        let bytes_antes = std::fs::read(&antigo).unwrap();
        let destino = pasta
            .0
            .join("pasta-que-nao-existe")
            .join("obra.antes-da-faxina.axarq");

        let mut p = abrir_pronto(&antigo, &cfg);
        let hash = hash_do_original(&p);
        editor::faxina::executar_faxina(&mut p.sessao).unwrap();
        let erro = gravar_copia_antes_da_faxina(&mut p, &destino)
            .expect_err("sem a pasta de destino, a cópia não grava");
        assert!(
            erro.ends_with(
                "A faxina foi desfeita e nada foi gravado. Refazer (Ctrl+Y) a aplicaria sem a cópia."
            ),
            "{erro}"
        );
        assert!(!destino.exists());
        let bloco = bloco_unico(&p);
        assert!(
            bloco.recurso_original.is_some(),
            "o original voltou ao bloco"
        );
        assert!(bloco.arquivo_original.is_none());
        assert!(
            p.sessao
                .projeto()
                .recursos()
                .iter()
                .any(|(_, r)| r.hash == hash),
            "o original voltou à tabela"
        );
        p.encerrar(true).unwrap();
        assert_eq!(
            std::fs::read(&antigo).unwrap(),
            bytes_antes,
            "o arquivo do disco não mudou"
        );
    }
}
