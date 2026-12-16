//! D7 item 4: a planta de demolir e construir sai só para o nível que tem objeto fora da fase
//! existente. Cada objeto sai na cor e na pena da fase (como a planta já faz), com a legenda das fases.

#[path = "comum/casa_d7.rs"]
mod casa_d7;
#[allow(dead_code)]
mod comum_vistas;

use cad2d::caderno::{OpcoesDoCaderno, gerar};
use cad2d::prancha::gerar_documentos_da_vista;
use cad2d::vistas::LimitesDaVista;
use modelo::{Fase, Forma2D, Id, Parede, PontoPlanta, Projeto, TipoDaVista};

/// A parede de divisa sul do Térreo (de (0, 0) a (8000, 0)), posta a demolir. O Superior tem uma
/// parede no mesmo trecho: a busca fica no ambiente do Térreo.
fn parede_sul_do_terreo(p: &Projeto) -> Id<Parede> {
    let terreo = p
        .ambientes()
        .iter()
        .find(|(_, a)| a.nome == "Pavimento Térreo")
        .map(|(id, _)| id)
        .expect("ambiente do Térreo");
    p.paredes()
        .iter()
        .find(|(_, w)| {
            w.ambiente == terreo
                && w.inicio == PontoPlanta::novo(0.0, 0.0)
                && w.fim == PontoPlanta::novo(8000.0, 0.0)
        })
        .map(|(id, _)| id)
        .expect("parede sul do Térreo")
}

fn casa_com_parede_a_demolir() -> casa_d7::CasaD7 {
    let mut casa = casa_d7::montar_casa_d7();
    let id = parede_sul_do_terreo(&casa.projeto);
    comum_vistas::alterar_parede(&mut casa.projeto, id, |w| w.fase = Fase::Demolir);
    casa
}

#[test]
fn demolir_e_construir_so_sai_no_nivel_com_fase_diferente() {
    // Casa toda existente: nenhuma prancha de demolir e construir.
    let casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    assert!(
        plano
            .pranchas
            .iter()
            .all(|p| !p.nome.starts_with("Demolir e construir")),
        "sem fase diferente não há prancha de demolir e construir"
    );

    // Uma parede a demolir no Térreo: a prancha sai só para o Térreo.
    let casa = casa_com_parede_a_demolir();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let nomes: Vec<&str> = plano.pranchas.iter().map(|p| p.nome.as_str()).collect();
    assert!(
        nomes.contains(&"Demolir e construir - Térreo"),
        "prancha do Térreo: {nomes:?}"
    );
    assert!(
        !nomes.contains(&"Demolir e construir - Superior"),
        "o Superior está todo existente: {nomes:?}"
    );
}

#[test]
fn planta_de_demolir_e_construir_pinta_cada_fase_e_tem_legenda() {
    let casa = casa_com_parede_a_demolir();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let vista = plano
        .vistas
        .iter()
        .find(|v| v.definicao.nome == "Demolir e construir - Térreo")
        .expect("vista de demolir e construir");
    assert!(matches!(
        vista.definicao.tipo,
        TipoDaVista::PlantaDoCaderno {
            conteudo: modelo::ConteudoDaPlanta::DemolirEConstruir,
            ..
        }
    ));
    // A vista já existe no projeto da casa: medimos a vista criada pelo mesmo plano.
    let mut casa = casa;
    let res = cad2d::caderno::aplicar(&mut casa.projeto, &plano).expect("aplicar caderno");
    let id = res
        .vistas_criadas
        .iter()
        .copied()
        .find(|id| {
            casa.projeto
                .obter(*id)
                .is_some_and(|d| d.nome == "Demolir e construir - Térreo")
        })
        .expect("vista criada");
    let doc = gerar_documentos_da_vista(&casa.projeto, id, LimitesDaVista::default()).gerada;

    let em = |camada: &str| {
        doc.modelo
            .iter()
            .filter(|e| e.comuns.camada == camada)
            .count()
    };
    assert!(
        em("AX-PAREDE-DEMOLIR") > 0,
        "a parede a demolir sai na camada de demolir"
    );
    assert!(
        em("AX-PAREDE") > 0,
        "as paredes existentes seguem na camada da parede"
    );
    let textos: Vec<String> = doc
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect();
    for legenda in ["Existente", "Demolir", "Construir"] {
        assert!(
            textos.iter().any(|t| t == legenda),
            "legenda «{legenda}» na vista: {textos:?}"
        );
    }
}
