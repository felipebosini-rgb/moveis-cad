//! D7 item 5: a planta de pontos elétricos e hidráulicos sai por nível, só nos níveis que têm ponto,
//! com a etiqueta de altura (ou A DEFINIR em vermelho) e a legenda dos tipos do nível.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{OpcoesDoCaderno, aplicar, gerar};
use cad2d::prancha::gerar_documentos_da_vista;
use cad2d::vistas::LimitesDaVista;
use modelo::{Forma2D, Id, Ponto, Projeto};

fn ids_dos_pontos_do_superior(p: &Projeto) -> Vec<Id<Ponto>> {
    // Os dois pontos do Superior são o chuveiro e os dados (casa_d7.rs).
    p.pontos()
        .iter()
        .filter(|(_, pt)| pt.observacao == "Chuveiro" || pt.observacao == "Dados")
        .map(|(id, _)| id)
        .collect()
}

#[test]
fn pontos_saem_por_nivel_so_onde_ha_ponto() {
    let mut casa = casa_d7::montar_casa_d7();
    let nomes = |p: &Projeto| -> Vec<String> {
        gerar(p, &OpcoesDoCaderno::default())
            .pranchas
            .iter()
            .map(|pp| pp.nome.clone())
            .collect()
    };
    let com = nomes(&casa.projeto);
    assert!(com.contains(&"Pontos - Térreo".to_owned()), "{com:?}");
    assert!(com.contains(&"Pontos - Superior".to_owned()), "{com:?}");

    let ids = ids_dos_pontos_do_superior(&casa.projeto);
    assert_eq!(ids.len(), 2, "dois pontos no Superior");
    casa.projeto
        .transacao("tirar pontos do superior", |tx| {
            for id in &ids {
                tx.remover(*id)?;
            }
            Ok(())
        })
        .expect("remover pontos");
    let sem = nomes(&casa.projeto);
    assert!(sem.contains(&"Pontos - Térreo".to_owned()), "{sem:?}");
    assert!(
        !sem.contains(&"Pontos - Superior".to_owned()),
        "o Superior sem ponto não tem prancha: {sem:?}"
    );
}

#[test]
fn planta_de_pontos_tem_altura_a_definir_em_vermelho_e_legenda_do_nivel() {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let res = aplicar(&mut casa.projeto, &plano).expect("aplicar caderno");
    let id = res
        .vistas_criadas
        .iter()
        .copied()
        .find(|id| {
            casa.projeto
                .obter(*id)
                .is_some_and(|d| d.nome == "Pontos - Térreo")
        })
        .expect("vista de pontos do Térreo");
    let doc = gerar_documentos_da_vista(&casa.projeto, id, LimitesDaVista::default()).gerada;
    let textos: Vec<(String, i32)> = doc
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some((t.valor.clone(), e.comuns.cor)),
            _ => None,
        })
        .collect();
    let cor_de = |valor: &str| textos.iter().find(|(v, _)| v == valor).map(|(_, c)| *c);
    // A altura em cm; a coifa (sem altura) sai como A DEFINIR, em vermelho.
    assert!(
        textos.iter().any(|(v, _)| v.starts_with("TB h=")),
        "tomada baixa com altura: {textos:?}"
    );
    let cor_a_definir = cor_de("TA A DEFINIR").expect("etiqueta A DEFINIR da coifa");
    // Vermelho (cor 1 da ACI), como as demais etiquetas de A DEFINIR.
    assert_eq!(cor_a_definir, 1, "A DEFINIR sai em vermelho");
    // Legenda só com os tipos do Térreo (o chuveiro, de uso específico, é do Superior).
    for legenda in ["TB - Tomada baixa", "LT - Ponto de luz no teto"] {
        assert!(
            textos.iter().any(|(v, _)| v == legenda),
            "legenda «{legenda}»"
        );
    }
    assert!(
        !textos.iter().any(|(v, _)| v.starts_with("TUE")),
        "a legenda do Térreo não lista o uso específico"
    );
}
