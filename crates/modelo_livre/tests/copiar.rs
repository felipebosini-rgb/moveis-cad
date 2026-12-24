//! Copiar (contrato 2D-5, parte D1): as recusas da porta, as cópias de volume, de desenho e de instância, e os tempos (em
//! release). Cada teste diz de qual prova do contrato é. Metros, tolerância de volume e área 1e-9.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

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
