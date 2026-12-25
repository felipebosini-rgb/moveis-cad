//! O painel "Propriedades do objeto" (PR 8, item 5): a parede ou a abertura selecionada na planta.
//! Aqui só se lê o painel e se escreve nele: a validação, a transação e a marca "A DEFINIR" são do
//! `editor` (`Sessao::editar_parede` e `Sessao::editar_abertura`).

use std::cell::Cell;

use editor::{Item, PropriedadesDaAbertura, PropriedadesDaParede, Sessao};
use modelo::{Abertura, Fase, Id, LadoPorta, LadoReferencia, SentidoAbertura};

use crate::arquivo_ui::Ctx;
use crate::{Estado, Janela, PropriedadesObjetoUi};
use slint::ComponentHandle;

thread_local! {
    /// O objeto que o painel mostra (para o painel seguir a seleção sem apagar o que se digita).
    static MOSTRADO: Cell<Option<Item>> = const { Cell::new(None) };
}

pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else {
        return;
    };
    let ui = app.global::<PropriedadesObjetoUi>();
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
        _ => ui.set_tipo(0),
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
