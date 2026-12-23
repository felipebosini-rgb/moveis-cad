//! Cada regra de validação tem pelo menos um teste. Toda recusa deixa o projeto intacto.

mod comum;

use comum::*;
use modelo::*;

/// O caminho do campo, nos erros que têm um.
fn campo_do_erro(e: &Erro) -> Option<&str> {
    match e {
        Erro::ReferenciaInexistente { campo, .. }
        | Erro::ObjetoReferenciado { campo, .. }
        | Erro::TipoDeMaterialErrado { campo, .. }
        | Erro::MedidaNegativa { campo, .. }
        | Erro::NumeroInvalido { campo, .. }
        | Erro::MedidaNaoPositiva { campo, .. }
        | Erro::NumeroNegativo { campo, .. }
        | Erro::ForaDaFaixa { campo, .. }
        | Erro::TabelaVazia { campo, .. }
        | Erro::FaixasForaDeOrdem { campo, .. }
        | Erro::UltimaFaixaFechada { campo, .. }
        | Erro::ComprimentosIncoerentes { campo, .. }
        | Erro::MaximoMenorQueMinimo { campo, .. }
        | Erro::RotacaoInvalida { campo, .. }
        | Erro::UsinagemExtraNaoManual { campo, .. }
        | Erro::UsinagemForaDaFerragem { campo, .. } => Some(campo),
        _ => None,
    }
}

/// Roda a alteração no exemplo, confere que foi recusada e que nada mudou.
fn recusa(f: impl FnOnce(&mut Tx<'_>) -> Result<(), Erro>) -> Erro {
    let mut p = exemplo();
    let antes = json(&p);
    let erro = p.transacao("teste", f).expect_err("deveria ser recusada");
    assert_eq!(json(&p), antes, "o projeto mudou depois da recusa");
    // A mensagem diz o campo, quando o erro tem campo.
    let texto = erro.to_string();
    if let Some(campo) = campo_do_erro(&erro) {
        assert!(
            texto.contains(campo),
            "a mensagem não cita {campo}: {texto}"
        );
    }
    erro
}

/// Roda a alteração no exemplo, confere que foi aceita, que mudou o projeto e que o
/// resultado é válido. Devolve o projeto para o teste conferir a mudança.
fn aceita(f: impl FnOnce(&mut Tx<'_>) -> Result<(), Erro>) -> Projeto {
    let mut p = exemplo();
    let ((), r) = p.transacao("teste", f).expect("deveria ser aceita");
    assert!(!r.e_vazio(), "a transação aceita não mudou nada");
    assert_ne!(p, exemplo());
    p.validar().unwrap();
    p
}

/// Confere o erro de medida negativa e o campo.
fn medida_negativa(erro: &Erro, campo_esperado: &str) {
    match erro {
        Erro::MedidaNegativa { campo, .. } => assert_eq!(campo, campo_esperado, "{erro}"),
        outro => panic!("esperava medida negativa em {campo_esperado}: {outro:?}"),
    }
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
            codigo: 0,
            nome: "Sala".into(),
            pe_direito: 2600.0,
            ordem: 2,
            nivel: None,
            etiquetas: vec![],
        });
        tx.alterar(id::<Movel>(BALCAO), |m| m.ambiente = sala)
            .map(drop)
    });
    assert!(
        matches!(e, Erro::ParedeDeOutroAmbiente { movel, parede } if movel == id(BALCAO) && parede == id(PAREDE)),
        "{e}"
    );
    let p = aceita(|tx| {
        tx.alterar(id::<Movel>(BALCAO), |m| m.encostado_em = None)
            .map(drop)
    });
    assert_eq!(p.obter(id::<Movel>(BALCAO)).unwrap().encostado_em, None);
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
    assert!(
        matches!(&e, Erro::TipoDeMaterialErrado { campo, esperado: TipoEsperado::Chapa, .. } if campo == "material"),
        "{e}"
    );
    let e = recusa(|tx| {
        tx.alterar(id::<Chapa>(LATERAL), |c| c.fitas.c1 = Some(id(MDF15)))
            .map(drop)
    });
    assert!(
        matches!(&e, Erro::TipoDeMaterialErrado { campo, esperado: TipoEsperado::Fita, .. } if campo == "fitas.c1"),
        "{e}"
    );
    // Trocar o tipo do material usado também é recusado (o primeiro uso, na receita).
    let e = recusa(|tx| {
        tx.alterar(id::<Material>(FITA), |m| m.tipo = TipoMaterial::Outro)
            .map(drop)
    });
    assert!(
        matches!(&e, Erro::TipoDeMaterialErrado { campo, material, .. } if campo == "receita.trechos[0].caixa.material_fita_caixa" && *material == id(FITA)),
        "{e}"
    );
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
        medida_negativa(&e, campo);
    }
    // Zero e medida muito pequena são assunto da verificação de fabricação.
    let p = aceita(|tx| {
        tx.alterar(id::<Chapa>(LATERAL), |c| {
            c.comprimento = Medida::ZERO;
            c.largura = Medida::de_um(1);
        })
        .map(drop)
    });
    let c = p.obter(id::<Chapa>(LATERAL)).unwrap();
    assert_eq!((c.comprimento, c.largura), (Medida::ZERO, Medida::de_um(1)));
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
    medida_negativa(&e, "usinagens[2].diametro");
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
    medida_negativa(&e, "usinagens[1].profundidade");
    let e = recusa(|tx| {
        tx.alterar(id::<Chapa>(PORTA), |c| {
            c.usinagens.push(Usinagem::Recorte {
                contorno: vec![],
                origem: OrigemUsinagem::Ferragem(id(FALTA)),
                fita: None,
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
    medida_negativa(&e, "afastamento");
    // Quantidade de chapas é assunto da verificação de fabricação (fica só a lateral, que
    // tem o furo da dobradiça).
    let p = aceita(|tx| {
        tx.alterar(id::<FerragemAplicada>(DOBRADICA_APLICADA), |f| {
            f.chapas.retain(|c| *c == id(LATERAL))
        })
        .map(drop)
    });
    assert_eq!(
        p.obter(id::<FerragemAplicada>(DOBRADICA_APLICADA))
            .unwrap()
            .chapas,
        vec![id(LATERAL)]
    );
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
    let e = recusa(|tx| alterar_receita(tx, |r| r.trechos[0].caixa.material_caixa = id(FALTA)));
    referencia_inexistente(&e, "receita.trechos[0].caixa.material_caixa");
    let e = recusa(|tx| alterar_receita(tx, |r| r.trechos[0].caixa.material_fundo = id(FITA)));
    assert!(
        matches!(&e, Erro::TipoDeMaterialErrado { campo, .. } if campo == "receita.trechos[0].caixa.material_fundo"),
        "{e}"
    );
    let e = recusa(|tx| alterar_receita(tx, |r| r.trechos[0].caixa.material_frente = id(COLA)));
    assert!(
        matches!(&e, Erro::TipoDeMaterialErrado { campo, esperado: TipoEsperado::Chapa, .. } if campo == "receita.trechos[0].caixa.material_frente"),
        "{e}"
    );
    let e = recusa(|tx| {
        alterar_receita(tx, |r| {
            r.trechos[0].caixa.material_fita_frente = Some(id(MDF18))
        })
    });
    assert!(
        matches!(&e, Erro::TipoDeMaterialErrado { campo, esperado: TipoEsperado::Fita, .. } if campo == "receita.trechos[0].caixa.material_fita_frente"),
        "{e}"
    );
    let e =
        recusa(|tx| alterar_receita(tx, |r| r.trechos[0].frentes[0].dobradica = Some(id(FALTA))));
    referencia_inexistente(&e, "receita.trechos[0].frentes[0].dobradica");
    let e = recusa(|tx| alterar_receita(tx, |r| r.trechos[0].frentes[0].puxador = Some(id(FALTA))));
    referencia_inexistente(&e, "receita.trechos[0].frentes[0].puxador");
    let e =
        recusa(|tx| alterar_receita(tx, |r| r.padrao.itens.suporte_prateleira = Some(id(FALTA))));
    referencia_inexistente(&e, "receita.padrao.itens.suporte_prateleira");
    let e = recusa(|tx| {
        alterar_receita(tx, |r| {
            if let Conteudo::Dividido { partes, .. } = &mut r.trechos[0].interior.conteudo
                && let Conteudo::Livre(itens) = &mut partes[0].vao.conteudo
                && let Item::Gaveteiro { corredica, .. } = &mut itens[0]
            {
                *corredica = id(FALTA);
            }
        })
    });
    referencia_inexistente(
        &e,
        "receita.trechos[0].interior.partes[0].vao.itens[0].corredica",
    );
    let e = recusa(|tx| {
        alterar_receita(tx, |r| {
            if let Conteudo::Dividido { partes, .. } = &mut r.trechos[0].interior.conteudo
                && let Conteudo::Livre(itens) = &mut partes[0].vao.conteudo
                && let Item::Gaveteiro { puxador, .. } = &mut itens[0]
            {
                *puxador = Some(id(FALTA));
            }
        })
    });
    referencia_inexistente(
        &e,
        "receita.trechos[0].interior.partes[0].vao.itens[0].puxador",
    );
    // Remover um item de catálogo usado pela receita é recusado.
    let e = recusa(|tx| tx.remover(id::<ItemFerragem>(PUXADOR)).map(drop));
    assert!(
        matches!(&e, Erro::ObjetoReferenciado { campo, .. } if campo == "receita.trechos[0].interior.partes[0].vao.itens[0].puxador"),
        "{e}"
    );
}

#[test]
fn receita_medidas_nao_negativas() {
    let e = recusa(|tx| alterar_receita(tx, |r| r.trechos[0].caixa.largura = mm(-1.0)));
    medida_negativa(&e, "receita.trechos[0].caixa.largura");
    let e = recusa(|tx| {
        alterar_receita(tx, |r| {
            r.trechos[0].caixa.tampo = Tampo::Travessas { largura: mm(-80.0) }
        })
    });
    medida_negativa(&e, "receita.trechos[0].caixa.tampo.largura");
    let e = recusa(|tx| {
        alterar_receita(tx, |r| {
            r.trechos[0].caixa.base = Base::Rodape {
                altura: mm(100.0),
                recuo: mm(-5.0),
            }
        })
    });
    medida_negativa(&e, "receita.trechos[0].caixa.base.recuo");
    let e = recusa(|tx| {
        alterar_receita(tx, |r| {
            r.trechos[0].caixa.base = Base::Pes {
                altura: mm(100.0),
                recuo_rodape: mm(-1.0),
            }
        })
    });
    medida_negativa(&e, "receita.trechos[0].caixa.base.recuo_rodape");
    let e = recusa(|tx| {
        alterar_receita(tx, |r| {
            if let Conteudo::Dividido { partes, .. } = &mut r.trechos[0].interior.conteudo {
                partes[0].tamanho = Tamanho::Fixo(mm(-400.0));
            }
        })
    });
    medida_negativa(&e, "receita.trechos[0].interior.partes[0].tamanho");
}

#[test]
fn nos_da_receita_unicos_e_menores_que_o_contador() {
    let e = recusa(|tx| alterar_receita(tx, |r| r.trechos[0].frentes[0].no = 3));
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
    let e = recusa(|tx| alterar_receita(tx, |r| r.trechos[0].frentes[0].cobre = vec![2, 3]));
    assert_eq!(
        e,
        Erro::NoDeVaoInexistente {
            movel: id(BALCAO),
            frente: 5,
            no: 3
        }
    );
    let p = aceita(|tx| alterar_receita(tx, |r| r.proximo_no = 100));
    let m = p.obter(id::<Movel>(BALCAO)).unwrap();
    assert_eq!(m.receita.as_ref().unwrap().proximo_no, 100);
}

/// Segundo trecho mínimo: vão livre vazio com o nó `no`, sem frentes.
fn canto(virada: Lado, passa: Passa) -> Canto {
    Canto {
        virada,
        passa,
        tipo: TipoDeCanto::Cego,
        regua: Medida::ZERO,
    }
}

/// Os cantos de um L e de um U: o número, o trecho que passa e os lados.
#[test]
fn cantos_de_l_e_u_sao_validados() {
    let motivo = |e: Erro| match e {
        Erro::CantoInvalido { motivo, .. } => motivo,
        outro => panic!("erro inesperado: {outro:?}"),
    };
    // Um trecho não leva canto.
    let e =
        recusa(|tx| alterar_receita(tx, |r| r.cantos.push(canto(Lado::Direita, Passa::Primeiro))));
    assert!(motivo(e).contains("não leva canto"));
    // Dois trechos sem canto.
    let e = recusa(|tx| {
        alterar_receita(tx, |r| {
            let t = trecho_vazio(r, 2);
            r.trechos.push(t);
        })
    });
    assert!(motivo(e).contains("precisa de um canto"));
    // U: o do meio tem que passar nos dois.
    let e = recusa(|tx| {
        alterar_receita(tx, |r| {
            for no in 10..12 {
                let t = trecho_vazio(r, no);
                r.trechos.push(t);
            }
            r.cantos = vec![
                canto(Lado::Esquerda, Passa::Primeiro),
                canto(Lado::Direita, Passa::Primeiro),
            ];
            r.proximo_no = 12;
        })
    });
    assert!(motivo(e).contains("passar nos dois"));
    // U: os dois lados iguais.
    let e = recusa(|tx| {
        alterar_receita(tx, |r| {
            for no in 10..12 {
                let t = trecho_vazio(r, no);
                r.trechos.push(t);
            }
            r.cantos = vec![
                canto(Lado::Esquerda, Passa::Segundo),
                canto(Lado::Esquerda, Passa::Primeiro),
            ];
            r.proximo_no = 12;
        })
    });
    assert!(motivo(e).contains("lados diferentes"));
    // Régua fora da faixa.
    let e = recusa(|tx| {
        alterar_receita(tx, |r| {
            let t = trecho_vazio(r, 2);
            r.trechos.push(t);
            r.cantos = vec![Canto {
                regua: Medida::de_mm(301.0).unwrap(),
                ..canto(Lado::Direita, Passa::Primeiro)
            }];
            r.proximo_no = 3;
        })
    });
    assert!(motivo(e).contains("régua"));
}

fn trecho_vazio(r: &Receita, no: u32) -> Trecho {
    Trecho {
        acabamentos: Default::default(),
        caixa: r.trechos[0].caixa.clone(),
        interior: Vao {
            no,
            conteudo: Conteudo::Livre(Vec::new()),
        },
        frentes: Vec::new(),
    }
}

#[test]
fn receita_de_1_a_3_trechos() {
    let e = recusa(|tx| alterar_receita(tx, |r| r.trechos.clear()));
    assert_eq!(e, Erro::SemTrechos { movel: id(BALCAO) });
    assert!(e.to_string().contains("nenhum trecho"));

    let e = recusa(|tx| {
        alterar_receita(tx, |r| {
            for no in 10..13 {
                let t = trecho_vazio(r, no);
                r.trechos.push(t);
            }
            r.cantos = vec![canto(Lado::Esquerda, Passa::Segundo); 3];
            r.proximo_no = 13;
        })
    });
    assert_eq!(
        e,
        Erro::TrechosDemais {
            movel: id(BALCAO),
            quantidade: 4,
            maximo: TRECHOS_MAXIMOS
        }
    );

    let p = aceita(|tx| {
        alterar_receita(tx, |r| {
            for no in 10..12 {
                let t = trecho_vazio(r, no);
                r.trechos.push(t);
            }
            r.cantos = vec![
                canto(Lado::Esquerda, Passa::Segundo),
                canto(Lado::Direita, Passa::Primeiro),
            ];
            r.proximo_no = 12;
        })
    });
    let r = p
        .obter(id::<Movel>(BALCAO))
        .unwrap()
        .receita
        .clone()
        .unwrap();
    assert_eq!(r.trechos.len(), 3);
    assert_eq!(r.nos().len(), r.trechos[0].nos().len() + 2);
    assert_eq!(r.trecho_do_no(11), Some(2));
    assert_eq!(r.trecho_do_no(3), Some(0));
    assert_eq!(r.trecho_do_no(99), None);
    assert!(r.nos_de_vao().contains(&10));
}

#[test]
fn nos_unicos_no_movel_inteiro_e_frente_so_cobre_vao_do_proprio_trecho() {
    // Nó repetido entre trechos.
    let e = recusa(|tx| {
        alterar_receita(tx, |r| {
            let t = trecho_vazio(r, 2);
            r.trechos.push(t);
            r.cantos.push(canto(Lado::Direita, Passa::Primeiro));
        })
    });
    assert_eq!(
        e,
        Erro::NoRepetido {
            movel: id(BALCAO),
            no: 2
        }
    );
    // Frente do trecho A cobrindo o vão do trecho B.
    let e = recusa(|tx| {
        alterar_receita(tx, |r| {
            let t = trecho_vazio(r, 10);
            r.trechos.push(t);
            r.cantos.push(canto(Lado::Direita, Passa::Primeiro));
            r.proximo_no = 11;
            r.trechos[0].frentes[0].cobre = vec![2, 10];
        })
    });
    assert_eq!(
        e,
        Erro::FrenteCobreVaoDeOutroTrecho {
            movel: id(BALCAO),
            frente: 5,
            no: 10,
            trecho: 0
        }
    );
    assert!(e.to_string().contains("trecho A"));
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
    referencia_inexistente(&e, &format!("ajustes[{n}].mudanca.fita"));
    let e = recusa(com_ajuste(ferragem.clone(), Mudanca::TrocarItem(id(FALTA))));
    referencia_inexistente(&e, &format!("ajustes[{n}].mudanca"));
    let e = recusa(com_ajuste(
        porta.clone(),
        Mudanca::Medida {
            campo: Campo::Largura,
            valor: Valor::Fixar(mm(-1.0)),
        },
    ));
    medida_negativa(&e, &format!("ajustes[{n}].mudanca.valor"));
    let e = recusa(com_ajuste(
        porta.clone(),
        Mudanca::UsinagemExtra(Usinagem::Furo {
            face: Face::Principal,
            x: mm(1.0),
            y: mm(1.0),
            diametro: mm(-5.0),
            profundidade: mm(1.0),
            passante: false,
            escareado: false,
            origem: OrigemUsinagem::Manual,
        }),
    ));
    medida_negativa(&e, &format!("ajustes[{n}].mudanca.diametro"));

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
                fita: None,
            }),
        ),
    ] {
        let e = recusa(com_ajuste(alvo, mudanca));
        assert!(
            matches!(e, Erro::AjusteIncompativel { indice, movel, .. } if indice == n && movel == id(BALCAO)),
            "{e}"
        );
    }

    // Ajuste órfão (chave que a receita não gera) é aceito.
    let p = aceita(com_ajuste(
        Alvo::Chapa(Chave::nova(99, Papel::Base, 0)),
        Mudanca::Suprimir,
    ));
    assert_eq!(p.obter(id::<Movel>(BALCAO)).unwrap().ajustes.len(), n + 1);
    // Ajustes em móvel livre também são guardados (as peças geradas viram manuais).
    let p = aceita(|tx| {
        tx.alterar(id::<Movel>(BALCAO), |m| m.receita = None)?;
        tornar_manuais(tx)
    });
    let m = p.obter(id::<Movel>(BALCAO)).unwrap();
    assert!(m.receita.is_none());
    assert_eq!(m.ajustes, ajustes());
}

/// Passa as chapas e a ferragem geradas do balcão para manuais.
fn tornar_manuais(tx: &mut Tx<'_>) -> Result<(), Erro> {
    for c in [LATERAL, PORTA] {
        tx.alterar(id::<Chapa>(c), |c| c.origem = Origem::Manual)?;
    }
    tx.alterar(id::<FerragemAplicada>(DOBRADICA_APLICADA), |f| {
        f.origem = Origem::Manual
    })
}

#[test]
fn chave_gerada_unica_por_movel() {
    let e = recusa(|tx| {
        let mut c = lateral();
        c.usinagens.clear();
        tx.inserir(c);
        Ok(())
    });
    assert!(
        matches!(&e, Erro::ChaveRepetida { movel, chave: Alvo::Chapa(k), .. } if *movel == id(BALCAO) && k.papel == Papel::LateralEsquerda),
        "{e}"
    );
    let e = recusa(|tx| {
        tx.inserir(dobradica_aplicada());
        Ok(())
    });
    assert!(
        matches!(&e, Erro::ChaveRepetida { chave: Alvo::Ferragem(k), .. } if *k == chave_dobradica()),
        "{e}"
    );
    // A mesma chave em outro móvel (com receita) é aceita, e chapa manual não tem chave.
    let p = aceita(|tx| {
        let outro = tx.inserir(movel());
        let mut c = lateral();
        c.usinagens.clear();
        c.movel = outro;
        tx.inserir(c);
        tx.inserir(nicho());
        Ok(())
    });
    assert_eq!(p.chapas().len(), 5);
}

#[test]
fn etiquetas_recursos_cenas_desenhos_e_avisos() {
    let e = recusa(|tx| {
        tx.alterar(id::<Chapa>(PORTA), |c| c.etiquetas.push(id(FALTA)))
            .map(drop)
    });
    referencia_inexistente(&e, "etiquetas[1]");
    let e = recusa(|tx| tx.remover(id::<Etiqueta>(ETIQUETA)).map(drop));
    assert!(
        matches!(&e, Erro::ObjetoReferenciado { referenciado_por, campo, .. } if referenciado_por.tabela == NomeTabela::Niveis && campo == "etiquetas[0]"),
        "{e}"
    );
    let e = recusa(|tx| {
        tx.alterar(id::<Ambiente>(COZINHA), |a| a.etiquetas.push(id(FALTA)))
            .map(drop)
    });
    referencia_inexistente(&e, "etiquetas[1]");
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
    medida_negativa(&e, "tipo.refilo");
    let e = recusa(|tx| {
        tx.alterar(id::<Material>(FITA), |m| {
            if let TipoMaterial::Fita { espessura, .. } = &mut m.tipo {
                *espessura = mm(-1.0);
            }
        })
        .map(drop)
    });
    medida_negativa(&e, "tipo.espessura");
}

/// Confere o erro de número inválido e o campo.
fn numero_invalido(erro: &Erro, campo_esperado: &str) {
    match erro {
        Erro::NumeroInvalido { campo, .. } => assert_eq!(campo, campo_esperado, "{erro}"),
        outro => panic!("esperava número inválido em {campo_esperado}: {outro:?}"),
    }
}

#[test]
fn numeros_decimais_precisam_ser_finitos() {
    let e = recusa(|tx| {
        tx.alterar(id::<Movel>(BALCAO), |m| m.posicao.translacao[0] = f64::NAN)
            .map(drop)
    });
    numero_invalido(&e, "posicao");
    let e = recusa(|tx| {
        tx.alterar(id::<Chapa>(PORTA), |c| {
            c.posicao.rotacao[1][1] = f64::INFINITY
        })
        .map(drop)
    });
    numero_invalido(&e, "posicao");
    let e = recusa(|tx| {
        tx.alterar(id::<Parede>(PAREDE), |p| p.fim.y = f64::NAN)
            .map(drop)
    });
    numero_invalido(&e, "fim");
    let e = recusa(|tx| {
        tx.alterar(id::<Abertura>(JANELA), |a| a.peitoril = f64::NEG_INFINITY)
            .map(drop)
    });
    numero_invalido(&e, "peitoril");
    let e = recusa(|tx| {
        tx.alterar(id::<Ambiente>(COZINHA), |a| a.pe_direito = f64::NAN)
            .map(drop)
    });
    numero_invalido(&e, "pe_direito");
    let e = recusa(|tx| {
        tx.alterar(id::<Cena>(CENA), |c| c.camera.alvo[2] = f64::NAN)
            .map(drop)
    });
    numero_invalido(&e, "camera.alvo");
    let e = recusa(|tx| {
        tx.alterar(id::<ObjetoMalha>(OBJ_MALHA), |m| {
            if let Some(d) = &mut m.dicas {
                d.espessura = f64::NAN;
            }
        })
        .map(drop)
    });
    numero_invalido(&e, "dicas.espessura");
}

/// Altera a aparência do material MDF15 (criando-a quando falta).
fn com_aparencia(tx: &mut Tx<'_>, f: impl FnOnce(&mut AparenciaMaterial)) -> Result<(), Erro> {
    tx.alterar(id::<Material>(MDF15), |m| {
        f(m.aparencia.get_or_insert_with(AparenciaMaterial::default))
    })
    .map(drop)
}

/// O arquivo gravado precisa abrir de novo e dar o mesmo projeto.
fn grava_e_abre_igual(p: &Projeto) {
    let texto = json(p);
    let lido: Projeto = serde_json::from_str(&texto).expect("o arquivo gravado não abre");
    assert_eq!(&lido, p);
}

/// O2: a aparência do material precisa ter números finitos, tamanhos maiores que zero e fatores
/// entre 0 e 1. Um `NaN` aceito viraria `null` no JSON e o arquivo não abriria mais.
#[test]
fn aparencia_do_material_recusa_numero_ruim() {
    // Número não finito em qualquer campo.
    for ruim in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let e = recusa(|tx| com_aparencia(tx, |a| a.tamanho_mm = Some([ruim, 1000.0])));
        numero_invalido(&e, "aparencia.tamanho_mm[0]");
        let e = recusa(|tx| com_aparencia(tx, |a| a.tamanho_mm = Some([1000.0, ruim])));
        numero_invalido(&e, "aparencia.tamanho_mm[1]");
        for (campo, poe) in [
            ("aparencia.rugosidade", 0),
            ("aparencia.metalico", 1),
            ("aparencia.transparencia", 2),
            ("aparencia.reflexo", 3),
        ] {
            let e = recusa(|tx| {
                com_aparencia(tx, |a| match poe {
                    0 => a.rugosidade = Some(ruim),
                    1 => a.metalico = Some(ruim),
                    2 => a.transparencia = Some(ruim),
                    _ => a.reflexo = Some(ruim),
                })
            });
            numero_invalido(&e, campo);
        }
        let e = recusa(|tx| {
            com_aparencia(tx, |a| {
                a.padrao = Some(PadraoMaterial::Madeira {
                    cor_clara: [200, 160, 110],
                    cor_escura: [120, 80, 40],
                    espacamento_mm: ruim,
                    semente: 0,
                })
            })
        });
        numero_invalido(&e, "aparencia.padrao.espacamento_mm");
    }
    // Tamanhos zero, negativos ou absurdos; fatores fora de 0..=1.
    for ruim in [0.0, -5.0, 1.0e-9, 1.0e12] {
        let e = recusa(|tx| com_aparencia(tx, |a| a.tamanho_mm = Some([ruim, 1000.0])));
        assert!(
            matches!(&e, Erro::ForaDaFaixa { campo, .. } if campo == "aparencia.tamanho_mm[0]"),
            "{ruim:e}: {e}"
        );
    }
    for ruim in [-0.1, 1.0001, 7.0] {
        let e = recusa(|tx| com_aparencia(tx, |a| a.transparencia = Some(ruim)));
        assert!(
            matches!(&e, Erro::ForaDaFaixa { campo, .. } if campo == "aparencia.transparencia"),
            "{ruim}: {e}"
        );
    }
    // Cada padrão confere as suas medidas.
    let padroes = [
        (
            "aparencia.padrao.grao_mm",
            PadraoMaterial::Pedra {
                cor_base: [90, 90, 90],
                cor_clara: [200, 200, 200],
                cor_escura: [20, 20, 20],
                grao_mm: 0.0,
                semente: 0,
            },
        ),
        (
            "aparencia.padrao.peca_mm[1]",
            PadraoMaterial::Azulejo {
                cor_peca: [240, 240, 240],
                cor_rejunte: [150, 150, 150],
                peca_mm: [300.0, -1.0],
                rejunte_mm: 3.0,
                semente: 0,
            },
        ),
        (
            "aparencia.padrao.rejunte_mm",
            PadraoMaterial::Azulejo {
                cor_peca: [240, 240, 240],
                cor_rejunte: [150, 150, 150],
                peca_mm: [300.0, 600.0],
                rejunte_mm: f64::NAN,
                semente: 0,
            },
        ),
        (
            "aparencia.padrao.junta_mm",
            PadraoMaterial::Piso {
                cor: [180, 170, 160],
                cor_junta: [120, 120, 120],
                peca_mm: [600.0, 600.0],
                junta_mm: -2.0,
                semente: 0,
            },
        ),
    ];
    for (campo, padrao) in padroes {
        let e = recusa(|tx| com_aparencia(tx, |a| a.padrao = Some(padrao)));
        assert_eq!(campo_do_erro(&e), Some(campo), "{e}");
    }
}

#[test]
fn aparencia_do_material_valida_aceita_e_grava_um_arquivo_que_abre() {
    let p = aceita(|tx| {
        com_aparencia(tx, |a| {
            a.padrao = Some(PadraoMaterial::Azulejo {
                cor_peca: [240, 240, 240],
                cor_rejunte: [150, 150, 150],
                peca_mm: [214.0, 108.0],
                rejunte_mm: 2.0,
                semente: 3,
            });
            a.tamanho_mm = Some([2750.0, 1850.0]);
            a.rugosidade = Some(0.0);
            a.metalico = Some(1.0);
            a.transparencia = Some(0.5);
            a.reflexo = Some(0.25);
        })
    });
    let m = p
        .materiais()
        .obter(id::<Material>(MDF15))
        .expect("material");
    assert!(m.aparencia.is_some());
    grava_e_abre_igual(&p);
}

/// Origem do acervo: licença só CC0-1.0 ou Apache-2.0, revisão 1 ou mais, id não vazio.
#[test]
fn origem_do_acervo_recusa_licenca_revisao_e_id_ruins() {
    let origem = |id: &str, revisao: u32, licenca: &str| OrigemAcervo {
        id: id.into(),
        revisao,
        licenca: licenca.into(),
    };
    let e = recusa(|tx| {
        com_aparencia(tx, |a| {
            a.acervo = Some(origem("ambientcg/Wood049", 1, "CC-BY-4.0"))
        })
    });
    assert!(
        matches!(&e, Erro::TextoInvalido { campo, .. } if campo == "aparencia.acervo.licenca"),
        "{e}"
    );
    let e = recusa(|tx| {
        com_aparencia(tx, |a| {
            a.acervo = Some(origem("ambientcg/Wood049", 0, "CC0-1.0"))
        })
    });
    assert!(
        matches!(&e, Erro::ForaDaFaixa { campo, .. } if campo == "aparencia.acervo.revisao"),
        "{e}"
    );
    let e = recusa(|tx| com_aparencia(tx, |a| a.acervo = Some(origem("", 1, "CC0-1.0"))));
    assert!(
        matches!(&e, Erro::TextoInvalido { campo, .. } if campo == "aparencia.acervo.id"),
        "{e}"
    );
    let longo = "a".repeat(101);
    let e = recusa(|tx| com_aparencia(tx, |a| a.acervo = Some(origem(&longo, 1, "CC0-1.0"))));
    assert!(
        matches!(&e, Erro::TextoInvalido { campo, .. } if campo == "aparencia.acervo.id"),
        "{e}"
    );
    // As duas licenças do acervo são aceitas.
    for licenca in ["CC0-1.0", "Apache-2.0"] {
        aceita(|tx| {
            com_aparencia(tx, |a| {
                a.acervo = Some(origem("ambientcg/Wood049", 1, licenca))
            })
        });
    }
}

/// Mapas de relevo e rugosidade citam recursos do projeto: a referência é conferida como a textura,
/// e o recurso tem de ser imagem (png, jpg ou jpeg).
#[test]
fn mapas_do_material_conferem_referencia_e_extensao() {
    let mapas = |relevo: Option<u128>, rugosidade: Option<u128>| MapasMaterial {
        relevo: relevo.map(id::<Recurso>),
        rugosidade: rugosidade.map(id::<Recurso>),
    };
    // Recurso inexistente no relevo e na rugosidade.
    let e = recusa(|tx| com_aparencia(tx, |a| a.mapas = Some(mapas(Some(FALTA), None))));
    referencia_inexistente(&e, "aparencia.mapas.relevo");
    let e = recusa(|tx| com_aparencia(tx, |a| a.mapas = Some(mapas(None, Some(FALTA)))));
    referencia_inexistente(&e, "aparencia.mapas.rugosidade");
    // Recurso que é modelo 3D (glb), não imagem.
    let e = recusa(|tx| com_aparencia(tx, |a| a.mapas = Some(mapas(Some(MALHA_GLB), None))));
    assert!(
        matches!(&e, Erro::RecursoNaoEImagem { campo, extensao, .. } if campo == "aparencia.mapas.relevo" && extensao == "glb"),
        "{e}"
    );
    // A cor do material (textura) também não pode ser um glb.
    let e = recusa(|tx| {
        tx.alterar(id::<Material>(MDF15), |m| m.textura = Some(id(MALHA_GLB)))
            .map(drop)
    });
    assert!(
        matches!(&e, Erro::RecursoNaoEImagem { campo, .. } if campo == "textura"),
        "{e}"
    );
    // Relevo e rugosidade como png (e jpg/jpeg valem igual): aceitos e o arquivo abre de novo.
    let p = aceita(|tx| {
        com_aparencia(tx, |a| {
            a.acervo = Some(origem_de_teste());
            a.mapas = Some(mapas(Some(TEXTURA), Some(TEXTURA)));
        })
    });
    let m = p
        .materiais()
        .obter(id::<Material>(MDF15))
        .expect("material");
    assert_eq!(
        m.aparencia.as_ref().and_then(|a| a.mapas.clone()),
        Some(mapas(Some(TEXTURA), Some(TEXTURA)))
    );
    grava_e_abre_igual(&p);
}

/// A origem de teste: um item CC0 da revisão 2.
fn origem_de_teste() -> OrigemAcervo {
    OrigemAcervo {
        id: "ambientcg/Wood049".into(),
        revisao: 2,
        licenca: "CC0-1.0".into(),
    }
}

/// Confere o erro de medida de obra negativa, o objeto e o campo.
fn numero_negativo(erro: &Erro, objeto_esperado: IdQualquer, campo_esperado: &str) {
    match erro {
        Erro::NumeroNegativo { objeto, campo, .. } => {
            assert_eq!(*objeto, objeto_esperado, "{erro}");
            assert_eq!(campo, campo_esperado, "{erro}");
        }
        outro => panic!("esperava número negativo em {campo_esperado}: {outro:?}"),
    }
}

#[test]
fn medidas_de_obra_nao_negativas() {
    let parede = IdQualquer::de(id::<Parede>(PAREDE));
    let janela = IdQualquer::de(id::<Abertura>(JANELA));
    let e = recusa(|tx| tx.alterar(id::<Parede>(PAREDE), |p| p.espessura = -150.0));
    numero_negativo(&e, parede, "espessura");
    let e = recusa(|tx| tx.alterar(id::<Parede>(PAREDE), |p| p.altura = -1.0));
    numero_negativo(&e, parede, "altura");
    for campo in ["posicao", "largura", "altura", "peitoril"] {
        let e = recusa(|tx| {
            tx.alterar(id::<Abertura>(JANELA), |a| match campo {
                "posicao" => a.posicao = -1.0,
                "largura" => a.largura = -1000.0,
                "altura" => a.altura = -0.5,
                _ => a.peitoril = -1.0,
            })
        });
        numero_negativo(&e, janela, campo);
    }
    // M1 (revisão 2 do PR 8): posição negativa por fração de milímetro é recusada com mensagem, não
    // cortada em silêncio. Com -0,3 mm a abertura começaria antes da parede; a cena não recebe esse caso.
    let e = recusa(|tx| tx.alterar(id::<Abertura>(JANELA), |a| a.posicao = -0.3));
    numero_negativo(&e, janela, "posicao");
    let e = recusa(|tx| tx.alterar(id::<Ambiente>(COZINHA), |a| a.pe_direito = -2600.0));
    numero_negativo(&e, IdQualquer::de(id::<Ambiente>(COZINHA)), "pe_direito");
    let e = recusa(|tx| {
        tx.alterar(id::<ObjetoMalha>(OBJ_MALHA), |m| {
            if let Some(d) = &mut m.dicas {
                d.comprimento = -700.0;
            }
        })
    });
    numero_negativo(
        &e,
        IdQualquer::de(id::<ObjetoMalha>(OBJ_MALHA)),
        "dicas.comprimento",
    );
    // Zero passa (porta sem peitoril, parede de espessura desconhecida); coordenadas da
    // planta podem ser negativas.
    let p = aceita(|tx| {
        tx.alterar(id::<Parede>(PAREDE), |p| {
            p.espessura = 0.0;
            p.inicio = PontoPlanta::novo(-500.0, -20.0);
        })?;
        tx.alterar(id::<Abertura>(JANELA), |a| a.peitoril = 0.0)
    });
    assert_eq!(p.obter(id::<Parede>(PAREDE)).unwrap().espessura, 0.0);
    assert_eq!(p.obter(id::<Abertura>(JANELA)).unwrap().peitoril, 0.0);
}

#[test]
fn rotacao_precisa_ser_rotacao_de_verdade() {
    let rotacao = |objeto: IdQualquer, e: &Erro| match e {
        Erro::RotacaoInvalida { objeto: o, campo } => {
            assert_eq!(*o, objeto, "{e}");
            assert_eq!(campo, "posicao.rotacao", "{e}");
        }
        outro => panic!("esperava rotação inválida: {outro:?}"),
    };
    // Escala.
    let e = recusa(|tx| {
        tx.alterar(id::<Movel>(BALCAO), |m| {
            m.posicao.rotacao = [[2.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 5.0]];
        })
    });
    rotacao(IdQualquer::de(id::<Movel>(BALCAO)), &e);
    // Espelho (ortonormal, determinante −1).
    let e = recusa(|tx| tx.alterar(id::<Chapa>(PORTA), |c| c.posicao.rotacao[2][2] = -1.0));
    rotacao(IdQualquer::de(id::<Chapa>(PORTA)), &e);
    // Cisalhamento acima da tolerância.
    let e = recusa(|tx| {
        tx.alterar(id::<ObjetoMalha>(OBJ_MALHA), |m| {
            m.posicao.rotacao[0][1] = 1e-4
        })
    });
    rotacao(IdQualquer::de(id::<ObjetoMalha>(OBJ_MALHA)), &e);
    // Rotação qualquer e erro dentro da tolerância passam.
    let p = aceita(|tx| {
        tx.alterar(id::<Movel>(BALCAO), |m| {
            m.posicao = Transformacao::rotacao_z(37.5).compor(&Transformacao::rotacao_z(11.0));
        })?;
        tx.alterar(id::<Chapa>(PORTA), |c| {
            c.posicao.rotacao[0][1] = TOLERANCIA_ROTACAO / 10.0
        })
    });
    assert!(p.obter(id::<Movel>(BALCAO)).unwrap().posicao.e_rotacao());
}

#[test]
fn usinagem_extra_precisa_ser_manual() {
    let n = ajustes().len();
    for origem in [
        OrigemUsinagem::Receita,
        OrigemUsinagem::Ferragem(id(DOBRADICA_APLICADA)),
    ] {
        let e = recusa(|tx| {
            tx.alterar(id::<Movel>(BALCAO), |m| {
                m.ajustes.push(Ajuste {
                    alvo: Alvo::Chapa(chave_porta()),
                    mudanca: Mudanca::UsinagemExtra(Usinagem::Recorte {
                        contorno: vec![],
                        origem,
                        fita: None,
                    }),
                })
            })
        });
        assert_eq!(
            e,
            Erro::UsinagemExtraNaoManual {
                objeto: IdQualquer::de(id::<Movel>(BALCAO)),
                campo: format!("ajustes[{n}].mudanca.origem"),
            }
        );
    }
}

#[test]
fn chapa_e_ferragem_geradas_so_em_movel_com_receita() {
    // Tirar a receita com peças geradas no móvel.
    let e = recusa(|tx| tx.alterar(id::<Movel>(BALCAO), |m| m.receita = None));
    assert_eq!(
        e,
        Erro::GeradaEmMovelLivre {
            objeto: IdQualquer::de(id::<Chapa>(LATERAL)),
            movel: id(BALCAO),
        }
    );
    // Chapas já manuais, a ferragem ainda gerada.
    let e = recusa(|tx| {
        tx.alterar(id::<Movel>(BALCAO), |m| m.receita = None)?;
        for c in [LATERAL, PORTA] {
            tx.alterar(id::<Chapa>(c), |c| c.origem = Origem::Manual)?;
        }
        Ok(())
    });
    assert_eq!(
        e,
        Erro::GeradaEmMovelLivre {
            objeto: IdQualquer::de(id::<FerragemAplicada>(DOBRADICA_APLICADA)),
            movel: id(BALCAO),
        }
    );
    // Chapa gerada inserida em móvel livre.
    let e = recusa(|tx| {
        let mut m = movel();
        m.receita = None;
        tx.inserir_com_id(id(700), m)?;
        let mut c = porta();
        c.movel = id(700);
        tx.inserir_com_id(id(701), c)
    });
    assert_eq!(
        e,
        Erro::GeradaEmMovelLivre {
            objeto: IdQualquer::de(id::<Chapa>(701)),
            movel: id(700),
        }
    );
}

#[test]
fn usinagem_de_ferragem_so_nas_chapas_que_ela_une() {
    let e = recusa(|tx| {
        tx.alterar(id::<Chapa>(NICHO), |c| {
            c.usinagens.push(Usinagem::Furo {
                face: Face::Principal,
                x: mm(1.0),
                y: mm(1.0),
                diametro: mm(5.0),
                profundidade: mm(1.0),
                passante: false,
                escareado: false,
                origem: OrigemUsinagem::Ferragem(id(DOBRADICA_APLICADA)),
            })
        })
    });
    assert_eq!(
        e,
        Erro::UsinagemForaDaFerragem {
            objeto: IdQualquer::de(id::<Chapa>(NICHO)),
            campo: "usinagens[1].origem".into(),
            ferragem: id(DOBRADICA_APLICADA),
        }
    );
    // Tirar da ferragem a chapa que tem o furo dela também é recusado.
    let e = recusa(|tx| {
        tx.alterar(id::<FerragemAplicada>(DOBRADICA_APLICADA), |f| {
            f.chapas.retain(|c| *c != id(LATERAL))
        })
    });
    assert_eq!(
        e,
        Erro::UsinagemForaDaFerragem {
            objeto: IdQualquer::de(id::<Chapa>(LATERAL)),
            campo: "usinagens[0].origem".into(),
            ferragem: id(DOBRADICA_APLICADA),
        }
    );
}

#[test]
fn recurso_com_conteudo_repetido_e_recusado() {
    let e = recusa(|tx| {
        let mut r = tx.obter(id::<Recurso>(TEXTURA)).unwrap().clone();
        r.nome_original = "outro nome.png".into();
        tx.inserir_com_id(id(FALTA), r)
    });
    assert_eq!(
        e,
        Erro::RecursoRepetido {
            objeto: IdQualquer::de(id::<Recurso>(FALTA)),
            igual_a: id(TEXTURA),
        }
    );
}

/// Altera a regra do item de ferragem dado.
fn alterar_regra(
    item: u128,
    f: impl FnOnce(&mut RegraFuracao) + 'static,
) -> impl FnOnce(&mut Tx<'_>) -> Result<(), Erro> {
    move |tx| tx.alterar(id::<ItemFerragem>(item), |i| f(&mut i.regra))
}

/// Confere o erro de uma regra de furação: o tipo (pelo nome), o item e o campo.
fn erro_de_regra(e: &Erro, item: u128, tipo: &str, campo_esperado: &str) {
    let objeto = IdQualquer::de(id::<ItemFerragem>(item));
    let (nome, o, campo) = match e {
        Erro::MedidaNegativa { objeto, campo, .. } => ("negativa", objeto, campo),
        Erro::MedidaNaoPositiva { objeto, campo, .. } => ("nao_positiva", objeto, campo),
        Erro::TabelaVazia { objeto, campo } => ("vazia", objeto, campo),
        Erro::FaixasForaDeOrdem { objeto, campo } => ("fora_de_ordem", objeto, campo),
        Erro::UltimaFaixaFechada { objeto, campo } => ("fechada", objeto, campo),
        Erro::ComprimentosIncoerentes { objeto, campo } => ("comprimentos", objeto, campo),
        outro => panic!("erro inesperado: {outro:?}"),
    };
    assert_eq!(
        (nome, *o, campo.as_str()),
        (tipo, objeto, campo_esperado),
        "{e}"
    );
}

fn faixa(ate: Option<f64>, quantidade: u8) -> FaixaQuantidade {
    FaixaQuantidade {
        ate: ate.map(mm),
        quantidade,
    }
}

#[test]
fn regras_de_furacao_passos_e_diametros_positivos() {
    let e = recusa(alterar_regra(SUPORTE, |r| {
        if let RegraFuracao::SuportePrateleira(s) = r {
            s.passo = Medida::ZERO;
        }
    }));
    erro_de_regra(&e, SUPORTE, "nao_positiva", "regra.passo");
    let e = recusa(alterar_regra(SUPORTE, |r| {
        if let RegraFuracao::SuportePrateleira(s) = r {
            s.diametro = mm(-5.0);
        }
    }));
    erro_de_regra(&e, SUPORTE, "nao_positiva", "regra.diametro");
    let e = recusa(alterar_regra(SUPORTE, |r| {
        if let RegraFuracao::SuportePrateleira(s) = r {
            s.queda = mm(-3.0);
        }
    }));
    erro_de_regra(&e, SUPORTE, "negativa", "regra.queda");
    let e = recusa(alterar_regra(MINIFIX, |r| {
        if let RegraFuracao::Minifix(m) = r {
            m.diametro_tambor = Medida::ZERO;
        }
    }));
    erro_de_regra(&e, MINIFIX, "nao_positiva", "regra.diametro_tambor");
    let e = recusa(alterar_regra(CAVILHA, |r| {
        if let RegraFuracao::Cavilha(c) = r {
            c.diametro = Medida::ZERO;
        }
    }));
    erro_de_regra(&e, CAVILHA, "nao_positiva", "regra.diametro");
    let e = recusa(alterar_regra(PARAFUSO, |r| {
        if let RegraFuracao::ParafusoMontagem(p) = r {
            p.diametro_guia = mm(-1.0);
        }
    }));
    erro_de_regra(&e, PARAFUSO, "nao_positiva", "regra.diametro_guia");
    let e = recusa(alterar_regra(PUXADOR, |r| {
        if let RegraFuracao::Puxador(p) = r {
            p.diametro = Medida::ZERO;
        }
    }));
    erro_de_regra(&e, PUXADOR, "nao_positiva", "regra.diametro");
    let e = recusa(alterar_regra(CORREDICA, |r| {
        if let RegraFuracao::CorredicaTelescopica(c) = r {
            c.distancia_entre_furos = Medida::ZERO;
        }
    }));
    erro_de_regra(&e, CORREDICA, "nao_positiva", "regra.distancia_entre_furos");
    // Puxador de um furo só (entre-furos zero) é aceito.
    let p = aceita(alterar_regra(PUXADOR, |r| {
        if let RegraFuracao::Puxador(p) = r {
            p.entre_furos = Medida::ZERO;
        }
    }));
    assert!(matches!(
        p.obter(id::<ItemFerragem>(PUXADOR)).unwrap().regra,
        RegraFuracao::Puxador(RegraPuxador {
            entre_furos: Medida::ZERO,
            ..
        })
    ));
}

#[test]
fn regras_de_furacao_profundidades_nao_negativas() {
    let e = recusa(alterar_regra(DOBRADICA, |r| {
        if let RegraFuracao::DobradicaCaneco(d) = r {
            d.profundidade_caneco = mm(-12.5);
        }
    }));
    erro_de_regra(&e, DOBRADICA, "negativa", "regra.profundidade_caneco");
    let e = recusa(alterar_regra(MINIFIX, |r| {
        if let RegraFuracao::Minifix(m) = r {
            m.profundidade_tambor[1].profundidade = mm(-1.0);
        }
    }));
    erro_de_regra(
        &e,
        MINIFIX,
        "negativa",
        "regra.profundidade_tambor[1].profundidade",
    );
    let e = recusa(alterar_regra(CORREDICA, |r| {
        if let RegraFuracao::CorredicaTelescopica(c) = r {
            c.altura_linha_furos = mm(-22.5);
        }
    }));
    erro_de_regra(&e, CORREDICA, "negativa", "regra.altura_linha_furos");
}

#[test]
fn tabelas_de_quantidade_nao_vazias_em_ordem_e_abertas() {
    let e = recusa(alterar_regra(MINIFIX, |r| {
        if let RegraFuracao::Minifix(m) = r {
            m.quantidade = TabelaQuantidade(vec![]);
        }
    }));
    erro_de_regra(&e, MINIFIX, "vazia", "regra.quantidade");
    let e = recusa(alterar_regra(MINIFIX, |r| {
        if let RegraFuracao::Minifix(m) = r {
            m.profundidade_tambor.clear();
        }
    }));
    erro_de_regra(&e, MINIFIX, "vazia", "regra.profundidade_tambor");
    let e = recusa(alterar_regra(MINIFIX, |r| {
        if let RegraFuracao::Minifix(m) = r {
            m.profundidade_tambor.reverse();
        }
    }));
    erro_de_regra(
        &e,
        MINIFIX,
        "fora_de_ordem",
        "regra.profundidade_tambor[1].espessura_minima",
    );
    let e = recusa(alterar_regra(DOBRADICA, |r| {
        if let RegraFuracao::DobradicaCaneco(d) = r {
            d.quantidade = TabelaQuantidade(vec![
                faixa(Some(900.0), 2),
                faixa(Some(900.0), 3),
                faixa(None, 4),
            ]);
        }
    }));
    erro_de_regra(&e, DOBRADICA, "fora_de_ordem", "regra.quantidade[1].ate");
    // Faixa depois de uma faixa aberta nunca seria usada.
    let e = recusa(alterar_regra(DOBRADICA, |r| {
        if let RegraFuracao::DobradicaCaneco(d) = r {
            d.quantidade =
                TabelaQuantidade(vec![faixa(Some(900.0), 2), faixa(None, 3), faixa(None, 4)]);
        }
    }));
    erro_de_regra(&e, DOBRADICA, "fora_de_ordem", "regra.quantidade[2].ate");
    let e = recusa(alterar_regra(DOBRADICA, |r| {
        if let RegraFuracao::DobradicaCaneco(d) = r {
            d.quantidade = TabelaQuantidade(vec![faixa(Some(900.0), 2), faixa(Some(1600.0), 3)]);
        }
    }));
    erro_de_regra(&e, DOBRADICA, "fechada", "regra.quantidade");
    // Uma faixa só, aberta, é aceita.
    let p = aceita(alterar_regra(DOBRADICA, |r| {
        if let RegraFuracao::DobradicaCaneco(d) = r {
            d.quantidade = TabelaQuantidade(vec![faixa(None, 2)]);
        }
    }));
    let RegraFuracao::DobradicaCaneco(d) = &p.obter(id::<ItemFerragem>(DOBRADICA)).unwrap().regra
    else {
        panic!("a regra mudou de modelo")
    };
    assert_eq!(d.quantidade.quantidade_para(mm(3000.0)), Some(2));
}

#[test]
fn comprimentos_da_corredica_coerentes() {
    let e = recusa(alterar_regra(CORREDICA, |r| {
        if let RegraFuracao::CorredicaTelescopica(c) = r {
            c.comprimento_minimo = mm(600.0);
            c.comprimento_maximo = mm(250.0);
        }
    }));
    erro_de_regra(&e, CORREDICA, "comprimentos", "regra.comprimento_maximo");
    let e = recusa(alterar_regra(CORREDICA, |r| {
        if let RegraFuracao::CorredicaTelescopica(c) = r {
            c.incremento = Medida::ZERO;
        }
    }));
    erro_de_regra(&e, CORREDICA, "nao_positiva", "regra.incremento");
    let e = recusa(alterar_regra(CORREDICA, |r| {
        if let RegraFuracao::CorredicaTelescopica(c) = r {
            c.comprimento_minimo = Medida::ZERO;
        }
    }));
    erro_de_regra(&e, CORREDICA, "nao_positiva", "regra.comprimento_minimo");
    // Faixa de um comprimento só é aceita.
    let p = aceita(alterar_regra(CORREDICA, |r| {
        if let RegraFuracao::CorredicaTelescopica(c) = r {
            c.comprimento_minimo = mm(450.0);
            c.comprimento_maximo = mm(450.0);
        }
    }));
    assert!(matches!(
        p.obter(id::<ItemFerragem>(CORREDICA)).unwrap().regra,
        RegraFuracao::CorredicaTelescopica(RegraCorredicaTelescopica { comprimento_maximo, .. })
            if comprimento_maximo == mm(450.0)
    ));
}

#[test]
fn padrao_construtivo_sem_medida_negativa() {
    type Mudar = fn(&mut PadraoConstrutivo);
    let casos: [(&str, Mudar); 19] = [
        ("folgas.entre_portas", |p| p.folgas.entre_portas = mm(-3.0)),
        ("folgas.borda_externa", |p| {
            p.folgas.borda_externa = mm(-1.5)
        }),
        ("folgas.entre_gavetas", |p| {
            p.folgas.entre_gavetas = mm(-3.0)
        }),
        ("recuo_prateleira", |p| p.recuo_prateleira = mm(-20.0)),
        ("largura_travessa", |p| p.largura_travessa = mm(-80.0)),
        ("folga_de_encaixe", |p| p.folga_de_encaixe = mm(-5.0)),
        ("fundo.recuo", |p| {
            p.fundo = Fundo::Rasgo {
                recuo: mm(-18.0),
                profundidade: mm(8.0),
                folga_largura: mm(0.5),
                folga_profundidade: mm(1.0),
            }
        }),
        ("fundo.folga_profundidade", |p| {
            p.fundo = Fundo::Rasgo {
                recuo: mm(18.0),
                profundidade: mm(8.0),
                folga_largura: mm(0.5),
                folga_profundidade: mm(-1.0),
            }
        }),
        ("base.recuo_rodape", |p| {
            p.base = Base::Pes {
                altura: mm(100.0),
                recuo_rodape: mm(-50.0),
            }
        }),
        ("fita.desconta_a_partir_de", |p| {
            p.fita.desconta_a_partir_de = Some(mm(-1.0))
        }),
        ("limites.distancia_minima_furo_borda", |p| {
            p.limites.distancia_minima_furo_borda = mm(-8.0)
        }),
        ("limites.sobra_minima_furo_borda", |p| {
            p.limites.sobra_minima_furo_borda = mm(-3.0)
        }),
        ("limites.vao_maximo_prateleira[1].vao_maximo", |p| {
            p.limites.vao_maximo_prateleira[1].vao_maximo = mm(-1.0)
        }),
        ("limites.largura_maxima_porta", |p| {
            p.limites.largura_maxima_porta = mm(-1.0)
        }),
        ("limites.medida_minima_peca", |p| {
            p.limites.medida_minima_peca = Some(mm(-1.0))
        }),
        ("puxador.altura_maxima_porta", |p| {
            p.puxador.altura_maxima_porta = Some(mm(-1.0))
        }),
        ("prateleira.lateral", |p| p.prateleira.lateral = mm(-1.0)),
        ("prateleira.fundo", |p| p.prateleira.fundo = mm(-1.0)),
        ("gaveta.altura_minima", |p| {
            p.gaveta.altura_minima = mm(-60.0)
        }),
    ];
    for (campo, mudar) in casos {
        let e = recusa(|tx| alterar_receita(tx, |r| mudar(&mut r.padrao)));
        medida_negativa(&e, &format!("receita.padrao.{campo}"));
    }
    for campo in ["recuo_baixo", "recuo_cima", "folga_vao"] {
        let e = recusa(|tx| {
            alterar_receita(tx, |r| {
                let g = &mut r.padrao.gaveta;
                match campo {
                    "recuo_baixo" => g.recuo_baixo = mm(-1.0),
                    "recuo_cima" => g.recuo_cima = mm(-1.0),
                    _ => g.folga_vao = mm(-1.0),
                }
            })
        });
        medida_negativa(&e, &format!("receita.padrao.gaveta.{campo}"));
    }
    // Zero passa.
    let p = aceita(|tx| alterar_receita(tx, |r| r.padrao.folgas.entre_portas = Medida::ZERO));
    let m = p.obter(id::<Movel>(BALCAO)).unwrap();
    assert_eq!(
        m.receita.as_ref().unwrap().padrao.folgas.entre_portas,
        Medida::ZERO
    );
}

/// Uma árvore de vãos em cadeia com `niveis` níveis (a raiz conta 1), nós a partir de 100.
fn vaos_em_cadeia(niveis: u32) -> Vao {
    let mut vao = Vao {
        no: 100,
        conteudo: Conteudo::Livre(vec![]),
    };
    for k in 1..niveis {
        vao = Vao {
            no: 100 + k,
            conteudo: Conteudo::Dividido {
                sentido: Sentido::Horizontal,
                partes: vec![Parte::nova(Tamanho::Proporcao(1), vao)],
            },
        };
    }
    vao
}

#[test]
fn profundidade_da_arvore_de_vaos() {
    assert_eq!(PROFUNDIDADE_MAXIMA_VAOS, 16);
    let com_vaos = |niveis| {
        move |tx: &mut Tx<'_>| {
            alterar_receita(tx, |r| {
                r.trechos[0].interior = vaos_em_cadeia(niveis);
                r.trechos[0].frentes.clear();
                r.proximo_no = 1000;
            })
        }
    };
    // 16 níveis: grava e abre.
    let p = aceita(com_vaos(16));
    let m = p.obter(id::<Movel>(BALCAO)).unwrap();
    assert_eq!(
        m.receita.as_ref().unwrap().trechos[0]
            .interior
            .profundidade(),
        16
    );
    let texto = serde_json::to_string(&p).unwrap();
    let lido: Projeto = serde_json::from_str(&texto).expect("16 níveis abrem do arquivo");
    assert_eq!(lido, p);
    // 17 níveis: recusado.
    let e = recusa(com_vaos(17));
    assert_eq!(
        e,
        Erro::VaosProfundosDemais {
            movel: id(BALCAO),
            maximo: 16
        }
    );
    assert_eq!(
        e.to_string(),
        format!(
            "móvel {}: a receita tem vãos divididos em mais de 16 níveis",
            id::<Movel>(BALCAO)
        )
    );
}

#[test]
fn mensagens_dos_erros_novos() {
    let chapa = IdQualquer::de(id::<Chapa>(LATERAL));
    let item = IdQualquer::de(id::<ItemFerragem>(MINIFIX));
    let casos = [
        (
            Erro::MedidaNaoPositiva {
                objeto: item,
                campo: "regra.passo".into(),
                valor: Medida::ZERO,
            },
            format!("{item}: o campo regra.passo precisa ser maior que zero (0 mm)"),
        ),
        (
            Erro::NumeroNegativo {
                objeto: chapa,
                campo: "espessura".into(),
                valor: -1.5,
            },
            format!("{chapa}: o campo espessura não pode ser negativo (-1.5 mm)"),
        ),
        (
            Erro::TabelaVazia {
                objeto: item,
                campo: "regra.quantidade".into(),
            },
            format!("{item}: a tabela regra.quantidade não pode ficar vazia"),
        ),
        (
            Erro::UltimaFaixaFechada {
                objeto: item,
                campo: "regra.quantidade".into(),
            },
            format!(
                "{item}: a última faixa de regra.quantidade precisa ficar aberta (sem limite), \
                 senão medidas maiores ficam sem quantidade"
            ),
        ),
        (
            Erro::RecursoRepetido {
                objeto: IdQualquer::de(id::<Recurso>(9)),
                igual_a: id(TEXTURA),
            },
            format!(
                "recurso {} tem o mesmo conteúdo (hash) do recurso {}",
                id::<Recurso>(9),
                id::<Recurso>(TEXTURA)
            ),
        ),
        (
            Erro::GeradaEmMovelLivre {
                objeto: chapa,
                movel: id(BALCAO),
            },
            format!(
                "{chapa} é gerada pela receita, mas o móvel {} não tem receita",
                id::<Movel>(BALCAO)
            ),
        ),
    ];
    for (erro, texto) in casos {
        assert_eq!(erro.to_string(), texto);
    }
}

#[test]
fn versao_do_formato() {
    let e = recusa(|tx| {
        tx.alterar_meta(|m| m.versao_formato = 1);
        Ok(())
    });
    assert_eq!(
        e,
        Erro::VersaoDeFormato {
            encontrada: 1,
            esperada: VERSAO_FORMATO
        }
    );
}

#[test]
fn documento_2d_entidade_repetida_e_recusada() {
    let e = recusa(|tx| {
        tx.alterar(id::<Desenho2D>(FOLHA), |d| {
            // A mesma entidade (mesmo identificador) no modelo e dentro de um bloco.
            let repetida = d.documento.modelo[0].clone();
            d.documento.blocos[0].entidades.push(repetida);
        })
        .map(drop)
    });
    assert_eq!(
        e,
        Erro::EntidadeRepetida {
            desenho: id(FOLHA),
            entidade: id(E_LINHA)
        }
    );
}

#[test]
fn documento_2d_referencias_de_cota_e_janela() {
    // A ponta da cota aponta para uma entidade que não existe.
    let e = recusa(|tx| {
        tx.alterar(id::<Desenho2D>(FOLHA), |d| {
            let Forma2D::Cota(c) = &mut d.documento.modelo[11].forma else {
                panic!("a décima segunda entidade é a primeira cota");
            };
            c.ligacoes[1].entidade = Some(id(FALTA));
        })
        .map(drop)
    });
    assert!(
        matches!(&e, Erro::ReferenciaDeDesenhoInvalida { campo, entidade, .. }
            if campo == "documento.modelo[11].ligacoes[1].entidade" && *entidade == id(FALTA)),
        "{e}"
    );
    // A ponta aponta para uma entidade de outra lista (a folha).
    let e = recusa(|tx| {
        tx.alterar(id::<Desenho2D>(FOLHA), |d| {
            let Forma2D::Cota(c) = &mut d.documento.modelo[11].forma else {
                panic!("a décima segunda entidade é a primeira cota");
            };
            c.ligacoes[0].entidade = Some(id(E_CONTORNO));
        })
        .map(drop)
    });
    assert!(
        matches!(&e, Erro::ReferenciaDeDesenhoInvalida { .. }),
        "{e}"
    );
    // O contorno da janela some da folha.
    let e = recusa(|tx| {
        tx.alterar(id::<Desenho2D>(FOLHA), |d| {
            d.documento.folhas[0].entidades.remove(1);
        })
        .map(drop)
    });
    assert!(
        matches!(&e, Erro::ReferenciaDeDesenhoInvalida { campo, .. }
            if campo == "documento.folhas[0].entidades[1].contorno"),
        "{e}"
    );
}

#[test]
fn documento_2d_numero_invalido_e_recusado() {
    let e = recusa(|tx| {
        tx.alterar(id::<Desenho2D>(FOLHA), |d| {
            let Forma2D::Linha(l) = &mut d.documento.modelo[0].forma else {
                panic!("a primeira entidade é a linha");
            };
            l.fim.x = f64::NAN;
        })
        .map(drop)
    });
    assert!(
        matches!(&e, Erro::NumeroInvalido { campo, .. } if campo == "documento.modelo[0]"),
        "{e}"
    );
    let e = recusa(|tx| {
        tx.alterar(id::<Desenho2D>(FOLHA), |d| {
            d.documento.escala_tipos_linha = f64::INFINITY;
        })
        .map(drop)
    });
    assert!(
        matches!(&e, Erro::NumeroInvalido { campo, .. } if campo == "documento.escala_tipos_linha"),
        "{e}"
    );
}

#[test]
fn remover_ambiente_e_parede_referenciados_e_recusado() {
    let e = recusa(|tx| tx.remover(id::<Ambiente>(COZINHA)).map(drop));
    assert!(
        matches!(&e, Erro::ObjetoReferenciado { campo, .. } if campo == "ambiente"),
        "{e}"
    );
    let e = recusa(|tx| tx.remover(id::<Parede>(PAREDE)).map(drop));
    assert!(
        matches!(&e, Erro::ObjetoReferenciado { campo, .. } if campo == "parede"),
        "{e}"
    );
    let e = recusa(|tx| tx.remover(id::<Material>(MDF18)).map(drop));
    assert!(
        matches!(&e, Erro::ObjetoReferenciado { campo, .. } if campo == "receita.trechos[0].caixa.material_frente"),
        "{e}"
    );
    // A mensagem diz quem ainda usa.
    let texto = e.to_string();
    assert!(
        texto.starts_with("não é possível remover material"),
        "{texto}"
    );
    // Remover o que não é usado passa.
    let p = aceita(|tx| tx.remover(id::<Material>(COLA)).map(drop));
    assert!(!p.materiais().contem(id(COLA)));
    let p = aceita(|tx| {
        alterar_receita(tx, |r| r.padrao.itens.parafuso = None)?;
        tx.remover(id::<ItemFerragem>(PARAFUSO)).map(drop)
    });
    assert!(!p.itens_ferragem().contem(id(PARAFUSO)));
}

#[test]
fn limites_de_espessura_de_chapa_do_padrao() {
    // Mínimo precisa ser maior que zero.
    for valor in [Medida::ZERO, mm(-1.0)] {
        let e =
            recusa(|tx| alterar_receita(tx, |r| r.padrao.limites.espessura_minima_chapa = valor));
        assert!(
            matches!(&e, Erro::MedidaNaoPositiva { campo, .. }
                if campo == "receita.padrao.limites.espessura_minima_chapa"),
            "{e}"
        );
    }
    // Máximo não pode ser menor que o mínimo.
    let e = recusa(|tx| {
        alterar_receita(tx, |r| {
            r.padrao.limites.espessura_minima_chapa = mm(10.0);
            r.padrao.limites.espessura_maxima_chapa = mm(9.9);
        })
    });
    assert!(
        matches!(&e, Erro::MaximoMenorQueMinimo { campo, .. }
            if campo == "receita.padrao.limites.espessura_maxima_chapa"),
        "{e}"
    );
    // Máximo igual ao mínimo vale (só uma espessura aceita).
    aceita(|tx| {
        alterar_receita(tx, |r| {
            r.padrao.limites.espessura_minima_chapa = mm(18.0);
            r.padrao.limites.espessura_maxima_chapa = mm(18.0);
        })
    });
}

#[test]
fn unidade_do_objeto_de_malha_precisa_ser_finita_e_positiva() {
    let malha = || {
        exemplo()
            .malhas()
            .iter()
            .map(|(id, _)| id)
            .next()
            .expect("o exemplo tem malha")
    };
    for ruim in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let e = recusa(|tx| {
            tx.alterar(malha(), |m| m.mm_por_unidade = Some(ruim))
                .map(drop)
        });
        numero_invalido(&e, "mm_por_unidade");
    }
    // Zero e negativo são finitos, mas fora da faixa.
    for ruim in [0.0, -0.0, -1.0] {
        let e = recusa(|tx| {
            tx.alterar(malha(), |m| m.mm_por_unidade = Some(ruim))
                .map(drop)
        });
        assert!(matches!(e, Erro::ForaDaFaixa { .. }), "{e}");
    }
    let p = aceita(|tx| {
        tx.alterar(malha(), |m| m.mm_por_unidade = Some(25.4))
            .map(drop)
    });
    assert_eq!(
        p.malhas().iter().next().unwrap().1.mm_por_unidade,
        Some(25.4)
    );
}

/// M6: além de finita e positiva, a unidade tem uma faixa física (1e-6 a 1e9 mm por unidade).
#[test]
fn unidade_do_objeto_de_malha_tem_faixa() {
    let malha = || {
        exemplo()
            .malhas()
            .iter()
            .map(|(id, _)| id)
            .next()
            .expect("o exemplo tem malha")
    };
    for fora in [5e-324, 1e-300, 9.9e-7, 1.0000001e9, 1e10, 1e300, f64::MAX] {
        let e = recusa(|tx| {
            tx.alterar(malha(), |m| m.mm_por_unidade = Some(fora))
                .map(drop)
        });
        assert!(
            matches!(&e, Erro::ForaDaFaixa { campo, .. } if campo == "mm_por_unidade"),
            "{fora:e}: {e}"
        );
    }
    // As bordas valem, e as unidades de verdade (mm, cm, m, pol) também.
    for dentro in [1e-6, 1.0, 10.0, 25.4, 1000.0, 1e9] {
        let p = aceita(|tx| {
            tx.alterar(malha(), |m| m.mm_por_unidade = Some(dentro))
                .map(drop)
        });
        assert_eq!(
            p.malhas().iter().next().unwrap().1.mm_por_unidade,
            Some(dentro)
        );
    }
}

/// R4: um arquivo hostil não pode encher `partes_ocultas`: há um teto, e a mesma parte não
/// aparece duas vezes (nem nas impressões).
#[test]
fn partes_ocultas_tem_teto_e_nao_repetem() {
    let malha = || {
        exemplo()
            .malhas()
            .iter()
            .map(|(id, _)| id)
            .next()
            .expect("o exemplo tem malha")
    };
    let parte = |no: usize| ParteDaMalha { no, corpo: None };
    let impressao = |no: usize| ImpressaoDaParte {
        parte: parte(no),
        triangulos: 12,
        caixa: None,
    };
    // Repetida.
    let e = recusa(|tx| {
        tx.alterar(malha(), |m| {
            m.partes_ocultas = vec![parte(1), parte(2), parte(1)]
        })
        .map(drop)
    });
    assert!(
        matches!(&e, Erro::ElementoRepetido { campo, .. } if campo == "partes_ocultas"),
        "{e}"
    );
    // O mesmo nó inteiro e um corpo dele são partes diferentes.
    aceita(|tx| {
        tx.alterar(malha(), |m| {
            m.partes_ocultas = vec![
                parte(1),
                ParteDaMalha {
                    no: 1,
                    corpo: Some(0),
                },
            ]
        })
        .map(drop)
    });
    // Impressão repetida.
    let e = recusa(|tx| {
        tx.alterar(malha(), |m| {
            m.impressoes_das_partes = vec![impressao(4), impressao(4)]
        })
        .map(drop)
    });
    assert!(
        matches!(&e, Erro::ElementoRepetido { campo, .. } if campo == "impressoes_das_partes"),
        "{e}"
    );
    // Teto: um milhão passa, um milhão e um não.
    let ate_o_teto: Vec<ParteDaMalha> = (0..MAX_PARTES_OCULTAS).map(parte).collect();
    aceita(|tx| {
        tx.alterar(malha(), |m| m.partes_ocultas = ate_o_teto.clone())
            .map(drop)
    });
    let mut acima = ate_o_teto;
    acima.push(parte(MAX_PARTES_OCULTAS));
    let e = recusa(|tx| {
        tx.alterar(malha(), |m| m.partes_ocultas = acima.clone())
            .map(drop)
    });
    assert!(
        matches!(&e, Erro::ListaGrandeDemais { campo, maximo, .. }
            if campo == "partes_ocultas" && *maximo == MAX_PARTES_OCULTAS),
        "{e}"
    );
}

#[test]
fn regra_do_pistao_diametro_positivo_e_distancias_nao_negativas() {
    // Os valores iniciais do pistão passam (e o exemplo já traz um item de pistão).
    exemplo().validar().unwrap();
    let e = recusa(alterar_regra(PISTAO, |r| {
        if let RegraFuracao::Pistao(m) = r {
            m.diametro_furo = mm(0.0);
        }
    }));
    erro_de_regra(&e, PISTAO, "nao_positiva", "regra.diametro_furo");
    type Muda = fn(&mut RegraPistao);
    let campos: [(&str, Muda); 7] = [
        ("regra.profundidade_furo_lateral", |m| {
            m.profundidade_furo_lateral = mm(-1.0)
        }),
        ("regra.profundidade_furo_frente", |m| {
            m.profundidade_furo_frente = mm(-1.0)
        }),
        ("regra.distancia_entre_furos", |m| {
            m.distancia_entre_furos = mm(-1.0)
        }),
        ("regra.distancia_lateral_frente", |m| {
            m.distancia_lateral_frente = mm(-1.0)
        }),
        ("regra.distancia_frente_borda", |m| {
            m.distancia_frente_borda = mm(-1.0)
        }),
        ("regra.distancia_topo_lateral", |m| {
            m.distancia_topo_lateral = mm(-1.0)
        }),
        ("regra.distancia_topo_frente", |m| {
            m.distancia_topo_frente = mm(-1.0)
        }),
    ];
    for (campo, muda) in campos {
        let e = recusa(alterar_regra(PISTAO, move |r| {
            if let RegraFuracao::Pistao(m) = r {
                muda(m);
            }
        }));
        erro_de_regra(&e, PISTAO, "negativa", campo);
    }
}

#[test]
fn frente_com_pistao_que_nao_existe_e_recusada() {
    let e = recusa(|tx| alterar_receita(tx, |r| r.trechos[0].frentes[0].pistao = Some(id(FALTA))));
    referencia_inexistente(&e, "receita.trechos[0].frentes[0].pistao");
}

#[test]
fn regua_de_canto_do_padrao_fora_de_0_a_300_e_recusada() {
    // A régua do padrão tem a mesma faixa da régua do canto (0 a 300 mm).
    for valor in [-5.0, 350.0] {
        let e = recusa(|tx| alterar_receita(tx, |r| r.padrao.regua_de_canto = mm(valor)));
        assert!(
            matches!(&e, Erro::ForaDaFaixa { campo, .. } if campo == "receita.padrao.regua_de_canto"),
            "{e}"
        );
    }
}

#[test]
fn reforco_de_canto_do_padrao_fora_de_0_a_300_e_recusada() {
    // O reforço do padrão tem a mesma faixa da régua do canto (0 a 300 mm); os limites passam.
    for valor in [-5.0, 350.0] {
        let e = recusa(|tx| alterar_receita(tx, |r| r.padrao.reforco_de_canto = mm(valor)));
        assert!(
            matches!(&e, Erro::ForaDaFaixa { campo, .. } if campo == "receita.padrao.reforco_de_canto"),
            "{e}"
        );
    }
    for valor in [0.0, 300.0] {
        let _ = aceita(|tx| alterar_receita(tx, |r| r.padrao.reforco_de_canto = mm(valor)));
    }
}

#[test]
fn parede_e_bancada_validam_material_e_medidas() {
    let e = recusa(|tx| {
        tx.alterar(id::<Parede>(PAREDE), |p| {
            p.material_face_esquerda = Some(id(FALTA));
        })
        .map(drop)
    });
    referencia_inexistente(&e, "material_face_esquerda");

    let e = recusa(|tx| {
        tx.alterar(id::<Parede>(PAREDE), |p| {
            p.material_face_direita = Some(id(FALTA));
        })
        .map(drop)
    });
    referencia_inexistente(&e, "material_face_direita");

    let e = recusa(|tx| {
        tx.alterar(id::<Movel>(BALCAO), |m| {
            m.bancada = Some(BancadaVisual::com_material(id(FALTA)));
        })
        .map(drop)
    });
    referencia_inexistente(&e, "bancada.material");

    let e = recusa(|tx| {
        tx.alterar(id::<Movel>(BALCAO), |m| {
            m.bancada = Some(BancadaVisual {
                material: id(COLA),
                espessura_mm: 0.0,
                avanco_frontal_mm: 0.0,
            });
        })
        .map(drop)
    });
    assert!(
        matches!(&e, Erro::NumeroNaoPositivo { campo, .. } if campo == "bancada.espessura_mm"),
        "{e}"
    );

    let e = recusa(|tx| {
        tx.alterar(id::<Movel>(BALCAO), |m| {
            m.bancada = Some(BancadaVisual {
                material: id(COLA),
                espessura_mm: ESPESSURA_BANCADA_PADRAO_MM,
                avanco_frontal_mm: -5.0,
            });
        })
        .map(drop)
    });
    assert!(
        matches!(&e, Erro::NumeroNegativo { campo, .. } if campo == "bancada.avanco_frontal_mm"),
        "{e}"
    );

    // Material válido nas faces da parede e na bancada é aceito, e impede a remoção do material.
    let mut p = aceita(|tx| {
        let pedra = tx.inserir(Material {
            codigo: "PEDRA-01".into(),
            nome: "Granito São Gabriel".into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Outro,
            cor: Some([48, 48, 52]),
            textura: None,
            aparencia: None,
        });
        tx.alterar(id::<Parede>(PAREDE), |pa| {
            pa.definir_material_da_face(FaceParede::Esquerda, Some(pedra));
            pa.definir_material_da_face(FaceParede::Direita, Some(id(COLA)));
        })?;
        tx.alterar(id::<Movel>(BALCAO), |m| {
            m.bancada = Some(BancadaVisual {
                material: pedra,
                espessura_mm: 35.0,
                avanco_frontal_mm: 20.0,
            });
        })?;
        Ok(())
    });
    let pedra = p
        .obter(id::<Parede>(PAREDE))
        .unwrap()
        .material_da_face(FaceParede::Esquerda)
        .unwrap();
    let e = p
        .transacao("tenta remover pedra usada", |tx| {
            tx.remover(pedra).map(drop)
        })
        .expect_err("material usado na parede e na bancada não pode sair");
    assert!(matches!(e, Erro::ObjetoReferenciado { .. }), "{e}");
}

#[test]
fn parede_e_bancada_omitem_campos_opcionais_no_json_e_preservam_na_volta() {
    let base = exemplo();
    let texto_sem = json(&base);
    assert!(
        !texto_sem.contains("material_face_esquerda"),
        "campo opcional de parede não deve aparecer quando ausente"
    );
    assert!(
        !texto_sem.contains("material_face_direita"),
        "campo opcional de parede não deve aparecer quando ausente"
    );
    assert!(
        !texto_sem.contains("\"bancada\""),
        "campo opcional de bancada não deve aparecer quando ausente"
    );

    let com_materiais = aceita(|tx| {
        tx.alterar(id::<Parede>(PAREDE), |pa| {
            pa.material_face_esquerda = Some(id(COLA));
            pa.material_face_direita = Some(id(MDF15));
        })?;
        tx.alterar(id::<Movel>(BALCAO), |m| {
            m.bancada = Some(BancadaVisual {
                material: id(COLA),
                espessura_mm: 45.0,
                avanco_frontal_mm: 15.0,
            });
        })?;
        Ok(())
    });
    let texto_com = serde_json::to_string(&com_materiais).unwrap();
    let volta: Projeto = serde_json::from_str(&texto_com).unwrap();
    assert_eq!(volta, com_materiais);
    let parede = volta.obter(id::<Parede>(PAREDE)).unwrap();
    assert_eq!(parede.material_face_esquerda, Some(id(COLA)));
    assert_eq!(parede.material_face_direita, Some(id(MDF15)));
    let bancada = volta
        .obter(id::<Movel>(BALCAO))
        .unwrap()
        .bancada
        .as_ref()
        .unwrap();
    assert_eq!(bancada.material, id(COLA));
    assert_eq!(bancada.espessura_mm, 45.0);
    assert_eq!(bancada.avanco_frontal_mm, 15.0);
}
