//! PR 8: fase, etiqueta oculta e filtro de ambiente valem para a esquadria como para a parede. Cada um dos
//! três é um teste de cena: a parede e a porta/janela da mesma parede passam pelo mesmo caminho.

use modelo::{
    Abertura, Ambiente, DetalheDaEsquadria, Etiqueta, Fase, LadoReferencia, Parede, PontoPlanta,
    Projeto, TipoAbertura, TipoDeFolha,
};
use vista3d::reforma::aplicar_fase_da_reforma;
use vista3d::{CenaVista, ObjetoVista, ReferenciaObjeto, TipoIa};

/// Parede `Existente` com uma porta a demolir e uma janela a construir; e uma parede a demolir.
/// Devolve o projeto e os ids das duas paredes e das duas aberturas, nessa ordem.
fn projeto_de_fases(
    etiqueta_oculta: bool,
) -> (Projeto, [modelo::Id<Parede>; 2], [modelo::Id<Abertura>; 2]) {
    let mut projeto = Projeto::novo("fases da esquadria (PR 8)");
    let (ids, _) = projeto
        .transacao("fases", |tx| {
            let marca = etiqueta_oculta.then(|| {
                tx.inserir(Etiqueta {
                    nome: "Marca oculta".into(),
                    cor: [230, 126, 34],
                    visivel: false,
                })
            });
            let etiquetas: Vec<_> = marca.into_iter().collect();
            let ambiente = tx.inserir(Ambiente {
                codigo: 1,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            });
            let mut parede = |inicio: (f64, f64), fim: (f64, f64), fase: Fase| {
                tx.inserir(Parede {
                    ambiente,
                    nivel: None,
                    inicio: PontoPlanta {
                        x: inicio.0,
                        y: inicio.1,
                    },
                    fim: PontoPlanta { x: fim.0, y: fim.1 },
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: LadoReferencia::Centro,
                    fase,
                    etiquetas: etiquetas.clone(),
                    material_face_esquerda: None,
                    material_face_direita: None,
                })
            };
            let existente = parede((0.0, 0.0), (4000.0, 0.0), Fase::Existente);
            let a_demolir = parede((0.0, 2000.0), (4000.0, 2000.0), Fase::Demolir);
            let folha = |f: TipoDeFolha| {
                Some(DetalheDaEsquadria {
                    folha: f,
                    folhas: 1,
                    material: None,
                    acabamento: String::new(),
                    codigo: None,
                })
            };
            let porta_a_demolir = tx.inserir(Abertura {
                parede: existente,
                tipo: TipoAbertura::Porta,
                posicao: 500.0,
                largura: 900.0,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: None,
                detalhe: folha(TipoDeFolha::Giro),
                fase: Fase::Demolir,
                etiquetas: etiquetas.clone(),
            });
            let janela_a_construir = tx.inserir(Abertura {
                parede: existente,
                tipo: TipoAbertura::Janela,
                posicao: 2000.0,
                largura: 1200.0,
                altura: 1000.0,
                peitoril: 900.0,
                sentido: None,
                detalhe: folha(TipoDeFolha::Correr),
                fase: Fase::Construir,
                etiquetas: etiquetas.clone(),
            });
            Ok((
                [existente, a_demolir],
                [porta_a_demolir, janela_a_construir],
            ))
        })
        .expect("transacao");
    (projeto, ids.0, ids.1)
}

/// O objeto da cena de uma abertura (a esquadria), se houver.
fn esquadria_de(cena: &CenaVista, abertura: modelo::Id<Abertura>) -> Option<&ObjetoVista> {
    cena.objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Abertura { abertura })
}

/// O objeto da cena de uma parede.
fn parede_de(cena: &CenaVista, parede: modelo::Id<Parede>) -> Option<&ObjetoVista> {
    cena.objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Parede { parede })
}

#[test]
fn fase_tira_ou_mostra_a_esquadria_como_a_parede() {
    let (projeto, [existente, a_demolir], [porta_a_demolir, janela_a_construir]) =
        projeto_de_fases(false);
    let montada = CenaVista::montar(&projeto, &Default::default());
    assert!(
        esquadria_de(&montada, porta_a_demolir).is_some(),
        "a porta a demolir tem esquadria antes do filtro"
    );
    assert!(parede_de(&montada, a_demolir).is_some());

    // Sem mostrar o que será demolido: a porta a demolir e a parede a demolir saem; a janela a construir
    // e a parede existente ficam.
    let mut escondida = CenaVista::montar(&projeto, &Default::default());
    aplicar_fase_da_reforma(&mut escondida, &projeto, false);
    assert!(
        esquadria_de(&escondida, porta_a_demolir).is_none(),
        "esquadria a demolir sai"
    );
    assert!(
        parede_de(&escondida, a_demolir).is_none(),
        "parede a demolir sai"
    );
    assert!(
        esquadria_de(&escondida, janela_a_construir).is_some(),
        "esquadria a construir fica"
    );
    assert!(
        parede_de(&escondida, existente).is_some(),
        "parede existente fica"
    );

    // Mostrando: a esquadria a demolir fica, com a aparência "A demolir", como a parede.
    let mut mostrada = CenaVista::montar(&projeto, &Default::default());
    aplicar_fase_da_reforma(&mut mostrada, &projeto, true);
    let ap_demolir = mostrada
        .aparencias
        .iter()
        .position(|a| a.nome == "A demolir")
        .expect("aparência A demolir");
    for (objeto, quem) in [
        (esquadria_de(&mostrada, porta_a_demolir), "esquadria"),
        (parede_de(&mostrada, a_demolir), "parede"),
    ] {
        let objeto = objeto.unwrap_or_else(|| panic!("{quem} a demolir fica na cena"));
        assert!(
            objeto.afastamento_do_desenho_mm > 0.0,
            "{quem} leva o afastamento do desenho"
        );
        assert!(
            objeto.malha.aparencias.contains(&(ap_demolir as u32 + 1)),
            "{quem} usa a aparência A demolir"
        );
    }
    assert!(esquadria_de(&mostrada, janela_a_construir).is_some());
}

#[test]
fn etiqueta_oculta_nao_tira_a_esquadria_da_cena_como_nao_tira_a_parede() {
    let (projeto, [existente, _], [porta_a_demolir, janela_a_construir]) = projeto_de_fases(true);
    let cena = CenaVista::montar(&projeto, &Default::default());
    // A marca oculta está na parede e nas aberturas: nenhum dos dois some da cena por causa dela.
    assert!(
        parede_de(&cena, existente).is_some(),
        "parede com etiqueta oculta fica"
    );
    assert!(
        esquadria_de(&cena, janela_a_construir).is_some(),
        "esquadria com etiqueta oculta fica"
    );
    assert!(
        esquadria_de(&cena, porta_a_demolir).is_some(),
        "esquadria com etiqueta oculta, a demolir, fica sem filtro"
    );
}

#[test]
fn ambiente_classifica_a_esquadria_como_a_parede() {
    let (projeto, [existente, _], [porta_a_demolir, janela_a_construir]) = projeto_de_fases(false);
    let cena = CenaVista::montar(&projeto, &Default::default());
    let papel_parede = parede_de(&cena, existente)
        .and_then(|o| o.papel.clone())
        .expect("parede com papel");
    assert_eq!(papel_parede.tipo, TipoIa::Ambiente);
    for abertura in [porta_a_demolir, janela_a_construir] {
        let papel = esquadria_de(&cena, abertura)
            .and_then(|o| o.papel.clone())
            .expect("esquadria com papel");
        // Mesmo tipo da parede (o ambiente), e um grupo próprio, para os passes da IA contarem a esquadria
        // junto com a envoltória do ambiente.
        assert_eq!(
            papel.tipo,
            TipoIa::Ambiente,
            "esquadria é envoltória do ambiente, como a parede"
        );
        assert_ne!(
            papel.grupo, papel_parede.grupo,
            "grupo da esquadria é o dela, não o da parede"
        );
    }
}
