//! Quando a tela é de celular: o lado menor da janela até 600 px (o CSS
//! só olha a classe). O `App` chama `acompanhar` uma vez; daí em diante, o `<body>` ganha as classes `celular` (a
//! janela é de celular) e `com-projeto` (há uma aba na frente), e o CSS do cabeçalho do celular vale só
//! com as duas (ver `cabecalho.rs` e o `index.html`). Também aqui: a barra de baixo do croqui no celular
//! (`barra_do_celular`) e o painel "Mais" (`painel_mais`). Desde a etapa 4a, o `<body>` ganha também `nova` (a tela
//! nova) e `tablet` (a tela nova fora do celular). Desde a etapa 5a, `nova` vale em toda a página, inclusive na parede
//! de frente; `tablet` é o que não é celular. Com `nova`, o CSS do celular e o do tablet são o mesmo `body.nova` (ver
//! `tablet.rs`).

use std::cell::Cell;
use std::rc::Rc;

use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::Ctx;
use super::abas::{self, CroquiSinais};
use super::barra::{self, PecasDaBarra, escolher_ferramenta, nivel_da_barra};
use super::icones::{Icone, icone};
use super::painel::{
    Acao as AcaoDoPainel, Painel, Quando, barra_de_ferramentas, botao, botoes_da_parede_nova,
    moldura,
};
use super::{Aba, Estado};
use crate::croqui_tela::{Ferramenta, PosicaoDoPainel};
use crate::resumo::Resumo;

/// A consulta de mídia do celular: até 600 px de largura, ou deitado (até 500 px de altura) com toque. Um tablet
/// pequeno deitado (perto de 600 px) continua tablet, e uma janela baixa de computador com mouse não conta.
#[cfg(target_arch = "wasm32")]
const CONSULTA: &str = "(max-width: 600px), (max-height: 500px) and (pointer: coarse)";

/// `true` se a janela casa com a consulta de celular.
#[cfg(target_arch = "wasm32")]
fn janela_e_celular() -> bool {
    web_sys::window()
        .and_then(|janela| janela.match_media(CONSULTA).ok().flatten())
        .is_some_and(|lista| lista.matches())
}

/// Fora do navegador (os testes do Linux) não há janela: não é celular.
#[cfg(not(target_arch = "wasm32"))]
fn janela_e_celular() -> bool {
    false
}

/// Põe ou tira as classes `celular`, `com-projeto`, `nova` e `tablet` do `<body>`. `nova` é sempre posta: a tela nova
/// vale em toda a página (no celular, no tablet e no computador, inclusive na parede de frente). `tablet` é a tela
/// nova fora do celular.
#[cfg(target_arch = "wasm32")]
fn marcar_o_corpo(celular: bool, com_projeto: bool) {
    let corpo = web_sys::window()
        .and_then(|janela| janela.document())
        .and_then(|documento| documento.body());
    let Some(corpo) = corpo else {
        return;
    };
    let classes = corpo.class_list();
    let _ = classes.toggle_with_force("celular", celular);
    let _ = classes.toggle_with_force("com-projeto", com_projeto);
    let _ = classes.toggle_with_force("nova", true);
    let _ = classes.toggle_with_force("tablet", !celular);
}

/// Fora do navegador não há `<body>` para marcar.
#[cfg(not(target_arch = "wasm32"))]
fn marcar_o_corpo(_celular: bool, _com_projeto: bool) {}

/// Escuta o `resize` da janela (girar o aparelho dispara o evento) e repete a conta.
#[cfg(target_arch = "wasm32")]
fn ouvir_redimensionar(conferir: impl Fn() + 'static) {
    leptos::prelude::window_event_listener(leptos::ev::resize, move |_| conferir());
}

/// Fora do navegador não há janela para ouvir.
#[cfg(not(target_arch = "wasm32"))]
fn ouvir_redimensionar(_conferir: impl Fn() + 'static) {}

/// Liga o acompanhamento do celular: grava `ctx.celular` (só quando muda), repete a conta a cada `resize`
/// e mantém as classes do `<body>` em dia. Chamada uma vez, no começo do `App`.
pub(super) fn acompanhar(ctx: Ctx) {
    let conferir = move || {
        let agora = janela_e_celular();
        if ctx.celular.get_untracked() != agora {
            ctx.celular.set(agora);
        }
    };
    conferir();
    ouvir_redimensionar(conferir);
    Effect::new(move |_| {
        marcar_o_corpo(ctx.celular.get(), ctx.frente.get().is_some());
    });
}

/// A barra de baixo do croqui no celular: a faixa de opções (46 px) e, embaixo, as sete colunas (Selecionar, Parede, Porta,
/// Janela, Vão, Apagar e Mais). O seletor de nível flutua sobre o desenho.
pub(super) fn barra_do_celular(pecas: PecasDaBarra) -> impl IntoView {
    let PecasDaBarra {
        painel,
        ferramenta,
        quando,
        ..
    } = pecas;
    view! {
        <div class="croqui-barra barra-de-baixo">
            {nivel_da_barra(pecas)}
            <div class="opcoes-da-ferramenta">{move || opcoes_da_ferramenta(pecas, true)}</div>
            <div class="ferramentas-de-baixo">
                {barra_de_ferramentas(ferramenta, escolher_ferramenta(painel, ferramenta), true)}
                <button
                    type="button"
                    class="ferramenta botao-mais"
                    aria-label="Mais"
                    aria-expanded=move || {
                        if painel.with(|p| matches!(p, Some(Painel::Mais))) { "true" } else { "false" }
                    }
                    on:click=move |_| quando.with_value(|q| q(AcaoDoPainel::AbrirMais))
                >
                    {icone(Icone::Mais)}
                    <span>"Mais"</span>
                </button>
            </div>
        </div>
    }
}

/// A faixa de opções da ferramenta da vez (em pé, sempre 46 px, na página). Selecionar: a frase dele, sempre, mesmo
/// com o dedo desligado (com ela o dedo não desenha, então o "Ligar" não aparece). Parede: os dois botões da parede
/// nova. Porta, Janela e Vão: o aviso de fora da parede. Apagar: a frase do apagar. Com o dedo desligado, o "Ligar"
/// (na Parede, ao lado de Espessura e Altura; nas outras, no lugar da frase). `com_ligar` é `false` no tablet, onde o
/// "Dedo" já está na barra do lado: então o "Ligar" nunca aparece.
pub(super) fn opcoes_da_ferramenta(pecas: PecasDaBarra, com_ligar: bool) -> AnyView {
    let PecasDaBarra {
        painel,
        s,
        ferramenta,
        quando,
        ..
    } = pecas;
    let quando = quando.get_value();
    let ligar = (com_ligar && !s.dedo.get()).then(|| botao_ligar_o_dedo(s));
    match ferramenta.get() {
        Ferramenta::Selecionar => {
            view! { <p class="frase-da-ferramenta">{barra::FRASE_DO_SELECIONAR}</p> }.into_any()
        }
        Ferramenta::Parede => {
            let (espessura, altura) = (s.espessura.get(), s.altura.get());
            view! {
                {painel.with(|p| botoes_da_parede_nova(&quando, p.as_ref(), espessura, altura))}
                {ligar}
            }
            .into_any()
        }
        outra => {
            let frase = match outra {
                Ferramenta::Apagar => Some(barra::FRASE_DO_APAGAR),
                _ => outra.aviso_fora_da_parede(),
            };
            match (ligar, frase) {
                (Some(botao_ligar), _) => botao_ligar,
                (None, Some(texto)) => {
                    view! { <p class="frase-da-ferramenta">{texto}</p> }.into_any()
                }
                (None, None) => "".into_any(),
            }
        }
    }
}

/// O "Dedo desligado. Ligar" (com "Desenhar com o dedo" desligado): liga o dedo sem abrir o "Mais". A barra de baixo da
/// parede de frente usa o mesmo botão (`barra_da_parede.rs`).
pub(super) fn botao_ligar_o_dedo(s: CroquiSinais) -> AnyView {
    view! {
        <button
            type="button"
            class="botao secundario"
            aria-label="Ligar desenhar com o dedo"
            on:click=move |_| {
                s.dedo.set(true);
                s.dedo_manual.set(true);
            }
        >
            "Dedo desligado. Ligar"
        </button>
    }
    .into_any()
}

/// Onde o painel "Mais" está: no croqui do celular (`Croqui`); na parede de frente, no celular (`Parede`) ou no tablet
/// e no computador (`ParedeDoTablet`, onde o "Ajustar" já está no zoom); ou no cabeçalho do tablet (`Tablet`), onde
/// "Ajustar" e "Desenhar com o dedo" já estão na tela.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OndeEstaOMais {
    Croqui,
    Parede,
    ParedeDoTablet,
    Tablet,
}

impl OndeEstaOMais {
    /// A parede de frente: o "Mais" dela no celular ou no tablet.
    pub(super) fn na_parede(ctx: Ctx) -> Self {
        if ctx.celular.get() {
            Self::Parede
        } else {
            Self::ParedeDoTablet
        }
    }

    /// O que o painel mostra em cada lugar: ("Ajustar", "Desenhar com o dedo", "Como desenhar"). Sem `_`: lugar novo
    /// tem de decidir.
    fn linhas(self) -> (bool, bool, bool) {
        match self {
            Self::Croqui => (true, true, true),
            Self::Parede => (true, true, false),
            Self::Tablet => (false, false, true),
            Self::ParedeDoTablet => (false, true, false),
        }
    }
}

/// O painel "Mais": "Ajustar", "Desenhar com o dedo", "Como desenhar", "Exportar", o nome do projeto e o resumo. A
/// folha o desenha (precisa de `ctx` e do id); cada toque passa por `quando`, como nos outros painéis. Na parede de
/// frente, não há "Como desenhar": a ajuda é a do croqui. No tablet (`Tablet`), não há "Ajustar" nem "Desenhar com o
/// dedo", que estão na tela (`linhas`).
pub(super) fn painel_mais(
    ctx: Ctx,
    id: u64,
    s: CroquiSinais,
    quando: &Quando,
    posicao: PosicaoDoPainel,
    rolagem: Rc<Cell<i32>>,
    onde: OndeEstaOMais,
) -> AnyView {
    let (com_ajustar, com_dedo, com_ajuda) = onde.linhas();
    let conteudo = view! {
        <div class="painel-mais">
            {com_ajustar.then(|| linha_do_mais(quando, Some(Icone::Ajustar), "Ajustar", AcaoDoPainel::Ajustar))}
            {com_dedo.then(|| botao_do_dedo(quando, s))}
            {com_ajuda.then(|| linha_do_mais(quando, None, "Como desenhar", AcaoDoPainel::AbrirAjuda))}
            {linha_do_mais(quando, None, "Exportar", AcaoDoPainel::Exportar)}
            {campo_do_nome(ctx, id)}
            {resumo_do_projeto(ctx, id)}
        </div>
    }
    .into_any();
    let acoes = view! {
        <div class="painel-acoes">
            {botao(quando, "Fechar", AcaoDoPainel::Fechar, "botao secundario")}
        </div>
    }
    .into_any();
    moldura("Mais", "Mais", posicao, rolagem, conteudo, acoes)
}

/// Uma linha do painel "Mais": o ícone (se houver) e o texto. Tocar chama a ação.
fn linha_do_mais(
    quando: &Quando,
    icone_da_linha: Option<Icone>,
    rotulo: &str,
    acao: AcaoDoPainel,
) -> AnyView {
    let quando = Rc::clone(quando);
    let rotulo = rotulo.to_owned();
    view! {
        <button type="button" class="botao secundario botao-do-mais" on:click=move |_| quando(acao)>
            {icone_da_linha.map(icone)}
            <span>{rotulo}</span>
        </button>
    }
    .into_any()
}

/// "Desenhar com o dedo": liga e desliga, sem fechar o painel. O `aria-pressed` segue `s.dedo`.
fn botao_do_dedo(quando: &Quando, s: CroquiSinais) -> AnyView {
    let quando = Rc::clone(quando);
    view! {
        <button
            type="button"
            class="botao secundario botao-do-mais"
            aria-pressed=move || if s.dedo.get() { "true" } else { "false" }
            on:click=move |_| quando(AcaoDoPainel::AlternarDedo)
        >
            <span>"Desenhar com o dedo"</span>
        </button>
    }
    .into_any()
}

/// O sinal do nome do projeto da frente (o mesmo do campo "Nome do projeto" da tela), se ele é a aba aberta.
fn sinal_do_nome(ctx: Ctx, id: u64) -> Option<RwSignal<String>> {
    ctx.estado.with_untracked(|estado| match estado {
        Estado::Aberto(visto) if visto.controles.id == id => Some(visto.controles.nome),
        _ => None,
    })
}

/// O aviso quando o nome fica vazio depois do `trim`. Mesmo texto de `criar_projeto` (tela.rs).
const NOME_VAZIO: &str = "Dê um nome ao projeto.";

/// `true` se a aba `id` está com o croqui na tela (não a Planta nem o 3D). Com a parede de frente aberta, o croqui
/// continua na tela, então conta.
fn croqui_na_tela(ctx: Ctx, id: u64) -> bool {
    ctx.estado.with_untracked(|estado| match estado {
        Estado::Aberto(visto) => {
            visto.controles.id == id && visto.controles.aba.get_untracked() == Aba::Croqui
        }
        _ => false,
    })
}

/// "Renomear" e o Enter do campo: renomeia, e se deu certo a faixa da folha diz o nome novo (a falha vai pela
/// própria `abas::renomear`). A frase só sai com o croqui na tela: na Planta e no 3D a faixa da folha não está
/// na tela. Nome vazio não renomeia: `vazio` mostra `NOME_VAZIO` embaixo do campo (a faixa da folha ficaria atrás
/// do painel), e o "Mais" fica aberto.
fn renomear_pelo_mais(ctx: Ctx, id: u64, nome: RwSignal<String>, vazio: RwSignal<bool>) {
    let novo = nome.get_untracked();
    if novo.trim().is_empty() {
        vazio.set(true);
        return;
    }
    if abas::renomear_e_dizer(ctx, id, novo.clone()) && croqui_na_tela(ctx, id) {
        abas::avisar_folha(
            ctx,
            id,
            format!("Projeto renomeado para “{}”.", novo.trim()),
        );
    }
}

/// O campo "Nome do projeto" e o "Renomear". Não aparecem em só leitura. O campo é um sinal próprio: digitar não
/// refaz o painel (o valor digitado não some). `pub(super)`: o "Mais" do tablet (`mais_do_projeto.rs`) também o mostra.
pub(super) fn campo_do_nome(ctx: Ctx, id: u64) -> AnyView {
    let Some(nome) = sinal_do_nome(ctx, id) else {
        return "".into_any();
    };
    if abas::somente_leitura(ctx, id) {
        return "".into_any();
    }
    let vazio = RwSignal::new(false);
    view! {
        <section class="renomear-do-mais">
            <label class="rotulo-campo">
                "Nome do projeto"
                <input
                    type="text"
                    class="campo"
                    prop:value=move || nome.get()
                    enterkeyhint="done"
                    on:input=move |ev| {
                        vazio.set(false);
                        nome.set(event_target_value(&ev));
                    }
                    on:keydown=move |ev: web_sys::KeyboardEvent| {
                        if ev.key() == "Enter" {
                            ev.prevent_default();
                            renomear_pelo_mais(ctx, id, nome, vazio);
                            if let Some(campo) = ev.target().and_then(|alvo| alvo.dyn_into::<web_sys::HtmlElement>().ok()) {
                                let _ = campo.blur();
                            }
                        }
                    }
                />
            </label>
            {move || vazio.get().then(|| view! { <p class="painel-erro" role="alert">{NOME_VAZIO}</p> })}
            <button
                type="button"
                class="botao secundario"
                on:click=move |_| renomear_pelo_mais(ctx, id, nome, vazio)
            >
                "Renomear"
            </button>
        </section>
    }
    .into_any()
}

/// O resumo do projeto de agora e os avisos dele, se houver (como na aba Planta).
pub(super) fn resumo_do_projeto(ctx: Ctx, id: u64) -> AnyView {
    let linhas = abas::ler(ctx, id, |p, _| Resumo::de(p).linhas()).unwrap_or_default();
    let avisos = ctx.estado.with_untracked(|estado| match estado {
        Estado::Aberto(visto) if visto.controles.id == id => visto.avisos.clone(),
        _ => Vec::new(),
    });
    view! {
        <section class="resumo">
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
            {avisos
                .into_iter()
                .map(|aviso| view! { <p class="aviso">{aviso}</p> })
                .collect_view()}
        </section>
    }
    .into_any()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn fora_do_navegador_a_janela_nunca_e_celular() {
        // Sem navegador não há janela: os testes nativos seguem com a tela de sempre.
        assert!(!janela_e_celular());
    }

    #[test]
    fn cada_lugar_do_mais_mostra_as_linhas_certas() {
        // (Ajustar, Desenhar com o dedo, Como desenhar), um lugar por vez.
        assert_eq!(OndeEstaOMais::Croqui.linhas(), (true, true, true));
        assert_eq!(OndeEstaOMais::Parede.linhas(), (true, true, false));
        assert_eq!(OndeEstaOMais::Tablet.linhas(), (false, false, true));
        assert_eq!(OndeEstaOMais::ParedeDoTablet.linhas(), (false, true, false));
    }
}
