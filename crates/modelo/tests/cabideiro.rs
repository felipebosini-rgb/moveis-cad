//! O cabideiro no vão (`Item::Cabideiro`): o tubo e o suporte são itens do catálogo com a regra
//! certa, a distância do topo tem faixa, o vão do cabideiro não tem outro item, e os tipos novos
//! (tipo de ferragem, regras, itens padrão e o item) vão e voltam no JSON sem mudar nada.

mod comum;

use comum::*;
use modelo::*;

const FALTA: u128 = 0xdead;
const TUBO: u128 = 0x40;
const SUPORTE_DO_TUBO: u128 = 0x41;

/// Roda a alteração no exemplo, confere que foi recusada e que nada mudou.
fn recusa(f: impl FnOnce(&mut Tx<'_>) -> Result<(), Erro>) -> Erro {
    let mut p = exemplo();
    let antes = format!("{:?}", p);
    let erro = p.transacao("teste", f).expect_err("deveria ser recusada");
    assert_eq!(
        format!("{:?}", p),
        antes,
        "o projeto mudou depois da recusa"
    );
    erro
}

/// Roda a alteração no exemplo, confere que foi aceita e que o resultado é válido.
fn aceita(f: impl FnOnce(&mut Tx<'_>) -> Result<(), Erro>) -> Projeto {
    let mut p = exemplo();
    let ((), r) = p.transacao("teste", f).expect("deveria ser aceita");
    assert!(!r.e_vazio(), "a transação aceita não mudou nada");
    p.validar().unwrap();
    p
}

fn referencia_inexistente(erro: &Erro, campo_esperado: &str) {
    match erro {
        Erro::ReferenciaInexistente { campo, .. } => assert_eq!(campo, campo_esperado, "{erro}"),
        outro => panic!("erro inesperado: {outro}"),
    }
}

fn alterar_receita(tx: &mut Tx<'_>, f: impl FnOnce(&mut Receita)) -> Result<(), Erro> {
    tx.alterar(id::<Movel>(BALCAO), |m| {
        if let Some(r) = &mut m.receita {
            f(r);
        }
    })
}

fn cabideiro(no: u32, suporte: Option<u128>, distancia_topo: Option<Medida>) -> Item {
    Item::Cabideiro {
        no,
        tubo: id(TUBO),
        suporte: suporte.map(id),
        distancia_topo,
    }
}

/// Monta, no exemplo, o balcão com um só vão livre com `itens` e sem frentes.
fn vao_com(tx: &mut Tx<'_>, itens: Vec<Item>) -> Result<(), Erro> {
    alterar_receita(tx, |r| {
        r.trechos[0].interior = Vao {
            no: 0,
            conteudo: Conteudo::Livre(itens),
        };
        r.trechos[0].frentes.clear();
    })
}

/// Cadastra os itens do tubo e do suporte (o `tubo` e o `suporte` com as regras pedidas).
fn cadastrar(tx: &mut Tx<'_>, tubo: RegraFuracao, suporte: RegraFuracao) -> Result<(), Erro> {
    tx.inserir_com_id(id(TUBO), item("Tubo oblongo 30x15", "TUB", tubo))?;
    tx.inserir_com_id(id(SUPORTE_DO_TUBO), item("Suporte do tubo", "SUP", suporte))?;
    Ok(())
}

#[test]
fn cabideiro_com_tubo_e_suporte_da_regra_certa_e_valido() {
    let p = aceita(|tx| {
        cadastrar(
            tx,
            RegraFuracao::tubo_cabideiro(),
            RegraFuracao::suporte_cabideiro(),
        )?;
        vao_com(tx, vec![cabideiro(1, Some(SUPORTE_DO_TUBO), None)])
    });
    let r = p
        .obter(id::<Movel>(BALCAO))
        .unwrap()
        .receita
        .as_ref()
        .unwrap();
    assert!(matches!(
        r.trechos[0].interior.conteudo,
        Conteudo::Livre(ref itens) if matches!(itens[0], Item::Cabideiro { no: 1, .. })
    ));
}

#[test]
fn cabideiro_sem_suporte_e_valido() {
    aceita(|tx| {
        cadastrar(
            tx,
            RegraFuracao::tubo_cabideiro(),
            RegraFuracao::suporte_cabideiro(),
        )?;
        vao_com(tx, vec![cabideiro(1, None, Some(mm(100.0)))])
    });
}

#[test]
fn tubo_de_outra_regra_e_recusado() {
    let e = recusa(|tx| {
        cadastrar(
            tx,
            RegraFuracao::minifix(),
            RegraFuracao::suporte_cabideiro(),
        )?;
        vao_com(tx, vec![cabideiro(1, None, None)])
    });
    assert!(
        matches!(&e, Erro::ItemDeCabideiroDeOutraRegra { no: 1, campo, .. } if campo == "tubo"),
        "{e}"
    );
}

#[test]
fn suporte_de_outra_regra_e_recusado() {
    let e = recusa(|tx| {
        cadastrar(
            tx,
            RegraFuracao::tubo_cabideiro(),
            RegraFuracao::tubo_cabideiro(),
        )?;
        vao_com(tx, vec![cabideiro(1, Some(SUPORTE_DO_TUBO), None)])
    });
    assert!(
        matches!(&e, Erro::ItemDeCabideiroDeOutraRegra { no: 1, campo, .. } if campo == "suporte"),
        "{e}"
    );
}

#[test]
fn tubo_que_nao_existe_e_recusado() {
    let e = recusa(|tx| {
        cadastrar(
            tx,
            RegraFuracao::tubo_cabideiro(),
            RegraFuracao::suporte_cabideiro(),
        )?;
        vao_com(tx, vec![cabideiro(1, None, None)])?;
        alterar_receita(tx, |r| {
            if let Conteudo::Livre(itens) = &mut r.trechos[0].interior.conteudo {
                itens[0] = Item::Cabideiro {
                    no: 1,
                    tubo: id(FALTA),
                    suporte: None,
                    distancia_topo: None,
                };
            }
        })
    });
    referencia_inexistente(&e, "receita.trechos[0].interior.tubo");
}

#[test]
fn distancia_do_topo_fora_da_faixa_e_recusada() {
    for ruim in [Medida::ZERO, mm(1000.5), mm(-5.0)] {
        let e = recusa(|tx| {
            cadastrar(
                tx,
                RegraFuracao::tubo_cabideiro(),
                RegraFuracao::suporte_cabideiro(),
            )?;
            vao_com(tx, vec![cabideiro(1, None, Some(ruim))])
        });
        assert!(
            matches!(&e, Erro::ForaDaFaixa { campo, .. } if campo.ends_with("distancia_topo")),
            "{e}"
        );
    }
}

#[test]
fn distancia_do_topo_no_limite_e_aceita() {
    aceita(|tx| {
        cadastrar(
            tx,
            RegraFuracao::tubo_cabideiro(),
            RegraFuracao::suporte_cabideiro(),
        )?;
        vao_com(tx, vec![cabideiro(1, None, Some(mm(1000.0)))])
    });
}

#[test]
fn vao_do_cabideiro_com_outro_item_e_recusado() {
    let e = recusa(|tx| {
        cadastrar(
            tx,
            RegraFuracao::tubo_cabideiro(),
            RegraFuracao::suporte_cabideiro(),
        )?;
        vao_com(
            tx,
            vec![
                cabideiro(1, None, None),
                Item::PrateleiraFixa {
                    no: 2,
                    altura: Tamanho::Proporcao(1),
                },
            ],
        )
    });
    assert!(
        matches!(e, Erro::CabideiroComOutroItem { no: 1, .. }),
        "{e}"
    );
}

#[test]
fn dois_cabideiros_no_mesmo_vao_sao_recusados() {
    let e = recusa(|tx| {
        cadastrar(
            tx,
            RegraFuracao::tubo_cabideiro(),
            RegraFuracao::suporte_cabideiro(),
        )?;
        vao_com(tx, vec![cabideiro(1, None, None), cabideiro(2, None, None)])
    });
    assert!(
        matches!(e, Erro::CabideiroComOutroItem { no: 1, .. }),
        "{e}"
    );
}

#[test]
fn tipos_e_regras_novos_vao_e_voltam_no_json() {
    let tipo = serde_json::to_value(TipoFerragem::TuboCabideiro).unwrap();
    assert_eq!(tipo, "tubo_cabideiro");
    let tipo = serde_json::to_value(TipoFerragem::SuporteCabideiro).unwrap();
    assert_eq!(tipo, "suporte_cabideiro");

    for regra in [
        RegraFuracao::tubo_cabideiro(),
        RegraFuracao::suporte_cabideiro(),
    ] {
        let v = serde_json::to_value(&regra).unwrap();
        let de_volta: RegraFuracao = serde_json::from_value(v).unwrap();
        assert_eq!(de_volta, regra);
    }
    let v = serde_json::to_value(RegraFuracao::tubo_cabideiro()).unwrap();
    assert_eq!(v["modelo"], "tubo_cabideiro");
    assert_eq!(v["distancia_topo"], serde_json::json!(60.0));
    let v = serde_json::to_value(RegraFuracao::suporte_cabideiro()).unwrap();
    assert_eq!(v["modelo"], "suporte_cabideiro");
    assert_eq!(v["furos"], 2);
}

#[test]
fn item_de_cabideiro_vai_e_volta_e_os_opcionais_somem_quando_vazios() {
    let completo = cabideiro(3, Some(SUPORTE_DO_TUBO), Some(mm(90.0)));
    let v = serde_json::to_value(&completo).unwrap();
    assert_eq!(v["tipo"], "cabideiro");
    assert_eq!(v["no"], 3);
    assert_eq!(v["distancia_topo"], serde_json::json!(90.0));
    let de_volta: Item = serde_json::from_value(v).unwrap();
    assert_eq!(de_volta, completo);

    let vazio = cabideiro(3, None, None);
    let v = serde_json::to_value(&vazio).unwrap();
    assert!(v.get("suporte").is_none(), "{v}");
    assert!(v.get("distancia_topo").is_none(), "{v}");
    let de_volta: Item = serde_json::from_value(v).unwrap();
    assert_eq!(de_volta, vazio);
}

#[test]
fn itens_padrao_do_cabideiro_so_aparecem_quando_existem() {
    let vazio = ItensPadrao::default();
    let v = serde_json::to_value(vazio).unwrap();
    assert!(v.get("tubo_cabideiro").is_none(), "{v}");
    assert!(v.get("suporte_cabideiro").is_none(), "{v}");

    let com = ItensPadrao {
        tubo_cabideiro: Some(id(TUBO)),
        suporte_cabideiro: Some(id(SUPORTE_DO_TUBO)),
        ..ItensPadrao::default()
    };
    let v = serde_json::to_value(com).unwrap();
    let de_volta: ItensPadrao = serde_json::from_value(v).unwrap();
    assert_eq!(de_volta, com);
}

#[test]
fn medidas_de_proposta_do_tubo_e_do_suporte() {
    let tubo = RegraTuboCabideiro::default();
    assert_eq!(tubo.comprimento_desconto, mm(4.0));
    assert_eq!(tubo.distancia_topo, mm(60.0));
    assert_eq!(tubo.largura_secao, mm(30.0));
    assert_eq!(tubo.altura_secao, mm(15.0));
    assert_eq!(tubo.largura_maxima_sem_apoio, mm(1000.0));
    assert_eq!(tubo.profundidade_minima, mm(500.0));
    assert_eq!(tubo.altura_minima_livre, mm(900.0));
    let suporte = RegraSuporteCabideiro::default();
    assert_eq!(suporte.furos, 2);
    assert_eq!(suporte.diametro_furo, mm(3.0));
    assert_eq!(suporte.profundidade_furo, mm(10.0));
    assert_eq!(suporte.distancia_entre_furos, mm(32.0));
}
