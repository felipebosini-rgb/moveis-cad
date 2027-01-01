//! As justificativas quando um mesmo alvo tem mais de uma linha do mesmo tipo. Dados inventados.

mod comum;

use comum::{Mundo, bloco_em_x, caixa, do_tipo, pose};
use modelo::{AlvoDaJustificativa, Id, ItemDaPonte, Movel, TipoDeDiferenca, Transformacao};
use ponte::{Conferencia, Diferenca, Valores};

const COTA: f64 = 2800.0;
const ALTO: f64 = COTA + 700.0;

/// Três móveis de 900 de largura: A na origem, B em `b` e C em `c` (mm). Um bloco cobre até o fim
/// do C. O item tem os três móveis e o bloco.
fn cenario(b: f64, c: f64) -> (Mundo, [Id<Movel>; 3], Id<ItemDaPonte>) {
    let mut m = Mundo::novo(COTA);
    let a = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(900.0, 1000.0, 700.0));
    let mb = m.movel("B", pose(0.0, b, 0.0), &caixa(900.0, 1000.0, 700.0));
    let mc = m.movel("C", pose(0.0, c, 0.0), &caixa(900.0, 1000.0, 700.0));
    let r = m.remessa(
        &[bloco_em_x(0.0, c + 900.0, COTA, ALTO)],
        Some(Transformacao::identidade()),
        true,
        None,
    );
    let item = m.item(&[(r, 0)], &[a, mb, mc]);
    (m, [a, mb, mc], item)
}

/// Move o móvel para `x` (mm), mantendo a pose de giro zero.
fn mover(m: &mut Mundo, movel: Id<Movel>, x: f64) {
    m.p.transacao("mover", |tx| {
        tx.alterar(movel, |mv: &mut Movel| mv.posicao = pose(0.0, x, 0.0))
    })
    .expect("mover");
}

/// A linha de vão com a largura dada (mm), se houver.
fn vao_de(c: &Conferencia, largura_mm: f64) -> Option<Diferenca> {
    do_tipo(c, TipoDeDiferenca::VaoNoConjunto)
        .into_iter()
        .find(|d| {
            matches!(d.valores, Valores::Vao { largura_mm: l, .. } if (l - largura_mm).abs() < 1e-4)
        })
        .cloned()
}

#[test]
fn justificativa_de_um_vao_nao_vai_para_o_outro() {
    // Vãos de 60 (A-B) e 40 (B-C). Justifico o de 60: o de 40 não herda.
    let (mut m, _, item) = cenario(960.0, 1900.0);
    let antes = m.conferir(1.0).unwrap();
    let v1 = vao_de(&antes, 60.0).expect("vão de 60");
    assert!(vao_de(&antes, 40.0).is_some());
    let j = m.justificar(
        AlvoDaJustificativa::Item { item },
        TipoDeDiferenca::VaoNoConjunto,
        &v1.impressao,
        "2026-12-31",
    );
    let depois = m.conferir(1.0).unwrap();
    assert_eq!(
        vao_de(&depois, 60.0).expect("vão de 60").justificativa,
        Some(j)
    );
    assert_eq!(
        vao_de(&depois, 40.0).expect("vão de 40").justificativa,
        None
    );
}

#[test]
fn vao_que_muda_reabre_com_a_justificativa_antiga_e_o_outro_some() {
    // Justifico o de 60; depois B vai a 962 (vão de 62) e C encosta em B (o de 40 some).
    let (mut m, [_, b, c], item) = cenario(960.0, 1900.0);
    let antes = m.conferir(1.0).unwrap();
    let v1 = vao_de(&antes, 60.0).expect("vão de 60");
    let j = m.justificar(
        AlvoDaJustificativa::Item { item },
        TipoDeDiferenca::VaoNoConjunto,
        &v1.impressao,
        "2026-12-31",
    );
    mover(&mut m, b, 962.0);
    mover(&mut m, c, 1862.0);
    let depois = m.conferir(1.0).unwrap();
    assert_eq!(do_tipo(&depois, TipoDeDiferenca::VaoNoConjunto).len(), 1);
    let novo = vao_de(&depois, 62.0).expect("vão de 62");
    assert_eq!(novo.justificativa, Some(j));
    assert!(novo.mudou_depois_da_justificativa);
}

#[test]
fn a_linha_nova_pega_a_justificativa_mais_recente_das_que_sobram() {
    // Um vão só, de 60. As duas justificativas são de outra impressão: a de data maior vence.
    let (mut m, _, item) = cenario(960.0, 1860.0);
    let alvo = AlvoDaJustificativa::Item { item };
    let vao = TipoDeDiferenca::VaoNoConjunto;
    m.justificar(alvo, vao, "antiga-1", "2026-12-01");
    let recente = m.justificar(alvo, vao, "antiga-2", "2026-12-20");
    let c = m.conferir(1.0).unwrap();
    let v = vao_de(&c, 60.0).expect("vão de 60");
    assert_eq!(v.justificativa, Some(recente));
    assert!(v.mudou_depois_da_justificativa);
}

#[test]
fn no_empate_de_data_vale_a_justificativa_de_maior_id() {
    let (mut m, _, item) = cenario(960.0, 1860.0);
    let alvo = AlvoDaJustificativa::Item { item };
    let vao = TipoDeDiferenca::VaoNoConjunto;
    m.justificar(alvo, vao, "antiga-1", "2026-12-01");
    let j2 = m.justificar(alvo, vao, "antiga-2", "2026-12-20");
    let j3 = m.justificar(alvo, vao, "antiga-3", "2026-12-20");
    let esperado = j2.max(j3);
    let c = m.conferir(1.0).unwrap();
    let v = vao_de(&c, 60.0).expect("vão de 60");
    assert_eq!(v.justificativa, Some(esperado));
    assert!(v.mudou_depois_da_justificativa);
}

#[test]
fn linhas_sem_casamento_recebem_a_unica_justificativa_que_sobra() {
    // Os dois vãos (60 e 40) têm impressão diferente da justificativa: os dois pegam a que sobra.
    let (mut m, _, item) = cenario(960.0, 1900.0);
    let j = m.justificar(
        AlvoDaJustificativa::Item { item },
        TipoDeDiferenca::VaoNoConjunto,
        "antiga-1",
        "2026-12-01",
    );
    let c = m.conferir(1.0).unwrap();
    for largura in [60.0, 40.0] {
        let linha = vao_de(&c, largura).expect("vão");
        assert_eq!(linha.justificativa, Some(j), "vão de {largura}");
        assert!(linha.mudou_depois_da_justificativa, "vão de {largura}");
    }
}

#[test]
fn linhas_sem_casamento_recebem_a_mais_recente_de_duas_que_sobram() {
    let (mut m, _, item) = cenario(960.0, 1900.0);
    let alvo = AlvoDaJustificativa::Item { item };
    let vao = TipoDeDiferenca::VaoNoConjunto;
    m.justificar(alvo, vao, "antiga-1", "2026-12-01");
    let recente = m.justificar(alvo, vao, "antiga-2", "2026-12-20");
    let c = m.conferir(1.0).unwrap();
    for largura in [60.0, 40.0] {
        let linha = vao_de(&c, largura).expect("vão");
        assert_eq!(linha.justificativa, Some(recente), "vão de {largura}");
        assert!(linha.mudou_depois_da_justificativa, "vão de {largura}");
    }
}
