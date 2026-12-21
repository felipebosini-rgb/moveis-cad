//! As telas do iPad (Leptos, em português): a tela inicial com o botão de abrir o `.axarq`,
//! o resumo do projeto, a planta com arrastar e pinça, e o rodapé.
//!
//! Os alvos de toque têm pelo menos 44 px. A área da planta é a única com `touch-action: none`
//! (o CSS está em `index.html`), para a página não rolar nem dar zoom enquanto se desenha.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use leptos::prelude::*;
use leptos::reactive::owner::LocalStorage;
use leptos::task::spawn_local;
use modelo::Projeto;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Element, PointerEvent};

use crate::abrir::{Aberto, LIMITES_IPAD, abrir_bytes, verificar_tamanho};
use crate::gesto::{Gestos, Ponto, Vista};
use crate::orbita::Orbita;
use crate::planta::{self, PlantaSvg};
use crate::relogio::RelogioNavegador;
use crate::resumo::Resumo;

/// O que a tela mostra agora.
#[derive(Clone, Debug)]
enum Estado {
    Inicial,
    Carregando,
    Aberto(Box<Visto>),
    Erro(String),
}

/// Um projeto aberto, já convertido em texto e em planta para a tela. O projeto fica guardado
/// (em `Arc`) para a vista 3D, que monta a cena dele quando a aba é escolhida.
#[derive(Clone, Debug)]
struct Visto {
    resumo: Resumo,
    planta: Result<PlantaSvg, String>,
    avisos: Vec<String>,
    projeto: Arc<Projeto>,
}

impl Visto {
    fn de(aberto: Aberto) -> Visto {
        Visto {
            resumo: Resumo::de(&aberto.projeto),
            planta: planta::gerar(&aberto.projeto).map_err(|motivo| motivo.mensagem().to_owned()),
            avisos: aberto.avisos,
            projeto: Arc::new(aberto.projeto),
        }
    }
}

/// Qual vista do projeto aberto está na tela.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Aba {
    Planta,
    Tres,
}

/// A marca de `aria-selected` de uma aba.
fn marca(selecionada: bool) -> &'static str {
    if selecionada { "true" } else { "false" }
}

/// A cena 3D do projeto aberto: montada na primeira ida à aba 3D e guardada até o projeto ser
/// fechado (não se remonta a cada volta). Fora do navegador não há vista 3D, então não há cena.
#[cfg(target_arch = "wasm32")]
type Cena3d = Option<crate::vista_3d::CenaDaVista>;
#[cfg(not(target_arch = "wasm32"))]
type Cena3d = ();

/// O corpo da vista 3D: no navegador, o canvas com WebGPU, com a cena e a órbita guardadas no
/// projeto aberto; fora dele (só nos testes do Linux), uma frase no lugar.
#[cfg(target_arch = "wasm32")]
fn corpo_3d(
    projeto: &Projeto,
    cena: StoredValue<Cena3d, LocalStorage>,
    orbita: RwSignal<Orbita>,
) -> AnyView {
    let pronta = match cena.get_value() {
        Some(pronta) => pronta,
        None => {
            let nova = crate::vista_3d::CenaDaVista::montar(projeto);
            cena.set_value(Some(nova.clone()));
            nova
        }
    };
    view! { <crate::vista_3d::Vista3d cena=pronta orbita=orbita /> }.into_any()
}

#[cfg(not(target_arch = "wasm32"))]
fn corpo_3d(
    _projeto: &Projeto,
    _cena: StoredValue<Cena3d, LocalStorage>,
    _orbita: RwSignal<Orbita>,
) -> AnyView {
    view! { <p class="aviso">"A vista 3D só existe no navegador."</p> }.into_any()
}

/// Lê os bytes de um arquivo escolhido (o `File` do navegador).
async fn ler_bytes(arquivo: &web_sys::File) -> Result<Vec<u8>, String> {
    let buffer = JsFuture::from(arquivo.array_buffer())
        .await
        .map_err(|_| "Não foi possível ler o arquivo escolhido.".to_owned())?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

/// O elemento que recebeu o evento de ponteiro (a área da planta).
fn elemento_do_evento(ev: &PointerEvent) -> Option<Element> {
    ev.current_target()?.dyn_into::<Element>().ok()
}

/// A posição do ponteiro dentro da área da planta, em pixels.
fn ponto_na_area(el: &Element, ev: &PointerEvent) -> Ponto {
    let caixa = el.get_bounding_client_rect();
    Ponto {
        x: f64::from(ev.client_x()) - caixa.left(),
        y: f64::from(ev.client_y()) - caixa.top(),
    }
}

/// A tela inteira: cabeçalho com o botão de abrir, o corpo conforme o estado, e o rodapé.
#[component]
pub fn App() -> impl IntoView {
    let estado = RwSignal::new(Estado::Inicial);
    // Cada escolha ganha um número. Um resultado só vale se ainda for da última escolha: se a
    // pessoa escolheu outro arquivo depois, a abertura antiga que terminar por último é ignorada.
    let geracao = Rc::new(Cell::new(0_u64));

    let ao_escolher = move |ev: web_sys::Event| {
        let Some(entrada) = ev
            .target()
            .and_then(|alvo| alvo.dyn_into::<web_sys::HtmlInputElement>().ok())
        else {
            return;
        };
        let arquivo = entrada.files().and_then(|lista| lista.get(0));
        // Limpa a escolha (o `File` já está na mão): assim o mesmo arquivo pode ser escolhido de
        // novo, porque o `change` não dispara para um valor que não mudou.
        entrada.set_value("");
        let Some(arquivo) = arquivo else {
            return;
        };
        let minha = geracao.get() + 1;
        geracao.set(minha);
        // Antes de ler o arquivo: um `.axarq` de vários GB não vira memória nenhuma.
        if let Err(motivo) = verificar_tamanho(arquivo.size().max(0.0) as u64, &LIMITES_IPAD) {
            estado.set(Estado::Erro(motivo));
            return;
        }
        estado.set(Estado::Carregando);
        let geracao = Rc::clone(&geracao);
        spawn_local(async move {
            let nova = match ler_bytes(&arquivo).await {
                Ok(bytes) => match abrir_bytes(&bytes, Arc::new(RelogioNavegador)) {
                    Ok(aberto) => Estado::Aberto(Box::new(Visto::de(aberto))),
                    Err(motivo) => Estado::Erro(motivo),
                },
                Err(motivo) => Estado::Erro(motivo),
            };
            if geracao.get() == minha {
                estado.set(nova);
            }
        });
    };

    view! {
        <header class="barra">
            <h1>"Axiordos Arq"</h1>
            <label class="botao">
                "Abrir projeto (.axarq)"
                <input type="file" accept=".axarq" class="escolher" on:change=ao_escolher />
            </label>
        </header>
        <main class="corpo">
            {move || match estado.get() {
                Estado::Inicial => view! {
                    <section class="inicio">
                        <p>
                            "Escolha um arquivo .axarq (do Arquivos, do iCloud ou de uma mensagem) "
                            "para ver o resumo e a planta do projeto."
                        </p>
                    </section>
                }
                .into_any(),
                Estado::Carregando => view! { <p class="aviso">"Abrindo o projeto…"</p> }.into_any(),
                Estado::Erro(motivo) => view! {
                    <p class="erro" role="alert">{motivo}</p>
                }
                .into_any(),
                Estado::Aberto(visto) => view! { <ProjetoAberto visto=*visto /> }.into_any(),
            }}
        </main>
        <footer class="rodape">"Aberto só nesta sessão; nada é guardado ainda"</footer>
    }
}

/// O resumo, os avisos e a escolha entre a planta e a vista 3D de um projeto aberto.
#[component]
fn ProjetoAberto(visto: Visto) -> impl IntoView {
    let linhas = visto.resumo.linhas();
    let avisos = visto.avisos;
    let planta = visto.planta;
    let projeto = visto.projeto;
    let aba = RwSignal::new(Aba::Planta);
    // A órbita e a cena 3D são do projeto aberto: voltar à aba 3D mostra a mesma vista, sem montar
    // a cena de novo.
    let orbita = RwSignal::new(Orbita::INICIAL);
    let cena3d = StoredValue::new_local(Cena3d::default());
    view! {
        <section class="resumo" class:oculto=move || aba.get() == Aba::Tres>
            <h2>"Resumo"</h2>
            <dl>
                {linhas
                    .into_iter()
                    .map(|(rotulo, valor)| {
                        view! {
                            <div class="linha">
                                <dt>{rotulo}</dt>
                                <dd>{valor}</dd>
                            </div>
                        }
                    })
                    .collect_view()}
            </dl>
        </section>
        {(!avisos.is_empty()).then(|| {
            view! {
                <p class="avisos" class:oculto=move || aba.get() == Aba::Tres>{avisos.join(" ")}</p>
            }
        })}
        <nav class="abas" role="tablist" aria-label="Vista do projeto">
            <button
                type="button"
                role="tab"
                class="aba"
                aria-selected=move || marca(aba.get() == Aba::Planta)
                on:click=move |_| aba.set(Aba::Planta)
            >
                "Planta"
            </button>
            <button
                type="button"
                role="tab"
                class="aba"
                aria-selected=move || marca(aba.get() == Aba::Tres)
                on:click=move |_| aba.set(Aba::Tres)
            >
                "3D"
            </button>
        </nav>
        {move || match aba.get() {
            Aba::Planta => match planta.clone() {
                Ok(planta) => view! { <Planta planta=planta /> }.into_any(),
                Err(motivo) => view! { <p class="aviso">{motivo}</p> }.into_any(),
            },
            Aba::Tres => corpo_3d(&projeto, cena3d, orbita),
        }}
    }
}

/// A planta do primeiro nível, com arrastar (um dedo ou caneta) e pinça (dois dedos).
#[component]
fn Planta(planta: PlantaSvg) -> impl IntoView {
    let vista = RwSignal::new(Vista::AJUSTADA);
    // Os ponteiros da área: fica num Rc porque os três manipuladores de evento o compartilham.
    let gestos = Rc::new(RefCell::new(Gestos::default()));
    let url = planta::url_do_svg(&planta.svg);
    let formas = planta.formas.to_string();
    // A pessoa precisa saber qual nível está vendo (o subsolo, se for ele, não é o térreo).
    let rotulo = format!("Planta: {}", planta.nivel);
    let alternativo = rotulo.clone();

    let g_pressionar = Rc::clone(&gestos);
    let ao_pressionar = move |ev: PointerEvent| {
        let Some(el) = elemento_do_evento(&ev) else {
            return;
        };
        let _ = el.set_pointer_capture(ev.pointer_id());
        let ponto = ponto_na_area(&el, &ev);
        g_pressionar
            .borrow_mut()
            .pressionar(ev.pointer_id(), ponto, vista.get_untracked());
    };

    let g_mover = Rc::clone(&gestos);
    let ao_mover = move |ev: PointerEvent| {
        let Some(el) = elemento_do_evento(&ev) else {
            return;
        };
        let ponto = ponto_na_area(&el, &ev);
        let largura = f64::from(el.client_width());
        let altura = f64::from(el.client_height());
        let nova = g_mover
            .borrow_mut()
            .mover(ev.pointer_id(), ponto, largura, altura);
        if let Some(nova) = nova {
            vista.set(nova);
        }
    };

    let g_soltar = Rc::clone(&gestos);
    let ao_soltar = move |ev: PointerEvent| {
        let Some(el) = elemento_do_evento(&ev) else {
            return;
        };
        let _ = el.release_pointer_capture(ev.pointer_id());
        g_soltar
            .borrow_mut()
            .soltar(ev.pointer_id(), vista.get_untracked());
    };
    let ao_cancelar = ao_soltar.clone();

    let estilo = move || {
        let v = vista.get();
        format!(
            "transform: translate({}px, {}px) scale({});",
            v.x, v.y, v.zoom
        )
    };

    view! {
        <section class="planta-secao">
            <h2 class="planta-nivel">{rotulo}</h2>
            <div class="planta-barra">
                <p class="dica">"Arraste com o dedo ou a caneta. Pince com dois dedos para ampliar."</p>
                <button class="botao secundario" on:click=move |_| vista.set(Vista::AJUSTADA)>
                    "Ajustar"
                </button>
            </div>
            <div
                class="palco"
                on:pointerdown=ao_pressionar
                on:pointermove=ao_mover
                on:pointerup=ao_soltar
                on:pointercancel=ao_cancelar
            >
                <div class="lamina" style=estilo>
                    <img
                        class="planta-img"
                        src=url
                        alt=alternativo
                        draggable="false"
                        data-formas=formas
                    />
                </div>
            </div>
        </section>
    }
}
