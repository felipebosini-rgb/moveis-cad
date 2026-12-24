//! JSON fixo da vista de detalhamento de marcenaria e da ligação de cota a chapa (D8, formato 26):
//! mudar um nome aqui é mudar o formato gravado no `.axarq`. O exemplo `exemplo-v26.axarq` (no
//! `arquivo`) congela o restante.

use modelo::{
    Chapa, ConteudoDaMarcenaria, Id, IdQualquer, Medida, Movel, NomeTabela, ReferenciaObjeto,
    TipoDaVista, Uuid,
};

fn fixo<T>(n: u128) -> Id<T> {
    Id::de_uuid(Uuid::from_u128(n))
}

#[test]
fn cada_conteudo_de_marcenaria_tem_o_json_fixo() {
    let casos = [
        (ConteudoDaMarcenaria::Externa, r#"{"tipo":"externa"}"#),
        (
            ConteudoDaMarcenaria::Interna { trecho: 1 },
            r#"{"tipo":"interna","trecho":1}"#,
        ),
        (
            ConteudoDaMarcenaria::Corte {
                trecho: 0,
                posicao: None,
            },
            r#"{"tipo":"corte","trecho":0}"#,
        ),
        (
            ConteudoDaMarcenaria::Corte {
                trecho: 1,
                posicao: Some(Medida::de_mm(600.5).unwrap()),
            },
            r#"{"tipo":"corte","trecho":1,"posicao":600.5}"#,
        ),
        (
            ConteudoDaMarcenaria::QuadroDePecas { pagina: 2 },
            r#"{"tipo":"quadro_de_pecas","pagina":2}"#,
        ),
        (
            ConteudoDaMarcenaria::QuadroDeFerragens { pagina: 0 },
            r#"{"tipo":"quadro_de_ferragens","pagina":0}"#,
        ),
    ];
    for (conteudo, texto) in casos {
        let json = serde_json::to_string(&conteudo).unwrap();
        assert_eq!(json, texto, "{conteudo:?}");
        let lido: ConteudoDaMarcenaria = serde_json::from_str(texto).unwrap();
        assert_eq!(lido, conteudo);
    }
}

#[test]
fn ficha_de_peca_leva_o_id_da_chapa() {
    let chapa: Id<Chapa> = fixo(0x500);
    let conteudo = ConteudoDaMarcenaria::FichaDePeca { chapa };
    let json = serde_json::to_value(conteudo).unwrap();
    assert_eq!(
        json,
        serde_json::json!({"tipo": "ficha_de_peca", "chapa": chapa.uuid().to_string()})
    );
    let lido: ConteudoDaMarcenaria = serde_json::from_value(json).unwrap();
    assert_eq!(lido, conteudo);
}

#[test]
fn posicao_do_corte_some_do_json_quando_nao_ha() {
    // Sem posição, o campo não aparece (o arquivo de quem não usa a novidade não muda por ela).
    let sem = serde_json::to_value(ConteudoDaMarcenaria::Corte {
        trecho: 0,
        posicao: None,
    })
    .unwrap();
    assert!(sem.get("posicao").is_none(), "{sem}");
    // Lido sem o campo, o corte sai sem posição.
    let lido: ConteudoDaMarcenaria =
        serde_json::from_str(r#"{"tipo":"corte","trecho":0}"#).unwrap();
    assert_eq!(
        lido,
        ConteudoDaMarcenaria::Corte {
            trecho: 0,
            posicao: None
        }
    );
}

#[test]
fn conteudo_desconhecido_e_recusado() {
    for ruim in [
        r#"{"tipo":"inventado"}"#,
        r#"{"tipo":"quadro_de_pecas"}"#,
        r#"{"tipo":"interna","trecho":-1}"#,
        r#"{"tipo":"corte","trecho":0,"posicao":"meio"}"#,
        r#"{"trecho":0}"#,
    ] {
        let r: Result<ConteudoDaMarcenaria, _> = serde_json::from_str(ruim);
        assert!(r.is_err(), "{ruim} devia ser recusado");
    }
}

#[test]
fn vista_de_marcenaria_tem_o_json_fixo_e_vai_e_volta() {
    let movel: Id<Movel> = fixo(0x78);
    let vista = TipoDaVista::DetalheDeMarcenaria {
        movel,
        conteudo: ConteudoDaMarcenaria::Externa,
    };
    let json = serde_json::to_value(vista).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "tipo": "detalhe_de_marcenaria",
            "movel": movel.uuid().to_string(),
            "conteudo": {"tipo": "externa"},
        })
    );
    let lido: TipoDaVista = serde_json::from_value(json).unwrap();
    assert_eq!(lido, vista);
    assert_eq!(vista.rotulo(), "Externa do móvel");
    assert_eq!(
        TipoDaVista::DetalheDeMarcenaria {
            movel,
            conteudo: ConteudoDaMarcenaria::FichaDePeca { chapa: fixo(0x500) },
        }
        .rotulo(),
        "Ficha de peça"
    );
}

#[test]
fn ligacao_de_cota_a_canto_de_chapa_tem_o_json_fixo() {
    let r = ReferenciaObjeto::Chapa {
        x_max: true,
        y_max: false,
        z_max: true,
    };
    let json = serde_json::to_value(r).unwrap();
    assert_eq!(
        json,
        serde_json::json!({"tipo": "chapa", "x_max": true, "y_max": false, "z_max": true})
    );
    let lido: ReferenciaObjeto = serde_json::from_value(json).unwrap();
    assert_eq!(lido, r);

    // A tabela da chapa é `chapas` no objeto da ligação.
    let objeto = IdQualquer {
        tabela: NomeTabela::Chapas,
        id: Uuid::from_u128(0x500),
    };
    let json = serde_json::to_value(objeto).unwrap();
    assert_eq!(json["tabela"], "chapas");
}
