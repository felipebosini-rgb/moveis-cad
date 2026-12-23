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
    DadosDoObjetoGuardado, PedidoDeGuardar, apoio_inicial, id_do_item_pelo_arquivo, medida_do_glb,
};
use editor::{Configuracao, Item, Sessao};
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
        if self.origem_pendente.is_some() {
            return Err(Recusa::OrigemPendente);
        }
        self.guardar_pedido.take().ok_or(Recusa::SemMedida)
    }

    /// O que o diálogo mostra de espera e se o botão Guardar liga: (texto da espera, pronto). Pronto quer dizer que a
    /// medida chegou e a origem já foi resolvida; os dois chegam em qualquer ordem (Q1).
    pub fn espera(&self) -> (String, bool) {
        let texto = self
            .origem_pendente
            .as_ref()
            .map(|pendente| pendente.espera.to_owned())
            .unwrap_or_default();
        let pronto = biblioteca_tela::pode_guardar(
            self.guardar_pedido.is_some(),
            self.origem_pendente.is_some(),
        );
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

/// A decoração com modelo selecionada, se é só uma.
fn decoracao_unica(s: &Sessao) -> Option<Id<ObjetoMalha>> {
    let mut itens = s.selecao().itens();
    match (itens.next(), itens.next()) {
        (Some(Item::Decoracao(id)), None) => Some(id),
        _ => None,
    }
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
    let Some(id) = decoracao_unica(&e.projeto.sessao) else {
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
    let pendente = espera_a_origem(
        codigo_da_empresa_do_objeto(&e.projeto.sessao, id).as_deref(),
        &e.biblioteca,
        pode.is_ok(),
    );
    let apoio_da_receita =
        apoio_inicial(e.projeto.sessao.objeto_parametrico(id).as_ref()).is_some();
    let (origem, sem_origem) = match origem_do_objeto(&e.projeto.sessao, id, &e.biblioteca) {
        Ok(origem) => (origem, None),
        Err(motivo) => (Origem::default(), Some(motivo)),
    };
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
    // Com a leitura pendente, o aviso do crédito espera a leitura (senão diria "não achado" antes de ler).
    ui.set_guardar_aviso(aviso_ao_abrir(sabido, pendente, sem_origem).into());
    ui.set_guardar_fonte_do_credito(origem.fonte_do_credito);
    ui.set_guardar_licenca_do_credito(origem.licenca_do_credito);
    ui.set_guardar_ocupado(false);
    e.biblioteca.guardar_pedido = None;
    e.biblioteca.guardar_id = Some(id);
    e.biblioteca.medida = None;
    // Com fonte e licença do crédito, a origem só traz o apoio: a espera fala só dele (D5).
    let so_falta_apoio = origem.fonte_do_credito && origem.licenca_do_credito;
    e.biblioteca.origem_pendente = pendente.then_some(OrigemPendente {
        id,
        ao_abrir,
        apoio_da_receita,
        espera: if so_falta_apoio {
            biblioteca_tela::AVISO_LENDO_APOIO
        } else {
            biblioteca_tela::AVISO_LENDO_ORIGEM
        },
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
}

/// Por que a origem de um item da empresa não pôde ser dada (T3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemOrigem {
    /// Nenhum item da lista confere com o objeto (ou o item do código sumiu da biblioteca).
    NaoAchada,
    /// Mais de um item da lista tem o mesmo GLB: a origem seria de um deles, e a tela não sabe qual.
    Ambigua,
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
    // Com crédito no objeto, fonte e licença são as dele (M2). Campo vazio no crédito usa o da lista (D3). A lista dá
    // também o apoio, e o item que não se acha na lista não é aviso: o crédito já diz de onde veio.
    let da_lista = pela_lista.ok();
    let fonte = texto_do_credito(&credito.fonte);
    let licenca = texto_do_credito(&credito.licenca);
    Ok(Origem {
        fonte_do_credito: fonte.is_some(),
        licenca_do_credito: licenca.is_some(),
        fonte: fonte.or_else(|| da_lista.as_ref().and_then(|o| o.fonte.clone())),
        licenca: licenca.or_else(|| da_lista.as_ref().and_then(|o| o.licenca.clone())),
        apoio: da_lista.and_then(|o| o.apoio),
    })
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
    if let Some(codigo) = id_do_item_pelo_arquivo(&recurso.nome_original) {
        // O sha256 que vale é o do arquivo original (o GLB como foi importado, que a biblioteca guardou). O recurso que
        // o objeto usa pode ser a versão limpa da importação, com outro sha256.
        let hash = hash_do_arquivo_original(s, id).unwrap_or(&recurso.hash);
        return origem_da_empresa(codigo, hash, biblioteca.itens());
    }
    let Some(acervo) = crate::acervo_app::instalado() else {
        return Ok(Origem::default());
    };
    let Some(id_do_acervo) = biblioteca_tela::id_do_acervo_pelo_arquivo(&recurso.nome_original)
    else {
        return Ok(Origem::default());
    };
    Ok(match acervo.item(&id_do_acervo) {
        Some(item) => {
            let (fonte, licenca, apoio) = biblioteca_tela::origem_do_item_do_acervo(
                &item.fonte,
                &item.autor,
                &item.url,
                &item.licenca,
                item.apoio,
            );
            Origem {
                fonte,
                licenca,
                apoio,
                fonte_do_credito: false,
                licenca_do_credito: false,
            }
        }
        None => Origem::default(),
    })
}

/// A origem de um item da empresa (código `codigo`, do nome do arquivo) para um objeto com o sha256 `sha256_do_objeto`.
/// Vale só se o sha256 acha um único item na lista e esse item é o do código (T3): dois itens com o mesmo GLB
/// dividiriam o crédito do primeiro. Em dúvida, nada (a tela deixa os campos vazios e avisa).
pub fn origem_da_empresa(
    codigo: &str,
    sha256_do_objeto: &str,
    itens: &[ItemLido],
) -> Result<Origem, SemOrigem> {
    let mesmo_glb: Vec<&ItemLido> = itens
        .iter()
        .filter(|lido| lido.item.glb_sha256 == sha256_do_objeto)
        .collect();
    match mesmo_glb.as_slice() {
        [] => Err(SemOrigem::NaoAchada),
        [unico] if unico.item.id == codigo => Ok(Origem {
            fonte: unico.item.fonte.clone(),
            licenca: unico.item.licenca.clone(),
            apoio: Some(unico.item.apoio),
            fonte_do_credito: false,
            licenca_do_credito: false,
        }),
        [_] => Err(SemOrigem::NaoAchada),
        _ => Err(SemOrigem::Ambigua),
    }
}

/// O recurso (o arquivo do projeto) de um objeto de malha, se ele existe.
fn recurso_do_objeto(s: &Sessao, id: Id<ObjetoMalha>) -> Option<&Recurso> {
    let malha = s.projeto().malhas().obter(id)?;
    s.projeto().recursos().obter(malha.recurso)
}

/// O sha256 do arquivo original do objeto (o GLB como foi importado), se o objeto tem um.
fn hash_do_arquivo_original(s: &Sessao, id: Id<ObjetoMalha>) -> Option<&str> {
    let malha = s.projeto().malhas().obter(id)?;
    let original = malha.recurso_original?;
    s.projeto()
        .recursos()
        .obter(original)
        .map(|recurso| recurso.hash.as_str())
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
            "Não achamos este item na biblioteca da empresa: confira a fonte e a licença."
        }
        SemOrigem::Ambigua => {
            "Este modelo é igual a mais de um item da biblioteca: confira a fonte e a licença."
        }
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

/// O aviso do diálogo ao abrir. Com a origem pendente, o aviso de apoio e o do crédito esperam a leitura: a origem
/// que chegar refaz os dois (PR 9 M1). Sem a espera, é o aviso de sempre.
pub fn aviso_ao_abrir(apoio_sabido: bool, pendente: bool, sem_origem: Option<SemOrigem>) -> String {
    if pendente {
        String::new()
    } else {
        aviso_do_guardar("", apoio_sabido, sem_origem)
    }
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
    let texto = |posto: &String, digitado: &String, da_origem: &Option<String>| {
        if digitado == posto {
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
    let Some(id) = e.biblioteca.origem_pendente.as_ref().map(|p| p.id) else {
        return;
    };
    let ui = app.global::<BibliotecaUi>();
    let destino = biblioteca_tela::destino_da_origem(
        ui.get_guardar_aberto(),
        ui.get_guardar_ocupado(),
        e.biblioteca.guardar_id == Some(id),
    );
    if destino == biblioteca_tela::DestinoDaOrigem::Esperar {
        return;
    }
    let Some(pendente) = e.biblioteca.origem_pendente.take() else {
        return;
    };
    if destino == biblioteca_tela::DestinoDaOrigem::Descartar {
        return;
    }
    let resultado = origem_do_objeto(&e.projeto.sessao, pendente.id, &e.biblioteca);
    let origem = resultado.clone().unwrap_or_default();
    let agora = CamposDoGuardar {
        fonte: ui.get_guardar_fonte().to_string(),
        licenca: ui.get_guardar_licenca().to_string(),
        apoio: ui.get_guardar_apoio(),
    };
    let novos = campos_ao_chegar_a_origem(
        &pendente.ao_abrir,
        &agora,
        &origem,
        pendente.apoio_da_receita,
    );
    ui.set_guardar_fonte(novos.fonte.as_str().into());
    ui.set_guardar_licenca(novos.licenca.as_str().into());
    ui.set_guardar_apoio(novos.apoio);
    let sabido = pendente.apoio_da_receita || origem.apoio.is_some();
    let aviso = aviso_do_guardar(ui.get_guardar_aviso().as_ref(), sabido, resultado.err());
    ui.set_guardar_aviso(aviso.as_str().into());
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
        let cena = importador::gltf::ler_glb(glb, &importador::Opcoes::default()).ok()?;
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
            })
        );
        // O item da empresa está na lista: não há o que ler de novo.
        assert!(!precisa_ler_para_a_origem(Some(&item.id), &biblioteca));
        // Sem o item na última leitura da biblioteca, a origem não se acha (T1 lê de novo; T3 avisa).
        assert_eq!(
            origem_do_objeto(&s, novo, &EstadoDaBiblioteca::default()),
            Err(SemOrigem::NaoAchada)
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
            })
        );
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
        };
        let teto = biblioteca_tela::indice_do_apoio(Apoio::Teto);
        assert_eq!(
            campos_ao_chegar_a_origem(&ao_abrir, &campos("", "", 0), &origem, false),
            campos("Fornecedor", "CC-BY-4.0", teto),
            "campos intactos ganham a origem"
        );
        assert_eq!(
            campos_ao_chegar_a_origem(&ao_abrir, &campos("Minha fonte", "", 0), &origem, false),
            campos("Minha fonte", "CC-BY-4.0", teto),
            "a fonte digitada fica, e a licença intacta ganha a origem"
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
        assert!(achada.starts_with("Não achamos este item"), "{achada}");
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
            tudo.starts_with(AVISO_SEM_APOIO) && tudo.contains("Não achamos"),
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
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
