//! O par do vão quando um móvel se sobrepõe ao vizinho em 1e-10 mm: o par e a impressão não mudam.
//! Dados inventados.

mod comum;

use comum::{Mundo, bloco, caixa, do_tipo, pose};
use modelo::{Id, Movel, TipoDeDiferenca, Transformacao};

const COTA: f64 = 2800.0;
const ALTO: f64 = 3500.0;

/// Move o móvel para a pose com origem em `(x, y)` (mm), sem giro.
fn mover(m: &mut Mundo, movel: Id<Movel>, x: f64, y: f64) {
    m.p.transacao("mover", |tx| {
        tx.alterar(movel, |mv: &mut Movel| mv.posicao = pose(0.0, x, y))
    })
    .expect("mover");
}

#[test]
fn folga_de_1e_10_no_fim_do_par_nao_muda_o_vao() {
    // A e B têm a mesma faixa em X (0 a 900), B atrás de A. C começa em 960: um vão de 60.
    // B anda 1e-10 mm para a frente e depois para trás: o par e a impressão ficam iguais.
    let mut m = Mundo::novo(COTA);
    let a = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(900.0, 1000.0, 700.0));
    let b = m.movel("B", pose(0.0, 0.0, 1000.0), &caixa(900.0, 1000.0, 700.0));
    let c = m.movel("C", pose(0.0, 960.0, 0.0), &caixa(900.0, 1000.0, 700.0));
    let r = m.remessa(
        &[bloco(0.0, 1860.0, 0.0, 2000.0, COTA, ALTO)],
        Some(Transformacao::identidade()),
        true,
        None,
    );
    m.item(&[(r, 0)], &[a, b, c]);
    let mut impressoes = Vec::new();
    for x in [1e-10, -1e-10] {
        mover(&mut m, b, x, 1000.0);
        let conferencia = m.conferir(1.0).unwrap();
        let vaos = do_tipo(&conferencia, TipoDeDiferenca::VaoNoConjunto);
        assert_eq!(vaos.len(), 1, "B em x = {x}");
        impressoes.push(vaos[0].impressao.clone());
    }
    assert_eq!(impressoes[0], impressoes[1]);
}
