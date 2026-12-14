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

/// Fator por ordem fixa de preferência, na função pura. Objeto PEQUENO demais percorre ×1000, ×10,
/// ×25,4, ×100; GRANDE demais percorre ×0,01, ×0,001, ×0,0254, ×0,1. Vence o primeiro que cai em
/// 50 a 10 000 mm.
#[test]
fn fator_por_unidade_do_modelo() {
    use inspecao::DesvioDeEscala::{Grande, Pequeno};
    // Metro lido como mm: 2,4 mm lidos → 2 400 mm (×1000; ×25,4 daria 61 mm e ×100 daria 240 mm).
    assert_eq!(
        inspecao::fator_de_escala_sugerido(2.4, Pequeno),
        Some(1000.0)
    );
    // Centímetro lido como mm: 240 cm lidos como 240 mm → 2 400 mm (×10; ×1000 daria 240 000 mm).
    assert_eq!(
        inspecao::fator_de_escala_sugerido(240.0, Pequeno),
        Some(10.0)
    );
    // Mm lido como metro: 2 400 000 mm → 2 400 mm (×0,001; ×0,01 daria 24 000 mm, fora da faixa).
    assert_eq!(
        inspecao::fator_de_escala_sugerido(2_400_000.0, Grande),
        Some(0.001)
    );
    // Centímetro lido como metro: 240 000 mm → 2 400 mm (×0,01, e não ×0,001, que dá 240 mm).
    assert_eq!(
        inspecao::fator_de_escala_sugerido(240_000.0, Grande),
        Some(0.01)
    );
    // Polegada lida como metro: 39 370 mm → 393,7 mm com ×0,01. Ambíguo: a ordem prefere cm.
    assert_eq!(
        inspecao::fator_de_escala_sugerido(39_370.0, Grande),
        Some(0.01)
    );
    // Nenhum fator da ordem cai na faixa. 0,01 mm, pequeno: com ×1000, ×10, ×25,4 e ×100 vira 10,
    // 0,1, 0,254 e 1 mm. 1e8 mm, grande: com ×0,01, ×0,001, ×0,0254 e ×0,1 vira 1e6, 1e5, 2,54e6 e
    // 1e7 mm.
    assert_eq!(inspecao::fator_de_escala_sugerido(0.01, Pequeno), None);
    assert_eq!(inspecao::fator_de_escala_sugerido(1.0e8, Grande), None);
    // Ordem só vale para o desvio dado: 2 400 mm já cabe na faixa, e nenhum fator pequeno o tira
    // dela para um resultado plausível (×1000 → 2,4 milhões; ×10 → 24 000; ×25,4 e ×100 também
    // ficam fora).
    assert_eq!(inspecao::fator_de_escala_sugerido(2400.0, Pequeno), None);
}

/// Polegada e centímetro são ambíguos pelo valor. Polegada lida como mm de 94,49: ×1000 daria
/// 94 490 mm (fora), ×10 dá 944,9 mm (dentro). A ordem prefere cm, então a sugestão é ×10.
#[test]
fn polegada_lida_como_mm_e_ambigua_e_a_ordem_prefere_cm() {
    assert_eq!(
        inspecao::fator_de_escala_sugerido(94.49, inspecao::DesvioDeEscala::Pequeno),
        Some(10.0)
    );
}

/// Objeto de 4,9 mm (lido como mm, mas na verdade em metros): sugere ×1000 (4 900 mm). A regra
/// antiga, pela distância ao mil, dava ×100 (490 mm).
#[test]
fn objeto_de_4_9_lido_como_mm_sugere_mil_e_nao_cem() {
    assert_eq!(fator_sugerido(4.9, 1.0, 0.5), Some(1000.0));
    assert_eq!(
        inspecao::fator_de_escala_sugerido(4.9, inspecao::DesvioDeEscala::Pequeno),
        Some(1000.0)
    );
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
