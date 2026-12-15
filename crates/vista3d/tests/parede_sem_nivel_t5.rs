//! T5 (revisão do PR 133): no 3D, a parede sem nível fica na cota do nível mais baixo do projeto,
//! como na fachada (S3). Com um subsolo a -3000, a parede sem nível vai de -3000 a -200 (altura 2800).

use modelo::{Ambiente, Fase, LadoReferencia, Nivel, Parede, PontoPlanta, Projeto};
use vista3d::{CenaVista, CenasImportadas, ReferenciaObjeto};

fn projeto(com_subsolo: bool) -> Projeto {
    let mut p = Projeto::novo("T5");
    if com_subsolo {
        p.transacao("níveis", |tx| {
            tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 1,
                etiquetas: vec![],
            });
            tx.inserir(Nivel {
                nome: "Subsolo".into(),
                elevacao: -3000.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            Ok(())
        })
        .unwrap();
    }
    p.transacao("casa", |tx| {
        let ambiente = tx.inserir(Ambiente {
            nome: "Adega".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
            codigo: 1,
        });
        tx.inserir(Parede {
            ambiente,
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
        Ok(())
    })
    .unwrap();
    p
}

/// Os limites em z da única parede da cena.
fn faixa_z_da_parede(p: &Projeto) -> (f64, f64) {
    let cena = CenaVista::montar(p, &CenasImportadas::new());
    let paredes: Vec<_> = cena
        .objetos
        .iter()
        .filter(|o| matches!(o.referencia, ReferenciaObjeto::Parede { .. }))
        .collect();
    assert_eq!(paredes.len(), 1, "uma parede na cena");
    (paredes[0].caixa.min[2], paredes[0].caixa.max[2])
}

#[test]
fn t5_parede_sem_nivel_no_3d_fica_no_nivel_mais_baixo() {
    let (z_min, z_max) = faixa_z_da_parede(&projeto(true));
    assert!(
        (z_min + 3000.0).abs() < 1e-6,
        "base da parede a {z_min}, devia ser -3000"
    );
    assert!(
        (z_max + 200.0).abs() < 1e-6,
        "topo da parede a {z_max}, devia ser -200"
    );
}

#[test]
fn t5_sem_niveis_no_projeto_a_parede_continua_na_cota_zero() {
    let (z_min, z_max) = faixa_z_da_parede(&projeto(false));
    assert!(z_min.abs() < 1e-6, "base da parede a {z_min}, devia ser 0");
    assert!(
        (z_max - 2800.0).abs() < 1e-6,
        "topo da parede a {z_max}, devia ser 2800"
    );
}
