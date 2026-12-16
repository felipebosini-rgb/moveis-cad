//! JSON fixo do formato 22 (revisão do PR 143, R8): as variantes novas do corte do prédio, da planta
//! do caderno e das cotas ligadas a nível, laje, forro e cobertura. Mudar um nome aqui é mudar o
//! formato gravado no `.axarq`: só com nova versão e conversor. O exemplo `exemplo-v22.axarq` (no
//! `arquivo`) congela o restante.

use modelo::{ConteudoDaPlanta, EscopoDaVista, Id, Nivel, ReferenciaObjeto, TipoDaVista, Uuid};

#[test]
fn escopo_predio_tem_o_json_fixo_do_formato_22() {
    let json = serde_json::to_value(EscopoDaVista::Predio).unwrap();
    assert_eq!(json, serde_json::json!({"tipo": "predio"}));
    let lido: EscopoDaVista = serde_json::from_str(r#"{"tipo":"predio"}"#).unwrap();
    assert_eq!(lido, EscopoDaVista::Predio);
}

#[test]
fn referencias_de_nivel_laje_forro_e_cobertura_tem_o_json_fixo() {
    let casos = [
        (
            ReferenciaObjeto::Nivel {
                topo: false,
                fim: false,
            },
            r#"{"tipo":"nivel","topo":false,"fim":false}"#,
        ),
        (
            ReferenciaObjeto::Nivel {
                topo: true,
                fim: true,
            },
            r#"{"tipo":"nivel","topo":true,"fim":true}"#,
        ),
        (
            ReferenciaObjeto::Laje {
                topo: true,
                fim: false,
            },
            r#"{"tipo":"laje","topo":true,"fim":false}"#,
        ),
        (
            ReferenciaObjeto::Forro {
                topo: false,
                fim: true,
            },
            r#"{"tipo":"forro","topo":false,"fim":true}"#,
        ),
        (
            ReferenciaObjeto::Cobertura {
                topo: true,
                fim: false,
            },
            r#"{"tipo":"cobertura","topo":true,"fim":false}"#,
        ),
    ];
    for (referencia, texto) in casos {
        let json = serde_json::to_value(referencia).unwrap();
        assert_eq!(
            json,
            serde_json::from_str::<serde_json::Value>(texto).unwrap()
        );
        let lido: ReferenciaObjeto = serde_json::from_str(texto).unwrap();
        assert_eq!(lido, referencia, "o JSON fixo volta para a mesma variante");
    }
}

#[test]
fn planta_do_caderno_tem_o_json_fixo_de_cada_conteudo() {
    let nivel: Id<Nivel> = Id::de_uuid(Uuid::from_u128(0x2a));
    for (conteudo, etiqueta) in [
        (ConteudoDaPlanta::SemMoveis, "sem_moveis"),
        (ConteudoDaPlanta::DemolirEConstruir, "demolir_e_construir"),
        (ConteudoDaPlanta::Pontos, "pontos"),
    ] {
        let tipo = TipoDaVista::PlantaDoCaderno {
            escopo: EscopoDaVista::Nivel { nivel: Some(nivel) },
            conteudo,
        };
        let texto = format!(
            r#"{{"tipo":"planta_do_caderno","escopo":{{"tipo":"nivel","nivel":"00000000-0000-0000-0000-00000000002a"}},"conteudo":"{etiqueta}"}}"#
        );
        assert_eq!(
            serde_json::to_value(tipo).unwrap(),
            serde_json::from_str::<serde_json::Value>(&texto).unwrap()
        );
        let lido: TipoDaVista = serde_json::from_str(&texto).unwrap();
        assert_eq!(lido, tipo);
    }
}

#[test]
fn corte_do_predio_tem_o_json_fixo() {
    let corte = TipoDaVista::Corte {
        escopo: EscopoDaVista::Predio,
        de: modelo::PontoPlanta { x: 0.0, y: 0.0 },
        ate: modelo::PontoPlanta { x: 4000.0, y: 0.0 },
        olhar: modelo::LadoDoOlhar::ParaEsquerda,
    };
    let texto = r#"{"tipo":"corte","escopo":{"tipo":"predio"},"de":{"x":0.0,"y":0.0},"ate":{"x":4000.0,"y":0.0},"olhar":"para_esquerda"}"#;
    assert_eq!(
        serde_json::to_value(corte).unwrap(),
        serde_json::from_str::<serde_json::Value>(texto).unwrap()
    );
    let lido: TipoDaVista = serde_json::from_str(texto).unwrap();
    assert_eq!(lido, corte);
}
