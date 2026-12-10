//! Tetos por objeto da geometria (revisão do PR 85, B1 e N1). Um objeto grande demais vira falha
//! dele no relatório, com erro limpo e depressa, e o arquivo segue. Um objeto dentro dos tetos
//! passa, mesmo com muitos itens mapeados: o teto antigo, que somava `live_bytes` a cada junção,
//! recusava `mapeado(1000, 3)`, `mapeado(200, 16)` e `mapeado(30, 100)`, que são legítimos. Os
//! textos vêm de `comum::mapeado` (nada de fora).

mod comum;

use std::time::{Duration, Instant};

use comum::{exportar_exemplo, mapeado, opcoes};
use leitor_ifc::{Opcoes, ler_bytes};

/// `true` se o relatório tem uma falha de elemento na categoria dada (ex.: `memória por objeto`).
fn tem_falha_na_categoria(relatorio: &leitor_ifc::Relatorio, categoria: &str) -> bool {
    relatorio.falhas.keys().any(|k| k.ends_with(categoria))
}

#[test]
fn mapeado_grande_demais_vira_falha_do_objeto_e_depressa() {
    // Revisão do PR 85, B1: 1.000 e 10.000 itens de 20.000 triângulos (20 milhões e 200 milhões
    // num único objeto). A conta de saída (linear) ou o orçamento de trabalho (cresce com o
    // quadrado dos itens) recusa no meio da montagem: o objeto vira falha dele, sem derrubar o
    // arquivo e sem estourar a memória. Medido (release): ~4 s e pico de ~373 MB nos dois casos.
    for itens in [1000, 10_000] {
        let inicio = Instant::now();
        let leitura = ler_bytes(mapeado(itens, 100), &opcoes(true)).expect("o arquivo segue");
        let tempo = inicio.elapsed();
        assert!(leitura.malhas.is_empty(), "{itens} itens");
        assert_eq!(leitura.relatorio.elementos_com_falha, 1, "{itens} itens");
        let falha = &leitura.relatorio.falhas_de_elementos[0];
        assert_eq!(falha.tipo, "IFCBUILDINGELEMENTPROXY");
        assert_eq!(falha.global_id, "1kTvXnbbzCWw8lcMd1dR4o");
        assert!(
            tem_falha_na_categoria(&leitura.relatorio, "memória por objeto")
                || tem_falha_na_categoria(&leitura.relatorio, "trabalho por objeto"),
            "{itens} itens: {:?}",
            leitura.relatorio.falhas
        );
        assert!(
            tempo < Duration::from_secs(10),
            "{itens} itens: recusa levou {tempo:?}"
        );
    }
}

#[test]
fn mapeado_pequeno_com_muitos_itens_passa() {
    // Revisão do PR 85, N1: 1000 itens de 18 triângulos (18.000 no total) e o caso de 200 itens de
    // 512 triângulos. Ambos são legítimos e não podem ser recusados por causa do teto antigo.
    let leitura = ler_bytes(mapeado(1000, 3), &opcoes(true)).expect("ler");
    assert_eq!(
        leitura.relatorio.elementos_com_falha, 0,
        "{:?}",
        leitura.relatorio.falhas
    );
    assert_eq!(leitura.malhas.len(), 1);
    assert_eq!(leitura.malhas[0].triangulos(), 18_000);

    let leitura = ler_bytes(mapeado(200, 16), &opcoes(true)).expect("ler");
    assert_eq!(
        leitura.relatorio.elementos_com_falha, 0,
        "{:?}",
        leitura.relatorio.falhas
    );
    assert_eq!(leitura.malhas[0].triangulos(), 102_400);
}

#[test]
fn mapeado_de_30_itens_de_20_mil_triangulos_passa() {
    // Revisão do PR 85, N1: 30 itens de 20.000 triângulos (600.000 no total). O teto antigo
    // recusava com 833 MB "registrados" para 119 MB de memória real.
    let leitura = ler_bytes(mapeado(30, 100), &opcoes(true)).expect("ler");
    assert_eq!(
        leitura.relatorio.elementos_com_falha, 0,
        "{:?}",
        leitura.relatorio.falhas
    );
    assert_eq!(leitura.malhas[0].triangulos(), 600_000);
}

#[test]
fn orcamento_de_trabalho_pequeno_recusa_o_objeto_com_a_mensagem_de_trabalho() {
    // Cinco itens de 20.000 triângulos copiam ~35 MB na montagem. Com orçamento de 10 MB, o objeto
    // é recusado por trabalho (não por memória), e a mensagem diz que é de cópias.
    let pouco = Opcoes {
        trabalho_maximo_por_objeto: 10 * 1024 * 1024,
        ..opcoes(true)
    };
    let leitura = ler_bytes(mapeado(5, 100), &pouco).expect("o arquivo segue");
    assert!(leitura.malhas.is_empty());
    assert!(
        tem_falha_na_categoria(&leitura.relatorio, "trabalho por objeto"),
        "{:?}",
        leitura.relatorio.falhas
    );
    assert!(
        leitura.relatorio.falhas_de_elementos[0]
            .motivo
            .contains("cópias")
    );
}

#[test]
fn teto_de_memoria_de_saida_recusa_so_o_objeto_com_o_elemento_do_exemplo() {
    // Com teto de 2 triângulos por objeto, a saída permitida é de 504 bytes: os elementos do
    // exemplo passam disso e viram falhas deles. O arquivo inteiro não falha.
    let (bytes, _, _, _) = exportar_exemplo(0);
    let pequeno = Opcoes {
        triangulos_maximos_por_objeto: 2,
        ..opcoes(true)
    };
    let leitura = ler_bytes(bytes, &pequeno).expect("o arquivo segue");
    assert!(leitura.relatorio.elementos_com_falha > 0);
    assert!(
        tem_falha_na_categoria(&leitura.relatorio, "memória por objeto"),
        "{:?}",
        leitura.relatorio.falhas
    );
    assert_eq!(
        leitura.relatorio.elementos_com_falha,
        leitura.relatorio.falhas_de_elementos.len()
            + leitura.relatorio.falhas_de_elementos_omitidas
    );
}

#[test]
fn mapeado_dentro_do_teto_e_lido_com_todos_os_triangulos() {
    // 5 itens de 20.000 triângulos: 100.000 no total, longe dos 2 milhões por objeto.
    let leitura = ler_bytes(mapeado(5, 100), &opcoes(true)).expect("dentro do teto");
    assert_eq!(leitura.relatorio.triangulos_total, 100_000);
    assert_eq!(leitura.malhas.len(), 1);
    assert_eq!(leitura.malhas[0].triangulos(), 100_000);
}
