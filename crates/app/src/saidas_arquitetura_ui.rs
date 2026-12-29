//! As saídas do Modo Arquitetura pela janela (B4): o caderno de pranchas do modelo, a exportação dos
//! quantitativos e a exportação do IFC4. A conta mora no `editor` (`Sessao::gerar_caderno_arquitetura`,
//! `previa_do_caderno`, `exportar_quantitativos`, `exportar_ifc`); aqui ficam as telas, a pasta de
//! destino (o diálogo do sistema, sem travar a janela) e as mensagens. As telas ficam em
//! `ui/saidas_arquitetura.slint`.
//!
//! O caderno (PR 9b, item 5) abre uma tela com a escala e a folha de cada tipo de vista (`Automático`
//! ou um valor fixo), a FASE do carimbo e a prévia das pranchas que saem, sem mudar o projeto. Aplicar
//! grava o `caderno.json` (a escolha fica para a próxima vez) e gera o caderno.

use std::path::Path;

use cad2d::caderno::{self, ConfigDaVista, EscalaPedida, FolhaPedida, OpcoesDoCaderno};
use editor::sessao::{perfis_de_ifc, perfis_de_quantitativos};
use editor::{LinhaDaPrevia, PreviaDoCaderno, Sessao};
use ifc::PerfilIfc;
use modelo::FormatoDaPrancha;
use quantitativos::PerfilQuantitativos;
use slint::{ComponentHandle, ModelRc, SharedString, TimerMode, VecModel};

use crate::arquivo_ui::Ctx;
use crate::{
    Estado, Janela, SaidasArquitetura, configuracao_disco, exportacao_ui, redesenhar, sincronizar,
};

/// Qual saída a tela gera.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saida {
    Quantitativos,
    Ifc,
    Caderno,
}

/// Os tipos de vista na ordem dos seletores da tela do caderno.
pub const TIPOS_DA_TELA: [&str; 6] = [
    "Plantas",
    "Cortes",
    "Fachadas",
    "Cobertura",
    "Situação",
    "Elevações dos molhados",
];

/// As fases sugeridas na tela do caderno (texto livre: a pessoa pode digitar outra).
pub const FASES_SUGERIDAS: [&str; 4] = [
    "Estudo preliminar",
    "Anteprojeto",
    "Projeto legal",
    // A grafia do padrão do caderno (R2 e R12 da revisão do PR 144): a mesma de `FASE_PADRAO_CADERNO`.
    "Projeto Executivo",
];

/// A tela aberta: a saída, o perfil escolhido (índice na lista de fábrica) e, no IFC, o autor e o
/// escritório que vão no cabeçalho do arquivo. No caderno, as opções (escala, folha e fase) e a prévia.
#[derive(Clone, Debug, PartialEq)]
pub struct TelaSaidas {
    pub saida: Saida,
    pub perfil: usize,
    pub autor: String,
    pub escritorio: String,
    pub mensagem: String,
    /// As opções do caderno que a tela edita (só o caderno usa).
    pub opcoes: OpcoesDoCaderno,
    /// A prévia das pranchas com as opções da tela (só o caderno usa).
    pub previa: PreviaDoCaderno,
}

impl TelaSaidas {
    /// Uma tela nova: o primeiro perfil de fábrica. No IFC, autor e escritório vêm preenchidos com
    /// o padrão do perfil, para a pessoa ver e trocar.
    pub fn nova(saida: Saida) -> Self {
        let (autor, escritorio) = match saida {
            Saida::Quantitativos | Saida::Caderno => (String::new(), String::new()),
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
            opcoes: OpcoesDoCaderno::default(),
            previa: PreviaDoCaderno::default(),
        }
    }

    /// A tela do caderno com estas opções (a prévia vem depois, com o projeto).
    pub fn caderno(opcoes: OpcoesDoCaderno) -> Self {
        Self {
            saida: Saida::Caderno,
            opcoes,
            ..Self::nova(Saida::Caderno)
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
            Saida::Caderno => Vec::new(),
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
            Saida::Caderno => "Caderno de pranchas",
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
            Saida::Caderno => {
                "Escolha a escala e a folha de cada tipo de vista (Automático segue a regra do \
                 caderno). A prévia mostra as pranchas que saem; nada muda no projeto até Aplicar. A opção de dados e TV vale para o projeto na hora."
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Caderno: escala, folha e fase (lógica pura, sem a tela)
// ---------------------------------------------------------------------------------------------

/// A configuração de cada tipo de vista, na ordem de [`TIPOS_DA_TELA`].
fn configs(opcoes: &OpcoesDoCaderno) -> [ConfigDaVista; 6] {
    let v = &opcoes.vistas;
    [
        v.planta,
        v.corte,
        v.fachada,
        v.cobertura,
        v.situacao,
        v.elevacao,
    ]
}

/// A configuração do tipo `tipo` (índice em [`TIPOS_DA_TELA`]); `None` se o índice não existe.
fn config_do_tipo(opcoes: &mut OpcoesDoCaderno, tipo: usize) -> Option<&mut ConfigDaVista> {
    let v = &mut opcoes.vistas;
    match tipo {
        0 => Some(&mut v.planta),
        1 => Some(&mut v.corte),
        2 => Some(&mut v.fachada),
        3 => Some(&mut v.cobertura),
        4 => Some(&mut v.situacao),
        5 => Some(&mut v.elevacao),
        _ => None,
    }
}

/// Os denominadores do seletor de escala: os do escritório mais os fixos que já estão em uso (para
/// o seletor mostrar o que está na configuração), em ordem, sem repetir.
pub fn denominadores_da_tela(opcoes: &OpcoesDoCaderno) -> Vec<u32> {
    let mut lista = opcoes.escalas_do_escritorio.clone();
    for c in configs(opcoes) {
        if let EscalaPedida::Fixa(d) = c.escala {
            lista.push(d);
        }
    }
    lista.sort_unstable();
    lista.dedup();
    lista
}

/// As folhas do seletor de folha: as do escritório mais as fixas em uso, sem repetir.
pub fn folhas_da_tela(opcoes: &OpcoesDoCaderno) -> Vec<FormatoDaPrancha> {
    let mut lista = opcoes.folhas_do_escritorio.clone();
    for c in configs(opcoes) {
        if let FolhaPedida::Fixa(f) = c.folha
            && !lista.contains(&f)
        {
            lista.push(f);
        }
    }
    lista
}

/// Os textos do seletor de escala: `Automático` e depois `1:50`...
pub fn opcoes_de_escala(opcoes: &OpcoesDoCaderno) -> Vec<String> {
    std::iter::once("Automático".to_owned())
        .chain(
            denominadores_da_tela(opcoes)
                .into_iter()
                .map(|d| format!("1:{d}")),
        )
        .collect()
}

/// Os textos do seletor de folha: `Automática` e depois os formatos (`A3 paisagem`...).
pub fn opcoes_de_folha(opcoes: &OpcoesDoCaderno) -> Vec<String> {
    std::iter::once("Automática".to_owned())
        .chain(folhas_da_tela(opcoes).iter().map(FormatoDaPrancha::rotulo))
        .collect()
}

/// O índice do seletor de escala que mostra a escala `pedida`.
fn indice_da_escala(pedida: EscalaPedida, opcoes: &OpcoesDoCaderno) -> i32 {
    let i = match pedida {
        EscalaPedida::Automatica => 0,
        EscalaPedida::Fixa(d) => denominadores_da_tela(opcoes)
            .iter()
            .position(|x| *x == d)
            .map_or(0, |p| p + 1),
    };
    i32::try_from(i).unwrap_or(0)
}

/// O índice do seletor de folha que mostra a folha `pedida`.
fn indice_da_folha(pedida: FolhaPedida, opcoes: &OpcoesDoCaderno) -> i32 {
    let i = match pedida {
        FolhaPedida::Automatica => 0,
        FolhaPedida::Fixa(f) => folhas_da_tela(opcoes)
            .iter()
            .position(|x| *x == f)
            .map_or(0, |p| p + 1),
    };
    i32::try_from(i).unwrap_or(0)
}

/// Troca a escala do tipo `tipo` pelo item `indice` do seletor. `false` se o tipo ou o índice não
/// existe (nada muda).
pub fn escolher_escala(opcoes: &mut OpcoesDoCaderno, tipo: usize, indice: usize) -> bool {
    let escolha = if indice == 0 {
        EscalaPedida::Automatica
    } else {
        match denominadores_da_tela(opcoes).get(indice - 1) {
            Some(d) => EscalaPedida::Fixa(*d),
            None => return false,
        }
    };
    match config_do_tipo(opcoes, tipo) {
        Some(c) => {
            c.escala = escolha;
            true
        }
        None => false,
    }
}

/// Troca a folha do tipo `tipo` pelo item `indice` do seletor. `false` se o tipo ou o índice não
/// existe (nada muda).
pub fn escolher_folha(opcoes: &mut OpcoesDoCaderno, tipo: usize, indice: usize) -> bool {
    let escolha = if indice == 0 {
        FolhaPedida::Automatica
    } else {
        match folhas_da_tela(opcoes).get(indice - 1) {
            Some(f) => FolhaPedida::Fixa(*f),
            None => return false,
        }
    };
    match config_do_tipo(opcoes, tipo) {
        Some(c) => {
            c.folha = escolha;
            true
        }
        None => false,
    }
}

/// Uma linha da prévia: `nome · folha · escala · N vista(s) · pendências · NÃO CABE`.
pub(crate) fn linha_da_previa(l: &LinhaDaPrevia) -> String {
    let escala = if l.escala.is_empty() {
        "—".to_owned()
    } else {
        l.escala.clone()
    };
    let mut texto = format!(
        "{} · {} · {} · {} vista(s)",
        l.nome, l.folha, escala, l.vistas
    );
    if l.pendencias > 0 {
        texto.push_str(&format!(" · {} pendência(s)", l.pendencias));
    }
    if l.nao_cabe {
        texto.push_str(" · NÃO CABE na folha");
    }
    texto
}

/// As linhas da prévia da tela: uma por prancha, e depois os avisos da geração.
pub fn linhas_da_previa(previa: &PreviaDoCaderno) -> Vec<String> {
    let mut linhas: Vec<String> = previa.pranchas.iter().map(linha_da_previa).collect();
    linhas.extend(previa.avisos.iter().map(|a| format!("Aviso: {a}")));
    linhas
}

/// As opções do disco (o `caderno.json` da configuração) e a mensagem de quando não deu para ler.
fn opcoes_do_disco() -> (OpcoesDoCaderno, String) {
    let Some(caminho) =
        configuracao_disco::pasta_de_configuracao().map(|dir| caderno::caminho_padrao(&dir))
    else {
        return (
            OpcoesDoCaderno::default(),
            "Sem pasta de configuração: o caderno sai com o padrão.".to_owned(),
        );
    };
    match caderno::carregar_opcoes(&caminho) {
        Ok(opcoes) => {
            let aviso = opcoes.avisos_de_carga.join(" ");
            (opcoes, aviso)
        }
        Err(erro) => (
            OpcoesDoCaderno::default(),
            format!("O caderno.json não foi lido ({erro}): o caderno sai com o padrão."),
        ),
    }
}

// ---------------------------------------------------------------------------------------------
// Estado da janela e telas
// ---------------------------------------------------------------------------------------------

/// O que a janela guarda das saídas: a tela aberta, se houver, e o adiamento da prévia (R14 da revisão
/// do PR 144).
#[derive(Default)]
pub struct EstadoSaidas {
    pub tela: Option<TelaSaidas>,
    /// O relógio que recalcula a prévia depois da última troca de escala ou folha.
    pub previa_adiada: slint::Timer,
    pub adiamento: Adiamento,
}

/// O atraso da prévia depois da última troca de escala ou folha: ela recalcula uma vez, quando a pessoa
/// para de trocar (R14 da revisão do PR 144). Trocar o combo de novo antes disso reinicia o atraso.
pub const ATRASO_DA_PREVIA: std::time::Duration = std::time::Duration::from_millis(500);

/// O número da última troca: cada troca ganha um número novo, e a prévia só recalcula para a troca que
/// ainda é a última. Uma troca antiga não recalcula, mesmo que o relógio dela dispare.
#[derive(Default)]
pub struct Adiamento {
    ultima: u64,
}

impl Adiamento {
    /// Uma troca nova: devolve o número dela.
    pub fn nova_troca(&mut self) -> u64 {
        self.ultima += 1;
        self.ultima
    }

    /// Se a troca `numero` ainda é a última.
    pub fn e_a_ultima(&self, numero: u64) -> bool {
        numero == self.ultima
    }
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

/// Abre a tela do caderno: as opções do `caderno.json` e a prévia delas. A FASE é a das pranchas do caderno
/// do projeto, se houver (R12 da revisão do PR 144); senão, a do `caderno.json`.
fn abrir_caderno(app: &Janela, e: &mut Estado) {
    let (mut opcoes, aviso) = opcoes_do_disco();
    if let Some(fase) = caderno::fase_das_pranchas_do_caderno(e.projeto.sessao.projeto()) {
        opcoes.fase = fase;
    }
    let mut tela = TelaSaidas::caderno(opcoes);
    tela.mensagem = aviso;
    e.saidas.tela = Some(tela);
    atualizar_previa(e);
    espelhar(app, e);
    redesenhar(app, e);
}

/// Recalcula a prévia do caderno com as opções da tela. Não muda o projeto (a prévia sai de uma cópia).
fn atualizar_previa(e: &mut Estado) {
    let Some(tela) = e.saidas.tela.as_mut() else {
        return;
    };
    if tela.saida != Saida::Caderno {
        return;
    }
    previa_da_tela(&e.projeto.sessao, tela);
}

/// Refaz a prévia da tela com as opções dela, a partir do projeto (não muda o projeto).
pub(crate) fn previa_da_tela(sessao: &Sessao, tela: &mut TelaSaidas) {
    let opcoes = tela.opcoes.clone();
    match sessao.previa_do_caderno(&opcoes) {
        Ok(previa) => tela.previa = previa,
        Err(erro) => {
            tela.previa = PreviaDoCaderno::default();
            tela.mensagem = format!("Prévia não calculada: {erro}");
        }
    }
}

/// O valor da caixa "Dados e TV em folha própria": o do projeto (a caixa volta a ele quando não grava).
pub(crate) fn valor_da_caixa_dados_e_tv(sessao: &Sessao) -> bool {
    sessao.projeto().meta().dados_e_tv_em_folha_propria
}

/// A caixa "Dados e TV em folha própria": grava no projeto na hora e refaz a prévia. Se não grava, o erro
/// vai para a tela, e a caixa volta ao valor do projeto (`espelhar`).
pub(crate) fn mudar_dados_e_tv_em_folha(sessao: &mut Sessao, tela: &mut TelaSaidas, ligada: bool) {
    match sessao.definir_dados_e_tv_em_folha_propria(ligada) {
        Ok(()) => {
            tela.mensagem.clear();
            previa_da_tela(sessao, tela);
        }
        Err(erro) => tela.mensagem = erro,
    }
}

fn editar_dados_e_tv(app: &Janela, e: &mut Estado, ligada: bool) {
    if let Some(tela) = e.saidas.tela.as_mut()
        && tela.saida == Saida::Caderno
    {
        mudar_dados_e_tv_em_folha(&mut e.projeto.sessao, tela, ligada);
    }
    espelhar(app, e);
    redesenhar(app, e);
}

/// Fecha a tela sem exportar nada.
pub(crate) fn fechar(app: &Janela, e: &mut Estado) {
    e.saidas.tela = None;
    espelhar(app, e);
}

/// Muda as opções do caderno da tela. A prévia recalcula `ATRASO_DA_PREVIA` depois da última troca, não a
/// cada uma (R14 da revisão do PR 144).
fn mudar_caderno(
    app: &Janela,
    e: &mut Estado,
    ctx: &Ctx,
    mudanca: impl FnOnce(&mut OpcoesDoCaderno),
) {
    if let Some(tela) = e.saidas.tela.as_mut()
        && tela.saida == Saida::Caderno
    {
        mudanca(&mut tela.opcoes);
        tela.mensagem.clear();
    }
    let numero = e.saidas.adiamento.nova_troca();
    let ctx = ctx.clone();
    e.saidas
        .previa_adiada
        .start(TimerMode::SingleShot, ATRASO_DA_PREVIA, move || {
            ctx.com_estado_e_janela(|app, e| previa_adiada(app, e, numero));
        });
    espelhar(app, e);
    redesenhar(app, e);
}

/// A prévia do atraso: recalcula só se a troca dela ainda é a última.
fn previa_adiada(app: &Janela, e: &mut Estado, numero: u64) {
    if !e.saidas.adiamento.e_a_ultima(numero) {
        return;
    }
    atualizar_previa(e);
    espelhar(app, e);
    redesenhar(app, e);
}

/// Troca a fase da tela (texto livre; vai ao carimbo de cada prancha na aplicação).
fn editar_fase(app: &Janela, e: &mut Estado, fase: String) {
    if let Some(tela) = e.saidas.tela.as_mut()
        && tela.saida == Saida::Caderno
    {
        tela.opcoes.fase = fase;
    }
    espelhar(app, e);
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

/// Aplica o caderno: grava o `caderno.json` com as opções da tela (a escolha fica para a próxima vez)
/// e gera o caderno. Gerado, a tela fecha e a mensagem vai para a janela principal; se não gerou,
/// a tela fica aberta com o motivo.
fn aplicar_caderno(app: &Janela, e: &mut Estado) {
    let Some(tela) = e.saidas.tela.as_mut() else {
        return;
    };
    if tela.saida != Saida::Caderno {
        return;
    }
    tela.opcoes.fase = caderno::normalizar_fase(&tela.opcoes.fase);
    let opcoes = tela.opcoes.clone();
    let aviso_de_gravacao = match configuracao_disco::pasta_de_configuracao()
        .map(|dir| caderno::caminho_padrao(&dir))
    {
        Some(caminho) => caderno::salvar_opcoes(&caminho, &opcoes)
            .err()
            .map(|erro| format!(" Não gravado no caderno.json: {erro}.")),
        None => Some(" Sem pasta de configuração: a escolha não foi gravada.".to_owned()),
    };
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
            if let Some(aviso) = aviso_de_gravacao {
                mensagem.push_str(&aviso);
            }
            e.saidas.tela = None;
            e.projeto.sessao.definir_mensagem(mensagem);
        }
        Err(erro) => {
            let texto = format!("Caderno não gerado: {erro}");
            if let Some(tela) = e.saidas.tela.as_mut() {
                tela.mensagem = texto;
            }
        }
    }
    sincronizar(app, e);
    espelhar(app, e);
    redesenhar(app, e);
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
        // O caderno não exporta para uma pasta: aplica-se na própria janela.
        Saida::Caderno => return,
    };
    tela.mensagem = match resultado {
        Ok(pasta) => format!("Exportado em {}", pasta.display()),
        Err(erro) => format!("Não foi exportado: {erro}"),
    };
    espelhar(app, e);
}

/// Um vetor de textos para o modelo da tela.
fn textos(v: Vec<String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        v.into_iter().map(SharedString::from).collect::<Vec<_>>(),
    ))
}

/// Manda o estado das saídas para a tela.
fn espelhar(app: &Janela, e: &Estado) {
    let ui = app.global::<SaidasArquitetura>();
    let Some(tela) = e.saidas.tela.as_ref() else {
        ui.set_aberta(false);
        ui.set_caderno_aberto(false);
        return;
    };
    if tela.saida == Saida::Caderno {
        ui.set_aberta(false);
        ui.set_caderno_aberto(true);
        ui.set_nomes_tipos(textos(
            TIPOS_DA_TELA.iter().map(|s| (*s).to_owned()).collect(),
        ));
        ui.set_opcoes_escala(textos(opcoes_de_escala(&tela.opcoes)));
        ui.set_opcoes_folha(textos(opcoes_de_folha(&tela.opcoes)));
        let vistas = configs(&tela.opcoes);
        ui.set_indices_escala(ModelRc::new(VecModel::from(
            vistas
                .iter()
                .map(|c| indice_da_escala(c.escala, &tela.opcoes))
                .collect::<Vec<i32>>(),
        )));
        ui.set_indices_folha(ModelRc::new(VecModel::from(
            vistas
                .iter()
                .map(|c| indice_da_folha(c.folha, &tela.opcoes))
                .collect::<Vec<i32>>(),
        )));
        ui.set_fase(SharedString::from(tela.opcoes.fase.as_str()));
        ui.set_fases_sugeridas(textos(
            FASES_SUGERIDAS.iter().map(|f| (*f).to_owned()).collect(),
        ));
        ui.set_previa(textos(linhas_da_previa(&tela.previa)));
        ui.set_mensagem(SharedString::from(tela.mensagem.as_str()));
        ui.set_dados_e_tv_em_folha(valor_da_caixa_dados_e_tv(&e.projeto.sessao));
        ui.set_pode_gerar(true);
        return;
    }
    ui.set_aberta(true);
    ui.set_caderno_aberto(false);
    ui.set_tipo(match tela.saida {
        Saida::Quantitativos => 0,
        Saida::Ifc => 1,
        Saida::Caderno => 2,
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
        g.on_abrir_caderno(move || {
            ctx.com_estado_e_janela(abrir_caderno);
        });
    }
    {
        let ctx = ctx.clone();
        g.on_escolher_escala(move |tipo, indice| {
            let tipo = usize::try_from(tipo).unwrap_or(usize::MAX);
            let indice = usize::try_from(indice).unwrap_or(usize::MAX);
            ctx.com_estado_e_janela(|app, e| {
                mudar_caderno(app, e, &ctx, |o| {
                    escolher_escala(o, tipo, indice);
                });
            });
        });
    }
    {
        let ctx = ctx.clone();
        g.on_escolher_folha(move |tipo, indice| {
            let tipo = usize::try_from(tipo).unwrap_or(usize::MAX);
            let indice = usize::try_from(indice).unwrap_or(usize::MAX);
            ctx.com_estado_e_janela(|app, e| {
                mudar_caderno(app, e, &ctx, |o| {
                    escolher_folha(o, tipo, indice);
                });
            });
        });
    }
    {
        let ctx = ctx.clone();
        g.on_editar_fase(move |t| {
            ctx.com_estado_e_janela(|app, e| editar_fase(app, e, t.to_string()));
        });
    }
    {
        let ctx = ctx.clone();
        g.on_editar_dados_e_tv(move |ligada| {
            ctx.com_estado_e_janela(|app, e| editar_dados_e_tv(app, e, ligada));
        });
    }
    {
        let ctx = ctx.clone();
        g.on_aplicar_caderno(move || {
            ctx.com_estado_e_janela(aplicar_caderno);
        });
    }
    {
        let ctx = ctx.clone();
        // PR 9b, item 6: o painel A DEFINIR abre no lugar do caderno (a tela do caderno fecha).
        g.on_abrir_a_definir(move || {
            ctx.com_estado_e_janela(|app, e| {
                fechar(app, e);
                crate::a_definir_ui::abrir(app, e);
            });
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
    use cad2d::caderno::{EscalaPedida, FolhaPedida};

    /// R14: só a última troca de escala ou folha recalcula a prévia; uma troca antiga não.
    #[test]
    fn so_a_ultima_troca_recalcula_a_previa() {
        let mut adiamento = Adiamento::default();
        let primeira = adiamento.nova_troca();
        let segunda = adiamento.nova_troca();
        let terceira = adiamento.nova_troca();
        assert!(!adiamento.e_a_ultima(primeira));
        assert!(!adiamento.e_a_ultima(segunda));
        assert!(adiamento.e_a_ultima(terceira));
        assert_eq!(ATRASO_DA_PREVIA, std::time::Duration::from_millis(500));
    }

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
            autor: "Arquiteta".into(),
            escritorio: "Escritorio".into(),
            ..TelaSaidas::nova(Saida::Ifc)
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

    #[test]
    fn escala_automatico_e_fixa_pelo_seletor() {
        let mut opcoes = OpcoesDoCaderno::default();
        // Índice 0 é Automático; os demais são os denominadores do escritório, em ordem.
        assert_eq!(opcoes_de_escala(&opcoes)[0], "Automático");
        assert_eq!(opcoes_de_escala(&opcoes)[1], "1:20");
        assert!(escolher_escala(&mut opcoes, 0, 3));
        assert_eq!(opcoes.vistas.planta.escala, EscalaPedida::Fixa(50));
        assert_eq!(indice_da_escala(EscalaPedida::Fixa(50), &opcoes), 3);
        assert!(escolher_escala(&mut opcoes, 0, 0));
        assert_eq!(opcoes.vistas.planta.escala, EscalaPedida::Automatica);
        assert_eq!(
            opcoes.vistas.corte.escala,
            EscalaPedida::Automatica,
            "só o tipo escolhido muda"
        );
    }

    #[test]
    fn folha_automatica_e_fixa_pelo_seletor() {
        let mut opcoes = OpcoesDoCaderno::default();
        assert_eq!(opcoes_de_folha(&opcoes)[0], "Automática");
        assert!(escolher_folha(&mut opcoes, 4, 1));
        let primeira = folhas_da_tela(&OpcoesDoCaderno::default())[0];
        assert_eq!(opcoes.vistas.situacao.folha, FolhaPedida::Fixa(primeira));
        assert_eq!(indice_da_folha(FolhaPedida::Fixa(primeira), &opcoes), 1);
    }

    #[test]
    fn tipo_ou_indice_fora_da_lista_nao_muda_nada() {
        let antes = OpcoesDoCaderno::default();
        let mut opcoes = antes.clone();
        assert!(!escolher_escala(&mut opcoes, 9, 1));
        assert!(!escolher_escala(&mut opcoes, 0, 999));
        assert!(!escolher_folha(&mut opcoes, 0, 999));
        assert_eq!(opcoes, antes);
    }

    #[test]
    fn escala_fixa_do_arquivo_aparece_no_seletor_mesmo_fora_do_escritorio() {
        let mut opcoes = OpcoesDoCaderno::default();
        opcoes.vistas.planta.escala = EscalaPedida::Fixa(100);
        opcoes.escalas_do_escritorio = vec![20, 50];
        // 1:100 não está na lista do escritório, mas tem de aparecer para o seletor mostrar o uso.
        assert!(opcoes_de_escala(&opcoes).contains(&"1:100".to_owned()));
        assert_eq!(indice_da_escala(EscalaPedida::Fixa(100), &opcoes), 3);
    }

    #[test]
    fn linhas_da_previa_mostram_pranchas_avisos_e_nao_cabe() {
        let previa = PreviaDoCaderno {
            pranchas: vec![
                LinhaDaPrevia {
                    nome: "Planta - Térreo".into(),
                    folha: "A3 paisagem".into(),
                    escala: "1:50".into(),
                    vistas: 1,
                    pendencias: 2,
                    nao_cabe: true,
                },
                LinhaDaPrevia {
                    nome: "Quadros".into(),
                    folha: "A3 paisagem".into(),
                    escala: String::new(),
                    vistas: 0,
                    pendencias: 0,
                    nao_cabe: false,
                },
            ],
            avisos: vec!["Escala desceu".into()],
            pendencias: 2,
        };
        let linhas = linhas_da_previa(&previa);
        assert_eq!(
            linhas[0],
            "Planta - Térreo · A3 paisagem · 1:50 · 1 vista(s) · 2 pendência(s) · NÃO CABE na folha"
        );
        assert_eq!(linhas[1], "Quadros · A3 paisagem · — · 0 vista(s)");
        assert_eq!(linhas[2], "Aviso: Escala desceu");
    }

    #[test]
    fn caderno_novo_leva_as_opcoes_da_tela() {
        let opcoes = OpcoesDoCaderno {
            fase: "Anteprojeto".into(),
            ..OpcoesDoCaderno::default()
        };
        let tela = TelaSaidas::caderno(opcoes.clone());
        assert_eq!(tela.saida, Saida::Caderno);
        assert_eq!(tela.opcoes, opcoes);
        assert_eq!(tela.titulo(), "Caderno de pranchas");
    }
}
