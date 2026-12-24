//! Copiar (contrato 2D-5, parte D1): as recusas da porta, as cópias de volume, de desenho e de instância, e os tempos (em
//! release). Cada teste diz de qual prova do contrato é. Metros, tolerância de volume e área 1e-9.

use std::collections::BTreeSet;

use glam::{DMat4, DVec3};
use modelo_livre::alvos::AlvoRef;
use modelo_livre::transformar::{ErroTransformar, copiar};
use modelo_livre::{ModeloLivre, caixa_em_mm, de_geometria};
use sketchcraft::model::{Definition, Id, Instance};

fn p(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn t(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(p(x, y, z))
}

/// A caixa do programa, 600 x 560 x 720 mm, com canto na origem (`caixa_em_mm`).
fn caixa_do_programa() -> ModeloLivre {
    let geo = caixa_em_mm([600.0, 560.0, 720.0]).expect("a caixa do programa");
    de_geometria(&geo).expect("abre").0
}

/// Todas as faces do modelo, como alvos.
fn todas_as_faces(m: &ModeloLivre) -> Vec<AlvoRef> {
    m.modelo().faces.keys().map(|f| AlvoRef::Face(*f)).collect()
}

/// A instância de um componente de uma caixa do programa, no grupo de topo, com a matriz de `transform`.
fn com_instancia(transform: DMat4) -> ModeloLivre {
    let def_modelo = caixa_do_programa().modelo().clone();
    let mut m = ModeloLivre::novo();
    m.operar(None, |r| {
        let d = r.next_id + 1;
        let i = d + 1;
        r.next_id = i;
        let mut dm = def_modelo;
        dm.next_id = dm.next_id.max(1);
        r.definitions.insert(
            d,
            Definition {
                name: "c".into(),
                model: std::sync::Arc::new(dm),
                ..Default::default()
            },
        );
        r.instances.insert(
            i,
            Instance {
                def: d,
                name: "c1".into(),
                transform,
                tag: None,
                hidden: false,
                attrs: Default::default(),
                parent: None,
            },
        );
        Ok(())
    })
    .expect("a instância entra");
    m
}

// ---------------------------------------------------------------------------------------------- recusas (8a a 8f)

/// Prova 8a: só um vértice escolhido, e lista vazia: nada escolhido.
#[test]
fn prova_8a_um_ponto_e_lista_vazia_sao_nada_escolhido() {
    let mut m = caixa_do_programa();
    let v = *m.modelo().vertices.keys().next().expect("um vértice");
    let antes = serde_json::to_string(m.modelo()).unwrap();
    let r = copiar(&mut m, &[AlvoRef::Vertice(v)], t(1.0, 0.0, 0.0), None);
    assert_eq!(r, Err(ErroTransformar::NadaEscolhido));
    assert_eq!(serde_json::to_string(m.modelo()).unwrap(), antes);
    let r = copiar(&mut m, &[], t(1.0, 0.0, 0.0), None);
    assert_eq!(r, Err(ErroTransformar::NadaEscolhido));
    assert_eq!(serde_json::to_string(m.modelo()).unwrap(), antes);
}

/// Prova 8b: as seis faces com a identidade, e com um deslocamento de 5e-10 m: cairia em cima do original.
#[test]
fn prova_8b_no_mesmo_lugar_com_identidade_e_com_deslocamento_minimo() {
    let mut m = caixa_do_programa();
    let faces = todas_as_faces(&m);
    let antes = serde_json::to_string(m.modelo()).unwrap();
    let r = copiar(&mut m, &faces, DMat4::IDENTITY, None);
    assert_eq!(r, Err(ErroTransformar::NoMesmoLugar));
    assert_eq!(serde_json::to_string(m.modelo()).unwrap(), antes);
    let r = copiar(&mut m, &faces, t(5e-10, 0.0, 0.0), None);
    assert_eq!(r, Err(ErroTransformar::NoMesmoLugar));
    assert_eq!(serde_json::to_string(m.modelo()).unwrap(), antes);
    assert_eq!(
        ErroTransformar::NoMesmoLugar.to_string(),
        "A cópia ficaria em cima do original."
    );
}

/// Prova 8c: matriz com NaN, e matriz singular (escala zero em X): matriz inválida, modelo igual.
#[test]
fn prova_8c_matriz_com_nan_ou_singular_e_recusada() {
    let mut m = caixa_do_programa();
    let faces = todas_as_faces(&m);
    let antes = serde_json::to_string(m.modelo()).unwrap();
    let nan = t(f64::NAN, 0.0, 0.0);
    assert_eq!(
        copiar(&mut m, &faces, nan, None),
        Err(ErroTransformar::MatrizInvalida)
    );
    let singular = DMat4::from_scale(p(0.0, 1.0, 1.0));
    assert_eq!(
        copiar(&mut m, &faces, singular, None),
        Err(ErroTransformar::MatrizInvalida)
    );
    assert_eq!(serde_json::to_string(m.modelo()).unwrap(), antes);
}

/// Prova 8f: grupo da caixa bloqueado: recusa com a frase do grupo, modelo igual.
#[test]
fn prova_8f_grupo_bloqueado_e_recusado_com_a_frase() {
    let mut m = caixa_do_programa();
    let faces = todas_as_faces(&m);
    let grupo = m.modelo().faces[&match faces[0] {
        AlvoRef::Face(f) => f,
        _ => unreachable!(),
    }]
        .group
        .expect("a caixa tem grupo");
    m.operar(None, |r| {
        r.groups.get_mut(&grupo).expect("o grupo").locked = true;
        Ok(())
    })
    .expect("bloqueia");
    let antes = serde_json::to_string(m.modelo()).unwrap();
    let r = copiar(&mut m, &faces, t(1.0, 0.0, 0.0), None);
    let Err(erro) = r else {
        panic!("o grupo bloqueado tinha de recusar");
    };
    assert_eq!(
        erro.to_string(),
        "o grupo está bloqueado; o modelo continua como estava"
    );
    assert_eq!(serde_json::to_string(m.modelo()).unwrap(), antes);
}

// ---------------------------------------------------------------------------------------------- instância (18)

/// Prova 18: uma instância copiada +1 X vira duas do mesmo componente; a nova em x = 1. Depois, a identidade: no mesmo
/// lugar, recusa.
#[test]
fn prova_18_instancia_copiada_e_recusada_no_mesmo_lugar() {
    let mut m = com_instancia(DMat4::IDENTITY);
    let i = *m.modelo().instances.keys().next().expect("a instância");
    let novos = copiar(&mut m, &[AlvoRef::Instancia(i)], t(1.0, 0.0, 0.0), None)
        .expect("a instância copia")
        .alvos;
    assert_eq!(novos.len(), 1, "nasce uma instância");
    let md = m.modelo();
    assert_eq!(md.instances.len(), 2);
    let defs: BTreeSet<Id> = md.instances.values().map(|x| x.def).collect();
    assert_eq!(defs.len(), 1, "as duas são do mesmo componente");
    let nova = match novos[0] {
        AlvoRef::Instancia(n) => n,
        _ => panic!("tem de ser instância"),
    };
    assert!((md.instances[&nova].transform.w_axis.x - 1.0).abs() < 1e-9);
    assert!(
        (md.instances[&i].transform.w_axis.x).abs() < 1e-9,
        "o original fica onde estava"
    );
    let antes = serde_json::to_string(m.modelo()).unwrap();
    assert_eq!(
        copiar(&mut m, &[AlvoRef::Instancia(nova)], DMat4::IDENTITY, None),
        Err(ErroTransformar::NoMesmoLugar)
    );
    assert_eq!(serde_json::to_string(m.modelo()).unwrap(), antes);
}
