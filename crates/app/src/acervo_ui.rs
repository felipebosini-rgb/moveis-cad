//! A tela do acervo e os créditos (PR 3): a ligação com o Slint. A decisão (abas, busca, ordem,
//! créditos, textos, miniaturas) mora em `acervo_tela`; aqui se guarda o que é da tela (a aba, a
//! busca, o item escolhido, o cache das miniaturas) e se leva tudo para a janela.
//!
//! As miniaturas são lidas numa única thread de trabalho (decodificar uma foto de 2K não pode travar a
//! interface, e uma thread por troca de aba acumularia decodificações). A thread manda cada miniatura por
//! um canal, e um temporizador da janela as põe no cache e na grade, na thread da interface: o
//! `slint::Image` só existe nela. O temporizador só roda enquanto há miniatura pendente.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use acervo::{Acervos, Categoria, Item};
use editor::{ModoSelecao, Sessao};
use modelo::FaceParede;
use slint::{
    ComponentHandle, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, Timer, TimerMode,
    VecModel,
};

use crate::acervo_app;
use crate::acervo_tela::{
    self, Aba, EstadoDosCreditos, FiltroDeObjeto, Miniatura, NOTA_DA_TROCA, TextoDeLicenca,
};
use crate::arquivo_ui::Ctx;
use crate::{
    AcervoUi, ChipDeFiltroUi, CreditosUi, DetalheAcervoUi, Estado, ItemAcervoUi, Janela,
    LinhaCreditoUi,
};

/// Quantas miniaturas cabem numa linha da grade (a largura da grade na tela).
const COLUNAS: usize = 4;

/// De quanto em quanto tempo a interface recebe as miniaturas que chegaram (só enquanto há pendentes).
const INTERVALO: Duration = Duration::from_millis(40);

/// Quantas miniaturas ficam no cache da tela; passando disso sai a menos usada recentemente.
const LIMITE_DO_CACHE: usize = 300;

/// O que a tela do acervo e os créditos guardam. Quem lê e escreve é a janela (na thread da
/// interface); as miniaturas chegam pelo canal, lidas na thread de trabalho.
pub struct EstadoDoAcervo {
    pub aberta: bool,
    aba: Aba,
    busca: String,
    /// O filtro de subcategoria da aba Objetos (volta a "Todos" ao trocar de aba ou abrir a tela).
    filtro: FiltroDeObjeto,
    /// Os filtros que a linha mostra agora, na ordem; a posição é o índice que a tela devolve no clique.
    filtros_na_tela: Vec<FiltroDeObjeto>,
    selecionado: Option<String>,
    mensagem: String,
    mensagem_aviso: bool,
    creditos_aberta: bool,
    texto_atual: usize,
    /// As miniaturas prontas por id do item, com o número do último uso (só na thread da interface).
    miniaturas: HashMap<String, (slint::Image, u64)>,
    /// Contador de usos do cache (para a menos usada recentemente).
    uso: u64,
    /// O quadro cinza das imagens que não servem: uma só, pequena, compartilhada.
    cinza: Option<slint::Image>,
    /// Os ids cuja miniatura já foi pedida e ainda não chegou (para não pedir de novo).
    em_voo: HashSet<String>,
    envio: mpsc::Sender<(String, Option<Miniatura>)>,
    chegadas: mpsc::Receiver<(String, Option<Miniatura>)>,
    /// Os pedidos para a thread de trabalho (criada no primeiro pedido; uma só).
    pedidos: Option<mpsc::Sender<(Arc<Acervos>, String)>>,
    /// O modelo da grade que a janela mostra, e o id de cada linha dele.
    grade: Option<Rc<VecModel<ItemAcervoUi>>>,
    ids_da_grade: Vec<String>,
    /// Os cômodos listados na tela, na ordem exibida, para mapear o clique do usuário.
    comodos_na_tela: Vec<modelo::Id<modelo::Comodo>>,
    /// Os créditos e os textos integrais, lidos ao abrir os créditos (não a cada quadro).
    creditos: EstadoDosCreditos,
    /// O temporizador que leva as miniaturas chegadas para a tela, e se ele está ligado agora.
    relogio: Option<Timer>,
    relogio_ligado: bool,
    /// O contexto da janela, que o temporizador usa ao ser ligado.
    ctx: Option<Ctx>,
}

impl Default for EstadoDoAcervo {
    fn default() -> Self {
        let (envio, chegadas) = mpsc::channel();
        EstadoDoAcervo {
            aberta: false,
            aba: Aba::TODAS[0],
            busca: String::new(),
            filtro: FiltroDeObjeto::Todos,
            filtros_na_tela: Vec::new(),
            selecionado: None,
            mensagem: String::new(),
            mensagem_aviso: false,
            creditos_aberta: false,
            texto_atual: 0,
            miniaturas: HashMap::new(),
            uso: 0,
            cinza: None,
            em_voo: HashSet::new(),
            envio,
            chegadas,
            pedidos: None,
            grade: None,
            ids_da_grade: Vec::new(),
            comodos_na_tela: Vec::new(),
            creditos: EstadoDosCreditos::default(),
            relogio: None,
            relogio_ligado: false,
            ctx: None,
        }
    }
}

impl EstadoDoAcervo {
    /// Abre a tela do zero: sem busca, sem item escolhido, sem resultado anterior.
    fn abrir(&mut self) {
        self.aberta = true;
        self.busca.clear();
        self.filtro = FiltroDeObjeto::Todos;
        self.selecionado = None;
        self.mensagem.clear();
        self.mensagem_aviso = false;
    }

    /// Fecha a tela e os créditos, e solta as miniaturas (o acervo pode mudar até a próxima abertura).
    pub(crate) fn fechar(&mut self) {
        self.aberta = false;
        self.creditos_aberta = false;
        self.miniaturas.clear();
    }

    /// Mostra um aviso na barra inferior da tela do acervo (por exemplo, quando uma inserção em
    /// segundo plano falha ou é recusada).
    pub(crate) fn mostrar_aviso(&mut self, mensagem: String) {
        self.mensagem = mensagem;
        self.mensagem_aviso = true;
    }

    /// Abre os créditos: lê a lista e os textos do acervo instalado (uma vez, ao abrir).
    fn abrir_creditos(&mut self) {
        self.creditos_aberta = true;
        self.texto_atual = 0;
        let acervo = acervo_app::instalado();
        let motivo = acervo_app::motivo_sem_acervo();
        self.creditos = acervo_tela::estado_dos_creditos(acervo.as_deref(), motivo.as_deref());
    }

    /// O quadro cinza compartilhado (criado na primeira vez, na thread da interface).
    fn cinza(&mut self) -> slint::Image {
        self.cinza.get_or_insert_with(imagem_cinza).clone()
    }

    /// A miniatura do cache, marcando-a como usada agora.
    fn miniatura_em_cache(&mut self, id: &str) -> Option<slint::Image> {
        self.uso += 1;
        let agora = self.uso;
        self.miniaturas.get_mut(id).map(|(imagem, ultimo)| {
            *ultimo = agora;
            imagem.clone()
        })
    }

    /// Guarda uma miniatura pronta. Passando do limite, sai a que foi usada há mais tempo.
    fn guardar_miniatura(&mut self, id: String, imagem: slint::Image) {
        if !self.miniaturas.contains_key(&id) && self.miniaturas.len() >= LIMITE_DO_CACHE {
            let menos_usada = self
                .miniaturas
                .iter()
                .min_by_key(|(_, (_, ultimo))| *ultimo)
                .map(|(chave, _)| chave.clone());
            if let Some(chave) = menos_usada {
                self.miniaturas.remove(&chave);
            }
        }
        self.uso += 1;
        self.miniaturas.insert(id, (imagem, self.uso));
    }

    /// Liga o temporizador das miniaturas, se ele não está ligado e há pedido pendente.
    fn armar_relogio(&mut self) {
        if self.relogio_ligado || self.em_voo.is_empty() {
            return;
        }
        let (Some(ctx), Some(relogio)) = (self.ctx.clone(), self.relogio.as_ref()) else {
            return;
        };
        relogio.start(TimerMode::Repeated, INTERVALO, move || drenar(&ctx));
        self.relogio_ligado = true;
    }

    /// Desliga o temporizador: nada pendente, nada a levar para a tela.
    fn desarmar_relogio(&mut self) {
        if let Some(relogio) = &self.relogio {
            relogio.stop();
        }
        self.relogio_ligado = false;
    }
}

/// Liga a tela do acervo e os créditos às janelas, e guarda o que o temporizador das miniaturas precisa.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<AcervoUi>();

    if let Ok(mut e) = ctx.estado.try_borrow_mut() {
        e.acervo.relogio = Some(Timer::default());
        e.acervo.ctx = Some(ctx.clone());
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
                if let Some(aba) = usize::try_from(indice).ok().and_then(Aba::do_indice)
                    && e.acervo.aba != aba
                {
                    e.acervo.aba = aba;
                    e.acervo.selecionado = None;
                    // Trocar de aba volta o filtro de subcategoria para "Todos".
                    e.acervo.filtro = FiltroDeObjeto::Todos;
                }
                atualizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_escolher_filtro(move |indice| {
            ctx.com_estado_e_janela(|app, e| {
                if let Some(filtro) = usize::try_from(indice)
                    .ok()
                    .and_then(|i| e.acervo.filtros_na_tela.get(i).copied())
                {
                    e.acervo.filtro = filtro;
                    e.acervo.selecionado = None;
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
                // Busca que esconde o item escolhido limpa a escolha, como o filtro faz.
                if let Some(acervo) = acervo_app::instalado() {
                    e.acervo.selecionado = acervo_tela::escolha_depois_da_busca(
                        &acervo,
                        e.acervo.aba,
                        &e.acervo.busca,
                        e.acervo.filtro,
                        e.acervo.selecionado.as_deref(),
                    );
                }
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
    {
        let ctx = ctx.clone();
        ui.on_escolher_comodo(move |indice| {
            ctx.com_estado_e_janela(|app, e: &mut Estado| {
                let escolhido = usize::try_from(indice)
                    .ok()
                    .and_then(|i| e.acervo.comodos_na_tela.get(i).copied());
                let proximo = if escolhido == e.projeto.sessao.comodo_selecionado() {
                    None
                } else {
                    escolhido
                };
                e.projeto.sessao.selecionar_comodo(proximo);
                atualizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_aplicar_no_piso(move || {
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
                    .aplicar_acervo_no_piso_selecionado(&acervo, &id)
                {
                    Ok(_) => {
                        e.acervo.mensagem = e.projeto.sessao.mensagem().to_owned();
                        e.acervo.mensagem_aviso = false;
                    }
                    Err(erro) => {
                        e.acervo.mensagem =
                            format!("Não foi possível aplicar {nome} no piso: {erro}");
                        e.acervo.mensagem_aviso = true;
                    }
                }
                atualizar(app, e);
                crate::redesenhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_aplicar_no_forro(move || {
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
                    .aplicar_acervo_no_forro_selecionado(&acervo, &id)
                {
                    Ok(_) => {
                        e.acervo.mensagem = e.projeto.sessao.mensagem().to_owned();
                        e.acervo.mensagem_aviso = false;
                    }
                    Err(erro) => {
                        e.acervo.mensagem =
                            format!("Não foi possível aplicar {nome} no forro: {erro}");
                        e.acervo.mensagem_aviso = true;
                    }
                }
                atualizar(app, e);
                crate::redesenhar(app, e);
            });
        });
    }
    for face in [FaceParede::Esquerda, FaceParede::Direita] {
        let ctx = ctx.clone();
        let acao = move || {
            ctx.com_estado_e_janela(|app, e: &mut Estado| {
                let Some(id) = e.acervo.selecionado.clone() else {
                    return;
                };
                let Some(acervo) = acervo_app::instalado() else {
                    return;
                };
                let Some(parede) = e.projeto.sessao.parede_selecionada() else {
                    return;
                };
                let nome = acervo.item(&id).map(|i| i.nome.clone()).unwrap_or_default();
                match e
                    .projeto
                    .sessao
                    .aplicar_acervo_na_parede(&acervo, parede, face, &id)
                {
                    Ok(()) => {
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
        };
        match face {
            FaceParede::Esquerda => ui.on_aplicar_parede_esquerda(acao),
            FaceParede::Direita => ui.on_aplicar_parede_direita(acao),
        }
    }
    {
        let ctx = ctx.clone();
        ui.on_aplicar_bancada(move || {
            ctx.com_estado_e_janela(|app, e: &mut Estado| {
                let Some(id) = e.acervo.selecionado.clone() else {
                    return;
                };
                let Some(acervo) = acervo_app::instalado() else {
                    return;
                };
                let Some(movel) = e.projeto.sessao.movel_selecionado_para_bancada() else {
                    return;
                };
                let nome = acervo.item(&id).map(|i| i.nome.clone()).unwrap_or_default();
                match e
                    .projeto
                    .sessao
                    .aplicar_acervo_na_bancada(&acervo, movel, &id)
                {
                    Ok(()) => {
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

    {
        let ctx = ctx.clone();
        ui.on_usar_ceu(move || {
            ctx.com_estado_e_janela(|app, e: &mut Estado| {
                let Some(id) = e.acervo.selecionado.clone() else {
                    return;
                };
                let Some(acervo) = acervo_app::instalado() else {
                    return;
                };
                let nome = acervo.item(&id).map(|i| i.nome.clone()).unwrap_or_default();
                let rotacao = e
                    .projeto
                    .sessao
                    .ceu_realista()
                    .map_or(0.0, |c| c.rotacao_graus);
                match crate::ceu_ui::gravar_escolha(
                    app,
                    e,
                    crate::ceu_ui::pedido_de(Some(id), rotacao),
                ) {
                    Ok(()) => {
                        e.acervo.mensagem =
                            format!("Céu {nome} escolhido para o Realista deste projeto.");
                        e.acervo.mensagem_aviso = false;
                    }
                    Err(motivo) => {
                        e.acervo.mensagem = format!("Não foi possível usar {nome}: {motivo}");
                        e.acervo.mensagem_aviso = true;
                    }
                }
                atualizar(app, e);
                crate::redesenhar(app, e);
            });
        });
    }

    {
        let ctx = ctx.clone();
        ui.on_inserir(move || {
            ctx.com_estado_e_janela(|app, e: &mut Estado| {
                let Some(id) = e.acervo.selecionado.clone() else {
                    return;
                };
                let Some(acervo) = acervo_app::instalado() else {
                    // Sem acervo, a tela não oferece o botão; se chegou aqui, diz o motivo.
                    let motivo = acervo_app::motivo_sem_acervo()
                        .unwrap_or_else(|| acervo_tela::SEM_ACERVO.to_owned());
                    e.acervo.mensagem = format!("Não foi possível inserir {id}: {motivo}");
                    e.acervo.mensagem_aviso = true;
                    atualizar(app, e);
                    return;
                };
                // A leitura e a interpretação do `.glb` rodam em segundo plano (ver
                // `importacao_fundo`): a interface segue respondendo e o tique aplica o objeto no
                // projeto em um único passo de desfazer ao terminar. Com sucesso, a tela do acervo
                // fecha; com erro ou recusa, segue aberta com o motivo.
                crate::importacao_fundo::comecar_do_acervo(app, e, acervo, id);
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
                    && i < e.acervo.creditos.textos.len()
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
pub(crate) fn atualizar(app: &Janela, e: &mut Estado) {
    espelhar(app, &mut e.acervo, &e.projeto.sessao);
}

/// Atualiza a tela do acervo se ela está aberta: o que se pode aplicar depende da seleção e do projeto,
/// e um desfazer ou um refazer muda os dois sem passar pela tela.
pub fn atualizar_se_aberta(app: &Janela, e: &mut Estado) {
    if e.acervo.aberta {
        atualizar(app, e);
    }
}

/// As miniaturas que chegaram da thread de trabalho: vão para o cache e para a linha da grade. Quando
/// nada mais está pendente, o temporizador se desliga.
fn drenar(ctx: &Ctx) {
    let Ok(mut e) = ctx.estado.try_borrow_mut() else {
        return;
    };
    let estado = &mut *e;
    while let Ok((id, miniatura)) = estado.acervo.chegadas.try_recv() {
        estado.acervo.em_voo.remove(&id);
        let imagem = match &miniatura {
            Some(m) => imagem_de(m),
            None => estado.acervo.cinza(),
        };
        if let (Some(i), Some(grade)) = (
            estado.acervo.ids_da_grade.iter().position(|x| *x == id),
            estado.acervo.grade.as_ref(),
        ) && let Some(mut linha) = grade.row_data(i)
        {
            linha.miniatura = imagem.clone();
            linha.tem_miniatura = true;
            grade.set_row_data(i, linha);
        }
        estado.acervo.guardar_miniatura(id, imagem);
    }
    if estado.acervo.em_voo.is_empty() {
        estado.acervo.desarmar_relogio();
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

/// O quadro cinza das imagens que não servem: uma imagem de 1 px, esticada pela miniatura.
fn imagem_cinza() -> slint::Image {
    slint::Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
        &[0x8a, 0x8a, 0x8a, 0xff],
        1,
        1,
    ))
}

/// Pede em segundo plano as miniaturas que ainda não estão no cache nem a caminho. Os pedidos entram na
/// fila da única thread de trabalho, e o temporizador é ligado enquanto houver pendentes.
fn pedir_miniaturas(e: &mut EstadoDoAcervo, acervo: &Arc<Acervos>, ids: Vec<String>) {
    let ids: Vec<String> = ids
        .into_iter()
        .filter(|id| !e.miniaturas.contains_key(id) && e.em_voo.insert(id.clone()))
        .collect();
    if ids.is_empty() {
        return;
    }
    if e.pedidos.is_none() {
        e.pedidos = Some(iniciar_trabalhador(e.envio.clone()));
    }
    if let Some(pedidos) = &e.pedidos {
        for id in ids {
            let _ = pedidos.send((Arc::clone(acervo), id));
        }
    }
    e.armar_relogio();
}

/// A única thread de trabalho das miniaturas: lê e reduz uma por vez, na ordem dos pedidos, e manda cada
/// uma para a interface. Vive enquanto a tela existir (até o programa fechar).
fn iniciar_trabalhador(
    envio: mpsc::Sender<(String, Option<Miniatura>)>,
) -> mpsc::Sender<(Arc<Acervos>, String)> {
    let (pedidos, fila) = mpsc::channel::<(Arc<Acervos>, String)>();
    std::thread::spawn(move || {
        for (acervo, id) in fila {
            let miniatura = acervo_tela::miniatura_ou_nada(&acervo, &id);
            if envio.send((id, miniatura)).is_err() {
                break;
            }
        }
    });
    pedidos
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
    ui.set_instalado(e.creditos.instalado);
    ui.set_motivo(e.creditos.motivo.as_str().into());
    ui.set_fontes(e.creditos.fontes.as_str().into());
    let linhas: Vec<LinhaCreditoUi> = e
        .creditos
        .linhas
        .iter()
        .map(|l| LinhaCreditoUi {
            nome: l.nome.as_str().into(),
            fonte: l.fonte.as_str().into(),
            autor: l.autor.as_str().into(),
            licenca: l.licenca.as_str().into(),
            url: l.url.as_str().into(),
            tem_aviso: l.aviso.is_some(),
            aviso_indice: indice_do_aviso(&e.creditos.textos, l.aviso.as_deref()),
        })
        .collect();
    ui.set_linhas(ModelRc::new(VecModel::from(linhas)));
    let titulos: Vec<SharedString> = e
        .creditos
        .textos
        .iter()
        .map(|t| SharedString::from(t.titulo.as_str()))
        .collect();
    ui.set_titulos(ModelRc::new(VecModel::from(titulos)));
    ui.set_texto_atual(e.texto_atual as i32);
    let texto = e
        .creditos
        .textos
        .get(e.texto_atual)
        .map_or("", |t| t.texto.as_str());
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
    ui.set_nota_da_troca(NOTA_DA_TROCA.into());

    let materiais = sessao.materiais_das_pecas_selecionadas();
    ui.set_pode_aplicar(!materiais.is_empty());
    ui.set_pode_aplicar_parede(sessao.parede_selecionada().is_some());
    let movel_bancada = sessao.movel_selecionado_para_bancada();
    ui.set_pode_aplicar_bancada(movel_bancada.is_some());
    let rotulo_bancada = movel_bancada
        .and_then(|id| sessao.projeto().obter(id))
        .map(|m| format!("Aplicar na bancada de {}", m.nome))
        .unwrap_or_default();
    ui.set_rotulo_bancada(rotulo_bancada.into());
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

    let acervo = acervo_app::instalado();
    let motivo = acervo_app::motivo_sem_acervo();
    let tela = acervo_tela::estado_da_tela(
        acervo.as_deref(),
        motivo.as_deref(),
        e.aba,
        &e.busca,
        e.filtro,
    );
    ui.set_instalado(tela.instalado);
    ui.set_cabecalho(acervo_tela::texto_do_cabecalho(e.aba).into());
    ui.set_titulo_sem_acervo(tela.titulo.as_str().into());
    ui.set_motivo(tela.motivo.as_str().into());
    ui.set_resumo(tela.resumo.as_str().into());
    ui.set_texto_vazio(tela.texto_vazio.as_str().into());
    // A linha de filtros (só na aba Objetos): até duas faixas, com o índice de cada filtro na lista toda.
    e.filtros_na_tela = tela.filtros.clone();
    e.filtro = tela.filtro;
    let chip = |filtro: &FiltroDeObjeto| {
        let indice = tela.filtros.iter().position(|f| f == filtro).unwrap_or(0);
        ChipDeFiltroUi {
            rotulo: filtro.rotulo().into(),
            indice: indice as i32,
            ativo: *filtro == tela.filtro,
        }
    };
    let faixas = acervo_tela::linhas_de_filtros(&tela.filtros);
    let primeira: Vec<ChipDeFiltroUi> = faixas
        .first()
        .map_or_else(Vec::new, |f| f.iter().map(chip).collect());
    let segunda: Vec<ChipDeFiltroUi> = faixas
        .get(1)
        .map_or_else(Vec::new, |f| f.iter().map(chip).collect());
    ui.set_mostra_filtros(!tela.filtros.is_empty());
    ui.set_filtros_linha_1(ModelRc::new(VecModel::from(primeira)));
    ui.set_filtros_linha_2(ModelRc::new(VecModel::from(segunda)));
    let comodos = sessao.comodos_para_revestimento();
    let comodo_selecionado_id = sessao.comodo_selecionado();
    e.comodos_na_tela = comodos.iter().map(|c| c.comodo).collect();
    ui.set_comodos(ModelRc::new(VecModel::from(
        comodos
            .iter()
            .map(|c| SharedString::from(c.nome.as_str()))
            .collect::<Vec<_>>(),
    )));
    ui.set_comodo_atual(
        comodo_selecionado_id
            .and_then(|id| comodos.iter().position(|c| c.comodo == id))
            .map_or(-1, |i| i as i32),
    );

    let Some(arc) = acervo.as_ref() else {
        ui.set_itens(ModelRc::new(VecModel::from(Vec::<ItemAcervoUi>::new())));
        ui.set_tem_detalhe(false);
        ui.set_pode_usar_ceu(false);
        ui.set_mostra_inserir(false);
        ui.set_mostra_aplicar_piso(false);
        ui.set_pode_aplicar_piso(false);
        ui.set_mostra_aplicar_forro(false);
        ui.set_pode_aplicar_forro(false);
        ui.set_dica_revestimento("".into());
        e.grade = None;
        e.ids_da_grade.clear();
        return;
    };

    let mut linhas = Vec::with_capacity(tela.itens.len());
    let mut ids = Vec::with_capacity(tela.itens.len());
    let mut a_pedir = Vec::new();
    for (i, item) in tela.itens.iter().enumerate() {
        let miniatura = e.miniatura_em_cache(&item.id);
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
    pedir_miniaturas(e, arc, a_pedir);

    let escolhido = e.selecionado.as_deref().and_then(|id| arc.item(id));
    // "Usar este céu" só na aba dos céus, com um céu escolhido (o Realista do projeto é o que muda).
    ui.set_pode_usar_ceu(
        e.aba == Aba::Ceus && escolhido.is_some_and(|i| i.categoria == Categoria::Ceu),
    );
    // "Aplicar às peças" só faz sentido para as abas de material com um material escolhido.
    ui.set_mostra_aplicar(
        matches!(e.aba, Aba::Categoria(_)) && escolhido.is_some_and(|i| i.categoria.e_material()),
    );
    // "Inserir no projeto" só na aba dos objetos, com um objeto escolhido.
    ui.set_mostra_inserir(acervo_tela::pode_inserir_no_projeto(
        e.aba,
        escolhido.map(|i| i.categoria),
    ));
    let comodo_selecionado =
        comodo_selecionado_id.and_then(|id| comodos.iter().find(|c| c.comodo == id));
    let revestimento = acervo_tela::estado_revestimento(
        e.aba,
        escolhido.map(|i| i.categoria),
        comodo_selecionado,
        comodos.len(),
    );
    ui.set_mostra_aplicar_piso(revestimento.mostra_piso);
    ui.set_pode_aplicar_piso(revestimento.pode_aplicar_piso);
    ui.set_mostra_aplicar_forro(revestimento.mostra_forro);
    ui.set_pode_aplicar_forro(revestimento.pode_aplicar_forro);
    ui.set_dica_revestimento(revestimento.dica.as_str().into());
    match escolhido {
        Some(item) => {
            ui.set_tem_detalhe(true);
            ui.set_detalhe(detalhe_de(item));
        }
        None => ui.set_tem_detalhe(false),
    }
}

/// O que o painel do item escolhido mostra.
fn detalhe_de(item: &Item) -> DetalheAcervoUi {
    let e_objeto = item.categoria == Categoria::Objeto;
    DetalheAcervoUi {
        nome: item.nome.as_str().into(),
        fonte: item.fonte.as_str().into(),
        url: item.url.as_str().into(),
        autor: item.autor.as_str().into(),
        licenca: item.licenca.as_str().into(),
        tamanho: acervo_tela::tamanho_do_item(item)
            .unwrap_or_else(|| "sem tamanho físico".to_owned())
            .into(),
        e_objeto,
        medidas: acervo_tela::medidas_do_objeto(item)
            .unwrap_or_else(|| "não informadas".to_owned())
            .into(),
        apoio: acervo_tela::apoio_do_item(item).into(),
    }
}
