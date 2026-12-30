//! O painel que um toque na parede vista de frente abre (P2b, e P3 para os pontos): o de uma porta, janela ou vão
//! (as medidas da trena, com "Confirmar"), o do pé-direito do cômodo, a explicação de uma cota que não se corrige
//! aqui, o de um ponto de instalação, a grade de tipos ("Marcar ponto"), o "Móvel novo" do desenho de móvel (M3a-1),
//! o do móvel tocado (M3b-1) e o da divisória ou prateleira tocada (M3b-2). O que cada painel mostra vem de
//! `medir_parede` e de `ponto_da_parede` (a decisão está lá); aqui só se desenha e se devolve o toque. O miolo, o
//! rodapé e o teclado são os da folha (`painel.rs`).

use std::cell::Cell;
use std::rc::Rc;

use croqui::elevacao::LadoDoTrecho;
use croqui_movel::{IdDaPeca, TipoDeMovel};
use leptos::prelude::*;

use crate::croqui_tela::{CampoDeValor, PosicaoDoPainel};
use crate::medir_parede::{
    CONFIRA_A_LARGURA, Campo, PainelDaAbertura, PainelDaVista, PainelDoPeDireito, SEM_A_GUARNICAO,
    VALE_PARA_O_COMODO,
};
use crate::modulos_na_parede::{PerguntaDeModulos, e_a_pergunta};
use crate::movel_na_parede::{CRIAR, PainelDoMovelNovo};
use crate::movel_tocado::{
    CampoDoMovel, MATERIAL_A_DEFINIR, MEDIDAS_NO_WINDOWS, PERGUNTA_DE_APAGAR, PainelDoMovel,
};
use crate::peca_tocada::{NAO_CABE_DIVISORIA, NAO_CABE_PRATELEIRA, PainelDaPeca};
use crate::ponto_da_parede::{ATE_O_CENTRO, CampoDoPonto, GRUPOS_DE_TIPOS, PainelDoPonto};
use crate::tubulacao::{
    FAZ_CURVA, LADOS, NAO_INFORMADO, TIRAR_CURVA, TITULO, VIRA_PARA, caminho_por_extenso,
    lados_da_curva, nome_do_lado, pergunta_de_tirar, verbo_do_trecho,
};
use modelo::CURVAS_MAXIMAS_DO_CANO;

use super::painel::{Acao, Quando, botao, moldura, teclado};

/// O painel da parede inteiro, na posição dele sobre a folha da vista. `ir_para_a_planta` volta à planta (o
/// mesmo que "Voltar para a planta"); `rolagem` guarda onde o miolo estava (ver `moldura`). `recado` é a frase de
/// recusa da vista (decisões 11, 12 e 15): ela ocupa o lugar do aviso do painel, e some com a próxima ação.
pub(super) fn painel_da_parede_view(
    painel: &PainelDaVista,
    quando: Quando,
    ir_para_a_planta: Rc<dyn Fn()>,
    posicao: PosicaoDoPainel,
    rolagem: Rc<Cell<i32>>,
    recado: Option<&str>,
) -> AnyView {
    match painel {
        PainelDaVista::Abertura(abertura) => {
            let titulo = abertura.titulo();
            let conteudo = conteudo_da_abertura(abertura, &quando, &ir_para_a_planta, recado);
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
        PainelDaVista::Peca(peca) => {
            let conteudo = conteudo_da_peca(peca, &quando, recado);
            let acoes = acoes_da_peca(peca, &quando);
            moldura(
                peca.titulo(),
                "Peça do móvel",
                posicao,
                rolagem,
                conteudo,
                acoes,
            )
        }
        PainelDaVista::PeDireito(pe_direito) => {
            let conteudo = conteudo_do_pe_direito(pe_direito, &quando, recado);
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
        PainelDaVista::Ponto(ponto) => {
            let conteudo = conteudo_do_ponto(ponto, &quando, &ir_para_a_planta, recado);
            let acoes = acoes_do_ponto(ponto, &quando);
            moldura(
                ponto.tipo.nome(),
                "Ponto na parede",
                posicao,
                rolagem,
                conteudo,
                acoes,
            )
        }
        PainelDaVista::Movel(movel) => {
            let conteudo = conteudo_do_movel_tocado(movel, &quando, &ir_para_a_planta, recado);
            let acoes = acoes_do_movel_tocado(movel, &quando);
            moldura(
                &movel.nome,
                "Móvel na parede",
                posicao,
                rolagem,
                conteudo,
                acoes,
            )
        }
        PainelDaVista::MovelNovo(movel) => {
            let conteudo = conteudo_do_movel_novo(movel, &quando, recado);
            let acoes = acoes_do_movel_novo(movel, &quando);
            moldura(
                "Móvel novo",
                "Móvel novo",
                posicao,
                rolagem,
                conteudo,
                acoes,
            )
        }
        PainelDaVista::Tipos => {
            let conteudo = conteudo_da_grade(&quando);
            let acoes = view! {
                <div class="painel-acoes">
                    {botao(&quando, "Fechar", Acao::Fechar, "botao")}
                </div>
            }
            .into_any();
            moldura(
                "Marcar ponto",
                "Marcar ponto",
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

/// Um campo do painel (uma linha da grade de medidas): o nome e o texto da tela, em cinza se `cinza`, com o
/// destaque se é o campo que o teclado mexe (`ativo`). `colunas` é a classe de largura na grade de 6 colunas.
fn botao_do_campo(
    quando: &Quando,
    indice: usize,
    nome: &str,
    valor: &CampoDeValor,
    ativo: bool,
    cinza: bool,
    colunas: &str,
) -> AnyView {
    let (texto, _) = valor.aparencia();
    let texto = texto.to_owned();
    let classe = if ativo {
        format!("campo-medida ativo {colunas}")
    } else {
        format!("campo-medida {colunas}")
    };
    let cinza = if cinza { "painel-cinza" } else { "" };
    let quando = Rc::clone(quando);
    view! {
        <button type="button" class=classe aria-pressed=if ativo { "true" } else { "false" }
            on:click=move |_| quando(Acao::Campo(indice))>
            <span>{format!("{nome} (mm)")}</span>
            <strong class=cinza>{texto}</strong>
        </button>
    }
    .into_any()
}

/// O aviso de que o canto direito está bloqueado (largura estimada), com "Ir para a planta". `None` se não está
/// bloqueado.
fn aviso_do_bloqueio(bloqueado: bool, ir_para_a_planta: &Rc<dyn Fn()>) -> Option<AnyView> {
    bloqueado.then(|| {
        view! {
            <p class="painel-aviso">{CONFIRA_A_LARGURA}</p>
            {botao_ir_para_a_planta(ir_para_a_planta)}
        }
        .into_any()
    })
}

/// O aviso do miolo: o recado da vista, se há um (ele ocupa o lugar do aviso do painel), senão o aviso do próprio
/// painel. Vira um parágrafo `painel-aviso`.
fn aviso_do_miolo(recado: Option<&str>, aviso: Option<&String>) -> Option<AnyView> {
    recado
        .map(str::to_owned)
        .or_else(|| aviso.cloned())
        .map(|texto| view! { <p class="painel-aviso" role="status">{texto}</p> }.into_any())
}

/// O miolo de uma porta, janela ou vão: erro, aviso (ou o recado da vista, no lugar dele), o caso de canto direito
/// bloqueado, as linhas de campo, a frase de por onde medir (parede solta ou espaço sem cômodo), o teclado e a nota
/// de que a medida é do vão.
fn conteudo_da_abertura(
    abertura: &PainelDaAbertura,
    quando: &Quando,
    ir_para_a_planta: &Rc<dyn Fn()>,
    recado: Option<&str>,
) -> AnyView {
    let erro = abertura
        .erro
        .clone()
        .map(|texto| view! { <p class="painel-erro" role="alert">{texto}</p> });
    let aviso = aviso_do_miolo(recado, abertura.aviso.as_ref());
    // Com aviso ou recado, a frase de "Meça o vão" sai (a faixa do painel já fala).
    let com_aviso = aviso.is_some();
    let bloqueado = abertura.bloqueado();
    let bloqueio = aviso_do_bloqueio(bloqueado, ir_para_a_planta);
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
            let colunas = match linha.campo {
                Campo::CantoEsquerdo if sem_direito => "campo-col-6",
                Campo::CantoEsquerdo | Campo::CantoDireito => "campo-col-3",
                _ if outros >= 3 => "campo-col-2",
                _ => "campo-col-3",
            };
            botao_do_campo(
                quando,
                i,
                PainelDaAbertura::nome(linha.campo),
                &linha.valor,
                i == abertura.ativo,
                abertura.cinza(i),
                colunas,
            )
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
    let guarnicao = (!bloqueado && abertura.erro.is_none() && !com_aviso)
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

/// O miolo do pé-direito: o erro, o recado da vista (se há um), o valor (cinza se é o estimado ou se está vazio), a
/// frase de que vale para o cômodo todo, e o teclado.
fn conteudo_do_pe_direito(
    pe_direito: &PainelDoPeDireito,
    quando: &Quando,
    recado: Option<&str>,
) -> AnyView {
    let erro = pe_direito
        .erro
        .clone()
        .map(|texto| view! { <p class="painel-erro" role="alert">{texto}</p> });
    let aviso = aviso_do_miolo(recado, None);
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
        {aviso}
        <p class="painel-novo">"Pé-direito: "<span class=classe>{mostrado}</span>" mm"</p>
        <p class="painel-rotulo">{VALE_PARA_O_COMODO}</p>
        <div class="teclado-compacto">{teclado(quando)}</div>
    }
    .into_any()
}

/// O miolo de um ponto de instalação: o erro, o aviso (ou o recado da vista, no lugar dele), o canto direito
/// bloqueado, os campos (distâncias e altura), a frase de por onde medir, e no fim a frase de até onde a altura é
/// medida (só sem erro, aviso, recado ou bloqueio). Com um campo em edição, o teclado; sem campo, a dica de tocar
/// numa medida; bloqueado, nada.
fn conteudo_do_ponto(
    ponto: &PainelDoPonto,
    quando: &Quando,
    ir_para_a_planta: &Rc<dyn Fn()>,
    recado: Option<&str>,
) -> AnyView {
    let erro = ponto
        .erro
        .clone()
        .map(|texto| view! { <p class="painel-erro" role="alert">{texto}</p> });
    let aviso = aviso_do_miolo(recado, ponto.aviso.as_ref());
    let com_aviso = aviso.is_some();
    // Com a pergunta "Tirar o caminho…" na tela, o miolo mostra só o erro, o recado e a pergunta.
    if let Some(lado) = ponto.tirando {
        let curvas = ponto.caminho(lado).map_or(0, |c| c.len().saturating_sub(1));
        return view! {
            {erro}
            {aviso}
            <p class="painel-frase"><strong>{pergunta_de_tirar(curvas)}</strong></p>
        }
        .into_any();
    }
    let bloqueado = ponto.bloqueado();
    let bloqueio = aviso_do_bloqueio(bloqueado, ir_para_a_planta);
    // Sem a linha do canto direito (parede solta ou espaço sem cômodo), o esquerdo ocupa a largura toda. A altura
    // sempre ocupa a largura toda, numa linha própria.
    let sem_direito = !ponto
        .linhas
        .iter()
        .any(|l| l.campo == CampoDoPonto::CantoDireito);
    let linhas: Vec<AnyView> = ponto
        .linhas
        .iter()
        .enumerate()
        .map(|(i, linha)| {
            let colunas = match linha.campo {
                CampoDoPonto::CantoEsquerdo if sem_direito => "campo-col-6",
                CampoDoPonto::CantoEsquerdo | CampoDoPonto::CantoDireito => "campo-col-3",
                CampoDoPonto::Altura => "campo-col-6",
            };
            botao_do_campo(
                quando,
                i,
                PainelDoPonto::nome(linha.campo),
                &linha.valor,
                ponto.ativo == Some(i),
                ponto.cinza(i),
                colunas,
            )
        })
        .collect();
    let partir = ponto
        .partir_da_esquerda
        .map(|frase| view! { <p class="painel-rotulo">{frase}</p> });
    // Bloqueado, sem teclado, como na abertura. Sem campo em edição (ponto já medido), a dica no lugar do teclado.
    // Com trecho aberto, o teclado é o do trecho (dentro da seção): não há outro, nem a dica.
    let teclado_ou_dica = if bloqueado || ponto.trecho.is_some() {
        None
    } else if ponto.ativo.is_some() {
        Some(view! { <div class="teclado-compacto">{teclado(quando)}</div> }.into_any())
    } else {
        Some(view! { <p class="painel-rotulo">"Toque numa medida para corrigir."</p> }.into_any())
    };
    // Com trecho aberto, a frase não aparece: o painel é do trecho.
    let ate_o_centro = (ponto.erro.is_none() && !com_aviso && !bloqueado && ponto.trecho.is_none())
        .then(|| view! { <p class="painel-rotulo">{ATE_O_CENTRO}</p> });
    // Ponto novo: a seção não entra. O painel dele não cabe sem rolar em 1180x746 (bloco 37); a regra fica aqui.
    let secao = (ponto.id.is_some()).then(|| secao_da_tubulacao(ponto, quando));
    view! {
        {erro}
        {aviso}
        {bloqueio}
        <div class="campos-medida campos-da-parede">{linhas}</div>
        {partir}
        {teclado_ou_dica}
        {ate_o_centro}
        {secao}
    }
    .into_any()
}

/// A seção "A tubulação passa por:" do ponto gravado: os quatro lados (ligados ou não), um bloco por caminho ligado
/// (`caminho_do_lado`) e, com caminho que não se desenha, a frase do motivo (`sem_desenho`).
fn secao_da_tubulacao(ponto: &PainelDoPonto, quando: &Quando) -> AnyView {
    let botoes: Vec<AnyView> = LADOS
        .iter()
        .map(|&lado| {
            let quando = Rc::clone(quando);
            let ligado = if ponto.ligado(lado) { "true" } else { "false" };
            view! {
                <button type="button" class="escolha" aria-pressed=ligado on:click=move |_| quando(Acao::Lado(lado))>
                    {nome_do_lado(lado)}
                </button>
            }
            .into_any()
        })
        .collect();
    let mut caminhos: Vec<AnyView> = LADOS
        .iter()
        .filter(|&&lado| ponto.ligado(lado))
        .map(|&lado| caminho_do_lado(ponto, lado, quando))
        .collect();
    if caminhos.is_empty() {
        caminhos.push(view! { <p class="painel-rotulo">{NAO_INFORMADO}</p> }.into_any());
    }
    let fora = ponto
        .sem_desenho
        .map(|frase| view! { <p class="painel-rotulo">{frase}</p> });
    view! {
        <div class="tubulacao-do-ponto">
            <p class="painel-rotulo">{TITULO}</p>
            <div class="lados-da-tubulacao" role="group" aria-label="Lados por onde a tubulação passa">
                {botoes}
            </div>
            {caminhos}
            {fora}
        </div>
    }
    .into_any()
}

/// Um caminho ligado (`lado`): na primeira linha, o texto com "Faz curva" e "Tirar curva"; com a escolha aberta,
/// "Vira para:" e os dois lados da curva; depois, um botão por trecho que termina em curva, com a nota dele (se há)
/// e, no trecho aberto, o erro e o teclado.
fn caminho_do_lado(ponto: &PainelDoPonto, lado: LadoDoTrecho, quando: &Quando) -> AnyView {
    let Some(caminho) = ponto.caminho(lado) else {
        return ().into_any();
    };
    let nome = nome_do_lado(lado);
    let linha = format!("{nome}: {}", caminho_por_extenso(caminho));
    // A nota de cada trecho: `notas[i]` é a do caminho `i` de `cano`, e a lista de cada caminho segue a ordem dos
    // trechos (um por curva).
    let notas = ponto
        .cano
        .iter()
        .position(|c| c.first().is_some_and(|t| t.lado == lado))
        .and_then(|i| ponto.notas.get(i));
    let trechos: Vec<AnyView> = (0..caminho.len().saturating_sub(1))
        .map(|indice| {
            let aberto = ponto
                .trecho
                .as_ref()
                .filter(|t| t.lado == lado && t.indice == indice);
            let valor = match aberto {
                Some(t) => t.valor.clone(),
                None => crate::medir_parede::campo_de(caminho[indice].comprimento),
            };
            let botao = botao_do_trecho(
                quando,
                lado,
                indice,
                caminho[indice].lado,
                &valor,
                aberto.is_some(),
            );
            // A nota fica logo abaixo do botão do trecho, e o erro (se há) por cima dela, no mesmo lugar (`nota-e-erro`).
            // Quando a nota não vale (trecho com número digitado ou curva seguinte do caminho), ela fica escondida, sem
            // tirar o espaço: o teclado não sobe. Com o trecho aberto, o teclado vem depois.
            let visivel = ponto.nota_visivel(lado, indice);
            let nota = notas.and_then(|n| n.get(indice)).map(|nota| {
                let classe = match (nota.alerta, visivel) {
                    (true, true) => "nota-da-curva alerta",
                    (false, true) => "nota-da-curva",
                    (true, false) => "nota-da-curva alerta escondida",
                    (false, false) => "nota-da-curva escondida",
                };
                let papel = (nota.alerta && visivel).then_some("status");
                let oculta = (!visivel).then_some("true");
                view! { <p class=classe role=papel aria-hidden=oculta>{nota.texto.clone()}</p> }
                    .into_any()
            });
            let erro = aberto
                .and_then(|t| t.erro.clone())
                .map(|texto| view! { <p class="painel-erro" role="alert">{texto}</p> });
            let tem_nota_ou_erro = nota.is_some() || erro.is_some();
            let nota_e_erro = tem_nota_ou_erro
                .then(|| view! { <div class="nota-e-erro">{nota}{erro}</div> }.into_any());
            match aberto {
                Some(_) => view! {
                    <div class="trecho-em-edicao">
                        {botao}
                        {nota_e_erro}
                        <div class="teclado-compacto">{teclado(quando)}</div>
                    </div>
                }
                .into_any(),
                None => view! {
                    {botao}
                    {nota_e_erro}
                }
                .into_any(),
            }
        })
        .collect();
    let curvas_ok = caminho.len() <= CURVAS_MAXIMAS_DO_CANO;
    let com_curva = caminho.len() >= 2;
    let faz = curvas_ok.then(|| {
        let quando = Rc::clone(quando);
        let aberta = ponto.virando == Some(lado);
        let rotulo = format!("Faz curva no caminho {nome}");
        view! {
            <button type="button" class="escolha" aria-expanded=if aberta { "true" } else { "false" }
                aria-label=rotulo on:click=move |_| quando(Acao::FazCurva(lado))>
                {FAZ_CURVA}
            </button>
        }
        .into_any()
    });
    let tirar = com_curva.then(|| {
        let quando = Rc::clone(quando);
        let rotulo = format!("Tirar curva do caminho {nome}");
        view! {
            <button type="button" class="escolha" aria-label=rotulo on:click=move |_| quando(Acao::TirarCurva(lado))>
                {TIRAR_CURVA}
            </button>
        }
        .into_any()
    });
    let virando = (ponto.virando == Some(lado)).then(|| {
        let ultimo = caminho.last().map_or(lado, |t| t.lado);
        let lados: Vec<AnyView> = lados_da_curva(ultimo)
            .into_iter()
            .map(|para| {
                let quando = Rc::clone(quando);
                let rotulo = format!("Vira para {}", nome_do_lado(para));
                view! {
                    <button type="button" class="escolha" aria-label=rotulo on:click=move |_| quando(Acao::Vira(para))>
                        {nome_do_lado(para)}
                    </button>
                }
                .into_any()
            })
            .collect();
        view! {
            <div class="linha-do-caminho vira-para">
                <p class="painel-rotulo">{VIRA_PARA}</p>
                <div class="acoes-do-caminho">{lados}</div>
            </div>
        }
        .into_any()
    });
    // Ordem: a linha do caminho com as ações ("Faz curva" e "Tirar curva") na mesma linha do texto; a escolha
    // "Vira para:", se aberta; depois os trechos, cada um com a nota logo abaixo do botão dele.
    view! {
        <div class="caminho-do-lado" data-lado=dado_do_lado(lado)>
            <div class="linha-do-caminho">
                <p class="painel-rotulo">{linha}</p>
                <div class="acoes-do-caminho">{faz}{tirar}</div>
            </div>
            {virando}
            {trechos}
        </div>
    }
    .into_any()
}

/// O valor de `data-lado` de um caminho: `cima`, `baixo`, `esquerda` ou `direita`.
fn dado_do_lado(lado: LadoDoTrecho) -> &'static str {
    match lado {
        LadoDoTrecho::Cima => "cima",
        LadoDoTrecho::Baixo => "baixo",
        LadoDoTrecho::Esquerda => "esquerda",
        LadoDoTrecho::Direita => "direita",
    }
}

/// A medida de um trecho do caminho `lado` (o trecho `indice`), como um campo: "{verbo do trecho} (mm)" e o valor, ou
/// "–" cinza sem medida. Toque: `Acao::Trecho`. `do_trecho` é o lado do próprio trecho (o verbo sai dele).
fn botao_do_trecho(
    quando: &Quando,
    lado: LadoDoTrecho,
    indice: usize,
    do_trecho: LadoDoTrecho,
    valor: &CampoDeValor,
    ativo: bool,
) -> AnyView {
    let (texto, _) = valor.aparencia();
    let texto = texto.to_owned();
    let cinza = if valor.texto().is_empty() {
        "painel-cinza"
    } else {
        ""
    };
    let classe = if ativo {
        "campo-medida ativo"
    } else {
        "campo-medida"
    };
    let nome = format!("{} (mm)", verbo_do_trecho(do_trecho));
    let quando = Rc::clone(quando);
    view! {
        <button type="button" class=classe aria-pressed=if ativo { "true" } else { "false" }
            on:click=move |_| quando(Acao::Trecho(lado, indice))>
            <span>{nome}</span>
            <strong class=cinza>{texto}</strong>
        </button>
    }
    .into_any()
}

/// O rodapé de um ponto. Novo: "Cancelar" e "Confirmar". Gravado: "Apagar", "Cancelar" e "Confirmar".
fn acoes_do_ponto(ponto: &PainelDoPonto, quando: &Quando) -> AnyView {
    if ponto.tirando.is_some() {
        return view! {
            <div class="painel-acoes">
                {botao(quando, "Voltar", Acao::Voltar, "botao secundario botao-voltar")}
                {botao(quando, "Tirar", Acao::ConfirmarApagar, "botao botao-perigo")}
            </div>
        }
        .into_any();
    }
    if ponto.id.is_some() {
        // Gravado e sem número digitado pendente, o "Cancelar" vira "Fechar".
        let cancelar = if ponto.diz_fechar() {
            "Fechar"
        } else {
            "Cancelar"
        };
        view! {
            <div class="painel-acoes">
                {botao(quando, "Apagar", Acao::Apagar, "botao secundario")}
                {botao(quando, cancelar, Acao::Fechar, "botao secundario")}
                {botao(quando, "Confirmar", Acao::Aplicar, "botao")}
            </div>
        }
        .into_any()
    } else {
        view! {
            <div class="painel-acoes">
                {botao(quando, "Cancelar", Acao::Fechar, "botao secundario")}
                {botao(quando, "Confirmar", Acao::Aplicar, "botao")}
            </div>
        }
        .into_any()
    }
}

/// O miolo da grade "Marcar ponto": os tipos em grupos ("Elétrica", "Água e gás", "Outros"), um botão por tipo, que
/// arma o tipo (`Acao::MarcarTipo`).
fn conteudo_da_grade(quando: &Quando) -> AnyView {
    let grupos: Vec<AnyView> = GRUPOS_DE_TIPOS
        .iter()
        .map(|&(nome, tipos)| {
            let botoes: Vec<AnyView> = tipos
                .iter()
                .map(|&tipo| {
                    let quando = Rc::clone(quando);
                    view! {
                        <button type="button" class="escolha" on:click=move |_| quando(Acao::MarcarTipo(tipo))>
                            {tipo.nome()}
                        </button>
                    }
                    .into_any()
                })
                .collect();
            view! {
                <p class="painel-rotulo">{nome}</p>
                <div class="grade-de-tipos">{botoes}</div>
            }
            .into_any()
        })
        .collect();
    view! { {grupos} }.into_any()
}

/// As frases de `frases()` de uma pergunta "Dividir em módulos?", a partir do índice `de` (o de `frases` no todo): a
/// primeira da lista e a da pergunta ("Dividir em ..." ou "Criar ao lado ...", em negrito) em `painel-frase`; as outras em
/// `painel-rotulo`.
/// Usada pelo móvel tocado e pelo "Móvel novo", com o mesmo estilo.
fn frases_da_pergunta(frases: &[String], de: usize) -> Vec<AnyView> {
    frases
        .iter()
        .enumerate()
        .map(|(i, frase)| (i + de, frase))
        .map(|(i, frase)| {
            if e_a_pergunta(frase) {
                view! { <p class="painel-frase"><strong>{frase.clone()}</strong></p> }.into_any()
            } else if i == 0 {
                view! { <p class="painel-frase">{frase.clone()}</p> }.into_any()
            } else {
                view! { <p class="painel-rotulo">{frase.clone()}</p> }.into_any()
            }
        })
        .collect()
}

/// O rodapé da pergunta "Dividir em módulos?": a linha "−", a contagem e "+" (desabilitados nas pontas), e embaixo o
/// botão `voltar` ("Voltar" no móvel tocado, "Cancelar" no "Móvel novo") e "Criar N módulos".
fn rodape_dos_modulos(
    pergunta: &PerguntaDeModulos,
    quando: &Quando,
    voltar: (&str, Acao),
) -> AnyView {
    let (menos, mais) = (Rc::clone(quando), Rc::clone(quando));
    let (pode_menos, pode_mais) = (pergunta.pode_menos(), pergunta.pode_mais());
    let (rotulo, acao) = voltar;
    view! {
        <div class="painel-passo" role="group" aria-label="Quantos módulos">
            <button type="button" class="botao" aria-label="Menos módulos" disabled=!pode_menos on:click=move |_| menos(Acao::MenosModulos)>"−"</button>
            <span aria-live="polite">{pergunta.contagem()}</span>
            <button type="button" class="botao" aria-label="Mais módulos" disabled=!pode_mais on:click=move |_| mais(Acao::MaisModulos)>"+"</button>
        </div>
        <div class="painel-acoes">
            {botao(quando, rotulo, acao, "botao secundario")}
            {botao(quando, &pergunta.criar(), Acao::CriarModulos, "botao")}
        </div>
    }
    .into_any()
}

/// O miolo de um móvel tocado (M3b-1), nesta ordem: o erro; o recado da vista; o aviso do canto direito bloqueado
/// (se o campo ativo é ele); a frase de que alguma peça não cabe, com "Ver" (`nao_cabem`), e a lista dos avisos do
/// móvel, que ficam no alto quando não há campo ativo e descem para depois do teclado quando há, nesta ordem e logo
/// antes dos avisos (assim o teclado aparece inteiro no iPad deitado); a grade de campos (cantos, largura
/// e altura, do piso e profundidade, cada um na sua largura: sem "Do piso", largura, altura e profundidade ficam na
/// mesma linha); a frase de por onde medir; o teclado (com campo ativo) ou a dica de tocar numa medida (sem campo
/// ativo, com linhas); as medidas só para ler; o material a definir; e as pendências, com "E mais N." quando sobram.
fn conteudo_do_movel_tocado(
    movel: &PainelDoMovel,
    quando: &Quando,
    ir_para_a_planta: &Rc<dyn Fn()>,
    recado: Option<&str>,
) -> AnyView {
    let erro = movel
        .erro
        .clone()
        .map(|texto| view! { <p class="painel-erro" role="alert">{texto}</p> });
    // Com a pergunta de "Apagar" na tela, o miolo mostra só ela, com o erro (se o apagar falhou) e o recado da vista
    // (uma recusa de toque, com medida digitada) acima dela.
    if movel.apagando {
        let recado_da_vista = aviso_do_miolo(recado, None);
        return view! {
            {erro}
            {recado_da_vista}
            <p class="painel-frase">{PERGUNTA_DE_APAGAR}</p>
        }
        .into_any();
    }
    // Com a pergunta "Dividir em módulos?" na tela, o miolo mostra só ela, com o erro (se a divisão falhou) e o recado
    // da vista acima. As frases: a primeira e a da pergunta em `painel-frase` (a da pergunta em negrito); as outras em
    // `painel-rotulo`.
    if let Some(pergunta) = &movel.dividindo {
        let recado_da_vista = aviso_do_miolo(recado, None);
        let frases = frases_da_pergunta(&pergunta.frases(), 0);
        return view! {
            {erro}
            {recado_da_vista}
            {frases}
        }
        .into_any();
    }
    // As peças que não cabem: as frases em `painel-aviso`, acima dos avisos, com "Ver" (abre a primeira).
    let nao_cabem = movel.nao_cabem.as_ref().map(|(frases, peca)| {
        let frases: Vec<AnyView> = frases
            .iter()
            .map(|frase| view! { <p class="painel-aviso">{frase.clone()}</p> }.into_any())
            .collect();
        let ver = botao(quando, "Ver", Acao::VerPeca(*peca), "botao secundario");
        view! {
            {frases}
            {ver}
        }
        .into_any()
    });
    let aviso = aviso_do_miolo(recado, None);
    let bloqueado = movel.bloqueado();
    let bloqueio = aviso_do_bloqueio(bloqueado, ir_para_a_planta);
    let avisos: Vec<AnyView> = movel
        .avisos
        .iter()
        .map(|texto| view! { <li>{texto.clone()}</li> }.into_any())
        .collect();
    let lista_de_avisos =
        (!avisos.is_empty()).then(|| view! { <ul class="painel-lista">{avisos}</ul> }.into_any());
    // Com o teclado à vista, a frase de "não cabe" e a lista dos avisos vão para depois dele; sem campo ativo, ficam no alto.
    let teclado_a_vista = !bloqueado && movel.ativo.is_some();
    let (nao_cabem_no_alto, nao_cabem_depois_do_teclado) = if teclado_a_vista {
        (None, nao_cabem)
    } else {
        (nao_cabem, None)
    };
    let (avisos_no_alto, avisos_depois_do_teclado) = if teclado_a_vista {
        (None, lista_de_avisos)
    } else {
        (lista_de_avisos, None)
    };
    // Sem a linha do canto direito, o esquerdo ocupa a largura toda. Com "Do piso", largura e altura ocupam um
    // terço cada e a profundidade, outro terço; sem "Do piso", as três (largura, altura e profundidade) ocupam um
    // terço de dois em dois, na mesma linha.
    let sem_direito = !movel
        .linhas
        .iter()
        .any(|l| l.campo == CampoDoMovel::CantoDireito);
    let com_profundidade = movel
        .linhas
        .iter()
        .any(|l| l.campo == CampoDoMovel::Profundidade);
    let com_do_piso = movel.linhas.iter().any(|l| l.campo == CampoDoMovel::DoPiso);
    let tres_na_linha = com_profundidade && !com_do_piso;
    let linhas: Vec<AnyView> = movel
        .linhas
        .iter()
        .enumerate()
        .map(|(i, linha)| {
            let colunas = match linha.campo {
                CampoDoMovel::CantoEsquerdo if sem_direito => "campo-col-6",
                CampoDoMovel::CantoEsquerdo | CampoDoMovel::CantoDireito => "campo-col-3",
                CampoDoMovel::Largura | CampoDoMovel::Altura if tres_na_linha => "campo-col-2",
                CampoDoMovel::Largura | CampoDoMovel::Altura => "campo-col-3",
                CampoDoMovel::DoPiso if com_profundidade => "campo-col-3",
                CampoDoMovel::DoPiso => "campo-col-6",
                CampoDoMovel::Profundidade if com_do_piso => "campo-col-3",
                CampoDoMovel::Profundidade => "campo-col-2",
            };
            botao_do_campo(
                quando,
                i,
                PainelDoMovel::nome(linha.campo),
                &linha.valor,
                movel.ativo == Some(i),
                movel.cinza(i),
                colunas,
            )
        })
        .collect();
    let partir = movel
        .partir_da_esquerda
        .map(|frase| view! { <p class="painel-rotulo">{frase}</p> });
    // Bloqueado, sem teclado (como na abertura). Com campo em edição, o teclado; sem campo, a dica (se há linhas).
    let teclado_ou_dica = if bloqueado {
        None
    } else if movel.ativo.is_some() {
        Some(view! { <div class="teclado-compacto">{teclado(quando)}</div> }.into_any())
    } else if !movel.linhas.is_empty() {
        Some(view! { <p class="painel-rotulo">"Toque numa medida para corrigir."</p> }.into_any())
    } else {
        None
    };
    let so_ler = (!movel.so_ler.is_empty()).then(|| {
        view! {
            <p class="painel-frase">{movel.so_ler.join(", ")}</p>
            <p class="painel-rotulo">{MEDIDAS_NO_WINDOWS}</p>
        }
        .into_any()
    });
    let material = movel
        .material_a_definir
        .then(|| view! { <p class="painel-rotulo">{MATERIAL_A_DEFINIR}</p> }.into_any());
    let pendencias: Vec<AnyView> = movel
        .pendencias
        .iter()
        .map(|texto| view! { <li>{texto.clone()}</li> }.into_any())
        .collect();
    let lista_de_pendencias = (!pendencias.is_empty()).then(|| {
        view! {
            <ul class="painel-lista">{pendencias}</ul>
            {(movel.mais_pendencias > 0)
                .then(|| view! { <p class="painel-rotulo">{format!("E mais {}.", movel.mais_pendencias)}</p> })}
        }
        .into_any()
    });
    view! {
        {erro}
        {aviso}
        {bloqueio}
        {nao_cabem_no_alto}
        {avisos_no_alto}
        <div class="campos-medida campos-da-parede">{linhas}</div>
        {partir}
        {teclado_ou_dica}
        {nao_cabem_depois_do_teclado}
        {avisos_depois_do_teclado}
        {so_ler}
        {material}
        {lista_de_pendencias}
    }
    .into_any()
}

/// O miolo de uma divisória ou prateleira tocada: o erro, o recado da vista, a frase de que não cabe, o campo do vão
/// livre (sempre ativo, com o teclado) e "Medidas do móvel". Com a pergunta de "Tirar" na tela, só ela, com o erro e o
/// recado da vista (uma recusa de toque) acima dela.
fn conteudo_da_peca(peca: &PainelDaPeca, quando: &Quando, recado: Option<&str>) -> AnyView {
    let erro = peca
        .erro
        .clone()
        .map(|texto| view! { <p class="painel-erro" role="alert">{texto}</p> });
    if peca.perguntando {
        let recado_da_vista = aviso_do_miolo(recado, None);
        let pergunta = peca.pergunta();
        return view! {
            {erro}
            {recado_da_vista}
            <p class="painel-frase">{pergunta}</p>
        }
        .into_any();
    }
    let aviso = aviso_do_miolo(recado, None);
    let nao_cabe = (!peca.cabe).then(|| {
        let frase = match peca.peca {
            IdDaPeca::Divisoria { .. } => NAO_CABE_DIVISORIA,
            IdDaPeca::Prateleira { .. } => NAO_CABE_PRATELEIRA,
        };
        view! { <p class="painel-aviso">{frase}</p> }.into_any()
    });
    let campo = botao_do_campo(
        quando,
        0,
        peca.campo(),
        &peca.valor,
        true,
        peca.cinza(),
        "campo-col-6",
    );
    view! {
        {erro}
        {aviso}
        {nao_cabe}
        <div class="campos-medida campos-da-parede">{campo}</div>
        <div class="teclado-compacto">{teclado(quando)}</div>
        {botao(quando, "Medidas do móvel", Acao::VerMovel, "botao secundario")}
    }
    .into_any()
}

/// O rodapé de uma peça tocada: "Tirar", "Cancelar" e "Confirmar". Com a pergunta de "Tirar" na tela: "Voltar" primeiro
/// e "Tirar assim mesmo" por último (um toque duplo no "Tirar" não confirma).
fn acoes_da_peca(peca: &PainelDaPeca, quando: &Quando) -> AnyView {
    if peca.perguntando {
        view! {
            <div class="painel-acoes">
                {botao(quando, "Voltar", Acao::Voltar, "botao secundario botao-voltar")}
                {botao(quando, "Tirar assim mesmo", Acao::ConfirmarApagar, "botao botao-perigo")}
            </div>
        }
        .into_any()
    } else {
        view! {
            <div class="painel-acoes">
                {botao(quando, "Tirar", Acao::Apagar, "botao secundario")}
                {botao(quando, "Cancelar", Acao::Fechar, "botao secundario")}
                {botao(quando, "Confirmar", Acao::Aplicar, "botao")}
            </div>
        }
        .into_any()
    }
}

/// O rodapé de um móvel tocado: "Apagar", "Cancelar" e "Confirmar" (como o do ponto); sem nenhuma linha de medida,
/// "Apagar" e "Fechar". Com a pergunta de "Apagar" na tela: "Voltar" e, por último, "Apagar" (a confirmação). "Voltar"
/// vem primeiro porque o segundo toque de um toque duplo, no "Apagar" do rodapé normal, cai nele, e não na confirmação.
fn acoes_do_movel_tocado(movel: &PainelDoMovel, quando: &Quando) -> AnyView {
    // Com a pergunta "Dividir em módulos?" na tela: a linha de passo e, embaixo, "Voltar" e "Criar N módulos".
    if let Some(pergunta) = &movel.dividindo {
        return rodape_dos_modulos(pergunta, quando, ("Voltar", Acao::Voltar));
    }
    if movel.apagando {
        view! {
            <div class="painel-acoes">
                {botao(quando, "Voltar", Acao::Voltar, "botao secundario botao-voltar")}
                {botao(quando, "Apagar", Acao::ConfirmarApagar, "botao botao-perigo")}
            </div>
        }
        .into_any()
    } else if movel.linhas.is_empty() {
        view! {
            <div class="painel-acoes">
                {botao(quando, "Apagar", Acao::Apagar, "botao secundario")}
                {botao(quando, "Fechar", Acao::Fechar, "botao")}
            </div>
        }
        .into_any()
    } else {
        view! {
            <div class="painel-acoes">
                {botao(quando, "Apagar", Acao::Apagar, "botao secundario")}
                {botao(quando, "Cancelar", Acao::Fechar, "botao secundario")}
                {botao(quando, "Confirmar", Acao::Aplicar, "botao")}
            </div>
        }
        .into_any()
    }
}

/// O miolo do "Móvel novo": o erro, ou a recusa da prévia, em `painel-erro` (com `role="alert"`). Depois, o recado da
/// vista em `painel-aviso`, sempre que há um, também com a prévia recusada: a recusa de um risco com o painel aberto
/// ("Crie ou cancele o móvel novo primeiro.") chega por aí, e não pode sumir atrás do erro. Depois a grade dos quatro
/// tipos (o escolhido marcado) e as medidas da prévia.
fn conteudo_do_movel_novo(
    movel: &PainelDoMovelNovo,
    quando: &Quando,
    recado: Option<&str>,
) -> AnyView {
    let impede = movel.impede().map(str::to_owned);
    let erro = impede.map(|texto| view! { <p class="painel-erro" role="alert">{texto}</p> });
    let aviso = aviso_do_miolo(recado, None);
    let botoes: Vec<AnyView> = TipoDeMovel::TODOS
        .iter()
        .map(|&tipo| {
            let quando = Rc::clone(quando);
            let marcado = if tipo == movel.tipo { "true" } else { "false" };
            view! {
                <button type="button" class="escolha" aria-pressed=marcado on:click=move |_| quando(Acao::TipoDeMovel(tipo))>
                    {tipo.nome()}
                </button>
            }
            .into_any()
        })
        .collect();
    // Com a pergunta "Dividir em módulos?" na tela, as frases até a da pergunta (inclusive) ficam acima da grade, para a
    // pergunta estar à vista; as outras descem para depois das medidas.
    let (antes, depois) = match &movel.dividindo {
        Some(pergunta) => {
            let frases = pergunta.frases();
            let ate = frases
                .iter()
                .position(|f| e_a_pergunta(f))
                .map_or(frases.len(), |i| i + 1);
            (
                frases_da_pergunta(&frases[..ate], 0),
                frases_da_pergunta(&frases[ate..], ate),
            )
        }
        None => (Vec::new(), Vec::new()),
    };
    view! {
        {erro}
        {aviso}
        {antes}
        <div class="grade-de-tipos quatro-tipos">{botoes}</div>
        <p class="painel-frase">{movel.medidas()}</p>
        {depois}
    }
    .into_any()
}

/// O rodapé do "Móvel novo": "Cancelar" e, sem erro nem recusa da prévia, "Criar".
fn acoes_do_movel_novo(movel: &PainelDoMovelNovo, quando: &Quando) -> AnyView {
    // Com a pergunta na tela: a linha de passo e, embaixo, "Cancelar" (fecha a prévia) e "Criar N módulos".
    if let Some(pergunta) = &movel.dividindo {
        return rodape_dos_modulos(pergunta, quando, ("Cancelar", Acao::Fechar));
    }
    let criar = movel
        .impede()
        .is_none()
        .then(|| botao(quando, CRIAR, Acao::Aplicar, "botao"));
    view! {
        <div class="painel-acoes">
            {botao(quando, "Cancelar", Acao::Fechar, "botao secundario")}
            {criar}
        </div>
    }
    .into_any()
}
