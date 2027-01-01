//! O deslocamento da remessa (a malha guardada) não entra na conta: os pontos dos blocos vão à
//! obra só pelo encaixe, porque o índice está no sistema do arquivo original. Dados inventados.

mod comum;

use comum::{Mundo, bloco_em_x, caixa, pose};
use modelo::{Eixo, TipoDeDiferenca, Transformacao};
use ponte::{Diferenca, Valores};

const COTA: f64 = 2800.0;

/// O que a conta entrega, sem o id aleatório do item (cada projeto de teste gera ids novos): tipo,
/// valores, impressão, justificativa e se reabriu.
fn assinatura(d: &[Diferenca]) -> Vec<(TipoDeDiferenca, Valores, String, bool)> {
    d.iter()
        .map(|x| {
            (
                x.tipo,
                x.valores,
                x.impressao.clone(),
                x.mudou_depois_da_justificativa,
            )
        })
        .collect()
}

/// Um móvel de 3560 de X contra um bloco de 0 a 3600, girados `graus`, com o deslocamento dado
/// na remessa. Devolve as diferenças da conferência com a tolerância dada (mm).
fn diferencas(graus: f64, deslocamento: [f64; 3], tolerancia_mm: f64) -> Vec<Diferenca> {
    let mut m = Mundo::novo(COTA);
    let movel = m.movel(
        "Armário",
        pose(graus, 0.0, 0.0),
        &caixa(3560.0, 1000.0, 700.0),
    );
    let remessa = m.remessa_com(
        &[bloco_em_x(0.0, 3600.0, COTA, COTA + 700.0)],
        Some(Transformacao::rotacao_z(graus)),
        true,
        None,
        deslocamento,
    );
    m.item(&[(remessa, 0)], &[movel]);
    m.conferir(tolerancia_mm).expect("conferir").diferencas
}

#[test]
fn deslocamento_da_malha_nao_muda_a_conta() {
    for graus in [0.0, 90.0, 37.0] {
        let zero = diferencas(graus, [0.0, 0.0, 0.0], 0.0);
        let com = diferencas(graus, [1234.5, -678.9, 50.0], 0.0);
        assert_eq!(assinatura(&com), assinatura(&zero), "{graus} graus");
    }
}

#[test]
fn folga_de_um_micrometro_nao_muda_a_conta() {
    for graus in [0.0, 90.0, 37.0] {
        let zero = diferencas(graus, [0.0, 0.0, 0.0], 0.0);
        let folga = diferencas(graus, [0.001, -0.001, 0.0], 0.0);
        assert_eq!(assinatura(&folga), assinatura(&zero), "{graus} graus");
    }
}

#[test]
fn exemplo_do_contrato_continua_com_o_deslocamento() {
    // Móvel de 0 a 3560 contra bloco de 0 a 3600: medida -40 no X, com a remessa deslocada.
    let com = diferencas(0.0, [1234.5, -678.9, 50.0], 1.0);
    let medida = com
        .iter()
        .find(|d| d.tipo == TipoDeDiferenca::Medida { eixo: Eixo::X })
        .expect("medida X");
    match medida.valores {
        Valores::Medida { diferenca_mm, .. } => assert!((diferenca_mm + 40.0).abs() < 1e-4),
        outro => panic!("valores inesperados: {outro:?}"),
    }
}
