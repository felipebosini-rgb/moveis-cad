//! A base do móvel na caixa: pés e rodapé levam o piso a zero; chão e suspenso não mexem. Dados
//! inventados.

mod comum;

use comum::{Mundo, Peca, mm};
use modelo::{Base, Papel, Transformacao};
use ponte::caixa_externa;

/// Uma chapa de Z 100 a 800 (a caixa começa 100 mm acima do piso do móvel).
fn chapa_de_100_a_800() -> Vec<Peca> {
    vec![Peca {
        papel: Papel::Tampo,
        posicao: Transformacao::translacao(0.0, 0.0, 100.0),
        comp: 600.0,
        larg: 560.0,
        esp: 700.0,
    }]
}

/// O mínimo e o máximo em Z da caixa de um móvel com a base dada.
fn faixa_em_z(base: Base) -> (f64, f64) {
    let mut m = Mundo::novo(2800.0);
    let receita = m.receita_com_base(base);
    let id = m.movel_com_receita(
        "Móvel",
        Transformacao::identidade(),
        &chapa_de_100_a_800(),
        receita,
    );
    let c = caixa_externa(&m.p, id).expect("caixa");
    (c.min[2], c.max[2])
}

#[test]
fn pes_levam_o_piso_a_zero() {
    let base = Base::Pes {
        altura: mm(100.0),
        recuo_rodape: mm(50.0),
    };
    assert_eq!(faixa_em_z(base), (0.0, 800.0));
}

#[test]
fn rodape_leva_o_piso_a_zero() {
    let base = Base::Rodape {
        altura: mm(80.0),
        recuo: mm(30.0),
    };
    assert_eq!(faixa_em_z(base), (0.0, 800.0));
}

#[test]
fn chao_nao_mexe_no_piso() {
    assert_eq!(faixa_em_z(Base::Chao), (100.0, 800.0));
}

#[test]
fn suspenso_nao_mexe_no_piso() {
    assert_eq!(faixa_em_z(Base::Suspenso), (100.0, 800.0));
}
