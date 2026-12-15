//! T8 (revisão do PR 133): empate de posição na numeração das esquadrias desempata pelas medidas,
//! não pela ordem de iteração dos ids (que muda a cada projeto). Duas janelas na mesma posição, sem
//! código digitado: a de menor largura sai como J1, em qualquer ordem de inserção.

use modelo::{
    Abertura, Ambiente, Fase, LadoReferencia, Nivel, Parede, PontoPlanta, Projeto, TipoAbertura,
};
use quantitativos::{calcular, perfis_de_fabrica};

/// Um projeto com duas janelas na mesma posição (mesma parede, mesmo x), inseridas na ordem dada
/// por `larguras`. Os ids são novos a cada chamada.
fn projeto_com_janelas_no_mesmo_lugar(larguras: &[f64]) -> Projeto {
    let mut p = Projeto::novo("Empate T8");
    p.transacao("empate T8", |tx| {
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
        for &largura in larguras {
            tx.inserir(Abertura {
                parede,
                tipo: TipoAbertura::Janela,
                posicao: 3500.0,
                largura,
                altura: 1200.0,
                peitoril: 900.0,
                sentido: None,
                fase: Fase::Existente,
                etiquetas: vec![],
                detalhe: None,
            });
        }
        Ok(())
    })
    .expect("projeto de teste");
    p
}

/// Código automático de cada largura (em mm) do quadro.
fn codigo_por_largura(p: &Projeto) -> Vec<(i64, String)> {
    let perfil = perfis_de_fabrica().remove(0);
    let q = calcular(p, &perfil);
    let mut saida: Vec<(i64, String)> = q
        .esquadrias
        .iter()
        .map(|e| ((e.largura_m * 1000.0).round() as i64, e.codigo.clone()))
        .collect();
    saida.sort();
    saida
}

#[test]
fn empate_de_posicao_desempata_pela_medida_em_qualquer_ordem_de_insercao() {
    let esperado = vec![(1000, "J1".to_string()), (2000, "J2".to_string())];
    // Várias vezes, com ids novos: a ordem de iteração dos ids muda, e o resultado não pode mudar.
    for _ in 0..8 {
        let maior_primeiro = projeto_com_janelas_no_mesmo_lugar(&[2000.0, 1000.0]);
        assert_eq!(codigo_por_largura(&maior_primeiro), esperado);
        let menor_primeiro = projeto_com_janelas_no_mesmo_lugar(&[1000.0, 2000.0]);
        assert_eq!(codigo_por_largura(&menor_primeiro), esperado);
    }
}
