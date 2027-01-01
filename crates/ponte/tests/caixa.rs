//! A caixa externa do móvel: porta, rodapé, arremate, L e móvel sem chapa. Dados inventados.

mod comum;

use comum::{Mundo, Peca, caixa};
use modelo::{Papel, Transformacao};
use ponte::caixa_externa;

fn peca(papel: Papel, x: f64, y: f64, z: f64, comp: f64, larg: f64, esp: f64) -> Peca {
    Peca {
        papel,
        posicao: Transformacao::translacao(x, y, z),
        comp,
        larg,
        esp,
    }
}

#[test]
fn caixa_simples_vai_de_zero_ao_tamanho() {
    let mut m = Mundo::novo(2800.0);
    let id = m.movel(
        "Armário",
        Transformacao::identidade(),
        &caixa(600.0, 560.0, 700.0),
    );
    let c = caixa_externa(&m.p, id).expect("caixa");
    assert_eq!(c.min, [0.0, 0.0, 0.0]);
    assert_eq!(c.max, [600.0, 560.0, 700.0]);
}

#[test]
fn porta_sobreposta_de_18_mm_entra_na_profundidade() {
    // Porta de 18 mm na frente (Y de -18 a 0): a profundidade da caixa passa de 560 para 578.
    let mut m = Mundo::novo(2800.0);
    let mut pecas = caixa(600.0, 560.0, 700.0);
    pecas.push(peca(Papel::Porta, 0.0, -18.0, 0.0, 600.0, 18.0, 700.0));
    let id = m.movel("Armário com porta", Transformacao::identidade(), &pecas);
    let c = caixa_externa(&m.p, id).expect("caixa");
    assert_eq!(c.min[1], -18.0);
    assert_eq!(c.max[1] - c.min[1], 578.0);
}

#[test]
fn rodape_conta_na_caixa() {
    // Rodapé recuado de 30 mm na frente: ele conta, e o mínimo em Y passa a ser -30.
    let mut m = Mundo::novo(2800.0);
    let mut pecas = caixa(600.0, 560.0, 700.0);
    pecas.push(peca(Papel::Rodape, 0.0, -30.0, 0.0, 600.0, 30.0, 100.0));
    let id = m.movel("Com rodapé", Transformacao::identidade(), &pecas);
    let c = caixa_externa(&m.p, id).expect("caixa");
    assert_eq!(c.min[1], -30.0);
    assert_eq!(c.min[2], 0.0);
}

#[test]
fn arremate_nao_conta_na_caixa() {
    // Arremate (Papel::Fechamento) de 100 mm além da lateral: a caixa não cresce.
    let mut m = Mundo::novo(2800.0);
    let mut pecas = caixa(600.0, 560.0, 700.0);
    pecas.push(peca(
        Papel::Fechamento,
        600.0,
        0.0,
        0.0,
        100.0,
        560.0,
        700.0,
    ));
    let id = m.movel("Com arremate", Transformacao::identidade(), &pecas);
    let c = caixa_externa(&m.p, id).expect("caixa");
    assert_eq!(c.max[0], 600.0);
}

#[test]
fn movel_em_l_conta_pela_caixa_inteira() {
    // Dois braços: um de 600 por 560 e outro de 600 por 100 logo atrás. A caixa cobre os dois.
    let mut m = Mundo::novo(2800.0);
    let pecas = vec![
        peca(Papel::Tampo, 0.0, 0.0, 0.0, 600.0, 560.0, 700.0),
        peca(Papel::Tampo, 0.0, 560.0, 0.0, 600.0, 100.0, 700.0),
    ];
    let id = m.movel("Em L", Transformacao::identidade(), &pecas);
    let c = caixa_externa(&m.p, id).expect("caixa");
    assert_eq!(c.max, [600.0, 660.0, 700.0]);
}

#[test]
fn movel_sem_chapa_nao_tem_caixa() {
    let mut m = Mundo::novo(2800.0);
    let id = m.movel("Sem chapa", Transformacao::identidade(), &[]);
    assert!(caixa_externa(&m.p, id).is_none());
}

#[test]
fn a_caixa_nao_depende_da_cota_do_piso() {
    // A caixa é no sistema do móvel: a mesma com o ambiente em cota 2800 ou no térreo.
    let mut alto = Mundo::novo(2800.0);
    let mut baixo = Mundo::novo(0.0);
    let a = alto.movel(
        "A",
        Transformacao::identidade(),
        &caixa(600.0, 560.0, 700.0),
    );
    let b = baixo.movel(
        "B",
        Transformacao::identidade(),
        &caixa(600.0, 560.0, 700.0),
    );
    assert_eq!(caixa_externa(&alto.p, a), caixa_externa(&baixo.p, b));
}
