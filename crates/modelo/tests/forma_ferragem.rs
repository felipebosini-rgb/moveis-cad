//! Medidas de forma do item de ferragem (`FormaFerragem`, só para o desenho 3D): não mudam a
//! conferência da regra, ficam fora do JSON quando vazias, fazem ida e volta, e a validação
//! recusa medida que não seja maior que zero.

mod comum;

use comum::*;
use modelo::*;

fn conferencia() -> Conferencia {
    Conferencia {
        data: "2026-12-05".into(),
        por: "Maria".into(),
    }
}

/// Item de catálogo conferido, para os testes de conferência.
fn projeto_com_item_conferido() -> (Projeto, Id<ItemFerragem>) {
    let mut p = exemplo();
    let id_item = id::<ItemFerragem>(MINIFIX);
    p.transacao("conferir", |tx| {
        tx.alterar(id_item, |i| i.conferido_em = Some(conferencia()))
    })
    .expect("conferir");
    (p, id_item)
}

fn forma_de_puxador() -> FormaFerragem {
    FormaFerragem {
        perfil: Some(PerfilPuxador::Barra),
        comprimento: Some(mm(160.0)),
        secao: Some(mm(12.0)),
        afastamento: Some(mm(30.0)),
        ..FormaFerragem::default()
    }
}

#[test]
fn mudar_so_a_forma_mantem_a_conferencia() {
    let (mut p, item) = projeto_com_item_conferido();
    p.transacao("forma", |tx| {
        tx.alterar(item, |i| {
            i.forma = FormaFerragem {
                comprimento_braco: Some(mm(70.0)),
                ..FormaFerragem::default()
            }
        })
    })
    .unwrap();
    assert_eq!(
        p.obter(item).unwrap().conferido_em,
        Some(conferencia()),
        "a forma não é a regra: a conferência fica"
    );
    p.validar().expect("válido");
}

#[test]
fn forma_vazia_nao_aparece_no_json() {
    let p = exemplo();
    let v = serde_json::to_value(&p).unwrap();
    let item = id::<ItemFerragem>(MINIFIX).to_string();
    assert!(
        v["itens_ferragem"][&item].get("forma").is_none(),
        "forma vazia não é gravada"
    );
    assert!(FormaFerragem::default().e_vazia());
}

#[test]
fn forma_com_medidas_faz_ida_e_volta_pelo_json() {
    let mut p = exemplo();
    let item = id::<ItemFerragem>(MINIFIX);
    p.transacao("forma", |tx| {
        tx.alterar(item, |i| i.forma = forma_de_puxador())
    })
    .unwrap();
    let v = serde_json::to_value(&p).unwrap();
    let json = v["itens_ferragem"][item.to_string()]["forma"].clone();
    assert_eq!(json["perfil"], "barra");
    assert_eq!(json["comprimento"], 160.0);
    assert_eq!(json["secao"], 12.0);
    assert_eq!(json["afastamento"], 30.0);
    assert!(json.get("altura").is_none(), "campo ausente não é gravado");

    let volta: Projeto = serde_json::from_value(v).unwrap();
    assert_eq!(volta.obter(item).unwrap().forma, forma_de_puxador());
    assert_eq!(
        serde_json::to_value(&volta).unwrap(),
        serde_json::to_value(&p).unwrap()
    );
}

#[test]
fn perfis_do_puxador_em_snake_case() {
    for (perfil, texto) in [
        (PerfilPuxador::Barra, "barra"),
        (PerfilPuxador::Alca, "alca"),
        (PerfilPuxador::Concha, "concha"),
        (PerfilPuxador::Botao, "botao"),
    ] {
        let json = serde_json::to_value(perfil).unwrap();
        assert_eq!(json, texto);
        let de_volta: PerfilPuxador = serde_json::from_value(json).unwrap();
        assert_eq!(de_volta, perfil);
    }
}

#[test]
fn medida_de_forma_nao_positiva_e_recusada_pela_validacao() {
    for (nome, forma) in [
        (
            "comprimento zero",
            FormaFerragem {
                comprimento: Some(Medida::ZERO),
                ..FormaFerragem::default()
            },
        ),
        (
            "espessura negativa",
            FormaFerragem {
                espessura: Some(mm(-1.0)),
                ..FormaFerragem::default()
            },
        ),
    ] {
        let mut p = exemplo();
        let item = id::<ItemFerragem>(MINIFIX);
        let erro = p
            .transacao(nome, |tx| tx.alterar(item, |i| i.forma = forma.clone()))
            .expect_err(nome);
        assert!(
            matches!(erro, Erro::MedidaNaoPositiva { .. }),
            "{nome}: {erro:?}"
        );
        assert!(
            p.obter(item).unwrap().forma.e_vazia(),
            "{nome}: a transação volta ao estado anterior"
        );
    }
}

#[test]
fn json_antigo_sem_forma_abre_e_regrava_igual() {
    let p = exemplo();
    let texto = serde_json::to_string(&p).unwrap();
    let abriu: Projeto = serde_json::from_str(&texto).unwrap();
    assert!(
        abriu
            .obter(id::<ItemFerragem>(MINIFIX))
            .unwrap()
            .forma
            .e_vazia()
    );
    assert_eq!(serde_json::to_string(&abriu).unwrap(), texto);
}
