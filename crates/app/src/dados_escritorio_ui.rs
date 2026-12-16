//! O painel "Dados do escritório" (PR 9b, item 2): nome, arquiteto, registro, telefone, e-mail, site
//! e caminho do logotipo, gravados na configuração do usuário (fora do projeto). Aqui só se lê e se
//! escreve no painel; a limpeza dos espaços é do `editor` (`Sessao::escolher_dados_do_escritorio`), e
//! a gravação no disco é de `configuracao_disco`.

use std::path::Path;

use editor::{Configuracao, DadosDoEscritorio};
use slint::ComponentHandle;

use crate::arquivo_ui::Ctx;
use crate::{DadosEscritorioUi, Estado, Janela, configuracao_disco};

pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else {
        return;
    };
    let ui = app.global::<DadosEscritorioUi>();
    {
        let ctx = ctx.clone();
        ui.on_abrir(move || {
            ctx.com_estado_e_janela(|app, e| {
                app.global::<DadosEscritorioUi>().set_aviso("".into());
                espelhar(app, e.projeto.sessao.configuracao());
                app.global::<DadosEscritorioUi>().set_aberto(true);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_fechar(move || {
            ctx.com_estado_e_janela(|app, _| {
                app.global::<DadosEscritorioUi>().set_aberto(false);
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

/// Preenche o painel com os dados do escritório da configuração.
pub fn espelhar(app: &Janela, configuracao: &Configuracao) {
    let ui = app.global::<DadosEscritorioUi>();
    let d = configuracao.dados_do_escritorio();
    ui.set_nome(d.nome.as_str().into());
    ui.set_arquiteto(d.arquiteto.as_str().into());
    ui.set_registro(d.registro.as_str().into());
    ui.set_telefone(d.telefone.as_str().into());
    ui.set_email(d.email.as_str().into());
    ui.set_site(d.site.as_str().into());
    ui.set_logotipo(d.logotipo.as_str().into());
}

/// Os dados que estão no painel, como a pessoa os digitou.
fn dados_da_tela(app: &Janela) -> DadosDoEscritorio {
    let ui = app.global::<DadosEscritorioUi>();
    DadosDoEscritorio {
        nome: ui.get_nome().to_string(),
        arquiteto: ui.get_arquiteto().to_string(),
        registro: ui.get_registro().to_string(),
        telefone: ui.get_telefone().to_string(),
        email: ui.get_email().to_string(),
        site: ui.get_site().to_string(),
        logotipo: ui.get_logotipo().to_string(),
    }
}

/// Grava os dados e fecha o painel. Um logotipo que não existe no computador não impede a gravação:
/// o painel fica aberto com o aviso, e o carimbo só deixa de desenhá-lo (ver o caderno).
fn gravar(app: &Janela, e: &mut Estado) {
    let dados = dados_da_tela(app);
    let logotipo_faltando =
        !dados.logotipo.trim().is_empty() && !Path::new(dados.logotipo.trim()).is_file();
    let configuracao = e.projeto.sessao.escolher_dados_do_escritorio(dados).clone();
    let ui = app.global::<DadosEscritorioUi>();
    if let Some(caminho) = &e.arquivo_de_configuracao
        && let Err(erro) = configuracao_disco::gravar(caminho, &configuracao)
    {
        ui.set_aviso(format!("Não foi possível gravar os dados do escritório: {erro}").into());
        return;
    }
    if logotipo_faltando {
        ui.set_aviso(
            "O logotipo não foi encontrado neste computador: os dados foram gravados, mas o logotipo não sai no carimbo até o caminho existir."
                .into(),
        );
        return;
    }
    ui.set_aberto(false);
    e.projeto
        .sessao
        .definir_mensagem("Dados do escritório gravados.".to_owned());
}
