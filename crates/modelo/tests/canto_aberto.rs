//! O canto aberto (F2c-1, etapa 1; motor 8): a folga efetiva do canto (a régua nos dois tipos: no
//! aberto é a coluna de canto), a regra de canto (o aberto aceito com as regras do cego), a
//! geometria do trecho que para usando essa folga e o tipo gravado no JSON.

mod comum;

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

/// Um móvel de dois trechos (L), o segundo vazio, sem cantos ainda.
fn receita_de_dois_trechos() -> Receita {
    let mut r = comum::receita();
    let segundo = Trecho {
        acabamentos: Default::default(),
        caixa: r.trechos[0].caixa.clone(),
        interior: Vao {
            no: 1,
            conteudo: Conteudo::Livre(Vec::new()),
        },
        frentes: Vec::new(),
    };
    r.trechos.push(segundo);
    r
}

#[test]
fn regua_efetiva_e_a_regua_nos_dois_tipos() {
    assert_eq!(canto(TipoDeCanto::Cego, 50.0).regua_efetiva(), mm(50.0));
    // No aberto a régua é a coluna de canto: a mesma folga do cego.
    assert_eq!(canto(TipoDeCanto::Aberto, 50.0).regua_efetiva(), mm(50.0));
    assert_eq!(canto(TipoDeCanto::Aberto, 50.0).regua, mm(50.0));
}

#[test]
fn tipo_aberto_grava_como_aberto_e_volta() {
    assert_eq!(
        serde_json::to_string(&TipoDeCanto::Aberto).unwrap(),
        "\"aberto\""
    );
    let lido: TipoDeCanto = serde_json::from_str("\"aberto\"").unwrap();
    assert_eq!(lido, TipoDeCanto::Aberto);
}

#[test]
fn motivo_de_canto_invalido_aceita_o_aberto_com_as_regras_do_cego() {
    // Um L com canto aberto de régua 0 é aceito.
    assert_eq!(
        motivo_de_canto_invalido(2, &[canto(TipoDeCanto::Aberto, 0.0)]),
        None
    );
    // As regras são as do cego: régua fora de 0 a 300 mm e o número de cantos.
    assert!(motivo_de_canto_invalido(2, &[canto(TipoDeCanto::Aberto, 350.0)]).is_some());
    assert!(motivo_de_canto_invalido(2, &[canto(TipoDeCanto::Aberto, -5.0)]).is_some());
    assert!(motivo_de_canto_invalido(3, &[canto(TipoDeCanto::Aberto, 0.0)]).is_some());
    // Um U com um canto cego e um aberto é aceito: o do meio passa nos dois e os lados diferem.
    let u = [
        Canto {
            virada: Lado::Esquerda,
            passa: Passa::Segundo,
            tipo: TipoDeCanto::Cego,
            regua: mm(50.0),
        },
        Canto {
            virada: Lado::Direita,
            passa: Passa::Primeiro,
            tipo: TipoDeCanto::Aberto,
            regua: mm(0.0),
        },
    ];
    assert_eq!(motivo_de_canto_invalido(3, &u), None);
}

#[test]
fn transformacao_do_trecho_que_para_usa_a_regua_efetiva() {
    let mut r = receita_de_dois_trechos();
    r.cantos = vec![canto(TipoDeCanto::Cego, 50.0)];
    let cego = r.transformacao_do_trecho(1);
    // A folga entra na frente do que para: 50 mm para dentro (Y negativo).
    assert_eq!(cego.translacao[1], -50.0);

    r.cantos[0].tipo = TipoDeCanto::Aberto;
    let aberto = r.transformacao_do_trecho(1);
    // No aberto a folga é a mesma do cego (a coluna de canto ocupa a folga).
    assert_eq!(aberto.translacao[1], -50.0);
    // Só a folga muda: X e a rotação ficam como no cego.
    assert_eq!(aberto.translacao[0], cego.translacao[0]);
    assert_eq!(aberto.rotacao, cego.rotacao);
}
