//! S9 (revisão 2 do PR 130): as linhas de esquadrias saem na ordem do código (letras, depois o
//! número: J2 antes de J10, e as janelas antes das portas), e não na ordem das medidas. O CSV e o
//! quadro do caderno usam esta mesma ordem.

use modelo::{
    Abertura, Ambiente, DetalheDaEsquadria, Fase, LadoReferencia, Nivel, Parede, PontoPlanta,
    Projeto, TipoAbertura, TipoDeFolha,
};
use quantitativos::{calcular, perfis_de_fabrica};

#[test]
fn esquadrias_saem_na_ordem_do_codigo_e_nao_na_das_medidas() {
    let mut p = Projeto::novo("Ordem S9");
    p.transacao("ordem S9", |tx| {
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
        // Medidas em ordem crescente de largura: P1 (600), J10 (1000), J2 (2000). Pela medida,
        // sairia P1, J10, J2; pelo código, J2, J10, P1 (letras, depois o número).
        for (posicao, largura, tipo, codigo) in [
            (500.0, 600.0, TipoAbertura::Porta, "P1"),
            (1500.0, 1000.0, TipoAbertura::Janela, "J10"),
            (3500.0, 2000.0, TipoAbertura::Janela, "J2"),
        ] {
            tx.inserir(Abertura {
                parede,
                tipo,
                posicao,
                largura,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: None,
                fase: Fase::Existente,
                etiquetas: vec![],
                detalhe: Some(DetalheDaEsquadria {
                    folha: TipoDeFolha::Correr,
                    folhas: 2,
                    material: None,
                    acabamento: "Alumínio preto".into(),
                    codigo: Some(codigo.into()),
                }),
            });
        }
        Ok(())
    })
    .expect("projeto de teste");

    let perfil = perfis_de_fabrica().remove(0);
    let q = calcular(&p, &perfil);
    let codigos: Vec<&str> = q.esquadrias.iter().map(|e| e.codigo.as_str()).collect();
    assert_eq!(codigos, vec!["J2", "J10", "P1"]);
}
