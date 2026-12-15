//! S1 (revisão 2 do PR 130): cobertura com 2 ou mais águas sobre contorno não convexo sai plana na
//! base (com a espessura do telhado) no corte e na fachada, só com o contorno na planta de cobertura,
//! e vira pendência de conferência no caderno. A cobertura entra pelo caminho de arquivo antigo, porque
//! a transação já recusa criar esse caso.

use cad2d::caderno::{TipoDePendencia, pendencias};
use cad2d::vistas::{
    Escopo, Olhar, ParametrosVista, camadas, gerar_cobertura, gerar_corte, gerar_fachada,
};
use modelo::{Agua, Cobertura, DirecaoCardeal, Fase, Forma2D, Id, Nivel, PontoPlanta, Projeto};

const L: [(f64, f64); 6] = [
    (0.0, 0.0),
    (10_000.0, 0.0),
    (10_000.0, 4_000.0),
    (4_000.0, 4_000.0),
    (4_000.0, 10_000.0),
    (0.0, 10_000.0),
];

const ESPESSURA: f64 = 120.0;

fn pts(v: &[(f64, f64)]) -> Vec<PontoPlanta> {
    v.iter().map(|&(x, y)| PontoPlanta::novo(x, y)).collect()
}

/// Projeto com um nível de pé-direito 3000 e uma cobertura de `contorno` com `n` águas a 30%. A cobertura
/// nasce convexa (a transação aceita) e o contorno e as águas são trocados no JSON, como um arquivo
/// antigo que aceitava o caso. A desserialização não recusa.
fn projeto_antigo(contorno: &[(f64, f64)], n: usize) -> Projeto {
    let mut p = Projeto::novo("S1 cad2d");
    let (nivel, _) = p
        .transacao("nível", |tx| {
            Ok(tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 3000.0,
                ordem: 0,
                etiquetas: vec![],
            }))
        })
        .expect("nível");
    let (id, _) = p
        .transacao("cobertura convexa", |tx| {
            Ok(tx.inserir(Cobertura {
                nivel,
                contorno: pts(&[
                    (0.0, 0.0),
                    (4_000.0, 0.0),
                    (4_000.0, 4_000.0),
                    (0.0, 4_000.0),
                ]),
                aguas: (0..4)
                    .map(|i| Agua {
                        aresta_baixa: (i, (i + 1) % 4),
                        caimento: Some(30.0),
                    })
                    .collect(),
                beiral: 0.0,
                platibanda: None,
                material: None,
                acabamento: String::new(),
                fase: Fase::Construir,
                etiquetas: vec![],
            }))
        })
        .expect("convexa");
    let aguas: Vec<Agua> = (0..n)
        .map(|i| Agua {
            aresta_baixa: (i, (i + 1) % contorno.len()),
            caimento: Some(30.0),
        })
        .collect();
    let mut json = serde_json::to_value(&p).expect("json");
    let entrada = json["coberturas"][id.uuid().to_string()]
        .as_object_mut()
        .expect("cobertura no json");
    entrada.insert(
        "contorno".into(),
        serde_json::to_value(pts(contorno)).unwrap(),
    );
    entrada.insert("aguas".into(), serde_json::to_value(aguas).unwrap());
    serde_json::from_value(json).expect("arquivo antigo abre")
}

fn nivel_de(p: &Projeto) -> Id<Nivel> {
    p.niveis().iter().next().expect("nível").0
}

/// Alturas (y) de todas as polilinhas da camada da cobertura de um desenho.
fn alturas_da_cobertura(doc: &modelo::Documento2D) -> Vec<Vec<f64>> {
    let mut out = Vec::new();
    for e in doc
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::COBERTURA)
    {
        if let Forma2D::Polilinha(pl) = &e.forma {
            out.push(pl.vertices.iter().map(|v| v.y).collect());
        }
    }
    out
}

/// Cada polilinha da cobertura tem alturas só na base e na base mais a espessura (laje plana).
fn so_base_e_espessura(alturas: &[Vec<f64>]) -> bool {
    !alturas.is_empty()
        && alturas.iter().all(|ys| {
            let base = ys.iter().copied().fold(f64::INFINITY, f64::min);
            ys.iter()
                .all(|y| (y - base).abs() < 1e-6 || (y - base - ESPESSURA).abs() < 1e-6)
        })
}

#[test]
fn s1_corte_de_cobertura_em_l_sai_plano_na_base_com_a_espessura() {
    let p = projeto_antigo(&L, 6);
    let v = gerar_corte(
        &p,
        Escopo::Nivel(Some(nivel_de(&p))),
        PontoPlanta::novo(-500.0, 2_000.0),
        PontoPlanta::novo(10_500.0, 2_000.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    let alturas = alturas_da_cobertura(&v.documento);
    assert!(
        so_base_e_espessura(&alturas),
        "corte com inclinação inventada: {alturas:?}"
    );
}

#[test]
fn s1_fachada_de_cobertura_em_l_sai_como_placa_plana() {
    let p = projeto_antigo(&L, 6);
    let v = gerar_fachada(&p, DirecaoCardeal::Norte, &ParametrosVista::default());
    let alturas = alturas_da_cobertura(&v.documento);
    assert!(
        so_base_e_espessura(&alturas),
        "fachada com inclinação inventada: {alturas:?}"
    );
}

#[test]
fn s1_planta_de_cobertura_so_com_contorno_e_aviso() {
    let p = projeto_antigo(&L, 6);
    let v = gerar_cobertura(&p, &ParametrosVista::default());
    let textos: Vec<String> = v
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect();
    assert!(
        textos.iter().any(|t| t == "CONTORNO NÃO CONVEXO: CONFERIR"),
        "falta o aviso na planta: {textos:?}"
    );
    assert!(
        !textos.iter().any(|t| t.starts_with("i = ")),
        "a planta não pode mostrar caimento de água que não existe: {textos:?}"
    );
}

#[test]
fn s1_caderno_pede_conferencia_da_cobertura_e_o_convexo_nao() {
    let p = projeto_antigo(&L, 6);
    let pend = pendencias(&p);
    let achada: Vec<_> = pend
        .iter()
        .filter(|x| x.descricao == "Cobertura 1: contorno não convexo com várias águas, conferir")
        .collect();
    assert_eq!(achada.len(), 1, "pendências: {pend:?}");
    assert_eq!(achada[0].tipo, TipoDePendencia::ItemNaoConferido);

    let convexa = projeto_antigo(
        &[
            (0.0, 0.0),
            (4_000.0, 0.0),
            (4_000.0, 4_000.0),
            (0.0, 4_000.0),
        ],
        4,
    );
    assert!(
        !pendencias(&convexa)
            .iter()
            .any(|x| x.descricao.contains("contorno não convexo")),
        "contorno convexo não pede conferência"
    );
}
