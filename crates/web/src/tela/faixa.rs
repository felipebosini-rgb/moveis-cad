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
                    on:click=move |_| abas::ir_para_lista(ctx)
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
                on:click=move |_| abas::trocar_para(ctx, id)
            >
                {nome}
                {pendente.then_some(" •")}
            </button>
            <button
                type="button"
                class="projeto-aberto-fechar"
                aria-label=fechar
                on:click=move |_| abas::pedir_fechar(ctx, id)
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
                        <button class="botao" disabled=esperando on:click=move |_| abas::salvar_e_fechar(ctx, id)>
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
