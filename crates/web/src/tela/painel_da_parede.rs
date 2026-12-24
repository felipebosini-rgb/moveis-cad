//! O painel que um toque na parede vista de frente abre (P2b): o de uma porta, janela ou vão (as medidas da
//! trena, com "Confirmar"), o do pé-direito do cômodo, e a explicação de uma cota que não se corrige aqui. O que
//! cada painel mostra vem de `medir_parede` (a decisão está lá); aqui só se desenha e se devolve o toque. O
//! miolo, o rodapé e o teclado são os da folha (`painel.rs`).

use std::cell::Cell;
use std::rc::Rc;

use leptos::prelude::*;

use crate::croqui_tela::PosicaoDoPainel;
use crate::medir_parede::{
    CONFIRA_A_LARGURA, Campo, PainelDaAbertura, PainelDaVista, PainelDoPeDireito, SEM_A_GUARNICAO,
    VALE_PARA_O_COMODO,
};

use super::painel::{Acao, Quando, botao, moldura, teclado};

/// O painel da parede inteiro, na posição dele sobre a folha da vista. `ir_para_a_planta` volta à planta (o
/// mesmo que "Voltar para a planta"); `rolagem` guarda onde o miolo estava (ver `moldura`).
pub(super) fn painel_da_parede_view(
    painel: &PainelDaVista,
    quando: Quando,
    ir_para_a_planta: Rc<dyn Fn()>,
    posicao: PosicaoDoPainel,
    rolagem: Rc<Cell<i32>>,
) -> AnyView {
    match painel {
        PainelDaVista::Abertura(abertura) => {
            let titulo = abertura.titulo();
            let conteudo = conteudo_da_abertura(abertura, &quando, &ir_para_a_planta);
            let acoes = acoes_da_abertura(abertura, &quando);
            moldura(
                titulo,
                &format!("{titulo} na parede"),
                posicao,
                rolagem,
                conteudo,
                acoes,
            )
        }
        PainelDaVista::PeDireito(pe_direito) => {
            let conteudo = conteudo_do_pe_direito(pe_direito, &quando);
            let acoes = view! {
                <div class="painel-acoes">
                    {botao(&quando, "Cancelar", Acao::Fechar, "botao secundario")}
                    {botao(&quando, "Confirmar", Acao::Aplicar, "botao")}
                </div>
            }
            .into_any();
            moldura(
                "Pé-direito",
                "Pé-direito do cômodo",
                posicao,
                rolagem,
                conteudo,
                acoes,
            )
        }
        PainelDaVista::Explicacao {
            titulo,
            texto,
            ir_para_a_planta: com_planta,
        } => {
            let conteudo = view! { <p class="painel-frase">{*texto}</p> }.into_any();
            let ir = com_planta.then(|| botao_ir_para_a_planta(&ir_para_a_planta));
            let acoes = view! {
                <div class="painel-acoes">
                    {ir}
                    {botao(&quando, "Fechar", Acao::Fechar, "botao")}
                </div>
            }
            .into_any();
            moldura(titulo, titulo, posicao, rolagem, conteudo, acoes)
        }
    }
}

/// O botão "Ir para a planta" (classe `botao secundario`).
fn botao_ir_para_a_planta(ir: &Rc<dyn Fn()>) -> AnyView {
    let ir = Rc::clone(ir);
    view! {
        <button type="button" class="botao secundario" on:click=move |_| ir()>
            "Ir para a planta"
        </button>
    }
    .into_any()
}

/// O miolo de uma porta, janela ou vão: erro, aviso, o caso de canto direito bloqueado, as linhas de campo, a
/// frase de por onde medir (parede solta ou espaço sem cômodo), o teclado e a nota de que a medida é do vão.
fn conteudo_da_abertura(
    abertura: &PainelDaAbertura,
    quando: &Quando,
    ir_para_a_planta: &Rc<dyn Fn()>,
) -> AnyView {
    let erro = abertura
        .erro
        .clone()
        .map(|texto| view! { <p class="painel-erro" role="alert">{texto}</p> });
    let aviso = abertura
        .aviso
        .clone()
        .map(|texto| view! { <p class="painel-aviso" role="status">{texto}</p> });
    let bloqueado = abertura.bloqueado();
    let bloqueio = bloqueado.then(|| {
        view! {
            <p class="painel-aviso">{CONFIRA_A_LARGURA}</p>
            {botao_ir_para_a_planta(ir_para_a_planta)}
        }
    });
    // A grade tem 6 colunas. Cada linha leva a sua classe de largura (não é `nth-child`): os dois cantos ocupam 3
    // cada; sem linha do canto direito (parede solta ou espaço sem cômodo), o esquerdo ocupa 6; as demais, 3 cada se
    // são duas, 2 cada se são três.
    let sem_direito = !abertura
        .linhas
        .iter()
        .any(|l| l.campo == Campo::CantoDireito);
    let outros = abertura
        .linhas
        .iter()
        .filter(|l| !matches!(l.campo, Campo::CantoEsquerdo | Campo::CantoDireito))
        .count();
    let linhas: Vec<AnyView> = abertura
        .linhas
        .iter()
        .enumerate()
        .map(|(i, linha)| {
            let (texto, _) = linha.valor.aparencia();
            let texto = texto.to_owned();
            let colunas = match linha.campo {
                Campo::CantoEsquerdo if sem_direito => "campo-col-6",
                Campo::CantoEsquerdo | Campo::CantoDireito => "campo-col-3",
                _ if outros >= 3 => "campo-col-2",
                _ => "campo-col-3",
            };
            let classe = if i == abertura.ativo {
                format!("campo-medida ativo {colunas}")
            } else {
                format!("campo-medida {colunas}")
            };
            let cinza = if abertura.cinza(i) {
                "painel-cinza"
            } else {
                ""
            };
            let nome = PainelDaAbertura::nome(linha.campo);
            let quando = Rc::clone(quando);
            view! {
                <button type="button" class=classe aria-pressed=if i == abertura.ativo { "true" } else { "false" }
                    on:click=move |_| quando(Acao::Campo(i))>
                    <span>{format!("{nome} (mm)")}</span>
                    <strong class=cinza>{texto}</strong>
                </button>
            }
            .into_any()
        })
        .collect();
    let partir = abertura
        .partir_da_esquerda
        .map(|frase| view! { <p class="painel-rotulo">{frase}</p> });
    // Com o canto direito bloqueado, o teclado não aparece (os dígitos não fazem nada ali), e a frase da medida
    // do vão também sai. Com erro ou aviso, a frase sai (a faixa do painel já fala).
    let teclado_da_vista = (!bloqueado).then(|| {
        view! { <div class="teclado-compacto">{teclado(quando)}</div> }
    });
    let guarnicao = (!bloqueado && abertura.erro.is_none() && abertura.aviso.is_none())
        .then(|| view! { <p class="painel-rotulo">{SEM_A_GUARNICAO}</p> });
    view! {
        {erro}
        {aviso}
        {bloqueio}
        <div class="campos-medida campos-da-parede">{linhas}</div>
        {partir}
        {teclado_da_vista}
        {guarnicao}
    }
    .into_any()
}

/// O rodapé de uma porta, janela ou vão: "Cancelar" (ou "Fechar", depois de aplicar uma vez) e "Confirmar".
fn acoes_da_abertura(abertura: &PainelDaAbertura, quando: &Quando) -> AnyView {
    let saida = if abertura.aplicada {
        "Fechar"
    } else {
        "Cancelar"
    };
    view! {
        <div class="painel-acoes">
            {botao(quando, saida, Acao::Fechar, "botao secundario")}
            {botao(quando, "Confirmar", Acao::Aplicar, "botao")}
        </div>
    }
    .into_any()
}

/// O miolo do pé-direito: o erro, o valor (cinza se é o estimado ou se está vazio), a frase de que vale para o
/// cômodo todo, e o teclado.
fn conteudo_do_pe_direito(pe_direito: &PainelDoPeDireito, quando: &Quando) -> AnyView {
    let erro = pe_direito
        .erro
        .clone()
        .map(|texto| view! { <p class="painel-erro" role="alert">{texto}</p> });
    let texto = pe_direito.valor.texto();
    let vazio = texto.is_empty();
    let mostrado = if vazio {
        "–".to_owned()
    } else {
        texto.to_owned()
    };
    let classe = if vazio || (!pe_direito.digitado && pe_direito.estimado) {
        "numero-do-painel painel-cinza"
    } else {
        "numero-do-painel"
    };
    view! {
        {erro}
        <p class="painel-novo">"Pé-direito: "<span class=classe>{mostrado}</span>" mm"</p>
        <p class="painel-rotulo">{VALE_PARA_O_COMODO}</p>
        <div class="teclado-compacto">{teclado(quando)}</div>
    }
    .into_any()
}
