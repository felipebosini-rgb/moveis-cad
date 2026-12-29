//! O painel "Propriedades do objeto" (PR 8, item 5): a parede, a abertura ou o ponto de instalação
//! selecionado na planta. Aqui só se lê o painel e se escreve nele: a validação, a transação e a
//! marca "A DEFINIR" são do `editor` (`Sessao::editar_parede`, `Sessao::editar_abertura` e
//! `Sessao::aplicar_propriedades_do_ponto`). Os números do ponto são lidos com `ler_posicao`; campo
//! que não foi tocado mantém o valor gravado, mesmo com decimais que o painel arredonda.

use std::cell::Cell;

use crate::planta_ui::EstadoDaPlanta;
use editor::planta::ponto_tecnico::TIPOS_DE_PONTO;
use editor::planta::{Ferramenta2D, Verbo};
use editor::{InstalacoesNaPlanta, ler_letras, ler_potencia, letras_do_tipo, tipo_tem_potencia};
use editor::{
    Item, LugarDoPonto, PropriedadesDaAbertura, PropriedadesDaParede, PropriedadesDoPonto, Sessao,
    ler_posicao,
};
use modelo::{
    Abertura, ApoioDoPonto, Comodo, Fase, Id, LadoPorta, LadoReferencia, Ponto, SentidoAbertura,
    TipoDePonto,
};

use crate::arquivo_ui::Ctx;
use crate::obra_ui::mm_em_texto;
use crate::{Estado, Janela, PropriedadesObjetoUi};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

thread_local! {
    /// O objeto que o painel mostra (para o painel seguir a seleção sem apagar o que se digita).
    static MOSTRADO: Cell<Option<Item>> = const { Cell::new(None) };
}

pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else {
        return;
    };
    let ui = app.global::<PropriedadesObjetoUi>();
    preencher_tipos_do_ponto(&app);
    {
        let ctx = ctx.clone();
        ui.on_aplicar_ponto(move || {
            ctx.com_estado_e_janela(|app, e| {
                let resultado = match selecionado(&e.projeto.sessao) {
                    Some(Item::Ponto(p)) => match e.projeto.sessao.propriedades_do_ponto(p) {
                        Some(gravado) => ler_ponto(app, &gravado)
                            .and_then(|v| e.projeto.sessao.aplicar_propriedades_do_ponto(p, v)),
                        None => Err("Esse ponto não existe mais.".to_owned()),
                    },
                    _ => Err("Selecione um ponto de instalação na planta.".to_owned()),
                };
                concluir(app, e, resultado);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_comanda_ponto(move || {
            ctx.com_estado_e_janela(comecar_comanda_do_ponto);
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_abrir(move || {
            ctx.com_estado_e_janela(|app, e| {
                let ui = app.global::<PropriedadesObjetoUi>();
                ui.set_aviso("".into());
                espelhar(app, &e.projeto.sessao);
                ui.set_aberto(true);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_fechar(move || {
            ctx.com_estado_e_janela(|app, _| {
                app.global::<PropriedadesObjetoUi>().set_aberto(false);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_aplicar_parede(move || {
            ctx.com_estado_e_janela(|app, e| {
                let resultado = match selecionado(&e.projeto.sessao) {
                    Some(Item::Parede(p)) => {
                        ler_parede(app).and_then(|v| e.projeto.sessao.editar_parede(p, v))
                    }
                    _ => Err("Selecione uma parede na planta.".to_owned()),
                };
                concluir(app, e, resultado);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_aplicar_abertura(move || {
            ctx.com_estado_e_janela(|app, e| {
                let resultado = match selecionado(&e.projeto.sessao) {
                    Some(Item::Abertura(a)) => {
                        ler_abertura(app).and_then(|v| e.projeto.sessao.editar_abertura(a, v))
                    }
                    _ => Err("Selecione uma abertura na planta.".to_owned()),
                };
                concluir(app, e, resultado);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_confirmar_abertura(move || {
            ctx.com_estado_e_janela(|app, e| {
                let resultado = match selecionado(&e.projeto.sessao) {
                    Some(Item::Abertura(a)) => confirmar_valores_da_abertura(app, e, a),
                    _ => Err("Selecione uma abertura na planta.".to_owned()),
                };
                concluir(app, e, resultado);
            });
        });
    }
}

/// Confirma, sem mudar valor, a altura e o peitoril "A DEFINIR" da abertura. Se algum campo do
/// painel difere do gravado (ou não é número), não confirma: a medida nova tem de ir por Aplicar.
fn confirmar_valores_da_abertura(
    app: &Janela,
    e: &mut Estado,
    a: Id<Abertura>,
) -> Result<(), String> {
    let lido = ler_abertura(app);
    let gravado = e.projeto.sessao.propriedades_da_abertura(a);
    if mudou_no_painel(lido.as_ref(), gravado.as_ref()) {
        return Err("Há mudança não aplicada. Use Aplicar para gravá-la.".to_owned());
    }
    let campos = e.projeto.sessao.campos_a_definir_da_abertura(a);
    e.projeto.sessao.confirmar_campos_da_abertura(a, campos)
}

/// Se o painel mudou a abertura em relação ao gravado. Texto que não é número (`Err`) conta como
/// mudança, e também a abertura que não existe mais (`gravado` `None`): nesses casos Confirmar não grava.
fn mudou_no_painel<E>(
    lido: Result<&PropriedadesDaAbertura, E>,
    gravado: Option<&PropriedadesDaAbertura>,
) -> bool {
    match (lido, gravado) {
        (Ok(lido), Some(gravado)) => gravado != lido,
        _ => true,
    }
}

/// Preenche o painel com o objeto selecionado (um só: parede ou abertura). Com outra seleção, o
/// painel só diz que é preciso selecionar uma parede ou uma abertura.
pub fn espelhar(app: &Janela, sessao: &Sessao) {
    let ui = app.global::<PropriedadesObjetoUi>();
    MOSTRADO.set(selecionado(sessao));
    // As marcas "A DEFINIR" dos campos: o valor provisório mostrado é o que o modelo tem.
    ui.set_altura_parede_a_definir(false);
    ui.set_altura_abertura_a_definir(false);
    ui.set_peitoril_a_definir(false);
    match selecionado(sessao) {
        Some(Item::Parede(p)) => match sessao.propriedades_da_parede(p) {
            Some(v) => {
                ui.set_tipo(1);
                ui.set_espessura(numero_para_texto(v.espessura).into());
                ui.set_altura_parede(numero_para_texto(v.altura).into());
                ui.set_lado(indice_do_lado(v.lado_referencia));
                ui.set_fase(indice_da_fase(v.fase));
                ui.set_altura_parede_a_definir(sessao.campos_a_definir_da_parede(p).altura);
            }
            None => ui.set_tipo(0),
        },
        Some(Item::Abertura(a)) => match sessao.propriedades_da_abertura(a) {
            Some(v) => {
                ui.set_tipo(2);
                ui.set_largura(numero_para_texto(v.largura).into());
                ui.set_altura_abertura(numero_para_texto(v.altura).into());
                ui.set_peitoril(numero_para_texto(v.peitoril).into());
                ui.set_posicao(numero_para_texto(v.posicao).into());
                ui.set_sentido(indice_do_sentido(v.sentido));
                let marcas = sessao.campos_a_definir_da_abertura(a);
                ui.set_altura_abertura_a_definir(marcas.altura);
                ui.set_peitoril_a_definir(marcas.peitoril);
            }
            None => ui.set_tipo(0),
        },
        Some(Item::Ponto(p)) => match sessao.propriedades_do_ponto(p) {
            Some(v) => {
                ui.set_tipo(3);
                ui.set_ponto_tipo(indice_do_tipo(v.tipo));
                ui.set_ponto_onde(onde_fica_o_ponto(sessao, p).into());
                ui.set_ponto_na_parede(matches!(v.lugar, LugarDoPonto::NaParede { .. }));
                match v.lugar {
                    LugarDoPonto::NaParede { posicao } => {
                        ui.set_ponto_posicao(mm_em_texto(posicao).into());
                    }
                    LugarDoPonto::NoPiso { x, y } | LugarDoPonto::NoForro { x, y } => {
                        ui.set_ponto_x(mm_em_texto(x).into());
                        ui.set_ponto_y(mm_em_texto(y).into());
                    }
                }
                ui.set_ponto_altura(v.altura.map(mm_em_texto).unwrap_or_default().into());
                ui.set_ponto_circuito(v.circuito.into());
                ui.set_ponto_observacao(v.observacao.into());
                ui.set_ponto_potencia(
                    v.potencia_w
                        .map(|w| w.to_string())
                        .unwrap_or_default()
                        .into(),
                );
                ui.set_ponto_letras(v.comandos.join(", ").into());
                ui.set_ponto_com_comanda(eh_interruptor(v.tipo));
            }
            None => ui.set_tipo(0),
        },
        _ => ui.set_tipo(0),
    }
}

/// O índice do tipo no painel: a posição em `TIPOS_DE_PONTO` (0 se não estiver na lista).
fn indice_do_tipo(tipo: TipoDePonto) -> i32 {
    TIPOS_DE_PONTO.iter().position(|t| *t == tipo).unwrap_or(0) as i32
}

/// O texto "Onde fica" do ponto: "Na parede", "No piso de Sala" ou "No forro de Sala".
fn onde_fica_o_ponto(sessao: &Sessao, ponto: Id<Ponto>) -> String {
    let projeto = sessao.projeto();
    let Some(p) = projeto.pontos().obter(ponto) else {
        return String::new();
    };
    let nome_do_comodo = |comodo: Id<Comodo>| {
        projeto
            .comodos()
            .obter(comodo)
            .map_or("cômodo apagado".to_owned(), |c| c.nome.clone())
    };
    match p.apoio {
        ApoioDoPonto::Parede { .. } => "Na parede".to_owned(),
        ApoioDoPonto::Piso { comodo, .. } => format!("No piso de {}", nome_do_comodo(comodo)),
        ApoioDoPonto::Forro { comodo, .. } => format!("No forro de {}", nome_do_comodo(comodo)),
    }
}

/// Com o painel aberto, muda os valores quando a seleção muda (senão Aplicar gravaria no objeto
/// novo os valores do objeto antigo). Sem mudança de seleção, o que foi digitado fica.
pub fn ao_mudar_selecao(app: &Janela, sessao: &Sessao) {
    if app.global::<PropriedadesObjetoUi>().get_aberto() && selecionado(sessao) != MOSTRADO.get() {
        espelhar(app, sessao);
    }
}

/// O desfecho de Aplicar: certo mantém o painel aberto com os valores gravados; errado mostra o
/// motivo do editor e não muda nada.
fn concluir(app: &Janela, e: &mut Estado, resultado: Result<(), String>) {
    let ui = app.global::<PropriedadesObjetoUi>();
    match resultado {
        Ok(()) => {
            ui.set_aviso("".into());
            espelhar(app, &e.projeto.sessao);
            crate::sincronizar(app, e);
            crate::redesenhar(app, e);
        }
        Err(motivo) => ui.set_aviso(motivo.into()),
    }
}

/// O único objeto selecionado, se a seleção tem um só.
fn selecionado(sessao: &Sessao) -> Option<Item> {
    let mut itens = sessao.selecao().itens();
    let primeiro = itens.next()?;
    if itens.next().is_some() {
        return None;
    }
    Some(primeiro)
}

fn ler_parede(app: &Janela) -> Result<PropriedadesDaParede, String> {
    let ui = app.global::<PropriedadesObjetoUi>();
    Ok(PropriedadesDaParede {
        espessura: numero("A espessura", &ui.get_espessura())?,
        altura: numero("A altura", &ui.get_altura_parede())?,
        lado_referencia: lado_do_indice(ui.get_lado()),
        fase: fase_do_indice(ui.get_fase()),
    })
}

fn ler_abertura(app: &Janela) -> Result<PropriedadesDaAbertura, String> {
    let ui = app.global::<PropriedadesObjetoUi>();
    Ok(PropriedadesDaAbertura {
        largura: numero("A largura", &ui.get_largura())?,
        altura: numero("A altura", &ui.get_altura_abertura())?,
        peitoril: numero("O peitoril", &ui.get_peitoril())?,
        posicao: numero("A posição", &ui.get_posicao())?,
        sentido: sentido_do_indice(ui.get_sentido()),
    })
}

/// Lê o painel como os valores do ponto. Campo que não foi tocado (o texto é o que `mm_em_texto` dá
/// para o valor gravado) mantém o valor gravado, com as casas que ele tem.
pub(crate) fn ler_ponto(
    app: &Janela,
    gravado: &PropriedadesDoPonto,
) -> Result<PropriedadesDoPonto, String> {
    let ui = app.global::<PropriedadesObjetoUi>();
    let tipo = usize::try_from(ui.get_ponto_tipo())
        .ok()
        .and_then(|i| TIPOS_DE_PONTO.get(i))
        .copied()
        .ok_or_else(|| "Tipo do ponto não conhecido.".to_owned())?;
    let lugar = match gravado.lugar {
        LugarDoPonto::NaParede { posicao } => LugarDoPonto::NaParede {
            posicao: valor_do_campo(&ui.get_ponto_posicao(), posicao, "Posição do ponto")?,
        },
        LugarDoPonto::NoPiso { x, y } => LugarDoPonto::NoPiso {
            x: valor_do_campo(&ui.get_ponto_x(), x, "Coordenada X")?,
            y: valor_do_campo(&ui.get_ponto_y(), y, "Coordenada Y")?,
        },
        LugarDoPonto::NoForro { x, y } => LugarDoPonto::NoForro {
            x: valor_do_campo(&ui.get_ponto_x(), x, "Coordenada X")?,
            y: valor_do_campo(&ui.get_ponto_y(), y, "Coordenada Y")?,
        },
    };
    Ok(PropriedadesDoPonto {
        tipo,
        lugar,
        altura: altura_do_campo(&ui.get_ponto_altura(), gravado.altura)?,
        circuito: ui.get_ponto_circuito().to_string(),
        observacao: ui.get_ponto_observacao().to_string(),
        potencia_w: potencia_do_campo(&ui.get_ponto_potencia(), gravado.potencia_w, tipo)?,
        comandos: letras_do_campo(&ui.get_ponto_letras(), &gravado.comandos, tipo)?,
    })
}

/// As listas da caixa de tipo e as que dizem, por tipo, se a linha de potência e a de letras aparecem.
pub(crate) fn preencher_tipos_do_ponto(app: &Janela) {
    let ui = app.global::<PropriedadesObjetoUi>();
    ui.set_ponto_tipos(ModelRc::new(VecModel::from(
        TIPOS_DE_PONTO
            .iter()
            .map(|t| SharedString::from(t.nome()))
            .collect::<Vec<_>>(),
    )));
    ui.set_ponto_tipos_com_potencia(ModelRc::new(VecModel::from(
        TIPOS_DE_PONTO
            .iter()
            .map(|t| tipo_tem_potencia(*t))
            .collect::<Vec<bool>>(),
    )));
    ui.set_ponto_tipos_letras(ModelRc::new(VecModel::from(
        TIPOS_DE_PONTO
            .iter()
            .map(|t| letras_do_tipo(*t) as i32)
            .collect::<Vec<i32>>(),
    )));
}

/// O interruptor é o tipo que liga as luzes às teclas pela Comanda.
fn eh_interruptor(tipo: TipoDePonto) -> bool {
    matches!(
        tipo,
        TipoDePonto::Interruptor | TipoDePonto::InterruptorParalelo
    )
}

/// A potência do ponto, em W. Linha escondida (o tipo da caixa não tem potência) e texto igual ao
/// gravado mantêm o valor gravado.
fn potencia_do_campo(
    texto: &str,
    gravado: Option<u32>,
    tipo: TipoDePonto,
) -> Result<Option<u32>, String> {
    let gravado_texto = gravado.map(|w| w.to_string()).unwrap_or_default();
    if !tipo_tem_potencia(tipo) || texto.trim() == gravado_texto {
        return Ok(gravado);
    }
    ler_potencia(texto)
}

/// As letras de comando do ponto. Linha escondida (o tipo da caixa não tem letra) e texto igual ao
/// gravado mantêm o gravado, mesmo que passem do limite do tipo novo (o `editor` corta ao gravar); o
/// resto passa por `ler_letras`.
fn letras_do_campo(
    texto: &str,
    gravado: &[String],
    tipo: TipoDePonto,
) -> Result<Vec<String>, String> {
    let quantas = letras_do_tipo(tipo);
    if quantas == 0 || texto.trim() == gravado.join(", ") {
        return Ok(gravado.to_vec());
    }
    ler_letras(texto, quantas)
}

/// Se o painel do ponto tem mudança não aplicada: a mesma conta do aviso de "Aplicar" da abertura (Err ou
/// falta de gravado contam como mudança).
fn mudou_no_ponto<E>(
    lido: Result<&PropriedadesDoPonto, E>,
    gravado: Option<&PropriedadesDoPonto>,
) -> bool {
    match (lido, gravado) {
        (Ok(lido), Some(gravado)) => gravado != lido,
        _ => true,
    }
}

/// Se o ponto selecionado tem mudança não aplicada no painel (a mesma conta do aviso de "Aplicar").
pub(crate) fn ponto_com_mudanca_nao_aplicada(app: &Janela, sessao: &Sessao) -> bool {
    match selecionado(sessao) {
        Some(Item::Ponto(p)) => match sessao.propriedades_do_ponto(p) {
            Some(gravado) => mudou_no_ponto(ler_ponto(app, &gravado).as_ref(), Some(&gravado)),
            None => false,
        },
        _ => false,
    }
}

/// O que o botão "Comanda..." faz: recusar (mudança não aplicada, e nada muda), ir para a aba Planta antes
/// (a planta não está visível) ou começar a Comanda. Só olha; quem executa é `comecar_comanda_do_ponto`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PassoDoBotaoComanda {
    Recusar,
    IrParaPlanta,
    Comecar,
}

pub(crate) fn passo_do_botao_comanda(
    mudanca_nao_aplicada: bool,
    abas: &editor::AreaDeVistas,
) -> PassoDoBotaoComanda {
    if mudanca_nao_aplicada {
        PassoDoBotaoComanda::Recusar
    } else if !abas.dividida() && abas.ativa() != editor::Aba::Planta {
        PassoDoBotaoComanda::IrParaPlanta
    } else {
        PassoDoBotaoComanda::Comecar
    }
}

/// A parte da sessão: põe a planta em Luz (se não está), aciona a Comanda e, se ela não começou (por
/// exemplo, somente leitura), devolve o seletor de instalações ao que era. O motivo fica na linha de comando.
pub(crate) fn comecar_comanda_na_sessao(sessao: &mut Sessao, planta: &mut EstadoDaPlanta) {
    let antes = sessao.planta().instalacoes(sessao.projeto());
    if antes != InstalacoesNaPlanta::Luz {
        sessao.planta_com(|p, m| p.mostrar_instalacoes(m, InstalacoesNaPlanta::Luz));
    }
    planta.acionar(sessao, Ferramenta2D::Comanda);
    if sessao.planta().comando_ativo() != Some(Verbo::Comanda) {
        sessao.planta_com(|p, m| p.mostrar_instalacoes(m, antes));
    }
}

/// O botão "Comanda...": conforme `passo_do_botao_comanda`. Recusar só mostra o aviso do painel (a aba não
/// muda); ir para a planta usa a troca de aba da janela (que mantém a tela e a sessão de acordo).
pub(crate) fn comecar_comanda_do_ponto(app: &Janela, e: &mut Estado) {
    let mudanca = ponto_com_mudanca_nao_aplicada(app, &e.projeto.sessao);
    match passo_do_botao_comanda(mudanca, e.projeto.sessao.abas()) {
        PassoDoBotaoComanda::Recusar => {
            app.global::<PropriedadesObjetoUi>()
                .set_aviso("Há mudança não aplicada. Use Aplicar para gravá-la.".into());
            return;
        }
        PassoDoBotaoComanda::IrParaPlanta => {
            app.global::<PropriedadesObjetoUi>().set_aberto(false);
            crate::trocar_de_aba(app, e, editor::Aba::Planta);
        }
        PassoDoBotaoComanda::Comecar => {
            app.global::<PropriedadesObjetoUi>().set_aberto(false);
        }
    }
    comecar_comanda_na_sessao(&mut e.projeto.sessao, &mut e.planta);
    app.invoke_focar_linha_da_planta();
    crate::depois_da_planta(app, e);
}

/// O valor de um campo de milímetros. Texto igual ao que `mm_em_texto` dá para o valor gravado é o
/// campo sem toque: vale o valor gravado, com todas as casas dele.
fn valor_do_campo(texto: &str, gravado: f64, campo: &str) -> Result<f64, String> {
    let texto = texto.trim();
    if texto == mm_em_texto(gravado) {
        return Ok(gravado);
    }
    ler_posicao(texto).map_err(|erro| format!("{campo}: {erro}"))
}

/// A altura do ponto, em mm. Vazio é `None` (A DEFINIR); o texto que não foi tocado vale o gravado.
fn altura_do_campo(texto: &str, gravado: Option<f64>) -> Result<Option<f64>, String> {
    let texto = texto.trim();
    if texto.is_empty() {
        return Ok(None);
    }
    if let Some(g) = gravado
        && texto == mm_em_texto(g)
    {
        return Ok(Some(g));
    }
    ler_posicao(texto)
        .map(Some)
        .map_err(|erro| format!("Altura do ponto: {erro}"))
}

/// Lê um número digitado (vírgula ou ponto decimal). Texto que não é número vira mensagem.
fn numero(campo: &str, texto: &str) -> Result<f64, String> {
    texto
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .map_err(|_| format!("{campo} precisa ser um número."))
}

/// O número como o painel o mostra (sem zeros à direita).
fn numero_para_texto(valor: f64) -> String {
    format!("{valor}")
}

/// Índices do painel: 0 esquerdo, 1 centro, 2 direito.
fn lado_do_indice(i: i32) -> LadoReferencia {
    match i {
        0 => LadoReferencia::Esquerdo,
        2 => LadoReferencia::Direito,
        _ => LadoReferencia::Centro,
    }
}

fn indice_do_lado(lado: LadoReferencia) -> i32 {
    match lado {
        LadoReferencia::Esquerdo => 0,
        LadoReferencia::Centro => 1,
        LadoReferencia::Direito => 2,
    }
}

/// Índices do painel: 0 existente, 1 demolir, 2 construir.
fn fase_do_indice(i: i32) -> Fase {
    match i {
        1 => Fase::Demolir,
        2 => Fase::Construir,
        _ => Fase::Existente,
    }
}

fn indice_da_fase(fase: Fase) -> i32 {
    match fase {
        Fase::Existente => 0,
        Fase::Demolir => 1,
        Fase::Construir => 2,
    }
}

/// Índices do painel: 0 sem sentido; 1 a 4: dobradiça à esquerda ou à direita, abre para o lado
/// de referência ou contra ele.
fn sentido_do_indice(i: i32) -> Option<SentidoAbertura> {
    let (dobradica, abre_para_referencia) = match i {
        1 => (LadoPorta::Esquerda, true),
        2 => (LadoPorta::Esquerda, false),
        3 => (LadoPorta::Direita, true),
        4 => (LadoPorta::Direita, false),
        _ => return None,
    };
    Some(SentidoAbertura {
        dobradica,
        abre_para_referencia,
    })
}

fn indice_do_sentido(sentido: Option<SentidoAbertura>) -> i32 {
    match sentido {
        None => 0,
        Some(s) => match (s.dobradica, s.abre_para_referencia) {
            (LadoPorta::Esquerda, true) => 1,
            (LadoPorta::Esquerda, false) => 2,
            (LadoPorta::Direita, true) => 3,
            (LadoPorta::Direita, false) => 4,
        },
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn numero_aceita_virgula_e_ponto_e_recusa_texto() {
        assert_eq!(numero("A altura", " 2,5 "), Ok(2.5));
        assert_eq!(numero("A altura", "2700"), Ok(2700.0));
        assert_eq!(
            numero("A altura", "dois"),
            Err("A altura precisa ser um número.".to_owned())
        );
        assert!(numero("A altura", "").is_err());
    }

    fn abertura_de_teste(largura: f64) -> PropriedadesDaAbertura {
        PropriedadesDaAbertura {
            largura,
            altura: 2100.0,
            peitoril: 0.0,
            posicao: 1500.0,
            sentido: None,
        }
    }

    #[test]
    fn painel_igual_ao_gravado_nao_conta_como_mudanca() {
        let gravado = abertura_de_teste(800.0);
        assert!(!mudou_no_painel(
            Ok::<_, String>(&abertura_de_teste(800.0)),
            Some(&gravado)
        ));
    }

    #[test]
    fn painel_com_medida_diferente_do_gravado_conta_como_mudanca() {
        let gravado = abertura_de_teste(800.0);
        assert!(mudou_no_painel(
            Ok::<_, String>(&abertura_de_teste(790.0)),
            Some(&gravado)
        ));
    }

    #[test]
    fn texto_que_nao_e_numero_conta_como_mudanca() {
        let gravado = abertura_de_teste(800.0);
        assert!(mudou_no_painel(
            Err::<&PropriedadesDaAbertura, _>("A largura precisa ser um número."),
            Some(&gravado)
        ));
    }

    #[test]
    fn abertura_que_sumiu_conta_como_mudanca() {
        assert!(mudou_no_painel(
            Ok::<_, String>(&abertura_de_teste(800.0)),
            None
        ));
    }

    #[test]
    fn campo_sem_toque_vale_o_gravado_com_decimais() {
        assert_eq!(valor_do_campo("1234,6", 1234.56, "Posição"), Ok(1234.56));
        assert_eq!(valor_do_campo("1,10 m", 0.0, "Posição"), Ok(1100.0));
        assert!(valor_do_campo("abc", 0.0, "Posição").is_err());
    }

    #[test]
    fn altura_vazia_e_none_e_sem_toque_vale_o_gravado() {
        assert_eq!(altura_do_campo("", None), Ok(None));
        assert_eq!(altura_do_campo("", Some(900.0)), Ok(None));
        assert_eq!(altura_do_campo("900,4", Some(900.37)), Ok(Some(900.37)));
        assert_eq!(altura_do_campo("1,10 m", None), Ok(Some(1100.0)));
    }

    #[test]
    fn indices_do_painel_voltam_ao_mesmo_valor() {
        for i in 0..3 {
            assert_eq!(indice_do_lado(lado_do_indice(i)), i);
        }
        for i in 0..3 {
            assert_eq!(indice_da_fase(fase_do_indice(i)), i);
        }
        for i in 0..5 {
            assert_eq!(indice_do_sentido(sentido_do_indice(i)), i);
        }
    }
}
