//! Revisão do PR 34 (M3): a validação do projeto cobre `Documento2D::camada_atual`.
//!
//! A camada atual tem de existir na tabela de camadas e não pode estar congelada (C5), e a `0` se
//! escreve `None` (`Some("0")` seria o mesmo estado com `==` e JSON diferentes): a transação recusa
//! o resto, e a leitura do JSON normaliza `"0"` para `None`.

use modelo::*;

fn inserir(documento: Documento2D) -> Result<(), Erro> {
    let mut projeto = Projeto::novo("camada atual");
    projeto
        .transacao("novo desenho", |tx| {
            tx.inserir(Desenho2D {
                dono: DonoDesenho::Projeto,
                nome: "Planta".into(),
                documento,
                origem: modelo::OrigemDesenho::Livre,
            });
            Ok(())
        })
        .map(|_| ())
}

fn motivo(r: Result<(), Erro>) -> MotivoCamadaAtual {
    match r {
        Err(Erro::CamadaAtualInvalida { motivo, .. }) => motivo,
        outro => panic!("devia recusar a camada atual: {outro:?}"),
    }
}

#[test]
fn camada_atual_que_nao_existe_e_recusada() {
    let mut d = Documento2D::novo();
    d.camada_atual = Some("NAO_EXISTE".into());
    assert_eq!(motivo(inserir(d)), MotivoCamadaAtual::Inexistente);
}

#[test]
fn camada_atual_congelada_e_recusada() {
    let mut d = Documento2D::novo();
    let mut gelo = Camada::nova("GELO");
    gelo.congelada = true;
    d.camadas.push(gelo);
    d.camada_atual = Some("gelo".into());
    assert_eq!(motivo(inserir(d)), MotivoCamadaAtual::Congelada);
}

#[test]
fn camada_atual_zero_explicita_e_recusada() {
    let mut d = Documento2D::novo();
    d.camada_atual = Some("0".into());
    assert_eq!(motivo(inserir(d)), MotivoCamadaAtual::ZeroExplicita);
}

#[test]
fn camada_atual_valida_e_aceita() {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("PAREDE"));
    d.camada_atual = Some("parede".into());
    inserir(d).expect("camada existente e livre");
    inserir(Documento2D::novo()).expect("sem camada atual");
}

#[test]
fn a_leitura_do_json_normaliza_a_camada_zero_para_none() {
    let d = Documento2D::novo();
    let mut v = serde_json::to_value(&d).unwrap();
    assert!(v.get("camada_atual").is_none(), "None não aparece no JSON");
    v["camada_atual"] = serde_json::json!("0");
    let lido: Documento2D = serde_json::from_value(v).unwrap();
    assert_eq!(lido.camada_atual, None);
    assert_eq!(lido, d, "o mesmo estado, o mesmo valor");
    // Uma camada de verdade continua como veio.
    let mut v = serde_json::to_value(&d).unwrap();
    v["camada_atual"] = serde_json::json!("PAREDE");
    let lido: Documento2D = serde_json::from_value(v).unwrap();
    assert_eq!(lido.camada_atual.as_deref(), Some("PAREDE"));
}
