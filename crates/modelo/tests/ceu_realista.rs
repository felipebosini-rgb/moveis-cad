//! O céu do modo Realista guardado no projeto (PR 4 do acervo): o campo opcional `ceu_realista` de
//! `Meta`. Um projeto sem o campo grava o mesmo JSON de antes; a ida e volta mantém o céu; o giro e o
//! id são validados na transação (e na leitura), com NaN, negativo, 360 ou id vazio ou grande demais
//! recusados.

use modelo::{CeuDoProjeto, MAX_CARACTERES_DO_CEU, Projeto};

/// Grava `ceu` no projeto numa transação e devolve o resultado da transação.
fn gravar_ceu(p: &mut Projeto, ceu: Option<CeuDoProjeto>) -> Result<(), modelo::Erro> {
    p.transacao("céu do Realista", |tx| {
        tx.alterar_meta(|m| m.ceu_realista = ceu.clone());
        Ok(())
    })
    .map(|_| ())
}

fn ceu(acervo: Option<&str>, rotacao_graus: f64) -> CeuDoProjeto {
    CeuDoProjeto {
        acervo: acervo.map(str::to_owned),
        rotacao_graus,
    }
}

#[test]
fn projeto_sem_ceu_grava_o_mesmo_json_de_antes() {
    let p = Projeto::novo("Cozinha");
    let json = serde_json::to_string_pretty(&p).unwrap();
    assert!(!json.contains("ceu_realista"), "{json}");
    let relido: Projeto = serde_json::from_str(&json).unwrap();
    assert_eq!(relido.meta().ceu_realista, None);
    assert_eq!(serde_json::to_string_pretty(&relido).unwrap(), json);
}

#[test]
fn arquivo_antigo_sem_o_campo_abre_sem_ceu_e_regrava_igual() {
    // Um JSON sem `ceu_realista` (versão anterior do PR): abre, não ganha o campo e regrava igual.
    let antigo = serde_json::to_string_pretty(&Projeto::novo("Sala")).unwrap();
    assert!(!antigo.contains("ceu_realista"));
    let p: Projeto = serde_json::from_str(&antigo).unwrap();
    assert_eq!(p.meta().ceu_realista, None);
    assert_eq!(serde_json::to_string_pretty(&p).unwrap(), antigo);
}

#[test]
fn ceu_do_acervo_faz_ida_e_volta_sem_copiar_a_imagem() {
    let mut p = Projeto::novo("Sala");
    gravar_ceu(&mut p, Some(ceu(Some("polyhaven/quarry_01"), 90.5))).unwrap();
    let json = serde_json::to_string_pretty(&p).unwrap();
    assert!(json.contains("\"ceu_realista\""), "{json}");
    assert!(
        json.contains("\"acervo\": \"polyhaven/quarry_01\""),
        "{json}"
    );
    assert!(json.contains("\"rotacao_graus\": 90.5"), "{json}");
    let relido: Projeto = serde_json::from_str(&json).unwrap();
    assert_eq!(
        relido.meta().ceu_realista,
        Some(ceu(Some("polyhaven/quarry_01"), 90.5))
    );
    assert_eq!(serde_json::to_string_pretty(&relido).unwrap(), json);
}

#[test]
fn calculado_com_giro_zero_nao_grava_nada_do_giro() {
    // O céu calculado (sem id) e sem giro: só o objeto vazio, e o giro (zero) não entra no JSON.
    let mut p = Projeto::novo("Sala");
    gravar_ceu(&mut p, Some(ceu(None, 0.0))).unwrap();
    let json = serde_json::to_string_pretty(&p).unwrap();
    assert!(json.contains("\"ceu_realista\": {}"), "{json}");
    assert!(!json.contains("rotacao_graus"), "{json}");
    let relido: Projeto = serde_json::from_str(&json).unwrap();
    assert_eq!(relido.meta().ceu_realista, Some(ceu(None, 0.0)));
}

#[test]
fn giro_ausente_no_arquivo_vale_zero() {
    let mut valor: serde_json::Value =
        serde_json::from_str(&serde_json::to_string(&Projeto::novo("x")).unwrap()).unwrap();
    valor["meta"]["ceu_realista"] = serde_json::json!({"acervo": "ambientcg/Sky01"});
    let p: Projeto = serde_json::from_value(valor).unwrap();
    assert_eq!(
        p.meta().ceu_realista,
        Some(ceu(Some("ambientcg/Sky01"), 0.0))
    );
}

#[test]
fn giro_nan_negativo_ou_de_360_graus_e_recusado_na_transacao() {
    let mut p = Projeto::novo("Sala");
    for ruim in [f64::NAN, f64::INFINITY, -0.5, 360.0, 720.0] {
        let antes = p.clone();
        assert!(
            gravar_ceu(&mut p, Some(ceu(Some("polyhaven/quarry_01"), ruim))).is_err(),
            "giro {ruim} deveria ser recusado"
        );
        assert_eq!(p, antes, "a transação recusada não muda o projeto");
    }
}

#[test]
fn giro_dentro_da_faixa_e_aceito() {
    let mut p = Projeto::novo("Sala");
    for bom in [0.0, 0.25, 180.0, 359.999] {
        gravar_ceu(&mut p, Some(ceu(None, bom))).unwrap();
        assert_eq!(p.meta().ceu_realista, Some(ceu(None, bom)));
    }
}

#[test]
fn id_vazio_ou_grande_demais_e_recusado() {
    let mut p = Projeto::novo("Sala");
    assert!(gravar_ceu(&mut p, Some(ceu(Some(""), 0.0))).is_err());
    assert!(gravar_ceu(&mut p, Some(ceu(Some("   "), 0.0))).is_err());
    let grande = "a".repeat(MAX_CARACTERES_DO_CEU + 1);
    assert!(gravar_ceu(&mut p, Some(ceu(Some(&grande), 0.0))).is_err());
    let no_limite = "a".repeat(MAX_CARACTERES_DO_CEU);
    gravar_ceu(&mut p, Some(ceu(Some(&no_limite), 0.0))).unwrap();
    assert_eq!(MAX_CARACTERES_DO_CEU, 100);
}

#[test]
fn arquivo_com_giro_fora_da_faixa_nao_abre() {
    let mut valor: serde_json::Value =
        serde_json::from_str(&serde_json::to_string(&Projeto::novo("x")).unwrap()).unwrap();
    valor["meta"]["ceu_realista"] = serde_json::json!({"acervo": "a/b", "rotacao_graus": 400.0});
    assert!(serde_json::from_value::<Projeto>(valor).is_err());
}

#[test]
fn remover_o_ceu_volta_ao_json_de_antes() {
    let antes = serde_json::to_string_pretty(&Projeto::novo("Sala")).unwrap();
    let mut p = Projeto::novo("Sala");
    gravar_ceu(&mut p, Some(ceu(Some("polyhaven/quarry_01"), 45.0))).unwrap();
    gravar_ceu(&mut p, None).unwrap();
    assert_eq!(serde_json::to_string_pretty(&p).unwrap(), antes);
}
