//! Cada regra de validação tem pelo menos um teste. Toda recusa deixa o projeto intacto.

mod comum;

use comum::*;
use modelo::*;

/// Roda a alteração no exemplo, confere que foi recusada e que nada mudou.
fn recusa(f: impl FnOnce(&mut Tx<'_>) -> Result<(), Erro>) -> Erro {
    let mut p = exemplo();
    let antes = json(&p);
    let erro = p.transacao("teste", f).expect_err("deveria ser recusada");
    assert_eq!(json(&p), antes, "o projeto mudou depois da recusa");
    // A mensagem é legível e não vazia.
    assert!(!erro.to_string().is_empty());
    erro
}

fn aceita(f: impl FnOnce(&mut Tx<'_>) -> Result<(), Erro>) {
    let mut p = exemplo();
    p.transacao("teste", f).expect("deveria ser aceita");
    p.validar().unwrap();
}

fn referencia_inexistente(erro: &Erro, campo_esperado: &str) {
    match erro {
        Erro::ReferenciaInexistente { campo, .. } => assert_eq!(campo, campo_esperado, "{erro}"),
        outro => panic!("esperava referência inexistente em {campo_esperado}: {outro:?}"),
    }
}

const FALTA: u128 = 0xdead;

#[test]
fn exemplo_e_valido() {
    exemplo().validar().unwrap();
}

#[test]
fn parede_abertura_e_movel_precisam_das_referencias() {
    let e = recusa(|tx| {
        tx.alterar(id::<Parede>(PAREDE), |p| p.ambiente = id(FALTA))
            .map(drop)
    });
    // O móvel encostado na parede vira de outro ambiente antes; a parede é validada primeiro.
    referencia_inexistente(&e, "ambiente");
    let e = recusa(|tx| {
        tx.alterar(id::<Abertura>(JANELA), |a| a.parede = id(FALTA))
            .map(drop)
    });
    referencia_inexistente(&e, "parede");
    let e = recusa(|tx| {
        tx.alterar(id::<Movel>(BALCAO), |m| m.ambiente = id(FALTA))
            .map(drop)
    });
    referencia_inexistente(&e, "ambiente");
    let e = recusa(|tx| {
        tx.alterar(id::<Movel>(BALCAO), |m| m.encostado_em = Some(id(FALTA)))
            .map(drop)
    });
    referencia_inexistente(&e, "encostado_em");
}

#[test]
fn movel_so_encosta_em_parede_do_mesmo_ambiente() {
    let e = recusa(|tx| {
        let sala = tx.inserir(Ambiente {
            nome: "Sala".into(),
            pe_direito: 2600.0,
            ordem: 2,
        });
        tx.alterar(id::<Movel>(BALCAO), |m| m.ambiente = sala)
            .map(drop)
    });
    assert!(matches!(e, Erro::ParedeDeOutroAmbiente { .. }), "{e}");
    aceita(|tx| {
        tx.alterar(id::<Movel>(BALCAO), |m| m.encostado_em = None)
            .map(drop)
    });
}

#[test]
fn chapa_precisa_de_movel_material_e_fitas() {
    let e = recusa(|tx| {
        tx.alterar(id::<Chapa>(LATERAL), |c| c.movel = id(FALTA))
            .map(drop)
    });
    referencia_inexistente(&e, "movel");
    let e = recusa(|tx| {
        tx.alterar(id::<Chapa>(LATERAL), |c| c.material = id(FALTA))
            .map(drop)
    });
    referencia_inexistente(&e, "material");
    let e = recusa(|tx| {
        tx.alterar(id::<Chapa>(LATERAL), |c| c.fitas.l2 = Some(id(FALTA)))
            .map(drop)
    });
    referencia_inexistente(&e, "fitas.l2");
}

#[test]
fn material_de_chapa_precisa_ser_chapa_e_fita_precisa_ser_fita() {
    let e = recusa(|tx| {
        tx.alterar(id::<Chapa>(LATERAL), |c| c.material = id(FITA))
            .map(drop)
    });
    assert!(
        matches!(&e, Erro::TipoDeMaterialErrado { campo, esperado: TipoEsperado::Chapa, .. } if campo == "material"),
        "{e}"
    );
    let e = recusa(|tx| {
        tx.alterar(id::<Chapa>(LATERAL), |c| c.material = id(COLA))
            .map(drop)
    });
    assert!(matches!(e, Erro::TipoDeMaterialErrado { .. }), "{e}");
    let e = recusa(|tx| {
        tx.alterar(id::<Chapa>(LATERAL), |c| c.fitas.c1 = Some(id(MDF15)))
            .map(drop)
    });
    assert!(
        matches!(&e, Erro::TipoDeMaterialErrado { campo, esperado: TipoEsperado::Fita, .. } if campo == "fitas.c1"),
        "{e}"
    );
    // Trocar o tipo do material usado também é recusado.
    let e = recusa(|tx| {
        tx.alterar(id::<Material>(FITA), |m| m.tipo = TipoMaterial::Outro)
            .map(drop)
    });
    assert!(matches!(e, Erro::TipoDeMaterialErrado { .. }), "{e}");
}

#[test]
fn medidas_de_chapa_nao_negativas_mas_zero_passa() {
    for campo in ["comprimento", "largura", "espessura"] {
        let e = recusa(|tx| {
            tx.alterar(id::<Chapa>(LATERAL), |c| match campo {
                "comprimento" => c.comprimento = mm(-1.0),
                "largura" => c.largura = mm(-1.0),
                _ => c.espessura = Medida::de_um(-1),
            })
            .map(drop)
        });
        assert!(
            matches!(&e, Erro::MedidaNegativa { campo: c, .. } if c == campo),
            "{e}"
        );
    }
    // Zero e medida muito pequena são assunto da verificação de fabricação.
    aceita(|tx| {
        tx.alterar(id::<Chapa>(LATERAL), |c| {
            c.comprimento = Medida::ZERO;
            c.largura = Medida::de_um(1);
        })
        .map(drop)
    });
}

#[test]
fn usinagens_validam_medidas_e_ferragem_de_origem() {
    let e = recusa(|tx| {
        tx.alterar(id::<Chapa>(LATERAL), |c| {
            if let Usinagem::Furo { diametro, .. } = &mut c.usinagens[2] {
                *diametro = mm(-5.0);
            }
        })
        .map(drop)
    });
    assert!(
        matches!(&e, Erro::MedidaNegativa { campo, .. } if campo == "usinagens[2].diametro"),
        "{e}"
    );
    let e = recusa(|tx| {
        tx.alterar(id::<Chapa>(NICHO), |c| {
            c.usinagens.push(Usinagem::Rasgo {
                face: Face::C1,
                de: Ponto2::default(),
                ate: Ponto2::default(),
                largura: mm(3.0),
                profundidade: mm(-1.0),
                origem: OrigemUsinagem::Manual,
            });
        })
        .map(drop)
    });
    assert!(matches!(e, Erro::MedidaNegativa { .. }), "{e}");
    let e = recusa(|tx| {
        tx.alterar(id::<Chapa>(PORTA), |c| {
            c.usinagens.push(Usinagem::Recorte {
                contorno: vec![],
                origem: OrigemUsinagem::Ferragem(id(FALTA)),
            });
        })
        .map(drop)
    });
    referencia_inexistente(&e, "usinagens[1].origem");
    // Remover a ferragem sem remover o furo dela é recusado.
    let e = recusa(|tx| {
        tx.remover(id::<FerragemAplicada>(DOBRADICA_APLICADA))?;
        tx.alterar(id::<AvisoAceito>(AVISO), |a| a.objetos.truncate(1))
            .map(drop)
    });
    assert!(
        matches!(&e, Erro::ObjetoReferenciado { campo, .. } if campo == "usinagens[0].origem"),
        "{e}"
    );
}

#[test]
fn ferragem_precisa_de_movel_item_e_chapas() {
    let e = recusa(|tx| {
        tx.alterar(id::<FerragemAplicada>(DOBRADICA_APLICADA), |f| {
            f.movel = id(FALTA)
        })
        .map(drop)
    });
    referencia_inexistente(&e, "movel");
    let e = recusa(|tx| {
        tx.alterar(id::<FerragemAplicada>(DOBRADICA_APLICADA), |f| {
            f.item = id(FALTA)
        })
        .map(drop)
    });
    referencia_inexistente(&e, "item");
    let e = recusa(|tx| {
        tx.alterar(id::<FerragemAplicada>(DOBRADICA_APLICADA), |f| {
            f.chapas.push(id(FALTA));
        })
        .map(drop)
    });
    referencia_inexistente(&e, "chapas[2]");
    let e = recusa(|tx| {
        tx.alterar(id::<FerragemAplicada>(DOBRADICA_APLICADA), |f| {
            f.afastamento = Some(mm(-1.0));
        })
        .map(drop)
    });
    assert!(matches!(e, Erro::MedidaNegativa { .. }), "{e}");
    // Quantidade de chapas é assunto da verificação de fabricação.
    aceita(|tx| {
        tx.alterar(id::<FerragemAplicada>(DOBRADICA_APLICADA), |f| {
            f.chapas.clear()
        })
        .map(drop)
    });
}

fn alterar_receita(tx: &mut Tx<'_>, f: impl FnOnce(&mut Receita)) -> Result<(), Erro> {
    tx.alterar(id::<Movel>(BALCAO), |m| {
        if let Some(r) = &mut m.receita {
            f(r);
        }
    })
}

#[test]
fn receita_referencias_e_tipos_de_material() {
    let e = recusa(|tx| alterar_receita(tx, |r| r.caixa.material_caixa = id(FALTA)));
    referencia_inexistente(&e, "receita.caixa.material_caixa");
    let e = recusa(|tx| alterar_receita(tx, |r| r.caixa.material_fundo = id(FITA)));
    assert!(
        matches!(&e, Erro::TipoDeMaterialErrado { campo, .. } if campo == "receita.caixa.material_fundo"),
        "{e}"
    );
    let e = recusa(|tx| alterar_receita(tx, |r| r.caixa.material_frente = id(COLA)));
    assert!(matches!(e, Erro::TipoDeMaterialErrado { .. }), "{e}");
    let e = recusa(|tx| alterar_receita(tx, |r| r.caixa.material_fita_frente = Some(id(MDF18))));
    assert!(
        matches!(&e, Erro::TipoDeMaterialErrado { campo, esperado: TipoEsperado::Fita, .. } if campo == "receita.caixa.material_fita_frente"),
        "{e}"
    );
    let e = recusa(|tx| alterar_receita(tx, |r| r.frentes[0].dobradica = Some(id(FALTA))));
    referencia_inexistente(&e, "receita.frentes[0].dobradica");
    let e = recusa(|tx| alterar_receita(tx, |r| r.frentes[0].puxador = Some(id(FALTA))));
    referencia_inexistente(&e, "receita.frentes[0].puxador");
    let e =
        recusa(|tx| alterar_receita(tx, |r| r.padrao.itens.suporte_prateleira = Some(id(FALTA))));
    referencia_inexistente(&e, "receita.padrao.itens.suporte_prateleira");
    let e = recusa(|tx| {
        alterar_receita(tx, |r| {
            if let Conteudo::Dividido { partes, .. } = &mut r.interior.conteudo
                && let Conteudo::Livre(itens) = &mut partes[0].1.conteudo
                && let Item::Gaveteiro { corredica, .. } = &mut itens[0]
            {
                *corredica = id(FALTA);
            }
        })
    });
    referencia_inexistente(&e, "receita.interior.partes[0].itens[0].corredica");
    // Remover um item de catálogo usado pela receita é recusado.
    let e = recusa(|tx| tx.remover(id::<ItemFerragem>(PUXADOR)).map(drop));
    assert!(matches!(e, Erro::ObjetoReferenciado { .. }), "{e}");
}

#[test]
fn receita_medidas_nao_negativas() {
    let e = recusa(|tx| alterar_receita(tx, |r| r.caixa.largura = mm(-1.0)));
    assert!(
        matches!(&e, Erro::MedidaNegativa { campo, .. } if campo == "receita.caixa.largura"),
        "{e}"
    );
    let e = recusa(|tx| {
        alterar_receita(tx, |r| {
            r.caixa.tampo = Tampo::Travessas { largura: mm(-80.0) }
        })
    });
    assert!(matches!(e, Erro::MedidaNegativa { .. }), "{e}");
    let e = recusa(|tx| {
        alterar_receita(tx, |r| {
            r.caixa.base = Base::Rodape {
                altura: mm(100.0),
                recuo: mm(-5.0),
            }
        })
    });
    assert!(
        matches!(&e, Erro::MedidaNegativa { campo, .. } if campo == "receita.caixa.base.recuo"),
        "{e}"
    );
    let e = recusa(|tx| {
        alterar_receita(tx, |r| {
            if let Conteudo::Dividido { partes, .. } = &mut r.interior.conteudo {
                partes[0].0 = Tamanho::Fixo(mm(-400.0));
            }
        })
    });
    assert!(
        matches!(&e, Erro::MedidaNegativa { campo, .. } if campo == "receita.interior.partes[0].tamanho"),
        "{e}"
    );
}

#[test]
fn nos_da_receita_unicos_e_menores_que_o_contador() {
    let e = recusa(|tx| alterar_receita(tx, |r| r.frentes[0].no = 3));
    assert_eq!(
        e,
        Erro::NoRepetido {
            movel: id(BALCAO),
            no: 3
        }
    );
    let e = recusa(|tx| alterar_receita(tx, |r| r.proximo_no = 6));
    assert_eq!(
        e,
        Erro::NoForaDoContador {
            movel: id(BALCAO),
            no: 6,
            proximo_no: 6
        }
    );
    // Frente cobrindo nó que não é vão (3 é o gaveteiro).
    let e = recusa(|tx| alterar_receita(tx, |r| r.frentes[0].cobre = vec![2, 3]));
    assert_eq!(
        e,
        Erro::NoDeVaoInexistente {
            movel: id(BALCAO),
            frente: 5,
            no: 3
        }
    );
    aceita(|tx| alterar_receita(tx, |r| r.proximo_no = 100));
}

#[test]
fn ajustes_validam_ids_e_combinacoes() {
    let porta = Alvo::Chapa(chave_porta());
    let ferragem = Alvo::Ferragem(chave_dobradica());
    let com_ajuste = |alvo: Alvo, mudanca: Mudanca| {
        move |tx: &mut Tx<'_>| {
            tx.alterar(id::<Movel>(BALCAO), |m| {
                m.ajustes.push(Ajuste { alvo, mudanca })
            })
        }
    };
    let n = ajustes().len();

    let e = recusa(com_ajuste(porta.clone(), Mudanca::Material(id(FITA))));
    assert!(
        matches!(&e, Erro::TipoDeMaterialErrado { campo, .. } if *campo == format!("ajustes[{n}].mudanca")),
        "{e}"
    );
    let e = recusa(com_ajuste(
        porta.clone(),
        Mudanca::Fita {
            borda: Borda::L1,
            fita: Some(id(FALTA)),
        },
    ));
    assert!(matches!(e, Erro::ReferenciaInexistente { .. }), "{e}");
    let e = recusa(com_ajuste(ferragem.clone(), Mudanca::TrocarItem(id(FALTA))));
    assert!(matches!(e, Erro::ReferenciaInexistente { .. }), "{e}");
    let e = recusa(com_ajuste(
        porta.clone(),
        Mudanca::Medida {
            campo: Campo::Largura,
            valor: Valor::Fixar(mm(-1.0)),
        },
    ));
    assert!(matches!(e, Erro::MedidaNegativa { .. }), "{e}");
    let e = recusa(com_ajuste(
        porta.clone(),
        Mudanca::UsinagemExtra(Usinagem::Furo {
            face: Face::Principal,
            x: mm(1.0),
            y: mm(1.0),
            diametro: mm(5.0),
            profundidade: mm(1.0),
            passante: false,
            origem: OrigemUsinagem::Ferragem(id(FALTA)),
        }),
    ));
    assert!(matches!(e, Erro::ReferenciaInexistente { .. }), "{e}");

    // Combinações que não servem ao alvo.
    for (alvo, mudanca) in [
        (porta.clone(), Mudanca::TrocarItem(id(DOBRADICA))),
        (porta.clone(), Mudanca::Reposicionar(mm(1.0))),
        (ferragem.clone(), Mudanca::Material(id(MDF15))),
        (ferragem.clone(), Mudanca::Veio(Veio::Largura)),
        (
            ferragem.clone(),
            Mudanca::Fita {
                borda: Borda::C1,
                fita: None,
            },
        ),
        (
            ferragem.clone(),
            Mudanca::Medida {
                campo: Campo::Comprimento,
                valor: Valor::Somar(mm(1.0)),
            },
        ),
        (
            ferragem.clone(),
            Mudanca::UsinagemExtra(Usinagem::Recorte {
                contorno: vec![],
                origem: OrigemUsinagem::Manual,
            }),
        ),
    ] {
        let e = recusa(com_ajuste(alvo, mudanca));
        assert!(
            matches!(e, Erro::AjusteIncompativel { indice, .. } if indice == n),
            "{e}"
        );
    }

    // Ajuste órfão (chave que a receita não gera) é aceito.
    aceita(com_ajuste(
        Alvo::Chapa(Chave::nova(99, Papel::Base, 0)),
        Mudanca::Suprimir,
    ));
    // Ajustes em móvel livre também são guardados.
    aceita(|tx| tx.alterar(id::<Movel>(BALCAO), |m| m.receita = None));
}

#[test]
fn chave_gerada_unica_por_movel() {
    let e = recusa(|tx| {
        let mut c = lateral();
        c.usinagens.clear();
        tx.inserir(c);
        Ok(())
    });
    assert!(matches!(e, Erro::ChaveRepetida { .. }), "{e}");
    let e = recusa(|tx| {
        tx.inserir(dobradica_aplicada());
        Ok(())
    });
    assert!(matches!(e, Erro::ChaveRepetida { .. }), "{e}");
    // A mesma chave em outro móvel é aceita, e chapa manual não tem chave.
    aceita(|tx| {
        let mut m = movel();
        m.receita = None;
        let outro = tx.inserir(m);
        let mut c = lateral();
        c.usinagens.clear();
        c.movel = outro;
        tx.inserir(c);
        tx.inserir(nicho());
        Ok(())
    });
}

#[test]
fn etiquetas_recursos_cenas_desenhos_e_avisos() {
    let e = recusa(|tx| {
        tx.alterar(id::<Chapa>(PORTA), |c| c.etiquetas.push(id(FALTA)))
            .map(drop)
    });
    referencia_inexistente(&e, "etiquetas[1]");
    let e = recusa(|tx| tx.remover(id::<Etiqueta>(ETIQUETA)).map(drop));
    assert!(matches!(e, Erro::ObjetoReferenciado { .. }), "{e}");
    let e = recusa(|tx| tx.remover(id::<Recurso>(TEXTURA)).map(drop));
    assert!(
        matches!(&e, Erro::ObjetoReferenciado { campo, .. } if campo == "textura"),
        "{e}"
    );
    let e = recusa(|tx| {
        tx.alterar(id::<ObjetoMalha>(OBJ_MALHA), |m| m.recurso = id(FALTA))
            .map(drop)
    });
    referencia_inexistente(&e, "recurso");
    let e = recusa(|tx| {
        tx.alterar(id::<ObjetoMalha>(OBJ_MALHA), |m| m.ambiente = id(FALTA))
            .map(drop)
    });
    referencia_inexistente(&e, "ambiente");
    let e = recusa(|tx| {
        tx.alterar(id::<Cena>(CENA), |c| c.ambiente = Some(id(FALTA)))
            .map(drop)
    });
    referencia_inexistente(&e, "ambiente");
    let e = recusa(|tx| {
        tx.alterar(id::<Cena>(CENA), |c| c.etiquetas_visiveis.push(id(FALTA)))
            .map(drop)
    });
    referencia_inexistente(&e, "etiquetas_visiveis[1]");
    let e = recusa(|tx| {
        tx.alterar(id::<Desenho2D>(PLANTA), |d| {
            d.dono = DonoDesenho::Ambiente {
                ambiente: id(FALTA),
            }
        })
        .map(drop)
    });
    referencia_inexistente(&e, "dono.ambiente");
    let e = recusa(|tx| {
        tx.alterar(id::<AvisoAceito>(AVISO), |a| {
            a.objetos.push(RefObjeto::Movel(id(FALTA)))
        })
        .map(drop)
    });
    referencia_inexistente(&e, "objetos[3]");
    // Remover uma chapa citada num aviso aceito é recusado.
    let e = recusa(|tx| {
        tx.alterar(id::<FerragemAplicada>(DOBRADICA_APLICADA), |f| {
            f.chapas.retain(|c| *c != id(LATERAL))
        })?;
        tx.alterar(id::<Chapa>(LATERAL), |c| c.usinagens.clear())?;
        tx.remover(id::<Chapa>(LATERAL)).map(drop)
    });
    assert!(
        matches!(&e, Erro::ObjetoReferenciado { referenciado_por, .. } if referenciado_por.tabela == NomeTabela::AvisosAceitos),
        "{e}"
    );
}

#[test]
fn material_valida_medidas() {
    let e = recusa(|tx| {
        tx.alterar(id::<Material>(MDF15), |m| {
            if let TipoMaterial::Chapa { refilo, .. } = &mut m.tipo {
                *refilo = mm(-1.0);
            }
        })
        .map(drop)
    });
    assert!(
        matches!(&e, Erro::MedidaNegativa { campo, .. } if campo == "tipo.refilo"),
        "{e}"
    );
    let e = recusa(|tx| {
        tx.alterar(id::<Material>(FITA), |m| {
            if let TipoMaterial::Fita { espessura, .. } = &mut m.tipo {
                *espessura = mm(-1.0);
            }
        })
        .map(drop)
    });
    assert!(matches!(e, Erro::MedidaNegativa { .. }), "{e}");
}

#[test]
fn numeros_decimais_precisam_ser_finitos() {
    let e = recusa(|tx| {
        tx.alterar(id::<Movel>(BALCAO), |m| m.posicao.translacao[0] = f64::NAN)
            .map(drop)
    });
    assert!(
        matches!(&e, Erro::NumeroInvalido { campo, .. } if campo == "posicao"),
        "{e}"
    );
    let e = recusa(|tx| {
        tx.alterar(id::<Chapa>(PORTA), |c| {
            c.posicao.rotacao[1][1] = f64::INFINITY
        })
        .map(drop)
    });
    assert!(matches!(e, Erro::NumeroInvalido { .. }), "{e}");
    let e = recusa(|tx| {
        tx.alterar(id::<Parede>(PAREDE), |p| p.fim.y = f64::NAN)
            .map(drop)
    });
    assert!(matches!(e, Erro::NumeroInvalido { .. }), "{e}");
    let e = recusa(|tx| {
        tx.alterar(id::<Abertura>(JANELA), |a| a.peitoril = f64::NEG_INFINITY)
            .map(drop)
    });
    assert!(matches!(e, Erro::NumeroInvalido { .. }), "{e}");
    let e = recusa(|tx| {
        tx.alterar(id::<Ambiente>(COZINHA), |a| a.pe_direito = f64::NAN)
            .map(drop)
    });
    assert!(matches!(e, Erro::NumeroInvalido { .. }), "{e}");
    let e = recusa(|tx| {
        tx.alterar(id::<Cena>(CENA), |c| c.camera.alvo[2] = f64::NAN)
            .map(drop)
    });
    assert!(matches!(e, Erro::NumeroInvalido { .. }), "{e}");
    let e = recusa(|tx| {
        tx.alterar(id::<ObjetoMalha>(OBJ_MALHA), |m| {
            if let Some(d) = &mut m.dicas {
                d.espessura = f64::NAN;
            }
        })
        .map(drop)
    });
    assert!(matches!(e, Erro::NumeroInvalido { .. }), "{e}");
}

#[test]
fn versao_do_formato() {
    let e = recusa(|tx| {
        tx.alterar_meta(|m| m.versao_formato = 2);
        Ok(())
    });
    assert_eq!(
        e,
        Erro::VersaoDeFormato {
            encontrada: 2,
            esperada: VERSAO_FORMATO
        }
    );
}

#[test]
fn remover_ambiente_e_parede_referenciados_e_recusado() {
    let e = recusa(|tx| tx.remover(id::<Ambiente>(COZINHA)).map(drop));
    assert!(matches!(e, Erro::ObjetoReferenciado { .. }), "{e}");
    let e = recusa(|tx| tx.remover(id::<Parede>(PAREDE)).map(drop));
    assert!(matches!(e, Erro::ObjetoReferenciado { .. }), "{e}");
    let e = recusa(|tx| tx.remover(id::<Material>(MDF18)).map(drop));
    assert!(matches!(e, Erro::ObjetoReferenciado { .. }), "{e}");
    // A mensagem diz quem ainda usa.
    let texto = e.to_string();
    assert!(
        texto.starts_with("não é possível remover material"),
        "{texto}"
    );
    // Remover o que não é usado passa.
    aceita(|tx| tx.remover(id::<Material>(COLA)).map(drop));
    aceita(|tx| {
        alterar_receita(tx, |r| r.padrao.itens.parafuso = None)?;
        tx.remover(id::<ItemFerragem>(PARAFUSO)).map(drop)
    });
}
