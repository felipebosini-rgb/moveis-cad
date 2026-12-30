//! O cabeçalho da tela. Sem projeto na frente, é a barra de sempre (o título, a faixa dos projetos abertos e o
//! "Abrir…"). Com um projeto na frente (no celular, no tablet e no computador, inclusive na parede de frente), é a
//! tela nova: uma linha de 48 px: voltar, o nome do projeto (que abre a lista dos abertos), desfazer, refazer, o
//! "Mais" do tablet (só no tablet) e Salvar. A lista é a faixa em coluna, com o "Abrir…" embaixo. O CSS da tela nova
//! vale com as classes `nova` e `com-projeto` no `<body>` (ver `celular.rs` e `tablet.rs`).

use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::abas::{self, CroquiSinais, Faixa, PedidoDaVista};
use super::barra::{rotulo_do_desfazer, rotulo_do_refazer};
use super::faixa;
use super::icones::{Icone, icone};
use super::parede::{MSG_ANTES_DE_SALVAR, MSG_CONFIRME_PRIMEIRO};
use super::passagem;
use super::tablet;
use super::{Aba, Ctx, Estado};

/// O cabeçalho da tela: o da tela nova quando há um projeto na frente; o de sempre no resto. A lista do celular
/// (`lista_aberta`) é desta função, para sobreviver às trocas.
pub(super) fn cabecalho(ctx: Ctx) -> impl IntoView {
    let lista_aberta = RwSignal::new(false);
    let com_projeto = Memo::new(move |_| ctx.frente.with(Option::is_some));
    // A lista fecha quando a aba da frente muda (outro projeto, ou a volta à lista), ou quando entra ou sai o projeto
    // da frente. Quando a frente muda, o "Mais" da aba que saiu da frente também fecha (ele não some sozinho).
    Effect::new(move |anterior: Option<Option<u64>>| {
        let frente = ctx.frente.get();
        com_projeto.track();
        lista_aberta.set(false);
        if let Some(s) = anterior
            .flatten()
            .filter(|antiga| Some(*antiga) != frente)
            .and_then(|antiga| abas::sinais_do_croqui(ctx, antiga))
        {
            s.mais_aberto.set(false);
        }
        frente
    });
    move || {
        if com_projeto.get() {
            cabecalho_do_celular(ctx, lista_aberta).into_any()
        } else {
            cabecalho_de_hoje(ctx).into_any()
        }
    }
}

/// O cabeçalho de sempre: o título, a faixa dos projetos abertos e o "Abrir…".
fn cabecalho_de_hoje(ctx: Ctx) -> impl IntoView {
    view! {
        <header class="barra">
            <h1 class:sr-only=move || !ctx.faixa.get().is_empty()>"Axiordos Arq"</h1>
            {faixa::barra_de_abas(ctx)}
            {botao_abrir(ctx)}
        </header>
    }
}

/// Até quando, em ms, um toque na seta depois de "Voltar para a planta" ainda é o segundo de um toque duplo.
const TOQUE_DUPLO_MS: f64 = 500.0;

/// O cabeçalho da tela nova (uma linha; no celular e no tablet) e, se a lista está aberta, a lista dos projetos
/// abertos com o "Abrir…". No tablet, o "Mais" fica entre o desfazer e o refazer e o Salvar (`tablet.rs`).
fn cabecalho_do_celular(ctx: Ctx, lista_aberta: RwSignal<bool>) -> impl IntoView {
    // A hora do último "Voltar para a planta": o segundo toque de um toque duplo cairia em "Projetos", no mesmo lugar.
    let voltou_em = StoredValue::new(f64::NEG_INFINITY);
    fechar_a_lista_ao_tocar_fora(ctx, lista_aberta);
    fechar_a_lista_com_esc(lista_aberta);
    view! {
        <header class="barra barra-celular">
            <h1 class="sr-only">"Axiordos Arq"</h1>
            <button
                type="button"
                class="botao-icone projetos-lista"
                aria-label=move || if seta_volta_para_a_planta(ctx).is_some() { "Voltar para a planta" } else { "Projetos" }
                on:click=move |_| {
                    if let Some(s) = seta_volta_para_a_planta(ctx) {
                        voltou_em.set_value(passagem::agora());
                        s.pedido_da_vista.set(Some(PedidoDaVista::Voltar));
                    } else if passagem::agora() - voltou_em.get_value() >= TOQUE_DUPLO_MS
                        && !abas::segura_a_saida(ctx)
                    {
                        abas::ir_para_lista(ctx);
                    }
                }
            >
                {icone(Icone::Voltar)}
            </button>
            <button
                type="button"
                class="nome-do-projeto"
                aria-expanded=move || if lista_aberta.get() { "true" } else { "false" }
                aria-label=move || {
                    let (nome, pendente) = nome_da_frente(ctx);
                    if pendente {
                        format!("Projetos abertos: {nome}, alterações não salvas")
                    } else {
                        format!("Projetos abertos: {nome}")
                    }
                }
                on:click=move |_| lista_aberta.update(|aberta| *aberta = !*aberta)
            >
                <span class="projeto-aberto-nome-texto">{move || nome_da_frente(ctx).0}</span>
                {move || {
                    nome_da_frente(ctx)
                        .1
                        .then(|| view! { <span class="projeto-aberto-pendente">{" •"}</span> })
                }}
                {icone(Icone::Seta)}
            </button>
            {botoes_de_passo(ctx)}
            {tablet::botao_mais_do_cabecalho(ctx)}
            {botao_salvar_do_celular(ctx)}
        </header>
        {lista_de_abertos_do_celular(ctx, lista_aberta)}
    }
}

/// O "Abrir…" (ou "Abrir projetos (.axarq)", sem projeto aberto): um `<input type="file">` dentro do rótulo.
/// Usado pelos dois cabeçalhos.
fn botao_abrir(ctx: Ctx) -> impl IntoView {
    view! {
        <label class="botao" aria-label=move || (!ctx.faixa.get().is_empty()).then_some("Abrir projetos (.axarq)")>
            {move || if ctx.faixa.get().is_empty() { "Abrir projetos (.axarq)" } else { "Abrir…" }}
            <input
                type="file"
                accept=".axarq"
                multiple=true
                class="escolher"
                disabled=move || {
                    ctx.ocupado.get() || ctx.estado.with(|estado| matches!(estado, Estado::Erro(_)))
                }
                on:click=move |ev: web_sys::MouseEvent| {
                    if abas::segura_a_saida(ctx) {
                        ev.prevent_default();
                    }
                }
                on:change=move |ev| ao_escolher(ctx, ev)
            />
        </label>
    }
}

/// Escolheu arquivos no "Abrir…": importa. A escolha é limpa (os `File` já estão na mão), para os mesmos
/// arquivos poderem ser escolhidos de novo, porque o `change` não dispara para um valor que não mudou.
fn ao_escolher(ctx: Ctx, ev: web_sys::Event) {
    let Some(entrada) = ev
        .target()
        .and_then(|alvo| alvo.dyn_into::<web_sys::HtmlInputElement>().ok())
    else {
        return;
    };
    let arquivos: Vec<web_sys::File> = entrada
        .files()
        .map(|lista| (0..lista.length()).filter_map(|i| lista.get(i)).collect())
        .unwrap_or_default();
    entrada.set_value("");
    if !arquivos.is_empty() {
        super::importar(ctx, arquivos);
    }
}

/// A lista dos projetos abertos do celular, com o "Abrir…" embaixo. Fecha ao escolher um arquivo (o
/// `change` sobe até aqui), ao tocar num projeto (o clique num `.projeto-aberto`) e quando o "Abrir…" foi
/// recusado (medida digitada: `botao_abrir` cancela o clique). Assim a frase da recusa fica à vista na tela.
/// Num "Abrir…" que segue, a lista continua aberta até a escolha.
fn lista_de_abertos_do_celular(ctx: Ctx, lista_aberta: RwSignal<bool>) -> impl IntoView {
    move || {
        lista_aberta.get().then(|| {
            view! {
                <section
                    class="lista-de-abertos"
                    on:change=move |_| lista_aberta.set(false)
                    on:click=move |ev: web_sys::MouseEvent| {
                        if clicou_num_projeto(&ev) || ev.default_prevented() {
                            lista_aberta.set(false);
                        }
                    }
                >
                    {faixa::lista_de_abertos(ctx)}
                    {botao_abrir(ctx)}
                </section>
            }
        })
    }
}

/// No tablet, a lista cobre parte da barra de ferramentas: um toque fora dela (e fora do nome, que já a abre e fecha)
/// a fecha. No celular ela empurra a página e continua aberta, como sempre.
#[cfg(target_arch = "wasm32")]
fn fechar_a_lista_ao_tocar_fora(ctx: Ctx, lista_aberta: RwSignal<bool>) {
    let ouvinte = leptos::prelude::window_event_listener(
        leptos::ev::pointerdown,
        move |ev: web_sys::PointerEvent| {
            if ctx.celular.get_untracked() || !lista_aberta.get_untracked() {
                return;
            }
            let dentro = ev
                .target()
                .and_then(|alvo| alvo.dyn_into::<web_sys::Element>().ok())
                .and_then(|el| {
                    el.closest(".lista-de-abertos, .nome-do-projeto")
                        .ok()
                        .flatten()
                })
                .is_some();
            if !dentro {
                lista_aberta.set(false);
            }
        },
    );
    on_cleanup(move || ouvinte.remove());
}

/// Fora do navegador não há toque para ouvir.
#[cfg(not(target_arch = "wasm32"))]
fn fechar_a_lista_ao_tocar_fora(_ctx: Ctx, _lista_aberta: RwSignal<bool>) {}

/// Esc com a lista dos abertos na tela fecha só a lista. O ouvinte é de captura no `window` (como `ouvinte_de_toque`
/// em `parede.rs`), então roda antes dos ouvintes de Esc da fase seguinte, que não rodam. Sai com o cabeçalho.
#[cfg(target_arch = "wasm32")]
fn fechar_a_lista_com_esc(lista_aberta: RwSignal<bool>) {
    let chamada = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(
        move |ev: web_sys::KeyboardEvent| {
            if ev.key() == "Escape" && lista_aberta.get_untracked() {
                lista_aberta.set(false);
                ev.prevent_default();
                ev.stop_propagation();
            }
        },
    );
    if let Some(janela) = web_sys::window() {
        let _ = janela.add_event_listener_with_callback_and_bool(
            "keydown",
            chamada.as_ref().unchecked_ref(),
            true,
        );
    }
    let guardada = StoredValue::new_local(Some(chamada));
    on_cleanup(move || {
        if let Some(chamada) = guardada.try_update_value(Option::take).flatten()
            && let Some(janela) = web_sys::window()
        {
            let _ = janela.remove_event_listener_with_callback_and_bool(
                "keydown",
                chamada.as_ref().unchecked_ref(),
                true,
            );
        }
    });
}

/// Fora do navegador não há teclado para ouvir.
#[cfg(not(target_arch = "wasm32"))]
fn fechar_a_lista_com_esc(_lista_aberta: RwSignal<bool>) {}

/// A seta do cabeçalho volta à planta só no celular, com a parede de frente na tela. No tablet ela é sempre "Projetos"
/// (o "Voltar para a planta" está no alto do desenho). O rótulo e o clique leem esta função.
fn seta_volta_para_a_planta(ctx: Ctx) -> Option<CroquiSinais> {
    if ctx.celular.get() {
        parede_de_frente_na_frente(ctx).map(|(_, sinais)| sinais)
    } else {
        None
    }
}

/// `true` se o clique foi num projeto da lista (o nome ou o ×).
#[cfg(target_arch = "wasm32")]
fn clicou_num_projeto(ev: &web_sys::MouseEvent) -> bool {
    ev.target()
        .and_then(|alvo| alvo.dyn_into::<web_sys::Element>().ok())
        .and_then(|elemento| elemento.closest(".projeto-aberto").ok().flatten())
        .is_some()
}

/// Fora do navegador não há clique para olhar.
#[cfg(not(target_arch = "wasm32"))]
fn clicou_num_projeto(_ev: &web_sys::MouseEvent) -> bool {
    false
}

/// O nome do projeto da frente e se tem alteração não salva (o "•"). Lê `ctx.frente` na hora: nunca guarda
/// o id de uma troca anterior.
fn nome_da_frente(ctx: Ctx) -> (String, bool) {
    let Some(id) = ctx.frente.get() else {
        return (String::new(), false);
    };
    ctx.faixa.with(|faixa| {
        faixa
            .iter()
            .find(|aba: &&Faixa| aba.id == id)
            .map(|aba| (aba.base.clone(), aba.pendente))
            .unwrap_or_default()
    })
}

/// O id do projeto aberto na frente, quando a tela mostra o projeto (não a lista, não a recuperação).
pub(super) fn projeto_na_frente(ctx: Ctx) -> Option<u64> {
    ctx.estado.with(|estado| match estado {
        Estado::Aberto(visto) => Some(visto.controles.id),
        _ => None,
    })
}

/// A parede de frente que está na tela: a aba da frente está no croqui e tem uma parede aberta. Devolve o id e os
/// sinais da aba. Em Planta e 3D, a parede guardada não conta (a planta ou a vista 3D é que está na tela).
pub(super) fn parede_de_frente_na_frente(ctx: Ctx) -> Option<(u64, CroquiSinais)> {
    let id = ctx.estado.with(|estado| match estado {
        Estado::Aberto(visto) if visto.controles.aba.get() == Aba::Croqui => {
            Some(visto.controles.id)
        }
        _ => None,
    })?;
    let sinais = abas::sinais_do_croqui(ctx, id)?;
    sinais.detalhe.with(Option::is_some).then_some((id, sinais))
}

/// O id da aba da frente quando ela está no croqui e sem parede de frente aberta: é quando o "Desfazer" e o
/// "Refazer" do celular agem na folha. Lê a aba da vista (planta, 3D ou croqui) pelo `Estado`, que é reativo.
pub(super) fn croqui_na_frente(ctx: Ctx) -> Option<u64> {
    let id = ctx.estado.with(|estado| match estado {
        Estado::Aberto(visto) if visto.controles.aba.get() == Aba::Croqui => {
            Some(visto.controles.id)
        }
        _ => None,
    })?;
    (abas::sinais_do_croqui(ctx, id).is_some_and(|s| s.detalhe.with(Option::is_none))).then_some(id)
}

/// O "Desfazer" e o "Refazer" da tela nova (celular, e tablet): no croqui de um projeto aberto. Com a
/// parede de frente na tela, eles só pedem à vista (que faz o mesmo que os da barra dela); no croqui sem parede, agem
/// na folha. Ficam desligados quando não há passo para desfazer ou refazer (o "Desfazer" fica ligado com a prévia do "Móvel novo" aberta).
fn botoes_de_passo(ctx: Ctx) -> impl IntoView {
    move || {
        if let Some((id, sinais)) = parede_de_frente_na_frente(ctx) {
            return Some(botoes_da_parede(ctx, id, sinais).into_any());
        }
        let Some(id) = croqui_na_frente(ctx) else {
            return botoes_sem_croqui(ctx);
        };
        if let Some(revisao) = abas::revisao_da_aba(ctx, id) {
            revisao.track();
        }
        let desfazer = abas::nome_do_desfazer(ctx, id);
        let refazer = abas::nome_do_refazer(ctx, id);
        Some(
            view! {
                <button
                    type="button"
                    class="botao-icone"
                    disabled=desfazer.is_none()
                    aria-label=rotulo_do_desfazer(desfazer.as_deref(), false)
                    on:click=move |_| {
                        if let Some(id) = ctx.frente.get_untracked() {
                            if medida_digitada(ctx, id) {
                                abas::avisar_folha(ctx, id, MSG_CONFIRME_PRIMEIRO.to_owned());
                            } else {
                                abas::desfazer(ctx, id);
                            }
                        }
                    }
                >
                    {icone(Icone::Desfazer)}
                </button>
                <button
                    type="button"
                    class="botao-icone"
                    disabled=refazer.is_none()
                    aria-label=rotulo_do_refazer(refazer.as_deref())
                    on:click=move |_| {
                        if let Some(id) = ctx.frente.get_untracked() {
                            if medida_digitada(ctx, id) {
                                abas::avisar_folha(ctx, id, MSG_CONFIRME_PRIMEIRO.to_owned());
                            } else {
                                abas::refazer(ctx, id);
                            }
                        }
                    }
                >
                    {icone(Icone::Refazer)}
                </button>
            }
            .into_any(),
        )
    }
}

/// No tablet, com a Planta ou o 3D na frente, o "Desfazer" e o "Refazer" ficam na barra, desligados e com
/// "Só no croqui", para os ícones não sumirem ao trocar de aba. No celular não aparecem, e sem projeto na frente
/// também não.
fn botoes_sem_croqui(ctx: Ctx) -> Option<AnyView> {
    if ctx.celular.get() || projeto_na_frente(ctx).is_none() {
        return None;
    }
    Some(
        view! {
            <button
                type="button"
                class="botao-icone"
                disabled=true
                aria-label="Desfazer"
                title="Só no croqui"
            >
                {icone(Icone::Desfazer)}
            </button>
            <button
                type="button"
                class="botao-icone"
                disabled=true
                aria-label="Refazer"
                title="Só no croqui"
            >
                {icone(Icone::Refazer)}
            </button>
        }
        .into_any(),
    )
}

/// "Desfazer" e "Refazer" com a parede de frente na tela: só pedem à vista. O "Desfazer" fica ligado com a prévia
/// aberta, mesmo sem passo (ele só a fecha).
fn botoes_da_parede(ctx: Ctx, id: u64, sinais: CroquiSinais) -> AnyView {
    if let Some(revisao) = abas::revisao_da_aba(ctx, id) {
        revisao.track();
    }
    let desfazer = abas::nome_do_desfazer(ctx, id);
    let refazer = abas::nome_do_refazer(ctx, id);
    let previa = sinais.previa_na_vista.get();
    view! {
        <button
            type="button"
            class="botao-icone"
            disabled=desfazer.is_none() && !previa
            aria-label=rotulo_do_desfazer(desfazer.as_deref(), previa)
            on:click=move |_| sinais.pedido_da_vista.set(Some(PedidoDaVista::Desfazer))
        >
            {icone(Icone::Desfazer)}
        </button>
        <button
            type="button"
            class="botao-icone"
            disabled=refazer.is_none()
            aria-label=rotulo_do_refazer(refazer.as_deref())
            on:click=move |_| sinais.pedido_da_vista.set(Some(PedidoDaVista::Refazer))
        >
            {icone(Icone::Refazer)}
        </button>
    }
    .into_any()
}

/// `true` se a medida da aba `id` tem um campo mexido no painel da folha (`CroquiSinais::medida_digitada`).
fn medida_digitada(ctx: Ctx, id: u64) -> bool {
    abas::sinais_do_croqui(ctx, id).is_some_and(|sinais| sinais.medida_digitada.get_untracked())
}

/// O "Salvar" do celular: só com um projeto aberto, que não seja de só leitura. Com a parede de frente na tela, ele
/// pede à vista (que recusa com medida digitada, dentro do painel); senão, salva como no croqui (`abas::salvar_id`,
/// com a recusa da folha). O texto é sempre "Salvar"; com alteração pendente, a classe é `botao` (e sem, `botao
/// secundario`). Continua tocável nos dois casos.
fn botao_salvar_do_celular(ctx: Ctx) -> impl IntoView {
    move || {
        let id = projeto_na_frente(ctx)?;
        if abas::somente_leitura(ctx, id) {
            return None;
        }
        if let Some(revisao) = abas::revisao_da_aba(ctx, id) {
            revisao.track();
        }
        let pendentes = abas::alteracoes_pendentes(ctx, id);
        Some(
            view! {
                <button
                    type="button"
                    class=if pendentes { "botao botao-salvar" } else { "botao secundario botao-salvar" }
                    aria-label=if pendentes { "Salvar alterações" } else { "Salvar" }
                    on:click=move |_| {
                        if let Some((_, sinais)) = parede_de_frente_na_frente(ctx) {
                            sinais.pedido_da_vista.set(Some(PedidoDaVista::Salvar));
                        } else if let Some(id) = ctx.frente.get_untracked() {
                            if medida_digitada(ctx, id) {
                                abas::avisar_folha(ctx, id, MSG_ANTES_DE_SALVAR.to_owned());
                            } else {
                                let _ = abas::salvar_id(ctx, id);
                            }
                        }
                    }
                >
                    "Salvar"
                </button>
            }
            .into_any(),
        )
    }
}
