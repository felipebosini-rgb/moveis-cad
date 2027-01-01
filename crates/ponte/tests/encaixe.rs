//! O encaixe com translação e giro juntos: a conta leva os blocos à obra pelo encaixe inteiro.
//! Dados inventados.

mod comum;

use comum::{Mundo, bloco_em_x, caixa, medida_mm, perto, pose, posicao_mm};
use modelo::Eixo;

const COTA: f64 = 2800.0;

#[test]
fn encaixe_com_translacao_e_giro_juntos() {
    for graus in [0.0, 90.0, 37.0] {
        let mut m = Mundo::novo(COTA);
        let movel = m.movel("A", pose(graus, 0.0, 0.0), &caixa(3560.0, 1000.0, 700.0));
        // Os blocos (0 a 3600) vão à obra girados e deslocados 20 mm no quadro do giro.
        let encaixe = pose(graus, 20.0, 0.0);
        let r = m.remessa(
            &[bloco_em_x(0.0, 3600.0, COTA, COTA + 700.0)],
            Some(encaixe),
            true,
            None,
        );
        m.item(&[(r, 0)], &[movel]);
        let c = m.conferir(1.0).unwrap();
        assert!(
            perto(medida_mm(&c, Eixo::X).expect("medida X"), -40.0),
            "{graus} graus"
        );
        assert!(
            perto(posicao_mm(&c, Eixo::X).expect("posição X"), -20.0),
            "{graus} graus"
        );
    }
}
