//! A barra de cima da parede de frente (etapa 3a): "Voltar para a planta", o título, "Marcar ponto", "Móvel", "Ver do
//! outro lado" (quando existe), "Desfazer", "Refazer", "Ajustar" e "Salvar". A vista (`parede.rs`) entrega os comandos
//! (cada um é a regra do botão dela) e os dados (sinais). No celular, o cabeçalho (`cabecalho.rs`) pede as mesmas
//! ações por `PedidoDaVista`, e `ligar_efeitos` as consome.

use std::rc::Rc;

use leptos::prelude::*;
use leptos::reactive::owner::LocalStorage;
use modelo::TipoDePonto;

use super::Ctx;
use super::abas::{self, CroquiSinais, PedidoDaVista};
use super::barra;
use super::celular;
use super::icones::{Icone, icone};
use crate::medir_parede::PainelDaVista;
use crate::movel_na_parede as movel;

/// Se há medida digitada no painel da vista: a mesma regra de `Vista::tem_medida_digitada`, mas rastreada (o sinal
/// segue o painel). O recém-aberto não conta (`PainelDaVista::tem_digitado`).
pub(super) fn digitada_no_painel(painel: RwSignal<Option<(u64, PainelDaVista)>>) -> Signal<bool> {
    Signal::derive(move || {
        painel.with(|p| p.as_ref().is_some_and(|(_, aberto)| aberto.tem_digitado()))
    })
}

/// Um comando da vista: a regra de um botão dela, guardada como `StoredValue` para caber em `Copy`.
pub(super) type Comando = StoredValue<Rc<dyn Fn()>, LocalStorage>;

/// O que a barra da parede precisa. Tudo é `Copy`: a barra e os efeitos leem as mesmas peças.
#[derive(Clone, Copy)]
pub(super) struct PecasDaVista {
    pub(super) ctx: Ctx,
    pub(super) id: u64,
    pub(super) rev: RwSignal<u64>,
    /// Os sinais da aba (o dedo, para o "Dedo desligado. Ligar" da faixa de opções).
    pub(super) s: CroquiSinais,
    pub(super) titulo: Signal<String>,
    pub(super) tem_outro_lado: Signal<bool>,
    pub(super) armado: Signal<Option<TipoDePonto>>,
    pub(super) desenhando: Signal<bool>,
    pub(super) previa: Signal<bool>,
    pub(super) voltar: Comando,
    pub(super) outro_lado: Comando,
    pub(super) marcar: Comando,
    pub(super) desenho_movel: Comando,
    pub(super) desfazer: Comando,
    /// Tira a faixa antes do "Refazer" (o da barra, com a captura de clique).
    pub(super) limpar_faixa: Comando,
    pub(super) ajustar: Comando,
    pub(super) salvar: Comando,
    /// O "Mais" do celular (a coluna da barra de baixo): abre e fecha o painel dele (ver `parede.rs`).
    pub(super) mais: Comando,
    pub(super) mais_aberto: Signal<bool>,
    /// Há uma medida digitada no painel da vista (a mesma regra de `Vista::tem_medida_digitada`, mas rastreada). Quem
    /// a grava em `CroquiSinais::medida_digitada` é `ligar_efeitos`.
    pub(super) digitada: Signal<bool>,
    /// A recusa de uma saída do croqui (o pedido `PedidoDaVista::Recusar`): a frase "Confirme ou cancele a medida
    /// primeiro." vai para dentro do painel, com a mesma regra de `Vista::recusar`.
    pub(super) recusar: Comando,
}

/// A barra da parede de frente: no celular, a de baixo (`barra_da_vista_do_celular`); no resto, a de cima de sempre
/// (`barra_de_hoje`). Reage a `ctx.celular`, como a barra do croqui (`barra::barra_do_croqui`).
pub(super) fn barra_da_vista(pecas: PecasDaVista) -> impl IntoView {
    move || {
        if pecas.ctx.celular.get() {
            barra_da_vista_do_celular(pecas).into_any()
        } else {
            barra_de_hoje(pecas).into_any()
        }
    }
}

/// A barra de cima da parede de frente, como ela é no tablet e no computador (o mesmo HTML de sempre).
fn barra_de_hoje(pecas: PecasDaVista) -> impl IntoView {
    let PecasDaVista {
        ctx,
        id,
        rev,
        titulo,
        tem_outro_lado,
        armado,
        desenhando,
        previa,
        voltar,
        outro_lado,
        marcar,
        desenho_movel,
        desfazer,
        limpar_faixa,
        ajustar,
        salvar,
        ..
    } = pecas;
    view! {
        <div class="croqui-barra">
            <button
                class="botao"
                on:click=move |_| voltar.with_value(|acao| acao())
            >
                "Voltar para a planta"
            </button>
            <p class="titulo-da-vista" title=move || titulo.get()>
                <span>{move || titulo.get()}</span>
            </p>
            {move || {
                tem_outro_lado
                    .get()
                    .then(|| {
                        view! {
                            <button
                                class="botao secundario"
                                on:click=move |_| outro_lado.with_value(|acao| acao())
                            >
                                "Ver do outro lado"
                            </button>
                        }
                    })
            }}
            {move || {
                match armado.get() {
                    None => view! {
                        <button
                            type="button"
                            class="botao secundario"
                            on:click=move |_| marcar.with_value(|acao| acao())
                        >
                            "Marcar ponto"
                        </button>
                    }
                    .into_any(),
                    Some(tipo) => view! {
                        <button
                            type="button"
                            class="botao"
                            aria-pressed="true"
                            aria-label=format!("Parar de marcar: {}", tipo.nome())
                            on:click=move |_| marcar.with_value(|acao| acao())
                        >
                            {format!("{} ×", tipo.nome())}
                        </button>
                    }
                    .into_any(),
                }
            }}
            {move || {
                if desenhando.get() {
                    view! {
                        <button
                            type="button"
                            class="botao botao-movel"
                            aria-pressed="true"
                            aria-label=movel::PARAR
                            on:click=move |_| desenho_movel.with_value(|acao| acao())
                        >
                            {format!("{} ×", movel::MOVEL)}
                        </button>
                    }
                    .into_any()
                } else {
                    view! {
                        <button
                            type="button"
                            class="botao secundario botao-movel"
                            aria-pressed="false"
                            aria-label=movel::DESENHAR
                            on:click=move |_| desenho_movel.with_value(|acao| acao())
                        >
                            {movel::MOVEL}
                        </button>
                    }
                    .into_any()
                }
            }}
            {barra::botao_desfazer(ctx, id, rev, previa, desfazer)}
            // O "Refazer" é o da barra (`barra::botao_refazer`), sem gancho: a captura limpa a faixa antes.
            <span style="display: contents" on:click:capture=move |_| limpar_faixa.with_value(|acao| acao())>
                {barra::botao_refazer(ctx, id, rev)}
            </span>
            <button class="botao secundario" on:click=move |_| ajustar.with_value(|acao| acao())>
                "Ajustar"
            </button>
            {barra::botao_salvar(ctx, id, rev, salvar)}
        </div>
    }
}

/// A barra de baixo da parede de frente no celular: a faixa de opções (o título da vista e, com "Móvel" ligado e o dedo
/// desligado, o "Dedo desligado. Ligar"), e embaixo as colunas: "Marcar ponto", "Móvel", "Outro lado" (só quando existe)
/// e "Mais". As colunas são as da barra do croqui no celular (`celular::barra_do_celular`).
fn barra_da_vista_do_celular(pecas: PecasDaVista) -> impl IntoView {
    let PecasDaVista {
        tem_outro_lado,
        armado,
        desenhando,
        marcar,
        desenho_movel,
        outro_lado,
        mais,
        mais_aberto,
        ..
    } = pecas;
    view! {
        <div class="croqui-barra barra-de-baixo">
            <div class="opcoes-da-ferramenta">{move || opcoes_da_vista(pecas)}</div>
            <div class=move || {
                if tem_outro_lado.get() { "ferramentas-de-baixo" } else { "ferramentas-de-baixo sem-outro-lado" }
            }>
                {move || {
                    match armado.get() {
                        None => view! {
                            <button
                                type="button"
                                class="ferramenta"
                                on:click=move |_| marcar.with_value(|acao| acao())
                            >
                                {icone(Icone::Ponto)}
                                <span>"Marcar ponto"</span>
                            </button>
                        }
                        .into_any(),
                        Some(tipo) => view! {
                            <button
                                type="button"
                                class="ferramenta"
                                aria-pressed="true"
                                aria-label=format!("Parar de marcar: {}", tipo.nome())
                                on:click=move |_| marcar.with_value(|acao| acao())
                            >
                                {icone(Icone::Ponto)}
                                <span>{format!("{} ×", tipo.nome())}</span>
                            </button>
                        }
                        .into_any(),
                    }
                }}
                {move || {
                    if desenhando.get() {
                        view! {
                            <button
                                type="button"
                                class="ferramenta botao-movel"
                                aria-pressed="true"
                                aria-label=movel::PARAR
                                on:click=move |_| desenho_movel.with_value(|acao| acao())
                            >
                                {icone(Icone::Movel)}
                                <span>{format!("{} ×", movel::MOVEL)}</span>
                            </button>
                        }
                        .into_any()
                    } else {
                        view! {
                            <button
                                type="button"
                                class="ferramenta botao-movel"
                                aria-pressed="false"
                                aria-label=movel::DESENHAR
                                on:click=move |_| desenho_movel.with_value(|acao| acao())
                            >
                                {icone(Icone::Movel)}
                                <span>{movel::MOVEL}</span>
                            </button>
                        }
                        .into_any()
                    }
                }}
                {move || {
                    tem_outro_lado
                        .get()
                        .then(|| {
                            view! {
                                <button
                                    type="button"
                                    class="ferramenta"
                                    aria-label="Ver do outro lado"
                                    on:click=move |_| outro_lado.with_value(|acao| acao())
                                >
                                    {icone(Icone::OutroLado)}
                                    <span>"Outro lado"</span>
                                </button>
                            }
                        })
                }}
                <button
                    type="button"
                    class="ferramenta botao-mais"
                    aria-label="Mais"
                    aria-expanded=move || if mais_aberto.get() { "true" } else { "false" }
                    on:click=move |_| mais.with_value(|acao| acao())
                >
                    {icone(Icone::Mais)}
                    <span>"Mais"</span>
                </button>
            </div>
        </div>
    }
}

/// A faixa de opções da barra de baixo: o título da vista, e o "Dedo desligado. Ligar" com "Móvel" ligado e o dedo
/// desligado (o mesmo botão do celular da planta, `celular::botao_ligar_o_dedo`).
fn opcoes_da_vista(pecas: PecasDaVista) -> AnyView {
    let PecasDaVista {
        titulo,
        s,
        desenhando,
        ..
    } = pecas;
    let ligar = (desenhando.get() && !s.dedo.get()).then(|| celular::botao_ligar_o_dedo(s));
    view! {
        <p class="titulo-da-vista" title=move || titulo.get()>
            <span>{move || titulo.get()}</span>
        </p>
        {ligar}
    }
    .into_any()
}

/// Os efeitos que ligam a barra e o cabeçalho à vista. (1) Consome o pedido do cabeçalho: põe `None` antes de agir, e
/// faz o mesmo que o botão da barra (o "Refazer" tira a faixa antes, como o da barra). (2) Copia a prévia para
/// `previa_na_vista`, só quando ela muda. (3) Copia a medida digitada do painel para `medida_digitada`, só quando ela
/// muda (é o que segura as saídas do croqui; ver `abas::segura_a_saida`). Ao sair da vista, zera os sinais (com
/// `try_set`).
pub(super) fn ligar_efeitos(pecas: PecasDaVista, s: CroquiSinais) {
    let PecasDaVista {
        ctx,
        id,
        previa,
        voltar,
        desfazer,
        limpar_faixa,
        salvar,
        digitada,
        recusar,
        ..
    } = pecas;
    Effect::new(move |_| {
        let Some(pedido) = s.pedido_da_vista.get() else {
            return;
        };
        s.pedido_da_vista.set(None);
        // O que o pedido faz não pode virar dependência deste efeito.
        untrack(move || match pedido {
            PedidoDaVista::Voltar => voltar.with_value(|acao| acao()),
            PedidoDaVista::Desfazer => desfazer.with_value(|acao| acao()),
            PedidoDaVista::Refazer => {
                limpar_faixa.with_value(|acao| acao());
                abas::refazer(ctx, id);
            }
            PedidoDaVista::Salvar => salvar.with_value(|acao| acao()),
            PedidoDaVista::Recusar => recusar.with_value(|acao| acao()),
            // O cabeçalho do tablet só pede o "Mais" no croqui (a parede é da etapa 5).
            PedidoDaVista::Mais => {}
        });
    });
    Effect::new(move |_| {
        let agora = previa.get();
        if s.previa_na_vista.get_untracked() != agora {
            s.previa_na_vista.set(agora);
        }
    });
    Effect::new(move |_| {
        let agora = digitada.get();
        if s.medida_digitada.get_untracked() != agora {
            s.medida_digitada.set(agora);
        }
    });
    on_cleanup(move || {
        s.pedido_da_vista.try_set(None);
        s.previa_na_vista.try_set(false);
        s.medida_digitada.try_set(false);
    });
}
