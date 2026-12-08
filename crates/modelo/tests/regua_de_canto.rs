//! A régua do canto do padrão (F2b-1): de fábrica (50 mm) não é gravada; mudada, é gravada e
//! volta; e o arquivo sem o campo abre com a de fábrica.

use modelo::*;

#[test]
fn regua_de_fabrica_nao_e_gravada_e_a_mudada_e_gravada() {
    let texto = serde_json::to_string(&PadraoConstrutivo::default()).unwrap();
    assert!(!texto.contains("regua_de_canto"), "{texto}");
    let lido: PadraoConstrutivo = serde_json::from_str(&texto).unwrap();
    assert_eq!(lido.regua_de_canto, Medida::de_mm(50.0).unwrap());

    let p = PadraoConstrutivo {
        regua_de_canto: Medida::de_mm(30.0).unwrap(),
        ..PadraoConstrutivo::default()
    };
    let texto = serde_json::to_string(&p).unwrap();
    assert!(texto.contains("\"regua_de_canto\""), "{texto}");
    assert_eq!(
        serde_json::from_str::<PadraoConstrutivo>(&texto).unwrap(),
        p
    );
}

#[test]
fn json_sem_o_campo_le_50_mm_mesmo_com_padrao_mudado() {
    // Um arquivo com régua 30 gravada, depois sem o campo (o de antes da régua), abre com 50 mm.
    let p = PadraoConstrutivo {
        regua_de_canto: Medida::de_mm(30.0).unwrap(),
        ..PadraoConstrutivo::default()
    };
    let mut valor = serde_json::to_value(&p).unwrap();
    valor.as_object_mut().unwrap().remove("regua_de_canto");
    let lido: PadraoConstrutivo = serde_json::from_value(valor).unwrap();
    assert_eq!(lido.regua_de_canto, Medida::de_mm(50.0).unwrap());
}
