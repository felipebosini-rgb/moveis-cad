//! Painel "Blocos com problema" (etapa Q6): liga a global Slint `QuarentenaUi` às operações
//! transacionais de quarentena, correção, liberação, troca de recurso, exclusão e luminária B14 da
//! [`editor::Sessao`].

use editor::{
    CalculoCorrecaoBloco, ErroQuarentena, ItemBlocoComProblema, ResultadoCorrecaoBloco, Sessao,
    TEXTO_CONFIRMACAO_LIBERAR,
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
                if let Some(aviso) = crate::peso_projeto_ui::aviso_de_recusa(
                    &e.projeto.sessao,
                    &[id],
                    "Não foi possível corrigir: ",
                ) {
                    app.global::<QuarentenaUi>().set_aviso(aviso.into());
                    concluir(app, e);
                    return;
                }
                // O cálculo roda em segundo plano (ver `trabalho_de_bloco`): o painel mostra que
                // trabalha, e a mesma correção não começa duas vezes.
                let aviso = match crate::trabalho_de_bloco::recusa_de_novo_trabalho(e) {
                    Some(recusa) => recusa.to_owned(),
                    None => {
                        let nome = e
                            .projeto
                            .sessao
                            .projeto()
                            .obter(id)
                            .map(|o| o.nome.clone())
                            .unwrap_or_default();
                        match crate::trabalho_de_bloco::comecar_correcao(e, id) {
                            Ok(()) => format!("Corrigindo {nome}… (pode levar alguns segundos)"),
                            Err(erro) => format!("Não foi possível corrigir: {erro}"),
                        }
                    }
                };
                app.global::<QuarentenaUi>().set_aviso(aviso.into());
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
                // A pergunta vem antes de abrir a escolha de arquivo.
                if let Some(aviso) = crate::peso_projeto_ui::aviso_de_recusa(
                    &e.projeto.sessao,
                    &[id],
                    "Não foi possível trocar: ",
                ) {
                    app.global::<QuarentenaUi>().set_aviso(aviso.into());
                    concluir(app, e);
                    return;
                }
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
                // Sem pergunta prévia: a referência recusa no `excluir_bloco`, com o texto dele.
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

/// O desfecho do Corrigir em segundo plano: grava a correção calculada (a sessão recusa se o bloco
/// mudou enquanto ela era calculada) e põe o aviso no painel.
pub fn concluir_correcao(
    app: &Janela,
    e: &mut Estado,
    resultado: Result<CalculoCorrecaoBloco, ErroQuarentena>,
) {
    let aviso = match resultado {
        Ok(CalculoCorrecaoBloco::Resultado(resultado)) => aviso_do_resultado(resultado),
        Ok(CalculoCorrecaoBloco::Pronto(saida)) => {
            match e.projeto.sessao.aplicar_correcao_bloco(*saida) {
                Ok(resultado) => aviso_do_resultado(resultado),
                Err(err) => format!("Não foi possível corrigir: {err}"),
            }
        }
        Err(err) => format!("Não foi possível corrigir: {err}"),
    };
    app.global::<QuarentenaUi>().set_aviso(aviso.into());
    concluir(app, e);
}

/// O aviso do painel para o resultado de uma correção.
pub fn aviso_do_resultado(resultado: ResultadoCorrecaoBloco) -> String {
    match resultado {
        ResultadoCorrecaoBloco::Corrigido { correcoes, .. } => {
            format!("Bloco corrigido ({correcoes} correção(ões) aplicada(s)).")
        }
        ResultadoCorrecaoBloco::SobrouBloqueante { mensagem, .. } => mensagem,
        ResultadoCorrecaoBloco::NadaParaCorrigir => {
            "Nenhuma correção automática disponível para este bloco.".to_owned()
        }
    }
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
        // A seleção de verdade (a do 3D e a das bandejas). A mensagem do bloco isolado vem depois,
        // para não ser trocada pela de "Selecionado".
        self.selecionar_blocos(&[id]);
        if let Some(aviso) = self.texto_bloco_isolado(id) {
            self.definir_mensagem(aviso);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use editor::{Item, Sessao};
    use modelo::{Ambiente, ObjetoMalha, Projeto, Recurso};

    /// "Selecionar" no painel "Blocos com problema" põe o bloco na seleção (antes não fazia nada).
    #[test]
    fn selecionar_bloco_do_painel_entra_na_selecao() {
        let mut projeto = Projeto::novo("Selecionar");
        let id = projeto
            .transacao("bloco isolado", |tx| {
                let ambiente = tx.inserir(Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                    codigo: 1,
                });
                let recurso = tx.inserir(Recurso {
                    hash: "a".repeat(64),
                    extensao: "glb".into(),
                    nome_original: "bloco.glb".into(),
                });
                Ok(tx.inserir(ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    ambiente,
                    recurso,
                    nome: "Bloco".into(),
                    posicao: modelo::Transformacao::identidade(),
                    dicas: None,
                    etiquetas: vec![],
                    partes_ocultas: vec![],
                    mm_por_unidade: None,
                    impressoes_das_partes: vec![],
                    quarentena: Some(modelo::Quarentena {
                        codigos: vec!["B01".into()],
                    }),
                    partes_em_quarentena: vec![],
                    impressoes_das_partes_em_quarentena: vec![],
                    liberado_pela_pessoa: false,
                    recurso_original: None,
                    arquivo_original: None,
                    laudo: None,
                }))
            })
            .expect("transação")
            .0;
        let mut sessao = Sessao::com_projeto(projeto);
        sessao.selecionar_bloco(id);
        assert!(sessao.selecao().contem(Item::Decoracao(id)));
    }

    /// O aviso do Corrigir diz o que aconteceu: corrigido (com a contagem), não deu, ou nada a fazer.
    #[test]
    fn aviso_do_corrigir_diz_o_que_aconteceu() {
        assert_eq!(
            aviso_do_resultado(ResultadoCorrecaoBloco::Corrigido {
                correcoes: 2,
                saiu_da_quarentena: true,
            }),
            "Bloco corrigido (2 correção(ões) aplicada(s))."
        );
        assert_eq!(
            aviso_do_resultado(ResultadoCorrecaoBloco::SobrouBloqueante {
                codigos: vec!["B01".into()],
                mensagem: "Não foi possível corrigir X automaticamente.".into(),
            }),
            "Não foi possível corrigir X automaticamente."
        );
        assert_eq!(
            aviso_do_resultado(ResultadoCorrecaoBloco::NadaParaCorrigir),
            "Nenhuma correção automática disponível para este bloco."
        );
    }

    use editor::DadosDaRemessa;
    use importador::recursos::SemRecursos;

    const CUBO: &str = "o Cubo\n\
        v 0 0 0\nv 300 0 0\nv 300 300 0\nv 0 300 0\n\
        v 0 0 300\nv 300 0 300\nv 300 300 300\nv 0 300 300\n\
        f 1 2 3 4\nf 5 8 7 6\nf 1 5 6 2\nf 2 6 7 3\nf 3 7 8 4\nf 4 8 5 1\n";
    const CAIXA: &str = "o Caixa\n\
        v 0 0 0\nv 100 0 0\nv 100 100 0\nv 0 100 0\n\
        v 0 0 100\nv 100 0 100\nv 100 100 100\nv 0 100 100\n\
        f 1 2 3 4\nf 5 8 7 6\nf 1 5 6 2\nf 2 6 7 3\nf 3 7 8 4\nf 4 8 5 1\n";

    /// Uma sessão com a remessa do arquiteto (a referência) e uma decoração comum. Volta as malhas.
    fn sessao_com_referencia_e_comum() -> (Sessao, Id<ObjetoMalha>, Id<ObjetoMalha>) {
        let mut s = Sessao::nova();
        let imp = s
            .preparar_importacao(CUBO.as_bytes(), "arquiteto.obj", &SemRecursos)
            .expect("preparar");
        let feito = s
            .confirmar_importacao_do_arquiteto(
                &imp,
                &DadosDaRemessa {
                    data: "2026-12-31".into(),
                    de_quem: "Escritório Exemplo".into(),
                    observacao: String::new(),
                },
            )
            .expect("importar do arquiteto");
        let remessa = feito.remessa.expect("remessa criada");
        let referencia = s
            .projeto()
            .remessas()
            .obter(remessa)
            .expect("remessa")
            .malha
            .expect("malha");
        let comum = s
            .importar_decoracao(CAIXA.as_bytes(), "caixa.obj", &SemRecursos)
            .expect("decoração comum");
        (s, referencia, comum)
    }

    const TEXTO: &str = "este é o modelo do arquiteto, e a conferência depende dele como chegou. Peça ao arquiteto um arquivo novo e importe de novo.";

    #[test]
    fn trocar_corrigir_e_excluir_recusam_a_referencia_com_o_prefixo_da_tela() {
        let (s, referencia, comum) = sessao_com_referencia_e_comum();
        assert_eq!(
            crate::peso_projeto_ui::aviso_de_recusa(&s, &[referencia], "Não foi possível trocar: "),
            Some(format!("Não foi possível trocar: {TEXTO}"))
        );
        assert!(
            crate::peso_projeto_ui::aviso_de_recusa(
                &s,
                &[referencia],
                "Não foi possível corrigir: "
            )
            .is_some()
        );
        assert!(
            crate::peso_projeto_ui::aviso_de_recusa(
                &s,
                &[referencia],
                "Não foi possível excluir: "
            )
            .is_some()
        );
        assert_eq!(
            crate::peso_projeto_ui::aviso_de_recusa(&s, &[comum], "Não foi possível trocar: "),
            None
        );
    }

    #[test]
    fn trocar_pergunta_antes_de_abrir_a_escolha_de_arquivo() {
        let fonte = include_str!("quarentena_ui.rs");
        let inicio = fonte.find("ui.on_trocar(").expect("callback");
        let corpo = &fonte[inicio..];
        let corpo = &corpo[..corpo.find("ui.on_excluir(").expect("o próximo callback")];
        let pergunta = corpo.find("aviso_de_recusa(").expect("a pergunta");
        let abre = corpo.find("abrir_para_troca(").expect("abre a escolha");
        assert!(
            pergunta < abre,
            "a pergunta vem antes da escolha de arquivo"
        );
    }
}
