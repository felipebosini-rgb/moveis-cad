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
        tx.alterar(id::<Piso>(PISO), |x| x.contorno = Some(retangulo()))?;
        tx.alterar(id::<Forro>(FORRO), |x| {
            x.contorno = Some(pts(&[(0.0, 0.0), (1000.0, 0.0), (0.0, 1000.0)]))
        })?;
        Ok(())
    })
    .unwrap();
    assert!(perto(p.area_efetiva_piso(id(PISO)).unwrap(), 12_000_000.0));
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
    // O pé-direito do nível do exemplo é 2700.
    aceita(|tx| {
        tx.alterar(id::<Forro>(FORRO), |f| f.altura = 2700.0)
            .map(drop)
    });
    let e = recusa(|tx| {
        tx.alterar(id::<Forro>(FORRO), |f| f.altura = 2700.5)
            .map(drop)
    });
    assert!(
        matches!(&e, Erro::ForroAcimaDoPeDireito { altura, pe_direito, .. } if *altura == 2700.5 && *pe_direito == 2700.0),
        "{e}"
    );
    assert!(e.to_string().contains("passa do pé-direito"), "{e}");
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
