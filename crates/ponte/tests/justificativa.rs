//! A justificativa: reabre quando a impressão muda; a tolerância e a ordem dos móveis não reabrem.
//! Dados inventados.

mod comum;

use comum::{Mundo, bloco_em_x, caixa, do_tipo, pose};
use modelo::{AlvoDaJustificativa, Eixo, TipoDeDiferenca, Transformacao};
use ponte::{Diferenca, Valores};

const COTA: f64 = 2800.0;

fn medida_x_de(c: &ponte::Conferencia) -> Diferenca {
    do_tipo(c, TipoDeDiferenca::Medida { eixo: Eixo::X })
        .first()
        .map(|d| (*d).clone())
        .expect("medida X")
}

/// Móvel de `largura` de X contra bloco de 0 a 3600 (medida de `largura - 3600`).
fn um_movel(
    largura: f64,
) -> (
    Mundo,
    modelo::Id<modelo::Movel>,
    modelo::Id<modelo::Remessa>,
) {
    let mut m = Mundo::novo(COTA);
    let movel = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(largura, 1000.0, 700.0));
    let r = m.remessa(
        &[bloco_em_x(0.0, 3600.0, COTA, COTA + 700.0)],
        Some(Transformacao::identidade()),
        true,
        None,
    );
    (m, movel, r)
}

#[test]
fn justificar_2560_e_mudar_para_2400_reabre_a_linha() {
    let (mut m, movel, r) = um_movel(1040.0);
    let item = m.item(&[(r, 0)], &[movel]);
    let antes = medida_x_de(&m.conferir(1.0).unwrap());
    assert_eq!(
        antes.valores,
        Valores::Medida {
            projeto_mm: 3600.0,
            moveis_mm: 1040.0,
            diferenca_mm: -2560.0
        }
    );
    let alvo = AlvoDaJustificativa::Item { item };
    let j = m.justificar(
        alvo,
        TipoDeDiferenca::Medida { eixo: Eixo::X },
        &antes.impressao,
        "2026-12-31",
    );
    let coberta = medida_x_de(&m.conferir(1.0).unwrap());
    assert_eq!(coberta.justificativa, Some(j));
    assert!(!coberta.mudou_depois_da_justificativa);

    let chapa = m.chapas(movel)[0];
    m.mudar_comprimento(chapa, 1200.0);
    let depois = medida_x_de(&m.conferir(1.0).unwrap());
    assert_eq!(
        depois.valores,
        Valores::Medida {
            projeto_mm: 3600.0,
            moveis_mm: 1200.0,
            diferenca_mm: -2400.0
        }
    );
    assert_ne!(depois.impressao, antes.impressao);
    assert_eq!(depois.justificativa, Some(j));
    assert!(depois.mudou_depois_da_justificativa);
}

#[test]
fn mudar_a_tolerancia_nao_reabre() {
    let (mut m, movel, r) = um_movel(1040.0);
    let item = m.item(&[(r, 0)], &[movel]);
    let antes = medida_x_de(&m.conferir(1.0).unwrap());
    m.justificar(
        AlvoDaJustificativa::Item { item },
        TipoDeDiferenca::Medida { eixo: Eixo::X },
        &antes.impressao,
        "2026-12-31",
    );
    let com_outra = medida_x_de(&m.conferir(2.0).unwrap());
    assert_eq!(com_outra.impressao, antes.impressao);
    assert!(com_outra.justificativa.is_some());
    assert!(!com_outra.mudou_depois_da_justificativa);
}

#[test]
fn trocar_a_ordem_dos_moveis_nao_reabre() {
    // Dois móveis (0 a 1040 e 1040 a 2560) contra o bloco de 0 a 3600: medida de -1040.
    let mut m = Mundo::novo(COTA);
    let m1 = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(1040.0, 1000.0, 700.0));
    let m2 = m.movel("B", pose(0.0, 1040.0, 0.0), &caixa(1520.0, 1000.0, 700.0));
    let r = m.remessa(
        &[bloco_em_x(0.0, 3600.0, COTA, COTA + 700.0)],
        Some(Transformacao::identidade()),
        true,
        None,
    );
    let item = m.item(&[(r, 0)], &[m1, m2]);
    let antes = medida_x_de(&m.conferir(1.0).unwrap());
    let j = m.justificar(
        AlvoDaJustificativa::Item { item },
        TipoDeDiferenca::Medida { eixo: Eixo::X },
        &antes.impressao,
        "2026-12-31",
    );
    m.trocar_moveis(item, vec![m2, m1]);
    let depois = medida_x_de(&m.conferir(1.0).unwrap());
    assert_eq!(depois.impressao, antes.impressao);
    assert_eq!(depois.justificativa, Some(j));
    assert!(!depois.mudou_depois_da_justificativa);
}
