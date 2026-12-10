//! Teto de aberturas por elemento (revisão do PR 85, N2). Com vazios ligados, o recorte de um
//! elemento não consulta o cancelamento, e o tempo cresce depressa com o número de aberturas (500
//! aberturas: 12 s; 1000: 183 s). Acima de `Opcoes::aberturas_maximas_por_hospedeiro` (256) o
//! elemento sai da malha **sem** os vazios e o relatório avisa. Os textos vêm de `comum`.

mod comum;

use std::time::{Duration, Instant};

use comum::{opcoes, parede_com_aberturas};
use leitor_ifc::{MalhaLida, Opcoes, ler_bytes};

/// Caixa da parede sem furos, em mm: 100 m x 200 mm x 3 m.
const CAIXA_DA_PAREDE: [f64; 6] = [-50_000.0, -100.0, 0.0, 50_000.0, 100.0, 3_000.0];

fn parede(malhas: &[MalhaLida]) -> &MalhaLida {
    malhas
        .iter()
        .find(|m| m.tipo_ifc == "IFCWALL")
        .expect("a parede tem malha")
}

#[test]
fn parede_com_256_aberturas_recebe_os_vazios() {
    // No teto: os vazios são aplicados (a malha tem mais que os 12 triângulos da caixa).
    let leitura = ler_bytes(parede_com_aberturas(256), &opcoes(true)).expect("ler");
    assert_eq!(leitura.relatorio.elementos_sem_vazios, 0);
    assert!(
        leitura
            .relatorio
            .avisos
            .iter()
            .all(|a| !a.contains("sem os vazios"))
    );
    assert!(parede(&leitura.malhas).triangulos() > 12);
}

#[test]
fn parede_com_300_aberturas_sai_sem_vazios_com_aviso_e_depressa() {
    let inicio = Instant::now();
    let leitura = ler_bytes(parede_com_aberturas(300), &opcoes(true)).expect("ler");
    let tempo = inicio.elapsed();
    assert!(tempo < Duration::from_secs(10), "levou {tempo:?}");
    assert_eq!(leitura.relatorio.elementos_sem_vazios, 1);
    assert!(
        leitura
            .relatorio
            .avisos
            .iter()
            .any(|a| a.contains("300") && a.contains("sem os vazios")),
        "{:?}",
        leitura.relatorio.avisos
    );
    // Sem vazios, a parede é a caixa inteira: 12 triângulos, e a caixa da parede sem furos.
    let parede = parede(&leitura.malhas);
    assert_eq!(parede.triangulos(), 12);
    let c = parede.caixa_mm;
    let caixa = [
        c.minimo[0],
        c.minimo[1],
        c.minimo[2],
        c.maximo[0],
        c.maximo[1],
        c.maximo[2],
    ];
    for (lido, esperado) in caixa.iter().zip(CAIXA_DA_PAREDE) {
        assert!((lido - esperado).abs() < 0.01, "{caixa:?}");
    }
}

#[test]
fn teto_de_aberturas_configuravel() {
    // Com o teto em 10, a parede de 11 aberturas sai sem vazios; a de 10 recebe os vazios.
    let baixo = Opcoes {
        aberturas_maximas_por_hospedeiro: 10,
        ..opcoes(true)
    };
    let sai = ler_bytes(parede_com_aberturas(11), &baixo).expect("ler");
    assert_eq!(sai.relatorio.elementos_sem_vazios, 1);
    let fica = ler_bytes(parede_com_aberturas(10), &baixo).expect("ler");
    assert_eq!(fica.relatorio.elementos_sem_vazios, 0);
}
