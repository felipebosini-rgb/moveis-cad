use std::collections::BTreeMap;

use chapas::{IdsAleatorios, recalcular_movel};
use editor::exemplo::projeto_de_exemplo;
use editor::sessao::Sessao;
use modelo::*;

fn como_antigo(p: &Projeto) -> Projeto {
    let mut v = serde_json::to_value(p).unwrap();
    v["meta"]
        .as_object_mut()
        .unwrap()
        .remove("proximo_codigo_ambiente");
    for (t, campo) in [
        ("ambientes", "codigo"),
        ("moveis", "proximo_numero_peca"),
        ("chapas", "numero"),
    ] {
        for (_, o) in v[t].as_object_mut().unwrap().iter_mut() {
            o.as_object_mut().unwrap().remove(campo);
        }
    }
    serde_json::from_value(v).expect("antigo abre")
}

fn quantidade_de_prateleiras(r: &mut Receita, q: u8) {
    if let Conteudo::Livre(itens) = &mut r.trechos[0].interior.conteudo {
        for i in itens {
            if let Item::PrateleirasRegulaveis { quantidade, .. } = i {
                *quantidade = q;
            }
        }
    }
}

/// E1. Recalcular o móvel (mudando largura e número de prateleiras) não muda o número de
/// quem fica; quem nasce ganha número nunca usado; recalcular de novo não muda nada.
#[test]
fn e1_recalculo_mantem_numero_e_nao_reaproveita() {
    let mut p = projeto_de_exemplo();
    let (movel, _) = p
        .moveis()
        .iter()
        .find(|(_, m)| m.nome == "Balcão")
        .map(|(id, m)| (id, m.clone()))
        .unwrap();
    let mut maior_ja_usado = 0u32;
    let mut vistos: BTreeMap<Id<Chapa>, u32> = BTreeMap::new();
    for (id, c) in p.chapas_do_movel(movel) {
        vistos.insert(id, c.numero);
        maior_ja_usado = maior_ja_usado.max(c.numero);
    }
    let iniciais = vistos.len();
    for (passo, (q, largura)) in [
        (3u8, 900.0),
        (1, 900.0),
        (2, 1000.0),
        (0, 1000.0),
        (4, 800.0),
    ]
    .into_iter()
    .enumerate()
    {
        p.transacao("receita", |tx| {
            tx.alterar(movel, |m| {
                let r = m.receita.as_mut().unwrap();
                quantidade_de_prateleiras(r, q);
                r.trechos[0].caixa.largura = Medida::de_decimos((largura * 10.0) as i32);
            })
        })
        .unwrap();
        recalcular_movel(&mut p, movel, &mut IdsAleatorios).unwrap();
        let mut maior_agora = maior_ja_usado;
        for (id, c) in p.chapas_do_movel(movel) {
            assert_ne!(c.numero, 0, "passo {passo}");
            match vistos.get(&id) {
                Some(n) => assert_eq!(
                    *n, c.numero,
                    "passo {passo}: chapa que ficou mudou de número"
                ),
                None => {
                    assert!(
                        c.numero > maior_ja_usado,
                        "passo {passo}: chapa nova reaproveitou o número {} (maior já usado {maior_ja_usado})",
                        c.numero
                    );
                    vistos.insert(id, c.numero);
                }
            }
            maior_agora = maior_agora.max(c.numero);
        }
        maior_ja_usado = maior_agora;
        // Recalcular de novo é neutro (o número copiado da chapa antiga não conta como mudança).
        let (_, r) = recalcular_movel(&mut p, movel, &mut IdsAleatorios).unwrap();
        assert!(
            r.e_vazio(),
            "passo {passo}: recalcular de novo mudou {:?}",
            r.objetos().collect::<Vec<_>>()
        );
        p.validar().unwrap();
    }
    assert!(
        vistos.len() >= iniciais + 3,
        "o recálculo criou chapas novas: {} -> {}",
        iniciais,
        vistos.len()
    );
}

/// E2. Sessao::numerar_pendentes: numera, marca alterado, vai para a fila do arquivo, não vai
/// para o desfazer; o registro reaplicado no arquivo antigo (recuperação) dá o mesmo projeto;
/// numerar de novo não faz nada; somente leitura não numera.
#[test]
fn e2_sessao_numerar_pendentes() {
    let antigo = como_antigo(&projeto_de_exemplo());
    assert!(antigo.chapas().iter().all(|(_, c)| c.numero == 0));

    let mut ro = Sessao::com_projeto(antigo.clone());
    ro.definir_somente_leitura(true);
    assert_eq!(ro.numerar_pendentes(), 0);
    assert!(!ro.alterado());

    let mut s = Sessao::com_projeto(antigo.clone());
    assert!(!s.alterado());
    let n = s.numerar_pendentes();
    assert!(n > 0);
    assert!(s.alterado());
    assert!(!s.pode_desfazer());
    let regs = s.tomar_registros();
    assert_eq!(regs.len(), 1);
    let mut rec = antigo.clone();
    rec.aplicar(&regs[0]).unwrap();
    assert_eq!(&rec, s.projeto());
    assert_eq!(s.numerar_pendentes(), 0);
    assert!(s.tomar_registros().is_empty());
    // Desfazer sem nada no histórico não mexe na numeração.
    assert_eq!(s.desfazer(), None);
    assert_eq!(&rec, s.projeto());
}
