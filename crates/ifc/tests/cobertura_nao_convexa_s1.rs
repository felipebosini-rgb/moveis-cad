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
