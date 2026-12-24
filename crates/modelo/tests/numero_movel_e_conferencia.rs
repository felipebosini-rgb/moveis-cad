//! Número fixo do móvel (nunca reaproveitado), contador do projeto e conferência da regra de
//! furação do item de ferragem: criação, numeração de arquivo antigo, validação, desfazer e
//! refazer, e abrir JSON sem os campos novos.

mod comum;

use comum::*;
use modelo::*;

fn movel_novo(ambiente: Id<Ambiente>, nome: &str) -> Movel {
    Movel {
        proximo_numero_peca: 1,
        ambiente,
        nome: nome.into(),
        posicao: Transformacao::identidade(),
        receita: None,
        ajustes: vec![],
        encostado_em: None,
        etiquetas: vec![],
        numero: 0,
        bancada: None,
    }
}

fn numero(p: &Projeto, id: Id<Movel>) -> u32 {
    p.obter(id).expect("móvel").numero
}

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

// ---------------------------------------------------------------- número do móvel

#[test]
fn inserir_movel_numera_em_sequencia_e_respeita_o_numero_que_ja_vem() {
    let mut p = exemplo();
    assert_eq!(p.meta().proximo_numero_movel, 1);
    let ((a, b), _) = p
        .transacao("dois móveis", |tx| {
            Ok((
                tx.inserir_movel(movel_novo(id(COZINHA), "A")),
                tx.inserir_movel(movel_novo(id(COZINHA), "B")),
            ))
        })
        .expect("dois");
    assert_eq!((numero(&p, a), numero(&p, b)), (1, 2));
    assert_eq!(p.meta().proximo_numero_movel, 3);

    // Móvel que já traz número (livre e menor que o contador) vem como está, e o contador
    // não anda.
    p.transacao("apagar B", |tx| tx.remover_movel_em_cascata(b))
        .unwrap();
    let (c, _) = p
        .transacao("com número", |tx| {
            Ok(tx.inserir_movel(Movel {
                numero: 2,
                ..movel_novo(id(COZINHA), "C")
            }))
        })
        .expect("número livre");
    assert_eq!(numero(&p, c), 2);
    assert_eq!(p.meta().proximo_numero_movel, 3);

    // Número que já está em uso é recusado.
    let erro = p
        .transacao("repetido", |tx| {
            Ok(tx.inserir_movel(Movel {
                numero: 1,
                ..movel_novo(id(COZINHA), "D")
            }))
        })
        .expect_err("1 é de A");
    assert!(matches!(
        erro,
        Erro::NumeroDeMovelRepetido { numero: 1, .. }
    ));
    p.validar().expect("válido");
}

#[test]
fn numero_nunca_e_reaproveitado_ao_apagar() {
    let mut p = exemplo();
    let (a, _) = p
        .transacao("a", |tx| Ok(tx.inserir_movel(movel_novo(id(COZINHA), "A"))))
        .unwrap();
    assert_eq!(numero(&p, a), 1);
    p.transacao("apagar", |tx| tx.remover_movel_em_cascata(a))
        .unwrap();
    let (b, _) = p
        .transacao("b", |tx| Ok(tx.inserir_movel(movel_novo(id(COZINHA), "B"))))
        .unwrap();
    assert_eq!(numero(&p, b), 2, "apagar o móvel não devolve o número");
    assert_eq!(p.meta().proximo_numero_movel, 3);
}

#[test]
fn desfazer_a_criacao_devolve_o_numero_so_porque_nada_foi_criado_depois() {
    // O contador é um dado do projeto e entra no registro da transação: desfazer a criação
    // volta ao estado de antes, inclusive o contador. Como o histórico é uma pilha, isso só
    // acontece quando nenhum outro móvel foi criado depois (esses já foram desfeitos antes).
    let mut p = exemplo();
    let mut h = Historico::novo(100);
    let (a, r) = p
        .transacao("a", |tx| Ok(tx.inserir_movel(movel_novo(id(COZINHA), "A"))))
        .unwrap();
    h.registrar(r);
    let (b, r) = p
        .transacao("b", |tx| Ok(tx.inserir_movel(movel_novo(id(COZINHA), "B"))))
        .unwrap();
    h.registrar(r);
    assert_eq!((numero(&p, a), numero(&p, b)), (1, 2));

    // Desfaz só a criação de B: A continua com 1 e o 2 volta a ficar livre.
    h.desfazer(&mut p).unwrap().expect("desfez B");
    assert!(p.obter(b).is_none());
    assert_eq!(numero(&p, a), 1);
    assert_eq!(p.meta().proximo_numero_movel, 2);
    let (c, _) = p
        .transacao("c", |tx| Ok(tx.inserir_movel(movel_novo(id(COZINHA), "C"))))
        .unwrap();
    assert_eq!(numero(&p, c), 2);

    // Refazer não existe mais (uma ação nova limpa o "refazer"), mas desfazer + refazer sem ação
    // nova devolve o mesmo móvel com o mesmo número.
    let mut q = exemplo();
    let mut h = Historico::novo(100);
    let (m, r) = q
        .transacao("m", |tx| Ok(tx.inserir_movel(movel_novo(id(COZINHA), "M"))))
        .unwrap();
    h.registrar(r);
    h.desfazer(&mut q).unwrap().unwrap();
    h.refazer(&mut q).unwrap().unwrap();
    assert_eq!(numero(&q, m), 1);
    assert_eq!(q.meta().proximo_numero_movel, 2);
}

#[test]
fn colar_movel_numerado_exige_zerar_o_numero() {
    let mut p = exemplo();
    let (a, _) = p
        .transacao("a", |tx| Ok(tx.inserir_movel(movel_novo(id(COZINHA), "A"))))
        .unwrap();
    let mut copia = p.obter(a).unwrap().clone();
    copia.nome = "Cópia".into();
    let erro = p
        .transacao("colar", |tx| Ok(tx.inserir_movel(copia.clone())))
        .expect_err("o número 1 já existe");
    assert!(matches!(
        erro,
        Erro::NumeroDeMovelRepetido { numero: 1, .. }
    ));
    copia.numero = 0;
    let (c, _) = p
        .transacao("colar", |tx| Ok(tx.inserir_movel(copia)))
        .unwrap();
    assert_eq!(numero(&p, c), 2);
}

#[test]
fn numerar_moveis_sem_numero_e_deterministico() {
    // Mesmos móveis inseridos em ordens diferentes, com identificadores diferentes: o número
    // sai da ordem do ambiente, do nome do móvel e do identificador, não da ordem de inserção.
    fn montar(ordem_de_insercao: &[usize]) -> Projeto {
        let mut p = exemplo();
        p.transacao("moveis", |tx| {
            tx.inserir_com_id(
                id(500),
                Ambiente {
                    codigo: 0,
                    nivel: None,
                    nome: "Quarto".into(),
                    pe_direito: 2600.0,
                    ordem: 0,
                    etiquetas: vec![],
                },
            )?;
            let todos = [
                (id(COZINHA), "Zeta", 900u128),
                (id(COZINHA), "Alfa", 901),
                (id(500), "Cômoda", 902),
                (id(500), "Cômoda", 903),
            ];
            for &i in ordem_de_insercao {
                let (amb, nome, n) = todos[i];
                tx.inserir_com_id(id(n), movel_novo(amb, nome))?;
            }
            Ok(())
        })
        .unwrap();
        p
    }
    let mut a = montar(&[0, 1, 2, 3]);
    let mut b = montar(&[3, 2, 1, 0]);
    let (total_a, _) = a
        .transacao("numerar", |tx| Ok(tx.numerar_moveis_sem_numero()))
        .unwrap();
    let (total_b, _) = b
        .transacao("numerar", |tx| Ok(tx.numerar_moveis_sem_numero()))
        .unwrap();
    // Os 4 móveis do teste e o balcão do exemplo base (que também nasce sem número).
    assert_eq!((total_a, total_b), (5, 5));
    let numeros = |p: &Projeto| -> Vec<u32> {
        [902u128, 903, 901, BALCAO, 900]
            .map(|n| numero(p, id(n)))
            .to_vec()
    };
    // Quarto (ordem 0) antes da cozinha; Alfa < Balcão < Zeta; empate de nome pelo identificador.
    assert_eq!(numeros(&a), vec![1, 2, 3, 4, 5]);
    assert_eq!(numeros(&a), numeros(&b));
    assert_eq!(a.meta().proximo_numero_movel, 6);
    // Quem já tem número não muda e uma segunda chamada não faz nada.
    let (de_novo, _) = a
        .transacao("de novo", |tx| Ok(tx.numerar_moveis_sem_numero()))
        .unwrap_or((0, Registro::default()));
    assert_eq!(de_novo, 0);
}

#[test]
fn validacao_dos_numeros_de_movel() {
    // Repetido.
    let mut p = exemplo();
    let erro = p
        .transacao("repetido", |tx| {
            tx.alterar_meta(|m| m.proximo_numero_movel = 10);
            tx.inserir_com_id(
                id(900),
                Movel {
                    numero: 3,
                    ..movel_novo(id(COZINHA), "A")
                },
            )?;
            tx.inserir_com_id(
                id(901),
                Movel {
                    numero: 3,
                    ..movel_novo(id(COZINHA), "B")
                },
            )?;
            Ok(())
        })
        .expect_err("número repetido");
    assert!(
        matches!(erro, Erro::NumeroDeMovelRepetido { numero: 3, .. }),
        "{erro:?}"
    );
    assert!(erro.to_string().contains('3'), "{erro}");

    // Igual ou maior que o contador.
    let mut p = exemplo();
    let erro = p
        .transacao("fora do contador", |tx| {
            tx.alterar_meta(|m| m.proximo_numero_movel = 3);
            tx.inserir_com_id(
                id(900),
                Movel {
                    numero: 3,
                    ..movel_novo(id(COZINHA), "A")
                },
            )
        })
        .expect_err("número igual ao contador");
    assert!(
        matches!(
            erro,
            Erro::NumeroDeMovelForaDoContador {
                numero: 3,
                proximo: 3,
                ..
            }
        ),
        "{erro:?}"
    );

    // Contador zerado.
    let mut p = exemplo();
    let antes = json(&p);
    let erro = p
        .transacao("zerado", |tx| {
            tx.alterar_meta(|m| m.proximo_numero_movel = 0);
            Ok(())
        })
        .expect_err("contador zero");
    assert!(matches!(erro, Erro::ContadorDeMoveisZerado), "{erro:?}");
    assert_eq!(json(&p), antes, "a recusa deixa o projeto intacto");

    // Peças por unidade zero (kit indivisível precisa ter ao menos 1).
    let mut p = exemplo();
    let antes = json(&p);
    let erro = p
        .transacao("kit zero", |tx| {
            tx.alterar(id::<ItemFerragem>(MINIFIX), |i| i.pecas_por_unidade = 0)
        })
        .expect_err("pecas_por_unidade zero");
    assert!(matches!(erro, Erro::PecasPorUnidadeZero { .. }), "{erro:?}");
    assert!(erro.to_string().contains("pelo menos 1"), "{erro}");
    assert_eq!(json(&p), antes, "a recusa deixa o projeto intacto");

    // Número zero (sem número) é válido em qualquer contador: arquivo antigo.
    let mut p = exemplo();
    p.transacao("sem número", |tx| {
        tx.inserir_com_id(id(900), movel_novo(id(COZINHA), "A"))
    })
    .expect("sem número é válido");
}

// ---------------------------------------------------------------- conferência da regra

#[test]
fn mudar_o_nome_mantem_a_conferencia_e_mudar_a_regra_apaga() {
    let (mut p, item) = projeto_com_item_conferido();
    p.transacao("nome", |tx| {
        tx.alterar(item, |i| i.nome = "Minifix 15 mm".into())
    })
    .unwrap();
    assert_eq!(p.obter(item).unwrap().conferido_em, Some(conferencia()));
    p.transacao("regra", |tx| {
        tx.alterar(item, |i| i.regra = RegraFuracao::cavilha())
    })
    .unwrap();
    assert_eq!(p.obter(item).unwrap().conferido_em, None, "regra mudou");
}

#[test]
fn apagar_a_conferencia_desfaz_e_refaz() {
    let (mut p, item) = projeto_com_item_conferido();
    let mut h = Historico::novo(100);
    let (_, r) = p
        .transacao("regra", |tx| {
            tx.alterar(item, |i| i.regra = RegraFuracao::cavilha())
        })
        .unwrap();
    h.registrar(r);
    assert!(p.obter(item).unwrap().conferido_em.is_none());
    h.desfazer(&mut p).unwrap().unwrap();
    assert_eq!(p.obter(item).unwrap().conferido_em, Some(conferencia()));
    assert_eq!(p.obter(item).unwrap().regra, RegraFuracao::minifix());
    h.refazer(&mut p).unwrap().unwrap();
    assert!(
        p.obter(item).unwrap().conferido_em.is_none(),
        "refazer apaga de novo"
    );
}

#[test]
fn desfazer_e_refazer_a_troca_de_regra_com_a_mesma_marca_nao_apagam_a_conferencia() {
    let (mut p, item) = projeto_com_item_conferido();
    let antes = p.clone();
    // Regra nova: a marca sai, como em toda troca de regra.
    let (_, primeira) = p
        .transacao("regra", |tx| {
            tx.alterar(item, |i| i.regra = RegraFuracao::cavilha())
        })
        .unwrap();
    assert!(p.obter(item).unwrap().conferido_em.is_none());
    // A mesma marca (mesma pessoa, mesmo dia) volta numa segunda transação.
    let (_, segunda) = p
        .transacao("conferir", |tx| {
            tx.alterar(item, |i| i.conferido_em = Some(conferencia()))
        })
        .unwrap();
    let depois = p.clone();
    let mut registro = primeira;
    registro
        .fundir(segunda)
        .expect("os dois registros se fundem");
    // Desfazer o registro fundido volta ao projeto de antes, com a marca.
    p.aplicar(&registro.inverso()).expect("desfaz");
    assert_eq!(p, antes, "desfazer não pode apagar a conferência");
    // Refazer dá o projeto de depois.
    p.aplicar(&registro).expect("refaz");
    assert_eq!(p, depois);
    // O registro aplicado num clone do projeto de antes dá o de depois.
    let mut copia = antes.clone();
    copia.aplicar(&registro).expect("aplica no clone");
    assert_eq!(copia, depois);
}

#[test]
fn regra_nova_com_conferencia_renovada_na_mesma_transacao_e_respeitada() {
    let (mut p, item) = projeto_com_item_conferido();
    let mut h = Historico::novo(100);
    let nova = Conferencia {
        data: "2027-01-10".into(),
        por: "João".into(),
    };
    let (_, r) = p
        .transacao("regra e conferência", |tx| {
            tx.alterar(item, |i| {
                i.regra = RegraFuracao::cavilha();
                i.conferido_em = Some(nova.clone());
            })
        })
        .unwrap();
    h.registrar(r);
    assert_eq!(p.obter(item).unwrap().conferido_em, Some(nova.clone()));
    h.desfazer(&mut p).unwrap().unwrap();
    assert_eq!(p.obter(item).unwrap().conferido_em, Some(conferencia()));
    h.refazer(&mut p).unwrap().unwrap();
    assert_eq!(p.obter(item).unwrap().conferido_em, Some(nova));
}

#[test]
fn item_sem_conferencia_continua_sem_conferencia_ao_mudar_a_regra() {
    let mut p = exemplo();
    let item = id::<ItemFerragem>(MINIFIX);
    assert!(p.obter(item).unwrap().conferido_em.is_none());
    p.transacao("regra", |tx| {
        tx.alterar(item, |i| i.regra = RegraFuracao::cavilha())
    })
    .unwrap();
    assert!(p.obter(item).unwrap().conferido_em.is_none());
}

// ---------------------------------------------------------------- arquivo antigo

#[test]
fn json_antigo_sem_os_campos_novos_abre() {
    let mut p = exemplo();
    p.transacao("estado novo", |tx| {
        tx.alterar_meta(|m| m.proximo_numero_movel = 5);
        tx.inserir_com_id(
            id(900),
            Movel {
                numero: 4,
                ..movel_novo(id(COZINHA), "A")
            },
        )?;
        tx.alterar(id::<ItemFerragem>(MINIFIX), |i| {
            i.conferido_em = Some(conferencia());
            i.pecas_por_unidade = 2;
        })
    })
    .unwrap();
    let mut v = serde_json::to_value(&p).unwrap();
    // Com os campos novos, eles aparecem no JSON...
    assert_eq!(v["meta"]["proximo_numero_movel"], 5);
    assert_eq!(v["moveis"][id::<Movel>(900).to_string()]["numero"], 4);
    let item = id::<ItemFerragem>(MINIFIX).to_string();
    assert_eq!(v["itens_ferragem"][&item]["pecas_por_unidade"], 2);
    assert!(v["itens_ferragem"][&item]["conferido_em"].is_object());
    // ...e arquivo de antes deles abre com os valores de partida.
    v["meta"]
        .as_object_mut()
        .unwrap()
        .remove("proximo_numero_movel");
    for m in v["moveis"].as_object_mut().unwrap().values_mut() {
        m.as_object_mut().unwrap().remove("numero");
    }
    for i in v["itens_ferragem"].as_object_mut().unwrap().values_mut() {
        let i = i.as_object_mut().unwrap();
        i.remove("conferido_em");
        i.remove("pecas_por_unidade");
    }
    let antigo: Projeto = serde_json::from_value(v).expect("arquivo antigo abre");
    assert_eq!(antigo.meta().proximo_numero_movel, 1);
    assert!(antigo.moveis().iter().all(|(_, m)| m.numero == 0));
    assert!(
        antigo
            .itens_ferragem()
            .iter()
            .all(|(_, i)| i.conferido_em.is_none() && i.pecas_por_unidade == 1)
    );
}

#[test]
fn valores_de_partida_nao_sao_gravados() {
    let p = exemplo();
    let v = serde_json::to_value(&p).unwrap();
    assert!(v["meta"].get("proximo_numero_movel").is_none());
    for m in v["moveis"].as_object().unwrap().values() {
        assert!(m.get("numero").is_none());
    }
    for i in v["itens_ferragem"].as_object().unwrap().values() {
        assert!(i.get("conferido_em").is_none());
        assert!(i.get("pecas_por_unidade").is_none());
    }
}
