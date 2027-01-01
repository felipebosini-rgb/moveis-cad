//! O vão com ruído de arquivo e fatias finas; o arredondamento só no resultado. Dados inventados.

mod comum;

use comum::{Mundo, bloco, bloco_em_x, caixa, do_tipo, perto, pose};
use modelo::{Eixo, TipoDeDiferenca, Transformacao};
use ponte::{Conferencia, Valores};

const COTA: f64 = 2800.0;
const ALTO: f64 = 3500.0;

fn vaos_de(c: &Conferencia) -> Vec<f64> {
    do_tipo(c, TipoDeDiferenca::VaoNoConjunto)
        .iter()
        .map(|d| match d.valores {
            Valores::Vao { largura_mm, .. } => largura_mm,
            outro => panic!("vão sem largura: {outro:?}"),
        })
        .collect()
}

fn identidade() -> Option<Transformacao> {
    Some(Transformacao::identidade())
}

/// Dois móveis de 900 com vão de `gap` entre eles, e um bloco que cobre tudo.
fn dois_moveis_com_vao(gap: f64) -> Conferencia {
    let mut m = Mundo::novo(COTA);
    let a = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(900.0, 1000.0, 700.0));
    let b = m.movel(
        "B",
        pose(0.0, 900.0 + gap, 0.0),
        &caixa(900.0, 1000.0, 700.0),
    );
    let r = m.remessa(
        &[bloco_em_x(0.0, 1800.0 + gap, COTA, ALTO)],
        identidade(),
        true,
        None,
    );
    m.item(&[(r, 0)], &[a, b]);
    m.conferir(1.0).unwrap()
}

#[test]
fn blocos_empilhados_com_folga_de_um_micrometro_dao_uma_linha() {
    // Dois blocos empilhados (350,000 e 350,001 de altura): a fatia de 1 µm não conta, e as
    // duas fatias de 60 se juntam num vão só.
    let mut m = Mundo::novo(COTA);
    let a = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(900.0, 1000.0, 700.0));
    let b = m.movel("B", pose(0.0, 960.0, 0.0), &caixa(900.0, 1000.0, 700.0));
    let r = m.remessa(
        &[
            bloco(0.0, 1860.0, 0.0, 1000.0, COTA, COTA + 350.0),
            bloco(0.0, 1860.0, 0.0, 1000.0, COTA + 350.001, ALTO),
        ],
        identidade(),
        true,
        None,
    );
    m.item(&[(r, 0), (r, 1)], &[a, b]);
    assert_eq!(vaos_de(&m.conferir(1.0).unwrap()), vec![60.0]);
}

#[test]
fn folga_de_3_micrometros_entre_blocos_do_meio_nao_corta_o_vao() {
    // Blocos: lateral esquerda inteira, dois do meio com folga de 0,003 dentro do vão, e a
    // lateral direita inteira. O vão continua sendo um só, de 60.
    let mut m = Mundo::novo(COTA);
    let a = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(900.0, 1000.0, 700.0));
    let b = m.movel("B", pose(0.0, 960.0, 0.0), &caixa(900.0, 1000.0, 700.0));
    let r = m.remessa(
        &[
            bloco(0.0, 900.0, 0.0, 1000.0, COTA, ALTO),
            bloco(900.0, 920.0, 0.0, 1000.0, COTA, ALTO),
            bloco(920.003, 960.0, 0.0, 1000.0, COTA, ALTO),
            bloco(960.0, 1860.0, 0.0, 1000.0, COTA, ALTO),
        ],
        identidade(),
        true,
        None,
    );
    m.item(&[(r, 0), (r, 1), (r, 2), (r, 3)], &[a, b]);
    assert_eq!(vaos_de(&m.conferir(1.0).unwrap()), vec![60.0]);
}

#[test]
fn fatia_de_meio_milimetro_nao_conta_e_fatia_de_20_conta() {
    // A e C com 720 de altura; B no meio com 719,5: nenhum vão (a fatia de 0,5 mm não conta).
    // Com B de 700: a fatia de 20 mm conta e há um vão de 900 entre A e C.
    for (altura_b, esperado) in [(719.5, vec![]), (700.0, vec![900.0])] {
        let mut m = Mundo::novo(COTA);
        let a = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(900.0, 1000.0, 720.0));
        let b = m.movel("B", pose(0.0, 900.0, 0.0), &caixa(900.0, 1000.0, altura_b));
        let c = m.movel("C", pose(0.0, 1800.0, 0.0), &caixa(900.0, 1000.0, 720.0));
        let r = m.remessa(
            &[bloco(0.0, 2700.0, 0.0, 1000.0, COTA, COTA + 720.0)],
            identidade(),
            true,
            None,
        );
        m.item(&[(r, 0)], &[a, b, c]);
        assert_eq!(
            vaos_de(&m.conferir(1.0).unwrap()),
            esperado,
            "B de {altura_b}"
        );
    }
}

#[test]
fn dois_blocos_lado_a_lado_com_folga_de_um_milesimo_dao_vao_de_60() {
    // A folga de 0,001 fica no meio do vão de 60: ela não conta, e o vão é de 60, não de 30.
    let mut m = Mundo::novo(COTA);
    let a = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(900.0, 1000.0, 700.0));
    let b = m.movel("B", pose(0.0, 960.0, 0.0), &caixa(900.0, 1000.0, 700.0));
    let r = m.remessa(
        &[
            bloco(0.0, 930.0, 0.0, 1000.0, COTA, ALTO),
            bloco(930.001, 1860.0, 0.0, 1000.0, COTA, ALTO),
        ],
        identidade(),
        true,
        None,
    );
    m.item(&[(r, 0), (r, 1)], &[a, b]);
    assert_eq!(vaos_de(&m.conferir(1.0).unwrap()), vec![60.0]);
}

#[test]
fn vao_de_1_0002_nao_aparece_e_1_0006_aparece_com_tolerancia_1() {
    assert!(vaos_de(&dois_moveis_com_vao(1.0002)).is_empty());
    let com_1_0006 = vaos_de(&dois_moveis_com_vao(1.0006));
    assert_eq!(com_1_0006.len(), 1);
    assert!(perto(com_1_0006[0], 1.001), "{com_1_0006:?}");
}

#[test]
fn vao_nao_depende_do_giro_de_90_e_37_graus() {
    for graus in [0.0, 90.0, 37.0] {
        let mut m = Mundo::novo(COTA);
        let a = m.movel("A", pose(graus, 0.0, 0.0), &caixa(900.0, 1000.0, 700.0));
        let b = m.movel("B", pose(graus, 960.0, 0.0), &caixa(900.0, 1000.0, 700.0));
        let r = m.remessa(
            &[bloco_em_x(0.0, 1860.0, COTA, ALTO)],
            Some(Transformacao::rotacao_z(graus)),
            true,
            None,
        );
        m.item(&[(r, 0)], &[a, b]);
        let c = m.conferir(1.0).unwrap();
        assert_eq!(vaos_de(&c).len(), 1, "{graus} graus");
        assert!(perto(vaos_de(&c)[0], 60.0), "{graus} graus");
    }
}

#[test]
fn medida_nao_muda_quando_a_remessa_anda_10_3003_mm() {
    // Bloco de 3600,0004 de largura, com e sem encaixe deslocado 10,3003 mm no eixo X: a
    // impressão da medida de X é a mesma (o tamanho é o que se compara, não a posição).
    fn impressao_da_medida_x(encaixe: Transformacao) -> String {
        let mut m = Mundo::novo(COTA);
        let movel = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(3560.0, 1000.0, 700.0));
        let r = m.remessa(
            &[bloco_em_x(0.0, 3600.0004, COTA, ALTO)],
            Some(encaixe),
            true,
            None,
        );
        m.item(&[(r, 0)], &[movel]);
        let c = m.conferir(1.0).unwrap();
        c.diferencas
            .iter()
            .find(|d| d.tipo == TipoDeDiferenca::Medida { eixo: Eixo::X })
            .map(|d| d.impressao.clone())
            .expect("medida X")
    }
    let parado = impressao_da_medida_x(Transformacao::identidade());
    let andado =
        impressao_da_medida_x(Transformacao::identidade().com_translacao(10.3003, 0.0, 0.0));
    assert_eq!(parado, andado);
}

#[test]
fn blocos_do_meio_empilhados_com_folga_de_0_003_dao_uma_linha_so() {
    // Blocos laterais inteiros; no meio do vão (900 a 960), dois blocos empilhados com folga de
    // 0,003 na altura. A fatia de 0,003 não conta e não corta: o vão de 60 sai uma vez só.
    let mut m = Mundo::novo(COTA);
    let a = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(900.0, 1000.0, 700.0));
    let b = m.movel("B", pose(0.0, 960.0, 0.0), &caixa(900.0, 1000.0, 700.0));
    let r = m.remessa(
        &[
            bloco(0.0, 900.0, 0.0, 1000.0, COTA, ALTO),
            bloco(960.0, 1860.0, 0.0, 1000.0, COTA, ALTO),
            bloco(900.0, 960.0, 0.0, 1000.0, COTA, COTA + 350.0),
            bloco(900.0, 960.0, 0.0, 1000.0, COTA + 350.003, ALTO),
        ],
        identidade(),
        true,
        None,
    );
    m.item(&[(r, 0), (r, 1), (r, 2), (r, 3)], &[a, b]);
    assert_eq!(vaos_de(&m.conferir(1.0).unwrap()), vec![60.0]);
}

#[test]
fn trechos_de_20_000_e_20_001_dao_uma_linha_de_20_001() {
    // As duas fatias têm o mesmo par (A e B) e trechos livres de 20,000 e de 20,001 mm. A
    // largura que sobra é a maior das duas: uma linha só, de 20,001.
    let mut m = Mundo::novo(COTA);
    let a = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(900.0, 1000.0, 700.0));
    let b = m.movel("B", pose(0.0, 960.0, 0.0), &caixa(900.0, 1000.0, 700.0));
    let r = m.remessa(
        &[
            bloco(0.0, 920.0, 0.0, 1000.0, COTA, COTA + 350.0),
            bloco(940.0, 1860.0, 0.0, 1000.0, COTA, COTA + 350.0),
            bloco(0.0, 920.001, 0.0, 1000.0, COTA + 350.0, ALTO),
            bloco(940.001, 1860.0, 0.0, 1000.0, COTA + 350.0, ALTO),
        ],
        identidade(),
        true,
        None,
    );
    m.item(&[(r, 0), (r, 1), (r, 2), (r, 3)], &[a, b]);
    let vaos = vaos_de(&m.conferir(1.0).unwrap());
    assert_eq!(vaos.len(), 1, "{vaos:?}");
    assert!(perto(vaos[0], 20.001), "{vaos:?}");
}
