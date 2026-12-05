mod comum;

use std::collections::BTreeSet;

use fabricacao::{exportar, pecas_do_projeto, perfis_de_fabrica};
use modelo::*;

fn perfil() -> fabricacao::Perfil {
    perfis_de_fabrica().remove(0)
}

/// F1. Números únicos no projeto (dois ambientes), letras fixas depois de remover o primeiro
/// ambiente e de reordenar; nomes dos DXF/etiquetas não colidem.
#[test]
fn f1_numeros_unicos_e_letra_fixa_ao_remover_ambiente() {
    let mut e = comum::exemplo();
    let p = perfil();
    let pecas = pecas_do_projeto(&e.projeto, &p);
    let numeros: BTreeSet<_> = pecas.iter().map(|x| x.numero.clone()).collect();
    assert_eq!(numeros.len(), pecas.len(), "{numeros:?}");
    eprintln!("{numeros:?}");
    let do_quarto: Vec<(Id<Chapa>, String)> = pecas
        .iter()
        .filter(|x| x.ambiente != e.cozinha)
        .map(|x| (x.chapa, x.numero.clone()))
        .collect();
    assert!(!do_quarto.is_empty());
    let cozinha = e.cozinha;
    e.projeto
        .transacao("apaga cozinha", |tx| {
            tx.remover_ambiente_em_cascata(cozinha)
        })
        .unwrap();
    let depois = pecas_do_projeto(&e.projeto, &p);
    for (chapa, numero) in &do_quarto {
        let agora = depois.iter().find(|x| x.chapa == *chapa).unwrap();
        assert_eq!(
            &agora.numero, numero,
            "a letra do quarto não muda ao apagar a cozinha"
        );
    }
    // Ambiente novo não pega a letra da cozinha apagada.
    let (novo, _) = e
        .projeto
        .transacao("novo", |tx| {
            Ok(tx.inserir(Ambiente {
                codigo: 0,
                nivel: None,
                nome: "Sala".into(),
                pe_direito: 2600.0,
                ordem: 0,
                etiquetas: vec![],
            }))
        })
        .unwrap();
    assert!(e.projeto.obter(novo).unwrap().codigo >= 3);
    let x = exportar(&e.projeto, &p, "2026-12-05", &BTreeSet::new());
    assert!(x.is_ok(), "{:?}", x.err());
}
