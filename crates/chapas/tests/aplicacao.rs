//! recalcular_movel, desfazer pelo Historico, idempotência e comparar_movel.

mod comum;

use std::collections::BTreeMap;

use chapas::{
    ErroAplicacao, IdsSequenciais, aplicar_ferragem_no_projeto, comparar_movel, recalcular_movel,
};
use comum::*;
use modelo::*;

fn balcao() -> Receita {
    chapas::pontos_de_partida::balcao(&materiais_partida(), &ferragens_partida())
}

fn ids_por_chave(p: &Projeto) -> BTreeMap<Chave, Id<Chapa>> {
    p.chapas_do_movel(id(MOVEL))
        .filter_map(|(i, c)| c.chave().map(|k| (k.clone(), i)))
        .collect()
}

fn mudar_receita(p: &mut Projeto, f: impl FnOnce(&mut Receita)) {
    p.transacao("mudar receita", |tx| {
        tx.alterar(id::<Movel>(MOVEL), |m| {
            if let Some(r) = m.receita.as_mut() {
                f(r);
            }
        })
    })
    .expect("mudar receita");
}

#[test]
fn recalcular_e_desfazer() {
    let mut p = projeto_com(Some(balcao()));
    let antes = p.clone();
    let mut hist = Historico::novo(50);
    let mut ids = IdsSequenciais::novo(INICIO_IDS);
    let (resumo, reg) = recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("recalcular");
    hist.registrar(reg);
    assert_eq!(resumo.chapas_novas.len(), 10);
    assert_eq!(resumo.ferragens_novas.len(), 28);
    // O ponto de partida já grava a versão atual do motor.
    assert!(!resumo.motor_muda);
    assert!(resumo.pendencias.is_empty());
    assert_eq!(p.chapas_do_movel(id(MOVEL)).count(), 10);
    assert_eq!(p.ferragens_do_movel(id(MOVEL)).count(), 28);
    assert_ne!(p, antes);
    hist.desfazer(&mut p).expect("desfazer");
    assert_eq!(p, antes);
    hist.refazer(&mut p).expect("refazer");
    assert_eq!(p.chapas_do_movel(id(MOVEL)).count(), 10);
}

#[test]
fn idempotente_e_mantem_ids() {
    let mut p = projeto_com(Some(balcao()));
    let mut ids = IdsSequenciais::novo(INICIO_IDS);
    recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("1º");
    let depois_1 = p.clone();
    let (resumo, _) = recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("2º");
    assert!(resumo.e_vazio(), "{resumo:?}");
    assert!(!resumo.motor_muda);
    assert_eq!(p, depois_1);
    assert!(comparar_movel(&p, id(MOVEL)).expect("comparar").e_vazio());
}

#[test]
fn mudar_largura_altera_e_mantem_ids() {
    let mut p = projeto_com(Some(balcao()));
    let mut ids = IdsSequenciais::novo(INICIO_IDS);
    recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("1º");
    let ids_antes = ids_por_chave(&p);
    mudar_receita(&mut p, |r| r.trechos[0].caixa.largura = mm(900.0));
    let copia = p.clone();
    let dif = comparar_movel(&p, id(MOVEL)).expect("comparar");
    assert_eq!(p, copia, "comparar não grava nada");
    assert!(!dif.e_vazio());
    assert!(dif.chapas_novas.is_empty() && dif.chapas_removidas.is_empty());
    // Só a lateral esquerda fica igual: a direita anda 100 em X; base, travessas, fundo,
    // rodapé, prateleira e portas mudam de medida.
    assert_eq!(dif.chapas_alteradas.len(), 9, "{:?}", dif.chapas_alteradas);
    assert!(
        !dif.chapas_alteradas
            .contains(&Chave::nova(0, Papel::LateralEsquerda, 0))
    );
    let (resumo, _) = recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("2º");
    assert_eq!(resumo.chapas_alteradas, dif.chapas_alteradas);
    assert_eq!(ids_por_chave(&p), ids_antes);
    let base = p
        .chapas_do_movel(id(MOVEL))
        .find(|(_, c)| c.papel == Papel::Base)
        .unwrap()
        .1;
    assert_eq!(base.comprimento, mm(870.0));
}

#[test]
fn ajuste_e_nome_e_etiquetas_sobrevivem() {
    let mut p = projeto_com(Some(balcao()));
    let mut ids = IdsSequenciais::novo(INICIO_IDS);
    recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("1º");
    let (base_id, _) = p
        .chapas_do_movel(id(MOVEL))
        .find(|(_, c)| c.papel == Papel::Base)
        .unwrap();
    p.transacao("nome", |tx| {
        tx.alterar(base_id, |c| c.nome = Some("Base do balcão".into()))
    })
    .unwrap();
    p.transacao("ajuste", |tx| {
        tx.alterar(id::<Movel>(MOVEL), |m| {
            m.ajustes.push(Ajuste {
                alvo: Alvo::Chapa(Chave::nova(0, Papel::Base, 0)),
                mudanca: Mudanca::Medida {
                    campo: Campo::Largura,
                    valor: Valor::Somar(mm(-20.0)),
                },
            })
        })
    })
    .unwrap();
    let (resumo, _) = recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("2º");
    // A base muda; as laterais também, porque os furos da junção com a base são
    // redistribuídos na profundidade nova.
    assert_eq!(
        resumo.chapas_alteradas,
        vec![
            Chave::nova(0, Papel::LateralEsquerda, 0),
            Chave::nova(0, Papel::LateralDireita, 0),
            Chave::nova(0, Papel::Base, 0),
        ]
    );
    let base = p.obter(base_id).unwrap();
    assert_eq!(base.largura, mm(540.0));
    assert_eq!(base.nome.as_deref(), Some("Base do balcão"));
}

#[test]
fn ferragem_manual_e_refeita_e_removida() {
    let mut p = projeto_com(Some(balcao()));
    let mut ids = IdsSequenciais::novo(INICIO_IDS);
    recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("1º");
    let (porta, _) = p
        .chapas_do_movel(id(MOVEL))
        .find(|(_, c)| c.chave() == Some(&Chave::nova(2, Papel::Porta, 1)))
        .unwrap();
    let (ap, _) =
        aplicar_ferragem_no_projeto(&mut p, &[porta], id(PUXADOR), mm(200.0), None, &mut ids)
            .expect("aplicar");
    let furos = |p: &Projeto| -> Vec<Usinagem> {
        p.obter(porta)
            .unwrap()
            .usinagens
            .iter()
            .filter(|u| matches!(u, Usinagem::Furo { origem: OrigemUsinagem::Ferragem(f), .. } if *f == ap.id))
            .cloned()
            .collect()
    };
    assert_eq!(furos(&p).len(), 2);
    // Recalcular sem mudança mantém a ferragem manual e os furos dela.
    let (r, _) = recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("2º");
    assert!(r.e_vazio(), "{r:?}");
    let antes = furos(&p);
    assert_eq!(antes.len(), 2);
    // A porta fica mais estreita: os furos da manual (no meio da largura) são refeitos.
    mudar_receita(&mut p, |r| r.trechos[0].caixa.largura = mm(700.0));
    let (r, _) = recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("3º");
    // A porta é gerada: a mudança aparece em chapas_alteradas (manuais_alterados é para
    // chapas sem chave).
    assert!(
        r.chapas_alteradas
            .contains(&Chave::nova(2, Papel::Porta, 1)),
        "{r:?}"
    );
    let depois = furos(&p);
    assert_eq!(depois.len(), 2);
    assert_ne!(depois, antes);
    assert!(p.obter(ap.id).is_some());
    // Sem frente, a porta some e a ferragem manual vai junto.
    mudar_receita(&mut p, |r| r.trechos[0].frentes.clear());
    let (r, _) = recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("4º");
    assert!(
        r.manuais_removidos.contains(&IdQualquer::de(ap.id)),
        "{r:?}"
    );
    assert!(p.obter(ap.id).is_none());
    assert!(p.obter(porta).is_none());
}

#[test]
fn movel_livre_e_inexistente() {
    let mut p = projeto_com(None);
    let mut ids = IdsSequenciais::novo(INICIO_IDS);
    assert!(matches!(
        recalcular_movel(&mut p, id(MOVEL), &mut ids),
        Err(ErroAplicacao::MovelLivre(_))
    ));
    assert!(matches!(
        comparar_movel(&p, id(999)),
        Err(ErroAplicacao::MovelInexistente(_))
    ));
}

/// O usuário aceita avisos sobre a prateleira e sobre um suporte dela; depois tira a
/// prateleira da receita. O recálculo funciona: os avisos aceitos que citavam o que saiu
/// saem junto, e o resumo conta quais foram. Desfazer traz tudo de volta.
#[test]
fn aviso_aceito_sobre_peca_que_sai_nao_trava_o_recalculo() {
    let mut p = projeto_com(Some(balcao()));
    let mut ids = IdsSequenciais::novo(INICIO_IDS);
    recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("1º");
    let prateleira = p
        .chapas_do_movel(id(MOVEL))
        .find(|(_, c)| c.papel == Papel::PrateleiraRegulavel)
        .map(|(i, _)| i)
        .expect("a prateleira");
    let suporte = p
        .ferragens_do_movel(id(MOVEL))
        .find(|(_, f)| f.chapas.contains(&prateleira))
        .map(|(i, _)| i)
        .expect("um suporte da prateleira");
    let lateral = p
        .chapas_do_movel(id(MOVEL))
        .find(|(_, c)| c.papel == Papel::LateralEsquerda)
        .map(|(i, _)| i)
        .expect("a lateral");
    let ((na_prateleira, no_suporte, na_lateral), _) = p
        .transacao("ciente", |tx| {
            Ok((
                tx.inserir(AvisoAceito {
                    codigo: "VAO_DE_PRATELEIRA".into(),
                    objetos: vec![RefObjeto::Chapa(prateleira)],
                    impressao: 1,
                }),
                tx.inserir(AvisoAceito {
                    codigo: "SUPORTE".into(),
                    objetos: vec![RefObjeto::Ferragem(suporte)],
                    impressao: 2,
                }),
                tx.inserir(AvisoAceito {
                    codigo: "LATERAL".into(),
                    objetos: vec![RefObjeto::Chapa(lateral)],
                    impressao: 3,
                }),
            ))
        })
        .expect("ciente");
    mudar_receita(&mut p, |r| {
        r.trechos[0].interior.conteudo = Conteudo::Livre(vec![])
    });
    let antes = p.clone();

    let (resumo, reg) = recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("recalcular");
    let mut esperados = vec![na_prateleira, no_suporte];
    esperados.sort();
    assert_eq!(resumo.avisos_aceitos_removidos, esperados);
    assert!(!resumo.e_vazio());
    assert!(p.obter(prateleira).is_none());
    assert!(p.obter(suporte).is_none());
    assert!(p.obter(na_prateleira).is_none());
    assert!(p.obter(no_suporte).is_none());
    // O aviso sobre a lateral, que fica, continua aceito.
    assert!(p.obter(na_lateral).is_some());
    assert!(
        p.chapas_do_movel(id(MOVEL))
            .all(|(_, c)| c.papel != Papel::PrateleiraRegulavel)
    );

    let mut hist = Historico::novo(10);
    hist.registrar(reg);
    hist.desfazer(&mut p).expect("desfazer");
    assert_eq!(p, antes);
}
