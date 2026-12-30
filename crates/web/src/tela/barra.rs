//! A barra do croqui (T1, PR 5a; etapa 2a): nível, ferramentas, desfazer, refazer, ajustar, "Desenhar com o dedo",
//! parede nova, ajuda e salvar. A folha (`folha.rs`) entrega as peças; cada ação vira a regra de `abas.rs`, e o
//! "Ajustar" chama `folha::ajustar`. No celular a barra de baixo é de `celular.rs` (etapa 2c).

use std::rc::Rc;

use leptos::prelude::*;
use leptos::reactive::owner::LocalStorage;
use modelo::{Id, Nivel};

use super::Ctx;
use super::abas::{self, CroquiSinais};
use super::celular;
use super::folha;
use super::painel::{
    Acao as AcaoDoPainel, Painel, Quando, barra_de_ferramentas, botoes_da_parede_nova,
};
use crate::croqui_tela::{self as ct, Ferramenta, OpcaoDeNivel, Tela};

/// A frase do "Apagar" fora da parede (a faixa de opções do celular e o toque na folha).
pub(super) const FRASE_DO_APAGAR: &str = "Toque na parede ou na abertura que quer apagar.";

/// O que a barra do croqui precisa da folha. Tudo é `Copy`: a barra do celular e a de sempre leem as mesmas peças.
#[derive(Clone, Copy)]
pub(super) struct PecasDaBarra {
    pub(super) ctx: Ctx,
    pub(super) id: u64,
    pub(super) s: CroquiSinais,
    pub(super) rev: RwSignal<u64>,
    pub(super) tela: RwSignal<Tela>,
    pub(super) ferramenta: RwSignal<Ferramenta>,
    pub(super) painel: RwSignal<Option<Painel>>,
    pub(super) provisorio: Id<Nivel>,
    pub(super) quando: StoredValue<Quando, LocalStorage>,
}

/// A barra do croqui: no celular, a barra de baixo (`celular::barra_do_celular`); no resto, a de sempre. Reage a
/// `ctx.celular`, então girar o aparelho troca uma pela outra sem perder o que está na folha.
pub(super) fn barra_do_croqui(pecas: PecasDaBarra) -> impl IntoView {
    move || {
        if pecas.ctx.celular.get() {
            celular::barra_do_celular(pecas).into_any()
        } else {
            barra_de_hoje(pecas).into_any()
        }
    }
}

/// A barra de sempre (tablet e computador), como estava antes do celular.
fn barra_de_hoje(pecas: PecasDaBarra) -> impl IntoView {
    let PecasDaBarra {
        ctx,
        id,
        s,
        rev,
        tela,
        ferramenta,
        painel,
        provisorio,
        quando,
    } = pecas;
    view! {
        <div class="croqui-barra">
            {nivel_da_barra(pecas, false)}
            {barra_de_ferramentas(
                ferramenta,
                escolher_ferramenta(painel, ferramenta),
                false,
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
                on:click=move |_| folha::ajustar(ctx, id, s, tela.get_untracked(), provisorio)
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
                id,
                rev,
                StoredValue::new_local(Rc::new(move || {
                    let _ = abas::salvar_id(ctx, id);
                }) as Rc<dyn Fn()>),
            )}
        </div>
    }
}

/// O seletor de nível, só com mais de um nível (ou com "Sem nível"). `no_desenho`: no celular ele flutua no canto de
/// baixo à direita do desenho (CSS `.nivel-no-desenho`); na barra de sempre não tem o embrulho.
pub(super) fn nivel_da_barra(pecas: PecasDaBarra, no_desenho: bool) -> impl IntoView {
    let PecasDaBarra {
        ctx,
        id,
        s,
        rev,
        tela,
        painel,
        provisorio,
        ..
    } = pecas;
    move || {
        let _ = rev.get();
        let atual = s.nivel.get();
        let opcoes = abas::ler(ctx, id, |p, _| ct::opcoes_de_nivel(p)).unwrap_or_default();
        (opcoes.len() > 1).then(|| {
            let seletor = seletor_de_nivel(ctx, id, s, tela, opcoes, atual, painel, provisorio);
            if no_desenho {
                view! { <div class="nivel-no-desenho">{seletor}</div> }.into_any()
            } else {
                seletor
            }
        })
    }
}

/// Escolher uma ferramenta fecha o painel (ele mostrava a ferramenta de antes) e troca a ferramenta.
pub(super) fn escolher_ferramenta(
    painel: RwSignal<Option<Painel>>,
    ferramenta: RwSignal<Ferramenta>,
) -> Rc<dyn Fn(Ferramenta)> {
    Rc::new(move |f: Ferramenta| {
        painel.set(None);
        ferramenta.set(f);
    })
}

/// O rótulo do "Desfazer": "Desfazer {nome}", "Desfazer" sem passo, e "Desfazer móvel novo" com a prévia
/// aberta. Usado pela barra do croqui e pelo cabeçalho do celular.
pub(super) fn rotulo_do_desfazer(nome: Option<&str>, com_previa: bool) -> String {
    if com_previa {
        return "Desfazer móvel novo".to_owned();
    }
    nome.map(|nome| format!("Desfazer {nome}"))
        .unwrap_or_else(|| "Desfazer".to_owned())
}

/// O rótulo do "Refazer": "Refazer {nome}", ou "Refazer" sem passo.
pub(super) fn rotulo_do_refazer(nome: Option<&str>) -> String {
    nome.map(|nome| format!("Refazer {nome}"))
        .unwrap_or_else(|| "Refazer".to_owned())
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
        let rotulo = rotulo_do_desfazer(desfazer.as_deref(), com_previa);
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
        let rotulo = rotulo_do_refazer(refazer.as_deref());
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
                    folha::ajustar(ctx, id, s, tela.get_untracked(), provisorio);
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

#[cfg(test)]
mod testes_rotulos {
    use super::{rotulo_do_desfazer, rotulo_do_refazer};

    #[test]
    fn desfazer_e_refazer_dizem_o_passo_ou_so_o_verbo() {
        assert_eq!(rotulo_do_desfazer(Some("parede"), false), "Desfazer parede");
        assert_eq!(rotulo_do_desfazer(None, false), "Desfazer");
        assert_eq!(rotulo_do_desfazer(None, true), "Desfazer móvel novo");
        assert_eq!(
            rotulo_do_desfazer(Some("parede"), true),
            "Desfazer móvel novo"
        );
        assert_eq!(rotulo_do_refazer(Some("porta")), "Refazer porta");
        assert_eq!(rotulo_do_refazer(None), "Refazer");
    }
}
