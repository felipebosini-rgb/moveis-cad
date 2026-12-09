//! O canto diagonal (onda 3, PR 1, etapa 1; formato v14): o tipo `diagonal` (grava como
//! `"diagonal"`), a régua efetiva zero nele (a régua gravada volta a valer no cego e no aberto), a
//! fita do recorte (`fita` em `Usinagem::Recorte`: não gravada quando vazia, lida como `None` quando
//! falta) e a validação do material da fita do recorte.

mod comum;

use comum::*;
use modelo::*;

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).unwrap()
}

fn canto(tipo: TipoDeCanto, regua: f64) -> Canto {
    Canto {
        virada: Lado::Direita,
        passa: Passa::Primeiro,
        tipo,
        regua: mm(regua),
    }
}

const FALTA: u128 = 0xdead;

fn recorte(fita: Option<Id<Material>>) -> Usinagem {
    Usinagem::Recorte {
        contorno: vec![
            Ponto2::novo(mm(0.0), mm(0.0)),
            Ponto2::novo(mm(100.0), mm(0.0)),
            Ponto2::novo(mm(100.0), mm(100.0)),
        ],
        origem: OrigemUsinagem::Manual,
        fita,
    }
}

#[test]
fn diagonal_grava_como_diagonal_e_volta() {
    assert_eq!(
        serde_json::to_string(&TipoDeCanto::Diagonal).unwrap(),
        "\"diagonal\""
    );
    let lido: TipoDeCanto = serde_json::from_str("\"diagonal\"").unwrap();
    assert_eq!(lido, TipoDeCanto::Diagonal);
}

#[test]
fn regua_efetiva_e_zero_no_diagonal_e_a_gravada_volta_no_cego() {
    // No diagonal a régua não vale: a frente a 45° encosta na quina.
    assert_eq!(
        canto(TipoDeCanto::Diagonal, 50.0).regua_efetiva(),
        Medida::ZERO
    );
    // O campo fica gravado; trocar para cego ou aberto recupera a folga.
    assert_eq!(canto(TipoDeCanto::Diagonal, 50.0).regua, mm(50.0));
    assert_eq!(canto(TipoDeCanto::Cego, 50.0).regua_efetiva(), mm(50.0));
    assert_eq!(canto(TipoDeCanto::Aberto, 50.0).regua_efetiva(), mm(50.0));
}

#[test]
fn motivo_de_canto_invalido_aceita_o_diagonal_com_as_regras_dos_outros() {
    assert_eq!(
        motivo_de_canto_invalido(2, &[canto(TipoDeCanto::Diagonal, 0.0)]),
        None
    );
    assert!(motivo_de_canto_invalido(2, &[canto(TipoDeCanto::Diagonal, 350.0)]).is_some());
    assert!(motivo_de_canto_invalido(3, &[canto(TipoDeCanto::Diagonal, 0.0)]).is_some());
}

#[test]
fn recorte_sem_fita_nao_grava_o_campo_e_le_none() {
    let json = serde_json::to_value(recorte(None)).unwrap();
    assert!(json.get("fita").is_none(), "{json}");
    // Um recorte de arquivo antigo (sem o campo) lê com fita `None`.
    let lido: Usinagem = serde_json::from_value(json).unwrap();
    assert_eq!(lido, recorte(None));
}

#[test]
fn recorte_com_fita_grava_o_id_e_volta() {
    let u = recorte(Some(id(FITA)));
    let json = serde_json::to_value(&u).unwrap();
    assert_eq!(json["fita"], serde_json::json!(id::<Material>(FITA)));
    let lido: Usinagem = serde_json::from_value(json).unwrap();
    assert_eq!(lido, u);
}

#[test]
fn fita_do_recorte_precisa_ser_material_de_fita() {
    let mut p = exemplo();
    p.transacao("recorte com fita", |tx| {
        tx.alterar(id::<Chapa>(PORTA), |c| {
            c.usinagens.push(recorte(Some(id(FITA))));
        })
        .map(drop)
    })
    .expect("a fita do tipo fita é aceita");
    p.validar().unwrap();

    // Um material que não é fita é recusado, com a chapa.
    let e = p
        .transacao("recorte com material errado", |tx| {
            tx.alterar(id::<Chapa>(PORTA), |c| {
                c.usinagens.push(recorte(Some(id(MDF15))));
            })
            .map(drop)
        })
        .expect_err("material que não é fita");
    assert!(
        matches!(&e, Erro::TipoDeMaterialErrado { campo, esperado: TipoEsperado::Fita, .. } if campo.ends_with("fita")),
        "{e}"
    );

    // Um material que não existe é recusado.
    let e = p
        .transacao("recorte com fita inexistente", |tx| {
            tx.alterar(id::<Chapa>(PORTA), |c| {
                c.usinagens.push(recorte(Some(id(FALTA))));
            })
            .map(drop)
        })
        .expect_err("fita que não existe");
    assert!(
        matches!(&e, Erro::ReferenciaInexistente { campo, .. } if campo.ends_with("fita")),
        "{e}"
    );
}
