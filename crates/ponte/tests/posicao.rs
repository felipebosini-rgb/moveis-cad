//! Posição e medida nos casos de borda: posição negativa, aéreo mais alto, mais fundo, L de
//! verdade e bloco fora do índice. Dados inventados.

mod comum;

use comum::{Mundo, Peca, bloco, bloco_em_x, caixa, medida_mm, perto, pose, pose_alta, posicao_mm};
use modelo::{Eixo, Papel, Transformacao};
use ponte::{Aviso, caixa_externa};

const COTA: f64 = 2800.0;
const ALTO: f64 = COTA + 700.0;

#[test]
fn posicao_negativa_da_menos_35() {
    // Móveis de -35 a 3565 contra blocos de 0 a 3600: mesma medida (zero), posição -35.
    let mut m = Mundo::novo(COTA);
    let movel = m.movel("A", pose(0.0, -35.0, 0.0), &caixa(3600.0, 1000.0, 700.0));
    let r = m.remessa(
        &[bloco_em_x(0.0, 3600.0, COTA, ALTO)],
        Some(Transformacao::identidade()),
        true,
        None,
    );
    m.item(&[(r, 0)], &[movel]);
    let c = m.conferir(1.0).unwrap();
    assert_eq!(medida_mm(&c, Eixo::X), None);
    assert!(perto(posicao_mm(&c, Eixo::X).expect("posição X"), -35.0));
}

#[test]
fn aereo_35_mm_mais_alto_da_posicao_z_35() {
    let mut m = Mundo::novo(COTA);
    let movel = m.movel(
        "Aéreo",
        pose_alta(0.0, 0.0, 0.0, 35.0),
        &caixa(3600.0, 1000.0, 700.0),
    );
    let r = m.remessa(
        &[bloco_em_x(0.0, 3600.0, COTA, ALTO)],
        Some(Transformacao::identidade()),
        true,
        None,
    );
    m.item(&[(r, 0)], &[movel]);
    let c = m.conferir(1.0).unwrap();
    assert_eq!(medida_mm(&c, Eixo::Z), None);
    assert!(perto(posicao_mm(&c, Eixo::Z).expect("posição Z"), 35.0));
}

#[test]
fn mais_fundo_20_da_medida_y_20() {
    let mut m = Mundo::novo(COTA);
    let movel = m.movel("Fundo", pose(0.0, 0.0, 0.0), &caixa(3600.0, 1020.0, 700.0));
    let r = m.remessa(
        &[bloco_em_x(0.0, 3600.0, COTA, ALTO)],
        Some(Transformacao::identidade()),
        true,
        None,
    );
    m.item(&[(r, 0)], &[movel]);
    let c = m.conferir(1.0).unwrap();
    assert!(perto(medida_mm(&c, Eixo::Y).expect("medida Y"), 20.0));
}

#[test]
fn l_de_verdade_conta_pela_caixa_inteira() {
    // Duas alas: uma de 1600 por 600 e outra de 600 por 800, logo atrás. A caixa é 1600 por 1400.
    let mut m = Mundo::novo(COTA);
    let pecas = vec![
        Peca {
            papel: Papel::Tampo,
            posicao: Transformacao::identidade().com_translacao(0.0, 0.0, 0.0),
            comp: 1600.0,
            larg: 600.0,
            esp: 700.0,
        },
        Peca {
            papel: Papel::Tampo,
            posicao: Transformacao::identidade().com_translacao(0.0, 600.0, 0.0),
            comp: 600.0,
            larg: 800.0,
            esp: 700.0,
        },
    ];
    let movel = m.movel("L", Transformacao::identidade(), &pecas);
    let c = caixa_externa(&m.p, movel).expect("caixa do L");
    assert!(perto(c.max[0] - c.min[0], 1600.0));
    assert!(perto(c.max[1] - c.min[1], 1400.0));
    let r = m.remessa(
        &[bloco(0.0, 1600.0, 0.0, 1400.0, COTA, ALTO)],
        Some(Transformacao::identidade()),
        true,
        None,
    );
    m.item(&[(r, 0)], &[movel]);
    let conf = m.conferir(1.0).unwrap();
    assert!(conf.diferencas.is_empty(), "{:?}", conf.diferencas);
}

#[test]
fn bloco_fora_do_indice_da_sem_indice() {
    // A remessa declara dois blocos, mas o índice lido só tem o primeiro: o item que leva o
    // segundo não mede, e o aviso é de índice faltando.
    let mut m = Mundo::novo(COTA);
    let movel = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(900.0, 1000.0, 700.0));
    let r = m.remessa_com_indice_curto(&[bloco_em_x(0.0, 900.0, COTA, ALTO)], 2);
    m.item(&[(r, 0), (r, 1)], &[movel]);
    let c = m.conferir(1.0).unwrap();
    assert!(c.avisos.contains(&Aviso::SemIndice(r)), "{:?}", c.avisos);
    assert!(c.diferencas.is_empty(), "{:?}", c.diferencas);
}
