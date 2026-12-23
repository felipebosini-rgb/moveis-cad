//! O painel "Dados do escritório" (PR 9b, item 2): nome, arquiteto, registro, telefone, e-mail, site
//! e caminho do logotipo, gravados na configuração do usuário (fora do projeto). Aqui só se lê e se
//! escreve no painel; a limpeza dos espaços é do `editor` (`Sessao::escolher_dados_do_escritorio`), e
//! a gravação no disco é de `configuracao_disco`.

use std::path::{Path, PathBuf};

use editor::{Configuracao, DadosDoEscritorio};
use slint::ComponentHandle;

use crate::arquivo_ui::Ctx;
use crate::{DadosEscritorioUi, Estado, Janela, biblioteca_ui, configuracao_disco};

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
    {
        // O botão Escolher da pasta da biblioteca: o diálogo do sistema roda sem travar a janela (como o da
        // exportação); quem aperta de novo enquanto ele está aberto não abre outro.
        let ctx = ctx.clone();
        ui.on_escolher_pasta_biblioteca(move || {
            if ctx.ocupado.replace(true) {
                return;
            }
            let ctx2 = ctx.clone();
            let lancado = slint::spawn_local(async move {
                let pasta = escolher_pasta_da_biblioteca().await;
                ctx2.ocupado.set(false);
                if let Some(pasta) = pasta {
                    ctx2.com_estado_e_janela(|app, _| {
                        app.global::<DadosEscritorioUi>()
                            .set_biblioteca(pasta.to_string_lossy().into_owned().into());
                    });
                }
            });
            if lancado.is_err() {
                ctx.ocupado.set(false);
            }
        });
    }
}

/// O diálogo do sistema para escolher a pasta da biblioteca da empresa. Nas compilações de teste,
/// `AXIORDOS_TESTE_PASTA_DA_BIBLIOTECA` responde no lugar do diálogo (sob Xvfb ninguém clica).
async fn escolher_pasta_da_biblioteca() -> Option<PathBuf> {
    if cfg!(debug_assertions)
        && let Some(c) =
            std::env::var_os("AXIORDOS_TESTE_PASTA_DA_BIBLIOTECA").filter(|v| !v.is_empty())
    {
        return Some(PathBuf::from(c));
    }
    rfd::AsyncFileDialog::new()
        .set_title("Pasta da biblioteca da empresa")
        .pick_folder()
        .await
        .map(|p| p.path().to_path_buf())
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
    ui.set_biblioteca(
        configuracao
            .pasta_da_biblioteca()
            .unwrap_or_default()
            .into(),
    );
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

/// O aviso de quando não há arquivo de configuração: os dados valem só nesta sessão (R15 (b)).
const AVISO_SEM_ARQUIVO: &str = "Os dados não foram gravados no disco: o programa não tem onde guardar a configuração deste computador, então eles valem só até fechar o programa.";

/// Grava a configuração se há arquivo de configuração. `Ok(true)`: gravada. `Ok(false)`: sem arquivo, nada
/// foi para o disco. `Err`: o motivo do erro de disco.
fn gravar_no_disco(caminho: Option<&Path>, configuracao: &Configuracao) -> Result<bool, String> {
    match caminho {
        None => Ok(false),
        Some(caminho) => configuracao_disco::gravar(caminho, configuracao)
            .map(|()| true)
            .map_err(|erro| erro.to_string()),
    }
}

/// Grava os dados e fecha o painel. Um logotipo que não existe no computador não impede a gravação:
/// o painel fica aberto com o aviso, e o carimbo só deixa de desenhá-lo (ver o caderno).
fn gravar(app: &Janela, e: &mut Estado) {
    let dados = dados_da_tela(app);
    // A pasta da biblioteca vai junto (vazio = a padrão deste computador).
    let pasta = match crate::biblioteca_tela::pasta_digitada_valida(
        app.global::<DadosEscritorioUi>().get_biblioteca().as_str(),
    ) {
        Ok(pasta) => pasta,
        Err(motivo) => {
            // Caminho relativo: o painel fica aberto com o aviso, e nada é gravado.
            app.global::<DadosEscritorioUi>().set_aviso(motivo.into());
            return;
        }
    };
    e.projeto.sessao.escolher_pasta_da_biblioteca(pasta);
    let logotipo_faltando =
        !dados.logotipo.trim().is_empty() && !Path::new(dados.logotipo.trim()).is_file();
    let configuracao = e.projeto.sessao.escolher_dados_do_escritorio(dados).clone();
    let ui = app.global::<DadosEscritorioUi>();
    match gravar_no_disco(e.arquivo_de_configuracao.as_deref(), &configuracao) {
        Err(erro) => {
            ui.set_aviso(format!("Não foi possível gravar os dados do escritório: {erro}").into());
            return;
        }
        // R15 (b): sem arquivo de configuração, nada vai para o disco. O painel fica aberto, com o aviso.
        Ok(false) => {
            ui.set_aviso(AVISO_SEM_ARQUIVO.into());
            return;
        }
        Ok(true) => {}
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
    // A biblioteca passa a ser lida da pasta nova (a antiga pode estar fora do ar).
    biblioteca_ui::pasta_mudou(e);
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Uma pasta de teste só deste processo, apagada no fim.
    fn pasta_de_teste(nome: &str) -> std::path::PathBuf {
        let pasta = std::env::temp_dir().join(format!(
            "axiordos-teste-dados-escritorio-{nome}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).expect("pasta de teste");
        pasta
    }

    #[test]
    fn sem_arquivo_de_configuracao_nao_grava_nada() {
        let resultado = gravar_no_disco(None, &Configuracao::default());
        assert_eq!(resultado, Ok(false));
    }

    #[test]
    fn com_arquivo_de_configuracao_grava_no_disco() {
        let pasta = pasta_de_teste("grava");
        let caminho = pasta.join("configuracao.json");
        let resultado = gravar_no_disco(Some(&caminho), &Configuracao::default());
        assert_eq!(resultado, Ok(true));
        assert!(caminho.is_file(), "o arquivo foi escrito");
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn erro_de_disco_volta_com_o_motivo() {
        let pasta = pasta_de_teste("erro");
        // A "pasta" do arquivo é um arquivo comum: não dá para criá-la.
        let bloqueio = pasta.join("bloqueio");
        std::fs::write(&bloqueio, "x").expect("arquivo de bloqueio");
        let caminho = bloqueio.join("configuracao.json");
        let resultado = gravar_no_disco(Some(&caminho), &Configuracao::default());
        assert!(resultado.is_err(), "{resultado:?}");
        assert!(!resultado.unwrap_err().is_empty());
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
