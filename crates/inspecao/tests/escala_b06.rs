//! Sugestão de escala do B06 (N7): o fator sugerido leva a maior dimensão para a faixa plausível
//! do móvel. Um guarda-roupa de 2,4 m modelado em metros (e lido como mm) pede ×1000, e não ×25,4.

use importador::recursos::SemRecursos;
use importador::{Opcoes, ler_bytes};
use inspecao::{Codigo, RegrasDeInspecao, inspecionar};

/// Caixa `a × b × c` no arquivo (o leitor de OBJ, sem unidade informada, lê como mm).
fn obj_caixa(a: f64, b: f64, c: f64) -> Vec<u8> {
    let mut obj = String::from("o Caixa\n");
    let vs = [
        [0.0, 0.0, 0.0],
        [a, 0.0, 0.0],
        [a, b, 0.0],
        [0.0, b, 0.0],
        [0.0, 0.0, c],
        [a, 0.0, c],
        [a, b, c],
        [0.0, b, c],
    ];
    for v in vs {
        obj.push_str(&format!("v {} {} {}\n", v[0], v[1], v[2]));
    }
    for f in [
        "1 3 2", "1 4 3", "5 6 7", "5 7 8", "1 2 6", "1 6 5", "2 3 7", "2 7 6", "3 4 8", "3 8 7",
        "4 1 5", "4 5 8",
    ] {
        obj.push_str(&format!("f {f}\n"));
    }
    obj.into_bytes()
}

/// Fator sugerido pelo B06 para a caixa dada, ou `None` se o B06 não apareceu.
fn fator_sugerido(a: f64, b: f64, c: f64) -> Option<f64> {
    let cena = ler_bytes(
        importador::Formato::Obj,
        &obj_caixa(a, b, c),
        &SemRecursos,
        &Opcoes::default(),
    )
    .expect("ler OBJ");
    let laudo = inspecionar(&cena, &RegrasDeInspecao::padrao());
    let b06 = laudo.achados.iter().find(|a| a.codigo == Codigo::B06)?;
    b06.dados_extras
        .as_ref()
        .and_then(|d| d.get("fator_sugerido"))
        .and_then(serde_json::Value::as_f64)
}

/// Metro: guarda-roupa de 2,4 m (2,0 × 0,6 × 2,4) lido como mm. Sugere ×1000 (2 400 mm), e não
/// ×25,4 (61 mm), que a ordem antiga dava.
#[test]
fn guarda_roupa_em_metros_lido_como_mm_sugere_mil() {
    assert_eq!(
        fator_sugerido(2.0, 0.6, 2.4),
        Some(1000.0),
        "um guarda-roupa de 2,4 m em metros deveria sugerir ×1000 (e não ×25,4, que dá 61 mm)"
    );
}

/// Metro: armário de 50 cm (0,5 × 0,3 × 0,2) lido como mm. Sugere ×1000 (500 mm). A ordem antiga
/// achava ×100 (50 mm) antes.
#[test]
fn armario_de_meio_metro_lido_como_mm_sugere_mil() {
    assert_eq!(fator_sugerido(0.5, 0.3, 0.2), Some(1000.0));
}

/// Mm lido como metro: caixa de 2 400 × 600 × 2 000 mm lida como se fosse em metros (a dimensão
/// passa de 50 m). Sugere ×0,001 (2 400 mm).
#[test]
fn mm_lido_como_metro_sugere_milesimo() {
    assert_eq!(
        fator_sugerido(2_400_000.0, 600_000.0, 2_000_000.0),
        Some(0.001)
    );
}

/// Ordem de preferência: onde mais de um fator cai na faixa plausível, vence o mais simples
/// (×1000 para metro, depois ×10 para centímetro, ×25,4 para polegada e as potências de dez).
#[test]
fn fator_escolhe_pela_ordem_de_preferencia() {
    // Metro: 2,4 m lido como mm (×1000 → 2 400 mm).
    assert_eq!(inspecao::fator_de_escala_sugerido(2.4), Some(1000.0));
    // Centímetro: 20 lido como mm; ×1000 sai da faixa (20 000 mm), ×10 cai nela (200 mm).
    assert_eq!(inspecao::fator_de_escala_sugerido(20.0), Some(10.0));
    // Polegada: 40 lido como mm; ×10 (400 mm) já é plausível, então vence por ser mais simples.
    assert_eq!(inspecao::fator_de_escala_sugerido(40.0), Some(10.0));
    // Mm lido como metro: a dimensão passa de 50 m; só ×0,001 traz para a faixa.
    assert_eq!(inspecao::fator_de_escala_sugerido(2_400_000.0), Some(0.001));
    // Sem fator plausível.
    assert_eq!(inspecao::fator_de_escala_sugerido(0.01), None);
}
