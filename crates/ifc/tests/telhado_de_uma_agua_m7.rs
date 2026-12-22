//! M7 (revisão do PR 3): no IFC, telhado de uma água com caimento sai como `.SHED_ROOF.`. Sem caimento
//! definido, continua `.FLAT_ROOF.`.

use ifc::{exportar, perfis_de_fabrica};
use modelo::{Agua, Cobertura, Fase, Nivel, PontoPlanta, Projeto};

fn projeto_com_uma_agua(caimento: Option<f64>) -> Projeto {
    let mut p = Projeto::novo("M7 ifc");
    let nivel = p
        .transacao("nível", |tx| {
            Ok(tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            }))
        })
        .expect("nível")
        .0;
    p.transacao("cobertura de uma água", |tx| {
        Ok(tx.inserir(Cobertura {
            nivel,
            contorno: [
                (0.0, 0.0),
                (4_000.0, 0.0),
                (4_000.0, 4_000.0),
                (0.0, 4_000.0),
            ]
            .iter()
            .map(|&(x, y)| PontoPlanta::novo(x, y))
            .collect(),
            aguas: vec![Agua {
                aresta_baixa: (0, 1),
                caimento,
            }],
            beiral: 0.0,
            platibanda: None,
            material: None,
            acabamento: String::new(),
            fase: Fase::Construir,
            etiquetas: vec![],
        }))
    })
    .expect("cobertura");
    p
}

fn tipo_do_telhado(p: &Projeto) -> String {
    let perfil = &perfis_de_fabrica()[0];
    let exp = exportar(p, perfil, 1_765_000_000).expect("exporta");
    let texto = std::str::from_utf8(exp.arquivos.get(ifc::NOME_DO_IFC).unwrap()).unwrap();
    let linha = texto
        .lines()
        .find(|l| l.contains("IFCROOF("))
        .expect("IFCROOF no arquivo");
    linha
        .rsplit(',')
        .next()
        .expect("último campo")
        .trim_end_matches(");")
        .to_owned()
}

#[test]
fn agua_unica_com_caimento_sai_como_shed_roof() {
    let p = projeto_com_uma_agua(Some(30.0));
    assert_eq!(tipo_do_telhado(&p), ".SHED_ROOF.");
}

#[test]
fn agua_unica_sem_caimento_continua_flat_roof() {
    assert_eq!(tipo_do_telhado(&projeto_com_uma_agua(None)), ".FLAT_ROOF.");
}
