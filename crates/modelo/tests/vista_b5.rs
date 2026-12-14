//! B5 do Modo Arquitetura: as duas vistas novas (planta de forro e paginação de piso) no modelo.

use modelo::{DefinicaoDeVista, EscalaDaVista, EscopoDaVista, Nivel, Projeto, TipoDaVista};

/// O projeto com a vista. A transação já confere o projeto: um módulo inválido pode nem entrar.
fn projeto_com_vista(tipo: TipoDaVista) -> Result<Projeto, modelo::Erro> {
    let mut projeto = Projeto::novo("Vistas B5");
    projeto
        .transacao("vista", |tx| {
            tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            tx.inserir(DefinicaoDeVista::nova(
                "Vista B5",
                EscalaDaVista::PADRAO,
                tipo,
            ));
            Ok(())
        })
        .map(|_| projeto)
}

#[test]
fn paginacao_de_piso_com_modulo_valido_passa_na_validacao() {
    let tipo = TipoDaVista::PaginacaoDePiso {
        escopo: EscopoDaVista::Nivel { nivel: None },
        largura_mm: 600.0,
        altura_mm: 600.0,
    };
    projeto_com_vista(tipo)
        .expect("módulo 600 x 600 entra na transação")
        .validar()
        .expect("módulo 600 x 600 vale");
}

#[test]
fn paginacao_de_piso_com_modulo_fora_da_faixa_nao_passa() {
    for (l, a) in [
        (0.0, 600.0),
        (600.0, 5.0),
        (20_000.0, 600.0),
        (600.0, f64::NAN),
    ] {
        let tipo = TipoDaVista::PaginacaoDePiso {
            escopo: EscopoDaVista::Nivel { nivel: None },
            largura_mm: l,
            altura_mm: a,
        };
        assert!(
            projeto_com_vista(tipo).map_or(true, |p| p.validar().is_err()),
            "módulo {l} x {a} devia ser recusado"
        );
    }
}

#[test]
fn rotulos_das_vistas_novas() {
    assert_eq!(
        TipoDaVista::PlantaDeForro {
            escopo: EscopoDaVista::Nivel { nivel: None }
        }
        .rotulo(),
        "Planta de forro"
    );
    assert_eq!(
        TipoDaVista::PaginacaoDePiso {
            escopo: EscopoDaVista::Nivel { nivel: None },
            largura_mm: 600.0,
            altura_mm: 600.0,
        }
        .rotulo(),
        "Paginação de piso"
    );
}

/// Formato gravado no `.axarq` v21: o JSON destas duas vistas não pode mudar sem subir a versão.
#[test]
fn vistas_b5_tem_o_json_fixo_do_formato_v21() {
    let escopo = EscopoDaVista::Nivel { nivel: None };
    let forro = TipoDaVista::PlantaDeForro { escopo };
    let piso = TipoDaVista::PaginacaoDePiso {
        escopo,
        largura_mm: 600.0,
        altura_mm: 600.0,
    };
    assert_eq!(
        serde_json::to_value(forro).unwrap(),
        serde_json::json!({"tipo": "planta_de_forro", "escopo": {"tipo": "nivel", "nivel": null}})
    );
    assert_eq!(
        serde_json::to_value(piso).unwrap(),
        serde_json::json!({
            "tipo": "paginacao_de_piso",
            "escopo": {"tipo": "nivel", "nivel": null},
            "largura_mm": 600.0,
            "altura_mm": 600.0
        })
    );
    // E o JSON antigo, escrito à mão, volta para a mesma variante.
    let lido: TipoDaVista = serde_json::from_str(
        r#"{"tipo":"paginacao_de_piso","escopo":{"tipo":"nivel","nivel":null},"largura_mm":600.0,"altura_mm":600.0}"#,
    )
    .unwrap();
    assert_eq!(lido, piso);
}
