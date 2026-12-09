//! O cabideiro na lista de compras (motor 10): o tubo sai com o comprimento nominal, como a
//! corrediça, e cada suporte sai como uma linha de ferragem.

mod comum;

use std::collections::BTreeSet;

use fabricacao::{exportar, perfis_de_fabrica};
use modelo::*;

const DATA: &str = "2026-12-04";

fn texto(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("utf-8")
}

#[test]
fn cabideiro_entra_na_lista_com_o_comprimento_do_tubo_e_os_suportes() {
    let mut e = comum::exemplo();
    let chapas: Vec<Id<Chapa>> = e.projeto.chapas().ids().take(4).collect();
    let balcao = e.balcao;
    e.projeto
        .transacao("cabideiro", |tx| {
            let tubo = tx.inserir(comum::item(
                "Tubo cabideiro oblongo 30×15",
                "TUB-CAB-30x15",
                "Cabideiro",
                RegraFuracao::tubo_cabideiro(),
            ));
            let suporte = tx.inserir(comum::item(
                "Suporte cabideiro",
                "SUP-CAB",
                "Cabideiro",
                RegraFuracao::suporte_cabideiro(),
            ));
            tx.inserir(FerragemAplicada {
                movel: balcao,
                item: tubo,
                origem: Origem::Manual,
                chapas: vec![chapas[0], chapas[1]],
                posicao: comum::mm(1922.0),
                afastamento: None,
                comprimento_nominal: Some(comum::mm(760.0)),
                etiquetas: vec![],
            });
            for chapa in [chapas[0], chapas[1]] {
                tx.inserir(FerragemAplicada {
                    movel: balcao,
                    item: suporte,
                    origem: Origem::Manual,
                    chapas: vec![chapa],
                    posicao: comum::mm(1922.0),
                    afastamento: Some(comum::mm(267.9)),
                    comprimento_nominal: None,
                    etiquetas: vec![],
                });
            }
            Ok(())
        })
        .expect("cabideiro no projeto");
    let perfil = perfis_de_fabrica().remove(0);
    let ligada = exportar(&e.projeto, &perfil, DATA, &BTreeSet::new()).expect("exporta");
    let lista = texto(&ligada.arquivos["lista.csv"]);
    let tubo: Vec<&str> = lista
        .lines()
        .filter(|l| l.contains("Tubo cabideiro"))
        .collect();
    assert_eq!(tubo.len(), 1, "{lista}");
    assert!(tubo[0].contains("760"), "{}", tubo[0]);
    let suportes: Vec<&str> = lista
        .lines()
        .filter(|l| l.contains("Suporte cabideiro"))
        .collect();
    assert_eq!(suportes.len(), 1, "{lista}");
    // Dois suportes, um por lateral: a quantidade da linha é 2.
    assert!(suportes[0].contains(";2;"), "{}", suportes[0]);
}
