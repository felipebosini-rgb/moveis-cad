//! Os painéis da folha do croqui (T1, PR 5b): corrigir uma medida (com o teclado próprio e a confirmação do que
//! mais muda), a porta, a janela ou o vão, a parede (apagar), a confirmação de apagar e a parede nova. A folha
//! guarda o estado e executa as ações (`Acao`); aqui só se desenha e se devolve o que a pessoa tocou.
//!
//! Cada painel tem um miolo, que rola, e um rodapé com as ações, que fica sempre à vista. O lado em que ele
//! aparece sobre a folha vem de `ct::posicao_do_painel` (decidido quando o painel abre). No P3, a grade de tipos
//! da vista da parede (`Acao::MarcarTipo`) também passa por aqui, mas os painéis de ponto são de `parede`; a grade
//! do "Móvel novo" (`Acao::TipoDeMovel`) também é de lá.

use std::cell::Cell;
use std::rc::Rc;

use croqui::elevacao::{AlvoDaFace, LadoDoTrecho};
use croqui::itens::Item;
use croqui::medidas::{Cota, Previa, Situacao, Trava};
use croqui_movel::TipoDeMovel;
use leptos::html;
use leptos::prelude::*;
use modelo::{Abertura, Id, Nivel, Parede, TipoAbertura, TipoDePonto};
use wasm_bindgen::JsCast;
use web_sys::Element;

use super::icones::{Icone, icone};
use crate::croqui_tela::{
    self as ct, AVISO_DA_TRAVA_QUE_NAO_CASA, CampoDeValor, Ferramenta, PosicaoDoPainel,
    TeclaDoValor,
};

/// O painel aberto sobre a folha. Cada um guarda a revisão do projeto em que foi aberto: uma mudança de outro
/// caminho (desfazer, recuperação) fecha o painel.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Painel {
    /// Corrigir uma cota. `pergunta`: a prévia que espera a confirmação do que mais muda. Uma cota que não se
    /// corrige aqui (travada, conferir ou livre sem edição) mostra só a explicação (ver `medida_partes`).
    Medida {
        rev: u64,
        cota: Cota,
        /// De onde vem o valor agora (a frase "Ainda não conferida. Meça e confirme." e outras, na edição).
        situacao: Situacao,
        campo: CampoDeValor,
        travar: bool,
        erro: Option<String>,
        pergunta: Option<Previa>,
    },
    /// Porta, janela ou vão já na parede. Os campos são largura, altura e peitoril (nesta ordem).
    Abertura {
        rev: u64,
        id: Id<Abertura>,
        tipo: TipoAbertura,
        campos: Vec<CampoDeValor>,
        ativo: usize,
        erro: Option<String>,
        /// A altura ou o peitoril ainda tem a marca "A DEFINIR" (ninguém os mediu): a frase
        /// "Medidas ainda não conferidas" aparece logo abaixo dos campos, sem erro.
        a_conferir: bool,
    },
    /// Parede tocada, com a ferramenta Parede. `detalhe`: a face de frente (se a parede tem uma; ela abre a vista).
    /// `vista`: o título da vista ("Vista de dentro: ..."), para a segunda linha do painel.
    Parede {
        rev: u64,
        id: Id<Parede>,
        espessura: f64,
        detalhe: Option<AlvoDaFace>,
        vista: Option<String>,
    },
    /// O que sai junto ao apagar, antes de confirmar. `traco`: o gesto que pediu o apagar (se foi a caneta),
    /// para o "Era parede" deste painel (ver `abas::TracoDoGesto`).
    Apagar {
        rev: u64,
        item: Item,
        frases: Vec<String>,
        traco: Option<crate::tela::abas::TracoDoGesto>,
    },
    /// A espessura da parede nova: a da próxima parede que o traço criar.
    EspessuraNova,
    /// A altura da parede nova: a da próxima parede que o traço criar (`None` é "A do nível").
    AlturaNova,
    /// "Como desenhar": os quatro gestos da caneta, com o desenho de cada um.
    Ajuda,
    /// O painel "Mais" do celular (`celular::painel_mais`): a folha o desenha, porque precisa de `ctx` e do id.
    Mais,
}

impl Painel {
    /// A revisão em que o painel foi aberto (`None` para a parede nova, que não depende do projeto).
    pub(super) fn rev(&self) -> Option<u64> {
        match self {
            Painel::Medida { rev, .. }
            | Painel::Abertura { rev, .. }
            | Painel::Parede { rev, .. }
            | Painel::Apagar { rev, .. } => Some(*rev),
            Painel::EspessuraNova | Painel::AlturaNova | Painel::Ajuda | Painel::Mais => None,
        }
    }

    /// Se a pessoa mexeu num campo de medida ou de abertura (digitou ou apagou): o recém-aberto não conta. Segura o
    /// "Salvar", o "Desfazer" e o "Refazer" do celular (ver `cabecalho.rs` e `CroquiSinais::medida_digitada`).
    pub(super) fn tem_digitado(&self) -> bool {
        match self {
            Painel::Medida { campo, .. } => campo_mexido(campo),
            Painel::Abertura { campos, .. } => campos.iter().any(campo_mexido),
            _ => false,
        }
    }

    /// O campo numérico que o teclado mexe agora (`None` se o painel não tem campo, ou se a cota não se corrige
    /// aqui).
    pub(super) fn campo_ativo_mut(&mut self) -> Option<&mut CampoDeValor> {
        match self {
            Painel::Medida {
                campo,
                pergunta,
                cota,
                ..
            } if pergunta.is_none() && cota.editavel => Some(campo),
            Painel::Abertura { campos, ativo, .. } => campos.get_mut(*ativo),
            _ => None,
        }
    }
}

/// Um campo que a pessoa mexeu (digitou ou apagou). O `primeiro` do campo vale até a primeira tecla; um campo
/// vazio foi apagado (o recém-aberto tem o valor atual).
fn campo_mexido(campo: &CampoDeValor) -> bool {
    campo.texto().is_empty() || !campo.aparencia().1
}

/// O que a pessoa tocou num painel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Acao {
    Tecla(TeclaDoValor),
    /// Um dígito do teclado físico: age como `Tecla`, mas o painel do ponto o deixa passar no toque duplo (ver
    /// `tecla_passa_na_volta` em `parede.rs`).
    TeclaFisica(TeclaDoValor),
    /// Escolhe o campo que o teclado mexe (abertura).
    Campo(usize),
    /// "Aplicar" da medida ou da abertura.
    Aplicar,
    /// "Aplicar assim mesmo", depois da pergunta.
    AplicarAssim,
    /// "Voltar", da pergunta.
    Voltar,
    /// "Travar" (`true`) ou "Destravar" (`false`) a cota, sem mudar o valor.
    Travar(bool),
    /// A caixa "Travar esta medida".
    AlternarTravar,
    /// "Apagar" da abertura ou da parede (pergunta se houver o que sai junto).
    Apagar,
    /// "Detalhar parede": abre a parede vista de frente (`VistaDaParede`).
    DetalharParede,
    /// Um lado da grade "A tubulação passa por:" do ponto: liga ou desliga o caminho que começa nele.
    Lado(LadoDoTrecho),
    /// "Faz curva" de um caminho do ponto gravado: abre a escolha do lado da curva (ou fecha).
    FazCurva(LadoDoTrecho),
    /// "Tirar curva" de um caminho do ponto gravado: tira a última curva.
    TirarCurva(LadoDoTrecho),
    /// Um lado da escolha "Vira para:": a curva vira para ele (`virar`).
    Vira(LadoDoTrecho),
    /// A medida do trecho `(caminho, índice)` do ponto gravado, para digitar.
    Trecho(LadoDoTrecho, usize),
    /// "Apagar" da confirmação.
    ConfirmarApagar,
    /// "Medidas do móvel" do painel da peça: troca para o painel do móvel dela (M3b-2).
    VerMovel,
    /// "Ver" de uma peça que não cabe, no painel do móvel: abre o painel desta peça (M3b-2).
    VerPeca(croqui_movel::IdDaPeca),
    TrocarDobradica,
    OutroLado,
    Fechar,
    /// A parede nova: espessura e altura.
    Espessura(f64),
    Altura(Option<f64>),
    /// Abre o painel da espessura da parede nova, ou o fecha se ele já está aberto (o botão "Espessura 150").
    AbrirEspessuraNova,
    /// Abre o painel da altura da parede nova, ou o fecha se ele já está aberto (o botão "Altura do nível").
    AbrirAlturaNova,
    /// "Era parede" da confirmação de apagar (o gesto ainda não mudou nada).
    EraParede,
    /// Abre ou fecha "Como desenhar" (o botão "?" da barra).
    AbrirAjuda,
    /// Abre ou fecha o painel "Mais" (o botão "Mais" da barra do celular).
    AbrirMais,
    /// "Ajustar" do painel "Mais": enquadra a folha e fecha o painel.
    Ajustar,
    /// "Desenhar com o dedo" do painel "Mais": liga ou desliga, sem fechar.
    AlternarDedo,
    /// "Exportar" do painel "Mais": exporta o projeto e fecha o painel.
    Exportar,
    /// Um tipo escolhido na grade "Marcar ponto" da vista da parede: arma o tipo e fecha a grade (P3).
    MarcarTipo(TipoDePonto),
    /// Um tipo escolhido na grade do "Móvel novo" da vista da parede: troca o tipo da prévia (M3a-1).
    TipoDeMovel(TipoDeMovel),
    /// "−" da pergunta "Dividir em módulos?" do móvel tocado: tira um módulo (M3b).
    MenosModulos,
    /// "+" da pergunta "Dividir em módulos?" do móvel tocado: põe um módulo (M3b).
    MaisModulos,
    /// "Criar N módulos" da pergunta "Dividir em módulos?" do móvel tocado (M3b).
    CriarModulos,
}

/// Uma ação sem argumento de dados, como o painel a passa à folha.
pub(super) type Quando = Rc<dyn Fn(Acao)>;

pub(super) fn botao(quando: &Quando, rotulo: &str, acao: Acao, classe: &'static str) -> AnyView {
    let quando = Rc::clone(quando);
    let rotulo = rotulo.to_owned();
    view! {
        <button type="button" class=classe on:click=move |_| quando(acao)>{rotulo}</button>
    }
    .into_any()
}

/// O teclado numérico da medida e da abertura: 0 a 9, vírgula, apagar um dígito e limpar. Botões de 44 px ou mais.
pub(super) fn teclado(quando: &Quando) -> AnyView {
    let digitos = [1u8, 2, 3, 4, 5, 6, 7, 8, 9];
    let mut teclas: Vec<AnyView> = digitos
        .iter()
        .map(|d| {
            botao(
                quando,
                &d.to_string(),
                Acao::Tecla(TeclaDoValor::Digito(*d)),
                "tecla",
            )
        })
        .collect();
    teclas.push(botao(
        quando,
        ",",
        Acao::Tecla(TeclaDoValor::Virgula),
        "tecla",
    ));
    teclas.push(botao(
        quando,
        "0",
        Acao::Tecla(TeclaDoValor::Digito(0)),
        "tecla",
    ));
    let quando_apagar = Rc::clone(quando);
    teclas.push(
        view! {
            <button type="button" class="tecla" aria-label="Apagar dígito" title="Apagar dígito"
                on:click=move |_| quando_apagar(Acao::Tecla(TeclaDoValor::Apagar))>
                "⌫"
            </button>
        }
        .into_any(),
    );
    view! {
        <div class="teclado-medida" role="group" aria-label="Teclado da medida">
            {teclas}
            <button type="button" class="tecla tecla-larga" on:click={
                let quando = Rc::clone(quando);
                move |_| quando(Acao::Tecla(TeclaDoValor::Limpar))
            }>"Limpar"</button>
        </div>
    }
    .into_any()
}

/// O painel inteiro, na posição dele sobre a folha. `posicao` diz o lado (ver `ct::posicao_do_painel`);
/// `rolagem` guarda onde o miolo estava, para a rolagem não voltar ao topo a cada tecla.
pub(super) fn painel_view(
    painel: Painel,
    quando: Quando,
    espessura_da_parede: f64,
    altura_da_parede: Option<f64>,
    posicao: PosicaoDoPainel,
    rolagem: Rc<Cell<i32>>,
    nivel_da_folha: Option<Id<Nivel>>,
) -> AnyView {
    match painel {
        Painel::Medida {
            cota,
            situacao,
            campo,
            travar,
            erro,
            pergunta,
            ..
        } => {
            let (conteudo, acoes) =
                medida_partes(&quando, &cota, situacao, &campo, travar, erro, pergunta);
            moldura(
                "Corrigir medida",
                "Corrigir medida",
                posicao,
                rolagem,
                conteudo,
                acoes,
            )
        }
        Painel::Abertura {
            tipo,
            campos,
            ativo,
            erro,
            a_conferir,
            ..
        } => {
            let (titulo, conteudo, acoes) =
                abertura_partes(&quando, tipo, &campos, ativo, erro, a_conferir);
            moldura(
                titulo,
                &format!("{titulo} na parede"),
                posicao,
                rolagem,
                conteudo,
                acoes,
            )
        }
        Painel::Parede {
            espessura,
            detalhe,
            vista,
            ..
        } => {
            let (conteudo, acoes) = parede_partes(&quando, espessura, detalhe.is_some(), vista);
            moldura("Parede", "Parede", posicao, rolagem, conteudo, acoes)
        }
        Painel::Apagar { frases, traco, .. } => {
            // "Era parede" só enquanto a folha está no nível do gesto (trocar de nível tira o botão).
            let com_era_parede = traco.as_ref().is_some_and(|g| g.nivel == nivel_da_folha);
            let (conteudo, acoes) = apagar_partes(&quando, &frases, com_era_parede);
            moldura(
                "Apagar esta parede?",
                "Confirmar apagar",
                posicao,
                rolagem,
                conteudo,
                acoes,
            )
        }
        Painel::EspessuraNova => {
            let (conteudo, acoes) = espessura_partes(&quando, espessura_da_parede);
            moldura(
                "Espessura da parede nova (mm)",
                "Espessura da parede nova (mm)",
                posicao,
                rolagem,
                conteudo,
                acoes,
            )
        }
        Painel::AlturaNova => {
            let (conteudo, acoes) = altura_partes(&quando, altura_da_parede);
            moldura(
                "Altura da parede nova (mm)",
                "Altura da parede nova (mm)",
                posicao,
                rolagem,
                conteudo,
                acoes,
            )
        }
        // O "Mais" é desenhado pela folha (precisa de `ctx` e do id, ver `celular::painel_mais`): aqui não há nada.
        Painel::Mais => "".into_any(),
        Painel::Ajuda => {
            let (conteudo, acoes) = ajuda_partes(&quando);
            moldura(
                "Como desenhar",
                "Como desenhar",
                posicao,
                rolagem,
                conteudo,
                acoes,
            )
        }
    }
}

/// A moldura de todo painel: o miolo (título e conteúdo, que rola) e o rodapé com as ações (sempre à vista).
/// `titulo` aparece no topo do miolo; `aria` é o nome do diálogo.
pub(super) fn moldura(
    titulo: &str,
    aria: &str,
    posicao: PosicaoDoPainel,
    rolagem: Rc<Cell<i32>>,
    conteudo: AnyView,
    acoes: AnyView,
) -> AnyView {
    let mut classe = String::from("painel-croqui");
    if posicao.esquerda {
        classe.push_str(" painel-esquerda");
    }
    if posicao.em_cima {
        classe.push_str(" painel-em-cima");
    }
    let miolo_ref = NodeRef::<html::Div>::new();
    // O miolo volta à rolagem que tinha: o painel é refeito a cada tecla, e isto evita pular ao topo.
    let guardada = Rc::clone(&rolagem);
    Effect::new(move |_| {
        if let Some(el) = miolo_ref.get() {
            el.set_scroll_top(guardada.get());
        }
    });
    let titulo = titulo.to_owned();
    let aria = aria.to_owned();
    view! {
        <section class=classe role="dialog" aria-label=aria>
            <div
                class="painel-miolo"
                node_ref=miolo_ref
                on:scroll=move |ev| {
                    if let Some(el) = ev
                        .target()
                        .and_then(|alvo| alvo.dyn_into::<Element>().ok())
                    {
                        rolagem.set(el.scroll_top());
                    }
                }
            >
                <h2 class="painel-titulo">{titulo}</h2>
                {conteudo}
            </div>
            <div class="painel-rodape">{acoes}</div>
        </section>
    }
    .into_any()
}

/// O rótulo do valor de uma medida que não se corrige (D5). Na "conferir" a medida continua travada.
fn rotulo_sem_edicao(trava: Trava) -> &'static str {
    if trava == Trava::Conferir {
        "Medida travada: "
    } else {
        "Medida atual: "
    }
}

/// O conteúdo e as ações de corrigir uma medida.
fn medida_partes(
    quando: &Quando,
    cota: &Cota,
    situacao: Situacao,
    campo: &CampoDeValor,
    travar: bool,
    erro: Option<String>,
    pergunta: Option<Previa>,
) -> (AnyView, AnyView) {
    let atual = format!("{} mm", ct::valor_da_cota_no_painel(cota.valor));
    let erro = erro.map(|texto| view! { <p class="painel-erro" role="alert">{texto}</p> });
    if !cota.editavel {
        // Travada ou "conferir": a explicação, com "Destravar" e "Fechar". Livre e sem edição não chega aqui
        // (a folha só avisa na faixa).
        let motivo = if cota.trava == Trava::Conferir {
            AVISO_DA_TRAVA_QUE_NAO_CASA
        } else {
            "Esta medida está travada. Destrave-a para corrigir."
        };
        let conteudo = view! {
            <div class="painel-entrada">
                <p class="painel-atual">{rotulo_sem_edicao(cota.trava)}<strong class="numero-do-painel">{atual}</strong></p>
                <p class="painel-aviso">{motivo}</p>
                {erro}
            </div>
        }
        .into_any();
        let mut acoes = Vec::new();
        if cota.trava != Trava::Livre {
            acoes.push(botao(
                quando,
                "Destravar",
                Acao::Travar(false),
                "botao secundario",
            ));
        }
        acoes.push(botao(quando, "Fechar", Acao::Fechar, "botao secundario"));
        return (
            conteudo,
            view! { <div class="painel-acoes">{acoes}</div> }.into_any(),
        );
    }
    match pergunta {
        Some(previa) => {
            let novo = campo.valor().unwrap_or(cota.valor);
            let frases = ct::frases_da_previa(&previa);
            let conteudo = view! {
                <div class="painel-pergunta">
                    <p class="painel-rotulo">"Confira antes de aplicar:"</p>
                    <p class="painel-frase">{ct::frase_da_medida(cota.valor, novo)}</p>
                    {frases.into_iter().map(|f| view! { <p class="painel-frase">{f}</p> }).collect_view()}
                </div>
            }
            .into_any();
            let acoes = view! {
                <div class="painel-acoes">
                    {botao(quando, "Voltar", Acao::Voltar, "botao secundario")}
                    {botao(quando, "Aplicar assim mesmo", Acao::AplicarAssim, "botao")}
                </div>
            }
            .into_any();
            (conteudo, acoes)
        }
        None => {
            // S6: o campo vazio mostra "–" em cinza; o valor recém-aberto (até o primeiro dígito) sai em cinza.
            let (texto_do_campo, cinza) = campo.aparencia();
            let classe_novo = if cinza {
                "numero-do-painel painel-cinza"
            } else {
                "numero-do-painel"
            };
            let novo = format!("{texto_do_campo} mm");
            // De onde vem o valor (o painel diz em palavras; a folha só mostra pela cor).
            let frase = ct::frase_da_situacao(cota, situacao).map(|texto| {
                view! { <p class="painel-rotulo situacao-da-medida">{texto}</p> }
            });
            // A caixa só aparece quando a cota pode ser travada (aresta de cômodo que se corrige). Travada, a
            // trava fica e o botão é "Destravar". Sem trava possível, nem caixa nem botão.
            let caixa = (cota.trava == Trava::Livre && ct::pode_travar(cota)).then(|| {
                let quando_trava = Rc::clone(quando);
                view! {
                    <label class="painel-check">
                        <input
                            type="checkbox"
                            prop:checked=travar
                            on:change=move |_| quando_trava(Acao::AlternarTravar)
                        />
                        "Travar esta medida"
                    </label>
                }
            });
            let conteudo = view! {
                <div class="painel-entrada">
                    {erro}
                    <p class="painel-atual">{"Medida atual: "}<strong class="numero-do-painel">{atual}</strong></p>
                    {frase}
                    <p class="painel-novo">{"Nova medida: "}<strong class=classe_novo>{novo}</strong></p>
                    {caixa}
                    {teclado(quando)}
                </div>
            }
            .into_any();
            let destravar = (cota.trava == Trava::Travada)
                .then(|| botao(quando, "Destravar", Acao::Travar(false), "botao secundario"));
            let acoes = view! {
                <div class="painel-acoes">
                    {destravar}
                    {botao(quando, "Cancelar", Acao::Fechar, "botao secundario")}
                    {botao(quando, "Aplicar", Acao::Aplicar, "botao")}
                </div>
            }
            .into_any();
            (conteudo, acoes)
        }
    }
}

/// O título, o conteúdo e as ações de uma porta, janela ou vão.
fn abertura_partes(
    quando: &Quando,
    tipo: TipoAbertura,
    campos: &[CampoDeValor],
    ativo: usize,
    erro: Option<String>,
    a_conferir: bool,
) -> (&'static str, AnyView, AnyView) {
    let (titulo, porta, janela, apagar) = match tipo {
        TipoAbertura::Porta => ("Porta", true, false, "Apagar porta"),
        TipoAbertura::Janela => ("Janela", false, true, "Apagar janela"),
        _ => ("Vão", false, false, "Apagar vão"),
    };
    let nomes: &[&str] = if janela {
        &["Largura", "Altura", "Peitoril"]
    } else {
        &["Largura", "Altura"]
    };
    let linhas: Vec<AnyView> = nomes
        .iter()
        .enumerate()
        .map(|(i, nome)| {
            let texto = campos.get(i).map(|c| c.texto().to_owned()).unwrap_or_default();
            let classe = if i == ativo { "campo-medida ativo" } else { "campo-medida" };
            let quando = Rc::clone(quando);
            view! {
                <button type="button" class=classe aria-pressed=if i == ativo { "true" } else { "false" }
                    on:click=move |_| quando(Acao::Campo(i))>
                    <span>{format!("{nome} (mm)")}</span>
                    <strong>{texto}</strong>
                </button>
            }
            .into_any()
        })
        .collect();
    // Com erro, a frase não aparece: o painel não cresce duas linhas.
    let frase = (a_conferir && erro.is_none())
        .then(|| view! { <p class="painel-frase">{ct::FRASE_A_CONFERIR}</p> });
    let erro = erro.map(|texto| view! { <p class="painel-erro" role="alert">{texto}</p> });
    let trocar = porta.then(|| {
        view! {
            <div class="painel-acoes">
                {botao(quando, "Trocar dobradiça", Acao::TrocarDobradica, "botao secundario")}
                {botao(quando, "Abrir para o outro lado", Acao::OutroLado, "botao secundario")}
            </div>
        }
    });
    let conteudo = view! {
        {erro}
        <div class="campos-medida">{linhas}</div>
        {frase}
        <div class="teclado-compacto">{teclado(quando)}</div>
        {trocar}
    }
    .into_any();
    let acoes = view! {
        <div class="painel-acoes">
            {botao(quando, apagar, Acao::Apagar, "botao secundario")}
            {botao(quando, "Fechar", Acao::Fechar, "botao secundario")}
            {botao(quando, "Aplicar", Acao::Aplicar, "botao")}
        </div>
    }
    .into_any();
    (titulo, conteudo, acoes)
}

/// O painel da parede. Com `detalhar` (a parede tem face de frente), "Detalhar parede" é o primeiro botão do
/// rodapé, e "Apagar parede" passa a secundário. `vista` é a segunda linha (o título da vista).
fn parede_partes(
    quando: &Quando,
    espessura: f64,
    detalhar: bool,
    vista: Option<String>,
) -> (AnyView, AnyView) {
    let conteudo = view! {
        <p class="painel-frase">{ct::frase_da_espessura(espessura)}</p>
        {vista.map(|titulo| view! { <p class="painel-frase">{titulo}</p> })}
    }
    .into_any();
    let acoes = if detalhar {
        view! {
            <div class="painel-acoes">
                {botao(quando, "Detalhar parede", Acao::DetalharParede, "botao")}
                {botao(quando, "Apagar parede", Acao::Apagar, "botao secundario")}
                {botao(quando, "Fechar", Acao::Fechar, "botao secundario")}
            </div>
        }
        .into_any()
    } else {
        view! {
            <div class="painel-acoes">
                {botao(quando, "Apagar parede", Acao::Apagar, "botao")}
                {botao(quando, "Fechar", Acao::Fechar, "botao secundario")}
            </div>
        }
        .into_any()
    };
    (conteudo, acoes)
}

fn apagar_partes(quando: &Quando, frases: &[String], com_era_parede: bool) -> (AnyView, AnyView) {
    let frases: Vec<AnyView> = frases
        .iter()
        .map(|f| view! { <p class="painel-frase">{f.clone()}</p> }.into_any())
        .collect();
    let conteudo = frases.collect_view().into_any();
    // Com o gesto da caneta, "Era parede" cria as paredes com o mesmo traço (nada foi apagado ainda).
    let era_parede =
        com_era_parede.then(|| botao(quando, "Era parede", Acao::EraParede, "botao secundario"));
    let acoes = view! {
        <div class="painel-acoes">
            {botao(quando, "Cancelar", Acao::Fechar, "botao secundario")}
            {era_parede}
            {botao(quando, "Apagar", Acao::ConfirmarApagar, "botao botao-perigo")}
        </div>
    }
    .into_any();
    (conteudo, acoes)
}

/// A ajuda "Como desenhar": uma linha por gesto, com o desenho (64 x 40 px, SVG) e a frase.
fn ajuda_partes(quando: &Quando) -> (AnyView, AnyView) {
    let linhas: Vec<AnyView> = ct::LINHAS_DA_AJUDA
        .iter()
        .map(|linha| {
            let (guia, gesto) = ct::caminhos_do_desenho(linha.desenho);
            view! {
                <div class="ajuda-linha">
                    <svg class="ajuda-desenho" viewBox="0 0 64 40" width="64" height="40" aria-hidden="true">
                        <path class="ajuda-guia" d=guia />
                        <path class="ajuda-gesto" d=gesto />
                    </svg>
                    <p class="painel-frase">{linha.texto}</p>
                </div>
            }
            .into_any()
        })
        .collect();
    let conteudo = view! { <div class="ajuda-lista">{linhas}</div> }.into_any();
    let acoes = view! {
        <div class="painel-acoes">
            {botao(quando, "Fechar", Acao::Fechar, "botao secundario")}
        </div>
    }
    .into_any();
    (conteudo, acoes)
}

/// O painel da espessura da parede nova: as espessuras da barra. Tocar numa grava e o painel continua aberto.
fn espessura_partes(quando: &Quando, espessura: f64) -> (AnyView, AnyView) {
    let espessuras: Vec<AnyView> = crate::tela::folha::ESPESSURAS
        .iter()
        .map(|e| {
            let e = *e;
            let quando = Rc::clone(quando);
            let pressionado = if e == espessura { "true" } else { "false" };
            view! {
                <button type="button" class="escolha" aria-pressed=pressionado
                    on:click=move |_| quando(Acao::Espessura(e))>
                    {ct::texto_do_valor(e, false)}
                </button>
            }
            .into_any()
        })
        .collect();
    let conteudo = view! { <div class="escolhas">{espessuras}</div> }.into_any();
    let acoes = view! {
        <div class="painel-acoes">
            {botao(quando, "Fechar", Acao::Fechar, "botao secundario")}
        </div>
    }
    .into_any();
    (conteudo, acoes)
}

/// O painel da altura da parede nova: "A do nível" primeiro, depois as alturas da barra. Tocar numa grava e o
/// painel continua aberto.
fn altura_partes(quando: &Quando, altura: Option<f64>) -> (AnyView, AnyView) {
    let mut alturas: Vec<AnyView> = Vec::new();
    for opcao in std::iter::once(None).chain(ct::ALTURAS_DA_PAREDE_NOVA.iter().map(|h| Some(*h))) {
        let quando = Rc::clone(quando);
        let rotulo = match opcao {
            Some(h) => ct::texto_do_valor(h, false),
            None => "A do nível".to_owned(),
        };
        let pressionado = if opcao == altura { "true" } else { "false" };
        alturas.push(
            view! {
                <button type="button" class="escolha" aria-pressed=pressionado
                    on:click=move |_| quando(Acao::Altura(opcao))>
                    {rotulo}
                </button>
            }
            .into_any(),
        );
    }
    let conteudo = view! { <div class="escolhas">{alturas}</div> }.into_any();
    let acoes = view! {
        <div class="painel-acoes">
            {botao(quando, "Fechar", Acao::Fechar, "botao secundario")}
        </div>
    }
    .into_any();
    (conteudo, acoes)
}

/// O ícone de cada ferramenta da barra do celular.
fn icone_da_ferramenta(f: Ferramenta) -> Icone {
    match f {
        Ferramenta::Selecionar => Icone::Selecionar,
        Ferramenta::Parede => Icone::Parede,
        Ferramenta::Porta => Icone::Porta,
        Ferramenta::Janela => Icone::Janela,
        Ferramenta::Vao => Icone::Vao,
        Ferramenta::Apagar => Icone::Apagar,
    }
}

/// A ferramenta da barra (um botão ligado por vez, `role="radiogroup"`). `com_icone`: o ícone antes do texto (a barra
/// do celular); a barra de sempre passa `false`.
pub(super) fn barra_de_ferramentas(
    ferramenta: RwSignal<Ferramenta>,
    escolher: Rc<dyn Fn(Ferramenta)>,
    com_icone: bool,
) -> AnyView {
    let botoes: Vec<AnyView> = Ferramenta::TODAS
        .iter()
        .map(|f| {
            let f = *f;
            let escolher = Rc::clone(&escolher);
            view! {
                <button
                    type="button"
                    class="botao secundario ferramenta"
                    role="radio"
                    aria-checked=move || if ferramenta.get() == f { "true" } else { "false" }
                    on:click=move |_| escolher(f)
                >
                    {com_icone.then(|| icone(icone_da_ferramenta(f)))}
                    {f.rotulo()}
                </button>
            }
            .into_any()
        })
        .collect();
    view! { <div class="ferramentas" role="radiogroup" aria-label="Ferramenta">{botoes}</div> }
        .into_any()
}

/// Os dois botões da parede nova, na barra, na ordem espessura e altura (ficam no lugar do antigo botão
/// "Parede 150 × 2700"). `aberto` é o painel que está na folha: cada botão fica pressionado com o seu.
pub(super) fn botoes_da_parede_nova(
    quando: &Quando,
    aberto: Option<&Painel>,
    espessura: f64,
    altura: Option<f64>,
) -> AnyView {
    let pressionado = |ligado: bool| if ligado { "true" } else { "false" };
    let quando_espessura = Rc::clone(quando);
    let quando_altura = Rc::clone(quando);
    // O nome em cima e o valor embaixo (CSS `.botao-medida`): a barra cabe numa linha no iPad deitado.
    let valor_da_altura = match altura {
        Some(h) => format!("{} mm", ct::texto_do_valor(h, false)),
        None => "do nível".to_owned(),
    };
    view! {
        <button
            type="button"
            class="botao secundario botao-medida"
            aria-label=ct::rotulo_da_espessura_nova(espessura)
            aria-pressed=pressionado(matches!(aberto, Some(Painel::EspessuraNova)))
            on:click=move |_| quando_espessura(Acao::AbrirEspessuraNova)
        >
            <span class="medida-nome">"Espessura"</span>
            <span class="medida-valor">{format!("{} mm", ct::texto_do_valor(espessura, false))}</span>
        </button>
        <button
            type="button"
            class="botao secundario botao-medida"
            aria-label=ct::rotulo_da_altura_nova(altura)
            aria-pressed=pressionado(matches!(aberto, Some(Painel::AlturaNova)))
            on:click=move |_| quando_altura(Acao::AbrirAlturaNova)
        >
            <span class="medida-nome">"Altura"</span>
            <span class="medida-valor">{valor_da_altura}</span>
        </button>
    }
    .into_any()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn campo_vazio_e_o_valor_recem_aberto_saem_em_cinza() {
        let mut campo = crate::croqui_tela::CampoDeValor::com_valor(3250.0);
        assert_eq!(campo.aparencia(), ("3250", true));
        campo.tecla(crate::croqui_tela::TeclaDoValor::Digito(4));
        assert_eq!(campo.aparencia(), ("4", false));
        campo.tecla(crate::croqui_tela::TeclaDoValor::Limpar);
        assert_eq!(campo.aparencia(), ("–", true));
    }

    #[test]
    fn tem_digitado_so_depois_de_mexer_no_campo() {
        let aberta = || Painel::Abertura {
            rev: 1,
            id: Id::<Abertura>::novo(),
            tipo: TipoAbertura::Porta,
            campos: vec![crate::croqui_tela::CampoDeValor::com_valor(900.0)],
            ativo: 0,
            erro: None,
            a_conferir: false,
        };
        let mut painel = aberta();
        assert!(!painel.tem_digitado());
        let campo = painel.campo_ativo_mut().expect("campo");
        campo.tecla(crate::croqui_tela::TeclaDoValor::Digito(3));
        assert!(painel.tem_digitado());
        let mut so_apagou = aberta();
        let campo = so_apagou.campo_ativo_mut().expect("campo");
        campo.tecla(crate::croqui_tela::TeclaDoValor::Apagar);
        assert!(so_apagou.tem_digitado());
    }

    #[test]
    fn conferir_diz_medida_travada_e_a_travada_diz_atual() {
        assert_eq!(rotulo_sem_edicao(Trava::Conferir), "Medida travada: ");
        assert_eq!(rotulo_sem_edicao(Trava::Travada), "Medida atual: ");
    }
}
