//! D7 item 5 e E3: as folhas de instalação saem por nível, só nos conteúdos que têm ponto no nível
//! (luz, força e hidráulica), com a etiqueta de altura (ou A DEFINIR em vermelho) e a legenda dos tipos
//! com a quantidade.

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
    // Conta pela casa (comum/casa_d7.rs): o Térreo tem 10 pontos (2 TB, 1 TM, 1 TA, 1 S, 2 LT, AF, ES e
    // G) e o Superior tem 2 (TUE e DD). Sem a opção de dados e TV em folha própria, o DD vai na força.
    let com = nomes(&casa.projeto);
    for nome in [
        "Luz - Térreo",
        "Força - Térreo",
        "Hidráulica - Térreo",
        "Força - Superior",
    ] {
        assert!(com.contains(&nome.to_owned()), "{nome} em {com:?}");
    }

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
    assert!(sem.contains(&"Força - Térreo".to_owned()), "{sem:?}");
    for nome in [
        "Luz - Superior",
        "Força - Superior",
        "Hidráulica - Superior",
        "Dados e TV - Superior",
    ] {
        assert!(
            !sem.contains(&nome.to_owned()),
            "o Superior sem ponto não tem folha «{nome}»: {sem:?}"
        );
    }
}

#[test]
fn planta_de_pontos_tem_altura_a_definir_em_vermelho_e_legenda_do_nivel() {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let res = aplicar(&mut casa.projeto, &plano).expect("aplicar caderno");
    let textos_da_vista = |nome: &str| -> Vec<(String, i32)> {
        let id = res
            .vistas_criadas
            .iter()
            .copied()
            .find(|id| casa.projeto.obter(*id).is_some_and(|d| d.nome == nome))
            .unwrap_or_else(|| panic!("vista «{nome}»"));
        let doc = gerar_documentos_da_vista(&casa.projeto, id, LimitesDaVista::default()).gerada;
        doc.modelo
            .iter()
            .filter_map(|e| match &e.forma {
                Forma2D::Texto(t) => Some((t.valor.clone(), e.comuns.cor)),
                _ => None,
            })
            .collect()
    };

    let forca = textos_da_vista("Força - Térreo");
    // A altura em cm; a coifa (sem altura) sai como A DEFINIR, em vermelho.
    assert!(
        forca.iter().any(|(v, _)| v.starts_with("TB h=")),
        "tomada baixa com altura: {forca:?}"
    );
    let cor_a_definir = forca
        .iter()
        .find(|(v, _)| v == "TA A DEFINIR")
        .map(|(_, c)| *c)
        .expect("etiqueta A DEFINIR da coifa");
    // Vermelho (cor 1 da ACI), como as demais etiquetas de A DEFINIR.
    assert_eq!(cor_a_definir, 1, "A DEFINIR sai em vermelho");
    // Legenda com a quantidade: 2 tomadas baixas (T1 e T2), 1 média (T3) e 1 alta (a coifa, sem altura).
    assert!(
        forca.iter().any(|(v, _)| v == "TB - Tomada baixa (2)"),
        "legenda de tomada baixa com quantidade: {forca:?}"
    );
    assert!(
        forca
            .iter()
            .any(|(v, _)| v.starts_with("TM - ") && v.ends_with("(1)")),
        "legenda de tomada média: {forca:?}"
    );
    assert!(
        forca
            .iter()
            .any(|(v, _)| v.starts_with("TA - ") && v.ends_with("(1)")),
        "legenda de tomada alta: {forca:?}"
    );
    // A força do Térreo não lista o uso específico (o chuveiro é do Superior).
    assert!(
        !forca.iter().any(|(v, _)| v.starts_with("TUE")),
        "a legenda do Térreo não lista o uso específico"
    );

    // Luz do Térreo: 2 luzes de teto (L1 e L2), com a quantidade na legenda.
    let luz = textos_da_vista("Luz - Térreo");
    assert!(
        luz.iter()
            .any(|(v, _)| v == "LT - Ponto de luz no teto (2)"),
        "legenda de luz de teto com quantidade: {luz:?}"
    );
}
