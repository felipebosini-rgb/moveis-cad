//! A6 (PR 4): códigos de esquadria. O código digitado reserva o número; a numeração automática
//! segue o nível e a posição (x, depois y), como pede o briefing D5.

use modelo::{
    Abertura, Ambiente, DetalheDaEsquadria, Fase, LadoReferencia, Nivel, Parede, PontoPlanta,
    Projeto, TipoAbertura, TipoDeFolha,
};
use quantitativos::{calcular, perfis_de_fabrica};

/// Uma parede de 8 m e uma janela por `(posição, largura, código digitado)`.
fn projeto_com_janelas(janelas: &[(f64, f64, Option<&str>)]) -> Projeto {
    let mut p = Projeto::novo("codigos A6");
    let janelas: Vec<(f64, f64, Option<String>)> = janelas
        .iter()
        .map(|(x, l, c)| (*x, *l, c.map(str::to_owned)))
        .collect();
    p.transacao("codigos A6", |tx| {
        let nivel = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2800.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let amb = tx.inserir(Ambiente {
            nome: "Sala".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: Some(nivel),
            etiquetas: vec![],
            codigo: 1,
        });
        let parede = tx.inserir(Parede {
            ambiente: amb,
            nivel: None,
            inicio: PontoPlanta::novo(0.0, 0.0),
            fim: PontoPlanta::novo(8000.0, 0.0),
            espessura: 150.0,
            altura: 2800.0,
            lado_referencia: LadoReferencia::Centro,
            material_face_esquerda: None,
            material_face_direita: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        for (pos, larg, cod) in janelas.clone() {
            tx.inserir(Abertura {
                parede,
                tipo: TipoAbertura::Janela,
                posicao: pos,
                largura: larg,
                altura: 1200.0,
                peitoril: 1000.0,
                sentido: None,
                fase: Fase::Existente,
                etiquetas: vec![],
                detalhe: Some(DetalheDaEsquadria {
                    folha: TipoDeFolha::Correr,
                    folhas: 2,
                    material: None,
                    acabamento: String::new(),
                    codigo: cod,
                }),
            });
        }
        Ok(())
    })
    .expect("montar projeto");
    p
}

/// A6: o código "J1" digitado para uma janela não pode ser dado também à janela automática: a
/// automática pula o número reservado e sai "J2".
#[test]
fn a6_codigo_digitado_reserva_o_numero_da_numeracao_automatica() {
    let p = projeto_com_janelas(&[(500.0, 1200.0, Some("J1")), (3000.0, 1500.0, None)]);
    let q = calcular(&p, &perfis_de_fabrica()[0]);
    let mut codigos: Vec<String> = q.esquadrias.iter().map(|e| e.codigo.clone()).collect();
    codigos.sort();
    assert_eq!(
        codigos,
        vec!["J1".to_string(), "J2".to_string()],
        "{codigos:?}"
    );
}

/// A6: o aviso QT010 aparece quando dois grupos diferentes levam o mesmo código digitado.
#[test]
fn a6_dois_grupos_com_o_mesmo_codigo_digitado_geram_qt010() {
    let p = projeto_com_janelas(&[(500.0, 1200.0, Some("J1")), (3000.0, 1500.0, Some("J1"))]);
    let q = calcular(&p, &perfis_de_fabrica()[0]);
    assert!(
        q.avisos.iter().any(|a| a.codigo == "QT010"),
        "faltou o aviso QT010: {:?}",
        q.avisos.iter().map(|a| a.codigo).collect::<Vec<_>>()
    );
}

/// A6: a numeração segue a posição (x) da parede, não a ordem das medidas. A janela mais à
/// esquerda (1500 mm) leva J1, mesmo sendo maior que a da direita (1200 mm).
#[test]
fn a6_numeracao_segue_a_posicao_na_parede() {
    let p = projeto_com_janelas(&[(3000.0, 1200.0, None), (500.0, 1500.0, None)]);
    let q = calcular(&p, &perfis_de_fabrica()[0]);
    let da_esquerda = q
        .esquadrias
        .iter()
        .find(|e| (e.largura_m - 1.5).abs() < 1e-9)
        .expect("grupo de 1500 mm");
    assert_eq!(da_esquerda.codigo, "J1");
    let da_direita = q
        .esquadrias
        .iter()
        .find(|e| (e.largura_m - 1.2).abs() < 1e-9)
        .expect("grupo de 1200 mm");
    assert_eq!(da_direita.codigo, "J2");
}
