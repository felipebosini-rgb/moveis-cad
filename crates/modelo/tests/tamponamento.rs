//! O tamponamento por trecho (`Trecho::acabamentos`): a chapa de acabamento por fora da caixa,
//! em um dos quatro lados. A validação recusa o material que não é chapa, o avanço fora de
//! 0 a 100 mm, o lado que encosta em canto e o inferior fora de móvel suspenso; o JSON só grava
//! a chave quando há tamponamento, e vai e volta sem mudar nada.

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

/// Marca o tamponamento de um lado do trecho `i` (material e avanço de fábrica).
fn marcar(tx: &mut Tx<'_>, i: usize, lado: LadoDoTamponamento) -> Result<(), Erro> {
    alterar_trecho(tx, i, |t| {
        t.acabamentos.tamponamento[lado.indice()] = Some(Tamponamento {
            material: None,
            avanco_frontal: None,
        });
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
            r.proximo_no = 300;
        }
    })
}

#[test]
fn lado_tem_indice_descricao_e_volta_do_indice() {
    let descricoes: Vec<&str> = LadoDoTamponamento::TODOS
        .iter()
        .map(|l| l.descricao())
        .collect();
    assert_eq!(
        descricoes,
        vec!["esquerdo", "direito", "superior", "inferior"]
    );
    for (i, lado) in LadoDoTamponamento::TODOS.iter().enumerate() {
        assert_eq!(lado.indice(), i);
        assert_eq!(LadoDoTamponamento::de_indice(i), Some(*lado));
    }
    assert_eq!(LadoDoTamponamento::de_indice(4), None);
}

#[test]
fn trecho_sem_tamponamento_nao_grava_a_chave() {
    let p = exemplo();
    let v = serde_json::to_value(&p).unwrap();
    let trecho = &v["moveis"][Uuid::from_u128(BALCAO).to_string()]["receita"]["trechos"][0];
    assert!(trecho.get("acabamentos").is_none(), "{trecho}");
}

#[test]
fn tamponamento_vai_e_volta_no_json() {
    let p = aceita(|tx| {
        alterar_trecho(tx, 0, |t| {
            t.acabamentos.tamponamento[LadoDoTamponamento::Esquerdo.indice()] =
                Some(Tamponamento {
                    material: Some(id(MDF6)),
                    avanco_frontal: Some(mm(30.0)),
                });
            t.acabamentos.tamponamento[LadoDoTamponamento::Superior.indice()] =
                Some(Tamponamento {
                    material: None,
                    avanco_frontal: None,
                });
        })
    });
    let v = serde_json::to_value(&p).unwrap();
    let tampos = &v["moveis"][Uuid::from_u128(BALCAO).to_string()]["receita"]["trechos"][0]["acabamentos"]
        ["tamponamento"];
    assert_eq!(tampos[0]["avanco_frontal"], 30.0);
    assert_eq!(tampos[1], serde_json::Value::Null);
    let de_volta: Projeto = serde_json::from_value(v).unwrap();
    assert_eq!(de_volta, p);
}

#[test]
fn tamponamento_em_trecho_reto_e_valido() {
    aceita(|tx| {
        marcar(tx, 0, LadoDoTamponamento::Esquerdo)?;
        marcar(tx, 0, LadoDoTamponamento::Direito)?;
        Ok(())
    });
}

#[test]
fn material_que_nao_e_chapa_e_recusado() {
    let erro = recusa(|tx| {
        alterar_trecho(tx, 0, |t| {
            t.acabamentos.tamponamento[LadoDoTamponamento::Esquerdo.indice()] =
                Some(Tamponamento {
                    material: Some(id(FITA)),
                    avanco_frontal: None,
                });
        })
    });
    assert!(matches!(erro, Erro::TipoDeMaterialErrado { .. }), "{erro}");
}

#[test]
fn avanco_fora_da_faixa_e_recusado_e_o_limite_vale() {
    let fora = recusa(|tx| {
        alterar_trecho(tx, 0, |t| {
            t.acabamentos.tamponamento[LadoDoTamponamento::Esquerdo.indice()] =
                Some(Tamponamento {
                    material: None,
                    avanco_frontal: Some(mm(100.5)),
                });
        })
    });
    assert!(matches!(fora, Erro::ForaDaFaixa { .. }), "{fora}");
    let negativo = recusa(|tx| {
        alterar_trecho(tx, 0, |t| {
            t.acabamentos.tamponamento[LadoDoTamponamento::Esquerdo.indice()] =
                Some(Tamponamento {
                    material: None,
                    avanco_frontal: Some(mm(-1.0)),
                });
        })
    });
    assert!(matches!(negativo, Erro::ForaDaFaixa { .. }), "{negativo}");
    aceita(|tx| {
        alterar_trecho(tx, 0, |t| {
            t.acabamentos.tamponamento[LadoDoTamponamento::Esquerdo.indice()] =
                Some(Tamponamento {
                    material: None,
                    avanco_frontal: Some(mm(100.0)),
                });
        })
    });
}

#[test]
fn inferior_so_em_movel_suspenso() {
    // Com pés (base do exemplo): recusado, com a frase.
    let erro = recusa(|tx| marcar(tx, 0, LadoDoTamponamento::Inferior));
    assert!(
        matches!(
            erro,
            Erro::TamponamentoInferiorSemSuspenso { trecho: 0, .. }
        ),
        "{erro}"
    );
    assert!(
        erro.to_string()
            .contains("o tamponamento inferior do trecho A só vai em móvel suspenso (aéreo)"),
        "{erro}"
    );
    // Suspenso: aceito.
    aceita(|tx| {
        alterar_trecho(tx, 0, |t| t.caixa.base = Base::Suspenso)?;
        marcar(tx, 0, LadoDoTamponamento::Inferior)
    });
}

#[test]
fn mudar_base_para_pes_com_inferior_marcado_e_recusado() {
    let mut p = aceita(|tx| {
        alterar_trecho(tx, 0, |t| t.caixa.base = Base::Suspenso)?;
        marcar(tx, 0, LadoDoTamponamento::Inferior)
    });
    let antes = format!("{:?}", p);
    let erro = p
        .transacao("voltar para pés", |tx| {
            alterar_trecho(tx, 0, |t| {
                t.caixa.base = Base::Pes {
                    altura: mm(100.0),
                    recuo_rodape: mm(50.0),
                }
            })
        })
        .expect_err("a base de pés com inferior marcado é recusada");
    assert!(
        matches!(erro, Erro::TamponamentoInferiorSemSuspenso { .. }),
        "{erro}"
    );
    assert_eq!(format!("{:?}", p), antes);
}

#[test]
fn lados_de_canto_no_l_com_o_que_passa_pela_virada() {
    // Canto com virada Direita e o trecho A passando: A encosta pelo direito; B, que para, pelo
    // esquerdo (a lateral dada por `lateral_da_ponta`).
    let mut p = exemplo();
    p.transacao("l", |tx| em_l(tx, Lado::Direita, Passa::Primeiro))
        .unwrap();
    let r = p
        .obter(id::<Movel>(BALCAO))
        .unwrap()
        .receita
        .clone()
        .unwrap();
    assert_eq!(lados_de_canto(&r, 0), [false, true]);
    assert_eq!(lados_de_canto(&r, 1), [true, false]);

    // Virada Esquerda: o que passa encosta pelo esquerdo; o que para, pelo direito.
    let mut p = exemplo();
    p.transacao("l", |tx| em_l(tx, Lado::Esquerda, Passa::Primeiro))
        .unwrap();
    let r = p
        .obter(id::<Movel>(BALCAO))
        .unwrap()
        .receita
        .clone()
        .unwrap();
    assert_eq!(lados_de_canto(&r, 0), [true, false]);
    assert_eq!(lados_de_canto(&r, 1), [false, true]);
}

#[test]
fn lados_de_canto_no_u_o_do_meio_tem_os_dois() {
    let mut p = exemplo();
    p.transacao("u", em_u).unwrap();
    let r = p
        .obter(id::<Movel>(BALCAO))
        .unwrap()
        .receita
        .clone()
        .unwrap();
    assert_eq!(lados_de_canto(&r, 0), [false, true]);
    assert_eq!(lados_de_canto(&r, 1), [true, true]);
    assert_eq!(lados_de_canto(&r, 2), [true, false]);
}

#[test]
fn lado_de_canto_que_encosta_e_recusado_no_l() {
    // Virada Esquerda, passa A: o esquerdo de A encosta no canto, e não pode ter tamponamento.
    let erro = recusa(|tx| {
        em_l(tx, Lado::Esquerda, Passa::Primeiro)?;
        marcar(tx, 0, LadoDoTamponamento::Esquerdo)
    });
    match erro {
        Erro::TamponamentoNoCanto { trecho, lado, .. } => {
            assert_eq!(trecho, 0);
            assert_eq!(lado, LadoDoTamponamento::Esquerdo);
        }
        outro => panic!("erro inesperado: {outro}"),
    }
    // E o direito de A, que não encosta, pode.
    aceita(|tx| {
        em_l(tx, Lado::Esquerda, Passa::Primeiro)?;
        marcar(tx, 0, LadoDoTamponamento::Direito)
    });
}

#[test]
fn lado_de_canto_do_trecho_que_para_e_recusado() {
    // Virada Esquerda: B para, e a ponta de canto de B é a lateral direita dele.
    let erro = recusa(|tx| {
        em_l(tx, Lado::Esquerda, Passa::Primeiro)?;
        marcar(tx, 1, LadoDoTamponamento::Direito)
    });
    assert!(
        matches!(
            erro,
            Erro::TamponamentoNoCanto {
                trecho: 1,
                lado: LadoDoTamponamento::Direito,
                ..
            }
        ),
        "{erro}"
    );
    assert!(
        erro.to_string()
            .contains("o lado direito do trecho B encosta no canto e não leva tamponamento"),
        "{erro}"
    );
}

#[test]
fn u_recusa_o_meio_nos_dois_lados_e_aceita_o_superior() {
    let erro = recusa(|tx| {
        em_u(tx)?;
        marcar(tx, 1, LadoDoTamponamento::Esquerdo)
    });
    assert!(
        matches!(erro, Erro::TamponamentoNoCanto { trecho: 1, .. }),
        "{erro}"
    );
    let erro = recusa(|tx| {
        em_u(tx)?;
        marcar(tx, 1, LadoDoTamponamento::Direito)
    });
    assert!(
        matches!(erro, Erro::TamponamentoNoCanto { trecho: 1, .. }),
        "{erro}"
    );
    // Superior do trecho do meio: não encosta em canto (o canto é de lateral).
    aceita(|tx| {
        em_u(tx)?;
        marcar(tx, 1, LadoDoTamponamento::Superior)
    });
}

#[test]
fn superior_de_quem_passa_e_recusado_se_o_que_para_e_mais_alto() {
    // A passa e B para nele pelo canto esquerdo. B tem 100 mm a mais de altura: a chapa superior
    // de A (no topo da caixa dele) bateria na parte de B que sobe além dela. Recusado, com a
    // frase.
    let erro = recusa(|tx| {
        em_l(tx, Lado::Esquerda, Passa::Primeiro)?;
        alterar_trecho(tx, 1, |t| t.caixa.altura += mm(100.0))?;
        marcar(tx, 0, LadoDoTamponamento::Superior)
    });
    assert!(
        matches!(
            erro,
            Erro::TamponamentoAlturaNoCanto {
                trecho: 0,
                vizinho: 1,
                lado: LadoDoTamponamento::Superior,
                ..
            }
        ),
        "{erro}"
    );
    assert!(
        erro.to_string().contains(
            "o trecho B é mais alto que o A no canto: o tamponamento superior do A bateria nele"
        ),
        "{erro}"
    );
}

#[test]
fn superior_de_quem_passa_sai_com_alturas_iguais_ou_com_o_que_para_mais_baixo() {
    aceita(|tx| {
        em_l(tx, Lado::Esquerda, Passa::Primeiro)?;
        marcar(tx, 0, LadoDoTamponamento::Superior)
    });
    aceita(|tx| {
        em_l(tx, Lado::Esquerda, Passa::Primeiro)?;
        alterar_trecho(tx, 1, |t| t.caixa.altura -= mm(100.0))?;
        marcar(tx, 0, LadoDoTamponamento::Superior)
    });
}

#[test]
fn mudar_a_altura_que_cria_o_conflito_no_canto_e_recusado() {
    // Com as alturas iguais, o superior de A sai. Subir B 100 mm depois é recusado, e o projeto
    // não muda.
    let mut p = aceita(|tx| {
        em_l(tx, Lado::Esquerda, Passa::Primeiro)?;
        marcar(tx, 0, LadoDoTamponamento::Superior)
    });
    let antes = format!("{:?}", p);
    let erro = p
        .transacao("subir B", |tx| {
            alterar_trecho(tx, 1, |t| t.caixa.altura += mm(100.0))
        })
        .expect_err("subir o vizinho do canto é recusado");
    assert!(
        matches!(erro, Erro::TamponamentoAlturaNoCanto { trecho: 0, .. }),
        "{erro}"
    );
    assert_eq!(format!("{:?}", p), antes);
}
