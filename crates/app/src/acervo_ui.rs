//! A tela do acervo e os créditos (PR 3): a ligação com o Slint. A decisão (abas, busca, ordem,
//! créditos, textos, miniaturas) mora em `acervo_tela`; aqui se guarda o que é da tela (a aba, a
//! busca, o item escolhido, o cache das miniaturas) e se leva tudo para a janela.
//!
//! As miniaturas são lidas numa thread de trabalho (decodificar uma foto de 2K não pode travar a
//! interface). A thread manda cada miniatura por um canal, e um temporizador da janela as põe no
//! cache e na grade, na thread da interface: o `slint::Image` só existe nela.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use acervo::{Acervo, Item};
use editor::{ModoSelecao, Sessao};
use slint::{
    ComponentHandle, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, Timer, TimerMode,
    VecModel,
};

use crate::acervo_app;
use crate::acervo_tela::{self, Aba, LinhaDeCredito, Miniatura, TextoDeLicenca};
use crate::arquivo_ui::Ctx;
use crate::{AcervoUi, CreditosUi, DetalheAcervoUi, Estado, ItemAcervoUi, Janela, LinhaCreditoUi};

/// Quantas miniaturas cabem numa linha da grade (a largura da grade na tela).
const COLUNAS: usize = 4;

/// De quanto em quanto tempo a interface recebe as miniaturas que chegaram.
const INTERVALO: Duration = Duration::from_millis(40);

/// O que a tela do acervo e os créditos guardam. Quem lê e escreve é a janela (na thread da
/// interface); as miniaturas chegam pelo canal, lidas em outra thread.
pub struct EstadoDoAcervo {
    pub aberta: bool,
    aba: Aba,
    busca: String,
    selecionado: Option<String>,
    mensagem: String,
    mensagem_aviso: bool,
    creditos_aberta: bool,
    texto_atual: usize,
    /// As miniaturas prontas, por id do item (só na thread da interface).
    miniaturas: HashMap<String, slint::Image>,
    /// Os ids cuja miniatura já foi pedida e ainda não chegou (para não pedir de novo).
    em_voo: HashSet<String>,
    envio: mpsc::Sender<(String, Miniatura)>,
    chegadas: mpsc::Receiver<(String, Miniatura)>,
    /// O modelo da grade que a janela mostra, e o id de cada linha dele.
    grade: Option<Rc<VecModel<ItemAcervoUi>>>,
    ids_da_grade: Vec<String>,
    /// Os créditos e os textos integrais, lidos ao abrir os créditos (não a cada quadro).
    linhas_creditos: Vec<LinhaDeCredito>,
    textos: Vec<TextoDeLicenca>,
    fontes: String,
    /// O temporizador que leva as miniaturas chegadas para a tela (guardado para continuar vivo).
    relogio: Option<Timer>,
}

impl Default for EstadoDoAcervo {
    fn default() -> Self {
        let (envio, chegadas) = mpsc::channel();
        EstadoDoAcervo {
            aberta: false,
            aba: Aba::TODAS[0],
            busca: String::new(),
            selecionado: None,
            mensagem: String::new(),
            mensagem_aviso: false,
            creditos_aberta: false,
            texto_atual: 0,
            miniaturas: HashMap::new(),
            em_voo: HashSet::new(),
            envio,
            chegadas,
            grade: None,
            ids_da_grade: Vec::new(),
            linhas_creditos: Vec::new(),
            textos: Vec::new(),
            fontes: String::new(),
            relogio: None,
        }
    }
}

impl EstadoDoAcervo {
    /// Abre a tela do zero: sem busca, sem item escolhido, sem resultado anterior.
    fn abrir(&mut self) {
        self.aberta = true;
        self.busca.clear();
        self.selecionado = None;
        self.mensagem.clear();
        self.mensagem_aviso = false;
    }

    fn fechar(&mut self) {
        self.aberta = false;
        self.creditos_aberta = false;
    }

    /// Abre os créditos: lê a lista e os textos do acervo instalado (uma vez, ao abrir).
    fn abrir_creditos(&mut self) {
        self.creditos_aberta = true;
        self.texto_atual = 0;
        match acervo_app::instalado() {
            Some(acervo) => {
                self.linhas_creditos = acervo_tela::creditos(&acervo);
                self.textos = acervo_tela::textos_de_licenca(&acervo);
                self.fontes = acervo_tela::frase_das_fontes(&acervo);
            }
            None => {
                self.linhas_creditos.clear();
                self.textos.clear();
                self.fontes.clear();
            }
        }
    }
}

/// Liga a tela do acervo e os créditos às janelas, e liga o temporizador das miniaturas.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<AcervoUi>();

    {
        let relogio_ctx = ctx.clone();
        let relogio = Timer::default();
        relogio.start(TimerMode::Repeated, INTERVALO, move || drenar(&relogio_ctx));
        if let Ok(mut e) = ctx.estado.try_borrow_mut() {
            e.acervo.relogio = Some(relogio);
        }
    }

    {
        let ctx = ctx.clone();
        ui.on_abrir_tela(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.acervo.abrir();
                atualizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_fechar(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.acervo.fechar();
                atualizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_escolher_aba(move |indice| {
            ctx.com_estado_e_janela(|app, e| {
                if let Some(aba) = usize::try_from(indice).ok().and_then(Aba::do_indice) {
                    e.acervo.aba = aba;
                }
                atualizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_buscar(move |texto: SharedString| {
            ctx.com_estado_e_janela(|app, e| {
                e.acervo.busca = texto.to_string();
                atualizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_escolher_item(move |id: SharedString| {
            ctx.com_estado_e_janela(|app, e| {
                e.acervo.selecionado = Some(id.to_string());
                atualizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_aplicar(move || {
            ctx.com_estado_e_janela(|app, e: &mut Estado| {
                let Some(id) = e.acervo.selecionado.clone() else {
                    return;
                };
                let Some(acervo) = acervo_app::instalado() else {
                    return;
                };
                let nome = acervo.item(&id).map(|i| i.nome.clone()).unwrap_or_default();
                match e
                    .projeto
                    .sessao
                    .aplicar_acervo_nas_selecionadas(&acervo, &id)
                {
                    Ok(_) => {
                        e.acervo.mensagem = e.projeto.sessao.mensagem().to_owned();
                        e.acervo.mensagem_aviso = false;
                    }
                    Err(erro) => {
                        e.acervo.mensagem = format!("Não foi possível aplicar {nome}: {erro}");
                        e.acervo.mensagem_aviso = true;
                    }
                }
                atualizar(app, e);
                crate::redesenhar(app, e);
            });
        });
    }

    let creditos = app.global::<CreditosUi>();
    {
        let ctx = ctx.clone();
        creditos.on_abrir(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.acervo.abrir_creditos();
                espelhar_creditos(app, &e.acervo);
            });
        });
    }
    {
        let ctx = ctx.clone();
        creditos.on_fechar(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.acervo.creditos_aberta = false;
                espelhar_creditos(app, &e.acervo);
            });
        });
    }
    {
        let ctx = ctx.clone();
        creditos.on_escolher_texto(move |indice| {
            ctx.com_estado_e_janela(|app, e| {
                if let Ok(i) = usize::try_from(indice)
                    && i < e.acervo.textos.len()
                {
                    e.acervo.texto_atual = i;
                }
                espelhar_creditos(app, &e.acervo);
            });
        });
    }

    capturas_de_teste(ctx);
}

/// Só nas compilações de teste (sob Xvfb ninguém clica): as variáveis abrem a tela já no estado da
/// captura. `AXIORDOS_TESTE_ACERVO=1` abre a tela; `AXIORDOS_TESTE_ACERVO_ABA=<n>` escolhe a aba;
/// `AXIORDOS_TESTE_ACERVO_ITEM=<id>` escolhe o item; `AXIORDOS_TESTE_ACERVO_SELECAO=1` seleciona as
/// peças do primeiro móvel; `AXIORDOS_TESTE_ACERVO_CREDITOS=1` abre os créditos.
fn capturas_de_teste(ctx: &Ctx) {
    let ativo = |variavel: &str| -> Option<String> {
        if cfg!(debug_assertions) {
            std::env::var(variavel).ok().filter(|v| !v.is_empty())
        } else {
            None
        }
    };
    let abrir = ativo("AXIORDOS_TESTE_ACERVO").is_some();
    let aba = ativo("AXIORDOS_TESTE_ACERVO_ABA").and_then(|v| v.parse::<usize>().ok());
    let item = ativo("AXIORDOS_TESTE_ACERVO_ITEM");
    let selecao = ativo("AXIORDOS_TESTE_ACERVO_SELECAO").is_some();
    let creditos = ativo("AXIORDOS_TESTE_ACERVO_CREDITOS").is_some();
    if !(abrir || creditos) {
        return;
    }
    ctx.com_estado_e_janela(|app, e| {
        if selecao {
            let movel = e
                .projeto
                .sessao
                .projeto()
                .moveis()
                .iter()
                .next()
                .map(|(id, _)| id);
            if let Some(movel) = movel {
                let chapas: Vec<_> = e
                    .projeto
                    .sessao
                    .projeto()
                    .chapas()
                    .iter()
                    .filter(|(_, c)| c.movel == movel)
                    .map(|(id, _)| id)
                    .collect();
                e.projeto
                    .sessao
                    .selecionar_chapas(movel, &chapas, ModoSelecao::Substituir);
            }
        }
        if abrir {
            e.acervo.abrir();
            if let Some(i) = aba {
                e.acervo.aba = Aba::do_indice(i).unwrap_or(e.acervo.aba);
            }
            e.acervo.selecionado = item;
        }
        if creditos {
            e.acervo.abrir_creditos();
        }
        atualizar(app, e);
        espelhar_creditos(app, &e.acervo);
    });
}

/// Leva o estado da tela do acervo (e a seleção da sessão) para a janela.
fn atualizar(app: &Janela, e: &mut Estado) {
    espelhar(app, &mut e.acervo, &e.projeto.sessao);
}

/// As miniaturas que chegaram da thread de trabalho: vão para o cache e para a linha da grade.
fn drenar(ctx: &Ctx) {
    let Ok(mut e) = ctx.estado.try_borrow_mut() else {
        return;
    };
    let estado = &mut *e;
    while let Ok((id, miniatura)) = estado.acervo.chegadas.try_recv() {
        estado.acervo.em_voo.remove(&id);
        let imagem = imagem_de(&miniatura);
        if let (Some(i), Some(grade)) = (
            estado.acervo.ids_da_grade.iter().position(|x| *x == id),
            estado.acervo.grade.as_ref(),
        ) && let Some(mut linha) = grade.row_data(i)
        {
            linha.miniatura = imagem.clone();
            linha.tem_miniatura = true;
            grade.set_row_data(i, linha);
        }
        estado.acervo.miniaturas.insert(id, imagem);
    }
}

/// A miniatura pronta para o Slint (só na thread da interface): os bytes RGBA da miniatura, sem cópia
/// para outro formato.
fn imagem_de(m: &Miniatura) -> slint::Image {
    slint::Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
        &m.rgba[..],
        m.largura,
        m.altura,
    ))
}

/// Pede em segundo plano as miniaturas que ainda não estão no cache nem a caminho. Cada uma é
/// lida, reduzida e enviada; a imagem grande é descartada antes da próxima.
fn pedir_miniaturas(e: &mut EstadoDoAcervo, acervo: &Arc<Acervo>, ids: Vec<String>) {
    let ids: Vec<String> = ids
        .into_iter()
        .filter(|id| !e.miniaturas.contains_key(id) && e.em_voo.insert(id.clone()))
        .collect();
    if ids.is_empty() {
        return;
    }
    let acervo = Arc::clone(acervo);
    let envio = e.envio.clone();
    std::thread::spawn(move || {
        for id in ids {
            let miniatura = acervo_tela::miniatura_do_item(&acervo, &id);
            if envio.send((id, miniatura)).is_err() {
                break;
            }
        }
    });
}

/// O índice, em `textos`, do aviso de um item (`-1` se não tem).
fn indice_do_aviso(textos: &[TextoDeLicenca], aviso: Option<&str>) -> i32 {
    aviso
        .and_then(|caminho| textos.iter().position(|t| t.caminho == caminho))
        .map_or(-1, |i| i as i32)
}

fn espelhar_creditos(app: &Janela, e: &EstadoDoAcervo) {
    let ui = app.global::<CreditosUi>();
    ui.set_aberta(e.creditos_aberta);
    if !e.creditos_aberta {
        return;
    }
    let instalado = acervo_app::instalado().is_some();
    ui.set_instalado(instalado);
    ui.set_motivo(acervo_app::motivo_sem_acervo().unwrap_or_default().into());
    ui.set_fontes(e.fontes.as_str().into());
    let linhas: Vec<LinhaCreditoUi> = e
        .linhas_creditos
        .iter()
        .map(|l| LinhaCreditoUi {
            nome: l.nome.as_str().into(),
            fonte: l.fonte.as_str().into(),
            autor: l.autor.as_str().into(),
            licenca: l.licenca.as_str().into(),
            url: l.url.as_str().into(),
            tem_aviso: l.aviso.is_some(),
            aviso_indice: indice_do_aviso(&e.textos, l.aviso.as_deref()),
        })
        .collect();
    ui.set_linhas(ModelRc::new(VecModel::from(linhas)));
    let titulos: Vec<SharedString> = e
        .textos
        .iter()
        .map(|t| SharedString::from(t.titulo.as_str()))
        .collect();
    ui.set_titulos(ModelRc::new(VecModel::from(titulos)));
    ui.set_texto_atual(e.texto_atual as i32);
    let texto = e.textos.get(e.texto_atual).map_or("", |t| t.texto.as_str());
    ui.set_texto(texto.into());
}

/// O que a tela do acervo mostra agora: as abas, a grade da aba (com a busca), o item escolhido, o
/// que aplicar às peças selecionadas e o resultado.
fn espelhar(app: &Janela, e: &mut EstadoDoAcervo, sessao: &Sessao) {
    let ui = app.global::<AcervoUi>();
    ui.set_aberta(e.aberta);
    if !e.aberta {
        return;
    }
    ui.set_abas(ModelRc::new(VecModel::from(
        Aba::TODAS
            .iter()
            .map(|a| SharedString::from(a.rotulo()))
            .collect::<Vec<_>>(),
    )));
    ui.set_aba_atual(e.aba.indice() as i32);
    ui.set_busca(e.busca.as_str().into());
    ui.set_mensagem(e.mensagem.as_str().into());
    ui.set_mensagem_aviso(e.mensagem_aviso);

    let materiais = sessao.materiais_das_pecas_selecionadas();
    ui.set_pode_aplicar(!materiais.is_empty());
    ui.set_linhas_aplicar(ModelRc::new(VecModel::from(
        materiais
            .iter()
            .map(|m| {
                SharedString::from(format!(
                    "Muda a aparência de todas as peças em {} ({} {})",
                    m.nome,
                    m.pecas,
                    if m.pecas == 1 { "peça" } else { "peças" }
                ))
            })
            .collect::<Vec<_>>(),
    )));

    let Some(acervo) = acervo_app::instalado() else {
        ui.set_instalado(false);
        ui.set_motivo(acervo_app::motivo_sem_acervo().unwrap_or_default().into());
        ui.set_resumo("".into());
        ui.set_itens(ModelRc::new(VecModel::from(Vec::<ItemAcervoUi>::new())));
        ui.set_tem_detalhe(false);
        e.grade = None;
        e.ids_da_grade.clear();
        return;
    };
    ui.set_instalado(true);
    ui.set_motivo("".into());
    ui.set_resumo(format!("{} itens no acervo", acervo.manifesto().itens.len()).into());

    let itens: Vec<&Item> = acervo_tela::itens_da_aba(&acervo, e.aba, &e.busca);
    let mut linhas = Vec::with_capacity(itens.len());
    let mut ids = Vec::with_capacity(itens.len());
    let mut a_pedir = Vec::new();
    for (i, item) in itens.iter().enumerate() {
        let miniatura = e.miniaturas.get(&item.id).cloned();
        if miniatura.is_none() {
            a_pedir.push(item.id.clone());
        }
        linhas.push(ItemAcervoUi {
            id: item.id.as_str().into(),
            nome: item.nome.as_str().into(),
            detalhe: acervo_tela::detalhe_do_item(item).into(),
            tem_miniatura: miniatura.is_some(),
            miniatura: miniatura.unwrap_or_default(),
            linha: (i / COLUNAS) as i32,
            coluna: (i % COLUNAS) as i32,
            selecionado: e.selecionado.as_deref() == Some(item.id.as_str()),
        });
        ids.push(item.id.clone());
    }
    let grade = Rc::new(VecModel::from(linhas));
    ui.set_itens(ModelRc::new(grade.clone()));
    e.grade = Some(grade);
    e.ids_da_grade = ids;
    pedir_miniaturas(e, &acervo, a_pedir);

    match e.selecionado.as_deref().and_then(|id| acervo.item(id)) {
        Some(item) => {
            ui.set_tem_detalhe(true);
            ui.set_detalhe(detalhe_de(item));
        }
        None => ui.set_tem_detalhe(false),
    }
}

/// O que o painel do item escolhido mostra.
fn detalhe_de(item: &Item) -> DetalheAcervoUi {
    DetalheAcervoUi {
        nome: item.nome.as_str().into(),
        fonte: item.fonte.as_str().into(),
        url: item.url.as_str().into(),
        autor: item.autor.as_str().into(),
        licenca: item.licenca.as_str().into(),
        tamanho: acervo_tela::tamanho_do_item(item)
            .unwrap_or_else(|| "sem tamanho físico".to_owned())
            .into(),
    }
}
