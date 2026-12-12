//! Teste de aceite D5: esquadrias agrupadas por (tipo, medidas, folha, folhas) e aviso QT010.

use modelo::{
    Abertura, Ambiente, DetalheDaEsquadria, Fase, LadoReferencia, Nivel, Parede, PontoPlanta,
    Projeto, TipoAbertura, TipoDeFolha,
};
use quantitativos::{calcular, perfis_de_fabrica};

#[test]
fn duas_janelas_iguais_e_uma_diferente_geram_dois_grupos_e_qt010_em_codigo_repetido() {
    let mut p = Projeto::novo("Esquadrias D5");
    p.transacao("esquadrias D5", |tx| {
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
            fim: PontoPlanta::novo(6000.0, 0.0),
            espessura: 150.0,
            altura: 2800.0,
            lado_referencia: LadoReferencia::Centro,
            material_face_esquerda: None,
            material_face_direita: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        for pos in [500.0, 2200.0] {
            tx.inserir(Abertura {
                parede,
                tipo: TipoAbertura::Janela,
                posicao: pos,
                largura: 1200.0,
                altura: 1200.0,
                peitoril: 1000.0,
                sentido: None,
                fase: Fase::Existente,
                etiquetas: vec![],
                detalhe: Some(DetalheDaEsquadria {
                    folha: TipoDeFolha::Correr,
                    folhas: 2,
                    material: None,
                    acabamento: "Alumínio preto".into(),
                    codigo: None,
                }),
            });
        }
        tx.inserir(Abertura {
            parede,
            tipo: TipoAbertura::Janela,
            posicao: 4000.0,
            largura: 1200.0,
            altura: 1200.0,
            peitoril: 1000.0,
            sentido: None,
            fase: Fase::Existente,
            etiquetas: vec![],
            detalhe: Some(DetalheDaEsquadria {
                folha: TipoDeFolha::MaximAr,
                folhas: 1,
                material: None,
                acabamento: "Alumínio branco".into(),
                codigo: None,
            }),
        });
        Ok(())
    })
    .expect("projeto válido");

    let q = calcular(&p, &perfis_de_fabrica()[0]);
    assert_eq!(
        q.esquadrias.len(),
        2,
        "devem existir exatamente 2 grupos de janela"
    );
    let correr = q
        .esquadrias
        .iter()
        .find(|e| e.folha == Some(TipoDeFolha::Correr))
        .expect("grupo Correr");
    assert_eq!(correr.quantidade, 2);
    assert_eq!(correr.folhas, Some(2));
    assert_eq!(correr.acabamento, "Alumínio preto");

    let maxim = q
        .esquadrias
        .iter()
        .find(|e| e.folha == Some(TipoDeFolha::MaximAr))
        .expect("grupo Maxim-ar");
    assert_eq!(maxim.quantidade, 1);
    assert_eq!(maxim.folhas, Some(1));
    assert_ne!(correr.codigo, maxim.codigo);

    // Testa código manual repetido em grupos diferentes -> QT010.
    let mut p2 = Projeto::novo("QT010");
    p2.transacao("qt010", |tx2| {
        let n2 = tx2.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2800.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let a2 = tx2.inserir(Ambiente {
            nome: "Sala".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: Some(n2),
            etiquetas: vec![],
            codigo: 1,
        });
        let par2 = tx2.inserir(Parede {
            ambiente: a2,
            nivel: None,
            inicio: PontoPlanta::novo(0.0, 0.0),
            fim: PontoPlanta::novo(5000.0, 0.0),
            espessura: 150.0,
            altura: 2800.0,
            lado_referencia: LadoReferencia::Centro,
            material_face_esquerda: None,
            material_face_direita: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        tx2.inserir(Abertura {
            parede: par2,
            tipo: TipoAbertura::Janela,
            posicao: 500.0,
            largura: 1000.0,
            altura: 1000.0,
            peitoril: 1000.0,
            sentido: None,
            fase: Fase::Existente,
            etiquetas: vec![],
            detalhe: Some(DetalheDaEsquadria {
                folha: TipoDeFolha::Correr,
                folhas: 2,
                material: None,
                acabamento: String::new(),
                codigo: Some("J-ESPECIAL".into()),
            }),
        });
        tx2.inserir(Abertura {
            parede: par2,
            tipo: TipoAbertura::Janela,
            posicao: 2500.0,
            largura: 1500.0,
            altura: 1000.0,
            peitoril: 1000.0,
            sentido: None,
            fase: Fase::Existente,
            etiquetas: vec![],
            detalhe: Some(DetalheDaEsquadria {
                folha: TipoDeFolha::MaximAr,
                folhas: 1,
                material: None,
                acabamento: String::new(),
                codigo: Some("J-ESPECIAL".into()),
            }),
        });
        Ok(())
    })
    .expect("projeto válido");

    let q2 = calcular(&p2, &perfis_de_fabrica()[0]);
    assert!(
        q2.avisos.iter().any(|a| a.codigo == "QT010"),
        "código repetido em grupos diferentes deve emitir aviso QT010"
    );
}
