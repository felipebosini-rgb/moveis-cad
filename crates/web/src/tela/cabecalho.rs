//! O cabeçalho da tela. Fora do celular, ou sem projeto na frente, é a barra de sempre (o título, a faixa
//! dos projetos abertos e o "Abrir…"). No celular, com um projeto na frente, é uma linha de 52 px: voltar,
//! o nome do projeto (que abre a lista dos abertos), desfazer, refazer e Salvar. A lista é a faixa em
//! coluna, com o "Abrir…" embaixo. O CSS do celular vale só com as classes `celular` e `com-projeto` no
//! `<body>` (ver `celular.rs`).

use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::abas::{self, Faixa};
use super::barra::{rotulo_do_desfazer, rotulo_do_refazer};
use super::faixa;
use super::icones::{Icone, icone};
use super::parede::{MSG_ANTES_DE_SALVAR, MSG_CONFIRME_PRIMEIRO};
use super::{Aba, Ctx, Estado};

/// O cabeçalho da tela: o do celular quando há um projeto na frente e a janela é de celular; o de
/// sempre no resto. A lista do celular (`lista_aberta`) é desta função, para sobreviver às trocas.
pub(super) fn cabecalho(ctx: Ctx) -> impl IntoView {
    let lista_aberta = RwSignal::new(false);
    // A lista fecha quando a aba da frente muda (outro projeto, ou a volta à lista).
    Effect::new(move |_| {
        ctx.frente.track();
        lista_aberta.set(false);
    });
    let no_celular = Memo::new(move |_| ctx.celular.get() && ctx.frente.with(Option::is_some));
    move || {
        if no_celular.get() {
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

/// O cabeçalho do celular (uma linha) e, se a lista está aberta, a lista dos projetos abertos com o "Abrir…".
fn cabecalho_do_celular(ctx: Ctx, lista_aberta: RwSignal<bool>) -> impl IntoView {
    view! {
        <header class="barra barra-celular">
            <h1 class="sr-only">"Axiordos Arq"</h1>
            <button
                type="button"
                class="botao-icone projetos-lista"
                aria-label="Projetos"
                on:click=move |_| abas::ir_para_lista(ctx)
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
/// `change` sobe até aqui) e ao tocar num projeto (o clique num `.projeto-aberto`). O "Abrir…" em si não
/// fecha a lista.
fn lista_de_abertos_do_celular(ctx: Ctx, lista_aberta: RwSignal<bool>) -> impl IntoView {
    move || {
        lista_aberta.get().then(|| {
            view! {
                <section
                    class="lista-de-abertos"
                    on:change=move |_| lista_aberta.set(false)
                    on:click=move |ev: web_sys::MouseEvent| {
                        if clicou_num_projeto(&ev) {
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
fn projeto_na_frente(ctx: Ctx) -> Option<u64> {
    ctx.estado.with(|estado| match estado {
        Estado::Aberto(visto) => Some(visto.controles.id),
        _ => None,
    })
}

/// `true` se a parede de frente (a vista de uma parede) está aberta na aba `id`. Ela tem o seu próprio
/// desfazer e salvar, então o cabeçalho os esconde.
fn parede_de_frente_aberta(ctx: Ctx, id: u64) -> bool {
    abas::sinais_do_croqui(ctx, id).is_some_and(|sinais| sinais.detalhe.with(Option::is_some))
}

/// O id da aba da frente quando ela está no croqui e sem parede de frente aberta: é quando o "Desfazer" e o
/// "Refazer" do celular aparecem. Lê a aba da vista (planta, 3D ou croqui) pelo `Estado`, que é reativo.
fn croqui_na_frente(ctx: Ctx) -> Option<u64> {
    let id = ctx.estado.with(|estado| match estado {
        Estado::Aberto(visto) if visto.controles.aba.get() == Aba::Croqui => {
            Some(visto.controles.id)
        }
        _ => None,
    })?;
    (!parede_de_frente_aberta(ctx, id)).then_some(id)
}

/// O "Desfazer" e o "Refazer" do celular: só no croqui de um projeto aberto, sem parede de frente. Ficam
/// desligados quando não há passo para desfazer ou refazer.
fn botoes_de_passo(ctx: Ctx) -> impl IntoView {
    move || {
        let id = croqui_na_frente(ctx)?;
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

/// `true` se a medida da aba `id` tem um campo mexido no painel da folha (`CroquiSinais::medida_digitada`).
fn medida_digitada(ctx: Ctx, id: u64) -> bool {
    abas::sinais_do_croqui(ctx, id).is_some_and(|sinais| sinais.medida_digitada.get_untracked())
}

/// O "Salvar" do celular: só com um projeto aberto, que não seja de só leitura e sem parede de frente. O
/// texto é sempre "Salvar"; com alteração pendente, a classe é `botao` (e sem, `botao secundario`). Continua
/// tocável nos dois casos.
fn botao_salvar_do_celular(ctx: Ctx) -> impl IntoView {
    move || {
        let id = projeto_na_frente(ctx)?;
        if abas::somente_leitura(ctx, id) || parede_de_frente_aberta(ctx, id) {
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
                        if let Some(id) = ctx.frente.get_untracked() {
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
