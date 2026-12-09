//! O arremate por trecho (`Acabamentos::arremate`): a régua de acabamento que fecha a folga entre
//! o móvel e a parede (esquerda e direita) ou o teto (superior). A validação recusa a folga fora
//! da faixa (lateral até 300 mm, superior até 600 mm), a sobra acima de 50 mm, o retorno acima
//! de 150 mm, o material que não é chapa, o lado de canto, o superior de quem passa num canto
//! quando o que para nele é mais alto e o superior de qualquer trecho de um canto diagonal (que
//! ainda não leva arremate superior). O JSON só grava a chave quando há arremate, e vai e volta
//! sem mudar nada.

mod comum;

use comum::*;
use modelo::*;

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

/// Altera o trecho `i` do balcão do exemplo.
fn alterar_trecho(tx: &mut Tx<'_>, i: usize, f: impl FnOnce(&mut Trecho)) -> Result<(), Erro> {
    tx.alterar(id::<Movel>(BALCAO), |m| {
        if let Some(r) = &mut m.receita {
            f(&mut r.trechos[i]);
        }
    })
}

/// Um arremate de `folga_mm` sem sobra, retorno nem material: os padrões da receita.
fn arremate(folga_mm: f64) -> Arremate {
    Arremate {
        folga: mm(folga_mm),
        sobra: None,
        retorno: None,
        material: None,
    }
}

/// Marca o arremate de um lado do trecho `i` com a folga dada.
fn marcar(tx: &mut Tx<'_>, i: usize, lado: LadoDoArremate, folga_mm: f64) -> Result<(), Erro> {
    alterar_trecho(tx, i, |t| {
        t.acabamentos.arremate[lado.indice()] = Some(arremate(folga_mm));
    })
}

/// O balcão do exemplo com um segundo trecho ("B") e um canto cego entre eles: o trecho `passa`
/// é o que chega à parede (A ou B), e o outro para encostado nele pelo lado `virada`.
fn em_l(tx: &mut Tx<'_>, virada: Lado, passa: Passa) -> Result<(), Erro> {
    tx.alterar(id::<Movel>(BALCAO), |m| {
        if let Some(r) = &mut m.receita {
            let mut segundo = r.trechos[0].clone();
            segundo.interior = Vao {
                no: 101,
                conteudo: Conteudo::Livre(Vec::new()),
            };
            segundo.frentes.clear();
            segundo.acabamentos = Acabamentos::default();
            r.trechos.push(segundo);
            r.cantos = vec![Canto {
                virada,
                passa,
                tipo: TipoDeCanto::Cego,
                regua: Medida::ZERO,
            }];
            r.proximo_no = 200;
        }
    })
}

/// O L de [`em_l`] com o canto trocado por um diagonal, como o motor grava (sem régua).
fn em_diagonal(tx: &mut Tx<'_>) -> Result<(), Erro> {
    tx.alterar(id::<Movel>(BALCAO), |m| {
        if let Some(r) = &mut m.receita {
            r.cantos[0].tipo = TipoDeCanto::Diagonal;
            r.cantos[0].regua = Medida::ZERO;
        }
    })
}

/// Um canto em U: o trecho do meio (B) passa nos dois, A para no primeiro e C no segundo.
fn em_u(tx: &mut Tx<'_>) -> Result<(), Erro> {
    em_l(tx, Lado::Esquerda, Passa::Primeiro)?;
    tx.alterar(id::<Movel>(BALCAO), |m| {
        if let Some(r) = &mut m.receita {
            let mut terceiro = r.trechos[1].clone();
            terceiro.interior = Vao {
                no: 102,
                conteudo: Conteudo::Livre(Vec::new()),
            };
            r.trechos.push(terceiro);
            r.cantos = vec![
                Canto {
                    virada: Lado::Esquerda,
                    passa: Passa::Segundo,
                    tipo: TipoDeCanto::Cego,
                    regua: Medida::ZERO,
                },
                Canto {
                    virada: Lado::Direita,
                    passa: Passa::Primeiro,
                    tipo: TipoDeCanto::Cego,
                    regua: Medida::ZERO,
                },
            ];
        }
    })
}

#[test]
fn lado_tem_indice_descricao_e_volta_do_indice() {
    assert_eq!(LadoDoArremate::TODOS.len(), 3);
    for (i, lado) in LadoDoArremate::TODOS.into_iter().enumerate() {
        assert_eq!(lado.indice(), i);
        assert_eq!(LadoDoArremate::de_indice(i), Some(lado));
    }
    assert_eq!(LadoDoArremate::de_indice(3), None);
    assert_eq!(LadoDoArremate::Esquerdo.descricao(), "esquerdo");
    assert_eq!(LadoDoArremate::Direito.descricao(), "direito");
    assert_eq!(LadoDoArremate::Superior.descricao(), "superior");
}

#[test]
fn padroes_do_arremate_sao_10_e_50_mm() {
    assert_eq!(SOBRA_PADRAO_DO_ARREMATE, mm(10.0));
    assert_eq!(RETORNO_PADRAO_DO_ARREMATE, mm(50.0));
}

#[test]
fn trecho_sem_arremate_nao_grava_a_chave() {
    // Um móvel sem arremate nenhum (o exemplo) não tem `arremate` no JSON do trecho.
    let p = exemplo();
    let v = serde_json::to_value(p.obter(id::<Movel>(BALCAO)).unwrap()).unwrap();
    let trecho = &v["receita"]["trechos"][0];
    assert!(trecho.get("acabamentos").is_none(), "{trecho}");
}

#[test]
fn arremate_vai_e_volta_no_json() {
    let p = aceita(|tx| {
        marcar(tx, 0, LadoDoArremate::Esquerdo, 40.0)?;
        alterar_trecho(tx, 0, |t| {
            t.acabamentos.arremate[LadoDoArremate::Superior.indice()] = Some(Arremate {
                folga: mm(180.0),
                sobra: Some(Medida::ZERO),
                retorno: Some(mm(30.0)),
                material: Some(id(MDF18)),
            });
        })
    });
    let v = serde_json::to_value(p.obter(id::<Movel>(BALCAO)).unwrap()).unwrap();
    let arremates = &v["receita"]["trechos"][0]["acabamentos"]["arremate"];
    assert_eq!(arremates[0]["folga"], 40.0);
    // Sem sobra nem retorno nem material, essas chaves não são gravadas (vale o padrão).
    assert!(arremates[0].get("sobra").is_none());
    assert!(arremates[0].get("retorno").is_none());
    assert!(arremates[0].get("material").is_none());
    assert_eq!(arremates[1], serde_json::Value::Null);
    // Sobra 0 e retorno 0 são valores: vão gravados.
    assert_eq!(arremates[2]["folga"], 180.0);
    assert_eq!(arremates[2]["sobra"], 0.0);
    assert_eq!(arremates[2]["retorno"], 30.0);
    // Vai e volta: lê de volta o mesmo projeto.
    let texto = serde_json::to_string(&p).unwrap();
    let lido: Projeto = serde_json::from_str(&texto).unwrap();
    assert_eq!(lido, p);
}

#[test]
fn arremate_em_trecho_reto_e_valido() {
    aceita(|tx| {
        marcar(tx, 0, LadoDoArremate::Esquerdo, 40.0)?;
        marcar(tx, 0, LadoDoArremate::Direito, 25.0)?;
        marcar(tx, 0, LadoDoArremate::Superior, 180.0)
    });
}

#[test]
fn folga_fora_da_faixa_e_recusada_e_o_limite_vale() {
    // Lateral: zero, 301 mm e 300 mm (o limite, que vale).
    let erro = recusa(|tx| marcar(tx, 0, LadoDoArremate::Esquerdo, 0.0));
    assert!(matches!(erro, Erro::ForaDaFaixa { .. }), "{erro}");
    let erro = recusa(|tx| marcar(tx, 0, LadoDoArremate::Direito, 301.0));
    assert!(matches!(erro, Erro::ForaDaFaixa { .. }), "{erro}");
    aceita(|tx| marcar(tx, 0, LadoDoArremate::Esquerdo, 300.0));
    // Superior: 601 mm recusado e 600 mm aceito.
    let erro = recusa(|tx| marcar(tx, 0, LadoDoArremate::Superior, 601.0));
    assert!(matches!(erro, Erro::ForaDaFaixa { .. }), "{erro}");
    aceita(|tx| marcar(tx, 0, LadoDoArremate::Superior, 600.0));
}

#[test]
fn sobra_e_retorno_fora_da_faixa_sao_recusados() {
    let com = |sobra: Option<Medida>, retorno: Option<Medida>| {
        move |tx: &mut Tx<'_>| {
            alterar_trecho(tx, 0, |t| {
                t.acabamentos.arremate[LadoDoArremate::Esquerdo.indice()] = Some(Arremate {
                    folga: mm(40.0),
                    sobra,
                    retorno,
                    material: None,
                });
            })
        }
    };
    let erro = recusa(com(Some(mm(51.0)), None));
    assert!(matches!(erro, Erro::ForaDaFaixa { .. }), "{erro}");
    let erro = recusa(com(None, Some(mm(151.0))));
    assert!(matches!(erro, Erro::ForaDaFaixa { .. }), "{erro}");
    // Os limites valem, e zero também (sem sobra, sem retorno).
    aceita(com(Some(mm(50.0)), Some(mm(150.0))));
    aceita(com(Some(Medida::ZERO), Some(Medida::ZERO)));
}

#[test]
fn material_que_nao_e_chapa_e_recusado() {
    let erro = recusa(|tx| {
        alterar_trecho(tx, 0, |t| {
            t.acabamentos.arremate[LadoDoArremate::Esquerdo.indice()] = Some(Arremate {
                folga: mm(40.0),
                sobra: None,
                retorno: None,
                material: Some(id(FITA)),
            });
        })
    });
    assert!(matches!(erro, Erro::TipoDeMaterialErrado { .. }), "{erro}");
}

#[test]
fn arremate_no_lado_de_canto_e_recusado_no_l() {
    // Virada Direita, o trecho A passa: A encosta pelo direito, B (que para) pelo esquerdo. O
    // arremate nesses lados é recusado com a frase; o outro lado de cada um vale.
    let erro = recusa(|tx| {
        em_l(tx, Lado::Direita, Passa::Primeiro)?;
        marcar(tx, 0, LadoDoArremate::Direito, 40.0)
    });
    assert!(
        matches!(
            erro,
            Erro::ArremateNoCanto {
                trecho: 0,
                lado: LadoDoArremate::Direito,
                ..
            }
        ),
        "{erro}"
    );
    assert!(
        erro.to_string()
            .contains("o lado direito do trecho A encosta no canto e não leva arremate"),
        "{erro}"
    );
    let erro = recusa(|tx| {
        em_l(tx, Lado::Direita, Passa::Primeiro)?;
        marcar(tx, 1, LadoDoArremate::Esquerdo, 40.0)
    });
    assert!(
        matches!(
            erro,
            Erro::ArremateNoCanto {
                trecho: 1,
                lado: LadoDoArremate::Esquerdo,
                ..
            }
        ),
        "{erro}"
    );
    aceita(|tx| {
        em_l(tx, Lado::Direita, Passa::Primeiro)?;
        marcar(tx, 0, LadoDoArremate::Esquerdo, 40.0)?;
        marcar(tx, 1, LadoDoArremate::Direito, 40.0)
    });
}

#[test]
fn u_recusa_o_meio_nos_dois_lados_e_aceita_o_superior() {
    // No U o trecho do meio (B) passa nos dois cantos: encosta pelos dois lados, então o
    // arremate lateral dele é recusado nos dois; o superior de B (que passa, com alturas iguais)
    // vale, e o de A e C (que param) também.
    for lado in [LadoDoArremate::Esquerdo, LadoDoArremate::Direito] {
        let erro = recusa(|tx| {
            em_u(tx)?;
            marcar(tx, 1, lado, 40.0)
        });
        assert!(
            matches!(erro, Erro::ArremateNoCanto { trecho: 1, .. }),
            "{erro}"
        );
    }
    aceita(|tx| {
        em_u(tx)?;
        marcar(tx, 1, LadoDoArremate::Superior, 40.0)?;
        marcar(tx, 0, LadoDoArremate::Superior, 40.0)?;
        marcar(tx, 2, LadoDoArremate::Superior, 40.0)
    });
}

#[test]
fn superior_de_quem_passa_e_recusado_se_o_que_para_e_mais_alto() {
    // A passa e B para nele pelo canto esquerdo. B tem 100 mm a mais de altura: a régua do
    // superior de A bateria na caixa de B. Recusado, com a frase.
    let erro = recusa(|tx| {
        em_l(tx, Lado::Esquerda, Passa::Primeiro)?;
        alterar_trecho(tx, 1, |t| t.caixa.altura += mm(100.0))?;
        marcar(tx, 0, LadoDoArremate::Superior, 40.0)
    });
    assert!(
        matches!(
            erro,
            Erro::ArremateAlturaNoCanto {
                trecho: 0,
                vizinho: 1,
                ..
            }
        ),
        "{erro}"
    );
    assert!(
        erro.to_string().contains(
            "o trecho B é mais alto que o A no canto: o arremate superior do A atravessaria o B"
        ),
        "{erro}"
    );
}

#[test]
fn superior_de_quem_passa_e_recusado_se_o_topo_do_que_para_com_tamponamento_e_mais_alto() {
    // A passa e fica 10 mm acima de B, que para. B tem tamponamento superior (material de 18 mm,
    // o da frente): o topo de B fica 8 mm acima do de A. A régua do superior de A bateria no
    // tamponamento de B. Recusado, com a frase. Sem o tamponamento, o de A sai (o topo de B
    // fica 10 mm abaixo).
    let com_tamp_em_b = |tx: &mut Tx<'_>| {
        em_l(tx, Lado::Esquerda, Passa::Primeiro)?;
        alterar_trecho(tx, 0, |t| t.caixa.altura += mm(10.0))?;
        alterar_trecho(tx, 1, |t| {
            t.acabamentos.tamponamento[LadoDoTamponamento::Superior.indice()] =
                Some(Tamponamento {
                    material: None,
                    avanco_frontal: None,
                });
        })?;
        marcar(tx, 0, LadoDoArremate::Superior, 40.0)
    };
    let erro = recusa(com_tamp_em_b);
    assert!(
        matches!(
            erro,
            Erro::ArremateAlturaNoCanto {
                trecho: 0,
                vizinho: 1,
                ..
            }
        ),
        "{erro}"
    );
    let aceita_sem_tamp = aceita(|tx| {
        em_l(tx, Lado::Esquerda, Passa::Primeiro)?;
        alterar_trecho(tx, 0, |t| t.caixa.altura += mm(10.0))?;
        marcar(tx, 0, LadoDoArremate::Superior, 40.0)
    });
    assert!(
        aceita_sem_tamp
            .obter(id::<Movel>(BALCAO))
            .and_then(|m| m.receita.as_ref())
            .is_some()
    );
}

#[test]
fn encosto_exato_do_tamponamento_de_quem_para_nao_e_recusado() {
    // N3: A passa com arremate superior; B para, com tamponamento superior de 18. Com B 18 mm mais
    // baixo, o topo de B (face − 18 + 18) é igual ao de A: encosta e não colide, então sai. Com B
    // 17 mm mais baixo, o topo de B passa 1 mm do de A: recusado.
    let com_b_mais_baixo = |tx: &mut Tx<'_>, baixo: f64| {
        em_l(tx, Lado::Esquerda, Passa::Primeiro)?;
        alterar_trecho(tx, 1, |t| {
            t.caixa.altura -= mm(baixo);
            t.acabamentos.tamponamento[LadoDoTamponamento::Superior.indice()] =
                Some(Tamponamento {
                    material: None,
                    avanco_frontal: None,
                });
        })?;
        marcar(tx, 0, LadoDoArremate::Superior, 40.0)
    };
    aceita(|tx: &mut Tx<'_>| com_b_mais_baixo(tx, 18.0));
    let erro = recusa(|tx: &mut Tx<'_>| com_b_mais_baixo(tx, 17.0));
    assert!(
        matches!(
            erro,
            Erro::ArremateAlturaNoCanto {
                trecho: 0,
                vizinho: 1,
                ..
            }
        ),
        "{erro}"
    );
}

#[test]
fn superior_de_quem_para_nao_e_recusado_por_ser_mais_alto() {
    // B, que para, pode ser mais alto: o que passa é que tem de caber embaixo do topo dele.
    aceita(|tx| {
        em_l(tx, Lado::Esquerda, Passa::Primeiro)?;
        alterar_trecho(tx, 1, |t| t.caixa.altura += mm(100.0))?;
        marcar(tx, 1, LadoDoArremate::Superior, 40.0)
    });
    // Com alturas iguais, o superior de A sai.
    aceita(|tx| {
        em_l(tx, Lado::Esquerda, Passa::Primeiro)?;
        marcar(tx, 0, LadoDoArremate::Superior, 40.0)
    });
}

#[test]
fn arremate_sem_sobra_nem_retorno_usa_o_padrao() {
    // O arremate só com a folga: a sobra e o retorno ficam `None` (padrão 10 e 50 mm).
    let p = aceita(|tx| marcar(tx, 0, LadoDoArremate::Direito, 25.0));
    let r = p
        .obter(id::<Movel>(BALCAO))
        .unwrap()
        .receita
        .clone()
        .unwrap();
    let a = r.trechos[0]
        .acabamentos
        .arremate_do_lado(LadoDoArremate::Direito)
        .unwrap();
    assert_eq!(a.sobra, None);
    assert_eq!(a.retorno, None);
    assert_eq!(a.material, None);
}

#[test]
fn recusa_do_arremate_diz_a_frase_do_modelo() {
    let r = RecusaDoArremate::NoCanto {
        trecho: 1,
        lado: LadoDoArremate::Esquerdo,
    };
    assert_eq!(
        r.to_string(),
        "o lado esquerdo do trecho B encosta no canto e não leva arremate"
    );
}

#[test]
fn superior_no_canto_diagonal_e_recusado_nos_dois_trechos_com_a_frase() {
    // O canto diagonal liga A e B; o superior de qualquer um dos dois é recusado.
    let erro = recusa(|tx| {
        em_l(tx, Lado::Esquerda, Passa::Primeiro)?;
        em_diagonal(tx)?;
        marcar(tx, 0, LadoDoArremate::Superior, 100.0)
    });
    assert!(
        matches!(erro, Erro::ArremateCantoDiagonal { trecho: 0, .. }),
        "{erro:?}"
    );
    assert!(
        erro.to_string()
            .contains("o canto diagonal ainda não leva arremate superior"),
        "{erro}"
    );
    let erro_b = recusa(|tx| {
        em_l(tx, Lado::Esquerda, Passa::Primeiro)?;
        em_diagonal(tx)?;
        marcar(tx, 1, LadoDoArremate::Superior, 100.0)
    });
    assert!(
        matches!(erro_b, Erro::ArremateCantoDiagonal { trecho: 1, .. }),
        "{erro_b:?}"
    );
}

#[test]
fn lado_de_canto_no_diagonal_e_recusado_por_lados_de_canto() {
    // O lado que encosta no diagonal é recusado pela mesma regra do canto aberto ou cego: a
    // face do canto é do outro trecho.
    assert_eq!(
        lados_de_canto_do_exemplo_diagonal(),
        [[true, false], [false, true]]
    );
    let erro = recusa(|tx| {
        em_l(tx, Lado::Esquerda, Passa::Primeiro)?;
        em_diagonal(tx)?;
        marcar(tx, 0, LadoDoArremate::Esquerdo, 30.0)
    });
    assert!(
        matches!(erro, Erro::ArremateNoCanto { trecho: 0, .. }),
        "{erro:?}"
    );
}

#[test]
fn canto_diagonal_sem_arremate_superior_e_aceito() {
    // Sem arremate nenhum no canto diagonal, o projeto é válido: a recusa é só do arremate.
    aceita(|tx| {
        em_l(tx, Lado::Esquerda, Passa::Primeiro)?;
        em_diagonal(tx)
    });
}

/// Os lados de canto `[esquerdo, direito]` de cada trecho do L com o canto diagonal de
/// [`em_diagonal`], por [`lados_de_canto`]: A (que passa, virada à esquerda) tem o esquerdo e B
/// (que para) tem o direito.
fn lados_de_canto_do_exemplo_diagonal() -> [[bool; 2]; 2] {
    let mut p = exemplo();
    p.transacao("lados", |tx| {
        em_l(tx, Lado::Esquerda, Passa::Primeiro)?;
        em_diagonal(tx)
    })
    .expect("o L diagonal é aceito");
    let r = p
        .obter(id::<Movel>(BALCAO))
        .and_then(|m| m.receita.clone())
        .expect("o balcão tem receita");
    [lados_de_canto(&r, 0), lados_de_canto(&r, 1)]
}
