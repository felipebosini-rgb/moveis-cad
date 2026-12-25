//! Transformar (etapa 2D, parte B): as provas B13 do briefing, a campanha contra o conferidor independente (prova 16) e
//! os tempos (em release). Cada teste diz de qual prova é. Os números são os do briefing, com a conta à mão.

#[path = "comum/conferidor.rs"]
mod conferidor;

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use glam::{DMat4, DVec3};
use modelo_livre::alvos::AlvoRef;
use modelo_livre::desenho;
use modelo_livre::puxar::puxar;
use modelo_livre::transformar::{ErroTransformar, previa, transformar};
use modelo_livre::{ErroLivre, ModeloLivre, caixa_em_mm, de_geometria};
use sketchcraft::csg;
use sketchcraft::geom;
use sketchcraft::model::{Face, Id, Model};

fn p(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn perto(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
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

/// Caixa (metros) num grupo próprio, pela porta, como `tests/puxar.rs`. Devolve o id do grupo.
fn caixa_em(m: &mut ModeloLivre, x: f64, y: f64, z: f64, w: f64, d: f64, h: f64) -> Id {
    let polys = csg::prism(&rect(x, y, w, d, z), p(0.0, 0.0, h), None);
    m.operar(None, |m| csg::to_group(m, &polys, "c"))
        .expect("a caixa entra")
}

/// A caixa do programa, 600 x 560 x 720 mm, com canto na origem (`caixa_em_mm`).
fn caixa_do_programa() -> ModeloLivre {
    let geo = caixa_em_mm([600.0, 560.0, 720.0]).expect("a caixa do programa");
    de_geometria(&geo).expect("abre").0
}

/// A face cujo centro está mais perto de `c`.
fn face_em(m: &ModeloLivre, c: DVec3) -> Id {
    let modelo: &Model = m.modelo();
    *modelo
        .faces
        .keys()
        .min_by(|a, b| {
            modelo
                .center(**a)
                .distance(c)
                .total_cmp(&modelo.center(**b).distance(c))
        })
        .expect("uma face")
}

/// O vértice mais perto de `q`.
fn vertice_em(m: &ModeloLivre, q: DVec3) -> Id {
    *m.modelo()
        .vertices
        .iter()
        .min_by(|a, b| a.1.p.distance(q).total_cmp(&b.1.p.distance(q)))
        .expect("um vértice")
        .0
}

/// A aresta cujas pontas estão em `a` e `b` (qualquer ordem).
fn aresta_entre(m: &ModeloLivre, a: DVec3, b: DVec3) -> Id {
    let modelo = m.modelo();
    *modelo
        .edges
        .iter()
        .find(|(_, e)| {
            let (pa, pb) = (modelo.p(e.a), modelo.p(e.b));
            (pa.distance(a) < 1e-9 && pb.distance(b) < 1e-9)
                || (pa.distance(b) < 1e-9 && pb.distance(a) < 1e-9)
        })
        .expect("a aresta existe")
        .0
}

/// As faces com centro em x maior que `x_min` (a caixa da direita, numa cena de duas caixas).
fn faces_com_x_maior_que(m: &ModeloLivre, x_min: f64) -> Vec<AlvoRef> {
    m.modelo()
        .faces
        .keys()
        .filter(|f| m.modelo().center(**f).x > x_min)
        .map(|f| AlvoRef::Face(*f))
        .collect()
}

/// Uma foto do modelo inteiro (para provar que nada mudou).
fn foto(m: &ModeloLivre) -> String {
    serde_json::to_string(m.modelo()).expect("grava")
}

/// (vértices, arestas, faces).
fn contagem(m: &ModeloLivre) -> (usize, usize, usize) {
    let md = m.modelo();
    (md.vertices.len(), md.edges.len(), md.faces.len())
}

/// Volume com sinal de todo o modelo (soma dos tetraedros dos triângulos, normais para fora).
fn volume(m: &ModeloLivre) -> f64 {
    let md = m.modelo();
    let mut total = 0.0;
    for face in md.faces.values() {
        let ext = md.pts(&face.outer);
        let furos: Vec<Vec<DVec3>> = face.holes.iter().map(|h| md.pts(h)).collect();
        let n = geom::newell(&ext);
        if n == DVec3::ZERO {
            continue;
        }
        for t in geom::triangulate(&ext, &furos, n) {
            total += t[0].dot(t[1].cross(t[2])) / 6.0;
        }
    }
    total
}

/// Área (m²) de uma face: contorno menos furos, pela normal de Newell.
fn area_da_face(m: &ModeloLivre, f: Id) -> f64 {
    let md = m.modelo();
    let face = &md.faces[&f];
    let ext = geom::area(&md.pts(&face.outer));
    let furos: f64 = face.holes.iter().map(|h| geom::area(&md.pts(h))).sum();
    ext - furos
}

/// Nenhuma aresta aberta: o modelo continua fechado.
fn fechado(m: &ModeloLivre) -> bool {
    m.modelo().open_edges_by_group().values().all(|n| *n == 0)
}

/// Translação em metros.
fn trans(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(p(x, y, z))
}

/// Giro em torno de um eixo que passa por `c`.
fn girar_em(c: DVec3, eixo: DVec3, angulo: f64) -> DMat4 {
    DMat4::from_translation(c) * DMat4::from_axis_angle(eixo, angulo) * DMat4::from_translation(-c)
}

/// Escala por `fator` em torno de `c`.
fn escalar_em(c: DVec3, fator: DVec3) -> DMat4 {
    DMat4::from_translation(c) * DMat4::from_scale(fator) * DMat4::from_translation(-c)
}

/// A escolha de uma face (um alvo).
fn alvo_face(f: Id) -> Vec<AlvoRef> {
    vec![AlvoRef::Face(f)]
}

/// Todas as faces do modelo, como alvos.
fn todas_as_faces(m: &ModeloLivre) -> Vec<AlvoRef> {
    m.modelo().faces.keys().map(|f| AlvoRef::Face(*f)).collect()
}

/// Grupo de uma face.
fn grupo_de(m: &ModeloLivre, f: Id) -> Option<Id> {
    m.modelo().faces[&f].group
}

// --------------------------------------------------------------------------------------------- B13 provas 1 a 6

#[test]
fn b13_1_topo_mais_100_em_z_anda_inteiro() {
    // prova 1: topo +100 em Z: 8/12/6, volume 0,6·0,56·0,82 = 0,275520, sólido, mesmos ids, separadas 0
    let mut m = caixa_do_programa();
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let ids_antes: BTreeSet<Id> = m.modelo().vertices.keys().copied().collect();
    let r = transformar(&mut m, &alvo_face(topo), trans(0.0, 0.0, 0.1), None).expect("aceita");
    assert!(r.mudou);
    assert_eq!(r.separadas, 0);
    assert_eq!(contagem(&m), (8, 12, 6));
    assert!(perto(volume(&m), 0.275520, 1e-9), "volume {}", volume(&m));
    assert!(fechado(&m));
    let ids_depois: BTreeSet<Id> = m.modelo().vertices.keys().copied().collect();
    assert_eq!(ids_antes, ids_depois);
}

#[test]
fn b13_2_canto_do_topo_e_topo_girado_dobram_e_fecham() {
    // prova 2: um canto do topo +100 em Z: o topo dobra em dois; topo girado 20° em Z pelo centro: os quatro lados dobram
    let mut m = caixa_do_programa();
    let v = vertice_em(&m, p(0.6, 0.56, 0.72));
    let r = transformar(&mut m, &[AlvoRef::Vertice(v)], trans(0.0, 0.0, 0.1), None)
        .expect("o canto sobe");
    assert_eq!((r.dobradas, contagem(&m)), (1, (8, 13, 7)));
    assert!(fechado(&m) && perto(volume(&m), 0.253120, 1e-6));

    let mut m = caixa_do_programa();
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let r = transformar(
        &mut m,
        &alvo_face(topo),
        girar_em(p(0.3, 0.28, 0.72), DVec3::Z, 20f64.to_radians()),
        None,
    )
    .expect("o topo gira");
    assert_eq!((r.dobradas, contagem(&m)), (4, (8, 16, 10)));
    assert!(fechado(&m) && perto(volume(&m), 0.251832, 1e-6));
}

#[test]
fn b13_3_topo_inclinado_pelo_cosseno_08_seno_06_aceito() {
    // prova 3: giro em torno da aresta de trás do topo (y = 0,56, z = 0,72), cos 0,8 e seno 0,6 no sentido que leva a
    // aresta da frente para (y; z) = (0,112; 1,056). Volume 0,6 · 0,45696 = 0,274176.
    let mut m = caixa_do_programa();
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    // seno -0,6 em torno de X é o sentido que leva a frente para z = 1,056
    let ang = (-0.6f64).atan2(0.8);
    let pivo = p(0.0, 0.56, 0.72);
    let r = transformar(
        &mut m,
        &alvo_face(topo),
        girar_em(pivo, DVec3::X, ang),
        None,
    )
    .expect("aceita");
    assert_eq!(r.separadas, 0);
    assert_eq!(contagem(&m), (8, 12, 6));
    assert!(perto(volume(&m), 0.274176, 1e-6), "volume {}", volume(&m));
    let frente = vertice_em(&m, p(0.0, 0.0, 0.72));
    let q = m.modelo().p(frente);
    assert!(perto(q.y, 0.112, 1e-9) && perto(q.z, 1.056, 1e-9), "{q:?}");
}

#[test]
fn b13_4_aresta_de_cima_da_frente() {
    // prova 4: +200 em Y: aceito, volume 0,198720. Mesma aresta +100 em X: as duas laterais dobram, volume 0,241920.
    let mut m = caixa_do_programa();
    let a = aresta_entre(&m, p(0.0, 0.0, 0.72), p(0.6, 0.0, 0.72));
    let r = transformar(&mut m, &[AlvoRef::Aresta(a)], trans(0.0, 0.2, 0.0), None);
    assert!(r.is_ok(), "{r:?}");
    assert!(perto(volume(&m), 0.198720, 1e-6), "volume {}", volume(&m));
    let mut m2 = caixa_do_programa();
    let a2 = aresta_entre(&m2, p(0.0, 0.0, 0.72), p(0.6, 0.0, 0.72));
    let r2 = transformar(&mut m2, &[AlvoRef::Aresta(a2)], trans(0.1, 0.0, 0.0), None)
        .expect("a aresta anda ao longo dela");
    assert_eq!((r2.dobradas, contagem(&m2)), (2, (8, 14, 8)));
    assert!(fechado(&m2) && perto(volume(&m2), 0.241920, 1e-6));
}

#[test]
fn b13_4_dobra_da_aresta_da_frente_sobre_o_topo() {
    // a aresta da frente do topo leva a (y; z) = (−0,28; −0,36): o topo volta sobre a frente, as duas faces ficam
    // uma sobre a outra (um par de faces esticadas com aresta comum). B7: Encosta, e nada muda.
    let mut m = caixa_do_programa();
    let aresta = aresta_entre(&m, p(0.0, 0.0, 0.72), p(0.6, 0.0, 0.72));
    let antes = foto(&m);
    let r = transformar(
        &mut m,
        &[AlvoRef::Aresta(aresta)],
        trans(0.0, -0.28, -1.08),
        None,
    );
    assert_eq!(r, Err(ErroTransformar::Encosta));
    assert_eq!(foto(&m), antes, "nada muda");
}

#[test]
fn b13_5_espelho_da_caixa_inteira_e_espelho_parcial() {
    // prova 5: espelho da caixa inteira (escala -1 em X pelo centro): 8/12/6, volume +0,241920 (normais para fora).
    // Espelho só do topo: EspelhoParcial.
    let espelho = escalar_em(p(0.3, 0.0, 0.0), p(-1.0, 1.0, 1.0));
    let mut m = caixa_do_programa();
    let todas = todas_as_faces(&m);
    transformar(&mut m, &todas, espelho, None).expect("espelho da caixa inteira");
    assert_eq!(contagem(&m), (8, 12, 6));
    assert!(perto(volume(&m), 0.241920, 1e-9), "volume {}", volume(&m));
    assert!(fechado(&m));
    let mut m2 = caixa_do_programa();
    let antes = foto(&m2);
    let topo = face_em(&m2, p(0.3, 0.28, 0.72));
    let r = transformar(&mut m2, &alvo_face(topo), espelho, None);
    assert_eq!(r, Err(ErroTransformar::EspelhoParcial));
    assert_eq!(foto(&m2), antes);
}

#[test]
fn b13_6_canto_5_micrometros_fora_do_plano_continua_fora() {
    // prova 6: caixa com um canto 5 µm fora do plano, inteira +1 m em X: 8/12/6, o canto continua 5 µm fora
    let mut m = caixa_do_programa();
    let v = vertice_em(&m, p(0.0, 0.0, 0.0));
    m.operar(None, |m| {
        if let Some(vt) = m.vertices.get_mut(&v) {
            vt.p.z += 5e-6;
        }
        Ok(())
    })
    .expect("o canto sai do plano");
    let z_antes = m.modelo().p(v).z;
    let todas = todas_as_faces(&m);
    transformar(&mut m, &todas, trans(1.0, 0.0, 0.0), None).expect("anda inteira");
    assert_eq!(contagem(&m), (8, 12, 6));
    let z_depois = m.modelo().p(v).z;
    assert!(perto(z_depois, z_antes, 1e-12), "{z_antes} -> {z_depois}");
    assert!(perto(m.modelo().p(v).x, 1.0, 1e-12));
}

// ------------------------------------------------------------------------------------------- B13 provas 7 a 11

/// A caixa do programa com um retângulo de 100 x 100 mm no topo (x 50 a 150, y 50 a 150). Devolve a face de dentro.
fn caixa_com_retangulo_no_topo() -> (ModeloLivre, Id) {
    let mut m = caixa_do_programa();
    let z = 0.72;
    let grupo = grupo_de(&m, face_em(&m, p(0.3, 0.28, z)));
    desenho::desenhar_retangulo(&mut m, grupo, rect(0.05, 0.05, 0.1, 0.1, z), None)
        .expect("o retângulo entra");
    let dentro = face_em(&m, p(0.1, 0.1, z));
    (m, dentro)
}

#[test]
fn b13_7_retangulo_no_topo_com_furo() {
    // prova 7: +100 em X: 12 vértices, o anel com área 0,336 − 0,01, sólido. +450, +500, +600: Encosta.
    // −50 em Z: EntortaComFuro. Girado 30° no plano pelo centro: aceito, o anel com a mesma área.
    let area_do_anel = 0.336 - 0.01;
    let (mut m, dentro) = caixa_com_retangulo_no_topo();
    transformar(&mut m, &alvo_face(dentro), trans(0.1, 0.0, 0.0), None).expect("+100 em X");
    assert_eq!(contagem(&m).0, 12);
    assert!(fechado(&m));
    let anel = face_em(&m, p(0.3, 0.28, 0.72));
    assert!(
        perto(area_da_face(&m, anel), area_do_anel, 1e-9),
        "anel {}",
        area_da_face(&m, anel)
    );
    for dx in [0.45, 0.5, 0.6] {
        let (mut mm, f) = caixa_com_retangulo_no_topo();
        let antes = foto(&mm);
        let r = transformar(&mut mm, &alvo_face(f), trans(dx, 0.0, 0.0), None);
        assert_eq!(r, Err(ErroTransformar::Encosta), "dx {dx}");
        assert_eq!(foto(&mm), antes);
    }
    let (mut mm, f) = caixa_com_retangulo_no_topo();
    let antes = foto(&mm);
    let r = transformar(&mut mm, &alvo_face(f), trans(0.0, 0.0, -0.05), None);
    assert_eq!(r, Err(ErroTransformar::EntortaComFuro));
    assert_eq!(foto(&mm), antes);
    let (mut g, f) = caixa_com_retangulo_no_topo();
    transformar(
        &mut g,
        &alvo_face(f),
        girar_em(p(0.1, 0.1, 0.72), DVec3::Z, 30f64.to_radians()),
        None,
    )
    .expect("girado 30° no plano");
    let anel = face_em(&g, p(0.3, 0.28, 0.72));
    assert!(perto(area_da_face(&g, anel), area_do_anel, 1e-9));
    assert!(fechado(&g));
}

#[test]
fn b13_8_aresta_que_some_colapsa() {
    // prova 8: uma ponta do topo levada sobre a outra ponta da mesma aresta: Colapsa. A 5 µm dela: Colapsa.
    let mut m = caixa_do_programa();
    let a = vertice_em(&m, p(0.0, 0.0, 0.72));
    let antes = foto(&m);
    let r = transformar(&mut m, &[AlvoRef::Vertice(a)], trans(0.6, 0.0, 0.0), None);
    assert_eq!(r, Err(ErroTransformar::Colapsa));
    assert_eq!(foto(&m), antes);
    let r2 = transformar(
        &mut m,
        &[AlvoRef::Vertice(a)],
        trans(0.6 - 5e-6, 0.0, 0.0),
        None,
    );
    assert_eq!(r2, Err(ErroTransformar::Colapsa));
    assert_eq!(foto(&m), antes);
}

/// Perfil em L: a seção XZ é um L (vertical 0,3 x 0,6 com horizontal 0,3 x 0,3) extrudado 0,3 em Y: volume 0,081.
fn perfil_em_l() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    let perfil = [
        p(0.0, 0.0, 0.0),
        p(0.6, 0.0, 0.0),
        p(0.6, 0.0, 0.3),
        p(0.3, 0.0, 0.3),
        p(0.3, 0.0, 0.6),
        p(0.0, 0.0, 0.6),
    ];
    let polys = csg::prism(&perfil, p(0.0, 0.3, 0.0), None);
    m.operar(None, |m| csg::to_group(m, &polys, "l"))
        .expect("o L entra");
    m
}

#[test]
fn b13_9_peca_em_l_topo_alto() {
    // prova 9: topo alto −200 aceito (0,063); −400 aceito (0,045, o degrau troca de lado); −300 Colapsa; −900 Encosta
    let base = perfil_em_l();
    assert!(
        perto(volume(&base), 0.081, 1e-9),
        "volume L {}",
        volume(&base)
    );
    let alto = |m: &ModeloLivre| face_em(m, p(0.15, 0.15, 0.6));
    let mut m200 = perfil_em_l();
    let f = alto(&m200);
    transformar(&mut m200, &alvo_face(f), trans(0.0, 0.0, -0.2), None).expect("−200");
    assert!(perto(volume(&m200), 0.063, 1e-6), "−200: {}", volume(&m200));
    let mut m400 = perfil_em_l();
    let f = alto(&m400);
    transformar(&mut m400, &alvo_face(f), trans(0.0, 0.0, -0.4), None).expect("−400");
    assert!(perto(volume(&m400), 0.045, 1e-6), "−400: {}", volume(&m400));
    let mut m300 = perfil_em_l();
    let f = alto(&m300);
    let antes = foto(&m300);
    let r = transformar(&mut m300, &alvo_face(f), trans(0.0, 0.0, -0.3), None);
    assert_eq!(r, Err(ErroTransformar::Colapsa));
    assert_eq!(foto(&m300), antes);
    let mut m900 = perfil_em_l();
    let f = alto(&m900);
    let antes = foto(&m900);
    let r = transformar(&mut m900, &alvo_face(f), trans(0.0, 0.0, -0.9), None);
    assert_eq!(r, Err(ErroTransformar::Encosta));
    assert_eq!(foto(&m900), antes);
}

/// Duas caixas de 300 mm no mesmo grupo: a primeira em x 0 a 0,3, a segunda em x 0,4 a 0,7, com a segunda deslocada
/// em (y; z) por (`dy`; `dz`) metros.
fn duas_caixas_no_grupo(m: &mut ModeloLivre, dy: f64, dz: f64) -> Id {
    let mut polys = csg::prism(&rect(0.0, 0.0, 0.3, 0.3, 0.0), p(0.0, 0.0, 0.3), None);
    polys.extend(csg::prism(
        &rect(0.4, dy, 0.3, 0.3, dz),
        p(0.0, 0.0, 0.3),
        None,
    ));
    m.operar(None, |m| csg::to_group(m, &polys, "d"))
        .expect("as duas caixas entram")
}

#[test]
fn b13_9_peca_do_avesso_com_outra_peca_positiva() {
    // B8 é por peça: a caixa de 300 com o tampo levado −900 em Z fica do avesso (volume −0,054), mas a caixa de 600 ao
    // lado, positiva (0,216), mantém o volume total positivo. A porta só veria o total; o B8 tem de recusar.
    let mut m = ModeloLivre::novo();
    caixa_em(&mut m, 1.0, 0.0, 0.0, 0.6, 0.6, 0.6);
    caixa_em(&mut m, 0.0, 0.0, 0.0, 0.3, 0.3, 0.3);
    let topo = face_em(&m, p(0.15, 0.15, 0.3));
    let antes = foto(&m);
    let r = transformar(&mut m, &alvo_face(topo), trans(0.0, 0.0, -0.9), None);
    assert_eq!(r, Err(ErroTransformar::Avesso));
    assert_eq!(foto(&m), antes, "nada muda");
}

#[test]
fn b13_10_segunda_caixa_inteira_e_so_a_face() {
    // prova 10: a segunda caixa inteira: −99 fica no grupo; −100 vira grupo próprio (separadas 1); −150 idem.
    // Só a face esquerda: −99 aceita; −100 e −150 Encosta; desalinhada 50 mm, face −150: Encosta.
    for (dx, separadas) in [(-0.099, 0), (-0.1, 1), (-0.15, 1)] {
        let mut m = ModeloLivre::novo();
        duas_caixas_no_grupo(&mut m, 0.0, 0.0);
        let segunda = faces_com_x_maior_que(&m, 0.35);
        let r = transformar(&mut m, &segunda, trans(dx, 0.0, 0.0), None).expect("inteira aceita");
        assert_eq!(r.separadas, separadas, "dx {dx}");
        assert_eq!(contagem(&m).2, 12);
        assert!(fechado(&m));
        if separadas == 1 {
            let grupos: BTreeSet<Option<Id>> = m.modelo().faces.values().map(|f| f.group).collect();
            assert_eq!(grupos.len(), 2, "as duas peças em grupos diferentes");
            assert!(perto(volume(&m), 0.054, 1e-6), "volume {}", volume(&m));
        }
    }
    for (dx, erro) in [
        (-0.1, Some(ErroTransformar::Encosta)),
        (-0.15, Some(ErroTransformar::Encosta)),
        (-0.099, None),
    ] {
        let mut m = ModeloLivre::novo();
        duas_caixas_no_grupo(&mut m, 0.0, 0.0);
        let esquerda = face_em(&m, p(0.4, 0.15, 0.15));
        let antes = foto(&m);
        let r = transformar(&mut m, &alvo_face(esquerda), trans(dx, 0.0, 0.0), None);
        match erro {
            None => assert!(r.is_ok(), "dx {dx}: {r:?}"),
            Some(e) => {
                assert_eq!(r, Err(e), "dx {dx}");
                assert_eq!(foto(&m), antes);
            }
        }
    }
    let mut m = ModeloLivre::novo();
    duas_caixas_no_grupo(&mut m, 0.05, 0.05);
    let esquerda = face_em(&m, p(0.4, 0.2, 0.2));
    let antes = foto(&m);
    let r = transformar(&mut m, &alvo_face(esquerda), trans(-0.15, 0.0, 0.0), None);
    assert_eq!(r, Err(ErroTransformar::Encosta));
    assert_eq!(foto(&m), antes);
}

#[test]
fn b13_11_grupos_nao_se_enxergam_e_caixa_solta_vira_peca() {
    // prova 11: (a) a segunda caixa já em outro grupo, inteira −150: aceito, separadas 0 (grupos não se enxergam).
    // (b) caixa solta movida até encostar em outra solta: vai para grupo "Peça".
    // (c) caixa copiada no mesmo grupo e movida até encostar: o grupo novo tem o nome, a etiqueta e o pai da origem.
    let mut m = ModeloLivre::novo();
    caixa_em(&mut m, 0.0, 0.0, 0.0, 0.3, 0.3, 0.3);
    let gb = caixa_em(&mut m, 0.4, 0.0, 0.0, 0.3, 0.3, 0.3);
    let segunda: Vec<AlvoRef> = m
        .modelo()
        .faces
        .iter()
        .filter(|(_, f)| f.group == Some(gb))
        .map(|(id, _)| AlvoRef::Face(*id))
        .collect();
    let r = transformar(&mut m, &segunda, trans(-0.15, 0.0, 0.0), None).expect("aceita");
    assert_eq!(r.separadas, 0);

    // (b) soltas
    let mut s = ModeloLivre::novo();
    desenho::desenhar_retangulo(&mut s, None, rect(0.0, 0.0, 0.3, 0.3, 0.0), None)
        .expect("a primeira");
    let alvo_0 = face_em(&s, p(0.15, 0.15, 0.0));
    puxar(&mut s, alvo_0, 0.3, None).expect("puxa a primeira");
    desenho::desenhar_retangulo(&mut s, None, rect(0.5, 0.0, 0.3, 0.3, 0.0), None)
        .expect("a segunda");
    let alvo_1 = face_em(&s, p(0.65, 0.15, 0.0));
    puxar(&mut s, alvo_1, 0.3, None).expect("puxa a segunda");
    let solta: Vec<AlvoRef> = s
        .modelo()
        .faces
        .iter()
        .filter(|(id, _)| s.modelo().center(**id).x > 0.45)
        .map(|(id, _)| AlvoRef::Face(*id))
        .collect();
    let r =
        transformar(&mut s, &solta, trans(-0.2, 0.0, 0.0), None).expect("encosta na outra solta");
    assert_eq!(r.separadas, 1);
    assert!(s.modelo().groups.values().any(|g| g.name == "Peça"));

    // (c) grupo com nome, etiqueta e pai; a cópia (segunda caixa) sai com os mesmos dados
    let mut c = ModeloLivre::novo();
    let pai = caixa_em(&mut c, 2.0, 0.0, 0.0, 0.1, 0.1, 0.1);
    let mut polys = csg::prism(&rect(0.0, 0.0, 0.3, 0.3, 0.0), p(0.0, 0.0, 0.3), None);
    polys.extend(csg::prism(
        &rect(0.4, 0.0, 0.3, 0.3, 0.0),
        p(0.0, 0.0, 0.3),
        None,
    ));
    let d = c
        .operar(None, |m| csg::to_group(m, &polys, "copia"))
        .expect("duas caixas no mesmo grupo");
    c.operar(None, |m| {
        if let Some(g) = m.groups.get_mut(&d) {
            g.tag = Some("etiqueta".to_string());
            g.parent = Some(pai);
        }
        Ok(())
    })
    .expect("etiqueta e pai");
    let segunda: Vec<AlvoRef> = faces_com_x_maior_que(&c, 0.35);
    let r = transformar(&mut c, &segunda, trans(-0.1, 0.0, 0.0), None).expect("separa");
    assert_eq!(r.separadas, 1);
    let novo = c
        .modelo()
        .groups
        .iter()
        .find(|(id, g)| **id != d && **id != pai && g.name == "copia")
        .map(|(_, g)| g.clone())
        .expect("o grupo novo");
    assert_eq!(novo.tag.as_deref(), Some("etiqueta"));
    assert_eq!(novo.parent, Some(pai));
    assert!(novo.axes.is_none());
}

#[test]
fn b13_12_puxar_depois_da_separacao() {
    // prova 12: depois da prova 10 (−100), puxar o topo de cada uma +50 funciona; volume total 0,0315 · 2
    let mut m = ModeloLivre::novo();
    duas_caixas_no_grupo(&mut m, 0.0, 0.0);
    let segunda = faces_com_x_maior_que(&m, 0.35);
    let r = transformar(&mut m, &segunda, trans(-0.1, 0.0, 0.0), None).expect("separa");
    assert_eq!(r.separadas, 1);
    let topo1 = face_em(&m, p(0.15, 0.15, 0.3));
    let topo2 = face_em(&m, p(0.45, 0.15, 0.3));
    puxar(&mut m, topo1, 0.05, None).expect("puxa a primeira");
    puxar(&mut m, topo2, 0.05, None).expect("puxa a segunda");
    assert!(perto(volume(&m), 0.063, 1e-6), "volume {}", volume(&m));
}

#[test]
fn b13_13_linha_solta_no_topo_anda_com_a_face() {
    // prova 13: linha no topo, da borda (0,3; 0) ao meio (0,3; 0,2). Topo +100 em X: anda. +100 em Z: z = 0,820.
    // Face da direita +100 em X (o topo estica): LinhaSolta.
    let mut m = caixa_do_programa();
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let grupo = grupo_de(&m, topo);
    desenho::desenhar_linha(&mut m, grupo, p(0.3, 0.0, 0.72), p(0.3, 0.2, 0.72), None)
        .expect("a linha");
    let mut x = m.clone();
    transformar(&mut x, &alvo_face(topo), trans(0.1, 0.0, 0.0), None).expect("anda com o topo");
    let tem = |md: &Model, x: f64, y: f64, z: f64| {
        md.vertices
            .values()
            .any(|v| perto(v.p.x, x, 1e-9) && perto(v.p.y, y, 1e-9) && perto(v.p.z, z, 1e-9))
    };
    assert!(tem(x.modelo(), 0.4, 0.0, 0.72) && tem(x.modelo(), 0.4, 0.2, 0.72));
    let mut z = m.clone();
    transformar(&mut z, &alvo_face(topo), trans(0.0, 0.0, 0.1), None).expect("sobe com o topo");
    assert!(tem(z.modelo(), 0.3, 0.0, 0.82) && tem(z.modelo(), 0.3, 0.2, 0.82));
    let direita = face_em(&m, p(0.6, 0.28, 0.36));
    let r = transformar(&mut m, &alvo_face(direita), trans(0.1, 0.0, 0.0), None);
    assert_eq!(r, Err(ErroTransformar::LinhaSolta));
}

#[test]
fn b13_14_escala_2_e_circulo_perde_ou_mantem_curva() {
    // prova 14: escala 2 em X pelo canto da origem: 1200 x 560 x 720, volume 0,483840. Círculo de 24 lados no topo:
    // escala só em X pelo centro: perde curve; escala uniforme: mantém.
    let mut m = caixa_do_programa();
    let todas = todas_as_faces(&m);
    transformar(&mut m, &todas, DMat4::from_scale(p(2.0, 1.0, 1.0)), None).expect("escala 2");
    assert!(perto(volume(&m), 0.483840, 1e-6), "volume {}", volume(&m));

    let centro = p(0.3, 0.28, 0.72);
    let base = {
        let mut c = caixa_do_programa();
        let topo = face_em(&c, centro);
        let grupo = grupo_de(&c, topo);
        desenho::desenhar_circulo(&mut c, grupo, centro, DVec3::Z, DVec3::X, 0.1, 24, None)
            .expect("o círculo");
        c
    };
    let disco = face_em(&base, centro);
    let com_curva = base
        .modelo()
        .edges
        .values()
        .filter(|e| e.curve.is_some())
        .count();
    assert!(com_curva > 0, "o círculo tem curva");
    let mut so_x = base.clone();
    transformar(
        &mut so_x,
        &alvo_face(disco),
        escalar_em(centro, p(2.0, 1.0, 1.0)),
        None,
    )
    .expect("escala só em X");
    let mut uni = base.clone();
    transformar(
        &mut uni,
        &alvo_face(disco),
        escalar_em(centro, p(0.5, 0.5, 0.5)),
        None,
    )
    .expect("escala uniforme");
    let curvas_so_x = so_x
        .modelo()
        .edges
        .values()
        .filter(|e| e.curve.is_some())
        .count();
    let curvas_uni = uni
        .modelo()
        .edges
        .values()
        .filter(|e| e.curve.is_some())
        .count();
    assert_eq!(curvas_so_x, 0, "escala só em X: perde curve");
    assert_eq!(curvas_uni, com_curva, "escala uniforme: mantém curve");
}

#[test]
fn b13_15_matrizes_prazo_grupo_bloqueado_e_dois_grupos() {
    // prova 15: NaN, escala 0 e escala 1e7: MatrizInvalida. Identidade: mudou false. Prazo vencido: PrazoEstourado.
    // Grupo bloqueado: a frase do grupo. Alvos em dois grupos, um com operação que encosta: Encosta e nada muda.
    let mut m = caixa_do_programa();
    let todas = todas_as_faces(&m);
    let antes = foto(&m);
    for mat in [
        DMat4::from_scale(p(f64::NAN, 1.0, 1.0)),
        DMat4::from_scale(p(0.0, 1.0, 1.0)),
        DMat4::from_scale(p(1e7, 1e7, 1e7)),
    ] {
        assert_eq!(
            transformar(&mut m, &todas, mat, None),
            Err(ErroTransformar::MatrizInvalida)
        );
        assert_eq!(foto(&m), antes);
    }
    let r = transformar(&mut m, &todas, DMat4::IDENTITY, None).expect("identidade");
    assert!(!r.mudou);
    assert_eq!(foto(&m), antes);
    let r = transformar(&mut m, &todas, trans(0.1, 0.0, 0.0), Some(Duration::ZERO));
    assert_eq!(r, Err(ErroTransformar::Livre(ErroLivre::PrazoEstourado)));
    assert_eq!(foto(&m), antes);
    let g = grupo_de(&m, *m.modelo().faces.keys().next().expect("uma face"));
    m.operar(None, |m| {
        if let Some(grupo) = g.and_then(|g| m.groups.get_mut(&g)) {
            grupo.locked = true;
        }
        Ok(())
    })
    .expect("bloqueia");
    let r = transformar(&mut m, &todas, trans(0.1, 0.0, 0.0), None);
    assert!(
        matches!(r, Err(ErroTransformar::Livre(ErroLivre::Inconsistente(_)))),
        "{r:?}"
    );

    // dois grupos: a caixa A (longe) inteira e a face esquerda da B, que encosta na primeira caixa de B
    let mut d = duas_caixas_em_grupos();
    let ga = caixa_em(&mut d, 1.0, 0.0, 0.0, 0.3, 0.3, 0.3);
    let antes_d = foto(&d);
    let faces_a: Vec<AlvoRef> = d
        .modelo()
        .faces
        .iter()
        .filter(|(_, f)| f.group == Some(ga))
        .map(|(id, _)| AlvoRef::Face(*id))
        .collect();
    let mut alvos = faces_a;
    alvos.push(AlvoRef::Face(face_em(&d, p(0.4, 0.15, 0.15))));
    let r = transformar(&mut d, &alvos, trans(-0.1, 0.0, 0.0), None);
    assert_eq!(r, Err(ErroTransformar::Encosta));
    assert_eq!(foto(&d), antes_d);
}

/// Duas caixas de 300 mm no mesmo grupo (a primeira em x 0 a 0,3; a segunda em x 0,4 a 0,7).
fn duas_caixas_em_grupos() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    duas_caixas_no_grupo(&mut m, 0.0, 0.0);
    m
}

// ------------------------------------------------------------------------------------------------- B13 prova 17

/// Caixa do programa com duas linhas no topo (x = 0,12 e x = 0,36, de y = 0 a 0,56) e a faixa do meio puxada 80.
fn perfil_em_t() -> ModeloLivre {
    perfil_em_t_sobre(caixa_do_programa())
}

/// O mesmo T sobre uma caixa desenhada (retângulo e Puxar): o topo dela fica em 0,7199999999999999 e as linhas em 0,72,
/// como na tela. É esse último bit que faz a triangulação do núcleo passar uma diagonal rente aos degraus.
fn perfil_em_t_desenhado() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    caixa_desenhada(&mut m, p(0.0, 0.0, 0.0), 0.6, 0.56, 0.72);
    perfil_em_t_sobre(m)
}

fn perfil_em_t_sobre(mut m: ModeloLivre) -> ModeloLivre {
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let grupo = grupo_de(&m, topo);
    desenho::desenhar_linha(&mut m, grupo, p(0.12, 0.0, 0.72), p(0.12, 0.56, 0.72), None)
        .expect("linha 1");
    desenho::desenhar_linha(&mut m, grupo, p(0.36, 0.0, 0.72), p(0.36, 0.56, 0.72), None)
        .expect("linha 2");
    let meio = face_em(&m, p(0.24, 0.28, 0.72));
    puxar(&mut m, meio, 0.08, None).expect("a faixa do meio sobe 80");
    m
}

#[test]
fn b13_17_perfil_em_t() {
    // prova 17: perfil em T: 16/24/10, sólido, volume 0,252672. Aceitos: esquerda −100 em X (0,292992) e +50 (0,232512),
    // direita +100 (0,292992), base −100 em Z (0,286272), frente −100 em Y (0,297792).
    let base = perfil_em_t();
    assert_eq!(contagem(&base), (16, 24, 10));
    assert!(fechado(&base));
    assert!(
        perto(volume(&base), 0.252672, 1e-6),
        "volume {}",
        volume(&base)
    );
    let casos: [(DVec3, DMat4, f64); 5] = [
        (p(0.0, 0.28, 0.36), trans(-0.1, 0.0, 0.0), 0.292992),
        (p(0.0, 0.28, 0.36), trans(0.05, 0.0, 0.0), 0.232512),
        (p(0.6, 0.28, 0.36), trans(0.1, 0.0, 0.0), 0.292992),
        (p(0.3, 0.28, 0.0), trans(0.0, 0.0, -0.1), 0.286272),
        (p(0.3, 0.0, 0.36), trans(0.0, -0.1, 0.0), 0.297792),
    ];
    for (centro, t, v) in casos {
        let mut m = perfil_em_t();
        let f = face_em(&m, centro);
        let r = transformar(&mut m, &alvo_face(f), t, None);
        assert!(r.is_ok(), "{centro:?}: {r:?}");
        assert!(
            perto(volume(&m), v, 1e-6),
            "{centro:?}: volume {} esperado {v}",
            volume(&m)
        );
    }
}

// ------------------------------------------------------------------------------------------------- B13 prova 18

/// Caixa de 300 mm solta (grupo `None`), pelo desenho e o puxar; sem o tampo se `tampa` for falso.
fn caixa_300_solta(m: &mut ModeloLivre, x: f64, tampa: bool) {
    desenho::desenhar_retangulo(m, None, rect(x, 0.0, 0.3, 0.3, 0.0), None)
        .expect("o retângulo entra");
    let base = face_em(m, p(x + 0.15, 0.15, 0.0));
    // o sinal segue a normal do retângulo: a caixa sobe (z de 0 a 0,3) qualquer que seja o lado que ele olha
    let sinal = if m.modelo().normal(base).z < 0.0 {
        -1.0
    } else {
        1.0
    };
    puxar(m, base, 0.3 * sinal, None).expect("a caixa sobe");
    if !tampa {
        let topo = face_em(m, p(x + 0.15, 0.15, 0.3));
        desenho::apagar(m, &[AlvoRef::Face(topo)], None).expect("tira a tampa");
    }
}

/// Depois da prova 18 (−100 em X da segunda caixa): a segunda está num grupo só dela, e o puxar +20 funciona na
/// frente das duas. Devolve o grupo da segunda.
fn conferir_caixas_separadas(m: &mut ModeloLivre) -> Option<Id> {
    let frente1 = face_em(m, p(0.15, 0.0, 0.15));
    let frente2 = face_em(m, p(0.45, 0.0, 0.15));
    let g1 = grupo_de(m, frente1);
    let g2 = grupo_de(m, frente2);
    assert!(g2.is_some() && g1 != g2, "a segunda em grupo próprio");
    puxar(m, frente1, 0.02, None).expect("puxar funciona na frente da primeira");
    let frente2 = face_em(m, p(0.45, 0.0, 0.15));
    puxar(m, frente2, 0.02, None).expect("puxar funciona na frente da segunda");
    g2
}

#[test]
fn b13_18_caixas_soltas_com_linhas_e_sem_tampa() {
    // prova 18, três versões da segunda caixa inteira −100 em X: aceitas, separadas 1, e a linha com a peça.
    // 1) sem a tampa (aberta, mas com volume: é peça cheia); 2) com a linha da borda ao meio do topo;
    // 3) com a linha no meio do topo, sem tocar a borda.
    // Além disso, a sem tampa pousada em cima da primeira (−400 em X, +300 em Z) é aceita.
    let mut m = ModeloLivre::novo();
    caixa_300_solta(&mut m, 0.0, true);
    caixa_300_solta(&mut m, 0.4, false);
    let segunda = faces_com_x_maior_que(&m, 0.35);
    let r =
        transformar(&mut m, &segunda, trans(-0.1, 0.0, 0.0), None).expect("sem a tampa: aceita");
    assert_eq!(r.separadas, 1, "sem a tampa");
    conferir_caixas_separadas(&mut m);

    let mut m = ModeloLivre::novo();
    caixa_300_solta(&mut m, 0.0, true);
    caixa_300_solta(&mut m, 0.4, true);
    desenho::desenhar_linha(&mut m, None, p(0.55, 0.0, 0.3), p(0.55, 0.15, 0.3), None)
        .expect("a linha");
    let segunda = faces_com_x_maior_que(&m, 0.35);
    let r = transformar(&mut m, &segunda, trans(-0.1, 0.0, 0.0), None)
        .expect("linha da borda ao meio: aceita");
    assert_eq!(r.separadas, 1, "linha da borda ao meio");
    let g2 = conferir_caixas_separadas(&mut m);
    let linha = aresta_entre(&m, p(0.45, 0.0, 0.3), p(0.45, 0.15, 0.3));
    assert_eq!(m.modelo().edges[&linha].group, g2, "a linha foi com a peça");

    let mut m = ModeloLivre::novo();
    caixa_300_solta(&mut m, 0.0, true);
    caixa_300_solta(&mut m, 0.4, true);
    desenho::desenhar_linha(&mut m, None, p(0.5, 0.1, 0.3), p(0.6, 0.2, 0.3), None)
        .expect("a linha");
    let segunda = faces_com_x_maior_que(&m, 0.35);
    let r =
        transformar(&mut m, &segunda, trans(-0.1, 0.0, 0.0), None).expect("linha no meio: aceita");
    assert_eq!(r.separadas, 1, "linha no meio");
    let g2 = conferir_caixas_separadas(&mut m);
    let linha = aresta_entre(&m, p(0.4, 0.1, 0.3), p(0.5, 0.2, 0.3));
    assert_eq!(m.modelo().edges[&linha].group, g2, "a linha foi com a peça");

    let mut m = ModeloLivre::novo();
    caixa_300_solta(&mut m, 0.0, true);
    caixa_300_solta(&mut m, 0.4, false);
    let segunda = faces_com_x_maior_que(&m, 0.35);
    let r = transformar(&mut m, &segunda, trans(-0.4, 0.0, 0.3), None)
        .expect("pousada em cima: aceita");
    assert_eq!(r.separadas, 1, "pousada em cima");
}

#[test]
fn b13_18_grupo_novo_nao_copia_os_eixos() {
    // a peça separada ganha grupo sem eixos, mesmo que o grupo de origem tenha eixos (B9: `axes: None`)
    let mut m = ModeloLivre::novo();
    let g = duas_caixas_no_grupo(&mut m, 0.0, 0.0);
    m.operar(None, |md| {
        if let Some(grupo) = md.groups.get_mut(&g) {
            grupo.axes = Some([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
        }
        Ok(())
    })
    .expect("os eixos entram");
    let segunda = faces_com_x_maior_que(&m, 0.35);
    let r = transformar(&mut m, &segunda, trans(-0.1, 0.0, 0.0), None).expect("aceita");
    assert_eq!(r.separadas, 1);
    let novo = grupo_de(&m, face_em(&m, p(0.45, 0.15, 0.0))).expect("a segunda tem grupo");
    assert_ne!(novo, g, "grupo próprio");
    assert!(
        m.modelo().groups[&novo].axes.is_none(),
        "o grupo novo não tem eixos"
    );
    assert!(
        m.modelo().groups[&g].axes.is_some(),
        "o grupo de origem mantém os eixos"
    );
}

// ------------------------------------------------------------------------------------------------- B13 prova 16

/// Gerador LCG (semente fixa), como na sonda.
struct Lcg(u64);

impl Lcg {
    fn prox(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 11
    }

    fn n(&mut self, k: u64) -> u64 {
        self.prox() % k
    }

    fn entre(&mut self, a: i64, b: i64) -> i64 {
        a + (self.prox() % ((b - a + 1) as u64)) as i64
    }
}

/// As peças do modelo (por vértices comuns) e quais são fechadas (cada aresta é lado de exatamente duas faces).
fn pecas_do(md: &Model) -> (BTreeMap<Id, usize>, BTreeSet<usize>) {
    let ids: Vec<Id> = md.faces.keys().copied().collect();
    let mut pai: Vec<usize> = (0..ids.len()).collect();
    fn raiz(pai: &mut [usize], mut x: usize) -> usize {
        while pai[x] != x {
            pai[x] = pai[pai[x]];
            x = pai[x];
        }
        x
    }
    let mut dono: BTreeMap<Id, usize> = BTreeMap::new();
    for (i, f) in ids.iter().enumerate() {
        for v in md.faces[f].loops().flatten() {
            match dono.get(v) {
                Some(&j) => {
                    let (a, b) = (raiz(&mut pai, i), raiz(&mut pai, j));
                    pai[a] = b;
                }
                None => {
                    dono.insert(*v, i);
                }
            }
        }
    }
    let mut peca_de: BTreeMap<Id, usize> = BTreeMap::new();
    for (i, f) in ids.iter().enumerate() {
        peca_de.insert(*f, raiz(&mut pai, i));
    }
    let mut usos: BTreeMap<(usize, Id, Id), usize> = BTreeMap::new();
    for (f, face) in &md.faces {
        for laco in face.loops() {
            for k in 0..laco.len() {
                let (a, b) = (laco[k], laco[(k + 1) % laco.len()]);
                *usos.entry((peca_de[f], a.min(b), a.max(b))).or_default() += 1;
            }
        }
    }
    let mut fechadas = BTreeSet::new();
    for peca in peca_de.values().copied().collect::<BTreeSet<usize>>() {
        if usos
            .iter()
            .filter(|((q, _, _), _)| *q == peca)
            .all(|(_, n)| *n == 2)
        {
            fechadas.insert(peca);
        }
    }
    (peca_de, fechadas)
}

/// Metros para micrômetros inteiros.
fn um(q: DVec3) -> [i64; 3] {
    [
        (q.x * 1e6).round() as i64,
        (q.y * 1e6).round() as i64,
        (q.z * 1e6).round() as i64,
    ]
}

/// Uma face convertida para o conferidor: contorno e furos em µm, triângulos em µm, e as áreas (m²) do polígono e
/// da soma dos triângulos.
struct FaceEmUm {
    ids: Vec<Vec<Id>>,
    ext: Vec<[i64; 3]>,
    furos: Vec<Vec<[i64; 3]>>,
    tris: Vec<[[i64; 3]; 3]>,
    area_poligono: f64,
    area_triangulos: f64,
}

/// Cada face de `md` (na ordem do mapa), com as posições de `pos`, triangulada por `geom::triangulate`.
fn faces_em_um(md: &Model, pos: &dyn Fn(Id) -> DVec3) -> Vec<FaceEmUm> {
    md.faces
        .values()
        .map(|face| {
            let ext: Vec<DVec3> = face.outer.iter().map(|v| pos(*v)).collect();
            let furos: Vec<Vec<DVec3>> = face
                .holes
                .iter()
                .map(|h| h.iter().map(|v| pos(*v)).collect())
                .collect();
            let n = geom::newell(&ext);
            let tris = geom::triangulate(&ext, &furos, n);
            let area_poligono = geom::area(&ext) - furos.iter().map(|h| geom::area(h)).sum::<f64>();
            let area_triangulos: f64 = tris
                .iter()
                .map(|t| (t[1] - t[0]).cross(t[2] - t[0]).length() * 0.5)
                .sum();
            FaceEmUm {
                ids: face.loops().cloned().collect(),
                ext: ext.iter().map(|q| um(*q)).collect(),
                furos: furos
                    .iter()
                    .map(|h| h.iter().map(|q| um(*q)).collect())
                    .collect(),
                tris: tris
                    .iter()
                    .map(|t| [um(t[0]), um(t[1]), um(t[2])])
                    .collect(),
                area_poligono,
                area_triangulos,
            }
        })
        .collect()
}

/// Confere um modelo (com posições de `pos`) pelo conferidor independente. Devolve (cruza, avesso, plano).
fn conferir_modelo(md: &Model, pos: &dyn Fn(Id) -> DVec3) -> (bool, bool, bool) {
    let (peca_de, fechadas) = pecas_do(md);
    let faces = faces_em_um(md, pos);
    let mut plano = true;
    let mut lista = Vec::new();
    let mut tris = Vec::new();
    for ((fid, _), f) in md.faces.iter().zip(faces.iter()) {
        if conferidor::poligono_exato(&f.ext, &f.furos) != Some(true) {
            plano = false;
        }
        lista.push((f.ext.clone(), f.furos.clone(), peca_de[fid], f.ids.clone()));
        tris.push(f.tris.clone());
    }
    let v = conferidor::conferir(&lista, &tris, &fechadas);
    (v.cruza, v.avesso, plano)
}

/// As arestas que nenhuma face usa: (id, ponta, ponta).
fn linhas_soltas(md: &Model) -> Vec<(Id, Id, Id)> {
    let mut usados: BTreeSet<(Id, Id)> = BTreeSet::new();
    for laco in md.faces.values().flat_map(|f| f.loops()) {
        for i in 0..laco.len() {
            let (a, b) = (laco[i], laco[(i + 1) % laco.len()]);
            usados.insert((a.min(b), a.max(b)));
        }
    }
    md.edges
        .iter()
        .filter(|(_, e)| !usados.contains(&(e.a.min(e.b), e.a.max(e.b))))
        .map(|(id, e)| (*id, e.a, e.b))
        .collect()
}

/// A face (plana) no conferidor, com as posições do modelo.
fn plana(md: &Model, f: Id) -> conferidor::Plana {
    conferidor::Plana::nova(
        md.faces[&f]
            .loops()
            .map(|l| l.iter().map(|v| (*v, um(md.p(*v)))).collect())
            .collect(),
    )
}

/// Alguma linha solta toca uma face, ou outra linha (que não partilha ponta com ela).
fn linha_toca(md: &Model) -> bool {
    let soltas = linhas_soltas(md);
    let ponta = |v: Id| (v, um(md.p(v)));
    soltas.iter().enumerate().any(|(i, (_, a, b))| {
        md.faces
            .keys()
            .any(|f| plana(md, *f).toca_segmento(ponta(*a), ponta(*b)))
            || soltas[i + 1..].iter().any(|(_, c, d)| {
                // por amostra, com folga: só serve para não contar como indevida a recusa por uma linha
                let (p0, u) = (md.p(*a), md.p(*b) - md.p(*a));
                (0..=1000).any(|k| {
                    let q = p0 + u * (k as f64 / 1000.0);
                    let (r, w) = (md.p(*c), md.p(*d) - md.p(*c));
                    let s = ((q - r).dot(w) / w.length_squared()).clamp(0.0, 1.0);
                    q.distance(r + w * s) < 2e-3
                })
            })
    })
}

/// O modelo com as posições que a matriz daria, sem `transformar`: a face sem furo que entortaria vai pelos triângulos que
/// ela tinha antes, como a dobra faz. `None`: uma face com furo entortaria.
fn candidato(antes: &Model, vm: &BTreeSet<Id>, t: DMat4) -> Option<Model> {
    let mut cand = antes.clone();
    for v in vm {
        let ponto = cand.vertices.get_mut(v).expect("o vértice");
        ponto.p = t.transform_point3(ponto.p);
    }
    for (f, face) in &antes.faces {
        let pts = cand.pts(&face.outer);
        let n = geom::newell(&pts);
        let mut cantos = face.loops().flatten();
        if cantos.all(|v| (cand.p(*v) - pts[0]).dot(n).abs() <= 1e-6) {
            continue;
        }
        if !face.holes.is_empty() {
            return None;
        }
        let velhos = antes.pts(&face.outer);
        cand.faces.remove(f);
        for tri in geom::triangulate(&velhos, &[], geom::newell(&velhos)) {
            let canto = |q: &DVec3| face.outer[velhos.iter().position(|v| v == q).expect("canto")];
            cand.next_id += 1;
            let outer = tri.iter().map(canto).collect();
            cand.faces.insert(
                cand.next_id,
                Face {
                    outer,
                    ..face.clone()
                },
            );
        }
    }
    Some(cand)
}

/// Uma cena da campanha (escolhida pelo caso): o modelo e o nome da cena.
fn cena(g: &mut Lcg, k: u64) -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    let mm = |v: i64| v as f64 * 1e-3;
    match k {
        // (i) uma caixa
        0 => {
            let (w, d, h) = (
                g.entre(5, 100) * 10,
                g.entre(5, 100) * 10,
                g.entre(2, 100) * 10,
            );
            caixa_em(&mut m, 0.0, 0.0, 0.0, mm(w), mm(d), mm(h));
        }
        // (ii) duas caixas no mesmo grupo, alinhadas em metade dos casos
        1 => {
            let (w, d, h) = (
                g.entre(5, 60) * 10,
                g.entre(5, 60) * 10,
                g.entre(5, 60) * 10,
            );
            let x2 = mm(w + 100 + g.entre(0, 30) * 10);
            let (y2, z2) = if g.n(2) == 0 {
                (0.0, 0.0)
            } else {
                (mm(g.entre(-30, 30) * 10), mm(g.entre(-30, 30) * 10))
            };
            let mut polys =
                csg::prism(&rect(0.0, 0.0, mm(w), mm(d), 0.0), p(0.0, 0.0, mm(h)), None);
            polys.extend(csg::prism(
                &rect(x2, y2, mm(w), mm(d), z2),
                p(0.0, 0.0, mm(h)),
                None,
            ));
            m.operar(None, |m| csg::to_group(m, &polys, "d"))
                .expect("as caixas");
        }
        // (iii) painel fino (15, 18 ou 25 mm) com outra caixa 10 mm abaixo, no mesmo grupo
        2 => {
            let (w, d) = (g.entre(20, 100) * 10, g.entre(20, 60) * 10);
            let h = [15, 18, 25][g.n(3) as usize];
            let mut polys =
                csg::prism(&rect(0.0, 0.0, mm(w), mm(d), 0.0), p(0.0, 0.0, mm(h)), None);
            polys.extend(csg::prism(
                &rect(0.05, 0.05, mm(w) - 0.1, mm(d) - 0.1, -0.11),
                p(0.0, 0.0, 0.1),
                None,
            ));
            m.operar(None, |m| csg::to_group(m, &polys, "p"))
                .expect("o painel");
        }
        // (iv) peça em L: a seção XZ é um L e a peça tem profundidade
        3 => {
            let a = g.entre(3, 20) * 10;
            let b = g.entre(3, 20) * 10;
            let hv = g.entre(30, 60) * 10;
            let hh = g.entre(1, hv / 10 - 1) * 10;
            let dep = g.entre(3, 30) * 10;
            let perfil = [
                p(0.0, 0.0, 0.0),
                p(mm(a + b), 0.0, 0.0),
                p(mm(a + b), 0.0, mm(hh)),
                p(mm(a), 0.0, mm(hh)),
                p(mm(a), 0.0, mm(hv)),
                p(0.0, 0.0, mm(hv)),
            ];
            let polys = csg::prism(&perfil, p(0.0, mm(dep), 0.0), None);
            m.operar(None, |m| csg::to_group(m, &polys, "l"))
                .expect("o L");
        }
        // (v) caixa com retângulo no topo (face com furo)
        4 => {
            let (w, d, h) = (
                g.entre(30, 100) * 10,
                g.entre(30, 100) * 10,
                g.entre(5, 80) * 10,
            );
            caixa_em(&mut m, 0.0, 0.0, 0.0, mm(w), mm(d), mm(h));
            let (x0, y0) = (g.entre(1, 10) * 10, g.entre(1, 10) * 10);
            let (x1, y1) = (x0 + g.entre(1, 10) * 10, y0 + g.entre(1, 10) * 10);
            let topo = face_em(&m, p(mm(w) / 2.0, mm(d) / 2.0, mm(h)));
            let grupo = grupo_de(&m, topo);
            desenho::desenhar_retangulo(
                &mut m,
                grupo,
                rect(mm(x0), mm(y0), mm(x1 - x0), mm(y1 - y0), mm(h)),
                None,
            )
            .expect("o retângulo");
        }
        // (vi) folha solta de três retângulos lado a lado
        5 => {
            let (w, h) = (g.entre(5, 40) * 10, g.entre(5, 60) * 10);
            for i in 0..3 {
                let x = mm(i * w);
                desenho::desenhar_retangulo(&mut m, None, rect(x, 0.0, mm(w), mm(h), 0.0), None)
                    .expect("um retângulo da folha");
            }
        }
        // (vii) perfil em T (prova 17)
        6 => {
            m = if g.n(2) == 0 {
                perfil_em_t()
            } else {
                perfil_em_t_desenhado()
            };
        }
        // (ix) duas caixas soltas com linhas soltas: uma no topo da primeira, uma no topo da segunda (às vezes da mesma
        // altura), uma no chão, longe, e uma em pé
        8 => {
            let h = g.entre(5, 40) * 10;
            let h2 = if g.n(2) == 0 { h } else { g.entre(5, 40) * 10 };
            caixa_desenhada(&mut m, p(0.0, 0.0, 0.0), 0.3, 0.3, mm(h));
            caixa_desenhada(&mut m, p(0.5, 0.0, 0.0), 0.3, 0.3, mm(h2));
            for (a, b) in [
                (p(0.05, 0.05, mm(h)), p(0.15, 0.2, mm(h))),
                (p(0.55, 0.05, mm(h2)), p(0.65, 0.2, mm(h2))),
                (p(0.0, 2.0, 0.0), p(1.0, 2.0, 0.0)),
                (p(0.25, 0.25, mm(h)), p(0.25, 0.25, mm(h + 100))),
            ] {
                desenho::desenhar_linha(&mut m, None, a, b, None).expect("a linha solta");
            }
        }
        // (x) bloco com um braço rente à base
        9 => {
            let (alto, longe) = (g.entre(2, 10) * 10, g.entre(5, 20) * 10);
            caixa_desenhada(&mut m, p(0.0, 0.0, 0.0), 0.1, 0.14, 0.12);
            let (a, b) = (p(0.0, 0.04, 0.0), p(0.0, 0.12, 0.0));
            let z = p(0.0, 0.0, mm(alto));
            desenho::desenhar_retangulo(&mut m, None, [a, b, b + z, a + z], None).expect("a faixa");
            let faixa = face_em(&m, p(0.0, 0.08, mm(alto) / 2.0));
            puxar(&mut m, faixa, mm(longe), None).expect("o braço sai");
        }
        // (viii) caixa com linhas de borda a borda no topo e na frente (pontos de emenda)
        _ => {
            caixa_em(&mut m, 0.0, 0.0, 0.0, 0.6, 0.56, 0.72);
            let topo = face_em(&m, p(0.3, 0.28, 0.72));
            let grupo = grupo_de(&m, topo);
            desenho::desenhar_linha(&mut m, grupo, p(0.2, 0.0, 0.72), p(0.2, 0.56, 0.72), None)
                .expect("linha no topo");
            desenho::desenhar_linha(&mut m, grupo, p(0.0, 0.0, 0.3), p(0.6, 0.0, 0.3), None)
                .expect("linha na frente");
        }
    }
    m
}

#[test]
fn b13_16_campanha_contra_o_conferidor_independente() {
    // prova 16: 6000 casos, semente fixa. Aceito: nenhum cruzamento nem peça do avesso no conferidor; posições como
    // a matriz manda. Encosta/Avesso em que o conferidor não acha nada: no máximo 1 em 1000. Recusado: modelo igual.
    let mut g = Lcg(0x2D3_2D3);
    let total = 6000usize;
    let (mut com_dobra, mut entortas) = (0usize, 0usize);
    let (mut aceitos, mut recusados, mut recusa_sem_cruzar, mut sem_plano, mut outros) =
        (0usize, 0usize, 0usize, 0usize, 0usize);
    for caso in 0..total {
        let mut m = cena(&mut g, (caso % 10) as u64);
        let faces: Vec<Id> = m.modelo().faces.keys().copied().collect();
        let f = faces[g.n(faces.len() as u64) as usize];
        // a escolha: a face, uma aresta da face ou um canto dela
        let (alvos, vm): (Vec<AlvoRef>, BTreeSet<Id>) = {
            let md = m.modelo();
            let face = &md.faces[&f];
            let todos: BTreeSet<Id> = face.loops().flatten().copied().collect();
            match g.n(3) {
                0 => (vec![AlvoRef::Face(f)], todos),
                1 => {
                    let i = g.n(face.outer.len() as u64) as usize;
                    let (a, b) = (face.outer[i], face.outer[(i + 1) % face.outer.len()]);
                    let aresta = md
                        .edges
                        .iter()
                        .find(|(_, e)| (e.a == a && e.b == b) || (e.a == b && e.b == a))
                        .map(|(id, _)| *id);
                    match aresta {
                        Some(e) => (vec![AlvoRef::Aresta(e)], [a, b].into_iter().collect()),
                        None => {
                            outros += 1;
                            continue;
                        }
                    }
                }
                _ => {
                    let v = face.outer[g.n(face.outer.len() as u64) as usize];
                    (vec![AlvoRef::Vertice(v)], [v].into_iter().collect())
                }
            }
        };
        // a linha solta com as duas pontas numa face que anda inteira anda com ela (B1); exato, pelo conferidor
        let mut vm = vm;
        {
            let md = m.modelo();
            let inteiras: Vec<conferidor::Plana> = md
                .faces
                .iter()
                .filter(|(_, f)| f.loops().flatten().all(|v| vm.contains(v)))
                .map(|(id, _)| plana(md, *id))
                .collect();
            for (_, a, b) in linhas_soltas(md) {
                let em = |f: &conferidor::Plana| f.contem(um(md.p(a))) && f.contem(um(md.p(b)));
                if inteiras.iter().any(em) {
                    vm.extend([a, b]);
                }
            }
        }
        // o centro da escolha, arredondado a 25 mm: o giro e a escala são em torno dele
        let centro = {
            let md = m.modelo();
            let soma = vm.iter().fold(DVec3::ZERO, |a, v| a + md.p(*v));
            let c = soma / vm.len() as f64;
            let arred = |x: f64| ((x * 1000.0) / 25.0).round() * 0.025;
            p(arred(c.x), arred(c.y), arred(c.z))
        };
        let t = match g.n(3) {
            0 => {
                let e = g.n(3) as usize;
                let d = g.entre(-200, 200) as f64 * 1e-3;
                let mut v = [0.0; 3];
                v[e] = d;
                trans(v[0], v[1], v[2])
            }
            1 => {
                let racionais = [
                    (3.0 / 5.0, 4.0 / 5.0),
                    (4.0 / 5.0, 3.0 / 5.0),
                    (-3.0 / 5.0, 4.0 / 5.0),
                    (7.0 / 25.0, 24.0 / 25.0),
                    (24.0 / 25.0, -7.0 / 25.0),
                    (0.0, 1.0),
                    (-1.0, 0.0),
                ];
                let (cs, sn): (f64, f64) = racionais[g.n(racionais.len() as u64) as usize];
                let eixo = [DVec3::X, DVec3::Y, DVec3::Z][g.n(3) as usize];
                DMat4::from_translation(centro)
                    * DMat4::from_axis_angle(eixo, sn.atan2(cs))
                    * DMat4::from_translation(-centro)
            }
            _ => {
                let k = if g.n(2) == 0 { 0.5 } else { 2.0 };
                let e = g.n(4) as usize;
                let fator = match e {
                    0 => p(k, 1.0, 1.0),
                    1 => p(1.0, k, 1.0),
                    2 => p(1.0, 1.0, k),
                    _ => p(k, k, k),
                };
                escalar_em(centro, fator)
            }
        };
        let antes = foto(&m);
        let md_antes = m.modelo().clone();
        match transformar(&mut m, &alvos, t, None) {
            Ok(r) => {
                aceitos += 1;
                com_dobra += usize::from(r.dobradas > 0);
                // a face escolhida anda inteira: nunca é dobrada, e fica com o mesmo id e o mesmo contorno
                if let [AlvoRef::Face(f0)] = alvos.as_slice() {
                    assert_eq!(
                        m.modelo().faces.get(f0).map(|f| f.outer.len()),
                        Some(md_antes.faces[f0].outer.len()),
                        "caso {caso}: a face escolhida foi dobrada"
                    );
                }
                for (v, vt) in &md_antes.vertices {
                    let esperado = if vm.contains(v) {
                        t.transform_point3(vt.p)
                    } else {
                        vt.p
                    };
                    assert!(
                        m.modelo().p(*v).distance(esperado) < 1e-9,
                        "caso {caso}: o vértice {v} não segue a matriz"
                    );
                }
                let novo = m.modelo().clone();
                let (cruza, avesso, plano) = conferir_modelo(&novo, &|v| novo.p(v));
                assert!(plano, "caso {caso}: face aceita que não é plana");
                assert!(
                    !(cruza || avesso),
                    "caso {caso}: aceito com cruzamento ou avesso"
                );
                for face in faces_em_um(&novo, &|v| novo.p(v)) {
                    assert!(
                        (face.area_poligono - face.area_triangulos).abs() < 1e-9,
                        "caso {caso}: a soma das áreas dos triângulos não é a do polígono"
                    );
                }
            }
            Err(e) => {
                recusados += 1;
                entortas += usize::from(e == ErroTransformar::Entorta);
                assert_eq!(
                    foto(&m),
                    antes,
                    "caso {caso}: recusado mudou o modelo ({e})"
                );
                if matches!(e, ErroTransformar::Encosta | ErroTransformar::Avesso) {
                    let Some(cand) = candidato(&md_antes, &vm, t) else {
                        sem_plano += 1;
                        continue;
                    };
                    let (cruza, avesso, plano) = conferir_modelo(&cand, &|v| cand.p(v));
                    if !plano {
                        sem_plano += 1;
                    } else if !(cruza || avesso || linha_toca(&cand)) {
                        recusa_sem_cruzar += 1;
                    }
                }
            }
        }
    }
    println!(
        "campanha: casos {total} | aceitos {aceitos}, com dobra {com_dobra} | recusados {recusados} | recusa sem cruzamento no conferidor {recusa_sem_cruzar} | sem polígono plano {sem_plano} | escolhas puladas {outros} | entortas {entortas}"
    );
    assert!(com_dobra >= 1500, "poucas dobras aceitas: {com_dobra}");
    assert_eq!(
        entortas, 0,
        "face sem furo e sem aleta recusada por entortar"
    );
    assert!(
        recusa_sem_cruzar <= total / 1000,
        "recusas sem cruzamento no conferidor: {recusa_sem_cruzar} de {total}"
    );
}

// ------------------------------------------------------------------------------------ revisão: cenários dirigidos

/// Caixa feita como o usuário faz: retângulo no chão e Puxar para cima. Devolve as faces dela.
fn caixa_desenhada(m: &mut ModeloLivre, o: DVec3, w: f64, d: f64, h: f64) -> Vec<Id> {
    let antes: BTreeSet<Id> = m.modelo().faces.keys().copied().collect();
    let base = desenho::desenhar_retangulo(m, None, rect(o.x, o.y, w, d, o.z), None)
        .expect("o retângulo entra")
        .faces[0];
    let sinal = m.modelo().normal(base).z.signum();
    puxar(m, base, h * sinal, None).expect("a caixa sobe");
    m.modelo()
        .faces
        .keys()
        .copied()
        .filter(|f| !antes.contains(f))
        .collect()
}

fn alvos_faces(faces: &[Id]) -> Vec<AlvoRef> {
    faces.iter().map(|f| AlvoRef::Face(*f)).collect()
}

/// Nenhuma aresta ou face tem ponto de outro grupo.
fn grupos_coerentes(m: &ModeloLivre) -> bool {
    let md = m.modelo();
    let g = |v: &Id| md.vertices[v].group;
    md.edges
        .values()
        .all(|e| g(&e.a) == e.group && g(&e.b) == e.group)
        && md
            .faces
            .values()
            .all(|f| f.loops().flatten().all(|v| g(v) == f.group))
}

#[test]
fn linha_no_mesmo_plano_mas_fora_da_face_nao_anda_nem_recusa() {
    // B1: apoiada é perto de um triângulo da face, e não do plano dela (que não tem fim)
    let mut m = ModeloLivre::novo();
    caixa_desenhada(&mut m, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    caixa_desenhada(&mut m, p(1.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    let (a, b) = (p(1.1, 0.1, 0.3), p(1.2, 0.2, 0.3));
    desenho::desenhar_linha(&mut m, None, a, b, None).expect("a linha no topo da segunda");
    // e uma linha no chão, a um metro da caixa
    let (c, d) = (p(0.0, 2.0, 0.0), p(1.0, 2.0, 0.0));
    desenho::desenhar_linha(&mut m, None, c, d, None).expect("a linha no chão");
    for (centro, t) in [
        (p(0.15, 0.15, 0.3), trans(0.0, 0.0, 0.1)), // o topo da primeira sobe
        (p(0.3, 0.15, 0.15), trans(0.1, 0.0, 0.0)), // o lado da primeira anda, o topo e a base esticam
        (p(0.15, 0.15, 0.0), trans(0.0, 0.0, -0.1)), // a base desce
    ] {
        let mut x = m.clone();
        let f = face_em(&x, centro);
        transformar(&mut x, &alvo_face(f), t, None).expect("a linha não tem nada com a face");
        aresta_entre(&x, a, b); // as linhas ficaram onde estavam
        aresta_entre(&x, c, d);
    }
}

#[test]
fn cadeia_de_linhas_troca_de_grupo_inteira_ou_recusa() {
    // B9: uma linha sai da peça e outra continua dela, no ar. A peça troca de grupo: a cadeia vai toda, ou LinhaSolta
    let mut m = ModeloLivre::novo();
    caixa_desenhada(&mut m, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    let segunda = caixa_desenhada(&mut m, p(0.4, 0.0, 0.0), 0.3, 0.3, 0.3);
    let (a, b, c) = (p(0.7, 0.0, 0.3), p(0.7, 0.0, 0.5), p(0.9, 0.1, 0.5));
    let l1 = desenho::desenhar_linha(&mut m, None, a, b, None)
        .expect("a primeira")
        .arestas[0];
    let l2 = desenho::desenhar_linha(&mut m, None, b, c, None)
        .expect("a segunda")
        .arestas[0];
    let mut alvos = alvos_faces(&segunda);
    alvos.push(AlvoRef::Aresta(l1));
    let antes = foto(&m);
    // só a primeira linha: a segunda prende a peça ao que ficou
    let r = transformar(&mut m, &alvos, trans(-0.1, 0.0, 0.0), None);
    assert_eq!(r, Err(ErroTransformar::LinhaSolta));
    assert_eq!(foto(&m), antes);
    // as duas: vão com a peça
    alvos.push(AlvoRef::Aresta(l2));
    let r = transformar(&mut m, &alvos, trans(-0.1, 0.0, 0.0), None).expect("a cadeia toda");
    assert_eq!(r.separadas, 1);
    let novo = grupo_de(&m, segunda[0]);
    assert!(novo.is_some());
    assert_eq!(m.modelo().edges[&l1].group, novo);
    assert_eq!(m.modelo().edges[&l2].group, novo);
    assert!(grupos_coerentes(&m));
}

#[test]
fn linha_que_prende_a_peca_a_um_desenho_que_nao_troca_de_grupo_recusa() {
    let mut m = ModeloLivre::novo();
    caixa_desenhada(&mut m, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    let mut faces = caixa_desenhada(&mut m, p(0.4, 0.0, 0.0), 0.3, 0.3, 0.3);
    let l = desenho::desenhar_linha(&mut m, None, p(0.7, 0.0, 0.3), p(1.0, 0.0, 0.4), None)
        .expect("a linha")
        .arestas[0];
    let r = desenho::desenhar_retangulo(&mut m, None, rect(1.0, 0.0, 0.2, 0.2, 0.4), None)
        .expect("o retângulo");
    faces.extend(r.faces);
    let mut alvos = alvos_faces(&faces);
    alvos.push(AlvoRef::Aresta(l));
    let antes = foto(&m);
    let r = transformar(&mut m, &alvos, trans(-0.1, 0.0, 0.0), None);
    assert_eq!(r, Err(ErroTransformar::LinhaSolta));
    assert_eq!(foto(&m), antes);
    // longe de tudo, sem troca de grupo, o conjunto anda junto
    transformar(&mut m, &alvos, trans(1.0, 0.0, 0.0), None).expect("anda junto");
    assert!(grupos_coerentes(&m));
}

#[test]
fn linha_que_acompanha_conta_na_caixa_da_peca() {
    // a linha que sai da peça entra na vizinha, e a peça não chega perto: a linha não passa pelo B7, então a peça tem
    // de ir para grupo próprio (senão a linha ficaria atravessada na vizinha, no mesmo grupo)
    let mut m = ModeloLivre::novo();
    caixa_desenhada(&mut m, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    let segunda = caixa_desenhada(&mut m, p(1.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    let l = desenho::desenhar_linha(&mut m, None, p(1.0, 0.0, 0.3), p(0.6, 0.15, 0.15), None)
        .expect("a linha")
        .arestas[0];
    let mut alvos = alvos_faces(&segunda);
    alvos.push(AlvoRef::Aresta(l));
    let r = transformar(&mut m, &alvos, trans(-0.4, 0.0, 0.0), None).expect("aceita");
    assert_eq!(r.separadas, 1);
    assert!(grupos_coerentes(&m));
}

#[test]
fn tudo_junto_nao_troca_de_grupo() {
    // B9: compara só com peça que não anda inteira. Uma caixa com um desenho solto dentro da caixa envolvente dela, os
    // dois escolhidos, andam juntos e ficam no mesmo grupo
    let mut m = ModeloLivre::novo();
    caixa_desenhada(&mut m, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    let topo = face_em(&m, p(0.15, 0.15, 0.3));
    desenho::apagar(&mut m, &[AlvoRef::Face(topo)], None).expect("sem a tampa");
    desenho::desenhar_retangulo(&mut m, None, rect(0.1, 0.1, 0.1, 0.1, 0.15), None)
        .expect("o desenho dentro");
    let alvos = todas_as_faces(&m);
    let r = transformar(&mut m, &alvos, trans(1.0, 0.0, 0.0), None).expect("aceita");
    assert_eq!(r.separadas, 0);
    assert!(m.modelo().faces.values().all(|f| f.group.is_none()));
}

#[test]
fn ponto_de_linha_em_grupo_bloqueado_nao_anda() {
    let mut m = ModeloLivre::novo();
    let g = caixa_em(&mut m, 0.0, 0.0, 0.0, 0.3, 0.3, 0.3);
    let l = desenho::desenhar_linha(&mut m, Some(g), p(1.0, 0.0, 0.0), p(2.0, 0.0, 0.0), None)
        .expect("a linha")
        .arestas[0];
    let ponta = m.modelo().edges[&l].a;
    m.operar(None, |md| {
        if let Some(grupo) = md.groups.get_mut(&g) {
            grupo.locked = true;
        }
        Ok(())
    })
    .expect("bloqueia");
    let antes = foto(&m);
    let r = transformar(
        &mut m,
        &[AlvoRef::Vertice(ponta)],
        trans(0.0, 0.1, 0.0),
        None,
    );
    assert!(
        matches!(&r, Err(ErroTransformar::Livre(ErroLivre::Inconsistente(t))) if t == "o grupo está bloqueado"),
        "{r:?}"
    );
    assert_eq!(foto(&m), antes);
}

#[test]
fn linha_que_ja_tocava_a_face_recusa_como_linha_solta() {
    // B7: a linha em pé no meio do topo não é apoiada (só uma ponta toca). O topo que sobe passa por ela: a frase tem de
    // mandar apagar a linha
    let mut m = ModeloLivre::novo();
    caixa_desenhada(&mut m, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    desenho::desenhar_linha(&mut m, None, p(0.15, 0.15, 0.3), p(0.15, 0.15, 0.5), None)
        .expect("a linha em pé");
    let topo = face_em(&m, p(0.15, 0.15, 0.3));
    let r = transformar(&mut m, &alvo_face(topo), trans(0.0, 0.0, 0.1), None);
    assert_eq!(r, Err(ErroTransformar::LinhaSolta));
}

#[test]
fn espelho_leva_as_cores_dos_cantos() {
    // B3: inverter o laço inverte também o que a face guarda por canto
    let mut m = caixa_do_programa();
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    m.operar(None, |md| {
        let Some(face) = md.faces.get_mut(&topo) else {
            return Ok(());
        };
        let uv = (0..face.outer.len()).map(|i| [i as f32, 0.0]).collect();
        face.uv = Some(sketchcraft::model::FaceUv {
            outer: uv,
            holes: Vec::new(),
        });
        Ok(())
    })
    .expect("a textura entra");
    let por_canto = |m: &ModeloLivre| -> BTreeMap<Id, i64> {
        let f = &m.modelo().faces[&topo];
        let uv = f.uv.as_ref().expect("a textura fica");
        f.outer
            .iter()
            .copied()
            .zip(uv.outer.iter().map(|x| x[0] as i64))
            .collect()
    };
    let antes = por_canto(&m);
    let alvos = todas_as_faces(&m);
    transformar(
        &mut m,
        &alvos,
        escalar_em(p(0.3, 0.28, 0.36), p(-1.0, 1.0, 1.0)),
        None,
    )
    .expect("o espelho da peça inteira");
    assert_eq!(por_canto(&m), antes, "cada canto com a sua coordenada");
}

#[test]
fn previa_mostra_a_linha_que_anda_com_a_face() {
    let mut m = ModeloLivre::novo();
    caixa_desenhada(&mut m, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    desenho::desenhar_linha(&mut m, None, p(0.1, 0.1, 0.3), p(0.2, 0.2, 0.3), None)
        .expect("a linha no topo");
    let topo = face_em(&m, p(0.15, 0.15, 0.3));
    let pr = previa(&m, &alvo_face(topo));
    // 4 do topo, 4 em pé e a linha
    assert_eq!(pr.segmentos.len(), 9);
    assert_eq!(
        pr.segmentos.iter().filter(|(_, a)| *a == [true; 2]).count(),
        5
    );
}

#[test]
fn b7_so_o_par_de_faces_esticadas_pega_dois_paineis_em_x() {
    // mutação "sem os pares (esticada, esticada)": o topo de um painel e a base do outro andam +200 em X, e os dois
    // painéis se cruzam em X no meio da altura. Tudo o que se cruza é parede esticada; topos e bases não encostam
    let mut m = ModeloLivre::novo();
    caixa_desenhada(&mut m, p(0.0, 0.0, 0.0), 0.018, 0.3, 0.3);
    caixa_desenhada(&mut m, p(0.1, 0.0, 0.0), 0.018, 0.3, 0.3);
    let topo = face_em(&m, p(0.009, 0.15, 0.3));
    let base = face_em(&m, p(0.109, 0.15, 0.0));
    let antes = foto(&m);
    let r = transformar(
        &mut m,
        &alvos_faces(&[topo, base]),
        trans(0.2, 0.0, 0.0),
        None,
    );
    assert_eq!(r, Err(ErroTransformar::Encosta));
    assert_eq!(foto(&m), antes);
    // cada um sozinho não cruza o outro a +50
    transformar(&mut m, &alvo_face(topo), trans(0.05, 0.0, 0.0), None).expect("inclina 50");
}

#[test]
fn b7_so_o_par_com_um_vertice_comum_pega_dois_retangulos_canto_a_canto() {
    // mutação "sem os pares com um vértice comum": dois retângulos que se tocam só no canto (100; 100). Um canto do
    // primeiro entra no segundo, sem passar da diagonal dele: todo par de triângulos que se cruza tem o canto comum
    let mut m = ModeloLivre::novo();
    desenho::desenhar_retangulo(&mut m, None, rect(0.0, 0.0, 0.1, 0.1, 0.0), None).expect("um");
    desenho::desenhar_retangulo(&mut m, None, rect(0.1, 0.1, 0.1, 0.1, 0.0), None).expect("outro");
    assert_eq!(contagem(&m), (7, 8, 2), "o canto é um ponto só");
    let canto = vertice_em(&m, p(0.1, 0.0, 0.0));
    let antes = foto(&m);
    let r = transformar(
        &mut m,
        &[AlvoRef::Vertice(canto)],
        trans(0.05, 0.12, 0.0),
        None,
    );
    assert_eq!(r, Err(ErroTransformar::Encosta));
    assert_eq!(foto(&m), antes);
}

#[test]
fn b7_so_o_par_com_aresta_comum_pega_dois_triangulos_dobrados() {
    // mutação "sem os pares com aresta comum": um retângulo partido pela diagonal, e o canto de um triângulo levado, no
    // plano, para dentro do outro. São só dois triângulos, com a diagonal em comum
    let mut m = ModeloLivre::novo();
    desenho::desenhar_retangulo(&mut m, None, rect(0.0, 0.0, 0.1, 0.1, 0.0), None).expect("um");
    desenho::desenhar_linha(&mut m, None, p(0.0, 0.0, 0.0), p(0.1, 0.1, 0.0), None)
        .expect("a diagonal");
    assert_eq!(contagem(&m), (4, 5, 2));
    let canto = vertice_em(&m, p(0.1, 0.0, 0.0));
    let antes = foto(&m);
    let r = transformar(
        &mut m,
        &[AlvoRef::Vertice(canto)],
        trans(-0.08, 0.06, 0.0),
        None,
    );
    assert_eq!(r, Err(ErroTransformar::Encosta));
    assert_eq!(foto(&m), antes);
}

#[test]
fn b8_pega_a_peca_do_avesso_no_vao_de_outra() {
    // mutação "sem o B8": a porta toma a casca negativa dentro da caixa envolvente de outra casca fechada do mesmo grupo
    // por uma cavidade, e deixa passar. Aqui a caixinha está no vão de um L, sem tocar: é peça, e fica do avesso
    let mut m = ModeloLivre::novo();
    let perfil = [
        p(0.0, 0.0, 0.0),
        p(0.6, 0.0, 0.0),
        p(0.6, 0.0, 0.1),
        p(0.1, 0.0, 0.1),
        p(0.1, 0.0, 0.6),
        p(0.0, 0.0, 0.6),
    ];
    let mut polys = csg::prism(&perfil, p(0.0, 0.3, 0.0), None);
    polys.extend(csg::prism(
        &rect(0.3, 0.1, 0.1, 0.1, 0.3),
        p(0.0, 0.0, 0.1),
        None,
    ));
    m.operar(None, |m| csg::to_group(m, &polys, "l"))
        .expect("as duas peças entram");
    let topo = face_em(&m, p(0.35, 0.15, 0.4));
    let antes = foto(&m);
    let r = transformar(&mut m, &alvo_face(topo), trans(0.0, 0.0, -0.15), None);
    assert_eq!(r, Err(ErroTransformar::Avesso));
    assert_eq!(foto(&m), antes);
}

#[test]
fn b13_17_perfil_em_t_sobre_a_caixa_desenhada() {
    // mutação "sem a passada conforme": a caixa do programa tem as medidas exatas, e a triangulação dela já sai conforme.
    // A desenhada não (ver `perfil_em_t_desenhado`): sem a passada, os cinco esticares são recusados
    let casos: [(DVec3, DMat4, f64); 5] = [
        (p(0.0, 0.28, 0.36), trans(-0.1, 0.0, 0.0), 0.292992),
        (p(0.0, 0.28, 0.36), trans(0.05, 0.0, 0.0), 0.232512),
        (p(0.6, 0.28, 0.36), trans(0.1, 0.0, 0.0), 0.292992),
        (p(0.3, 0.28, 0.0), trans(0.0, 0.0, -0.1), 0.286272),
        (p(0.3, 0.0, 0.36), trans(0.0, -0.1, 0.0), 0.297792),
    ];
    let base = perfil_em_t_desenhado();
    assert_eq!(contagem(&base), (16, 24, 10));
    let mut recusas = Vec::new();
    for (centro, t, v) in casos {
        let mut m = base.clone();
        let f = face_em(&m, centro);
        match transformar(&mut m, &alvo_face(f), t, None) {
            Ok(_) => assert!(perto(volume(&m), v, 1e-6), "{centro:?}: {}", volume(&m)),
            Err(e) => recusas.push((centro, e)),
        }
    }
    assert!(recusas.is_empty(), "{recusas:?}");
}

#[test]
fn b7_base_que_passa_do_topo_do_braco_nao_vira_a_peca_do_avesso_por_partes() {
    // bloco 240x140x120 com um braço rente à base (faixa de 80 no meio do lado esquerdo, 40 de altura, puxada 140). A
    // base inteira sobe 80 e passa do topo do braço (40): o braço ficaria do avesso, preso a um bloco direito. O volume
    // total continua positivo e a peça fechada; quem cruza são a base e o lado, por uma diagonal comum às duas
    let mut m = ModeloLivre::novo();
    caixa_desenhada(&mut m, p(0.14, 0.0, 0.0), 0.1, 0.14, 0.12);
    let (a, b) = (p(0.14, 0.04, 0.0), p(0.14, 0.12, 0.0));
    let alto = p(0.0, 0.0, 0.04);
    desenho::desenhar_retangulo(&mut m, None, [a, b, b + alto, a + alto], None)
        .expect("a faixa no lado");
    let faixa = face_em(&m, p(0.14, 0.08, 0.02));
    puxar(&mut m, faixa, 0.14, None).expect("o braço sai");
    assert!(fechado(&m));
    assert!(perto(volume(&m), 0.001_68 + 0.000_448, 1e-9));
    let base = face_em(&m, p(0.12, 0.07, 0.0));
    let antes = foto(&m);
    let r = transformar(&mut m, &alvo_face(base), trans(0.0, 0.0, 0.08), None);
    assert_eq!(r, Err(ErroTransformar::Encosta));
    assert_eq!(foto(&m), antes);
    transformar(&mut m, &alvo_face(base), trans(0.0, 0.0, 0.02), None).expect("sobe 20");
    assert!(perto(volume(&m), 0.001_4 + 0.000_224, 1e-9));
}

#[test]
fn b7_lado_que_cai_no_meio_de_outra_face_com_as_pontas_em_cantos_dela() {
    // caixa com um recorte na base, na borda do lado direito, sem a face do recorte (peça aberta). O lado direito passa
    // para lá do fundo do recorte: o recorte vira uma aba, e o lado fica em pé no meio da base. Os dois triângulos têm
    // dois cantos comuns e não são coplanares: sem a regra da diagonal, isso era aceito
    let mut m = ModeloLivre::novo();
    caixa_desenhada(&mut m, p(0.0, 0.0, 0.0), 0.26, 0.16, 0.14);
    desenho::desenhar_retangulo(&mut m, None, rect(0.14, 0.02, 0.12, 0.06, 0.0), None)
        .expect("o retângulo na borda da base");
    let recorte = face_em(&m, p(0.2, 0.05, 0.0));
    desenho::apagar(&mut m, &[AlvoRef::Face(recorte)], None).expect("sem o recorte");
    let lado = face_em(&m, p(0.26, 0.08, 0.07));
    let antes = foto(&m);
    let r = transformar(&mut m, &alvo_face(lado), trans(-0.24, 0.0, 0.0), None);
    assert_eq!(r, Err(ErroTransformar::Encosta));
    assert_eq!(foto(&m), antes);
    // e até antes do fundo do recorte, aceito
    transformar(&mut m, &alvo_face(lado), trans(-0.05, 0.0, 0.0), None).expect("encurta 50");
}

#[test]
fn b6_furo_que_toca_o_contorno_num_canto_estica() {
    // dois retângulos canto a canto no topo, um deles na quina: o furo partilha um canto com o contorno. Esse canto está
    // na borda, e não pode ser ele a dizer se o furo está dentro (o espelho da peça troca o começo do laço)
    let mut m = ModeloLivre::novo();
    caixa_desenhada(&mut m, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    for q in [0.0, 0.1] {
        desenho::desenhar_retangulo(&mut m, None, rect(q, q, 0.1, 0.1, 0.3), None)
            .expect("o retângulo no topo");
    }
    let anel = *m
        .modelo()
        .faces
        .iter()
        .find(|(_, f)| !f.holes.is_empty())
        .expect("o topo tem um furo")
        .0;
    for k in 0..4 {
        let mut x = m.clone();
        x.operar(None, |md| {
            if let Some(f) = md.faces.get_mut(&anel) {
                f.holes[0].rotate_left(k);
            }
            Ok(())
        })
        .expect("o mesmo furo, com outro começo");
        let lado = face_em(&x, p(0.3, 0.15, 0.15));
        let r = transformar(&mut x, &alvo_face(lado), trans(0.1, 0.0, 0.0), None);
        assert!(r.is_ok(), "começo {k}: {r:?}");
        assert!(perto(volume(&x), 0.4 * 0.3 * 0.3, 1e-9));
    }
}

#[test]
fn frases_da_porta_sao_as_do_puxar() {
    let frase = |e: ErroLivre| ErroTransformar::Livre(e).to_string();
    assert_eq!(
        frase(ErroLivre::Operacao("that would leave a gap".to_string())),
        "A forma pedida não cabe no modelo; o modelo continua como estava"
    );
    assert_eq!(
        frase(ErroLivre::Interno("index out of bounds".to_string())),
        "Falha interna; o modelo continua como estava"
    );
    assert_eq!(
        frase(ErroLivre::Inconsistente(
            "o grupo está bloqueado".to_string()
        )),
        "o grupo está bloqueado; o modelo continua como estava"
    );
}

#[test]
fn linha_solta_movida_por_cima_da_face_recusa_com_frase_propria() {
    // decisão 1 do diretor: a linha desenhada no meio do topo, movida sozinha por cima da face, encosta nela: `LinhaNaFace`
    // (a face não muda de forma). Só uma ponta, do mesmo jeito. Para fora da face (+100 em Z), aceita
    let mut m = ModeloLivre::novo();
    caixa_desenhada(&mut m, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    let l = desenho::desenhar_linha(&mut m, None, p(0.1, 0.15, 0.3), p(0.2, 0.15, 0.3), None)
        .expect("a linha no meio do topo")
        .arestas[0];
    let ponta = m.modelo().edges[&l].a;
    let antes = foto(&m);
    let r = transformar(&mut m, &[AlvoRef::Aresta(l)], trans(0.05, 0.0, 0.0), None);
    assert_eq!(r, Err(ErroTransformar::LinhaNaFace));
    assert_eq!(foto(&m), antes);
    let r = transformar(
        &mut m,
        &[AlvoRef::Vertice(ponta)],
        trans(0.05, 0.0, 0.0),
        None,
    );
    assert_eq!(r, Err(ErroTransformar::LinhaNaFace));
    assert_eq!(foto(&m), antes);
    transformar(&mut m, &[AlvoRef::Aresta(l)], trans(0.0, 0.0, 0.1), None)
        .expect("a linha sai da face e fica aceita");
    assert!(perto(m.modelo().vertices[&ponta].p.z, 0.4, 1e-9));
}

#[test]
fn caixa_levada_por_cima_de_linha_solta_parada_troca_de_grupo() {
    // decisão 2 do diretor: a linha solta parada também conta na caixa do B9. Caixa solta de 300, e a 1 m dela uma linha
    // solta no chão; a caixa inteira levada por cima da linha: aceita, separadas 1, a linha no grupo antigo (solto)
    let mut m = ModeloLivre::novo();
    let caixa = caixa_desenhada(&mut m, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    let l = desenho::desenhar_linha(&mut m, None, p(1.1, 0.0, 0.0), p(1.1, 0.3, 0.0), None)
        .expect("a linha no chão")
        .arestas[0];
    let r = transformar(&mut m, &alvos_faces(&caixa), trans(1.0, 0.0, 0.0), None)
        .expect("a caixa passa por cima da linha");
    assert_eq!(r.separadas, 1);
    assert_eq!(
        m.modelo().edges[&l].group,
        None,
        "a linha fica no grupo antigo"
    );
    assert!(
        grupo_de(&m, caixa[0]).is_some(),
        "a caixa foi para grupo próprio"
    );
    assert!(grupos_coerentes(&m));
    let topo = face_em(&m, p(1.15, 0.15, 0.3));
    puxar(&mut m, topo, 0.02, None).expect("o topo sobe 20 na caixa nova");
    assert!(perto(volume(&m), 0.3 * 0.3 * 0.32, 1e-9));
}

#[test]
fn caixa_levada_por_cima_da_linha_presa_nela_recusa_como_linha_solta() {
    // a linha sai de um canto da caixa, e a outra ponta fica: a caixa passa por cima dela, e a linha ficaria riscada na
    // borda ou por dentro da peça, no mesmo grupo (depois o Puxar recusa por `Sobreposto`)
    let casos = [
        (p(0.3, 0.0, 0.0), p(0.5, 0.0, 0.0), trans(0.4, 0.0, 0.0)), // deitada na borda de baixo
        (p(0.3, 0.0, 0.3), p(0.3, 0.0, 0.5), trans(0.0, 0.0, 0.4)), // em pé, na aresta da frente
        (p(0.3, 0.0, 0.3), p(0.5, 0.1, 0.4), trans(0.6, 0.0, 0.25)), // por dentro da peça, furando uma face
    ];
    for (a, b, t) in casos {
        let mut m = ModeloLivre::novo();
        let caixa = caixa_desenhada(&mut m, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
        desenho::desenhar_linha(&mut m, None, a, b, None).expect("a linha do canto");
        let antes = foto(&m);
        let r = transformar(&mut m, &alvos_faces(&caixa), t, None);
        assert_eq!(r, Err(ErroTransformar::LinhaSolta), "{a:?} {b:?}");
        assert_eq!(foto(&m), antes);
        // sem passar por cima dela, a caixa anda e a linha estica
        transformar(&mut m, &alvos_faces(&caixa), trans(-0.05, 0.0, 0.0), None).expect("estica");
    }
}

#[test]
fn linha_presa_que_cruza_a_que_acompanha_a_peca_recusa() {
    // duas linhas do mesmo canto: uma é escolhida e vai com a caixa; a outra tem a ponta que fica, e deitaria nela
    let mut m = ModeloLivre::novo();
    let caixa = caixa_desenhada(&mut m, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    let canto = p(0.3, 0.0, 0.3);
    let vai = desenho::desenhar_linha(&mut m, None, canto, p(0.5, 0.0, 0.3), None)
        .expect("a que vai")
        .arestas[0];
    desenho::desenhar_linha(&mut m, None, canto, p(0.4, -0.1, 0.3), None).expect("a que fica");
    let mut alvos = alvos_faces(&caixa);
    alvos.push(AlvoRef::Aresta(vai));
    let antes = foto(&m);
    let r = transformar(&mut m, &alvos, trans(0.0, -0.1, 0.0), None);
    assert_eq!(r, Err(ErroTransformar::LinhaSolta));
    assert_eq!(foto(&m), antes);
    transformar(&mut m, &alvos, trans(0.0, 0.1, 0.0), None).expect("para o outro lado");
}

#[test]
fn linha_em_pe_que_anda_pelo_pe_nao_prende_a_caixa() {
    // uma linha no topo anda com a caixa (B1); a que sobe da ponta dela tem o pé no meio do topo e a outra ponta no ar. O
    // pé anda com a caixa e só pousa na face: mover a caixa estica a linha, e não é recusa. Já a caixa que sobe além da
    // ponta que ficou passa por cima da linha
    let mut base = ModeloLivre::novo();
    let caixa = caixa_desenhada(&mut base, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    let (a, pe, alto) = (p(0.1, 0.1, 0.3), p(0.2, 0.1, 0.3), p(0.2, 0.1, 0.5));
    desenho::desenhar_linha(&mut base, None, a, pe, None).expect("a do topo");
    desenho::desenhar_linha(&mut base, None, pe, alto, None).expect("a em pé");
    for t in [
        trans(0.0, 0.0, 0.02),
        trans(0.0, 0.0, -0.02),
        trans(0.05, 0.0, 0.0),
    ] {
        let mut m = base.clone();
        transformar(&mut m, &alvos_faces(&caixa), t, None).expect("a linha estica");
        aresta_entre(&m, t.transform_point3(pe), alto);
    }
    let mut m = base.clone();
    let r = transformar(&mut m, &alvos_faces(&caixa), trans(0.0, 0.0, 0.6), None);
    assert_eq!(r, Err(ErroTransformar::LinhaSolta));
    assert_eq!(foto(&m), foto(&base));
}

#[test]
fn linha_que_passa_a_furar_a_peca_recusa_e_a_que_ja_furava_continua() {
    // o pé que fica: a caixa sobe com a ponta de cima da linha (escolhida pela linha seguinte), e o pé, que pousava no
    // topo, fica por dentro da caixa
    let mut m = ModeloLivre::novo();
    let caixa = caixa_desenhada(&mut m, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    let alto = p(0.2, 0.1, 0.5);
    desenho::desenhar_linha(&mut m, None, p(0.2, 0.1, 0.3), alto, None).expect("a em pé");
    let l = desenho::desenhar_linha(&mut m, None, alto, p(0.4, 0.1, 0.5), None)
        .expect("a seguinte")
        .arestas[0];
    let mut alvos = alvos_faces(&caixa);
    alvos.push(AlvoRef::Aresta(l));
    let antes = foto(&m);
    let r = transformar(&mut m, &alvos, trans(0.0, 0.0, 0.1), None);
    assert_eq!(r, Err(ErroTransformar::LinhaSolta));
    assert_eq!(foto(&m), antes);
    // a linha desenhada já furando o topo, com o pé numa linha da base (que anda com ela): mover 1 mm não piora nada
    let mut m = ModeloLivre::novo();
    let caixa = caixa_desenhada(&mut m, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    let pe = p(0.2, 0.1, 0.0);
    desenho::desenhar_linha(&mut m, None, p(0.1, 0.1, 0.0), pe, None).expect("a da base");
    desenho::desenhar_linha(&mut m, None, pe, alto, None).expect("a que fura");
    transformar(&mut m, &alvos_faces(&caixa), trans(0.001, 0.0, 0.0), None).expect("como estava");
}

#[test]
fn ponta_de_linha_presa_na_borda_recusa_igual_para_os_dois_lados() {
    // linha da borda para dentro: a ponta presa é canto da face, e a resposta não pode depender de que lado da linha caiu
    // a diagonal da triangulação. Numa folha sozinha não há face vizinha que acuse a linha que passa da borda
    for topo in [false, true] {
        let mut base = ModeloLivre::novo();
        let z = if topo { 0.3 } else { 0.0 };
        if topo {
            caixa_desenhada(&mut base, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
        } else {
            desenho::desenhar_retangulo(&mut base, None, rect(0.0, 0.0, 0.3, 0.3, 0.0), None)
                .expect("a folha");
        }
        desenho::desenhar_linha(&mut base, None, p(0.15, 0.0, z), p(0.15, 0.1, z), None)
            .expect("a linha da borda para dentro");
        let ponta = [AlvoRef::Vertice(vertice_em(&base, p(0.15, 0.1, z)))];
        for (x, y) in [
            (0.05, 0.0),
            (-0.05, 0.0),
            (0.2, 0.1),
            (-0.2, 0.1),
            (0.15, -0.1),
        ] {
            let mut m = base.clone();
            let r = transformar(&mut m, &ponta, trans(x, y, 0.0), None);
            assert_eq!(r, Err(ErroTransformar::LinhaNaFace), "topo {topo} {x} {y}");
            assert_eq!(foto(&m), foto(&base));
        }
        // para fora da face, e para cima, a linha só toca a face no canto dela
        for t in [trans(0.05, -0.2, 0.0), trans(0.0, 0.0, 0.1)] {
            transformar(&mut base.clone(), &ponta, t, None).expect("sai da face");
        }
    }
}

#[test]
fn linha_dobrada_sobre_a_vizinha_encosta() {
    // duas linhas no ar com uma ponta comum: a ponta solta de uma levada para cima da outra
    let mut m = ModeloLivre::novo();
    let (a, b, c) = (p(0.0, 0.0, 0.0), p(0.2, 0.0, 0.0), p(0.2, 0.2, 0.0));
    desenho::desenhar_linha(&mut m, None, a, b, None).expect("uma");
    desenho::desenhar_linha(&mut m, None, b, c, None).expect("outra");
    let ponta = [AlvoRef::Vertice(vertice_em(&m, c))];
    let antes = foto(&m);
    let r = transformar(&mut m, &ponta, trans(-0.1, -0.2, 0.0), None);
    assert_eq!(r, Err(ErroTransformar::Encosta));
    assert_eq!(foto(&m), antes);
    // na continuação da outra, só o canto é comum
    transformar(&mut m, &ponta, trans(0.1, -0.2, 0.0), None).expect("em linha reta");
}

#[test]
fn linha_solta_no_furo_do_topo_nao_e_apoiada() {
    // B1 (C1): a linha solta dentro do furo do topo está no plano da face e na caixa dela, mas fora dos triângulos. Não é
    // apoiada: não anda com o topo, e fica no lugar quando ele sobe (a regra é a distância ao triângulo, não ao plano)
    let mut m = ModeloLivre::novo();
    caixa_desenhada(&mut m, p(0.0, 0.0, 0.0), 0.3, 0.3, 0.3);
    desenho::desenhar_retangulo(&mut m, None, rect(0.1, 0.1, 0.1, 0.1, 0.3), None)
        .expect("o retângulo no topo");
    // a tampa do furo é a face sem furo no plano do topo (face_em pegaria o topo, que tem o furo)
    let tampa = {
        let md = m.modelo();
        *md.faces
            .iter()
            .find(|(_, f)| {
                f.holes.is_empty() && f.outer.iter().all(|v| (md.p(*v).z - 0.3).abs() < 1e-9)
            })
            .expect("a tampa do furo")
            .0
    };
    desenho::apagar(&mut m, &[AlvoRef::Face(tampa)], None).expect("sem a tampa do furo");
    let l = desenho::desenhar_linha(&mut m, None, p(0.12, 0.12, 0.3), p(0.18, 0.18, 0.3), None)
        .expect("a linha dentro do furo")
        .arestas[0];
    let (a, b) = (m.modelo().edges[&l].a, m.modelo().edges[&l].b);
    let topo = face_em(&m, p(0.15, 0.15, 0.3));
    assert!(
        !m.modelo().faces[&topo].holes.is_empty(),
        "o topo tem o furo"
    );
    transformar(&mut m, &alvo_face(topo), trans(0.0, 0.0, 0.1), None)
        .expect("o topo sobe; a linha não está apoiada e fica no lugar");
    assert!(perto(m.modelo().vertices[&a].p.z, 0.3, 1e-9));
    assert!(perto(m.modelo().vertices[&b].p.z, 0.3, 1e-9));
}

// ------------------------------------------------------------------------------------------------- tempos e prévia

#[test]
fn previa_de_uma_caixa_traz_doze_arestas_que_andam() {
    // B12: a prévia de uma caixa escolhida traz as 12 arestas (todas as pontas andam)
    let m = caixa_do_programa();
    let pr = previa(&m, &todas_as_faces(&m));
    assert!(!pr.resumida);
    assert_eq!(pr.segmentos.len(), 12);
    assert!(pr.segmentos.iter().all(|(_, anda)| anda[0] && anda[1]));
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "tempos medidos em release: cargo test --release"
)]
fn tempos_em_release_770_caixas_soltas() {
    // Tempo (release, 770 caixas soltas = 20.020 entidades): mover uma face, 150 ms; mover tudo, 200 ms; mover uma
    // caixa inteira para junto de outra (troca de grupo), 150 ms; prévia de uma caixa, 5 ms; prévia de tudo
    // (resumida), 30 ms.
    let mut m = ModeloLivre::novo();
    for i in 0..770i64 {
        let x = (i % 35) as f64 * 0.6;
        let y = (i / 35) as f64 * 0.6;
        desenho::desenhar_retangulo(&mut m, None, rect(x, y, 0.3, 0.3, 0.0), None).expect("a base");
        let alvo_4 = face_em(&m, p(x + 0.15, y + 0.15, 0.0));
        puxar(&mut m, alvo_4, 0.3, None).expect("a caixa");
    }
    let f = face_em(&m, p(0.15, 0.15, 0.15));
    let t0 = Instant::now();
    transformar(&mut m, &alvo_face(f), trans(0.0, 0.0, 0.05), None).expect("move uma face");
    let face_ms = t0.elapsed().as_millis();
    let t1 = Instant::now();
    let todas = todas_as_faces(&m);
    transformar(&mut m, &todas, trans(0.1, 0.0, 0.0), None).expect("move tudo");
    let tudo_ms = t1.elapsed().as_millis();
    // a caixa da origem, pelas faces com centro dentro de 0,31 m em x e y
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
    let t2 = Instant::now();
    let r = transformar(&mut m, &caixa0, trans(0.3, 0.0, 0.0), None).expect("troca de grupo");
    let troca_ms = t2.elapsed().as_millis();
    assert_eq!(r.separadas, 1, "a caixa foi para grupo próprio");
    let t3 = Instant::now();
    let _ = previa(&m, &caixa0);
    let previa_caixa_ms = t3.elapsed().as_millis();
    let t4 = Instant::now();
    let tudo_previa = previa(&m, &todas_as_faces(&m));
    let previa_tudo_ms = t4.elapsed().as_millis();
    assert!(
        tudo_previa.resumida,
        "a prévia de tudo passa de 2000 segmentos"
    );
    println!(
        "tempos: mover uma face {face_ms} ms | mover tudo {tudo_ms} ms | troca de grupo {troca_ms} ms | prévia de uma caixa {previa_caixa_ms} ms | prévia de tudo {previa_tudo_ms} ms"
    );
    assert!(face_ms <= 150, "mover uma face: {face_ms} ms");
    assert!(tudo_ms <= 200, "mover tudo: {tudo_ms} ms");
    assert!(troca_ms <= 150, "troca de grupo: {troca_ms} ms");
    assert!(
        previa_caixa_ms <= 5,
        "prévia de uma caixa: {previa_caixa_ms} ms"
    );
    assert!(previa_tudo_ms <= 30, "prévia de tudo: {previa_tudo_ms} ms");
}
