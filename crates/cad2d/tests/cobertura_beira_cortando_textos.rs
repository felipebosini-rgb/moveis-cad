//! Textos de conferência do S6 (beira de uma água cortando o contorno). S1 mantém o aviso "CONTORNO
//! NÃO CONVEXO: CONFERIR"; S6 mostra "BEIRA CORTA O CONTORNO: CONFERIR" na planta de cobertura, no corte
//! e no caderno. A cobertura entra pelo caminho de arquivo antigo, porque a transação já recusa o caso.

use cad2d::caderno::pendencias;
use cad2d::vistas::{Escopo, Olhar, ParametrosVista, gerar_cobertura, gerar_corte};
use modelo::{Agua, Cobertura, Fase, Forma2D, Id, Nivel, PontoPlanta, Projeto};

const L: [(f64, f64); 6] = [
    (0.0, 0.0),
    (10_000.0, 0.0),
    (10_000.0, 4_000.0),
    (4_000.0, 4_000.0),
    (4_000.0, 10_000.0),
    (0.0, 10_000.0),
];

const S1: &str = "CONTORNO NÃO CONVEXO: CONFERIR";
const S6: &str = "BEIRA CORTA O CONTORNO: CONFERIR";

fn pts(v: &[(f64, f64)]) -> Vec<PontoPlanta> {
    v.iter().map(|&(x, y)| PontoPlanta::novo(x, y)).collect()
}

/// Projeto com um nível e uma cobertura de `contorno` com as águas `arestas` (índices de vértice), a
/// 30%. A cobertura nasce convexa (a transação aceita) e o contorno e as águas são trocados no JSON,
/// como um arquivo antigo que aceitava o caso. A desserialização não recusa.
fn projeto_antigo(contorno: &[(f64, f64)], arestas: &[(usize, usize)]) -> Projeto {
    let mut p = Projeto::novo("S6 textos");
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
                aguas: vec![Agua {
                    aresta_baixa: (0, 1),
                    caimento: Some(30.0),
                }],
                beiral: 0.0,
                platibanda: None,
                material: None,
                acabamento: String::new(),
                fase: Fase::Construir,
                etiquetas: vec![],
            }))
        })
        .expect("convexa");
    let aguas: Vec<Agua> = arestas
        .iter()
        .map(|&aresta_baixa| Agua {
            aresta_baixa,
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

fn textos_da_planta(p: &Projeto) -> Vec<String> {
    let v = gerar_cobertura(p, &ParametrosVista::default());
    v.documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect()
}

/// S6: a aresta (2, 3) do L é a beira do braço de cima, e corta o contorno. Uma água só: não é S1.
fn l_com_beira_que_corta() -> Projeto {
    projeto_antigo(&L, &[(2, 3)])
}

#[test]
fn s6_planta_de_cobertura_mostra_o_aviso_da_beira_e_nao_o_do_contorno() {
    let textos = textos_da_planta(&l_com_beira_que_corta());
    assert!(
        textos.iter().any(|t| t == S6),
        "falta o aviso de S6: {textos:?}"
    );
    assert!(
        !textos.iter().any(|t| t == S1),
        "S6 não é contorno não convexo: {textos:?}"
    );
}

#[test]
fn s1_planta_de_cobertura_continua_com_o_aviso_do_contorno() {
    // Duas águas no L: S1 (e S6, pela aresta que corta). Vale o texto do S1.
    let p = projeto_antigo(&L, &[(0, 1), (2, 3)]);
    let textos = textos_da_planta(&p);
    assert!(
        textos.iter().any(|t| t == S1),
        "falta o aviso de S1: {textos:?}"
    );
    assert!(
        !textos.iter().any(|t| t == S6),
        "S1 mantém o seu texto: {textos:?}"
    );
}

#[test]
fn s6_corte_mostra_o_aviso_da_beira_e_nao_o_do_contorno() {
    let p = l_com_beira_que_corta();
    let v = gerar_corte(
        &p,
        Escopo::Nivel(Some(nivel_de(&p))),
        PontoPlanta::novo(-500.0, 2_000.0),
        PontoPlanta::novo(10_500.0, 2_000.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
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
        textos.iter().any(|t| t == S6),
        "falta o aviso de S6 no corte: {textos:?}"
    );
    assert!(
        !textos.iter().any(|t| t == S1),
        "S6 não é contorno não convexo: {textos:?}"
    );
}

#[test]
fn s6_caderno_descreve_a_beira_cortando_e_nao_o_contorno_nao_convexo() {
    let p = l_com_beira_que_corta();
    let descricoes: Vec<String> = pendencias(&p).into_iter().map(|x| x.descricao).collect();
    assert!(
        descricoes
            .iter()
            .any(|d| d == "Cobertura 1: beira de uma água cortando o contorno, conferir"),
        "pendências: {descricoes:?}"
    );
    assert!(
        !descricoes
            .iter()
            .any(|d| d.contains("contorno não convexo")),
        "S6 não é contorno não convexo: {descricoes:?}"
    );
}
