//! Copiar (contrato 2D-5, parte D1): as recusas da porta, as cópias de volume, de desenho e de instância, e os tempos (em
//! release). Cada teste diz de qual prova do contrato é. Metros, tolerância de volume e área 1e-9.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use glam::{DMat4, DVec3};
use modelo_livre::alvos::AlvoRef;
use modelo_livre::desenho;
use modelo_livre::puxar::{limite_do_puxar, puxar};
use modelo_livre::transformar::{ErroTransformar, copiar};
use modelo_livre::{ErroLivre, ModeloLivre, caixa_em_mm, de_geometria};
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

/// Retângulo (metros) no plano z = `z`, anti-horário visto de cima.
fn rect(x: f64, y: f64, w: f64, d: f64, z: f64) -> [DVec3; 4] {
    [
        p(x, y, z),
        p(x + w, y, z),
        p(x + w, y + d, z),
        p(x, y + d, z),
    ]
}

/// A face cujo centro está mais perto de `c`.
fn face_em(m: &ModeloLivre, c: DVec3) -> Id {
    let md = m.modelo();
    md.faces
        .keys()
        .copied()
        .min_by(|a, b| {
            md.center(*a)
                .distance(c)
                .total_cmp(&md.center(*b).distance(c))
        })
        .expect("uma face")
}

/// A face do grupo `g` cujo centro está mais perto de `c`.
fn face_em_do_grupo(m: &ModeloLivre, g: Option<Id>, c: DVec3) -> Id {
    let md = m.modelo();
    md.faces
        .iter()
        .filter(|(_, f)| f.group == g)
        .map(|(id, _)| *id)
        .min_by(|a, b| {
            md.center(*a)
                .distance(c)
                .total_cmp(&md.center(*b).distance(c))
        })
        .expect("uma face do grupo")
}

/// Caixa solta (grupo `None`) de `w` x `d` x `h` metros a partir de `o`: o piso desenhado e puxado para cima.
fn caixa_solta(m: &mut ModeloLivre, o: DVec3, w: f64, d: f64, h: f64) {
    let piso = desenho::desenhar_retangulo(m, None, rect(o.x, o.y, w, d, o.z), None)
        .expect("o piso da caixa")
        .faces[0];
    let s = m.modelo().normal(piso).z.signum();
    puxar(m, piso, h * s, None).expect("a caixa sobe");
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

/// Prova 1c: caixa solta de 600 x 560 x 720 mm, copiada +1 X: a cópia nasce no grupo "Peça" e as faces do original
/// continuam sem grupo.
#[test]
fn prova_1c_caixa_solta_copia_vai_para_peca() {
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, p(0.0, 0.0, 0.0), 0.6, 0.56, 0.72);
    let originais = todas_as_faces(&m);
    let antes: Vec<Id> = m.modelo().groups.keys().copied().collect();
    let c = copiar(&mut m, &originais, t(1.0, 0.0, 0.0), None).expect("a caixa solta copia");
    assert_eq!(c.alvos.len(), 6);
    let novo = grupos_novos(&antes, &m);
    assert_eq!(novo.len(), 1);
    assert_eq!(m.modelo().groups[&novo[0]].name, "Peça");
    for alvo in &originais {
        let AlvoRef::Face(f) = alvo else {
            panic!("as originais são faces");
        };
        assert_eq!(m.modelo().faces[f].group, None, "o original fica solto");
    }
    assert!((volume_do_grupo(&m, Some(novo[0])) - 0.241920).abs() <= 1e-9);
    assert!((volume_do_grupo(&m, None) - 0.241920).abs() <= 1e-9);
}

// ------------------------------------------------------------------------------- volume encostado e puxado (2, 2b)

/// Prova 2: a caixa copiada +0,6 X (prova 1). A face direita do original não enxerga a cópia (`limite_do_puxar` dá
/// `None`); puxada +0,1, o original fica com 0,282240 m³ e a cópia com 0,241920 m³.
#[test]
fn prova_2_face_do_original_nao_enxerga_a_copia_encostada() {
    let mut m = caixa_do_programa();
    let g0 = m.modelo().faces.values().next().expect("uma face").group;
    let antes: Vec<Id> = m.modelo().groups.keys().copied().collect();
    let faces = todas_as_faces(&m);
    copiar(&mut m, &faces, t(0.6, 0.0, 0.0), None).expect("a caixa copia");
    let g2 = Some(grupos_novos(&antes, &m)[0]);
    let direita = face_em_do_grupo(&m, g0, p(0.6, 0.28, 0.36));
    assert!(matches!(limite_do_puxar(&m, direita, true), Ok(None)));
    puxar(&mut m, direita, 0.1, None).expect("a face do original puxa");
    assert!((volume_do_grupo(&m, g0) - 0.282240).abs() <= 1e-9);
    assert!((volume_do_grupo(&m, g2) - 0.241920).abs() <= 1e-9);
}

/// Prova 2b: depois da 2, um retângulo (0,8; 0,1) 0,1 x 0,1 m em z 0,72 no grupo da cópia, puxado −0,05: a cópia perde
/// 0,0005 m³ (0,241420) e o original fica com 0,282240. Sólido.
#[test]
fn prova_2b_retangulo_no_topo_da_copia_puxado_para_dentro() {
    let mut m = caixa_do_programa();
    let g0 = m.modelo().faces.values().next().expect("uma face").group;
    let antes: Vec<Id> = m.modelo().groups.keys().copied().collect();
    let faces = todas_as_faces(&m);
    copiar(&mut m, &faces, t(0.6, 0.0, 0.0), None).expect("a caixa copia");
    let g2 = Some(grupos_novos(&antes, &m)[0]);
    let direita = face_em_do_grupo(&m, g0, p(0.6, 0.28, 0.36));
    puxar(&mut m, direita, 0.1, None).expect("puxa o original");
    desenho::desenhar_retangulo(&mut m, g2, rect(0.8, 0.1, 0.1, 0.1, 0.72), None)
        .expect("o retângulo no topo da cópia");
    let retangulo = face_em_do_grupo(&m, g2, p(0.85, 0.15, 0.72));
    puxar(&mut m, retangulo, -0.05, None).expect("puxa para dentro");
    assert!((volume_do_grupo(&m, g0) - 0.282240).abs() <= 1e-9);
    assert!((volume_do_grupo(&m, g2) - 0.241420).abs() <= 1e-9);
    assert!(solido(&m));
}

// ---------------------------------------------------------------------------------- caixa sem tampa, linha, espelho

/// Prova 7: caixa solta de 300 mm sem o topo (5 faces), copiada +1 X: 16/24/10, o grupo novo "Peça" com usos [0,4,8,0];
/// a boca da cópia fechada por um retângulo no grupo dela: 6 faces, 0,027 m³, usos [0,0,12,0].
#[test]
fn prova_7_caixa_sem_tampa_copiada_e_fechada_pela_boca() {
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    let topo = face_em(&m, p(0.15, 0.15, 0.3));
    desenho::apagar(&mut m, &[AlvoRef::Face(topo)], None).expect("apaga o topo");
    assert_eq!(m.modelo().faces.len(), 5);
    let antes: Vec<Id> = m.modelo().groups.keys().copied().collect();
    let faces = todas_as_faces(&m);
    copiar(&mut m, &faces, t(1.0, 0.0, 0.0), None).expect("a caixa sem tampa copia");
    assert_eq!(contagem(&m), (16, 24, 10));
    let novo = Some(grupos_novos(&antes, &m)[0]);
    assert_eq!(usos(&m, novo), [0, 4, 8, 0]);
    desenho::desenhar_retangulo(&mut m, novo, rect(1.0, 0.0, 0.3, 0.3, 0.3), None)
        .expect("a boca fecha");
    assert_eq!(
        m.modelo()
            .faces
            .values()
            .filter(|f| f.group == novo)
            .count(),
        6
    );
    assert!((volume_do_grupo(&m, novo) - 0.027).abs() <= 1e-9);
    assert_eq!(usos(&m, novo), [0, 0, 12, 0]);
}

/// Prova 13: caixa solta de 300 mm com uma linha apoiada no topo, de (0,15; 0; 0,3) a (0,15; 0,15; 0,3). Só as faces
/// escolhidas, copiadas +0,5 X: a linha vai junto, nos dois lados (usos [1,0,13,0]).
#[test]
fn prova_13_linha_apoiada_vai_junto_com_as_faces() {
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    desenho::desenhar_linha(&mut m, None, p(0.15, 0.0, 0.3), p(0.15, 0.15, 0.3), None)
        .expect("a linha no topo");
    let antes: Vec<Id> = m.modelo().groups.keys().copied().collect();
    let faces = todas_as_faces(&m);
    copiar(&mut m, &faces, t(0.5, 0.0, 0.0), None).expect("copia");
    assert_eq!(contagem(&m), (20, 28, 12));
    let novo = Some(grupos_novos(&antes, &m)[0]);
    assert_eq!(usos(&m, None), [1, 0, 13, 0]);
    assert_eq!(usos(&m, novo), [1, 0, 13, 0]);
}

/// Prova 15: a caixa do programa espelhada (translação 1,6 m em X, depois escala −1 em X). O volume sai positivo nas duas.
#[test]
fn prova_15_espelho_da_caixa_tem_volume_positivo() {
    let mut m = caixa_do_programa();
    let g0 = m.modelo().faces.values().next().expect("uma face").group;
    let antes: Vec<Id> = m.modelo().groups.keys().copied().collect();
    let faces = todas_as_faces(&m);
    let espelho = DMat4::from_translation(p(1.6, 0.0, 0.0)) * DMat4::from_scale(p(-1.0, 1.0, 1.0));
    copiar(&mut m, &faces, espelho, None).expect("espelha");
    let novo = Some(grupos_novos(&antes, &m)[0]);
    assert!((volume_do_grupo(&m, g0) - 0.241920).abs() <= 1e-9);
    assert!((volume_do_grupo(&m, novo) - 0.241920).abs() <= 1e-9);
    assert!(solido(&m));
}

/// Prova 16: a face da frente e a do topo da caixa do programa, copiadas +1 X: 14/19/8, um grupo novo com duas faces e
/// usos [0,6,1,0] (a aresta que as duas dividem tem dois usos, as outras seis têm um).
#[test]
fn prova_16_duas_faces_viram_um_grupo_com_a_borda_solta() {
    let mut m = caixa_do_programa();
    let antes: Vec<Id> = m.modelo().groups.keys().copied().collect();
    let frente = face_em(&m, p(0.3, 0.0, 0.36));
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    copiar(
        &mut m,
        &[AlvoRef::Face(frente), AlvoRef::Face(topo)],
        t(1.0, 0.0, 0.0),
        None,
    )
    .expect("as duas faces copiam");
    assert_eq!(contagem(&m), (14, 19, 8));
    let novo = Some(grupos_novos(&antes, &m)[0]);
    assert_eq!(
        m.modelo()
            .faces
            .values()
            .filter(|f| f.group == novo)
            .count(),
        2
    );
    assert_eq!(usos(&m, novo), [0, 6, 1, 0]);
}

/// Prova 17: a caixa copiada +0,7 X, e os alvos dessa cópia copiados mais +0,7 X: 24/36/18, três grupos, sólido.
#[test]
fn prova_17_copia_da_copia_da_tres_grupos() {
    let mut m = caixa_do_programa();
    let antes: Vec<Id> = m.modelo().groups.keys().copied().collect();
    let faces = todas_as_faces(&m);
    let primeira = copiar(&mut m, &faces, t(0.7, 0.0, 0.0), None).expect("a primeira");
    copiar(&mut m, &primeira.alvos, t(0.7, 0.0, 0.0), None).expect("a segunda");
    assert_eq!(contagem(&m), (24, 36, 18));
    assert_eq!(m.modelo().groups.len(), antes.len() + 2);
    assert!(solido(&m));
}

/// Prova 11: puxador (retângulo 0,1 x 0,1 m no topo da caixa, puxado +0,03 m), copiado +0,3 X: 24/36/16, um grupo novo com
/// as cinco faces do puxador e usos [0,4,8,0]; a caixa segue com 0,242220 m³ e usos [0,0,24,0]. Depois, `puxar` +0,01 no
/// topo da caixa e no topo da cópia: `Ok`, e a caixa passa a 0,245480 m³.
#[test]
fn prova_11_puxador_copiado_com_volume() {
    let mut m = caixa_do_programa();
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let g0 = m.modelo().faces[&topo].group;
    desenho::desenhar_retangulo(&mut m, g0, rect(0.05, 0.05, 0.1, 0.1, 0.72), None)
        .expect("o retângulo no topo");
    let retangulo = face_em(&m, p(0.1, 0.1, 0.72));
    puxar(&mut m, retangulo, 0.03, None).expect("o puxador sobe");
    assert_eq!(contagem(&m), (16, 24, 11));
    let puxador: Vec<AlvoRef> = m
        .modelo()
        .faces
        .keys()
        .copied()
        .filter(|f| {
            let c = m.modelo().center(*f);
            c.x < 0.151 && c.x > 0.049 && c.y > 0.049 && c.y < 0.151 && c.z > 0.7201
        })
        .map(AlvoRef::Face)
        .collect();
    assert_eq!(puxador.len(), 5, "as cinco faces do puxador");
    let antes: Vec<Id> = m.modelo().groups.keys().copied().collect();
    copiar(&mut m, &puxador, t(0.3, 0.0, 0.0), None).expect("o puxador copia");
    assert_eq!(contagem(&m), (24, 36, 16));
    let novo = Some(grupos_novos(&antes, &m)[0]);
    assert_eq!(
        m.modelo()
            .faces
            .values()
            .filter(|f| f.group == novo)
            .count(),
        5
    );
    assert_eq!(usos(&m, novo), [0, 4, 8, 0]);
    assert!((volume_do_grupo(&m, g0) - 0.242220).abs() <= 1e-9);
    assert_eq!(usos(&m, g0), [0, 0, 24, 0]);
    let topo_da_caixa = face_em_do_grupo(&m, g0, p(0.3, 0.28, 0.72));
    assert!(puxar(&mut m, topo_da_caixa, 0.01, None).is_ok());
    assert!((volume_do_grupo(&m, g0) - 0.245480).abs() <= 1e-9);
    assert_eq!(usos(&m, g0), [0, 0, 24, 0]);
    let topo_da_copia = face_em_do_grupo(&m, novo, p(0.4, 0.1, 0.75));
    assert!(puxar(&mut m, topo_da_copia, 0.01, None).is_ok());
}

// ------------------------------------------------------------------------------------- recusas do Livre (8d, 8e)

/// Prova 8d: a cópia +1000 m em X sai do limite de coordenada: recusa do núcleo, modelo igual.
#[test]
fn prova_8d_fora_do_limite_e_recusada() {
    let mut m = caixa_do_programa();
    let faces = todas_as_faces(&m);
    let antes = serde_json::to_string(m.modelo()).unwrap();
    let r = copiar(&mut m, &faces, t(1000.0, 0.0, 0.0), None);
    assert!(matches!(
        r,
        Err(ErroTransformar::Livre(ErroLivre::ForaDoLimite { .. }))
    ));
    assert_eq!(serde_json::to_string(m.modelo()).unwrap(), antes);
}

/// Prova 8e: prazo zero: `PrazoEstourado`, modelo igual.
#[test]
fn prova_8e_prazo_zero_e_recusado() {
    let mut m = caixa_do_programa();
    let faces = todas_as_faces(&m);
    let antes = serde_json::to_string(m.modelo()).unwrap();
    let r = copiar(&mut m, &faces, t(1.0, 0.0, 0.0), Some(Duration::ZERO));
    assert_eq!(r, Err(ErroTransformar::Livre(ErroLivre::PrazoEstourado)));
    assert_eq!(serde_json::to_string(m.modelo()).unwrap(), antes);
}

// ---------------------------------------------------------------------------------------- desenhos (5, 8g)

/// Prova 5: o topo da caixa copiado +0,5 Z vira uma face solta (usos [0,4,0,0]); a caixa segue com 0,241920 m³ e
/// [0,0,12,0]. De novo, `mudou` é falso e o modelo fica igual.
#[test]
fn prova_5_topo_copiado_para_cima_vira_face_solta() {
    let mut m = caixa_do_programa();
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let g = m.modelo().faces[&topo].group;
    let c = copiar(&mut m, &[AlvoRef::Face(topo)], t(0.0, 0.0, 0.5), None).expect("o topo copia");
    assert_eq!(contagem(&m), (12, 16, 7));
    assert_eq!(c.alvos.len(), 1);
    assert_eq!(usos(&m, None), [0, 4, 0, 0]);
    assert!((volume_do_grupo(&m, g) - 0.241920).abs() <= 1e-9);
    assert_eq!(usos(&m, g), [0, 0, 12, 0]);
    let antes = serde_json::to_string(m.modelo()).unwrap();
    let de_novo = copiar(&mut m, &[AlvoRef::Face(topo)], t(0.0, 0.0, 0.5), None).expect("de novo");
    assert!(!de_novo.mudou);
    assert!(de_novo.alvos.is_empty());
    assert_eq!(serde_json::to_string(m.modelo()).unwrap(), antes);
}

/// Prova 8g: a caixa do programa e uma linha solta de (0,9; 0; 0) a (1,3; 0; 0). A linha copiada +0,2 Y: 12/14/6, e o
/// alvo é uma aresta.
#[test]
fn prova_8g_linha_solta_copiada_para_o_lado() {
    let mut m = caixa_do_programa();
    desenho::desenhar_linha(&mut m, None, p(0.9, 0.0, 0.0), p(1.3, 0.0, 0.0), None)
        .expect("a linha");
    let linha = m
        .modelo()
        .edges
        .iter()
        .find(|(_, e)| e.group.is_none())
        .map(|(id, _)| *id)
        .expect("a linha solta");
    let c =
        copiar(&mut m, &[AlvoRef::Aresta(linha)], t(0.0, 0.2, 0.0), None).expect("a linha copia");
    assert_eq!(contagem(&m), (12, 14, 6));
    assert_eq!(c.alvos.len(), 1);
    assert!(matches!(c.alvos[0], AlvoRef::Aresta(_)));
}

// ---------------------------------------------------------------------------------------------- provas de desenho

/// Área total (m²) das faces, com os furos descontados.
fn area_total(m: &ModeloLivre) -> f64 {
    let md = m.modelo();
    md.faces
        .values()
        .map(|f| {
            geom::area(&md.pts(&f.outer))
                - f.holes.iter().map(|h| geom::area(&md.pts(h))).sum::<f64>()
        })
        .sum()
}

/// Quantas arestas tem cada curva (só as que têm curva).
fn curvas_contadas(m: &ModeloLivre) -> BTreeMap<Id, usize> {
    let mut n = BTreeMap::new();
    for e in m.modelo().edges.values() {
        if let Some(c) = e.curve {
            *n.entry(c).or_insert(0) += 1;
        }
    }
    n
}

/// As posições, as arestas e as faces do modelo por posição (micrômetros), sem ids: para comparar duas geometrias.
type Assinatura = (Vec<[i64; 3]>, Vec<([i64; 3], [i64; 3])>, Vec<Vec<[i64; 3]>>);

fn assinatura(m: &ModeloLivre) -> Assinatura {
    let md = m.modelo();
    let q = |v: DVec3| {
        [
            (v.x * 1e6).round() as i64,
            (v.y * 1e6).round() as i64,
            (v.z * 1e6).round() as i64,
        ]
    };
    let mut vertices: Vec<[i64; 3]> = md.vertices.values().map(|v| q(v.p)).collect();
    vertices.sort();
    let mut arestas: Vec<([i64; 3], [i64; 3])> = md
        .edges
        .values()
        .map(|e| {
            let (a, b) = (q(md.vertices[&e.a].p), q(md.vertices[&e.b].p));
            (a.min(b), a.max(b))
        })
        .collect();
    arestas.sort();
    let mut faces: Vec<Vec<[i64; 3]>> = md
        .faces
        .values()
        .map(|f| {
            let mut v: Vec<[i64; 3]> = f.loops().flatten().map(|id| q(md.vertices[id].p)).collect();
            v.sort();
            v
        })
        .collect();
    faces.sort();
    (vertices, arestas, faces)
}

/// A caixa do programa com o retângulo (0,05; 0,05) 0,1 x 0,1 m em z 0,72, no grupo da caixa (cena R).
fn cena_r() -> ModeloLivre {
    let mut m = caixa_do_programa();
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let g = m.modelo().faces[&topo].group;
    desenho::desenhar_retangulo(&mut m, g, rect(0.05, 0.05, 0.1, 0.1, 0.72), None)
        .expect("o retângulo da cena R");
    m
}

/// A caixa do programa com um círculo de 24 lados, raio 0,05 m, em (0,15; 0,15; 0,72), no grupo da caixa (cena C).
fn cena_c() -> ModeloLivre {
    let mut m = caixa_do_programa();
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let g = m.modelo().faces[&topo].group;
    desenho::desenhar_circulo(
        &mut m,
        g,
        p(0.15, 0.15, 0.72),
        DVec3::Z,
        DVec3::X,
        0.05,
        24,
        None,
    )
    .expect("o círculo da cena C");
    m
}

/// A caixa do programa com uma linha solta de (0,9; 0; 0) a (1,3; 0; 0), e o id dela.
fn caixa_com_linha() -> (ModeloLivre, u32) {
    let mut m = caixa_do_programa();
    desenho::desenhar_linha(&mut m, None, p(0.9, 0.0, 0.0), p(1.3, 0.0, 0.0), None)
        .expect("a linha");
    let linha = m
        .modelo()
        .edges
        .iter()
        .find(|(_, e)| e.group.is_none())
        .map(|(id, _)| *id)
        .expect("a linha solta");
    (m, linha)
}

/// Prova 3: cena R, a face de dentro copiada três vezes, sempre a original: +0,15; +0,30; +0,45 X. Depois de cada uma:
/// 16/20/8, 20/24/9, 24/29/10; sólido, área 2,342400, toda aresta com dois usos, tudo no grupo da caixa, a original viva,
/// e um alvo. A de +0,15 de novo: `mudou` falso e modelo igual.
#[test]
fn prova_3_face_de_dentro_copiada_tres_vezes() {
    let mut m = cena_r();
    let original = face_em(&m, p(0.1, 0.1, 0.72));
    let g = m.modelo().faces[&original].group;
    for (dx, esperado) in [
        (0.15, (16, 20, 8)),
        (0.30, (20, 24, 9)),
        (0.45, (24, 29, 10)),
    ] {
        let c = copiar(&mut m, &[AlvoRef::Face(original)], t(dx, 0.0, 0.0), None)
            .expect("a face copia");
        assert_eq!(c.alvos.len(), 1, "dx {dx}");
        assert_eq!(contagem(&m), esperado, "dx {dx}");
        assert!(solido(&m), "dx {dx}");
        assert!((area_total(&m) - 2.342400).abs() <= 1e-9, "dx {dx}");
        let u = usos(&m, g);
        assert_eq!(u[0] + u[1] + u[3], 0, "dx {dx}: toda aresta com dois usos");
        assert!(m.modelo().faces.values().all(|f| f.group == g), "dx {dx}");
        assert!(m.modelo().faces.contains_key(&original), "dx {dx}");
    }
    let antes = serde_json::to_string(m.modelo()).unwrap();
    let de_novo =
        copiar(&mut m, &[AlvoRef::Face(original)], t(0.15, 0.0, 0.0), None).expect("de novo");
    assert!(!de_novo.mudou);
    assert!(de_novo.alvos.is_empty());
    assert_eq!(serde_json::to_string(m.modelo()).unwrap(), antes);
}

/// Prova 3c: depois da prova 3, `puxar` −0,03 na cópia de centro (0,25; 0,1): 28/37/14, sólido, 0,241620 m³.
#[test]
fn prova_3c_puxar_uma_copia_de_dentro_do_topo() {
    let mut m = cena_r();
    let original = face_em(&m, p(0.1, 0.1, 0.72));
    let g = m.modelo().faces[&original].group;
    for dx in [0.15, 0.30, 0.45] {
        copiar(&mut m, &[AlvoRef::Face(original)], t(dx, 0.0, 0.0), None).expect("copia");
    }
    let copia = face_em(&m, p(0.25, 0.1, 0.72));
    puxar(&mut m, copia, -0.03, None).expect("puxa a cópia para dentro");
    assert_eq!(contagem(&m), (28, 37, 14));
    assert!(solido(&m));
    assert!((volume_do_grupo(&m, g) - 0.241620).abs() <= 1e-9);
}

/// Prova 4: cena R, a face copiada +0,5 X (passa 50 mm da borda): 18/24/9, usos [0,3,20,1], dois alvos. O resultado é igual
/// ao do retângulo desenhado no mesmo lugar: mesmas posições, arestas e faces, e o mesmo sólido.
#[test]
fn prova_4_copia_que_passa_da_borda_e_igual_ao_retangulo_desenhado() {
    let mut m = cena_r();
    let original = face_em(&m, p(0.1, 0.1, 0.72));
    let g = m.modelo().faces[&original].group;
    let c = copiar(&mut m, &[AlvoRef::Face(original)], t(0.5, 0.0, 0.0), None).expect("copia");
    assert_eq!(contagem(&m), (18, 24, 9));
    assert_eq!(usos(&m, g), [0, 3, 20, 1]);
    assert_eq!(c.alvos.len(), 2);
    let mut desenhada = cena_r();
    let g2 = desenhada.modelo().faces[&face_em(&desenhada, p(0.1, 0.1, 0.72))].group;
    desenho::desenhar_retangulo(&mut desenhada, g2, rect(0.55, 0.05, 0.1, 0.1, 0.72), None)
        .expect("o retângulo desenhado no mesmo lugar");
    assert_eq!(assinatura(&m), assinatura(&desenhada));
    assert_eq!(solido(&m), solido(&desenhada));
}

/// Prova 6: cena C, a face do círculo copiada +0,15 X: 56/60/8, sólido, área 2,342400, um alvo; 24 arestas com uma curva
/// nova e 24 com a antiga.
#[test]
fn prova_6_circulo_copiado_leva_a_curva_nova() {
    let mut m = cena_c();
    let circulo = face_em(&m, p(0.15, 0.15, 0.72));
    let c = copiar(&mut m, &[AlvoRef::Face(circulo)], t(0.15, 0.0, 0.0), None).expect("copia");
    assert_eq!(contagem(&m), (56, 60, 8));
    assert!(solido(&m));
    assert!((area_total(&m) - 2.342400).abs() <= 1e-9);
    assert_eq!(c.alvos.len(), 1);
    let curvas = curvas_contadas(&m);
    assert_eq!(curvas.len(), 2);
    assert!(curvas.values().all(|n| *n == 24));
}

/// Prova 6b: cena C, as 24 arestas do círculo copiadas +0,15 X [P1]: o mesmo da prova 6 (um alvo, a face).
#[test]
fn prova_6b_arestas_do_circulo_copiadas_viram_um_contorno() {
    let mut m = cena_c();
    let arestas: Vec<AlvoRef> = m
        .modelo()
        .edges
        .iter()
        .filter(|(_, e)| e.curve.is_some())
        .map(|(id, _)| AlvoRef::Aresta(*id))
        .collect();
    assert_eq!(arestas.len(), 24);
    let c = copiar(&mut m, &arestas, t(0.15, 0.0, 0.0), None).expect("copia");
    assert_eq!(contagem(&m), (56, 60, 8));
    assert!(solido(&m));
    assert!((area_total(&m) - 2.342400).abs() <= 1e-9);
    assert_eq!(c.alvos.len(), 1);
    assert!(matches!(c.alvos[0], AlvoRef::Face(_)));
    let curvas = curvas_contadas(&m);
    assert_eq!(curvas.len(), 2);
    assert!(curvas.values().all(|n| *n == 24));
}

/// Prova 6c: cena C, a face do círculo com translação +0,3 X e escala (1,2; 1; 1): 56/60/8, e nenhuma aresta nova com curva.
#[test]
fn prova_6c_circulo_esticado_nao_ganha_curva() {
    let mut m = cena_c();
    let circulo = face_em(&m, p(0.15, 0.15, 0.72));
    let mat = DMat4::from_translation(p(0.3, 0.0, 0.0)) * DMat4::from_scale(p(1.2, 1.0, 1.0));
    copiar(&mut m, &[AlvoRef::Face(circulo)], mat, None).expect("copia");
    assert_eq!(contagem(&m), (56, 60, 8));
    let curvas = curvas_contadas(&m);
    assert_eq!(curvas.len(), 1, "só a curva do original");
    assert_eq!(curvas.values().sum::<usize>(), 24);
}

/// Prova 6d: cena C, o anel (topo com furo) copiado +0,5 Z: 60/64/9, nascem as duas faces, o anel e a de dentro, e
/// ambas são alvos.
#[test]
fn prova_6d_anel_copiado_nasce_com_as_duas_faces() {
    let mut m = cena_c();
    let anel = m
        .modelo()
        .faces
        .iter()
        .find(|(_, f)| !f.holes.is_empty())
        .map(|(id, _)| *id)
        .expect("o anel");
    let c = copiar(&mut m, &[AlvoRef::Face(anel)], t(0.0, 0.0, 0.5), None).expect("copia");
    assert_eq!(contagem(&m), (60, 64, 9));
    assert_eq!(c.alvos.len(), 2);
    assert!(c.alvos.iter().all(|a| matches!(a, AlvoRef::Face(_))));
}

/// Prova 8h: a linha de (0,9; 0; 0) a (1,3; 0; 0) copiada sobre ela mesma +0,2 X: dá certo e os alvos são duas arestas.
#[test]
fn prova_8h_linha_copiada_sobre_ela_mesma() {
    let (mut m, linha) = caixa_com_linha();
    let c = copiar(&mut m, &[AlvoRef::Aresta(linha)], t(0.2, 0.0, 0.0), None)
        .expect("a linha sobre ela mesma copia");
    assert_eq!(c.alvos.len(), 2);
    assert!(c.alvos.iter().all(|a| matches!(a, AlvoRef::Aresta(_))));
}

/// Prova 8i: com prazo zero, a linha (+0,2 Y) e o topo (+1 Z) dão `PrazoEstourado`, e o modelo fica igual.
#[test]
fn prova_8i_prazo_zero_na_linha_e_no_topo() {
    let (mut m, linha) = caixa_com_linha();
    let antes = serde_json::to_string(m.modelo()).unwrap();
    assert_eq!(
        copiar(
            &mut m,
            &[AlvoRef::Aresta(linha)],
            t(0.0, 0.2, 0.0),
            Some(Duration::ZERO)
        ),
        Err(ErroTransformar::Livre(ErroLivre::PrazoEstourado))
    );
    assert_eq!(serde_json::to_string(m.modelo()).unwrap(), antes);
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    assert_eq!(
        copiar(
            &mut m,
            &[AlvoRef::Face(topo)],
            t(0.0, 0.0, 1.0),
            Some(Duration::ZERO)
        ),
        Err(ErroTransformar::Livre(ErroLivre::PrazoEstourado))
    );
    assert_eq!(serde_json::to_string(m.modelo()).unwrap(), antes);
}

/// Prova 8j: a linha movida (−0,8; 0,1; 0,72) cai no topo da caixa; com o grupo da caixa bloqueado, a recusa é a frase do
/// grupo, e o modelo fica igual.
#[test]
fn prova_8j_linha_que_cai_no_grupo_bloqueado() {
    let (mut m, linha) = caixa_com_linha();
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let g = m.modelo().faces[&topo].group.expect("a caixa tem grupo");
    m.operar(None, |r| {
        r.groups.get_mut(&g).expect("o grupo").locked = true;
        Ok(())
    })
    .expect("bloqueia");
    let antes = serde_json::to_string(m.modelo()).unwrap();
    let r = copiar(&mut m, &[AlvoRef::Aresta(linha)], t(-0.8, 0.1, 0.72), None);
    let Err(erro) = r else {
        panic!("o grupo bloqueado tinha de recusar");
    };
    assert_eq!(
        erro.to_string(),
        "o grupo está bloqueado; o modelo continua como estava"
    );
    assert_eq!(serde_json::to_string(m.modelo()).unwrap(), antes);
}

/// Prova 12: A é a caixa; B é a cópia +0,6 X. Um retângulo no topo de B, copiado −0,2 X até a borda de A: 24/33/14, B com
/// 8 faces e [0,0,21,0], A com 6 e [0,0,12,0], sólido.
#[test]
fn prova_12_retangulo_no_topo_de_b_copiado_ate_a_borda_de_a() {
    let mut m = caixa_do_programa();
    let a = m.modelo().faces[&face_em(&m, p(0.3, 0.28, 0.72))].group;
    let antes: Vec<Id> = m.modelo().groups.keys().copied().collect();
    let faces = todas_as_faces(&m);
    copiar(&mut m, &faces, t(0.6, 0.0, 0.0), None).expect("B");
    let b = Some(grupos_novos(&antes, &m)[0]);
    desenho::desenhar_retangulo(&mut m, b, rect(0.8, 0.1, 0.1, 0.1, 0.72), None)
        .expect("o retângulo no topo de B");
    let retangulo = face_em_do_grupo(&m, b, p(0.85, 0.15, 0.72));
    copiar(&mut m, &[AlvoRef::Face(retangulo)], t(-0.2, 0.0, 0.0), None)
        .expect("copia até a borda");
    assert_eq!(contagem(&m), (24, 33, 14));
    assert_eq!(
        m.modelo().faces.values().filter(|f| f.group == b).count(),
        8
    );
    assert_eq!(usos(&m, b), [0, 0, 21, 0]);
    assert_eq!(
        m.modelo().faces.values().filter(|f| f.group == a).count(),
        6
    );
    assert_eq!(usos(&m, a), [0, 0, 12, 0]);
    assert!(solido(&m));
}

/// Prova 12b: o mesmo, com o retângulo no topo de A (0,3; 0,1) copiado +0,2 X: o espelhado, A com 8 faces e B com 6.
#[test]
fn prova_12b_o_espelhado_retangulo_no_topo_de_a() {
    let mut m = caixa_do_programa();
    let a = m.modelo().faces[&face_em(&m, p(0.3, 0.28, 0.72))].group;
    let antes: Vec<Id> = m.modelo().groups.keys().copied().collect();
    let faces = todas_as_faces(&m);
    copiar(&mut m, &faces, t(0.6, 0.0, 0.0), None).expect("B");
    let b = Some(grupos_novos(&antes, &m)[0]);
    desenho::desenhar_retangulo(&mut m, a, rect(0.3, 0.1, 0.1, 0.1, 0.72), None)
        .expect("o retângulo no topo de A");
    let retangulo = face_em_do_grupo(&m, a, p(0.35, 0.15, 0.72));
    copiar(&mut m, &[AlvoRef::Face(retangulo)], t(0.2, 0.0, 0.0), None).expect("copia");
    assert_eq!(
        m.modelo().faces.values().filter(|f| f.group == a).count(),
        8
    );
    assert_eq!(
        m.modelo().faces.values().filter(|f| f.group == b).count(),
        6
    );
    assert!(solido(&m));
}

/// Prova 14: caixa solta de 300 mm com uma haste de (0,3; 0,3; 0,3) a (0,3; 0,3; 0,5). Copiadas as faces e a haste, +0,5 X:
/// 18/26/12, a haste no grupo da cópia, e os alvos são 6 faces e 1 aresta.
#[test]
fn prova_14_haste_copiada_com_as_faces_vai_para_o_grupo_da_copia() {
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    desenho::desenhar_linha(&mut m, None, p(0.3, 0.3, 0.3), p(0.3, 0.3, 0.5), None)
        .expect("a haste");
    let haste = m
        .modelo()
        .edges
        .iter()
        .find(|(_, e)| {
            let md = m.modelo();
            md.vertices[&e.a].p.z > 0.45 || md.vertices[&e.b].p.z > 0.45
        })
        .map(|(id, _)| *id)
        .expect("a haste");
    let antes: Vec<Id> = m.modelo().groups.keys().copied().collect();
    let mut alvos = todas_as_faces(&m);
    alvos.push(AlvoRef::Aresta(haste));
    let c = copiar(&mut m, &alvos, t(0.5, 0.0, 0.0), None).expect("copia");
    assert_eq!(contagem(&m), (18, 26, 12));
    assert_eq!(c.alvos.len(), 7);
    assert_eq!(
        c.alvos
            .iter()
            .filter(|a| matches!(a, AlvoRef::Face(_)))
            .count(),
        6
    );
    let novo = Some(grupos_novos(&antes, &m)[0]);
    let md = m.modelo();
    // a haste copiada: x = 0,8, y = 0,3, de z 0,3 a z 0,5 (a aresta vertical do canto da cópia não entra)
    let ponta = |v: u32| md.vertices[&v].p;
    let haste_nova: Vec<_> = md
        .edges
        .values()
        .filter(|e| {
            let (a, b) = (ponta(e.a), ponta(e.b));
            let x_e_y = |p: DVec3| (p.x - 0.8).abs() < 1e-9 && (p.y - 0.3).abs() < 1e-9;
            x_e_y(a)
                && x_e_y(b)
                && ((a.z - 0.3).abs() < 1e-9 && (b.z - 0.5).abs() < 1e-9
                    || (a.z - 0.5).abs() < 1e-9 && (b.z - 0.3).abs() < 1e-9)
        })
        .collect();
    assert_eq!(haste_nova.len(), 1, "uma haste copiada");
    assert_eq!(haste_nova[0].group, novo, "a haste está no grupo da cópia");
}

/// Prova 19: cena R mais um retângulo solto (0,9; 0) 0,1 x 0,1 m em z 0; as duas faces copiadas +0,15 X: 24/28/10; a caixa
/// com 8 faces e [0,0,20,0]; as soltas, 2 faces e [0,8,0,0].
#[test]
fn prova_19_retangulo_solto_e_face_da_caixa_copiados_juntos() {
    let mut m = cena_r();
    desenho::desenhar_retangulo(&mut m, None, rect(0.9, 0.0, 0.1, 0.1, 0.0), None)
        .expect("o solto");
    let topo = face_em(&m, p(0.1, 0.1, 0.72));
    let g = m.modelo().faces[&topo].group;
    let solto = face_em(&m, p(0.95, 0.05, 0.0));
    copiar(
        &mut m,
        &[AlvoRef::Face(topo), AlvoRef::Face(solto)],
        t(0.15, 0.0, 0.0),
        None,
    )
    .expect("copia");
    assert_eq!(contagem(&m), (24, 28, 10));
    assert_eq!(
        m.modelo().faces.values().filter(|f| f.group == g).count(),
        8
    );
    assert_eq!(usos(&m, g), [0, 0, 20, 0]);
    assert_eq!(
        m.modelo()
            .faces
            .values()
            .filter(|f| f.group.is_none())
            .count(),
        2
    );
    assert_eq!(usos(&m, None), [0, 8, 0, 0]);
}

/// Prova 20: a aresta de cima da frente da caixa copiada +0,1 Y parte o topo (10/15/7, sólido); copiada −0,2 Y, fica solta
/// (10/13/6, uma aresta sem uso).
#[test]
fn prova_20_aresta_de_cima_da_frente_copiada_para_dentro_e_para_fora() {
    let m0 = caixa_do_programa();
    let aresta = m0
        .modelo()
        .edges
        .iter()
        .find(|(_, e)| {
            let md = m0.modelo();
            let (a, b) = (md.vertices[&e.a].p, md.vertices[&e.b].p);
            (a.z - 0.72).abs() < 1e-9
                && (b.z - 0.72).abs() < 1e-9
                && a.y.abs() < 1e-9
                && b.y.abs() < 1e-9
        })
        .map(|(id, _)| *id)
        .expect("a aresta de cima da frente");
    let mut dentro = m0.clone();
    copiar(
        &mut dentro,
        &[AlvoRef::Aresta(aresta)],
        t(0.0, 0.1, 0.0),
        None,
    )
    .expect("para dentro");
    assert_eq!(contagem(&dentro), (10, 15, 7));
    assert!(solido(&dentro));
    let mut fora = m0.clone();
    copiar(
        &mut fora,
        &[AlvoRef::Aresta(aresta)],
        t(0.0, -0.2, 0.0),
        None,
    )
    .expect("para fora");
    assert_eq!(contagem(&fora), (10, 13, 6));
    assert_eq!(usos(&fora, None), [1, 0, 0, 0]);
}

/// Prova 21: um retângulo solto (0,9; 0,1) 0,1 x 0,1 m em z 0, copiado (−0,6; 0; 0,72): entra no grupo da caixa, com 7 faces
/// e [0,0,16,0]; o do piso fica.
#[test]
fn prova_21_retangulo_solto_copiado_para_o_topo_entra_na_caixa() {
    let mut m = caixa_do_programa();
    let g = m.modelo().faces[&face_em(&m, p(0.3, 0.28, 0.72))].group;
    desenho::desenhar_retangulo(&mut m, None, rect(0.9, 0.1, 0.1, 0.1, 0.0), None)
        .expect("o solto no piso");
    let solto = face_em(&m, p(0.95, 0.15, 0.0));
    copiar(&mut m, &[AlvoRef::Face(solto)], t(-0.6, 0.0, 0.72), None).expect("copia");
    assert_eq!(
        m.modelo().faces.values().filter(|f| f.group == g).count(),
        7
    );
    assert_eq!(usos(&m, g), [0, 0, 16, 0]);
    assert!(m.modelo().faces.contains_key(&solto));
}

/// Prova 22: o topo e a base da caixa copiados juntos +1 X: 16/20/8; duas faces soltas, usos [0,8,0,0].
#[test]
fn prova_22_topo_e_base_copiados_juntos() {
    let mut m = caixa_do_programa();
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let base = face_em(&m, p(0.3, 0.28, 0.0));
    copiar(
        &mut m,
        &[AlvoRef::Face(topo), AlvoRef::Face(base)],
        t(1.0, 0.0, 0.0),
        None,
    )
    .expect("copia");
    assert_eq!(contagem(&m), (16, 20, 8));
    assert_eq!(
        m.modelo()
            .faces
            .values()
            .filter(|f| f.group.is_none())
            .count(),
        2
    );
    assert_eq!(usos(&m, None), [0, 8, 0, 0]);
}

// ------------------------------------------------------------------------------------------------- tempos (passo 16)

/// Mediana e máximo, em milissegundos, de sete medidas de `f`.
fn medir_em_ms(mut f: impl FnMut()) -> (f64, f64) {
    let mut v: Vec<f64> = (0..7)
        .map(|_| {
            let inicio = Instant::now();
            f();
            inicio.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    v.sort_by(f64::total_cmp);
    (v[3], v[6])
}

/// Passo 16 (2D-5e): 770 caixas soltas (20.020 entidades), sete medidas por caso, afirma a mediana contra a meta
/// (copiar uma caixa, 150 ms; um retângulo na face, 300 ms; um círculo pela face, 300 ms; um círculo pelas 24
/// arestas, 300 ms). Copiar as 770 caixas só é relatado. Cada medida inclui o clone do modelo, como no protótipo.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "tempos medidos em release: cargo test --release"
)]
fn tempos_de_copiar_em_release_770_caixas_soltas() {
    let mut m = ModeloLivre::novo();
    for i in 0..770i64 {
        let o = p((i % 35) as f64 * 0.6, (i / 35) as f64 * 0.6, 0.0);
        caixa_solta(&mut m, o, 0.3, 0.3, 0.3);
    }
    assert_eq!(m.modelo().faces.len(), 770 * 6, "770 caixas de 6 faces");

    let caixa0: Vec<AlvoRef> = m
        .modelo()
        .faces
        .keys()
        .filter(|f| {
            let c = m.modelo().center(**f);
            c.x < 0.31 && c.y < 0.31
        })
        .map(|f| AlvoRef::Face(*f))
        .collect();
    let (caixa_ms, caixa_max) = medir_em_ms(|| {
        let mut n = m.clone();
        copiar(&mut n, &caixa0, t(0.0, 0.0, 0.35), None).expect("copia a caixa");
    });

    let mut r = m.clone();
    desenho::desenhar_retangulo(&mut r, None, rect(0.02, 0.02, 0.05, 0.05, 0.3), None)
        .expect("o retângulo na face");
    let face_do_retangulo = [AlvoRef::Face(face_em(&r, p(0.045, 0.045, 0.3)))];
    let (ret_ms, ret_max) = medir_em_ms(|| {
        let mut n = r.clone();
        assert!(
            copiar(&mut n, &face_do_retangulo, t(0.1, 0.0, 0.0), None)
                .expect("copia o retângulo")
                .mudou
        );
    });

    let mut c = m.clone();
    desenho::desenhar_circulo(
        &mut c,
        None,
        p(0.06, 0.06, 0.3),
        DVec3::Z,
        DVec3::X,
        0.03,
        24,
        None,
    )
    .expect("o círculo na face");
    let face_do_circulo = [AlvoRef::Face(face_em(&c, p(0.06, 0.06, 0.3)))];
    let (circ_ms, circ_max) = medir_em_ms(|| {
        let mut n = c.clone();
        assert!(
            copiar(&mut n, &face_do_circulo, t(0.1, 0.0, 0.0), None)
                .expect("copia o círculo pela face")
                .mudou
        );
    });
    let (parte_ms, parte_max) = medir_em_ms(|| {
        let mut n = c.clone();
        let r = copiar(&mut n, &face_do_circulo, t(0.03, 0.0, 0.0), None);
        let r = r.expect("copia o círculo em parte sobre ele mesmo");
        assert_eq!(r.alvos.len(), 2, "a lente e a lua");
    });
    let arestas_do_circulo: Vec<AlvoRef> = c
        .modelo()
        .edges
        .iter()
        .filter(|(_, e)| e.curve.is_some())
        .map(|(i, _)| AlvoRef::Aresta(*i))
        .collect();
    assert_eq!(arestas_do_circulo.len(), 24, "as 24 arestas do círculo");
    let (arestas_ms, arestas_max) = medir_em_ms(|| {
        let mut n = c.clone();
        assert!(
            copiar(&mut n, &arestas_do_circulo, t(0.1, 0.0, 0.0), None)
                .expect("copia o círculo pelas arestas")
                .mudou
        );
    });

    let todas = todas_as_faces(&m);
    let (tudo_ms, tudo_max) = medir_em_ms(|| {
        let mut n = m.clone();
        copiar(&mut n, &todas, t(0.0, 0.0, 1.0), None).expect("copia as 770 caixas");
    });

    println!(
        "tempos (mediana; máximo, ms): copiar uma caixa {caixa_ms:.1}; {caixa_max:.1} | retângulo na face {ret_ms:.1}; {ret_max:.1} | círculo pela face {circ_ms:.1}; {circ_max:.1} | círculo em parte sobre ele mesmo {parte_ms:.1}; {parte_max:.1} | círculo pelas 24 arestas {arestas_ms:.1}; {arestas_max:.1} | as 770 caixas (só relato) {tudo_ms:.1}; {tudo_max:.1}"
    );
    assert!(caixa_ms <= 150.0, "copiar uma caixa: {caixa_ms:.1} ms");
    assert!(ret_ms <= 300.0, "retângulo na face: {ret_ms:.1} ms");
    assert!(circ_ms <= 300.0, "círculo pela face: {circ_ms:.1} ms");
    assert!(
        parte_ms <= 300.0,
        "círculo em parte sobre ele mesmo: {parte_ms:.1} ms"
    );
    assert!(
        arestas_ms <= 300.0,
        "círculo pelas arestas: {arestas_ms:.1} ms"
    );
}

// ----------------------------------------------------------------- revisão independente (24/12/2026)

/// Um rótulo de tudo o que há numa face ou aresta além da geometria, para comparar a cópia com o original.
fn pintar_e_marcar(m: &mut ModeloLivre) {
    m.operar(None, |r| {
        r.materials.insert("Carvalho".into(), Default::default());
        let f = *r.faces.keys().next().expect("uma face");
        r.faces.get_mut(&f).expect("a face").material = Some("Carvalho".into());
        let es: Vec<Id> = r.edges.keys().copied().take(3).collect();
        r.edges.get_mut(&es[0]).expect("aresta").soft = true;
        r.edges.get_mut(&es[1]).expect("aresta").hidden = true;
        r.edges.get_mut(&es[2]).expect("aresta").seam = true;
        Ok(())
    })
    .expect("marca");
}

/// Quantas faces com material, e quantas arestas `soft`, `hidden` e `seam`, há no grupo.
fn marcas(m: &ModeloLivre, g: Option<Id>) -> [usize; 4] {
    let md = m.modelo();
    let faces = md.faces.values().filter(|f| f.group == g);
    let arestas = || md.edges.values().filter(|e| e.group == g);
    [
        faces.filter(|f| f.material.is_some()).count(),
        arestas().filter(|e| e.soft).count(),
        arestas().filter(|e| e.hidden).count(),
        arestas().filter(|e| e.seam).count(),
    ]
}

/// A peça copiada leva o material das faces e as marcas das arestas (`soft`, `hidden`, `seam`), e o grupo novo fica no
/// mesmo grupo de cima, sem os eixos próprios do original.
#[test]
fn a_peca_copiada_leva_material_marcas_das_arestas_e_o_grupo_de_cima() {
    let mut m = caixa_do_programa();
    let g = m.modelo().faces.values().next().expect("uma face").group;
    pintar_e_marcar(&mut m);
    let pai = m
        .operar(None, |r| {
            r.next_id += 1;
            let pai = r.next_id;
            r.groups.insert(pai, Default::default());
            let grupo = r.groups.get_mut(&g.expect("grupo")).expect("o grupo");
            grupo.parent = Some(pai);
            grupo.axes = Some([[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
            Ok(pai)
        })
        .expect("o grupo de cima");
    assert_eq!(marcas(&m, g), [1, 1, 1, 1]);
    let antes: Vec<Id> = m.modelo().groups.keys().copied().collect();
    let faces = todas_as_faces(&m);
    copiar(&mut m, &faces, t(1.0, 0.0, 0.0), None).expect("copia");
    let novo = grupos_novos(&antes, &m)[0];
    assert_eq!(marcas(&m, Some(novo)), [1, 1, 1, 1]);
    assert_eq!(marcas(&m, g), [1, 1, 1, 1], "o original não mudou");
    assert_eq!(m.modelo().groups[&novo].parent, Some(pai));
    assert_eq!(m.modelo().groups[&novo].axes, None);
}

/// Um cilindro solto de raio 0,1 m e 24 lados, com 0,2 m de altura.
fn cilindro() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    let f = desenho::desenhar_circulo(
        &mut m,
        None,
        p(0.0, 0.0, 0.0),
        DVec3::Z,
        DVec3::X,
        0.1,
        24,
        None,
    )
    .expect("o círculo")
    .faces[0];
    let s = m.modelo().normal(f).z.signum();
    puxar(&mut m, f, 0.2 * s, None).expect("o cilindro sobe");
    m
}

/// O cilindro copiado tem duas curvas novas (a do original não é repartida); esticado só em X, a cópia não tem curva.
#[test]
fn o_cilindro_copiado_tem_curvas_novas_e_esticado_nao_tem_curva() {
    let m0 = cilindro();
    let antes = curvas_contadas(&m0);
    assert_eq!(antes.values().copied().collect::<Vec<_>>(), vec![24, 24]);
    let faces = todas_as_faces(&m0);
    let mut m = m0.clone();
    copiar(&mut m, &faces, t(1.0, 0.0, 0.0), None).expect("copia");
    let depois = curvas_contadas(&m);
    assert_eq!(depois.values().copied().collect::<Vec<_>>(), vec![24; 4]);
    assert!(antes.keys().all(|c| depois.contains_key(c)));
    let mut m = m0.clone();
    let esticada = t(1.0, 0.0, 0.0) * DMat4::from_scale(p(1.5, 1.0, 1.0));
    copiar(&mut m, &faces, esticada, None).expect("copia esticada");
    assert_eq!(curvas_contadas(&m), antes, "a cópia esticada não tem curva");
}

/// Tudo ou nada: uma caixa solta e um retângulo solto copiados juntos, e o retângulo cai no topo de um grupo bloqueado.
/// A caixa copiada não fica para trás.
#[test]
fn se_o_desenho_e_recusado_o_volume_copiado_junto_nao_fica() {
    let mut m = caixa_do_programa();
    let g = m.modelo().faces.values().next().expect("uma face").group;
    caixa_solta(&mut m, p(2.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    desenho::desenhar_retangulo(&mut m, None, rect(1.0, 0.1, 0.1, 0.1, 0.72), None)
        .expect("o retângulo solto");
    m.operar(None, |r| {
        r.groups
            .get_mut(&g.expect("grupo"))
            .expect("o grupo")
            .locked = true;
        Ok(())
    })
    .expect("bloqueia");
    let soltas: Vec<AlvoRef> = m
        .modelo()
        .faces
        .iter()
        .filter(|(_, f)| f.group.is_none())
        .map(|(id, _)| AlvoRef::Face(*id))
        .collect();
    assert_eq!(soltas.len(), 7);
    let antes = serde_json::to_string(m.modelo()).unwrap();
    let r = copiar(&mut m, &soltas, t(-0.8, 0.0, 0.0), None);
    assert!(matches!(
        r,
        Err(ErroTransformar::Livre(ErroLivre::Inconsistente(_)))
    ));
    assert_eq!(serde_json::to_string(m.modelo()).unwrap(), antes);
}

/// Instância girada 90° em Z e posta em (2; 0; 0), copiada +1 X: a cópia fica em (3; 0; 0) com o mesmo giro (a matriz
/// entra pela esquerda). Dentro de um grupo bloqueado, a cópia é recusada.
#[test]
fn instancia_girada_anda_no_eixo_do_objeto_e_a_de_grupo_bloqueado_e_recusada() {
    let colocada = t(2.0, 0.0, 0.0) * DMat4::from_rotation_z(std::f64::consts::FRAC_PI_2);
    let mut m = com_instancia(colocada);
    let i = *m.modelo().instances.keys().next().expect("a instância");
    let c = copiar(&mut m, &[AlvoRef::Instancia(i)], t(1.0, 0.0, 0.0), None).expect("copia");
    let AlvoRef::Instancia(nova) = c.alvos[0] else {
        panic!("tem de ser instância");
    };
    let esperada = t(1.0, 0.0, 0.0) * colocada;
    assert!(
        m.modelo().instances[&nova]
            .transform
            .abs_diff_eq(esperada, 1e-12)
    );
    m.operar(None, |r| {
        r.next_id += 1;
        let g = r.next_id;
        r.groups.insert(
            g,
            sketchcraft::model::Group {
                locked: true,
                ..Default::default()
            },
        );
        r.instances.get_mut(&i).expect("a instância").parent = Some(g);
        Ok(())
    })
    .expect("bloqueia");
    let r = copiar(&mut m, &[AlvoRef::Instancia(i)], t(5.0, 0.0, 0.0), None);
    assert!(matches!(
        r,
        Err(ErroTransformar::Livre(ErroLivre::Inconsistente(_)))
    ));
}

/// A linha escolhida que liga por dentro dois cantos da peça (a diagonal da caixa) vai no grupo da cópia, com os
/// vértices dela.
#[test]
fn a_diagonal_escolhida_vai_no_grupo_da_peca_copiada() {
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    desenho::desenhar_linha(&mut m, None, p(0.0, 0.0, 0.0), p(0.3, 0.3, 0.3), None)
        .expect("a diagonal");
    let antes: Vec<Id> = m.modelo().groups.keys().copied().collect();
    let mut alvos = todas_as_faces(&m);
    alvos.extend(todas_as_arestas(&m));
    copiar(&mut m, &alvos, t(0.3, 0.0, 0.0), None).expect("copia");
    assert_eq!(contagem(&m), (16, 26, 12));
    let novo = Some(grupos_novos(&antes, &m)[0]);
    assert_eq!(usos(&m, novo), [1, 0, 12, 0]);
    assert_eq!(usos(&m, None), [1, 0, 12, 0]);
}

/// A haste no canto da peça vai no grupo da cópia também quando a cópia encosta no original (+0,3 m) ou entra nele
/// (+0,2 m), e o original não muda. A cópia inteira (faces e haste) anda depois.
#[test]
fn a_haste_vai_com_a_copia_encostada_e_o_original_nao_muda() {
    let mut m0 = ModeloLivre::novo();
    caixa_solta(&mut m0, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    desenho::desenhar_linha(&mut m0, None, p(0.0, 0.0, 0.3), p(0.0, 0.0, 0.5), None)
        .expect("a haste");
    let mut alvos = todas_as_faces(&m0);
    alvos.extend(todas_as_arestas(&m0));
    for dx in [0.5, 0.3, 0.2] {
        let mut m = m0.clone();
        let antes: Vec<Id> = m.modelo().groups.keys().copied().collect();
        let c = copiar(&mut m, &alvos, t(dx, 0.0, 0.0), None).expect("copia");
        let novo = Some(grupos_novos(&antes, &m)[0]);
        assert_eq!(contagem(&m), (18, 26, 12), "dx {dx}");
        assert_eq!(usos(&m, None), [1, 0, 12, 0], "dx {dx}: o original mudou");
        assert_eq!(usos(&m, novo), [1, 0, 12, 0], "dx {dx}: a haste da cópia");
        assert_eq!(c.alvos.len(), 7, "dx {dx}");
        modelo_livre::transformar::transformar(&mut m, &c.alvos, t(0.0, 1.0, 0.0), None)
            .expect("a cópia anda inteira");
        assert_eq!(contagem(&m), (18, 26, 12), "dx {dx}: depois de andar");
    }
}

/// A linha desenhada no meio de um retângulo solto, sem tocar a borda, vai com a face copiada (só a face escolhida), e
/// fica no mesmo grupo dela quando o par cai no topo da caixa.
#[test]
fn a_linha_apoiada_numa_face_plana_vai_com_ela() {
    let mut m = caixa_do_programa();
    let g = m.modelo().faces.values().next().expect("uma face").group;
    let f = desenho::desenhar_retangulo(&mut m, None, rect(1.0, 0.1, 0.2, 0.2, 0.0), None)
        .expect("o retângulo")
        .faces[0];
    desenho::desenhar_linha(&mut m, None, p(1.05, 0.15, 0.0), p(1.15, 0.25, 0.0), None)
        .expect("a linha");
    assert_eq!(usos(&m, None), [1, 4, 0, 0]);
    let mut ao_lado = m.clone();
    let c = copiar(&mut ao_lado, &[AlvoRef::Face(f)], t(1.0, 0.0, 0.0), None).expect("copia");
    assert_eq!(usos(&ao_lado, None), [2, 8, 0, 0]);
    assert_eq!(c.alvos.len(), 2, "a face e a linha");
    // de lado para fora, com um lado só na borda do topo: a linha, que não toca a caixa, vai com a face
    let mut na_borda = m.clone();
    copiar(&mut na_borda, &[AlvoRef::Face(f)], t(-0.4, 0.0, 0.72), None).expect("copia na borda");
    assert_eq!(usos(&na_borda, None), [1, 4, 0, 0]);
    assert_eq!(usos(&na_borda, g)[0], 1, "a linha está no grupo da caixa");
    copiar(&mut m, &[AlvoRef::Face(f)], t(-0.8, 0.0, 0.72), None).expect("copia para o topo");
    assert_eq!(usos(&m, g), [1, 0, 16, 0], "a linha foi para a caixa");
    assert_eq!(usos(&m, None), [1, 4, 0, 0], "o original não mudou");
}

/// A prévia da cópia mostra só o que nasce. Com o topo e a base da caixa: 8 arestas, sem as 4 verticais (a do Mover
/// mostra as 12). Cada segmento, levado ao destino, é uma aresta do resultado.
#[test]
fn a_previa_da_copia_mostra_so_o_que_nasce() {
    let mut m = caixa_do_programa();
    let g = m.modelo().faces.values().next().expect("uma face").group;
    desenho::desenhar_linha(&mut m, g, p(0.1, 0.1, 0.72), p(0.2, 0.2, 0.72), None)
        .expect("a linha no topo");
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let base = face_em(&m, p(0.3, 0.28, 0.0));
    let alvos = [AlvoRef::Face(topo), AlvoRef::Face(base)];
    let previa = modelo_livre::transformar::previa_da_copia(&m, &alvos);
    assert_eq!(
        modelo_livre::transformar::previa(&m, &alvos)
            .segmentos
            .len(),
        13
    );
    assert_eq!(previa.segmentos.len(), 9, "4 do topo, 4 da base e a linha");
    let antes = m.modelo().edges.len();
    copiar(&mut m, &alvos, t(1.0, 0.0, 0.0), None).expect("copia");
    assert_eq!(m.modelo().edges.len(), antes + 9);
    let md = m.modelo();
    for ([a, b], pontas) in &previa.segmentos {
        assert_eq!(*pontas, [true, true]);
        let (a, b) = (*a + p(1.0, 0.0, 0.0), *b + p(1.0, 0.0, 0.0));
        assert!(
            md.edges.values().any(|e| {
                let (x, y) = (md.vertices[&e.a].p, md.vertices[&e.b].p);
                (x.distance(a) < 1e-9 && y.distance(b) < 1e-9)
                    || (x.distance(b) < 1e-9 && y.distance(a) < 1e-9)
            }),
            "a prévia mostra {a} a {b}, que não nasceu"
        );
    }
    let ponto = AlvoRef::Vertice(*md.vertices.keys().next().expect("um vértice"));
    let vazia = modelo_livre::transformar::previa_da_copia(&m, &[ponto]);
    assert!(vazia.segmentos.is_empty(), "um ponto só não se copia");
}

/// Um laço de duas curvas (dois arcos de 12 lados) não vira uma curva só na cópia.
#[test]
fn laco_com_duas_curvas_copiado_nao_vira_uma_curva_so() {
    let mut m = cena_c();
    m.operar(None, |r| {
        r.next_id += 1;
        let nova = r.next_id;
        let metade: Vec<Id> = r
            .edges
            .iter()
            .filter(|(_, e)| e.curve.is_some())
            .map(|(id, _)| *id)
            .take(12)
            .collect();
        for e in metade {
            r.edges.get_mut(&e).expect("aresta").curve = Some(nova);
        }
        Ok(())
    })
    .expect("duas curvas");
    let antes = curvas_contadas(&m);
    assert_eq!(antes.values().copied().collect::<Vec<_>>(), vec![12, 12]);
    let f = face_em(&m, p(0.15, 0.15, 0.72));
    copiar(&mut m, &[AlvoRef::Face(f)], t(0.15, 0.0, 0.0), None).expect("copia");
    assert_eq!(curvas_contadas(&m), antes);
}

/// Reduzir a cópia até um lado ficar menor que 0,01 mm é recusado (`Colapsa`), e nada muda.
#[test]
fn copia_reduzida_abaixo_da_menor_medida_e_recusada() {
    let mut m = cena_r();
    let f = face_em(&m, p(0.1, 0.1, 0.72));
    let antes = serde_json::to_string(m.modelo()).unwrap();
    let r = copiar(
        &mut m,
        &[AlvoRef::Face(f)],
        t(0.0, 0.0, 1.0) * DMat4::from_scale(p(5e-5, 1.0, 1.0)),
        None,
    );
    assert_eq!(r, Err(ErroTransformar::Colapsa));
    assert_eq!(serde_json::to_string(m.modelo()).unwrap(), antes);
}

/// A caixa e um retângulo solto posto em cima dela, copiados juntos: a imagem do retângulo cai no topo da cópia, que já
/// existe quando o grupo do desenho é escolhido, e o parte.
#[test]
fn o_desenho_copiado_junto_cai_na_peca_que_acabou_de_nascer() {
    let mut m = caixa_do_programa();
    desenho::desenhar_retangulo(&mut m, None, rect(0.1, 0.1, 0.1, 0.1, 0.72), None)
        .expect("o retângulo solto");
    let antes: Vec<Id> = m.modelo().groups.keys().copied().collect();
    let faces = todas_as_faces(&m);
    copiar(&mut m, &faces, t(1.0, 0.0, 0.0), None).expect("copia");
    let novo = Some(grupos_novos(&antes, &m)[0]);
    assert_eq!(usos(&m, novo), [0, 0, 16, 0]);
    assert_eq!(usos(&m, None), [0, 4, 0, 0]);
}

/// Copia, por `dx` em X, o círculo de raio 0,05 (24 lados) ou o quadrado de 0,1 com centro em (0,2; 0,2), solto ou no topo da
/// caixa, e devolve quantas faces nasceram escolhidas e a soma das áreas delas (sem furos).
fn copia_em_parte_sobre_o_original(no_topo: bool, circulo: bool, dx: f64) -> (usize, f64) {
    let mut m = ModeloLivre::novo();
    let (mut z, mut g) = (0.0, None);
    if no_topo {
        m = caixa_do_programa();
        z = 0.72;
        g = m.modelo().faces[&face_em(&m, p(0.3, 0.28, z))].group;
    }
    let centro = p(0.2, 0.2, z);
    let f = if circulo {
        desenho::desenhar_circulo(&mut m, g, centro, DVec3::Z, DVec3::X, 0.05, 24, None)
    } else {
        desenho::desenhar_retangulo(&mut m, g, rect(0.15, 0.15, 0.1, 0.1, z), None)
    }
    .expect("o desenho")
    .faces[0];
    let c = copiar(&mut m, &[AlvoRef::Face(f)], t(dx, 0.0, 0.0), None).expect("copia");
    let md = m.modelo();
    let area = |a: &AlvoRef| match a {
        AlvoRef::Face(f) => geom::area(&md.pts(&md.faces[f].outer)),
        outro => panic!("{outro:?} não é face"),
    };
    (c.alvos.len(), c.alvos.iter().map(area).sum())
}

/// S2 da revisão do 2D-5: a cópia que cai em parte sobre o original nasce em duas partes (uma delas com o id de antes), e as
/// duas ficam escolhidas: juntas têm a área do desenho copiado.
#[test]
fn copia_em_parte_sobre_o_original_escolhe_a_copia_inteira() {
    let disco = 12.0 * 0.05f64.powi(2) * 15f64.to_radians().sin();
    for no_topo in [false, true] {
        for (circulo, dx, partes) in [
            (true, 0.03, 2),
            (true, 0.05, 2),
            (true, 0.08, 2),
            (true, 0.12, 1),
            (false, 0.03, 2),
            (false, 0.12, 1),
        ] {
            let (n, area) = copia_em_parte_sobre_o_original(no_topo, circulo, dx);
            let nome = format!("topo {no_topo}, círculo {circulo}, {dx}");
            assert_eq!(n, partes, "{nome}");
            let inteira = if circulo { disco } else { 0.01 };
            assert!((area - inteira).abs() < 1e-9, "{nome}: área {area}");
        }
    }
}

/// Dois desenhos em alturas diferentes copiados juntos: um parte uma folha, e o outro passa por cima dela. A sobra da folha
/// mudou, mas não está no plano do outro desenho: não fica escolhida.
#[test]
fn a_sobra_que_a_copia_partiu_noutra_altura_nao_fica_escolhida() {
    let mut m = ModeloLivre::novo();
    let mut desenhar = |r| {
        desenho::desenhar_retangulo(&mut m, None, r, None)
            .expect("um")
            .faces[0]
    };
    desenhar(rect(0.0, 0.0, 1.0, 1.0, 0.0));
    let a = desenhar(rect(0.1, 0.1, 0.1, 0.1, 0.3));
    let b = desenhar(rect(-0.5, -0.5, 2.0, 2.0, 0.7));
    let alvos = [AlvoRef::Face(a), AlvoRef::Face(b)];
    let c = copiar(&mut m, &alvos, t(0.0, 0.0, -0.3), None).expect("copia");
    assert_eq!((c.alvos.len(), m.modelo().faces.len()), (2, 5));
}

/// A face de outro grupo que está por baixo da cópia, no mesmo plano, não fica escolhida.
#[test]
fn a_face_de_outro_grupo_embaixo_da_copia_nao_fica_escolhida() {
    let mut m = caixa_do_programa();
    let r = rect(2.0, -0.2, 1.0, 1.0, 0.72);
    let f = desenho::desenhar_retangulo(&mut m, None, r, None)
        .expect("o solto")
        .faces[0];
    let c = copiar(&mut m, &[AlvoRef::Face(f)], t(-2.2, 0.0, 0.0), None).expect("copia");
    assert_eq!((c.alvos.len(), contagem(&m)), (1, (16, 20, 8)));
}
