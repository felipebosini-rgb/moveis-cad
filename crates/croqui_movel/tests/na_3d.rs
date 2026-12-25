//! O móvel criado na parede aparece na 3D: é a mesma `CenaVista` que a aba 3D do iPad monta. Cada chapa do móvel
//! tem o seu objeto, e a caixa desses objetos tem a largura e a altura do móvel (a 0,1 mm).

mod comum;

use chapas::IdsAleatorios;
use comum::{cena, face_de, ret};
use croqui_movel::{TipoDeMovel, criar_movel};
use vista3d::{CenaVista, CenasImportadas, ReferenciaObjeto};

/// Um balcão de 800 x 870 mm riscado na sala: toda chapa dele tem um objeto na cena 3D, e a caixa desses objetos
/// mede 800 mm de largura e 870 mm de altura.
#[test]
fn balcao_criado_aparece_na_3d_com_as_chapas_dele() {
    let mut c = cena(0.0);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let (criado, _) = criar_movel(
        &mut c.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(500.0, 1300.0, 40.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("balcão");
    let movel = criado.movel;
    let chapas: Vec<_> = c.projeto.chapas_do_movel(movel).map(|(id, _)| id).collect();
    assert!(!chapas.is_empty(), "o balcão tem chapas");

    let cena_3d = CenaVista::montar(&c.projeto, &CenasImportadas::new());
    for chapa in &chapas {
        assert!(
            cena_3d.objetos.iter().any(|o| matches!(
                o.referencia,
                ReferenciaObjeto::Chapa { chapa: c2, movel: m2 } if c2 == *chapa && m2 == movel
            )),
            "chapa do móvel sem objeto na 3D"
        );
    }

    let objetos_do_movel: Vec<_> = cena_3d
        .objetos
        .iter()
        .filter(
            |o| matches!(o.referencia, ReferenciaObjeto::Chapa { movel: m2, .. } if m2 == movel),
        )
        .collect();
    assert_eq!(objetos_do_movel.len(), chapas.len(), "um objeto por chapa");

    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for o in &objetos_do_movel {
        for k in 0..3 {
            min[k] = min[k].min(o.caixa.min[k]);
            max[k] = max[k].max(o.caixa.max[k]);
        }
    }
    let largura = max[0] - min[0];
    let altura = max[2] - min[2];
    assert!(
        (largura - 800.0).abs() < 0.1,
        "largura da caixa na 3D: {largura} mm, esperado 800 mm"
    );
    assert!(
        (altura - 870.0).abs() < 0.1,
        "altura da caixa na 3D: {altura} mm, esperado 870 mm"
    );
}
