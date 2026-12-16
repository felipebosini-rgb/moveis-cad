//! O registro por diferença do desenho 2D (etapa 4A), pela API pública: transação, histórico,
//! grupos (arrasto), diário (JSON) e a compatibilidade com o registro antigo (desenho inteiro
//! antes e depois).

use modelo::*;

fn id(n: u128) -> Id<Entidade2D> {
    Id::de_uuid(Uuid::from_u128(n))
}

fn linha(n: u128, x: f64) -> Entidade2D {
    Entidade2D {
        id: id(n),
        comuns: Propriedades::default(),
        forma: Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(x, 0.0, 0.0),
            fim: Vetor3D::novo(x + 1.0, 1.0, 0.0),
        }),
    }
}

fn cota_ligada(n: u128, alvo: Id<Entidade2D>) -> Entidade2D {
    let mut c = Cota::default();
    c.ligacoes[0].entidade = Some(alvo);
    Entidade2D {
        id: id(n),
        comuns: Propriedades::default(),
        forma: Forma2D::Cota(c),
    }
}

/// Um projeto com um desenho de `n` linhas (ids `1..=n`) mais uma cota (id 9 000 000) ligada à linha 1.
fn projeto_com_desenho(n: u128) -> (Projeto, Id<Desenho2D>) {
    let mut p = Projeto::novo("diferenca");
    let mut doc = Documento2D::novo();
    for k in 1..=n {
        doc.modelo.push(linha(k, k as f64));
    }
    doc.modelo.push(cota_ligada(9_000_000, id(1)));
    let (d, _) = p
        .transacao("novo desenho", |tx| {
            Ok(tx.inserir(Desenho2D {
                dono: DonoDesenho::Projeto,
                nome: "Planta".into(),
                documento: doc,
                origem: modelo::OrigemDesenho::Livre,
            }))
        })
        .unwrap();
    (p, d)
}

fn deslocar(p: &mut Projeto, d: Id<Desenho2D>, k: usize, dx: f64) -> Registro {
    let (_, r) = p
        .transacao("mover", |tx| {
            tx.alterar(d, |x: &mut Desenho2D| {
                if let Forma2D::Linha(l) = &mut x.documento.modelo[k].forma {
                    l.inicio.x += dx;
                    l.fim.x += dx;
                }
            })
        })
        .unwrap();
    r
}

fn bytes(r: &Registro) -> usize {
    serde_json::to_vec(r).unwrap().len()
}

#[test]
fn mover_uma_linha_grava_so_a_diferenca() {
    let (mut p, d) = projeto_com_desenho(3000);
    let antes = p.clone();
    let r = deslocar(&mut p, d, 1500, 2.0);
    assert_eq!(r.alteracoes.len(), 1);
    assert!(matches!(r.alteracoes[0], Alteracao::DiferencaDesenho(_)));
    assert!(bytes(&r) < 4096, "{} bytes", bytes(&r));
    assert_eq!(r.objetos().collect::<Vec<_>>(), vec![IdQualquer::de(d)]);
    // O mesmo registro com 10 vezes mais linhas tem o mesmo tamanho.
    let (mut p2, d2) = projeto_com_desenho(30_000);
    let r2 = deslocar(&mut p2, d2, 1500, 2.0);
    // (só os dígitos dos tamanhos das listas mudam)
    assert!(
        bytes(&r2).abs_diff(bytes(&r)) <= 4,
        "{} e {}",
        bytes(&r),
        bytes(&r2)
    );

    // Desfazer e refazer pelo histórico: o projeto volta e vai exatamente (bit a bit).
    let depois = p.clone();
    let mut h = Historico::default();
    h.registrar(r);
    let aplicado = h.desfazer(&mut p).unwrap().unwrap();
    assert_eq!(p, antes);
    assert!(matches!(
        aplicado.alteracoes[0],
        Alteracao::DiferencaDesenho(_)
    ));
    h.refazer(&mut p).unwrap().unwrap();
    assert_eq!(p, depois);
}

#[test]
fn transacao_que_nao_muda_o_desenho_nao_gera_alteracao() {
    let (mut p, d) = projeto_com_desenho(100);
    let ((), r) = p
        .transacao("nada", |tx| tx.alterar(d, |_: &mut Desenho2D| ()))
        .unwrap();
    assert!(r.e_vazio());
    // Mudar e voltar na mesma transação também não gera nada.
    let ((), r) = p
        .transacao("ida e volta", |tx| {
            let tirada = tx.alterar(d, |x: &mut Desenho2D| x.documento.modelo.remove(5))?;
            tx.alterar(d, |x: &mut Desenho2D| x.documento.modelo.insert(5, tirada))
        })
        .unwrap();
    assert!(r.e_vazio());
}

#[test]
fn alterar_duas_vezes_e_mudar_nome_e_documento_na_mesma_transacao() {
    let (mut p, d) = projeto_com_desenho(50);
    let antes = p.clone();
    let ((), r) = p
        .transacao("varias", |tx| {
            tx.alterar(d, |x: &mut Desenho2D| x.nome = "Outro".into())?;
            tx.alterar(d, |x: &mut Desenho2D| {
                x.documento.modelo.remove(10);
                x.documento.camada_atual = None;
            })?;
            tx.alterar(d, |x: &mut Desenho2D| {
                x.documento.modelo.push(linha(77, 1.0))
            })
        })
        .unwrap();
    assert_eq!(r.alteracoes.len(), 1);
    let depois = p.clone();
    p.aplicar(&r.inverso()).unwrap();
    assert_eq!(p, antes);
    p.aplicar(&r).unwrap();
    assert_eq!(p, depois);
}

#[test]
fn desenho_inserido_e_removido_continua_com_o_desenho_inteiro() {
    let mut p = Projeto::novo("x");
    let (d, r_inserir) = p
        .transacao("inserir", |tx| {
            Ok(tx.inserir(Desenho2D {
                dono: DonoDesenho::Projeto,
                nome: "A".into(),
                documento: Documento2D::novo(),
                origem: modelo::OrigemDesenho::Livre,
            }))
        })
        .unwrap();
    assert!(matches!(&r_inserir.alteracoes[0], Alteracao::Desenhos(e) if e.antes.is_none()));
    let ((), r_remover) = p
        .transacao("remover", |tx| {
            tx.remover(d)?;
            Ok(())
        })
        .unwrap();
    assert!(matches!(&r_remover.alteracoes[0], Alteracao::Desenhos(e) if e.depois.is_none()));
    p.aplicar(&r_remover.inverso()).unwrap();
    assert!(p.obter(d).is_some());
}

#[test]
fn transacao_recusada_deixa_o_desenho_como_estava() {
    let (mut p, d) = projeto_com_desenho(200);
    let antes = p.clone();
    // Remove a linha 1, que a cota 9 000 000 liga: a validação recusa.
    let r = p.transacao("quebra", |tx| {
        tx.alterar(d, |x: &mut Desenho2D| x.documento.modelo.remove(0))
    });
    assert!(matches!(r, Err(Erro::ReferenciaDeDesenhoInvalida { .. })));
    assert_eq!(p, antes);
    // Id repetido, camada atual inexistente e número não finito: idem.
    let r = p.transacao("repetido", |tx| {
        tx.alterar(d, |x: &mut Desenho2D| {
            x.documento.modelo.push(linha(5, 1.0))
        })
    });
    assert!(matches!(r, Err(Erro::EntidadeRepetida { .. })));
    assert_eq!(p, antes);
    let r = p.transacao("camada", |tx| {
        tx.alterar(d, |x: &mut Desenho2D| {
            x.documento.camada_atual = Some("fantasma".into())
        })
    });
    assert!(matches!(r, Err(Erro::CamadaAtualInvalida { .. })));
    assert_eq!(p, antes);
    let r = p.transacao("nan", |tx| {
        tx.alterar(d, |x: &mut Desenho2D| {
            if let Forma2D::Linha(l) = &mut x.documento.modelo[3].forma {
                l.fim.x = f64::NAN;
            }
        })
    });
    assert!(matches!(r, Err(Erro::NumeroInvalido { .. })));
    assert_eq!(p, antes);
    // Um erro do próprio fecho depois de mexer no desenho também reverte.
    let r: Result<((), Registro), Erro> = p.transacao("erro", |tx| {
        tx.alterar(d, |x: &mut Desenho2D| x.documento.modelo.clear())?;
        Err(Erro::Recusado("não".into()))
    });
    assert!(r.is_err());
    assert_eq!(p, antes);
}

#[test]
fn arrasto_vira_um_passo_so_e_desfaz_exato() {
    let (mut p, d) = projeto_com_desenho(500);
    let original = p.clone();
    let mut h = Historico::default();
    h.iniciar_grupo("Mover linha");
    for k in 0..40 {
        let r = deslocar(&mut p, d, 250, 1.0 + k as f64 * 0.1);
        h.registrar_no_grupo(r).unwrap();
        // Mexe em outra linha de vez em quando.
        if k % 7 == 0 {
            let r = deslocar(&mut p, d, 10 + k, 0.5);
            h.registrar_no_grupo(r).unwrap();
        }
    }
    h.encerrar_grupo();
    assert_eq!(h.passos_desfazer(), 1);
    let movido = p.clone();
    assert_ne!(movido, original);
    h.desfazer(&mut p).unwrap();
    assert_eq!(p, original);
    h.refazer(&mut p).unwrap();
    assert_eq!(p, movido);
}

#[test]
fn grupo_com_inserir_apagar_e_mover_desfaz_exato() {
    let (mut p, d) = projeto_com_desenho(300);
    let original = p.clone();
    let mut h = Historico::default();
    h.iniciar_grupo("Edição");
    type Passo = Box<dyn Fn(&mut Documento2D)>;
    let passos: Vec<Passo> = vec![
        Box::new(|doc| doc.modelo.insert(10, linha(5000, 9.0))),
        Box::new(|doc| {
            if let Forma2D::Linha(l) = &mut doc.modelo[10].forma {
                l.inicio.y = 7.0;
            }
        }),
        Box::new(|doc| {
            doc.modelo.remove(100);
        }),
        Box::new(|doc| {
            let e = doc.modelo.remove(10);
            doc.modelo.push(e);
        }),
        Box::new(|doc| doc.camada_atual = None),
        Box::new(|doc| {
            doc.modelo.retain(|e| e.id != id(5000));
        }),
    ];
    for passo in &passos {
        let (_, r) = p
            .transacao("passo", |tx| {
                tx.alterar(d, |x: &mut Desenho2D| passo(&mut x.documento))
            })
            .unwrap();
        h.registrar_no_grupo(r).unwrap();
    }
    h.encerrar_grupo();
    let feito = p.clone();
    h.desfazer(&mut p).unwrap();
    assert_eq!(p, original);
    h.refazer(&mut p).unwrap();
    assert_eq!(p, feito);
}

#[test]
fn fundir_recusa_registro_que_nao_continua() {
    let (mut p, d) = projeto_com_desenho(100);
    let mut h = Historico::default();
    h.iniciar_grupo("Arrasto");
    let r1 = deslocar(&mut p, d, 20, 1.0);
    h.registrar_no_grupo(r1).unwrap();
    // Outra transação (fora do grupo) mexe na mesma linha: a seguinte não continua o grupo.
    let _alheio = deslocar(&mut p, d, 20, 5.0);
    // O registro seguinte parte do estado depois do alheio.
    let r3 = deslocar(&mut p, d, 20, 1.0);
    let erro = h.registrar_no_grupo(r3).unwrap_err();
    assert!(matches!(erro, Erro::RegistrosDesconexos { .. }), "{erro}");
    // E uma que mudou o tamanho da lista no meio (inserção) também não continua.
    let mut g = Registro::vazio("g");
    let r_a = deslocar(&mut p, d, 30, 1.0);
    g.fundir(r_a).unwrap();
    let ((), r_insere) = p
        .transacao("insere", |tx| {
            tx.alterar(d, |x: &mut Desenho2D| {
                x.documento.modelo.insert(0, linha(8000, 1.0))
            })
        })
        .map(|(_, r)| ((), r))
        .unwrap();
    let r_b = deslocar(&mut p, d, 30, 1.0);
    // `r_b` parte da lista com a linha nova: não continua `g`.
    assert!(g.clone().fundir(r_b.clone()).is_err());
    // Com a inserção no meio, continua.
    let mut g2 = Registro::vazio("g2");
    g2.fundir(g.clone()).unwrap();
    g2.fundir(r_insere).unwrap();
    g2.fundir(r_b).unwrap();
}

#[test]
fn registro_antigo_com_o_desenho_inteiro_ainda_se_aplica() {
    let (mut p, d) = projeto_com_desenho(200);
    let antes_desenho = p.obter(d).unwrap().clone();
    let original = p.clone();
    let r_novo = deslocar(&mut p, d, 100, 3.0);
    let depois_desenho = p.obter(d).unwrap().clone();
    let depois = p.clone();

    // O registro como era gravado antes da etapa 4A: o desenho inteiro antes e depois.
    let antigo = Registro {
        nome: "mover".into(),
        alteracoes: vec![Alteracao::Desenhos(Box::new(Entrada {
            id: d,
            antes: Some(antigo_antes(&antes_desenho)),
            depois: Some(depois_desenho),
        }))],
    };
    // O JSON do registro antigo abre e se aplica; o que foi aplicado já é por diferença.
    let json = serde_json::to_string(&antigo).unwrap();
    let lido: Registro = serde_json::from_str(&json).unwrap();
    assert_eq!(lido, antigo);
    let mut q = original.clone();
    let aplicado = q.aplicar(&lido).unwrap();
    assert_eq!(q, depois);
    assert_eq!(aplicado.alteracoes, r_novo.alteracoes);
    // O inverso do antigo volta.
    q.aplicar(&antigo.inverso()).unwrap();
    assert_eq!(q, original);
    // Registro antigo que não confere com o estado atual é recusado e não muda nada.
    let mut errado = original.clone();
    errado
        .transacao("estraga", |tx| {
            tx.alterar(d, |x: &mut Desenho2D| x.documento.modelo.remove(3))
        })
        .unwrap();
    let guardado = errado.clone();
    assert!(matches!(
        errado.aplicar(&antigo),
        Err(Erro::RegistroNaoConfere { .. })
    ));
    assert_eq!(errado, guardado);
    // E um registro por diferença que não confere também.
    assert!(matches!(
        errado.aplicar(&r_novo),
        Err(Erro::RegistroNaoConfere { .. })
    ));
    assert_eq!(errado, guardado);
}

fn antigo_antes(d: &Desenho2D) -> Desenho2D {
    d.clone()
}

#[test]
fn registro_antigo_funde_com_o_novo_nos_dois_sentidos() {
    let (mut p, d) = projeto_com_desenho(80);
    let original = p.clone();
    let inicial = p.obter(d).unwrap().clone();
    let r1 = deslocar(&mut p, d, 10, 1.0);
    let meio = p.obter(d).unwrap().clone();
    let r2 = deslocar(&mut p, d, 11, 1.0);
    let fim = p.obter(d).unwrap().clone();
    let antigo1 = Registro {
        nome: "a".into(),
        alteracoes: vec![Alteracao::Desenhos(Box::new(Entrada {
            id: d,
            antes: Some(inicial),
            depois: Some(meio),
        }))],
    };
    // antigo + novo
    let mut g = antigo1.clone();
    g.fundir(r2.clone()).unwrap();
    let mut q = original.clone();
    q.aplicar(&g).unwrap();
    assert_eq!(q.obter(d).unwrap(), &fim);
    q.aplicar(&g.inverso()).unwrap();
    assert_eq!(q, original);
    // novo + antigo (o antigo parte do estado a que o novo chegou)
    let antigo2 = Registro {
        nome: "b".into(),
        alteracoes: vec![Alteracao::Desenhos(Box::new(Entrada {
            id: d,
            antes: Some(p.obter(d).unwrap().clone()),
            depois: None,
        }))],
    };
    let mut g = r1.clone();
    g.fundir(r2).unwrap();
    g.fundir(antigo2).unwrap();
    // O grupo agora remove o desenho, com o "antes" do começo.
    let mut q = original.clone();
    q.aplicar(&g).unwrap();
    assert!(q.obter(d).is_none());
    q.aplicar(&g.inverso()).unwrap();
    assert_eq!(q, original);
}

#[test]
fn registro_montado_a_mao_com_duas_alteracoes_do_mesmo_desenho() {
    let (mut p, d) = projeto_com_desenho(60);
    let original = p.clone();
    let r1 = deslocar(&mut p, d, 5, 1.0);
    let r2 = deslocar(&mut p, d, 6, 1.0);
    let depois = p.clone();
    let junto = Registro {
        nome: "duas".into(),
        alteracoes: vec![r1.alteracoes[0].clone(), r2.alteracoes[0].clone()],
    };
    let mut q = original.clone();
    let feito = q.aplicar(&junto).unwrap();
    assert_eq!(q, depois);
    assert_eq!(feito.alteracoes.len(), 1);
    // Uma alteração por diferença seguida da remoção do desenho (com o desenho de antes).
    let remocao = Registro {
        nome: "remove".into(),
        alteracoes: vec![
            r1.alteracoes[0].clone(),
            Alteracao::Desenhos(Box::new(Entrada {
                id: d,
                antes: Some({
                    let mut x = original.obter(d).unwrap().clone();
                    r1.alteracoes
                        .iter()
                        .for_each(|a| assert!(matches!(a, Alteracao::DiferencaDesenho(_))));
                    if let Alteracao::DiferencaDesenho(a) = &r1.alteracoes[0] {
                        a.aplicar(&mut x, true);
                    }
                    x
                }),
                depois: None,
            })),
        ],
    };
    let mut q = original.clone();
    let feito = q.aplicar(&remocao).unwrap();
    assert!(q.obter(d).is_none());
    // O registro feito tem o desenho inteiro de antes (o de `original`).
    let mut volta = q.clone();
    volta.aplicar(&feito.inverso()).unwrap();
    assert_eq!(volta, original);
}

#[test]
fn diario_json_do_registro_por_diferenca_volta_igual_e_se_aplica() {
    let (mut p, d) = projeto_com_desenho(400);
    let original = p.clone();
    let r = deslocar(&mut p, d, 200, 0.1 + 0.2);
    let json = serde_json::to_string(&r).unwrap();
    let lido: Registro = serde_json::from_str(&json).unwrap();
    assert_eq!(lido, r);
    let mut q = original;
    q.aplicar(&lido).unwrap();
    assert_eq!(q, p);
}

#[test]
fn varios_desenhos_na_mesma_transacao_e_so_o_tocado_e_validado() {
    let (mut p, d1) = projeto_com_desenho(100);
    let (d2, _) = p
        .transacao("outro", |tx| {
            Ok(tx.inserir(Desenho2D {
                dono: DonoDesenho::Projeto,
                nome: "Outro".into(),
                documento: Documento2D::novo(),
                origem: modelo::OrigemDesenho::Livre,
            }))
        })
        .unwrap();
    let antes = p.clone();
    let ((), r) = p
        .transacao("dois", |tx| {
            tx.alterar(d1, |x: &mut Desenho2D| x.documento.modelo.remove(50))?;
            tx.alterar(d2, |x: &mut Desenho2D| {
                x.documento.modelo.push(linha(1, 0.0))
            })?;
            Ok(())
        })
        .unwrap();
    assert_eq!(r.alteracoes.len(), 2);
    let depois = p.clone();
    p.aplicar(&r.inverso()).unwrap();
    assert_eq!(p, antes);
    p.aplicar(&r).unwrap();
    assert_eq!(p, depois);
}

#[test]
fn dono_apagado_ainda_e_recusado_mesmo_sem_tocar_no_desenho() {
    let mut p = Projeto::novo("x");
    let (amb, _) = p
        .transacao("ambiente", |tx| {
            Ok(tx.inserir(Ambiente {
                codigo: 0,
                nome: "Cozinha".into(),
                pe_direito: 2600.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            }))
        })
        .unwrap();
    let (_, _) = p
        .transacao("desenho", |tx| {
            Ok(tx.inserir(Desenho2D {
                dono: DonoDesenho::Ambiente { ambiente: amb },
                nome: "D".into(),
                documento: Documento2D::novo(),
                origem: modelo::OrigemDesenho::Livre,
            }))
        })
        .unwrap();
    let r = p.transacao("apaga", |tx| {
        tx.remover(amb)?;
        Ok(())
    });
    assert!(r.is_err(), "o desenho do ambiente aponta para ele");
}

// ---------------------------------------------------------------------------------------------
// Revisão do PR 36, B1: diferença adulterada (diário) cujo "alterado" troca a chave da entidade.
// ---------------------------------------------------------------------------------------------

fn diferenca_de(r: &Registro) -> AlteracaoDesenho {
    match &r.alteracoes[0] {
        Alteracao::DiferencaDesenho(a) => (**a).clone(),
        outra => panic!("esperava diferença, veio {outra:?}"),
    }
}

/// Registro legítimo que move a linha de índice 1 e, depois, o mesmo registro adulterado pelo
/// `adulterar` e relido do JSON (como viria do diário).
fn registro_adulterado(
    p: &Projeto,
    d: Id<Desenho2D>,
    adulterar: impl FnOnce(&mut AlteracaoDesenho),
) -> Registro {
    let (_, r) = p
        .clone()
        .transacao("mover", |tx| {
            tx.alterar(d, |x: &mut Desenho2D| {
                if let Forma2D::Linha(l) = &mut x.documento.modelo[1].forma {
                    l.inicio.x += 1.0;
                }
            })
        })
        .unwrap();
    let mut a = diferenca_de(&r);
    adulterar(&mut a);
    let json = serde_json::to_string(&Registro {
        nome: "adulterado".into(),
        alteracoes: vec![Alteracao::DiferencaDesenho(Box::new(a))],
    })
    .unwrap();
    serde_json::from_str(&json).unwrap()
}

/// O projeto continua válido por inteiro e igual ao que era (a transação recusada não mexe).
fn recusado_sem_mudar(p: &mut Projeto, r: &Registro) {
    let antes = p.clone();
    assert!(p.aplicar(r).is_err(), "devia recusar o registro adulterado");
    assert!(*p == antes, "a recusa mudou o projeto");
    assert_eq!(p.validar(), Ok(()));
}

#[test]
fn alterado_que_troca_o_id_por_outro_do_desenho_e_recusado() {
    let (mut p, d) = projeto_com_desenho(5);
    let r = registro_adulterado(&p, d, |a| {
        // O "depois" do alterado passa a ter o Id de outra linha (a 1): Id repetido.
        a.documento.modelo.alterados[0].delta.depois.id = id(1);
    });
    recusado_sem_mudar(&mut p, &r);
}

#[test]
fn alterado_que_troca_o_id_deixa_cota_orfa_e_e_recusado() {
    let (mut p, d) = projeto_com_desenho(5);
    // A cota (id 9 000 000) está ligada à linha 1, que fica no índice 0: mover a de índice 1
    // e trocar o Id da linha 2 por um novo não deixa órfã; troca-se, então, o da linha ligada.
    let (_, r) = p
        .clone()
        .transacao("mover", |tx| {
            tx.alterar(d, |x: &mut Desenho2D| {
                if let Forma2D::Linha(l) = &mut x.documento.modelo[0].forma {
                    l.inicio.x += 1.0;
                }
            })
        })
        .unwrap();
    let mut a = diferenca_de(&r);
    a.documento.modelo.alterados[0].delta.depois.id = id(77);
    let r = Registro {
        nome: "adulterado".into(),
        alteracoes: vec![Alteracao::DiferencaDesenho(Box::new(a))],
    };
    recusado_sem_mudar(&mut p, &r);
}

#[test]
fn alterado_que_troca_o_id_em_bloco_e_folha_e_recusado() {
    let mut doc = Documento2D::novo();
    let mut bloco = Bloco::novo("B");
    bloco.entidades.push(linha(1, 0.0));
    bloco.entidades.push(linha(2, 5.0));
    doc.blocos.push(bloco);
    let mut folha = Folha::nova("F");
    folha.entidades.push(linha(3, 0.0));
    folha.entidades.push(linha(4, 5.0));
    doc.folhas.push(folha);
    let mut p = Projeto::novo("blocos");
    let (d, _) = p
        .transacao("novo", |tx| {
            Ok(tx.inserir(Desenho2D {
                dono: DonoDesenho::Projeto,
                nome: "D".into(),
                documento: doc,
                origem: modelo::OrigemDesenho::Livre,
            }))
        })
        .unwrap();
    let mover = |p: &Projeto, no_bloco: bool| {
        let (_, r) = p
            .clone()
            .transacao("mover", |tx| {
                tx.alterar(d, |x: &mut Desenho2D| {
                    let lista = if no_bloco {
                        &mut x.documento.blocos[0].entidades
                    } else {
                        &mut x.documento.folhas[0].entidades
                    };
                    if let Forma2D::Linha(l) = &mut lista[1].forma {
                        l.inicio.x += 1.0;
                    }
                })
            })
            .unwrap();
        diferenca_de(&r)
    };
    let como_registro = |a: AlteracaoDesenho| -> Registro {
        let json = serde_json::to_string(&Registro {
            nome: "adulterado".into(),
            alteracoes: vec![Alteracao::DiferencaDesenho(Box::new(a))],
        })
        .unwrap();
        serde_json::from_str(&json).unwrap()
    };
    // Bloco.
    let mut a = mover(&p, true);
    a.documento.blocos.alterados[0].delta.entidades.alterados[0]
        .delta
        .depois
        .id = id(1);
    recusado_sem_mudar(&mut p, &como_registro(a));
    // Folha.
    let mut a = mover(&p, false);
    a.documento.folhas.alterados[0].delta.entidades.alterados[0]
        .delta
        .depois
        .id = id(3);
    recusado_sem_mudar(&mut p, &como_registro(a));
}

#[test]
fn alterado_que_troca_o_nome_da_camada_e_recusado() {
    let mut doc = Documento2D::novo();
    doc.camadas.push(Camada::nova("A"));
    doc.camadas.push(Camada::nova("B"));
    let mut p = Projeto::novo("camadas");
    let (d, _) = p
        .transacao("novo", |tx| {
            Ok(tx.inserir(Desenho2D {
                dono: DonoDesenho::Projeto,
                nome: "D".into(),
                documento: doc,
                origem: modelo::OrigemDesenho::Livre,
            }))
        })
        .unwrap();
    let (_, r) = p
        .clone()
        .transacao("cor", |tx| {
            tx.alterar(d, |x: &mut Desenho2D| {
                let c = x
                    .documento
                    .camadas
                    .iter_mut()
                    .find(|c| c.nome == "B")
                    .unwrap();
                c.congelada = !c.congelada;
            })
        })
        .unwrap();
    let mut a = diferenca_de(&r);
    // O "depois" da camada B passa a se chamar "A": nome repetido.
    a.documento.camadas.alterados[0].delta.depois.nome = "A".into();
    let json = serde_json::to_string(&Registro {
        nome: "adulterado".into(),
        alteracoes: vec![Alteracao::DiferencaDesenho(Box::new(a))],
    })
    .unwrap();
    let r: Registro = serde_json::from_str(&json).unwrap();
    recusado_sem_mudar(&mut p, &r);
}

/// Revisão do PR 36, M1: tamanhos hostis no JSON do diário (`depois` no máximo) são recusados
/// pela transação, sem pânico (nem em depuração) e sem mudar o projeto.
#[test]
fn diferenca_com_tamanhos_hostis_e_recusada_sem_panico() {
    let (p, d) = projeto_com_desenho(20);
    let u = d.uuid();
    let ponto = r#"{"id":"00000000-0000-0000-0000-000000000001","comuns":{},"forma":"ponto","posicao":{"x":0.0,"y":0.0,"z":0.0}}"#;
    let maximo = usize::MAX;
    let casos = [
        format!(r#"{{"antes":21,"depois":{maximo},"removidos":[{{"de":0,"valor":{ponto}}}]}}"#),
        format!(r#"{{"antes":{maximo},"depois":0,"removidos":[{{"de":0,"valor":{ponto}}}]}}"#),
        format!(r#"{{"antes":21,"depois":{maximo},"inseridos":[{{"em":0,"valor":{ponto}}}]}}"#),
    ];
    for (k, lista) in casos.iter().enumerate() {
        let json = format!(
            r#"{{"nome":"h","alteracoes":[{{"tabela":"diferenca_desenho","id":"{u}","documento":{{"modelo":{lista}}}}}]}}"#
        );
        let r: Registro = serde_json::from_str(&json).expect("o JSON é bem formado");
        let mut q = p.clone();
        assert!(q.aplicar(&r).is_err(), "caso {k}");
        assert!(q == p, "caso {k}: a recusa mudou o projeto");
        // E o inverso do hostil também não entra em pânico.
        let mut q = p.clone();
        assert!(q.aplicar(&r.inverso()).is_err(), "caso {k} (inverso)");
    }
}
