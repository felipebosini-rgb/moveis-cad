//! A dobra (etapa 2D, parte F): a face sem furo que entortaria vira triângulos, com arestas macias. As provas D do contrato
//! 2D-7, com os números medidos. Metros.

use std::collections::{BTreeMap, BTreeSet};

use glam::{DMat4, DVec3};
use modelo_livre::alvos::{AlvoRef, AlvosLivres};
use modelo_livre::desenho;
use modelo_livre::puxar::puxar;
use modelo_livre::transformar::{ErroTransformar, Transformado, copiar, previa, transformar};
use modelo_livre::{ErroLivre, ModeloLivre, caixa_em_mm, de_geometria, para_geometria};
use sketchcraft::csg;
use sketchcraft::geom;
use sketchcraft::model::{Edge, Face, FaceColors, Id, Model, Vertex};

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

/// Grupo de uma face.
fn grupo_de(m: &ModeloLivre, f: Id) -> Option<Id> {
    m.modelo().faces[&f].group
}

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

/// Quantas arestas macias.
fn macias(m: &ModeloLivre) -> usize {
    m.modelo().edges.values().filter(|e| e.soft).count()
}

/// Move a ponta que está em `q` de `d` (metros).
fn mover_ponta(m: &mut ModeloLivre, q: DVec3, d: DVec3) -> Result<Transformado, ErroTransformar> {
    let v = vertice_em(m, q);
    assert!(m.modelo().p(v).distance(q) < 1e-9, "não há ponta em {q:?}");
    transformar(m, &[AlvoRef::Vertice(v)], DMat4::from_translation(d), None)
}

/// O que toda dobra aceita deixa: faces planas e com área, no grupo dos pontos delas; a macia é lado de duas faces em
/// sentidos opostos; nenhuma aresta repetida nem lado sem aresta; e a geometria reabre igual, sem reparo.
fn conferir_inteiro(m: &ModeloLivre) {
    let md = m.modelo();
    let mut usos: BTreeMap<(Id, Id), Vec<bool>> = BTreeMap::new();
    for f in md.faces.values() {
        let pts = md.pts(&f.outer);
        let n = geom::newell(&pts);
        assert!(n != DVec3::ZERO && geom::area(&pts) > 0.0, "face sem área");
        for l in f.loops() {
            for i in 0..l.len() {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                assert!((md.p(a) - pts[0]).dot(n).abs() <= 3e-6, "face torta");
                assert_eq!(md.vertices[&a].group, f.group, "ponto noutro grupo");
                usos.entry((a.min(b), a.max(b))).or_default().push(a < b);
            }
        }
    }
    let mut vistas: BTreeMap<(Id, Id), usize> = BTreeMap::new();
    for e in md.edges.values() {
        let par = (e.a.min(e.b), e.a.max(e.b));
        *vistas.entry(par).or_default() += 1;
        if e.soft {
            let u = usos.get(&par).cloned().unwrap_or_default();
            assert!(u.len() == 2 && u[0] != u[1], "macia sem duas faces opostas");
            assert_eq!(e.group, md.vertices[&e.a].group, "macia noutro grupo");
        }
    }
    assert!(vistas.values().all(|n| *n == 1), "aresta repetida");
    assert!(
        usos.keys().all(|k| vistas.contains_key(k)),
        "lado sem aresta"
    );
    let (n, reparos) = de_geometria(&para_geometria(m).expect("grava")).expect("abre");
    assert!(reparos.is_empty(), "{reparos:?}");
    assert_eq!(foto(&n), foto(m));
}

/// Aceito: as faces dobradas, a contagem, o volume (m³) e o `conferir_inteiro`.
fn aceito(
    m: &ModeloLivre,
    r: Result<Transformado, ErroTransformar>,
    (dobradas, conta, vol): (usize, (usize, usize, usize), f64),
    nome: &str,
) {
    let r = r.unwrap_or_else(|e| panic!("{nome}: {e:?}"));
    assert_eq!(r.dobradas, dobradas, "{nome}: as dobradas");
    assert_eq!(contagem(m), conta, "{nome}: a contagem");
    assert!(perto(volume(m), vol, 1e-6), "{nome}: volume {}", volume(m));
    conferir_inteiro(m);
}

/// A recusa esperada, com o modelo igual.
fn recusado(
    mut m: ModeloLivre,
    f: impl FnOnce(&mut ModeloLivre) -> Result<Transformado, ErroTransformar>,
    erro: ErroTransformar,
    nome: &str,
) {
    let antes = foto(&m);
    assert_eq!(f(&mut m), Err(erro), "{nome}");
    assert_eq!(foto(&m), antes, "{nome}: a recusa mudou o modelo");
}

fn girar_o_topo(m: &mut ModeloLivre, graus: f64) -> Result<Transformado, ErroTransformar> {
    let c = p(0.3, 0.28, 0.72);
    let topo = face_em(m, c);
    transformar(
        m,
        &alvo_face(topo),
        girar_em(c, DVec3::Z, graus.to_radians()),
        None,
    )
}

/// As pontas das arestas macias em mm inteiros, em ordem.
fn pontas_macias(m: &ModeloLivre) -> Vec<Vec<[i64; 3]>> {
    let md = m.modelo();
    let mm = |v: Id| (md.p(v) * 1000.0).round().to_array().map(|x| x as i64);
    let mut todas: Vec<Vec<[i64; 3]>> = md
        .edges
        .values()
        .filter(|e| e.soft)
        .map(|e| {
            let mut par = vec![mm(e.a), mm(e.b)];
            par.sort();
            par
        })
        .collect();
    todas.sort();
    todas
}

#[test]
fn d1_um_canto_do_topo_sobe() {
    for (x, y, vol) in [
        (0.6, 0.56, 0.253120),
        (0.0, 0.0, 0.253120),
        (0.6, 0.0, 0.247520),
        (0.0, 0.56, 0.247520),
    ] {
        let mut m = caixa_do_programa();
        let r = mover_ponta(&mut m, p(x, y, 0.72), p(0.0, 0.0, 0.1));
        aceito(&m, r, (1, (8, 13, 7), vol), &format!("({x}; {y})"));
        // a diagonal do topo vai sempre de (0; 0) a (600; 560)
        let z = |a: f64, b: f64| if (a, b) == (x, y) { 820 } else { 720 };
        let esperada = vec![[0, 0, z(0.0, 0.0)], [600, 560, z(0.6, 0.56)]];
        assert_eq!(pontas_macias(&m), vec![esperada]);
        assert!(fechado(&m));
    }
}

#[test]
fn d1b_um_canto_nas_tres_direcoes_dobra_tres_faces() {
    for (x, y, vol) in [
        (0.6, 0.56, 0.258080),
        (0.0, 0.0, 0.233600),
        (0.6, 0.0, 0.247840),
        (0.0, 0.56, 0.244960),
    ] {
        let mut m = caixa_do_programa();
        let r = mover_ponta(&mut m, p(x, y, 0.72), p(0.05, 0.05, 0.05));
        aceito(&m, r, (3, (8, 15, 9), vol), &format!("({x}; {y})"));
        assert!(fechado(&m));
    }
}

#[test]
fn d1c_o_canto_desce_ate_a_base_e_depois_dela() {
    let q = p(0.6, 0.0, 0.72);
    for (d, erro) in [
        (0.72, ErroTransformar::Colapsa),
        (0.8, ErroTransformar::Encosta),
    ] {
        recusado(
            caixa_do_programa(),
            |m| mover_ponta(m, q, p(0.0, 0.0, -d)),
            erro,
            "desce",
        );
    }
}

#[test]
fn d1d_sobe_e_desce_e_a_macia_fica() {
    let mut m = caixa_do_programa();
    mover_ponta(&mut m, p(0.6, 0.56, 0.72), p(0.0, 0.0, 0.1)).expect("sobe");
    let r = mover_ponta(&mut m, p(0.6, 0.56, 0.82), p(0.0, 0.0, -0.1));
    aceito(&m, r, (0, (8, 13, 7), 0.241920), "desce");
    assert_eq!(macias(&m), 1);
}

#[test]
fn d2_aresta_de_cima_da_frente() {
    let c = p(0.2, 0.0, 0.72);
    let giro = |g: f64| girar_em(c, DVec3::Z, g.to_radians());
    let levar = |m: &mut ModeloLivre, t: DMat4| {
        let a = aresta_entre(m, p(0.0, 0.0, 0.72), p(0.6, 0.0, 0.72));
        transformar(m, &[AlvoRef::Aresta(a)], t, None)
    };
    for (nome, t, esperado) in [
        ("+100 em X", trans(0.1, 0.0, 0.0), (2, (8, 14, 8), 0.241920)),
        ("giro de 90", giro(90.0), (3, (8, 15, 9), 0.161280)),
        (
            "dobro em X",
            escalar_em(c, p(2.0, 1.0, 1.0)),
            (2, (8, 14, 8), 0.322560),
        ),
    ] {
        let mut m = caixa_do_programa();
        let r = levar(&mut m, t);
        aceito(&m, r, esperado, nome);
        assert!(fechado(&m));
    }
    recusado(
        caixa_do_programa(),
        |m| levar(m, giro(-90.0)),
        ErroTransformar::Encosta,
        "giro de -90",
    );
}

#[test]
fn d3_topo_girado_em_z_pelo_centro() {
    for (graus, vol) in [
        (20.0, 0.251832),
        (-20.0, 0.222282),
        (120.0, 0.158372),
        (-60.0, 0.164188),
        (136.0, 0.133282),
        (-85.0, 0.125273),
    ] {
        let mut m = caixa_do_programa();
        let r = girar_o_topo(&mut m, graus);
        aceito(&m, r, (4, (8, 16, 10), vol), &format!("{graus}"));
        assert_eq!(macias(&m), 4);
        assert!(fechado(&m));
    }
    for graus in [137.0, 150.0, 180.0, -87.0, -90.0] {
        recusado(
            caixa_do_programa(),
            |m| girar_o_topo(m, graus),
            ErroTransformar::Encosta,
            &format!("{graus}"),
        );
    }
}

/// Painel de 600 x 400 x 18 mm e, 10 mm abaixo, outra caixa do mesmo grupo (500 x 300, recuada 50).
fn painel_sobre_caixa() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    let mut polys = csg::prism(&rect(0.0, 0.0, 0.6, 0.4, 0.0), p(0.0, 0.0, 0.018), None);
    polys.extend(csg::prism(
        &rect(0.05, 0.05, 0.5, 0.3, -0.11),
        p(0.0, 0.0, 0.1),
        None,
    ));
    m.operar(None, |m| csg::to_group(m, &polys, "p"))
        .expect("o painel");
    m
}

#[test]
fn d4_painel_fino_com_outra_caixa_10_mm_abaixo() {
    for (x, y, vol) in [
        (0.6, 0.4, 0.027320),
        (0.0, 0.0, 0.027320),
        (0.6, 0.0, 0.023320),
        (0.0, 0.4, 0.023320),
    ] {
        let mut m = painel_sobre_caixa();
        let r = mover_ponta(&mut m, p(x, y, 0.018), p(0.0, 0.0, 0.1));
        aceito(
            &m,
            r,
            (1, (16, 25, 13), vol),
            &format!("o topo em ({x}; {y})"),
        );
    }
    // a base desce sobre a caixa de baixo, recuada 50: o limite depende do canto, porque a diagonal é fixa
    for (x, y, d, vol) in [
        (0.6, 0.4, 0.0125, Some(0.019820)),
        (0.0, 0.0, 0.0125, Some(0.019820)),
        (0.6, 0.4, 0.013, None),
        (0.6, 0.0, 0.010, Some(0.020120)),
        (0.0, 0.4, 0.010, Some(0.020120)),
        (0.6, 0.0, 0.012, None),
    ] {
        let mut m = painel_sobre_caixa();
        let r = mover_ponta(&mut m, p(x, y, 0.0), p(0.0, 0.0, -d));
        match vol {
            Some(vol) => aceito(
                &m,
                r,
                (1, (16, 25, 13), vol),
                &format!("a base em ({x}; {y})"),
            ),
            None => assert_eq!(r, Err(ErroTransformar::Encosta), "a base em ({x}; {y})"),
        }
    }
}

#[test]
fn d5_face_com_desenho_dentro() {
    recusado(
        caixa_com_retangulo_no_topo().0,
        |m| mover_ponta(m, p(0.6, 0.56, 0.72), p(0.0, 0.0, 0.1)),
        ErroTransformar::EntortaComFuro,
        "o canto do topo com um retângulo dentro",
    );
    let (mut m, _) = caixa_com_retangulo_no_topo();
    let com_furo = m.modelo().faces.iter().find(|(_, f)| !f.holes.is_empty());
    let anel = *com_furo.expect("o anel").0;
    let giro = girar_em(p(0.3, 0.28, 0.72), DVec3::Z, 20f64.to_radians());
    let r = transformar(&mut m, &alvo_face(anel), giro, None);
    aceito(&m, r, (4, (12, 20, 11), 0.251832), "o anel girado 20");
    let (mut m, _) = caixa_com_retangulo_no_topo();
    let r = mover_ponta(&mut m, p(0.6, 0.56, 0.0), p(0.0, 0.0, -0.1));
    aceito(&m, r, (1, (12, 17, 8), 0.247520), "o canto da base");
}

#[test]
fn d5b_g4b_do_girar_o_anel_gira_em_torno_de_outro_ponto() {
    // a cena da G4b (girar_escala_livre.rs): retângulo de 100 x 100 mm em (50; 200) no topo, e o anel girado 20° em
    // torno de (400; 250), onde o Girar põe o centro. A G4b só confere a contagem; aqui, também o volume (com o furo).
    let mut m = caixa_do_programa();
    let g = grupo_de(&m, face_em(&m, p(0.3, 0.28, 0.72)));
    desenho::desenhar_retangulo(&mut m, g, rect(0.05, 0.2, 0.1, 0.1, 0.72), None)
        .expect("o retângulo entra");
    let anel = *m
        .modelo()
        .faces
        .iter()
        .find(|(_, f)| !f.holes.is_empty())
        .expect("o anel")
        .0;
    let giro = girar_em(p(0.4, 0.25, 0.72), DVec3::Z, 20f64.to_radians());
    let r = transformar(&mut m, &alvo_face(anel), giro, None);
    aceito(&m, r, (4, (12, 20, 11), 0.251832), "a G4b");
}

#[test]
fn d6_folha_de_tres_retangulos() {
    let folha = || {
        let mut m = ModeloLivre::novo();
        for i in 0..3 {
            let r = rect(0.3 * i as f64, 0.0, 0.3, 0.4, 0.0);
            desenho::desenhar_retangulo(&mut m, None, r, None).expect("um retângulo");
        }
        m
    };
    for (dx, erro) in [
        (0.3, ErroTransformar::Colapsa),
        (0.45, ErroTransformar::Encosta),
    ] {
        let levar = |m: &mut ModeloLivre| {
            let a = aresta_entre(m, p(0.0, 0.0, 0.0), p(0.0, 0.4, 0.0));
            transformar(m, &[AlvoRef::Aresta(a)], trans(dx, 0.0, 0.0), None)
        };
        recusado(folha(), levar, erro, "a aresta de fora por cima do vizinho");
    }
    let mut m = folha();
    let r = mover_ponta(&mut m, p(0.0, 0.0, 0.0), p(0.0, 0.0, 0.1)).expect("a ponta sobe");
    assert_eq!((r.dobradas, contagem(&m)), (1, (8, 11, 4)));
    conferir_inteiro(&m);
}

/// Uma folha solta em U: 500 x 400, braços de 100, vão de 300.
fn folha_em_u() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    let u = [
        p(0.0, 0.0, 0.0),
        p(0.5, 0.0, 0.0),
        p(0.5, 0.4, 0.0),
        p(0.4, 0.4, 0.0),
        p(0.4, 0.1, 0.0),
        p(0.1, 0.1, 0.0),
        p(0.1, 0.4, 0.0),
        p(0.0, 0.4, 0.0),
    ];
    for i in 0..8 {
        desenho::desenhar_linha(&mut m, None, u[i], u[(i + 1) % 8], None).expect("um lado do U");
    }
    assert_eq!(contagem(&m), (8, 8, 1));
    m
}

#[test]
fn d7_a_face_dobrada_nao_atravessa_ela_mesma() {
    // a ponta do braço esquerdo fica em pé (90° em Y), com o meio em (x; 0,25; 0)
    let levar = |m: &mut ModeloLivre, x: f64| {
        let a = aresta_entre(m, p(0.0, 0.4, 0.0), p(0.1, 0.4, 0.0));
        let c = p(0.05, 0.4, 0.0);
        let em_pe = girar_em(c, DVec3::Y, 90f64.to_radians());
        let t = DMat4::from_translation(p(x, 0.25, 0.0) - c) * em_pe;
        transformar(m, &[AlvoRef::Aresta(a)], t, None)
    };
    recusado(
        folha_em_u(),
        |m| levar(m, 0.45),
        ErroTransformar::Encosta,
        "através do outro braço",
    );
    let mut m = folha_em_u();
    assert_eq!(levar(&mut m, 0.25).expect("no vão").dobradas, 1);
    assert_eq!((contagem(&m), macias(&m)), ((8, 13, 6), 5));
    conferir_inteiro(&m);
}

#[test]
fn d7b_a_dobra_e_a_das_posicoes_antigas_e_e_ela_que_se_confere() {
    // o canto (600; 0) da folha passa por cima da diagonal: nas posições novas o contorno é um dardo, e a triangulação
    // delas cortaria pelo outro lado
    let folha = || {
        let mut m = ModeloLivre::novo();
        let r = rect(0.0, 0.0, 0.6, 0.56, 0.0);
        desenho::desenhar_retangulo(&mut m, None, r, None).expect("a folha");
        m
    };
    let q = p(0.6, 0.0, 0.0);
    let d = p(0.2, 0.4, 0.1) - q;
    let mut m = folha();
    let r = mover_ponta(&mut m, q, d).expect("por cima da diagonal");
    assert_eq!((r.dobradas, contagem(&m)), (1, (4, 5, 2)));
    assert_eq!(pontas_macias(&m), vec![vec![[0, 0, 0], [600, 560, 0]]]);
    conferir_inteiro(&m);
    // uma caixinha de 20 mm no meio do triângulo que sobe: só a dobra certa passa por ela
    let mut m = folha();
    let o = p(0.256, 0.31, 0.023);
    caixa_desenhada(&mut m, o, 0.02, 0.02, 0.02);
    recusado(
        m,
        |m| mover_ponta(m, q, d),
        ErroTransformar::Encosta,
        "através da caixinha",
    );
}

/// A caixa do programa com uma aleta: um triângulo em pé sobre a diagonal do topo, de (0; 0) a (600; 560), sem partir o
/// topo (o desenho partiria: por isso é feita à mão).
fn caixa_com_aleta() -> ModeloLivre {
    let mut m = caixa_do_programa();
    let g = grupo_de(&m, face_em(&m, p(0.3, 0.28, 0.72)));
    let a = vertice_em(&m, p(0.0, 0.0, 0.72));
    let b = vertice_em(&m, p(0.6, 0.56, 0.72));
    m.operar(None, |r| {
        let c = r.next_id + 1;
        r.next_id += 5;
        let ponto = Vertex {
            p: p(0.3, 0.28, 1.0),
            group: g,
        };
        r.vertices.insert(c, ponto);
        for (id, a, b) in [(c + 1, a, b), (c + 2, b, c), (c + 3, c, a)] {
            r.edges.insert(
                id,
                Edge {
                    a,
                    b,
                    group: g,
                    ..Default::default()
                },
            );
        }
        let aleta = Face {
            outer: vec![a, b, c],
            group: g,
            ..Default::default()
        };
        r.faces.insert(c + 4, aleta);
        Ok(())
    })
    .expect("a aleta");
    m
}

#[test]
fn d8_a_diagonal_que_ja_e_aresta_recusa_como_entorta() {
    recusado(
        caixa_com_aleta(),
        |m| mover_ponta(m, p(0.6, 0.0, 0.72), p(0.0, 0.0, 0.1)),
        ErroTransformar::Entorta,
        "a aleta sobre a diagonal",
    );
}

#[test]
fn d9_a_face_com_ponto_de_emenda_dobra() {
    let mut desenhada = ModeloLivre::novo();
    caixa_desenhada(&mut desenhada, p(0.0, 0.0, 0.0), 0.6, 0.56, 0.72);
    for (nome, mut m, vol) in [
        ("a caixa desenhada", desenhada, 0.231120),
        ("a caixa do programa", caixa_do_programa(), 0.238320),
    ] {
        let g = grupo_de(&m, face_em(&m, p(0.3, 0.28, 0.72)));
        let (a, b) = (p(0.3, 0.0, 0.72), p(0.3, 0.56, 0.72));
        desenho::desenhar_linha(&mut m, g, a, b, None).expect("a linha");
        assert_eq!(contagem(&m), (10, 15, 7));
        let r = mover_ponta(&mut m, p(0.6, 0.0, 0.72), p(0.0, 0.1, 0.0));
        aceito(&m, r, (1, (10, 17, 9), vol), nome);
        assert!(fechado(&m));
    }
}

#[test]
fn d9b_o_contorno_que_a_triangulacao_sozinha_erra() {
    let (h, y) = (0.7199999999999999, 3.441911658684142e-18);
    let c = [
        p(0.0, 0.0, h),
        p(0.0, 0.0, 0.08),
        p(0.62, y, 0.08),
        p(0.62, y, h),
        p(0.08, 0.0, 0.72),
    ];
    assert_eq!(geom::triangulate(&c, &[], geom::newell(&c)).len(), 5);
    let mut m = ModeloLivre::novo();
    m.operar(None, |r| {
        let v = r.next_id + 1;
        r.next_id += 12;
        for i in 0..5 {
            let ponto = Vertex {
                p: c[i as usize],
                group: None,
            };
            r.vertices.insert(v + i, ponto);
            let lado = Edge {
                a: v + i,
                b: v + (i + 1) % 5,
                ..Default::default()
            };
            r.edges.insert(v + 5 + i, lado);
        }
        let folha = Face {
            outer: (v..v + 5).collect(),
            ..Default::default()
        };
        r.faces.insert(v + 10, folha);
        Ok(())
    })
    .expect("a folha");
    let r = mover_ponta(&mut m, c[2], p(0.0, 0.1, 0.0)).expect("dobra");
    assert_eq!((r.dobradas, contagem(&m)), (1, (5, 7, 3)));
    conferir_inteiro(&m);
}

#[test]
fn d10_triangulo_sem_largura_colapsa() {
    let folha = || {
        let mut m = ModeloLivre::novo();
        let r = rect(0.0, 0.0, 0.6, 0.56, 0.0);
        desenho::desenhar_retangulo(&mut m, None, r, None).expect("a folha");
        m
    };
    // o canto vai ao meio da diagonal, 5 µm acima dela: o triângulo teria 2,5 µm de largura (o mínimo é 10)
    let q = p(0.6, 0.0, 0.0);
    recusado(
        folha(),
        |m| mover_ponta(m, q, p(0.3, 0.28, 0.000005) - q),
        ErroTransformar::Colapsa,
        "a 5 µm da diagonal",
    );
    // 2 µm de altura: a face continua plana (B6) e nada dobra
    let mut m = folha();
    let r = mover_ponta(&mut m, q, p(0.0, 0.0, 0.000002)).expect("2 µm");
    assert_eq!((r.dobradas, contagem(&m)), (0, (4, 4, 1)));
}

#[test]
fn d11_circulo_e_cilindro_de_24_lados() {
    let circulo = || {
        let mut m = ModeloLivre::novo();
        let (o, n, u) = (DVec3::ZERO, DVec3::Z, DVec3::X);
        desenho::desenhar_circulo(&mut m, None, o, n, u, 0.05, 24, None).expect("o círculo");
        m
    };
    let com_curva = |m: &ModeloLivre| {
        let arestas = m.modelo().edges.values();
        arestas.filter(|e| e.curve.is_some()).count()
    };
    let mut m = circulo();
    let r = mover_ponta(&mut m, p(0.05, 0.0, 0.0), p(0.0, 0.0, 0.01)).expect("a ponta sobe");
    assert_eq!(
        (r.dobradas, contagem(&m), com_curva(&m)),
        (1, (24, 45, 22), 0)
    );
    conferir_inteiro(&m);
    let mut m = circulo();
    let f = *m.modelo().faces.keys().next().expect("a face");
    let sobe = if m.modelo().normal(f).z > 0.0 {
        0.1
    } else {
        -0.1
    };
    puxar(&mut m, f, sobe, None).expect("o cilindro");
    let r = mover_ponta(&mut m, p(0.05, 0.0, 0.1), p(0.0, 0.0, 0.01));
    aceito(&m, r, (1, (48, 93, 47), 0.000777162), "o cilindro");
    assert!(fechado(&m));
    assert_eq!(com_curva(&m), 24, "o círculo de baixo continua círculo");
}

#[test]
fn d12_a_dobra_guarda_o_material_e_o_id_e_larga_o_que_e_por_canto() {
    let mut m = caixa_do_programa();
    let topo = face_em(&m, p(0.3, 0.28, 0.72));
    let g = grupo_de(&m, topo);
    m.operar(None, |r| {
        r.materials.insert("Azul".into(), Default::default());
        let f = r.faces.get_mut(&topo).expect("o topo");
        f.material = Some("Azul".into());
        f.vcol = Some(FaceColors {
            outer: vec![[1.0, 0.0, 0.0, 1.0]; 4],
            holes: vec![],
        });
        Ok(())
    })
    .expect("pinta");
    let antes: Vec<Id> = m.modelo().faces.keys().copied().collect();
    mover_ponta(&mut m, p(0.6, 0.0, 0.72), p(0.0, 0.0, 0.1)).expect("sobe");
    let md = m.modelo();
    assert!(
        antes.iter().all(|f| md.faces.contains_key(f)),
        "nenhum id de face some"
    );
    let azul = |f: &&Face| f.material.as_deref() == Some("Azul");
    assert!(azul(&&md.faces[&topo]));
    assert_eq!(md.faces.values().filter(azul).count(), 2);
    for f in md.faces.values().filter(azul) {
        assert_eq!((f.outer.len(), f.group), (3, g));
        assert!(f.uv.is_none() && f.vcol.is_none() && f.uv2.is_none());
    }
}

#[test]
fn d13_a_peca_dobrada_se_separa_e_se_copia_com_as_macias() {
    // duas caixas de 300 no mesmo grupo, a 100 mm; a segunda tem um canto alto e anda até encostar na primeira
    let mut m = ModeloLivre::novo();
    let mut polys = csg::prism(&rect(0.0, 0.0, 0.3, 0.3, 0.0), p(0.0, 0.0, 0.3), None);
    polys.extend(csg::prism(
        &rect(0.4, 0.0, 0.3, 0.3, 0.0),
        p(0.0, 0.0, 0.3),
        None,
    ));
    m.operar(None, |m| csg::to_group(m, &polys, "d"))
        .expect("as caixas");
    let r = mover_ponta(&mut m, p(0.7, 0.3, 0.3), p(0.02, 0.03, 0.05)).expect("dobra");
    assert_eq!((r.dobradas, contagem(&m), macias(&m)), (3, (16, 27, 15), 3));
    let faces = m.modelo().faces.keys();
    let segunda: Vec<AlvoRef> = faces
        .filter(|f| m.modelo().center(**f).x > 0.35)
        .map(|f| AlvoRef::Face(*f))
        .collect();
    assert_eq!(segunda.len(), 9);
    assert_eq!(
        previa(&m, &segunda).segmentos.len(),
        12,
        "a prévia não mostra a macia"
    );
    let r = transformar(&mut m, &segunda, trans(-0.1, 0.0, 0.0), None).expect("encosta");
    assert_eq!((r.separadas, r.dobradas, macias(&m)), (1, 0, 3));
    conferir_inteiro(&m);
    let c = copiar(&mut m, &segunda, trans(1.0, 0.0, 0.0), None).expect("copia");
    assert_eq!((c.alvos.len(), macias(&m)), (9, 6));
    conferir_inteiro(&m);
}

#[test]
fn d14_linha_solta_grupo_vizinho_e_prazo() {
    let canto = p(0.6, 0.0, 0.72);
    let mut m = caixa_do_programa();
    let g = grupo_de(&m, face_em(&m, p(0.3, 0.28, 0.72)));
    let (a, b) = (p(0.2, 0.2, 0.72), p(0.4, 0.2, 0.72));
    desenho::desenhar_linha(&mut m, g, a, b, None).expect("a linha");
    let sobe = |m: &mut ModeloLivre| mover_ponta(m, canto, p(0.0, 0.0, 0.1));
    recusado(
        m,
        sobe,
        ErroTransformar::LinhaSolta,
        "com uma linha no topo que dobra",
    );
    // outro grupo encostado na caixa: o canto entra nele, e nada dele muda
    let mut m = caixa_do_programa();
    let polys = csg::prism(&rect(0.6, 0.0, 0.3, 0.3, 0.0), p(0.0, 0.0, 0.72), None);
    let vizinho = m
        .operar(None, |m| csg::to_group(m, &polys, "v"))
        .expect("o vizinho");
    let dele = |m: &ModeloLivre| -> Vec<String> {
        let mut c = m.modelo().clone();
        c.vertices.retain(|_, v| v.group == Some(vizinho));
        c.faces.retain(|_, f| f.group == Some(vizinho));
        vec![format!("{:?} {:?}", c.vertices, c.faces)]
    };
    let antes = dele(&m);
    let vertices = m.modelo().vertices.iter();
    let v = *vertices
        .filter(|(_, v)| v.group != Some(vizinho) && v.p.distance(canto) < 1e-9)
        .map(|(id, _)| id)
        .next()
        .expect("o canto da caixa");
    let r = transformar(&mut m, &[AlvoRef::Vertice(v)], trans(0.1, 0.1, 0.0), None);
    assert_eq!(r.expect("grupos não se enxergam").dobradas, 2);
    assert_eq!(dele(&m), antes);
    conferir_inteiro(&m);
    let zero = Some(std::time::Duration::ZERO);
    recusado(
        caixa_do_programa(),
        |m| {
            let v = vertice_em(m, canto);
            transformar(m, &[AlvoRef::Vertice(v)], trans(0.0, 0.0, 0.1), zero)
        },
        ErroTransformar::Livre(ErroLivre::PrazoEstourado),
        "o prazo vencido",
    );
}

#[test]
fn d15_o_puxar_depois_da_dobra_deixa_solido_ou_recusa() {
    let mut m = caixa_do_programa();
    mover_ponta(&mut m, p(0.6, 0.56, 0.72), p(0.05, 0.05, 0.1)).expect("dobra três");
    let faces: Vec<Id> = m.modelo().faces.keys().copied().collect();
    let mut aceitos = 0;
    for f in faces {
        for d in [0.03, -0.03, 0.2, -0.2] {
            let mut c = m.clone();
            if puxar(&mut c, f, d, None).is_ok() {
                aceitos += 1;
                assert!(fechado(&c) && volume(&c) > 0.0, "a face {f} puxada {d}");
                conferir_inteiro(&c);
            }
        }
    }
    assert_eq!(aceitos, 26);
}

#[test]
fn d16_peca_em_l() {
    for (q, d, esperado) in [
        (
            p(0.3, 0.0, 0.3),
            p(0.03, 0.04, 0.05),
            (3, (12, 23, 13), 0.081450),
        ),
        (
            p(0.6, 0.3, 0.0),
            p(0.03, 0.04, 0.05),
            (3, (12, 23, 13), 0.080250),
        ),
        (
            p(0.0, 0.3, 0.0),
            p(0.0, 0.0, -0.35),
            (1, (12, 19, 9), 0.091500),
        ),
        (
            p(0.0, 0.0, 0.0),
            p(0.0, 0.05, 0.0),
            (1, (12, 21, 11), 0.076500),
        ),
    ] {
        let mut m = perfil_em_l();
        let r = mover_ponta(&mut m, q, d);
        aceito(&m, r, esperado, &format!("{q:?}"));
        assert!(fechado(&m));
    }
    let q = p(0.3, 0.3, 0.3);
    let desce = |m: &mut ModeloLivre| mover_ponta(m, q, p(0.0, 0.0, -0.35));
    recusado(
        perfil_em_l(),
        desce,
        ErroTransformar::Encosta,
        "o canto de dentro atravessa a base",
    );
}

#[test]
fn d17_a_face_dobrada_apagada_nao_deixa_linha_escondida() {
    // a tampa dobrada se apaga em dois cliques: com uma parte, a macia é a borda dela e aparece; sem nenhuma, ela sai
    let q = p(0.6, 0.0, 0.72);
    let mut m = caixa_do_programa();
    mover_ponta(&mut m, q, p(0.0, 0.0, 0.1)).expect("sobe");
    let g = grupo_de(&m, face_em(&m, p(0.3, 0.0, 0.36)));
    let faces = m.modelo().faces.iter();
    let topo: Vec<Id> = faces
        .filter(|(_, f)| f.outer.len() == 3)
        .map(|(id, _)| *id)
        .collect();
    assert_eq!((topo.len(), macias(&m)), (2, 1));
    desenho::apagar(&mut m, &alvo_face(topo[0]), None).expect("uma parte");
    assert_eq!((contagem(&m), macias(&m)), ((8, 13, 6), 0));
    let r = desenho::apagar(&mut m, &alvo_face(topo[1]), None).expect("a outra");
    assert_eq!((contagem(&m), r.arestas.len()), ((8, 13, 5), 0));
    // de uma vez só: a linha de dentro vai junto
    let mut m = caixa_do_programa();
    mover_ponta(&mut m, q, p(0.0, 0.0, 0.1)).expect("sobe");
    let topo: Vec<AlvoRef> = topo.into_iter().map(AlvoRef::Face).collect();
    let r = desenho::apagar(&mut m, &topo, None).expect("as duas");
    assert_eq!((contagem(&m), r.arestas.len()), ((8, 12, 5), 1));
    // a tampa nova pela outra diagonal: o canto desce sem esbarrar numa linha que ninguém vê
    let (a, b) = (p(0.6, 0.0, 0.82), p(0.0, 0.56, 0.72));
    desenho::desenhar_linha(&mut m, g, a, b, None).expect("a tampa nova");
    assert_eq!(contagem(&m), (8, 13, 7));
    mover_ponta(&mut m, a, p(0.0, 0.0, -0.1)).expect("desce");
    assert!(fechado(&m));
}

/// O cilindro como o programa cria: círculo de 24 lados de raio 50 mm, puxado 100 mm.
fn cilindro_do_programa() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    desenho::desenhar_circulo(
        &mut m,
        None,
        DVec3::ZERO,
        DVec3::Z,
        DVec3::X,
        0.05,
        24,
        None,
    )
    .expect("o círculo");
    let f = *m.modelo().faces.keys().next().expect("a face");
    let sobe = if m.modelo().normal(f).z > 0.0 {
        0.1
    } else {
        -0.1
    };
    puxar(&mut m, f, sobe, None).expect("o cilindro");
    m
}

/// As faces laterais do cilindro: as que não são tampa, com a normal na horizontal.
fn laterais(m: &ModeloLivre) -> Vec<Id> {
    let md = m.modelo();
    md.faces
        .keys()
        .copied()
        .filter(|f| md.normal(*f).z.abs() < 1e-9)
        .collect()
}

/// Quantas faces usam cada aresta, pelo par de pontas (sem ordem).
fn faces_por_aresta(m: &ModeloLivre) -> BTreeMap<(Id, Id), usize> {
    let mut usos = BTreeMap::new();
    for f in m.modelo().faces.values() {
        for anel in std::iter::once(&f.outer).chain(f.holes.iter()) {
            for i in 0..anel.len() {
                let (a, b) = (anel[i], anel[(i + 1) % anel.len()]);
                *usos.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
    }
    usos
}

/// As arestas verticais que se escolhem, como (ponta de baixo, ponta de cima).
fn verticais_escolheveis(m: &ModeloLivre) -> Vec<(DVec3, DVec3)> {
    AlvosLivres::de_modelo(m)
        .arestas_escolheveis()
        .filter(|a| (a.a.x - a.b.x).abs() < 1e-9 && (a.a.y - a.b.y).abs() < 1e-9)
        .map(|a| {
            if a.a.z < a.b.z {
                (a.a, a.b)
            } else {
                (a.b, a.a)
            }
        })
        .collect()
}

#[test]
fn d18_cilindro_apagar_uma_lateral_deixa_as_duas_bordas_escolheveis() {
    // as duas verticais da lateral apagada ficam com uma face só: viram borda (não macias) e se escolhem; as outras 22
    // seguem macias, cada uma entre duas faces
    let mut m = cilindro_do_programa();
    assert_eq!((contagem(&m), macias(&m)), ((48, 72, 26), 24));
    let lat = laterais(&m);
    assert_eq!(lat.len(), 24);
    let de_baixo: Vec<DVec3> = m
        .modelo()
        .pts(&m.modelo().faces[&lat[0]].outer)
        .into_iter()
        .filter(|q| q.z.abs() < 1e-9)
        .collect();
    assert_eq!(de_baixo.len(), 2);
    desenho::apagar(&mut m, &alvo_face(lat[0]), None).expect("uma lateral");
    assert_eq!((contagem(&m), macias(&m)), ((48, 72, 25), 22));
    let usos = faces_por_aresta(&m);
    let entre_duas = m.modelo().edges.values().filter(|e| e.soft).all(|e| {
        usos.get(&(e.a.min(e.b), e.a.max(e.b)))
            .copied()
            .unwrap_or(0)
            >= 2
    });
    assert!(entre_duas, "uma aresta macia ficou com menos de duas faces");
    let bordas = verticais_escolheveis(&m);
    assert_eq!(bordas.len(), 2, "as duas verticais da lateral apagada");
    for (base, _) in &bordas {
        assert!(
            de_baixo.iter().any(|q| q.distance(*base) < 1e-9),
            "{base:?} não é ponta da lateral apagada"
        );
    }
}

#[test]
fn d19_cilindro_apagadas_as_laterais_nao_sobra_vertical_nem_macia() {
    // as 24 laterais saem com as 24 verticais; as duas tampas continuam, cada uma com o círculo de 24 lados
    let mut m = cilindro_do_programa();
    let lat: Vec<AlvoRef> = laterais(&m).into_iter().map(AlvoRef::Face).collect();
    let r = desenho::apagar(&mut m, &lat, None).expect("as laterais");
    assert_eq!((r.faces.len(), r.arestas.len()), (24, 24));
    assert_eq!((contagem(&m), macias(&m)), ((48, 48, 2), 0));
    assert!(verticais_escolheveis(&m).is_empty(), "sobrou vertical");
    let lados: Vec<usize> = m.modelo().faces.values().map(|f| f.outer.len()).collect();
    assert_eq!(lados, vec![24, 24]);
}

#[test]
fn d20_caixa_sem_dobra_apagar_uma_face_da_as_mesmas_contagens() {
    // a caixa do programa não tem dobra nem macia: uma lateral sai e a conta é a de antes do conserto
    let mut m = caixa_do_programa();
    assert_eq!((contagem(&m), macias(&m)), ((8, 12, 6), 0));
    let f = face_em(&m, p(0.6, 0.28, 0.36));
    desenho::apagar(&mut m, &alvo_face(f), None).expect("a face");
    assert_eq!((contagem(&m), macias(&m)), ((8, 12, 5), 0));
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "tempos medidos em release: cargo test --release"
)]
fn tempo_em_release_um_canto_com_tres_dobras_em_770_caixas() {
    // 770 caixas soltas (20.020 entidades): um canto anda nas três direções e dobra três faces. Meta: 150 ms.
    let mut m = ModeloLivre::novo();
    for i in 0..770i64 {
        let o = p((i % 35) as f64 * 0.6, (i / 35) as f64 * 0.6, 0.0);
        caixa_desenhada(&mut m, o, 0.3, 0.3, 0.3);
    }
    let mut tempos: Vec<f64> = (0..5)
        .map(|_| {
            let mut n = m.clone();
            let t0 = std::time::Instant::now();
            let r = mover_ponta(&mut n, p(0.3, 0.3, 0.3), p(0.03, 0.04, 0.05)).expect("dobra");
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            assert_eq!((r.dobradas, macias(&n)), (3, 3));
            ms
        })
        .collect();
    tempos.sort_by(f64::total_cmp);
    println!(
        "um canto com três dobras: mediana {:.1} ms, máximo {:.1} ms",
        tempos[2], tempos[4]
    );
    assert!(
        tempos[2] <= 150.0,
        "um canto com três dobras: {:.1} ms",
        tempos[2]
    );
}
