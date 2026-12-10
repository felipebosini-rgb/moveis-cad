//! O céu do Realista no projeto (PR 4 do acervo): escolher o céu ou o giro muda o projeto num passo de
//! desfazer; o mesmo céu não entra no histórico; um valor que o modelo recusa não muda nada; e o céu
//! sobrevive a salvar e reabrir (o projeto é serializado e lido de volta).

use editor::Sessao;
use editor::movel::ErroEdicao;
use modelo::{CeuDoProjeto, Projeto};

fn ceu(acervo: Option<&str>, rotacao_graus: f64) -> CeuDoProjeto {
    CeuDoProjeto {
        acervo: acervo.map(str::to_owned),
        rotacao_graus,
    }
}

#[test]
fn escolher_um_ceu_e_um_passo_que_o_desfazer_desfaz_e_o_refazer_refaz() {
    let mut s = Sessao::com_projeto(Projeto::novo("Sala"));
    assert_eq!(s.ceu_realista(), None);
    s.definir_ceu_realista(Some(ceu(Some("polyhaven/quarry_01"), 90.0)))
        .unwrap();
    assert_eq!(
        s.ceu_realista(),
        Some(&ceu(Some("polyhaven/quarry_01"), 90.0))
    );
    assert!(s.pode_desfazer());
    assert!(s.desfazer().is_some(), "um passo para desfazer");
    assert_eq!(s.ceu_realista(), None, "o desfazer volta ao padrão");
    assert!(s.desfazer().is_none(), "era um passo só");
    assert!(s.refazer().is_some());
    assert_eq!(
        s.ceu_realista(),
        Some(&ceu(Some("polyhaven/quarry_01"), 90.0))
    );
}

#[test]
fn girar_o_ceu_e_um_passo_por_giro() {
    let mut s = Sessao::com_projeto(Projeto::novo("Sala"));
    s.definir_ceu_realista(Some(ceu(Some("ambientcg/Sky01"), 0.0)))
        .unwrap();
    s.definir_ceu_realista(Some(ceu(Some("ambientcg/Sky01"), 15.0)))
        .unwrap();
    s.definir_ceu_realista(Some(ceu(Some("ambientcg/Sky01"), 0.0)))
        .unwrap();
    assert_eq!(s.ceu_realista(), Some(&ceu(Some("ambientcg/Sky01"), 0.0)));
    s.desfazer().unwrap();
    assert_eq!(s.ceu_realista(), Some(&ceu(Some("ambientcg/Sky01"), 15.0)));
    s.desfazer().unwrap();
    s.desfazer().unwrap();
    assert_eq!(s.ceu_realista(), None);
    assert!(s.desfazer().is_none());
}

#[test]
fn o_mesmo_ceu_nao_entra_no_historico() {
    let mut s = Sessao::com_projeto(Projeto::novo("Sala"));
    s.definir_ceu_realista(Some(ceu(None, 0.0))).unwrap();
    s.definir_ceu_realista(Some(ceu(None, 0.0))).unwrap();
    assert!(s.desfazer().is_some());
    assert!(
        s.desfazer().is_none(),
        "a segunda escolha igual não fez passo"
    );
}

#[test]
fn com_o_projeto_so_para_leitura_o_ceu_nao_muda() {
    let mut s = Sessao::com_projeto(Projeto::novo("Sala"));
    s.definir_somente_leitura(true);
    let erro = s
        .definir_ceu_realista(Some(ceu(Some("polyhaven/quarry_01"), 0.0)))
        .unwrap_err();
    assert!(matches!(erro, ErroEdicao::SomenteLeitura));
    assert_eq!(s.ceu_realista(), None);
    assert!(!s.pode_desfazer());
}

#[test]
fn giro_que_o_modelo_recusa_nao_muda_nada_nem_entra_no_historico() {
    let mut s = Sessao::com_projeto(Projeto::novo("Sala"));
    for ruim in [f64::NAN, -1.0, 360.0] {
        let erro = s
            .definir_ceu_realista(Some(ceu(Some("polyhaven/quarry_01"), ruim)))
            .unwrap_err();
        assert!(matches!(erro, ErroEdicao::Projeto(_)), "{erro:?}");
    }
    assert_eq!(s.ceu_realista(), None);
    assert!(!s.pode_desfazer());
}

#[test]
fn o_ceu_sobrevive_a_salvar_e_reabrir() {
    let mut s = Sessao::com_projeto(Projeto::novo("Sala"));
    s.definir_ceu_realista(Some(ceu(Some("polyhaven/quarry_01"), 270.25)))
        .unwrap();
    let gravado = serde_json::to_string_pretty(s.projeto()).unwrap();
    let reaberto: Projeto = serde_json::from_str(&gravado).unwrap();
    let s2 = Sessao::com_projeto(reaberto);
    assert_eq!(
        s2.ceu_realista(),
        Some(&ceu(Some("polyhaven/quarry_01"), 270.25))
    );
}
