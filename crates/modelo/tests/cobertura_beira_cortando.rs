//! S6: beira de uma água que corta o contorno. A reta da aresta de beiral deixa algum vértice do
//! contorno do lado de fora, então a beira não é o ponto mais baixo da água e o esqueleto reto não
//! vale. A transação recusa criar ou mudar a cobertura para esse caso (o S1 tem a prioridade quando
//! valem os dois); um arquivo antigo com ele abre com aviso (nunca recusa) e sai plano no desenho.

use modelo::{Agua, Cobertura, Fase, Id, Nivel, PontoPlanta, Projeto};

const MENSAGEM_S6: &str = "telhado com a beira de uma água cortando o contorno: a beira tem que ser o ponto mais baixo da água; escolha outra aresta ou divida a cobertura";
const MENSAGEM_S1: &str = "telhado com várias águas em contorno não convexo ainda não é suportado; divida em coberturas convexas";

/// L no sentido anti-horário, com o reentrante em (4000, 4000). Arestas: 0 é a de baixo, que é
/// aceita; 2 é (10000, 4000) -> (4000, 4000) e 3 é (4000, 4000) -> (4000, 10000), que cortam.
const L: [(f64, f64); 6] = [
    (0.0, 0.0),
    (10_000.0, 0.0),
    (10_000.0, 4_000.0),
    (4_000.0, 4_000.0),
    (4_000.0, 10_000.0),
    (0.0, 10_000.0),
];

fn pts(v: &[(f64, f64)]) -> Vec<PontoPlanta> {
    v.iter().map(|&(x, y)| PontoPlanta::novo(x, y)).collect()
}

/// Água com a aresta de beiral `(a, b)`, caimento 30%.
fn agua(a: usize, b: usize) -> Agua {
    Agua {
        aresta_baixa: (a, b),
        caimento: Some(30.0),
    }
}

fn cobertura(nivel: Id<Nivel>, contorno: Vec<PontoPlanta>, aguas: Vec<Agua>) -> Cobertura {
    Cobertura {
        nivel,
        contorno,
        aguas,
        beiral: 600.0,
        platibanda: None,
        material: None,
        acabamento: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    }
}

fn projeto_com_nivel() -> (Projeto, Id<Nivel>) {
    let mut p = Projeto::novo("S6");
    let (nivel, _) = p
        .transacao("nível", |tx| {
            Ok(tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            }))
        })
        .expect("nível");
    (p, nivel)
}

/// Arquivo antigo: uma cobertura convexa gravada e, depois, o contorno e as águas trocados no
/// JSON, como uma versão anterior que aceitava o caso teria gravado. A desserialização não recusa.
fn projeto_antigo(contorno: &[(f64, f64)], aguas: Vec<Agua>) -> (Projeto, Id<Cobertura>) {
    let (mut p, nivel) = projeto_com_nivel();
    let (id, _) = p
        .transacao("cobertura convexa", |tx| {
            Ok(tx.inserir(cobertura(
                nivel,
                pts(&[
                    (0.0, 0.0),
                    (4_000.0, 0.0),
                    (4_000.0, 4_000.0),
                    (0.0, 4_000.0),
                ]),
                vec![agua(0, 1)],
            )))
        })
        .expect("retângulo convexo");
    let nova = cobertura(nivel, pts(contorno), aguas);
    let mut json = serde_json::to_value(&p).expect("json");
    let chave = id.uuid().to_string();
    let entrada = json["coberturas"][&chave]
        .as_object_mut()
        .expect("cobertura no json");
    entrada.insert(
        "contorno".into(),
        serde_json::to_value(&nova.contorno).unwrap(),
    );
    entrada.insert("aguas".into(), serde_json::to_value(&nova.aguas).unwrap());
    let p: Projeto = serde_json::from_value(json).expect("arquivo antigo abre");
    (p, id)
}

#[test]
fn s6_transacao_recusa_criar_agua_na_aresta_do_braco_de_cima() {
    let (mut p, nivel) = projeto_com_nivel();
    let resultado = p.transacao("cobertura", |tx| {
        Ok(tx.inserir(cobertura(nivel, pts(&L), vec![agua(2, 3)])))
    });
    let Err(erro) = resultado else {
        panic!("água na aresta que corta devia ser recusada");
    };
    assert!(erro.to_string().contains(MENSAGEM_S6), "{erro}");
}

#[test]
fn s6_transacao_recusa_criar_agua_na_face_da_coluna() {
    let (mut p, nivel) = projeto_com_nivel();
    let resultado = p.transacao("cobertura", |tx| {
        Ok(tx.inserir(cobertura(nivel, pts(&L), vec![agua(3, 4)])))
    });
    let Err(erro) = resultado else {
        panic!("água na face da coluna devia ser recusada");
    };
    assert!(erro.to_string().contains(MENSAGEM_S6), "{erro}");
}

#[test]
fn s6_transacao_recusa_mudar_a_agua_para_a_aresta_que_corta() {
    let (mut p, nivel) = projeto_com_nivel();
    let (id, _) = p
        .transacao("cobertura", |tx| {
            Ok(tx.inserir(cobertura(nivel, pts(&L), vec![agua(0, 1)])))
        })
        .expect("água na aresta de baixo é aceita");
    let resultado = p.transacao("mudar a aresta", |tx| {
        tx.alterar(id, |c| c.aguas = vec![agua(2, 3)])
    });
    let Err(erro) = resultado else {
        panic!("mudar a água para a aresta que corta devia ser recusado");
    };
    assert!(erro.to_string().contains(MENSAGEM_S6), "{erro}");
}

#[test]
fn s6_aceita_a_aresta_de_baixo_do_l() {
    let (mut p, nivel) = projeto_com_nivel();
    let (id, _) = p
        .transacao("cobertura", |tx| {
            Ok(tx.inserir(cobertura(nivel, pts(&L), vec![agua(0, 1)])))
        })
        .expect("a aresta de baixo do L não corta o contorno");
    let cob = p.coberturas().obter(id).expect("cobertura");
    assert!(!cob.beira_corta_o_contorno());
    assert!(!cob.telhado_sem_esqueleto());
}

#[test]
fn s6_s1_tem_a_mensagem_do_s1_quando_valem_os_dois() {
    // Duas águas no L, uma delas na aresta que corta: S1 e S6 valem juntos, sai o erro do S1.
    let (mut p, nivel) = projeto_com_nivel();
    let resultado = p.transacao("cobertura", |tx| {
        Ok(tx.inserir(cobertura(nivel, pts(&L), vec![agua(0, 1), agua(2, 3)])))
    });
    let Err(erro) = resultado else {
        panic!("L com duas águas devia ser recusado");
    };
    assert!(erro.to_string().contains(MENSAGEM_S1), "{erro}");
    assert!(!erro.to_string().contains(MENSAGEM_S6), "{erro}");
}

#[test]
fn s6_arquivo_antigo_abre_e_aponta_a_cobertura_para_o_aviso() {
    let (p, id) = projeto_antigo(&L, vec![agua(2, 3)]);
    assert_eq!(p.coberturas_com_beira_cortando_o_contorno(), vec![id]);
    // Uma água só: não é S1, e a lista de S1 fica vazia.
    assert!(p.coberturas_nao_convexas_com_varias_aguas().is_empty());
}

#[test]
fn s6_arquivo_antigo_editar_o_beiral_nao_recusa() {
    let (mut p, id) = projeto_antigo(&L, vec![agua(2, 3)]);
    p.transacao("beiral", |tx| tx.alterar(id, |c| c.beiral = 300.0))
        .expect("trocar só o beiral não é recusado");
    assert_eq!(p.coberturas_com_beira_cortando_o_contorno(), vec![id]);
}

#[test]
fn s6_telhado_sem_esqueleto_vale_para_a_beira_que_corta_e_nao_para_a_de_baixo() {
    let nivel = Id::<Nivel>::novo();
    let corta = cobertura(nivel, pts(&L), vec![agua(3, 4)]);
    assert!(corta.beira_corta_o_contorno());
    assert!(corta.telhado_sem_esqueleto());
    // O desenho sai no contorno cru, sem água.
    assert_eq!(corta.contorno_de_desenho(), corta.contorno);
    let de_baixo = cobertura(nivel, pts(&L), vec![agua(0, 1)]);
    assert!(!de_baixo.telhado_sem_esqueleto());
}
