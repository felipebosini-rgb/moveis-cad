//! Propriedades da segunda revisão, com o gerador rico: toda pendência de "não foi gerado"
//! vira erro de verificação e vice-versa (N1, N3), e o `CH027` dispara exatamente quando o
//! recálculo mudaria o projeto (N4).

mod comum;

use std::cell::RefCell;
use std::collections::BTreeMap;

use chapas::verificacao::{Codigo, DestinoDaPendencia, Nivel, destino_da_pendencia};
use chapas::{
    IdsSequenciais, Pendencia, aplicar_ferragem_no_projeto, comparar_movel, recalcular_movel,
    verificar,
};
use comum::rica::{ReceitaRica, aplicar_tabela, montar_rica, receita_rica, resolver_ajustes};
use comum::*;
use modelo::*;
use proptest::prelude::*;
use proptest::test_runner::{Config, TestRunner};

/// O projeto com a receita rica, a tabela de dobradiças do caso e os ajustes do gerador,
/// recalculado; e as pendências do recálculo. `None` se a receita não gera.
fn projeto_rico(g: &ReceitaRica) -> Option<(Projeto, Vec<Pendencia>)> {
    let mut p = projeto_com(Some(montar_rica(g)));
    p.transacao("tabela", |tx| {
        for item in [DOBRADICA, DOBRADICA_EMBUTIDA] {
            tx.alterar(id::<ItemFerragem>(item), |it| aplicar_tabela(it, g.tabela))?;
        }
        Ok(())
    })
    .ok()?;
    recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(INICIO_IDS)).ok()?;
    let chapas: Vec<Chave> = p
        .chapas_do_movel(id(MOVEL))
        .filter_map(|(_, c)| c.chave().cloned())
        .collect();
    let ferragens: Vec<(ChaveFerragem, Medida)> = p
        .ferragens_do_movel(id(MOVEL))
        .filter_map(|(_, f)| f.chave().map(|k| (k.clone(), f.posicao)))
        .collect();
    let ajustes = resolver_ajustes(g, &chapas, &ferragens);
    p.transacao("ajustes", |tx| {
        tx.alterar(id::<Movel>(MOVEL), |m| m.ajustes = ajustes)
            .map(drop)
    })
    .ok()?;
    let (res, _) =
        recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(INICIO_IDS)).ok()?;
    Some((p, res.pendencias))
}

const fn nao_gerado(p: &Pendencia) -> bool {
    !matches!(
        destino_da_pendencia(p.codigo),
        DestinoDaPendencia::Informativa
    )
}

#[derive(Default)]
struct Contagem {
    casos: u32,
    sem_pendencia: u32,
    com_nao_gerado: u32,
    sem_erro: u32,
    por_codigo: BTreeMap<String, u32>,
}

/// N1 e N3, recíproca: há pendência classificada como "não gerado" ⇒ `verificar` devolve ao
/// menos um erro; sem nenhum erro ⇒ nenhuma pendência dessas. E logo depois do recálculo nunca
/// há `CH027`.
#[test]
fn pendencia_de_nao_gerado_e_erro_e_sem_erro_nao_ha_pendencia() {
    const CASOS: u32 = 1500;
    let mut runner = TestRunner::new(Config {
        cases: CASOS,
        failure_persistence: None,
        ..Config::default()
    });
    let cont = RefCell::new(Contagem::default());
    let resultado = runner.run(&receita_rica(), |g| {
        let Some((p, pend)) = projeto_rico(&g) else {
            return Ok(());
        };
        let achados = verificar(&p);
        let tem_erro = achados.iter().any(|a| a.nivel == Nivel::Erro);
        let faltas: Vec<&Pendencia> = pend.iter().filter(|x| nao_gerado(x)).collect();
        {
            let mut c = cont.borrow_mut();
            c.casos += 1;
            if pend.is_empty() {
                c.sem_pendencia += 1;
            }
            if !faltas.is_empty() {
                c.com_nao_gerado += 1;
            }
            if !tem_erro {
                c.sem_erro += 1;
            }
            let mut codigos: Vec<String> =
                faltas.iter().map(|x| format!("{:?}", x.codigo)).collect();
            codigos.sort();
            codigos.dedup();
            for k in codigos {
                *c.por_codigo.entry(k).or_default() += 1;
            }
        }
        prop_assert!(
            faltas.is_empty() || tem_erro,
            "pendência de não gerado sem erro: {faltas:?}"
        );
        prop_assert!(
            tem_erro || faltas.is_empty(),
            "sem erro, mas com pendência de não gerado: {faltas:?}"
        );
        prop_assert!(
            achados
                .iter()
                .all(|a| a.codigo != Codigo::MovelNaoRecalculado),
            "CH027 logo depois do recálculo"
        );
        Ok(())
    });
    let c = cont.into_inner();
    println!(
        "recíproca: {} casos gerados, {} sem pendência, {} com pendência de não gerado, {} sem \
         nenhum erro; casos por código: {:?}",
        c.casos, c.sem_pendencia, c.com_nao_gerado, c.sem_erro, c.por_codigo
    );
    if let Err(e) = resultado {
        panic!("{e}");
    }
    // O teste exercita os dois lados.
    assert!(
        c.com_nao_gerado * 10 >= c.casos,
        "poucos casos com pendência"
    );
    assert!(c.sem_erro * 10 >= c.casos, "poucos casos sem erro");
}

/// Uma mudança feita no projeto sem recalcular.
fn mudar(p: &mut Projeto, qual: u8, valor: u16) {
    let delta = mm(f64::from(valor % 400) - 200.0);
    let chapas: Vec<Id<Chapa>> = p.chapas_do_movel(id(MOVEL)).map(|(i, _)| i).collect();
    let chaves: Vec<Chave> = p
        .chapas_do_movel(id(MOVEL))
        .filter_map(|(_, c)| c.chave().cloned())
        .collect();
    let ferragens: Vec<Id<FerragemAplicada>> =
        p.ferragens_do_movel(id(MOVEL)).map(|(i, _)| i).collect();
    let i = usize::from(valor);
    let _ = p.transacao("mudar", |tx| match qual % 7 {
        0 => tx
            .alterar(id::<Movel>(MOVEL), |m| {
                if let Some(r) = m.receita.as_mut() {
                    r.trechos[0].caixa.largura =
                        (r.trechos[0].caixa.largura + delta).max(mm(300.0));
                }
            })
            .map(drop),
        1 => tx
            .alterar(id::<Movel>(MOVEL), |m| {
                if let Some(r) = m.receita.as_mut() {
                    r.trechos[0].caixa.altura = (r.trechos[0].caixa.altura + delta).max(mm(300.0));
                }
            })
            .map(drop),
        2 if !chaves.is_empty() => {
            let k = chaves[i % chaves.len()].clone();
            tx.alterar(id::<Movel>(MOVEL), |m| {
                m.ajustes.push(Ajuste {
                    alvo: Alvo::Chapa(k),
                    mudanca: Mudanca::Nota("só uma nota".into()),
                });
            })
            .map(drop)
        }
        3 if !chaves.is_empty() => {
            let k = chaves[i % chaves.len()].clone();
            tx.alterar(id::<Movel>(MOVEL), |m| {
                m.ajustes.push(Ajuste {
                    alvo: Alvo::Chapa(k),
                    mudanca: Mudanca::Suprimir,
                });
            })
            .map(drop)
        }
        4 if !chapas.is_empty() => tx
            .alterar(chapas[i % chapas.len()], |c| {
                c.largura = (c.largura + mm(1.0)).max(mm(1.0));
            })
            .map(drop),
        5 if !ferragens.is_empty() => tx.remover(ferragens[i % ferragens.len()]).map(drop),
        _ => Ok(()),
    });
}

/// N4: com uma mudança qualquer sem recalcular (receita, ajuste, chapa ou ferragem gerada
/// mexida por fora, ou nada), o `CH027` dispara exatamente quando `comparar_movel` não é vazio,
/// e então é o único erro do móvel entre `CH020`, `CH023`, `CH026` e `CH027`.
#[test]
fn ch027_dispara_exatamente_quando_o_recalculo_mudaria_o_projeto() {
    const CASOS: u32 = 500;
    let mut runner = TestRunner::new(Config {
        cases: CASOS,
        failure_persistence: None,
        ..Config::default()
    });
    let cont = RefCell::new((0u32, 0u32, 0u32));
    let resultado = runner.run(
        &(receita_rica(), any::<u8>(), any::<u16>()),
        |(g, qual, valor)| {
            let Some((mut p, _)) = projeto_rico(&g) else {
                return Ok(());
            };
            mudar(&mut p, qual, valor);
            let Ok(dif) = comparar_movel(&p, id(MOVEL)) else {
                return Ok(());
            };
            let achados = verificar(&p);
            let ch027 = achados
                .iter()
                .filter(|a| a.codigo == Codigo::MovelNaoRecalculado)
                .count();
            {
                let mut c = cont.borrow_mut();
                c.0 += 1;
                if dif.e_vazio() {
                    c.1 += 1;
                } else {
                    c.2 += 1;
                }
            }
            prop_assert_eq!(ch027, usize::from(!dif.e_vazio()), "diferença: {:?}", dif);
            if ch027 == 1 {
                for codigo in [
                    Codigo::JuncaoSemFerragem,
                    Codigo::FerragemPrevistaAusente,
                    Codigo::ReceitaNaoGerada,
                ] {
                    prop_assert!(achados.iter().all(|a| a.codigo != codigo));
                }
            }
            Ok(())
        },
    );
    let (casos, iguais, mudariam) = cont.into_inner();
    println!(
        "CH027: {casos} casos comparados, {iguais} em que o recálculo não muda nada, {mudariam} \
         em que muda"
    );
    if let Err(e) = resultado {
        panic!("{e}");
    }
    assert!(iguais * 10 >= casos && mudariam * 10 >= casos);
}

/// Ordem canônica das usinagens: duas a quatro ferragens manuais aplicadas em qualquer ordem e
/// com identificadores aleatórios entre pares de chapas que o motor já une (posições
/// aleatórias). O `CH027` nunca dispara logo depois de aplicar nem depois de recalcular, e
/// `comparar_movel` fica vazio.
#[test]
fn ferragens_manuais_em_qualquer_ordem_nao_dao_ch027() {
    const CASOS: u32 = 300;
    let mut runner = TestRunner::new(Config {
        cases: CASOS,
        failure_persistence: None,
        ..Config::default()
    });
    let aplicadas = RefCell::new((0u32, 0u32));
    let estrategia = (
        receita_rica(),
        proptest::collection::vec((any::<u16>(), 0x8000u128..0xF000, 50u16..600), 2..5),
    );
    let resultado = runner.run(&estrategia, |(g, manuais)| {
        let Some((mut p, _)) = projeto_rico(&g) else {
            return Ok(());
        };
        let pares: Vec<[Id<Chapa>; 2]> = p
            .ferragens_do_movel(id(MOVEL))
            .filter(|(_, f)| {
                f.chave().is_some_and(|k| {
                    matches!(k.tipo, TipoFerragem::Minifix | TipoFerragem::Cavilha)
                })
            })
            .filter_map(|(_, f)| Some([*f.chapas.first()?, *f.chapas.get(1)?]))
            .collect();
        if pares.is_empty() {
            return Ok(());
        }
        let mut n = 0u32;
        for (qual, ids, posicao) in manuais {
            let par = pares[usize::from(qual) % pares.len()];
            if aplicar_ferragem_no_projeto(
                &mut p,
                &par,
                id(CAVILHA),
                mm(f64::from(posicao)),
                None,
                &mut IdsSequenciais::novo(ids),
            )
            .is_err()
            {
                continue;
            }
            n += 1;
            let a = verificar(&p);
            prop_assert!(
                a.iter().all(|x| x.codigo != Codigo::MovelNaoRecalculado),
                "CH027 logo depois de aplicar a manual {n}"
            );
            prop_assert!(
                comparar_movel(&p, id(MOVEL))
                    .map_err(|e| TestCaseError::fail(e.to_string()))?
                    .e_vazio()
            );
        }
        recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(0xF000))
            .map_err(|e| TestCaseError::fail(e.to_string()))?;
        prop_assert!(
            verificar(&p)
                .iter()
                .all(|x| x.codigo != Codigo::MovelNaoRecalculado),
            "CH027 depois de recalcular"
        );
        let mut c = aplicadas.borrow_mut();
        c.0 += 1;
        c.1 += n;
        Ok(())
    });
    let (casos, n) = aplicadas.into_inner();
    println!("manuais: {casos} casos, {n} ferragens manuais aplicadas");
    if let Err(e) = resultado {
        panic!("{e}");
    }
    assert!(
        casos * 2 >= CASOS && n >= casos * 2,
        "poucos casos exercitados"
    );
}

/// Móvel de outra versão do motor: o `CH020` pela geometria gravada acusa as mesmas junções
/// que o da versão atual (pela previsão), e o móvel só ganha a informação `CH019` (nunca
/// `CH023`, `CH026` nem `CH027`).
#[test]
fn ch020_pela_geometria_gravada_bate_com_o_da_versao_atual() {
    const CASOS: u32 = 600;
    let mut runner = TestRunner::new(Config {
        cases: CASOS,
        failure_persistence: None,
        ..Config::default()
    });
    let cont = RefCell::new((0u32, 0u32));
    let resultado = runner.run(&receita_rica(), |g| {
        let Some((mut p, _)) = projeto_rico(&g) else {
            return Ok(());
        };
        let ch020 = |p: &Projeto| -> Vec<Vec<RefObjeto>> {
            verificar(p)
                .into_iter()
                .filter(|a| a.codigo == Codigo::JuncaoSemFerragem)
                .map(|a| a.objetos)
                .collect()
        };
        let atual = ch020(&p);
        p.transacao("motor antigo", |tx| {
            tx.alterar(id::<Movel>(MOVEL), |m| {
                if let Some(r) = m.receita.as_mut() {
                    r.motor = 0;
                }
            })
        })
        .map_err(|e| TestCaseError::fail(e.to_string()))?;
        prop_assert_eq!(ch020(&p), atual.clone());
        let a = verificar(&p);
        prop_assert!(a.iter().any(|x| x.codigo == Codigo::MovelDeMotorAntigo));
        for c in [
            Codigo::FerragemPrevistaAusente,
            Codigo::ReceitaNaoGerada,
            Codigo::MovelNaoRecalculado,
        ] {
            prop_assert!(a.iter().all(|x| x.codigo != c));
        }
        let mut c = cont.borrow_mut();
        c.0 += 1;
        if !atual.is_empty() {
            c.1 += 1;
        }
        Ok(())
    });
    let (casos, com) = cont.into_inner();
    println!("CH020 de motor antigo: {casos} casos, {com} com junção sem ferragem");
    if let Err(e) = resultado {
        panic!("{e}");
    }
}
