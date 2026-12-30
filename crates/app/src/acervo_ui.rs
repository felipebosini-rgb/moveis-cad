//! A tela do acervo e os créditos (PR 3): a ligação com o Slint. A decisão (abas, busca, ordem,
//! créditos, textos, miniaturas) mora em `acervo_tela`; aqui se guarda o que é da tela (a aba, a
//! busca, o item escolhido, o cache das miniaturas) e se leva tudo para a janela.
//!
//! As miniaturas são lidas numa única thread de trabalho (decodificar uma foto de 2K não pode travar a
//! interface, e uma thread por troca de aba acumularia decodificações). A thread manda cada miniatura por
//! um canal, e um temporizador da janela as põe no cache e na grade, na thread da interface: o
//! `slint::Image` só existe nela. O temporizador só roda enquanto há miniatura pendente.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use acervo::{Acervos, Categoria, Item};
use editor::{Ferramenta, ModoSelecao, Sessao};
use modelo::FaceParede;
use slint::{
    ComponentHandle, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, Timer, TimerMode,
    VecModel,
};
use vista3d::wgpu;

use crate::acervo_app;
use crate::acervo_tela::{
    self, Aba, EstadoDosCreditos, FiltroDeObjeto, LinhaCcBy, Miniatura, NOTA_DA_TROCA,
    TextoDeLicenca,
};
use crate::arquivo_ui::Ctx;
use crate::biblioteca_tela::{self, Linha, Origem};
use crate::biblioteca_ui;
use crate::miniatura_objeto;
use crate::{
    AcervoUi, ChipDeFiltroUi, CreditosUi, DetalheAcervoUi, Estado, ItemAcervoUi, Janela,
    LinhaCcByUi, LinhaCreditoUi,
};

/// Quantas miniaturas cabem numa linha da grade (a largura da grade na tela).
const COLUNAS: usize = 4;

/// De quanto em quanto tempo a interface recebe as miniaturas que chegaram (só enquanto há pendentes).
const INTERVALO: Duration = Duration::from_millis(40);

/// Quantas miniaturas ficam no cache da tela; passando disso sai a menos usada recentemente.
const LIMITE_DO_CACHE: usize = 300;

/// Passo de uma linha da grade na tela, em px lógicos: o cartão (176 px) e o espaço entre as linhas (10 px).
/// Tem de bater com `acervo.slint` (a grade e o `CartaoAcervo`).
const PASSO_DA_LINHA_PX: f32 = 186.0;
/// Recuo do topo da grade dentro da área de rolagem (o `x`/`y` da grade em `acervo.slint`).
const RECUO_DA_GRADE_PX: f32 = 8.0;
/// A janela da grade antes de a tela dizer a sua: (deslocamento, altura), em px. Uns três cartões.
const JANELA_INICIAL_PX: (f32, f32) = (0.0, 480.0);
/// Linhas a mais, acima e abaixo da janela visível, que também são desenhadas (o rolar não espera).
const LINHAS_DE_FOLGA: usize = 1;

/// Os ids que a thread de trabalho pode desenhar agora, e a geração da tela a que valem. A tela troca o
/// conjunto a cada rolagem, busca ou aba; a thread só desenha o que ainda está nele.
#[derive(Default)]
struct Desejo {
    geracao: u64,
    ids: HashSet<String>,
}

impl Desejo {
    fn quer(&self, geracao: u64, id: &str) -> bool {
        self.geracao == geracao && self.ids.contains(id)
    }
}

/// De onde vem o objeto de um pedido de miniatura: o acervo, ou a pasta de um item da biblioteca da empresa.
enum Fonte {
    Acervo(Arc<Acervos>),
    Empresa(PathBuf),
}

/// Um pedido de miniatura para a thread de trabalho. A `geracao` é a da tela na hora do pedido.
struct Pedido {
    geracao: u64,
    fonte: Fonte,
    id: String,
    gpu: Option<(wgpu::Device, wgpu::Queue)>,
}

/// O que a thread de trabalho devolve para um pedido.
#[derive(Debug, PartialEq)]
enum Resultado {
    /// A miniatura pronta (do arquivo, do cache ou desenhada agora).
    Desenhada(Miniatura),
    /// Não saiu: o quadro cinza. Não se tenta de novo enquanto a tela estiver com o item no cache.
    Cinza,
    /// O item saiu da janela antes de a thread chegar a ele: não foi desenhado.
    Pulada,
}

/// Uma chegada da thread de trabalho (a geração do pedido, o id e o resultado).
struct Chegada {
    geracao: u64,
    id: String,
    resultado: Resultado,
}

/// O que a tela do acervo e os créditos guardam. Quem lê e escreve é a janela (na thread da
/// interface); as miniaturas chegam pelo canal, lidas na thread de trabalho.
pub struct EstadoDoAcervo {
    pub aberta: bool,
    aba: Aba,
    busca: String,
    /// O filtro de subcategoria da aba Objetos (volta a "Todos" ao trocar de aba ou abrir a tela).
    filtro: FiltroDeObjeto,
    /// De onde vêm os objetos da aba Objetos: Todos, o acervo ou a biblioteca da empresa (volta a "Todos").
    origem: Origem,
    /// A pasta de cada item da empresa na grade (id da grade -> pasta), para pedir a miniatura dele.
    pastas_da_empresa: HashMap<String, PathBuf>,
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
    /// A geração da tela: sobe a cada abrir, fechar, troca de aba e busca. Pedido e chegada de outra
    /// geração não valem mais.
    geracao: u64,
    /// A janela da grade (deslocamento e altura, em px), como a tela a informou. `None`: a inicial.
    janela: Option<(f32, f32)>,
    /// O que a thread pode desenhar agora (compartilhado com ela).
    desejo: Arc<Mutex<Desejo>>,
    /// A superfície de desenho do Slint já foi montada (o dispositivo da GPU, se há, já é conhecido). Antes
    /// disso a tela não pede miniatura: um pedido sem GPU viraria quadro cinza para sempre.
    superficie_pronta: bool,
    envio: mpsc::Sender<Chegada>,
    chegadas: mpsc::Receiver<Chegada>,
    /// Os pedidos para a thread de trabalho (criada no primeiro pedido; uma só).
    pedidos: Option<mpsc::Sender<Pedido>>,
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
            origem: Origem::Todos,
            pastas_da_empresa: HashMap::new(),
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
            geracao: 0,
            janela: None,
            desejo: Arc::new(Mutex::new(Desejo::default())),
            superficie_pronta: false,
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
        self.cancelar_pedidos();
        self.aberta = true;
        // A grade da tela nova começa no topo; a janela da tela anterior (rolada) não vale. A grade avisa a
        // rolagem ao ser criada (`init` em `acervo.slint`), e até lá o topo é a janela inicial.
        self.janela = None;
        self.busca.clear();
        self.filtro = FiltroDeObjeto::Todos;
        self.origem = Origem::Todos;
        self.selecionado = None;
        self.mensagem.clear();
        self.mensagem_aviso = false;
    }

    /// O id da grade do item escolhido, se há um.
    pub(crate) fn selecionado(&self) -> Option<&str> {
        self.selecionado.as_deref()
    }

    /// Tira a escolha (o item saiu da biblioteca, por exemplo).
    pub(crate) fn limpar_escolha(&mut self) {
        self.selecionado = None;
    }

    /// Fecha a tela e os créditos, e solta as miniaturas (o acervo pode mudar até a próxima abertura).
    pub(crate) fn fechar(&mut self) {
        self.cancelar_pedidos();
        self.aberta = false;
        self.creditos_aberta = false;
        self.miniaturas.clear();
    }

    /// Descarta os pedidos pendentes: a tela mudou de aba, de busca ou fechou. A thread de trabalho ainda
    /// pode terminar o que já desenha, mas o resultado (ou o pedido que ainda não começou) não vale mais.
    fn cancelar_pedidos(&mut self) {
        self.geracao = self.geracao.wrapping_add(1);
        self.em_voo.clear();
        self.desarmar_relogio();
        let mut desejo = self.desejo.lock().unwrap_or_else(|erro| erro.into_inner());
        desejo.geracao = self.geracao;
        desejo.ids.clear();
    }

    /// As chegadas da thread que valem para a tela agora: as de outra geração saem; as puladas só tiram o
    /// item da lista de pedidos em voo (sem quadro). Devolve as miniaturas a mostrar e se alguma foi pulada.
    fn recolher_chegadas(&mut self) -> (Vec<(String, Resultado)>, bool) {
        let mut validas = Vec::new();
        let mut houve_pulada = false;
        while let Ok(chegada) = self.chegadas.try_recv() {
            if chegada.geracao != self.geracao {
                continue;
            }
            self.em_voo.remove(&chegada.id);
            if chegada.resultado == Resultado::Pulada {
                houve_pulada = true;
            } else {
                validas.push((chegada.id, chegada.resultado));
            }
        }
        (validas, houve_pulada)
    }

    /// Mostra um aviso na barra inferior da tela do acervo (por exemplo, quando uma inserção em
    /// segundo plano falha ou é recusada).
    pub(crate) fn mostrar_aviso(&mut self, mensagem: String) {
        self.mensagem = mensagem;
        self.mensagem_aviso = true;
    }

    /// Abre os créditos: lê a lista e os textos do acervo instalado (uma vez, ao abrir) e leva os itens CC
    /// BY 4.0 do projeto aberto (`cc_by_projeto`), que aparecem mesmo sem o acervo instalado.
    fn abrir_creditos(&mut self, cc_by_projeto: Vec<LinhaCcBy>) {
        self.creditos_aberta = true;
        self.texto_atual = 0;
        let acervo = acervo_app::instalado();
        let motivo = acervo_app::motivo_sem_acervo();
        self.creditos =
            acervo_tela::estado_dos_creditos(acervo.as_deref(), motivo.as_deref(), cc_by_projeto);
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

/// A aba com que a tela abre. Com o Pintar, céus e objetos não são material, então a tela abre em Madeira.
fn aba_para_abrir(aba: Aba, pintando: bool) -> Aba {
    match aba {
        Aba::Ceus | Aba::Objetos if pintando => Aba::Categoria(Categoria::Madeira),
        outra => outra,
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
                // Com o Pintar, céus e objetos não são material: a tela abre em Madeira.
                let pintando = e.projeto.sessao.ferramenta() == Ferramenta::Pintar;
                e.acervo.aba = aba_para_abrir(e.acervo.aba, pintando);
                e.acervo.abrir();
                // A biblioteca da empresa é relida ao abrir: outra pessoa pode ter guardado algo na rede.
                biblioteca_ui::recarregar(e);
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
                // A tela tomou o foco ao abrir e some com ele: sem isso, Ctrl+Z e as letras não chegam à vista.
                app.invoke_focar_vista();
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
                    e.acervo.cancelar_pedidos();
                    e.acervo.aba = aba;
                    e.acervo.selecionado = None;
                    // Trocar de aba volta o filtro de subcategoria e a origem para "Todos".
                    e.acervo.filtro = FiltroDeObjeto::Todos;
                    e.acervo.origem = Origem::Todos;
                }
                atualizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_escolher_origem(move |indice| {
            ctx.com_estado_e_janela(|app, e| {
                if let Some(origem) = usize::try_from(indice).ok().and_then(Origem::do_indice)
                    && e.acervo.origem != origem
                {
                    e.acervo.cancelar_pedidos();
                    e.acervo.origem = origem;
                    e.acervo.selecionado = None;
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
                let nova = texto.to_string();
                if nova != e.acervo.busca {
                    e.acervo.cancelar_pedidos();
                }
                e.acervo.busca = nova;
                // Busca que esconde o item escolhido limpa a escolha, como o filtro faz.
                let acervo = acervo_app::instalado();
                let linhas = biblioteca_tela::linhas_da_grade(
                    acervo.as_deref(),
                    e.biblioteca.itens(),
                    e.acervo.aba,
                    e.acervo.origem,
                    &e.acervo.busca,
                    e.acervo.filtro,
                );
                let nova =
                    biblioteca_tela::escolha_que_sobra(&linhas, e.acervo.selecionado.as_deref());
                e.acervo.selecionado = nova;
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
        ui.on_por_no_balde(move || {
            ctx.com_estado_e_janela(|app, e: &mut Estado| {
                let Some(id) = e.acervo.selecionado.clone() else {
                    return;
                };
                let Some(acervo) = acervo_app::instalado() else {
                    return;
                };
                let nome = acervo.item(&id).map(|i| i.nome.clone()).unwrap_or_default();
                match e.projeto.sessao.por_acervo_no_balde(&acervo, &id) {
                    // O material já está no balde: a tela fecha e a pessoa volta direto à peça.
                    Ok(_) => e.acervo.fechar(),
                    Err(erro) => {
                        e.acervo.mensagem = format!("Não foi possível pôr {nome} no balde: {erro}");
                        e.acervo.mensagem_aviso = true;
                    }
                }
                atualizar(app, e);
                crate::redesenhar(app, e);
                // Só devolve o foco à vista se a tela fechou: no erro ela continua aberta e precisa do teclado.
                if !e.acervo.aberta {
                    app.invoke_focar_vista();
                }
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
                // Um item da biblioteca da empresa entra pela mesma leitura e exame, em segundo plano (ver
                // `biblioteca_ui::inserir_da_empresa`); o do acervo, como sempre.
                if biblioteca_tela::id_da_biblioteca(&id).is_some() {
                    biblioteca_ui::inserir_da_empresa(app, e, &id);
                    return;
                }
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

    {
        let ctx = ctx.clone();
        ui.on_editar_biblioteca(move || {
            ctx.com_estado_e_janela(biblioteca_ui::abrir_editar);
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_excluir_biblioteca(move || {
            ctx.com_estado_e_janela(biblioteca_ui::abrir_excluir);
        });
    }
    {
        // A grade informa a parte visível (deslocamento e altura, em px): só essas miniaturas e as vizinhas
        // são pedidas e desenhadas. Sem acervo, a grade ainda mostra a biblioteca da empresa.
        let ctx = ctx.clone();
        ui.on_rolou(move |deslocamento: f32, altura: f32| {
            ctx.com_estado_e_janela(|_app, e| {
                if !e.acervo.aberta {
                    return;
                }
                e.acervo.janela = Some((deslocamento, altura));
                let acervo = acervo_app::instalado();
                let gpu = e.imagem.gpu.clone();
                pedir_miniaturas(&mut e.acervo, acervo.as_ref(), gpu);
            });
        });
    }

    let creditos = app.global::<CreditosUi>();
    {
        let ctx = ctx.clone();
        creditos.on_abrir(move || {
            ctx.com_estado_e_janela(|app, e| {
                let do_projeto = acervo_tela::creditos_do_projeto(e.projeto.sessao.projeto());
                e.acervo.abrir_creditos(do_projeto);
                espelhar_creditos(app, &e.acervo);
            });
        });
    }
    {
        let ctx = ctx.clone();
        creditos.on_abrir_link(move |url| {
            ctx.com_estado_e_janela(|app, e| {
                e.acervo.creditos.aviso = abrir_link(url.as_str()).err().unwrap_or_default();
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
            let do_projeto = acervo_tela::creditos_do_projeto(e.projeto.sessao.projeto());
            e.acervo.abrir_creditos(do_projeto);
        }
        atualizar(app, e);
        espelhar_creditos(app, &e.acervo);
    });
}

/// Leva o estado da tela do acervo (e a seleção da sessão) para a janela.
pub(crate) fn atualizar(app: &Janela, e: &mut Estado) {
    espelhar(
        app,
        &mut e.acervo,
        &e.projeto.sessao,
        e.imagem.gpu.clone(),
        &e.biblioteca,
    );
}

/// A superfície de desenho do Slint está montada: a tela do acervo, se está aberta, pede as miniaturas agora
/// (as que chegaram antes, com a tela aberta pelo teste, ficaram esperando).
pub fn marcar_superficie_pronta(app: &Janela, e: &mut Estado) {
    e.acervo.superficie_pronta = true;
    atualizar_se_aberta(app, e);
}

/// Atualiza a tela do acervo se ela está aberta: o que se pode aplicar depende da seleção e do projeto,
/// e um desfazer ou um refazer muda os dois sem passar pela tela.
pub fn atualizar_se_aberta(app: &Janela, e: &mut Estado) {
    if e.acervo.aberta {
        atualizar(app, e);
    }
}

/// As miniaturas que chegaram da thread de trabalho e valem para a tela: vão para o cache e para a linha da
/// grade. Quando nada mais está pendente, o temporizador se desliga.
fn drenar(ctx: &Ctx) {
    let Ok(mut e) = ctx.estado.try_borrow_mut() else {
        return;
    };
    let estado = &mut *e;
    let gpu = estado.imagem.gpu.clone();
    let acervo = acervo_app::instalado();
    for (id, resultado) in recolher_e_repedir(&mut estado.acervo, acervo.as_ref(), gpu) {
        let imagem = match resultado {
            Resultado::Desenhada(m) => imagem_de(&m),
            Resultado::Cinza | Resultado::Pulada => estado.acervo.cinza(),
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

/// As chegadas que valem para a tela (ver `recolher_chegadas`). Se alguma veio "pulada", o item saiu da janela
/// enquanto a thread o pulava e pode ter voltado antes da leitura: a janela é pedida de novo, para o item não
/// ficar sem pedido até a próxima rolagem.
fn recolher_e_repedir(
    e: &mut EstadoDoAcervo,
    acervo: Option<&Arc<Acervos>>,
    gpu: Option<(wgpu::Device, wgpu::Queue)>,
) -> Vec<(String, Resultado)> {
    let (validas, houve_pulada) = e.recolher_chegadas();
    if houve_pulada {
        pedir_miniaturas(e, acervo, gpu);
    }
    validas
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

/// As linhas da grade (a partir de 0) que a janela mostra, com uma linha de folga para cada lado, dados o
/// deslocamento e a altura visível em px. `None` se a grade não tem linha. Número que não é finito (ou uma
/// altura negativa) usa a janela inicial.
fn linhas_na_janela(deslocamento: f32, altura: f32, total_linhas: usize) -> Option<(usize, usize)> {
    if total_linhas == 0 {
        return None;
    }
    let (deslocamento, altura) = if deslocamento.is_finite() && altura.is_finite() && altura >= 0.0
    {
        (deslocamento.max(0.0), altura)
    } else {
        JANELA_INICIAL_PX
    };
    let topo = ((deslocamento - RECUO_DA_GRADE_PX) / PASSO_DA_LINHA_PX)
        .floor()
        .max(0.0) as usize;
    let fundo = ((deslocamento + altura - RECUO_DA_GRADE_PX) / PASSO_DA_LINHA_PX)
        .ceil()
        .max(0.0) as usize;
    let ultima = (total_linhas - 1).min(fundo.saturating_add(LINHAS_DE_FOLGA));
    let primeira = topo.saturating_sub(LINHAS_DE_FOLGA).min(ultima);
    Some((primeira, ultima))
}

/// Pede em segundo plano as miniaturas da parte visível da grade (com folga) que ainda não estão no cache nem
/// a caminho. O conjunto que a thread pode desenhar passa a ser esse; o que sai dele é pulado quando chega a
/// vez. O temporizador é ligado enquanto houver pendentes.
fn pedir_miniaturas(
    e: &mut EstadoDoAcervo,
    acervo: Option<&Arc<Acervos>>,
    gpu: Option<(wgpu::Device, wgpu::Queue)>,
) {
    if !e.superficie_pronta {
        return;
    }
    let total_linhas = e.ids_da_grade.len().div_ceil(COLUNAS);
    let (deslocamento, altura) = e.janela.unwrap_or(JANELA_INICIAL_PX);
    let visiveis: Vec<String> = match linhas_na_janela(deslocamento, altura, total_linhas) {
        Some((primeira, ultima)) => e
            .ids_da_grade
            .iter()
            .enumerate()
            .filter(|(i, _)| (primeira..=ultima).contains(&(i / COLUNAS)))
            .map(|(_, id)| id.clone())
            .collect(),
        None => Vec::new(),
    };
    {
        let mut desejo = e.desejo.lock().unwrap_or_else(|erro| erro.into_inner());
        desejo.geracao = e.geracao;
        desejo.ids = visiveis.iter().cloned().collect();
    }
    let a_pedir: Vec<String> = visiveis
        .into_iter()
        .filter(|id| !e.miniaturas.contains_key(id) && e.em_voo.insert(id.clone()))
        .collect();
    if a_pedir.is_empty() {
        return;
    }
    if e.pedidos.is_none() {
        e.pedidos = Some(iniciar_trabalhador(e.envio.clone(), Arc::clone(&e.desejo)));
    }
    let geracao = e.geracao;
    let mut sem_fonte = Vec::new();
    if let Some(pedidos) = &e.pedidos {
        for id in a_pedir {
            let fonte = if biblioteca_tela::id_da_biblioteca(&id).is_some() {
                e.pastas_da_empresa
                    .get(&id)
                    .map(|pasta| Fonte::Empresa(pasta.clone()))
            } else {
                acervo.map(|a| Fonte::Acervo(Arc::clone(a)))
            };
            match fonte {
                Some(fonte) => {
                    let _ = pedidos.send(Pedido {
                        geracao,
                        fonte,
                        id,
                        gpu: gpu.clone(),
                    });
                }
                // Sem de onde ler (item que saiu, ou acervo que não está): não fica "a caminho" para sempre.
                None => sem_fonte.push(id),
            }
        }
    }
    for id in sem_fonte {
        e.em_voo.remove(&id);
    }
    e.armar_relogio();
}

/// A única thread de trabalho das miniaturas: uma por vez, na ordem dos pedidos. Antes de desenhar, confere se
/// o item ainda é da geração da tela e está na janela; se não, devolve "pulada" e não gasta a GPU. Um erro ou
/// pânico no desenho vira quadro cinza, e a thread segue. Vive enquanto a tela existir (até o programa fechar).
fn iniciar_trabalhador(
    envio: mpsc::Sender<Chegada>,
    desejo: Arc<Mutex<Desejo>>,
) -> mpsc::Sender<Pedido> {
    let (pedidos, fila) = mpsc::channel::<Pedido>();
    let pasta = miniatura_objeto::pasta_padrao_do_cache();
    // Só em compilações de teste: `AXIORDOS_TESTE_MINIATURAS=1` mostra no terminal o tempo de cada miniatura.
    let medir = cfg!(debug_assertions) && std::env::var_os("AXIORDOS_TESTE_MINIATURAS").is_some();
    std::thread::spawn(move || {
        // O desenhador de miniaturas (o renderizador da GPU) é um só para a thread: criar um por objeto repetia a
        // preparação. Nasce no primeiro objeto com GPU.
        let mut desenhador = None;
        for pedido in fila {
            let quer = desejo
                .lock()
                .unwrap_or_else(|erro| erro.into_inner())
                .quer(pedido.geracao, &pedido.id);
            let resultado = if quer {
                let inicio = Instant::now();
                let desenhou = std::cell::Cell::new(false);
                let gpu = pedido.gpu.as_ref();
                let miniatura = match &pedido.fonte {
                    Fonte::Acervo(acervo) => miniatura_objeto::miniatura_do_item(
                        acervo,
                        &pedido.id,
                        pasta.as_deref(),
                        |cena| {
                            desenhou.set(true);
                            miniatura_objeto::desenhar_com_gpu(&mut desenhador, gpu, cena)
                        },
                    ),
                    // O `miniatura.jpg` do item da empresa: lido e reduzido aqui, fora da interface.
                    Fonte::Empresa(pasta_do_item) => {
                        biblioteca_tela::miniatura_da_pasta(pasta_do_item)
                    }
                };
                if medir {
                    let origem = if desenhou.get() {
                        "desenhada"
                    } else {
                        "lida (arquivo ou cache)"
                    };
                    eprintln!(
                        "miniatura {} {origem} em {} ms",
                        pedido.id,
                        inicio.elapsed().as_millis()
                    );
                }
                match miniatura {
                    Some(m) => Resultado::Desenhada(m),
                    None => Resultado::Cinza,
                }
            } else {
                Resultado::Pulada
            };
            let chegada = Chegada {
                geracao: pedido.geracao,
                id: pedido.id,
                resultado,
            };
            if envio.send(chegada).is_err() {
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
    ui.set_cc_by_acervo(linhas_cc_by(&e.creditos.cc_by_acervo));
    ui.set_cc_by_projeto(linhas_cc_by(&e.creditos.cc_by_projeto));
    ui.set_texto_copia(acervo_tela::texto_para_copiar(&e.creditos).into());
    ui.set_aviso(e.creditos.aviso.as_str().into());
}

/// As linhas CC BY no formato da tela (o modelo de linhas do Slint).
fn linhas_cc_by(linhas: &[LinhaCcBy]) -> ModelRc<LinhaCcByUi> {
    let itens: Vec<LinhaCcByUi> = linhas
        .iter()
        .map(|l| LinhaCcByUi {
            texto: l.texto.as_str().into(),
            link: l.link.as_str().into(),
            link_clicavel: l.link_clicavel,
            aviso: l.aviso.as_str().into(),
        })
        .collect();
    ModelRc::new(VecModel::from(itens))
}

/// Abre um link no navegador padrão, **só se for https** (a tela já não o deixa clicar em outro). Sem
/// shell: o link vai como argumento do programa do sistema. `Err` diz por que não abriu.
fn abrir_link(url: &str) -> Result<(), String> {
    if !acervo_tela::link_https_ok(url) {
        return Err("Este link não é https: não foi aberto.".to_owned());
    }
    let programa = match editor::prancha::saida::SistemaDeAbrir::atual() {
        editor::prancha::saida::SistemaDeAbrir::Windows => "explorer.exe",
        editor::prancha::saida::SistemaDeAbrir::MacOs => "open",
        editor::prancha::saida::SistemaDeAbrir::Linux => "xdg-open",
    };
    let filho = std::process::Command::new(programa)
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("Não deu para abrir o link no navegador: {e}."))?;
    // O programa do sistema termina logo: uma thread o espera, para não virar processo zumbi.
    let _ = std::thread::Builder::new()
        .name("recolhe-link-de-credito".to_owned())
        .spawn(move || {
            let mut filho = filho;
            let _ = filho.wait();
        });
    Ok(())
}

/// O que a tela do acervo mostra agora: as abas, a grade da aba (com a busca), o item escolhido, o
/// que aplicar às peças selecionadas e o resultado.
fn espelhar(
    app: &Janela,
    e: &mut EstadoDoAcervo,
    sessao: &Sessao,
    gpu: Option<(wgpu::Device, wgpu::Queue)>,
    biblioteca: &biblioteca_ui::EstadoDaBiblioteca,
) {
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

    // A origem (Todos, Acervo, Minha empresa) e a linha de filtros valem só na aba Objetos. Os filtros são os das
    // origens mostradas (o acervo e a empresa), e o filtro escolhido volta a "Todos" se a origem não o tem.
    let objetos = e.aba == Aba::Objetos;
    let empresa = biblioteca.itens();
    let filtros = if objetos {
        biblioteca_tela::filtros_de_objetos(acervo.as_deref(), empresa, e.origem)
    } else {
        Vec::new()
    };
    let filtro = if objetos && filtros.contains(&e.filtro) {
        e.filtro
    } else {
        FiltroDeObjeto::Todos
    };
    e.filtro = filtro;
    e.filtros_na_tela = filtros.clone();
    let chip = |f: &FiltroDeObjeto| {
        let indice = filtros.iter().position(|x| x == f).unwrap_or(0);
        ChipDeFiltroUi {
            rotulo: f.rotulo().into(),
            indice: indice as i32,
            ativo: *f == filtro,
        }
    };
    let faixas = acervo_tela::linhas_de_filtros(&filtros);
    let primeira: Vec<ChipDeFiltroUi> = faixas
        .first()
        .map_or_else(Vec::new, |f| f.iter().map(chip).collect());
    let segunda: Vec<ChipDeFiltroUi> = faixas
        .get(1)
        .map_or_else(Vec::new, |f| f.iter().map(chip).collect());
    ui.set_mostra_filtros(!filtros.is_empty());
    ui.set_filtros_linha_1(ModelRc::new(VecModel::from(primeira)));
    ui.set_filtros_linha_2(ModelRc::new(VecModel::from(segunda)));
    ui.set_texto_vazio(acervo_tela::texto_de_vazio(e.aba, &e.busca, filtro).into());
    ui.set_mostra_origem(objetos);
    ui.set_origens(ModelRc::new(VecModel::from(
        Origem::TODAS
            .iter()
            .map(|o| ChipDeFiltroUi {
                rotulo: o.rotulo().into(),
                indice: o.indice() as i32,
                ativo: *o == e.origem,
            })
            .collect::<Vec<_>>(),
    )));
    // Sem o acervo, as abas e a grade seguem na tela se a biblioteca da empresa tem item; o aviso diz que só
    // aparecem esses itens, e por quê falta o acervo (o motivo, se um pacote estragou).
    let mostra_grade = biblioteca_tela::mostra_grade(tela.instalado, empresa);
    ui.set_mostra_grade(mostra_grade);
    // A biblioteca diz o que não abre (pasta escolhida) e quantos itens não puderam ser lidos: na aba Objetos, ou
    // quando a grade está escondida (sem o aviso a pessoa não veria por que nada aparece, N7). O texto sai de
    // `texto_dos_avisos_do_acervo`, que tem o teste desse gate.
    ui.set_aviso_biblioteca(
        biblioteca_tela::texto_dos_avisos_do_acervo(
            tela.instalado,
            &tela.motivo,
            empresa,
            objetos,
            &biblioteca.aviso(),
            biblioteca.problemas(),
        )
        .into(),
    );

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

    // A grade: os objetos do acervo e os da empresa (só na aba Objetos, com a origem), pela busca e o filtro.
    let linhas = biblioteca_tela::linhas_da_grade(
        acervo.as_deref(),
        empresa,
        e.aba,
        e.origem,
        &e.busca,
        filtro,
    );
    // Uma escolha que a grade já não mostra (busca, origem ou filtro) sai, como o filtro faz.
    let escolha = biblioteca_tela::escolha_que_sobra(&linhas, e.selecionado.as_deref());
    e.selecionado = escolha;

    let mut linhas_da_janela = Vec::with_capacity(linhas.len());
    let mut ids = Vec::with_capacity(linhas.len());
    e.pastas_da_empresa.clear();
    for (i, linha) in linhas.iter().enumerate() {
        let id = linha.id();
        let (nome, detalhe) = match linha {
            Linha::Acervo(item) => (item.nome.clone(), acervo_tela::detalhe_do_item(item)),
            Linha::Empresa(lido) => {
                e.pastas_da_empresa.insert(id.clone(), lido.pasta.clone());
                (
                    lido.item.nome.clone(),
                    biblioteca_tela::detalhe_da_empresa(&lido.item),
                )
            }
        };
        let miniatura = e.miniatura_em_cache(&id);
        linhas_da_janela.push(ItemAcervoUi {
            id: id.as_str().into(),
            nome: nome.as_str().into(),
            detalhe: detalhe.into(),
            tem_miniatura: miniatura.is_some(),
            miniatura: miniatura.unwrap_or_default(),
            linha: (i / COLUNAS) as i32,
            coluna: (i % COLUNAS) as i32,
            selecionado: e.selecionado.as_deref() == Some(id.as_str()),
        });
        ids.push(id);
    }
    let grade = Rc::new(VecModel::from(linhas_da_janela));
    ui.set_itens(ModelRc::new(grade.clone()));
    e.grade = Some(grade);
    e.ids_da_grade = ids;
    pedir_miniaturas(e, acervo.as_ref(), gpu);

    let escolhido = e
        .selecionado
        .as_deref()
        .and_then(|id| acervo.as_deref().and_then(|a| a.item(id)));
    let escolhido_da_empresa = e
        .selecionado
        .as_deref()
        .and_then(biblioteca_tela::id_da_biblioteca)
        .and_then(|id| biblioteca.item(id));
    // "Usar este céu" só na aba dos céus, com um céu escolhido (o Realista do projeto é o que muda).
    ui.set_pode_usar_ceu(
        e.aba == Aba::Ceus && escolhido.is_some_and(|i| i.categoria == Categoria::Ceu),
    );
    // "Aplicar às peças" só faz sentido para as abas de material com um material escolhido.
    ui.set_mostra_aplicar(
        matches!(e.aba, Aba::Categoria(_)) && escolhido.is_some_and(|i| i.categoria.e_material()),
    );
    // "Pôr no balde do Pintar" só com o Pintar ligado: o balde é do Pintar.
    ui.set_mostra_balde(sessao.ferramenta() == Ferramenta::Pintar);
    // "Inserir no projeto" na aba dos objetos, com um objeto (do acervo ou da empresa) escolhido.
    ui.set_mostra_inserir(
        acervo_tela::pode_inserir_no_projeto(e.aba, escolhido.map(|i| i.categoria))
            || escolhido_da_empresa.is_some(),
    );
    // "Editar…" e "Excluir…" só para um item da biblioteca da empresa escolhido.
    ui.set_mostra_biblioteca(escolhido_da_empresa.is_some());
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
    match (escolhido, escolhido_da_empresa) {
        (Some(item), _) => {
            ui.set_tem_detalhe(true);
            ui.set_detalhe(detalhe_de(item));
        }
        (None, Some(lido)) => {
            ui.set_tem_detalhe(true);
            ui.set_detalhe(detalhe_da_empresa(&lido.item));
        }
        (None, None) => ui.set_tem_detalhe(false),
    }
}

/// Os textos do crédito que o painel de um item da empresa mostra (só para leitura).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextosDoCredito {
    /// A fonte do crédito, ou a do item sem crédito (E1: o painel mostra a fonte que vale para o crédito).
    pub fonte: String,
    pub autor: String,
    pub licenca: String,
    pub url: String,
    pub titulo: String,
    pub alterado: String,
    pub aviso: String,
}

/// Os textos do crédito de um item da empresa. Com crédito, valem os dele; campo vazio do crédito não apaga o que
/// a pessoa digitou no item: o autor vira "Não informado" e a licença volta a ser a do item (M1 da junção).
pub fn textos_do_credito(item: &editor::biblioteca::ItemDaBiblioteca) -> TextosDoCredito {
    let (fonte_do_item, licenca_do_item) = biblioteca_tela::fonte_e_licenca(item);
    let nao_vazio = |texto: &str| {
        Some(texto.trim())
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
    };
    match editor::biblioteca_empresa::credito_do_item(item) {
        None => TextosDoCredito {
            fonte: fonte_do_item,
            autor: "Não informado".to_owned(),
            licenca: licenca_do_item,
            url: String::new(),
            titulo: String::new(),
            alterado: String::new(),
            aviso: String::new(),
        },
        Some(credito) => TextosDoCredito {
            fonte: nao_vazio(&credito.fonte).unwrap_or(fonte_do_item),
            autor: nao_vazio(&credito.autor).unwrap_or_else(|| "Não informado".to_owned()),
            licenca: nao_vazio(&credito.licenca).unwrap_or(licenca_do_item),
            url: credito.url,
            titulo: credito.titulo,
            alterado: credito.alterado,
            aviso: credito.aviso.unwrap_or_default(),
        },
    }
}

/// O que o painel de um item da biblioteca da empresa mostra: a fonte e o crédito inteiro (título, link, o que foi
/// alterado e o aviso), só para leitura.
fn detalhe_da_empresa(item: &editor::biblioteca::ItemDaBiblioteca) -> DetalheAcervoUi {
    let credito = textos_do_credito(item);
    DetalheAcervoUi {
        nome: item.nome.as_str().into(),
        fonte: credito.fonte.as_str().into(),
        url: credito.url.as_str().into(),
        autor: credito.autor.as_str().into(),
        licenca: credito.licenca.as_str().into(),
        tamanho: "".into(),
        e_objeto: true,
        medidas: biblioteca_tela::medidas_da_empresa(item.medida_mm).into(),
        apoio: item.apoio.rotulo().into(),
        titulo: credito.titulo.as_str().into(),
        alterado: credito.alterado.as_str().into(),
        aviso: credito.aviso.as_str().into(),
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
        titulo: "".into(),
        alterado: "".into(),
        aviso: "".into(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Um item da biblioteca da empresa com o crédito (ou sem) e a licença do item (ou sem).
    fn item_da_empresa(
        credito: Option<modelo::CreditoDoObjeto>,
        licenca: Option<&str>,
    ) -> editor::biblioteca::ItemDaBiblioteca {
        editor::biblioteca::ItemDaBiblioteca {
            formato: 2,
            id: "cadeira".into(),
            nome: "Cadeira da empresa".into(),
            subcategoria: acervo::Subcategoria::Cadeira,
            apoio: acervo::Apoio::Chao,
            medida_mm: editor::biblioteca::Medida {
                largura: 500.0,
                profundidade: 500.0,
                altura: 900.0,
            },
            glb_sha256: "00".into(),
            glb_bytes: 1,
            fonte: Some("Fornecedor".into()),
            licenca: licenca.map(str::to_owned),
            receita: None,
            credito: credito.map(|c| serde_json::to_value(c).unwrap()),
        }
    }

    fn credito_completo() -> modelo::CreditoDoObjeto {
        modelo::CreditoDoObjeto {
            titulo: "Cadeira (original)".into(),
            autor: "Maria de Teste".into(),
            url: "https://exemplo.org/cadeira".into(),
            licenca: "CC-BY-4.0".into(),
            alterado: "malha simplificada no Axiordos Arq".into(),
            fonte: "Exemplo".into(),
            aviso: Some("Copyright Maria de Teste".into()),
        }
    }

    #[test]
    fn painel_da_empresa_mostra_o_credito_inteiro() {
        // M1 da junção: título, link, o que foi alterado e o aviso aparecem, além do autor e da licença.
        let t = textos_do_credito(&item_da_empresa(Some(credito_completo()), Some("CC0")));
        assert_eq!(t.titulo, "Cadeira (original)");
        assert_eq!(t.url, "https://exemplo.org/cadeira");
        assert_eq!(t.alterado, "malha simplificada no Axiordos Arq");
        assert_eq!(t.aviso, "Copyright Maria de Teste");
        assert_eq!(t.autor, "Maria de Teste");
        assert_eq!(t.licenca, "CC-BY-4.0");
    }

    #[test]
    fn painel_da_empresa_mostra_a_fonte_do_credito() {
        // E1: com crédito, o painel mostra a fonte do crédito (como já mostrava a licença). Sem crédito, ou com a fonte
        // do crédito em branco, mostra a fonte do item.
        let item = item_da_empresa(Some(credito_completo()), Some("CC0"));
        assert_eq!(textos_do_credito(&item).fonte, "Exemplo");
        assert_eq!(detalhe_da_empresa(&item).fonte.as_str(), "Exemplo");
        let sem_credito = item_da_empresa(None, Some("CC0"));
        assert_eq!(textos_do_credito(&sem_credito).fonte, "Fornecedor");
        assert_eq!(
            detalhe_da_empresa(&sem_credito).fonte.as_str(),
            "Fornecedor"
        );
        let mut fonte_em_branco = credito_completo();
        fonte_em_branco.fonte = "   ".into();
        let t = textos_do_credito(&item_da_empresa(Some(fonte_em_branco), Some("CC0")));
        assert_eq!(t.fonte, "Fornecedor");
    }

    #[test]
    fn credito_incompleto_nao_apaga_o_que_o_item_tem() {
        // Autor em branco vira "Não informado"; licença em branco no crédito segue a do item, que a pessoa digitou.
        let mut incompleto = credito_completo();
        incompleto.autor = "   ".into();
        incompleto.licenca = "".into();
        incompleto.aviso = None;
        let t = textos_do_credito(&item_da_empresa(Some(incompleto), Some("CC0")));
        assert_eq!(t.autor, "Não informado");
        assert_eq!(t.licenca, "CC0");
        assert_eq!(t.aviso, "");
    }

    #[test]
    fn item_sem_credito_segue_como_antes() {
        let t = textos_do_credito(&item_da_empresa(None, Some("CC0")));
        assert_eq!(t.autor, "Não informado");
        assert_eq!(t.licenca, "CC0");
        assert_eq!(t.titulo, "");
        assert_eq!(t.alterado, "");
        assert_eq!(t.aviso, "");
        let sem_licenca = textos_do_credito(&item_da_empresa(None, None));
        assert_eq!(sem_licenca.licenca, "Não informada");
    }

    #[test]
    fn a_janela_do_topo_pede_as_primeiras_linhas_com_folga() {
        // Dez linhas (37 objetos). O topo mostra uns três cartões; a folga põe mais uma linha embaixo.
        let (primeira, ultima) = linhas_na_janela(0.0, 480.0, 10).expect("há linhas");
        assert_eq!(primeira, 0);
        assert!((3..=5).contains(&ultima), "última linha {ultima}");
    }

    #[test]
    fn rolar_para_o_meio_pede_so_o_que_esta_perto() {
        // 1000 px rolados: a linha 5 começa em 938 px e a 6 em 1124. A folga põe da 4 à 9.
        assert_eq!(linhas_na_janela(1000.0, 480.0, 10), Some((4, 9)));
    }

    #[test]
    fn passar_do_fim_da_grade_fica_na_ultima_linha() {
        assert_eq!(linhas_na_janela(50_000.0, 480.0, 10), Some((9, 9)));
    }

    #[test]
    fn grade_vazia_ou_medida_que_nao_e_numero_usa_a_janela_inicial() {
        let inicial = linhas_na_janela(0.0, 480.0, 10);
        assert_eq!(linhas_na_janela(0.0, 480.0, 0), None);
        assert_eq!(linhas_na_janela(f32::NAN, 480.0, 10), inicial);
        assert_eq!(linhas_na_janela(0.0, f32::INFINITY, 10), inicial);
        assert_eq!(linhas_na_janela(0.0, -5.0, 10), inicial);
        assert_eq!(
            linhas_na_janela(-300.0, 480.0, 10),
            inicial,
            "rolagem negativa vale como zero"
        );
    }

    #[test]
    fn o_que_a_thread_pode_desenhar_depende_da_geracao_e_da_janela() {
        let desejo = Desejo {
            geracao: 3,
            ids: ["a".to_string()].into_iter().collect(),
        };
        assert!(desejo.quer(3, "a"));
        assert!(!desejo.quer(3, "b"), "fora da janela");
        assert!(!desejo.quer(2, "a"), "pedido de outra geração");
    }

    #[test]
    fn cancelar_tira_os_pedidos_em_voo_e_as_chegadas_antigas_nao_valem() {
        let mut e = EstadoDoAcervo::default();
        let antiga = e.geracao;
        e.em_voo.insert("a".into());
        e.desejo.lock().unwrap().ids.insert("a".into());
        e.cancelar_pedidos();
        assert_ne!(e.geracao, antiga);
        assert!(e.em_voo.is_empty());
        {
            let d = e.desejo.lock().unwrap();
            assert_eq!(d.geracao, e.geracao);
            assert!(d.ids.is_empty(), "a janela antiga não vale mais");
        }

        e.em_voo.insert("b".into());
        e.em_voo.insert("c".into());
        let miniatura = Miniatura {
            largura: 1,
            altura: 1,
            rgba: vec![1, 2, 3, 4],
        };
        let mandar = |geracao: u64, id: &str, resultado: Resultado| {
            e.envio
                .send(Chegada {
                    geracao,
                    id: id.into(),
                    resultado,
                })
                .unwrap();
        };
        mandar(antiga, "a", Resultado::Desenhada(miniatura.clone()));
        mandar(e.geracao, "b", Resultado::Pulada);
        mandar(e.geracao, "c", Resultado::Desenhada(miniatura.clone()));
        let (validas, houve_pulada) = e.recolher_chegadas();
        assert!(houve_pulada, "a pulada avisa para pedir de novo");
        assert_eq!(
            validas,
            vec![("c".to_string(), Resultado::Desenhada(miniatura))]
        );
        assert!(
            e.em_voo.is_empty(),
            "a pulada e a entregue saem da lista de pedidos"
        );
    }

    #[test]
    fn pulada_de_item_que_voltou_a_janela_e_pedida_de_novo() {
        let acervo = Arc::new(Acervos::vazio());
        // A fila fica sem trabalhador: a única resposta é a que o teste manda. Com a thread de verdade, a resposta
        // dela podia chegar antes ou depois, e o teste falhava às vezes.
        let (pedidos, _fila) = mpsc::channel();
        let mut e = EstadoDoAcervo {
            ids_da_grade: (0..40).map(|i| format!("item{i}")).collect(),
            superficie_pronta: true,
            pedidos: Some(pedidos),
            ..Default::default()
        };
        // Sem thread de trabalho: os pedidos caem neste canal, e a chegada "pulada" é mandada à mão.
        let (pedidos_tx, pedidos_rx) = mpsc::channel::<Pedido>();
        e.pedidos = Some(pedidos_tx);
        pedir_miniaturas(&mut e, Some(&acervo), None);
        assert!(e.em_voo.contains("item0"));
        // O item0 sai da janela, e a thread o pula (a resposta "pulada" ainda não foi lida)...
        e.janela = Some((50_000.0, 480.0));
        pedir_miniaturas(&mut e, Some(&acervo), None);
        // ...e a pessoa volta ao topo antes da leitura: o pedido novo é recusado, o id ainda está em voo.
        e.janela = None;
        pedir_miniaturas(&mut e, Some(&acervo), None);
        e.envio
            .send(Chegada {
                geracao: e.geracao,
                id: "item0".into(),
                resultado: Resultado::Pulada,
            })
            .unwrap();
        let validas = recolher_e_repedir(&mut e, Some(&acervo), None);
        assert!(validas.is_empty(), "a pulada não vira quadro");
        assert!(
            e.em_voo.contains("item0"),
            "o item que voltou à janela é pedido de novo, sem esperar a próxima rolagem"
        );
        let enviados = pedidos_rx.try_iter().filter(|p| p.id == "item0").count();
        assert_eq!(
            enviados, 2,
            "item0 é pedido uma vez, e de novo logo depois da pulada"
        );
    }

    #[test]
    fn antes_da_superficie_a_tela_nao_pede_miniatura() {
        let mut e = EstadoDoAcervo {
            ids_da_grade: (0..8).map(|i| format!("item{i}")).collect(),
            ..Default::default()
        };
        let acervo = Arc::new(Acervos::vazio());
        pedir_miniaturas(&mut e, Some(&acervo), None);
        assert!(
            e.em_voo.is_empty(),
            "sem superfície nada é pedido: sem GPU viraria cinza"
        );
        e.superficie_pronta = true;
        pedir_miniaturas(&mut e, Some(&acervo), None);
        assert_eq!(e.em_voo.len(), 8, "depois da superfície, a janela é pedida");
    }

    #[test]
    fn reabrir_a_tela_depois_de_rolar_pede_o_topo_da_grade() {
        let mut e = EstadoDoAcervo {
            ids_da_grade: (0..40).map(|i| format!("item{i}")).collect(),
            superficie_pronta: true,
            ..Default::default()
        };
        let acervo = Arc::new(Acervos::vazio());
        // Rolou até o fim da grade e fechou a tela.
        e.janela = Some((50_000.0, 480.0));
        e.fechar();
        // A tela nova começa no topo: a janela da tela anterior não pode valer, senão o topo fica sem pedido.
        e.abrir();
        assert_eq!(e.janela, None, "a janela da tela anterior não vale");
        pedir_miniaturas(&mut e, Some(&acervo), None);
        assert!(
            e.em_voo.contains("item0"),
            "o primeiro item é pedido ao reabrir"
        );
    }

    #[test]
    fn so_pede_as_miniaturas_da_janela_e_a_janela_acompanha_a_rolagem() {
        let mut e = EstadoDoAcervo {
            ids_da_grade: (0..40).map(|i| format!("item{i}")).collect(),
            superficie_pronta: true,
            ..Default::default()
        };
        let acervo = Arc::new(Acervos::vazio());

        // Janela do topo: as linhas 0 a 4 (itens 0 a 19). O item 20 (linha 5) ainda não é pedido.
        pedir_miniaturas(&mut e, Some(&acervo), None);
        assert!(e.em_voo.contains("item0") && e.em_voo.contains("item19"));
        assert!(!e.em_voo.contains("item20"), "fora da janela e da folga");
        assert_eq!(e.em_voo.len(), 20);

        // Rolou para o meio: a janela passa a ser as linhas 4 a 9 (itens 16 a 39).
        e.janela = Some((1000.0, 480.0));
        pedir_miniaturas(&mut e, Some(&acervo), None);
        let janela = e.desejo.lock().unwrap().ids.clone();
        assert!(janela.contains("item16") && janela.contains("item39"));
        assert!(
            !janela.contains("item0"),
            "a thread não desenha o que saiu da janela"
        );
        assert!(
            e.em_voo.contains("item39"),
            "o que entrou na janela é pedido"
        );
    }

    /// O corpo de uma função: do `fn` até o `}` que a fecha (no começo da linha).
    fn corpo_de<'a>(codigo: &'a str, inicio: &str) -> &'a str {
        let resto = &codigo[codigo.find(inicio).expect("a função existe")..];
        &resto[..resto.find("\n}\n").expect("fim da função")]
    }

    /// O corpo de um gancho `ui.on_...(`: até o `});` de fechamento, com a indentação da tela.
    fn corpo_do_gancho<'a>(codigo: &'a str, inicio: &str) -> &'a str {
        let resto = &codigo[codigo.find(inicio).expect("o gancho existe")..];
        &resto[..resto.find("\n        });\n").expect("fim do gancho")]
    }

    #[test]
    fn do_acervo_no_balde_fecha_a_tela_no_ok_e_avisa_no_erro() {
        // Prova de fonte (P10, no molde de `painel_preenche_e_limpa_o_grupo_aberto`): o gancho chama a sessão, fecha a
        // tela no Ok e avisa no Err; o foco volta à vista depois que a tela fecha; o Slint tem o botão do painel e o
        // da tela, ligados ao gancho. Cada trecho é procurado só dentro do corpo certo, senão uma linha em outro
        // lugar do arquivo (o próprio teste, por exemplo) segura a prova.
        let codigo = include_str!("acervo_ui.rs");
        let corpo = corpo_do_gancho(codigo, "ui.on_por_no_balde(");
        for trecho in [
            "por_acervo_no_balde(&acervo, &id)",
            "Ok(_) => e.acervo.fechar(),",
            "Não foi possível pôr {nome} no balde: {erro}",
            "e.acervo.mensagem_aviso = true;",
        ] {
            assert!(corpo.contains(trecho), "o gancho não tem `{trecho}`");
        }
        let redesenhou = corpo
            .find("crate::redesenhar(app, e);")
            .expect("o gancho redesenha");
        let focou = corpo
            .find("app.invoke_focar_vista();")
            .expect("o gancho devolve o foco à vista");
        assert!(redesenhou < focou, "o foco volta depois de redesenhar");

        let fechar = corpo_do_gancho(codigo, "ui.on_fechar(");
        let atualizou = fechar
            .find("atualizar(app, e);")
            .expect("o fechar atualiza");
        let focou_ao_fechar = fechar
            .find("app.invoke_focar_vista();")
            .expect("o fechar devolve o foco à vista");
        assert!(
            atualizou < focou_ao_fechar,
            "o foco volta depois de atualizar"
        );

        // A tela abre na aba do Pintar: a troca vem antes de abrir, senão ela abre em céu ou objeto.
        let abrir = corpo_do_gancho(codigo, "ui.on_abrir_tela(");
        let troca_de_aba = abrir
            .find("e.acervo.aba = aba_para_abrir(e.acervo.aba, pintando);")
            .expect("o abrir troca a aba para a do Pintar");
        let abre = abrir
            .find("e.acervo.abrir();")
            .expect("o abrir abre a tela");
        assert!(troca_de_aba < abre, "a aba troca antes de abrir");

        let espelhar = corpo_de(codigo, "fn espelhar(");
        assert!(
            espelhar.contains("ui.set_mostra_balde(sessao.ferramenta() == Ferramenta::Pintar);")
        );

        let acervo_slint = include_str!("../ui/acervo.slint");
        assert!(acervo_slint.contains("callback por-no-balde();"));
        assert!(acervo_slint.contains("clicado => { AcervoUi.por-no-balde(); }"));
        assert!(acervo_slint.contains("in property <bool> mostra-balde: false;"));
        assert!(acervo_slint.contains("texto: \"Pôr no balde do Pintar\";"));
        let decoracao_slint = include_str!("../ui/decoracao.slint");
        assert!(decoracao_slint.contains("texto: \"Do acervo…\";"));
        assert!(decoracao_slint.contains("clicado => { AcervoUi.abrir-tela(); }"));
    }

    #[test]
    fn aba_para_abrir_com_o_pintar_nao_deixa_a_tela_em_ceu_nem_objeto() {
        let madeira = Aba::Categoria(Categoria::Madeira);
        assert_eq!(aba_para_abrir(Aba::Ceus, true), madeira);
        assert_eq!(aba_para_abrir(Aba::Objetos, true), madeira);
        assert_eq!(
            aba_para_abrir(Aba::Categoria(Categoria::Pedra), true),
            Aba::Categoria(Categoria::Pedra)
        );
        assert_eq!(aba_para_abrir(Aba::Ceus, false), Aba::Ceus);
        assert_eq!(aba_para_abrir(Aba::Objetos, false), Aba::Objetos);
    }
}
