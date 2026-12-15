//! As saídas do Modo Arquitetura pela janela (B4): gerar o caderno de pranchas do modelo, exportar
//! os quantitativos e exportar o IFC4. A conta mora no `editor` (`Sessao::gerar_caderno_arquitetura`,
//! `exportar_quantitativos`, `exportar_ifc`); aqui ficam a tela (perfil, autor e escritório), a
//! pasta de destino (o diálogo do sistema, sem travar a janela) e as mensagens. A tela fica em
//! `ui/saidas_arquitetura.slint`.

use std::path::Path;

use editor::sessao::{perfis_de_ifc, perfis_de_quantitativos};
use ifc::PerfilIfc;
use quantitativos::PerfilQuantitativos;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::arquivo_ui::Ctx;
use crate::{
    Estado, Janela, SaidasArquitetura, configuracao_disco, exportacao_ui, redesenhar, sincronizar,
};

/// Qual saída a tela gera.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saida {
    Quantitativos,
    Ifc,
}

/// A tela aberta: a saída, o perfil escolhido (índice na lista de fábrica) e, no IFC, o autor e o
/// escritório que vão no cabeçalho do arquivo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TelaSaidas {
    pub saida: Saida,
    pub perfil: usize,
    pub autor: String,
    pub escritorio: String,
    pub mensagem: String,
}

impl TelaSaidas {
    /// Uma tela nova: o primeiro perfil de fábrica. No IFC, autor e escritório vêm preenchidos com
    /// o padrão do perfil, para a pessoa ver e trocar.
    pub fn nova(saida: Saida) -> Self {
        let (autor, escritorio) = match saida {
            Saida::Quantitativos => (String::new(), String::new()),
            Saida::Ifc => {
                let padrao = perfis_de_ifc().swap_remove(0).autoria;
                (padrao.autor, padrao.organizacao)
            }
        };
        Self {
            saida,
            perfil: 0,
            autor,
            escritorio,
            mensagem: String::new(),
        }
    }

    /// Os nomes dos perfis desta saída, na ordem da lista de fábrica.
    pub fn nomes_dos_perfis(&self) -> Vec<String> {
        match self.saida {
            Saida::Quantitativos => perfis_de_quantitativos()
                .iter()
                .map(|p| p.identificacao.nome.clone())
                .collect(),
            Saida::Ifc => perfis_de_ifc()
                .iter()
                .map(|p| p.identificacao.nome.clone())
                .collect(),
        }
    }

    /// O perfil de quantitativos escolhido (o índice é limitado à lista).
    pub fn perfil_de_quantitativos(&self) -> PerfilQuantitativos {
        let mut perfis = perfis_de_quantitativos();
        let i = self.perfil.min(perfis.len().saturating_sub(1));
        perfis.swap_remove(i)
    }

    /// O perfil de IFC escolhido, com o autor e o escritório da tela.
    pub fn perfil_de_ifc(&self) -> PerfilIfc {
        let mut perfis = perfis_de_ifc();
        let i = self.perfil.min(perfis.len().saturating_sub(1));
        let mut perfil = perfis.swap_remove(i);
        // Campo em branco mantém o padrão do perfil: o validador do IFC recusa autor vazio.
        if !self.autor.trim().is_empty() {
            perfil.autoria.autor = self.autor.clone();
        }
        if !self.escritorio.trim().is_empty() {
            perfil.autoria.organizacao = self.escritorio.clone();
        }
        perfil
    }

    fn titulo(&self) -> &'static str {
        match self.saida {
            Saida::Quantitativos => "Exportar quantitativos",
            Saida::Ifc => "Exportar IFC4",
        }
    }

    fn descricao(&self) -> &'static str {
        match self.saida {
            Saida::Quantitativos => {
                "Gera as tabelas de áreas, acabamentos e esquadrias conforme o perfil, em uma \
                 pasta nova (CSV e planilha)."
            }
            Saida::Ifc => {
                "Gera o arquivo IFC4 do projeto para o arquiteto conferir no modelo dele. Autor e \
                 escritório vão no cabeçalho do arquivo."
            }
        }
    }
}

/// O que a janela guarda das saídas: a tela aberta, se houver.
#[derive(Default)]
pub struct EstadoSaidas {
    pub tela: Option<TelaSaidas>,
}

/// Abre a tela de uma saída, com o perfil de fábrica padrão.
fn abrir(app: &Janela, e: &mut Estado, saida: Saida) {
    e.saidas.tela = Some(TelaSaidas::nova(saida));
    espelhar(app, e);
    // A lista de perfis muda só ao abrir a tela: trocá-la a cada tecla zeraria a escolha do combo.
    if let Some(tela) = e.saidas.tela.as_ref() {
        let nomes: Vec<SharedString> = tela
            .nomes_dos_perfis()
            .into_iter()
            .map(SharedString::from)
            .collect();
        app.global::<SaidasArquitetura>()
            .set_perfis(ModelRc::new(VecModel::from(nomes)));
    }
    redesenhar(app, e);
}

/// Fecha a tela sem exportar nada.
fn fechar(app: &Janela, e: &mut Estado) {
    e.saidas.tela = None;
    espelhar(app, e);
    redesenhar(app, e);
}

/// Gera o caderno de pranchas do modelo (o caderno.json da configuração, se houver, ou o padrão).
fn gerar_caderno(app: &Janela, e: &mut Estado) {
    let opcoes = configuracao_disco::pasta_de_configuracao()
        .map(|dir| cad2d::caderno::caminho_padrao(&dir))
        .and_then(|caminho| cad2d::caderno::carregar_opcoes(&caminho).ok())
        .unwrap_or_default();
    match e.projeto.sessao.gerar_caderno_arquitetura(&opcoes) {
        Ok(resultado) => {
            let pendencias = resultado.pendencias.len();
            let mut mensagem = format!(
                "Caderno gerado: {} prancha(s) nova(s), {} preservada(s).",
                resultado.pranchas_criadas.len(),
                resultado.pranchas_preservadas.len()
            );
            // R12: as de uma versão anterior do caderno ficam ao lado, e a tela avisa.
            mensagem.push_str(&editor::aviso_de_versao_anterior(
                resultado.pranchas_de_versao_anterior.len(),
            ));
            if pendencias > 0 {
                mensagem.push_str(&format!(" Há {pendencias} pendência(s) para conferir."));
            }
            // R4: os avisos da geração (escala que desceu, paginação sem módulo) não são pendência,
            // mas a pessoa precisa vê-los.
            for aviso in &resultado.avisos {
                mensagem.push_str(&format!(" Aviso: {aviso}"));
            }
            e.projeto.sessao.definir_mensagem(mensagem);
        }
        Err(erro) => {
            e.projeto
                .sessao
                .definir_mensagem(format!("Caderno não gerado: {erro}"));
        }
    }
    sincronizar(app, e);
    redesenhar(app, e);
}

/// Escolhe o perfil da tela (o índice vem do combo).
fn escolher_perfil(app: &Janela, e: &mut Estado, indice: usize) {
    if let Some(tela) = e.saidas.tela.as_mut() {
        tela.perfil = indice;
        tela.mensagem.clear();
    }
    espelhar(app, e);
}

/// Troca o autor ou o escritório (só valem para o IFC).
fn editar(app: &Janela, e: &mut Estado, autor: Option<String>, escritorio: Option<String>) {
    if let Some(tela) = e.saidas.tela.as_mut() {
        if let Some(a) = autor {
            tela.autor = a;
        }
        if let Some(o) = escritorio {
            tela.escritorio = o;
        }
    }
    espelhar(app, e);
}

/// Grava a saída na pasta escolhida: uma pasta nova dentro dela. A mensagem da tela diz onde saiu
/// ou por que não saiu.
fn exportar(app: &Janela, e: &mut Estado, destino: &Path) {
    let Some(tela) = e.saidas.tela.as_mut() else {
        return;
    };
    let resultado = match tela.saida {
        Saida::Quantitativos => {
            let perfil = tela.perfil_de_quantitativos();
            e.projeto.sessao.exportar_quantitativos(
                &perfil,
                destino,
                &exportacao_ui::data_da_exportacao(),
            )
        }
        Saida::Ifc => {
            let perfil = tela.perfil_de_ifc();
            let agora = chrono::Utc::now().timestamp();
            e.projeto.sessao.exportar_ifc(&perfil, agora, destino)
        }
    };
    tela.mensagem = match resultado {
        Ok(pasta) => format!("Exportado em {}", pasta.display()),
        Err(erro) => format!("Não foi exportado: {erro}"),
    };
    espelhar(app, e);
}

/// Manda o estado das saídas para a tela.
fn espelhar(app: &Janela, e: &Estado) {
    let ui = app.global::<SaidasArquitetura>();
    let Some(tela) = e.saidas.tela.as_ref() else {
        ui.set_aberta(false);
        return;
    };
    ui.set_aberta(true);
    ui.set_tipo(match tela.saida {
        Saida::Quantitativos => 0,
        Saida::Ifc => 1,
    });
    ui.set_titulo(SharedString::from(tela.titulo()));
    ui.set_descricao(SharedString::from(tela.descricao()));
    ui.set_perfil(i32::try_from(tela.perfil).unwrap_or(0));
    ui.set_autor(SharedString::from(tela.autor.as_str()));
    ui.set_escritorio(SharedString::from(tela.escritorio.as_str()));
    ui.set_mensagem(SharedString::from(tela.mensagem.as_str()));
    // Exportar só lê o projeto, então vale também em modo somente leitura (o caderno é que não
    // roda ali, e o menu já o desabilita).
    ui.set_pode_gerar(true);
}

/// Pede a pasta de destino ao sistema, sem travar a janela (o mesmo diálogo da exportação para
/// fabricação). Nas compilações de teste, `AXIORDOS_TESTE_PASTA` responde no lugar do diálogo.
async fn escolher_destino() -> Option<std::path::PathBuf> {
    if cfg!(debug_assertions)
        && let Some(c) = std::env::var_os("AXIORDOS_TESTE_PASTA").filter(|v| !v.is_empty())
    {
        return Some(std::path::PathBuf::from(c));
    }
    rfd::AsyncFileDialog::new()
        .set_title("Pasta onde gravar a exportação")
        .pick_folder()
        .await
        .map(|p| p.path().to_path_buf())
}

/// Liga os callbacks da global `SaidasArquitetura` (a tela fica em `ui/saidas_arquitetura.slint`).
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else {
        return;
    };
    let g = app.global::<SaidasArquitetura>();

    {
        let ctx = ctx.clone();
        g.on_abrir_quantitativos(move || {
            ctx.com_estado_e_janela(|app, e| abrir(app, e, Saida::Quantitativos));
        });
    }
    {
        let ctx = ctx.clone();
        g.on_abrir_ifc(move || {
            ctx.com_estado_e_janela(|app, e| abrir(app, e, Saida::Ifc));
        });
    }
    {
        let ctx = ctx.clone();
        g.on_gerar_caderno(move || {
            ctx.com_estado_e_janela(gerar_caderno);
        });
    }
    {
        let ctx = ctx.clone();
        g.on_escolher_perfil(move |i| {
            let indice = usize::try_from(i).unwrap_or(0);
            ctx.com_estado_e_janela(|app, e| escolher_perfil(app, e, indice));
        });
    }
    {
        let ctx = ctx.clone();
        g.on_editar_autor(move |t| {
            ctx.com_estado_e_janela(|app, e| editar(app, e, Some(t.to_string()), None));
        });
    }
    {
        let ctx = ctx.clone();
        g.on_editar_escritorio(move |t| {
            ctx.com_estado_e_janela(|app, e| editar(app, e, None, Some(t.to_string())));
        });
    }
    {
        let ctx = ctx.clone();
        g.on_fechar(move || {
            ctx.com_estado_e_janela(fechar);
        });
    }
    {
        let ctx = ctx.clone();
        g.on_gerar(move || {
            if ctx.ocupado.replace(true) {
                return;
            }
            let ctx2 = ctx.clone();
            let lancado = slint::spawn_local(async move {
                let destino = escolher_destino().await;
                ctx2.ocupado.set(false);
                if let Some(destino) = destino {
                    ctx2.com_estado_e_janela(|app, e| exportar(app, e, &destino));
                }
            });
            if lancado.is_err() {
                ctx.ocupado.set(false);
            }
        });
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tela_nova_comeca_no_perfil_de_fabrica() {
        let tela = TelaSaidas::nova(Saida::Quantitativos);
        assert_eq!(tela.perfil, 0);
        assert!(!tela.nomes_dos_perfis().is_empty());
        assert_eq!(tela.titulo(), "Exportar quantitativos");
    }

    #[test]
    fn ifc_leva_autor_e_escritorio_para_o_perfil() {
        let tela = TelaSaidas {
            saida: Saida::Ifc,
            perfil: 0,
            autor: "Arquiteta".into(),
            escritorio: "Escritorio".into(),
            mensagem: String::new(),
        };
        let perfil = tela.perfil_de_ifc();
        assert_eq!(perfil.autoria.autor, "Arquiteta");
        assert_eq!(perfil.autoria.organizacao, "Escritorio");
    }

    #[test]
    fn ifc_novo_e_em_branco_exportam_com_perfil_valido() {
        // O validador do IFC recusa autor ou escritório vazios: a tela começa com o padrão, e
        // campo em branco não sobrescreve o padrão.
        let nova = TelaSaidas::nova(Saida::Ifc);
        assert!(nova.perfil_de_ifc().validar().is_empty());
        let em_branco = TelaSaidas {
            autor: "  ".into(),
            escritorio: String::new(),
            ..nova
        };
        assert!(em_branco.perfil_de_ifc().validar().is_empty());
    }

    #[test]
    fn perfil_fora_da_lista_cai_no_ultimo() {
        let tela = TelaSaidas {
            perfil: 99,
            ..TelaSaidas::nova(Saida::Quantitativos)
        };
        let n = perfis_de_quantitativos().len();
        assert_eq!(
            tela.perfil_de_quantitativos().identificacao.nome,
            perfis_de_quantitativos()[n - 1].identificacao.nome
        );
    }
}
