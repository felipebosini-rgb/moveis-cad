//! Teto de memória por objeto da geometria (revisão do PR 85, B1): um elemento com muitos itens
//! mapeados para um mapa grande tem de ser recusado com erro limpo e depressa, antes de montar
//! tudo. Os textos vêm de `comum::mapeado` (nada de fora).

mod comum;

use std::time::{Duration, Instant};

use comum::{mapeado, opcoes};
use leitor_ifc::{Erro, Limite, Opcoes, ler_bytes};

#[test]
fn mapeado_que_passa_do_teto_do_objeto_e_recusado_depressa() {
    // 1000 itens de 20.000 triângulos: 20 milhões num único objeto. Sem o teto de memória isso
    // montava gigabytes antes de conferir os triângulos (2,3 GB com 1000 itens na revisão).
    let bytes = mapeado(1000, 100);
    let inicio = Instant::now();
    let erro = ler_bytes(bytes, &opcoes(true)).unwrap_err();
    let tempo = inicio.elapsed();
    assert!(
        matches!(
            erro,
            Erro::LimiteExcedido {
                qual: Limite::MemoriaPorObjeto,
                ..
            }
        ),
        "{erro:?}"
    );
    assert!(tempo < Duration::from_secs(10), "recusa levou {tempo:?}");
}

#[test]
fn mapeado_dentro_do_teto_e_lido_com_todos_os_triangulos() {
    // 5 itens de 20.000 triângulos: 100.000 no total, longe dos 2 milhões por objeto.
    let leitura = ler_bytes(mapeado(5, 100), &opcoes(true)).expect("dentro do teto");
    assert_eq!(leitura.relatorio.triangulos_total, 100_000);
    assert_eq!(leitura.malhas.len(), 1);
    assert_eq!(leitura.malhas[0].triangulos(), 100_000);
}

#[test]
fn teto_total_de_triangulos_recusa_o_modelo_mesmo_com_um_objeto_dentro_do_teto() {
    // Um objeto de 100.000 triângulos (dentro do teto por objeto) num modelo com teto total de
    // 50.000: a geometria recusa com `TriangulosTotal`.
    let total = Opcoes {
        triangulos_maximos_total: 50_000,
        ..opcoes(true)
    };
    let erro = ler_bytes(mapeado(5, 100), &total).unwrap_err();
    assert!(
        matches!(
            erro,
            Erro::LimiteExcedido {
                qual: Limite::TriangulosTotal,
                limite: 50_000,
                ..
            }
        ),
        "{erro:?}"
    );
}
