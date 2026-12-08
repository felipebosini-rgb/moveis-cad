//! O reforço de canto do padrão (F2c-1, etapa 1): de fábrica (100 mm) não é gravado; mudado é
//! gravado e volta; o arquivo sem o campo abre com 100 mm (mesmo padrão da régua de canto). E o
//! papel `ReforcoDeCanto` grava como `reforco_de_canto` com o nome "Reforço de canto".

use modelo::*;

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).unwrap()
}

#[test]
fn reforco_de_fabrica_nao_e_gravado_e_o_mudado_e_gravado() {
    let texto = serde_json::to_string(&PadraoConstrutivo::default()).unwrap();
    assert!(!texto.contains("reforco_de_canto"), "{texto}");
    let lido: PadraoConstrutivo = serde_json::from_str(&texto).unwrap();
    assert_eq!(lido.reforco_de_canto, mm(100.0));

    let p = PadraoConstrutivo {
        reforco_de_canto: mm(80.0),
        ..PadraoConstrutivo::default()
    };
    let texto = serde_json::to_string(&p).unwrap();
    assert!(texto.contains("\"reforco_de_canto\""), "{texto}");
    assert_eq!(
        serde_json::from_str::<PadraoConstrutivo>(&texto).unwrap(),
        p
    );
}

#[test]
fn json_sem_o_campo_le_100_mm_mesmo_com_padrao_mudado() {
    // Um padrão com reforço 80 gravado, depois sem o campo (o de antes do F2c), abre com 100 mm.
    let p = PadraoConstrutivo {
        reforco_de_canto: mm(80.0),
        ..PadraoConstrutivo::default()
    };
    let mut valor = serde_json::to_value(&p).unwrap();
    valor.as_object_mut().unwrap().remove("reforco_de_canto");
    let lido: PadraoConstrutivo = serde_json::from_value(valor).unwrap();
    assert_eq!(lido.reforco_de_canto, mm(100.0));
}

#[test]
fn papel_reforco_de_canto_grava_com_o_nome_do_tipo_e_a_descricao() {
    let texto = serde_json::to_string(&Papel::ReforcoDeCanto).unwrap();
    assert_eq!(texto, "{\"tipo\":\"reforco_de_canto\"}");
    assert_eq!(Papel::ReforcoDeCanto.descricao(), "Reforço de canto");
    let lido: Papel = serde_json::from_str(&texto).unwrap();
    assert_eq!(lido, Papel::ReforcoDeCanto);
}
