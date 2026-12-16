//! Planta do caderno (D7, formato 22): a variante `PlantaDoCaderno` e o `ConteudoDaPlanta` vão e
//! voltam em JSON, cada um com a etiqueta dele.

use modelo::{ConteudoDaPlanta, EscopoDaVista, Id, Nivel, TipoDaVista};

#[test]
fn conteudo_da_planta_tem_etiqueta_em_snake_case_e_volta() {
    for (conteudo, etiqueta) in [
        (ConteudoDaPlanta::SemMoveis, "sem_moveis"),
        (ConteudoDaPlanta::DemolirEConstruir, "demolir_e_construir"),
        (ConteudoDaPlanta::Pontos, "pontos"),
    ] {
        let json = serde_json::to_value(conteudo).expect("serializa");
        assert_eq!(json, serde_json::json!(etiqueta));
        let volta: ConteudoDaPlanta = serde_json::from_value(json).expect("lê");
        assert_eq!(volta, conteudo);
    }
}

#[test]
fn planta_do_caderno_ida_e_volta_com_o_tipo_da_etiqueta() {
    let nivel = Id::<Nivel>::novo();
    let tipo = TipoDaVista::PlantaDoCaderno {
        escopo: EscopoDaVista::Nivel { nivel: Some(nivel) },
        conteudo: ConteudoDaPlanta::DemolirEConstruir,
    };
    let json = serde_json::to_value(tipo).expect("serializa");
    assert_eq!(json["tipo"], "planta_do_caderno");
    assert_eq!(json["conteudo"], "demolir_e_construir");
    let volta: TipoDaVista = serde_json::from_value(json).expect("lê");
    assert_eq!(volta, tipo);
    assert_eq!(tipo.rotulo(), "Planta do caderno");
}
