//! Corte do prédio inteiro (D7, formato 22): o escopo `Predio` no modelo.

use modelo::{
    DefinicaoDeVista, EscalaDaVista, EscopoDaVista, LadoDoOlhar, Nivel, PontoPlanta, Projeto,
    TipoDaVista, VERSAO_FORMATO,
};

#[test]
fn versao_do_formato_e_a_atual() {
    assert_eq!(VERSAO_FORMATO, 27);
}

#[test]
fn escopo_predio_serializa_com_a_etiqueta_predio() {
    let json = serde_json::to_value(EscopoDaVista::Predio).unwrap();
    assert_eq!(json, serde_json::json!({ "tipo": "predio" }));
    let volta: EscopoDaVista = serde_json::from_value(json).unwrap();
    assert_eq!(volta, EscopoDaVista::Predio);
}

#[test]
fn corte_do_predio_ida_e_volta_em_json_e_o_mesmo() {
    let corte = TipoDaVista::Corte {
        escopo: EscopoDaVista::Predio,
        de: PontoPlanta { x: 0.0, y: 0.0 },
        ate: PontoPlanta { x: 4000.0, y: 0.0 },
        olhar: LadoDoOlhar::ParaEsquerda,
    };
    let json = serde_json::to_value(corte).unwrap();
    assert_eq!(json["escopo"], serde_json::json!({ "tipo": "predio" }));
    let volta: TipoDaVista = serde_json::from_value(json).unwrap();
    assert_eq!(volta, corte);
}

#[test]
fn projeto_com_corte_do_predio_passa_na_validacao() {
    let mut projeto = Projeto::novo("Predio");
    projeto
        .transacao("corte do prédio", |tx| {
            for (nome, elevacao, ordem) in [("Térreo", 0.0, 0), ("Superior", 2800.0, 1)] {
                tx.inserir(Nivel {
                    nome: nome.into(),
                    elevacao,
                    pe_direito: 2700.0,
                    ordem,
                    etiquetas: vec![],
                });
            }
            tx.inserir(DefinicaoDeVista::nova(
                "Corte AA",
                EscalaDaVista::PADRAO,
                TipoDaVista::Corte {
                    escopo: EscopoDaVista::Predio,
                    de: PontoPlanta { x: 0.0, y: 0.0 },
                    ate: PontoPlanta { x: 4000.0, y: 0.0 },
                    olhar: LadoDoOlhar::ParaEsquerda,
                },
            ));
            Ok(())
        })
        .expect("o corte do prédio entra na transação");
    projeto
        .validar()
        .expect("o projeto com corte do prédio vale");
}
