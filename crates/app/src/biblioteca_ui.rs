//! A biblioteca da empresa na janela (PR 9): o diálogo "Guardar na biblioteca da empresa", a edição e a exclusão
//! de um item, a inserção de um item num projeto e a leitura da pasta. A decisão (origem, filtros, grade, textos)
//! mora em `biblioteca_tela`; aqui se liga tudo à janela.
//!
//! Tudo que toca o disco roda numa thread de trabalho: a leitura da pasta (com o sha256 do GLB), a medição, a
//! miniatura (com a GPU), a gravação, a edição, a exclusão e a leitura de um item para inserir. A thread manda o
//! resultado por um canal, e um tique da janela (dez vezes por segundo, `TIQUE`) o recolhe na thread da interface.
//! Nada disso trava a janela; uma pasta fora do ar vira mensagem.

use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use acervo::{Apoio, Subcategoria};
use editor::biblioteca::{
    CacheDeLeitura, ErroBiblioteca, ItemDaBiblioteca, ItemLido, Lido, Medida, Problema,
};
use editor::biblioteca_empresa::{
    DadosDoObjetoGuardado, PedidoDeGuardar, apoio_inicial, credito_do_item,
    id_do_item_pelo_arquivo, medida_do_glb,
};
use editor::{Configuracao, Item, Selecao, Sessao};
use modelo::{Id, ObjetoMalha, Recurso};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use vista3d::wgpu;

use crate::arquivo_ui::Ctx;
use crate::biblioteca_tela::{self};
use crate::{
    BibliotecaUi, Estado, Janela, acervo_ui, configuracao_disco, importacao_fundo, miniatura_objeto,
};

/// De quanto em quanto tempo o tique recolhe os resultados das threads (dez vezes por segundo).
pub const TIQUE: Duration = Duration::from_millis(100);

/// Qualidade do JPEG da miniatura do item (a mesma do acervo).
const QUALIDADE_JPEG: u8 = 90;

/// O estado da biblioteca da empresa na janela. Fica em `Estado`; quem lê e escreve é a thread da interface.
#[derive(Default)]
pub struct EstadoDaBiblioteca {
    /// A pasta em uso (`None`: este computador não tem onde guardar a configuração e a pessoa não escolheu).
    pasta: Option<PathBuf>,
    /// Se a pasta em uso é a padrão (a pessoa não escolheu outra): pasta padrão ausente é biblioteca vazia.
    padrao: bool,
    /// A leitura da pasta guardada entre as leituras (por data e tamanho), compartilhada com a thread.
    cache: Arc<Mutex<CacheDeLeitura>>,
    /// De qual pasta é o `cache`: outra pasta começa com um cache novo (I5).
    cache_da_pasta: Option<PathBuf>,
    /// Os itens bons da última leitura, na ordem do nome.
    lido: Lido,
    /// Por que a pasta não abre agora (a tela mostra o motivo); `None`: abriu.
    erro: Option<String>,
    leitura: Option<Receiver<Result<Lido, ErroBiblioteca>>>,
    /// Se a pasta já foi lida (com ou sem erro) nesta sessão. Objeto sem código só lê a lista se ela nunca foi lida (S5).
    lida: bool,

    // ---- guardar
    /// O objeto que está sendo guardado (para preparar de novo se a gravação falhar).
    guardar_id: Option<Id<ObjetoMalha>>,
    /// O pedido pronto para guardar: o GLB do objeto, já medido. `None` enquanto mede, ou se não pode guardar.
    guardar_pedido: Option<PedidoDeGuardar>,
    medida: Option<Receiver<(Result<Medida, String>, PedidoDeGuardar)>>,
    guardar: Option<Receiver<Result<ItemDaBiblioteca, String>>>,

    // ---- editar e excluir (o id da grade, sem o prefixo, do item escolhido)
    editar_id: Option<String>,
    editar: Option<Receiver<Result<(), String>>>,
    excluir_id: Option<String>,
    excluir_nome: String,
    excluir: Option<Receiver<Result<(), String>>>,

    /// A origem que o diálogo de guardar espera da leitura da biblioteca (T1): o objeto, e os campos como a tela os
    /// pôs ao abrir. Quando a leitura chega, os campos que a pessoa não mexeu ganham a origem.
    origem_pendente: Option<OrigemPendente>,
}

/// O que a tela de guardar espera da biblioteca (ver [`EstadoDaBiblioteca::origem_pendente`]).
struct OrigemPendente {
    id: Id<ObjetoMalha>,
    ao_abrir: CamposDoGuardar,
    apoio_da_receita: bool,
    /// O que a espera diz: "…achar a fonte e a licença", ou só "…achar o apoio" quando o crédito já traz as duas.
    espera: &'static str,
    /// Se a origem trava o Guardar até chegar. Objeto com código trava; objeto sem código lê em segundo plano e não
    /// trava (S5): a origem entra nos campos se chegar antes de a pessoa digitar.
    bloqueia: bool,
}

/// Por que o pedido de guardar não sai agora (ver [`EstadoDaBiblioteca::tirar_pedido`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recusa {
    /// Uma gravação já está em curso.
    Ocupado,
    /// A origem da biblioteca ainda está sendo lida. Guardar agora gravaria o item sem o crédito e sem aviso (Q1).
    OrigemPendente,
    /// O objeto ainda não foi medido (ou o pedido não existe).
    SemMedida,
}

impl EstadoDaBiblioteca {
    /// Entrega o pedido de guardar só se a origem já foi resolvida (lida, ou falhou) e a medida chegou. É a única
    /// porta do pedido: o botão Guardar e o clique passam por aqui (PR 9 M2).
    pub fn tirar_pedido(&mut self, ocupado: bool) -> Result<PedidoDeGuardar, Recusa> {
        if ocupado {
            return Err(Recusa::Ocupado);
        }
        if self.origem_pendente.as_ref().is_some_and(|p| p.bloqueia) {
            return Err(Recusa::OrigemPendente);
        }
        self.guardar_pedido.take().ok_or(Recusa::SemMedida)
    }

    /// O que o diálogo mostra de espera e se o botão Guardar liga: (texto da espera, pronto). Pronto quer dizer que a
    /// medida chegou e a origem já foi resolvida; os dois chegam em qualquer ordem (Q1).
    pub fn espera(&self) -> (String, bool) {
        let travando = self.origem_pendente.as_ref().filter(|p| p.bloqueia);
        let texto = travando
            .map(|pendente| pendente.espera.to_owned())
            .unwrap_or_default();
        let pronto =
            biblioteca_tela::pode_guardar(self.guardar_pedido.is_some(), travando.is_some());
        (texto, pronto)
    }
}

impl EstadoDaBiblioteca {
    /// Os itens bons da última leitura (na ordem do nome).
    pub fn itens(&self) -> &[editor::biblioteca::ItemLido] {
        &self.lido.itens
    }

    /// Por que a pasta não abre agora, para a grade do acervo (vazio: abre, ou não há o que dizer).
    pub fn aviso(&self) -> String {
        self.erro.clone().unwrap_or_default()
    }

    /// Os itens que estão na pasta e não puderam ser lidos, com a pasta e o motivo (I3).
    pub fn problemas(&self) -> &[Problema] {
        &self.lido.problemas
    }

    /// O item da biblioteca com esse id (sem o prefixo da grade), se está na última leitura.
    pub fn item(&self, id: &str) -> Option<&editor::biblioteca::ItemLido> {
        self.lido.itens.iter().find(|i| i.item.id == id)
    }
}

/// A pasta da biblioteca desta configuração (a escolhida, ou a padrão).
pub fn pasta_da(configuracao: &Configuracao) -> Option<PathBuf> {
    biblioteca_tela::pasta_efetiva(
        configuracao.pasta_da_biblioteca(),
        configuracao_disco::pasta_de_configuracao(),
    )
}

/// Se a pasta da biblioteca é a padrão (a pessoa não escolheu outra em Dados do escritório).
pub fn pasta_e_padrao(configuracao: &Configuracao) -> bool {
    configuracao.pasta_da_biblioteca().is_none()
}

/// A pasta em uso agora: relida da configuração, porque a pessoa pode ter escolhido outra em Dados do escritório
/// depois da última leitura da tela do acervo.
fn pasta_em_uso(e: &mut Estado) -> Option<PathBuf> {
    e.biblioteca.pasta = pasta_da(e.projeto.sessao.configuracao());
    e.biblioteca.pasta.clone()
}

/// A decoração com modelo selecionada, se é só uma. Luminária (que a bandeja também chama de decoração, sem modelo) não
/// conta: só o `Item::Decoracao`.
fn decoracao_unica(selecao: &Selecao) -> Option<Id<ObjetoMalha>> {
    let mut itens = selecao.itens();
    match (itens.next(), itens.next()) {
        (Some(Item::Decoracao(id)), None) => Some(id),
        _ => None,
    }
}

/// O item Móveis > Guardar na biblioteca da empresa só liga com uma decoração com modelo (um objeto importado)
/// selecionada, no padrão dos outros itens do menu. Modelo livre, vários objetos, móvel, luminária ou nada: desligado.
pub fn pode_guardar_pelo_menu(selecao: &Selecao) -> bool {
    decoracao_unica(selecao).is_some()
}

/// Põe no menu o estado do item Guardar (ver [`pode_guardar_pelo_menu`]). Chamada sempre que a seleção muda.
pub fn espelhar_menu(app: &Janela, sessao: &Sessao) {
    app.global::<BibliotecaUi>()
        .set_pode_guardar_pelo_menu(pode_guardar_pelo_menu(sessao.selecao()));
}

/// Liga os callbacks da global `BibliotecaUi` (o diálogo de guardar, de editar e de excluir).
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<BibliotecaUi>();
    // As listas dos diálogos (subcategoria e apoio) são fixas: põe uma vez.
    ui.set_subcategorias(textos_da_lista(
        Subcategoria::TODAS.iter().map(|s| s.rotulo()),
    ));
    ui.set_apoios(textos_da_lista(
        biblioteca_tela::APOIOS.iter().map(|a| a.rotulo()),
    ));
    {
        let ctx = ctx.clone();
        ui.on_abrir_guardar(move || {
            ctx.com_estado_e_janela(abrir_guardar);
        });
    }
    {
        let ctx = ctx.clone();
        app.global::<crate::DecoracaoUi>()
            .on_guardar_na_biblioteca(move || {
                ctx.com_estado_e_janela(abrir_guardar);
            });
    }
    {
        let ctx = ctx.clone();
        ui.on_guardar_confirmar(move || {
            ctx.com_estado_e_janela(confirmar_guardar);
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_guardar_cancelar(move || {
            ctx.com_estado_e_janela(|app, e| {
                if !app.global::<BibliotecaUi>().get_guardar_ocupado() {
                    app.global::<BibliotecaUi>().set_guardar_aberto(false);
                    app.global::<BibliotecaUi>().set_guardar_espera("".into());
                    e.biblioteca.guardar_pedido = None;
                    e.biblioteca.guardar_id = None;
                    e.biblioteca.origem_pendente = None;
                }
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_editar_confirmar(move || {
            ctx.com_estado_e_janela(confirmar_editar);
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_editar_cancelar(move || {
            ctx.com_estado_e_janela(|app, e| {
                if !app.global::<BibliotecaUi>().get_editar_ocupado() {
                    app.global::<BibliotecaUi>().set_editar_aberto(false);
                    e.biblioteca.editar_id = None;
                }
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_excluir_confirmar(move || {
            ctx.com_estado_e_janela(confirmar_excluir);
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_excluir_cancelar(move || {
            ctx.com_estado_e_janela(|app, e| {
                if !app.global::<BibliotecaUi>().get_excluir_ocupado() {
                    app.global::<BibliotecaUi>().set_excluir_aberto(false);
                    e.biblioteca.excluir_id = None;
                }
            });
        });
    }
}

/// O tique da biblioteca: recolhe o que as threads devolveram e leva para a janela.
pub fn tique(ctx: &Ctx) {
    ctx.com_estado_e_janela(|app, e| {
        let mut mudou = false;
        if let Some(resultado) = recolher(&mut e.biblioteca.leitura) {
            mudou = true;
            let (lido, erro) = match resultado {
                Ok(resultado) => {
                    biblioteca_tela::resultado_da_leitura(resultado, e.biblioteca.padrao)
                }
                Err(()) => (
                    Lido::default(),
                    Some("A leitura da biblioteca parou sem resposta.".to_owned()),
                ),
            };
            e.biblioteca.lido = lido;
            e.biblioteca.erro = erro;
            e.biblioteca.lida = true;
            origem_chegou(app, e);
        }
        if let Some(resultado) = recolher(&mut e.biblioteca.medida) {
            mudou = true;
            receber_medida(app, e, resultado);
        }
        if let Some(resultado) = recolher(&mut e.biblioteca.guardar) {
            mudou = true;
            receber_guardar(app, e, resultado);
        }
        if let Some(resultado) = recolher(&mut e.biblioteca.editar) {
            mudou = true;
            receber_editar(app, e, resultado);
        }
        if let Some(resultado) = recolher(&mut e.biblioteca.excluir) {
            mudou = true;
            receber_excluir(app, e, resultado);
        }
        if mudou {
            // Uma vez, no fim: a medida, a origem e a gravação mexem no botão e na espera (PR 9 M2).
            atualizar_espera(app, e);
            acervo_ui::atualizar_se_aberta(app, e);
            crate::redesenhar(app, e);
        }
    });
}

/// O resultado de uma thread, se chegou: `Some(Ok(v))` com o valor; `Some(Err(()))` se a thread sumiu sem
/// resposta (e o canal é descartado). `None` enquanto não chegou (ou não há thread).
fn recolher<T>(canal: &mut Option<Receiver<T>>) -> Option<Result<T, ()>> {
    let rx = canal.as_ref()?;
    match rx.try_recv() {
        Ok(v) => {
            *canal = None;
            Some(Ok(v))
        }
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => {
            *canal = None;
            Some(Err(()))
        }
    }
}

// ------------------------------------------------------------------ pasta e leitura

/// Relê a pasta da biblioteca numa thread de trabalho. Se já há leitura em curso, a nova a substitui (a antiga
/// descarta o resultado ao terminar). Sem pasta, diz o motivo.
pub fn recarregar(e: &mut Estado) {
    let pasta = pasta_da(e.projeto.sessao.configuracao());
    e.biblioteca.pasta = pasta.clone();
    e.biblioteca.padrao = pasta_e_padrao(e.projeto.sessao.configuracao());
    let Some(pasta) = pasta else {
        e.biblioteca.lido = Lido::default();
        e.biblioteca.erro = Some(
            "Este computador não tem onde guardar a biblioteca. Escolha uma pasta em Dados do escritório."
                .into(),
        );
        e.biblioteca.leitura = None;
        return;
    };
    cache_para_a_pasta(
        &mut e.biblioteca.cache,
        &mut e.biblioteca.cache_da_pasta,
        &pasta,
    );
    let cache = Arc::clone(&e.biblioteca.cache);
    let (envio, recebe) = mpsc::channel();
    thread::spawn(move || {
        let resultado = {
            let mut c = cache.lock().unwrap_or_else(|erro| erro.into_inner());
            editor::biblioteca::ler_com_cache(&pasta, &mut c)
        };
        let _ = envio.send(resultado);
    });
    e.biblioteca.leitura = Some(recebe);
}

/// O cache da leitura para a pasta: outra pasta começa com um cache novo (I5), porque a cópia de uma biblioteca tem
/// os mesmos nomes, tamanhos e datas. A trava do cache antigo não é esperada pela leitura nova (se a pasta antiga está
/// pendurada na rede, a antiga é descartada quando voltar).
fn cache_para_a_pasta(
    cache: &mut Arc<Mutex<CacheDeLeitura>>,
    cache_da_pasta: &mut Option<PathBuf>,
    pasta: &Path,
) {
    if cache_da_pasta.as_deref() != Some(pasta) {
        *cache = Arc::new(Mutex::new(CacheDeLeitura::default()));
        *cache_da_pasta = Some(pasta.to_path_buf());
    }
}

// ------------------------------------------------------------------ guardar

/// Abre o diálogo para a decoração selecionada: confere se pode guardar (a quarentena escreve o motivo) e mede o
/// modelo numa thread (a medida aparece quando ela termina). Sem decoração selecionada, diz o que falta.
pub fn abrir_guardar(app: &Janela, e: &mut Estado) {
    let Some(id) = decoracao_unica(e.projeto.sessao.selecao()) else {
        e.projeto.sessao.definir_mensagem(
            "Selecione uma decoração com modelo (um objeto importado) para guardar na biblioteca da empresa.".to_owned(),
        );
        crate::redesenhar(app, e);
        return;
    };
    let nome = e
        .projeto
        .sessao
        .projeto()
        .malhas()
        .obter(id)
        .map(|m| m.nome.clone())
        .unwrap_or_default();
    let receita = e.projeto.sessao.objeto_parametrico(id).is_some();
    // A origem de um item da empresa precisa da lista da biblioteca. Sem a lista (a leitura só acontece ao abrir o
    // Acervo), lê em segundo plano e a origem entra quando chegar (T1). Não achada ou ambígua: avisa (T3).
    let pode = e.projeto.sessao.pode_guardar_objeto(id);
    let codigo = codigo_da_empresa_do_objeto(&e.projeto.sessao, id);
    let trava = espera_a_origem(codigo.as_deref(), &e.biblioteca, pode.is_ok());
    // Sem código no nome, a origem vem do GLB (Q3): se a lista nunca foi lida, lê em segundo plano sem travar o Guardar
    // (S5). A origem entra nos campos que a pessoa não mexeu, se chegar; senão, o aviso normal.
    let em_segundo_plano =
        pode.is_ok() && codigo.is_none() && precisa_ler_sem_codigo(&e.biblioteca);
    let pendente = trava || em_segundo_plano;
    let apoio_da_receita =
        apoio_inicial(e.projeto.sessao.objeto_parametrico(id).as_ref()).is_some();
    let (origem, sem_origem) =
        origem_e_aviso(origem_do_objeto(&e.projeto.sessao, id, &e.biblioteca));
    let ui = app.global::<BibliotecaUi>();
    ui.set_guardar_nome(nome.as_str().into());
    ui.set_guardar_subcategoria(biblioteca_tela::indice_da_subcategoria(if receita {
        Subcategoria::Eletro
    } else {
        Subcategoria::Decoracao
    }));
    // O apoio começa pela receita, senão pelo item de origem (acervo ou biblioteca); sem nada disso não há palpite, e a
    // tela avisa que o campo é para conferir. A fonte e a licença vêm da origem, se o objeto veio de lá.
    let (apoio, sabido) = biblioteca_tela::apoio_de_partida(
        e.projeto.sessao.objeto_parametrico(id).as_ref(),
        origem.apoio,
    );
    let ao_abrir = CamposDoGuardar {
        fonte: origem.fonte.clone().unwrap_or_default(),
        licenca: origem.licenca.clone().unwrap_or_default(),
        apoio: biblioteca_tela::indice_do_apoio(apoio),
    };
    ui.set_guardar_apoio(ao_abrir.apoio);
    ui.set_guardar_fonte(ao_abrir.fonte.as_str().into());
    ui.set_guardar_licenca(ao_abrir.licenca.as_str().into());
    // Com a leitura pendente, o aviso do crédito espera a leitura (senão diria "não achado" antes de ler). O aviso do
    // apoio já aparece se a leitura não trava o botão (M1).
    ui.set_guardar_aviso(aviso_da_abertura(sabido, pendente, trava, sem_origem).into());
    ui.set_guardar_fonte_do_credito(origem.fonte_do_credito);
    ui.set_guardar_licenca_do_credito(origem.licenca_do_credito);
    ui.set_guardar_ocupado(false);
    e.biblioteca.guardar_pedido = None;
    e.biblioteca.guardar_id = Some(id);
    e.biblioteca.medida = None;
    // Com fonte e licença do crédito, a origem só traz o apoio: a espera fala só dele (D5).
    e.biblioteca.origem_pendente = pendente.then_some(OrigemPendente {
        id,
        ao_abrir,
        apoio_da_receita,
        espera: espera_ao_abrir(&origem),
        bloqueia: trava,
    });
    if pendente {
        recarregar(e);
    }
    match pode {
        Err(motivo) => {
            ui.set_guardar_motivo(motivo.to_string().into());
            ui.set_guardar_medida("".into());
            ui.set_guardar_pronto(false);
        }
        Ok(()) => {
            ui.set_guardar_motivo("".into());
            ui.set_guardar_medida("Medindo…".into());
            ui.set_guardar_pronto(false);
            match preparar(&e.projeto.sessao, id) {
                Ok(pedido) => {
                    let (envio, recebe) = mpsc::channel();
                    thread::spawn(move || {
                        let medida = medida_do_glb(pedido.glb());
                        let _ = envio.send((medida.map_err(|m| m.to_string()), pedido));
                    });
                    e.biblioteca.medida = Some(recebe);
                }
                Err(motivo) => {
                    ui.set_guardar_aviso(motivo.into());
                    ui.set_guardar_medida("".into());
                }
            }
        }
    }
    ui.set_guardar_aberto(true);
    // Sem pasta, não há leitura para chegar: a origem é dada agora (a biblioteca está vazia).
    if pendente && e.biblioteca.leitura.is_none() {
        origem_chegou(app, e);
    }
    atualizar_espera(app, e);
    crate::redesenhar(app, e);
}

/// Põe no diálogo a espera da origem (a mensagem enquanto lê) e se o botão Guardar liga: a medida chegou e a origem
/// já foi resolvida (Q1). Chamada sempre que a medida, a origem ou a gravação mudam.
fn atualizar_espera(app: &Janela, e: &Estado) {
    let ui = app.global::<BibliotecaUi>();
    let (texto, pronto) = e.biblioteca.espera();
    ui.set_guardar_espera(texto.as_str().into());
    ui.set_guardar_pronto(pronto);
}

/// De onde veio um objeto guardado: o crédito (fonte e licença) e o apoio do item de origem. Vazio se não veio de
/// nenhum dos dois.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Origem {
    pub fonte: Option<String>,
    pub licenca: Option<String>,
    pub apoio: Option<Apoio>,
    /// A fonte vem do crédito do objeto: o diálogo a põe só para leitura, para não contradizer o crédito (M2). Crédito
    /// sem fonte deixa o campo editável, com a da lista (D3).
    pub fonte_do_credito: bool,
    /// A licença vem do crédito do objeto (mesma regra da fonte, D3).
    pub licenca_do_credito: bool,
    /// O crédito que o item de origem traz (`None`: sem crédito, ou fora da lista). Ele completa o crédito do objeto
    /// só se é o mesmo (V1), e o autor só passa com o crédito inteiro (S2, V4).
    pub credito_do_item: Option<modelo::CreditoDoObjeto>,
    /// O que o diálogo avisa sobre a origem (E2, S2, S4, S6, S9). `None` quando não há o que avisar.
    pub aviso: Option<SemOrigem>,
}

/// Por que a origem de um item da empresa não pôde ser dada (T3), ou o que pedir para conferir (S4, S6, S9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemOrigem {
    /// O item está na lista, mas o modelo dele não confere com o objeto. Sem receita, é o aviso geral.
    NaoAchada,
    /// O item está na lista com outro modelo, e o objeto veio de uma receita: o modelo gerado pela receita pode ter
    /// mudado (Q5). O texto é próprio, para não dizer "não achamos este item" de um item que pode existir.
    ReceitaNaoAchada,
    /// O item que o nome do objeto traz saiu da biblioteca da empresa (S4): aviso próprio, não o de "não achamos".
    ItemExcluido,
    /// A pasta da biblioteca não abriu: não houve comparação nenhuma, então o aviso diz isso (S4).
    PastaFechada,
    /// O item de origem tem crédito de autor, que não passa para este objeto (S2).
    CreditoDoItem,
    /// Falta a fonte ou a licença: o crédito do objeto está incompleto, ou os itens iguais da lista não trazem nenhuma
    /// das duas (S6, S9). Pede para preencher, sem dizer que o item não existe.
    Incompleta,
    /// A fonte já vem do crédito do objeto (travada) e só a licença falta: o aviso pede a licença, e não a fonte (F2).
    FaltaLicenca,
    /// Mais de um item da lista tem o mesmo GLB, e eles não dizem a mesma fonte, licença e crédito: a origem seria de
    /// um deles, e a tela não sabe qual.
    Ambigua,
    /// O item está na pasta da biblioteca, mas a leitura não pôde lê-lo (ficou em `problemas`): ele não saiu da
    /// biblioteca (V2).
    NaoLido,
}

/// A origem do objeto `id`, pelo nome do arquivo do projeto. Um item da biblioteca da empresa se acha pelo código que o
/// nome traz (N11: assim o crédito sobrevive a guardar de novo); um item do acervo, pelo id do acervo. Sem origem
/// nenhuma (objeto que não veio de lá), `Ok` com nada. Um item da empresa que não se acha ou é ambíguo é `Err` (T3).
pub fn origem_do_objeto(
    s: &Sessao,
    id: Id<ObjetoMalha>,
    biblioteca: &EstadoDaBiblioteca,
) -> Result<Origem, SemOrigem> {
    let pela_lista = origem_pela_lista(s, id, biblioteca);
    let Some(credito) = s
        .projeto()
        .malhas()
        .obter(id)
        .and_then(|m| m.credito.as_ref())
    else {
        return pela_lista;
    };
    // Com crédito no objeto, fonte e licença são as dele (M2). Campo vazio no crédito só se completa com o crédito do
    // item de origem certa (o do código, ou o do acervo), e só se for o mesmo crédito (V1): item sem crédito, ou com
    // outro, é outra origem de dados, e o campo fica vazio e o aviso pede para preencher (S2, na dúvida, avisa e
    // deixa vazio). A lista dá também o apoio. Item que não se acha na lista só avisa quando o crédito está
    // incompleto (E2).
    let fonte = texto_do_credito(&credito.fonte);
    let licenca = texto_do_credito(&credito.licenca);
    let mesmo_credito = origem_certa(s, id)
        && pela_lista
            .as_ref()
            .ok()
            .and_then(|o| o.credito_do_item.as_ref())
            .is_some_and(|do_item| credito_bate(credito, do_item));
    let da_lista = pela_lista.as_ref().ok().filter(|_| mesmo_credito);
    let fonte_final = fonte
        .clone()
        .or_else(|| da_lista.and_then(|o| o.fonte.clone()));
    let licenca_final = licenca
        .clone()
        .or_else(|| da_lista.and_then(|o| o.licenca.clone()));
    let completo = fonte_final.is_some() && licenca_final.is_some();
    let aviso = match &pela_lista {
        // Item com autor: o autor só passa com o crédito dele inteiro no objeto (S2, V4). Com a fonte travada (o
        // crédito do objeto a traz), o autor não se escreve no campo: o aviso fala só do que falta (F2).
        Ok(origem)
            if origem
                .credito_do_item
                .as_ref()
                .is_some_and(|do_item| autor_nao_passa(credito, do_item)) =>
        {
            if fonte.is_none() {
                Some(SemOrigem::CreditoDoItem)
            } else if completo {
                None
            } else {
                Some(SemOrigem::FaltaLicenca)
            }
        }
        Ok(_) if !completo => Some(SemOrigem::Incompleta),
        Err(motivo) if !completo => Some(*motivo),
        _ => None,
    };
    Ok(Origem {
        fonte_do_credito: fonte.is_some(),
        licenca_do_credito: licenca.is_some(),
        fonte: fonte_final,
        licenca: licenca_final,
        apoio: pela_lista.as_ref().ok().and_then(|o| o.apoio),
        credito_do_item: pela_lista
            .as_ref()
            .ok()
            .and_then(|o| o.credito_do_item.clone()),
        aviso,
    })
}

/// Se a origem do objeto é a certa: o nome do arquivo traz o código de um item da empresa (a primeira ordem de
/// [`origem_pela_lista`]). Só essa origem completa o crédito incompleto do objeto (S2); um item achado só pelo GLB pode
/// ser de outra origem. O acervo não entra: o item dele não traz crédito (`credito_do_item` é `None`), então nunca
/// completaria um campo (V1).
fn origem_certa(s: &Sessao, id: Id<ObjetoMalha>) -> bool {
    let Some(recurso) = recurso_do_objeto(s, id) else {
        return false;
    };
    id_do_item_pelo_arquivo(&recurso.nome_original).is_some()
}

/// A origem e o aviso que o diálogo usa, do resultado de [`origem_do_objeto`]. Sem origem, o motivo vira o aviso.
fn origem_e_aviso(resultado: Result<Origem, SemOrigem>) -> (Origem, Option<SemOrigem>) {
    match resultado {
        Ok(origem) => {
            let aviso = origem.aviso;
            (origem, aviso)
        }
        Err(motivo) => (Origem::default(), Some(motivo)),
    }
}

/// O texto de um campo do crédito, sem espaço nas pontas; vazio vale como ausente.
fn texto_do_credito(texto: &str) -> Option<String> {
    Some(texto.trim())
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
}

/// A origem pela lista da biblioteca e pelo nome do arquivo (sem o crédito do objeto).
fn origem_pela_lista(
    s: &Sessao,
    id: Id<ObjetoMalha>,
    biblioteca: &EstadoDaBiblioteca,
) -> Result<Origem, SemOrigem> {
    let Some(recurso) = recurso_do_objeto(s, id) else {
        return Ok(Origem::default());
    };
    // Hashes a tentar, nesta ordem: a primeira tentativa que acha a origem vale.
    let hashes = hashes_da_origem(s, id, recurso);
    if let Some(codigo) = id_do_item_pelo_arquivo(&recurso.nome_original) {
        let receita = s.objeto_parametrico(id).is_some();
        let mut resultado = Err(SemOrigem::NaoAchada);
        for &hash in &hashes {
            resultado = origem_da_empresa(codigo, hash, biblioteca.itens());
            if !matches!(resultado, Err(SemOrigem::NaoAchada)) {
                break;
            }
        }
        return resultado
            .map_err(|motivo| motivo_do_item_da_empresa(motivo, codigo, receita, biblioteca));
    }
    if let Some(origem) = origem_do_acervo_instalado(&recurso.nome_original) {
        return Ok(origem);
    }
    // Sem código no nome (o objeto importado de novo, ou inserido com o nome antigo do arquivo), a origem é a do item
    // da lista com o mesmo GLB, se ela é clara (Q3). "Não achou" é `Ok` vazio: segue para o próximo hash.
    let mut resultado = Ok(Origem::default());
    for &hash in &hashes {
        resultado = origem_pelo_sha256(hash, biblioteca.itens());
        if !matches!(&resultado, Ok(origem) if *origem == Origem::default()) {
            break;
        }
    }
    resultado
}

/// A origem de um objeto do acervo instalado, pelo nome do arquivo do projeto. `None` se o nome não é de um item dele.
fn origem_do_acervo_instalado(nome_original: &str) -> Option<Origem> {
    let acervo = crate::acervo_app::instalado()?;
    let id_do_acervo = biblioteca_tela::id_do_acervo_pelo_arquivo(nome_original)?;
    let item = acervo.item(&id_do_acervo)?;
    let (fonte, licenca, apoio) = biblioteca_tela::origem_do_item_do_acervo(
        &item.fonte,
        &item.autor,
        &item.url,
        &item.licenca,
        item.apoio,
    );
    Some(Origem {
        fonte,
        licenca,
        apoio,
        fonte_do_credito: false,
        licenca_do_credito: false,
        credito_do_item: None,
        aviso: None,
    })
}

/// O motivo que a tela mostra quando o item da empresa do código não dá origem (S4). Cada causa tem o seu aviso: a
/// pasta não abriu (nada foi comparado); o item saiu da lista; o item está na lista com outro modelo (a receita
/// regenerada, ou não). `motivo` diferente de "não achado" (ambíguo) passa como está.
fn motivo_do_item_da_empresa(
    motivo: SemOrigem,
    codigo: &str,
    receita: bool,
    biblioteca: &EstadoDaBiblioteca,
) -> SemOrigem {
    if motivo != SemOrigem::NaoAchada {
        return motivo;
    }
    if biblioteca.erro.is_some() {
        return SemOrigem::PastaFechada;
    }
    if biblioteca.item(codigo).is_none() {
        // Na pasta, mas estragado: a leitura o deixou em `problemas` (V2). Senão, saiu da biblioteca.
        return if biblioteca.problemas().iter().any(|p| p.pasta == codigo) {
            SemOrigem::NaoLido
        } else {
            SemOrigem::ItemExcluido
        };
    }
    if receita {
        SemOrigem::ReceitaNaoAchada
    } else {
        motivo
    }
}

/// Os itens da lista que têm o mesmo GLB (sha256) que o objeto.
fn mesmo_glb<'a>(sha256_do_objeto: &str, itens: &'a [ItemLido]) -> Vec<&'a ItemLido> {
    itens
        .iter()
        .filter(|lido| lido.item.glb_sha256 == sha256_do_objeto)
        .collect()
}

/// A origem de um item da empresa (código `codigo`, do nome do arquivo) para um objeto com o sha256 `sha256_do_objeto`.
/// Um item só com o mesmo GLB vale se é o do código (T3): dois itens com GLB igual dividiriam o crédito do primeiro.
/// Vários com o mesmo GLB valem se dizem a mesma fonte, licença e crédito (Q4). O item do código tem de estar entre
/// eles (S1): sem ele, o objeto não é desse item, e a origem seria de outro (a licença do outro, sem aviso). Em dúvida,
/// nada: a tela deixa os campos vazios e avisa.
pub fn origem_da_empresa(
    codigo: &str,
    sha256_do_objeto: &str,
    itens: &[ItemLido],
) -> Result<Origem, SemOrigem> {
    let grupo = mesmo_glb(sha256_do_objeto, itens);
    if !grupo.iter().any(|lido| lido.item.id == codigo) {
        return Err(SemOrigem::NaoAchada);
    }
    origem_do_grupo(&grupo, Some(codigo))
}

/// A origem de um objeto sem código no nome (Q3): o item da lista com o mesmo GLB, se ele é claro. Sem item com o
/// mesmo GLB, não há origem (`Ok` com nada).
fn origem_pelo_sha256(sha256_do_objeto: &str, itens: &[ItemLido]) -> Result<Origem, SemOrigem> {
    let grupo = mesmo_glb(sha256_do_objeto, itens);
    if grupo.is_empty() {
        return Ok(Origem::default());
    }
    origem_do_grupo(&grupo, None)
}

/// A origem de um grupo de itens com o mesmo GLB (Q4). Se todos dizem a mesma fonte, licença e crédito, a origem é
/// essa, e não é ambígua. O apoio é o do item do código; sem ele, o apoio comum a todos, se há um. Senão, é ambíguo.
/// Com crédito de autor no item, fonte e licença são as do crédito (S2), e o aviso diz que o autor não passa. Itens
/// iguais sem fonte nem licença pedem para preencher (S9).
fn origem_do_grupo(grupo: &[&ItemLido], codigo: Option<&str>) -> Result<Origem, SemOrigem> {
    let Some(primeiro) = grupo.first() else {
        return Ok(Origem::default());
    };
    let mesma_origem = grupo.iter().all(|lido| {
        lido.item.fonte == primeiro.item.fonte
            && lido.item.licenca == primeiro.item.licenca
            && lido.item.credito == primeiro.item.credito
    });
    if !mesma_origem {
        return Err(SemOrigem::Ambigua);
    }
    let apoio = match codigo.and_then(|c| grupo.iter().find(|lido| lido.item.id == c)) {
        Some(do_codigo) => Some(do_codigo.item.apoio),
        None => grupo
            .iter()
            .all(|lido| lido.item.apoio == primeiro.item.apoio)
            .then_some(primeiro.item.apoio),
    };
    let credito = credito_do_item(&primeiro.item);
    let fonte = credito
        .as_ref()
        .and_then(|c| texto_do_credito(&c.fonte))
        .or_else(|| primeiro.item.fonte.as_deref().and_then(texto_do_credito));
    let licenca = credito
        .as_ref()
        .and_then(|c| texto_do_credito(&c.licenca))
        .or_else(|| primeiro.item.licenca.as_deref().and_then(texto_do_credito));
    // Só o autor não passa para o objeto sem o crédito dele (V4): crédito sem autor não tem o que avisar.
    let aviso = if credito.as_ref().is_some_and(|c| !c.autor.trim().is_empty()) {
        Some(SemOrigem::CreditoDoItem)
    } else if grupo.len() > 1 && fonte.is_none() && licenca.is_none() {
        Some(SemOrigem::Incompleta)
    } else {
        None
    };
    Ok(Origem {
        fonte,
        licenca,
        apoio,
        fonte_do_credito: false,
        licenca_do_credito: false,
        credito_do_item: credito,
        aviso,
    })
}

/// O crédito do objeto diz o mesmo que o do item em cada campo que o objeto traz (V1). Campo vazio no objeto não
/// conta: o que falta não contradiz o item.
fn credito_bate(do_objeto: &modelo::CreditoDoObjeto, do_item: &modelo::CreditoDoObjeto) -> bool {
    let bate = |a: &str, b: &str| a.trim().is_empty() || a.trim() == b.trim();
    bate(&do_objeto.fonte, &do_item.fonte)
        && bate(&do_objeto.licenca, &do_item.licenca)
        && bate(&do_objeto.autor, &do_item.autor)
        && bate(&do_objeto.titulo, &do_item.titulo)
        && bate(&do_objeto.url, &do_item.url)
}

/// O autor do item não passa para o objeto: o item tem autor, e o crédito do objeto não traz esse autor igual, ou
/// não diz o mesmo que o item (S2, V4). Com o crédito inteiro do item no objeto, o autor passou.
fn autor_nao_passa(do_objeto: &modelo::CreditoDoObjeto, do_item: &modelo::CreditoDoObjeto) -> bool {
    let autor = do_item.autor.trim();
    !autor.is_empty() && !(do_objeto.autor.trim() == autor && credito_bate(do_objeto, do_item))
}

/// O recurso (o arquivo do projeto) de um objeto de malha, se ele existe.
fn recurso_do_objeto(s: &Sessao, id: Id<ObjetoMalha>) -> Option<&Recurso> {
    let malha = s.projeto().malhas().obter(id)?;
    s.projeto().recursos().obter(malha.recurso)
}

/// Os sha256 em que a origem procura o item da lista, nesta ordem. Projeto antigo com `recurso_original`: só o
/// dele. Senão, o do arquivo que a pessoa trouxe (`arquivo_original`), se há, e o do recurso em uso.
fn hashes_da_origem<'a>(s: &'a Sessao, id: Id<ObjetoMalha>, recurso: &'a Recurso) -> Vec<&'a str> {
    let Some(malha) = s.projeto().malhas().obter(id) else {
        return vec![recurso.hash.as_str()];
    };
    if let Some(original) = malha
        .recurso_original
        .and_then(|r| s.projeto().recursos().obter(r))
    {
        return vec![original.hash.as_str()];
    }
    let mut hashes = Vec::with_capacity(2);
    if let Some(arquivo) = &malha.arquivo_original {
        hashes.push(arquivo.sha256.as_str());
    }
    hashes.push(recurso.hash.as_str());
    hashes
}

/// O código do item da empresa que o nome do arquivo do objeto traz (`None` se o objeto não veio da empresa).
fn codigo_da_empresa_do_objeto(s: &Sessao, id: Id<ObjetoMalha>) -> Option<String> {
    let recurso = recurso_do_objeto(s, id)?;
    id_do_item_pelo_arquivo(&recurso.nome_original).map(str::to_owned)
}

/// Se a tela de guardar precisa ler a biblioteca para achar a origem: o arquivo traz o código de um item da empresa
/// e esse item não está na última leitura (T1). Sem código, ou com o item já lido, não há o que ler.
pub fn precisa_ler_para_a_origem(codigo: Option<&str>, biblioteca: &EstadoDaBiblioteca) -> bool {
    codigo.is_some_and(|codigo| biblioteca.item(codigo).is_none())
}

/// O texto do aviso de apoio desconhecido no diálogo de guardar.
const AVISO_SEM_APOIO: &str = "Não deu para saber o apoio deste objeto: confira o campo Apoio.";

/// O aviso do crédito que não foi achado (ou é ambíguo) no diálogo de guardar (T3).
fn aviso_do_credito(motivo: SemOrigem) -> &'static str {
    match motivo {
        SemOrigem::NaoAchada => {
            "O modelo deste objeto é diferente do item guardado: confira a fonte e a licença."
        }
        SemOrigem::ReceitaNaoAchada => {
            "O modelo da receita não confere com o item guardado: confira a fonte e a licença."
        }
        SemOrigem::ItemExcluido => {
            "Este item não está na biblioteca da empresa: confira a fonte e a licença."
        }
        SemOrigem::NaoLido => {
            "Este item da biblioteca da empresa não pôde ser lido: confira a fonte e a licença."
        }
        SemOrigem::PastaFechada => {
            "A biblioteca da empresa não abriu, então não deu para conferir o item: confira a fonte e a licença."
        }
        SemOrigem::CreditoDoItem => {
            "O item igual da biblioteca tem autor, e o nome dele não vem junto: escreva o autor no campo Fonte."
        }
        SemOrigem::Incompleta => "Falta a fonte ou a licença deste modelo: preencha o que falta.",
        SemOrigem::FaltaLicenca => "Falta a licença deste modelo: preencha o campo Licença.",
        SemOrigem::Ambigua => {
            "Este modelo é igual a mais de um item da biblioteca: confira a fonte e a licença."
        }
    }
}

/// A espera que o diálogo mostra enquanto a biblioteca é lida (D5): com fonte e licença do crédito, só falta o apoio.
fn espera_ao_abrir(origem: &Origem) -> &'static str {
    if origem.fonte_do_credito && origem.licenca_do_credito {
        biblioteca_tela::AVISO_LENDO_APOIO
    } else {
        biblioteca_tela::AVISO_LENDO_ORIGEM
    }
}

/// O aviso do diálogo de guardar: o que já estava (sem o aviso de apoio, que é refeito), o apoio desconhecido se
/// ele ainda não se sabe, e o crédito não achado. Vazio se nada disso.
pub fn aviso_do_guardar(
    anterior: &str,
    apoio_sabido: bool,
    sem_origem: Option<SemOrigem>,
) -> String {
    let mut texto = anterior.replace(AVISO_SEM_APOIO, "").trim().to_owned();
    let mut juntar = |trecho: &str| {
        if !texto.is_empty() {
            texto.push(' ');
        }
        texto.push_str(trecho);
    };
    if !apoio_sabido {
        juntar(AVISO_SEM_APOIO);
    }
    if let Some(motivo) = sem_origem {
        juntar(aviso_do_credito(motivo));
    }
    texto
}

/// O aviso do diálogo ao abrir. Com a origem que trava o botão (`pendente`), o aviso de apoio e o do crédito esperam a
/// leitura: a origem que chegar refaz os dois (PR 9 M1). Sem a espera, é o aviso de sempre.
pub fn aviso_ao_abrir(apoio_sabido: bool, pendente: bool, sem_origem: Option<SemOrigem>) -> String {
    if pendente {
        String::new()
    } else {
        aviso_do_guardar("", apoio_sabido, sem_origem)
    }
}

/// O aviso que o diálogo mostra ao abrir, com a origem que espera (M1). Se a espera trava o botão (objeto com código),
/// o aviso espera a leitura. Se não trava (objeto sem código, lido em segundo plano), o aviso de apoio já aparece, e só
/// o do crédito espera a leitura; a origem que chegar refaz os dois.
pub fn aviso_da_abertura(
    apoio_sabido: bool,
    pendente: bool,
    trava: bool,
    sem_origem: Option<SemOrigem>,
) -> String {
    aviso_ao_abrir(
        apoio_sabido,
        trava,
        if pendente { None } else { sem_origem },
    )
}

/// Se o diálogo espera a leitura da biblioteca para dar a origem. Objeto que não pode ser guardado (quarentena,
/// partes ocultas) não espera: o motivo já está na tela, e "Lendo a biblioteca…" só confundiria (PR 9 m2).
pub fn espera_a_origem(
    codigo: Option<&str>,
    biblioteca: &EstadoDaBiblioteca,
    pode_guardar: bool,
) -> bool {
    pode_guardar && precisa_ler_para_a_origem(codigo, biblioteca)
}

/// Se o objeto sem código no nome precisa que a lista seja lida para dar a origem (S5): ela nunca foi lida, está sendo
/// lida agora, ou a última leitura falhou (F4: falha não conta como lida, e o próximo Guardar tenta de novo). Não trava
/// o Guardar (ver [`OrigemPendente::bloqueia`]).
pub fn precisa_ler_sem_codigo(biblioteca: &EstadoDaBiblioteca) -> bool {
    !biblioteca.lida || biblioteca.erro.is_some() || biblioteca.leitura.is_some()
}

/// Os campos do diálogo de guardar que a origem pode preencher (fonte, licença e a posição do apoio na lista).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CamposDoGuardar {
    pub fonte: String,
    pub licenca: String,
    pub apoio: i32,
}

/// O que a origem põe nos campos quando ela chega depois de o diálogo abrir (T1). Campo que a pessoa mexeu (está
/// diferente de como a tela o pôs ao abrir) fica como está. O apoio da receita não muda. A origem sem fonte ou sem
/// apoio não apaga o que já está no campo.
pub fn campos_ao_chegar_a_origem(
    ao_abrir: &CamposDoGuardar,
    agora: &CamposDoGuardar,
    origem: &Origem,
    apoio_da_receita: bool,
) -> CamposDoGuardar {
    // Se a pessoa digitou em Fonte ou em Licença, a origem não põe nada nos dois campos: a licença do mesmo GLB não
    // entra sozinha quando só a fonte foi escrita (F3).
    let mexeu = agora.fonte != ao_abrir.fonte || agora.licenca != ao_abrir.licenca;
    let texto = |posto: &String, digitado: &String, da_origem: &Option<String>| {
        if !mexeu && digitado == posto {
            da_origem.clone().unwrap_or_else(|| digitado.clone())
        } else {
            digitado.clone()
        }
    };
    let apoio = match origem.apoio {
        Some(apoio) if !apoio_da_receita && agora.apoio == ao_abrir.apoio => {
            biblioteca_tela::indice_do_apoio(apoio)
        }
        _ => agora.apoio,
    };
    CamposDoGuardar {
        fonte: texto(&ao_abrir.fonte, &agora.fonte, &origem.fonte),
        licenca: texto(&ao_abrir.licenca, &agora.licenca, &origem.licenca),
        apoio,
    }
}

/// A leitura da biblioteca chegou: a origem que o diálogo de guardar esperava entra nos campos que a pessoa não
/// mexeu (T1). Sem o item (não achado, ambíguo, ou a pasta não abriu), o aviso diz que a fonte e a licença precisam
/// ser conferidas. Sem nada pendente, não faz nada. Com uma gravação em curso, a origem fica pendente e entra quando
/// a gravação falhar (Q1, em `receber_guardar`).
fn origem_chegou(app: &Janela, e: &mut Estado) {
    let ui = app.global::<BibliotecaUi>();
    let agora = CamposDoGuardar {
        fonte: ui.get_guardar_fonte().to_string(),
        licenca: ui.get_guardar_licenca().to_string(),
        apoio: ui.get_guardar_apoio(),
    };
    let Some((novos, aviso)) = origem_que_chega(
        &mut e.biblioteca,
        &e.projeto.sessao,
        ui.get_guardar_aberto(),
        ui.get_guardar_ocupado(),
        agora,
        ui.get_guardar_aviso().as_ref(),
    ) else {
        return;
    };
    ui.set_guardar_fonte(novos.fonte.as_str().into());
    ui.set_guardar_licenca(novos.licenca.as_str().into());
    ui.set_guardar_apoio(novos.apoio);
    ui.set_guardar_aviso(aviso.as_str().into());
}

/// O que a chegada da origem faz com a espera, sem a janela (F7): devolve os campos e o aviso novos quando a origem
/// entra, e `None` quando ela espera ou não há o que entrar. Espera enquanto a leitura ainda está em curso (F1: uma
/// gravação que falha antes de a lista chegar não gasta a origem com a lista vazia) e durante uma gravação em curso
/// (Q1). Sem o diálogo deste objeto, a origem é descartada.
pub fn origem_que_chega(
    biblioteca: &mut EstadoDaBiblioteca,
    s: &Sessao,
    aberto: bool,
    ocupado: bool,
    agora: CamposDoGuardar,
    aviso: &str,
) -> Option<(CamposDoGuardar, String)> {
    if biblioteca.leitura.is_some() {
        return None;
    }
    let id = biblioteca.origem_pendente.as_ref()?.id;
    let destino =
        biblioteca_tela::destino_da_origem(aberto, ocupado, biblioteca.guardar_id == Some(id));
    if destino == biblioteca_tela::DestinoDaOrigem::Esperar {
        return None;
    }
    let pendente = biblioteca.origem_pendente.take()?;
    if destino == biblioteca_tela::DestinoDaOrigem::Descartar {
        return None;
    }
    let (origem, sem_origem) = origem_e_aviso(origem_do_objeto(s, pendente.id, biblioteca));
    let novos = campos_ao_chegar_a_origem(
        &pendente.ao_abrir,
        &agora,
        &origem,
        pendente.apoio_da_receita,
    );
    let sabido = pendente.apoio_da_receita || origem.apoio.is_some();
    Some((novos, aviso_do_guardar(aviso, sabido, sem_origem)))
}

/// O pedido de guardar do objeto (sem os dados ainda; eles entram ao guardar).
fn preparar(s: &Sessao, id: Id<ObjetoMalha>) -> Result<PedidoDeGuardar, String> {
    s.preparar_guardar_objeto(id, &dados_vazios())
        .map_err(|erro| erro.to_string())
}

fn dados_vazios() -> DadosDoObjetoGuardado {
    DadosDoObjetoGuardado {
        nome: String::new(),
        subcategoria: Subcategoria::Decoracao,
        apoio: Apoio::Chao,
        fonte: None,
        licenca: None,
    }
}

fn receber_medida(
    app: &Janela,
    e: &mut Estado,
    resultado: Result<(Result<Medida, String>, PedidoDeGuardar), ()>,
) {
    let ui = app.global::<BibliotecaUi>();
    match resultado {
        Ok((Ok(medida), pedido)) => {
            ui.set_guardar_medida(biblioteca_tela::medidas_da_empresa(medida).into());
            e.biblioteca.guardar_pedido = Some(pedido);
        }
        Ok((Err(motivo), _)) => {
            ui.set_guardar_medida("".into());
            ui.set_guardar_aviso(format!("Não foi possível medir o objeto: {motivo}").into());
        }
        Err(()) => {
            ui.set_guardar_medida("".into());
            ui.set_guardar_aviso("A medição parou sem resposta.".into());
        }
    }
}

/// Guarda com os dados do diálogo. A gravação e a miniatura rodam na thread de trabalho; o pedido sai do diálogo
/// (se a gravação falha, ele é preparado de novo ao receber o erro).
fn confirmar_guardar(app: &Janela, e: &mut Estado) {
    let ui = app.global::<BibliotecaUi>();
    let pedido = match e.biblioteca.tirar_pedido(ui.get_guardar_ocupado()) {
        Ok(pedido) => pedido,
        Err(Recusa::Ocupado) => return,
        // O botão já fica desligado enquanto a origem é lida (Q1); isto só segura um clique que chegue mesmo assim.
        Err(Recusa::OrigemPendente) => {
            ui.set_guardar_aviso("Espere a biblioteca terminar de ser lida para guardar.".into());
            return;
        }
        Err(Recusa::SemMedida) => {
            ui.set_guardar_aviso("Ainda não dá para guardar: o objeto está sendo medido.".into());
            return;
        }
    };
    let Some(pasta) = pasta_em_uso(e) else {
        e.biblioteca.guardar_pedido = Some(pedido);
        ui.set_guardar_aviso(
            "Este computador não tem onde guardar a biblioteca. Escolha uma pasta em Dados do escritório."
                .into(),
        );
        return;
    };
    let texto = |t: SharedString| {
        let t = t.to_string();
        (!t.trim().is_empty()).then_some(t)
    };
    let dados = DadosDoObjetoGuardado {
        nome: ui.get_guardar_nome().to_string(),
        subcategoria: biblioteca_tela::subcategoria_do_indice(ui.get_guardar_subcategoria())
            .unwrap_or(Subcategoria::Decoracao),
        apoio: biblioteca_tela::apoio_do_indice(ui.get_guardar_apoio()).unwrap_or(Apoio::Chao),
        fonte: texto(ui.get_guardar_fonte()),
        licenca: texto(ui.get_guardar_licenca()),
    };
    let pedido = pedido.com_dados(dados);
    let gpu = e.imagem.gpu.clone();
    let padrao = pasta_e_padrao(e.projeto.sessao.configuracao());
    let (envio, recebe) = mpsc::channel();
    thread::spawn(move || {
        let resultado = gravar_na_pasta(&pasta, padrao, pedido, |glb| gerar_miniatura(glb, gpu));
        let _ = envio.send(resultado);
    });
    e.biblioteca.guardar = Some(recebe);
    ui.set_guardar_ocupado(true);
    ui.set_guardar_aviso("".into());
}

/// Grava o pedido na pasta (roda na thread de trabalho). Só a pasta padrão é criada, e só por este pedido (I6): a
/// escolhida que não existe dá erro na gravação, e não é criada, para não aparecer uma pasta local no lugar de uma rede
/// desmontada.
pub fn gravar_na_pasta(
    pasta: &Path,
    padrao: bool,
    pedido: PedidoDeGuardar,
    miniatura: impl FnOnce(&[u8]) -> Option<Vec<u8>>,
) -> Result<ItemDaBiblioteca, String> {
    if padrao {
        editor::biblioteca::criar_pasta_padrao(pasta).map_err(|erro| erro.to_string())?;
    }
    pedido
        .executar(pasta, miniatura)
        .map_err(|erro| erro.to_string())
}

fn receber_guardar(
    app: &Janela,
    e: &mut Estado,
    resultado: Result<Result<ItemDaBiblioteca, String>, ()>,
) {
    let ui = app.global::<BibliotecaUi>();
    ui.set_guardar_ocupado(false);
    match resultado {
        Ok(Ok(item)) => {
            ui.set_guardar_aberto(false);
            e.biblioteca.guardar_id = None;
            e.biblioteca.origem_pendente = None;
            e.projeto.sessao.definir_mensagem(format!(
                "Guardado na biblioteca da empresa: {}. Os projetos não mudam.",
                item.nome
            ));
            recarregar(e);
        }
        Ok(Err(motivo)) => {
            ui.set_guardar_aviso(motivo.into());
            repreparar(e);
        }
        Err(()) => {
            ui.set_guardar_aviso("A gravação parou sem resposta.".into());
            repreparar(e);
        }
    }
    // A leitura que chegou durante a gravação entra agora (Q1): a segunda tentativa leva o crédito.
    origem_chegou(app, e);
}

/// Depois de uma gravação que falhou, o pedido volta para o diálogo (com o mesmo objeto), para a pessoa tentar
/// de novo sem reabrir.
fn repreparar(e: &mut Estado) {
    let Some(id) = e.biblioteca.guardar_id else {
        return;
    };
    if let Ok(pedido) = preparar(&e.projeto.sessao, id) {
        e.biblioteca.guardar_pedido = Some(pedido);
    }
}

/// A miniatura do objeto, na thread de trabalho: o desenho com a GPU e o JPEG. Sem GPU, `None` (o item é guardado
/// sem miniatura). Um pânico no desenho também vira `None`, e a thread segue.
fn gerar_miniatura(glb: &[u8], gpu: Option<(wgpu::Device, wgpu::Queue)>) -> Option<Vec<u8>> {
    let gpu = gpu?;
    std::panic::catch_unwind(AssertUnwindSafe(|| {
        let cena = importador::gltf::ler_glb(glb, &importador::Opcoes::da_versao_limpa()).ok()?;
        let mut desenhador = None;
        let imagem = miniatura_objeto::desenhar_com_gpu(&mut desenhador, Some(&gpu), &cena).ok()?;
        vista3d::miniatura::codificar_jpeg(&imagem, QUALIDADE_JPEG).ok()
    }))
    .ok()
    .flatten()
}

fn textos_da_lista<'a>(textos: impl Iterator<Item = &'a str>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        textos.map(SharedString::from).collect::<Vec<_>>(),
    ))
}

// ------------------------------------------------------------------ editar

/// Abre o diálogo de editar para o item da empresa escolhido na grade do acervo.
pub fn abrir_editar(app: &Janela, e: &mut Estado) {
    let Some(id) = e
        .acervo
        .selecionado()
        .and_then(biblioteca_tela::id_da_biblioteca)
        .map(str::to_owned)
    else {
        return;
    };
    let Some(lido) = e.biblioteca.item(&id).cloned() else {
        e.projeto
            .sessao
            .definir_mensagem("Este item não está mais na biblioteca da empresa.".to_owned());
        crate::redesenhar(app, e);
        return;
    };
    let ui = app.global::<BibliotecaUi>();
    ui.set_editar_nome(lido.item.nome.as_str().into());
    ui.set_editar_subcategoria(biblioteca_tela::indice_da_subcategoria(
        lido.item.subcategoria,
    ));
    ui.set_editar_aviso("".into());
    ui.set_editar_ocupado(false);
    e.biblioteca.editar_id = Some(id);
    ui.set_editar_aberto(true);
    crate::redesenhar(app, e);
}

fn confirmar_editar(app: &Janela, e: &mut Estado) {
    let ui = app.global::<BibliotecaUi>();
    if ui.get_editar_ocupado() {
        return;
    }
    let (Some(id), Some(pasta)) = (e.biblioteca.editar_id.clone(), pasta_em_uso(e)) else {
        return;
    };
    let nome = ui.get_editar_nome().to_string();
    let subcategoria = biblioteca_tela::subcategoria_do_indice(ui.get_editar_subcategoria())
        .unwrap_or(Subcategoria::Decoracao);
    let (envio, recebe) = mpsc::channel();
    thread::spawn(move || {
        let resultado = editor::biblioteca::editar(&pasta, &id, &nome, subcategoria)
            .map(|_| ())
            .map_err(|erro| erro.to_string());
        let _ = envio.send(resultado);
    });
    e.biblioteca.editar = Some(recebe);
    ui.set_editar_ocupado(true);
    ui.set_editar_aviso("".into());
}

fn receber_editar(app: &Janela, e: &mut Estado, resultado: Result<Result<(), String>, ()>) {
    let ui = app.global::<BibliotecaUi>();
    ui.set_editar_ocupado(false);
    match resultado {
        Ok(Ok(())) => {
            ui.set_editar_aberto(false);
            e.biblioteca.editar_id = None;
            e.projeto
                .sessao
                .definir_mensagem("Item da biblioteca da empresa atualizado.".to_owned());
            recarregar(e);
        }
        Ok(Err(motivo)) => ui.set_editar_aviso(motivo.into()),
        Err(()) => ui.set_editar_aviso("A gravação parou sem resposta.".into()),
    }
}

// ------------------------------------------------------------------ excluir

/// Abre a confirmação para excluir o item da empresa escolhido.
pub fn abrir_excluir(app: &Janela, e: &mut Estado) {
    let Some(id) = e
        .acervo
        .selecionado()
        .and_then(biblioteca_tela::id_da_biblioteca)
        .map(str::to_owned)
    else {
        return;
    };
    let Some(lido) = e.biblioteca.item(&id).cloned() else {
        e.projeto
            .sessao
            .definir_mensagem("Este item não está mais na biblioteca da empresa.".to_owned());
        crate::redesenhar(app, e);
        return;
    };
    let ui = app.global::<BibliotecaUi>();
    ui.set_excluir_nome(lido.item.nome.as_str().into());
    ui.set_excluir_aviso("".into());
    ui.set_excluir_ocupado(false);
    e.biblioteca.excluir_nome = lido.item.nome.clone();
    e.biblioteca.excluir_id = Some(id);
    ui.set_excluir_aberto(true);
    crate::redesenhar(app, e);
}

fn confirmar_excluir(app: &Janela, e: &mut Estado) {
    let ui = app.global::<BibliotecaUi>();
    if ui.get_excluir_ocupado() {
        return;
    }
    let (Some(id), Some(pasta)) = (e.biblioteca.excluir_id.clone(), pasta_em_uso(e)) else {
        return;
    };
    let (envio, recebe) = mpsc::channel();
    thread::spawn(move || {
        let resultado = editor::biblioteca::excluir(&pasta, &id)
            .map(|_| ())
            .map_err(|erro| erro.to_string());
        let _ = envio.send(resultado);
    });
    e.biblioteca.excluir = Some(recebe);
    ui.set_excluir_ocupado(true);
    ui.set_excluir_aviso("".into());
}

fn receber_excluir(app: &Janela, e: &mut Estado, resultado: Result<Result<(), String>, ()>) {
    let ui = app.global::<BibliotecaUi>();
    ui.set_excluir_ocupado(false);
    match resultado {
        Ok(Ok(())) => {
            ui.set_excluir_aberto(false);
            let nome = std::mem::take(&mut e.biblioteca.excluir_nome);
            e.biblioteca.excluir_id = None;
            e.acervo.limpar_escolha();
            e.projeto.sessao.definir_mensagem(format!(
                "{nome} saiu da biblioteca da empresa. Os projetos que usam o objeto não mudam."
            ));
            recarregar(e);
        }
        Ok(Err(motivo)) => ui.set_excluir_aviso(motivo.into()),
        Err(()) => ui.set_excluir_aviso("A exclusão parou sem resposta.".into()),
    }
}

// ------------------------------------------------------------------ inserir da empresa

/// Insere no projeto o item da empresa escolhido na grade (`id_na_grade`, com o prefixo). A inserção é a mesma
/// leitura em segundo plano dos objetos do acervo ([`importacao_fundo::comecar_da_biblioteca`]): ocupa a leitura em
/// curso (progresso, Cancelar, e a troca de projeto a solta). Com a tela do acervo aberta, ela fecha ao dar certo.
pub fn inserir_da_empresa(app: &Janela, e: &mut Estado, id_na_grade: &str) {
    let Some(id) = biblioteca_tela::id_da_biblioteca(id_na_grade).map(str::to_owned) else {
        return;
    };
    let (Some(pasta), Some(item)) = (
        pasta_em_uso(e),
        e.biblioteca.item(&id).map(|l| l.item.clone()),
    ) else {
        e.projeto
            .sessao
            .definir_mensagem("Este item não está mais na biblioteca da empresa.".to_owned());
        e.acervo
            .mostrar_aviso("Este item não está mais na biblioteca da empresa.".to_owned());
        acervo_ui::atualizar(app, e);
        return;
    };
    importacao_fundo::comecar_da_biblioteca(app, e, pasta, item);
}

/// A pasta da biblioteca mudou (pelo diálogo de dados do escritório): relê a pasta nova.
pub fn pasta_mudou(e: &mut Estado) {
    recarregar(e);
}

#[cfg(test)]
mod testes {
    use super::*;
    use acervo::Subcategoria;
    use editor::biblioteca::{NovoItem, ler};
    use editor::biblioteca_empresa::medida_do_glb;
    use importador::recursos::SemRecursos;

    /// Uma pasta da biblioteca do teste, que ainda não existe (cada teste tem a sua).
    fn pasta_nova(nome: &str) -> PathBuf {
        let pasta =
            std::env::temp_dir().join(format!("biblioteca-ui-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        pasta
    }

    /// Um GLB de fogão (o objeto de teste de toda a tela de guardar).
    fn glb_de_teste() -> Vec<u8> {
        objetos::gerar_glb(&objetos::padrao(&modelo::TipoParametrico::Fogao {
            bocas: 4,
        }))
        .unwrap()
    }

    /// Um pedido de guardar de um objeto importado como decoração (o que o diálogo prepara).
    fn pedido_de_teste(nome: &str) -> PedidoDeGuardar {
        let mut s = Sessao::nova();
        let id = s
            .importar_decoracao(&glb_de_teste(), "fogao.glb", &SemRecursos)
            .unwrap();
        s.preparar_guardar_objeto(
            id,
            &DadosDoObjetoGuardado {
                nome: nome.to_owned(),
                subcategoria: Subcategoria::Decoracao,
                apoio: Apoio::Chao,
                fonte: None,
                licenca: None,
            },
        )
        .unwrap()
    }

    #[test]
    fn cache_de_outra_pasta_comeca_novo_e_a_mesma_pasta_reaproveita() {
        // I5: a leitura guardada é da pasta em que foi feita. Mesma pasta: o mesmo cache. Outra: cache novo.
        let mut cache = Arc::new(Mutex::new(CacheDeLeitura::default()));
        let mut da_pasta = None;
        cache_para_a_pasta(&mut cache, &mut da_pasta, Path::new("/biblioteca/a"));
        let primeiro = Arc::clone(&cache);
        cache_para_a_pasta(&mut cache, &mut da_pasta, Path::new("/biblioteca/a"));
        assert!(
            Arc::ptr_eq(&primeiro, &cache),
            "a mesma pasta reaproveita o cache"
        );
        cache_para_a_pasta(&mut cache, &mut da_pasta, Path::new("/biblioteca/b"));
        assert!(
            !Arc::ptr_eq(&primeiro, &cache),
            "outra pasta começa com cache novo"
        );
    }

    #[test]
    fn guardar_em_pasta_escolhida_ausente_nao_a_cria() {
        // I6: só a pasta padrão é criada, e só por pedido. A escolhida que não existe dá erro e não aparece.
        let pasta = pasta_nova("ausente");
        assert!(gravar_na_pasta(&pasta, false, pedido_de_teste("Mesa"), |_| None).is_err());
        assert!(
            !pasta.exists(),
            "a pasta escolhida não pode ser criada ao guardar"
        );
    }

    #[test]
    fn guardar_na_pasta_padrao_cria_a_pasta_e_grava() {
        let pasta = pasta_nova("padrao");
        let item = gravar_na_pasta(&pasta, true, pedido_de_teste("Mesa"), |_| None).unwrap();
        assert_eq!(item.nome, "Mesa");
        assert_eq!(ler(&pasta).unwrap().itens.len(), 1);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn objeto_inserido_da_empresa_acha_credito_e_apoio_do_item_de_origem() {
        // N11 e N3: o GLB que entra da biblioteca leva o código do item no nome. Assim o objeto acha o crédito (fonte,
        // licença) e o apoio do item, mesmo depois de guardado de novo (antes o arquivo virava objeto-da-biblioteca.glb
        // e o crédito se perdia). Lustre da empresa (apoio teto).
        let pasta = pasta_nova("origem-empresa");
        editor::biblioteca::criar_pasta_padrao(&pasta).unwrap();
        let glb = glb_de_teste();
        let item = editor::biblioteca::guardar(
            &pasta,
            &NovoItem {
                nome: "Lustre da sala".into(),
                subcategoria: Subcategoria::Luminaria,
                apoio: Apoio::Teto,
                medida_mm: medida_do_glb(&glb).unwrap(),
                fonte: Some("Fornecedor de teste".into()),
                licenca: Some("CC-BY-4.0".into()),
                receita: None,
                credito: None,
            },
            &glb,
            None,
        )
        .unwrap();
        let biblioteca = EstadoDaBiblioteca {
            lido: ler(&pasta).unwrap(),
            ..Default::default()
        };
        let bytes = editor::biblioteca::ler_glb(&pasta, &item.id).unwrap();
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let novo = s.inserir_item_da_biblioteca(&item, &bytes, None).unwrap();
        assert_eq!(
            origem_do_objeto(&s, novo, &biblioteca),
            Ok(Origem {
                fonte: Some("Fornecedor de teste".into()),
                licenca: Some("CC-BY-4.0".into()),
                apoio: Some(Apoio::Teto),
                fonte_do_credito: false,
                licenca_do_credito: false,
                credito_do_item: None,
                aviso: None,
            })
        );
        // O item da empresa está na lista: não há o que ler de novo.
        assert!(!precisa_ler_para_a_origem(Some(&item.id), &biblioteca));
        // Sem o item na última leitura da biblioteca, a origem não se acha (T1 lê de novo; T3 avisa).
        assert_eq!(
            origem_do_objeto(&s, novo, &EstadoDaBiblioteca::default()),
            Err(SemOrigem::ItemExcluido)
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    /// Um item da empresa com crédito (fonte "Exemplo", CC-BY 4.0) e fonte própria "Fornecedor de teste", guardado em
    /// `pasta`. O GLB é o de teste.
    fn item_com_credito(pasta: &Path) -> editor::biblioteca::ItemDaBiblioteca {
        editor::biblioteca::criar_pasta_padrao(pasta).unwrap();
        let glb = glb_de_teste();
        let credito = modelo::CreditoDoObjeto {
            titulo: "Cadeira (original)".into(),
            autor: "Maria de Teste".into(),
            url: "https://exemplo.org/cadeira".into(),
            licenca: "CC-BY-4.0".into(),
            alterado: "malha simplificada no Axiordos Arq".into(),
            fonte: "Exemplo".into(),
            aviso: None,
        };
        editor::biblioteca::guardar(
            pasta,
            &NovoItem {
                nome: "Cadeira com crédito".into(),
                subcategoria: Subcategoria::Cadeira,
                apoio: Apoio::Teto,
                medida_mm: medida_do_glb(&glb).unwrap(),
                fonte: Some("Fornecedor de teste".into()),
                licenca: Some("CC0-1.0".into()),
                receita: None,
                credito: Some(serde_json::to_value(&credito).unwrap()),
            },
            &glb,
            None,
        )
        .unwrap()
    }

    #[test]
    fn credito_do_objeto_da_fonte_e_licenca_mesmo_sem_o_item_na_lista() {
        // M2: com crédito, fonte e licença são as do crédito (só para leitura no diálogo). Sem o item na lista, o
        // objeto ainda tem a origem, sem aviso de "não achado". Com o item na lista, o crédito vence a fonte do item e o
        // apoio vem do item.
        let pasta = pasta_nova("credito-do-objeto");
        let item = item_com_credito(&pasta);
        let bytes = editor::biblioteca::ler_glb(&pasta, &item.id).unwrap();
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let novo = s.inserir_item_da_biblioteca(&item, &bytes, None).unwrap();
        assert_eq!(
            origem_do_objeto(&s, novo, &EstadoDaBiblioteca::default()),
            Ok(Origem {
                fonte: Some("Exemplo".into()),
                licenca: Some("CC-BY-4.0".into()),
                apoio: None,
                fonte_do_credito: true,
                licenca_do_credito: true,
                credito_do_item: None,
                aviso: None,
            })
        );
        let biblioteca = EstadoDaBiblioteca {
            lido: ler(&pasta).unwrap(),
            ..Default::default()
        };
        assert_eq!(
            origem_do_objeto(&s, novo, &biblioteca),
            Ok(Origem {
                fonte: Some("Exemplo".into()),
                licenca: Some("CC-BY-4.0".into()),
                apoio: Some(Apoio::Teto),
                fonte_do_credito: true,
                licenca_do_credito: true,
                credito_do_item: Some(modelo::CreditoDoObjeto {
                    titulo: "Cadeira (original)".into(),
                    autor: "Maria de Teste".into(),
                    url: "https://exemplo.org/cadeira".into(),
                    licenca: "CC-BY-4.0".into(),
                    alterado: "malha simplificada no Axiordos Arq".into(),
                    fonte: "Exemplo".into(),
                    aviso: None,
                }),
                aviso: None,
            })
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn enquanto_a_origem_espera_o_aviso_de_apoio_nao_aparece() {
        // PR 9 M1: "Lendo a biblioteca…" junto com "Não deu para saber o apoio…" empurrava os botões para fora do
        // cartão. Com a origem pendente, o aviso de apoio espera a leitura.
        assert_eq!(aviso_ao_abrir(false, true, None), "");
        assert_eq!(aviso_ao_abrir(false, true, Some(SemOrigem::NaoAchada)), "");
        assert!(aviso_ao_abrir(false, false, None).contains("Não deu para saber o apoio"));
        assert_eq!(aviso_ao_abrir(true, false, None), "");
    }

    #[test]
    fn aviso_do_apoio_aparece_ao_abrir_quando_a_leitura_nao_trava_o_botao() {
        // M1 (revisão final): objeto sem código lê a lista em segundo plano e não trava o botão. Sem o apoio sabido, o
        // aviso de apoio aparece já; o do crédito espera a leitura. Com origem que trava (objeto com código), nada
        // aparece até a leitura chegar. Sem origem pendente, é o aviso de sempre.
        assert_eq!(
            aviso_da_abertura(false, true, false, Some(SemOrigem::NaoAchada)),
            AVISO_SEM_APOIO
        );
        assert_eq!(aviso_da_abertura(true, true, false, None), "");
        assert_eq!(aviso_da_abertura(false, true, true, None), "");
        let de_sempre = aviso_da_abertura(false, false, false, Some(SemOrigem::NaoAchada));
        assert!(de_sempre.contains(AVISO_SEM_APOIO), "{de_sempre}");
        assert!(de_sempre.contains("O modelo deste objeto"), "{de_sempre}");
    }

    #[test]
    fn objeto_que_nao_pode_ser_guardado_nao_espera_a_biblioteca() {
        // PR 9 m2: quarentena não entra na biblioteca. Esperar a origem para ela só mostraria "Lendo…" à toa.
        let vazia = EstadoDaBiblioteca::default();
        assert!(!espera_a_origem(Some("abc"), &vazia, false));
        assert!(espera_a_origem(Some("abc"), &vazia, true));
        assert!(!espera_a_origem(None, &vazia, true));
    }

    #[test]
    fn objeto_com_versao_limpa_da_importacao_acha_a_origem_pelo_arquivo_original() {
        // A inserção limpa o GLB da biblioteca: a versão limpa do objeto tem outro sha256, e o do arquivo original é o
        // que a biblioteca guardou (o GLB que chegou, com `glb_sha256`). Sem o original, o item sumia ("não achado").
        // O GLB de teste é o arquivo cru (o que o item guarda); só a inserção o limpa.
        let pasta = pasta_nova("arquivo-original");
        editor::biblioteca::criar_pasta_padrao(&pasta).unwrap();
        let glb: &[u8] = include_bytes!("../../importador/tests/dados/exemplo.glb");
        let item = editor::biblioteca::guardar(
            &pasta,
            &NovoItem {
                nome: "Exemplo".into(),
                subcategoria: Subcategoria::Decoracao,
                apoio: Apoio::Chao,
                medida_mm: medida_do_glb(glb).unwrap(),
                fonte: Some("Fonte do exemplo".into()),
                licenca: Some("CC0-1.0".into()),
                receita: None,
                credito: None,
            },
            glb,
            None,
        )
        .unwrap();
        let bytes = editor::biblioteca::ler_glb(&pasta, &item.id).unwrap();
        let biblioteca = EstadoDaBiblioteca {
            lido: ler(&pasta).unwrap(),
            ..Default::default()
        };
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let novo = s.inserir_item_da_biblioteca(&item, &bytes, None).unwrap();
        assert_eq!(
            origem_do_objeto(&s, novo, &biblioteca),
            Ok(Origem {
                fonte: Some("Fonte do exemplo".into()),
                licenca: Some("CC0-1.0".into()),
                apoio: Some(Apoio::Chao),
                fonte_do_credito: false,
                licenca_do_credito: false,
                credito_do_item: None,
                aviso: None,
            })
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    /// Guarda na pasta o item da origem dos testes (fonte, licença e apoio conhecidos) e lê a lista.
    fn biblioteca_com_item_de_origem(pasta: &Path) -> (ItemDaBiblioteca, EstadoDaBiblioteca) {
        editor::biblioteca::criar_pasta_padrao(pasta).unwrap();
        let glb = glb_de_teste();
        let item = editor::biblioteca::guardar(
            pasta,
            &NovoItem {
                nome: "Lustre da sala".into(),
                subcategoria: Subcategoria::Luminaria,
                apoio: Apoio::Teto,
                medida_mm: medida_do_glb(&glb).unwrap(),
                fonte: Some("Fornecedor de teste".into()),
                licenca: Some("CC0-1.0".into()),
                receita: None,
                credito: None,
            },
            &glb,
            None,
        )
        .unwrap();
        let biblioteca = EstadoDaBiblioteca {
            lido: ler(pasta).unwrap(),
            ..Default::default()
        };
        (item, biblioteca)
    }

    /// A origem que o item de `biblioteca_com_item_de_origem` deve dar ao objeto.
    fn origem_do_item_de_teste() -> Origem {
        Origem {
            fonte: Some("Fornecedor de teste".into()),
            licenca: Some("CC0-1.0".into()),
            apoio: Some(Apoio::Teto),
            fonte_do_credito: false,
            licenca_do_credito: false,
            credito_do_item: None,
            aviso: None,
        }
    }

    /// Uma sessão com um objeto de malha sem código no nome (`lustre.glb`) cujo recurso tem o sha256 `sha_recurso`.
    /// `arquivo_original` e `recurso_original`, se dados, são os registros de origem do objeto: o sha256 do arquivo
    /// que chegou, e o recurso de projeto antigo (vira um recurso da tabela com esse sha256).
    fn objeto_com_registros_de_origem(
        sha_recurso: &str,
        arquivo_original: Option<&str>,
        recurso_original: Option<&str>,
    ) -> (Sessao, Id<ObjetoMalha>) {
        let mut projeto = editor::exemplo::projeto_de_exemplo();
        let ambiente = projeto.ambientes().iter().next().expect("ambiente").0;
        let mut id_objeto = None;
        let ((), _) = projeto
            .transacao("Inserir objeto de teste", |tx| {
                let recurso = tx.inserir(Recurso {
                    nome_original: "lustre.glb".to_owned(),
                    extensao: "glb".to_owned(),
                    hash: sha_recurso.to_owned(),
                });
                let recurso_antigo = recurso_original.map(|sha| {
                    tx.inserir(Recurso {
                        nome_original: "lustre-antigo.glb".to_owned(),
                        extensao: "glb".to_owned(),
                        hash: sha.to_owned(),
                    })
                });
                let id = tx.inserir(ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    nome: "Lustre de teste".into(),
                    recurso,
                    posicao: modelo::Transformacao::translacao(0.0, 0.0, 0.0),
                    ambiente,
                    dicas: None,
                    etiquetas: Vec::new(),
                    mm_por_unidade: None,
                    partes_ocultas: Vec::new(),
                    impressoes_das_partes: Vec::new(),
                    quarentena: None,
                    partes_em_quarentena: Vec::new(),
                    impressoes_das_partes_em_quarentena: Vec::new(),
                    liberado_pela_pessoa: false,
                    recurso_original: recurso_antigo,
                    arquivo_original: arquivo_original.map(|sha| modelo::ArquivoRecebido {
                        nome: "lustre-cru.glb".to_owned(),
                        tamanho: 1024,
                        sha256: sha.to_owned(),
                    }),
                    laudo: None,
                });
                id_objeto = Some(id);
                Ok(())
            })
            .expect("transação inicial");
        (
            Sessao::com_projeto(projeto),
            id_objeto.expect("objeto inserido"),
        )
    }

    #[test]
    fn arquivo_original_fora_da_lista_nao_encerra_a_busca_e_acha_pelo_glb_em_uso() {
        // O arquivo que chegou tem um sha256 que a lista não tem. A tentativa com ele não acha nada e a busca segue:
        // o `.glb` em uso é o do item da lista e acha a origem.
        let pasta = pasta_nova("origem-arquivo-fora-da-lista");
        let (item, biblioteca) = biblioteca_com_item_de_origem(&pasta);
        let fora = "0".repeat(64);
        let (s, id) = objeto_com_registros_de_origem(&item.glb_sha256, Some(&fora), None);
        assert_eq!(
            origem_do_objeto(&s, id, &biblioteca),
            Ok(origem_do_item_de_teste())
        );
        assert_eq!(
            origem_do_objeto(&s, id, &EstadoDaBiblioteca::default()),
            Ok(Origem::default())
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn projeto_antigo_acha_a_origem_so_pelo_recurso_original() {
        // Projeto antigo: o `recurso_original` é o `.glb` do item (sha256 na lista) e o recurso em uso está fora da
        // lista. A origem vem do original.
        let pasta = pasta_nova("origem-recurso-original");
        let (item, biblioteca) = biblioteca_com_item_de_origem(&pasta);
        let outro = "1".repeat(64);
        let (s, id) = objeto_com_registros_de_origem(&outro, None, Some(&item.glb_sha256));
        assert_eq!(
            origem_do_objeto(&s, id, &biblioteca),
            Ok(origem_do_item_de_teste())
        );
        // Com `recurso_original`, só ele vale: o recurso em uso, que está na lista, não entra na busca.
        let fora = "0".repeat(64);
        let (s, id) = objeto_com_registros_de_origem(&item.glb_sha256, None, Some(&fora));
        assert_eq!(origem_do_objeto(&s, id, &biblioteca), Ok(Origem::default()));
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn dois_itens_com_o_mesmo_glb_nao_dao_origem_a_nenhum_dos_dois() {
        // T3: o GLB do segundo item é igual ao do primeiro. Um objeto desse GLB não sabe de qual item veio: a origem
        // seria de um deles. Sem origem (campos vazios, aviso), em vez de dar o crédito do outro.
        let pasta = pasta_nova("mesmo-glb");
        editor::biblioteca::criar_pasta_padrao(&pasta).unwrap();
        let glb = glb_de_teste();
        let novo_item = |nome: &str, fonte: &str| NovoItem {
            nome: nome.into(),
            subcategoria: Subcategoria::Luminaria,
            apoio: Apoio::Teto,
            medida_mm: medida_do_glb(&glb).unwrap(),
            fonte: Some(fonte.into()),
            licenca: Some("CC-BY-4.0".into()),
            receita: None,
            credito: None,
        };
        editor::biblioteca::guardar(&pasta, &novo_item("Lustre A", "Fonte A"), &glb, None).unwrap();
        let segundo =
            editor::biblioteca::guardar(&pasta, &novo_item("Lustre B", "Fonte B"), &glb, None)
                .unwrap();
        let biblioteca = EstadoDaBiblioteca {
            lido: ler(&pasta).unwrap(),
            ..Default::default()
        };
        let bytes = editor::biblioteca::ler_glb(&pasta, &segundo.id).unwrap();
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let novo = s
            .inserir_item_da_biblioteca(&segundo, &bytes, None)
            .unwrap();
        assert_eq!(
            origem_do_objeto(&s, novo, &biblioteca),
            Err(SemOrigem::Ambigua),
            "o crédito do outro item não pode vir"
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn itens_com_o_mesmo_glb_e_a_mesma_origem_nao_sao_ambiguos() {
        // Q4: dois itens com o mesmo GLB e a mesma fonte, licença e crédito não são ambíguos: a origem é a deles, com o
        // apoio do item do código (o do objeto inserido).
        let pasta = pasta_nova("mesma-origem");
        editor::biblioteca::criar_pasta_padrao(&pasta).unwrap();
        let glb = glb_de_teste();
        let novo_item = |nome: &str| NovoItem {
            nome: nome.into(),
            subcategoria: Subcategoria::Luminaria,
            apoio: Apoio::Teto,
            medida_mm: medida_do_glb(&glb).unwrap(),
            fonte: Some("Fornecedor de teste".into()),
            licenca: Some("CC-BY-4.0".into()),
            receita: None,
            credito: None,
        };
        editor::biblioteca::guardar(&pasta, &novo_item("Lustre A"), &glb, None).unwrap();
        let segundo =
            editor::biblioteca::guardar(&pasta, &novo_item("Lustre B"), &glb, None).unwrap();
        let biblioteca = EstadoDaBiblioteca {
            lido: ler(&pasta).unwrap(),
            ..Default::default()
        };
        let bytes = editor::biblioteca::ler_glb(&pasta, &segundo.id).unwrap();
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let novo = s
            .inserir_item_da_biblioteca(&segundo, &bytes, None)
            .unwrap();
        assert_eq!(
            origem_do_objeto(&s, novo, &biblioteca),
            Ok(Origem {
                fonte: Some("Fornecedor de teste".into()),
                licenca: Some("CC-BY-4.0".into()),
                apoio: Some(Apoio::Teto),
                fonte_do_credito: false,
                licenca_do_credito: false,
                credito_do_item: None,
                aviso: None,
            })
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn objeto_sem_codigo_no_nome_acha_a_origem_pelo_glb_do_item() {
        // Q3: o item guardado, inserido de volta no mesmo projeto, pode levar o nome antigo do arquivo, sem o código (o
        // projeto já tinha esse GLB). Com um só item de mesmo GLB, a origem é dele: fonte, licença e apoio. Sem o item
        // na lista, não há origem nem aviso.
        let pasta = pasta_nova("sem-codigo");
        editor::biblioteca::criar_pasta_padrao(&pasta).unwrap();
        let glb = glb_de_teste();
        let item = editor::biblioteca::guardar(
            &pasta,
            &NovoItem {
                nome: "Lustre da sala".into(),
                subcategoria: Subcategoria::Luminaria,
                apoio: Apoio::Teto,
                medida_mm: medida_do_glb(&glb).unwrap(),
                fonte: Some("Fornecedor de teste".into()),
                licenca: Some("CC0-1.0".into()),
                receita: None,
                credito: None,
            },
            &glb,
            None,
        )
        .unwrap();
        let bytes = editor::biblioteca::ler_glb(&pasta, &item.id).unwrap();
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let novo = s
            .inserir_objeto_da_biblioteca_do_arquivo(&bytes, &item.nome, "lustre.glb", None, None)
            .unwrap();
        let biblioteca = EstadoDaBiblioteca {
            lido: ler(&pasta).unwrap(),
            ..Default::default()
        };
        assert_eq!(
            origem_do_objeto(&s, novo, &biblioteca),
            Ok(Origem {
                fonte: Some("Fornecedor de teste".into()),
                licenca: Some("CC0-1.0".into()),
                apoio: Some(Apoio::Teto),
                fonte_do_credito: false,
                licenca_do_credito: false,
                credito_do_item: None,
                aviso: None,
            })
        );
        assert_eq!(
            origem_do_objeto(&s, novo, &EstadoDaBiblioteca::default()),
            Ok(Origem::default())
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn receita_sem_o_item_na_lista_tem_aviso_proprio() {
        // Q5: o objeto de uma receita cujo item não se acha (o modelo gerado pela receita pode ter mudado de um
        // programa para outro) não diz "não achamos este item": o aviso fala da receita.
        let pasta = pasta_nova("receita-sem-item");
        editor::biblioteca::criar_pasta_padrao(&pasta).unwrap();
        let coifa = objetos::padrao(&modelo::TipoParametrico::Coifa { ilha: false });
        let glb = objetos::gerar_glb(&coifa).unwrap();
        let item = editor::biblioteca::guardar(
            &pasta,
            &NovoItem {
                nome: "Coifa de parede".into(),
                subcategoria: Subcategoria::Eletro,
                apoio: Apoio::Parede,
                medida_mm: medida_do_glb(&glb).unwrap(),
                fonte: Some("Fornecedor de teste".into()),
                licenca: Some("CC0-1.0".into()),
                receita: Some(serde_json::to_value(coifa).unwrap()),
                credito: None,
            },
            &glb,
            None,
        )
        .unwrap();
        let bytes = editor::biblioteca::ler_glb(&pasta, &item.id).unwrap();
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let novo = s.inserir_item_da_biblioteca(&item, &bytes, None).unwrap();
        let com_item = EstadoDaBiblioteca {
            lido: ler(&pasta).unwrap(),
            ..Default::default()
        };
        assert!(origem_do_objeto(&s, novo, &com_item).is_ok());
        // S4, caso real do Q5: o item está na lista, com outro modelo (a receita gerou outro GLB). Aviso da receita.
        let mut outro_modelo = ler(&pasta).unwrap();
        outro_modelo.itens[0].item.glb_sha256 = "modelo-gerado-de-novo".into();
        let trocado = EstadoDaBiblioteca {
            lido: outro_modelo,
            ..Default::default()
        };
        let receita = origem_do_objeto(&s, novo, &trocado);
        assert_eq!(receita, Err(SemOrigem::ReceitaNaoAchada));
        let aviso = aviso_do_guardar("", true, receita.err());
        assert!(aviso.contains("receita"), "{aviso}");
        assert!(!aviso.contains("O modelo deste objeto"), "{aviso}");
        // S4: a pasta abriu, e o item não está nela (saiu da biblioteca). Não é o aviso da receita.
        let sem_item = EstadoDaBiblioteca {
            lido: Lido::default(),
            ..Default::default()
        };
        let excluido = origem_do_objeto(&s, novo, &sem_item);
        assert_eq!(excluido, Err(SemOrigem::ItemExcluido));
        let aviso = aviso_do_guardar("", true, excluido.err());
        assert!(aviso.contains("não está na biblioteca"), "{aviso}");
        // S4: a pasta não abriu: nada foi comparado, e o aviso diz isso.
        let fechada = EstadoDaBiblioteca {
            erro: Some("a pasta está fora do ar".into()),
            ..Default::default()
        };
        let motivo = origem_do_objeto(&s, novo, &fechada);
        assert_eq!(motivo, Err(SemOrigem::PastaFechada));
        let aviso = aviso_do_guardar("", true, motivo.err());
        assert!(aviso.contains("não abriu"), "{aviso}");
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn credito_incompleto_sem_o_item_na_lista_avisa_para_conferir() {
        // E2: crédito sem licença e item que não se acha na lista: o diálogo pede para conferir a fonte e a licença. A
        // fonte vem do crédito, e ela continua travada.
        let pasta = pasta_nova("credito-incompleto");
        let mut item = item_com_credito(&pasta);
        if let Some(credito) = item.credito.as_mut() {
            credito["licenca"] = serde_json::Value::String(String::new());
        }
        let bytes = editor::biblioteca::ler_glb(&pasta, &item.id).unwrap();
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let novo = s.inserir_item_da_biblioteca(&item, &bytes, None).unwrap();
        let origem = origem_do_objeto(&s, novo, &EstadoDaBiblioteca::default()).unwrap();
        assert_eq!(origem.fonte.as_deref(), Some("Exemplo"));
        assert!(origem.fonte_do_credito);
        assert_eq!(origem.aviso, Some(SemOrigem::ItemExcluido));
        assert!(
            aviso_do_guardar("", true, origem.aviso).contains("não está na biblioteca"),
            "o crédito incompleto pede para conferir"
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn credito_so_com_a_fonte_deixa_a_licenca_da_lista_e_editavel() {
        // E5 (D3): crédito só com fonte: a fonte é do crédito (só leitura) e a licença vem da lista, editável. O
        // campo travado de um não vale para o outro.
        let pasta = pasta_nova("credito-so-fonte");
        let mut item = item_com_credito(&pasta);
        if let Some(credito) = item.credito.as_mut() {
            credito["licenca"] = serde_json::Value::String(String::new());
        }
        let biblioteca = EstadoDaBiblioteca {
            lido: ler(&pasta).unwrap(),
            ..Default::default()
        };
        let bytes = editor::biblioteca::ler_glb(&pasta, &item.id).unwrap();
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let novo = s.inserir_item_da_biblioteca(&item, &bytes, None).unwrap();
        let origem = origem_do_objeto(&s, novo, &biblioteca).unwrap();
        assert_eq!(origem.fonte.as_deref(), Some("Exemplo"));
        assert!(origem.fonte_do_credito, "a fonte vem do crédito");
        // S2: a licença que falta vem do crédito do item (gravado em disco com CC-BY-4.0), não do campo de licença do
        // item (CC0-1.0). O objeto não tem licença no crédito, então o campo fica editável.
        assert_eq!(origem.licenca.as_deref(), Some("CC-BY-4.0"));
        assert!(
            !origem.licenca_do_credito,
            "a licença não é do crédito do objeto"
        );
        // V4: o objeto leva o crédito inteiro do item (com o autor), e só falta a licença no crédito. O autor passou, então
        // não há aviso de autor: a licença vem da lista e fica editável.
        assert_eq!(origem.aviso, None);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn espera_do_dialogo_fala_so_do_apoio_quando_o_credito_traz_fonte_e_licenca() {
        // D5 (E5): com fonte e licença do crédito, a espera fala só do apoio. Com só uma das duas, fala da origem toda.
        let com_credito = Origem {
            fonte_do_credito: true,
            licenca_do_credito: true,
            credito_do_item: None,
            ..Default::default()
        };
        assert_eq!(
            espera_ao_abrir(&com_credito),
            biblioteca_tela::AVISO_LENDO_APOIO
        );
        let so_fonte = Origem {
            fonte_do_credito: true,
            ..Default::default()
        };
        assert_eq!(
            espera_ao_abrir(&so_fonte),
            biblioteca_tela::AVISO_LENDO_ORIGEM
        );
        assert_eq!(
            espera_ao_abrir(&Origem::default()),
            biblioteca_tela::AVISO_LENDO_ORIGEM
        );
    }

    #[test]
    fn menu_guardar_so_liga_com_uma_decoracao_selecionada() {
        // Menu Móveis > Guardar na biblioteca da empresa: só com uma decoração com modelo selecionada. A bandeja dá o
        // tipo Decoração também à luminária (sem modelo, S7): por isso a regra olha a seleção, não o tipo.
        let mut selecao = Selecao::default();
        assert!(!pode_guardar_pelo_menu(&selecao), "nada selecionado");
        selecao.selecionar_so(Item::Decoracao(Id::novo()));
        assert!(
            pode_guardar_pelo_menu(&selecao),
            "uma decoração com modelo liga"
        );
        selecao.selecionar_so(Item::Luminaria(modelo::Uuid::nil()));
        assert!(
            !pode_guardar_pelo_menu(&selecao),
            "luminária não tem modelo: desligado"
        );
    }

    fn campos(fonte: &str, licenca: &str, apoio: i32) -> CamposDoGuardar {
        CamposDoGuardar {
            fonte: fonte.into(),
            licenca: licenca.into(),
            apoio,
        }
    }

    #[test]
    fn origem_que_chega_so_preenche_o_que_a_pessoa_nao_mexeu() {
        // T1: ao abrir, a tela pôs os campos vazios (a origem ainda não tinha chegado). A origem chega e põe o crédito
        // e o apoio do item. O que a pessoa digitou fica como está, e o apoio da receita não muda.
        let ao_abrir = campos("", "", 0);
        let origem = Origem {
            fonte: Some("Fornecedor".into()),
            licenca: Some("CC-BY-4.0".into()),
            apoio: Some(Apoio::Teto),
            fonte_do_credito: false,
            licenca_do_credito: false,
            credito_do_item: None,
            aviso: None,
        };
        let teto = biblioteca_tela::indice_do_apoio(Apoio::Teto);
        assert_eq!(
            campos_ao_chegar_a_origem(&ao_abrir, &campos("", "", 0), &origem, false),
            campos("Fornecedor", "CC-BY-4.0", teto),
            "campos intactos ganham a origem"
        );
        assert_eq!(
            campos_ao_chegar_a_origem(&ao_abrir, &campos("Minha fonte", "", 0), &origem, false),
            campos("Minha fonte", "", teto),
            "a fonte digitada fica, e a licença não entra: a pessoa escreveu num dos campos (F3)"
        );
        let bancada = biblioteca_tela::indice_do_apoio(Apoio::Bancada);
        assert_eq!(
            campos_ao_chegar_a_origem(&ao_abrir, &campos("", "", bancada), &origem, false).apoio,
            bancada,
            "apoio escolhido pela pessoa fica"
        );
        assert_eq!(
            campos_ao_chegar_a_origem(&ao_abrir, &campos("", "", 0), &origem, true).apoio,
            0,
            "o apoio que veio da receita não muda"
        );
        let sem_nada = Origem::default();
        assert_eq!(
            campos_ao_chegar_a_origem(&ao_abrir, &campos("", "", 0), &sem_nada, false),
            campos("", "", 0),
            "origem vazia não apaga nem inventa"
        );
    }

    #[test]
    fn aviso_do_guardar_junta_apoio_e_credito_sem_apagar_o_que_ja_estava() {
        // T1 e T3: o aviso de apoio some quando o apoio se sabe; o crédito que não se achou (ou é ambíguo) entra com
        // a frase que manda conferir; outro aviso que já estava fica.
        assert_eq!(aviso_do_guardar("", true, None), "");
        assert_eq!(aviso_do_guardar("", false, None), AVISO_SEM_APOIO);
        assert_eq!(aviso_do_guardar(AVISO_SEM_APOIO, true, None), "");
        let achada = aviso_do_guardar("", true, Some(SemOrigem::NaoAchada));
        assert!(achada.starts_with("O modelo deste objeto"), "{achada}");
        assert!(achada.ends_with("fonte e a licença."), "{achada}");
        let ambigua = aviso_do_guardar("", true, Some(SemOrigem::Ambigua));
        assert!(ambigua.contains("mais de um item"), "{ambigua}");
        assert_eq!(
            aviso_do_guardar("Outro aviso.", true, None),
            "Outro aviso.",
            "o que já estava fica"
        );
        let tudo = aviso_do_guardar(AVISO_SEM_APOIO, false, Some(SemOrigem::NaoAchada));
        assert!(
            tudo.starts_with(AVISO_SEM_APOIO) && tudo.contains("O modelo deste objeto"),
            "{tudo}"
        );
    }

    #[test]
    fn so_pede_a_leitura_quando_o_item_da_empresa_falta_na_lista() {
        // T1: arquivo sem código de item não lê; com código e item fora da lista, lê.
        let vazia = EstadoDaBiblioteca::default();
        assert!(precisa_ler_para_a_origem(Some("abc"), &vazia));
        assert!(!precisa_ler_para_a_origem(None, &vazia));
    }

    #[test]
    fn leitura_que_falhou_nao_conta_como_lida_para_objeto_sem_codigo() {
        // F4: a leitura que falhou não conta como lida: o próximo Guardar de objeto sem código lê a pasta de novo. Com a
        // leitura boa e parada, não pede de novo.
        let falhou = EstadoDaBiblioteca {
            lida: true,
            erro: Some("A pasta não abriu.".into()),
            ..Default::default()
        };
        assert!(precisa_ler_sem_codigo(&falhou));
        let parada = EstadoDaBiblioteca {
            lida: true,
            ..Default::default()
        };
        assert!(!precisa_ler_sem_codigo(&parada));
    }

    #[test]
    fn objeto_sem_codigo_so_le_a_lista_se_ela_nunca_foi_lida_ou_esta_sendo_lida() {
        // S5: sem código, a origem vem do GLB, e a lista precisa ter sido lida. Nunca lida, ou em leitura, pede a
        // leitura em segundo plano; lida e parada, não.
        let mut biblioteca = EstadoDaBiblioteca::default();
        assert!(precisa_ler_sem_codigo(&biblioteca));
        biblioteca.lida = true;
        assert!(!precisa_ler_sem_codigo(&biblioteca));
        let (_envio, recebe) = mpsc::channel();
        biblioteca.leitura = Some(recebe);
        assert!(precisa_ler_sem_codigo(&biblioteca));
    }

    #[test]
    fn origem_de_objeto_sem_codigo_nao_trava_o_guardar_e_a_de_codigo_trava() {
        // S5: a origem em segundo plano (sem código) não segura o botão Guardar, que liga com a medida. A origem que
        // trava (objeto com código) segura o botão e o pedido, como antes.
        let mut em_segundo_plano = pendente_de_teste();
        em_segundo_plano.bloqueia = false;
        let mut sem_codigo = EstadoDaBiblioteca {
            guardar_pedido: Some(pedido_de_teste("Lustre")),
            origem_pendente: Some(em_segundo_plano),
            ..Default::default()
        };
        assert_eq!(sem_codigo.espera(), (String::new(), true));
        assert!(sem_codigo.tirar_pedido(false).is_ok());

        let mut com_codigo = EstadoDaBiblioteca {
            guardar_pedido: Some(pedido_de_teste("Lustre")),
            origem_pendente: Some(pendente_de_teste()),
            ..Default::default()
        };
        assert_eq!(
            com_codigo.espera(),
            (biblioteca_tela::AVISO_LENDO_ORIGEM.to_owned(), false)
        );
        assert_eq!(
            com_codigo.tirar_pedido(false).err(),
            Some(Recusa::OrigemPendente)
        );
    }

    /// Uma origem pendente de teste (o objeto de `pedido_de_teste` não importa: só o id entra no estado).
    fn pendente_de_teste() -> OrigemPendente {
        let mut s = Sessao::nova();
        let id = s
            .importar_decoracao(&glb_de_teste(), "fogao.glb", &SemRecursos)
            .unwrap();
        OrigemPendente {
            id,
            ao_abrir: CamposDoGuardar::default(),
            apoio_da_receita: false,
            espera: biblioteca_tela::AVISO_LENDO_ORIGEM,
            bloqueia: true,
        }
    }

    #[test]
    fn pedido_de_guardar_nao_sai_com_a_origem_pendente_e_a_recusa_nao_o_tira() {
        // M2 do PR 9: a porta do pedido só entrega com a origem resolvida. A recusa deixa o pedido no lugar.
        let mut e = EstadoDaBiblioteca {
            guardar_pedido: Some(pedido_de_teste("Fogão")),
            origem_pendente: Some(pendente_de_teste()),
            ..Default::default()
        };
        assert_eq!(
            e.tirar_pedido(false).map(|_| ()),
            Err(Recusa::OrigemPendente)
        );
        assert!(
            e.guardar_pedido.is_some(),
            "a recusa não pode tirar o pedido"
        );

        e.origem_pendente = None;
        assert!(e.tirar_pedido(false).is_ok());
        assert!(e.guardar_pedido.is_none(), "o pedido sai uma vez só");
    }

    #[test]
    fn pedido_de_guardar_recusa_gravacao_em_curso_e_objeto_ainda_nao_medido() {
        let mut ocupado = EstadoDaBiblioteca {
            guardar_pedido: Some(pedido_de_teste("Fogão")),
            ..Default::default()
        };
        assert_eq!(ocupado.tirar_pedido(true).map(|_| ()), Err(Recusa::Ocupado));
        assert!(ocupado.guardar_pedido.is_some());

        let mut sem_medida = EstadoDaBiblioteca::default();
        assert_eq!(
            sem_medida.tirar_pedido(false).map(|_| ()),
            Err(Recusa::SemMedida)
        );
    }

    #[test]
    fn espera_e_o_botao_dao_o_mesmo_resultado_nas_duas_ordens_de_chegada() {
        // A medida chega antes da origem: o botão espera a origem e a espera diz o que falta.
        let mut medida_antes = EstadoDaBiblioteca {
            origem_pendente: Some(pendente_de_teste()),
            ..Default::default()
        };
        assert_eq!(
            medida_antes.espera(),
            (biblioteca_tela::AVISO_LENDO_ORIGEM.to_owned(), false)
        );
        medida_antes.guardar_pedido = Some(pedido_de_teste("Fogão"));
        assert_eq!(
            medida_antes.espera(),
            (biblioteca_tela::AVISO_LENDO_ORIGEM.to_owned(), false),
            "medida pronta não liga o botão enquanto a origem é lida"
        );
        medida_antes.origem_pendente = None;
        assert_eq!(medida_antes.espera(), (String::new(), true));

        // A origem chega antes da medida: a espera some, e o botão liga só quando a medida chega.
        let mut origem_antes = EstadoDaBiblioteca::default();
        assert_eq!(origem_antes.espera(), (String::new(), false));
        origem_antes.guardar_pedido = Some(pedido_de_teste("Fogão"));
        assert_eq!(origem_antes.espera(), (String::new(), true));
    }

    #[test]
    fn credito_sem_fonte_ou_licenca_deixa_o_campo_editavel_com_o_da_lista() {
        // D3: o crédito só trava o campo que ele traz. Sem fonte no crédito, a fonte da lista entra, e o campo fica
        // editável (fonte_do_credito falso).
        let pasta = pasta_nova("credito-vazio");
        editor::biblioteca::criar_pasta_padrao(&pasta).unwrap();
        let glb = glb_de_teste();
        let credito = modelo::CreditoDoObjeto {
            titulo: "Cadeira".into(),
            autor: "Maria de Teste".into(),
            url: "https://exemplo.org/cadeira".into(),
            licenca: String::new(),
            alterado: "malha simplificada no Axiordos Arq".into(),
            fonte: String::new(),
            aviso: None,
        };
        let item = editor::biblioteca::guardar(
            &pasta,
            &NovoItem {
                nome: "Cadeira sem fonte".into(),
                subcategoria: Subcategoria::Cadeira,
                apoio: Apoio::Teto,
                medida_mm: medida_do_glb(&glb).unwrap(),
                fonte: Some("Fornecedor de teste".into()),
                licenca: Some("CC0-1.0".into()),
                receita: None,
                credito: Some(serde_json::to_value(&credito).unwrap()),
            },
            &glb,
            None,
        )
        .unwrap();
        let bytes = editor::biblioteca::ler_glb(&pasta, &item.id).unwrap();
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let novo = s.inserir_item_da_biblioteca(&item, &bytes, None).unwrap();
        assert!(
            s.projeto().malhas().obter(novo).unwrap().credito.is_some(),
            "o objeto entra com o crédito, mesmo sem fonte nem licença"
        );
        let biblioteca = EstadoDaBiblioteca {
            lido: ler(&pasta).unwrap(),
            ..Default::default()
        };
        let origem = origem_do_objeto(&s, novo, &biblioteca).unwrap();
        assert_eq!(origem.fonte.as_deref(), Some("Fornecedor de teste"));
        assert_eq!(origem.licenca.as_deref(), Some("CC0-1.0"));
        assert!(!origem.fonte_do_credito);
        assert!(!origem.licenca_do_credito);
        // V4: o crédito com o autor passou inteiro para o objeto: o aviso não diz que o autor não passa.
        assert_eq!(origem.aviso, None);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    /// Um item da empresa com o GLB de teste, com a fonte, a licença e o crédito dados (o que o diálogo grava).
    fn guardar_item(
        pasta: &Path,
        nome: &str,
        fonte: Option<&str>,
        licenca: Option<&str>,
        credito: Option<modelo::CreditoDoObjeto>,
    ) -> editor::biblioteca::ItemDaBiblioteca {
        let glb = glb_de_teste();
        editor::biblioteca::guardar(
            pasta,
            &NovoItem {
                nome: nome.into(),
                subcategoria: Subcategoria::Luminaria,
                apoio: Apoio::Teto,
                medida_mm: medida_do_glb(&glb).unwrap(),
                fonte: fonte.map(Into::into),
                licenca: licenca.map(Into::into),
                receita: None,
                credito: credito.map(|c| serde_json::to_value(&c).unwrap()),
            },
            &glb,
            None,
        )
        .unwrap()
    }

    /// Um crédito de autor com a fonte, a licença e o autor dados.
    fn credito_de(fonte: &str, licenca: &str, autor: &str) -> modelo::CreditoDoObjeto {
        modelo::CreditoDoObjeto {
            titulo: "Lustre (original)".into(),
            autor: autor.into(),
            url: "https://exemplo.org/lustre".into(),
            licenca: licenca.into(),
            alterado: "malha simplificada no Axiordos Arq".into(),
            fonte: fonte.into(),
            aviso: None,
        }
    }

    #[test]
    fn codigo_fora_do_grupo_nao_da_a_origem_do_outro_item() {
        // S1: o objeto veio do item X, que saiu da lista. Dois outros itens têm o mesmo GLB e dizem CC0. A licença deles
        // não pode ir para o objeto, sem aviso: sem o item do código no grupo, não há origem.
        let pasta = pasta_nova("codigo-fora-do-grupo");
        editor::biblioteca::criar_pasta_padrao(&pasta).unwrap();
        let x = guardar_item(&pasta, "Lustre X", Some("Fonte X"), Some("CC-BY-4.0"), None);
        guardar_item(
            &pasta,
            "Lustre A",
            Some("Fornecedor"),
            Some("CC0-1.0"),
            None,
        );
        guardar_item(
            &pasta,
            "Lustre B",
            Some("Fornecedor"),
            Some("CC0-1.0"),
            None,
        );
        let sem_x: Vec<editor::biblioteca::ItemLido> = ler(&pasta)
            .unwrap()
            .itens
            .into_iter()
            .filter(|lido| lido.item.id != x.id)
            .collect();
        assert_eq!(sem_x.len(), 2);
        assert_eq!(
            origem_da_empresa(&x.id, &x.glb_sha256, &sem_x),
            Err(SemOrigem::NaoAchada)
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn itens_com_o_mesmo_glb_que_so_diferem_na_licenca_sao_ambiguos() {
        // S3: a licença entra na comparação. Mesma fonte, licenças diferentes: ambíguo, com o do código.
        let pasta = pasta_nova("so-licenca");
        editor::biblioteca::criar_pasta_padrao(&pasta).unwrap();
        guardar_item(
            &pasta,
            "Lustre A",
            Some("Fornecedor"),
            Some("CC0-1.0"),
            None,
        );
        let b = guardar_item(
            &pasta,
            "Lustre B",
            Some("Fornecedor"),
            Some("CC-BY-4.0"),
            None,
        );
        let lidos = ler(&pasta).unwrap();
        assert_eq!(
            origem_da_empresa(&b.id, &b.glb_sha256, &lidos.itens),
            Err(SemOrigem::Ambigua)
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn itens_com_o_mesmo_glb_so_diferem_no_credito_sao_ambiguos() {
        // S3: o crédito entra na comparação. Um item tem crédito de autor, o outro não; fonte e licença iguais: ambíguo.
        let pasta = pasta_nova("so-credito");
        editor::biblioteca::criar_pasta_padrao(&pasta).unwrap();
        guardar_item(
            &pasta,
            "Lustre A",
            Some("Fornecedor"),
            Some("CC0-1.0"),
            None,
        );
        let b = guardar_item(
            &pasta,
            "Lustre B",
            Some("Fornecedor"),
            Some("CC0-1.0"),
            Some(credito_de("Fornecedor", "CC0-1.0", "Maria de Teste")),
        );
        let lidos = ler(&pasta).unwrap();
        assert_eq!(
            origem_da_empresa(&b.id, &b.glb_sha256, &lidos.itens),
            Err(SemOrigem::Ambigua)
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn item_com_credito_de_autor_leva_o_credito_e_avisa_que_o_autor_nao_passa() {
        // S2: o item tem crédito CC-BY-4.0 e um campo de licença CC0-1.0 (gravado fora do programa). O objeto sem
        // crédito recebe a fonte e a licença do crédito, e o aviso diz que o autor não passa para ele.
        let pasta = pasta_nova("credito-do-item");
        editor::biblioteca::criar_pasta_padrao(&pasta).unwrap();
        let item = guardar_item(
            &pasta,
            "Lustre com crédito",
            Some("Fornecedor de teste"),
            Some("CC0-1.0"),
            Some(credito_de("Exemplo", "CC-BY-4.0", "Maria de Teste")),
        );
        let bytes = editor::biblioteca::ler_glb(&pasta, &item.id).unwrap();
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let novo = s
            .inserir_objeto_da_biblioteca_do_arquivo(
                &bytes,
                &item.nome,
                &editor::biblioteca_empresa::arquivo_do_item(&item.id),
                None,
                None,
            )
            .unwrap();
        let biblioteca = EstadoDaBiblioteca {
            lido: ler(&pasta).unwrap(),
            ..Default::default()
        };
        let origem = origem_do_objeto(&s, novo, &biblioteca).unwrap();
        assert_eq!(origem.fonte.as_deref(), Some("Exemplo"));
        assert_eq!(origem.licenca.as_deref(), Some("CC-BY-4.0"));
        assert!(!origem.fonte_do_credito && !origem.licenca_do_credito);
        assert_eq!(origem.aviso, Some(SemOrigem::CreditoDoItem));
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn credito_incompleto_do_objeto_achado_so_pelo_glb_nao_e_completado() {
        // S2 e S6: o objeto (sem código no nome) traz crédito sem licença. O item de mesmo GLB pode ser de outra origem:
        // o campo fica vazio, e o aviso pede para preencher (sem completar com a licença do item).
        let pasta = pasta_nova("credito-incompleto-sem-codigo");
        editor::biblioteca::criar_pasta_padrao(&pasta).unwrap();
        let item = guardar_item(
            &pasta,
            "Lustre da sala",
            Some("Fornecedor"),
            Some("CC0-1.0"),
            None,
        );
        let bytes = editor::biblioteca::ler_glb(&pasta, &item.id).unwrap();
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let novo = s
            .inserir_objeto_da_biblioteca_do_arquivo(
                &bytes,
                "Lustre da sala",
                "lustre.glb",
                Some(credito_de("Exemplo", "", "Maria de Teste")),
                None,
            )
            .unwrap();
        let biblioteca = EstadoDaBiblioteca {
            lido: ler(&pasta).unwrap(),
            ..Default::default()
        };
        let origem = origem_do_objeto(&s, novo, &biblioteca).unwrap();
        assert_eq!(origem.fonte.as_deref(), Some("Exemplo"));
        assert_eq!(
            origem.licenca, None,
            "a licença do item não completa o crédito"
        );
        assert_eq!(origem.aviso, Some(SemOrigem::Incompleta));
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn itens_iguais_sem_fonte_nem_licenca_pedem_para_preencher() {
        // S9: dois itens iguais, com o mesmo GLB, sem fonte e sem licença: avisa para preencher. Um item só, sem os dois
        // campos, não avisa (como antes).
        let pasta = pasta_nova("sem-fonte-nem-licenca");
        editor::biblioteca::criar_pasta_padrao(&pasta).unwrap();
        guardar_item(&pasta, "Lustre A", None, None, None);
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let glb = glb_de_teste();
        let novo = s
            .inserir_objeto_da_biblioteca_do_arquivo(&glb, "Lustre", "lustre.glb", None, None)
            .unwrap();
        let so_um = EstadoDaBiblioteca {
            lido: ler(&pasta).unwrap(),
            ..Default::default()
        };
        assert_eq!(origem_do_objeto(&s, novo, &so_um).unwrap().aviso, None);
        guardar_item(&pasta, "Lustre B", None, None, None);
        let dois = EstadoDaBiblioteca {
            lido: ler(&pasta).unwrap(),
            ..Default::default()
        };
        let origem = origem_do_objeto(&s, novo, &dois).unwrap();
        assert_eq!(origem.fonte, None);
        assert_eq!(origem.aviso, Some(SemOrigem::Incompleta));
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn caminho_real_do_q3_importar_guardar_inserir_e_guardar_de_novo() {
        // Q3, pelo caminho real: importa um GLB sem código, guarda na biblioteca, insere o item de volta no mesmo projeto
        // pelo nome antigo do arquivo (sem código), e guarda de novo com a origem que o diálogo daria: o objeto leva a
        // fonte e a licença do item.
        let pasta = pasta_nova("caminho-q3");
        editor::biblioteca::criar_pasta_padrao(&pasta).unwrap();
        let glb = glb_de_teste();
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let importado = s
            .inserir_objeto_da_biblioteca_do_arquivo(
                &glb,
                "Lustre da sala",
                "lustre.glb",
                None,
                None,
            )
            .unwrap();
        let dados = DadosDoObjetoGuardado {
            nome: "Lustre da sala".into(),
            subcategoria: Subcategoria::Luminaria,
            apoio: Apoio::Teto,
            fonte: Some("Fornecedor de teste".into()),
            licenca: Some("CC0-1.0".into()),
        };
        let pedido = preparar(&s, importado).unwrap().com_dados(dados);
        let item = gravar_na_pasta(&pasta, false, pedido, |_| None).unwrap();
        let bytes = editor::biblioteca::ler_glb(&pasta, &item.id).unwrap();
        // V6: a tela insere por `importacao_fundo.rs` (`preparar_objeto_da_biblioteca`), não por esta função; as duas
        // usam o mesmo nome de arquivo (`arquivo_do_item`) e o mesmo crédito. Aqui a inserção é `inserir_item_da_biblioteca`,
        // e não um nome de arquivo escrito à mão. O projeto reaproveita o arquivo igual que já tem, com o nome antigo: é
        // isso que este caso prova (sem código no nome).
        let inserido = s.inserir_item_da_biblioteca(&item, &bytes, None).unwrap();
        let nome_do_arquivo = recurso_do_objeto(&s, inserido)
            .unwrap()
            .nome_original
            .clone();
        assert!(
            id_do_item_pelo_arquivo(&nome_do_arquivo).is_none(),
            "o arquivo igual do projeto segue com o nome antigo: {nome_do_arquivo}"
        );
        let biblioteca = EstadoDaBiblioteca {
            lido: ler(&pasta).unwrap(),
            ..Default::default()
        };
        let origem = origem_do_objeto(&s, inserido, &biblioteca).unwrap();
        assert_eq!(origem.fonte.as_deref(), Some("Fornecedor de teste"));
        assert_eq!(origem.licenca.as_deref(), Some("CC0-1.0"));
        assert_eq!(origem.aviso, None);
        let de_novo = DadosDoObjetoGuardado {
            nome: "Lustre da sala (de novo)".into(),
            subcategoria: Subcategoria::Luminaria,
            apoio: Apoio::Teto,
            fonte: origem.fonte.clone(),
            licenca: origem.licenca.clone(),
        };
        let pedido = preparar(&s, inserido).unwrap().com_dados(de_novo);
        let segundo = gravar_na_pasta(&pasta, false, pedido, |_| None).unwrap();
        assert_eq!(segundo.fonte.as_deref(), Some("Fornecedor de teste"));
        assert_eq!(segundo.licenca.as_deref(), Some("CC0-1.0"));
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn credito_incompleto_com_o_item_do_codigo_sem_credito_nao_leva_a_licenca_dele() {
        // S6 e V1: o objeto tem o código do item no nome e um crédito sem licença. O item do código não tem crédito, então
        // a licença dele é de outra origem de dados: não completa o objeto, e o aviso pede para preencher.
        let pasta = pasta_nova("credito-sem-licenca-com-codigo");
        editor::biblioteca::criar_pasta_padrao(&pasta).unwrap();
        let item = guardar_item(
            &pasta,
            "Lustre com código",
            Some("Fornecedor"),
            Some("CC0-1.0"),
            None,
        );
        let bytes = editor::biblioteca::ler_glb(&pasta, &item.id).unwrap();
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let novo = s
            .inserir_objeto_da_biblioteca_do_arquivo(
                &bytes,
                &item.nome,
                &editor::biblioteca_empresa::arquivo_do_item(&item.id),
                Some(credito_de("Exemplo", "", "Maria de Teste")),
                None,
            )
            .unwrap();
        let biblioteca = EstadoDaBiblioteca {
            lido: ler(&pasta).unwrap(),
            ..Default::default()
        };
        let origem = origem_do_objeto(&s, novo, &biblioteca).unwrap();
        assert_eq!(origem.fonte.as_deref(), Some("Exemplo"));
        assert_eq!(
            origem.licenca, None,
            "a licença do item sem crédito não completa o crédito do objeto"
        );
        assert!(!origem.licenca_do_credito);
        assert_eq!(origem.aviso, Some(SemOrigem::Incompleta));
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn credito_do_objeto_que_nao_e_o_do_item_do_codigo_nao_recebe_a_licenca_dele() {
        // V1 e V4: o objeto tem só a fonte do crédito, e o item do código tem outro crédito (outra fonte, outra licença,
        // outro autor). A licença do item não entra no objeto, e o autor do item não passa. Com a fonte travada, o aviso
        // pede a licença, e não o autor na Fonte (F2).
        let pasta = pasta_nova("credito-outro-do-codigo");
        editor::biblioteca::criar_pasta_padrao(&pasta).unwrap();
        let item = guardar_item(
            &pasta,
            "Lustre com outro crédito",
            Some("Fornecedor"),
            Some("CC0-1.0"),
            Some(credito_de("Outra fonte", "CC-BY-4.0", "Joana de Teste")),
        );
        let bytes = editor::biblioteca::ler_glb(&pasta, &item.id).unwrap();
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let novo = s
            .inserir_objeto_da_biblioteca_do_arquivo(
                &bytes,
                &item.nome,
                &editor::biblioteca_empresa::arquivo_do_item(&item.id),
                Some(credito_de("Exemplo", "", "Maria de Teste")),
                None,
            )
            .unwrap();
        let biblioteca = EstadoDaBiblioteca {
            lido: ler(&pasta).unwrap(),
            ..Default::default()
        };
        let origem = origem_do_objeto(&s, novo, &biblioteca).unwrap();
        assert_eq!(origem.fonte.as_deref(), Some("Exemplo"));
        assert_eq!(origem.licenca, None, "a licença do outro crédito não entra");
        assert_eq!(origem.aviso, Some(SemOrigem::FaltaLicenca));
        let texto = aviso_do_credito(SemOrigem::FaltaLicenca);
        assert!(texto.contains("licença"), "{texto}");
        assert!(!texto.contains("autor"), "{texto}");
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn credito_com_fonte_travada_e_licenca_completa_nao_pede_o_autor_na_fonte() {
        // F2: a fonte e a licença vêm do crédito do objeto, e os campos ficam travados. O autor do item não passa, mas
        // ninguém pode escrevê-lo na Fonte travada: com os dois campos completos, não há o que avisar.
        let pasta = pasta_nova("credito-travado-completo");
        editor::biblioteca::criar_pasta_padrao(&pasta).unwrap();
        let item = guardar_item(
            &pasta,
            "Lustre travado",
            Some("Fornecedor"),
            Some("CC0-1.0"),
            Some(credito_de("Outra fonte", "CC-BY-4.0", "Joana de Teste")),
        );
        let bytes = editor::biblioteca::ler_glb(&pasta, &item.id).unwrap();
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let novo = s
            .inserir_objeto_da_biblioteca_do_arquivo(
                &bytes,
                &item.nome,
                &editor::biblioteca_empresa::arquivo_do_item(&item.id),
                Some(credito_de("Exemplo", "CC-BY-4.0", "Maria de Teste")),
                None,
            )
            .unwrap();
        let biblioteca = EstadoDaBiblioteca {
            lido: ler(&pasta).unwrap(),
            ..Default::default()
        };
        let origem = origem_do_objeto(&s, novo, &biblioteca).unwrap();
        assert_eq!(origem.fonte.as_deref(), Some("Exemplo"));
        assert_eq!(origem.licenca.as_deref(), Some("CC-BY-4.0"));
        assert!(origem.fonte_do_credito && origem.licenca_do_credito);
        assert_eq!(origem.aviso, None);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn origem_nao_preenche_o_outro_campo_quando_a_pessoa_digitou_num_deles() {
        // F3: se a pessoa escreveu só a Licença, a Fonte da lista não entra sozinha; o que ela não mexeu, e nada digitado,
        // ganha a origem (sem digitação, os dois campos entram).
        let ao_abrir = campos("", "", 0);
        let origem = Origem {
            fonte: Some("Fornecedor".into()),
            licenca: Some("CC0-1.0".into()),
            apoio: None,
            fonte_do_credito: false,
            licenca_do_credito: false,
            credito_do_item: None,
            aviso: None,
        };
        assert_eq!(
            campos_ao_chegar_a_origem(&ao_abrir, &campos("", "Minha licença", 0), &origem, false),
            campos("", "Minha licença", 0),
            "a fonte não entra quando a licença foi digitada"
        );
        assert_eq!(
            campos_ao_chegar_a_origem(&ao_abrir, &campos("", "", 0), &origem, false),
            campos("Fornecedor", "CC0-1.0", 0),
            "sem digitação, os dois campos entram"
        );
    }

    #[test]
    fn item_com_credito_sem_autor_nao_avisa_que_o_autor_nao_passa() {
        // V4: crédito sem autor não tem autor que deixe de passar. Objeto sem crédito recebe a fonte e a licença do
        // crédito do item, sem aviso de autor.
        let pasta = pasta_nova("credito-sem-autor");
        editor::biblioteca::criar_pasta_padrao(&pasta).unwrap();
        let item = guardar_item(
            &pasta,
            "Lustre sem autor",
            Some("Fornecedor"),
            Some("CC0-1.0"),
            Some(credito_de("Exemplo", "CC-BY-4.0", "")),
        );
        let bytes = editor::biblioteca::ler_glb(&pasta, &item.id).unwrap();
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let novo = s
            .inserir_objeto_da_biblioteca_do_arquivo(
                &bytes,
                &item.nome,
                &editor::biblioteca_empresa::arquivo_do_item(&item.id),
                None,
                None,
            )
            .unwrap();
        let biblioteca = EstadoDaBiblioteca {
            lido: ler(&pasta).unwrap(),
            ..Default::default()
        };
        let origem = origem_do_objeto(&s, novo, &biblioteca).unwrap();
        assert_eq!(origem.fonte.as_deref(), Some("Exemplo"));
        assert_eq!(origem.licenca.as_deref(), Some("CC-BY-4.0"));
        assert_eq!(origem.aviso, None);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    /// Um objeto com o código de um item da biblioteca (sem crédito), no projeto de exemplo.
    fn objeto_com_codigo_do_item(pasta: &Path) -> (Sessao, Id<ObjetoMalha>) {
        let item = guardar_item(
            pasta,
            "Lustre da sala",
            Some("Fornecedor de teste"),
            Some("CC0-1.0"),
            None,
        );
        let bytes = editor::biblioteca::ler_glb(pasta, &item.id).unwrap();
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let novo = s
            .inserir_objeto_da_biblioteca_do_arquivo(
                &bytes,
                &item.nome,
                &editor::biblioteca_empresa::arquivo_do_item(&item.id),
                None,
                None,
            )
            .unwrap();
        (s, novo)
    }

    /// O estado do diálogo de guardar do objeto `id` logo depois de abrir: a origem pendente que trava o botão, com os
    /// campos vazios como a tela os põe. Quem chama põe a leitura em curso (ou não).
    fn dialogo_aberto_esperando_a_origem(id: Id<ObjetoMalha>) -> EstadoDaBiblioteca {
        EstadoDaBiblioteca {
            guardar_id: Some(id),
            origem_pendente: Some(OrigemPendente {
                id,
                ao_abrir: campos("", "", 0),
                apoio_da_receita: false,
                espera: biblioteca_tela::AVISO_LENDO_ORIGEM,
                bloqueia: true,
            }),
            ..Default::default()
        }
    }

    #[test]
    fn sequencia_abrir_digitar_e_a_leitura_chegar_entra_so_o_que_nao_foi_digitado() {
        // F7 e F3: o diálogo abre com a leitura em curso, a pessoa digita a Fonte, e a leitura chega. Enquanto a leitura
        // roda, a origem espera. Quando ela chega, a fonte digitada fica, a licença não entra (F3), e o apoio do item
        // entra.
        let pasta = pasta_nova("sequencia-abrir-digitar");
        editor::biblioteca::criar_pasta_padrao(&pasta).unwrap();
        let (s, novo) = objeto_com_codigo_do_item(&pasta);
        let (_envio, recebe) = mpsc::channel();
        let mut b = dialogo_aberto_esperando_a_origem(novo);
        b.leitura = Some(recebe);
        let teto = biblioteca_tela::indice_do_apoio(Apoio::Teto);

        assert_eq!(
            origem_que_chega(&mut b, &s, true, false, campos("Minha fonte", "", 0), ""),
            None,
            "com a leitura em curso, nada entra"
        );
        assert!(b.origem_pendente.is_some(), "a espera fica para a leitura");

        b.leitura = None;
        b.lido = ler(&pasta).unwrap();
        b.lida = true;
        assert_eq!(
            origem_que_chega(&mut b, &s, true, false, campos("Minha fonte", "", 0), ""),
            Some((campos("Minha fonte", "", teto), String::new()))
        );
        assert!(b.origem_pendente.is_none(), "a espera é gasta uma vez");
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn gravacao_que_falha_com_a_leitura_em_curso_leva_a_origem_na_segunda_tentativa() {
        // F1: a gravação falha antes de a leitura chegar. A origem não entra com a lista vazia (ela ainda não chegou);
        // a leitura que chega depois entra, e a segunda tentativa leva a fonte e a licença.
        let pasta = pasta_nova("gravacao-falha-leitura-em-curso");
        editor::biblioteca::criar_pasta_padrao(&pasta).unwrap();
        let (s, novo) = objeto_com_codigo_do_item(&pasta);
        let (_envio, recebe) = mpsc::channel();
        let mut b = dialogo_aberto_esperando_a_origem(novo);
        b.leitura = Some(recebe);
        let teto = biblioteca_tela::indice_do_apoio(Apoio::Teto);

        // A falha chega com a leitura ainda rodando: o diálogo está aberto, sem gravação em curso.
        assert_eq!(
            origem_que_chega(&mut b, &s, true, false, campos("", "", 0), ""),
            None,
            "a falha da gravação não gasta a origem com a lista vazia"
        );
        assert!(b.origem_pendente.is_some());

        b.leitura = None;
        b.lido = ler(&pasta).unwrap();
        b.lida = true;
        assert_eq!(
            origem_que_chega(&mut b, &s, true, false, campos("", "", 0), ""),
            Some((
                campos("Fornecedor de teste", "CC0-1.0", teto),
                String::new()
            )),
            "a segunda tentativa leva a fonte e a licença"
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn item_que_esta_na_pasta_mas_nao_foi_lido_nao_diz_que_saiu_da_biblioteca() {
        // V2: o item está na pasta da biblioteca, mas a leitura não pôde lê-lo (ele fica em `problemas`). O aviso diz
        // que ele não pôde ser lido, e não que saiu da biblioteca.
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let novo = s
            .inserir_objeto_da_biblioteca_do_arquivo(
                &glb_de_teste(),
                "Lustre",
                &editor::biblioteca_empresa::arquivo_do_item("abc"),
                None,
                None,
            )
            .unwrap();
        let biblioteca = EstadoDaBiblioteca {
            lido: Lido {
                itens: Vec::new(),
                problemas: vec![Problema {
                    pasta: "abc".into(),
                    motivo: "arquivo ilegível".into(),
                }],
            },
            ..Default::default()
        };
        assert_eq!(
            origem_do_objeto(&s, novo, &biblioteca),
            Err(SemOrigem::NaoLido)
        );
        let texto = aviso_do_credito(SemOrigem::NaoLido);
        assert!(texto.contains("não pôde ser lido"), "{texto}");
        assert!(!texto.contains("não está"), "{texto}");
    }
}
