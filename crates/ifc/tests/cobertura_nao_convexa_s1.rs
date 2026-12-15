//! S1 (revisão 2 do PR 130): no IFC, cobertura com 2 ou mais águas sobre contorno não convexo sai como
//! uma laje plana no contorno (FlatRoof, uma placa), sem as águas inclinadas. A cobertura entra pelo
//! caminho de arquivo antigo, porque a transação já recusa esse caso.

use ifc::{exportar, perfis_de_fabrica};
use modelo::{Agua, Cobertura, Fase, Id, Nivel, PontoPlanta, Projeto};

const L: [(f64, f64); 6] = [
    (0.0, 0.0),
    (10_000.0, 0.0),
    (10_000.0, 4_000.0),
    (4_000.0, 4_000.0),
    (4_000.0, 10_000.0),
    (0.0, 10_000.0),
];

fn pts(v: &[(f64, f64)]) -> Vec<PontoPlanta> {
    v.iter().map(|&(x, y)| PontoPlanta::novo(x, y)).collect()
}

fn projeto_antigo(contorno: &[(f64, f64)], n: usize) -> Projeto {
    let mut p = Projeto::novo("S1 ifc");
    let (nivel, _): (Id<Nivel>, _) = p
        .transacao("nível", |tx| {
            Ok(tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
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

fn texto_do_ifc(p: &Projeto) -> (usize, String) {
    let perfil = &perfis_de_fabrica()[0];
    let exp = exportar(p, perfil, 1_765_000_000).expect("exporta");
    let texto = std::str::from_utf8(exp.arquivos.get(ifc::NOME_DO_IFC).unwrap())
        .unwrap()
        .to_owned();
    (exp.contagens.coberturas, texto)
}

#[test]
fn s1_ifc_de_cobertura_em_l_sai_como_uma_laje_plana_no_contorno() {
    let p = projeto_antigo(&L, 6);
    let (coberturas, texto) = texto_do_ifc(&p);
    assert_eq!(coberturas, 1);
    assert!(texto.contains("IFCROOF("), "deve conter IfcRoof");
    assert!(
        texto.contains(".FLAT_ROOF."),
        "o telhado devia ser FLAT_ROOF"
    );
    assert!(!texto.contains("HIP_ROOF") && !texto.contains("GABLE_ROOF"));
    let placas = texto.lines().filter(|l| l.contains(",.ROOF.)")).count();
    assert_eq!(placas, 1, "uma placa só, sem as águas inclinadas: {placas}");
}

#[test]
fn s1_ifc_de_cobertura_convexa_continua_com_uma_placa_por_agua() {
    let p = projeto_antigo(
        &[
            (0.0, 0.0),
            (4_000.0, 0.0),
            (4_000.0, 4_000.0),
            (0.0, 4_000.0),
        ],
        4,
    );
    let (_, texto) = texto_do_ifc(&p);
    assert!(texto.contains(".HIP_ROOF."));
    let placas = texto.lines().filter(|l| l.contains(",.ROOF.)")).count();
    assert_eq!(placas, 4);
}

/// S1 (revisão 2 do PR 135): a lista `RelatedObjects` do `IfcRelAggregates` da cobertura vai entre
/// parênteses, como manda o STEP (o leitor, e qualquer leitor externo, lê a 6ª posição como lista).
/// Antes saía `...,#43,#56,#71)`: 7 atributos, e só a 1ª água era lida como filha da cobertura.
#[test]
fn cobertura_de_duas_aguas_grava_os_filhos_do_aggregates_entre_parenteses() {
    let mut p = Projeto::novo("S1 ifc duas águas");
    p.transacao("nível e cobertura de duas águas", |tx| {
        let nivel = tx.inserir(Nivel {
            nome: "Superior".into(),
            elevacao: 3000.0,
            pe_direito: 2800.0,
            ordem: 1,
            etiquetas: vec![],
        });
        tx.inserir(Cobertura {
            nivel,
            contorno: pts(&[
                (0.0, 0.0),
                (6_000.0, 0.0),
                (6_000.0, 4_000.0),
                (0.0, 4_000.0),
            ]),
            aguas: vec![
                Agua {
                    aresta_baixa: (0, 1),
                    caimento: Some(30.0),
                },
                Agua {
                    aresta_baixa: (2, 3),
                    caimento: Some(30.0),
                },
            ],
            beiral: 500.0,
            platibanda: None,
            material: None,
            acabamento: "Telha".into(),
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        Ok(())
    })
    .expect("projeto");
    let (_, texto) = texto_do_ifc(&p);
    let roof = texto
        .lines()
        .find(|l| l.contains("IFCROOF("))
        .and_then(|l| l.split('=').next())
        .expect("IfcRoof no arquivo")
        .to_owned();
    let relacao = texto
        .lines()
        .find(|l| l.contains("IFCRELAGGREGATES(") && l.contains(&format!("$,$,{roof},")))
        .expect("IfcRelAggregates da cobertura");
    let filhos = relacao.split(&format!("$,$,{roof},")).nth(1).unwrap();
    assert!(
        filhos.starts_with('('),
        "a lista de filhos do IfcRelAggregates não está entre parênteses: {relacao}"
    );
    assert!(
        filhos.trim_end_matches(';').ends_with(')'),
        "a lista de filhos não fecha: {relacao}"
    );
}
