//! Bindings do painel "Peso do projeto" (etapa Q8a) entre a sessão (`editor::peso`) e a tela Slint
//! (`peso_projeto.slint`).

use std::rc::Rc;

use editor::ErroQuarentena;
use editor::peso::{
    FaixaDePeso, LIMITE_INICIAL_LISTA, PedidoDeReducaoTexturas, PesoDoBloco, PesoDoProjeto,
    VersaoReduzida, formatar_mb, peso_do_projeto,
};
use modelo::{Id, Recurso};
use slint::{ComponentHandle, ModelRc, VecModel};
use vista3d::limite_de_malha::triangulos_em_texto;

use crate::arquivo_ui::Ctx;
use crate::{Estado, Janela, LinhaPesoUi, PesoProjetoUi};

/// Estado local da tela "Peso do projeto" (não altera o projeto).
#[derive(Default)]
pub struct EstadoDoPesoProjeto {
    pub aberta: bool,
    pub mostrar_todos: bool,
    pub mensagem: String,
    /// Mapeamento do índice visível na lista Slint para o recurso do grupo.
    recursos_visiveis: Vec<Id<Recurso>>,
    /// Última chave espelhada `(versao_do_projeto, aberta, mostrar_todos)` para evitar trabalho
    /// repetido a cada redesenho.
    pub(crate) ultima_chave: Option<(u64, bool, bool)>,
}

/// Liga os callbacks do painel `PesoProjetoUi` ao estado da janela.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<PesoProjetoUi>();

    {
        let ctx = ctx.clone();
        ui.on_abrir_tela(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.peso_projeto.aberta = true;
                e.peso_projeto.mensagem.clear();
                e.peso_projeto.ultima_chave = None;
                espelhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_fechar(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.peso_projeto.aberta = false;
                e.peso_projeto.ultima_chave = None;
                espelhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_alternar_mostrar_todos(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.peso_projeto.mostrar_todos = !e.peso_projeto.mostrar_todos;
                e.peso_projeto.ultima_chave = None;
                espelhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_selecionar_bloco(move |indice| {
            ctx.com_estado_e_janela(|app, e| {
                if let Some(recurso) = e.peso_projeto.recurso_no_indice(indice) {
                    let peso = peso_do_projeto(&e.projeto.sessao);
                    if let Some(bloco) = peso.blocos.iter().find(|b| b.recurso == recurso) {
                        let qtd = e.projeto.sessao.selecionar_blocos(&bloco.objetos);
                        e.peso_projeto.mensagem = if qtd == 1 {
                            format!("Selecionado no projeto: {}", bloco.nome)
                        } else {
                            format!("Selecionadas {qtd} cópias de {} no projeto.", bloco.nome)
                        };
                        e.peso_projeto.aberta = false;
                        e.peso_projeto.ultima_chave = None;
                        crate::redesenhar(app, e);
                    }
                }
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_excluir_bloco(move |indice| {
            ctx.com_estado_e_janela(|app, e| {
                if let Some(recurso) = e.peso_projeto.recurso_no_indice(indice) {
                    let peso = peso_do_projeto(&e.projeto.sessao);
                    if let Some(bloco) = peso.blocos.iter().find(|b| b.recurso == recurso) {
                        let nome = bloco.nome.clone();
                        match e.projeto.sessao.excluir_blocos(&bloco.objetos) {
                            Ok(qtd) => {
                                e.peso_projeto.mensagem = if qtd == 1 {
                                    format!("Bloco «{nome}» excluído (Ctrl+Z desfaz).")
                                } else {
                                    format!("{qtd} cópias de «{nome}» excluídas (Ctrl+Z desfaz).")
                                };
                            }
                            Err(err) => {
                                e.peso_projeto.mensagem =
                                    format!("Não foi possível excluir «{nome}»: {err}");
                            }
                        }
                        e.peso_projeto.ultima_chave = None;
                        crate::redesenhar(app, e);
                    }
                }
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_simplificar_bloco(move |indice| {
            ctx.com_estado_e_janela(|app, e| {
                if let Some(recurso) = e.peso_projeto.recurso_no_indice(indice) {
                    crate::simplificacao_ui::abrir_para_recurso(app, e, recurso);
                }
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_reduzir_texturas(move |indice| {
            ctx.com_estado_e_janela(|app, e| {
                if let Some(recurso) = e.peso_projeto.recurso_no_indice(indice) {
                    // A redução roda em segundo plano (ver `trabalho_de_bloco`); uma por vez.
                    e.peso_projeto.mensagem =
                        match crate::trabalho_de_bloco::recusa_de_novo_trabalho(e) {
                            Some(recusa) => recusa.to_owned(),
                            None => match crate::trabalho_de_bloco::comecar_reducao(e, recurso) {
                                Ok(()) => {
                                    "Reduzindo texturas… (pode levar alguns segundos)".to_owned()
                                }
                                Err(erro) => format!("Não foi possível reduzir texturas: {erro}"),
                            },
                        };
                    e.peso_projeto.ultima_chave = None;
                    crate::redesenhar(app, e);
                }
            });
        });
    }
}

impl EstadoDoPesoProjeto {
    fn recurso_no_indice(&self, indice: i32) -> Option<Id<Recurso>> {
        let idx = usize::try_from(indice).ok()?;
        self.recursos_visiveis.get(idx).copied()
    }
}

/// Atualiza o aviso persistente da barra de status e, quando a tela está aberta, a lista de blocos.
pub fn espelhar(app: &Janela, e: &mut Estado) {
    let geracao = e.projeto.sessao.versao_do_projeto();
    let chave = (geracao, e.peso_projeto.aberta, e.peso_projeto.mostrar_todos);
    let ui = app.global::<PesoProjetoUi>();
    ui.set_aberta(e.peso_projeto.aberta);
    ui.set_mensagem(e.peso_projeto.mensagem.clone().into());
    ui.set_somente_leitura(e.projeto.sessao.somente_leitura());

    if e.peso_projeto.ultima_chave == Some(chave) {
        return;
    }

    let peso = peso_do_projeto(&e.projeto.sessao);
    espelhar_barra_status(&ui, &peso);

    if e.peso_projeto.aberta {
        espelhar_painel(&ui, &peso, &mut e.peso_projeto);
    }

    e.peso_projeto.ultima_chave = Some(chave);
}

fn espelhar_barra_status(ui: &PesoProjetoUi<'_>, peso: &PesoDoProjeto) {
    ui.set_aviso_status(peso.texto_aviso_status().unwrap_or_default().into());
    ui.set_resumo_status(
        format!(
            "Peso: cerca de {} MB",
            formatar_mb(peso.bytes_do_arquivo_estimado)
        )
        .into(),
    );
}

fn espelhar_painel(ui: &PesoProjetoUi<'_>, peso: &PesoDoProjeto, estado: &mut EstadoDoPesoProjeto) {
    ui.set_resumo_topo(peso.texto_resumo_topo().into());
    let fracao = (peso.percentual_do_teto / 100.0).clamp(0.0, 1.0) as f32;
    ui.set_fracao_barra(fracao);
    let faixa_cor = match peso.faixa {
        FaixaDePeso::Normal => 0,
        FaixaDePeso::Atencao => 1,
        FaixaDePeso::Excesso => 2,
    };
    ui.set_faixa_cor(faixa_cor);
    ui.set_percentual_texto(format!("{:.0}%", peso.percentual_do_teto).into());

    ui.set_moveis_rotulo(peso.moveis.rotulo.clone().into());
    ui.set_moveis_triangulos(triangulos_em_texto(peso.moveis.triangulos).into());
    ui.set_texto_originais(peso.texto_originais().unwrap_or_default().into());

    let total_blocos = peso.blocos.len();
    let limite = if estado.mostrar_todos {
        total_blocos
    } else {
        LIMITE_INICIAL_LISTA.min(total_blocos)
    };
    let tem_mais = total_blocos > LIMITE_INICIAL_LISTA && !estado.mostrar_todos;
    ui.set_total_blocos(total_blocos as i32);
    ui.set_mostrar_todos(estado.mostrar_todos);
    ui.set_tem_mais(tem_mais);
    ui.set_texto_mostrar_todos(
        if estado.mostrar_todos {
            format!("Mostrar só os {LIMITE_INICIAL_LISTA} mais pesados")
        } else {
            format!("Mostrar todos ({total_blocos})")
        }
        .into(),
    );

    estado.recursos_visiveis.clear();
    let mut linhas = Vec::with_capacity(limite);
    for bloco in peso.blocos.iter().take(limite) {
        estado.recursos_visiveis.push(bloco.recurso);
        linhas.push(LinhaPesoUi {
            nome: bloco.nome.clone().into(),
            triangulos: triangulos_em_texto(bloco.triangulos).into(),
            tamanho_mb: format!("{} MB", formatar_mb(bloco.bytes_malha)).into(),
            textura_mb: if bloco.bytes_textura > 0 {
                format!("Texturas: {} MB", formatar_mb(bloco.bytes_textura)).into()
            } else {
                "".into()
            },
            copias: if bloco.copias == 1 {
                "1 cópia".into()
            } else {
                format!("{} cópias", bloco.copias).into()
            },
            fora_do_desenho: bloco.fora_do_desenho,
            aviso_fora: if bloco.fora_do_desenho {
                PesoDoBloco::AVISO_FORA_DO_DESENHO.into()
            } else {
                "".into()
            },
            em_quarentena: bloco.em_quarentena,
            pode_reduzir_texturas: bloco.tem_textura_reduzivel,
        });
    }
    ui.set_linhas(ModelRc::from(Rc::new(VecModel::from(linhas))));
}

/// O desfecho da redução de texturas em segundo plano: grava (a sessão recusa se um bloco mudou
/// enquanto ela era calculada) e põe a mensagem no painel.
pub fn concluir_reducao(
    app: &Janela,
    e: &mut Estado,
    resultado: Result<(PedidoDeReducaoTexturas, VersaoReduzida), ErroQuarentena>,
) {
    e.peso_projeto.mensagem = match resultado
        .and_then(|(pedido, versao)| e.projeto.sessao.aplicar_reducao_de_texturas(pedido, versao))
    {
        Ok(res) => {
            let antes = formatar_mb(res.bytes_textura_antes);
            let depois = formatar_mb(res.bytes_textura_depois);
            format!(
                "Texturas reduzidas ({} {}): de {antes} MB para {depois} MB (Ctrl+Z desfaz).",
                res.texturas_reduzidas,
                if res.texturas_reduzidas == 1 {
                    "imagem"
                } else {
                    "imagens"
                }
            )
        }
        Err(err) => format!("Não foi possível reduzir texturas: {err}"),
    };
    e.peso_projeto.ultima_chave = None;
    crate::redesenhar(app, e);
}
