//! A camada da passagem do croqui: a planta gira e deita até a parede de frente (a ida), e volta (a volta).
//! Só desenho: o estado troca na hora, e a camada é um SVG por cima da janela que some no fim. A conta (as
//! poses, os `d`, os toques que engolir) está em `crate::passagem`; aqui ficam o relógio do quadro, as caixas
//! medidas no DOM e os ouvintes da janela. Sem `setTimeout`: o tempo vem do `performance.now()` de cada quadro.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use croqui::elevacao::AlvoDaFace;
use js_sys::Function;
use leptos::prelude::*;
use modelo::{Id, Nivel};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Element, Event, KeyboardEvent, PointerEvent};

use super::Ctx;
use super::abas::{self, CroquiSinais};
use super::folha::medida_do_elemento;
use crate::croqui_tela::{self as ct, Camera};
use crate::gesto::Ponto;
use crate::passagem as conta;
use crate::passagem::{
    Cena, Engolidor, Instante, Moldura, Momento, Ponta, Pose, Resposta, Sentido, Tracos,
};

/// Quanto a passagem espera, depois do primeiro quadro, a outra tela medir a sua caixa (ms).
const ESPERA_DA_CHEGADA_MS: f64 = 300.0;

/// A planta que sai (a folha, na ida; a vista, na volta): o seletor da caixa dela.
const SELETOR_DA_TELA_QUE_SAI: &str = "section.croqui-secao svg.folha";
/// A chegada da ida: a vista da parede, já montada.
const SELETOR_DA_VISTA: &str = "section.croqui-secao svg.vista-da-parede";
/// A chegada da volta: a folha da planta (a que não é a vista).
const SELETOR_DA_FOLHA: &str = "section.croqui-secao svg.folha:not(.vista-da-parede)";

thread_local! {
    /// O número do último pedido de passagem; o próximo pedido leva o seguinte.
    static ULTIMO_NUMERO: Cell<u64> = const { Cell::new(0) };
}

/// Um pedido de passagem, com o que se sabia da tela que sai. Uso único: some ao terminar.
#[derive(Clone, Debug)]
pub struct Passagem {
    pub(super) numero: u64,
    pub(super) sentido: Sentido,
    pub(super) cena: Arc<Cena>,
    /// A câmera e a caixa da tela que saiu.
    pub(super) saida: Ponta,
    /// O desenho da planta que estava na folha (só na ida): some nos primeiros 100 ms. Em `Arc`, para o `clone` a cada
    /// quadro ser barato (a planta pode ter centenas de KB em texto).
    pub(super) desenho: Option<Arc<ct::PlantaDoCroqui>>,
}

/// O que a camada desenha num quadro: a caixa onde ela fica na janela, os números do instante e os `d`.
#[derive(Clone, Debug, PartialEq)]
struct Quadro {
    moldura: Moldura,
    u: f64,
    camada: f64,
    planta: f64,
    outras: f64,
    /// `matrix` da planta, já descontado o canto da caixa.
    matriz: [f64; 6],
    tracos: Tracos,
}

/// Uma passagem em curso: o que o laço de quadros precisa para seguir (ou parar).
struct Andamento {
    numero: u64,
    sentido: Sentido,
    s: CroquiSinais,
    quadro: RwSignal<Option<Quadro>>,
    /// Quando o primeiro quadro do laço rodou (ms, `performance.now`).
    primeiro: Cell<Option<f64>>,
    /// Quando a chegada foi medida pela primeira vez: o começo do movimento.
    inicio: Cell<Option<f64>>,
}

/// Pede a ida (da planta até a parede de frente). Chamada antes de o detalhe da parede ser posto: a tela da
/// planta ainda está na página. Não faz nada se a passagem não pode animar, ou se não há o que medir.
pub(super) fn pedir_ida(
    ctx: Ctx,
    id: u64,
    s: CroquiSinais,
    nivel: Id<Nivel>,
    alvo: AlvoDaFace,
    desenho: Option<ct::PlantaDoCroqui>,
) {
    if !pode_animar() {
        return;
    }
    let Some(moldura) = moldura_de(SELETOR_DA_TELA_QUE_SAI) else {
        return;
    };
    let saida = Ponta {
        camera: s.camera.get_untracked(),
        moldura,
    };
    let Some(cena) = cena_da_face(ctx, id, nivel, &alvo, &saida) else {
        return;
    };
    s.camera_da_vista.set(None);
    s.passagem.set(Some(Passagem {
        numero: proximo_numero(),
        sentido: Sentido::Ida,
        cena: Arc::new(cena),
        saida,
        desenho: desenho.map(Arc::new),
    }));
}

/// Pede a volta (da parede de frente até a planta). Chamada com a vista ainda na tela; `camera_da_vista` é a
/// câmera em que a vista está agora.
pub(super) fn pedir_volta(
    ctx: Ctx,
    id: u64,
    s: CroquiSinais,
    nivel: Id<Nivel>,
    alvo: AlvoDaFace,
    camera_da_vista: Camera,
) {
    if !pode_animar() {
        return;
    }
    let Some(moldura) = moldura_de(SELETOR_DA_TELA_QUE_SAI) else {
        return;
    };
    let saida = Ponta {
        camera: camera_da_vista,
        moldura,
    };
    // A planta só serve aqui para escolher as paredes que aparecem na tela (a caixa dela ainda não existe).
    let planta = Ponta {
        camera: s.camera.get_untracked(),
        moldura,
    };
    let Some(cena) = cena_da_face(ctx, id, nivel, &alvo, &planta) else {
        return;
    };
    s.passagem.set(Some(Passagem {
        numero: proximo_numero(),
        sentido: Sentido::Volta,
        cena: Arc::new(cena),
        saida,
        desenho: None,
    }));
}

/// Não anima com "Reduzir movimento" ligado, com a página oculta ou sem janela.
fn pode_animar() -> bool {
    let Some(janela) = web_sys::window() else {
        return false;
    };
    let reduz = janela
        .match_media("(prefers-reduced-motion: reduce)")
        .ok()
        .flatten()
        .is_some_and(|lista| lista.matches());
    let oculta = janela.document().is_none_or(|documento| documento.hidden());
    !reduz && !oculta
}

fn proximo_numero() -> u64 {
    ULTIMO_NUMERO.with(|ultimo| {
        let proximo = ultimo.get() + 1;
        ultimo.set(proximo);
        proximo
    })
}

/// A caixa do primeiro elemento que o seletor acha, se ela tem largura e altura. `None` sem elemento ou com
/// a caixa zerada (a tela ainda não foi medida).
fn moldura_de(seletor: &str) -> Option<Moldura> {
    let documento = web_sys::window()?.document()?;
    let el = documento.query_selector(seletor).ok().flatten()?;
    let medida = medida_do_elemento(&el);
    (medida.tela.largura > 0.0 && medida.tela.altura > 0.0).then_some(Moldura {
        esquerda: medida.esquerda,
        topo: medida.topo,
        tela: medida.tela,
    })
}

fn cena_da_face(
    ctx: Ctx,
    id: u64,
    nivel: Id<Nivel>,
    alvo: &AlvoDaFace,
    planta: &Ponta,
) -> Option<Cena> {
    abas::ler(ctx, id, |projeto, _| {
        conta::montar_cena(projeto, nivel, alvo, planta)
    })
    .flatten()
}

pub(super) fn agora() -> f64 {
    web_sys::window()
        .and_then(|janela| janela.performance())
        .map_or(0.0, |relogio| relogio.now())
}

/// Desliga a passagem: a camada some e o estado final já está na tela.
fn cancelar(s: CroquiSinais) {
    s.passagem.try_set(None);
}

/// O quadro de um instante, desenhado na caixa da chegada. `planta` e `vista` são as duas pontas na ordem do
/// `pose`: na ida, a planta é a saída; na volta, a vista é a saída.
fn quadro_do_instante(passagem: &Passagem, chegada: Ponta, inst: Instante) -> Quadro {
    let (planta, vista) = match passagem.sentido {
        Sentido::Ida => (passagem.saida, chegada),
        Sentido::Volta => (chegada, passagem.saida),
    };
    let pose: Pose = conta::pose(&passagem.cena, &planta, &vista, inst.u);
    let origem = Ponto {
        x: chegada.moldura.esquerda,
        y: chegada.moldura.topo,
    };
    Quadro {
        moldura: chegada.moldura,
        u: inst.u,
        camada: inst.camada,
        planta: inst.planta,
        outras: conta::opacidade_das_outras(inst.u),
        matriz: descontada(pose.matriz_do_piso(), origem),
        tracos: conta::tracos(&passagem.cena, &pose, origem),
    }
}

/// A `matrix` com o canto da caixa descontado de `e` e `f`: o SVG da camada começa nesse canto.
fn descontada(mut m: [f64; 6], origem: Ponto) -> [f64; 6] {
    m[4] -= origem.x;
    m[5] -= origem.y;
    m
}

/// A chegada da passagem no instante, relida a cada quadro: a câmera e a caixa da tela que está chegando.
/// `None` enquanto ela não existe ou tem lado zero.
fn chegada(s: CroquiSinais, sentido: Sentido) -> Option<Ponta> {
    match sentido {
        Sentido::Ida => {
            let camera = s.camera_da_vista.try_with_untracked(|c| *c).flatten()?;
            let moldura = moldura_de(SELETOR_DA_VISTA)?;
            Some(Ponta { camera, moldura })
        }
        Sentido::Volta => {
            let camera = s.camera.try_get_untracked()?;
            let moldura = moldura_de(SELETOR_DA_FOLHA)?;
            Some(Ponta { camera, moldura })
        }
    }
}

fn agendar(andamento: Rc<Andamento>) {
    let Some(janela) = web_sys::window() else {
        return;
    };
    let quadro = Closure::once_into_js(move |agora: f64| passo(&andamento, agora));
    let _ = janela.request_animation_frame(quadro.unchecked_ref::<Function>());
}

/// Um quadro do laço: confere se a passagem ainda é esta, se o detalhe combina, se a chegada existe, e desenha.
fn passo(andamento: &Rc<Andamento>, agora: f64) {
    let s = andamento.s;
    let Some(passagem) = s.passagem.try_with_untracked(Option::clone).flatten() else {
        return;
    };
    if passagem.numero != andamento.numero {
        return;
    }
    // O detalhe aberto é o da ida; na volta ele já deve ter saído.
    let detalhe_aberto = s
        .detalhe
        .try_with_untracked(Option::is_some)
        .unwrap_or(false);
    let combina = match andamento.sentido {
        Sentido::Ida => detalhe_aberto,
        Sentido::Volta => !detalhe_aberto,
    };
    if !combina {
        cancelar(s);
        return;
    }
    if andamento.primeiro.get().is_none() {
        andamento.primeiro.set(Some(agora));
    }
    let Some(chegada) = chegada(s, andamento.sentido) else {
        match andamento.inicio.get() {
            // Ainda não chegou: o quadro parado continua, até a espera acabar.
            None => {
                let primeiro = andamento.primeiro.get().unwrap_or(agora);
                if agora - primeiro >= ESPERA_DA_CHEGADA_MS {
                    cancelar(s);
                } else {
                    agendar(Rc::clone(andamento));
                }
            }
            // Já tinha começado e a outra tela sumiu.
            Some(_) => cancelar(s),
        }
        return;
    };
    let inicio = match andamento.inicio.get() {
        Some(inicio) => inicio,
        None => {
            andamento.inicio.set(Some(agora));
            agora
        }
    };
    let inst = conta::instante(andamento.sentido, agora - inicio);
    if inst.acabou {
        s.passagem.try_set(None);
        andamento.quadro.try_set(None);
        return;
    }
    andamento
        .quadro
        .try_set(Some(quadro_do_instante(&passagem, chegada, inst)));
    agendar(Rc::clone(andamento));
}

/// A camada da passagem, montada enquanto a aba Croqui está na tela. Sem passagem, não desenha nada.
#[component]
pub(super) fn Camada(ctx: Ctx, id: u64) -> impl IntoView {
    let Some(s) = abas::sinais_do_croqui(ctx, id) else {
        return ().into_any();
    };
    let quadro = RwSignal::new(None::<Quadro>);
    let engolidor = Rc::new(RefCell::new(Engolidor::default()));
    let ouvintes = StoredValue::new_local(Vec::<(&'static str, Closure<dyn FnMut(Event)>)>::new());

    // Chegou uma passagem: desenha já o quadro parado (a ida em 0, a volta em 1) na caixa de saída, para a tela
    // nova não piscar, e agenda o laço. Uma passagem que sai deixa o quadro vazio.
    Effect::new(move |_| {
        let Some(passagem) = s.passagem.get() else {
            quadro.set(None);
            return;
        };
        let inst = conta::instante(passagem.sentido, 0.0);
        quadro.set(Some(quadro_do_instante(&passagem, passagem.saida, inst)));
        agendar(Rc::new(Andamento {
            numero: passagem.numero,
            sentido: passagem.sentido,
            s,
            quadro,
            primeiro: Cell::new(None),
            inicio: Cell::new(None),
        }));
    });

    // Os toques e as teclas da janela, na captura: a camada os engole ou deixa passar (ver `Engolidor`).
    if let Some(janela) = web_sys::window() {
        let mut lista = Vec::new();
        for nome in [
            "pointerdown",
            "pointermove",
            "pointerup",
            "pointercancel",
            "mousedown",
            "mouseup",
            "click",
            "keydown",
            "keyup",
        ] {
            let engolidor = Rc::clone(&engolidor);
            let ouvinte = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
                tratar(s, &engolidor, nome, &ev);
            });
            let _ = janela.add_event_listener_with_callback_and_bool(
                nome,
                ouvinte.as_ref().unchecked_ref(),
                true,
            );
            lista.push((nome, ouvinte));
        }
        ouvintes.set_value(lista);
    }

    on_cleanup(move || {
        let lista = ouvintes
            .try_update_value(std::mem::take)
            .unwrap_or_default();
        if let Some(janela) = web_sys::window() {
            for (nome, ouvinte) in &lista {
                let _ = janela.remove_event_listener_with_callback_and_bool(
                    nome,
                    ouvinte.as_ref().unchecked_ref(),
                    true,
                );
            }
        }
        // A frente pode trocar sem toque, quando termina de criar ou de abrir outro projeto.
        s.passagem.try_set(None);
    });

    // Os nós são criados uma vez por passagem (o `map` só roda quando ela muda); por quadro, só os atributos.
    view! {
        {move || s.passagem.get().map(|passagem| {
            let desenho = passagem.desenho;
            view! {
                <svg class="camada-da-passagem" aria-hidden="true"
                    style=move || quadro.with(|q| estilo(q.as_ref()))
                    data-u=move || quadro.with(|q| format!("{:.3}", q.as_ref().map_or(0.0, |q| q.u)))
                >
                    <rect class="passagem-fundo" width="100%" height="100%"/>
                    {desenho.map(|d| view! {
                        <g class="passagem-planta"
                            transform=move || quadro.with(|q| q.as_ref().map_or_else(String::new, |q| conta::texto_da_matriz(q.matriz)))
                            opacity=move || quadro.with(|q| q.as_ref().map_or(0.0, |q| q.planta).to_string())
                        >
                            <image href=d.url.clone() x=d.x y=d.y width=d.largura height=d.altura preserveAspectRatio="none"/>
                        </g>
                    })}
                    <path class="passagem-outras" d=move || quadro.with(|q| q.as_ref().map_or_else(String::new, |q| q.tracos.outras.clone()))
                        opacity=move || quadro.with(|q| q.as_ref().map_or(1.0, |q| q.outras).to_string())/>
                    <path class="passagem-blocos" d=move || quadro.with(|q| q.as_ref().map_or_else(String::new, |q| q.tracos.blocos.clone()))/>
                    <path class="passagem-frentes" d=move || quadro.with(|q| q.as_ref().map_or_else(String::new, |q| q.tracos.frentes.clone()))/>
                    <path class="passagem-aberturas" d=move || quadro.with(|q| q.as_ref().map_or_else(String::new, |q| q.tracos.aberturas.clone()))/>
                </svg>
            }
        })}
    }
    .into_any()
}

/// O `style` da camada: a caixa do quadro e a opacidade do instante; sem quadro, escondida.
fn estilo(quadro: Option<&Quadro>) -> String {
    match quadro {
        Some(q) => format!(
            "left:{:.1}px;top:{:.1}px;width:{:.1}px;height:{:.1}px;opacity:{:.3}",
            q.moldura.esquerda,
            q.moldura.topo,
            q.moldura.tela.largura,
            q.moldura.tela.altura,
            q.camada
        ),
        None => "display:none".to_string(),
    }
}

/// Um toque ou uma tecla: pergunta ao `Engolidor` e obedece (engolir, terminar ou cancelar a passagem).
fn tratar(s: CroquiSinais, engolidor: &RefCell<Engolidor>, nome: &str, ev: &Event) {
    let para_tecla = nome.starts_with("key");
    let m = momento(s, ev, para_tecla);
    let agora = agora();
    let resposta = match nome {
        "pointerdown" => {
            let ponteiro = ev.unchecked_ref::<PointerEvent>().pointer_id();
            engolidor.borrow_mut().pressionar(ponteiro, m)
        }
        "pointermove" => {
            let ponteiro = ev.unchecked_ref::<PointerEvent>().pointer_id();
            engolidor.borrow().mover(ponteiro, m)
        }
        "pointerup" => {
            let ponteiro = ev.unchecked_ref::<PointerEvent>().pointer_id();
            engolidor.borrow_mut().soltar(ponteiro, agora, m)
        }
        "pointercancel" => {
            let ponteiro = ev.unchecked_ref::<PointerEvent>().pointer_id();
            engolidor.borrow_mut().cancelar(ponteiro, m)
        }
        "mousedown" | "mouseup" => engolidor.borrow().mouse(agora, m),
        "click" => engolidor.borrow_mut().clicar(agora, m),
        "keydown" => {
            let teclado = ev.unchecked_ref::<KeyboardEvent>();
            let com_modificador = teclado.ctrl_key() || teclado.meta_key() || teclado.alt_key();
            engolidor
                .borrow_mut()
                .tecla_desce(&teclado.key(), teclado.repeat(), com_modificador, m)
        }
        "keyup" => {
            let teclado = ev.unchecked_ref::<KeyboardEvent>();
            engolidor.borrow_mut().tecla_sobe(&teclado.key())
        }
        _ => Resposta::Passa,
    };
    obedecer(resposta, ev, s);
}

/// Onde o evento caiu (e se há passagem em curso). Para tecla, o corpo da página também conta como croqui.
fn momento(s: CroquiSinais, ev: &Event, para_tecla: bool) -> Momento {
    let em_passagem = s
        .passagem
        .try_with_untracked(Option::is_some)
        .unwrap_or(false);
    // Sem passagem, nenhum ramo do `Engolidor` lê `no_croqui`: o `closest` só roda com a passagem em curso.
    let no_croqui = em_passagem
        && ev
            .target()
            .and_then(|alvo| alvo.dyn_into::<Element>().ok())
            .is_some_and(|el| {
                el.closest(".croqui-secao").ok().flatten().is_some()
                    || (para_tecla && matches!(el.tag_name().as_str(), "BODY" | "HTML"))
            });
    Momento {
        em_passagem,
        no_croqui,
    }
}

fn obedecer(resposta: Resposta, ev: &Event, s: CroquiSinais) {
    match resposta {
        Resposta::Passa => {}
        Resposta::Engole => engolir(ev),
        Resposta::EngoleETermina => {
            engolir(ev);
            s.passagem.try_set(None);
        }
        Resposta::PassaECancela => {
            s.passagem.try_set(None);
        }
    }
}

fn engolir(ev: &Event) {
    ev.prevent_default();
    ev.stop_propagation();
}
