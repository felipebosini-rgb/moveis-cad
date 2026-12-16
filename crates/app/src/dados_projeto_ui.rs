//! O painel "Dados do projeto" (PR 9b, item 3): nome, cliente, endereço e responsável técnico da obra,
//! que o carimbo das pranchas leva. Aqui só se lê e se escreve no painel; a gravação e o desfazer são
//! do `editor` (`Sessao::editar_dados_do_projeto`).

use editor::sessao::DadosDoProjeto;
use slint::ComponentHandle;

use crate::arquivo_ui::Ctx;
use crate::{DadosProjetoUi, Estado, Janela};

pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else {
        return;
    };
    let ui = app.global::<DadosProjetoUi>();
    {
        let ctx = ctx.clone();
        ui.on_abrir(move || {
            ctx.com_estado_e_janela(|app, e| {
                app.global::<DadosProjetoUi>().set_aviso("".into());
                espelhar(app, &e.projeto.sessao.dados_do_projeto());
                app.global::<DadosProjetoUi>().set_aberto(true);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_fechar(move || {
            ctx.com_estado_e_janela(|app, _| {
                app.global::<DadosProjetoUi>().set_aberto(false);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_gravar(move || {
            ctx.com_estado_e_janela(gravar);
        });
    }
}

/// Preenche o painel com os dados da obra.
pub fn espelhar(app: &Janela, dados: &DadosDoProjeto) {
    let ui = app.global::<DadosProjetoUi>();
    ui.set_nome(dados.nome.as_str().into());
    ui.set_cliente(dados.cliente.as_str().into());
    ui.set_endereco(dados.endereco.as_str().into());
    ui.set_responsavel(dados.responsavel.as_str().into());
}

/// Grava o que está no painel. Com erro (nome vazio, projeto só de leitura), o painel fica aberto com a
/// mensagem; com certo, fecha e diz na barra de mensagens.
fn gravar(app: &Janela, e: &mut Estado) {
    let ui = app.global::<DadosProjetoUi>();
    let dados = DadosDoProjeto {
        nome: ui.get_nome().to_string(),
        cliente: ui.get_cliente().to_string(),
        endereco: ui.get_endereco().to_string(),
        responsavel: ui.get_responsavel().to_string(),
    };
    match e.projeto.sessao.editar_dados_do_projeto(dados) {
        Ok(()) => {
            ui.set_aviso("".into());
            ui.set_aberto(false);
        }
        Err(erro) => ui.set_aviso(erro.into()),
    }
}
