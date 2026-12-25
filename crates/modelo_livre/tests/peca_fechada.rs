//! Conferência de peça fechada (etapa 2E, parte 3): as provas P1 a P30 do contrato 2E-3 (P26 a P30 na rodada 2 do PR 3),
//! com valores calculados à mão.
//! Metros e m³. Caixas feitas como na sonda: retângulo desenhado, puxado e agrupado.

use std::collections::BTreeSet;
use std::f64::consts::PI;
use std::time::{Duration, Instant};

use glam::{DMat4, DVec3};
use modelo_livre::desenho;
use modelo_livre::peca_fechada::{DefeitoDaPeca, PecaFechada, area_pelo_contorno, conferir};
use modelo_livre::puxar::puxar;
use modelo_livre::transformar::transformar;
use modelo_livre::{AlvoRef, ModeloLivre};
use sketchcraft::csg;
use sketchcraft::geom;
use sketchcraft::model::{Face, Id, Model, Vertex};

fn p(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Igual a `esperado` com a tolerância dada.
fn perto(obtido: f64, esperado: f64, tol: f64) -> bool {
    (obtido - esperado).abs() <= tol
}

/// Tolerância relativa de 1e-9 ao caso.
fn tol_rel(esperado: f64) -> f64 {
    1e-9 * esperado.abs()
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

/// Puxa a face para o lado da normal (distância positiva segue a normal em z, como na sonda).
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

/// Une os grupos (csg), e devolve o grupo da união.
fn unir(m: &mut ModeloLivre, grupos: &[Id]) -> Id {
    let mut saida = Vec::new();
    m.operar(None, |x| {
        saida = csg::solid(x, "union", grupos)?;
        Ok(())
    })
    .expect("união");
    saida[0]
}

/// Vira as faces com `Face::reverse`, por `operar`.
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

/// Uma face do modelo que tem furo (o topo ou a base da caixa com furo passante).
fn face_com_furo(m: &ModeloLivre) -> Id {
    m.modelo()
        .faces
        .iter()
        .find(|(_, f)| !f.holes.is_empty())
        .map(|(id, _)| *id)
        .expect("uma face com furo")
}

/// Caixa 0,6 x 0,5 x 0,7 com furo passante de 0,1 x 0,1 no topo: o retângulo desenhado no topo e puxado −0,7.
fn caixa_com_furo() -> ModeloLivre {
    // Solta, sem grupo: agrupada antes do furo, o topo sai em pedaços sem laço de furo (o da P16 não existiria).
    let mut m = ModeloLivre::novo();
    let base = [
        p(0.0, 0.0, 0.0),
        p(0.6, 0.0, 0.0),
        p(0.6, 0.5, 0.0),
        p(0.0, 0.5, 0.0),
    ];
    let d = desenho::desenhar_retangulo(&mut m, None, base, None).expect("retângulo da caixa");
    puxa(&mut m, d.faces[0], 0.7);
    let furo = [
        p(0.25, 0.2, 0.7),
        p(0.35, 0.2, 0.7),
        p(0.35, 0.3, 0.7),
        p(0.25, 0.3, 0.7),
    ];
    let d = desenho::desenhar_retangulo(&mut m, None, furo, None).expect("retângulo do furo");
    puxa(&mut m, d.faces[0], -0.7);
    m
}

fn conferir_faces(m: &ModeloLivre, faces: &BTreeSet<Id>) -> Result<PecaFechada, DefeitoDaPeca> {
    conferir(m.modelo(), faces)
}

#[test]
fn p1_caixa_fechada_tem_volume_e_nenhuma_virada() {
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let r = conferir_faces(&m, &faces_do(&m, g)).expect("peça fechada");
    assert!(
        perto(r.volume_m3, 0.21, tol_rel(0.21)),
        "volume {}",
        r.volume_m3
    );
    assert!(r.viradas.is_empty());
}

#[test]
fn p2_faces_viradas_entram_em_viradas() {
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let fs = faces_do(&m, g);
    let base = face_com_normal(&m, &fs, p(0.0, 0.0, -1.0));
    virar(&mut m, &[base]);
    let r = conferir_faces(&m, &fs).expect("peça fechada");
    assert!(perto(r.volume_m3, 0.21, tol_rel(0.21)));
    assert_eq!(r.viradas, BTreeSet::from([base]));

    // Cinco viradas: as cinco, e a que sobrou fica de fora.
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let fs = faces_do(&m, g);
    let topo = face_com_normal(&m, &fs, p(0.0, 0.0, 1.0));
    let cinco: Vec<Id> = fs.iter().copied().filter(|f| *f != topo).collect();
    virar(&mut m, &cinco);
    let r = conferir_faces(&m, &fs).expect("peça fechada");
    assert!(perto(r.volume_m3, 0.21, tol_rel(0.21)));
    assert_eq!(r.viradas, cinco.iter().copied().collect::<BTreeSet<Id>>());

    // Seis viradas: as seis.
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let fs = faces_do(&m, g);
    let todas: Vec<Id> = fs.iter().copied().collect();
    virar(&mut m, &todas);
    let r = conferir_faces(&m, &fs).expect("peça fechada");
    assert!(perto(r.volume_m3, 0.21, tol_rel(0.21)));
    assert_eq!(r.viradas, fs);
}

#[test]
fn p3_caixa_longe_da_origem_tem_o_mesmo_volume() {
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m, p(500.0, -300.0, 20.0), [0.6, 0.5, 0.7]);
    let r = conferir_faces(&m, &faces_do(&m, g)).expect("peça fechada");
    assert!(perto(r.volume_m3, 0.21, 1e-9), "volume {}", r.volume_m3);
}

#[test]
fn p4_caixa_com_furo_passante_desconta_o_furo() {
    let m = caixa_com_furo();
    let r = conferir_faces(&m, &ids(&m)).expect("peça fechada com furo");
    assert!(
        perto(r.volume_m3, 0.203, tol_rel(0.203)),
        "volume {}",
        r.volume_m3
    );
}

#[test]
fn p5_cilindro_de_24_lados() {
    let mut m = ModeloLivre::novo();
    let antes = ids(&m);
    let d = desenho::desenhar_circulo(
        &mut m,
        None,
        p(0.0, 0.0, 0.0),
        DVec3::Z,
        DVec3::X,
        0.05,
        24,
        None,
    )
    .expect("círculo");
    puxa(&mut m, d.faces[0], 0.1);
    let g = agrupa(&mut m, &antes);
    let r = conferir_faces(&m, &faces_do(&m, g)).expect("cilindro fechado");
    let esperado = 12.0 * 0.05 * 0.05 * (PI / 12.0).sin() * 0.1;
    assert!(
        perto(r.volume_m3, esperado, tol_rel(esperado)),
        "volume {} esperado {esperado}",
        r.volume_m3
    );
}

#[test]
fn p6_par_que_enganava_a_conta_antiga() {
    let mut m = ModeloLivre::novo();
    let g1 = caixa(&mut m, p(0.2, 0.1, 0.25), [0.1, 0.05, 0.05]);
    let g2 = caixa(&mut m, p(0.25, 0.05, 0.2), [0.15, 0.15, 0.3]);
    let u = unir(&mut m, &[g1, g2]);
    let r = conferir_faces(&m, &faces_do(&m, u)).expect("união fechada");
    assert!(perto(r.volume_m3, 0.006875, 1e-9), "volume {}", r.volume_m3);
}

#[test]
fn p7_caixa_sem_o_topo_e_aberta_e_lista_vazia_e_sem_face() {
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let fs = faces_do(&m, g);
    let topo = face_com_normal(&m, &fs, p(0.0, 0.0, 1.0));
    let sem_topo: BTreeSet<Id> = fs.iter().copied().filter(|f| *f != topo).collect();
    assert_eq!(conferir_faces(&m, &sem_topo), Err(DefeitoDaPeca::Aberta));
    assert_eq!(
        conferir_faces(&m, &BTreeSet::new()),
        Err(DefeitoDaPeca::SemFace)
    );
    assert_eq!(
        conferir_faces(&m, &BTreeSet::from([999_999])),
        Err(DefeitoDaPeca::SemFace)
    );
}

#[test]
fn p8_duas_caixas_que_so_dividem_uma_aresta() {
    let mut m = ModeloLivre::novo();
    let g1 = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let g2 = caixa(&mut m, p(0.6, 0.5, 0.0), [0.6, 0.5, 0.7]);
    let u = unir(&mut m, &[g1, g2]);
    assert_eq!(
        conferir_faces(&m, &faces_do(&m, u)),
        Err(DefeitoDaPeca::ArestaComMais)
    );
}

#[test]
fn p9_duas_caixas_que_so_dividem_um_canto() {
    let mut m = ModeloLivre::novo();
    let g1 = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let g2 = caixa(&mut m, p(0.6, 0.5, 0.7), [0.6, 0.5, 0.7]);
    let u = unir(&mut m, &[g1, g2]);
    assert_eq!(
        conferir_faces(&m, &faces_do(&m, u)),
        Err(DefeitoDaPeca::CantoPartido)
    );
}

#[test]
fn p10_faces_de_duas_caixas_separadas() {
    let mut m = ModeloLivre::novo();
    let g1 = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let g2 = caixa(&mut m, p(2.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let mut todas = faces_do(&m, g1);
    todas.extend(faces_do(&m, g2));
    assert_eq!(
        conferir_faces(&m, &todas),
        Err(DefeitoDaPeca::MaisDeUmaPeca)
    );
}

#[test]
fn p11_caixa_pequena_inteira_por_dentro_e_um_vazio() {
    let mut m = ModeloLivre::novo();
    let grande = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let pequena = caixa(&mut m, p(0.2, 0.2, 0.2), [0.1, 0.1, 0.1]);
    let mut todas = faces_do(&m, grande);
    let fs_pequena = faces_do(&m, pequena);
    todas.extend(fs_pequena.iter().copied());
    let r = conferir_faces(&m, &todas).expect("grande com vazio");
    assert!(
        perto(r.volume_m3, 0.209, tol_rel(0.209)),
        "volume {}",
        r.volume_m3
    );
    assert_eq!(r.viradas, fs_pequena);
}

#[test]
fn p12_caixa_em_l_com_peca_no_vao_e_mais_de_uma_peca() {
    let mut m = ModeloLivre::novo();
    let antes = ids(&m);
    // Piso em L desenhado por seis linhas que fecham o contorno, depois puxado 0,7.
    let l = [
        p(0.0, 0.0, 0.0),
        p(0.6, 0.0, 0.0),
        p(0.6, 0.2, 0.0),
        p(0.2, 0.2, 0.0),
        p(0.2, 0.5, 0.0),
        p(0.0, 0.5, 0.0),
    ];
    for i in 0..l.len() {
        desenho::desenhar_linha(&mut m, None, l[i], l[(i + 1) % l.len()], None)
            .expect("linha do L");
    }
    let piso = ids(&m)
        .difference(&antes)
        .copied()
        .next()
        .expect("face do L");
    puxa(&mut m, piso, 0.7);
    let gl = agrupa(&mut m, &antes);
    let pequena = caixa(&mut m, p(0.3, 0.3, 0.2), [0.1, 0.1, 0.1]);
    let mut todas = faces_do(&m, gl);
    todas.extend(faces_do(&m, pequena));
    assert_eq!(
        conferir_faces(&m, &todas),
        Err(DefeitoDaPeca::MaisDeUmaPeca)
    );
}

#[test]
fn p13_uma_dentro_da_outra_dentro_da_outra() {
    let mut m = ModeloLivre::novo();
    let a = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let b = caixa(&mut m, p(0.1, 0.1, 0.1), [0.4, 0.3, 0.4]);
    let c = caixa(&mut m, p(0.2, 0.2, 0.2), [0.1, 0.1, 0.1]);
    let mut todas = faces_do(&m, a);
    todas.extend(faces_do(&m, b));
    todas.extend(faces_do(&m, c));
    assert_eq!(
        conferir_faces(&m, &todas),
        Err(DefeitoDaPeca::MaisDeUmaPeca)
    );
}

#[test]
fn p14_face_com_furo_no_sentido_errado_nao_tem_lado() {
    let mut m = caixa_com_furo();
    let com_furo = face_com_furo(&m);
    // Inverte o laço do furo dessa face: fica no sentido contrário ao das paredes do furo.
    m.operar(None, |modelo| {
        modelo
            .faces
            .get_mut(&com_furo)
            .expect("face com furo")
            .holes[0]
            .reverse();
        Ok(())
    })
    .expect("inverter o furo");
    assert_eq!(conferir_faces(&m, &ids(&m)), Err(DefeitoDaPeca::SemLado));
}

#[test]
fn p15_caixa_girada_continua_com_o_mesmo_volume() {
    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let fs = faces_do(&m, g);
    let alvos: Vec<AlvoRef> = fs.iter().map(|f| AlvoRef::Face(*f)).collect();
    let girar =
        DMat4::from_rotation_x(20f64.to_radians()) * DMat4::from_rotation_z(37f64.to_radians());
    transformar(&mut m, &alvos, girar, None).expect("girar a caixa");
    let r = conferir_faces(&m, &fs).expect("caixa girada fechada");
    assert!(perto(r.volume_m3, 0.21, 1e-9), "volume {}", r.volume_m3);
}

#[test]
fn p16_area_pelo_contorno_desconta_o_furo() {
    let m = caixa_com_furo();
    let com_furo = face_com_furo(&m);
    let face: &Face = &m.modelo().faces[&com_furo];
    assert_eq!(face.holes.len(), 1, "a face tem um furo");
    let area = area_pelo_contorno(m.modelo(), face);
    assert!(perto(area, 0.29, 1e-9), "área {area}");
}

#[test]
fn vertice_que_nao_existe_da_aberta_sem_panico() {
    // Face que usa um vértice fora do modelo: tratada como ausente, a peça fica aberta.
    let mut modelo = Model::default();
    modelo.faces.insert(
        1,
        Face {
            outer: vec![1, 2, 3],
            ..Default::default()
        },
    );
    assert_eq!(
        conferir(&modelo, &BTreeSet::from([1])),
        Err(DefeitoDaPeca::Aberta)
    );
}

#[test]
fn aresta_com_tres_usos_ja_e_aresta_com_mais() {
    // Caixa com a face da frente em dobro: as arestas da frente têm três usos (a face, a cópia e a de baixo ou de lado).
    // Pega a conta que só olha para quatro usos ou mais.
    let mut modelo = Model::default();
    let cantos = [
        (1, p(0.0, 0.0, 0.0)),
        (2, p(0.6, 0.0, 0.0)),
        (3, p(0.6, 0.5, 0.0)),
        (4, p(0.0, 0.5, 0.0)),
        (5, p(0.0, 0.0, 0.7)),
        (6, p(0.6, 0.0, 0.7)),
        (7, p(0.6, 0.5, 0.7)),
        (8, p(0.0, 0.5, 0.7)),
    ];
    for (id, ponto) in cantos {
        modelo.vertices.insert(
            id,
            sketchcraft::model::Vertex {
                p: ponto,
                group: None,
            },
        );
    }
    let lacos = [
        vec![1, 4, 3, 2],
        vec![5, 6, 7, 8],
        vec![1, 2, 6, 5],
        vec![4, 8, 7, 3],
        vec![1, 5, 8, 4],
        vec![2, 3, 7, 6],
        vec![1, 2, 6, 5],
    ];
    for (i, laco) in lacos.into_iter().enumerate() {
        modelo.faces.insert(
            (i + 1) as Id,
            Face {
                outer: laco,
                ..Default::default()
            },
        );
    }
    let faces: BTreeSet<Id> = (1..=7).collect();
    assert_eq!(conferir(&modelo, &faces), Err(DefeitoDaPeca::ArestaComMais));
}

/// Caixa 0,6 x 0,5 x 0,7 com bolso cego de 0,1 x 0,1 no topo, fundo a 0,3: o retângulo no topo puxado −0,3.
fn caixa_com_bolso() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    let base = [
        p(0.0, 0.0, 0.0),
        p(0.6, 0.0, 0.0),
        p(0.6, 0.5, 0.0),
        p(0.0, 0.5, 0.0),
    ];
    let d = desenho::desenhar_retangulo(&mut m, None, base, None).expect("retângulo da caixa");
    puxa(&mut m, d.faces[0], 0.7);
    let bolso = [
        p(0.25, 0.2, 0.7),
        p(0.35, 0.2, 0.7),
        p(0.35, 0.3, 0.7),
        p(0.25, 0.3, 0.7),
    ];
    let d = desenho::desenhar_retangulo(&mut m, None, bolso, None).expect("retângulo do bolso");
    puxa(&mut m, d.faces[0], -0.3);
    m
}

/// Piso em L de 9 cantos (metros, no plano z = 0), desenhado por linhas, puxado `altura` e agrupado.
fn piso_em_l(m: &mut ModeloLivre, cantos: &[(f64, f64)], altura: f64) -> Id {
    let antes = ids(m);
    let pontos: Vec<DVec3> = cantos.iter().map(|(x, y)| p(*x, *y, 0.0)).collect();
    for i in 0..pontos.len() {
        desenho::desenhar_linha(m, None, pontos[i], pontos[(i + 1) % pontos.len()], None)
            .expect("linha do piso");
    }
    let piso = ids(m)
        .difference(&antes)
        .copied()
        .next()
        .expect("face do piso");
    puxa(m, piso, altura);
    agrupa(m, &antes)
}

/// Faz o laço externo de cada face começar `k` cantos adiante (módulo o tamanho do laço), por `operar`.
fn girar_lacos(m: &mut ModeloLivre, faces: &BTreeSet<Id>, k: usize) {
    m.operar(None, |modelo| {
        for f in faces {
            let face = modelo.faces.get_mut(f).expect("face");
            let n = face.outer.len();
            face.outer.rotate_left(k % n);
        }
        Ok(())
    })
    .expect("girar os laços");
}

/// Folha dupla: duas faces opostas com os mesmos quatro vértices, no quadro dado (m).
fn folha_dupla(quadro: [DVec3; 4]) -> Model {
    let mut modelo = Model::default();
    for (i, ponto) in quadro.into_iter().enumerate() {
        modelo.vertices.insert(
            (i + 1) as Id,
            sketchcraft::model::Vertex {
                p: ponto,
                group: None,
            },
        );
    }
    modelo.faces.insert(
        1,
        Face {
            outer: vec![1, 2, 3, 4],
            ..Default::default()
        },
    );
    modelo.faces.insert(
        2,
        Face {
            outer: vec![4, 3, 2, 1],
            ..Default::default()
        },
    );
    modelo
}

/// Quadrado de `lado` (m) no plano z = 0, girado por `girar` e levado para `origem`.
fn quadrado(lado: f64, girar: DMat4, origem: DVec3) -> [DVec3; 4] {
    [
        p(0.0, 0.0, 0.0),
        p(lado, 0.0, 0.0),
        p(lado, lado, 0.0),
        p(0.0, lado, 0.0),
    ]
    .map(|c| girar.transform_point3(c) + origem)
}

#[test]
fn p17_bolso_cego_tem_volume_e_furo_no_sentido_errado_nao_tem_lado() {
    let m = caixa_com_bolso();
    let r = conferir_faces(&m, &ids(&m)).expect("peça fechada com bolso");
    assert!(
        perto(r.volume_m3, 0.207, tol_rel(0.207)),
        "volume {}",
        r.volume_m3
    );
    assert!(r.viradas.is_empty());

    let mut m = caixa_com_bolso();
    let com_furo = face_com_furo(&m);
    m.operar(None, |modelo| {
        modelo
            .faces
            .get_mut(&com_furo)
            .expect("face com furo")
            .holes[0]
            .reverse();
        Ok(())
    })
    .expect("inverter o furo");
    assert_eq!(conferir_faces(&m, &ids(&m)), Err(DefeitoDaPeca::SemLado));
}

#[test]
fn p18_piso_em_l_com_caixa_que_nao_e_vazio_qualquer_que_seja_o_canto_inicial() {
    let cantos = [
        (0.2, 1.0),
        (0.2, 0.2),
        (0.4, 0.2),
        (0.4, 0.1),
        (1.0, 0.1),
        (1.0, 0.0),
        (0.7, 0.0),
        (0.0, 0.0),
        (0.0, 1.0),
    ];
    for k in 0..cantos.len() {
        let mut m = ModeloLivre::novo();
        let a = piso_em_l(&mut m, &cantos, 0.7);
        let b = caixa(&mut m, p(0.4, 0.3, 0.0), [0.6, 0.2, 0.7]);
        let fa = faces_do(&m, a);
        girar_lacos(&mut m, &fa, k);
        let mut todas = fa.clone();
        todas.extend(faces_do(&m, b));
        assert_eq!(
            conferir_faces(&m, &todas),
            Err(DefeitoDaPeca::MaisDeUmaPeca),
            "canto inicial {k}"
        );
    }
}

#[test]
fn p19_caixa_que_sai_pela_lateral_nao_e_vazio() {
    let mut m = ModeloLivre::novo();
    let g1 = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let g2 = caixa(&mut m, p(0.5, 0.2, 0.2), [0.3, 0.1, 0.1]);
    let mut todas = faces_do(&m, g1);
    todas.extend(faces_do(&m, g2));
    assert_eq!(
        conferir_faces(&m, &todas),
        Err(DefeitoDaPeca::MaisDeUmaPeca)
    );
}

#[test]
fn p20_duas_caixas_iguais_no_mesmo_lugar_sao_mais_de_uma_peca() {
    let mut m = ModeloLivre::novo();
    let g1 = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let g2 = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let mut todas = faces_do(&m, g1);
    todas.extend(faces_do(&m, g2));
    assert_eq!(
        conferir_faces(&m, &todas),
        Err(DefeitoDaPeca::MaisDeUmaPeca)
    );
}

#[test]
fn p21_vazio_com_as_frentes_certas_tem_volume_e_nada_virado() {
    let mut m = ModeloLivre::novo();
    let grande = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let pequena = caixa(&mut m, p(0.2, 0.2, 0.2), [0.1, 0.1, 0.1]);
    let mut todas = faces_do(&m, grande);
    todas.extend(faces_do(&m, pequena));
    let r = conferir_faces(&m, &todas).expect("grande com vazio");
    let viradas: Vec<Id> = r.viradas.iter().copied().collect();
    virar(&mut m, &viradas);
    let r = conferir_faces(&m, &todas).expect("vazio com as frentes certas");
    assert!(
        perto(r.volume_m3, 0.209, tol_rel(0.209)),
        "volume {}",
        r.volume_m3
    );
    assert!(r.viradas.is_empty(), "viradas {:?}", r.viradas);
}

#[test]
fn p22_folha_dupla_sem_volume_e_cubo_de_um_milimetro_com_volume() {
    let um = folha_dupla(quadrado(1.0, DMat4::IDENTITY, DVec3::ZERO));
    assert_eq!(
        conferir(&um, &BTreeSet::from([1, 2])),
        Err(DefeitoDaPeca::SemVolume)
    );
    let girar =
        DMat4::from_rotation_x(20f64.to_radians()) * DMat4::from_rotation_z(37f64.to_radians());
    let dez = folha_dupla(quadrado(10.0, girar, p(500.0, -300.0, 20.0)));
    assert_eq!(
        conferir(&dez, &BTreeSet::from([1, 2])),
        Err(DefeitoDaPeca::SemVolume)
    );

    let mut m = ModeloLivre::novo();
    let g = caixa(&mut m, p(0.0, 0.0, 0.0), [0.001, 0.001, 0.001]);
    let r = conferir_faces(&m, &faces_do(&m, g)).expect("cubo de 1 mm");
    assert!(perto(r.volume_m3, 1e-9, 1e-15), "volume {}", r.volume_m3);
}

const NOMES_DOS_LADOS: [&str; 6] = ["base", "topo", "x = 0", "x = 1", "y = 0", "y = 1"];

/// Caixa de fora 1 × 1 × 1 na origem, com caixa de dentro de 0,2 de lado encostada por dentro na face `lado`
/// (índice em `NOMES_DOS_LADOS`). Devolve as faces das duas caixas.
fn fora_com_vazio_encostado(m: &mut ModeloLivre, lado: usize) -> BTreeSet<Id> {
    let fora = caixa(m, p(0.0, 0.0, 0.0), [1.0, 1.0, 1.0]);
    let canto = match lado {
        0 => p(0.4, 0.4, 0.0),
        1 => p(0.4, 0.4, 0.8),
        2 => p(0.0, 0.4, 0.4),
        3 => p(0.8, 0.4, 0.4),
        4 => p(0.4, 0.0, 0.4),
        _ => p(0.4, 0.8, 0.4),
    };
    let dentro = caixa(m, canto, [0.2, 0.2, 0.2]);
    let mut todas = faces_do(m, fora);
    todas.extend(faces_do(m, dentro));
    todas
}

/// Gira 37° em Z e depois 20° em X (a mesma ordem da p15) e leva a (3; −2; 1) m.
fn gira_e_leva(m: &mut ModeloLivre, faces: &BTreeSet<Id>) {
    let alvos: Vec<AlvoRef> = faces.iter().map(|f| AlvoRef::Face(*f)).collect();
    let t = DMat4::from_translation(p(3.0, -2.0, 1.0))
        * DMat4::from_rotation_x(20f64.to_radians())
        * DMat4::from_rotation_z(37f64.to_radians());
    transformar(m, &alvos, t, None).expect("girar e levar o conjunto");
}

#[test]
fn p23_vazio_encostado_por_dentro_em_cada_face_e_mais_de_uma_peca() {
    for (lado, nome) in NOMES_DOS_LADOS.iter().enumerate() {
        let mut m = ModeloLivre::novo();
        let faces = fora_com_vazio_encostado(&mut m, lado);
        assert_eq!(
            conferir_faces(&m, &faces),
            Err(DefeitoDaPeca::MaisDeUmaPeca),
            "vazio encostado na face {nome}"
        );
    }
}

#[test]
fn p23_o_mesmo_girado_e_levado_continua_mais_de_uma_peca() {
    for (lado, nome) in NOMES_DOS_LADOS.iter().enumerate() {
        let mut m = ModeloLivre::novo();
        let faces = fora_com_vazio_encostado(&mut m, lado);
        gira_e_leva(&mut m, &faces);
        assert_eq!(
            conferir_faces(&m, &faces),
            Err(DefeitoDaPeca::MaisDeUmaPeca),
            "girado, vazio encostado na face {nome}"
        );
    }
}

#[test]
fn p24_vazio_que_engole_o_fundo_do_bolso_e_mais_de_uma_peca() {
    let mut m = ModeloLivre::novo();
    let base = [
        p(0.0, 0.0, 0.0),
        p(1.0, 0.0, 0.0),
        p(1.0, 1.0, 0.0),
        p(0.0, 1.0, 0.0),
    ];
    let d = desenho::desenhar_retangulo(&mut m, None, base, None).expect("retângulo da caixa");
    puxa(&mut m, d.faces[0], 1.0);
    let bolso = [
        p(0.45, 0.45, 1.0),
        p(0.55, 0.45, 1.0),
        p(0.55, 0.55, 1.0),
        p(0.45, 0.55, 1.0),
    ];
    let d = desenho::desenhar_retangulo(&mut m, None, bolso, None).expect("retângulo do bolso");
    puxa(&mut m, d.faces[0], -0.5);
    // A de fora num grupo próprio: sem ele, o `puxar` da de dentro para no fundo do bolso (a 0,2 m).
    let gf = agrupa(&mut m, &BTreeSet::new());
    let fora = faces_do(&m, gf);
    // Controle: a de fora com o bolso, sozinha, tem 1 − 0,1 × 0,1 × 0,5 = 0,995 m³.
    let r = conferir_faces(&m, &fora).expect("de fora com bolso");
    assert!(
        perto(r.volume_m3, 0.995, tol_rel(0.995)),
        "volume {}",
        r.volume_m3
    );

    let dentro = caixa(&mut m, p(0.3, 0.3, 0.3), [0.4, 0.4, 0.3]);
    let mut todas = fora;
    todas.extend(faces_do(&m, dentro));
    assert_eq!(
        conferir_faces(&m, &todas),
        Err(DefeitoDaPeca::MaisDeUmaPeca)
    );
}

#[test]
fn p25_dois_vazios_separados_somam_e_os_que_se_cruzam_sao_mais_de_uma_peca() {
    let mut m = ModeloLivre::novo();
    let fora = caixa(&mut m, p(0.0, 0.0, 0.0), [1.0, 1.0, 1.0]);
    let a = caixa(&mut m, p(0.1, 0.1, 0.1), [0.2, 0.2, 0.2]);
    let b = caixa(&mut m, p(0.6, 0.6, 0.6), [0.2, 0.2, 0.2]);
    let mut todas = faces_do(&m, fora);
    todas.extend(faces_do(&m, a));
    todas.extend(faces_do(&m, b));
    let r = conferir_faces(&m, &todas).expect("grande com dois vazios separados");
    assert!(
        perto(r.volume_m3, 0.984, tol_rel(0.984)),
        "volume {}",
        r.volume_m3
    );

    let mut m = ModeloLivre::novo();
    let fora = caixa(&mut m, p(0.0, 0.0, 0.0), [1.0, 1.0, 1.0]);
    let a = caixa(&mut m, p(0.1, 0.1, 0.1), [0.2, 0.2, 0.2]);
    let b = caixa(&mut m, p(0.2, 0.2, 0.2), [0.2, 0.2, 0.2]);
    let mut todas = faces_do(&m, fora);
    todas.extend(faces_do(&m, a));
    todas.extend(faces_do(&m, b));
    assert_eq!(
        conferir_faces(&m, &todas),
        Err(DefeitoDaPeca::MaisDeUmaPeca)
    );
}

// ---- P26 a P30 (rodada 2 do PR 3): furos, bolsos e vazios montados à mão ----
// Cada corpo tem os seus vértices: dois corpos no mesmo lugar ficam separados, como as caixas desenhadas uma a uma.

/// Um corpo montado à mão dentro de `m`. Os vértices se reutilizam só dentro dele.
struct Corpo<'a> {
    m: &'a mut Model,
    vertices: Vec<(DVec3, Id)>,
}

fn corpo(m: &mut Model) -> Corpo<'_> {
    Corpo {
        m,
        vertices: Vec::new(),
    }
}

impl Corpo<'_> {
    fn vertice(&mut self, q: DVec3) -> Id {
        if let Some((_, id)) = self.vertices.iter().find(|(ponto, _)| *ponto == q) {
            return *id;
        }
        let id = self.m.vertices.keys().copied().max().map_or(1, |k| k + 1);
        self.m.vertices.insert(id, Vertex { p: q, group: None });
        self.vertices.push((q, id));
        id
    }

    /// Põe uma face com `contorno` e `furos` (cantos em m). O laço de cada furo sai no sentido contrário ao do contorno.
    fn face(&mut self, contorno: &[DVec3], furos: &[Vec<DVec3>]) -> Id {
        let sentido = geom::newell_raw(contorno);
        let outer: Vec<Id> = contorno.iter().map(|q| self.vertice(*q)).collect();
        let mut holes: Vec<Vec<Id>> = Vec::new();
        for furo in furos {
            let mut ids: Vec<Id> = furo.iter().map(|q| self.vertice(*q)).collect();
            if geom::newell_raw(furo).dot(sentido) >= 0.0 {
                ids.reverse();
            }
            holes.push(ids);
        }
        let id = self.m.faces.keys().copied().max().map_or(1, |k| k + 1);
        self.m.faces.insert(
            id,
            Face {
                outer,
                holes,
                ..Default::default()
            },
        );
        id
    }
}

/// Quadro horizontal (x0, x1, y0, y1) na altura `z` (m).
fn quadrado_em_z(x0: f64, x1: f64, y0: f64, y1: f64, z: f64) -> Vec<DVec3> {
    vec![p(x0, y0, z), p(x1, y0, z), p(x1, y1, z), p(x0, y1, z)]
}

/// Os seis quadros de uma caixa de `a` a `b` (cantos mínimo e máximo, em m): fundo, topo, x mínimo, x máximo,
/// y mínimo e y máximo.
fn quadros_da_caixa(a: DVec3, b: DVec3) -> [Vec<DVec3>; 6] {
    [
        vec![
            p(a.x, a.y, a.z),
            p(b.x, a.y, a.z),
            p(b.x, b.y, a.z),
            p(a.x, b.y, a.z),
        ],
        vec![
            p(a.x, a.y, b.z),
            p(b.x, a.y, b.z),
            p(b.x, b.y, b.z),
            p(a.x, b.y, b.z),
        ],
        vec![
            p(a.x, a.y, a.z),
            p(a.x, b.y, a.z),
            p(a.x, b.y, b.z),
            p(a.x, a.y, b.z),
        ],
        vec![
            p(b.x, a.y, a.z),
            p(b.x, a.y, b.z),
            p(b.x, b.y, b.z),
            p(b.x, b.y, a.z),
        ],
        vec![
            p(a.x, a.y, a.z),
            p(a.x, a.y, b.z),
            p(b.x, a.y, b.z),
            p(b.x, a.y, a.z),
        ],
        vec![
            p(a.x, b.y, a.z),
            p(b.x, b.y, a.z),
            p(b.x, b.y, b.z),
            p(a.x, b.y, b.z),
        ],
    ]
}

/// Caixa de `a` a `b` no corpo `c`. Com `furo` (x0, x1, y0, y1), a face de cima tem esse furo quadrado.
fn caixa_de_faces(c: &mut Corpo<'_>, a: DVec3, b: DVec3, furo: Option<[f64; 4]>) -> BTreeSet<Id> {
    let [fundo, topo, x_min, x_max, y_min, y_max] = quadros_da_caixa(a, b);
    let furos: Vec<Vec<DVec3>> = match furo {
        Some([x0, x1, y0, y1]) => vec![quadrado_em_z(x0, x1, y0, y1, b.z)],
        None => Vec::new(),
    };
    let mut ids = BTreeSet::new();
    for quadro in [fundo, x_min, x_max, y_min, y_max] {
        ids.insert(c.face(&quadro, &[]));
    }
    ids.insert(c.face(&topo, &furos));
    ids
}

/// Caixa sozinha, num corpo próprio, como as caixas desenhadas separadas.
fn caixa_propria(m: &mut Model, a: DVec3, b: DVec3, furo: Option<[f64; 4]>) -> BTreeSet<Id> {
    let mut c = corpo(m);
    caixa_de_faces(&mut c, a, b, furo)
}

/// Paredes de um furo quadrado (x0, x1, y0, y1) de z0 a z1, sem tampa: quatro faces.
fn paredes_do_furo(
    c: &mut Corpo<'_>,
    [x0, x1, y0, y1]: [f64; 4],
    z0: f64,
    z1: f64,
) -> BTreeSet<Id> {
    let laterais = [
        vec![p(x0, y0, z0), p(x0, y1, z0), p(x0, y1, z1), p(x0, y0, z1)],
        vec![p(x1, y0, z0), p(x1, y0, z1), p(x1, y1, z1), p(x1, y1, z0)],
        vec![p(x0, y0, z0), p(x0, y0, z1), p(x1, y0, z1), p(x1, y0, z0)],
        vec![p(x0, y1, z0), p(x1, y1, z0), p(x1, y1, z1), p(x0, y1, z1)],
    ];
    laterais.iter().map(|lado| c.face(lado, &[])).collect()
}

/// Pontos de um círculo de `lados` pontos, raio `raio` em (cx; cy), na altura `z` (m).
fn anel(lados: usize, cx: f64, cy: f64, raio: f64, z: f64) -> Vec<DVec3> {
    (0..lados)
        .map(|k| {
            let a = 2.0 * PI * k as f64 / lados as f64;
            p(cx + raio * a.cos(), cy + raio * a.sin(), z)
        })
        .collect()
}

/// Prisma de `lados` lados (círculo de raio `raio` em (cx; cy)) de z0 a z1 (m): duas tampas e uma face por lado.
fn prisma_de_anel(
    c: &mut Corpo<'_>,
    lados: usize,
    cx: f64,
    cy: f64,
    raio: f64,
    z0: f64,
    z1: f64,
) -> BTreeSet<Id> {
    let base = anel(lados, cx, cy, raio, z0);
    let topo = anel(lados, cx, cy, raio, z1);
    let mut ids = BTreeSet::new();
    ids.insert(c.face(&base, &[]));
    ids.insert(c.face(&topo, &[]));
    let pares: Vec<(DVec3, DVec3)> = base.iter().copied().zip(topo.iter().copied()).collect();
    for (i, &(b0, t0)) in pares.iter().enumerate() {
        let (b1, t1) = pares[(i + 1) % pares.len()];
        ids.insert(c.face(&[b0, b1, t1, t0], &[]));
    }
    ids
}

/// Cubo de 1 m com câmara de 0,4 m no miolo (0,3 a 0,7) e gargalo de 0,1 m (x e y de 0,45 a 0,55) de z = 0,7 até o topo.
fn cubo_com_camara(m: &mut Model) -> BTreeSet<Id> {
    let gargalo = [0.45, 0.55, 0.45, 0.55];
    let mut c = corpo(m);
    let mut ids = caixa_de_faces(&mut c, p(0.0, 0.0, 0.0), p(1.0, 1.0, 1.0), Some(gargalo));
    ids.extend(caixa_de_faces(
        &mut c,
        p(0.3, 0.3, 0.3),
        p(0.7, 0.7, 0.7),
        Some(gargalo),
    ));
    ids.extend(paredes_do_furo(&mut c, gargalo, 0.7, 1.0));
    ids
}

/// Cubo de 1 m com bolso de 0,1 m (x e y de 0,45 a 0,55) do topo até o fundo em `fundo` (m).
fn cubo_com_bolso(m: &mut Model, fundo: f64) -> BTreeSet<Id> {
    let bolso = [0.45, 0.55, 0.45, 0.55];
    let mut c = corpo(m);
    let mut ids = caixa_de_faces(&mut c, p(0.0, 0.0, 0.0), p(1.0, 1.0, 1.0), Some(bolso));
    ids.insert(c.face(&quadrado_em_z(0.45, 0.55, 0.45, 0.55, fundo), &[]));
    ids.extend(paredes_do_furo(&mut c, bolso, fundo, 1.0));
    ids
}

/// Caixa de 1 m com furo passante de 0,1 m (x e y de 0,05 a 0,15) e bolso de 0,1 × 0,1 × 0,3 no topo (x e y de 0,8 a
/// 0,9), e, num corpo próprio, um vazio cilíndrico de 24 lados, raio 0,1, altura 0,3, centro (0,5; 0,5), z de 0,3 a 0,6.
fn peca_p29(m: &mut Model) -> BTreeSet<Id> {
    let mut ids = {
        let mut c = corpo(m);
        let [_, _, x_min, x_max, y_min, y_max] =
            quadros_da_caixa(p(0.0, 0.0, 0.0), p(1.0, 1.0, 1.0));
        let mut ids = BTreeSet::new();
        ids.insert(c.face(
            &quadrado_em_z(0.0, 1.0, 0.0, 1.0, 0.0),
            &[quadrado_em_z(0.05, 0.15, 0.05, 0.15, 0.0)],
        ));
        ids.insert(c.face(
            &quadrado_em_z(0.0, 1.0, 0.0, 1.0, 1.0),
            &[
                quadrado_em_z(0.05, 0.15, 0.05, 0.15, 1.0),
                quadrado_em_z(0.8, 0.9, 0.8, 0.9, 1.0),
            ],
        ));
        for lado in [x_min, x_max, y_min, y_max] {
            ids.insert(c.face(&lado, &[]));
        }
        ids.extend(paredes_do_furo(&mut c, [0.05, 0.15, 0.05, 0.15], 0.0, 1.0));
        ids.insert(c.face(&quadrado_em_z(0.8, 0.9, 0.8, 0.9, 0.7), &[]));
        ids.extend(paredes_do_furo(&mut c, [0.8, 0.9, 0.8, 0.9], 0.7, 1.0));
        ids
    };
    let mut vazio = corpo(m);
    ids.extend(prisma_de_anel(&mut vazio, 24, 0.5, 0.5, 0.1, 0.3, 0.6));
    ids
}

/// Cilindro oco fechado de 360 lados (raio 0,5, altura 1) com vazio de 360 lados (raio 0,3, altura 0,5) no miolo.
fn cilindro_oco_com_vazio(m: &mut Model) -> BTreeSet<Id> {
    let mut fora = corpo(m);
    let mut ids = prisma_de_anel(&mut fora, 360, 0.5, 0.5, 0.5, 0.0, 1.0);
    let mut dentro = corpo(m);
    ids.extend(prisma_de_anel(&mut dentro, 360, 0.5, 0.5, 0.3, 0.25, 0.75));
    ids
}

/// Confere a peça montada por `montar` reta e girada (37° em Z, 20° em X, levada a (3; −2; 1) m). Devolve o resultado
/// de cada uma.
fn conferir_reta_e_girada(
    montar: impl Fn(&mut Model) -> BTreeSet<Id>,
) -> Vec<(&'static str, Result<PecaFechada, DefeitoDaPeca>)> {
    let girar = DMat4::from_translation(p(3.0, -2.0, 1.0))
        * DMat4::from_rotation_x(20f64.to_radians())
        * DMat4::from_rotation_z(37f64.to_radians());
    let mut reta = Model::default();
    let faces_retas = montar(&mut reta);
    let r_reta = conferir(&reta, &faces_retas);
    let mut girada = Model::default();
    let faces_giradas = montar(&mut girada);
    for v in girada.vertices.values_mut() {
        v.p = girar.transform_point3(v.p);
    }
    let r_girada = conferir(&girada, &faces_giradas);
    vec![("reta", r_reta), ("girada", r_girada)]
}

#[test]
fn p26_camara_com_gargalo_sozinha_e_com_caixa_que_a_enche() {
    for (nome, r) in conferir_reta_e_girada(cubo_com_camara) {
        let r = r.expect(nome);
        assert!(
            perto(r.volume_m3, 0.933, 1e-9),
            "{nome}: volume {}",
            r.volume_m3
        );
    }
    let com_caixa = |m: &mut Model| {
        let mut faces = cubo_com_camara(m);
        faces.extend(caixa_propria(m, p(0.3, 0.3, 0.3), p(0.7, 0.7, 0.7), None));
        faces
    };
    for (nome, r) in conferir_reta_e_girada(com_caixa) {
        assert_eq!(r, Err(DefeitoDaPeca::MaisDeUmaPeca), "{nome}");
    }
}

#[test]
fn p27_bolso_com_caixa_de_dentro_que_so_encosta_e_mais_de_uma_peca() {
    for (nome, r) in conferir_reta_e_girada(|m| cubo_com_bolso(m, 0.5)) {
        let r = r.expect(nome);
        assert!(
            perto(r.volume_m3, 0.995, tol_rel(0.995)),
            "{nome}: volume {}",
            r.volume_m3
        );
    }
    let caixas = [
        (p(0.55, 0.55, 0.3), p(0.75, 0.75, 0.5)),
        (p(0.55, 0.47, 0.3), p(0.75, 0.53, 0.5)),
    ];
    for (a, b) in caixas {
        for (nome, r) in conferir_reta_e_girada(|m| {
            let mut faces = cubo_com_bolso(m, 0.5);
            faces.extend(caixa_propria(m, a, b, None));
            faces
        }) {
            assert_eq!(
                r,
                Err(DefeitoDaPeca::MaisDeUmaPeca),
                "{nome}, caixa de {a:?} a {b:?}"
            );
        }
    }
}

#[test]
fn p28_bolso_que_encosta_na_caixa_de_dentro_e_vazios_vizinhos_sao_mais_de_uma_peca() {
    for (nome, r) in conferir_reta_e_girada(|m| cubo_com_bolso(m, 0.6)) {
        let r = r.expect(nome);
        assert!(
            perto(r.volume_m3, 0.996, tol_rel(0.996)),
            "{nome}: volume {}",
            r.volume_m3
        );
    }
    for (nome, r) in conferir_reta_e_girada(|m| {
        let mut faces = cubo_com_bolso(m, 0.6);
        faces.extend(caixa_propria(m, p(0.3, 0.3, 0.3), p(0.7, 0.7, 0.6), None));
        faces
    }) {
        assert_eq!(
            r,
            Err(DefeitoDaPeca::MaisDeUmaPeca),
            "bolso em 0,6 com a caixa de dentro: {nome}"
        );
    }
    for (nome, r) in conferir_reta_e_girada(|m| {
        let mut faces = caixa_propria(m, p(0.0, 0.0, 0.0), p(1.0, 1.0, 1.0), None);
        faces.extend(caixa_propria(m, p(0.1, 0.1, 0.1), p(0.3, 0.3, 0.3), None));
        faces.extend(caixa_propria(m, p(0.3, 0.1, 0.1), p(0.5, 0.3, 0.3), None));
        faces
    }) {
        assert_eq!(
            r,
            Err(DefeitoDaPeca::MaisDeUmaPeca),
            "vazios vizinhos: {nome}"
        );
    }
}

#[test]
fn p29_vazio_bom_em_forma_dificil_girado_e_levado() {
    let mut m = Model::default();
    let faces = peca_p29(&mut m);
    let t = DMat4::from_translation(p(500.0, -300.0, 20.0))
        * DMat4::from_rotation_x(20f64.to_radians())
        * DMat4::from_rotation_z(37f64.to_radians());
    for v in m.vertices.values_mut() {
        v.p = t.transform_point3(v.p);
    }
    let r = conferir(&m, &faces).expect("peça com furo, bolso e vazio cilíndrico");
    // Fórmula da prova: 1 − furo (0,01) − bolso (0,003) − vazio (12 × 0,01 × sen 15° × 0,3).
    let esperado = 1.0 - 0.01 - 0.003 - 12.0 * 0.01 * (PI / 12.0).sin() * 0.3;
    assert!(
        perto(r.volume_m3, esperado, 1e-9),
        "volume {} esperado {esperado}",
        r.volume_m3
    );
}

#[test]
#[ignore = "tempo: rodar com cargo test -p modelo_livre --release --test peca_fechada -- --ignored"]
fn p30_cilindro_oco_de_360_lados_com_vazio_no_miolo_em_menos_de_2_s() {
    let mut m = Model::default();
    let faces = cilindro_oco_com_vazio(&mut m);
    let inicio = Instant::now();
    let r = conferir(&m, &faces);
    let tempo = inicio.elapsed();
    eprintln!("P30: conferir o cilindro oco de 360 lados com o vazio no miolo levou {tempo:?}");
    let r = r.expect("cilindro oco com vazio no miolo");
    // Área de polígono regular de n lados: n/2 × r² × sen(2π/n). Com n = 360, 2π/n é 1°.
    let sen1 = (2.0 * PI / 360.0).sin();
    let esperado = 180.0 * 0.25 * sen1 - 180.0 * 0.09 * sen1 * 0.5;
    assert!(
        perto(r.volume_m3, esperado, 1e-9),
        "volume {} esperado {esperado}",
        r.volume_m3
    );
    assert!(
        tempo < Duration::from_secs(2),
        "conferir levou {tempo:?}, limite 2 s"
    );
}
