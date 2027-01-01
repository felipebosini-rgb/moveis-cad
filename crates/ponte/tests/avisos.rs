//! Os avisos da conferência: índice e encaixe faltando, móvel sem chapa, ordem e alcance. Dados
//! inventados.

mod comum;

use comum::{Mundo, bloco_em_x, caixa, pose};
use modelo::Transformacao;
use ponte::Aviso;

const COTA: f64 = 2800.0;
const ALTO: f64 = COTA + 700.0;

#[test]
fn remessa_sem_indice_e_sem_encaixe_da_os_dois_avisos() {
    let mut m = Mundo::novo(COTA);
    let movel = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(900.0, 1000.0, 700.0));
    let r = m.remessa(&[bloco_em_x(0.0, 900.0, COTA, ALTO)], None, false, None);
    m.item(&[(r, 0)], &[movel]);
    let c = m.conferir(1.0).unwrap();
    assert!(c.avisos.contains(&Aviso::SemIndice(r)), "{:?}", c.avisos);
    assert!(c.avisos.contains(&Aviso::SemEncaixe(r)), "{:?}", c.avisos);
}

#[test]
fn item_sem_movel_com_caixa_ainda_avisa_da_remessa() {
    let mut m = Mundo::novo(COTA);
    let vazio = m.movel("V", pose(0.0, 0.0, 0.0), &[]);
    let r = m.remessa(
        &[bloco_em_x(0.0, 900.0, COTA, ALTO)],
        Some(Transformacao::identidade()),
        false,
        None,
    );
    m.item(&[(r, 0)], &[vazio]);
    let c = m.conferir(1.0).unwrap();
    assert!(c.avisos.contains(&Aviso::SemIndice(r)), "{:?}", c.avisos);
    assert!(
        c.avisos.contains(&Aviso::MovelSemChapa(vazio)),
        "{:?}",
        c.avisos
    );
}

#[test]
fn avisos_dao_o_mesmo_resultado_com_moveis_em_outra_ordem() {
    // A tem caixa; V1 e V2 não têm chapa. A ordem da lista de móveis não muda os avisos.
    let mut m = Mundo::novo(COTA);
    let a = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(900.0, 1000.0, 700.0));
    let v1 = m.movel("V1", pose(0.0, 0.0, 0.0), &[]);
    let v2 = m.movel("V2", pose(0.0, 0.0, 0.0), &[]);
    let r = m.remessa(
        &[bloco_em_x(0.0, 900.0, COTA, ALTO)],
        Some(Transformacao::identidade()),
        true,
        None,
    );
    let item = m.item(&[(r, 0)], &[a, v1, v2]);
    let primeiro = m.conferir(1.0).unwrap().avisos;
    assert!(primeiro.contains(&Aviso::MovelSemChapa(v1)), "{primeiro:?}");
    assert!(primeiro.contains(&Aviso::MovelSemChapa(v2)), "{primeiro:?}");
    m.trocar_moveis(item, vec![a, v2, v1]);
    let depois = m.conferir(1.0).unwrap().avisos;
    assert_eq!(primeiro, depois);
}

#[test]
fn bloco_com_contorno_enorme_sai_de_alcance() {
    let mut m = Mundo::novo(COTA);
    let movel = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(900.0, 1000.0, 700.0));
    let r = m.remessa(
        &[bloco_em_x(-1e300, 1e300, COTA, ALTO)],
        Some(Transformacao::identidade()),
        true,
        None,
    );
    let item = m.item(&[(r, 0)], &[movel]);
    let c = m.conferir(1.0).unwrap();
    assert!(
        c.avisos.contains(&Aviso::ForaDoAlcance(item)),
        "{:?}",
        c.avisos
    );
    assert!(c.diferencas.is_empty(), "{:?}", c.diferencas);
}

#[test]
fn movel_a_1e12_mm_sai_de_alcance() {
    let mut m = Mundo::novo(COTA);
    let longe = m.movel("Longe", pose(0.0, 1e12, 0.0), &caixa(900.0, 1000.0, 700.0));
    let r = m.remessa(
        &[bloco_em_x(0.0, 900.0, COTA, ALTO)],
        Some(Transformacao::identidade()),
        true,
        None,
    );
    let item = m.item(&[(r, 0)], &[longe]);
    let c = m.conferir(1.0).unwrap();
    assert!(
        c.avisos.contains(&Aviso::ForaDoAlcance(item)),
        "{:?}",
        c.avisos
    );
}
