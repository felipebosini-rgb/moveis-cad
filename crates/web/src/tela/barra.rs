//! A barra do croqui (T1, PR 5a; etapa 2a; etapa 4a; etapa 5a): o seletor de nível, as ferramentas, "Desenhar com o
//! dedo" e o "Ajustar". A folha (`folha.rs`) entrega as peças; cada ação vira a regra de `abas.rs`, e o "Ajustar"
//! chama `folha::ajustar`. No celular a barra de baixo é de `celular.rs`; no tablet e no computador, a barra do lado e
//! a do pé são de `tablet.rs`. Os rótulos do desfazer e do refazer ficam aqui: o cabeçalho (`cabecalho.rs`) os usa.

use std::rc::Rc;

use leptos::prelude::*;
use leptos::reactive::owner::LocalStorage;
use modelo::{Id, Nivel};

use super::Ctx;
use super::abas::{self, CroquiSinais};
use super::celular;
use super::folha;
use super::painel::{Painel, Quando};
use super::tablet;
use crate::croqui_tela::{self as ct, Ferramenta, OpcaoDeNivel, Tela};

/// A frase do "Apagar" fora da parede (a faixa de opções do celular e o toque na folha).
pub(super) const FRASE_DO_APAGAR: &str = "Toque na parede ou na abertura que quer apagar.";

/// A frase do "Selecionar" (a faixa de opções, no celular e no tablet). Com ele, o dedo não desenha.
pub(super) const FRASE_DO_SELECIONAR: &str = "Toque numa parede, porta, janela ou medida.";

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

/// A barra do croqui: no celular, a barra de baixo (`celular::barra_do_celular`); no tablet e no computador, a barra
/// do lado e a do pé (`tablet::barra_do_tablet`). Reage a `ctx.celular`, então girar o aparelho troca uma pela outra
/// sem perder o que está na folha.
pub(super) fn barra_do_croqui(pecas: PecasDaBarra) -> impl IntoView {
    move || {
        if pecas.ctx.celular.get() {
            celular::barra_do_celular(pecas).into_any()
        } else {
            tablet::barra_do_tablet(pecas).into_any()
        }
    }
}

/// O seletor de nível, só com mais de um nível (ou com "Sem nível"). Ele flutua no canto de baixo à direita do
/// desenho (CSS `.nivel-no-desenho`), no celular e no tablet.
pub(super) fn nivel_da_barra(pecas: PecasDaBarra) -> impl IntoView {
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
            view! { <div class="nivel-no-desenho">{seletor}</div> }.into_any()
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
