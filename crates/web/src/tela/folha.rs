//! A folha do croqui (T1, PR 5a): o `<svg>` em tela cheia, a planta do nível, a tinta da caneta e a barra
//! (nível, desfazer, refazer, ajustar, "Desenhar com o dedo", espessura, salvar). Os eventos do navegador
//! viram `Acao`s da máquina de `crate::croqui_tela`; o que a folha faz com cada ação (converter a tinta,
//! criar as paredes com `editar`, mexer na câmera) fica aqui. A regra do que vira parede está em
//! `croqui::criar`, e a da entrada em `croqui_tela::Entrada`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use croqui::criar::{Onde, Pincel};
use js_sys::{Array, Function, Reflect};
use leptos::prelude::*;
use modelo::{Fase, PontoPlanta};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Element, PointerEvent, ResizeObserver};

use super::Ctx;
use super::abas::{self, CroquiSinais};
use crate::croqui_tela::{self as ct, Acao, Camera, Entrada, OpcaoDeNivel, Quadro, Tela, Tipo};
use crate::gesto::Ponto;

/// As espessuras que a barra oferece (mm).
const ESPESSURAS: [f64; 6] = [90.0, 100.0, 120.0, 150.0, 200.0, 250.0];

/// A borda de 1 px da folha (`.folha` em index.html): o desenho começa dentro dela, então a posição e o
/// tamanho medidos pela caixa descontam a borda.
const BORDA_DA_FOLHA: f64 = 1.0;

/// Onde a folha está na tela (já sem a borda) e o tamanho do desenho.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Medida {
    esquerda: f64,
    topo: f64,
    tela: Tela,
}

/// O que a folha precisa para tratar um evento: o contexto, o projeto da aba, a vista e a tinta em curso.
#[derive(Clone)]
struct Trabalho {
    ctx: Ctx,
    id: u64,
    s: CroquiSinais,
    tela: RwSignal<Tela>,
    /// Os pontos do traço em curso, em pixels da folha. Só a folha mexe neles.
    pontos: Rc<RefCell<Vec<Ponto>>>,
    /// A tinta na tela. Atualizada no máximo uma vez por quadro (ver `agendar_tinta`).
    tinta: RwSignal<Vec<Ponto>>,
    pendente: Rc<Cell<bool>>,
    /// Os ponteiros com contato na folha, a palma inclusive. Enquanto algum estiver, a medida não é solta.
    ativos: Rc<RefCell<BTreeSet<i32>>>,
    /// A medida que vale para o gesto em curso (ver `medida_do_contato`). Só o começo de um gesto e a caneta
    /// a trocam; é solta quando o último contato sai.
    medida: Rc<Cell<Option<Medida>>>,
}

/// A tela do croqui da aba `id`.
#[component]
pub(super) fn Folha(ctx: Ctx, id: u64) -> impl IntoView {
    let Some(s) = abas::sinais_do_croqui(ctx, id) else {
        return view! { <p class="aviso">"Este projeto não está aberto."</p> }.into_any();
    };
    let rev = abas::revisao_da_aba(ctx, id).unwrap_or_else(|| RwSignal::new(0));
    let tela = RwSignal::new(Tela {
        largura: 1000.0,
        altura: 500.0,
    });
    let planta = RwSignal::new(None::<ct::PlantaDoCroqui>);
    let tinta = RwSignal::new(Vec::<Ponto>::new());
    let ativos = Rc::new(RefCell::new(BTreeSet::new()));
    let trabalho = Trabalho {
        ctx,
        id,
        s,
        tela,
        pontos: Rc::new(RefCell::new(Vec::new())),
        tinta,
        pendente: Rc::new(Cell::new(false)),
        ativos: Rc::clone(&ativos),
        medida: Rc::new(Cell::new(None)),
    };
    let entrada = Rc::new(RefCell::new(Entrada::nova(s.dedo.get_untracked())));
    let folha_ref = NodeRef::<leptos::svg::Svg>::new();

    // O tamanho da folha: medido a cada mudança da janela (a câmera não muda com isso), e nunca no meio de
    // um traço. A primeira medida sai do efeito abaixo, que roda com a folha já na página.
    let ouvinte = {
        let entrada = Rc::clone(&entrada);
        leptos::prelude::window_event_listener(leptos::ev::resize, move |_| {
            medir(tela, folha_ref, &entrada)
        })
    };
    on_cleanup(move || ouvinte.remove());

    // A folha muda de tamanho sem janela nova (a faixa, a barra e o aviso mudam a altura da seção): o
    // observador mede de novo, menos no meio de um traço (ver `medir`). Fica num `StoredValue` local e é
    // desligado ao sair da folha.
    let observador = {
        let entrada = Rc::clone(&entrada);
        let chamada = Closure::<dyn FnMut(Array)>::new(move |_entradas: Array| {
            medir(tela, folha_ref, &entrada)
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

    // A primeira vez que a folha aparece: mede o tamanho real e, com ele, a câmera e o nível iniciais (ver
    // `abas::iniciar_croqui`). Sem isso a folha ficava com 1000 x 500 até o primeiro toque, e a planta pulava.
    Effect::new({
        let entrada = Rc::clone(&entrada);
        move |_| {
            medir(tela, folha_ref, &entrada);
            if let Some(el) = folha_ref.get_untracked() {
                observador.with_value(|guardado| {
                    if let Some((observador, _)) = guardado {
                        observador.observe(&el);
                    }
                });
            }
            abas::iniciar_croqui(ctx, id, tela.get_untracked());
        }
    });

    // A falha do aparelho (a fila parou) aparece na folha, como falha que a pessoa fecha com o "×". Cada
    // erro aparece uma vez (ver `abas::avisar_parada_do_aparelho`), então montar a folha de novo não o repete.
    Effect::new(move |_| {
        if let Some(erro) = ctx.situacao.get().erro {
            abas::avisar_parada_do_aparelho(ctx, id, super::texto_da_falha_do_aparelho(&erro));
        }
    });

    // A planta só é refeita quando o projeto muda ou o nível muda, nunca a cada movimento da câmera.
    Effect::new(move |_| {
        let _ = rev.get();
        let nivel = s.nivel.get();
        planta.set(abas::ler(ctx, id, |p, _| ct::planta_do_nivel(p, nivel)).flatten());
    });

    let ao_pressionar = {
        let t = trabalho.clone();
        let entrada = Rc::clone(&entrada);
        move |ev: PointerEvent| {
            let Some(el) = elemento(&ev) else { return };
            let Some(tipo) = tipo_do(&ev) else { return };
            let _ = el.set_pointer_capture(ev.pointer_id());
            if tipo == Tipo::Caneta {
                abas::caneta_chegou(t.ctx);
            }
            // Antes de a máquina ver o contato: um gesto já em curso (um dedo navegando, um traço) mantém a medida.
            let em_gesto = entrada.borrow().em_gesto();
            let medida =
                medida_do_contato(&t, &el, ev.pointer_id(), tipo == Tipo::Caneta, em_gesto);
            let quadro = Quadro {
                camera: t.s.camera.get_untracked(),
                tela: medida.tela,
                agora: ev.time_stamp(),
            };
            entrada
                .borrow_mut()
                .definir_dedo_desenha(t.s.dedo.get_untracked());
            let acoes = entrada.borrow_mut().pressionar(
                ev.pointer_id(),
                tipo,
                ponto_na_folha(medida, &ev),
                quadro,
            );
            aplicar(&t, acoes);
        }
    };

    let ao_mover = {
        let t = trabalho.clone();
        let entrada = Rc::clone(&entrada);
        move |ev: PointerEvent| {
            let Some(el) = elemento(&ev) else { return };
            let medida = medida_vigente(&t, &el);
            // Os eventos coalescidos (o iPad junta vários por quadro) entram um a um, para a tinta não ficar quadrada.
            for evento in eventos_coalescidos(&ev) {
                let quadro = Quadro {
                    camera: t.s.camera.get_untracked(),
                    tela: medida.tela,
                    agora: evento.time_stamp(),
                };
                let acoes = entrada.borrow_mut().mover(
                    evento.pointer_id(),
                    ponto_na_folha(medida, &evento),
                    quadro,
                );
                aplicar(&t, acoes);
            }
        }
    };

    let ao_soltar = {
        let t = trabalho.clone();
        let entrada = Rc::clone(&entrada);
        move |ev: PointerEvent| {
            let Some(el) = elemento(&ev) else { return };
            let _ = el.release_pointer_capture(ev.pointer_id());
            let quadro = Quadro {
                camera: t.s.camera.get_untracked(),
                tela: medida_vigente(&t, &el).tela,
                agora: ev.time_stamp(),
            };
            let acoes = entrada.borrow_mut().soltar(ev.pointer_id(), quadro);
            aplicar(&t, acoes);
            contato_saiu(&t, &entrada, &el, ev.pointer_id());
        }
    };

    let ao_cancelar = {
        let t = trabalho.clone();
        let entrada = Rc::clone(&entrada);
        move |ev: PointerEvent| cancelar_contato(&t, &entrada, &ev)
    };

    // O navegador tirou a captura do ponteiro (fim do toque, outra janela, troca de aba): o contato acabou.
    // Depois de `soltar` não tem efeito, porque a máquina já não conhece o ponteiro.
    let ao_perder_captura = {
        let t = trabalho.clone();
        let entrada = Rc::clone(&entrada);
        move |ev: PointerEvent| cancelar_contato(&t, &entrada, &ev)
    };

    // A faixa fica dentro da caixa da folha (posição absoluta): mostrar um aviso não empurra a folha. Só a
    // falha tem "×", e só esse botão recebe toque.
    let t_salvar_id = id;

    view! {
        <section class="croqui-secao">
            <div class="croqui-barra">
                {move || {
                    let _ = rev.get();
                    let atual = s.nivel.get();
                    let opcoes = abas::ler(ctx, id, |p, _| ct::opcoes_de_nivel(p)).unwrap_or_default();
                    (opcoes.len() > 1).then(|| seletor_de_nivel(ctx, id, s, tela, opcoes, atual))
                }}
                {move || {
                    let _ = rev.get();
                    let desfazer = abas::nome_do_desfazer(ctx, id);
                    let rotulo = desfazer
                        .as_ref()
                        .map(|nome| format!("Desfazer {nome}"))
                        .unwrap_or_else(|| "Desfazer".to_owned());
                    view! {
                        <button
                            class="botao secundario"
                            disabled=desfazer.is_none()
                            aria-label=rotulo
                            on:click=move |_| abas::desfazer(ctx, id)
                        >
                            "Desfazer"
                        </button>
                    }
                }}
                {move || {
                    let _ = rev.get();
                    let refazer = abas::nome_do_refazer(ctx, id);
                    let rotulo = refazer
                        .as_ref()
                        .map(|nome| format!("Refazer {nome}"))
                        .unwrap_or_else(|| "Refazer".to_owned());
                    view! {
                        <button
                            class="botao secundario"
                            disabled=refazer.is_none()
                            aria-label=rotulo
                            on:click=move |_| abas::refazer(ctx, id)
                        >
                            "Refazer"
                        </button>
                    }
                }}
                <button
                    class="botao secundario"
                    on:click=move |_| ajustar(ctx, id, s, tela.get_untracked())
                >
                    "Ajustar"
                </button>
                <button
                    class="botao secundario"
                    aria-pressed=move || if s.dedo.get() { "true" } else { "false" }
                    on:click=move |_| {
                        s.dedo.update(|ligado| *ligado = !*ligado);
                        s.dedo_manual.set(true);
                    }
                >
                    "Desenhar com o dedo"
                </button>
                <label class="rotulo-campo rotulo-curto">
                    "Espessura (mm)"
                    <select
                        class="campo"
                        on:change=move |ev| {
                            if let Ok(valor) = event_target_value(&ev).parse::<f64>() {
                                s.espessura.set(valor);
                            }
                        }
                    >
                        {ESPESSURAS
                            .iter()
                            .map(|valor| {
                                let valor = *valor;
                                view! {
                                    <option
                                        value=valor.to_string()
                                        selected=move || s.espessura.get() == valor
                                    >
                                        {valor.to_string()}
                                    </option>
                                }
                            })
                            .collect_view()}
                    </select>
                </label>
                {move || {
                    let _ = rev.get();
                    let pendentes = abas::alteracoes_pendentes(ctx, t_salvar_id);
                    (!abas::somente_leitura(ctx, t_salvar_id)).then(|| {
                        view! {
                            <button class="botao" on:click=move |_| {
                                let _ = abas::salvar_id(ctx, t_salvar_id);
                            }>
                                {if pendentes { "Salvar alterações" } else { "Salvar" }}
                            </button>
                        }
                    })
                }}
            </div>
            <div class="folha-caixa">
                <div class="faixas-folha">
                    {move || s.falha.get().map(|falha| {
                        view! {
                            <div class="faixa-folha faixa-falha" role="status">
                                <span>{falha.texto}</span>
                                <button
                                    type="button"
                                    class="faixa-fechar"
                                    aria-label="Fechar aviso"
                                    on:click=move |_| abas::fechar_aviso_da_folha(ctx, id)
                                >
                                    "×"
                                </button>
                            </div>
                        }
                    })}
                    {move || s.aviso.get().map(|aviso| {
                        view! {
                            <div class="faixa-folha" role="status">
                                <span>{aviso.texto}</span>
                            </div>
                        }
                    })}
                </div>
                <svg
                    class="folha"
                    node_ref=folha_ref
                    aria-label="Folha do croqui: desenhe as paredes com a caneta"
                    on:pointerdown=ao_pressionar
                    on:pointermove=ao_mover
                    on:pointerup=ao_soltar
                    on:pointercancel=ao_cancelar
                    on:lostpointercapture=ao_perder_captura
                >
                    <g class="grade">
                        {move || {
                            let g = ct::grade(s.camera.get(), tela.get());
                            let altura = tela.get().altura;
                            let largura = tela.get().largura;
                            let mut linhas: Vec<AnyView> = Vec::new();
                            for linha in g.verticais {
                                let classe = if linha.forte { "grade-forte" } else { "grade-fina" };
                                linhas.push(
                                    view! { <line class=classe x1=linha.posicao y1="0" x2=linha.posicao y2=altura /> }.into_any(),
                                );
                            }
                            for linha in g.horizontais {
                                let classe = if linha.forte { "grade-forte" } else { "grade-fina" };
                                linhas.push(
                                    view! { <line class=classe x1="0" y1=linha.posicao x2=largura y2=linha.posicao /> }.into_any(),
                                );
                            }
                            linhas
                        }}
                    </g>
                    <g
                        class="camera"
                        transform=move || {
                            let (escala, x, y) = s.camera.get().transformacao_do_svg(tela.get());
                            format!("matrix({escala} 0 0 {escala} {x} {y})")
                        }
                    >
                        {move || {
                            planta.get().map(|p| {
                                view! {
                                    <image
                                        class="planta-croqui"
                                        href=p.url
                                        x=p.x
                                        y=p.y
                                        width=p.largura
                                        height=p.altura
                                        preserveAspectRatio="none"
                                        data-formas=p.formas.to_string()
                                    />
                                }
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
                    <g class="cotas"></g>
                </svg>
                {move || {
                    let _ = rev.get();
                    let vazio = abas::ler(ctx, id, |p, _| p.paredes().is_empty()).unwrap_or(false);
                    vazio.then(|| view! {
                        <p class="dica-folha">{ct::texto_da_dica(s.dedo.get())}</p>
                    })
                }}
            </div>
        </section>
    }
    .into_any()
}

/// O seletor de nível (só com mais de um nível ou com "Sem nível").
fn seletor_de_nivel(
    ctx: Ctx,
    id: u64,
    s: CroquiSinais,
    tela: RwSignal<Tela>,
    opcoes: Vec<OpcaoDeNivel>,
    atual: Option<modelo::Id<modelo::Nivel>>,
) -> AnyView {
    let posicoes: Vec<Option<modelo::Id<modelo::Nivel>>> = opcoes.iter().map(|o| o.nivel).collect();
    view! {
        <label class="rotulo-campo rotulo-curto">
            "Nível"
            <select
                class="campo"
                on:change=move |ev| {
                    let Ok(indice) = event_target_value(&ev).parse::<usize>() else {
                        return;
                    };
                    let Some(nivel) = posicoes.get(indice).copied() else {
                        return;
                    };
                    s.nivel.set(nivel);
                    ajustar(ctx, id, s, tela.get_untracked());
                }
            >
                {opcoes
                    .iter()
                    .enumerate()
                    .map(|(indice, opcao)| {
                        view! {
                            <option value=indice.to_string() selected=opcao.nivel == atual>
                                {opcao.nome.clone()}
                            </option>
                        }
                    })
                    .collect_view()}
            </select>
        </label>
    }
    .into_any()
}

/// "Ajustar": a câmera enquadra as paredes do nível (ou 8 x 6 m, sem paredes).
fn ajustar(ctx: Ctx, id: u64, s: CroquiSinais, tela: Tela) {
    let nivel = s.nivel.get_untracked();
    let caixa = abas::ler(ctx, id, |p, _| ct::caixa_do_nivel(p, nivel)).flatten();
    s.camera.set(Camera::enquadrar(caixa, tela));
}

/// Aplica as ações da máquina na folha.
fn aplicar(t: &Trabalho, acoes: Vec<Acao>) {
    for acao in acoes {
        match acao {
            Acao::Comecar(ponto) => {
                // Um traço novo tira o aviso de informação; a falha só sai pelo "×" ou por um salvar que dê certo.
                if t.s.aviso.get_untracked().is_some() {
                    t.s.aviso.set(None);
                }
                {
                    let mut pontos = t.pontos.borrow_mut();
                    pontos.clear();
                    pontos.push(ponto);
                }
                t.tinta.set(vec![ponto]);
            }
            Acao::Tinta(novos) => {
                t.pontos.borrow_mut().extend(novos);
                agendar_tinta(t);
            }
            Acao::Desistir => {
                t.pontos.borrow_mut().clear();
                t.tinta.set(Vec::new());
            }
            Acao::Terminar => {
                let pontos: Vec<Ponto> = std::mem::take(&mut *t.pontos.borrow_mut());
                t.tinta.set(Vec::new());
                let camera = t.s.camera.get_untracked();
                let tela = t.tela.get_untracked();
                let mundo: Vec<PontoPlanta> =
                    pontos.iter().map(|p| camera.para_mundo(*p, tela)).collect();
                concluir_traco(t, mundo);
            }
            Acao::Camera(nova) => t.s.camera.set(nova),
            // Na T1 (5a) o toque não faz nada: a ferramenta de porta, janela e apagar vem no PR 6b.
            Acao::Toque(_) => {}
        }
    }
}

/// Redesenha a tinta no máximo uma vez por quadro (a tinta de um traço pode chegar em dezenas de eventos).
fn agendar_tinta(t: &Trabalho) {
    if t.pendente.get() {
        return;
    }
    t.pendente.set(true);
    let t = t.clone();
    let quadro = wasm_bindgen::closure::Closure::once_into_js(move || {
        t.pendente.set(false);
        let pontos = t.pontos.borrow().clone();
        t.tinta.set(pontos);
    });
    if let Some(janela) = web_sys::window() {
        let _ = janela.request_animation_frame(quadro.unchecked_ref::<Function>());
    }
}

/// O traço vira parede: `editar` com `criar_paredes`. Recusa ou aviso aparecem na faixa da folha.
fn concluir_traco(t: &Trabalho, mundo: Vec<PontoPlanta>) {
    let camera = t.s.camera.get_untracked();
    let tolerancia = ct::tolerancia_mm(camera.px_por_mm);
    let encaixe = ct::encaixe_mm(camera.px_por_mm);
    let onde = Onde {
        ambiente: None,
        nivel: t.s.nivel.get_untracked(),
    };
    let pincel = Pincel {
        espessura: t.s.espessura.get_untracked(),
        altura: None,
        fase: Fase::Existente,
    };
    let resultado = abas::editar(t.ctx, t.id, |projeto, do_croqui| {
        let (feito, registro) = croqui::criar::criar_paredes(
            projeto, &mundo, tolerancia, encaixe, onde, &pincel, do_croqui,
        )?;
        do_croqui.extend(feito.paredes.iter().copied());
        Ok((feito, registro))
    });
    match resultado {
        Ok(feito) => {
            // Depois do primeiro traço, o nível escolhido é o da parede criada.
            if let Some(primeira) = feito.paredes.first().copied() {
                let nivel = abas::ler(t.ctx, t.id, |p, _| {
                    ct::nivel_da_parede_na_folha(p, primeira)
                })
                .flatten();
                if nivel.is_some() {
                    t.s.nivel.set(nivel);
                }
            }
            if !feito.avisos.is_empty() {
                abas::avisar_folha(t.ctx, t.id, feito.avisos.join(" "));
            }
        }
        Err(motivo) => abas::avisar_folha(t.ctx, t.id, motivo),
    }
}

/// O elemento que recebeu o evento de ponteiro (a folha).
fn elemento(ev: &PointerEvent) -> Option<Element> {
    ev.current_target()?.dyn_into::<Element>().ok()
}

/// A medida da folha pela caixa do elemento (com a borda descontada).
fn medida_do_elemento(el: &Element) -> Medida {
    let caixa = el.get_bounding_client_rect();
    Medida {
        esquerda: caixa.left() + BORDA_DA_FOLHA,
        topo: caixa.top() + BORDA_DA_FOLHA,
        tela: Tela {
            largura: (caixa.width() - 2.0 * BORDA_DA_FOLHA).max(0.0),
            altura: (caixa.height() - 2.0 * BORDA_DA_FOLHA).max(0.0),
        },
    }
}

/// A medida que vale agora: a congelada, se há contato, ou a da caixa.
fn medida_vigente(t: &Trabalho, el: &Element) -> Medida {
    t.medida.get().unwrap_or_else(|| medida_do_elemento(el))
}

/// Um contato começou. Uma caneta sempre mede de novo, mesmo com a palma apoiada (a folha pode ter mudado de
/// lugar desde a palma). Um dedo, o mouse ou um toque sem gesto em curso também medem e congelam a medida
/// (`em_gesto` é false). Com um gesto em curso, a medida do começo dele vale e a tela não se mexe: a folha
/// não pula no meio do gesto. A medida só é solta quando o último contato sai (ver `contato_saiu`).
fn medida_do_contato(
    t: &Trabalho,
    el: &Element,
    ponteiro: i32,
    caneta: bool,
    em_gesto: bool,
) -> Medida {
    t.ativos.borrow_mut().insert(ponteiro);
    if caneta || !em_gesto {
        let medida = medida_do_elemento(el);
        t.medida.set(Some(medida));
        if t.tela.get_untracked() != medida.tela {
            t.tela.set(medida.tela);
        }
        return medida;
    }
    medida_vigente(t, el)
}

/// Um contato acabou (soltou, cancelou ou perdeu a captura). A medida congelada só sai quando o último contato
/// sai: a palma que fica continua sendo contato, e a medida não é solta com ele na folha. Quando não há mais
/// gesto em curso, a folha mede de novo (o que mudou durante o gesto entra agora).
fn contato_saiu(t: &Trabalho, entrada: &RefCell<Entrada>, el: &Element, ponteiro: i32) {
    let sem_contato = {
        let mut ativos = t.ativos.borrow_mut();
        ativos.remove(&ponteiro);
        ativos.is_empty()
    };
    if sem_contato {
        t.medida.set(None);
    }
    if !entrada.borrow().em_gesto() {
        medir_elemento(t.tela, el);
    }
}

/// Cancela o contato do ponteiro (pointercancel, ou captura perdida).
fn cancelar_contato(t: &Trabalho, entrada: &RefCell<Entrada>, ev: &PointerEvent) {
    let Some(el) = elemento(ev) else { return };
    let quadro = Quadro {
        camera: t.s.camera.get_untracked(),
        tela: medida_vigente(t, &el).tela,
        agora: ev.time_stamp(),
    };
    let acoes = entrada.borrow_mut().cancelar(ev.pointer_id(), quadro);
    aplicar(t, acoes);
    contato_saiu(t, entrada, &el, ev.pointer_id());
}

/// Mede a folha (a janela mudou de tamanho, a folha mudou de tamanho, ou acabou de aparecer). Não mede no meio
/// de um gesto (traço ou navegação): a tela fica como está até o gesto acabar (ver `medida_do_contato` e
/// `contato_saiu`). Uma palma apoiada conta como navegação (a máquina de `Entrada` a trata assim), então a
/// tela só se atualiza quando ela sai ou quando a caneta chega e mede de novo.
fn medir(tela: RwSignal<Tela>, folha: NodeRef<leptos::svg::Svg>, entrada: &RefCell<Entrada>) {
    if entrada.borrow().em_gesto() {
        return;
    }
    let Some(el) = folha.get_untracked() else {
        return;
    };
    medir_elemento(tela, &el);
}

/// Põe a medida da caixa do elemento no sinal da tela (só quando muda).
fn medir_elemento(tela: RwSignal<Tela>, el: &Element) {
    let medida = medida_do_elemento(el);
    if tela.get_untracked() != medida.tela {
        tela.set(medida.tela);
    }
}

/// O ponto do evento dentro da folha, em pixels, pela medida (já sem a borda).
fn ponto_na_folha(medida: Medida, ev: &PointerEvent) -> Ponto {
    Ponto {
        x: f64::from(ev.client_x()) - medida.esquerda,
        y: f64::from(ev.client_y()) - medida.topo,
    }
}

/// O tipo do ponteiro: caneta, dedo, ou mouse com o botão esquerdo. Outros botões e tipos não contam.
fn tipo_do(ev: &PointerEvent) -> Option<Tipo> {
    match ev.pointer_type().as_str() {
        "pen" => Some(Tipo::Caneta),
        "touch" => Some(Tipo::Dedo),
        "mouse" if ev.button() == 0 => Some(Tipo::Mouse),
        _ => None,
    }
}

/// Os eventos coalescidos do evento (`getCoalescedEvents`, quando o navegador tem), para a tinta não sair
/// quadrada. Sem a função, o próprio evento.
fn eventos_coalescidos(ev: &PointerEvent) -> Vec<PointerEvent> {
    let metodo = Reflect::get(ev, &JsValue::from_str("getCoalescedEvents"))
        .ok()
        .and_then(|valor| valor.dyn_into::<Function>().ok());
    if let Some(metodo) = metodo
        && let Ok(lista) = metodo.call0(ev)
        && let Ok(lista) = lista.dyn_into::<Array>()
    {
        let eventos: Vec<PointerEvent> = lista
            .iter()
            .filter_map(|item| item.dyn_into::<PointerEvent>().ok())
            .collect();
        if !eventos.is_empty() {
            return eventos;
        }
    }
    vec![ev.clone()]
}
