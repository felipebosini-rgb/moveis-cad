//! O vão no conjunto: exemplos de largura, blocos com buraco, sobreposição, encosto, tolerância,
//! três vãos e aéreo com balcão. Dados inventados.

mod comum;

use comum::{Mundo, bloco_em_x, caixa, do_tipo, pose, pose_alta};
use modelo::{Id, Movel, TipoDeDiferenca, Transformacao};
use ponte::Conferencia;
use ponte::Valores;

const COTA: f64 = 2800.0;
const ALTO: f64 = COTA + 700.0;

/// Móveis de 1000 de profundidade e 700 de altura, cada um com X de `(x0, x1)`.
fn linha(m: &mut Mundo, faixas: &[(f64, f64)]) -> Vec<Id<Movel>> {
    faixas
        .iter()
        .enumerate()
        .map(|(i, (x0, x1))| {
            m.movel(
                &format!("M{i}"),
                pose(0.0, *x0, 0.0),
                &caixa(x1 - x0, 1000.0, 700.0),
            )
        })
        .collect()
}

/// Um item com móveis em linha e blocos com as faixas de X dadas (todos de Z 2800 a 3500).
fn cenario(moveis: &[(f64, f64)], blocos: &[(f64, f64)]) -> Mundo {
    let mut m = Mundo::novo(COTA);
    let ids = linha(&mut m, moveis);
    let refs: Vec<_> = blocos
        .iter()
        .map(|(a, b)| {
            m.remessa(
                &[bloco_em_x(*a, *b, COTA, ALTO)],
                Some(Transformacao::identidade()),
                true,
                None,
            )
        })
        .collect();
    let pares: Vec<_> = refs.iter().map(|r| (*r, 0u32)).collect();
    m.item(&pares, &ids);
    m
}

fn vaos(c: &Conferencia) -> Vec<f64> {
    do_tipo(c, TipoDeDiferenca::VaoNoConjunto)
        .iter()
        .map(|d| match d.valores {
            Valores::Vao { largura_mm, .. } => largura_mm,
            _ => panic!("vão sem largura"),
        })
        .collect()
}

#[test]
fn exemplo_do_contrato_tem_um_vao_de_60() {
    // Móveis 0-900, 900-1800, 1860-2760; bloco de 0 a 2760 sem buraco: um vão de 60.
    let m = cenario(
        &[(0.0, 900.0), (900.0, 1800.0), (1860.0, 2760.0)],
        &[(0.0, 2760.0)],
    );
    assert_eq!(vaos(&m.conferir(1.0).unwrap()), vec![60.0]);
}

#[test]
fn bloco_com_o_mesmo_buraco_nao_da_vao() {
    let m = cenario(
        &[(0.0, 900.0), (900.0, 1800.0), (1860.0, 2760.0)],
        &[(0.0, 1800.0), (1860.0, 2760.0)],
    );
    assert!(vaos(&m.conferir(1.0).unwrap()).is_empty());
}

#[test]
fn bloco_com_buraco_de_20_dentro_do_vao_sobra_o_maior_trecho() {
    // O buraco dos blocos é de 1820 a 1840, dentro do vão de 1800 a 1860: sobram 20 de cada lado.
    let m = cenario(
        &[(0.0, 900.0), (900.0, 1800.0), (1860.0, 2760.0)],
        &[(0.0, 1820.0), (1840.0, 2760.0)],
    );
    assert_eq!(vaos(&m.conferir(1.0).unwrap()), vec![20.0]);
}

#[test]
fn moveis_sobrepostos_nao_tem_vao() {
    let m = cenario(&[(0.0, 900.0), (800.0, 1700.0)], &[(0.0, 1700.0)]);
    assert!(vaos(&m.conferir(1.0).unwrap()).is_empty());
}

#[test]
fn moveis_encostados_nao_tem_vao() {
    let m = cenario(&[(0.0, 900.0), (900.0, 1800.0)], &[(0.0, 1800.0)]);
    assert!(vaos(&m.conferir(0.0).unwrap()).is_empty());
}

#[test]
fn vao_de_um_milimetro_passa_so_com_tolerancia_menor() {
    // Vão de 1,0 mm: não passa da tolerância de 1,0; passa da de 0,9.
    let m = cenario(&[(0.0, 900.0), (901.0, 1801.0)], &[(0.0, 1801.0)]);
    assert!(vaos(&m.conferir(1.0).unwrap()).is_empty());
    assert_eq!(vaos(&m.conferir(0.9).unwrap()), vec![1.0]);
}

#[test]
fn vao_de_um_e_um_decimo_passa_da_tolerancia_de_um() {
    let m = cenario(&[(0.0, 900.0), (901.1, 1801.1)], &[(0.0, 1801.1)]);
    assert_eq!(vaos(&m.conferir(1.0).unwrap()), vec![1.1]);
    assert!(vaos(&m.conferir(1.1).unwrap()).is_empty());
}

#[test]
fn tres_vaos_saem_da_esquerda_para_a_direita() {
    let m = cenario(
        &[
            (0.0, 900.0),
            (960.0, 1860.0),
            (1920.0, 2820.0),
            (2880.0, 3780.0),
        ],
        &[(0.0, 3780.0)],
    );
    assert_eq!(vaos(&m.conferir(1.0).unwrap()), vec![60.0, 60.0, 60.0]);
}

#[test]
fn aereo_e_balcao_so_formam_vao_onde_os_dois_lados_estao_na_mesma_fatia() {
    // Balcões A (0-900) e C (1920-2820) na altura 2800 a 3500; aéreo B (960-1860) de 4300 a 5000.
    // Na fatia baixa, A e C sobram com um buraco de 1020 (o aéreo não está ali): um vão de 1020.
    // Na fatia do aéreo só ele está: não há vão.
    let mut m = Mundo::novo(COTA);
    let a = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(900.0, 1000.0, 700.0));
    let b = m.movel(
        "B",
        pose_alta(0.0, 960.0, 0.0, 1500.0),
        &caixa(900.0, 1000.0, 700.0),
    );
    let c = m.movel("C", pose(0.0, 1920.0, 0.0), &caixa(900.0, 1000.0, 700.0));
    let blocos = m.remessa(
        &[bloco_em_x(0.0, 2820.0, COTA, 5000.0)],
        Some(Transformacao::identidade()),
        true,
        None,
    );
    m.item(&[(blocos, 0)], &[a, b, c]);
    let conf = m.conferir(1.0).unwrap();
    assert_eq!(vaos(&conf), vec![1020.0]);
}
