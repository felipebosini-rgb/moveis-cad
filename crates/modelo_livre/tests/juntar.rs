//! Juntar (etapa 2E, parte 4): as provas J1 a J38 do contrato 2E-4 (a J22 é do 2E-4c), com valores calculados à mão.
//! Metros e m³. A = caixa 0,6 × 0,5 × 0,7 na origem. Cada caixa no próprio grupo, salvo onde dito. Medidas inventadas.

use std::collections::BTreeSet;
use std::f64::consts::PI;
use std::time::{Duration, Instant};

use glam::{DMat4, DVec3};
use modelo_livre::alvos::AlvosLivres;
use modelo_livre::desenho;
use modelo_livre::juntar::{
    ErroJuntar, Juntado, MAXIMO_DE_PECAS, chamadas_da_nova, juntar as juntar_direto,
    zerar_chamadas_da_nova,
};
use modelo_livre::peca_fechada::{area_pelo_contorno, conferir};
use modelo_livre::puxar::puxar;
use modelo_livre::transformar::{ErroTransformar, transformar};
use modelo_livre::{AlvoRef, ErroLivre, ModeloLivre};
use sketchcraft::model::{Edge, Face, Group, Guide, Id, Model, Vertex};

#[path = "comum/nos_dois_caminhos.rs"]
mod nos_dois_caminhos;

use nos_dois_caminhos::{juntar, juntar_ate_com_a_nova};

fn p(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn perto(obtido: f64, esperado: f64, tol: f64) -> bool {
    (obtido - esperado).abs() <= tol
}

fn ids(m: &ModeloLivre) -> BTreeSet<Id> {
    m.modelo().faces.keys().copied().collect()
}

/// Faces do grupo `gid` e dos grupos dentro dele.
fn faces_do(m: &ModeloLivre, gid: Id) -> BTreeSet<Id> {
    let mut grupos = m.modelo().subtree(gid);
    grupos.insert(gid);
    m.modelo()
        .faces
        .iter()
        .filter(|(_, f)| f.group.is_some_and(|g| grupos.contains(&g)))
        .map(|(id, _)| *id)
        .collect()
}

/// Puxa a face para o lado da normal.
fn puxa(m: &mut ModeloLivre, face: Id, h: f64) {
    let s = if m.modelo().normal(face).z > 0.0 {
        h
    } else {
        -h
    };
    puxar(m, face, s, None).expect("puxar");
}

/// Põe as faces novas (criadas depois de `antes`) num grupo próprio.
fn agrupa(m: &mut ModeloLivre, antes: &BTreeSet<Id>) -> Id {
    let novas: Vec<Id> = m
        .modelo()
        .faces
        .keys()
        .copied()
        .filter(|f| !antes.contains(f))
        .collect();
    let mut gid = 0;
    m.operar(None, |x| {
        gid = x.group(&novas, "Peca".into())?;
        Ok(())
    })
    .expect("agrupar");
    gid
}

/// Caixa em grupo próprio: canto mínimo em `o`, medidas `l` (m, x, y, z).
fn caixa(m: &mut ModeloLivre, o: DVec3, l: [f64; 3]) -> Id {
    let antes = ids(m);
    let cantos = [
        o,
        o + p(l[0], 0.0, 0.0),
        o + p(l[0], l[1], 0.0),
        o + p(0.0, l[1], 0.0),
    ];
    let d = desenho::desenhar_retangulo(m, None, cantos, None).expect("retângulo da caixa");
    puxa(m, d.faces[0], l[2]);
    agrupa(m, &antes)
}

/// Caixa solta (sem grupo), desenhada no lugar `o`.
fn caixa_solta(m: &mut ModeloLivre, o: DVec3, l: [f64; 3]) -> BTreeSet<Id> {
    let antes = ids(m);
    let cantos = [
        o,
        o + p(l[0], 0.0, 0.0),
        o + p(l[0], l[1], 0.0),
        o + p(0.0, l[1], 0.0),
    ];
    let d = desenho::desenhar_retangulo(m, None, cantos, None).expect("retângulo solto");
    puxa(m, d.faces[0], l[2]);
    ids(m).difference(&antes).copied().collect()
}

/// Leva as pontas das faces `faces` pelo vetor `d`, por `operar` (sem fundir vértices).
fn levar(m: &mut ModeloLivre, faces: &BTreeSet<Id>, d: DVec3) {
    let vertices: BTreeSet<Id> = faces
        .iter()
        .flat_map(|f| {
            m.modelo().faces[f]
                .loops()
                .flatten()
                .copied()
                .collect::<Vec<_>>()
        })
        .collect();
    m.operar(None, |x| {
        for v in &vertices {
            if let Some(vert) = x.vertices.get_mut(v) {
                vert.p += d;
            }
        }
        Ok(())
    })
    .expect("levar");
}

/// Vira todas as faces `faces` com `Face::reverse`, por `operar`.
fn virar(m: &mut ModeloLivre, faces: &[Id]) {
    m.operar(None, |modelo| {
        for f in faces {
            modelo.faces.get_mut(f).expect("face").reverse();
        }
        Ok(())
    })
    .expect("virar");
}

/// A face de `faces` cuja normal aponta mais para `n`.
fn face_com_normal(m: &ModeloLivre, faces: &BTreeSet<Id>, n: DVec3) -> Id {
    faces
        .iter()
        .copied()
        .max_by(|a, b| {
            m.modelo()
                .normal(*a)
                .dot(n)
                .total_cmp(&m.modelo().normal(*b).dot(n))
        })
        .expect("alguma face")
}

fn primeira(faces: &BTreeSet<Id>) -> AlvoRef {
    AlvoRef::Face(*faces.iter().next().expect("alguma face"))
}

/// Faces, arestas e vértices de um grupo (arestas e vértices contados pelo que as faces usam).
fn contagem(m: &ModeloLivre, gid: Id) -> (usize, usize, usize) {
    let faces = faces_do(m, gid);
    let mut arestas: BTreeSet<(Id, Id)> = BTreeSet::new();
    let mut vertices: BTreeSet<Id> = BTreeSet::new();
    for f in &faces {
        for laco in m.modelo().faces[f].loops() {
            for i in 0..laco.len() {
                let (a, b) = (laco[i], laco[(i + 1) % laco.len()]);
                arestas.insert((a.min(b), a.max(b)));
                vertices.insert(a);
            }
        }
    }
    (faces.len(), arestas.len(), vertices.len())
}

/// Volume (m³) de um grupo, pela conferência de peça fechada.
fn volume(m: &ModeloLivre, gid: Id) -> f64 {
    conferir(m.modelo(), &faces_do(m, gid))
        .expect("peça fechada")
        .volume_m3
}

/// O modelo inteiro em JSON: para provar que uma recusa não mexeu em nada.
fn fotografia(m: &ModeloLivre) -> String {
    serde_json::to_string(m.modelo()).expect("json do modelo")
}

fn juntar_ok(m: &mut ModeloLivre, alvos: &[AlvoRef]) -> Juntado {
    juntar(m, alvos, Some(Duration::from_secs(5))).expect("juntar")
}

/// Juntar dá recusa e o modelo fica igual ao de antes.
fn recusa(m: &mut ModeloLivre, alvos: &[AlvoRef]) -> ErroJuntar {
    let antes = fotografia(m);
    let erro = juntar(m, alvos, Some(Duration::from_secs(5))).expect_err("tinha de recusar");
    assert_eq!(fotografia(m), antes, "a recusa mudou o modelo");
    erro
}

fn cabe_em_a(m: &mut ModeloLivre) -> Id {
    caixa(m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7])
}

#[test]
fn j1_duas_caixas_por_face() {
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    let j = juntar_grupos(&mut m, &[a, b]);
    assert_eq!(j.faces.len(), 6);
    assert_eq!(j.sumidas, 0);
    assert_eq!(contagem(&m, j.grupo), (6, 12, 8));
    assert!(perto(j.volume_m3, 0.28, 1e-9));
    assert!(perto(volume(&m, j.grupo), 0.28, 1e-9));
    let topo = face_com_normal(&m, &faces_do(&m, j.grupo), DVec3::Z);
    puxa(&mut m, topo, 0.1);
    assert!(perto(volume(&m, j.grupo), 0.32, 1e-9));
}

/// Uma face escondida numa peça entra visível na união: a caixa do J1 com o topo de A escondido dá o mesmo volume, e
/// nenhuma face do resultado fica escondida.
#[test]
fn j1_face_escondida_entra_visivel_na_uniao() {
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    let topo_a = face_com_normal(&m, &faces_do(&m, a), DVec3::Z);
    m.operar(None, |x| {
        x.faces.get_mut(&topo_a).expect("face").hidden = true;
        Ok(())
    })
    .expect("esconder o topo de A");
    let j = juntar_grupos(&mut m, &[a, b]);
    assert!(perto(j.volume_m3, 0.28, 1e-9));
    assert!(perto(volume(&m, j.grupo), 0.28, 1e-9));
    let escondidas = faces_do(&m, j.grupo)
        .iter()
        .filter(|f| m.modelo().faces[f].hidden)
        .count();
    assert_eq!(escondidas, 0, "a união deixou face escondida");
}

/// A classe do grupo de origem sai com ele: a união deixa `classes` sem chave que não é grupo.
#[test]
fn j_classe_do_grupo_de_origem_sai_com_ele() {
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    m.operar(None, |x| {
        x.classes.insert(a, "IfcWall".to_string());
        Ok(())
    })
    .expect("pôr a classe no grupo de origem");
    let j = juntar_grupos(&mut m, &[a, b]);
    assert!(perto(j.volume_m3, 0.28, 1e-9));
    let orfas: Vec<Id> = m
        .modelo()
        .classes
        .keys()
        .copied()
        .filter(|g| !m.modelo().groups.contains_key(g))
        .collect();
    assert!(orfas.is_empty(), "classes sem grupo: {orfas:?}");
    assert!(!m.modelo().classes.contains_key(&a));
}

#[test]
fn j2_caixa_que_atravessa_a_face() {
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.5, 0.1, 0.1), [0.3, 0.2, 0.2]);
    let j = juntar_grupos(&mut m, &[a, b]);
    assert_eq!(j.faces.len(), 11);
    assert!(perto(j.volume_m3, 0.218, 1e-9));
    assert_eq!(j.sumidas, 0);
}

#[test]
fn j3_cores_de_cada_peca_se_mantem() {
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.5, 0.1, 0.1), [0.3, 0.2, 0.2]);
    let fa: Vec<Id> = faces_do(&m, a).into_iter().collect();
    let fb: Vec<Id> = faces_do(&m, b).into_iter().collect();
    m.operar(None, |x| {
        x.materials.insert("Vermelha".into(), Default::default());
        x.materials.insert("Azul".into(), Default::default());
        for f in &fa {
            x.faces.get_mut(f).expect("face").material = Some("Vermelha".into());
        }
        for f in &fb {
            x.faces.get_mut(f).expect("face").material = Some("Azul".into());
        }
        Ok(())
    })
    .expect("cores");
    let j = juntar_grupos(&mut m, &[a, b]);
    let do_resultado = faces_do(&m, j.grupo);
    let cor = |c: &str| {
        do_resultado
            .iter()
            .filter(|f| m.modelo().faces[f].material.as_deref() == Some(c))
            .count()
    };
    assert_eq!(cor("Vermelha"), 6);
    assert_eq!(cor("Azul"), 5);
}

#[test]
fn j4_so_aresta_recusa() {
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.6, 0.5, 0.0), [0.2, 0.2, 0.2]);
    let erro = recusa_grupos(&mut m, &[a, b]);
    assert_eq!(erro, ErroJuntar::SoAresta);
}

#[test]
fn j5_so_canto_recusa() {
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.6, 0.5, 0.7), [0.2, 0.2, 0.2]);
    let erro = recusa_grupos(&mut m, &[a, b]);
    assert_eq!(erro, ErroJuntar::SoCanto);
}

#[test]
fn j6_fresta_fina_recusa() {
    for g in [1e-6, 5e-6, 1e-5, 2e-5] {
        let mut m = ModeloLivre::novo();
        let a = cabe_em_a(&mut m);
        let b = caixa(&mut m, p(0.6 + g, 0.1, 0.1), [0.2, 0.2, 0.2]);
        let erro = recusa_grupos(&mut m, &[a, b]);
        assert_eq!(erro, ErroJuntar::Fresta, "g = {g}");
    }
}

#[test]
fn j7_afastada_nao_e_fresta() {
    for g in [1e-4, 1.0] {
        let mut m = ModeloLivre::novo();
        let a = cabe_em_a(&mut m);
        let b = caixa(&mut m, p(0.6 + g, 0.1, 0.1), [0.2, 0.2, 0.2]);
        let erro = recusa_grupos(&mut m, &[a, b]);
        assert_eq!(erro, ErroJuntar::NaoEncosta, "g = {g}");
    }
}

#[test]
fn j8_caixa_dentro_some() {
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.1, 0.1, 0.1), [0.2, 0.2, 0.2]);
    let j = juntar_grupos(&mut m, &[a, b]);
    assert!(perto(j.volume_m3, 0.21, 1e-9));
    assert_eq!(j.faces.len(), 6);
    assert_eq!(j.sumidas, 1);
}

#[test]
fn j9_chapa_com_cilindro_de_24_lados() {
    let mut m = ModeloLivre::novo();
    let chapa = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.02]);
    let antes = ids(&m);
    let d = desenho::desenhar_circulo(
        &mut m,
        None,
        p(0.3, 0.25, 0.02),
        DVec3::Z,
        DVec3::X,
        0.1,
        24,
        None,
    )
    .expect("círculo");
    puxa(&mut m, d.faces[0], 0.3);
    let cilindro = agrupa(&mut m, &antes);
    let j = juntar_grupos(&mut m, &[chapa, cilindro]);
    assert_eq!(j.faces.len(), 31);
    assert!(perto(j.volume_m3, 0.015317485623690752, 1e-9));
    let vs: BTreeSet<Id> = faces_do(&m, j.grupo)
        .iter()
        .flat_map(|f| {
            m.modelo().faces[f]
                .loops()
                .flatten()
                .copied()
                .collect::<Vec<_>>()
        })
        .collect();
    let arestas: Vec<_> = m
        .modelo()
        .edges
        .values()
        .filter(|e| vs.contains(&e.a) && vs.contains(&e.b))
        .collect();
    assert_eq!(arestas.iter().filter(|e| e.soft).count(), 24);
    let com_curva: Vec<_> = arestas.iter().filter_map(|e| e.curve).collect();
    assert_eq!(com_curva.len(), 48);
    let curvas: BTreeSet<Id> = com_curva.into_iter().collect();
    assert_eq!(curvas.len(), 2);
}

#[test]
fn j10_tres_em_sequencia() {
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    let c = caixa(&mut m, p(0.8, 0.0, 0.0), [0.2, 0.5, 0.7]);
    let primeiro = juntar_grupos(&mut m, &[a, b]);
    let segundo = juntar_grupos(&mut m, &[primeiro.grupo, c]);
    assert_eq!(segundo.faces.len(), 6);
    assert!(perto(segundo.volume_m3, 0.35, 1e-9));
}

#[test]
fn j11_soltas_levadas_ao_lugar() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let b = caixa_solta(&mut m, p(5.0, 0.0, 0.0), [0.2, 0.5, 0.7]);
    levar(&mut m, &b, p(-4.4, 0.0, 0.0));
    let j = juntar_ok(&mut m, &[primeira(&a), primeira(&b)]);
    assert_eq!(j.faces.len(), 6);
    assert!(perto(j.volume_m3, 0.28, 1e-9));
}

#[test]
fn j12_duas_no_mesmo_grupo_sem_vertice_comum() {
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let antes = ids(&m);
    let d = desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(0.6, 0.0, 0.0),
            p(0.8, 0.0, 0.0),
            p(0.8, 0.5, 0.0),
            p(0.6, 0.5, 0.0),
        ],
        None,
    )
    .expect("retângulo");
    puxa(&mut m, d.faces[0], 0.7);
    let novas: Vec<Id> = ids(&m).difference(&antes).copied().collect();
    let base = faces_do(&m, a);
    m.operar(None, |x| {
        let todas: Vec<Id> = base.iter().copied().chain(novas.iter().copied()).collect();
        x.group(&todas, "Mesmo".into())?;
        Ok(())
    })
    .expect("grupo comum");
    // premissa da prova: as duas peças não dividem vértice (senão não seria "sem vértice comum")
    let vertices_de = |m: &ModeloLivre, fs: &[Id]| -> BTreeSet<Id> {
        fs.iter()
            .flat_map(|f| {
                m.modelo().faces[f]
                    .loops()
                    .flatten()
                    .copied()
                    .collect::<Vec<_>>()
            })
            .collect()
    };
    assert!(
        vertices_de(&m, &base.iter().copied().collect::<Vec<_>>())
            .is_disjoint(&vertices_de(&m, &novas))
    );
    let grupo_antigo = m.modelo().faces[&novas[0]].group.expect("grupo");
    let j = juntar_ok(
        &mut m,
        &[primeira(&base), primeira(&BTreeSet::from([novas[0]]))],
    );
    assert_eq!(j.faces.len(), 6);
    assert!(perto(j.volume_m3, 0.28, 1e-9));
    assert!(!m.modelo().groups.contains_key(&grupo_antigo));
}

#[test]
fn j13_caixa_sem_o_topo_e_aberta() {
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let topo = face_com_normal(&m, &faces_do(&m, a), DVec3::Z);
    m.operar(None, |x| {
        x.delete(&[topo])?;
        Ok(())
    })
    .expect("apagar o topo");
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    let erro = recusa_grupos(&mut m, &[a, b]);
    assert_eq!(erro, ErroJuntar::PecaAberta);
}

#[test]
fn j14_linha_no_topo_de_a() {
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    desenho::desenhar_linha(&mut m, Some(a), p(0.2, 0.2, 0.7), p(0.3, 0.3, 0.7), None)
        .expect("linha");
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    let erro = recusa_grupos(&mut m, &[a, b]);
    assert_eq!(erro, ErroJuntar::LinhaSolta);
}

#[test]
fn j15_grupo_bloqueado() {
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    m.operar(None, |x| {
        x.groups.get_mut(&a).expect("grupo").locked = true;
        Ok(())
    })
    .expect("bloquear");
    let erro = recusa_grupos(&mut m, &[a, b]);
    assert_eq!(erro, ErroJuntar::Bloqueada);
}

#[test]
fn j16_uma_peca_ou_nenhuma_recusa() {
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let fa: Vec<Id> = faces_do(&m, a).into_iter().collect();
    let duas_faces = [AlvoRef::Face(fa[0]), AlvoRef::Face(fa[1])];
    assert_eq!(recusa(&mut m, &duas_faces), ErroJuntar::MenosDeDuas);
    assert_eq!(recusa(&mut m, &[]), ErroJuntar::MenosDeDuas);
    let aresta = *m.modelo().edges.keys().next().expect("aresta");
    assert_eq!(
        recusa(&mut m, &[AlvoRef::Aresta(aresta)]),
        ErroJuntar::MenosDeDuas
    );
}

#[test]
fn j17_mais_de_oitenta_pecas_recusa() {
    let mut m = ModeloLivre::novo();
    let mut alvos = Vec::new();
    for i in 0..81 {
        let g = caixa(&mut m, p(0.1 * i as f64, 0.0, 0.0), [0.1, 0.1, 0.1]);
        alvos.push(primeira(&faces_do(&m, g)));
    }
    assert_eq!(recusa(&mut m, &alvos), ErroJuntar::PecasDemais(81));
    assert_eq!(MAXIMO_DE_PECAS, 80);
}

#[test]
fn j18_etiqueta_e_pai_do_resultado() {
    // mesmo pai: o resultado fica no pai, com a etiqueta do primeiro
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    m.operar(None, |x| {
        x.groups.get_mut(&a).expect("a").tag = Some("Primeiro".into());
        x.groups.get_mut(&b).expect("b").tag = Some("Segundo".into());
        x.group(&[a, b], "Pai".into())?;
        Ok(())
    })
    .expect("pai");
    let pai = m.modelo().groups[&a].parent.expect("pai");
    let j = juntar_grupos(&mut m, &[a, b]);
    assert_eq!(m.modelo().groups[&j.grupo].parent, Some(pai));
    assert_eq!(m.modelo().groups[&j.grupo].tag.as_deref(), Some("Primeiro"));

    // ordem dos alvos trocada: a etiqueta é a do outro
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    m.operar(None, |x| {
        x.groups.get_mut(&a).expect("a").tag = Some("Primeiro".into());
        x.groups.get_mut(&b).expect("b").tag = Some("Segundo".into());
        x.group(&[a, b], "Pai".into())?;
        Ok(())
    })
    .expect("pai");
    let j = juntar_grupos(&mut m, &[b, a]);
    assert_eq!(m.modelo().groups[&j.grupo].tag.as_deref(), Some("Segundo"));

    // pais diferentes: sem pai, e os pais vazios saem
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    let (mut pa, mut pb) = (0, 0);
    m.operar(None, |x| {
        pa = x.group(&[a], "P1".into())?;
        pb = x.group(&[b], "P2".into())?;
        Ok(())
    })
    .expect("pais");
    let j = juntar_grupos(&mut m, &[a, b]);
    assert_eq!(m.modelo().groups[&j.grupo].parent, None);
    assert!(!m.modelo().groups.contains_key(&pa));
    assert!(!m.modelo().groups.contains_key(&pb));
}

#[test]
fn j19_caixa_com_faces_viradas() {
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    let fa: Vec<Id> = faces_do(&m, a).into_iter().collect();
    virar(&mut m, &fa);
    let j = juntar_grupos(&mut m, &[a, b]);
    assert!(perto(j.volume_m3, 0.28, 1e-9));
}

#[test]
fn j20_vazio_dentro_vai_junto() {
    let mut m = ModeloLivre::novo();
    let outer = caixa(&mut m, p(0.0, 0.0, 0.0), [1.0, 1.0, 1.0]);
    let faces_fora = faces_do(&m, outer);
    let antes = ids(&m);
    let d = desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(0.4, 0.4, 0.4),
            p(0.6, 0.4, 0.4),
            p(0.6, 0.6, 0.4),
            p(0.4, 0.6, 0.4),
        ],
        None,
    )
    .expect("vazio");
    puxa(&mut m, d.faces[0], 0.2);
    let vazio: Vec<Id> = ids(&m).difference(&antes).copied().collect();
    // faces do vazio no mesmo grupo, com a frente para dentro do vazio
    m.operar(None, |x| {
        for f in &vazio {
            let face = x.faces.get_mut(f).expect("face do vazio");
            face.group = Some(outer);
            face.reverse();
        }
        Ok(())
    })
    .expect("vazio no grupo");
    let b = caixa(&mut m, p(1.0, 0.0, 0.0), [0.2, 1.0, 1.0]);
    let alvos = [primeira(&faces_fora), primeira(&faces_do(&m, b))];
    let j = juntar_ok(&mut m, &alvos);
    assert!(perto(j.volume_m3, 1.192, 1e-9));
}

#[test]
fn j21_prazo_zero_recusa() {
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    let antes = fotografia(&m);
    let alvos = [primeira(&faces_do(&m, a)), primeira(&faces_do(&m, b))];
    let erro = juntar_direto(&mut m, &alvos, Some(Duration::ZERO)).expect_err("prazo zero");
    assert_eq!(erro, ErroJuntar::Livre(ErroLivre::PrazoEstourado));
    assert_eq!(fotografia(&m), antes);
}

/// Caixa em grupo próprio com furo passante no centro de X e Y (a metade central de cada lado), como na S2 do sorteio.
/// Com 0,2 × 0,2 de lado, o furo é 0,1 × 0,1.
fn caixa_com_furo(m: &mut ModeloLivre, o: DVec3, l: [f64; 3]) -> Id {
    let antes = ids(m);
    let cantos = [
        o,
        o + p(l[0], 0.0, 0.0),
        o + p(l[0], l[1], 0.0),
        o + p(0.0, l[1], 0.0),
    ];
    let d = desenho::desenhar_retangulo(m, None, cantos, None).expect("retângulo da caixa");
    puxa(m, d.faces[0], l[2]);
    let (x0, x1) = (o.x + l[0] / 4.0, o.x + 3.0 * l[0] / 4.0);
    let (y0, y1) = (o.y + l[1] / 4.0, o.y + 3.0 * l[1] / 4.0);
    let z = o.z + l[2];
    let furo = [p(x0, y0, z), p(x1, y0, z), p(x1, y1, z), p(x0, y1, z)];
    let f = desenho::desenhar_retangulo(m, None, furo, None).expect("retângulo do furo");
    puxa(m, f.faces[0], -l[2]);
    agrupa(m, &antes)
}

/// J22 (2E-4c): a face que se toca num canto. A caixa 0,2 × 0,2 × 0,3 em (0,1; 0,2; 0,2) com furo passante central, e a
/// caixa 0,1 × 0,25 × 0,25 em (0,05; 0,35; 0,3): a quina do furo cai na quina da outra caixa. A união não é peça
/// fechada: `SemPecaFechada`, e o modelo fica igual.
#[test]
fn j22_face_que_se_toca_num_canto_recusa_sem_peca_fechada() {
    let mut m = ModeloLivre::novo();
    let a = caixa_com_furo(&mut m, p(0.1, 0.2, 0.2), [0.2, 0.2, 0.3]);
    let b = caixa(&mut m, p(0.05, 0.35, 0.3), [0.1, 0.25, 0.25]);
    let alvos = alvos_dos_grupos(&m, &[a, b]);
    assert_eq!(recusa(&mut m, &alvos), ErroJuntar::SemPecaFechada);
}

/// Os alvos são a primeira face de cada grupo (monta-os antes de emprestar `m` para juntar).
fn alvos_dos_grupos(m: &ModeloLivre, gids: &[Id]) -> Vec<AlvoRef> {
    gids.iter().map(|g| primeira(&faces_do(m, *g))).collect()
}

fn juntar_grupos(m: &mut ModeloLivre, gids: &[Id]) -> Juntado {
    let alvos = alvos_dos_grupos(m, gids);
    juntar_ok(m, &alvos)
}

fn recusa_grupos(m: &mut ModeloLivre, gids: &[Id]) -> ErroJuntar {
    let alvos = alvos_dos_grupos(m, gids);
    recusa(m, &alvos)
}

/// As frases do `Display` são as da tabela do contrato 2E-4 (exatas): a tela mostra por `to_string()`.
#[test]
fn erro_display_tem_as_frases_da_tabela_2e4() {
    let frases = [
        (
            ErroJuntar::MenosDeDuas,
            "Escolha uma face de cada peça: são precisas duas peças ou mais.",
        ),
        (
            ErroJuntar::PecasDemais(81),
            "São 81 peças; o Juntar aceita até 80 de cada vez.",
        ),
        (
            ErroJuntar::Bloqueada,
            "Uma das peças está num grupo bloqueado.",
        ),
        (
            ErroJuntar::PecaAberta,
            "Uma das peças não é fechada: falta uma face, ou ela se toca só por uma linha.",
        ),
        (
            ErroJuntar::LinhaSolta,
            "Há uma linha solta presa a uma das peças. Apague a linha ou complete o desenho antes.",
        ),
        (
            ErroJuntar::NaoEncosta,
            "As peças não se encostam todas. Encoste uma na outra por uma face e tente de novo.",
        ),
        (
            ErroJuntar::SoAresta,
            "Em algum ponto as peças se tocam só por uma aresta, e ali a união não fecharia.",
        ),
        (
            ErroJuntar::SoCanto,
            "Em algum ponto as peças se tocam só por um canto, e ali a união não fecharia.",
        ),
        (
            ErroJuntar::Fresta,
            "Há uma fresta muito fina entre as peças. Encoste ponta com ponta e tente de novo.",
        ),
        (
            ErroJuntar::SemPecaFechada,
            "Não consegui juntar estas peças sem risco de estragar a forma. Mova uma das peças um pouco e tente de novo.",
        ),
        (
            ErroJuntar::DetalheDemais,
            "As peças têm detalhes demais para unir de uma vez. Junte menos peças ou simplifique os furos.",
        ),
    ];
    for (erro, frase) in frases {
        assert_eq!(erro.to_string(), frase);
    }
    // `Livre` leva as frases do `ErroTransformar::Livre` (a mesma porta, o mesmo erro).
    let livre = ErroLivre::PrazoEstourado;
    assert_eq!(
        ErroJuntar::Livre(livre.clone()).to_string(),
        ErroTransformar::Livre(livre).to_string()
    );
    // a frase de PecasDemais diz 80: tem de ser o limite do código
    assert_eq!(MAXIMO_DE_PECAS, 80);
}

/// Chapa 0,6 × 0,5 × 0,02 com cilindro de `lados` lados (raio 0,1, altura 0,3) em cima: a J9 com outro número de lados.
fn chapa_com_cilindro(m: &mut ModeloLivre, lados: usize) -> (Id, Id) {
    let chapa = caixa(m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.02]);
    let antes = ids(m);
    let d = desenho::desenhar_circulo(
        m,
        None,
        p(0.3, 0.25, 0.02),
        DVec3::Z,
        DVec3::X,
        0.1,
        lados,
        None,
    )
    .expect("círculo");
    puxa(m, d.faces[0], 0.3);
    let cilindro = agrupa(m, &antes);
    (chapa, cilindro)
}

#[test]
fn j9_curvas_com_48_96_e_120_lados_dao_ok() {
    for lados in [48usize, 96, 120] {
        let mut m = ModeloLivre::novo();
        let (chapa, cilindro) = chapa_com_cilindro(&mut m, lados);
        let j = juntar_grupos(&mut m, &[chapa, cilindro]);
        // a conta da J9 (24 lados) com o polígono de `lados` lados inscrito no raio 0,1: chapa + prisma de altura 0,3
        let area = lados as f64 / 2.0 * 0.01 * (2.0 * PI / lados as f64).sin();
        let esperado = 0.006 + 0.3 * area;
        assert!(
            perto(j.volume_m3, esperado, 1e-9),
            "{lados} lados: volume {}",
            j.volume_m3
        );
        assert!(perto(volume(&m, j.grupo), esperado, 1e-9));
    }
}

#[test]
fn j9_curva_com_360_lados_junta() {
    let mut m = ModeloLivre::novo();
    let (chapa, cilindro) = chapa_com_cilindro(&mut m, 360);
    let alvos = alvos_dos_grupos(&m, &[chapa, cilindro]);
    let j = juntar_ate_com_a_nova(&mut m, &alvos, Some(Duration::from_secs(20)))
        .expect("com 360 lados a conta nova tinha de unir");
    // a mesma conta do J9 com 48, 96 e 120 lados: chapa + prisma de altura 0,3, polígono de 360 lados inscrito no raio 0,1
    let lados = 360usize;
    let area = lados as f64 / 2.0 * 0.01 * (2.0 * PI / lados as f64).sin();
    let esperado = 0.006 + 0.3 * area;
    assert!(
        perto(j.volume_m3, esperado, 1e-9),
        "360 lados: volume {} (esperado {esperado})",
        j.volume_m3
    );
    assert!(conferir(m.modelo(), &faces_do(&m, j.grupo)).is_ok());
}

/// Só em release: a base de 8 × 0,5 × 0,02 com 79 divisórias em cima (a cada 0,1 a partir de x = 0,05): Ok, 0,633 e
/// menos de 5 s. Molde da T15 de `copiar_material.rs`.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "tempos medidos em release: cargo test --release"
)]
fn tempo_base_com_79_divisorias_dentro_de_5_s() {
    let mut m = ModeloLivre::novo();
    let mut grupos = vec![caixa(&mut m, p(0.0, 0.0, 0.0), [8.0, 0.5, 0.02])];
    for k in 0..79 {
        let x = 0.05 + k as f64 * 0.1;
        grupos.push(caixa(&mut m, p(x, 0.0, 0.02), [0.02, 0.5, 0.7]));
    }
    let alvos = alvos_dos_grupos(&m, &grupos);
    zerar_chamadas_da_nova();
    let inicio = Instant::now();
    let j = juntar_direto(&mut m, &alvos, Some(Duration::from_secs(5))).expect("juntar");
    let gasto = inicio.elapsed();
    eprintln!(
        "tempo: juntar a base com 79 divisórias levou {:.3} s",
        gasto.as_secs_f64()
    );
    assert_eq!(
        chamadas_da_nova(),
        0,
        "a conta de hoje une: a nova não tinha de ser chamada"
    );
    assert!(perto(j.volume_m3, 0.633, 1e-9), "volume {}", j.volume_m3);
    assert!(gasto.as_secs_f64() < 5.0, "juntar levou {gasto:?}");
}

/// Só em release: 80 caixas de 0,1 × 0,2 × 0,3 em fila, x = 0,1 i e y alternando 0 e 0,05: Ok, 0,48.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "tempos medidos em release: cargo test --release"
)]
fn tempo_80_caixas_em_fila_dao_ok() {
    let mut m = ModeloLivre::novo();
    let grupos: Vec<Id> = (0..80)
        .map(|i| {
            let y = if i % 2 == 0 { 0.0 } else { 0.05 };
            caixa(&mut m, p(0.1 * i as f64, y, 0.0), [0.1, 0.2, 0.3])
        })
        .collect();
    let alvos = alvos_dos_grupos(&m, &grupos);
    let inicio = Instant::now();
    let j = juntar_ok(&mut m, &alvos);
    eprintln!(
        "tempo: juntar 80 caixas em fila levou {:.3} s",
        inicio.elapsed().as_secs_f64()
    );
    assert!(perto(j.volume_m3, 0.48, 1e-9), "volume {}", j.volume_m3);
}

/// Pinta as faces do grupo `gid` com o material `cor` (cria o material se não existe).
fn pinta(m: &mut ModeloLivre, gid: Id, cor: &str) {
    let fs: Vec<Id> = faces_do(m, gid).into_iter().collect();
    m.operar(None, |x| {
        x.materials.entry(cor.to_string()).or_default();
        for f in &fs {
            x.faces.get_mut(f).expect("face").material = Some(cor.to_string());
        }
        Ok(())
    })
    .expect("cor");
}

/// Número de arestas macias do grupo `gid`.
fn arestas_macias(m: &ModeloLivre, gid: Id) -> usize {
    m.modelo()
        .edges
        .values()
        .filter(|e| e.group == Some(gid) && e.soft)
        .count()
}

#[test]
fn j23_fresta_com_alinhamento_recusa() {
    // B fica na frente de A a g (m), com as faces alinhadas: a fresta tem de ser achada antes da união
    let configs: [(f64, [f64; 3]); 3] = [
        (0.2, [0.2, 0.5, 0.3]),
        (0.0, [0.2, 0.5, 0.3]),
        (0.0, [0.2, 0.5, 0.7]),
    ];
    for (z, medidas) in configs {
        for g in [1e-6, 5e-6, 1e-5, 2e-5] {
            let mut m = ModeloLivre::novo();
            let a = cabe_em_a(&mut m);
            let b = caixa(&mut m, p(0.6 + g, 0.0, z), medidas);
            let erro = recusa_grupos(&mut m, &[a, b]);
            assert_eq!(
                erro,
                ErroJuntar::Fresta,
                "z {z}, medidas {medidas:?}, g {g}"
            );
        }
    }
}

#[test]
fn j24_degrau_de_um_centesimo_de_milimetro_nao_e_fresta() {
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.6, 0.0, 0.2), [0.2, 0.49999, 0.3]);
    let j = juntar_grupos(&mut m, &[a, b]);
    // o núcleo solda pontos a menos de 0,025 mm: o degrau de 0,01 mm vira uma inclinação de 0,01 mm, e o volume
    // fica entre o da caixa reta (0,21 + 0,2 × 0,49999 × 0,3 = 0,2399994) e o da caixa de 0,5 m (0,24)
    assert!(
        j.volume_m3 >= 0.2399994 - 1e-9 && j.volume_m3 <= 0.24 + 1e-9,
        "volume {}",
        j.volume_m3
    );
}

/// A caixa da J20: caixa de 1 m com vazio de 0,2³ no meio (no mesmo grupo, faces para dentro do vazio), e a vizinha
/// 0,2 × 1 × 1 em (1;0;0). Devolve o modelo, o grupo da caixa, as faces de fora, as faces do vazio e a vizinha.
fn caixa_com_vazio_e_vizinha() -> (ModeloLivre, Id, BTreeSet<Id>, BTreeSet<Id>, Id) {
    let mut m = ModeloLivre::novo();
    let outer = caixa(&mut m, p(0.0, 0.0, 0.0), [1.0, 1.0, 1.0]);
    let fora = faces_do(&m, outer);
    let antes = ids(&m);
    let d = desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            p(0.4, 0.4, 0.4),
            p(0.6, 0.4, 0.4),
            p(0.6, 0.6, 0.4),
            p(0.4, 0.6, 0.4),
        ],
        None,
    )
    .expect("vazio");
    puxa(&mut m, d.faces[0], 0.2);
    let vazio: Vec<Id> = ids(&m).difference(&antes).copied().collect();
    m.operar(None, |x| {
        for f in &vazio {
            let face = x.faces.get_mut(f).expect("face do vazio");
            face.group = Some(outer);
            face.reverse();
        }
        Ok(())
    })
    .expect("vazio no grupo");
    let vizinha = caixa(&mut m, p(1.0, 0.0, 0.0), [0.2, 1.0, 1.0]);
    (m, outer, fora, vazio.into_iter().collect(), vizinha)
}

#[test]
fn j25_vazio_com_todas_as_faces_de_fora_e_do_vazio() {
    let (mut m, outer, fora, vazio, vizinha) = caixa_com_vazio_e_vizinha();
    let mut alvos: Vec<AlvoRef> = faces_do(&m, outer).into_iter().map(AlvoRef::Face).collect();
    assert_eq!(alvos.len(), fora.len() + vazio.len());
    alvos.push(primeira(&faces_do(&m, vizinha)));
    let j = juntar_ok(&mut m, &alvos);
    assert!(perto(j.volume_m3, 1.192, 1e-9), "volume {}", j.volume_m3);
}

#[test]
fn j26_so_a_peca_oca_com_todas_as_faces_recusa() {
    let (mut m, outer, _, _, _) = caixa_com_vazio_e_vizinha();
    let alvos: Vec<AlvoRef> = faces_do(&m, outer).into_iter().map(AlvoRef::Face).collect();
    assert_eq!(recusa(&mut m, &alvos), ErroJuntar::MenosDeDuas);
}

#[test]
fn j27_vazio_com_uma_face_do_vazio_e_da_vizinha() {
    let (mut m, _, _, vazio, vizinha) = caixa_com_vazio_e_vizinha();
    let do_vazio = *vazio.iter().next().expect("face do vazio");
    let alvos = [AlvoRef::Face(do_vazio), primeira(&faces_do(&m, vizinha))];
    let j = juntar_ok(&mut m, &alvos);
    assert!(perto(j.volume_m3, 1.192, 1e-9), "volume {}", j.volume_m3);
}

/// Põe as faces `faces` no grupo `gid`, por `operar`.
fn no_grupo(m: &mut ModeloLivre, faces: &BTreeSet<Id>, gid: Id) {
    m.operar(None, |x| {
        for f in faces {
            x.faces.get_mut(f).expect("face").group = Some(gid);
        }
        Ok(())
    })
    .expect("no grupo");
}

/// J39/J40, tudo no mesmo grupo (o Juntar olha os vazios por grupo): D = 1 m na origem; X = 0,4³ em (0,3; 0,3; 0,3), com
/// o vazio V = 0,2³ em (0,4; 0,4; 0,4) dentro dela; C = 0,2 × 1 × 1 em (1; 0; 0), encostada em D. Devolve as faces de
/// D, X, V e C.
fn d_x_v_c_no_grupo(m: &mut ModeloLivre) -> [BTreeSet<Id>; 4] {
    let gd = caixa(m, p(0.0, 0.0, 0.0), [1.0, 1.0, 1.0]);
    let d = faces_do(m, gd);
    let gx = caixa(m, p(0.3, 0.3, 0.3), [0.4, 0.4, 0.4]);
    let x = faces_do(m, gx);
    // o vazio como o da J20: desenhado solto dentro de X e puxado para dentro, com as faces viradas
    let antes = ids(m);
    let cantos = [
        p(0.4, 0.4, 0.4),
        p(0.6, 0.4, 0.4),
        p(0.6, 0.6, 0.4),
        p(0.4, 0.6, 0.4),
    ];
    let retangulo = desenho::desenhar_retangulo(m, None, cantos, None).expect("vazio");
    puxa(m, retangulo.faces[0], 0.2);
    let v: BTreeSet<Id> = ids(m).difference(&antes).copied().collect();
    let viradas: Vec<Id> = v.iter().copied().collect();
    virar(m, &viradas);
    let gc = caixa(m, p(1.0, 0.0, 0.0), [0.2, 1.0, 1.0]);
    let c = faces_do(m, gc);
    let todas: BTreeSet<Id> = d
        .iter()
        .chain(x.iter())
        .chain(v.iter())
        .chain(c.iter())
        .copied()
        .collect();
    no_grupo(m, &todas, gd);
    [d, x, v, c]
}

/// O contorno (pontos) de cada face de `faces`, para provar depois que ninguém mexeu nela.
fn contornos(m: &ModeloLivre, faces: &BTreeSet<Id>) -> Vec<(Id, Vec<DVec3>)> {
    faces
        .iter()
        .map(|f| (*f, m.modelo().pts(&m.modelo().faces[f].outer)))
        .collect()
}

/// Cada face de `antes` continua no modelo, com o mesmo contorno.
fn ficaram_iguais(m: &ModeloLivre, antes: &[(Id, Vec<DVec3>)]) {
    for (f, pts) in antes {
        let depois = m.modelo().faces.get(f).map(|fc| m.modelo().pts(&fc.outer));
        assert_eq!(depois.as_ref(), Some(pts), "face {f} mudou");
    }
}

#[test]
fn j39_vazio_vai_para_o_dono_de_menor_volume() {
    // X é o dono de menor volume de V; nem X nem V foram escolhidos: o vazio fica como estava
    let mut m = ModeloLivre::novo();
    let [d, x, v, c] = d_x_v_c_no_grupo(&mut m);
    let xv: BTreeSet<Id> = x.union(&v).copied().collect();
    let antes = contornos(&m, &xv);
    let j = juntar_ok(&mut m, &[primeira(&d), primeira(&c)]);
    assert!(perto(j.volume_m3, 1.2, 1e-9), "volume {}", j.volume_m3);
    ficaram_iguais(&m, &antes);
}

#[test]
fn j40_vazio_com_o_dono_escolhido_e_a_caixa_colada() {
    // X e V escolhidos com a caixa Y colada em X: V entra em X; D, que não foi escolhida, fica igual
    let mut m = ModeloLivre::novo();
    let [d, x, v, _c] = d_x_v_c_no_grupo(&mut m);
    let y = caixa_solta(&mut m, p(0.7, 0.3, 0.3), [0.1, 0.4, 0.4]);
    let antes_d = contornos(&m, &d);
    let alvos: Vec<AlvoRef> = x
        .iter()
        .chain(v.iter())
        .chain(y.iter())
        .map(|f| AlvoRef::Face(*f))
        .collect();
    let j = juntar_ok(&mut m, &alvos);
    assert!(perto(j.volume_m3, 0.072, 1e-9), "volume {}", j.volume_m3);
    ficaram_iguais(&m, &antes_d);
}

/// Gira as pontas das faces `faces` em torno do eixo Y que passa por `pivo`, por `operar` (sem fundir vértices).
fn girar_em_y(m: &mut ModeloLivre, faces: &BTreeSet<Id>, pivo: DVec3, angulo: f64) {
    let vertices: BTreeSet<Id> = faces
        .iter()
        .flat_map(|f| {
            m.modelo().faces[f]
                .loops()
                .flatten()
                .copied()
                .collect::<Vec<_>>()
        })
        .collect();
    let (s, c) = angulo.sin_cos();
    m.operar(None, |x| {
        for v in &vertices {
            if let Some(vert) = x.vertices.get_mut(v) {
                let r = vert.p - pivo;
                vert.p = pivo + DVec3::new(r.x * c + r.z * s, r.y, -r.x * s + r.z * c);
            }
        }
        Ok(())
    })
    .expect("girar");
}

#[test]
fn j41_face_inclinada_5_micrometros_e_fresta() {
    // B (0,2 × 0,5 × 0,3 em (0,6; 0; 0,2)) gira em Y por (0,6; 0; 0,35): embaixo a face entra 5 µm em A, em cima sai
    // 5 µm. As duas faces batem na média em zero, mas o canto de cima e o de baixo têm fresta ou sobreposição: é fresta.
    for ordem_trocada in [false, true] {
        let mut m = ModeloLivre::novo();
        let a = cabe_em_a(&mut m);
        let b = caixa(&mut m, p(0.6, 0.0, 0.2), [0.2, 0.5, 0.3]);
        let faces_b = faces_do(&m, b);
        girar_em_y(
            &mut m,
            &faces_b,
            p(0.6, 0.0, 0.35),
            (5e-6_f64 / 0.15).atan(),
        );
        let gids = if ordem_trocada { [b, a] } else { [a, b] };
        let erro = recusa_grupos(&mut m, &gids);
        assert_eq!(erro, ErroJuntar::Fresta, "ordem trocada {ordem_trocada}");
    }
}

#[test]
fn j48_face_inclinada_100_micrometros_nao_e_fresta() {
    // a J41 com 100 µm em vez de 5: a face de B entra 100 µm em A embaixo e sai 100 µm em cima. Passa do limite de
    // 30 µm por canto, então não é fresta: o resultado pode ser Ok conferido ou outro erro, mas não `Fresta`
    for ordem_trocada in [false, true] {
        let mut m = ModeloLivre::novo();
        let a = cabe_em_a(&mut m);
        let b = caixa(&mut m, p(0.6, 0.0, 0.2), [0.2, 0.5, 0.3]);
        let faces_b = faces_do(&m, b);
        girar_em_y(
            &mut m,
            &faces_b,
            p(0.6, 0.0, 0.35),
            (1e-4_f64 / 0.15).atan(),
        );
        let gids = if ordem_trocada { [b, a] } else { [a, b] };
        let alvos = alvos_dos_grupos(&m, &gids);
        let resultado = juntar(&mut m, &alvos, None);
        eprintln!("J48 ordem trocada {ordem_trocada}: {resultado:?}");
        match &resultado {
            Ok(j) => assert!(
                conferir(m.modelo(), &faces_do(&m, j.grupo)).is_ok(),
                "ordem trocada {ordem_trocada}: o Ok não confere"
            ),
            Err(erro) => assert_ne!(erro, &ErroJuntar::Fresta, "ordem trocada {ordem_trocada}"),
        }
    }
}

/// Prisma de base `base` (m, anti-horária vista de cima) e altura `h`, montada à mão, sem grupo: vértices, arestas com
/// `soft` falso e faces viradas para fora. Ids tirados de `n`.
fn prisma_a_mao(x: &mut Model, base: &[DVec3], h: f64, n: &mut u64) {
    let k = base.len();
    let mut baixo: Vec<Id> = Vec::new();
    let mut cima: Vec<Id> = Vec::new();
    for q in base {
        *n += 1;
        x.vertices.insert(*n as Id, Vertex { p: *q, group: None });
        baixo.push(*n as Id);
        *n += 1;
        x.vertices.insert(
            *n as Id,
            Vertex {
                p: *q + DVec3::Z * h,
                group: None,
            },
        );
        cima.push(*n as Id);
    }
    let mut arestas: Vec<(Id, Id)> = Vec::new();
    for i in 0..k {
        let j = (i + 1) % k;
        arestas.push((baixo[i], baixo[j]));
        arestas.push((cima[i], cima[j]));
        arestas.push((baixo[i], cima[i]));
    }
    for (a, b) in arestas {
        *n += 1;
        x.edges.insert(
            *n as Id,
            Edge {
                a,
                b,
                group: None,
                soft: false,
                curve: None,
                hidden: false,
                seam: false,
            },
        );
    }
    let mut faces: Vec<Vec<Id>> = vec![baixo.iter().rev().copied().collect(), cima.clone()];
    for i in 0..k {
        let j = (i + 1) % k;
        faces.push(vec![baixo[i], baixo[j], cima[j], cima[i]]);
    }
    for f in faces {
        *n += 1;
        x.faces.insert(
            *n as Id,
            Face {
                outer: f,
                group: None,
                ..Default::default()
            },
        );
    }
    x.next_id = (*n + 1) as _;
}

#[test]
fn j42_pentagono_colado_na_caixa_nao_tem_aresta_macia() {
    // pentágono (0;0), (0,6;0), (0,6;0,5), (0,3;0,55), (0;0,5), puxado 0,7, com a caixa 0,2 × 0,5 × 0,7 em (0,6;0;0).
    // Nenhuma aresta de origem é macia, e a união não pode criar nenhuma.
    // Volume: pentágono 0,315 m² (fórmula dos cadarços) × 0,7 = 0,2205, mais a caixa 0,07: 0,2905.
    let mut m = ModeloLivre::novo();
    let antes = ids(&m);
    let base = [
        p(0.0, 0.0, 0.0),
        p(0.6, 0.0, 0.0),
        p(0.6, 0.5, 0.0),
        p(0.3, 0.55, 0.0),
        p(0.0, 0.5, 0.0),
    ];
    m.operar(None, |x| {
        let mut n = 1000u64;
        prisma_a_mao(x, &base, 0.7, &mut n);
        Ok(())
    })
    .expect("pentágono");
    let pentagono = agrupa(&mut m, &antes);
    let caixa_b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    let j = juntar_grupos(&mut m, &[pentagono, caixa_b]);
    assert!(perto(j.volume_m3, 0.2905, 1e-9), "volume {}", j.volume_m3);
    assert_eq!(arestas_macias(&m, j.grupo), 0);
}

#[test]
fn j44_vertice_subido_5_micrometros_nao_separa_o_mesmo_plano() {
    // A = 0,6 × 0,5 × 0,7 em (2; 0; 0), com a linha no topo de (2; 0; 0,7) a (2,6; 0,5; 0,7); depois o vértice
    // (2,6; 0,5; 0,7) sobe 5 µm. B = 0,2 × 0,5 × 0,7 em (1,8; 0; 0) encosta em A: Ok, volume 0,28, e a linha continua.
    let mut m = ModeloLivre::novo();
    let a = caixa(&mut m, p(2.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    desenho::desenhar_linha(&mut m, Some(a), p(2.0, 0.0, 0.7), p(2.6, 0.5, 0.7), None)
        .expect("linha no topo");
    let alvo = m
        .modelo()
        .vertices
        .iter()
        .find(|(_, v)| v.p.distance(p(2.6, 0.5, 0.7)) < 1e-9)
        .map(|(id, _)| *id)
        .expect("vértice (2,6; 0,5; 0,7)");
    m.operar(None, |x| {
        x.vertices.get_mut(&alvo).expect("vértice").p.z += 5e-6;
        Ok(())
    })
    .expect("subir o vértice");
    let b = caixa(&mut m, p(1.8, 0.0, 0.0), [0.2, 0.5, 0.7]);
    let j = juntar_grupos(&mut m, &[a, b]);
    assert!(perto(j.volume_m3, 0.28, 1e-5), "volume {}", j.volume_m3);
    let linha = m.modelo().edges.values().any(|e| {
        let (pa, pb) = (m.modelo().p(e.a), m.modelo().p(e.b));
        let alto = p(2.6, 0.5, 0.7 + 5e-6);
        (pa.distance(p(2.0, 0.0, 0.7)) < 1e-9 && pb.distance(alto) < 1e-9)
            || (pb.distance(p(2.0, 0.0, 0.7)) < 1e-9 && pa.distance(alto) < 1e-9)
    });
    assert!(linha, "a linha do topo sumiu na união");
}

#[test]
fn j28_cores_diferentes_dao_dez_faces_sem_aresta_macia() {
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    pinta(&mut m, a, "Vermelha");
    pinta(&mut m, b, "Azul");
    let j = juntar_grupos(&mut m, &[a, b]);
    assert!(perto(j.volume_m3, 0.28, 1e-9));
    // topo, base, frente e fundo divididos em duas faces cada (8), mais as duas pontas
    assert_eq!(j.faces.len(), 10);
    assert_eq!(arestas_macias(&m, j.grupo), 0);
    let frente = j
        .faces
        .iter()
        .copied()
        .find(|f| {
            let face = &m.modelo().faces[f];
            face.material.as_deref() == Some("Vermelha")
                && m.modelo().normal(*f).dot(DVec3::NEG_Y) > 0.999
        })
        .expect("frente vermelha");
    assert_eq!(AlvosLivres::de_modelo(&m).superficie(frente), vec![frente]);
}

#[test]
fn j29_retangulo_desenhado_na_face_continua() {
    retangulo_na_frente(false);
}

#[test]
fn j29_retangulo_desenhado_na_face_com_material_continua() {
    retangulo_na_frente(true);
}

/// A frente de A (0,6 × 0,5 × 0,7) com um retângulo de 0,2 × 0,2 desenhado dentro do grupo, no meio da frente (y = 0).
/// Com `pintada`, a frente e o retângulo levam o mesmo material da tabela. Antes da união: a frente tem 1 furo e há 1
/// face de 0,04. Depois: o retângulo continua com o material de antes, e a frente continua com 1 furo.
fn retangulo_na_frente(pintada: bool) {
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let cantos = [
        p(0.2, 0.0, 0.25),
        p(0.4, 0.0, 0.25),
        p(0.4, 0.0, 0.45),
        p(0.2, 0.0, 0.45),
    ];
    desenho::desenhar_retangulo(&mut m, Some(a), cantos, None).expect("retângulo na frente");
    if pintada {
        pinta(&mut m, a, "Vermelha");
    }
    let cor = if pintada {
        Some("Vermelha".to_string())
    } else {
        None
    };
    let frentes_antes = frentes_com_furo(&m, a).len();
    assert_eq!(frentes_antes, 1, "a frente tem de ter 1 furo");
    let antes_da_uniao = faces_do(&m, a)
        .iter()
        .filter(|f| {
            perto(
                area_pelo_contorno(m.modelo(), &m.modelo().faces[f]),
                0.04,
                1e-9,
            )
        })
        .count();
    assert_eq!(antes_da_uniao, 1, "o retângulo não está na frente");
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    let j = juntar_grupos(&mut m, &[a, b]);
    assert!(perto(j.volume_m3, 0.28, 1e-9), "volume {}", j.volume_m3);
    let do_retangulo: Vec<Id> = j
        .faces
        .iter()
        .copied()
        .filter(|f| {
            perto(
                area_pelo_contorno(m.modelo(), &m.modelo().faces[f]),
                0.04,
                1e-9,
            )
        })
        .collect();
    assert_eq!(
        do_retangulo.len(),
        1,
        "a face do retângulo tem de continuar"
    );
    assert_eq!(m.modelo().faces[&do_retangulo[0]].material, cor);
    let frentes_depois = j
        .faces
        .iter()
        .copied()
        .filter(|f| {
            let face = &m.modelo().faces[f];
            face.holes.len() == 1 && m.modelo().normal(*f).dot(DVec3::NEG_Y) > 0.999
        })
        .count();
    assert_eq!(frentes_depois, 1, "a frente tem de continuar com 1 furo");
    assert_eq!(arestas_macias(&m, j.grupo), 0);
}

/// As faces do grupo com 1 furo e normal para −Y (a frente de uma caixa desenhada como em `cabe_em_a`).
fn frentes_com_furo(m: &ModeloLivre, gid: Id) -> Vec<Id> {
    faces_do(m, gid)
        .into_iter()
        .filter(|f| {
            let face = &m.modelo().faces[f];
            face.holes.len() == 1 && m.modelo().normal(*f).dot(DVec3::NEG_Y) > 0.999
        })
        .collect()
}

#[test]
fn j31_bloqueio_pelo_pai_e_pela_etiqueta() {
    // pai bloqueado
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    m.operar(None, |x| {
        x.group(&[a, b], "Pai".into())?;
        Ok(())
    })
    .expect("pai");
    let pai = m.modelo().groups[&a].parent.expect("pai");
    m.operar(None, |x| {
        x.groups.get_mut(&pai).expect("pai").locked = true;
        Ok(())
    })
    .expect("bloquear o pai");
    assert_eq!(recusa_grupos(&mut m, &[a, b]), ErroJuntar::Bloqueada);

    // etiqueta trancada
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    m.operar(None, |x| {
        x.groups.get_mut(&b).expect("b").tag = Some("Trancada".into());
        x.locked_tags.insert("Trancada".into());
        Ok(())
    })
    .expect("etiqueta trancada");
    assert_eq!(recusa_grupos(&mut m, &[a, b]), ErroJuntar::Bloqueada);
}

/// Próximo id livre: o maior id de qualquer entidade mais um. O contador `next_id` pode estar atrás, e a porta recusa id repetido.
fn proximo_id(x: &mut Model) -> Id {
    let maior = x
        .vertices
        .keys()
        .chain(x.edges.keys())
        .chain(x.faces.keys())
        .chain(x.groups.keys())
        .copied()
        .max()
        .unwrap_or(0);
    let id = x.next_id.max(maior + 1);
    x.next_id = id + 1;
    id
}

/// Um vértice no ponto (0; 0; 0), o que já existe no modelo (é o da peça A).
fn vertice_na_origem(m: &ModeloLivre) -> Id {
    *m.modelo()
        .vertices
        .iter()
        .find(|(_, v)| v.p == DVec3::ZERO)
        .expect("vértice na origem")
        .0
}

/// Um vértice novo, sem grupo, no ponto (0; 0; 0), que não é de nenhuma peça.
fn vertice_novo_na_origem(m: &mut ModeloLivre) -> Id {
    m.operar(None, |x| {
        let id = proximo_id(x);
        x.vertices.insert(
            id,
            Vertex {
                p: DVec3::ZERO,
                group: None,
            },
        );
        Ok(id)
    })
    .expect("vértice novo")
}

/// Uma linha solta do grupo `grupo`, de `ponta` até um vértice novo longe (5; 5; 5 m). Sem face, ela é solta.
fn linha_solta_do_grupo(m: &mut ModeloLivre, grupo: Id, ponta: Id) -> Id {
    m.operar(None, |x| {
        let longe = proximo_id(x);
        x.vertices.insert(
            longe,
            Vertex {
                p: p(5.0, 5.0, 5.0),
                group: None,
            },
        );
        let linha = proximo_id(x);
        x.edges.insert(
            linha,
            Edge {
                a: ponta,
                b: longe,
                group: Some(grupo),
                soft: false,
                curve: None,
                hidden: false,
                seam: false,
            },
        );
        Ok(linha)
    })
    .expect("linha solta")
}

#[test]
fn j35_linha_solta_de_outro_grupo_presa_pela_ponta_recusa() {
    // a linha é do grupo C, que não é peça: o Juntar a vê pela ponta, que está num vértice da peça A
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    let c = caixa(&mut m, p(3.0, 3.0, 3.0), [0.2, 0.2, 0.2]);
    let na_ponta = vertice_na_origem(&m);
    linha_solta_do_grupo(&mut m, c, na_ponta);
    assert_eq!(recusa_grupos(&mut m, &[a, b]), ErroJuntar::LinhaSolta);
}

#[test]
fn j35_linha_com_ponta_em_vertice_proprio_no_mesmo_lugar_nao_recusa() {
    // no mesmo lugar, mas o vértice não é da peça: a linha não é presa, a união sai e a linha continua no modelo
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    let c = caixa(&mut m, p(3.0, 3.0, 3.0), [0.2, 0.2, 0.2]);
    let proprio = vertice_novo_na_origem(&mut m);
    let linha = linha_solta_do_grupo(&mut m, c, proprio);
    juntar_grupos(&mut m, &[a, b]);
    assert!(
        m.modelo().edges.contains_key(&linha),
        "a linha tem de continuar"
    );
}

#[test]
fn j36_ordem_trocada_da_o_mesmo_volume_com_caixas_giradas() {
    // A (3; 6; 7) de (5; 5; 4) e B (5; 2; 7) de (1; 4; 3), em unidades de 0,05 m; o mundo todo gira 28° em torno de Z
    let monta = || {
        let mut m = ModeloLivre::novo();
        let a = caixa(&mut m, p(0.15, 0.30, 0.35), [0.25, 0.25, 0.20]);
        let b = caixa(&mut m, p(0.25, 0.10, 0.35), [0.05, 0.20, 0.15]);
        let alvos: Vec<AlvoRef> = faces_do(&m, a)
            .into_iter()
            .chain(faces_do(&m, b))
            .map(AlvoRef::Face)
            .collect();
        transformar(
            &mut m,
            &alvos,
            DMat4::from_rotation_z(28f64.to_radians()),
            None,
        )
        .expect("girar o mundo");
        (m, a, b)
    };
    let (mut m1, a1, b1) = monta();
    let ab = juntar_grupos(&mut m1, &[a1, b1]);
    let (mut m2, a2, b2) = monta();
    let ba = juntar_grupos(&mut m2, &[b2, a2]);
    assert!(
        (ab.volume_m3 - ba.volume_m3).abs() < 1e-9,
        "A,B {} e B,A {}",
        ab.volume_m3,
        ba.volume_m3
    );
    assert!(
        (ab.volume_m3 - 0.014).abs() < 1e-9,
        "volume {}",
        ab.volume_m3
    );
}

/// Vértices que as faces usam (contorno e furos).
fn vertices_das_faces(m: &ModeloLivre, faces: &BTreeSet<Id>) -> BTreeSet<Id> {
    faces
        .iter()
        .flat_map(|f| {
            m.modelo().faces[f]
                .loops()
                .flatten()
                .copied()
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Retrato do que o Juntar não pode mexer: o `Debug` de cada entidade das listas (ausente vira `None`) e das coleções pequenas.
fn retrato(
    m: &ModeloLivre,
    faces: &BTreeSet<Id>,
    arestas: &BTreeSet<Id>,
    vertices: &BTreeSet<Id>,
    grupos: &BTreeSet<Id>,
) -> Vec<String> {
    let s = m.modelo();
    let mut r = Vec::new();
    r.extend(
        faces
            .iter()
            .map(|f| format!("face {f}: {:?}", s.faces.get(f))),
    );
    r.extend(
        arestas
            .iter()
            .map(|e| format!("aresta {e}: {:?}", s.edges.get(e))),
    );
    r.extend(
        vertices
            .iter()
            .map(|v| format!("vertice {v}: {:?}", s.vertices.get(v))),
    );
    r.extend(
        grupos
            .iter()
            .map(|g| format!("grupo {g}: {:?}", s.groups.get(g))),
    );
    r.push(format!("guias: {:?}", s.guides));
    r.push(format!("instancias: {:?}", s.instances));
    r.push(format!("definicoes: {:?}", s.definitions));
    r.push(format!(
        "etiquetas: {:?} {:?} {:?}",
        s.tags, s.tag_colors, s.locked_tags
    ));
    r.push(format!("materiais: {:?}", s.materials));
    r
}

/// Põe o grupo `de` dentro de `para`: as faces, arestas e pontas dele passam a `para`, e `de` some.
fn junta_no_grupo(m: &mut ModeloLivre, de: Id, para: Id) {
    m.operar(None, |x| {
        for f in x.faces.values_mut().filter(|f| f.group == Some(de)) {
            f.group = Some(para);
        }
        for e in x.edges.values_mut().filter(|e| e.group == Some(de)) {
            e.group = Some(para);
        }
        for v in x.vertices.values_mut().filter(|v| v.group == Some(de)) {
            v.group = Some(para);
        }
        x.groups.remove(&de);
        Ok(())
    })
    .expect("terceira peça no grupo de A");
}

/// J30: o resto do modelo fica igual. A e B se unem (0,28 m³); C é a terceira peça no grupo de A, sem vértice comum;
/// há uma linha solta longe, uma linha-guia, um ponto-guia, uma instância de componente e uma etiqueta oculta.
#[test]
fn j30_o_resto_do_modelo_fica_igual() {
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    let c = caixa(&mut m, p(2.0, 0.0, 0.0), [0.2, 0.2, 0.2]);
    let faces_a = faces_do(&m, a);
    let faces_b = faces_do(&m, b);
    let alvos = [primeira(&faces_a), primeira(&faces_b)];
    junta_no_grupo(&mut m, c, a);
    let inst = caixa(&mut m, p(-1.0, 0.0, 0.0), [0.2, 0.2, 0.2]);
    m.operar(None, |x| {
        x.make_component(&[inst], "Parafuso".to_string())?;
        // o id da instância não entra no `proximo_id`: sobe o contador para passar dela
        let maior_da_instancia = x
            .instances
            .keys()
            .chain(x.definitions.keys())
            .copied()
            .max()
            .unwrap_or(0);
        x.next_id = x.next_id.max(maior_da_instancia + 1);
        let v1 = proximo_id(x);
        x.vertices.insert(
            v1,
            Vertex {
                p: p(-3.0, -3.0, -3.0),
                group: None,
            },
        );
        let v2 = proximo_id(x);
        x.vertices.insert(
            v2,
            Vertex {
                p: p(5.0, 5.0, 5.0),
                group: None,
            },
        );
        let linha = proximo_id(x);
        x.edges.insert(
            linha,
            Edge {
                a: v1,
                b: v2,
                group: None,
                soft: false,
                curve: None,
                hidden: false,
                seam: false,
            },
        );
        let g1 = proximo_id(x);
        x.guides.push(Guide {
            id: g1,
            p: p(1.0, 1.0, 1.0),
            dir: Some(DVec3::X),
        });
        let g2 = proximo_id(x);
        x.guides.push(Guide {
            id: g2,
            p: p(1.0, -1.0, 1.0),
            dir: None,
        });
        x.tags.insert("Oculta".into(), false);
        Ok(())
    })
    .expect("linha, guias, instância e etiqueta");
    let mut faces_uniao = faces_a.clone();
    faces_uniao.extend(faces_b.iter().copied());
    let vertices_uniao = vertices_das_faces(&m, &faces_uniao);
    let arestas_uniao: BTreeSet<Id> = m
        .modelo()
        .edges
        .iter()
        .filter(|(_, e)| vertices_uniao.contains(&e.a) || vertices_uniao.contains(&e.b))
        .map(|(id, _)| *id)
        .collect();
    let fora_f: BTreeSet<Id> = ids(&m).difference(&faces_uniao).copied().collect();
    let fora_e: BTreeSet<Id> = m
        .modelo()
        .edges
        .keys()
        .copied()
        .filter(|e| !arestas_uniao.contains(e))
        .collect();
    let fora_v: BTreeSet<Id> = m
        .modelo()
        .vertices
        .keys()
        .copied()
        .filter(|v| !vertices_uniao.contains(v))
        .collect();
    let fora_g: BTreeSet<Id> = m
        .modelo()
        .groups
        .keys()
        .copied()
        .filter(|g| *g != b)
        .collect();
    let antes = retrato(&m, &fora_f, &fora_e, &fora_v, &fora_g);
    let j = juntar_ok(&mut m, &alvos);
    let depois = retrato(&m, &fora_f, &fora_e, &fora_v, &fora_g);
    assert_eq!(depois, antes, "o Juntar mexeu no resto do modelo");
    assert_eq!(j.sumidas, 0);
    assert!(perto(j.volume_m3, 0.28, 1e-9), "volume {}", j.volume_m3);
    assert!(perto(volume(&m, j.grupo), 0.28, 1e-9));
}

/// J37: normais iguais não são fresta. B (0,2 × 0,2 × (0,3 − 1e-5)) em (0,2; 0,1; 0,4) está dentro de A; o topo de B
/// fica 0,01 mm abaixo do topo de A. Ok, volume 0,21 e uma peça sumida.
#[test]
fn j37_normais_iguais_nao_sao_fresta() {
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.2, 0.1, 0.4), [0.2, 0.2, 0.3 - 1e-5]);
    let j = juntar_grupos(&mut m, &[a, b]);
    assert_eq!(j.sumidas, 1);
    assert!(perto(j.volume_m3, 0.21, 1e-6), "volume {}", j.volume_m3);
}

/// J38: as três caixas do sorteio S3 (semente 0x2e40003, par 10343, unidade 0,05 m). A face se toca num canto e a grade
/// é boa: a união recusa com `SoCanto` (ou `SemPecaFechada`) e o modelo fica igual.
/// Caixas: o = [2,6,0] l = [5,1,4]; o = [-2,6,3] l = [4,3,1]; o = [2,3,3] l = [6,5,1], em cubinhos de 0,05 m.
#[test]
fn j38_tres_caixas_que_se_tocam_num_canto_recusam_e_o_modelo_fica() {
    let mut m = ModeloLivre::novo();
    let a = caixa(&mut m, p(0.10, 0.30, 0.00), [0.25, 0.05, 0.20]);
    let b = caixa(&mut m, p(-0.10, 0.30, 0.15), [0.20, 0.15, 0.05]);
    let c = caixa(&mut m, p(0.10, 0.15, 0.15), [0.30, 0.25, 0.05]);
    let erro = recusa_grupos(&mut m, &[a, b, c]);
    assert!(
        matches!(erro, ErroJuntar::SoCanto | ErroJuntar::SemPecaFechada),
        "erro {erro:?}"
    );
}

/// Carcaça 2 × 0,6 × 2 com bolso aberto em cima: retângulo de 1 × 0,2 no topo em (0,5; 0,2), puxado até 0,02 do fundo.
/// O contrato não diz a área do bolso: x de 0,5 a 1,5 e y de 0,2 a 0,4 é escolha desta prova.
fn carcaca_com_bolso(m: &mut ModeloLivre) -> Id {
    let antes = ids(m);
    let base = [
        p(0.0, 0.0, 0.0),
        p(2.0, 0.0, 0.0),
        p(2.0, 0.6, 0.0),
        p(0.0, 0.6, 0.0),
    ];
    let d = desenho::desenhar_retangulo(m, None, base, None).expect("retângulo da carcaça");
    puxa(m, d.faces[0], 2.0);
    let bolso = [
        p(0.5, 0.2, 2.0),
        p(1.5, 0.2, 2.0),
        p(1.5, 0.4, 2.0),
        p(0.5, 0.4, 2.0),
    ];
    let f = desenho::desenhar_retangulo(m, None, bolso, None).expect("retângulo do bolso");
    puxa(m, f.faces[0], -1.98);
    agrupa(m, &antes)
}

/// J33 (só release): a carcaça e 60 cubos de 0,02 encostados no fundo do bolso (z = 0,02), em grade de 10 × 6 com passo
/// de 0,09 em x e 0,03 em y, sem se tocarem. Ok, sumidas 0, volume 2,00448 (2,004 + 60 × 8e-6), menos de 5 s.
#[test]
#[cfg_attr(debug_assertions, ignore = "tempo: só em release")]
fn j33_carcaca_com_sessenta_cubos_no_fundo_do_bolso() {
    let mut m = ModeloLivre::novo();
    let carcaca = carcaca_com_bolso(&mut m);
    let mut grupos = vec![carcaca];
    for i in 0..10 {
        for k in 0..6 {
            let o = p(0.52 + i as f64 * 0.09, 0.22 + k as f64 * 0.03, 0.02);
            grupos.push(caixa(&mut m, o, [0.02, 0.02, 0.02]));
        }
    }
    let alvos = alvos_dos_grupos(&m, &grupos);
    zerar_chamadas_da_nova();
    let inicio = Instant::now();
    let j = juntar_direto(&mut m, &alvos, Some(Duration::from_secs(5))).expect("juntar");
    let gasto = inicio.elapsed();
    eprintln!(
        "tempo: juntar a carcaça com 60 cubos levou {:.3} s",
        gasto.as_secs_f64()
    );
    assert_eq!(
        chamadas_da_nova(),
        0,
        "a conta de hoje une: a nova não tinha de ser chamada"
    );
    assert_eq!(j.sumidas, 0);
    assert!(perto(j.volume_m3, 2.00448, 1e-9), "volume {}", j.volume_m3);
    assert!(gasto.as_secs_f64() < 5.0, "juntar levou {gasto:?}");
}

/// Caixa de canto mínimo `o` e medidas `l` (m), no grupo `g` (ou solta), montada à mão: 8 vértices, 12 arestas e 6
/// faces, com ids tirados de `n`. Desenhar não serve para 2.000 caixas: custa minutos.
fn cx(x: &mut Model, o: DVec3, l: DVec3, g: Option<Id>, n: &mut u64) {
    let mut nid = || {
        *n += 1;
        *n as Id
    };
    let v: Vec<Id> = (0..8)
        .map(|i| {
            let id = nid();
            let canto = p((i & 1) as f64, ((i >> 1) & 1) as f64, ((i >> 2) & 1) as f64);
            x.vertices.insert(
                id,
                Vertex {
                    p: o + l * canto,
                    group: g,
                },
            );
            id
        })
        .collect();
    for (a, b) in [
        (0, 1),
        (1, 3),
        (3, 2),
        (2, 0),
        (4, 5),
        (5, 7),
        (7, 6),
        (6, 4),
        (0, 4),
        (1, 5),
        (3, 7),
        (2, 6),
    ] {
        let id = nid();
        x.edges.insert(
            id,
            Edge {
                a: v[a],
                b: v[b],
                group: g,
                soft: false,
                curve: None,
                hidden: false,
                seam: false,
            },
        );
    }
    for f in [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ] {
        let id = nid();
        x.faces.insert(
            id,
            Face {
                outer: f.iter().map(|i| v[*i]).collect(),
                group: g,
                ..Default::default()
            },
        );
    }
}

/// J32 (só release): 80 caixas em fila (como a tempo_80) num modelo com 2.000 caixas soltas longe, em fila no
/// y = 20 m. Ok, 0,48, menos de 5 s. Tudo montado numa operação só, por `cx`, antes do cronômetro.
#[test]
#[cfg_attr(debug_assertions, ignore = "tempo: só em release")]
fn j32_oitenta_em_fila_com_duas_mil_soltas_longe() {
    let mut m = ModeloLivre::novo();
    let mut grupos: Vec<Id> = Vec::new();
    m.operar(None, |x| {
        let mut n = 1000u64;
        for i in 0..80 {
            let g: Id = i + 1;
            x.groups.insert(
                g,
                Group {
                    name: "P".into(),
                    ..Default::default()
                },
            );
            let y = if i % 2 == 0 { 0.0 } else { 0.05 };
            cx(
                x,
                p(0.1 * i as f64, y, 0.0),
                p(0.1, 0.2, 0.3),
                Some(g),
                &mut n,
            );
            grupos.push(g);
        }
        for i in 0..2000 {
            cx(
                x,
                p(20.0 + i as f64 * 0.3, 20.0, 0.0),
                p(0.1, 0.1, 0.1),
                None,
                &mut n,
            );
        }
        x.next_id = (n + 1) as _;
        Ok(())
    })
    .expect("80 caixas em fila e 2.000 soltas");
    let alvos = alvos_dos_grupos(&m, &grupos);
    zerar_chamadas_da_nova();
    let inicio = Instant::now();
    let j = juntar_direto(&mut m, &alvos, Some(Duration::from_secs(5))).expect("juntar");
    let gasto = inicio.elapsed();
    eprintln!(
        "tempo: juntar 80 caixas em fila com 2.000 soltas levou {:.3} s",
        gasto.as_secs_f64()
    );
    assert_eq!(
        chamadas_da_nova(),
        0,
        "a conta de hoje une: a nova não tinha de ser chamada"
    );
    assert!(perto(j.volume_m3, 0.48, 1e-9), "volume {}", j.volume_m3);
    assert!(gasto.as_secs_f64() < 5.0, "juntar levou {gasto:?}");
}

/// J34: dois cilindros de 120 lados cruzados. Um em pé (raio 0,1, altura 0,4, em (0,3; 0,25)) e um deitado (eixo X,
/// em y = 0,25 e z = 0,2, de x = 0,1 a 0,5), passando pelo meio do primeiro. Tem de ser Ok conferido pela conta nova
/// (`juntar_ate_com_a_nova`), com o volume entre o do maior cilindro e a soma dos dois.
#[test]
fn j34_dois_cilindros_cruzados_de_120_lados_juntam() {
    let mut m = ModeloLivre::novo();
    let antes = ids(&m);
    let d1 = desenho::desenhar_circulo(
        &mut m,
        None,
        p(0.3, 0.25, 0.0),
        DVec3::Z,
        DVec3::X,
        0.1,
        120,
        None,
    )
    .expect("círculo em pé");
    puxa(&mut m, d1.faces[0], 0.4);
    let em_pe = agrupa(&mut m, &antes);
    let antes = ids(&m);
    let d2 = desenho::desenhar_circulo(
        &mut m,
        None,
        p(0.1, 0.25, 0.2),
        DVec3::X,
        DVec3::Z,
        0.1,
        120,
        None,
    )
    .expect("círculo deitado");
    let f2 = d2.faces[0];
    let passo = if m.modelo().normal(f2).x > 0.0 {
        0.4
    } else {
        -0.4
    };
    puxar(&mut m, f2, passo, None).expect("puxar o deitado");
    let deitado = agrupa(&mut m, &antes);
    let alvos = alvos_dos_grupos(&m, &[em_pe, deitado]);
    let (v_em_pe, v_deitado) = (volume(&m, em_pe), volume(&m, deitado));
    let inicio = Instant::now();
    let j = juntar_ate_com_a_nova(&mut m, &alvos, Some(Duration::from_secs(20)))
        .expect("J34: a conta nova tinha de unir os dois cilindros");
    eprintln!("J34 tempo: {:.3} s", inicio.elapsed().as_secs_f64());
    eprintln!("J34: Ok, volume {}", j.volume_m3);
    assert!(conferir(m.modelo(), &faces_do(&m, j.grupo)).is_ok());
    let (de_um, soma) = (v_em_pe.max(v_deitado), v_em_pe + v_deitado);
    assert!(
        j.volume_m3 >= de_um - 1e-9 && j.volume_m3 <= soma + 1e-9,
        "J34: volume {} fora de [{de_um}, {soma}]",
        j.volume_m3
    );
}

fn novo_id(n: &mut u64) -> Id {
    *n += 1;
    *n as Id
}

fn ponto(x: &mut Model, n: &mut u64, g: Id, q: DVec3) -> Id {
    let id = novo_id(n);
    x.vertices.insert(
        id,
        Vertex {
            p: q,
            group: Some(g),
        },
    );
    id
}

fn aresta(x: &mut Model, n: &mut u64, g: Id, feitas: &mut BTreeSet<(Id, Id)>, a: Id, b: Id) {
    if feitas.insert((a.min(b), a.max(b))) {
        let id = novo_id(n);
        x.edges.insert(
            id,
            Edge {
                a,
                b,
                group: Some(g),
                soft: false,
                curve: None,
                hidden: false,
                seam: false,
            },
        );
    }
}

/// Face com contorno e furos; as arestas de cada laço entram uma vez só (`feitas`).
fn face_com_arestas(
    x: &mut Model,
    n: &mut u64,
    g: Id,
    feitas: &mut BTreeSet<(Id, Id)>,
    outer: Vec<Id>,
    holes: Vec<Vec<Id>>,
) {
    for laco in std::iter::once(&outer).chain(holes.iter()) {
        for k in 0..laco.len() {
            aresta(x, n, g, feitas, laco[k], laco[(k + 1) % laco.len()]);
        }
    }
    let id = novo_id(n);
    x.faces.insert(
        id,
        Face {
            outer,
            holes,
            group: Some(g),
            ..Default::default()
        },
    );
}

/// Chapa de 1 × 1 m e espessura `t` (m), de canto `o`, no grupo `g`, com `por_lado` × `por_lado` furos passantes de raio
/// 0,2 × passo e 24 lados, em grade com passo de 1 / `por_lado` m (com 10: 100 furos de raio 0,02 m, passo 0,1 m).
/// Montada à mão (como `cx`): contorno de cima antihorário, furos de cima horários (`Face`), e 24 faces de parede por
/// furo, com a normal para dentro do furo.
fn chapa_com_cem_furos(x: &mut Model, n: &mut u64, o: DVec3, t: f64, g: Id, por_lado: usize) {
    x.groups.insert(
        g,
        Group {
            name: "P".into(),
            ..Default::default()
        },
    );
    const LADOS: usize = 24;
    let mut feitas = BTreeSet::new();
    let cantos = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    let topo_c: Vec<Id> = cantos
        .iter()
        .map(|(a, b)| ponto(x, n, g, DVec3::new(o.x + a, o.y + b, o.z + t)))
        .collect();
    let base_c: Vec<Id> = cantos
        .iter()
        .map(|(a, b)| ponto(x, n, g, DVec3::new(o.x + a, o.y + b, o.z)))
        .collect();
    let mut furos_topo: Vec<Vec<Id>> = Vec::new();
    let mut furos_base: Vec<Vec<Id>> = Vec::new();
    let mut paredes: Vec<Vec<Id>> = Vec::new();
    // com 10 por lado: passo 0,1 m e raio 0,02 m; a conta é a mesma que a de antes (0,05 + 0,1 × i, raio 0,02)
    let passo = 1.0 / por_lado as f64;
    let raio = 0.2 / por_lado as f64;
    for i in 0..por_lado {
        for j in 0..por_lado {
            let cx = o.x + passo / 2.0 + passo * i as f64;
            let cy = o.y + passo / 2.0 + passo * j as f64;
            let mut cima = Vec::new();
            let mut baixo = Vec::new();
            for k in 0..LADOS {
                let a = std::f64::consts::TAU * k as f64 / LADOS as f64;
                let (x0, y0) = (cx + raio * a.cos(), cy + raio * a.sin());
                cima.push(ponto(x, n, g, DVec3::new(x0, y0, o.z + t)));
                baixo.push(ponto(x, n, g, DVec3::new(x0, y0, o.z)));
            }
            // contorno de cima em sentido horário (k decrescente); o de baixo, antihorário
            furos_topo.push((0..LADOS).map(|k| cima[(LADOS - k) % LADOS]).collect());
            furos_base.push(baixo.clone());
            for k in 0..LADOS {
                let jp = (LADOS - k) % LADOS;
                let jq = (LADOS - (k + 1) % LADOS) % LADOS;
                paredes.push(vec![baixo[jp], baixo[jq], cima[jq], cima[jp]]);
            }
        }
    }
    face_com_arestas(x, n, g, &mut feitas, topo_c.clone(), furos_topo);
    let base_ext = vec![base_c[0], base_c[3], base_c[2], base_c[1]];
    face_com_arestas(x, n, g, &mut feitas, base_ext, furos_base);
    for k in 0..4 {
        let (p1, q1) = (k, (k + 1) % 4);
        let parede = vec![base_c[p1], base_c[q1], topo_c[q1], topo_c[p1]];
        face_com_arestas(x, n, g, &mut feitas, parede, Vec::new());
    }
    for parede in paredes {
        face_com_arestas(x, n, g, &mut feitas, parede, Vec::new());
    }
}

/// As duas chapas da J45 (e da J49, com mais furos por lado): a de baixo (z de 0 a 0,02 m) e a de cima, encostada na face
/// grande, com os mesmos furos.
fn duas_chapas_com_furos(por_lado: usize) -> (ModeloLivre, Vec<Id>) {
    let mut m = ModeloLivre::novo();
    m.operar(None, |x| {
        let mut n = 1000u64;
        chapa_com_cem_furos(x, &mut n, p(0.0, 0.0, 0.0), 0.02, 1, por_lado);
        chapa_com_cem_furos(x, &mut n, p(0.0, 0.0, 0.02), 0.02, 2, por_lado);
        x.next_id = (n + 1) as _;
        Ok(())
    })
    .expect("duas chapas com 100 furos");
    (m, vec![1, 2])
}

/// J45 (só release): duas chapas de 1 × 1 × 0,02 m encostadas pela face grande, cada uma com 100 furos passantes. Com
/// 5 s: Ok conferido, ou `PrazoEstourado`, em menos de 6 s. Com a conta nova, as chapas de 100 furos juntam; em máquina
/// lenta, a recusa certa é a do prazo. Com 50 ms: `PrazoEstourado` em menos de 1 s.
#[test]
#[cfg_attr(debug_assertions, ignore = "tempo: só em release")]
fn j45_duas_chapas_com_cem_furos_dentro_do_prazo() {
    let (mut m, grupos) = duas_chapas_com_furos(10);
    for g in &grupos {
        assert!(
            conferir(m.modelo(), &faces_do(&m, *g)).is_ok(),
            "a chapa {g} sozinha não é peça fechada"
        );
    }
    let alvos = alvos_dos_grupos(&m, &grupos);
    let inicio = Instant::now();
    let resultado = juntar_direto(&mut m, &alvos, Some(Duration::from_secs(5)));
    let gasto = inicio.elapsed();
    eprintln!("J45 tempo com 5 s: {:.3} s", gasto.as_secs_f64());
    match &resultado {
        Ok(j) => {
            eprintln!("J45: Ok, volume {}", j.volume_m3);
            assert!(conferir(m.modelo(), &faces_do(&m, j.grupo)).is_ok());
        }
        Err(erro) => {
            eprintln!("J45: erro {erro:?}");
            assert_eq!(
                erro,
                &ErroJuntar::Livre(ErroLivre::PrazoEstourado),
                "com 5 s o erro tem de ser o prazo"
            );
        }
    }
    assert!(gasto.as_secs_f64() < 6.0, "juntar levou {gasto:?}");

    let (mut m, grupos) = duas_chapas_com_furos(10);
    let alvos = alvos_dos_grupos(&m, &grupos);
    let inicio = Instant::now();
    let erro = match juntar_direto(&mut m, &alvos, Some(Duration::from_millis(50))) {
        Err(erro) => erro,
        Ok(_) => panic!("com 50 ms tinha de estourar"),
    };
    let gasto = inicio.elapsed();
    eprintln!("J45 tempo com 50 ms: {:.3} s", gasto.as_secs_f64());
    assert_eq!(erro, ErroJuntar::Livre(ErroLivre::PrazoEstourado));
    assert!(gasto.as_secs_f64() < 1.0, "estourou em {gasto:?}");
}

/// J49 (só release): a J45 com 20 × 20 furos por chapa (400 no total). Com 50 ms, `PrazoEstourado` em menos de 1 s:
/// o prazo tem de cortar a conta da fresta, que olha muitos pares de faces.
#[test]
#[cfg_attr(debug_assertions, ignore = "tempo: só em release")]
fn j49_prazo_corta_a_fresta_com_400_furos() {
    let (mut m, grupos) = duas_chapas_com_furos(20);
    let alvos = alvos_dos_grupos(&m, &grupos);
    let inicio = Instant::now();
    let erro = match juntar_direto(&mut m, &alvos, Some(Duration::from_millis(50))) {
        Err(erro) => erro,
        Ok(_) => panic!("com 50 ms tinha de estourar"),
    };
    let gasto = inicio.elapsed();
    eprintln!("J49 tempo com 50 ms: {:.3} s", gasto.as_secs_f64());
    assert_eq!(erro, ErroJuntar::Livre(ErroLivre::PrazoEstourado));
    assert!(gasto.as_secs_f64() < 1.0, "estourou em {gasto:?}");
}

#[test]
fn j46_cilindros_empilhados_tem_24_arestas_macias() {
    // As verticais de dois cilindros empilhados são emendadas: a marca macia tem de sobreviver à emenda.
    let mut m = ModeloLivre::novo();
    let antes = ids(&m);
    let d = desenho::desenhar_circulo(
        &mut m,
        None,
        p(0.3, 0.25, 0.0),
        DVec3::Z,
        DVec3::X,
        0.1,
        24,
        None,
    )
    .expect("círculo de baixo");
    puxa(&mut m, d.faces[0], 0.3);
    let baixo = agrupa(&mut m, &antes);
    let antes = ids(&m);
    let d = desenho::desenhar_circulo(
        &mut m,
        None,
        p(0.3, 0.25, 0.3),
        DVec3::Z,
        DVec3::X,
        0.1,
        24,
        None,
    )
    .expect("círculo de cima");
    puxa(&mut m, d.faces[0], 0.2);
    let cima = agrupa(&mut m, &antes);
    let j = juntar_grupos(&mut m, &[baixo, cima]);
    assert_eq!(j.faces.len(), 26);
    assert_eq!(arestas_macias(&m, j.grupo), 24);
}

#[test]
fn j47_canto_vivo_sobre_linha_do_cilindro_tem_11_arestas_macias() {
    // O canto vivo da caixa cai sobre a linha do cilindro: só as 11 arestas que não tocam a face x = 0,6 são macias.
    let mut m = ModeloLivre::novo();
    let a = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let antes = ids(&m);
    let d = desenho::desenhar_circulo(
        &mut m,
        None,
        p(0.6, 0.25, 0.0),
        DVec3::Z,
        DVec3::X,
        0.1,
        24,
        None,
    )
    .expect("círculo");
    puxa(&mut m, d.faces[0], 0.7);
    let cilindro = agrupa(&mut m, &antes);
    let j = juntar_grupos(&mut m, &[a, cilindro]);
    assert_eq!(arestas_macias(&m, j.grupo), 11);
}

#[test]
fn j50_pecas_de_cima_iguais_dao_o_pai_p_com_subgrupo() {
    // P tem A e o subgrupo G2 (com B e C, C longe): A e B se juntam, o resultado fica em P, e P segue com C
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    let c = caixa(&mut m, p(2.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let mut pai = 0;
    m.operar(None, |x| {
        let g2 = x.group(&[b, c], "G2".into())?;
        pai = x.group(&[a, g2], "P".into())?;
        Ok(())
    })
    .expect("pai com subgrupo");
    let j = juntar_grupos(&mut m, &[a, b]);
    assert_eq!(m.modelo().groups[&j.grupo].parent, Some(pai));
    assert!(
        m.modelo().groups.contains_key(&pai),
        "P não some: ainda tem C"
    );
}

#[test]
fn j51_peca_direta_de_p_com_filho_de_p_da_o_pai_p() {
    // P tem o filho A e, direto, a geometria de B (encostada em A): o resultado fica em P
    let mut m = ModeloLivre::novo();
    let a = cabe_em_a(&mut m);
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    let fb: Vec<Id> = faces_do(&m, b).into_iter().collect();
    let mut pai = 0;
    m.operar(None, |x| {
        pai = x.group(&[a], "P".into())?;
        for f in x.faces.values_mut() {
            if f.group == Some(b) {
                f.group = Some(pai);
            }
        }
        for e in x.edges.values_mut() {
            if e.group == Some(b) {
                e.group = Some(pai);
            }
        }
        for v in x.vertices.values_mut() {
            if v.group == Some(b) {
                v.group = Some(pai);
            }
        }
        x.groups.remove(&b);
        Ok(())
    })
    .expect("peça direta em P");
    let mut alvos = alvos_dos_grupos(&m, &[a]);
    alvos.push(AlvoRef::Face(fb[0]));
    let j = juntar_ok(&mut m, &alvos);
    assert_eq!(m.modelo().groups[&j.grupo].parent, Some(pai));
}

/// Põe o conteúdo direto do grupo `tmp` (faces, arestas e pontas) no grupo `g`, sem grupo filho, e tira `tmp`.
fn direto_em_grupo(m: &mut ModeloLivre, tmp: Id, g: Id) {
    m.operar(None, |r| {
        for f in r.faces.values_mut() {
            if f.group == Some(tmp) {
                f.group = Some(g);
            }
        }
        for e in r.edges.values_mut() {
            if e.group == Some(tmp) {
                e.group = Some(g);
            }
        }
        for v in r.vertices.values_mut() {
            if v.group == Some(tmp) {
                v.group = Some(g);
            }
        }
        r.groups.remove(&tmp);
        Ok(())
    })
    .expect("geometria direta");
}

#[test]
fn j52_duas_pecas_diretas_de_p_e_um_filho_longe_dao_pai_p() {
    // A e B são geometria direta de P (grupo P, sem grupo filho) e encostadas; C é grupo filho de P, longe
    let mut m = ModeloLivre::novo();
    let a = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    let c = caixa(&mut m, p(3.0, 0.0, 0.0), [0.2, 0.5, 0.7]);
    let (fa, fb) = (faces_do(&m, a), faces_do(&m, b));
    let alvos = [primeira(&fa), primeira(&fb)];
    direto_em_grupo(&mut m, b, a);
    m.operar(None, |x| {
        x.groups.get_mut(&c).expect("c").parent = Some(a);
        Ok(())
    })
    .expect("C filho de P");
    let j = juntar_ok(&mut m, &alvos);
    let md = m.modelo();
    assert_eq!(
        md.groups[&j.grupo].parent,
        Some(a),
        "o pai do resultado é P"
    );
    assert!(md.groups.contains_key(&a), "P não some");
    assert_eq!(md.groups[&c].parent, Some(a), "o filho C segue em P");
}
