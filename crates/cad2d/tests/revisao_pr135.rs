//! Testes dos achados da revisão do PR 135 na planta (cad2d). Cada teste afirma o comportamento certo
//! e falhava antes da correção do achado dele.

use cad2d::vistas::{Escopo, ParametrosVista, Vista, camadas, gerar_planta};
use modelo::{
    Abertura, DetalheDaEsquadria, Fase, Forma2D, LadoReferencia, Parede, PontoPlanta, Projeto,
    TipoAbertura, TipoDeFolha,
};

mod comum_vistas;
use comum_vistas::ambiente;

/// Planta de um ambiente com uma parede de 4000 mm (eixo de x = 0 a 4000, 150 mm, `Centro`) e uma
/// porta de 1600 mm em x = 1000, sem sentido (`sentido: None`) e com o `detalhe` dado.
fn planta_da_porta(detalhe: Option<DetalheDaEsquadria>) -> Vista {
    let mut p = Projeto::novo("porta");
    let amb = ambiente(&mut p, "A", None);
    p.transacao("montar", |tx| {
        let parede = tx.inserir(Parede {
            ambiente: amb,
            nivel: None,
            inicio: PontoPlanta::novo(0.0, 0.0),
            fim: PontoPlanta::novo(4000.0, 0.0),
            espessura: 150.0,
            altura: 2700.0,
            lado_referencia: LadoReferencia::Centro,
            fase: Fase::Existente,
            etiquetas: vec![],
            material_face_esquerda: None,
            material_face_direita: None,
        });
        tx.inserir(Abertura {
            parede,
            tipo: TipoAbertura::Porta,
            posicao: 1000.0,
            largura: 1600.0,
            altura: 2100.0,
            peitoril: 0.0,
            sentido: None,
            detalhe,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        Ok(())
    })
    .unwrap();
    gerar_planta(&p, Escopo::Ambiente(amb), &ParametrosVista::default())
}

fn detalhe(folha: TipoDeFolha, folhas: u8) -> Option<DetalheDaEsquadria> {
    Some(DetalheDaEsquadria {
        folha,
        folhas,
        material: None,
        acabamento: String::new(),
        codigo: None,
    })
}

/// Arcos de giro na camada da abertura.
fn arcos(v: &Vista) -> usize {
    v.documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::ABERTURA && matches!(e.forma, Forma2D::Arco(_)))
        .count()
}

/// Faixa (mínimo, máximo) de uma sequência de valores.
fn faixa(valores: impl Iterator<Item = f64>) -> (f64, f64) {
    valores.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
        (lo.min(v), hi.max(v))
    })
}

/// Folhas (polilinhas) da camada da abertura, com a faixa de x e a de y de cada uma.
fn folhas(v: &Vista) -> Vec<((f64, f64), (f64, f64))> {
    v.documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Polilinha(p) if e.comuns.camada == camadas::ABERTURA => Some((
                faixa(p.vertices.iter().map(|q| q.x)),
                faixa(p.vertices.iter().map(|q| q.y)),
            )),
            _ => None,
        })
        .collect()
}

/// R4 (I5): a porta de correr não ganha arco de giro: a folha corre paralela à parede, no vão
/// (1000 a 2600 mm), dentro da espessura da parede (-75 a 75 mm).
#[test]
fn porta_de_correr_nao_tem_arco_e_a_folha_corre_paralela() {
    let v = planta_da_porta(detalhe(TipoDeFolha::Correr, 1));
    assert_eq!(arcos(&v), 0, "porta de correr ganhou arco de giro");
    let folhas = folhas(&v);
    assert_eq!(folhas.len(), 1, "{folhas:?}");
    let ((x0, x1), (y0, y1)) = folhas[0];
    assert!(
        (x0 - 1000.0).abs() < 1e-6 && (x1 - 2600.0).abs() < 1e-6,
        "{folhas:?}"
    );
    assert!(
        y0 >= -75.0 - 1e-6 && y1 <= 75.0 + 1e-6,
        "folha fora da parede: {folhas:?}"
    );
}

/// R4 (I5): a porta dupla tem as duas folhas, cada uma num batente (1000 a 1800 e 1800 a 2600 mm),
/// e sem sentido não ganha arco: o lado de abertura não está no arquivo.
#[test]
fn porta_dupla_sem_sentido_tem_duas_folhas_sem_arco() {
    let v = planta_da_porta(detalhe(TipoDeFolha::Giro, 2));
    assert_eq!(arcos(&v), 0, "porta dupla sem sentido ganhou arco");
    let folhas = folhas(&v);
    assert_eq!(folhas.len(), 2, "{folhas:?}");
    let mut faixas: Vec<(f64, f64)> = folhas.iter().map(|((x0, x1), _)| (*x0, *x1)).collect();
    faixas.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(
        (faixas[0].0 - 1000.0).abs() < 1e-6 && (faixas[0].1 - 1800.0).abs() < 1e-6,
        "{faixas:?}"
    );
    assert!(
        (faixas[1].0 - 1800.0).abs() < 1e-6 && (faixas[1].1 - 2600.0).abs() < 1e-6,
        "{faixas:?}"
    );
}

/// Guarda: porta sem sentido e sem detalhe segue como hoje, com a folha e o arco de giro (dobradiça à
/// esquerda, para o lado de referência).
#[test]
fn porta_sem_sentido_e_sem_detalhe_continua_com_arco() {
    let v = planta_da_porta(None);
    assert_eq!(arcos(&v), 1);
}
