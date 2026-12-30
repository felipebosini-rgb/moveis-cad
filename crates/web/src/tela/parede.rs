//! A parede vista de frente ("Detalhar parede", P2a): a face que `croqui::elevacao` lê, desenhada como quem está
//! dentro do cômodo a vê. A vista mostra a parede e os móveis (o desenho de `elevacao_tela`), a corrente de cotas,
//! o pé-direito, a altura e o peitoril de cada abertura, os pontos de instalação e a miniatura da planta. Corrigir
//! é o P2b: um toque numa cota, ou no corpo de uma porta, janela ou vão, abre um painel
//! (`painel_da_parede.rs`, com a decisão em `medir_parede`) onde se digitam as medidas da trena; o toque no
//! pé-direito corrige o do cômodo. Os gestos são os da folha (um dedo arrasta, dois ampliam); a câmera
//! é só desta vista, e a da planta não muda. Quem decide a face é o `croqui`; aqui só se desenha e se repassa o
//! que a pessoa toca. No P3, a vista também marca pontos: "Marcar ponto" abre a grade de tipos, o tipo escolhido
//! fica armado, e um toque na parede abre um ponto ou cria um ponto novo naquele x (`ponto_da_parede`). "Desenhar
//! móvel" liga o traço: a caneta (e o dedo, com ele ligado) contorna o lugar de um móvel ou risca uma reta; o contorno
//! abre o painel "Móvel novo", e "Criar" põe o móvel na parede (`movel_na_parede` e `croqui_movel`). Uma reta dentro de
//! um móvel põe na hora a divisória (em pé) ou a prateleira (deitada), com a medida na faixa (`por_peca_no_movel`).

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use croqui::elevacao::{self, AlvoDaFace, CaminhoNaFace, Face, LadoDoTrecho};
use croqui_movel::{self as cm, IdsAleatorios, Risco, TipoDeMovel};
use js_sys::Array;
use leptos::prelude::*;
use modelo::{Id, Movel, Nivel, PontoPlanta, Projeto, TipoDePonto};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Element, KeyboardEvent, PointerEvent, ResizeObserver};

use super::Ctx;
use super::abas::{self, CroquiSinais, PreviaGuardada};
use super::barra_da_parede;
use super::caixa_dos_moveis::caixa_dos_moveis;
use super::celular;
use super::folha::{self, Medida};
use super::painel::{Acao as AcaoDoPainel, Quando};
use super::painel_da_parede::painel_da_parede_view;
use super::tablet;
use crate::croqui_tela::{
    self as ct, Acao, Camera, Entrada, PosicaoDoPainel, Quadro, TeclaDoValor, Tela, Tipo,
};
use crate::elevacao_tela::{
    self as vista, CotaDaFace, CotaNaVista, DesenhoDaFace, Estimados, MINIATURA_PX, Miniatura,
    PontoNaVista, QualCota,
};
use crate::gesto::Ponto;
use crate::medir_parede::{
    self as medir, PainelDaAbertura, PainelDaVista, PainelDoPeDireito, Pedido, ToqueNaVista,
    frase_do_pe_direito, frase_do_que_falta,
};
use crate::modulos_na_parede::{frase_dos_modulos, frase_dos_modulos_ao_lado};
use crate::movel_na_parede::{self as movel, PainelDoMovelNovo};
use crate::movel_tocado::{
    CampoDoMovel, CotaDoMovel, PainelDoMovel, PedidoDoMovel, cotas_do_movel,
    e_frase_dos_encostados, frase_do_apagado, frase_do_corrigido, frase_dos_encostados,
};
use crate::peca_tocada::{self as peca_tocada, CotaDaPeca, PainelDaPeca};
use crate::ponto_da_parede::ToqueNoLado;
use crate::ponto_da_parede::{
    AlvoDoToque, CONFIRME_A_DISTANCIA, Falta, NaVista, PainelDoPonto, PedidoDoPonto, alvo_do_toque,
    faltas, frase_do_vao, texto_das_faltas,
};
use crate::tubulacao;

/// A faixa diz isto quando a parede sai do desenho (a vista volta à planta).
const MSG_SAIU: &str = "Esta parede saiu do desenho. Voltamos para a planta.";
/// A faixa pede o toque na parede depois de escolher um tipo na grade.
const MSG_MARCAR: &str = "Toque na parede, no lugar do ponto.";
/// A recusa, com a pergunta "Dividir em módulos?" na tela, diz o que fazer antes (no lugar da que veio).
const MSG_COM_MODULOS: &str = "Crie os módulos ou toque em Voltar primeiro.";
/// A faixa diz como voltar atrás depois de apagar um ponto.
const MSG_APAGADO: &str = "Ponto apagado. Use Desfazer para voltar.";
/// O "Desfazer" da vista não passa do topo que ela guardou ao abrir.
const MSG_SEM_MAIS_DESFAZER: &str =
    "Nada mais para desfazer nesta parede. O resto se desfaz na planta.";
/// A largura da parede é palpite (cinza) quando a vista abre ou troca de lado.
const MSG_ESTIMADA: &str = "A largura desta parede ainda é estimada. Confira na planta.";
/// Parede solta: as medidas até as pontas vão pelo eixo, no lugar do aviso de estimada.
const MSG_SOLTA: &str =
    "Parede solta: as medidas até as pontas vão pelo eixo da parede, não pela face.";
/// O painel pede a confirmação da medida digitada antes de um toque na parede, no contador ou em "Marcar ponto"
/// (decisão 12). Com painel aberto, a frase fica nele; sem painel, a faixa é que a mostra.
pub(super) const MSG_CONFIRME_PRIMEIRO: &str = "Confirme ou cancele a medida primeiro.";
/// O painel diz por que "Salvar" não salva com medida digitada (decisão 11).
pub(super) const MSG_ANTES_DE_SALVAR: &str = "Confirme ou cancele a medida antes de salvar.";

/// Se `texto` começa com uma das medidas da abertura (`MSG_ESTIMADA` ou `MSG_SOLTA`). Quando a medida deixa de ser
/// estimada ou solta, a faixa tira esse aviso (ver o efeito da face).
fn aviso_das_medidas(texto: &str) -> bool {
    texto.starts_with(MSG_ESTIMADA) || texto.starts_with(MSG_SOLTA)
}

/// Se `texto` é um aviso da abertura da parede: as medidas (`aviso_das_medidas`) ou a frase dos móveis encostados
/// (`e_frase_dos_encostados`). "Desfazer" e "Refazer" não o tiram da faixa (ver `Vista::limpar_faixa`).
fn aviso_da_abertura(texto: &str) -> bool {
    aviso_das_medidas(texto) || e_frase_dos_encostados(texto)
}

/// O aviso da abertura: a medida (`MSG_SOLTA` ou `MSG_ESTIMADA`, se houver) e a frase dos móveis encostados (se
/// houver), juntas com um espaço. `None` se não há nenhuma das duas.
fn mensagem_da_abertura(medidas: Option<&str>, encostados: Option<&str>) -> Option<String> {
    match (medidas, encostados) {
        (Some(medida), Some(encostados)) => Some(format!("{medida} {encostados}")),
        (Some(medida), None) => Some(medida.to_owned()),
        (None, encostados) => encostados.map(str::to_owned),
    }
}

/// O que um toque na vista faz. Decidido dentro do empréstimo do projeto e aplicado depois (`Vista::tocar`).
enum Resposta {
    /// Nada a abrir. Com medida digitada, o painel fica calado.
    Nada,
    /// Um ponto (gravado ou novo), uma cota ou outra abertura tocados com medida digitada no painel: o painel fica e
    /// o recado do painel pede a confirmação.
    Ocupado,
    /// Abre este painel. Em `Box` porque ele é grande perto das outras variantes (`large_enum_variant` do clippy).
    Abrir(Box<PainelDaVista>),
    /// Com medida digitada, o toque numa cota da própria abertura aberta: o foco vai para este campo (decisão 14).
    Foco(medir::Campo),
    /// O toque numa cota do próprio móvel aberto: o foco vai para o campo dela, sem reabrir o painel.
    FocoNoMovel(CampoDoMovel),
    /// Um móvel tocado (outro que o aberto, ou nenhum aberto): abre o painel dele.
    AbrirMovel {
        movel: Id<Movel>,
        campo: Option<CampoDoMovel>,
    },
    /// Um toque numa divisória ou prateleira, sem medida digitada e sem o painel dela aberto: abre o painel dela.
    AbrirPeca {
        movel: Id<Movel>,
        peca: cm::IdDaPeca,
    },
    /// Nada a fazer, e o painel aberto (do próprio móvel) fica como está.
    Fica,
}

/// O traço em curso do "Desenhar móvel": os pontos (px) e a marca de tinta agendada. Fica fora de `Vista` (que é
/// `Copy`); a tinta é redesenhada no máximo uma vez por quadro, como `folha::agendar_tinta`.
#[derive(Clone)]
struct Tracado {
    pontos: Rc<RefCell<Vec<Ponto>>>,
    pendente: Rc<Cell<bool>>,
}

/// Agenda a tinta do traço para o próximo quadro (uma só marca pendente por vez). O quadro só pinta se o traço ainda
/// vale (`Vista::traco_vale`): um traço interrompido não deixa tinta.
fn agendar_tinta(tracado: &Tracado, tinta: RwSignal<Vec<Ponto>>, vale: RwSignal<bool>) {
    if tracado.pendente.get() {
        return;
    }
    tracado.pendente.set(true);
    let pontos = Rc::clone(&tracado.pontos);
    let pendente = Rc::clone(&tracado.pendente);
    let quadro = Closure::once_into_js(move || {
        pendente.set(false);
        if vale.try_get_untracked() == Some(true) {
            let atual = pontos.borrow().clone();
            let _ = tinta.try_set(atual);
        }
    });
    if let Some(janela) = web_sys::window() {
        let _ = janela.request_animation_frame(quadro.unchecked_ref::<js_sys::Function>());
    }
}

/// O que a vista mostra e que não muda quando só a câmera anda: a face e o que sai dela. Refeito quando o projeto
/// muda ou a parede muda de lado.
struct Dados {
    alvo: AlvoDaFace,
    face: Face,
    cotas: Vec<CotaDaFace>,
    faixas: usize,
    estimados: Estimados,
    desenho: DesenhoDaFace,
    /// As divisórias e prateleiras dos móveis da face (`pecas_dos_moveis`), desenhadas por cima do móvel.
    pecas: vista::DentroDosMoveis,
    /// Os móveis da face (`moveis_da_face`); vazio se não se lê.
    moveis: Vec<cm::MovelDaFace>,
    titulo: String,
    miniatura: Option<Miniatura>,
    outro_lado: Option<AlvoDaFace>,
    /// A frase dos móveis encostados nesta parede que a vista não mostra (`frase_dos_encostados`); `None` se não há
    /// nenhum, ou se a lista não se lê.
    encostados: Option<String>,
}

/// O nível da vista: o escolhido na folha, ou o mais baixo do projeto. Sem nível, o provisório (só serve para ler).
fn nivel_da_vista(p: &Projeto, escolhido: Option<Id<Nivel>>, provisorio: Id<Nivel>) -> Id<Nivel> {
    escolhido
        .or_else(|| p.vista().nivel_mais_baixo())
        .unwrap_or(provisorio)
}

/// Lê a face do alvo e tudo o que sai dela. `None` se o projeto ainda não abriu; `Err` se a parede saiu do desenho.
fn ler_dados(
    ctx: Ctx,
    id: u64,
    alvo: AlvoDaFace,
    escolhido: Option<Id<Nivel>>,
    provisorio: Id<Nivel>,
) -> Option<Result<Dados, String>> {
    abas::ler(ctx, id, |p, _| -> Result<Dados, String> {
        let nivel = nivel_da_vista(p, escolhido, provisorio);
        let face = elevacao::face(p, nivel, &alvo)?;
        let estimados = vista::estimados(p, nivel, &face);
        let cotas = vista::cotas_da_face(&face, estimados);
        let encostados = cm::encostados_fora(p, &face)
            .ok()
            .and_then(|nomes| frase_dos_encostados(&nomes));
        Ok(Dados {
            alvo,
            faixas: vista::quantas_faixas(&cotas),
            estimados,
            desenho: vista::desenho_da_face(p, &face),
            pecas: vista::pecas_dos_moveis(p, &face),
            moveis: cm::moveis_da_face(p, &face).unwrap_or_default(),
            titulo: vista::titulo_da_face(p, &face),
            miniatura: vista::miniatura(p, escolhido, &alvo),
            outro_lado: elevacao::outro_lado(p, nivel, &alvo),
            encostados,
            cotas,
            face,
        })
    })
}

/// Enquadra a face na tela (ver `enquadrar_face`) e zera "a pessoa mexeu".
fn enquadrar(
    camera: RwSignal<Camera>,
    movida: RwSignal<bool>,
    dados: RwSignal<Option<Dados>>,
    tela: Tela,
) {
    dados.with_untracked(|d| {
        if let Some(d) = d {
            camera.set(vista::enquadrar_face(&d.face, d.faixas, tela));
        }
    });
    movida.set(false);
}

/// Aplica o que a máquina de entrada devolveu, na parte da câmera (o traço do "Desenhar móvel" é de
/// `aplicar_tracado`). Diz se a câmera andou (a pessoa mexeu nela).
fn aplicar(acoes: Vec<Acao>, camera: RwSignal<Camera>, movida: RwSignal<bool>) -> bool {
    let mut andou = false;
    for acao in acoes {
        if let Acao::Camera(nova) = acao {
            camera.set(nova);
            movida.set(true);
            andou = true;
        }
    }
    andou
}

/// Grava a câmera que a pessoa deixou, com a parede (ver `CroquiSinais::camera_da_parede`).
fn guardar_camera(s: CroquiSinais, camera: RwSignal<Camera>) {
    if let Some(alvo) = s.detalhe.with_untracked(|d| d.map(|d| d.alvo)) {
        s.camera_da_parede.set(Some((alvo, camera.get_untracked())));
    }
}

/// Um contato saiu: a medida congelada só sai com o último contato. Sem gesto em curso, a vista mede de novo.
fn contato_saiu(
    entrada: &RefCell<Entrada>,
    ativos: &RefCell<BTreeSet<i32>>,
    medida: &Cell<Option<Medida>>,
    el: &Element,
    ponteiro: i32,
    tela: RwSignal<Tela>,
) {
    let sem_contato = {
        let mut ativos = ativos.borrow_mut();
        ativos.remove(&ponteiro);
        ativos.is_empty()
    };
    if sem_contato {
        medida.set(None);
    }
    if !entrada.borrow().em_gesto() {
        folha::medir_elemento(tela, el);
    }
}

/// "Desfazer" da vista: não passa do topo que a vista guardou ao abrir (ver `Detalhe::topo`). Quando o topo atual é
/// o da abertura, o próximo passo é de antes da vista: a faixa diz que o resto se desfaz na planta.
fn desfazer_na_vista(ctx: Ctx, id: u64, s: CroquiSinais) {
    let aberto = s.detalhe.with_untracked(|d| d.and_then(|d| d.topo));
    if abas::topo_do_historico(ctx, id) == aberto {
        abas::avisar_folha(ctx, id, MSG_SEM_MAIS_DESFAZER.to_owned());
        return;
    }
    abas::desfazer(ctx, id);
}

/// O nome da cota para o atributo `data-cota` (o que a cota mede).
fn data_da_cota(qual: &QualCota) -> &'static str {
    match qual {
        QualCota::Largura => "largura",
        QualCota::PeDireito => "pe-direito",
        QualCota::Trecho { .. } => "trecho",
        QualCota::LarguraDaAbertura(_) => "abertura-largura",
        QualCota::AlturaDaAbertura(_) => "abertura-altura",
        QualCota::Peitoril(_) => "abertura-peitoril",
    }
}

/// Uma cota na vista: a linha, as pontas, a chamada (se o texto saiu da linha) e o valor. Cinza se for estimada.
fn desenhar_cota(cota: &CotaDaFace, n: CotaNaVista) -> AnyView {
    let classe = if cota.estimada {
        "cota cota-estimada"
    } else {
        "cota"
    };
    let (a, b) = n.linha;
    let tracos: String = n
        .tracos
        .iter()
        .map(|(p, q)| format!("M{} {} L{} {}", p.x, p.y, q.x, q.y))
        .collect::<Vec<_>>()
        .join(" ");
    let girada =
        (n.angulo != 0.0).then(|| format!("rotate({} {} {})", n.angulo, n.texto.x, n.texto.y));
    let chamada = n.chamada.map(|(p, q)| {
        view! { <line class="cota-chamada" x1=p.x y1=p.y x2=q.x y2=q.y /> }
    });
    view! {
        <g class=classe data-cota=data_da_cota(&cota.qual)>
            <line class="cota-linha" x1=a.x y1=a.y x2=b.x y2=b.y />
            <path class="cota-tracos" d=tracos />
            {chamada}
            <text
                class="cota-valor"
                transform=girada
                x=n.texto.x
                y=n.texto.y
                text-anchor="middle"
                dominant-baseline="central"
            >
                {n.valor}
            </text>
        </g>
    }
    .into_any()
}

/// Uma cota do móvel tocado, com as classes de `desenhar_cota` (`cota`, `cota-linha`, `cota-tracos`,
/// `cota-valor`, `cota-estimada`), mais `data-cota-do-movel` e `cota-edicao` no campo que o teclado mexe.
fn desenhar_cota_do_movel(cota: &CotaDoMovel, edicao: bool) -> AnyView {
    let mut classe = String::from("cota");
    if cota.estimada {
        classe.push_str(" cota-estimada");
    }
    if edicao {
        classe.push_str(" cota-edicao");
    }
    let data = match cota.campo {
        CampoDoMovel::CantoEsquerdo => "canto-esquerdo",
        CampoDoMovel::Largura => "largura",
        CampoDoMovel::CantoDireito => "canto-direito",
        CampoDoMovel::Altura => "altura",
        CampoDoMovel::DoPiso => "do-piso",
        CampoDoMovel::Profundidade => "profundidade",
    };
    let (a, b) = cota.linha;
    let tracos: String = cota
        .tracos
        .iter()
        .map(|(p, q)| format!("M{} {} L{} {}", p.x, p.y, q.x, q.y))
        .collect::<Vec<_>>()
        .join(" ");
    let girada = (cota.angulo != 0.0)
        .then(|| format!("rotate({} {} {})", cota.angulo, cota.texto.x, cota.texto.y));
    view! {
        <g class=classe data-cota-do-movel=data>
            <line class="cota-linha" x1=a.x y1=a.y x2=b.x y2=b.y />
            <path class="cota-tracos" d=tracos />
            <text
                class="cota-valor"
                transform=girada
                x=cota.texto.x
                y=cota.texto.y
                text-anchor="middle"
                dominant-baseline="central"
            >
                {cota.valor.clone()}
            </text>
        </g>
    }
    .into_any()
}

/// A cota da peça aberta (`peca_tocada::cota_da_peca`): a forma da cota do móvel, com `cota-edicao` se há número
/// digitado.
fn desenhar_cota_da_peca(cota: &CotaDaPeca, edicao: bool) -> AnyView {
    let classe = if edicao { "cota cota-edicao" } else { "cota" };
    let (a, b) = cota.linha;
    let tracos: String = cota
        .tracos
        .iter()
        .map(|(p, q)| format!("M{} {} L{} {}", p.x, p.y, q.x, q.y))
        .collect::<Vec<_>>()
        .join(" ");
    let girada = (cota.angulo != 0.0)
        .then(|| format!("rotate({} {} {})", cota.angulo, cota.texto.x, cota.texto.y));
    view! {
        <g class=classe data-cota-da-peca="sim">
            <line class="cota-linha" x1=a.x y1=a.y x2=b.x y2=b.y />
            <path class="cota-tracos" d=tracos />
            <text
                class="cota-valor"
                transform=girada
                x=cota.texto.x
                y=cota.texto.y
                text-anchor="middle"
                dominant-baseline="central"
            >
                {cota.valor.clone()}
            </text>
        </g>
    }
    .into_any()
}

/// Um ponto de instalação: o círculo, a sigla ao lado e, sem altura, a guia do piso ao teto.
fn desenhar_ponto(p: PontoNaVista) -> AnyView {
    let (x, y) = (p.centro.x, p.centro.y);
    // O id vai no `data-ponto`: a tela de teste acha o ponto pelo que ele é, não pela sigla.
    let id = p.id.to_string();
    view! {
        <g class="ponto-da-parede" data-ponto=id>
            {p.guia.map(|(a, b)| {
                view! { <line class="guia-da-parede" x1=a.x y1=a.y x2=b.x y2=b.y /> }
            })}
            <circle cx=x cy=y r="7" />
            <text class="ponto-texto" x=x + 12.0 y=y dominant-baseline="central">{p.texto}</text>
        </g>
    }
    .into_any()
}

/// Os três vértices da ponta da seta, na ponta `q` (a seta vai de `p` a `q`). A ponta tem 6% da maior
/// medida, e no máximo metade da seta.
fn ponta_da_seta(p: Ponto, q: Ponto, maior: f64) -> String {
    let (dx, dy) = (q.x - p.x, q.y - p.y);
    let comprimento = dx.hypot(dy);
    if comprimento < 1e-9 {
        return String::new();
    }
    let (ux, uy) = (dx / comprimento, dy / comprimento);
    let k = (0.06 * maior).min(0.5 * comprimento);
    let base = (q.x - ux * k, q.y - uy * k);
    let (nx, ny) = (-uy * k * 0.5, ux * k * 0.5);
    format!(
        "{},{} {},{} {},{}",
        q.x,
        q.y,
        base.0 + nx,
        base.1 + ny,
        base.0 - nx,
        base.1 - ny
    )
}

/// A miniatura da planta (no celular, no canto da folha; no tablet, abaixo da barra do lado): a planta, a parede em azul e a seta para onde se olha.
fn miniatura_view(m: &Miniatura) -> AnyView {
    let (x, y, w, h) = m.caixa;
    let (a, b) = m.parede;
    let (p, q) = m.seta;
    let ponta = ponta_da_seta(p, q, w.max(h));
    view! {
        <svg
            class="miniatura-da-parede"
            role="img"
            aria-label="Onde esta parede fica na planta"
            width=MINIATURA_PX.0
            height=MINIATURA_PX.1
            viewBox=format!("{x} {y} {w} {h}")
            preserveAspectRatio="xMidYMid meet"
        >
            <image
                href=m.planta.url.clone()
                x=m.planta.x
                y=m.planta.y
                width=m.planta.largura
                height=m.planta.altura
                preserveAspectRatio="none"
            />
            <line class="miniatura-parede" x1=a.x y1=a.y x2=b.x y2=b.y />
            <line class="miniatura-seta" x1=p.x y1=p.y x2=q.x y2=q.y />
            <polygon class="miniatura-ponta" points=ponta />
        </svg>
    }
    .into_any()
}

/// O que o painel da parede precisa: a aba (`ctx`, `id`) e os sinais da vista (`s`), a revisão, a câmera, a
/// tela, o painel e o lado em que ele aparece. Tudo `Copy`, para cada manipulador levar uma cópia; a rolagem do
/// miolo é um `Rc` e vai à parte.
#[derive(Clone, Copy)]
struct Vista {
    ctx: Ctx,
    id: u64,
    s: CroquiSinais,
    rev: RwSignal<u64>,
    dados: RwSignal<Option<Dados>>,
    camera: RwSignal<Camera>,
    tela: RwSignal<Tela>,
    /// O painel aberto e a revisão do projeto em que ele vale (uma revisão nova o fecha).
    painel: RwSignal<Option<(u64, PainelDaVista)>>,
    /// O último toque na tela (px), guardado pelo ouvinte de `pointerdown` em captura no `window` (ver a vista). A
    /// volta do ponto o guarda, e o dígito da tela o compara (`tecla_passa_na_volta`).
    ultimo_toque: StoredValue<Option<(f64, f64)>>,
    posicao: RwSignal<PosicaoDoPainel>,
    /// O nível de reserva da vista (ver `nivel_da_vista`).
    provisorio: Id<Nivel>,
    /// O tipo de ponto armado para marcar na parede (P3). Local da vista: sair dela desarma.
    armado: RwSignal<Option<TipoDePonto>>,
    /// A frase de recusa que aparece dentro do painel aberto, no lugar do aviso dele (decisões 11, 12 e 15). Some
    /// em qualquer ação do painel, e quando ele fecha ou outro abre.
    recado: RwSignal<Option<String>>,
    /// O último texto que o desenho de móvel pôs na faixa (`avisar_do_desenho`). `tirar_faixa_do_desenho` o tira da
    /// faixa, se ele ainda está lá.
    faixa: RwSignal<Option<String>>,
    /// "Desenhar móvel" ligado (M3a-1). Local da vista: sair dela desliga.
    desenhando: RwSignal<bool>,
    /// A tinta do traço em curso (px). Só aparece com o desenho ligado.
    tinta: RwSignal<Vec<Ponto>>,
    /// O traço em curso vale: começou com o desenho ligado e nada o interrompeu. Só um traço que vale põe tinta e
    /// vira móvel (ver `largar_traco`).
    traco_vale: RwSignal<bool>,
    /// O "Mais" (da barra de baixo no celular, do cabeçalho no tablet) está aberto. Local da vista: voltar, o outro lado e o Esc o fecham.
    mais: RwSignal<bool>,
}

impl Vista {
    /// A parede aberta nesta vista, se há uma.
    fn alvo(self) -> Option<AlvoDaFace> {
        self.s.detalhe.with_untracked(|d| d.map(|d| d.alvo))
    }

    /// A face da parede aberta, relida do projeto (`None` se ela não pôde ser lida).
    fn ler_face(self) -> Option<Face> {
        let alvo = self.alvo()?;
        abas::ler(self.ctx, self.id, |p, _| {
            elevacao::face(
                p,
                nivel_da_vista(p, self.s.nivel.get_untracked(), self.provisorio),
                &alvo,
            )
        })
        .and_then(Result::ok)
    }

    /// Desarma a marcação de ponto e desliga o "Desenhar móvel" (botão, Esc, voltar, salvar, sair da vista). Tira as
    /// faixas que pediam o toque na parede (`MSG_MARCAR`, `CONTORNE` e a frase do móvel) e fecha o "Móvel novo", que era
    /// do desenho. Usa as formas `try_` porque a limpeza da vista pode rodar depois de um sinal já descartado (sem aviso
    /// no console).
    fn desarmar(self) {
        self.armado.try_update(|armado| *armado = None);
        self.desenhando.try_set(false);
        self.largar_traco();
        let fechou = self
            .painel
            .try_update(|p| {
                let novo = matches!(p, Some((_, PainelDaVista::MovelNovo(_))));
                if novo {
                    *p = None;
                }
                novo
            })
            .unwrap_or(false);
        if fechou {
            self.recado.try_set(None);
        }
        self.tirar_aviso(MSG_MARCAR);
        self.tirar_pedido_do_desenho();
    }

    /// O traço em curso deixa de valer: a tinta some e nada dele vira móvel. Quem o larga é o botão do desenho,
    /// "Marcar ponto", "Ajustar", "Ver do outro lado", Esc, sair da vista, "Desistir" e "Terminar". O próximo
    /// `Comecar` limpa os pontos.
    fn largar_traco(self) {
        self.traco_vale.try_set(false);
        self.tinta.try_set(Vec::new());
    }

    /// Se o "Móvel novo" está aberto. Um toque no vazio ou no corpo de um móvel não fecha a prévia. Um toque numa cota,
    /// ponto, porta ou janela troca o painel. Salvar mantém a prévia; Voltar, Desfazer e Cancelar a fecham.
    fn movel_novo_aberto(self) -> bool {
        self.painel
            .with_untracked(|p| matches!(p, Some((_, PainelDaVista::MovelNovo(_)))))
    }

    /// Tira da faixa o aviso `texto`, se ele é o que está lá (um aviso novo não é tocado).
    fn tirar_aviso(self, texto: &str) {
        self.s.aviso.try_update(|aviso| {
            if aviso.as_ref().is_some_and(|a| a.texto == texto) {
                *aviso = None;
            }
        });
    }

    /// Todo aviso que nasce do desenho de móvel passa por aqui: guarda o texto (para `tirar_faixa_do_desenho`) e o põe
    /// na faixa. Usa a forma `try_`, porque roda também na limpeza da vista.
    fn avisar_do_desenho(self, texto: String) {
        self.faixa.try_set(Some(texto.clone()));
        abas::avisar_folha(self.ctx, self.id, texto);
    }

    /// Tira da faixa o último aviso do desenho, se ele ainda é o que está lá (um aviso novo não é tocado), e zera o
    /// guardado. "Ver do outro lado" e a abertura do "Móvel novo" chamam isto antes de agir.
    fn tirar_faixa_do_desenho(self) {
        if let Some(texto) = self.faixa.try_update(Option::take).flatten() {
            self.tirar_aviso(&texto);
        }
    }

    /// Limpa a faixa inteira e o aviso guardado do desenho. "Desfazer" e "Refazer" chamam isto: qualquer frase da faixa
    /// comenta o estado de antes do passo, e a vista montada de novo (depois de trocar de aba) não guarda o aviso da
    /// aba, que ainda aparece por até 6 s. "Desfazer" põe depois, se for o caso, o "sem mais o que desfazer". O aviso
    /// da abertura (`MSG_ESTIMADA` ou `MSG_SOLTA`) não sai aqui: ele diz da parede, não do passo, e sai uma vez por
    /// entrada (ver `Detalhe::avisado`).
    fn limpar_faixa(self) {
        self.s.aviso.try_update(|aviso| {
            if aviso.as_ref().is_some_and(|a| !aviso_da_abertura(&a.texto)) {
                *aviso = None;
            }
        });
        self.faixa.try_set(None);
    }

    /// Ao desligar o desenho, tira só o pedido (o contorno ou a frase do risco dentro de móvel). "Balcão criado." e a
    /// frase da peça são resultado, não pedido: ficam na faixa.
    fn tirar_pedido_do_desenho(self) {
        let pedido = self
            .faixa
            .try_with_untracked(|f| f.as_deref().is_some_and(movel::e_pedido_do_desenho))
            .unwrap_or(false);
        if pedido {
            self.tirar_faixa_do_desenho();
        }
    }

    /// Desliga o "Desenhar móvel" (o botão de novo e "Marcar ponto"): o pedido do contorno sai da faixa, e o
    /// "Móvel novo" aberto fecha (a prévia era dele).
    fn desligar_desenho(self) {
        self.desenhando.set(false);
        self.largar_traco();
        self.tirar_pedido_do_desenho();
        if self.movel_novo_aberto() {
            self.fechar();
        }
    }

    /// O botão "Desenhar móvel". Ligado, desliga. Desligado, só leitura avisa; com medida digitada no painel, recusa
    /// (`recusar`); senão desarma o ponto, fecha o painel aberto, liga e avisa o pedido do desenho (`pedido_do_desenho`,
    /// conforme a parede já tenha móvel).
    fn botao_desenhar(self, rolagem: &Cell<i32>) {
        folha::tirar_foco_dos_controles();
        self.mais.set(false);
        if self.desenhando.get_untracked() {
            self.desligar_desenho();
            return;
        }
        if abas::somente_leitura(self.ctx, self.id) {
            abas::avisar_folha(self.ctx, self.id, abas::SO_LEITURA.to_owned());
            return;
        }
        if self.tem_medida_digitada() {
            self.recusar(MSG_CONFIRME_PRIMEIRO, rolagem);
            return;
        }
        self.desarmar();
        self.fechar();
        self.desenhando.set(true);
        let tem = self.tem_movel_na_parede();
        // Só a caneta desenha quando "Desenhar com o dedo" está desligado (sem rastrear).
        let so_caneta = !self.s.dedo.get_untracked();
        self.avisar_do_desenho(movel::pedido_do_desenho(tem, so_caneta).to_owned());
    }

    /// Se a parede aberta tem móvel na face (`moveis_da_face` da face relida, não vazia). Face que não se lê, ou erro: `false`.
    fn tem_movel_na_parede(self) -> bool {
        let Some(face) = self.ler_face() else {
            return false;
        };
        abas::ler(self.ctx, self.id, |p, _| cm::moveis_da_face(p, &face))
            .and_then(Result::ok)
            .is_some_and(|moveis| !moveis.is_empty())
    }

    /// As ações do traço de uma leva da máquina (`Comecar`, `Tinta`, `Desistir`, `Terminar`); as outras são da câmera
    /// e do toque, e ficam com quem chama. Com o desenho desligado, nada aparece e nada se cria: o traço só se descarta.
    fn aplicar_tracado(self, tracado: &Tracado, acoes: &[Acao], rolagem: &Cell<i32>) {
        for acao in acoes {
            match acao {
                Acao::Comecar(ponto) => {
                    tracado.pontos.borrow_mut().clear();
                    // Um traço começa valendo só com o desenho ligado.
                    let vale = self.desenhando.get_untracked();
                    self.traco_vale.set(vale);
                    if vale {
                        tracado.pontos.borrow_mut().push(*ponto);
                        self.tinta.set(vec![*ponto]);
                    }
                }
                Acao::Tinta(novos) => {
                    if self.traco_vale.get_untracked() {
                        tracado.pontos.borrow_mut().extend(novos.iter().copied());
                        agendar_tinta(tracado, self.tinta, self.traco_vale);
                    }
                }
                Acao::Desistir => {
                    tracado.pontos.borrow_mut().clear();
                    self.largar_traco();
                }
                Acao::Terminar => {
                    let pontos = std::mem::take(&mut *tracado.pontos.borrow_mut());
                    let vale = self.traco_vale.get_untracked();
                    self.largar_traco();
                    if vale {
                        self.concluir_risco(pontos, rolagem);
                    }
                }
                Acao::Camera(_) | Acao::Toque(_) => {}
            }
        }
    }

    /// O traço acabado, com o desenho ligado. Nesta ordem: rabisco do tamanho de um toque, nada; só leitura, avisa;
    /// medida digitada no painel, recusa; o traço lido (`ler_risco`): uma reta põe a divisória ou a prateleira no móvel
    /// (`por_peca_no_movel`), um contorno abre o "Móvel novo" (com o palpite do tipo), do lado oposto à prévia.
    fn concluir_risco(self, pontos: Vec<Ponto>, rolagem: &Cell<i32>) {
        if movel::rabisco(&pontos) {
            return;
        }
        if abas::somente_leitura(self.ctx, self.id) {
            abas::avisar_folha(self.ctx, self.id, abas::SO_LEITURA.to_owned());
            return;
        }
        if self.tem_medida_digitada() {
            self.recusar_risco(MSG_CONFIRME_PRIMEIRO.to_owned(), rolagem);
            return;
        }
        let (camera, tela) = (self.camera.get_untracked(), self.tela.get_untracked());
        let traco = movel::traco_na_face(&pontos, camera, tela);
        let contorno = match cm::ler_risco(&traco) {
            Ok(Risco::Reta) => {
                self.por_peca_no_movel(traco, rolagem);
                return;
            }
            Ok(Risco::Contorno(retangulo)) => retangulo,
            Err(frase) => {
                self.recusar_risco(frase, rolagem);
                return;
            }
        };
        // A face é relida agora, do projeto: o painel vale para a parede que está na tela.
        let Some(face) = self.ler_face() else {
            return;
        };
        match abas::ler(self.ctx, self.id, |p, _| {
            PainelDoMovelNovo::novo(p, &face, contorno, js_sys::Date::now())
        }) {
            None => {}
            Some(Err(frase)) => self.recusar_risco(frase, rolagem),
            Some(Ok(novo)) => {
                self.tirar_faixa_do_desenho();
                let aberto = PainelDaVista::MovelNovo(novo);
                let posicao = self.lado_do_painel(&aberto, None, camera, tela);
                self.abrir_painel(aberto, posicao, rolagem);
            }
        }
    }

    /// O risco reto com o desenho ligado: põe a divisória (em pé) ou a prateleira (deitada) no vão do móvel que o
    /// contém (`croqui_movel::por_peca`), numa edição só, com um desfazer. Com o "Móvel novo" aberto, recusa e nada
    /// muda. Erro: a frase vai para a faixa, e o painel aberto continua. Certo: fecha o painel e a faixa diz a medida
    /// da peça (ou que ela foi criada, se não é achada na lista). As pendências do motor não vão para a faixa: ficam
    /// para o painel do móvel. O desenho continua ligado.
    fn por_peca_no_movel(self, traco: Vec<[f64; 2]>, rolagem: &Cell<i32>) {
        if self.movel_novo_aberto() {
            self.recusar_risco(movel::PRIMEIRO_O_NOVO.to_owned(), rolagem);
            return;
        }
        let Some(face) = self.ler_face() else {
            return;
        };
        let posta = match abas::editar(self.ctx, self.id, |p, _| {
            cm::por_peca(p, &face, &traco, &mut IdsAleatorios)
        }) {
            Ok(posta) => posta,
            Err(frase) => {
                self.recusar_risco(frase, rolagem);
                return;
            }
        };
        self.fechar();
        let peca = self
            .ler_face()
            .and_then(|depois| {
                abas::ler(self.ctx, self.id, |p, _| {
                    cm::pecas_do_movel(p, &depois, posta.movel)
                })
            })
            .and_then(Result::ok)
            .and_then(|pecas| pecas.into_iter().find(|peca| peca.peca == posta.peca));
        let frase = match (peca, posta.peca) {
            (Some(peca), _) => movel::frase_da_peca(&peca),
            (None, cm::IdDaPeca::Divisoria { .. }) => movel::DIVISORIA_CRIADA.to_owned(),
            (None, cm::IdDaPeca::Prateleira { .. }) => movel::PRATELEIRA_CRIADA.to_owned(),
        };
        self.avisar_do_desenho(frase);
    }

    /// "Criar" do "Móvel novo": com erro ou recusa da prévia, nada. Senão `criar_movel` dentro de uma edição, com o
    /// contorno (não a prévia) e o tipo do painel. Erro vai para o painel; certo fecha o painel, e a faixa diz o que
    /// foi criado (com os avisos do móvel). O desenho continua ligado, para riscar o próximo.
    fn confirmar_movel(self, painel: &PainelDoMovelNovo, rolagem: &Cell<i32>) {
        // Com a pergunta "Dividir em módulos?" na tela, "Criar" não cria um móvel só: é `criar_modulos` que cria.
        if painel.impede().is_some() || painel.dividindo.is_some() {
            return;
        }
        let Some(face) = self.ler_face() else {
            return self.fechar();
        };
        let (contorno, tipo) = (painel.contorno, painel.tipo);
        let criado = abas::editar(self.ctx, self.id, |p, _| {
            cm::criar_movel(p, &face, tipo, &contorno, &mut IdsAleatorios)
        });
        match criado {
            Err(motivo) => self.erro_no_painel(motivo, rolagem),
            Ok(criado) => {
                self.fechar();
                let avisos = match self.ler_face() {
                    Some(depois) => abas::ler(self.ctx, self.id, |p, _| {
                        cm::avisos(p, &depois, criado.movel)
                    })
                    .and_then(Result::ok)
                    .unwrap_or_default(),
                    None => Vec::new(),
                };
                let frase = movel::frase_do_criado(tipo, &avisos, criado.ambiente_da_parede);
                self.avisar_do_desenho(frase);
            }
        }
    }

    /// Um tipo escolhido na grade do "Móvel novo": refaz a prévia a partir do contorno, do lado em que o painel está.
    fn trocar_tipo(self, tipo: TipoDeMovel, rolagem: &Cell<i32>) {
        let atual = self.painel.with_untracked(|p| match p {
            Some((_, PainelDaVista::MovelNovo(m))) => Some(m.clone()),
            _ => None,
        });
        let (Some(atual), Some(face)) = (atual, self.ler_face()) else {
            return;
        };
        let agora = js_sys::Date::now();
        match abas::ler(self.ctx, self.id, |p, _| {
            atual.com_tipo(p, &face, tipo, agora)
        }) {
            None => {}
            Some(Err(motivo)) => self.erro_no_painel(motivo, rolagem),
            Some(Ok(novo)) => {
                let rev = self.rev.get_untracked();
                self.painel.set(Some((rev, PainelDaVista::MovelNovo(novo))));
            }
        }
    }

    /// Uma frase de recusa (decisões 11, 12 e 15). Com painel aberto, ela vai para dentro do painel, no lugar do aviso
    /// dele, e o miolo volta ao topo para ela estar à vista. Sem painel, vai para a faixa da folha.
    fn recusar(self, frase: &'static str, rolagem: &Cell<i32>) {
        let frase = self.frase_da_recusa(frase);
        if self.painel.with_untracked(Option::is_some) {
            self.recado.set(Some(frase));
            rolagem.set(0);
        } else {
            abas::avisar_folha(self.ctx, self.id, frase);
        }
    }

    /// A frase que uma recusa mostra: com a pergunta "Dividir em módulos?" na tela, é `MSG_COM_MODULOS` (a de antes
    /// não serve para ela); senão, a própria `frase`. Usada por `recusar` e `recusar_risco`.
    fn frase_da_recusa(self, frase: &str) -> String {
        if self.pergunta_de_dividir() {
            MSG_COM_MODULOS.to_owned()
        } else {
            frase.to_owned()
        }
    }

    /// Uma recusa do risco (`concluir_risco` e `por_peca_no_movel`). Com painel que mostra recado (porta, janela ou vão,
    /// pé-direito, ponto, "Móvel novo", móvel, divisória ou prateleira), a frase vai para o recado, e o miolo volta ao
    /// topo para ela estar à vista. Com a grade de tipos ou a explicação, o painel fecha e a frase vai para a faixa do
    /// desenho. Sem painel, também. Com a pergunta de dividir na tela, a frase é a dela (`frase_da_recusa`).
    fn recusar_risco(self, frase: String, rolagem: &Cell<i32>) {
        let frase = self.frase_da_recusa(&frase);
        let com_recado = self.painel.with_untracked(|p| {
            matches!(
                p,
                Some((
                    _,
                    PainelDaVista::Abertura(_)
                        | PainelDaVista::PeDireito(_)
                        | PainelDaVista::Ponto(_)
                        | PainelDaVista::MovelNovo(_)
                        | PainelDaVista::Movel(_)
                        | PainelDaVista::Peca(_)
                ))
            )
        });
        if com_recado {
            self.recado.set(Some(frase));
            rolagem.set(0);
            return;
        }
        self.fechar();
        self.avisar_do_desenho(frase);
    }

    /// Se algum painel da vista tem medida digitada (a que se perderia com um toque que troca o painel).
    fn tem_medida_digitada(self) -> bool {
        self.painel
            .with_untracked(|p| p.as_ref().is_some_and(|(_, aberto)| aberto.tem_digitado()))
    }

    /// "Salvar" da vista: com medida digitada em qualquer painel, não salva e o painel diz por quê. Senão, salva
    /// como a planta (`abas::salvar_id`).
    fn salvar(self, rolagem: &Cell<i32>) {
        if self.tem_medida_digitada() {
            self.recusar(MSG_ANTES_DE_SALVAR, rolagem);
            return;
        }
        // Com o "Móvel novo" aberto, a prévia e o desenho ficam (B): a prévia vai guardada para a vista que o salvar
        // monta de novo (ver `PreviaGuardada`). Sem ela, o desenho e a marcação desarmam, como antes.
        let aberta = self.painel.with_untracked(|p| match p {
            Some((rev, PainelDaVista::MovelNovo(painel))) => Some((*rev, painel.clone())),
            _ => None,
        });
        if let (Some((rev, painel)), Some(alvo)) = (aberta, self.alvo()) {
            self.largar_traco();
            self.s.previa_guardada.set(Some(PreviaGuardada {
                alvo,
                rev,
                painel,
                posicao: self.posicao.get_untracked(),
            }));
        } else {
            // Salva como a planta; a marcação armada não sobra na faixa depois de salvar.
            self.desarmar();
        }
        let _ = abas::salvar_id(self.ctx, self.id);
    }

    /// O "Mais": aberto, fecha. Com medida digitada, ou com o "Móvel novo" aberto (a prévia não se
    /// perde), recusa com a frase de sempre. Senão, fecha o painel aberto e abre o "Mais".
    fn tocar_mais(self, rolagem: &Cell<i32>) {
        if self.mais.get_untracked() {
            self.mais.set(false);
            return;
        }
        if self.tem_medida_digitada() || self.movel_novo_aberto() {
            self.recusar(MSG_CONFIRME_PRIMEIRO, rolagem);
            return;
        }
        self.fechar();
        self.mais.set(true);
    }

    /// Fecha o painel, sem aplicar nada. O recado vai com ele, e a prévia guardada pelo salvar também (ver
    /// `PreviaGuardada`).
    fn fechar(self) {
        self.recado.set(None);
        self.painel.set(None);
        self.s.previa_guardada.set(None);
    }

    /// Volta à planta: o painel, a câmera guardada, a parede aberta e a marcação de ponto vão embora. Com medida
    /// digitada, recusa com a frase no painel, e a vista continua (a seta, "Voltar para a planta" e "Ir para a
    /// planta" passam por aqui).
    fn voltar(self, rolagem: &Cell<i32>) {
        if self.tem_medida_digitada() {
            self.recusar(MSG_CONFIRME_PRIMEIRO, rolagem);
            return;
        }
        self.mais.set(false);
        // A passagem sai primeiro, com a vista ainda na tela: ela mede a vista e guarda a câmera dela.
        if let Some(alvo) = self.alvo() {
            let nivel = abas::ler(self.ctx, self.id, |p, _| {
                nivel_da_vista(p, self.s.nivel.get_untracked(), self.provisorio)
            })
            .unwrap_or(self.provisorio);
            super::passagem::pedir_volta(
                self.ctx,
                self.id,
                self.s,
                nivel,
                alvo,
                self.camera.get_untracked(),
            );
        }
        self.desarmar();
        self.recado.set(None);
        self.painel.set(None);
        self.s.camera_da_parede.set(None);
        self.s.previa_guardada.set(None);
        self.s.detalhe.set(None);
        // O aviso da abertura (as frases de "desta parede" e "nesta parede") não faz sentido na planta: sai da faixa.
        self.s.aviso.try_update(|aviso| {
            if aviso.as_ref().is_some_and(|a| aviso_da_abertura(&a.texto)) {
                *aviso = None;
            }
        });
    }

    /// O que o painel pede (teclado, campo, "Confirmar", "Cancelar", "Apagar", um tipo da grade). Qualquer uma delas
    /// tira o recado do painel. As outras ações não existem aqui. Com a pergunta "Dividir em módulos?" na tela, "−",
    /// "+", "Criar", um tipo da grade (refaz a pergunta, com o número escolhido) e "Cancelar" ou Esc (fecham a prévia,
    /// salvo nos 500 ms depois de um "−" ou "+") são as únicas que agem.
    fn executar(self, acao: AcaoDoPainel, rolagem: &Cell<i32>) {
        self.recado.set(None);
        // O segundo toque rápido de um toque duplo em "Voltar" (que fechou a pergunta de dividir) não age no painel
        // que voltou: senão cai no "Apagar" do rodapé normal, que apaga o móvel vazio sem pergunta.
        // O painel do ponto deixa passar um dígito (`tecla_passa_na_volta`): o do teclado físico sempre; o da tela, se o
        // toque caiu longe do toque da volta. Passou, o teclado físico vira `Tecla`, como antes.
        let tecla_passa = self.tecla_passa_na_volta(&acao);
        if !tecla_passa && self.volta_de_agora() {
            return;
        }
        let acao = match acao {
            AcaoDoPainel::TeclaFisica(tecla) => AcaoDoPainel::Tecla(tecla),
            outra => outra,
        };
        // Com a pergunta "Dividir em módulos?" (ou "Criar ao lado") na tela, só "−", "+", "Criar", um tipo da grade (no
        // "Móvel novo", que refaz a pergunta), "Voltar" (no móvel tocado; Esc também fecha a pergunta dele, como "Voltar")
        // e "Cancelar" ou Esc (no "Móvel novo") agem:
        // tecla, campo e Enter não fazem nada.
        if self.pergunta_de_dividir() || self.novo_dividindo() {
            match acao {
                AcaoDoPainel::MenosModulos => self.mudar_pergunta(|p| p.menos()),
                AcaoDoPainel::MaisModulos => self.mudar_pergunta(|p| p.mais()),
                AcaoDoPainel::CriarModulos => self.criar_modulos(rolagem),
                // A grade dos tipos continua na tela com a pergunta: trocar o tipo refaz a pergunta (`com_tipo`).
                AcaoDoPainel::TipoDeMovel(tipo) if self.novo_dividindo() => {
                    self.trocar_tipo(tipo, rolagem)
                }
                // No "Móvel novo" a pergunta não tem "Voltar": "Cancelar" e Esc fecham a prévia, como antes, salvo nos
                // 500 ms depois de um "−" ou "+" (um toque duplo cai no rodapé que subiu).
                AcaoDoPainel::Fechar if self.novo_dividindo() => {
                    if !self.novo_cancelar_cedo_demais() {
                        self.fechar();
                    }
                }
                AcaoDoPainel::Voltar | AcaoDoPainel::Fechar => {
                    self.mudar_movel(|m| m.fechar_modulos(js_sys::Date::now()))
                }
                _ => {}
            }
            return;
        }
        // Com a pergunta de "Apagar" de um móvel na tela, só a confirmação, "Voltar" e Esc agem: tecla, campo e
        // Enter não fazem nada.
        if self.pergunta_de_apagar() {
            match acao {
                AcaoDoPainel::ConfirmarApagar => self.apagar_movel_aberto(rolagem),
                AcaoDoPainel::Voltar | AcaoDoPainel::Fechar => self.mudar_movel(|m| {
                    m.apagando = false;
                    m.erro = None;
                }),
                _ => {}
            }
            return;
        }
        // Com a pergunta de "Tirar" de uma peça na tela, só a confirmação, "Voltar" e Esc agem (como a do móvel).
        if self.peca_perguntando() {
            match acao {
                AcaoDoPainel::ConfirmarApagar => self.tirar_peca_aberta(rolagem),
                AcaoDoPainel::Voltar | AcaoDoPainel::Fechar => self.mudar_peca(|p| {
                    p.perguntando = false;
                    p.erro = None;
                }),
                _ => {}
            }
            return;
        }
        // Com a pergunta "Tirar o caminho…" de um ponto na tela, só a confirmação, "Voltar" e Esc agem.
        if self.ponto_perguntando() {
            match acao {
                AcaoDoPainel::ConfirmarApagar => self.tirar_lado_do_ponto(rolagem),
                AcaoDoPainel::Voltar | AcaoDoPainel::Fechar => {
                    let toque = self.ultimo_toque.get_value();
                    self.mudar_ponto(|p| p.fechar_pergunta(js_sys::Date::now(), toque));
                    self.marcar_volta_do_ponto();
                }
                _ => {}
            }
            return;
        }
        match acao {
            AcaoDoPainel::Lado(lado) => {
                // Ligar ou desligar o caminho do número digitado não grava o número; os outros lados gravam antes.
                if self.rascunho_neste(lado) || self.guardar_trecho(rolagem) {
                    self.tocar_lado(lado, rolagem)
                }
            }
            AcaoDoPainel::Tecla(tecla) => self.tecla(tecla),
            AcaoDoPainel::Campo(i) => {
                if self.guardar_trecho(rolagem) {
                    self.escolher(i)
                }
            }
            AcaoDoPainel::Aplicar => {
                if self.guardar_trecho(rolagem) {
                    self.confirmar(rolagem)
                }
            }
            AcaoDoPainel::FazCurva(lado) => self.faz_curva(lado, rolagem),
            AcaoDoPainel::TirarCurva(lado) => self.tirar_curva_do_caminho(lado, rolagem),
            AcaoDoPainel::Vira(para) => self.vira_para(para, rolagem),
            AcaoDoPainel::Trecho(lado, indice) => self.abrir_trecho_do_ponto(lado, indice, rolagem),
            AcaoDoPainel::Fechar => self.fechar(),
            AcaoDoPainel::VerMovel => self.ver_movel(rolagem),
            AcaoDoPainel::VerPeca(peca) => self.ver_peca(peca, rolagem),
            AcaoDoPainel::Apagar if self.peca_aberta().is_some() => self.pedir_tirar_peca(rolagem),
            AcaoDoPainel::Apagar => match self.movel_aberto_id() {
                Some(_) => self.pedir_apagar_movel(rolagem),
                None => self.apagar_ponto(rolagem),
            },
            AcaoDoPainel::MarcarTipo(tipo) => self.marcar_tipo(tipo),
            AcaoDoPainel::TipoDeMovel(tipo) => self.trocar_tipo(tipo, rolagem),
            _ => {}
        }
    }

    /// A peça do painel aberto (o móvel dela e a peça), se o painel é de uma peça.
    fn peca_aberta(self) -> Option<(Id<Movel>, cm::IdDaPeca)> {
        self.painel.with_untracked(|p| match p {
            Some((_, PainelDaVista::Peca(q))) => Some((q.movel, q.peca)),
            _ => None,
        })
    }

    /// Se o painel aberto é uma peça com a pergunta de "Tirar" na tela.
    fn peca_perguntando(self) -> bool {
        self.painel
            .with_untracked(|p| matches!(p, Some((_, PainelDaVista::Peca(q))) if q.perguntando))
    }

    /// Muda o painel da peça aberto, se é uma peça (sem painel de peça, nada).
    fn mudar_peca(self, f: impl FnOnce(&mut PainelDaPeca)) {
        self.painel.update(|p| {
            if let Some((_, PainelDaVista::Peca(q))) = p {
                f(q);
            }
        });
    }

    /// Abre o painel de uma peça do móvel, sem medida digitada: do lado oposto ao centro da peça (ver `lado_do_painel`),
    /// ou do lado do toque `toque`, ou do lado padrão.
    fn abrir_peca(
        self,
        movel: Id<Movel>,
        peca: cm::IdDaPeca,
        toque: Option<Ponto>,
        camera: Camera,
        tela: Tela,
        rolagem: &Cell<i32>,
    ) {
        let Some(face) = self.ler_face() else {
            return;
        };
        let painel = abas::ler(self.ctx, self.id, |p, _| {
            PainelDaPeca::novo(p, &face, movel, peca)
        })
        .flatten();
        let Some(painel) = painel else {
            return;
        };
        let aberto = PainelDaVista::Peca(Box::new(painel));
        let posicao = self.lado_do_painel(&aberto, toque, camera, tela);
        self.abrir_painel(aberto, posicao, rolagem);
    }

    /// "Medidas do móvel" da peça: com medida digitada recusa; senão, abre o painel do móvel dela.
    fn ver_movel(self, rolagem: &Cell<i32>) {
        let Some((movel, _)) = self.peca_aberta() else {
            return;
        };
        if self.tem_medida_digitada() {
            return self.recusar(MSG_CONFIRME_PRIMEIRO, rolagem);
        }
        let Some(face) = self.ler_face() else {
            return;
        };
        let Some(estimados) = self
            .dados
            .with_untracked(|d| d.as_ref().map(|d| d.estimados))
        else {
            return;
        };
        let painel = abas::ler(self.ctx, self.id, |p, _| {
            PainelDoMovel::novo(p, &face, estimados, movel, None)
        })
        .flatten();
        let Some(painel) = painel else {
            return;
        };
        let aberto = PainelDaVista::Movel(Box::new(painel));
        let (camera, tela) = (self.camera.get_untracked(), self.tela.get_untracked());
        let posicao = self.lado_do_painel(&aberto, None, camera, tela);
        self.abrir_painel(aberto, posicao, rolagem);
    }

    /// "Ver" de uma peça que não cabe, no painel do móvel: com medida digitada recusa; senão, abre o painel dela.
    fn ver_peca(self, peca: cm::IdDaPeca, rolagem: &Cell<i32>) {
        let Some(movel) = self.movel_aberto_id() else {
            return;
        };
        if self.tem_medida_digitada() {
            return self.recusar(MSG_CONFIRME_PRIMEIRO, rolagem);
        }
        let (camera, tela) = (self.camera.get_untracked(), self.tela.get_untracked());
        self.abrir_peca(movel, peca, None, camera, tela, rolagem);
    }

    /// "Tirar" da peça: sem nada junto, tira na hora; com algo junto, abre a pergunta (`perguntando`).
    fn pedir_tirar_peca(self, rolagem: &Cell<i32>) {
        let com_junto = self
            .painel
            .with_untracked(|p| matches!(p, Some((_, PainelDaVista::Peca(q))) if !q.leva.nada()));
        if com_junto {
            self.mudar_peca(|p| {
                p.perguntando = true;
                p.erro = None;
            });
            rolagem.set(0);
        } else {
            self.tirar_peca_aberta(rolagem);
        }
    }

    /// Tira a peça aberta (`croqui_movel::tirar_peca` numa edição, com o que sai junto). Erro vai para o painel; certo
    /// fecha e a faixa diz `frase_da_tirada`, com o desfazer.
    fn tirar_peca_aberta(self, rolagem: &Cell<i32>) {
        let Some((movel, peca)) = self.peca_aberta() else {
            return;
        };
        let Some(face) = self.ler_face() else {
            return self.fechar();
        };
        let tirada = abas::editar(self.ctx, self.id, |p, _| {
            cm::tirar_peca(p, &face, movel, peca, &mut IdsAleatorios)
        });
        match tirada {
            Err(motivo) => self.erro_no_painel(motivo, rolagem),
            Ok(_) => {
                self.fechar();
                abas::avisar_folha(
                    self.ctx,
                    self.id,
                    peca_tocada::frase_da_tirada(peca).to_owned(),
                );
            }
        }
    }

    /// "Confirmar" da peça: sem mudar, fecha sem passo; senão corrige a medida numa edição. Erro fica no painel; certo
    /// fecha e a faixa diz `frase_da_peca` da peça relida.
    fn confirmar_peca(self, painel: &PainelDaPeca, rolagem: &Cell<i32>) {
        let livre = match painel.pedido() {
            Ok(None) => return self.fechar(),
            Ok(Some(livre)) => livre,
            Err(motivo) => return self.erro_no_painel(motivo, rolagem),
        };
        let Some(face) = self.ler_face() else {
            return self.fechar();
        };
        let (movel, peca) = (painel.movel, painel.peca);
        let corrigida = abas::editar(self.ctx, self.id, |p, _| {
            cm::corrigir_peca(p, &face, movel, peca, livre, &mut IdsAleatorios)
        });
        match corrigida {
            Err(motivo) => self.erro_no_painel(motivo, rolagem),
            Ok(_) => {
                self.fechar();
                let depois = self
                    .ler_face()
                    .and_then(|depois| {
                        abas::ler(self.ctx, self.id, |p, _| {
                            cm::pecas_do_movel(p, &depois, movel)
                        })
                    })
                    .and_then(Result::ok)
                    .and_then(|pecas| pecas.into_iter().find(|q| q.peca == peca));
                if let Some(q) = depois {
                    abas::avisar_folha(self.ctx, self.id, movel::frase_da_peca(&q));
                }
            }
        }
    }

    /// Se o painel aberto é um móvel tocado com a pergunta de "Apagar" na tela.
    fn pergunta_de_apagar(self) -> bool {
        self.painel
            .with_untracked(|p| matches!(p, Some((_, PainelDaVista::Movel(m))) if m.apagando))
    }

    /// Se o painel aberto é um móvel tocado com a pergunta "Dividir em módulos?" na tela.
    fn pergunta_de_dividir(self) -> bool {
        self.painel.with_untracked(
            |p| matches!(p, Some((_, PainelDaVista::Movel(m))) if m.dividindo.is_some()),
        )
    }

    /// Se o painel aberto acabou de voltar de uma pergunta: o móvel tocado, de "Dividir em módulos?"; o ponto, de
    /// "Tirar o caminho…" (ver `voltou_agora`).
    fn volta_de_agora(self) -> bool {
        let agora = js_sys::Date::now();
        self.painel.with_untracked(|p| match p {
            Some((_, PainelDaVista::Movel(m))) => m.voltou_agora(agora),
            Some((_, PainelDaVista::Ponto(q))) => q.voltou_agora(agora),
            _ => false,
        })
    }

    /// Se o painel aberto é um móvel tocado com alguma pergunta na tela (de apagar ou de dividir): o toque no móvel
    /// não faz nada então.
    fn movel_perguntando(self) -> bool {
        self.painel
            .with_untracked(|p| matches!(p, Some((_, PainelDaVista::Movel(m))) if m.perguntando()))
    }

    /// O móvel da peça do painel aberto, se a pergunta de "Tirar" dela está na tela.
    fn pergunta_de_tirar(self) -> Option<Id<Movel>> {
        self.painel.with_untracked(|p| match p {
            Some((_, PainelDaVista::Peca(q))) if q.perguntando => Some(q.movel),
            _ => None,
        })
    }

    /// Se o "Móvel novo" aberto tem a pergunta "Dividir em módulos?" na tela.
    fn novo_dividindo(self) -> bool {
        self.painel.with_untracked(
            |p| matches!(p, Some((_, PainelDaVista::MovelNovo(m))) if m.dividindo.is_some()),
        )
    }

    /// Muda a pergunta "Dividir em módulos?" do painel aberto (do móvel tocado ou do "Móvel novo") e tira o erro.
    fn mudar_pergunta(self, f: impl FnOnce(&mut crate::modulos_na_parede::PerguntaDeModulos)) {
        self.painel.update(|p| match p {
            Some((_, PainelDaVista::Movel(m))) => {
                if let Some(pergunta) = m.dividindo.as_mut() {
                    f(pergunta);
                    pergunta.marcar_toque(js_sys::Date::now());
                }
                m.erro = None;
            }
            Some((_, PainelDaVista::MovelNovo(n))) => {
                n.mudar_modulos(f, js_sys::Date::now());
            }
            _ => {}
        });
    }

    /// Se o "Móvel novo" aberto tem a pergunta na tela e "Cancelar" (ou Esc) toca menos de 500 ms depois do último "−"
    /// ou "+" (`PainelDoMovelNovo::cancelar_cedo_demais`): o segundo toque de um toque duplo não fecha a prévia.
    fn novo_cancelar_cedo_demais(self) -> bool {
        let agora = js_sys::Date::now();
        self.painel.with_untracked(
            |p| matches!(p, Some((_, PainelDaVista::MovelNovo(m))) if m.cancelar_cedo_demais(agora)),
        )
    }

    /// Muda o painel do móvel tocado aberto, se é ele (sem painel de móvel, nada).
    fn mudar_movel(self, f: impl FnOnce(&mut PainelDoMovel)) {
        self.painel.update(|p| {
            if let Some((_, PainelDaVista::Movel(m))) = p {
                f(m);
            }
        });
    }

    /// "Apagar" do móvel tocado: o móvel simples e sem bancada some na hora (com medida digitada ou não); o que não
    /// é simples ou tem bancada abre a pergunta (`apagando`), com a rolagem no topo para ela estar à vista.
    fn pedir_apagar_movel(self, rolagem: &Cell<i32>) {
        let sem_perguntar = self.painel.with_untracked(
            |p| matches!(p, Some((_, PainelDaVista::Movel(m))) if m.apaga_sem_perguntar()),
        );
        if sem_perguntar {
            self.apagar_movel_aberto(rolagem);
        } else {
            self.mudar_movel(|m| {
                m.apagando = true;
                m.erro = None;
            });
            rolagem.set(0);
        }
    }

    /// Apaga o móvel do painel aberto (`croqui_movel::apagar_movel` numa edição, com a face relida). Erro vai para o
    /// painel (a pergunta, se estava na tela, continua). Certo fecha o painel, e a faixa diz `frase_do_apagado`, com
    /// o desfazer.
    fn apagar_movel_aberto(self, rolagem: &Cell<i32>) {
        let Some((movel, nome)) = self.painel.with_untracked(|p| match p {
            Some((_, PainelDaVista::Movel(m))) => Some((m.id, m.nome.clone())),
            _ => None,
        }) else {
            return;
        };
        let Some(face) = self.ler_face() else {
            return self.fechar();
        };
        let apagado = abas::editar(self.ctx, self.id, |p, _| cm::apagar_movel(p, &face, movel));
        match apagado {
            Err(motivo) => self.erro_no_painel(motivo, rolagem),
            Ok(()) => {
                self.fechar();
                abas::avisar_folha(self.ctx, self.id, frase_do_apagado(&nome));
            }
        }
    }

    /// Uma tecla no campo ativo (da abertura, do pé-direito ou do ponto).
    fn tecla(self, tecla: TeclaDoValor) {
        self.painel.update(|p| match p {
            Some((_, PainelDaVista::Abertura(a))) => a.tecla(tecla),
            Some((_, PainelDaVista::PeDireito(pe))) => pe.tecla(tecla),
            Some((_, PainelDaVista::Ponto(q))) => q.tecla(tecla),
            Some((_, PainelDaVista::Movel(m))) => m.tecla(tecla),
            Some((_, PainelDaVista::Peca(q))) => q.tecla(tecla),
            _ => {}
        });
    }

    /// Dá o foco a um campo da abertura, do ponto ou do móvel. (Um toque na cota, com medida digitada, vai por `tocar`.)
    fn escolher(self, i: usize) {
        self.painel.update(|p| match p {
            Some((_, PainelDaVista::Abertura(a))) => a.escolher(i),
            Some((_, PainelDaVista::Ponto(q))) => q.escolher(i),
            Some((_, PainelDaVista::Movel(m))) => m.escolher(i),
            _ => {}
        });
    }

    /// Mostra o erro no painel aberto (o que foi digitado fica). A rolagem volta ao topo, para o erro estar à vista.
    fn erro_no_painel(self, texto: String, rolagem: &Cell<i32>) {
        rolagem.set(0);
        self.painel.update(|p| match p {
            Some((_, PainelDaVista::Abertura(a))) => a.erro = Some(texto),
            Some((_, PainelDaVista::PeDireito(pe))) => pe.erro = Some(texto),
            Some((_, PainelDaVista::Ponto(q))) => q.erro = Some(texto),
            Some((_, PainelDaVista::MovelNovo(m))) => m.erro = Some(texto),
            Some((_, PainelDaVista::Movel(m))) => m.erro = Some(texto),
            Some((_, PainelDaVista::Peca(q))) => q.erro = Some(texto),
            _ => {}
        });
    }

    /// O id do móvel do painel aberto, se o painel é de um móvel tocado.
    fn movel_aberto_id(self) -> Option<Id<Movel>> {
        self.painel.with_untracked(|p| match p {
            Some((_, PainelDaVista::Movel(m))) => Some(m.id),
            _ => None,
        })
    }

    /// "Confirmar" do móvel tocado: `pedido()` dá o erro (no painel), nada (fecha) ou a correção. A correção é
    /// `corrigir_movel` numa edição só, com a face relida: erro deixa o painel com a frase e nada muda; certo fecha
    /// e a faixa diz o nome e o primeiro aviso. As pendências devolvidas não vão para a faixa.
    fn confirmar_movel_tocado(self, m: &PainelDoMovel, rolagem: &Cell<i32>) {
        let (mudanca, canto) = match m.pedido() {
            Ok(PedidoDoMovel::Nada) => return self.fechar(),
            Ok(PedidoDoMovel::Corrigir { mudanca, canto }) => (mudanca, canto),
            Err(motivo) => return self.erro_no_painel(motivo, rolagem),
        };
        let Some(face) = self.ler_face() else {
            return self.fechar();
        };
        let movel = m.id;
        // Um móvel que passa da chapa e pode dividir pergunta em quantos módulos (M3b): a pergunta fica no painel.
        match abas::ler(self.ctx, self.id, |p, _| {
            cm::oferta_de_modulos(p, &face, movel, &mudanca, canto)
        }) {
            Some(Err(motivo)) => return self.erro_no_painel(motivo, rolagem),
            Some(Ok(Some(oferta))) => {
                self.mudar_movel(|m| m.perguntar_modulos(oferta, js_sys::Date::now()));
                rolagem.set(0);
                return;
            }
            Some(Ok(None)) | None => {}
        }
        let corrigido = abas::editar(self.ctx, self.id, |p, _| {
            cm::corrigir_movel(p, &face, movel, &mudanca, canto, &mut IdsAleatorios)
        });
        match corrigido {
            Err(motivo) => self.erro_no_painel(motivo, rolagem),
            Ok(_) => {
                self.fechar();
                let avisos = match self.ler_face() {
                    Some(depois) => {
                        abas::ler(self.ctx, self.id, |p, _| cm::avisos(p, &depois, movel))
                            .and_then(Result::ok)
                            .unwrap_or_default()
                    }
                    None => Vec::new(),
                };
                abas::avisar_folha(self.ctx, self.id, frase_do_corrigido(&m.nome, &avisos));
            }
        }
    }

    /// "Criar N módulos" da pergunta "Dividir em módulos?": se toca cedo demais depois de a pergunta abrir ou do
    /// último "−" ou "+" (o segundo toque de um toque duplo), nada. Senão, `dividir_movel` numa edição, com o pedido e a face
    /// relidos. Erro fica na pergunta; certo fecha, e a faixa diz `frase_dos_modulos` (ou `frase_dos_modulos_ao_lado`,
    /// quando o móvel já tem peças e a pergunta é "Criar ao lado"), com os avisos de todos os módulos.
    fn criar_modulos(self, rolagem: &Cell<i32>) {
        if self.novo_dividindo() {
            return self.criar_modulos_do_novo(rolagem);
        }
        let Some(PainelDaVista::Movel(m)) = self.painel.get_untracked().map(|(_, aberto)| aberto)
        else {
            return;
        };
        let Some(pergunta) = m.dividindo.as_ref() else {
            return;
        };
        if pergunta.cedo_demais(js_sys::Date::now()) {
            return;
        }
        let modulos = pergunta.modulos;
        let ao_lado = pergunta.oferta.ao_lado.is_some();
        let (mudanca, canto) = match m.pedido() {
            Ok(PedidoDoMovel::Corrigir { mudanca, canto }) => (mudanca, canto),
            Ok(PedidoDoMovel::Nada) => {
                return self.erro_no_painel(
                    "Esse móvel não se divide em módulos. Toque nele de novo.".to_owned(),
                    rolagem,
                );
            }
            Err(motivo) => return self.erro_no_painel(motivo, rolagem),
        };
        let Some(face) = self.ler_face() else {
            return self.fechar();
        };
        let movel = m.id;
        let dividido = abas::editar(self.ctx, self.id, |p, _| {
            cm::dividir_movel(
                p,
                &face,
                movel,
                &mudanca,
                canto,
                modulos,
                &mut IdsAleatorios,
            )
        });
        match dividido {
            Err(motivo) => self.erro_no_painel(motivo, rolagem),
            Ok(criados) => {
                self.fechar();
                let avisos: Vec<_> = match self.ler_face() {
                    Some(depois) => criados
                        .moveis
                        .iter()
                        .flat_map(|id| {
                            abas::ler(self.ctx, self.id, |p, _| cm::avisos(p, &depois, *id))
                                .and_then(Result::ok)
                                .unwrap_or_default()
                        })
                        .collect(),
                    None => Vec::new(),
                };
                let frase = if ao_lado {
                    frase_dos_modulos_ao_lado(&m.nome, modulos as usize, &avisos)
                } else {
                    frase_dos_modulos(&m.nome, criados.moveis.len(), &avisos)
                };
                abas::avisar_folha(self.ctx, self.id, frase);
            }
        }
    }

    /// "Criar N módulos" do "Móvel novo" com a pergunta na tela: se toca cedo demais depois de a pergunta abrir ou do
    /// último "−" ou "+", nada. Senão `criar_modulos` do `croqui_movel`, numa edição, com o contorno, o tipo e a face
    /// relida. Erro fica no painel; certo fecha o painel, e a faixa do desenho diz `frase_dos_modulos_novos`, com os
    /// avisos de todos os módulos. O desenho continua ligado.
    fn criar_modulos_do_novo(self, rolagem: &Cell<i32>) {
        let Some(PainelDaVista::MovelNovo(novo)) =
            self.painel.get_untracked().map(|(_, aberto)| aberto)
        else {
            return;
        };
        let Some(pergunta) = novo.dividindo.as_ref() else {
            return;
        };
        if pergunta.cedo_demais(js_sys::Date::now()) {
            return;
        }
        let (modulos, contorno, tipo) = (pergunta.modulos, novo.contorno, novo.tipo);
        let Some(face) = self.ler_face() else {
            return self.fechar();
        };
        let criado = abas::editar(self.ctx, self.id, |p, _| {
            cm::criar_modulos(p, &face, tipo, &contorno, modulos, &mut IdsAleatorios)
        });
        match criado {
            Err(motivo) => self.erro_no_painel(motivo, rolagem),
            Ok(criado) => {
                self.fechar();
                let avisos: Vec<_> = match self.ler_face() {
                    Some(depois) => criado
                        .criados
                        .moveis
                        .iter()
                        .flat_map(|id| {
                            abas::ler(self.ctx, self.id, |p, _| cm::avisos(p, &depois, *id))
                                .and_then(Result::ok)
                                .unwrap_or_default()
                        })
                        .collect(),
                    None => Vec::new(),
                };
                let frase = movel::frase_dos_modulos_novos(
                    tipo,
                    criado.criados.moveis.len(),
                    &avisos,
                    criado.ambiente_da_parede,
                );
                self.avisar_do_desenho(frase);
            }
        }
    }

    /// Abre o painel de um móvel tocado, lido do projeto na face. Sem o móvel na face, nada.
    fn abrir_movel(
        self,
        movel: Id<Movel>,
        campo: Option<CampoDoMovel>,
        ponto: Ponto,
        camera: Camera,
        tela: Tela,
        rolagem: &Cell<i32>,
    ) {
        let Some(face) = self.ler_face() else {
            return;
        };
        let estimados = self
            .dados
            .with_untracked(|d| d.as_ref().map(|d| d.estimados));
        let Some(estimados) = estimados else {
            return;
        };
        let painel = abas::ler(self.ctx, self.id, |p, _| {
            PainelDoMovel::novo(p, &face, estimados, movel, campo)
        })
        .flatten();
        let Some(painel) = painel else {
            return;
        };
        let aberto = PainelDaVista::Movel(Box::new(painel));
        let posicao = self.lado_do_painel(&aberto, Some(ponto), camera, tela);
        self.abrir_painel(aberto, posicao, rolagem);
    }

    /// Abre `painel` sobre a revisão atual, do lado `posicao`, com o miolo no topo.
    fn abrir_painel(self, painel: PainelDaVista, posicao: PosicaoDoPainel, rolagem: &Cell<i32>) {
        self.s.previa_guardada.set(None);
        self.recado.set(None);
        self.painel.set(Some((self.rev.get_untracked(), painel)));
        self.posicao.set(posicao);
        rolagem.set(0);
    }

    /// O centro do móvel na tela, para o painel sair do lado oposto a ele. `None` se o móvel não está na face.
    fn centro_do_movel(self, id: Id<Movel>, camera: Camera, tela: Tela) -> Option<Ponto> {
        self.dados.with_untracked(|d| {
            let mv = d.as_ref()?.moveis.iter().find(|x| x.movel == id)?;
            Some(camera.para_tela(
                PontoPlanta::novo(mv.distancia + mv.largura / 2.0, mv.base + mv.altura / 2.0),
                tela,
            ))
        })
    }

    /// O centro da peça na tela, para o painel da peça sair do lado oposto a ela. `None` se a peça não está desenhada
    /// (peça que não cabe, aberta pelo "Ver").
    fn centro_da_peca(
        self,
        movel: Id<Movel>,
        peca: cm::IdDaPeca,
        camera: Camera,
        tela: Tela,
    ) -> Option<Ponto> {
        self.dados.with_untracked(|d| {
            let n = d
                .as_ref()?
                .pecas
                .pecas
                .iter()
                .find(|n| n.movel == movel && n.peca.peca == peca)?;
            Some(camera.para_tela(
                PontoPlanta::novo((n.peca.x0 + n.peca.x1) / 2.0, (n.peca.z0 + n.peca.z1) / 2.0),
                tela,
            ))
        })
    }

    /// De que lado o painel aparece. Numa porta, janela ou vão, sai do centro dela; num ponto, do x dele e da altura
    /// (ou do meio do pé-direito, sem altura), para o painel não cobrir o ponto; nos outros, vale o toque. Sem toque
    /// (o contador ou a primeira falta abriram a medida), o painel fica à direita.
    fn lado_do_painel(
        self,
        painel: &PainelDaVista,
        toque: Option<Ponto>,
        camera: Camera,
        tela: Tela,
    ) -> PosicaoDoPainel {
        let lugar = match painel {
            // Tocar na cota do trecho não pode pôr o painel sobre a abertura: o lado sai do centro dela.
            PainelDaVista::Abertura(a) => self
                .dados
                .with_untracked(|d| {
                    let ab = d.as_ref()?.face.aberturas.iter().find(|ab| ab.id == a.id)?;
                    Some(camera.para_tela(
                        PontoPlanta::novo(
                            ab.distancia + ab.largura / 2.0,
                            ab.peitoril + ab.altura / 2.0,
                        ),
                        tela,
                    ))
                })
                .or(toque),
            // O móvel tocado sai do lado oposto ao centro dele (como o "Móvel novo" e a prévia). A peça sai do lado
            // oposto ao centro dela (a peça desenhada); se ela não está desenhada (não cabe, aberta pelo "Ver"), ao
            // centro do móvel dela; sem nenhum, ao toque. O painel não cobre a peça.
            PainelDaVista::Movel(m) => self.centro_do_movel(m.id, camera, tela).or(toque),
            PainelDaVista::Peca(p) => self
                .centro_da_peca(p.movel, p.peca, camera, tela)
                .or_else(|| self.centro_do_movel(p.movel, camera, tela))
                .or(toque),
            // O "Móvel novo" sai do lado oposto ao centro da prévia, para não cobrir o móvel que se vai criar.
            PainelDaVista::MovelNovo(m) => {
                let r = m.previa.retangulo;
                Some(camera.para_tela(
                    PontoPlanta::novo((r.x0 + r.x1) / 2.0, (r.z0 + r.z1) / 2.0),
                    tela,
                ))
            }
            // Ponto gravado com altura: o painel sai da altura dele (a da face, pelo `id`). Sem altura, ou ponto
            // novo, do meio do pé-direito.
            PainelDaVista::Ponto(p) => {
                let medida = self.dados.with_untracked(|d| {
                    let d = d.as_ref()?;
                    let altura =
                        p.id.and_then(|id| d.face.pontos.iter().find(|q| q.id == id))
                            .and_then(|q| q.altura)
                            .filter(|h| h.is_finite());
                    Some((d.face.pe_direito, altura))
                });
                match (p.x_mostrado(), medida) {
                    (Some(x), Some((pe, altura))) => {
                        let y = altura.unwrap_or(pe / 2.0);
                        Some(camera.para_tela(PontoPlanta::novo(x, y), tela))
                    }
                    _ => toque,
                }
            }
            _ => toque,
        };
        match lugar {
            Some(lugar) => ct::posicao_do_painel(lugar, tela),
            None => PosicaoDoPainel {
                esquerda: false,
                em_cima: false,
            },
        }
    }

    /// "Confirmar" de um ponto: pede ao `croqui` o que o painel mostra. Sem mudança, fecha. Distância de ponto novo
    /// não confirmada: só avisa, e o painel fica. Inserir e alterar fecham e avisam o vão, se o ponto cair nele.
    fn confirmar_ponto(self, ponto: &PainelDoPonto, rolagem: &Cell<i32>) {
        let pedido = match ponto.pedido() {
            Ok(pedido) => pedido,
            Err(motivo) => return self.erro_no_painel(motivo, rolagem),
        };
        match pedido {
            PedidoDoPonto::Nada => self.fechar(),
            PedidoDoPonto::FaltaConfirmar => {
                rolagem.set(0);
                self.painel.update(|p| {
                    if let Some((_, PainelDaVista::Ponto(x))) = p {
                        x.aviso = Some(CONFIRME_A_DISTANCIA.to_owned());
                    }
                });
            }
            PedidoDoPonto::Inserir {
                distancia,
                canto,
                altura,
            } => {
                let Some(alvo) = self.alvo() else {
                    return self.fechar();
                };
                let escolhido = self.s.nivel.get_untracked();
                // O tipo é o do painel (o do botão pode já ter sido trocado): o `croqui` grava o que a tela mostra.
                let tipo = ponto.tipo;
                let cano = ponto.cano.clone();
                let resultado = abas::editar(self.ctx, self.id, |p, _| {
                    let nivel = nivel_da_vista(p, escolhido, self.provisorio);
                    elevacao::inserir_ponto_com_cano(
                        p, nivel, &alvo, tipo, distancia, canto, altura, &cano,
                    )
                });
                match resultado {
                    Err(motivo) => self.erro_no_painel(motivo, rolagem),
                    Ok(id) => {
                        self.fechar();
                        self.avisar_do_vao(id);
                    }
                }
            }
            PedidoDoPonto::Alterar(mudanca) => {
                let (Some(alvo), Some(id)) = (self.alvo(), ponto.id) else {
                    return self.fechar();
                };
                let escolhido = self.s.nivel.get_untracked();
                let resultado = abas::editar(self.ctx, self.id, |p, _| {
                    let nivel = nivel_da_vista(p, escolhido, self.provisorio);
                    elevacao::alterar_ponto(p, nivel, &alvo, id, &mudanca).map(|r| ((), r))
                });
                match resultado {
                    Err(motivo) => self.erro_no_painel(motivo, rolagem),
                    Ok(()) => {
                        self.fechar();
                        self.avisar_do_vao(id);
                    }
                }
            }
        }
    }

    /// O id do ponto do painel aberto, quando ele tem a pergunta "Tirar o caminho…" na tela, e se a pergunta abriu há
    /// menos de 500 ms. `None` sem essa pergunta.
    fn pergunta_do_ponto(self, agora_ms: f64) -> Option<(Option<Id<modelo::Ponto>>, bool)> {
        self.painel.with_untracked(|p| match p {
            Some((_, PainelDaVista::Ponto(q))) if q.tirando.is_some() => {
                Some((q.id, q.pergunta_recem_aberta(agora_ms)))
            }
            _ => None,
        })
    }

    /// Se o painel aberto é de um ponto com a pergunta "Tirar o caminho…" na tela.
    fn ponto_perguntando(self) -> bool {
        self.painel.with_untracked(
            |p| matches!(p, Some((_, PainelDaVista::Ponto(q))) if q.tirando.is_some()),
        )
    }

    /// Muda o painel do ponto aberto, se for um ponto.
    fn mudar_ponto(self, f: impl FnOnce(&mut PainelDoPonto)) {
        self.painel.update(|p| {
            if let Some((_, PainelDaVista::Ponto(q))) = p {
                f(q);
            }
        });
    }

    /// Um toque num lado da grade do ponto. Ponto novo: o painel muda e a tela só redesenha. Ponto gravado: grava a
    /// lista nova; ou pergunta antes de desligar um caminho com curvas (o painel já mostra a pergunta).
    fn tocar_lado(self, lado: LadoDoTrecho, rolagem: &Cell<i32>) {
        let mut toque = None;
        self.painel.update(|p| {
            if let Some((_, PainelDaVista::Ponto(q))) = p {
                toque = Some(q.tocar_lado(lado));
            }
        });
        match toque {
            Some(ToqueNoLado::Gravar(lista)) => {
                self.gravar_cano(lista, rolagem);
            }
            Some(ToqueNoLado::Pergunta) => {
                rolagem.set(0);
                self.mudar_ponto(|p| p.marcar_pergunta(js_sys::Date::now()));
            }
            Some(ToqueNoLado::NoPainel) | None => {}
        }
    }

    /// Se uma tecla de dígito passa pela proteção de volta do painel do ponto: o teclado físico (`TeclaFisica`) sempre;
    /// o da tela (`Tecla`), só se `tecla_da_tela_age` com o último toque. Outro painel ou outra ação: `false`.
    fn tecla_passa_na_volta(self, acao: &AcaoDoPainel) -> bool {
        let agora = js_sys::Date::now();
        let toque = self.ultimo_toque.get_value();
        self.painel.with_untracked(|p| match (p, acao) {
            (Some((_, PainelDaVista::Ponto(_))), AcaoDoPainel::TeclaFisica(_)) => true,
            (Some((_, PainelDaVista::Ponto(q))), AcaoDoPainel::Tecla(_)) => {
                q.tecla_da_tela_age(agora, toque)
            }
            _ => false,
        })
    }

    /// Marca a volta no painel do ponto que fica: agora, e de novo num `set_timeout` de zero, depois de a tela se
    /// refazer. Assim, com a tela lenta, o segundo toque de um toque duplo que chega depois de 500 ms ainda cai na
    /// proteção. A segunda marca só vale se o painel ainda é do mesmo ponto. `update_untracked`: a volta não
    /// redesenha a tela por si. Chame por último, depois de `mudar_ponto` (que redesenha).
    fn marcar_volta_do_ponto(self) {
        // O toque é lido uma vez, e as duas marcas usam o mesmo (na segunda, o último toque pode já ser outro).
        let toque = self.ultimo_toque.get_value();
        let id = self.painel.with_untracked(|p| match p {
            Some((_, PainelDaVista::Ponto(q))) => q.id,
            _ => None,
        });
        self.painel.update_untracked(|p| {
            if let Some((_, PainelDaVista::Ponto(q))) = p {
                q.marcar_volta(js_sys::Date::now(), toque);
            }
        });
        leptos::prelude::set_timeout(
            move || {
                // `try_`: o painel pode já ter sido descartado (a vista saiu), e `update_untracked` derrubaria o app.
                let _ = self.painel.try_update_untracked(|p| match p {
                    Some((_, PainelDaVista::Ponto(q))) if q.id == id => {
                        q.marcar_volta(js_sys::Date::now(), toque)
                    }
                    _ => {}
                });
            },
            std::time::Duration::ZERO,
        );
    }

    /// "Tirar" da pergunta: grava a lista sem o caminho do lado perguntado. Marca a volta depois de gravar (gravou
    /// ou não): o segundo toque rápido não cai em "Fechar" nem em "Confirmar".
    fn tirar_lado_do_ponto(self, rolagem: &Cell<i32>) {
        let lista = self.painel.with_untracked(|p| match p {
            Some((_, PainelDaVista::Ponto(q))) => q.tirar(),
            _ => None,
        });
        if let Some(lista) = lista {
            self.gravar_cano(lista, rolagem);
        }
        self.marcar_volta_do_ponto();
    }

    /// Grava a lista de caminhos do ponto gravado. Erro: a mensagem no painel. Certo: relê a face e o painel
    /// continua com a revisão nova (como `confirmar_abertura`), sem voltar a rolagem ao topo; se o ponto não
    /// está mais na face, fecha.
    /// Devolve `true` se gravou e o painel do ponto continua aberto (com a revisão nova); `false` se deu erro (a
    /// mensagem já está no painel) ou se o painel fechou.
    fn gravar_cano(self, lista: Vec<CaminhoNaFace>, rolagem: &Cell<i32>) -> bool {
        let id = self.painel.with_untracked(|p| match p {
            Some((_, PainelDaVista::Ponto(q))) => q.id,
            _ => None,
        });
        let (Some(alvo), Some(id)) = (self.alvo(), id) else {
            return false;
        };
        let escolhido = self.s.nivel.get_untracked();
        let resultado = abas::editar(self.ctx, self.id, |p, _| {
            let nivel = nivel_da_vista(p, escolhido, self.provisorio);
            elevacao::definir_cano_do_ponto(p, nivel, &alvo, id, &lista).map(|r| ((), r))
        });
        match resultado {
            Err(motivo) => {
                self.erro_no_painel(motivo, rolagem);
                false
            }
            Ok(()) => {
                let Some(face) = self.ler_face() else {
                    self.fechar();
                    return false;
                };
                let atual = self.painel.with_untracked(|p| match p {
                    Some((_, PainelDaVista::Ponto(q))) => Some(q.clone()),
                    _ => None,
                });
                let Some(mut seguinte) = atual else {
                    return false;
                };
                if seguinte.depois_do_cano(&face) {
                    // A revisão é a nova (o `croqui` acabou de mudar): o painel vale para ela.
                    self.painel.set(Some((
                        self.rev.get_untracked(),
                        PainelDaVista::Ponto(seguinte),
                    )));
                    true
                } else {
                    self.fechar();
                    false
                }
            }
        }
    }

    /// Se o trecho aberto do painel do ponto é o do caminho `lado` e a medida dele foi digitada.
    fn rascunho_neste(self, lado: LadoDoTrecho) -> bool {
        self.painel.with_untracked(
            |p| matches!(p, Some((_, PainelDaVista::Ponto(q))) if q.rascunho_de() == Some(lado)),
        )
    }

    /// Antes de agir no painel do ponto, grava o número aberto (`fechar_trecho`). `true` para seguir: sem número a
    /// gravar, ou gravado e o painel continua. Número inválido: a frase fica ao lado dele, a rolagem leva o trecho à
    /// vista, e `false`.
    fn guardar_trecho(self, rolagem: &Cell<i32>) -> bool {
        let mut fechado = None;
        self.painel.update(|p| {
            if let Some((_, PainelDaVista::Ponto(q))) = p {
                fechado = Some(q.fechar_trecho());
            }
        });
        match fechado {
            None | Some(Ok(None)) => true,
            Some(Ok(Some(lista))) => self.gravar_cano(lista, rolagem),
            Some(Err(_)) => {
                self.rolar_ate_o_trecho();
                false
            }
        }
    }

    /// "Faz curva" de um caminho: grava o número aberto antes; depois abre (ou fecha) a escolha do lado. O painel
    /// que fica marca a volta, para o segundo toque rápido não cair em nada que apareceu embaixo do dedo.
    fn faz_curva(self, lado: LadoDoTrecho, rolagem: &Cell<i32>) {
        if !self.guardar_trecho(rolagem) {
            return;
        }
        self.mudar_ponto(|p| p.tocar_faz_curva(lado));
        self.marcar_volta_do_ponto();
        let aberta = self.painel.with_untracked(
            |p| matches!(p, Some((_, PainelDaVista::Ponto(q))) if q.virando.is_some()),
        );
        if aberta {
            self.rolar_ate_a_escolha();
        }
    }

    /// "Tirar curva" de um caminho: tira a última curva e marca a volta no painel que fica. Só se descarta o número do
    /// trecho que perde a medida (o penúltimo); o número digitado de outro trecho entra na mesma gravação.
    fn tirar_curva_do_caminho(self, lado: LadoDoTrecho, rolagem: &Cell<i32>) {
        let mut resultado = None;
        self.painel.update(|p| {
            if let Some((_, PainelDaVista::Ponto(q))) = p {
                resultado = Some(q.tirar_curva_com_o_digitado(lado));
            }
        });
        match resultado {
            Some(Ok(Some(lista))) => {
                self.gravar_cano(lista, rolagem);
            }
            Some(Err(_)) => {
                self.rolar_ate_o_trecho();
                return;
            }
            _ => {}
        }
        self.marcar_volta_do_ponto();
    }

    /// Um lado da escolha "Vira para:": grava a curva nova (o último trecho sem medida) e, gravado, abre a medida do
    /// trecho que ficou sem medida, com o teclado. Marca a volta; a tela rola o trecho à vista.
    fn vira_para(self, para: LadoDoTrecho, rolagem: &Cell<i32>) {
        if !self.guardar_trecho(rolagem) {
            return;
        }
        let virado = self.painel.with_untracked(|p| match p {
            Some((_, PainelDaVista::Ponto(q))) => q.virar(para),
            _ => None,
        });
        let Some((lista, lado, indice)) = virado else {
            return;
        };
        if !self.gravar_cano(lista, rolagem) {
            return;
        }
        self.mudar_ponto(|p| p.abrir_trecho(lado, indice));
        self.marcar_volta_do_ponto();
        self.rolar_ate_o_trecho();
    }

    /// Abre a medida do trecho `indice` do caminho `lado`. Com outro trecho aberto, grava o número dele antes; o
    /// mesmo trecho, já aberto, não faz nada (o digitado fica).
    fn abrir_trecho_do_ponto(self, lado: LadoDoTrecho, indice: usize, rolagem: &Cell<i32>) {
        let ja_aberto = self.painel.with_untracked(|p| {
            matches!(p, Some((_, PainelDaVista::Ponto(q)))
                if q.trecho.as_ref().is_some_and(|t| t.lado == lado && t.indice == indice))
        });
        if !ja_aberto && !self.guardar_trecho(rolagem) {
            return;
        }
        self.mudar_ponto(|p| p.abrir_trecho(lado, indice));
        if !ja_aberto {
            self.marcar_volta_do_ponto();
        }
        self.rolar_ate_o_trecho();
    }

    /// Depois de abrir um trecho, a tela se refaz (no próximo tique): rola só o miolo do painel, o mínimo para o
    /// `.caminho-do-lado` do trecho ficar inteiro à vista; se ele não cabe, o `.trecho-em-edicao`; se nem esse cabe, o
    /// topo dele. A rolagem guardada segue pelo evento `scroll` do miolo.
    fn rolar_ate_o_trecho(self) {
        self.rolar_ate(".trecho-em-edicao", true);
    }

    /// A linha "Vira para:" aberta: rola o mínimo para ela ficar à vista (se já está, a rolagem não muda).
    fn rolar_ate_a_escolha(self) {
        self.rolar_ate(".vira-para", false);
    }

    /// Rola o miolo do painel, depois de a tela se refazer (no próximo tique), o mínimo para o `seletor` ficar à vista;
    /// se ele não cabe, o topo dele. Com `pelo_caminho`, o alvo é o `.caminho-do-lado` dele, se couber no miolo.
    fn rolar_ate(self, seletor: &'static str, pelo_caminho: bool) {
        leptos::prelude::set_timeout(
            move || {
                let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
                    return;
                };
                let Some(trecho) = doc.query_selector(seletor).ok().flatten() else {
                    return;
                };
                let Some(miolo) = trecho.closest(".painel-miolo").ok().flatten() else {
                    return;
                };
                let altura = f64::from(miolo.client_height());
                // Com `pelo_caminho`, o caminho do trecho fica inteiro à vista, se cabe no miolo; senão, o trecho.
                let caminho = if pelo_caminho {
                    trecho.closest(".caminho-do-lado").ok().flatten()
                } else {
                    None
                };
                let alvo = match caminho {
                    Some(c) if c.get_bounding_client_rect().height() <= altura => c,
                    _ => trecho,
                };
                let (rm, rt) = (
                    miolo.get_bounding_client_rect(),
                    alvo.get_bounding_client_rect(),
                );
                let atual = f64::from(miolo.scroll_top());
                let topo = rt.top() - rm.top() + atual;
                let base = rt.bottom() - rm.top() + atual;
                let novo = if rt.top() < rm.top() {
                    topo
                } else if rt.bottom() > rm.bottom() {
                    (base - altura).min(topo)
                } else {
                    atual
                };
                miolo.set_scroll_top(novo.round().max(0.0) as i32);
            },
            std::time::Duration::ZERO,
        );
    }

    /// A faixa diz de que vão o ponto acabou de cair (`frase_do_vao` da face relida), se cair em algum.
    fn avisar_do_vao(self, id: Id<modelo::Ponto>) {
        let frase = self.ler_face().and_then(|face| frase_do_vao(&face, id));
        if let Some(frase) = frase {
            abas::avisar_folha(self.ctx, self.id, frase.to_owned());
        }
    }

    /// "Apagar" do ponto gravado no painel: o `croqui` tira o ponto; o painel fecha e a faixa diz como desfazer.
    fn apagar_ponto(self, rolagem: &Cell<i32>) {
        let id = self.painel.with_untracked(|p| match p {
            Some((_, PainelDaVista::Ponto(q))) => q.id,
            _ => None,
        });
        let Some(id) = id else {
            return;
        };
        let resultado = abas::editar(self.ctx, self.id, |p, _| {
            elevacao::apagar_ponto(p, id).map(|r| ((), r))
        });
        match resultado {
            Err(motivo) => self.erro_no_painel(motivo, rolagem),
            Ok(()) => {
                self.fechar();
                abas::avisar_folha(self.ctx, self.id, MSG_APAGADO.to_owned());
            }
        }
    }

    /// Um tipo escolhido na grade: fica armado, a grade fecha e a faixa pede o toque na parede.
    fn marcar_tipo(self, tipo: TipoDePonto) {
        self.armado.set(Some(tipo));
        self.fechar();
        abas::avisar_folha(self.ctx, self.id, MSG_MARCAR.to_owned());
    }

    /// O botão "Marcar ponto" (ou o tipo armado, com "×"). Tira o foco. Armado, desarma, e um ponto novo que ainda
    /// não foi gravado fecha, a não ser que tenha medida digitada (fica, e o "Confirmar" ainda o cria). Desarmado,
    /// só leitura avisa; com medida digitada no painel, recusa (`recusar`) e não abre a grade; com a grade aberta,
    /// fecha; senão, abre a grade.
    fn botao_de_marcar(self, rolagem: &Cell<i32>) {
        folha::tirar_foco_dos_controles();
        self.mais.set(false);
        // Com o "Desenhar móvel" ligado, ele desliga primeiro (e fecha a prévia); os dois nunca ficam ligados juntos.
        if self.desenhando.get_untracked() {
            self.desligar_desenho();
        }
        if self.armado.get_untracked().is_some() {
            self.desarmar();
            let novo = self.painel.with_untracked(
                |p| matches!(p, Some((_, PainelDaVista::Ponto(q))) if q.id.is_none()),
            );
            if novo && !self.tem_medida_digitada() {
                self.fechar();
            }
            return;
        }
        if abas::somente_leitura(self.ctx, self.id) {
            abas::avisar_folha(self.ctx, self.id, abas::SO_LEITURA.to_owned());
            return;
        }
        // Medida digitada no painel não se perde para abrir a grade (como no contador).
        if self.tem_medida_digitada() {
            self.recusar(MSG_CONFIRME_PRIMEIRO, rolagem);
            return;
        }
        let grade_aberta = self
            .painel
            .with_untracked(|p| matches!(p, Some((_, PainelDaVista::Tipos))));
        if grade_aberta {
            self.fechar();
        } else {
            self.abrir_painel(
                PainelDaVista::Tipos,
                PosicaoDoPainel {
                    esquerda: false,
                    em_cima: false,
                },
                rolagem,
            );
        }
    }

    /// O botão "Faltam N medidas": abre a primeira que falta (aberturas, pontos sem altura, pé-direito), sem
    /// confirmar nada antes e sem emendar na seguinte. Tira o foco. Em só leitura, avisa; com medida digitada no
    /// painel, recusa (`recusar`) para confirmar ou cancelar antes.
    fn abrir_a_primeira_falta(self, rolagem: &Cell<i32>) {
        folha::tirar_foco_dos_controles();
        if abas::somente_leitura(self.ctx, self.id) {
            abas::avisar_folha(self.ctx, self.id, abas::SO_LEITURA.to_owned());
            return;
        }
        if self.tem_medida_digitada() {
            self.recusar(MSG_CONFIRME_PRIMEIRO, rolagem);
            return;
        }
        let (camera, tela) = (self.camera.get_untracked(), self.tela.get_untracked());
        let proxima = self.dados.with_untracked(|d| {
            let d = d.as_ref()?;
            let falta = *faltas(&d.face, d.estimados).first()?;
            match falta {
                Falta::Abertura(id) => medir::abrir(
                    ToqueNaVista::Abertura { id, campo: None },
                    &d.face,
                    d.estimados,
                ),
                Falta::Ponto(id) => {
                    PainelDoPonto::existente(id, &d.face, d.estimados).map(PainelDaVista::Ponto)
                }
                Falta::PeDireito => medir::abrir(ToqueNaVista::PeDireito, &d.face, d.estimados),
            }
        });
        if let Some(painel) = proxima {
            let posicao = self.lado_do_painel(&painel, None, camera, tela);
            self.abrir_painel(painel, posicao, rolagem);
        }
    }

    /// "Confirmar": pede ao `croqui` o que o painel mostra.
    fn confirmar(self, rolagem: &Cell<i32>) {
        let Some((_, aberto)) = self.painel.get_untracked() else {
            return;
        };
        match aberto {
            PainelDaVista::Abertura(a) => self.confirmar_abertura(&a, rolagem),
            PainelDaVista::PeDireito(pe) => self.confirmar_pe_direito(&pe, rolagem),
            PainelDaVista::Ponto(ponto) => self.confirmar_ponto(&ponto, rolagem),
            PainelDaVista::MovelNovo(novo) => self.confirmar_movel(&novo, rolagem),
            PainelDaVista::Movel(m) => self.confirmar_movel_tocado(&m, rolagem),
            PainelDaVista::Peca(p) => self.confirmar_peca(&p, rolagem),
            PainelDaVista::Tipos | PainelDaVista::Explicacao { .. } => {}
        }
    }

    /// "Confirmar" de uma porta, janela ou vão. Aplicada, o painel fica aberto (com as marcas que sobraram) se a
    /// abertura ainda tem "a definir"; senão, fecha.
    fn confirmar_abertura(self, a: &PainelDaAbertura, rolagem: &Cell<i32>) {
        let pedido = match a.pedido() {
            Ok(pedido) => pedido,
            Err(motivo) => return self.erro_no_painel(motivo, rolagem),
        };
        match pedido {
            Pedido::Nada => self.fechar(),
            Pedido::Faltam => {
                rolagem.set(0);
                self.painel.update(|p| {
                    if let Some((_, PainelDaVista::Abertura(x))) = p {
                        let falta = x.falta();
                        x.aviso = frase_do_que_falta(&falta);
                    }
                })
            }
            Pedido::Aplicar { mudanca, modo } => {
                let Some(alvo) = self.alvo() else {
                    return self.fechar();
                };
                let escolhido = self.s.nivel.get_untracked();
                let id = a.id;
                let resultado = abas::editar(self.ctx, self.id, |p, _| {
                    let nivel = nivel_da_vista(p, escolhido, self.provisorio);
                    elevacao::definir_abertura_com(p, nivel, &alvo, id, &mudanca, modo)
                        .map(|r| ((), r))
                });
                match resultado {
                    Err(motivo) => self.erro_no_painel(motivo, rolagem),
                    Ok(()) => match self.ler_face() {
                        None => self.fechar(),
                        Some(face) => {
                            let mut seguinte = a.clone();
                            if seguinte.depois_de_aplicar(&face) {
                                self.fechar();
                            } else {
                                // A revisão é a nova (o `croqui` acabou de mudar): o painel vale para ela.
                                self.painel.set(Some((
                                    self.rev.get_untracked(),
                                    PainelDaVista::Abertura(seguinte),
                                )));
                                rolagem.set(0);
                            }
                        }
                    },
                }
            }
        }
    }

    /// "Confirmar" do pé-direito do cômodo. Sem mudança, só fecha; com uma, o `croqui` ajusta as paredes e a
    /// faixa conta o que aconteceu.
    fn confirmar_pe_direito(self, pe: &PainelDoPeDireito, rolagem: &Cell<i32>) {
        let valor = match pe.pedido() {
            Ok(Some(valor)) => valor,
            Ok(None) => return self.fechar(),
            Err(motivo) => return self.erro_no_painel(motivo, rolagem),
        };
        let Some(alvo) = self.alvo() else {
            return self.fechar();
        };
        let antes = self
            .dados
            .with_untracked(|d| d.as_ref().map(|d| d.face.clone()));
        let escolhido = self.s.nivel.get_untracked();
        let resultado = abas::editar(self.ctx, self.id, |p, _| {
            let nivel = nivel_da_vista(p, escolhido, self.provisorio);
            elevacao::definir_pe_direito(p, nivel, &alvo, valor)
        });
        match resultado {
            Err(motivo) => self.erro_no_painel(motivo, rolagem),
            Ok(feito) => {
                self.fechar();
                if let (Some(antes), Some(depois)) = (antes, self.ler_face()) {
                    let frase = frase_do_pe_direito(&antes, &depois, valor, feito);
                    abas::avisar_folha(self.ctx, self.id, frase);
                }
            }
        }
    }

    /// Um toque curto na vista. Só com leitura, nada abre. Senão, o que foi tocado abre o painel dele, trocando o
    /// que estava aberto: um ponto (`PainelDoPonto::existente`); com um tipo armado, um ponto novo no x tocado (sem
    /// armado, o toque na parede é o de sempre); a cota ou o corpo de uma abertura (`medir_parede`). O vazio fecha o
    /// painel, a não ser que ele tenha medida digitada ou seja o "Móvel novo"; o corpo de um móvel, com o "Móvel novo"
    /// aberto, não faz nada. Com medida digitada, nenhum toque troca o painel: é o que
    /// `toque_com_digitado` decide (foco na própria abertura, nada, ou a recusa).
    fn tocar(self, ponto: Ponto, rolagem: &Cell<i32>) {
        if abas::somente_leitura(self.ctx, self.id) {
            abas::avisar_folha(self.ctx, self.id, abas::SO_LEITURA.to_owned());
            return;
        }
        let (camera, tela) = (self.camera.get_untracked(), self.tela.get_untracked());
        let armado = self.armado.get_untracked();
        let digitado = self.tem_medida_digitada();
        // A decisão sai do empréstimo do projeto como um valor; o aviso e a troca do painel vêm depois.
        let pergunta = self.pergunta_do_ponto(js_sys::Date::now());
        let resposta = self.dados.with_untracked(|d| {
            let Some(d) = d.as_ref() else {
                return Resposta::Nada;
            };
            let na_vista = vista::cotas_na_vista(&d.cotas, camera, tela);
            let pontos = vista::pontos_na_vista(&d.face, camera, tela);
            // As cotas do móvel aberto, refeitas com a câmera (o que o projeto grava, não o que se digita).
            let cotas_do = self
                .movel_aberto_id()
                .and_then(|id| d.moveis.iter().find(|m| m.movel == id))
                .map(|m| cotas_do_movel(m, &d.face, d.estimados, camera, tela))
                .unwrap_or_default();
            // A cota da peça aberta (se há painel de peça): o centro do texto, para o toque disputar com as outras.
            let cota_da_peca = self
                .peca_aberta()
                .and_then(|(movel, peca)| {
                    d.pecas
                        .pecas
                        .iter()
                        .find(|n| n.movel == movel && n.peca.peca == peca)
                })
                .and_then(|n| peca_tocada::cota_da_peca(&n.peca, camera, tela))
                .map(|c| c.texto);
            let na = NaVista {
                cotas: &d.cotas,
                cotas_na_vista: &na_vista,
                pontos: &pontos,
                moveis: &d.moveis,
                cotas_do_movel: &cotas_do,
                pecas: &d.pecas.pecas,
                cota_da_peca,
                camera,
                tela,
            };
            // Com a pergunta "Tirar o caminho…" na tela, nos 500 ms depois de abrir nenhum toque na vista age: o painel
            // encolhe e o segundo toque rápido em "Cima" cai na parede.
            if matches!(pergunta, Some((_, true))) {
                return Resposta::Fica;
            }
            let Some(alvo) = alvo_do_toque(&d.face, &na, ponto, armado.is_some()) else {
                return Resposta::Nada;
            };
            // Com a pergunta na tela, tocar no próprio ponto não faz nada (como no móvel e na peça).
            if matches!((pergunta, alvo), (Some((Some(aberto), _)), AlvoDoToque::Ponto(id)) if aberto == id) {
                return Resposta::Fica;
            }
            match alvo {
                // Um móvel: o do painel aberto dá só o foco (na cota) ou nada (no corpo); outro, abre o dele (sem
                // medida digitada); com medida digitada, recusa.
                AlvoDoToque::Movel { movel, campo } => {
                    // Com o "Móvel novo" aberto, o corpo de um móvel não faz nada (um toque esbarrado não troca a prévia).
                    if campo.is_none() && self.movel_novo_aberto() {
                        Resposta::Fica
                    } else if self.pergunta_de_tirar() == Some(movel) {
                        // Com a pergunta de "Tirar" da peça dele na tela, o toque no móvel (corpo ou cota) não faz nada.
                        Resposta::Fica
                    } else if self.movel_aberto_id() == Some(movel) {
                        // Com a pergunta de "Apagar" ou de "Dividir em módulos?" na tela, o painel do móvel está
                        // escondido: nada muda nele.
                        if self.movel_perguntando() {
                            Resposta::Fica
                        } else {
                            campo.map_or(Resposta::Fica, Resposta::FocoNoMovel)
                        }
                    } else if digitado {
                        Resposta::Ocupado
                    } else {
                        Resposta::AbrirMovel { movel, campo }
                    }
                }
                // A cota da peça só existe com o painel dela aberto: nada muda.
                AlvoDoToque::CotaDaPeca => Resposta::Fica,
                // Com o "Móvel novo" aberto, ou na peça do painel aberto: nada. Com a pergunta de "Apagar" ou de "Dividir em
                // módulos?" na tela e o painel do próprio móvel aberto (escondido por ela), também nada: a pergunta não
                // some com um toque numa peça dele. Com medida digitada: recusa. Senão, abre o painel da peça, do lado
                // oposto ao centro dela.
                AlvoDoToque::Peca { movel, peca } => {
                    if self.movel_novo_aberto()
                        || self.peca_aberta() == Some((movel, peca))
                        || (self.movel_perguntando() && self.movel_aberto_id() == Some(movel))
                        || self.pergunta_de_tirar() == Some(movel)
                    {
                        Resposta::Fica
                    } else if digitado {
                        Resposta::Ocupado
                    } else {
                        Resposta::AbrirPeca { movel, peca }
                    }
                }
                // Com medida digitada, nem um ponto gravado nem um novo troca o painel (a medida se perderia).
                AlvoDoToque::Ponto(_) | AlvoDoToque::Novo { .. } if digitado => Resposta::Ocupado,
                AlvoDoToque::Vista(toque) if digitado => self.toque_com_digitado(toque),
                AlvoDoToque::Ponto(id) => PainelDoPonto::existente(id, &d.face, d.estimados)
                    .map_or(Resposta::Nada, |p| {
                        Resposta::Abrir(Box::new(PainelDaVista::Ponto(p)))
                    }),
                AlvoDoToque::Novo { x } => match armado {
                    Some(tipo) => Resposta::Abrir(Box::new(PainelDaVista::Ponto(
                        PainelDoPonto::novo(tipo, x, &d.face, d.estimados),
                    ))),
                    None => Resposta::Nada,
                },
                AlvoDoToque::Vista(toque) => medir::abrir(toque, &d.face, d.estimados)
                    .map_or(Resposta::Nada, |painel| Resposta::Abrir(Box::new(painel))),
            }
        });
        match resposta {
            // O vazio fecha o painel, a não ser que haja medida digitada (ela se perderia) ou que seja o "Móvel novo".
            // Com o "Móvel novo" aberto, o vazio e o corpo de um móvel não fazem nada; ponto, cota, porta e janela
            // trocam o painel. Salvar mantém a prévia; Voltar para a planta, Desfazer e Cancelar a fecham. Calado com
            // medida digitada.
            Resposta::Nada => {
                if !digitado && !self.movel_novo_aberto() {
                    self.fechar();
                }
            }
            Resposta::Ocupado => self.recusar(MSG_CONFIRME_PRIMEIRO, rolagem),
            // O foco vai para o campo tocado; o recado (se houver) sai, como em qualquer campo do painel.
            Resposta::Foco(campo) => {
                self.recado.set(None);
                self.painel.update(|p| {
                    if let Some((_, PainelDaVista::Abertura(a))) = p {
                        a.escolher_campo(campo);
                    }
                });
            }
            Resposta::FocoNoMovel(campo) => {
                self.recado.set(None);
                self.painel.update(|p| {
                    if let Some((_, PainelDaVista::Movel(m))) = p {
                        m.escolher_campo(campo);
                    }
                });
            }
            Resposta::Fica => {}
            Resposta::AbrirMovel { movel, campo } => {
                self.abrir_movel(movel, campo, ponto, camera, tela, rolagem);
            }
            Resposta::AbrirPeca { movel, peca } => {
                self.abrir_peca(movel, peca, Some(ponto), camera, tela, rolagem);
            }
            Resposta::Abrir(painel) => {
                let posicao = self.lado_do_painel(&painel, Some(ponto), camera, tela);
                self.abrir_painel(*painel, posicao, rolagem);
            }
        }
    }

    /// Um toque na vista com medida digitada (decisão 14). Numa cota da própria abertura aberta, o foco vai para o
    /// campo dela, sem perder nada; no corpo dela (sem campo) ou no pé-direito com o painel do pé-direito aberto, nada
    /// acontece; qualquer outro toque é recusado (`Ocupado`).
    fn toque_com_digitado(self, toque: ToqueNaVista) -> Resposta {
        self.painel.with_untracked(|p| match (toque, p) {
            (
                ToqueNaVista::Abertura {
                    id,
                    campo: Some(campo),
                },
                Some((_, PainelDaVista::Abertura(a))),
            ) if a.id == id => Resposta::Foco(campo),
            (ToqueNaVista::Abertura { id, campo: None }, Some((_, PainelDaVista::Abertura(a))))
                if a.id == id =>
            {
                Resposta::Nada
            }
            (ToqueNaVista::PeDireito, Some((_, PainelDaVista::PeDireito(_)))) => Resposta::Nada,
            _ => Resposta::Ocupado,
        })
    }
}

/// A parede vista de frente, no lugar da folha (ver `ProjetoAberto`). Só existe com um detalhe aberto.
#[component]
pub(super) fn VistaDaParede(ctx: Ctx, id: u64) -> impl IntoView {
    let Some(s) = abas::sinais_do_croqui(ctx, id) else {
        return view! { <p class="aviso">"Este projeto não está aberto."</p> }.into_any();
    };
    let rev = abas::revisao_da_aba(ctx, id).unwrap_or_else(|| RwSignal::new(0));
    let provisorio = Id::<Nivel>::novo();
    let tela = RwSignal::new(Tela {
        largura: 1000.0,
        altura: 500.0,
    });
    let camera = RwSignal::new(Camera {
        centro: PontoPlanta::novo(0.0, 0.0),
        px_por_mm: 0.1,
    });
    let dados = RwSignal::new(None::<Dados>);
    // A pessoa mexeu na câmera (um gesto): daí em diante a tela, ao mudar de tamanho, não a reenquadra.
    let movida = RwSignal::new(false);
    let ativos = Rc::new(RefCell::new(BTreeSet::<i32>::new()));
    let medida = Rc::new(Cell::new(None::<Medida>));
    let entrada = Rc::new(RefCell::new(Entrada::nova(false)));
    let folha_ref = NodeRef::<leptos::svg::Svg>::new();
    // O tipo armado para marcar pontos (P3). Vive só nesta vista: trocar de aba ou sair dela o desarma.
    let armado = RwSignal::new(None::<TipoDePonto>);
    // O recado de recusa que o painel mostra (decisões 11, 12 e 15); sem painel aberto, a faixa é que fala.
    let recado = RwSignal::new(None::<String>);
    // O último aviso do desenho de móvel que a faixa pode ainda ter (ver `Vista::faixa`).
    let faixa = RwSignal::new(None::<String>);
    // "Desenhar móvel" (M3a-1, M3a-2): ligado, a caneta (e o dedo) riscam o contorno ou a reta do móvel. O traço em curso e a
    // tinta dele ficam aqui; a máquina de gestos (`entrada`) só diz o que chegou.
    let desenhando = RwSignal::new(false);
    let tinta = RwSignal::new(Vec::<Ponto>::new());
    let traco_vale = RwSignal::new(false);
    let tracado = Tracado {
        pontos: Rc::new(RefCell::new(Vec::new())),
        pendente: Rc::new(Cell::new(false)),
    };

    // O painel da parede (no máximo um): o que ele mostra, o lado em que aparece e a rolagem do miolo.
    let painel = RwSignal::new(None::<(u64, PainelDaVista)>);
    let posicao = RwSignal::new(PosicaoDoPainel {
        esquerda: false,
        em_cima: false,
    });
    // "Salvar" com o "Móvel novo" aberto (B): a vista que o salvar montou de novo põe a prévia de volta, na mesma
    // posição e com o desenho ligado, se é da mesma parede e da mesma revisão. Senão, ela se descarta.
    if let Some(guardada) = s.previa_guardada.try_update(Option::take).flatten() {
        let mesma_parede = s
            .detalhe
            .with_untracked(|d| d.as_ref().is_some_and(|d| d.alvo == guardada.alvo));
        if mesma_parede && guardada.rev == rev.get_untracked() {
            painel.set(Some((
                guardada.rev,
                PainelDaVista::MovelNovo(guardada.painel),
            )));
            posicao.set(guardada.posicao);
            desenhando.set(true);
        }
    }
    // "Desfazer" com o "Móvel novo" aberto só tira a prévia (A): a barra liga o botão e o nome por este sinal.
    let previa =
        Memo::new(move |_| painel.with(|p| matches!(p, Some((_, PainelDaVista::MovelNovo(_))))));
    let rolagem = Rc::new(Cell::new(0_i32));
    // O estado da câmera quando cada contato encostou (a chave é o `pointer_id`): a câmera, `movida` e a câmera
    // guardada. Um toque (que não mexe na câmera) as devolve a este contato, para um dedo que treme não mudar a vista
    // nem uma caneta que toca com o dedo apoiado.
    let inicio = Rc::new(RefCell::new(HashMap::<
        i32,
        (Camera, bool, Option<(AlvoDaFace, Camera)>),
    >::new()));
    let ultimo_toque = StoredValue::new(None::<(f64, f64)>);
    // O "Mais" (da barra de baixo no celular, do cabeçalho no tablet): ver `Vista::tocar_mais`.
    let mais = RwSignal::new(false);
    let vista_do_painel = Vista {
        ctx,
        id,
        s,
        rev,
        dados,
        camera,
        tela,
        painel,
        posicao,
        provisorio,
        armado,
        recado,
        faixa,
        desenhando,
        tinta,
        traco_vale,
        mais,
        ultimo_toque,
    };
    // O que o painel e a vista pedem: uma ação do painel (com a rolagem do miolo), e um toque na vista.
    let executar: Quando = {
        let rolagem = Rc::clone(&rolagem);
        Rc::new(move |acao: AcaoDoPainel| vista_do_painel.executar(acao, &rolagem))
    };
    let tocar: Rc<dyn Fn(Ponto)> = {
        let rolagem = Rc::clone(&rolagem);
        Rc::new(move |ponto: Ponto| vista_do_painel.tocar(ponto, &rolagem))
    };
    let voltar: Rc<dyn Fn()> = {
        let rolagem = Rc::clone(&rolagem);
        Rc::new(move || vista_do_painel.voltar(&rolagem))
    };
    let executar = StoredValue::new_local(executar);
    let voltar = StoredValue::new_local(voltar);
    let salvar: Rc<dyn Fn()> = {
        let rolagem = Rc::clone(&rolagem);
        Rc::new(move || vista_do_painel.salvar(&rolagem))
    };
    let salvar = StoredValue::new_local(salvar);
    let rolagem_guardada = StoredValue::new_local(Rc::clone(&rolagem));
    // Ao sair da vista (salvar, trocar de aba), a marcação armada e o desenho desarmam, e a faixa que os pedia some.
    on_cleanup(move || vista_do_painel.desarmar());

    // O tamanho da vista: medido a cada mudança da caixa (menos no meio de um gesto), como a folha.
    let observador = {
        let entrada = Rc::clone(&entrada);
        let chamada = Closure::<dyn FnMut(Array)>::new(move |_entradas: Array| {
            if entrada.borrow().em_gesto() {
                return;
            }
            if let Some(el) = folha_ref.get_untracked() {
                folha::medir_elemento(tela, &el);
            }
        });
        StoredValue::new_local(
            ResizeObserver::new(chamada.as_ref().unchecked_ref())
                .ok()
                .map(|observador| (observador, chamada)),
        )
    };
    on_cleanup(move || {
        if let Some((observador, _chamada)) = observador.try_update_value(Option::take).flatten() {
            observador.disconnect();
        }
    });
    Effect::new(move |_| {
        if let Some(el) = folha_ref.get_untracked() {
            folha::medir_elemento(tela, &el);
            observador.with_value(|guardado| {
                if let Some((observador, _)) = guardado {
                    observador.observe(&el);
                }
            });
        }
    });

    // A face: relida quando o projeto muda (`rev`) ou a parede muda de lado (`detalhe`). Só a câmera não a refaz.
    // Ao abrir e ao trocar de lado, a câmera enquadra a face e, se a largura é palpite, a faixa avisa.
    Effect::new(move |_| {
        let _ = rev.get();
        let Some(detalhe) = s.detalhe.get() else {
            return;
        };
        let antes = dados.with_untracked(|d| d.as_ref().map(|d| d.alvo));
        let escolhido = s.nivel.get_untracked();
        match ler_dados(ctx, id, detalhe.alvo, escolhido, provisorio) {
            // O projeto ainda não abriu: nada a mostrar ainda.
            None => {}
            // A parede saiu do desenho: a vista volta à planta, e a faixa diz por quê.
            Some(Err(_)) => {
                s.camera_da_parede.set(None);
                s.detalhe.set(None);
                abas::avisar_folha(ctx, id, MSG_SAIU.to_owned());
            }
            Some(Ok(novos)) => {
                let trocou = antes != Some(novos.alvo);
                let alvo = novos.alvo;
                let medidas = match alvo {
                    AlvoDaFace::Solta { .. } => Some(MSG_SOLTA),
                    AlvoDaFace::Aresta { .. } if novos.estimados.largura => Some(MSG_ESTIMADA),
                    AlvoDaFace::Aresta { .. } => None,
                };
                // O aviso da abertura: a medida e, se há, a frase dos móveis encostados que a vista não mostra.
                let mensagem = mensagem_da_abertura(medidas, novos.encostados.as_deref());
                dados.set(Some(novos));
                if trocou {
                    // Parede nova sem aviso da abertura: tira da faixa o da parede de antes (medida ou encostados).
                    if mensagem.is_none() {
                        s.aviso.update(|aviso| {
                            if aviso.as_ref().is_some_and(|a| aviso_da_abertura(&a.texto)) {
                                *aviso = None;
                            }
                        });
                    }
                    // A câmera que a pessoa deixou nesta parede volta (a vista foi montada de novo); senão, enquadra.
                    match s
                        .camera_da_parede
                        .get_untracked()
                        .filter(|(a, _)| *a == alvo)
                    {
                        Some((_, guardada)) => {
                            camera.set(guardada);
                            movida.set(true);
                        }
                        None => enquadrar(camera, movida, dados, tela.get_untracked()),
                    }
                    // O aviso sai uma vez por entrada (ver `Detalhe::avisado`).
                    let ja_avisou = s
                        .detalhe
                        .with_untracked(|d| d.as_ref().is_some_and(|d| d.avisado));
                    if let Some(texto) = mensagem.filter(|_| !ja_avisou) {
                        abas::avisar_folha(ctx, id, texto);
                        s.detalhe.update_untracked(|d| {
                            if let Some(d) = d {
                                d.avisado = true;
                            }
                        });
                    }
                }
                // Sem medida estimada ou solta a dizer (a largura foi refeita, "Refazer" de uma medida), a faixa tira o
                // aviso das medidas que ficou. O dos móveis encostados fica.
                if medidas.is_none() {
                    s.aviso.update(|aviso| {
                        if aviso.as_ref().is_some_and(|a| aviso_das_medidas(&a.texto)) {
                            *aviso = None;
                        }
                    });
                }
            }
        }
    });

    // Mudou o projeto por outro caminho (desfazer, recuperação, outra aba): o painel aberto sobre a revisão antiga
    // fecha. Aplicar pelo próprio painel atualiza a revisão do painel antes deste efeito rodar.
    Effect::new(move |_| {
        let atual = rev.get();
        if painel.with_untracked(|p| p.as_ref().is_some_and(|(r, _)| *r != atual)) {
            painel.set(None);
            recado.set(None);
        }
    });

    // Qualquer painel da vista que abrir fecha o "Mais" (ver `Vista::tocar_mais`).
    Effect::new(move |_| {
        if painel.with(Option::is_some) {
            mais.set(false);
        }
    });

    // A falha do aparelho aparece aqui também (a folha a mostra, uma vez por erro).
    Effect::new(move |_| folha::avisar_falha_do_aparelho(ctx, id));

    // Mudou o tamanho da vista sem a pessoa ter mexido na câmera: enquadra de novo.
    Effect::new(move |_| {
        let agora = tela.get();
        if !movida.get_untracked() && dados.with_untracked(Option::is_some) {
            enquadrar(camera, movida, dados, agora);
        }
    });

    // A câmera de agora, para a passagem da ida saber onde chegar. Este efeito vem depois dos que enquadram, então
    // lê a câmera já enquadrada (ver `CroquiSinais::camera_da_vista`).
    Effect::new(move |_| {
        let _ = tela.get();
        let carregada = dados.with(Option::is_some);
        let atual = camera.get();
        if carregada {
            s.camera_da_vista.set(Some(atual));
        }
    });
    // Sai a vista: a câmera dela não vale mais. (Uma vista nova só é montada depois de esta sair.)
    on_cleanup(move || {
        s.camera_da_vista.try_set(None);
    });

    // Teclado físico: com um painel aberto, dígitos, vírgula, Backspace, Enter e Esc (ver `ct::tecla_do_teclado`).
    // A explicação só responde a Esc. Sem painel, só o Esc tem efeito: desarma a marcação de ponto e desliga o
    // desenho. A folha da
    // planta não está montada enquanto esta vista está, então só este ouvinte existe.
    let vista_teclado = vista_do_painel;
    let teclado_ouvinte = {
        let executar = executar.get_value();
        leptos::prelude::window_event_listener(leptos::ev::keydown, move |ev: KeyboardEvent| {
            let Some(so_esc) = painel.with_untracked(|p| {
                p.as_ref()
                    .map(|(_, aberto)| matches!(aberto, PainelDaVista::Explicacao { .. }))
            }) else {
                let sem_modificador = !(ev.ctrl_key() || ev.meta_key() || ev.alt_key());
                let marcando = armado.with_untracked(Option::is_some) || desenhando.get_untracked();
                if sem_modificador && ev.key() == "Escape" {
                    if marcando {
                        vista_teclado.desarmar();
                    }
                    mais.set(false);
                }
                return;
            };
            // Com Ctrl, Cmd ou Alt a tecla é do navegador ou do sistema.
            if ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
                return;
            }
            // Com o foco num botão, seletor ou campo, o Enter é do controle (ele age), não do painel.
            let no_controle = ev
                .target()
                .and_then(|alvo| alvo.dyn_into::<Element>().ok())
                .is_some_and(|el| ct::tecla_e_do_controle(&ev.key(), &el.tag_name()));
            if no_controle {
                return;
            }
            let Some(acao) = ct::tecla_do_teclado(&ev.key()) else {
                return;
            };
            if so_esc && !matches!(acao, ct::AcaoDoTeclado::Cancelar) {
                return;
            }
            // Enter e Esc segurados mandam repetição: ela não confirma a medida seguinte nem fecha o painel que acabou de
            // voltar (`volta_de_agora`).
            if ev.repeat()
                && matches!(
                    acao,
                    ct::AcaoDoTeclado::Aplicar | ct::AcaoDoTeclado::Cancelar
                )
            {
                ev.prevent_default();
                return;
            }
            ev.prevent_default();
            match acao {
                ct::AcaoDoTeclado::Valor(tecla) => executar(AcaoDoPainel::TeclaFisica(tecla)),
                ct::AcaoDoTeclado::Aplicar => executar(AcaoDoPainel::Aplicar),
                ct::AcaoDoTeclado::Cancelar => executar(AcaoDoPainel::Fechar),
            }
        })
    };
    on_cleanup(move || teclado_ouvinte.remove());

    // O último toque na tela, em captura no `window` (antes de qualquer controle): a volta do ponto o guarda, e o
    // dígito da tela o compara com o toque da volta. Sai com a vista (como o ouvinte do teclado acima).
    let ouvinte_de_toque = {
        let ultimo = ultimo_toque;
        let chamada = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            ultimo.set_value(Some((f64::from(ev.client_x()), f64::from(ev.client_y()))));
        });
        if let Some(janela) = web_sys::window() {
            let _ = janela.add_event_listener_with_callback_and_bool(
                "pointerdown",
                chamada.as_ref().unchecked_ref(),
                true,
            );
        }
        StoredValue::new_local(Some(chamada))
    };
    on_cleanup(move || {
        if let Some(chamada) = ouvinte_de_toque.try_update_value(Option::take).flatten()
            && let Some(janela) = web_sys::window()
        {
            let _ = janela.remove_event_listener_with_callback_and_bool(
                "pointerdown",
                chamada.as_ref().unchecked_ref(),
                true,
            );
        }
    });

    // Os gestos: a mesma máquina da folha. Um dedo arrasta e dois ampliam; com "Desenhar móvel" ligado, a caneta e o
    // dedo riscam (o traço vai a `Tracado`, ver `aplicar_tracado`), e a caneta toca (abre o que foi tocado).
    // Efeito: "dedo desenha" segue o botão e a aba ("Desenhar com o dedo"). Com a caneta encostada, o dedo não risca
    // (decisão 1 do Fable: como na planta).
    {
        let entrada = Rc::clone(&entrada);
        Effect::new(move |_| {
            let ligado = desenhando.get() && s.dedo.get();
            entrada.borrow_mut().definir_dedo_desenha(ligado);
        });
    }
    let ao_pressionar = {
        let entrada = Rc::clone(&entrada);
        let ativos = Rc::clone(&ativos);
        let medida = Rc::clone(&medida);
        let inicio = Rc::clone(&inicio);
        let tracado = tracado.clone();
        let rolagem = Rc::clone(&rolagem);
        move |evento: PointerEvent| {
            folha::tirar_foco_dos_controles();
            let Some(el) = folha::elemento(&evento) else {
                return;
            };
            let Some(tipo) = folha::tipo_do(&evento) else {
                return;
            };
            if tipo == Tipo::Caneta {
                abas::caneta_chegou(vista_do_painel.ctx);
            }
            let _ = el.set_pointer_capture(evento.pointer_id());
            if ativos.borrow().is_empty() {
                inicio.borrow_mut().clear();
            }
            ativos.borrow_mut().insert(evento.pointer_id());
            // Sem gesto em curso, a medida é de agora. A caneta mede de novo mesmo com um gesto em curso (a folha
            // pode ter mudado de lugar desde a palma), como `medida_do_contato` da folha.
            let m = match medida.get() {
                Some(m) if entrada.borrow().em_gesto() && tipo != Tipo::Caneta => m,
                _ => {
                    let m = folha::medida_do_elemento(&el);
                    medida.set(Some(m));
                    m
                }
            };
            if tela.get_untracked() != m.tela {
                tela.set(m.tela);
            }
            let quadro = Quadro {
                camera: camera.get_untracked(),
                tela: m.tela,
                agora: evento.time_stamp(),
            };
            entrada
                .borrow_mut()
                .definir_dedo_desenha(desenhando.get_untracked() && s.dedo.get_untracked());
            let acoes = entrada.borrow_mut().pressionar(
                evento.pointer_id(),
                tipo,
                folha::ponto_na_folha(m, &evento),
                quadro,
            );
            vista_do_painel.aplicar_tracado(&tracado, &acoes, &rolagem);
            if aplicar(acoes, camera, movida) {
                guardar_camera(s, camera);
            }
            // O estado deste contato é o de agora, depois das ações: a palma recente pode ter devolvido a câmera.
            inicio.borrow_mut().insert(
                evento.pointer_id(),
                (
                    camera.get_untracked(),
                    movida.get_untracked(),
                    s.camera_da_parede.get_untracked(),
                ),
            );
        }
    };

    let ao_mover = {
        let entrada = Rc::clone(&entrada);
        let medida = Rc::clone(&medida);
        let tracado = tracado.clone();
        let rolagem = Rc::clone(&rolagem);
        move |evento: PointerEvent| {
            let Some(el) = folha::elemento(&evento) else {
                return;
            };
            let m = medida
                .get()
                .unwrap_or_else(|| folha::medida_do_elemento(&el));
            for coalescido in folha::eventos_coalescidos(&evento) {
                let quadro = Quadro {
                    camera: camera.get_untracked(),
                    tela: m.tela,
                    agora: coalescido.time_stamp(),
                };
                let acoes = entrada.borrow_mut().mover(
                    coalescido.pointer_id(),
                    folha::ponto_na_folha(m, &coalescido),
                    quadro,
                );
                vista_do_painel.aplicar_tracado(&tracado, &acoes, &rolagem);
                if aplicar(acoes, camera, movida) {
                    guardar_camera(s, camera);
                }
            }
        }
    };

    let ao_soltar = {
        let entrada = Rc::clone(&entrada);
        let ativos = Rc::clone(&ativos);
        let medida = Rc::clone(&medida);
        let inicio = Rc::clone(&inicio);
        let tocar = Rc::clone(&tocar);
        let tracado = tracado.clone();
        let rolagem = Rc::clone(&rolagem);
        move |evento: PointerEvent| {
            let Some(el) = folha::elemento(&evento) else {
                return;
            };
            let _ = el.release_pointer_capture(evento.pointer_id());
            let m = medida
                .get()
                .unwrap_or_else(|| folha::medida_do_elemento(&el));
            let quadro = Quadro {
                camera: camera.get_untracked(),
                tela: m.tela,
                agora: evento.time_stamp(),
            };
            let acoes = entrada.borrow_mut().soltar(evento.pointer_id(), quadro);
            // O traço acaba antes de tudo (também num toque, que não passa por `aplicar`): a tinta some.
            vista_do_painel.aplicar_tracado(&tracado, &acoes, &rolagem);
            // Um toque curto (dedo, caneta ou mouse) abre o que foi tocado. Um tremor de alguns px antes dele
            // pode ter mexido na câmera: ela volta ao que era quando ESTE contato encostou.
            let toque = acoes.iter().find_map(|acao| match acao {
                Acao::Toque(ponto) => Some(*ponto),
                _ => None,
            });
            let antes = inicio.borrow_mut().remove(&evento.pointer_id());
            match (toque, antes) {
                (Some(_), Some((cam, mov, guardada))) => {
                    camera.set(cam);
                    movida.set(mov);
                    s.camera_da_parede.set(guardada);
                }
                _ => {
                    if aplicar(acoes, camera, movida) {
                        guardar_camera(s, camera);
                    }
                }
            }
            contato_saiu(&entrada, &ativos, &medida, &el, evento.pointer_id(), tela);
            if let Some(ponto) = toque {
                tocar(ponto);
            }
        }
    };

    // Cancelar e perder a captura são o mesmo fim de contato (a folha faz igual).
    let ao_cancelar = {
        let entrada = Rc::clone(&entrada);
        let ativos = Rc::clone(&ativos);
        let medida = Rc::clone(&medida);
        let inicio = Rc::clone(&inicio);
        let tracado = tracado.clone();
        let rolagem = Rc::clone(&rolagem);
        move |evento: PointerEvent| {
            let Some(el) = folha::elemento(&evento) else {
                return;
            };
            let m = medida
                .get()
                .unwrap_or_else(|| folha::medida_do_elemento(&el));
            let quadro = Quadro {
                camera: camera.get_untracked(),
                tela: m.tela,
                agora: evento.time_stamp(),
            };
            let acoes = entrada.borrow_mut().cancelar(evento.pointer_id(), quadro);
            inicio.borrow_mut().remove(&evento.pointer_id());
            vista_do_painel.aplicar_tracado(&tracado, &acoes, &rolagem);
            if aplicar(acoes, camera, movida) {
                guardar_camera(s, camera);
            }
            contato_saiu(&entrada, &ativos, &medida, &el, evento.pointer_id(), tela);
        }
    };
    let ao_perder_captura = ao_cancelar.clone();

    let ajustar = move || {
        // Ajustar interrompe o traço em curso: ele não vira móvel.
        vista_do_painel.largar_traco();
        enquadrar(camera, movida, dados, tela.get_untracked());
        s.camera_da_parede.set(None);
    };
    let rolagem_do_outro_lado = Rc::clone(&rolagem);
    let ver_do_outro_lado = move || {
        // O painel vai fechar: a medida digitada não se perde calada.
        if vista_do_painel.tem_medida_digitada() {
            vista_do_painel.recusar(MSG_CONFIRME_PRIMEIRO, &rolagem_do_outro_lado);
            return;
        }
        let outro = dados.with_untracked(|d| d.as_ref().and_then(|d| d.outro_lado));
        if let Some(alvo) = outro {
            vista_do_painel.mais.set(false);
            vista_do_painel.tirar_faixa_do_desenho();
            // Trocar de lado mantém o topo do histórico que a vista guardou ao abrir, e apaga a câmera e o aviso.
            // O painel era da parede de antes: fecha. O traço em curso também não vale mais.
            vista_do_painel.largar_traco();
            vista_do_painel.fechar();
            s.camera_da_parede.set(None);
            s.detalhe.update(|d| {
                if let Some(d) = d {
                    d.alvo = alvo;
                    d.avisado = false;
                }
            });
        }
    };

    // O zoom da barra do tablet: como o da folha, mas na parede. Ele larga o traço em curso, aproxima ou afasta pelo
    // centro da tela, marca a câmera como mexida e guarda a câmera com a parede. Não fecha o painel nem mexe na medida.
    let zoom: Rc<dyn Fn(f64)> = Rc::new(move |fator: f64| {
        vista_do_painel.largar_traco();
        camera.update(|c| *c = tablet::camera_com_zoom(c, tela.get_untracked(), fator));
        movida.set(true);
        guardar_camera(s, camera);
    });
    // A barra (`barra_da_parede.rs`): os comandos são as regras dos botões desta vista, e os dados são sinais.
    let pecas = barra_da_parede::PecasDaVista {
        ctx,
        id,
        s,
        camera,
        zoom: StoredValue::new_local(zoom),
        titulo: Signal::derive(move || {
            dados.with(|d| d.as_ref().map(|d| d.titulo.clone()).unwrap_or_default())
        }),
        tem_outro_lado: Signal::derive(move || {
            dados.with(|d| d.as_ref().is_some_and(|d| d.outro_lado.is_some()))
        }),
        armado: armado.into(),
        desenhando: desenhando.into(),
        previa: previa.into(),
        voltar,
        outro_lado: StoredValue::new_local(Rc::new(ver_do_outro_lado) as Rc<dyn Fn()>),
        marcar: StoredValue::new_local(Rc::new(move || {
            let rolagem = rolagem_guardada.get_value();
            vista_do_painel.botao_de_marcar(&rolagem);
        }) as Rc<dyn Fn()>),
        desenho_movel: StoredValue::new_local(Rc::new(move || {
            let rolagem = rolagem_guardada.get_value();
            vista_do_painel.botao_desenhar(&rolagem);
        }) as Rc<dyn Fn()>),
        desfazer: StoredValue::new_local(Rc::new(move || {
            // Com o "Móvel novo" aberto, "Desfazer" só tira a prévia: nada é desfeito e o desenho segue.
            if vista_do_painel.movel_novo_aberto() {
                vista_do_painel.fechar();
                return;
            }
            vista_do_painel.limpar_faixa();
            desfazer_na_vista(ctx, id, s)
        }) as Rc<dyn Fn()>),
        limpar_faixa: StoredValue::new_local(
            Rc::new(move || vista_do_painel.limpar_faixa()) as Rc<dyn Fn()>
        ),
        ajustar: StoredValue::new_local(Rc::new(ajustar) as Rc<dyn Fn()>),
        salvar,
        mais: StoredValue::new_local(Rc::new(move || {
            let rolagem = rolagem_guardada.get_value();
            vista_do_painel.tocar_mais(&rolagem);
        }) as Rc<dyn Fn()>),
        mais_aberto: mais.into(),
        digitada: barra_da_parede::digitada_no_painel(painel),
        recusar: StoredValue::new_local(Rc::new(move || {
            let rolagem = rolagem_guardada.get_value();
            vista_do_painel.recusar(MSG_CONFIRME_PRIMEIRO, &rolagem);
        }) as Rc<dyn Fn()>),
    };
    barra_da_parede::ligar_efeitos(pecas, s);
    // O "Mais": o painel dele (`celular::painel_mais`, sem "Como desenhar") pede estas ações. "Ajustar" ajusta e
    // fecha; "Desenhar com o dedo" alterna sem fechar; "Exportar" exporta como a folha e fecha; "Fechar" fecha.
    let quando_do_mais: Quando = Rc::new(move |acao: AcaoDoPainel| match acao {
        AcaoDoPainel::Ajustar => {
            mais.set(false);
            pecas.ajustar.with_value(|acao| acao());
        }
        AcaoDoPainel::AlternarDedo => {
            s.dedo.update(|ligado| *ligado = !*ligado);
            s.dedo_manual.set(true);
        }
        AcaoDoPainel::Exportar => {
            mais.set(false);
            abas::exportar_id(ctx, id);
        }
        AcaoDoPainel::Fechar => mais.set(false),
        _ => {}
    });
    let quando_do_mais = StoredValue::new_local(quando_do_mais);
    let rolagem_do_mais = StoredValue::new_local(Rc::new(Cell::new(0_i32)));
    view! {
        <section class="croqui-secao vista-parede">
            {barra_da_parede::barra_da_vista(pecas)}
            <div class="folha-caixa">
                <div class="faixas-folha">
                    {folha::faixa_da_falha(ctx, id, s)}
                    {move || {
                        s.aviso.get().map(|aviso| {
                            view! {
                                <div class="faixa-folha" role="status">
                                    <span>{aviso.texto}</span>
                                </div>
                            }
                        })
                    }}
                </div>
                <svg
                    class="folha vista-da-parede"
                    node_ref=folha_ref
                    aria-label="Parede vista de frente"
                    on:pointerdown=ao_pressionar
                    on:pointermove=ao_mover
                    on:pointerup=ao_soltar
                    on:pointercancel=ao_cancelar
                    on:lostpointercapture=ao_perder_captura
                >
                    <g
                        class="camera"
                        transform=move || {
                            let (escala, x, y) = camera.get().transformacao_do_svg(tela.get());
                            format!("matrix({escala} 0 0 {escala} {x} {y})")
                        }
                    >
                        {move || {
                            dados.with(|d| {
                                d.as_ref().map(|d| {
                                    view! {
                                        <image
                                            class="desenho-da-parede"
                                            href=d.desenho.url.clone()
                                            x=d.desenho.x
                                            y=d.desenho.y
                                            width=d.desenho.largura
                                            height=d.desenho.altura
                                            preserveAspectRatio="none"
                                            data-formas=d.desenho.formas.to_string()
                                        />
                                    }
                                })
                            })
                        }}
                    </g>
                    {move || {
                        let c = camera.get();
                        let t = tela.get();
                        dados.with(|d| d.as_ref().map(|d| caixa_dos_moveis(&d.pecas.caixa, c, t)))
                    }}
                    <g class="contornos-de-dentro">
                        {move || {
                            let c = camera.get();
                            let t = tela.get();
                            dados.with(|d| {
                                d.as_ref().map(|d| {
                                    d.pecas
                                        .outras
                                        .iter()
                                        .map(|k| {
                                            let a = c.para_tela(PontoPlanta::novo(k.x0, k.z1), t);
                                            let b = c.para_tela(PontoPlanta::novo(k.x1, k.z0), t);
                                            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                                            let (w, h) = ((a.x - b.x).abs(), (a.y - b.y).abs());
                                            view! { <rect class="contorno-de-dentro" x=x y=y width=w height=h /> }
                                        })
                                        .collect_view()
                                })
                            })
                        }}
                    </g>
                    <g class="pecas-dos-moveis">
                        {move || {
                            let c = camera.get();
                            let t = tela.get();
                            dados.with(|d| {
                                d.as_ref().map(|d| {
                                    d.pecas
                                        .pecas
                                        .iter()
                                        .map(|n| {
                                            let peca = &n.peca;
                                            let a = c.para_tela(PontoPlanta::novo(peca.x0, peca.z1), t);
                                            let b = c.para_tela(PontoPlanta::novo(peca.x1, peca.z0), t);
                                            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                                            // Uma peça de poucos mm ainda aparece: a marca tem pelo menos 2 px de lado.
                                            let (w, h) = ((a.x - b.x).abs().max(2.0), (a.y - b.y).abs().max(2.0));
                                            view! { <rect class="peca-do-movel" x=x y=y width=w height=h /> }
                                        })
                                        .collect_view()
                                })
                            })
                        }}
                    </g>
                    <g class="peca-tocada">
                        {move || {
                            let c = camera.get();
                            let t = tela.get();
                            let (movel, peca) = painel.with(|p| match p {
                                Some((_, PainelDaVista::Peca(q))) => Some((q.movel, q.peca)),
                                _ => None,
                            })?;
                            dados.with(|d| {
                                let n = d
                                    .as_ref()?
                                    .pecas
                                    .pecas
                                    .iter()
                                    .find(|n| n.movel == movel && n.peca.peca == peca)?;
                                let a = c.para_tela(PontoPlanta::novo(n.peca.x0, n.peca.z1), t);
                                let b = c.para_tela(PontoPlanta::novo(n.peca.x1, n.peca.z0), t);
                                let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                                let (w, h) = ((a.x - b.x).abs().max(2.0), (a.y - b.y).abs().max(2.0));
                                Some(view! { <rect class="item-selecionado" x=x y=y width=w height=h /> })
                            })
                        }}
                        {move || {
                            let c = camera.get();
                            let t = tela.get();
                            let (movel, peca, digitado) = painel.with(|p| match p {
                                Some((_, PainelDaVista::Peca(q))) => Some((q.movel, q.peca, q.digitado)),
                                _ => None,
                            })?;
                            dados.with(|d| {
                                let n = d
                                    .as_ref()?
                                    .pecas
                                    .pecas
                                    .iter()
                                    .find(|n| n.movel == movel && n.peca.peca == peca)?;
                                let cota = peca_tocada::cota_da_peca(&n.peca, c, t)?;
                                Some(desenhar_cota_da_peca(&cota, digitado))
                            })
                        }}
                    </g>
                    <g class="tubulacao">
                        {move || {
                            let c = camera.get();
                            let t = tela.get();
                            dados.with(|d| {
                                d.as_ref().map(|d| faixas_da_tubulacao(&d.face, c, t))
                            })
                        }}
                    </g>
                    <g class="pontos-da-parede">
                        {move || {
                            let c = camera.get();
                            let t = tela.get();
                            dados.with(|d| {
                                d.as_ref().map(|d| {
                                    vista::pontos_na_vista(&d.face, c, t)
                                        .into_iter()
                                        .map(desenhar_ponto)
                                        .collect_view()
                                })
                            })
                        }}
                        {move || {
                            // A prévia de um ponto novo: a linha do piso ao pé-direito no x que o painel mostra, e
                            // ela anda enquanto se digita.
                            let c = camera.get();
                            let t = tela.get();
                            let x = painel.with(|p| match p {
                                Some((_, PainelDaVista::Ponto(q))) if q.id.is_none() => q.x_mostrado(),
                                _ => None,
                            })?;
                            dados.with(|d| {
                                let d = d.as_ref()?;
                                // Com a folga do digitado, uma medida na borda (ou um dígito a mais) ainda tem prévia.
                                let folga = medir::TOLERANCIA_DO_DIGITADO_MM;
                                if !(-folga..=d.face.largura + folga).contains(&x) {
                                    return None;
                                }
                                let a = c.para_tela(PontoPlanta::novo(x, 0.0), t);
                                let b = c.para_tela(PontoPlanta::novo(x, d.face.pe_direito), t);
                                Some(view! {
                                    <line class="guia-da-parede previa-do-ponto" x1=a.x y1=a.y x2=b.x y2=b.y />
                                })
                            })
                        }}
                    </g>
                    <g class="previa-de-movel">
                        {move || {
                            let c = camera.get();
                            let t = tela.get();
                            let (retangulo, recusada, divisas) = painel.with(|p| match p {
                                Some((_, PainelDaVista::MovelNovo(m))) => {
                                    Some((m.previa.retangulo, m.impede().is_some(), m.divisas()))
                                }
                                _ => None,
                            })?;
                            let a = c.para_tela(PontoPlanta::novo(retangulo.x0, retangulo.z1), t);
                            let b = c.para_tela(PontoPlanta::novo(retangulo.x1, retangulo.z0), t);
                            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                            // Um contorno de poucos mm ainda aparece: a prévia tem pelo menos 2 px de lado.
                            let (w, h) = (
                                (a.x - b.x).abs().max(2.0),
                                (a.y - b.y).abs().max(2.0),
                            );
                            let classe = if recusada {
                                "previa-do-movel recusada"
                            } else {
                                "previa-do-movel"
                            };
                            // As divisas da pergunta "Dividir em módulos?": uma linha do topo à base da prévia, em cada junção.
                            let linhas = divisas
                                .iter()
                                .map(|dx| {
                                    let no_alto = c.para_tela(PontoPlanta::novo(*dx, retangulo.z1), t);
                                    let no_piso = c.para_tela(PontoPlanta::novo(*dx, retangulo.z0), t);
                                    view! {
                                        <line class="divisa-de-modulo" x1=no_alto.x y1=no_alto.y x2=no_piso.x y2=no_piso.y />
                                    }
                                })
                                .collect_view();
                            Some(view! { <rect class=classe x=x y=y width=w height=h />{linhas} })
                        }}
                    </g>
                    <g class="selecao">
                        {move || {
                            let c = camera.get();
                            let t = tela.get();
                            let id_da_abertura = painel.with(|p| match p {
                                Some((_, PainelDaVista::Abertura(a))) => Some(a.id),
                                _ => None,
                            })?;
                            dados.with(|d| {
                                let ab = d
                                    .as_ref()?
                                    .face
                                    .aberturas
                                    .iter()
                                    .find(|ab| ab.id == id_da_abertura)?;
                                let a = c.para_tela(
                                    PontoPlanta::novo(ab.distancia, ab.peitoril + ab.altura),
                                    t,
                                );
                                let b = c.para_tela(
                                    PontoPlanta::novo(ab.distancia + ab.largura, ab.peitoril),
                                    t,
                                );
                                let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                                let (w, h) = ((a.x - b.x).abs(), (a.y - b.y).abs());
                                Some(view! {
                                    <rect class="item-selecionado" x=x y=y width=w height=h />
                                })
                            })
                        }}
                        {move || {
                            // Um ponto gravado no painel: um círculo no centro dele (um ponto novo ainda não tem id).
                            let c = camera.get();
                            let t = tela.get();
                            let id_do_ponto = painel.with(|p| match p {
                                Some((_, PainelDaVista::Ponto(q))) => q.id,
                                _ => None,
                            })?;
                            dados.with(|d| {
                                let centro = vista::pontos_na_vista(&d.as_ref()?.face, c, t)
                                    .into_iter()
                                    .find(|p| p.id == id_do_ponto)?
                                    .centro;
                                Some(view! {
                                    <circle class="item-selecionado" cx=centro.x cy=centro.y r="14" />
                                })
                            })
                        }}
                    </g>
                    <g class="cotas">
                        {move || {
                            let c = camera.get();
                            let t = tela.get();
                            dados.with(|d| {
                                d.as_ref().map(|d| {
                                    vista::cotas_na_vista(&d.cotas, c, t)
                                        .into_iter()
                                        .filter_map(|n| {
                                            let cota = d.cotas.get(n.indice)?;
                                            Some(desenhar_cota(cota, n))
                                        })
                                        .collect_view()
                                })
                            })
                        }}
                    </g>
                    <g class="movel-tocado">
                        {move || {
                            let c = camera.get();
                            let t = tela.get();
                            let movel = painel.with(|p| match p {
                                Some((_, PainelDaVista::Movel(m))) => Some(m.id),
                                _ => None,
                            })?;
                            dados.with(|d| {
                                let m = d.as_ref()?.moveis.iter().find(|m| m.movel == movel)?;
                                let a = c.para_tela(PontoPlanta::novo(m.distancia, m.base + m.altura), t);
                                let b = c.para_tela(PontoPlanta::novo(m.distancia + m.largura, m.base), t);
                                let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                                let (w, h) = ((a.x - b.x).abs(), (a.y - b.y).abs());
                                Some(view! {
                                    <rect class="item-selecionado" x=x y=y width=w height=h />
                                })
                            })
                        }}
                    </g>
                    <g class="cotas-do-movel">
                        {move || {
                            let c = camera.get();
                            let t = tela.get();
                            let (movel, ativo) = painel.with(|p| match p {
                                Some((_, PainelDaVista::Movel(m))) => Some((
                                    m.id,
                                    m.ativo.and_then(|i| m.linhas.get(i)).map(|l| l.campo),
                                )),
                                _ => None,
                            })?;
                            dados.with(|d| {
                                let d = d.as_ref()?;
                                let m = d.moveis.iter().find(|m| m.movel == movel)?;
                                let cotas = cotas_do_movel(m, &d.face, d.estimados, c, t);
                                Some(
                                    cotas
                                        .iter()
                                        .map(|cota| desenhar_cota_do_movel(cota, Some(cota.campo) == ativo))
                                        .collect_view(),
                                )
                            })
                        }}
                    </g>
                    <polyline
                        class="tinta"
                        fill="none"
                        stroke="#1d1d1b"
                        stroke-width="3"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        points=move || {
                            tinta
                                .get()
                                .iter()
                                .map(|p| format!("{},{}", p.x, p.y))
                                .collect::<Vec<_>>()
                                .join(" ")
                        }
                    />
                </svg>
                {move || {
                    dados.with(|d| {
                        d.as_ref()
                            .and_then(|d| d.miniatura.as_ref().map(miniatura_view))
                    })
                }}
                // O contador: quantas medidas faltam nesta parede (aberturas, pontos sem altura, pé-direito).
                {move || {
                    let texto = dados.with(|d| {
                        d.as_ref()
                            .and_then(|d| texto_das_faltas(faltas(&d.face, d.estimados).len()))
                    })?;
                    let rolagem = rolagem_guardada.get_value();
                    Some(view! {
                        <button
                            type="button"
                            class="contador-medidas"
                            on:click=move |_| vista_do_painel.abrir_a_primeira_falta(&rolagem)
                        >
                            {texto}
                        </button>
                    })
                }}
                {move || {
                    let quando = executar.get_value();
                    let ir_para_a_planta = voltar.get_value();
                    let rolagem = rolagem_guardada.get_value();
                    let lugar = posicao.get();
                    let recado_do_painel = recado.get();
                    painel.get().map(|(_, aberto)| {
                        painel_da_parede_view(
                            &aberto,
                            quando,
                            ir_para_a_planta,
                            lugar,
                            rolagem,
                            recado_do_painel.as_deref(),
                        )
                    })
                }}
                {move || {
                    mais.get().then(|| {
                        let quando = quando_do_mais.get_value();
                        let lugar = PosicaoDoPainel {
                            esquerda: false,
                            em_cima: false,
                        };
                        celular::painel_mais(ctx, id, s, &quando, lugar, rolagem_do_mais.get_value(), celular::OndeEstaOMais::na_parede(ctx))
                    })
                }}
            </div>
            {move || {
                dados
                    .with(|d| d.as_ref().and_then(|d| tubulacao::legenda(&d.face)))
                    .map(|texto| view! { <p class="legenda-da-tubulacao">{texto}</p> })
            }}
        </section>
    }
    .into_any()
}

/// As faixas da tubulação na vista: a tracejada de cada caminho, o trecho âmbar que passa da parede e o texto.
/// O grupo não toma toque (`.tubulacao`, no CSS).
fn faixas_da_tubulacao(face: &Face, camera: Camera, tela: Tela) -> Vec<AnyView> {
    tubulacao::faixas_na_vista(face, camera, tela)
        .into_iter()
        .map(|f| {
            let pontos = f
                .linha
                .iter()
                .map(|p| format!("{},{}", p.x, p.y))
                .collect::<Vec<_>>()
                .join(" ");
            let tem_linha = f.linha.len() >= 2;
            let ambar = f.ambar.map(|(a, b)| {
                view! { <line class="faixa-da-tubulacao passa" x1=a.x y1=a.y x2=b.x y2=b.y /> }
            });
            let texto = f.texto.map(|(p, t)| {
                view! {
                    <text class="tubulacao-texto" x=p.x y=p.y text-anchor="middle" dominant-baseline="central">{t}</text>
                }
            });
            view! {
                <g data-ponto=f.ponto.to_string()>
                    {tem_linha.then(|| view! { <polyline class="faixa-da-tubulacao" points=pontos /> })}
                    {ambar}
                    {texto}
                </g>
            }
            .into_any()
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Numa seta curta, a ponta não passa da metade dela: a base fica no meio da seta (x = 5).
    #[test]
    fn ponta_da_seta_cabe_na_metade_da_seta() {
        let ponta = ponta_da_seta(Ponto { x: 0.0, y: 0.0 }, Ponto { x: 10.0, y: 0.0 }, 1000.0);
        let vertices: Vec<(f64, f64)> = ponta
            .split_whitespace()
            .map(|par| {
                let (x, y) = par.split_once(',').expect("par x,y");
                (x.parse().expect("x"), y.parse().expect("y"))
            })
            .collect();
        assert_eq!(vertices.len(), 3);
        for (x, _) in vertices {
            assert!(x >= 5.0 - 1e-9, "ponta passa da metade: x = {x}");
        }
    }

    /// O aviso da abertura junta a medida e a dos encostados com um espaço, e as duas funções que dizem se um aviso
    /// da faixa é dele. Sem medida nem encostados, não há aviso.
    #[test]
    fn aviso_da_abertura_junta_e_reconhece() {
        let encostados = frase_dos_encostados(&["Balcão".to_string()]).expect("uma frase");
        assert_eq!(
            mensagem_da_abertura(Some(MSG_ESTIMADA), None).as_deref(),
            Some(MSG_ESTIMADA)
        );
        assert_eq!(
            mensagem_da_abertura(None, Some(encostados.as_str())).as_deref(),
            Some(encostados.as_str())
        );
        assert_eq!(
            mensagem_da_abertura(Some(MSG_ESTIMADA), Some(encostados.as_str())).as_deref(),
            Some(
                "A largura desta parede ainda é estimada. Confira na planta. O móvel \"Balcão\" está encostado nesta parede, mas girado ou fora dela. Arrume no Axiordos do Windows."
            )
        );
        assert_eq!(mensagem_da_abertura(None, None), None);
        assert!(aviso_da_abertura(MSG_SOLTA));
        assert!(aviso_da_abertura(&encostados));
        assert!(aviso_da_abertura(&format!("{MSG_SOLTA} {encostados}")));
        assert!(!aviso_da_abertura("Balcão criado."));
        assert!(!aviso_da_abertura(""));
        // Só as medidas saem com a troca de medida: o aviso dos encostados fica na faixa.
        assert!(aviso_das_medidas(MSG_ESTIMADA));
        assert!(aviso_das_medidas(&format!("{MSG_ESTIMADA} {encostados}")));
        assert!(!aviso_das_medidas(&encostados));
    }
}
