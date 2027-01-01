//! O conteúdo da impressão: o texto de item sem móvel e o de móvel a mais reabrem quando o conteúdo
//! muda, e não reabrem por diferença abaixo da décima de milímetro. Dados inventados.

mod comum;

use comum::{Mundo, bloco_em_x, caixa, do_tipo, pose};
use modelo::{
    AlvoDaJustificativa, Id, JustificativaDaPonte, Movel, TipoDeDiferenca, Transformacao,
};
use ponte::Diferenca;

const COTA: f64 = 2800.0;
const ALTO: f64 = COTA + 700.0;

/// A linha de falta do item (alvo item, tipo falta-fazer).
fn falta_do_item(c: &ponte::Conferencia, item: modelo::Id<modelo::ItemDaPonte>) -> Diferenca {
    do_tipo(c, TipoDeDiferenca::FaltaFazer)
        .into_iter()
        .find(|d| d.alvo == AlvoDaJustificativa::Item { item })
        .cloned()
        .expect("falta do item")
}

#[test]
fn falta_do_item_reabre_quando_o_item_ganha_outro_bloco() {
    // O item tem só o bloco 0, e não tem móvel: a falta sai com o alvo item.
    let mut m = Mundo::novo(COTA);
    let r = m.remessa(
        &[
            bloco_em_x(0.0, 900.0, COTA, ALTO),
            bloco_em_x(900.0, 1800.0, COTA, ALTO),
        ],
        Some(Transformacao::identidade()),
        true,
        None,
    );
    let item = m.item(&[(r, 0)], &[]);
    let alvo = AlvoDaJustificativa::Item { item };
    let antes = m.conferir(1.0).unwrap();
    let falta = falta_do_item(&antes, item);
    let j = m.justificar(
        alvo,
        TipoDeDiferenca::FaltaFazer,
        &falta.impressao,
        "2026-12-31",
    );
    let coberta = m.conferir(1.0).unwrap();
    assert_eq!(falta_do_item(&coberta, item).justificativa, Some(j));

    // Ganha o bloco 1: o texto muda, a justificativa antiga reabre (sem ser apagada).
    m.trocar_blocos(item, &[(r, 0), (r, 1)]);
    let depois = m.conferir(1.0).unwrap();
    let nova = falta_do_item(&depois, item);
    assert_eq!(nova.justificativa, Some(j));
    assert!(nova.mudou_depois_da_justificativa);
    assert_ne!(nova.impressao, falta.impressao);
}

/// Uma remessa com um item que leva o móvel A (600 por 1000 por 700, coberto pelo bloco) e um
/// móvel de 600 sem item, que sai como a mais. Devolve o móvel a mais.
fn cenario_com_a_mais(m: &mut Mundo) -> Id<Movel> {
    let a = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(600.0, 1000.0, 700.0));
    let r = m.remessa(
        &[bloco_em_x(0.0, 600.0, COTA, ALTO)],
        Some(Transformacao::identidade()),
        true,
        None,
    );
    m.item(&[(r, 0)], &[a]);
    m.movel(
        "Sobra",
        pose(0.0, 2000.0, 0.0),
        &caixa(600.0, 1000.0, 700.0),
    )
}

/// A linha a mais do móvel, se houver.
fn a_mais_do(c: &ponte::Conferencia, movel: Id<Movel>) -> Diferenca {
    do_tipo(c, TipoDeDiferenca::AMais)
        .into_iter()
        .find(|d| d.alvo == AlvoDaJustificativa::Movel { movel })
        .cloned()
        .expect("a mais do móvel")
}

/// Justifica a linha a mais do móvel com a impressão atual dela.
fn justificar_a_mais(m: &mut Mundo, movel: Id<Movel>) -> Id<JustificativaDaPonte> {
    let antes = m.conferir(1.0).unwrap();
    let linha = a_mais_do(&antes, movel);
    m.justificar(
        AlvoDaJustificativa::Movel { movel },
        TipoDeDiferenca::AMais,
        &linha.impressao,
        "2026-12-31",
    )
}

#[test]
fn movel_a_mais_de_600_para_2400_reabre() {
    let mut m = Mundo::novo(COTA);
    let sobra = cenario_com_a_mais(&mut m);
    let j = justificar_a_mais(&mut m, sobra);
    let chapa = m.chapas(sobra)[0];
    m.mudar_comprimento(chapa, 2400.0);
    let depois = m.conferir(1.0).unwrap();
    let nova = a_mais_do(&depois, sobra);
    assert_eq!(nova.justificativa, Some(j));
    assert!(nova.mudou_depois_da_justificativa);
}

#[test]
fn movel_a_mais_de_600_para_600_01_nao_reabre() {
    let mut m = Mundo::novo(COTA);
    let sobra = cenario_com_a_mais(&mut m);
    let j = justificar_a_mais(&mut m, sobra);
    let chapa = m.chapas(sobra)[0];
    m.mudar_comprimento(chapa, 600.01);
    let depois = m.conferir(1.0).unwrap();
    let igual = a_mais_do(&depois, sobra);
    assert_eq!(igual.justificativa, Some(j));
    assert!(!igual.mudou_depois_da_justificativa);
}
