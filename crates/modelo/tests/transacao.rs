//! Transação: registro, reversão byte a byte, aplicar registro e remoção em cascata.

mod comum;

use comum::*;
use modelo::*;

#[test]
fn sucesso_gera_registro_correto() {
    let mut p = exemplo();
    let antes_lateral = p.obter(id::<Chapa>(LATERAL)).cloned();
    let (novo_id, reg) = p
        .transacao("editar", |tx| {
            // Várias alterações do mesmo objeto viram uma entrada só.
            tx.alterar(id::<Chapa>(LATERAL), |c| c.comprimento = mm(700.0))?;
            tx.alterar(id::<Chapa>(LATERAL), |c| c.comprimento = mm(710.0))?;
            // Alteração que volta ao valor original não gera entrada.
            tx.alterar(id::<Ambiente>(COZINHA), |a| a.nome = "Outro".into())?;
            tx.alterar(id::<Ambiente>(COZINHA), |a| a.nome = "Cozinha".into())?;
            // Inserção e remoção.
            let e = tx.inserir(Etiqueta {
                nome: "Nova".into(),
                cor: [1, 2, 3],
                visivel: false,
            });
            tx.remover(id::<Abertura>(JANELA))?;
            Ok(e)
        })
        .unwrap();

    assert_eq!(reg.nome, "editar");
    assert_eq!(reg.alteracoes.len(), 3, "{reg:#?}");
    match &reg.alteracoes[0] {
        Alteracao::Chapas(e) => {
            assert_eq!(e.id, id(LATERAL));
            assert_eq!(e.antes, antes_lateral);
            assert_eq!(e.depois.as_ref().unwrap().comprimento, mm(710.0));
        }
        outro => panic!("{outro:?}"),
    }
    match &reg.alteracoes[1] {
        Alteracao::Etiquetas(e) => {
            assert_eq!(e.id, novo_id);
            assert!(e.antes.is_none());
            assert_eq!(e.depois.as_ref().unwrap().nome, "Nova");
        }
        outro => panic!("{outro:?}"),
    }
    match &reg.alteracoes[2] {
        Alteracao::Aberturas(e) => {
            assert_eq!(e.antes, Some(janela()));
            assert!(e.depois.is_none());
        }
        outro => panic!("{outro:?}"),
    }
    assert!(p.etiquetas().contem(novo_id));
    assert!(!p.aberturas().contem(id(JANELA)));
    assert_eq!(
        reg.objetos().collect::<Vec<_>>(),
        vec![
            IdQualquer::de(id::<Chapa>(LATERAL)),
            IdQualquer::de(novo_id),
            IdQualquer::de(id::<Abertura>(JANELA)),
        ]
    );
}

#[test]
fn transacao_sem_mudanca_gera_registro_vazio() {
    let mut p = exemplo();
    let ((), reg) = p
        .transacao("nada", |tx| {
            tx.alterar(id::<Movel>(BALCAO), |_| ())?;
            Ok(())
        })
        .unwrap();
    assert!(reg.e_vazio());
}

#[test]
fn meta_entra_no_registro() {
    let mut p = exemplo();
    let ((), reg) = p
        .transacao("renomear", |tx| {
            tx.alterar_meta(|m| m.nome = "Casa".into());
            Ok(())
        })
        .unwrap();
    assert_eq!(reg.alteracoes.len(), 1);
    assert!(
        matches!(&reg.alteracoes[0], Alteracao::Meta { antes, depois }
        if antes.nome == "Apartamento 101" && depois.nome == "Casa")
    );
}

#[test]
fn erro_no_fecho_restaura_byte_a_byte() {
    let mut p = exemplo();
    let antes = json(&p);
    let erro = p
        .transacao("falha", |tx| -> Result<(), Erro> {
            tx.alterar_meta(|m| m.nome = "mudou".into());
            tx.alterar(id::<Chapa>(LATERAL), |c| c.usinagens.clear())?;
            tx.remover(id::<Abertura>(JANELA))?;
            tx.inserir(ambiente());
            tx.remover_movel_em_cascata(id(BALCAO))?;
            Err(Erro::Recusado("o usuário cancelou".into()))
        })
        .unwrap_err();
    assert_eq!(erro, Erro::Recusado("o usuário cancelou".into()));
    assert_eq!(json(&p), antes);
    assert_eq!(p, exemplo());
}

#[test]
fn erro_de_validacao_restaura_byte_a_byte() {
    let mut p = exemplo();
    let antes = json(&p);
    let erro = p
        .transacao("invalida", |tx| {
            tx.alterar(id::<Chapa>(PORTA), |c| c.comprimento = mm(1.0))?;
            tx.remover(id::<Material>(MDF15))?;
            Ok(())
        })
        .unwrap_err();
    assert!(matches!(erro, Erro::ObjetoReferenciado { .. }), "{erro}");
    assert_eq!(json(&p), antes);
}

#[test]
fn operacoes_em_objeto_inexistente() {
    let mut p = exemplo();
    let falta = id::<Parede>(999);
    for erro in [
        p.transacao("a", |tx| tx.alterar(falta, |_| ()))
            .unwrap_err(),
        p.transacao("b", |tx| tx.remover(falta).map(|_| ()))
            .unwrap_err(),
        p.transacao("c", |tx| tx.substituir(falta, parede()).map(|_| ()))
            .unwrap_err(),
    ] {
        assert_eq!(
            erro,
            Erro::ObjetoInexistente {
                objeto: IdQualquer::de(falta)
            }
        );
    }
    let erro = p
        .transacao("d", |tx| tx.inserir_com_id(id(PAREDE), parede()))
        .unwrap_err();
    assert!(matches!(erro, Erro::IdRepetido { .. }));
    assert_eq!(p, exemplo());
}

#[test]
fn substituir_devolve_anterior() {
    let mut p = exemplo();
    let (anterior, reg) = p
        .transacao("trocar", |tx| {
            let mut a = ambiente();
            a.nome = "Sala".into();
            tx.substituir(id(COZINHA), a)
        })
        .unwrap();
    assert_eq!(
        anterior,
        Ambiente {
            codigo: 1,
            ..ambiente()
        }
    );
    assert_eq!(reg.alteracoes.len(), 1);
    assert_eq!(p.obter(id::<Ambiente>(COZINHA)).unwrap().nome, "Sala");
}

#[test]
fn tx_le_o_estado_atual() {
    let mut p = exemplo();
    p.transacao("ler", |tx| {
        tx.alterar(id::<Ambiente>(COZINHA), |a| a.ordem = 9)?;
        assert_eq!(tx.obter(id::<Ambiente>(COZINHA)).unwrap().ordem, 9);
        assert_eq!(tx.projeto().ambientes().len(), 1);
        assert_eq!(
            tx.projeto().obter(id::<Ambiente>(COZINHA)).unwrap().ordem,
            9
        );
        Ok(())
    })
    .unwrap();
}

#[test]
fn aplicar_registro_refaz_e_inverso_desfaz() {
    let original = exemplo();
    let mut p = original.clone();
    let ((), reg) = p
        .transacao("mexer", |tx| {
            tx.alterar(id::<Movel>(BALCAO), |m| m.nome = "Balcão novo".into())?;
            tx.remover(id::<Abertura>(JANELA))?;
            tx.inserir_com_id(id(777), etiqueta())?;
            tx.alterar_meta(|m| m.cliente = None);
            Ok(())
        })
        .unwrap();
    let depois = p.clone();

    let feito = p.aplicar(&reg.inverso()).unwrap();
    assert_eq!(p, original);
    assert_eq!(feito, reg.inverso());

    p.aplicar(&reg).unwrap();
    assert_eq!(p, depois);

    // Aplicar de novo não confere: o estado já é o "depois".
    let erro = p.aplicar(&reg).unwrap_err();
    assert!(matches!(erro, Erro::RegistroNaoConfere { .. }), "{erro}");
    assert_eq!(p, depois);
}

#[test]
fn registro_gravado_e_reaplicado_em_outra_copia() {
    // Simula o arquivo de recuperação: grava o registro em JSON e aplica numa cópia.
    let mut a = exemplo();
    let mut b = exemplo();
    let ((), reg) = a
        .transacao("mover", |tx| {
            tx.alterar(id::<Movel>(BALCAO), |m| {
                m.posicao = Transformacao::translacao(10.0, 20.0, 0.0);
            })
        })
        .unwrap();
    let texto = serde_json::to_string(&reg).unwrap();
    let lido: Registro = serde_json::from_str(&texto).unwrap();
    b.aplicar(&lido).unwrap();
    assert_eq!(a, b);
}

#[test]
fn fundir_registros() {
    let mut p = exemplo();
    let original = p.clone();
    let mut passo = Registro::vazio("arrastar");
    for x in 1..=50 {
        let ((), r) = p
            .transacao("mover", |tx| {
                tx.alterar(id::<Movel>(BALCAO), |m| {
                    m.posicao = Transformacao::translacao(f64::from(x), 0.0, 0.0);
                })
            })
            .unwrap();
        passo.fundir(r).unwrap();
    }
    assert_eq!(passo.nome, "arrastar");
    assert_eq!(passo.alteracoes.len(), 1);
    let Alteracao::Moveis(e) = &passo.alteracoes[0] else {
        panic!()
    };
    assert_eq!(e.antes.as_ref().unwrap().posicao, movel().posicao);
    assert_eq!(
        e.depois.as_ref().unwrap().posicao,
        Transformacao::translacao(50.0, 0.0, 0.0)
    );
    p.aplicar(&passo.inverso()).unwrap();
    assert_eq!(p, original);

    // Ida e volta ao mesmo estado some na fusão.
    let mut p = exemplo();
    let ((), r1) = p
        .transacao("a", |tx| {
            tx.alterar(id::<Ambiente>(COZINHA), |a| a.ordem = 5)
        })
        .unwrap();
    let ((), r2) = p
        .transacao("b", |tx| {
            tx.alterar(id::<Ambiente>(COZINHA), |a| a.ordem = 1)
        })
        .unwrap();
    let mut r = r1;
    r.fundir(r2).unwrap();
    assert!(r.e_vazio());

    // Inserir e depois remover no passo seguinte também some.
    let mut p = exemplo();
    let (e, r1) = p.transacao("a", |tx| Ok(tx.inserir(etiqueta()))).unwrap();
    let ((), r2) = p.transacao("b", |tx| tx.remover(e).map(|_| ())).unwrap();
    let mut r = r1;
    r.fundir(r2).unwrap();
    assert!(r.e_vazio());
}

#[test]
fn fundir_confere_a_continuidade() {
    // Dois registros do mesmo objeto que não se seguem (feitos em cópias diferentes).
    let mut p = exemplo();
    let ((), r1) = p
        .transacao("a", |tx| {
            tx.alterar(id::<Ambiente>(COZINHA), |a| a.ordem = 5)
        })
        .unwrap();
    let mut q = exemplo();
    let ((), r_outro) = q
        .transacao("b", |tx| {
            tx.alterar(id::<Ambiente>(COZINHA), |a| a.ordem = 7)
        })
        .unwrap();
    let mut f = r1.clone();
    let erro = f.fundir(r_outro).unwrap_err();
    assert_eq!(
        erro,
        Erro::RegistrosDesconexos {
            objeto: IdQualquer::de(id::<Ambiente>(COZINHA))
        }
    );
    assert_eq!(f, r1, "o registro fica como estava");

    // Objetos diferentes não têm o que conferir; os dados gerais também são conferidos.
    let ((), r_meta) = q
        .transacao("c", |tx| {
            tx.alterar_meta(|m| m.nome = "Outro".into());
            Ok(())
        })
        .unwrap();
    let mut f = r1.clone();
    f.fundir(r_meta.clone()).unwrap();
    assert_eq!(f.alteracoes.len(), 2);
    let erro = f.fundir(r_meta).unwrap_err();
    assert_eq!(
        erro,
        Erro::RegistrosDesconexos {
            objeto: IdQualquer::meta()
        }
    );
}

#[test]
fn panico_no_fecho_reverte_o_projeto() {
    let mut p = exemplo();
    let antes = json(&p);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = p.transacao("x", |tx| -> Result<(), Erro> {
            tx.alterar_meta(|m| m.nome = "mudou".into());
            tx.remover(id::<Material>(MDF15))?;
            tx.inserir(etiqueta());
            panic!("bug no comando");
        });
    }));
    assert!(r.is_err());
    assert_eq!(json(&p), antes);
    assert_eq!(p, exemplo());
    p.validar().unwrap();
}

#[test]
fn panico_dentro_de_alterar_reverte_o_projeto() {
    let mut p = exemplo();
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = p.transacao("x", |tx| -> Result<(), Erro> {
            tx.alterar(id::<Chapa>(LATERAL), |c| c.usinagens.clear())?;
            tx.alterar(id::<Chapa>(PORTA), |c| {
                c.comprimento = mm(-1.0);
                panic!("bug no meio da alteração");
            })?;
            Ok(())
        });
    }));
    assert!(r.is_err());
    assert_eq!(p, exemplo());
    p.validar().unwrap();
    // O projeto continua utilizável depois.
    p.transacao("depois", |tx| {
        tx.alterar(id::<Ambiente>(COZINHA), |a| a.ordem = 3)
    })
    .unwrap();
}

#[test]
fn vista_da_transacao_le_o_estado_atual() {
    let mut p = exemplo();
    p.transacao("ler", |tx| {
        tx.remover(id::<Abertura>(JANELA))?;
        let vista = tx.projeto();
        assert!(!vista.aberturas().contem(id(JANELA)));
        assert!(!vista.existe(IdQualquer::de(id::<Abertura>(JANELA))));
        assert_eq!(vista.chapas_do_movel(id(BALCAO)).count(), 3);
        assert_eq!(vista.ferragens_do_movel(id(BALCAO)).count(), 1);
        assert_eq!(vista.tabela::<Material>().len(), 5);
        assert_eq!(vista.meta().nome, "Apartamento 101");
        Ok(())
    })
    .unwrap();
    // Fora da transação, a mesma vista a partir do projeto.
    assert_eq!(p.vista().aberturas().len(), 0);
}

/// Um aviso aceito que cita só a chapa dada.
fn aviso_sobre(chapa: Id<Chapa>) -> AvisoAceito {
    AvisoAceito {
        codigo: "VAO_DE_PRATELEIRA".into(),
        objetos: vec![RefObjeto::Chapa(chapa)],
        impressao: 1,
    }
}

#[test]
fn remocao_em_cascata_de_chapa() {
    let mut p = exemplo();
    let so_lateral = id::<AvisoAceito>(600);
    let so_nicho = id::<AvisoAceito>(601);
    p.transacao("avisos", |tx| {
        tx.inserir_com_id(so_lateral, aviso_sobre(id(LATERAL)))?;
        tx.inserir_com_id(so_nicho, aviso_sobre(id(NICHO)))
    })
    .unwrap();
    let antes = p.clone();

    // Sem a cascata, remover a lateral é recusado (a ferragem e os avisos a usam).
    let erro = p
        .transacao("só a chapa", |tx| {
            tx.remover(id::<Chapa>(LATERAL)).map(drop)
        })
        .unwrap_err();
    assert!(matches!(erro, Erro::ObjetoReferenciado { .. }), "{erro}");

    let ((), reg) = p
        .transacao("apagar lateral", |tx| {
            tx.remover_chapa_em_cascata(id(LATERAL))
        })
        .unwrap();
    assert!(!p.chapas().contem(id(LATERAL)));
    // A dobradiça unia a lateral: sai inteira.
    assert!(!p.ferragens().contem(id(DOBRADICA_APLICADA)));
    // Os avisos que citavam a lateral (ou a dobradiça) saem; o do nicho fica.
    assert!(!p.avisos_aceitos().contem(id(AVISO)));
    assert!(!p.avisos_aceitos().contem(so_lateral));
    assert!(p.avisos_aceitos().contem(so_nicho));
    assert!(p.chapas().contem(id(PORTA)));
    // chapa + ferragem + 2 avisos
    assert_eq!(reg.alteracoes.len(), 4, "{reg:#?}");
    p.aplicar(&reg.inverso()).unwrap();
    assert_eq!(p, antes);
}

#[test]
fn remocao_em_cascata_de_ferragem() {
    let mut p = exemplo();
    let ((), reg) = p
        .transacao("apagar dobradiça", |tx| {
            tx.remover_ferragem_em_cascata(id(DOBRADICA_APLICADA))
        })
        .unwrap();
    assert!(!p.ferragens().contem(id(DOBRADICA_APLICADA)));
    // A lateral fica, sem o furo da dobradiça; as outras usinagens ficam.
    let lateral = p.obter(id::<Chapa>(LATERAL)).unwrap();
    assert_eq!(lateral.usinagens, lateral_sem_furo_de_ferragem());
    // O aviso aceito citava a dobradiça.
    assert!(!p.avisos_aceitos().contem(id(AVISO)));
    // ferragem + lateral + aviso
    assert_eq!(reg.alteracoes.len(), 3, "{reg:#?}");
    p.aplicar(&reg.inverso()).unwrap();
    assert_eq!(p, exemplo());
}

fn lateral_sem_furo_de_ferragem() -> Vec<Usinagem> {
    let mut u = lateral().usinagens;
    u.retain(|u| !matches!(u.origem(), OrigemUsinagem::Ferragem(_)));
    u
}

#[test]
fn remocao_em_cascata_de_movel() {
    let mut p = exemplo();
    // Uma ferragem de outro móvel que une uma chapa do balcão, e uma usinagem dela numa
    // chapa do outro móvel.
    let outro = id::<Movel>(400);
    let chapa_outra = id::<Chapa>(401);
    let ferragem_outra = id::<FerragemAplicada>(402);
    p.transacao("preparar", |tx| {
        let mut m = movel();
        m.nome = "Aéreo".into();
        m.receita = None;
        m.ajustes.clear();
        tx.inserir_com_id(outro, m)?;
        let mut c = nicho();
        c.movel = outro;
        c.usinagens.push(Usinagem::Furo {
            face: Face::Verso,
            x: mm(10.0),
            y: mm(10.0),
            diametro: mm(5.0),
            profundidade: mm(10.0),
            passante: false,
            escareado: false,
            origem: OrigemUsinagem::Ferragem(ferragem_outra),
        });
        tx.inserir_com_id(chapa_outra, c)?;
        let mut f = dobradica_aplicada();
        f.movel = outro;
        f.origem = Origem::Manual;
        f.chapas = vec![chapa_outra, id(LATERAL)];
        tx.inserir_com_id(ferragem_outra, f)?;
        Ok(())
    })
    .unwrap();

    // Remover só o móvel é recusado (ainda tem chapas).
    let erro = p
        .transacao("só o móvel", |tx| {
            tx.remover(id::<Movel>(BALCAO)).map(|_| ())
        })
        .unwrap_err();
    assert!(matches!(erro, Erro::ObjetoReferenciado { .. }), "{erro}");

    let ((), reg) = p
        .transacao("apagar balcão", |tx| {
            tx.remover_movel_em_cascata(id(BALCAO))
        })
        .unwrap();
    assert!(!p.moveis().contem(id(BALCAO)));
    assert_eq!(p.chapas_do_movel(id(BALCAO)).count(), 0);
    assert_eq!(p.ferragens_do_movel(id(BALCAO)).count(), 0);
    assert!(!p.ferragens().contem(ferragem_outra));
    assert!(p.avisos_aceitos().is_empty());
    let c = p.obter(chapa_outra).unwrap();
    assert_eq!(c.usinagens, nicho().usinagens);
    assert!(p.moveis().contem(outro));
    // móvel + 3 chapas + ferragem + ferragem do outro + aviso + chapa do outro alterada
    assert_eq!(reg.alteracoes.len(), 8, "{reg:#?}");
}

#[test]
fn remocao_em_cascata_de_ambiente() {
    let mut p = exemplo();
    let ((), reg) = p
        .transacao("apagar cozinha", |tx| {
            tx.remover_ambiente_em_cascata(id(COZINHA))
        })
        .unwrap();
    assert!(p.ambientes().is_empty());
    assert!(p.paredes().is_empty());
    assert!(p.aberturas().is_empty());
    assert!(p.moveis().is_empty());
    assert!(p.chapas().is_empty());
    assert!(p.ferragens().is_empty());
    assert!(p.malhas().is_empty());
    assert!(p.avisos_aceitos().is_empty());
    // O desenho do projeto fica; o do ambiente sai.
    assert_eq!(p.desenhos().len(), 1);
    assert!(p.desenhos().contem(id(FOLHA)));
    // A cena fica, mostrando o projeto inteiro.
    assert_eq!(p.obter(id::<Cena>(CENA)).unwrap().ambiente, None);
    // Catálogo e etiquetas ficam.
    assert_eq!(p.materiais().len(), 5);
    assert_eq!(p.etiquetas().len(), 1);
    // Desfazer devolve tudo.
    p.aplicar(&reg.inverso()).unwrap();
    assert_eq!(p, exemplo());
}

#[test]
fn cascata_de_objeto_inexistente() {
    let mut p = exemplo();
    let antes = json(&p);
    let falta = |t: NomeTabela| IdQualquer {
        tabela: t,
        id: Uuid::from_u128(12345),
    };
    assert_eq!(
        p.transacao("x", |tx| tx.remover_movel_em_cascata(id(12345))),
        Err(Erro::ObjetoInexistente {
            objeto: falta(NomeTabela::Moveis)
        })
    );
    assert_eq!(
        p.transacao("x", |tx| tx.remover_ambiente_em_cascata(id(12345))),
        Err(Erro::ObjetoInexistente {
            objeto: falta(NomeTabela::Ambientes)
        })
    );
    assert_eq!(
        p.transacao("x", |tx| tx.remover_chapa_em_cascata(id(12345))),
        Err(Erro::ObjetoInexistente {
            objeto: falta(NomeTabela::Chapas)
        })
    );
    assert_eq!(
        p.transacao("x", |tx| tx.remover_ferragem_em_cascata(id(12345))),
        Err(Erro::ObjetoInexistente {
            objeto: falta(NomeTabela::Ferragens)
        })
    );
    // Cascata que falha depois de mudanças parciais também não deixa rastro.
    assert!(
        p.transacao("x", |tx| {
            tx.remover_movel_em_cascata(id(BALCAO))?;
            tx.remover_ferragem_em_cascata(id(12345))
        })
        .is_err()
    );
    assert_eq!(json(&p), antes);
    assert_eq!(p, exemplo());
}
