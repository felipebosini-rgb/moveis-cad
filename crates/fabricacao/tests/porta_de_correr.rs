//! Portas de correr na fabricação (PR E): a lista de corte nomeia as folhas como "Porta de
//! correr" e a lista de compras traz o trilho (com o comprimento) e as roldanas (uma por folha).

mod comum;

use fabricacao::{escrever_lista, ferragens_do_projeto, pecas_do_projeto, perfis_de_fabrica};
use modelo::*;

fn folha(movel: Id<Movel>, material: Id<Material>, fita: Id<Material>) -> Chapa {
    let mm = |v: f64| Medida::de_mm(v).expect("mm");
    Chapa {
        numero: 0,
        movel,
        nome: None,
        origem: Origem::Manual,
        papel: Papel::PortaCorrer,
        comprimento: mm(2000.0),
        largura: mm(910.0),
        espessura: mm(18.0),
        material,
        veio: Veio::Comprimento,
        fitas: Fitas {
            c1: Some(fita),
            c2: Some(fita),
            l1: Some(fita),
            l2: Some(fita),
        },
        usinagens: vec![],
        posicao: Transformacao::identidade(),
        etiquetas: vec![],
    }
}

fn item(nome: &str, codigo: &str, tipo: &str, unidade: &str, regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        tipo: tipo.into(),
        unidade: unidade.into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: None,
    }
}

fn aplicada(
    movel: Id<Movel>,
    item: Id<ItemFerragem>,
    chapa: Id<Chapa>,
    comprimento: Option<f64>,
) -> FerragemAplicada {
    FerragemAplicada {
        movel,
        item,
        origem: Origem::Manual,
        chapas: vec![chapa],
        posicao: Medida::ZERO,
        afastamento: None,
        comprimento_nominal: comprimento.map(|c| Medida::de_mm(c).expect("mm")),
        etiquetas: vec![],
    }
}

#[test]
fn lista_nomeia_porta_de_correr_e_compra_trilho_e_roldanas_por_folha() {
    let mut e = comum::exemplo();
    let (balcao, mdf, fita) = (e.balcao, e.mdf18, e.fita1);
    e.projeto
        .transacao("portas de correr", |tx| {
            let trilho = tx.inserir(item(
                "Trilho de correr",
                "TRI",
                "trilho",
                "peça",
                RegraFuracao::trilho(),
            ));
            let roldanas = tx.inserir(item(
                "Roldanas",
                "ROL",
                "roldana",
                "kit",
                RegraFuracao::sem_usinagem(),
            ));
            for i in 0..3 {
                let id = tx.inserir(folha(balcao, mdf, fita));
                tx.inserir(aplicada(balcao, roldanas, id, None));
                if i < 2 {
                    // O trilho tem duas metades (a de cima e a de baixo), as duas de 1764 mm.
                    tx.inserir(aplicada(balcao, trilho, id, Some(1764.0)));
                }
            }
            Ok(())
        })
        .expect("transação");
    let perfil = perfis_de_fabrica().remove(0);
    let pecas = pecas_do_projeto(&e.projeto, &perfil);
    let compras = ferragens_do_projeto(&e.projeto, &perfil);
    let lista =
        String::from_utf8(escrever_lista(&e.projeto, &perfil, &pecas, &compras)).expect("utf-8");
    let folhas: Vec<_> = lista
        .lines()
        .filter(|l| l.contains("Porta de correr"))
        .collect();
    assert!(!folhas.is_empty(), "{lista}");
    let trilho: Vec<_> = compras
        .iter()
        .filter(|f| f.nome_ambiente == "Cozinha" && f.nome.starts_with("Trilho"))
        .map(|f| (f.nome.as_str(), f.aplicadas))
        .collect();
    assert_eq!(trilho, [("Trilho de correr 1764", 2)]);
    let roldanas: Vec<_> = compras
        .iter()
        .filter(|f| f.nome == "Roldanas")
        .map(|f| (f.aplicadas, f.quantidade))
        .collect();
    assert_eq!(roldanas, [(3, 3)], "uma por folha");
    assert!(lista.contains(";Trilho de correr 1764;"), "{lista}");
    assert!(lista.contains(";Roldanas;3;"), "{lista}");
}
