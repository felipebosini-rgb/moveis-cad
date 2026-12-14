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

/// Fator por unidade do modelo: entre os fatores que levam o lado para a faixa plausível (50 a
/// 10 000 mm), vence o de resultado mais próximo de 1000 mm (escala logarítmica).
#[test]
fn fator_por_unidade_do_modelo() {
    // Metro lido como mm: 2,4 m → 2 400 mm (×1000; ×25,4 daria 61 mm e ×100 daria 240 mm).
    assert_eq!(inspecao::fator_de_escala_sugerido(2.4), Some(1000.0));
    // Centímetro lido como mm: 240 cm → 2 400 mm (×10). O B06 nem dispara com 240 mm.
    assert_eq!(inspecao::fator_de_escala_sugerido(240.0), Some(10.0));
    // Mm lido como metro: 2 400 m → 2 400 mm (×0,001).
    assert_eq!(inspecao::fator_de_escala_sugerido(2_400_000.0), Some(0.001));
    // Centímetro lido como metro: 240 m → 2 400 mm (×0,01, e não ×0,001, que dá 240 mm).
    assert_eq!(inspecao::fator_de_escala_sugerido(240_000.0), Some(0.01));
    // Polegada lida como metro: 39,37 in → 1 000 mm (×0,0254).
    assert_eq!(inspecao::fator_de_escala_sugerido(39_370.0), Some(0.0254));
    // Sem fator plausível.
    assert_eq!(inspecao::fator_de_escala_sugerido(0.01), None);
}

/// Cm lido como metro no exame: a caixa de 240 000 × 60 000 × 200 000 mm (240 × 60 × 200 m) pede
/// ×0,01, e a sugestão é 2 400 mm.
#[test]
fn cm_lido_como_metro_sugere_centesimo() {
    assert_eq!(
        fator_sugerido(240_000.0, 60_000.0, 200_000.0),
        Some(0.01),
        "um móvel de 2,4 m em cm lido como metro deveria sugerir ×0,01 (e não ×0,001)"
    );
}

/// Mm lido como mm: caixa de 2 400 × 600 × 2 000 mm está na faixa normal. O B06 não aparece, e não
/// há sugestão de escala.
#[test]
fn mm_lido_como_mm_nao_pede_escala() {
    assert_eq!(fator_sugerido(2400.0, 600.0, 2000.0), None);
}
