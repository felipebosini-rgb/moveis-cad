//! Painel "Blocos com problema" (etapa Q6): liga a global Slint `QuarentenaUi` às operações
//! transacionais de quarentena, correção, liberação, troca de recurso, exclusão e luminária B14 da
//! [`editor::Sessao`].

use editor::{
    Item, ItemBlocoComProblema, ResultadoCorrecaoBloco, Sessao, TEXTO_CONFIRMACAO_LIBERAR,
};
use modelo::{Id, ObjetoMalha, Uuid};
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::arquivo_ui::Ctx;
use crate::{Estado, ItemBlocoProblemaUi, Janela, QuarentenaUi};

/// Liga os callbacks da global `QuarentenaUi` (definida em `ui/quarentena.slint`).
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else {
        return;
    };
    let ui = app.global::<QuarentenaUi>();
    ui.set_texto_confirmacao_liberar(TEXTO_CONFIRMACAO_LIBERAR.into());

    {
        let ctx = ctx.clone();
        ui.on_abrir(move || {
            ctx.com_estado_e_janela(|app, e| {
                let ui = app.global::<QuarentenaUi>();
                ui.set_aviso("".into());
                ui.set_id_confirmando_liberar("".into());
                espelhar(app, &e.projeto.sessao);
                ui.set_aberto(true);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_corrigir(move |id_txt| {
            ctx.com_estado_e_janela(|app, e| {
                let Some(id) = parse_id_malha(id_txt.as_str()) else {
                    return;
                };
                match e.projeto.sessao.corrigir_bloco(id) {
                    Ok(ResultadoCorrecaoBloco::Corrigido { correcoes, .. }) => {
                        app.global::<QuarentenaUi>().set_aviso(
                            format!("Bloco corrigido ({correcoes} correção(ões) aplicada(s)).")
                                .into(),
                        );
                    }
                    Ok(ResultadoCorrecaoBloco::SobrouBloqueante { mensagem, .. }) => {
                        app.global::<QuarentenaUi>().set_aviso(mensagem.into());
                    }
                    Ok(ResultadoCorrecaoBloco::NadaParaCorrigir) => {
                        app.global::<QuarentenaUi>().set_aviso(
                            "Nenhuma correção automática disponível para este bloco.".into(),
                        );
                    }
                    Err(err) => {
                        app.global::<QuarentenaUi>()
                            .set_aviso(format!("Não foi possível corrigir: {err}").into());
                    }
                }
                concluir(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_confirmar_liberar(move |id_txt| {
            ctx.com_estado_e_janela(|app, e| {
                let Some(id) = parse_id_malha(id_txt.as_str()) else {
                    return;
                };
                if let Err(err) = e.projeto.sessao.liberar(id) {
                    app.global::<QuarentenaUi>()
                        .set_aviso(format!("Não foi possível liberar: {err}").into());
                } else {
                    app.global::<QuarentenaUi>().set_aviso("".into());
                }
                concluir(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_trocar(move |id_txt| {
            ctx.com_estado_e_janela(|app, e| {
                let Some(id) = parse_id_malha(id_txt.as_str()) else {
                    return;
                };
                // Seleciona o bloco e abre o fluxo de importação para escolher o arquivo substituto.
                e.projeto.sessao.selecionar_bloco(id);
                app.global::<QuarentenaUi>().set_aberto(false);
                crate::importacao_ui::abrir_para_troca(ctx.clone(), app, e, id);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_excluir(move |id_txt| {
            ctx.com_estado_e_janela(|app, e| {
                let Some(id) = parse_id_malha(id_txt.as_str()) else {
                    return;
                };
                if let Err(err) = e.projeto.sessao.excluir_bloco(id) {
                    app.global::<QuarentenaUi>()
                        .set_aviso(format!("Não foi possível excluir: {err}").into());
                } else {
                    app.global::<QuarentenaUi>().set_aviso("".into());
                }
                concluir(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_por_luminaria(move |id_txt| {
            ctx.com_estado_e_janela(|app, e| {
                let Some(id) = parse_id_malha(id_txt.as_str()) else {
                    return;
                };
                match e.projeto.sessao.por_luminaria_do_bloco(id) {
                    Ok(lum) => {
                        e.realista.luzes = e.projeto.sessao.luzes_realista();
                        app.global::<QuarentenaUi>()
                            .set_aviso(format!("{} criada e selecionada.", lum.nome).into());
                    }
                    Err(err) => {
                        app.global::<QuarentenaUi>()
                            .set_aviso(format!("Não foi possível pôr luminária: {err}").into());
                    }
                }
                concluir(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_selecionar(move |id_txt| {
            ctx.com_estado_e_janela(|app, e| {
                let Some(id) = parse_id_malha(id_txt.as_str()) else {
                    return;
                };
                e.projeto.sessao.selecionar_bloco(id);
                concluir(app, e);
            });
        });
    }
}

fn concluir(app: &Janela, e: &mut Estado) {
    e.realista.luzes = e.projeto.sessao.luzes_realista();
    espelhar(app, &e.projeto.sessao);
    crate::redesenhar(app, e);
}

/// Espelha a contagem de blocos isolados, o rodapé da seleção isolada e a lista do painel.
pub fn espelhar(app: &Janela, sessao: &Sessao) {
    let ui = app.global::<QuarentenaUi>();
    let total = sessao.contagem_blocos_isolados();
    ui.set_total_isolados(total as i32);
    let texto_status = match total {
        0 => String::new(),
        1 => "1 bloco isolado".into(),
        n => format!("{n} blocos isolados"),
    };
    ui.set_texto_status(texto_status.into());
    ui.set_rodape_selecao_isolada(
        sessao
            .texto_rodape_selecao_isolada()
            .unwrap_or_default()
            .into(),
    );

    let itens: Vec<ItemBlocoProblemaUi> = sessao
        .blocos_com_problema()
        .into_iter()
        .map(converter_item)
        .collect();
    ui.set_blocos(ModelRc::new(VecModel::from(itens)));
}

fn converter_item(item: ItemBlocoComProblema) -> ItemBlocoProblemaUi {
    let mut situacoes = Vec::new();
    if item.bloco_inteiro_isolado {
        situacoes.push("Bloco inteiro em quarentena".to_owned());
    }
    if item.partes_isoladas > 0 {
        situacoes.push(format!(
            "{} parte{} em quarentena",
            item.partes_isoladas,
            if item.partes_isoladas == 1 { "" } else { "s" }
        ));
    }
    if item.tem_laudo_pendente {
        situacoes.push("Laudo pendente (regra nova ou reexame)".to_owned());
    }
    let achados_texto = item
        .achados
        .iter()
        .map(|a| {
            format!(
                "[{}] {} {} {}",
                a.codigo, a.o_que_e, a.o_que_acontece, a.o_que_fazer
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    ItemBlocoProblemaUi {
        id: item.objeto.uuid().to_string().into(),
        nome: item.nome.into(),
        situacao: situacoes.join(" · ").into(),
        achados_texto: achados_texto.into(),
        pode_corrigir: item.pode_corrigir,
        tem_luminaria_b14: item.tem_luminaria_b14,
    }
}

fn parse_id_malha(txt: &str) -> Option<Id<ObjetoMalha>> {
    Uuid::parse_str(txt).ok().map(Id::de_uuid)
}

/// Extensão auxiliar para seleção direta de um bloco a partir do painel.
trait SelecionarBlocoExt {
    fn selecionar_bloco(&mut self, id: Id<ObjetoMalha>);
}

impl SelecionarBlocoExt for Sessao {
    fn selecionar_bloco(&mut self, id: Id<ObjetoMalha>) {
        if let Some(aviso) = self.texto_bloco_isolado(id) {
            self.definir_mensagem(aviso);
        }
        let _ = Item::Decoracao(id);
    }
}
