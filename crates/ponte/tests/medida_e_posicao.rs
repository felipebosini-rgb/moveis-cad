//! Medida e posição por eixo, tolerância e N para N. Dados inventados.

mod comum;

use comum::{Mundo, bloco_em_x, caixa, do_tipo, perto, pose, tipos};
use modelo::{Eixo, TipoDeDiferenca, Transformacao};
use ponte::Valores;

const COTA: f64 = 2800.0;
const ANGULOS: [f64; 3] = [0.0, 90.0, 37.0];

/// Um móvel de 1000 por 700 com X de `x0` a `x0 + largura`, contra um bloco de X de 0 a 3600.
/// O giro do móvel e o do encaixe são o mesmo: o eixo X do item é o do quadro do giro.
fn um_movel_contra_um_bloco(graus: f64, x0: f64, largura: f64) -> ponte::Conferencia {
    let mut m = Mundo::novo(COTA);
    let movel = m.movel(
        "Armário",
        pose(graus, x0, 0.0),
        &caixa(largura, 1000.0, 700.0),
    );
    let enc = Transformacao::rotacao_z(graus);
    let bloco = m.remessa(
        &[bloco_em_x(0.0, 3600.0, COTA, COTA + 700.0)],
        Some(enc),
        true,
        None,
    );
    m.item(&[(bloco, 0)], &[movel]);
    m.conferir(1.0).expect("conferir")
}

fn medida_x(c: &ponte::Conferencia) -> Option<(f64, f64, f64)> {
    c.diferencas.iter().find_map(|d| match (d.tipo, d.valores) {
        (
            TipoDeDiferenca::Medida { eixo: Eixo::X },
            Valores::Medida {
                projeto_mm,
                moveis_mm,
                diferenca_mm,
            },
        ) => Some((projeto_mm, moveis_mm, diferenca_mm)),
        _ => None,
    })
}

fn posicao_x(c: &ponte::Conferencia) -> Option<f64> {
    c.diferencas.iter().find_map(|d| match (d.tipo, d.valores) {
        (TipoDeDiferenca::Posicao { eixo: Eixo::X }, Valores::Posicao { diferenca_mm }) => {
            Some(diferenca_mm)
        }
        _ => None,
    })
}

#[test]
fn exemplos_do_contrato_a_0_90_e_37_graus() {
    for graus in ANGULOS {
        // Móveis 0 a 3560: medida -40, posição 0.
        let c = um_movel_contra_um_bloco(graus, 0.0, 3560.0);
        let (proj, mov, dif) = medida_x(&c).expect("medida X");
        assert!(
            perto(proj, 3600.0) && perto(mov, 3560.0) && perto(dif, -40.0),
            "{graus}"
        );
        assert_eq!(posicao_x(&c), None, "{graus}");

        // Móveis 35 a 3635: medida 0 (não aparece), posição 35.
        let c = um_movel_contra_um_bloco(graus, 35.0, 3600.0);
        assert_eq!(medida_x(&c), None, "{graus}");
        assert!(perto(posicao_x(&c).expect("posição X"), 35.0), "{graus}");

        // Móveis 20 a 3660: medida +40, posição 20.
        let c = um_movel_contra_um_bloco(graus, 20.0, 3640.0);
        assert!(perto(medida_x(&c).expect("medida X").2, 40.0), "{graus}");
        assert!(perto(posicao_x(&c).expect("posição X"), 20.0), "{graus}");

        // Móveis 20 a 3580: medida -40, posição 0 (sinais opostos).
        let c = um_movel_contra_um_bloco(graus, 20.0, 3560.0);
        assert!(perto(medida_x(&c).expect("medida X").2, -40.0), "{graus}");
        assert_eq!(posicao_x(&c), None, "{graus}");
    }
}

#[test]
fn tolerancia_de_um_milimetro_no_limite() {
    // Medida de +1,000 mm: não aparece com tolerância 1,0; aparece com 0,9.
    let mut m = Mundo::novo(COTA);
    let movel = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(3601.0, 1000.0, 700.0));
    let bloco = m.remessa(
        &[bloco_em_x(0.0, 3600.0, COTA, COTA + 700.0)],
        Some(Transformacao::identidade()),
        true,
        None,
    );
    m.item(&[(bloco, 0)], &[movel]);
    assert_eq!(medida_x(&m.conferir(1.0).unwrap()), None);
    assert!(medida_x(&m.conferir(0.9).unwrap()).is_some());
    assert_eq!(medida_x(&m.conferir(1.1).unwrap()), None);
}

#[test]
fn tolerancia_de_um_milimetro_um_micrometro_acima() {
    // Medida de +1,001 mm: aparece com tolerância 1,0; não aparece com 1,001.
    let mut m = Mundo::novo(COTA);
    let movel = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(3601.001, 1000.0, 700.0));
    let bloco = m.remessa(
        &[bloco_em_x(0.0, 3600.0, COTA, COTA + 700.0)],
        Some(Transformacao::identidade()),
        true,
        None,
    );
    m.item(&[(bloco, 0)], &[movel]);
    assert!(medida_x(&m.conferir(1.0).unwrap()).is_some());
    assert_eq!(medida_x(&m.conferir(1.001).unwrap()), None);
}

#[test]
fn tolerancia_fora_da_faixa_e_erro() {
    let m = Mundo::novo(COTA);
    assert!(m.conferir(1000.5).is_err());
    assert!(m.conferir(-0.001).is_err());
    assert!(m.conferir(0.0).is_ok());
    assert!(m.conferir(1000.0).is_ok());
}

#[test]
fn quatro_moveis_contra_dois_blocos() {
    // Blocos de 0 a 1800 e de 1800 a 3600; móveis de 0 a 900, 900 a 1800, 1800 a 2700 e 2700 a
    // 3560. Medida X: 3560 - 3600 = -40; nenhum vão (os móveis se encostam).
    let mut m = Mundo::novo(COTA);
    let ident = Transformacao::identidade();
    let moveis: Vec<_> = [
        (0.0, 900.0),
        (900.0, 900.0),
        (1800.0, 900.0),
        (2700.0, 860.0),
    ]
    .iter()
    .enumerate()
    .map(|(i, (x0, w))| {
        m.movel(
            &format!("M{i}"),
            pose(0.0, *x0, 0.0),
            &caixa(*w, 1000.0, 700.0),
        )
    })
    .collect();
    let _ = ident;
    let blocos = m.remessa(
        &[
            bloco_em_x(0.0, 1800.0, COTA, COTA + 700.0),
            bloco_em_x(1800.0, 3600.0, COTA, COTA + 700.0),
        ],
        Some(Transformacao::identidade()),
        true,
        None,
    );
    m.item(&[(blocos, 0), (blocos, 1)], &moveis);
    let c = m.conferir(1.0).expect("conferir");
    let (_, _, dif) = medida_x(&c).expect("medida X");
    assert!(perto(dif, -40.0));
    assert!(do_tipo(&c, TipoDeDiferenca::VaoNoConjunto).is_empty());
    assert_eq!(tipos(&c).len(), 1, "só a medida X: {:?}", tipos(&c));
}
