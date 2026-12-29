//! A folha do croqui (T1, PR 5a): o `<svg>` em tela cheia, a planta do nível, a tinta da caneta e a barra
//! (nível, desfazer, refazer, ajustar, "Desenhar com o dedo", espessura, salvar). Os eventos do navegador
//! viram `Acao`s da máquina de `crate::croqui_tela`; o que a folha faz com cada ação (converter a tinta,
//! criar as paredes com `editar`, mexer na câmera) fica aqui. A regra do que vira parede está em
//! `croqui::criar`, e a da entrada em `croqui_tela::Entrada`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use croqui::criar::{Onde, Pincel};
use croqui::itens::{Item, ModeloDeAbertura};
use croqui::medidas::{Alvo, Cota, Previa, Situacao, Trava};
use js_sys::{Array, Function, Reflect};
use leptos::prelude::*;
use leptos::reactive::owner::LocalStorage;
use modelo::{Abertura, Fase, Id, LadoPorta, Nivel, Parede, PontoPlanta, Projeto};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Element, KeyboardEvent, PointerEvent, ResizeObserver};

use super::Ctx;
use super::abas::{self, CroquiSinais, GestoDesfazivel, TracoDoGesto};
use super::painel::{
    Acao as AcaoDoPainel, Painel, Quando, barra_de_ferramentas, botoes_da_parede_nova, painel_view,
};
use crate::croqui_tela::{
    self as ct, Acao, Camera, CampoDeValor, CotaDaTela, Entrada, Ferramenta, OpcaoDeNivel, Quadro,
    Tela, Tipo,
};
use crate::gesto::Ponto;

/// As espessuras que a barra oferece (mm).
pub(super) const ESPESSURAS: [f64; 6] = [90.0, 100.0, 120.0, 150.0, 200.0, 250.0];

/// Quanto tempo as outras medidas que uma correção mudou ficam destacadas na folha (ms).
const DESTAQUE_MS: u64 = 6_000;

/// A etiqueta de um cômodo na folha: o nome e a área (em mm²), e o contorno (mm) para achar o ponto e o lugar.
#[derive(Clone, Debug, PartialEq)]
struct RotuloComodo {
    nome: String,
    area_mm2: f64,
    contorno: Vec<PontoPlanta>,
}

/// A borda de 1 px da folha (`.folha` em index.html): o desenho começa dentro dela, então a posição e o
/// tamanho medidos pela caixa descontam a borda.
const BORDA_DA_FOLHA: f64 = 1.0;

/// Onde a folha está na tela (já sem a borda) e o tamanho do desenho.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Medida {
    pub(super) esquerda: f64,
    pub(super) topo: f64,
    pub(super) tela: Tela,
}

/// O que a folha precisa para tratar um evento: o contexto, o projeto da aba, a vista e a tinta em curso.
#[derive(Clone)]
struct Trabalho {
    ctx: Ctx,
    id: u64,
    s: CroquiSinais,
    tela: RwSignal<Tela>,
    /// O desenho da planta do nível (o que a passagem leva para a parede).
    planta: RwSignal<Option<ct::PlantaDoCroqui>>,
    /// A revisão do projeto (a que o painel guarda ao abrir).
    rev: RwSignal<u64>,
    /// A ferramenta da barra e o painel aberto sobre a folha.
    ferramenta: RwSignal<Ferramenta>,
    painel: RwSignal<Option<Painel>>,
    /// As cotas do nível (mm), recalculadas quando o projeto ou o nível mudam. A posição na tela sai da câmera.
    cotas: RwSignal<Vec<Cota>>,
    /// A situação de cada cota, na mesma ordem de `cotas` (de onde vem o valor: cor e contador).
    situacoes: RwSignal<Vec<Situacao>>,
    /// As medidas que uma correção mudou, em mm (destacadas por 6 s).
    destaque: RwSignal<Vec<PontoPlanta>>,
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
    /// Onde o painel abre sobre a folha (decidido ao tocar; ver `ct::posicao_do_painel`).
    posicao: RwSignal<ct::PosicaoDoPainel>,
    /// O nível de id provisório do projeto sem nível (a obra antiga do desktop). Só serve para ler cotas e itens:
    /// nunca é gravado.
    provisorio: Id<Nivel>,
    /// A revisão em que a última correção destacou as medidas que ela mudou.
    destaque_rev: RwSignal<u64>,
    /// O número do último destaque: um destaque mais antigo não apaga o novo.
    destaque_numero: Rc<Cell<u64>>,
    /// A rolagem do miolo do painel: zerada quando um painel abre e quando surge um erro (S4).
    rolagem: Rc<Cell<i32>>,
    /// Quando a próxima medida abriu sozinha (ms, `js_sys::Date::now`), ou `None` se a pessoa a abriu. Um "Aplicar"
    /// logo depois não vale (ver `ct::aplicar_cedo_demais`).
    aberta_sozinha: Rc<Cell<Option<f64>>>,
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
    let ferramenta = RwSignal::new(Ferramenta::Parede);
    let painel = RwSignal::new(None::<Painel>);
    let cotas = RwSignal::new(Vec::<Cota>::new());
    let situacoes = RwSignal::new(Vec::<Situacao>::new());
    let rotulos = RwSignal::new(Vec::<RotuloComodo>::new());
    let destaque = RwSignal::new(Vec::<PontoPlanta>::new());
    let posicao = RwSignal::new(ct::PosicaoDoPainel {
        esquerda: false,
        em_cima: false,
    });
    let provisorio = Id::<Nivel>::novo();
    let destaque_rev = RwSignal::new(0_u64);
    let rolagem = Rc::new(Cell::new(0_i32));
    let trabalho = Trabalho {
        ctx,
        id,
        s,
        tela,
        planta,
        rev,
        ferramenta,
        painel,
        cotas,
        situacoes,
        destaque,
        pontos: Rc::new(RefCell::new(Vec::new())),
        tinta,
        pendente: Rc::new(Cell::new(false)),
        ativos: Rc::clone(&ativos),
        medida: Rc::new(Cell::new(None)),
        posicao,
        provisorio,
        destaque_rev,
        destaque_numero: Rc::new(Cell::new(0)),
        rolagem: Rc::clone(&rolagem),
        aberta_sozinha: Rc::new(Cell::new(None)),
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

    // A falha do aparelho (a fila parou) aparece na folha, como falha que a pessoa fecha com o "×".
    Effect::new(move |_| avisar_falha_do_aparelho(ctx, id));

    // A planta só é refeita quando o projeto muda ou o nível muda, nunca a cada movimento da câmera.
    Effect::new(move |_| {
        let _ = rev.get();
        let nivel = s.nivel.get();
        planta.set(abas::ler(ctx, id, |p, _| ct::planta_do_nivel(p, nivel)).flatten());
    });

    // As cotas e os nomes dos cômodos também só mudam com o projeto ou o nível. A posição deles na tela sai
    // da câmera, a cada quadro (ver a view abaixo).
    Effect::new(move |_| {
        let _ = rev.get();
        let nivel = s.nivel.get();
        let (medidas, comodos) = abas::ler(ctx, id, |p, _| {
            let efetivo = nivel
                .or_else(|| p.vista().nivel_mais_baixo())
                .unwrap_or(provisorio);
            let medidas = croqui::medidas::cotas_com_situacao(p, efetivo);
            (medidas, rotulos_do_nivel(p, nivel))
        })
        .unwrap_or_default();
        let (lista, situacoes_da_lista): (Vec<Cota>, Vec<Situacao>) = medidas.into_iter().unzip();
        cotas.set(lista);
        situacoes.set(situacoes_da_lista);
        rotulos.set(comodos);
    });

    // Um painel de outra revisão (desfazer, recuperação, outra janela) fecha: o que ele mostrava já não vale.
    // O painel que a própria folha acabou de aplicar também fecha (ver `executar`).
    Effect::new(move |_| {
        let atual = rev.get();
        painel.update(|aberto| {
            if aberto
                .as_ref()
                .and_then(Painel::rev)
                .is_some_and(|r| r != atual)
            {
                *aberto = None;
            }
        });
    });

    // O destaque das medidas corrigidas só vale na revisão em que a correção saiu. Outra revisão (desfazer,
    // recuperação, outra janela) o limpa.
    Effect::new(move |_| {
        if rev.get() != destaque_rev.get_untracked() {
            destaque.set(Vec::new());
        }
    });

    // Teclado físico: vale enquanto um painel com campo (ou de apagar e parede) está aberto. Enter aplica, Esc fecha.
    let teclado_ouvinte = {
        let t = trabalho.clone();
        leptos::prelude::window_event_listener(leptos::ev::keydown, move |ev: KeyboardEvent| {
            let aberto = t.painel.with_untracked(|p| match p {
                Some(Painel::Medida { pergunta, .. }) => pergunta.is_none(),
                Some(Painel::Abertura { .. }) => true,
                Some(Painel::Apagar { .. } | Painel::Parede { .. } | Painel::Ajuda) => true,
                _ => false,
            });
            if !aberto {
                return;
            }
            // Com Ctrl, Cmd ou Alt a tecla é do navegador ou do sistema: a folha não a usa.
            if ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
                return;
            }
            // Com o foco num botão, seletor ou campo, o Enter é do controle (ele age), não da folha.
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
            // A ajuda só responde a Esc (que a fecha): Enter e os dígitos são de um painel com campo.
            let ajuda = t
                .painel
                .with_untracked(|p| matches!(p, Some(Painel::Ajuda)));
            if ajuda && !matches!(acao, ct::AcaoDoTeclado::Cancelar) {
                return;
            }
            // Enter segurado manda repetição: ela não confirma a medida seguinte (P0). Os dígitos repetidos valem.
            if ev.repeat() && matches!(acao, ct::AcaoDoTeclado::Aplicar) {
                ev.prevent_default();
                return;
            }
            ev.prevent_default();
            match acao {
                ct::AcaoDoTeclado::Valor(tecla) => executar(&t, AcaoDoPainel::Tecla(tecla)),
                ct::AcaoDoTeclado::Aplicar => executar(&t, AcaoDoPainel::Aplicar),
                ct::AcaoDoTeclado::Cancelar => executar(&t, AcaoDoPainel::Fechar),
            }
        })
    };
    on_cleanup(move || teclado_ouvinte.remove());

    // O que os painéis pedem à folha (ver `executar`).
    let quando: Quando = {
        let t = trabalho.clone();
        Rc::new(move |acao| executar(&t, acao))
    };
    // Guardado num `StoredValue` local: as closures reativas da view não podem carregar um `Rc` direto.
    let quando = StoredValue::new_local(quando);
    // O mesmo para o botão "Era parede" da faixa, que precisa do trabalho da folha.
    let era = StoredValue::new_local(trabalho.clone());
    // O mesmo para o botão do contador de medidas ("Faltam N medidas"), que abre a próxima que falta.
    let contador = StoredValue::new_local(trabalho.clone());
    // A rolagem do miolo do painel, guardada num `StoredValue` local pelo mesmo motivo (o `Rc` não entra em closure reativa).
    let rolagem_do_painel = StoredValue::new_local(Rc::clone(&rolagem));

    let ao_pressionar = {
        let t = trabalho.clone();
        let entrada = Rc::clone(&entrada);
        move |ev: PointerEvent| {
            tirar_foco_dos_controles();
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
                    (opcoes.len() > 1).then(|| seletor_de_nivel(ctx, id, s, tela, opcoes, atual, painel, provisorio))
                }}
                {barra_de_ferramentas(
                    ferramenta,
                    Rc::new(move |f: Ferramenta| {
                        painel.set(None);
                        ferramenta.set(f);
                    }),
                )}
                {botao_desfazer(
                    ctx,
                    id,
                    rev,
                    Signal::derive(|| false),
                    StoredValue::new_local(Rc::new(move || abas::desfazer(ctx, id))),
                )}
                {botao_refazer(ctx, id, rev)}
                <button
                    class="botao secundario"
                    on:click=move |_| ajustar(ctx, id, s, tela.get_untracked(), provisorio)
                >
                    "Ajustar"
                </button>
                <button
                    class="botao secundario"
                    aria-pressed=move || if s.dedo.get() { "true" } else { "false" }
                    aria-label="Desenhar com o dedo"
                    title="Desenhar com o dedo"
                    on:click=move |_| {
                        s.dedo.update(|ligado| *ligado = !*ligado);
                        s.dedo_manual.set(true);
                    }
                >
                    "Dedo"
                </button>
                {move || {
                    let quando = quando.get_value();
                    let (espessura, altura) = (s.espessura.get(), s.altura.get());
                    painel.with(|p| botoes_da_parede_nova(&quando, p.as_ref(), espessura, altura))
                }}
                {move || {
                    let quando = quando.get_value();
                    let aberto = painel.with(|p| matches!(p, Some(Painel::Ajuda)));
                    view! {
                        <button
                            type="button"
                            class="botao secundario ajuda-botao"
                            aria-pressed=if aberto { "true" } else { "false" }
                            aria-label="Como desenhar"
                            title="Como desenhar"
                            on:click=move |_| quando(AcaoDoPainel::AbrirAjuda)
                        >
                            "?"
                        </button>
                    }
                }}
                {botao_salvar(
                    ctx,
                    t_salvar_id,
                    rev,
                    StoredValue::new_local(Rc::new(move || {
                        let _ = abas::salvar_id(ctx, t_salvar_id);
                    }) as Rc<dyn Fn()>),
                )}
            </div>
            <div class="folha-caixa">
                <div class="faixas-folha">
                    {faixa_da_falha(ctx, id, s)}
                    {move || {
                        let atual = rev.get();
                        let nivel = s.nivel.get();
                        s.aviso.get().map(|aviso| {
                            // "Era parede" só enquanto a revisão e o nível são os do gesto (ver `ct::era_parede_vale`).
                            let gesto = aviso.gesto.clone().filter(|g| {
                                ct::era_parede_vale(g.rev, atual, g.traco.nivel, nivel)
                            });
                            view! {
                                <div class="faixa-folha" role="status">
                                    <span>{aviso.texto}</span>
                                    {gesto.map(|g| {
                                        view! {
                                            <button
                                                type="button"
                                                class="faixa-acao"
                                                on:click=move |_| era.with_value(|t| era_parede(t, g.clone()))
                                            >
                                                "Era parede"
                                            </button>
                                        }
                                    })}
                                </div>
                            }
                        })
                    }}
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
                    <g class="rotulos-comodo">
                        {move || {
                            let camera = s.camera.get();
                            let tela = tela.get();
                            let cotas_na_tela = cotas_visiveis(&cotas.get(), painel, camera, tela);
                            let ocupadas: Vec<ct::CotaNaTela> = cotas_na_tela.iter().map(|c| c.na_tela).collect();
                            rotulos
                                .get()
                                .iter()
                                .filter_map(|r| rotulo_na_folha(r, camera, tela, &ocupadas))
                                .collect_view()
                        }}
                    </g>
                    <g class="cotas">
                        {move || {
                            let camera = s.camera.get();
                            let tela = tela.get();
                            let lista = cotas.get();
                            let situacoes_da_lista = situacoes.get();
                            let mudadas = destaque.get();
                            cotas_visiveis(&lista, painel, camera, tela)
                                .iter()
                                .map(|c| {
                                    let cota = &lista[c.indice];
                                    // S7: a cota que a correção mudou fica destacada (linha e texto), sem círculo.
                                    let destacada = ct::cota_destacada(cota.de, cota.ate, &mudadas);
                                    let situacao = situacoes_da_lista
                                        .get(c.indice)
                                        .copied()
                                        .unwrap_or(Situacao::Estimada);
                                    desenhar_cota(cota, c, destacada, situacao)
                                })
                                .collect_view()
                        }}
                    </g>
                    <g class="selecao">
                        {move || {
                            let camera = s.camera.get();
                            let tela = tela.get();
                            let item = painel.with(|p| match p {
                                Some(Painel::Abertura { id, .. }) => Some(Item::Abertura(*id)),
                                Some(Painel::Parede { id, .. }) => Some(Item::Parede(*id)),
                                Some(Painel::Apagar { item, .. }) => Some(*item),
                                _ => None,
                            });
                            let contorno = item.and_then(|item| {
                                abas::ler(ctx, id, |p, _| ct::contorno_do_item(p, item)).flatten()
                            })?;
                            let pontos: String = contorno
                                .iter()
                                .map(|q| {
                                    let t = camera.para_tela(*q, tela);
                                    format!("{},{}", t.x, t.y)
                                })
                                .collect::<Vec<_>>()
                                .join(" ");
                            Some(view! { <polygon class="item-selecionado" points=pontos /> })
                        }}
                    </g>
                </svg>
                {move || {
                    let quando = quando.get_value();
                    painel.get().map(|aberto| {
                        painel_view(
                            aberto,
                            Rc::clone(&quando),
                            s.espessura.get(),
                            s.altura.get(),
                            posicao.get(),
                            rolagem_do_painel.get_value(),
                            s.nivel.get(),
                        )
                    })
                }}
                {move || {
                    let _ = rev.get();
                    let vazio = abas::ler(ctx, id, |p, _| p.paredes().is_empty()).unwrap_or(false);
                    // Com um painel aberto, a dica sai: a ajuda tapava metade dela (S6).
                    let com_painel = painel.with(|p| p.is_some());
                    (vazio && !com_painel).then(|| view! {
                        <p class="dica-folha">
                            {ct::texto_da_dica(s.dedo.get())}
                            <span class="dica-linha">{ct::TEXTO_DOS_GESTOS}</span>
                        </p>
                    })
                }}
                {move || {
                    let pares: Vec<(Cota, Situacao)> = cotas.get().into_iter().zip(situacoes.get()).collect();
                    let texto = ct::texto_do_contador(&pares)?;
                    let faltam = pares.iter().any(|(cota, situacao)| ct::falta_conferir(cota, *situacao));
                    Some(view! {
                        <button
                            type="button"
                            class="contador-medidas"
                            disabled=!faltam
                            on:click=move |_| contador.with_value(abrir_a_proxima_pelo_contador)
                        >
                            {texto}
                        </button>
                    })
                }}
            </div>
        </section>
    }
    .into_any()
}

/// O botão "Desfazer" da barra. `ao_clicar` é o que o clique faz: a folha desfaz; a vista da parede desfaz até o
/// topo que ela guardou (ver `VistaDaParede`). O botão fica habilitado sempre que o projeto tem o que desfazer.
/// Com `previa` (o "Móvel novo" da vista está aberto), ele fica habilitado mesmo sem passo, com o nome "Desfazer móvel
/// novo": o clique só tira a prévia (quem o faz é `ao_clicar`).
pub(super) fn botao_desfazer(
    ctx: Ctx,
    id: u64,
    rev: RwSignal<u64>,
    previa: Signal<bool>,
    ao_clicar: StoredValue<Rc<dyn Fn()>, LocalStorage>,
) -> impl IntoView {
    move || {
        let _ = rev.get();
        let com_previa = previa.get();
        let desfazer = abas::nome_do_desfazer(ctx, id);
        let rotulo = if com_previa {
            "Desfazer móvel novo".to_owned()
        } else {
            desfazer
                .as_ref()
                .map(|nome| format!("Desfazer {nome}"))
                .unwrap_or_else(|| "Desfazer".to_owned())
        };
        view! {
            <button
                class="botao secundario"
                disabled=desfazer.is_none() && !com_previa
                aria-label=rotulo
                on:click=move |_| ao_clicar.with_value(|acao| acao())
            >
                "Desfazer"
            </button>
        }
    }
}

/// O botão "Refazer" da barra (o mesmo na folha e na vista da parede).
pub(super) fn botao_refazer(ctx: Ctx, id: u64, rev: RwSignal<u64>) -> impl IntoView {
    move || {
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
    }
}

/// O botão "Salvar" (ou "Salvar alterações", com alteração pendente). Some em só leitura.
/// `ao_clicar` é o que ele faz: a folha da planta passa `abas::salvar_id`; a vista passa a regra
/// dela (com medida digitada, não salva).
pub(super) fn botao_salvar(
    ctx: Ctx,
    id: u64,
    rev: RwSignal<u64>,
    ao_clicar: StoredValue<Rc<dyn Fn()>, LocalStorage>,
) -> impl IntoView {
    move || {
        let _ = rev.get();
        let pendentes = abas::alteracoes_pendentes(ctx, id);
        (!abas::somente_leitura(ctx, id)).then(|| {
            view! {
                <button class="botao" on:click=move |_| ao_clicar.with_value(|acao| acao())>
                    {if pendentes { "Salvar alterações" } else { "Salvar" }}
                </button>
            }
        })
    }
}

/// A falha da faixa, com o "×" (fica até o "×" ou até um salvar que dê certo). Igual na folha e na vista.
pub(super) fn faixa_da_falha(ctx: Ctx, id: u64, s: CroquiSinais) -> impl IntoView {
    move || {
        s.falha.get().map(|falha| {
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
        })
    }
}

/// O seletor de nível (só com mais de um nível ou com "Sem nível").
#[allow(clippy::too_many_arguments)]
fn seletor_de_nivel(
    ctx: Ctx,
    id: u64,
    s: CroquiSinais,
    tela: RwSignal<Tela>,
    opcoes: Vec<OpcaoDeNivel>,
    atual: Option<modelo::Id<modelo::Nivel>>,
    painel: RwSignal<Option<Painel>>,
    provisorio: Id<Nivel>,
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
                    // Trocar de nível fecha o painel: ele mostrava o nível de antes.
                    painel.set(None);
                    s.nivel.set(nivel);
                    ajustar(ctx, id, s, tela.get_untracked(), provisorio);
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

/// "Ajustar": a câmera enquadra as paredes do nível, os arcos das portas e as cotas (ou 8 x 6 m, sem paredes).
fn ajustar(ctx: Ctx, id: u64, s: CroquiSinais, tela: Tela, provisorio: Id<Nivel>) {
    let nivel = s.nivel.get_untracked();
    let efetivo = abas::ler(ctx, id, |p, _| {
        nivel.or_else(|| p.vista().nivel_mais_baixo())
    })
    .flatten()
    .unwrap_or(provisorio);
    let caixa = caixa_da_folha(ctx, id, nivel, efetivo);
    s.camera.set(Camera::enquadrar(caixa, tela));
}

/// O enquadramento do nível da folha: paredes, arcos e cotas (`efetivo` é o nível que as cotas leem).
fn caixa_da_folha(
    ctx: Ctx,
    id: u64,
    nivel: Option<Id<Nivel>>,
    efetivo: Id<Nivel>,
) -> Option<(PontoPlanta, PontoPlanta)> {
    abas::ler(ctx, id, |p, _| {
        let cotas = croqui::medidas::medidas_da_planta(p, efetivo);
        ct::enquadramento_do_nivel(p, nivel, &cotas)
    })
    .flatten()
}

/// A planta (com cotas) cabe na folha com a câmera atual? Medido ANTES de corrigir: a câmera de quem ampliou
/// a planta não pode mudar só porque a correção a deixou maior.
fn cabe_na_folha(t: &Trabalho) -> bool {
    let camera = t.s.camera.get_untracked();
    let tela = t.tela.get_untracked();
    match caixa_da_folha(t.ctx, t.id, t.s.nivel.get_untracked(), nivel_da_folha(t)) {
        Some((de, ate)) => ct::caixa_cabe_na_tela(de, ate, camera, tela),
        None => true,
    }
}

/// Depois de corrigir uma medida, a câmera só se mexe se a planta cabia antes e deixou de caber (o que a
/// pessoa ampliou fica).
fn reenquadrar_se_saiu(t: &Trabalho, cabia_antes: bool) {
    let camera = t.s.camera.get_untracked();
    let tela = t.tela.get_untracked();
    let Some((de, ate)) = caixa_da_folha(t.ctx, t.id, t.s.nivel.get_untracked(), nivel_da_folha(t))
    else {
        return;
    };
    let cabe_agora = ct::caixa_cabe_na_tela(de, ate, camera, tela);
    if ct::deve_reenquadrar(cabia_antes, cabe_agora) {
        t.s.camera.set(Camera::enquadrar(Some((de, ate)), tela));
    }
}

/// Um painel que abre, ou um erro que surge, começa do topo do miolo (S4).
fn zerar_rolagem(t: &Trabalho) {
    t.rolagem.set(0);
}

/// Decide de que lado o painel abre, pelo toque (ver `ct::posicao_do_painel`).
fn posicionar(t: &Trabalho, ponto: Ponto) {
    t.posicao
        .set(ct::posicao_do_painel(ponto, t.tela.get_untracked()));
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
            Acao::Toque(ponto) => tocar(t, ponto),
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

/// O traço da ferramenta Parede vira o que `croqui::gestos::reconhecer` diz: parede, porta, janela ou apagar.
/// Com Porta, Janela ou Vão ligada, o traço é a abertura pelo arraste (`arrastar_abertura`). Com Apagar, o traço
/// não cria nada: a faixa diz em que parede tocar. Só leitura avisa antes de tudo.
fn concluir_traco(t: &Trabalho, mundo: Vec<PontoPlanta>) {
    if abas::somente_leitura(t.ctx, t.id) {
        abas::avisar_folha(t.ctx, t.id, abas::SO_LEITURA.to_owned());
        return;
    }
    let ferramenta = t.ferramenta.get_untracked();
    match ferramenta {
        Ferramenta::Parede => {}
        Ferramenta::Porta | Ferramenta::Janela | Ferramenta::Vao => {
            arrastar_abertura(t, ferramenta, mundo);
            return;
        }
        Ferramenta::Apagar => {
            let aviso = ferramenta
                .aviso_fora_da_parede()
                .unwrap_or("Toque na parede ou na abertura que quer apagar.");
            abas::avisar_folha(t.ctx, t.id, aviso.to_owned());
            return;
        }
    }
    let camera = t.s.camera.get_untracked();
    let tolerancia = ct::tolerancia_mm(camera.px_por_mm);
    let encaixe = ct::encaixe_mm(camera.px_por_mm);
    let nivel = nivel_da_folha(t);
    let gesto = abas::ler(t.ctx, t.id, |p, _| {
        croqui::gestos::reconhecer(p, nivel, &mundo, tolerancia, encaixe)
    })
    .unwrap_or(croqui::gestos::Gesto::Parede);
    // O traço com o nível, a tolerância e o encaixe do momento: o "Era parede" usa estes, não os de depois.
    let traco = TracoDoGesto {
        pontos: mundo,
        nivel: t.s.nivel.get_untracked(),
        tolerancia,
        encaixe,
    };
    match gesto {
        croqui::gestos::Gesto::Parede => match criar_traco(t, &traco) {
            Ok(avisos) => {
                if !avisos.is_empty() {
                    abas::avisar_folha(t.ctx, t.id, avisos.join(" "));
                }
            }
            Err(motivo) => {
                let frase = ct::frase_do_traco_recusado(motivo, &traco.pontos, camera.px_por_mm);
                abas::avisar_folha(t.ctx, t.id, frase);
            }
        },
        croqui::gestos::Gesto::Porta { .. } | croqui::gestos::Gesto::Janela { .. } => {
            abrir_gesto(t, nivel, &gesto, traco)
        }
        croqui::gestos::Gesto::Apagar { item } => {
            // O painel do apagar abre do lado oposto ao centro do traço, como o da abertura por toque.
            posicionar(t, centro_do_traco_na_tela(t, &traco.pontos));
            apagar_ou_perguntar(t, item, Some(traco))
        }
    }
}

/// O centro da caixa do traço, na tela (para pôr o painel do lado oposto ao traço).
fn centro_do_traco_na_tela(t: &Trabalho, pontos: &[PontoPlanta]) -> Ponto {
    let (x0, x1, y0, y1) = pontos.iter().fold(
        (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ),
        |(x0, x1, y0, y1), p| (x0.min(p.x), x1.max(p.x), y0.min(p.y), y1.max(p.y)),
    );
    let centro = PontoPlanta::novo((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    t.s.camera
        .get_untracked()
        .para_tela(centro, t.tela.get_untracked())
}

/// Porta, janela ou vão pelo arraste do dedo ou da caneta (`croqui::gestos::inserir_pelo_arraste`), numa edição
/// só, com a largura que o traço cobre na parede. O painel abre no centro do traço, como o toque faz no seu ponto.
fn arrastar_abertura(t: &Trabalho, ferramenta: Ferramenta, mundo: Vec<PontoPlanta>) {
    let Some(modelo) = ferramenta.modelo_de_abertura() else {
        return;
    };
    if mundo.is_empty() {
        return;
    }
    let px_por_mm = t.s.camera.get_untracked().px_por_mm;
    // Segurar o dedo parado (um traço de menos de 8 px na tela) é toque: o toque da ferramenta, no centro do traço.
    if ct::traco_e_toque(&mundo, px_por_mm) {
        tocar(t, centro_do_traco_na_tela(t, &mundo));
        return;
    }
    let nivel = nivel_da_folha(t);
    let raio = ct::raio_do_toque_mm(px_por_mm);
    let feito = abas::editar(t.ctx, t.id, |p, _| {
        croqui::gestos::inserir_pelo_arraste(p, nivel, &mundo, raio, &modelo, Fase::Existente)
    });
    let ponto = centro_do_traco_na_tela(t, &mundo);
    fim_da_abertura_nova(t, ferramenta, feito, ponto);
}

/// O fim de porta, janela ou vão criado pelo toque ou pelo arraste. `Ok`: a ferramenta volta a Parede, e o painel
/// da abertura abre no `ponto` da tela. `Err`: o motivo na faixa; se é o de fora da parede, a frase da ferramenta.
fn fim_da_abertura_nova(
    t: &Trabalho,
    ferramenta: Ferramenta,
    feito: Result<Id<Abertura>, String>,
    ponto: Ponto,
) {
    match feito {
        Ok(id) => {
            t.ferramenta.set(Ferramenta::Parede);
            posicionar(t, ponto);
            abrir_abertura(t, id);
        }
        Err(motivo) => {
            let aviso = match ferramenta.aviso_fora_da_parede() {
                Some(frase) if motivo == MSG_FORA_DA_PAREDE => frase.to_owned(),
                _ => motivo,
            };
            abas::avisar_folha(t.ctx, t.id, aviso);
        }
    }
}

/// O traço vira paredes (`editar` com `criar_paredes`), com o nível, a tolerância e o encaixe do próprio traço.
/// `Err` é o motivo do croqui. `Ok` traz os avisos da criação, e a folha passa ao nível da parede nova.
fn criar_traco(t: &Trabalho, traco: &TracoDoGesto) -> Result<Vec<String>, String> {
    let onde = Onde {
        ambiente: None,
        nivel: traco.nivel,
    };
    let pincel = Pincel {
        espessura: t.s.espessura.get_untracked(),
        altura: t.s.altura.get_untracked(),
        fase: Fase::Existente,
    };
    let mundo = traco.pontos.clone();
    let (tolerancia, encaixe) = (traco.tolerancia, traco.encaixe);
    let feito = abas::editar(t.ctx, t.id, |projeto, do_croqui| {
        let (feito, registro) = croqui::criar::criar_paredes(
            projeto, &mundo, tolerancia, encaixe, onde, &pincel, do_croqui,
        )?;
        do_croqui.extend(feito.paredes.iter().copied());
        Ok((feito, registro))
    })?;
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
    Ok(feito.avisos)
}

/// Porta ou janela pelo gesto (`croqui::gestos::inserir`), numa edição só. O painel da abertura abre do lado que
/// não a cobre, como no toque; a faixa diz a frase devolvida e oferece "Era parede". Recusa: o motivo na faixa,
/// nada muda, e a faixa também oferece "Era parede" (que então só cria as paredes).
fn abrir_gesto(t: &Trabalho, nivel: Id<Nivel>, gesto: &croqui::gestos::Gesto, traco: TracoDoGesto) {
    let centro = match gesto {
        croqui::gestos::Gesto::Porta { centro, .. }
        | croqui::gestos::Gesto::Janela { centro, .. } => *centro,
        croqui::gestos::Gesto::Parede | croqui::gestos::Gesto::Apagar { .. } => return,
    };
    let feito = abas::editar(t.ctx, t.id, |p, _| {
        croqui::gestos::inserir(p, nivel, gesto, Fase::Existente)
            .map(|(id, frase, registro)| ((id, frase), registro))
    });
    let rev = t.rev.get_untracked();
    match feito {
        Ok((id, frase)) => {
            let ponto =
                t.s.camera
                    .get_untracked()
                    .para_tela(centro, t.tela.get_untracked());
            posicionar(t, ponto);
            abrir_abertura(t, id);
            let rev = t.rev.get_untracked();
            abas::avisar_gesto(
                t.ctx,
                t.id,
                frase,
                GestoDesfazivel {
                    rev,
                    traco,
                    passo: true,
                    apagou: false,
                },
            );
        }
        Err(motivo) => abas::avisar_gesto(
            t.ctx,
            t.id,
            motivo,
            GestoDesfazivel {
                rev,
                traco,
                passo: false,
                apagou: false,
            },
        ),
    }
}

/// Cria as paredes de um gesto lido errado (o passo dele, se houve, já se desfez). Se nenhuma parede nasce, a faixa
/// diz `prefixo` (a frase do que saiu, se algo saiu) e o motivo do croqui.
fn paredes_do_traco(t: &Trabalho, traco: &TracoDoGesto, prefixo: &str) {
    let antes = t.rev.get_untracked();
    t.s.aviso.set(None);
    match criar_traco(t, traco) {
        Ok(avisos) if t.rev.get_untracked() != antes => {
            if !avisos.is_empty() {
                abas::avisar_folha(t.ctx, t.id, avisos.join(" "));
            }
        }
        Ok(_) => abas::avisar_folha(
            t.ctx,
            t.id,
            format!("{prefixo}Não há parede nova neste traço."),
        ),
        Err(motivo) => abas::avisar_folha(t.ctx, t.id, format!("{prefixo}{motivo}")),
    }
}

/// "Era parede": o gesto foi lido errado, e o traço vira parede com um toque. Um caminho só, para porta, janela e
/// apagar: se o gesto deixou um passo, ele se desfaz (`desfazer`; nunca `refazer`), e o mesmo traço cria as
/// paredes como um passo novo, com a tolerância e o encaixe do gesto. Só vale enquanto a revisão e o nível são os do
/// gesto (ver `ct::era_parede_vale`).
fn era_parede(t: &Trabalho, gesto: GestoDesfazivel) {
    let antes = t.rev.get_untracked();
    if !ct::era_parede_vale(
        gesto.rev,
        antes,
        gesto.traco.nivel,
        t.s.nivel.get_untracked(),
    ) {
        return;
    }
    if gesto.passo {
        abas::desfazer(t.ctx, t.id);
        // Se o desfazer não andou (a faixa já diz o motivo), não cria nada.
        if t.rev.get_untracked() == antes {
            return;
        }
    }
    paredes_do_traco(
        t,
        &gesto.traco,
        ct::frase_do_era_parede(gesto.apagou, gesto.passo),
    );
}

/// Um toque na folha tira o foco de um botão, seletor ou campo que estava com ele. Assim o Enter que vier depois
/// (do teclado físico) é da folha, e não clica no botão de antes.
pub(super) fn tirar_foco_dos_controles() {
    let ativo = web_sys::window()
        .and_then(|janela| janela.document())
        .and_then(|documento| documento.active_element());
    let Some(el) = ativo else { return };
    if ct::tecla_e_do_controle("Enter", &el.tag_name())
        && let Ok(html) = el.dyn_into::<web_sys::HtmlElement>()
    {
        let _ = html.blur();
    }
}

/// O elemento que recebeu o evento de ponteiro (a folha).
pub(super) fn elemento(ev: &PointerEvent) -> Option<Element> {
    ev.current_target()?.dyn_into::<Element>().ok()
}

/// A medida da folha pela caixa do elemento (com a borda descontada).
pub(super) fn medida_do_elemento(el: &Element) -> Medida {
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

/// A falha do aparelho (a fila parou) vira falha da faixa. Cada erro aparece uma vez (ver
/// `abas::avisar_parada_do_aparelho`), então montar a folha ou a vista de novo não o repete. Chamada de um efeito,
/// que a acompanha pelo estado do aparelho.
pub(super) fn avisar_falha_do_aparelho(ctx: Ctx, id: u64) {
    if let Some(erro) = ctx.situacao.get().erro {
        abas::avisar_parada_do_aparelho(ctx, id, super::texto_da_falha_do_aparelho(&erro));
    }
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
pub(super) fn medir_elemento(tela: RwSignal<Tela>, el: &Element) {
    let medida = medida_do_elemento(el);
    if tela.get_untracked() != medida.tela {
        tela.set(medida.tela);
    }
}

/// O ponto do evento dentro da folha, em pixels, pela medida (já sem a borda).
pub(super) fn ponto_na_folha(medida: Medida, ev: &PointerEvent) -> Ponto {
    Ponto {
        x: f64::from(ev.client_x()) - medida.esquerda,
        y: f64::from(ev.client_y()) - medida.topo,
    }
}

/// O tipo do ponteiro: caneta, dedo, ou mouse com o botão esquerdo. Outros botões e tipos não contam.
pub(super) fn tipo_do(ev: &PointerEvent) -> Option<Tipo> {
    match ev.pointer_type().as_str() {
        "pen" => Some(Tipo::Caneta),
        "touch" => Some(Tipo::Dedo),
        "mouse" if ev.button() == 0 => Some(Tipo::Mouse),
        _ => None,
    }
}

/// Os eventos coalescidos do evento (`getCoalescedEvents`, quando o navegador tem), para a tinta não sair
/// quadrada. Sem a função, o próprio evento.
pub(super) fn eventos_coalescidos(ev: &PointerEvent) -> Vec<PointerEvent> {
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

/// A mensagem que `croqui::itens::inserir_abertura` devolve quando o toque não cai numa parede. É a frase do
/// próprio `croqui` (não há código para ela): a folha a troca pela frase da ferramenta.
const MSG_FORA_DA_PAREDE: &str = "Toque sobre uma parede.";

/// A faixa diz isto quando a pessoa toca numa medida que não se corrige aqui (livre e sem edição).
const MSG_SEM_EDICAO: &str = "Essa medida não pode ser corrigida aqui.";

/// As cotas visíveis agora. Quem desenha e quem toca usa esta mesma conta (a cota em edição sempre entra).
fn cotas_visiveis(
    cotas: &[Cota],
    painel: RwSignal<Option<Painel>>,
    camera: Camera,
    tela: Tela,
) -> Vec<CotaDaTela> {
    let em_edicao = painel.with(|p| match p {
        Some(Painel::Medida { cota, .. }) => Some(cota.alvo.clone()),
        _ => None,
    });
    ct::cotas_na_tela(cotas, camera, tela, em_edicao.as_ref())
        .into_iter()
        .filter(|c| c.visivel)
        .collect()
}

/// Os cômodos do nível para a folha (sem nível, todos, como a planta).
fn rotulos_do_nivel(projeto: &Projeto, nivel: Option<Id<Nivel>>) -> Vec<RotuloComodo> {
    projeto
        .comodos()
        .iter()
        .filter(|(_, c)| {
            nivel.is_none_or(|n| c.nivel == n)
                && c.contorno.len() >= 3
                && c.contorno.iter().all(|p| p.e_finito())
        })
        .map(|(_, c)| RotuloComodo {
            nome: c.nome.clone(),
            area_mm2: c.area(),
            contorno: c.contorno.clone(),
        })
        .collect()
}

/// A caixa que envolve os pontos da tela.
fn caixa_de_pontos(pontos: &[Ponto]) -> Option<ct::Caixa> {
    let primeiro = *pontos.first()?;
    let mut caixa = ct::Caixa::envolve(primeiro, primeiro);
    for p in &pontos[1..] {
        caixa = caixa.uniao(&ct::Caixa::envolve(*p, *p));
    }
    Some(caixa)
}

/// O nome e a área de um cômodo na folha, no centro do cômodo. Some se não cabe ou se uma cota está por cima
/// (a cota tem prioridade). Só o nome se a área não cabe; nada se nem o nome cabe.
fn rotulo_na_folha(
    r: &RotuloComodo,
    camera: Camera,
    tela: Tela,
    cotas: &[ct::CotaNaTela],
) -> Option<AnyView> {
    let contorno_na_tela: Vec<Ponto> = r
        .contorno
        .iter()
        .map(|q| camera.para_tela(*q, tela))
        .collect();
    let caixa_do_comodo = caixa_de_pontos(&contorno_na_tela)?;
    let folga_mm = ct::ALTURA_DO_NOME_PX / camera.px_por_mm;
    let (cx, cy) = cad2d::vistas::ponto_da_etiqueta(&r.contorno, folga_mm);
    let centro = camera.para_tela(PontoPlanta::novo(cx, cy), tela);
    let area = ct::texto_da_area(r.area_mm2);
    let tipo = ct::rotulo_do_comodo(caixa_do_comodo, &r.nome, &area);
    let caixa = ct::caixa_do_rotulo(centro, &r.nome, &area, tipo)?;
    if cotas.iter().any(|c| ct::rotulo_colide_com_cota(caixa, c)) {
        return None;
    }
    let nome = r.nome.clone();
    Some(match tipo {
        ct::RotuloDoComodo::NomeEArea => view! {
            <g class="rotulo-comodo-item">
                <text class="rotulo-nome" x=centro.x y=centro.y - 8.0 text-anchor="middle" dominant-baseline="central">{nome}</text>
                <text class="rotulo-area" x=centro.x y=centro.y + 8.0 text-anchor="middle" dominant-baseline="central">{area}</text>
            </g>
        }
        .into_any(),
        ct::RotuloDoComodo::SoNome => view! {
            <text class="rotulo-nome" x=centro.x y=centro.y text-anchor="middle" dominant-baseline="central">{nome}</text>
        }
        .into_any(),
        ct::RotuloDoComodo::Nada => return None,
    })
}

/// Uma cota na folha: a linha, as pontas, o valor (girado para ler de lado, nunca de cabeça para baixo). Travada
/// tem cadeado e fundo cheio; "conferir" tem contorno de alerta e "?" no texto (não depende só da cor).
fn desenhar_cota(cota: &Cota, c: &CotaDaTela, destacada: bool, situacao: Situacao) -> AnyView {
    let g = c.geometria;
    let (a, b) = g.linha;
    let trava = cota.trava;
    // A medida livre mostra de onde vem o valor: palpite do desenho (cinza) ou já decidido pelas outras (cheia).
    let base = match (trava, situacao) {
        (Trava::Livre, Situacao::Estimada) => "cota cota-estimada",
        (Trava::Livre, Situacao::Calculada) => "cota cota-calculada",
        (Trava::Livre, _) => "cota",
        (Trava::Travada, _) => "cota cota-travada",
        (Trava::Conferir, _) => "cota cota-conferir",
    };
    // A cota que o painel está corrigindo sai destacada (linha mais grossa e texto na cor de destaque). A que
    // a última correção mudou também (S7).
    let mut classe = base.to_owned();
    if c.na_tela.em_edicao {
        classe.push_str(" cota-edicao");
    }
    if destacada {
        classe.push_str(" cota-destacada");
    }
    let texto = if trava == Trava::Conferir {
        format!("{} ?", c.texto)
    } else {
        c.texto.clone()
    };
    let largura = ct::largura_do_texto_px(&texto, ct::ALTURA_DO_VALOR_PX);
    let altura = ct::ALTURA_DO_VALOR_PX;
    let (x, y) = (g.texto.x, g.texto.y);
    let tracos: String = g
        .tracos
        .iter()
        .map(|(p, q)| format!("M{} {} L{} {}", p.x, p.y, q.x, q.y))
        .collect::<Vec<_>>()
        .join(" ");
    let transformacao = format!("rotate({} {} {})", g.angulo, x, y);
    let fundo = (trava != Trava::Livre).then(|| {
        view! {
            <rect class="cota-fundo" x=x - largura / 2.0 y=y - altura / 2.0 width=largura height=altura />
        }
    });
    let cadeado = (trava == Trava::Travada).then(|| {
        let cx = x - largura / 2.0 - 12.0;
        view! {
            <g class="cota-cadeado">
                <rect x=cx - 4.0 y=y - 1.0 width="8" height="7" rx="1" />
                <path d=format!("M{} {} v-3 a3 3 0 0 1 6 0 v3", cx - 3.0, y - 1.0) fill="none" />
            </g>
        }
    });
    let alerta = (trava == Trava::Conferir).then(|| {
        view! { <rect class="cota-alerta" x=x - largura / 2.0 - 2.0 y=y - altura / 2.0 - 2.0 width=largura + 4.0 height=altura + 4.0 /> }
    });
    view! {
        <g class=classe data-indice=c.indice.to_string()>
            <line class="cota-linha" x1=a.x y1=a.y x2=b.x y2=b.y />
            <path class="cota-tracos" d=tracos />
            <g transform=transformacao>
                {fundo}
                {alerta}
                {cadeado}
                <text class="cota-valor" x=x y=y text-anchor="middle" dominant-baseline="central">{texto}</text>
            </g>
        </g>
    }
    .into_any()
}

/// O nível que a folha usa agora: o escolhido, ou o mais baixo do projeto. Sem nível nenhum (a obra antiga do
/// desktop), o provisório: ele só serve para ler as cotas e os itens, e nunca é gravado.
fn nivel_da_folha(t: &Trabalho) -> Id<Nivel> {
    let escolhido = t.s.nivel.get_untracked();
    abas::ler(t.ctx, t.id, |p, _| {
        escolhido.or_else(|| p.vista().nivel_mais_baixo())
    })
    .flatten()
    .unwrap_or(t.provisorio)
}

/// Uma abertura ou parede sob o toque (a mais perto, dentro do raio).
fn item_sob(t: &Trabalho, nivel: Id<Nivel>, mundo: PontoPlanta, raio: f64) -> Option<Item> {
    abas::ler(t.ctx, t.id, |p, _| {
        croqui::itens::item_em(p, nivel, mundo, raio)
    })
    .flatten()
}

/// Um erro de correção fica no painel (que continua aberto); sem painel de campo, vai para a faixa.
fn erro_no_painel(t: &Trabalho, texto: String) {
    let tem_campo = t.painel.with_untracked(|p| {
        matches!(
            p,
            Some(Painel::Medida { .. }) | Some(Painel::Abertura { .. })
        )
    });
    if tem_campo {
        zerar_rolagem(t);
        t.painel.update(|p| match p.as_mut() {
            Some(Painel::Medida { erro, .. }) | Some(Painel::Abertura { erro, .. }) => {
                *erro = Some(texto);
            }
            _ => {}
        });
    } else {
        abas::avisar_folha(t.ctx, t.id, texto);
    }
}

/// Destaca as medidas que uma correção mudou, por seis segundos. O destaque é numerado, como o aviso da faixa:
/// um destaque mais antigo não apaga o novo. `revisao` é a do projeto depois da correção.
fn destacar(t: &Trabalho, pontos: Vec<PontoPlanta>, revisao: u64) {
    if pontos.is_empty() {
        return;
    }
    let numero = t.destaque_numero.get() + 1;
    t.destaque_numero.set(numero);
    t.destaque_rev.set(revisao);
    let destaque = t.destaque;
    destaque.set(pontos);
    let numero_do_destaque = Rc::clone(&t.destaque_numero);
    leptos::prelude::set_timeout(
        move || {
            if numero_do_destaque.get() == numero {
                let _ = destaque.try_set(Vec::new());
            }
        },
        std::time::Duration::from_millis(DESTAQUE_MS),
    );
}

/// Abre o painel de corrigir a medida, com o valor atual. "Travar esta medida" vem marcado quando a cota
/// pode ser travada (`ct::trava_padrao`). `situacao` é de onde vem o valor (a frase do painel).
fn abrir_medida(t: &Trabalho, cota: Cota, situacao: Situacao) {
    let rev = t.rev.get_untracked();
    let campo = CampoDeValor::com_valor(cota.valor);
    // Quem abre é a pessoa (toque, contador): "Aplicar" vale logo. `abrir_proxima` marca a abertura sozinha depois.
    t.aberta_sozinha.set(None);
    zerar_rolagem(t);
    t.painel.set(Some(Painel::Medida {
        rev,
        travar: ct::trava_padrao(&cota),
        cota,
        situacao,
        campo,
        erro: None,
        pergunta: None,
    }));
}

/// Abre a próxima medida que falta conferir (`ct::proxima_a_conferir`). `confirmada`: a cota que acabou de ser
/// travada, com o valor que ficou. As cotas são relidas do projeto (a folha só as relê no efeito seguinte, e a
/// revisão `t.rev` já está nova). Ajusta a câmera para a cota caber na folha e posiciona o painel longe dela.
/// Devolve `true` se abriu uma.
fn abrir_proxima(t: &Trabalho, confirmada: Option<(&Cota, f64)>) -> bool {
    let Some(lista) = cotas_da_folha(t) else {
        return false;
    };
    let depois_de =
        confirmada.and_then(|(antiga, valor)| ct::achar_confirmada(&lista, antiga, valor));
    let Some(indice) = ct::proxima_a_conferir(&lista, depois_de) else {
        return false;
    };
    let (cota, situacao) = lista[indice].clone();
    let tela = t.tela.get_untracked();
    if let Some(nova) = ct::camera_para_a_cota(&cota, t.s.camera.get_untracked(), tela) {
        t.s.camera.set(nova);
    }
    let camera = t.s.camera.get_untracked();
    posicionar(t, ct::texto_da_cota_na_folha(&cota, camera, tela));
    abrir_medida(t, cota, situacao);
    if confirmada.is_some() {
        t.aberta_sozinha.set(Some(js_sys::Date::now()));
    }
    true
}

/// As cotas do nível da folha, com a situação de cada uma, relidas do projeto. Devolve `None` se o projeto
/// ainda não abriu.
fn cotas_da_folha(t: &Trabalho) -> Option<Vec<(Cota, Situacao)>> {
    let nivel = nivel_da_folha(t);
    abas::ler(t.ctx, t.id, |p, _| {
        croqui::medidas::cotas_com_situacao(p, nivel)
    })
}

/// O botão do contador ("Faltam N medidas"): abre a primeira que falta, sem confirmar nada antes. Em só leitura,
/// avisa e nada abre.
fn abrir_a_proxima_pelo_contador(t: &Trabalho) {
    // Tira o foco do contador: o Enter que vier depois é do painel, e não clica de novo no contador (perdendo o
    // que foi digitado).
    tirar_foco_dos_controles();
    if abas::somente_leitura(t.ctx, t.id) {
        abas::avisar_folha(t.ctx, t.id, abas::SO_LEITURA.to_owned());
        return;
    }
    // Quando a próxima abre do outro lado, o painel sai de cima do contador: um segundo toque logo depois cai nele e
    // não pode abrir outra medida (P0).
    let medida_aberta = t
        .painel
        .with_untracked(|p| matches!(p, Some(Painel::Medida { .. })));
    if medida_aberta && ct::aplicar_cedo_demais(t.aberta_sozinha.get(), js_sys::Date::now()) {
        return;
    }
    abrir_proxima(t, None);
}

/// Abre o painel de uma abertura (largura, altura e peitoril da janela).
fn abrir_abertura(t: &Trabalho, id: Id<Abertura>) {
    let dados = abas::ler(t.ctx, t.id, |p, _| {
        p.aberturas()
            .obter(id)
            .map(|a| (a.tipo, a.largura, a.altura, a.peitoril))
    })
    .flatten();
    let Some((tipo, largura, altura, peitoril)) = dados else {
        return;
    };
    let a_conferir = abas::ler(t.ctx, t.id, |p, _| ct::abertura_a_conferir(p, id)).unwrap_or(false);
    zerar_rolagem(t);
    t.painel.set(Some(Painel::Abertura {
        rev: t.rev.get_untracked(),
        id,
        tipo,
        campos: vec![
            CampoDeValor::com_valor(largura),
            CampoDeValor::com_valor(altura),
            CampoDeValor::com_valor(peitoril),
        ],
        ativo: 0,
        erro: None,
        a_conferir,
    }));
}

/// Abre o painel de uma parede (apagar, a espessura, e "Detalhar parede" quando a parede tem face de frente). O
/// toque (`toque`, mm) escolhe o lado; o título da vista sai da mesma face (ver `croqui::elevacao::face_no_toque`).
fn abrir_parede(t: &Trabalho, id: Id<Parede>, toque: PontoPlanta) {
    let nivel = nivel_da_folha(t);
    let (espessura, detalhe, vista) = abas::ler(t.ctx, t.id, |p, _| {
        let espessura = p.paredes().obter(id).map(|w| w.espessura).unwrap_or(0.0);
        let detalhe = croqui::elevacao::face_no_toque(p, nivel, id, toque);
        let vista = detalhe.and_then(|alvo| {
            croqui::elevacao::face(p, nivel, &alvo)
                .ok()
                .map(|face| crate::elevacao_tela::titulo_da_face(p, &face))
        });
        (espessura, detalhe, vista)
    })
    .unwrap_or((0.0, None, None));
    zerar_rolagem(t);
    t.painel.set(Some(Painel::Parede {
        rev: t.rev.get_untracked(),
        id,
        espessura,
        detalhe,
        vista,
    }));
}

/// Apaga direto se nada sai junto; senão abre a confirmação com o que sai. `traco` é o gesto da caneta que
/// pediu o apagar (`None` pela ferramenta Apagar): ele leva a "Era parede" na faixa e no painel.
fn apagar_ou_perguntar(t: &Trabalho, item: Item, traco: Option<TracoDoGesto>) {
    let vai = abas::ler(t.ctx, t.id, |p, _| croqui::itens::vai_junto(p, item)).unwrap_or_default();
    if ct::apagar_sem_perguntar(&vai) {
        apagar_item(t, item, traco);
    } else {
        zerar_rolagem(t);
        t.painel.set(Some(Painel::Apagar {
            rev: t.rev.get_untracked(),
            item,
            frases: ct::frases_do_apagar(&vai),
            traco,
        }));
    }
}

/// Apaga a parede ou a abertura (`croqui::itens::apagar`), numa edição só. Os avisos vão para a faixa. Pelo
/// gesto (`traco` é `Some`), a faixa diz "Parede apagada." (ou a abertura) e oferece "Era parede".
fn apagar_item(t: &Trabalho, item: Item, traco: Option<TracoDoGesto>) {
    // O tipo se lê antes de apagar: depois, a abertura já não está no projeto.
    let tipo = abas::ler(t.ctx, t.id, |p, _| match item {
        Item::Parede(_) => None,
        Item::Abertura(id) => p.aberturas().obter(id).map(|a| a.tipo),
    })
    .flatten();
    // A parede apagada continua sendo "desenhada nesta sessão" (o conjunto `dc` não muda): apagar e desfazer
    // não pode mudar a origem dela.
    let feito = abas::editar(t.ctx, t.id, |p, _| croqui::itens::apagar(p, item));
    t.painel.set(None);
    match feito {
        Ok(apagado) => match traco {
            Some(traco) => {
                let mut partes = vec![ct::frase_do_apagado(tipo).to_owned()];
                partes.extend(apagado.avisos);
                let rev = t.rev.get_untracked();
                abas::avisar_gesto(
                    t.ctx,
                    t.id,
                    partes.join(" "),
                    GestoDesfazivel {
                        rev,
                        traco,
                        passo: true,
                        apagou: true,
                    },
                );
            }
            None => {
                if !apagado.avisos.is_empty() {
                    abas::avisar_folha(t.ctx, t.id, apagado.avisos.join(" "));
                }
            }
        },
        Err(motivo) => abas::avisar_folha(t.ctx, t.id, motivo),
    }
}

/// Corrige a medida: a prévia primeiro (se ela mexe em móvel, parede do projeto ou cômodo que não acompanha,
/// pergunta antes); depois `definir`, numa edição só. Erro fica no painel.
fn aplicar_medida(t: &Trabalho, cota: Cota, valor: Option<f64>, travar: bool, confirmado: bool) {
    let Some(valor) = valor else {
        erro_no_painel(t, "Digite a nova medida.".to_owned());
        return;
    };
    let nivel = nivel_da_folha(t);
    let previa = abas::ler(t.ctx, t.id, |p, dc| {
        croqui::medidas::prever(p, nivel, &cota.alvo, valor, dc)
    })
    .unwrap_or_else(|| Err("Este projeto ainda está abrindo.".to_owned()));
    let previa: Previa = match previa {
        Ok(previa) => previa,
        Err(motivo) => {
            erro_no_painel(t, motivo);
            return;
        }
    };
    if !confirmado && ct::precisa_perguntar(&previa) {
        zerar_rolagem(t);
        t.painel.update(|p| {
            if let Some(Painel::Medida { pergunta, erro, .. }) = p.as_mut() {
                *pergunta = Some(previa);
                *erro = None;
            }
        });
        return;
    }
    let cabia = cabe_na_folha(t);
    let feito = abas::editar(t.ctx, t.id, |p, dc| {
        croqui::medidas::definir(p, nivel, &cota.alvo, valor, travar, dc)
    });
    match feito {
        Ok(depois) => {
            t.painel.set(None);
            let outras = ct::texto_das_outras_mudancas(&depois.mudancas);
            let revisao = t.rev.get_untracked();
            destacar(t, depois.mudancas.iter().map(|m| m.meio).collect(), revisao);
            reenquadrar_se_saiu(t, cabia);
            // Confirmar (com "Travar esta medida" marcado) abre a próxima que falta. Corrigir uma já travada, ou
            // uma cota de eixo, só fecha o painel. Sem próxima, a faixa diz que tudo foi conferido.
            let confirmou = travar && ct::pode_travar(&cota) && cota.trava == Trava::Livre;
            let mut avisos: Vec<String> = outras.into_iter().collect();
            if confirmou && !abrir_proxima(t, Some((&cota, valor))) {
                let fim = match cotas_da_folha(t) {
                    Some(lista) => ct::frase_do_fim(&lista),
                    None => "Todas as medidas foram conferidas.",
                };
                avisos.push(fim.to_owned());
            }
            if !avisos.is_empty() {
                abas::avisar_folha(t.ctx, t.id, avisos.join(" "));
            }
        }
        Err(motivo) => erro_no_painel(t, motivo),
    }
}

/// Trava ou destrava a cota, sem mudar o valor.
fn travar_cota(t: &Trabalho, alvo: Alvo, travada: bool) {
    let nivel = nivel_da_folha(t);
    match abas::editar(t.ctx, t.id, |p, _| {
        croqui::medidas::travar(p, nivel, &alvo, travada).map(|r| ((), r))
    }) {
        Ok(()) => t.painel.set(None),
        Err(motivo) => erro_no_painel(t, motivo),
    }
}

/// Aplica largura, altura e peitoril (janela) à abertura, pelo `croqui`.
fn aplicar_abertura(
    t: &Trabalho,
    id: Id<Abertura>,
    tipo: modelo::TipoAbertura,
    campos: &[CampoDeValor],
) {
    let Some(largura) = campos.first().and_then(|c| c.valor()) else {
        erro_no_painel(t, "Digite a largura.".to_owned());
        return;
    };
    let Some(altura) = campos.get(1).and_then(|c| c.valor()) else {
        erro_no_painel(t, "Digite a altura.".to_owned());
        return;
    };
    let janela = tipo == modelo::TipoAbertura::Janela;
    let peitoril = if janela {
        match campos.get(2).and_then(|c| c.valor()) {
            Some(valor) => valor,
            None => {
                erro_no_painel(t, "Digite o peitoril.".to_owned());
                return;
            }
        }
    } else {
        abas::ler(t.ctx, t.id, |p, _| {
            p.aberturas().obter(id).map(|a| a.peitoril)
        })
        .flatten()
        .unwrap_or(0.0)
    };
    let modelo = ModeloDeAbertura {
        tipo,
        largura,
        altura,
        peitoril,
    };
    match abas::editar(t.ctx, t.id, |p, _| {
        croqui::itens::alterar_abertura(p, id, &modelo).map(|r| ((), r))
    }) {
        Ok(()) => t.painel.set(None),
        Err(motivo) => erro_no_painel(t, motivo),
    }
}

/// Troca a dobradiça e/ou o lado da porta do painel.
fn virar(t: &Trabalho, dobradica: bool, lado: bool) {
    let Some(Painel::Abertura { id, .. }) = t.painel.get_untracked() else {
        return;
    };
    match abas::editar(t.ctx, t.id, |p, _| {
        croqui::itens::virar_porta(p, id, dobradica, lado).map(|r| ((), r))
    }) {
        // O painel continua aberto, com os campos que a pessoa digitou, na revisão nova (a porta já virada).
        Ok(()) => {
            let nova = t.rev.get_untracked();
            t.painel.update(|p| {
                if let Some(Painel::Abertura { rev, erro, .. }) = p.as_mut() {
                    *rev = nova;
                    *erro = None;
                }
            });
        }
        Err(motivo) => erro_no_painel(t, motivo),
    }
}

/// Digitar ou mudar de campo zera o erro do painel: ele era da tentativa anterior.
fn limpar_erro(painel: &mut Option<Painel>) {
    match painel.as_mut() {
        Some(Painel::Medida { erro, .. }) | Some(Painel::Abertura { erro, .. }) => *erro = None,
        _ => {}
    }
}

/// Aplica a ação de um painel.
fn executar(t: &Trabalho, acao: AcaoDoPainel) {
    match acao {
        // O teclado físico (`TeclaFisica`) nasce em qualquer painel da vista da parede; aqui age como `Tecla`.
        AcaoDoPainel::Tecla(tecla) | AcaoDoPainel::TeclaFisica(tecla) => t.painel.update(|p| {
            limpar_erro(p);
            if let Some(campo) = p.as_mut().and_then(Painel::campo_ativo_mut) {
                campo.tecla(tecla);
            }
        }),
        AcaoDoPainel::Campo(indice) => t.painel.update(|p| {
            limpar_erro(p);
            if let Some(Painel::Abertura { ativo, .. }) = p.as_mut() {
                *ativo = indice;
            }
        }),
        // Uma cota que não se corrige aqui (travada, conferir) não aplica nada: o painel só explica.
        AcaoDoPainel::Aplicar => match t.painel.get_untracked() {
            // Um toque duplo (ou o Enter que se repete) logo depois de a próxima abrir não confirma o palpite dela.
            Some(Painel::Medida { .. })
                if ct::aplicar_cedo_demais(t.aberta_sozinha.get(), js_sys::Date::now()) => {}
            Some(Painel::Medida {
                cota,
                campo,
                travar,
                ..
            }) if cota.editavel => {
                aplicar_medida(t, cota, campo.valor(), travar, false);
            }
            Some(Painel::Abertura {
                id, tipo, campos, ..
            }) => aplicar_abertura(t, id, tipo, &campos),
            _ => {}
        },
        AcaoDoPainel::AplicarAssim => {
            if let Some(Painel::Medida {
                cota,
                campo,
                travar,
                ..
            }) = t.painel.get_untracked()
            {
                aplicar_medida(t, cota, campo.valor(), travar, true);
            }
        }
        AcaoDoPainel::Voltar => t.painel.update(|p| {
            if let Some(Painel::Medida { pergunta, .. }) = p.as_mut() {
                *pergunta = None;
            }
        }),
        // "Destravar" logo depois de a próxima abrir sozinha espera, como o "Aplicar" (P0): a próxima pode ser uma
        // "conferir", com "Destravar" no rodapé. Aberto pela pessoa, vale na hora.
        AcaoDoPainel::Travar(travada) => match t.painel.get_untracked() {
            Some(Painel::Medida { .. })
                if ct::aplicar_cedo_demais(t.aberta_sozinha.get(), js_sys::Date::now()) => {}
            Some(Painel::Medida { cota, .. }) => travar_cota(t, cota.alvo, travada),
            _ => {}
        },
        AcaoDoPainel::AlternarTravar => t.painel.update(|p| {
            if let Some(Painel::Medida { travar, .. }) = p.as_mut() {
                *travar = !*travar;
            }
        }),
        AcaoDoPainel::Apagar => match t.painel.get_untracked() {
            Some(Painel::Parede { id, .. }) => apagar_ou_perguntar(t, Item::Parede(id), None),
            Some(Painel::Abertura { id, .. }) => apagar_ou_perguntar(t, Item::Abertura(id), None),
            _ => {}
        },
        AcaoDoPainel::ConfirmarApagar => {
            if let Some(Painel::Apagar { item, traco, .. }) = t.painel.get_untracked() {
                apagar_item(t, item, traco);
            }
        }
        // O apagar da caneta ainda não mudou nada: "Era parede" só fecha a pergunta e cria as paredes.
        AcaoDoPainel::EraParede => {
            if let Some(Painel::Apagar {
                traco: Some(traco), ..
            }) = t.painel.get_untracked()
            {
                t.painel.set(None);
                paredes_do_traco(t, &traco, ct::frase_do_era_parede(true, false));
            }
        }
        // As ações do painel da peça e do móvel (M3b-2) não fazem nada na folha.
        AcaoDoPainel::VerMovel | AcaoDoPainel::VerPeca(_) => {}
        AcaoDoPainel::AbrirAjuda => {
            zerar_rolagem(t);
            t.posicao.set(ct::PosicaoDoPainel {
                esquerda: false,
                em_cima: false,
            });
            t.painel.update(|p| {
                *p = if matches!(p, Some(Painel::Ajuda)) {
                    None
                } else {
                    Some(Painel::Ajuda)
                };
            });
        }
        AcaoDoPainel::TrocarDobradica => virar(t, true, false),
        AcaoDoPainel::OutroLado => virar(t, false, true),
        AcaoDoPainel::Fechar => t.painel.set(None),
        AcaoDoPainel::DetalharParede => {
            if let Some(Painel::Parede {
                detalhe: Some(alvo),
                ..
            }) = t.painel.get_untracked()
            {
                t.painel.set(None);
                // A passagem (só desenho) é pedida antes: ela mede a planta que sai, e o detalhe troca logo depois.
                super::passagem::pedir_ida(
                    t.ctx,
                    t.id,
                    t.s,
                    nivel_da_folha(t),
                    alvo,
                    t.planta.get_untracked(),
                );
                let topo = abas::topo_do_historico(t.ctx, t.id);
                t.s.detalhe.set(Some(abas::Detalhe {
                    alvo,
                    topo,
                    avisado: false,
                }));
            }
        }
        AcaoDoPainel::Espessura(espessura) => t.s.espessura.set(espessura),
        AcaoDoPainel::Altura(altura) => t.s.altura.set(altura),
        // Cada botão abre o seu painel, ou o fecha se já está aberto; com o outro aberto, troca por ele.
        AcaoDoPainel::AbrirEspessuraNova => {
            zerar_rolagem(t);
            t.painel.update(|p| {
                *p = if matches!(p, Some(Painel::EspessuraNova)) {
                    None
                } else {
                    Some(Painel::EspessuraNova)
                };
            });
        }
        AcaoDoPainel::AbrirAlturaNova => {
            zerar_rolagem(t);
            t.painel.update(|p| {
                *p = if matches!(p, Some(Painel::AlturaNova)) {
                    None
                } else {
                    Some(Painel::AlturaNova)
                };
            });
        }
        // A marcação de ponto é da vista da parede (`parede.rs`); a folha da planta não faz nada com ela.
        AcaoDoPainel::MarcarTipo(_) => {}
        // A grade do "Móvel novo" é da vista da parede (`parede`); a planta não a mostra.
        AcaoDoPainel::TipoDeMovel(_) => {}
        AcaoDoPainel::MenosModulos | AcaoDoPainel::MaisModulos | AcaoDoPainel::CriarModulos => {}
        AcaoDoPainel::Lado(_) => {}
        // As curvas do ponto ("Faz curva", "Tirar curva", "Vira para" e a medida do trecho) são da vista da parede.
        AcaoDoPainel::FazCurva(_)
        | AcaoDoPainel::TirarCurva(_)
        | AcaoDoPainel::Vira(_)
        | AcaoDoPainel::Trecho(..) => {}
    }
}

/// O toque conforme a ferramenta. Parede: cota (corrigir), depois abertura ou parede (painel). Porta, janela
/// ou vão: abre a abertura na parede tocada, ou avisa. Apagar: apaga ou pergunta.
fn tocar(t: &Trabalho, ponto: Ponto) {
    if abas::somente_leitura(t.ctx, t.id) {
        abas::avisar_folha(t.ctx, t.id, abas::SO_LEITURA.to_owned());
        return;
    }
    let camera = t.s.camera.get_untracked();
    let tela = t.tela.get_untracked();
    let mundo = camera.para_mundo(ponto, tela);
    let nivel = nivel_da_folha(t);
    let raio = ct::raio_do_toque_mm(camera.px_por_mm);
    let ferramenta = t.ferramenta.get_untracked();
    match ferramenta {
        Ferramenta::Parede => {
            let cotas = t.cotas.get_untracked();
            let em_edicao = t.painel.with_untracked(|p| match p {
                Some(Painel::Medida { cota, .. }) => Some(cota.alvo.clone()),
                _ => None,
            });
            let na_tela = ct::cotas_na_tela(&cotas, camera, tela, em_edicao.as_ref());
            if let Some(indice) = ct::cota_no_toque(&na_tela, ponto) {
                let cota = cotas[indice].clone();
                match ct::toque_na_cota(&cota) {
                    // Livre e sem edição: a faixa diz o motivo, e nada abre.
                    ct::ToqueNaCota::SemEdicao => {
                        abas::avisar_folha(t.ctx, t.id, MSG_SEM_EDICAO.to_owned());
                    }
                    // Editável, travada ou conferir: o painel abre (com a explicação, se não se corrige).
                    ct::ToqueNaCota::Corrigir | ct::ToqueNaCota::SoExplicar => {
                        let situacao = t
                            .situacoes
                            .get_untracked()
                            .get(indice)
                            .copied()
                            .unwrap_or(Situacao::Estimada);
                        posicionar(t, ponto);
                        abrir_medida(t, cota, situacao);
                    }
                }
                return;
            }
            match item_sob(t, nivel, mundo, raio) {
                Some(Item::Abertura(id)) => {
                    posicionar(t, ponto);
                    abrir_abertura(t, id);
                }
                Some(Item::Parede(id)) => {
                    posicionar(t, ponto);
                    abrir_parede(t, id, mundo);
                }
                None => t.painel.set(None),
            }
        }
        Ferramenta::Porta | Ferramenta::Janela | Ferramenta::Vao => {
            let Some(modelo) = ferramenta.modelo_de_abertura() else {
                return;
            };
            let feito = abas::editar(t.ctx, t.id, |p, _| {
                croqui::itens::inserir_abertura(
                    p,
                    nivel,
                    mundo,
                    raio,
                    &modelo,
                    LadoPorta::Esquerda,
                    Fase::Existente,
                )
            });
            fim_da_abertura_nova(t, ferramenta, feito, ponto);
        }
        Ferramenta::Apagar => {
            if let Some(item) = item_sob(t, nivel, mundo, raio) {
                posicionar(t, ponto);
                apagar_ou_perguntar(t, item, None);
            }
        }
    }
}
