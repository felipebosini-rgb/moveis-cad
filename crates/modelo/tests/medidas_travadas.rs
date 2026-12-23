//! Medidas travadas do cômodo (`Comodo::medidas_travadas`, formato 25): o campo opcional no JSON,
//! cada recusa da validação e desfazer e refazer. A trava não é conferida contra o contorno: ela
//! pode ficar vencida depois que a parede muda (a tela mostra "conferir").

mod comum;

use comum::*;
use modelo::*;

fn medida(de: (f64, f64), ate: (f64, f64)) -> MedidaTravada {
    MedidaTravada {
        de: PontoPlanta::novo(de.0, de.1),
        ate: PontoPlanta::novo(ate.0, ate.1),
    }
}

/// Põe `medidas` no cômodo do exemplo. Aceita: devolve o projeto validado. Recusa: devolve o erro e
/// confere que o projeto ficou como estava.
fn com_medidas(medidas: Vec<MedidaTravada>) -> Result<Projeto, Erro> {
    let mut p = exemplo();
    let antes = json(&p);
    match p.transacao("medidas travadas", |tx| {
        tx.alterar(id::<Comodo>(COMODO), |c| c.medidas_travadas = medidas)
            .map(drop)
    }) {
        Ok(_) => {
            p.validar().unwrap();
            Ok(p)
        }
        Err(e) => {
            assert_eq!(json(&p), antes, "o projeto mudou depois da recusa");
            Err(e)
        }
    }
}

#[test]
fn valor_da_medida_e_a_distancia_entre_as_pontas() {
    let m = medida((0.0, 0.0), (3000.0, 4000.0));
    assert!((m.valor() - 5000.0).abs() < 1e-9);
}

#[test]
fn sem_o_campo_no_json_vale_vazio_e_vazio_nao_e_gravado() {
    let p = exemplo();
    let c = p.obter(id::<Comodo>(COMODO)).unwrap();
    assert!(c.medidas_travadas.is_empty());
    let texto = serde_json::to_value(c).unwrap();
    assert!(
        texto.get("medidas_travadas").is_none(),
        "vazio não é gravado: {texto}"
    );
    let lido: Comodo = serde_json::from_value(texto).unwrap();
    assert!(lido.medidas_travadas.is_empty());
}

#[test]
fn medidas_travadas_vao_no_json_e_voltam_iguais() {
    let medidas = vec![
        medida((0.0, 0.0), (3200.5, 0.0)),
        medida((1000.0, 2000.0), (1000.0, 3500.0)),
    ];
    let p = com_medidas(medidas.clone()).expect("duas medidas válidas são aceitas");
    let c = p.obter(id::<Comodo>(COMODO)).unwrap();
    let texto = serde_json::to_value(c).unwrap();
    assert_eq!(texto["medidas_travadas"].as_array().unwrap().len(), 2);
    let volta: Comodo = serde_json::from_value(texto).unwrap();
    assert_eq!(volta.medidas_travadas, medidas);
}

#[test]
fn medida_nao_e_conferida_contra_o_contorno() {
    // Um vão que não é aresta nenhuma do contorno, e um comprimento que não bate com ele: aceitos.
    com_medidas(vec![medida((0.0, 0.0), (9999.0, 9999.0))])
        .expect("a trava pode ficar vencida; não é validada contra o contorno");
    com_medidas(vec![medida((0.0, 0.0), (1.0, 0.0))])
        .expect("medida curta, mas com distância maior que zero, é aceita");
}

#[test]
fn ponta_nao_finita_e_recusada() {
    for ruim in [f64::NAN, f64::INFINITY] {
        let e = com_medidas(vec![medida((ruim, 0.0), (1000.0, 0.0))])
            .expect_err("ponta não finita é recusada");
        assert!(
            matches!(&e, Erro::NumeroInvalido { campo, .. } if campo == "medidas_travadas[0].de"),
            "{ruim}: {e}"
        );
        let e = com_medidas(vec![medida((0.0, 0.0), (1000.0, ruim))])
            .expect_err("ponta não finita é recusada");
        assert!(
            matches!(&e, Erro::NumeroInvalido { campo, .. } if campo == "medidas_travadas[0].ate"),
            "{ruim}: {e}"
        );
    }
}

#[test]
fn ponta_fora_do_limite_de_coordenada_e_recusada() {
    let longe = COORDENADA_MAXIMA + 1.0;
    let e = com_medidas(vec![medida((0.0, 0.0), (longe, 0.0))])
        .expect_err("coordenada fora do limite é recusada");
    assert!(
        matches!(&e, Erro::CoordenadaForaDoLimite { campo, .. } if campo == "medidas_travadas[0].ate"),
        "{e}"
    );
}

#[test]
fn distancia_zero_e_recusada() {
    let e = com_medidas(vec![medida((500.0, 500.0), (500.0, 500.0))])
        .expect_err("medida de comprimento zero é recusada");
    assert!(
        matches!(&e, Erro::NumeroNaoPositivo { campo, .. } if campo == "medidas_travadas[0]"),
        "{e}"
    );
}

#[test]
fn medida_repetida_em_qualquer_ordem_e_recusada() {
    let m = medida((0.0, 0.0), (3200.5, 0.0));
    let invertida = medida((3200.5, 0.0), (0.0, 0.0));
    for par in [vec![m, m], vec![m, invertida]] {
        let e = com_medidas(par).expect_err("medida repetida é recusada");
        assert!(
            matches!(&e, Erro::ElementoRepetido { campo, .. } if campo == "medidas_travadas"),
            "{e}"
        );
    }
}

#[test]
fn mais_medidas_que_o_limite_do_contorno_sao_recusadas() {
    let muitas = vec![medida((0.0, 0.0), (1.0, 0.0)); MAX_PONTOS_CONTORNO + 1];
    let e = com_medidas(muitas).expect_err("lista acima do limite é recusada");
    assert!(
        matches!(&e, Erro::ListaGrandeDemais { campo, .. } if campo == "medidas_travadas"),
        "{e}"
    );
}

#[test]
fn desfazer_e_refazer_mantem_as_travas() {
    let mut p = exemplo();
    let inicial = json(&p);
    let mut h = Historico::novo(100);
    let (_, r) = p
        .transacao("travar medida", |tx| {
            tx.alterar(id::<Comodo>(COMODO), |c| {
                c.medidas_travadas = vec![medida((0.0, 0.0), (3200.5, 0.0))]
            })
            .map(drop)
        })
        .unwrap();
    h.registrar(r);
    let depois = json(&p);
    assert_eq!(
        p.obter(id::<Comodo>(COMODO))
            .unwrap()
            .medidas_travadas
            .len(),
        1
    );

    h.desfazer(&mut p).unwrap().expect("havia o que desfazer");
    assert_eq!(json(&p), inicial);
    assert!(
        p.obter(id::<Comodo>(COMODO))
            .unwrap()
            .medidas_travadas
            .is_empty()
    );

    h.refazer(&mut p).unwrap().expect("havia o que refazer");
    assert_eq!(json(&p), depois);
    p.validar().unwrap();
    assert_eq!(
        p.obter(id::<Comodo>(COMODO))
            .unwrap()
            .medidas_travadas
            .len(),
        1
    );
}
