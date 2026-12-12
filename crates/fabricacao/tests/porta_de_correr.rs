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
        forma: Default::default(),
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

/// N5 da revisão: do motor à lista de compras, sem montar as ferragens à mão. O roupeiro de
/// correr gerado pelo motor, com o trilho cadastrado como um conjunto de 2 peças (cima e baixo),
/// compra **1** trilho de 1770 mm e 1 kit de roldanas por folha; com o cadastro de 1 peça por
/// unidade (o valor inicial), a lista compraria 2 trilhos: é o que o aviso da importação da
/// planilha do catálogo evita.
#[test]
fn roupeiro_gerado_pelo_motor_compra_um_trilho_e_uma_roldana_por_folha() {
    fn chapa_mat(nome: &str, codigo: &str, e: f64) -> Material {
        let mm = |v: f64| Medida::de_mm(v).expect("mm");
        Material {
            nome: nome.into(),
            codigo: codigo.into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Chapa {
                espessura: mm(e),
                comprimento: mm(2750.0),
                largura: mm(1850.0),
                tem_veio: false,
                refilo: mm(10.0),
            },
            cor: None,
            textura: None,
            aparencia: None,
        }
    }
    let compras_com = |pecas_do_trilho: u32| {
        let mut p = Projeto::novo("teste");
        let mut movel = None;
        p.transacao("montar", |tx| {
            let caixa = tx.inserir(chapa_mat("MDF 15", "MDF15", 15.0));
            let fundo = tx.inserir(chapa_mat("MDF 6", "MDF6", 6.0));
            let frente = tx.inserir(chapa_mat("MDF 18", "MDF18", 18.0));
            let fita = tx.inserir(Material {
                nome: "Fita".into(),
                codigo: "FT".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Fita {
                    largura: Medida::de_mm(22.0).expect("mm"),
                    espessura: Medida::de_mm(1.0).expect("mm"),
                    combina_com: None,
                },
                cor: None,
                textura: None,
                aparencia: None,
            });
            let mut ferragem = |nome: &str, codigo: &str, pecas: u32, regra: RegraFuracao| {
                let mut i = item(nome, codigo, "ferragem", "un", regra);
                i.pecas_por_unidade = pecas;
                tx.inserir(i)
            };
            let ferragens = chapas::pontos_de_partida::FerragensPartida {
                minifix: Some(ferragem("Minifix", "MIN", 1, RegraFuracao::minifix())),
                cavilha: Some(ferragem("Cavilha", "CAV", 1, RegraFuracao::cavilha())),
                parafuso: None,
                suporte_prateleira: Some(ferragem(
                    "Suporte",
                    "SUP",
                    1,
                    RegraFuracao::suporte_prateleira(),
                )),
                dobradica: None,
                puxador: Some(ferragem("Puxador", "PUX", 1, RegraFuracao::puxador())),
                pistao: None,
                trilho: Some(ferragem(
                    "Trilho de correr",
                    "TRI",
                    pecas_do_trilho,
                    RegraFuracao::trilho(),
                )),
                roldanas: Some(ferragem("Roldanas", "ROL", 1, RegraFuracao::sem_usinagem())),
                ligacao: None,
                ferragem_de_canto: None,
            };
            let receita = chapas::pontos_de_partida::roupeiro_de_correr(
                &chapas::pontos_de_partida::MateriaisPartida {
                    caixa,
                    fundo,
                    frente,
                    fita_caixa: Some(fita),
                    fita_frente: Some(fita),
                },
                &ferragens,
            );
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Quarto".into(),
                pe_direito: 2600.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            });
            movel = Some(tx.inserir(Movel {
                proximo_numero_peca: 1,
                ambiente,
                nome: "Roupeiro".into(),
                posicao: Transformacao::identidade(),
                receita: Some(receita),
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            }));
            Ok(())
        })
        .expect("montar");
        chapas::recalcular_movel(
            &mut p,
            movel.expect("móvel"),
            &mut chapas::IdsSequenciais::novo(0x1000),
        )
        .expect("recalcular");
        let perfil = perfis_de_fabrica().remove(0);
        ferragens_do_projeto(&p, &perfil)
            .iter()
            .filter(|f| f.nome.starts_with("Trilho") || f.nome == "Roldanas")
            .map(|f| (f.nome.clone(), f.aplicadas, f.quantidade))
            .collect::<Vec<_>>()
    };
    let conjunto = compras_com(2);
    assert!(
        conjunto.contains(&("Trilho de correr 1770".to_string(), 2, 1)),
        "{conjunto:?}"
    );
    assert!(
        conjunto.contains(&("Roldanas".to_string(), 2, 2)),
        "{conjunto:?}"
    );
    let sem_cadastro = compras_com(1);
    assert!(
        sem_cadastro.contains(&("Trilho de correr 1770".to_string(), 2, 2)),
        "{sem_cadastro:?}"
    );
}
