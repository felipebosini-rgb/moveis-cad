//! Copiar (contrato 2D-5, parte D1): as recusas da porta, as cópias de volume, de desenho e de instância, e os tempos (em
//! release). Cada teste diz de qual prova do contrato é. Metros, tolerância de volume e área 1e-9.

use std::collections::{BTreeMap, BTreeSet};

use glam::{DMat4, DVec3};
use modelo_livre::alvos::AlvoRef;
use modelo_livre::transformar::{ErroTransformar, copiar};
use modelo_livre::{ModeloLivre, caixa_em_mm, de_geometria};
use sketchcraft::fix::FixScope;
use sketchcraft::geom;
use sketchcraft::model::{Definition, Id, Instance, Model};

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

/// Todas as arestas do modelo, como alvos.
fn todas_as_arestas(m: &ModeloLivre) -> Vec<AlvoRef> {
    m.modelo()
        .edges
        .keys()
        .map(|e| AlvoRef::Aresta(*e))
        .collect()
}

/// Vértices, arestas e faces do modelo inteiro.
fn contagem(m: &ModeloLivre) -> (usize, usize, usize) {
    let md = m.modelo();
    (md.vertices.len(), md.edges.len(), md.faces.len())
}

/// O modelo é sólido fechado.
fn solido(m: &ModeloLivre) -> bool {
    m.modelo().solid_check(&FixScope::all()).solid
}

/// Volume (m³) das faces de um grupo, pelos tetraedros das faces trianguladas.
fn volume_do_grupo(m: &ModeloLivre, g: Option<Id>) -> f64 {
    let md: &Model = m.modelo();
    let mut soma = 0.0;
    for f in md.faces.values().filter(|f| f.group == g) {
        let ext = md.pts(&f.outer);
        let furos: Vec<Vec<DVec3>> = f.holes.iter().map(|h| md.pts(h)).collect();
        for tri in geom::triangulate(&ext, &furos, geom::newell(&ext)) {
            soma += tri[0].dot(tri[1].cross(tri[2])) / 6.0;
        }
    }
    soma
}

/// Quantas arestas do grupo têm 0, 1, 2 e 3 ou mais faces usando-as.
fn usos(m: &ModeloLivre, g: Option<Id>) -> [usize; 4] {
    let md = m.modelo();
    let mut u: BTreeMap<(Id, Id), usize> = BTreeMap::new();
    for e in md.edges.values().filter(|e| e.group == g) {
        u.insert((e.a.min(e.b), e.a.max(e.b)), 0);
    }
    for f in md.faces.values().filter(|f| f.group == g) {
        for l in f.loops() {
            for i in 0..l.len() {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                *u.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
    }
    let mut r = [0; 4];
    for n in u.values() {
        r[(*n).min(3)] += 1;
    }
    r
}

/// Os grupos que existem agora e não existiam antes (a cópia).
fn grupos_novos(antes: &[Id], m: &ModeloLivre) -> Vec<Id> {
    m.modelo()
        .groups
        .keys()
        .copied()
        .filter(|g| !antes.contains(g))
        .collect()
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

// ------------------------------------------------------------------------------------------- volume (1, 1b)

/// Prova 1: a caixa do programa copiada +1 X, +0,6 X (encosta) e +0,3 X (sobrepõe). Em cada uma: 16/24/12, dois grupos,
/// cada um com volume 0,241920 m³ e usos [0,0,12,0]; sólido; os alvos são as seis faces novas.
#[test]
fn prova_1_caixa_copiada_em_tres_posicoes() {
    for dx in [1.0, 0.6, 0.3] {
        let mut m = caixa_do_programa();
        let antes: Vec<Id> = m.modelo().groups.keys().copied().collect();
        let originais: BTreeSet<Id> = m.modelo().faces.keys().copied().collect();
        let g0 = m.modelo().faces.values().next().expect("uma face").group;
        let faces = todas_as_faces(&m);
        let c = copiar(&mut m, &faces, t(dx, 0.0, 0.0), None).expect("a caixa copia");
        assert!(c.mudou, "dx {dx}");
        assert_eq!(c.alvos.len(), 6, "dx {dx}: seis faces novas");
        for alvo in &c.alvos {
            let AlvoRef::Face(f) = alvo else {
                panic!("dx {dx}: os alvos são faces");
            };
            assert!(!originais.contains(f), "dx {dx}: a face é nova");
        }
        assert_eq!(contagem(&m), (16, 24, 12), "dx {dx}");
        let novo = grupos_novos(&antes, &m);
        assert_eq!(novo.len(), 1, "dx {dx}: um grupo novo");
        for g in [g0, Some(novo[0])] {
            assert!(
                (volume_do_grupo(&m, g) - 0.241920).abs() <= 1e-9,
                "dx {dx}: volume de cada caixa"
            );
            assert_eq!(usos(&m, g), [0, 0, 12, 0], "dx {dx}");
        }
        assert_eq!(
            m.modelo().groups[&novo[0]].name,
            m.modelo().groups[&g0.expect("grupo da caixa")].name,
            "dx {dx}: a cópia leva o nome do original"
        );
        assert!(solido(&m), "dx {dx}");
    }
}

/// Prova 1b: a mesma caixa, escolhida com as seis faces e as doze arestas: igual à 1, e os alvos são só as seis faces.
#[test]
fn prova_1b_faces_e_arestas_juntas_dao_o_mesmo() {
    let mut m = caixa_do_programa();
    let antes: Vec<Id> = m.modelo().groups.keys().copied().collect();
    let mut alvos = todas_as_faces(&m);
    alvos.extend(todas_as_arestas(&m));
    let c = copiar(&mut m, &alvos, t(1.0, 0.0, 0.0), None).expect("copia");
    assert_eq!(c.alvos.len(), 6);
    assert!(c.alvos.iter().all(|a| matches!(a, AlvoRef::Face(_))));
    assert_eq!(contagem(&m), (16, 24, 12));
    let novo = grupos_novos(&antes, &m);
    assert_eq!(novo.len(), 1);
    assert!((volume_do_grupo(&m, Some(novo[0])) - 0.241920).abs() <= 1e-9);
    assert_eq!(usos(&m, Some(novo[0])), [0, 0, 12, 0]);
    assert!(solido(&m));
}
