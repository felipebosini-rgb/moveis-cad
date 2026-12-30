//! A faixa dos projetos abertos (T1, PR 1): o botão "Projetos" (a lista) e um item por projeto aberto,
//! na ordem de abertura, com o "•" das alterações não salvas e o "×" de fechar. Também a pergunta de
//! fechar uma aba com alteração não salva, e os botões de exportar do aviso forte. A regra fica em
//! `abas.rs`; aqui só se desenha.

use leptos::prelude::*;

use super::abas::{self, Faixa};
use super::{Ctx, Fechamento};

/// A faixa "Projetos abertos". Só aparece com ao menos um projeto aberto. Rola na horizontal se não
/// couber. A aba da frente leva `aria-current="page"`.
pub(super) fn barra_de_abas(ctx: Ctx) -> impl IntoView {
    // Trocou a aba da frente, ou a faixa mudou de largura (o "•" de uma alteração não salva alarga a aba): a
    // faixa rola (só ela, nunca a página) até a aba atual ficar inteira à vista. O desenho da faixa é refeito
    // depois da troca, então a rolagem vai num turno de evento à frente.
    Effect::new(move |_| {
        let _ = ctx.frente.get();
        let _ = ctx.faixa.get();
        leptos::prelude::set_timeout(rolar_ate_a_frente, std::time::Duration::ZERO);
    });
    move || {
        let abas_abertas = ctx.faixa.get();
        if abas_abertas.is_empty() {
            return None;
        }
        let frente = ctx.frente.get();
        Some(view! {
            <nav class="projetos-abertos" aria-label="Projetos abertos">
                <button
                    type="button"
                    class="projetos-lista"
                    aria-current=move || frente.is_none().then_some("page")
                    on:click=move |_| {
                        if !abas::segura_a_saida(ctx) {
                            abas::ir_para_lista(ctx);
                        }
                    }
                >
                    "Projetos"
                </button>
                {abas_abertas
                    .into_iter()
                    .map(|aba| item_da_faixa(ctx, aba, frente))
                    .collect_view()}
            </nav>
        })
    }
}

/// A lista dos projetos abertos do celular: a mesma faixa, em coluna e sem o botão "Projetos" (que é o
/// próprio botão de voltar da barra). Cada item é o de `item_da_faixa`.
pub(super) fn lista_de_abertos(ctx: Ctx) -> impl IntoView {
    move || {
        let abas_abertas = ctx.faixa.get();
        let frente = ctx.frente.get();
        view! {
            <nav class="projetos-abertos" aria-label="Projetos abertos">
                {abas_abertas
                    .into_iter()
                    .map(|aba| item_da_faixa(ctx, aba, frente))
                    .collect_view()}
            </nav>
        }
    }
}

/// Rola a faixa na horizontal o mínimo para a aba atual (`.projeto-aberto.atual`) ficar inteira dentro dela.
/// Sem aba atual (a lista) ou sem faixa na tela, não faz nada.
#[cfg(target_arch = "wasm32")]
fn rolar_ate_a_frente() {
    let Some(documento) = web_sys::window().and_then(|janela| janela.document()) else {
        return;
    };
    let Some(faixa) = documento.query_selector(".projetos-abertos").ok().flatten() else {
        return;
    };
    let Some(aba) = faixa.query_selector(".projeto-aberto.atual").ok().flatten() else {
        return;
    };
    let caixa_da_faixa = faixa.get_bounding_client_rect();
    let caixa_da_aba = aba.get_bounding_client_rect();
    let falta = if caixa_da_aba.left() < caixa_da_faixa.left() {
        caixa_da_aba.left() - caixa_da_faixa.left()
    } else if caixa_da_aba.right() > caixa_da_faixa.right() {
        caixa_da_aba.right() - caixa_da_faixa.right()
    } else {
        0.0
    };
    if falta != 0.0 {
        faixa.set_scroll_left(faixa.scroll_left() + falta.round() as i32);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn rolar_ate_a_frente() {}

/// Um projeto na faixa: o nome (com "•" se há alteração não salva) e o "×".
fn item_da_faixa(ctx: Ctx, aba: Faixa, frente: Option<u64>) -> impl IntoView {
    let id = aba.id;
    let atual = frente == Some(id);
    let rotulo = if aba.pendente {
        format!("{}, alterações não salvas", aba.base)
    } else {
        aba.base.clone()
    };
    let fechar = format!("Fechar {}", aba.base);
    let pendente = aba.pendente;
    let nome = aba.base;
    view! {
        <div class="projeto-aberto" class:atual=atual>
            <button
                type="button"
                class="projeto-aberto-nome"
                aria-label=rotulo
                aria-current=atual.then_some("page")
                on:click=move |_| {
                    // Também com o projeto da frente: tocar nele remontaria a tela e perderia a medida digitada.
                    if !abas::segura_a_saida(ctx) {
                        abas::trocar_para(ctx, id);
                    }
                }
            >
                // O nome encolhe e corta com reticências; o "•" fica inteiro, mesmo com o nome cortado.
                <span class="projeto-aberto-nome-texto">{nome}</span>
                {pendente.then(|| view! { <span class="projeto-aberto-pendente">{" •"}</span> })}
            </button>
            <button
                type="button"
                class="projeto-aberto-fechar"
                aria-label=fechar
                on:click=move |_| {
                    if !(atual && abas::segura_a_saida(ctx)) {
                        abas::pedir_fechar(ctx, id);
                    }
                }
            >
                "×"
            </button>
        </div>
    }
}

/// A pergunta de fechar uma aba com alteração não salva, na própria tela (sem `confirm()`). Com a gravação
/// boa: "Salvar e fechar", "Fechar sem salvar" e "Cancelar". Se a gravação parou ou o diário não está
/// protegido, a alteração só existe na memória: "Exportar agora", "Fechar e perder" e "Cancelar". Enquanto
/// o aparelho confirma o que a aba mandou, a aba mostra "Fechando…" e os botões ficam desligados. Uma aba
/// que não está pronta (a recuperação) só mostra "Fechando…".
pub(super) fn confirmacao_de_fechar(ctx: Ctx) -> impl IntoView {
    move || {
        let Fechamento { id, esperando } = ctx.fechando.get()?;
        let Some((base, protegido)) = abas::situacao_de_fechar(ctx, id) else {
            let base = abas::base_da_aba(ctx, id)?;
            return Some(
                view! {
                    <section class="confirmar-fechar" role="status">
                        <p>{format!("Fechando “{base}”…")}</p>
                    </section>
                }
                .into_any(),
            );
        };
        let sem_gravacao = ctx.situacao.get().erro.is_some();
        Some(if sem_gravacao || !protegido {
            view! {
                <section class="erro-forte confirmar-fechar" role="alert">
                    <p>{if esperando {
                        format!("Fechando “{base}”…")
                    } else {
                        format!("As alterações de “{base}” só estão na memória. Exporte antes de fechar.")
                    }}</p>
                    <div class="acoes">
                        <button class="botao" disabled=esperando on:click=move |_| abas::exportar_id(ctx, id)>
                            "Exportar agora"
                        </button>
                        <button class="botao secundario" disabled=esperando on:click=move |_| abas::fechar_e_perder(ctx, id)>
                            "Fechar e perder"
                        </button>
                        <button class="botao secundario" disabled=esperando on:click=move |_| ctx.fechando.set(None)>
                            "Cancelar"
                        </button>
                    </div>
                </section>
            }
            .into_any()
        } else {
            view! {
                <section class="confirmar-fechar" role="status">
                    <p>{if esperando {
                        format!("Fechando “{base}”…")
                    } else {
                        format!("“{base}” tem alterações não salvas.")
                    }}</p>
                    <div class="acoes">
                        <button
                            class="botao"
                            disabled=esperando
                            on:click=move |_| {
                                // Com medida digitada no projeto da frente, a saída recusa: a pergunta continua e o número fica.
                                let segura = ctx.frente.get_untracked() == Some(id) && abas::segura_a_saida(ctx);
                                if !segura {
                                    abas::salvar_e_fechar(ctx, id);
                                }
                            }
                        >
                            "Salvar e fechar"
                        </button>
                        <button class="botao secundario" disabled=esperando on:click=move |_| abas::fechar_sem_salvar(ctx, id)>
                            "Fechar sem salvar"
                        </button>
                        <button class="botao secundario" disabled=esperando on:click=move |_| ctx.fechando.set(None)>
                            "Cancelar"
                        </button>
                    </div>
                    <p class="dica">"As alterações ficam guardadas para recuperar na próxima abertura."</p>
                </section>
            }
            .into_any()
        })
    }
}

/// Os botões de exportar do aviso forte: um por projeto com alteração só na memória (um toque por
/// arquivo, porque o iPad só abre a folha de compartilhar por toque). Com um só, "Exportar agora".
pub(super) fn botoes_de_exportar(ctx: Ctx) -> impl IntoView {
    move || {
        // Lidos aqui para a lista ser refeita quando as abas mudarem.
        let _ = ctx.faixa.get();
        let _ = ctx.frente.get();
        let _ = ctx.situacao.get();
        let botoes = abas::exportaveis(ctx);
        let um_so = botoes.len() == 1;
        botoes
            .into_iter()
            .map(|(id, base)| {
                let rotulo = if um_so {
                    "Exportar agora".to_owned()
                } else {
                    format!("Exportar “{base}”")
                };
                view! {
                    <button class="botao" on:click=move |_| abas::exportar_id(ctx, id)>
                        {rotulo}
                    </button>
                }
            })
            .collect_view()
    }
}
