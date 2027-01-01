//! O par de móveis do vão: o 2º e o 3º de 0-900, 900-1800, 1860-2760. Dados inventados.

mod comum;

use comum::{Mundo, bloco_em_x, caixa, do_tipo, perto, pose};
use modelo::{Id, Movel, TipoDeDiferenca, Transformacao};
use ponte::Valores;

const COTA: f64 = 2800.0;

#[test]
fn o_vao_leva_o_par_certo_de_moveis_a_90_e_37_graus() {
    for graus in [0.0, 90.0, 37.0] {
        let mut m = Mundo::novo(COTA);
        let m1 = m.movel("1", pose(graus, 0.0, 0.0), &caixa(900.0, 1000.0, 700.0));
        let m2 = m.movel("2", pose(graus, 900.0, 0.0), &caixa(900.0, 1000.0, 700.0));
        let m3 = m.movel("3", pose(graus, 1860.0, 0.0), &caixa(900.0, 1000.0, 700.0));
        let r = m.remessa(
            &[bloco_em_x(0.0, 2760.0, COTA, COTA + 700.0)],
            Some(Transformacao::rotacao_z(graus)),
            true,
            None,
        );
        m.item(&[(r, 0)], &[m1, m2, m3]);
        let c = m.conferir(1.0).unwrap();
        let vaos = do_tipo(&c, TipoDeDiferenca::VaoNoConjunto);
        assert_eq!(vaos.len(), 1, "{graus} graus");
        match vaos[0].valores {
            Valores::Vao { largura_mm, moveis } => {
                assert!(perto(largura_mm, 60.0), "{graus} graus");
                let par: [Id<Movel>; 2] = [m2, m3];
                assert_eq!(moveis, par, "{graus} graus");
            }
            outro => panic!("valores inesperados: {outro:?}"),
        }
    }
}
