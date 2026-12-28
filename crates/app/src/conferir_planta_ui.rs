//! Tela "Conferir planta" para importação de plantas DWG/DXF (etapa D3).
//!
//! A leitura do arquivo roda em uma thread de trabalho (a janela continua respondendo e pode
//! cancelar). Ao terminar, o reconhecimento roda com o perfil do usuário e abre o painel de
//! conferência: reclassificação de camadas (re-executando [`reconhecimento::reconhecer`]),
//! revisão item a item (verde/amarelo/vermelho), avisos, salvamento do perfil e aplicação em uma
//! única transação no projeto (desfazível com um único Ctrl+Z).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use modelo::{CaminhoDaEscada, Documento2D, TipoAbertura, TipoDeEscada};
use reconhecimento::{
    CategoriaItem, ClasseCamada, CodigoDeMotivo, EscadaProposta, EstadoConferenciaPlanta,
    EstadoItem, OrigemValor,
};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::{
    CamadaPlantaUi, Compartilhado, ConferirPlantaUi, Estado, ItemPlantaUi, Janela,
    PavimentoPlantaUi, reconhecimento_disco, redesenhar,
};

/// Intervalo de consulta à thread de leitura do DWG/DXF.
pub const TIQUE: Duration = Duration::from_millis(100);

/// Altura de uma linha da lista de itens (px): 92 px da linha e 4 px de espaço, como no Slint.
/// A rolagem até a próxima dúvida conta essa altura por linha.
const PASSO_LINHA: f32 = 96.0;

/// Estado da importação de planta DWG/DXF em andamento.
#[derive(Default)]
pub struct EstadoPlantaDwg {
    leitura: Option<(String, Receiver<Result<Documento2D, String>>)>,
    /// Reconhecimento (ou troca de classe de camada) rodando numa thread de trabalho (I4).
    trabalho: Option<Trabalho>,
    tela: Option<TelaPlantaAberta>,
}

impl EstadoPlantaDwg {
    /// Cancelar (B4): no reprocessamento de uma conferência aberta, solta só a conta (ela para
    /// no próximo ponto de parada) e mantém a conferência de antes. Na leitura e no
    /// reconhecimento de um arquivo novo, fecha a tela. Devolve `true` se a tela fechou.
    fn cancelar_o_trabalho(&mut self) -> bool {
        let reprocessando = self
            .trabalho
            .as_ref()
            .is_some_and(|t| matches!(t.destino, Destino::Reclassificada));
        if reprocessando && self.tela.is_some() {
            // Soltar o trabalho marca o cancelamento: a conta para e o resultado é descartado.
            self.trabalho = None;
            if let Some(tela) = self.tela.as_mut() {
                tela.mensagem =
                    "Reprocessamento cancelado: a conferência anterior foi mantida.".into();
            }
            return false;
        }
        self.leitura = None;
        // Soltar o trabalho marca o cancelamento: o resultado que ainda chegar é descartado.
        self.trabalho = None;
        self.tela = None;
        true
    }

    pub fn ocupado(&self) -> bool {
        self.leitura.is_some() || self.trabalho.is_some() || self.tela.is_some()
    }

    /// Nome do arquivo e o que está sendo feito, enquanto a tela espera uma thread de trabalho.
    fn em_andamento(&self) -> Option<(String, &'static str)> {
        if let Some((nome, _)) = self.leitura.as_ref() {
            return Some((nome.clone(), "Lendo"));
        }
        self.trabalho
            .as_ref()
            .map(|t| (t.nome.clone(), t.descricao))
    }
}

/// Resultado de uma thread de trabalho da tela: a conferência nova ou a já alterada.
type ResultadoTrabalho = Result<EstadoConferenciaPlanta, String>;

/// O que fazer com o resultado do trabalho quando ele chegar.
enum Destino {
    /// Abre a tela com a conferência recém-criada do arquivo `nome_arquivo`.
    Nova { nome_arquivo: String },
    /// Substitui a conferência da tela aberta (troca de classe de camada).
    Reclassificada,
}

/// Uma conta pesada (reconhecimento ou reprocessamento) fora da thread da interface. Cancelar
/// (ou soltar o estado, ao trocar ou fechar o projeto) marca `cancelado`: o resultado é descartado.
struct Trabalho {
    nome: String,
    descricao: &'static str,
    destino: Destino,
    rx: Receiver<ResultadoTrabalho>,
    cancelado: Arc<AtomicBool>,
}

impl Drop for Trabalho {
    fn drop(&mut self) {
        self.cancelado.store(true, Ordering::Relaxed);
    }
}

/// Roda `conta` numa thread de trabalho. Um pânico vira mensagem (o `protegido` vale na thread).
fn iniciar_trabalho(
    nome: String,
    descricao: &'static str,
    destino: Destino,
    conta: impl FnOnce() -> ResultadoTrabalho + Send + 'static,
) -> Trabalho {
    iniciar_trabalho_cancelavel(nome, descricao, destino, move |_| conta())
}

/// Como [`iniciar_trabalho`], mas a conta recebe o sinal de cancelamento para parar no meio (B4).
fn iniciar_trabalho_cancelavel(
    nome: String,
    descricao: &'static str,
    destino: Destino,
    conta: impl FnOnce(Arc<AtomicBool>) -> ResultadoTrabalho + Send + 'static,
) -> Trabalho {
    let (tx, rx) = mpsc::channel();
    let cancelado = Arc::new(AtomicBool::new(false));
    let marca = Arc::clone(&cancelado);
    std::thread::spawn(move || {
        let resultado = protegido(|| conta(Arc::clone(&marca))).and_then(|r| r);
        if !marca.load(Ordering::Relaxed) {
            let _ = tx.send(resultado);
        }
    });
    Trabalho {
        nome,
        descricao,
        destino,
        rx,
        cancelado,
    }
}

struct TelaPlantaAberta {
    nome_arquivo: String,
    conferencia: EstadoConferenciaPlanta,
    mensagem: String,
    aguardando_confirmacao_duvidas: bool,
    /// Item aberto no painel de edição (ou `None`).
    selecionado: Option<(CategoriaItem, usize)>,
}

/// Inicia a leitura em segundo plano de `caminho` (DWG ou DXF).
pub fn comecar(app: &Janela, e: &mut Estado, caminho: PathBuf) {
    let nome = caminho
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("planta")
        .to_string();

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(ler_documento_planta(&caminho));
    });

    e.planta_dwg.leitura = Some((nome, rx));
    e.planta_dwg.tela = None;
    espelhar(app, e);
}

fn ler_documento_planta(caminho: &Path) -> Result<Documento2D, String> {
    let ext = caminho
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "dwg" => leitor_dwg::ler_desenho_arquivo(caminho, &leitor_dwg::Opcoes::default())
            .map(|d| d.documento)
            .map_err(|err| format!("não foi possível ler o DWG: {err}")),
        "dxf" => cad2d::dxf::ler_dxf_de_arquivo(caminho)
            .map(|l| l.documento)
            .map_err(|err| format!("não foi possível ler o DXF: {err}")),
        _ => Err("formato não suportado (use .dwg ou .dxf)".to_string()),
    }
}

/// Chamado periodicamente pelo timer da janela para verificar se a leitura e o reconhecimento em
/// segundo plano acabaram. A leitura do arquivo termina em `leitura`; o reconhecimento dela roda em
/// seguida numa thread de trabalho (I4), para a janela não travar.
pub fn tique(app: &Janela, e: &mut Estado) {
    let leitura_pronta = match e.planta_dwg.leitura.as_ref() {
        Some((_, rx)) => match rx.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                Some(Err("leitura da planta interrompida".to_string()))
            }
        },
        None => None,
    };
    if let Some(res) = leitura_pronta {
        let Some((nome_arquivo, _)) = e.planta_dwg.leitura.take() else {
            return;
        };
        match res {
            Ok(doc) => {
                let perfil = reconhecimento_disco::carregar_perfil_padrao_usuario();
                let nome_amb = Path::new(&nome_arquivo)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Planta importada")
                    .to_string();
                e.planta_dwg.trabalho = Some(iniciar_trabalho(
                    nome_arquivo.clone(),
                    "Reconhecendo",
                    Destino::Nova { nome_arquivo },
                    move || Ok(EstadoConferenciaPlanta::novo(doc, perfil, nome_amb)),
                ));
            }
            Err(erro) => {
                e.faixa = erro;
            }
        }
        espelhar(app, e);
        return;
    }

    let resultado = match e.planta_dwg.trabalho.as_ref() {
        Some(t) => match t.rx.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(
                "o reconhecimento da planta foi interrompido".to_string(),
            )),
        },
        None => None,
    };
    let Some(resultado) = resultado else {
        return;
    };
    let Some(trabalho) = e.planta_dwg.trabalho.take() else {
        return;
    };
    match (resultado, &trabalho.destino) {
        (Ok(conferencia), Destino::Nova { nome_arquivo }) => {
            e.planta_dwg.tela = Some(TelaPlantaAberta {
                nome_arquivo: nome_arquivo.clone(),
                conferencia,
                mensagem: String::new(),
                aguardando_confirmacao_duvidas: false,
                selecionado: None,
            });
        }
        (Ok(conferencia), Destino::Reclassificada) => {
            if let Some(tela) = e.planta_dwg.tela.as_mut() {
                tela.conferencia = conferencia;
                tela.aguardando_confirmacao_duvidas = false;
                tela.mensagem.clear();
                // A troca de classe refaz a lista: o índice do item aberto já não vale.
                tela.selecionado = None;
            }
        }
        (Err(erro), Destino::Nova { .. }) => {
            e.faixa = erro;
        }
        (Err(erro), Destino::Reclassificada) => {
            if let Some(tela) = e.planta_dwg.tela.as_mut() {
                tela.mensagem = erro;
            }
        }
    }
    espelhar(app, e);
}

/// Roda `f` isolando um pânico do reconhecimento: devolve uma mensagem de erro para a tela em
/// vez de derrubar o programa (PR 107a B1). A mensagem é a única parte que a tela mostra; o
/// detalhe do pânico segue para o erro padrão do Rust.
fn protegido<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).map_err(|_| {
        "Falha interna no reconhecimento da planta; a operação foi cancelada.".to_string()
    })
}

/// Reclassifica uma camada do desenho e re-executa o reconhecimento numa thread de trabalho (I4).
/// Trabalha numa cópia: se o reconhecimento falhar, a tela segue com o estado anterior.
pub fn alterar_classe_camada(app: &Janela, e: &mut Estado, camada: &str, classe_indice: i32) {
    if let Some(tela) = e.planta_dwg.tela.as_ref() {
        let classe = indice_para_classe(classe_indice);
        let mut nova = tela.conferencia.clone();
        let camada = camada.to_string();
        let nome = tela.nome_arquivo.clone();
        e.planta_dwg.trabalho = Some(iniciar_trabalho_cancelavel(
            nome,
            "Reprocessando",
            Destino::Reclassificada,
            move |cancelado| {
                if nova.alterar_classe_camada_cancelavel(&camada, classe, &cancelado) {
                    Ok(nova)
                } else {
                    Err("reprocessamento cancelado".to_string())
                }
            },
        ));
    }
    espelhar(app, e);
}

/// Muda o estado (0 = Aceito, 1 = Pendente, 2 = Rejeitado) de um item proposto.
pub fn alternar_item(app: &Janela, e: &mut Estado, categoria: i32, indice: i32, novo_estado: i32) {
    if let Some(tela) = e.planta_dwg.tela.as_mut() {
        let estado = match novo_estado {
            0 => EstadoItem::Aceito,
            2 => EstadoItem::Rejeitado,
            _ => EstadoItem::Pendente,
        };
        if let Some(c) = categoria_do_indice(categoria) {
            tela.conferencia
                .definir_estado(c, indice.max(0) as usize, estado);
        }
        tela.aguardando_confirmacao_duvidas = false;
        tela.mensagem.clear();
    }
    espelhar(app, e);
}

/// Marca todas as dúvidas pendentes como aceitas.
pub fn aceitar_todas_duvidas(app: &Janela, e: &mut Estado) {
    if let Some(tela) = e.planta_dwg.tela.as_mut() {
        tela.conferencia.aceitar_todas_duvidas();
        tela.aguardando_confirmacao_duvidas = false;
        tela.mensagem.clear();
    }
    espelhar(app, e);
}

/// Alterna a opção de manter o desenho original na camada travada `AX-REF-DWG`.
pub fn alternar_referencia(app: &Janela, e: &mut Estado) {
    if let Some(tela) = e.planta_dwg.tela.as_mut() {
        tela.conferencia.manter_referencia_dwg = !tela.conferencia.manter_referencia_dwg;
    }
    espelhar(app, e);
}

/// Salva o perfil de reconhecimento atual em `<config>/AxiordosArq/reconhecimento/<nome>.json`.
pub fn salvar_perfil(app: &Janela, e: &mut Estado) {
    if let Some(tela) = e.planta_dwg.tela.as_mut() {
        match reconhecimento_disco::salvar_perfil_usuario(&tela.conferencia.perfil) {
            Ok(_) => {
                tela.mensagem = format!(
                    "Perfil \"{}\" salvo com sucesso.",
                    tela.conferencia.perfil.nome
                );
            }
            Err(err) => {
                tela.mensagem = format!("Não foi possível salvar o perfil: {err}");
            }
        }
    }
    espelhar(app, e);
}

/// B1/N6: mensagem das escadas que a aplicação não leva e voltaram a dúvida. Diz os motivos da
/// recusa e o nome do botão que as descarta.
fn mensagem_das_escadas_devolvidas(quantidade: usize) -> String {
    format!(
        "{quantidade} escada(s) que a aplicação não leva (sem nível de chegada válido, sem subir ou fora das faixas) voltaram a dúvida (amarelo). Descarte-as para aplicar o resto."
    )
}

/// Aplica os itens aceitos em uma única transação no projeto. Se houver dúvidas pendentes, pede
/// confirmação explícita antes de aplicar deixando-as de fora.
pub fn aplicar(app: &Janela, e: &mut Estado) {
    let Some(tela) = e.planta_dwg.tela.as_mut() else {
        return;
    };
    // B1: uma escada aceita que a aplicação não leva volta a dúvida, para ficar na lista, em vez de
    // sumir com a tela. Aplicar de novo a deixa de fora, com o aviso de dúvida.
    let devolvidas = tela.conferencia.devolver_escadas_recusadas_a_duvida();
    if !devolvidas.is_empty() {
        tela.aguardando_confirmacao_duvidas = false;
        tela.mensagem = mensagem_das_escadas_devolvidas(devolvidas.len());
        espelhar(app, e);
        return;
    }
    let duvidas = tela.conferencia.total_duvidas_pendentes();
    if duvidas > 0 && !tela.aguardando_confirmacao_duvidas {
        tela.aguardando_confirmacao_duvidas = true;
        tela.mensagem = format!(
            "Há {duvidas} item(ns) em dúvida que ficarão de fora. Clique novamente para confirmar ou aceite as dúvidas acima."
        );
        espelhar(app, e);
        return;
    }

    // A conferência é lida da tela, sem copiar o desenho de referência (N6): a tela e o projeto são
    // campos diferentes de `e`, então o empréstimo não conflita com a aplicação.
    let conferencia = &tela.conferencia;
    let nome = tela.nome_arquivo.clone();
    let fator = conferencia.fator_para_mm();

    match e.projeto.sessao.aplicar_no_projeto(|proj| {
        conferencia.aplicar_no_projeto_com_referencia(proj, |original| {
            editor::referencia_planta::referencia_em_mm(original, fator)
        })
    }) {
        Ok(resumo) => {
            e.planta_dwg.tela = None;
            e.faixa = format!(
                "Planta aplicada ({nome}): {} paredes, {} aberturas, {} cômodos, {} escadas, {} pavimentos ({} campos A DEFINIR; {} escadas de fora)",
                resumo.paredes_criadas.len(),
                resumo.aberturas_criadas.len(),
                resumo.comodos_criados.len(),
                resumo.escadas_criadas.len(),
                resumo.niveis_criados.len(),
                resumo.campos_a_definir.len(),
                resumo.escadas_recusadas.len(),
            );
            // S9: a parede de comprimento zero que ficou de fora diz isso, em vez de a aplicação inteira falhar.
            if !resumo.paredes_descartadas.is_empty() {
                e.faixa.push_str(&format!(
                    "; {} parede(s) de comprimento zero ficaram de fora",
                    resumo.paredes_descartadas.len()
                ));
            }
        }
        Err(erro) => {
            if let Some(tela) = e.planta_dwg.tela.as_mut() {
                tela.aguardando_confirmacao_duvidas = false;
                tela.mensagem = format!("Não foi possível aplicar a planta: {erro}");
            }
        }
    }
    espelhar(app, e);
    redesenhar(app, e);
}

/// Fecha a tela ou cancela a leitura em segundo plano sem alterar o projeto.
pub fn cancelar(app: &Janela, e: &mut Estado) {
    e.planta_dwg.cancelar_o_trabalho();
    espelhar(app, e);
    redesenhar(app, e);
}

/// Liga os cliques do painel de edição e da lista (selecionar, salvar números, virar a porta,
/// trocar o tipo e "Próxima dúvida") aos estados da tela.
pub fn ligar_edicao(app: &Janela, estado: &Compartilhado) {
    let ui = app.global::<ConferirPlantaUi>();
    {
        let estado = Rc::clone(estado);
        let fraco = app.as_weak();
        ui.on_selecionar(move |categoria, indice| {
            if let Some(app) = fraco.upgrade() {
                let mut e = estado.borrow_mut();
                selecionar(&app, &mut e, categoria, indice);
            }
        });
    }
    {
        let estado = Rc::clone(estado);
        let fraco = app.as_weak();
        ui.on_salvar_edicao(move || {
            if let Some(app) = fraco.upgrade() {
                let mut e = estado.borrow_mut();
                salvar_edicao(&app, &mut e);
            }
        });
    }
    {
        let estado = Rc::clone(estado);
        let fraco = app.as_weak();
        ui.on_virar_porta(move || {
            if let Some(app) = fraco.upgrade() {
                let mut e = estado.borrow_mut();
                virar_porta(&app, &mut e);
            }
        });
    }
    {
        let estado = Rc::clone(estado);
        let fraco = app.as_weak();
        ui.on_trocar_tipo(move || {
            if let Some(app) = fraco.upgrade() {
                let mut e = estado.borrow_mut();
                trocar_tipo(&app, &mut e);
            }
        });
    }
    {
        let estado = Rc::clone(estado);
        let fraco = app.as_weak();
        ui.on_proxima_duvida(move || {
            if let Some(app) = fraco.upgrade() {
                let mut e = estado.borrow_mut();
                proxima_duvida(&app, &mut e);
            }
        });
    }
}

/// Abre o painel de edição de um item (`categoria` -1 fecha o painel).
pub fn selecionar(app: &Janela, e: &mut Estado, categoria: i32, indice: i32) {
    if let Some(tela) = e.planta_dwg.tela.as_mut() {
        tela.selecionado = categoria_do_indice(categoria)
            .zip(usize::try_from(indice).ok())
            .filter(|&(c, i)| i < tela.conferencia.quantidade(c));
        tela.mensagem.clear();
    }
    espelhar(app, e);
    if let Some(tela) = e.planta_dwg.tela.as_ref() {
        preencher_campos(app, tela);
    }
}

/// Salva os números do item aberto (largura, altura, peitoril, espessura, nome, ordem, elevação).
/// Um valor inválido deixa o item como estava e explica na tela.
pub fn salvar_edicao(app: &Janela, e: &mut Estado) {
    let campos = {
        let ui = app.global::<ConferirPlantaUi>();
        [ui.get_campo_a(), ui.get_campo_b(), ui.get_campo_c()].map(|v| v.to_string())
    };
    if let Some(tela) = e.planta_dwg.tela.as_mut()
        && let Some(sel) = tela.selecionado
    {
        match aplicar_edicao(&mut tela.conferencia, sel, &campos) {
            Ok(()) => {
                tela.mensagem.clear();
                tela.aguardando_confirmacao_duvidas = false;
            }
            Err(erro) => tela.mensagem = erro,
        }
    }
    espelhar(app, e);
    if let Some(tela) = e.planta_dwg.tela.as_ref() {
        preencher_campos(app, tela);
    }
}

/// Vira o sentido de abertura da porta aberta no painel (o lado para onde ela abre).
pub fn virar_porta(app: &Janela, e: &mut Estado) {
    if let Some(tela) = e.planta_dwg.tela.as_mut()
        && let Some((CategoriaItem::Abertura, i)) = tela.selecionado
    {
        if tela.conferencia.inverter_abertura(i) {
            tela.mensagem.clear();
        } else {
            tela.mensagem = "Esta abertura não tem sentido de abertura para virar.".into();
        }
    }
    espelhar(app, e);
}

/// Troca o tipo da abertura aberta no painel: porta, janela, vão livre e de novo porta.
pub fn trocar_tipo(app: &Janela, e: &mut Estado) {
    if let Some(tela) = e.planta_dwg.tela.as_mut()
        && let Some((CategoriaItem::Abertura, i)) = tela.selecionado
        && let Some(a) = tela.conferencia.proposta.aberturas.get(i).cloned()
    {
        tela.conferencia
            .trocar_tipo_abertura(i, proximo_tipo(a.tipo));
        tela.mensagem.clear();
    }
    espelhar(app, e);
    if let Some(tela) = e.planta_dwg.tela.as_ref() {
        preencher_campos(app, tela);
    }
}

/// "Próxima dúvida": leva o painel e a rolagem ao próximo item amarelo, dando a volta no fim.
pub fn proxima_duvida(app: &Janela, e: &mut Estado) {
    if let Some(tela) = e.planta_dwg.tela.as_mut() {
        match tela.conferencia.proxima_duvida(tela.selecionado) {
            Some((c, i)) => {
                tela.selecionado = Some((c, i));
                tela.mensagem.clear();
                let linha = linha_do_item(&tela.conferencia, c, i);
                app.global::<ConferirPlantaUi>()
                    .set_rolagem(-(linha as f32) * PASSO_LINHA);
            }
            None => tela.mensagem = "Não há dúvidas pendentes.".into(),
        }
    }
    espelhar(app, e);
    if let Some(tela) = e.planta_dwg.tela.as_ref() {
        preencher_campos(app, tela);
    }
}

/// Preenche os três campos do painel com os valores do item aberto. Só roda quando o item muda
/// ou é salvo: digitar num campo não é desfeito por uma atualização da tela.
fn preencher_campos(app: &Janela, tela: &TelaPlantaAberta) {
    let ui = app.global::<ConferirPlantaUi>();
    if let Some(c) = campos_de_edicao(&tela.conferencia, tela.selecionado) {
        let [a, b, c3] = c.valores;
        ui.set_campo_a(SharedString::from(a));
        ui.set_campo_b(SharedString::from(b));
        ui.set_campo_c(SharedString::from(c3));
    } else {
        ui.set_campo_a(SharedString::default());
        ui.set_campo_b(SharedString::default());
        ui.set_campo_c(SharedString::default());
    }
}

/// Textos e valores do painel de edição do item `sel` (`None` se não há item aberto).
#[derive(Debug, Clone, PartialEq)]
struct CamposEdicao {
    titulo: String,
    rotulos: [String; 3],
    valores: [String; 3],
    pode_virar_porta: bool,
    pode_trocar_tipo: bool,
}

fn campos_de_edicao(
    conf: &EstadoConferenciaPlanta,
    sel: Option<(CategoriaItem, usize)>,
) -> Option<CamposEdicao> {
    let (categoria, i) = sel?;
    let prop = &conf.proposta;
    let sem_numeros = |titulo: String| CamposEdicao {
        titulo,
        rotulos: [String::new(), String::new(), String::new()],
        valores: [String::new(), String::new(), String::new()],
        pode_virar_porta: false,
        pode_trocar_tipo: false,
    };
    let texto = |v: f64| format!("{v}");
    match categoria {
        CategoriaItem::Parede => {
            let p = prop.paredes.get(i)?;
            Some(CamposEdicao {
                titulo: format!("Parede #{}: números", i + 1),
                rotulos: ["Espessura (mm)".into(), "Altura (mm)".into(), String::new()],
                valores: [texto(p.espessura), texto(p.altura), String::new()],
                ..sem_numeros(String::new())
            })
        }
        CategoriaItem::Abertura => {
            let a = prop.aberturas.get(i)?;
            Some(CamposEdicao {
                titulo: format!("{} #{}: números", rotulo_tipo(a.tipo), i + 1),
                rotulos: [
                    "Largura (mm)".into(),
                    "Altura (mm)".into(),
                    "Peitoril (mm)".into(),
                ],
                valores: [texto(a.largura), texto(a.altura), texto(a.peitoril)],
                pode_virar_porta: a.tipo == TipoAbertura::Porta && a.sentido.is_some(),
                pode_trocar_tipo: true,
            })
        }
        CategoriaItem::Comodo => {
            let c = prop.comodos.get(i)?;
            Some(CamposEdicao {
                titulo: format!("Cômodo #{}: nome", i + 1),
                rotulos: ["Nome do cômodo".into(), String::new(), String::new()],
                valores: [c.nome.clone(), String::new(), String::new()],
                ..sem_numeros(String::new())
            })
        }
        CategoriaItem::Pavimento => {
            let p = prop.pavimentos.get(i)?;
            Some(CamposEdicao {
                titulo: format!("Pavimento #{}: ordem e elevação", i + 1),
                rotulos: [
                    "Nome".into(),
                    "Ordem (inteiro)".into(),
                    "Elevação (mm; vazio = a definir)".into(),
                ],
                valores: [
                    p.nome.clone(),
                    p.ordem.to_string(),
                    p.elevacao.map(texto).unwrap_or_default(),
                ],
                ..sem_numeros(String::new())
            })
        }
        CategoriaItem::Escada => {
            prop.escadas.get(i)?;
            Some(sem_numeros(format!(
                "Escada #{}: só aceitar ou descartar",
                i + 1
            )))
        }
        CategoriaItem::Ponto => {
            prop.pontos.get(i)?;
            Some(sem_numeros(format!(
                "Ponto #{}: só aceitar ou descartar",
                i + 1
            )))
        }
    }
}

/// Aplica os números digitados no item `sel`. Valores inválidos não tocam no item.
fn aplicar_edicao(
    conf: &mut EstadoConferenciaPlanta,
    sel: (CategoriaItem, usize),
    campos: &[String; 3],
) -> Result<(), String> {
    let [a, b, c] = campos;
    let positivo = |t: &str, nome: &str| {
        numero(t)
            .filter(|v| *v > 0.0)
            .ok_or_else(|| format!("{nome} precisa ser um número maior que zero."))
    };
    let (categoria, i) = sel;
    match categoria {
        CategoriaItem::Parede => {
            let espessura = positivo(a, "Espessura")?;
            let altura = positivo(b, "Altura")?;
            conf.editar_parede(i, espessura, altura);
        }
        CategoriaItem::Abertura => {
            let atual = conf
                .proposta
                .aberturas
                .get(i)
                .cloned()
                .ok_or("Abertura não encontrada.")?;
            let largura = positivo(a, "Largura")?;
            let altura = positivo(b, "Altura")?;
            let peitoril = numero(c)
                .filter(|v| *v >= 0.0)
                .ok_or("Peitoril precisa ser um número igual ou maior que zero.")?;
            conf.editar_abertura(i, atual.tipo, largura, altura, peitoril, atual.sentido);
        }
        CategoriaItem::Comodo => {
            let nome = a.trim();
            if nome.is_empty() {
                return Err("O nome do cômodo não pode ficar vazio.".into());
            }
            conf.editar_comodo(i, nome);
        }
        CategoriaItem::Pavimento => {
            let ordem: i32 = b
                .trim()
                .parse()
                .map_err(|_| "Ordem precisa ser um número inteiro (0 é o térreo).".to_string())?;
            let elevacao = if c.trim().is_empty() {
                None
            } else {
                Some(numero(c).ok_or("Elevação precisa ser um número em mm.")?)
            };
            conf.editar_pavimento(i, a.trim(), ordem, elevacao);
        }
        CategoriaItem::Escada | CategoriaItem::Ponto => {
            return Err("Este item não tem números para editar.".into());
        }
    }
    Ok(())
}

/// Lê um número digitado: aceita vírgula decimal e rejeita o que não é número finito.
pub fn numero(texto: &str) -> Option<f64> {
    texto
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

fn categoria_do_indice(i: i32) -> Option<CategoriaItem> {
    match i {
        0 => Some(CategoriaItem::Parede),
        1 => Some(CategoriaItem::Abertura),
        2 => Some(CategoriaItem::Comodo),
        3 => Some(CategoriaItem::Escada),
        4 => Some(CategoriaItem::Ponto),
        5 => Some(CategoriaItem::Pavimento),
        _ => None,
    }
}

fn indice_da_categoria(c: CategoriaItem) -> i32 {
    match c {
        CategoriaItem::Parede => 0,
        CategoriaItem::Abertura => 1,
        CategoriaItem::Comodo => 2,
        CategoriaItem::Escada => 3,
        CategoriaItem::Ponto => 4,
        CategoriaItem::Pavimento => 5,
    }
}

/// Posição do item na lista da tela: as linhas das categorias anteriores vêm antes.
pub fn linha_do_item(
    conf: &EstadoConferenciaPlanta,
    categoria: CategoriaItem,
    idx: usize,
) -> usize {
    CategoriaItem::TODAS
        .iter()
        .take_while(|&&c| c != categoria)
        .map(|&c| conf.quantidade(c))
        .sum::<usize>()
        + idx
}

fn proximo_tipo(t: TipoAbertura) -> TipoAbertura {
    match t {
        TipoAbertura::Porta => TipoAbertura::Janela,
        TipoAbertura::Janela => TipoAbertura::Vao,
        TipoAbertura::Vao => TipoAbertura::Porta,
    }
}

fn rotulo_tipo(t: TipoAbertura) -> &'static str {
    match t {
        TipoAbertura::Porta => "Porta",
        TipoAbertura::Janela => "Janela",
        TipoAbertura::Vao => "Vão livre",
    }
}

/// Origem de um item para a tela: a regra, os motivos da dúvida e o selo de cada valor
/// ("altura: padrão do escritório", "espessura: do desenho").
pub fn texto_origem(
    regra: &str,
    motivos: &[CodigoDeMotivo],
    origens: &BTreeMap<String, OrigemValor>,
) -> String {
    let mut partes = vec![format!("Regra {regra}")];
    if !motivos.is_empty() {
        let lista: Vec<&str> = motivos.iter().map(|m| m.descricao()).collect();
        partes.push(format!("Motivos: {}", lista.join("; ")));
    }
    if !origens.is_empty() {
        let selos: Vec<String> = origens
            .iter()
            .map(|(campo, o)| format!("{campo}: {}", o.selo()))
            .collect();
        partes.push(selos.join(", "));
    }
    partes.join(" · ")
}

/// Nome do pavimento (ou do nível único) que a escada usa como saída ou chegada.
fn nome_do_nivel(conf: &EstadoConferenciaPlanta, idx: usize) -> String {
    let prop = &conf.proposta;
    if prop.pavimentos.is_empty() {
        prop.niveis
            .first()
            .map(|n| n.nome.clone())
            .unwrap_or_else(|| "Térreo".to_string())
    } else {
        prop.pavimentos
            .get(idx)
            .map(|p| p.nome.clone())
            .unwrap_or_else(|| "?".to_string())
    }
}

fn titulo_escada(e: &EscadaProposta, n: usize) -> String {
    let forma = match e.caminho {
        CaminhoDaEscada::Reta { .. } => "reta",
        CaminhoDaEscada::EmL { .. } => "em L",
        CaminhoDaEscada::EmU { .. } => "em U",
    };
    let tipo = match e.tipo {
        TipoDeEscada::Escada => "Escada",
        TipoDeEscada::Rampa => "Rampa",
    };
    format!(
        "{tipo} {forma} #{n} · {} degraus · largura {:.2} m",
        e.degraus,
        e.largura / 1000.0
    )
}

fn espelhar(app: &Janela, e: &Estado) {
    let ui = app.global::<ConferirPlantaUi>();
    if let Some((nome, descricao)) = e.planta_dwg.em_andamento() {
        ui.set_aberta(true);
        ui.set_lendo(true);
        ui.set_titulo(SharedString::from(format!("{descricao} planta {nome}…")));
        ui.set_resumo(SharedString::from(
            "Trabalho em segundo plano: o desenho continua respondendo. Cancelar descarta o resultado.",
        ));
        ui.set_avisos(SharedString::default());
        ui.set_mensagem(SharedString::default());
        ui.set_pode_aplicar(false);
        ui.set_duvidas_pendentes(0);
        ui.set_aguardando_confirmacao_duvidas(false);
        ui.set_selecionado_categoria(-1);
        ui.set_selecionado_indice(-1);
        ui.set_camadas(ModelRc::new(VecModel::from(Vec::<CamadaPlantaUi>::new())));
        ui.set_itens(ModelRc::new(VecModel::from(Vec::<ItemPlantaUi>::new())));
        ui.set_pavimentos(ModelRc::new(
            VecModel::from(Vec::<PavimentoPlantaUi>::new()),
        ));
        return;
    }

    let Some(tela) = e.planta_dwg.tela.as_ref() else {
        ui.set_aberta(false);
        ui.set_lendo(false);
        ui.set_selecionado_categoria(-1);
        ui.set_selecionado_indice(-1);
        return;
    };

    let conf = &tela.conferencia;
    let prop = &conf.proposta;
    ui.set_aberta(true);
    ui.set_lendo(false);
    ui.set_titulo(SharedString::from(format!(
        "Conferir planta: {}",
        tela.nome_arquivo
    )));
    ui.set_resumo(SharedString::from(format!(
        "Paredes: {} · Aberturas: {} · Cômodos: {} · Unidade: ×{:.0} mm · Escala: 1:{:.0} · Cotas conferidas: {} (falsas: {})",
        prop.paredes.len(),
        prop.aberturas.len(),
        prop.comodos.len(),
        prop.unidade_usada,
        prop.escala_usada,
        prop.resumo_cotas.conferidas,
        prop.resumo_cotas.texto_falso,
    )));

    let mut texto_avisos = String::new();
    for (i, av) in prop.avisos.iter().take(6).enumerate() {
        if i > 0 {
            texto_avisos.push('\n');
        }
        let _ = write!(&mut texto_avisos, "• {}", av.mensagem);
    }
    if prop.avisos.len() > 6 {
        let _ = write!(
            &mut texto_avisos,
            "\n… e mais {} avisos.",
            prop.avisos.len() - 6
        );
    }
    ui.set_avisos(SharedString::from(texto_avisos));
    ui.set_mensagem(SharedString::from(tela.mensagem.as_str()));
    ui.set_manter_referencia(conf.manter_referencia_dwg);
    ui.set_duvidas_pendentes(conf.total_duvidas_pendentes() as i32);
    ui.set_aguardando_confirmacao_duvidas(tela.aguardando_confirmacao_duvidas);
    ui.set_pode_aplicar(conf.total_aceitos() > 0);

    // Painel de edição: o item aberto, seus rótulos e o que o painel oferece (sem os valores).
    let edicao = campos_de_edicao(conf, tela.selecionado);
    let (sel_cat, sel_idx) = match tela.selecionado {
        Some((c, i)) if edicao.is_some() => (indice_da_categoria(c), i as i32),
        _ => (-1, -1),
    };
    ui.set_selecionado_categoria(sel_cat);
    ui.set_selecionado_indice(sel_idx);
    let (titulo, rotulos, virar, trocar) = match &edicao {
        Some(c) => (
            c.titulo.clone(),
            c.rotulos.clone(),
            c.pode_virar_porta,
            c.pode_trocar_tipo,
        ),
        None => (
            String::new(),
            [String::new(), String::new(), String::new()],
            false,
            false,
        ),
    };
    ui.set_titulo_edicao(SharedString::from(titulo));
    let [ra, rb, rc] = rotulos;
    ui.set_rotulo_a(SharedString::from(ra));
    ui.set_rotulo_b(SharedString::from(rb));
    ui.set_rotulo_c(SharedString::from(rc));
    ui.set_pode_virar_porta(virar);
    ui.set_pode_trocar_tipo(trocar);

    let camadas_ui: Vec<CamadaPlantaUi> = conf
        .camadas_do_desenho()
        .into_iter()
        .map(|c| CamadaPlantaUi {
            nome: SharedString::from(c.nome),
            quantidade: c.quantidade_entidades as i32,
            classe_indice: classe_para_indice(c.classe),
        })
        .collect();
    ui.set_camadas(ModelRc::new(VecModel::from(camadas_ui)));

    let mut itens_ui: Vec<ItemPlantaUi> = Vec::new();
    for (idx, p) in prop.paredes.iter().enumerate() {
        let comp = (p.fim.x - p.inicio.x).hypot(p.fim.y - p.inicio.y);
        let est = estado_para_indice(conf.estado_paredes[idx]);
        itens_ui.push(ItemPlantaUi {
            categoria: 0,
            indice: idx as i32,
            titulo: SharedString::from(format!("Parede #{} ({:.0} mm)", idx + 1, p.espessura)),
            detalhe: SharedString::from(format!(
                "Comprimento: {:.2} m · Altura: {:.2} m ({})",
                comp / 1000.0,
                p.altura / 1000.0,
                if p.motivos.is_empty() {
                    "Certo".to_string()
                } else {
                    format!("{} motivo(s) de dúvida", p.motivos.len())
                }
            )),
            origem: SharedString::from(texto_origem(
                &p.origem.regra,
                &p.motivos,
                &p.origem_dos_valores,
            )),
            estado: est,
        });
    }
    for (idx, a) in prop.aberturas.iter().enumerate() {
        let est = estado_para_indice(conf.estado_aberturas[idx]);
        let sentido = match a.sentido {
            Some(s) if s.abre_para_referencia => "abre para o lado de referência",
            Some(_) => "abre para o outro lado",
            None => "sem sentido de abertura",
        };
        itens_ui.push(ItemPlantaUi {
            categoria: 1,
            indice: idx as i32,
            titulo: SharedString::from(format!(
                "{} #{} ({:.0}×{:.0} mm)",
                rotulo_tipo(a.tipo),
                idx + 1,
                a.largura,
                a.altura
            )),
            detalhe: SharedString::from(format!(
                "Parede #{} · Peitoril: {:.0} mm · {sentido}",
                a.parede + 1,
                a.peitoril
            )),
            origem: SharedString::from(texto_origem(
                &a.origem.regra,
                &a.motivos,
                &a.origem_dos_valores,
            )),
            estado: est,
        });
    }
    for (idx, c) in prop.comodos.iter().enumerate() {
        let est = estado_para_indice(conf.estado_comodos[idx]);
        itens_ui.push(ItemPlantaUi {
            categoria: 2,
            indice: idx as i32,
            titulo: SharedString::from(format!("Cômodo: {}", c.nome)),
            detalhe: SharedString::from(format!("Área: {:.2} m²", c.area_m2)),
            origem: SharedString::from(texto_origem(
                &c.origem.regra,
                &c.motivos,
                &c.origem_dos_valores,
            )),
            estado: est,
        });
    }
    for (idx, e) in prop.escadas.iter().enumerate() {
        let est = estado_para_indice(conf.estado_escadas[idx]);
        let de = nome_do_nivel(conf, e.nivel_saida);
        let para = e
            .nivel_chegada
            .map(|c| nome_do_nivel(conf, c))
            .unwrap_or_else(|| "chegada desconhecida".to_string());
        itens_ui.push(ItemPlantaUi {
            categoria: 3,
            indice: idx as i32,
            titulo: SharedString::from(titulo_escada(e, idx + 1)),
            detalhe: SharedString::from(format!("De {de} para {para}")),
            origem: SharedString::from(texto_origem(
                &e.origem.regra,
                &e.motivos,
                &e.origem_dos_valores,
            )),
            estado: est,
        });
    }
    for (idx, pt) in prop.pontos.iter().enumerate() {
        let est = estado_para_indice(conf.estado_pontos[idx]);
        let apoio = match pt.apoio {
            reconhecimento::TipoApoioProposto::Parede => match pt.parede {
                Some(p) => format!("na parede #{}", p + 1),
                None => "na parede".to_string(),
            },
            reconhecimento::TipoApoioProposto::Forro => "no forro".to_string(),
            reconhecimento::TipoApoioProposto::Piso => "no piso".to_string(),
            reconhecimento::TipoApoioProposto::Solto => "solto".to_string(),
        };
        let altura = match pt.altura {
            Some(h) => format!("altura {h:.0} mm"),
            None => "altura A DEFINIR".to_string(),
        };
        itens_ui.push(ItemPlantaUi {
            categoria: 4,
            indice: idx as i32,
            titulo: SharedString::from(format!("Ponto: {} #{}", pt.tipo.nome(), idx + 1)),
            detalhe: SharedString::from(format!("{apoio} · {altura}")),
            origem: SharedString::from(texto_origem(
                &pt.origem.regra,
                &pt.motivos,
                &BTreeMap::new(),
            )),
            estado: est,
        });
    }
    for (idx, pv) in prop.pavimentos.iter().enumerate() {
        let est = estado_para_indice(conf.estado_pavimentos[idx]);
        itens_ui.push(ItemPlantaUi {
            categoria: 5,
            indice: idx as i32,
            titulo: SharedString::from(format!("Pavimento: {} (ordem {})", pv.nome, pv.ordem)),
            detalhe: SharedString::from(format!(
                "Alinhamento: ({:.0}, {:.0}) mm · {}",
                pv.deslocamento_alinhamento.x,
                pv.deslocamento_alinhamento.y,
                match pv.elevacao {
                    Some(e) => format!("elevação {:.0} mm", e),
                    None => "elevação A DEFINIR (confirme na lista)".to_string(),
                }
            )),
            origem: SharedString::from(texto_origem("PAV-01", &pv.motivos, &BTreeMap::new())),
            estado: est,
        });
    }
    ui.set_itens(ModelRc::new(VecModel::from(itens_ui)));

    let pavs_ui: Vec<PavimentoPlantaUi> = prop
        .pavimentos
        .iter()
        .map(|pv| PavimentoPlantaUi {
            nome: SharedString::from(pv.nome.as_str()),
            ordem: pv.ordem,
            detalhe: SharedString::from(format!(
                "Alinhamento: ({:.0}, {:.0}) mm · {}",
                pv.deslocamento_alinhamento.x,
                pv.deslocamento_alinhamento.y,
                match pv.elevacao {
                    Some(e) => format!("Cota {:.2} m", e / 1000.0),
                    None => "Elevação A DEFINIR".to_string(),
                }
            )),
        })
        .collect();
    ui.set_pavimentos(ModelRc::new(VecModel::from(pavs_ui)));
}

fn classe_para_indice(c: ClasseCamada) -> i32 {
    match c {
        ClasseCamada::Parede => 0,
        ClasseCamada::Porta => 1,
        ClasseCamada::Janela => 2,
        ClasseCamada::Ignorar => 3,
        ClasseCamada::Desconhecida => 4,
    }
}

fn indice_para_classe(i: i32) -> ClasseCamada {
    match i {
        0 => ClasseCamada::Parede,
        1 => ClasseCamada::Porta,
        2 => ClasseCamada::Janela,
        3 => ClasseCamada::Ignorar,
        _ => ClasseCamada::Desconhecida,
    }
}

fn estado_para_indice(e: EstadoItem) -> i32 {
    match e {
        EstadoItem::Aceito => 0,
        EstadoItem::Pendente => 1,
        EstadoItem::Rejeitado => 2,
    }
}

#[cfg(test)]
mod testes {
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    use super::{Destino, iniciar_trabalho, protegido};

    fn esperar(t: &super::Trabalho) -> super::ResultadoTrabalho {
        t.rx.recv_timeout(Duration::from_secs(10))
            .expect("o trabalho devolve um resultado")
    }

    /// I4: o reconhecimento roda numa thread de trabalho e o resultado volta por canal, sem travar
    /// quem chamou. Um erro da conta chega como erro.
    #[test]
    fn trabalho_entrega_o_erro_da_thread_pelo_canal() {
        let t = iniciar_trabalho(
            "planta".into(),
            "Reconhecendo",
            Destino::Reclassificada,
            || Err("sem arquivo".to_string()),
        );
        assert_eq!(esperar(&t).err().as_deref(), Some("sem arquivo"));
    }

    /// DXF acima de 500 MB não é lido: a planta mostra o aviso "grande demais" no lugar do desenho.
    /// Arquivo esparso de 8 TiB, que não ocupa disco.
    #[cfg(target_os = "linux")]
    #[test]
    fn dxf_acima_do_limite_vira_aviso_para_a_pessoa() {
        let pasta =
            std::env::temp_dir().join(format!("conferir-planta-dxf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        let caminho = pasta.join("enorme.dxf");
        let arquivo = std::fs::File::create(&caminho).unwrap();
        arquivo.set_len(8 << 40).unwrap();
        drop(arquivo);
        let resultado = super::ler_documento_planta(&caminho);
        let _ = std::fs::remove_dir_all(&pasta);
        let Err(erro) = resultado else {
            panic!("DXF acima do limite não pode ser lido");
        };
        assert!(erro.contains("não foi possível ler o DXF"), "{erro}");
        assert!(erro.contains("grande demais"), "{erro}");
    }

    /// I4: um pânico na thread de trabalho vira mensagem para a tela (o `protegido` vale lá também).
    #[test]
    fn trabalho_com_panico_vira_mensagem() {
        let t = iniciar_trabalho(
            "planta".into(),
            "Reprocessando",
            Destino::Reclassificada,
            || panic!("ordem não total"),
        );
        let erro = esperar(&t).err().unwrap_or_default();
        assert!(erro.contains("Falha interna"), "{erro}");
    }

    /// I4: soltar o trabalho (Cancelar, trocar ou fechar o projeto) marca o cancelamento, e a thread
    /// não manda o resultado que ainda chegar.
    #[test]
    fn soltar_o_trabalho_marca_o_cancelamento() {
        let (portao, aberto) = std::sync::mpsc::channel::<()>();
        let t = iniciar_trabalho(
            "planta".into(),
            "Reconhecendo",
            Destino::Reclassificada,
            move || {
                let _ = aberto.recv();
                Err("tarde demais".to_string())
            },
        );
        let cancelado = std::sync::Arc::clone(&t.cancelado);
        assert!(!cancelado.load(Ordering::Relaxed));
        drop(t);
        assert!(cancelado.load(Ordering::Relaxed));
        let _ = portao.send(());
    }

    /// B4: Cancelar no reprocessamento para a conta e mantém a conferência de antes.
    #[test]
    fn cancelar_o_reprocessamento_para_a_conta_e_mantem_a_conferencia() {
        use super::{EstadoConferenciaPlanta, EstadoPlantaDwg, TelaPlantaAberta};
        use modelo::Documento2D;
        use reconhecimento::PerfilDeReconhecimento;
        let mut planta = EstadoPlantaDwg {
            tela: Some(TelaPlantaAberta {
                nome_arquivo: "planta.dwg".into(),
                conferencia: EstadoConferenciaPlanta::novo(
                    Documento2D::novo(),
                    PerfilDeReconhecimento::padrao(),
                    "Teste",
                ),
                mensagem: String::new(),
                aguardando_confirmacao_duvidas: false,
                selecionado: None,
            }),
            ..EstadoPlantaDwg::default()
        };
        let trabalho = super::iniciar_trabalho_cancelavel(
            "planta.dwg".into(),
            "Reprocessando",
            Destino::Reclassificada,
            |cancelado| {
                while !cancelado.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(2));
                }
                Err("parou".to_string())
            },
        );
        let parou = std::sync::Arc::clone(&trabalho.cancelado);
        planta.trabalho = Some(trabalho);

        assert!(!planta.cancelar_o_trabalho(), "a tela fica");
        assert!(planta.tela.is_some(), "a conferência anterior segue");
        assert!(planta.trabalho.is_none());
        assert!(
            parou.load(Ordering::Relaxed),
            "a conta recebe o sinal para parar"
        );
    }

    /// B4: Cancelar na leitura (sem conferência ainda) fecha a tela e não deixa trabalho.
    #[test]
    fn cancelar_a_leitura_fecha_a_tela() {
        let mut planta = super::EstadoPlantaDwg::default();
        let (_tx, rx) = std::sync::mpsc::channel();
        planta.leitura = Some(("planta.dwg".into(), rx));
        assert!(planta.cancelar_o_trabalho());
        assert!(planta.leitura.is_none());
        assert!(!planta.ocupado());
    }

    #[test]
    fn protegido_devolve_o_valor_ou_erro_no_lugar_do_panico() {
        assert_eq!(protegido(|| 7), Ok(7));
        let erro = protegido(|| -> i32 { panic!("ordem não total") });
        assert!(
            erro.is_err(),
            "um pânico do reconhecimento vira erro na tela"
        );
    }

    use std::collections::BTreeMap;

    use modelo::{Documento2D, Fase, PontoPlanta, TipoAbertura};
    use reconhecimento::{
        AberturaProposta, CategoriaItem, Certeza, CodigoDeMotivo, EstadoConferenciaPlanta,
        EstadoItem, Origem, OrigemValor, PavimentoProposto, PerfilDeReconhecimento,
    };

    use super::{
        aplicar_edicao, campos_de_edicao, categoria_do_indice, linha_do_item, numero, texto_origem,
    };

    fn conf_vazia() -> EstadoConferenciaPlanta {
        EstadoConferenciaPlanta::novo(
            Documento2D::novo(),
            PerfilDeReconhecimento::padrao(),
            "Casa",
        )
    }

    fn origem() -> Origem {
        Origem {
            entidades: Vec::new(),
            regra: "T".into(),
        }
    }

    fn porta(largura: f64) -> AberturaProposta {
        AberturaProposta {
            parede: 0,
            tipo: TipoAbertura::Porta,
            posicao: 100.0,
            largura,
            altura: 2100.0,
            peitoril: 0.0,
            sentido: Some(modelo::SentidoAbertura {
                dobradica: modelo::LadoPorta::Esquerda,
                abre_para_referencia: true,
            }),
            fase: Fase::Existente,
            origem: origem(),
            certeza: Certeza::Duvida,
            motivos: vec![CodigoDeMotivo::VaoSemSimbolo],
            origem_dos_valores: BTreeMap::from([("altura".to_string(), OrigemValor::Perfil)]),
        }
    }

    fn pavimento(nome: &str, ordem: i32) -> PavimentoProposto {
        PavimentoProposto {
            nome: nome.into(),
            ordem,
            elevacao: None,
            deslocamento_alinhamento: PontoPlanta::novo(0.0, 0.0),
            contorno: Vec::new(),
            origem: origem(),
            certeza: Certeza::Duvida,
            motivos: vec![CodigoDeMotivo::PavimentoAConfirmar],
        }
    }

    /// I3: o painel lê número com vírgula decimal e recusa o que não é número finito.
    #[test]
    fn numero_aceita_virgula_e_recusa_o_que_nao_e_numero() {
        assert_eq!(numero("2,80"), Some(2.8));
        assert_eq!(numero(" 741 "), Some(741.0));
        assert_eq!(numero("abc"), None);
        assert_eq!(numero(""), None);
        assert_eq!(numero("NaN"), None);
        assert_eq!(numero("inf"), None);
    }

    /// I3: a linha de um item na lista soma as linhas das categorias que vêm antes dele.
    #[test]
    fn linha_do_item_soma_as_categorias_anteriores() {
        let mut conf = conf_vazia();
        conf.proposta.aberturas = vec![porta(800.0), porta(900.0)];
        conf.estado_aberturas = vec![EstadoItem::Pendente, EstadoItem::Pendente];
        conf.proposta.pavimentos = vec![pavimento("Térreo", 0)];
        conf.estado_pavimentos = vec![EstadoItem::Pendente];
        assert_eq!(linha_do_item(&conf, CategoriaItem::Parede, 0), 0);
        assert_eq!(linha_do_item(&conf, CategoriaItem::Abertura, 1), 1);
        assert_eq!(linha_do_item(&conf, CategoriaItem::Pavimento, 0), 2);
    }

    /// I3: categorias da tela e índices do Slint batem (3 = escada, 4 = ponto, 5 = pavimento).
    #[test]
    fn categoria_do_indice_bate_com_a_tela() {
        assert_eq!(categoria_do_indice(3), Some(CategoriaItem::Escada));
        assert_eq!(categoria_do_indice(4), Some(CategoriaItem::Ponto));
        assert_eq!(categoria_do_indice(5), Some(CategoriaItem::Pavimento));
        assert_eq!(categoria_do_indice(6), None);
        assert_eq!(categoria_do_indice(-1), None);
    }

    /// I3: a origem mostra a regra, os motivos e o selo de cada valor, na ordem do mapa.
    #[test]
    fn texto_origem_junta_regra_motivos_e_selos() {
        let origens = BTreeMap::from([
            ("altura".to_string(), OrigemValor::Perfil),
            ("espessura".to_string(), OrigemValor::Geometria),
        ]);
        let texto = texto_origem("ABE-02", &[CodigoDeMotivo::VaoSemSimbolo], &origens);
        assert_eq!(
            texto,
            "Regra ABE-02 · Motivos: vão sem símbolo de porta ou janela · altura: padrão do escritório, espessura: do desenho"
        );
        assert_eq!(
            texto_origem("ESC-01", &[], &BTreeMap::new()),
            "Regra ESC-01"
        );
    }

    /// I3: o painel de uma porta oferece números, virar a porta e trocar o tipo; o de um pavimento
    /// oferece nome, ordem e elevação (vazia = a definir).
    #[test]
    fn campos_de_edicao_mostram_o_que_o_item_permite() {
        let mut conf = conf_vazia();
        conf.proposta.aberturas = vec![porta(800.0)];
        conf.estado_aberturas = vec![EstadoItem::Pendente];
        conf.proposta.pavimentos = vec![pavimento("Superior", 1)];
        conf.estado_pavimentos = vec![EstadoItem::Pendente];

        let c = campos_de_edicao(&conf, Some((CategoriaItem::Abertura, 0))).expect("porta");
        assert_eq!(
            c.valores,
            ["800".to_string(), "2100".to_string(), "0".to_string()]
        );
        assert!(c.pode_virar_porta && c.pode_trocar_tipo);
        assert_eq!(c.rotulos[2], "Peitoril (mm)");

        let p = campos_de_edicao(&conf, Some((CategoriaItem::Pavimento, 0))).expect("pavimento");
        assert_eq!(
            p.valores,
            ["Superior".to_string(), "1".to_string(), String::new()]
        );
        assert!(!p.pode_virar_porta);

        assert_eq!(campos_de_edicao(&conf, None), None);
    }

    /// I3: salvar números grava na proposta e aceita o item; um valor inválido não toca no item.
    #[test]
    fn aplicar_edicao_grava_numeros_e_recusa_valor_invalido() {
        let mut conf = conf_vazia();
        conf.proposta.aberturas = vec![porta(800.0)];
        conf.estado_aberturas = vec![EstadoItem::Pendente];
        let sel = (CategoriaItem::Abertura, 0);

        let ruim = ["-5".to_string(), "2100".to_string(), "0".to_string()];
        assert!(aplicar_edicao(&mut conf, sel, &ruim).is_err());
        assert_eq!(conf.proposta.aberturas[0].largura, 800.0);
        assert_eq!(conf.estado_aberturas[0], EstadoItem::Pendente);

        let bom = ["900,5".to_string(), "2200".to_string(), "100".to_string()];
        aplicar_edicao(&mut conf, sel, &bom).expect("valores válidos");
        let a = &conf.proposta.aberturas[0];
        assert_eq!((a.largura, a.altura, a.peitoril), (900.5, 2200.0, 100.0));
        assert_eq!(conf.estado_aberturas[0], EstadoItem::Aceito);
    }

    /// I3: confirmar a elevação de um pavimento grava o valor; vazio deixa "A DEFINIR".
    #[test]
    fn aplicar_edicao_do_pavimento_aceita_ou_deixa_a_definir() {
        let mut conf = conf_vazia();
        conf.proposta.pavimentos = vec![pavimento("Superior", 1)];
        conf.estado_pavimentos = vec![EstadoItem::Pendente];
        let sel = (CategoriaItem::Pavimento, 0);

        let com = ["Piso 1".to_string(), "1".to_string(), "3000".to_string()];
        aplicar_edicao(&mut conf, sel, &com).expect("elevação confirmada");
        assert_eq!(conf.proposta.pavimentos[0].elevacao, Some(3000.0));
        assert_eq!(conf.proposta.pavimentos[0].nome, "Piso 1");
        assert_eq!(conf.estado_pavimentos[0], EstadoItem::Aceito);

        let sem = ["Piso 1".to_string(), "1".to_string(), String::new()];
        aplicar_edicao(&mut conf, sel, &sem).expect("elevação a definir");
        assert_eq!(conf.proposta.pavimentos[0].elevacao, None);

        let ordem_ruim = ["Piso 1".to_string(), "um".to_string(), String::new()];
        assert!(aplicar_edicao(&mut conf, sel, &ordem_ruim).is_err());
    }

    /// N6: a mensagem nomeia o botão que existe na tela ("Descartar") e diz os motivos da recusa.
    #[test]
    fn n6_mensagem_das_escadas_devolvidas_nomeia_o_botao_descartar() {
        let msg = super::mensagem_das_escadas_devolvidas(2);
        assert!(msg.contains("2 escada(s)"), "{msg}");
        assert!(msg.contains("Descarte-as"), "o botão é Descartar: {msg}");
        assert!(!msg.contains("Rejeite"), "não existe botão Rejeitar: {msg}");
        assert!(
            msg.contains("sem subir"),
            "a recusa também vem de não subir: {msg}"
        );
        assert!(msg.contains("fora das faixas"), "{msg}");
    }
}
