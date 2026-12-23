//! Objetos de construção: nível, cômodo, piso e forro. Polígonos, área e perímetro
//! calculados, pé-direito efetivo, referências e desfazer.

mod comum;

use comum::completo::{COMODO_ADEGA, FORRO_REGIAO, exemplo_completo};
use comum::*;
use modelo::*;

fn pts(v: &[(f64, f64)]) -> Vec<PontoPlanta> {
    v.iter().map(|&(x, y)| PontoPlanta::novo(x, y)).collect()
}

fn retangulo() -> Vec<PontoPlanta> {
    pts(&[(0.0, 0.0), (4000.0, 0.0), (4000.0, 3000.0), (0.0, 3000.0)])
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// Roda a alteração no exemplo, confere que foi recusada e que nada mudou.
fn recusa(f: impl FnOnce(&mut Tx<'_>) -> Result<(), Erro>) -> Erro {
    let mut p = exemplo();
    let antes = json(&p);
    let erro = p.transacao("teste", f).expect_err("deveria ser recusada");
    assert_eq!(json(&p), antes, "o projeto mudou depois da recusa");
    erro
}

fn aceita(f: impl FnOnce(&mut Tx<'_>) -> Result<(), Erro>) -> Projeto {
    let mut p = exemplo();
    p.transacao("teste", f).expect("deveria ser aceita");
    p.validar().unwrap();
    p
}

/// Tenta trocar o contorno do cômodo do exemplo.
fn com_contorno(pontos: Vec<PontoPlanta>) -> Result<(), Erro> {
    let mut p = exemplo();
    p.transacao("contorno", |tx| {
        tx.alterar(id::<Comodo>(COMODO), |c| c.contorno = pontos)
            .map(drop)
    })
    .map(drop)
}

// ---- Funções de polígono ------------------------------------------------------------------

#[test]
fn area_e_perimetro_do_retangulo() {
    let r = retangulo();
    assert!(perto(area_poligono(&r), 12_000_000.0));
    assert!(perto(perimetro_poligono(&r), 14_000.0));
    assert!(poligono_simples(&r).is_ok());
}

#[test]
fn area_e_perimetro_do_l() {
    // L: retângulo 4000 × 3000 menos um canto de 2000 × 1000.
    let l = pts(&[
        (0.0, 0.0),
        (4000.0, 0.0),
        (4000.0, 1000.0),
        (2000.0, 1000.0),
        (2000.0, 3000.0),
        (0.0, 3000.0),
    ]);
    assert!(perto(area_poligono(&l), 8_000_000.0));
    assert!(perto(perimetro_poligono(&l), 14_000.0));
    assert!(poligono_simples(&l).is_ok());
}

#[test]
fn sentido_horario_e_anti_horario_dao_a_mesma_area() {
    let anti = retangulo();
    let mut horario = anti.clone();
    horario.reverse();
    assert!(area_poligono(&anti) > 0.0);
    assert_eq!(area_poligono(&anti), area_poligono(&horario));
    assert_eq!(perimetro_poligono(&anti), perimetro_poligono(&horario));
    assert!(poligono_simples(&horario).is_ok());
    // Começar de outro vértice não muda nada.
    let mut girado = anti.clone();
    girado.rotate_left(2);
    assert_eq!(area_poligono(&girado), area_poligono(&anti));
    assert!(poligono_simples(&girado).is_ok());
}

#[test]
fn area_de_menos_de_tres_pontos_e_zero() {
    assert_eq!(area_poligono(&[]), 0.0);
    assert_eq!(area_poligono(&pts(&[(0.0, 0.0), (10.0, 0.0)])), 0.0);
    assert_eq!(perimetro_poligono(&[]), 0.0);
}

#[test]
fn defeitos_de_poligono() {
    assert_eq!(
        poligono_simples(&pts(&[(0.0, 0.0), (10.0, 0.0)])),
        Err(DefeitoPoligono::PoucosPontos { quantidade: 2 })
    );
    assert_eq!(
        poligono_simples(&[]),
        Err(DefeitoPoligono::PoucosPontos { quantidade: 0 })
    );
    // NaN e infinito.
    for ruim in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut r = retangulo();
        r[2].y = ruim;
        assert_eq!(
            poligono_simples(&r),
            Err(DefeitoPoligono::PontoNaoFinito { ponto: 2 })
        );
    }
    // Pontos consecutivos iguais.
    let mut r = retangulo();
    r.insert(2, r[1]);
    assert_eq!(
        poligono_simples(&r),
        Err(DefeitoPoligono::ArestaZero { aresta: 1 })
    );
    // Último igual ao primeiro (fechamento repetido): aresta zero na volta.
    let mut r = retangulo();
    r.push(r[0]);
    assert_eq!(
        poligono_simples(&r),
        Err(DefeitoPoligono::ArestaZero { aresta: 4 })
    );
    // Gravata: arestas 0 e 2 se cruzam.
    let gravata = pts(&[(0.0, 0.0), (4000.0, 3000.0), (4000.0, 0.0), (0.0, 3000.0)]);
    assert_eq!(
        poligono_simples(&gravata),
        Err(DefeitoPoligono::ArestasSeTocam { a: 0, b: 2 })
    );
    // Aresta vizinha dobrando de volta sobre a anterior (colinear sobreposta).
    let dobra = pts(&[(0.0, 0.0), (4000.0, 0.0), (2000.0, 0.0), (2000.0, 3000.0)]);
    assert!(matches!(
        poligono_simples(&dobra),
        Err(DefeitoPoligono::ArestasSeTocam { .. })
    ));
    // Colinear sobreposta entre arestas que não são vizinhas.
    let sobreposta = pts(&[
        (0.0, 0.0),
        (4000.0, 0.0),
        (4000.0, 1000.0),
        (1000.0, 1000.0),
        (1000.0, 0.0),
        (-500.0, 0.0),
        (-500.0, 3000.0),
        (0.0, 3000.0),
    ]);
    assert!(matches!(
        poligono_simples(&sobreposta),
        Err(DefeitoPoligono::ArestasSeTocam { .. })
    ));
    // Vértice que encosta no meio de outra aresta (forma de laço com toque).
    let toca = pts(&[
        (0.0, 0.0),
        (4000.0, 0.0),
        (4000.0, 3000.0),
        (2000.0, 0.0),
        (0.0, 3000.0),
    ]);
    assert!(matches!(
        poligono_simples(&toca),
        Err(DefeitoPoligono::ArestasSeTocam { .. })
    ));
    // Tudo alinhado: três pontos em linha reta (a última aresta cobre as outras).
    let reta = pts(&[(0.0, 0.0), (1000.0, 0.0), (2000.0, 0.0)]);
    assert!(poligono_simples(&reta).is_err());
}

#[test]
fn tolerancia_do_poligono_e_documentada_e_pequena() {
    // Pontos a menos de 1 µm contam como o mesmo ponto; a mais disso, não.
    assert_eq!(TOLERANCIA_POLIGONO, 1e-3);
    let mut r = retangulo();
    r.insert(1, PontoPlanta::novo(0.0005, 0.0));
    assert!(matches!(
        poligono_simples(&r),
        Err(DefeitoPoligono::ArestaZero { .. })
    ));
    let mut r = retangulo();
    r.insert(1, PontoPlanta::novo(0.01, 0.0));
    assert!(
        poligono_simples(&r).is_ok(),
        "colinear no meio da aresta é aceito"
    );
}

// ---- Cômodo -------------------------------------------------------------------------------

#[test]
fn area_e_perimetro_do_comodo_sao_calculados() {
    let c = comodo();
    // L: 3200,5 × 2000 + 1000 × 1500.
    let esperada = 3200.5 * 2000.0 + 1000.0 * 1500.0;
    assert!(perto(c.area(), esperada));
    assert!(perto(c.area_m2(), esperada / 1_000_000.0));
    let perimetro = 3200.5 + 2000.0 + 2200.5 + 1500.0 + 1000.0 + 3500.0;
    assert!(perto(c.perimetro(), perimetro));
}

#[test]
fn comodo_valido_nos_dois_sentidos() {
    let mut horario = retangulo();
    horario.reverse();
    for contorno in [retangulo(), horario] {
        com_contorno(contorno).unwrap();
    }
}

#[test]
fn comodo_com_contorno_invalido_e_recusado() {
    let e = com_contorno(pts(&[(0.0, 0.0), (10.0, 0.0)])).unwrap_err();
    assert!(
        matches!(&e, Erro::ContornoComPoucosPontos { campo, quantidade: 2, .. } if campo == "contorno"),
        "{e}"
    );
    assert!(e.to_string().contains("pelo menos 3 pontos"), "{e}");

    let mut nan = retangulo();
    nan[1].x = f64::NAN;
    let e = com_contorno(nan).unwrap_err();
    assert!(
        matches!(&e, Erro::NumeroInvalido { campo, .. } if campo == "contorno[1]"),
        "{e}"
    );

    let mut zero = retangulo();
    zero[3] = zero[2];
    let e = com_contorno(zero).unwrap_err();
    assert!(
        matches!(&e, Erro::ContornoComArestaZero { aresta: 2, .. }),
        "{e}"
    );
    assert!(e.to_string().contains("comprimento zero"), "{e}");

    let gravata = pts(&[(0.0, 0.0), (4000.0, 3000.0), (4000.0, 0.0), (0.0, 3000.0)]);
    let e = com_contorno(gravata).unwrap_err();
    assert!(
        matches!(&e, Erro::ContornoComArestasQueSeTocam { a: 0, b: 2, .. }),
        "{e}"
    );
    assert!(e.to_string().contains("polígono simples"), "{e}");

    let colinear = pts(&[(0.0, 0.0), (4000.0, 0.0), (2000.0, 0.0), (2000.0, 3000.0)]);
    let e = com_contorno(colinear).unwrap_err();
    assert!(
        matches!(&e, Erro::ContornoComArestasQueSeTocam { .. }),
        "{e}"
    );
}

#[test]
fn pe_direito_do_comodo_precisa_ser_positivo_e_finito() {
    for ruim in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let e = recusa(|tx| {
            tx.alterar(id::<Comodo>(COMODO), |c| c.pe_direito = Some(ruim))
                .map(drop)
        });
        assert!(
            matches!(
                &e,
                Erro::NumeroNaoPositivo { campo, .. } | Erro::NumeroInvalido { campo, .. }
                    if campo == "pe_direito"
            ),
            "{ruim}: {e}"
        );
    }
}

#[test]
fn pe_direito_efetivo_vem_do_nivel_ou_do_proprio_comodo() {
    let mut p = exemplo();
    assert_eq!(p.pe_direito_efetivo(id(COMODO)), Some(2700.0));
    assert_eq!(p.vista().pe_direito_efetivo(id(COMODO)), Some(2700.0));
    assert_eq!(p.pe_direito_efetivo(id(FALTA)), None);
    p.transacao("pé-direito próprio", |tx| {
        tx.alterar(id::<Comodo>(COMODO), |c| c.pe_direito = Some(2650.0))
            .map(drop)
    })
    .unwrap();
    assert_eq!(p.pe_direito_efetivo(id(COMODO)), Some(2650.0));
    // O nível muda e o cômodo sem pé-direito próprio acompanha.
    let mut p = exemplo();
    p.transacao("nível mais alto", |tx| {
        tx.alterar(id::<Nivel>(NIVEL), |n| n.pe_direito = 3000.0)
            .map(drop)
    })
    .unwrap();
    assert_eq!(p.pe_direito_efetivo(id(COMODO)), Some(3000.0));
}

const FALTA: u128 = 9999;

// ---- Nível --------------------------------------------------------------------------------

#[test]
fn nivel_aceita_elevacao_negativa_mas_nao_pe_direito_ruim() {
    aceita(|tx| {
        tx.alterar(id::<Nivel>(NIVEL), |n| n.elevacao = -2800.0)
            .map(drop)
    });
    for ruim in [0.0, -10.0, f64::NAN, f64::INFINITY] {
        let e = recusa(|tx| {
            tx.alterar(id::<Nivel>(NIVEL), |n| n.pe_direito = ruim)
                .map(drop)
        });
        assert!(
            matches!(
                &e,
                Erro::NumeroNaoPositivo { campo, .. } | Erro::NumeroInvalido { campo, .. }
                    if campo == "pe_direito"
            ),
            "{ruim}: {e}"
        );
    }
    for ruim in [f64::NAN, f64::INFINITY] {
        let e = recusa(|tx| {
            tx.alterar(id::<Nivel>(NIVEL), |n| n.elevacao = ruim)
                .map(drop)
        });
        assert!(
            matches!(&e, Erro::NumeroInvalido { campo, .. } if campo == "elevacao"),
            "{e}"
        );
    }
}

// ---- Piso e forro -------------------------------------------------------------------------

#[test]
fn area_efetiva_do_piso_e_do_forro() {
    let mut p = exemplo();
    let do_comodo = comodo().area();
    assert!(perto(p.area_efetiva_piso(id(PISO)).unwrap(), do_comodo));
    assert!(perto(p.area_efetiva_forro(id(FORRO)).unwrap(), do_comodo));
    p.transacao("regiões", |tx| {
        tx.alterar(id::<Piso>(PISO), |x| {
            x.contorno = Some(pts(&[
                (0.0, 0.0),
                (2000.0, 0.0),
                (2000.0, 1500.0),
                (0.0, 1500.0),
            ]))
        })?;
        tx.alterar(id::<Forro>(FORRO), |x| {
            x.contorno = Some(pts(&[(0.0, 0.0), (1000.0, 0.0), (0.0, 1000.0)]))
        })?;
        Ok(())
    })
    .unwrap();
    assert!(perto(p.area_efetiva_piso(id(PISO)).unwrap(), 3_000_000.0));
    assert!(perto(p.area_efetiva_forro(id(FORRO)).unwrap(), 500_000.0));
    assert_eq!(p.area_efetiva_piso(id(FALTA)), None);
    assert_eq!(p.vista().area_efetiva_forro(id(FALTA)), None);
}

#[test]
fn piso_e_forro_com_contorno_proprio_invalido_sao_recusados() {
    let gravata = pts(&[(0.0, 0.0), (4000.0, 3000.0), (4000.0, 0.0), (0.0, 3000.0)]);
    let e = recusa(|tx| {
        let g = gravata.clone();
        tx.alterar(id::<Piso>(PISO), |p| p.contorno = Some(g))
            .map(drop)
    });
    assert!(matches!(&e, Erro::ContornoComArestasQueSeTocam { campo, .. } if campo == "contorno"));
    let e = recusa(|tx| {
        tx.alterar(id::<Forro>(FORRO), |f| f.contorno = Some(vec![]))
            .map(drop)
    });
    assert!(
        matches!(&e, Erro::ContornoComPoucosPontos { quantidade: 0, .. }),
        "{e}"
    );
}

#[test]
fn piso_e_forro_com_contorno_fora_do_comodo_sao_aceitos() {
    // A região pode sair do cômodo: o modelo não recusa (projeto antigo abre e o diário de
    // recuperação reaplica). Quem cria a região confere e avisa (o leitor IFC).
    // O retângulo 4000×3000 ultrapassa o cômodo em L (3200,5×2000 + braço 1000×1500).
    aceita(|tx| {
        tx.alterar(id::<Piso>(PISO), |p| p.contorno = Some(retangulo()))
            .map(drop)
    });

    // Forro inteiramente fora do cômodo também é aceito.
    let fora = pts(&[
        (5000.0, 0.0),
        (6000.0, 0.0),
        (6000.0, 1000.0),
        (5000.0, 1000.0),
    ]);
    aceita(|tx| {
        tx.alterar(id::<Forro>(FORRO), |f| f.contorno = Some(fora))
            .map(drop)
    });

    // Encolher o cômodo deixando a região do piso de fora também é aceito.
    let mut proj = aceita(|tx| {
        tx.alterar(id::<Piso>(PISO), |p| {
            p.contorno = Some(pts(&[
                (0.0, 0.0),
                (2000.0, 0.0),
                (2000.0, 1500.0),
                (0.0, 1500.0),
            ]))
        })
        .map(drop)
    });
    proj.transacao("encolhe cômodo", |tx| {
        tx.alterar(id::<Comodo>(COMODO), |c| {
            c.contorno = pts(&[(0.0, 0.0), (1500.0, 0.0), (1500.0, 1500.0), (0.0, 1500.0)])
        })
        .map(drop)
    })
    .expect("o cômodo menor deve ser aceito");
    proj.validar().unwrap();
}

#[test]
fn projeto_com_piso_fora_do_comodo_abre_e_aceita_edicao_em_outro_objeto() {
    // Sonda do PR 105: um projeto com a região do piso saindo do cômodo (o que o arquivo antigo
    // traz) abre ao ser lido e aceita uma edição em outro objeto, como o diário reaplicado.
    let mut p = exemplo();
    p.transacao("piso fora do cômodo", |tx| {
        tx.alterar(id::<Piso>(PISO), |x| x.contorno = Some(retangulo()))
            .map(drop)
    })
    .expect("a região fora do cômodo deve ser aceita");
    let mut aberto: Projeto =
        serde_json::from_str(&json(&p)).expect("o projeto com piso fora do cômodo deve abrir");
    aberto
        .transacao("edita forro", |tx| {
            tx.alterar(id::<Forro>(FORRO), |f| f.acabamento = "Gesso liso".into())
                .map(drop)
        })
        .expect("edição em outro objeto deve passar");
    aberto.validar().unwrap();
}

#[test]
fn espessura_de_piso_e_forro_nao_pode_ser_negativa() {
    let e = recusa(|tx| {
        tx.alterar(id::<Piso>(PISO), |p| p.espessura = -1.0)
            .map(drop)
    });
    assert!(matches!(&e, Erro::NumeroNegativo { campo, .. } if campo == "espessura"));
    let e = recusa(|tx| {
        tx.alterar(id::<Forro>(FORRO), |f| f.espessura = -1.0)
            .map(drop)
    });
    assert!(matches!(&e, Erro::NumeroNegativo { campo, .. } if campo == "espessura"));
    aceita(|tx| {
        tx.alterar(id::<Piso>(PISO), |p| p.espessura = 0.0)
            .map(drop)
    });
}

#[test]
fn forro_acima_do_pe_direito_e_recusado() {
    // O pé-direito do nível do exemplo é 2700; o forro do exemplo tem espessura 12,5.
    // Altura + espessura == pé-direito: encosta na laje e cabe.
    aceita(|tx| {
        tx.alterar(id::<Forro>(FORRO), |f| f.altura = 2687.5)
            .map(drop)
    });
    // Um pouco mais e o forro atravessa a laje, mesmo com a altura abaixo do pé-direito.
    let e = recusa(|tx| {
        tx.alterar(id::<Forro>(FORRO), |f| f.altura = 2688.0)
            .map(drop)
    });
    assert!(
        matches!(&e, Erro::ForroAcimaDoPeDireito { altura, espessura, pe_direito, .. }
            if *altura == 2688.0 && *espessura == 12.5 && *pe_direito == 2700.0),
        "{e}"
    );
    assert!(e.to_string().contains("não cabe sob a laje"), "{e}");
    // Sem espessura, a altura pode ser o próprio pé-direito.
    aceita(|tx| {
        tx.alterar(id::<Forro>(FORRO), |f| {
            f.altura = 2700.0;
            f.espessura = 0.0;
        })
        .map(drop)
    });
    let e = recusa(|tx| {
        tx.alterar(id::<Forro>(FORRO), |f| {
            f.altura = 2700.0;
            f.espessura = 500.0;
        })
        .map(drop)
    });
    assert!(matches!(&e, Erro::ForroAcimaDoPeDireito { .. }), "{e}");
    // Com pé-direito próprio no cômodo, vale o dele.
    let e = recusa(|tx| {
        tx.alterar(id::<Comodo>(COMODO), |c| c.pe_direito = Some(2500.0))
            .map(drop)
    });
    assert!(matches!(&e, Erro::ForroAcimaDoPeDireito { .. }), "{e}");
    // Baixar o nível por baixo de um forro existente também é recusado.
    let e = recusa(|tx| {
        tx.alterar(id::<Nivel>(NIVEL), |n| n.pe_direito = 2000.0)
            .map(drop)
    });
    assert!(matches!(&e, Erro::ForroAcimaDoPeDireito { .. }), "{e}");
}

#[test]
fn altura_do_forro_precisa_ser_positiva() {
    for ruim in [0.0, -5.0, f64::NAN] {
        let e = recusa(|tx| {
            tx.alterar(id::<Forro>(FORRO), |f| f.altura = ruim)
                .map(drop)
        });
        assert!(
            matches!(
                &e,
                Erro::NumeroNaoPositivo { campo, .. } | Erro::NumeroInvalido { campo, .. }
                    if campo == "altura"
            ),
            "{e}"
        );
    }
}

// ---- Referências --------------------------------------------------------------------------

#[test]
fn referencias_quebradas_sao_recusadas() {
    let e = recusa(|tx| {
        tx.alterar(id::<Comodo>(COMODO), |c| c.nivel = id(FALTA))
            .map(drop)
    });
    assert!(matches!(&e, Erro::ReferenciaInexistente { campo, .. } if campo == "nivel"));
    let e = recusa(|tx| {
        tx.alterar(id::<Comodo>(COMODO), |c| c.ambiente = Some(id(FALTA)))
            .map(drop)
    });
    assert!(matches!(&e, Erro::ReferenciaInexistente { campo, .. } if campo == "ambiente"));
    let e = recusa(|tx| {
        tx.alterar(id::<Ambiente>(COZINHA), |a| a.nivel = Some(id(FALTA)))
            .map(drop)
    });
    assert!(matches!(&e, Erro::ReferenciaInexistente { campo, .. } if campo == "nivel"));
    let e = recusa(|tx| {
        tx.alterar(id::<Piso>(PISO), |p| p.comodo = id(FALTA))
            .map(drop)
    });
    assert!(matches!(&e, Erro::ReferenciaInexistente { campo, .. } if campo == "comodo"));
    let e = recusa(|tx| {
        tx.alterar(id::<Piso>(PISO), |p| p.material = Some(id(FALTA)))
            .map(drop)
    });
    assert!(matches!(&e, Erro::ReferenciaInexistente { campo, .. } if campo == "material"));
    let e = recusa(|tx| {
        tx.alterar(id::<Forro>(FORRO), |f| f.comodo = id(FALTA))
            .map(drop)
    });
    assert!(matches!(&e, Erro::ReferenciaInexistente { campo, .. } if campo == "comodo"));
    let e = recusa(|tx| {
        tx.alterar(id::<Forro>(FORRO), |f| f.material = Some(id(FALTA)))
            .map(drop)
    });
    assert!(matches!(&e, Erro::ReferenciaInexistente { campo, .. } if campo == "material"));
    for e in [
        recusa(|tx| {
            tx.alterar(id::<Nivel>(NIVEL), |n| n.etiquetas.push(id(FALTA)))
                .map(drop)
        }),
        recusa(|tx| {
            tx.alterar(id::<Comodo>(COMODO), |c| c.etiquetas.push(id(FALTA)))
                .map(drop)
        }),
        recusa(|tx| {
            tx.alterar(id::<Piso>(PISO), |p| p.etiquetas.push(id(FALTA)))
                .map(drop)
        }),
        recusa(|tx| {
            tx.alterar(id::<Forro>(FORRO), |f| f.etiquetas.push(id(FALTA)))
                .map(drop)
        }),
    ] {
        assert!(
            matches!(&e, Erro::ReferenciaInexistente { campo, .. } if campo.starts_with("etiquetas[")),
            "{e}"
        );
    }
    // A mensagem é em português e cita a tabela.
    let e = recusa(|tx| {
        tx.alterar(id::<Comodo>(COMODO), |c| c.nivel = id(FALTA))
            .map(drop)
    });
    assert!(e.to_string().starts_with("cômodo "), "{e}");
    assert!(e.to_string().contains("nível "), "{e}");
}

#[test]
fn remover_objeto_referenciado_falha_a_transacao() {
    let e = recusa(|tx| tx.remover(id::<Nivel>(NIVEL)).map(drop));
    assert!(matches!(&e, Erro::ObjetoReferenciado { .. }), "{e}");
    assert!(
        e.to_string().starts_with("não é possível remover nível"),
        "{e}"
    );
    let e = recusa(|tx| tx.remover(id::<Comodo>(COMODO)).map(drop));
    assert!(
        matches!(&e, Erro::ObjetoReferenciado { campo, .. } if campo == "comodo"),
        "{e}"
    );
    // Remover o nível só passa junto com quem o usa.
    aceita(|tx| {
        tx.remover(id::<Piso>(PISO))?;
        tx.remover(id::<Forro>(FORRO))?;
        tx.remover(id::<Comodo>(COMODO))?;
        tx.alterar(id::<Ambiente>(COZINHA), |a| a.nivel = None)?;
        tx.remover(id::<Nivel>(NIVEL)).map(drop)
    });
}

#[test]
fn material_usado_por_piso_nao_pode_ser_removido() {
    let mut p = exemplo();
    p.transacao("piso com cola", |tx| {
        tx.alterar(id::<Piso>(PISO), |x| x.material = Some(id(COLA)))
            .map(drop)
    })
    .unwrap();
    let e = p
        .transacao("remover", |tx| tx.remover(id::<Material>(COLA)).map(drop))
        .unwrap_err();
    assert!(
        matches!(&e, Erro::ObjetoReferenciado { campo, .. } if campo == "material"),
        "{e}"
    );
}

#[test]
fn remover_ambiente_em_cascata_solta_o_comodo() {
    let p = aceita(|tx| tx.remover_ambiente_em_cascata(id(COZINHA)));
    assert!(!p.ambientes().contem(id(COZINHA)));
    assert_eq!(p.obter(id::<Comodo>(COMODO)).unwrap().ambiente, None);
}

/// Pilar, viga e laje citam o ambiente (`ambiente: Some`). Remover o ambiente solta a citação,
/// como faz com o cômodo, em vez de recusar a remoção.
#[test]
fn remover_ambiente_em_cascata_solta_pilar_viga_e_laje() {
    let mut p = exemplo();
    let ((pilar_id, viga_id, laje_id), _) = p
        .transacao("estruturais no ambiente", |tx| {
            let pilar_id = tx.inserir(Pilar {
                nome: "P1".to_owned(),
                nivel: id(NIVEL),
                ambiente: Some(id(COZINHA)),
                material: None,
                perfil: PerfilPilar::Retangular {
                    centro: PontoPlanta::novo(1000.0, 1000.0),
                    largura: 200.0,
                    profundidade: 400.0,
                    angulo_graus: 90.0,
                },
                altura: 2800.0,
                elevacao_base: 0.0,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
            let viga_id = tx.inserir(Viga {
                nome: "V1".to_owned(),
                nivel: id(NIVEL),
                ambiente: Some(id(COZINHA)),
                material: None,
                inicio: PontoPlanta::novo(0.0, 1000.0),
                fim: PontoPlanta::novo(4000.0, 1000.0),
                largura: 200.0,
                altura: 400.0,
                elevacao_base: 2400.0,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
            let laje_id = tx.inserir(Laje {
                nome: "L1".to_owned(),
                nivel: id(NIVEL),
                ambiente: Some(id(COZINHA)),
                material: None,
                contorno: pts(&[(0.0, 0.0), (5000.0, 0.0), (5000.0, 4000.0), (0.0, 4000.0)]),
                aberturas: Vec::new(),
                elevacao_topo: 2800.0,
                espessura: 120.0,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
            Ok((pilar_id, viga_id, laje_id))
        })
        .expect("cria pilar, viga e laje no ambiente");

    p.transacao("remover ambiente", |tx| {
        tx.remover_ambiente_em_cascata(id(COZINHA))
    })
    .expect("remover o ambiente solta pilar, viga e laje, sem recusar");
    p.validar().unwrap();
    assert!(!p.ambientes().contem(id(COZINHA)));
    assert_eq!(p.obter(pilar_id).unwrap().ambiente, None);
    assert_eq!(p.obter(viga_id).unwrap().ambiente, None);
    assert_eq!(p.obter(laje_id).unwrap().ambiente, None);
}

// ---- Desfazer e refazer -------------------------------------------------------------------

#[test]
fn desfazer_e_refazer_insercao_de_comodo() {
    let mut p = exemplo();
    let inicial = json(&p);
    let mut h = Historico::novo(100);
    let (novo, r) = p
        .transacao("novo cômodo", |tx| {
            Ok(tx.inserir(Comodo {
                nome: "Quarto".into(),
                nivel: id(NIVEL),
                ambiente: None,
                contorno: retangulo(),
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            }))
        })
        .unwrap();
    h.registrar(r);
    assert!(p.comodos().contem(novo));
    let depois = json(&p);
    h.desfazer(&mut p).unwrap().expect("havia o que desfazer");
    assert_eq!(json(&p), inicial);
    assert!(!p.comodos().contem(novo));
    h.refazer(&mut p).unwrap().expect("havia o que refazer");
    assert_eq!(json(&p), depois);
    assert!(p.comodos().contem(novo));
}

#[test]
fn desfazer_e_refazer_troca_de_nivel_e_fase() {
    let mut p = exemplo_completo();
    let inicial = json(&p);
    let mut h = Historico::novo(100);
    let (_, r) = p
        .transacao("demolir parede e rebaixar forro", |tx| {
            tx.alterar(id::<Parede>(PAREDE), |x| x.fase = Fase::Demolir)?;
            tx.alterar(id::<Forro>(FORRO_REGIAO), |f| f.altura = 2000.0)?;
            tx.alterar(id::<Comodo>(COMODO_ADEGA), |c| c.nivel = id(NIVEL))
                .map(drop)
        })
        .unwrap();
    h.registrar(r);
    let depois = json(&p);
    assert_ne!(depois, inicial);
    h.desfazer(&mut p).unwrap();
    assert_eq!(json(&p), inicial);
    h.refazer(&mut p).unwrap();
    assert_eq!(json(&p), depois);
}

// ---- Limites, precisão e mensagens do contorno (revisão) ----------------------------------

fn circulo(n: usize, raio: f64) -> Vec<PontoPlanta> {
    (0..n)
        .map(|i| {
            let t = i as f64 / n as f64 * std::f64::consts::TAU;
            PontoPlanta::novo(raio * t.cos(), raio * t.sin())
        })
        .collect()
}

#[test]
fn coordenadas_enormes_sao_recusadas() {
    assert_eq!(COORDENADA_MAXIMA, 1e9);
    // Gravata com coordenadas de 1e160: antes os quadrados estouravam e ela passava.
    let k = 1e160;
    let gravata = pts(&[(0.0, 0.0), (4.0 * k, 3.0 * k), (4.0 * k, k), (0.0, 3.0 * k)]);
    assert!(matches!(
        poligono_simples(&gravata),
        Err(DefeitoPoligono::CoordenadaGrande { ponto: 1 })
    ));
    // Quadrado de lado 1e200: antes aceito com área infinita.
    let q = pts(&[(0.0, 0.0), (1e200, 0.0), (1e200, 1e200), (0.0, 1e200)]);
    assert!(poligono_simples(&q).is_err());
    let e = com_contorno(q).unwrap_err();
    assert!(
        matches!(&e, Erro::CoordenadaForaDoLimite { campo, .. } if campo == "contorno[1]"),
        "{e}"
    );
    assert!(e.to_string().contains("limite de coordenada"), "{e}");
    // Também no piso e no forro, e com valor negativo.
    let e = recusa(|tx| {
        tx.alterar(id::<Piso>(PISO), |p| {
            p.contorno = Some(pts(&[(-2e9, 0.0), (0.0, 0.0), (0.0, 10.0)]))
        })
        .map(drop)
    });
    assert!(matches!(&e, Erro::CoordenadaForaDoLimite { .. }), "{e}");
    // O limite em si é aceito; um pouco além, não.
    let m = COORDENADA_MAXIMA;
    assert!(poligono_simples(&pts(&[(m - 1000.0, m - 1000.0), (m, m - 1000.0), (m, m)])).is_ok());
    assert!(poligono_simples(&pts(&[(m, m), (m + 1.0, m), (m, m - 1000.0)])).is_err());
    // A área nunca sai infinita nem NaN dentro do limite.
    let grande = pts(&[(-m, -m), (m, -m), (m, m), (-m, m)]);
    assert!(poligono_simples(&grande).is_ok());
    assert!(area_poligono(&grande).is_finite());
}

#[test]
fn contorno_com_pontos_demais_e_recusado_antes_do_teste_quadratico() {
    assert_eq!(MAX_PONTOS_CONTORNO, 5000);
    assert!(poligono_simples(&circulo(MAX_PONTOS_CONTORNO, 5000.0)).is_ok());
    let demais = circulo(MAX_PONTOS_CONTORNO + 1, 5000.0);
    assert_eq!(
        poligono_simples(&demais),
        Err(DefeitoPoligono::PontosDemais { quantidade: 5001 })
    );
    let e = com_contorno(demais).unwrap_err();
    assert!(
        matches!(
            &e,
            Erro::ContornoComPontosDemais {
                quantidade: 5001,
                ..
            }
        ),
        "{e}"
    );
    assert!(e.to_string().contains("pontos demais (5001)"), "{e}");
    assert!(e.to_string().contains("máximo é 5000"), "{e}");
}

#[test]
fn tempo_do_contorno_de_5000_pontos() {
    let v = circulo(MAX_PONTOS_CONTORNO, 5000.0);
    let t0 = std::time::Instant::now();
    let r = poligono_simples(&v);
    println!(
        "poligono_simples com 5000 pontos: {r:?} em {:?}",
        t0.elapsed()
    );
    assert!(r.is_ok());
}

#[test]
fn mensagens_do_contorno_nao_repetem_palavras_e_contam_a_partir_de_1() {
    // Último ponto repete o primeiro.
    let mut fechado = retangulo();
    fechado.push(fechado[0]);
    let e = com_contorno(fechado).unwrap_err().to_string();
    assert!(
        e.contains("o último ponto (ponto 5) repete o primeiro; o contorno já é fechado sozinho"),
        "{e}"
    );
    assert!(!e.contains("contorno contorno"), "{e}");

    // Pontos consecutivos iguais no meio: pontos 2 e 3 (índices 1 e 2).
    let mut r = retangulo();
    r.insert(2, r[1]);
    let e = com_contorno(r).unwrap_err().to_string();
    assert!(
        e.contains("a aresta que sai do ponto 2 tem comprimento zero"),
        "{e}"
    );
    assert!(e.contains("o campo contorno"), "{e}");
    assert!(!e.contains("contorno contorno"), "{e}");

    // Gravata: arestas que saem dos pontos 1 e 3.
    let gravata = pts(&[(0.0, 0.0), (4000.0, 3000.0), (4000.0, 0.0), (0.0, 3000.0)]);
    let e = com_contorno(gravata).unwrap_err().to_string();
    assert!(
        e.contains("o campo contorno não é um polígono simples"),
        "{e}"
    );
    assert!(
        e.contains("as arestas que saem dos pontos 1 e 3 se cruzam"),
        "{e}"
    );
    assert!(!e.contains("contorno contorno"), "{e}");

    let e = com_contorno(pts(&[(0.0, 0.0), (10.0, 0.0)]))
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("o campo contorno precisa de pelo menos 3 pontos (tem 2)"),
        "{e}"
    );
    let e = com_contorno(pts(&[(0.0, 0.0), (10.0, 0.0), (20.0, 0.0)]))
        .unwrap_err()
        .to_string();
    assert!(!e.contains("contorno contorno"), "{e}");
}

#[test]
fn area_longe_da_origem_mantem_a_precisao() {
    // Cômodo de 4 m × 3 m = 12 m² com o canto em (3,5e8; 7,5e8) mm (como UTM em mm).
    let (x0, y0) = (3.5e8, 7.5e8);
    let contorno = pts(&[
        (x0, y0),
        (x0 + 4000.0, y0),
        (x0 + 4000.0, y0 + 3000.0),
        (x0, y0 + 3000.0),
    ]);
    assert!(poligono_simples(&contorno).is_ok());
    let area = area_poligono(&contorno);
    assert!(
        ((area - 12_000_000.0) / 12_000_000.0).abs() < 1e-6,
        "área {area}"
    );
    // O mesmo pelo cômodo do projeto.
    let mut p = exemplo();
    p.transacao("longe", |tx| {
        tx.alterar(id::<Comodo>(COMODO), |c| c.contorno = contorno)
            .map(drop)
    })
    .unwrap();
    let area_m2 = p.obter(id::<Comodo>(COMODO)).unwrap().area_m2();
    assert!(((area_m2 - 12.0) / 12.0).abs() < 1e-6, "{area_m2}");
    // E o cruzamento ainda é visto longe da origem: gravata de 4 m × 3 m.
    let gravata = pts(&[
        (x0, y0),
        (x0 + 4000.0, y0 + 3000.0),
        (x0 + 4000.0, y0),
        (x0, y0 + 3000.0),
    ]);
    assert!(matches!(
        poligono_simples(&gravata),
        Err(DefeitoPoligono::ArestasSeTocam { a: 0, b: 2 })
    ));
}

#[test]
fn parede_com_nivel_direto_valida_herda_e_nao_grava_quando_none() {
    let p = exemplo();
    // Quando `nivel` é None, herda o do ambiente e não grava o campo no JSON.
    let pid = id::<Parede>(PAREDE);
    let nivel_amb = p.obter(id::<Ambiente>(COZINHA)).unwrap().nivel;
    assert_eq!(p.nivel_efetivo_parede(pid), nivel_amb);
    let json_sem = serde_json::to_value(p.obter(pid).unwrap()).unwrap();
    assert!(json_sem.get("nivel").is_none());

    // Recusa nível inexistente.
    let e = recusa(|tx| tx.alterar(pid, |w| w.nivel = Some(id(FALTA))).map(drop));
    assert!(
        matches!(&e, Erro::ReferenciaInexistente { campo, .. } if campo == "nivel"),
        "{e}"
    );

    // Cria um segundo nível e aponta a parede para ele, mesmo com o ambiente em outro nível.
    let mut p2 = exemplo();
    let (novo_nivel, _) = p2
        .transacao("segundo nível", |tx| {
            let n2 = tx.inserir(Nivel {
                nome: "Superior".into(),
                elevacao: 3000.0,
                pe_direito: 2700.0,
                ordem: 1,
                etiquetas: vec![],
            });
            tx.alterar(pid, |w| w.nivel = Some(n2))?;
            Ok(n2)
        })
        .unwrap();
    assert_eq!(p2.nivel_efetivo_parede(pid), Some(novo_nivel));
    let json_com = serde_json::to_value(p2.obter(pid).unwrap()).unwrap();
    assert!(json_com.get("nivel").is_some());

    // Remover o nível referenciado por Parede::nivel é recusado.
    let e = p2
        .transacao("apagar nível", |tx| tx.remover(novo_nivel).map(drop))
        .expect_err("não pode remover nível usado por parede");
    assert!(
        matches!(&e, Erro::ObjetoReferenciado { campo, .. } if campo == "nivel"),
        "{e}"
    );
}

#[test]
fn pilar_viga_e_laje_fazem_ida_e_volta_e_omitem_vazios() {
    let p_vazio = Projeto::novo("Vazio");
    let json_vazio = serde_json::to_string(&p_vazio).unwrap();
    assert!(!json_vazio.contains("\"pilares\""), "{json_vazio}");
    assert!(!json_vazio.contains("\"vigas\""), "{json_vazio}");
    assert!(!json_vazio.contains("\"lajes\""), "{json_vazio}");

    let mut p = exemplo();
    let mut h = Historico::novo(10);
    let ((pilar_id, viga_id, laje_id), registro) = p
        .transacao("estruturais", |tx| {
            let pilar_id = tx.inserir(Pilar {
                nome: "P1".to_owned(),
                nivel: id(NIVEL),
                ambiente: None,
                material: None,
                perfil: PerfilPilar::Retangular {
                    centro: PontoPlanta::novo(1000.0, 1000.0),
                    largura: 200.0,
                    profundidade: 400.0,
                    angulo_graus: 90.0,
                },
                altura: 2800.0,
                elevacao_base: 0.0,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
            let viga_id = tx.inserir(Viga {
                nome: "V1".to_owned(),
                nivel: id(NIVEL),
                ambiente: None,
                material: None,
                inicio: PontoPlanta::novo(0.0, 1000.0),
                fim: PontoPlanta::novo(4000.0, 1000.0),
                largura: 200.0,
                altura: 400.0,
                elevacao_base: 2400.0,
                fase: Fase::Construir,
                etiquetas: Vec::new(),
            });
            let laje_id = tx.inserir(Laje {
                nome: "L1".to_owned(),
                nivel: id(NIVEL),
                ambiente: None,
                material: None,
                contorno: pts(&[(0.0, 0.0), (5000.0, 0.0), (5000.0, 4000.0), (0.0, 4000.0)]),
                aberturas: vec![pts(&[
                    (1000.0, 1000.0),
                    (2000.0, 1000.0),
                    (2000.0, 2000.0),
                    (1000.0, 2000.0),
                ])],
                elevacao_topo: 2800.0,
                espessura: 120.0,
                fase: Fase::Construir,
                etiquetas: Vec::new(),
            });
            Ok((pilar_id, viga_id, laje_id))
        })
        .unwrap();
    h.registrar(registro);

    let pilar = p.obter(pilar_id).unwrap();
    assert!((pilar.area_secao() - 80_000.0).abs() < 1e-6);
    assert!((pilar.volume() - 224_000_000.0).abs() < 1e-3);
    assert!(pilar.cantos_retangulo().is_some());

    let viga = p.obter(viga_id).unwrap();
    assert!((viga.comprimento() - 4000.0).abs() < 1e-6);
    assert!(viga.cantos_planta().is_some());

    let laje = p.obter(laje_id).unwrap();
    assert!((laje.area_m2() - 19.0).abs() < 1e-6);

    let json = serde_json::to_string(&p).unwrap();
    let lido: Projeto = serde_json::from_str(&json).unwrap();
    assert_eq!(lido.pilares().len(), 1);
    assert_eq!(lido.vigas().len(), 1);
    assert_eq!(lido.lajes().len(), 1);

    h.desfazer(&mut p).unwrap().expect("havia o que desfazer");
    assert!(p.pilares().is_empty());
    assert!(p.vigas().is_empty());
    assert!(p.lajes().is_empty());
}

#[test]
fn validacao_recusa_estruturais_invalidos() {
    let e = recusa(|tx| {
        tx.inserir(Pilar {
            nome: "P".to_owned(),
            nivel: id(NIVEL),
            ambiente: None,
            material: None,
            perfil: PerfilPilar::Circular {
                centro: PontoPlanta::novo(0.0, 0.0),
                raio: 0.0,
            },
            altura: 2800.0,
            elevacao_base: 0.0,
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        });
        Ok(())
    });
    assert!(matches!(e, Erro::NumeroNaoPositivo { .. }), "{e}");

    let e = recusa(|tx| {
        tx.inserir(Viga {
            nome: "V".to_owned(),
            nivel: id(NIVEL),
            ambiente: None,
            material: None,
            inicio: PontoPlanta::novo(100.0, 100.0),
            fim: PontoPlanta::novo(100.0, 100.0),
            largura: 200.0,
            altura: 400.0,
            elevacao_base: 2400.0,
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        });
        Ok(())
    });
    assert!(matches!(e, Erro::NumeroNaoPositivo { .. }), "{e}");

    let e = recusa(|tx| {
        tx.inserir(Laje {
            nome: "L".to_owned(),
            nivel: id(NIVEL),
            ambiente: None,
            material: None,
            contorno: retangulo(),
            aberturas: vec![pts(&[(0.0, 0.0), (100.0, 0.0)])],
            elevacao_topo: 0.0,
            espessura: 120.0,
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        });
        Ok(())
    });
    assert!(matches!(e, Erro::ContornoComPoucosPontos { .. }), "{e}");

    let e = recusa(|tx| {
        tx.inserir(Pilar {
            nome: "P".to_owned(),
            nivel: id(9999),
            ambiente: None,
            material: None,
            perfil: PerfilPilar::Circular {
                centro: PontoPlanta::novo(0.0, 0.0),
                raio: 150.0,
            },
            altura: 2800.0,
            elevacao_base: 0.0,
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        });
        Ok(())
    });
    assert!(matches!(e, Erro::ReferenciaInexistente { .. }), "{e}");

    // Abertura fora do contorno da laje é recusada.
    let e = recusa(|tx| {
        tx.inserir(Laje {
            nome: "L".to_owned(),
            nivel: id(NIVEL),
            ambiente: None,
            material: None,
            contorno: pts(&[(0.0, 0.0), (4000.0, 0.0), (4000.0, 3000.0), (0.0, 3000.0)]),
            aberturas: vec![pts(&[
                (3500.0, 1000.0),
                (4500.0, 1000.0),
                (4500.0, 2000.0),
                (3500.0, 2000.0),
            ])],
            elevacao_topo: 2800.0,
            espessura: 120.0,
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        });
        Ok(())
    });
    assert!(
        matches!(e, Erro::AberturaForaDaLaje { indice: 0, .. }),
        "{e}"
    );

    // Duas aberturas sobrepostas na mesma laje são recusadas.
    let e = recusa(|tx| {
        tx.inserir(Laje {
            nome: "L".to_owned(),
            nivel: id(NIVEL),
            ambiente: None,
            material: None,
            contorno: pts(&[(0.0, 0.0), (4000.0, 0.0), (4000.0, 3000.0), (0.0, 3000.0)]),
            aberturas: vec![
                pts(&[
                    (500.0, 500.0),
                    (1500.0, 500.0),
                    (1500.0, 1500.0),
                    (500.0, 1500.0),
                ]),
                pts(&[
                    (1000.0, 1000.0),
                    (2000.0, 1000.0),
                    (2000.0, 2000.0),
                    (1000.0, 2000.0),
                ]),
            ],
            elevacao_topo: 2800.0,
            espessura: 120.0,
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        });
        Ok(())
    });
    assert!(
        matches!(
            e,
            Erro::AberturasDaLajeSeSobrepoem {
                primeira: 0,
                segunda: 1,
                ..
            }
        ),
        "{e}"
    );
}

/// Uma laje de 20 m x 20 m com `n` vãos quadrados de 10 mm, em fila, sem se tocar.
fn laje_com_vaos_quadrados(n: usize) -> Laje {
    let vaos = (0..n)
        .map(|i| {
            let x = 100.0 + (i % 100) as f64 * 150.0;
            let y = 100.0 + (i / 100) as f64 * 150.0;
            pts(&[(x, y), (x + 10.0, y), (x + 10.0, y + 10.0), (x, y + 10.0)])
        })
        .collect();
    Laje {
        nome: "L".to_owned(),
        nivel: id(NIVEL),
        ambiente: None,
        material: None,
        contorno: pts(&[
            (0.0, 0.0),
            (20_000.0, 0.0),
            (20_000.0, 20_000.0),
            (0.0, 20_000.0),
        ]),
        aberturas: vaos,
        elevacao_topo: 2800.0,
        espessura: 120.0,
        fase: Fase::Existente,
        etiquetas: Vec::new(),
    }
}

/// Um círculo de `n` pontos, centrado em (cx, cy), raio `r` (mm).
fn circulo_em(n: usize, cx: f64, cy: f64, r: f64) -> Vec<PontoPlanta> {
    (0..n)
        .map(|k| {
            let a = std::f64::consts::TAU * k as f64 / n as f64;
            PontoPlanta::novo(cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// Teto de vãos por laje (igual a `MAX_ABERTURAS_POR_LAJE`, escrito aqui para o teste valer também
/// no código anterior, sem a constante).
const TETO_DE_VAOS: usize = 256;

/// A validação compara todos os pares de vãos: a laje tem teto de `TETO_DE_VAOS` vãos
/// (o teto passa; um a mais é recusado) e de `MAX_PONTOS_CONTORNO` pontos somados nos vãos.
#[test]
fn laje_com_vaos_demais_e_recusada_e_o_teto_passa() {
    let mut p = exemplo();
    p.transacao("no teto", |tx| {
        tx.inserir(laje_com_vaos_quadrados(TETO_DE_VAOS));
        Ok(())
    })
    .expect("no teto de vãos a laje passa");
    p.validar().unwrap();

    let mut p = exemplo();
    let erro = p
        .transacao("um vão a mais", |tx| {
            tx.inserir(laje_com_vaos_quadrados(TETO_DE_VAOS + 1));
            Ok(())
        })
        .expect_err("257 vãos devem ser recusados");
    assert!(
        matches!(&erro, Erro::ListaGrandeDemais { campo, maximo, .. }
            if campo == "aberturas" && *maximo == TETO_DE_VAOS),
        "{erro}"
    );
}

#[test]
fn laje_com_pontos_demais_nos_vaos_e_recusada() {
    let mut p = exemplo();
    let mut laje = laje_com_vaos_quadrados(0);
    laje.aberturas = vec![
        circulo_em(2600, 5_000.0, 5_000.0, 800.0),
        circulo_em(2600, 15_000.0, 15_000.0, 800.0),
    ];
    let erro = p
        .transacao("pontos demais", |tx| {
            tx.inserir(laje);
            Ok(())
        })
        .expect_err("5200 pontos somados nos vãos devem ser recusados");
    assert!(
        matches!(&erro, Erro::ContornoComPontosDemais { campo, quantidade, .. }
            if campo == "aberturas" && *quantidade == 5200),
        "{erro}"
    );
}

/// Um vão quadrado de 10 mm da fila da laje de `laje_com_vaos_quadrados` (o `i`-ésimo).
fn vao_da_fila(i: usize) -> Vec<PontoPlanta> {
    let x = 100.0 + (i % 100) as f64 * 150.0;
    let y = 100.0 + (i / 100) as f64 * 150.0;
    pts(&[(x, y), (x + 10.0, y), (x + 10.0, y + 10.0), (x, y + 10.0)])
}

/// Põe os vãos da laje (o objeto com `elevacao_topo` e `contorno`; sem vãos, o JSON omite
/// `aberturas`) no JSON do projeto.
fn trocar_aberturas_da_laje(v: &mut serde_json::Value, vaos: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Object(m) => {
            if m.contains_key("elevacao_topo") && m.contains_key("contorno") {
                m.insert("aberturas".into(), vaos.clone());
                return true;
            }
            m.values_mut().any(|x| trocar_aberturas_da_laje(x, vaos))
        }
        serde_json::Value::Array(a) => a.iter_mut().any(|x| trocar_aberturas_da_laje(x, vaos)),
        _ => false,
    }
}

/// O JSON de um projeto com uma laje (sem vãos) cujos vãos são os dados. Os vãos entram direto no
/// JSON, como num arquivo gravado antes do teto: a transação não deixa montar esse caso.
fn json_com_vaos_na_laje(vaos: &[Vec<PontoPlanta>]) -> serde_json::Value {
    let mut p = exemplo();
    p.transacao("laje", |tx| {
        tx.inserir(laje_com_vaos_quadrados(0));
        Ok(())
    })
    .expect("laje sem vãos");
    let mut v = serde_json::to_value(&p).expect("serializa");
    let novos = serde_json::to_value(vaos).expect("serializa os vãos");
    assert!(
        trocar_aberturas_da_laje(&mut v, &novos),
        "a laje não está no JSON"
    );
    v
}

/// Abre o JSON, confere e regrava: a regravação reabre igual.
fn abre_confere_e_regrava(v: serde_json::Value) {
    let p: Projeto = serde_json::from_value(v).expect("o arquivo abre");
    p.validar().expect("o projeto aberto valida");
    let texto = serde_json::to_string(&p).expect("regrava");
    let de_novo: Projeto = serde_json::from_str(&texto).expect("o arquivo regravado reabre");
    assert_eq!(serde_json::to_string(&de_novo).expect("serializa"), texto);
}

/// R1 (M6): o teto de 256 vãos é da criação e edição do usuário, não de abrir arquivo. Um arquivo
/// com 257 vãos (ou o diário de recuperação com ele) abre, confere e regrava.
#[test]
fn arquivo_com_vaos_demais_abre_confere_e_regrava() {
    let vaos: Vec<_> = (0..TETO_DE_VAOS + 1).map(vao_da_fila).collect();
    abre_confere_e_regrava(json_com_vaos_na_laje(&vaos));
}

/// R1 (M6): dois vãos de 2600 pontos (cada um abaixo de `MAX_PONTOS_CONTORNO`, 5200 somados) abrem.
#[test]
fn arquivo_com_pontos_demais_nos_vaos_abre_confere_e_regrava() {
    let vaos = vec![
        circulo_em(2600, 5_000.0, 5_000.0, 800.0),
        circulo_em(2600, 15_000.0, 15_000.0, 800.0),
    ];
    abre_confere_e_regrava(json_com_vaos_na_laje(&vaos));
}

/// A sobreposição de vãos continua recusada com muitos vãos (o pré-filtro por caixa envolvente não
/// pode deixar passar um par que se cruza): o vão 200 cruza o vão 150 e é o único par.
#[test]
fn vao_que_cruza_outro_entre_muitos_e_recusado() {
    let mut vaos: Vec<_> = (0..200).map(vao_da_fila).collect();
    vaos.push(pts(&[
        (7605.0, 255.0),
        (7615.0, 255.0),
        (7615.0, 265.0),
        (7605.0, 265.0),
    ]));
    let mut p = exemplo();
    let erro = p
        .transacao("vão que cruza", |tx| {
            let mut laje = laje_com_vaos_quadrados(0);
            laje.aberturas = vaos;
            tx.inserir(laje);
            Ok(())
        })
        .expect_err("o vão que cruza outro deve ser recusado");
    assert!(
        matches!(
            erro,
            Erro::AberturasDaLajeSeSobrepoem {
                primeira: 150,
                segunda: 200,
                ..
            }
        ),
        "{erro}"
    );
}

/// Parede de teste: o eixo de `a` até `b`, a espessura e o lado de referência.
type ParedeDeTeste = ((f64, f64), (f64, f64), f64, LadoReferencia);

/// Um cômodo com as paredes dadas (eixo de `a` até `b`, espessura e lado de referência), no nível
/// `Térreo`. Devolve o projeto e o ambiente.
fn sala_com_paredes(paredes: &[ParedeDeTeste]) -> (Projeto, Id<Ambiente>) {
    let mut p = Projeto::novo("comodo");
    let (ambiente, _) = p
        .transacao("cômodo", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".to_owned(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: Vec::new(),
            });
            let ambiente = tx.inserir(Ambiente {
                nome: "Sala".to_owned(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: Vec::new(),
                codigo: 0,
            });
            for &(a, b, espessura, lado) in paredes {
                tx.inserir(Parede {
                    ambiente,
                    nivel: None,
                    inicio: PontoPlanta::novo(a.0, a.1),
                    fim: PontoPlanta::novo(b.0, b.1),
                    espessura,
                    altura: 2700.0,
                    lado_referencia: lado,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                    material_face_esquerda: None,
                    material_face_direita: None,
                });
            }
            Ok(ambiente)
        })
        .expect("criar o cômodo");
    (p, ambiente)
}

/// Um cômodo de 4 x 3 m com paredes de 150 mm e o `lado` dado. As paredes seguem o contorno
/// anti-horário (o cômodo à esquerda de cada uma), ou o sentido horário se `horario`.
fn comodo_com_paredes(lado: LadoReferencia, horario: bool) -> (Projeto, Id<Ambiente>) {
    let eixos = [
        ((0.0, 0.0), (4000.0, 0.0)),
        ((4000.0, 0.0), (4000.0, 3000.0)),
        ((4000.0, 3000.0), (0.0, 3000.0)),
        ((0.0, 3000.0), (0.0, 0.0)),
    ];
    let paredes: Vec<_> = eixos
        .iter()
        .map(|&(a, b)| {
            if horario {
                (b, a, 150.0, lado)
            } else {
                (a, b, 150.0, lado)
            }
        })
        .collect();
    sala_com_paredes(&paredes)
}

/// Área do único contorno do cômodo, em mm².
fn area_do_comodo(p: &Projeto, ambiente: Id<Ambiente>) -> f64 {
    let contornos = p.detectar_contornos_de_ambiente(ambiente);
    assert_eq!(contornos.len(), 1, "{contornos:?}");
    area_poligono(&contornos[0])
}

/// O contorno do cômodo sai da face interna das paredes. Com `Esquerdo` e as paredes no sentido
/// anti-horário, o eixo já é a face interna (o cômodo é o retângulo do eixo, 12 m²). Antes o recuo
/// era sempre meia espessura, e o teste gravava 10,9725 m² para esse caso: o erro estava no ouro.
#[test]
fn contorno_do_comodo_sai_da_face_interna_das_paredes() {
    let (p, ambiente) = comodo_com_paredes(LadoReferencia::Esquerdo, false);
    let area = area_do_comodo(&p, ambiente);
    assert!(
        (area - 12_000_000.0).abs() < 1.0,
        "Esquerdo: área {area} (o eixo é a face interna: 12 m²)"
    );
}

/// R3 (I6b): o recuo da face interna respeita o `lado_referencia`. `Centro` tira meia espessura de
/// cada lado (3850 x 2850 mm = 10,9725 m²); `Direito` tira a espessura inteira (3700 x 2700 mm =
/// 9,99 m²); `Esquerdo` não tira nada (12 m²).
#[test]
fn face_interna_respeita_lado_referencia() {
    let casos = [
        (LadoReferencia::Centro, 10_972_500.0),
        (LadoReferencia::Esquerdo, 12_000_000.0),
        (LadoReferencia::Direito, 9_990_000.0),
    ];
    for (lado, esperado) in casos {
        let (p, ambiente) = comodo_com_paredes(lado, false);
        let area = area_do_comodo(&p, ambiente);
        assert!(
            (area - esperado).abs() < 1.0,
            "{lado:?}: área {area}, esperado {esperado}"
        );
    }
}

/// R3: o sentido em que a parede foi desenhada não muda a face do lado de referência. Com as paredes
/// no sentido horário (o cômodo à direita de cada uma), o `Esquerdo` fica do lado de fora do cômodo:
/// tira a espessura inteira (9,99 m²), e o `Direito` não tira nada (12 m²).
#[test]
fn sentido_da_parede_nao_muda_a_face_do_lado_de_referencia() {
    let (p, ambiente) = comodo_com_paredes(LadoReferencia::Esquerdo, true);
    let area = area_do_comodo(&p, ambiente);
    assert!(
        (area - 9_990_000.0).abs() < 1.0,
        "Esquerdo horário: área {area}"
    );
    let (p, ambiente) = comodo_com_paredes(LadoReferencia::Direito, true);
    let area = area_do_comodo(&p, ambiente);
    assert!(
        (area - 12_000_000.0).abs() < 1.0,
        "Direito horário: área {area}"
    );
}

/// R3 (I6b): paredes colineares de espessuras diferentes (150 e 250 mm, `Centro`) são uma aresta só no
/// contorno. A face de baixo tem um degrau onde a parede muda (y = 75 até x = 2000, depois y = 125),
/// então a área é 3850 x 2850 menos 1925 x 50 = 10,87625 m². Com um recuo só para a aresta inteira,
/// dava 10,78 m² (a espessura do primeiro trecho nos dois).
#[test]
fn trechos_colineares_de_espessuras_diferentes_tem_degrau_na_face() {
    let (p, ambiente) = sala_com_paredes(&[
        ((0.0, 0.0), (2000.0, 0.0), 150.0, LadoReferencia::Centro),
        ((2000.0, 0.0), (4000.0, 0.0), 250.0, LadoReferencia::Centro),
        (
            (4000.0, 0.0),
            (4000.0, 3000.0),
            150.0,
            LadoReferencia::Centro,
        ),
        (
            (4000.0, 3000.0),
            (0.0, 3000.0),
            150.0,
            LadoReferencia::Centro,
        ),
        ((0.0, 3000.0), (0.0, 0.0), 150.0, LadoReferencia::Centro),
    ]);
    let area = area_do_comodo(&p, ambiente);
    assert!((area - 10_876_250.0).abs() < 1.0, "área {area}");
}

/// R3: espessuras diferentes nos quatro lados (100, 150, 200 e 250 mm, `Centro`): cada face recuada na
/// sua espessura, 3800 x 2850 mm = 10,83 m².
#[test]
fn espessuras_diferentes_nos_cantos_recuam_cada_face() {
    let (p, ambiente) = sala_com_paredes(&[
        ((0.0, 0.0), (4000.0, 0.0), 100.0, LadoReferencia::Centro),
        (
            (4000.0, 0.0),
            (4000.0, 3000.0),
            150.0,
            LadoReferencia::Centro,
        ),
        (
            (4000.0, 3000.0),
            (0.0, 3000.0),
            200.0,
            LadoReferencia::Centro,
        ),
        ((0.0, 3000.0), (0.0, 0.0), 250.0, LadoReferencia::Centro),
    ]);
    let area = area_do_comodo(&p, ambiente);
    assert!((area - 10_830_000.0).abs() < 1.0, "área {area}");
}

/// Uma parede do outro pavimento, cruzando o cômodo do térreo, não o divide: o cômodo continua um só,
/// do tamanho do retângulo (o cômodo é do nível dele, e a parede do superior não entra na conta).
#[test]
fn parede_de_outro_nivel_nao_divide_o_comodo() {
    let mut p = Projeto::novo("comodo");
    let ((ambiente, _superior), _) = p
        .transacao("cômodo e parede do superior", |tx| {
            let terreo = tx.inserir(Nivel {
                nome: "Térreo".to_owned(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: Vec::new(),
            });
            let superior = tx.inserir(Nivel {
                nome: "Superior".to_owned(),
                elevacao: 2700.0,
                pe_direito: 2700.0,
                ordem: 1,
                etiquetas: Vec::new(),
            });
            let ambiente = tx.inserir(Ambiente {
                nome: "Sala".to_owned(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(terreo),
                etiquetas: Vec::new(),
                codigo: 0,
            });
            let lados = [
                ((0.0, 0.0), (4000.0, 0.0), None),
                ((4000.0, 0.0), (4000.0, 3000.0), None),
                ((4000.0, 3000.0), (0.0, 3000.0), None),
                ((0.0, 3000.0), (0.0, 0.0), None),
                ((2000.0, 0.0), (2000.0, 3000.0), Some(superior)),
            ];
            for (a, b, nivel_da_parede) in lados {
                tx.inserir(Parede {
                    ambiente,
                    nivel: nivel_da_parede,
                    inicio: PontoPlanta::novo(a.0, a.1),
                    fim: PontoPlanta::novo(b.0, b.1),
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: LadoReferencia::Esquerdo,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                    material_face_esquerda: None,
                    material_face_direita: None,
                });
            }
            Ok((ambiente, superior))
        })
        .expect("criar o cômodo e a parede do superior");
    let contornos = p.detectar_contornos_de_ambiente(ambiente);
    assert_eq!(
        contornos.len(),
        1,
        "a parede do superior dividiu o cômodo: {contornos:?}"
    );
}

/// S8 (revisão 2 do PR 135): uma laje antiga com 300 vãos (gravada antes do teto) abre, e tirar um vão
/// (300 -> 299) é permitido: a regra só recusa a transação que aumenta a conta acima do teto.
#[test]
fn tirar_vao_de_laje_antiga_acima_do_teto_e_permitido() {
    let mut p = exemplo();
    let (laje, _) = p
        .transacao(
            "laje vazia",
            |tx| Ok(tx.inserir(laje_com_vaos_quadrados(0))),
        )
        .expect("laje sem vãos");
    // Um arquivo gravado antes do teto: os 300 vãos entram direto no JSON.
    let mut json = serde_json::to_value(&p).expect("json");
    let vaos: Vec<Vec<PontoPlanta>> = (0..TETO_DE_VAOS + 44).map(vao_da_fila).collect();
    json["lajes"][laje.uuid().to_string()]["aberturas"] =
        serde_json::to_value(&vaos).expect("vãos");
    let mut p: Projeto = serde_json::from_value(json).expect("o arquivo antigo abre");
    assert_eq!(p.obter(laje).unwrap().aberturas.len(), TETO_DE_VAOS + 44);

    p.transacao("tirar um vão", |tx| {
        tx.alterar(laje, |l| {
            l.aberturas.pop();
        })
        .map(drop)
    })
    .expect("tirar um vão da laje antiga é permitido");
    assert_eq!(p.obter(laje).unwrap().aberturas.len(), TETO_DE_VAOS + 43);

    let erro = p
        .transacao("acrescentar um vão", |tx| {
            tx.alterar(laje, |l| l.aberturas.push(vao_da_fila(999)))
                .map(drop)
        })
        .expect_err("acrescentar vão acima do teto continua recusado");
    assert!(
        matches!(&erro, Erro::ListaGrandeDemais { campo, .. } if campo == "aberturas"),
        "{erro}"
    );
}

/// Uma faixa inclinada de `n` pontos por lado, de `a` até `b` (a outra borda 40 mm acima, em y).
fn faixa_inclinada(n: usize, a: (f64, f64), b: (f64, f64)) -> Vec<PontoPlanta> {
    let ponto =
        |t: f64, dy: f64| PontoPlanta::novo(a.0 + (b.0 - a.0) * t, a.1 + dy + (b.1 - a.1) * t);
    let ida = (0..n).map(|i| ponto(i as f64 / n as f64, 0.0));
    let volta = (0..n).map(|i| ponto(1.0 - i as f64 / n as f64, 40.0));
    ida.chain(volta).collect()
}

/// Uma laje antiga (gravada sem a validação de vãos) com os vãos dados, aberta pelo leitor de arquivo.
fn abrir_laje_com_vaos(vaos: &[Vec<PontoPlanta>]) -> Result<Projeto, serde_json::Error> {
    let mut p = exemplo();
    let (laje, _) = p
        .transacao(
            "laje vazia",
            |tx| Ok(tx.inserir(laje_com_vaos_quadrados(0))),
        )
        .expect("laje sem vãos");
    let mut json = serde_json::to_value(&p).expect("json");
    json["lajes"][laje.uuid().to_string()]["aberturas"] = serde_json::to_value(vaos).expect("vãos");
    serde_json::from_value(json)
}

/// S9 (revisão 2 do PR 135): 40 vãos inclinados de 1000 pontos, sem contato, abrem em tempo razoável. As
/// caixas deles se cruzam, então o pré-filtro por caixa não cortava nada; a comparação era P² por par.
#[test]
fn vaos_inclinados_sem_contato_abrem_em_tempo_razoavel() {
    let vaos: Vec<Vec<PontoPlanta>> = (0..40)
        .map(|k| {
            let y0 = 500.0 + 100.0 * k as f64;
            faixa_inclinada(500, (500.0, y0), (19_500.0, y0 + 5_000.0))
        })
        .collect();
    let inicio = std::time::Instant::now();
    let r = abrir_laje_com_vaos(&vaos);
    let tempo = inicio.elapsed();
    assert!(
        r.is_ok(),
        "vãos sem contato recusados ao abrir: {}",
        r.err().unwrap()
    );
    assert!(
        tempo < std::time::Duration::from_secs(5),
        "abrir 40 vãos de 1000 pontos levou {tempo:?}"
    );
}

/// Guarda do S9: dois vãos inclinados que se cruzam no meio (longe dos cantos das caixas) continuam
/// recusados ao abrir.
#[test]
fn vaos_inclinados_que_se_cruzam_continuam_recusados_ao_abrir() {
    let a = faixa_inclinada(500, (500.0, 500.0), (19_500.0, 5_500.0));
    let b = faixa_inclinada(500, (500.0, 5_500.0), (19_500.0, 500.0));
    assert!(
        abrir_laje_com_vaos(&[a, b]).is_err(),
        "vãos que se cruzam abriram"
    );
}
